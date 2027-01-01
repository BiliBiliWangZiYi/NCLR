//! Map instance selection per (world source, dimension).

use serde::{Deserialize, Serialize};

/// The surface layer key.
pub const SURFACE_LAYER: i32 = i32::MAX;
/// The "full cave" layer key (whole column, used by the nether and full cave mode).
pub const FULL_CAVE_LAYER: i32 = i32::MIN;

/// The default map instance id.
pub const DEFAULT_MAP_ID: &str = "default";
/// Fallback map instance id when spawn coordinates are unavailable.
pub const UNKNOWN_MAP_ID: &str = "unknown";

/// How a dimension picks its active map instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionMode {
    /// One map for everything (`default`).
    #[default]
    Single,
    /// The player picks a map and confirms it on the map screen.
    Manual,
    /// Map keyed by the dimension's spawn chunk block `(x >> 6, y >> 6, z >> 6)`.
    WorldSpawn,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapMeta {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: u64,
    /// The spawn bucket this map was auto-bound to, when it is a spawn-keyed map.
    #[serde(default)]
    pub spawn_key: Option<[i32; 3]>,
}

impl MapMeta {
    pub fn new(id: &str, name: &str, created_at: u64) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            created_at,
            spawn_key: None,
        }
    }
}

fn default_map() -> Vec<MapMeta> {
    vec![MapMeta::new(DEFAULT_MAP_ID, "Default", 0)]
}

fn default_selected() -> Option<String> {
    Some(DEFAULT_MAP_ID.to_owned())
}

fn default_cave_depth() -> u8 {
    30
}

/// `dimension.json` of a (source, dimension).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DimensionConfig {
    pub maps: Vec<MapMeta>,
    pub selected: Option<String>,
    pub mode: SelectionMode,
    /// 0 off, 1 on, 2 full (cave mode type stored per dimension).
    pub cave_mode_type: u8,
    /// The configured cave mode top Y; `None` means the default/automatic one.
    pub cave_mode_start: Option<i32>,
    pub cave_mode_depth: u8,
    /// Whether the currently selected map was confirmed for this world (manual mode).
    pub confirmed: bool,
    /// Whether the cave layer shown is forced to the surface.
    pub surface_only: bool,
}

impl Default for DimensionConfig {
    fn default() -> Self {
        Self {
            maps: default_map(),
            selected: default_selected(),
            mode: SelectionMode::Single,
            cave_mode_type: 0,
            cave_mode_start: None,
            cave_mode_depth: default_cave_depth(),
            confirmed: true,
            surface_only: false,
        }
    }
}

impl DimensionConfig {
    /// Ensure there is at least one map, valid single-segment sanitized IDs, valid selection,
    /// and clamped cave parameters.
    pub fn ensure(&mut self) {
        let mut seen = std::collections::HashSet::new();
        let mut cleaned = Vec::with_capacity(self.maps.len());
        let old_selected = self.selected.clone();
        let mut remapped_selected: Option<String> = None;
        for mut meta in self.maps.drain(..) {
            let safe_id = crate::identity::sanitize_component(&meta.id);
            if seen.insert(safe_id.clone()) {
                if old_selected.as_deref() == Some(meta.id.as_str()) {
                    remapped_selected = Some(safe_id.clone());
                }
                meta.id = safe_id;
                cleaned.push(meta);
            }
        }
        self.maps = cleaned;
        if self.maps.is_empty() {
            self.maps.push(MapMeta::new(DEFAULT_MAP_ID, "Default", 0));
        }
        self.selected = remapped_selected.or_else(|| {
            self.selected
                .clone()
                .filter(|id| self.maps.iter().any(|m| &m.id == id))
        });
        if self.selected.is_none() {
            self.selected = Some(self.maps[0].id.clone());
        }
        self.cave_mode_type = self.cave_mode_type.min(2);
        self.cave_mode_depth = self.cave_mode_depth.clamp(4, 64);
    }

    /// The selected map id after [`Self::ensure`].
    pub fn map_id(&self) -> &str {
        self.selected.as_deref().unwrap_or(DEFAULT_MAP_ID)
    }

    /// The selected map's display name.
    pub fn map_name(&self) -> &str {
        self.selected
            .as_ref()
            .and_then(|id| self.maps.iter().find(|m| &m.id == id))
            .map(|m| m.name.as_str())
            .unwrap_or("Default")
    }

    pub fn map_mut(&mut self, id: &str) -> Option<&mut MapMeta> {
        self.maps.iter_mut().find(|m| m.id == id)
    }

    /// Add a map instance if its id is new.
    pub fn add_map(&mut self, meta: MapMeta) {
        if let Some(existing) = self.maps.iter_mut().find(|m| m.id == meta.id) {
            *existing = meta;
        } else {
            self.maps.push(meta);
        }
    }

    pub fn map_id_for_spawn(spawn: [i32; 3]) -> String {
        format!(
            "spawn_{}_{}_{}",
            spawn[0] >> 6,
            spawn[1] >> 6,
            spawn[2] >> 6
        )
    }

    /// Pick the map for the current mode; returns the map id to use without changing the selection
    /// for manual mode (the screen asks there).
    pub fn automatic_map_id(
        &self,
        spawn: Option<[i32; 3]>,
        server_level_id: Option<i32>,
    ) -> String {
        match self.mode {
            SelectionMode::Single => self.map_id().to_owned(),
            SelectionMode::WorldSpawn => match spawn {
                Some(s) => Self::map_id_for_spawn(s),
                None => UNKNOWN_MAP_ID.to_owned(),
            },
            SelectionMode::Manual => match server_level_id {
                Some(id) => format!("level_{id}"),
                None => self.map_id().to_owned(),
            },
        }
    }

    #[cfg(test)]
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_else(|_| b"{}".to_vec())
    }

    #[cfg(test)]
    pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_repairs_empty_or_invalid_selection() {
        let mut cfg = DimensionConfig {
            maps: Vec::new(),
            selected: Some("nope".to_owned()),
            ..DimensionConfig::default()
        };
        cfg.ensure();
        assert_eq!(cfg.maps.len(), 1);
        assert_eq!(cfg.map_id(), DEFAULT_MAP_ID);
        cfg.selected = None;
        cfg.ensure();
        assert_eq!(cfg.map_id(), DEFAULT_MAP_ID);
    }

    #[test]
    fn spawn_key_rounds_down() {
        assert_eq!(
            DimensionConfig::map_id_for_spawn([0, 64, -1]),
            "spawn_0_1_-1"
        );
        assert_eq!(
            DimensionConfig::map_id_for_spawn([127, -65, 64]),
            "spawn_1_-2_1"
        );
    }

    #[test]
    fn automatic_mode_chooses_expected_ids() {
        let mut cfg = DimensionConfig {
            mode: SelectionMode::Single,
            selected: Some(DEFAULT_MAP_ID.to_owned()),
            ..DimensionConfig::default()
        };
        assert_eq!(
            cfg.automatic_map_id(Some([100, 64, 100]), None),
            DEFAULT_MAP_ID
        );
        cfg.mode = SelectionMode::WorldSpawn;
        assert_eq!(
            cfg.automatic_map_id(Some([100, 64, 100]), None),
            "spawn_1_1_1"
        );
        assert_eq!(cfg.automatic_map_id(None, None), UNKNOWN_MAP_ID);
        cfg.mode = SelectionMode::Manual;
        assert_eq!(
            cfg.automatic_map_id(Some([100, 64, 100]), Some(7)),
            "level_7"
        );
    }

    #[test]
    fn json_round_trip_fills_defaults() {
        let mut cfg = DimensionConfig::default();
        cfg.add_map(MapMeta::new("level_7", "Creative", 123));
        cfg.mode = SelectionMode::Manual;
        let back = DimensionConfig::from_json(&cfg.to_json()).unwrap();
        assert_eq!(back, cfg);
        let partial: DimensionConfig = serde_json::from_str(r#"{"selected":"default"}"#).unwrap();
        assert!(partial.maps.len() == 1);
        assert_eq!(partial.cave_mode_depth, 30);
    }

    #[test]
    fn ensure_sanitizes_dedups_ids_remaps_selected_and_clamps_cave() {
        let mut cfg = DimensionConfig {
            maps: vec![
                MapMeta::new("../evil", "Evil", 1),
                MapMeta::new("../evil", "Dup", 2),
                MapMeta::new("second", "Second", 3),
            ],
            selected: Some("../evil".to_owned()),
            cave_mode_type: 99,
            cave_mode_depth: 2,
            ..DimensionConfig::default()
        };
        cfg.ensure();
        assert_eq!(cfg.maps.len(), 2);
        assert!(!cfg.maps[0].id.contains('/'));
        assert!(!cfg.maps[0].id.contains(".."));
        assert_eq!(cfg.maps[1].id, "second");
        assert_eq!(cfg.selected.as_deref(), Some(cfg.maps[0].id.as_str()));
        assert_eq!(cfg.cave_mode_type, 2);
        assert_eq!(cfg.cave_mode_depth, 4);

        cfg.cave_mode_depth = 200;
        cfg.ensure();
        assert_eq!(cfg.cave_mode_depth, 64);
    }
}
