import SwiftUI
import UIKit
import UniformTypeIdentifiers

// Keep all expensive package I/O and bytecode analysis off the main actor.
// A request always names its profile. Changing the launcher selection never
// redirects a pending conversion into a different version's storage.
private struct FabricBridge {
    let home: String
    let profile: String
    private static let queue = DispatchQueue(label: "nclr.fabric.inspect", qos: .userInitiated)
    private struct Reply: Decodable { let error: String?; let ok: Bool? }

    func request(_ op: String, generation: String? = nil, id: String? = nil,
                 output: String? = nil) async throws -> FabricAnalysis? {
        let fields = ["op": op, "generation": generation, "id": id, "output": output].compactMapValues { $0 }
        let json = try JSONSerialization.data(withJSONObject: fields, options: [.withoutEscapingSlashes])
        let command = String(decoding: json, as: UTF8.self)
        return try await withCheckedThrowingContinuation { continuation in
            Self.queue.async {
                continuation.resume(with: Result {
                    guard let pointer = horizon_ios_fabric_semantic(home, profile, command) else {
                        throw FabricIssue("分析器未返回结果。")
                    }
                    defer { horizon_ios_free_string(pointer) }
                    let data = Data(bytes: pointer, count: strlen(pointer))
                    let decoder = JSONDecoder()
                    let reply = try decoder.decode(Reply.self, from: data)
                    if let issue = reply.error {
                        if op == "apply" { throw FabricRejection(message: issue) }
                        throw FabricIssue(issue)
                    }
                    if op == "inspect" {
                        let report = try decoder.decode(FabricAnalysis.self, from: data)
                        guard report.profile == profile else { throw FabricIssue("版本已变化，请重新分析。") }
                        return report
                    }
                    guard reply.ok == true else { throw FabricIssue("本地验证失败。") }
                    return nil
                })
            }
        }
    }
}

@MainActor
private final class FabricReviewState: ObservableObject {
    // One session per profile. Dismissing the sheet leaves the confirmed batch
    // running, but the next sheet cannot start it a second time.
    private static var sessions = [String: FabricReviewState]()
    static func open(home: String, profile: String) -> FabricReviewState {
        let key = home + "/" + profile
        let state = sessions[key] ?? FabricReviewState(bridge: FabricBridge(home: home, profile: profile))
        sessions[key] = state
        if !state.busy { state.refresh() }
        return state
    }

    private let bridge: FabricBridge
    var profile: String { bridge.profile }
    @Published var report: FabricAnalysis?
    @Published var selected = Set<String>()
    @Published var pending = Set<String>()
    @Published var loading = false
    @Published var running = false
    @Published var checked = 0
    @Published var total = 0
    @Published var status = ""
    @Published var activityStatus = ""
    @Published var failures = [String: String]()
    private var worker: Task<Void, Never>?
    private var progress: FabricProgress?
    private var interrupted = false
    var busy: Bool { loading || running }

    private init(bridge: FabricBridge) { self.bridge = bridge }

    func refresh() {
        guard !busy else { return }
        loading = true
        selected = []
        Task {
            defer { loading = false }
            do {
                let next = try await bridge.request("inspect")
                if report?.generation != next?.generation {
                    failures.removeAll()
                    status = ""
                }
                report = next
                pending = next.map { FabricCheckpoint.load($0) } ?? []
            } catch {
                report = nil
                status = error.localizedDescription
            }
        }
    }

    func reset(id: String?) {
        guard !busy, let report else { return }
        loading = true
        Task {
            defer { loading = false }
            do {
                _ = try await bridge.request("reset", generation: report.generation, id: id)
                if let id {
                    self.report?.record(id: id, choice: nil)
                } else {
                    var updated = report
                    for mod in report.mods {
                        for feature in mod.features where feature.applied != nil {
                            updated.record(id: feature.id, choice: nil)
                        }
                    }
                    self.report = updated
                }
                status = "已恢复静态结果。重新启动游戏后生效。"
            } catch { status = error.localizedDescription }
        }
    }

    func discardPending() {
        guard let report, !busy else { return }
        selected.subtract(pending)
        pending = []
        failures.removeAll()
        FabricCheckpoint.save(report, [])
        status = ""
    }

    func begin(_ batch: FabricBatch, model: FabricModel) {
        guard !busy, !batch.ids.isEmpty, report?.generation == batch.report.generation else { return }
        running = true
        interrupted = false
        checked = 0
        total = batch.ids.count
        pending.formUnion(batch.ids)
        FabricCheckpoint.save(batch.report, pending)
        failures = failures.filter { !batch.ids.contains($0.key) }
        status = "正在申请后台处理…"
        activityStatus = ""
        let progress = FabricProgress(total: total) { [weak self] in self?.stop(expired: true) }
        self.progress = progress
        progress.start { [weak self] info in
            guard let self, self.running else { return }
            self.activityStatus = info
            self.worker = Task { await self.process(batch, model: model) }
        }
    }

    private func process(_ batch: FabricBatch, model: FabricModel) async {
        var accepted = 0
        var message: String?
        let version = batch.report.generation
        do {
            try await batch.run(preflight: {
                self.status = "正在复核模组版本…"
                _ = try await self.bridge.request("check", generation: version)
            }, convert: { input in
                self.status = "正在分析所选功能…"
                self.progress?.update(checked: self.checked, stage: "正在分析功能")
                return try await model.convert(input)
            }, apply: { id, answer in
                self.status = "正在本机验证结果…"
                _ = try await self.bridge.request("apply", generation: version, id: id, output: answer)
            }, advance: { job, choice, error in
                self.checked += 1
                if let choice {
                    self.report?.record(id: job.id, choice: choice)
                    self.pending.remove(job.id)
                    self.selected.remove(job.id)
                    FabricCheckpoint.save(batch.report, self.pending)
                    accepted += 1
                } else { self.failures[job.id] = error ?? "未通过验证" }
                self.progress?.update(checked: self.checked, stage: "已验证 \(accepted) 项")
            })
        } catch {
            if !Task.isCancelled { message = error.localizedDescription }
        }
        let remaining = total - accepted
        let detail = remaining == 0 ? "重新启动游戏后生效。" : "其余 \(remaining) 项保留静态结果，可重新选择。"
        let prefix = Task.isCancelled ? (interrupted ? "后台处理已结束。" : "已停止。") : (message ?? "")
        status = "\(prefix)已应用 \(accepted) / \(total) 项。\(detail)"
        end(success: remaining == 0)
    }

    func stop(expired: Bool = false) {
        guard running else { return }
        interrupted = expired
        if let worker {
            worker.cancel()
            status = "正在停止，已完成的结果会保留。"
        } else {
            status = "任务已停止，未发送模型请求。"
            end(success: false)
        }
    }

    private func end(success: Bool) {
        progress?.finish(success: success)
        progress = nil
        worker = nil
        running = false
    }
}

@objc(NCLRSemanticReview)
@MainActor
final class NCLRSemanticReview: NSObject {
    @objc(controllerWithHome:profile:failures:)
    static func controller(home: String, profile: String, failures: [String]) -> UIViewController {
        let state = FabricReviewState.open(home: home, profile: profile)
        return UIHostingController(rootView: FabricReportPage(state: state, imports: failures))
    }

    @objc static func clearAbandonedActivities() { FabricProgress.clearAbandonedActivities() }
}

private struct FabricReportDocument: FileDocument {
    static let readableContentTypes: [UTType] = [.plainText]
    let data: Data

    init(_ report: FabricAnalysis, importFailures: Int) {
        data = Data(report.textReport(importFailures: importFailures).utf8)
    }
    init(configuration: ReadConfiguration) throws {
        guard let contents = configuration.file.regularFileContents else {
            throw CocoaError(.fileReadCorruptFile)
        }
        data = contents
    }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}

private struct FabricReportPage: View {
    @ObservedObject var state: FabricReviewState
    let imports: [String]
    @Environment(\.dismiss) private var dismiss
    @State private var filter = 0
    @State private var search = ""
    @State private var preview = false
    @State private var reset = false
    @State private var document: FabricReportDocument?
    @State private var exporting = false
    @State private var exportError = false

    var body: some View {
        NavigationView {
            List {
                if !imports.isEmpty {
                    Section("未能导入 · \(imports.count)") {
                        ForEach(imports.indices, id: \.self) { Text(imports[$0]).font(.footnote) }
                    }
                }
                if state.loading {
                    Section {
                        HStack {
                            ProgressView()
                            Text("正在本机检查已启用模组…").font(.subheadline)
                        }
                    }
                }
                if state.running || !state.status.isEmpty {
                    Section {
                        if state.running {
                            ProgressView(value: Double(state.checked), total: Double(max(1, state.total))) {
                                Text("辅助转换 · \(state.checked) / \(state.total)").monospacedDigit()
                            }
                            Text(state.activityStatus).font(.footnote).foregroundStyle(.secondary)
                            Button("停止转换", role: .cancel) { state.stop() }
                        }
                        Text(state.status).font(.callout)
                    }
                }
                if let report = state.report, !state.loading {
                    summary(report)
                    if !report.mods.isEmpty { detail(report) }
                }
            }
            .listStyle(.insetGrouped)
            .navigationTitle("模组转换报告")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: $search, prompt: "查找模组或功能")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("完成") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button { state.refresh() } label: { Label("重新分析", systemImage: "arrow.clockwise") }
                        .disabled(state.busy)
                }
            }
            .safeAreaInset(edge: .bottom) {
                if let report = state.report, !state.busy, !state.selected.isEmpty {
                    Button {
                        preview = true
                    } label: {
                        Label("预览 AI 辅助 · 已选 \(state.selected.count) 项", systemImage: "wand.and.stars")
                            .frame(maxWidth: .infinity)
                    }
                    .accessibilityIdentifier("fabric.semantic.preview")
                    .buttonStyle(.borderedProminent)
                    .padding()
                    .background(.regularMaterial)
                    .sheet(isPresented: $preview) {
                        FabricConfirmPage(batch: FabricBatch(report: report, selection: state.selected)) { batch, model in
                            preview = false
                            state.begin(batch, model: model)
                        }
                    }
                }
            }
        }
        .navigationViewStyle(.stack)
        .fileExporter(isPresented: $exporting, document: document, contentType: .plainText,
                      defaultFilename: "NCLR-Fabric-\(state.profile).txt") { result in
            document = nil
            if case .failure = result { exportError = true }
        }
        .alert("无法保存报告，请检查目标文件夹和可用空间。", isPresented: $exportError) {
            Button("好", role: .cancel) {}
        }
        .confirmationDialog("恢复全部静态结果？", isPresented: $reset) {
            Button("移除本版本的辅助结果", role: .destructive) { state.reset(id: nil) }
        } message: { Text("保留原始 JAR 和静态转换结果。") }
    }

    @ViewBuilder
    private func summary(_ report: FabricAnalysis) -> some View {
        let risk = report.mods.filter(\.joinRisk).count
        let issues = report.mods.filter(\.unresolved).count
        let jobs = report.jobs
        let applied = report.mods.flatMap(\.features).filter { $0.applied != nil }.count
        Section {
            Label("Fabric \(state.profile) · \(report.mods.count) 个模组", systemImage: "shippingbox")
                .font(.headline)
            if report.mods.isEmpty {
                Text("未找到已启用的 Fabric 包。导入 JAR 或打开模组开关后重新分析。").font(.callout)
            } else {
                Text("\(issues) 个模组仍有待处理功能，其中 \(risk) 个可能影响进服。")
                    .font(.callout)
                Text("本机分析只确认可提取的内容。服务端的注册表、菜单和通道还需在联机时核对。")
                    .font(.footnote).foregroundStyle(.secondary)
                Button {
                    document = FabricReportDocument(report, importFailures: imports.count)
                    exporting = true
                } label: {
                    Label("保存完整报告到文件", systemImage: "square.and.arrow.down")
                }
                .disabled(state.busy)
                .accessibilityIdentifier("fabric.semantic.export")
            }
        } footer: { Text(report.analyzer).font(.caption2) }
        if !jobs.isEmpty || applied > 0 {
            Section {
                if !jobs.isEmpty {
                    Text("可辅助 \(jobs.count) 项 · 已应用 \(applied) 项").font(.headline)
                    Text("AI 可选择界面方案，或采用本机确认各分支结果一致的方块行为。AI 无法指定碰撞箱或亮度。缺失依赖、方块编号和未知网络协议无法用 AI 补齐。可直接使用静态结果。")
                        .font(.footnote).foregroundStyle(.secondary)
                    if !state.pending.isEmpty {
                        Button("选中上次未完成的 \(state.pending.count) 项") {
                            state.selected = state.pending
                            filter = 2
                            search = ""
                        }
                        Button("清除未完成记录", role: .destructive) { state.discardPending() }
                    }
                    Button(state.selected.count == jobs.count ? "取消全选" : "选中全部 \(jobs.count) 项并查看") {
                        if state.selected.count == jobs.count { state.selected = [] }
                        else {
                            state.selected = Set(jobs.map(\.id))
                            filter = 2
                            search = ""
                        }
                    }
                }
                if applied > 0 { Button("恢复全部静态结果", role: .destructive) { reset = true } }
            } header: { Text("可选辅助") }
            .disabled(state.busy)
        }
    }

    private func detail(_ report: FabricAnalysis) -> some View {
        let rows = report.mods.filter { mod in
            let match = search.isEmpty || mod.id.localizedCaseInsensitiveContains(search) ||
                mod.features.contains { $0.name.localizedCaseInsensitiveContains(search) }
            return match && (filter == 0 || (filter == 1 && mod.unresolved) ||
                             (filter == 2 && !mod.offers.isEmpty) || (filter == 3 && mod.joinRisk))
        }.sorted(by: FabricAnalysis.Mod.reportOrder)
        return Section {
            Picker("报告范围", selection: $filter) {
                Text("全部").tag(0)
                Text("待处理").tag(1)
                Text("可辅助").tag(2)
                Text("进服风险").tag(3)
            }.pickerStyle(.segmented)
            if rows.isEmpty {
                Text("没有符合条件的模组").foregroundStyle(.secondary)
            }
            ForEach(rows.indices, id: \.self) { index in
                let mod = rows[index]
                if filter == 2 {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(mod.id).font(.headline)
                        ForEach(mod.offers, id: \.id) { feature in choice(feature) }
                    }
                } else {
                    DisclosureGroup {
                        ForEach(mod.features.indices, id: \.self) { i in
                            featureView(mod.features[i])
                        }
                    } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(verbatim: mod.id).font(.headline)
                            Text(verbatim: mod.version).font(.caption).foregroundStyle(.secondary)
                            HStack {
                                if mod.joinRisk { Label("可能影响进服", systemImage: "exclamationmark.triangle").foregroundColor(.orange) }
                                else if mod.unresolved { Text("部分功能待处理") }
                                else { Text("待联机验证") }
                                if !mod.offers.isEmpty { Text("可辅助 \(mod.offers.count) 项").foregroundColor(.accentColor) }
                            }.font(.caption)
                        }.padding(.vertical, 2)
                    }.id(mod.id + mod.sha256 + String(index))
                }
            }
        } header: { Text("功能和依据 · \(rows.count)") }
    }

    private func featureView(_ feature: FabricAnalysis.Feature) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(verbatim: feature.name).font(.subheadline.weight(.medium))
            Text(feature.title).font(.caption.bold())
                .foregroundColor(feature.affects_join ? .orange : .secondary)
            Text(verbatim: feature.evidence).font(.footnote).foregroundStyle(.secondary)
            if let applied = feature.applied {
                Text(applied.summary).font(.caption)
                Button("恢复静态结果") { state.reset(id: feature.id) }
                    .buttonStyle(.borderless).disabled(state.busy)
            } else if feature.input != nil { choice(feature) }
        }.padding(.vertical, 5)
    }

    private func choice(_ feature: FabricAnalysis.Feature) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Toggle(isOn: Binding(get: { state.selected.contains(feature.id) }, set: { flag in
                if flag { state.selected.insert(feature.id) } else { state.selected.remove(feature.id) }
            })) {
                Text(filter == 2 ? feature.name : "加入辅助转换").font(.subheadline)
            }.disabled(state.busy)
            if let reason = state.failures[feature.id] {
                Text(reason).font(.footnote).foregroundColor(.orange)
            }
        }
    }
}


private struct FabricConfirmPage: View {
    let batch: FabricBatch
    let confirm: (FabricBatch, FabricModel) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var remote = false
    @State private var endpoint = UserDefaults.standard.string(forKey: "fabric.model.endpoint") ?? "https://api.openai.com/v1"
    @State private var model = UserDefaults.standard.string(forKey: "fabric.model.name") ?? ""
    @State private var token = ""
    @State private var structured = true
    @State private var direct = false
    @State private var remember = false
    @State private var stored = false
    @State private var error = ""
    @State private var asking = false

    private var address: URL? { try? FabricModel.endpoint(endpoint) }
    private var issue: String? {
        if !remote { return FabricModel.localStatus }
        if address == nil { return "请填写有效的 HTTPS 地址。" }
        do {
            try FabricModel.validateModel(model)
            if !token.isEmpty || !stored { try FabricModel.validateToken(token) }
        } catch { return error.localizedDescription }
        return nil
    }

    var body: some View {
        NavigationView {
            Form {
                Section {
                    Picker("执行方式", selection: $remote) {
                        Text("设备模型").tag(false)
                        Text("自备 API").tag(true)
                    }.pickerStyle(.segmented)
                    if remote { cloudSettings }
                    else {
                        Text("使用 Apple 智能的设备语言模型。分析片段留在本机。如不可用，可返回继续使用静态结果。")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                    if let issue { Text(issue).font(.footnote).foregroundColor(.orange) }
                } header: { Text("选择模型") }
                Section {
                    Text("\(batch.ids.count) 项功能 · 合并为 \(batch.groups.count) 次推理")
                    let n = batch.groups.count
                    Text("预计输入约 \(batch.tokens) tokens，每次生成上限 384 tokens（含推理）。按每次 5–30 秒估算，约需 \(n * 5)–\(n * 30) 秒。")
                        .font(.footnote).foregroundStyle(.secondary)
                    Text(remote
                         ? "所选服务商将收到下方的提示与提取片段，可能包含类名、方法名、枚举常量名、资源名和方块行为统计。费用和留存规则由服务商决定。不会上传 JAR、账号、服务器数据、表单输入或存档。"
                         : "相同的证据只处理一次，每项结果都要通过本地验证。可以随时停止。")
                        .font(.footnote)
                    DisclosureGroup("共同提示词") { snippet(FabricModel.prompt) }
                    if remote && direct { snippet(#"{"reasoning_effort":"none"}"#) }
                    ForEach(batch.groups.indices, id: \.self) { i in
                        let group = batch.groups[i]
                        DisclosureGroup("片段 \(i + 1) · \(group.jobs.count) 项") {
                            ForEach(group.jobs) { job in Text(verbatim: job.title).font(.caption) }
                            snippet(group.input)
                            if remote && structured, let proposal = try? FabricProposal(group.input) {
                                Text("响应格式").font(.caption)
                                snippet(String(decoding: proposal.schemaBytes, as: UTF8.self))
                            }
                        }
                    }
                } header: { Text(remote ? "发送预览" : "本机输入预览") }
                Section {
                    if !error.isEmpty { Text(error).font(.callout).foregroundColor(.red) }
                    Button {
                        asking = true
                    } label: {
                        Label(remote ? "确认发送并开始" : "开始本机转换", systemImage: "wand.and.stars")
                    }
                    .disabled(issue != nil || batch.groups.isEmpty)
                    .accessibilityIdentifier("fabric.semantic.confirm")
                } footer: {
                    Text("可在报告中取消。系统允许时会显示实时活动。后台时间由 iOS 管理，未完成的任务可手动继续。")
                }
            }
            .navigationTitle("辅助转换预览")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("返回") { dismiss() } }
            }
            .confirmationDialog(remote ? "发送至 \(address?.host ?? "")？" : "开始本机转换？",
                                isPresented: $asking, titleVisibility: .visible) {
                Button(remote ? "发送 \(batch.groups.count) 次请求" : "仅在本机运行") { start() }
            } message: {
                Text(remote ? "\(model)\n\(address?.absoluteString ?? "")\n仅发送预览中的片段。可能产生费用。" :
                        "未通过验证的功能将保留静态结果。")
            }
            .onChange(of: endpoint) { _ in token = ""; remember = false; direct = false; checkVault() }
            .onChange(of: remote) { _ in token = ""; remember = false; checkVault() }
        }.navigationViewStyle(.stack)
    }

    @ViewBuilder
    private var cloudSettings: some View {
        Text("兼容 OpenAI Chat Completions 的 HTTPS 接口")
            .font(.footnote).foregroundStyle(.secondary)
        TextField("服务地址", text: $endpoint)
            .keyboardType(.URL).textInputAutocapitalization(.never).disableAutocorrection(true)
        if let url = address { Text(verbatim: url.absoluteString).font(.caption).foregroundStyle(.secondary) }
        TextField("模型名称", text: $model)
            .textInputAutocapitalization(.never).disableAutocorrection(true)
        Toggle("使用严格结构化输出", isOn: $structured)
        Text("仅在接口不支持 JSON Schema 时关闭。两种方式都只接受本机提供的候选编号，失败不会自动重发。")
            .font(.caption).foregroundStyle(.secondary)
        Toggle("请求关闭额外推理", isOn: $direct)
        Text("仅在模型支持 reasoning_effort = none 时开启，可减少等待和推理用量。")
            .font(.caption).foregroundStyle(.secondary)
        SecureField(stored ? "留空使用该接口已存密钥" : "API 密钥", text: $token)
            .textInputAutocapitalization(.never).disableAutocorrection(true)
        if !token.isEmpty { Toggle("密钥保存在本机钥匙串", isOn: $remember) }
        if stored, let address {
            Button("删除此接口的已存密钥", role: .destructive) {
                do {
                    try FabricVault.set(nil, for: address)
                    token = ""
                    checkVault()
                } catch { self.error = error.localizedDescription }
            }
        }
    }

    private func snippet(_ value: String) -> some View {
        Text(verbatim: value).font(.system(.caption, design: .monospaced))
            .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
    }

    private func checkVault() {
        error = ""
        stored = false
        if remote, let address {
            do { stored = try FabricVault.read(address) != nil }
            catch { self.error = error.localizedDescription }
        }
    }

    private func start() {
        guard issue == nil else { return }
        if !remote {
            confirm(batch, .device)
            return
        }
        do {
            let url = try FabricModel.endpoint(endpoint)
            let value = token.isEmpty ? (try FabricVault.read(url) ?? "") : token
            try FabricModel.validateModel(model)
            try FabricModel.validateToken(value)
            if remember, !token.isEmpty { try FabricVault.set(value, for: url) }
            UserDefaults.standard.set(url.absoluteString, forKey: "fabric.model.endpoint")
            UserDefaults.standard.set(model, forKey: "fabric.model.name")
            token = ""
            confirm(batch, .remote(url: url, model: model, token: value, structured: structured, direct: direct))
        } catch { self.error = error.localizedDescription }
    }
}

