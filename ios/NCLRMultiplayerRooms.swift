import Combine
import Foundation
import SwiftUI
import UIKit

struct RoomRequiredMod: Hashable {
    let id: String
    let version: String
    let side: String

    init?(_ raw: CommunityJSON) {
        guard let id = raw["id"] as? String, !id.isEmpty, id.utf8.count <= 64,
              let version = raw["version"] as? String, !version.isEmpty, version.utf8.count <= 64,
              let side = raw["side"] as? String, side == "both" || side == "server" else { return nil }
        self.id = id
        self.version = version
        self.side = side
    }

    var sideTitle: String { side == "both" ? "双端" : "服务端" }
}

struct CommunityRoom: Identifiable, Equatable {
    let id: String
    let hostUsername: String
    let hostName: String
    let gameVersion: String?
    let status: String
    let passwordProtected: Bool
    let capacity: Int
    let memberCount: Int
    let requiredMods: [RoomRequiredMod]
    let isHost: Bool
    let joined: Bool
    let expiresAt: Int

    init?(_ raw: CommunityJSON) {
        guard let id = raw["id"] as? String, id.utf8.count == 8,
              id.utf8.allSatisfy({ (48...57).contains($0) }),
              let host = raw["host"] as? CommunityJSON,
              let username = host["username"] as? String,
              let status = raw["status"] as? String,
              ["starting", "open"].contains(status),
              let capacity = raw["capacity"] as? Int,
              let memberCount = raw["memberCount"] as? Int else { return nil }
        self.id = id
        hostUsername = username
        hostName = host["displayName"] as? String ?? username
        gameVersion = raw["gameVersion"] as? String
        self.status = status
        passwordProtected = (raw["passwordProtected"] as? NSNumber)?.boolValue == true
        self.capacity = capacity
        self.memberCount = memberCount
        requiredMods = (raw["requiredMods"] as? [CommunityJSON] ?? []).compactMap(RoomRequiredMod.init)
        isHost = (raw["isHost"] as? NSNumber)?.boolValue == true
        joined = (raw["joined"] as? NSNumber)?.boolValue == true
        expiresAt = raw["expiresAt"] as? Int ?? 0
    }

    var statusTitle: String { status == "open" ? "可加入" : "等待房主启动" }
}

struct RoomActiveContext: Equatable {
    let role: String
    let roomID: String
    let accountOwner: String
    let world: String?
    let hostName: String?
    let code: String?
    let instanceID: String
    let instanceHome: String
    let gameVersion: String?

    init?(_ raw: [String: Any]?) {
        guard let raw, let role = raw["role"] as? String,
              ["host", "guest"].contains(role),
              let roomID = raw["roomID"] as? String, roomID.utf8.count == 8 else { return nil }
        self.role = role
        self.roomID = roomID
        accountOwner = raw["accountOwner"] as? String ?? ""
        world = raw["world"] as? String
        hostName = raw["host_name"] as? String
        code = raw["code"] as? String
        instanceID = raw["instanceID"] as? String ?? ""
        instanceHome = raw["instanceHome"] as? String ?? ""
        gameVersion = raw["gameVersion"] as? String
    }
}

struct RoomLocalMod {
    let id: String
    let name: String
    let version: String
    let side: String
    let enabled: Bool
    let versionMismatch: Bool
    let loadFailure: String
}

struct RoomLocalSnapshot {
    let gameHome: String
    let instanceID: String
    let instanceName: String
    let gameVersion: String
    let mods: [RoomLocalMod]
}

enum RoomModCheckKind: String {
    case ready, missing, disabled, version, side, loadFailed, unverified, extraBoth
    var blocking: Bool { self != .ready }
}

struct RoomModCheck: Identifiable {
    let id: String
    let modID: String
    let kind: RoomModCheckKind
    let title: String
    let detail: String
    var blocking: Bool { kind.blocking }
}

struct RoomLocalError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

struct RoomLocalWorld: Identifiable, Equatable {
    let id: String
    let name: String

    static func load(gameHome: String) -> [RoomLocalWorld] {
        let saves = URL(fileURLWithPath: gameHome, isDirectory: true).appendingPathComponent("saves", isDirectory: true)
        let keys: [URLResourceKey] = [.isDirectoryKey, .isSymbolicLinkKey]
        guard let urls = try? FileManager.default.contentsOfDirectory(
            at: saves, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles]) else { return [] }
        return urls.compactMap { url in
            guard let values = try? url.resourceValues(forKeys: Set(keys)),
                  values.isDirectory == true else { return nil }
            let folder = url.lastPathComponent
            guard !folder.hasPrefix("."), !folder.contains(".."), !folder.contains("/") else { return nil }
            let level = (try? String(contentsOf: url.appendingPathComponent("levelname.txt"), encoding: .utf8))?
                .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return RoomLocalWorld(id: folder, name: level.isEmpty ? folder : level)
        }.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
}

extension RoomLocalSnapshot {
    static func check(required: [RoomRequiredMod], local: [RoomLocalMod]) -> [RoomModCheck] {
        var checks: [RoomModCheck] = []
        var requiredIDs = Set<String>()
        for want in required {
            requiredIDs.insert(want.id)
            var best: RoomLocalMod?
            var bestScore = -1
            for candidate in local where candidate.id == want.id {
                let sideOK = want.side == "both" ? candidate.side == "both" : candidate.side != "client"
                let score = (candidate.enabled ? 8 : 0) + (sideOK ? 4 : 0) +
                    (!candidate.versionMismatch ? 2 : 0) + (candidate.loadFailure.isEmpty ? 1 : 0)
                if score > bestScore { best = candidate; bestScore = score }
            }
            guard let installed = best else {
                checks.append(RoomModCheck(id: "missing:\(want.id)", modID: want.id, kind: .missing,
                    title: "缺失", detail: "房主必需 \(want.version)；当前实例未安装该模组。"))
                continue
            }
            let sideOK = want.side == "both" ? installed.side == "both" : installed.side != "client"
            if !installed.enabled {
                checks.append(RoomModCheck(id: "disabled:\(want.id)", modID: want.id, kind: .disabled,
                    title: "未启用", detail: "已安装 \(installed.version)，请在“模组”分页启用后刷新。"))
            } else if installed.versionMismatch {
                checks.append(RoomModCheck(id: "unverified:\(want.id)", modID: want.id, kind: .unverified,
                    title: "无法验证", detail: "API 或 WASM 兼容性校验失败，请更新或重新导入该模组。"))
            } else if !installed.loadFailure.isEmpty {
                checks.append(RoomModCheck(id: "failed:\(want.id)", modID: want.id, kind: .loadFailed,
                    title: "加载失败", detail: installed.loadFailure))
            } else if installed.version.isEmpty || installed.version != want.version {
                checks.append(RoomModCheck(id: "version:\(want.id)", modID: want.id, kind: .version,
                    title: "版本不符", detail: "房主要求 \(want.version)，本地为 \(installed.version.isEmpty ? "未知" : installed.version)。"))
            } else if !sideOK {
                checks.append(RoomModCheck(id: "side:\(want.id)", modID: want.id, kind: .side,
                    title: "安装侧别不符", detail: "房主要求\(want.sideTitle)模组，本地为\(installed.side == "both" ? "双端" : installed.side == "server" ? "服务端" : "客户端")模组。"))
            } else {
                checks.append(RoomModCheck(id: "ready:\(want.id)", modID: want.id, kind: .ready,
                    title: "已就绪", detail: "\(installed.version) · \(want.sideTitle) · 已启用且加载验证通过"))
            }
        }
        for installed in local where installed.enabled && installed.side == "both" &&
            installed.loadFailure.isEmpty && !installed.versionMismatch && !requiredIDs.contains(installed.id) {
            checks.append(RoomModCheck(id: "extra:\(installed.id)", modID: installed.id, kind: .extraBoth,
                title: "额外双端模组", detail: "房主没有加载 \(installed.version)，请在“模组”分页禁用或移除。"))
        }
        return checks
    }
}

@MainActor
final class MultiplayerRoomsModel: ObservableObject {
    let snapshot: RoomLocalSnapshot
    let launchHandler: () -> Void
    @Published private(set) var rooms: [CommunityRoom] = []
    @Published private(set) var loading = false
    @Published private(set) var active: RoomActiveContext?
    @Published var error: String?
    @Published var notice: String?

    init(snapshot: RoomLocalSnapshot, launchHandler: @escaping () -> Void) {
        self.snapshot = snapshot
        self.launchHandler = launchHandler
        active = RoomActiveContext(NCLRRoomActiveContext())
    }

    var activeMatchesInstance: Bool {
        guard let active else { return false }
        return active.instanceID == snapshot.instanceID && active.instanceHome == snapshot.gameHome
    }

    func refreshActive() {
        active = RoomActiveContext(NCLRRoomActiveContext())
    }

    func activate(_ session: NCLRCommunitySession) async {
        refreshActive()
        if let current = active,
           session.user == nil || current.accountOwner != (session.user?.username ?? "") {
            NCLRRoomSessionReset()
            refreshActive()
        }
        guard session.user != nil else {
            rooms = []
            return
        }
        try? await session.syncProfile()
        await loadRooms(session)
    }

    func loadRooms(_ session: NCLRCommunitySession) async {
        guard session.user != nil, !loading else { return }
        loading = true
        error = nil
        defer { loading = false }
        do {
            let json = try await session.roomRequest("rooms")
            guard let rows = json["items"] as? [CommunityJSON] else { throw CommunityError.invalid }
            let parsed = rows.compactMap(CommunityRoom.init)
            guard parsed.count == rows.count else { throw CommunityError.invalid }
            rooms = parsed
            refreshActive()
        } catch {
            if session.user != nil { self.error = error.localizedDescription }
        }
    }

    func checks(for room: CommunityRoom) -> [RoomModCheck] {
        RoomLocalSnapshot.check(required: room.requiredMods, local: snapshot.mods)
    }

    func createRoom(world: String, password: String, session: NCLRCommunitySession) async throws -> CommunityRoom {
        guard session.user != nil else { throw RoomLocalError("请先登录社区账号。") }
        let requiredModCount = snapshot.mods.reduce(0) { $0 + ($1.side == "client" ? 0 : 1) }
        guard requiredModCount <= 1024 else {
            throw RoomLocalError("当前实例启用了超过 1024 个双端或服务端模组，无法创建联机房间。")
        }
        if let active, active.role == "host" {
            _ = try? await session.roomRequest("rooms/\(active.roomID)/close", method: "POST")
            NCLRRoomSessionReset()
            refreshActive()
        }
        var body: CommunityJSON = [:]
        if !password.isEmpty { body["password"] = password }
        if !snapshot.gameVersion.isEmpty { body["gameVersion"] = snapshot.gameVersion }
        let json = try await session.roomRequest("rooms", method: "POST", body: body)
        guard let rawRoom = json["room"] as? CommunityJSON, let room = CommunityRoom(rawRoom),
              let token = json["roomToken"] as? String, token.utf8.count == 43 else {
            throw CommunityError.invalid
        }
        guard NCLRRoomActivateHost(room.id, token, world, snapshot.instanceID,
                                   snapshot.gameHome, snapshot.gameVersion,
                                   session.user?.username ?? "") else {
            _ = try? await session.roomRequest("rooms/\(room.id)/close", method: "POST")
            throw RoomLocalError("无法保存房主房间上下文，请检查存档名称后重试。")
        }
        refreshActive()
        notice = "联机房间 #\(room.id) 已创建。请回到主页启动游戏，启动后成员才能加入。"
        await loadRooms(session)
        return room
    }

    func join(_ room: CommunityRoom, password: String, session: NCLRCommunitySession) async throws {
        guard session.user != nil else { throw RoomLocalError("请先登录社区账号。") }
        var body: CommunityJSON = [:]
        if !password.isEmpty { body["password"] = password }
        let json = try await session.roomRequest("rooms/\(room.id)/join", method: "POST", body: body)
        guard let code = json["code"] as? String, code.utf8.count == 6,
              code.utf8.allSatisfy({ (48...57).contains($0) }) else { throw CommunityError.invalid }
        let rawMods = json["requiredMods"] as? [CommunityJSON] ?? []
        let required = rawMods.compactMap(RoomRequiredMod.init)
        guard required.count == rawMods.count else { throw CommunityError.invalid }
        let requiredJSON: [[String: Any]] = required.map {
            ["id": $0.id, "version": $0.version, "side": $0.side]
        }
        guard NCLRRoomActivateGuest(room.id, code, room.hostName, snapshot.instanceID,
                                    snapshot.gameHome, snapshot.gameVersion,
                                    session.user?.username ?? "", requiredJSON) else {
            throw RoomLocalError("无法保存加入房间的本地上下文，请检查实例和模组后重试。")
        }
        refreshActive()
        let bypassed = (json["passwordBypassed"] as? NSNumber)?.boolValue == true
        notice = bypassed
            ? "超级管理员已免密加入联机房间 #\(room.id)。请回到主页启动游戏，在“多人游戏”中选择该房间。"
            : "已加入联机房间 #\(room.id)。请回到主页启动游戏，在“多人游戏”中选择该房间。"
        await loadRooms(session)
    }

    func closeRoom(_ id: String, session: NCLRCommunitySession) async {
        do {
            _ = try await session.roomRequest("rooms/\(id)/close", method: "POST")
            if active?.roomID == id { NCLRRoomSessionReset(); refreshActive() }
            notice = "联机房间 #\(id) 已关闭。"
            await loadRooms(session)
        } catch {
            self.error = error.localizedDescription
        }
    }

    func discardLocalRoom() {
        NCLRRoomSessionReset()
        refreshActive()
        notice = "已清除本机等待启动的房间状态。"
    }

    func goHome() {
        launchHandler()
    }
}

@MainActor
@objc(NCLRMultiplayerRoomsController)
final class NCLRMultiplayerRoomsController: UIViewController {
    private let model: MultiplayerRoomsModel
    private let palette: NCLRAccountPalette

    @objc(initWithGameHome:instanceID:instanceName:gameVersion:mods:launchHandler:palette:)
    init(gameHome: String, instanceID: String, instanceName: String, gameVersion: String,
         mods: [NSDictionary], launchHandler: @escaping () -> Void, palette: NCLRAccountPalette) {
        let local: [RoomLocalMod] = mods.compactMap { raw in
            guard let id = raw["id"] as? String, !id.isEmpty else { return nil }
            return RoomLocalMod(
                id: id,
                name: raw["name"] as? String ?? id,
                version: raw["version"] as? String ?? "",
                side: raw["side"] as? String ?? "client",
                enabled: (raw["enabled"] as? NSNumber)?.boolValue == true,
                versionMismatch: (raw["versionMismatch"] as? NSNumber)?.boolValue == true,
                loadFailure: raw["loadFailure"] as? String ?? "")
        }
        let snapshot = RoomLocalSnapshot(gameHome: gameHome, instanceID: instanceID,
                                         instanceName: instanceName, gameVersion: gameVersion, mods: local)
        model = MultiplayerRoomsModel(snapshot: snapshot, launchHandler: launchHandler)
        self.palette = palette
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("Use the multiplayer initializer") }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = palette.canvasColor
        let hosting = UIHostingController(rootView: NCLRMultiplayerRoomsView(model: model, palette: palette))
        hosting.view.backgroundColor = palette.canvasColor
        addChild(hosting)
        hosting.view.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(hosting.view)
        NSLayoutConstraint.activate([
            hosting.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            hosting.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            hosting.view.topAnchor.constraint(equalTo: view.topAnchor),
            hosting.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        hosting.didMove(toParent: self)
    }

    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .bottom }
}

private struct NCLRMultiplayerRoomsView: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject private var session = NCLRCommunitySession.shared
    let palette: NCLRAccountPalette
    @State private var showLogin = false
    @State private var showCreate = false
    @State private var joinTarget: CommunityRoom?
    @Environment(\.scenePhase) private var phase

    var body: some View {
        ZStack {
            palette.canvas.ignoresSafeArea()
            if session.user == nil {
                loginGate
            } else {
                roomList
            }
        }
        .tint(palette.accent)
        .foregroundStyle(palette.foreground)
        .sheet(isPresented: $showLogin) {
            CommunityLoginView(palette: palette)
        }
        .sheet(isPresented: $showCreate) {
            RoomCreateSheet(model: model, session: session, palette: palette)
        }
        .sheet(item: $joinTarget) { room in
            RoomJoinSheet(model: model, session: session, room: room, palette: palette)
        }
        .alert("联机", isPresented: Binding(get: { model.error != nil },
                                           set: { if !$0 { model.error = nil } })) {
            Button("好", role: .cancel) {}
        } message: { Text(model.error ?? "") }
        .task(id: session.generation) {
            await model.activate(session)
        }
        .onChange(of: phase) { newPhase in
            guard newPhase == .active, session.user != nil else { return }
            Task { await model.activate(session) }
        }
    }

    private var loginGate: some View {
        VStack(spacing: 18) {
            Image(systemName: "person.2.fill")
                .font(.system(size: 46, weight: .semibold))
                .foregroundStyle(palette.accent)
                .frame(width: 92, height: 92)
                .background(palette.accent.opacity(0.12), in: RoundedRectangle(cornerRadius: 27, style: .continuous))
            Text("登录社区账号后使用联机房间")
                .font(.title2.weight(.bold))
            Text("联机房间绑定 NCLR 社区账号。登录后才能查看房间、创建房间和加入房间；游戏账号不会被更改。")
                .font(.callout).foregroundStyle(palette.secondary)
                .multilineTextAlignment(.center).frame(maxWidth: 520)
            Button("登录 NCLR 社区") { showLogin = true }
                .communityButton(palette, prominent: true)
                .accessibilityIdentifier("nclr.multiplayer.login")
            if let message = session.authMessage {
                Text(message).font(.footnote).foregroundStyle(.orange)
            }
            if session.offline {
                Label("当前网络离线，登录后恢复连接才能加载房间。", systemImage: "wifi.slash")
                    .font(.footnote).foregroundStyle(palette.secondary)
            }
        }
        .padding(28).frame(maxWidth: 660).accessibilityIdentifier("nclr.multiplayer.gate")
    }

    private var roomList: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                header
                if let notice = model.notice {
                    noticeBanner(notice)
                }
                if let active = model.active {
                    activeCard(active)
                }
                if model.loading && model.rooms.isEmpty {
                    HStack(spacing: 10) {
                        ProgressView()
                        Text("正在加载联机房间…").foregroundStyle(palette.secondary)
                    }.frame(maxWidth: .infinity, minHeight: 120)
                } else if model.rooms.isEmpty {
                    emptyRooms
                } else {
                    ForEach(model.rooms) { room in
                        roomCard(room)
                    }
                }
                footer
            }
            .padding(.horizontal, 22).padding(.vertical, 18)
            .frame(maxWidth: 920).frame(maxWidth: .infinity)
        }
        .refreshable { await model.loadRooms(session) }
        .accessibilityIdentifier("nclr.multiplayer.rooms")
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 14) {
            VStack(alignment: .leading, spacing: 4) {
                Text("联机房间").font(.largeTitle.weight(.bold))
                Text("P2P 直连 · 房间号由系统生成 · 只显示 8 位数字 ID")
                    .font(.subheadline).foregroundStyle(palette.secondary)
            }
            Spacer(minLength: 8)
            VStack(alignment: .trailing, spacing: 2) {
                HStack(spacing: 6) {
                    Text(session.user?.name ?? "").font(.subheadline.weight(.semibold)).lineLimit(1)
                    if session.user?.isSuperadmin == true {
                        Label("超级管理员", systemImage: "checkmark.shield.fill")
                            .communityBadge(palette.accent)
                    }
                }
                Text("实例：\(model.snapshot.instanceName)")
                    .font(.footnote).foregroundStyle(palette.secondary).lineLimit(1)
            }
            Button {
                Task { await model.loadRooms(session) }
            } label: {
                Image(systemName: "arrow.clockwise").font(.headline)
                    .frame(width: 44, height: 44).background(palette.surface, in: Circle())
            }
            .disabled(model.loading).accessibilityLabel("刷新房间")
            Button {
                showCreate = true
            } label: {
                Label("创建房间", systemImage: "plus")
                    .communityButton(palette, prominent: true)
            }.accessibilityIdentifier("nclr.multiplayer.create")
        }
    }

    private func noticeBanner(_ text: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "info.circle.fill").foregroundStyle(palette.accent)
            Text(text).font(.subheadline)
            Spacer(minLength: 4)
            Button { model.notice = nil } label: {
                Image(systemName: "xmark").font(.caption.bold()).frame(width: 32, height: 32)
            }.accessibilityLabel("关闭提示")
        }
        .padding(14)
        .background(palette.accent.opacity(0.11), in: RoundedRectangle(cornerRadius: 15, style: .continuous))
    }

    private var emptyRooms: some View {
        VStack(spacing: 12) {
            Image(systemName: "person.2.slash").font(.system(size: 34)).foregroundStyle(palette.secondary)
            Text("现在没有可显示的联机房间").font(.headline)
            Text("可以创建房间并回到主页启动游戏；好友启动房间后会出现在这里。")
                .font(.subheadline).foregroundStyle(palette.secondary).multilineTextAlignment(.center)
        }
        .padding(28).frame(maxWidth: .infinity, minHeight: 190)
        .communityPanel(palette)
    }

    private var footer: some View {
        HStack {
            if session.offline {
                Label("离线，显示的是本次会话最后一次结果", systemImage: "wifi.slash")
                    .font(.footnote).foregroundStyle(.orange)
            } else {
                Label("房间仅在房主保持游戏运行且持续上报时有效，过期后自动关闭。", systemImage: "clock")
                    .font(.footnote).foregroundStyle(palette.secondary)
            }
            Spacer()
        }.padding(.top, 2)
    }

    @ViewBuilder
    private func activeCard(_ active: RoomActiveContext) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            if !model.activeMatchesInstance {
                Label("房间绑定的是另一个实例", systemImage: "exclamationmark.triangle.fill")
                    .font(.headline).foregroundStyle(.orange)
                Text("当前页面属于“\(model.snapshot.instanceName)”。请切回创建或加入房间时的实例再启动，或清除本机房间状态。")
                    .font(.subheadline).foregroundStyle(palette.secondary)
                Button("清除本机房间状态") { model.discardLocalRoom() }.buttonStyle(.bordered)
            } else if active.role == "host" {
                HStack {
                    Label("我的联机房间 #\(active.roomID)", systemImage: "house.fill")
                        .font(.headline).foregroundStyle(palette.accent)
                    Spacer()
                    Text("等待启动").communityBadge(.orange)
                }
                Text("存档：\(active.world ?? "未知") · 回到主页启动游戏后，先进入该世界并自动开启 P2P，再把房间号告诉成员。")
                    .font(.subheadline).foregroundStyle(palette.secondary)
                HStack(spacing: 10) {
                    Button {
                        model.goHome()
                    } label: {
                        Label("去主页启动游戏", systemImage: "play.fill")
                            .communityButton(palette, prominent: true)
                    }
                    Button("关闭房间") {
                        Task { await model.closeRoom(active.roomID, session: session) }
                    }.buttonStyle(.bordered)
                }
            } else {
                HStack {
                    Label("已加入联机房间 #\(active.roomID)", systemImage: "checkmark.circle.fill")
                        .font(.headline).foregroundStyle(.green)
                    Spacer()
                    if session.user?.isSuperadmin == true { Text("超级管理员").communityBadge(palette.accent) }
                }
                Text("房主：\(active.hostName ?? "房主")。回到主页启动游戏后，在游戏“多人游戏”列表中点击“联机房间 #\(active.roomID)”即可连接。")
                    .font(.subheadline).foregroundStyle(palette.secondary)
                HStack(spacing: 10) {
                    Button {
                        model.goHome()
                    } label: {
                        Label("去主页启动游戏", systemImage: "play.fill")
                            .communityButton(palette, prominent: true)
                    }
                    Button("退出等待") { model.discardLocalRoom() }.buttonStyle(.bordered)
                }
            }
        }
        .padding(16)
        .background(palette.accent.opacity(0.10), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous)
            .strokeBorder(palette.accent.opacity(0.35), lineWidth: 1))
        .accessibilityIdentifier("nclr.multiplayer.active")
    }

    private func roomCard(_ room: CommunityRoom) -> some View {
        let checks = model.checks(for: room)
        let blockers = checks.filter(\.blocking).count
        let activeHere = model.active?.roomID == room.id && model.activeMatchesInstance
        return VStack(alignment: .leading, spacing: 11) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text("联机房间 #\(room.id)")
                    .font(.title3.weight(.bold)).monospacedDigit()
                Text(room.statusTitle)
                    .communityBadge(room.status == "open" ? .green : .orange)
                if room.passwordProtected {
                    Label(session.user?.isSuperadmin == true && !room.isHost ? "免密进入" : "需要密码",
                          systemImage: session.user?.isSuperadmin == true && !room.isHost ? "checkmark.shield.fill" : "lock.fill")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(session.user?.isSuperadmin == true && !room.isHost ? palette.accent : palette.secondary)
                }
                Spacer(minLength: 8)
                Text("\(room.memberCount)/\(room.capacity) 人")
                    .font(.footnote.weight(.medium)).foregroundStyle(palette.secondary)
            }
            HStack(spacing: 10) {
                CommunityAvatar(name: room.hostName, url: nil, size: 38, palette: palette)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(room.hostName).font(.subheadline.weight(.semibold)).lineLimit(1)
                        Text("@\(room.hostUsername)").font(.footnote).foregroundStyle(palette.secondary).lineLimit(1)
                    }
                    Text("房主 · \(room.gameVersion.map { "游戏版本 \($0)" } ?? "游戏版本未指定")")
                        .font(.footnote).foregroundStyle(palette.secondary)
                }
                Spacer()
            }
            if room.requiredMods.isEmpty {
                Label("房主未要求额外服务端模组", systemImage: "shippingbox")
                    .font(.footnote).foregroundStyle(palette.secondary)
            } else {
                Label("房主必需模组 \(room.requiredMods.count) 项 · 本地\(blockers == 0 ? "全部通过" : "有 \(blockers) 项阻断")",
                      systemImage: blockers == 0 ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .font(.footnote.weight(.medium)).foregroundStyle(blockers == 0 ? .green : .orange)
            }
            HStack(spacing: 10) {
                if room.isHost {
                    Label(activeHere ? "已创建，等待你启动游戏" : "这是你创建的房间", systemImage: "person.crop.circle.badge.checkmark")
                        .font(.subheadline.weight(.medium)).foregroundStyle(palette.secondary)
                    Spacer()
                    if activeHere {
                        Button("去主页启动") { model.goHome() }
                            .communityButton(palette, prominent: true)
                    } else {
                        Button("关闭房间") {
                            Task { await model.closeRoom(room.id, session: session) }
                        }.buttonStyle(.bordered)
                    }
                } else if activeHere && model.active?.role == "guest" {
                    Label("已加入，等待启动游戏", systemImage: "checkmark.circle.fill")
                        .font(.subheadline.weight(.semibold)).foregroundStyle(.green)
                    Spacer()
                    Button("去主页启动") { model.goHome() }
                        .communityButton(palette, prominent: true)
                } else {
                    Text(room.status == "open" ? "房主已启动，可进入模组预检并加入。" : "房主启动游戏并上报六位码后才可加入。")
                        .font(.footnote).foregroundStyle(palette.secondary)
                    Spacer()
                    Button {
                        joinTarget = room
                    } label: {
                        Text(room.status == "open" ? "检查并加入" : "等待房主启动")
                            .communityButton(palette, prominent: room.status == "open")
                    }
                    .disabled(room.status != "open")
                    .accessibilityIdentifier("nclr.multiplayer.join.\(room.id)")
                }
            }
        }
        .padding(16)
        .communityPanel(palette)
        .accessibilityIdentifier("nclr.multiplayer.room.\(room.id)")
    }
}

private struct RoomCreateSheet: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject var session: NCLRCommunitySession
    let palette: NCLRAccountPalette
    @Environment(\.dismiss) private var dismiss
    @State private var worlds: [RoomLocalWorld] = []
    @State private var world: String?
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?
    @FocusState private var passwordFocused: Bool

    private var valid: Bool {
        world != nil && password.utf16.count <= 64 && !busy
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("取消") { dismiss() }.frame(minWidth: 54, minHeight: 44)
                Spacer()
                Text("创建联机房间").font(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                Button { Task { await create() } } label: {
                    if busy { ProgressView() } else { Text("创建").fontWeight(.semibold) }
                }.disabled(!valid).frame(minWidth: 54, minHeight: 44)
                    .accessibilityIdentifier("nclr.multiplayer.create.confirm")
            }.padding(.horizontal, 12).padding(.top, 6)
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    HStack(alignment: .top, spacing: 12) {
                        Image(systemName: "number.circle.fill").font(.title2).foregroundStyle(palette.accent)
                        VStack(alignment: .leading, spacing: 3) {
                            Text("房间号完全由服务器生成").font(.subheadline.weight(.semibold))
                            Text("房间没有自定义名称，界面只显示系统分配的 8 位数字 ID。请选择当前实例的本地存档作为联机房世界。")
                                .font(.footnote).foregroundStyle(palette.secondary)
                        }
                    }
                    .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.accent.opacity(0.10), in: RoundedRectangle(cornerRadius: 15, style: .continuous))

                    VStack(alignment: .leading, spacing: 8) {
                        Text("当前实例").font(.subheadline.weight(.semibold)).foregroundStyle(palette.secondary)
                        HStack {
                            Image(systemName: "square.stack.3d.up.fill").foregroundStyle(palette.accent)
                            Text(model.snapshot.instanceName).font(.headline)
                            Spacer()
                            Text("游戏 \(model.snapshot.gameVersion)").font(.footnote).foregroundStyle(palette.secondary)
                        }.padding(14).communityPanel(palette)
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        Text("选择要开放的本地世界").font(.subheadline.weight(.semibold)).foregroundStyle(palette.secondary)
                        if worlds.isEmpty {
                            VStack(spacing: 8) {
                                Image(systemName: "map").font(.title2).foregroundStyle(palette.secondary)
                                Text("当前实例没有本地存档").font(.headline)
                                Text("请先启动一次游戏并在单人游戏中创建世界，再回来创建联机房间。")
                                    .font(.footnote).foregroundStyle(palette.secondary).multilineTextAlignment(.center)
                            }.padding(22).frame(maxWidth: .infinity).communityPanel(palette)
                        } else {
                            VStack(spacing: 0) {
                                ForEach(Array(worlds.enumerated()), id: \.element.id) { index, item in
                                    Button {
                                        world = item.id
                                    } label: {
                                        HStack(spacing: 12) {
                                            Image(systemName: world == item.id ? "checkmark.circle.fill" : "circle")
                                                .foregroundStyle(world == item.id ? palette.accent : palette.secondary)
                                            VStack(alignment: .leading, spacing: 2) {
                                                Text(item.name).font(.subheadline.weight(.semibold)).lineLimit(1)
                                                if item.name != item.id {
                                                    Text("文件夹：\(item.id)").font(.caption).foregroundStyle(palette.secondary).lineLimit(1)
                                                }
                                            }
                                            Spacer()
                                        }.padding(.horizontal, 14).frame(minHeight: 52).contentShape(Rectangle())
                                    }.accessibilityIdentifier("nclr.multiplayer.world.\(item.id)")
                                    if index + 1 < worlds.count { Divider().padding(.leading, 42) }
                                }
                            }.communityPanel(palette)
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        Text("房间密码（可选）").font(.subheadline.weight(.semibold)).foregroundStyle(palette.secondary)
                        HStack(spacing: 10) {
                            Image(systemName: "lock").foregroundStyle(palette.secondary)
                            SecureField("留空表示不设密码，最多 64 个字符", text: $password)
                                .focused($passwordFocused).submitLabel(.done)
                                .onSubmit { if valid { Task { await create() } } }
                                .accessibilityIdentifier("nclr.multiplayer.password")
                        }.padding(.horizontal, 14).frame(minHeight: 50).communityPanel(palette)
                        if password.utf16.count > 64 {
                            Text("密码不能超过 64 个字符。").font(.footnote).foregroundStyle(.red)
                        }
                    }

                    if let active = model.active, active.role == "host" {
                        Label("创建新房间会先关闭当前等待启动的房间 #\(active.roomID)。", systemImage: "info.circle")
                            .font(.footnote).foregroundStyle(.orange)
                    }
                    if let error { Text(error).font(.footnote).foregroundStyle(.red) }
                    Text("创建后请回到主页启动游戏。房主进入所选存档并开始联机后，房间才会变为“可加入”；成员不需要在服务器上开服。")
                        .font(.footnote).foregroundStyle(palette.secondary)
                }.padding(.horizontal, 18).padding(.vertical, 16)
            }
        }
        .frame(maxWidth: 700).frame(maxWidth: .infinity)
        .background(palette.canvas.ignoresSafeArea())
        .tint(palette.accent)
        .onAppear {
            worlds = RoomLocalWorld.load(gameHome: model.snapshot.gameHome)
            if world == nil { world = worlds.first?.id }
        }
    }

    private func create() async {
        guard let world, valid else { return }
        busy = true
        error = nil
        defer { busy = false }
        do {
            _ = try await model.createRoom(world: world, password: password, session: session)
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}

private struct RoomJoinSheet: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject var session: NCLRCommunitySession
    let room: CommunityRoom
    let palette: NCLRAccountPalette
    @Environment(\.dismiss) private var dismiss
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?

    private var superadminBypass: Bool {
        room.passwordProtected && session.user?.isSuperadmin == true
    }
    private var needsPassword: Bool {
        room.passwordProtected && !superadminBypass && password.isEmpty
    }
    private var checks: [RoomModCheck] { model.checks(for: room) }
    private var blockers: Int { checks.filter(\.blocking).count }
    private var valid: Bool {
        room.status == "open" && !room.isHost && !needsPassword && blockers == 0 && !busy
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("取消") { dismiss() }.frame(minWidth: 54, minHeight: 44)
                Spacer()
                Text("加入联机房间 #\(room.id)").font(.headline).monospacedDigit()
                Spacer()
                Button { Task { await join() } } label: {
                    if busy { ProgressView() } else { Text("连接").fontWeight(.semibold) }
                }.disabled(!valid).frame(minWidth: 54, minHeight: 44)
                    .accessibilityIdentifier("nclr.multiplayer.join.confirm")
            }.padding(.horizontal, 12).padding(.top, 6)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 15) {
                    HStack(spacing: 12) {
                        CommunityAvatar(name: room.hostName, url: nil, size: 46, palette: palette)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("房主 \(room.hostName)").font(.headline)
                            Text("@\(room.hostUsername) · \(room.memberCount)/\(room.capacity) 人 · \(room.statusTitle)")
                                .font(.footnote).foregroundStyle(palette.secondary)
                        }
                        Spacer()
                        if room.passwordProtected {
                            Label(superadminBypass ? "免密进入" : "需要密码",
                                  systemImage: superadminBypass ? "checkmark.shield.fill" : "lock.fill")
                                .communityBadge(superadminBypass ? palette.accent : .orange)
                        }
                    }.padding(14).communityPanel(palette)

                    if superadminBypass {
                        Label("当前社区账号拥有 superadmin 角色。服务端会验证该权限并跳过房主密码，无需填写密码。", systemImage: "checkmark.shield.fill")
                            .font(.subheadline).foregroundStyle(palette.accent)
                            .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                            .background(palette.accent.opacity(0.11), in: RoundedRectangle(cornerRadius: 15, style: .continuous))
                            .accessibilityIdentifier("nclr.multiplayer.superadmin.bypass")
                    } else if room.passwordProtected {
                        VStack(alignment: .leading, spacing: 7) {
                            Text("房间密码").font(.subheadline.weight(.semibold)).foregroundStyle(palette.secondary)
                            HStack(spacing: 10) {
                                Image(systemName: "lock").foregroundStyle(palette.secondary)
                                SecureField("输入房主设置的密码", text: $password)
                                    .submitLabel(.go).onSubmit { if valid { Task { await join() } } }
                                    .accessibilityIdentifier("nclr.multiplayer.join.password")
                            }.padding(.horizontal, 14).frame(minHeight: 50).communityPanel(palette)
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text("房主模组预检").font(.title3.weight(.semibold))
                            Spacer()
                            if room.requiredMods.isEmpty {
                                Text("0 项必需").communityBadge(.green)
                            } else if blockers == 0 {
                                Text("全部通过").communityBadge(.green)
                            } else {
                                Text("\(blockers) 项阻断").communityBadge(.red)
                            }
                        }
                        Text("房主上报的 Side::Both 和 Side::Server 模组都必须在当前实例安装、启用、版本一致且加载成功；移动端无法验证兼容性的模组也会阻止连接。")
                            .font(.footnote).foregroundStyle(palette.secondary)
                        if checks.isEmpty {
                            Label("房主没有要求额外的双端或服务端模组，可以直接连接。", systemImage: "checkmark.circle.fill")
                                .font(.subheadline).foregroundStyle(.green)
                                .padding(14).frame(maxWidth: .infinity, alignment: .leading).communityPanel(palette)
                        } else {
                            VStack(spacing: 0) {
                                ForEach(Array(checks.enumerated()), id: \.element.id) { index, check in
                                    RoomModCheckRow(check: check, palette: palette)
                                    if index + 1 < checks.count { Divider().padding(.leading, 16) }
                                }
                            }.communityPanel(palette)
                                .accessibilityIdentifier("nclr.multiplayer.preflight")
                        }
                        if blockers > 0 {
                            Label("请先处理以上 \(blockers) 项。回到启动器“模组”分页调整后，重新打开本页面刷新预检；在修复前“连接”按钮保持禁用。", systemImage: "xmark.octagon.fill")
                                .font(.footnote.weight(.medium)).foregroundStyle(.red)
                        }
                    }
                    if let error { Text(error).font(.footnote).foregroundStyle(.red) }
                }.padding(.horizontal, 18).padding(.vertical, 16)
            }
        }
        .frame(maxWidth: 720).frame(maxWidth: .infinity)
        .background(palette.canvas.ignoresSafeArea())
        .tint(palette.accent)
    }

    private func join() async {
        guard valid else { return }
        busy = true
        error = nil
        defer { busy = false }
        do {
            try await model.join(room, password: password, session: session)
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}

private struct RoomModCheckRow: View {
    let check: RoomModCheck
    let palette: NCLRAccountPalette

    private var color: Color {
        switch check.kind {
        case .ready: return .green
        case .missing, .disabled, .version, .side, .extraBoth: return .orange
        case .loadFailed, .unverified: return .red
        }
    }

    private var symbol: String {
        switch check.kind {
        case .ready: return "checkmark.circle.fill"
        case .missing: return "shippingbox.fill"
        case .disabled: return "pause.circle.fill"
        case .version: return "arrow.triangle.2.circlepath.circle.fill"
        case .side: return "rectangle.2.swap"
        case .loadFailed: return "xmark.octagon.fill"
        case .unverified: return "questionmark.diamond.fill"
        case .extraBoth: return "plus.circle.fill"
        }
    }

    var body: some View {
        HStack(alignment: .top, spacing: 11) {
            Image(systemName: symbol).foregroundStyle(color).frame(width: 24)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 7) {
                    Text(check.modID).font(.subheadline.weight(.semibold)).lineLimit(1)
                    Text(check.title).communityBadge(color)
                }
                Text(check.detail).font(.footnote).foregroundStyle(palette.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }.padding(.horizontal, 14).padding(.vertical, 11)
    }
}
