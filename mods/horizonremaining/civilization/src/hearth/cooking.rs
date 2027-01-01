//! Four ash pockets, four reusable corner spits and two places on one griddle.
//! Coordinates are shared between picking, particles and the client renderer.
use super::*;
use crate::forage;

pub const SPIT: &str = "civilization:roasting_spit";
pub const STONE: &str = "civilization:griddle";
pub const BURNT: &str = "civilization:burnt_food";
pub const CONE: &str = "civilization:empty_pine_cone";
const ASH_BED: u8 = 1;
const SKEWER: u8 = 2;
const PLATE: u8 = 4;
const NORMAL: i32 = 4;
const GRACE: i32 = 20 * 20 * NORMAL;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Recipe {
    raw: &'static str,
    methods: u8,
    done: i32,
}
const fn food(raw: &'static str, methods: u8, seconds: i32) -> Recipe {
    Recipe {
        raw,
        methods,
        done: seconds * 20 * NORMAL,
    }
}
// Save by item name so reordering or adding recipes doesn't invalidate old meals.
const RECIPES: &[Recipe] = &[
    food("civilization:cattail_rhizome", ASH_BED | PLATE, 16),
    food("civilization:wild_yam", ASH_BED, 24),
    food("civilization:wild_taro", ASH_BED, 30),
    food("civilization:river_clam", ASH_BED | PLATE, 12),
    food("civilization:wood_mushroom", SKEWER | PLATE, 10),
    food("civilization:wood_grub", ASH_BED | PLATE, 6),
    food("civilization:hazelnut", ASH_BED | PLATE, 9),
    food("civilization:pine_cone", ASH_BED, 14),
    food("minecraft:porkchop", SKEWER | PLATE, 18),
    food("minecraft:beef", SKEWER | PLATE, 18),
    food("minecraft:mutton", SKEWER | PLATE, 17),
    food("minecraft:chicken", SKEWER | PLATE, 22),
    food("minecraft:rabbit", SKEWER | PLATE, 16),
    food("minecraft:cod", SKEWER | PLATE, 13),
    food("minecraft:salmon", SKEWER | PLATE, 14),
];
fn recipe(id: &str) -> Option<Recipe> {
    RECIPES.iter().copied().find(|r| r.raw == id)
}

pub(crate) fn journal(mut add: impl FnMut(&str, &str, Option<&str>, &'static str, u32)) {
    for r in RECIPES {
        let output = forage::cooked(r.raw)
            .map(|id| format!("civilization:{id}"))
            .unwrap_or_else(|| r.raw.replace("minecraft:", "minecraft:cooked_"));
        for (method, note, tool) in [
            (ASH_BED, "ash", None),
            (SKEWER, "spit", Some(SPIT)),
            (PLATE, "plate", Some(STONE)),
        ] {
            if r.methods & method != 0 {
                add(r.raw, &output, tool, note, (r.done / (20 * NORMAL)) as u32);
            }
        }
    }
}

pub(crate) fn recipe_hint(id: &str, e: &mut ItemTooltipEvent) {
    let Some(r) = recipe(id).or_else(|| {
        let output = id.strip_prefix("civilization:")?;
        RECIPES
            .iter()
            .copied()
            .find(|r| forage::cooked(r.raw) == Some(output))
    }) else {
        return;
    };
    let key = match r.methods {
        ASH_BED => "tooltip.civilization.ash",
        m if m == ASH_BED | PLATE => "tooltip.civilization.ash_plate",
        m if m == SKEWER | PLATE => "tooltip.civilization.spit_plate",
        _ => return,
    };
    let raw = crate::lang::item_name(r.raw);
    e.lines.push((Text::translate(key, vec![raw]), 0xffaaaaaa));
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Meal {
    recipe: Recipe,
    progress: i32,
    yield_count: u32,
}
impl Meal {
    fn ready(self) -> bool {
        self.progress >= self.recipe.done
    }
    fn burnt(self) -> bool {
        self.progress >= self.recipe.done + GRACE
    }
    fn stack(self, k: &Keys) -> Option<ItemStack> {
        if self.burnt() {
            return Some(ItemStack::of(k.burnt));
        }
        let (key, n) = if self.ready() {
            (forage::cooked_key(self.recipe.raw)?, self.yield_count)
        } else {
            (forage::raw_key(self.recipe.raw)?, 1)
        };
        ItemStack::new(key, n)
    }
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Kitchen {
    spits: u8,
    plate: bool,
    meals: [Option<Meal>; 10],
}

fn method(i: usize) -> u8 {
    match i {
        0..=3 => ASH_BED,
        4..=7 => SKEWER,
        _ => PLATE,
    }
}
fn label(i: usize) -> Text {
    tr(match method(i) {
        ASH_BED => "journal.civilization.demo.ash",
        SKEWER => "journal.civilization.demo.spit",
        _ => "journal.civilization.demo.plate",
    })
}
type Point = [f32; 3];
pub(crate) fn point(i: usize) -> Point {
    let a = if i & 1 == 0 { -1. } else { 1. };
    let b = if i & 2 == 0 { -1. } else { 1. };
    match method(i) {
        ASH_BED => [0.5 + a * 0.411, 0.14, 0.43 + b * 0.17],
        SKEWER => [0.5 + a * 0.342, 0.69, 0.5 + b * 0.342],
        _ => [0.5 + a * 0.148, 0.335, 0.937],
    }
}
fn nearest(hit: Point, test: impl Fn(usize) -> bool) -> Option<usize> {
    let distance = |i| {
        let p = point(i);
        (0..3).map(|j| (hit[j] - p[j]).powi(2)).sum::<f32>()
    };
    (0..10)
        .filter(|&i| test(i))
        .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
}
pub(super) fn outline(boxes: &mut Vec<[f64; 6]>, rack: u8) {
    for i in 4..8 {
        if rack & (1 << (i - 4)) != 0 {
            let [x, _, z] = point(i).map(f64::from);
            boxes.push([x - 0.123, 0.2, z - 0.123, x + 0.123, 0.945, z + 0.123]);
        }
    }
    if rack & 16 != 0 {
        boxes.push([0.16, 0., 0.775, 0.84, 0.412, 1.]);
    }
}
fn speed(stage: &str, i: usize) -> i32 {
    match stage {
        "small" => 2,
        "roaring" if method(i) == SKEWER => 7,
        "roaring" => 5,
        "coals" => NORMAL,
        "banked" | "hot_ash" if method(i) == ASH_BED => 2,
        _ => 0,
    }
}
impl Kitchen {
    fn active(&self, i: usize) -> bool {
        match method(i) {
            SKEWER => self.spits & (1 << (i - 4)) != 0,
            PLATE => self.plate,
            _ => true,
        }
    }
    pub(super) fn rack(&self) -> u8 {
        self.spits | ((self.plate as u8) << 4)
    }
    pub(super) fn visual(&self) -> [u8; 10] {
        self.meals.map(|slot| match slot {
            None => 0,
            Some(m) if m.burnt() => 4,
            Some(m) if m.ready() => 3,
            Some(m) if m.progress >= m.recipe.done / 2 => 2,
            _ => 1,
        })
    }
    pub(super) fn empty(&self) -> bool {
        !self.plate && self.spits == 0 && self.meals.iter().all(Option::is_none)
    }
    pub(super) fn save(&self, data: &mut Compound, visual: bool) {
        // Clients merge update tags, so removing the last meal or tool must
        // send an empty list and zeroes for the rack. Saves can omit them.
        if !visual && self.empty() {
            return;
        }
        data.insert("spits".into(), Tag::Int(self.spits.into()));
        data.insert("griddle".into(), Tag::Int(self.plate as i32));
        let mut meals = Vec::new();
        for (i, slot) in self.meals.iter().enumerate() {
            let Some(m) = *slot else { continue };
            // Only invalidate the client mesh at visible changes.
            let progress = if visual && !m.burnt() {
                if m.ready() {
                    m.recipe.done
                } else if m.progress >= m.recipe.done / 2 {
                    m.recipe.done / 2
                } else {
                    0
                }
            } else {
                m.progress
            };
            meals.push(Tag::compound([
                ("slot", Tag::Int(i as i32)),
                ("raw", Tag::String(m.recipe.raw.into())),
                ("progress", Tag::Int(progress)),
                ("yield", Tag::Int(m.yield_count as i32)),
            ]));
        }
        data.insert("meals".into(), Tag::List(meals));
    }
    pub(super) fn read(data: &Compound) -> Self {
        let mut k = Self::default();
        if let Some(Tag::Int(n)) = data.get(&"spits".into()) {
            k.spits = (*n & 15) as u8;
        }
        k.plate = matches!(data.get(&"griddle".into()), Some(Tag::Int(1)));
        if let Some(Tag::List(entries)) = data.get(&"meals".into()) {
            for entry in entries {
                let Tag::Compound(row) = entry else { continue };
                let (Some(Tag::Int(i)), Some(Tag::String(id)), Some(Tag::Int(progress))) = (
                    row.get(&"slot".into()),
                    row.get(&"raw".into()),
                    row.get(&"progress".into()),
                ) else {
                    continue;
                };
                let i = *i as usize;
                let Some(r) = recipe(&id.to_string_lossy()) else {
                    continue;
                };
                if i >= 10 || !k.active(i) || r.methods & method(i) == 0 {
                    continue;
                }
                let double = r.raw == "civilization:pine_cone"
                    && matches!(row.get(&"yield".into()), Some(Tag::Int(2)));
                k.meals[i] = Some(Meal {
                    recipe: r,
                    progress: (*progress).clamp(0, r.done + GRACE),
                    yield_count: 1 + double as u32,
                });
            }
        }
        k
    }
    pub(super) fn drops(&self, k: &Keys, out: &mut Vec<ItemStack>) {
        if self.spits != 0 {
            out.push(ItemStack::new(k.spit, self.spits.count_ones()).unwrap());
        }
        if self.plate {
            out.push(ItemStack::of(k.griddle));
        }
        for m in self.meals.iter().flatten() {
            if let Some(stack) = m.stack(k) {
                out.push(stack);
                if m.recipe.raw == "civilization:pine_cone" && m.ready() && !m.burnt() {
                    out.push(ItemStack::of(k.cone));
                }
            }
        }
    }
    pub(super) fn tick(&mut self, stage: &str) -> u16 {
        let mut finished = 0;
        for (i, slot) in self.meals.iter_mut().enumerate() {
            let Some(m) = slot else { continue };
            let ready = m.ready();
            let cap = if matches!(stage, "banked" | "hot_ash") {
                m.recipe.done
            } else {
                m.recipe.done + GRACE
            };
            if m.progress < cap {
                m.progress = (m.progress + speed(stage, i)).min(cap);
            }
            if !ready && m.ready() {
                finished |= 1 << i;
            }
        }
        finished
    }
    pub(super) fn effects(
        &self,
        h: &mut dyn ServerHost,
        l: LevelRef,
        pos: [i32; 3],
        stage: &str,
        finished: u16,
        k: &Keys,
    ) {
        if self.empty() {
            return;
        }
        let time = l.game_time(h).unwrap_or_default();
        for (i, slot) in self.meals.iter().enumerate() {
            let Some(m) = slot else { continue };
            let just_done = finished & (1 << i) != 0;
            if just_done
                || (m.ready()
                    && !m.burnt()
                    && speed(stage, i) > 0
                    && (time + i as i64 * 7) % 46 == 0)
            {
                let p = point(i);
                let mut at = std::array::from_fn(|j| pos[j] as f64 + p[j] as f64);
                at[1] += 0.09;
                let _ = l.send_particles(
                    h,
                    &ParticleOptions::simple(k.steam),
                    None,
                    at,
                    [0., 0.022, 0.],
                    1.,
                    0,
                );
                if just_done {
                    let _ = l.play_sound(
                        h,
                        "minecraft:block.fire.extinguish",
                        at,
                        SoundSource::Blocks,
                        0.22,
                        1.75,
                    );
                }
            }
        }
    }
    fn available(&self, hit: Point, r: Recipe) -> Option<usize> {
        nearest(hit, |i| {
            self.active(i) && method(i) & r.methods != 0 && self.meals[i].is_none()
        })
    }
}

pub(super) struct Action {
    pub message: Text,
    pub consume: i32,
    pub pickup: Option<ItemStack>,
    pub cooked_by: Option<&'static str>,
}
impl Action {
    fn say(message: Text) -> Self {
        Self {
            message,
            consume: 0,
            pickup: None,
            cooked_by: None,
        }
    }
    fn put(message: Text) -> Self {
        Self {
            consume: 1,
            ..Self::say(message)
        }
    }
    // Cold ash and sneak-clicks can also yield a finished meal.
    fn meal(message: Text, stack: ItemStack, meal: Meal, slot: usize) -> Self {
        let mut action = Self::take(message, stack);
        if meal.ready() && !meal.burnt() {
            action.cooked_by = Some(match method(slot) {
                ASH_BED => "ash",
                SKEWER => "spit",
                _ => "plate",
            });
        }
        action
    }
    fn take(message: Text, stack: ItemStack) -> Self {
        Self {
            pickup: Some(stack),
            ..Self::say(message)
        }
    }
}

impl Fire {
    pub(super) fn cook(
        &mut self,
        k: &Keys,
        id: &str,
        hit: Point,
        sneak: bool,
        double: bool,
    ) -> Option<Action> {
        let stage = self.stage();
        let kitchen = &mut self.kitchen;
        if id == SPIT || id == STONE {
            if matches!(stage, "ash" | "hot_ash" | "banked") {
                return Some(Action::say(tr("action.civilization.cook.install")));
            }
            if id == SPIT {
                let Some(i) = nearest(hit, |i| method(i) == SKEWER && !kitchen.active(i)) else {
                    return Some(Action::say(tr("action.civilization.cook.spits_full")));
                };
                kitchen.spits |= 1 << (i - 4);
                return Some(Action::put(tr("action.civilization.cook.spit_placed")));
            }
            if kitchen.plate {
                return Some(Action::say(tr("action.civilization.cook.griddle_full")));
            }
            kitchen.plate = true;
            return Some(Action::put(tr("action.civilization.cook.griddle_placed")));
        }
        if let Some(r) = recipe(id) {
            if !matches!(stage, "small" | "roaring" | "coals") {
                return Some(Action::say(match stage {
                    "banked" => tr("action.civilization.cook.banked"),
                    "hot_ash" => tr("action.civilization.cook.hot_ash"),
                    _ => tr("action.civilization.cook.unlit"),
                }));
            }
            let Some(i) = kitchen.available(hit, r) else {
                return Some(Action::say(if r.methods & SKEWER != 0 {
                    tr("action.civilization.cook.need_spit")
                } else if r.methods & PLATE != 0 {
                    tr("action.civilization.cook.need_ash")
                } else {
                    tr("action.civilization.cook.ash_full")
                }));
            };
            kitchen.meals[i] = Some(Meal {
                recipe: r,
                progress: 0,
                yield_count: 1 + u32::from(double && id == "civilization:pine_cone"),
            });
            let rate = 20 * speed(stage, i);
            return Some(Action::put(Text::translate(
                "action.civilization.cook.start",
                vec![label(i), number((r.done + rate - 1) / rate)],
            )));
        }
        if !id.is_empty() || kitchen.empty() {
            return None;
        }
        let rim = (hit[0] - 0.5).abs().max((hit[2] - 0.5).abs()) > 0.205;
        let cold = stage == "ash";
        if sneak && !rim && self.fuel > 0 && self.heat >= HOT {
            return None;
        }
        if sneak || cold {
            let target = nearest(hit, |i| {
                kitchen.meals[i].is_some()
                    || (i >= 4
                        && kitchen.active(i)
                        && (i < 8 || kitchen.meals[8..].iter().all(Option::is_none)))
            })?;
            if let Some(m) = kitchen.meals[target] {
                let stack = m.stack(k)?;
                kitchen.meals[target] = None;
                return Some(Action::meal(
                    if m.burnt() {
                        tr("action.civilization.cook.take_burnt")
                    } else if m.ready() {
                        tr("action.civilization.cook.take_done")
                    } else {
                        tr("action.civilization.cook.take_raw")
                    },
                    stack,
                    m,
                    target,
                ));
            }
            if target < 8 {
                kitchen.spits &= !(1 << (target - 4));
                return Some(Action::take(
                    tr("action.civilization.cook.take_spit"),
                    ItemStack::of(k.spit),
                ));
            }
            kitchen.plate = false;
            return Some(Action::take(
                tr("action.civilization.cook.take_griddle"),
                ItemStack::of(k.griddle),
            ));
        }
        let ready = nearest(hit, |i| kitchen.meals[i].is_some_and(Meal::ready));
        let closest = nearest(hit, |i| kitchen.meals[i].is_some());
        if let Some(i) = if rim { closest } else { ready.or(closest) } {
            let m = kitchen.meals[i]?;
            if m.ready() {
                let stack = m.stack(k)?;
                kitchen.meals[i] = None;
                return Some(Action::meal(
                    if m.burnt() {
                        tr("action.civilization.cook.burnt")
                    } else {
                        tr("action.civilization.cook.ready")
                    },
                    stack,
                    m,
                    i,
                ));
            }
            let state = if speed(stage, i) == 0 {
                tr("action.civilization.cook.paused")
            } else {
                tr("action.civilization.cook.heating")
            };
            return Some(Action::say(Text::translate(
                "action.civilization.cook.progress",
                vec![label(i), state, number(m.progress * 100 / m.recipe.done)],
            )));
        }
        None
    }
}

fn model_id(name: &str) -> Identifier {
    Identifier::parse(&format!("civilization:block/hearth_{name}")).unwrap()
}
pub fn models(e: &mut StandaloneModelsEvent) {
    for name in RECIPES
        .iter()
        .filter_map(|r| r.raw.strip_prefix("minecraft:"))
    {
        e.models.push(model_id(name).to_string());
        e.models
            .push(model_id(&format!("cooked_{name}")).to_string());
    }
    e.models.push(model_id("open_cone").to_string());
}

pub(super) fn draw(h: &dyn ClientHost, e: &mut BlockEntitySubmitEvent) {
    draw_kitchen(h, e, &Kitchen::read(&e.entity.nbt), 0., 0.);
}

// Leave the end of the heating step for the steam cue. The counter,
// food model and particles all use this same timeline.
pub(crate) fn preview_progress(step: usize, phase: f32) -> f32 {
    match step {
        0 | 1 => 0.,
        2 => (phase / 0.8).min(1.),
        _ => 1.,
    }
}

// Reuse the world renderer with an ephemeral meal. The offsets animate
// placement and retrieval only in the journal's isolated scene.
pub(crate) fn preview(
    h: &dyn ClientHost,
    e: &mut BlockEntitySubmitEvent,
    slot: usize,
    raw: &str,
    step: usize,
    t: f32,
) {
    let Some(r) = recipe(raw) else { return };
    let mut kitchen = Kitchen::default();
    match method(slot) {
        SKEWER => kitchen.spits = 1 << (slot - 4),
        PLATE => kitchen.plate = true,
        _ => {}
    }
    if step > 0 {
        let progress = (r.done as f32 * preview_progress(step, t)) as i32;
        kitchen.meals[slot] = Some(Meal {
            recipe: r,
            progress,
            yield_count: 1,
        });
    }
    let drop = if step == 0 {
        0.20 * (1. - (t * 2.).min(1.).powi(2))
    } else {
        0.
    };
    let lift = match step {
        1 => 0.32 * (1. - (t * 1.8).min(1.).powi(2)),
        3 => 0.34 * ((t - 0.18) * 2.).clamp(0., 1.),
        _ => 0.,
    };
    draw_kitchen(h, e, &kitchen, drop, lift);
}
fn draw_kitchen(
    h: &dyn ClientHost,
    e: &mut BlockEntitySubmitEvent,
    kitchen: &Kitchen,
    drop: f32,
    lift: f32,
) {
    let Some(k) = KEYS.get() else { return };
    if kitchen.empty() {
        return;
    }
    let d = &mut *e.draw;
    let saved_light = d.light();
    if let Some(stage) = e.state.property(&h.block_states(), "stage").ok().flatten() {
        let glow = u32::from(fire_light(stage)) * 16;
        d.set_light((saved_light & 0xff) | (glow.max((saved_light >> 8) & 255) << 8));
    }
    let item = |d: &mut dyn BlockEntityDrawContext, key| {
        d.item(&ItemStack::of(key), ItemDisplayContext::None, None, 0);
    };
    if kitchen.plate {
        d.push();
        d.translate([0.5, 0.235 + drop, 0.937]);
        d.scale([0.715; 3]);
        item(d, k.griddle);
        d.pop();
    }
    for (i, slot) in kitchen.meals.iter().enumerate() {
        let p = point(i);
        let yaw = if i & 1 == 0 { -28. } else { 28. };
        if method(i) == SKEWER && kitchen.active(i) {
            // The spindle passes through the centre of its food, foot at the outer corner.
            d.push();
            d.translate([p[0], p[1] + drop, p[2]]);
            d.rotate_about(
                [0., 1., 0.],
                if i & 2 == 0 {
                    if i & 1 == 0 { 45. } else { -45. }
                } else if i & 1 == 0 {
                    135.
                } else {
                    -135.
                },
                [0.; 3],
            );
            d.rotate_about([1., 0., 0.], 14., [0.; 3]);
            d.translate([0., -0.218, 0.]);
            d.scale([1.13, 0.99, 1.13]);
            item(d, k.spit);
            d.pop();
        }
        let Some(m) = *slot else { continue };
        let Some(stack) = m.stack(k) else { continue };
        let raw = m.recipe.raw;
        let meat = raw.strip_prefix("minecraft:");
        let size = match method(i) {
            SKEWER if meat.is_some() => 0.48,
            SKEWER => 0.425,
            PLATE => 0.313,
            _ => 0.345,
        };
        d.push();
        d.translate([p[0], p[1] + lift, p[2]]);
        d.rotate_about(
            [0., 1., 0.],
            if method(i) == PLATE { -7. } else { yaw },
            [0.; 3],
        );
        if meat.is_some() {
            if method(i) == PLATE {
                d.rotate_about([1., 0., 0.], 90., [0.; 3]);
            } else {
                d.rotate_about([0., 0., 1.], if i & 1 == 0 { 14. } else { -14. }, [0.; 3]);
            }
        }
        if raw == "civilization:pine_cone" {
            d.rotate_about([0., 0., 1.], 65., [0.; 3]);
        }
        d.scale([size; 3]);
        let model = if m.burnt() {
            None
        } else if let Some(name) = meat {
            Some(if m.ready() {
                model_id(&format!("cooked_{name}"))
            } else {
                model_id(name)
            })
        } else if m.ready() && raw == "civilization:pine_cone" {
            Some(model_id("open_cone"))
        } else {
            None
        };
        let mut drawn = false;
        if let Some(id) = model
            && let Ok(model) = h.render_assets().model(&id)
        {
            d.push();
            d.translate([-0.5; 3]);
            drawn = d.model(model, 0xffffffff).is_ok();
            d.pop();
        }
        if !drawn {
            let tint = if !m.ready() && m.progress >= m.recipe.done / 2 {
                0xffe6b893
            } else {
                0xffffffff
            };
            d.item_tinted(&stack, ItemDisplayContext::None, None, 0, tint);
        }
        d.pop();
    }
    d.set_light(saved_light);
    d.keep();
}

#[cfg(test)]
mod tests {
    use super::*;
    fn full() -> Kitchen {
        Kitchen {
            spits: 15,
            plate: true,
            ..Kitchen::default()
        }
    }
    fn meal(index: usize) -> Meal {
        Meal {
            recipe: RECIPES[index],
            progress: 0,
            yield_count: 1,
        }
    }
    #[test]
    fn all_fifteen_foods_have_the_expected_methods_and_cooking_windows() {
        let mut totals = [0; 3];
        for (index, r) in RECIPES.iter().enumerate() {
            for (method_idx, i) in [0, 4, 8].into_iter().enumerate() {
                let mut k = full();
                let allowed = (r.methods & method(i)) != 0;
                assert_eq!(
                    k.available(point(i), *r) == Some(i),
                    allowed,
                    "{} at {i}",
                    r.raw
                );
                if !allowed {
                    continue;
                }
                totals[method_idx] += 1;
                k.meals[i] = Some(meal(index));
                for _ in 1..r.done / NORMAL {
                    assert_eq!(k.tick("coals"), 0)
                }
                assert!(!k.meals[i].unwrap().ready());
                assert_eq!(k.tick("coals"), 1 << i);
                assert!(k.meals[i].unwrap().ready());
                for _ in 1..GRACE / NORMAL {
                    assert_eq!(k.tick("coals"), 0)
                }
                assert!(!k.meals[i].unwrap().burnt());
                k.tick("coals");
                assert!(k.meals[i].unwrap().burnt());
            }
        }
        assert_eq!(totals, [7, 8, 12]);
        assert!(recipe("civilization:roasted_clam").is_none());
        assert!(recipe("minecraft:cooked_salmon").is_none());
    }
    #[test]
    fn full_hearth_round_trips_every_slot_and_pine_yield() {
        let mut f = Fire {
            kitchen: full(),
            fuel: UNIT,
            heat: STEADY,
            ..Default::default()
        };
        for i in 0..10 {
            let mut m = meal([0, 1, 3, 7, 4, 9, 10, 14, 12, 5][i]);
            if i == 3 {
                m.yield_count = 2
            }
            assert_eq!(f.kitchen.available(point(i), m.recipe), Some(i));
            f.kitchen.meals[i] = Some(m);
        }
        for r in RECIPES {
            assert!(f.kitchen.available(point(0), *r).is_none())
        }
        for _ in 0..311 {
            f.tick(false);
        }
        let mut restored = Fire::read(&f.save());
        assert_eq!(f, restored);
        for _ in 0..300 {
            f.tick(false);
            restored.tick(false);
        }
        assert_eq!(f, restored);
        assert!(f.kitchen.meals[3].unwrap().ready());
        let mut client = Compound::default();
        f.kitchen.save(&mut client, true);
        assert_eq!(Kitchen::read(&client).visual(), f.kitchen.visual());
    }
    #[test]
    fn client_clears_the_last_ash_meal_and_removed_tools() {
        let mut client = ModBlockEntity::default();
        let mut sync = |kitchen: &Kitchen| {
            let mut tag = Compound::default();
            kitchen.save(&mut tag, true);
            client.merge_update_tag(&tag);
            assert_eq!(Kitchen::read(&client.nbt), *kitchen);
        };

        let mut k = Kitchen::default();
        let mut clam = meal(3);
        clam.progress = clam.recipe.done;
        k.meals[0] = Some(clam);
        sync(&k);
        k.meals[0] = None;
        sync(&k);

        k.spits = 1;
        k.plate = true;
        k.meals[4] = Some(meal(14));
        k.meals[8] = Some(clam);
        sync(&k);
        k.meals[8] = None;
        sync(&k);
        k.plate = false;
        sync(&k);
        k.meals[4] = None;
        sync(&k);
        k.spits = 0;
        sync(&k);
    }
    #[test]
    fn only_buried_food_can_finish_under_cover_or_residual_heat() {
        for stage in ["banked", "hot_ash"] {
            let mut k = full();
            k.meals[0] = Some(meal(5));
            k.meals[4] = Some(meal(8));
            k.meals[9] = Some(meal(3));
            for _ in 0..1500 {
                k.tick(stage);
            }
            assert!(k.meals[0].unwrap().ready());
            assert!(!k.meals[0].unwrap().burnt());
            for i in [4, 9] {
                assert_eq!(k.meals[i].unwrap().progress, 0)
            }
        }
        for i in 0..10 {
            assert_eq!(speed("ash", i), 0);
            assert_eq!(speed("unlit", i), 0);
            assert!(speed("small", i) < speed("coals", i));
            assert!(speed("coals", i) < speed("roaring", i));
        }
    }
    #[test]
    fn equipment_is_required_and_slots_have_distinct_targets() {
        let mut k = Kitchen::default();
        assert_eq!(k.available(point(4), RECIPES[8]), None);
        k.spits = 2;
        assert_eq!(k.available(point(4), RECIPES[8]), Some(5));
        k.plate = true;
        assert_eq!(k.available(point(9), RECIPES[8]), Some(9));
        assert_eq!(k.available(point(8), RECIPES[2]), Some(2));
        for rack in 0u8..32 {
            let mut boxes = vec![];
            outline(&mut boxes, rack);
            assert_eq!(boxes.len(), rack.count_ones() as usize);
        }
    }
    #[test]
    fn bad_or_legacy_data_cannot_invent_portions() {
        let mut nbt = Compound::default();
        assert!(Kitchen::read(&nbt).empty());
        nbt.insert(
            "meals".into(),
            Tag::List(
                [-1, 0, 1, 5, 8, 10]
                    .map(|i| {
                        Tag::compound([
                            ("slot", Tag::Int(i)),
                            ("progress", Tag::Int(i32::MAX)),
                            ("raw", Tag::String("minecraft:beef".into())),
                            ("yield", Tag::Int(100)),
                        ])
                    })
                    .to_vec(),
            ),
        );
        assert!(Kitchen::read(&nbt).empty());
        nbt.insert("griddle".into(), Tag::Int(1));
        let k = Kitchen::read(&nbt);
        assert_eq!(k.meals.iter().flatten().count(), 1);
        assert_eq!(k.meals[8].unwrap().yield_count, 1);
        assert!(k.meals[8].unwrap().burnt());
    }
}
