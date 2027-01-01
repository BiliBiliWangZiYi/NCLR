import SwiftUI
import UIKit

@objc(NCLRAccountPalette)
final class NCLRAccountPalette: NSObject {
    @objc let canvasColor: UIColor
    @objc let surfaceColor: UIColor
    let accent: Color
    let foreground: Color
    let secondary: Color

    var canvas: Color { Color(uiColor: canvasColor) }
    var surface: Color { Color(uiColor: surfaceColor) }

    @objc(initWithCanvas:surface:accent:foreground:secondary:)
    init(canvas: UIColor, surface: UIColor, accent: UIColor, foreground: UIColor, secondary: UIColor) {
        canvasColor = canvas
        surfaceColor = surface
        self.accent = Color(uiColor: accent)
        self.foreground = Color(uiColor: foreground)
        self.secondary = Color(uiColor: secondary)
        super.init()
    }
}

extension View {
    @ViewBuilder func nclrLauncherScrollBackground() -> some View {
        if #available(iOS 16, *) {
            scrollContentBackground(.hidden)
        } else {
            self
        }
    }
}

@objc(NCLRAccountWardrobeController)
final class NCLRAccountWardrobeController: UIViewController {
    private let model = AccountWardrobeModel()
    private let palette: NCLRAccountPalette
    private let handler: (String, NSDictionary) -> Void

    @objc(initWithPalette:actionHandler:)
    init(palette: NCLRAccountPalette, actionHandler: @escaping (String, NSDictionary) -> Void) {
        self.palette = palette
        handler = actionHandler
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("Use the account wardrobe initializer") }

    override func viewDidLoad() {
        super.viewDidLoad()
        if #unavailable(iOS 16) {
            UITableView.appearance(whenContainedInInstancesOf: [NCLRAccountWardrobeController.self])
                .backgroundColor = palette.canvasColor
        }
        hostAccountContent(AccountWardrobeView(model: model, palette: palette, send: handler), canvas: palette.canvasColor)
    }

    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .bottom }

    @objc(showAccounts:scene:gameHome:resourceHome:gameVersion:)
    func show(accounts: [[String: Any]], scene: UIView, gameHome: String, resourceHome: String?, gameVersion: String) {
        model.scene = scene
        model.gameHome = gameHome
        model.resourceHome = resourceHome
        model.gameVersion = gameVersion
        model.accounts = accounts.compactMap(AccountWardrobeEntry.init)
        model.avatars = [:]
    }

    @objc(showAvatar:forAccountKey:preview:)
    func show(avatar: UIImage, forAccountKey key: String, preview: UIView) {
        guard model.scene === preview else { return }
        model.avatars[key] = avatar
    }

    @objc(setShowsReturnToLauncher:)
    func setShowsReturnToLauncher(_ showsReturn: Bool) {
        if model.showsReturnToLauncher != showsReturn {
            model.showsReturnToLauncher = showsReturn
        }
    }
}

@objc(NCLRAccountSheetController)
final class NCLRAccountSheetController: UIViewController {
    private let model = AccountSheetModel()
    private let palette: NCLRAccountPalette
    private let handler: (String, NSDictionary) -> Void

    @objc(initWithPalette:actionHandler:)
    init(palette: NCLRAccountPalette, actionHandler: @escaping (String, NSDictionary) -> Void) {
        self.palette = palette
        handler = actionHandler
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("Use the account sheet initializer") }

    override func viewDidLoad() {
        super.viewDidLoad()
        if #unavailable(iOS 16) {
            UITableView.appearance(whenContainedInInstancesOf: [NCLRAccountSheetController.self])
                .backgroundColor = palette.canvasColor
        }
        hostAccountContent(AccountSheetView(model: model, palette: palette, send: handler), canvas: palette.canvasColor)
    }

    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .bottom }

    @objc(showPage:values:)
    func show(page: String, values: NSDictionary) {
        guard let page = AccountSheetPage(rawValue: page) else { return }
        model.show(page, values: (values as? [String: Any]) ?? [:])
    }

    @objc(showMessage:error:)
    func show(message: String?, error: Bool) {
        model.error = error
        model.message = message
    }

    @objc(showProgress:status:)
    func show(progress: Double, status: String?) {
        model.progress = progress
        model.progressText = status
        if status != nil && model.pages.last == .community { model.password = "" }
    }
}

private extension UIViewController {
    func hostAccountContent<Content: View>(_ content: Content, canvas: UIColor) {
        view.backgroundColor = canvas
        let host = UIHostingController(rootView: content)
        addChild(host)
        host.view.backgroundColor = canvas
        host.view.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(host.view)
        NSLayoutConstraint.activate([
            host.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            host.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            host.view.topAnchor.constraint(equalTo: view.topAnchor),
            host.view.bottomAnchor.constraint(equalTo: view.bottomAnchor)
        ])
        host.didMove(toParent: self)
    }
}

private struct AccountWardrobeEntry: Identifiable {
    let id: String
    let name: String
    let kind: String
    let status: String
    let inUse: Bool
    let type: String
    let selected: Bool

    init?(_ account: [String: Any]) {
        guard let key = account["key"] as? String, let name = account["name"] as? String,
              let kind = account["kind"] as? String, let status = account["status"] as? String,
              let type = account["type"] as? String else { return nil }
        id = key
        self.name = name
        self.kind = kind
        self.status = status
        self.type = type
        inUse = account["inUse"] as? Bool ?? false
        selected = account["selected"] as? Bool ?? false
    }
}

private final class AccountWardrobeModel: ObservableObject {
    @Published var accounts: [AccountWardrobeEntry] = []
    @Published var avatars: [String: UIImage] = [:]
    @Published var showsReturnToLauncher = false
    var scene = UIView()
    var gameHome = ""
    var resourceHome: String?
    var gameVersion = "26.3"
}

private struct MicrosoftMark: View {
    var body: some View {
        VStack(spacing: 1) {
            HStack(spacing: 1) {
                Color(red: 0.95, green: 0.31, blue: 0.13)
                Color(red: 0.50, green: 0.73, blue: 0)
            }
            HStack(spacing: 1) {
                Color(red: 0, green: 0.64, blue: 0.94)
                Color(red: 1, green: 0.73, blue: 0)
            }
        }.frame(width: 16, height: 16).accessibilityHidden(true)
    }
}

private struct AccountWardrobeView: View {
    @ObservedObject var model: AccountWardrobeModel
    let palette: NCLRAccountPalette
    let send: (String, NSDictionary) -> Void
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var switching = false

    private var current: AccountWardrobeEntry? { model.accounts.first(where: \.selected) }

    var body: some View {
        NCLRAccountNavigation(gameHome: model.gameHome, resourceHome: model.resourceHome,
                              version: model.gameVersion, palette: palette) { open in
            GeometryReader { proxy in
                let compact = proxy.size.width < 512 || typeSize >= .xxLarge
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        HStack {
                            if model.showsReturnToLauncher {
                                Button { send("returnToLauncher", [:]) } label: {
                                    Image(systemName: "chevron.left").frame(width: 38, height: 44)
                                }.accessibilityLabel("返回")
                            }
                            Text("账号管理").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                            Spacer()
                            NavigationLink { choices(adding: true) } label: {
                                Label("添加账号", systemImage: "person.badge.plus")
                                    .font(.subheadline.weight(.semibold)).foregroundStyle(palette.accent)
                                    .frame(minHeight: 44)
                            }.accessibilityIdentifier(current == nil ? "nclr.accounts.add.first" : "nclr.accounts.add")
                        }.frame(minHeight: 64).padding(.horizontal, 3)
                        if compact {
                            VStack(spacing: 0) {
                                scene.frame(height: 148)
                                identity
                            }.background(palette.surface).clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
                        } else {
                            HStack(spacing: 0) {
                                scene.frame(width: min(300, (proxy.size.width - 32) * 0.355))
                                    .mask(LinearGradient(stops: [.init(color: .black, location: 0.79),
                                        .init(color: .clear, location: 1)], startPoint: .leading, endPoint: .trailing))
                                identity
                            }.frame(minHeight: 194).background(palette.surface)
                                .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
                        }
                        CommunityAccountRow(palette: palette, open: open)
                    }
                    .padding(.horizontal, 16).padding(.bottom, 10)
                    .frame(maxWidth: 860)
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(.plain)
                .foregroundStyle(palette.foreground)
                .background(palette.canvas.ignoresSafeArea())
                .accessibilityIdentifier("nclr.accounts.wardrobe")
                .navigationBarHidden(true)
                .background {
                    NavigationLink(isActive: $switching) { choices(adding: false) } label: { EmptyView() }
                }
            }
        }
        .onChange(of: current?.id) { _ in switching = false }
    }

    private var scene: some View {
        AccountPlayerPreview(view: model.scene)
            .id(ObjectIdentifier(model.scene))
    }

    private var identity: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                if current == nil || current?.type == "msa" { MicrosoftMark() }
                else { Image(systemName: current?.type == "offline" ? "person.crop.square" : "network") }
                Text(current?.type == "msa" ? "Microsoft 正版账号" : (current?.kind ?? "Microsoft 正版账号"))
                    .font(.subheadline.weight(.semibold)).lineLimit(2)
                Spacer(minLength: 4)
                if let current {
                    Button { send("settings", ["key": current.id]) } label: {
                        Image(systemName: "ellipsis").font(.headline).foregroundStyle(palette.secondary)
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }
                    .accessibilityLabel("账号设置").accessibilityIdentifier("nclr.accounts.settings." + current.name)
                }
            }.frame(minHeight: 34)
            Spacer(minLength: 6)
            if let current {
                HStack(spacing: 10) {
                    Text(current.name).font(.system(.largeTitle, design: .rounded).bold())
                        .lineLimit(1).minimumScaleFactor(0.57)
                    if current.inUse {
                        HStack(spacing: 4) { Image(systemName: "checkmark.circle.fill"); Text("使用中") }
                            .communityBadge(palette.accent)
                    } else {
                        Button(current.status) { send("use", ["key": current.id]) }.foregroundStyle(palette.accent)
                    }
                }
                Text(current.type == "msa" ? "Minecraft: Java Edition" : current.kind)
                    .font(.subheadline).foregroundStyle(palette.secondary).lineLimit(2).padding(.top, 2)
                Spacer(minLength: 15)
                HStack(spacing: 10) {
                    Button { send("settings", ["key": current.id]) } label: {
                        Label(current.type == "yggdrasil" ? "账号设置" : "皮肤与披风",
                              systemImage: current.type == "yggdrasil" ? "gearshape" : "tshirt")
                            .communityButton(palette, prominent: true)
                    }.accessibilityIdentifier("nclr.accounts.skin")
                    Button { switching = true } label: {
                        Label("切换账号", systemImage: "arrow.left.arrow.right").communityButton(palette)
                    }.accessibilityIdentifier("nclr.accounts.switch")
                }.lineLimit(1).minimumScaleFactor(0.8)
            } else {
                Text("登录游戏账号").font(.title2.bold())
                Text("使用拥有 Minecraft Java 版的微软账号。")
                    .font(.footnote).foregroundStyle(palette.secondary).padding(.top, 5)
                Spacer(minLength: 14)
                Button { send("microsoft", [:]) } label: {
                    HStack { MicrosoftMark(); Text("使用 Microsoft 登录") }.communityButton(palette, prominent: true)
                }.accessibilityIdentifier("nclr.account.method.microsoft")
            }
        }.padding(.top, 8).padding(.bottom, 18).padding(.leading, 14).padding(.trailing, 16)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func choices(adding: Bool) -> some View {
        List {
            if !adding {
                Section {
                    ForEach(model.accounts) { entry in
                        HStack(spacing: 12) {
                            if let avatar = model.avatars[entry.id] {
                                Image(uiImage: avatar).resizable().interpolation(.none).frame(width: 42, height: 42)
                            } else { Image(systemName: "person.crop.square").font(.title) }
                            VStack(alignment: .leading, spacing: 4) {
                                Text(entry.name).font(.headline)
                                Text(entry.kind).font(.footnote).foregroundStyle(palette.secondary)
                            }
                            Spacer()
                            if entry.inUse {
                                Label("使用中", systemImage: "checkmark.circle.fill")
                                    .font(.subheadline).foregroundStyle(palette.accent)
                            } else {
                                Button(entry.status) { send("use", ["key": entry.id]); switching = false }
                                    .frame(minHeight: 44).foregroundStyle(palette.accent)
                            }
                            Button { send("settings", ["key": entry.id]) } label: {
                                Image(systemName: "gearshape").frame(width: 44, height: 44)
                            }.accessibilityLabel("\(entry.name)的账号设置")
                        }.buttonStyle(.borderless).listRowBackground(palette.surface)
                    }
                }
            }
            Section("添加游戏账号") {
                method("Microsoft 正版登录", "microsoft", "person")
                method("第三方登录", "community", "globe")
                method("离线登录", "offline", "person.crop.square")
            }
        }
        .nclrLauncherScrollBackground().background(palette.canvas.ignoresSafeArea())
        .navigationTitle(adding ? "添加游戏账号" : "切换游戏账号")
        .navigationBarTitleDisplayMode(.inline).navigationBarHidden(false)
    }

    private func method(_ title: String, _ action: String, _ symbol: String) -> some View {
        Button { send(action, [:]) } label: {
            HStack(spacing: 14) {
                if action == "microsoft" { MicrosoftMark() } else { Image(systemName: symbol) }
                Text(title).fontWeight(action == "microsoft" ? .semibold : .regular)
                Spacer()
                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(palette.secondary)
            }.frame(minHeight: 42).foregroundStyle(palette.foreground)
        }.listRowBackground(palette.surface).accessibilityIdentifier("nclr.account.method." + action)
    }
}

private enum AccountSheetPage: String {
    case settings, offline, community, microsoft, required, roles
}

private final class AccountSheetModel: ObservableObject {
    @Published private(set) var pages: [AccountSheetPage] = []
    @Published private(set) var values: [AccountSheetPage: [String: Any]] = [:]
    @Published var message: String?
    @Published var error = false
    @Published var progress = 0.0
    @Published var progressText: String?
    @Published var player = ""
    @Published var api = ""
    @Published var user = ""
    @Published var password = ""
    @Published var confirmingRemoval = false

    var busy: Bool { progressText != nil }

    func show(_ page: AccountSheetPage, values nextValues: [String: Any]) {
        let previous = pages.last
        values[page] = nextValues
        guard previous != page else { return }

        message = nil
        if previous == .community { password = "" }
        if !pages.contains(page), nextValues["offline"] as? Bool == true {
            player = nextValues["title"] as? String ?? ""
        }
        if page == .community {
            let address = nextValues["api"] as? String ?? ""
            if previous != .required || !address.isEmpty { api = address }
            if previous != .required && previous != .roles { user = "" }
            password = ""
        }
        if let index = pages.firstIndex(of: page) {
            pages = Array(pages.prefix(through: index))
        } else if previous == .required {
            pages = Array(pages.dropLast()) + [page]
        } else {
            pages.append(page)
        }
    }

    func pop(to count: Int) -> AccountSheetPage? {
        guard !busy, count > 0, count < pages.count else { return nil }
        password = ""
        message = nil
        pages = Array(pages.prefix(count))
        return pages.last
    }

    func text(_ key: String, on page: AccountSheetPage) -> String { values[page]?[key] as? String ?? "" }
    func flag(_ key: String, on page: AccountSheetPage) -> Bool { values[page]?[key] as? Bool ?? false }
}

private struct AccountSheetView: View {
    @ObservedObject var model: AccountSheetModel
    let palette: NCLRAccountPalette
    let send: (String, NSDictionary) -> Void

    var body: some View {
        Group {
            if let root = model.pages.first {
                if #available(iOS 16, *) {
                    NavigationStack(path: path) {
                        page(root, isRoot: true)
                            .navigationDestination(for: AccountSheetPage.self) { destination in
                                page(destination, isRoot: false)
                            }
                    }
                } else {
                    NavigationView {
                        LegacyAccountDestination(model: model, depth: 0, content: page, pop: pop)
                    }
                    .navigationViewStyle(.stack)
                }
            }
        }
        .tint(palette.foreground)
    }

    private var path: Binding<[AccountSheetPage]> {
        Binding(
            get: { Array(model.pages.dropFirst()) },
            set: { next in
                guard model.pages.dropFirst().starts(with: next) else { return }
                pop(next.count + 1)
            }
        )
    }

    private func pop(_ count: Int) {
        if let page = model.pop(to: count) { send("returned", ["page": page.rawValue]) }
    }

    private func page(_ page: AccountSheetPage, isRoot: Bool) -> AccountSheetContent {
        AccountSheetContent(model: model, page: page, isRoot: isRoot, palette: palette, send: send)
    }
}

private struct LegacyAccountDestination: View {
    @ObservedObject var model: AccountSheetModel
    let depth: Int
    let content: (AccountSheetPage, Bool) -> AccountSheetContent
    let pop: (Int) -> Void

    var body: some View {
        if model.pages.indices.contains(depth) {
            content(model.pages[depth], depth == 0)
                .background {
                    NavigationLink(isActive: Binding(
                        get: { model.pages.indices.contains(depth + 1) },
                        set: { if !$0 { pop(depth + 1) } }
                    )) {
                        AnyView(LegacyAccountDestination(model: model, depth: depth + 1, content: content, pop: pop))
                    } label: {
                        EmptyView()
                    }
                }
        }
    }
}

private struct AccountSheetContent: View {
    @ObservedObject var model: AccountSheetModel
    @State private var confirmingOfflineCreation = false
    let page: AccountSheetPage
    let isRoot: Bool
    let palette: NCLRAccountPalette
    let send: (String, NSDictionary) -> Void

    var body: some View {
        Group {
            switch page {
            case .settings:
                appearanceForm
                    .alert("移除账号？", isPresented: $model.confirmingRemoval) {
                        Button("移除账号", role: .destructive) { send("removeConfirmed", [:]) }
                        Button("取消", role: .cancel) {}
                    } message: {
                        Text(text("title"))
                    }
            case .offline:
                appearanceForm
                    .alert("离线账户可用于单人游戏和允许离线账号的联机房间。联机仍需登录 NCLR 社区。", isPresented: $confirmingOfflineCreation) {
                        Button("取消", role: .cancel) {}
                        Button("确认") { send("create", ["player": model.player]) }
                    }
            case .community:
                accountForm {
                    feedback
                    Section {
                        TextField("认证地址", text: $model.api,
                                  prompt: Text("https://社区域名/api/yggdrasil").foregroundColor(palette.secondary))
                            .keyboardType(.URL)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .listRowBackground(palette.surface)
                        TextField("账号或邮箱", text: $model.user)
                            .textContentType(.username)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .listRowBackground(palette.surface)
                        SecureField("密码", text: $model.password)
                            .textContentType(.password)
                            .accessibilityIdentifier("nclr.account.community.password")
                            .listRowBackground(palette.surface)
                    }
                }
            case .microsoft, .required:
                accountForm {
                    feedback
                    Text(page == .required ? text("detail") : "使用拥有 Minecraft: Java Edition 的 Microsoft 账号继续。")
                        .foregroundStyle(palette.foreground)
                        .listRowBackground(palette.surface)
                }
            case .roles:
                List {
                    feedback
                    ForEach(Array((model.values[page]?["roles"] as? [String] ?? []).enumerated()), id: \.offset) { role in
                        Button(role.element) { send("role", ["index": role.offset]) }
                            .listRowBackground(palette.surface)
                    }
                }
                .nclrLauncherScrollBackground()
            }
        }
        .background { palette.canvas.ignoresSafeArea() }
        .disabled(model.busy)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .navigationBarBackButtonHidden(model.busy)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                if isRoot {
                    Group {
                        if #available(iOS 26, *) {
                            Button(role: .close) { send("close", [:]) }
                        } else {
                            Button("关闭", role: .cancel) { send("close", [:]) }
                        }
                    }
                    .accessibilityIdentifier("nclr.account.sheet.close")
                    .disabled(model.busy)
                }
            }
            ToolbarItem(placement: .confirmationAction) {
                if let confirmation {
                    Group {
                        if #available(iOS 26, *) {
                            Button(confirmation.title, role: .confirm, action: confirmation.action)
                        } else {
                            Button(confirmation.title, action: confirmation.action)
                        }
                    }
                    .tint(palette.accent)
                    .disabled(model.busy)
                }
            }
        }
    }

    private var title: String {
        switch page {
        case .settings: return flag("offline") ? "编辑离线账号" : text("title")
        case .offline: return "创建离线账号"
        case .community: return "第三方登录"
        case .microsoft: return "Microsoft 正版登录"
        case .required: return "先登录正版账号"
        case .roles: return "选择游戏角色"
        }
    }

    private var confirmation: (title: String, action: () -> Void)? {
        switch page {
        case .offline: return ("创建并使用", { confirmingOfflineCreation = true })
        case .community: return ("登录并使用", {
            send("communityStart", ["api": model.api, "user": model.user, "password": model.password])
        })
        case .microsoft: return ("继续登录", { send("microsoftStart", [:]) })
        case .required: return ("去登录", { send("microsoftStart", [:]) })
        case .settings:
            guard flag("canEdit") else { return nil }
            if flag("offline") { return ("保存修改", { send("saveOffline", ["player": model.player]) }) }
            if flag("premium") && flag("changed") { return ("应用皮肤", { send("applySkin", [:]) }) }
            return nil
        case .roles: return nil
        }
    }

    @ViewBuilder private var feedback: some View {
        if model.progressText != nil || model.message != nil {
            Section {
                if let status = model.progressText {
                    ProgressView(value: model.progress) { Text(status) }
                        .tint(palette.accent)
                        .accessibilityIdentifier("nclr.account.progress")
                        .listRowBackground(palette.surface)
                }
                if let message = model.message {
                    Label(message, systemImage: model.error ? "exclamationmark.circle" : "checkmark.circle")
                        .foregroundStyle(model.error ? Color.red : palette.foreground)
                        .listRowBackground(palette.surface)
                }
            }
        }
    }

    @ViewBuilder private var appearanceForm: some View {
        if let preview = model.values[page]?["preview"] as? UIView {
            GeometryReader { proxy in
                let width = max(0, proxy.size.width - 32)
                let height = max(0, proxy.size.height - 20)
                // The keyboard changes the available height. Keep the same text field
                // and column widths while the editor scrolls above it.
                let sceneWidth = min(width * 0.41, 312)
                if width >= 480 {
                    HStack(spacing: 16) {
                        scene(preview, width: sceneWidth, height: min(height, sceneWidth * 1.55))
                        ScrollView { editorControls }
                            .frame(maxWidth: .infinity, maxHeight: height)
                    }
                    .frame(width: width, height: height)
                    .padding(.horizontal, 16).padding(.vertical, 10)
                } else {
                    ScrollView {
                        VStack(spacing: 14) {
                            scene(preview, width: min(width, 312), height: min(width, 312) / 1.2)
                            editorControls
                        }
                        .padding(16)
                    }
                }
            }
        } else {
            accountForm {
                feedback
                Section {
                    Text("皮肤和披风由该社区认证服务管理。")
                        .foregroundStyle(palette.secondary)
                        .listRowBackground(palette.surface)
                }
                Section(text("detail")) {
                    accountActions
                }
                .listRowBackground(palette.surface)
            }
        }
    }

    private func accountForm<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        Form(content: content).nclrLauncherScrollBackground()
    }

    private func scene(_ view: UIView, width: CGFloat, height: CGFloat) -> some View {
        AccountPlayerPreview(view: view)
            .frame(width: width, height: height)
            .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
            .overlay(alignment: .bottom) {
                Label("拖动旋转", systemImage: "rotate.3d")
                    .font(.caption2.weight(.medium)).foregroundStyle(.white)
                    .padding(.horizontal, 10).padding(.vertical, 5)
                    .background(Color.black.opacity(0.42), in: Capsule())
                    .padding(.bottom, 6).allowsHitTesting(false)
            }
    }

    private var editorControls: some View {
        VStack(alignment: .leading, spacing: 10) {
            feedback
            VStack(spacing: 0) {
                HStack(spacing: 10) {
                    Image(systemName: "person").frame(width: 20)
                    if flag("premium") {
                        Text(text("title")).lineLimit(1)
                        Spacer()
                        Text("Microsoft").font(.caption).foregroundStyle(palette.secondary)
                    } else {
                        TextField("游戏昵称", text: $model.player,
                                  prompt: Text("昵称（1–16 位）").foregroundColor(palette.secondary))
                            .keyboardType(.asciiCapable)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .accessibilityLabel("游戏昵称")
                    }
                }
                .frame(minHeight: 46)
                Divider()
                texture("皮肤", icon: "tshirt", key: "skin", pick: "pickSkin",
                        clear: flag("offline") && flag("hasSkin") ? "clearSkin" : nil)
                Divider()
                HStack {
                    Text("手臂模型").font(.subheadline)
                    Spacer(minLength: 4)
                    Picker("手臂模型", selection: Binding(
                        get: { flag("slim") },
                        set: { send("model", ["slim": $0]) }
                    )) {
                        Text("经典").tag(false)
                        Text("纤细").tag(true)
                    }
                    .pickerStyle(.segmented)
                    .frame(maxWidth: 190)
                    .disabled(!flag("canEditModel"))
                }
                .frame(minHeight: 46)
                Divider()
                if flag("premium") {
                    HStack {
                        Label("披风", systemImage: "rectangle.portrait")
                        Spacer()
                        Text(flag("hasCape") ? "已佩戴 · 由正版账号管理" : "由正版账号管理")
                            .font(.caption).foregroundStyle(palette.secondary)
                    }
                    .frame(minHeight: 46)
                } else {
                    texture("披风", icon: "rectangle.portrait", key: "cape", pick: "pickCape",
                            clear: flag("hasCape") ? "clearCape" : nil)
                }
            }
            .padding(.horizontal, 14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
            .disabled(!flag("canEdit"))
            if !flag("canEdit") {
                Text(flag("premium") ? "请重新登录后修改皮肤。" : "请先登录正版账号后再编辑。")
                    .font(.caption).foregroundStyle(palette.secondary)
            } else if !flag("canEditModel") {
                Text("导入 64×64 PNG 皮肤后可选择纤细手臂。")
                    .font(.caption).foregroundStyle(palette.secondary)
            }
            if page == .settings {
                HStack(spacing: 16) { accountActions }
                    .font(.subheadline)
                    .frame(maxWidth: .infinity, minHeight: 44)
            }
        }
        .foregroundStyle(palette.foreground)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private var accountActions: some View {
        if !flag("offline") {
            Button { send("relogin", [:]) } label: {
                Label("重新登录", systemImage: "arrow.clockwise")
            }
        }
        Button(role: .destructive) { model.confirmingRemoval = true } label: {
            Label("移除账号", systemImage: "trash").foregroundStyle(.red)
        }
    }

    private func texture(_ name: String, icon: String, key: String, pick: String, clear: String?) -> some View {
        HStack(spacing: 6) {
            Button { send(pick, [:]) } label: {
                HStack(spacing: 10) {
                    Image(systemName: icon).frame(width: 20)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(name).font(.subheadline)
                        Text(text(key)).font(.caption).foregroundStyle(palette.secondary)
                            .lineLimit(1).truncationMode(.middle)
                    }
                    Spacer(minLength: 2)
                    Text("导入 PNG").font(.subheadline.weight(.medium)).fixedSize()
                }
                .frame(minHeight: 54)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("导入\(name) PNG，当前：\(text(key))")
            if let clear {
                Button { send(clear, [:]) } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(palette.secondary)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .accessibilityLabel("清除\(name)")
            }
        }
    }

    private func text(_ key: String) -> String { model.text(key, on: page) }
    private func flag(_ key: String) -> Bool { model.flag(key, on: page) }
}

private struct AccountPlayerPreview: UIViewRepresentable {
    let view: UIView

    func makeUIView(context: Context) -> UIView {
        let container = UIView()
        updateUIView(container, context: context)
        return container
    }

    func updateUIView(_ container: UIView, context: Context) {
        guard view.superview !== container else { return }
        container.subviews.forEach { $0.removeFromSuperview() }
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.frame = container.bounds
        container.addSubview(view)
    }
}
