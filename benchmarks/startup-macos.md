# macOS startup benchmark

Measured 2026-11-30 on an Apple M5 MacBook Air (macOS 27.2.0, 24 GiB RAM). This compares the local development builds at Elaris `410495e3` and Ladybird `2c60526bc875`.

The timer starts immediately before Launch Services opens a new app process and stops when macOS reports its first visible, on-screen app window. It does not wait for a page to load. Each run uses a new process; Elaris also gets a fresh temporary data/profile directory. The operating system and filesystem caches stay warm, so this is a process-cold launch measurement, not a cold-boot measurement.

## Results

| App | Median | Range (5 launches) | First launch |
|---|---:|---:|---:|
| Elaris | **0.308 s** | 0.301–1.104 s | 1.104 s |
| Ladybird | **0.726 s** | 0.691–5.434 s | 5.434 s |

| Run | Elaris | Ladybird |
|---:|---:|---:|
| 1 | 1.104 s | 5.434 s |
| 2 | 0.308 s | 0.726 s |
| 3 | 0.312 s | 0.728 s |
| 4 | 0.301 s | 0.691 s |
| 5 | 0.303 s | 0.704 s |

The medians include the first launch. Its long outlier is retained because first-use behavior can matter; subsequent launches were faster for both apps. These numbers compare app-window startup on this machine and build, not page-load speed or general browser performance.

## Reproduce

Build both apps first, then compile and run the small macOS window-timing helper:

```sh
./elaris build
xcrun swiftc benchmarks/startup.swift -o /tmp/elaris-startup
/tmp/elaris-startup \
  "$PWD/build/ElarisDev.app" \
  "$PWD/build/cpp-ladybird/bin/Ladybird.app" \
  5
```

The helper alternates Elaris and Ladybird, prints one CSV row per launch, and closes only the new test process after its first window appears. It launches Elaris with isolated `ELARIS_DATA_DIR` and `ELARIS_LADYBIRD_PROFILE_DIR` values. Close unrelated app instances before measuring if their windows could obscure the test or add load. Use the same app bundles, machine, display and repetition count when comparing a later build.
