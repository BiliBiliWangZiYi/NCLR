import SwiftUI
import UIKit
import ImageIO
import PhotosUI
import UniformTypeIdentifiers

@MainActor
@objc(NCLRLauncherPageContent)
final class NCLRLauncherPageContent: NSObject {
    private let model: LauncherPageModel
    @objc let controller: UIViewController

    @objc(initWithPage:values:colors:action:)
    init(page: String, values: [String: Any], colors: [String: UIColor],
         action: @escaping (String, [String: Any]) -> Void) {
        let model = LauncherPageModel(values: values, colors: colors, action: action)
        self.model = model
        if page == "home" {
            model.placement = HomePlacement.load()
            model.background = HomeBackground.load()
        }
        let host = UIHostingController(rootView: LauncherPage(page: page, model: model))
        host.view.backgroundColor = page == "home" ? .clear : colors["canvas"]
        controller = host
        super.init()
    }

    @objc func makeHomeEditor() -> UIViewController {
        let host = UIHostingController(rootView: HomeEditor(model: model))
        host.view.backgroundColor = .clear
        return host
    }

    @objc static func virtualCursorURL() -> URL? { VirtualCursor.gameURL() }
    @objc static func virtualCursorPoints() -> Int { VirtualCursor.points }

    @objc static func resetHomeAppearance() {
        UserDefaults.standard.removeObject(forKey: HomePlacement.key)
        try? HomeBackground.write(nil)
    }

    @objc func updateValues(_ values: [String: Any]) {
        model.values.merge(values) { _, updated in updated }
    }
}

@MainActor
private final class LauncherPageModel: ObservableObject {
    @Published var previewSize: CGSize = .zero
    @Published var placement = HomePlacement() {
        didSet {
            if placement.yaw != oldValue.yaw { action("yaw", ["degrees": placement.yaw]) }
        }
    }
    @Published var background: CGImage? {
        didSet { action("background", background.map { ["image": UIImage(cgImage: $0)] } ?? [:]) }
    }
    @Published var values: [String: Any]
    let colors: [String: UIColor]
    let action: (String, [String: Any]) -> Void

    init(values: [String: Any], colors: [String: UIColor], action: @escaping (String, [String: Any]) -> Void) {
        self.values = values
        self.colors = colors
        self.action = action
    }

    func text(_ key: String) -> String { values[key] as? String ?? "" }
    func flag(_ key: String) -> Bool { values[key] as? Bool ?? false }
    func color(_ key: String) -> Color { Color(uiColor: colors[key] ?? .label) }

    var rows: [LauncherRow] {
        (values["rows"] as? [[String: Any]] ?? []).compactMap(LauncherRow.init)
    }
}

private struct HomePlayer: View {
    @ObservedObject var model: LauncherPageModel
    let player: UIView
    let size: CGSize
    @State private var dragStart: CGRect?

    var body: some View {
        let rect = model.placement.layout(in: size).frame
        let editing = model.flag("appearancePreview")
        ExistingPageView(view: player)
            .frame(width: rect.width, height: rect.height)
            .allowsHitTesting(!editing)
            .accessibilityHidden(editing)
            .overlay {
                if editing {
                    Color.clear.contentShape(Rectangle())
                        .onAppear { model.previewSize = size }
                        .onChange(of: size) { model.previewSize = $0 }
                        .gesture(DragGesture(coordinateSpace: .global)
                            .onChanged { gesture in
                                guard size.width > 0, size.height > 0 else { return }
                                let start = dragStart ?? rect
                                dragStart = start
                                var draft = model.placement
                                draft.x = min(1, max(0, (start.midX + gesture.translation.width) / size.width))
                                let feet = start.midY + start.height * HomePlacement.footOffset + gesture.translation.height
                                draft.feet = min(1, max(0, feet / size.height))
                                model.placement = draft
                            }
                            .onEnded { _ in dragStart = nil })
                }
            }
            .position(x: rect.midX, y: rect.midY)
    }
}

private struct HomePhotoPicker: UIViewControllerRepresentable {
    let selected: (NSItemProvider?) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(selected) }
    func makeUIViewController(context: Context) -> PHPickerViewController {
        var config = PHPickerConfiguration()
        config.filter = .images
        let picker = PHPickerViewController(configuration: config)
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ controller: PHPickerViewController, context: Context) {}

    final class Coordinator: NSObject, PHPickerViewControllerDelegate {
        let selected: (NSItemProvider?) -> Void
        init(_ selected: @escaping (NSItemProvider?) -> Void) { self.selected = selected }
        func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
            selected(results.first?.itemProvider)
        }
    }
}

private struct HomeEditor: View {
    @ObservedObject var model: LauncherPageModel
    @State private var photos = false
    @State private var files = false
    @State private var changedImage = false
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("取消") { model.action("closeEditor", [:]) }
                Spacer()
                if busy { ProgressView() }
                Spacer()
                Button("保存", action: save).font(.headline)
                    .accessibilityIdentifier("nclr.background.save")
            }
            .frame(minHeight: 44)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text("启动器背景").font(.headline)
                    Menu {
                        Button { photos = true } label: { Label("从相册选择", systemImage: "photo") }
                        Button { files = true } label: { Label("从文件导入", systemImage: "folder") }
                    } label: {
                        Label(model.background == nil ? "导入图片" : "更换图片", systemImage: "photo.badge.plus")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                    if model.background != nil {
                        Button("恢复空岛背景") {
                            model.background = nil
                            changedImage = true
                        }
                    }
                    Divider()
                    Text("3D 人物").font(.headline)
                    Text("拖动右侧人物调整位置").font(.caption).foregroundStyle(.secondary)
                    slider("大小", $model.placement.scale, 0.5...2, 100, "%")
                    slider("默认朝向", $model.placement.yaw, -180...180, 1, "°")
                    let layout = model.placement.layout(in: model.previewSize)
                    positionSlider("水平位置", $model.placement.x, layout.horizontal)
                    positionSlider("垂直位置", $model.placement.feet, layout.vertical)
                    Button("重置人物") { model.placement = HomePlacement() }
                        .frame(minHeight: 44)
                }
                .padding(.vertical, 14)
            }
        }
        .font(.subheadline)
        .padding(.horizontal, 14)
        .background(.regularMaterial, ignoresSafeAreaEdges: .all)
        .disabled(busy)
        .sheet(isPresented: $photos) {
            HomePhotoPicker { provider in
                photos = false
                guard let provider else { return }
                busy = true
                provider.loadFileRepresentation(forTypeIdentifier: UTType.image.identifier) { url, _ in
                    let image = url.flatMap(HomeBackground.read)
                    DispatchQueue.main.async { finishImport(image) }
                }
            }
        }
        .fileImporter(isPresented: $files, allowedContentTypes: [.image]) { result in
            guard case .success(let url) = result else { error = "无法打开图片文件"; return }
            busy = true
            Task {
                let image = await Task.detached(priority: .userInitiated) {
                    let access = url.startAccessingSecurityScopedResource()
                    defer { if access { url.stopAccessingSecurityScopedResource() } }
                    return HomeBackground.read(url)
                }.value
                finishImport(image)
            }
        }
        .alert("启动器背景", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("好") { error = nil }
        } message: { Text(error ?? "") }
    }

    private func positionSlider(_ title: String, _ value: Binding<CGFloat>, _ range: ClosedRange<CGFloat>) -> some View {
        // The full track spans only reachable positions, including at maximum zoom.
        let span = range.upperBound - range.lowerBound
        let fraction = Binding<CGFloat>(
            get: { min(1, max(0, (value.wrappedValue - range.lowerBound) / span)) },
            set: { value.wrappedValue = range.lowerBound + $0 * span }
        )
        return slider(title, fraction, 0...1, 100, "%")
    }

    private func slider(_ title: String, _ value: Binding<CGFloat>, _ range: ClosedRange<CGFloat>,
                        _ factor: CGFloat, _ suffix: String) -> some View {
        VStack(spacing: 0) {
            HStack {
                Text(title)
                Spacer()
                Text("\(Int((value.wrappedValue * factor).rounded()))\(suffix)").monospacedDigit()
            }.font(.caption)
            Slider(value: value, in: range, step: 1 / factor).accessibilityLabel(title)
        }
    }

    private func finishImport(_ image: CGImage?) {
        busy = false
        guard let image else { error = "无法读取图片，请选择其他图片。"; return }
        model.background = image
        changedImage = true
    }

    private func save() {
        busy = true
        Task {
            do {
                let data = try JSONEncoder().encode(model.placement)
                if changedImage {
                    let image = model.background
                    try await Task.detached(priority: .userInitiated) { try HomeBackground.write(image) }.value
                }
                UserDefaults.standard.set(data, forKey: HomePlacement.key)
                model.action("closeEditor", [:])
            } catch {
                busy = false
                self.error = "保存失败，请检查可用空间后重试。"
            }
        }
    }
}

private struct LauncherRow: Identifiable {
    let id: String
    let title: String
    let detail: String
    let badge: String
    let index: Int
    let current: Bool
    let enabled: Bool
    let warning: Bool

    init?(_ record: [String: Any]) {
        guard let id = record["id"] as? String, let title = record["title"] as? String,
              let detail = record["detail"] as? String else { return nil }
        self.id = id
        self.title = title
        self.detail = detail
        badge = record["badge"] as? String ?? ""
        index = record["index"] as? Int ?? 0
        current = record["current"] as? Bool ?? false
        enabled = record["enabled"] as? Bool ?? false
        warning = record["warning"] as? Bool ?? false
    }
}

/// Virtual cursor images keep their original pixels. UIKit and the HUD both fit
/// the long edge to the same number of points, independent of device scale.
private enum VirtualCursor {
    static let sizeKey = "NCLRVirtualCursorPoints"
    static let styleKey = "NCLRVirtualCursorStyle"
    static let sizes = 8...48
    static let directory = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("cursor-styles", isDirectory: true)

    static var points: Int {
        let value = UserDefaults.standard.integer(forKey: sizeKey)
        return sizes.contains(value) ? value : 22
    }

    static var styles: [String] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? []
        return ["dot", "arrow"] + names.filter { $0.hasSuffix(".png") || $0.hasSuffix(".ani") }.sorted()
    }

    static func title(_ style: String) -> String {
        switch style {
        case "dot": return "小圆点"
        case "arrow": return "箭头"
        default: return String(style.dropLast(4))
        }
    }

    static func url(_ style: String) -> URL? {
        switch style {
        case "dot": return Bundle.main.url(forResource: "NCLRMenuCursorDot", withExtension: "png")
        case "arrow": return Bundle.main.url(forResource: "NCLRMenuCursor", withExtension: "png")
        default: return directory.appendingPathComponent(style)
        }
    }

    struct Artwork {
        let data: Data
        let frames: [CGImage]
        let steps: [NCLRAniStep]
        let started = ProcessInfo.processInfo.systemUptime

        func currentFrame() -> CGImage {
            let total = steps.reduce(UInt64(0)) { $0 + UInt64($1.ticks) }
            guard total > 0 else { return frames[0] }
            var tick = UInt64(max(0, ProcessInfo.processInfo.systemUptime - started) * 60) % total
            for step in steps {
                if tick < UInt64(step.ticks) { return frames[Int(step.index)] }
                tick -= UInt64(step.ticks)
            }
            return frames[0]
        }
    }

    static func read(_ url: URL) -> Artwork? {
        let limit = 8 * 1024 * 1024
        guard let info = try? url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey, .isSymbolicLinkKey]),
              info.isRegularFile == true, info.isSymbolicLink != true,
              let count = info.fileSize, (1...limit).contains(count),
              let data = try? Data(contentsOf: url), data.count <= limit else { return nil }
        if url.pathExtension.lowercased() == "ani" {
            var ani = NCLRAni()
            let valid = data.withUnsafeBytes { (bytes: UnsafeRawBufferPointer) in
                NCLRAniParse(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, &ani)
            }
            guard valid else { return nil }
            var frames: [CGImage] = []
            for index in 0..<ani.frameCount {
                let entry = NCLRAniGetFrame(&ani, index)
                let start = Int(entry.offset)
                let bytes = data.subdata(in: start..<(start + Int(entry.length)))
                guard let image = icon(bytes, entry) else { return nil }
                frames.append(image)
            }
            var steps: [NCLRAniStep] = []
            for index in 0..<ani.stepCount { steps.append(NCLRAniGetStep(&ani, index)) }
            return Artwork(data: data, frames: frames, steps: steps)
        }
        guard url.pathExtension.lowercased() == "png", let image = decode(data, png: true) else { return nil }
        return Artwork(data: data, frames: [image], steps: [])
    }

    private static func decode(_ data: Data, png: Bool, maxSide: Int = 1024) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              !png || CGImageSourceGetType(source) as String? == UTType.png.identifier,
              CGImageSourceGetCount(source) == 1,
              let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = props[kCGImagePropertyPixelWidth] as? Int, (1...maxSide).contains(width),
              let height = props[kCGImagePropertyPixelHeight] as? Int, (1...maxSide).contains(height),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete else { return nil }
        return image
    }

    private static func icon(_ data: Data, _ frame: NCLRAniFrame) -> CGImage? {
        let png = data.starts(with: [137, 80, 78, 71, 13, 10, 26, 10])
        var encoded = data
        if !png {
            // ImageIO accepts Windows DIB frames in a single-entry ICO container.
            guard data.count >= 40 else { return nil }
            func word(_ i: Int) -> UInt32 {
                data.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
                    NCLRAniU32(buf.bindMemory(to: UInt8.self).baseAddress!.advanced(by: i))
                }
            }
            guard word(0) >= 40, word(0) <= frame.length, word(4) == frame.width,
                  word(8) == 2 * frame.height else { return nil }
            encoded = Data([0, 0, 1, 0, 1, 0, UInt8(truncatingIfNeeded: frame.width),
                            UInt8(truncatingIfNeeded: frame.height), 0, 0, 1, 0, data[14], data[15]])
            encoded.appendWord(frame.length)
            encoded.appendWord(22)
            encoded.append(data)
        }
        guard let image = decode(encoded, png: png, maxSide: 256),
              image.width == Int(frame.width), image.height == Int(frame.height) else { return nil }
        return image
    }

    // The original ANI stays in Documents. The HUD gets one atomic snapshot
    // of the step table and lossless PNGs, so it never decodes in the draw loop.
    static func gameURL() -> URL? {
        guard let saved = UserDefaults.standard.string(forKey: styleKey), styles.contains(saved),
              let file = url(saved), let art = read(file) else { return url("arrow") }
        if art.steps.isEmpty { return file }
        var cache = Data("NCA1".utf8)
        cache.appendWord(UInt32(art.frames.count))
        cache.appendWord(UInt32(art.steps.count))
        for step in art.steps {
            cache.appendWord(step.index)
            cache.appendWord(step.ticks)
        }
        for frame in art.frames {
            guard let png = UIImage(cgImage: frame).pngData() else { return url("arrow") }
            cache.appendWord(UInt32(png.count))
            cache.append(png)
        }
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent("NCLR-cursor.nclra")
        do {
            try cache.write(to: temp, options: .atomic)
            return temp
        } catch { return url("arrow") }
    }

    static func selected() -> String {
        if let saved = UserDefaults.standard.string(forKey: styleKey),
           styles.contains(saved), let file = url(saved), read(file) != nil { return saved }
        return "arrow"
    }

    static func importCursor(_ url: URL) throws -> String {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let artwork = read(url) else { throw CocoaError(.fileReadCorruptFile) }
        let files = FileManager.default
        try files.createDirectory(at: directory, withIntermediateDirectories: true)
        let base = url.deletingPathExtension().lastPathComponent
        let ext = "." + url.pathExtension.lowercased()
        var name = base + ext
        var suffix = 2
        while files.fileExists(atPath: directory.appendingPathComponent(name).path) {
            name = "\(base) (\(suffix))" + ext
            suffix += 1
        }
        try artwork.data.write(to: directory.appendingPathComponent(name), options: .atomic)
        return name
    }
}

private extension Data {
    mutating func appendWord(_ value: UInt32) {
        Swift.withUnsafeBytes(of: value.littleEndian) { append(contentsOf: $0) }
    }
}

private struct VirtualCursorPreview: View {
    let art: VirtualCursor.Artwork
    let points: Int

    private func picture(_ frame: CGImage) -> some View {
        Image(decorative: frame, scale: 1)
            .resizable().interpolation(.none).scaledToFit()
            .frame(width: CGFloat(points), height: CGFloat(points))
    }

    var body: some View {
        if art.frames.count == 1 {
            picture(art.frames[0])
        } else {
            TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { _ in
                picture(art.currentFrame())
            }
        }
    }
}

private struct VirtualCursorOptions: View {
    @ObservedObject var model: LauncherPageModel
    @State private var styles: [String] = []
    @State private var index = 0
    @State private var dragStart: String?
    @State private var points = VirtualCursor.points
    @State private var preview: VirtualCursor.Artwork?
    @State private var importing = false
    @State private var busy = false
    @State private var failure: String?

    private var title: String {
        styles.indices.contains(index) ? VirtualCursor.title(styles[index]) : "添加新样式"
    }

    private func select(_ style: String) {
        guard let position = styles.firstIndex(of: style), let url = VirtualCursor.url(style),
              let art = VirtualCursor.read(url) else {
            failure = "这张贴图无法读取，请重新导入。"
            return
        }
        index = position
        preview = art
        UserDefaults.standard.set(style, forKey: VirtualCursor.styleKey)
    }

    private var styleSlider: some View {
        Slider(value: Binding(get: { Double(index) }, set: { value in
            let next = Int(value.rounded())
            guard next != index else { return }
            if styles.indices.contains(next) { select(styles[next]) }
            else { index = styles.count }
        }), in: 0...Double(max(1, styles.count)), step: 1, onEditingChanged: { editing in
            if editing {
                dragStart = styles.indices.contains(index) ? styles[index] : nil
            } else {
                if index == styles.count {
                    // Scrubbing past other styles to reach Add should not commit them.
                    select(dragStart ?? VirtualCursor.selected())
                    importing = true
                }
                dragStart = nil
            }
        })
        .accessibilityLabel("鼠标样式")
        .accessibilityValue(title)
        .accessibilityIdentifier("nclr.touch.cursorStyle")
        .disabled(busy || styles.isEmpty)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                Text("虚拟鼠标").foregroundColor(model.color("ink")).accessibilityHidden(true)
                Spacer(minLength: 0)
                ZStack {
                    RoundedRectangle(cornerRadius: 10).fill(Color(white: 0.45))
                    if let art = preview {
                        VirtualCursorPreview(art: art, points: points)
                    }
                }
                .frame(width: 60, height: 60)
                .accessibilityHidden(true)
                if let toggle = model.values["virtualMouse"] as? UISwitch {
                    ExistingPageView(view: toggle).frame(width: toggle.intrinsicContentSize.width, height: 44)
                }
            }
            Text("打开后，拖动屏幕移动指针。关闭后，拖动屏幕转动视角。")
                .font(.system(size: 11)).foregroundColor(model.color("subdued"))
            if !model.flag("virtualMouseEnabled"), let toggle = model.values["showTouchCursor"] as? UISwitch {
                HStack(spacing: 8) {
                    Text("显示指针").accessibilityHidden(true)
                    Spacer(minLength: 0)
                    ExistingPageView(view: toggle).frame(width: toggle.intrinsicContentSize.width, height: 44)
                }
                Text("在菜单和背包中显示触点位置，松手后指针留在原处。")
                    .font(.system(size: 11)).foregroundColor(model.color("subdued"))
            }
            HStack {
                Text("鼠标样式")
                Spacer(minLength: 4)
                Text(title).lineLimit(1).truncationMode(.middle).foregroundColor(model.color("current"))
            }.padding(.top, 8)
            styleSlider.frame(height: 36)
            Button { importing = true } label: {
                Label("添加新样式（PNG / ANI）", systemImage: "plus.circle").frame(minHeight: 44)
            }
            .buttonStyle(.plain).foregroundColor(model.color("accent")).disabled(busy)
            .accessibilityIdentifier("nclr.touch.addCursor")
            HStack {
                Text("指针大小")
                Spacer()
                Text("\(points) pt").monospacedDigit().foregroundColor(model.color("current"))
            }
            Slider(value: Binding(get: { Double(points) }, set: { value in
                points = Int(value.rounded())
                UserDefaults.standard.set(points, forKey: VirtualCursor.sizeKey)
            }), in: Double(VirtualCursor.sizes.lowerBound)...Double(VirtualCursor.sizes.upperBound), step: 1)
            .frame(height: 44)
            .accessibilityLabel("指针大小").accessibilityValue("\(points) pt")
            .accessibilityIdentifier("nclr.touch.cursorSize")
        }
        .font(.system(size: 14, weight: .semibold))
        .foregroundColor(model.color("ink"))
        .tint(model.color("accent"))
        .onAppear {
            points = VirtualCursor.points
            styles = VirtualCursor.styles
            select(VirtualCursor.selected())
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.png, UTType(filenameExtension: "ani") ?? .data]) { result in
            guard case .success(let url) = result else {
                failure = "无法打开所选文件。"
                return
            }
            busy = true
            Task {
                defer { busy = false }
                do {
                    let name = try await Task.detached(priority: .userInitiated) {
                        try VirtualCursor.importCursor(url)
                    }.value
                    styles = VirtualCursor.styles
                    select(name)
                } catch {
                    failure = "请选择不超过 8 MB 的静态 PNG（最大 1024 × 1024）或 ANI 动态指针（最多 128 帧），并检查存储空间。"
                }
            }
        }
        .alert("无法使用鼠标贴图", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
            Button("好") { failure = nil }
        } message: { Text(failure ?? "") }
    }
}


private struct LauncherPage: View {
    let page: String
    @ObservedObject var model: LauncherPageModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        if page == "home" {
            home
        } else if let title = toolbarTitle {
            LauncherNavigation { toolbarPage(title: title) }
        } else {
            content
        }
    }

    private var toolbarTitle: String? {
        switch page {
        case "versions": return "版本"
        case "mods", "pack": return model.text("title")
        case "touch": return "触控"
        default: return nil
        }
    }

    private func toolbarPage(title: String) -> some View {
        content
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .primaryAction) {
                    switch page {
                    case "versions":
                        toolbarButton("添加版本", symbol: "plus", action: "add")
                    case "touch":
                        toolbarButton("编辑布局", symbol: "slider.horizontal.3", action: "edit")
                    default:
                        toolbarButton(page == "mods" ? "导入模组" : "导入",
                                      symbol: "square.and.arrow.down", action: "import")
                        toolbarButton("下载", symbol: "arrow.down.circle", action: "download")
                    }
                }
            }
    }

    private func toolbarButton(_ title: String, symbol: String, action: String) -> some View {
        Button { model.action(action, [:]) } label: {
            Label(title, systemImage: symbol)
        }
        .tint(model.color("toolbarForeground"))
    }

    private var content: some View {
        GeometryReader { geometry in
            let width = geometry.size.width
            let margin = width < 560 ? 14.0 : width < 760 ? 18.0 : 24.0
            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 14) {
                    switch page {
                    case "versions": versions
                    case "mods", "pack": resources
                    case "settings": settings
                    case "touch": touch(width: width)
                    default: EmptyView()
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, margin)
                .padding(.top, 18)
                .padding(.bottom, 24 + max(16, geometry.safeAreaInsets.bottom + 12) / 3)
            }
        }
        .background { model.color("canvas").ignoresSafeArea() }
    }

    private var home: some View {
        GeometryReader { geometry in
            let size = CGSize(width: geometry.size.width + geometry.safeAreaInsets.trailing,
                              height: geometry.size.height + geometry.safeAreaInsets.bottom)
            let compact = size.width < 580 || size.height < 380
            let edge: CGFloat = compact ? 12 : size.height > 580 ? 28 : 18
            let barHeight: CGFloat = compact ? 48 : size.height > 580 ? 68 : 56
            let trailing = max(edge, geometry.safeAreaInsets.trailing + 6)
            let cardWidth = min(size.width * 0.218, size.height > 580 ? 172 : 142,
                                max(76, (size.width * 0.515 - trailing - 8) / 2))
            let compactStats = compact || cardWidth < 123
            ZStack {
                if let player = model.values["playerView"] as? UIView {
                    HomePlayer(model: model, player: player, size: size)
                }
                VStack(alignment: .trailing, spacing: 8) {
                    VStack(spacing: 8) {
                        HStack(spacing: 8) {
                            stat("已启用模组", "puzzlepiece.fill", "modCount", 2, compactStats)
                            stat("游戏实例", "square.stack.3d.up.fill", "versionCount", 1, compactStats)
                        }
                        HStack(spacing: 8) {
                            stat("光影包", "sun.max.fill", "shaderCount", 3, compactStats)
                            stat("资源包", "shippingbox.fill", "packCount", 4, compactStats)
                        }
                    }
                    .frame(width: cardWidth * 2 + 8)
                    Spacer(minLength: 0)
                    if model.flag("progressVisible") || !model.text("status").isEmpty {
                        statusBar
                    }
                    HStack(spacing: 10) {
                        versionPicker(height: barHeight)
                            .frame(width: min(size.width * 0.40, 290))
                        Spacer(minLength: 0)
                        launchButton(height: barHeight)
                            .frame(width: min(size.width * 0.32, 244))
                    }
                    if model.flag("memoryExit") {
                        Label("上次游戏疑似因可用内存不足而闪退，建议调低渲染距离。", systemImage: "exclamationmark.triangle.fill")
                            .font(.caption.weight(.medium))
                            .foregroundStyle(.yellow)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, 10).padding(.vertical, 5)
                            .frame(maxWidth: 320, alignment: .trailing)
                            .background(.black.opacity(0.65), in: RoundedRectangle(cornerRadius: 9))
                            .accessibilityIdentifier("nclr.home.memoryExit")
                    }
                }
                .padding(.leading, edge)
                .padding(.trailing, trailing)
                .padding(.top, edge)
                .padding(.bottom, max(edge, geometry.safeAreaInsets.bottom + 4))
                .foregroundStyle(.white)
                .environment(\.colorScheme, .dark)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .allowsHitTesting(!model.flag("appearancePreview"))
                .accessibilityHidden(model.flag("appearancePreview"))
            }
            .frame(width: size.width, height: size.height)
            .clipped()
        }
    }

    private func stat(_ title: String, _ symbol: String, _ key: String, _ page: Int, _ compact: Bool) -> some View {
        Button { model.action("open", ["page": page]) } label: {
            HStack(spacing: compact ? 5 : 9) {
                if !compact {
                    Image(systemName: symbol).font(.system(size: 19, weight: .semibold))
                        .foregroundStyle(.white.opacity(0.85)).frame(width: 23)
                }
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.caption.weight(.semibold))
                    Text(model.text(key)).font(.system(.title3, design: .rounded).bold()).monospacedDigit()
                }
                .lineLimit(1).minimumScaleFactor(0.65)
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.system(size: 10, weight: .bold))
            }
            .padding(.horizontal, compact ? 9 : 12)
            .frame(maxWidth: .infinity, minHeight: compact ? 46 : 56)
            .homeGlass(radius: 18)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title + "，" + model.text(key))
        .accessibilityIdentifier("nclr.home." + key)
    }

    private func versionPicker(height: CGFloat) -> some View {
        Menu {
            ForEach(model.rows) { row in
                Button { model.action("select", ["index": row.index]) } label: {
                    Label(row.title + " · " + row.detail, systemImage: row.current ? "checkmark" : "cube")
                }
            }
            Divider()
            Button { model.action("open", ["page": 1]) } label: {
                Label("管理版本", systemImage: "square.stack.3d.up")
            }
        } label: {
            HStack(spacing: 9) {
                if let icon = model.values["block"] as? UIImage {
                    Image(uiImage: icon).resizable().interpolation(.none)
                        .frame(width: height * 0.65, height: height * 0.65)
                } else {
                    Image(systemName: "cube.fill")
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.text("title")).font(.headline)
                    Text(model.text("subtitle")).font(.caption).foregroundStyle(.white.opacity(0.9))
                }
                .lineLimit(1).minimumScaleFactor(0.7)
                Spacer(minLength: 0)
                Image(systemName: "chevron.down").font(.caption.bold())
            }
            .padding(.leading, 12).padding(.trailing, 17)
            .frame(maxWidth: .infinity).frame(height: height)
            .homeGlass(radius: height / 2)
        }
        .buttonStyle(.plain)
        .disabled(model.flag("launchDisabled"))
        .accessibilityIdentifier("nclr.home.version")
    }

    private func launchButton(height: CGFloat) -> some View {
        let disabled = model.flag("launchDisabled")
        return Button { model.action("launch", [:]) } label: {
            HStack(spacing: 9) {
                if disabled { ProgressView().tint(.white) }
                else { Image(systemName: "play.fill") }
                Text(model.text("launchTitle")).lineLimit(1).minimumScaleFactor(0.63)
            }
            .font(.system(size: height * 0.33, weight: .bold))
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity).frame(height: height)
            .homeGlass(radius: height / 2, primary: true)
            .shadow(color: .black.opacity(0.2), radius: 6, y: 3)
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .accessibilityIdentifier("nclr.home.launch")
    }

    private var statusBar: some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 6) {
                Text(model.text("status")).font(.caption.weight(.medium)).lineLimit(2)
                if model.flag("progressVisible") {
                    ProgressView(value: min(1, max(0, model.values["progress"] as? Float ?? 0)))
                        .tint(.mint)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if model.flag("cancelVisible") {
                Button("取消下载") { model.action("cancel", [:]) }
                    .font(.subheadline.bold()).buttonStyle(.plain).frame(minHeight: 44)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, model.flag("cancelVisible") ? 2 : 10)
        .homeGlass(radius: 16, interactive: false)
    }

    private var versions: some View {
        Group {
            ForEach(model.rows) { row in
                card {
                    HStack(spacing: 12) {
                        rowTitle(row).padding(.vertical, 14)
                        button(row.current ? "当前" : "选择", width: 80) {
                            model.action("select", ["index": row.index])
                        }
                    }
                    .padding(.leading, 16)
                    .padding(.trailing, 14)
                }
            }
            if model.flag("progressVisible") {
                card {
                    HStack(spacing: 8) {
                        VStack(alignment: .leading, spacing: 9) {
                            text(model.text("status"), 11, .semibold, "progressLabel")
                            progress(track: "versionTrack", tint: "versionProgress")
                        }
                        button("取消", font: 11, width: 56, height: 44) { model.action("cancel", [:]) }
                            .disabled(!model.flag("cancelEnabled"))
                    }
                    .padding(.leading, 16)
                    .padding(.trailing, 14)
                    .padding(.vertical, 13)
                    .frame(minHeight: 56)
                }
            }
        }
    }

    private var resources: some View {
        Group {
            if !model.text("refusals").isEmpty {
                card {
                    VStack(alignment: .leading, spacing: 5) {
                        text("WASM 行为未加载，相关模组内容已禁用", 12, .semibold, "warningTitle")
                        text(model.text("refusals"), 10, .regular, "warningBody")
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 14)
                }
            }
            if model.rows.isEmpty {
                card {
                    text(model.text("empty"), 13, .regular, "status")
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 18)
                }
            }
            ForEach(model.rows) { row in
                card {
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 3) {
                            text(row.title, 14, .semibold, "rowTitle")
                            text(row.detail, 10, .regular, "detail")
                            if row.warning {
                                text("版本不一致，可能不兼容", 11, .medium, "orange")
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        if page == "mods" || page == "pack" {
                            if page == "mods" {
                                Toggle(row.title, isOn: Binding(get: { row.enabled }, set: { enabled in
                                    model.action("toggle", ["index": row.index, "enabled": enabled])
                                }))
                                .labelsHidden()
                                .fixedSize()
                            }
                            Menu {
                                if page == "mods" {
                                    Button {
                                        model.action("details", ["index": row.index])
                                    } label: {
                                        Label("详情", systemImage: "info.circle")
                                    }
                                }
                                Button(role: .destructive) {
                                    model.action("delete", ["index": row.index, "id": row.id])
                                } label: {
                                    Label("删除", systemImage: "trash")
                                }
                            } label: {
                                Image(systemName: "ellipsis")
                                    .frame(width: 44, height: 44)
                            }
                            .accessibilityLabel("管理 " + row.title)
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                }
            }
        }
    }

    private func touch(width: CGFloat) -> some View {
        Group {
            // The navigation bar can change the scroll viewport height during interaction.
            if width >= 510 {
                VStack(spacing: 12) {
                    HStack(alignment: .top, spacing: 12) {
                        touchOptions(stacked: true).frame(width: 228)
                        touchPreview
                    }
                }
            } else {
                VStack(spacing: 12) {
                    touchOptions(stacked: width < 330)
                    touchPreview
                }
            }
        }
    }

    private func touchOptions(stacked: Bool) -> some View {
        settingsCard(spacing: 10, horizontal: 14, vertical: 12) {
            touchSelector("触控控制器", "controller")
            if model.flag("touchpad") {
                if stacked {
                    VStack(alignment: .leading, spacing: 12) {
                        touchSelector("移动方式", "movement")
                        touchSelector("交互方式", "interaction")
                    }
                } else {
                    HStack(alignment: .top, spacing: 12) {
                        touchSelector("移动方式", "movement")
                        touchSelector("交互方式", "interaction")
                    }
                }
                if model.flag("touchpadJoystick") {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            text("摇杆冲刺", 14, .semibold, "ink").accessibilityHidden(true)
                            Spacer()
                            control("joystickSprint", intrinsic: true)
                        }
                        text("向前推过摇杆外圈时冲刺，收回时停止。开启后隐藏独立疾跑键。", 11, .regular, "subdued")
                    }
                }
            }
            VStack(alignment: .leading, spacing: 4) {
                text("视角灵敏度", 14, .semibold, "ink").accessibilityHidden(true)
                HStack(spacing: 10) {
                    control("sensitivity", height: 44)
                    text(model.text("sensitivityValue"), 11, .semibold, "current")
                        .frame(width: 56, alignment: .trailing)
                }
                text("拖动场景时的视角转速，可调 50%～1000%；100% 为默认，调低更便于精细瞄准。", 11, .regular, "subdued")
            }
            VStack(alignment: .leading, spacing: 4) {
                text("加速度灵敏度", 14, .semibold, "ink").accessibilityHidden(true)
                HStack(spacing: 10) {
                    control("accelerationSensitivity", height: 44)
                    text(model.text("accelerationSensitivityValue"), 11, .semibold, "current")
                        .frame(width: 56, alignment: .trailing)
                }
                text("快速拖动时增强视角转速，可调 0～2；0 为关闭加速。", 11, .regular, "subdued")
            }
            VirtualCursorOptions(model: model)
            VStack(alignment: .leading, spacing: 4) {
                text("虚拟鼠标速度", 14, .semibold, "ink").accessibilityHidden(true)
                HStack(spacing: 10) {
                    control("virtualMouseSpeed", height: 44)
                    text(model.text("virtualMouseSpeedValue"), 11, .semibold, "current")
                        .frame(width: 56, alignment: .trailing)
                }
                text("触屏虚拟鼠标模式下的指针移动速度，可调 0.5×～10×。", 11, .regular, "subdued")
            }
        }
    }

    private func touchSelector(_ title: String, _ key: String) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            text(title, 14, .semibold, "ink").accessibilityHidden(true)
            control(key, height: 44)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var touchPreview: some View {
        settingsCard(spacing: 10, horizontal: 14, vertical: 12) {
            text("当前布局", 15, .semibold, "ink")
            if model.flag("touchpad") {
                control("scene", height: 44)
            }
            if let preview = model.values["preview"] as? UIView {
                ExistingPageView(view: preview)
                    .aspectRatio(16.0 / 9.0, contentMode: .fit)
                    .frame(maxWidth: 240 * 16.0 / 9.0, maxHeight: 240)
                    .frame(maxWidth: .infinity)
            }
            if model.flag("touchpad") {
                VStack(alignment: .leading, spacing: 6) {
                    text("场景不透明度", 14, .semibold, "ink")
                    ForEach(opacityControls) { scene in
                        VStack(alignment: .leading, spacing: 2) {
                            text(scene.title, 13, .regular, "sceneCaption").accessibilityHidden(true)
                            HStack(spacing: 10) {
                                controlView(scene.slider, height: 44)
                                text(model.text(scene.id), 11, .semibold, "current")
                                    .frame(width: 48, alignment: .trailing)
                                    .accessibilityLabel(scene.title + "不透明度百分比")
                            }
                        }
                    }
                }
            }
        }
    }

    private var opacityControls: [SceneOpacityControl] {
        (model.values["opacityControls"] as? [[String: Any]] ?? []).compactMap(SceneOpacityControl.init)
    }

    private var settings: some View {
        Group {
            text("设置", 28, .bold, "title").accessibilityAddTraits(.isHeader)
            settingsCard(spacing: 8) {
                eyebrow("外观")
                control("theme")
                Divider()
                Button { model.action("editBackground", [:]) } label: {
                    inputHeader("启动器背景", icon: "photo.on.rectangle.angled") {
                        Text("编辑背景与人物").font(.subheadline)
                        Image(systemName: "chevron.right").font(.caption.bold())
                    }
                    .frame(minHeight: 44).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundColor(model.color("accent"))
                .accessibilityIdentifier("nclr.settings.background")
            }
            settingsCard(spacing: 7) {
                eyebrow("资源下载")
                control("source", height: 44)
                text("国内源由 BMCLAPI 提供，失败时自动使用 Mojang 官方源。下次下载生效。", 12, .regular, "body")
                settingValue("下载并发", "concurrencyValue")
                control("downloadConcurrency")
                text("同时下载 1–64 个资源文件，默认 64 路。修改后于下一次资源下载生效。", 11, .regular, "subdued")
            }
            settingsCard(spacing: 7) {
                inputHeader("更多版本联机", icon: "network") {
                    control("moreServerVersions", intrinsic: true)
                }
                text("自动识别 Java 版服务器协议，也可以在多人游戏中手动指定。旧版本兼容仍在测试中。关闭后只使用 26.3 协议，保留每个服务器的设置。", 12, .regular, "body")
            }
            settingsCard(spacing: 7) {
                settingValue("WASM 模组内存", "wasmValue")
                control("wasm")
                text("wasm 模组共享的线性内存上限，默认 1024 MB，按 256 MB 调节。设备内存紧张或加载 wasm 模组闪退时调低；调高只放宽上限，不会预占内存。下次启动游戏生效。",
                     11, .regular, "subdued")
            }
            settingsCard(spacing: 7) {
                settingValue("WASM 模组执行栈", "guestStackValue")
                control("guestStack", height: 44)
                text("默认使用均衡模式。内存紧张时可试用低内存模式。若模组提示栈溢出，请改用高兼容模式。重新启动应用后生效。",
                     11, .regular, "subdued")
            }
            settingsCard(spacing: 7) {
                settingValue("WASM 模组单次调用时限", "callBudgetValue")
                control("callBudget", height: 44)
                text("自动采用同组模组声明的最长时限，未声明时为 0.5 秒。手动设置会覆盖所有模组组的普通调用时限。导入大型模型超时可试用 8 秒，时限过长可能延长卡顿。下次启动游戏生效。",
                     11, .regular, "subdued")
            }
            settingsCard(spacing: 0) {
                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 6) {
                        eyebrow("界面动效")
                        text("开启后，切换页面时使用动态高斯模糊过渡；关闭后保留轻量滑动动画，以降低图形渲染开销。",
                             12, .regular, "body")
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    control("motion", intrinsic: true)
                }
            }
            settingsCard(spacing: 5, horizontal: 14, vertical: 10) {
                inputHeader(model.flag("gyroAvailable") ? "陀螺仪视角" : "此设备不支持陀螺仪", icon: "gyroscope") {
                    control("gyroEnabled", intrinsic: true)
                }
                inputSlider("gyro", value: "gyroValue", valueWidth: 42)
                axisRows("gyroAxes")
            }
            settingsCard(spacing: 5, horizontal: 14, vertical: 10) {
                inputHeader("外接鼠标", icon: "computermouse") { EmptyView() }
                text("键鼠接入时触控键自动隐藏。灵敏度倍率会乘到游戏内灵敏度上；反转轴可在游戏内选项中调整。", 11, .regular, "mouseHint")
                if !model.text("diagnostics").isEmpty {
                    text(model.text("diagnostics"), 12, .medium, "diagnostics")
                        .accessibilityIdentifier("nclr.settings.rawMouseDiagnostics")
                }
                inputSlider("mouseLookSensitivity", value: "mouseLookSensitivityValue", valueWidth: 56,
                            label: "灵敏度倍率")
            }
            settingsCard(spacing: 6) {
                eyebrow("关于")
                text(model.text("about"), 11, .regular, "status")
            }
            Button { model.action("clear", [:]) } label: {
                Text("清除本地启动器数据")
                    .font(.system(size: 15, weight: .semibold))
                    .frame(maxWidth: .infinity, minHeight: 42)
            }
            .buttonStyle(LauncherButtonStyle(ink: model.color("clearInk"), fill: model.color("clearFill")))
        }
    }

    private func settingsCard<Content: View>(spacing: CGFloat, horizontal: CGFloat = 16,
                                             vertical: CGFloat = 14, @ViewBuilder content: () -> Content) -> some View {
        card {
            VStack(alignment: .leading, spacing: spacing, content: content)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, horizontal)
                .padding(.vertical, vertical)
        }
    }

    private func settingValue(_ title: String, _ value: String) -> some View {
        HStack {
            eyebrow(title)
            Spacer()
            text(model.text(value), 12, .semibold, "accent")
        }
    }

    private func inputHeader<Trailing: View>(_ title: String, icon: String,
                                             @ViewBuilder trailing: () -> Trailing) -> some View {
        HStack(spacing: 10) {
            Image(systemName: icon)
                .resizable().scaledToFit().frame(width: 22, height: 22)
                .foregroundColor(model.color("accent")).accessibilityHidden(true)
            text(title, 15, .semibold, "ink")
            Spacer(minLength: 0)
            trailing()
        }
    }

    private func inputSlider(_ key: String, value: String, valueWidth: CGFloat,
                             label: String = "灵敏度") -> some View {
        HStack(spacing: 10) {
            text(label, 12, .medium, "caption")
            control(key)
            text(model.text(value), 12, .semibold, "accent")
                .monospacedDigit().frame(width: valueWidth, alignment: .trailing)
        }
    }

    private func axisRows(_ key: String) -> some View {
        let toggles = model.values[key] as? [UISwitch] ?? []
        return ForEach(toggles, id: \.self) { toggle in
            HStack(spacing: 10) {
                text(toggle.accessibilityLabel ?? "", 12, .medium, "caption").accessibilityHidden(true)
                Spacer(minLength: 0)
                controlView(toggle, intrinsic: true)
            }
        }
    }

    @ViewBuilder
    private func control(_ key: String, height: CGFloat? = nil, intrinsic: Bool = false) -> some View {
        if let control = model.values[key] as? UIControl {
            controlView(control, height: height, intrinsic: intrinsic)
        }
    }

    private func controlView(_ control: UIControl, height: CGFloat? = nil, intrinsic: Bool = false) -> some View {
        let size = control.intrinsicContentSize
        return ExistingPageView(view: control)
            .frame(width: intrinsic ? max(1, size.width) : nil, height: height ?? max(1, size.height))
            .frame(maxWidth: intrinsic ? nil : .infinity)
    }

    private func rowTitle(_ row: LauncherRow) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            text(row.title, 14, .semibold, "rowTitle")
            text(row.detail, 11, .regular, "detail")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func eyebrow(_ title: String, color: String = "note") -> some View {
        Text(title)
            .font(.system(size: 9, weight: .bold))
            .tracking(1.6)
            .foregroundColor(model.color(color))
    }

    private func text(_ title: String, _ size: CGFloat, _ weight: Font.Weight, _ color: String) -> some View {
        Text(title).font(.system(size: size, weight: weight)).foregroundColor(model.color(color))
            .fixedSize(horizontal: false, vertical: true)
    }

    private func button(_ title: String, primary: Bool = false, font: CGFloat = 15, width: CGFloat? = nil,
                        height: CGFloat = 42, weight: Font.Weight = .semibold, fullWidth: Bool = false,
                        action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: font, weight: weight))
                .multilineTextAlignment(.center)
                .padding(.horizontal, 6)
                .frame(minWidth: width, maxWidth: fullWidth ? .infinity : nil, minHeight: height)
        }
        .buttonStyle(LauncherButtonStyle(ink: model.color(primary ? "primaryInk" : "ink"),
                                        fill: model.color(primary ? "accent" : "raised")))
    }

    private func card<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        content().background(model.color("surface"), in: RoundedRectangle(cornerRadius: 18))
    }

    private func progress(track: String, tint: String) -> some View {
        LauncherProgress(value: model.values["progress"] as? Float ?? 0,
                         track: model.colors[track] ?? .clear, tint: model.colors[tint] ?? .systemGreen,
                         animated: model.flag("animate") && !reduceMotion)
            .frame(maxWidth: .infinity)
    }
}

private struct SceneOpacityControl: Identifiable {
    let id: String
    let title: String
    let slider: UISlider

    init?(_ record: [String: Any]) {
        guard let id = record["id"] as? String, let title = record["title"] as? String,
              let slider = record["slider"] as? UISlider else { return nil }
        self.id = id
        self.title = title
        self.slider = slider
    }
}

private struct HomeGlass: ViewModifier {
    let radius: CGFloat
    let primary: Bool
    let interactive: Bool
    @Environment(\.accessibilityReduceTransparency) private var opaque

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        let green = Color(red: 0.0, green: 0.47, blue: 0.29)
        let ink = Color(red: 0.07, green: 0.11, blue: 0.19)
        Group {
            if opaque {
                content.background(primary ? green : ink, in: shape)
            } else if #available(iOS 26.0, *) {
                content.glassEffect(.regular.tint(primary ? green.opacity(0.92) : ink.opacity(0.36))
                    .interactive(interactive), in: shape)
            } else {
                content.background(primary ? green.opacity(0.9) : ink.opacity(0.36), in: shape)
                    .background(.ultraThinMaterial, in: shape)
                    .overlay(shape.strokeBorder(.white.opacity(0.28), lineWidth: 0.8))
            }
        }
        .contentShape(shape)
    }
}

private extension View {
    func homeGlass(radius: CGFloat, primary: Bool = false, interactive: Bool = true) -> some View {
        modifier(HomeGlass(radius: radius, primary: primary, interactive: interactive))
    }
}

private struct LauncherButtonStyle: ButtonStyle {
    let ink: Color
    let fill: Color

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundColor(ink.opacity(configuration.isPressed ? 0.45 : 1))
            .background(fill, in: RoundedRectangle(cornerRadius: 12))
    }
}

private struct ExistingPageView: UIViewRepresentable {
    let view: UIView
    func makeUIView(context: Context) -> UIView {
        let holder = UIView()
        updateUIView(holder, context: context)
        return holder
    }

    func updateUIView(_ holder: UIView, context: Context) {
        guard view.superview !== holder else { return }
        holder.subviews.forEach { $0.removeFromSuperview() }
        view.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(view)
        NSLayoutConstraint.activate([
            view.leadingAnchor.constraint(equalTo: holder.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: holder.trailingAnchor),
            view.topAnchor.constraint(equalTo: holder.topAnchor),
            view.bottomAnchor.constraint(equalTo: holder.bottomAnchor),
        ])
    }
}

private struct LauncherProgress: UIViewRepresentable {
    let value: Float
    let track: UIColor
    let tint: UIColor
    let animated: Bool

    func makeUIView(context: Context) -> UIProgressView {
        UIProgressView(progressViewStyle: .default)
    }

    func updateUIView(_ view: UIProgressView, context: Context) {
        view.trackTintColor = track
        view.progressTintColor = tint
        view.setProgress(value, animated: animated)
    }
}

private struct LauncherNavigation<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        if #available(iOS 16, *) {
            NavigationStack(root: content)
        } else {
            NavigationView(content: content)
                .navigationViewStyle(StackNavigationViewStyle())
        }
    }
}

@MainActor
private final class LauncherModalActions: ObservableObject {
    @Published var confirmVisible = true
    @Published var confirmEnabled = true
}

@MainActor
@objc(NCLRLauncherModalToolbar)
final class NCLRLauncherModalToolbar: NSObject {
    private let actions: LauncherModalActions
    private let controller: UIViewController

    @objc(initWithTitle:content:palette:cancelTitle:confirmTitle:confirmIdentifier:cancel:confirm:)
    init(title: String, content: UIView, palette: NCLRAccountPalette,
         cancelTitle: String, confirmTitle: String?, confirmIdentifier: String?,
         cancel: @escaping () -> Void, confirm: (() -> Void)?) {
        let actions = LauncherModalActions()
        self.actions = actions
        controller = UIHostingController(rootView: LauncherModalPage(
            title: title, content: content, palette: palette, cancelTitle: cancelTitle, confirmTitle: confirmTitle,
            confirmIdentifier: confirmIdentifier, cancel: cancel, confirm: confirm,
            actions: actions))
        super.init()
    }

    @objc(attachTo:)
    func attach(to parent: UIViewController) {
        parent.addChild(controller)
        let hosted: UIView = controller.view
        hosted.backgroundColor = .clear
        hosted.translatesAutoresizingMaskIntoConstraints = false
        parent.view.addSubview(hosted)
        NSLayoutConstraint.activate([
            hosted.leadingAnchor.constraint(equalTo: parent.view.leadingAnchor),
            hosted.trailingAnchor.constraint(equalTo: parent.view.trailingAnchor),
            hosted.topAnchor.constraint(equalTo: parent.view.topAnchor),
            hosted.bottomAnchor.constraint(equalTo: parent.view.bottomAnchor),
        ])
        controller.didMove(toParent: parent)
    }

    @objc(updateConfirmVisible:enabled:)
    func updateConfirm(visible: Bool, enabled: Bool) {
        actions.confirmVisible = visible
        actions.confirmEnabled = enabled
    }
}

private struct LauncherModalPage: View {
    let title: String
    let content: UIView
    let palette: NCLRAccountPalette
    let cancelTitle: String
    let confirmTitle: String?
    let confirmIdentifier: String?
    let cancel: () -> Void
    let confirm: (() -> Void)?
    @ObservedObject var actions: LauncherModalActions

    var body: some View {
        LauncherNavigation {
            ExistingPageView(view: content)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background { palette.canvas.ignoresSafeArea() }
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItemGroup(placement: .primaryAction) {
                        Button(cancelTitle, action: cancel)
                        if actions.confirmVisible, let confirmTitle, let confirm {
                            Button(confirmTitle, action: confirm)
                                .disabled(!actions.confirmEnabled)
                                .accessibilityIdentifier(confirmIdentifier ?? "")
                        }
                    }
                }
        }
        .tint(palette.foreground)
    }
}
