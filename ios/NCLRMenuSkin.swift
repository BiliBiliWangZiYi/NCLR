import SceneKit
import UIKit

/// Shared by the menu, the editor and the launcher wardrobe. UVs always refer
/// to the uninflated cuboid, including on HD textures and three-pixel arms.
@objc(NCLRPlayerSkin)
final class PlayerSkin: NSObject {
    @objc(addTo:skin:slim:spreadArms:)
    static func add(to rig: SCNNode, skin: UIImage, slim: Bool, spreadArms: Bool) {
        guard let texture = skin.cgImage else { return }
        let legacy = texture.width == texture.height * 2
        let modern = texture.width == texture.height
        let unit = CGFloat(texture.width) / 64
        let arm = modern && slim ? 3 : 4

        func box(_ width: Int, _ height: Int, _ depth: Int, _ uv: (Int, Int),
                 grow: CGFloat = 0, mirror: Bool = false) -> SCNNode {
            let (u, v) = uv
            let outer = grow > 0
            let box = SCNBox(width: CGFloat(width) + 2 * grow, height: CGFloat(height) + 2 * grow,
                             length: CGFloat(depth) + 2 * grow, chamferRadius: 0)
            let side = v + depth
            let start = u + depth
            let end = start + width
            var faces = [
                (start, side, width, height), (end, side, depth, height),
                (end + depth, side, width, height), (u, side, depth, height),
                (start, v, width, depth), (end, v, width, depth),
            ]
            // A legacy left limb is the reflected right limb, including its side faces.
            if mirror { faces.swapAt(1, 3) }
            box.materials = faces.map { x, y, w, h in
                let rect = CGRect(x: CGFloat(x) * unit, y: CGFloat(y) * unit,
                                  width: CGFloat(w) * unit, height: CGFloat(h) * unit)
                let material = SCNMaterial()
                material.lightingModel = .constant
                material.diffuse.magnificationFilter = .nearest
                material.diffuse.minificationFilter = .nearest
                material.diffuse.mipFilter = .none
                material.diffuse.contents = outer ? UIColor.clear : UIColor.black
                if let part = texture.cropping(to: rect) {
                    let face = UIImage(cgImage: part)
                    if outer {
                        material.diffuse.contents = face
                    } else {
                        // The base layer is opaque even when an editor left holes in the PNG.
                        let format = UIGraphicsImageRendererFormat()
                        format.opaque = true
                        format.scale = 1
                        material.diffuse.contents = UIGraphicsImageRenderer(size: face.size, format: format).image { c in
                            c.cgContext.setFillColor(UIColor.black.cgColor)
                            c.fill(CGRect(origin: .zero, size: face.size))
                            c.cgContext.interpolationQuality = .none
                            if mirror {
                                c.cgContext.translateBy(x: face.size.width, y: 0)
                                c.cgContext.scaleBy(x: -1, y: 1)
                            }
                            face.draw(at: .zero)
                        }
                    }
                }
                if outer {
                    material.blendMode = .alpha
                    material.transparencyMode = .aOne
                    material.writesToDepthBuffer = false
                    material.readsFromDepthBuffer = true
                }
                return material
            }
            let node = SCNNode(geometry: box)
            node.renderingOrder = outer ? 1 : 0
            return node
        }

        func part(_ name: String, _ size: (Int, Int, Int), _ position: SCNVector3,
                  _ base: (Int, Int), _ overlay: (Int, Int), mirror: Bool = false, roll: Float = 0) {
            let (w, h, d) = size
            let body = box(w, h, d, base, mirror: mirror)
            body.name = name
            body.position = position
            body.eulerAngles.z = roll
            rig.addChildNode(body)
            guard modern || (name == "head" && legacy && hasLegacyHat(texture)) else { return }
            let outer = box(w, h, d, overlay, grow: name == "head" ? 0.5 : 0.25)
            outer.name = "nclr.skin.outer." + name
            body.addChildNode(outer)
        }
        part("head", (8, 8, 8), SCNVector3(0, 12, 0), (0, 0), (32, 0))
        part("body", (8, 12, 4), SCNVector3(0, 2, 0), (16, 16), (16, 32))
        let x = 4 + Float(arm) / 2
        let roll: Float = spreadArms ? 0.09 : 0
        part("right_arm", (arm, 12, 4), SCNVector3(-x, 2, 0), (40, 16), (40, 32), roll: -roll)
        part("left_arm", (arm, 12, 4), SCNVector3(x, 2, 0), legacy ? (40, 16) : (32, 48), (48, 48),
             mirror: legacy, roll: roll)
        part("right_leg", (4, 12, 4), SCNVector3(-2, -10, 0), (0, 16), (0, 32))
        part("left_leg", (4, 12, 4), SCNVector3(2, -10, 0), legacy ? (0, 16) : (16, 48), (0, 48),
             mirror: legacy)
    }

    /// Match the engine's legacy transparency rule. Some 64x32 files filled
    /// the entire right half with opaque pixels, including the unused hat area.
    private static func hasLegacyHat(_ image: CGImage) -> Bool {
        let side = image.height
        let format = CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
        guard let region = image.cropping(to: CGRect(x: side, y: 0, width: side, height: side)),
              let rgba = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
                                   space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: format),
              let bytes = rgba.data else { return false }
        rgba.setBlendMode(.copy)
        rgba.draw(region, in: CGRect(x: 0, y: 0, width: side, height: side))
        let pixels = UnsafeRawBufferPointer(start: bytes, count: side * side * 4)
        return stride(from: 3, to: pixels.count, by: 4).contains { pixels[$0] < 128 }
    }
}
