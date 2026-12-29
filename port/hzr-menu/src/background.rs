//! Static backgrounds for game-owned screens. UIKit still owns animated layers,
//! controls and conditions on custom pages.
use crate::Bundle;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene {
    Title,
    Worlds,
    Multiplayer,
    Options,
    Realms,
}

impl Scene {
    fn pages(self) -> &'static [&'static str] {
        match self {
            Self::Title => &["title"],
            Self::Worlds => &[
                "select_world_screen",
                "worlds",
                "select",
                "world-select",
                "world_selection_screen",
                "net.minecraft.client.gui.screens.worldselection.SelectWorldScreen",
            ],
            Self::Multiplayer => &[
                "join_multiplayer_screen",
                "multiplayer",
                "server-list",
                "servers",
                "multiplayer_screen",
                "net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen",
            ],
            Self::Options => &[
                "options_screen",
                "options",
                "settings",
                "net.minecraft.client.gui.screens.options.OptionsScreen",
            ],
            Self::Realms => &["realms_main_screen", "realms"],
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Background {
    pub image: String,
    pub faces: Option<[String; 6]>,
    pub panorama: bool,
    pub tile: bool,
    pub tint: [u8; 4],
}

impl Background {
    fn parse(item: &Value) -> Option<Self> {
        let panorama = match item["kind"].as_str()? {
            "panorama" => true,
            "background" => false,
            _ => return None,
        };
        let prop = |k: &str| item["props"][k].as_str().unwrap_or("");
        if prop("hidden") == "1" || !prop("condition").is_empty() {
            return None;
        }
        let opacity = prop("opacity")
            .parse::<f32>()
            .ok()
            .filter(|x| x.is_finite())
            .unwrap_or(1.)
            .clamp(0., 1.);
        if opacity == 0. {
            return None;
        }
        let color =
            u32::from_str_radix(prop("color").trim_start_matches('#'), 16).unwrap_or(0xffffff);
        let [_, r, g, b] = color.to_be_bytes();
        let frames = item["frames"].as_array()?;
        let faces = (panorama && frames.len() == 6)
            .then(|| std::array::from_fn(|i| frames[i].as_str().unwrap_or("").to_owned()));
        let mut image = prop("image");
        if image.is_empty() && !panorama {
            image = frames.first().and_then(Value::as_str).unwrap_or("");
        }
        if image.is_empty() && faces.is_none() {
            return None;
        }
        Some(Self {
            image: image.to_owned(),
            faces,
            panorama,
            tile: !panorama && prop("tile") == "1",
            tint: [r, g, b, (opacity * 255.).round() as u8],
        })
    }

    pub(crate) fn find(doc: &Value, scene: Scene) -> Option<Self> {
        let pages = doc["pages"].as_array()?;
        scene.pages().iter().find_map(|&id| {
            let page = pages.iter().find(|p| p["id"] == id)?;
            page["items"].as_array()?.iter().rev().find_map(Self::parse)
        })
    }
}

impl Bundle {
    pub fn has_background(&self, scene: Scene) -> bool {
        self.scenes.contains(&scene)
    }
    // Keep the parent available until decoding succeeds. A corrupt override
    // must not hide an otherwise usable title background.
    pub fn backgrounds(&self, scene: Scene) -> impl Iterator<Item = Background> + '_ {
        let doc = if self.fabric {
            &self.fabric_document
        } else {
            &self.document
        };
        std::iter::once(scene)
            .chain((scene != Scene::Title).then_some(Scene::Title))
            .filter_map(move |s| Background::find(doc, s))
    }
}
