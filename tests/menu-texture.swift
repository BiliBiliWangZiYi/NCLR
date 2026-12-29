import CoreGraphics
import Foundation
import ImageIO

@main
struct MenuTextureTests {
    static func context(_ w: Int, _ h: Int) -> CGContext {
        let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                          space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        c.translateBy(x: 0, y: CGFloat(h))
        c.scaleBy(x: 1, y: -1)
        c.interpolationQuality = .none
        return c
    }
    static func check(_ source: CGImage, _ w: Int, _ h: Int, _ bx: Int, _ by: Int, _ scale: Int = 1) {
        let node = MenuNode(kind: "button", props: ["borderX": String(bx), "borderY": String(by), "tile": "1"])
        let width = w * scale, height = h * scale
        let target = context(width, height)
        let mode = MenuTexture(node)
        mode.draw(source, in: target, size: CGSize(width: width, height: height), scale: CGFloat(scale))
        let src = context(source.width, source.height)
        src.scaleBy(x: 1, y: -1)
        src.draw(source, in: CGRect(x: 0, y: -source.height, width: source.width, height: source.height))
        let expected = src.data!.assumingMemoryBound(to: UInt32.self)
        let actual = target.data!.assumingMemoryBound(to: UInt32.self)
        func map(_ i: Int, _ n: Int, _ length: Int, _ b: Int) -> Int {
            if i < b { return i }
            if i >= n - b { return length - (n - i) }
            return b + (i - b) % (length - 2 * b)
        }
        for y in 0..<height {
            for x in 0..<width {
                let tx = map(x / scale, w, source.width, bx)
                let ty = map(y / scale, h, source.height, by)
                let a = actual[y * width + x], b = expected[ty * source.width + tx]
                precondition(a == b, "Mismatch (\(x),\(y)) from (\(tx),\(ty)) \(a) != \(b)")
            }
        }
    }
    static func main() {
        let pattern = context(9, 7)
        for i in 0..<63 {
            pattern.data!.assumingMemoryBound(to: UInt32.self)[i] = 0xff000000 | UInt32(i * 1919)
        }
        let source = pattern.makeImage()!
        for (x, y) in [(1, 2), (0, 2), (3, 0), (0, 0)] {
            for s in [1, 2] { check(source, 35, 19, x, y, s) }
        }
        let old = MenuTexture(MenuNode(kind: "button", props: ["border": "2"]))
        precondition(old.x == 2 && old.y == 2 && !old.tiled)
        let tiny = context(2, 1)
        old.draw(source, in: tiny, size: CGSize(width: 2, height: 1), scale: 1)
        let single = source.cropping(to: CGRect(x: 0, y: 0, width: 1, height: 1))!
        check(single, 37, 19, 0, 0)
        print("PASS exact nine-slice pixels, partial tiles, independent axes, 1x/2x, 1px and legacy caps")
        for path in CommandLine.arguments.dropFirst() {
            let input = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil)!
            let image = CGImageSourceCreateImageAtIndex(input, 0, nil)!
            precondition(image.width == 80 && image.height == 20)
            for w in [98, 200] {
                for s in [1, 2] { check(image, w, 20, 5, 5, s) }
            }
            print("PASS Wildwood every pixel for 98x20 and 200x20", (path as NSString).lastPathComponent)
        }
    }
}
