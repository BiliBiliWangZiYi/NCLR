use crate::expr;
use std::collections::{BTreeMap, BTreeSet};

pub type Bounds = [f32; 4];
pub(crate) type Fields = BTreeMap<String, String>;
pub(crate) fn field<'a>(map: &'a Fields, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|k| map.get(*k))
        .map_or("", String::as_str)
}
pub fn resource(raw: &str) -> Option<&str> {
    let p = raw.strip_prefix("[source:local]").unwrap_or(raw);
    let p = p.strip_prefix(".minecraft/").unwrap_or(p);
    let p = p
        .strip_prefix("/config/fancymenu/")
        .or_else(|| p.strip_prefix("config/fancymenu/"))
        .unwrap_or(p);
    (p.starts_with("assets/") && crate::studio::media(p) && crate::safe(p)).then_some(p)
}
#[derive(Debug, Default, Clone)]
pub struct Style {
    pub normal: String,
    pub hover: String,
    pub pressed: String,
    pub label: String,
    pub tint: [u8; 4],
    pub border: [u32; 2],
    pub tile: bool,
    pub shadow: bool,
}

impl Style {
    fn parse(f: &Fields, kind: &str) -> Self {
        let get = |keys: &[&str]| field(f, keys);
        let png = |keys: &[&str]| resource(get(keys)).unwrap_or("").to_string();
        let color =
            get(&["text_color", "label_color", "image_tint", "color"]).trim_start_matches('#');
        let mut tint = [255; 4];
        if color.is_ascii() && matches!(color.len(), 6 | 8) {
            for (i, b) in color.as_bytes().chunks_exact(2).enumerate() {
                tint[i] =
                    u8::from_str_radix(std::str::from_utf8(b).unwrap_or(""), 16).unwrap_or(255)
            }
        }
        let alpha = get(&["base_opacity", "opacity"])
            .parse::<f32>()
            .unwrap_or(1.);
        tint[3] = (tint[3] as f32 * alpha.clamp(0., 1.)) as u8;
        // FancyMenu 3 uses different switches for images and button backgrounds.
        // Border fields are also written when the switch is off.
        let button = matches!(kind, "button" | "vanilla_button");
        let repeat = get(&["repeat_texture", "tile_texture"]) == "true";
        let slicing = if button || kind == "text" {
            get(&[
                "nine_slice_custom_background",
                "nine_slice_background",
                "nine_slice",
                "nine_slice_texture",
            ])
        } else {
            get(&["nine_slice_texture", "nine_slice", "nine_slice_background"])
        };
        let sliced = slicing == "true" && !(kind == "image" && repeat);
        let border = if sliced {
            ["x", "y"].map(|axis| {
                let texture = format!("nine_slice_texture_border_{axis}");
                let background = format!("nine_slice_border_{axis}");
                let keys: [&str; 2] = if button || kind == "text" {
                    [&background, &texture]
                } else {
                    [&texture, &background]
                };
                get(&keys).parse::<u32>().unwrap_or(5).min(512)
            })
        } else {
            [0, 0]
        };
        Self {
            normal: if kind == "menu_background" {
                png(&[
                    "image_path",
                    "source",
                    "video_path",
                    "panorama_path",
                    "path",
                ])
            } else if kind != "button" && kind != "vanilla_button" {
                png(&[
                    "source",
                    "image_path",
                    "panorama_path",
                    "audio_instance_0",
                    "video_path",
                    "texture",
                    "path",
                ])
            } else {
                png(&["backgroundnormal", "background_normal", "button_background"])
            },
            hover: png(&["backgroundhovered", "background_hovered"]),
            pressed: png(&["backgroundpressed", "background_pressed"]),
            label: get(&[
                "label",
                "label_text",
                "button_label",
                "text",
                "text_content",
                "value",
            ])
            .replace("%n%", "\n")
            .chars()
            .take(512)
            .collect(),
            tint,
            border,
            tile: repeat || (button && sliced),
            shadow: get(&["label_shadow", "text_shadow", "shadow"]) != "false",
        }
    }
    pub fn artwork(&self, hover: bool, pressed: bool) -> &str {
        if pressed && !self.pressed.is_empty() {
            &self.pressed
        } else if hover && !self.hover.is_empty() {
            &self.hover
        } else {
            &self.normal
        }
    }
}
#[derive(Debug, Clone)]
pub struct Element {
    pub kind: String,
    pub id: String,
    pub hidden: bool,
    pub style: Style,
    pub(crate) fields: Fields,
}
impl Element {
    pub fn bounds(&self, mut w: f32, mut h: f32, base: Bounds) -> Bounds {
        if self.kind == "menu_background" {
            return [0., 0., w, h];
        }
        let get = |k: &str| field(&self.fields, &[k]);
        let mut factor = 1.;
        if get("auto_sizing") == "true" {
            let bw = get("auto_sizing_base_screen_width")
                .parse::<f32>()
                .unwrap_or(0.);
            let bh = get("auto_sizing_base_screen_height")
                .parse::<f32>()
                .unwrap_or(0.);
            if bw >= 1. && bh >= 1. {
                factor = (w / bw).min(h / bh).clamp(0.05, 8.)
            }
        }
        w /= factor;
        h /= factor;
        let val = |name: &str, advanced: &str, default: f32| {
            expr::value(get(advanced), w, h)
                .or_else(|| expr::value(get(name), w, h))
                .unwrap_or(default)
        };
        let dim = |key, adv, default| {
            let v = val(key, adv, default);
            if v > 0. { v.min(8192.) } else { default }
        };
        let width = if get("stretch_x") == "true" {
            w
        } else {
            dim("width", "advanced_width", base[2] / factor)
        };
        let height = if get("stretch_y") == "true" {
            h
        } else {
            dim("height", "advanced_height", base[3] / factor)
        };
        let a = get("anchor_point");
        let vanilla = a == "vanilla" || (a.is_empty() && self.kind == "vanilla_button");
        let ax = if a.contains("left") || a.is_empty() {
            0.
        } else if a.contains("right") {
            1.
        } else {
            0.5
        };
        let ay = if a.contains("top") || a.is_empty() {
            0.
        } else if a.contains("bottom") {
            1.
        } else {
            0.5
        };
        let sticky = get("sticky_anchor") == "true";
        let x = if vanilla {
            base[0] / factor
        } else {
            ax * (w - if sticky { width } else { 0. })
        };
        let y = if vanilla {
            base[1] / factor
        } else {
            ay * (h - if sticky { height } else { 0. })
        };
        [
            (x + val("x", "advanced_posx", 0.)) * factor,
            (y + val("y", "advanced_posy", 0.)) * factor,
            width * factor,
            height * factor,
        ]
    }
}
#[derive(Default, Debug)]
pub struct Screen {
    pub custom: Vec<Element>,
    pub effects: Vec<Element>,
    pub layers: Vec<Element>,
    pub buttons: BTreeMap<String, Element>,
}
impl Screen {
    pub fn present(&self) -> bool {
        !self.layers.is_empty()
            || !self.buttons.is_empty()
            || !self.custom.is_empty()
            || !self.effects.is_empty()
    }
    pub fn hidden(&self, id: &str) -> bool {
        self.buttons.get(id).is_some_and(|e| e.hidden)
    }
    pub fn button(&self, id: &str, w: f32, h: f32, base: Bounds, insets: Bounds) -> Option<Bounds> {
        let Some(el) = self.buttons.get(id) else {
            return Some(base);
        };
        // Keep the native escape routes available even in a broken layout.
        if el.hidden {
            return matches!(
                id,
                "quit-game" | "back-to-game" | "disconnect" | "save-and-quit-to-title"
            )
            .then_some(base);
        }
        let [x, y, bw, bh] = el.bounds(w, h, base);
        let [l, t, r, b] = insets;
        let bw = bw.clamp(16., (w - l - r).max(16.));
        let bh = bh.clamp(12., (h - t - b).max(12.));
        Some([
            x.clamp(l, (w - r - bw).max(l)),
            y.clamp(t, (h - b - bh).max(t)),
            bw,
            bh,
        ])
    }
}
#[derive(Default, Debug)]
pub struct Layout {
    pub live: bool,
    pub pages: BTreeMap<String, Screen>,
    pub title: Screen,
    pub pause: Screen,
    pub assets: BTreeSet<String>,
    pub partial: bool,
    pub files: Vec<String>,
}
pub(crate) fn button_id(raw: &str) -> Option<&'static str> {
    let key = raw.trim().strip_prefix("nclr:").unwrap_or(raw.trim());
    Some(match key {
        "minecraft_logo_widget" | "logo" => "logo",
        "minecraft_splash_widget" => "splash",
        "mc_titlescreen_singleplayer_button"
        | "singleplayer"
        | "singleplayer_screen"
        | "select_world_screen" => "singleplayer",
        "mc_titlescreen_multiplayer_button"
        | "multiplayer"
        | "multiplayer_screen"
        | "join_multiplayer_screen" => "multiplayer",
        "mc_titlescreen_realms_button" | "minecraft-realms" | "realms" => "minecraft-realms",
        "mc_titlescreen_options_button"
        | "mc_pause_options_button"
        | "mc_pausescreen_options_button"
        | "mc_game_menu_options_button"
        | "options"
        | "options_screen" => "options",
        "mc_titlescreen_quit_button" | "quitgame" | "quit" | "launcher" | "quit-game" => {
            "quit-game"
        }
        "mc_titlescreen_language_button" | "language" | "language_select_screen" => "language",
        "mc_titlescreen_accessibility_button" | "accessibility-settings" | "accessibility" => {
            "accessibility-settings"
        }
        "mods" | "mods_screen" => "mods",
        "friends" => "friends",
        "mc_pausescreen_back_to_game_button"
        | "mc_pausescreen_return_to_game_button"
        | "mc_pause_back_to_game_button"
        | "mc_pause_return_to_game_button"
        | "back-to-game"
        | "resume"
        | "closegui" => "back-to-game",
        "mc_pausescreen_disconnect_button"
        | "mc_pausescreen_save_and_quit_button"
        | "mc_pause_disconnect_button"
        | "mc_pause_save_and_quit_button"
        | "disconnect"
        | "save_and_quit" => "disconnect",
        "mc_pausescreen_advancements_button" | "mc_pause_advancements_button" | "advancements" => {
            "advancements"
        }
        "mc_pausescreen_stats_button" | "mc_pause_stats_button" | "statistics" => "statistics",
        _ => return None,
    })
}
// A single, explicitly linked action only. Do not search untrusted text
// for something that looks like a supported action.
fn action(f: &Fields) -> Option<(String, String)> {
    let mut op = field(
        f,
        &["nclr_action", "button_action", "buttonaction", "action"],
    );
    let mut value = field(f, &["action_value", "actionvalue", "target", "value"]);
    let mut commands = f
        .iter()
        .filter(|(k, _)| k.starts_with("[executable_action_instance:"));
    if let Some((k, v)) = commands.next() {
        if commands.next().is_some() {
            return None;
        }
        let block = field(f, &["button_element_executable_block_identifier"]);
        let (id, kind) = k
            .strip_prefix("[executable_action_instance:")?
            .split_once("][action_type:")?;
        let list = f.get(&format!("[executable_block:{block}][type:generic]"))?;
        if list != &format!("[executables:{id};]") {
            return None;
        }
        op = kind.strip_suffix(']')?;
        value = v;
    }
    let key = match op {
        "mimicbutton" => button_id(value.rsplit(':').next()?)?,
        "opengui" | "openscreen" => button_id(value).unwrap_or("page"),
        "opencustomgui" | "opencustomscreen" | "page" => "page",
        "joinserver" | "connecttoserver" | "server" => "server",
        "openlink" | "openurl" | "link" => "link",
        "back" | "previousscreen" => "back",
        "setvariable" | "set" => "set",
        "togglevariable" | "toggle" => "toggle",
        _ => button_id(op)?,
    };
    (value.len() <= 1024).then(|| (key.to_owned(), value.to_owned()))
}
fn blocks(s: &str) -> Option<Vec<(String, Fields)>> {
    let mut out = Vec::new();
    let mut current = None;
    let mut header = false;
    let mut legacy = false;
    let mut identifier = String::new();
    for line in s.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if line.len() > 65536 {
            return None;
        }
        if let Some(name) = line.strip_suffix('{') {
            if current.is_some() || out.len() >= 512 {
                return None;
            }
            current = Some((name.trim().to_owned(), Fields::new()));
        } else if line == "}" {
            out.push(current.take()?)
        } else if let Some((k, v)) = line.split_once('=') {
            if let Some((_, f)) = &mut current {
                if f.len() >= 512 {
                    return None;
                }
                f.insert(k.trim().into(), v.trim().into());
            } else if k.trim() == "type" {
                legacy = matches!(
                    v.trim(),
                    "menu" | "customization" | "fancymenu_customization"
                );
                header = legacy || v.trim() == "fancymenu_layout";
            } else if matches!(k.trim(), "identifier" | "menu" | "name") {
                identifier = v.trim().to_owned();
            }
        }
    }
    if legacy {
        for (k, f) in &mut out {
            if matches!(
                k.as_str(),
                "customization-meta" | "menu-meta" | "layout-meta" | "meta"
            ) {
                *k = "layout-meta".into();
                if !f.contains_key("identifier") {
                    f.insert("identifier".into(), identifier.clone());
                }
            }
            if k == "customization" {
                let what = field(f, &["action"]).to_string();
                *k = match what.as_str() {
                    "addbutton" | "addcustombutton" => "button",
                    "addtext" => "text",
                    "addimage" => "image",
                    "background" | "setbackground" | "backgroundimage" => "menu_background",
                    "hidebutton" | "movebutton" | "setbutton" | "editbutton" => "vanilla_button",
                    _ => continue,
                }
                .into();
                f.remove("action");
                if what == "hidebutton" {
                    f.insert("is_hidden".into(), "true".into());
                }
            }
            for (old, new) in [
                ("orientation", "anchor_point"),
                ("posx", "x"),
                ("posy", "y"),
                ("buttonid", "instance_identifier"),
                ("buttonlabel", "label"),
                ("image", "source"),
                ("background", "image_path"),
            ] {
                if let Some(v) = f.get(old).cloned() {
                    f.entry(new.into()).or_insert(v);
                }
            }
        }
        if !out.iter().any(|(k, _)| k == "layout-meta") && !identifier.is_empty() {
            out.push((
                "layout-meta".into(),
                Fields::from([("identifier".into(), identifier)]),
            ));
        }
    }
    (header && current.is_none()).then_some(out)
}
impl Layout {
    pub fn parse(files: impl Iterator<Item = (String, String)>) -> Option<Self> {
        let mut layouts = vec![];
        let mut model = Self::default();
        for (path, raw) in files {
            let Some(blocks) = blocks(&raw) else {
                model.partial = true;
                continue;
            };
            let Some((_, meta)) = blocks.iter().find(|(k, _)| k == "layout-meta") else {
                continue;
            };
            if field(meta, &["is_enabled"]) == "false" {
                continue;
            }
            let page = match field(meta, &["identifier", "menu", "name"]) {
                "title_screen"
                | "mainmenu"
                | "main_menu"
                | "net.minecraft.class_442"
                | "net.minecraft.client.gui.screen.TitleScreen"
                | "net.minecraft.client.gui.screens.TitleScreen"
                | "net.minecraft.client.gui.GuiMainMenu" => "title",
                "pause_screen"
                | "game_menu"
                | "game_menu_screen"
                | "net.minecraft.class_433"
                | "net.minecraft.client.gui.screen.GameMenuScreen"
                | "net.minecraft.client.gui.screens.PauseScreen"
                | "net.minecraft.client.gui.GuiIngameMenu" => "pause",
                id if !id.is_empty() && id.len() <= 128 && !id.contains('/') => id,
                _ => {
                    model.partial = true;
                    continue;
                }
            };
            let index = field(meta, &["layout_index"]).parse::<i32>().unwrap_or(0);
            layouts.push((index, path, page.to_string(), blocks));
        }
        layouts.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        for (_, path, page, blocks) in layouts {
            if model.pages.len() > 22 {
                return None;
            }
            let screen = match page.as_str() {
                "title" => &mut model.title,
                "pause" => &mut model.pause,
                _ => {
                    model.live = true;
                    model.pages.entry(page).or_default()
                }
            };
            model.files.push(path);
            for (name, mut f) in blocks {
                let kind = match name.as_str() {
                    "element" => field(&f, &["element_type", "type"]),
                    "vanilla_button" | "menu_background" | "button" | "image" | "text"
                    | "decoration_overlay" => &name,
                    _ => continue,
                };
                let kind = match kind {
                    "custom_button" => "button",
                    "audio_v2" | "audio" => "music",
                    "player_model" | "player_skin" | "player_entity" => "player",
                    "entity_model" => "entity",
                    "decoration_overlay" => "particles",
                    "animated_image" | "animation" => "image",
                    "menu_background" if field(&f, &["background_type"]) == "panorama" => {
                        "panorama"
                    }
                    "menu_background" | "image" | "text" | "button" | "vanilla_button"
                    | "video" | "player" | "entity" | "particles" | "panorama" | "music" => kind,
                    _ => {
                        model.partial = true;
                        continue;
                    }
                }
                .to_string();
                if field(&f, &["show_background", "show_decoration_overlay"]) == "false" {
                    continue;
                }
                let hidden = field(&f, &["is_hidden", "hidden"]) == "true";
                let style = Style::parse(&f, &kind);
                let id = field(&f, &["instance_identifier", "id"]).to_string();
                let key = match kind.as_str() {
                    "button" => {
                        let Some((op, value)) = action(&f) else {
                            model.partial = true;
                            continue;
                        };
                        f.insert("native_target".into(), value);
                        f.insert("native_action".into(), op.clone());
                        op
                    }
                    "vanilla_button" => {
                        let Some(key) = button_id(id.rsplit(':').next().unwrap_or("")) else {
                            model.partial = true;
                            continue;
                        };
                        key.to_owned()
                    }
                    _ => String::new(),
                };
                if matches!(
                    kind.as_str(),
                    "image" | "menu_background" | "video" | "music" | "panorama"
                ) && style.normal.is_empty()
                    && field(&f, &["frames", "panorama_images"]).is_empty()
                {
                    model.partial = true;
                    continue;
                }
                if f.keys().any(|k| k.starts_with("[loading_requirement:")) {
                    model.partial = true;
                    // Never expose restricted controls when their requirements cannot be resolved.
                    continue;
                }
                let mut references = vec![&style.normal[..], &style.hover, &style.pressed];
                references.push(field(
                    &f,
                    &[
                        "sound",
                        "click_sound",
                        "button_click_sound",
                        "click_sound_path",
                    ],
                ));
                references.extend(field(&f, &["frames", "panorama_images"]).split(';'));
                for asset in references.into_iter().filter_map(resource) {
                    if !asset.to_lowercase().ends_with(".png") {
                        model.live = true
                    }
                    model.assets.insert(asset.to_owned());
                }
                model.live |= !matches!(
                    kind.as_str(),
                    "image" | "menu_background" | "text" | "vanilla_button"
                ) || field(&f, &["enable_parallax", "parallax"]) == "true"
                    || [
                        "frames",
                        "condition",
                        "sound",
                        "click_sound",
                        "button_click_sound",
                        "click_sound_path",
                        "panorama_images",
                    ]
                    .iter()
                    .any(|k| !field(&f, &[k]).is_empty())
                    || !matches!(field(&f, &["fade_in_v2", "fade_out"]), "" | "no_fading")
                    || field(&f, &["slide"]) == "true"
                    // Use the same pixel-aligned tile renderer in game and in the editor.
                    || style.tile
                    || style.border != [0, 0]
                    || style.label.contains('%')
                    || style.label.contains("placeholder");
                let element = Element {
                    kind: kind.clone(),
                    id,
                    hidden,
                    style,
                    fields: f,
                };
                if kind == "button" {
                    if !hidden {
                        if button_id(&key).is_some() {
                            screen.buttons.entry(key).or_insert_with(|| element.clone());
                        }
                        screen.custom.push(element)
                    }
                } else if kind == "vanilla_button" {
                    screen.buttons.insert(key, element);
                } else if !hidden {
                    if kind == "particles" || kind == "music" {
                        screen.effects.push(element)
                    } else {
                        screen.layers.push(element)
                    }
                }
                if screen.layers.len() + screen.effects.len() + screen.custom.len() > 192
                    || model.assets.len() > 256
                {
                    return None;
                }
            }
        }
        (model.title.present() || model.pause.present()).then_some(model)
    }
}
