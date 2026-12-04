#!/usr/bin/env python3
"""Stage one signed Linux TUF generation. This command never publishes."""

import argparse
from contextlib import contextmanager
from datetime import datetime, timedelta, timezone
import fcntl
import os
from pathlib import Path
import re
import shutil
import tempfile

from securesystemslib.signer import CryptoSigner
from tuf.api.metadata import MetaFile, Metadata, Snapshot, TargetFile, Targets, Timestamp

ROLES = ("targets", "snapshot", "timestamp")
NAME = re.compile(r"Elaris-(\d+\.\d+\.\d+(?:-(?:alpha|beta)\.[1-9]\d*)?)-linux-(x86_64|aarch64)\.AppImage")


@contextmanager
def workspace_lock(previous, destination):
    directory = (previous if previous else destination).parent
    fd = os.open(directory / ".elaris-tuf.lock", os.O_CREAT | os.O_NOFOLLOW | os.O_RDWR, 0o600)
    with os.fdopen(fd):
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def stage(args):
    if args.destination.exists():
        raise ValueError("The staging destination must be new")
    root = Metadata.from_file(str(args.root))
    root.verify_delegate("root", root)
    now = datetime.now(timezone.utc)
    if root.signed.is_expired(now):
        raise ValueError("Trusted root has expired")
    keys = {}
    for role in ROLES:
        public_ids = root.signed.roles[role].keyids
        if len(public_ids) != 1 or root.signed.roles[role].threshold != 1:
            raise ValueError(f"The staging tool requires one signing key for {role}")
        keys[role] = CryptoSigner.from_priv_key_uri(
            f"file2:{getattr(args, role).resolve()}", root.signed.keys[public_ids[0]]
        )

    def signed(role, metadata):
        wrapper = Metadata(metadata)
        wrapper.sign(keys[role])
        root.verify_delegate(role, wrapper)
        return wrapper.to_bytes()

    with workspace_lock(args.previous, args.destination):
        versions = dict.fromkeys(ROLES, 0)
        targets = {}
        if args.previous:
            metadata = args.previous / "metadata"
            prior_roles = {}
            reference = None
            for role in reversed(ROLES):
                if reference and root.signed.consistent_snapshot:
                    path = metadata / f"{reference.version}.{role}.json"
                else:
                    path = metadata / f"{role}.json"
                if reference:
                    with path.open("rb") as stream:
                        reference.verify_length_and_hashes(stream)
                prior = Metadata.from_file(str(path))
                root.verify_delegate(role, prior)
                if reference and reference.version != prior.signed.version:
                    raise ValueError(f"Previous {role} version does not match its signed reference")
                prior_roles[role] = prior.signed
                versions[role] = prior.signed.version
                if role == "timestamp":
                    reference = prior.signed.snapshot_meta
                elif role == "snapshot":
                    reference = prior.signed.meta["targets.json"]
            targets = dict(prior_roles["targets"].targets)
            for name, item in targets.items():
                custom = item.unrecognized_fields.get("custom", {})
                if custom.get("architecture") != args.arch or custom.get("channel") != args.channel:
                    raise ValueError(f"Previous repository has a foreign target: {name}")
        artifact = args.artifact
        if artifact:
            match = NAME.fullmatch(artifact.name)
            if not match:
                raise ValueError("Unexpected AppImage name")
            version, arch = match.groups()
            channel = version.split("-")[1].split(".")[0] if "-" in version else "stable"
            if (channel, arch) != (args.channel, args.arch):
                raise ValueError("Artifact does not match the requested channel and architecture")
            with artifact.open("rb") as stream:
                header = stream.read(20)
            if (not header.startswith(b"\x7fELF\x02\x01\x01") or header[8:11] != b"AI\x02"
                    or int.from_bytes(header[18:20], "little") != {"x86_64": 62, "aarch64": 183}[arch]):
                raise ValueError("Artifact runtime has the wrong architecture or format")
            def precedence(value):
                core, _, pre = value.partition("-")
                return (*map(int, core.split(".")), int(not pre), int(pre.partition(".")[2] or 0))
            if targets and precedence(version) <= max(
                precedence(target.unrecognized_fields["custom"]["version"]) for target in targets.values()
            ):
                raise ValueError("Artifact version is not newer than the previous generation")
            target = TargetFile.from_file(artifact.name, str(artifact), ["sha256"])
            if not 0 < target.length <= 2 * 1024 * 1024 * 1024:
                raise ValueError("Artifact exceeds the updater size limit")
            target.unrecognized_fields["custom"] = {
                "platform": "linux", "architecture": arch, "channel": channel, "version": version,
            }
            targets[artifact.name] = target
        elif not targets:
            raise ValueError("A refresh requires an existing signed repository")
        if versions["targets"] == 0 and args.previous:
            raise ValueError("A previous repository must have a versioned targets role")

        generation = max(max(versions.values()) + 1, args.minimum_generation)
        with tempfile.TemporaryDirectory(dir=args.destination.parent) as directory:
            output = Path(directory) / "repository"
            metadata = output / "metadata"
            metadata.mkdir(parents=True)
            if args.previous:
                for item in (args.previous / "metadata").glob("*.json"):
                    shutil.copy2(item, metadata)
            (output / "targets").mkdir()
            if artifact:
                names = target.get_prefixed_paths() if root.signed.consistent_snapshot else [target.path]
                for name in names:
                    shutil.copyfile(artifact, output / "targets" / name)
                    with (output / "targets" / name).open("rb") as stream:
                        target.verify_length_and_hashes(stream)
            for entry in targets.values():
                names = entry.get_prefixed_paths() if root.signed.consistent_snapshot else [entry.path]
                for name in names:
                    if Path(name).name != name:
                        raise ValueError("Expected a single-component AppImage name")
                    path = output / "targets" / name
                    if not path.is_file():
                        continue
                    with path.open("rb") as stream:
                        entry.verify_length_and_hashes(stream)
            shutil.copyfile(args.root, metadata / f"{root.signed.version}.root.json")
            target_role = signed("targets", Targets(
                version=generation, expires=now + timedelta(days=30), targets=targets,
            ))
            snapshot = signed("snapshot", Snapshot(
                version=generation, expires=now + timedelta(days=7),
                meta={"targets.json": MetaFile.from_data(generation, target_role, ["sha256"])},
            ))
            timestamp = signed("timestamp", Timestamp(
                version=generation, expires=now + timedelta(days=1),
                snapshot_meta=MetaFile.from_data(generation, snapshot, ["sha256"]),
            ))
            for role, data in zip(ROLES, (target_role, snapshot, timestamp)):
                (metadata / f"{role}.json").write_bytes(data)
                if root.signed.consistent_snapshot and role != "timestamp":
                    (metadata / f"{generation}.{role}.json").write_bytes(data)
            output.rename(args.destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--channel", required=True, choices=["alpha", "beta", "stable"])
    parser.add_argument("--arch", required=True, choices=["x86_64", "aarch64"])
    parser.add_argument("--artifact", type=Path)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--minimum-generation", type=int, default=1)
    for name in ROLES:
        parser.add_argument(f"--{name}", type=Path, required=True, help="private PEM file")
    stage(parser.parse_args())
