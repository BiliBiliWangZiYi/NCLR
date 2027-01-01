import SwiftUI
import PhotosUI
import ImageIO

extension View {
    func communityBadge(_ color: Color) -> some View {
        font(.caption2.weight(.semibold)).foregroundStyle(color)
            .padding(.horizontal, 8).padding(.vertical, 4)
            .background(color.opacity(0.13), in: Capsule())
    }

    func communityButton(_ palette: NCLRAccountPalette, prominent: Bool = false) -> some View {
        font(.subheadline.weight(.semibold))
            .foregroundStyle(prominent ? palette.surface : palette.accent)
            .padding(.horizontal, 15).frame(minHeight: 40)
            .background(prominent ? palette.accent : palette.accent.opacity(0.12), in: Capsule())
            .frame(minHeight: 44).contentShape(Rectangle())
    }

    func communityPanel(_ palette: NCLRAccountPalette) -> some View {
        background(palette.surface, in: RoundedRectangle(cornerRadius: 17, style: .continuous))
    }

    func communityError(_ error: Binding<String?>) -> some View {
        alert("NCLR 社区", isPresented: Binding(get: { error.wrappedValue != nil },
              set: { if !$0 { error.wrappedValue = nil } })) {
            Button("好", role: .cancel) {}
        } message: { Text(error.wrappedValue ?? "") }
    }
}

struct CommunityImage<Placeholder: View>: View {
    let url: URL?
    @ViewBuilder let placeholder: () -> Placeholder
    @State private var loaded: (URL, UIImage)?

    var body: some View {
        Group {
            if let (source, image) = loaded, source == url {
                Image(uiImage: image).resizable().scaledToFill()
            } else { placeholder() }
        }
        .task(id: url) {
            guard let url, loaded?.0 != url,
                  let data = try? await NCLRCommunitySession.shared.publicImage(url),
                  let image = UIImage(data: data), !Task.isCancelled else { return }
            loaded = (url, image)
        }
    }
}

struct CommunityAvatar: View {
    let name: String
    let url: URL?
    let size: CGFloat
    let palette: NCLRAccountPalette

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.3, style: .continuous)
        CommunityImage(url: url) {
            ZStack {
                palette.surface
                palette.accent.opacity(0.12)
                Text(String(name.prefix(1)).uppercased())
                    .font(.system(size: size * 0.46, weight: .bold, design: .rounded))
                    .foregroundStyle(palette.accent)
            }
        }
        .frame(width: size, height: size)
        .clipShape(shape)
        .overlay(shape.strokeBorder(.white.opacity(size > 44 ? 0.45 : 0.1), lineWidth: size > 44 ? 2 : 1))
        .accessibilityHidden(true)
    }
}

struct CommunityAccountRow: View {
    let palette: NCLRAccountPalette
    let open: (String) -> Void
    @ObservedObject private var session = NCLRCommunitySession.shared
    @Environment(\.scenePhase) private var phase
    @State private var login = false
    @State private var edit = false
    @State private var confirming = false
    @State private var error: String?

    var body: some View {
        HStack {
            Text("NCLR 社区").font(.subheadline.weight(.semibold))
            Spacer()
            if session.user != nil {
                Menu {
                    Button("编辑资料") { edit = true }
                    Button("退出社区账号", role: .destructive) { confirming = true }
                } label: {
                    Image(systemName: "ellipsis").font(.headline).foregroundStyle(palette.secondary)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
                }.accessibilityLabel("社区账号设置")
            } else {
                Text("可选").font(.footnote).foregroundStyle(palette.secondary)
            }
        }.frame(minHeight: 44).padding(.horizontal, 5)
        Button {
            if let user = session.user { open(user.username) } else { login = true }
        } label: {
            HStack(spacing: 12) {
                if let user = session.user {
                    CommunityAvatar(name: user.name, url: CommunityUser.image(user.avatar), size: 44, palette: palette)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack {
                            Text(user.name).font(.headline).lineLimit(1)
                            if user.developer { Text("开发者").communityBadge(palette.accent) }
                        }
                        Text("@\(user.username)").lineLimit(1).font(.footnote).foregroundStyle(palette.secondary)
                    }
                    Spacer(minLength: 4)
                    HStack(spacing: 6) {
                        Text("个人主页").font(.subheadline.weight(.medium))
                        Image(systemName: "chevron.right").font(.footnote.bold())
                    }.foregroundStyle(palette.accent).fixedSize()
                } else {
                    Image(systemName: "bubble.left.and.bubble.right.fill").font(.title3).foregroundStyle(palette.accent)
                        .frame(width: 44, height: 44).background(palette.accent.opacity(0.11), in: RoundedRectangle(cornerRadius: 13))
                    VStack(alignment: .leading, spacing: 3) {
                        Text("登录社区账号").font(.headline)
                        Text(session.authMessage ?? "参与模组讨论、提交反馈和收藏作品")
                            .font(.footnote).foregroundStyle(palette.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 4)
                    Text("登录").communityButton(palette).fixedSize()
                }
            }.padding(.horizontal, 16).padding(.vertical, 8).frame(minHeight: 70)
                .communityPanel(palette).contentShape(Rectangle())
        }.accessibilityIdentifier("nclr.community.account")
        .background {
            NavigationLink(isActive: $login) { CommunityLoginView(palette: palette) } label: { EmptyView() }
            NavigationLink(isActive: $edit) {
                if let user = session.user { CommunityEditView(user: user, palette: palette) }
            } label: { EmptyView() }
        }
        .confirmationDialog("退出社区账号？", isPresented: $confirming, titleVisibility: .visible) {
            Button("退出社区账号", role: .destructive) {
                do { try session.logout() } catch { self.error = error.localizedDescription }
            }
            Button("取消", role: .cancel) {}
        } message: { Text("社区登录与游戏账号切换相互独立。") }
        .communityError($error)
        .onChange(of: session.generation) { _ in login = false; edit = false; confirming = false }
        .task(id: phase) {
            guard phase == .active, session.user != nil else { return }
            try? await session.syncProfile()
        }
    }
}

struct CommunityForm<Content: View, Action: View>: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let palette: NCLRAccountPalette
    @ViewBuilder let action: () -> Action
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button { dismiss() } label: {
                    Image(systemName: "chevron.left").font(.headline).frame(width: 44, height: 44)
                        .background(palette.surface, in: Circle())
                }.accessibilityLabel("返回").accessibilityIdentifier("nclr.community.close")
                Spacer()
                Text(title).font(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                action().frame(minWidth: 44)
            }.frame(minHeight: 60)
            ScrollView {
                VStack(alignment: .leading, spacing: 12) { content() }
                    .padding(.vertical, 6).padding(.horizontal, 4)
            }
        }.padding(.horizontal, 16).frame(maxWidth: 660).frame(maxWidth: .infinity)
            .tint(palette.accent).foregroundStyle(palette.foreground).buttonStyle(.plain)
            .background(palette.canvas.ignoresSafeArea()).navigationBarHidden(true)
    }
}

struct CommunityLoginView: View {
    let palette: NCLRAccountPalette
    @ObservedObject private var session = NCLRCommunitySession.shared
    @Environment(\.dismiss) private var dismiss
    @State private var username = ""
    @State private var password = ""
    @State private var reveal = false
    @State private var task: Task<Void, Never>?
    @State private var error: String?
    @FocusState private var field: Field?
    private enum Field { case name, password }

    private var valid: Bool {
        !username.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
            !password.isEmpty && password.utf16.count <= 256 && task == nil
    }

    var body: some View {
        CommunityForm(title: "登录 NCLR 社区", palette: palette, action: { EmptyView() }) {
            HStack(spacing: 12) {
                Image(systemName: "bubble.left.and.bubble.right.fill").font(.title2).foregroundStyle(palette.accent)
                    .frame(width: 48, height: 48).background(palette.accent.opacity(0.11), in: RoundedRectangle(cornerRadius: 14))
                VStack(alignment: .leading, spacing: 4) {
                    Text("nclauncher.top").font(.title3.weight(.semibold))
                    Text("使用网站账号参与讨论和反馈，游戏账号保持不变。").font(.footnote).foregroundStyle(palette.secondary)
                }
            }
            VStack(spacing: 0) {
                HStack(spacing: 12) {
                    Image(systemName: "person").frame(width: 22).foregroundStyle(palette.secondary)
                    Text("用户名").frame(minWidth: 54, alignment: .leading)
                    TextField("社区用户名", text: $username).textContentType(.username).focused($field, equals: .name)
                        .submitLabel(.next).onSubmit { field = .password }.accessibilityIdentifier("nclr.community.username")
                }.frame(minHeight: 50)
                Divider().padding(.leading, 34)
                HStack(spacing: 12) {
                    Image(systemName: "lock").frame(width: 22).foregroundStyle(palette.secondary)
                    Text("密码").frame(minWidth: 54, alignment: .leading)
                    Group {
                        if reveal { TextField("社区密码", text: $password) }
                        else { SecureField("社区密码", text: $password) }
                    }.textContentType(.password).focused($field, equals: .password).submitLabel(.go)
                        .onSubmit(submit).accessibilityIdentifier("nclr.community.password")
                    Button { reveal.toggle() } label: {
                        Image(systemName: reveal ? "eye" : "eye.slash").foregroundStyle(palette.secondary)
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }.accessibilityLabel(reveal ? "隐藏密码" : "显示密码")
                }.frame(minHeight: 50)
            }.font(.callout).padding(.leading, 16).padding(.trailing, 8).communityPanel(palette)
                .textInputAutocapitalization(.never).disableAutocorrection(true).disabled(task != nil)
            if let error { Text(error).font(.footnote).foregroundStyle(.red) }
            Button(action: submit) {
                HStack {
                    if task != nil { ProgressView() }
                    Text(task == nil ? "登录社区" : "正在登录…").frame(maxWidth: .infinity)
                }.communityButton(palette, prominent: valid || task != nil)
            }.disabled(!valid).accessibilityIdentifier("nclr.community.signin")
            HStack {
                Link("注册社区账号", destination: URL(string: "https://nclauncher.top/mods/register")!)
                Spacer()
                Link("忘记密码？", destination: URL(string: "https://nclauncher.top/mods/recover")!)
            }.font(.subheadline.weight(.medium)).foregroundStyle(palette.accent)
            Label("登录凭据保存在系统钥匙串中。", systemImage: "lock.shield")
                .foregroundStyle(palette.secondary).font(.footnote).frame(maxWidth: .infinity)
        }
        .onDisappear { task?.cancel(); password = ""; reveal = false }
        .onChange(of: session.generation) { _ in if session.user == nil { dismiss() } }
    }

    private func submit() {
        guard valid else { return }
        let owner = session.generation
        error = nil
        field = nil
        task = Task {
            defer { task = nil; password = ""; reveal = false }
            guard session.generation == owner, !Task.isCancelled else { return }
            do {
                try await session.login(username: username, password: password)
                if !Task.isCancelled { dismiss() }
            } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
}

struct CommunityEditView: View {
    let user: CommunityUser
    let palette: NCLRAccountPalette
    @ObservedObject private var session = NCLRCommunitySession.shared
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var bio: String
    @State private var hidden: Bool
    @State private var selecting = false
    @State private var remove = false
    @State private var jpeg: Data?
    @State private var task: Task<Void, Never>?
    @State private var error: String?

    init(user: CommunityUser, palette: NCLRAccountPalette) {
        self.user = user
        self.palette = palette
        _name = State(initialValue: user.name)
        _bio = State(initialValue: user.bio)
        _hidden = State(initialValue: user.hidden)
    }

    var body: some View {
        CommunityForm(title: "编辑社区资料", palette: palette, action: {
            Button(action: save) {
                Text(task == nil ? "保存" : "保存中…").communityButton(palette, prominent: true)
            }.disabled(task != nil).accessibilityIdentifier("nclr.community.save")
        }) {
            HStack(spacing: 14) {
                Button { selecting = true } label: {
                    HStack(spacing: 14) {
                        if let jpeg, let image = UIImage(data: jpeg) {
                            Image(uiImage: image).resizable().scaledToFill().frame(width: 58, height: 58)
                                .clipShape(RoundedRectangle(cornerRadius: 17))
                        } else {
                            CommunityAvatar(name: name, url: remove ? nil : CommunityUser.image(user.avatar),
                                            size: 58, palette: palette)
                        }
                        VStack(alignment: .leading, spacing: 4) {
                            Text("更换头像").foregroundStyle(palette.accent).font(.headline)
                            Text("@\(user.username)").font(.footnote).foregroundStyle(palette.secondary)
                        }
                    }
                }
                Spacer()
                if jpeg != nil || (user.avatar != nil && !remove) {
                    Button("移除头像", role: .destructive) { jpeg = nil; remove = true }.font(.footnote)
                }
            }.padding(.horizontal, 6)
            VStack(spacing: 0) {
                HStack {
                    Text("昵称").frame(minWidth: 54, alignment: .leading)
                    TextField("显示名称", text: $name).accessibilityIdentifier("nclr.community.name")
                }.frame(minHeight: 48)
                Divider()
                HStack(alignment: .top) {
                    Text("简介").frame(minWidth: 50, alignment: .leading).padding(.top, 8)
                    TextEditor(text: $bio).nclrLauncherScrollBackground().frame(minHeight: 62)
                        .accessibilityLabel("社区简介")
                }
            }.font(.subheadline).padding(.horizontal, 16).communityPanel(palette)
            Toggle("隐藏社区主页", isOn: $hidden).tint(palette.accent).font(.subheadline.weight(.medium))
                .frame(minHeight: 51).padding(.horizontal, 16).communityPanel(palette)
            Text("社区头像和昵称只用于网站及模组互动，不会更改游戏角色。")
                .font(.footnote).foregroundStyle(palette.secondary).padding(.horizontal, 6)
        }
        .sheet(isPresented: $selecting) {
            CommunityPhotoPicker { data in
                if let data { jpeg = data; remove = false }
                else { error = "无法读取头像，请重新选择一张图片。" }
            }
        }
        .onChange(of: session.generation) { _ in dismiss() }
        .onDisappear { task?.cancel() }
        .communityError($error)
    }

    private func save() {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...80).contains(trimmed.utf16.count), bio.utf16.count <= 1000 else {
            error = "昵称需为 1 至 80 个字符，简介最多 1000 个字符。"
            return
        }
        guard task == nil, session.user?.username == user.username else { return }
        let owner = session.generation
        task = Task {
            defer { task = nil }
            guard session.generation == owner, !Task.isCancelled else { return }
            do {
                try await session.edit(name: trimmed, bio: bio, hidden: hidden, image: jpeg, remove: remove)
                if !Task.isCancelled { dismiss() }
            } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
}

// PHPicker grants access only to the selected file. Decode a bounded thumbnail,
// apply its orientation and re-encode just the pixels, without EXIF or GPS data.
private struct CommunityPhotoPicker: UIViewControllerRepresentable {
    let completion: (Data?) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(completion) }
    func makeUIViewController(context: Context) -> PHPickerViewController {
        var configuration = PHPickerConfiguration()
        configuration.filter = .images
        configuration.selectionLimit = 1
        let picker = PHPickerViewController(configuration: configuration)
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ controller: PHPickerViewController, context: Context) {}

    final class Coordinator: NSObject, PHPickerViewControllerDelegate {
        let completion: (Data?) -> Void
        init(_ completion: @escaping (Data?) -> Void) { self.completion = completion }

        func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
            guard let provider = results.first?.itemProvider else { picker.dismiss(animated: true); return }
            provider.loadFileRepresentation(forTypeIdentifier: "public.image") { [completion] url, _ in
                let bytes = url.flatMap { Self.thumbnail($0) }
                DispatchQueue.main.async {
                    picker.dismiss(animated: true) { completion(bytes) }
                }
            }
        }

        static func thumbnail(_ url: URL) -> Data? {
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
            for side in [512, 320, 192] {
                let options = [kCGImageSourceCreateThumbnailFromImageAlways: true,
                               kCGImageSourceCreateThumbnailWithTransform: true,
                               kCGImageSourceThumbnailMaxPixelSize: side] as CFDictionary
                guard let pixels = CGImageSourceCreateThumbnailAtIndex(source, 0, options) else { return nil }
                let width = min(pixels.width, pixels.height)
                guard let crop = pixels.cropping(to: CGRect(x: (pixels.width - width) / 2, y: (pixels.height - width) / 2,
                                                            width: width, height: width)) else { return nil }
                for quality: CGFloat in [0.88, 0.72, 0.54] {
                    if let data = UIImage(cgImage: crop).jpegData(compressionQuality: quality), data.count <= 153600 {
                        return data
                    }
                }
            }
            return nil
        }
    }
}

struct CommunityInteractionButton<Content: View>: View {
    let action: NCLRCommunitySession.Interaction
    let palette: NCLRAccountPalette
    var count: Int? = nil
    var changed: ((Bool) -> Void)? = nil
    @ViewBuilder let label: (Bool) -> Content
    @ObservedObject private var session = NCLRCommunitySession.shared
    @State private var login = false
    @State private var sending = false
    @State private var error: String?

    private var enabled: Bool {
        switch action {
        case let .favorite(_, id): session.favorites.contains(id)
        case let .follow(name): session.following.contains(name)
        case .like: session.likes.contains(action.path)
        }
    }

    private var accessibilityName: String {
        switch action {
        case .like(.comment, _): enabled ? "取消赞" : "点赞"
        case .like(.post, _): enabled ? "取消动态点赞" : "点赞动态"
        case .like(.project, _): enabled ? "取消模组点赞" : "点赞模组"
        case .favorite: enabled ? "取消收藏" : "收藏"
        case .follow: enabled ? "已关注" : "关注"
        }
    }

    var body: some View {
        Button {
            guard session.user != nil else { login = true; return }
            let id = session.generation
            sending = true
            Task {
                defer { sending = false }
                guard session.generation == id else { return }
                do {
                    if let selected = try await session.toggle(action, count: count), session.generation == id {
                        changed?(selected)
                    }
                } catch { if session.generation == id { self.error = error.localizedDescription } }
            }
        } label: { label(enabled) }
        .accessibilityLabel(accessibilityName)
        .disabled(sending || session.busy.contains(action.path) || session.offline)
        .sheet(isPresented: $login) { CommunityLoginView(palette: palette) }
        .task(id: session.generation) { await session.loadInteractions() }
        .communityError($error)
    }
}

struct CommunityLikeButton: View {
    let kind: NCLRCommunitySession.ReactionKind
    let id: String
    let count: Int
    let palette: NCLRAccountPalette
    @ObservedObject private var session = NCLRCommunitySession.shared

    var body: some View {
        let action = NCLRCommunitySession.Interaction.like(kind, id)
        let total = session.likeCounts[action.path] ?? max(0, count)
        let project = kind == .project
        let prefix = kind == .comment ? "nclr.community.like." : "nclr.community.like.\(kind.rawValue)."
        CommunityInteractionButton(action: action, palette: palette, count: total) { liked in
            HStack(spacing: 5) {
                Image(systemName: liked ? "heart.fill" : "heart")
                Text(total, format: .number.notation(.compactName)).monospacedDigit().lineLimit(1)
            }
            .font(project ? .subheadline.weight(.semibold) : .footnote.weight(.medium))
            .foregroundStyle(liked ? Color.pink : (project ? palette.foreground : palette.secondary))
            .padding(.horizontal, project ? 12 : 0)
            .frame(minWidth: 44, minHeight: 44, alignment: project ? .center : .leading)
            .background(project ? palette.surface : Color.clear, in: Capsule())
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).fixedSize()
        .accessibilityIdentifier(prefix + id).accessibilityValue("\(total)")
    }
}

struct CommunityPageFooter<Row: Identifiable>: View {
    @ObservedObject var pages: CommunityPages<Row>
    let empty: String

    var body: some View {
        VStack(spacing: 8) {
            if pages.cached {
                Text("正在显示缓存内容").font(.footnote).foregroundStyle(.secondary)
            }
            if pages.loading {
                ProgressView().padding(8)
            } else if let error = pages.error {
                Text(error).font(.subheadline).foregroundStyle(.secondary)
                Button("重试") { Task { await pages.next() } }.buttonStyle(.bordered)
            } else {
                if pages.page > 0 && pages.items.isEmpty && !empty.isEmpty {
                    Text(empty).font(.subheadline).foregroundStyle(.secondary).padding(12)
                }
                if pages.hasMore {
                    Button("加载更多") { Task { await pages.next() } }.buttonStyle(.bordered)
                } else if pages.cached {
                    Button("重新加载") { Task { await pages.load() } }.buttonStyle(.bordered)
                }
            }
        }.frame(maxWidth: .infinity)
    }
}
