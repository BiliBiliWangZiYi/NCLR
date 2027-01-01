import Combine
import Foundation

struct LauncherNotice: Identifiable, Decodable, Equatable {
    struct Photo: Decodable, Equatable {
        private let url: String
        let width: Int
        let height: Int

        var source: URL? {
            let prefix = "/api/v1/launcher/notices/images/"
            guard width > 0, height > 0, url.hasPrefix(prefix), url.hasSuffix(".webp") else { return nil }
            let hash = url.dropFirst(prefix.count).dropLast(5)
            guard hash.count == 64, hash.allSatisfy(\.isHexDigit) else { return nil }
            return URL(string: "https://nclauncher.top" + url)
        }
    }

    private struct Action: Decodable, Equatable {
        let label: String
        let url: String
    }

    private struct Feed: Decodable {
        let version: Int
        let items: [LauncherNotice]
    }

    let id: String
    let title: String
    let body: String
    let level: String
    let pinned: Bool
    let images: [Photo]
    private let action: Action?
    private let updatedAt: Date
    private let publishedAt: Date?
    private let startsAt: Date?
    let expiresAt: Date?

    // Publishing again and editing in place can both keep the same ID.
    var date: Date { max(updatedAt, publishedAt ?? .distantPast) }
    var link: (label: String, url: URL)? {
        guard let action, !action.label.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let url = URL(string: action.url), let scheme = url.scheme?.lowercased(),
              ["https", "http"].contains(scheme), let host = url.host, !host.isEmpty,
              url.user == nil, url.password == nil else { return nil }
        return (action.label, url)
    }

    static func decode(_ data: Data, now: Date = Date()) throws -> [Self] {
        guard data.count <= 512 * 1024 else { throw URLError(.dataLengthExceedsMaximum) }
        let iso = ISO8601DateFormatter()
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .custom { decoder in
            let value = try decoder.singleValueContainer().decode(String.self)
            guard let date = fractional.date(from: value) ?? iso.date(from: value) else {
                throw URLError(.cannotParseResponse)
            }
            return date
        }
        let feed = try decoder.decode(Feed.self, from: data)
        guard feed.version == 1 else { throw URLError(.cannotParseResponse) }
        // Keep the server's pinned / priority / publication order, including offline.
        var ids = Set<String>()
        return try feed.items.filter { item in
            guard !item.id.isEmpty, !item.title.isEmpty, !item.body.isEmpty else {
                throw URLError(.cannotParseResponse)
            }
            return (item.startsAt ?? .distantPast) <= now && now < (item.expiresAt ?? .distantFuture)
                && ids.insert(item.id).inserted
        }
    }
}

@MainActor
final class LauncherNoticeStore: ObservableObject {
    static let shared = LauncherNoticeStore()
    @Published private(set) var items: [LauncherNotice] = []
    @Published private(set) var refreshing = false
    @Published private(set) var failed = false
    @Published private var read: [String: Date]
    var hasUnread: Bool { items.contains { read[$0.id] != $0.date } }

    private let defaults: UserDefaults
    fileprivate let session: URLSession
    private let endpoint: URL
    private var etag: String?
    private var lastAttempt: Date?
    private static let cacheKey = "nclr.notices.feed.v1"
    private static let readKey = "nclr.notices.read.v1"

    init(defaults: UserDefaults = .standard, session: URLSession? = nil,
         version: String = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "2.5.0") {
        self.defaults = defaults
        read = defaults.dictionary(forKey: Self.readKey) as? [String: Date] ?? [:]
        var url = URLComponents(string: "https://nclauncher.top/api/v1/launcher/notices")!
        url.queryItems = [URLQueryItem(name: "platform", value: "ios"), URLQueryItem(name: "version", value: version)]
        endpoint = url.url!
        let config = URLSessionConfiguration.ephemeral
        config.waitsForConnectivity = false
        config.timeoutIntervalForResource = 12
        config.httpShouldSetCookies = false
        self.session = session ?? URLSession(configuration: config)
        if let cache = defaults.dictionary(forKey: Self.cacheKey),
           cache["url"] as? String == endpoint.absoluteString,
           let data = cache["data"] as? Data, let saved = try? LauncherNotice.decode(data) {
            items = saved
            etag = cache["etag"] as? String
        }
    }

    func markRead() {
        guard hasUnread else { return }
        var seen = read
        for item in items { seen[item.id] = item.date }
        read = seen
        defaults.set(seen, forKey: Self.readKey)
    }

    func refresh(force: Bool = false) async {
        let now = Date()
        if items.contains(where: { ($0.expiresAt ?? .distantFuture) <= now }) {
            items.removeAll { ($0.expiresAt ?? .distantFuture) <= now }
        }
        guard !refreshing else { return }
        if !force, let lastAttempt, now.timeIntervalSince(lastAttempt) < 30 { return }
        lastAttempt = now
        refreshing = true
        defer { refreshing = false }
        var request = URLRequest(url: endpoint, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 8)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.setValue(etag, forHTTPHeaderField: "If-None-Match")
        do {
            let (data, response) = try await session.data(for: request)
            try Task.checkCancellation()
            guard let http = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
            if http.statusCode == 304, etag != nil {
                failed = false
                return
            }
            guard http.statusCode == 200 else { throw URLError(.badServerResponse) }
            let notices = try LauncherNotice.decode(data)
            // Only persist a validator together with the feed it actually validated.
            etag = http.value(forHTTPHeaderField: "ETag")
            var cache: [String: Any] = ["url": endpoint.absoluteString, "data": data]
            cache["etag"] = etag
            defaults.set(cache, forKey: Self.cacheKey)
            items = notices
            failed = false
        } catch {
            // A failed refresh must never replace the last good feed or mark it read.
            if Task.isCancelled { lastAttempt = nil } else { failed = true }
        }
    }
}

#if canImport(UIKit)
import SwiftUI
import UIKit

private struct NoticePalette {
    let scheme: ColorScheme
    let ink: Color
    let muted: Color
    let accent: Color
    let important: Color
    let card: Color
    let sunken: Color
    let separator: Color
    let rim: Color

    init(_ scheme: ColorScheme) {
        self.scheme = scheme
        if scheme == .dark {
            ink = Color.white
            muted = Color(red: 0.76, green: 0.79, blue: 0.84)
            accent = Color(red: 0.37, green: 1, blue: 0.86)
            important = Color(red: 1, green: 0.72, blue: 0.38)
            card = Color.white.opacity(0.085)
            sunken = Color.white.opacity(0.055)
            separator = Color.white.opacity(0.14)
            rim = Color.white.opacity(0.18)
        } else {
            ink = Color(red: 0.075, green: 0.105, blue: 0.15)
            muted = Color(red: 0.28, green: 0.32, blue: 0.38)
            accent = Color(red: 0.02, green: 0.39, blue: 0.31)
            important = Color(red: 0.64, green: 0.22, blue: 0.045)
            card = Color.white.opacity(0.84)
            sunken = Color.black.opacity(0.05)
            separator = Color.black.opacity(0.11)
            rim = Color.black.opacity(0.08)
        }
    }
}

struct HomeNoticeButton: View {
    @ObservedObject var store: LauncherNoticeStore
    let colorScheme: ColorScheme
    @State private var presented = false
    private let timer = Timer.publish(every: 60, on: .main, in: .common).autoconnect()

    var body: some View {
        Button { presented = true } label: {
            Image(systemName: "bell.fill")
                .font(.system(size: 19, weight: .medium))
                .foregroundStyle(.white)
                .frame(width: 44, height: 44)
                .homeGlass(radius: 22)
                .overlay(alignment: .topTrailing) {
                    if store.hasUnread {
                        Circle().fill(Color(uiColor: .systemRed))
                            .overlay(Circle().stroke(.white, lineWidth: 1.5))
                            .frame(width: 11, height: 11)
                            .padding(4).allowsHitTesting(false)
                    }
                }
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("nclr.home.notices")
        .accessibilityLabel("通知")
        .accessibilityValue(store.hasUnread ? "有未读通知" : "无未读通知")
        .onAppear { refresh() }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in refresh() }
        .onReceive(timer) { _ in
            if UIApplication.shared.applicationState == .active { refresh() }
        }
        .fullScreenCover(isPresented: $presented) {
            let palette = NoticePalette(colorScheme)
            let panel = LauncherNoticePanel(store: store, presented: $presented, palette: palette)
                .environment(\.colorScheme, colorScheme)
            if #available(iOS 16.4, *) {
                panel.presentationBackground(.clear)
            } else {
                panel.background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
            }
        }
    }

    private func refresh() {
        Task { [store] in await store.refresh() }
    }
}

private struct LauncherNoticePanel: View {
    @ObservedObject var store: LauncherNoticeStore
    @Binding var presented: Bool
    let palette: NoticePalette

    var body: some View {
        ZStack(alignment: .trailing) {
            Color.black.opacity(0.32).ignoresSafeArea()
                .onTapGesture { presented = false }
                .accessibilityHidden(true)
            VStack(spacing: 0) {
                HStack(spacing: 4) {
                    Text("通知").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                    if !store.items.isEmpty {
                        Text(store.items.count.formatted()).font(.caption.bold()).monospacedDigit()
                            .foregroundStyle(palette.muted)
                            .padding(.horizontal, 8).padding(.vertical, 3)
                            .background(palette.ink.opacity(0.08), in: Capsule())
                            .padding(.leading, 4)
                    }
                    Spacer()
                    if store.refreshing {
                        ProgressView().tint(palette.muted).frame(width: 44, height: 44)
                    } else {
                        Button { Task { await store.refresh(force: true) } } label: {
                            Image(systemName: "arrow.clockwise").foregroundStyle(palette.ink)
                                .frame(width: 44, height: 44)
                        }
                        .accessibilityLabel("刷新通知")
                        .accessibilityIdentifier("nclr.notices.refresh")
                    }
                    Button { presented = false } label: {
                        Image(systemName: "xmark").font(.system(size: 14, weight: .bold))
                            .foregroundStyle(palette.ink)
                            .frame(width: 31, height: 31)
                            .background(palette.ink.opacity(0.08), in: Circle())
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }
                    .accessibilityIdentifier("nclr.notices.close")
                    .accessibilityLabel("关闭通知")
                    .keyboardShortcut(.cancelAction)
                }
                .buttonStyle(.plain)
                .padding(.leading, 22).padding(.trailing, 10).padding(.vertical, 7)
                Rectangle().fill(palette.separator).frame(height: 1)
                if store.items.isEmpty {
                    empty
                } else {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 12) {
                            if store.failed {
                                Label("暂时无法更新，正在显示上次的通知", systemImage: "wifi.slash")
                                    .font(.footnote).foregroundStyle(palette.muted).padding(.horizontal, 6)
                            }
                            ForEach(store.items) { notice in
                                NoticeCard(notice: notice, session: store.session, palette: palette)
                            }
                        }
                        .padding(14)
                    }
                }
            }
            .frame(maxWidth: 472, maxHeight: 620)
            .foregroundStyle(palette.ink)
            .tint(palette.accent)
            .background(.regularMaterial)
            .clipShape(RoundedRectangle(cornerRadius: 26, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 26, style: .continuous)
                .strokeBorder(palette.rim).allowsHitTesting(false))
            .shadow(color: .black.opacity(0.18), radius: 22, y: 8)
            .padding(.horizontal, 16).padding(.vertical, 12)
        }
        .accessibilityAction(.escape) { presented = false }
        .onAppear {
            readIfVisible()
            Task { await store.refresh(force: true) }
        }
        .onChange(of: store.items) { _ in readIfVisible() }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in
            readIfVisible()
        }
    }

    private func readIfVisible() {
        // Dismissal is local. A response arriving after dismissal must stay unread.
        if presented && UIApplication.shared.applicationState == .active { store.markRead() }
    }

    private var empty: some View {
        VStack(spacing: 12) {
            Image(systemName: store.failed ? "wifi.slash" : "bell")
                .font(.system(size: 29, weight: .medium))
                .foregroundStyle(store.failed ? palette.muted : palette.accent)
                .frame(width: 68, height: 68)
                .background(palette.ink.opacity(0.055), in: Circle())
            if store.refreshing {
                Text("正在获取通知…").foregroundStyle(palette.muted)
            } else if store.failed {
                Text("暂时无法获取通知").font(.headline)
                Text("请检查网络连接，稍后再试。").font(.subheadline).foregroundStyle(palette.muted)
                Button("重试") { Task { await store.refresh(force: true) } }
                    .buttonStyle(.bordered).tint(palette.accent)
                    .accessibilityIdentifier("nclr.notices.retry")
            } else {
                Text("暂无通知").font(.headline)
                Text("有新通知时，首页铃铛会显示红点。").font(.subheadline).foregroundStyle(palette.muted)
            }
        }
        .multilineTextAlignment(.center)
        .padding(12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct NoticeCard: View {
    let notice: LauncherNotice
    let session: URLSession
    let palette: NoticePalette
    @State private var expanded = false

    private func badge(_ title: String, _ symbol: String, _ color: Color) -> some View {
        HStack(spacing: 4) {
            Image(systemName: symbol)
            Text(title)
        }
        .foregroundStyle(color)
        .padding(.horizontal, 8).padding(.vertical, 4)
        .background(color.opacity(0.13), in: Capsule())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 6) {
                if notice.pinned { badge("置顶", "pin.fill", palette.accent) }
                if notice.level == "important" {
                    badge("重要", "exclamationmark.circle.fill", palette.important)
                }
                if notice.pinned || notice.level == "important" { Spacer(minLength: 0) }
                Text(notice.date.formatted(date: .abbreviated, time: .shortened))
                    .foregroundStyle(palette.muted)
            }
            .font(.caption.weight(.medium))
            let photos = notice.images.prefix(9).compactMap(\.source)
            HStack(alignment: .top, spacing: 12) {
                VStack(alignment: .leading, spacing: 9) {
                    Text(notice.title).font(.headline).foregroundStyle(palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(notice.body).font(.subheadline).lineSpacing(3).textSelection(.enabled)
                        .foregroundStyle(palette.ink).fixedSize(horizontal: false, vertical: true)
                    if let action = notice.link {
                        Link(destination: action.url) {
                            HStack(spacing: 6) {
                                Text(action.label)
                                Image(systemName: "arrow.up.right").font(.caption.bold())
                            }
                            .font(.subheadline.weight(.semibold)).foregroundStyle(palette.accent)
                            .frame(minHeight: 36).padding(.horizontal, 14)
                            .background(palette.accent.opacity(0.12), in: Capsule())
                            .frame(minHeight: 44)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if let cover = photos.first, !expanded {
                    Button { expanded = true } label: {
                        NoticePhoto(source: cover, session: session, palette: palette, thumbnail: true)
                            .frame(width: 126, height: 96)
                            .overlay(alignment: .bottomTrailing) {
                                HStack(spacing: 4) {
                                    Image(systemName: photos.count > 1 ? "photo.on.rectangle" : "arrow.up.left.and.arrow.down.right")
                                    if photos.count > 1 { Text(photos.count.formatted()) }
                                }
                                .font(.caption2.bold()).foregroundStyle(.white)
                                .padding(6).background(.black.opacity(0.55), in: Capsule()).padding(6)
                            }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("展开通知配图，共 \(photos.count) 张")
                    .accessibilityIdentifier("nclr.notices.cover")
                }
            }
            if expanded && !photos.isEmpty {
                Button { expanded = false } label: {
                    Text("收起配图").font(.subheadline.weight(.medium))
                        .foregroundStyle(palette.accent).frame(minHeight: 44)
                }
                .buttonStyle(.plain).accessibilityIdentifier("nclr.notices.collapse")
                ForEach(photos, id: \.self) { source in
                    NoticePhoto(source: source, session: session, palette: palette, thumbnail: false)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(palette.card, in: RoundedRectangle(cornerRadius: 17, style: .continuous))
    }
}

private struct NoticePhoto: View {
    let source: URL
    let session: URLSession
    let palette: NoticePalette
    let thumbnail: Bool
    @State private var image: UIImage?
    @State private var failed = false

    var body: some View {
        ZStack {
            if let image {
                if thumbnail {
                    Color.clear.overlay(Image(uiImage: image).resizable().scaledToFill())
                } else {
                    Image(uiImage: image).resizable().scaledToFit().accessibilityLabel("通知配图")
                }
            } else if failed {
                Text("图片暂不可用").font(.caption).foregroundStyle(palette.muted)
            } else {
                ProgressView().tint(palette.muted)
            }
        }
        .frame(maxWidth: .infinity, minHeight: thumbnail ? 96 : 54)
        .background(palette.sunken)
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .task(id: source) {
            image = nil
            failed = false
            do {
                let (data, response) = try await session.data(from: source)
                guard (response as? HTTPURLResponse)?.statusCode == 200,
                      response.mimeType == "image/webp", let value = UIImage(data: data)
                else { throw URLError(.cannotDecodeContentData) }
                if !Task.isCancelled { image = value }
            } catch {
                if !Task.isCancelled { failed = true }
            }
        }
    }
}
#endif
