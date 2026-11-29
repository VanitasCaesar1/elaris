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


class SystemLibraries(unittest.TestCase):
    def test_fontconfig_is_left_to_the_system(self):
        with tempfile.TemporaryDirectory() as root:
            build, bundle = Path(root, "build"), Path(root, "lib")
            build.mkdir()
            for name in ("libfontconfig.so.1", "libfreetype.so.6"):
                Path(build, name).touch()
            binary = Path(root, "elaris")
            binary.touch()
            needed = {binary: ["libfontconfig.so.1", "libfreetype.so.6"]}
            originals = packaging._linux_search_directories, packaging._elf_needed
            packaging._linux_search_directories = lambda: [build]
            packaging._elf_needed = lambda path: needed.get(path, [])
            try:
                copied = packaging._copy_linux_libraries([binary], bundle)
            finally:
                packaging._linux_search_directories, packaging._elf_needed = originals

            self.assertEqual(copied, ["libfreetype.so.6"])
            self.assertFalse(Path(bundle, "libfontconfig.so.1").exists())


if __name__ == "__main__":
    unittest.main()
