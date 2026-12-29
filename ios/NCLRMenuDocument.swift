import CoreGraphics
import Foundation

enum MenuProfile: String, CaseIterable, Identifiable {
    case native, fabric
    var id: String { rawValue }
    var name: String { self == .native ? "Native" : "Fabric" }
    var title: String { self == .native ? "Native · 完整" : "Fabric · 仅多人" }
    var file: String { self == .native ? "customization/studio.json" : "customization/studio-fabric.json" }
    func supports(_ action: String) -> Bool {
        self == .native || !["singleplayer", "minecraft-realms", "world-options", "splitscreen-settings"].contains(action)
    }
    func version(for instance: String) -> String {
        self == .fabric && instance == "fabric1.21.1" ? "1.21.1" : "26.3"
    }
    // Used only for the design surface. Live presses always require an
    // engine-published bit for the foreground screen.
    func previewMask(_ screen: String) -> UInt64 {
        let pause = screen == "pause"
        var mask: UInt64 = pause ? 2 : 1
        for (i, action) in MenuDocument.actions.enumerated() where supports(action) {
            if action == "options" || (pause ? i >= 9 : i < 9) { mask |= 4 << i }
        }
        return mask
    }
}

struct MenuLayouts: Equatable {
    var native = MenuDocument()
    var fabric = MenuDocument(pages: [.standard("title", profile: .fabric)])
    subscript(_ profile: MenuProfile) -> MenuDocument {
        get { profile == .native ? native : fabric }
        set { if profile == .native { native = newValue } else { fabric = newValue } }
    }
    var media: Set<String> {
        Set((native.pages + fabric.pages).flatMap { $0.items }.flatMap { $0.media })
    }
}

// This schema also crosses the Rust import boundary. It never carries an
// account, absolute URL, or live variable values back into the shared pack.
struct MenuDocument: Codable, Equatable {
    var version = 1
    var pages: [MenuPage] = [.standard("title")]
    var variables: [String: String] = [:]

    // Swift normalizes canonically equivalent Unicode strings for equality.
    // Reject such duplicate identities before SwiftUI and UIKit key their views.
    var validIDs: Bool {
        Set(pages.map(\.id)).count == pages.count
            && pages.allSatisfy {
                Set($0.items.map(\.id)).count == $0.items.count
            }
    }
    func page(_ id: String) -> MenuPage? { pages.first { $0.id == id } }

    static let actions = [
        "singleplayer", "multiplayer", "minecraft-realms", "options", "quit-game",
        "friends", "language", "accessibility-settings", "mods", "back-to-game", "disconnect",
        "statistics", "advancements", "world-options", "server-links", "splitscreen-settings",
    ]
    static let labels = [
        "singleplayer": "单人游戏", "multiplayer": "多人游戏", "minecraft-realms": "Realms",
        "options": "游戏设置", "quit-game": "返回启动器", "friends": "好友", "language": "语言",
        "accessibility-settings": "辅助功能", "mods": "模组", "back-to-game": "继续游戏",
        "disconnect": "退出世界", "statistics": "统计信息", "advancements": "进度", "world-options": "世界设置",
        "server-links": "服务器链接", "splitscreen-settings": "分屏设置", "page": "打开页面", "back": "返回",
        "server": "加入服务器", "link": "访问网页", "toggle": "切换变量", "set": "设置变量", "native": "原生菜单",
    ]
    static let kinds = [
        "image": "图片", "background": "背景", "button": "按钮", "text": "文字",
        "video": "视频", "panorama": "全景", "music": "音乐", "particles": "粒子", "player": "玩家", "entity": "实体",
    ]
    static func allowed(_ action: String, surface: UInt64) -> Bool {
        if ["page", "back", "link", "native", "set", "toggle"].contains(action) { return true }
        guard let i = actions.firstIndex(of: action == "server" ? "multiplayer" : action) else { return false }
        return surface & (4 << i) != 0 && (action != "server" || surface & 3 == 1)
    }

    static func destination(_ action: String, _ target: String) -> String? {
        guard !target.isEmpty, target.utf8.count <= 1024,
            target.unicodeScalars.allSatisfy({ $0.isASCII && $0.value > 32 && $0.value < 127 })
        else { return nil }
        if action == "link", let c = URLComponents(string: target),
            ["https", "http"].contains(c.scheme?.lowercased() ?? ""), c.user == nil, c.password == nil,
            c.host?.isEmpty == false, let u = c.url, !target.contains("\\")
        {
            return u.absoluteString
        }
        if action == "server", target.count <= 255,
            target.range(
                of: #"^(?:[A-Za-z0-9][A-Za-z0-9_.-]*|\[[A-Fa-f0-9:]+\])(?::[0-9]{1,5})?$"#,
                options: .regularExpression) != nil
        {
            if target.last != "]", let colon = target.lastIndex(of: ":") {
                guard let port = UInt16(target[target.index(after: colon)...]), port > 0 else { return nil }
            }
            return target
        }
        return nil
    }
}

enum MenuBackdrop: String, CaseIterable, Identifiable {
    case options = "options_screen"
    case worlds = "select_world_screen"
    case multiplayer = "join_multiplayer_screen"
    case realms = "realms_main_screen"

    var id: String { rawValue }
    var title: String {
        switch self {
        case .options: return "游戏设置"
        case .worlds: return "世界选择"
        case .multiplayer: return "多人联机"
        case .realms: return "Realms"
        }
    }
    static func available(_ profile: MenuProfile) -> [Self] {
        profile == .native ? allCases : [.options, .multiplayer]
    }
}

extension MenuDocument {
    // Native screens render their own controls. Show only the effective
    // background in both the editing canvas and the interactive preview.
    func previewPage(_ page: MenuPage) -> MenuPage {
        guard page.backdrop != nil else { return page }
        func background(_ source: MenuPage?) -> MenuNode? {
            source?.items.last { item in
                ["background", "panorama"].contains(item.kind) && !item.hidden
                    && item["condition"].isEmpty && item.number("opacity", 1, 0...1) > 0
                    && (!item["image"].isEmpty || (item.kind == "panorama" ? item.frames.count == 6 : !item.frames.isEmpty))
            }
        }
        let layer = background(page) ?? background(self.page("title"))
        return MenuPage(id: page.id, name: page.name, items: [layer].compactMap { $0 })
    }
}

struct MenuPage: Codable, Identifiable, Equatable {
    var id: String
    var name: String
    var items: [MenuNode]
    var backdrop: MenuBackdrop? { MenuBackdrop(rawValue: id) }
    var title: String { id == "title" ? "主界面" : id == "pause" ? "暂停界面" : name }

    static func standard(_ id: String, profile: MenuProfile = .native) -> Self {
        if let scene = MenuBackdrop(rawValue: id) {
            return Self(id: id, name: scene.title + "背景", items: [])
        }
        let actions =
            id == "title"
            ? ["singleplayer", "multiplayer", "minecraft-realms", "options", "quit-game"].filter(profile.supports)
            : id == "pause" ? ["back-to-game", "options", "disconnect"] : ["back"]
        var items = [
            MenuNode(
                kind: "text", rect: [140, 44, 360, 42],
                props: ["text": id == "title" ? "欢迎，%playername%" : id == "pause" ? "游戏暂停" : "新页面", "size": "23"])
        ]
        let top: CGFloat = id == "title" && profile == .fabric ? 144 : 116
        for (i, action) in actions.enumerated() {
            items.append(
                MenuNode(
                    kind: "button", rect: [216, top + CGFloat(i) * 44, 208, 34],
                    props: ["action": action, "motion": "scale", "fade": "0.25"]))
        }
        return Self(id: id, name: "新页面", items: items)
    }
}

struct MenuNode: Codable, Equatable, Identifiable {
    var id = UUID().uuidString
    var kind: String
    var rect: [CGFloat] = [220, 160, 200, 36]
    var props: [String: String] = [:]
    var frames: [String] = []
    subscript(_ key: String) -> String {
        get { props[key] ?? "" }
        set { props[key] = newValue.isEmpty ? nil : newValue }
    }
    func number(_ key: String, _ fallback: CGFloat, _ range: ClosedRange<CGFloat>) -> CGFloat {
        guard let value = Double(self[key]), value.isFinite else { return fallback }
        return min(range.upperBound, max(range.lowerBound, CGFloat(value)))
    }
    var label: String {
        if kind == "button" && !self["image"].isEmpty && self["hideLabel"] == "1" { return "" }
        if !self["text"].isEmpty { return self["text"] }
        if kind == "button" {
            return MenuDocument.labels[self["action"]] ?? "按钮"
        }
        return MenuDocument.kinds[kind] ?? kind
    }
    var locked: Bool { self["locked"] == "1" }
    var hidden: Bool { self["hidden"] == "1" }
    var representsPlayer: Bool {
        kind == "player" || (kind == "entity" && ["player", "minecraft:player"].contains(self["entity"].lowercased()))
    }
    var layerName: String {
        if !self["name"].isEmpty { return self["name"] }
        if kind == "image" || kind == "background", !self["image"].isEmpty {
            return ((self["image"] as NSString).lastPathComponent as NSString).deletingPathExtension
        }
        return label.isEmpty ? "贴图按钮" : label
    }
    var coversCanvas: Bool { kind == "image" && box.width >= 640 && box.height >= 360 }
    var scalesWithCanvas: Bool {
        guard kind == "image" else { return false }
        if self["scaling"].isEmpty { return coversCanvas }
        return self["scaling"] == "canvas"
    }
    var full: Bool { ["background", "video", "panorama", "particles"].contains(kind) }
    var media: Set<String> {
        Set(frames + ["image", "pressed", "hover", "sound"].compactMap { props[$0] }).subtracting([""])
    }
    var box: CGRect {
        get { rect.count == 4 ? CGRect(x: rect[0], y: rect[1], width: rect[2], height: rect[3]) : .zero }
        set { rect = [newValue.minX, newValue.minY, newValue.width, newValue.height] }
    }
    func frame(in size: CGSize) -> CGRect {
        let x = size.width / 640
        let y = size.height / 360
        let raw = box
        if full { return CGRect(origin: .zero, size: size) }
        let cover = scalesWithCanvas
        let sx = kind == "button" || kind == "text" || cover ? x : min(x, y)
        let sy = kind == "button" || cover ? y : min(x, y)
        let width = min(3 * size.width, raw.width * sx)
        let height = min(3 * size.height, raw.height * sy)
        var frame = CGRect(x: raw.midX * x - width / 2, y: raw.midY * y - height / 2, width: width, height: height)
        if kind == "button" {
            frame.size.width = min(size.width, max(16 * x, width))
            frame.size.height = min(size.height, max(14 * y, height))
            frame.origin.x = max(0, min(size.width - frame.width, frame.minX))
            frame.origin.y = max(0, min(size.height - frame.height, frame.minY))
        }
        return frame
    }
    func positioned(in size: CGSize, safe: CGRect) -> CGRect {
        var r = frame(in: size)
        guard kind == "button" && !safe.isEmpty else { return r }
        r.size.width = min(r.width, safe.width)
        r.size.height = min(r.height, safe.height)
        r.origin.x = min(safe.maxX - r.width, max(safe.minX, r.origin.x))
        r.origin.y = min(safe.maxY - r.height, max(safe.minY, r.origin.y))
        return r
    }
}

struct MenuEnvironment {
    var values: [String: String]
    var variables: [String: String]
    static func menu(_ profile: MenuProfile, version: String, player: String, variables: [String: String]) -> Self {
        Self(values: ["playername": player, "username": player, "mcversion": version, "version": version,
                      "loader": profile.rawValue, "profile": profile.rawValue,
                      "language": Locale.preferredLanguages.first ?? "zh"], variables: variables)
    }
    mutating func surface(_ mask: UInt64) {
        values["screen"] = mask & 3 == 2 ? "pause" : "title"
        values["multiplayer"] = MenuDocument.allowed("multiplayer", surface: mask) ? "true" : "false"
        values["singleplayer"] = MenuDocument.allowed("singleplayer", surface: mask) ? "true" : "false"
    }
    func value(_ key: String) -> String? {
        let k = key.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(
            in: CharacterSet(charactersIn: "%"))
        return values[k] ?? variables[k.hasPrefix("var:") ? String(k.dropFirst(4)) : k]
    }
    // Substitutions are single-pass. Values are never parsed as subsequent
    // placeholders, action names, paths or executable instructions.
    private static let placeholders = try! NSRegularExpression(
        pattern:
            #"%([\w.:-]+)%|\{\s*"placeholder"\s*:\s*"([\w.:-]+)"(?:\s*,\s*"values"\s*:\s*\{\s*"(?:name|key|variable)"\s*:\s*"([\w.:-]+)"\s*\})?\s*\}"#
    )
    func expand(_ text: String) -> String {
        if !text.contains("%") && !text.contains("{") { return text }
        let raw = text as NSString
        var result = ""
        var cursor = 0
        for match in Self.placeholders.matches(in: text, range: NSRange(location: 0, length: raw.length)).prefix(32) {
            result += raw.substring(with: NSRange(location: cursor, length: match.range.location - cursor))
            let i = match.range(at: 3).location != NSNotFound ? 3 : match.range(at: 2).location != NSNotFound ? 2 : 1
            result += value(raw.substring(with: match.range(at: i))) ?? ""
            cursor = NSMaxRange(match.range)
            if result.utf8.count >= 2048 { break }
        }
        return String((result + raw.substring(from: cursor)).prefix(2048))
    }
    func matches(_ expression: String) -> Bool {
        if expression.isEmpty { return true }
        let parts = expression.components(separatedBy: "&&")
        guard parts.count <= 8 else { return false }
        return parts.allSatisfy { test in
            for op in ["!=", "==", ">=", "<=", ">", "<", "="] {
                guard let pos = test.range(of: op) else { continue }
                let left = String(test[..<pos.lowerBound]).trimmingCharacters(in: .whitespaces)
                let right = String(test[pos.upperBound...]).trimmingCharacters(in: .whitespaces)
                guard let a = value(left) else { return false }
                let b = expand(right)
                if op == "!=" { return a != b }
                if op == "==" || op == "=" { return a == b }
                guard let x = Double(a), let y = Double(b), x.isFinite, y.isFinite else { return false }
                switch op {
                case ">": return x > y
                case ">=": return x >= y
                case "<": return x < y
                default: return x <= y
                }
            }
            let inverse = test.hasPrefix("!")
            guard let v = value(inverse ? String(test.dropFirst()) : test) else { return false }
            return inverse != ["true", "1", "yes"].contains(v.lowercased())
        }
    }
    mutating func assign(_ op: String, _ argument: String) {
        let pair = argument.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
        guard let part = pair.first, !part.isEmpty, part.utf8.count <= 64,
            values[String(part)] == nil, variables.count < 64 || variables[String(part)] != nil
        else { return }
        let key = String(part)
        if op == "toggle" { variables[key] = matches(key) ? "false" : "true" }
        if op == "set" && pair.count == 2 { variables[key] = String(expand(String(pair[1])).prefix(512)) }
    }
}
