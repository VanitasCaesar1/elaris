# SPDX-License-Identifier: GPL-3.0-only

"""Check that the UI framework builds from this repository and not from an external checkout.

Elaris UI lives in `crates/`. Nothing in `Cargo.lock` may resolve from a Git source of the standalone Rune fork.
"""

import re
import sys
import tomllib
from pathlib import Path

FORK = re.compile(r"git\+https?://github\.com/(?:elarisbrowser|anomalyco)/rune(?:\.git)?[?#]", re.IGNORECASE)


def external_ui_sources(lock: dict) -> list[str]:
    """Names and sources of locked packages that come from a standalone Rune repository."""
    return [
        f"{package['name']} ({package['source']})"
        for package in lock.get("package", [])
        if FORK.match(package.get("source") or "")
    ]


def main() -> int:
    try:
        with Path("Cargo.lock").open("rb") as lock:
            offenders = external_ui_sources(tomllib.load(lock))
    except (OSError, tomllib.TOMLDecodeError) as error:
        print(error, file=sys.stderr)
        return 1
    if offenders:
        print("The UI framework must come from this repository, but these packages use the Rune fork:", file=sys.stderr)
        print("\n".join(f"  {entry}" for entry in offenders), file=sys.stderr)
        return 1
    print("No package resolves from an external Rune repository.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
