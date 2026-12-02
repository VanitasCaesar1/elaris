# Elaris UI

Elaris UI is the interface framework inside Elaris Browser. It lives in this repository under `crates/elaris-ui*`
and is built and maintained with the browser. It began as a copy of [Rune](https://github.com/anomalyco/rune) and
now evolves on its own around what a browser needs. The decision is recorded in
[ADR 0001](adr/0001-internalise-rune-as-elaris-ui.md).

Elaris UI is internal. It is not published, has no public API guarantees, and Elaris is its only consumer.

## Crates

| Crate | Role |
| --- | --- |
| `elaris-ui` | Windows, elements, layout, input, animation, platform integration |
| `elaris-ui-kit` | Ready-made components and theming |
| `elaris-ui-core`, `-text`, `-gpu`, `-image`, `-media`, `-motion`, `-staging`, `-taffy`, `-edit`, `-spell`, `-highlights`, `-mermaid` | Rendering, text, GPU, media and layout building blocks |
| `elaris-ui-theme-opencode` | A theme used by the kit's tests and examples only |
| `procwatch` | Process sampling helper |
| `vendor/` | Patched third-party crates (`winit`, `wgpu-hal`, `naga`, `parley_engine`, `sctk-adwaita`, `accesskit_*`, `tiny-skia-path`), each with a `.patch` that records the change and a `scripts/vendor-*.sh` that regenerates it |

Browser behaviour (tabs, history, sessions, permissions, downloads, navigation policy) stays in `src/` and
`crates/elaris-core`. The framework never depends on them. See the layering in the ADR.

## Provenance

The exact baseline is in [`third_party/rune/PROVENANCE.md`](../third_party/rune/PROVENANCE.md): upstream
`anomalyco/rune` at `308baad4b`, the Elaris fork at `807a51f34bbe` (tag `final-rune-sync`), imported on 2026-12-02. Rune is
MIT licensed; its licence and notices are in `third_party/rune/` and are reproduced in `THIRD_PARTY_NOTICES.md`.
Keep copyright notices when moving or renaming code.

The standalone fork <https://github.com/elarisbrowser/rune> is kept as a historical reference and is not used by any
build.

## Taking upstream changes

Elaris UI does not merge Rune. Watch <https://github.com/anomalyco/rune> for fixes worth having: security and memory
safety, rendering, performance, accessibility, platform compatibility, GPU resource management and stability.
Review each one on its own and skip architectural changes that conflict with Elaris.

```sh
git remote add rune https://github.com/anomalyco/rune.git      # once
git fetch rune
git format-patch -1 <upstream-commit> --stdout \
  | sed -E 's#crates/rune-#crates/elaris-ui-#g; s#crates/rune([/ ])#crates/elaris-ui\1#g; s#\brune_(core|edit|gpu|highlights|image|kit|media|mermaid|motion|spell|staging|taffy|text)\b#elaris_ui_\1#g; s#\brune::#elaris_ui::#g' \
  | git am -3
git commit --amend --trailer 'Rune-Commit: <upstream-commit>'
```

`git am` keeps the original author. The `sed` rewrites crate paths and names for the rename, so read the result
before building; resolve conflicts by hand where Elaris has diverged. Then add a row to the table below.

| Date | Upstream commit | Summary | Elaris commit |
| --- | --- | --- | --- |
| | | None yet | |

## Working on it

- Change the framework in its own commit, with tests, and keep it free of browser concepts.
- `vendor/*.patch` files are the source of truth for patched crates. Regenerate with the matching script rather than
  editing `vendor/<crate>` by hand.
- The imported crates carry their own lint tables and are excluded from `cargo fmt`. Format code you touch only if the
  crate's `rustfmt.toml` is changed to allow it in the same commit.
- `./elaris hot` runs the hot-reload launcher from `scripts/rune-dev` and `tools/rune-dev-guard`.
- To recover the last standalone revision: `git clone https://github.com/elarisbrowser/rune && git checkout final-rune-sync`.
