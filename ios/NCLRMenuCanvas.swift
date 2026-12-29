import SwiftUI
import UIKit

// Preview and play use the same controls, media decoders and transforms.
private final class MenuControl: UIControl {
    var node: MenuNode
    private let image = MenuImageView()
    private let caption = UILabel()
    private var sceneView: MenuScene?
    private var emitter: CAEmitterLayer?
    private var movie: MenuMovieView?
    private var choices: [String: [URL]] = [:]
    private var hovered = false
    var artworkOverride: String?
    private var limit: Int
    private var previous = ""
    private var started = CACurrentMediaTime()
    private var pausedAt: CFTimeInterval?
    private var condition = true
    private var disappear: Double?
    private var available = false
    private var shift: CGFloat = 0
    var onPress: ((MenuNode) -> Void)?

    init(_ node: MenuNode, files: MenuFiles, quality: Int) {
        self.node = node
        limit = quality
        super.init(frame: .zero)
        clipsToBounds = true
        isUserInteractionEnabled = node.kind == "button"
        if node.kind == "button" {
            accessibilityTraits = .button
            isAccessibilityElement = true
            addTarget(self, action: #selector(press), for: .touchUpInside)
            addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(hover(_:))))
        }
        let file = files.url(node["image"])
        if ["panorama", "player", "entity"].contains(node.kind) {
            let view = MenuScene(frame: .zero)
            view.configure(node: node, files: files)
            sceneView = view
            addSubview(view)
        } else if node.kind == "particles" {
            decorate()
        } else if let file, ["mov", "mp4", "m4v"].contains(file.pathExtension.lowercased()) {
            let view = MenuMovieView()
            view.isUserInteractionEnabled = false
            view.play(file)
            movie = view
            addSubview(view)
        } else {
            choices["image"] =
                node.frames.isEmpty ? [file].compactMap { $0 } : node.frames.compactMap { files.url($0) }
            for name in ["hover", "pressed"] {
                if let url = files.url(node[name]) { choices[name] = [url] }
            }
            image.configure(MenuTexture(node))
            image.contentMode = node.full && !MenuTexture(node).active ? .scaleAspectFill : .scaleToFill
            image.layer.magnificationFilter = .nearest
            addSubview(image)
            updateArtwork()
        }
        if node.kind == "button" || node.kind == "text" {
            caption.textColor = UIColor.menu(node["color"])
            caption.textAlignment = .center
            caption.numberOfLines = node.kind == "button" ? 1 : 0
            caption.adjustsFontSizeToFitWidth = true
            caption.minimumScaleFactor = 0.5
            caption.shadowColor = .black.withAlphaComponent(0.65)
            caption.shadowOffset = CGSize(width: 0.8, height: 1)
            addSubview(caption)
        }
    }
    required init?(coder: NSCoder) { nil }
    private func decorate() {
        let particles = CAEmitterLayer()
        particles.emitterShape = .rectangle
        let dot = CAEmitterCell()
        let snow = node["effect"] == "snow"
        let tint = UIColor.menu(node["particleColor"].isEmpty ? (snow ? "FFFFFF" : "FFE68F") : node["particleColor"])
        dot.contents =
            UIGraphicsImageRenderer(size: CGSize(width: 10, height: 10)).image { image in
                image.cgContext.setFillColor(tint.withAlphaComponent(0.25).cgColor)
                image.cgContext.fillEllipse(in: CGRect(x: 0, y: 0, width: 10, height: 10))
                image.cgContext.setFillColor(tint.cgColor)
                image.cgContext.fillEllipse(in: CGRect(x: 3, y: 3, width: 4, height: 4))
            }.cgImage
        dot.birthRate = Float(node.number("density", 10, 1...50))
        dot.lifetime = snow ? 12 : 5
        dot.scale = 0.25
        dot.scaleRange = 0.18
        dot.velocity = snow ? 64 : 15
        dot.velocityRange = 12
        dot.emissionLongitude = snow ? .pi / 2 : -.pi / 2
        dot.emissionRange = snow ? 0.4 : .pi
        dot.alphaSpeed = snow ? -0.07 : -0.17
        particles.emitterCells = [dot]
        layer.addSublayer(particles)
        emitter = particles
    }
    func update(_ next: MenuNode) {
        guard node != next else { return }
        if node["color"] != next["color"] { caption.textColor = .menu(next["color"]) }
        if MenuTexture(node) != MenuTexture(next) {
            image.configure(MenuTexture(next))
            image.contentMode = next.full && !MenuTexture(next).active ? .scaleAspectFill : .scaleToFill
        }
        node = next
    }
    func canReuse(_ next: MenuNode, quality: Int) -> Bool {
        guard next.kind == node.kind, quality == limit, next.frames == node.frames else { return false }
        if ["player", "entity", "panorama", "particles"].contains(node.kind) {
            return node.props == next.props
        }
        return ["image", "hover", "pressed", "fps"].allSatisfy { node[$0] == next[$0] }
    }
    private func updateArtwork() {
        let pressed = artworkOverride == "pressed" || isHighlighted
        let hover = artworkOverride == "hover" || hovered || pressed
        let key = pressed && choices["pressed"] != nil ? "pressed" : (hover && choices["hover"] != nil ? "hover" : "image")
        guard previous != key else { return }
        previous = key
        image.show(choices[key] ?? [], limit: limit, fps: Double(node.number("fps", 12, 1...30)),
                   cacheNormal: key == "image" && node.kind == "button")
        if node.kind == "button" {
            let plain = choices[key]?.isEmpty != false
            backgroundColor = plain ? UIColor(white: 0.16, alpha: 0.87) : .clear
            layer.borderColor = UIColor.white.withAlphaComponent(0.5).cgColor
            layer.borderWidth = plain ? 1 : 0
            layer.cornerRadius = plain ? 5 : 0
        }
    }
    override func layoutSubviews() {
        super.layoutSubviews()
        image.frame = bounds
        sceneView?.frame = bounds
        movie?.frame = bounds
        caption.frame = bounds.insetBy(dx: min(4, bounds.width / 8), dy: 0)
        emitter?.frame = bounds
        emitter?.emitterSize = CGSize(width: bounds.width, height: node["effect"] == "snow" ? 2 : bounds.height)
        emitter?.emitterPosition = CGPoint(x: bounds.midX, y: node["effect"] == "snow" ? 0 : bounds.midY)
    }
    @objc private func press() { onPress?(node) }
    @objc private func hover(_ g: UIHoverGestureRecognizer) { hovered = g.state == .began || g.state == .changed }
    func setPaused(_ value: Bool) {
        guard value != (pausedAt != nil) else { return }
        let now = CACurrentMediaTime()
        if value {
            pausedAt = now
            if node.kind == "button" {
                cancelTracking(with: nil)
                isHighlighted = false
                hovered = false
                shift = 0
                updateArtwork()
            }
            if let emitter {
                let time = emitter.convertTime(now, from: nil)
                emitter.speed = 0
                emitter.timeOffset = time
            }
        } else if let pausedAt {
            started += now - pausedAt
            if let end = disappear { disappear = end + now - pausedAt }
            self.pausedAt = nil
            if let emitter {
                let time = emitter.timeOffset
                emitter.speed = 1
                emitter.timeOffset = 0
                emitter.beginTime = 0
                emitter.beginTime = emitter.convertTime(now, from: nil) - time
            }
        }
        image.setPaused(value)
        movie?.setPaused(value)
        sceneView?.scene?.isPaused = value
    }
    func refresh(_ env: MenuEnvironment, scale: CGFloat, editing: Bool, mask: UInt64) {
        image.canvasScale = scale
        let visible = env.matches(node["condition"])
        let active = MenuDocument.allowed(node["action"], surface: mask)
        let next = (editing || visible) && (node.kind != "button" || active)
        if editing { disappear = nil }
        if next != condition {
            condition = next
            if next {
                started = CACurrentMediaTime()
                disappear = nil
            } else if available && !editing {
                disappear = CACurrentMediaTime()
            }
        }
        available = true
        isUserInteractionEnabled = !editing && next && node.kind == "button"
        isHidden = !next && disappear == nil
        if node.kind == "button" || node.kind == "text" {
            let text = env.expand(node.label)
            caption.text = text
            accessibilityLabel = text.isEmpty ? MenuDocument.labels[node["action"]] : text
            caption.font = .systemFont(
                ofSize: max(5, node.number("size", node.kind == "text" ? 16 : 12, 6...96) * scale), weight: .semibold)
        }
    }
    var followsPointer: Bool {
        sceneView != nil || node.number("px", 0, -120...120) != 0 || node.number("py", 0, -120...120) != 0
    }
    func setTrackingRate(_ moving: Bool) {
        sceneView?.preferredFramesPerSecond = moving ? 60 : 24
    }
    func tick(_ now: Double, point: CGPoint, scale: CGFloat, still: Bool, editing: Bool, shiftWeight: CGFloat) {
        guard !isHidden else { return }
        let t = CGFloat(now - started)
        let time = t - node.number("delay", 0, 0...30)
        let fade = node.number("fade", 0, 0...8)
        let opacity = node.number("opacity", 1, 0...1)
        alpha = opacity * (editing ? 1 : time < 0 ? 0 : fade > 0 ? min(1, time / fade) : 1)
        if let end = disappear {
            let duration = node.number("fadeOut", 0, 0...3)
            if duration <= 0 || now - end >= Double(duration) {
                disappear = nil
                isHidden = true
                return
            }
            alpha *= 1 - CGFloat(now - end) / duration
        }
        if node.kind == "button" { updateArtwork() }
        guard !still else {
            transform = CGAffineTransform(rotationAngle: node.number("rotation", 0, -360...360) * .pi / 180)
            sceneView?.orient(.zero, time: 0)
            return
        }
        sceneView?.orient(point, time: Double(t))
        let target: CGFloat = isHighlighted ? -1 : hovered ? 1 : 0
        shift += (target - shift) * shiftWeight
        var dx = node.number("px", 0, -120...120) * point.x
        var dy = node.number("py", 0, -120...120) * point.y
        var zoom: CGFloat = 1
        switch node["motion"] {
        case "slide":
            dx += 14 * sin(t * 0.6)
            zoom = 1.08
        case "float": dy += 5 * sin(t * 2)
        case "pulse": zoom = 1 + 0.03 * sin(t * 3)
        case "scale": zoom = 1 + 0.06 * shift
        default: break
        }
        if node.full { zoom += max(abs(dx) / 320, abs(dy) / 180) }
        let angle = node.number("rotation", 0, -360...360) * CGFloat.pi / 180
        transform = CGAffineTransform(translationX: dx * scale, y: dy * scale).rotated(by: angle).scaledBy(
            x: zoom, y: zoom)
    }
}

final class MenuCanvas: UIView {
    private var controls: [MenuControl] = []
    private var page: MenuPage?
    private var env = MenuEnvironment(values: [:], variables: [:])
    private var files: MenuFiles?
    private var editing = false
    private var sourceRoot: URL?
    private var surface: UInt64 = .max
    private var parallax = MenuParallax()
    private var followsPointer = false
    private var displayLink: CADisplayLink?
    private var lastFrame: CFTimeInterval?
    @MainActor private final class FrameTarget: NSObject {
        weak var canvas: MenuCanvas?
        @objc func animateMenuParallax(_ link: CADisplayLink) {
            guard let canvas else { link.invalidate(); return }
            canvas.animate()
        }
    }
    private(set) var paused = false
    private var tickSecond = -1
    private let start = CACurrentMediaTime()
    private let music = MenuAudio()
    private let sound = MenuAudio()
    private var currentMusic: URL?
    private var audible = false
    var action: ((MenuNode) -> Void)?
    private let sky = CAGradientLayer()
    override init(frame: CGRect) {
        super.init(frame: frame)
        clipsToBounds = true
        sky.colors = [
            UIColor(red: 0.09, green: 0.17, blue: 0.23, alpha: 1).cgColor,
            UIColor(red: 0.12, green: 0.32, blue: 0.32, alpha: 1).cgColor,
            UIColor(red: 0.06, green: 0.09, blue: 0.13, alpha: 1).cgColor,
        ]
        layer.addSublayer(sky)
        let move = UIHoverGestureRecognizer(target: self, action: #selector(point(_:)))
        move.cancelsTouchesInView = false
        addGestureRecognizer(move)
        let finger = UILongPressGestureRecognizer(target: self, action: #selector(point(_:)))
        finger.allowedTouchTypes = [UITouch.TouchType.direct.rawValue, UITouch.TouchType.pencil.rawValue] as [NSNumber]
        finger.minimumPressDuration = 0
        finger.allowableMovement = .greatestFiniteMagnitude
        finger.cancelsTouchesInView = false
        finger.delaysTouchesEnded = false
        addGestureRecognizer(finger)
    }
    required init?(coder: NSCoder) { nil }
    @objc private func point(_ g: UIGestureRecognizer) {
        guard followsPointer, !editing, !paused, window != nil, !UIAccessibility.isReduceMotionEnabled else { return }
        let active = g.state == .began || g.state == .changed
        let target = active ? MenuParallax.normalized(g.location(in: self), in: bounds) : nil
        parallax.track(target, hovering: g is UIHoverGestureRecognizer, at: CACurrentMediaTime())
        updateFrameRate()
    }
    override func didMoveToWindow() {
        super.didMoveToWindow()
        updatePlayback()
    }
    func setPaused(_ value: Bool) {
        guard paused != value else { return }
        paused = value
        isUserInteractionEnabled = !value
        updatePlayback()
    }
    private func updatePlayback() {
        let running = window != nil && !paused
        displayLink?.invalidate()
        displayLink = nil
        lastFrame = nil
        controls.forEach { $0.setPaused(!running) }
        music.setPaused(!running)
        if running {
            tickSecond = -1
            let target = FrameTarget()
            target.canvas = self
            let link = CADisplayLink(target: target, selector: #selector(FrameTarget.animateMenuParallax(_:)))
            displayLink = link
            animate()
            link.add(to: .main, forMode: .common)
        } else {
            parallax.pause()
            sound.stop()
        }
    }
    deinit { displayLink?.invalidate() }
    private func updateFrameRate() {
        guard let link = displayLink else { return }
        let rate: Float = parallax.moving ? 60 : 30
        guard link.preferredFrameRateRange.preferred != rate else { return }
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: rate, preferred: rate)
        controls.forEach { $0.setTrackingRate(parallax.moving) }
    }
    private var scale: CGFloat { min(bounds.width / 640, bounds.height / 360) }
    override func layoutSubviews() {
        super.layoutSubviews()
        sky.frame = bounds
        let safe = window is MenuWindow ? safeAreaLayoutGuide.layoutFrame : bounds
        for control in controls {
            let r = control.node.positioned(in: bounds.size, safe: safe)
            control.bounds = CGRect(origin: .zero, size: r.size)
            control.center = CGPoint(x: r.midX, y: r.midY)
        }
        refresh()
    }
    private func refresh() {
        env.values["guiwidth"] = String(Int(bounds.width))
        env.values["guiheight"] = String(Int(bounds.height))
        let tablet =
            window is MenuWindow ? UIDevice.current.userInterfaceIdiom == .pad : bounds.width <= bounds.height * 1.6
        env.values["device"] = tablet ? "ipad" : "phone"
        for control in controls { control.refresh(env, scale: scale, editing: editing, mask: surface) }
        if audible, !paused, window != nil, let files {
            let track = page?.items.first { !$0.hidden && $0.kind == "music" && env.matches($0["condition"]) }
            let url = track.flatMap { files.url($0["image"]) }
            if url != currentMusic {
                currentMusic = url
                music.play(url, loop: true, volume: Float(track?.number("volume", 0.5, 0...1) ?? 0))
            }
        }
    }
    private func animate() {
        let now = CACurrentMediaTime()
        let second = Int(now - start)
        if tickSecond != second {
            tickSecond = second
            env.values["seconds"] = String(second)
            let date = Date()
            env.values["time"] = DateFormatter.localizedString(from: date, dateStyle: .none, timeStyle: .medium)
            env.values["date"] = DateFormatter.localizedString(from: date, dateStyle: .short, timeStyle: .none)
            refresh()
        }
        let still = editing || UIAccessibility.isReduceMotionEnabled
        if still { parallax = MenuParallax() }
        let point = parallax.sample(at: now)
        updateFrameRate()
        // Preserve the original 30 Hz button response while tracking at 60 Hz.
        let delta = lastFrame.map { min(0.05, max(0, now - $0)) } ?? 1.0 / 30
        let weight = CGFloat(1 - pow(0.66, delta * 30))
        lastFrame = now
        controls.forEach { $0.tick(now, point: point, scale: scale, still: still, editing: editing, shiftWeight: weight) }
    }
    func display(
        _ page: MenuPage, files: MenuFiles, context: MenuEnvironment, mask: UInt64, editing: Bool, audio: Bool,
        artworkID: String? = nil, artwork: String? = nil
    ) {
        let changedProfile = env.values["loader"] != context.values["loader"]
        self.env = context
        self.env.values["page"] = page.id
        self.surface = mask
        self.files = files
        self.audible = audio
        if !audio {
            music.stop()
            currentMusic = nil
        }
        let changedCanvas = self.editing != editing || changedProfile || sourceRoot != files.root
        let reset = changedCanvas || self.page?.id != page.id
        sourceRoot = files.root
        self.page = page
        self.editing = editing
        var old = Dictionary(uniqueKeysWithValues: controls.map { ($0.node.id, $0) })
        var new: [MenuControl] = []
        var scenes = 0
        var movies = 0
        var particles = 0
        let count = max(1, page.items.filter { !$0["image"].isEmpty || !$0.frames.isEmpty }.count)
        let quality = min(1920, Int(sqrt(9_000_000.0 / Double(count))))
        for node in page.items where node.kind != "music" && !node.hidden {
            if node.kind == "button", context.values["loader"] == "fabric", !MenuProfile.fabric.supports(node["action"]) {
                continue
            }
            if ["panorama", "player", "entity"].contains(node.kind) {
                scenes += 1
                if scenes > 3 { continue }
            }
            if ["mp4", "m4v", "mov"].contains((node["image"] as NSString).pathExtension.lowercased()) {
                movies += 1
                if movies > 1 { continue }
            }
            if node.kind == "particles" {
                particles += 1
                if particles > 2 { continue }
            }
            let control: MenuControl
            let limit = node.kind == "button" ? min(quality, 640) : quality
            if !reset, let existing = old[node.id], existing.canReuse(node, quality: limit) {
                control = existing
                control.update(node)
                old.removeValue(forKey: node.id)
            } else {
                control = MenuControl(
                    node, files: files, quality: limit)
                control.onPress = { [weak self] button in
                    guard let self, !self.editing, !self.paused, self.window != nil else { return }
                    if self.audible, let file = files.url(button["sound"]) {
                        self.sound.play(file, loop: false, volume: Float(button.number("volume", 0.7, 0...1)))
                    }
                    self.action?(button)
                }
            }
            control.artworkOverride = editing && artworkID == node.id ? artwork : nil
            control.setPaused(paused || window == nil)
            if control.superview !== self { addSubview(control) }
            new.append(control)
        }
        old.values.forEach { $0.removeFromSuperview() }
        if !controls.elementsEqual(new, by: { $0 === $1 }) { new.forEach { bringSubviewToFront($0) } }
        controls = new
        followsPointer = !editing && controls.contains { $0.followsPointer }
        // A button can navigate before its recognizer sends touch-up. Keep
        // the visible offset across pages, but release that outgoing touch.
        if !followsPointer || changedCanvas {
            parallax = MenuParallax()
        } else if reset {
            parallax.track(nil, hovering: false, at: CACurrentMediaTime())
        }
        if parallax.moving { controls.forEach { $0.setTrackingRate(true) } }
        tickSecond = -1
        setNeedsLayout()
        animate()
    }
}

struct MenuCanvasPreview: UIViewRepresentable {
    let page: MenuPage
    let files: MenuFiles
    let profile: MenuProfile
    let version: String
    let screen: String
    var preview = false
    var audio = false
    var vars: [String: String]
    var artworkID: String?
    var artwork: String?
    var pressed: ((MenuNode) -> Void)?
    func makeUIView(context: Context) -> MenuCanvas { MenuCanvas(frame: .zero) }
    func updateUIView(_ view: MenuCanvas, context: Context) {
        let mask = profile.previewMask(screen)
        var sample = MenuEnvironment.menu(profile, version: version, player: "Alex", variables: vars)
        sample.surface(mask)
        view.action = pressed
        view.display(page, files: files, context: sample, mask: mask, editing: !preview, audio: audio,
                     artworkID: artworkID, artwork: artwork)
    }
}
