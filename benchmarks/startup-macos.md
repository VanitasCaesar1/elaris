# macOS startup benchmark

Measured 2026-11-30 on an Apple M5 MacBook Air (macOS 27.2.0, 24 GiB RAM). This compares the local development builds at Elaris `410495e3` and Ladybird `2c60526bc875`.

The timer starts immediately before Launch Services opens a new app process and stops when macOS reports its first visible, on-screen app window. It does not wait for a page to load. Each run uses a new process; Elaris also gets a fresh temporary data/profile directory. The operating system and filesystem caches stay warm, so this is a process-cold launch measurement, not a cold-boot measurement.

## Results (10 launches per app)

| App | Median | Range (10 launches) | Run 1 |
|---|---:|---:|---:|
| Elaris | **0.304 s** | 0.291–0.330 s | 0.330 s |
| Ladybird | **0.712 s** | 0.692–0.767 s | 0.732 s |

| Run | Elaris | Ladybird |
|---:|---:|---:|
| 1 | 0.330 s | 0.732 s |
| 2 | 0.305 s | 0.692 s |
| 3 | 0.303 s | 0.706 s |
| 4 | 0.302 s | 0.707 s |
| 5 | 0.291 s | 0.719 s |
| 6 | 0.307 s | 0.714 s |
| 7 | 0.295 s | 0.709 s |
| 8 | 0.305 s | 0.707 s |
| 9 | 0.303 s | 0.719 s |
| 10 | 0.318 s | 0.767 s |

These ten repeat launches did not include the much slower outliers seen in the initial five-run sample. The results are process-cold with warm OS/filesystem caches, so they characterize repeated app-window startup on this machine and build, not cold-boot behavior, page-load speed or general browser performance.

## Reproduce

Build both apps first, then compile and run the small macOS window-timing helper:

```sh
./elaris build
xcrun swiftc benchmarks/startup.swift -o /tmp/elaris-startup
/tmp/elaris-startup \
  "$PWD/build/ElarisDev.app" \
  "$PWD/build/cpp-ladybird/bin/Ladybird.app" \
  10
```

The helper alternates Elaris and Ladybird, prints one CSV row per launch, and closes only the new test process after its first window appears. It launches Elaris with isolated `ELARIS_DATA_DIR` and `ELARIS_LADYBIRD_PROFILE_DIR` values. Close unrelated app instances before measuring if their windows could obscure the test or add load. Use the same app bundles, machine, display and repetition count when comparing a later build.
