#!/usr/bin/env python3
"""Verify a staged Sparkle feed and publish it with a conditional object write."""

import argparse
import base64
import importlib.util
import os
from pathlib import Path
import plistlib
import re
import subprocess
import tempfile
from urllib.parse import urlsplit
from xml.etree import ElementTree

NS = "{http://www.andymatuschak.org/xml-namespaces/sparkle}"
LIMIT = 1024 * 1024
NAME = re.compile(r"Elaris-(\d+\.\d+\.\d+-alpha\.[1-9]\d*)-macos-arm64\.dmg")


def feed_entry(source):
    if source.stat().st_size > LIMIT:
        raise ValueError("Oversized appcast")
    items = ElementTree.parse(source).findall("./channel/item")
    if len(items) != 1:
        raise ValueError("Expected exactly one item in the staged appcast")
    item = items[0]
    version = item.findtext(NS + "version")
    enclosure = item.find("enclosure")
    if version is None or not re.fullmatch(r"[0-9]+(?:\.[0-9]+){2}", version) or enclosure is None:
        raise ValueError("Invalid Sparkle build version or enclosure")
    return tuple(map(int, version.split("."))), item.findtext(NS + "shortVersionString"), enclosure.attrib


def validate_dmg_bundle(dmg, version, build, feed_url, public_key):
    with tempfile.TemporaryDirectory(prefix="elaris-dmg-check-") as directory:
        mount = Path(directory) / "mount"
        mount.mkdir()
        subprocess.run([
            "hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen",
            "-mountpoint", mount, dmg,
        ], check=True, stdout=subprocess.DEVNULL)
        try:
            info_path = mount / "Elaris.app/Contents/Info.plist"
            with info_path.open("rb") as file:
                info = plistlib.load(file)
            if (
                info.get("CFBundleIdentifier") != "org.elarisbrowser.Elaris"
                or info.get("CFBundleShortVersionString") != version
                or info.get("CFBundleVersion") != ".".join(map(str, build))
                or info.get("ElarisVersion") != version
                or info.get("SUFeedURL") != feed_url
                or info.get("SUPublicEDKey") != public_key
            ):
                raise ValueError("DMG bundle metadata differs from the signed update feed")
        finally:
            subprocess.run(["hdiutil", "detach", "-quiet", mount], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("feed", "dmg", "sdk", "key"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    parser.add_argument("--public-key", required=True)
    parser.add_argument("--feed-url", required=True)
    parser.add_argument("--bucket")
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location(
        "publish_tuf", Path(__file__).resolve().parents[1] / "linux/publish-tuf.py"
    )
    tooling = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tooling)
    verifier = args.sdk / "bin/sign_update"

    def verify(path, signature=None):
        argv = [verifier, "--ed-key-file", args.key, "--verify", path]
        if signature is not None:
            argv.append(signature)
        subprocess.run(argv, check=True)

    verify(args.feed)
    build, version, enclosure = feed_entry(args.feed)
    match = NAME.fullmatch(args.dmg.name)
    if not match or match[1] != version:
        raise ValueError("DMG and appcast release versions differ")
    sparkle = importlib.util.spec_from_file_location(
        "sparkle_config", Path(__file__).with_name("sparkle.py")
    )
    sparkle_config = importlib.util.module_from_spec(sparkle)
    sparkle.loader.exec_module(sparkle_config)
    if build != tuple(map(int, sparkle_config.build_version(version).split("."))):
        raise ValueError("Appcast build version differs from Elaris's semantic version mapping")
    if len(base64.b64decode(args.public_key, validate=True)) != 32:
        raise ValueError("Expected the configured 32-byte Sparkle public key")
    feed_url = urlsplit(args.feed_url)
    if (
        feed_url.scheme != "https" or not feed_url.hostname or feed_url.username
        or feed_url.password or feed_url.fragment
    ):
        raise ValueError("Expected a public HTTPS Sparkle feed URL")
    expected = f"https://github.com/elarisbrowser/elaris/releases/download/v{version}/{args.dmg.name}"
    if enclosure["url"] != expected or int(enclosure["length"]) != args.dmg.stat().st_size:
        raise ValueError("Unexpected enclosure URL or length")
    verify(args.dmg, enclosure[NS + "edSignature"])
    validate_dmg_bundle(args.dmg, version, build, args.feed_url, args.public_key)
    if not args.publish:
        print("Verified the staged appcast and DMG. No remote writes performed.")
        return
    if not args.bucket or os.environ.get("ELARIS_ALLOW_FEED_PUBLICATION") != "approved":
        parser.error("publication requires an approved destination and explicit opt-in")
    subprocess.run(["xcrun", "stapler", "validate", args.dmg], check=True)
    subprocess.run(["spctl", "--assess", "--type", "open", "--context", "context:primary-signature", args.dmg], check=True)
    tooling.verify_release("v" + version, args.dmg.name, base64.b64decode(tooling.digest(args.dmg)).hex(), "elarisbrowser/elaris")
    store = tooling.S3(args.bucket, "updates/macos/alpha/arm64/")
    old, etag = store.get("appcast.xml")
    if old is not None:
        with tempfile.TemporaryDirectory() as directory:
            previous = Path(directory) / "previous.xml"
            previous.write_bytes(old)
            verify(previous)
            old_build, _, _ = feed_entry(previous)
            if build <= old_build:
                raise ValueError("Refusing to overwrite a newer or equal appcast")
    store.put("appcast.xml", args.feed, etag)


if __name__ == "__main__":
    main()
