import AppKit
import SwiftUI

@available(macOS 12.0, *)
@objc(ElarisSwiftControl)
final class ElarisSwiftControl: NSControl {
    private let model = ElarisModel()
    private var factory: ElarisViewRegistry.Factory?
    private let fit: Bool
    private weak var hostedView: NSView?
    private var contentRect = NSRect.zero
    @objc private(set) var elarisMessage = ""
    @objc var elarisValue: Double { model.value }

    init(factory: ElarisViewRegistry.Factory) {
        self.factory = factory
        fit = factory.fit
        super.init(frame: .zero)
        model.host = self
        setAccessibilityElement(false)
    }

    required init?(coder: NSCoder) { nil }

    @objc(elarisSetContentRect:)
    func setContentRect(_ rect: NSRect) {
        contentRect = rect
        if #available(macOS 14.0, *) { clipsToBounds = !rect.isEmpty }
        layer?.masksToBounds = !rect.isEmpty
        needsLayout = true
    }

    override func layout() {
        super.layout()
        guard let view = hostedView, bounds.width > 0, bounds.height > 0 else { return }
        var slot = contentRect.isEmpty ? bounds : contentRect
        if !isFlipped { slot.origin.y = bounds.height - slot.maxY }
        guard fit, let wrapper = view.superview else {
            if view.frame != slot { view.frame = slot }
            return
        }
        let ideal = view.intrinsicContentSize
        let factor = max(1, ideal.width / slot.width, ideal.height / slot.height)
        let size = NSSize(width: slot.width * factor, height: slot.height * factor)
        if wrapper.frame != slot { wrapper.frame = slot }
        if wrapper.bounds.size != size { wrapper.setBoundsSize(size) }
        if view.frame != wrapper.bounds { view.frame = wrapper.bounds }
    }

    override func accessibilityChildren() -> [Any]? {
        isHiddenOrHasHiddenAncestor ? [] : NSAccessibility.unignoredChildren(from: subviews)
    }

    func emit(_ message: String = "") {
        guard isEnabled, !isHiddenOrHasHiddenAncestor, window != nil,
              let target, let action else { return }
        elarisMessage = message
        sendAction(action, to: target)
    }

    @objc(elarisSetValue:)
    func setValue(_ next: Double) { model.setValue(next) }

    @objc(elarisConfigure:symbol:accessibility:choices:value:min:max:step:payload:tint:glass:)
    func configure(
        _ label: String, symbol: String?, accessibility: String?, choices: [String],
        value: Double, min: Double, max: Double, step: Double, payload: String,
        tint: NSColor?, glass: Bool
    ) {
        let size: SwiftUI.ControlSize
        switch controlSize {
        case .mini: size = .mini
        case .small: size = .small
        case .large: size = .large
        default: size = .regular
        }
        model.configure(ElarisProperties(
            label: label, symbol: symbol, accessibilityLabel: accessibility, choices: choices,
            value: value, range: min...max, step: step, payload: payload,
            tint: tint.map(Color.init(nsColor:)), glass: glass, size: size, enabled: isEnabled
        ))
        if let factory {
            let view = factory.make(model)
            hostedView = view
            view.frame = bounds
            if fit {
                let wrapper = NSView(frame: bounds)
                wrapper.addSubview(view)
                addSubview(wrapper)
            } else {
                addSubview(view)
            }
            self.factory = nil
        } else if let view = hostedView {
            view.needsLayout = true
            view.layoutSubtreeIfNeeded()
            if fit { needsLayout = true }
        }
    }

    private static let builtins = elarisControls()
    private static let components: ElarisViewRegistry = {
        var views = ElarisViewRegistry()
        #if ELARIS_CUSTOM_VIEWS
        elarisRegisterViews(&views)
        #endif
        return views
    }()

    static func create(_ name: String, custom: Bool) -> ElarisSwiftControl? {
        let registry = custom ? components : builtins
        guard let factory = registry.factories[name] else { return nil }
        return ElarisSwiftControl(factory: factory)
    }
}

@MainActor
@_cdecl("elaris_swiftui_create")
public func elarisSwiftUICreate(_ name: NSString, _ custom: Bool) -> UnsafeMutableRawPointer? {
    guard #available(macOS 12.0, *),
          let view = ElarisSwiftControl.create(name as String, custom: custom) else { return nil }
    return Unmanaged.passRetained(view).toOpaque()
}
