import CoreGraphics
import Foundation

/// History, the selected layer and the originating screen belong to a layout.
/// Page and node IDs may legitimately be the same in the other layout.
struct MenuEditing {
    struct Snapshot {
        var document: MenuDocument
        var pageID: String
        var screen: String
        var selection: String?
    }
    var value: Snapshot
    private var past: [Snapshot] = []
    private var future: [Snapshot] = []
    private var group: String?
    private var lastEdit: TimeInterval = 0

    init(_ document: MenuDocument) {
        let root = document.page("title") == nil ? "pause" : "title"
        value = Snapshot(document: document, pageID: root, screen: root)
    }
    var canUndo: Bool { !past.isEmpty }
    var canRedo: Bool { !future.isEmpty }

    mutating func endGroup() { group = nil }
    mutating func checkpoint(_ field: String? = nil) {
        let time = ProcessInfo.processInfo.systemUptime
        defer { group = field; lastEdit = time }
        if let field, field == group, time - lastEdit < 1.2 { return }
        if past.last?.document != value.document {
            if past.count == 40 { past.removeFirst() }
            past.append(value)
        }
        future.removeAll(keepingCapacity: true)
    }
    mutating func undo() {
        endGroup()
        while let previous = past.popLast() {
            if previous.document == value.document { continue }
            future.append(value)
            value = previous
            return
        }
    }
    mutating func redo() {
        endGroup()
        guard let next = future.popLast() else { return }
        past.append(value)
        value = next
    }
    mutating func choose(_ id: String) {
        guard value.document.page(id) != nil else { return }
        endGroup()
        value.pageID = id
        value.selection = nil
        if ["title", "pause"].contains(id) { value.screen = id }
    }
}

extension MenuNode {
    var resizable: Bool { !full && kind != "music" }
    func canSelect(profile: MenuProfile, screen: String) -> Bool {
        resizable && !hidden && !locked
            && (kind != "button" || MenuDocument.allowed(self["action"], surface: profile.previewMask(screen)))
    }
    // Map a dragged display rectangle back to reference units. Images have a
    // uniform scale, while the *centre* always tracks both axes of the canvas.
    func referenceRect(_ display: CGRect, in size: CGSize) -> CGRect {
        let x = size.width / 640, y = size.height / 360
        guard x > 0, y > 0 else { return box }
        let sx = kind == "button" || kind == "text" || scalesWithCanvas ? x : min(x, y)
        let sy = kind == "button" || scalesWithCanvas ? y : min(x, y)
        let w = min(8192, max(kind == "button" ? 16 : 1, display.width / sx))
        let h = min(8192, max(kind == "button" ? 14 : 1, display.height / sy))
        return CGRect(x: min(8192, max(-8192, display.midX / x - w / 2)),
                      y: min(8192, max(-8192, display.midY / y - h / 2)), width: w, height: h)
    }
}

enum MenuRatio: String, CaseIterable {
    case phone = "手机"
    case wide = "16∶9"
    case tablet = "iPad"
    var aspect: CGFloat {
        switch self {
        case .phone: return 19.5 / 9
        case .wide: return 16 / 9
        case .tablet: return 4 / 3
        }
    }
    func fit(_ available: CGRect) -> CGRect {
        let width = max(1, min(available.width, available.height * aspect))
        return CGRect(x: available.midX - width / 2, y: available.midY - width / aspect / 2,
                      width: width, height: width / aspect)
    }
}

struct MenuViewport: Equatable {
    var zoom: CGFloat = 1
    var offset: CGPoint = .zero

    func rect(in fit: CGRect) -> CGRect {
        let w = fit.width * zoom, h = fit.height * zoom
        return CGRect(x: fit.midX + offset.x - w / 2, y: fit.midY + offset.y - h / 2, width: w, height: h)
    }
    func adjusted(in fit: CGRect, zoom next: CGFloat, anchor: CGPoint, translation: CGPoint = .zero) -> Self {
        let level = min(6, max(0.5, next))
        func position(_ original: CGFloat, _ delta: CGFloat, _ focus: CGFloat, _ extent: CGFloat) -> CGFloat {
            let nextOffset = focus + (original - focus) * (level / zoom) + delta
            let limit = max(0, (extent * (1 + level)) / 2 - min(56, extent / 2))
            return min(limit, max(-limit, nextOffset))
        }
        return Self(zoom: level, offset: CGPoint(
            x: position(offset.x, translation.x, anchor.x - fit.midX, fit.width),
            y: position(offset.y, translation.y, anchor.y - fit.midY, fit.height)))
    }
}

extension MenuNode {
    var angle: CGFloat { number("rotation", 0, -360...360) * .pi / 180 }
    func canvasFrame(_ canvas: CGRect) -> CGRect {
        frame(in: canvas.size).offsetBy(dx: canvas.minX, dy: canvas.minY)
    }
    func hit(_ point: CGPoint, in canvas: CGRect, minimum: CGFloat = 0) -> Bool {
        let r = canvasFrame(canvas)
        let dx = point.x - r.midX, dy = point.y - r.midY
        return abs(cos(angle) * dx + sin(angle) * dy) <= max(r.width / 2, minimum / 2)
            && abs(cos(angle) * dy - sin(angle) * dx) <= max(r.height / 2, minimum / 2)
    }
    func corners(_ canvas: CGRect) -> [CGPoint] {
        let r = canvasFrame(canvas)
        return (0..<4).map { i in
            let x = (i & 1 == 0 ? -r.width : r.width) / 2
            let y = (i & 2 == 0 ? -r.height : r.height) / 2
            return CGPoint(x: r.midX + cos(angle) * x - sin(angle) * y,
                           y: r.midY + sin(angle) * x + cos(angle) * y)
        }
    }
    func resizing(_ corner: Int, by delta: CGPoint, in size: CGSize) -> CGRect {
        let r = frame(in: size)
        let dx = cos(angle) * delta.x + sin(angle) * delta.y
        let dy = -sin(angle) * delta.x + cos(angle) * delta.y
        let signX: CGFloat = corner & 1 == 0 ? -1 : 1
        let signY: CGFloat = corner & 2 == 0 ? -1 : 1
        let minWidth = kind == "button" ? 16 * size.width / 640 : 2
        let minHeight = kind == "button" ? 14 * size.height / 360 : 2
        let w = max(minWidth, min(size.width * (kind == "button" ? 1 : 3), r.width + dx * signX))
        let h = max(minHeight, min(size.height * (kind == "button" ? 1 : 3), r.height + dy * signY))
        let x = (w - r.width) * signX / 2, y = (h - r.height) * signY / 2
        return referenceRect(CGRect(x: r.midX + x * cos(angle) - y * sin(angle) - w / 2,
                                    y: r.midY + x * sin(angle) + y * cos(angle) - h / 2,
                                    width: w, height: h), in: size)
    }
}
