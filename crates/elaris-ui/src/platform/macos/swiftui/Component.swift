import AppKit
import SwiftUI

@available(macOS 12.0, *)
struct ElarisProperties: Equatable {
    var label = ""
    var symbol: String?
    var accessibilityLabel: String?
    var choices: [String] = []
    var value = 0.0
    var range = 0.0...1.0
    var step = 1.0
    var payload = ""
    var tint: Color?
    var glass = false
    var size: ControlSize = .regular
    var enabled = true
}

@available(macOS 12.0, *)
@MainActor
final class ElarisModel: ObservableObject {
    @Published private(set) var properties = ElarisProperties()
    weak var host: ElarisSwiftControl?

    var props: String { properties.payload }
    var label: String { properties.label }
    var accessibleName: String {
        if let name = properties.accessibilityLabel { return name }
        if !label.isEmpty { return label }
        return properties.symbol?.replacingOccurrences(of: ".", with: " ") ?? ""
    }
    var value: Double { properties.value }
    var enabled: Bool { properties.enabled }

    func send(_ message: String) { host?.emit(message) }

    func configure(_ next: ElarisProperties) {
        if next != properties || !next.payload.utf8.elementsEqual(props.utf8) { properties = next }
    }

    func setValue(_ value: Double) {
        if value.isFinite && value != properties.value { properties.value = value }
    }

    var number: Binding<Double> {
        Binding(get: { self.value }, set: { next in
            guard self.enabled, next.isFinite, next != self.value else { return }
            self.setValue(next)
            self.host?.emit()
        })
    }

    var toggle: Binding<Bool> {
        Binding(get: { self.value != 0 }, set: { self.number.wrappedValue = $0 ? 1 : 0 })
    }

    var selection: Binding<Int> {
        Binding(get: { Int(exactly: self.value) ?? 0 }, set: { index in
            guard self.properties.choices.indices.contains(index) else { return }
            self.number.wrappedValue = Double(index)
        })
    }

    var text: Binding<String> {
        Binding(get: { self.props }, set: { next in
            guard self.enabled, !next.utf8.elementsEqual(self.props.utf8) else { return }
            self.properties.payload = next
            self.send(next)
        })
    }
}

@available(macOS 12.0, *)
@MainActor
struct ElarisViewRegistry {
    struct Factory {
        let fit: Bool
        let make: (ElarisModel) -> NSView
    }
    private(set) var factories: [String: Factory] = [:]

    mutating func register<Content: View>(
        _ name: String, fit: Bool = false,
        @ViewBuilder content: @escaping (ElarisModel) -> Content
    ) {
        factories[name] = Factory(fit: fit) { model in
            let view = NSHostingView(rootView: ElarisRoot(model: model, content: content))
            if #available(macOS 13.0, *) { view.sizingOptions = fit ? [.intrinsicContentSize] : [] }
            return view
        }
    }
}

@available(macOS 12.0, *)
private struct ElarisRoot<Content: View>: View {
    @ObservedObject var model: ElarisModel
    let content: (ElarisModel) -> Content

    var body: some View {
        content(model)
            .controlSize(model.properties.size)
            .tint(model.properties.tint)
            .disabled(!model.enabled)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()
    }
}
