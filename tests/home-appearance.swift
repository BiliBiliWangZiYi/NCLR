// macOS: swiftc ios/NCLRHomeAppearance.swift tests/home-appearance.swift -o /tmp/nclr-home-test
import Foundation
import ImageIO
import UniformTypeIdentifiers

@main
struct HomeAppearanceTests {
    static func main() throws {
        let name = "NCLRHomeTest-" + UUID().uuidString
        let defaults = UserDefaults(suiteName: name)!
        let files = FileManager.default
        let folder = files.temporaryDirectory.appendingPathComponent(name)
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        defer {
            defaults.removePersistentDomain(forName: name)
            try? files.removeItem(at: folder)
        }

        let placement = HomePlacement(x: 0.72, feet: 0.65, scale: 1.2, yaw: -120)
        defaults.set(try JSONEncoder().encode(placement), forKey: HomePlacement.key)
        assert(HomePlacement.load(from: defaults) == placement)
        defaults.set(try JSONEncoder().encode(HomePlacement(scale: 9)), forKey: HomePlacement.key)
        assert(HomePlacement.load(from: defaults) == HomePlacement())
        for size in [CGSize(width: 439, height: 375), CGSize(width: 624, height: 393),
                     CGSize(width: 796, height: 744), CGSize(width: 300, height: 800)] {
            let frame = HomePlacement().layout(in: size).frame
            assert(abs(frame.midX / size.width - 0.20) < 0.0001)
            assert(abs((frame.midY + frame.height * 0.386) / size.height - 0.688) < 0.0001)
            for edge: CGFloat in [0, 1] {
                for scale: CGFloat in [0.5, 1, 2] {
                    let layout = HomePlacement(x: edge, feet: edge, scale: scale).layout(in: size)
                    let rect = layout.frame
                    assert(layout.horizontal.lowerBound < layout.horizontal.upperBound)
                    assert(layout.vertical.lowerBound < layout.vertical.upperBound)
                    let x = edge == 0 ? layout.horizontal.lowerBound : layout.horizontal.upperBound
                    let feet = edge == 0 ? layout.vertical.lowerBound : layout.vertical.upperBound
                    assert(HomePlacement(x: x, feet: feet, scale: scale).layout(in: size).frame == rect)
                    assert(rect.minX >= -0.001 && rect.maxX <= size.width + 0.001)
                    assert(rect.midY - rect.height * 0.4 >= 0 && rect.midY + rect.height * 0.4 <= size.height)
                }
            }
        }

        let source = folder.appendingPathComponent("portrait.jpg")
        let file = folder.appendingPathComponent("saved")
        let context = CGContext(data: nil, width: 4096, height: 1024, bitsPerComponent: 8,
                                bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        let image = context.makeImage()!
        let destination = CGImageDestinationCreateWithURL(source as CFURL, UTType.jpeg.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(destination, image, [kCGImagePropertyOrientation: 6] as CFDictionary)
        precondition(CGImageDestinationFinalize(destination))
        let portrait = HomeBackground.read(source)!
        assert(portrait.width == 768 && portrait.height == 3072)
        try HomeBackground.write(portrait, to: file)
        assert(HomeBackground.read(file)?.height == 3072)
        try HomeBackground.write(image, to: file)
        assert(HomeBackground.read(file)?.alphaInfo == .premultipliedLast ||
               HomeBackground.read(file)?.alphaInfo == .premultipliedFirst)
        assert(HomeBackground.load(from: file)?.width == 4096)
        try HomeBackground.write(nil, to: file)
        assert(!files.fileExists(atPath: file.path))
        try Data("invalid".utf8).write(to: file)
        assert(HomeBackground.load(from: file) == nil && HomeBackground.read(file) == nil)
        print("Home placement and image checks passed.")
    }
}
