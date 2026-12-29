import CoreGraphics
import Foundation

/// Insets refer to pixels in the source file. One source pixel normally spans
/// one unit of the menu's reference canvas, independently of screen density.
struct MenuTexture: Equatable {
    let x: Int
    let y: Int
    let tiled: Bool
    var active: Bool { x > 0 || y > 0 || tiled }

    init(_ node: MenuNode) {
        let legacy = node.number("border", 0, 0...512)
        x = Int(node.number("borderX", legacy, 0...512).rounded())
        y = Int(node.number("borderY", legacy, 0...512).rounded())
        tiled = node["tile"] == "1"
    }

    // The caller supplies a top-left, y-down drawing space (UIKit convention).
    // Clip the final repeat instead of stretching it. At most nine draw calls,
    // even for a one-pixel tile on a large background.
    func draw(_ image: CGImage, in ctx: CGContext, size: CGSize, scale: CGFloat, sourceScale: CGFloat = 1) {
        guard size.width > 0, size.height > 0, scale > 0, sourceScale > 0 else { return }
        let unit = scale / sourceScale
        let pixel = 1 / max(1, hypot(ctx.ctm.a, ctx.ctm.b))
        func spans(_ length: Int, _ inset: Int, _ target: CGFloat) -> [(CGFloat, CGFloat, CGFloat, CGFloat, Bool)] {
            let edge = CGFloat(min((length - 1) / 2, Int((CGFloat(inset) * sourceScale).rounded())))
            let cap = min(target / 2, (edge * unit / pixel).rounded() * pixel)
            let middle = CGFloat(length) - edge * 2
            return [
                (0, edge, 0, cap, false),
                (edge, middle, cap, target - cap * 2, tiled),
                (CGFloat(length) - edge, edge, target - cap, cap, false),
            ]
        }
        let columns = spans(image.width, x, size.width)
        let rows = spans(image.height, y, size.height)
        ctx.saveGState()
        defer { ctx.restoreGState() }
        ctx.interpolationQuality = .none
        ctx.setShouldAntialias(false)
        for (sx, sw, dx, dw, repeatX) in columns where sw > 0 && dw > 0 {
            for (sy, sh, dy, dh, repeatY) in rows where sh > 0 && dh > 0 {
                let src = CGRect(x: sx, y: sy, width: sw, height: sh)
                guard let piece = image.cropping(to: src) else { continue }
                let tw = repeatX ? max(pixel, sw * unit) : dw
                let th = repeatY ? max(pixel, sh * unit) : dh
                ctx.saveGState()
                ctx.clip(to: CGRect(x: dx, y: dy, width: dw, height: dh))
                ctx.translateBy(x: dx, y: dy + th)
                ctx.scaleBy(x: 1, y: -1)
                ctx.draw(piece, in: CGRect(x: 0, y: 0, width: tw, height: th), byTiling: repeatX || repeatY)
                ctx.restoreGState()
            }
        }
    }
}
