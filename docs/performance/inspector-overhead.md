# Initial inspector overhead check

This is a limited idle-process comparison on macOS (Apple Silicon), using the release binary and isolated temporary profiles. Both browser windows were blank, the recorder was disabled, and no page workload was running. The baseline had no inspector window; the second process had the inspector visible and refreshing every 500 ms.

| State | 1 s `top` CPU samples (5 samples) | `top` memory | `ps` RSS |
| --- | ---: | ---: | ---: |
| Browser, inspector closed | 0.0% each sample | 37 MiB | 104,096 KiB |
| Browser, inspector visible, capture stopped | 0.0–0.1% | 64 MiB | 111,520 KiB |

The visible inspector process used about 7.3 MiB more RSS in this run. macOS `top`'s memory column showed a larger 27 MiB difference, reflecting its different process-memory accounting. CPU stayed at or below 0.1% in both idle samples. These numbers are directional only: the machine had other active processes, the profiles were separate, the inspector snapshot was empty, and the measurements cover five idle seconds.

I could not exercise the other requested benchmark states in this environment. The native window was visible and capturable, but the computer-use bridge timed out and macOS synthetic clicks/keys did not reach the window content. Recording-enabled with the inspector closed, inspector display paused, frame-time deltas, and a real browser interaction workload therefore remain unmeasured. The recorder controls and refresh throttling are covered by automated tests, but that is not a substitute for these runtime measurements.

## Screenshots

- [Light appearance, empty capture](screenshots/inspector-light.png)
- [Dark appearance, empty capture](screenshots/inspector-dark.png)
