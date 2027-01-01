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
    var unreadCount: Int { items.filter { read[$0.id] != $0.date }.count }
    var hasUnread: Bool { unreadCount > 0 }

    // Limit cancellation to the two automatic reads. User actions and room
    // membership checks belong to their own tasks.
    @Published private(set) var homeRefreshPaused = false
    private var homeReads = [UUID: Task<Void, Never>]()

    func setHomeRefreshPaused(_ paused: Bool) {
        guard homeRefreshPaused != paused else { return }
        homeRefreshPaused = paused
        if paused {
            for read in homeReads.values { read.cancel() }
        }
    }

    @discardableResult
    func refreshHome(inbox: @escaping @MainActor () async -> Void) -> Task<Void, Never>? {
        guard !homeRefreshPaused else { return nil }
        // A fast return can beat the cancelled requests' defer blocks. Let
        // them clear their in-flight flags before asking for fresh data.
        let draining = homeReads.values.filter { $0.isCancelled }
        let id = UUID()
        let read = Task { [weak self] in
            guard let self else { return }
            defer { self.homeReads[id] = nil }
            for old in draining { await old.value }
            guard !Task.isCancelled, !self.homeRefreshPaused else { return }
            async let notices: Void = self.refresh()
            await inbox()
            await notices
        }
        homeReads[id] = read
        return read
    }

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
        guard !Task.isCancelled else { return }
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
    let context: InboxContext
    @ObservedObject private var inbox = CommunityInbox.shared
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var presented = false
    private var unread: Bool { store.hasUnread || inbox.unread > 0 }

    var body: some View {
        Button { presented = true } label: {
            Image(systemName: "bell.fill")
                .font(.system(size: 19, weight: .medium))
                .foregroundStyle(.white)
                .frame(width: 44, height: 44)
                .homeGlass(radius: 22)
                .overlay(alignment: .topTrailing) {
                    if unread {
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
        .accessibilityValue(unread ? "有未读通知" : "无未读通知")
        .task(id: store.homeRefreshPaused) {
            guard !store.homeRefreshPaused else { return }
            refresh()
            while !Task.isCancelled {
                do { try await Task.sleep(nanoseconds: 60_000_000_000) } catch { return }
                guard !Task.isCancelled, !store.homeRefreshPaused else { return }
                if UIApplication.shared.applicationState == .active { refresh() }
            }
        }
        .onChange(of: session.generation) { _ in refresh() }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in
            refresh(foreground: true)
        }
        .fullScreenCover(isPresented: $presented) {
            let palette = NoticePalette(colorScheme)
            let panel = LauncherNoticePanel(store: store, inbox: inbox, presented: $presented,
                palette: palette, context: context, community: session.user != nil && (inbox.unread > 0 || !store.hasUnread))
                .environment(\.colorScheme, colorScheme)
            if #available(iOS 16.4, *) {
                panel.presentationBackground(.clear)
            } else {
                panel.background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
            }
        }
    }

    private func refresh(foreground: Bool = false) {
        store.refreshHome { [inbox] in await inbox.refresh(force: foreground) }
    }
}

private struct LauncherNoticePanel: View {
    @ObservedObject var store: LauncherNoticeStore
    @ObservedObject var inbox: CommunityInbox
    @Binding var presented: Bool
    let palette: NoticePalette
    let context: InboxContext
    @State var community: Bool
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var login = false
    @State private var link: LinkTarget?

    private struct LinkTarget: Identifiable {
        let id: String
        let destination: InboxMessage.Destination
        let owner: UUID
    }

    var body: some View {
        ZStack(alignment: .trailing) {
            Color.black.opacity(0.32).ignoresSafeArea()
                .onTapGesture { presented = false }
                .accessibilityHidden(true)
            VStack(spacing: 0) {
                header
                HStack(spacing: 4) {
                    tab(true, title: "社区消息", icon: "bubble.left.and.bubble.right.fill", count: inbox.unread)
                    tab(false, title: "官方公告", icon: "megaphone.fill", count: store.unreadCount)
                }
                .padding(3).background(palette.sunken, in: RoundedRectangle(cornerRadius: 15))
                .padding(.horizontal, 14).padding(.bottom, 6)
                if community { messages } else { announcements }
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
            Task { await inbox.refresh(force: true) }
        }
        .onChange(of: store.items) { _ in readIfVisible() }
        .onChange(of: community) { _ in readIfVisible() }
        .onChange(of: session.generation) { _ in
            link = nil
            if session.user != nil { Task { await inbox.refresh() } }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in
            readIfVisible()
            Task { await inbox.refresh(force: true) }
        }
        .sheet(isPresented: $login) { CommunityLoginView(palette: context.palette) }
        .sheet(item: $link) { value in
            NCLRInboxDestination(target: value.destination, context: context, owner: value.owner)
        }
    }

    private var header: some View {
        HStack(spacing: 4) {
            Text("通知").font(.title2.bold()).accessibilityAddTraits(.isHeader)
            if community, let username = session.user?.username {
                Text("@" + username).font(.footnote).lineLimit(1).foregroundStyle(palette.muted)
                    .padding(.leading, 4).layoutPriority(-1)
            }
            Spacer(minLength: 4)
            if community, inbox.unread > 0 {
                let owner = session.generation
                Button {
                    Task { await inbox.markRead(nil, owner: owner) }
                } label: {
                    HStack(spacing: 4) {
                        if inbox.marking.contains("*") { ProgressView().tint(palette.accent) }
                        else { Image(systemName: "checkmark.circle") }
                        Text("全部已读")
                    }
                    .font(.subheadline.weight(.medium)).foregroundStyle(palette.accent)
                    .frame(minHeight: 44).contentShape(Rectangle())
                }
                .disabled(!inbox.marking.isEmpty)
                .accessibilityHint("将所有社区消息标为已读，官方公告保持不变")
                .accessibilityIdentifier("nclr.inbox.readAll")
            }
            if community ? inbox.loading : store.refreshing {
                ProgressView().tint(palette.muted).frame(width: 44, height: 44)
            } else if !community || session.user != nil {
                Button(action: refresh) {
                    Image(systemName: "arrow.clockwise").foregroundStyle(palette.ink)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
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
        .padding(.leading, 22).padding(.trailing, 10).padding(.vertical, 5)
    }

    private func tab(_ isCommunity: Bool, title: String, icon: String, count: Int) -> some View {
        let selected = community == isCommunity
        return Button { community = isCommunity } label: {
            HStack(spacing: 7) {
                Image(systemName: icon).font(.footnote)
                Text(title).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.83)
                if count > 0 {
                    Text(count > 99 ? "99+" : String(count))
                        .font(.caption2.bold()).monospacedDigit().foregroundStyle(.white)
                        .padding(.horizontal, 5).frame(minWidth: 18, minHeight: 18)
                        .background(Color(red: 0.81, green: 0.15, blue: 0.23), in: Capsule())
                }
            }
            .foregroundStyle(selected ? palette.accent : palette.muted)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(selected ? palette.card : .clear, in: RoundedRectangle(cornerRadius: 12))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title).accessibilityValue(count > 0 ? "\(count) 条未读" : "无未读")
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityIdentifier(isCommunity ? "nclr.inbox.tab" : "nclr.notices.tab")
    }

    private func readIfVisible() {
        if presented, !community, link == nil, !login, UIApplication.shared.applicationState == .active {
            store.markRead()
        }
    }

    private func refresh() {
        if community { Task { await inbox.refresh(force: true) } }
        else { Task { await store.refresh(force: true) } }
    }

    @ViewBuilder private var announcements: some View {
        if store.items.isEmpty {
            placeholder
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
                }.padding(14)
            }
        }
    }

    @ViewBuilder private var messages: some View {
        if session.user == nil || inbox.items.isEmpty {
            placeholder
        } else {
            ScrollView {
                LazyVStack(spacing: 9) {
                    if let error = inbox.error {
                        Label(error,
                              systemImage: inbox.cached ? "wifi.slash" : "exclamationmark.circle")
                            .font(.footnote).foregroundStyle(palette.muted)
                            .accessibilityIdentifier("nclr.inbox.error")
                    }
                    let owner = session.generation
                    ForEach(inbox.items) { item in
                        InboxMessageRow(item: item, palette: palette, accountPalette: context.palette,
                            cached: inbox.cached, pending: inbox.marking.contains(item.id) || inbox.marking.contains("*")) { open in
                            guard owner == session.generation else { return }
                            if item.unread { Task { await inbox.markRead(item.id, owner: owner) } }
                            if open, let target = item.destination {
                                link = LinkTarget(id: item.id, destination: target, owner: owner)
                            }
                        }
                    }
                    if inbox.hasMore {
                        Button("加载更多") { Task { await inbox.refresh(next: true) } }
                            .font(.subheadline.weight(.medium)).frame(minHeight: 44)
                            .disabled(inbox.loading).accessibilityIdentifier("nclr.inbox.next")
                    }
                }
                .padding(.horizontal, 14).padding(.top, 5).padding(.bottom, 14)
            }
            .id(session.generation)
        }
    }

    private var placeholder: some View {
        let guest = community && session.user == nil
        let failed = community ? inbox.error != nil : store.failed
        let loading = community ? inbox.loading : store.refreshing
        return GeometryReader { proxy in
            ScrollView {
                VStack(spacing: 9) {
                    Image(systemName: guest ? "person.crop.circle" : failed ? "wifi.slash" : community ? "tray" : "bell")
                        .font(.system(size: 24, weight: .medium))
                        .foregroundStyle(failed ? palette.muted : palette.accent)
                        .frame(width: 50, height: 50)
                        .background(palette.sunken, in: Circle())
                    if guest {
                        Text("登录后查看社区消息").font(.headline)
                        Text(session.authMessage ?? "使用官网账号同步回复、关注和反馈进展。")
                            .font(.subheadline).foregroundStyle(palette.muted)
                        Button("登录社区") { login = true }.buttonStyle(.borderedProminent)
                            .tint(Color(red: 0.02, green: 0.43, blue: 0.34)).foregroundStyle(.white)
                            .frame(minHeight: 44).accessibilityIdentifier("nclr.inbox.login")
                    } else if loading {
                        Text("正在获取通知…").foregroundStyle(palette.muted)
                    } else if failed {
                        Text(community ? "暂时无法获取社区消息" : "暂时无法获取通知").font(.headline)
                        Text(community ? (inbox.error ?? "") : "请检查网络连接，稍后再试。")
                            .font(.subheadline).foregroundStyle(palette.muted)
                        Button("重试", action: refresh).buttonStyle(.bordered).tint(palette.accent)
                            .frame(minHeight: 44).accessibilityIdentifier("nclr.notices.retry")
                    } else {
                        Text(community ? "暂无社区消息" : "暂无通知").font(.headline)
                        Text("有新通知时，首页铃铛会显示红点。").font(.subheadline).foregroundStyle(palette.muted)
                    }
                }
                .multilineTextAlignment(.center).padding(10)
                .frame(maxWidth: .infinity, minHeight: proxy.size.height)
            }
        }
    }
}

private struct InboxMessageRow: View {
    let item: InboxMessage
    let palette: NoticePalette
    let accountPalette: NCLRAccountPalette
    let cached: Bool
    let pending: Bool
    let select: (Bool) -> Void
    @State private var user: CommunityUser?
    @State private var reply: CommunityPost?
    @State private var projectName: String?

    private var timestamp: String {
        if abs(item.date.timeIntervalSinceNow) < 86400 {
            return RelativeDateTimeFormatter().localizedString(for: item.date, relativeTo: Date())
        }
        return item.date.formatted(date: .numeric, time: .omitted)
    }

    private var heading: String {
        if let reply { return "@\(reply.username) 回复了你的评论" }
        if item.kind == "new_follower", let name = user?.name { return "\(name) 关注了你" }
        return item.title
    }

    private var subtitle: String {
        if let reply { return reply.body }
        if item.kind == "new_follower", let name = item.username {
            return user == nil || user?.name == name ? "查看社区主页" : "@\(name)"
        }
        if let slug = item.project, let projectName, item.detail.hasPrefix(slug) {
            return projectName + item.detail.dropFirst(slug.count)
        }
        return item.detail
    }

    private var symbol: String {
        switch item.kind {
        case "comment_reply": return "bubble.left.and.bubble.right.fill"
        case "feedback_received", "feedback_result": return "text.bubble.fill"
        case "version_update", "published": return "shippingbox.fill"
        case "review_result", "developer_application_result", "profile_image_result": return "doc.text.fill"
        case "version_revoked": return "exclamationmark.triangle.fill"
        default: return "megaphone.fill"
        }
    }

    var body: some View {
        HStack(spacing: 0) {
            Button { select(true) } label: {
                HStack(spacing: 12) {
                    if let name = item.username ?? reply?.username {
                        CommunityAvatar(name: name, url: CommunityUser.image(user?.avatar), size: 41, palette: accountPalette)
                    } else {
                        let color = item.kind == "version_revoked" ? palette.important : palette.accent
                        Image(systemName: symbol).font(.system(size: 18, weight: .semibold))
                            .foregroundStyle(color).frame(width: 41, height: 41)
                            .background(color.opacity(0.11), in: RoundedRectangle(cornerRadius: 13))
                    }
                    VStack(alignment: .leading, spacing: 5) {
                        HStack(spacing: 6) {
                            Text(heading).font(.subheadline.weight(item.unread ? .semibold : .medium))
                                .foregroundStyle(palette.ink).fixedSize(horizontal: false, vertical: true)
                            if item.unread { Circle().fill(Color.red).frame(width: 7, height: 7) }
                            Spacer(minLength: 0)
                            Text(timestamp)
                                .font(.caption).foregroundStyle(palette.muted).fixedSize()
                        }
                        if !subtitle.isEmpty {
                            Text(subtitle).lineLimit(reply == nil ? nil : 1)
                                .font(.footnote).lineSpacing(2).foregroundStyle(palette.muted)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    if !item.unread && item.destination != nil {
                        Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(palette.muted)
                            .frame(width: 20)
                    }
                }
                .padding(.trailing, item.unread ? 0 : 12)
                .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                .padding(.leading, 13).padding(.vertical, 11).contentShape(Rectangle())
            }
            .accessibilityValue(item.unread ? "未读" : "已读")
            .accessibilityIdentifier("nclr.inbox.message." + item.id)
            if item.unread {
                Button { select(false) } label: {
                    Group {
                        if pending { ProgressView().tint(palette.accent) }
                        else { Image(systemName: "checkmark.circle").font(.body).foregroundStyle(palette.accent) }
                    }.frame(width: 44, height: 48).contentShape(Rectangle())
                }
                .disabled(pending)
                .accessibilityLabel("标为已读").accessibilityHint(item.title)
                .accessibilityIdentifier("nclr.inbox.read." + item.id)
            }
        }
        .buttonStyle(.plain)
        .background(palette.card, in: RoundedRectangle(cornerRadius: 17, style: .continuous))
        .task(id: cached) { if !cached { await loadPreview() } }
    }

    private func loadPreview() async {
        let inbox = CommunityInbox.shared
        let session = NCLRCommunitySession.shared
        let owner = session.generation
        guard !inbox.cached, !session.offline else { return }
        if item.kind == "comment_reply", let key = item.target,
           let base = item.post.map({ "feed/" + $0 }) ?? item.project.map({ "projects/" + $0 }) {
            let raw = await inbox.preview(base + "/comments", page: 1)
            guard owner == session.generation, !Task.isCancelled else { return }
            if let rows = raw?["items"] as? [CommunityJSON], let row = rows.first(where: { $0["id"] as? String == key }) {
                reply = CommunityPost(row)
            }
        } else if let slug = item.project {
            let raw = await inbox.preview("projects/" + slug)
            guard owner == session.generation, !Task.isCancelled else { return }
            if let project = raw?["project"] as? CommunityJSON, project["slug"] as? String == slug {
                projectName = project["name"] as? String
            }
        }
        guard let username = item.username ?? reply?.username,
              let response = try? await session.publicProfile(username, recent: true),
              let profile = CommunityUser(response.json), !profile.hidden, owner == session.generation,
              !Task.isCancelled else { return }
        user = profile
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
