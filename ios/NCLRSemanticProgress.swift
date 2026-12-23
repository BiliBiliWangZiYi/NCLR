import UIKit
import BackgroundTasks
import ActivityKit

@MainActor
final class FabricProgress {
    private let total: Int
    private let expire: () -> Void
    private var begin: ((String) -> Void)?
    private var identifier: String?
    private var started = false
    private var completed = false
    private var task: BGTask?
    private var lease: UIBackgroundTaskIdentifier = .invalid
    private var legacyUpdate: ((Int, String) -> Void)?
    private var legacyEnd: (() -> Void)?

    init(total: Int, expire: @escaping () -> Void) {
        self.total = max(1, total)
        self.expire = expire
    }

    // A continued processing task is user-initiated and has one unique ID.
    // The system owns the live activity, its cancellation and its lifetime.
    func start(_ run: @escaping (String) -> Void) {
        guard !started && !completed else { return }
        begin = run
        if #available(iOS 26.0, *), let bundle = Bundle.main.bundleIdentifier {
            let prefix = bundle + ".conversion."
            let patterns = Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String]
            let id = prefix + UUID().uuidString
            let scheduler = BGTaskScheduler.shared
            if patterns?.contains(prefix + "*") == true,
               scheduler.register(forTaskWithIdentifier: id, using: .main, launchHandler: { [weak self] task in
                   Task { @MainActor in
                       guard let self, let bg = task as? BGContinuedProcessingTask,
                             !self.completed, !self.started, self.identifier == id else {
                           task.setTaskCompleted(success: false)
                           return
                       }
                       self.task = bg
                       bg.expirationHandler = { [weak self] in
                           Task { @MainActor in self?.expired() }
                       }
                       bg.progress.totalUnitCount = Int64(self.total)
                       bg.progress.completedUnitCount = 0
                       self.launch("系统持续处理已启动，可从实时活动取消。")
                   }
               }) {
                identifier = id
                let request = BGContinuedProcessingTaskRequest(identifier: id, title: "NCLR · 模组转换",
                                                               subtitle: "准备验证 \(total) 项功能")
                request.strategy = .fail
                do {
                    try scheduler.submit(request)
                    Task { [weak self] in
                        try? await Task.sleep(nanoseconds: 5_000_000_000)
                        guard let self, !self.started, !self.completed else { return }
                        self.fallback()
                    }
                    return
                } catch {
                    identifier = nil
                }
            }
        }
        fallback()
    }

    private func launch(_ state: String) {
        guard !started && !completed else { return }
        started = true
        let action = begin
        begin = nil
        action?(state)
    }

    private func fallback() {
        if let id = identifier {
            BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: id)
            identifier = nil
        }
        guard UIApplication.shared.applicationState == .active else { expired(); return }
        lease = UIApplication.shared.beginBackgroundTask(withName: "NCLR · 模组转换") { [weak self] in
            Task { @MainActor in self?.expired() }
        }
        if #available(iOS 16.1, *), ActivityAuthorizationInfo().areActivitiesEnabled,
           let plugins = Bundle.main.builtInPlugInsURL,
           FileManager.default.fileExists(atPath: plugins.appendingPathComponent("NCLRConversion.appex").path) {
            startActivity()
        }
        launch(lease == .invalid ? "请保持应用在前台，进度会自动保存。" : "使用限时后台处理，系统暂停后可从报告继续。")
    }

    @available(iOS 16.1, *)
    private func startActivity() {
        typealias State = NCLRConversionAttributes.ContentState
        let initial = State(checked: 0, total: total, stage: "正在转换所选功能")
        guard let activity = try? Activity.request(attributes: NCLRConversionAttributes(), contentState: initial) else { return }
        let count = total
        var last: Task<Void, Never>?
        legacyUpdate = { done, text in
            let prior = last
            last = Task {
                await prior?.value
                await activity.update(using: State(checked: done, total: count, stage: text))
            }
        }
        legacyEnd = {
            let prior = last
            Task {
                await prior?.value
                await activity.end(using: nil, dismissalPolicy: .immediate)
            }
        }
    }

    func update(checked: Int, stage: String) {
        guard started && !completed else { return }
        if #available(iOS 26.0, *), let bg = task as? BGContinuedProcessingTask {
            bg.progress.completedUnitCount = Int64(min(checked, total))
            bg.updateTitle("NCLR · 模组转换", subtitle: "\(stage) · \(checked) / \(total)")
        } else {
            legacyUpdate?(checked, stage)
        }
    }

    private func expired() {
        guard !completed else { return }
        finish(success: false)
        expire()
    }

    func finish(success: Bool) {
        guard !completed else { return }
        completed = true
        begin = nil
        if let task {
            task.expirationHandler = nil
            task.setTaskCompleted(success: success)
            self.task = nil
        } else if let id = identifier {
            BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: id)
        }
        legacyEnd?()
        legacyEnd = nil
        legacyUpdate = nil
        if lease != .invalid {
            UIApplication.shared.endBackgroundTask(lease)
            lease = .invalid
        }
    }

    static func clearAbandonedActivities() {
        if #available(iOS 16.1, *) {
            let stale = Activity<NCLRConversionAttributes>.activities
            Task {
                for activity in stale { await activity.end(using: nil, dismissalPolicy: .immediate) }
            }
        }
    }
}
