import AVFoundation
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

private struct StudioPhotoPicker: UIViewControllerRepresentable {
    let movie: Bool
    let picked: (NSItemProvider?) -> Void
    final class Coordinator: NSObject, PHPickerViewControllerDelegate {
        let picked: (NSItemProvider?) -> Void
        init(_ picked: @escaping (NSItemProvider?) -> Void) { self.picked = picked }
        func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
            picked(results.first?.itemProvider)
        }
    }
    func makeCoordinator() -> Coordinator { Coordinator(picked) }
    func makeUIViewController(context: Context) -> PHPickerViewController {
        var config = PHPickerConfiguration()
        config.filter = movie ? .videos : .images
        config.selectionLimit = 1
        config.preferredAssetRepresentationMode = .current
        let view = PHPickerViewController(configuration: config)
        view.delegate = context.coordinator
        return view
    }
    func updateUIViewController(_ uiViewController: PHPickerViewController, context: Context) {}
}

struct MenuStudio: View {
    @ObservedObject var work: MenuWorkspace
    @ObservedObject var draft: GameMenuDraft
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var ratio: MenuRatio = UIDevice.current.userInterfaceIdiom == .pad ? .tablet : .phone
    @State private var viewport = MenuViewport()
    @State private var preview = false
    @State private var hand = false
    @State private var snapping = true
    @State private var dock = true
    @State private var tab = StudioTab.properties
    @State private var showPhoto = false
    @State private var showFile = false
    @State private var slot = "image"
    @State private var importTarget: MenuWorkspace.Target?
    @State private var confirmRemove = false
    @State private var confirmCancel = false
    private var busy: Bool { work.saving || work.importing }

    var body: some View {
        ZStack {
            StudioTheme.background.ignoresSafeArea()
            GeometryReader { geo in
                let layout = StudioLayout(size: geo.size, dock: dock)
                let fit = ratio.fit(layout.area)
                ZStack(alignment: .topLeading) {
                    StudioBoard(work: work, fit: fit, viewport: $viewport, hand: hand, snapping: snapping)
                        .frame(width: geo.size.width, height: geo.size.height)
                    rail(layout).frame(width: 52, height: layout.railHeight)
                        .position(x: layout.gap + 26, y: layout.top + layout.railHeight / 2)
                    footer(layout, fit: fit)
                        .position(x: layout.area.midX, y: layout.footerY)
                    if dock {
                        StudioInspector(work: work, tab: $tab, stacked: layout.large, add: add, pick: pick)
                            .frame(width: layout.panelWidth, height: layout.panelHeight)
                            .position(x: layout.panelRect.midX, y: layout.panelRect.midY)
                            .transition(.opacity.combined(with: .move(edge: layout.portrait ? .bottom : .trailing)))
                    }
                    header(layout).padding(.horizontal, layout.gap).padding(.top, layout.gap)
                }
                .onChange(of: geo.size.width) { _ in fitCanvas() }
            }
            .disabled(busy)
            if busy {
                Color.black.opacity(0.24).ignoresSafeArea()
                ProgressView(work.saving ? "正在保存…" : "正在导入…").padding(24).studioGlass(interactive: false)
            }
        }
        .foregroundColor(.white).tint(StudioTheme.accent).environment(\.colorScheme, .dark).preferredColorScheme(.dark)
        .statusBar(hidden: true).interactiveDismissDisabled()
        .onChange(of: ratio) { _ in fitCanvas() }
        .onChange(of: work.pageID) { _ in fitCanvas() }
        .onChange(of: work.selection) { selected in
            if selected != nil && (tab == .layers || tab == .page) { tab = .properties }
        }
        .fullScreenCover(isPresented: $preview) { StudioPreview(work: work, ratio: $ratio) }
        .sheet(isPresented: $showPhoto) {
            StudioPhotoPicker(movie: work.node?.kind == "video", picked: loadPhoto).preferredColorScheme(.dark)
        }
        .fileImporter(isPresented: $showFile, allowedContentTypes: [.item], allowsMultipleSelection: slot == "frames") {
            guard importTarget == work.target else { return }
            switch $0 {
            case .success(let urls): work.importFiles(urls, slot: slot)
            case .failure(let error):
                if (error as NSError).code != NSUserCancelledError { work.problem = error.localizedDescription }
            }
        }
        .alert("无法完成操作", isPresented: Binding(get: { work.problem != nil }, set: { if !$0 { work.problem = nil } })) {
            Button("好", role: .cancel) {}
        } message: { Text(work.problem ?? "") }
        .confirmationDialog("放弃这次设计？", isPresented: $confirmCancel, titleVisibility: .visible) {
            Button("放弃修改", role: .destructive) { draft.editor = nil }
            Button("继续编辑", role: .cancel) {}
        }
        .confirmationDialog("删除页面后，指向此页的按钮将改为返回。", isPresented: $confirmRemove, titleVisibility: .visible) {
            Button("删除页面", role: .destructive) { work.removePage() }
        }
        .toolbar {
            ToolbarItemGroup(placement: .keyboard) {
                Spacer()
                Button("收起键盘") { endTyping() }
            }
        }
    }

    private func endTyping() {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        work.endGroup()
    }
    private func fitCanvas() { viewport = MenuViewport() }
    private func switchProfile(_ profile: MenuProfile) {
        endTyping()
        work.switchProfile(profile)
        fitCanvas()
    }
    private func toggleDock() {
        endTyping()
        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) {
            dock.toggle()
            fitCanvas()
        }
    }
    private func add(_ kind: String) {
        work.add(kind)
        hand = false
        dock = true
        tab = ["text", "button", "server"].contains(kind) ? .properties : .media
    }
    private func pick(_ key: String, photo: Bool) {
        slot = key
        importTarget = work.target
        if photo { showPhoto = true } else { showFile = true }
    }
    private func header(_ layout: StudioLayout) -> some View {
        let narrow = layout.size.width < 570 && !layout.portrait
        return VStack(spacing: 8) {
            HStack(spacing: 6) {
                HStack(spacing: 0) {
                    StudioIcon("chevron.left", "退出编辑器") {
                        endTyping()
                        if work.changed { confirmCancel = true } else { draft.editor = nil }
                    }.keyboardShortcut(.cancelAction)
                    pages(compact: layout.size.width < 635)
                }.padding(.horizontal, 3).padding(.vertical, layout.large ? 5 : 2).studioGlass(28)
                Spacer(minLength: 0)
                if !layout.portrait {
                    StudioProfiles(profile: work.profile, detailed: layout.large, action: switchProfile)
                    Spacer(minLength: 0)
                }
                HStack(spacing: 0) {
                    if !narrow && layout.size.width >= 345 {
                        StudioIcon("arrow.uturn.backward", "撤销", action: work.undo)
                            .disabled(!work.canUndo).keyboardShortcut("z", modifiers: .command)
                        StudioIcon("arrow.uturn.forward", "重做", action: work.redo)
                            .disabled(!work.canRedo).keyboardShortcut("z", modifiers: [.command, .shift])
                    }
                    StudioIcon("play", "交互预览") { endTyping(); preview = true }
                        .accessibilityIdentifier("nclr.menu.studio.preview")
                    StudioIcon("sidebar.right", dock ? "收起面板" : "展开面板", active: dock, action: toggleDock)
                        .accessibilityIdentifier("nclr.menu.studio.inspector")
                    Button { endTyping(); draft.finishEditor(work) } label: {
                        Text("完成").font(.system(size: 15, weight: .semibold))
                            .foregroundColor(StudioTheme.accent).frame(width: 52, height: 44).contentShape(Rectangle())
                    }.buttonStyle(.plain).keyboardShortcut("s", modifiers: .command)
                        .accessibilityIdentifier("nclr.menu.studio.save")
                }.padding(.horizontal, 4).padding(.vertical, layout.large ? 5 : 2).studioGlass(28)
            }
            if layout.portrait { StudioProfiles(profile: work.profile, detailed: true, action: switchProfile) }
        }
    }
    private func pages(compact: Bool) -> some View {
        Menu {
            ForEach(work.document.pages) { page in
                Button { work.choose(page.id) } label: {
                    Label(page.title, systemImage: page.id == work.pageID ? "checkmark" : "doc")
                }
            }
            Divider()
            Menu {
                ForEach(MenuBackdrop.available(work.profile)) { scene in
                    Button {
                        work.addPage(scene.id)
                        work.selection = work.page.items.last?.id
                        tab = work.selection == nil ? .layers : .media
                        dock = true
                    } label: {
                        Label(scene.title, systemImage: work.document.page(scene.id) == nil ? "plus" : "photo")
                    }
                }
            } label: {
                Label("原生页面背景", systemImage: "photo.on.rectangle")
            }.accessibilityIdentifier("nclr.menu.studio.backgrounds")
            Button { tab = .page; dock = true } label: { Label("菜单和页面设置", systemImage: "gearshape") }
            if work.document.page("title") == nil { Button("添加主界面") { work.addPage("title") } }
            if work.document.page("pause") == nil { Button("添加暂停界面") { work.addPage("pause") } }
            Button("添加自定义页") { work.addPage(UUID().uuidString); tab = .page; dock = true }
            if work.canDeletePage { Button("删除当前页", role: .destructive) { confirmRemove = true } }
        } label: {
            HStack(spacing: 7) {
                if compact {
                    Image(systemName: "doc.on.doc").font(.system(size: 17)).frame(width: 44)
                } else {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(work.name.isEmpty ? "未命名菜单" : work.name).font(.system(size: 15, weight: .semibold))
                        Text(work.page.title).font(.system(size: 12)).foregroundColor(StudioTheme.secondary)
                    }.lineLimit(1).frame(maxWidth: 138, alignment: .leading)
                    Image(systemName: "chevron.down").font(.caption.bold()).padding(.trailing, 12)
                }
            }.foregroundColor(.white).frame(height: 44).contentShape(Rectangle())
        }.accessibilityLabel("页面，" + work.page.title).accessibilityIdentifier("nclr.menu.studio.pages")
    }
    private func rail(_ layout: StudioLayout) -> some View {
        let count = layout.railCount
        return VStack(spacing: 0) {
            StudioIcon("arrow.up.and.down.and.arrow.left.and.right", "选择和移动", active: !hand) { hand = false }
            if count >= 5 {
                StudioIcon("hand.raised", "平移画布", active: hand) { hand = true }
            }
            StudioAdd(backgroundOnly: work.page.backdrop != nil, add: add)
            if count >= 4 {
                StudioIcon("square.3.layers.3d", "图层", active: tab == .layers && dock) {
                    tab = .layers
                    dock = true
                }
            }
            if work.page.backdrop == nil && count >= 6 { StudioIcon("rectangle.and.hand.point.up.left", "添加按钮") { add("button") } }
            if work.page.backdrop == nil && count >= 7 { StudioIcon("textformat", "添加文字") { add("text") } }
            if work.page.backdrop == nil && count >= 8 { StudioIcon("photo", "添加图片") { add("image") } }
            if count >= 9 { StudioIcon("scope", "居中吸附", active: snapping) { snapping.toggle() } }
            Menu {
                Button { hand.toggle() } label: { Label(hand ? "选择和移动" : "平移画布", systemImage: "hand.raised") }
                Button { tab = .layers; dock = true } label: { Label("图层", systemImage: "square.3.layers.3d") }
                Toggle("居中吸附", isOn: $snapping)
                Divider()
                Button("撤销", action: work.undo).disabled(!work.canUndo)
                Button("重做", action: work.redo).disabled(!work.canRedo)
                Button("复制图层", action: work.clone).disabled(work.node == nil)
                Button("删除图层", role: .destructive, action: work.delete).disabled(work.node?.locked != false)
            } label: {
                Image(systemName: "ellipsis").font(.system(size: 18, weight: .medium))
                    .foregroundColor(.white).frame(width: 44, height: 44).contentShape(Rectangle())
            }.accessibilityLabel("更多工具")
        }.frame(width: 52, height: layout.railHeight).studioGlass()
    }
    private func footer(_ layout: StudioLayout, fit: CGRect) -> some View {
        let small = layout.area.width < 263
        return HStack(spacing: 0) {
            Menu {
                Picker("设备比例", selection: $ratio) {
                    ForEach(MenuRatio.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }
            } label: {
                HStack(spacing: 5) {
                    Text(ratio.rawValue).font(.system(size: 14, weight: .medium))
                    Image(systemName: "chevron.down").font(.system(size: 10, weight: .bold))
                }.frame(width: 74, height: 44).foregroundColor(.white)
            }.accessibilityLabel("画布比例，" + ratio.rawValue)
            Divider().frame(height: 19)
            if !small {
                StudioIcon("minus", "缩小") { zoom(0.8, in: fit) }.disabled(viewport.zoom <= 0.5)
            }
            Menu {
                ForEach([50, 100, 150, 200, 300, 400, 600], id: \.self) { percent in
                    Button("\(percent)%") { viewport = MenuViewport(zoom: CGFloat(percent) / 100) }
                }
            } label: {
                Text("\(Int((viewport.zoom * 100).rounded()))%").font(.system(size: 14).monospacedDigit())
                    .frame(width: 57, height: 44).foregroundColor(.white)
            }.accessibilityLabel("缩放")
            if !small {
                StudioIcon("plus", "放大") { zoom(1.25, in: fit) }.disabled(viewport.zoom >= 6)
            }
            StudioIcon("viewfinder", "适合画布", action: fitCanvas)
        }.padding(.horizontal, 5).padding(.vertical, 2).studioGlass()
    }
    private func zoom(_ factor: CGFloat, in fit: CGRect) {
        viewport = viewport.adjusted(in: fit, zoom: viewport.zoom * factor, anchor: CGPoint(x: fit.midX, y: fit.midY))
    }
    private func loadPhoto(_ provider: NSItemProvider?) {
        showPhoto = false
        guard let provider, let node = work.node, let expected = importTarget, work.target == expected else { return }
        let key = slot
        let movie = node.kind == "video"
        let stillOnly = work.page.backdrop != nil
        let type =
            movie
            ? UTType.movie
            : (provider.hasItemConformingToTypeIdentifier(UTType.gif.identifier) ? UTType.gif : UTType.image)
        let folder = work.root
        work.importing = true
        provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, _ in
            do {
                guard let url else { throw MenuFailure("无法读取相册素材。") }
                let ext = url.pathExtension.lowercased()
                let convert = !movie && !(stillOnly ? ["png", "jpg", "jpeg"] : ["png", "apng", "jpg", "jpeg", "gif"]).contains(ext)
                let dest = "assets/" + UUID().uuidString + "." + (convert ? "png" : ext)
                let target = folder.appendingPathComponent(dest)
                guard
                    (try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? Int.max) <= (movie ? 96 : 32) * 1024
                        * 1024
                else { throw MenuFailure("素材过大，请选择更小的文件。") }
                if movie {
                    guard menuMovie(url) != nil else { throw MenuFailure("请选择 MP4、M4V 或 MOV 视频。") }
                    try FileManager.default.copyItem(at: url, to: target)
                } else {
                    guard let image = menuStill(url, limit: convert ? 2048 : 128) else {
                        throw MenuFailure("无法读取图片。")
                    }
                    if convert {
                        guard let data = image.pngData() else { throw MenuFailure("无法转换图片。") }
                        try data.write(to: target)
                    } else {
                        try FileManager.default.copyItem(at: url, to: target)
                    }
                    if (try target.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? Int.max) > 16 * 1024 * 1024 {
                        try? FileManager.default.removeItem(at: target)
                        throw MenuFailure("图片不能超过 16 MB。")
                    }
                }
                DispatchQueue.main.async {
                    work.importing = false
                    if work.target == expected { work.setAsset(key, paths: [dest]) }
                }
            } catch {
                DispatchQueue.main.async {
                    work.importing = false
                    work.problem = error.localizedDescription
                }
            }
        }
    }
}
