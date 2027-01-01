import Combine
import Foundation
import Security
import Network

typealias CommunityJSON = [String: Any]

struct CommunityUser: Codable, Equatable {
    let username: String
    let name: String
    let avatar: String?
    let bio: String
    let hidden: Bool
    let developer: Bool
    let preferences: [String: Bool]
    let createdAt: String?
    let roles: [String]

    var isSuperadmin: Bool { roles.contains("superadmin") }

    private enum CodingKeys: String, CodingKey {
        case username, name, avatar, bio, hidden, developer, preferences, createdAt, roles
    }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        username = try values.decode(String.self, forKey: .username)
        name = try values.decode(String.self, forKey: .name)
        avatar = try values.decodeIfPresent(String.self, forKey: .avatar)
        bio = try values.decodeIfPresent(String.self, forKey: .bio) ?? ""
        hidden = try values.decodeIfPresent(Bool.self, forKey: .hidden) ?? false
        developer = try values.decodeIfPresent(Bool.self, forKey: .developer) ?? false
        preferences = try values.decodeIfPresent([String: Bool].self, forKey: .preferences) ?? [:]
        createdAt = try values.decodeIfPresent(String.self, forKey: .createdAt)
        roles = try values.decodeIfPresent([String].self, forKey: .roles) ?? []
    }

    func encode(to encoder: Encoder) throws {
        var values = encoder.container(keyedBy: CodingKeys.self)
        try values.encode(username, forKey: .username)
        try values.encode(name, forKey: .name)
        try values.encodeIfPresent(avatar, forKey: .avatar)
        try values.encode(bio, forKey: .bio)
        try values.encode(hidden, forKey: .hidden)
        try values.encode(developer, forKey: .developer)
        try values.encode(preferences, forKey: .preferences)
        try values.encodeIfPresent(createdAt, forKey: .createdAt)
        try values.encode(roles, forKey: .roles)
    }

    init?(_ json: CommunityJSON?) {
        guard let json, let username = json["username"] as? String,
              Self.validID(username) else { return nil }
        self.username = username
        let display = json["displayName"] as? String ?? ""
        name = display.isEmpty ? username : display
        avatar = json["avatar"] as? String
        bio = json["bio"] as? String ?? ""
        hidden = (json["private"] as? NSNumber)?.boolValue == true
        developer = (json["developer"] as? NSNumber)?.boolValue == true
        preferences = json["preferences"] as? [String: Bool] ?? [:]
        createdAt = json["createdAt"] as? String
        roles = (json["roles"] as? [String] ?? []).filter { !$0.isEmpty && $0.count <= 64 }
    }

    static func validID(_ value: String) -> Bool {
        !value.isEmpty && value.utf8.count <= 160 && value.utf8.allSatisfy {
            (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || $0 == 45 || $0 == 95
        }
    }

    static func image(_ hash: String?) -> URL? {
        guard let hash, hash.utf8.count == 64, hash.allSatisfy(\.isHexDigit) else { return nil }
        return URL(string: "https://nclauncher.top/media/\(hash).webp")
    }
}

enum CommunityError: LocalizedError {
    case invalid, expired, storage, offline, changed, http(Int, String)
    var errorDescription: String? {
        switch self {
        case .invalid: return "社区返回的数据不完整，请稍后再试。"
        case .expired: return "社区登录已过期，请重新登录。"
        case .storage: return "无法访问系统钥匙串，请解锁设备后重试。"
        case .offline: return "无法连接社区，请检查网络后重试。"
        case .changed: return "当前社区账户状态已变化。"
        case let .http(status, code):
            if code == "invalid_credentials" { return "用户名或密码不正确。" }
            if code == "feature_disabled" { return "社区暂时关闭了这项功能。" }
            if code == "report_exists" { return "已有待处理的举报。" }
            if code == "invalid_media" { return "头像不可用，请重新选择图片。" }
            switch code {
            case "room_not_ready": return "房主尚未打开世界，请在房间大厅等待。"
            case "room_kicked": return "你已被房主移出房间，本场无法再次加入。"
            case "room_membership_lost": return "房间席位已失效，请重新加入。"
            case "room_host_required": return "只有房主可以移出成员。"
            case "room_kick_self": return "房主请使用解散房间。"
            case "room_member_gone": return "该成员已离开房间。"
            case "room_update_required": return "请更新启动器后加入房间大厅。"
            case "room_closed": return "房间已关闭。"
            case "room_failed": return "房主启动联机房间失败，请稍后重试。"
            case "room_owner": return "这是你创建的房间，无需加入。"
            case "room_password_required": return "请输入房间密码。"
            case "invalid_room_password": return "房间密码不正确。"
            case "room_full": return "房间人数已满。"
            case "room_not_found": return "房间不存在或已过期。"
            case "room_id_unavailable": return "暂时无法生成房间号，请稍后重试。"
            case "room_token_required", "invalid_room_token": return "房主状态上报凭据无效，请重新创建房间。"
            default: break
            }
            switch status {
            case 401: return "请重新登录社区账号。"
            case 403: return "当前账号没有操作权限。"
            case 404: return "内容不存在或已隐藏。"
            case 410: return "房间已关闭。"
            case 413: return "图片过大，请重新选择。"
            case 422: return "请检查填写的内容和长度。"
            case 429: return "请求过于频繁，请稍后再试。"
            default: return "社区服务暂不可用（\(status)）。"
            }
        }
    }
}

protocol CommunityVault {
    func read(_ key: String) throws -> Data?
    func store(_ data: Data?, for key: String) throws
    func keys() throws -> [String]
}

private struct CommunityKeychain: CommunityVault {
    private static let service = "top.nclauncher.community.app.v1"

    func query(_ key: String) -> CommunityJSON {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: Self.service,
         kSecAttrAccount as String: key]
    }

    func read(_ key: String) throws -> Data? {
        var request = query(key)
        request[kSecReturnData as String] = true
        var result: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else { throw CommunityError.storage }
        return data
    }

    func store(_ data: Data?, for key: String) throws {
        let request = query(key)
        guard let data else {
            let status = SecItemDelete(request as CFDictionary)
            guard status == errSecSuccess || status == errSecItemNotFound else { throw CommunityError.storage }
            return
        }
        let values: CommunityJSON = [kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly]
        var status = SecItemUpdate(request as CFDictionary, values as CFDictionary)
        if status == errSecItemNotFound {
            status = SecItemAdd(request.merging(values) { _, new in new } as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw CommunityError.storage }
    }

    func keys() throws -> [String] {
        let request: CommunityJSON = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecReturnAttributes as String: true,
            kSecMatchLimit as String: kSecMatchLimitAll
        ]
        var result: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &result)
        if status == errSecItemNotFound { return [] }
        guard status == errSecSuccess, let items = result as? [CommunityJSON] else { throw CommunityError.storage }
        return items.compactMap { $0[kSecAttrAccount as String] as? String }
    }
}

// Neither a credential-bearing POST nor a Bearer header may follow a redirect.
private final class CommunityTransport: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

struct CommunityResult {
    let json: CommunityJSON
    var cached = false
}

private final class CachedCommunityPage {
    let json: CommunityJSON
    let tag: String?
    let date = Date()
    init(_ json: CommunityJSON, _ tag: String?) { self.json = json; self.tag = tag }
}

private struct CommunityCredentials: Codable {
    var user: CommunityUser
    var access: String
    var refresh: String
    var expires: Date

    init(_ json: CommunityJSON, user: CommunityUser) throws {
        guard let access = json["accessToken"] as? String, !access.isEmpty,
              let refresh = json["refreshToken"] as? String, !refresh.isEmpty,
              let ttl = json["expiresIn"] as? Int, ttl > 0 else { throw CommunityError.invalid }
        self.user = user
        self.access = access
        self.refresh = refresh
        expires = Date().addingTimeInterval(Double(ttl))
    }
}

@MainActor
@objc(NCLRCommunitySession)
final class NCLRCommunitySession: NSObject, ObservableObject {
    static let shared = NCLRCommunitySession(vault: CommunityKeychain(), configuration: .ephemeral,
        inboxDirectory: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first)
    private static let accountKey = "launcher-account-v1"
    private static let migrationKey = "launcher-account-migration-v1"

    @Published private(set) var user: CommunityUser?
    @Published private(set) var generation = UUID()
    @Published private(set) var offline = false
    @Published private(set) var favorites = Set<String>()
    @Published private(set) var following = Set<String>()
    // The same ID can identify a post, project and comment. Key both state and totals by reaction path.
    @Published private(set) var likes = Set<String>()
    @Published private(set) var likeCounts = [String: Int]()
    private(set) var reactionRevision = 0
    @Published private(set) var interactionsReady = false
    @Published private(set) var busy = Set<String>()
    @Published private(set) var authMessage: String?

    private let vault: CommunityVault
    private let http: URLSession
    private let inboxDirectory: URL?
    private let cache: NCLRLauncherCache
    private var credentials: CommunityCredentials?
    private var pending = [String: Task<CommunityCredentials, Error>]()
    private var profileTasks = [String: Task<CommunityResult, Error>]()
    private var imageTasks = [URL: Task<Data, Error>]()
    private var interactionsTask: Task<Void, Never>?
    private var interactionError: Error?
    private var updated = Date.distantPast
    private var throttle = [String: Date]()
    private let pages = NSCache<NSString, CachedCommunityPage>()
    private let media = NSCache<NSURL, NSData>()
    private var pathMonitor: NWPathMonitor?
    private var unavailable = false
    private var cacheObserver: NSObjectProtocol?

    init(vault: CommunityVault, configuration: URLSessionConfiguration, monitor: Bool = true,
         inboxDirectory: URL? = nil, cache: NCLRLauncherCache = .shared) {
        self.inboxDirectory = inboxDirectory
        self.vault = vault
        self.cache = cache
        configuration.urlCache = nil
        configuration.httpCookieStorage = nil
        configuration.httpShouldSetCookies = false
        configuration.urlCredentialStorage = nil
        configuration.waitsForConnectivity = false
        configuration.timeoutIntervalForRequest = 10
        configuration.timeoutIntervalForResource = 20
        configuration.httpMaximumConnectionsPerHost = 4
        http = URLSession(configuration: configuration, delegate: CommunityTransport(), delegateQueue: nil)
        super.init()
        pages.totalCostLimit = 12 * 1024 * 1024
        pages.countLimit = 140
        media.totalCostLimit = 8 * 1024 * 1024
        media.countLimit = 100
        cacheObserver = NotificationCenter.default.addObserver(
            forName: .nclrLauncherCacheCleared, object: cache, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.media.removeAllObjects()
                self?.pages.removeAllObjects()
            }
        }
        if monitor {
            let monitor = NWPathMonitor()
            pathMonitor = monitor
            monitor.pathUpdateHandler = { [weak self] path in
                Task { @MainActor in
                    self?.unavailable = path.status == .unsatisfied
                    self?.offline = path.status == .unsatisfied
                }
            }
            monitor.start(queue: DispatchQueue(label: "top.nclauncher.community.network"))
        }
        restoreAccount()
    }

    deinit {
        pathMonitor?.cancel()
        if let cacheObserver { NotificationCenter.default.removeObserver(cacheObserver) }
        http.invalidateAndCancel()
    }

    private static func isLegacyKey(_ key: String) -> Bool {
        key == "guest" || (key.count == 64 && key.allSatisfy(\.isHexDigit))
    }

    private func restoreAccount() {
        do {
            if let data = try vault.read(Self.accountKey) {
                let stored = try JSONDecoder().decode(CommunityCredentials.self, from: data)
                credentials = stored
                user = stored.user
            }
            let legacy = try vault.keys().filter(Self.isLegacyKey)
            if try vault.read(Self.migrationKey) == nil {
                if credentials == nil {
                    var best: (String, Data, CommunityCredentials)?
                    for key in legacy {
                        guard let data = try vault.read(key),
                              let stored = try? JSONDecoder().decode(CommunityCredentials.self, from: data) else { continue }
                        if best == nil || stored.expires > best!.2.expires { best = (key, data, stored) }
                    }
                    if let best {
                        try vault.store(best.1, for: Self.accountKey)
                        adoptLegacyInbox(best.0)
                        credentials = best.2
                        user = best.2.user
                    }
                }
                try vault.store(Data([1]), for: Self.migrationKey)
            }
            for key in legacy {
                try? vault.store(nil, for: key)
                clearInboxFile(key)
            }
        } catch {
            authMessage = CommunityError.storage.localizedDescription
        }
    }

    private func adoptLegacyInbox(_ key: String) {
        guard let old = inboxFile(key), let current = inboxFile(Self.accountKey),
              FileManager.default.fileExists(atPath: old.path) else { return }
        try? FileManager.default.removeItem(at: current)
        do { try FileManager.default.moveItem(at: old, to: current) }
        catch { try? FileManager.default.copyItem(at: old, to: current) }
    }

    // Use the launcher-level account key, never the user's name or bearer token,
    // for the file name.
    private func inboxFile(_ key: String) -> URL? {
        inboxDirectory?.appendingPathComponent("nclr-inbox-v1-\(key).json")
    }

    var currentInboxFile: URL? { credentials == nil ? nil : inboxFile(Self.accountKey) }

    private func clearInboxFile(_ key: String) {
        if let url = inboxFile(key) { try? FileManager.default.removeItem(at: url) }
    }

    // The inbox owns its private cache. Acknowledgements must not evict public
    // project details or fall back to an old, unread copy in the generic GET cache.
    func notifications(page: Int, owner: UUID) async throws -> CommunityJSON {
        try check(owner)
        if unavailable { throw CommunityError.offline }
        return try await authorized("v1/notifications", page: page)
    }

    func acknowledgeNotification(_ id: String?, owner: UUID) async throws {
        try check(owner)
        if unavailable { throw CommunityError.offline }
        let body: CommunityJSON = id.map { ["id": $0] } ?? ["all": true]
        _ = try await authorized("v1/notifications/read", method: "POST", body: body)
    }

    // Capture the previous account before replacing credentials. A delayed
    // request is scoped to this exact admission, even after a rapid rejoin.
    private func takeRoom() -> (String, String)? {
        #if os(iOS)
        guard let raw = NCLRRoomActiveContext(), let id = raw["roomID"] as? String,
              let seat = raw["seat"] as? String, raw["accountOwner"] as? String == user?.username else { return nil }
        NCLRRoomSessionReset()
        return ("v1/launcher/rooms/\(id)/leave", seat)
        #else
        return nil
        #endif
    }

    private func reset() {
        if let (path, seat) = takeRoom(), let token = credentials?.access {
            Task { _ = try? await request(path, method: "POST", token: token, body: ["seat": seat]) }
        }
        generation = UUID()
        credentials = nil
        user = nil
        authMessage = nil
        interactionsTask?.cancel()
        interactionsTask = nil
        interactionsReady = false
        interactionError = nil
        updated = .distantPast
        favorites = []; following = []; likes = []; likeCounts = [:]; busy = []
        reactionRevision &+= 1
        for task in profileTasks.values { task.cancel() }
        profileTasks.removeAll()
        pages.removeAllObjects()
        media.removeAllObjects()
    }

    private func save(_ pair: CommunityCredentials) throws {
        try vault.store(JSONEncoder().encode(pair), for: Self.accountKey)
        credentials = pair
        if user != pair.user { user = pair.user }
        authMessage = nil
    }

    private func expire() {
        try? vault.store(nil, for: Self.accountKey)
        clearInboxFile(Self.accountKey)
        reset()
        authMessage = CommunityError.expired.localizedDescription
    }

    private func check(_ id: UUID) throws {
        guard generation == id else { throw CommunityError.changed }
        try Task.checkCancellation()
    }

    private func request(_ path: String, method: String = "GET", token: String? = nil,
                         body: CommunityJSON? = nil, jpeg: Data? = nil, tag: String? = nil,
                         page: Int? = nil) async throws -> (CommunityJSON, HTTPURLResponse) {
        guard path.split(separator: "/", omittingEmptySubsequences: false)
            .allSatisfy({ CommunityUser.validID(String($0)) }),
            var url = URLComponents(string: "https://nclauncher.top/api/\(path)") else { throw CommunityError.invalid }
        if let page {
            url.queryItems = [URLQueryItem(name: "page", value: String(page)), URLQueryItem(name: "limit", value: "30")]
        }
        guard let endpoint = url.url else { throw CommunityError.invalid }
        let limitKey = method + path
        if let until = throttle[limitKey], until > Date() { throw CommunityError.http(429, "") }
        var req = URLRequest(url: endpoint, cachePolicy: .reloadIgnoringLocalCacheData)
        req.httpMethod = method
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        if let token { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        if let tag { req.setValue(tag, forHTTPHeaderField: "If-None-Match") }
        if let jpeg {
            req.httpBody = jpeg
            req.setValue("image/jpeg", forHTTPHeaderField: "Content-Type")
        } else if let body {
            req.httpBody = try JSONSerialization.data(withJSONObject: body)
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        let owner = generation
        let data: Data, response: URLResponse
        do {
            (data, response) = try await perform(req, owner: owner)
        } catch let error as URLError {
            try Task.checkCancellation()
            if error.code == .notConnectedToInternet { offline = true }
            throw CommunityError.offline
        }
        guard let result = response as? HTTPURLResponse else { throw CommunityError.invalid }
        offline = unavailable
        let status = result.statusCode
        let json = data.isEmpty ? [:] : (try? JSONSerialization.jsonObject(with: data)) as? CommunityJSON
        if status == 429 {
            let wait = Double(result.value(forHTTPHeaderField: "Retry-After") ?? "") ?? 30
            throttle[limitKey] = Date().addingTimeInterval(max(1, wait))
        }
        guard (200..<300).contains(status) || (status == 304 && tag != nil) else {
            let code = (json?["error"] as? CommunityJSON)?["code"] as? String ?? ""
            throw CommunityError.http(status, code)
        }
        guard let json else { throw CommunityError.invalid }
        return (json, result)
    }

    // A timed-out write may already have reached the server. Only retry GETs.
    private func perform(_ request: URLRequest, owner: UUID) async throws -> (Data, URLResponse) {
        do {
            let result = try await http.data(for: request)
            let status = (result.1 as? HTTPURLResponse)?.statusCode ?? 0
            if request.httpMethod != "GET" || ![502, 503, 504].contains(status) { return result }
        } catch let error as URLError {
            guard request.httpMethod == "GET",
                  [.networkConnectionLost, .cannotConnectToHost].contains(error.code) else { throw error }
        }
        try await Task.sleep(nanoseconds: 450_000_000)
        try check(owner)
        return try await http.data(for: request)
    }

    func login(username: String, password: String) async throws {
        try Task.checkCancellation()
        let id = generation
        guard credentials == nil else { throw CommunityError.changed }
        let (response, _) = try await request("auth/login", method: "POST",
            body: ["username": username.trimmingCharacters(in: .whitespacesAndNewlines),
                   "password": password, "kind": "app", "label": "NCLR · iOS"])
        try check(id)
        var identity = CommunityUser(response["user"] as? CommunityJSON)
        if identity == nil, let token = response["accessToken"] as? String {
            let (me, _) = try await request("auth/session", token: token)
            try check(id)
            identity = CommunityUser(me["user"] as? CommunityJSON)
        }
        guard let identity else { throw CommunityError.invalid }
        let pair = try CommunityCredentials(response, user: identity)
        try vault.store(JSONEncoder().encode(pair), for: Self.accountKey)
        clearInboxFile(Self.accountKey)
        reset()
        credentials = pair
        user = pair.user
    }

    func logout() throws {
        let old = credentials
        let rotating = pending[Self.accountKey]
        try vault.store(nil, for: Self.accountKey)
        clearInboxFile(Self.accountKey)
        for key in (try? vault.keys())?.filter(Self.isLegacyKey) ?? [] {
            try? vault.store(nil, for: key)
            clearInboxFile(key)
        }
        try? vault.store(Data([1]), for: Self.migrationKey)
        let room = takeRoom()
        reset()
        guard let old else { return }
        // Never hold the UI open for revocation. A pending refresh handles its
        // own rotated access token when it sees that the vault was cleared.
        Task {
            var token = old.access
            if rotating == nil, old.expires <= Date(), !unavailable,
               let (json, _) = try? await request("auth/refresh", method: "POST", body: ["refreshToken": old.refresh]),
               let access = json["accessToken"] as? String {
                token = access
            }
            if let (path, seat) = room {
                _ = try? await request(path, method: "POST", token: token, body: ["seat": seat])
            }
            _ = try? await request("auth/logout", method: "POST", token: token)
        }
    }

    // The refresh token is single use. A shared, uncancelled task owns the rotation,
    // even if the initiating view disappeared or the community account changed.
    private func access(rejected: String? = nil) async throws -> String {
        guard let old = credentials else { throw CommunityError.expired }
        if old.access != rejected, old.expires.timeIntervalSinceNow > 45 { return old.access }
        let key = Self.accountKey, id = generation
        let task: Task<CommunityCredentials, Error>
        if let existing = pending[key] {
            task = existing
        } else {
            task = Task {
                defer { pending[key] = nil }
                do {
                    let (json, _) = try await request("auth/refresh", method: "POST", body: ["refreshToken":old.refresh])
                    guard let data = try vault.read(key),
                          let current = try? JSONDecoder().decode(CommunityCredentials.self, from: data),
                          current.refresh == old.refresh else {
                        if let token = json["accessToken"] as? String {
                            _ = try? await request("auth/logout", method: "POST", token: token)
                        }
                        throw CommunityError.changed
                    }
                    let pair = try CommunityCredentials(json, user: current.user)
                    do { try vault.store(JSONEncoder().encode(pair), for: key) }
                    catch { try? vault.store(nil, for: key); throw CommunityError.storage }
                    if credentials?.refresh == old.refresh { credentials = pair }
                    return pair
                } catch let error as CommunityError {
                    switch error {
                    case .http(401, _), .http(403, _), .invalid, .storage:
                        if credentials?.refresh == old.refresh { expire() }
                    default: break
                    }
                    throw error
                }
            }
            pending[key] = task
        }
        let pair = try await task.value
        try check(id)
        guard credentials?.access == pair.access else { throw CommunityError.changed }
        return pair.access
    }

    private func authorized(_ path: String, method: String = "GET", body: CommunityJSON? = nil,
                            jpeg: Data? = nil, page: Int? = nil) async throws -> CommunityJSON {
        let id = generation
        var token = try await access()
        for attempt in 0...1 {
            try check(id)
            do {
                let (json, _) = try await request(path, method: method, token: token, body: body, jpeg: jpeg, page: page)
                try check(id)
                if path != "auth/session" || json["user"] is CommunityJSON { return json }
            } catch CommunityError.http(401, _) { try check(id) }
            if attempt == 0 { token = try await access(rejected: token) }
        }
        if credentials?.access == token { expire() }
        throw CommunityError.expired
    }

    func read(_ path: String, authenticated: Bool = false, page: Int? = nil) async throws -> CommunityResult {
        let id = generation
        let revision = reactionRevision
        let key = "\(authenticated):\(path):\(page ?? 0)" as NSString
        let cached = pages.object(forKey: key)
        let json: CommunityJSON
        var tag: String?
        do {
            if authenticated {
                json = try await authorized("v1/" + path, page: page)
            } else {
                let (result, response) = try await request("v1/" + path, tag: cached?.tag, page: page)
                json = response.statusCode == 304 ? (cached?.json ?? [:]) : result
                tag = response.value(forHTTPHeaderField: "ETag") ?? (response.statusCode == 304 ? cached?.tag : nil)
            }
        } catch {
            try check(id)
            switch error {
            case CommunityError.offline, CommunityError.http(500...599, _), CommunityError.http(429, _):
                if let cached { return CommunityResult(json: cached.json, cached: true) }
            case CommunityError.http(403, _), CommunityError.http(404, _): pages.removeObject(forKey: key)
            default: break
            }
            throw error
        }
        try check(id)
        guard page == nil || (json["items"] is [CommunityJSON] &&
               (json["disabled"] as? Bool == true || (json["page"] as? Int == page && json["hasMore"] is Bool))),
              !path.hasPrefix("users/") || path.split(separator: "/").count != 2 ||
              (json["username"] as? String == String(path.dropFirst(6)) && json["private"] is NSNumber) else {
            throw CommunityError.invalid
        }
        if path == "me/interactions" {
            guard json["favorites"] is [String], json["following"] is [String],
                  json["reactions"] is [CommunityJSON] else { throw CommunityError.invalid }
        }
        if path == "feed" {
            refreshCounts(.post, json["items"], since: revision)
        } else if path.hasPrefix("users/") {
            refreshCounts(.post, json["activity"], since: revision)
        } else if path.hasSuffix("/comments") {
            refreshCounts(.comment, json["items"], since: revision)
        }
        let cost = (try? JSONSerialization.data(withJSONObject: json).count) ?? 1024
        pages.setObject(CachedCommunityPage(json, tag), forKey: key, cost: cost)
        return CommunityResult(json: json)
    }

    // Only public content-addressed images. Do not use website cookies or
    // carry an authenticated header to an image URL.
    func publicImage(_ url: URL) async throws -> Data {
        guard NCLRLauncherCache.isCommunityImageURL(url) else { throw CommunityError.invalid }
        if let bytes = media.object(forKey: url as NSURL) { return bytes as Data }
        if let pending = imageTasks[url] {
            let bytes = try await pending.value
            media.setObject(bytes as NSData, forKey: url as NSURL, cost: bytes.count)
            return bytes
        }
        let cache = self.cache
        let http = self.http
        let task = Task { () throws -> Data in
            if let saved = await cache.communityImage(for: url) {
                try Task.checkCancellation()
                return saved
            }
            var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
            request.setValue("image/webp", forHTTPHeaderField: "Accept")
            let bytes: Data
            let response: URLResponse
            do {
                (bytes, response) = try await http.data(for: request)
            } catch is URLError {
                throw CommunityError.offline
            }
            guard (response as? HTTPURLResponse)?.statusCode == 200, !bytes.isEmpty,
                  bytes.count <= NCLRLauncherCache.maximumImageBytes else { throw CommunityError.invalid }
            try Task.checkCancellation()
            await cache.storeCommunityImage(bytes, for: url)
            return bytes
        }
        imageTasks[url] = task
        defer { imageTasks[url] = nil }
        let bytes = try await task.value
        media.setObject(bytes as NSData, forKey: url as NSURL, cost: bytes.count)
        return bytes
    }

    func publicProfile(_ username: String, recent: Bool = false) async throws -> CommunityResult {
        guard CommunityUser.validID(username) else { throw CommunityError.invalid }
        if recent, let page = pages.object(forKey: "false:users/\(username):0" as NSString),
           Date().timeIntervalSince(page.date) < 120 { return CommunityResult(json: page.json) }
        if let pending = profileTasks[username] { return try await pending.value }
        let id = generation
        let task = Task {
            try check(id)
            return try await read("users/" + username)
        }
        profileTasks[username] = task
        defer { if id == generation { profileTasks[username] = nil } }
        return try await task.value
    }

    @discardableResult
    func write(_ path: String, _ method: String, _ body: CommunityJSON? = nil) async throws -> CommunityJSON {
        if unavailable { throw CommunityError.offline }
        let result = try await authorized("v1/" + path, method: method, body: body)
        pages.removeAllObjects()
        return result
    }

    func syncProfile() async throws {
        guard credentials != nil else { return }
        let json = try await authorized("auth/session")
        guard let account = CommunityUser(json["user"] as? CommunityJSON),
              account.username == user?.username, var pair = credentials else { throw CommunityError.invalid }
        pair.user = account
        try save(pair)
    }

    // A community session may have a cached profile long after it was revoked.
    // Only expose the rooms UI after the server confirms this exact account.
    func verifyRoomAccount() async throws -> UUID {
        guard user != nil, credentials != nil else { throw CommunityError.expired }
        if unavailable { throw CommunityError.offline }
        let owner = generation
        try await syncProfile()
        try check(owner)
        return owner
    }

    // Bind queued actions to the account that opened the UI. Never serve rooms
    // from the catalogue cache or retry an old action in a later community session.
    func roomRequest(_ path: String, for owner: UUID, method: String = "GET",
                     body: CommunityJSON? = nil) async throws -> CommunityJSON {
        try check(owner)
        guard user != nil else { throw CommunityError.expired }
        if unavailable { throw CommunityError.offline }
        return try await authorized("v1/launcher/" + path, method: method, body: body)
    }

    func edit(name: String, bio: String, hidden: Bool, image: Data?, remove: Bool) async throws {
        guard !unavailable else { throw CommunityError.offline }
        let id = generation
        try await syncProfile()
        try check(id)
        guard let user else { throw CommunityError.expired }
        var avatar = remove ? nil : user.avatar
        if let image {
            guard image.count <= 153600 else { throw CommunityError.invalid }
            let json = try await authorized("v1/media/avatar", method: "POST", jpeg: image)
            guard let hash = json["hash"] as? String, CommunityUser.image(hash) != nil else { throw CommunityError.invalid }
            avatar = hash
        }
        try check(id)
        let body: CommunityJSON = ["displayName": name, "bio": bio, "private": hidden,
                                   "avatar": avatar as Any? ?? NSNull(), "preferences": user.preferences]
        let result = try await authorized("auth/profile", method: "PATCH", body: body)
        pages.removeAllObjects()
        if let account = CommunityUser(result["user"] as? CommunityJSON),
           account.username == user.username, var pair = credentials {
            pair.user = account
            try save(pair)
        } else { try await syncProfile() }
    }

    func loadInteractions(force: Bool = false) async {
        guard user != nil else { return }
        if let task = interactionsTask { return await task.value }
        guard busy.isEmpty || interactionsReady == false else { return }
        guard force || !interactionsReady || Date().timeIntervalSince(updated) > 60 else { return }
        let id = generation
        let task = Task {
            defer { if generation == id { interactionsTask = nil } }
            do {
                try check(id)
                let result = try await read("me/interactions", authenticated: true)
                guard let projects = result.json["favorites"] as? [String],
                      let people = result.json["following"] as? [String],
                      let reactions = result.json["reactions"] as? [CommunityJSON] else { throw CommunityError.invalid }
                try check(id)
                favorites = Set(projects)
                following = Set(people)
                likes = Set(reactions.compactMap { row in
                    guard let raw = row["kind"] as? String, let kind = ReactionKind(rawValue: raw),
                          let key = row["target"] as? String, CommunityUser.validID(key) else { return nil }
                    return Interaction.like(kind, key).path
                })
                interactionsReady = !result.cached
                interactionError = result.cached ? CommunityError.offline : nil
                if !result.cached { updated = Date() }
            } catch {
                if generation == id { interactionsReady = false; interactionError = error }
            }
        }
        interactionsTask = task
        await task.value
    }

    enum ReactionKind: String { case comment, post, project }

    enum Interaction {
        case favorite(String, String), follow(String), like(ReactionKind, String)
        var path: String {
            switch self {
            case let .favorite(slug, _): "projects/\(slug)/favorite"
            case let .follow(username): "users/\(username)/follow"
            case let .like(kind, key): "reactions/\(kind.rawValue)/\(key)"
            }
        }
    }

    // Keep multiple visible copies (feed and author profile) in sync. A GET started
    // before a successful PUT must not replace the server's newer total.
    private func refreshCounts(_ kind: ReactionKind, _ rows: Any?, since revision: Int) {
        guard revision == reactionRevision, !likeCounts.isEmpty, let rows = rows as? [CommunityJSON] else { return }
        for row in rows {
            guard let key = row["id"] as? String, let count = row["likes"] as? Int else { continue }
            let path = Interaction.like(kind, key).path
            if let previous = likeCounts[path], previous != count, count >= 0 { likeCounts[path] = count }
        }
    }

    func refreshProjectCount(_ key: String, total: Int, since revision: Int, onlyIfTracked: Bool = false) {
        let path = Interaction.like(.project, key).path
        guard revision == reactionRevision, total >= 0, !onlyIfTracked || likeCounts[path] != nil else { return }
        if likeCounts[path] != total { likeCounts[path] = total }
    }

    @discardableResult
    func toggle(_ action: Interaction, count: Int? = nil) async throws -> Bool? {
        let id = generation
        await loadInteractions()
        try check(id)
        guard interactionsReady else { throw interactionError ?? CommunityError.offline }
        let path = action.path
        let value: String, list: ReferenceWritableKeyPath<NCLRCommunitySession, Set<String>>
        switch action {
        case let .favorite(_, key): value = key; list = \.favorites
        case let .follow(username): value = username; list = \.following
        case .like: value = path; list = \.likes
        }
        guard busy.insert(path).inserted else { return nil }
        defer { if id == generation { busy.remove(path) } }
        let enabled = !self[keyPath: list].contains(value)
        let response = try await write(path, "PUT", ["enabled": enabled])
        try check(id)
        if case .like = action {
            guard response["enabled"] as? Bool == enabled else { throw CommunityError.invalid }
            reactionRevision &+= 1
            if let total = response["likes"] as? Int, total >= 0 {
                likeCounts[path] = total
            } else if let previous = likeCounts[path] ?? count, previous >= 0 {
                // Older servers only return the enabled flag for comments and posts.
                likeCounts[path] = max(0, min(previous, Int.max - 1) + (enabled ? 1 : -1))
            }
        }
        if enabled { self[keyPath: list].insert(value) } else { self[keyPath: list].remove(value) }
        return enabled
    }
}

// Page numbers are a property of the server response, not of the filtered or
// grouped rows on screen. Keep earlier pages when a later one cannot load.
@MainActor
final class CommunityPages<Row: Identifiable>: ObservableObject {
    @Published private(set) var items = [Row]()
    @Published private(set) var page = 0
    @Published private(set) var hasMore = false
    @Published private(set) var disabled = false
    @Published private(set) var canManage = false
    @Published private(set) var cached = false
    @Published private(set) var loading = false
    @Published private(set) var error: String?
    private let path: String
    private let authenticated: Bool
    private let parse: (CommunityJSON, Int) -> Row?
    private var requestID = UUID()
    private var identity: UUID?
    private var failedPage = 1

    init(_ path: String, authenticated: Bool = true, parse: @escaping (CommunityJSON, Int) -> Row?) {
        self.path = path
        self.authenticated = authenticated
        self.parse = parse
    }

    func next() async {
        guard !loading, hasMore || error != nil else { return }
        await load(page: error == nil ? page + 1 : failedPage)
    }

    func load(page number: Int = 1, session provided: NCLRCommunitySession? = nil) async {
        let session = provided ?? NCLRCommunitySession.shared
        let owner = session.generation
        if identity != owner { clear(); identity = owner }
        let id = UUID()
        requestID = id
        loading = true
        error = nil
        defer { if id == requestID { loading = false } }
        do {
            let result = try await session.read(path, authenticated: authenticated, page: number)
            guard requestID == id, session.generation == owner, !Task.isCancelled else { return }
            let json = result.json
            let disabled = json["disabled"] as? Bool == true
            let manager = json["canManage"] as? Bool == true
            guard let rows = json["items"] as? [CommunityJSON] else { throw CommunityError.invalid }
            if number > 1 && manager != canManage { await load(session: session); return }
            var combined = number == 1 || disabled ? [] : items
            var seen = Set(combined.map(\.id))
            let offset = combined.count
            for (index, raw) in rows.enumerated() {
                if let row = parse(raw, index + offset), seen.insert(row.id).inserted { combined.append(row) }
            }
            self.disabled = disabled
            canManage = manager
            items = combined
            page = number
            hasMore = !disabled && (json["hasMore"] as? Bool == true)
            cached = result.cached || (number > 1 && cached)
        } catch {
            guard requestID == id, session.generation == owner, !Task.isCancelled else { return }
            if case CommunityError.http(401...404, _) = error { clear() }
            failedPage = page == 0 ? 1 : number
            self.error = error.localizedDescription
        }
    }

    // The website has paged lists but no single-comment, single-post or
    // feedback-header lookup. Bound automatic work and leave paging available.
    func locate(_ id: Row.ID) async {
        await load()
        while !Task.isCancelled, error == nil, !cached, hasMore, page < 3,
              !items.contains(where: { $0.id == id }) {
            let before = page
            await next()
            if page == before { break }
        }
    }

    func refreshThroughLastPage() async {
        let count = max(1, page)
        let owner = identity
        await load()
        while identity == owner, hasMore, !cached, error == nil, page < count + 1, !Task.isCancelled {
            let previous = page
            await next()
            guard page > previous else { break }
        }
    }

    func update(_ item: Row) {
        if let index = items.firstIndex(where: { $0.id == item.id }) { items[index] = item }
    }

    func remove(_ id: Row.ID) { items.removeAll { $0.id == id } }

    private func clear() {
        items = []
        canManage = false
        disabled = false
        hasMore = false
        cached = false
        page = 0
    }
}

enum CommunityFeedbackCategory: String, CaseIterable {
    case compatibility, bug, request, other
    var title: String {
        switch self {
        case .compatibility: "兼容性"
        case .bug: "问题报告"
        case .request: "功能建议"
        case .other: "其他"
        }
    }
}

enum CommunityFeedbackState: String, CaseIterable {
    case open, processing = "in_progress", resolved, closed
    var title: String {
        switch self {
        case .open: "待处理"
        case .processing: "处理中"
        case .resolved: "已解决"
        case .closed: "已关闭"
        }
    }
}

struct CommunityPost: Identifiable, Hashable {
    let id: String
    let username: String
    let display: String
    var body: String
    let date: String
    let parent: String?
    let author: Bool
    var likes: Int

    init?(_ raw: CommunityJSON, replyIndex: Int? = nil) {
        guard let key = raw["id"] as? String ?? replyIndex.map({ "reply-\($0)" }), CommunityUser.validID(key),
              let username = raw["username"] as? String, CommunityUser.validID(username),
              let body = raw["body"] as? String, let date = raw["createdAt"] as? String else { return nil }
        id = key
        self.username = username
        display = raw["displayName"] as? String ?? username
        self.body = body
        self.date = date
        parent = raw["parent"] as? String
        author = (raw["projectAuthor"] as? NSNumber)?.boolValue == true
        likes = raw["likes"] as? Int ?? 0
    }

    struct Thread: Identifiable {
        let root: CommunityPost
        var replies: [CommunityPost] = []
        var id: String { root.id }
    }

    // Comments arrive oldest first. Preserve reply targets without recursive
    // layout or unbounded indentation. A deleted parent never hides its children.
    static func threads(_ posts: [Self]) -> [Thread] {
        var groups: [Thread] = []
        var indexes: [String: Int] = [:]
        for post in posts {
            if let parent = post.parent, let index = indexes[parent] {
                groups[index].replies.append(post)
                indexes[post.id] = index
            } else {
                indexes[post.id] = groups.count
                groups.append(Thread(root: post))
            }
        }
        return groups
    }
}

struct CommunityFeedback: Identifiable, Hashable {
    let post: CommunityPost
    let category: CommunityFeedbackCategory
    var state: CommunityFeedbackState
    var id: String { post.id }

    init?(_ raw: CommunityJSON) {
        guard let post = CommunityPost(raw),
              let category = CommunityFeedbackCategory(rawValue: raw["category"] as? String ?? ""),
              let state = CommunityFeedbackState(rawValue: raw["status"] as? String ?? "") else { return nil }
        self.post = post
        self.category = category
        self.state = state
    }
}
