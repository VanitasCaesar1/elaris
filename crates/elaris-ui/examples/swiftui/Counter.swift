import SwiftUI

@available(macOS 12.0, *)
@MainActor
func elarisRegisterViews(_ views: inout ElarisViewRegistry) {
    views.register("Counter") { model in
        Counter(model: model)
    }
}

@available(macOS 12.0, *)
private struct Counter: View {
    @ObservedObject var model: ElarisModel
    @State private var taps = 0

    var body: some View {
        Button {
            taps += 1
            model.send("\(model.props) · \(taps)")
        } label: {
            Label("\(model.props) · \(taps)", systemImage: "plus.circle.fill")
        }
        .buttonStyle(.borderedProminent)
    }
}
