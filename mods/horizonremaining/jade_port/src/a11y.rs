//! `addon.access`: the accessibility plugin.
use crate::accessor::*;
use crate::client::*;
use crate::cx;
use crate::names::tag_str;
use crate::render;
use crate::text::*;
use crate::ui::{Kind, NodeExt, Tooltip};
use mod_api::*;

pub static TABLE: &[Provider] = &[
    p("jade_access:sign", |c| c.a.block().is_some_and(|b| b.id.ends_with("_sign")), sign),
    p("jade_access:block", any_block, block).at(NAME + 10),
    p("jade_access:block_body", any_block, block_body).required(),
    p("jade_access:block_amount", any_block, block_amount).required(),
    p("jade_access:entity", any_entity, entity).at(NAME + 10),
    p("jade_access:entity_body", any_entity, entity_body).at(3333).required(),
    p("jade_access:npc_description", |c| c.a.entity().is_some_and(|e| e.is("mannequin")), npc),
    p("jade_access:entity_variant", any_living, variant),
    p("jade_access:held_item", any_living, held_item),
];

/// `AccessibilityPlugin.replaceTitle`.
pub fn replace_title(t: &mut Tooltip, original: &str, key: &str) {
    let object = id("jade:object_name");
    let message = t.string(&object);
    let key = format!("jade.access.{key}");
    if !message.trim().is_empty() && has(&key) {
        let class = name_class(original);
        t.replace_text(&object, title(lit(format_string(&key, &[message.into(), class.into()]))));
    }
}

fn format(key: &str, v: i32) -> Text {
    lit(format_string(key, &[v.into()]))
}

/// Which side of the sign the player is on (`isFacingFrontText`).
fn facing_front(c: &Ctx<'_>, b: &BlockAcc) -> bool {
    let Some(eye) = c.h.local_player().and_then(|p| p.entity().position(c.h)) else { return true };
    let wall = b.id.ends_with("_wall_sign");
    let (center, yaw) = match (b.prop_int(c.h, "rotation"), b.prop(c.h, "facing").as_deref()) {
        (Some(r), _) => ([0.5, 0.5], r as f32 * 22.5),
        (None, f) => {
            let (at, yaw) = match f {
                Some("north") => ([0.5, 0.9375], 180.0),
                Some("west") => ([0.9375, 0.5], 90.0),
                Some("east") => ([0.0625, 0.5], 270.0),
                _ => ([0.5, 0.0625], 0.0),
            };
            (if wall { at } else { [0.5, 0.5] }, yaw)
        }
    };
    let dx = eye[0] - (f64::from(b.at.pos[0]) + center[0]);
    let dz = eye[2] - (f64::from(b.at.pos[2]) + center[1]);
    let to = dz.atan2(dx).to_degrees() as f32 - 90.0;
    let diff = (yaw - to + 180.0).rem_euclid(360.0) - 180.0;
    diff.abs() <= 90.0
}

fn sign(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let Some(nbt) = b.nbt(c.h) else { return };
    let front = facing_front(c, b);
    t.add_text(tr(if front { "jade.access.sign.front" } else { "jade.access.sign.back" }, []));
    let side = field(&nbt, if front { "front_text" } else { "back_text" });
    let get = |k: &str| match side.and_then(|s| s.get(k)) {
        Some(Tag::List(l)) if !l.is_empty() => Some(l.clone()),
        _ => None,
    };
    let messages = get("filtered_messages").or_else(|| get("messages")).unwrap_or_default();
    for i in 0..4 {
        let line = messages.get(i).and_then(|m| c.h.text_from_nbt(m).ok().flatten()).unwrap_or_else(|| lit(""));
        let line = if c.a.details { tr(&format!("jade.access.sign.line{}", i + 1), [line]) } else { line };
        t.add_text(line);
    }
}

fn block(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let name = t.string(&id("jade:object_name"));
    let prop = |k: &str| b.prop(c.h, k);
    let is = |k: &str| prop(k).as_deref() == Some("true");
    let path = b.path();
    let mut say = |key: &str| replace_title(t, &name, key);
    if let Some(open) = prop("open").filter(|_| path != "barrel") {
        say(if open == "true" { "block.door_open" } else { "block.door_closed" });
    }
    for (key, text) in [
        ("waterlogged", "block.waterlogged"),
        ("lit", "block.lit"),
        ("inverted", "block.inverted"),
        ("eye", "block.eye"),
        ("ominous", "block.ominous"),
    ] {
        if is(key) {
            say(text);
        }
    }
    if prop("moisture").as_deref() == Some("7") {
        say("block.hydrated");
    }
    for (key, text) in
        [("locked", "block.locked"), ("extended", "block.extended"), ("can_summon", "block.summonable")]
    {
        if is(key) {
            say(text);
        }
    }
    if path.ends_with("_stairs") && prop("half").as_deref() == Some("top") {
        say("block.upside_down");
    }
    match prop("hatch").as_deref() {
        Some("1") => say("block.hatch.1"),
        Some("2") => say("block.hatch.2"),
        _ => {}
    }
    let shows_power = path == "repeater" || path == "rail" || path.ends_with("_rail") || b.is_be("shelf");
    if is("powered") && shows_power {
        say("block.powered");
    }
    let active = prop("vault_state").as_deref() == Some("active")
        || prop("trial_spawner_state").as_deref() == Some("active")
        || path == "creaking_heart" && prop("creaking_heart_state").as_deref() != Some("uprooted");
    if active {
        say("block.active");
    }
}

fn list_of(parts: Vec<Text>) -> Text {
    let mut out = lit("");
    for (i, p) in parts.into_iter().enumerate() {
        if i > 0 {
            out = out.append(lit(", "));
        }
        out = out.append(p);
    }
    out
}

fn block_body(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let path = b.path();
    if path == "redstone_wire" {
        let on = |d: &&&str| b.prop(c.h, **d).is_some_and(|v| v != "none");
        let list: Vec<Text> = ["north", "east", "south", "west"].iter().filter(on).map(|d| direction_name(*d)).collect();
        return t.add_text(if list.is_empty() {
            tr("jade.access.block.redstone_wire.dot", [])
        } else {
            tr("jade.access.block.redstone_wire", [list_of(list)])
        });
    }
    let quiet = ["pink_petals", "wildflowers", "leaf_litter", "campfire", "soul_campfire", "decorated_pot"];
    if quiet.contains(&path) && path != "leaf_litter" || path.contains("dripleaf") {
        return;
    }
    if let Some(shape) = b.prop(c.h, "shape").filter(|_| path == "rail" || path.ends_with("_rail")) {
        t.add_text(tr(&format!("jade.access.block.rail.{shape}"), []));
    }
    if let Some(f) = b.prop(c.h, "facing") {
        t.add_text(tr("jade.access.block.facing", [direction_name(&f)]));
    }
}

fn block_amount(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block().filter(|_| c.on("jade_access:block")) else { return };
    if let Some(n) = ["pickles", "candles", "eggs"].iter().find_map(|k| b.prop_int(c.h, k)) {
        t.add_text(format("jade.access.block.amount", n));
    }
    for (key, text) in [("bites", "jade.access.block.bites"), ("layers", "jade.access.block.layers")] {
        if let Some(n) = b.prop_int(c.h, key) {
            t.add_text(format(text, n));
        }
    }
    if let Some(n) = b.prop_int(c.h, "level").filter(|_| matches!(b.path(), "water_cauldron" | "powder_snow_cauldron")) {
        t.add_text(format("jade.access.block.level", n));
    }
}

const DYES: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

/// `CommonProxy.isShearable`; `None` for entities that are never sheared.
fn shearable(c: &Ctx<'_>, e: &EntityAcc) -> Option<bool> {
    let set = |k: &str| c.nbt(k).and_then(int) == Some(1);
    let is = |k: &str| c.living().is_some_and(|l| l.is(k));
    let (baby, alive) = (is("baby"), is("alive"));
    Some(alive && match e.path() {
        "sheep" => !baby && !set("Sheared"),
        "mooshroom" => !baby,
        "snow_golem" => set("Pumpkin"),
        "bogged" => !set("sheared"),
        "copper_golem" => {
            let on = c.living().and_then(|l| l.equipment(c.h, EquipmentSlot::Saddle));
            on.is_some_and(|s| s.item().id(c.h) == "minecraft:poppy")
        }
        _ => return None,
    })
}

fn entity(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(e) = c.a.entity() else { return };
    let object = id("jade:object_name");
    let name = t.string(&object);
    let set = |k: &str| c.nbt(k).and_then(int).unwrap_or(0) != 0;
    match e.path() {
        "creeper" if set("powered") => replace_title(t, &name, "creeper.powered"),
        "wither" => {
            let half = c.living().and_then(|l| Some(l.number("health")? <= l.number("max")? / 2.0));
            if half == Some(true) {
                replace_title(t, &name, "wither.powered");
            }
        }
        "zombie_villager" if c.nbt("ConversionTime").and_then(int).unwrap_or(-1) > -1 => {
            replace_title(t, &name, "zombie_villager.curing");
        }
        "goat" if c.nbt("HasLeftHorn").is_some() && !set("HasLeftHorn") && !set("HasRightHorn") => {
            replace_title(t, &name, "goat.hornless");
        }
        "bee" => {
            if set("HasNectar") {
                replace_title(t, &name, "bee.nectar");
            }
            if set("$angry") {
                replace_title(t, &name, "entity.angry");
            }
        }
        "slime" | "magma_cube" | "sulfur_cube" => {
            let size = c.nbt("Size").and_then(int).unwrap_or(0) as i32 + 1;
            let text = format_string("jade.access.slime.size", &[t.string(&object).into(), size.into()]);
            t.replace_text(&object, title(lit(text)));
        }
        "copper_golem" => {
            if let Some(s) = c.nbt_str("weather_state").filter(|s| s != "unaffected") {
                replace_title(t, &name, &format!("entity.{s}"));
            }
        }
        _ => {}
    }
    if c.living().is_some_and(|l| l.is("baby")) {
        replace_title(t, &name, "entity.baby");
    }
    match shearable(c, e) {
        Some(true) if e.is("copper_golem") => replace_title(t, &name, "entity.shearable"),
        Some(false) if !e.is("copper_golem") => replace_title(t, &name, "entity.sheared"),
        _ => {}
    }
    let saddle = c.living().and_then(|l| l.equipment(c.h, EquipmentSlot::Saddle));
    if saddle.is_some() && !e.any(&["player", "copper_golem"]) {
        replace_title(t, &name, "entity.saddled");
    }
    if e.any(&["sheep", "shulker"]) {
        if let Some(color) = c.nbt("Color").and_then(int).and_then(|v| DYES.get(v as usize)) {
            replace_title(t, &name, &format!("entity.{color}"));
        }
    }
}

/// `getPoseId`.
fn pose(c: &Ctx<'_>, e: &EntityAcc) -> i32 {
    const POSES: [&str; 18] = [
        "standing", "fall_flying", "sleeping", "swimming", "spin_attack", "crouching", "long_jumping", "dying",
        "croaking", "using_tongue", "sitting", "roaring", "sniffing", "emerging", "digging", "sliding", "shooting",
        "inhaling",
    ];
    let set = |k: &str| c.nbt(k).and_then(int).unwrap_or(0) != 0;
    match e.path() {
        "wolf" | "cat" | "parrot" if set("Sitting") => return 10,
        "camel" | "camel_husk" if c.nbt("LastPoseTick").and_then(int).unwrap_or(0) < 0 => return 10,
        "fox" if set("Sleeping") => return 2,
        "fox" if set("Sitting") => return 10,
        "axolotl" if set("$dead") => return 1000,
        "armadillo" if c.nbt_str("state").as_deref() == Some("rolling") => return 1001,
        _ => {}
    }
    let now = e.entity.pose(c.h).unwrap_or("standing");
    POSES.iter().position(|p| *p == now).unwrap_or(0) as i32
}

fn entity_body(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(e) = c.a.entity().filter(|_| c.on("jade_access:entity")) else { return };
    let pose = pose(c, e);
    let key = format!("jade.access.entity.pose.{pose}");
    if pose != 0 && has(&key) {
        t.add_text(tr("jade.access.entity.pose", [tr(&key, [])]));
    }
    let riders = e.entity.passengers(c.h).map_or(0, |p| p.len() as i32);
    if riders > 0 {
        t.add_text(format("jade.access.entity.passengers", riders));
    }
    if e.entity.leashable(c.h) == Some(true) {
        match e.entity.leash_holder(c.h) {
            Some(LeashHolder::Knot(pos)) => {
                let at = match &xyz(pos).borrow().kind {
                    Kind::Text { text, .. } => cx::string(text),
                    _ => String::new(),
                };
                let line = tr("jade.access.entity.leashed_to", [lit(at)]);
                t.add(render::text(line.clone()).narrate(line));
            }
            Some(LeashHolder::Entity(h)) => {
                let name = entity_name(c.h, &entity_acc(c.h, h, [0.0; 3]), None).unwrap_or_else(|| lit(""));
                t.add_text(tr("jade.access.entity.leashed_to", [name]));
            }
            _ => {}
        }
        let held = leashed_to(c, e.entity);
        if !held.is_empty() {
            t.add_text(tr("jade.access.entity.is_leashing", [list_of(held)]));
        }
    }
}

/// `Leashable.leashableLeashedTo`: within 16 blocks of the entity.
fn leashed_to(c: &Ctx<'_>, holder: EntityRef) -> Vec<Text> {
    let (Some(level), Some(b)) = (c.h.client_session().client_level(), holder.bounding_box(c.h)) else {
        return Vec::new();
    };
    let near = level.entities_in(c.h, b[0].map(|v| v - 16.0), b[1].map(|v| v + 16.0)).unwrap_or_default();
    let tied = |e: &EntityRef| matches!(e.leash_holder(c.h), Some(LeashHolder::Entity(h)) if h == holder);
    near.into_iter().filter(tied).filter_map(|e| entity_name(c.h, &entity_acc(c.h, e, [0.0; 3]), None)).collect()
}

fn npc(c: &Ctx<'_>, t: &mut Tooltip) {
    let own = c.nbt("description").and_then(|d| c.h.text_from_nbt(d).ok().flatten());
    let text = own.filter(|d| !cx::string(d).is_empty()).unwrap_or_else(|| tr("entity.minecraft.mannequin.label", []));
    let object = id("jade:object_name");
    let message = t.string(&object);
    if !message.trim().is_empty() {
        t.replace_text(&object, title(tr("jade.access.npc_description", [lit(message), text])));
    }
}

/// `EntityVariantHelper.getVariantName(entity, false)`.
fn variant_name(c: &Ctx<'_>, e: &EntityAcc) -> Option<String> {
    let (key, names): (&str, &[&str]) = match e.path() {
        "axolotl" => ("Variant", &["lucy", "wild", "gold", "cyan", "blue"]),
        "llama" | "trader_llama" => ("Variant", &["creamy", "white", "brown", "gray"]),
        "horse" => ("Variant", &["white", "creamy", "chestnut", "brown", "black", "gray", "dark_brown"]),
        "parrot" => ("Variant", &["red_blue", "blue", "green", "yellow_blue", "gray"]),
        "rabbit" => ("RabbitType", &["brown", "white", "black", "white_splotched", "gold", "salt"]),
        "fox" | "mooshroom" => ("Type", &[]),
        "cat" | "chicken" | "cow" | "frog" | "pig" | "wolf" | "zombie_nautilus" => ("variant", &[]),
        "zombie_villager" => return c.nbt("VillagerData")?.get("type").and_then(tag_str).map(short),
        _ => return None,
    };
    let v = c.nbt(key).or_else(|| c.nbt("variant"))?;
    if let Some(s) = tag_str(v) {
        return Some(short(s).to_lowercase());
    }
    let n = int(v)?;
    match (e.path(), n) {
        ("rabbit", 99) => Some("evil".into()),
        ("horse", n) => names.get((n & 0xff) as usize % names.len()).map(|s| (*s).into()),
        (_, n) => names.get(n as usize).map(|s| (*s).into()),
    }
}

/// `Identifier.toShortLanguageKey`.
fn short(id: String) -> String {
    match id.split_once(':') {
        Some(("minecraft", p)) => p.into(),
        Some((ns, p)) => format!("{ns}.{p}"),
        None => id,
    }
}

fn variant(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(e) = c.a.entity() else { return };
    let raw = c.on("jade:registry_name.special") && !c.a.details;
    if let Some(s) = variant_name(c, e) {
        let key = format!("jade.access.entity.{}.{s}", short(e.kind.clone()));
        let s = if raw { i18n(&key) } else { template(&key).unwrap_or_else(|| s.replace(['.', '_'], " ")) };
        t.add_text(tr("jade.access.entity.variant", [lit(s)]));
    } else {
        return;
    }
    if e.is("horse") {
        let v = c.nbt("Variant").and_then(int).unwrap_or(0);
        let s = ["none", "white", "white_field", "white_dots", "black_dots"][((v >> 8) & 0xff) as usize % 5];
        let key = format!("jade.access.entity.horse_markings.{s}");
        let s = if raw { i18n(&key) } else { template(&key).unwrap_or_else(|| s.replace('_', " ")) };
        t.add_text(tr("jade.access.entity.horse_markings", [lit(s)]));
    }
}

fn held_item(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(l) = c.living() else { return };
    for (slot, key) in [
        (EquipmentSlot::MainHand, "jade.access.held_item.main"),
        (EquipmentSlot::OffHand, "jade.access.held_item.off"),
    ] {
        if let Some(s) = l.equipment(c.h, slot) {
            t.add_text(tr(key, [hover(c.h, &s)]));
        }
    }
}
