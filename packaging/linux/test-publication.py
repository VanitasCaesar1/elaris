#!/usr/bin/env python3
"""Exercise TUF publication ordering and failure isolation with disposable keys."""

import base64
import hashlib
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest


ROOT = Path(__file__).resolve().parents[2]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


init_root = load("init_tuf_root", ROOT / "packaging/linux/init-tuf-root.py")
stage_tuf = load("stage_tuf", ROOT / "packaging/linux/stage-tuf.py")
publish_tuf = load("publish_tuf", ROOT / "packaging/linux/publish-tuf.py")


class PreconditionFailed(Exception):
    pass


class MemoryStore:
    """Small S3-like store implementing immutable writes and timestamp CAS."""

    def __init__(self):
        self.files = {}
        self.concurrent_writer = None

    @staticmethod
    def etag(data):
        return hashlib.sha256(data).hexdigest()

    def get(self, name):
        data = self.files.get(name)
        return (data, self.etag(data)) if data is not None else (None, None)

    def latest_root(self):
        roots = [
            name for name in self.files
            if name.startswith("metadata/") and name.endswith(".root.json")
        ]
        if not roots:
            return None
        newest = max(roots, key=lambda name: int(name.split("/")[-1].split(".", 1)[0]))
        return self.files[newest]

    def immutable(self, name, path):
        data = path.read_bytes()
        existing = self.files.get(name)
        if existing is not None and existing != data:
            raise ValueError(f"Immutable object conflict: {name}")
        self.files.setdefault(name, data)

    def verify_immutable(self, name, checksum, length):
        data = self.files.get(name)
        if data is None:
            return False
        if hashlib.sha256(data).digest() != base64.b64decode(checksum) or len(data) != length:
            raise ValueError(f"Immutable object conflict: {name}")
        return True

    def put(self, name, path, etag):
        if name == "metadata/timestamp.json" and self.concurrent_writer is not None:
            self.files.update(self.concurrent_writer.files)
            self.concurrent_writer = None
        existing = self.files.get(name)
        if (etag is None and existing is not None) or (
            etag is not None and (existing is None or self.etag(existing) != etag)
        ):
            raise PreconditionFailed("conditional metadata update lost a race")
        self.files[name] = path.read_bytes()


class PublicationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.keys = self.directory / "keys"
        init_root.initialise(self.keys)
        self.root = self.keys / "root.json"
        self.store = MemoryStore()

    def artifact(self, version, arch="x86_64", machine=None):
        name = f"Elaris-{version}-linux-{arch}.AppImage"
        path = self.directory / name
        header = bytearray(64)
        header[:7] = b"\x7fELF\x02\x01\x01"
        header[8:11] = b"AI\x02"
        header[18:20] = {"x86_64": 62, "aarch64": 183}[machine or arch].to_bytes(2, "little")
        path.write_bytes(header + b"disposable non-executable fixture")
        return path

    def stage(self, destination, artifact=None, previous=None, arch="x86_64", generation=1):
        stage_tuf.stage(SimpleNamespace(
            destination=destination,
            root=self.root,
            targets=self.keys / "targets.pem",
            snapshot=self.keys / "snapshot.pem",
            timestamp=self.keys / "timestamp.pem",
            previous=previous,
            artifact=artifact,
            arch=arch,
            channel="alpha",
            minimum_generation=generation,
        ))
        return destination

    def publish(self, repository, arch="x86_64"):
        publish_tuf.publish(self.store, repository, self.root, arch, "alpha", lambda *_: None)

    def test_release_order_uses_semver_prerelease_precedence(self):
        from_alpha_five = publish_tuf.version_key("Elaris-0.1.0-alpha.5-linux-x86_64.AppImage")
        from_alpha_six = publish_tuf.version_key("Elaris-0.1.0-alpha.6-linux-x86_64.AppImage")
        beta_one = publish_tuf.version_key("Elaris-0.1.0-beta.1-linux-x86_64.AppImage")
        stable = publish_tuf.version_key("Elaris-0.1.0-linux-x86_64.AppImage")
        self.assertLess(from_alpha_five, from_alpha_six)
        self.assertLess(from_alpha_six, beta_one)
        self.assertLess(beta_one, stable)

    def test_bootstrap_refresh_and_timestamp_is_published_last(self):
        first = self.stage(self.directory / "first", self.artifact("0.1.0-alpha.6"))
        self.publish(first)
        timestamp = self.store.files["metadata/timestamp.json"]
        self.assertIn("metadata/1.root.json", self.store.files)
        self.assertTrue(any(name.endswith(".targets.json") for name in self.store.files))

        refresh = self.stage(self.directory / "refresh", previous=first, generation=2)
        self.publish(refresh)
        current = self.store.files["metadata/timestamp.json"]
        self.assertNotEqual(timestamp, current)
        signed = publish_tuf.Metadata.from_bytes(current).signed
        self.assertGreater(signed.version, 1)
        self.assertIn(f"metadata/{signed.snapshot_meta.version}.snapshot.json", self.store.files)

    def test_corrupt_artifact_is_rejected_before_any_remote_write(self):
        repository = self.stage(self.directory / "corrupt", self.artifact("0.1.0-alpha.6"))
        target = next((repository / "targets").iterdir())
        target.write_bytes(target.read_bytes() + b"corruption")
        with self.assertRaises(Exception):
            self.publish(repository)
        self.assertEqual(self.store.files, {})

    def test_wrong_architecture_cannot_be_staged(self):
        artifact = self.artifact("0.1.0-alpha.6", "aarch64", machine="x86_64")
        with self.assertRaisesRegex(ValueError, "wrong architecture"):
            self.stage(self.directory / "wrong-arch", artifact, arch="aarch64")

    def test_equal_generation_cannot_replace_published_metadata(self):
        repository = self.stage(self.directory / "same", self.artifact("0.1.0-alpha.6"))
        self.publish(repository)
        with self.assertRaisesRegex(ValueError, "newer or equal"):
            self.publish(repository)

    def test_root_change_is_rejected_without_advancing_the_feed(self):
        first = self.stage(self.directory / "root-baseline", self.artifact("0.1.0-alpha.6"))
        self.publish(first)
        timestamp = self.store.files["metadata/timestamp.json"]
        self.root.write_bytes(self.root.read_bytes() + b"\n")
        changed_root = self.stage(
            self.directory / "changed-root", self.artifact("0.1.0-alpha.7"), first, generation=2
        )
        with self.assertRaisesRegex(ValueError, "root changes"):
            self.publish(changed_root)
        self.assertEqual(self.store.files["metadata/timestamp.json"], timestamp)

    def test_compare_and_swap_preserves_concurrent_publication(self):
        baseline = self.stage(self.directory / "baseline", self.artifact("0.1.0-alpha.6"))
        self.publish(baseline)

        candidate = self.stage(
            self.directory / "candidate", self.artifact("0.1.0-alpha.7"), baseline, generation=10
        )
        rival_repository = self.stage(
            self.directory / "rival", self.artifact("0.1.0-alpha.8"), baseline, generation=11
        )
        rival = MemoryStore()
        rival.files.update(self.store.files)
        publish_tuf.publish(rival, rival_repository, self.root, "x86_64", "alpha", lambda *_: None)
        self.store.concurrent_writer = rival

        with self.assertRaises(PreconditionFailed):
            self.publish(candidate)
        self.assertEqual(
            self.store.files["metadata/timestamp.json"],
            rival.files["metadata/timestamp.json"],
        )
        current = publish_tuf.Metadata.from_bytes(self.store.files["metadata/timestamp.json"]).signed
        self.assertEqual(current.version, 11)


if __name__ == "__main__":
    unittest.main()
