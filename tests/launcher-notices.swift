// macOS: swiftc ios/NCLRLauncherNotices.swift tests/launcher-notices.swift -o /tmp/nclr-notices-test
import Foundation

private final class NoticeProtocol: URLProtocol {
    static var response: (status: Int, tag: String?, data: Data)?
    static var validator: String?
    static var calls = 0
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        Self.calls += 1
        precondition(request.httpMethod == "GET")
        precondition(request.url?.absoluteString == "https://nclauncher.top/api/v1/launcher/notices?platform=ios&version=2.5.0")
        precondition(request.value(forHTTPHeaderField: "Accept") == "application/json")
        precondition(request.value(forHTTPHeaderField: "If-None-Match") == Self.validator)
        precondition(request.value(forHTTPHeaderField: "Authorization") == nil)
        precondition(request.value(forHTTPHeaderField: "Cookie") == nil)
        guard let reply = Self.response else {
            client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
            return
        }
        let http = HTTPURLResponse(url: request.url!, statusCode: reply.status, httpVersion: nil,
                                   headerFields: reply.tag.map { ["ETag": $0] })!
        client?.urlProtocol(self, didReceive: http, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: reply.data)
        client?.urlProtocolDidFinishLoading(self)
    }
}

@main
struct LauncherNoticeTests {
    @MainActor static func main() async throws {
        let suite = "notices-test-" + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [NoticeProtocol.self]
        let session = URLSession(configuration: config)
        defer { session.invalidateAndCancel() }
        func makeStore(_ version: String = "2.5.0") -> LauncherNoticeStore {
            LauncherNoticeStore(defaults: defaults, session: session, version: version)
        }
        func feed(_ rows: [[String: Any]]) throws -> Data {
            try JSONSerialization.data(withJSONObject: ["version": 1, "items": rows])
        }

        let store = makeStore()
        await store.refresh()
        precondition(store.failed && store.items.isEmpty && !store.refreshing && !store.hasUnread)
        await store.refresh()
        precondition(NoticeProtocol.calls == 1)
        NoticeProtocol.response = (304, nil, Data())
        await store.refresh(force: true)
        precondition(store.failed)

        let image = "/api/v1/launcher/notices/images/" + String(repeating: "a", count: 64) + ".webp"
        var first: [String: Any] = [
            "id": "one", "title": "News", "body": "First\nNext", "pinned": true, "level": "important",
            "priority": 100, "startsAt": NSNull(), "expiresAt": NSNull(),
            "updatedAt": "2026-12-31T06:20:00.411Z", "publishedAt": "2026-12-31T06:20:00.411Z",
            "action": ["label": "More", "url": "https://nclauncher.top/download/"],
            "images": [["url": image, "width": 960, "height": 600],
                       ["url": "https://example.org/ignored", "width": 32, "height": 32]]
        ]
        var second: [String: Any] = [
            "id": "two", "title": "More", "body": "Second", "level": "normal", "pinned": false,
            "images": [], "action": NSNull(), "updatedAt": "2026-12-30T03:00:00Z", "publishedAt": NSNull()
        ]
        let tag = "\"feed-1\""
        NoticeProtocol.response = (200, tag, try feed([first, second, second]))
        await store.refresh(force: true)
        precondition(!store.failed && store.hasUnread && store.items.map(\.id) == ["one", "two"])
        let item = store.items[0]
        precondition(item.pinned && item.level == "important" && item.body == "First\nNext")
        precondition(item.images.compactMap(\.source).map(\.absoluteString) == ["https://nclauncher.top" + image])
        precondition(item.link?.url.host == "nclauncher.top" && store.items[1].link == nil)
        precondition(makeStore().hasUnread && makeStore("2.6.0").items.isEmpty)

        NoticeProtocol.validator = tag
        let restarted = makeStore()
        NoticeProtocol.response = nil
        await restarted.refresh()
        precondition(restarted.failed && restarted.hasUnread && restarted.items.count == 2)
        NoticeProtocol.response = (304, tag, Data())
        await restarted.refresh(force: true)
        precondition(!restarted.failed && restarted.hasUnread && restarted.items == store.items)
        restarted.markRead()
        precondition(!restarted.hasUnread && !makeStore().hasUnread)
        NoticeProtocol.response = (200, nil, try feed([second, first]))
        await restarted.refresh(force: true)
        precondition(!restarted.hasUnread && restarted.items.map(\.id) == ["two", "one"])

        NoticeProtocol.validator = nil
        first["body"] = "Edited"
        first["updatedAt"] = "2026-12-31T06:21:00Z"
        NoticeProtocol.response = (200, tag, try feed([first]))
        await restarted.refresh(force: true)
        precondition(restarted.hasUnread)
        NoticeProtocol.validator = tag
        for response in [nil, Data("bad JSON".utf8), try feed([["id": "missing-content"]])] {
            NoticeProtocol.response = response.map { (200, "invalid", $0) }
            await restarted.refresh(force: true)
            precondition(restarted.failed && restarted.hasUnread && !restarted.refreshing)
            precondition(makeStore().items.first?.body == "Edited")
        }
        NoticeProtocol.response = (503, "invalid", Data())
        await restarted.refresh(force: true)
        precondition(restarted.failed && restarted.hasUnread)
        restarted.markRead()
        precondition(!makeStore().hasUnread)
        first["publishedAt"] = "2026-12-31T06:22:00Z"
        NoticeProtocol.response = (200, tag, try feed([first]))
        await restarted.refresh(force: true)
        precondition(!restarted.failed && restarted.hasUnread)
        first["expiresAt"] = "2001-01-01T00:00:00Z"
        second["startsAt"] = "2999-01-01T00:00:00Z"
        NoticeProtocol.response = (200, tag, try feed([first, second]))
        await restarted.refresh(force: true)
        precondition(restarted.items.isEmpty && !restarted.hasUnread && makeStore().items.isEmpty)
        second["startsAt"] = NSNull()
        NoticeProtocol.response = (200, tag, try feed([second]))
        await restarted.refresh(force: true)
        precondition(!restarted.hasUnread)
        second["id"] = "new"
        NoticeProtocol.response = (200, tag, try feed([second]))
        await restarted.refresh(force: true)
        precondition(restarted.hasUnread)
        NoticeProtocol.response = (200, nil, try feed([]))
        await restarted.refresh(force: true)
        precondition(!restarted.hasUnread && makeStore().items.isEmpty)

        for raw in ["javascript:alert(1)", "/path", "https://user:pass@example.org/", "http://example.org/"] {
            second["action"] = ["label": "Link", "url": raw]
            let notices = try LauncherNotice.decode(feed([second]))
            precondition((notices[0].link != nil) == raw.hasPrefix("http://"))
        }
        // The launcher window stays alive while the game is frontmost.
        // Simulate overlapping home reads, a cold launch, a return and a restart.
        let calls = NoticeProtocol.calls
        var cancelled = 0, resumed = 0
        let (started, signal) = AsyncStream<Void>.makeStream()
        for _ in 0..<2 {
            store.refreshHome {
                signal.yield()
                do { try await Task.sleep(nanoseconds: 10_000_000_000) }
                catch { if Task.isCancelled { cancelled += 1 } }
            }
        }
        var arrivals = started.makeAsyncIterator()
        for _ in 0..<2 { _ = await arrivals.next() }
        signal.finish()
        store.setHomeRefreshPaused(true)
        for expected in 1...2 {
            let skipped = store.refreshHome { preconditionFailure("a hidden launcher refreshed the inbox") }
            precondition(skipped == nil)
            store.setHomeRefreshPaused(false)
            let read = store.refreshHome {
                precondition(cancelled == 2)
                resumed += 1
            }
            await read?.value
            precondition(resumed == expected)
            store.setHomeRefreshPaused(true)
        }
        precondition(resumed == 2 && NoticeProtocol.calls == calls)
        print("PASS launcher hides automatic notice and inbox reads across game restarts")
        print("PASS notices: API, ETag/304, offline, read history, edits, republication, order, expiry, links and removal")
    }
}
