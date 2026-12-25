# Tab cost

What a tab costs to open and keep with content blocking on, before and after page processes shared one copy of the
compiled filters. [Filter snapshots](../bridge/README.md#filter-snapshots) describes how they share it.

## Result

Load is the median of 12 tabs and the rest is the mean per tab, with 271,195 filter rules (8.6 MB of lists). Memory is the macOS footprint, the figure Activity
Monitor shows.

| Page | Measure | Before | After | Change |
|---|---|---:|---:|---:|
| Blank local page | Load | 338 ms | 122 ms | 2.8× faster |
| | CPU per tab | 0.165 s | 0.062 s | 2.7× less |
| | Memory per tab | 51 MB | 19.5 MB | 2.6× less |
| Wikipedia article | Load | 352 ms | 169 ms | 2.1× faster |
| | CPU per tab | 0.248 s | 0.167 s | 1.5× less |
| | Memory per tab | 56 MB | 50 MB | 1.1× less |
| Either | Browser process memory | 52 MB | 34 MB | 1.5× less |

- *Blocking now costs a tab almost nothing.* The same blank page without any rules takes 120 to 131 ms and 19 MB.
- *Memory falls most on light pages.* An article's own content takes about 29 MB, which this does not change.
- *Before, every page process parsed all the lists and kept an engine of its own.* That took most of the time a
  light page needed to load.

Measured on 25 December 2026 on an Apple silicon MacBook Air, with development engines built from 6d7e9c414 and from the
change. The runs alternated between the two engines, three each for the blank page and two each for the article; the
table gives their mean. The two article runs after the change took 145 and 195 ms, so read that load time as
approximate. Linux has not been measured.

The article was `https://en.wikipedia.org/wiki/Web_browser` saved as a 363 KB file without its scripts, style sheets and
images, so a live page takes more of both.

## Run it

Build the engine with `./elaris build --ladybird`, then:

```sh
benchmarks/scripts/tab-cost.sh benchmarks/pages/idle.html 12 path/to/list.rules
```

Leave out the lists to measure without blocking. Set `ELARIS_ENGINE_DIR` to another checkout to measure its engine with
the same harness, and alternate between the two on an otherwise idle machine. The harness is
`examples/ladybird_tab_cost.rs`.
