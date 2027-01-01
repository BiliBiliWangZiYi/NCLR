//! Tool options as presets keep them: one function names the fields, for saving and loading.
use crate::editor::form::Hint;
use crate::api::Cx;
use crate::editor::{form, icons, theme, widgets};
use crate::world::states::States;
use serde_json::{Map, Value, json};

/// Goes over the options, writing them down or setting them. What a preset leaves out stays.
pub struct Keeper {
    all: Map<String, Value>,
    loading: bool,
}
impl Keeper {
    pub fn save(of: &mut impl Keep) -> Value {
        let mut k = Self { all: Map::new(), loading: false };
        of.keep(&mut k);
        Value::Object(k.all)
    }
    pub fn load(of: &mut impl Keep, v: &Value) {
        if let Value::Object(all) = v {
            of.keep(&mut Self { all: all.clone(), loading: true });
        }
    }
    pub fn field(&mut self, name: &str, v: &mut impl Field) {
        if self.loading {
            if let Some(found) = self.all.get(name) {
                v.set(found);
            }
        } else {
            self.all.insert(name.into(), v.get());
        }
    }
    /// Options within the options.
    pub fn group(&mut self, name: &str, of: &mut impl Keep) {
        if self.loading {
            if let Some(v) = self.all.get(name) {
                Self::load(of, v);
            }
        } else {
            self.all.insert(name.into(), Self::save(of));
        }
    }
}
pub trait Keep {
    fn keep(&mut self, k: &mut Keeper);
}
pub trait Field {
    fn get(&self) -> Value;
    /// A value of another kind changes nothing.
    fn set(&mut self, v: &Value);
}
macro_rules! numbers {
    ($($t:ty: $as:ident),*) => {$(
        impl Field for $t {
            fn get(&self) -> Value {
                json!(self)
            }
            fn set(&mut self, v: &Value) {
                if let Some(n) = v.$as() {
                    *self = n as $t;
                } else if let Some(n) = v.as_f64() {
                    *self = n as $t;
                }
            }
        }
    )*};
}
numbers!(i32: as_i64, u32: as_u64, u64: as_u64, f32: as_f64);
impl Field for bool {
    fn get(&self) -> Value {
        json!(self)
    }
    fn set(&mut self, v: &Value) {
        *self = v.as_bool().unwrap_or(*self);
    }
}
impl Field for String {
    fn get(&self) -> Value {
        json!(self)
    }
    fn set(&mut self, v: &Value) {
        if let Some(s) = v.as_str() {
            *self = s.into();
        }
    }
}
impl<T: Field, const N: usize> Field for [T; N] {
    fn get(&self) -> Value {
        self.iter().map(Field::get).collect()
    }
    fn set(&mut self, v: &Value) {
        self.iter_mut().enumerate().for_each(|(i, f)| f.set(&v[i]));
    }
}
impl Field for crate::noise::Noise {
    fn get(&self) -> Value {
        self.save()
    }
    fn set(&mut self, v: &Value) {
        self.load(v);
    }
}

/// An enum to choose from, with names; the first is the default.
macro_rules! choices {
    ($(#[$m:meta])* pub enum $name:ident { $($(#[$n:meta])* $v:ident = $text:literal $(=> $shown:literal)?),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name { $($(#[$n])* $v),* }
        #[allow(dead_code)]
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),*];
            pub fn name(self) -> &'static str {
                match self { $($name::$v => $text),* }
            }
            /// What it is called on screen; `name` is what it is saved under.
            pub fn shown(self) -> &'static str {
                match self { $($name::$v => [$text $(, $shown)?].last().copied().unwrap_or($text)),* }
            }
            /// A drop-down list; true when changed.
            pub fn combo(&mut self, ui: &mut egui::Ui, label: &str) -> bool {
                let all: Vec<_> = Self::ALL.iter().map(|v| (*v, v.shown())).collect();
                $crate::editor::form::choose(ui, label, self, &all)
            }
            /// Buttons side by side, or a drop-down where they do not fit; true when changed.
            pub fn pick(&mut self, ui: &mut egui::Ui, label: &str) -> bool {
                let all: Vec<_> = Self::ALL.iter().map(|v| (*v, v.shown())).collect();
                $crate::editor::form::pick(ui, label, self, &all)
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::ALL[0]
            }
        }
        impl $crate::tools::keep::Field for $name {
            fn get(&self) -> serde_json::Value {
                self.name().into()
            }
            fn set(&mut self, v: &serde_json::Value) {
                if let Some(n) = v.as_str().and_then(|s| Self::ALL.iter().find(|a| a.name().eq_ignore_ascii_case(s))) {
                    *self = *n;
                }
            }
        }
    };
}
pub(crate) use choices;

/// A block state in a preset: kept as text, since the numbers change with the game's version.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Chosen {
    pub state: u32,
    text: String,
}
impl Chosen {
    pub fn new(state: u32, states: &States) -> Self {
        Self { state, text: states.text(state) }
    }
    pub fn named(text: &str) -> Self {
        Self { state: u32::MAX, text: text.into() }
    }
    /// Loaded ones only have their text at first.
    pub fn find(&mut self, states: &States) {
        if self.state == u32::MAX && !states.states.is_empty() {
            self.state = states.parse(&self.text).unwrap_or(0);
        }
    }
}
impl Field for Chosen {
    fn get(&self) -> Value {
        json!(self.text)
    }
    fn set(&mut self, v: &Value) {
        if let Some(s) = v.as_str() {
            *self = Self::named(s);
        }
    }
}
/// Blocks in order with a number each: thresholds, percentages, shares.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct BlockList(pub Vec<(Chosen, f32)>);
impl Field for BlockList {
    fn get(&self) -> Value {
        self.0.iter().map(|(b, n)| json!({ "block": b.text, "value": n })).collect()
    }
    fn set(&mut self, v: &Value) {
        if let Some(l) = v.as_array() {
            self.0 = l.iter().filter_map(|e| Some((Chosen::named(e["block"].as_str()?), e["value"].as_f64().unwrap_or(1.0) as f32))).collect();
        }
    }
}
/// How a list shows its numbers.
#[derive(Clone, Copy, PartialEq)]
pub enum Values {
    None,
    /// 0 to 1.
    Threshold,
    /// Shares, each on its own: what a block really gets is its part of their sum.
    Percent,
}
impl crate::api::Shares for BlockList {
    fn all(&mut self, states: &States) -> Vec<(u32, f32)> {
        self.find(states);
        self.0.iter().map(|b| (b.0.state, b.1)).collect()
    }
    fn put(&mut self, all: Vec<(u32, f32)>, states: &States) {
        self.0 = all.into_iter().map(|(b, n)| (Chosen::new(b, states), n)).collect();
    }
}
impl BlockList {
    pub fn of(names: &[(&str, f32)]) -> Self {
        Self(names.iter().map(|(n, v)| (Chosen::named(n), *v)).collect())
    }
    pub fn find(&mut self, states: &States) {
        self.0.iter_mut().for_each(|b| b.0.find(states));
    }
    pub fn states(&self) -> Vec<u32> {
        self.0.iter().map(|b| b.0.state).collect()
    }
    /// One more at the end, the others keep their numbers.
    fn push(&mut self, block: Chosen, how: Values) {
        let n = self.0.len();
        let value = match how {
            Values::Percent if n > 0 => (self.0.iter().map(|b| b.1).sum::<f32>() / n as f32).round().max(1.0),
            Values::Percent => 100.0,
            Values::Threshold => {
                // The last one gives half of its room.
                let before = n.checked_sub(2).map_or(0.0, |i| self.0[i].1);
                if let Some(l) = self.0.last_mut().filter(|l| l.1 >= 1.0) {
                    l.1 = (before + 1.0) / 2.0;
                }
                1.0
            }
            Values::None => 1.0,
        };
        self.0.push((block, value));
    }
    /// A row a block: handle to drag it elsewhere, picture, number, away. "+" opens the library;
    /// blocks and palettes can be dropped on the list.
    pub fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>, salt: &str, how: Values) -> bool {
        #[derive(Clone, Copy)]
        struct Row(egui::Id, usize);
        self.find(cx.states);
        let before = self.clone();
        let id = ui.make_persistent_id(salt);
        let (mut gone, mut swap) = (None, None);
        let sum: f32 = self.0.iter().map(|b| b.1.max(0.0)).sum();
        // What was typed is not what they get: that is said beside it.
        let uneven = how == Values::Percent && (sum - 100.0).abs() > 0.5;
        let area = ui.vertical(|ui| {
            for (i, (block, value)) in self.0.iter_mut().enumerate() {
                let row = ui.push_id(i, |ui| ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.dnd_drag_source(id.with(("drag", i)), Row(id, i), |ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(0.6 * theme::ICON, theme::ROW), egui::Sense::hover());
                        icons::draw(ui.painter(), egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(theme::ICON)), "grip", "", theme::now().weak);
                    }).response.hint("Drag to another place in the list");
                    let mut state = block.state;
                    if widgets::slot_sized(ui, cx, (id, i), &mut state, 28.0) {
                        *block = Chosen::new(state, cx.states);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if form::small(ui, "close", "Remove", "Takes this block out of the list").clicked() {
                            gone = Some(i);
                        }
                        let key = ui.scope_id().with("value");
                        match how {
                            Values::None => {}
                            Values::Threshold => drop(form::Number::new(value, 0.0..=1.0, "Threshold").decimals(2).hold().bare(ui, key, 88.0)),
                            Values::Percent => {
                                form::Number::new(value, 0.0..=100.0, "Share").unit("%").decimals(0).step(1.0).least(0.0).bare(ui, key, 88.0).hint("How much of the whole it gets. The numbers need not add up to 100: they count against each other.");
                            }
                        }
                        let name = egui::Label::new(widgets::name(cx.states, state)).truncate();
                        if how == Values::Percent && uneven && sum > 0.0 {
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.add(name);
                                let real = format!("gets {:.0}%", value.max(0.0) / sum * 100.0);
                                ui.add(egui::Label::new(egui::RichText::new(real).font(theme::body(theme::SMALL)).color(theme::now().weak)).truncate()).hint("What it really gets, since the shares do not add up to 100.");
                            });
                        } else {
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(name));
                        }
                    });
                })).inner;
                if let Some(from) = row.response.dnd_release_payload::<Row>().filter(|r| r.0 == id) {
                    swap = Some((from.1, i));
                }
            }
            ui.horizontal(|ui| {
                if ui.button("+  Add block").hint("Opens all blocks to search in. Blocks and palettes can also be dropped here, and a click on a picture changes that block.").clicked() {
                    widgets::choose(id.with("add"));
                }
                if form::small(ui, "pipette", "Take the one in hand", "Adds the block in your hand to this list.").clicked() {
                    self.push(Chosen::new(*cx.active, cx.states), how);
                }
                if how == Values::Percent && self.0.len() > 1 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button("Even out").hint("Gives every block the same share.").clicked() {
                        self.spread(how);
                    });
                }
            });
        });
        if let Some((a, b)) = swap {
            // Thresholds stay in their places, so they stay in order.
            let numbers: Vec<f32> = self.0.iter().map(|b| b.1).collect();
            let moved = self.0.remove(a);
            self.0.insert(b, moved);
            if how == Values::Threshold {
                self.0.iter_mut().zip(numbers).for_each(|(b, n)| b.1 = n);
            }
        }
        if let Some(i) = gone {
            self.0.remove(i);
        }
        if let Some(s) = widgets::chosen(id.with("add")) {
            self.push(Chosen::new(s, cx.states), how);
        }
        if let Some(d) = widgets::dropped(ui, &area.response) {
            d.0.into_iter().for_each(|s| self.push(Chosen::new(s, cx.states), how));
        }
        *self != before
    }
    /// Even thresholds or shares.
    pub fn spread(&mut self, how: Values) {
        let n = self.0.len() as f32;
        for (i, b) in self.0.iter_mut().enumerate() {
            b.1 = match how {
                Values::None => 1.0,
                Values::Threshold => (i + 1) as f32 / n,
                Values::Percent => 100.0 / n,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    choices! { pub enum Way { Up = "Up", Down = "Down" } }
    #[derive(Default, PartialEq, Debug)]
    struct Options {
        way: Way,
        size: i32,
        on: bool,
        blocks: BlockList,
    }
    impl Keep for Options {
        fn keep(&mut self, k: &mut Keeper) {
            k.field("way", &mut self.way);
            k.field("size", &mut self.size);
            k.field("on", &mut self.on);
            k.field("blocks", &mut self.blocks);
        }
    }
    #[test]
    fn options_come_back() {
        let mut a = Options { way: Way::Down, size: 9, on: true, blocks: BlockList::of(&[("minecraft:stone", 30.0)]) };
        let mut b = Options::default();
        Keeper::load(&mut b, &Keeper::save(&mut a));
        assert_eq!(a, b);
        Keeper::load(&mut b, &json!({ "size": 3, "way": "Sideways" }));
        assert_eq!((b.size, b.way), (3, Way::Down));
        b.blocks.find(&crate::world::states::sample());
        assert_eq!(b.blocks.states(), [1]);
    }
    #[test]
    fn a_new_block_leaves_the_numbers_of_the_others() {
        let mut l = BlockList::of(&[("a", 70.0), ("b", 10.0)]);
        l.push(Chosen::named("c"), Values::Percent);
        assert_eq!(l.0.iter().map(|b| b.1).collect::<Vec<_>>(), [70.0, 10.0, 40.0]);
        let mut l = BlockList::of(&[("a", 0.4), ("b", 1.0)]);
        l.push(Chosen::named("c"), Values::Threshold);
        assert_eq!(l.0.iter().map(|b| b.1).collect::<Vec<_>>(), [0.4, 0.7, 1.0]);
    }
}
