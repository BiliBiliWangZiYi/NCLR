import CoreGraphics
import Foundation

@main
struct StudioTests {
    static func main() throws {
        let args = CommandLine.arguments
        if args.count == 3 {
            let input = try Data(contentsOf: URL(fileURLWithPath: args[1]))
            let doc = try JSONDecoder().decode(MenuDocument.self, from: input)
            try JSONEncoder().encode(doc).write(to: URL(fileURLWithPath: args[2]))
            return
        }
        var env = MenuEnvironment(
            values: ["playername": "Alex", "device": "ipad", "seconds": "35"],
            variables: ["color": "blue", "a": "%playername%"])
        precondition(env.expand("Hello %playername% %color%") == "Hello Alex blue")
        precondition(
            env.expand(#"{"placeholder":"playername"} {"placeholder":"variable","values":{"name":"color"}}"#)
                == "Alex blue")
        precondition(env.expand("%a%") == "%playername%")
        precondition(env.matches("device=ipad && seconds>=32"))
        precondition(!env.matches("unknown != bad"))
        env.assign("toggle", "fx")
        precondition(env.matches("fx"))
        env.assign("toggle", "fx")
        precondition(env.matches("!fx"))
        env.assign("set", "caption=%playername%")
        precondition(env.matches("caption=Alex"))
        env.assign("set", "playername=Test")
        precondition(env.value("playername") == "Alex")
        let mask: UInt64 = 1 | (4 << 1) | (4 << 3)
        precondition(MenuDocument.allowed("server", surface: mask))
        precondition(!MenuDocument.allowed("singleplayer", surface: mask))
        precondition(!MenuDocument.allowed("server", surface: 2 | (4 << 1)))
        precondition(!MenuDocument.allowed("runcommand", surface: UInt64.max))
        for target in [
            "javascript:alert(0)", "https://user@example.org", "file:///tmp/a", "nclr://test", "http://",
            "https://a.b\n", "x",
        ] {
            precondition(MenuDocument.destination("link", target) == nil)
        }
        precondition(MenuDocument.destination("link", "https://example.org/wiki?q=a") != nil)
        for target in ["../a", "host:0", "host:65536", "example.org/xx", "a\tb", "host:abc"] {
            precondition(MenuDocument.destination("server", target) == nil)
        }
        for target in ["localhost", "example.org:25565", "[::1]:25565"] {
            precondition(MenuDocument.destination("server", target) == target)
        }
        precondition(MenuBackdrop.available(.fabric) == [.options, .multiplayer])
        precondition(MenuBackdrop.available(.native).count == 4)
        let sky = MenuNode(kind: "panorama", frames: (0..<6).map { "assets/\($0).png" })
        let still = MenuNode(kind: "background", props: ["image": "assets/forest.jpg"])
        let themed = MenuDocument(pages: [MenuPage(id: "title", name: "Title", items: [sky])])
        var settings = MenuPage.standard(MenuBackdrop.options.id)
        precondition(settings.items.isEmpty && themed.previewPage(settings).items == [sky])
        settings.items = [still]
        precondition(themed.previewPage(settings).items == [still])
        settings.items[0]["hidden"] = "1"
        precondition(themed.previewPage(settings).items == [sky])
        precondition(themed.previewPage(.standard("pause")).items.first?.kind == "text")
        var layouts = MenuLayouts()
        let full = layouts.native.pages[0].items.filter { $0.kind == "button" }.map { $0["action"] }
        let multi = layouts.fabric.pages[0].items.filter { $0.kind == "button" }.map { $0["action"] }
        precondition(full == ["singleplayer", "multiplayer", "minecraft-realms", "options", "quit-game"])
        precondition(multi == ["multiplayer", "options", "quit-game"])
        precondition(MenuProfile.fabric.version(for: "fabric1.21.1") == "1.21.1")
        precondition(MenuProfile.native.version(for: "fabric1.21.1") == "26.3")
        for profile in MenuProfile.allCases {
            let title = profile.previewMask("title")
            let pause = profile.previewMask("pause")
            precondition(MenuDocument.allowed("server", surface: title))
            precondition(!MenuDocument.allowed("server", surface: pause))
            precondition(MenuDocument.allowed("back-to-game", surface: pause))
            precondition(!MenuDocument.allowed("back-to-game", surface: title))
            for key in ["singleplayer", "minecraft-realms", "world-options", "splitscreen-settings"] {
                let mask = ["singleplayer", "minecraft-realms"].contains(key) ? title : pause
                precondition(MenuDocument.allowed(key, surface: mask) == (profile == .native))
            }
            var sample = MenuEnvironment.menu(profile, version: "26.3", player: "Alex", variables: [:])
            sample.surface(title)
            precondition(sample.matches("multiplayer && screen=title && loader=" + profile.rawValue))
            precondition(sample.matches("singleplayer") == (profile == .native))
        }
        layouts[.fabric].variables["test"] = "join"
        layouts[.fabric].pages.append(.standard("pause", profile: .fabric))
        precondition(layouts[.native].variables.isEmpty && layouts[.native].page("pause") == nil)
        var edit = MenuEditing(layouts.fabric)
        edit.choose("pause")
        edit.value.selection = edit.value.document.pages[1].items.first?.id
        edit.checkpoint("slide")
        edit.value.document.variables["test"] = "123"
        edit.checkpoint("slide")
        edit.value.document.variables["test"] = "456"
        edit.choose("title")
        edit.undo()
        precondition(!edit.canUndo && edit.canRedo && edit.value.pageID == "pause" && edit.value.selection != nil)
        precondition(edit.value.document == layouts.fabric)
        edit.redo()
        precondition(edit.value.document.variables["test"] == "456" && edit.value.pageID == "title")
        edit.undo()
        edit.checkpoint()
        edit.value.document.variables["test"] = "replace"
        precondition(!edit.canRedo)
        let fit = MenuRatio.tablet.fit(CGRect(x: 10, y: 12, width: 1000, height: 600))
        precondition(fit.width == 800 && fit.height == 600)
        let anchor = CGPoint(x: fit.midX - 64, y: fit.midY + 51)
        let zoom = MenuViewport().adjusted(in: fit, zoom: 2, anchor: anchor)
        precondition(zoom.rect(in: fit).midX == fit.midX + 64 && zoom.rect(in: fit).midY == fit.midY - 51)
        for kind in ["text", "image", "button"] {
            for rotation in ["0", "45", "90", "-120"] {
                let node = MenuNode(kind: kind, rect: [140, 100, 120, 50], props: ["rotation": rotation])
                let canvas = CGRect(origin: .zero, size: fit.size)
                let bounds = node.frame(in: fit.size)
                let reference = node.referenceRect(bounds, in: fit.size)
                precondition(hypot(reference.minX - node.box.minX, reference.minY - node.box.minY) < 1e-9)
                precondition(hypot(reference.width - node.box.width, reference.height - node.box.height) < 1e-9)
                precondition(node.hit(CGPoint(x: bounds.midX, y: bounds.midY), in: canvas))
                for corner in 0..<4 {
                    var resized = node
                    resized.box = node.resizing(corner, by: CGPoint(x: 5, y: 7), in: fit.size)
                    let old = node.corners(canvas)[3 - corner]
                    let new = resized.corners(canvas)[3 - corner]
                    precondition(hypot(old.x - new.x, old.y - new.y) < 0.00001)
                }
            }
        }
        print("PASS separate Native/Fabric templates, loader masks, history, zoom anchor and rotated corner resizing")
        let original = MenuDocument(pages: [.standard("title"), .standard("pause"), .standard("extras")])
        let copy = try JSONDecoder().decode(MenuDocument.self, from: JSONEncoder().encode(original))
        precondition(copy == original && copy.validIDs)
        precondition(!MenuDocument(pages: [.standard("é"), .standard("e\u{301}")]).validIDs)
        let edge = MenuNode(kind: "button", rect: [0, 0, 80, 30])
        let safe = CGRect(x: 45, y: 0, width: 750, height: 360)
        precondition(safe.contains(edge.positioned(in: CGSize(width: 844, height: 390), safe: safe)))
        for size in [
            CGSize(width: 844, height: 390), CGSize(width: 1024, height: 768), CGSize(width: 640, height: 360),
        ] {
            for page in original.pages {
                let buttons = page.items.filter { $0.kind == "button" }.map { $0.frame(in: size) }
                for (i, b) in buttons.enumerated() {
                    precondition(CGRect(origin: .zero, size: size).contains(b))
                    precondition(!buttons.prefix(i).contains { $0.intersects(b) })
                }
            }
        }
        print(
            "PASS Swift editor schema, device layouts, variables, conditions, action guards and destination validation"
        )
    }
}
