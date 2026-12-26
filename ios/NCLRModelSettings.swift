import SwiftUI

struct FabricModelSettingsPage: View {
    // A preview can receive a one-use key. The launcher never retains it.
    private let onSave: ((String) -> Void)?
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var draft: FabricModelSettings
    @State private var key: String
    @State private var remember: Bool
    @State private var storedAddress: URL?
    @State private var vaultIssue: String?
    @State private var deleting = false
    @State private var failure: String?
    @State private var request: Task<Void, Never>?
    @State private var models = [String]()
    @State private var choosing = false
    @State private var listIssue: String?
    @FocusState private var focus: Field?
    private enum Field { case endpoint, key, model }

    init(settings: FabricModelSettings = FabricModelSettings(), temporaryKey: String = "",
         onSave: ((String) -> Void)? = nil) {
        _draft = State(initialValue: settings)
        _key = State(initialValue: temporaryKey)
        _remember = State(initialValue: temporaryKey.isEmpty)
        self.onSave = onSave
    }

    private var address: URL? { draft.remote ? draft.address : nil }
    private var stored: Bool { storedAddress != nil && storedAddress == address }
    private var token: String { key.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var sectionTitleColor: Color { Color.primary.opacity(0.78) }
    private var supportingTextColor: Color { Color.primary.opacity(0.62) }

    var body: some View {
        NavigationView {
            GeometryReader { geometry in
                let wide = geometry.size.width >= 660 && !typeSize.isAccessibilitySize
                HStack(spacing: 0) {
                    if wide {
                        sidebar.frame(width: min(280, geometry.size.width * 0.31))
                        Divider()
                    }
                    Form {
                        if !wide {
                            Section {
                                Picker("模型来源", selection: $draft.remote) {
                                    Text("本机模型").tag(false)
                                    Text("在线 API").tag(true)
                                }.pickerStyle(.segmented)
                            }
                        }
                        Section {
                            HStack {
                                Text("并行分析")
                                Spacer()
                                Text("\(draft.parallelism) 路").monospacedDigit()
                            }
                            Slider(value: Binding(get: { Double(draft.parallelism) },
                                                  set: { draft.parallelism = Int($0.rounded()) }),
                                   in: 1...32, step: 1)
                                .accessibilityLabel("并行分析路数")
                                .accessibilityValue("\(draft.parallelism) 路")
                                .accessibilityIdentifier("fabric.model.parallelism")
                        } footer: {
                            Text("同时分析 1 至 32 组任务。并行越高，设备负载越高，在线服务也可能限流。临时网络故障最多重试 5 次。")
                        }
                        if draft.remote {
                            connection
                            modelPicker(compact: geometry.size.width < 430 || typeSize > .xxLarge)
                            advanced
                        } else {
                            device
                        }
                    }
                    .textInputAutocapitalization(.never)
                    .disableAutocorrection(true)
                }
            }
            .navigationTitle("AI 模型（LLM）")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("取消") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("保存") { save() }.accessibilityIdentifier("fabric.model.save")
                }
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("完成") { focus = nil }
                }
            }
            .sheet(isPresented: $choosing) {
                FabricModelList(models: models, selection: $draft.model)
            }
            .alert("无法保存", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
                Button("好", role: .cancel) {}
            } message: { Text(failure ?? "") }
        }
        .navigationViewStyle(.stack)
        .onChange(of: address) { _ in
            key = ""
            storedAddress = nil
            vaultIssue = nil
            resetList()
        }
        .onChange(of: draft.address) { _ in
            // Another service may use different IDs or reject extra reasoning controls.
            draft.model = ""
        }
        .onChange(of: key) { _ in resetList() }
        .task(id: address) {
            guard let address else { return }
            // Avoid looking up every partial hostname while typing.
            try? await Task.sleep(nanoseconds: 250_000_000)
            guard !Task.isCancelled else { return }
            do { storedAddress = try FabricVault.read(address) == nil ? nil : address }
            catch { vaultIssue = error.localizedDescription }
        }
        .onDisappear { request?.cancel() }
    }

    private var sidebar: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                Text("模型来源").font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
                source(false, "本机模型", "iphone")
                source(true, "在线 API", "cloud")
                Divider().padding(.vertical, 4)
                Text("所有游戏版本共用此设置。只有在模组转换报告中确认后，才会开始 AI 辅助转换。")
                    .font(.footnote).foregroundStyle(.secondary)
            }.padding()
        }
    }

    private func source(_ remote: Bool, _ title: String, _ icon: String) -> some View {
        let active = draft.remote == remote
        return Button {
            focus = nil
            draft.remote = remote
        } label: {
            HStack {
                Image(systemName: icon).frame(width: 24)
                Text(title).font(.body.weight(active ? .semibold : .regular))
                Spacer()
                if active { Image(systemName: "checkmark").font(.footnote.bold()) }
            }
            .foregroundColor(active ? .accentColor : .primary)
            .padding(.horizontal, 12).frame(minHeight: 48)
            .background(active ? Color.accentColor.opacity(0.12) : Color.clear,
                        in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private var device: some View {
        Section {
            Label("Apple 设备模型", systemImage: "cpu").font(.headline)
            Text("使用 Apple 智能在本机分析模组片段，无需填写密钥。").font(.callout)
            if let issue = FabricModel.localStatus {
                Label(issue, systemImage: "exclamationmark.circle").font(.callout)
                Button("改用在线 API") { draft.remote = true }
            } else {
                Label("本机模型可用", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
            }
        } footer: {
            Text("即使模型不可用，也能继续使用本机静态转换结果。")
        }
    }

    private var connection: some View {
        Section {
            VStack(alignment: .leading, spacing: 4) {
                Text("服务地址").font(.footnote.weight(.medium)).foregroundStyle(.secondary)
                TextField("https://api.openai.com/v1", text: $draft.endpoint)
                    .keyboardType(.URL).focused($focus, equals: .endpoint)
                    .submitLabel(.next).onSubmit { focus = .key }
                    .accessibilityLabel("服务地址")
                if address == nil && focus != .endpoint {
                    Text("请输入 HTTPS 地址，例如 https://api.openai.com/v1").font(.footnote).foregroundStyle(.red)
                }
            }
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text("API 密钥").foregroundStyle(.secondary)
                    if stored && token.isEmpty {
                        Label("已保存", systemImage: "checkmark.shield").foregroundStyle(.green)
                    }
                }.font(.footnote.weight(.medium))
                SecureField(stored ? "留空沿用，输入新密钥可替换" : "粘贴服务商提供的密钥", text: $key)
                    .focused($focus, equals: .key).submitLabel(.done).onSubmit { focus = nil }
                    .accessibilityLabel("API 密钥")
                if let vaultIssue { Text(vaultIssue).font(.footnote).foregroundStyle(supportingTextColor) }
                if !token.isEmpty {
                    Toggle("保存密钥到本机钥匙串", isOn: $remember).font(.callout)
                } else if stored {
                    Divider()
                        .overlay(supportingTextColor.opacity(0.28))
                        .padding(.top, 8)
                    Button("删除已保存的密钥", role: .destructive) { deleting = true }
                        .padding(.top, 2)
                        .confirmationDialog("立即删除此接口的密钥？", isPresented: $deleting, titleVisibility: .visible) {
                            Button("删除密钥", role: .destructive) { deleteKey() }
                        }
                }
            }
        } header: {
            Label("连接服务 · OpenAI 兼容", systemImage: "link")
                .font(.headline)
                .foregroundStyle(sectionTitleColor)
                .padding(.top, 8)
        } footer: {
            if !token.isEmpty && !remember {
                Text(onSave != nil ? "新密钥仅用于本次预览和转换，不会替换已存密钥。" :
                        "新密钥仅用于拉取列表。转换时使用已存密钥，或在预览中输入。")
                    .font(.footnote)
                    .foregroundStyle(supportingTextColor)
                    .padding(.bottom, -3)
            } else {
                Text("填写服务商提供的基础地址或完整对话地址。未保存密钥时，可在转换前临时输入。")
                    .font(.footnote)
                    .foregroundStyle(supportingTextColor)
                    .padding(.bottom, -3)
            }
        }
    }

    private var fetchButton: some View {
        Button {
            if request != nil { resetList() } else { fetch() }
        } label: {
            HStack(spacing: 6) {
                if request != nil {
                    ProgressView()
                    Text("取消拉取")
                } else {
                    Label(models.isEmpty ? "拉取模型列表" : "刷新模型列表", systemImage: "arrow.clockwise")
                }
            }
            .font(.callout.weight(.medium))
            .frame(minHeight: 32)
        }
        .buttonStyle(.bordered)
        .controlSize(.small)
        .fixedSize(horizontal: true, vertical: false)
        .accessibilityIdentifier("fabric.model.fetch")
    }

    private var modelField: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("模型 ID").font(.footnote.weight(.medium)).foregroundStyle(.secondary)
            TextField("从列表选择，或手动输入", text: $draft.model)
                .focused($focus, equals: .model).submitLabel(.done).onSubmit { focus = nil }
                .accessibilityLabel("模型 ID")
        }
    }

    private func modelPicker(compact: Bool) -> some View {
        Section {
            if compact {
                fetchButton
                modelField
            } else {
                HStack(alignment: .center, spacing: 12) {
                    modelField
                    fetchButton.fixedSize()
                }
            }
            if let listIssue { Text(listIssue).font(.callout).foregroundStyle(.red) }
            if !models.isEmpty && request == nil {
                Button("从 \(models.count) 个模型中选择") { focus = nil; choosing = true }
            }
        } header: {
            Label("选择模型", systemImage: "square.stack.3d.up")
                .font(.headline)
                .foregroundStyle(sectionTitleColor)
        } footer: {
            Text("拉取时只向服务商查询列表。请选择支持对话的模型。")
                .font(.footnote)
                .foregroundStyle(supportingTextColor)
        }
    }

    private var advanced: some View {
        Section {
            DisclosureGroup("高级选项") {
                Toggle("严格限制回答格式", isOn: $draft.structured)
                Text("建议开启。服务商不支持 JSON Schema 时可关闭，结果仍会在本机验证。")
                    .font(.footnote).foregroundStyle(.secondary)
                Text("推理与生成长度由模型和服务商决定。NCLR 只校验最终选择。")
                    .font(.footnote).foregroundStyle(.secondary)
            }
        }
    }

    private func resetList() {
        request?.cancel()
        request = nil
        models = []
        listIssue = nil
        choosing = false
    }

    private func fetch() {
        focus = nil
        listIssue = nil
        guard let address else { listIssue = "请先填写有效的 HTTPS 服务地址。"; focus = .endpoint; return }
        let value = token
        request = Task { @MainActor in
            defer { if !Task.isCancelled { request = nil } }
            do {
                let credential = value.isEmpty ? try FabricVault.read(address) ?? "" : value
                guard !credential.isEmpty else {
                    listIssue = "请先输入此接口的 API 密钥。"
                    focus = .key
                    return
                }
                let names = try await FabricModel.listModels(at: address, token: credential)
                try Task.checkCancellation()
                models = names
                choosing = true
            } catch {
                guard !Task.isCancelled else { return }
                listIssue = (error as? FabricIssue)?.message ?? "无法连接服务，请检查网络和服务地址。"
            }
        }
    }

    private func save() {
        focus = nil
        do {
            let useKey = draft.remote && !token.isEmpty
            if useKey { try FabricModel.validateToken(token) }
            try draft.save(key: useKey && remember ? token : nil)
            onSave?(useKey && !remember ? token : "")
            dismiss()
        } catch { failure = error.localizedDescription }
    }

    private func deleteKey() {
        guard let address else { return }
        do {
            try FabricVault.set(nil, for: address)
            storedAddress = nil
            resetList()
        } catch { vaultIssue = error.localizedDescription }
    }
}

private struct FabricModelList: View {
    let models: [String]
    @Binding var selection: String
    @Environment(\.dismiss) private var dismiss
    @State private var search = ""

    var body: some View {
        let results = search.isEmpty ? models : models.filter { $0.localizedCaseInsensitiveContains(search) }
        NavigationView {
            List {
                if results.isEmpty { Text("没有匹配的模型").foregroundStyle(.secondary) }
                ForEach(results, id: \.self) { name in
                    Button {
                        selection = name
                        dismiss()
                    } label: {
                        HStack {
                            Text(verbatim: name).foregroundStyle(.primary)
                            Spacer()
                            if selection == name { Image(systemName: "checkmark") }
                        }.frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .accessibilityAddTraits(selection == name ? .isSelected : [])
                }
            }
            .navigationTitle("选择模型 · \(results.count)")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: $search, placement: .navigationBarDrawer(displayMode: .always), prompt: "搜索模型 ID")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("取消") { dismiss() } }
            }
        }.navigationViewStyle(.stack)
    }
}
