//! The client's half outside the screens: what it was told, the strip on the HUD, the lines on a
//! food's tooltip and on the two icons, and the vitamins' fog.
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use mod_api::{
    ClientHost, DrawContext, FogData, FogType, GuiDraw, Hand, Holder, Host, Identifier, LivingRef, PlayerRef, Text,
};

use crate::balance::Variety;
use crate::effects::{self, BLINDNESS, Extra};
use crate::nutrient::{ALL, COUNT, MAX, NOTHING, VITAMINS, Values, scaled};
use crate::server::{Foods, Rules};
use crate::state::{NUTRITION, Nutrition};
use crate::table::Source;
use crate::{ID, lock, settings, text};

#[derive(Clone, Debug)]
pub struct Food {
    pub values: Values,
    pub source: Source,
    pub from: Vec<String>,
}

#[derive(Default)]
pub struct Client {
    pub foods: HashMap<String, Food>,
    /// Goes up with every new table.
    pub generation: u32,
    fractions: Vec<f32>,
    extras: Vec<Extra>,
    variety: Option<Variety>,
    /// None for a player who does not eat: in creative, or not in a world.
    pub nutrition: Option<Nutrition>,
    /// What the food in hand would add.
    pub meal: Values,
    hud: bool,
    air: bool,
    /// Rows other mods put on the hunger bar.
    others: i32,
    /// Rows of the ridden mount's hearts.
    mount_rows: i32,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

/// Never call the game while holding this for longer than a read.
pub fn client() -> impl std::ops::DerefMut<Target = Client> {
    struct Held(MutexGuard<'static, Option<Client>>);
    impl std::ops::Deref for Held {
        type Target = Client;
        fn deref(&self) -> &Client {
            self.0.as_ref().expect("filled below")
        }
    }
    impl std::ops::DerefMut for Held {
        fn deref_mut(&mut self) -> &mut Client {
            self.0.get_or_insert_default()
        }
    }
    let mut guard = lock(&CLIENT);
    guard.get_or_insert_default();
    Held(guard)
}

impl Client {
    pub fn take_foods(&mut self, told: Foods) {
        let food = |row: crate::server::FoodRow| {
            let values: Values = row.values.try_into().ok()?;
            let source = Source::ALL.get(row.source as usize).copied().unwrap_or_default();
            Some((row.item, Food { values, source, from: row.from }))
        };
        self.foods = told.foods.into_iter().filter_map(food).collect();
        self.generation += 1;
    }

    pub fn take_rules(&mut self, told: Rules) {
        self.fractions = told.fractions;
        self.extras = told.extras;
        self.variety = Some(Variety {
            enabled: told.variety,
            window: told.window,
            penalty_percent: told.penalty_percent,
            floor_percent: told.floor_percent,
        });
    }

    pub fn fraction(&self, effect: usize) -> f32 {
        self.fractions.get(effect).copied().unwrap_or(0.0)
    }

    /// What repeating `item` leaves of it.
    pub fn multiplier(&self, item: &str) -> f32 {
        match (&self.variety, &self.nutrition) {
            (Some(variety), Some(nutrition)) => variety.multiplier(&nutrition.meals, item),
            _ => 1.0,
        }
    }

    /// What eating `item` now would add.
    pub fn gain(&self, item: &str) -> Values {
        let food = self.foods.get(item);
        food.map_or(NOTHING, |food| scaled(food.values, self.multiplier(item)))
    }
}

pub fn tick(host: &mut dyn ClientHost) {
    let Some(player) = host.local_player() else {
        let mut client = client();
        client.nutrition = None;
        client.hud = false;
        return;
    };
    // The server's copy arrives by itself; until then the bars show the start.
    let nutrition = NUTRITION
        .get_existing(host.attachments(), Holder::Player(player.uuid()))
        .ok()
        .flatten()
        .unwrap_or_default();
    let host: &dyn ClientHost = host;
    let eats = player.is_creative(host) == Some(false) && player.is_spectator(host) == Some(false);
    let held = |hand| held(host, player, hand);
    let hands = [held(Hand::Main), held(Hand::Off)];
    let entity = player.entity();
    let air = entity.is_under_water(host) == Some(true)
        || entity.air_supply(host).zip(entity.max_air_supply(host)).is_some_and(|(air, most)| air < most);
    let others = other_rows(host);
    let mut client = client();
    client.others = others;
    client.nutrition = Some(nutrition);
    client.hud = eats;
    client.air = air;
    client.meal = NOTHING;
    if settings::PREVIEW.on() {
        let gains = hands.iter().flatten().map(|item| client.gain(item));
        client.meal = { gains }.find(|gain| *gain != NOTHING).unwrap_or(NOTHING);
    }
}

fn held(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<String> {
    let stack = LivingRef::new(player.entity()).hand_item(host, hand)?;
    Some(stack.item().id(host))
}

pub fn mounted(hearts: i32) {
    client().mount_rows = (hearts.max(0) + 9) / 10;
}

pub fn left() {
    let mut client = client();
    // The table's number never goes back, so an open list notices.
    *client = Client { generation: client.generation + 1, ..Client::default() };
}

const STRIP: &str = "dynamicnutrition:textures/gui/strip.png";
const STRIP_SIZE: [i32; 2] = [56, 35];
const STRIP_H: i32 = 5;
const SECTION: i32 = 10;
/// From the middle of the screen to the right end of the hunger bar.
const BAR_RIGHT: i32 = 91;
/// From the bottom of the screen to the top of the hunger bar.
const FOOD_UP: i32 = 39;
const ROW: i32 = 10;
const ROW_GAP: i32 = 2;

/// Mods that always draw a row right over the hunger bar: Realistic Survival its thirst.
const ROW_MODS: [&str; 1] = ["realistic_survival"];

fn other_rows(host: &dyn Host) -> i32 {
    let mods = host.mods();
    ROW_MODS.iter().filter(|id| mods.get(id).is_some()).count() as i32
}

/// Draw part of one of the mod's own images, pixel for pixel.
pub fn picture(draw: &mut dyn DrawContext, image: &str, at: [i32; 2], from: [i32; 2], size: [i32; 2], tex: [i32; 2]) {
    let Ok(id) = Identifier::parse(image) else {
        return;
    };
    let ([x, y], [w, h]) = (at, size);
    let uv = from.map(|v| v as f32);
    let picture = GuiDraw::Texture { id, x, y, w, h, uv, src: size, tex, color: u32::MAX };
    if let Err(why) = draw.gui_paint_checked(&[picture]) {
        static TOLD: std::sync::Once = std::sync::Once::new();
        TOLD.call_once(|| eprintln!("{ID}: {image} could not be drawn: {why:?}"));
    }
}

/// `length` pixels of a bar that is full at the most a nutrient can have.
pub fn filled(length: i32, level: f32) -> i32 {
    (length as f32 * level.clamp(0.0, MAX) / MAX).round() as i32
}

/// Where the strip goes: over the hunger bar, and over what stands on it.
fn strip_place([width, height]: [i32; 2], rows: i32, mount_rows: i32, nudge: [i32; 2]) -> [i32; 2] {
    let up = FOOD_UP + ROW * ((mount_rows - 1).max(0) + rows);
    let x = width / 2 + BAR_RIGHT + nudge[0] - STRIP_SIZE[0];
    let y = height - up - ROW_GAP - STRIP_H + nudge[1];
    [x.clamp(0, (width - STRIP_SIZE[0]).max(0)), y.clamp(0, (height - STRIP_H).max(0))]
}

pub fn draw_strip(draw: &mut dyn DrawContext) {
    let (levels, meal, place) = {
        let client = client();
        let Some(nutrition) = client.nutrition.as_ref().filter(|_| client.hud && settings::HUD.on()) else {
            return;
        };
        let nudge = [settings::HUD_X.get(), settings::HUD_Y.get()];
        let place = strip_place(draw.size().map(|v| v as i32), client.others + i32::from(client.air), client.mount_rows, nudge);
        (nutrition.levels, client.meal, place)
    };
    let [left, top] = place;
    picture(draw, STRIP, place, [0, 0], [STRIP_SIZE[0], STRIP_H], STRIP_SIZE);
    for n in 0..COUNT {
        let x = 1 + n as i32 * (SECTION + 1);
        let row = |row: usize| row as i32 * STRIP_H;
        let now = filled(SECTION, levels[n]);
        let then = filled(SECTION, levels[n] + meal[n] as f32);
        if now > 0 {
            picture(draw, STRIP, [left + x, top], [x, row(n + 1)], [now, STRIP_H], STRIP_SIZE);
        }
        if then > now {
            let from = [x + now, row(COUNT + 1)];
            picture(draw, STRIP, [left + x + now, top], from, [then - now, STRIP_H], STRIP_SIZE);
        }
    }
}

/// The lines a food's tooltip gets: what it is worth now, whether it was eaten too often, and with
/// F3 and H where that comes from.
pub fn food_lines(client: &Client, item: &str, advanced: bool, name: impl Fn(&str) -> Text) -> Vec<Text> {
    let Some(food) = client.foods.get(item) else {
        return Vec::new();
    };
    let mut multiplier = client.multiplier(item);
    let mut values = scaled(food.values, multiplier);
    if values == NOTHING {
        (values, multiplier) = (food.values, 1.0);
    }
    let mut worth = Text::literal("");
    let shown = (0..COUNT).filter(|n| values[*n] > 0);
    for (index, n) in shown.enumerate() {
        if index > 0 {
            worth = worth.append(Text::literal("  "));
        }
        let short = text::say(&format!("tooltip.dynamicnutrition.short.{}", ALL[n].name));
        let one = short.append(Text::literal(format!(" {}", values[n])));
        worth = worth.append(text::coloured(one, ALL[n].text_color));
    }
    let mut lines = vec![worth];
    let gray = |line| text::coloured(line, text::DARK_GRAY);
    if multiplier < 1.0 {
        let percent = Text::literal(((multiplier * 100.0).round() as i32).to_string());
        lines.push(gray(Text::translate("tooltip.dynamicnutrition.variety", vec![percent])));
    }
    if advanced {
        lines.push(gray(if food.from.is_empty() {
            text::say(&format!("tooltip.dynamicnutrition.source.{}", food.source.name()))
        } else {
            let from = food.from.iter().enumerate().fold(Text::literal(""), |from, (index, item)| {
                let from = if index > 0 { from.append(Text::literal(", ")) } else { from };
                from.append(name(item))
            });
            Text::translate("tooltip.dynamicnutrition.source.from", vec![from])
        }));
    }
    lines
}

/// An item's name, by its id.
pub fn item_name(host: &dyn ClientHost, id: &str) -> Text {
    let key = Identifier::parse(id).ok().and_then(|id| host.item_key(&id));
    Text::literal(key.map_or_else(|| id.to_owned(), |key| host.hover_name(&mod_api::ItemStack::of(key))))
}

/// The lines under Well Nourished or Malnourished beside the inventory.
pub fn effect_lines(host: &dyn ClientHost, good: bool) -> Vec<Text> {
    let (held, fractions, extras) = {
        let client = client();
        let Some(nutrition) = client.nutrition.as_ref().filter(|_| settings::EFFECT_HOVER.on()) else {
            return Vec::new();
        };
        (nutrition.held, client.fractions.clone(), client.extras.clone())
    };
    let viewer = host.local_player().map(|player| LivingRef::new(player.entity()));
    effects::describe(good, &held, &fractions, &extras, host, viewer)
}

/// How strong the vitamins' Blindness is now, from 0 to 1.
fn blindness() -> f32 {
    let client = client();
    let blind = client.nutrition.as_ref().is_some_and(|nutrition| nutrition.held[VITAMINS] == Some(false));
    if blind && client.hud { client.fraction(BLINDNESS).clamp(0.0, 1.0) } else { 0.0 }
}

/// Where the vanilla effect ends the view, in blocks.
const BLIND_AT: f32 = 5.0;

/// Between the plain view and the vanilla effect's, on a scale that feels even.
fn blind_distance(view: f32, strength: f32) -> f32 {
    if view <= BLIND_AT { view } else { view.powf(1.0 - strength) * BLIND_AT.powf(strength) }
}

pub fn fog(kind: FogType, fog: &mut FogData) {
    let strength = blindness();
    if strength <= 0.0 || kind != FogType::Atmospheric {
        return;
    }
    let far = blind_distance(fog.render_distance_end, strength);
    // Never clearer than it was.
    fog.environmental_start = fog.environmental_start.min(far * 0.25);
    fog.environmental_end = fog.environmental_end.min(far);
    fog.sky_end = fog.sky_end.min(far * 0.8);
    fog.cloud_end = fog.cloud_end.min(far * 0.8);
}

pub fn fog_color(rgb: &mut [f32; 3]) {
    let light = 1.0 - blindness();
    if light < 1.0 {
        *rgb = rgb.map(|part| part * light * light);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_stands_on_the_hunger_bar_and_moves_up_for_air_and_mounts() {
        let at = |air, mount, nudge| strip_place([427, 240], i32::from(air), mount, nudge);
        assert_eq!(at(false, 0, [0, 0]), [213 + 91 - 56, 240 - 39 - 7]);
        assert_eq!(at(true, 0, [0, 0])[1], at(false, 0, [0, 0])[1] - 10);
        assert_eq!(at(false, 1, [0, 0]), at(false, 0, [0, 0]));
        assert_eq!(at(true, 3, [0, 0])[1], at(false, 0, [0, 0])[1] - 30);
        assert_eq!(strip_place([427, 240], 2, 0, [0, 0])[1], at(false, 0, [0, 0])[1] - 20);
        assert_eq!(at(false, 0, [999, 999]), [427 - 56, 235]);
        assert_eq!(at(false, 0, [-999, -999]), [0, 0]);
    }

    fn told() -> Client {
        let mut client = Client::default();
        let row = |item: &str, values: [i32; 5], from: &[&str]| crate::server::FoodRow {
            item: item.into(),
            values: values.to_vec(),
            source: Source::Recipe as i32,
            from: from.iter().map(|from| (*from).into()).collect(),
        };
        client.take_foods(Foods {
            foods: vec![row("a:pie", [10, 0, 3, 0, 0], &["a:x", "a:y"]), row("a:bad", [1; 5], &[])],
        });
        client.take_rules(Rules {
            fractions: vec![0.5; 10],
            extras: Vec::new(),
            variety: true,
            window: 8,
            penalty_percent: 20,
            floor_percent: 30,
        });
        client
    }

    #[test]
    fn a_tooltip_says_what_the_food_is_worth_now() {
        let mut client = told();
        let lines = |client: &Client, advanced| {
            let lines = food_lines(client, "a:pie", advanced, |id| Text::literal(id));
            lines.len()
        };
        assert_eq!((lines(&client, false), lines(&client, true)), (1, 2));
        assert_eq!(client.gain("a:pie"), [10, 0, 3, 0, 0]);
        let meals = vec!["a:pie".to_owned(); 3];
        client.nutrition = Some(Nutrition { meals, ..Nutrition::default() });
        assert_eq!((lines(&client, false), client.gain("a:pie")), (2, [6, 0, 2, 0, 0]));
        assert!(food_lines(&client, "a:rock", true, |id| Text::literal(id)).is_empty());
    }

    #[test]
    fn half_blindness_is_half_way_there() {
        assert_eq!(blind_distance(192.0, 1.0), 5.0);
        assert_eq!(blind_distance(4.0, 1.0), 4.0);
        assert!((blind_distance(192.0, 0.5) - (192.0_f32 * 5.0).sqrt()).abs() < 1e-3);
        assert_eq!(blind_distance(192.0, 0.0), 192.0);
    }
}
