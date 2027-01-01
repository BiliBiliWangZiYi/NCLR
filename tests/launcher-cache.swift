// macOS: swiftc -swift-version 5 ios/NCLRLauncherCache.swift ios/NCLRCommunitySession.swift tests/launcher-cache.swift -o /tmp/launcher-cache-tests
import Foundation

private final class MemoryVault: CommunityVault {
    var values: [String: Data] = [:]
    func read(_ key: String) throws -> Data? { values[key] }
    func store(_ data: Data?, for key: String) throws { values[key] = data }
    func keys() throws -> [String] { Array(values.keys) }
}

private final class MediaMock: URLProtocol {
    struct Reply {
        let status: Int
        let data: Data
        let delay: TimeInterval
        init(_ status: Int = 200, _ data: Data = Data(), delay: TimeInterval = 0) {
            self.status = status
            self.data = data
            self.delay = delay
        }
    }

    static let lock = NSLock()
    static var replies = [String: [Reply]]()
    static var requests = [String: Int]()

    static func reset() {
        lock.lock()
        replies = [:]
        requests = [:]
        lock.unlock()
    }

    static func enqueue(_ url: URL, _ reply: Reply) {
        lock.lock()
        replies[url.absoluteString, default: []].append(reply)
        lock.unlock()
    }

    static func count(_ url: URL) -> Int {
        lock.lock()
        defer { lock.unlock() }
        return requests[url.absoluteString, default: 0]
    }

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}

    override func startLoading() {
        let url = request.url!
        let key = url.absoluteString
        Self.lock.lock()
        Self.requests[key, default: 0] += 1
        let reply = Self.replies[key]?.isEmpty == false ? Self.replies[key]!.removeFirst() : nil
        Self.lock.unlock()
        guard let reply else { fatalError("Unexpected media request \(key)") }
        if reply.status == 0 {
            client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
            return
        }
        if reply.delay > 0 { Thread.sleep(forTimeInterval: reply.delay) }
        let response = HTTPURLResponse(url: url, statusCode: reply.status, httpVersion: nil,
                                       headerFields: ["Content-Type": "image/webp"])!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: reply.data)
        client?.urlProtocolDidFinishLoading(self)
    }
}

private func mediaURL(_ character: Character) -> URL {
    URL(string: "https://nclauncher.top/media/\(String(repeating: String(character), count: 64)).webp")!
}

private func responseCache(_ path: URL) -> URLCache {
    URLCache(memoryCapacity: 128 * 1024, diskCapacity: 512 * 1024, diskPath: path.path)
}

@main struct LauncherCacheTests {
    @MainActor static func main() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("nclr-launcher-cache-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)

        let first = mediaURL("a"), second = mediaURL("b"), third = mediaURL("c")
        precondition(NCLRLauncherCache.isCommunityImageURL(first))
        precondition(!NCLRLauncherCache.isCommunityImageURL(URL(string: "http://nclauncher.top/media/\(String(repeating: "a", count: 64)).webp")!))
        precondition(!NCLRLauncherCache.isCommunityImageURL(URL(string: "https://example.com/media/\(String(repeating: "a", count: 64)).webp")!))
        precondition(!NCLRLauncherCache.isCommunityImageURL(first.appendingPathComponent("extra")))
        precondition(!NCLRLauncherCache.isCommunityImageURL(URL(string: first.absoluteString + "?v=2")!))
        precondition(NCLRLauncherCache.formatByteCount(0) == "0 B")
        precondition(NCLRLauncherCache.formatByteCount(1536) == "1.5 KB")
        precondition(NCLRLauncherCache.formatByteCount(1024 * 1024) == "1.0 MB")

        let mediaDirectory = root.appendingPathComponent("community-media", isDirectory: true)
        let cache = NCLRLauncherCache(mediaDirectory: mediaDirectory,
                                      responseCache: responseCache(root.appendingPathComponent("http-cache")),
                                      maximumMediaBytes: 1024, maximumMediaCount: 10)
        await cache.clear()
        let emptyUsage = await cache.refreshUsage()
        precondition(emptyUsage == 0)
        let bytesA = Data(repeating: 0x11, count: 300)
        await cache.storeCommunityImage(bytesA, for: first)
        let storedA = await cache.communityImage(for: first)
        precondition(storedA == bytesA)
        let storedUsage = await cache.refreshUsage()
        precondition(storedUsage >= Int64(bytesA.count))
        try Data().write(to: mediaDirectory.appendingPathComponent(first.lastPathComponent))
        let corrupt = await cache.communityImage(for: first)
        precondition(corrupt == nil)
        await cache.clear()

        let boundedDirectory = root.appendingPathComponent("bounded", isDirectory: true)
        let bounded = NCLRLauncherCache(mediaDirectory: boundedDirectory,
                                        responseCache: URLCache(memoryCapacity: 0, diskCapacity: 0),
                                        maximumMediaBytes: 250, maximumMediaCount: 2)
        await bounded.storeCommunityImage(Data(repeating: 1, count: 120), for: first)
        try await Task.sleep(nanoseconds: 20_000_000)
        await bounded.storeCommunityImage(Data(repeating: 2, count: 120), for: second)
        try await Task.sleep(nanoseconds: 20_000_000)
        await bounded.storeCommunityImage(Data(repeating: 3, count: 120), for: third)
        let kept = try FileManager.default.contentsOfDirectory(atPath: boundedDirectory.path)
            .filter { $0.hasSuffix(".webp") }
        precondition(kept.count == 2)
        let evicted = await bounded.communityImage(for: first)
        let keptSecond = await bounded.communityImage(for: second)
        let keptThird = await bounded.communityImage(for: third)
        precondition(evicted == nil && keptSecond != nil && keptThird != nil)
        print("PASS URL validation, byte formatting, atomic media files, corrupt-file eviction and bounded LRU")

        MediaMock.reset()
        let sessionMediaDirectory = root.appendingPathComponent("session-media", isDirectory: true)
        let sessionCache = NCLRLauncherCache(
            mediaDirectory: sessionMediaDirectory,
            responseCache: responseCache(root.appendingPathComponent("session-http"))
        )
        await sessionCache.clear()
        let dataA = Data(repeating: 0x21, count: 180)
        let dataB = Data(repeating: 0x42, count: 220)
        let dataC = Data(repeating: 0x63, count: 160)
        MediaMock.enqueue(first, .init(200, dataA))
        let vault = MemoryVault()
        func configuredSession() -> NCLRCommunitySession {
            let configuration = URLSessionConfiguration.ephemeral
            configuration.protocolClasses = [MediaMock.self]
            return NCLRCommunitySession(vault: vault, configuration: configuration, monitor: false, cache: sessionCache)
        }
        let one = configuredSession()
        let initial = try await one.publicImage(first)
        precondition(initial == dataA)
        precondition(MediaMock.count(first) == 1)
        precondition(FileManager.default.fileExists(atPath: sessionMediaDirectory.appendingPathComponent(first.lastPathComponent).path))

        // A new session has no in-memory image yet, so this proves it reads the
        // persistent content-addressed file without touching the network.
        let two = configuredSession()
        let fromDisk = try await two.publicImage(first)
        precondition(fromDisk == dataA)
        precondition(MediaMock.count(first) == 1)

        MediaMock.enqueue(second, .init(200, dataC, delay: 0.12))
        let concurrent = (0..<4).map { _ in
            Task { @MainActor in try await two.publicImage(second) }
        }
        for task in concurrent {
            let value = try await task.value
            precondition(value == dataC)
        }
        precondition(MediaMock.count(second) == 1)

        // An updated community image receives a new hash URL. It is downloaded
        // and stored independently instead of reusing the previous avatar.
        MediaMock.enqueue(third, .init(200, dataB))
        let updated = try await two.publicImage(third)
        let originalAgain = try await two.publicImage(first)
        precondition(updated == dataB && originalAgain == dataA)
        precondition(MediaMock.count(third) == 1 && MediaMock.count(first) == 1)
        let beforeClear = await sessionCache.refreshUsage()
        precondition(beforeClear >= Int64(dataA.count + dataB.count + dataC.count))

        await sessionCache.clear()
        let clearedUsage = await sessionCache.refreshUsage()
        precondition(clearedUsage == 0)
        MediaMock.enqueue(third, .init(200, dataB))
        let reloaded = try await two.publicImage(third)
        precondition(reloaded == dataB)
        precondition(MediaMock.count(third) == 2)
        try two.logout()
        let diskAfterLogout = FileManager.default.fileExists(atPath: sessionMediaDirectory.appendingPathComponent(third.lastPathComponent).path)
        precondition(diskAfterLogout)
        let three = configuredSession()
        let afterLogout = try await three.publicImage(third)
        precondition(afterLogout == dataB)
        precondition(MediaMock.count(third) == 2)

        let offline = mediaURL("d")
        MediaMock.enqueue(offline, .init(0))
        do {
            _ = try await three.publicImage(offline)
            fatalError("offline image request unexpectedly succeeded")
        } catch CommunityError.offline {}
        print("PASS disk-backed public images, request coalescing, hash-version refresh, cache clear, sign-out retention and offline failure")
    }
}
