import CoreGraphics
import Foundation

@main
struct MenuParallaxTests {
    static func main() {
        let bounds = CGRect(x: 20, y: 10, width: 640, height: 360)
        let corner = CGPoint(x: 1, y: -1)
        precondition(MenuParallax.normalized(CGPoint(x: 340, y: 190), in: bounds) == .zero)
        precondition(MenuParallax.normalized(CGPoint(x: 670, y: -5), in: bounds) == corner)
        precondition(MenuParallax.normalized(.zero, in: .zero) == nil)

        // A steady press and release must ease monotonically, eventually
        // reaching the exact target so the display can reduce its cadence.
        var motion = MenuParallax()
        motion.track(corner, hovering: false, at: 0)
        precondition(motion.moving && motion.sample(at: 0) == .zero)
        var last = CGPoint.zero
        for frame in 1...60 {
            let p = motion.sample(at: Double(frame) / 60)
            precondition(p.x >= last.x && p.y == -p.x && p.x <= 1)
            precondition(p.x - last.x < 0.14)
            if frame == 1 { precondition(p.x > 0 && p.x < 0.07) }
            if frame == 12 { precondition(p.x > 0.9 && p.x < 1) }
            last = p
        }
        precondition(!motion.moving && last == corner)
        motion.track(nil, hovering: false, at: 1)
        precondition(motion.sample(at: 1) == corner)
        for frame in 1...60 {
            let p = motion.sample(at: 1 + Double(frame) / 60)
            precondition(p.x <= last.x && p.x >= 0 && p.y == -p.x)
            precondition(last.x - p.x < 0.11)
            if frame == 1 { precondition(p.x > 0.95 && p.x < 1) }
            last = p
        }
        precondition(!motion.moving && last == .zero)

        // Events deliberately fall between refreshes, including a tap
        // shorter than a frame. Compare the same trace at the same times.
        func trace(_ fps: Int) -> [CGPoint] {
            var m = MenuParallax()
            let events: [(Double, CGPoint?)] = [
                (0.003, corner), (0.012, nil), (0.207, corner),
                (0.249, .init(x: -1, y: 1)), (0.28, .init(x: 0.5, y: 0.25)),
                (0.38, nil), (0.395, corner), (0.55, nil),
            ]
            var pending = events[...]
            var result: [CGPoint] = []
            for frame in 0...fps {
                let now = Double(frame) / Double(fps)
                while let (time, point) = pending.first, time <= now {
                    var reference = m
                    let before = reference.sample(at: time)
                    m.track(point, hovering: false, at: time)
                    precondition(before == m.sample(at: time))
                    pending.removeFirst()
                }
                let p = m.sample(at: now)
                precondition(abs(p.x) <= 1 && abs(p.y) <= 1)
                if frame.isMultiple(of: fps / 30) { result.append(p) }
            }
            return result
        }
        let base = trace(30)
        precondition(base[1].x > 0 && base[1].x < 0.1)
        for hz in [60, 90, 120] {
            for (a, b) in zip(base, trace(hz)) {
                precondition(abs(a.x - b.x) < 0.000001 && abs(a.y - b.y) < 0.000001)
            }
        }

        // A touch overrides hover temporarily. Losing hover while a touch
        // remains down cannot reset the touch position.
        var mixed = MenuParallax()
        mixed.track(corner, hovering: true, at: 0)
        mixed.track(.init(x: -1, y: 1), hovering: false, at: 0.002)
        mixed.track(nil, hovering: true, at: 0.003)
        for frame in 1...20 { _ = mixed.sample(at: Double(frame) / 30) }
        precondition(mixed.sample(at: 0.7) == CGPoint(x: -1, y: 1))
        mixed.track(corner, hovering: true, at: 0.7)
        mixed.track(nil, hovering: false, at: 0.7)
        for frame in 1...20 { _ = mixed.sample(at: 0.7 + Double(frame) / 30) }
        precondition(mixed.sample(at: 1.4) == corner)
        mixed.pause()
        precondition(mixed.sample(at: 900) == corner)
        let stalled = mixed.sample(at: 901)
        precondition(stalled.x > 0.75 && stalled.x < 1)
        for frame in 1...30 { _ = mixed.sample(at: 901 + Double(frame) / 30) }
        precondition(!mixed.moving && mixed.sample(at: 903) == .zero)
        print("PASS menu parallax press, release, sub-frame taps, reversal, 30/60/90/120 Hz, hover and resume")
    }
}
