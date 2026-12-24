import ActivityKit
import Foundation

// Shared by the launcher and its small, read-only widget. No endpoint,
// prompt, key, profile or mod name belongs on the lock screen.
@available(iOS 16.1, *)
struct NCLRConversionAttributes: ActivityAttributes {
    struct ContentState: Codable, Hashable {
        let checked: Int
        let total: Int
        let stage: String
    }
}

#if NCLR_ACTIVITY_EXTENSION
import SwiftUI
import WidgetKit

@main
struct NCLRConversionActivity: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: NCLRConversionAttributes.self) { context in
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label("NCLR · 模组转换", systemImage: "square.stack.3d.up")
                        .font(.headline)
                    Spacer()
                    Text("\(context.state.checked) / \(context.state.total)").monospacedDigit()
                }
                ProgressView(value: Double(context.state.checked), total: Double(max(1, context.state.total)))
                    .tint(.mint)
                Text(context.state.stage).font(.caption).foregroundStyle(.secondary)
            }
            .padding()
        } dynamicIsland: { context in
            DynamicIsland {
                DynamicIslandExpandedRegion(.leading) { Text("NCLR").bold() }
                DynamicIslandExpandedRegion(.trailing) {
                    Text("\(context.state.checked)/\(context.state.total)").monospacedDigit()
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(context.state.stage).font(.caption)
                        ProgressView(value: Double(context.state.checked), total: Double(max(1, context.state.total)))
                            .tint(.mint)
                    }
                }
            } compactLeading: {
                Image(systemName: "square.stack.3d.up").foregroundStyle(.mint)
            } compactTrailing: {
                Text("\(context.state.checked)/\(context.state.total)").font(.caption2).monospacedDigit()
            } minimal: {
                Image(systemName: "square.stack.3d.up")
            }
        }
    }
}
#endif
