import SwiftUI

@MainActor
final class MenuWorkspace: ObservableObject, Identifiable {
    struct Target: Equatable {
        let profile: MenuProfile
        let page: String
        let node: String?
    }
    let root: URL
    let instance: String
    private let skin: URL?
    private let slim: Bool
    private let original: MenuLayouts
    private let originalName: String
    @Published var name: String
    @Published private var native: MenuEditing
    @Published private var fabric: MenuEditing
    @Published private(set) var profile: MenuProfile
    @Published var files: Set<String>
    @Published var saving = false
    @Published var problem: String?
    @Published var importing = false
    @Published var artwork = "image"

    init(root: URL, name: String, layouts: MenuLayouts, files: Set<String>, profile: MenuProfile, instance: String,
         skin: URL? = nil, slim: Bool = false) {
        self.root = root
        self.skin = skin
        self.slim = slim
        originalName = name
        self.name = name
        self.original = layouts
        self.native = MenuEditing(layouts.native)
        self.fabric = MenuEditing(layouts.fabric)
        self.files = files
        self.profile = profile
        self.instance = instance
    }
    deinit { try? FileManager.default.removeItem(at: root) }
    var layouts: MenuLayouts { MenuLayouts(native: native.value.document, fabric: fabric.value.document) }
    var changed: Bool { name != originalName || layouts != original }
    var version: String { profile.version(for: instance) }
    private var edit: MenuEditing {
        get { profile == .native ? native : fabric }
        set { if profile == .native { native = newValue } else { fabric = newValue } }
    }
    var document: MenuDocument {
        get { edit.value.document }
        set { edit.value.document = newValue }
    }
    var screen: String { edit.value.screen }
    var pageID: String { edit.value.pageID }
    var selection: String? {
        get { edit.value.selection }
        set {
            guard newValue != selection else { return }
            edit.endGroup()
            edit.value.selection = newValue
            artwork = "image"
        }
    }
    var target: Target { Target(profile: profile, page: pageID, node: selection) }
    var canUndo: Bool { edit.canUndo }
    var canRedo: Bool { edit.canRedo }
    var canDeletePage: Bool {
        document.pages.contains { $0.id != pageID && ["title", "pause"].contains($0.id) }
    }
    func checkpoint(_ key: String? = nil) { edit.checkpoint(key) }
    func endGroup() { edit.endGroup() }
    func undo() { edit.undo(); artwork = "image" }
    func redo() { edit.redo(); artwork = "image" }
    func choose(_ key: String) { edit.choose(key); artwork = "image" }
    func switchProfile(_ next: MenuProfile) {
        guard profile != next, !importing, !saving else { return }
        edit.endGroup()
        profile = next
        artwork = "image"
    }
    func setFlag(_ key: String, id: String) {
        guard let i = page.items.firstIndex(where: { $0.id == id }) else { return }
        checkpoint()
        page.items[i][key] = page.items[i][key] == "1" ? "" : "1"
    }
    func modify(_ group: String? = nil, _ change: (inout MenuNode) -> Void) {
        guard var item = node, !item.locked else { return }
        change(&item)
        guard node != item else { return }
        checkpoint(group)
        node = item
    }
    var media: MenuFiles { MenuFiles(root: root, files: files, skin: skin, slim: slim) }
    var index: Int { document.pages.firstIndex { $0.id == pageID } ?? 0 }
    var page: MenuPage {
        get { document.pages[index] }
        set {
            let i = index
            document.pages[i] = newValue
        }
    }
    var node: MenuNode? {
        get { page.items.first { $0.id == selection } }
        set {
            guard let value = newValue, let i = page.items.firstIndex(where: { $0.id == value.id }) else { return }
            page.items[i] = value
        }
    }
    func addPage(_ key: String) {
        guard document.page(key) == nil else { choose(key); return }
        guard document.pages.count < 24 else {
            problem = "最多可以添加 24 个页面。"
            return
        }
        checkpoint()
        var next = MenuPage.standard(key, profile: profile)
        if next.backdrop == nil && !["title", "pause"].contains(key) { next.name = "页面 \(document.pages.count+1)" }
        document.pages.append(next)
        choose(key)
    }
    func removePage() {
        guard let fallback = document.pages.first(where: { $0.id != pageID && ["title", "pause"].contains($0.id) })
        else { return }
        checkpoint()
        let old = pageID
        choose(fallback.id)
        document.pages.removeAll { $0.id == old }
        for i in document.pages.indices {
            for j in document.pages[i].items.indices {
                let item = document.pages[i].items[j]
                if item["action"] == "page" && item["target"] == old {
                    document.pages[i].items[j]["action"] = "back"
                    document.pages[i].items[j]["target"] = ""
                }
            }
        }
    }
    func add(_ kind: String) {
        if page.backdrop != nil && !["background", "panorama"].contains(kind) { return }
        guard page.items.count < 224, document.pages.reduce(0, { $0 + $1.items.count }) < 512 else {
            problem = "这个页面的图层已满。"
            return
        }
        checkpoint()
        var n = MenuNode(kind: kind)
        switch kind {
        case "text": n["text"] = "菜单文字"
        case "button":
            n["action"] = "options"
            n["motion"] = "scale"
        case "server":
            n.kind = "button"
            n["action"] = "server"
            n["text"] = "加入服务器"
        case "image": n.rect = [240, 24, 160, 72]
        case "player", "entity":
            n.rect = [44, 66, 132, 230]
            n["entity"] = kind == "player" ? "player" : "pig"
        case "particles": n["effect"] = "fireflies"
        default: break
        }
        if page.backdrop == nil && n.full && kind != "particles" { page.items.insert(n, at: 0) } else { page.items.append(n) }
        selection = n.id
    }
    func clone() {
        guard var copy = node, page.items.count < 224,
              document.pages.reduce(0, { $0 + $1.items.count }) < 512 else { return }
        copy["locked"] = ""
        checkpoint()
        copy.id = UUID().uuidString
        copy.box = copy.box.offsetBy(dx: 10, dy: 10)
        page.items.append(copy)
        selection = copy.id
    }
    func reorder(_ delta: Int) {
        guard node?.locked == false, let index = page.items.firstIndex(where: { $0.id == selection }),
            page.items.indices.contains(index + delta)
        else { return }
        checkpoint()
        page.items.swapAt(index, index + delta)
    }
    func delete() {
        guard node?.locked == false else { return }
        checkpoint()
        let id = selection
        selection = nil
        page.items.removeAll { $0.id == id }
    }
    // Both documents use the same local asset pool. Reusing an existing
    // path avoids duplicating a large video or importing a second copy.
    func reusableAssets(for key: String, node: MenuNode) -> [String] {
        guard key != "frames" else { return [] }
        let extensions: Set<String>
        if key == "sound" || node.kind == "music" {
            extensions = ["ogg", "wav", "m4a", "mp3", "aac"]
        } else if node.kind == "video" {
            extensions = ["mp4", "mov", "m4v"]
        } else if page.backdrop != nil {
            extensions = ["png", "jpg", "jpeg"]
        } else {
            extensions = ["png", "apng", "jpg", "jpeg", "gif"]
        }
        return files.filter {
            $0.hasPrefix("assets/") && extensions.contains(($0 as NSString).pathExtension.lowercased())
        }.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }
    func setAsset(_ key: String, paths: [String]) {
        guard var n = node, !n.locked, !paths.isEmpty else { return }
        checkpoint()
        files.formUnion(paths)
        if key == "frames" {
            n.frames = paths
            if n.kind != "panorama" { n["image"] = "" }
        } else {
            n[key] = paths[0]
            if key == "image" && n.kind != "panorama" { n.frames = [] }
        }
        node = n
    }
    func importFiles(_ urls: [URL], slot: String) {
        guard !importing, let n = node, !urls.isEmpty else { return }
        importing = true
        let root = root
        let target = target
        let sorted = urls.sorted {
            $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending
        }
        let staticBackdrop = page.backdrop != nil
        let sound = slot == "sound" || n.kind == "music"
        DispatchQueue.global(qos: .userInitiated).async {
            var output: [String] = []
            do {
                guard urls.count <= 180, n.kind != "panorama" || slot != "frames" || urls.count == 6 else {
                    throw MenuFailure("全景需要 6 张方形图片，普通序列帧最多 180 张。")
                }
                var size = 0
                var cubeSide: Int?
                for source in sorted {
                    let scoped = source.startAccessingSecurityScopedResource()
                    defer { if scoped { source.stopAccessingSecurityScopedResource() } }
                    let ext = source.pathExtension.lowercased()
                    if staticBackdrop && !["png", "jpg", "jpeg"].contains(ext) {
                        throw MenuFailure("原生页面背景支持 PNG 和 JPEG 静态贴图。")
                    }
                    let video = ["mov", "mp4", "m4v"].contains(ext)
                    let audio = ["mp3", "m4a", "wav", "aac", "ogg"].contains(ext)
                    let attrs = try source.resourceValues(forKeys: [
                        .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey,
                    ])
                    let bytes = attrs.fileSize ?? 0
                    size += bytes
                    guard attrs.isSymbolicLink == false, attrs.isRegularFile == true, bytes > 0,
                        bytes <= (video ? 96 : audio ? 32 : 16) * 1024 * 1024, size <= 186 * 1024 * 1024,
                        sound == audio, !video || (slot == "image" && ["video", "background"].contains(n.kind)),
                        n.kind != "video" || video
                    else { throw MenuFailure("请检查素材类型或文件大小。") }
                    if video {
                        guard menuMovie(source) != nil else { throw MenuFailure("请选择本地 MP4、M4V 或 MOV 视频。") }
                    } else if !audio {
                        guard ["png", "apng", "jpg", "jpeg", "gif"].contains(ext),
                            menuStill(source, limit: 64) != nil
                        else { throw MenuFailure("请选择有效的本地图片。") }
                        if slot == "frames", n.kind == "panorama" {
                            guard let side = menuCubeSide(source), cubeSide == nil || cubeSide == side else {
                                throw MenuFailure("六面全景需要 6 张尺寸相同的方图，每边最多 4096 像素。")
                            }
                            cubeSide = side
                        }
                    }
                    let relative = "assets/" + UUID().uuidString + "." + ext
                    try FileManager.default.copyItem(at: source, to: root.appendingPathComponent(relative))
                    output.append(relative)
                }
                let paths = output
                DispatchQueue.main.async {
                    self.importing = false
                    if self.target == target { self.setAsset(slot, paths: paths) }
                }
            } catch {
                for file in output { try? FileManager.default.removeItem(at: root.appendingPathComponent(file)) }
                DispatchQueue.main.async {
                    self.importing = false
                    self.problem = error.localizedDescription
                }
            }
        }
    }
}
