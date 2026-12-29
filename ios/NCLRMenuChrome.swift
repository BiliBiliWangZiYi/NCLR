import SwiftUI

enum StudioTheme {
    static let background = Color(red: 0.091, green: 0.092, blue: 0.102)
    static let accent = Color(red: 0.36, green: 0.69, blue: 1)
    static let secondary = Color(white: 0.73)
    static let control = Color.white.opacity(0.075)
}

private struct StudioGlass: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) var solid
    let radius: CGFloat
    let interactive: Bool
    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        let panel = Color(red: 0.144, green: 0.144, blue: 0.16)
        if solid {
            content.background(panel, in: shape)
                .overlay(shape.strokeBorder(.white.opacity(0.14), lineWidth: 0.8).allowsHitTesting(false))
        } else if #available(iOS 26.0, *) {
            // The system supplies the refraction, edge lighting and touch response.
            content.glassEffect(.regular.interactive(interactive), in: shape)
        } else {
            content.background {
                shape.fill(.ultraThinMaterial)
                    .overlay(shape.fill(panel.opacity(0.68)))
                    .overlay(shape.strokeBorder(
                        LinearGradient(colors: [.white.opacity(0.22), .white.opacity(0.052), .white.opacity(0.105)],
                                       startPoint: .top, endPoint: .bottom), lineWidth: 0.8))
                    .shadow(color: .black.opacity(0.25), radius: 10, y: 4)
            }
        }
    }
}
extension View {
    func studioGlass(_ radius: CGFloat = 26, interactive: Bool = true) -> some View {
        modifier(StudioGlass(radius: radius, interactive: interactive))
    }
    func studioField() -> some View {
        textFieldStyle(.plain).padding(.horizontal, 11).frame(minHeight: 39)
            .background(StudioTheme.control, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
    }
}

struct StudioIcon: View {
    let icon: String
    let title: String
    var active = false
    var destructive = false
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled
    init(_ icon: String, _ title: String, active: Bool = false, destructive: Bool = false,
         action: @escaping () -> Void) {
        self.icon = icon
        self.title = title
        self.active = active
        self.destructive = destructive
        self.action = action
    }
    var body: some View {
        Button(action: action) {
            Group {
                if icon == "textformat" { Text("T").font(.system(size: 20, weight: .semibold, design: .serif)) }
                else { Image(systemName: icon).font(.system(size: 18, weight: .medium)) }
            }
                .foregroundColor(active ? StudioTheme.accent : destructive ? Color.red : Color.white.opacity(0.93))
                .frame(width: 42, height: 42)
                .background(active ? StudioTheme.accent.opacity(0.18) : Color.clear, in: Circle())
                .frame(width: 44, height: 44).contentShape(Rectangle())
        }
        .buttonStyle(.plain).opacity(enabled ? 1 : 0.38).accessibilityLabel(title).help(title)
        .accessibilityAddTraits(active ? [.isSelected] : [])
    }
}

struct StudioProfiles: View {
    let profile: MenuProfile
    var detailed = false
    var action: (MenuProfile) -> Void
    var body: some View {
        HStack(spacing: 0) {
            ForEach(MenuProfile.allCases) { next in
                Button { action(next) } label: {
                    Text(detailed ? next.title : next.name).font(.system(size: 14, weight: .semibold))
                        .lineLimit(1).minimumScaleFactor(0.8)
                        .foregroundColor(profile == next ? StudioTheme.accent : .white.opacity(0.84))
                        .frame(width: detailed ? 114 : 68, height: 36)
                        .background(profile == next ? StudioTheme.accent.opacity(0.17) : .clear, in: Capsule())
                        .frame(height: 44).contentShape(Rectangle())
                }.buttonStyle(.plain).accessibilityLabel(next.title)
                    .accessibilityAddTraits(profile == next ? [.isSelected] : [])
                    .accessibilityIdentifier("nclr.menu.layout." + next.rawValue)
            }
        }.padding(.horizontal, 4).padding(.vertical, 2).studioGlass()
    }
}

struct StudioAdd: View {
    let backgroundOnly: Bool
    let add: (String) -> Void
    var body: some View {
        Menu {
            if !backgroundOnly {
                ForEach(["button", "server", "text", "image"], id: \.self) { kind in
                    Button { add(kind) } label: { Label(name(kind), systemImage: studioSymbol(kind)) }
                }
                Divider()
            }
            ForEach(backgroundOnly ? ["background", "panorama"] : ["background", "video", "panorama", "music", "particles", "player", "entity"], id: \.self) { kind in
                Button { add(kind) } label: { Label(name(kind), systemImage: studioSymbol(kind)) }
            }
        } label: {
            Image(systemName: "plus").font(.system(size: 20, weight: .medium))
                .foregroundColor(.white).frame(width: 44, height: 44).contentShape(Rectangle())
        }.accessibilityLabel("添加图层").accessibilityIdentifier("nclr.menu.studio.add")
    }
    private func name(_ kind: String) -> String {
        ["image": "图片或标志", "server": "服务器入口", "video": "视频背景", "background": "图片背景",
         "player": "玩家皮肤", "music": "背景音乐", "panorama": "全景背景"][kind] ?? MenuDocument.kinds[kind] ?? kind
    }
}

func studioSymbol(_ kind: String) -> String {
    ["background": "photo.on.rectangle", "image": "photo", "button": "rectangle.and.hand.point.up.left",
     "text": "textformat", "video": "video", "panorama": "pano", "music": "music.note", "player": "person",
     "entity": "cube", "particles": "sparkles", "server": "network"][kind] ?? "square"
}

struct StudioLayout {
    let size: CGSize
    let dock: Bool
    var portrait: Bool { size.width < 540 && size.height > size.width }
    var large: Bool { size.width >= 890 && size.height >= 570 }
    var gap: CGFloat { large ? 16 : 7 }
    var head: CGFloat { gap + (large ? 54 : 48) + (portrait ? 56 : 0) }
    var top: CGFloat { head + gap }
    var panelWidth: CGFloat {
        if portrait { return max(1, size.width - gap * 2) }
        return min(342, max(248, size.width * (large ? 0.275 : 0.346)))
    }
    var panelHeight: CGFloat {
        if portrait { return max(120, min(size.height * 0.42, size.height - top - 182)) }
        return max(100, size.height - top - gap)
    }
    var panelRect: CGRect {
        CGRect(x: size.width - gap - panelWidth, y: size.height - gap - panelHeight,
               width: panelWidth, height: panelHeight)
    }
    var railCount: Int {
        let bottom = portrait && dock ? panelRect.minY - gap : size.height - gap
        return min(9, max(3, Int((bottom - top - 10) / 44)))
    }
    var railHeight: CGFloat { CGFloat(railCount * 44 + 10) }
    var floatsFooter: Bool { !portrait && size.height < 505 }
    var footerY: CGFloat {
        (portrait && dock ? panelRect.minY : size.height) - gap - 24
    }
    var area: CGRect {
        let left = 52 + gap * 2
        let right = (portrait || !dock ? size.width : panelRect.minX) - gap
        let bottom = floatsFooter ? size.height - gap : footerY - 24 - gap
        return CGRect(x: left, y: top, width: max(1, right - left), height: max(1, bottom - top))
    }
}
