import CoreGraphics
import Foundation

/// Normalized visual input shared by all layers of one menu. UIKit retains
/// the actual touch coordinates for hit testing and button tracking.
struct MenuParallax {
    private var touch: CGPoint?
    private var hover: CGPoint?
    private var target: CGPoint { touch ?? hover ?? .zero }
    private var lead = CGPoint.zero
    private var position = CGPoint.zero
    private var lastTime: TimeInterval?

    var moving: Bool { position != target || lead != target }

    static func normalized(_ point: CGPoint, in bounds: CGRect) -> CGPoint? {
        guard bounds.width > 0, bounds.height > 0, point.x.isFinite, point.y.isFinite else { return nil }
        return CGPoint(
            x: min(1, max(-1, (point.x - bounds.midX) * 2 / bounds.width)),
            y: min(1, max(-1, (point.y - bounds.midY) * 2 / bounds.height)))
    }

    mutating func track(_ point: CGPoint?, hovering: Bool, at time: TimeInterval) {
        // Account for the previous target up to the actual event, including
        // a quick tap that begins and ends between display frames.
        _ = sample(at: time)
        if hovering { hover = point } else { touch = point }
    }

    mutating func pause() {
        // Freeze in place. On resume, settle without integrating time spent
        // in the app switcher or waiting for a touch-up that cannot arrive.
        touch = nil
        hover = nil
        lead = position
        lastTime = nil
    }

    mutating func sample(at time: TimeInterval) -> CGPoint {
        let previous = lastTime ?? time
        lastTime = max(previous, time)
        guard moving, time > previous else { return position }

        // Closed form of two cascaded first-order filters. Each step is a
        // convex blend, so even opposite-edge taps stay inside the canvas.
        // Cap a stall to avoid traversing the whole distance in one frame.
        let rate = touch == nil && hover == nil ? 17.0 : 22.0
        let step = CGFloat(rate * min(time - previous, 0.05))
        let decay = exp(-step)
        let goal = target
        func advance(_ value: inout CGFloat, _ ahead: inout CGFloat, to end: CGFloat) {
            value = end + ((value - end) + (ahead - end) * step) * decay
            ahead = end + (ahead - end) * decay
            if max(abs(value - end), abs(ahead - end)) < 0.0001 {
                value = end
                ahead = end
            }
        }
        advance(&position.x, &lead.x, to: goal.x)
        advance(&position.y, &lead.y, to: goal.y)
        return position
    }
}
