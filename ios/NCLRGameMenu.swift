import SwiftUI
import UIKit
import UniformTypeIdentifiers

struct MenuSummary: Decodable {
    struct State: Codable {
        struct Screens: Codable {
            let title: Bool
            let pause: Bool
        }
        let format: Int
        let name: String
        var enabled: Bool
        let source: String
        let sourceVersion: String
        let screens: Screens
    }
    let state: State
    let live: Bool
    let files: [String]
    let document: MenuDocument
    let fabricDocument: MenuDocument
    var layouts: MenuLayouts { MenuLayouts(native: document, fabric: fabricDocument) }
    let bytes: Int64
    let author: String
    let partial: Bool
}

struct MenuFailure: LocalizedError {
    let errorDescription: String?
    init(_ description: String) { errorDescription = description }
}

func menuRequest(_ command: String, _ source: URL, _ destination: URL? = nil) throws -> MenuSummary {
    guard let pointer = horizon_ios_game_menu(command, source.path, destination?.path ?? "") else {
        throw MenuFailure("无法读取菜单。")
    }
    defer { horizon_ios_free_string(pointer) }
    let data = Data(bytes: pointer, count: strlen(pointer))
    if let failure = try? JSONDecoder().decode([String: String].self, from: data),
        let message = failure["error"]
    {
        throw MenuFailure(message)
    }
    let info = try JSONDecoder().decode(MenuSummary.self, from: data)
    guard info.document.validIDs, info.fabricDocument.validIDs else { throw MenuFailure("菜单里有重复的页面或图层标识。") }
    return info
}

struct GameMenuExport: Identifiable {
    let url: URL
    var id: URL { url }
}

private enum MenuImport {
    case file, folder

    @MainActor func makePicker() -> UIDocumentPickerViewController {
        switch self {
        case .file:
            // Providers can report .fmp as an unknown type. Validate the local copy by content.
            return UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        case .folder:
            return UIDocumentPickerViewController(forOpeningContentTypes: [.folder], asCopy: false)
        }
    }
}

private func importMenu(_ url: URL, to draft: URL) throws -> MenuSummary {
    let scoped = url.startAccessingSecurityScopedResource()
    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
    // Keep the provider's read grant until the entire menu has been staged locally.
    var error: NSError?
    var result: Result<MenuSummary, Error>?
    NSFileCoordinator().coordinate(readingItemAt: url, error: &error) { source in
        result = Result { try menuRequest("import", source, draft) }
    }
    if let error { throw error }
    guard let result else { throw MenuFailure("无法读取所选内容，请检查文件权限。") }
    return try result.get()
}

@MainActor
final class GameMenuDraft: NSObject, ObservableObject {
    private let original: URL?
    private let skin: URL?
    private let slim: Bool
    private var staged: URL?
    private weak var importPicker: UIDocumentPickerViewController?
    @Published var info: MenuSummary?
    @Published private(set) var busy = false
    @Published private(set) var invalid = false
    @Published var enabled = true
    @Published var problem: String?
    @Published var export: GameMenuExport?
    @Published var editor: MenuWorkspace?
    var artwork: MenuFiles? {
        guard let root = staged ?? original, let info else { return nil }
        return MenuFiles(root: root, files: Set(info.files), skin: skin, slim: slim)
    }

    func startEditor(profile: MenuProfile, instance: String) {
        guard !busy else { return }
        let source = info == nil ? nil : staged ?? original
        let layouts = info?.layouts ?? MenuLayouts()
        let name = info?.state.name ?? "我的菜单"
        let path = FileManager.default.temporaryDirectory.appendingPathComponent("NCLRStudio-" + UUID().uuidString)
        busy = true
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                let summary = try source.map { try menuRequest("import", $0, path) }
                try FileManager.default.createDirectory(
                    at: path.appendingPathComponent("assets"), withIntermediateDirectories: true)
                let files = Set(summary?.files ?? [])
                DispatchQueue.main.async {
                    self.editor = MenuWorkspace(root: path, name: name, layouts: layouts, files: files,
                                                profile: profile, instance: instance, skin: self.skin, slim: self.slim)
                    self.busy = false
                }
            } catch {
                try? FileManager.default.removeItem(at: path)
                DispatchQueue.main.async {
                    self.problem = error.localizedDescription
                    self.busy = false
                }
            }
        }
    }

    func finishEditor(_ work: MenuWorkspace) {
        guard !busy, !work.saving, !work.importing else { return }
        let name = work.name.trimmingCharacters(in: .whitespacesAndNewlines)
        let layouts = work.layouts
        let source = work.root
        let draft = FileManager.default.temporaryDirectory.appendingPathComponent("NCLRMenu-" + UUID().uuidString)
        let enabled = info == nil || self.enabled
        guard !name.isEmpty else {
            work.problem = "请填写菜单名称。"
            return
        }
        for profile in MenuProfile.allCases {
            let doc = layouts[profile]
            guard doc.validIDs, doc.page("title") != nil || doc.page("pause") != nil else {
                work.problem = profile.name + " 需要至少一个主界面或暂停界面。"
                return
            }
            for page in doc.pages {
                for button in page.items where button.kind == "button" {
                    let op = button["action"]
                    let target = button["target"]
                    if (op == "page" && doc.page(target) == nil)
                        || (["server", "link"].contains(op) && MenuDocument.destination(op, target) == nil)
                        || (["set", "toggle"].contains(op) && target.isEmpty) || (op == "set" && !target.contains("="))
                    {
                        work.problem = "请检查 \(profile.name) 的「\(page.title)」中「\(button.layerName)」的目标。"
                        return
                    }
                }
            }
        }
        busy = true
        work.saving = true
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                try FileManager.default.createDirectory(
                    at: source.appendingPathComponent("customization"), withIntermediateDirectories: true)
                // Both documents are validated and staged together. Publish the draft
                // only after the importer has checked the full set of shared assets.
                for profile in MenuProfile.allCases {
                    try JSONEncoder().encode(layouts[profile]).write(
                        to: source.appendingPathComponent(profile.file), options: .atomic)
                }
                let state: [String: Any] = ["format": 1, "enabled": enabled, "name": String(name.prefix(96))]
                try JSONSerialization.data(withJSONObject: state).write(
                    to: source.appendingPathComponent("menu.json"), options: .atomic)
                let summary = try menuRequest("import", source, draft)
                // Floats may be rounded on the Codable → Rust → Codable trip.
                let required = layouts.media
                if summary.partial || !required.isSubset(of: Set(summary.files)) {
                    throw MenuFailure("部分素材无法读取，请检查素材或文件大小。")
                }
                DispatchQueue.main.async {
                    if let old = self.staged { try? FileManager.default.removeItem(at: old) }
                    self.staged = draft
                    self.info = summary
                    self.enabled = enabled
                    self.removed = false
                    self.invalid = false
                    self.busy = false
                    work.saving = false
                    self.editor = nil
                }
            } catch {
                try? FileManager.default.removeItem(at: draft)
                DispatchQueue.main.async {
                    work.saving = false
                    self.busy = false
                    work.problem = error.localizedDescription
                }
            }
        }
    }
    private var removed = false
    private var loaded = false
    private var exportDirectory: URL?

    init(path: String, skin: String = "", slim: Bool = false) {
        original = path.isEmpty ? nil : URL(fileURLWithPath: path)
        self.skin = skin.isEmpty ? nil : URL(fileURLWithPath: skin)
        self.slim = slim
    }

    deinit {
        if let staged { try? FileManager.default.removeItem(at: staged) }
        if let exportDirectory { try? FileManager.default.removeItem(at: exportDirectory) }
    }

    var name: String {
        if invalid { return "无法读取" }
        guard let info else { return busy ? "正在读取…" : "默认" }
        return enabled ? info.state.name : "已关闭"
    }

    var changed: Bool { staged != nil || removed || (info.map { $0.state.enabled != enabled } ?? false) }

    var change: [String: Any] {
        if removed { return ["remove": true] }
        guard changed, var state = info?.state else { return [:] }
        state.enabled = enabled
        guard let bytes = try? JSONEncoder().encode(state),
            let value = try? JSONSerialization.jsonObject(with: bytes)
        else { return [:] }
        var payload: [String: Any] = ["state": value]
        if let staged { payload["staged"] = staged.path }
        return payload
    }

    func load() {
        guard !loaded else { return }
        loaded = true
        if let original { read(original, importing: false) }
    }

    private func read(_ url: URL, importing: Bool) {
        guard !busy else { return }
        busy = true
        let draft = FileManager.default.temporaryDirectory.appendingPathComponent("NCLRMenu-" + UUID().uuidString)
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                let summary = try importing ? importMenu(url, to: draft) : menuRequest("inspect", url)
                DispatchQueue.main.async {
                    if importing {
                        if let old = self.staged { try? FileManager.default.removeItem(at: old) }
                        self.staged = draft
                    }
                    self.removed = false
                    self.invalid = false
                    self.info = summary
                    self.enabled = summary.state.enabled
                    self.busy = false
                }
            } catch {
                if importing { try? FileManager.default.removeItem(at: draft) }
                DispatchQueue.main.async {
                    self.busy = false
                    if importing { self.problem = error.localizedDescription } else { self.invalid = true }
                }
            }
        }
    }

    func remove() {
        if let staged { try? FileManager.default.removeItem(at: staged) }
        staged = nil
        removed = original != nil
        invalid = false
        info = nil
    }

    func exportMenu() {
        guard let root = staged ?? original, var state = info?.state, !busy else { return }
        state.enabled = enabled
        guard let bytes = try? JSONEncoder().encode(state) else { return }
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        if let exportDirectory { try? FileManager.default.removeItem(at: exportDirectory) }
        exportDirectory = temp
        busy = true
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: false)
                let draft = temp.appendingPathComponent("draft")
                let target = temp.appendingPathComponent("GameMenu.nclrmenu")
                _ = try menuRequest("import", root, draft)
                try bytes.write(to: draft.appendingPathComponent("menu.json"), options: .atomic)
                _ = try menuRequest("export", draft, target)
                DispatchQueue.main.async {
                    self.busy = false
                    self.export = GameMenuExport(url: target)
                }
            } catch {
                DispatchQueue.main.async {
                    self.busy = false
                    self.problem = error.localizedDescription
                }
            }
        }
    }
}

extension GameMenuDraft: UIDocumentPickerDelegate {
    fileprivate func pick(_ mode: MenuImport, from presenter: UIViewController?) {
        guard !busy else { return }
        guard let presenter, presenter.viewIfLoaded?.window != nil else {
            problem = "无法打开文件选择器，请返回实例后重试。"
            return
        }
        // A swipe dismissal need not send documentPickerWasCancelled.
        guard presenter.presentedViewController == nil else { return }
        let picker = mode.makePicker()
        picker.allowsMultipleSelection = false
        picker.delegate = self
        importPicker = picker
        presenter.present(picker, animated: true)
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        if controller === importPicker { importPicker = nil }
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard controller === importPicker else { return }
        importPicker = nil
        guard let url = urls.first else { return }
        // Some providers call back before dismissal. Let the editor present any import error.
        let begin: () -> Void = { [weak self] in self?.read(url, importing: true) }
        if controller.isBeingDismissed, let transition = controller.transitionCoordinator,
            transition.animate(alongsideTransition: nil, completion: { _ in begin() })
        {
            return
        }
        if controller.presentingViewController != nil && !controller.isBeingDismissed {
            controller.dismiss(animated: true, completion: begin)
        } else {
            begin()
        }
    }
}

private struct GameMenuPicker: UIViewControllerRepresentable {
    let file: URL
    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        UIDocumentPickerViewController(forExporting: [file], asCopy: true)
    }
    func updateUIViewController(_ controller: UIDocumentPickerViewController, context: Context) {}
}

struct GameMenuSettings: View {
    @ObservedObject var draft: GameMenuDraft
    weak var presenter: UIViewController?
    let instance: String
    @State private var previewProfile: MenuProfile?
    private var profile: MenuProfile { previewProfile ?? (instance.hasPrefix("fabric") ? .fabric : .native) }
    @State private var confirm = false
    @State private var pause = false

    var body: some View {
        Form {
            if draft.busy { Section { ProgressView("正在处理菜单…") } }
            if let info = draft.info {
                let doc = info.layouts[profile]
                if let files = draft.artwork {
                    Section("菜单预览") {
                        Picker("布局", selection: Binding(get: { profile }, set: { previewProfile = $0 })) {
                            ForEach(MenuProfile.allCases) { Text($0.title).tag($0) }
                        }.pickerStyle(.segmented).accessibilityIdentifier("nclr.menu.preview.profile")
                        if doc.page("title") != nil && doc.page("pause") != nil {
                            Picker("界面", selection: $pause) {
                                Text("主界面").tag(false)
                                Text("暂停界面").tag(true)
                            }.pickerStyle(.segmented)
                        }
                        if let page = doc.page(pause ? "pause" : "title") ?? doc.page("title") ?? doc.page("pause") {
                            MenuCanvasPreview(page: page, files: files, profile: profile,
                                              version: profile.version(for: instance), screen: page.id,
                                              preview: true, vars: doc.variables)
                                .aspectRatio(16 / 9, contentMode: .fit).allowsHitTesting(false)
                                .clipShape(RoundedRectangle(cornerRadius: 10))
                        }
                    }
                }
                Section {
                    Toggle("使用自定义菜单", isOn: $draft.enabled)
                        .accessibilityIdentifier("nclr.menu.enabled")
                    row("名称", info.state.name)
                    if !info.author.isEmpty { row("作者", info.author) }
                    row("大小", ByteCountFormatter.string(fromByteCount: info.bytes, countStyle: .file))
                    row("主界面", doc.page("title") != nil ? "自定义" : "默认")
                    row("暂停界面", doc.page("pause") != nil ? "自定义" : "默认")
                } footer: {
                    if info.partial { Text("有些效果暂不支持，游戏中会使用兼容显示。") }
                }
            } else if draft.invalid {
                Section { Label("菜单无法读取，游戏将使用默认菜单。", systemImage: "exclamationmark.triangle") }
            } else if !draft.busy {
                Section { row("当前菜单", "默认") }
            }
            Section {
                Button {
                    draft.startEditor(profile: profile, instance: instance)
                } label: {
                    Label(draft.info == nil ? "设计新菜单" : "编辑菜单", systemImage: "square.and.pencil")
                }.accessibilityIdentifier("nclr.menu.studio.open")
                Button {
                    draft.pick(.file, from: presenter)
                } label: {
                    Label("从文件导入", systemImage: "doc")
                }.accessibilityIdentifier("nclr.menu.import")
                Button {
                    draft.pick(.folder, from: presenter)
                } label: {
                    Label("从文件夹导入", systemImage: "folder")
                }.accessibilityIdentifier("nclr.menu.importFolder")
                if draft.info != nil {
                    Button {
                        draft.exportMenu()
                    } label: {
                        Label("导出菜单", systemImage: "square.and.arrow.up")
                    }.accessibilityIdentifier("nclr.menu.export")
                }
            } footer: {
                Text("支持 .fmp、.zip 和 .nclrmenu 文件。导入文件夹时，进入 fancymenu 或 config 文件夹，再点「打开」。保存实例后生效，并随整合包一起导出。")
            }
            if draft.info != nil || draft.invalid {
                Section {
                    Button("移除菜单", role: .destructive) { confirm = true }
                        .accessibilityIdentifier("nclr.menu.remove")
                }
            }
        }
        .disabled(draft.busy)
        .navigationTitle("游戏菜单")
        .navigationBarTitleDisplayMode(.inline)
        .fullScreenCover(item: $draft.editor) { work in
            MenuStudio(work: work, draft: draft)
        }
        .sheet(item: $draft.export) { GameMenuPicker(file: $0.url) }
        .alert("移除菜单？", isPresented: $confirm) {
            Button("取消", role: .cancel) {}
            Button("移除", role: .destructive) { draft.remove() }
        } message: {
            Text("保存实例后将恢复默认菜单。")
        }
        .alert(
            "无法处理菜单",
            isPresented: Binding(
                get: { draft.problem != nil },
                set: { if !$0 { draft.problem = nil } })
        ) {
            Button("好", role: .cancel) {}
        } message: {
            Text(draft.problem ?? "")
        }
    }

    private func row(_ key: String, _ value: String) -> some View {
        HStack {
            Text(key)
            Spacer()
            Text(value).foregroundStyle(.secondary).multilineTextAlignment(.trailing)
        }
    }
}
