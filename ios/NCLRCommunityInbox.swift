import Combine
import Foundation

struct InboxMessage: Identifiable, Codable, Equatable {
    enum Destination: Equatable {
        case profile(String)
        case project(String)
        case discussion(String, comment: String?)
        case activity(String, comment: String?)
        case feedback(String, thread: String?)
    }

    let id: String
    let kind: String
    let date: Date
    var unread: Bool
    let username: String?
    let project: String?
    let post: String?
    let target: String?
    let detail: String
    let title: String

    var destination: Destination? {
        if let post { return .activity(post, comment: kind == "comment_reply" ? target : nil) }
        if let project {
            if kind == "comment_reply" { return .discussion(project, comment: target) }
            if kind.hasPrefix("feedback_") { return .feedback(project, thread: target) }
            return .project(project)
        }
        return username.map(Destination.profile)
    }

    init(_ json: CommunityJSON, date: Date) throws {
        guard let key = json["id"] as? String, CommunityUser.validID(key),
              let kind = json["kind"] as? String, !kind.isEmpty,
              json["readAt"] is NSNull || json["readAt"] is String else { throw CommunityError.invalid }
        id = key
        self.kind = kind
        self.date = date
        unread = json["readAt"] is NSNull
        let data = json["data"] as? CommunityJSON ?? [:]
        func text(_ key: String) -> String? {
            guard let value = data[key] as? String else { return nil }
            let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
            return trimmed.isEmpty ? nil : trimmed
        }
        func identifier(_ key: String) -> String? {
            guard let value = text(key), CommunityUser.validID(value) else { return nil }
            return value
        }
        username = identifier("username")
        project = identifier("project")
        post = identifier("post")
        target = identifier("id")
        let version = text("version")
        let status = text("status").flatMap(CommunityFeedbackState.init(rawValue:))?.title
        let decision = ["approve": "审核通过", "reject": "未通过审核", "changes": "需要修改"][text("decision") ?? ""]
        let image = text("kind") == "background" ? "背景图" : "头像"
        switch kind {
        case "new_follower": title = username.map { "@\($0) 关注了你" } ?? "新关注者"
        case "comment_reply": title = "有人回复了你的评论"
        case "feedback_received": title = "收到新的反馈"
        case "feedback_result": title = "你的反馈有新进展"
        case "version_update": title = "模组更新了版本"
        case "version_revoked": title = "版本已撤销"
        case "published": title = "模组已发布"
        case "review_result": title = "模组审核结果"
        case "developer_application_received": title = "收到开发者申请"
        case "developer_application_result": title = "开发者申请结果"
        case "profile_image_submitted": title = "收到\(image)审核申请"
        case "profile_image_result": title = "\(image)审核结果"
        case "admin": title = "管理员通知"
        default: title = text("title") ?? "社区通知"
        }
        let source = text("projectName") ?? project ?? (post != nil ? "社区动态" : nil)
        let actor = kind == "new_follower" ? nil : username.map { "@\($0)" }
        let note = text("note") ?? text("reason") ?? text("message")
        detail = [actor, source, version, status, decision, note].compactMap { $0 }.joined(separator: " · ")
    }
}

@MainActor
final class CommunityInbox: ObservableObject {
    static let shared = CommunityInbox(session: .shared)
    @Published private(set) var items: [InboxMessage] = []
    @Published private(set) var unread = 0
    @Published private(set) var hasMore = false
    @Published private(set) var loading = false
    @Published private(set) var marking = Set<String>()
    @Published private(set) var error: String?
    @Published private(set) var cached = false

    private let session: NCLRCommunitySession
    private var subscription: AnyCancellable?
    private var previews = [String: Task<CommunityJSON?, Never>]()
    private var page = 0
    private var firstCount = 0
    private var moreAfterFirst = false
    private var lastAttempt = Date.distantPast
    private var revision = 0
    private struct Snapshot: Codable {
        let username: String
        let items: [InboxMessage]
        let unread: Int
        let hasMore: Bool
    }

    init(session: NCLRCommunitySession) {
        self.session = session
        subscription = session.$generation.dropFirst().sink { [weak self] _ in self?.clear() }
    }

    private func clear() {
        revision &+= 1
        for task in previews.values { task.cancel() }
        previews.removeAll()
        items = []
        unread = 0
        page = 0
        firstCount = 0
        moreAfterFirst = false
        hasMore = false
        loading = false
        marking = []
        error = nil
        cached = false
        lastAttempt = .distantPast
    }

    // Notifications carry references, not a copy of the author's profile or comment.
    // Only request public data for visible rows. Share one GET per project or thread.
    func preview(_ path: String, page: Int? = nil) async -> CommunityJSON? {
        guard session.user != nil, !cached, !session.offline, !Task.isCancelled else { return nil }
        if let task = previews[path] { return await task.value }
        let owner = session.generation
        let task = Task<CommunityJSON?, Never> { [session] in
            guard owner == session.generation, !Task.isCancelled else { return nil }
            return try? await session.read(path, page: page).json
        }
        if previews.count >= 12 { previews.removeAll() }
        previews[path] = task
        return await task.value
    }

    // Keep only the first page on disk. Additional pages stay in memory.
    private func restore() {
        guard let file = session.currentInboxFile, let bytes = try? Data(contentsOf: file),
              let saved = try? JSONDecoder().decode(Snapshot.self, from: bytes),
              saved.username == session.user?.username, saved.unread >= 0,
              Set(saved.items.map(\.id)).count == saved.items.count else { return }
        items = saved.items
        unread = saved.unread
        moreAfterFirst = saved.hasMore
        hasMore = saved.hasMore
        firstCount = items.count
        page = 1
        cached = true
    }

    private func save() {
        guard let file = session.currentInboxFile, let username = session.user?.username else { return }
        let snapshot = Snapshot(username: username, items: Array(items.prefix(firstCount)),
                                unread: unread, hasMore: moreAfterFirst)
        guard let bytes = try? JSONEncoder().encode(snapshot) else { return }
        #if os(iOS)
        try? bytes.write(to: file, options: [.atomic, .completeFileProtection])
        #else
        try? bytes.write(to: file, options: .atomic)
        #endif
    }

    func refresh(force: Bool = false, next: Bool = false) async {
        guard !Task.isCancelled, session.user != nil, !loading, marking.isEmpty else { return }
        if !next, !force, Date().timeIntervalSince(lastAttempt) < 30 { return }
        if page == 0 { restore() }
        guard !next || hasMore else { return }
        let owner = session.generation, request = revision, number = next ? page + 1 : 1
        lastAttempt = Date()
        loading = true
        defer { if revision == request { loading = false } }
        do {
            let json = try await session.notifications(page: number, owner: owner)
            try Task.checkCancellation()
            guard revision == request, owner == session.generation else { return }
            guard json["page"] as? Int == number, let rows = json["items"] as? [CommunityJSON],
                  let count = json["unread"] as? Int, count >= 0,
                  let more = json["hasMore"] as? Bool, !rows.isEmpty || !more else { throw CommunityError.invalid }
            let iso = ISO8601DateFormatter(), fractional = ISO8601DateFormatter()
            fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
            var seen = Set<String>()
            let received = try rows.compactMap { row -> InboxMessage? in
                guard let stamp = row["createdAt"] as? String, let date = fractional.date(from: stamp) ?? iso.date(from: stamp)
                else { throw CommunityError.invalid }
                let item = try InboxMessage(row, date: date)
                return seen.insert(item.id).inserted ? item : nil
            }
            // A periodic check with an unchanged first page must not move someone
            // reading older messages back to the top of the inbox.
            if !next, !force, page > 1, count == unread, more == moreAfterFirst,
               received.elementsEqual(items.prefix(firstCount)) {
                cached = false
                error = nil
                return
            }
            if next {
                // A new item may have shifted the page boundary while scrolling.
                let positions = Dictionary(uniqueKeysWithValues: items.indices.map { (items[$0].id, $0) })
                var joined = items
                for item in received {
                    if let index = positions[item.id] { joined[index] = item } else { joined.append(item) }
                }
                items = joined
            } else {
                firstCount = received.count
                moreAfterFirst = more
                items = received
            }
            page = number
            hasMore = more
            unread = count
            if count == 0 && items.contains(where: \.unread) { markLoadedItemsRead() }
            if !next { previews.removeAll() }
            error = nil
            cached = false
            save()
        } catch {
            guard revision == request, owner == session.generation else { return }
            if Task.isCancelled { lastAttempt = .distantPast; return }
            if case CommunityError.http(403, _) = error {
                clear()
                if let file = session.currentInboxFile { try? FileManager.default.removeItem(at: file) }
            }
            cached = !items.isEmpty
            self.error = cached ? "暂时无法更新，正在显示缓存消息。" : error.localizedDescription
        }
    }

    private func markLoadedItemsRead() {
        items = items.map { var row = $0; row.unread = false; return row }
    }

    // Bind the action to the identity at tap time, not the identity when Task starts.
    func markRead(_ id: String?, owner: UUID) async {
        guard owner == session.generation, session.user != nil, unread > 0, !marking.contains("*") else { return }
        if let id {
            guard !marking.contains(id), items.contains(where: { $0.id == id && $0.unread }) else { return }
        } else if !marking.isEmpty { return }
        let key = id ?? "*"
        marking.insert(key)
        defer { if owner == session.generation { marking.remove(key) } }
        do {
            try await session.acknowledgeNotification(id, owner: owner)
            guard owner == session.generation else { return }
            // A GET that began before this acknowledgement may still contain the old state.
            revision &+= 1
            loading = false
            if let id {
                if let index = items.firstIndex(where: { $0.id == id && $0.unread }) {
                    items[index].unread = false
                    unread = max(0, unread - 1)
                }
            } else {
                markLoadedItemsRead()
                unread = 0
            }
            error = nil
            cached = false
            save()
        } catch {
            guard owner == session.generation, !Task.isCancelled else { return }
            self.error = "已读状态未同步。" + error.localizedDescription
        }
    }
}
