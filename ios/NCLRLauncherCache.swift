import Combine
import Foundation

extension Notification.Name {
    static let nclrLauncherCacheCleared = Notification.Name("nclr.launcher.cache.cleared")
}

// Persistent cache for launcher-owned network data. Community images use
// content-addressed URLs, so their hash filename is also the version key:
// updated images receive a new URL and never reuse an older file.
final class NCLRLauncherCache: ObservableObject, @unchecked Sendable {
    static let shared: NCLRLauncherCache = {
        let root = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return NCLRLauncherCache(
            mediaDirectory: root.appendingPathComponent("NCLR-CommunityMedia", isDirectory: true),
            responseCache: URLCache(memoryCapacity: 16 * 1024 * 1024,
                                    diskCapacity: 96 * 1024 * 1024,
                                    diskPath: "NCLR-LauncherHTTP")
        )
    }()

    static let maximumImageBytes = 5 * 1024 * 1024

    @Published private(set) var usedBytes: Int64 = 0

    let responseCache: URLCache

    private let mediaDirectory: URL
    private let maximumMediaBytes: Int64
    private let maximumMediaCount: Int
    private let fileManager = FileManager.default
    private let queue = DispatchQueue(label: "top.nclauncher.launcher-cache", qos: .utility)

    init(mediaDirectory: URL, responseCache: URLCache,
         maximumMediaBytes: Int64 = 128 * 1024 * 1024, maximumMediaCount: Int = 300) {
        self.mediaDirectory = mediaDirectory
        self.responseCache = responseCache
        self.maximumMediaBytes = maximumMediaBytes
        self.maximumMediaCount = maximumMediaCount
    }

    static func isCommunityImageURL(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == "https",
              url.host?.lowercased() == "nclauncher.top",
              url.user == nil, url.password == nil,
              url.port == nil || url.port == 443,
              url.query == nil, url.fragment == nil,
              url.pathComponents.count == 3,
              url.pathComponents[1] == "media" else { return false }
        return isStoredImageFilename(url.lastPathComponent)
    }

    private static func isStoredImageFilename(_ filename: String) -> Bool {
        guard filename.hasSuffix(".webp") else { return false }
        let hash = String(filename.dropLast(5))
        return hash.count == 64 && hash.allSatisfy(\.isHexDigit)
    }

    private static func filename(for url: URL) -> String? {
        guard isCommunityImageURL(url) else { return nil }
        return url.lastPathComponent.lowercased()
    }

    private func imageURL(_ filename: String) -> URL {
        mediaDirectory.appendingPathComponent(filename, isDirectory: false)
    }

    func communityImage(for url: URL) async -> Data? {
        guard let filename = Self.filename(for: url) else { return nil }
        return await withCheckedContinuation { continuation in
            queue.async {
                continuation.resume(returning: self.readImage(filename))
            }
        }
    }

    private func readImage(_ filename: String) -> Data? {
        let url = imageURL(filename)
        do {
            let data = try Data(contentsOf: url, options: .mappedIfSafe)
            guard !data.isEmpty, data.count <= Self.maximumImageBytes else {
                try? fileManager.removeItem(at: url)
                publishCurrentUsage()
                return nil
            }
            try? fileManager.setAttributes([.modificationDate: Date()], ofItemAtPath: url.path)
            return data
        } catch {
            if fileManager.fileExists(atPath: url.path) {
                try? fileManager.removeItem(at: url)
                publishCurrentUsage()
            }
            return nil
        }
    }

    func storeCommunityImage(_ data: Data, for url: URL) async {
        guard let filename = Self.filename(for: url), !data.isEmpty, data.count <= Self.maximumImageBytes else { return }
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            queue.async {
                do {
                    try self.fileManager.createDirectory(at: self.mediaDirectory, withIntermediateDirectories: true)
                    let destination = self.imageURL(filename)
                    try data.write(to: destination, options: .atomic)
                    try? self.fileManager.setAttributes([.modificationDate: Date()], ofItemAtPath: destination.path)
                } catch {
                    // A read-only or full cache directory must not prevent the image from displaying.
                }
                self.pruneImages()
                self.publishCurrentUsage()
                continuation.resume(returning: ())
            }
        }
    }

    private struct StoredImage {
        let url: URL
        let modified: Date
        let bytes: Int64
    }

    private func storedImages() -> [StoredImage] {
        let keys: Set<URLResourceKey> = [.isRegularFileKey, .fileSizeKey, .contentModificationDateKey]
        guard let values = try? fileManager.contentsOfDirectory(
            at: mediaDirectory, includingPropertiesForKeys: Array(keys), options: [.skipsHiddenFiles]
        ) else { return [] }
        return values.compactMap { url in
            let name = url.lastPathComponent
            guard Self.isStoredImageFilename(name), name == name.lowercased(),
                  let resource = try? url.resourceValues(forKeys: keys),
                  resource.isRegularFile == true else { return nil }
            return StoredImage(url: url, modified: resource.contentModificationDate ?? .distantPast,
                               bytes: Int64(resource.fileSize ?? 0))
        }
    }

    private func pruneImages() {
        var images = storedImages()
        var total = images.reduce(Int64(0)) { $0 + $1.bytes }
        guard total > maximumMediaBytes || images.count > maximumMediaCount else { return }
        images.sort { $0.modified < $1.modified }
        var index = 0
        while index < images.count && (total > maximumMediaBytes || images.count - index > maximumMediaCount) {
            let victim = images[index]
            if (try? fileManager.removeItem(at: victim.url)) != nil {
                total -= victim.bytes
            }
            index += 1
        }
    }

    private func currentUsage() -> Int64 {
        // URLCache.currentDiskUsage includes its fixed SQLite database and
        // shared-memory files even when it contains zero responses. Report the
        // actual cached image payload so clearing can reach zero accurately.
        return storedImages().reduce(Int64(0)) { $0 + $1.bytes }
    }

    private func publishCurrentUsage() {
        let total = currentUsage()
        if Thread.isMainThread {
            if usedBytes != total { usedBytes = total }
        } else {
            DispatchQueue.main.async {
                guard self.usedBytes != total else { return }
                self.usedBytes = total
            }
        }
    }

    @discardableResult
    func refreshUsage() async -> Int64 {
        await withCheckedContinuation { continuation in
            queue.async {
                let total = self.currentUsage()
                if Thread.isMainThread {
                    if self.usedBytes != total { self.usedBytes = total }
                } else {
                    DispatchQueue.main.async {
                        guard self.usedBytes != total else { return }
                        self.usedBytes = total
                    }
                }
                continuation.resume(returning: total)
            }
        }
    }

    func clear() async {
        await withCheckedContinuation { continuation in
            queue.async {
                try? self.fileManager.removeItem(at: self.mediaDirectory)
                self.responseCache.removeAllCachedResponses()
                continuation.resume()
            }
        }
        NotificationCenter.default.post(name: .nclrLauncherCacheCleared, object: self)
        await refreshUsage()
    }

    static func formatByteCount(_ count: Int64) -> String {
        let bytes = max(0, count)
        if bytes < 1024 { return "\(bytes) B" }
        let units = ["KB", "MB", "GB", "TB"]
        var value = Double(bytes) / 1024
        var unit = 0
        while value >= 1024, unit < units.count - 1 {
            value /= 1024
            unit += 1
        }
        return String(format: "%.1f %@", locale: Locale(identifier: "en_US_POSIX"), value, units[unit])
    }
}
