//! `com.redlimerl.detailab.render.ArmorTrimHandler`.
//!
//! The Java mod recolours `detailab:textures/armor_trim.png` once per material at runtime and
//! registers each as a dynamic texture `detailab:dynamic/trim_<name>`. A wasm mod cannot decode a
//! PNG, so `tools/gen_textures.py` runs the same `applyPaletteColor` over the same image when the
//! mod is built, and the results ship as `detailab:textures/dynamic/trim_<name>.png`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use mod_api::{ClientHost, EquipmentSlot, Identifier, ItemStack};

use super::armor_bar_utils;
use crate::detail_armor_bar::{self, get_config};
use crate::java_awt_color::Color;
use crate::mc::{self, Player};

pub fn trim_overlay_texture() -> Identifier {
    Identifier::parse(&format!("{}:textures/armor_trim.png", detail_armor_bar::MOD_ID)).unwrap()
}

static COLORED_TEXTURE_CACHE: LazyLock<Mutex<HashMap<TrimMaterial, Identifier>>> = LazyLock::new(Default::default);
static TEXTURES_GENERATED: Mutex<bool> = Mutex::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrimMaterial {
    Amethyst,
    Copper,
    Diamond,
    Emerald,
    Gold,
    Iron,
    Lapis,
    Netherite,
    Quartz,
    Redstone,
    Resin,
}

const fn c(r: i32, g: i32, b: i32) -> (i32, i32, i32) {
    (r, g, b)
}

impl TrimMaterial {
    pub const VALUES: [TrimMaterial; 11] = [
        Self::Amethyst, Self::Copper, Self::Diamond, Self::Emerald, Self::Gold, Self::Iron,
        Self::Lapis, Self::Netherite, Self::Quartz, Self::Redstone, Self::Resin,
    ];

    pub fn get_name(self) -> &'static str {
        match self {
            Self::Amethyst => "amethyst",
            Self::Copper => "copper",
            Self::Diamond => "diamond",
            Self::Emerald => "emerald",
            Self::Gold => "gold",
            Self::Iron => "iron",
            Self::Lapis => "lapis",
            Self::Netherite => "netherite",
            Self::Quartz => "quartz",
            Self::Redstone => "redstone",
            Self::Resin => "resin",
        }
    }

    pub fn get_color(self) -> Color {
        let (r, g, b) = match self {
            Self::Amethyst => c(0x9A, 0x5C, 0xC6),
            Self::Copper => c(0xB4, 0x68, 0x4D),
            Self::Diamond => c(0x6E, 0xEC, 0xD2),
            Self::Emerald => c(0x11, 0xA0, 0x36),
            Self::Gold => c(0xDE, 0xB1, 0x2D),
            Self::Iron => c(0xEC, 0xEC, 0xEC),
            Self::Lapis => c(0x41, 0x6E, 0x97),
            Self::Netherite => c(0x62, 0x58, 0x59),
            Self::Quartz => c(0xE3, 0xD4, 0xC4),
            Self::Redstone => c(0x97, 0x16, 0x07),
            Self::Resin => c(0xFC, 0x78, 0x12),
        };
        Color::rgb(r, g, b)
    }

    /// The 8-colour palette, lightest first (applied by `tools/gen_textures.py`).
    pub fn get_palette(self) -> [u32; 8] {
        match self {
            Self::Amethyst => [0xFCC7FC, 0xD8A3E8, 0xB47FD4, 0x9A5CC6, 0x7E49A8, 0x62368A, 0x46236C, 0x2A104E],
            Self::Copper => [0xFCC4A4, 0xE09678, 0xCA7F62, 0xB4684D, 0x9A543C, 0x80402B, 0x662C1A, 0x4C1809],
            Self::Diamond => [0xD4FCFC, 0xA0F4E8, 0x87F0DD, 0x6EECD2, 0x55D4BC, 0x3CBCA6, 0x23A490, 0x0A8C7A],
            Self::Emerald => [0x80FC90, 0x50D860, 0x30BC4B, 0x11A036, 0x0D862D, 0x096C24, 0x05521B, 0x013812],
            Self::Gold => [0xFCFC90, 0xFCE058, 0xEDC842, 0xDEB12D, 0xC09420, 0xA27713, 0x845A06, 0x663D00],
            Self::Iron => [0xFCFCFC, 0xECECEC, 0xD4D4D4, 0xBCBCBC, 0xA0A0A0, 0x848484, 0x686868, 0x4C4C4C],
            Self::Lapis => [0xA0C8FC, 0x709ED4, 0x5886B5, 0x416E97, 0x345A7E, 0x274665, 0x1A324C, 0x0D1E33],
            Self::Netherite => [0xA8A0A0, 0x8C8484, 0x776E6F, 0x625859, 0x504647, 0x3E3435, 0x2C2223, 0x1A1011],
            Self::Quartz => [0xFCFCF0, 0xF0E8D8, 0xE9DECE, 0xE3D4C4, 0xC8BCAC, 0xADA494, 0x928C7C, 0x777464],
            Self::Redstone => [0xFC8070, 0xE05040, 0xBB3323, 0x971607, 0x7A1005, 0x5D0A03, 0x400401, 0x230000],
            Self::Resin => [0xFCD090, 0xFCA450, 0xFC8E31, 0xFC7812, 0xD86008, 0xB44804, 0x903000, 0x6C1800],
        }
    }

    pub fn get_color_with_alpha(self, alpha: i32) -> Color {
        let color = self.get_color();
        Color::rgba(color.get_red(), color.get_green(), color.get_blue(), alpha)
    }

    /// `fromMinecraftTrimMaterial(material)` → `fromPaletteId(material.paletteId())`.
    fn from_palette_id(palette_id: Option<&str>) -> Option<Self> {
        let path = palette_id?.rsplit(':').next()?;
        Self::from_name(Some(path))
    }

    fn from_name(name: Option<&str>) -> Option<Self> {
        let name = name?;
        Self::VALUES.into_iter().find(|m| m.get_name() == name)
    }
}

/// `TrimInfo`.
#[derive(Clone, Copy, Debug)]
pub struct TrimInfo {
    pub material: Option<TrimMaterial>,
    pub armor_points: i32,
}

impl TrimInfo {
    pub fn get_color(&self) -> Option<Color> {
        self.material.map(TrimMaterial::get_color)
    }
}

/// `generateColoredTextures`: registers each material's recoloured image under its id.
pub fn generate_colored_textures() {
    let mut generated = TEXTURES_GENERATED.lock().unwrap();
    if *generated {
        return;
    }
    let mut cache = COLORED_TEXTURE_CACHE.lock().unwrap();
    for material in TrimMaterial::VALUES {
        let id = format!("{}:textures/dynamic/trim_{}.png", detail_armor_bar::MOD_ID, material.get_name());
        if let Ok(id) = Identifier::parse(&id) {
            cache.insert(material, id);
        }
    }
    *generated = true;
}

/// `applyPaletteColor` (run by `tools/gen_textures.py` at build time; kept for reference).
#[allow(dead_code)]
pub fn apply_palette_color(pixel: u32, palette: &[u32; 8]) -> u32 {
    let a = (pixel >> 24) & 0xFF;
    let r = (pixel >> 16) & 0xFF;
    let g = (pixel >> 8) & 0xFF;
    let b = pixel & 0xFF;
    if a == 0 {
        return pixel;
    }
    let gray = (r + g + b) / 3;
    let index = match gray {
        224.. => 0,
        192.. => 1,
        160.. => 2,
        128.. => 3,
        96.. => 4,
        64.. => 5,
        32.. => 6,
        _ => 7,
    };
    (a << 24) | palette[index]
}

pub fn get_colored_texture(material: TrimMaterial) -> Identifier {
    if !*TEXTURES_GENERATED.lock().unwrap() {
        generate_colored_textures();
    }
    COLORED_TEXTURE_CACHE.lock().unwrap().get(&material).cloned().unwrap_or_else(trim_overlay_texture)
}

pub fn has_colored_textures() -> bool {
    if !*TEXTURES_GENERATED.lock().unwrap() {
        generate_colored_textures();
    }
    !COLORED_TEXTURE_CACHE.lock().unwrap().is_empty()
}

pub fn is_enabled() -> bool {
    get_config().get_options().toggle_armor_trims
}

pub fn get_trim_info(host: &dyn ClientHost, player: &Player, slot: EquipmentSlot) -> Option<TrimInfo> {
    if !is_enabled() {
        return None;
    }
    let item_stack = player.get_item_by_slot(slot)?;
    let material = get_trim_material(Some(&item_stack))?;
    let armor_points = armor_bar_utils::get_defense(host, &item_stack, slot);
    Some(TrimInfo { material: Some(material), armor_points })
}

pub fn get_all_trim_info(host: &dyn ClientHost, player: &Player) -> HashMap<EquipmentSlot, TrimInfo> {
    let mut result = HashMap::new();
    if !is_enabled() {
        return result;
    }
    for slot in [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet] {
        if let Some(info) = get_trim_info(host, player, slot) {
            result.insert(slot, info);
        }
    }
    result
}

pub fn has_trim(item_stack: Option<&ItemStack>) -> bool {
    item_stack.is_some_and(|s| mc::patch_get(s, "minecraft:trim").is_some())
}

pub fn get_trim_color(item_stack: Option<&ItemStack>) -> Option<Color> {
    get_trim_material(item_stack).map(TrimMaterial::get_color)
}

/// `itemStack.get(DataComponents.TRIM)` → `trim.material().value().paletteId()`: a registry
/// reference names the material (`minecraft:gold`, whose palette is `gold`); an inline material
/// carries its `asset_name`.
pub fn get_trim_material(item_stack: Option<&ItemStack>) -> Option<TrimMaterial> {
    let trim = mc::patch_get(item_stack?, "minecraft:trim")?;
    let palette = match mc::field(trim, "material")? {
        mod_api::Tag::String(s) => s.to_string_lossy(),
        inline @ mod_api::Tag::Compound(_) => mc::field(inline, "asset_name").and_then(mc::tag_str)?,
        _ => return None,
    };
    TrimMaterial::from_palette_id(Some(&palette))
}

pub fn clear_cache() {
    COLORED_TEXTURE_CACHE.lock().unwrap().clear();
    *TEXTURES_GENERATED.lock().unwrap() = false;
}
