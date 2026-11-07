"""验证性能截图检查不会接受黑帧，也不会把合法滤波和透明度当成画面内容。"""

import struct
import tempfile
import unittest
from pathlib import Path
import zlib

from perf_baseline import verify_capture


def png_chunk(kind, data):
    """生成带正确校验和的最小 PNG 数据块。"""
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def png_image(color, rows):
    """构造一像素宽的合法 RGB/RGBA PNG，保留调用者指定的逐行滤波。"""
    header = struct.pack(">IIBBBBB", 1, len(rows), 8, color, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", header)
            + png_chunk(b"IDAT", zlib.compress(b"".join(rows))) + png_chunk(b"IEND", b""))


class CaptureValidationTests(unittest.TestCase):
    """覆盖真实 RGB 内容、五类黑帧滤波、alpha 假阳性与未写完的文件。"""

    def test_filtered_black_rgb_and_opaque_alpha_are_rejected(self):
        """滤波字节和不透明 alpha 不能使全黑 RGB 通过验证。"""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "frame.png"
            for color, rows in [(2, [bytes([mode, 0, 0, 0]) for mode in range(5)]),
                                (6, [bytes([0, 0, 0, 0, 255])])]:
                path.write_bytes(png_image(color, rows))
                with self.assertRaisesRegex(RuntimeError, "black screenshot"):
                    verify_capture(path)

    def test_visible_color_and_up_filtered_rows_are_accepted(self):
        """后续行使用 Up 滤波全零时，首行的真实颜色仍证明画面非黑。"""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "frame.png"
            path.write_bytes(png_image(2, [bytes([0, 20, 30, 40]), bytes([2, 0, 0, 0])]))
            self.assertTrue(verify_capture(path))

    def test_incomplete_write_is_retried(self):
        """缺少末尾 IEND 的异步写入文件须继续等待而非当成完整截图。"""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "frame.png"
            path.write_bytes(png_image(2, [bytes([0, 20, 30, 40])])[:-12])
            self.assertFalse(verify_capture(path))


if __name__ == "__main__":
    unittest.main()
