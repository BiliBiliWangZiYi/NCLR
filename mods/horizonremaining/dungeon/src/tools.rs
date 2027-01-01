//! What helps the hands: the wand, the boots, the insertion, the wardrobe's keys, the arrows, and
//! the price of an auction. After NoammAddons' GyroHelper, SpringBoots, TacTimer,
//! WardrobeKeybinds, LoadoutKeybinds, AutoSprint, ArrowHitSound and AuctionPriceInput.

use crate::cfg::{Cat, Feature, argb, checks, choice, color, feature, head, is, key, keyed, num, on, pick, slide, ticked, toggle};
use crate::clear::{MODES, SOUNDS, ring};
use crate::hud::{Element, element};
use crate::item;
use crate::mapdraw::share;
use crate::mark::{Marks, Style};
use crate::pen::{Pen, WHITE};
use crate::rooms::{Block, Blocks, Point};
use crate::text::{cut, long, plain};
use crate::world::{Ground, What, World, block_of, look};
use mod_api::{ClientHost, ClipBlock, ClipFluid, EditorOverlayView, Identifier, ItemStack, MenuClick, MouseButton, ServerboundPlayPacket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const WARDROBE: [&str; 9] = ["wardrobe.1", "wardrobe.2", "wardrobe.3", "wardrobe.4", "wardrobe.5", "wardrobe.6", "wardrobe.7", "wardrobe.8", "wardrobe.9"];
const LOADOUT: [&str; 12] = ["loadout.1", "loadout.2", "loadout.3", "loadout.4", "loadout.5", "loadout.6", "loadout.7", "loadout.8", "loadout.9", "loadout.10", "loadout.11", "loadout.12"];
pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Misc,
        "gyro",
        "Gyro Helper",
        ["Where the Gyrokinetic Wand you hold would pull to, and from how far.", "Où la Gyrokinetic Wand que vous tenez attirerait, et de quelle distance."],
        &[
            toggle("gyro.box", "Draw Box", true),
            toggle("gyro.ring", "Draw Sucking Range", true),
            slide("gyro.width", "Ring Width", 2.0, 1.0, 10.0, 1.0, "").on("gyro.ring"),
            color("gyro.fill", "Box Color", 0x4C63_B0D9, true).on("gyro.box"),
            color("gyro.color", "Ring Color", 0xFF63_B0D9, true).on("gyro.ring"),
        ],
    ),
    feature(
        Cat::Misc,
        "spring",
        "Spring Boots",
        ["How high the Spring Boots will throw you.", "À quelle hauteur les Spring Boots vous enverront."],
        &[
            toggle("spring.hud", "Show in HUD", true),
            pick("spring.how", "Draw Mode", 0, &["Percentage", "Blocks"]).on("spring.hud"),
            toggle("spring.box", "Draw Box", true),
            pick("spring.mode", "Render Mode", 0, MODES).on("spring.box"),
            color("spring.color", "Box Color", 0xFF00_FF00, false).on("spring.box"),
        ],
    ),
    feature(
        Cat::Misc,
        "tac",
        "Tac Timer",
        ["The three seconds of the Tactical Insertion.", "Les trois secondes de la Tactical Insertion."],
        &[
            toggle("tac.up", "Reverse Timer", false).tip("Counts up.", "Compte dans l'autre sens."),
            toggle("tac.prefix", "Tac Prefix", true),
            toggle("tac.suffix", "Timer Suffix", false),
            toggle("tac.mark", "Start Waypoint", false).tip("Marks the block you will come back to.", "Marque le bloc où vous reviendrez."),
            pick("tac.mode", "Mode", 2, MODES).on("tac.mark"),
            color("tac.color", "Color", 0x3263_B0D9, true).on("tac.mark"),
        ],
    ),
    feature(
        Cat::Misc,
        "wardrobe",
        "Wardrobe Keybinds",
        ["A key for each set of the wardrobe, once its menu is open.", "Une touche pour chaque tenue de la garde-robe, une fois son menu ouvert."],
        &[
            toggle("wardrobe.keep", "Prevent Unequip", false).tip("The key of the set you wear does nothing.", "La touche de la tenue portée ne fait rien."),
            toggle("wardrobe.hotbar", "Use Hotbar Binds", false),
            key("wardrobe.1", "Wardrobe Slot 1", "key.keyboard.1").off("wardrobe.hotbar"),
            key("wardrobe.2", "Wardrobe Slot 2", "key.keyboard.2").off("wardrobe.hotbar"),
            key("wardrobe.3", "Wardrobe Slot 3", "key.keyboard.3").off("wardrobe.hotbar"),
            key("wardrobe.4", "Wardrobe Slot 4", "key.keyboard.4").off("wardrobe.hotbar"),
            key("wardrobe.5", "Wardrobe Slot 5", "key.keyboard.5").off("wardrobe.hotbar"),
            key("wardrobe.6", "Wardrobe Slot 6", "key.keyboard.6").off("wardrobe.hotbar"),
            key("wardrobe.7", "Wardrobe Slot 7", "key.keyboard.7").off("wardrobe.hotbar"),
            key("wardrobe.8", "Wardrobe Slot 8", "key.keyboard.8").off("wardrobe.hotbar"),
            key("wardrobe.9", "Wardrobe Slot 9", "key.keyboard.9").off("wardrobe.hotbar"),
        ],
    ),
    feature(
        Cat::Misc,
        "loadout",
        "Loadout Keybinds",
        ["A key for each loadout, once their menu is open.", "Une touche pour chaque loadout, une fois leur menu ouvert."],
        &[
            toggle("loadout.barrier", "Block Barrier Click", false).tip("Refuses the click that closes the menu.", "Refuse le clic qui ferme le menu."),
            toggle("loadout.hotbar", "Use Hotbar Binds", false),
            key("loadout.1", "Loadout Slot 1", "key.keyboard.1").off("loadout.hotbar"),
            key("loadout.2", "Loadout Slot 2", "key.keyboard.2").off("loadout.hotbar"),
            key("loadout.3", "Loadout Slot 3", "key.keyboard.3").off("loadout.hotbar"),
            key("loadout.4", "Loadout Slot 4", "key.keyboard.4").off("loadout.hotbar"),
            key("loadout.5", "Loadout Slot 5", "key.keyboard.5").off("loadout.hotbar"),
            key("loadout.6", "Loadout Slot 6", "key.keyboard.6").off("loadout.hotbar"),
            key("loadout.7", "Loadout Slot 7", "key.keyboard.7").off("loadout.hotbar"),
            key("loadout.8", "Loadout Slot 8", "key.keyboard.8").off("loadout.hotbar"),
            key("loadout.9", "Loadout Slot 9", "key.keyboard.9").off("loadout.hotbar"),
            key("loadout.10", "Loadout Slot 10", "key.keyboard.0").off("loadout.hotbar"),
            key("loadout.11", "Loadout Slot 11", "key.keyboard.minus").off("loadout.hotbar"),
            key("loadout.12", "Loadout Slot 12", "key.keyboard.equal").off("loadout.hotbar"),
        ],
    ),
    feature(Cat::Misc, "sprint", "Auto Sprint", ["Sprints for you.", "Court pour vous."], &[toggle("sprint.water", "Disable In Water", false)]),
    feature(
        Cat::Misc,
        "hit",
        "Arrow Hit Sound",
        ["Another sound for the arrows that hit.", "Un autre son pour les flèches qui touchent."],
        &[pick("hit.sound", "Sound", 1, &SOUNDS), slide("hit.volume", "Volume", 1.0, 0.0, 2.0, 0.1, ""), slide("hit.pitch", "Pitch", 1.0, 0.0, 2.0, 0.1, "")],
    ),
    feature(
        Cat::Misc,
        "price",
        "Auction Price Input",
        ["Writes the price of an auction in a field rather than on a sign: 10m, 5k. Enter confirms.", "Écrit le prix d'une enchère dans un champ plutôt que sur un panneau : 10m, 5k. Entrée confirme."],
        &[
            head("Input"),
            pick("price.mode", "Default mode", 0, &["Normal", "Undercut"]).tip("Undercut: what you write is taken off the lowest price.", "Undercut : ce que vous écrivez est retiré du prix le plus bas."),
            checks("price.keep", "Remember Input", &[("Text", false), ("Mode", false)]),
        ],
    ),
];

/// The heights of the boots, by the notes heard.
const HEIGHTS: [f32; 45] = [
    0.0, 3.0, 6.5, 9.0, 11.5, 13.5, 16.0, 18.0, 19.0, 20.5, 22.5, 25.0, 26.5, 28.0, 29.0, 30.0, 31.0, 33.0, 34.0, 35.5, 37.0, 38.0, 39.5, 40.0, 41.0, 42.5, 43.5, 44.0, 45.0, 46.0, 47.0, 48.0, 49.0, 50.0, 51.0, 52.0, 53.0, 54.0, 55.0, 56.0, 57.0,
    58.0, 59.0, 60.0, 61.0,
];
const NOTES: [f32; 7] = [0.825_396_84, 0.888_888_9, 0.936_507_94, 1.047_619_1, 1.174_603_2, 1.317_460_3, 1.777_777_8];
#[derive(Default)]
pub struct Tools {
    /// The notes of the boots, the low ones and the others.
    low: usize,
    high: usize,
    /// The ticks left of the insertion, and where it started.
    tac: u64,
    start: Option<Block>,
    used: u64,
    gyro: Option<Block>,
    pub click: Option<usize>,
    clicked: u64,
    /// The item whose price is asked for.
    selling: Option<ItemStack>,
    lowest: f64,
    typed: String,
    under: Option<bool>,
    pricing: bool,
    /// What the sign is to say.
    owed: Option<String>,
}
/// Whether the sprint key is held down by us.
static SPRINTS: AtomicBool = AtomicBool::new(false);
static HIT: AtomicBool = AtomicBool::new(false);
/// A sound of the game's: whether ours takes its place.
pub fn hit(sound: &str) -> bool {
    let hit = sound.trim_start_matches("minecraft:") == "entity.arrow.hit_player" && on("hit");
    if hit {
        HIT.store(true, Relaxed);
    }
    hit
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0005
}
impl Tools {
    fn height(&self) -> f32 {
        HEIGHTS[(self.low + self.high).min(HEIGHTS.len() - 1)]
    }
    fn note(&mut self, name: &str, pitch: f32, ready: bool) {
        match name {
            "block.note_block.pling" if ready => {
                if near(pitch, 0.698_412_7) {
                    self.low = (self.low + 1).min(2);
                } else if NOTES.iter().any(|n| near(*n, pitch)) {
                    self.high += 1;
                }
            }
            "entity.firework_rocket.launch" if near(pitch, 0.095_238_1) || near(pitch, 1.698_412_7) => (self.low, self.high) = (0, 0),
            _ => {}
        }
    }
}
pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Tick => tick(w, host),
        What::Beat => w.all.tools.beat(),
        What::Sound { name, pitch, .. } => {
            if on("spring") {
                let ready = w.worn[3] == "SPRING_BOOTS" && crouches(host);
                w.all.tools.note(name, *pitch, ready);
            }
            if on("tac") && name == "item.flintandsteel.use" && near(*pitch, 0.746_031_76) && w.now.saturating_sub(w.all.tools.used) < 500 {
                w.all.tools.tac = 60;
                w.all.tools.start = Some(block_of(w.feet));
            }
        }
        What::Left => {
            let old = std::mem::take(&mut w.all.tools);
            w.all.tools = Tools { typed: old.typed, under: old.under, ..Tools::default() };
        }
        _ => {}
    }
}
impl Tools {
    fn beat(&mut self) {
        self.tac = self.tac.saturating_sub(1);
        if self.tac == 0 {
            self.start = None;
        }
    }
}
fn crouches(host: &dyn ClientHost) -> bool {
    host.local_player().is_some_and(|p| p.entity().is_crouching(host) == Some(true))
}
fn tick(w: &mut World, host: &dyn ClientHost) {
    if HIT.swap(false, Relaxed) {
        ring(&mut w.out, ["hit.sound", "hit.volume", "hit.pitch"]);
    }
    // The server's ticks are only counted in a dungeon.
    if !w.dungeon && w.all.tools.tac > 0 {
        w.all.tools.beat();
    }
    if w.all.tools.low + w.all.tools.high > 0 && !(crouches(host) && host.local_is_on_ground()) {
        (w.all.tools.low, w.all.tools.high) = (0, 0);
    }
    w.all.tools.gyro = if on("gyro") && w.held == "GYROKINETIC_WAND" { aimed(w, host) } else { None };
    if on("price") && w.ticks % 5 == 0 && matches!(w.menu.trim(), "Create BIN Auction" | "Create Auction") {
        let stack = crate::world::slot(host, 13).filter(|s| !item::id(s).is_empty());
        w.all.tools.lowest = stack.as_ref().map_or(0.0, |s| crate::chests::lowest(&item::id(s)));
        w.all.tools.selling = stack;
    }
}
/// The block the wand would pull to, when there is room over it.
pub fn aimed(w: &World, host: &dyn ClientHost) -> Option<Block> {
    let ground = Ground::of(host)?;
    let look = look(w.turn);
    let to: Point = std::array::from_fn(|n| w.eye[n] + look[n] * 25.0);
    let hit = ground.level.clip(host, w.eye, to, ClipBlock::Collider, ClipFluid::None)?;
    if hit.miss {
        return None;
    }
    // Just past the face that was hit.
    let at = block_of(std::array::from_fn(|n| hit.location[n] + look[n] * 0.001));
    let over = ground.name([at[0], at[1] + 1, at[2]])?;
    let room = crate::rooms::is_air(over) || over.ends_with("carpet") || ["grass", "fern", "flower", "torch", "vine", "button", "rail"].iter().any(|n| over.contains(n)) && over != "grass_block";
    room.then_some(at)
}
/// An item is used in the hand.
pub fn uses(w: &mut World) {
    if w.held == "TACTICAL_INSERTION" {
        w.all.tools.used = w.now;
    }
}
/// Holds the sprint key, or lets it go: nothing when it is as it should be.
pub fn sprints(host: &dyn ClientHost) -> Option<bool> {
    let wants = on("sprint")
        && !(is("sprint.water") && host.local_player().is_some_and(|p| p.entity().is_in_water(host) == Some(true)));
    if wants {
        SPRINTS.store(true, Relaxed);
        return Some(true);
    }
    SPRINTS.swap(false, Relaxed).then_some(false)
}

/// The slots of the sets of a menu, by its title: whether it is the wardrobe, too.
fn sets(title: &str) -> Option<(bool, &'static [usize])> {
    const SETS: [usize; 9] = [36, 37, 38, 39, 40, 41, 42, 43, 44];
    const LOADS: [usize; 12] = [14, 15, 16, 23, 24, 25, 32, 33, 34, 41, 42, 43];
    let (page, name) = title.trim().strip_prefix('(')?.split_once(") ")?;
    if !page.split('/').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    match name {
        "Armor Sets" if on("wardrobe") => Some((true, &SETS)),
        "Loadouts" if on("loadout") => Some((false, &LOADS)),
        _ => None,
    }
}
/// A key or a button pressed in a menu: whether it is ours.
pub fn pressed(w: &mut World, host: &dyn ClientHost, name: &str) -> bool {
    let Some((armour, slots)) = sets(&w.menu) else { return false };
    if matches!(name, "key.keyboard.escape" | "key.mouse.left" | "key.mouse.right") || w.now.saturating_sub(w.all.tools.clicked) < 300 {
        return false;
    }
    let n = if is(if armour { "wardrobe.hotbar" } else { "loadout.hotbar" }) {
        host.all_keybinds().iter().find(|k| k.owner.is_empty() && k.key == name && k.id.starts_with("key.hotbar.")).and_then(|k| k.id.rsplit('.').next()?.parse::<usize>().ok()).map(|n| n - 1)
    } else {
        let keys: &[&str] = if armour { &WARDROBE } else { &LOADOUT };
        keys.iter().position(|k| keyed(k, name))
    };
    let Some(slot) = n.and_then(|n| slots.get(n)).copied() else { return false };
    let Some(stack) = crate::world::slot(host, slot) else { return false };
    let good = if armour {
        !(is("wardrobe.keep") && item::plain_id(host, &stack) == "lime_dye")
    } else {
        item::lines(host, &stack).iter().any(|l| plain(l).contains("Left-click to equip!"))
    };
    if good {
        w.all.tools.clicked = w.now;
        w.all.tools.click = Some(slot);
    }
    true
}
/// Whether a click on `slot` of the open menu is refused.
pub fn refuses(w: &World, slot: usize) -> bool {
    slot == 49 && is("loadout.barrier") && sets(&w.menu).is_some_and(|s| !s.0)
}
/// Gives the click a key asked for, before the next frame.
pub fn frame(host: &mut dyn ClientHost) {
    let Some((click, owed)) = crate::world::free().map(|mut w| (w.all.tools.click.take(), w.all.tools.owed.take())) else { return };
    if let Some(slot) = click && let Some(menu) = host.screen_menu() {
        menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left }]);
    }
    if let Some(price) = owed {
        write_sign(host, &price);
    }
}

// The price of an auction.
/// "10m" as 10000000.
fn coins(said: &str) -> Option<f64> {
    let said = said.trim().replace(',', ".").to_lowercase();
    let (n, times) = match said.chars().last()? {
        'k' => (&said[..said.len() - 1], 1e3),
        'm' => (&said[..said.len() - 1], 1e6),
        'b' => (&said[..said.len() - 1], 1e9),
        _ => (said.as_str(), 1.0),
    };
    let good = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    good.then(|| n.parse::<f64>().ok()).flatten().map(|n| (n * times).round())
}
impl Tools {
    fn undercuts(&self) -> bool {
        self.under.unwrap_or(choice("price.mode") == 1)
    }
    fn price(&self) -> Option<f64> {
        let n = coins(&self.typed)?;
        Some(if self.undercuts() { (self.lowest - n).max(0.0) } else { n })
    }
}
/// Whether the open screen is the sign an auction's price goes on, which our field covers.
pub fn prices(w: &mut World, host: &dyn ClientHost, screen: &str) -> bool {
    if !screen.ends_with("sign_edit") || !on("price") {
        w.all.tools.pricing = false;
        return false;
    }
    if !w.all.tools.pricing && w.all.tools.selling.is_some() {
        let asks = matches!(host.editor_overlay(), Some(EditorOverlayView::Sign { lines, .. }) if lines.get(2).is_some_and(|l| l.trim() == "Your auction") && lines.get(3).is_some_and(|l| l.trim() == "starting bid"));
        if asks {
            let tools = &mut w.all.tools;
            tools.pricing = true;
            if !ticked("price.keep", 0) {
                tools.typed.clear();
            }
            if !ticked("price.keep", 1) {
                tools.under = None;
            }
        }
    }
    w.all.tools.pricing
}
const FIELD: [f32; 2] = [200.0, 22.0];
/// The two buttons under the field.
fn buttons([w, h]: [f32; 2]) -> [[f32; 4]; 2] {
    let (x, y) = ((w / 2.0 - 100.0).floor(), (h / 2.0).floor());
    [[x, y + 10.0, 200.0, 20.0], [x, y + 35.0, 200.0, 20.0]]
}
pub fn draw_price(pen: &mut Pen, w: &World) {
    let tools = &w.all.tools;
    let [wide, tall] = pen.size();
    let (x, y) = ((wide / 2.0).floor(), (tall / 2.0).floor());
    pen.rect([0.0, 0.0, wide, tall], 0x9000_0000);
    if let Some(stack) = &tools.selling {
        pen.item(stack, [x - 8.0, y - 75.0], 16.0);
    }
    const ORANGE: u32 = 0xFFFF_C800;
    pen.middle(if tools.undercuts() { "Undercut Mode" } else { "Set Auction Price" }, [x, y - 55.0], ORANGE, 1.0);
    pen.middle(&format!("Lowest BIN: {} Coins", long(tools.lowest)), [x, y - 45.0], ORANGE, 1.0);
    let said = match tools.price() {
        Some(n) => format!("§aValue: §e{} Coins", long(n)),
        None if tools.typed.is_empty() => "§7Enter a value (e.g. 10m, 5k)".into(),
        None => "§cInvalid format".into(),
    };
    pen.middle(&said, [x, y - 35.0], WHITE, 1.0);
    let field = [x - 100.0, y - 20.0, FIELD[0], FIELD[1]];
    pen.round(field, 4.0, 0xFF16_1616);
    pen.border(field, crate::pen::accent(), 1.0);
    let end = pen.text(&tools.typed, [field[0] + 6.0, field[1] + 7.0], WHITE);
    if pen.now / 500 % 2 == 0 {
        pen.rect([1.0 + end, field[1] + 5.0, 1.0, 12.0], WHITE);
    }
    let names = ["Done".to_owned(), format!("Mode: {}", if tools.undercuts() { "Undercut" } else { "Normal" })];
    for (rect, name) in buttons([wide, tall]).into_iter().zip(names) {
        let over = pen.over(rect);
        pen.round(rect, 4.0, if over { 0xFF30_3030 } else { 0xFF20_2020 });
        pen.middle(&name, [x, rect[1] + 6.0], WHITE, 1.0);
    }
}
pub fn price_key(w: &mut World, key: &str) {
    match key {
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => finish(w),
        "key.keyboard.backspace" => drop(w.all.tools.typed.pop()),
        "key.keyboard.tab" => flip(w),
        _ => {}
    }
}
fn flip(w: &mut World) {
    let now = w.all.tools.undercuts();
    w.all.tools.under = Some(!now);
}
fn finish(w: &mut World) {
    if let Some(price) = w.all.tools.price() {
        w.all.tools.owed = Some(format!("{price:.0}"));
    }
}
pub fn price_typed(w: &mut World, c: char) {
    if w.all.tools.typed.len() < 32 && (c.is_ascii_alphanumeric() || ".,".contains(c)) {
        w.all.tools.typed.push(c);
    }
}
pub fn price_press(w: &mut World, mouse: [f32; 2], size: [f32; 2]) {
    let [done, mode] = buttons(size);
    if crate::pen::inside(done, mouse) {
        finish(w);
    } else if crate::pen::inside(mode, mouse) {
        flip(w);
    }
}
/// Writes the price on the sign as the game would, and closes it.
fn write_sign(host: &mut dyn ClientHost, price: &str) {
    let Some(EditorOverlayView::Sign { pos, front, lines, .. }) = host.editor_overlay() else { return };
    let Ok(id) = Identifier::parse("minecraft:sign_update") else { return };
    let body = sign([pos.x, pos.y, pos.z], [price, &lines[1], &lines[2], &lines[3]], front);
    if host.send_packet(ServerboundPlayPacket::new(id, body)).is_ok() {
        // The game writes the sign as it closes, with nothing on it: once is enough.
        SWALLOWS.store(true, Relaxed);
        host.close_screen();
        SWALLOWS.store(false, Relaxed);
    }
}
static SWALLOWS: AtomicBool = AtomicBool::new(false);
/// Whether the sign the game is about to write is the one we wrote already.
pub fn swallows() -> bool {
    SWALLOWS.load(Relaxed)
}
/// A place, four lines, and the side.
fn sign([x, y, z]: Block, lines: [&str; 4], front: bool) -> Vec<u8> {
    let at = (i64::from(x) & 0x3FF_FFFF) << 38 | (i64::from(z) & 0x3FF_FFFF) << 12 | i64::from(y) & 0xFFF;
    let mut body = at.to_be_bytes().to_vec();
    for line in lines {
        // Never as long as to need a second byte.
        let line = &line.as_bytes()[..line.len().min(127)];
        body.push(line.len() as u8);
        body.extend(line);
    }
    body.push(u8::from(front));
    body
}

pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    let tools = &w.all.tools;
    if let Some(at) = tools.gyro {
        let [x, y, z] = at.map(f64::from);
        if is("gyro.box") {
            marks.block(at, argb("gyro.fill"), Style::BOTH);
        }
        if is("gyro.ring") {
            marks.ring([x + 0.5, y + 1.05, z + 0.5], 10.0, argb("gyro.color"), num("gyro.width") as f32);
        }
    }
    let height = tools.height();
    if height > 0.0 && on("spring") && is("spring.box") {
        // Where the player is in this frame, between two ticks.
        let feet = host.local_player().and_then(|p| p.entity().position(host)).unwrap_or(w.feet);
        let y = feet[1] + f64::from(height);
        let mode = choice("spring.mode");
        let tint = argb("spring.color");
        marks.bounds([feet[0] - 0.5, y, feet[2] - 0.5], [feet[0] + 0.5, y + 1.0, feet[2] + 0.5], tint & 0xFF_FFFF | 0x3200_0000, Style { mode: mode as _, width: 2.0 });
    }
    if let Some(at) = tools.start.filter(|_| on("tac") && is("tac.mark")) {
        let low = at.map(f64::from);
        marks.bounds(low, low.map(|n| n + 1.0), argb("tac.color"), Style { mode: choice("tac.mode") as _, width: 2.0 });
    }
}
pub const HUDS: &[Element] = &[
    element("spring", "Spring Boots HUD", [480.0, 300.0], || on("spring") && is("spring.hud"), |pen, w, sample| {
        let height = Some(w.all.tools.height()).filter(|h| *h > 0.0).or(sample.then_some(33.0))?;
        let last = HEIGHTS[HEIGHTS.len() - 1];
        let tint = share(f64::from(height), f64::from(last), false);
        let text = if choice("spring.how") == 0 { format!("Charge: {tint}{}%", cut(f64::from(height / last * 100.0), 1)) } else { format!("Blocks: {tint}{}", cut(f64::from(height), 1)) };
        Some(pen.centred(&[text]))
    })
    .centred(),
    element("tac", "Tac Timer", [480.0, 290.0], || on("tac"), |pen, w, sample| {
        let ticks = Some(w.all.tools.tac).filter(|t| *t > 0).or(sample.then_some(60))?;
        let shown = if is("tac.up") { 60 - ticks } else { ticks };
        let text = format!("{}{}{}{}", if is("tac.prefix") { "§5Tac: " } else { "" }, share(ticks as f64, 60.0, false), cut(shown as f64 / 20.0, 1), if is("tac.suffix") { "s" } else { "" });
        Some(pen.centred(&[text]))
    })
    .centred(),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn, picture};

    #[test]
    fn the_boots_climb_by_their_notes() {
        let mut tools = Tools::default();
        for pitch in [0.698_412_7, 0.698_412_7, 0.698_412_7, NOTES[0], NOTES[6]] {
            tools.note("block.note_block.pling", pitch, true);
        }
        assert_eq!(tools.height(), HEIGHTS[4]);
        tools.note("entity.firework_rocket.launch", 1.698_412_7, true);
        assert_eq!(tools.height(), 0.0);
        tools.high = 500;
        assert_eq!(tools.height(), 61.0);
    }
    #[test]
    fn the_menus_of_sets_are_known() {
        let _alone = alone();
        assert!(sets("(1/3) Armor Sets").is_none());
        crate::cfg::change().switch("wardrobe");
        crate::cfg::change().switch("loadout");
        assert!(sets("(1/3) Armor Sets").is_some_and(|s| s.0 && s.1[0] == 36));
        assert!(sets("(1/2) Loadouts").is_some_and(|s| !s.0 && s.1.len() == 12));
        assert!(sets("(a) Loadouts").is_none());
    }
    #[test]
    fn a_price_is_written() {
        let _alone = alone();
        assert_eq!((coins("10m"), coins("2,5k"), coins("12"), coins("m"), coins("1x")), (Some(1e7), Some(2500.0), Some(12.0), None, None));
        let mut w = World::default();
        w.all.tools.lowest = 5e6;
        "1k".chars().for_each(|c| price_typed(&mut w, c));
        price_press(&mut w, [480.0, 310.0], [960.0, 540.0]);
        assert!(w.all.tools.undercuts());
        let log = drawn([960.0, 540.0], &Fake::default(), |pen| draw_price(pen, &w));
        picture("price", &log);
        price_key(&mut w, "key.keyboard.enter");
        assert_eq!(w.all.tools.owed.as_deref(), Some("4999000"));
    }
}
