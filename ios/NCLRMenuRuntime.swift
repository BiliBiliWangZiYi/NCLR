import UIKit

@objc(NCLRMenuWindow)
final class MenuWindow: UIWindow {
    override var canBecomeKey: Bool { false }
}

@MainActor
@objc(NCLRMenuRuntime)
final class MenuRuntime: NSObject {
    private static var session: MenuRuntime?
    private let document: MenuDocument
    private let profile: MenuProfile
    private let files: MenuFiles
    private var env: MenuEnvironment
    private var current: UInt64 = 0
    private var history: [String] = []
    private var pageID: String { history.last ?? (current & 3 == 2 ? "pause" : "title") }
    private weak var scene: UIWindowScene?
    private var window: MenuWindow?
    private weak var canvas: MenuCanvas?
    private weak var escape: UIButton?
    private var eviction: DispatchWorkItem?
    private var parked = false
    private var appInactive = false
    private var sceneInactive = false
    private var bypass: UInt64?
    private var pendingPress: UUID?
    private weak var alert: UIAlertController?
    private var active: Bool {
        !parked && !appInactive && !sceneInactive && scene?.activationState == .foregroundActive
            && UIApplication.shared.applicationState == .active
    }
    private var acceptsInput: Bool {
        active && window?.isHidden == false && canvas?.paused == false && current != 0 && bypass == nil
            && pendingPress == nil && alert == nil && horizon_ios_menu_surface() == current
    }

    @objc(configure:root:player:version:skin:fabric:)
    static func configure(_ data: Data, root: String, player: String, version: String, skin: String, fabric: Bool) {
        stop()
        guard !root.isEmpty, let info = try? JSONDecoder().decode(MenuSummary.self, from: data),
            info.document.validIDs && info.fabricDocument.validIDs && info.live && info.state.enabled
        else { return }
        let profile: MenuProfile = fabric ? .fabric : .native
        let slim = getenv("HORIZON_OFFLINE_SKIN_MODEL").map { String(cString: $0) == "slim" } ?? false
        session = MenuRuntime(
            document: info.layouts[profile], profile: profile,
            files: MenuFiles(
                root: URL(fileURLWithPath: root), files: Set(info.files),
                skin: skin.isEmpty ? nil : URL(fileURLWithPath: skin), slim: slim),
            player: player, version: version)
    }
    init(document: MenuDocument, profile: MenuProfile, files: MenuFiles, player: String, version: String) {
        self.document = document
        self.files = files
        self.profile = profile
        env = .menu(profile, version: version, player: player, variables: document.variables)
        super.init()
        let center = NotificationCenter.default
        for name in [UIApplication.willResignActiveNotification, UIScene.willDeactivateNotification] {
            center.addObserver(self, selector: #selector(inactive(_:)), name: name, object: nil)
        }
        for name in [UIApplication.didBecomeActiveNotification, UIScene.didActivateNotification] {
            center.addObserver(self, selector: #selector(reactivated(_:)), name: name, object: nil)
        }
        center.addObserver(self, selector: #selector(discardHiddenWindow),
                           name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
    }

    // UIKit takes the app switcher snapshot after these notifications. Freeze the
    // actual page in place, including a custom subpage or a confirmation dialog.
    @objc private func inactive(_ note: Notification) {
        if note.name == UIScene.willDeactivateNotification {
            guard let target = note.object as? UIWindowScene, scene === target else { return }
            sceneInactive = true
        } else {
            appInactive = true
        }
        freeze()
    }
    @objc private func reactivated(_ note: Notification) {
        if note.name == UIScene.didActivateNotification {
            guard let target = note.object as? UIWindowScene, scene === target else { return }
            sceneInactive = false
        } else {
            appInactive = false
        }
        if active { Self.tick(scene) }
    }
    @objc static func stop() {
        guard let s = session else { return }
        session = nil
        NotificationCenter.default.removeObserver(s)
        s.hide()
        s.discardHiddenWindow()
    }
    @objc static func suspend() {
        guard let s = session else { return }
        s.parked = true
        s.bypass = nil
        s.hide()
        s.discardHiddenWindow()
    }
    @objc(resumeInScene:)
    static func resume(in scene: UIWindowScene?) {
        session?.parked = false
        tick(scene)
    }
    @objc static func visible() -> Bool { session?.window?.isHidden == false }

    // Called synchronously while the HUD is being built. This mask is only a
    // candidate for display. Presses still require the engine's committed mask.
    @objc(prepareSurface:inScene:)
    static func prepareSurface(_ surface: UInt64, in scene: UIWindowScene?) -> Bool {
        guard let s = session, !s.parked, let scene else { return false }
        s.bind(scene)
        if let bypass = s.bypass {
            // The native screen may have gone away and returned between two
            // display-link ticks. Only a committed departure clears the opt-out.
            if horizon_ios_menu_surface() & 3 != bypass { s.bypass = nil }
            else if bypass == surface & 3 { return false }
        }
        guard s.active else { return visible() && s.current & 3 == surface & 3 }
        return s.show(surface, in: scene)
    }

    // A successful engine frame controls when the overlay can be taken down.
    // Neither a temporarily missing scene nor an interrupted app ends a session.
    @objc(tick:)
    static func tick(_ scene: UIWindowScene?) {
        guard let s = session, !s.parked else { return }
        guard let scene else { s.freeze(); return }
        s.bind(scene)
        guard s.active else { s.freeze(); return }
        let surface = horizon_ios_menu_surface()
        if let bypass = s.bypass {
            if bypass == surface & 3 {
                if s.current != 0 && !horizon_ios_menu_covered() { s.hide() }
                return
            }
            s.bypass = nil
        }
        if !s.show(surface, in: scene) { s.hide() }
    }
    private func bind(_ target: UIWindowScene) {
        guard target !== scene else { return }
        hide()
        discardHiddenWindow()
        scene = target
        sceneInactive = false
    }
    private func show(_ surface: UInt64, in scene: UIWindowScene) -> Bool {
        let kind = surface & 3
        guard kind == 1 || kind == 2 else { return false }
        if current == surface, let window, !window.isHidden {
            if canvas?.paused == true { thaw() }
            return true
        }
        let switching = kind != current & 3
        let destination = switching ? (kind == 2 ? "pause" : "title") : pageID
        guard document.page(destination) != nil else { return false }
        eviction?.cancel()
        eviction = nil
        cancelPress()
        if switching {
            history.removeAll()
            dismissAlert()
        }
        current = surface
        if window == nil { install(in: scene) }
        guard let window else { return false }
        UIView.performWithoutAnimation {
            self.render(animated: false)
            window.isHidden = false
            window.layoutIfNeeded()
            self.thaw()
        }
        return true
    }
    private func freeze() {
        cancelPress()
        canvas?.setPaused(true)
        escape?.isEnabled = false
    }
    private func thaw() {
        canvas?.setPaused(false)
        escape?.isEnabled = true
    }
    private func hide() {
        guard current != 0 else { return }
        freeze()
        dismissAlert()
        history.removeAll()
        current = 0
        window?.isHidden = true
        // Common round trips to the server list reuse the decoded layers and
        // model. Don't keep GPU and image resources for a whole game session.
        let item = DispatchWorkItem { [weak self] in self?.discardHiddenWindow() }
        eviction = item
        DispatchQueue.main.asyncAfter(deadline: .now() + 60, execute: item)
    }
    @objc private func discardHiddenWindow() {
        guard window?.isHidden == true else { return }
        eviction?.cancel()
        eviction = nil
        window?.rootViewController = nil
        window = nil
    }
    private func install(in scene: UIWindowScene) {
        let host = MenuHost()
        let win = MenuWindow(windowScene: scene)
        win.windowLevel = .normal + 1.5
        win.overrideUserInterfaceStyle = .dark
        win.rootViewController = host
        let root: UIView = host.view
        let canvas = MenuCanvas(frame: root.bounds)
        for view in [win, root, canvas] {
            view.backgroundColor = UIColor(white: 0.09, alpha: 1)
            view.isOpaque = true
        }
        canvas.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        canvas.action = { [weak self] node in self?.perform(node) }
        canvas.setPaused(true)
        root.addSubview(canvas)
        let exit = UIButton(type: .system)
        var config: UIButton.Configuration
        if #available(iOS 26.0, *) {
            config = .glass()
        } else {
            config = .plain()
            config.background.visualEffect = UIBlurEffect(style: .systemThinMaterialDark)
        }
        config.baseForegroundColor = .white
        config.cornerStyle = .capsule
        config.buttonSize = .small
        exit.configuration = config
        exit.accessibilityIdentifier = "nclr.menu.escape"
        exit.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(exit)
        NSLayoutConstraint.activate([
            exit.leadingAnchor.constraint(equalTo: root.safeAreaLayoutGuide.leadingAnchor, constant: 6),
            exit.topAnchor.constraint(equalTo: root.safeAreaLayoutGuide.topAnchor, constant: 5),
            exit.heightAnchor.constraint(greaterThanOrEqualToConstant: 32),
        ])
        exit.addAction(UIAction { [weak self] _ in self?.back() }, for: .touchUpInside)
        self.escape = exit
        self.canvas = canvas
        window = win
    }
    private func render(animated: Bool) {
        guard let canvas, let page = document.page(pageID) else { return }
        env.surface(current)
        escape?.configuration?.title = history.isEmpty ? "原生菜单" : "返回"
        let change = {
            canvas.display(
                page, files: self.files, context: self.env, mask: self.current, editing: false, audio: true)
        }
        if animated && !UIAccessibility.isReduceMotionEnabled {
            UIView.transition(
                with: canvas, duration: 0.24, options: [.transitionCrossDissolve, .beginFromCurrentState],
                animations: change)
        } else {
            change()
        }
    }
    private func back() {
        guard acceptsInput else { return }
        if history.popLast() != nil { render(animated: true) } else { showNative() }
    }
    private func showNative() {
        bypass = current & 3
        // Wait for the renderer to produce an uncovered frame before hiding.
        freeze()
    }
    private func dismissAlert() {
        guard let alert else { return }
        self.alert = nil
        alert.dismiss(animated: false)
    }
    private func perform(_ node: MenuNode) {
        guard acceptsInput, profile.supports(node["action"]), MenuDocument.allowed(node["action"], surface: current)
        else { return }
        let op = node["action"]
        let target = node["target"]
        switch op {
        case "native": showNative()
        case "back": back()
        case "page":
            let destination = ["title_screen": "title", "pause_screen": "pause"][target] ?? target
            guard history.count < 16, document.page(destination) != nil, destination != pageID else { return }
            history.append(destination)
            render(animated: true)
        case "toggle", "set":
            env.assign(op, target)
            render(animated: true)
        case "link", "server":
            guard let destination = MenuDocument.destination(op, target),
                let host = window?.rootViewController
            else { return }
            let confirm = UIAlertController(
                title: op == "link" ? "打开网页？" : "加入服务器？",
                message: destination, preferredStyle: .alert)
            alert = confirm
            let saved = current
            confirm.addAction(UIAlertAction(title: "取消", style: .cancel) { [weak self, weak confirm] _ in
                if self?.alert === confirm { self?.alert = nil }
            })
            confirm.addAction(
                UIAlertAction(title: op == "link" ? "打开" : "加入", style: .default) { [weak self, weak confirm] _ in
                    guard let self, let confirm, self.alert === confirm else { return }
                    self.alert = nil
                    guard self.current == saved, self.acceptsInput else { return }
                    if op == "link", let url = URL(string: destination) {
                        UIApplication.shared.open(url)
                    } else {
                        self.send("server", destination, node: node)
                    }
                })
            host.present(confirm, animated: true)
        default: send(op, "", node: node)
        }
    }
    private func cancelPress() {
        guard pendingPress != nil else { return }
        pendingPress = nil
        canvas?.layer.removeAnimation(forKey: "opacity")
        canvas?.alpha = 1
    }
    private func send(_ action: String, _ target: String, node: MenuNode) {
        let saved = current
        let id = UUID()
        pendingPress = id
        let submit = { [weak self] in
            guard let self, self.pendingPress == id else { return }
            self.pendingPress = nil
            self.canvas?.alpha = 1
            guard self.current == saved, self.acceptsInput else { return }
            if let p = horizon_ios_game_menu("press", action, target) { horizon_ios_free_string(p) }
        }
        let delay = node.number("fadeOut", 0, 0...1.5)
        if delay > 0 && !UIAccessibility.isReduceMotionEnabled {
            UIView.animate(withDuration: Double(delay), animations: { self.canvas?.alpha = 0.05 }) { _ in submit() }
        } else {
            submit()
        }
    }
}
private final class MenuHost: UIViewController {
    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }
}
