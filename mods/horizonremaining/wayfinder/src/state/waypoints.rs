//! Waypoint persistence, scaling, deathpoints, cleanup, and chat waypoint sharing.

use std::time::{Duration, Instant};

use mod_api::ClientHost;

use crate::identity;
use crate::model::selection::{DEFAULT_MAP_ID, DimensionConfig};
use crate::model::waypoint::{Waypoint, WaypointFile, WaypointKind, WaypointSet};
use crate::store;

use super::{AtlasState, PendingChatWaypoint, now_millis};

impl AtlasState {
    /// Load the waypoint file for (source, sub-world = selected map, dimension) when changed.
    pub fn ensure_waypoints(&mut self, host: &dyn ClientHost) {
        let Some(source) = &self.source else {
            return;
        };
        let subworld = self.dim_config.map_id().to_owned();
        let key = (
            source.folder.clone(),
            subworld.clone(),
            self.dim_folder.clone(),
        );
        if self.waypoint_key.as_ref() == Some(&key) {
            return;
        }
        self.save_waypoints(host, true);
        let path = identity::waypoints_path(&key.0, &key.1, &key.2);
        let file: WaypointFile = match store::read_json(host, &path) {
            Some(f) => f,
            None => {
                // Distinguish "file missing" from "file corrupt": only back up when the file
                // exists but could not be parsed, so a missing file stays silent.
                if let Some(bytes) = store::read_bytes(host, &path) {
                    let backup_path = format!("{path}.corrupt");
                    if store::write_bytes(host, &backup_path, &bytes).is_ok() {
                        let msg = crate::i18n::tr_args(
                            host,
                            "wayfinder.msg.waypoints_corrupt_backup",
                            "Corrupt waypoints file backed up to {0}",
                            &[&backup_path],
                        );
                        self.set_error(msg);
                    }
                }
                WaypointFile::default()
            }
        };
        self.waypoint_file = file;
        self.waypoint_key = Some(key);
        self.waypoints_dirty = false;
        self.bump_waypoints_rev();
        self.waypoint_ui.selected = None;
        self.waypoint_ui.editing = None;
    }

    pub fn save_waypoints(&mut self, host: &dyn ClientHost, force: bool) {
        if !self.waypoints_dirty {
            return;
        }
        if !force
            && let Some(at) = self.last_waypoint_save
            && at.elapsed().as_secs() < 2
        {
            return;
        }
        let Some((folder, subworld, dim)) = self.waypoint_key.clone() else {
            return;
        };
        let path = identity::waypoints_path(&folder, &subworld, &dim);
        // Temporary waypoints are session-only; never persist them.
        let mut to_save = self.waypoint_file.clone();
        for set in &mut to_save.sets {
            set.waypoints
                .retain(|wp| wp.kind != WaypointKind::Temporary);
        }
        let ok = store::write_json(host, &path, &to_save);
        self.last_waypoint_save = Some(Instant::now());
        if ok {
            self.waypoints_dirty = false;
        }
    }

    pub fn refresh_paired_waypoints(&mut self, host: &dyn ClientHost) {
        let Some(source) = &self.source else {
            self.paired_waypoints = WaypointFile::default();
            self.paired_dim_tag = None;
            return;
        };
        let (paired_dim, ratio) = match self.dimension.as_str() {
            "minecraft:the_nether" => ("minecraft:overworld", 1.0 / 8.0),
            "minecraft:overworld" => ("minecraft:the_nether", 8.0),
            _ => {
                self.paired_waypoints = WaypointFile::default();
                self.paired_dim_tag = None;
                self.paired_dim_scale_ratio = 1.0;
                return;
            }
        };
        let paired_folder = identity::dimension_folder(paired_dim);
        let dim_cfg = store::read_json::<DimensionConfig>(
            host,
            &identity::dimension_config_path(&source.folder, &paired_folder),
        );
        let subworld = dim_cfg
            .as_ref()
            .and_then(|c| c.selected.as_deref())
            .unwrap_or(DEFAULT_MAP_ID);
        let path = identity::waypoints_path(&source.folder, subworld, &paired_folder);
        self.paired_waypoints = store::read_json(host, &path).unwrap_or_default();
        self.paired_dim_scale_ratio = ratio;
        self.paired_dim_tag = Some(identity::dimension_short_tag(paired_dim));
        self.bump_waypoints_rev();
    }

    /// Waypoints scaled into the current live dimension with distance culling applied to local
    /// waypoints (used for 3D world markers and the minimap).
    pub fn scaled_waypoints_iter(
        &self,
    ) -> impl Iterator<Item = (f64, f64, &Waypoint, Option<&'static str>)> + '_ {
        self.scaled_waypoints_iter_inner(true)
    }

    /// Waypoints scaled into the current live dimension WITHOUT culling local waypoints by
    /// `waypoint_distance_world` (used for the world map and side drawer).
    pub fn scaled_waypoints_for_map_iter(
        &self,
    ) -> impl Iterator<Item = (f64, f64, &Waypoint, Option<&'static str>)> + '_ {
        self.scaled_waypoints_iter_inner(false)
    }

    fn scaled_waypoints_iter_inner(
        &self,
        cull_distance: bool,
    ) -> impl Iterator<Item = (f64, f64, &Waypoint, Option<&'static str>)> + '_ {
        let all_sets = self.settings.waypoints_all_sets;
        let show_disabled = self.settings.show_disabled_waypoints;
        let current_name = self.waypoint_file.current_set.as_str();
        let live = self
            .waypoint_file
            .sets
            .iter()
            .filter(move |set| all_sets || set.name == current_name)
            .flat_map(|set| set.waypoints.iter())
            .filter(move |wp| show_disabled || !wp.disabled)
            .filter(move |wp| !cull_distance || self.waypoint_render_visible(wp))
            .map(|wp| (wp.x as f64 + 0.5, wp.z as f64 + 0.5, wp, None));
        let scaled = self.settings.waypoint_cross_dimension_scale && self.paired_dim_tag.is_some();
        let ratio = self.paired_dim_scale_ratio;
        let paired_tag = self.paired_dim_tag;
        let paired_current = self.paired_waypoints.current_set.as_str();
        let player = self.capture.player.map(|p| p.pos);
        let distance_world = self.settings.waypoint_distance_world;
        let paired = self
            .paired_waypoints
            .sets
            .iter()
            .filter(move |set| scaled && (all_sets || set.name == paired_current))
            .flat_map(|set| set.waypoints.iter())
            .filter(move |wp| show_disabled || !wp.disabled)
            .filter_map(move |wp| {
                let wx = (wp.x as f64 + 0.5) * ratio;
                let wz = (wp.z as f64 + 0.5) * ratio;
                if cull_distance
                    && !wp.destination
                    && wp.visibility == crate::model::waypoint::WaypointVisibility::Local
                    && let Some(player) = player
                {
                    let dx = wx - player[0];
                    let dz = wz - player[2];
                    if (dx * dx + dz * dz).sqrt() as f32 > distance_world {
                        return None;
                    }
                }
                Some((wx, wz, wp, paired_tag))
            });
        live.chain(paired)
    }

    /// Waypoints listed in the world-map side drawer for the dimension being viewed.
    pub fn side_panel_waypoints(&self) -> Vec<(f64, f64, &Waypoint, Option<&'static str>)> {
        if self.is_viewing_live_dimension() {
            return self.scaled_waypoints_for_map_iter().collect();
        }
        let all_sets = self.settings.waypoints_all_sets;
        let show_disabled = self.settings.show_disabled_waypoints;
        let current_name = self.viewed_waypoints.current_set.as_str();
        self.viewed_waypoints
            .sets
            .iter()
            .filter(move |set| all_sets || set.name == current_name)
            .flat_map(|set| set.waypoints.iter())
            .filter(move |wp| show_disabled || !wp.disabled)
            .map(|wp| (wp.x as f64 + 0.5, wp.z as f64 + 0.5, wp, None))
            .collect()
    }

    pub fn mark_waypoints_dirty(&mut self) {
        self.waypoints_dirty = true;
        self.bump_waypoints_rev();
    }

    /// Record a deathpoint (global skull waypoint) at `pos`.
    pub fn add_deathpoint(&mut self, host: &dyn ClientHost, pos: [i32; 3]) {
        if self.source.is_none() {
            return;
        }
        let mut removed_any = false;
        // Old deathpoints become "Old deathpoint" entries, or are removed depending on settings.
        for set in &mut self.waypoint_file.sets {
            let mut kept = Vec::with_capacity(set.waypoints.len());
            for mut wp in set.waypoints.drain(..) {
                if wp.kind == WaypointKind::Death {
                    if self.settings.keep_old_deathpoints {
                        wp.kind = WaypointKind::OldDeath;
                        wp.name =
                            crate::i18n::tr(host, "wayfinder.ui.old_deathpoint", "Old deathpoint");
                        wp.initials = "D".to_owned();
                        wp.destination = true;
                        kept.push(wp);
                    } else {
                        removed_any = true;
                    }
                } else {
                    kept.push(wp);
                }
            }
            set.waypoints = kept;
        }
        if removed_any {
            self.waypoint_ui.selected = None;
            self.waypoint_ui.editing = None;
            self.waypoint_ui.delete_armed = None;
        }
        let mut wp = Waypoint::death(pos[0], pos[1], pos[2], now_millis());
        wp.name = crate::i18n::tr(host, "wayfinder.ui.deathpoint", "Deathpoint");
        self.waypoint_file.current_set().waypoints.push(wp);
        self.mark_waypoints_dirty();
        self.save_waypoints(host, true);
    }

    /// Whether a waypoint passes the draw-distance rule (local waypoints are hidden past the
    /// configured world draw distance unless marked as a destination; global ones are always shown).
    pub fn waypoint_render_visible(&self, wp: &Waypoint) -> bool {
        if wp.destination || wp.visibility != crate::model::waypoint::WaypointVisibility::Local {
            return true;
        }
        let Some(player) = self.capture.player else {
            return true;
        };
        let dx = (wp.x as f64 + 0.5) - player.pos[0];
        let dz = (wp.z as f64 + 0.5) - player.pos[2];
        let dist = (dx * dx + dz * dz).sqrt() as f32;
        dist <= self.settings.waypoint_distance_world
    }

    /// Waypoints to draw now: visible in the current set(s), respecting disabled and distance,
    /// without allocating a list per frame.
    pub fn waypoints_for_render_iter(&self) -> impl Iterator<Item = &Waypoint> + '_ {
        let all_sets = self.settings.waypoints_all_sets;
        let show_disabled = self.settings.show_disabled_waypoints;
        let current_name = self.waypoint_file.current_set.as_str();
        self.waypoint_file
            .sets
            .iter()
            .filter(move |set| all_sets || set.name == current_name)
            .flat_map(|set| set.waypoints.iter())
            .filter(move |wp| show_disabled || !wp.disabled)
            .filter(move |wp| self.waypoint_render_visible(wp))
    }

    /// Handle a chat line using Wayfinder's waypoint share format (`wayfinder-wp:`).
    pub fn on_chat_received(&mut self, host: &mut dyn ClientHost, line: &str) {
        if self.source.is_none() || self.settings.chat_waypoint_mode == 0 {
            return;
        }
        let text: String = {
            let mut out = String::with_capacity(line.len());
            let mut chars = line.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '§' {
                    chars.next();
                } else {
                    out.push(c);
                }
            }
            out
        };
        let Some((mut wp, target_dim)) = crate::model::waypoint::parse_share_text(&text) else {
            return;
        };
        if wp.name.is_empty() {
            wp.name = crate::i18n::tr(host, "wayfinder.ui.default_waypoint", "Waypoint");
        }
        let target_dim_folder = target_dim.as_deref().map(identity::dimension_folder);
        let dim_folder = target_dim_folder.unwrap_or_else(|| self.dim_folder.clone());
        wp.created_at = now_millis();

        // Deduplicate against pending chat shares and existing waypoints BEFORE rate-limiting
        // so echoing our own `Share` command never triggers spam warnings or duplicate prompts.
        let dup_pending = self.pending_chat_waypoints.iter().any(|p| {
            p.dim_folder == dim_folder
                && p.wp.x == wp.x
                && p.wp.y == wp.y
                && p.wp.z == wp.z
                && p.wp.name == wp.name
        });
        if dup_pending {
            return;
        }
        if dim_folder == self.dim_folder {
            let dup_local = self
                .waypoint_file
                .sets
                .iter()
                .flat_map(|s| s.waypoints.iter())
                .any(|w| w.x == wp.x && w.y == wp.y && w.z == wp.z && w.name == wp.name);
            if dup_local {
                return;
            }
        }

        // Rate-limit incoming shares so a player or server cannot flood the waypoint list.
        const CHAT_WP_WINDOW: Duration = Duration::from_secs(10);
        const CHAT_WP_MAX: u32 = 5;
        let now = Instant::now();
        let in_window = self
            .chat_wp_window
            .map(|at| now.duration_since(at) < CHAT_WP_WINDOW)
            .unwrap_or(false);
        if in_window {
            if self.chat_wp_window_count >= CHAT_WP_MAX {
                let msg = crate::i18n::tr(
                    host,
                    "wayfinder.msg.rate_limit",
                    "Ignoring shared waypoint: message rate limit reached",
                );
                self.waypoint_ui.set_message(msg);
                return;
            }
            self.chat_wp_window_count += 1;
        } else {
            self.chat_wp_window = Some(now);
            self.chat_wp_window_count = 1;
        }

        if self.settings.chat_waypoint_mode >= 2 {
            self.add_received_waypoint(host, &dim_folder, wp);
        } else {
            const MAX_PENDING_CHAT: usize = 8;
            if self.pending_chat_waypoints.len() >= MAX_PENDING_CHAT {
                self.pending_chat_waypoints.remove(0);
            }
            let label = wp.label().to_owned();
            let ys = if wp.y_included {
                wp.y.to_string()
            } else {
                "~".to_owned()
            };
            let (xs, zs) = (wp.x.to_string(), wp.z.to_string());
            self.pending_chat_waypoints
                .push(PendingChatWaypoint { dim_folder, wp });
            let msg = crate::i18n::tr_args(
                host,
                "wayfinder.msg.shared_waiting",
                "Shared waypoint waiting: {0} ({1} {2} {3})",
                &[&label, &xs, &ys, &zs],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(msg.clone()));
            self.waypoint_ui.set_message(msg);
        }
    }

    /// Add a waypoint received from chat to `dim_folder`'s current set, deduplicating by position and name.
    pub fn add_received_waypoint(&mut self, host: &dyn ClientHost, dim_folder: &str, wp: Waypoint) {
        const MAX_WPS_PER_SET: usize = 1000;
        let (x, y, z) = (wp.x, wp.y, wp.z);
        let name = wp.name.clone();
        let ys = if wp.y_included {
            y.to_string()
        } else {
            "~".to_owned()
        };
        let (xs, zs) = (x.to_string(), z.to_string());
        if dim_folder != self.dim_folder {
            let allowed_dim = self
                .available_dimensions
                .iter()
                .find(|d| identity::dimension_folder(d) == dim_folder)
                .cloned();
            let Some(dim_id) = allowed_dim else {
                let msg = crate::i18n::tr(
                    host,
                    "wayfinder.msg.invalid_dimension",
                    "Ignoring shared waypoint: unknown dimension",
                );
                self.set_error(msg);
                return;
            };
            if let Some(source_folder) = self.source.as_ref().map(|s| s.folder.clone()) {
                let dim_cfg = store::read_json::<DimensionConfig>(
                    host,
                    &identity::dimension_config_path(&source_folder, dim_folder),
                );
                let subworld = dim_cfg
                    .as_ref()
                    .and_then(|c| c.selected.as_deref())
                    .unwrap_or(DEFAULT_MAP_ID);
                let path = identity::waypoints_path(&source_folder, subworld, dim_folder);
                let mut other: WaypointFile = store::read_json(host, &path).unwrap_or_default();
                let exists = other
                    .sets
                    .iter()
                    .flat_map(|s| s.waypoints.iter())
                    .any(|w| w.x == x && w.y == y && w.z == z && w.name == name);
                if !exists {
                    let set = other.current_set();
                    if set.waypoints.len() >= MAX_WPS_PER_SET {
                        return;
                    }
                    set.waypoints.push(wp);
                    if !store::write_json(host, &path, &other) {
                        let msg = crate::i18n::tr(
                            host,
                            "wayfinder.msg.save_failed",
                            "Could not save waypoints",
                        );
                        self.set_error(msg);
                        return;
                    }
                    if !self.is_viewing_live_dimension() && dim_folder == self.viewed_dim_folder {
                        self.viewed_waypoints = other;
                    }
                    self.refresh_paired_waypoints(host);
                    let dim_label = identity::dimension_label_tr(host, &dim_id);
                    let msg = crate::i18n::tr_args(
                        host,
                        "wayfinder.msg.received_dim",
                        "Waypoint received ({0}): {1} {2} {3} {4}",
                        &[&dim_label, &name, &xs, &ys, &zs],
                    );
                    self.waypoint_ui.set_message(msg);
                }
            }
            return;
        }
        let exists = self
            .waypoint_file
            .sets
            .iter()
            .flat_map(|s| s.waypoints.iter())
            .any(|w| w.x == x && w.y == y && w.z == z && w.name == name);
        if exists {
            return;
        }
        if self
            .waypoint_file
            .get_set(&self.waypoint_file.current_set)
            .is_none()
        {
            self.waypoint_file
                .sets
                .push(WaypointSet::new(&self.waypoint_file.current_set));
        }
        if self.waypoint_file.current_set().waypoints.len() >= MAX_WPS_PER_SET {
            return;
        }
        self.waypoint_file.current_set().waypoints.push(wp);
        self.mark_waypoints_dirty();
        self.save_waypoints(host, true);
        let msg = crate::i18n::tr_args(
            host,
            "wayfinder.msg.received",
            "Waypoint received: {0} {1} {2} {3}",
            &[&name, &xs, &ys, &zs],
        );
        self.waypoint_ui.set_message(msg);
    }

    /// Confirm a pending shared waypoint from the chat prompt.
    pub fn accept_pending_chat_waypoint(&mut self, host: &dyn ClientHost, index: usize) {
        if index >= self.pending_chat_waypoints.len() {
            return;
        }
        let pending = self.pending_chat_waypoints.remove(index);
        self.add_received_waypoint(host, &pending.dim_folder, pending.wp);
    }

    /// Dismiss a pending shared waypoint from the chat prompt.
    pub fn dismiss_pending_chat_waypoint(&mut self, index: usize) {
        if index < self.pending_chat_waypoints.len() {
            self.pending_chat_waypoints.remove(index);
        }
    }

    pub(super) fn cleanup_reached_waypoints(&mut self) -> (bool, bool) {
        let Some(player) = self.capture.player else {
            return (false, false);
        };
        if !player.alive {
            return (false, false);
        }
        let delete_death = self.settings.delete_reached_deathpoints;
        let now = now_millis();
        // Grace period so newly created temporary/death waypoints aren't deleted immediately;
        // for deathpoints, measure grace from respawn time rather than death time.
        const SAFE_MS: u64 = 5000;
        let respawned_at = self.respawned_at.unwrap_or(0);
        let mut changed_any = false;
        let mut changed_persistent = false;
        for set in &mut self.waypoint_file.sets {
            set.waypoints.retain(|wp| {
                let reached = match wp.kind {
                    WaypointKind::Temporary => true,
                    WaypointKind::Death => delete_death,
                    WaypointKind::Normal | WaypointKind::OldDeath => false,
                };
                if !reached {
                    return true;
                }
                let grace_base = if wp.kind == WaypointKind::Death {
                    respawned_at.max(wp.created_at)
                } else {
                    wp.created_at
                };
                if grace_base > 0 && now.saturating_sub(grace_base) < SAFE_MS {
                    return true;
                }
                let dx = (wp.x as f64 + 0.5) - player.pos[0];
                let dy = if wp.y_included {
                    (wp.y as f64 + 0.5) - player.pos[1]
                } else {
                    0.0
                };
                let dz = (wp.z as f64 + 0.5) - player.pos[2];
                let close = dx * dx + dy * dy + dz * dz < 4.0 * 4.0;
                if close {
                    changed_any = true;
                    if wp.kind != WaypointKind::Temporary {
                        changed_persistent = true;
                    }
                    false
                } else {
                    true
                }
            });
        }
        if changed_any {
            self.bump_waypoints_rev();
            self.waypoint_ui.selected = None;
            self.waypoint_ui.editing = None;
            self.waypoint_ui.delete_armed = None;
        }
        (changed_any, changed_persistent)
    }
}
