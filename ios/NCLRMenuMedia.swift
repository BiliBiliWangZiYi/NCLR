import AVFoundation
import ImageIO
import SceneKit
import UIKit

extension UIColor {
    static func menu(_ hex: String) -> UIColor {
        let raw = String(hex.trimmingCharacters(in: CharacterSet(charactersIn: "#")).prefix(6))
        guard raw.count == 6, let v = UInt32(raw, radix: 16) else { return .white }
        return UIColor(
            red: CGFloat(v >> 16) / 255, green: CGFloat((v >> 8) & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1)
    }
}

struct MenuFiles {
    let root: URL
    let files: Set<String>
    var skin: URL?
    var slim = false

    func url(_ key: String) -> URL? {
        guard key.hasPrefix("assets/"), files.contains(key) else { return nil }
        var path = root
        for part in key.components(separatedBy: "/") {
            guard !part.isEmpty, !part.hasPrefix("."), !part.contains(":") && !part.contains("\\") else { return nil }
            path.appendPathComponent(part)
            guard let type = try? path.resourceValues(forKeys: [.isSymbolicLinkKey]), type.isSymbolicLink == false
            else { return nil }
        }
        return path
    }
}

private let decodeQueue = DispatchQueue(label: "nclr.menu.decode", qos: .userInitiated)
private let audioQueue = DispatchQueue(label: "nclr.menu.audio", qos: .userInitiated)

private func thumbnail(_ source: CGImageSource, at index: Int, limit: Int) -> UIImage? {
    let settings =
        [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: limit,
            kCGImageSourceShouldCacheImmediately: true,
        ] as [CFString: Any]
    guard let sourceInfo = CGImageSourceCopyPropertiesAtIndex(source, index, nil) as? [CFString: Any],
        let w = sourceInfo[kCGImagePropertyPixelWidth] as? Int,
        let h = sourceInfo[kCGImagePropertyPixelHeight] as? Int, (1...8192).contains(w),
        (1...8192).contains(h), w * h <= 24_000_000,
        let frame = CGImageSourceCreateThumbnailAtIndex(source, index, settings as CFDictionary)
    else { return nil }
    return UIImage(cgImage: frame)
}

// Compare source dimensions before downsampling. Distinct large images
// would otherwise all look like equally sized 512 px thumbnails.
func menuCubeSide(_ url: URL) -> Int? {
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
          let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
          let width = info[kCGImagePropertyPixelWidth] as? Int,
          let height = info[kCGImagePropertyPixelHeight] as? Int,
          width == height, (1...4096).contains(width) else { return nil }
    return width
}

func menuStill(_ url: URL?, limit: Int = 768) -> UIImage? {
    guard let url, let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
    return thumbnail(source, at: 0, limit: limit)
}

// Decode one display frame at a time. Slow decoders skip display ticks
// instead of accumulating frames or blocking the game's render queue.
private final class FrameSource {
    private var source: CGImageSource?
    private var index = 0
    private(set) var sourceScale: CGFloat = 1
    func next(urls: [URL], limit: Int, fps: Double) -> (UIImage?, Double) {
        let sequence = urls.count > 1
        let url = urls[index % urls.count]
        if sequence || source == nil {
            source = CGImageSourceCreateWithURL(url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary)
        }
        guard let source else { return (nil, 0) }
        let count = sequence ? urls.count : min(600, CGImageSourceGetCount(source))
        guard count > 0 else { return (nil, 0) }
        let i = sequence ? 0 : index % count
        let image = thumbnail(source, at: i, limit: limit)
        if let image, let meta = CGImageSourceCopyPropertiesAtIndex(source, i, nil) as? [CFString: Any],
            let w = meta[kCGImagePropertyPixelWidth] as? Int, let h = meta[kCGImagePropertyPixelHeight] as? Int
        {
            sourceScale = max(image.size.width, image.size.height) / CGFloat(max(1, max(w, h)))
        }
        index = (index + 1) % count
        if count == 1 || image == nil { return (image, 0) }
        var delay = 1 / fps
        if !sequence, let props = CGImageSourceCopyPropertiesAtIndex(source, i, nil) as? [CFString: Any] {
            let gif = props[kCGImagePropertyGIFDictionary] as? [CFString: Any]
            let png = props[kCGImagePropertyPNGDictionary] as? [CFString: Any]
            let gd = gif?[kCGImagePropertyGIFUnclampedDelayTime] ?? gif?[kCGImagePropertyGIFDelayTime]
            let pd = png?[kCGImagePropertyAPNGUnclampedDelayTime] ?? png?[kCGImagePropertyAPNGDelayTime]
            delay = (gd ?? pd) as? Double ?? delay
        }
        return (image, max(1.0 / 30, min(10, delay)))
    }
}

final class MenuImageView: UIImageView {
    private var current: [URL] = []
    private var job: FrameSource?
    private var frameTimer: Timer?
    private var decoding = false
    private var paused = false
    private var fps: Double = 12
    private var normal: (url: URL, image: UIImage, scale: CGFloat)?
    private var cacheNormal = false
    private var original: UIImage?
    private var sourceScale: CGFloat = 1
    private var renderedSize = CGSize.zero
    private var texture: MenuTexture?
    private var limit = 640
    var canvasScale: CGFloat = 1 {
        didSet { if oldValue != canvasScale { invalidateTexture() } }
    }
    func configure(_ mode: MenuTexture) {
        guard mode != texture else { return }
        texture = mode
        invalidateTexture()
    }
    private func invalidateTexture() {
        renderedSize = .zero
        if texture?.active != true { image = original }
        setNeedsLayout()
    }
    override func layoutSubviews() {
        super.layoutSubviews()
        guard let texture, texture.active, let cg = original?.cgImage, renderedSize != bounds.size,
            bounds.width > 0, bounds.height > 0, canvasScale > 0 else { return }
        renderedSize = bounds.size
        // Bound raster memory even for enlarged artwork or a very small tile.
        let budget = CGFloat(limit * limit)
        let format = UIGraphicsImageRendererFormat()
        format.scale = min(traitCollection.displayScale > 0 ? traitCollection.displayScale : 1,
                           sqrt(budget / (bounds.width * bounds.height)), 4096 / max(bounds.width, bounds.height))
        image = UIGraphicsImageRenderer(size: bounds.size, format: format).image { renderer in
            texture.draw(cg, in: renderer.cgContext, size: bounds.size, scale: canvasScale, sourceScale: sourceScale)
        }
    }
    func show(_ urls: [URL], limit: Int, fps: Double, cacheNormal: Bool) {
        guard urls != current else { return }
        frameTimer?.invalidate()
        frameTimer = nil
        job = nil
        decoding = false
        current = urls
        self.limit = limit
        self.fps = fps
        self.cacheNormal = cacheNormal
        guard !urls.isEmpty else {
            original = nil
            image = nil
            return
        }
        if cacheNormal, let normal, urls == [normal.url] {
            original = normal.image
            sourceScale = normal.scale
            invalidateTexture()
            return
        }
        job = FrameSource()
        decodeNext()
    }
    override func didMoveToWindow() {
        super.didMoveToWindow()
        updatePlayback()
    }
    func setPaused(_ value: Bool) {
        guard value != paused else { return }
        paused = value
        updatePlayback()
    }
    private func updatePlayback() {
        frameTimer?.invalidate()
        frameTimer = nil
        if !paused && window != nil { decodeNext() }
    }
    // At most one in-flight decode or scheduled tick per source. A hidden
    // canvas retains its current frame and resumes at the next one.
    private func decodeNext() {
        guard let source = job, !decoding else { return }
        decoding = true
        let urls = current, limit = self.limit, fps = self.fps
        decodeQueue.async { [weak self, weak source] in
            guard let source else { return }
            let (frame, delay) = autoreleasepool { source.next(urls: urls, limit: limit, fps: fps) }
            let sourceScale = source.sourceScale
            DispatchQueue.main.async {
                guard let self, self.job === source else { return }
                self.decoding = false
                self.original = frame
                self.sourceScale = sourceScale
                if frame == nil { self.image = nil }
                self.invalidateTexture()
                if delay == 0 {
                    self.job = nil
                    if self.cacheNormal, let frame, urls.count == 1 { self.normal = (urls[0], frame, sourceScale) }
                } else if !self.paused, self.window != nil {
                    let timer = Timer(timeInterval: delay, repeats: false) { [weak self] _ in
                        self?.decodeNext()
                    }
                    self.frameTimer = timer
                    RunLoop.main.add(timer, forMode: .common)
                }
            }
        }
    }
}

// Reject QuickTime external references and playlists even when the user
// supplied file has a familiar extension.
func menuMovie(_ url: URL) -> AVURLAsset? {
    guard url.isFileURL, ["mp4", "mov", "m4v"].contains(url.pathExtension.lowercased()),
        let handle = try? FileHandle(forReadingFrom: url)
    else { return nil }
    defer { try? handle.close() }
    guard let header = try? handle.read(upToCount: 12), header.count == 12,
        header[4..<8] == Data("ftyp".utf8)
    else { return nil }
    return AVURLAsset(
        url: url, options: [AVURLAssetReferenceRestrictionsKey: AVAssetReferenceRestrictions.forbidAll.rawValue])
}

final class MenuMovieView: UIView {
    private var player = AVQueuePlayer()
    private var looper: AVPlayerLooper?
    private var paused = false
    override class var layerClass: AnyClass { AVPlayerLayer.self }
    func play(_ file: URL) {
        guard let asset = menuMovie(file), let layer = layer as? AVPlayerLayer else { return }
        player.isMuted = true
        player.allowsExternalPlayback = false
        layer.videoGravity = .resizeAspectFill
        layer.player = player
        let item = AVPlayerItem(asset: asset)
        item.preferredMaximumResolution = CGSize(width: 1600, height: 1000)
        looper = AVPlayerLooper(player: player, templateItem: item)
        updatePlayback()
    }
    override func didMoveToWindow() {
        super.didMoveToWindow()
        updatePlayback()
    }
    func setPaused(_ value: Bool) {
        guard paused != value else { return }
        paused = value
        updatePlayback()
    }
    private func updatePlayback() {
        if paused || window == nil { player.pause() } else { player.play() }
    }
    deinit {
        player.pause()
        looper?.disableLooping()
    }
}

final class MenuAudio {
    private var player: AVAudioPlayer?
    private var token = UUID()
    private var paused = false
    func setPaused(_ value: Bool) {
        guard value != paused else { return }
        paused = value
        if value { player?.pause() }
        else if UIApplication.shared.applicationState == .active { player?.play() }
    }
    func stop() {
        token = UUID()
        player?.stop()
        player = nil
    }
    func play(_ file: URL?, loop: Bool, volume: Float) {
        stop()
        guard let file, ["ogg", "wav", "m4a", "mp3", "aac"].contains(file.pathExtension.lowercased()) else { return }
        let id = token
        audioQueue.async { [weak self] in
            guard self != nil else { return }
            var audio: AVAudioPlayer?
            if file.pathExtension.lowercased() == "ogg",
                let input = try? Data(contentsOf: file, options: .mappedIfSafe)
            {
                var size = 0
                let pointer = input.withUnsafeBytes { b in
                    b.bindMemory(to: UInt8.self).baseAddress.flatMap {
                        horizon_ios_menu_audio($0, input.count, &size)
                    }
                }
                if let pointer {
                    let wav = Data(
                        bytesNoCopy: pointer, count: size,
                        deallocator: .custom { p, n in
                            horizon_ios_free_menu_audio(p.assumingMemoryBound(to: UInt8.self), n)
                        })
                    audio = try? AVAudioPlayer(data: wav)
                }
            } else {
                audio = try? AVAudioPlayer(contentsOf: file)
            }
            guard let ready = audio else { return }
            ready.prepareToPlay()
            DispatchQueue.main.async { [weak self] in
                guard let self, self.token == id else { return }
                ready.volume = volume
                ready.numberOfLoops = loop ? -1 : 0
                self.player = ready
                if !self.paused && UIApplication.shared.applicationState == .active { ready.play() }
            }
        }
    }
    deinit { player?.stop() }
}

final class MenuScene: SCNView {
    let rig = SCNNode()
    private var panorama = false
    private let camera = SCNNode()
    func configure(node: MenuNode, files: MenuFiles) {
        let scene = SCNScene()
        self.scene = scene
        backgroundColor = .clear
        isUserInteractionEnabled = false
        preferredFramesPerSecond = 24
        allowsCameraControl = false
        autoenablesDefaultLighting = true
        camera.camera = SCNCamera()
        scene.rootNode.addChildNode(camera)
        pointOfView = camera
        scene.rootNode.addChildNode(rig)
        if node.kind == "panorama" {
            panorama = true
            let urls = node.frames.count == 6 ? node.frames.compactMap { files.url($0) } : []
            let sides = urls.compactMap(menuCubeSide)
            let faces = sides.count == 6 && Set(sides).count == 1
                ? urls.compactMap { menuStill($0, limit: 512) } : []
            if faces.count == 6 {
                scene.background.contents = faces
            } else if let image = menuStill(files.url(node["image"]), limit: 1536) {
                let sphere = SCNSphere(radius: 8)
                sphere.firstMaterial?.diffuse.contents = image
                sphere.firstMaterial?.isDoubleSided = true
                sphere.firstMaterial?.lightingModel = .constant
                rig.geometry = sphere
                rig.scale = SCNVector3(-1, 1, 1)

            }
            camera.camera?.fieldOfView = 74
            return
        }
        camera.camera?.usesOrthographicProjection = true
        camera.camera?.orthographicScale = 19
        camera.position = SCNVector3(0, 1, 66)
        let defaultSkin = Bundle.main.url(forResource: "NCLRDefaultSteve", withExtension: "png")
        let source = files.url(node["image"])
        if node.representsPlayer {
            let custom = menuStill(source, limit: 512)
            let account = custom == nil ? menuStill(files.skin, limit: 512) : nil
            if let skin = custom ?? account ?? menuStill(defaultSkin, limit: 512) {
                let slim = custom == nil ? (account != nil && files.slim) : node["model"] == "slim"
                PlayerSkin.add(to: rig, skin: skin, slim: slim, spreadArms: true)
                return
            }
        }
        let texture = menuStill(source, limit: 512)?.cgImage
        let animal =
            node.kind == "entity"
            && ["pig", "sheep", "cow", "chicken"].contains(
                node["entity"].replacingOccurrences(of: "minecraft:", with: ""))
        func part(
            _ w: Int, _ h: Int, _ d: Int, _ x: Float, _ y: Float, _ z: Float, _ u: Int, _ v: Int, _ color: UIColor
        ) -> SCNNode {
            let box = SCNBox(width: CGFloat(w), height: CGFloat(h), length: CGFloat(d), chamferRadius: 0)
            let faces = [
                (u + d, v + d, w, h), (u + d + w, v + d, d, h), (u + 2 * d + w, v + d, w, h), (u, v + d, d, h),
                (u + d, v, w, d), (u + d + w, v, w, d),
            ]
            box.materials = faces.map { x, y, w, h in
                let mat = SCNMaterial()
                mat.diffuse.contents = color
                if let texture {
                    let s = CGFloat(texture.width) / 64
                    let rect = CGRect(
                        x: CGFloat(x) * s, y: CGFloat(y) * s, width: CGFloat(w) * s, height: CGFloat(h) * s)
                    if let crop = texture.cropping(to: rect) {
                        mat.diffuse.contents = UIImage(cgImage: crop)
                        mat.diffuse.magnificationFilter = .nearest
                    }
                }
                return mat
            }
            let bone = SCNNode(geometry: box)
            bone.position = SCNVector3(x, y, z)
            rig.addChildNode(bone)
            return bone
        }
        if animal {
            let coat: UIColor =
                node["entity"].contains("pig") ? .systemPink : node["entity"].contains("cow") ? .brown : .white
            _ = part(10, 10, 16, 0, 0, 0, 28, 8, coat)
            _ = part(8, 8, 8, 0, 5, 9, 0, 0, coat)
            for x: Float in [-3, 3] {
                for z: Float in [-5, 5] { _ = part(4, 7, 4, x, -8, z, 0, 16, coat) }
                _ = part(1, 1, 1, x, 6, 13, 0, 0, .black)
            }
            let snout: UIColor = node["entity"].contains("pig") ? .systemRed : .lightGray
            _ = part(4, 3, 2, 0, 4, 14, 16, 0, snout)
            if node["entity"].contains("cow") {
                for x: Float in [-4, 4] { _ = part(2, 3, 2, x, 9, 9, 0, 0, .lightGray) }
                _ = part(11, 6, 6, 0, 2, -2, 0, 0, .white)
            }
            if node["entity"].contains("sheep") { _ = part(12, 12, 17, 0, 0, -1, 0, 0, .white) }
        } else {
            let tone: UIColor = node["entity"].contains("zombie") ? .systemGreen : .systemOrange
            _ = part(8, 8, 8, 0, 12, 0, 0, 0, tone)
            _ = part(8, 12, 4, 0, 2, 0, 16, 16, .systemTeal)
            let modern = (texture?.height ?? 0) == (texture?.width ?? -1)
            for x: Float in [-1, 1] {
                let mirrored = modern && x > 0
                let arm = part(4, 12, 4, x * 6, 2, 0, mirrored ? 32 : 40, mirrored ? 48 : 16, tone)
                arm.eulerAngles.z = x * 0.09
                _ = part(4, 12, 4, x * 2, -10, 0, mirrored ? 16 : 0, mirrored ? 48 : 16, .systemIndigo)
                if texture == nil { _ = part(1, 1, 1, x * 2, 12, 4, 0, 0, .black) }
            }
        }
    }
    func orient(_ p: CGPoint, time: Double) {
        if panorama {
            camera.eulerAngles = SCNVector3(Float(p.y) * 0.18, Float(time * 0.055) + Float(p.x) * 0.5, 0)
        } else {
            rig.eulerAngles = SCNVector3(
                0.1 - Float(p.y) * 0.16, Float(p.x) * 0.55 + Float(sin(time * 0.8)) * 0.32, 0)
        }
    }
}
