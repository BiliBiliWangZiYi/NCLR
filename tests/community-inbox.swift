// macOS: swiftc -swift-version 5 ios/NCLRLauncherCache.swift ios/NCLRCommunitySession.swift ios/NCLRCommunityInbox.swift tests/community-inbox.swift -o /tmp/inbox-tests
import Foundation

private final class TestVault: CommunityVault {
    var data: [String: Data] = [:]
    func read(_ key: String) throws -> Data? { data[key] }
    func store(_ bytes: Data?, for key: String) throws { data[key] = bytes }
    func keys() throws -> [String] { Array(data.keys) }
}

private final class InboxProtocol: URLProtocol {
    static var queue = [(String, Int, CommunityJSON, Double)]()
    static var writes = [CommunityJSON]()
    static let lock = NSLock()

    static func reply(_ path: String, _ status: Int, _ body: CommunityJSON = [:], delay: Double = 0) {
        lock.lock()
        defer { lock.unlock() }
        queue.append((path, status, body, delay))
    }

    static var pending: Int {
        lock.lock()
        defer { lock.unlock() }
        return queue.count
    }

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        Self.lock.lock()
        let (path, status, json, delay) = Self.queue.removeFirst()
        Self.lock.unlock()
        precondition(request.url!.absoluteString == "https://nclauncher.top/api/" + path)
        precondition(request.value(forHTTPHeaderField: "Cookie") == nil)
        if path.hasPrefix("v1/") {
            precondition(request.value(forHTTPHeaderField: "Authorization") == "Bearer test-access")
            precondition(request.httpMethod == (path.hasSuffix("/read") ? "POST" : "GET"))
        }
        if path.hasSuffix("/read") {
            let stream = request.httpBodyStream!
            stream.open()
            defer { stream.close() }
            let data = try! JSONSerialization.jsonObject(with: stream) as! CommunityJSON
            Self.writes.append(data)
        }
        if delay > 0 { Thread.sleep(forTimeInterval: delay) }
        guard status != 0 else {
            client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
            return
        }
        let response = HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: nil)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        if status != 204 { client?.urlProtocol(self, didLoad: try! JSONSerialization.data(withJSONObject: json)) }
        client?.urlProtocolDidFinishLoading(self)
    }
}

@main struct InboxTests {
    @MainActor static func main() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [InboxProtocol.self]
        let s = NCLRCommunitySession(vault: TestVault(), configuration: config, monitor: false, inboxDirectory: folder)
        let inbox = CommunityInbox(session: s)
        let get = "v1/notifications?page=1&limit=30", ack = "v1/notifications/read"
        let stamp = "2026-12-31T07:35:41.411Z"
        func row(_ key: String, _ kind: String, _ data: CommunityJSON) -> CommunityJSON {
            ["id": key, "createdAt": stamp, "readAt": NSNull(), "kind": kind, "data": data]
        }
        let comment = row("a", "comment_reply", ["project": "demo", "id": "reply"])
        let follow = row("b", "new_follower", ["username": "alice"])
        let post = row("c", "comment_reply", ["post": "activity", "id": "postreply"])
        let first: CommunityJSON = ["items": [comment, follow], "page": 1, "hasMore": true, "unread": 3]
        let bad = try InboxMessage(row("d", "future", ["project": "../private", "username": "/x", "message": "你好"]), date: Date())
        precondition(bad.destination == nil && bad.detail == "你好")
        await inbox.refresh()
        precondition(inbox.items.isEmpty && s.currentInboxFile == nil)
        InboxProtocol.reply("auth/login", 200, ["user": ["username": "member"], "accessToken": "test-access",
                                              "refreshToken": "test-refresh", "expiresIn": 900])
        try await s.login(username: "member", password: "local")
        let owner = s.generation, file = s.currentInboxFile!
        InboxProtocol.reply(get, 200, first)
        await inbox.refresh()
        await inbox.refresh()
        precondition(inbox.unread == 3 && inbox.items.count == 2 && inbox.hasMore)
        precondition(inbox.items[0].destination == .discussion("demo", comment: "reply"))
        precondition(inbox.items[1].destination == .profile("alice"))
        InboxProtocol.reply("v1/notifications?page=2&limit=30", 200,
                            ["items": [follow, post], "page": 2, "hasMore": false, "unread": 3])
        await inbox.refresh(next: true)
        precondition(inbox.items.map(\.id) == ["a","b","c"] && !inbox.hasMore)
        precondition(inbox.items.last?.destination == .activity("activity", comment: "postreply"))
        print("PASS guest, throttling, unread across pages, duplicate boundary and safe routing")

        InboxProtocol.reply(ack, 503)
        await inbox.markRead("a", owner: owner)
        precondition(inbox.unread == 3 && inbox.items[0].unread && inbox.error != nil)
        InboxProtocol.reply(ack, 204, delay: 0.1)
        async let once: Void = inbox.markRead("a", owner: owner)
        async let twice: Void = inbox.markRead("a", owner: owner)
        _ = await (once, twice)
        precondition(inbox.unread == 2 && !inbox.items[0].unread && InboxProtocol.writes.count == 2)
        precondition(InboxProtocol.writes.last?["id"] as? String == "a")
        InboxProtocol.reply(get, 200, ["items": [], "page": 1, "hasMore": false])
        await inbox.refresh(force: true)
        precondition(inbox.unread == 2 && inbox.cached && inbox.items.count == 3)
        let bytes = try Data(contentsOf: file)
        precondition(!String(decoding: bytes, as: UTF8.self).contains("test-access"))
        print("PASS rejected read, simultaneous taps, malformed response and cache integrity")

        let restored = CommunityInbox(session: s)
        InboxProtocol.reply(get, 0)
        await restored.refresh()
        precondition(restored.cached && restored.unread == 2 && !restored.items[0].unread && restored.items.count == 2)
        InboxProtocol.reply(ack, 0)
        await restored.markRead(nil, owner: owner)
        precondition(restored.unread == 2 && restored.error != nil)
        InboxProtocol.reply(ack, 204)
        await restored.markRead(nil, owner: owner)
        precondition(restored.unread == 0 && !restored.items.contains(where: \.unread))
        precondition(InboxProtocol.writes.last?["all"] as? Bool == true)
        print("PASS disk restore, offline read-all failure and successful retry")

        InboxProtocol.reply(get, 200, first, delay: 0.15)
        let delayed = Task { await inbox.refresh(force: true) }
        while !inbox.loading { await Task.yield() }
        try await Task.sleep(nanoseconds: 30_000_000)
        InboxProtocol.reply("auth/logout", 204)
        try s.logout()
        await delayed.value
        precondition(inbox.items.isEmpty && inbox.unread == 0 && restored.items.isEmpty && !inbox.loading)
        for _ in 0..<100 where InboxProtocol.pending > 0 { try await Task.sleep(nanoseconds: 1_000_000) }
        InboxProtocol.reply("auth/login", 200, ["user": ["username": "member"], "accessToken": "test-access",
                                                "refreshToken": "test-refresh", "expiresIn": 900])
        try await s.login(username: "member", password: "local")
        let currentOwner = s.generation
        InboxProtocol.reply(get, 200, first)
        await inbox.refresh()
        await inbox.markRead(nil, owner: owner)
        precondition(inbox.unread == 3)
        InboxProtocol.reply(ack, 204, delay: 0.15)
        let write = Task { await inbox.markRead(nil, owner: currentOwner) }
        while inbox.marking.isEmpty { await Task.yield() }
        try await Task.sleep(nanoseconds: 30_000_000)
        InboxProtocol.reply("auth/logout", 204)
        try s.logout()
        await write.value
        for _ in 0..<100 where InboxProtocol.pending > 0 { try await Task.sleep(nanoseconds: 1_000_000) }
        precondition(inbox.unread == 0 && inbox.items.isEmpty && !FileManager.default.fileExists(atPath: file.path))
        precondition(InboxProtocol.pending == 0)
        print("PASS stale GET, stale button action, removal during POST and cache erasure")
    }
}
