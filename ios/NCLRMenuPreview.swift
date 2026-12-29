import SwiftUI

/// A preview has a local navigation stack, variable store and loader choice.
/// Switching preview layouts never switches the instance or the edit target.
struct StudioPreview: View {
    @ObservedObject var work: MenuWorkspace
    @Binding var ratio: MenuRatio
    @Environment(\.dismiss) private var dismiss
    @State private var profile: MenuProfile
    @State private var entry: String
    @State private var screen: String
    @State private var history: [String] = []
    @State private var variables: [String: String]?
    @State private var audio = false
    @State private var note: String?
    @State private var toolbar = true

    init(work: MenuWorkspace, ratio: Binding<MenuRatio>) {
        self.work = work
        self._ratio = ratio
        _profile = State(initialValue: work.profile)
        _entry = State(initialValue: work.pageID)
        _screen = State(initialValue: work.screen)
    }
    private var doc: MenuDocument { work.layouts[profile] }
    private var page: MenuPage { doc.page(history.last ?? entry) ?? doc.pages[0] }
    private func choose(_ next: MenuProfile, _ id: String) {
        let target = work.layouts[next]
        let root = target.page(screen) != nil ? screen : target.page("title") != nil ? "title" : "pause"
        profile = next
        entry = target.page(id) == nil ? root : id
        screen = ["title", "pause"].contains(entry) ? entry : root
        history = []
        variables = nil
    }
    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            GeometryReader { geo in
                let narrow = geo.size.width < 575
                let header: CGFloat = toolbar ? (narrow ? 118 : 65) : 0
                let r = ratio.fit(CGRect(x: 0, y: header, width: geo.size.width, height: max(1, geo.size.height - header)))
                MenuCanvasPreview(page: doc.previewPage(page), files: work.media, profile: profile, version: profile.version(for: work.instance),
                                  screen: screen, preview: true, audio: audio, vars: variables ?? doc.variables, pressed: activate)
                    .frame(width: r.width, height: r.height).position(x: r.midX, y: r.midY)
                if toolbar {
                    VStack(spacing: 6) {
                        HStack(spacing: 6) {
                            navigation
                            Spacer(minLength: 0)
                            if !narrow { profiles(geo.size.width >= 825); Spacer(minLength: 0) }
                            options
                        }
                        if narrow { profiles(true) }
                    }.padding(8)
                } else {
                    StudioIcon("eye", "显示预览工具") { toolbar = true }.studioGlass().padding(6)
                }
            }
        }.foregroundColor(.white).environment(\.colorScheme, .dark).preferredColorScheme(.dark).statusBar(hidden: true).tint(StudioTheme.accent)
            .alert("预览动作", isPresented: Binding(get: { note != nil }, set: { if !$0 { note = nil } })) {
                Button("好", role: .cancel) {}
            } message: { Text(note ?? "") }
    }
    private func profiles(_ detailed: Bool) -> some View {
        StudioProfiles(profile: profile, detailed: detailed) { choose($0, entry) }
    }
    private var navigation: some View {
        HStack(spacing: 0) {
            StudioIcon("chevron.left", history.isEmpty ? "结束预览" : "返回上一页") {
                if history.isEmpty { dismiss() } else { history.removeLast() }
            }.keyboardShortcut(.cancelAction)
            Menu {
                ForEach(doc.pages) { item in Button(item.title) { choose(profile, item.id) } }
            } label: {
                HStack(spacing: 4) {
                    Text(page.title).lineLimit(1)
                    Image(systemName: "chevron.down").font(.caption)
                }.font(.subheadline).foregroundColor(.white).frame(maxWidth: 96, minHeight: 44)
            }
        }.padding(.trailing, 8).padding(.vertical, 2).studioGlass()
    }
    private var options: some View {
        HStack(spacing: 0) {
            Menu {
                Picker("预览比例", selection: $ratio) {
                    ForEach(MenuRatio.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }
            } label: { Text(ratio.rawValue).font(.subheadline).foregroundColor(.white).frame(width: 52, height: 44) }
            StudioIcon(audio ? "speaker.wave.2" : "speaker.slash", audio ? "关闭声音" : "开启声音", active: audio) {
                audio.toggle()
            }
            StudioIcon("eye.slash", "隐藏工具") { toolbar = false }
            StudioIcon("xmark", "结束预览") { dismiss() }
        }.padding(2).studioGlass()
    }
    private func activate(_ node: MenuNode) {
        let op = node["action"]
        let value = node["target"]
        let mask = profile.previewMask(screen)
        guard MenuDocument.allowed(op, surface: mask) else { return }
        switch op {
        case "page":
            if doc.page(value) != nil, history.count < 16, page.id != value {
                history.append(value)
            } else { note = "请检查目标页面。" }
        case "back":
            if !history.isEmpty { history.removeLast() } else { dismiss() }
        case "toggle", "set":
            var env = MenuEnvironment.menu(profile, version: profile.version(for: work.instance),
                                           player: "Alex", variables: variables ?? doc.variables)
            env.surface(mask)
            env.assign(op, value)
            variables = env.variables
        default:
            note = (MenuDocument.labels[op] ?? "暂不支持") + (["link", "server"].contains(op) ? "\n" + value : "")
        }
    }
}
