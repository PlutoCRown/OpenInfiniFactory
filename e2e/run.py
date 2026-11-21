#!/usr/bin/env python3
"""通过独立无头服务加载标准 Free 存档，检查指定回合的预期状态。"""

import argparse
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlencode
from urllib.request import Request, build_opener, ProxyHandler


# 默认路径从脚本位置解析，不依赖调用者的工作目录。
REPO = Path(__file__).resolve().parents[1]


def read_case(directory):
    """检查存档与测试配置，拒绝无断言或回合顺序不明确的用例。"""
    meta = json.loads((directory / "meta.json").read_text(encoding="utf-8"))
    if meta.get("version") != 1 or meta.get("kind") != "free":
        raise ValueError(f"{directory}: e2e cases must be standard version 1 Free saves")
    if not (directory / "blocks.bin").read_bytes().startswith(b"OIF\x00\x01\x00"):
        raise ValueError(f"{directory}: invalid blocks.bin header")
    case = json.loads((directory / "test.json").read_text(encoding="utf-8"))
    if case.get("version") != 1 or not case.get("checkpoints"):
        raise ValueError(f"{directory}: test.json needs version 1 and non-empty checkpoints")
    previous = -1
    for checkpoint in case["checkpoints"]:
        turn = checkpoint.get("turn")
        if type(turn) is not int or turn <= previous:
            raise ValueError(f"{directory}: checkpoint turns must be increasing non-negative integers")
        previous = turn
        if not any(checkpoint.get(key) for key in ("blocks", "empty", "queries")):
            raise ValueError(f"{directory}: turn {turn} has no assertions")
        for block in checkpoint.get("blocks", []):
            validate_position(block.get("position"))
            if not isinstance(block.get("expect"), dict) or not block["expect"]:
                raise ValueError(f"{directory}: block assertions need a non-empty expect object")
        for position in checkpoint.get("empty", []):
            validate_position(position)
        for query in checkpoint.get("queries", []):
            endpoint = query.get("endpoint", "").split("?", 1)[0]
            if endpoint not in ("/status", "/block", "/blocks", "/power", "/structure", "/acceptors"):
                raise ValueError(f"{directory}: unsupported read-only query {endpoint!r}")
            if "equals" not in query or not isinstance(query.get("path"), str):
                raise ValueError(f"{directory}: queries need path and equals")
    return case


def validate_position(position):
    """只接受三个整数构成的网格坐标，避免错误配置被默认为原点。"""
    if not isinstance(position, list) or len(position) != 3 or any(type(v) is not int for v in position):
        raise ValueError(f"invalid block position: {position!r}")


def assert_subset(actual, expected, context):
    """递归比较声明的字段，忽略方块 ID 等与断言无关的运行时信息。"""
    if isinstance(expected, dict):
        if not isinstance(actual, dict):
            raise AssertionError(f"{context}: expected object {expected!r}, got {actual!r}")
        for key, value in expected.items():
            if key not in actual:
                raise AssertionError(f"{context}: missing field {key}")
            assert_subset(actual[key], value, f"{context}.{key}")
    elif isinstance(expected, list):
        if not isinstance(actual, list) or actual != expected:
            raise AssertionError(f"{context}: expected array {expected!r}, got {actual!r}")
        for index, (item, wanted) in enumerate(zip(actual, expected)):
            assert_subset(item, wanted, f"{context}[{index}]")
    elif isinstance(actual, bool) != isinstance(expected, bool) or actual != expected:
        raise AssertionError(f"{context}: expected {expected!r}, got {actual!r}")


def resolve_field(value, path):
    """按点分隔路径读取响应字段，数组用数字下标访问。"""
    for part in path.split(".") if path else []:
        value = value[int(part)] if isinstance(value, list) else value[part]
    return value


class DebugClient:
    """只连接本轮启动的本机无头服务，绕过系统 HTTP 代理。"""

    def __init__(self, port, timeout):
        """记录独立服务地址与请求超时。"""
        self.base = f"http://127.0.0.1:{port}"
        self.timeout = timeout
        self.opener = build_opener(ProxyHandler({}))

    def request(self, endpoint, method="GET", **params):
        """发送单个调试请求，并把 HTTP 业务错误视为测试失败。"""
        suffix = ("&" if "?" in endpoint else "?") + urlencode(params) if params else ""
        with self.opener.open(Request(self.base + endpoint + suffix, method=method), timeout=self.timeout) as response:
            body = json.load(response)
        if body.get("ok") is not True:
            raise AssertionError(f"{endpoint}: {body}")
        return body


def check_checkpoint(client, checkpoint):
    """验证回合数、指定位置的方块或空格，以及额外状态查询。"""
    turn = checkpoint["turn"]
    status = client.request("/status")
    assert_subset(status, {"simulation": {"turn": turn}}, f"turn {turn}")
    for block in checkpoint.get("blocks", []):
        position = block["position"]
        params = dict(zip(("x", "y", "z"), position))
        actual = client.request("/block", **params)["block"]
        assert_subset(actual, block["expect"], f"turn {turn}, block {position}")
    for position in checkpoint.get("empty", []):
        params = dict(zip(("x", "y", "z"), position))
        actual = client.request("/block", **params)["block"]
        if actual is not None:
            raise AssertionError(f"turn {turn}, {position}: expected empty, got {actual!r}")
    for query in checkpoint.get("queries", []):
        actual = resolve_field(client.request(query["endpoint"]), query["path"])
        assert_subset(actual, query["equals"], f"turn {turn}, {query['endpoint']} {query['path']}")


def run_case(client, name, case):
    """每个用例重新加载初始存档，按绝对回合检查；不保存模拟结果。"""
    client.request("/session/enter", "POST", name=name)
    client.request("/sim/begin", "POST")
    previous = 0
    for checkpoint in case["checkpoints"]:
        remaining = checkpoint["turn"] - previous
        while remaining:
            count = min(remaining, 1000)
            client.request("/sim/run", "POST", n=count)
            remaining -= count
        check_checkpoint(client, checkpoint)
        previous = checkpoint["turn"]


def run_suite(binary, root, cases, timeout):
    """在随机空闲端口启动自有服务，退出时仅清理该子进程。"""
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    with tempfile.TemporaryDirectory(prefix="oif-e2e-") as temporary:
        with open(Path(temporary) / "server.log", "w+", encoding="utf-8") as log:
            process = subprocess.Popen(
                [str(binary), f"--saves-dir={root}", f"--config={temporary}/config.ron", f"--debug-http={port}"],
                cwd=REPO, stdout=log, stderr=subprocess.STDOUT,
            )
            client = DebugClient(port, timeout)
            try:
                deadline = time.monotonic() + timeout
                while True:
                    if process.poll() is not None:
                        raise RuntimeError(f"debug server exited with code {process.returncode}")
                    try:
                        client.request("/status")
                        break
                    except OSError:
                        if time.monotonic() >= deadline:
                            raise TimeoutError("debug server startup timed out")
                        time.sleep(0.1)
                failed = 0
                for name, case in cases:
                    try:
                        run_case(client, name, case)
                        print(f"PASS {name}", flush=True)
                    except (AssertionError, KeyError, IndexError, ValueError, OSError) as error:
                        failed += 1
                        print(f"FAIL {name}: {error}", flush=True)
                print(f"{len(cases) - failed}/{len(cases)} cases passed")
                return 1 if failed else 0
            except Exception:
                log.flush()
                log.seek(0)
                print(log.read()[-8000:], file=sys.stderr)
                raise
            finally:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def main():
    """解析外部测试入口；配置检查模式无需编译或运行游戏。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--saves-dir", type=Path, default=REPO / "e2e/saves")
    parser.add_argument("--binary", type=Path, default=REPO / "target/debug/oif-debug-http")
    parser.add_argument("--case", action="append", help="只运行指定的顶层存档目录名，可重复")
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--validate-only", action="store_true", help="仅检查用例文件，不启动游戏")
    args = parser.parse_args()
    root = args.saves_dir.resolve()
    if not root.is_dir():
        parser.error(f"save collection does not exist: {root}")
    names = args.case if args.case is not None else sorted(p.parent.name for p in root.glob("*/test.json"))
    if not names:
        parser.error("no test cases found")
    if not args.timeout > 0:
        parser.error("--timeout must be positive")
    cases = []
    for name in names:
        if not name or Path(name).name != name or name in (".", ".."):
            parser.error(f"invalid save directory name: {name!r}")
        directory = (root / name).resolve()
        if directory.parent != root:
            parser.error(f"save directory escapes the collection: {name}")
        cases.append((name, read_case(directory)))
    if args.validate_only:
        print(f"Validated {len(cases)} standard Free save cases")
        return 0
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error(f"debug binary not found: {binary}; build it with cargo build --bin oif-debug-http")
    return run_suite(binary, root, cases, args.timeout)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError) as error:
        print(f"error: {error}", file=sys.stderr)
        sys.exit(1)
