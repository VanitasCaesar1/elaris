# Native Elaris UI surfaces

Elaris UI renders the content of native surfaces. AppKit owns native window and material
behavior; browser state and component rendering remain in Rust.

## Hosting modes today

| Mode | Implementation | Ownership and limits |
| --- | --- | --- |
| Application window | The normal Elaris UI window host | One window runtime and wgpu surface. |
| Native popover | `OverlayOptions::popover` on macOS | The overlay backend moves its existing Elaris view into an AppKit `NSPopover` controller. AppKit manages presentation, outside-click dismissal, and popover animation. The hidden source window and its bridge remain alive so the original wgpu surface and input path are reused. |
| Embedded renderer | `LayerHost` over a caller-owned `CAMetalLayer` | Renders a real Elaris runtime into an external layer. It currently creates its own runtime, renderer, and GPU device; it is not a shared browser-window overlay host. The caller owns native view creation and event delivery. |
| In-window overlay | Ordinary Elaris elements in the window tree | Shares the browser runtime, layout, state, input and animation clock. |

## Native popovers

Use the Elaris element's screen bounds as the anchor. Coordinates are logical points from the
primary display's top-left, the same space reported by `El::on_screen_layout`. The overlay host
converts them to AppKit screen coordinates and resolves the owning visible window. Do not create
an `NSWindow`, controller, Metal layer, event handler or display callback in a browser component.

```rust
let native = NativePopover::new(anchor_bounds)
    .edge(PopoverEdge::Bottom)
    .scheme(ColorScheme::System);

let spec = OverlaySpec::new("Downloads", (360.0, 420.0), downloads_view)
    .options(OverlayOptions {
        popover: Some(native),
        input: OverlayInput::All,
        ..OverlayOptions::default()
    });
```

The popover is transient. AppKit dismisses it on Escape and outside clicks; dismissal is reported
back through the overlay's existing hidden lifecycle. Resizing reuses the presented host. Each
presentation gets a fresh AppKit popover because a closed AppKit popover retains controller and
frame state. Dropping the overlay detaches the delegate before closing and returns the Elaris view
to its source panel. `NativePopover::new` defaults to below the anchor and uses
`ColorScheme::System`, which inherits an app-level appearance override when set and otherwise
follows macOS. AppKit can flip the requested side when screen space is limited. If windows overlap,
the host resolves the first visible, non-panel window in AppKit's front-to-back `orderedWindows`
list whose frame contains the anchor center.

## Glass and embedded content

The renderer's current native-material path inserts `NSGlassEffectView` and
`NSVisualEffectView` instances beneath the window's single wgpu layer. This is appropriate for a
material behind an Elaris element. It does not let a material view sample browser pixels from
that wgpu layer and then place Elaris-rendered children above the material: Core Animation's
ordering puts those pixels above the material view.

The macOS Omnibox glass path therefore uses a transparent, noninteractive child panel to mirror
the Elaris-rendered controls while the actual interactive elements remain in the browser window.
This provides native backdrop sampling and avoids a second browser state, but it does create a
separate native panel and keeps two render copies. It is not an embedded `NSGlassEffectView`
host, and it should not be presented as one.

`LayerHost` proves that Elaris UI can render genuine components—including layout and input
handlers—into an externally provided Metal layer. The current API creates an independent runtime,
renderer and GPU device for that host and leaves AppKit view creation, event forwarding, focus and
IME integration to its caller. Attaching such a layer above a glass view in the existing browser
window would therefore duplicate browser state and GPU resources. The public macOS 27.2 SDK has
`NSGlassEffectView` and `NSGlassEffectContainerView`; the app's documented minimum remains macOS
14.4, so any future use needs runtime availability checks and an older-system material fallback.

## Embedded glass prototype

On macOS a view can register one keyed subtree in the parent window.

```rust
let hosted = cx.native_glass("inspector", 24, inspector_content);
```

The element keeps its normal layout, handlers, focus, and accessibility in the parent
runtime. The main paint pass skips its pixels. After the main drawable is submitted,
the window captures the subtree's current paint commands and draws them directly into
a transparent Metal drawable. This uses the parent device, queue, renderer, glyph and
image atlases, and animation sample. The pass adds one swapchain and its draw commands.
It uses the parent's redraw cadence and does not install a timer or input callbacks.

The window owns the swapchain and removes its wrapper when the key disappears, the
window hides or closes, or the device is torn down. A pass-through wrapper sits above
the browser's Metal layer. Its glass view uses AppKit's `contentView` for the Metal
child, and older macOS uses an in-window `NSVisualEffectView`. The wrapper leaves
input and IME with the window's existing responder. The prototype explicitly returns
focus to its toggle when closed.

This API is experimental. It assumes one topmost, axis-aligned subtree with no native
video or web surfaces inside it. The hosted region clips to its own rectangle, and
arbitrary interleaving with GPU siblings is outside this implementation. If the
secondary surface cannot be configured, the prototype has no painted GPU fallback.

Run `cargo run --locked -p elaris-ui --example native_glass` on an isolated macOS
desktop. Show the glass over the colored stripes and confirm visible refraction and
transparent edges. Increment the counter, type into the field, and check that both
updates appear in the main view. Tab through the controls, hide and reopen the glass,
resize or move the window between displays, and inspect the view hierarchy for one
window, one pass-through wrapper, and one glass content view. Repeat on macOS 14.4–25
for the visual-effect fallback. Run `cargo test --locked -p elaris-ui --example
native_glass` for the headless input check.

Before migrating Downloads, validate the backdrop and lifecycle, then register its
existing panel subtree while leaving the dismissal scrim in the parent render pass.
Before migrating Omnibox, validate editing, marked text, VoiceOver, and menus. Move
associated suggestions into the hosted subtree where they must appear above glass,
then remove the mirror only after behavior matches the shipping path. No visual or
resource measurements have been collected for this prototype.

## Validation checklist

Use a separate test profile and a hidden/offscreen desktop for native visual checks. Do not launch
test windows on the user's active desktop. Verify actual window and view hierarchy, native glass
sampling over both browser chrome and web content, pointer and keyboard routing, focus restoration,
resize/fullscreen behavior, appearance and reduced motion, repeated show/dismiss cycles, and that
an embedded surface creates no additional `NSWindow`. Headless unit tests can validate coordinate
conversion and host state decisions, but cannot establish native backdrop composition.
