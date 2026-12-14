import Foundation
import ImageIO
import UniformTypeIdentifiers

// Position is relative to the home content column. Scaling keeps the feet planted.
struct HomePlacement: Codable, Equatable {
    static let key = "nclr.home.placement"
    var x: CGFloat = 0.20
    var feet: CGFloat = 0.688
    var scale: CGFloat = 1
    var yaw: CGFloat = 45

    static func load(from defaults: UserDefaults = .standard) -> Self {
        guard let data = defaults.data(forKey: key),
              let value = try? JSONDecoder().decode(Self.self, from: data),
              (0...1).contains(value.x), (0...1).contains(value.feet),
              (0.5...2).contains(value.scale), (-180...180).contains(value.yaw)
        else { return Self() }
        return value
    }

    static let footOffset: CGFloat = 0.386

    struct Layout {
        let frame: CGRect
        let horizontal: ClosedRange<CGFloat>
        let vertical: ClosedRange<CGFloat>
    }

    func layout(in size: CGSize) -> Layout {
        guard size.width > 0, size.height > 0 else {
            return Layout(frame: .zero, horizontal: 0...1, vertical: 0...1)
        }
        let height = min(size.height * 0.48, size.width * 0.49) * scale
        let width = height * 0.62
        let margin = width / (2 * size.width)
        let horizontal = margin...(1 - margin)
        // With orthographicScale 21 the visible body spans about 32/42 of the stage.
        let top = (0.41 + Self.footOffset) * height / size.height
        let bottom = 1 - (0.41 - Self.footOffset) * height / size.height
        let vertical = top...bottom
        let centerX = min(max(x, horizontal.lowerBound), horizontal.upperBound) * size.width
        let centerY = min(max(feet, top), bottom) * size.height - height * Self.footOffset
        let frame = CGRect(x: centerX - width / 2, y: centerY - height / 2, width: width, height: height)
        return Layout(frame: frame, horizontal: horizontal, vertical: vertical)
    }
}

enum HomeBackground {
    static let url = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("NCLRHomeBackground")

    // Read while the picker URL is valid and avoid decoding a full-size camera image.
    static func read(_ url: URL) -> CGImage? {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 3072,
            kCGImageSourceShouldCacheImmediately: true
        ]
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }

    private static let cache = NSCache<NSURL, CGImage>()

    static func load(from file: URL = url) -> CGImage? {
        if let hit = cache.object(forKey: file as NSURL) { return hit }
        guard FileManager.default.fileExists(atPath: file.path),
              let source = CGImageSourceCreateWithURL(file as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        cache.setObject(image, forKey: file as NSURL)
        return image
    }

    static func write(_ image: CGImage?, to file: URL = url) throws {
        let files = FileManager.default
        guard let image else {
            if files.fileExists(atPath: file.path) { try files.removeItem(at: file) }
            cache.removeObject(forKey: file as NSURL)
            return
        }
        let opaque = [.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo)
        let type: UTType = opaque ? .jpeg : .png
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data, type.identifier as CFString, 1, nil)
        else { throw CocoaError(.fileWriteUnknown) }
        CGImageDestinationAddImage(destination, image, [kCGImageDestinationLossyCompressionQuality: 0.93] as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { throw CocoaError(.fileWriteUnknown) }
        try files.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: file, options: .atomic)
        cache.setObject(image, forKey: file as NSURL)
    }
}
