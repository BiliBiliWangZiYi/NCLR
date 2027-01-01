import SwiftUI

private enum CommunityDraft: Identifiable {
    case comment, reply(CommunityPost), edit(CommunityPost), report(CommunityPost)
    case feedback, followUp(String)

    var id: String { title }
    var title: String {
        switch self {
        case .comment: "写评论"
        case let .reply(post): "回复 \(post.display)"
        case .edit: "编辑评论"
        case .report: "举报评论"
        case .feedback: "提交反馈"
        case .followUp: "回复反馈"
        }
    }

    var isReport: Bool {
        if case .report = self { return true }
        return false
    }

    var isPrivate: Bool {
        switch self {
        case .feedback, .followUp, .report: true
        default: false
        }
    }

    @MainActor
    func send(_ text: String, category: CommunityFeedbackCategory, scope: String) async throws {
        let session = NCLRCommunitySession.shared
        switch self {
        case .comment:
            try await session.write("\(scope)/comments", "POST", ["body": text])
        case let .reply(post):
            try await session.write("\(scope)/comments", "POST", ["body": text, "parent": post.id])
        case let .edit(post):
            try await session.write("comments/\(post.id)", "PATCH", ["body": text])
        case let .report(post):
            try await session.write("reports", "POST", ["kind": "comment", "target": post.id, "reason": text])
        case .feedback:
            try await session.write("\(scope)/feedback", "POST", ["body": text, "category": category.rawValue])
        case let .followUp(id):
            try await session.write("feedback/\(id)", "POST", ["body": text])
        }
    }
}

private struct CommunityComposer: View {
    let draft: CommunityDraft
    let scope: String
    let project: String
    let palette: NCLRAccountPalette
    let completed: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var category = CommunityFeedbackCategory.compatibility
    @State private var text = ""
    @State private var error: String?
    @State private var task: Task<Void, Never>?
    @State private var initialized = false

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var limit: Int { draft.isReport ? 2000 : 4000 }
    private var valid: Bool {
        ((draft.isReport ? 4 : 1)...limit).contains(trimmed.utf16.count) && task == nil &&
            session.user != nil && !session.offline
    }

    var body: some View {
        CommunityForm(title: draft.title, palette: palette, action: {
            Button(action: submit) {
                Text(task == nil ? (draft.isPrivate ? "提交" : "发布") : "发送中…")
                    .communityButton(palette, prominent: valid)
            }.disabled(!valid).accessibilityIdentifier("nclr.community.submit")
        }) {
            HStack(spacing: 10) {
                if let user = session.user {
                    CommunityAvatar(name: user.name, url: CommunityUser.image(user.avatar), size: 34, palette: palette)
                    Text(user.name).font(.subheadline.weight(.semibold))
                    Text("@\(user.username)").font(.footnote).foregroundStyle(palette.secondary)
                }
                Spacer()
                Text(project).font(.subheadline.weight(.medium))
            }.lineLimit(1)
            if case .feedback = draft {
                Picker("反馈类型", selection: $category) {
                    ForEach(CommunityFeedbackCategory.allCases, id: \.self) { Text($0.title).tag($0) }
                }.pickerStyle(.segmented)
            }
            VStack(spacing: 6) {
                TextEditor(text: $text).nclrLauncherScrollBackground().frame(minHeight: 84)
                    .accessibilityLabel(draft.isReport ? "举报原因" : "正文").accessibilityIdentifier("nclr.community.body")
                    .overlay(alignment: .topLeading) {
                        if text.isEmpty {
                            Text(draft.isReport ? "请说明举报原因…" : (draft.isPrivate ? "请描述问题或建议…" : "说说你的想法…"))
                                .foregroundStyle(palette.secondary).padding(.top, 8).padding(.leading, 5)
                                .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                Text("\(trimmed.utf16.count) / \(limit)").font(.caption).foregroundStyle(palette.secondary)
                    .frame(maxWidth: .infinity, alignment: .trailing)
            }.padding(12).communityPanel(palette).disabled(task != nil)
            if let error { Text(error).font(.footnote).foregroundStyle(.red) }
            if session.offline { Text("当前离线，恢复网络后再提交。").font(.footnote) }
            Label(draft.isReport ? "请填写举报原因，至少 4 个字符。" :
                  (draft.isPrivate ? "反馈仅对你和项目管理人员可见。" : "其他人可以看到你的社区昵称和评论。"),
                  systemImage: draft.isPrivate ? "lock" : "globe")
                .font(.footnote).foregroundStyle(palette.secondary)
        }
        .onAppear {
            if !initialized, case let .edit(post) = draft { text = post.body; initialized = true }
        }
        .onChange(of: session.generation) { _ in dismiss() }
        .onDisappear { task?.cancel() }
    }

    private func submit() {
        guard valid else { return }
        let message = trimmed, id = session.generation
        error = nil
        task = Task {
            defer { task = nil }
            guard session.generation == id, !Task.isCancelled else { return }
            do {
                try await draft.send(message, category: category, scope: scope)
                guard session.generation == id, !Task.isCancelled else { return }
                completed(message)
                dismiss()
            } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
}

private struct CommunityByline<Controls: View>: View {
    let post: CommunityPost
    let palette: NCLRAccountPalette
    let open: (String) -> Void
    var compact = false
    @ViewBuilder let controls: () -> Controls
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var profile: CommunityUser?

    var body: some View {
        let user = session.user?.username == post.username ? session.user : profile
        let display = user?.name ?? post.display
        let url = user?.hidden == true ? nil : CommunityUser.image(user?.avatar)
        HStack(alignment: .top, spacing: 10) {
            Button { open(post.username) } label: {
                CommunityAvatar(name: display, url: url, size: compact ? 31 : 37, palette: palette)
            }.accessibilityLabel("查看 \(display) 的主页").accessibilityIdentifier("nclr.community.avatar." + post.username)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 7) {
                    Button(display) { open(post.username) }.font(.subheadline.weight(.semibold)).lineLimit(1)
                    if post.author { Text("作者").communityBadge(palette.accent) }
                    Text(communityPostTime(post.date)).font(.caption).foregroundStyle(palette.secondary)
                    Spacer(minLength: 2)
                    controls()
                }
                Text(post.body).font(.subheadline).lineSpacing(2).fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
        .task(id: post.username) {
            profile = nil
            guard session.user?.username != post.username,
                  let result = try? await session.publicProfile(post.username, recent: true),
                  !Task.isCancelled else { return }
            profile = CommunityUser(result.json)
        }
    }
}

private func communityPostTime(_ value: String) -> String {
    let parser = ISO8601DateFormatter()
    parser.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    guard let date = parser.date(from: value) ?? ISO8601DateFormatter().date(from: value) else { return String(value.prefix(10)) }
    if abs(date.timeIntervalSinceNow) > 86400 * 6 { return date.formatted(date: .numeric, time: .omitted) }
    return RelativeDateTimeFormatter().localizedString(for: date, relativeTo: Date())
}

private struct CommunityWriteBar: View {
    let palette: NCLRAccountPalette
    let followUp: Bool
    let action: () -> Void
    @ObservedObject private var session = NCLRCommunitySession.shared

    var body: some View {
        Button(action: action) {
            HStack(spacing: 11) {
                if let user = session.user {
                    CommunityAvatar(name: user.name, url: CommunityUser.image(user.avatar), size: 32, palette: palette)
                    Text(followUp ? "补充信息或回复…" : "分享你的体验…")
                } else {
                    Image(systemName: "person.crop.circle").font(.title2)
                    Text("登录社区后参与讨论")
                }
                Spacer()
                Label(followUp ? "回复" : (session.user == nil ? "登录" : "写评论"),
                      systemImage: followUp ? "paperplane.fill" : "square.and.pencil")
                    .font(.subheadline.weight(.semibold)).foregroundStyle(palette.accent)
            }.font(.subheadline).foregroundStyle(palette.secondary).padding(.horizontal, 14)
                .frame(minHeight: 51).communityPanel(palette).contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityIdentifier("nclr.community.write")
    }
}

struct CommunityDiscussion<Header: View>: View {
    @ViewBuilder private let header: () -> Header
    private let scope: String
    @State private var focus: String?
    let project: String
    let palette: NCLRAccountPalette
    let open: (String) -> Void
    @ObservedObject private var session = NCLRCommunitySession.shared
    @StateObject private var pages: CommunityPages<CommunityPost>
    @State private var login = false
    @State private var draft: CommunityDraft?
    @State private var deleting: CommunityPost?
    @State private var message: String?

    init(slug: String, project: String, palette: NCLRAccountPalette, open: @escaping (String) -> Void,
         activity: Bool = false, comment: String? = nil,
         @ViewBuilder header: @escaping () -> Header = { EmptyView() }) {
        self.header = header
        let scope = (activity ? "feed/" : "projects/") + slug
        self.scope = scope
        _focus = State(initialValue: comment)
        self.project = project
        self.palette = palette
        self.open = open
        _pages = StateObject(wrappedValue: CommunityPages(scope + "/comments", authenticated: false) {
            raw, _ in CommunityPost(raw)
        })
    }

    var body: some View {
        VStack(spacing: 8) {
            ScrollView {
                LazyVStack(spacing: 10) {
                    header()
                    if let focus {
                        if let item = pages.items.first(where: { $0.id == focus }) {
                            comment(item, nested: false)
                                .padding(.horizontal, 13).padding(.vertical, 10).communityPanel(palette)
                        } else {
                            CommunityPageFooter(pages: pages, empty: "找不到这条评论")
                            if !pages.hasMore && !pages.loading && !pages.items.isEmpty {
                                Text("这条评论已删除或不可见。").font(.footnote).foregroundStyle(palette.secondary)
                            }
                        }
                        Button("查看全部评论") { self.focus = nil }
                            .communityButton(palette).accessibilityIdentifier("nclr.inbox.allComments")
                    } else {
                        threads
                    }
                }
            }.refreshable { await reloadComments() }
            if !pages.disabled {
                CommunityWriteBar(palette: palette, followUp: false) { compose(.comment) }
            }
        }.buttonStyle(.plain)
        .task { if pages.page == 0 { await reloadComments() } }
        .sheet(isPresented: $login) { CommunityLoginView(palette: palette) }
        .sheet(item: $draft) { draft in
            CommunityComposer(draft: draft, scope: scope, project: project, palette: palette) { text in
                switch draft {
                case .report: message = "举报已提交。"
                case .edit(var post): post.body = text; pages.update(post)
                default:
                    focus = nil
                    if pages.hasMore { message = "评论已发布，可在讨论末尾查看。" }
                    else { Task { await pages.refreshThroughLastPage() } }
                }
            }
        }
        .confirmationDialog("删除这条评论？", isPresented: Binding(get: { deleting != nil },
            set: { if !$0 { deleting = nil } }), titleVisibility: .visible, presenting: deleting) { post in
            Button("删除评论", role: .destructive) { delete(post) }
            Button("取消", role: .cancel) {}
        }
        .communityError($message)
    }

    private func reloadComments() async {
        if let focus { await pages.locate(focus) }
        else { await pages.load() }
    }

    @ViewBuilder private var threads: some View {
        ForEach(CommunityPost.threads(pages.items)) { thread in
            VStack(alignment: .leading, spacing: 6) {
                comment(thread.root, nested: false)
                ForEach(thread.replies) { post in
                    VStack(alignment: .leading, spacing: 4) {
                        if let parent = post.parent, parent != thread.id,
                           let target = thread.replies.first(where: { $0.id == parent }) {
                            Text("回复 @\(target.username)").font(.caption).foregroundStyle(palette.secondary)
                        }
                        comment(post, nested: true)
                    }.padding(.horizontal, 9).padding(.vertical, 5).background(palette.foreground.opacity(0.055),
                        in: RoundedRectangle(cornerRadius: 12)).padding(.leading, 44)
                }
            }.padding(.horizontal, 13).padding(.vertical, 10).communityPanel(palette)
        }
        CommunityPageFooter(pages: pages, empty: pages.disabled ? "该项目已关闭评论" : "还没有评论，来分享你的体验吧。")
    }

    private func delete(_ post: CommunityPost) {
        let id = session.generation
        Task {
            guard id == session.generation else { return }
            do {
                try await session.write("comments/\(post.id)", "DELETE")
                if focus == post.id { focus = nil }
                pages.remove(post.id)
                await pages.refreshThroughLastPage()
            } catch { message = error.localizedDescription }
        }
    }

    private func compose(_ mode: CommunityDraft) {
        if session.user == nil { login = true } else { draft = mode }
    }

    private func comment(_ post: CommunityPost, nested: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            CommunityByline(post: post, palette: palette, open: open, compact: nested) {
                Menu {
                    if session.user?.username == post.username {
                        Button("编辑") { compose(.edit(post)) }
                        Button("删除", role: .destructive) { deleting = post }
                    } else {
                        Button("举报", role: .destructive) { compose(.report(post)) }
                    }
                } label: {
                    Image(systemName: "ellipsis").font(.headline).foregroundStyle(palette.secondary)
                        .frame(width: 40, height: 26).contentShape(Rectangle())
                }.accessibilityLabel("评论选项").accessibilityIdentifier("nclr.community.options." + post.id)
            }
            HStack(spacing: 10) {
                CommunityLikeButton(kind: .comment, id: post.id, count: post.likes, palette: palette)
                Button { compose(.reply(post)) } label: {
                    Label("回复", systemImage: "arrowshape.turn.up.left").frame(minHeight: 36).contentShape(Rectangle())
                }.foregroundStyle(palette.secondary)
            }.font(.footnote.weight(.medium)).padding(.leading, nested ? 41 : 47)
        }
    }
}

private struct FeedbackBadge: View {
    let state: CommunityFeedbackState
    let palette: NCLRAccountPalette
    @Environment(\.colorScheme) private var scheme
    private var color: Color {
        switch state {
        case .processing: scheme == .dark ? Color(red: 0.53, green: 0.77, blue: 1) : Color(red: 0.04, green: 0.32, blue: 0.65)
        case .resolved: palette.accent
        case .closed: palette.secondary
        case .open: scheme == .dark ? Color(red: 1, green: 0.75, blue: 0.4) : Color(red: 0.55, green: 0.30, blue: 0.03)
        }
    }

    var body: some View { Text(state.title).communityBadge(color) }
}

struct CommunityFeedbackList: View {
    let slug: String
    let project: String
    let palette: NCLRAccountPalette
    let open: (CommunityFeedback) -> Void
    @ObservedObject private var session = NCLRCommunitySession.shared
    @StateObject private var pages: CommunityPages<CommunityFeedback>
    @State private var login = false
    @State private var creating = false
    @State private var filter: CommunityFeedbackState?

    init(slug: String, project: String, palette: NCLRAccountPalette, open: @escaping (CommunityFeedback) -> Void) {
        self.slug = slug
        self.project = project
        self.palette = palette
        self.open = open
        _pages = StateObject(wrappedValue: CommunityPages("projects/\(slug)/feedback") { raw, _ in CommunityFeedback(raw) })
    }

    var body: some View {
        if session.user == nil {
            VStack(spacing: 10) {
                Image(systemName: "lock.bubble").font(.largeTitle).foregroundStyle(palette.accent)
                Text("登录社区查看反馈").font(.headline)
                Text("反馈仅对提交者和项目管理人员可见。").font(.subheadline).foregroundStyle(palette.secondary)
                Button { login = true } label: { Text("登录 NCLR 社区").communityButton(palette, prominent: true) }
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
                .sheet(isPresented: $login) { CommunityLoginView(palette: palette) }
        } else {
            VStack(spacing: 7) {
                HStack(spacing: 12) {
                    Text(pages.canManage ? "项目反馈" : "我的反馈").font(.headline)
                    Menu {
                        Button("全部状态") { filter = nil }
                        ForEach(CommunityFeedbackState.allCases, id: \.self) { state in
                            Button(state.title) { filter = state }
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Text(filter?.title ?? "全部状态")
                            Image(systemName: "chevron.down").font(.caption2.bold())
                        }.font(.footnote.weight(.medium)).foregroundStyle(palette.secondary).frame(minHeight: 44)
                    }
                    Spacer(minLength: 2)
                    Button { creating = true } label: {
                        Label("提交反馈", systemImage: "plus").communityButton(palette, prominent: true)
                    }.disabled(session.offline || pages.disabled).accessibilityIdentifier("nclr.community.newFeedback")
                }.lineLimit(1).minimumScaleFactor(0.75)
                ScrollView {
                    let rows = pages.items.filter { filter == nil || filter == $0.state }
                    LazyVStack(spacing: 0) {
                        ForEach(rows) { item in
                            if item.id != rows.first?.id { Divider().padding(.leading, pages.canManage ? 62 : 15) }
                            Button { open(item) } label: {
                                feedbackRow(item)
                            }.accessibilityIdentifier("nclr.community.feedback." + item.id)
                        }
                    }.communityPanel(palette)
                    if rows.isEmpty && !pages.items.isEmpty {
                        Text(pages.hasMore ? "已加载的反馈中暂无匹配项" : "没有符合条件的反馈")
                            .font(.subheadline).foregroundStyle(palette.secondary).padding(.vertical, 12)
                    }
                    CommunityPageFooter(pages: pages, empty: pages.disabled ? "反馈功能暂未开放" : "还没有反馈")
                }.refreshable { await pages.load() }
            }.buttonStyle(.plain)
                .task { await pages.load() }
                .sheet(isPresented: $creating) {
                    CommunityComposer(draft: .feedback, scope: "projects/\(slug)", project: project, palette: palette) { _ in
                        filter = nil
                        Task { await pages.load() }
                    }
                }
        }
    }

    private func feedbackRow(_ item: CommunityFeedback) -> some View {
        HStack(spacing: 11) {
            if pages.canManage {
                FeedbackAvatar(name: item.post.username, palette: palette)
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    FeedbackBadge(state: item.state, palette: palette)
                    if pages.canManage { Text(item.post.username).fontWeight(.semibold).lineLimit(1) }
                    Text(item.category.title).foregroundStyle(palette.secondary)
                    Text(communityPostTime(item.post.date)).font(.caption).foregroundStyle(palette.secondary)
                }.font(.footnote)
                Text(item.post.body).font(.subheadline.weight(.medium)).lineLimit(2).multilineTextAlignment(.leading)
            }
            Spacer(minLength: 6)
            Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(palette.secondary)
        }.padding(.horizontal, 15).padding(.vertical, 10).frame(minHeight: 69).contentShape(Rectangle())
    }
}

private struct FeedbackAvatar: View {
    let name: String
    let palette: NCLRAccountPalette
    @State private var url: URL?

    var body: some View {
        CommunityAvatar(name: name, url: url, size: 37, palette: palette)
            .task(id: name) {
                url = nil
                guard let result = try? await NCLRCommunitySession.shared.publicProfile(name, recent: true),
                      let user = CommunityUser(result.json), !user.hidden, !Task.isCancelled else { return }
                url = CommunityUser.image(user.avatar)
            }
    }
}

struct CommunityFeedbackThread: View {
    let item: CommunityFeedback
    let project: String
    let palette: NCLRAccountPalette
    let open: (String) -> Void
    @StateObject private var pages: CommunityPages<CommunityPost>
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var status: CommunityFeedbackState
    @State private var updating = false
    @State private var writing = false
    @State private var error: String?

    init(item: CommunityFeedback, project: String, palette: NCLRAccountPalette, open: @escaping (String) -> Void) {
        self.item = item
        self.project = project
        self.palette = palette
        self.open = open
        _status = State(initialValue: item.state)
        _pages = StateObject(wrappedValue: CommunityPages("feedback/" + item.id) {
            raw, index in CommunityPost(raw, replyIndex: index)
        })
    }

    var body: some View {
        VStack(spacing: 8) {
            ScrollView {
                HStack(spacing: 7) {
                    Text(project).font(.subheadline.weight(.medium)).lineLimit(1)
                    Image(systemName: "chevron.right").font(.caption2)
                    Text(item.category.title)
                    Spacer()
                    Label("仅参与者可见", systemImage: "lock")
                }.font(.footnote).foregroundStyle(palette.secondary).padding(4)
                if pages.page > 0 {
                    LazyVStack(spacing: 0) {
                        post(item.post)
                        ForEach(pages.items) { reply in
                            Divider().padding(.leading, 59)
                            post(reply)
                        }
                    }.communityPanel(palette)
                }
                CommunityPageFooter(pages: pages, empty: "")
            }.refreshable { await pages.load() }
            CommunityWriteBar(palette: palette, followUp: true) { writing = true }
                .disabled(pages.page == 0 || pages.cached || session.offline)
        }
        .padding(.horizontal, 16).padding(.bottom, 6).frame(maxWidth: 860).frame(maxWidth: .infinity)
        .buttonStyle(.plain).foregroundStyle(palette.foreground)
        .background(palette.canvas.ignoresSafeArea()).navigationBarHidden(false).navigationTitle("反馈详情").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                if pages.canManage && !pages.cached {
                    Menu {
                        ForEach(CommunityFeedbackState.allCases, id: \.self) { state in
                            Button("标为" + state.title) { change(state) }.disabled(state == status)
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(status.title)
                            Image(systemName: "chevron.down").font(.caption2)
                        }.font(.subheadline.weight(.medium))
                    }.disabled(updating || session.offline).accessibilityIdentifier("nclr.community.status")
                } else { FeedbackBadge(state: status, palette: palette) }
            }
        }
        .sheet(isPresented: $writing) {
            CommunityComposer(draft: .followUp(item.id), scope: "", project: project, palette: palette) { _ in
                Task { await pages.refreshThroughLastPage() }
            }
        }
        .communityError($error)
        .task { await pages.load() }
    }

    private func post(_ post: CommunityPost) -> some View {
        CommunityByline(post: post, palette: palette, open: open) { EmptyView() }
            .padding(.horizontal, 15).padding(.vertical, 11)
    }

    private func change(_ state: CommunityFeedbackState) {
        guard pages.canManage, !pages.cached, !updating else { return }
        let id = session.generation
        updating = true
        Task {
            defer { updating = false }
            guard id == session.generation else { return }
            do {
                try await session.write("feedback/" + item.id, "POST", ["status": state.rawValue])
                status = state
            } catch { self.error = error.localizedDescription }
        }
    }
}
