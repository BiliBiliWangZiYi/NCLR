//! `com.redlimerl.detailab.config.DetailArmorBarConfig`: the options, kept as Gson JSON.
//!
//! The Java mod keeps `config/detailarmorbar.json`. Horizon's `config_files()` only serves
//! `<mod id>.*` and `<mod id>/…` (the id is `detailabreconst`), so, as a native mod, the file is
//! opened with `std::fs` in the game folder (the working directory), at the same path as Fabric's.

use mod_api::serde_json::{self, Map, Value};
use std::path::Path;

use super::config_enum_type::{
    from_name, to_name, Animation, EffectSpeed, HudPosition, ProtectionEffect, UniformColor,
};
use crate::java_awt_color::Color;

pub struct DetailArmorBarConfig {
    file: &'static str,
    options: Option<Options>,
}

impl DetailArmorBarConfig {
    pub fn new(file: &'static str) -> Self {
        Self { file, options: None }
    }

    pub fn get_options(&self) -> &Options {
        self.options.as_ref().unwrap_or(&Options::DEFAULT)
    }

    pub fn get_options_mut(&mut self) -> &mut Options {
        self.options.get_or_insert_with(Options::default)
    }

    pub fn load(&mut self, dir: &Path) {
        let path = dir.join(self.file);
        if let Ok(bytes) = std::fs::read(&path) {
            match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(json)) => self.options = Some(Options::from_json(&json)),
                Ok(_) => {}
                Err(e) => eprintln!("[DetailArmorBar] Error loading config: {e}"),
            }
            if self.options.as_mut().is_some_and(|o| o.replace_invalid_options()) {
                self.save(dir);
            }
        }
        if self.options.is_none() {
            self.options = Some(Options::default());
            self.save(dir);
        }
    }

    pub fn save(&self, dir: &Path) {
        // Gson's pretty printing: two spaces, `"key": value`, fields in declaration order, no trailing newline.
        let fields = self.get_options().to_json();
        let body: Vec<String> = fields
            .iter()
            .map(|(k, v)| format!("  {}: {}", serde_json::to_string(k).unwrap_or_default(), serde_json::to_string(v).unwrap_or_default()))
            .collect();
        let text = format!("{{\n{}\n}}", body.join(",\n"));
        let path = dir.join(self.file);
        let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, text));
        if let Err(e) = written {
            eprintln!("[DetailArmorBar] Error saving config: {e}");
        }
    }
}

/// `DetailArmorBarConfig.Options`. Gson leaves a field it does not find at its initial value; an
/// enum name it does not know reads as null, which `replaceInvalidOptions` repairs.
#[derive(Clone, Debug)]
pub struct Options {
    pub effect_type: Option<ProtectionEffect>,
    pub effect_speed: Option<EffectSpeed>,
    pub effect_thorn: Option<Animation>,
    pub toggle_enchants: bool,
    pub toggle_armor_types: bool,
    pub toggle_thorns: bool,
    pub toggle_durability: bool,
    pub toggle_mending: bool,
    pub toggle_empty_bar: bool,
    pub toggle_item_bar: bool,
    pub toggle_hide_bar_without_armor: bool,
    pub toggle_vanilla_texture: bool,
    pub toggle_compatible_heart_mod: bool,
    pub toggle_inverse_slot: bool,
    pub toggle_inverse_overflow_icon: bool,
    pub toggle_stack_armor_bars: bool,
    pub toggle_sort_special_item: bool,
    pub toggle_align_enchantments: bool,
    pub toggle_uniform_color: bool,
    pub uniform_color_argb: Option<i32>,
    pub protection_color_generic_argb: Option<i32>,
    pub protection_color_projectile_argb: Option<i32>,
    pub protection_color_blast_argb: Option<i32>,
    pub protection_color_fire_argb: Option<i32>,
    /// `@Deprecated`.
    pub uniform_color_type: Option<UniformColor>,
    pub armor_bar_offset_x: i32,
    pub armor_bar_offset_y: i32,
    pub toggle_armor_trims: bool,
    pub toggle_durability_overlay: bool,
    pub durability_hud_position: Option<HudPosition>,
    pub durability_hud_offset_x: i32,
    pub durability_hud_offset_y: i32,
    pub durability_hud_scale: f32,
    pub toggle_durability_notifications: bool,
    pub toggle_repeated_durability_notifications: bool,
    pub toggle_durability_sound_notification: bool,
    pub toggle_durability_toast_notification: bool,
    pub toggle_durability_visual_effect: bool,
    pub toggle_threshold50: bool,
    pub toggle_threshold25: bool,
    pub toggle_threshold10: bool,
    pub toggle_threshold5: bool,
    pub toggle_inventory_overlay: bool,
}

impl Options {
    pub const DEFAULT: Options = Options {
        effect_type: Some(ProtectionEffect::Aura),
        effect_speed: Some(EffectSpeed::Normal),
        effect_thorn: Some(Animation::Animation),
        toggle_enchants: true,
        toggle_armor_types: true,
        toggle_thorns: true,
        toggle_durability: true,
        toggle_mending: true,
        toggle_empty_bar: true,
        toggle_item_bar: true,
        toggle_hide_bar_without_armor: true,
        toggle_vanilla_texture: true,
        toggle_compatible_heart_mod: false,
        toggle_inverse_slot: false,
        toggle_inverse_overflow_icon: false,
        toggle_stack_armor_bars: false,
        toggle_sort_special_item: true,
        toggle_align_enchantments: true,
        toggle_uniform_color: false,
        uniform_color_argb: Some(0x5099FFFF),
        protection_color_generic_argb: Some(0x5099FFFF),
        protection_color_projectile_argb: Some(0x507033AD),
        protection_color_blast_argb: Some(0x50FFFF00),
        protection_color_fire_argb: Some(0x50D23800),
        uniform_color_type: Some(UniformColor::Aqua),
        armor_bar_offset_x: 0,
        armor_bar_offset_y: 0,
        toggle_armor_trims: true,
        toggle_durability_overlay: false,
        durability_hud_position: Some(HudPosition::BottomLeft),
        durability_hud_offset_x: 0,
        durability_hud_offset_y: 0,
        durability_hud_scale: 1.0,
        toggle_durability_notifications: true,
        toggle_repeated_durability_notifications: false,
        toggle_durability_sound_notification: true,
        toggle_durability_toast_notification: true,
        toggle_durability_visual_effect: true,
        toggle_threshold50: false,
        toggle_threshold25: true,
        toggle_threshold10: true,
        toggle_threshold5: true,
        toggle_inventory_overlay: false,
    };

    pub fn effect_type(&self) -> ProtectionEffect {
        self.effect_type.unwrap_or(ProtectionEffect::Aura)
    }
    pub fn effect_speed(&self) -> EffectSpeed {
        self.effect_speed.unwrap_or(EffectSpeed::Normal)
    }
    pub fn effect_thorn(&self) -> Animation {
        self.effect_thorn.unwrap_or(Animation::Animation)
    }
    pub fn durability_hud_position(&self) -> HudPosition {
        self.durability_hud_position.unwrap_or(HudPosition::BottomLeft)
    }

    pub fn get_uniform_color_argb(&self) -> i32 {
        self.uniform_color_argb.unwrap_or(Self::DEFAULT.uniform_color_argb.unwrap())
    }
    pub fn get_uniform_color(&self) -> Color {
        Color::from_argb(self.get_uniform_color_argb())
    }
    pub fn get_protection_color_generic_argb(&self) -> i32 {
        self.protection_color_generic_argb.unwrap_or(Self::DEFAULT.protection_color_generic_argb.unwrap())
    }
    pub fn get_protection_color_generic(&self) -> Color {
        Color::from_argb(self.get_protection_color_generic_argb())
    }
    pub fn get_protection_color_projectile_argb(&self) -> i32 {
        self.protection_color_projectile_argb.unwrap_or(Self::DEFAULT.protection_color_projectile_argb.unwrap())
    }
    pub fn get_protection_color_projectile(&self) -> Color {
        Color::from_argb(self.get_protection_color_projectile_argb())
    }
    pub fn get_protection_color_blast_argb(&self) -> i32 {
        self.protection_color_blast_argb.unwrap_or(Self::DEFAULT.protection_color_blast_argb.unwrap())
    }
    pub fn get_protection_color_blast(&self) -> Color {
        Color::from_argb(self.get_protection_color_blast_argb())
    }
    pub fn get_protection_color_fire_argb(&self) -> i32 {
        self.protection_color_fire_argb.unwrap_or(Self::DEFAULT.protection_color_fire_argb.unwrap())
    }
    pub fn get_protection_color_fire(&self) -> Color {
        Color::from_argb(self.get_protection_color_fire_argb())
    }

    /// `replaceInvalidOptions`.
    pub fn replace_invalid_options(&mut self) -> bool {
        let mut invalid = false;
        if self.effect_type.is_none() {
            self.effect_type = Self::DEFAULT.effect_type;
            invalid = true;
        }
        if self.effect_speed.is_none() {
            self.effect_speed = Self::DEFAULT.effect_speed;
            invalid = true;
        }
        if self.effect_thorn.is_none() {
            self.effect_thorn = Self::DEFAULT.effect_thorn;
            invalid = true;
        }
        if self.uniform_color_argb.is_none() {
            self.uniform_color_argb = match self.uniform_color_type {
                Some(t) => Some(t.get_color().get_rgb()),
                None => Self::DEFAULT.uniform_color_argb,
            };
            invalid = true;
        }
        if self.protection_color_generic_argb.is_none() {
            self.protection_color_generic_argb = Self::DEFAULT.protection_color_generic_argb;
            invalid = true;
        }
        if self.protection_color_projectile_argb.is_none() {
            self.protection_color_projectile_argb = Self::DEFAULT.protection_color_projectile_argb;
            invalid = true;
        }
        if self.protection_color_blast_argb.is_none() {
            self.protection_color_blast_argb = Self::DEFAULT.protection_color_blast_argb;
            invalid = true;
        }
        if self.protection_color_fire_argb.is_none() {
            self.protection_color_fire_argb = Self::DEFAULT.protection_color_fire_argb;
            invalid = true;
        }
        invalid
    }

    /// `GSON.fromJson(text, Options.class)`.
    fn from_json(json: &Map<String, Value>) -> Options {
        let mut o = Options::DEFAULT;
        let b = |k: &str, v: &mut bool| {
            if let Some(x) = json.get(k).and_then(Value::as_bool) {
                *v = x;
            }
        };
        let i = |k: &str, v: &mut i32| {
            if let Some(x) = json.get(k).and_then(Value::as_i64) {
                *v = x as i32;
            }
        };
        // Boxed `Integer`: JSON null is null.
        let boxed = |k: &str, v: &mut Option<i32>| match json.get(k) {
            Some(Value::Null) => *v = None,
            Some(x) => {
                if let Some(x) = x.as_i64() {
                    *v = Some(x as i32);
                }
            }
            None => {}
        };
        fn en<T: Copy>(json: &Map<String, Value>, k: &str, names: &[(&'static str, T)], v: &mut Option<T>) {
            match json.get(k) {
                Some(Value::String(s)) => *v = from_name(names, s),
                Some(Value::Null) => *v = None,
                _ => {}
            }
        }
        en(json, "effectType", &ProtectionEffect::NAMES, &mut o.effect_type);
        en(json, "effectSpeed", &EffectSpeed::NAMES, &mut o.effect_speed);
        en(json, "effectThorn", &Animation::NAMES, &mut o.effect_thorn);
        b("toggleEnchants", &mut o.toggle_enchants);
        b("toggleArmorTypes", &mut o.toggle_armor_types);
        b("toggleThorns", &mut o.toggle_thorns);
        b("toggleDurability", &mut o.toggle_durability);
        b("toggleMending", &mut o.toggle_mending);
        b("toggleEmptyBar", &mut o.toggle_empty_bar);
        b("toggleItemBar", &mut o.toggle_item_bar);
        b("toggleHideBarWithoutArmor", &mut o.toggle_hide_bar_without_armor);
        b("toggleVanillaTexture", &mut o.toggle_vanilla_texture);
        b("toggleCompatibleHeartMod", &mut o.toggle_compatible_heart_mod);
        b("toggleInverseSlot", &mut o.toggle_inverse_slot);
        b("toggleInverseOverflowIcon", &mut o.toggle_inverse_overflow_icon);
        b("toggleStackArmorBars", &mut o.toggle_stack_armor_bars);
        b("toggleSortSpecialItem", &mut o.toggle_sort_special_item);
        b("toggleAlignEnchantments", &mut o.toggle_align_enchantments);
        b("toggleUniformColor", &mut o.toggle_uniform_color);
        boxed("uniformColorArgb", &mut o.uniform_color_argb);
        boxed("protectionColorGenericArgb", &mut o.protection_color_generic_argb);
        boxed("protectionColorProjectileArgb", &mut o.protection_color_projectile_argb);
        boxed("protectionColorBlastArgb", &mut o.protection_color_blast_argb);
        boxed("protectionColorFireArgb", &mut o.protection_color_fire_argb);
        en(json, "uniformColorType", &UniformColor::NAMES, &mut o.uniform_color_type);
        i("armorBarOffsetX", &mut o.armor_bar_offset_x);
        i("armorBarOffsetY", &mut o.armor_bar_offset_y);
        b("toggleArmorTrims", &mut o.toggle_armor_trims);
        b("toggleDurabilityOverlay", &mut o.toggle_durability_overlay);
        en(json, "durabilityHudPosition", &HudPosition::NAMES, &mut o.durability_hud_position);
        i("durabilityHudOffsetX", &mut o.durability_hud_offset_x);
        i("durabilityHudOffsetY", &mut o.durability_hud_offset_y);
        if let Some(x) = json.get("durabilityHudScale").and_then(Value::as_f64) {
            o.durability_hud_scale = x as f32;
        }
        b("toggleDurabilityNotifications", &mut o.toggle_durability_notifications);
        b("toggleRepeatedDurabilityNotifications", &mut o.toggle_repeated_durability_notifications);
        b("toggleDurabilitySoundNotification", &mut o.toggle_durability_sound_notification);
        b("toggleDurabilityToastNotification", &mut o.toggle_durability_toast_notification);
        b("toggleDurabilityVisualEffect", &mut o.toggle_durability_visual_effect);
        b("toggleThreshold50", &mut o.toggle_threshold50);
        b("toggleThreshold25", &mut o.toggle_threshold25);
        b("toggleThreshold10", &mut o.toggle_threshold10);
        b("toggleThreshold5", &mut o.toggle_threshold5);
        b("toggleInventoryOverlay", &mut o.toggle_inventory_overlay);
        o
    }

    /// `GSON.toJson(options)`, in field order; Gson skips null fields.
    fn to_json(&self) -> Vec<(String, Value)> {
        let mut m = Vec::new();
        let mut put = |k: &str, v: Value| {
            m.push((k.to_string(), v));
        };
        if let Some(v) = self.effect_type {
            put("effectType", to_name(&ProtectionEffect::NAMES, v).into());
        }
        if let Some(v) = self.effect_speed {
            put("effectSpeed", to_name(&EffectSpeed::NAMES, v).into());
        }
        if let Some(v) = self.effect_thorn {
            put("effectThorn", to_name(&Animation::NAMES, v).into());
        }
        put("toggleEnchants", self.toggle_enchants.into());
        put("toggleArmorTypes", self.toggle_armor_types.into());
        put("toggleThorns", self.toggle_thorns.into());
        put("toggleDurability", self.toggle_durability.into());
        put("toggleMending", self.toggle_mending.into());
        put("toggleEmptyBar", self.toggle_empty_bar.into());
        put("toggleItemBar", self.toggle_item_bar.into());
        put("toggleHideBarWithoutArmor", self.toggle_hide_bar_without_armor.into());
        put("toggleVanillaTexture", self.toggle_vanilla_texture.into());
        put("toggleCompatibleHeartMod", self.toggle_compatible_heart_mod.into());
        put("toggleInverseSlot", self.toggle_inverse_slot.into());
        put("toggleInverseOverflowIcon", self.toggle_inverse_overflow_icon.into());
        put("toggleStackArmorBars", self.toggle_stack_armor_bars.into());
        put("toggleSortSpecialItem", self.toggle_sort_special_item.into());
        put("toggleAlignEnchantments", self.toggle_align_enchantments.into());
        put("toggleUniformColor", self.toggle_uniform_color.into());
        for (k, v) in [
            ("uniformColorArgb", self.uniform_color_argb),
            ("protectionColorGenericArgb", self.protection_color_generic_argb),
            ("protectionColorProjectileArgb", self.protection_color_projectile_argb),
            ("protectionColorBlastArgb", self.protection_color_blast_argb),
            ("protectionColorFireArgb", self.protection_color_fire_argb),
        ] {
            if let Some(v) = v {
                put(k, v.into());
            }
        }
        if let Some(v) = self.uniform_color_type {
            put("uniformColorType", to_name(&UniformColor::NAMES, v).into());
        }
        put("armorBarOffsetX", self.armor_bar_offset_x.into());
        put("armorBarOffsetY", self.armor_bar_offset_y.into());
        put("toggleArmorTrims", self.toggle_armor_trims.into());
        put("toggleDurabilityOverlay", self.toggle_durability_overlay.into());
        if let Some(v) = self.durability_hud_position {
            put("durabilityHudPosition", to_name(&HudPosition::NAMES, v).into());
        }
        put("durabilityHudOffsetX", self.durability_hud_offset_x.into());
        put("durabilityHudOffsetY", self.durability_hud_offset_y.into());
        put("durabilityHudScale", (self.durability_hud_scale as f64).into());
        put("toggleDurabilityNotifications", self.toggle_durability_notifications.into());
        put("toggleRepeatedDurabilityNotifications", self.toggle_repeated_durability_notifications.into());
        put("toggleDurabilitySoundNotification", self.toggle_durability_sound_notification.into());
        put("toggleDurabilityToastNotification", self.toggle_durability_toast_notification.into());
        put("toggleDurabilityVisualEffect", self.toggle_durability_visual_effect.into());
        put("toggleThreshold50", self.toggle_threshold50.into());
        put("toggleThreshold25", self.toggle_threshold25.into());
        put("toggleThreshold10", self.toggle_threshold10.into());
        put("toggleThreshold5", self.toggle_threshold5.into());
        put("toggleInventoryOverlay", self.toggle_inventory_overlay.into());
        m
    }
}

impl Default for Options {
    fn default() -> Self {
        Options::DEFAULT
    }
}
