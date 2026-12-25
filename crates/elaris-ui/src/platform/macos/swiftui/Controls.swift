import SwiftUI

@available(macOS 12.0, *)
@MainActor
func elarisControls() -> ElarisViewRegistry {
    var views = ElarisViewRegistry()
    views.register("button") { model in ElarisButton(model: model) }
    views.register("switch", fit: true) { model in
        Toggle(model.accessibleName, isOn: model.toggle).toggleStyle(.switch).labelsHidden()
    }
    views.register("toggle", fit: true) { model in
        if model.label.isEmpty {
            Toggle(model.accessibleName, isOn: model.toggle).toggleStyle(.switch).labelsHidden()
        } else {
            Toggle(model.label, isOn: model.toggle).toggleStyle(.switch).accessibilityLabel(model.accessibleName)
        }
    }
    views.register("slider") { model in ElarisSlider(model: model, continuous: true) }
    views.register("scrubber") { model in ElarisSlider(model: model, continuous: false) }
    views.register("stepper") { model in
        Stepper(model.label, value: model.number, in: model.properties.range, step: model.properties.step)
            .accessibilityLabel(model.accessibleName)
    }
    views.register("segmented") { model in
        choices(model).pickerStyle(.segmented)
    }
    views.register("menu") { model in
        choices(model).pickerStyle(.menu)
    }
    views.register("textField") { model in
        TextField(model.label, text: model.text).textFieldStyle(.roundedBorder).accessibilityLabel(model.accessibleName)
    }
    views.register("progress") { model in
        ProgressView(value: model.value).accessibilityLabel(model.accessibleName)
    }
    #if compiler(>=5.7)
    if #available(macOS 13.0, *) {
        views.register("gauge", fit: true) { model in
            Gauge(value: model.value) { Text(model.label) }.gaugeStyle(.accessoryCircularCapacity)
                .accessibilityLabel(model.accessibleName)
        }
    }
    #endif
    return views
}

@available(macOS 12.0, *)
@MainActor
private func choices(_ model: ElarisModel) -> some View {
    let options = model.properties.choices
    return Picker(model.accessibleName, selection: model.selection) {
        ForEach(options.indices, id: \.self) { i in Text(options[i]).tag(i) }
    }.labelsHidden()
}

@available(macOS 12.0, *)
private struct ElarisButton: View {
    @ObservedObject var model: ElarisModel

    @ViewBuilder
    var body: some View {
        let props = model.properties
        let button = Button(action: { model.host?.emit() }) {
            if let symbol = props.symbol {
                if model.label.isEmpty {
                    Image(systemName: symbol)
                } else {
                    Label(model.label, systemImage: symbol)
                }
            } else {
                Text(model.label)
            }
        }.accessibilityLabel(model.accessibleName)
        #if compiler(>=6.2)
        if #available(macOS 26.0, *), props.glass {
            button.buttonStyle(.glass)
        } else {
            button.buttonStyle(.bordered)
        }
        #else
        button.buttonStyle(.bordered)
        #endif
    }
}
