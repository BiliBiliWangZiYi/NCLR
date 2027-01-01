//! Buttons of the player's own around the inventory, each running a command, and their editor.
//! They are kept and shared in the form NotEnoughUpdates and Firmament use, so a set goes from
//! one to the other.

use crate::data::Data;
use crate::field::Field;
use crate::json::{self, Json};
use crate::paint::{self, Painter, Rect, inside, overlaps};
use crate::ui::{Action, World, drawable};
use mod_api::ItemStack;
use std::collections::HashMap;

/// The file they are kept in, and where one that can't be read is put aside.
const FILE: &str = "buttons.json";
const ASIDE: &str = "buttons-unread.json";
/// What a shared set starts with, before base64.
const SHARED: &str = "NEUBUTTONS/";
/// The most a set holds.
const MOST: usize = 200;
/// The size of the player's inventory, which the editor stands for.
pub const INVENTORY: [f32; 2] = [176.0, 166.0];
const LOOKS: usize = 5;
const ACROSS: usize = 8;
const ROWS: usize = 3;

/// The icons shown first.
const USUAL: [&str; 24] = [
    "SKYBLOCK_MENU", "WORKBENCH", "LEATHER_CHESTPLATE", "ARMOR_STAND", "CHEST", "ENDER_CHEST", "BONE", "GOLD_BLOCK",
    "GOLD_BARDING", "COMPASS", "EMPTY_MAP", "RAW_FISH", "FISHING_ROD", "EMERALD", "IRON_SWORD", "DIAMOND_PICKAXE",
    "POTION", "NETHER_STAR", "ANVIL", "ENCHANTED_BOOK", "BOOK", "PAINTING", "COMMAND", "WHEAT",
];
/// Heads that stand for places: a name to search and the skin.
const HEADS: [(&str, &str); 26] = [
    ("Private Island", "c9c8881e42915a9d29bb61a16fb26d059913204d265df5b439b3d792acd56"),
    ("SkyBlock Hub", "d7cc6687423d0570d556ac53e0676cb563bbdd9717cd8269bdebed6f6d4e7bf8"),
    ("Dungeon Hub", "9b56895b9659896ad647f58599238af532d46db9c1b0389b8bbeb70999dab33d"),
    ("The Garden", "f4880d2c1e7b86e87522e20882656f45bafd42f94932b2c5e0d6ecaa490cb4c"),
    ("The Barn", "4d3a6bd98ac1833c664c4909ff8d2dc62ce887bdcf3cc5b3848651ae5af6b"),
    ("Mushroom Desert", "51539dddf9ed255ece6348193cd75012c82c93aec381f05572cecf7379711b3b"),
    ("The Park", "a221f813dacee0fef8c59f76894dbb26415478d9ddfc44c2e708a6d3b7549b"),
    ("Park Jungle", "79ca3540621c1c79c32bf42438708ff1f5f7d0af9b14a074731107edfeb691c"),
    ("Gold Mine", "73bc965d579c3c6039f0a17eb7c2e6faf538c7a5de8e60ec7a719360d0a857a9"),
    ("Deep Caverns", "569a1f114151b4521373f34bc14c2963a5011cdc25a6554c48c708cd96ebfc"),
    ("Dwarven Mines", "6b20b23c1aa2be0270f016b4c90d6ee6b8330a17cfef87869d6ad60b2ffbf3b5"),
    ("Dwarven Forge", "5cbd9f5ec1ed007259996491e69ff649a3106cf920227b1bb3a71ee7a89863f"),
    ("Dwarven Base Camp", "2461ec3bd654f62ca9a393a32629e21b4e497c877d3f3380bcf2db0e20fc0244"),
    ("Crystal Hollows", "21dbe30b027acbceb612563bd877cd7ebb719ea6ed1399027dcee58bb9049d4a"),
    ("Crystal Nucleus", "34d42f9c461cee1997b67bf3610c6411bf852b9e5db607bbf626527cfb42912c"),
    ("Heart of the Mountain", "86f06eaa3004aeed09b3d5b45d976de584e691c0e9cade133635de93d23b9edb"),
    ("Heart of the Forest", "5ef539b165125cfa46b06ffb9659e7cf89084bbd3ede1b314edc8f443343d61c"),
    ("Spider's Den", "c754318a3376f470e481dfcd6c83a59aa690ad4b4dd7577fdad1c2ef08d8aee6"),
    ("Top of the Nest", "9d7e3b19ac4f3dee9c5677c135333b9d35a7f568b63d1ef4ada4b068b5a25"),
    ("The End", "7840b87d52271d2a755dedc82877e0ed3df67dcc42ea479ec146176b02779a5"),
    ("Dragon's Nest", "a1cd6d2d03f135e7c6b5d6cdae1b3a68743db4eb749faf7341e9fb347aa283b"),
    ("Crimson Isle", "c3687e25c632bce8aa61e0d64c24e694c3eea629ea944f4cf30dcfb4fbce071"),
    ("Museum", "438cf3f8e54afc3b3f91d20a49f324dca1486007fe545399055524c17941f4dc"),
    ("Wizard Tower", "838564e28aba98301dbda5fafd86d1da4e2eaeef12ea94dcf440b883e559311c"),
    ("Personal Bank", "e36e94f6c34a35465fce4a90f2e25976389eb9709a12273574ff70fd4daa6852"),
    ("Jerry's Workshop", "6dd663136cafa11806fdbca6b596afd85166b4ec02142c8d5ac8941d89ab7"),
];

/// A set to start from, each by its side: 0 above, 1 left, 2 right, 3 below. The icon
/// is an item or the name of a head.
type Set = &'static [(u8, &'static str, &'static str)];
const SIMPLE: Set = &[
    (0, "SkyBlock Hub", "warp hub"),
    (0, "Private Island", "warp island"),
    (0, "ENDER_CHEST", "storage"),
    (0, "LEATHER_CHESTPLATE", "wardrobe"),
    (0, "BONE", "pets"),
    (0, "GOLD_BLOCK", "ah"),
    (0, "GOLD_BARDING", "bz"),
];
const WARPS: Set = &[
    (0, "ENDER_CHEST", "storage"),
    (0, "LEATHER_CHESTPLATE", "wardrobe"),
    (0, "BONE", "pets"),
    (0, "Heart of the Mountain", "hotm"),
    (0, "Heart of the Forest", "hotf"),
    (0, "GOLD_BLOCK", "ah"),
    (0, "GOLD_BARDING", "bz"),
    (1, "Museum", "warp museum"),
    (1, "The Garden", "warp garden"),
    (1, "The Barn", "warp barn"),
    (1, "Mushroom Desert", "warp desert"),
    (2, "Private Island", "warp home"),
    (2, "SkyBlock Hub", "warp hub"),
    (2, "Dungeon Hub", "warp dungeon_hub"),
    (2, "The End", "warp end"),
    (3, "Gold Mine", "warp gold"),
    (3, "Deep Caverns", "warp deep"),
    (3, "Dwarven Mines", "warp mines"),
    (3, "Dwarven Forge", "warp forge"),
    (3, "Crystal Hollows", "warp crystals"),
    (3, "The Park", "warp park"),
    (3, "Top of the Nest", "warp spider"),
    (3, "Crimson Isle", "warp nether"),
];

/// Where a button is, from the window's left or right and its top or bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub right: bool,
    pub bottom: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub spot: Spot,
    /// A SkyBlock item's id, `skull:` and a skin, or a Minecraft item.
    pub icon: String,
    /// Without its slash.
    pub command: String,
    /// Which background.
    pub look: usize,
    pub big: bool,
}

fn side(big: bool) -> f32 {
    if big { 38.0 } else { 18.0 }
}
impl Tile {
    pub fn rect(&self, [x, y, w, h]: Rect) -> Rect {
        let Spot { x: dx, y: dy, right, bottom } = self.spot;
        let (left, top) = (if right { x + w } else { x }, if bottom { y + h } else { y });
        [left + dx as f32, top + dy as f32, side(self.big), side(self.big)]
    }
    fn json(&self) -> String {
        let Spot { x, y, right, bottom } = self.spot;
        format!(
            "{{\"x\":{x},\"y\":{y},\"anchorRight\":{right},\"anchorBottom\":{bottom},\"icon\":{},\"command\":{},\"backgroundIndex\":{},\"isGigantic\":{}}}",
            json::quoted(&self.icon), json::quoted(&self.command), self.look, self.big,
        )
    }
    fn read(json: &Json) -> Option<Self> {
        let whole = |key| json.get(key).and_then(Json::number).map(|n| n.clamp(-9999.0, 9999.0) as i32);
        let text = |key| json.get(key).and_then(Json::text).unwrap_or_default().trim().to_owned();
        let is = |key| json.get(key).is_some_and(Json::is_true);
        Some(Self {
            spot: Spot { x: whole("x")?, y: whole("y")?, right: is("anchorRight"), bottom: is("anchorBottom") },
            icon: text("icon"),
            command: bare(&text("command")).to_owned(),
            look: whole("backgroundIndex").map_or(0, |n| n.max(0) as usize % LOOKS),
            big: is("isGigantic"),
        })
    }
}
/// A command without its slash.
fn bare(command: &str) -> &str {
    command.trim().trim_start_matches('/').trim_start()
}

/// The buttons in `text`: a shared set, or the file of one of the mods. `None` when it is neither.
pub fn read(text: &str) -> Option<Vec<Tile>> {
    let shared = json::decode(text).and_then(|bytes| String::from_utf8(bytes).ok());
    let shared = shared.as_deref().and_then(|t| t.strip_prefix(SHARED));
    let all = Json::parse(shared.unwrap_or(text))?;
    let list = all.get("buttons").unwrap_or(&all).list()?;
    // Shared, each button is a text of its own.
    let one = |json: &Json| match json.text() {
        Some(text) => Tile::read(&Json::parse(text)?),
        None => Tile::read(json),
    };
    let found: Vec<Tile> = list.iter().filter_map(one).filter(|b| !b.command.is_empty()).take(MOST).collect();
    (list.is_empty() || list.iter().any(|b| one(b).is_some())).then_some(found)
}
pub fn shared(buttons: &[Tile]) -> String {
    let each: Vec<String> = buttons.iter().map(|b| json::quoted(&b.json())).collect();
    json::encode(format!("{SHARED}[{}]", each.join(",")).as_bytes())
}
fn file(buttons: &[Tile]) -> String {
    let each: Vec<String> = buttons.iter().map(Tile::json).collect();
    format!("{{\"buttons\":[\n{}\n]}}\n", each.join(",\n"))
}

/// The place for a button along one side of the window: how far from which of its edges.
fn along(at: f32, start: f32, long: f32, size: f32, free: bool, [first, step]: [f32; 2]) -> (i32, bool) {
    let far = at > start + long;
    let raw = (at - size / 2.0 - if far { start + long } else { start }).floor();
    let offset = if free {
        raw
    } else if far {
        2.0 + 20.0 * ((raw - 2.0) / 20.0).round().max(0.0)
    } else if at < start {
        let near = -2.0 - size;
        near - 20.0 * ((near - raw) / 20.0).round().max(0.0)
    } else {
        first + step * ((raw - first) / step).round().clamp(0.0, 7.0)
    };
    (offset as i32, far)
}
/// The spot for a button with its middle at `at`, in line with the window unless `free`.
pub fn spot(at: [f32; 2], window: Rect, big: bool, free: bool) -> Spot {
    let size = side(big);
    let (x, right) = along(at[0], window[0], window[2], size, free, [4.0, 21.0]);
    let (y, bottom) = along(at[1], window[1], window[3], size, free, [2.0, 20.0]);
    Spot { x, y, right, bottom }
}

/// Puts those over the window, whose slots they would hide, in free places above it.
fn moved_out(buttons: Vec<Tile>) -> Vec<Tile> {
    let window = [0.0, 0.0, INVENTORY[0], INVENTORY[1]];
    let (over, mut kept): (Vec<_>, Vec<_>) = buttons.into_iter().partition(|b| overlaps(b.rect(window), window));
    for mut button in over {
        button.big = false;
        for n in 0.. {
            button.spot = Spot { x: 4 + 21 * (n % 8), y: -20 - 20 * (n / 8), ..Spot::default() };
            if kept.iter().all(|k| !overlaps(k.rect(window), button.rect(window))) {
                break;
            }
        }
        kept.push(button);
    }
    kept
}
pub fn preset(set: Set) -> Vec<Tile> {
    let mut on = [0; 4];
    set.iter()
        .map(|&(side, icon, command)| {
            let n = on[side as usize];
            on[side as usize] += 1;
            let spot = match side {
                0 => Spot { x: 4 + 21 * n, y: -20, right: false, bottom: false },
                1 => Spot { x: -20, y: 2 + 20 * n, right: false, bottom: false },
                2 => Spot { x: 2, y: 2 + 20 * n, right: true, bottom: false },
                _ => Spot { x: 4 + 21 * n, y: 2, right: false, bottom: true },
            };
            let head = HEADS.iter().find(|h| h.0 == icon).map(|h| format!("skull:{}", h.1));
            Tile { spot, icon: head.unwrap_or_else(|| icon.to_owned()), command: command.to_owned(), look: 0, big: false }
        })
        .collect()
}

/// The item an icon is drawn with, for the game to read.
pub fn icon_snbt(data: &Data, icon: &str) -> Option<String> {
    let simple = |text: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || "_:.-/".contains(c));
    if let Some(skin) = icon.strip_prefix("skull:") {
        let known = !skin.is_empty() && skin.chars().all(|c| c.is_ascii_hexdigit());
        let texture = format!("{{\"textures\":{{\"SKIN\":{{\"url\":\"http://textures.minecraft.net/texture/{skin}\"}}}}}}");
        return known.then(|| {
            let value = json::encode(texture.as_bytes());
            format!("{{components:{{\"minecraft:profile\":{{properties:[{{name:\"textures\",value:\"{value}\"}}]}}}},id:\"minecraft:player_head\"}}")
        });
    }
    // Written by hand, "lapis sword" is meant as LAPIS_SWORD.
    let icon = &icon.trim().replace(' ', "_");
    if icon.is_empty() || icon.starts_with("extra:") || !simple(&icon.replace(';', "")) {
        return None;
    }
    if let Some(item) = data.find(icon).or_else(|| data.find(&icon.to_uppercase())) {
        return Some(data.item(item).snbt.to_owned());
    }
    let name = icon.to_lowercase();
    Some(format!("{{id:\"{}{name}\"}}", if name.contains(':') { "" } else { "minecraft:" }))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Goods(u32),
    Head(usize),
}
/// What the editor's controls do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    /// The window's own area.
    Panel,
    Pick(usize),
    Shut,
    /// Back to the presets.
    Done,
    Delete,
    Look(usize),
    Big,
    Heads(bool),
    Command,
    Search,
    Icon(Icon),
    Simple,
    Warps,
    Paste,
    Copy,
    Clear,
    Undo,
    Everywhere(bool),
}

#[derive(Default)]
struct Editor {
    chosen: Option<usize>,
    /// The button that follows the pointer, from where, and whether it has left.
    dragged: Option<(usize, [f32; 2], bool)>,
    /// Which of the two texts is typed in.
    typing: Option<bool>,
    command: Field,
    search: Field,
    heads: bool,
    /// What was searched, and what was found.
    asked: Option<(String, bool)>,
    found: Vec<Icon>,
    /// Rows of icons above those shown.
    above: usize,
    /// The set before the last one that took its place.
    before: Option<Vec<Tile>>,
    window: Rect,
    screen: [f32; 2],
}

#[derive(Default)]
pub struct Buttons {
    all: Vec<Tile>,
    read: bool,
    changed: bool,
    editor: Option<Editor>,
    stacks: HashMap<String, Option<ItemStack>>,
    /// Where they show, for the list to keep clear of.
    pub shown: Vec<Rect>,
}

impl Buttons {
    pub fn editing(&self) -> bool {
        self.editor.is_some()
    }
    pub fn command(&self, n: usize) -> Option<&str> {
        self.all.get(n).map(|b| b.command.as_str())
    }
    #[cfg(test)]
    pub fn all(&self) -> &[Tile] {
        &self.all
    }
    pub fn forget_items(&mut self) {
        self.stacks.clear();
    }
    pub fn edit(&mut self) {
        self.editor = Some(Editor::default());
    }
    pub fn leave(&mut self) {
        self.editor = None;
        self.prune();
    }
    /// Takes those without a command away: they do nothing.
    fn prune(&mut self) {
        let before = self.all.len();
        self.all.retain(|b| !b.command.trim().is_empty());
        self.changed |= self.all.len() != before;
    }

    fn load(&mut self, world: &dyn World) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        let Some(text) = world.load(FILE) else { return };
        match read(&text) {
            Some(all) => self.all = all,
            // Not lost when the next set is kept.
            None => world.keep(ASIDE, &text),
        }
    }
    fn save(&mut self, world: &dyn World) {
        if std::mem::take(&mut self.changed) {
            world.keep(FILE, &file(&self.all));
        }
    }

    fn draw_one(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, data: &Data, n: usize, rect: Rect) {
        let button = &self.all[n];
        let [x, y, w, h] = rect;
        plate(p, button.look, rect);
        let (edge, size) = if button.big { (3.0, 32.0) } else { (1.0, 16.0) };
        let stack = stack(&mut self.stacks, world, data, &button.icon);
        if !stack.is_some_and(|stack| p.draw.item_stack(stack, [x + edge, y + edge], size)) {
            let first = button.command.trim().rsplit(' ').next().and_then(|w| w.chars().next()).unwrap_or('+');
            p.centred(&first.to_uppercase().to_string(), rect, paint::WHITE);
        }
        if p.hover(rect) {
            p.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0x50FF_FFFF);
        }
    }

    /// The buttons around `window`, but those one of `covered` is over.
    pub fn draw(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, data: &Data, window: Rect, covered: &[Rect]) {
        self.load(world);
        self.save(world);
        for n in 0..self.all.len() {
            let rect = self.all[n].rect(window);
            if !self.all[n].command.is_empty() && !covered.iter().any(|&c| overlaps(c, rect)) {
                self.draw_one(p, world, data, n, rect);
                p.zone(rect, Action::Tile(n));
                self.shown.push(rect);
            }
        }
    }

    /// Whether a button at `spot` hides neither the window, another button nor part of itself.
    fn fits(&self, n: Option<usize>, spot: Spot, big: bool, window: Rect, [w, h]: [f32; 2]) -> bool {
        let rect = Tile { spot, big, ..Tile::default() }.rect(window);
        let inside = rect[0] >= 0.0 && rect[1] >= 0.0 && rect[0] + rect[2] <= w && rect[1] + rect[3] <= h;
        let others = self.all.iter().enumerate().filter(|(i, _)| Some(*i) != n);
        inside && !overlaps(rect, window) && others.into_iter().all(|(_, b)| !overlaps(b.rect(window), rect))
    }

    /// The editor: the buttons around a window as large as the inventory, which holds the controls.
    pub fn draw_editor(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, data: &Data, everywhere: bool) {
        self.load(world);
        let Some(mut e) = self.editor.take() else { return };
        let screen = p.draw.size();
        let window = [((screen[0] - INVENTORY[0]) / 2.0).floor(), ((screen[1] - INVENTORY[1]) / 2.0).floor(), INVENTORY[0], INVENTORY[1]];
        (e.window, e.screen) = (window, screen);
        if let Some((n, from, left)) = &mut e.dragged {
            *left |= (p.mouse[0] - from[0]).abs().max((p.mouse[1] - from[1]).abs()) > 3.0;
            let to = spot(p.mouse, window, self.all[*n].big, world.shift());
            if *left && !inside(window, p.mouse) && self.fits(Some(*n), to, self.all[*n].big, window, screen) {
                self.changed |= self.all[*n].spot != to;
                self.all[*n].spot = to;
            }
        }
        p.framed(window, paint::EDGE, paint::WINDOW);
        p.zone(window, Action::Edit(Edit::Panel));
        let mut over = inside(window, p.mouse) || e.dragged.is_some();
        for n in 0..self.all.len() {
            let rect = self.all[n].rect(window);
            let [x, y, w, h] = rect;
            if e.chosen == Some(n) {
                p.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], paint::ORANGE);
            }
            self.draw_one(p, world, data, n, rect);
            p.zone(rect, Action::Edit(Edit::Pick(n)));
            over |= p.hover(rect);
        }
        if !over {
            let new = spot(p.mouse, window, false, world.shift());
            if self.fits(None, new, false, window, screen) {
                let rect = Tile { spot: new, ..Tile::default() }.rect(window);
                p.framed(rect, paint::ORANGE, 0xA04E_3022);
                p.centred("+", rect, paint::PEACH);
            }
        }
        match e.chosen {
            Some(n) => self.draw_chosen(p, world, data, &mut e, n),
            None => self.draw_presets(p, world, &e, everywhere),
        }
        self.editor = Some(e);
    }

    fn draw_presets(&self, p: &mut Painter<'_, Action>, world: &dyn World, e: &Editor, everywhere: bool) {
        let [x, y, w, _] = e.window;
        let say = |key: &str| world.say(&format!("hql.buttons.{key}"));
        p.text(&world.say("hql.buttons"), x + 8.0, y + 8.0, paint::PEACH);
        p.button([x + w - 20.0, y + 5.0, 14.0, 14.0], "x", false, Action::Edit(Edit::Shut));
        for (i, line) in p.wrap(&say("help"), w - 16.0).iter().take(5).enumerate() {
            p.text(line, x + 8.0, y + 23.0 + i as f32 * 10.0, paint::SOFT);
        }
        let half = ((w - 19.0) / 2.0).floor();
        let pair = |p: &mut Painter<'_, Action>, row: f32, column: f32, key: &str, action: Edit, on: bool| {
            let rect = [x + 8.0 + column * (half + 3.0), y + 77.0 + row * 19.0, half, 16.0];
            if on { p.button(rect, &say(key), false, Action::Edit(action)) } else { p.disabled(rect, &say(key)) }
        };
        pair(p, 0.0, 0.0, "simple", Edit::Simple, true);
        pair(p, 0.0, 1.0, "warps", Edit::Warps, true);
        pair(p, 1.0, 0.0, "paste", Edit::Paste, true);
        pair(p, 1.0, 1.0, "copy", Edit::Copy, !self.all.is_empty());
        pair(p, 2.0, 0.0, "clear", Edit::Clear, !self.all.is_empty());
        pair(p, 2.0, 1.0, "undo", Edit::Undo, e.before.is_some());
        let label = p.fit(&say("everywhere"), w - 56.0);
        p.text(&label, x + 8.0, y + 144.0, paint::WHITE);
        let on = world.say(if everywhere { "hql.on" } else { "hql.off" });
        p.button([x + w - 42.0, y + 140.0, 34.0, 16.0], &on, everywhere, Action::Edit(Edit::Everywhere(!everywhere)));
    }

    fn draw_chosen(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, data: &Data, e: &mut Editor, n: usize) {
        let [x, y, w, _] = e.window;
        let (left, room, now) = (x + 8.0, w - 16.0, world.millis());
        let say = |key: &str| world.say(&format!("hql.buttons.{key}"));
        p.text(&say("command"), left, y + 6.0, paint::PEACH);
        p.button([x + w - 20.0, y + 3.0, 14.0, 14.0], "x", false, Action::Edit(Edit::Done));
        let field = |p: &mut Painter<'_, Action>, top: f32, field: &Field, on: bool, hint: &str, action: Edit| {
            let rect = [left, y + top, room, 16.0];
            p.framed(rect, if on || p.hover(rect) { paint::ORANGE } else { paint::EDGE }, paint::WELL);
            p.zone(rect, Action::Edit(action));
            if field.text.is_empty() && !on {
                let hint = p.fit(hint, room - 8.0);
                p.text(&hint, left + 4.0, y + top + 4.0, paint::FAINT);
            } else {
                field.draw(p, [left + 4.0, y + top + 4.0], room - 8.0, paint::WHITE, on, now);
            }
        };
        field(p, 18.0, &e.command, e.typing == Some(false), "/warp hub", Edit::Command);
        field(p, 76.0, &e.search, e.typing == Some(true), &world.say("hql.search"), Edit::Search);

        for look in 0..LOOKS {
            let rect = [left + look as f32 * 20.0, y + 38.0, 18.0, 18.0];
            if self.all[n].look == look {
                p.fill([rect[0] - 1.0, rect[1] - 1.0, 20.0, 20.0], paint::ORANGE);
            }
            p.fill(rect, paint::WINDOW | 0xFF00_0000);
            plate(p, look, rect);
            p.zone(rect, Action::Edit(Edit::Look(look)));
        }
        p.button([left + 104.0, y + 38.0, room - 104.0, 18.0], &say("big"), self.all[n].big, Action::Edit(Edit::Big));
        let half = ((room - 3.0) / 2.0).floor();
        p.button([left, y + 59.0, half, 14.0], &say("items"), !e.heads, Action::Edit(Edit::Heads(false)));
        p.button([left + half + 3.0, y + 59.0, half, 14.0], &say("heads"), e.heads, Action::Edit(Edit::Heads(true)));

        let asked = (e.search.text.trim().to_lowercase(), e.heads);
        if e.asked.as_ref() != Some(&asked) {
            e.found = search(data, &asked.0, asked.1);
            (e.asked, e.above) = (Some(asked), 0);
        }
        let rows = e.found.len().div_ceil(ACROSS);
        e.above = e.above.min(rows.saturating_sub(ROWS));
        for (i, &icon) in e.found.iter().skip(e.above * ACROSS).take(ACROSS * ROWS).enumerate() {
            let rect = [left + (i % ACROSS) as f32 * 19.0, y + 94.0 + (i / ACROSS) as f32 * 18.0, 18.0, 17.0];
            let name = name(data, icon);
            p.framed(rect, if name == self.all[n].icon || p.hover(rect) { paint::ORANGE } else { paint::EDGE }, paint::WELL);
            if let Some(stack) = stack(&mut self.stacks, world, data, &name) {
                p.draw.item_stack(stack, [rect[0] + 1.0, rect[1] + 0.5], 16.0);
            }
            p.zone(rect, Action::Edit(Edit::Icon(icon)));
        }
        if e.found.is_empty() {
            p.centred(&world.say("hql.nothing"), [left, y + 110.0, room, 16.0], paint::FAINT);
        }
        if rows > ROWS {
            let tall = (53.0 * ROWS as f32 / rows as f32).max(6.0).round();
            let down = ((53.0 - tall) * e.above as f32 / (rows - ROWS) as f32).round();
            p.fill([x + w - 6.0, y + 94.0, 2.0, 53.0], 0x60FF_FFFF);
            p.fill([x + w - 6.0, y + 94.0 + down, 2.0, tall], paint::ORANGE);
        }
        p.button([left, y + 149.0, half, 14.0], &say("delete"), false, Action::Edit(Edit::Delete));
        p.button([left + half + 3.0, y + 149.0, half, 14.0], &say("done"), false, Action::Edit(Edit::Done));
    }

    /// What the pointer is on, in words.
    pub fn tip(&self, world: &dyn World, data: &Data, edit: Edit) -> Option<String> {
        match edit {
            Edit::Icon(Icon::Goods(i)) => Some(data.item(i).name.to_owned()),
            Edit::Icon(Icon::Head(n)) => Some(HEADS[n].0.to_owned()),
            Edit::Pick(n) if self.editor.as_ref().is_some_and(|e| e.dragged.is_none_or(|d| !d.2)) => {
                self.command(n).filter(|c| !c.is_empty()).map(|c| format!("§6/{c}"))
            }
            Edit::Paste => Some(world.say("hql.buttons.paste.hint")),
            Edit::Copy => Some(world.say("hql.buttons.copy.hint")),
            _ => None,
        }
    }

    fn choose(&mut self, e: &mut Editor, n: usize) {
        e.chosen = Some(n);
        e.typing = None;
        e.command.set(self.all[n].command.clone());
    }
    fn replace(&mut self, e: &mut Editor, new: Vec<Tile>) {
        e.before = Some(std::mem::replace(&mut self.all, new));
        self.changed = true;
    }

    /// A press in the editor, on `edit` if on anything; gives what to tell the player.
    pub fn press(&mut self, world: &dyn World, data: &Data, edit: Option<Edit>, mouse: [f32; 2], right: bool) -> Option<&'static str> {
        let mut e = self.editor.take()?;
        let (mut said, mut open) = (None, true);
        e.typing = None;
        e.dragged = None;
        match (edit, e.chosen) {
            (Some(Edit::Pick(n)), _) if right => {
                e.before = Some(self.all.clone());
                self.all.remove(n);
                (e.chosen, self.changed) = (None, true);
            }
            (Some(Edit::Pick(n)), _) => {
                self.choose(&mut e, n);
                e.dragged = Some((n, mouse, false));
            }
            (None, _) if !right => {
                // Those left without a command go first, so they don't pile up.
                self.prune();
                e.chosen = None;
                let new = spot(mouse, e.window, false, world.shift());
                if self.all.len() < MOST && self.fits(None, new, false, e.window, e.screen) {
                    self.all.push(Tile { spot: new, ..Tile::default() });
                    self.choose(&mut e, self.all.len() - 1);
                    e.typing = Some(false);
                }
            }
            (Some(Edit::Shut), _) => open = false,
            (Some(Edit::Done), _) => {
                e.chosen = None;
                self.prune();
            }
            (Some(Edit::Delete), Some(n)) => {
                e.before = Some(self.all.clone());
                self.all.remove(n);
                (e.chosen, self.changed) = (None, true);
            }
            (Some(Edit::Look(look)), Some(n)) => (self.all[n].look, self.changed) = (look, true),
            (Some(Edit::Big), Some(n)) => {
                let big = !self.all[n].big;
                let mut to = self.all[n].spot;
                // It grows away from the window.
                let more = if big { -20 } else { 20 };
                to.x += if to.x < 0 && !to.right { more } else { 0 };
                to.y += if to.y < 0 && !to.bottom { more } else { 0 };
                if self.fits(Some(n), to, big, e.window, e.screen) {
                    (self.all[n].big, self.all[n].spot, self.changed) = (big, to, true);
                } else {
                    said = Some("hql.buttons.no_room");
                }
            }
            (Some(Edit::Heads(heads)), _) => e.heads = heads,
            (Some(Edit::Command), _) => {
                e.typing = Some(false);
                if right {
                    e.command.set(String::new());
                    self.typed_command(&e);
                }
                e.command.to_end();
            }
            (Some(Edit::Search), _) => {
                e.typing = Some(true);
                if right {
                    e.search.set(String::new());
                }
                e.search.to_end();
            }
            (Some(Edit::Icon(icon)), Some(n)) => (self.all[n].icon, self.changed) = (name(data, icon), true),
            (Some(Edit::Simple), _) => self.replace(&mut e, preset(SIMPLE)),
            (Some(Edit::Warps), _) => self.replace(&mut e, preset(WARPS)),
            (Some(Edit::Clear), _) => self.replace(&mut e, Vec::new()),
            (Some(Edit::Undo), _) => {
                if let Some(before) = e.before.take() {
                    self.replace(&mut e, before);
                }
            }
            (Some(Edit::Paste), _) => match world.paste().as_deref().and_then(read).filter(|new| !new.is_empty()) {
                Some(new) => self.replace(&mut e, moved_out(new)),
                None => said = Some("hql.buttons.not_a_set"),
            },
            (Some(Edit::Copy), _) => {
                said = Some(if world.copy(&shared(&self.all)) { "hql.buttons.copied" } else { "hql.buttons.not_copied" });
            }
            (Some(Edit::Everywhere(on)), _) => world.set("buttons_everywhere", if on { "true" } else { "false" }),
            _ => {}
        }
        if open {
            self.editor = Some(e);
        } else {
            self.leave();
        }
        self.save(world);
        said
    }
    /// The mouse's button is let go.
    pub fn release(&mut self, world: &dyn World) {
        if let Some(e) = &mut self.editor {
            e.dragged = None;
            self.save(world);
        }
    }

    fn typed_command(&mut self, e: &Editor) {
        if let Some(button) = e.chosen.and_then(|n| self.all.get_mut(n)) {
            button.command = bare(&e.command.text).to_owned();
            self.changed = true;
        }
    }
    pub fn typed(&mut self, world: &dyn World, c: char) {
        let Some(mut e) = self.editor.take() else { return };
        let mut bytes = [0; 4];
        match e.typing {
            Some(true) => e.search.insert(c.encode_utf8(&mut bytes), 60),
            Some(false) => {
                e.command.insert(c.encode_utf8(&mut bytes), 200);
                self.typed_command(&e);
            }
            None => {}
        }
        self.editor = Some(e);
        self.save(world);
    }
    pub fn key(&mut self, world: &dyn World, key: &str, control: bool, paste: impl FnOnce() -> Option<String>) {
        let Some(mut e) = self.editor.take() else { return };
        let mut open = true;
        match (e.typing, key) {
            (Some(_), "enter" | "keypad.enter" | "tab" | "escape") => e.typing = None,
            (Some(true), _) => {
                e.search.edit(key, control, paste, 60);
            }
            (Some(false), _) => {
                if e.command.edit(key, control, paste, 200) {
                    self.typed_command(&e);
                }
            }
            (None, "delete") if e.chosen.is_some() => {
                e.before = Some(self.all.clone());
                self.all.remove(e.chosen.take().expect("just looked"));
                self.changed = true;
            }
            (None, "escape" | "e") if e.chosen.is_some() => {
                e.chosen = None;
                self.prune();
            }
            (None, "escape" | "e") => open = false,
            _ => {}
        }
        e.dragged = None;
        if open {
            self.editor = Some(e);
        } else {
            self.leave();
        }
        self.save(world);
    }
    pub fn wheel(&mut self, up: f32) {
        if let Some(e) = &mut self.editor {
            let last = e.found.len().div_ceil(ACROSS).saturating_sub(ROWS);
            e.above = if up > 0.0 { e.above.saturating_sub(1) } else { (e.above + 1).min(last) };
        }
    }
}

pub fn name(data: &Data, icon: Icon) -> String {
    match icon {
        Icon::Goods(i) => data.item(i).id.to_owned(),
        Icon::Head(n) => format!("skull:{}", HEADS[n].1),
    }
}
pub fn search(data: &Data, query: &str, heads: bool) -> Vec<Icon> {
    if heads {
        let fits = |name: &str| query.split_whitespace().all(|word| name.to_lowercase().contains(word));
        return (0..HEADS.len()).filter(|&n| fits(HEADS[n].0)).map(Icon::Head).collect();
    }
    let first: Vec<u32> = if query.is_empty() { USUAL.iter().filter_map(|id| data.find(id)).collect() } else { Vec::new() };
    let rest = data.search(query, None, false).into_iter().filter(|i| !first.contains(i));
    first.iter().copied().chain(rest).map(Icon::Goods).collect()
}
pub fn stack<'a>(stacks: &'a mut HashMap<String, Option<ItemStack>>, world: &dyn World, data: &Data, icon: &str) -> Option<&'a ItemStack> {
    if !stacks.contains_key(icon) {
        let made = icon_snbt(data, icon).and_then(|snbt| world.stack(&drawable(&snbt, |model| world.has_model(model))));
        stacks.insert(icon.to_owned(), made);
    }
    stacks.get(icon)?.as_ref()
}
/// A button's background.
fn plate(p: &mut Painter<'_, Action>, look: usize, rect: Rect) {
    let [x, y, w, h] = rect;
    match look {
        0 => p.framed(rect, paint::EDGE, paint::RAISED),
        // As a slot of the game.
        1 => {
            p.fill(rect, 0xFF37_3737);
            p.fill([x + 1.0, y + 1.0, w - 1.0, h - 1.0], 0xFFFF_FFFF);
            p.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xFF8B_8B8B);
        }
        2 => p.framed(rect, 0xFF00_0000, 0xC010_1010),
        3 => p.framed(rect, paint::ORANGE, paint::WELL),
        _ => {}
    }
}

/// What a set needs of the tables, for the tests.
#[cfg(test)]
pub fn presets() -> [Vec<Tile>; 2] {
    [preset(SIMPLE), preset(WARPS)]
}
