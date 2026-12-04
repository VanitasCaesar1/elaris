#!/usr/bin/env python3
"""Verify a staged TUF generation and switch the live timestamp with S3 CAS."""

import argparse
import base64
from datetime import datetime, timezone
import hashlib
from pathlib import Path
import re
import subprocess

from tuf.api.metadata import Metadata

MAX_METADATA = 1024 * 1024
TARGET = re.compile(r"Elaris-(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta)\.([1-9]\d*))?-linux-(x86_64|aarch64)\.AppImage")


def version_key(name):
    match = TARGET.fullmatch(name)
    if not match:
        raise ValueError("Unexpected target name")
    major, minor, patch, channel, ordinal, _ = match.groups()
    prerelease = {"alpha": 0, "beta": 1, None: 2}[channel]
    return int(major), int(minor), int(patch), prerelease, int(ordinal or 0)


def read_role(path, root, role):
    if path.stat().st_size > MAX_METADATA:
        raise ValueError(f"Oversized {role}")
    metadata = Metadata.from_file(str(path))
    root.verify_delegate(role, metadata)
    if metadata.signed.is_expired(datetime.now(timezone.utc)):
        raise ValueError(f"Expired {role}")
    return metadata.signed


def verify_generation(repository, root_path, arch, channel):
    if root_path.stat().st_size > MAX_METADATA:
        raise ValueError("Oversized trusted root")
    root = Metadata.from_file(str(root_path))
    root.verify_delegate("root", root)
    if root.signed.is_expired(datetime.now(timezone.utc)) or not root.signed.consistent_snapshot:
        raise ValueError("Publication requires an unexpired consistent-snapshot trust root")
    directory = repository / "metadata"
    root_name = f"{root.signed.version}.root.json"
    if (directory / root_name).read_bytes() != root_path.read_bytes():
        raise ValueError("Staged root differs from configured trust root")
    timestamp_path = directory / "timestamp.json"
    timestamp = read_role(timestamp_path, root, "timestamp")
    snapshot_path = directory / f"{timestamp.snapshot_meta.version}.snapshot.json"
    with snapshot_path.open("rb") as file:
        timestamp.snapshot_meta.verify_length_and_hashes(file)
    snapshot = read_role(snapshot_path, root, "snapshot")
    target_role = snapshot.meta["targets.json"]
    targets_path = directory / f"{target_role.version}.targets.json"
    with targets_path.open("rb") as file:
        target_role.verify_length_and_hashes(file)
    targets = read_role(targets_path, root, "targets")
    if snapshot.version != timestamp.snapshot_meta.version or targets.version != target_role.version:
        raise ValueError("Staged role versions disagree")
    if not targets.targets:
        raise ValueError("An update feed must contain an authenticated release")
    files = {}
    versions = {}
    missing = {}
    for name, target in targets.targets.items():
        match = TARGET.fullmatch(name)
        custom = target.unrecognized_fields.get("custom", {})
        if not match:
            raise ValueError("Unexpected target name")
        major, minor, patch, pre, ordinal, cpu = match.groups()
        version = f"{major}.{minor}.{patch}" + (f"-{pre}.{ordinal}" if pre else "")
        if cpu != arch or (pre or "stable") != channel or custom != {
            "platform": "linux", "architecture": arch, "channel": channel, "version": version,
        }:
            raise ValueError("Target metadata does not match the destination repository")
        if not 0 < target.length <= 2 * 1024 * 1024 * 1024:
            raise ValueError("Invalid target length")
        for stored in target.get_prefixed_paths():
            if Path(stored).name != stored:
                raise ValueError("Invalid target path")
            path = repository / "targets" / stored
            if not path.is_file():
                missing[stored] = (name, target.length, target.hashes["sha256"])
                continue
            with path.open("rb") as file:
                target.verify_length_and_hashes(file)
                file.seek(0)
                header = file.read(20)
            machine = {"x86_64": 62, "aarch64": 183}[arch]
            if (header[:7] != b"\x7fELF\x02\x01\x01" or header[8:11] != b"AI\x02"
                    or int.from_bytes(header[18:20], "little") != machine):
                raise ValueError("Artifact architecture does not match its metadata")
            files[f"targets/{stored}"] = path
        versions[name] = target.hashes["sha256"]
    for path in (directory / root_name, snapshot_path, targets_path):
        files[f"metadata/{path.name}"] = path
    return root, timestamp, timestamp_path, files, versions, missing


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as file:
        for data in iter(lambda: file.read(1024 * 1024), b""):
            sha.update(data)
    return base64.b64encode(sha.digest()).decode("ascii")


class S3:
    def __init__(self, bucket, prefix):
        import boto3
        self.client = boto3.client("s3")
        self.bucket = bucket
        self.prefix = prefix

    def get(self, name):
        from botocore.exceptions import ClientError
        try:
            response = self.client.get_object(Bucket=self.bucket, Key=self.prefix + name)
        except ClientError as error:
            if error.response["Error"]["Code"] == "NoSuchKey":
                return None, None
            raise
        with response["Body"] as stream:
            data = stream.read(MAX_METADATA + 1)
        if len(data) > MAX_METADATA:
            raise ValueError("Remote metadata exceeds its size limit")
        return data, response["ETag"]

    def latest_root(self):
        roots = []
        paginator = self.client.get_paginator("list_objects_v2")
        for page in paginator.paginate(Bucket=self.bucket, Prefix=self.prefix + "metadata/"):
            for item in page.get("Contents", []):
                match = re.fullmatch(r"\d+\.root\.json", Path(item["Key"]).name)
                if match:
                    roots.append(item["Key"])
        if not roots:
            return None
        key = max(roots, key=lambda value: int(Path(value).name.split(".", 1)[0]))
        return self.get(key.removeprefix(self.prefix))[0]

    def immutable(self, name, path):
        from botocore.exceptions import ClientError
        checksum = digest(path)
        if self.verify_immutable(name, checksum, path.stat().st_size):
            return
        try:
            self.put(name, path, None, checksum, "public,max-age=31536000,immutable")
        except ClientError as error:
            if error.response["ResponseMetadata"]["HTTPStatusCode"] != 412:
                raise
            if not self.verify_immutable(name, checksum, path.stat().st_size):
                raise ValueError(f"Immutable object conflict: {name}") from error

    def verify_immutable(self, name, checksum, length):
        from botocore.exceptions import ClientError
        try:
            existing = self.client.head_object(
                Bucket=self.bucket, Key=self.prefix + name, ChecksumMode="ENABLED"
            )
        except ClientError as error:
            status = error.response["ResponseMetadata"]["HTTPStatusCode"]
            if status == 404:
                return False
            raise
        if existing.get("ChecksumSHA256") != checksum or existing["ContentLength"] != length:
            raise ValueError(f"Immutable object conflict: {name}")
        return True

    def put(self, name, path, etag, checksum=None, cache="no-cache"):
        condition = {"IfMatch": etag} if etag else {"IfNoneMatch": "*"}
        with path.open("rb") as file:
            self.client.put_object(
                Bucket=self.bucket, Key=self.prefix + name, Body=file,
                ContentLength=path.stat().st_size, ChecksumSHA256=checksum or digest(path),
                CacheControl=cache, ContentType={".json": "application/json", ".xml": "application/rss+xml"}.get(Path(name).suffix, "application/octet-stream"),
                **condition,
            )


def verify_release(tag, asset, sha256, repo):
    import json
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-(?:alpha|beta)\.[0-9]+)?", tag):
        raise ValueError("Expected an Elaris release tag")
    release = json.loads(subprocess.check_output(["gh", "api", f"repos/{repo}/releases/tags/{tag}"]))
    if release["draft"] or not release.get("immutable"):
        raise ValueError("The binary must come from an immutable, published GitHub Release")
    entry = next((item for item in release["assets"] if item["name"] == asset), None)
    if not entry or entry.get("digest") != f"sha256:{sha256}":
        raise ValueError("The released AppImage digest differs from signed publisher metadata")


def snapshot_targets_version(repository, timestamp):
    path = repository / "metadata" / f"{timestamp.snapshot_meta.version}.snapshot.json"
    return Metadata.from_file(str(path)).signed.meta["targets.json"].version

def publish(store, repository, root_path, arch, channel, verify_new_release):
    root, timestamp, timestamp_path, files, versions, missing = verify_generation(
        repository, root_path, arch, channel
    )
    latest_root = store.latest_root()
    if latest_root is not None and latest_root != root_path.read_bytes():
        raise ValueError("TUF root changes require a separately validated root-rotation publication")
    previous, etag = store.get("metadata/timestamp.json")
    prior_versions = {}
    if previous is not None:
        old = Metadata.from_bytes(previous)
        root.verify_delegate("timestamp", old)
        if timestamp.version <= old.signed.version:
            raise ValueError("Refusing to overwrite newer or equal live metadata")
        old_snapshot, _ = store.get(f"metadata/{old.signed.snapshot_meta.version}.snapshot.json")
        old.signed.snapshot_meta.verify_length_and_hashes(old_snapshot)
        old_snapshot = Metadata.from_bytes(old_snapshot)
        root.verify_delegate("snapshot", old_snapshot)
        reference = old_snapshot.signed.meta["targets.json"]
        old_targets, _ = store.get(f"metadata/{reference.version}.targets.json")
        reference.verify_length_and_hashes(old_targets)
        old_targets = Metadata.from_bytes(old_targets)
        root.verify_delegate("targets", old_targets)
        if (old_snapshot.signed.version != old.signed.snapshot_meta.version
                or old_targets.signed.version != reference.version):
            raise ValueError("Live role versions disagree")
        if (timestamp.snapshot_meta.version <= old_snapshot.signed.version
                or snapshot_targets_version(repository, timestamp) <= old_targets.signed.version):
            raise ValueError("Refusing to overwrite newer or equal snapshot and targets metadata")
        prior_versions = {name: entry.hashes["sha256"] for name, entry in old_targets.signed.targets.items()}
        if any(versions.get(name) != value for name, value in prior_versions.items()):
            raise ValueError("The generation removes or substitutes a previously published binary")
        prior_files = {
            path: (name, entry.length, entry.hashes["sha256"])
            for name, entry in old_targets.signed.targets.items()
            for path in entry.get_prefixed_paths()
        }
        for path, (name, length, sha256) in missing.items():
            if prior_files.get(path) != (name, length, sha256) or not store.verify_immutable(
                f"targets/{path}", base64.b64encode(bytes.fromhex(sha256)).decode("ascii"), length
            ):
                raise ValueError(f"A retained target is unavailable or changed: {name}")
        added = set(versions) - set(prior_versions)
        if added and any(
            version_key(name) <= max(map(version_key, prior_versions)) for name in added
        ):
            raise ValueError("A new target is not newer than the current feed")
    elif missing:
        raise ValueError("The initial repository must include every AppImage target")
    for name, value in versions.items():
        if name not in prior_versions:
            verify_new_release(name, value)
    for name, path in files.items():
        store.immutable(name, path)
    store.put("metadata/timestamp.json", timestamp_path, etag)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--arch", choices=["x86_64", "aarch64"], required=True)
    parser.add_argument("--channel", choices=["alpha", "beta", "stable"], required=True)
    parser.add_argument("--bucket")
    parser.add_argument("--github-repository", default="elarisbrowser/elaris")
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    if args.publish:
        import os
        if not args.bucket or os.environ.get("ELARIS_ALLOW_FEED_PUBLICATION") != "approved":
            parser.error("publication requires an approved destination and explicit opt-in")
        store = S3(args.bucket, f"updates/linux/{args.channel}/{args.arch}/")
        publish(store, args.repository, args.root, args.arch, args.channel, lambda name, sha: verify_release(
            "v" + name.removeprefix("Elaris-").rsplit("-linux-", 1)[0], name, sha, args.github_repository
        ))
    else:
        result = verify_generation(args.repository, args.root, args.arch, args.channel)
        if result[-1]:
            raise ValueError("A local dry run requires all referenced target files")
        print("Verified the staged repository. No remote writes performed.")
