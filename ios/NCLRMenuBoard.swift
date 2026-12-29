import SwiftUI
import UIKit

struct StudioBoard: View {
    @ObservedObject var work: MenuWorkspace
    let fit: CGRect
    @Binding var viewport: MenuViewport
    let hand: Bool
    let snapping: Bool
    @State private var vertical = false
    @State private var horizontal = false
    var body: some View {
        let canvas = viewport.rect(in: fit)
        ZStack(alignment: .topLeading) {
            MenuCanvasPreview(page: work.document.previewPage(work.page), files: work.media, profile: work.profile, version: work.version,
                              screen: work.screen, vars: work.document.variables,
                              artworkID: work.selection, artwork: work.artwork)
                .frame(width: fit.width, height: fit.height)
                .overlay(Rectangle().strokeBorder(.white.opacity(0.14), lineWidth: 0.6))
                .scaleEffect(viewport.zoom)
                .shadow(color: .black.opacity(0.42), radius: 16, y: 5)
                .position(x: canvas.midX, y: canvas.midY)
                .allowsHitTesting(false)
            if !hand, let n = work.node, n.canSelect(profile: work.profile, screen: work.screen) {
                let r = n.canvasFrame(canvas)
                Rectangle().stroke(StudioTheme.accent, lineWidth: 1.5)
                    .frame(width: r.width, height: r.height).rotationEffect(.radians(Double(n.angle)))
                    .position(x: r.midX, y: r.midY)
                ForEach(Array(n.corners(canvas).enumerated()), id: \.offset) { _, point in
                    RoundedRectangle(cornerRadius: 3).fill(Color.white)
                        .overlay(RoundedRectangle(cornerRadius: 3).stroke(StudioTheme.accent, lineWidth: 1.6))
                        .frame(width: 11, height: 11).position(point)
                }
            }
            if vertical {
                Rectangle().fill(.pink).frame(width: 1, height: canvas.height).position(x: canvas.midX, y: canvas.midY)
            }
            if horizontal {
                Rectangle().fill(.pink).frame(width: canvas.width, height: 1).position(x: canvas.midX, y: canvas.midY)
            }
            StudioInput(work: work, fit: fit, viewport: $viewport, hand: hand, snapping: snapping,
                        vertical: $vertical, horizontal: $horizontal)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityIdentifier("nclr.menu.studio.canvas")
        }.clipped()
    }
}

// One hit-test surface prevents an image the size of the background from
// stealing all touches. A selected background image can still be moved.
private struct StudioInput: UIViewRepresentable {
    let work: MenuWorkspace
    let fit: CGRect
    @Binding var viewport: MenuViewport
    let hand: Bool
    let snapping: Bool
    @Binding var vertical: Bool
    @Binding var horizontal: Bool
    func makeCoordinator() -> Handler { Handler(self) }
    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.backgroundColor = .clear
        let h = context.coordinator
        let tap = UITapGestureRecognizer(target: h, action: #selector(Handler.tap(_:)))
        let pan = UIPanGestureRecognizer(target: h, action: #selector(Handler.pan(_:)))
        pan.maximumNumberOfTouches = 1
        let pinch = UIPinchGestureRecognizer(target: h, action: #selector(Handler.pinch(_:)))
        for gesture in [tap, pan, pinch] { view.addGestureRecognizer(gesture) }
        return view
    }
    func updateUIView(_ view: UIView, context: Context) { context.coordinator.input = self }

    @MainActor
    final class Handler: NSObject {
        var input: StudioInput
        private var start: MenuViewport?
        private var anchor = CGPoint.zero
        private var original: MenuNode?
        private var target: MenuWorkspace.Target?
        private var corner: Int?
        private var canvas: CGRect { input.viewport.rect(in: input.fit) }
        private var work: MenuWorkspace { input.work }
        init(_ input: StudioInput) { self.input = input }

        private func hit(_ p: CGPoint) -> MenuNode? {
            guard canvas.contains(p) else { return nil }
            let visible = work.page.items.reversed().filter {
                $0.canSelect(profile: work.profile, screen: work.screen) &&
                    (!$0.coversCanvas || $0.id == work.selection)
            }
            // A nearby button's enlarged target must never win over a direct hit.
            return visible.first { $0.hit(p, in: canvas) } ?? visible.first { $0.hit(p, in: canvas, minimum: 22) }
        }
        @objc func tap(_ g: UITapGestureRecognizer) {
            g.view?.window?.endEditing(true)
            if !input.hand { work.selection = hit(g.location(in: g.view))?.id }
        }
        @objc func pinch(_ g: UIPinchGestureRecognizer) {
            let point = g.location(in: g.view)
            switch g.state {
            case .began:
                start = input.viewport
                anchor = point
            case .changed:
                guard let start, g.numberOfTouches == 2 else { return }
                let translation = CGPoint(x: point.x - anchor.x, y: point.y - anchor.y)
                input.viewport = start.adjusted(in: input.fit, zoom: start.zoom * g.scale,
                                                anchor: anchor, translation: translation)
            default: start = nil
            }
        }
        @objc func pan(_ g: UIPanGestureRecognizer) {
            let p = g.location(in: g.view)
            let delta = g.translation(in: g.view)
            if g.state == .began {
                g.view?.window?.endEditing(true)
                let origin = CGPoint(x: p.x - delta.x, y: p.y - delta.y)
                original = nil
                corner = nil
                start = input.viewport
                if !input.hand {
                    if let selected = work.node, selected.canSelect(profile: work.profile, screen: work.screen) {
                        let points = selected.corners(canvas)
                        let distances = points.map { hypot(origin.x - $0.x, origin.y - $0.y) }
                        let exact = hit(origin)
                        if let closest = distances.min(), closest <= 18,
                           closest <= 7 || exact == nil || exact?.id == selected.id {
                            corner = distances.firstIndex(of: closest)
                            original = selected
                        }
                    }
                    if original == nil { original = hit(origin) }
                    if let original {
                        work.selection = original.id
                        target = work.target
                        work.checkpoint()
                    }
                }
            }
            defer {
                if [.cancelled, .ended, .failed].contains(g.state) {
                    input.vertical = false
                    input.horizontal = false
                    start = nil
                    original = nil
                    target = nil
                }
            }
            guard let start, g.state != .cancelled && g.state != .failed else { return }
            guard var node = original else {
                if input.hand || start.zoom > 1 {
                    input.viewport = start.adjusted(in: input.fit, zoom: start.zoom, anchor: .zero, translation: delta)
                }
                return
            }
            guard target == work.target, canvas.width > 0, canvas.height > 0 else { return }
            if let corner {
                // Preserve the layer's aspect policy if it crosses the full-size threshold.
                if node.kind == "image" { node["scaling"] = node.scalesWithCanvas ? "canvas" : "uniform" }
                node.box = node.resizing(corner, by: delta, in: canvas.size)
            } else {
                var r = node.frame(in: canvas.size).offsetBy(dx: delta.x, dy: delta.y)
                let cx = canvas.width / 2 - r.midX, cy = canvas.height / 2 - r.midY
                input.vertical = input.snapping && abs(cx) < 5
                input.horizontal = input.snapping && abs(cy) < 5
                if input.vertical { r.origin.x += cx }
                if input.horizontal { r.origin.y += cy }
                if node.kind == "button" {
                    r.origin.x = min(canvas.width - r.width, max(0, r.minX))
                    r.origin.y = min(canvas.height - r.height, max(0, r.minY))
                }
                node.box = node.referenceRect(r, in: canvas.size)
            }
            work.node = node
        }
    }
}
