#!/usr/bin/env python3
"""按规模测量独立多活塞、大焊接载荷、独立结构推挤链与串联活塞的无头算法开销。"""

import argparse
import json
from pathlib import Path
import socket
import statistics
import subprocess
import sys
import tempfile
import time


# 公共存档编码与调试客户端保持和游戏、功能测试一致。
REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "e2e"))
from author import block, encode_blocks
from run import DebugClient, assert_subset


def support(x, z):
    """不可连接的斜面顶面支撑活动结构，排除落地锚定干扰。"""
    return block("quartz_slope", x, 1, z)


def generated(x, z, period=100000):
    """首回合生成一次材料，短测量期间不再次生成。"""
    return block("Generator", x, 2, z, settings={"period": period, "offset": 1, "material": "material_1"})


def independent_pistons(size):
    """每条互不接触的实验道有一只拦截器和一格载荷。"""
    blocks = []
    for lane in range(size):
        z = lane * 3
        blocks.extend([support(x, z) for x in range(3)])
        blocks.extend([block("Blocker", 0, 2, z, "East"), block("Platform", 1, 2, z)])
    return blocks


def welded_payload(size, actuator=True):
    """相同触发键的相邻生成器共生成一个焊接结构，供单活塞推动。"""
    blocks = []
    for z in range(size):
        blocks.extend([support(1, z), support(2, z), generated(1, z)])
    if actuator:
        blocks.extend([support(0, 0), block("Blocker", 0, 2, 0, "East")])
    return blocks


def independent_structure_chain(size):
    """相邻但触发键不同的材料不焊接，活塞需展开整条独立结构链。"""
    blocks = [support(x, 0) for x in range(size + 2)]
    blocks.append(block("Blocker", 0, 2, 0, "East"))
    blocks.extend(generated(x, 0, 100000 + x % 2) for x in range(1, size + 1))
    return blocks


def chain_with_unrelated_attachment(size):
    """推挤链外放置一个附着告示，检查局部展开是否被全世界附件表拖慢。"""
    return independent_structure_chain(size) + [block("stone", 0, 1, 3),
                                               block("Platform", 0, 2, 3), block("Sign", 0, 3, 3)]


def serial_pistons(size):
    """大量同向活塞串接，检查局部变形与同回合重复运动仲裁。"""
    blocks = [support(x, 0) for x in range(-2, size + 4)]
    # 从最前杆向后创建，让有空余头格的先手先动作，压力样本必须确实发生运动。
    blocks.extend(block("Blocker", x, 2, 0, "East") for x in reversed(range(size)))
    return blocks


def prepare_fixtures(root, sizes, workloads):
    """仅在独立性能目录生成标准 Free 存档，不触及用户 saves。"""
    builders = {"independent_pistons": independent_pistons, "welded_payload": welded_payload,
                "welded_idle": lambda size: welded_payload(size, False),
                "structure_chain": independent_structure_chain, "serial_pistons": serial_pistons,
                "chain_with_attachment": chain_with_unrelated_attachment}
    fixtures = []
    for workload in workloads:
        for size in sizes:
            name = f"{workload}_{size}"
            directory = root / name
            directory.mkdir(parents=True, exist_ok=True)
            blocks = builders[workload](size)
            meta = {"version": 1, "kind": "free", "name": name}
            (directory / "meta.json").write_text(json.dumps(meta), encoding="utf-8")
            (directory / "blocks.bin").write_bytes(encode_blocks(blocks))
            fixtures.append({"name": name, "workload": workload, "size": size,
                             "persistent_blocks": len(blocks)})
    return fixtures


def serial_body_positions(client, size):
    """按区间读取串联活塞身份，超过单次 HTTP 上限时也不漏掉后半段。"""
    positions = {}
    for start in range(-2, size + 3, 800):
        body = client.request("/blocks", kind="Blocker", x=start, y=2, z=0,
                              x1=min(start + 799, size + 2), y1=2, z1=0, limit=1000)
        for item in body["blocks"]:
            positions[item["id"]] = item["pos"]
    if len(positions) != size:
        raise AssertionError(f"serial pistons: expected {size} complete body identities, got {len(positions)}")
    return positions


def competing_processes():
    """查找可能污染 CPU 计时的外部编译和模型烘焙进程。"""
    if sys.platform not in ("darwin", "linux"):
        raise RuntimeError("--reject-background-work requires the native ps utility")
    commands = subprocess.check_output(["ps", "-A", "-o", "comm="], text=True)
    return sorted({Path(command.strip()).name for command in commands.splitlines()
                   if Path(command.strip()).name.lower() in ("blender", "rustc", "cargo")})


def wait_for_quiet():
    """等待已知后台负载退出，等待本身不计入任何性能样本。"""
    previous = None
    while busy := competing_processes():
        if busy != previous:
            print(f"Waiting for background work to finish: {', '.join(busy)}", flush=True)
            previous = busy
        time.sleep(0.5)


def verify_first_turn(client, fixture, initial_positions):
    """断言压力场景确实发生目标行为，避免因没动或误焊接而取得虚假的低耗时。"""
    size = fixture["size"]
    workload = fixture["workload"]
    if workload == "independent_pistons":
        assert_subset(client.request("/blocks", kind="PusherHead"), {"matched": size}, fixture["name"])
        assert_subset(client.request("/blocks", kind="Platform"), {"matched": size}, fixture["name"])
        assert_subset(client.request("/block", x=2, y=2, z=(size - 1) * 3),
                      {"block": {"kind": "Platform"}}, fixture["name"])
    elif workload in ("welded_payload", "welded_idle"):
        x = 2 if workload == "welded_payload" else 1
        assert_subset(client.request("/block", x=x, y=2, z=0),
                      {"block": {"layer": "material", "structure": {"size": size}}}, fixture["name"])
        assert_subset(client.request("/block", x=x, y=2, z=size - 1),
                      {"block": {"layer": "material", "structure": {"size": size}}}, fixture["name"])
        assert_subset(client.request("/blocks", kind="material_1"), {"matched": size}, fixture["name"])
    elif workload in ("structure_chain", "chain_with_attachment"):
        for x in (2, size + 1):
            assert_subset(client.request("/block", x=x, y=2, z=0),
                          {"block": {"layer": "material", "structure": {"size": 1}}}, fixture["name"])
        assert_subset(client.request("/blocks", kind="PusherHead"), {"matched": 1}, fixture["name"])
        assert_subset(client.request("/blocks", kind="material_1", x=2, y=2, z=0, x1=size + 1, y1=2, z1=0),
                      {"matched": size}, fixture["name"])
    else:
        assert_subset(client.request("/blocks", kind="Blocker"), {"matched": size}, fixture["name"])
        if client.request("/blocks", kind="PusherHead")["matched"] == 0:
            raise AssertionError(f"{fixture['name']}: no piston extended")
        for identity, after in serial_body_positions(client, size).items():
            before = initial_positions[identity]
            if after["y"] != before["y"] or after["z"] != before["z"] or abs(after["x"] - before["x"]) > 1:
                raise AssertionError(f"{fixture['name']}: body {identity} moved more than once: {before} -> {after}")


def measure_fixture(client, fixture, samples, warmup, idle_turns, reject_background=False):
    """每轮重载初态，分别测动作首回合与随后的空闲回合，保存每轮完整分阶段数据。"""
    active = []
    idle = []
    loads = []
    sample = 0
    while sample < samples + warmup:
        if reject_background:
            wait_for_quiet()
        loaded = client.request("/session/enter", "POST", name=fixture["name"])
        initial_positions = serial_body_positions(client, fixture["size"]) if fixture["workload"] == "serial_pistons" else None
        started = time.perf_counter()
        first = client.request("/sim/run", "POST", n=1)
        first["request_ms"] = (time.perf_counter() - started) * 1000
        verify_first_turn(client, fixture, initial_positions)
        later = client.request("/sim/run", "POST", n=idle_turns)
        if reject_background and (busy := competing_processes()):
            print(f"Discarding {fixture['name']} sample {sample + 1}: background {', '.join(busy)}", flush=True)
            continue
        if sample >= warmup:
            active.append(first)
            idle.append(later)
            loads.append(loaded["load_ms"])
        sample += 1
    summary = {"load_ms": statistics.median(loads),
               "first_turn_ms": statistics.median(reading["perf"]["total_ms"]["mean"] for reading in active),
               "first_request_ms": statistics.median(reading["request_ms"] for reading in active),
               "begin_ms": statistics.median(reading["perf"]["begin_ms"] for reading in active),
               "idle_turn_ms": statistics.median(reading["perf"]["total_ms"]["mean"] for reading in idle),
               "first_stages_ms": {key: statistics.median(reading["perf"]["stage_mean_ms"][key] for reading in active)
                                   for key in active[0]["perf"]["stage_mean_ms"]}}
    return {**fixture, "summary": summary, "active_samples": active, "idle_samples": idle}


def run_binary(binary, root, fixtures, args):
    """为单个构建启动隔离无头进程，逐个规模计时并保留服务日志。"""
    if args.reject_background_work:
        wait_for_quiet()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    log_path = root / f"{binary.name}.log"
    with log_path.open("w", encoding="utf-8") as log:
        process = subprocess.Popen([str(binary), f"--saves-dir={root}", f"--config={root}/config.ron", f"--debug-http={port}"],
                                   cwd=REPO, stdout=log, stderr=subprocess.STDOUT)
        try:
            client = DebugClient(port, args.timeout)
            deadline = time.monotonic() + args.timeout
            while True:
                if process.poll() is not None:
                    raise RuntimeError(f"{binary}: server exited with {process.returncode}; see {log_path}")
                try:
                    client.request("/status")
                    break
                except OSError:
                    if time.monotonic() >= deadline:
                        raise TimeoutError(f"server startup timed out; see {log_path}")
                    time.sleep(0.1)
            results = []
            for fixture in fixtures:
                measured = measure_fixture(client, fixture, args.samples, args.warmup, args.idle_turns, args.reject_background_work)
                results.append(measured)
                (root / f"{binary.name}.results.json").write_text(
                    json.dumps({"binary": str(binary), "results": results}, indent=2), encoding="utf-8")
                summary = measured["summary"]
                print(f"{binary.name} {fixture['name']}: first={summary['first_turn_ms']:.3f}ms "
                      f"begin={summary['begin_ms']:.3f}ms idle={summary['idle_turn_ms']:.3f}ms", flush=True)
            return {"binary": str(binary), "results": results}
        finally:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


def main():
    """生成或测量可扩展模拟压力场景，支持将同批初态交给前后两个构建。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", action="append", type=Path, help="可重复传入前后构建，按顺序测量")
    parser.add_argument("--root", type=Path, help="必须为空或本脚本生成的专用目录")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--sizes", type=int, nargs="+", default=[32, 128, 512])
    parser.add_argument("--workloads", nargs="+", default=["independent_pistons", "welded_payload", "welded_idle", "structure_chain", "chain_with_attachment", "serial_pistons"],
                        choices=["independent_pistons", "welded_payload", "welded_idle", "structure_chain", "chain_with_attachment", "serial_pistons"])
    parser.add_argument("--samples", type=int, default=5)
    parser.add_argument("--warmup", type=int, default=1)
    parser.add_argument("--idle-turns", type=int, default=3)
    parser.add_argument("--timeout", type=float, default=120)
    parser.add_argument("--prepare-only", action="store_true", help="仅生成，不运行或编译游戏")
    parser.add_argument("--reject-background-work", action="store_true", help="等待编译/Blender结束，丢弃受污染样本并重测")
    args = parser.parse_args()
    if min(args.sizes + [args.samples, args.idle_turns]) < 1 or args.warmup < 0 or args.timeout <= 0:
        parser.error("sizes, samples, idle-turns and timeout must be positive; warmup must be non-negative")
    root = args.root.resolve() if args.root else Path(tempfile.mkdtemp(prefix="oif-simulation-perf-"))
    root.mkdir(parents=True, exist_ok=True)
    marker = root / ".oif-simulation-performance-root"
    if any(root.iterdir()) and not marker.is_file():
        parser.error("--root must be empty or an existing simulation performance directory")
    marker.write_text("Generated simulation pressure fixtures.\n", encoding="utf-8")
    fixtures = prepare_fixtures(root, args.sizes, args.workloads)
    report = {"root": str(root), "sizes": args.sizes, "samples": args.samples, "idle_turns": args.idle_turns,
              "reject_background_work": args.reject_background_work,
              "fixtures": fixtures, "runs": []}
    if not args.prepare_only:
        for binary in args.binary or [REPO / "target/debug/oif-debug-http"]:
            report["runs"].append(run_binary(binary.resolve(strict=True), root, fixtures, args))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"Saved {args.output}; fixture collection {root}")


if __name__ == "__main__":
    main()
