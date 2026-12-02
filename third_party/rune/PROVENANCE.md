# Rune provenance

The Rune UI crates under `crates/rune*`, `themes/opencode` and `vendor/` are source imported from the Elaris Rune fork. They are ordinary Elaris source, not a submodule or external dependency.

| | |
|---|---|
| Original upstream | <https://github.com/anomalyco/rune> |
| Upstream commit | `308baad4b` (`dev`, 2026-12-02) |
| Elaris fork | <https://github.com/elarisbrowser/rune> |
| Fork commit | `807a51f34bbe4c328b1230ea88fa75cc1b341732` |
| Fork tag | `final-rune-sync` |
| Synchronised | 2026-12-02 |
| Previous sync base | `cf78d499` (2026-11-28); previous fork head `59daadaeb` |
| License | MIT, Copyright (c) 2026 Anomaly (`third_party/rune/LICENSE`) |

## Layout

Paths mirror the fork so the crates' relative `include_*!` and `#[path]` references resolve unchanged: `crates/<crate>`, `themes/opencode`, `vendor/<crate>` with its `.patch`, and `scripts/` and `www/public/fonts/` for the few files tests include. The fork's root `LICENSE`, `THIRD_PARTY_NOTICES.md`, `ARCHITECTURE.md` and `CHANGELOG.md` are in `third_party/rune/`.

## History

The history is a path-filtered rewrite of the fork at `final-rune-sync` (commit hashes differ; authors, dates and messages are preserved), merged with `--allow-unrelated-histories`. Excluded: `www`, `site`, `examples`, `research`, `spikes`, `demo`, and crates Elaris does not build. The complete original history stays recoverable from the fork at the `final-rune-sync` tag.
