//! Which window lies where: the first arrangement, keeping it, showing and hiding windows.
use crate::tuning;
use egui_dock::{DockState, NodeIndex, NodePath, TabPath};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A docked tab: a view of the world, or a window by its id. `tools` and `options` are the
/// editor's own, all others come from `panels::all()`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Tab {
    View(u32),
    Window(String),
}
impl Tab {
    pub fn is_view(&self) -> bool {
        matches!(self, Tab::View(_))
    }
}
fn w(id: &str) -> Tab {
    Tab::Window(id.to_owned())
}

/// The share of the upper windows at the right, and what it was at first.
const UPPER: f32 = 0.52;
const UPPER_ONCE: f32 = 0.36;
/// The arrangement for a screen of `size` points: as much of it for the world as the windows
/// leave, and nothing cut off.
pub fn first(size: egui::Vec2) -> DockState<Tab> {
    let part = |points: f32, of: f32| (points / of.max(1.0)).clamp(0.05, 0.7);
    let left = part(tuning::OPTIONS_WIDTH, size.x).min(0.3);
    let right = part(tuning::DOCK_WIDTH, size.x * (1.0 - left)).min(0.34);
    let mut dock = DockState::new(vec![Tab::View(0)]);
    let main = dock.main_surface_mut();
    let [world, _] = main.split_left(NodeIndex::root(), left, vec![w("options")]);
    let [_, right] = main.split_right(world, 1.0 - right, vec![w("palette"), w("clipboard"), w("blueprints")]);
    main.split_below(right, UPPER, vec![w("history"), w("world"), w("target")]);
    dock
}
pub fn save(dock: &DockState<Tab>) -> Value {
    serde_json::to_value(dock).unwrap_or_default()
}
/// Rectangles not drawn yet are infinite, which JSON writes as null.
fn finite(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, v) in o.iter_mut() {
                if v.is_null() && ["x", "y"].contains(&k.as_str()) {
                    *v = 0.0.into();
                }
                finite(v);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(finite),
        _ => {}
    }
}
/// A saved arrangement, without windows that no longer exist and views that are gone.
pub fn load(v: &Value, exists: impl Fn(&Tab) -> bool) -> Option<DockState<Tab>> {
    let mut v = v.clone();
    finite(&mut v);
    let mut dock: DockState<Tab> = serde_json::from_value(v).ok()?;
    dock.retain_tabs(|t| exists(t));
    // Nobody moved it: it goes along with the new share.
    for n in dock.main_surface_mut().iter_mut() {
        if let egui_dock::Node::Vertical(s) = n && (s.fraction - UPPER_ONCE).abs() < 1e-5 {
            s.fraction = UPPER;
        }
    }
    (dock.main_surface().tabs().any(Tab::is_view)).then_some(dock)
}
pub fn shown(dock: &DockState<Tab>, id: &str) -> bool {
    dock.find_tab(&w(id)).is_some()
}
/// A lone view, and the tool options alone, say who they are without a tab over them. After a
/// change of the window's width by `grown` the sides keep theirs, and the world takes the rest.
pub fn arrange(dock: &mut DockState<Tab>, grown: f32) {
    for (_, leaf) in dock.iter_leaves_mut() {
        leaf.tab_bar_hidden = matches!(leaf.tabs.as_slice(), [Tab::View(_)]) || matches!(leaf.tabs.as_slice(), [Tab::Window(id)] if id == "options");
    }
    if (grown - 1.0).abs() < 1e-4 {
        return;
    }
    let main = dock.main_surface_mut();
    let views = |main: &egui_dock::Tree<Tab>, n: NodeIndex| {
        let mut stack = vec![n];
        while let Some(n) = stack.pop().filter(|n| n.0 < main.len()) {
            match &main[n] {
                egui_dock::Node::Leaf(l) if l.tabs.iter().any(|t| matches!(t, Tab::View(_))) => return true,
                egui_dock::Node::Vertical(_) | egui_dock::Node::Horizontal(_) => stack.extend([n.left(), n.right()]),
                _ => {}
            }
        }
        false
    };
    // Each split along the width from the root down, as long as it holds the world.
    let (mut at, mut grown) = (NodeIndex::root(), grown);
    while at.0 < main.len() {
        let (left, right) = (views(main, at.left()), views(main, at.right()));
        match &mut main[at] {
            egui_dock::Node::Horizontal(s) => {
                let old = s.fraction;
                if left {
                    s.fraction = (1.0 - (1.0 - old) / grown).clamp(0.2, 0.95);
                } else if right {
                    s.fraction = (old / grown).clamp(0.05, 0.8);
                }
                let part = |f: f32| if left { f } else { 1.0 - f };
                grown *= part(s.fraction) / part(old).max(1e-3);
            }
            egui_dock::Node::Vertical(_) => {}
            _ => return,
        }
        at = if left { at.left() } else if right { at.right() } else { return };
    }
}
/// Windows that like to lie together: one that is shown again joins the first of these.
const TOGETHER: [&[&str]; 4] = [&["create_entity", "edit_entity"], &["options", "masks"], &["palette", "clipboard", "blueprints", "inventory", "active", "custom_tools", "materials"], &["history", "world", "target"]];

pub fn toggle(dock: &mut DockState<Tab>, id: &str) {
    if let Some(at) = dock.find_tab(&w(id)) {
        dock.remove_tab(at);
    } else {
        show(dock, id);
    }
}
pub fn show(dock: &mut DockState<Tab>, id: &str) {
    if let Some(at) = dock.find_tab(&w(id)) {
        let _ = dock.set_active_tab(at);
        return;
    }
    let near = TOGETHER.iter().find(|g| g.contains(&id)).and_then(|g| g.iter().find_map(|n| dock.find_tab(&w(n))));
    match near {
        Some(TabPath { surface, node, .. }) => {
            if let Ok(leaf) = dock.leaf_mut(NodePath { surface, node }) {
                leaf.append_tab(w(id));
            }
        }
        None => {
            let s = dock.add_window(vec![w(id)]);
            if let Some(s) = dock.get_window_state_mut(s) {
                s.set_position(egui::pos2(420.0, 160.0)).set_size(if ["blueprints", "keybinds", "custom_tools"].contains(&id) { egui::vec2(640.0, 460.0) } else { egui::vec2(380.0, 420.0) });
            }
        }
    }
}
/// A new view beside the ones there are.
pub fn add_view(dock: &mut DockState<Tab>, id: u32) {
    let Some(at) = dock.find_tab_from(Tab::is_view) else { return };
    if let Ok(leaf) = dock.leaf_mut(NodePath { surface: at.surface, node: at.node }) {
        leaf.append_tab(Tab::View(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_arrangement_survives_as_text() {
        let mut d = first(egui::vec2(1280.0, 720.0));
        toggle(&mut d, "history");
        assert!(!shown(&d, "history"));
        show(&mut d, "style");
        let text = save(&d).to_string();
        let back = load(&serde_json::from_str(&text).unwrap(), |t| *t != w("palette")).expect("readable");
        assert!(shown(&back, "style") && shown(&back, "world") && !shown(&back, "palette") && !shown(&back, "history"));
        toggle(&mut d, "history");
        assert!(shown(&d, "history"));
    }
}
