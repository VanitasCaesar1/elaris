#!/usr/bin/env python3
"""Shared TUF role-version bounds for the staging and publication tools."""

U64_MAX = (1 << 64) - 1
REFRESH_HEADROOM = 1_000_000_000_000
MAX_GENERATION = U64_MAX - REFRESH_HEADROOM


def validate_generation(value, role="generation"):
    if type(value) is not int or not 1 <= value <= MAX_GENERATION:
        raise ValueError(
            f"{role} must be between 1 and {MAX_GENERATION}, leaving room for metadata refreshes"
        )
