// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Preset management helpers (Shaders, Noise, Compat dimensions) and floating dropdown popup.

use std::collections::HashSet;

use mod_api::DrawContext;

use crate::core::settings::{
    CloudConfig, NamedNoisePreset, NamedShaderPreset, format_octave_rows, parse_octave_rows,
};
use crate::ui::format::{draw_formatted_text, strip_formatting};
use crate::ui::schema::OptionId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetKind {
    Shader,
    Noise,
}

/// Active inline text input focus across all tabs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusedField {
    IntOption { id: OptionId, buffer: String },
    ShaderPresetTitle,
    ShaderPresetDesc,
    NoisePresetTitle,
    NoisePresetDesc,
    NoiseOctaveRow(usize),
    DimensionRow(usize),
}

/// Floating preset dropdown list rendered above the option rows.
#[derive(Clone, Debug)]
pub struct PresetDropdown {
    pub kind: PresetKind,
    pub rect: [f32; 4],
    pub item_h: f32,
    pub scroll: f32,
    pub target_scroll: f32,
    pub max_scroll: f32,
    pub anchor: [f32; 4],
}

impl PresetDropdown {
    pub fn open(kind: PresetKind, anchor: [f32; 4]) -> Self {
        Self {
            kind,
            rect: [0.0; 4],
            item_h: 18.0,
            scroll: 0.0,
            target_scroll: 0.0,
            max_scroll: 0.0,
            anchor,
        }
    }

    /// Computes clamped popup bounds and renders the preset list.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        draw: &mut dyn DrawContext,
        screen_size: [f32; 2],
        mouse: [f32; 2],
        items: &[(String, bool, bool)], // (display_label, selected, marked_deleted)
    ) {
        let [sw, sh] = screen_size;
        let max_item_w = items
            .iter()
            .map(|(label, _, _)| draw.text_width(&strip_formatting(label)))
            .fold(0.0f32, f32::max);
        let w = self
            .anchor[2]
            .max(max_item_w + 14.0)
            .max(150.0)
            .min((sw - 12.0).max(120.0));
        let max_h = ((sh - 40.0).min(180.0)).max(self.item_h + 4.0);
        let content_h = items.len() as f32 * self.item_h + 4.0;
        let h = content_h.min(max_h);
        self.max_scroll = (content_h - h).max(0.0);
        self.target_scroll = self.target_scroll.clamp(0.0, self.max_scroll);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);

        let x = self.anchor[0].clamp(4.0, (sw - w - 4.0).max(4.0)).floor();
        let y = if self.anchor[1] + self.anchor[3] + h + 4.0 <= sh {
            self.anchor[1] + self.anchor[3] + 1.0
        } else {
            (self.anchor[1] - h - 1.0).max(26.0)
        }
        .floor();
        self.rect = [x, y, w, h];

        draw.fill([x + 2.0, y + 2.0, w, h], 0x8800_0000);
        draw.fill(self.rect, 0xF014_1414);
        draw_border(draw, self.rect, 0xFFAA_AAAA);

        let clipped = draw.push_clip([x + 1.0, y + 1.0, w - 2.0, h - 2.0]).is_ok();
        for (i, (label, selected, deleted)) in items.iter().enumerate() {
            let iy = y + 2.0 + i as f32 * self.item_h - self.scroll;
            if iy + self.item_h < y || iy > y + h {
                continue;
            }
            let r = [x + 2.0, iy, w - 4.0, self.item_h];
            let hov = mouse[0] >= r[0]
                && mouse[0] <= r[0] + r[2]
                && mouse[1] >= r[1]
                && mouse[1] <= r[1] + r[3]
                && mouse[1] >= y
                && mouse[1] <= y + h;
            if *selected {
                draw.fill(r, 0xAA3B_5E8C);
            } else if hov {
                draw.fill(r, 0x66FF_FFFF);
            }
            let col = if *deleted {
                0xFFFF_7777
            } else if *selected {
                0xFFFF_FFFF
            } else {
                0xFFDD_DDDD
            };
            draw_formatted_text(draw, label, [r[0] + 5.0, r[1] + 5.0], col, true);
        }
        if clipped {
            let _ = draw.pop_clip();
        }
    }

    /// Returns the item index clicked at `mouse`, if inside the popup list.
    pub fn hit_item(&self, mouse: [f32; 2], count: usize) -> Option<usize> {
        let [x, y, w, h] = self.rect;
        if mouse[0] < x || mouse[0] > x + w || mouse[1] < y || mouse[1] > y + h {
            return None;
        }
        let local_y = mouse[1] - (y + 2.0) + self.scroll;
        if local_y < 0.0 {
            return None;
        }
        let idx = (local_y / self.item_h).floor() as usize;
        (idx < count).then_some(idx)
    }
}

fn draw_border(draw: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
    draw.fill([r[0], r[1], r[2], 1.0], argb);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], argb);
    draw.fill([r[0], r[1], 1.0, r[3]], argb);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], argb);
}

/// Formats one preset entry label for the dropdown/selector box.
pub fn format_preset_label(
    title: &str,
    editable: bool,
    marked_deleted: bool,
    untitled: &str,
) -> String {
    let base = if title.trim().is_empty() {
        format!("§7{untitled}§r")
    } else if !editable {
        format!("{title} §7(built-in)§r")
    } else {
        title.to_owned()
    };
    if marked_deleted {
        format!("§c[X] §r{base}")
    } else {
        base
    }
}

/// Duplicates the currently selected shader preset, inserts it at index 0, and selects it.
pub fn duplicate_shader_preset(
    cfg: &mut CloudConfig,
    copy_of_pattern: &str,
    deleted: &mut HashSet<usize>,
) {
    let Some(cur) = cfg.presets.get(cfg.selected_preset).cloned() else {
        return;
    };
    let title = if copy_of_pattern.contains("%s") {
        copy_of_pattern.replacen("%s", &strip_formatting(&cur.title), 1)
    } else {
        format!("Copy of {}", cur.title)
    };
    let copy = NamedShaderPreset {
        key: None,
        title,
        description: cur.description,
        editable: true,
        preset: cur.preset,
    };
    cfg.presets.insert(0, copy);
    // Shift pending delete indices by +1 because we inserted at 0.
    let shifted: HashSet<usize> = deleted.iter().map(|&idx| idx + 1).collect();
    *deleted = shifted;
    cfg.selected_preset = 0;
    cfg.sync_from_selected_presets();
}

/// Duplicates the currently selected noise preset, inserts it at index 0, and selects it.
pub fn duplicate_noise_preset(
    cfg: &mut CloudConfig,
    copy_of_pattern: &str,
    deleted: &mut HashSet<usize>,
) {
    let Some(cur) = cfg.noise_presets.get(cfg.selected_noise_preset).cloned() else {
        return;
    };
    let title = if copy_of_pattern.contains("%s") {
        copy_of_pattern.replacen("%s", &strip_formatting(&cur.title), 1)
    } else {
        format!("Copy of {}", cur.title)
    };
    let copy = NamedNoisePreset {
        key: None,
        title,
        description: cur.description,
        editable: true,
        octaves: cur.octaves,
    };
    cfg.noise_presets.insert(0, copy);
    let shifted: HashSet<usize> = deleted.iter().map(|&idx| idx + 1).collect();
    *deleted = shifted;
    cfg.selected_noise_preset = 0;
    cfg.sync_from_selected_presets();
}

/// Prunes shader/noise presets marked for deletion upon saving (matching `onSave` in upstream).
pub fn prune_deleted_presets(
    cfg: &mut CloudConfig,
    deleted_shaders: &mut HashSet<usize>,
    deleted_noises: &mut HashSet<usize>,
) {
    if !deleted_shaders.is_empty() && cfg.presets.len() > 1 {
        let mut new_selected = 0usize;
        let mut kept = Vec::with_capacity(cfg.presets.len());
        for (i, p) in cfg.presets.drain(..).enumerate() {
            if deleted_shaders.contains(&i) && p.editable {
                continue;
            }
            if i == cfg.selected_preset {
                new_selected = kept.len();
            }
            kept.push(p);
        }
        if !kept.is_empty() {
            cfg.presets = kept;
            cfg.selected_preset = new_selected.min(cfg.presets.len() - 1);
        }
        deleted_shaders.clear();
    }

    if !deleted_noises.is_empty() && cfg.noise_presets.len() > 1 {
        let mut new_selected = 0usize;
        let mut kept = Vec::with_capacity(cfg.noise_presets.len());
        for (i, p) in cfg.noise_presets.drain(..).enumerate() {
            if deleted_noises.contains(&i) && p.editable {
                continue;
            }
            if i == cfg.selected_noise_preset {
                new_selected = kept.len();
            }
            kept.push(p);
        }
        if !kept.is_empty() {
            cfg.noise_presets = kept;
            cfg.selected_noise_preset = new_selected.min(cfg.noise_presets.len() - 1);
        }
        deleted_noises.clear();
    }

    cfg.sync_from_selected_presets();
}

/// Validates and applies edited octave rows to the selected editable noise preset.
/// Returns `Ok(())` when valid, or `Err(message)` for the `Issues` group.
pub fn apply_noise_rows(cfg: &mut CloudConfig, rows: &[String]) -> Result<(), String> {
    let parsed = parse_octave_rows(rows)?;
    if let Some(entry) = cfg.noise_presets.get_mut(cfg.selected_noise_preset) {
        if entry.editable {
            entry.octaves = parsed.clone();
            cfg.noise_octaves = parsed;
        }
    }
    Ok(())
}

/// Reads editable octave rows from the selected noise preset.
pub fn read_noise_rows(cfg: &CloudConfig) -> Vec<String> {
    cfg.noise_presets
        .get(cfg.selected_noise_preset)
        .map(|p| format_octave_rows(&p.octaves))
        .unwrap_or_else(|| vec!["-1, 0, 1, 2".into()])
}

/// Validates a Minecraft dimension type identifier (`namespace:path`).
pub fn is_valid_dimension_id(raw: &str) -> bool {
    let s = raw.trim();
    let Some((ns, path)) = s.split_once(':') else {
        return false;
    };
    if ns.is_empty() || path.is_empty() {
        return false;
    }
    let ns_ok = ns
        .bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.'));
    let path_ok = path
        .bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b'/'));
    ns_ok && path_ok
}

/// Filters editable dimension text rows into distinct valid dimension IDs on `cfg`.
pub fn sync_dimension_rows(cfg: &mut CloudConfig, rows: &[String]) {
    let mut out = Vec::new();
    for row in rows {
        let trimmed = row.trim();
        if is_valid_dimension_id(trimmed) && !out.iter().any(|existing: &String| existing == trimmed)
        {
            out.push(trimmed.to_owned());
        }
    }
    cfg.enabled_dimensions = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn octave_parser_matches_upstream_rules() {
        let valid = vec!["-1, 0, 1, 2".into(), "-2, 0, 2".into()];
        let parsed = parse_octave_rows(&valid).expect("valid octaves");
        assert_eq!(parsed, vec![vec![-1, 0, 1, 2], vec![-2, 0, 2]]);
        assert_eq!(format_octave_rows(&parsed), valid);

        assert!(parse_octave_rows(&[]).is_err());
        assert!(parse_octave_rows(&["".into()]).is_err());
        assert!(parse_octave_rows(&["1, abc".into()]).is_err());
        assert!(parse_octave_rows(&["99".into()]).is_err());
    }

    #[test]
    fn preset_duplicate_remove_and_prune_work_cleanly() {
        let mut cfg = CloudConfig::default();
        let initial_len = cfg.presets.len();
        let mut del_s = HashSet::new();
        let mut del_n = HashSet::new();

        // Select built-in preset #1 (Soft Voxels Lite V1, read-only), then duplicate it.
        cfg.selected_preset = 1;
        cfg.sync_from_selected_presets();
        assert!(!cfg.presets[1].editable);

        duplicate_shader_preset(&mut cfg, "Copy of %s", &mut del_s);
        assert_eq!(cfg.presets.len(), initial_len + 1);
        assert_eq!(cfg.selected_preset, 0);
        assert!(cfg.presets[0].editable);
        assert_eq!(cfg.presets[0].title, "Copy of Soft Voxels Lite V1");

        // Mark duplicate for deletion and prune on save.
        del_s.insert(0);
        prune_deleted_presets(&mut cfg, &mut del_s, &mut del_n);
        assert_eq!(cfg.presets.len(), initial_len);
        assert!(del_s.is_empty());
    }

    #[test]
    fn dimension_id_validation_and_dedup() {
        assert!(is_valid_dimension_id("minecraft:overworld"));
        assert!(is_valid_dimension_id("aether:the_aether"));
        assert!(!is_valid_dimension_id("overworld"));
        assert!(!is_valid_dimension_id("minecraft:"));
        assert!(!is_valid_dimension_id(":overworld"));
        assert!(!is_valid_dimension_id("Minecraft:Overworld"));

        let mut cfg = CloudConfig::default();
        sync_dimension_rows(
            &mut cfg,
            &[
                "minecraft:overworld".into(),
                "invalid".into(),
                "minecraft:overworld".into(),
                "mod:sky_realm".into(),
            ],
        );
        assert_eq!(
            cfg.enabled_dimensions,
            vec!["minecraft:overworld", "mod:sky_realm"]
        );
    }

    #[test]
    fn reset_all_restores_builtin_noise_presets_and_original_octaves() {
        let mut cfg = CloudConfig::default();
        let original_octaves = cfg.noise_presets[0].octaves.clone();
        let mut deleted = HashSet::new();

        // Edit Default noise preset octaves and duplicate it.
        apply_noise_rows(&mut cfg, &["0".into(), "1, 2".into()]).expect("valid custom octaves");
        assert_ne!(cfg.noise_presets[0].octaves, original_octaves);
        duplicate_noise_preset(&mut cfg, "Copy of %s", &mut deleted);
        assert_eq!(cfg.noise_presets.len(), 6);

        // Save to JSON and reload (simulating persistence before Reset).
        let json = crate::config_io::serialize_config(&cfg);
        let reloaded = crate::config_io::deserialize_config(&json).expect("valid json");
        assert_eq!(reloaded.noise_presets.len(), 6);

        // Shift+Reset resets to CloudConfig::default(), restoring all 5 built-in noise presets
        // and exact original octaves.
        let reset = CloudConfig::default();
        assert_eq!(reset.noise_presets.len(), 5);
        assert_eq!(reset.selected_noise_preset, 0);
        assert_eq!(reset.noise_presets[0].octaves, original_octaves);
        assert_eq!(reset.noise_octaves, original_octaves);
        assert_eq!(
            read_noise_rows(&reset),
            vec!["-1, 0, 1, 2", "-2, -1, 0, 1, 2", "-2, 0, 1, 2", "0, 1, 2"]
        );
    }
}
