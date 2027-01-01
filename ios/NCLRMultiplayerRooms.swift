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
    let hidden: Bool
    let capacity: Int
    let memberCount: Int
    let requiredMods: [RoomRequiredMod]
    let isHost: Bool
    let hasLobby: Bool
    let joined: Bool
    let expiresAt: Int

    init?(_ raw: CommunityJSON, unchangedMods: [RoomRequiredMod]? = nil) {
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
        if raw["requiredMods"] == nil, let unchangedMods {
            requiredMods = unchangedMods
        } else {
            guard let mods = raw["requiredMods"] as? [CommunityJSON], mods.count <= 1024 else { return nil }
            requiredMods = mods.compactMap(RoomRequiredMod.init)
            guard requiredMods.count == mods.count else { return nil }
        }
        hidden = (raw["hidden"] as? NSNumber)?.boolValue == true
        hasLobby = (raw["lobby"] as? NSNumber)?.boolValue == true
        isHost = (raw["isHost"] as? NSNumber)?.boolValue == true
        joined = (raw["joined"] as? NSNumber)?.boolValue == true
        expiresAt = raw["expiresAt"] as? Int ?? 0
    }

    var launchHostName: String {
        if hostName.isEmpty || hostName.utf8.count > 80 || hostName.rangeOfCharacter(from: .controlCharacters) != nil {
            return hostUsername
        }
        return hostName
    }

    var statusTitle: String { status == "open" ? "世界已开启" : hasLobby ? "大厅集结中" : "等待房主启动" }
}

struct RoomActiveContext: Equatable {
    let role: String
    let roomID: String
    let seat: String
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
        guard let seat = raw["seat"] as? String, seat.count == 32 else { return nil }
        self.seat = seat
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

private struct LobbyMember: Identifiable, Equatable {
    let id: String
    let username: String
    let name: String
    let avatar: URL?
    let host: Bool
    let ready: Bool

    init?(_ json: CommunityJSON) {
        guard let seat = json["seat"] as? String, seat.count == 32,
              let username = json["username"] as? String, let role = json["role"] as? String,
              let ready = json["ready"] as? Bool else { return nil }
        id = seat
        self.username = username
        let nickname = json["displayName"] as? String ?? ""
        name = nickname.isEmpty ? username : nickname
        avatar = CommunityUser.image(json["avatar"] as? String)
        host = role == "host"
        self.ready = ready
    }
}

private struct LobbyMessage: Identifiable, Equatable {
    let id: Int
    let username: String
    let name: String
    let avatar: URL?
    let text: String
    let time: Date

    init?(_ json: CommunityJSON) {
        guard let id = json["id"] as? Int, let username = json["username"] as? String,
              let text = json["text"] as? String, let sentAt = json["sentAt"] as? Int else { return nil }
        self.id = id
        self.username = username
        let nickname = json["displayName"] as? String ?? ""
        name = nickname.isEmpty ? username : nickname
        avatar = CommunityUser.image(json["avatar"] as? String)
        self.text = text
        time = Date(timeIntervalSince1970: TimeInterval(sentAt))
    }
}

private func lostRoom(_ error: Error) -> Bool {
    guard case let CommunityError.http(_, code) = error else { return false }
    return ["room_closed", "room_failed", "room_not_found", "room_kicked", "room_membership_lost"].contains(code)
}

private extension RoomRequiredMod {
    var json: CommunityJSON { ["id": id, "version": version, "side": side] }
}

@MainActor
private final class MultiplayerRoomsModel: ObservableObject {
    let generation: UUID
    let snapshot: RoomLocalSnapshot
    let launchHandler: () -> Void
    @Published private(set) var rooms: [CommunityRoom] = []
    @Published private(set) var loading = false
    @Published private(set) var lookupID: String?
    @Published private(set) var active: RoomActiveContext?
    @Published private(set) var lobby: CommunityRoom? {
        didSet {
            if oldValue?.requiredMods != lobby?.requiredMods {
                lobbyChecks = lobby.map(checks(for:)) ?? []
            }
        }
    }
    private(set) var lobbyChecks: [RoomModCheck] = []
    @Published private(set) var members: [LobbyMember] = []
    @Published private(set) var messages: [LobbyMessage] = []
    @Published private(set) var busy = false
    @Published private(set) var syncError: String?
    @Published var error: String?
    @Published var notice: String?
    private var revision = ""
    private var requestID = 0
    private var listRequest = 0

    init(generation: UUID, snapshot: RoomLocalSnapshot, launchHandler: @escaping () -> Void) {
        self.generation = generation
        self.snapshot = snapshot
        self.launchHandler = launchHandler
        active = RoomActiveContext(NCLRRoomActiveContext())
    }

    var activeMatchesInstance: Bool {
        guard let active else { return false }
        return active.instanceID == snapshot.instanceID && active.instanceHome == snapshot.gameHome
    }

    private func refreshActive() {
        let next = RoomActiveContext(NCLRRoomActiveContext())
        guard active?.seat != next?.seat else { return }
        requestID += 1
        listRequest += 1
        loading = false
        rooms = []
        lookupID = nil
        members = []
        messages = []
        lobby = nil
        revision = ""
        syncError = nil
        notice = nil
        error = nil
        active = next
    }

    func loadRooms(_ session: NCLRCommunitySession, matching id: String? = nil) async {
        guard generation == session.generation, session.user != nil, active == nil else { return }
        if let id, id.utf8.count != 8 || !id.utf8.allSatisfy({ (48...57).contains($0) }) { return }
        if lookupID != id { rooms = [] }
        lookupID = id
        listRequest += 1
        let issued = listRequest
        loading = true
        error = nil
        defer { if issued == listRequest { loading = false } }
        do {
            if let id {
                let json = try await session.roomRequest("rooms/\(id)", for: generation)
                guard issued == listRequest, active == nil else { return }
                guard let raw = json["room"] as? CommunityJSON, let room = CommunityRoom(raw),
                      room.id == id else { throw CommunityError.invalid }
                rooms = [room]
                return
            }
            let json = try await session.roomRequest("rooms", for: generation)
            guard issued == listRequest, active == nil else { return }
            guard let rows = json["items"] as? [CommunityJSON] else { throw CommunityError.invalid }
            let parsed = rows.compactMap { CommunityRoom($0) }
            guard parsed.count == rows.count else { throw CommunityError.invalid }
            rooms = parsed.filter { !$0.hidden }
        } catch CommunityError.http(_, "room_not_found") where id != nil {
            if issued == listRequest { rooms = [] }
        } catch {
            if issued == listRequest && id != nil { rooms = [] }
            if issued == listRequest && session.user != nil && !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    func checks(for room: CommunityRoom) -> [RoomModCheck] {
        RoomLocalSnapshot.check(required: room.requiredMods, local: snapshot.mods)
    }

    func createRoom(world: String, password: String, hidden: Bool, allowOffline: Bool, session: NCLRCommunitySession) async throws -> CommunityRoom {
        guard generation == session.generation, let user = session.user, active == nil else { throw CommunityError.changed }
        let mods = snapshot.mods.filter { $0.enabled && $0.side != "client" }
        guard mods.count <= 1024 else { throw RoomLocalError("双端和服务端模组总数不能超过 1024 个。") }
        if let bad = mods.first(where: { $0.versionMismatch || !$0.loadFailure.isEmpty || $0.version.isEmpty }) {
            throw RoomLocalError("无法确认 \(bad.name) 的版本或加载状态，请先在“模组”中修复或禁用。")
        }
        var body: CommunityJSON = ["lobby": true, "requiredMods": mods.map {
            ["id": $0.id, "version": $0.version, "side": $0.side]
        }]
        if hidden { body["hidden"] = true }
        if !password.isEmpty { body["password"] = password }
        if !snapshot.gameVersion.isEmpty { body["gameVersion"] = snapshot.gameVersion }
        let json = try await session.roomRequest("rooms", for: generation, method: "POST", body: body)
        guard let raw = json["room"] as? CommunityJSON, let room = CommunityRoom(raw),
              let token = json["roomToken"] as? String, let seat = json["seat"] as? String else {
            throw CommunityError.invalid
        }
        guard NCLRRoomActivateHost(room.id, token, seat, world, snapshot.instanceID,
                                  snapshot.gameHome, snapshot.gameVersion, user.username, allowOffline) else {
            _ = try? await session.roomRequest("rooms/\(room.id)/close", for: generation, method: "POST")
            throw RoomLocalError("无法保存房间信息，请检查存档名称后重试。")
        }
        refreshActive()
        lobby = room
        return room
    }

    func join(_ room: CommunityRoom, password: String, session: NCLRCommunitySession) async throws {
        guard generation == session.generation, let user = session.user, active == nil else { throw CommunityError.changed }
        var body: CommunityJSON = ["lobby": true]
        if !password.isEmpty { body["password"] = password }
        let json = try await session.roomRequest("rooms/\(room.id)/join", for: generation, method: "POST", body: body)
        guard let seat = json["seat"] as? String else { throw CommunityError.invalid }
        guard let raw = json["room"] as? CommunityJSON, let joined = CommunityRoom(raw), joined.id == room.id,
              NCLRRoomActivateGuest(joined.id, seat, "", "", joined.launchHostName, snapshot.instanceID,
                                    snapshot.gameHome, snapshot.gameVersion, user.username,
                                    joined.requiredMods.map(\.json)) else {
            _ = try? await session.roomRequest("rooms/\(room.id)/leave", for: generation, method: "POST", body: ["seat": seat])
            throw RoomLocalError("无法保存成员信息，请检查实例和模组后重试。")
        }
        refreshActive()
        lobby = joined
    }

    private func ended(_ context: RoomActiveContext, _ message: String, _ session: NCLRCommunitySession) {
        guard active?.seat == context.seat else { return }
        if RoomActiveContext(NCLRRoomActiveContext())?.seat == context.seat { NCLRRoomSessionReset() }
        refreshActive()
        notice = message
        // Leaving removes the polling view and cancels its task.
        Task { await loadRooms(session) }
    }

    func poll(_ session: NCLRCommunitySession) async {
        guard let context = active, session.user?.username == context.accountOwner else { return }
        while !Task.isCancelled && generation == session.generation && active?.seat == context.seat {
            if !busy { await sync(session, context) }
            do { try await Task.sleep(nanoseconds: 2_500_000_000) } catch { return }
        }
    }

    private func sync(_ session: NCLRCommunitySession, _ context: RoomActiveContext) async {
        requestID += 1
        let issued = requestID
        var body: CommunityJSON = ["seat": context.seat, "after": messages.last?.id ?? 0]
        if !revision.isEmpty { body["knownMods"] = revision }
        do {
            let json = try await session.roomRequest("rooms/\(context.roomID)/lobby", for: generation, method: "POST", body: body)
            guard issued == requestID, !Task.isCancelled, active?.seat == context.seat else { return }
            guard let raw = json["room"] as? CommunityJSON, let hash = json["modRevision"] as? String,
                  let people = json["members"] as? [CommunityJSON],
                  let chat = json["messages"] as? [CommunityJSON] else { throw CommunityError.invalid }
            let cached = revision == hash ? lobby?.requiredMods : nil
            let roster = people.compactMap(LobbyMember.init)
            let newMessages = chat.compactMap(LobbyMessage.init)
            guard let room = CommunityRoom(raw, unchangedMods: cached), room.id == context.roomID, room.joined,
                  room.isHost == (context.role == "host"), roster.count == people.count,
                  roster.contains(where: { $0.id == context.seat && $0.username == context.accountOwner }),
                  newMessages.count == chat.count else { throw CommunityError.invalid }
            if lobby != room { lobby = room }
            if members != roster { members = roster }
            if !newMessages.isEmpty {
                let cursor = messages.last?.id ?? 0
                messages = Array((messages + newMessages.filter { $0.id > cursor }).suffix(80))
            }
            revision = hash
            if syncError != nil { syncError = nil }
        } catch {
            guard !Task.isCancelled, issued == requestID, session.user?.username == context.accountOwner else { return }
            if lostRoom(error) { ended(context, error.localizedDescription, session) }
            else { syncError = "同步失败，正在重试。\(error.localizedDescription)" }
        }
    }

    @discardableResult
    func action(_ path: String, _ data: CommunityJSON = [:], session: NCLRCommunitySession) async -> Bool {
        guard generation == session.generation, let context = active, !busy, session.user?.username == context.accountOwner else { return false }
        busy = true
        requestID += 1
        defer { busy = false }
        do {
            var body = data
            body["seat"] = context.seat
            _ = try await session.roomRequest("rooms/\(context.roomID)/\(path)", for: generation, method: "POST", body: body)
            guard active?.seat == context.seat else { return false }
            if path == "leave" {
                ended(context, context.role == "host" ? "房间已解散。" : "已退出房间，名额已释放。", session)
            } else {
                await sync(session, context)
            }
            return true
        } catch {
            guard active?.seat == context.seat, session.user?.username == context.accountOwner else { return false }
            if lostRoom(error) { ended(context, error.localizedDescription, session) }
            else if path == "leave" { self.error = "尚未确认退出，请重试。\(error.localizedDescription)" }
            else { self.error = error.localizedDescription }
            return false
        }
    }

    func closeRoom(_ id: String, session: NCLRCommunitySession) async {
        do {
            _ = try await session.roomRequest("rooms/\(id)/close", for: generation, method: "POST")
            notice = "房间 #\(id) 已关闭。"
            await loadRooms(session)
        } catch {
            self.error = error.localizedDescription
        }
    }
}

@MainActor
@objc(NCLRMultiplayerRoomsController)
final class NCLRMultiplayerRoomsController: UIViewController {
    private let snapshot: RoomLocalSnapshot
    private let launchHandler: () -> Void
    private let palette: NCLRAccountPalette

    @objc(verifyLaunch:)
    static func verifyLaunch(_ completion: @escaping (String?) -> Void) {
        let session = NCLRCommunitySession.shared
        guard let current = RoomActiveContext(NCLRRoomActiveContext()),
              current.accountOwner == session.user?.username else {
            completion("请先重新登录房间绑定的社区账号。")
            return
        }
        let generation = session.generation
        Task {
            do {
                let json = try await session.roomRequest("rooms/\(current.roomID)/launch", for: generation,
                                                         method: "POST", body: ["seat": current.seat])
                guard RoomActiveContext(NCLRRoomActiveContext())?.seat == current.seat,
                      let raw = json["room"] as? CommunityJSON, let room = CommunityRoom(raw),
                      room.id == current.roomID, room.joined, room.isHost == (current.role == "host")
                else { throw CommunityError.changed }
                if !room.isHost {
                    let ticket = json["ticket"] as? String ?? ""
                    guard let code = json["code"] as? String, code.utf8.count == 6,
                          !room.hasLobby || (ticket.count == 43 && CommunityUser.validID(ticket)),
                          NCLRRoomActivateGuest(room.id, current.seat, code, ticket, room.launchHostName,
                                                current.instanceID, current.instanceHome, current.gameVersion ?? "",
                                                current.accountOwner, room.requiredMods.map(\.json)) else {
                        throw CommunityError.invalid
                    }
                }
                completion(nil)
            } catch {
                if lostRoom(error), RoomActiveContext(NCLRRoomActiveContext())?.seat == current.seat {
                    NCLRRoomSessionReset()
                }
                completion(error.localizedDescription)
            }
        }
    }

    @objc static func finishRoom() {
        NCLRRoomLaunchCleanup()
        guard let current = RoomActiveContext(NCLRRoomActiveContext()) else { return }
        let session = NCLRCommunitySession.shared
        guard current.accountOwner == session.user?.username else { NCLRRoomSessionReset(); return }
        let generation = session.generation
        Task {
            // If the network is unavailable, keep the lobby so the user can retry.
            do {
                _ = try await session.roomRequest("rooms/\(current.roomID)/leave", for: generation,
                                                  method: "POST", body: ["seat": current.seat])
            } catch { if !lostRoom(error) { return } }
            if RoomActiveContext(NCLRRoomActiveContext())?.seat == current.seat { NCLRRoomSessionReset() }
        }
    }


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
        snapshot = RoomLocalSnapshot(gameHome: gameHome, instanceID: instanceID,
                                     instanceName: instanceName, gameVersion: gameVersion, mods: local)
        self.launchHandler = launchHandler
        self.palette = palette
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("Use the multiplayer initializer") }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = palette.canvasColor
        let hosting = UIHostingController(rootView: NCLRMultiplayerRoomsView(
            snapshot: snapshot, launchHandler: launchHandler, palette: palette))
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
    let snapshot: RoomLocalSnapshot
    let launchHandler: () -> Void
    let palette: NCLRAccountPalette
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var showLogin = false
    @State private var model: MultiplayerRoomsModel?
    @State private var verificationError: String?
    @State private var attempt: UUID? = UIApplication.shared.applicationState == .background ? nil : UUID()

    var body: some View {
        ZStack {
            palette.canvas.ignoresSafeArea()
            if session.user == nil {
                GeometryReader { bounds in
                    ScrollView(showsIndicators: false) {
                        loginGate(compact: bounds.size.height < 420)
                            .frame(maxWidth: .infinity, minHeight: bounds.size.height)
                    }
                }
            } else if let model, model.generation == session.generation, let user = session.user {
                // Keep sheets, passwords, chat and account-specific state inside this identity.
                RoomConsent(model: model, session: session, palette: palette, username: user.username)
                    .id(model.generation)
            } else if let verificationError {
                VStack(spacing: 14) {
                    Text("暂时无法验证社区登录状态").font(.headline)
                    Text(verificationError).font(.callout).foregroundStyle(palette.secondary)
                    Button("重新验证") { attempt = UUID() }
                        .communityButton(palette, prominent: true)
                }
                .multilineTextAlignment(.center).padding(20)
                .accessibilityIdentifier("nclr.multiplayer.retry")
            } else {
                ProgressView("正在验证社区登录状态…")
                    .accessibilityIdentifier("nclr.multiplayer.verifying")
            }
        }
        .tint(palette.accent)
        .foregroundStyle(palette.foreground)
        .sheet(isPresented: $showLogin) {
            CommunityLoginView(palette: palette)
        }
        .onChange(of: session.generation) { _ in showLogin = false }
        // UIKit hosts this page. Remove the lobby and stop polling in the background.
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)) { _ in
            model = nil
            attempt = nil
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification)) { _ in
            attempt = UUID()
        }
        .task(id: [session.generation, attempt]) {
            model = nil
            verificationError = nil
            if let active = RoomActiveContext(NCLRRoomActiveContext()), active.accountOwner != session.user?.username {
                NCLRRoomSessionReset()
            }
            guard session.user != nil, attempt != nil, !Task.isCancelled else { return }
            let owner = session.generation
            do {
                let verified = try await session.verifyRoomAccount()
                guard !Task.isCancelled, attempt != nil, verified == session.generation else { return }
                let rooms = MultiplayerRoomsModel(generation: verified, snapshot: snapshot, launchHandler: launchHandler)
                model = rooms
            } catch {
                guard !Task.isCancelled, owner == session.generation else { return }
                verificationError = error.localizedDescription
            }
        }
    }

    private func loginGate(compact: Bool) -> some View {
        VStack(spacing: compact ? 10 : 18) {
            Image(systemName: "person.2.fill")
                .font(.system(size: compact ? 32 : 46, weight: .semibold))
                .foregroundStyle(palette.accent)
                .frame(width: compact ? 64 : 92, height: compact ? 64 : 92)
                .background(palette.accent.opacity(0.12), in: RoundedRectangle(cornerRadius: compact ? 18 : 27, style: .continuous))
            Text("联机需要登录 NCLR 社区")
                .font(.title2.weight(.bold))
            Text("登录后即可查看、创建和加入房间。\n社区账号与游戏账号相互独立。")
                .font(.callout).foregroundStyle(palette.secondary)
            Button("登录 NCLR 社区") { showLogin = true }
                .communityButton(palette, prominent: true)
                .accessibilityIdentifier("nclr.multiplayer.login")
            if let message = session.authMessage {
                Text(message).font(.footnote).foregroundStyle(.orange)
            }
            if session.offline {
                Label("当前网络离线，请联网后登录社区。", systemImage: "wifi.slash")
                    .font(.footnote).foregroundStyle(palette.secondary)
            }
        }
        .multilineTextAlignment(.center)
        .padding(compact ? 14 : 28).frame(maxWidth: 660).accessibilityIdentifier("nclr.multiplayer.gate")
    }
}

private struct RoomConsent: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject var session: NCLRCommunitySession
    let palette: NCLRAccountPalette
    @AppStorage private var accepted: Bool
    @State private var presented = false
    @State private var prompted = false

    init(model: MultiplayerRoomsModel, session: NCLRCommunitySession, palette: NCLRAccountPalette, username: String) {
        self.model = model
        self.session = session
        self.palette = palette
        _accepted = AppStorage(wrappedValue: false, "nclr.rooms.terms.v1.\(username)")
    }

    var body: some View {
        Group {
            if accepted {
                RoomContent(model: model, session: session, palette: palette)
                    .task { if model.active == nil { await model.loadRooms(session) } }
            } else {
                VStack(spacing: 14) {
                    Image(systemName: "doc.text").font(.largeTitle).foregroundStyle(palette.accent)
                    Text("首次使用联机房间").font(.title2.bold())
                    Text("请先阅读并同意联机用户协议。").foregroundStyle(palette.secondary)
                    Button("查看协议") { presented = true }.communityButton(palette, prominent: true)
                }
                .onAppear {
                    guard !prompted else { return }
                    prompted = true
                    presented = true
                }
                .sheet(isPresented: $presented) {
                    RoomTerms(palette: palette, agree: {
                        guard model.generation == session.generation, session.user != nil else { return }
                        presented = false
                        accepted = true
                    })
                }
            }
        }
    }
}

private struct RoomListSkeleton: View {
    let palette: NCLRAccountPalette
    @State private var shimmer = false

    var body: some View {
        VStack(spacing: 12) {
            ForEach(0..<2) { _ in
                VStack(alignment: .leading, spacing: 10) {
                    capsule(width: 0.48, height: 16)
                    capsule(width: 0.9, height: 11)
                    capsule(width: 0.68, height: 11)
                }
                .padding(16).frame(maxWidth: .infinity, alignment: .leading)
                .communityPanel(palette)
            }
        }.onAppear { shimmer = true }
    }

    private func capsule(width: CGFloat, height: CGFloat) -> some View {
        GeometryReader { geometry in
            Capsule().fill(palette.foreground.opacity(0.07)).overlay {
                Capsule().fill(LinearGradient(colors: [.clear, .white.opacity(0.23), .clear], startPoint: .leading, endPoint: .trailing))
                    .frame(width: geometry.size.width * 0.4)
                    .offset(x: shimmer ? geometry.size.width : -geometry.size.width * 0.4)
            }.frame(width: geometry.size.width * width, height: height).clipped()
        }.frame(height: height).animation(.easeInOut(duration: 1.7).repeatForever(autoreverses: false), value: shimmer)
    }
}

private extension View {
    @ViewBuilder
    func roomProminentGlassButtonStyle() -> some View {
        if #available(iOS 26.0, *) {
            self.buttonStyle(.glassProminent)
        } else {
            self.buttonStyle(.borderedProminent)
        }
    }
}

private struct RoomTerms: View {
    let palette: NCLRAccountPalette
    let agree: (() -> Void)?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("联机用户协议").font(.title2.bold())
                Spacer()
                Text("版本 1.0").font(.caption).foregroundStyle(palette.secondary)
            }.padding(20)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    section("person.2.fill", "房间由玩家管理",
                            "世界由房主在自己的设备上开放。房主可以踢出成员或解散房间，你也可以随时退出。玩家的聊天、游戏行为和分享的内容仅代表本人，不代表 NCLR 的立场。")
                    section("bubble.left.and.bubble.right.fill", "为自己的言行负责",
                            "请尊重其他玩家，遵守法律和社区规则。禁止骚扰、诈骗、恶意破坏存档或传播违法内容和恶意模组。遇到异常行为时，请停止互动并退出房间。")
                    section("network", "保护个人信息",
                            "P2P 直连可能让其他玩家看到你的公网 IP。社区服务会处理成员信息、准备状态并保存近期房间聊天。请勿在聊天里发送密码、住址等敏感信息。")
                    section("externaldrive.fill", "保护账号和存档",
                            "离线游戏名可能被冒用。隐藏房间仍能通过完整房间号找到，建议设置密码。联机前请备份存档，谨慎安装他人提供的 .hmod，避免私下交易。")
                    section("shield.lefthalf.filled", "责任与权益",
                            "因玩家言行、恶作剧、私下交易或第三方内容引发的纠纷和损失，由相关责任方依法承担。在法律允许的范围内，NCLR 不对上述用户行为造成的损失承担责任。本协议不限制你的法定权利，也不免除 NCLR 依法应承担的责任。")
                }.padding(20)
            }
            Divider()
            HStack {
                Button(agree == nil ? "关闭" : "暂不同意") { dismiss() }
                    .frame(minHeight: 44).accessibilityIdentifier("nclr.multiplayer.terms.close")
                Spacer()
                if let agree {
                    Button("同意并继续", action: agree).communityButton(palette, prominent: true)
                        .accessibilityIdentifier("nclr.multiplayer.terms.accept")
                }
            }.padding(.horizontal, 20).padding(.vertical, 10)
        }
        .foregroundStyle(palette.foreground).tint(palette.accent)
        .background(palette.canvas.ignoresSafeArea())
        .interactiveDismissDisabled(agree != nil)
    }

    private func section(_ icon: String, _ title: String, _ body: String) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Label(title, systemImage: icon).font(.headline).foregroundStyle(palette.accent)
            Text(body).font(.callout).lineSpacing(4).fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct RoomContent: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject var session: NCLRCommunitySession
    let palette: NCLRAccountPalette
    @State private var showCreate = false
    @State private var query = ""
    @FocusState private var searchFocused: Bool
    @State private var showTerms = false
    @State private var joinTarget: CommunityRoom?

    var body: some View {
        Group {
            if let active = model.active {
                RoomLobby(model: model, session: session, active: active, palette: palette).id(active.seat)
            } else {
                LauncherNavigation {
                    roomList
                        .background { palette.canvas.ignoresSafeArea() }
                        .navigationTitle("联机房间")
                        .navigationBarTitleDisplayMode(.inline)
                        .toolbar {
                            ToolbarItem(placement: .primaryAction) {
                                Button {
                                    Task { await model.loadRooms(session, matching: model.lookupID) }
                                } label: {
                                    Label("刷新房间", systemImage: "arrow.clockwise")
                                }
                                .tint(palette.foreground)
                                .disabled(model.loading)
                                .accessibilityIdentifier("nclr.multiplayer.refresh")
                            }
                            ToolbarItem(placement: .primaryAction) {
                                Button { showCreate = true } label: {
                                    Label("创建房间", systemImage: "plus")
                                }
                                .roomProminentGlassButtonStyle()
                                .tint(palette.accent)
                                .accessibilityIdentifier("nclr.multiplayer.create")
                            }
                        }
                }
            }
        }
        .onChange(of: model.active?.seat) { _ in query = "" }
        .sheet(isPresented: $showTerms) { RoomTerms(palette: palette, agree: nil) }
        .sheet(isPresented: $showCreate) {
            LauncherNavigation {
                RoomCreateSheet(model: model, session: session, palette: palette)
            }
            .tint(palette.foreground)
        }
        .sheet(item: $joinTarget) { room in
            RoomJoinSheet(model: model, session: session, room: room, palette: palette)
        }
        .alert("联机", isPresented: Binding(get: { model.error != nil },
                                           set: { if !$0 { model.error = nil } })) {
            Button("好", role: .cancel) {}
        } message: { Text(model.error ?? "") }
    }

    private var roomList: some View {
        GeometryReader { bounds in
            let compact = bounds.size.width < 600 || bounds.size.height < 460
            ScrollView {
                VStack(alignment: .leading, spacing: compact ? 10 : 18) {
                    searchBar
                    if let notice = model.notice { noticeBanner(notice) }
                    HStack {
                        Text(model.lookupID == nil ? "公开房间" : "搜索结果").font(.headline)
                        if model.loading { ProgressView().scaleEffect(0.8) }
                        Spacer()
                        if model.lookupID != nil {
                            Button("返回公开列表") { clearSearch() }.font(.subheadline)
                        } else {
                            Button { showTerms = true } label: {
                                Label("联机协议", systemImage: "doc.text").font(.footnote)
                            }.foregroundStyle(palette.secondary)
                        }
                    }.frame(minHeight: 32)
                    if model.loading && model.rooms.isEmpty {
                        RoomListSkeleton(palette: palette)
                            .frame(maxWidth: .infinity, minHeight: 220)
                            .accessibilityIdentifier("nclr.multiplayer.skeleton")
                    } else if model.rooms.isEmpty {
                        emptyRooms
                    } else {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: min(340, max(1, bounds.size.width - 44))), spacing: 14)],
                                  alignment: .leading, spacing: 14) {
                            ForEach(model.rooms) { room in roomCard(room) }
                        }
                    }
                    if session.offline {
                        Label("离线，显示的是本次会话最后一次结果", systemImage: "wifi.slash")
                            .font(.footnote).foregroundStyle(.orange)
                    }
                }
                .padding(.horizontal, compact ? 14 : 24).padding(.vertical, compact ? 10 : 22)
                .frame(maxWidth: 1100).frame(maxWidth: .infinity)
            }
            .refreshable { await model.loadRooms(session, matching: model.lookupID) }
            .accessibilityIdentifier("nclr.multiplayer.rooms")
        }
    }

    private var searchBar: some View {
        HStack(spacing: 10) {
            Image(systemName: "magnifyingglass").foregroundStyle(palette.secondary)
            TextField("输入完整的 8 位房间号", text: $query)
                .keyboardType(.numberPad).submitLabel(.search).focused($searchFocused)
                .onSubmit { search() }
                .onChange(of: query) { _ in
                    guard let previous = model.lookupID, previous != number else { return }
                    Task {
                        guard model.lookupID == previous, previous != number else { return }
                        await model.loadRooms(session)
                    }
                }
                .accessibilityIdentifier("nclr.multiplayer.search")
            if !query.isEmpty {
                Button { clearSearch() } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(palette.secondary)
                        .frame(width: 32, height: 44)
                }.accessibilityLabel("清空房间号")
            }
            Button("查找") { search() }
                .communityButton(palette).disabled(!validQuery).opacity(validQuery ? 1 : 0.55)
                .accessibilityIdentifier("nclr.multiplayer.lookup")
        }
        .padding(.leading, 16).padding(.trailing, 7).padding(.vertical, 5).communityPanel(palette)
    }

    private var number: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var validQuery: Bool { number.utf8.count == 8 && number.utf8.allSatisfy { (48...57).contains($0) } }

    private func search() {
        guard validQuery else { return }
        searchFocused = false
        let id = number
        Task { await model.loadRooms(session, matching: id) }
    }

    private func clearSearch() {
        query = ""
        searchFocused = false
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
        VStack(spacing: 10) {
            Image(systemName: model.lookupID == nil ? "person.2" : "magnifyingglass")
                .font(.system(size: 30)).foregroundStyle(palette.accent)
            Text(model.lookupID.map { "未找到房间 #\($0)" } ?? "还没有公开房间").font(.headline)
            Text(model.lookupID == nil ? "创建房间邀请好友，或输入房间号查找隐藏房间。" : "请核对房间号，或向房主确认房间是否仍然开放。")
                .font(.subheadline).foregroundStyle(palette.secondary).multilineTextAlignment(.center)
        }
        .padding(24).frame(maxWidth: .infinity, minHeight: 150).communityPanel(palette)
    }

    private func roomCard(_ room: CommunityRoom) -> some View {
        let blockers = model.checks(for: room).filter(\.blocking).count
        let available = room.status == "open" || room.hasLobby
        let full = room.memberCount >= room.capacity && !room.joined
        let bypass = session.user?.isSuperadmin == true && !room.isHost
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 6) {
                Text("#\(room.id)").font(.title3.bold()).monospacedDigit().lineLimit(1).minimumScaleFactor(0.8)
                if room.hidden {
                    Image(systemName: "eye.slash.fill").foregroundStyle(palette.secondary).accessibilityLabel("隐藏房间")
                }
                if room.passwordProtected {
                    Image(systemName: bypass ? "checkmark.shield.fill" : "lock.fill")
                        .foregroundStyle(bypass ? palette.accent : palette.secondary)
                        .accessibilityLabel(bypass ? "免密进入" : "需要密码")
                }
                Spacer(minLength: 0)
                Text(room.statusTitle).communityBadge(room.status == "open" ? palette.accent : .orange).fixedSize()
            }
            HStack(spacing: 10) {
                CommunityAvatar(name: room.hostName, url: nil, size: 36, palette: palette)
                VStack(alignment: .leading, spacing: 3) {
                    Text(room.hostName).font(.subheadline.weight(.semibold)).lineLimit(1)
                    Text("房主  ·  \(room.gameVersion ?? "版本未指定")").font(.caption)
                        .foregroundStyle(palette.secondary).lineLimit(1)
                }
                Spacer(minLength: 4)
                Label("\(room.memberCount)/\(room.capacity)", systemImage: "person.2.fill")
                    .font(.footnote.monospacedDigit()).foregroundStyle(palette.secondary).fixedSize()
            }
            Divider()
            HStack(spacing: 6) {
                Label(blockers > 0 ? "\(blockers) 项模组待处理" : room.requiredMods.isEmpty ? "无需额外模组" : "\(room.requiredMods.count) 项模组已就绪",
                      systemImage: blockers > 0 ? "exclamationmark.triangle.fill" : "shippingbox")
                    .font(.footnote).foregroundStyle(blockers > 0 ? .orange : palette.secondary).lineLimit(2)
                Spacer(minLength: 0)
                if room.isHost {
                    Button("关闭房间") { Task { await model.closeRoom(room.id, session: session) } }
                        .buttonStyle(.bordered)
                } else {
                    Button { joinTarget = room } label: {
                        Text(full ? "已满员" : available ? "进入大厅" : "等待开局")
                            .communityButton(palette, prominent: available && !full).fixedSize()
                    }.disabled(!available || full)
                    .accessibilityIdentifier("nclr.multiplayer.join.\(room.id)")
                }
            }
        }
        .padding(16).communityPanel(palette)
        .accessibilityIdentifier("nclr.multiplayer.room.\(room.id)")
    }
}

private struct RoomLobby: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject var session: NCLRCommunitySession
    let active: RoomActiveContext
    let palette: NCLRAccountPalette
    @State private var draft = ""
    @State private var tab = 0
    @State private var target: LobbyMember?
    @State private var confirmLeave = false
    @State private var showMods = false
    @FocusState private var typing: Bool

    private var isHost: Bool { active.role == "host" }
    private var open: Bool { model.lobby?.status == "open" }
    private var me: LobbyMember? { model.members.first { $0.id == active.seat } }
    private var prepared: Bool { me?.ready == true }
    private var readyCount: Int { model.members.filter(\.ready).count }
    private var checks: [RoomModCheck] { model.lobbyChecks }
    private var problems: Int { checks.filter(\.blocking).count }
    private var canLaunch: Bool {
        model.activeMatchesInstance && me != nil && (isHost || open) && problems == 0 && model.syncError == nil
    }
    private var trimmed: String { draft.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var canSend: Bool { !trimmed.isEmpty && trimmed.utf16.count <= 300 && !model.busy && me != nil }

    var body: some View {
        GeometryReader { geo in
            let compact = geo.size.width < 640
            let short = geo.size.height < 480
            VStack(spacing: short ? 6 : 16) {
                if !typing || !short {
                    header(compact: compact || short)
                    if let error = model.syncError {
                        Label(error, systemImage: "wifi.exclamationmark").font(.caption).foregroundStyle(.orange)
                    }
                }
                if compact {
                    if !typing {
                        Picker("房间大厅", selection: $tab) {
                            Text("房间成员").tag(0)
                            Text("房间聊天").tag(1)
                        }.pickerStyle(.segmented)
                    }
                    if tab == 0 { roster(short: short) } else { chat(short: short) }
                } else {
                    HStack(alignment: .top, spacing: 14) {
                        if !short || !typing {
                            roster(short: short).frame(width: min(372, max(290, geo.size.width * 0.40)))
                        }
                        chat(short: short)
                    }
                }
                if !typing || !short { actions(compact: compact || short) }
            }
            .padding(.horizontal, compact ? 12 : 22).padding(.vertical, short ? 6 : 18)
            .frame(maxWidth: 1100).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .task { await model.poll(session) }
        .alert("踢出房间？", isPresented: Binding(get: { target != nil }, set: { if !$0 { target = nil } }),
               presenting: target) { person in
            Button("取消", role: .cancel) {}
            Button("踢出", role: .destructive) {
                Task { await model.action("kick", ["target": person.id], session: session) }
            }
        } message: { person in
            Text("踢出 \(person.name)（@\(person.username)）后会释放名额，对方本场无法再次加入。")
        }
        .alert(isHost ? "解散房间？" : "退出房间？", isPresented: $confirmLeave) {
            Button("取消", role: .cancel) {}
            Button(isHost ? "解散房间" : "退出房间", role: .destructive) {
                Task { await model.action("leave", session: session) }
            }
        } message: {
            Text(isHost ? "所有成员都会离开，房间聊天记录将清除。" : "确认退出后会立即释放你的名额。")
        }
        .sheet(isPresented: $showMods) { modSheet }
        .accessibilityIdentifier("nclr.multiplayer.lobby")
    }

    private func header(compact: Bool) -> some View {
        HStack(spacing: compact ? 6 : 12) {
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 8) {
                    if model.lobby?.hidden == true {
                        Image(systemName: "eye.slash.fill").foregroundStyle(palette.accent).accessibilityLabel("隐藏房间")
                    }
                    Text("#\(active.roomID)").font(compact ? .headline : .title.bold())
                        .monospacedDigit().lineLimit(1).minimumScaleFactor(0.8)
                    Button {
                        UIPasteboard.general.string = active.roomID
                    } label: {
                        Image(systemName: "doc.on.doc").foregroundStyle(palette.accent)
                            .frame(width: 32, height: 36).contentShape(Rectangle())
                    }.accessibilityLabel("复制房间号")
                }
                if !compact {
                    Text("\(model.lobby?.hidden == true ? "隐藏房间" : "公开房间")  ·  \(model.snapshot.instanceName)  ·  \(model.lobby?.gameVersion ?? "版本未指定")  ·  P2P 直连")
                        .font(.subheadline).foregroundStyle(palette.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
            if model.lobby == nil { ProgressView() }
            else {
                Label(open ? "世界已开启" : "等待开局", systemImage: open ? "dot.radiowaves.left.and.right" : "clock")
                    .communityBadge(open ? palette.accent : .orange).fixedSize()
            }
            Button { confirmLeave = true } label: {
                HStack(spacing: 5) {
                    Image(systemName: "rectangle.portrait.and.arrow.right")
                    if !compact { Text(isHost ? "解散房间" : "退出房间") }
                }
                .font(.subheadline.weight(.semibold)).foregroundStyle(.red)
                .padding(.horizontal, compact ? 10 : 15).frame(minWidth: 44, minHeight: 40)
                .background(Color.red.opacity(0.11), in: Capsule())
            }
            .accessibilityLabel(isHost ? "解散房间" : "退出房间")
            .accessibilityIdentifier("nclr.multiplayer.leave").disabled(model.busy)
        }
    }

    private func roster(short: Bool) -> some View {
        VStack(spacing: 0) {
            HStack {
                Label("房间成员", systemImage: "person.2.fill").font(.headline)
                Text("\(model.members.count)/\(model.lobby?.capacity ?? 8)").font(.callout.monospacedDigit())
                    .foregroundStyle(palette.secondary)
                Spacer(minLength: 4)
                Text("\(readyCount) 人已准备").font(.caption.weight(.medium)).foregroundStyle(palette.accent)
            }
            .padding(.horizontal, 16).padding(.vertical, short ? 8 : 16)
            Divider()
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(model.members) { person in
                        memberRow(person, short: short)
                        if person.id != model.members.last?.id { Divider().padding(.leading, 68) }
                    }
                }
            }
            if model.members.isEmpty && model.syncError == nil { ProgressView().padding() }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .communityPanel(palette)
    }

    private func memberRow(_ member: LobbyMember, short: Bool) -> some View {
        HStack(spacing: 10) {
            CommunityAvatar(name: member.name, url: member.avatar, size: short ? 34 : 42, palette: palette)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 5) {
                    Text(member.name).font(.subheadline.weight(.semibold)).lineLimit(1)
                    if member.host {
                        Image(systemName: "crown.fill").font(.caption).foregroundStyle(.yellow).accessibilityLabel("房主")
                    }
                    if member.id == active.seat {
                        Text("我").font(.caption2.bold()).foregroundStyle(palette.accent)
                    }
                }
                Text(member.host ? "房主 · @\(member.username)" : "@\(member.username)").font(.caption).foregroundStyle(palette.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
            Label(member.ready ? "已准备" : "未准备", systemImage: member.ready ? "checkmark.circle.fill" : "circle")
                .font(.caption.weight(.medium)).foregroundStyle(member.ready ? palette.accent : palette.secondary)
                .fixedSize()
            if isHost && !member.host && member.id != active.seat {
                Button { target = member } label: {
                    Text("踢出").font(.caption.weight(.semibold)).foregroundStyle(.red)
                        .frame(width: 48, height: 30).background(Color.red.opacity(0.12), in: Capsule())
                        .frame(height: 44).contentShape(Rectangle()).fixedSize()
                }
                .disabled(model.busy).accessibilityLabel("踢出 \(member.name)")
                .accessibilityIdentifier("nclr.multiplayer.kick.\(member.username)")
            }
        }
        .padding(.leading, 14).padding(.trailing, isHost && !member.host ? 10 : 16)
        .frame(minHeight: short ? 54 : 72)
    }

    private func chat(short: Bool) -> some View {
        VStack(spacing: 0) {
            if !short {
                HStack {
                    Label("房间聊天", systemImage: "bubble.left.and.bubble.right.fill").font(.headline)
                    Spacer()
                    Label("仅房间成员可见", systemImage: "lock.fill")
                        .font(.caption).foregroundStyle(palette.secondary)
                }.padding(16)
                Divider()
            }
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: short ? 10 : 18) {
                        ForEach(model.messages) { item in
                            bubble(item).id(item.id)
                        }
                    }.padding(short ? 10 : 16)
                }
                .overlay {
                    if model.messages.isEmpty && !typing {
                        Label("还没有消息，和大家打个招呼吧", systemImage: "bubble.left")
                            .font(.subheadline).foregroundStyle(palette.secondary).allowsHitTesting(false)
                    }
                }
                .onTapGesture { typing = false }
                .onAppear { if let id = model.messages.last?.id { proxy.scrollTo(id, anchor: .bottom) } }
                .onChange(of: model.messages.last?.id) { id in
                    if let id { proxy.scrollTo(id, anchor: .bottom) }
                }
            }
            Divider()
            HStack(spacing: 10) {
                TextField("发一条房间消息", text: $draft)
                    .textFieldStyle(.plain).focused($typing).submitLabel(.send).onSubmit(send)
                    .padding(.horizontal, 14).frame(minHeight: 42)
                    .background(palette.canvas, in: RoundedRectangle(cornerRadius: 12))
                    .accessibilityIdentifier("nclr.multiplayer.message")
                if trimmed.utf16.count > 250 {
                    Text("\(trimmed.utf16.count)/300").font(.caption)
                        .foregroundStyle(trimmed.utf16.count > 300 ? .red : palette.secondary)
                }
                Button(action: send) {
                    Image(systemName: "arrow.up").font(.headline.weight(.bold))
                        .foregroundStyle(palette.surface).frame(width: 42, height: 42)
                        .background(palette.accent.opacity(canSend ? 1 : 0.45), in: Circle())
                }.disabled(!canSend).accessibilityLabel("发送").accessibilityIdentifier("nclr.multiplayer.send")
                if typing {
                    Button { typing = false } label: {
                        Image(systemName: "keyboard.chevron.compact.down").frame(width: 32, height: 42)
                    }.accessibilityLabel("收起键盘")
                }
            }.padding(short ? 6 : 12)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .communityPanel(palette)
    }

    private func bubble(_ item: LobbyMessage) -> some View {
        let mine = item.username == active.accountOwner
        return HStack(alignment: .top, spacing: 10) {
            if mine { Spacer(minLength: 18) }
            else { CommunityAvatar(name: item.name, url: item.avatar, size: 34, palette: palette) }
            VStack(alignment: mine ? .trailing : .leading, spacing: 5) {
                HStack(spacing: 6) {
                    Text(mine ? "我" : item.name).font(.caption.weight(.semibold)).lineLimit(1)
                    if item.username == model.lobby?.hostUsername { Text("房主").font(.caption2).foregroundStyle(.orange) }
                    Text(item.time, style: .time).font(.caption2)
                }.foregroundStyle(palette.secondary)
                Text(verbatim: item.text).font(.subheadline).fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 13).padding(.vertical, 10)
                    .foregroundStyle(mine ? palette.surface : palette.foreground)
                    .background(mine ? palette.accent : palette.foreground.opacity(0.08),
                                in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            }
            if mine { CommunityAvatar(name: item.name, url: item.avatar, size: 34, palette: palette) }
            else { Spacer(minLength: 18) }
        }
    }

    private func send() {
        guard canSend else { return }
        let value = draft
        let text = trimmed
        Task {
            if await model.action("chat", ["text": text], session: session), draft == value { draft = "" }
        }
    }

    private func actions(compact: Bool) -> some View {
        HStack(spacing: compact ? 6 : 14) {
            VStack(alignment: .leading, spacing: 4) {
                Button { showMods = true } label: {
                    Label(problems == 0 ? "模组 \(model.lobby?.requiredMods.count ?? 0) 项" : "\(problems) 项阻断",
                          systemImage: problems == 0 ? "shippingbox.fill" : "exclamationmark.triangle.fill")
                        .font(.footnote.weight(.semibold)).foregroundStyle(problems == 0 ? palette.accent : .orange)
                        .lineLimit(1).minimumScaleFactor(0.75)
                }.disabled(model.lobby == nil)
                if !model.activeMatchesInstance {
                    Text("请切回原实例").font(.caption).foregroundStyle(.orange)
                } else if !compact {
                    Text(isHost ? "存档 · \(active.world ?? "")" : open ? "启动后在「多人游戏」中选择此房间" : "等房主打开世界后再启动游戏")
                        .font(.caption).foregroundStyle(palette.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
            Button {
                let ready = !prepared
                Task { await model.action("ready", ["ready": ready], session: session) }
            } label: {
                Text(prepared ? "取消准备" : "准备").communityButton(palette, prominent: !prepared && !canLaunch)
            }
            .disabled(model.busy || me == nil)
            .accessibilityIdentifier("nclr.multiplayer.ready")
            Button { model.launchHandler() } label: {
                HStack(spacing: 5) {
                    Image(systemName: "play.fill").font(.caption)
                    Text(!isHost && !open ? "等待房主" : compact ? "去主页" : "去主页启动游戏")
                }.communityButton(palette, prominent: true)
            }
            .disabled(!canLaunch || model.busy).opacity(canLaunch ? 1 : 0.42)
            .accessibilityIdentifier("nclr.multiplayer.home")
        }
    }

    private var modSheet: some View {
        VStack(spacing: 12) {
            HStack {
                Text("房间模组检查").font(.headline)
                Spacer()
                Button("完成") { showMods = false }
            }
            Text(open ? "以下为房主实际加载的必需模组。" : "以下为房主当前启用的模组，开局后按实际加载结果重新检查。")
                .font(.footnote).foregroundStyle(palette.secondary).frame(maxWidth: .infinity, alignment: .leading)
            ScrollView {
                if checks.isEmpty { Text("没有需要安装或调整的模组。").padding() }
                LazyVStack { ForEach(checks) { check in RoomModCheckRow(check: check, palette: palette) } }
            }
        }.padding(20).foregroundStyle(palette.foreground).background(palette.canvas.ignoresSafeArea())
    }
}

private struct RoomCreateSheet: View {
    @ObservedObject var model: MultiplayerRoomsModel
    @ObservedObject var session: NCLRCommunitySession
    let palette: NCLRAccountPalette
    @Environment(\.dismiss) private var dismiss
    @State private var worlds: [RoomLocalWorld] = []
    @State private var world: String?
    @State private var allowOffline = true
    @State private var hidden = false
    private let canRequireMicrosoft = NCLRRoomCanRequireMicrosoft()
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?
    @FocusState private var passwordFocused: Bool

    private var valid: Bool {
        world != nil && password.utf16.count <= 64 && !busy
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack(alignment: .top, spacing: 12) {
                    Image(systemName: "number.circle.fill").font(.title2).foregroundStyle(palette.accent)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("选择你的本地世界").font(.subheadline.weight(.semibold))
                        Text("建房后系统会分配 8 位房间号，复制给好友即可邀请他们加入。")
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

                VStack(alignment: .leading, spacing: 6) {
                    Toggle("隐藏房间", isOn: $hidden)
                        .font(.subheadline.weight(.semibold)).tint(palette.accent).disabled(busy)
                        .accessibilityIdentifier("nclr.multiplayer.hidden")
                    Text(hidden ? "仅可用完整的 8 位房间号查找。知道号码的人都可以尝试加入，建议同时设置密码。" : "当前房间将出现在公开列表，登录社区的玩家都能看到。")
                        .font(.footnote).foregroundStyle(palette.secondary)
                }.padding(14).communityPanel(palette)

                VStack(alignment: .leading, spacing: 6) {
                    Toggle("允许离线游戏账号", isOn: $allowOffline)
                        .font(.subheadline.weight(.semibold))
                        .tint(palette.accent)
                        .disabled(!canRequireMicrosoft || busy)
                        .accessibilityIdentifier("nclr.multiplayer.allowOffline")
                    Text(allowOffline
                         ? "成员仍需登录 NCLR 社区。访客进度按游戏名保存，请使用不同的游戏名。"
                         : "成员进入世界时需要通过微软正版验证。切换验证方式后，访客的背包和进度可能不同。")
                        .font(.footnote).foregroundStyle(palette.secondary)
                    if !canRequireMicrosoft {
                        Text("房主使用微软游戏账号时可以关闭此选项。")
                            .font(.footnote).foregroundStyle(palette.secondary)
                    }
                }.padding(14).communityPanel(palette)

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

                if let error { Text(error).font(.footnote).foregroundStyle(.red) }
                Text("创建后进入独立大厅，好友可以先加入。回主页启动游戏后，会自动打开所选存档并开启 P2P 联机。")
                    .font(.footnote).foregroundStyle(palette.secondary)
            }.padding(.horizontal, 18).padding(.vertical, 16)
        }
        .frame(maxWidth: 700).frame(maxWidth: .infinity)
        .foregroundStyle(palette.foreground)
        .background { palette.canvas.ignoresSafeArea() }
        .navigationTitle("创建联机房间")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("取消") { dismiss() }.tint(palette.foreground).disabled(busy)
            }
            ToolbarItem(placement: .confirmationAction) {
                Button { Task { await create() } } label: {
                    if busy { ProgressView() } else { Text("创建").fontWeight(.semibold) }
                }
                .tint(palette.accent)
                .disabled(!valid)
                .accessibilityIdentifier("nclr.multiplayer.create.confirm")
            }
        }
        .interactiveDismissDisabled(busy)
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
            _ = try await model.createRoom(world: world, password: password, hidden: hidden, allowOffline: allowOffline, session: session)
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
        password.utf16.count <= 64 && (room.hasLobby || room.status == "open") && !room.isHost && !needsPassword && !busy
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("取消") { dismiss() }.disabled(busy).frame(minWidth: 54, minHeight: 44)
                Spacer()
                Text("加入联机房间 #\(room.id)").font(.headline).monospacedDigit()
                Spacer()
                Button { Task { await join() } } label: {
                    if busy { ProgressView() } else { Text("进入大厅").fontWeight(.semibold) }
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

                    Text("使用离线游戏账号进入世界，需要房主在建房时开启“允许离线游戏账号”。")
                        .font(.footnote).foregroundStyle(palette.secondary)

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
                        Text("房主的双端和服务端模组需要安装并启用，版本和加载状态也会在游戏启动时复核。")
                            .font(.footnote).foregroundStyle(palette.secondary)
                        if checks.isEmpty {
                            Label("当前实例符合房间模组要求。", systemImage: "checkmark.circle.fill")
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
                            Label("可以先进入大厅聊天。连接世界前，请在“模组”分页修复以上 \(blockers) 项，再回到大厅检查。", systemImage: "xmark.octagon.fill")
                                .font(.footnote.weight(.medium)).foregroundStyle(.red)
                        }
                    }
                    if let error { Text(error).font(.footnote).foregroundStyle(.red) }
                }.padding(.horizontal, 18).padding(.vertical, 16)
            }
        }
        .interactiveDismissDisabled(busy)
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
