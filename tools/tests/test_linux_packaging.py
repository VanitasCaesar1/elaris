import tempfile
import unittest
from pathlib import Path

from tools.elaris_cli import packaging


class RuntimeLoadedLibraries(unittest.TestCase):
    def test_bundled_ffmpeg_sonames_are_found_without_duplicates(self):
        with tempfile.TemporaryDirectory() as temp:
            lagom, vcpkg = Path(temp, "lagom"), Path(temp, "vcpkg")
            lagom.mkdir()
            vcpkg.mkdir()
            for name in (
                "libavcodec-ladybird.so",
                "libavcodec-ladybird.so.63",
                "libavcodec-ladybird.so.63.1.102",
                "libswresample-ladybird.so.6",
                "libavutil-ladybird.so.61",
                "libavif.so.16",
            ):
                Path(vcpkg, name).touch()
            Path(lagom, "libavutil-ladybird.so.61").touch()

            found = packaging._runtime_loaded_libraries([lagom, vcpkg])

            self.assertEqual(
                sorted(path.name for path in found),
                ["libavcodec-ladybird.so.63", "libavutil-ladybird.so.61", "libswresample-ladybird.so.6"],
            )
            self.assertIn(Path(lagom, "libavutil-ladybird.so.61"), found)


if __name__ == "__main__":
    unittest.main()
