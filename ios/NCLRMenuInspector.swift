import SwiftUI

enum StudioTab: String, CaseIterable {
    case properties = "属性", media = "素材", motion = "动效", layers = "图层", page = "页面"
}

struct StudioInspector: View {
    @ObservedObject var work: MenuWorkspace
    @Binding var tab: StudioTab
    let stacked: Bool
    let add: (String) -> Void
    let pick: (String, Bool) -> Void
    @State private var varName = ""
    @State private var varValue = ""
    private var selected: MenuNode? { work.node }
    private var tabs: [StudioTab] {
        let all: [StudioTab] = stacked && tab != .layers ? [.properties, .media, .motion, .page] : StudioTab.allCases
        return work.page.backdrop == nil ? all : all.filter { $0 != .motion }
    }
    private var showLayers: Bool { tab == .layers || (!stacked && selected == nil && tab != .page) }

    var body: some View {
        GeometryReader { g in
            VStack(spacing: 12) {
                VStack(spacing: 0) {
                    HStack(spacing: 0) {
                        ForEach(tabs, id: \.self) { item in
                            let current = (showLayers ? StudioTab.layers : tab) == item
                            Button {
                                if selected == nil && item != .page && item != .layers {
                                    if let n = work.page.items.last(where: { !$0.locked && !$0.hidden }) {
                                        work.selection = n.id
                                    }
                                }
                                tab = item
                            } label: {
                                Text(item.rawValue).font(.system(size: 14, weight: .semibold))
                                    .lineLimit(1).minimumScaleFactor(0.8)
                                    .foregroundColor(current ? StudioTheme.accent : Color.white.opacity(0.8))
                                    .frame(maxWidth: .infinity).frame(height: 34)
                                    .background(current ? StudioTheme.accent.opacity(0.16) : .clear, in: Capsule())
                                    .frame(height: 44).contentShape(Rectangle())
                            }.buttonStyle(.plain).accessibilityAddTraits(current ? [.isSelected] : [])
                        }
                    }.padding(.horizontal, 7).padding(.top, 4)
                    Divider().padding(.horizontal, 14)
                    if showLayers {
                        layers
                    } else {
                        ScrollView {
                            VStack(alignment: .leading, spacing: 12) {
                                if tab == .page || selected == nil {
                                    pageSettings
                                } else if let node = selected {
                                    nodeHeader(node)
                                    if node.locked {
                                        hint("图层已锁定。点上方的锁可以继续编辑。")
                                    } else {
                                        switch tab {
                                        case .properties: properties(node)
                                        case .media: media(node)
                                        case .motion: effects(node)
                                        default: EmptyView()
                                        }
                                    }
                                }
                            }.padding(.horizontal, 14).padding(.top, 4).padding(.bottom, 20)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }.id("\(work.profile.rawValue)/\(work.pageID)/\(work.selection ?? "")/\(tab.rawValue)")
                    }
                }.frame(maxHeight: .infinity)
                    .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous)).studioGlass(24, interactive: false)
                if stacked && !showLayers {
                    layers.frame(height: max(168, min(320, g.size.height * 0.36)))
                        .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous)).studioGlass(24, interactive: false)
                }
            }.font(.system(size: 14)).frame(width: g.size.width, height: g.size.height)
        }
        .onChange(of: work.pageID) { _ in
            if work.page.backdrop != nil && tab == .motion { tab = .layers }
        }
        .onChange(of: work.profile) { _ in varName = ""; varValue = "" }
    }

    private var layers: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                Text("图层").font(.system(size: 15, weight: .semibold)).padding(.leading, 10)
                Text(" · \(work.page.items.count)").foregroundColor(StudioTheme.secondary).monospacedDigit()
                Spacer(minLength: 0)
                let i = work.page.items.firstIndex { $0.id == work.selection }
                StudioIcon("chevron.down", "下移图层") { work.reorder(-1) }
                    .disabled((i ?? 0) < 1 || selected?.locked != false)
                StudioIcon("chevron.up", "上移图层") { work.reorder(1) }
                    .disabled(i == nil || i == work.page.items.count - 1 || selected?.locked != false)
                StudioAdd(backgroundOnly: work.page.backdrop != nil, add: add)
            }.padding(.horizontal, 5).padding(.top, 2)
            Divider().padding(.horizontal, 14)
            ScrollViewReader { reader in
                ScrollView {
                    LazyVStack(spacing: 2) {
                        if work.page.backdrop != nil {
                            hint("游戏绘制列表和按钮。使用最上方可见的静态背景，留空时沿用主界面背景。").padding(10)
                        }
                        if work.page.items.isEmpty { hint("用上方的加号添加图层。").padding() }
                        ForEach(work.page.items.reversed()) { item in
                            layerRow(item).id(item.id)
                        }
                    }.padding(.horizontal, 7).padding(.top, 5).padding(.bottom, 10)
                }.onChange(of: work.selection) { id in
                    if let id { reader.scrollTo(id, anchor: .center) }
                }
            }
        }.frame(maxHeight: .infinity)
    }
    private func layerRow(_ item: MenuNode) -> some View {
        let current = item.id == work.selection
        return HStack(spacing: 0) {
            Button {
                work.selection = item.id
                if showLayers { tab = .properties }
            } label: {
                HStack(spacing: 9) {
                    Image(systemName: studioSymbol(item.kind)).frame(width: 21)
                    Text(item.layerName).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 0)
                }.padding(.leading, 10).frame(minHeight: 44).contentShape(Rectangle())
                    .foregroundColor(current ? StudioTheme.accent : .white.opacity(item.hidden ? 0.5 : 0.92))
            }.buttonStyle(.plain).accessibilityAddTraits(current ? [.isSelected] : [])
            layerFlag(item, "locked")
            layerFlag(item, "hidden")
        }.background(current ? StudioTheme.accent.opacity(0.15) : .clear, in: RoundedRectangle(cornerRadius: 12))
    }
    private func layerFlag(_ node: MenuNode, _ key: String) -> some View {
        let lock = key == "locked"
        let icon = lock ? (node.locked ? "lock.fill" : "lock.open") : (node.hidden ? "eye.slash" : "eye")
        let title = lock ? (node.locked ? "解锁" : "锁定") : (node.hidden ? "显示" : "隐藏")
        return Button { work.setFlag(key, id: node.id) } label: {
            Image(systemName: icon).font(.system(size: 15))
                .foregroundColor(node[key] == "1" ? StudioTheme.accent : .white.opacity(0.72))
                .frame(width: 44, height: 44).contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityLabel(title + " " + node.layerName)
    }
    private func nodeHeader(_ node: MenuNode) -> some View {
        HStack(spacing: 0) {
            Image(systemName: studioSymbol(node.kind)).foregroundColor(StudioTheme.accent).padding(.trailing, 6)
            Text(node.layerName).font(.system(size: 14, weight: .semibold)).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 0)
            layerFlag(node, "locked")
            StudioIcon("plus.square.on.square", "复制图层", action: work.clone)
        }
    }
    private func hint(_ text: String) -> some View {
        Text(text).font(.system(size: 12)).foregroundColor(StudioTheme.secondary)
            .fixedSize(horizontal: false, vertical: true).lineSpacing(3)
    }
    private func section<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.system(size: 13, weight: .semibold)).foregroundColor(StudioTheme.secondary)
            content()
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
    private func property(_ name: String, default fallback: String = "") -> Binding<String> {
        let target = work.target
        return Binding(get: { work.node?.props[name] ?? fallback }, set: { value in
            guard work.target == target else { return }
            work.modify(name == "action" ? nil : name) { n in
                if name == "action" && n[name] != value { n["target"] = "" }
                n[name] = value
            }
        })
    }
    private func number(_ label: String, _ key: String, _ fallback: CGFloat, _ range: ClosedRange<CGFloat>,
                        _ step: CGFloat = 1) -> some View {
        let field = property(key)
        let value = Binding<CGFloat>(get: { work.node?.number(key, fallback, range) ?? fallback },
                                     set: { field.wrappedValue = String(Double($0)) })
        return HStack(spacing: 7) {
            Text(label).fixedSize()
            Slider(value: value, in: range, step: step, onEditingChanged: { if !$0 { work.endGroup() } })
            Text(String(format: step >= 1 ? "%.0f" : "%.2f", Double(value.wrappedValue)))
                .font(.system(size: 13).monospacedDigit()).frame(minWidth: 39, minHeight: 28)
                .background(StudioTheme.control, in: RoundedRectangle(cornerRadius: 8))
        }.frame(minHeight: 36)
    }
    private func color(_ key: String) -> Binding<Color> {
        let field = property(key)
        return Binding(get: { Color(uiColor: .menu(field.wrappedValue)) }, set: { new in
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            if UIColor(new).getRed(&r, green: &g, blue: &b, alpha: &a) {
                field.wrappedValue = String(format: "%02X%02X%02X",
                    Int(min(1, max(0, r)) * 255), Int(min(1, max(0, g)) * 255), Int(min(1, max(0, b)) * 255))
            }
        })
    }
    private func coordinate(_ n: MenuNode, _ i: Int) -> some View {
        let key = ["X", "Y", "宽", "高"][i]
        let target = work.target
        let value = Binding<Double>(get: { Double(work.node?.rect[i] ?? n.rect[i]) }, set: { next in
            guard work.target == target, next.isFinite else { return }
            let minSize: CGFloat = n.kind == "button" ? (i == 2 ? 16 : 14) : 1
            work.modify("coord\(i)") { item in
                if i >= 2 && item.kind == "image" { item["scaling"] = item.scalesWithCanvas ? "canvas" : "uniform" }
                item.rect[i] = min(8192, max(i < 2 ? -8192 : minSize, CGFloat(next)))
            }
        })
        return HStack(spacing: 3) {
            Text(key).font(.system(size: 12, weight: .medium)).foregroundColor(StudioTheme.secondary)
            TextField(key, value: value, format: .number.precision(.fractionLength(0...2)).grouping(.never))
                .keyboardType(.numbersAndPunctuation).multilineTextAlignment(.trailing)
                .font(.system(size: 14).monospacedDigit()).textFieldStyle(.plain)
                .accessibilityLabel(["横向位置", "纵向位置", "宽度", "高度"][i])
        }.padding(.horizontal, 10).frame(minHeight: 42)
            .background(StudioTheme.control, in: RoundedRectangle(cornerRadius: 11))
    }
    @ViewBuilder private func properties(_ n: MenuNode) -> some View {
        if n.resizable {
            section("位置与大小") {
                HStack { coordinate(n, 0); coordinate(n, 1) }
                HStack { coordinate(n, 2); coordinate(n, 3) }
                HStack(spacing: 0) {
                    StudioIcon("align.horizontal.center", "水平居中") {
                        work.modify { $0.rect[0] = (640 - $0.rect[2]) / 2 }
                    }
                    StudioIcon("align.vertical.center", "垂直居中") {
                        work.modify { $0.rect[1] = (360 - $0.rect[3]) / 2 }
                    }
                    Spacer(minLength: 0)
                    StudioIcon("arrow.counterclockwise", "逆时针旋转 90 度") {
                        work.modify { $0["rotation"] = String(Int($0.number("rotation", 0, -360...360) - 90) % 360) }
                    }
                    StudioIcon("trash", "删除图层", destructive: true, action: work.delete)
                }
            }
        }
        if n.kind == "button" { actions(n) }
        if ["text", "button"].contains(n.kind) { typography(n) }
        if n.kind != "music" { number("不透明度", "opacity", 1, 0...1, 0.01) }
        section("图层名称") { TextField("自动命名", text: property("name")).studioField() }
        if work.page.backdrop == nil {
            section("显示条件") {
                TextField("例如 loader=fabric", text: property("condition")).studioField()
                    .textInputAutocapitalization(.never).disableAutocorrection(true)
                hint("留空始终显示。可用 device=ipad、screen=pause 或变量条件，用 && 连接多个条件。")
            }
        } else if !n["condition"].isEmpty {
            Button("清除显示条件以用作页面背景") { work.modify { $0["condition"] = "" } }
        }
        if !n.resizable {
            Button("删除图层", role: .destructive, action: work.delete).frame(minHeight: 44)
        }
    }
    private func actions(_ n: MenuNode) -> some View {
        let mask = work.profile.previewMask(work.screen)
        let options = (MenuDocument.actions + ["page", "back", "server", "link", "toggle", "set", "native"])
            .filter { work.profile.supports($0) && (!["title", "pause"].contains(work.pageID) ||
                MenuDocument.allowed($0, surface: mask)) }
        return section("点击动作") {
            Menu {
                ForEach(options, id: \.self) { action in
                    Button(MenuDocument.labels[action] ?? action) { property("action").wrappedValue = action }
                }
            } label: {
                HStack {
                    Text(MenuDocument.labels[n["action"]] ?? "选择动作")
                    Spacer()
                    Image(systemName: "chevron.up.chevron.down").font(.caption)
                }.foregroundColor(StudioTheme.accent).studioField()
            }
            if n["action"] == "page" {
                Menu {
                    ForEach(work.document.pages.filter { $0.id != work.pageID && $0.backdrop == nil }) { p in
                        Button(p.title) { property("target").wrappedValue = p.id }
                    }
                } label: {
                    Label(work.document.page(n["target"])?.title ?? "选择目标页面", systemImage: "doc")
                        .foregroundColor(StudioTheme.accent).frame(minHeight: 40)
                }
            } else if ["server", "link", "toggle", "set"].contains(n["action"]) {
                TextField(["server": "play.example.org:25565", "link": "https://example.org", "toggle": "变量名",
                           "set": "变量名=新值"][n["action"]] ?? "目标", text: property("target"))
                    .studioField().textInputAutocapitalization(.never).disableAutocorrection(true)
                if ["server", "link"].contains(n["action"]) { hint("游戏中点击后需要确认。") }
            }
            if !MenuDocument.allowed(n["action"], surface: mask) {
                hint("当前预览界面没有这个动作，按钮已隐藏。")
            }
        }
    }
    private func typography(_ n: MenuNode) -> some View {
        section("文字") {
            TextField(n.kind == "button" ? "默认按钮文字" : "文字内容", text: property("text")).studioField()
            if n.kind == "button" && !n["image"].isEmpty {
                Toggle("只显示贴图", isOn: Binding(get: { n["hideLabel"] == "1" }, set: { flag in
                    work.modify { $0["hideLabel"] = flag ? "1" : "" }
                }))
            }
            ColorPicker("字体颜色", selection: color("color"), supportsOpacity: false)
            number("字号", "size", n.kind == "text" ? 16 : 12, 6...96)
            Menu {
                ForEach(["playername", "mcversion", "loader", "time", "date", "seconds", "device", "page",
                         "guiwidth", "guiheight"] + work.document.variables.keys.sorted().map { "var:" + $0 }, id: \.self) { key in
                    Button("%" + key + "%") { property("text").wrappedValue += "%" + key + "%" }
                }
            } label: {
                Label("插入动态文字", systemImage: "plus.circle").foregroundColor(StudioTheme.accent).frame(minHeight: 40)
            }
        }
    }
    @ViewBuilder private func media(_ n: MenuNode) -> some View {
        if n.kind == "particles" {
            section("装饰粒子") {
                Picker("样式", selection: property("effect", default: "fireflies")) {
                    Text("萤火虫").tag("fireflies")
                    Text("飘雪").tag("snow")
                }.pickerStyle(.segmented)
                ColorPicker("颜色", selection: color("particleColor"), supportsOpacity: false)
                number("数量", "density", 10, 1...50)
            }
        } else if n.kind == "text" {
            typography(n)
        } else {
            if n.kind == "button" {
                section("贴图预览") {
                    Picker("显示状态", selection: $work.artwork) {
                        Text("常态").tag("image")
                        Text("悬停").tag("hover")
                        Text("按下").tag("pressed")
                    }.pickerStyle(.segmented)
                    asset(["image": "常态贴图", "hover": "悬停贴图", "pressed": "按下贴图"][work.artwork] ?? "图片",
                          key: work.artwork, node: n)
                }
            } else {
                section("本地素材") {
                    if n.kind == "entity" {
                        Picker("实体", selection: property("entity", default: "pig")) {
                            Text("猪").tag("pig")
                            Text("羊").tag("sheep")
                            Text("牛").tag("cow")
                            Text("僵尸").tag("zombie")
                        }.pickerStyle(.segmented)
                    }
                    asset(["player": "皮肤", "entity": "纹理", "music": "背景音乐", "video": "视频", "panorama": n.frames.count == 6 ? "备用全景图" : "单张全景图"][n.kind] ?? "图片",
                          key: "image", node: n)
                    if n.representsPlayer && !n["image"].isEmpty {
                        Picker("手臂", selection: property("model", default: "classic")) {
                            Text("标准").tag("classic")
                            Text("纤细").tag("slim")
                        }.pickerStyle(.segmented)
                    }
                }
            }
            if ["button", "image", "background"].contains(n.kind) {
                texture(n)
            }
            if n.kind == "button" { asset("点击音效", key: "sound", node: n) }
            if n.kind == "music" || !n["sound"].isEmpty { number("音量", "volume", 0.5, 0...1, 0.05) }
            if n.kind == "panorama" || (work.page.backdrop == nil && ["background", "image"].contains(n.kind)) {
                asset(n.kind == "panorama" ? "六面全景" : "序列帧", key: "frames", node: n)
                if n.kind != "panorama" && !n.frames.isEmpty { number("每秒帧数", "fps", 12, 1...30) }
            }
            switch n.kind {
            case "panorama": hint("按右、左、上、下、前、后的文件名顺序选择 6 张等大的方图。六面优先，缺失时使用单张等距柱状全景图。")
            case "player": hint("留空时使用当前账号的本地皮肤。")
            case "video": hint("支持 MP4、MOV 和 M4V，最大 96 MB。视频静音循环，可另加背景音乐。")
            case "music": hint("支持 MP3、M4A、WAV、AAC 和 Ogg Vorbis。每页播放首个满足条件的可见音轨。")
            case "button": hint("未设置按下贴图时，优先使用悬停贴图。预览状态只用于编辑。")
            default: hint(work.page.backdrop == nil ? "支持 PNG、JPEG、GIF 和 APNG。序列帧按文件名排序。" : "使用 PNG 或 JPEG。原生页面保留游戏控件，背景按画面比例裁切或平铺。")
            }
        }
    }
    private func texture(_ n: MenuNode) -> some View {
        let mode = MenuTexture(n)
        let sliced = mode.x > 0 || mode.y > 0 || n["slice"] == "1"
        return section("贴图填充") {
            Picker("填充模式", selection: Binding(get: { mode.tiled }, set: { tiled in
                work.modify { $0["tile"] = tiled ? "1" : "" }
            })) {
                Text("平铺").tag(true)
                Text(n.kind == "background" && !sliced ? "裁切填充" : "拉伸").tag(false)
            }.pickerStyle(.segmented).accessibilityIdentifier("nclr.menu.texture.tile")
            if work.page.backdrop == nil {
                Toggle("九宫格切片", isOn: Binding(get: { sliced }, set: { flag in
                    work.modify { node in
                        node["border"] = ""
                        node["slice"] = flag ? "1" : ""
                        node["borderX"] = flag ? "5" : ""
                        node["borderY"] = flag ? "5" : ""
                        if flag { node["tile"] = "1" }
                    }
                })).accessibilityIdentifier("nclr.menu.texture.slice")
                if sliced {
                    number("左右", "borderX", CGFloat(mode.x), 0...max(48, CGFloat(mode.x)))
                    number("上下", "borderY", CGFloat(mode.y), 0...max(48, CGFloat(mode.y)))
                    hint(mode.tiled ? "以原图像素计。四角固定，边缘与中心重复平铺。" : "以原图像素计。四角固定，边缘与中心拉伸。")
                }
            }
        }
    }
    private func asset(_ label: String, key: String, node: MenuNode) -> some View {
        let audio = key == "sound" || node.kind == "music"
        let loaded = key == "frames" ? !node.frames.isEmpty : !node[key].isEmpty
        let description = key == "frames" ? "\(node.frames.count) 张" : (node[key] as NSString).lastPathComponent
        let existing = work.reusableAssets(for: key, node: node)
        return Menu {
            if !existing.isEmpty {
                Menu("复用菜单素材") {
                    ForEach(existing, id: \.self) { path in
                        Button { work.setAsset(key, paths: [path]) } label: {
                            let name = String(path.dropFirst("assets/".count))
                            if path == node[key] { Label(name, systemImage: "checkmark") } else { Text(name) }
                        }
                    }
                }
            }
            if !audio && key != "frames" { Button("从相册选择") { pick(key, true) } }
            Button("从文件选择") { pick(key, false) }
            if loaded {
                Button("移除", role: .destructive) {
                    work.modify { item in if key == "frames" { item.frames = [] } else { item[key] = "" } }
                }
            }
        } label: {
            HStack(spacing: 5) {
                Text(label).foregroundColor(.white).fixedSize()
                Spacer(minLength: 0)
                Text(loaded ? description : "选择").lineLimit(1).truncationMode(.middle)
                Image(systemName: loaded ? "ellipsis.circle" : "plus.circle")
            }.foregroundColor(StudioTheme.accent).frame(minHeight: 44).contentShape(Rectangle())
        }
    }
    @ViewBuilder private func effects(_ n: MenuNode) -> some View {
        if n.kind == "music" {
            number("音量", "volume", 0.5, 0...1, 0.05)
        } else {
            section("动效") {
                Picker("动效", selection: property("motion")) {
                    Text("无").tag("")
                    Text("轻移").tag("slide")
                    Text("浮动").tag("float")
                    Text("呼吸").tag("pulse")
                    if n.kind == "button" { Text("按压").tag("scale") }
                }.pickerStyle(.segmented)
                number("不透明度", "opacity", 1, 0...1, 0.01)
                number("淡入", "fade", 0, 0...8, 0.05)
                number("淡出", "fadeOut", 0, 0...3, 0.05)
                number("延迟", "delay", 0, 0...30, 0.1)
            }
            section("视差与旋转") {
                number("水平视差", "px", 0, -120...120)
                number("垂直视差", "py", 0, -120...120)
                if !n.full { number("旋转", "rotation", 0, -360...360) }
            }
            hint("点顶部播放按钮，在交互预览中查看动画与视差。")
        }
    }
    @ViewBuilder private var pageSettings: some View {
        section("菜单名称") {
            TextField("菜单名称", text: $work.name).studioField()
            HStack {
                Text(work.profile.title).foregroundColor(StudioTheme.accent)
                Spacer()
                Text(work.page.title).lineLimit(1).foregroundColor(StudioTheme.secondary)
            }
            if !["title", "pause"].contains(work.pageID) {
                TextField("页面标题", text: Binding(get: { work.page.name }, set: {
                    work.checkpoint("pageName")
                    work.page.name = $0
                })).studioField()
            }
            hint("两套布局独立保存，共用菜单名称和素材。完成后请保存实例。")
            if selected == nil {
                hint("点选并拖动图层，拖动四角调整大小。双指缩放画布，右上角可收起面板。")
            }
        }
        Divider()
        section("菜单变量") {
            ForEach(work.document.variables.keys.sorted(), id: \.self) { key in
                HStack(spacing: 4) {
                    Text(key).lineLimit(1).frame(maxWidth: 80, alignment: .leading)
                    TextField("初始值", text: Binding(get: { work.document.variables[key] ?? "" }, set: {
                        work.checkpoint("var/" + key)
                        work.document.variables[key] = $0
                    })).studioField()
                    StudioIcon("minus.circle", "移除变量 " + key, destructive: true) {
                        work.checkpoint()
                        work.document.variables[key] = nil
                    }
                }
            }
            HStack {
                TextField("变量名", text: $varName).textInputAutocapitalization(.never).disableAutocorrection(true).studioField()
                TextField("初始值", text: $varValue).studioField()
            }
            Button {
                work.checkpoint()
                work.document.variables[varName] = varValue
                varName = ""
                varValue = ""
            } label: {
                Label("添加变量", systemImage: "plus.circle").foregroundColor(StudioTheme.accent).frame(minHeight: 40)
            }.disabled(varName.isEmpty || varName.utf8.count > 64 || varValue.utf8.count > 512 ||
                       work.document.variables[varName] != nil || work.document.variables.count >= 64)
            hint("用 %变量名% 显示值，按钮可修改变量。启动时恢复初始值。")
        }
    }
}
