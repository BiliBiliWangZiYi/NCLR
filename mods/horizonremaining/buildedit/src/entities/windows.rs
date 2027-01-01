//! The windows that make and edit entities, and the tool that takes them in the editor.
use crate::editor::form::Hint;
use crate::editor::form;
use super::hands::{Hands, with};
use super::{Kind, Pose, Seen, angles, floats, snbt, turned, uuid_text};
use crate::api::{Cx, Overlay, Panel, Phase, Pointer, Ray, Tool};
use crate::editor::{Wish, say, widgets, wish};
use crate::files::{self, Same, With, compound, text};
use crate::tuning::entities as t;
use crate::world::nbt::{Compound, Tag};
use egui::{Key, Modifiers, Ui};
use glam::DVec3;

pub const CREATE: &str = "create_entity";
pub const EDIT: &str = "edit_entity";
pub const TOOL: &str = "display_entity";
/// Takes the tool and shows a window; from normal play too, once the editor is open.
pub fn show(window: &'static str) {
    wish(Wish::Tool(TOOL));
    wish(Wish::Show(window));
}

// ---- fields ----

type Names = &'static [(&'static str, &'static str)];
const CONTEXTS: Names = &[
    ("none", "None"), ("fixed", "Fixed"), ("ground", "Ground"), ("gui", "GUI"), ("head", "Head"), ("firstperson_righthand", "First person, Right hand"),
    ("firstperson_lefthand", "First person, Left hand"), ("thirdperson_righthand", "Third person, Right hand"), ("thirdperson_lefthand", "Third person, Left hand"), ("on_shelf", "On shelf"),
];
const BILLBOARDS: Names = &[("fixed", "Fixed"), ("vertical", "Vertical"), ("horizontal", "Horizontal"), ("center", "Center")];
const ALIGNMENTS: Names = &[("center", "Center"), ("left", "Left"), ("right", "Right")];

fn pick(ui: &mut Ui, n: &mut Compound, key: &str, label: &str, all: Names) {
    let now = n.text(key).unwrap_or(all[0].0).to_owned();
    let shown = all.iter().find(|a| a.0 == now).map_or(now.as_str(), |a| a.1);
    form::combo(ui, label, shown, |ui| {
        for (id, name) in all {
            if crate::editor::form::chosen(ui, *id == now, *name).clicked() {
                n.put(key, text(*id));
            }
        }
    });
}
fn number(ui: &mut Ui, n: &mut Compound, key: &str, label: &str, or: f64, range: std::ops::RangeInclusive<f64>) {
    let mut v = n.number(key).unwrap_or(or);
    if widgets::slider(ui, &mut v, range, label).changed() {
        n.put(key, Tag::Float(v as f32));
    }
}
fn whole(ui: &mut Ui, n: &mut Compound, key: &str, label: &str, or: i32, range: std::ops::RangeInclusive<i32>) {
    let mut v = n.number(key).map_or(or, |v| v as i32);
    if form::Number::new(&mut v, range, label).hold().show(ui).changed() {
        n.put(key, Tag::Int(v));
    }
}
fn flag(ui: &mut Ui, n: &mut Compound, key: &str, label: &str) {
    let mut on = n.number(key).is_some_and(|v| v != 0.0);
    if form::check(ui, &mut on, label).changed() {
        n.put(key, Tag::Byte(on.into()));
    }
}
/// Three numbers in a row; true when one changed.
fn three(ui: &mut Ui, label: &str, v: &mut [f64; 3], speed: f64) -> bool {
    ui.label(label);
    ui.horizontal(|ui| { let id = ui.scope_id().with(("v", v.as_ptr() as usize)); v.iter_mut().enumerate().fold(false, |c, (i, v)| form::number_field(ui, id.with(i), 62.0, ["x", "y", "z", "w"][i.min(3)], v, -1e9..=1e9, speed).changed() || c) }).inner
}
/// An ARGB number as a colour.
fn color(ui: &mut Ui, n: &mut Compound, key: &str, label: &str, or: u32) {
    ui.horizontal(|ui| {
        let [a, r, g, b] = n.number(key).map_or(or, |v| v as i64 as u32).to_be_bytes();
        let mut c = [r, g, b, a];
        if ui.color_edit_button_srgba_unmultiplied(&mut c).changed() {
            n.put(key, Tag::Int(i32::from_be_bytes([c[3], c[0], c[1], c[2]])));
        }
        ui.label(label);
    });
}
/// What only this kind has.
fn own(ui: &mut Ui, cx: &mut Cx<'_>, kind: Kind, n: &mut Compound) {
    match kind {
        Kind::Item => {
            let ids: Vec<String> = cx.game.host().item_ids().iter().map(ToString::to_string).filter(|i| i != "minecraft:air").collect();
            let mut item = n.compound("item").cloned().unwrap_or_default();
            let now = item.text("id").unwrap_or("minecraft:stone").to_owned();
            ui.horizontal(|ui| {
                widgets::framed(ui, Some(&now), 26.0);
                let wide = (form::room(ui) - 90.0).max(80.0);
                let found = ui.allocate_ui(egui::vec2(wide, 28.0), |ui| widgets::items(ui, "display item", &now, &ids)).inner;
                if let Some(i) = found {
                    item = compound([("id", text(&*ids[i])), ("count", Tag::Int(1))]);
                    n.put("item", Tag::Compound(item.clone()));
                }
                if form::quiet(ui, "Held item").hint("Takes the item in your hand, with all its data.").clicked() {
                    match held(cx) {
                        Some(i) => n.put("item", Tag::Compound(i)),
                        None => say("There is no item in your hand"),
                    }
                }
            });
            let mut model = item.compound("components").and_then(|c| c.text("minecraft:item_model")).unwrap_or("").to_owned();
            form::row(ui, "Custom model", |ui| {
                if form::text(ui, "item model", &mut model, "minecraft:stone").hint("The model shown instead of the item's own, by its name in the resource pack.").changed() {
                    let mut c = item.compound("components").cloned().unwrap_or_default();
                    if model.trim().is_empty() {
                        c.remove("minecraft:item_model");
                    } else {
                        c.put("minecraft:item_model", text(model.trim()));
                    }
                    item.put("components", Tag::Compound(c));
                    n.put("item", Tag::Compound(item.clone()));
                }
            });
            form::row(ui, "From a list", |ui| {
                // Read anew after a while: packs change.
                static MODELS: std::sync::Mutex<Option<(std::time::Instant, Vec<String>)>> = std::sync::Mutex::new(None);
                let mut all = MODELS.lock().unwrap_or_else(|e| e.into_inner());
                let (_, all) = match &mut *all {
                    Some(a) if a.0.elapsed().as_secs() < 30 => a,
                    a => a.insert((std::time::Instant::now(), cx.game.item_models())),
                };
                let found = ui.scope(|ui| widgets::search(ui, "display model", if model.is_empty() { "None" } else { &model }, all));
                found.response.hint("All item models of the game and your resource packs. Those only a pack has come first.");
                if let Some(i) = found.inner {
                    let mut c = item.compound("components").cloned().unwrap_or_default();
                    c.put("minecraft:item_model", text(&*all[i]));
                    item.put("components", Tag::Compound(c));
                    n.put("item", Tag::Compound(item.clone()));
                }
            });
            pick(ui, n, "item_display", "Display context", CONTEXTS);
        }
        Kind::Block => {
            let states = cx.states.clone();
            let with = With { states: &states, upgrade: &Same };
            let mut s = files::held(n, "block_state").and_then(|b| files::state(&b, files::DATA_VERSION, &with).ok()).unwrap_or(0);
            let old = s;
            ui.horizontal(|ui| {
                widgets::slot(ui, cx, "display block", &mut s);
                ui.label(widgets::name(&states, s));
            });
            widgets::properties(ui, &states, &mut s);
            if s != old {
                n.put("block_state", Tag::Compound(files::state_nbt(&states.text(s))));
            }
        }
        Kind::Text => {
            let t = n.get("text").cloned().unwrap_or(text(""));
            if let Some(sprite) = t.compound().filter(|c| c.get("sprite").is_some()) {
                let mut c = sprite.clone();
                for (key, label, or) in [("sprite", "Sprite", "block/stone"), ("atlas", "Atlas", "minecraft:blocks")] {
                    let mut v = c.text(key).unwrap_or(or).to_owned();
                    ui.horizontal(|ui| {
                        ui.label(label);
                        if form::line(ui, key, egui::TextEdit::singleline(&mut v), 180.0).changed() {
                            c.put(key, text(&*v));
                        }
                    });
                }
                if &c != sprite {
                    n.put("text", Tag::Compound(c));
                }
            } else {
                // Plain words, or a text component as the game writes it.
                let mut v = t.text().map_or_else(|| snbt::value(&t), str::to_owned);
                if ui.add(egui::TextEdit::multiline(&mut v).id_salt("display text").desired_rows(2).desired_width(f32::INFINITY).hint_text("Text, or a component: {text:\"Hi\",color:\"gold\"}")).changed() {
                    let component = v.trim_start().starts_with(['{', '[']).then(|| snbt::any(&v).ok()).flatten();
                    n.put("text", component.unwrap_or_else(|| text(&*v)));
                }
            }
            color(ui, n, "background", "Background", 0x4000_0000);
            whole(ui, n, "line_width", "Line width", 200, 1..=1000);
            let mut seen = n.number("text_opacity").map_or(255, |v| v as i8 as u8);
            if form::Number::new(&mut seen, 0..=255, "Text opacity").hold().show(ui).changed() {
                n.put("text_opacity", Tag::Byte(seen as i8));
            }
            pick(ui, n, "alignment", "Alignment", ALIGNMENTS);
            ui.horizontal_wrapped(|ui| {
                flag(ui, n, "shadow", "Shadow");
                flag(ui, n, "see_through", "See through");
                flag(ui, n, "default_background", "Default background");
            });
        }
        Kind::Marker => {
            let mut data = n.compound("data").cloned().unwrap_or_default();
            let old = data.clone();
            let mut name = data.text("name").unwrap_or("").to_owned();
            ui.horizontal(|ui| {
                ui.label("Name");
                if form::line(ui, "marker name", egui::TextEdit::singleline(&mut name), 160.0).changed() {
                    data.put("name", text(&*name));
                }
            });
            if data.get("min").is_none() {
                if ui.button("Add bounds").hint("min and max in the marker's data; ~ counts from the marker").clicked() {
                    data.put("min", Tag::List(vec![text("~-1"); 3]));
                    data.put("max", Tag::List(vec![text("~1"); 3]));
                }
            } else {
                for key in ["min", "max"] {
                    let mut l: Vec<String> = data.list(key).unwrap_or_default().iter().map(|t| {
                        let t = t.compound().and_then(|c| c.get("")).unwrap_or(t);
                        t.text().map_or_else(|| t.number().unwrap_or(0.0).to_string(), str::to_owned)
                    }).collect();
                    l.resize(3, "~".into());
                    ui.horizontal(|ui| {
                        ui.label(key);
                        if l.iter_mut().enumerate().fold(false, |c, (i, v)| form::line(ui, (key, i), egui::TextEdit::singleline(v), 62.0).changed() || c) {
                            data.put(key, Tag::List(l.iter().map(|v| text(&**v)).collect()));
                        }
                    });
                }
            }
            if data != old {
                n.put("data", Tag::Compound(data));
            }
        }
        Kind::Interaction => {
            number(ui, n, "width", "Width", 1.0, 0.0..=8.0);
            number(ui, n, "height", "Height", 1.0, 0.0..=8.0);
            flag(ui, n, "response", "Response");
        }
    }
}
/// What all displays have.
fn shared(ui: &mut Ui, n: &mut Compound) {
    pick(ui, n, "billboard", "Billboard", BILLBOARDS);
    number(ui, n, "view_range", "View range", 1.0, 0.0..=8.0);
    number(ui, n, "width", "Culling width", 0.0, 0.0..=16.0);
    number(ui, n, "height", "Culling height", 0.0, 0.0..=16.0);
    whole(ui, n, "interpolation_duration", "Interpolation ticks", 0, 0..=100);
    whole(ui, n, "teleport_duration", "Teleport ticks", 0, 0..=59);
    let mut bright = n.compound("brightness").cloned();
    let mut on = bright.is_some();
    if form::check(ui, &mut on, "Brightness").hint("Off: the light of the place").changed() {
        bright = on.then(|| compound([("block", Tag::Int(15)), ("sky", Tag::Int(15))]));
    }
    if let Some(b) = &mut bright {
        whole(ui, b, "block", "Block light", 15, 0..=15);
        whole(ui, b, "sky", "Sky light", 15, 0..=15);
    }
    match bright {
        Some(b) => n.put("brightness", Tag::Compound(b)),
        None => _ = n.remove("brightness"),
    }
    whole_shadow(ui, n);
    ui.horizontal(|ui| {
        flag(ui, n, "Glowing", "Glowing");
        let mut c = (n.number("glow_color_override").unwrap_or(-1.0) as i64 as u32).to_be_bytes();
        let mut rgb = [c[1], c[2], c[3]];
        if ui.color_edit_button_srgb(&mut rgb).hint("Glow colour").changed() {
            c = [255, rgb[0], rgb[1], rgb[2]];
            n.put("glow_color_override", Tag::Int(i32::from_be_bytes(c)));
        }
    });
}
fn whole_shadow(ui: &mut Ui, n: &mut Compound) {
    let mut r = n.number("shadow_radius").unwrap_or(0.0);
    if form::Number::new(&mut r, 0.0..=64.0, "Shadow radius").hold().show(ui).changed() {
        n.put("shadow_radius", Tag::Float(r as f32));
    }
    number(ui, n, "shadow_strength", "Shadow strength", 1.0, 0.0..=8.0);
}
/// The item in the player's hand with its components.
fn held(cx: &mut Cx<'_>) -> Option<Compound> {
    let host = cx.game.host();
    let p = host.local_player()?;
    let slot = p.selected_slot(host)? as usize;
    let stack = p.inventory(host)?.get(slot)?.clone();
    let mut item = snbt::read(&host.item_to_snbt(&stack)?).ok()?;
    item.put("count", Tag::Int(1));
    Some(item)
}

// ---- making ----

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Of(Kind),
    Sprite,
}
pub struct Create {
    tab: Tab,
    drafts: Vec<Compound>,
}
impl Default for Create {
    fn default() -> Self {
        Self { tab: Tab::Of(Kind::Item), drafts: Vec::new() }
    }
}
const TABS: [(Tab, &str); 6] = [(Tab::Of(Kind::Item), "Item"), (Tab::Of(Kind::Block), "Block"), (Tab::Of(Kind::Text), "Text"), (Tab::Sprite, "Sprite"), (Tab::Of(Kind::Marker), "Marker"), (Tab::Of(Kind::Interaction), "Interaction")];
fn draft(tab: Tab, active: &str) -> Compound {
    match tab {
        Tab::Of(Kind::Item) => compound([("item", Tag::Compound(compound([("id", text("minecraft:stone")), ("count", Tag::Int(1))])))]),
        Tab::Of(Kind::Block) => {
            // Its middle at the entity's place, so it turns about itself.
            let mut n = compound([("block_state", Tag::Compound(files::state_nbt(active)))]);
            Pose { move_: DVec3::splat(-0.5), ..Pose::NONE }.put(&mut n);
            n
        }
        Tab::Of(Kind::Text) => compound([("text", text("Text")), ("billboard", text("center"))]),
        Tab::Sprite => compound([("text", Tag::Compound(compound([("type", text("object")), ("object", text("atlas")), ("atlas", text("minecraft:blocks")), ("sprite", text("block/stone"))]))), ("background", Tag::Int(0))]),
        Tab::Of(Kind::Marker) => compound([("data", Tag::Compound(Compound::default()))]),
        Tab::Of(Kind::Interaction) => compound([("width", Tag::Float(1.0)), ("height", Tag::Float(1.0)), ("response", Tag::Byte(1))]),
    }
}
/// The free block the camera looks at, or a place in front of it.
fn ahead(cx: &Cx<'_>) -> [f64; 3] {
    let dir = crate::editor::camera::facing(cx.camera.yaw, cx.camera.pitch);
    let ray = Ray { from: cx.camera.pos, dir: dir.to_array() };
    let cell: [i32; 3] = match cx.game.ray(ray, t::EDITOR_REACH[0] * 0.75) {
        Some(h) => std::array::from_fn(|i| h.pos[i] + h.face[i]),
        None => (DVec3::from(ray.from) + dir * 4.0).to_array().map(|v| v.floor() as i32),
    };
    cell.map(|v| f64::from(v) + 0.5)
}
impl Panel for Create {
    fn id(&self) -> &'static str {
        CREATE
    }
    fn title(&self) -> &'static str {
        "Create display entity"
    }
    fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if self.drafts.is_empty() {
            let active = cx.states.text(if cx.states.is(*cx.active, crate::world::states::is::AIR) { 1 } else { *cx.active });
            self.drafts = TABS.iter().map(|t| draft(t.0, &active)).collect();
        }
        ui.horizontal_wrapped(|ui| TABS.iter().for_each(|(t, name)| _ = crate::editor::form::choice(ui, &mut self.tab, *t, *name)));
        ui.separator();
        let kind = match self.tab {
            Tab::Of(k) => k,
            Tab::Sprite => Kind::Text,
        };
        let at = TABS.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        let Some(n) = self.drafts.get_mut(at) else { return };
        egui::ScrollArea::vertical().max_height((ui.available_height() - 34.0).max(80.0)).show(ui, |ui| {
            own(ui, cx, kind, n);
            if kind.display() {
                ui.separator();
                shared(ui, n);
            }
        });
        ui.separator();
        let mut reset = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if form::primary(ui, cx.game.own_world(), "Create", "").hint("Puts it in front of the block you look at.").clicked() {
                let mut at = ahead(cx);
                if matches!(kind, Kind::Interaction | Kind::Text) {
                    at[1] -= 0.5;
                }
                let new = Seen::new(kind, at, n.clone());
                with(|h| h.add(cx, "Create entity", vec![new]));
                wish(Wish::Tool(TOOL));
            }
            reset = form::quiet(ui, "Reset").hint("Sets everything in this window back to how it was at first.").clicked();
        });
        if reset {
            self.drafts.clear();
        }
    }
}

// ---- editing ----

#[derive(Default)]
pub struct Edit {
    range: f64,
    /// The data as text, of which entity, and what is wrong with it.
    raw: Option<(u128, String, String)>,
}
/// The data without what the text of an entity need not say.
fn bare(s: &Seen) -> Compound {
    Compound(s.nbt.0.iter().filter(|(k, _)| !["id", "UUID", "Pos"].contains(&k.as_str())).cloned().collect())
}
/// Its data without what is as every new one has it.
fn telling(s: &Seen) -> Compound {
    let plain = ["Motion", "OnGround", "fall_distance", "Fire", "Air", "PortalCooldown", "Invulnerable", "start_interpolation"];
    Compound(bare(s).0.into_iter().filter(|(k, _)| !plain.contains(&k.as_str())).collect())
}
fn summon(s: &Seen) -> String {
    let [x, y, z] = s.at;
    format!("/summon {} {x} {y} {z} {}", s.kind.id(), snbt::write(&telling(s)))
}
/// An item that makes the entity where it is used.
pub fn spawn_item(cx: &mut Cx<'_>, s: &Seen) {
    let mut data = telling(s);
    data.0.insert(0, ("id".into(), text(s.kind.id())));
    let name = cx.game.host().local_player().map(|_| super::player()).unwrap_or_default();
    if name.is_empty() {
        return say("The player is not known yet");
    }
    let title = snbt::value(&text(format!("Spawn {}", s.title())));
    super::tell(format!("give {name} minecraft:pig_spawn_egg[minecraft:entity_data={},minecraft:custom_name={title},minecraft:item_model=\"minecraft:item_frame\"]", snbt::write(&data)));
    say("The spawn item is in your inventory");
}
impl Edit {
    fn pose(ui: &mut Ui, cx: &mut Cx<'_>, h: &mut Hands, s: &Seen) {
        let old = Pose::of(&s.nbt);
        let mut p = old;
        let put = |h: &mut Hands, cx: &mut Cx<'_>, p: Pose| h.touch(cx, "Transform entity", false, move |s| p.put(&mut s.nbt));
        egui::Grid::new("transformation").num_columns(3).show(ui, |ui| {
            let mut v = p.move_.to_array();
            if three(ui, "Translation", &mut v, 0.01) {
                p.move_ = v.into();
            }
            if ui.button("Reset").clicked() {
                p.move_ = if s.kind == Kind::Block { DVec3::splat(-0.5) } else { DVec3::ZERO };
            }
            ui.end_row();
            for (label, q) in [("Rotation", &mut p.left), ("Right rotation", &mut p.right)] {
                // Nothing is shown as -0.
                let mut v = angles(*q).map(|v| (v * 1e4).round() / 1e4 + 0.0);
                if three(ui, label, &mut v, 0.5) {
                    *q = turned(v);
                }
                if ui.button("Reset").clicked() {
                    *q = glam::DQuat::IDENTITY;
                }
                ui.end_row();
            }
            let mut v = p.scale.to_array();
            if three(ui, "Scale", &mut v, 0.01) {
                p.sized(v.into());
            }
            if ui.button("Reset").clicked() {
                p.sized(DVec3::ONE);
            }
            ui.end_row();
        });
        if p != old {
            put(h, cx, p);
        }
    }
    fn raw(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, h: &mut Hands, s: &Seen) {
        let raw = self.raw.get_or_insert_with(|| (s.uuid, snbt::lines(&bare(s)), String::new()));
        if raw.0 != s.uuid {
            *raw = (s.uuid, snbt::lines(&bare(s)), String::new());
        }
        egui::ScrollArea::vertical().id_salt("entity data").max_height(220.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut raw.1).id_salt("raw data").code_editor().desired_rows(8).desired_width(f32::INFINITY));
        });
        ui.horizontal(|ui| {
            if ui.button("Apply").clicked() {
                match snbt::read(&raw.1) {
                    Ok(mut n) => {
                        raw.2.clear();
                        for k in ["id", "UUID", "Pos"] {
                            if let Some(v) = s.nbt.get(k) {
                                n.put(k, v.clone());
                            }
                        }
                        h.swap(cx, "Edit entity data", vec![(s.clone(), Seen { nbt: n, ..s.clone() })]);
                    }
                    Err(e) => raw.2 = e,
                }
            }
            if ui.button("Read again").clicked() {
                *raw = (s.uuid, snbt::lines(&bare(s)), String::new());
            }
            form::problem(ui, &raw.2);
        });
    }
}
impl Panel for Edit {
    fn id(&self) -> &'static str {
        EDIT
    }
    fn title(&self) -> &'static str {
        "Edit entity"
    }
    fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        with(|h| {
            let all = h.picked();
            let Some(s) = all.first() else {
                form::note(ui, "Take the entities tool and click the dot of a display, a marker or a click area.");
                return;
            };
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.strong(if all.len() == 1 { s.title() } else { format!("{} entities, the first is {}", all.len(), s.title()) });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Duplicate").clicked() {
                        h.duplicate(cx);
                    }
                    if ui.button("Remove").clicked() {
                        h.remove(cx);
                    }
                    if ui.button("Copy summon command").clicked() {
                        crate::editor::copy_text(cx.game.host(), &all.iter().map(summon).collect::<Vec<_>>().join("\n"));
                        say("Summon command copied");
                    }
                    if ui.button("Copy coordinates").clicked() {
                        crate::editor::copy_text(cx.game.host(), &s.at.map(|v| v.to_string()).join(" "));
                        say("Coordinates copied");
                    }
                    if s.kind.display() && ui.button("Copy transform command").clicked() {
                        let t = s.nbt.get("transformation").cloned().unwrap_or(Tag::Compound(Compound::default()));
                        crate::editor::copy_text(cx.game.host(), &format!("/data merge entity {} {{start_interpolation:0,transformation:{}}}", uuid_text(s.uuid), snbt::value(&t)));
                        say("Transform command copied");
                    }
                    if ui.button("Spawn item").hint("An item that makes this entity where it is used").clicked() {
                        spawn_item(cx, s);
                    }
                });
                if s.kind.display() {
                    ui.horizontal(|ui| {
                        if self.range == 0.0 {
                            self.range = 2.0;
                        }
                        form::Number::new(&mut self.range, 0.1..=64.0, "Range").bare(ui, egui::Id::unique("display range"), 90.0).hint("Displays so near to this one, in blocks");
                        if ui.button("Group").clicked() {
                            h.group(cx, self.range);
                        }
                        if ui.button("Ungroup").clicked() {
                            h.ungroup(cx);
                        }
                    });
                }
                form::pick(ui, "Gizmo", &mut h.local, &[(false, "Global"), (true, "Local")]);
                ui.separator();
                let mut at = s.at;
                egui::Grid::new("entity place").num_columns(2).show(ui, |ui| {
                    if three(ui, "Position", &mut at, 0.0625) {
                        h.nudge(cx, DVec3::from(at) - DVec3::from(s.at));
                    }
                    ui.end_row();
                    if s.kind.display() {
                        let r = s.nbt.numbers("Rotation").filter(|r| r.len() == 2).unwrap_or(vec![0.0; 2]);
                        let mut v = [r[0], r[1]];
                        ui.label("Yaw and pitch");
                        if ui.horizontal(|ui| v.iter_mut().enumerate().fold(false, |c, (i, v)| form::number_field(ui, egui::Id::unique(("display turn", i)), 62.0, ["x", "y", "z"][i.min(2)], v, -1e9..=1e9, 0.5).changed() || c)).inner {
                            h.touch(cx, "Turn entity", false, |s| s.nbt.put("Rotation", floats(&v)));
                        }
                        ui.end_row();
                    }
                });
                if s.kind.display() {
                    form::group(ui, "Transformation", false, |ui| Self::pose(ui, cx, h, s));
                }
                form::group(ui, "Properties", true, |ui| {
                    let mut n = s.nbt.clone();
                    own(ui, cx, s.kind, &mut n);
                    if s.kind.display() {
                        ui.separator();
                        shared(ui, &mut n);
                    }
                    if n != s.nbt {
                        let gone: Vec<String> = s.nbt.0.iter().map(|e| e.0.clone()).filter(|k| n.get(k).is_none()).collect();
                        let new: Vec<(String, Tag)> = n.0.iter().filter(|(k, v)| s.nbt.get(k) != Some(v)).cloned().collect();
                        let change = |s: &mut Seen| {
                            new.iter().for_each(|(k, v)| s.nbt.put(k, v.clone()));
                            gone.iter().for_each(|k| _ = s.nbt.remove(k));
                        };
                        let same: Vec<&Seen> = all.iter().filter(|o| o.kind == s.kind).collect();
                        if gone.is_empty() && same.len() == all.len() {
                            h.touch(cx, "Edit entity", ui.input(|i| i.pointer.any_down()), change);
                        } else {
                            let pairs = same.into_iter().map(|o| {
                                let mut new = o.clone();
                                change(&mut new);
                                (o.clone(), new)
                            }).collect();
                            h.swap(cx, "Edit entity", pairs);
                        }
                    }
                });
                form::group(ui, "Data", s.kind == Kind::Marker, |ui| self.raw(ui, cx, h, s));
            });
        });
    }
}

// ---- the tool ----

#[derive(Default)]
pub struct Entities;
impl Tool for Entities {
    fn id(&self) -> &'static str {
        TOOL
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Selects block, item and text displays, markers and interaction entities, to move, turn and edit them.", verb: "Select", hands: &[("use", "Click one to select it, drag its arrows")] }
    }
    fn name(&self) -> &'static str {
        "Entities"
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        with(|h| {
            let any = !h.chosen.is_empty();
            let ctrl = m.command || m.ctrl;
            let step = if ctrl { 1.0 } else { t::STEP };
            let (ahead, side) = across(cx.camera.yaw);
            match key {
                // What was just done is the step to undo.
                Key::Z if ctrl => {
                    h.keep(cx);
                    false
                }
                Key::C if ctrl => h.copy(),
                Key::V if ctrl => h.paste(cx),
                Key::D if ctrl && any => {
                    h.duplicate(cx);
                    true
                }
                Key::Delete | Key::Backspace if any => {
                    h.remove(cx);
                    true
                }
                Key::Enter if any => {
                    h.chosen.clear();
                    true
                }
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::PageUp | Key::PageDown if any => {
                    let by = match key {
                        Key::ArrowUp => ahead,
                        Key::ArrowDown => -ahead,
                        Key::ArrowRight => side,
                        Key::ArrowLeft => -side,
                        Key::PageUp => DVec3::Y,
                        _ => -DVec3::Y,
                    };
                    h.nudge(cx, by * step);
                    true
                }
                _ => false,
            }
        })
    }
    fn options(&mut self, ui: &mut Ui, _: &mut Cx<'_>) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Create...").clicked() {
                wish(Wish::Show(CREATE));
            }
            if ui.button("Edit...").clicked() {
                wish(Wish::Show(EDIT));
            }
        });
        with(|h| {
            form::note(ui, "Click a dot in the world to choose an entity, again to edit it. Then drag its arrows to move it and its rings to turn it.");
            form::group(ui, "Keys", false, |ui| {
                form::note(ui, "Shift and a click chooses more than one. A click on a block brings the chosen ones there.");
                form::note(ui, "While you drag, Ctrl goes in whole blocks and 15 degrees, Alt goes freely.");
                form::note(ui, "Arrow keys, Page Up and Page Down move by 1/16 of a block. Ctrl+C, Ctrl+V, Ctrl+D and Delete work too. Enter lets go.");
            });
            let o = &mut h.options;
            let state = form::on(&[(o.displays, "Displays"), (o.markers, "Markers"), (o.interactions, "Click areas")], "Nothing");
            form::group_with(ui, "What is shown", &state, false, |ui| {
                form::check(ui, &mut o.displays, "Displays").hint("Blocks, items and texts that hang freely in the world.");
                form::check(ui, &mut o.markers, "Markers").hint("Unseen points in the world that commands use.");
                form::check(ui, &mut o.interactions, "Click areas").hint("Unseen boxes that notice when a player clicks them.");
                widgets::slider(ui, &mut o.reach[0], 4.0..=128.0, "Displays up to").hint("How far away displays still have a dot, in blocks.");
                widgets::slider(ui, &mut o.reach[1], 4.0..=128.0, "Markers up to").hint("How far away markers still have a dot, in blocks.");
            });
            ui.separator();
            let all = h.seen();
            ui.label(format!("{} nearby", all.len()));
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for s in &all {
                    if crate::editor::form::chosen(ui, h.chosen.contains(&s.uuid), s.title()).clicked() {
                        h.choose(s.uuid, ui.input(|i| i.modifiers.shift));
                    }
                }
            });
        });
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        with(|h| {
            if !h.take(&e, cx) && let Some(hit) = e.hit && !h.chosen.is_empty() {
                h.bring(cx, &hit);
            }
            if e.phase == Phase::Release && h.asked() {
                wish(Wish::Show(EDIT));
            }
        });
    }
    fn draw(&self, out: &mut Overlay) {
        with(|h| h.draw(out));
    }
}
/// The axes nearest to ahead and to the right.
pub fn across(yaw: f32) -> (DVec3, DVec3) {
    match (yaw / 90.0).round().rem_euclid(4.0) as i32 {
        0 => (DVec3::Z, -DVec3::X),
        1 => (-DVec3::X, -DVec3::Z),
        2 => (-DVec3::Z, DVec3::X),
        _ => (DVec3::X, DVec3::Z),
    }
}
/// `/buildedit entity ...`: test commands.
pub fn command(words: &[&str], cx: &mut Cx<'_>) {
    if let ["play", rest @ ..] = words {
        return super::play::command(rest, cx.game.host());
    }
    with(|h| match words {
        ["list"] => {
            for s in h.seen() {
                log::info!("entities: {}{} at {:?} size {:?}: {}", if h.chosen.contains(&s.uuid) { "*" } else { "" }, s.title(), s.at, s.size().to_array(), snbt::write(&telling(&s)));
            }
            log::info!("entities: {} seen, {} chosen", h.seen().len(), h.chosen.len());
        }
        ["choose", n] => {
            let all = h.seen();
            if let Some(s) = n.parse::<usize>().ok().and_then(|n| all.get(n)) {
                h.choose(s.uuid, false);
            }
        }
        _ => {}
    });
}
