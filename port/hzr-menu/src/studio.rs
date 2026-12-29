//! Portable menu document shared by the editor and the live iOS view.
//! Coordinates use a 640 x 360 reference canvas. Only listed local media
//! are allowed through the archive boundary.
use crate::{Bounds, Element, Layout, Screen, layout::field, resource};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

pub const FILE: &str = "customization/studio.json";
pub const FABRIC_FILE: &str = "customization/studio-fabric.json";
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
pub fn media(path: &str) -> bool {
    matches!(
        path.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "apng"
            | "mp4"
            | "mov"
            | "m4v"
            | "wav"
            | "m4a"
            | "mp3"
            | "ogg"
            | "aac"
    )
}
fn base(key: &str, pause: bool) -> Bounds {
    if pause {
        return match key {
            "back-to-game" => [218., 78., 204., 24.],
            "advancements" => [218., 108., 100., 24.],
            "statistics" => [322., 108., 100., 24.],
            "options" => [218., 138., 204., 24.],
            _ => [218., 168., 204., 24.],
        };
    }
    match key {
        "singleplayer" => [220., 138., 200., 20.],
        "multiplayer" => [220., 162., 200., 20.],
        "minecraft-realms" => [220., 186., 200., 20.],
        "mods" => [220., 210., 200., 20.],
        "friends" => [286., 234., 20., 20.],
        "language" => [310., 234., 20., 20.],
        "accessibility-settings" => [334., 234., 20., 20.],
        "options" => [220., 258., 98., 20.],
        "quit-game" => [322., 258., 98., 20.],
        _ => [0., 0., 100., 32.],
    }
}
fn item(e: &Element, action: &str, pause: bool) -> Value {
    let get = |keys: &[&str]| field(&e.fields, keys);
    let s = &e.style;
    let mut rect = e.bounds(640., 360., base(action, pause));
    let kind = match e.kind.as_str() {
        "menu_background" => "background",
        "vanilla_button" => "button",
        k => k,
    };
    if matches!(kind, "particles" | "panorama" | "video") {
        rect = [0., 0., 640., 360.]
    }
    let mut props = std::collections::BTreeMap::<&str, String>::new();
    let frames = get(&["frames", "panorama_images"])
        .split(';')
        .filter_map(resource)
        .collect::<Vec<_>>();
    let [r, g, b, a] = s.tint;
    props.insert("color", format!("{r:02X}{g:02X}{b:02X}"));
    props.insert("opacity", (a as f32 / 255.).to_string());
    if get(&["parallax", "enable_parallax"]) == "true" {
        let sign = if get(&["invert_parallax"]) == "true" {
            -1.
        } else {
            1.
        };
        for (name, k) in [
            ("px", "parallax_intensity_x"),
            ("py", "parallax_intensity_y"),
        ] {
            let v = get(&[k]).parse::<f32>().unwrap_or(0.2);
            props.insert(name, (sign * v.clamp(-1., 1.) * 40.).to_string());
        }
    }
    if s.border != [0, 0] {
        props.insert("borderX", s.border[0].to_string());
        props.insert("borderY", s.border[1].to_string());
    }
    if s.tile {
        props.insert("tile", "1".into());
    }
    if get(&["slide"]) == "true" {
        props.insert("motion", "slide".into());
    }
    for (key, value) in [
        ("image", s.normal.as_str()),
        ("hover", s.hover.as_str()),
        ("pressed", s.pressed.as_str()),
        ("text", s.label.as_str()),
        ("action", action),
        ("target", get(&["native_target"])),
        ("condition", get(&["condition"])),
        ("entity", get(&["entity_type", "entity_id", "entity"])),
        (
            "sound",
            resource(get(&[
                "sound",
                "click_sound",
                "button_click_sound",
                "click_sound_path",
            ]))
            .unwrap_or(""),
        ),
        ("effect", get(&["overlay_type"])),
        ("fps", get(&["fps", "frame_rate"])),
        ("volume", get(&["volume", "click_sound_volume"])),
        ("rotation", get(&["rotation_degrees"])),
        (
            "delay",
            if matches!(get(&["appearance_delay"]), "" | "no_delay") {
                ""
            } else {
                get(&["appearance_delay_seconds"])
            },
        ),
        (
            "fade",
            if matches!(get(&["fade_in_v2"]), "" | "no_fading") {
                ""
            } else {
                get(&["fade_in_speed"])
            },
        ),
        (
            "fadeOut",
            if matches!(get(&["fade_out"]), "" | "no_fading") {
                ""
            } else {
                get(&["fade_out_speed"])
            },
        ),
        ("particleColor", get(&["firefly_color_hex"])),
        ("size", get(&["font_size", "text_size"])),
    ] {
        if !value.is_empty() && value.len() <= 2048 {
            props.insert(key, value.into());
        }
    }
    json!({"kind":kind,"rect":rect,"props":props,"frames":frames})
}
fn page(id: &str, screen: &Screen) -> Value {
    let pause = id == "pause";
    let mut items = Vec::new();
    for e in screen.layers.iter().chain(&screen.effects) {
        items.push(item(e, "", pause))
    }
    for (key, e) in &screen.buttons {
        if !e.hidden && e.kind == "vanilla_button" && !matches!(key.as_str(), "logo" | "splash") {
            items.push(item(e, key, pause))
        }
    }
    for e in &screen.custom {
        items.push(item(e, field(&e.fields, &["native_action"]), pause))
    }
    // Unmodified primary controls remain available in background-only packs.
    if matches!(id, "title" | "pause") && !items.iter().any(|v| v["kind"] == "button") {
        let keys = if pause {
            ["back-to-game", "options", "disconnect"]
        } else {
            ["singleplayer", "multiplayer", "options"]
        };
        for key in keys {
            if !screen.hidden(key) {
                items.push(json!({"kind":"button","rect":base(key,pause),"props":{"action":key},"frames":[]}));
            }
        }
    }
    for (n, v) in items.iter_mut().enumerate() {
        v["id"] = json!(format!("e{n}"))
    }
    json!({"id":id,"name":id,"items":items})
}
pub fn document(layout: &Layout) -> Value {
    let mut pages = Vec::new();
    for (key, s) in [("title", &layout.title), ("pause", &layout.pause)]
        .into_iter()
        .chain(layout.pages.iter().map(|(k, v)| (k.as_str(), v)))
    {
        if s.present() {
            pages.push(page(key, s))
        }
    }
    json!({"version":1,"pages":pages,"variables":{}})
}

/// Only derive the multiplayer layout for an old, single-layout document.
/// An authored Fabric document has its own pages, variables and button order.
pub fn multiplayer(native: &Value) -> Value {
    let mut fabric = native.clone();
    for page in fabric["pages"].as_array_mut().into_iter().flatten() {
        let title = page["id"] == "title";
        let Some(items) = page["items"].as_array_mut() else {
            continue;
        };
        let mut needs_play = title
            && !items.iter().any(|node| {
                node["kind"] == "button"
                    && matches!(
                        node["props"]["action"].as_str(),
                        Some("multiplayer" | "server")
                    )
            });
        items.retain_mut(|node| {
            if node["kind"] != "button" {
                return true;
            }
            match node["props"]["action"].as_str() {
                Some("singleplayer" | "minecraft-realms") if needs_play => {
                    needs_play = false;
                    let props = node["props"].as_object_mut().unwrap();
                    props.insert("action".into(), json!("multiplayer"));
                    for key in ["text", "target", "hideLabel", "condition"] {
                        props.remove(key);
                    }
                    true
                }
                Some(
                    "singleplayer" | "minecraft-realms" | "world-options" | "splitscreen-settings",
                ) => false,
                _ => true,
            }
        });
    }
    fabric
}

pub fn validate(doc: &Value) -> Option<BTreeSet<String>> {
    let mut assets = BTreeSet::new();
    let mut pages = HashSet::new();
    let mut count = 0;
    let vars = doc.get("variables")?.as_object()?;
    if vars.len() > 64 || doc["version"] != 1 || doc["pages"].as_array()?.len() > 24 {
        return None;
    }
    for (k, v) in vars {
        if k.len() > 64 || v.as_str()?.len() > 512 {
            return None;
        }
    }
    for page in doc["pages"].as_array()? {
        let key = page["id"].as_str()?;
        if key.is_empty()
            || key.len() > 128
            || !pages.insert(key)
            || page["name"].as_str()?.len() > 256
        {
            return None;
        }
        let mut ids = HashSet::new();
        for node in page["items"].as_array()? {
            let id = node["id"].as_str()?;
            count += 1;
            if count > 512
                || id.len() > 128
                || !ids.insert(id)
                || ids.len() > 224
                || !matches!(
                    node["kind"].as_str()?,
                    "background"
                        | "image"
                        | "video"
                        | "panorama"
                        | "text"
                        | "button"
                        | "music"
                        | "particles"
                        | "player"
                        | "entity"
                )
            {
                return None;
            }
            let r = node["rect"].as_array()?;
            if r.len() != 4
                || r[2].as_f64()? <= 0.
                || r[3].as_f64()? <= 0.
                || r.iter().any(|x| x.as_f64().is_none_or(|v| v.abs() > 8192.))
            {
                return None;
            }
            let props = node["props"].as_object()?;
            if props.len() > 48 {
                return None;
            }
            for (k, v) in props {
                let s = v.as_str()?;
                if k.len() > 48 || s.len() > 2048 {
                    return None;
                }
                if matches!(k.as_str(), "image" | "hover" | "pressed" | "sound") && !s.is_empty() {
                    if resource(s) != Some(s) {
                        return None;
                    }
                    assets.insert(s.to_owned());
                }
            }
            let frames = node["frames"].as_array()?;
            if frames.len() > 180 {
                return None;
            }
            for f in frames {
                let path = f.as_str()?;
                if resource(path) != Some(path) {
                    return None;
                }
                assets.insert(path.to_owned());
            }
        }
    }
    ((pages.contains("title") || pages.contains("pause")) && assets.len() <= 256).then_some(assets)
}
