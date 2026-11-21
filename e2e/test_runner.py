"""验证外部用例的配置与回合执行语义，不启动游戏或 GPU。"""

import json
from pathlib import Path
import tempfile
import unittest

from run import assert_subset, read_case, resolve_field, run_case


class RecordingClient:
    """记录请求，并用精确回合计数检查多检查点是否延续同一个模拟。"""

    def __init__(self):
        """建立空的请求记录和回合状态。"""
        self.calls = []
        self.turn = 0

    def request(self, endpoint, method="GET", **params):
        """模拟当前用例需要的少量服务响应。"""
        self.calls.append((endpoint, method, params))
        if endpoint == "/session/enter":
            self.turn = 0
        if endpoint == "/sim/run":
            self.turn += params["n"]
        return {"ok": True, "simulation": {"turn": self.turn}, "block": None}


class RunnerTests(unittest.TestCase):
    """覆盖容易让测试假通过的断言和检查点配置。"""

    def test_checkpoints_use_absolute_turns_without_resetting_the_world(self):
        """第 1、3 回合检查必须依次推进 1、2 回合，每个新用例重新加载。"""
        client = RecordingClient()
        case = {"checkpoints": [{"turn": 1, "empty": [[0, 1, 0]]}, {"turn": 3, "empty": [[0, 1, 0]]}]}
        run_case(client, "first", case)
        self.assertEqual([params["n"] for endpoint, _, params in client.calls if endpoint == "/sim/run"], [1, 2])
        self.assertEqual(sum(endpoint == "/sim/begin" for endpoint, _, _ in client.calls), 1)
        run_case(client, "second", case)
        self.assertEqual(client.turn, 3)
        self.assertEqual(sum(endpoint == "/session/enter" for endpoint, _, _ in client.calls), 2)

    def test_block_assertions_fail_for_missing_blocks_fields_and_wrong_values(self):
        """空格、缺字段或错类型不能冒充通过，额外运行时字段不影响断言。"""
        for actual in [None, {}, {"kind": "Wire"}]:
            with self.assertRaises(AssertionError):
                assert_subset(actual, {"kind": "Platform"}, "block")
        for actual, expected in [(True, 1), (0, False), ([True], [1])]:
            with self.assertRaises(AssertionError):
                assert_subset(actual, expected, "field")
        assert_subset({"kind": "Platform", "id": 123}, {"kind": "Platform"}, "block")
        self.assertEqual(resolve_field({"acceptors": [{"count": 2}]}, "acceptors.0.count"), 2)

    def test_invalid_or_empty_expectations_are_rejected(self):
        """拒绝空检查点和重复或倒序回合，避免无效用例获得 PASS。"""
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            (directory / "meta.json").write_text('{"version":1,"kind":"free"}')
            (directory / "blocks.bin").write_bytes(b"OIF\x00\x01\x00" + bytes(16))
            for checkpoints in [[], [{"turn": 0}], [{"turn": -1, "empty": [[0, 0, 0]]}],
                                [{"turn": 1, "empty": [[0, 0, 0]]}, {"turn": 1, "empty": [[0, 0, 0]]}]]:
                (directory / "test.json").write_text(json.dumps({"version": 1, "checkpoints": checkpoints}))
                with self.assertRaises(ValueError):
                    read_case(directory)
            (directory / "test.json").write_text(json.dumps({"version": 1, "checkpoints": [
                {"turn": 0, "empty": [[0, 0, 0]]}, {"turn": 2, "queries": [
                    {"endpoint": "/acceptors", "path": "acceptors.0.count", "equals": 1},
                ]},
            ]}))
            self.assertEqual(len(read_case(directory)["checkpoints"]), 2)


if __name__ == "__main__":
    unittest.main()
