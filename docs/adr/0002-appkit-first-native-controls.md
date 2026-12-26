# AppKit first for native Apple controls

Elaris UI is Elaris's primary Rust UI framework. AppKit is its primary native Apple integration for controls, materials, popovers, and interaction effects. Production native controls use public AppKit APIs, including AppKit's Liquid Glass button and glass container APIs where available.

The framework's `native-swiftui` feature is off by default. The macOS browser opts in for switches and composable SwiftUI views. SwiftUI uses the same AppKit host lifecycle, layout, presentation and event routing as the AppKit controls. Other platforms don't build or link the Swift bridge. Keep application views in the application, not in the platform layer. See [SwiftUI in Rune](../swiftui.md).

Run the comparison on an isolated macOS desktop with:

```sh
ELARIS_SWIFTUI_SOURCES="$PWD/crates/elaris-ui/examples/swiftui" \
  cargo run --locked -p elaris-ui --features native-swiftui --example native_swiftui
```
