// Host harness for scripts/test-game-menu.py, linked against the same crate as iOS.
use std::path::Path;
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[2]);
    let dst = Path::new(&args[3]);
    if args[1].starts_with("scene-") {
        use hzr_menu::Scene;
        hzr_menu::activate_for(root, "Alex", "26.3", args[1] == "scene-fabric");
        let Some(menu) = hzr_menu::active() else {
            println!("disabled");
            return;
        };
        let scene = match args[3].as_str() {
            "worlds" => Scene::Worlds,
            "servers" => Scene::Multiplayer,
            "settings" => Scene::Options,
            "realms" => Scene::Realms,
            "title" => Scene::Title,
            _ => panic!("unknown scene"),
        };
        // Probe availability via the real menu whitelist. GPU decoding is
        // covered separately in gfx::panorama::custom::tests.
        for layer in menu.backgrounds(scene) {
            if let Some(faces) = layer.faces {
                if faces.iter().all(|p| menu.background_bytes(p).is_some()) {
                    println!("cube {}", faces.join(" "));
                    return;
                }
            }
            if menu.background_bytes(&layer.image).is_some() {
                let mode = if layer.panorama { "panorama" } else if layer.tile { "tile" } else { "image" };
                println!("{mode} {}", layer.image);
                return;
            }
        }
        println!("default");
    } else if args[1] == "check" {
        hzr_menu::activate(root, "Alex", "1.21.1");
        let menu = hzr_menu::active().unwrap();
        assert_eq!(menu.text("%playername% %mcversion%"), "Alex 1.21.1");
        let base = [10., 20., 100., 20.];
        let pause = &menu.layout.pause;
        let area = [25., 0., 25., 12.];
        assert_eq!(
            pause.button("options", 500., 300., base, area),
            Some([25., 36., 140., 28.])
        );
        assert_eq!(
            pause.button("back-to-game", 500., 300., base, area),
            Some(base)
        );
        assert_eq!(
            pause.button("disconnect", 500., 300., base, area),
            Some(base)
        );
        assert!(pause.buttons.get("statistics").is_none());
        let title = &menu.layout.title;
        assert!(title.hidden("logo"));
        assert_eq!(title.buttons["multiplayer"].style.label, "多人游戏");
        assert_eq!(
            title.buttons["multiplayer"].style.artwork(false, false),
            "assets/button.png"
        );
        assert_eq!(
            title.buttons["multiplayer"].style.artwork(true, false),
            "assets/hover.png"
        );
        assert_eq!(
            title.buttons["multiplayer"].style.artwork(true, true),
            "assets/down.png"
        );
        hzr_menu::activate(dst, "Alex", "26.3");
        assert!(hzr_menu::active().is_none());
        // A return to the launcher ends the session even when winit remains
        // alive. An old button press must not fire in the next instance.
        use hzr_menu::{PRESSED, surface};
        use std::sync::atomic::Ordering;
        hzr_menu::activate(root, "Alex", "26.3");
        surface::begin(1);
        surface::allow("multiplayer");
        surface::end();
        PRESSED.store(true, Ordering::Relaxed);
        assert!(surface::submit("multiplayer", ""));
        hzr_menu::activate(Path::new(""), "", "");
        assert!(hzr_menu::active().is_none());
        assert_eq!(surface::visible(), 0);
        assert!(!PRESSED.load(Ordering::Relaxed));
        hzr_menu::activate_for(root, "Sam", "1.21.1", true);
        assert_eq!(hzr_menu::active().unwrap().player, "Sam");
        surface::begin(1);
        surface::allow("multiplayer");
        surface::end();
        assert!(surface::take().is_none());
    } else {
        println!("{}", hzr_menu::request(&args[1], root, dst));
    }
}
