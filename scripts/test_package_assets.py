"""验证发行资源排除作者方案，同时保留谜题及其他游戏资源。"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from package_assets import copy_assets


# 打包测试只操作临时资源，不会删除作者或玩家的真实方案。
class PackageAssetsTests(unittest.TestCase):
    """覆盖桌面与 Android 共用复制，以及 Web 发布前过滤。"""

    def setUp(self):
        """创建带作者测试方案的独立资源树。"""
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "source"
        self.puzzle = self.source / "levels/lesson"
        self.solution = self.puzzle / "solutions/test"
        self.solution.mkdir(parents=True)
        (self.puzzle / "meta.json").write_text(json.dumps({"kind": "puzzle"}))
        (self.puzzle / "blocks.bin").write_bytes(b"puzzle")
        (self.puzzle / "skybox.png").write_bytes(b"sky")
        (self.solution / "meta.json").write_text(json.dumps({"kind": "solution"}))
        (self.solution / "blocks.bin").write_bytes(b"player test")
        (self.source / "levels/config.ron").write_text("author settings")
        free = self.source / "levels/test-free"
        free.mkdir()
        (free / "meta.json").write_text(json.dumps({"kind": "free"}))
        (free / "blocks.bin").write_bytes(b"free test")
        (self.source / "other-resource.bin").write_bytes(b"game asset")

    def assert_filtered(self, assets):
        """确认只分发谜题，源测试方案仍完整保留。"""
        self.assertEqual((assets / "levels/lesson/blocks.bin").read_bytes(), b"puzzle")
        self.assertEqual((assets / "levels/lesson/skybox.png").read_bytes(), b"sky")
        self.assertFalse((assets / "levels/lesson/solutions").exists())
        self.assertFalse((assets / "levels/test-free").exists())
        self.assertFalse((assets / "levels/config.ron").exists())
        self.assertEqual((assets / "other-resource.bin").read_bytes(), b"game asset")
        self.assertEqual((self.solution / "blocks.bin").read_bytes(), b"player test")

    def test_copy_excludes_solutions_and_keeps_source_untouched(self):
        """桌面和 Android 打包副本不包含测试解法。"""
        destination = self.root / "packaged"
        copy_assets(self.source, destination)
        self.assert_filtered(destination)

    def test_repack_removes_old_solutions_from_destination(self):
        """重复打包不会残留旧输出中曾经夹带的解法。"""
        destination = self.root / "packaged"
        stale = destination / "levels/lesson/solutions/stale"
        stale.mkdir(parents=True)
        (stale / "meta.json").write_text("stale")
        copy_assets(self.source, destination)
        self.assert_filtered(destination)

    def test_trunk_filters_staging_before_publish(self):
        """Web 钩子仅清理暂存副本，直接 Trunk 构建同样不泄露方案。"""
        import shutil

        staging = self.root / "web-staging"
        shutil.copytree(self.source, staging / "assets")
        subprocess.run(
            [sys.executable, str(Path(__file__).with_name("package_assets.py")), "trunk"],
            env={**os.environ, "TRUNK_STAGING_DIR": str(staging)}, check=True,
        )
        self.assert_filtered(staging / "assets")


if __name__ == "__main__":
    unittest.main()
