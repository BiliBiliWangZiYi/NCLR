//! `addon.vanilla`: the block and entity lines of the game's own content.
use crate::accessor::*;
use crate::client::*;
use crate::names::{mod_name_of_stack, tag_str};
use crate::render::{self, decimal, scaled, theme};
use crate::state::cfg;
use crate::text::*;
use crate::ui::{self, Align, Armor, BoxProgress, Health, HeartType, Kind, MessageType, Node, NodeExt, Tooltip};
use crate::{a11y, cx};
use mod_api::*;
use std::cell::Cell;

macro_rules! is {
    ($($path:literal)|+) => { |c: &Ctx<'_>| c.a.block().is_some_and(|b| [$(concat!("minecraft:", $path)),+].contains(&b.id.as_str())) };
}
macro_rules! mob {
    ($($path:literal)|+) => { |c: &Ctx<'_>| c.a.entity().is_some_and(|e| e.any(&[$($path),+])) };
}

fn head(c: &Ctx<'_>) -> bool {
    c.a.block().is_some_and(|b| b.is_be("skull"))
}
fn sign(c: &Ctx<'_>) -> bool {
    c.a.block().is_some_and(|b| b.id.ends_with("_sign"))
}
fn shelf(c: &Ctx<'_>) -> bool {
    c.a.block().is_some_and(|b| b.is_be("shelf") || b.is_be("chiseled_bookshelf"))
}
fn horse(c: &Ctx<'_>) -> bool {
    c.a.entity().is_some_and(EntityAcc::is_horse)
}
fn command(c: &Ctx<'_>) -> bool {
    c.a.block().is_some_and(|b| b.id.ends_with("command_block"))
}

pub static TABLE: &[Provider] = &[
    p("minecraft:brewing_stand", is!("brewing_stand"), brewing),
    p("minecraft:horse_stats", horse, horse_stats),
    p("minecraft:item_frame", mob!("item_frame" | "glow_item_frame"), item_frame),
    p("minecraft:potion_effects", any_living, effects),
    p("minecraft:mob_growth", any_living, growth),
    p("minecraft:mob_breeding", any_living, breeding),
    p("minecraft:tnt_stability", is!("tnt"), tnt),
    p("minecraft:beehive", is!("beehive" | "bee_nest"), beehive),
    p("minecraft:note_block", is!("note_block"), note_block),
    p("minecraft:armor_stand", mob!("armor_stand"), armor_stand),
    p("minecraft:painting", mob!("painting"), painting),
    p("minecraft:next_entity_drop", mob!("chicken" | "armadillo" | "sniffer"), next_drop),
    p("minecraft:harvest_tool", any_block, harvest_line).at(8000),
    p("minecraft:command_block", command, command_block),
    p("minecraft:enchantment_power", any_block, enchantment_power).at(-400),
    p("minecraft:total_enchantment_power", is!("enchanting_table"), total_power).at(-400),
    p("minecraft:player_head", head, player_head),
    Provider::icon_only("minecraft:item_ber", |c| head(c) || is!("decorated_pot")(c), item_ber).required(),
    p("minecraft:villager_profession", mob!("villager" | "zombie_villager"), profession),
    p("minecraft:villager_restock", mob!("villager"), restock),
    p("minecraft:item_tooltip", mob!("item"), item_tooltip),
    p("minecraft:furnace", is!("furnace" | "smoker" | "blast_furnace"), furnace),
    p("minecraft:animal_owner", any_entity, owner),
    Provider::icon_only("minecraft:falling_block", mob!("falling_block"), falling_block).required(),
    p("minecraft:entity_health", any_living, health).at(-8000).required(),
    p("minecraft:redstone", any_block, redstone),
    p("minecraft:hopper_lock", is!("hopper"), hopper_lock).at(NAME + 10).required(),
    p("minecraft:crop_progress", any_block, crop).icon(crop_icon),
    p("minecraft:jukebox", is!("jukebox"), jukebox),
    p("minecraft:lectern", is!("lectern"), lectern),
    p("minecraft:mob_spawner", is!("spawner" | "trial_spawner"), spawner).at(NAME + 10),
    p("minecraft:mob_spawner", mob!("spawner_minecart"), spawner_cart).at(NAME + 10),
    p("minecraft:mob_spawner.cooldown", is!("trial_spawner"), spawner_cooldown).required(),
    p("minecraft:shelf", shelf, shelf_line).at(1001).icon(shelf_icon),
    Provider::icon_only("minecraft:item_display", mob!("item_display"), item_display).required(),
    Provider::icon_only("minecraft:block_display", mob!("block_display"), block_display).required(),
    p("minecraft:zombie_villager", mob!("zombie_villager"), zombie_villager),
    p("minecraft:waxed", sign, waxed_sign).at(NAME + 10).icon(waxed_sign_icon),
    p("minecraft:waxed", mob!("copper_golem"), waxed_golem).at(NAME + 10).icon(golem_icon),
    p("minecraft:pet_armor", any_living, pet_armor).required(),
    p("minecraft:sulfur_cube", mob!("sulfur_cube"), sulfur_cube),
];

fn stack_node(c: &Ctx<'_>, id: &str) -> Node {
    ui::small_item(c.item(id))
}

fn sent_item(c: &Ctx<'_>, key: &str) -> Option<ItemStack> {
    c.a.get(key).and_then(|t| get_item(c.h, t)).map(|s| s.0)
}

fn time(c: &Ctx<'_>, ticks: i32) -> Text {
    seconds(ticks, c.tick_rate(), false)
}

fn owner(c: &Ctx<'_>, t: &mut Tooltip) {
    let sent = c.a.get("minecraft:animal_owner").and_then(|n| c.h.text_from_nbt(n).ok().flatten());
    if let Some(n) = sent {
        t.add_text(tr("jade.owner", [n]));
    }
}

const SLOTS: [EquipmentSlot; 8] = [
    EquipmentSlot::MainHand,
    EquipmentSlot::OffHand,
    EquipmentSlot::Feet,
    EquipmentSlot::Legs,
    EquipmentSlot::Chest,
    EquipmentSlot::Head,
    EquipmentSlot::Body,
    EquipmentSlot::Saddle,
];

fn armor_stand(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(l) = c.living() else { return };
    let mut empty = true;
    for s in SLOTS.into_iter().filter_map(|s| l.equipment(c.h, s)) {
        let name = strip_color(hover(c.h, &s));
        t.add(ui::small_item(Some(s)));
        t.append_text(name);
        t.set_line_margin(-1, false, 0);
        empty = false;
    }
    if !empty {
        t.set_line_margin(-1, false, 1);
    }
}

fn beehive(c: &Ctx<'_>, t: &mut Tooltip) {
    let level = c.a.block().and_then(|b| b.prop_int(c.h, "honey_level")).unwrap_or(0);
    let value = tr("jade.fraction", [lit(level.to_string()), lit("5")]);
    t.add_text(tr("jade.beehive.honey", [if level == 5 { success(value) } else { info(value) }]));
    if let Some(b) = c.a.int("minecraft:beehive") {
        let bees = num(b.abs().into());
        t.add_text(tr("jade.beehive.bees", [if b > 0 { success(bees) } else { info(bees) }]));
    }
}

fn block_display(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    let block = c.h.block_key(&shown_block(c.a.get("$nbt"))?)?;
    block_stack(c.h, block).map(|s| ui::item(Some(s), 1.0, None))
}

fn item_display(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    shown_item(c.h, c.a.get("$nbt")).map(|s| ui::item(Some(s), 1.0, None))
}

/// A block being mined as of the last tick.
#[derive(Clone, Copy)]
pub struct Breaking {
    /// `destroyProgress` and what a tick adds to it.
    done: f32,
    step: f32,
    correct: bool,
}

thread_local! {
    static BREAKING_ALPHA: Cell<f32> = const { Cell::new(0.0) };
    static BREAKING: Cell<Option<Breaking>> = const { Cell::new(None) };
}

/// `MultiPlayerGameMode.destroyBlockPos` and `destroyProgress` while mining.
pub fn breaking(h: &dyn ClientHost) -> Option<([i32; 3], f32)> {
    match h.local_player()?.block_breaking(h)? {
        BlockBreakingState::Breaking { position, progress, .. } => Some(([position.x, position.y, position.z], progress)),
        _ => None,
    }
}

/// Notes the block the player mines, after each client tick.
pub fn note_breaking(h: &dyn ClientHost, n: &dyn Native) {
    let read = || {
        let (pos, done) = breaking(h)?;
        let state = h.client_session().client_level()?.block_state(h, pos)?;
        let correct = h.local_player()?.has_correct_tool_for_drops(h, state) != Some(false);
        Some(Breaking { done, step: n.breaking_step(), correct })
    };
    BREAKING.set(read());
}

/// `BreakingProgressProvider.getProgress`; `partial` is the game time's partial tick.
pub fn breaking_progress(partial: f32, delta: f32) -> Option<BoxProgress> {
    let on = cfg().plugin.get(&id("minecraft:breaking_progress"));
    let Some(b) = BREAKING.get().filter(|_| on) else {
        BREAKING_ALPHA.set(0.0);
        return None;
    };
    let mut alpha = (BREAKING_ALPHA.get() + delta * 0.1).min(0.6);
    let progress = if b.done + b.step >= 1.0 {
        alpha = 1.0;
        1.0
    } else {
        (b.done + partial * b.step).clamp(0.0, 1.0)
    };
    BREAKING_ALPHA.set(alpha);
    let ty = if b.correct { MessageType::Title } else { MessageType::Failure };
    Some(BoxProgress { progress, ty, color: None, alpha })
}

fn brewing(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(d) = c.a.get("minecraft:brewing_stand") else { return };
    let n = |k: &str| d.get(k).and_then(int).unwrap_or(0) as i32;
    let fuel = num(n("fuel").into());
    t.add(stack_node(c, "minecraft:blaze_powder").silent());
    let said = tr("narration.jade.brewingStand.fuel", [lit(n("fuel").to_string())]);
    t.append(render::text(info(fuel)).narrate(said));
    if n("time") > 0 {
        t.append(ui::spacer(5, 0));
        t.append(stack_node(c, "minecraft:clock").silent());
        t.append_text(time(c, n("time")));
    }
}

fn command_block(c: &Ctx<'_>, t: &mut Tooltip) {
    let s = c.a.get("minecraft:command_block").and_then(tag_str).unwrap_or_default();
    if !s.trim().is_empty() {
        t.add_text(lit(format!("> {s}")));
    }
}

fn crop_icon(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    let item = match c.a.block()?.id.as_str() {
        "minecraft:wheat" => "minecraft:wheat",
        "minecraft:beetroots" => "minecraft:beetroot",
        _ => return None,
    };
    Some(ui::item(c.item(item), 1.0, None))
}

fn crop(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    // `CropBlock`, `NetherWartBlock` and the `BonemealableBlock`s with an age.
    let max = match b.id.strip_prefix("minecraft:").unwrap_or_default() {
        "wheat" | "carrots" | "potatoes" | "melon_stem" | "pumpkin_stem" => 7,
        "beetroots" | "nether_wart" | "sweet_berry_bush" => 3,
        "torchflower_crop" | "cocoa" => 2,
        "pitcher_crop" | "mangrove_propagule" => 4,
        _ => return,
    };
    let growth = b.prop_int(c.h, "age").unwrap_or(0) as f32 / max as f32;
    let value = if growth < 1.0 {
        // `%.0f` rounds halves up.
        info(lit(format!("{}%", (growth * 100.0 + 0.5).floor())))
    } else {
        success(tr("tooltip.jade.crop_mature", []))
    };
    t.add_text(tr("tooltip.jade.crop_growth", [value]));
}

/// `ClientProxy.getEnchantPowerBonus`.
fn power_of(c: &Ctx<'_>, state: BlockState) -> f32 {
    if c.h.block_in_tag(state.block(), "minecraft:enchantment_power_provider") != Some(true) {
        return 0.0;
    }
    c.h.block_states().enchant_power_bonus(state).unwrap_or(0.0)
}

fn power_line(t: &mut Tooltip, power: f32) {
    if power > 0.0 {
        t.add_text(tr("jade.ench_power", [info(num(power.into()))]));
    }
}

fn enchantment_power(c: &Ctx<'_>, t: &mut Tooltip) {
    if let Some(b) = c.a.block() {
        power_line(t, power_of(c, b.state));
    }
}

fn total_power(c: &Ctx<'_>, t: &mut Tooltip) {
    let (Some(b), Some(level)) = (c.a.block(), c.h.client_session().client_level()) else { return };
    let at = |o: [i32; 3]| level.block_state(c.h, std::array::from_fn(|i| b.at.pos[i] + o[i]));
    let mut power = 0.0;
    for y in 0..=1 {
        for x in -2i32..=2 {
            for z in -2i32..=2 {
                if x.abs() != 2 && z.abs() != 2 {
                    continue;
                }
                // `isValidBookShelf`: the block between must let the power through.
                let open = at([x / 2, y, z / 2])
                    .is_some_and(|s| c.h.block_in_tag(s.block(), "minecraft:enchantment_power_transmitter") == Some(true));
                if open {
                    power += at([x, y, z]).map_or(0.0, |s| power_of(c, s));
                }
            }
        }
    }
    power_line(t, power);
}

fn health_node(c: &Ctx<'_>, max: f32, health: f32, absorption: f32, frozen: bool) -> (Node, bool) {
    let int = |k: &str| c.int(k);
    let mut heart = if frozen { HeartType::Frozen } else { HeartType::Normal };
    let count = max.ceil() as i32 + absorption.ceil() as i32;
    let (mut text, mut per_line, mut lines, mut icons) = (None, 1, 1, 1);
    if count > int("minecraft:entity_health.max_for_render") {
        let (mut shown, mut top) = (health + absorption, max);
        if !c.on("minecraft:entity_health.show_fractions") {
            (shown, top) = (shown.ceil(), top.ceil());
        }
        if absorption > 0.0 {
            heart = HeartType::Absorbing;
        }
        text = Some(format!("{}/{}", decimal(shown.into(), 2), decimal(top.into(), 2)));
    } else {
        let row = int("minecraft:entity_health.icons_per_line");
        icons = (count as f32 * 0.5).ceil() as i32;
        per_line = row.min(icons);
        lines = (icons as f32 / row as f32).ceil() as i32;
    }
    let (w, h) = icon_size(text.as_deref(), per_line, lines);
    let shown = text.is_some();
    let kind = Kind::Health(Health { heart, max, health, absorption, text, per_line, lines, icons, track: None });
    (ui::node(w, h, None, kind).tag(id("minecraft:entity_health")), shown)
}

fn icon_size(text: Option<&str>, per_line: i32, lines: i32) -> (i32, i32) {
    match text {
        Some(s) => (cx::text_width(&lit(s)) + 10, 9),
        None => (8 * per_line + 1, 5 + 4 * lines),
    }
}

fn armor_node(c: &Ctx<'_>, armor: f32) -> (Node, bool) {
    let (mut text, mut per_line, mut lines, mut icons) = (None, 1, 1, 1);
    if armor > c.int("minecraft:entity_armor.max_for_render") as f32 {
        let v = if c.on("minecraft:entity_health.show_fractions") { armor } else { armor.ceil() };
        text = Some(decimal(v.into(), 2));
    } else {
        let row = c.int("minecraft:entity_health.icons_per_line");
        icons = (armor * 0.5).ceil() as i32;
        per_line = row.min(icons);
        lines = (armor * 0.5 / row as f32).ceil() as i32;
    }
    let (w, h) = icon_size(text.as_deref(), per_line, lines);
    let shown = text.is_some();
    let kind = Kind::Armor(Armor { armor, text, per_line, lines, icons });
    (ui::node(w, h, None, kind).tag(id("minecraft:entity_armor")), shown)
}

/// `isHealthVisible`.
pub fn health_visible(e: &EntityAcc) -> bool {
    !e.any(&["armor_stand", "creaking"])
}

fn health(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some((e, l)) = c.a.entity().zip(c.living()) else { return };
    let mut nodes = Vec::new();
    let mut texts = 0;
    if c.on("minecraft:entity_health") && health_visible(e) {
        let max = l.number("max").unwrap_or(20.0) as f32;
        let now = l.number("health").map_or(max, |v| v as f32);
        let extra = c.a.get("minecraft:entity_health").and_then(float).unwrap_or(0.0);
        let frozen = l.number("frozen").unwrap_or(0.0) >= 140.0;
        let (n, text) = health_node(c, max, now, extra, frozen);
        nodes.push(n);
        texts += i32::from(text);
    }
    let armor = l.number("armor").unwrap_or(0.0).floor() as f32;
    if c.on("minecraft:entity_armor") && armor > 0.0 {
        let (n, text) = armor_node(c, armor);
        nodes.push(n);
        texts += i32::from(text);
    }
    if texts == 2 {
        let armor = nodes.remove(1);
        t.add(nodes.remove(0));
        t.append(ui::spacer(4, 0));
        t.append(armor);
    } else {
        nodes.into_iter().for_each(|n| t.add(n));
    }
}

pub fn float(t: &Tag) -> Option<f32> {
    match *t {
        Tag::Float(v) => Some(f32::from_bits(v)),
        _ => int(t).map(|v| v as f32),
    }
}

fn falling_block(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    let name = c.nbt("BlockState")?.get("Name").and_then(tag_str)?;
    let block = c.h.block_key(&name)?;
    block_stack(c.h, block).map(|s| ui::item(Some(s), 1.0, None))
}

fn furnace(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(d) = c.a.get("minecraft:furnace") else { return };
    let n = |k: &str| d.get(k).and_then(int).unwrap_or(0) as f32;
    let Some(Tag::List(items)) = d.get("items") else { return };
    let mut stacks: Vec<Option<ItemStack>> = items.iter().map(|t| get_item(c.h, t).map(|s| s.0)).collect();
    if stacks.iter().all(Option::is_none) {
        return;
    }
    stacks.resize(3, None);
    let node = |s: &Option<ItemStack>| ui::item(s.clone(), 1.0, None).align_self(Align::Center);
    t.add(node(&stacks[0]));
    t.append(node(&stacks[1]));
    let progress = if n("total") == 0.0 { 0.0 } else { n("progress") / n("total") };
    let arrow = ui::progress_arrow(progress).align_self(Align::Center);
    t.append(arrow.settings(|s| ui::Settings { left: 3, right: 3, ..s }));
    t.append(node(&stacks[2]));
}

fn hopper_lock(c: &Ctx<'_>, t: &mut Tooltip) {
    if c.a.int("minecraft:hopper_lock") != Some(1) {
        return;
    }
    if c.on("minecraft:redstone") || access_on(c, "jade_access:block") {
        let name = t.string(&id("jade:object_name"));
        a11y::replace_title(t, &name, "block.locked");
    }
}

fn horse_stats(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some((e, l)) = c.a.entity().zip(c.living()) else { return };
    let mut line = |key: &str, value: f64, max: f64| {
        let v = info(num(value));
        let v = if c.a.details { tr("jade.fraction", [v, num(max)]) } else { v };
        t.add_text(tr(key, [v]));
    };
    if e.any(&["llama", "trader_llama"]) {
        return line("jade.llamaStrength", c.nbt("Strength").and_then(int).unwrap_or(0) as f64, 5.0);
    }
    if e.any(&["camel", "camel_husk"]) {
        return;
    }
    let jump = |s: f64| 4.53680079 * s * s + 1.61431730 * s - 0.22656224;
    let speed = |s: f64| s * 43.171815466666658 - 0.000000339999999;
    // `AbstractHorse.MAX_JUMP_STRENGTH` and `MAX_MOVEMENT_SPEED`.
    if let Some(v) = l.number("jump") {
        line("jade.horseStat.jump", jump(v), jump(f64::from(1.0f32)));
    }
    if let Some(v) = l.number("speed") {
        line("jade.horseStat.speed", speed(v), speed(f64::from(0.3375f32)));
    }
}

fn item_ber(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    let b = c.a.block()?;
    b.be?;
    let mut stack = c.picked().or_else(|| block_stack(c.h, b.state.block()))?;
    if let Some(nbt) = b.nbt(c.h) {
        crate::state_item::apply(c.h, &mut stack, b, nbt);
    }
    Some(ui::item(Some(stack), 1.0, None))
}

fn item_frame(c: &Ctx<'_>, t: &mut Tooltip) {
    if let Some(s) = framed(c) {
        t.add_text(strip_color(hover(c.h, &s)));
    }
}

fn framed(c: &Ctx<'_>) -> Option<ItemStack> {
    match c.nbt("Item")? {
        Tag::Compound(n) => ItemStack::from_saved_nbt(c.h, n),
        _ => None,
    }
}

fn item_tooltip(c: &Ctx<'_>, t: &mut Tooltip) {
    const MAX: i32 = 250;
    let Some(s) = c.a.entity().and_then(|e| item_of(c.h, e, c.a.get("$nbt"))) else { return };
    let name = mod_name_of_stack(&s);
    for mut line in lines(c.h, &s).into_iter().skip(1) {
        line.style.color = None;
        if strip_codes(&cx::string(&line)) == name {
            continue;
        }
        if cx::text_width(&line) > MAX {
            let cut = crate::names::substr_by_width(&cx::string(&line), MAX - 5);
            t.add_text(lit(format!("{cut}..")));
        } else {
            t.add_text(line);
        }
    }
}

fn jukebox(c: &Ctx<'_>, t: &mut Tooltip) {
    if c.a.get("minecraft:jukebox").is_none() {
        return;
    }
    let Some(s) = sent_item(c, "minecraft:jukebox") else {
        return t.add_text(tr("tooltip.jade.empty", []));
    };
    let name = c.h.jukebox_song(&s).map_or_else(|| hover(c.h, &s), |s| s.description);
    t.add_text(tr("record.nowPlaying", [strip_color(name)]));
}

fn lectern(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(s) = sent_item(c, "minecraft:lectern") else { return };
    let name = hover(c.h, &s);
    t.add(ui::small_item(Some(s)));
    let said = tr("narration.jade.bookName", [name.clone()]);
    t.append(render::text(strip_color(name)).narrate(said));
}

fn breeding(c: &Ctx<'_>, t: &mut Tooltip) {
    let v = c.a.int("minecraft:mob_breeding").unwrap_or(0);
    if v == -1 {
        t.add_text(tr("jade.mobbreeding.fed", []));
    } else if v > 0 {
        let allay = c.a.entity().is_some_and(|e| e.is("allay"));
        let key = if allay { "jade.mobduplication.time" } else { "jade.mobbreeding.time" };
        t.add_text(tr(key, [time(c, v)]));
    }
}

fn growth(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some((e, l)) = c.a.entity().zip(c.living()) else { return };
    let baby = e.is("tadpole") || l.is("baby");
    if baby && c.nbt("AgeLocked").and_then(int) == Some(1) {
        return t.add_text(tr("jade.mobgrowth.time", [info(tr("jade.mobgrowth.paused", []))]));
    }
    if let Some(v) = c.a.int("minecraft:mob_growth").filter(|v| *v > 0) {
        t.add_text(tr("jade.mobgrowth.time", [time(c, v)]));
    }
}

fn spawner_cooldown(c: &Ctx<'_>, t: &mut Tooltip) {
    if !c.on("minecraft:mob_spawner") {
        return;
    }
    if let Some(v) = c.a.int("minecraft:mob_spawner.cooldown").filter(|v| *v >= 0) {
        t.add_text(tr("jade.trial_spawner_cd", [time(c, v)]));
    }
}

/// The display entity's name: the custom name in the spawn data, else its type's.
fn spawned(c: &Ctx<'_>, data: Option<&Tag>) -> Option<Text> {
    let entity = data?.get("entity")?;
    let kind = entity.get("id").and_then(tag_str)?;
    let custom = entity.get("CustomName").and_then(|n| c.h.text_from_nbt(n).ok().flatten());
    Some(custom.unwrap_or_else(|| type_text(&Id::full(&kind))))
}

struct Id;
impl Id {
    /// The id with its namespace.
    fn full(s: &str) -> String {
        if s.contains(':') { s.into() } else { format!("minecraft:{s}") }
    }
}

fn spawner_title(t: &mut Tooltip, name: Text, inside: Option<Text>) {
    if let Some(i) = inside {
        t.replace_text(&id("jade:object_name"), title(tr("jade.spawner", [name, i])));
    }
}

fn spawner(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let nbt = b.nbt(c.h).unwrap_or_default();
    let data = field(&nbt, if b.is_be("mob_spawner") { "SpawnData" } else { "spawn_data" });
    spawner_title(t, block_text(&b.id), spawned(c, data));
}

fn spawner_cart(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(name) = c.a.entity().and_then(|e| entity_name(c.h, e, None)) else { return };
    spawner_title(t, name, spawned(c, c.nbt("SpawnData")));
}

fn next_drop(c: &Ctx<'_>, t: &mut Tooltip) {
    for (key, text) in
        [("NextEggIn", "jade.nextEgg"), ("NextScuteIn", "jade.nextScute"), ("NextSniffIn", "jade.nextSniff")]
    {
        if let Some(v) = c.a.int(key) {
            t.add_text(tr(text, [time(c, v)]));
        }
    }
}

fn note_block(c: &Ctx<'_>, t: &mut Tooltip) {
    const PITCH: [&str; 12] = ["F♯/G♭", "G", "G♯/A♭", "A", "A♯/B♭", "B", "C", "C♯/D♭", "D", "D♯/E♭", "E", "F"];
    let Some(b) = c.a.block() else { return };
    let instrument = b.prop(c.h, "instrument").unwrap_or_default();
    let key = format!("jade.instrument.{instrument}");
    let name = template(&key).unwrap_or_else(|| {
        instrument.split('_').map(capitalize).collect::<Vec<_>>().join(" ")
    });
    // `NoteBlockInstrument.isTunable`: not the mob heads.
    let heads = ["zombie", "skeleton", "creeper", "dragon", "wither_skeleton", "piglin", "custom_head"];
    if heads.contains(&instrument.as_str()) {
        return t.add_text(lit(name));
    }
    let note = b.prop_int(c.h, "note").unwrap_or(0) as usize;
    let light = theme().is_some_and(|t| t.light);
    let octave = if light { ["5", "1", "9"] } else { ["f", "e", "6"] };
    t.add_text(lit(format!("{name} \u{a7}{}{}", octave[(note / 12).min(2)], PITCH[note % 12])));
}

fn painting(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(v) = c.a.get("$painting").or_else(|| c.nbt("variant")) else { return };
    let text = |k: &str| v.get(k).and_then(|n| c.h.text_from_nbt(n).ok().flatten());
    // A variant of a data pack may be written out in the entity itself.
    let (name, author) = (text("title"), text("author"));
    if let Some(n) = name {
        t.add_text(warning(n));
    }
    if let Some(a) = author {
        t.add_text(a);
    }
}

fn pet_armor(c: &Ctx<'_>, t: &mut Tooltip) {
    let pet = c.a.entity().is_some_and(|e| e.is_ownable() || e.is("happy_ghast"));
    let mode = c.mode("minecraft:pet_armor");
    if !pet || mode == "OFF" {
        return;
    }
    let Some(s) = sent_item(c, "minecraft:pet_armor") else { return };
    let wears = ItemResource::of(&s).damageable(c.h);
    if mode == "SHOW_DAMAGEABLE" && !wears {
        return;
    }
    let name = hover(c.h, &s);
    let mut text = render::text(name.clone());
    if wears {
        let max = c.h.item_default_component(s.item(), "minecraft:max_damage").as_ref().and_then(int).unwrap_or(0);
        let left = max as i32 - s.damage() as i32;
        let said = format_string("narration.jade.item_durability", &[cx::string(&name).into(), left.into()]);
        text = text.narrate(lit(said));
    }
    t.add(ui::small_item(Some(s)));
    t.append(text);
}

fn player_head(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(nbt) = c.a.block().and_then(|b| b.nbt(c.h)) else { return };
    let object = id("jade:object_name");
    if let Some(n) = field(&nbt, "custom_name").and_then(|n| c.h.text_from_nbt(n).ok().flatten()) {
        return t.replace_text(&object, title(n));
    }
    let Some(profile) = field(&nbt, "profile") else { return };
    let own = tag_str(profile).or_else(|| profile.get("name").and_then(tag_str));
    let name = own.or_else(|| match profile.get("id")? {
        // Only the server can look a profile up.
        _ => c.a.get("$owner").and_then(tag_str),
    });
    let Some(mut name) = name.filter(|n| !n.trim().is_empty()) else { return };
    if !name.contains(' ') && !name.contains('\u{a7}') {
        name = cx::string(&tr("block.minecraft.player_head.named", [lit(name)]));
    }
    t.replace_text(&object, title(lit(name)));
}

fn redstone(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let signal = c.a.int("minecraft:redstone").map(|v| info(num(v.into())));
    match b.id.as_str() {
        "minecraft:lever" => {
            let on = b.prop(c.h, "powered").as_deref() == Some("true");
            let state = tr(if on { "tooltip.jade.state_on" } else { "tooltip.jade.state_off" }, []);
            return t.add_text(tr("tooltip.jade.state", [if on { success(state) } else { danger(state) }]));
        }
        "minecraft:repeater" => {
            let delay = b.prop_int(c.h, "delay").unwrap_or(1);
            return t.add_text(tr("tooltip.jade.delay", [info(num(delay.into()))]));
        }
        "minecraft:comparator" => {
            let compare = b.prop(c.h, "mode").as_deref() == Some("compare");
            let key = if compare { "tooltip.jade.mode_comparator" } else { "tooltip.jade.mode_subtractor" };
            t.add_text(tr("tooltip.jade.mode", [info(tr(key, []))]));
            if let Some(s) = signal {
                t.add_text(tr("tooltip.jade.power", [s]));
            }
            return;
        }
        "minecraft:calibrated_sculk_sensor" => {
            if let Some(s) = signal {
                t.add_text(tr("jade.input_signal", [s]));
            }
        }
        _ => {}
    }
    if let Some(p) = b.prop_int(c.h, "power") {
        t.add_text(tr("tooltip.jade.power", [info(num(p.into()))]));
    }
}

fn hit_book(c: &Ctx<'_>) -> Option<ItemStack> {
    if c.a.details { None } else { sent_item(c, "minecraft:shelf") }
}

fn shelf_icon(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    hit_book(c).map(|s| ui::item(Some(s), 1.0, None))
}

fn shelf_line(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(s) = hit_book(c) else { return };
    t.remove(&id("minecraft:item_storage"));
    t.add_text(strip_color(hover(c.h, &s)));
    for l in stored_enchantments(c.h, &s) {
        t.add_text(l);
    }
}

fn effects(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(Tag::List(list)) = c.a.get("minecraft:potion_effects") else { return };
    struct Effect {
        id: String,
        duration: i32,
        amplifier: i32,
        ambient: bool,
        update: i64,
        ms: i64,
    }
    let now = crate::now_ms();
    let mut all: Vec<Effect> = list
        .iter()
        .filter_map(|e| {
            let n = |k: &str| e.get(k).and_then(int).unwrap_or(0);
            Some(Effect {
                id: e.get("id").and_then(tag_str)?,
                duration: n("duration") as i32,
                amplifier: n("amplifier") as i32,
                ambient: n("ambient") != 0,
                update: n("update"),
                ms: now - n("add") - 20,
            })
        })
        .filter(|e| e.ms > 0 && !crate::access::hidden(|h| h.effects.contains(&e.id)))
        .collect();
    // Newest first, then `MobEffectInstance.compareTo`: ambient, infinite, duration.
    let long = |e: &Effect| if e.duration == -1 { i32::MAX } else { e.duration };
    all.sort_by(|a, b| {
        let both = (long(a) <= 32147 || long(b) <= 32147) && !(a.ambient && b.ambient);
        let rest = if both { (a.ambient, long(a)).cmp(&(b.ambient, long(b))) } else { a.ambient.cmp(&b.ambient) };
        b.update.cmp(&a.update).then(rest)
    });
    all.truncate(usize::try_from(c.int("minecraft:potion_effects.limit")).unwrap_or(0));
    let scale = if all.len() > 2 { 0.75 } else { 1.0 };
    let animation = c.cfg.overlay.animation;
    let mut inner = Tooltip::default();
    for e in &all {
        let alpha = if animation && e.ms < 480 { e.ms as f32 / 480.0 } else { 1.0 };
        let mut name = tr(&format!("effect.{}", e.id.replace([':', '/'], ".")), []);
        if e.amplifier >= 1 {
            let key = format!("enchantment.level.{}", e.amplifier + 1);
            let level = if has(&key) { tr(&key, []) } else { lit((e.amplifier + 1).to_string()) };
            name = name.append(lit(" ")).append(level);
        }
        let duration = if e.duration == -1 {
            i18n("effect.duration.infinite")
        } else {
            tick_duration(e.duration, c.tick_rate())
        };
        let line = tr("jade.potion", [name, lit(duration)]);
        let key = c.h.effect_key(&e.id);
        let line = match key.and_then(|k| k.category(c.h)) {
            Some(EffectCategory::Beneficial) => success(line),
            Some(EffectCategory::Harmful) => danger(line),
            _ => info(line),
        };
        let n = scaled(render::text(line), scale);
        if let Kind::Text { alpha: a, .. } = &mut n.borrow_mut().kind {
            *a = alpha;
        }
        inner.add(n);
    }
    let Some(style) = theme().map(|t| t.nested_box_style.clone()) else { return };
    t.add(ui::boxed(inner, style).flex_grow(1));
}

fn sulfur_cube(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(l) = c.living() else { return };
    if let Some(s) = l.equipment(c.h, EquipmentSlot::Body) {
        let name = strip_color(hover(c.h, &s));
        t.add(ui::small_item(Some(s)));
        t.append_text(name);
    }
}

fn tnt(c: &Ctx<'_>, t: &mut Tooltip) {
    if c.a.block().and_then(|b| b.prop(c.h, "unstable")).as_deref() == Some("true") {
        t.add_text(danger(tr("jade.tnt.unstable", [])));
    }
}

fn profession(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(d) = c.nbt("VillagerData") else { return };
    let level = d.get("level").and_then(int).unwrap_or(1);
    let Some(p) = d.get("profession").and_then(tag_str).map(|p| Id::full(&p)) else { return };
    let mut line = tr(&format!("entity.minecraft.villager.{}", p.trim_start_matches("minecraft:").replace([':', '/'], ".")), []);
    // Only a profession with a work sound has levels.
    if !matches!(p.as_str(), "minecraft:none" | "minecraft:nitwit") && (1..=5).contains(&level) {
        line = line.append(lit(" - ")).append(tr(&format!("merchant.level.{level}"), []));
    }
    t.add_text(line);
}

fn restock(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(d) = c.a.get("minecraft:villager_restock") else { return };
    let n = |k: &str| d.get(k).and_then(int).unwrap_or(0) as i32;
    if n("ticks") <= 0 {
        return t.add_text(tr("jade.villagerRestock.ready", []));
    }
    let key = if n("today") >= 2 { "jade.villagerRestock.limit" } else { "jade.villagerRestock.time" };
    t.add_text(tr(key, [time(c, n("ticks"))]));
}

fn waxed_icon(c: &Ctx<'_>, icon: Node, waxed: bool) -> Node {
    if waxed { ui::compound(icon, ui::item(c.item("minecraft:honeycomb"), 0.5, None)) } else { icon }
}

fn sign_waxed(c: &Ctx<'_>) -> bool {
    c.a.block().and_then(|b| b.nbt(c.h)).is_some_and(|n| flag(&n, "is_waxed"))
}

fn waxed_sign_icon(c: &Ctx<'_>, now: Option<&Node>) -> Option<Node> {
    match c.picked() {
        Some(s) => Some(waxed_icon(c, ui::item(Some(s), 1.0, None), sign_waxed(c))),
        None => now.cloned(),
    }
}

fn waxed_title(t: &mut Tooltip) {
    let name = t.string(&id("jade:object_name"));
    a11y::replace_title(t, &name, "waxed");
}

fn waxed_sign(c: &Ctx<'_>, t: &mut Tooltip) {
    if access_on(c, "jade_access:block") && sign_waxed(c) {
        waxed_title(t);
    }
}

fn golem_icon(c: &Ctx<'_>, _: Option<&Node>) -> Option<Node> {
    let waxed = c.a.get("minecraft:waxed").is_some();
    let state = match c.nbt_str("weather_state").as_deref() {
        Some(s @ ("exposed" | "weathered" | "oxidized")) => format!("{s}_"),
        _ => String::new(),
    };
    let item = format!("minecraft:{}{state}copper_golem_statue", if waxed { "waxed_" } else { "" });
    Some(waxed_icon(c, ui::item(c.item(&item), 1.0, None), waxed))
}

fn waxed_golem(c: &Ctx<'_>, t: &mut Tooltip) {
    if access_on(c, "jade_access:entity") && c.a.get("minecraft:waxed").is_some() {
        waxed_title(t);
    }
}

fn zombie_villager(c: &Ctx<'_>, t: &mut Tooltip) {
    if let Some(v) = c.a.int("minecraft:zombie_villager").filter(|v| *v > 0) {
        t.add_text(tr("jade.zombieConversion.time", [time(c, v)]));
    }
}
