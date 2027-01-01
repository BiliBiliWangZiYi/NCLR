//! What the mod asks of the game (`Minecraft`, `MultiPlayerGameMode`, `ClientLevel`, `LocalPlayer`).
//! The calls are made by `native/bm.rs`, compiled inside the game; its table is good while the
//! game runs one of our mixins (`during`).
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub type Pos = [i32; 3];
pub type V3 = [f64; 3];

/// `Direction` by ordinal.
pub type Dir = usize;
pub const DOWN: Dir = 0;
pub const UP: Dir = 1;
pub const NORTH: Dir = 2;
pub const SOUTH: Dir = 3;
pub const WEST: Dir = 4;
pub const EAST: Dir = 5;
pub const STEPS: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
/// `Direction.Plane.HORIZONTAL`.
pub const HORIZONTAL: [Dir; 4] = [NORTH, EAST, SOUTH, WEST];
pub const NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

pub fn rel(p: Pos, d: Dir) -> Pos {
    offset(p, STEPS[d])
}
pub fn offset(p: Pos, by: Pos) -> Pos {
    [p[0] + by[0], p[1] + by[1], p[2] + by[2]]
}
pub fn above(p: Pos, n: i32) -> Pos {
    [p[0], p[1] + n, p[2]]
}
pub fn below(p: Pos) -> Pos {
    above(p, -1)
}
pub fn center(p: Pos) -> V3 {
    p.map(|v| f64::from(v) + 0.5)
}
pub fn containing(p: V3) -> Pos {
    p.map(|v| v.floor() as i32)
}
pub fn dist_sqr(a: V3, b: V3) -> f64 {
    let d = sub(a, b);
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, by: f64) -> V3 {
    a.map(|v| v * by)
}

/// `AABB.intersects`, boxes as min and max corners.
pub fn intersects(a: (V3, V3), b: (V3, V3)) -> bool {
    (0..3).all(|i| a.0[i] < b.1[i] && a.1[i] > b.0[i])
}
pub fn block_box(p: Pos) -> (V3, V3) {
    (p.map(f64::from), p.map(|v| f64::from(v) + 1.0))
}

/// What the mod reads of a block state.
#[derive(Clone, Debug)]
pub struct State {
    pub id: u32,
    pub block: String,
    pub air: bool,
    /// `getDestroySpeed`.
    pub hardness: f32,
    pub replaceable: bool,
}

#[derive(Clone, Debug)]
pub struct Stack {
    pub item: String,
    pub count: i32,
    pub damageable: bool,
    pub damage: i32,
    pub max_damage: i32,
    /// `getDestroySpeed(piston)`.
    pub piston_speed: f32,
    pub efficiency: i32,
    pub enchanted: bool,
    pub food: bool,
}

/// What `Player.getDestroySpeed` takes from the player.
#[derive(Clone, Copy, Debug)]
pub struct Digging {
    /// `MobEffectUtil.getDigSpeedAmplification`, with `hasDigSpeed`.
    pub haste: Option<i32>,
    pub fatigue: Option<i32>,
    pub break_speed: f32,
    /// `SUBMERGED_MINING_SPEED` while the eyes are in water.
    pub submerged: Option<f32>,
    pub on_ground: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub pos: V3,
    pub velocity: V3,
    pub eye: V3,
    pub bounds: (V3, V3),
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub food: i32,
    pub dead: bool,
    pub using_item: bool,
}

impl Player {
    pub fn block(&self) -> Pos {
        containing(self.pos)
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: u32,
    pub pos: V3,
    pub item: String,
}

/// A block with its properties: name, default value, possible values.
#[derive(Clone, Debug)]
pub struct Block {
    pub id: String,
    pub properties: Vec<(String, String, Vec<String>)>,
}

type G = *mut ();

pub struct Ops {
    pub in_level: fn(G) -> bool,
    pub paused: fn(G) -> bool,
    pub block: fn(G, Pos) -> u32,
    pub state: fn(G, u32) -> State,
    pub property: fn(G, u32, &str) -> Option<String>,
    pub passable: fn(G, Pos) -> bool,
    /// `level.clip(COLLIDER, NONE)`: the block hit.
    pub clip: fn(G, V3, V3) -> Option<Pos>,
    /// `BlockItem.canPlace` of the block's default state.
    pub can_place: fn(G, Pos, &str) -> bool,
    pub torch_survives: fn(G, Pos) -> bool,
    /// `PistonBaseBlock.getNeighborSignal`.
    pub piston_signal: fn(G, Pos, Dir) -> bool,
    /// `PistonBaseBlock.isPushable(STONE, ..)`.
    pub stone_pushable: fn(G, Pos, Dir) -> bool,
    pub in_range: fn(G, Pos) -> bool,
    /// Whether the block can hold up a torch (`isFaceSturdy(UP, CENTER)`); `None` for no such block.
    pub sturdy: fn(G, &str) -> Option<bool>,
    pub player: fn(G) -> Option<Player>,
    pub set_velocity: fn(G, V3),
    pub set_sprinting: fn(G, bool),
    pub set_look: fn(G, f32, f32),
    pub send_look: fn(G, f32, f32),
    pub survival: fn(G) -> bool,
    pub digging: fn(G) -> Digging,
    pub stack: fn(G, usize) -> Option<Stack>,
    pub selected: fn(G) -> usize,
    pub select: fn(G, usize),
    pub sync_selected: fn(G),
    pub own_menu: fn(G) -> bool,
    /// `handleContainerInput(0, slot, button, SWAP or PICKUP)`.
    pub click: fn(G, usize, i32, bool),
    /// `gameMode.useItemOn` with the off hand: block, face, point.
    pub use_offhand_on: fn(G, Pos, Dir, V3),
    pub start_destroy: fn(G, Pos, Dir),
    pub continue_destroy: fn(G, Pos, Dir),
    pub stop_destroy: fn(G),
    pub swing: fn(G),
    pub use_key: fn(G, bool),
    pub release_using: fn(G),
    pub items: fn(G) -> Vec<Item>,
    pub integrated: fn(G) -> bool,
    pub remesh: fn(G, Pos),
    pub block_table: fn(G) -> Vec<Block>,
    pub translate: fn(&str) -> Option<String>,
}

thread_local! {
    static ARMED: Cell<Option<(G, &'static Ops)>> = const { Cell::new(None) };
    static STATES: RefCell<HashMap<u32, Rc<State>>> = RefCell::default();
    /// Every block, by id.
    static BLOCKS: RefCell<Rc<Vec<Block>>> = RefCell::default();
    static MESSAGES: RefCell<Vec<Message>> = const { RefCell::new(Vec::new()) };
}
static OPS: std::sync::OnceLock<&'static Ops> = std::sync::OnceLock::new();

pub enum Message {
    ActionBar(String),
    Chat(String),
}

/// Runs `f` with the game reachable.
pub fn during<R>(game: *mut (), ops: &'static Ops, f: impl FnOnce() -> R) -> R {
    let _ = OPS.set(ops);
    let outer = ARMED.replace(Some((game, ops)));
    if BLOCKS.with_borrow(|n| n.is_empty()) {
        let mut blocks = (ops.block_table)(game);
        blocks.sort_by(|a, b| a.id.cmp(&b.id));
        BLOCKS.set(Rc::new(blocks));
    }
    let result = f();
    ARMED.set(outer);
    result
}

fn call<R>(f: impl FnOnce(G, &'static Ops) -> R) -> Option<R> {
    ARMED.get().map(|(g, o)| f(g, o))
}

pub fn in_level() -> bool {
    call(|g, o| (o.in_level)(g)) == Some(true)
}
pub fn paused() -> bool {
    call(|g, o| (o.paused)(g)) == Some(true)
}
pub fn block_id(p: Pos) -> u32 {
    call(|g, o| (o.block)(g, p)).unwrap_or(0)
}
/// `level.getBlockState`.
pub fn state(p: Pos) -> Rc<State> {
    let id = block_id(p);
    if let Some(s) = STATES.with_borrow(|m| m.get(&id).cloned()) {
        return s;
    }
    let none = State { id, block: "minecraft:air".into(), air: true, hardness: 0.0, replaceable: true };
    let Some(s) = call(|g, o| Rc::new((o.state)(g, id))) else { return Rc::new(none) };
    STATES.with_borrow_mut(|m| m.insert(id, s.clone()));
    s
}
/// A new level may have another state table.
pub fn forget_states() {
    STATES.with_borrow_mut(HashMap::clear);
}
pub fn property(p: Pos, name: &str) -> Option<String> {
    call(|g, o| (o.property)(g, (o.block)(g, p), name)).flatten()
}
pub fn replaceable(p: Pos) -> bool {
    state(p).replaceable
}
pub fn passable(p: Pos) -> bool {
    call(|g, o| (o.passable)(g, p)) == Some(true)
}
pub fn clip(from: V3, to: V3) -> Option<Pos> {
    call(|g, o| (o.clip)(g, from, to)).flatten()
}
pub fn can_place(p: Pos, block: &str) -> bool {
    call(|g, o| (o.can_place)(g, p, block)) == Some(true)
}
pub fn torch_survives(p: Pos) -> bool {
    call(|g, o| (o.torch_survives)(g, p)) == Some(true)
}
pub fn piston_signal(p: Pos, push: Dir) -> bool {
    call(|g, o| (o.piston_signal)(g, p, push)) == Some(true)
}
pub fn stone_pushable(p: Pos, d: Dir) -> bool {
    call(|g, o| (o.stone_pushable)(g, p, d)) == Some(true)
}
/// `isWithinBlockInteractionRange(pos, 0)`.
pub fn in_range(p: Pos) -> bool {
    call(|g, o| (o.in_range)(g, p)).unwrap_or(true)
}
pub fn sturdy(block: &str) -> Option<bool> {
    call(|g, o| (o.sturdy)(g, block)).flatten()
}
pub fn player() -> Option<Player> {
    call(|g, o| (o.player)(g)).flatten()
}
pub fn set_velocity(v: V3) {
    call(|g, o| (o.set_velocity)(g, v));
}
pub fn set_sprinting(on: bool) {
    call(|g, o| (o.set_sprinting)(g, on));
}
pub fn set_look(yaw: f32, pitch: f32) {
    call(|g, o| (o.set_look)(g, yaw, pitch));
}
pub fn send_look(yaw: f32, pitch: f32) {
    call(|g, o| (o.send_look)(g, yaw, pitch));
}
pub fn survival() -> bool {
    call(|g, o| (o.survival)(g)) == Some(true)
}
pub fn digging() -> Option<Digging> {
    call(|g, o| (o.digging)(g))
}
pub fn stack(slot: usize) -> Option<Stack> {
    call(|g, o| (o.stack)(g, slot)).flatten()
}
pub fn selected() -> usize {
    call(|g, o| (o.selected)(g)).unwrap_or(0)
}
pub fn select(slot: usize) {
    call(|g, o| (o.select)(g, slot));
}
pub fn sync_selected() {
    call(|g, o| (o.sync_selected)(g));
}
pub fn own_menu() -> bool {
    call(|g, o| (o.own_menu)(g)) == Some(true)
}
pub fn swap(slot: usize, with: usize) {
    call(|g, o| (o.click)(g, slot, with as i32, true));
}
pub fn pickup(slot: usize) {
    call(|g, o| (o.click)(g, slot, 0, false));
}
pub fn use_offhand_on(p: Pos, face: Dir, at: V3) {
    call(|g, o| (o.use_offhand_on)(g, p, face, at));
}
pub fn start_destroy(p: Pos, face: Dir) {
    call(|g, o| (o.start_destroy)(g, p, face));
}
pub fn continue_destroy(p: Pos, face: Dir) {
    call(|g, o| (o.continue_destroy)(g, p, face));
}
pub fn stop_destroy() {
    call(|g, o| (o.stop_destroy)(g));
}
pub fn swing() {
    call(|g, o| (o.swing)(g));
}
/// False when the game is not reachable now.
pub fn use_key(down: bool) -> bool {
    call(|g, o| (o.use_key)(g, down)).is_some()
}
pub fn release_using() {
    call(|g, o| (o.release_using)(g));
}
pub fn items() -> Vec<Item> {
    call(|g, o| (o.items)(g)).unwrap_or_default()
}
pub fn integrated() -> bool {
    call(|g, o| (o.integrated)(g)) == Some(true)
}
pub fn remesh(p: Pos) {
    call(|g, o| (o.remesh)(g, p));
}

/// `StringUtils.translate`, `%s` and `%d` filled in in order.
pub fn tr(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    let text = OPS.get().and_then(|o| (o.translate)(key)).unwrap_or_else(|| key.to_string());
    fill(&text, args)
}

pub fn fill(text: &str, args: &[&dyn std::fmt::Display]) -> String {
    let (mut out, mut args, mut rest) = (String::new(), args.iter(), text);
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        match rest.chars().next() {
            Some('s' | 'd') => {
                if let Some(a) = args.next() {
                    out.push_str(&a.to_string());
                }
                rest = &rest[1..];
            }
            Some('%') => {
                out.push('%');
                rest = &rest[1..];
            }
            _ => out.push('%'),
        }
    }
    out + rest
}

/// `block.getName()`.
pub fn block_name(id: &str) -> String {
    let look = |id: &str| OPS.get().and_then(|o| (o.translate)(&format!("block.{}", id.replace([':', '/'], "."))));
    // A wall block has the name of its standing one.
    look(id).or_else(|| look(&id.replace("_wall_", "_").replace(":wall_", ":"))).unwrap_or_else(|| id.to_string())
}

fn full_id(name: &str) -> String {
    if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") }
}

/// `BlocksCompat.blockFromName`: by id, else by its name in the game's language.
pub fn block_from_name(name: &str) -> Option<String> {
    let blocks = BLOCKS.with_borrow(Rc::clone);
    let id = full_id(name);
    if blocks.binary_search_by(|b| b.id.as_str().cmp(&id)).is_ok() {
        return Some(id);
    }
    blocks.iter().find(|b| block_name(&b.id).to_lowercase() == name.to_lowercase()).map(|b| b.id.clone())
}

/// The block of the registry with id `id`.
pub fn block_of(id: &str) -> Option<Block> {
    let id = full_id(id);
    BLOCKS.with_borrow(|blocks| blocks.binary_search_by(|b| b.id.as_str().cmp(&id)).ok().map(|i| blocks[i].clone()))
}

/// `BlockUtils.getBlockStateFromString`: the block's id and all its properties; properties and
/// values it does not have are passed over.
pub fn parse_state(text: &str) -> Option<(String, Vec<(String, String)>)> {
    let (name, rest) = text.split_once('[').map_or((text, ""), |(n, r)| (n, r.strip_suffix(']').unwrap_or("")));
    let block = block_of(name.trim())?;
    let given: Vec<(&str, &str)> = rest.split(',').filter_map(|p| p.split_once('=')).collect();
    let props = block.properties.iter().map(|(k, def, values)| {
        let v = given.iter().rev().find(|(n, v)| n == k && values.iter().any(|x| x == v)).map_or(def.as_str(), |g| g.1);
        (k.clone(), v.to_string())
    });
    Some((block.id.clone(), props.collect()))
}

/// `Messager.actionBar`.
pub fn action_bar(message: String) {
    MESSAGES.with_borrow_mut(|m| m.push(Message::ActionBar(message)));
}
/// `Messager.chat`.
pub fn chat(message: String) {
    MESSAGES.with_borrow_mut(|m| m.push(Message::Chat(message)));
}
pub fn take_messages() -> Vec<Message> {
    MESSAGES.take()
}

#[cfg(test)]
mod tests {
    #[test]
    fn fills_arguments_in_order() {
        assert_eq!(super::fill("Pos %d set to %s, %s (100%%) 5% x", &[&1, &"a", &2]), "Pos 1 set to a, 2 (100%) 5% x");
    }
}
