// macOS: swiftc -swift-version 5 ios/NCLRLauncherCache.swift ios/NCLRCommunitySession.swift tests/community-session.swift -o /tmp/community-tests
import Foundation

private final class MemoryVault: CommunityVault {
    var values: [String: Data] = [:]
    var locked = false
    func read(_ key: String) throws -> Data? { values[key] }
    func store(_ data: Data?, for key: String) throws {
        if locked { throw CommunityError.storage }
        values[key] = data
    }
    func keys() throws -> [String] { Array(values.keys) }
    var hasCredentials: Bool {
        values.values.contains { data in
            guard let object = try? JSONSerialization.jsonObject(with: data) as? CommunityJSON else { return false }
            return object["access"] is String && object["refresh"] is String
        }
    }
}

private final class Mock: URLProtocol {
    struct Reply {
        let status: Int
        let json: CommunityJSON
        let headers: [String: String]
        let delay: Double
        init(_ status: Int = 200, _ json: CommunityJSON = [:], headers: [String: String] = [:], delay: Double = 0) {
            self.status = status
            self.json = json
            self.headers = headers
            self.delay = delay
        }
    }
    static let lock = NSLock()
    static var responses = [String: [Reply]]()
    static var log = [(String, String?, CommunityJSON, String?)]()

    static func enqueue(_ path: String, _ reply: Reply) {
        lock.lock()
        defer { lock.unlock() }
        responses[path, default: []].append(reply)
    }

    static func calls(_ path: String) -> [(String, String?, CommunityJSON, String?)] {
        lock.lock()
        defer { lock.unlock() }
        return log.filter { $0.0 == path }
    }

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        let url = request.url!
        precondition(url.host == "nclauncher.top" && url.scheme == "https" && url.path.hasPrefix("/api/"))
        precondition(request.value(forHTTPHeaderField: "Cookie") == nil)
        let name = request.httpMethod! + " " + url.path.dropFirst(5)
        let auth = request.value(forHTTPHeaderField: "Authorization")
        if name.contains("login") || name.contains("refresh") || name.hasPrefix("GET v1/users") ||
           name.hasSuffix("comments") && name.hasPrefix("GET") { precondition(auth == nil) }
        if let query = url.query { precondition(query.contains("page=") && query.contains("limit=30")) }
        var data = request.httpBody ?? Data()
        if let stream = request.httpBodyStream {
            stream.open()
            defer { stream.close() }
            var bytes = [UInt8](repeating: 0, count: 1024)
            while stream.hasBytesAvailable {
                let count = stream.read(&bytes, maxLength: bytes.count)
                if count <= 0 { break }
                data.append(contentsOf: bytes.prefix(count))
            }
        }
        let body = (try? JSONSerialization.jsonObject(with: data)) as? CommunityJSON ?? [:]
        if name == "POST v1/media/avatar" {
            precondition(data == Data([1, 2, 3]) && request.value(forHTTPHeaderField: "Content-Type") == "image/jpeg")
        }
        Self.lock.lock()
        Self.log.append((name, auth, body, request.value(forHTTPHeaderField: "If-None-Match")))
        guard Self.responses[name]?.isEmpty == false else { fatalError("Unexpected request \(name)") }
        let result = Self.responses[name]!.removeFirst()
        Self.lock.unlock()
        if result.status == 0 {
            client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
            return
        }
        if result.delay > 0 { Thread.sleep(forTimeInterval: result.delay) }
        let response = HTTPURLResponse(url: url, statusCode: result.status, httpVersion: nil, headerFields: result.headers)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        if ![204, 304].contains(result.status) {
            client?.urlProtocol(self, didLoad: try! JSONSerialization.data(withJSONObject: result.json))
        }
        client?.urlProtocolDidFinishLoading(self)
    }
}

@main struct CommunityTests {
    static func storedCredentials(_ username: String, access: String, refresh: String, expires: Date) throws -> Data {
        let user: CommunityJSON = [
            "username": username, "name": username, "bio": "", "hidden": false, "developer": false,
            "preferences": [String: Bool](), "roles": [String]()
        ]
        return try JSONSerialization.data(withJSONObject: [
            "user": user, "access": access, "refresh": refresh,
            "expires": expires.timeIntervalSinceReferenceDate
        ])
    }

    @MainActor static func checkLegacyMigration() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [Mock.self]
        let legacyA = String(repeating: "a", count: 64), legacyB = String(repeating: "b", count: 64)
        let now = Date()
        let vault = MemoryVault()
        vault.values[legacyA] = try storedCredentials("older", access: "old-access", refresh: "old-refresh",
                                                      expires: now.addingTimeInterval(120))
        vault.values["guest"] = try storedCredentials("guest", access: "guest-access", refresh: "guest-refresh",
                                                      expires: now.addingTimeInterval(60))
        vault.values[legacyB] = try storedCredentials("newest", access: "new-access", refresh: "new-refresh",
                                                      expires: now.addingTimeInterval(900))
        let legacyInbox = folder.appendingPathComponent("nclr-inbox-v1-\(legacyB).json")
        let inboxBytes = Data("selected-inbox".utf8)
        try inboxBytes.write(to: legacyInbox)

        let session = NCLRCommunitySession(vault: vault, configuration: configuration, monitor: false,
                                           inboxDirectory: folder)
        precondition(session.user?.username == "newest")
        precondition(vault.hasCredentials && vault.values[legacyA] == nil && vault.values[legacyB] == nil)
        precondition(vault.values["guest"] == nil)
        let currentInbox = session.currentInboxFile
        precondition(currentInbox != nil && currentInbox != legacyInbox)
        let migratedInbox = try Data(contentsOf: currentInbox!)
        precondition(migratedInbox == inboxBytes)
        precondition(!FileManager.default.fileExists(atPath: legacyInbox.path))

        let restored = NCLRCommunitySession(vault: vault, configuration: configuration, monitor: false,
                                            inboxDirectory: folder)
        precondition(restored.user?.username == "newest")
        Mock.enqueue("POST auth/logout", .init(204))
        try restored.logout()
        precondition(restored.user == nil && !vault.hasCredentials)
        let afterLogout = NCLRCommunitySession(vault: vault, configuration: configuration, monitor: false,
                                               inboxDirectory: folder)
        precondition(afterLogout.user == nil && !vault.hasCredentials)

        let locked = MemoryVault()
        locked.values[legacyA] = try storedCredentials("locked", access: "locked-access", refresh: "locked-refresh",
                                                      expires: now.addingTimeInterval(300))
        locked.locked = true
        let blocked = NCLRCommunitySession(vault: locked, configuration: configuration, monitor: false)
        precondition(blocked.user == nil && blocked.authMessage != nil && locked.values[legacyA] != nil)
        locked.locked = false
        let migrated = NCLRCommunitySession(vault: locked, configuration: configuration, monitor: false)
        precondition(migrated.user?.username == "locked" && locked.hasCredentials)
        print("PASS legacy launcher account migration, latest-session selection, inbox adoption, logout and locked Keychain")
    }

    @MainActor static func checkSignedOutRooms(_ session: NCLRCommunitySession) async throws {
        do { _ = try await session.verifyRoomAccount(); fatalError() }
        catch CommunityError.expired {}
        let operations = ["join", "close", "lobby", "chat", "ready", "kick", "leave", "launch"]
        for (method, path) in [("GET", "rooms"), ("GET", "rooms/12345678"), ("POST", "rooms")] + operations.map({ ("POST", "rooms/12345678/" + $0) }) {
            let key = method + " v1/launcher/" + path
            let before = Mock.calls(key).count
            do { _ = try await session.roomRequest(path, for: session.generation, method: method); fatalError() }
            catch CommunityError.expired {}
            precondition(Mock.calls(key).count == before)
        }
    }

    @MainActor static func checkLikes(_ session: NCLRCommunitySession) async throws {
        let project = NCLRCommunitySession.Interaction.like(.project, "shared")
        let post = NCLRCommunitySession.Interaction.like(.post, "shared")
        let comment = NCLRCommunitySession.Interaction.like(.comment, "shared")
        Mock.enqueue("GET v1/me/interactions", .init(200, [
            "favorites": ["shared"], "following": [],
            "reactions": [["kind": "post", "target": "shared"], ["kind": "unknown", "target": "shared"]]
        ]))
        await session.loadInteractions(force: true)
        precondition(session.likes == [post.path])
        let projectRequest = "PUT v1/" + project.path
        let postRequest = "PUT v1/" + post.path
        let revision = session.reactionRevision
        Mock.enqueue(projectRequest, .init(200, ["enabled": true, "likes": 17], delay: 0.12))
        let pending = Task { try await session.toggle(project, count: 2) }
        for _ in 0..<100 where Mock.calls(projectRequest).isEmpty { try await Task.sleep(nanoseconds: 5_000_000) }
        let duplicate = try await session.toggle(project)
        _ = try await pending.value
        precondition(duplicate == nil && Mock.calls(projectRequest).count == 1)
        precondition(Mock.calls(projectRequest)[0].1 != nil && Mock.calls(projectRequest)[0].2["enabled"] as? Bool == true)
        session.refreshProjectCount("shared", total: 2, since: revision)
        precondition(session.likeCounts[project.path] == 17 && session.likes == [post.path, project.path])
        Mock.enqueue(postRequest, .init(200, ["enabled": false, "likes": 4]))
        try await session.toggle(post)
        precondition(session.likeCounts[post.path] == 4 && !session.likes.contains(post.path))
        precondition(Mock.calls(postRequest)[0].2["enabled"] as? Bool == false)
        Mock.enqueue("GET v1/feed", .init(200, ["page": 1, "items": [["id": "shared", "likes": 7]], "hasMore": false]))
        _ = try await session.read("feed", page: 1)
        precondition(session.likeCounts[post.path] == 7 && Mock.calls("GET v1/feed")[0].1 == nil)
        Mock.enqueue("PUT v1/" + comment.path, .init(200, ["enabled": true]))
        try await session.toggle(comment, count: 10)
        precondition(session.likeCounts[comment.path] == 11)
        Mock.enqueue(projectRequest, .init(503))
        do { try await session.toggle(project); fatalError() } catch CommunityError.http(503, _) {}
        precondition(Mock.calls(projectRequest).count == 2 && session.likes.contains(project.path))
        Mock.enqueue(postRequest, .init(200, ["enabled": false, "likes": 19]))
        do { try await session.toggle(post); fatalError() } catch CommunityError.invalid {}
        precondition(session.likeCounts[post.path] == 7 && !session.likes.contains(post.path))
        precondition(session.favorites == ["shared"] && session.likeCounts[project.path] == 17 && session.busy.isEmpty)
        print("PASS reaction namespaces, authoritative totals, legacy response, double tap, stale GET and failed PUT")
    }

    @MainActor static func main() async throws {
        try checkLegacyMigration()
        let vault = MemoryVault()
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [Mock.self]
        let session = NCLRCommunitySession(vault: vault, configuration: configuration, monitor: false)
        let user: CommunityJSON = ["username": "alice", "private": false, "preferences": ["news": true]]
        let pair: CommunityJSON = ["user": user, "accessToken": "first", "refreshToken": "one", "expiresIn": 1]
        let login = "POST auth/login", refresh = "POST auth/refresh"
        let me = "GET auth/session", publicPath = "GET v1/users/alice"
        try await checkSignedOutRooms(session)
        Mock.enqueue(login, .init(200, pair))
        try await session.login(username: " alice ", password: "mockPassword")
        let sent = Mock.calls(login)[0].2
        precondition(sent["kind"] as? String == "app" && sent["username"] as? String == "alice")
        precondition(vault.hasCredentials)
        precondition(vault.values.values.allSatisfy { !String(decoding: $0, as: UTF8.self).contains("mockPassword") })
        Mock.enqueue(refresh, .init(200, ["accessToken": "second", "refreshToken": "two", "expiresIn": 900], delay: 0.1))
        for _ in 0..<4 { Mock.enqueue(me, .init(200, ["user": user])) }
        try await withThrowingTaskGroup(of: Void.self) { group in
            for _ in 0..<4 { group.addTask { try await session.syncProfile() } }
            try await group.waitForAll()
        }
        precondition(Mock.calls(refresh).count == 1 && Mock.calls(refresh)[0].2["refreshToken"] as? String == "one")
        precondition(Mock.calls(me).allSatisfy { $0.1 == "Bearer second" })
        let persisted = URLSessionConfiguration.ephemeral
        persisted.protocolClasses = [Mock.self]
        let restarted = NCLRCommunitySession(vault: vault, configuration: persisted, monitor: false)
        precondition(restarted.user?.username == "alice")
        Mock.enqueue(me, .init(200, ["user": NSNull()]))
        Mock.enqueue(refresh, .init(200, ["accessToken": "third", "refreshToken": "three", "expiresIn": 900]))
        Mock.enqueue(me, .init(200, ["user": user]))
        try await session.syncProfile()
        precondition(Mock.calls(refresh).last?.2["refreshToken"] as? String == "two")
        precondition(Mock.calls(me).last?.1 == "Bearer third")
        print("PASS app login, launcher-level persistence, atomic refresh, concurrent refresh and null session")

        Mock.enqueue(publicPath, .init(200, user, headers: ["ETag": "abc"]))
        _ = try await session.publicProfile("alice")
        Mock.enqueue(publicPath, .init(304))
        let validated = try await session.publicProfile("alice")
        precondition(!validated.cached && Mock.calls(publicPath).last?.3 == "abc")
        Mock.enqueue(publicPath, .init(0))
        let stale = try await session.publicProfile("alice")
        precondition(stale.cached && session.offline)
        Mock.enqueue(publicPath, .init(404))
        do { _ = try await session.publicProfile("alice"); fatalError() } catch CommunityError.http(404, _) {}
        Mock.enqueue(publicPath, .init(0))
        do { _ = try await session.publicProfile("alice"); fatalError() } catch CommunityError.offline {}
        do { _ = try await session.read("users/../../auth/session", authenticated: true); fatalError() }
        catch CommunityError.invalid {}
        Mock.enqueue("GET v1/users/bob", .init(429, [:], headers: ["Retry-After": "60"]))
        for _ in 0..<2 {
            do { _ = try await session.publicProfile("bob"); fatalError() } catch CommunityError.http(429, _) {}
        }
        precondition(Mock.calls("GET v1/users/bob").count == 1)
        print("PASS public requests, ETag, offline fallback, invalidation, path guard and throttling")

        let avatar = String(repeating: "d", count: 64)
        Mock.enqueue(me, .init(200, ["user": user]))
        Mock.enqueue("POST v1/media/avatar", .init(200, ["hash": avatar]))
        var changed = user
        changed["avatar"] = avatar
        changed["private"] = true
        changed["displayName"] = "new"
        Mock.enqueue("PATCH auth/profile", .init(200, ["user": changed]))
        try await session.edit(name: "new", bio: "text", hidden: true, image: Data([1, 2, 3]), remove: false)
        let patch = Mock.calls("PATCH auth/profile")[0].2
        precondition(patch["avatar"] as? String == avatar && (patch["preferences"] as? [String: Bool])?["news"] == true)
        precondition(session.user?.hidden == true && session.user?.name == "new")
        Mock.enqueue("GET v1/me/interactions", .init(403))
        do { try await session.toggle(.follow("bob")); fatalError() } catch CommunityError.http(403, _) {}
        precondition(Mock.calls("PUT v1/users/bob/follow").isEmpty)
        Mock.enqueue("GET v1/me/interactions", .init(200, ["favorites": ["canonical"], "following": [], "reactions": []]))
        Mock.enqueue("PUT v1/projects/slug/favorite", .init(200, ["enabled": false]))
        try await session.toggle(.favorite("slug", "canonical"))
        precondition(Mock.calls("PUT v1/projects/slug/favorite")[0].2["enabled"] as? Bool == false && session.favorites.isEmpty)
        Mock.enqueue("PUT v1/users/bob/follow", .init(200, ["enabled": true]))
        try await session.toggle(.follow("bob"))
        Mock.enqueue("PUT v1/reactions/comment/xyz", .init(403))
        do { try await session.toggle(.like(.comment, "xyz")); fatalError() } catch CommunityError.http(403, _) {}
        precondition(session.likes.isEmpty && session.following == ["bob"] && session.busy.isEmpty)
        print("PASS avatar, preferences, hidden profile, canonical favorites, follow and denied like")

        try await checkLikes(session)

        let sample: CommunityJSON = ["id": "one", "body": "text", "createdAt": "2026-01-01", "username": "alice"]
        var child = sample
        child["id"] = "child"
        child["parent"] = "one"
        child["projectAuthor"] = 1
        var orphan = sample
        orphan["id"] = "orphan"
        orphan["parent"] = "removed"
        let comments = CommunityPages<CommunityPost>("projects/slug/comments", authenticated: false) { raw, _ in
            CommunityPost(raw)
        }
        let path = "GET v1/projects/slug/comments"
        Mock.enqueue(path, .init(200, ["page": 1, "hasMore": true, "items": [sample]]))
        Mock.enqueue(path, .init(200, ["page": 2, "hasMore": false, "items": [sample, child, orphan]]))
        await comments.load(session: session)
        await comments.load(page: 2, session: session)
        let threads = CommunityPost.threads(comments.items)
        precondition(comments.items.count == 3 && threads.count == 2 && threads.first?.replies.first?.author == true)
        Mock.enqueue(path, .init(200, ["disabled": true, "items": []]))
        await comments.load(session: session)
        precondition(comments.disabled && comments.items.isEmpty)
        let reports = CommunityPages<CommunityFeedback>("projects/slug/feedback") { raw, _ in CommunityFeedback(raw) }
        let feedback = "GET v1/projects/slug/feedback"
        var issue = sample
        issue["category"] = "compatibility"
        issue["status"] = "in_progress"
        for allowed in [false, true] {
            Mock.enqueue(feedback, .init(200, ["items": [issue], "page": 1, "hasMore": false, "canManage": allowed]))
            await reports.load(session: session)
            precondition(reports.canManage == allowed && reports.items.first?.state == .processing)
        }
        Mock.enqueue(feedback, .init(403))
        await reports.load(session: session)
        precondition(!reports.canManage && reports.items.isEmpty && reports.error != nil)
        Mock.enqueue(path, .init(503))
        Mock.enqueue(path, .init(200, ["page": 1, "hasMore": false, "items": [sample]]))
        await comments.load(session: session)
        precondition(comments.items.count == 1 && comments.error == nil)
        Mock.enqueue(path, .init(200, ["page": 2, "hasMore": false, "items": []]))
        await comments.load(session: session)
        precondition(comments.error != nil)
        Mock.enqueue(path, .init(0))
        await comments.load(session: session)
        precondition(comments.cached && comments.items.count == 1)
        Mock.enqueue("POST v1/projects/slug/feedback", .init(503))
        do {
            try await session.write("projects/slug/feedback", "POST", ["body": "demo", "category": "bug"])
            fatalError()
        } catch CommunityError.http(503, _) {}
        precondition(Mock.calls("POST v1/projects/slug/feedback").count == 1)
        print("PASS bounded read retry, no write retry and malformed page isolation")
        print("PASS duplicate pages, nested replies, orphaned and disabled comments, manager access and revocation")

        Mock.enqueue(me, .init(401))
        Mock.enqueue(refresh, .init(200, ["accessToken": "late", "refreshToken": "stale", "expiresIn": 900], delay: 0.18))
        let rotating = Task { try await session.syncProfile() }
        for _ in 0..<100 where Mock.calls(refresh).count < 3 { try await Task.sleep(nanoseconds: 5_000_000) }
        precondition(Mock.calls(refresh).count == 3)
        Mock.enqueue("POST auth/logout", .init(204))
        Mock.enqueue("POST auth/logout", .init(204))
        try session.logout()
        _ = await rotating.result
        precondition(session.user == nil && session.following.isEmpty && !vault.hasCredentials)
        precondition(session.likes.isEmpty && session.likeCounts.isEmpty)
        precondition(Mock.calls("POST auth/logout").contains { $0.1 == "Bearer late" })
        Mock.enqueue(login, .init(200, pair, delay: 0.1))
        let late = Task { try await session.login(username: "alice", password: "mock") }
        for _ in 0..<100 where Mock.calls(login).count < 2 { try await Task.sleep(nanoseconds: 5_000_000) }
        try session.logout()
        _ = await late.result
        precondition(session.user == nil && !vault.hasCredentials)
        vault.locked = true
        Mock.enqueue(login, .init(200, pair))
        do { try await session.login(username: "alice", password: "mock"); fatalError() } catch CommunityError.storage {}
        precondition(session.user == nil)
        vault.locked = false
        Mock.enqueue(login, .init(200, pair))
        try await session.login(username: "alice", password: "mock")
        Mock.enqueue(refresh, .init(401))
        _ = try? await session.syncProfile()
        precondition(session.user == nil && session.authMessage != nil && !vault.hasCredentials)
        print("PASS logout while rotating, session reset during login, locked Keychain and revoked refresh")

        try await checkSignedOutRooms(session)
        var fresh = pair
        fresh["expiresIn"] = 900
        Mock.enqueue(login, .init(200, fresh))
        try await session.login(username: "alice", password: "mock")
        precondition(session.user?.username == "alice")
        let rooms = "GET v1/launcher/rooms"
        Mock.enqueue(me, .init(0))
        do { _ = try await session.verifyRoomAccount(); fatalError() } catch CommunityError.offline {}
        precondition(session.user != nil && Mock.calls(rooms).isEmpty)
        Mock.enqueue(me, .init(200, ["user": ["username": "bob"]]))
        do { _ = try await session.verifyRoomAccount(); fatalError() } catch CommunityError.invalid {}
        Mock.enqueue(me, .init(200, ["user": user]))
        let owner = try await session.verifyRoomAccount()
        Mock.enqueue(rooms, .init(200, ["items": []]))
        _ = try await session.roomRequest("rooms", for: owner)
        precondition(Mock.calls(rooms).last?.1 == "Bearer first")

        // Even returning to the same username cannot revive a previous dialog or a late request.
        Mock.enqueue(rooms, .init(200, ["items": [["id": "12345678"]]], delay: 0.12))
        let pendingRooms = Task { try await session.roomRequest("rooms", for: owner) }
        for _ in 0..<100 where Mock.calls(rooms).count < 2 { try await Task.sleep(nanoseconds: 5_000_000) }
        precondition(Mock.calls(rooms).count == 2)
        Mock.enqueue("POST auth/logout", .init(204))
        try session.logout()
        do { _ = try await pendingRooms.value; fatalError() } catch CommunityError.changed {}
        do { _ = try await session.roomRequest("rooms", for: owner, method: "POST"); fatalError() }
        catch CommunityError.changed {}
        precondition(Mock.calls("POST v1/launcher/rooms").isEmpty)
        Mock.enqueue(login, .init(200, fresh))
        try await session.login(username: "alice", password: "mock")
        Mock.enqueue(me, .init(200, ["user": user]))
        let current = try await session.verifyRoomAccount()
        Mock.enqueue(rooms, .init(401))
        Mock.enqueue(refresh, .init(401))
        do { _ = try await session.roomRequest("rooms", for: current); fatalError() }
        catch CommunityError.http(401, _) {}
        precondition(session.user == nil && session.authMessage != nil)
        try await checkSignedOutRooms(session)
        Mock.enqueue(login, .init(200, fresh))
        try await session.login(username: "alice", password: "mock")
        Mock.enqueue("POST auth/logout", .init(204))
        try session.logout()
        try await checkSignedOutRooms(session)
        print("PASS 11 signed-out room operations, cached identity, offline retry, stale responses, revocation and logout")
    }
}
