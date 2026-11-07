#!/usr/bin/env python3
"""在独立进程与标准 Free 存档中测量渲染场景或持续工作的活塞压力场景。"""

import argparse
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import time
import zlib


# 共用当前存档编写器和本机 HTTP 客户端，不维护另一份存档协议。
REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "e2e"))
from author import block, encode_blocks
from run import DebugClient


def write_world(root, name, blocks, player):
    """将可复现的性能场景写入独立的标准 Free 存档目录。"""
    directory = root / name
    directory.mkdir(parents=True, exist_ok=True)
    # 合成初态不继承上轮手工保存的封面，避免加载依赖随测试次数变化。
    (directory / "cover.png").unlink(missing_ok=True)
    meta = {"version": 1, "kind": "free", "name": name, "player": player}
    (directory / "meta.json").write_text(json.dumps(meta), encoding="utf-8")
    (directory / "blocks.bin").write_bytes(encode_blocks(blocks))
    return {"player": player, "persistent_blocks": len(blocks),
            "persistent_kinds": dict(sorted(Counter(item["kind"] for item in blocks).items()))}


def prepare_worlds(root, suite="render"):
    """按套件构造四组渲染场景或两组持续活塞负载，返回实际存档方块清单。"""
    if suite == "pistons":
        return prepare_piston_worlds(root)
    player = {"x": 32.0, "y": 30.0, "z": 75.0, "yaw": 0.0, "pitch": -0.5, "flying": True}
    fixtures = {"empty": write_world(root, "empty", [], player)}
    kinds = ["Platform", "Conveyor", "ReverseConveyor", "Wire", "Detector", "DownDetector",
             "Pusher", "Blocker", "Lifter", "Rotator", "CounterRotator", "Welder", "DownWelder",
             "Drill", "Laser", "Mirror", "VerticalMirror", "Splitter", "SuctionCup", "Stamper",
             "Roller", "Converter", "Sign"]
    blocks = []
    for z in range(64):
        for x in range(64):
            blocks.extend([block("stone", x, 0, z), block(kinds[(x + z * 7) % len(kinds)], x, 1, z)])
    fixtures["many_static"] = write_world(root, "many_static", blocks, player)
    blocks = []
    for lane in range(64):
        z = lane * 2
        for x in range(32):
            blocks.extend([block("stone", x, 0, z), block("Conveyor", x, 1, z, "East")])
        blocks.extend([
            block("Generator", 0, 2, z, settings={"period": 3, "offset": 1, "material": "material_1"}),
            block("Goal", 16, 2, z, settings={"material": "material_1"}),
        ])
    fixtures["many_simulated"] = write_world(root, "many_simulated", blocks,
                {"x": 16.0, "y": 36.0, "z": 138.0, "yaw": 0.0, "pitch": -0.42, "flying": True})
    fixtures["many_simulated"]["simulated"] = True
    return fixtures


def select_cases(suite, requested):
    """按套件固定顺序选择场景，拒绝拼写错误或另一套件的名称。"""
    available = (["home", "empty", "many_static", "many_simulated"] if suite == "render"
                 else ["pistons_independent_256", "pistons_welded_128x16"])
    unknown = set(requested or ()) - set(available)
    if unknown:
        raise ValueError(f"unknown {suite} cases: {', '.join(sorted(unknown))}; "
                         f"choose from: {', '.join(available)}")
    return [name for name in available if not requested or name in requested]


def piston_clock(x, z, direction=1, offset=1):
    """每四回合输出一次材料脉冲，传感器经三格导线供电，材料送入验收器后移除。"""
    facing = "East" if direction == 1 else "West"
    blocks = [
        block("Pusher", x, 2, z, facing), block("stone", x, 1, z),
        block("Detector", x - 2 * direction, 2, z, facing), block("stone", x - 2 * direction, 1, z),
        block("Generator", x - direction, 2, z,
              settings={"period": 4, "offset": offset, "material": "material_1"}),
        block("Conveyor", x - direction, 1, z, "North"), block("stone", x - direction, 0, z),
        block("Goal", x - direction, 2, z - 1, settings={"material": "material_1"}),
    ]
    for step in range(3):
        xx = x - step * direction
        blocks.extend([block("Wire", xx, 2, z + 1), block("stone", xx, 1, z + 1)])
    return blocks


def prepare_piston_worlds(root):
    """构造 256 个独立活塞及 64 对交替推动十六格真实焊接材料的活塞。"""
    # 两档保持完全相同的远景相机，避免用镜头远近掩盖负载差异。
    player = {"x": 52.5, "y": 105.0, "z": 210.0, "yaw": 0.0, "pitch": -0.67, "flying": True}
    fixtures = {}
    for name, columns, rows, payload in [
        ("pistons_independent_256", 16, 16, 0),
        ("pistons_welded_128x16", 8, 8, 16),
    ]:
        blocks = []
        for row in range(rows):
            for column in range(columns):
                x, z = column * (10 if payload else 7), row * (payload + 4 if payload else 5)
                blocks.extend(piston_clock(x, z))
                if payload:
                    blocks.extend(piston_clock(x + 3, z, direction=-1, offset=3))
                for offset in range(payload):
                    zz = z + offset
                    # 同参相邻生成器只在开局生成一次焊接材料，由两侧活塞交替推动。
                    blocks.extend([
                        block("Generator", x + 1, 2, zz,
                              settings={"period": 1000003, "offset": 1, "material": "material_1"}),
                        block("stone", x + 1, 1, zz), block("stone", x + 2, 1, zz),
                    ])
        fixtures[name] = {
            **write_world(root, name, blocks, player), "simulated": True,
            "pistons": columns * rows * (2 if payload else 1),
            "active_pistons_per_pulse": columns * rows,
            "welded_materials_per_piston": payload,
            "pulse_period_turns": 4,
        }
    return fixtures


def wait_for(client, process, predicate, timeout=120):
    """等待本进程的实际状态；加载失败和超时均明确报错。"""
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"benchmark process exited: {process.returncode}")
        try:
            status = client.request("/status")
            if predicate(status):
                return status
        except OSError:
            pass
        time.sleep(0.1)
    raise TimeoutError("benchmark state did not become ready")


class BackgroundWorkDetected(RuntimeError):
    """可等待和重测的外部负载，与场景或渲染错误分开处理。"""


def reject_background_work():
    """按需拒绝已知编译和烘焙负载，避免并行开发污染性能样本。"""
    if sys.platform not in ("darwin", "linux"):
        raise RuntimeError("--reject-background-work requires the native ps utility")
    processes = subprocess.check_output(["ps", "-A", "-o", "comm="], text=True)
    busy = {Path(command.strip()).name for command in processes.splitlines()
            if Path(command.strip()).name.lower() in ("blender", "rustc", "cargo")}
    if busy:
        raise BackgroundWorkDetected(f"background compilation/baking detected: {sorted(busy)}")


def measure_case(client, name, args, fixture=None):
    """存在外部编译或烘焙时等待，受干扰的场景重新预热和完整采样。"""
    deadline = time.monotonic() + 900
    waiting = False
    while True:
        try:
            if args.reject_background_work:
                reject_background_work()
            time.sleep(args.warmup)
            measured = sample_case(client, name, args.samples, args.interval, fixture,
                                   reject_busy=args.reject_background_work)
            effects = measured["summary"].get("post_processing")
            if effects:
                if args.disable_taa and (effects["taa"] or effects["motion_prepass"]):
                    raise RuntimeError(f"{name}: TAA attribution override did not take effect: {effects}")
                if args.disable_bloom and effects["bloom"]:
                    raise RuntimeError(f"{name}: Bloom attribution override did not take effect: {effects}")
            return measured
        except BackgroundWorkDetected as error:
            if time.monotonic() >= deadline:
                raise TimeoutError(f"{name}: background work did not leave a clean sampling window") from error
            if not waiting:
                print(f"{name}: {error}; waiting, then restarting this case", flush=True)
                waiting = True
            time.sleep(1)


def sample_case(client, name, samples, interval, fixture=None, reject_busy=False):
    """保存原始帧采样，输出中位数及主线程各阶段方便前后对照。"""
    readings = []
    initial_status = client.request("/status")
    expected_player = ({axis: fixture["player"][axis] for axis in ("x", "y", "z")}
                       if fixture else None)
    for _ in range(samples):
        if reject_busy:
            reject_background_work()
        reading = client.request("/perf")
        if "player" not in reading["frame"]:
            raise RuntimeError(f"{name}: /perf lacks player-position instrumentation; rebuild the benchmark binary")
        player = reading["frame"]["player"]
        if expected_player is None:
            if player is not None:
                raise RuntimeError(f"{name}: expected no gameplay camera, got {player}")
        elif player is None or any(abs(player[axis] - expected_player[axis]) > 0.0001 for axis in expected_player):
            raise RuntimeError(f"{name}: player moved during sampling: expected {expected_player}, got {player}")
        readings.append(reading)
        time.sleep(interval)
    final_status = client.request("/status")
    summary = {}
    for field in ("frame_ms", "main_ms", "render_ms", "render_gap_ms", "fps"):
        values = [sample["frame"][field] for sample in readings]
        summary[field] = statistics.median(values)
    scopes = {}
    for sample in readings:
        for scope in sample["frame"]["scopes"]:
            scopes.setdefault(scope["name"], []).append(scope["ms"])
    summary["scopes_ms"] = {name: statistics.median(values) for name, values in scopes.items()}
    summary["blocks"] = readings[-1]["frame"]["blocks"]
    summary["entities"] = readings[-1]["frame"]["entities"]
    summary["window"] = readings[-1]["frame"]["window"]
    summary["post_processing"] = readings[-1].get("post_processing")
    summary["player_position"] = expected_player
    summary["player_position_verified"] = True
    if fixture:
        summary["fixture"] = fixture
    if fixture and fixture.get("simulated"):
        start = initial_status["simulation"]["turn"]
        end = final_status["simulation"]["turn"]
        if end <= start or not final_status["simulation"]["running"]:
            raise RuntimeError(f"{name}: simulation did not keep advancing: {start} -> {end}")
        summary["turn_start"], summary["turn_end"] = start, end
        summary["turns_advanced"] = end - start
        if fixture.get("pulse_period_turns"):
            summary["pulse_periods_advanced"] = (end - start) // fixture["pulse_period_turns"]
            if summary["pulse_periods_advanced"] < 1:
                raise RuntimeError(f"{name}: sampling covered less than one piston pulse period")
    turns = [sample["sim_turn"] for sample in readings if sample.get("sim_turn")]
    if turns:
        summary["sim_turn_ms"] = {field: statistics.median(turn[field] for turn in turns)
                                  for field in turns[0]}
    print(f"{name}: frame={summary['frame_ms']:.3f}ms main={summary['main_ms']:.3f}ms "
          f"fps={summary['fps']:.1f} blocks={summary['blocks']} entities={summary['entities']}", flush=True)
    return {"summary": summary, "samples": readings, "status": final_status}


def verify_piston_cycles(client, process, fixture):
    """计时前单步两次完整脉冲，确认全体活塞伸缩且推动的材料具有真实焊缝。"""
    checks = []
    for turn in range(1, 9):
        client.request("/runOneTurn", "POST")
        status = wait_for(client, process, lambda state: state["simulation"]["turn"] >= turn)
        if status["simulation"]["turn"] != turn:
            raise RuntimeError(f"piston verification skipped the requested turn {turn}")
        heads = client.request("/blocks", kind="PusherHead", limit=1)["matched"]
        payload = fixture["welded_materials_per_piston"]
        extending = turn % 2 == 1 if payload else turn % 4 == 1
        expected = fixture["active_pistons_per_pulse"] if extending else 0
        if heads != expected:
            raise RuntimeError(f"turn {turn}: expected {expected} extended piston heads, got {heads}")
        check = {"turn": turn, "pusher_heads": heads}
        if payload and extending:
            payload_x = 2 if turn % 4 == 1 else 1
            first = client.request("/block", x=payload_x, y=2, z=0)["block"]
            if (not first or first["kind_detail"]["type"] != "material"
                    or first["structure"]["size"] != payload or not first["welds"]):
                raise RuntimeError(f"turn {turn}: expected a welded {payload}-block material structure, got {first}")
            check["welded_materials_per_structure"] = first["structure"]["size"]
        checks.append(check)
    return checks


def verify_capture(path):
    """只接受完整且非全黑的窗口 PNG，避免把漏绘或截图冲突当成低耗时。"""
    data = path.read_bytes()
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        return False
    offset, compressed, header, complete = 8, bytearray(), None, False
    while offset + 12 <= len(data):
        length = struct.unpack_from(">I", data, offset)[0]
        kind = data[offset + 4:offset + 8]
        end = offset + 12 + length
        if end > len(data):
            return False
        payload = data[offset + 8:offset + 8 + length]
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", payload)
        elif kind == b"IDAT":
            compressed.extend(payload)
        elif kind == b"IEND":
            complete = True
            break
        offset = end
    if not complete or header is None:
        return False
    width, height, depth, color, _, _, interlace = header
    if depth != 8 or color not in (2, 6) or interlace:
        raise RuntimeError(f"unsupported screenshot PNG format: {header}")
    raw = zlib.decompress(compressed)
    channels = 3 if color == 2 else 4
    stride = width * channels + 1
    if len(raw) != stride * height:
        return False
    # PNG 五种逐行滤波不混合通道；所有 RGB 滤波字节为零等价于全黑 RGB。
    for y in range(height):
        row = raw[y * stride + 1:(y + 1) * stride]
        if any(row) if channels == 3 else any(row[0::4]) or any(row[1::4]) or any(row[2::4]):
            return True
    raise RuntimeError(f"black screenshot; discard frame timings: {path}")


def capture_case(client, directory, name):
    """计时结束后保存实际窗口，供核对分辨率、场景与渲染效果。"""
    started = time.time_ns()
    receipt = client.request("/screenshot", "POST", target="window")
    source = Path(receipt["path"])
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if source.exists() and source.stat().st_mtime_ns >= started:
            if verify_capture(source):
                directory.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, directory / f"{name}.png")
                return
        time.sleep(0.1)
    raise TimeoutError(f"{name}: screenshot did not finish")


def run_profile(args, root, fixtures):
    """固定窗口、画质和刷新配置，按所选套件顺序测量并保存功能校验。"""
    metadata = {
        "suite": args.suite, "profile": args.profile, "selected_cases": args.selected_cases,
        "quality_mode": ("attribution" if args.profile != "full" or args.disable_taa or args.disable_bloom
                         else "full_quality"),
        "render_overrides": {"disable_taa": args.disable_taa, "disable_bloom": args.disable_bloom},
    }
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    config = (REPO / ".perf-baseline.ron").read_text()
    config = config.replace('    language: Some(English),',
                            f'    language: Some(English),\n    window_state: Some((width: {args.width / args.scale_factor}, height: {args.height / args.scale_factor}, position: None, maximized: false)),')
    if args.profile != "cpu":
        config = config.replace("shadows_enabled: false", "shadows_enabled: true")
        if args.profile != "no_ssao":
            config = config.replace("ssao_quality: off", "ssao_quality: high")
        if args.profile != "no_sky":
            config = config.replace("skybox_enabled: false", "skybox_enabled: true")
    config_path = root / f"{args.profile}.ron"
    config_path.write_text(config)
    env = os.environ.copy()
    env["OPEN_INFINIFACTORY_SAVES_DIR"] = str(root)
    env["OPEN_INFINIFACTORY_ASSET_DIR"] = str(args.assets.resolve())
    capture_tmp = Path(tempfile.mkdtemp(prefix="render-capture-", dir=root))
    for variable in ("TMPDIR", "TEMP", "TMP"):
        env[variable] = str(capture_tmp)
    log_path = root / f"{args.profile}.log"
    command = [str(args.binary.resolve()), f"--config={config_path}",
               f"--debug-http={port}", "--benchmark-render"]
    if args.disable_taa:
        command.append("--benchmark-no-taa")
    if args.disable_bloom:
        command.append("--benchmark-no-bloom")
    with log_path.open("w", encoding="utf-8") as log:
        process = subprocess.Popen(
            command,
            cwd=REPO, env=env, stdout=log, stderr=subprocess.STDOUT)
        print(f"benchmark pid={process.pid} port={port} profile={args.profile} root={root}", flush=True)
        client = DebugClient(port, 60)
        try:
            wait_for(client, process, lambda status: status["game_mode"] == "start_menu")
            results = {}
            if "home" in args.selected_cases:
                results["home"] = measure_case(client, "home", args)
                capture_case(client, args.screenshots or root / "verified_frames", "home")
            args.output.write_text(json.dumps({**metadata, "root": str(root), "results": results}, indent=2), encoding="utf-8")
            for index, (name, fixture) in enumerate(fixtures.items()):
                if index:
                    client.request("/session/exit", "POST")
                    wait_for(client, process, lambda status: status["game_mode"] == "start_menu")
                client.request("/session/enter", "POST", name=name)
                wait_for(client, process, lambda status: status["game_mode"] == "playing" and status["render_ready"])
                if args.sample_stacks and name == "many_static" and sys.platform == "darwin":
                    # 栈采样在正式预热和计时前执行，避免采样器负载混入比较数据。
                    subprocess.run(["sample", str(process.pid), "3", "-file", str(args.output.with_suffix(".stacks.txt"))],
                                   stdout=log, stderr=subprocess.STDOUT, check=True)
                validation = verify_piston_cycles(client, process, fixture) if fixture.get("pistons") else None
                if fixture.get("simulated"):
                    client.request("/run", "POST")
                    wait_for(client, process, lambda status: status["simulation"]["turn"] >= 24)
                results[name] = measure_case(client, name, args, fixture)
                if validation:
                    results[name]["piston_cycle_validation"] = validation
                capture_case(client, args.screenshots or root / "verified_frames", name)
                args.output.write_text(json.dumps({**metadata, "root": str(root), "results": results}, indent=2), encoding="utf-8")
                if fixture.get("simulated"):
                    client.request("/sim/pause", "POST")
            for name, measured in results.items():
                window = measured["summary"]["window"]
                if (window["physical_width"], window["physical_height"]) != (args.width, args.height):
                    raise RuntimeError(f"{name}: actual render size differs from requested {args.width}x{args.height}: {window}")
            return {**metadata, "binary": str(args.binary), "root": str(root),
                    "assets": str(args.assets.resolve()),
                    "label": args.label, "width": args.width, "height": args.height,
                    "background_throttle_disabled": True, "results": results}
        except Exception:
            print(log_path.read_text(encoding="utf-8")[-5000:], file=sys.stderr)
            raise
        finally:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
            shutil.rmtree(capture_tmp)


def main():
    """运行指定构建产物的可复现基线，并将完整采样写入 JSON。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=REPO / "target/debug/oif")
    parser.add_argument("--reject-background-work", action="store_true", help="macOS/Linux 采样时拒绝并行编译或 Blender 烘焙")
    parser.add_argument("--assets", type=Path, default=REPO / "assets", help="前后对照时固定同一份资源目录")
    parser.add_argument("--label", default="development", help="构建版本标识，写入采样结果")
    parser.add_argument("--sample-stacks", action="store_true", help="macOS 静态大世界计时前另存一次 CPU 栈采样")
    parser.add_argument("--screenshots", type=Path, help="计时后保存所选场景的窗口截图")
    parser.add_argument("--suite", choices=("render", "pistons"), default="render",
                        help="默认四组渲染场景；pistons 测大量独立活塞和焊接材料负载")
    parser.add_argument("--case", dest="cases", action="append", metavar="NAME",
                        help="仅测所选套件中的指定场景；可重复，默认测全部")
    parser.add_argument("--disable-taa", action="store_true", help="仅为基准归因关闭 TAA，结果标为 attribution")
    parser.add_argument("--disable-bloom", action="store_true", help="仅为基准归因关闭泛光，结果标为 attribution")
    parser.add_argument("--root", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--profile", choices=("full", "cpu", "no_ssao", "no_sky"), default="full")
    parser.add_argument("--width", type=int, default=3840, help="物理渲染宽度")
    parser.add_argument("--height", type=int, default=2160, help="物理渲染高度")
    parser.add_argument("--scale-factor", type=float, default=2.0 if sys.platform == "darwin" else 1.0)
    parser.add_argument("--warmup", type=float, default=6)
    parser.add_argument("--samples", type=int, default=30)
    parser.add_argument("--interval", type=float, default=0.2)
    args = parser.parse_args()
    try:
        args.selected_cases = select_cases(args.suite, args.cases)
    except ValueError as error:
        parser.error(str(error))
    if min(args.width, args.height, args.samples) <= 0 or args.scale_factor <= 0 or args.interval <= 0 or args.warmup < 0:
        parser.error("resolution, samples, scale and interval must be positive; warmup must be non-negative")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    root = args.root.resolve() if args.root else Path(tempfile.mkdtemp(prefix="oif-performance-"))
    root.mkdir(parents=True, exist_ok=True)
    marker = root / ".oif-performance-root"
    if any(root.iterdir()) and not marker.is_file():
        parser.error("--root must be empty or a previously generated performance collection")
    marker.write_text("Generated performance fixtures; safe to regenerate.\n")
    if args.suite == "pistons" and args.samples * args.interval < 4:
        parser.error("piston sampling must cover at least 4 seconds (two nominal pulse periods)")
    fixtures = prepare_worlds(root, args.suite)
    fixtures = {name: fixture for name, fixture in fixtures.items() if name in args.selected_cases}
    result = run_profile(args, root, fixtures)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(f"saved {args.output}", flush=True)


if __name__ == "__main__":
    main()
