//! Mouse, scroll, keyboard, and text input handling for the waypoint browser/editor screen.

use std::time::Instant;

use mod_api::{ClientHost, Flow};

use crate::model::waypoint::{COLOR_VALUES, WaypointSet, WaypointVisibility};
use crate::state::{AtlasState, gui_size};
use crate::ui::{
    Pending, ScreenMode, WaypointEdit, handle_text_field_key, hit, push_text_field_char, translate,
};

use super::layout::{
    ROW_H, TEXT_FIELDS, details_action_rects, edit_action_rects, layout, model_edit_rects,
};
use super::{cycle_set, filtered_indices};

fn leave_waypoints_screen(st: &mut AtlasState) {
    st.waypoint_ui.reset_transient();
    if st.waypoint_ui.return_to_map {
        st.screen_mode = ScreenMode::Map;
    } else {
        st.pending = Pending::CloseScreen;
    }
}

pub fn mouse_pressed(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    mouse: [f32; 2],
    button: i32,
    _modifiers: u32,
) -> Flow {
    let [gw, gh] = gui_size(host);
    let l = layout(gw as f32, gh as f32);
    if crate::ui::chat_prompt_click(host, st, mouse, gw as f32, gh as f32, button) {
        return Flow::Cancel;
    }
    if button != 0 {
        return Flow::Continue;
    }

    // Clicking outside the card closes the overlay when there are no unsaved edits open.
    if !hit(l.card, mouse) {
        if st.waypoint_ui.editing.is_none() && !st.waypoint_ui.set_rename_editing {
            leave_waypoints_screen(st);
        }
        return Flow::Cancel;
    }

    if hit(l.close_btn, mouse) {
        leave_waypoints_screen(st);
        return Flow::Cancel;
    }

    // Top-level set bar buttons.
    if hit(l.prev_set, mouse) {
        st.waypoint_ui.set_rename_editing = false;
        cycle_set(host, st, -1);
        return Flow::Cancel;
    }
    if hit(l.next_set, mouse) {
        st.waypoint_ui.set_rename_editing = false;
        cycle_set(host, st, 1);
        return Flow::Cancel;
    }
    if hit(l.new_set, mouse) {
        st.waypoint_ui.set_rename_editing = false;
        let mut n = st.waypoint_file.sets.len() + 1;
        let name = loop {
            let ns = n.to_string();
            let candidate =
                crate::i18n::tr_args(host, "wayfinder.ui.set_default_name", "Set {0}", &[&ns]);
            if st.waypoint_file.get_set(&candidate).is_none() {
                break candidate;
            }
            n += 1;
        };
        st.waypoint_file.sets.push(WaypointSet::new(&name));
        st.waypoint_file.current_set = name.clone();
        st.waypoint_ui.selected = None;
        st.waypoint_ui.editing = None;
        st.waypoint_ui.delete_armed = None;
        st.waypoint_ui.set_delete_armed = false;
        st.waypoint_ui.select_all = false;
        st.waypoint_ui.cursor = 0;
        st.mark_waypoints_dirty();
        st.save_waypoints(host, true);
        let msg = crate::i18n::tr_args(
            host,
            "wayfinder.msg.set_created",
            "Created set {0}",
            &[&name],
        );
        st.waypoint_ui.set_message(msg);
        return Flow::Cancel;
    }
    if hit(l.rename_set, mouse) {
        if st.waypoint_ui.set_rename_editing {
            commit_set_rename(host, st);
        } else {
            st.waypoint_ui.set_rename_editing = true;
            st.waypoint_ui.set_rename_text = st.waypoint_file.current_set.clone();
            st.waypoint_ui.cursor = st.waypoint_ui.set_rename_text.chars().count();
            st.waypoint_ui.cursor_blink_at = Some(Instant::now());
            st.waypoint_ui.filter_focus = false;
            st.waypoint_ui.select_all = false;
        }
        return Flow::Cancel;
    }
    if st.waypoint_ui.set_rename_editing {
        let field_rect = super::layout::set_rename_field_rect(&l);
        if hit(field_rect, mouse) {
            return Flow::Cancel;
        }
        st.waypoint_ui.set_rename_editing = false;
        st.waypoint_ui.select_all = false;
    }
    if hit(l.delete_set, mouse) && st.waypoint_file.sets.len() > 1 {
        if !st.waypoint_ui.set_delete_armed {
            st.waypoint_ui.set_delete_armed = true;
            let msg = translate(
                host,
                "wayfinder.msg.delete_set_confirm",
                "Click - again to delete set",
            );
            st.waypoint_ui.set_message(msg);
        } else {
            let cur = st.waypoint_file.current_set.clone();
            st.waypoint_file.sets.retain(|s| s.name != cur);
            st.waypoint_file.current_set = st
                .waypoint_file
                .sets
                .first()
                .map(|s| s.name.clone())
                .unwrap_or_else(|| translate(host, "wayfinder.ui.default_set", "Default"));
            st.waypoint_ui.selected = None;
            st.waypoint_ui.editing = None;
            st.waypoint_ui.delete_armed = None;
            st.waypoint_ui.set_delete_armed = false;
            st.waypoint_ui.select_all = false;
            st.waypoint_ui.cursor = 0;
            st.mark_waypoints_dirty();
            st.save_waypoints(host, true);
            let msg = crate::i18n::tr_args(
                host,
                "wayfinder.msg.set_deleted",
                "Deleted set {0}",
                &[&cur],
            );
            st.waypoint_ui.set_message(msg);
        }
        return Flow::Cancel;
    }
    st.waypoint_ui.set_delete_armed = false;

    if !st.waypoint_ui.filter.is_empty() && hit(l.filter_clear_btn, mouse) {
        st.waypoint_ui.filter.clear();
        st.waypoint_ui.cursor = 0;
        st.waypoint_ui.select_all = false;
        st.waypoint_ui.scroll = 0.0;
        st.waypoint_ui.cursor_blink_at = Some(Instant::now());
        return Flow::Cancel;
    }
    if hit(l.filter, mouse) {
        st.waypoint_ui.set_rename_editing = false;
        st.waypoint_ui.filter_focus = true;
        st.waypoint_ui.cursor = st.waypoint_ui.filter.chars().count();
        st.waypoint_ui.cursor_blink_at = Some(Instant::now());
        st.waypoint_ui.select_all = false;
        return Flow::Cancel;
    }
    if hit(l.sort_btn, mouse) {
        st.waypoint_ui.sort_mode = (st.waypoint_ui.sort_mode + 1) % 4;
        st.waypoint_ui.select_all = false;
        return Flow::Cancel;
    }
    if hit(l.btn_new, mouse) {
        let set_name = st.waypoint_file.current_set.clone();
        let (x, y, z) = st
            .capture
            .player
            .map(|p| {
                (
                    p.pos[0].floor() as i32,
                    p.pos[1].floor() as i32,
                    p.pos[2].floor() as i32,
                )
            })
            .unwrap_or((0, 64, 0));
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        st.waypoint_ui.selected = None;
        st.waypoint_ui.delete_armed = None;
        st.waypoint_ui.editing = Some(WaypointEdit::new_for_creation(
            set_name,
            x,
            y,
            z,
            crate::model::waypoint::random_color(seed),
        ));
        st.waypoint_ui.filter_focus = false;
        st.waypoint_ui.select_all = false;
        st.waypoint_ui.cursor = 0;
        st.waypoint_ui.cursor_blink_at = Some(Instant::now());
        return Flow::Cancel;
    }
    if hit(l.btn_settings, mouse) {
        st.pending = Pending::CloseThenModSettings;
        return Flow::Cancel;
    }
    if hit(l.btn_back, mouse) {
        leave_waypoints_screen(st);
        return Flow::Cancel;
    }
    if hit(l.btn_share, mouse) {
        share_requested(host, st);
        return Flow::Cancel;
    }
    if hit(l.btn_delete, mouse) {
        delete_requested(host, st);
        return Flow::Cancel;
    }
    if hit(l.btn_teleport, mouse) {
        teleport_requested(host, st);
        return Flow::Cancel;
    }

    // List rows.
    if hit(l.list, mouse) {
        st.waypoint_ui.filter_focus = false;
        st.waypoint_ui.select_all = false;
        let indices = filtered_indices(st);
        let row = ((mouse[1] - l.list[1] + st.waypoint_ui.scroll * ROW_H) / ROW_H).floor() as isize;
        if row >= 0 && (row as usize) < indices.len() {
            let actual = indices[row as usize];
            let set_name = st.waypoint_file.current_set.clone();
            if let Some(wp) = st
                .waypoint_file
                .get_set(&set_name)
                .and_then(|s| s.waypoints.get(actual))
                .cloned()
            {
                let edit = WaypointEdit::from_wp(set_name, Some(actual), wp);
                st.waypoint_ui.cursor = edit.field_text(edit.field).chars().count();
                st.waypoint_ui.cursor_blink_at = Some(Instant::now());
                st.waypoint_ui.selected = Some(actual);
                st.waypoint_ui.editing = Some(edit);
                st.waypoint_ui.delete_armed = None;
            }
        }
        return Flow::Cancel;
    }

    // Right panel editor controls.
    if st.waypoint_ui.editing.is_some() {
        let rects = model_edit_rects(&l);
        if hit(rects.tilde_btn, mouse) {
            if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                if edit.y_text.trim() == "~" {
                    edit.y_text = edit.wp.y.to_string();
                } else {
                    edit.y_text = "~".to_owned();
                }
                if edit.field == 3 {
                    st.waypoint_ui.cursor = edit.y_text.chars().count();
                }
            }
            st.waypoint_ui.filter_focus = false;
            st.waypoint_ui.select_all = false;
            st.waypoint_ui.cursor_blink_at = Some(Instant::now());
            return Flow::Cancel;
        }
        for (rect, idx) in &rects.fields {
            let hit_rect = if *idx == 3 { rects.y_field } else { *rect };
            if hit(hit_rect, mouse) {
                if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                    edit.field = *idx;
                    st.waypoint_ui.cursor = edit.field_text(*idx).chars().count();
                }
                st.waypoint_ui.filter_focus = false;
                st.waypoint_ui.select_all = false;
                st.waypoint_ui.cursor_blink_at = Some(Instant::now());
                return Flow::Cancel;
            }
        }
        for (idx, &sw_rect) in rects.color_swatches.iter().enumerate() {
            if hit(sw_rect, mouse) {
                if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                    edit.wp.color = COLOR_VALUES[idx];
                }
                st.waypoint_ui.filter_focus = false;
                return Flow::Cancel;
            }
        }
        if hit(rects.visibility, mouse) {
            if let Some(edit) = st.waypoint_ui.editing.as_mut()
                && !edit.wp.kind.is_death()
            {
                edit.wp.visibility = match edit.wp.visibility {
                    WaypointVisibility::Local => WaypointVisibility::Global,
                    WaypointVisibility::Global => WaypointVisibility::Local,
                };
            }
            st.waypoint_ui.filter_focus = false;
            return Flow::Cancel;
        }
        if hit(rects.disabled, mouse) {
            if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                edit.wp.disabled = !edit.wp.disabled;
            }
            st.waypoint_ui.filter_focus = false;
            return Flow::Cancel;
        }
        if hit(rects.rotate, mouse) {
            if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                edit.wp.rotate_on_tp = !edit.wp.rotate_on_tp;
            }
            st.waypoint_ui.filter_focus = false;
            return Flow::Cancel;
        }
        let has_error = st
            .waypoint_ui
            .editing
            .as_ref()
            .is_some_and(|e| e.error.is_some());
        let (save_btn, cancel_btn, delete_btn) = edit_action_rects(&l, has_error);
        if hit(save_btn, mouse) {
            save_edit(host, st);
            return Flow::Cancel;
        }
        if hit(cancel_btn, mouse) {
            st.waypoint_ui.editing = None;
            st.waypoint_ui.delete_armed = None;
            st.waypoint_ui.filter_focus = false;
            st.waypoint_ui.select_all = false;
            st.waypoint_ui.cursor = 0;
            return Flow::Cancel;
        }
        let has_index = st
            .waypoint_ui
            .editing
            .as_ref()
            .and_then(|e| e.index)
            .is_some();
        if has_index && hit(delete_btn, mouse) {
            delete_requested(host, st);
            return Flow::Cancel;
        }
    } else if let Some(selected) = st.waypoint_ui.selected {
        let compact = l.card[3] < 280.0;
        let (d_edit, d_tp, d_share) = details_action_rects(&l, compact);
        if hit(d_edit, mouse) {
            let set_name = st.waypoint_file.current_set.clone();
            if let Some(wp) = st
                .waypoint_file
                .get_set(&set_name)
                .and_then(|s| s.waypoints.get(selected))
                .cloned()
            {
                let edit = WaypointEdit::from_wp(set_name, Some(selected), wp);
                st.waypoint_ui.cursor = edit.field_text(edit.field).chars().count();
                st.waypoint_ui.cursor_blink_at = Some(Instant::now());
                st.waypoint_ui.editing = Some(edit);
                st.waypoint_ui.filter_focus = false;
            }
            return Flow::Cancel;
        }
        if hit(d_tp, mouse) {
            teleport_requested(host, st);
            return Flow::Cancel;
        }
        if hit(d_share, mouse) {
            share_requested(host, st);
            return Flow::Cancel;
        }
    }
    Flow::Cancel
}

fn save_edit(host: &dyn ClientHost, st: &mut AtlasState) {
    let Some(edit) = st.waypoint_ui.editing.clone() else {
        return;
    };
    let mut working = edit.clone();
    if let Err(err) = working.apply_texts() {
        if let Some(edit) = st.waypoint_ui.editing.as_mut() {
            edit.error = Some(err.to_owned());
        }
        return;
    }
    let mut wp = working.wp;
    if wp.name.trim().is_empty() {
        let xs = wp.x.to_string();
        let ys = wp.y.to_string();
        let zs = wp.z.to_string();
        wp.name = crate::i18n::tr_args(
            host,
            "wayfinder.ui.waypoint_default_name",
            "WP {0} {1} {2}",
            &[&xs, &ys, &zs],
        );
    }
    if wp.initials.trim().is_empty() {
        wp.initials = crate::model::waypoint::default_initials(&wp.name);
    } else {
        wp.initials = wp.initials.chars().take(3).collect();
    }
    let set_name = edit.set;
    if st.waypoint_file.get_set(&set_name).is_none() {
        st.waypoint_file.sets.push(WaypointSet::new(&set_name));
    }
    let mut new_index = None;
    if let Some(set) = st.waypoint_file.get_set_mut(&set_name) {
        match edit.index {
            Some(index) if index < set.waypoints.len() => {
                set.waypoints[index] = wp;
                new_index = Some(index);
            }
            _ => {
                set.waypoints.push(wp);
                new_index = set.waypoints.len().checked_sub(1);
            }
        }
    }
    st.waypoint_ui.editing = None;
    st.waypoint_ui.selected = new_index;
    st.waypoint_ui.delete_armed = None;
    st.waypoint_ui.select_all = false;
    st.waypoint_ui.cursor = 0;
    st.mark_waypoints_dirty();
    st.save_waypoints(host, true);
    let msg = translate(host, "wayfinder.msg.waypoint_saved", "Waypoint saved");
    st.waypoint_ui.set_message(msg);
}

fn delete_requested(host: &dyn ClientHost, st: &mut AtlasState) {
    let target = if let Some(edit) = st.waypoint_ui.editing.as_ref() {
        edit.index.map(|i| (edit.set.clone(), i))
    } else {
        st.waypoint_ui
            .selected
            .map(|i| (st.waypoint_file.current_set.clone(), i))
    };
    let Some((set_name, index)) = target else {
        if st.waypoint_ui.editing.is_some() {
            st.waypoint_ui.editing = None;
        }
        return;
    };
    let key = (set_name.clone(), index);
    if st.waypoint_ui.delete_armed.as_ref() != Some(&key) {
        st.waypoint_ui.delete_armed = Some(key);
        let msg = translate(
            host,
            "wayfinder.msg.delete_confirm",
            "Click Delete again to confirm",
        );
        st.waypoint_ui.set_message(msg);
        return;
    }
    if let Some(set) = st.waypoint_file.get_set_mut(&set_name)
        && index < set.waypoints.len()
    {
        let removed = set.waypoints.remove(index);
        let label = removed.label().to_owned();
        let msg = crate::i18n::tr_args(host, "wayfinder.msg.deleted", "Deleted \"{0}\"", &[&label]);
        st.waypoint_ui.set_message(msg);
    }
    st.waypoint_ui.editing = None;
    st.waypoint_ui.selected = None;
    st.waypoint_ui.delete_armed = None;
    st.waypoint_ui.cursor = 0;
    st.mark_waypoints_dirty();
    st.save_waypoints(host, true);
}

fn share_requested(host: &dyn ClientHost, st: &mut AtlasState) {
    let wp = if let Some(edit) = st.waypoint_ui.editing.clone() {
        let mut working = edit.clone();
        if let Err(err) = working.apply_texts() {
            if let Some(cur) = st.waypoint_ui.editing.as_mut() {
                cur.error = Some(err.to_owned());
            }
            return;
        }
        Some(working.wp)
    } else if let Some(selected) = st.waypoint_ui.selected {
        st.waypoint_file
            .get_set(&st.waypoint_file.current_set)
            .and_then(|s| s.waypoints.get(selected))
            .cloned()
    } else {
        None
    };
    let Some(wp) = wp else {
        return;
    };
    let message = crate::model::waypoint::share_text(&wp, &st.dimension);
    st.pending = Pending::SendChat(message);
    let msg = translate(
        host,
        "wayfinder.msg.shared_in_chat",
        "Shared waypoint in chat",
    );
    st.waypoint_ui.set_message(msg);
}

fn teleport_requested(host: &dyn ClientHost, st: &mut AtlasState) {
    let wp = if let Some(edit) = st.waypoint_ui.editing.clone() {
        let mut working = edit.clone();
        if let Err(err) = working.apply_texts() {
            if let Some(cur) = st.waypoint_ui.editing.as_mut() {
                cur.error = Some(err.to_owned());
            }
            return;
        }
        Some(working.wp)
    } else if let Some(selected) = st.waypoint_ui.selected {
        st.waypoint_file
            .get_set(&st.waypoint_file.current_set)
            .and_then(|s| s.waypoints.get(selected))
            .cloned()
    } else {
        None
    };
    let Some(wp) = wp else {
        return;
    };
    let cmd = st.teleport_command_for_waypoint(&wp);
    st.pending = Pending::SendChat(cmd);
    let ys = if wp.y_included {
        wp.y.to_string()
    } else {
        "~".to_owned()
    };
    let (xs, zs) = (wp.x.to_string(), wp.z.to_string());
    let msg = crate::i18n::tr_args(
        host,
        "wayfinder.msg.teleporting",
        "Teleporting to {0} {1} {2}",
        &[&xs, &ys, &zs],
    );
    st.waypoint_ui.set_message(msg);
}

pub fn mouse_released(
    _host: &dyn ClientHost,
    _st: &mut AtlasState,
    _mouse: [f32; 2],
    _button: i32,
    _modifiers: u32,
) -> Flow {
    Flow::Continue
}

pub fn mouse_dragged(
    _host: &dyn ClientHost,
    _st: &mut AtlasState,
    _delta: [f32; 2],
    _button: i32,
    _modifiers: u32,
) -> Flow {
    Flow::Continue
}

pub fn mouse_scrolled(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    scroll: [f64; 2],
    mouse: [f32; 2],
    _modifiers: u32,
) -> Flow {
    let [gw, gh] = gui_size(host);
    let l = layout(gw as f32, gh as f32);
    if hit(l.list, mouse) {
        let rows_visible = ((l.list[3] - 2.0) / ROW_H).floor().max(1.0) as usize;
        let max_scroll = filtered_indices(st).len().saturating_sub(rows_visible) as f32;
        st.waypoint_ui.scroll =
            (st.waypoint_ui.scroll - scroll[1] as f32 * 1.5).clamp(0.0, max_scroll.max(0.0));
        return Flow::Cancel;
    }
    Flow::Continue
}

fn field_max_and_filter(field: usize) -> (usize, fn(char) -> bool) {
    match field {
        0 => (64, |c| !c.is_control()),
        1 => (3, |c| !c.is_control()),
        2 | 4 => (9, |c| c.is_ascii_digit() || c == '-'),
        3 => (9, |c| c.is_ascii_digit() || c == '-' || c == '~'),
        _ => (6, |c| c.is_ascii_digit() || c == '-'),
    }
}

pub fn key_pressed(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    key: &str,
    _repeat: bool,
    modifiers: u32,
) -> Flow {
    let ctrl = modifiers & 2 != 0;
    let shift = modifiers & 1 != 0;
    if key == "key.keyboard.escape" {
        if st.waypoint_ui.set_rename_editing {
            st.waypoint_ui.set_rename_editing = false;
            st.waypoint_ui.select_all = false;
            return Flow::Cancel;
        }
        if st.waypoint_ui.filter_focus {
            st.waypoint_ui.filter_focus = false;
            st.waypoint_ui.select_all = false;
            return Flow::Cancel;
        }
        if st.waypoint_ui.editing.is_some() {
            st.waypoint_ui.editing = None;
            st.waypoint_ui.delete_armed = None;
            st.waypoint_ui.select_all = false;
            st.waypoint_ui.cursor = 0;
            return Flow::Cancel;
        }
        leave_waypoints_screen(st);
        return Flow::Cancel;
    }
    // Focus priority: set_rename_editing -> filter_focus -> editing.
    if st.waypoint_ui.set_rename_editing {
        if matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter") {
            commit_set_rename(host, st);
        } else {
            handle_text_field_key(
                host,
                &mut st.waypoint_ui.set_rename_text,
                &mut st.waypoint_ui.select_all,
                &mut st.waypoint_ui.cursor,
                &mut st.waypoint_ui.cursor_blink_at,
                key,
                ctrl,
                32,
                |c| !c.is_control(),
            );
        }
        return Flow::Cancel;
    }
    if st.waypoint_ui.filter_focus {
        handle_text_field_key(
            host,
            &mut st.waypoint_ui.filter,
            &mut st.waypoint_ui.select_all,
            &mut st.waypoint_ui.cursor,
            &mut st.waypoint_ui.cursor_blink_at,
            key,
            ctrl,
            48,
            |c| !c.is_control(),
        );
        return Flow::Cancel;
    }
    if st.waypoint_ui.editing.is_some() {
        match key {
            "key.keyboard.tab" => {
                if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                    edit.field = if shift {
                        (edit.field + TEXT_FIELDS - 1) % TEXT_FIELDS
                    } else {
                        (edit.field + 1) % TEXT_FIELDS
                    };
                    st.waypoint_ui.cursor = edit.field_text(edit.field).chars().count();
                }
                st.waypoint_ui.select_all = false;
                st.waypoint_ui.cursor_blink_at = Some(Instant::now());
                return Flow::Cancel;
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                save_edit(host, st);
                return Flow::Cancel;
            }
            _ => {
                if let Some(edit) = st.waypoint_ui.editing.as_mut() {
                    let field = edit.field;
                    let (max_chars, allow) = field_max_and_filter(field);
                    handle_text_field_key(
                        host,
                        edit.field_text_mut(field),
                        &mut st.waypoint_ui.select_all,
                        &mut st.waypoint_ui.cursor,
                        &mut st.waypoint_ui.cursor_blink_at,
                        key,
                        ctrl,
                        max_chars,
                        allow,
                    );
                    if field == 0 && edit.auto_initial {
                        edit.wp.initials = crate::model::waypoint::default_initials(&edit.wp.name);
                        if edit.wp.name.is_empty() {
                            edit.wp.initials.clear();
                        }
                    }
                }
                return Flow::Cancel;
            }
        }
    }
    if crate::ui::matches_mod_key(host, crate::keys::OPEN_MAP, key, "key.keyboard.m") {
        st.waypoint_ui.reset_transient();
        st.screen_mode = ScreenMode::Map;
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn char_typed(_host: &dyn ClientHost, st: &mut AtlasState, c: char, _modifiers: u32) -> Flow {
    // Focus priority: set_rename_editing -> filter_focus -> editing.
    if st.waypoint_ui.set_rename_editing {
        push_text_field_char(
            &mut st.waypoint_ui.set_rename_text,
            &mut st.waypoint_ui.select_all,
            &mut st.waypoint_ui.cursor,
            &mut st.waypoint_ui.cursor_blink_at,
            c,
            32,
            |ch| !ch.is_control(),
        );
        return Flow::Cancel;
    }
    if st.waypoint_ui.filter_focus {
        push_text_field_char(
            &mut st.waypoint_ui.filter,
            &mut st.waypoint_ui.select_all,
            &mut st.waypoint_ui.cursor,
            &mut st.waypoint_ui.cursor_blink_at,
            c,
            48,
            |ch| !ch.is_control(),
        );
        return Flow::Cancel;
    }
    if let Some(edit) = st.waypoint_ui.editing.as_mut() {
        let field = edit.field;
        if field == 3 {
            if c == '~' {
                edit.y_text = "~".to_owned();
                st.waypoint_ui.cursor = 1;
                st.waypoint_ui.select_all = false;
                st.waypoint_ui.cursor_blink_at = Some(Instant::now());
            } else if c.is_ascii_digit() || c == '-' {
                if st.waypoint_ui.select_all || edit.y_text == "~" {
                    edit.y_text.clear();
                    st.waypoint_ui.cursor = 0;
                    st.waypoint_ui.select_all = false;
                }
                push_text_field_char(
                    &mut edit.y_text,
                    &mut st.waypoint_ui.select_all,
                    &mut st.waypoint_ui.cursor,
                    &mut st.waypoint_ui.cursor_blink_at,
                    c,
                    9,
                    |ch| ch.is_ascii_digit() || ch == '-',
                );
            }
            return Flow::Cancel;
        }
        let (max_chars, allow) = field_max_and_filter(field);
        if push_text_field_char(
            edit.field_text_mut(field),
            &mut st.waypoint_ui.select_all,
            &mut st.waypoint_ui.cursor,
            &mut st.waypoint_ui.cursor_blink_at,
            c,
            max_chars,
            allow,
        ) {
            if field == 0 && edit.auto_initial {
                edit.wp.initials = edit
                    .wp
                    .name
                    .chars()
                    .find(|ch| ch.is_alphanumeric())
                    .map(|ch| ch.to_uppercase().collect::<String>())
                    .unwrap_or_default();
            } else if field == 1 {
                edit.auto_initial = false;
            }
        }
        return Flow::Cancel;
    }
    Flow::Continue
}

fn commit_set_rename(host: &dyn ClientHost, st: &mut AtlasState) {
    st.waypoint_ui.set_rename_editing = false;
    st.waypoint_ui.select_all = false;
    let name = st.waypoint_ui.set_rename_text.trim().to_owned();
    if name.is_empty() || name == st.waypoint_file.current_set {
        return;
    }
    if st.waypoint_file.get_set(&name).is_some() {
        let msg = translate(host, "wayfinder.msg.set_exists", "Set name already exists");
        st.waypoint_ui.set_message(msg);
        return;
    }
    let cur = st.waypoint_file.current_set.clone();
    if let Some(set) = st.waypoint_file.get_set_mut(&cur) {
        set.name = name.clone();
        st.waypoint_file.current_set = name.clone();
        if let Some(edit) = st.waypoint_ui.editing.as_mut()
            && edit.set == cur
        {
            edit.set = name.clone();
        }
        if let Some((ref mut armed_set, _)) = st.waypoint_ui.delete_armed
            && *armed_set == cur
        {
            *armed_set = name.clone();
        }
        st.mark_waypoints_dirty();
        st.save_waypoints(host, true);
        let msg = crate::i18n::tr_args(
            host,
            "wayfinder.msg.set_renamed",
            "Renamed set to {0}",
            &[&name],
        );
        st.waypoint_ui.set_message(msg);
    }
}
