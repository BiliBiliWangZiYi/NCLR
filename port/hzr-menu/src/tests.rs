use super::*;
use std::{fs, path::Path};
#[test]
fn wildwood() {
    let Some(src) = std::env::var_os("NCLR_TEST_FMP") else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("menu-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let a = dir.join("a");
    let info = request("import", Path::new(&src), &a);
    assert_eq!(info["state"]["name"], "Wildwood Title Screen", "{info}");
    let menu = Bundle::open(&a).unwrap();
    assert_eq!(menu.images().count(), 6);
    assert!(menu.layout.title.hidden("logo"));
    assert_eq!(menu.layout.title.buttons.len(), 7);
    assert_eq!(menu.layout.title.layers.len(), 4);
    let button = &menu.layout.title.buttons["multiplayer"].style;
    assert_eq!(button.border, [5, 5]);
    assert!(button.tile);
    for (document, count) in [(&menu.document, 5), (&menu.fabric_document, 3)] {
        let buttons: Vec<_> = document["pages"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["kind"] == "button")
            .collect();
        assert_eq!(buttons.len(), count);
        for b in buttons {
            assert_eq!(b["props"]["borderX"], "5");
            assert_eq!(b["props"]["borderY"], "5");
            assert_eq!(b["props"]["tile"], "1");
        }
    }
    assert_eq!(
        menu.layout.title.layers[1].bounds(640., 360., [0.; 4]),
        [-24., 0., 688., 360.]
    );
    let logo = menu
        .layout
        .title
        .layers
        .last()
        .unwrap()
        .bounds(640., 360., [0.; 4]);
    assert!((logo[2] - 260.).abs() < 0.01, "{logo:?}");
    assert!(
        menu.layout.title.buttons["multiplayer"]
            .style
            .hover
            .ends_with("button_hover.png")
    );
    let z = dir.join("out.nclrmenu");
    assert!(request("export", &a, &z)["error"].is_null());
    let b = dir.join("b");
    assert_eq!(request("import", &z, &b)["state"], info["state"]);
    let reopened = Bundle::open(&b).unwrap();
    assert_eq!(reopened.fabric_document, menu.fabric_document);
    assert_eq!(reopened.document, menu.document);
    assert!(b.join(studio::FILE).is_file() && b.join(studio::FABRIC_FILE).is_file());
    for file in info["files"].as_array().unwrap() {
        let f = file.as_str().unwrap();
        assert_eq!(fs::read(a.join(f)).unwrap(), fs::read(b.join(f)).unwrap())
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn texture_modes() {
    let source = "type = fancymenu_layout
layout-meta {
 identifier = title_screen
}

vanilla_button {
 instance_identifier = mc_titlescreen_multiplayer_button
 nine_slice_custom_background = true
 nine_slice_border_x = 8
 nine_slice_border_y = 3
 backgroundnormal = assets/button.png
}
vanilla_button {
 instance_identifier = mc_titlescreen_options_button
 nine_slice_custom_background = false
 nine_slice_border_x = 12
 nine_slice_border_y = 12
 backgroundnormal = assets/button.png
}
element {
 element_type = image
 source = assets/panel.png
 nine_slice_texture = true
 nine_slice_texture_border_x = 4
 nine_slice_texture_border_y = 7
}
element {
 element_type = image
 source = assets/repeat.png
 repeat_texture = true
 nine_slice_texture = true
}";
    let l = Layout::parse(std::iter::once(("a".into(), source.into()))).unwrap();
    assert!(l.live);
    let on = &l.title.buttons["multiplayer"].style;
    let off = &l.title.buttons["options"].style;
    assert!(on.tile && !off.tile);
    assert_eq!(on.border, [8, 3]);
    assert_eq!(off.border, [0, 0]);
    let panel = &l.title.layers[0].style;
    assert_eq!(panel.border, [4, 7]);
    assert!(!panel.tile);
    assert!(l.title.layers[1].style.tile);
    assert_eq!(l.title.layers[1].style.border, [0, 0]);
}

#[test]
fn background_selection_keeps_tiling_and_cubemap_faces() {
    let source = "type = fancymenu_layout
layout-meta {
 identifier = title_screen
}
menu_background {
 background_type = panorama
 panorama_path = assets/fallback.png
 panorama_images = assets/right.png;assets/left.png;assets/top.png;assets/bottom.png;assets/front.png;assets/back.png
 repeat_texture = true
}
";
    let layout = Layout::parse(std::iter::once(("title.txt".into(), source.into()))).unwrap();
    let background = Background::find(&studio::document(&layout), Scene::Title).unwrap();
    assert_eq!(background.image, "assets/fallback.png");
    assert_eq!(background.faces.unwrap()[0], "assets/right.png");
    assert!(background.panorama && !background.tile);
}

#[test]
fn studio_background_is_read_from_a_portable_document() {
    let dir = std::env::temp_dir().join(format!("menu-background-{}", std::process::id()));
    let customization = dir.join("customization");
    fs::create_dir_all(&customization).unwrap();
    fs::write(
        dir.join("menu.json"),
        r#"{"format":1,"enabled":true,"name":"Background"}"#,
    )
    .unwrap();
    fs::write(
        customization.join(studio::FILE.rsplit_once('/').unwrap().1),
        r#"{"version":1,"variables":{},"pages":[{"id":"title","name":"主界面","items":[{"id":"bg","kind":"background","rect":[0,0,640,360],"props":{"image":"assets/bg.png","tile":"1","opacity":"0.75","color":"123456"},"frames":[]}]}]}"#,
    )
    .unwrap();
    // The document parser is independent of decoding. The missing image marks
    // the bundle partial, while the safe background declaration remains usable.
    let menu = Bundle::open(&dir).unwrap();
    let background = menu.backgrounds(Scene::Title).next().unwrap();
    assert_eq!(background.image, "assets/bg.png");
    assert!(background.tile);
    assert_eq!(background.tint, [0x12, 0x34, 0x56, 0xBF]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn background_inheritance_uses_loader_and_never_pause() {
    use serde_json::json;
    let root = std::env::temp_dir().join(format!("menu-scenes-{}", std::process::id()));
    fs::create_dir_all(root.join("customization")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    let item = |image: &str| json!({"kind":"background","rect":[0,0,640,360],"props":{"image":image},"id":image,"frames":[]});
    for (file, title) in [
        (studio::FILE, "assets/native.jpg"),
        (studio::FABRIC_FILE, "assets/fabric.jpg"),
    ] {
        let mut hidden = item("assets/hide.jpg");
        hidden["props"]["hidden"] = json!("1");
        let mut conditional = item("assets/condition.jpg");
        conditional["props"]["condition"] = json!("night=true");
        let doc = json!({"version":1,"variables":{},"pages":[
            {"id":"title","name":"Title","items":[item(title)]},
            {"id":"pause","name":"Pause","items":[item("assets/pause.jpg")]},
            {"id":"options_screen","name":"Settings","items":[item("assets/bad.jpg"),hidden,conditional]},
            {"id":"join_multiplayer_screen","name":"MP","items":[
                {"id":"sky","kind":"panorama","rect":[0,0,640,360],"props":{},
                 "frames":["assets/r.png","assets/l.png","assets/u.png","assets/d.png","assets/f.png","assets/b.png"]}
            ]}
        ]});
        fs::write(root.join(file), doc.to_string()).unwrap();
        fs::write(root.join(title), b"placeholder").unwrap();
    }
    fs::write(root.join("assets/unlisted.jpg"), b"unexpected").unwrap();
    let mut m = Bundle::open(&root).unwrap();
    for (fabric, title) in [(false, "assets/native.jpg"), (true, "assets/fabric.jpg")] {
        m.fabric = fabric;
        assert_eq!(
            m.backgrounds(Scene::Options)
                .map(|b| b.image)
                .collect::<Vec<_>>(),
            ["assets/bad.jpg", title]
        );
        let sky = m.backgrounds(Scene::Multiplayer).next().unwrap();
        assert!(sky.image.is_empty() && sky.panorama);
        assert_eq!(sky.faces.unwrap()[5], "assets/b.png");
        for scene in [Scene::Worlds, Scene::Realms, Scene::Title] {
            assert_eq!(m.backgrounds(scene).next().unwrap().image, title);
        }
        assert!(m.background_bytes(title).is_some());
        assert!(m.background_bytes("assets/bad.jpg").is_none());
        assert!(m.background_bytes("assets/unlisted.jpg").is_none());
        assert!(m.background_bytes("assets/../menu.json").is_none());
    }
    fs::remove_dir_all(root).unwrap();
}
