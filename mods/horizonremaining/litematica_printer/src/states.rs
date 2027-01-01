//! `Printer`: what a block state is to the printer, from which side it is clicked and whether vanilla would
//! place just that state. Block classes are told apart by their ids.
use litematica::native_api::{Click, Native};
use litematica::pos::{Axis, Dir, P, step};
use litematica::st::St;

use crate::fake;
use crate::opt::{Get, o};

pub type V = [f64; 3];

// ---- the classes
pub fn ends(s: St, e: &str) -> bool {
    s.id().ends_with(e)
}
pub fn one_of(s: St, l: &[&str]) -> bool {
    l.contains(&s.id())
}
pub fn wall_hanging_sign(s: St) -> bool {
    ends(s, "_wall_hanging_sign")
}
pub fn ceiling_hanging_sign(s: St) -> bool {
    ends(s, "_hanging_sign") && !wall_hanging_sign(s)
}
pub fn wall_sign(s: St) -> bool {
    ends(s, "_wall_sign")
}
pub fn standing_sign(s: St) -> bool {
    ends(s, "_sign") && !wall_sign(s) && !ends(s, "_hanging_sign")
}
pub fn wall_banner(s: St) -> bool {
    ends(s, "_wall_banner")
}
pub fn banner(s: St) -> bool {
    ends(s, "_banner") && !wall_banner(s)
}
pub fn any_skull(s: St) -> bool {
    ends(s, "_skull") || ends(s, "_head") && s.id() != "piston_head"
}
pub fn wall_skull(s: St) -> bool {
    any_skull(s) && s.id().contains("wall_")
}
pub fn torch(s: St) -> bool {
    ends(s, "torch")
}
pub fn wall_torch(s: St) -> bool {
    ends(s, "wall_torch")
}
pub fn redstone_torch(s: St) -> bool {
    one_of(s, &["redstone_torch", "redstone_wall_torch"])
}
pub fn rail(s: St) -> bool {
    ends(s, "rail")
}
pub fn button(s: St) -> bool {
    ends(s, "_button")
}
/// `FaceAttachedHorizontalDirectionalBlock`.
pub fn face_attached(s: St) -> bool {
    button(s) || one_of(s, &["lever", "grindstone"])
}
pub fn door(s: St) -> bool {
    ends(s, "_door")
}
pub fn trapdoor(s: St) -> bool {
    ends(s, "trapdoor")
}
pub fn fence_gate(s: St) -> bool {
    ends(s, "_fence_gate")
}
pub fn slab(s: St) -> bool {
    litematica::easy::is_slab(s)
}
pub fn stairs(s: St) -> bool {
    ends(s, "_stairs")
}
pub fn bed(s: St) -> bool {
    ends(s, "_bed")
}
pub fn anvil(s: St) -> bool {
    ends(s, "anvil")
}
pub fn lantern(s: St) -> bool {
    ends(s, "lantern") && s.has("hanging") && !ends(s, "jack_o_lantern")
}
pub fn candle(s: St) -> bool {
    ends(s, "candle")
}
pub fn candle_cake(s: St) -> bool {
    ends(s, "candle_cake")
}
pub fn campfire(s: St) -> bool {
    ends(s, "campfire")
}
pub fn shulker_box(s: St) -> bool {
    ends(s, "shulker_box")
}
pub fn lightning_rod(s: St) -> bool {
    ends(s, "lightning_rod")
}
pub fn amethyst_cluster(s: St) -> bool {
    one_of(s, &["amethyst_cluster", "large_amethyst_bud", "medium_amethyst_bud", "small_amethyst_bud"])
}
pub fn coral_wall_fan(s: St) -> bool {
    ends(s, "_coral_wall_fan")
}
/// `BaseCoralFanBlock`, the wall ones included.
pub fn coral_fan(s: St) -> bool {
    ends(s, "_coral_fan") || coral_wall_fan(s)
}
pub fn chiseled_bookshelf(s: St) -> bool {
    s.id() == "chiseled_bookshelf"
}
pub fn shelf(s: St) -> bool {
    ends(s, "_shelf")
}
pub fn golem_statue(s: St) -> bool {
    ends(s, "copper_golem_statue")
}
pub fn piston_base(s: St) -> bool {
    one_of(s, &["piston", "sticky_piston"])
}
pub fn dispenser(s: St) -> bool {
    one_of(s, &["dispenser", "dropper"])
}
pub fn wall(s: St) -> bool {
    ends(s, "_wall")
}
pub fn fence(s: St) -> bool {
    ends(s, "_fence")
}
pub fn bars(s: St) -> bool {
    ends(s, "_bars") || ends(s, "glass_pane")
}
pub fn powered_rail(s: St) -> bool {
    one_of(s, &["powered_rail", "activator_rail"])
}
/// `FallingBlock`.
pub fn falling(s: St) -> bool {
    one_of(s, &["sand", "red_sand", "gravel", "dragon_egg", "scaffolding"]) && s.id() != "scaffolding" || ends(s, "_concrete_powder") || anvil(s)
}
pub fn multiface(s: St) -> bool {
    one_of(s, &["glow_lichen", "sculk_vein", "resin_clump"])
}
/// `SimpleWaterloggedBlock`.
pub fn waterloggable(s: St) -> bool {
    s.has("waterlogged")
}
pub fn speleothem(s: St) -> bool {
    s.has("vertical_direction") && s.has("thickness")
}
pub fn dripleaf(s: St) -> bool {
    one_of(s, &["big_dripleaf", "big_dripleaf_stem", "small_dripleaf"])
}
pub fn glazed(s: St) -> bool {
    ends(s, "_glazed_terracotta")
}
pub fn double_slab(s: St) -> bool {
    slab(s) && s.get("type") == Some("double")
}
pub fn replaceable(s: St) -> bool {
    s.replaceable()
}

pub fn dir(s: St, prop: &str) -> Option<Dir> {
    s.get(prop).and_then(Dir::parse)
}
/// `getSimplifiedFirstPropertyFacingValue`.
pub fn facing(s: St) -> Option<Dir> {
    litematica::easy::facing(s)
}
fn horizontal(d: Dir) -> bool {
    d.axis() != Axis::Y
}
pub fn tested(axis: Axis, d: Dir) -> bool {
    d.axis() == axis
}

// ---- names in the messages
pub fn desc(s: St) -> String {
    s.description_id()
}
/// `Block.getName()` put into a text: `Component.toString`.
pub fn name_text(s: St) -> String {
    format!("translation{{key='{}', args=[]}}", desc(s))
}
pub fn block_text(s: St) -> String {
    format!("Block{{{}}}", s.name())
}
pub fn state_text(s: St) -> String {
    let t = s.text();
    match t.split_once('[') {
        Some((n, p)) => format!("Block{{{n}}}[{p}"),
        None => format!("Block{{{t}}}"),
    }
}
pub fn at(p: P) -> String {
    format!("{}, {}, {}", p[0], p[1], p[2])
}

// ---- states that count as the same
pub fn same(a: St, b: St) -> bool {
    a == b || a.same_block(b) && a.props().all(|(k, v)| {
        ignored(a, k) || if a.id() == "redstone_wire" && k == "power" { (v == "0") == (b.get(k) == Some("0")) } else { b.get(k) == Some(v) }
    })
}
/// `isPrinterIgnoredProperty`.
fn ignored(s: St, k: &str) -> bool {
    let id = s.id();
    let side = matches!(k, "north" | "east" | "south" | "west");
    if ends(s, "_leaves") {
        return matches!(k, "distance" | "persistent");
    }
    if button(s) || door(s) || trapdoor(s) || powered_rail(s) || any_skull(s) || ends(s, "copper_bulb") || lightning_rod(s) || matches!(id, "bell" | "note_block" | "comparator" | "lectern") {
        return k == "powered";
    }
    if ends(s, "_pressure_plate") {
        return k == if ends(s, "weighted_pressure_plate") { "power" } else { "powered" };
    }
    if bed(s) {
        return k == "occupied";
    }
    if fence_gate(s) {
        return matches!(k, "powered" | "in_wall");
    }
    if wall(s) {
        return k == "up" || side;
    }
    if fence(s) || bars(s) {
        return side;
    }
    if shelf(s) {
        return matches!(k, "powered" | "side_chain" | "side_chain_part");
    }
    if campfire(s) {
        return k == "signal_fire";
    }
    match id {
        "barrel" => k == "open",
        "bubble_column" => k == "drag",
        "dispenser" | "dropper" => k == "triggered",
        "hopper" => k == "enabled",
        "repeater" => matches!(k, "powered" | "locked"),
        "redstone_lamp" | "redstone_ore" | "deepslate_redstone_ore" | "redstone_torch" | "redstone_wall_torch" | "furnace" | "smoker" | "blast_furnace" => k == "lit",
        "target" | "daylight_detector" => k == "power",
        "scaffolding" => matches!(k, "distance" | "bottom"),
        "bamboo" => matches!(k, "age" | "leaves" | "stage"),
        "big_dripleaf" => k == "tilt",
        "mangrove_propagule" => matches!(k, "stage" | "age"),
        "bamboo_sapling" => false,
        "farmland" => k == "moisture",
        "grass_block" | "podzol" | "mycelium" => k == "snowy",
        "frosted_ice" | "kelp" | "weeping_vines" | "twisting_vines" | "cocoa" => k == "age",
        "cave_vines" => matches!(k, "age" | "berries"),
        "cave_vines_plant" => k == "berries",
        "sniffer_egg" | "turtle_egg" => k == "hatch",
        "wheat" | "carrots" | "potatoes" | "beetroots" | "torchflower_crop" | "melon_stem" | "pumpkin_stem" | "nether_wart" | "sweet_berry_bush" | "cactus" | "sugar_cane"
        | "pitcher_crop" | "chorus_flower" => k == "age",
        "dried_ghast" => k == "hydration",
        "potent_sulfur" => k.contains("state"),
        "creaking_heart" => k == "natural" || k.contains("state"),
        "brewing_stand" => k.starts_with("has_bottle"),
        "chiseled_bookshelf" => k.starts_with("slot_"),
        "decorated_pot" => k == "cracked",
        "tnt" => k == "unstable",
        "crafter" => matches!(k, "crafting" | "triggered"),
        "pale_hanging_moss" => k == "tip",
        "vault" => matches!(k, "vault_state" | "ominous"),
        "trial_spawner" => matches!(k, "trial_spawner_state" | "ominous"),
        "sculk_sensor" | "calibrated_sculk_sensor" => matches!(k, "sculk_sensor_phase" | "power"),
        "sculk_catalyst" => k == "bloom",
        "sculk_shrieker" => matches!(k, "shrieking" | "can_summon"),
        "suspicious_sand" | "suspicious_gravel" => k == "dusted",
        "tripwire_hook" => matches!(k, "attached" | "powered"),
        "tripwire" => matches!(k, "attached" | "disarmed" | "powered") || side,
        _ => ends(s, "_sapling") && k == "stage",
    }
}

// ---- `FacingData`
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Facing {
    pub kind: u8,
    pub reversed: bool,
}
pub fn facing_data(s: St) -> Option<Facing> {
    let f = |kind, reversed| Some(Facing { kind, reversed });
    let id = s.id();
    if piston_base(s) || dispenser(s) || ends(s, "command_block") || id == "barrel" {
        return f(0, true);
    }
    if stairs(s) || door(s) || bed(s) || fence_gate(s) || campfire(s) || matches!(id, "decorated_pot" | "calibrated_sculk_sensor" | "cocoa") {
        return f(1, false);
    }
    if button(s) {
        return f(2, false);
    }
    if anvil(s) {
        return f(3, true);
    }
    if rail(s) {
        return f(4, false);
    }
    if trapdoor(s)
        || ends(s, "chest")
        || glazed(s)
        || shelf(s)
        || golem_statue(s)
        || wall_sign(s)
        || wall_banner(s)
        || wall_hanging_sign(s)
        || wall_skull(s)
        || coral_wall_fan(s)
    {
        return f(1, true);
    }
    match id {
        "observer" => f(0, false),
        "repeater" | "comparator" | "furnace" | "smoker" | "blast_furnace" | "lectern" | "loom" | "beehive" | "bee_nest" | "stonecutter" | "carved_pumpkin" | "jack_o_lantern" | "pumpkin"
        | "end_portal_frame" | "vault" | "chiseled_bookshelf" | "dried_ghast" | "pink_petals" | "wildflowers" | "leaf_litter" | "ladder" | "tripwire_hook" => f(1, true),
        "lever" => f(2, false),
        "grindstone" => f(2, true),
        "bell" => f(5, false),
        _ => None,
    }
}

// ---- the world as the printer reads it
pub fn cli(n: &dyn Native, p: P) -> St {
    n.world_state(p)
}
pub fn sch(p: P) -> St {
    litematica::app::lock().manager.world.get(p)
}
pub fn sneaking(n: &dyn Native) -> bool {
    view(n).is_some_and(|v| v.sneaking)
}
pub fn view(n: &dyn Native) -> Option<litematica::trace::View> {
    litematica::trace::View::of(n.host())
}
pub fn yaw(n: &dyn Native) -> f32 {
    view(n).map_or(0.0, |v| v.yaw)
}
/// `Direction.fromYRot`.
pub fn from_yaw(yaw: f32) -> Dir {
    [Dir::South, Dir::West, Dir::North, Dir::East][((f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3) as usize]
}
/// `LocalPlayer.getDirection`.
pub fn looking(n: &dyn Native) -> Dir {
    from_yaw(yaw(n))
}
/// `Direction.orderedByNearest` for a view.
pub fn ordered(yaw: f32, pitch: f32) -> [Dir; 6] {
    let (t, w) = (pitch.to_radians(), -yaw.to_radians());
    let (x, y, z) = (t.cos() * w.sin(), -t.sin(), t.cos() * w.cos());
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
    let dx = if x > 0.0 { Dir::East } else { Dir::West };
    let dy = if y > 0.0 { Dir::Up } else { Dir::Down };
    let dz = if z > 0.0 { Dir::South } else { Dir::North };
    let l = |a: Dir, b: Dir, c: Dir| [a, b, c, c.opposite(), b.opposite(), a.opposite()];
    if ax > az {
        if ay > ax { l(dy, dx, dz) } else if az > ay { l(dx, dz, dy) } else { l(dx, dy, dz) }
    } else if ay > az {
        l(dy, dz, dx)
    } else if ax > ay {
        l(dz, dx, dy)
    } else {
        l(dz, dy, dx)
    }
}
pub fn order_of(n: &dyn Native) -> [Dir; 6] {
    view(n).map_or(Dir::ALL, |v| ordered(v.yaw, v.pitch))
}

// ---- points to click
pub fn center(p: P) -> V {
    p.map(|v| f64::from(v) + 0.5)
}
pub fn on_side(p: P, side: Dir) -> V {
    let (c, v) = (center(p), side.vec());
    std::array::from_fn(|i| c[i] + f64::from(v[i]) * 0.5)
}
fn at_y(p: P, y: f64) -> V {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + y, f64::from(p[2]) + 0.5]
}
pub fn corner(p: P) -> V {
    p.map(f64::from)
}

// ---- `ORIENTATION`: front and top
pub fn front_and_top(s: St) -> bool {
    s.has("orientation") && one_of(s, &["crafter", "jigsaw"])
}
fn orientation(s: St) -> (Dir, Dir) {
    let mut p = s.get("orientation").unwrap_or("north_up").split('_').filter_map(Dir::parse);
    (p.next().unwrap_or(Dir::North), p.next().unwrap_or(Dir::Up))
}
pub fn front_top_look(s: St) -> Option<Dir> {
    let (front, top) = orientation(s);
    if s.id() == "jigsaw" { (!horizontal(front)).then(|| top.opposite()) } else { Some(front.opposite()) }
}
fn front_top_side(s: St) -> Option<Dir> {
    if s.id() == "jigsaw" { Some(orientation(s).0) } else { front_top_look(s) }
}
pub fn front_top_horizontal(s: St) -> Dir {
    let (front, top) = orientation(s);
    if s.id() == "jigsaw" {
        return if horizontal(front) { front } else { top.opposite() };
    }
    match front {
        Dir::Down => top.opposite(),
        Dir::Up => top,
        f => f.opposite(),
    }
}
pub fn can_front_top(s: St, primary: Option<Dir>, flat: Dir) -> bool {
    let (front, top) = orientation(s);
    if s.id() == "jigsaw" {
        return if horizontal(front) { top == Dir::Up } else { flat == top.opposite() };
    }
    if primary.map(Dir::opposite) != Some(front) {
        return false;
    }
    match front {
        Dir::Down => flat == top.opposite(),
        Dir::Up => flat == top,
        _ => top == Dir::Up,
    }
}

// ---- dripleaves
pub fn upper_half(s: St) -> bool {
    s.get("half") == Some("upper")
}
fn dripleaf_column(s: St) -> bool {
    one_of(s, &["big_dripleaf", "big_dripleaf_stem"])
}
pub fn can_dripleaf(n: &dyn Native, p: P, s: St, flat: Dir) -> bool {
    if upper_half(s) || s.id() == "small_dripleaf" && !replaceable(cli(n, step(p, Dir::Up, 1))) {
        return false;
    }
    let below = cli(n, step(p, Dir::Down, 1));
    let to = if dripleaf_column(s) && dripleaf_column(below) { dir(below, "facing") } else { Some(flat.opposite()) };
    to.is_some() && to == dir(s, "facing")
}
pub fn dripleaf_look(n: &dyn Native, p: P, s: St) -> Option<Dir> {
    if !dripleaf(s) || upper_half(s) || s.id() == "small_dripleaf" && !replaceable(cli(n, step(p, Dir::Up, 1))) {
        return None;
    }
    let want = dir(s, "facing")?;
    let below = cli(n, step(p, Dir::Down, 1));
    if dripleaf_column(s) && dripleaf_column(below) && dir(below, "facing") != Some(want) {
        return None;
    }
    Some(want.opposite())
}
/// `canPlaceBigDripleafStemAsLeaf`; without a direction, from any.
pub fn stem_as_leaf(n: &dyn Native, p: P, s: St, flat: Option<Dir>) -> bool {
    if s.id() != "big_dripleaf_stem" {
        return false;
    }
    let below = cli(n, step(p, Dir::Down, 1));
    let support = dripleaf_column(below) || n.host().block_in_tag(below.key(), "minecraft:supports_big_dripleaf") == Some(true);
    support && flat.map_or_else(|| dripleaf_look(n, p, s).is_some(), |f| can_dripleaf(n, p, s, f))
}

// ---- dripstone and its kin
fn tip(s: St) -> Option<Dir> {
    if speleothem(s) { dir(s, "vertical_direction") } else { None }
}
fn sturdy(n: &dyn Native, p: P, side: Dir, kind: mod_api::SupportType) -> bool {
    n.face_sturdy(p, side, kind)
}
/// `MultifaceBlock.canAttachTo`: the supporting or the colliding face is full (leaves have only the latter).
fn attaches(n: &dyn Native, q: P, side: Dir) -> bool {
    sturdy(n, q, side, mod_api::SupportType::Full) || n.face_full(q, side)
}
fn tip_valid(n: &dyn Native, p: P, s: St, d: Dir) -> bool {
    let q = step(p, d.opposite(), 1);
    let support = cli(n, q);
    sturdy(n, q, d, mod_api::SupportType::Full) || support.same_block(s) && tip(support) == Some(d)
}
fn thickness(n: &dyn Native, p: P, s: St, d: Dir, merge: bool) -> &'static str {
    let ahead = cli(n, step(p, d, 1));
    if ahead.same_block(s) && tip(ahead) == Some(d.opposite()) {
        return if merge || ahead.get("thickness") == Some("tip_merge") { "tip_merge" } else { "tip" };
    }
    if tip(ahead) != Some(d) {
        return "tip";
    }
    if matches!(ahead.get("thickness"), Some("tip" | "tip_merge")) {
        return "frustum";
    }
    if tip(cli(n, step(p, d.opposite(), 1))) == Some(d) { "middle" } else { "base" }
}
pub fn can_speleothem(n: &dyn Native, p: P, s: St, vertical: Dir, sneak: bool) -> bool {
    if horizontal(vertical) {
        return false;
    }
    let first = vertical.opposite();
    let to = [first, vertical].into_iter().find(|d| tip_valid(n, p, s, *d));
    to.is_some_and(|d| tip(s) == Some(d) && Some(thickness(n, p, s, d, !sneak)) == s.get("thickness"))
}
pub fn speleothem_look(n: &dyn Native, p: P, s: St, sneak: bool) -> Option<Dir> {
    let look = tip(s)?.opposite();
    can_speleothem(n, p, s, look, sneak).then_some(look)
}
/// `Direction.getFacingAxis(player, Y)`.
pub fn vertical(n: &dyn Native) -> Dir {
    if view(n).is_some_and(|v| v.pitch < 0.0) { Dir::Up } else { Dir::Down }
}

// ---- pale moss carpets
pub fn can_moss(n: &dyn Native, p: P, s: St) -> bool {
    if s.id() != "pale_moss_carpet" {
        return true;
    }
    if !s.flag("bottom") {
        return false;
    }
    let above = cli(n, step(p, Dir::Up, 1));
    let mut made = s;
    for d in Dir::HORIZONTAL {
        let low = attaches(n, step(p, d, 1), d.opposite());
        let tall = low && above.same_block(s) && above.get(d.name()) != Some("none") && !above.flag("bottom");
        made = made.with(d.name(), if tall { "tall" } else if low { "low" } else { "none" });
    }
    same(made, s)
}

// ---- lichen, veins and vines
pub fn faces(s: St) -> bool {
    multiface(s) || s.id() == "vine"
}
fn face_prop(s: St, d: Dir) -> Option<&'static str> {
    (faces(s) && !(s.id() == "vine" && d == Dir::Down)).then(|| d.name())
}
fn extra_face(client: St, want: St) -> bool {
    client.same_block(want) && Dir::ALL.into_iter().filter_map(|d| face_prop(want, d)).any(|k| client.flag(k) && !want.flag(k))
}
fn face_supported(n: &dyn Native, p: P, client: St, want: St, d: Dir) -> bool {
    let q = step(p, d, 1);
    if multiface(want) {
        return !(client.same_block(want) && client.flag(d.name())) && attaches(n, q, d.opposite());
    }
    if d == Dir::Down {
        return false;
    }
    if attaches(n, q, d.opposite()) {
        return true;
    }
    let above = cli(n, step(p, Dir::Up, 1));
    horizontal(d) && above.same_block(want) && above.flag(d.name())
}
/// `getMultifaceOrVinePlacementLookDirection`; strict in the order the player looks.
pub fn face_look(n: &dyn Native, p: P, s: St, order: Option<[Dir; 6]>) -> Option<Dir> {
    let client = cli(n, p);
    if !faces(s) || extra_face(client, s) {
        return None;
    }
    for d in order.unwrap_or(Dir::ALL) {
        let Some(k) = face_prop(s, d) else { continue };
        if client.same_block(s) && client.flag(k) || !face_supported(n, p, client, s, d) {
            continue;
        }
        if s.flag(k) {
            return Some(d);
        }
        if order.is_some() {
            return None;
        }
    }
    None
}

// ---- petals and litter
fn segments(s: St) -> Option<i32> {
    ["segment_amount", "flower_amount"].into_iter().find(|k| s.has(k)).map(|k| s.int(k))
}
pub fn segmented(s: St) -> bool {
    segments(s).is_some() && dir(s, "facing").is_some()
}
pub fn can_segments(n: &dyn Native, p: P, s: St, flat: Option<Dir>, sneak: bool) -> bool {
    if !segmented(s) {
        return true;
    }
    let c = cli(n, p);
    if c.same_block(s) {
        return !sneak && dir(c, "facing") == dir(s, "facing") && segments(c) < segments(s);
    }
    flat.is_none_or(|f| Some(f.opposite()) == dir(s, "facing"))
}

// ---- lanterns
pub fn lantern_side(s: St) -> Dir {
    if s.flag("hanging") { Dir::Down } else { Dir::Up }
}
pub fn can_lantern(n: &mut dyn Native, p: P, s: St) -> bool {
    !lantern(s) || !replaceable(cli(n, step(p, lantern_side(s).opposite(), 1))) && n.survives(p, s)
}

// ---- hanging signs, signs, banners, skulls
fn sign_side(s: St) -> Dir {
    dir(s, "facing").unwrap_or(Dir::North).counter_clockwise()
}
pub fn hanging_side(n: &dyn Native, p: P, s: St) -> Dir {
    let holds = |side: Dir| {
        let q = step(p, side.opposite(), 1);
        let c = cli(n, q);
        if wall_hanging_sign(c) {
            return dir(c, "facing").map(Dir::axis) == dir(s, "facing").map(Dir::axis);
        }
        sturdy(n, q, side, mod_api::SupportType::Full)
    };
    let first = sign_side(s);
    if !holds(first) && holds(first.opposite()) { first.opposite() } else { first }
}
pub fn can_wall_hanging(s: St, order: &[Dir; 6], clicked: Dir) -> bool {
    order.iter().find(|d| horizontal(**d) && d.axis() != clicked.axis()).is_some_and(|d| Some(d.opposite()) == dir(s, "facing"))
}
/// `RotationSegment.convertToSegment`.
fn segment(yaw: f32) -> i32 {
    ((f64::from(yaw) * 16.0 / 360.0 + 0.5).floor() as i32) & 15
}
fn segment_yaw(n: i32) -> f32 {
    let d = n as f32 * 22.5;
    if d >= 180.0 { d - 360.0 } else { d }
}
fn segment_dir(n: i32) -> Option<Dir> {
    match n {
        0 => Some(Dir::North),
        4 => Some(Dir::East),
        8 => Some(Dir::South),
        12 => Some(Dir::West),
        _ => None,
    }
}
/// `RotationSegment.convertToSegment(Direction)`, which counts from south, unlike `convertToDirection`.
/// So a sign that is not attached is never placed with a faked rotation, as in the Java.
fn dir_segment(d: Dir) -> i32 {
    match d {
        Dir::West => 4,
        Dir::North => 8,
        Dir::East => 12,
        _ => 0,
    }
}
pub fn can_ceiling_hanging(n: &dyn Native, p: P, s: St, yaw: f32, sneak: bool) -> bool {
    let q = step(p, Dir::Up, 1);
    let c = cli(n, q);
    let to = from_yaw(yaw);
    let mut attached = !n.face_full(q, Dir::Down) || sneak;
    if !sneak {
        let axis = if wall_hanging_sign(c) {
            dir(c, "facing").map(Dir::axis)
        } else if ceiling_hanging_sign(c) {
            segment_dir(c.int("rotation")).map(Dir::axis)
        } else {
            None
        };
        if axis == Some(to.axis()) {
            attached = false;
        }
    }
    let rotation = if attached { segment(yaw + 180.0) } else { dir_segment(to.opposite()) };
    attached == s.flag("attached") && rotation == s.int("rotation")
}
pub fn yaw_for(d: Dir) -> f32 {
    match d {
        Dir::East => -87.0,
        Dir::West => 87.0,
        Dir::North => 177.0,
        Dir::South => 3.0,
        _ => 0.0,
    }
}
pub fn ceiling_yaw(n: &dyn Native, p: P, s: St, sneak: bool) -> Option<f32> {
    let yaw = if s.flag("attached") { segment_yaw(s.int("rotation")) - 180.0 } else { yaw_for(segment_dir(s.int("rotation"))?.opposite()) };
    can_ceiling_hanging(n, p, s, yaw, sneak).then_some(yaw)
}
pub fn rotation16(s: St) -> bool {
    standing_sign(s) || banner(s) || any_skull(s) && !wall_skull(s)
}
pub fn can_rotation16(s: St, yaw: f32) -> bool {
    let turned = banner(s) || standing_sign(s);
    segment(if turned { yaw + 180.0 } else { yaw }) == s.int("rotation")
}
pub fn rotation16_yaw(s: St) -> f32 {
    let y = segment_yaw(s.int("rotation"));
    if banner(s) || standing_sign(s) { y - 180.0 } else { y }
}
fn chain_click(target: St, support: St, side: Dir) -> bool {
    if !(wall_hanging_sign(target) || ceiling_hanging_sign(target)) || !ends(support, "_hanging_sign") {
        return false;
    }
    if ceiling_hanging_sign(target) { side == Dir::Down } else { dir(support, "facing").is_some_and(|f| f.axis() != side.axis()) }
}
pub fn hanging_chain(target: St, support: St, side: Dir) -> bool {
    chain_click(target, support, side)
}

// ---- levers, buttons, bells, end rods
pub fn attach_side(s: St) -> Dir {
    match s.get("face") {
        Some("ceiling") => Dir::Down,
        Some("floor") => Dir::Up,
        _ => dir(s, "facing").unwrap_or(Dir::North),
    }
}
pub fn attach_pos(p: P, s: St) -> P {
    step(p, attach_side(s).opposite(), 1)
}
fn bell_side(s: St) -> Dir {
    match s.get("attachment") {
        Some("ceiling") => Dir::Down,
        Some("floor") => Dir::Up,
        _ => dir(s, "facing").unwrap_or(Dir::North).opposite(),
    }
}
pub fn bell_pos(p: P, s: St) -> P {
    step(p, bell_side(s).opposite(), 1)
}
pub fn rod_reversed(s: St, support: St) -> bool {
    s.id() == "end_rod" && support.id() == "end_rod" && dir(s, "facing") == dir(support, "facing")
}
pub fn rail_face(s: St) -> Dir {
    match s.get("shape") {
        Some("north_south" | "ascending_north" | "ascending_south") | None => Dir::North,
        _ => Dir::East,
    }
}
pub fn corner_rail(s: St) -> bool {
    matches!(s.get("shape"), Some("north_east" | "north_west" | "south_east" | "south_west"))
}
pub fn straight_rail(s: St) -> bool {
    matches!(s.get("shape"), Some("east_west" | "north_south"))
}
pub fn can_attach_support(s: St, flat: Dir) -> bool {
    s.get("face") == Some("wall") || Some(flat) == dir(s, "facing")
}
pub fn can_attach_player(s: St, primary: Dir, flat: Dir) -> bool {
    match s.get("face") {
        Some("wall") => horizontal(primary) && Some(primary.opposite()) == dir(s, "facing"),
        f => primary == if f == Some("ceiling") { Dir::Up } else { Dir::Down } && Some(flat) == dir(s, "facing"),
    }
}
/// `canPlaceFace`.
pub fn can_face(data: Option<Facing>, s: St, primary: Dir, flat: Dir) -> bool {
    if ends(s, "_hanging_sign") || s.id() == "cocoa" {
        return true;
    }
    if s.id() == "bell" {
        return !matches!(s.get("attachment"), Some("floor" | "ceiling")) || Some(flat) == dir(s, "facing");
    }
    let f = if rail(s) { Some(rail_face(s)) } else { facing(s) };
    let (Some(f), Some(data)) = (f, data) else { return !(torch(s) && !wall_torch(s)) || primary == Dir::Down };
    let turned = if data.reversed { f.opposite() } else { f };
    match data.kind {
        0 => turned == primary,
        1 => turned == flat,
        2 => can_attach_support(s, flat),
        3 => flat.clockwise() == f,
        4 => f.axis() == flat.axis(),
        _ => true,
    }
}

/// `IsBlockSupportedCarpet`.
pub fn carpet(s: St) -> bool {
    !(face_attached(s) || wall_skull(s) || rail(s) || torch(s) || coral_fan(s))
}
fn axis_side(s: St) -> Dir {
    match s.get("axis") {
        Some("x") => Dir::West,
        Some("y") => Dir::Down,
        _ => Dir::North,
    }
}
/// `applyPlacementFacing`.
pub fn click_side(s: St, side: Dir, client: St) -> Dir {
    let f = dir(s, "facing").unwrap_or(side);
    if slab(s) {
        if double_slab(s) && slab(client) && !double_slab(client) {
            return if client.get("type") == Some("top") { Dir::Down } else { Dir::Up };
        }
        return Dir::North;
    }
    if s.has("axis") {
        return axis_side(s);
    }
    if wall_sign(s) || wall_banner(s) || wall_skull(s) {
        return f;
    }
    if wall_hanging_sign(s) {
        return sign_side(s);
    }
    if ceiling_hanging_sign(s) {
        return Dir::Down;
    }
    if dripleaf(s) || standing_sign(s) {
        return Dir::Up;
    }
    if speleothem(s) {
        return tip(s).unwrap_or(side);
    }
    if front_and_top(s) {
        return front_top_side(s).unwrap_or(side);
    }
    if lantern(s) {
        return lantern_side(s);
    }
    if face_attached(s) {
        return attach_side(s);
    }
    if coral_wall_fan(s) || amethyst_cluster(s) || lightning_rod(s) || shulker_box(s) || wall_torch(s) {
        return f;
    }
    if coral_fan(s) || torch(s) {
        return Dir::Up;
    }
    if trapdoor(s) {
        return if o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on() { Dir::Up } else { f };
    }
    if anvil(s) {
        return if o::ADVANCED_ACCURATE_BLOCK_PLACEMENT.on() || o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on() { f } else { f.counter_clockwise() };
    }
    if rail(s) {
        return rail_face(s);
    }
    match s.id() {
        "bell" => bell_side(s),
        "cocoa" | "hopper" => f.opposite(),
        "ladder" | "tripwire_hook" | "end_rod" => f,
        _ => side,
    }
}
/// `applyHitVec`.
pub fn hit_vec(p: P, s: St, side: Dir) -> V {
    let below = step(p, Dir::Down, 1);
    if s.id() == "bell" {
        return on_side(p, bell_side(s));
    }
    if ceiling_hanging_sign(s) {
        return on_side(step(p, Dir::Up, 1), Dir::Down);
    }
    if dripleaf(s) {
        return on_side(below, Dir::Up);
    }
    if let Some(t) = tip(s) {
        return on_side(step(p, t.opposite(), 1), t);
    }
    if front_and_top(s) {
        return front_top_side(s).map_or(corner(p), |d| on_side(p, d));
    }
    if stairs(s) {
        return at_y(p, if s.get("half") == Some("top") { 0.75 } else { 0.25 });
    }
    if slab(s) {
        if double_slab(s) {
            return if horizontal(side) { corner(p) } else { on_side(p, side) };
        }
        return at_y(p, if s.get("type") == Some("top") { 0.75 } else { 0.25 });
    }
    if trapdoor(s) {
        return at_y(p, if s.get("half") == Some("top") { 0.75 } else { 0.25 });
    }
    if door(s) {
        let right = s.get("hinge") == Some("right");
        let (a, b) = if right { (0.75, 0.25) } else { (0.25, 0.75) };
        let (x, z) = match dir(s, "facing") {
            Some(Dir::East) => (0.5, a),
            Some(Dir::West) => (0.5, b),
            Some(Dir::South) => (b, 0.5),
            Some(Dir::North) => (a, 0.5),
            _ => (0.5, 0.5),
        };
        return [f64::from(p[0]) + x, f64::from(p[1]) + 0.5, f64::from(p[2]) + z];
    }
    if coral_fan(s) && !coral_wall_fan(s) || torch(s) && !wall_torch(s) {
        return on_side(below, Dir::Up);
    }
    if face_attached(s) && s.id() != "grindstone" {
        return on_side(p, match s.get("face") {
            Some("ceiling") => Dir::Down,
            Some("floor") => Dir::Up,
            _ => side,
        });
    }
    if on_support(s) {
        return on_side(p, side);
    }
    corner(p)
}
/// The blocks that hang on the block behind their side.
fn on_support(s: St) -> bool {
    wall_torch(s) || wall_skull(s) || wall_sign(s) || wall_banner(s) || wall_hanging_sign(s) || coral_wall_fan(s) || amethyst_cluster(s) || one_of(s, &["ladder", "tripwire_hook", "end_rod", "cocoa"])
}
fn support_pos(p: P, s: St, side: Dir) -> P {
    let below = step(p, Dir::Down, 1);
    if s.id() == "bell" {
        return bell_pos(p, s);
    }
    if ceiling_hanging_sign(s) {
        return step(p, Dir::Up, 1);
    }
    if lantern(s) {
        return step(p, lantern_side(s).opposite(), 1);
    }
    if dripleaf(s) || torch(s) && !wall_torch(s) || coral_fan(s) && !coral_wall_fan(s) {
        return below;
    }
    if let Some(t) = tip(s) {
        return step(p, t.opposite(), 1);
    }
    if face_attached(s) {
        return attach_pos(p, s);
    }
    if wall_torch(s) || coral_wall_fan(s) {
        return dir(s, "facing").map_or(p, |f| step(p, f.opposite(), 1));
    }
    if on_support(s) || faces(s) { step(p, side.opposite(), 1) } else { p }
}
/// `hasGui`: what a click would use instead.
pub fn has_gui(s: St) -> bool {
    trapdoor(s) || button(s) || door(s) || fence_gate(s) || bed(s) || one_of(s, &["crafting_table", "smithing_table", "fletching_table", "grindstone", "lever", "note_block"]) || s.has_block_entity() && !one_of(s, &["comparator", "jigsaw"])
}
/// `createVanillaPlacementClick`.
pub fn vanilla_click(n: &dyn Native, p: P, s: St, client: St, fallback: Dir, sneak: bool, order: [Dir; 6]) -> Option<Click> {
    let mut side = click_side(s, fallback, client);
    if wall_hanging_sign(s) {
        side = hanging_side(n, p, s);
    } else if faces(s) {
        side = face_look(n, p, s, Some(order))?.opposite();
    }
    let mut to = support_pos(p, s, side);
    if to != p {
        let support = cli(n, to);
        if replaceable(support) {
            if s.id() != "end_rod" {
                return None;
            }
            to = p;
        } else if !sneak && has_gui(support) && !chain_click(s, support, side) || rod_reversed(s, support) {
            return None;
        }
    }
    Some(Click { pos: to, side, at: if to == p { hit_vec(p, s, side) } else { on_side(to, side) } })
}

// ---- what vanilla would make of the click
fn waterlogged_only(s: St) -> bool {
    waterloggable(s) && (rail(s) || candle(s) || multiface(s) || s.id() == "sea_pickle" || campfire(s))
}
fn derived(s: St) -> bool {
    let id = s.id();
    let growing = matches!(id, "kelp" | "kelp_plant" | "weeping_vines" | "weeping_vines_plant" | "twisting_vines" | "twisting_vines_plant" | "cave_vines" | "cave_vines_plant");
    let looks = coral_wall_fan(s) || button(s) || lantern(s) || wall_banner(s) || wall_sign(s) || wall_skull(s) || wall_torch(s) || matches!(id, "cocoa" | "grindstone" | "tripwire_hook");
    ends(s, "chest") && id != "ender_chest"
        || matches!(id, "bell" | "ladder" | "decorated_pot" | "dried_ghast" | "creaking_heart")
        || door(s)
        || s.has("axis") && !matches!(id, "nether_portal")
        || slab(s)
        || shelf(s)
        || stairs(s)
        || trapdoor(s)
        || wall_hanging_sign(s)
        || golem_statue(s)
        || growing
        || waterloggable(s)
        || looks
        || front_and_top(s)
        || by_click(s)
}
/// Vanilla goes through `getNearestLookingDirections` for these.
pub fn by_list(s: St) -> bool {
    face_attached(s) || torch(s) || faces(s) || lantern(s) || wall_sign(s) || wall_banner(s) || wall_skull(s) || wall_hanging_sign(s) || coral_wall_fan(s) || one_of(s, &["ladder", "tripwire_hook", "cocoa"])
}
/// `isClickFaceControlledBlock`.
pub fn by_click(s: St) -> bool {
    s.id() == "hopper" || shulker_box(s) || amethyst_cluster(s) || lightning_rod(s) || s.id() == "end_rod"
}
/// `canPlaceSourceDerivedState`: `getStateForPlacement` of the click gives the wanted state. While a
/// rotation is faked the game answers for that one.
pub fn can_derive(n: &mut dyn Native, s: St, click: Click) -> bool {
    if !derived(s) {
        return true;
    }
    let Some(made) = placed(n, s, click) else { return false };
    if o::PRINTER_ACCURATE_BLOCK_PLACEMENT.on() && carpet(s) {
        return true;
    }
    let eq = |l: &[&str]| made.same_block(s) && l.iter().all(|k| made.get(k) == s.get(k));
    if door(s) {
        return eq(&["facing", "hinge", "half"]);
    }
    if golem_statue(s) {
        return eq(&["facing", "waterlogged"]);
    }
    if waterlogged_only(s) {
        return eq(&["waterlogged", "facing", "vertical_direction"]);
    }
    same(made, s)
}
fn placed(n: &mut dyn Native, s: St, click: Click) -> Option<St> {
    let v = view(n)?;
    let item = litematica::pick::as_item(n.host(), s).map(|i| i.item());
    let replace = replaceable(cli(n, click.pos));
    if replace && face_attached(s) && o::DISABLE_SINGLEPLAYER_HANDLE.on() {
        // `FaceAttachedHorizontalDirectionalBlock`: the player's own list, the faked horizontal direction.
        let flat = fake::flat(v.yaw);
        return ordered(v.yaw, v.pitch).into_iter().find_map(|d| {
            let (face, to) = match d {
                Dir::Up => ("ceiling", flat),
                Dir::Down => ("floor", flat),
                d => ("wall", d.opposite()),
            };
            let made = s.default_state().with("face", face).with("facing", to.name());
            n.survives(click.pos, made).then_some(made)
        });
    }
    let (yaw, pitch) = fake::shown(s, replace, (v.yaw, v.pitch)).unwrap_or((v.yaw, v.pitch));
    n.placement_state(false, s, item, click, (yaw, pitch, v.sneaking), replace)
}
/// `simulateFacingData`.
pub fn simulated(n: &mut dyn Native, s: St, p: P) -> bool {
    if !s.has("facing") || by_click(s) {
        return true;
    }
    let made = placed(n, s, Click { pos: p, side: Dir::North, at: center(p) });
    match made {
        Some(m) => facing(m) == facing(s),
        None => {
            crate::msg::unchecked(&format!("Cannot get tested orientation of given block {}", name_text(s)));
            Some(looking(n)) == facing(s)
        }
    }
}

// ---- fluids and more
pub fn fluid_source(s: St) -> bool {
    one_of(s, &["water", "lava"]) && s.int("level") == 0 || one_of(s, &["bubble_column", "seagrass", "tall_seagrass"]) || s.flag("waterlogged") && replaceable(s)
}
pub fn water_source(s: St) -> bool {
    s.id() == "water" && s.int("level") == 0 || one_of(s, &["bubble_column", "seagrass", "tall_seagrass"]) || s.flag("waterlogged") && replaceable(s)
}
pub fn bamboo_waiting(n: &dyn Native, p: P, s: St, c: St) -> bool {
    let up = step(p, Dir::Up, 1);
    if s.id() != "bamboo" || c.id() != "bamboo_sapling" || sch(up).id() != "bamboo" {
        return false;
    }
    let a = cli(n, up);
    replaceable(a) || a.is_air() || a.id() == "bamboo"
}
/// `requiresMoreAction`.
pub fn more_action(s: St, c: St) -> bool {
    let same_kind = s.same_block(c);
    if segmented(s) && same_kind {
        return dir(c, "facing") != dir(s, "facing") || segments(c) > segments(s);
    }
    if same_kind {
        let cmp = |k: &str| c.int(k).cmp(&s.int(k));
        use std::cmp::Ordering::{Greater, Less};
        match s.id() {
            "sea_pickle" => return cmp("pickles") != Less && (cmp("pickles") == Greater || c.get("waterlogged") != s.get("waterlogged")),
            "snow" if cmp("layers") != std::cmp::Ordering::Equal => return cmp("layers") == Greater,
            "turtle_egg" => return cmp("eggs") == Greater,
            "composter" if s.int("level") > 0 => return c.int("level") != s.int("level"),
            _ => {}
        }
    }
    if double_slab(s) && slab(c) && !double_slab(c) {
        return !same_kind;
    }
    if c.id() == "snow" && c.int("layers") < 3 && s.id() != "snow" {
        return false;
    }
    c.id() == "dirt" && s.id() == "dirt_path" || !c.is_air() && !replaceable(c)
}
/// `hasPowerRelatedState`.
pub fn power_related(s: St) -> bool {
    ends(s, "_leaves")
        || rail(s) && s.id() != "rail"
        || button(s)
        || door(s)
        || trapdoor(s)
        || fence_gate(s)
        || any_skull(s)
        || shelf(s)
        || lightning_rod(s)
        || ends(s, "copper_bulb")
        || ends(s, "_pressure_plate")
        || piston_base(s)
        || dispenser(s)
        || redstone_torch(s)
        || one_of(s, &[
            "water", "lava", "observer", "repeater", "comparator", "lever", "redstone_wire", "redstone_ore", "deepslate_redstone_ore", "redstone_lamp", "note_block", "scaffolding", "hopper", "crafter",
            "tripwire", "tripwire_hook", "daylight_detector", "bell", "lectern", "target", "beehive", "bee_nest", "composter", "respawn_anchor", "cake",
        ])
}
