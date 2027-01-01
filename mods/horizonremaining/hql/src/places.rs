//! Where the player's items are besides the storage and the sacks: what each place held when it
//! was last open. A place is told by a name, which is its file's too: "vault", "chest_1_70_-5".

use crate::json::{Json, quoted};
use crate::ui::World;
use mod_api::ItemStack;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How long a change waits to be written, in milliseconds.
const WAIT: u64 = 3000;

pub const RIFT: &str = "The Rift";
pub const ISLAND: &str = "Private Island";

/// "(1/3) Accessory Bag" and "Rift Storage (1/2)": the title without its page, and the page.
pub fn paged(title: &str) -> (String, u32) {
    let title = title.trim();
    if let Some((from, to)) = title.find('(').and_then(|from| Some((from, from + title[from..].find(')')?)))
        && let Some((page, of)) = title[from + 1..to].split_once('/')
        && let (Ok(page), Ok(_)) = (page.trim().parse(), of.trim().parse::<u32>())
    {
        let rest = format!("{} {}", title[..from].trim(), title[to + 1..].trim());
        return (rest.trim().to_owned(), page);
    }
    (title.to_owned(), 1)
}
/// The place whose menu is titled `title`, `rift` when the player is there. The storage and the
/// sacks have their own ways, and a chest's title doesn't tell which it is.
pub fn titled(title: &str, rift: bool) -> Option<String> {
    let (title, page) = paged(title);
    if let Some(kind) = title.strip_prefix("Museum ➜ ") {
        let kind: String = kind.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        return Some(format!("museum_{}", kind.trim_matches('_')));
    }
    let own = match title.as_str() {
        "Rift Storage" => return Some(format!("rift_storage_{page}")),
        "Your Equipment and Stats" | "Stats & Equipment" => "equipment".to_owned(),
        "Personal Vault" => "vault".to_owned(),
        "Accessory Bag" => format!("accessories_{page}"),
        "Armor Sets" | "Wardrobe" => format!("wardrobe_{page}"),
        "Equipment Sets" => format!("sets_{page}"),
        _ => return None,
    };
    Some(if rift { format!("rift_{own}") } else { own })
}

/// The chest at `pos` whose block is written `state`, `minecraft:chest[facing=north,type=left]`:
/// its place, the same from both halves of a large one; and that of the other half.
pub fn chest(state: &str, pos: [i32; 3]) -> Option<(String, Option<String>)> {
    let (block, with) = state.split_once('[').unwrap_or((state, ""));
    if !block.ends_with("chest") || block.ends_with("ender_chest") {
        return None;
    }
    let of = |key: &str| with.trim_end_matches(']').split(',').find_map(|p| p.trim().strip_prefix(key)?.strip_prefix('='));
    let named = |[x, y, z]: [i32; 3]| format!("chest_{x}_{y}_{z}");
    // Its other half is on its right for the left one.
    let sides = [("north", [1, 0]), ("east", [0, 1]), ("south", [-1, 0]), ("west", [0, -1])];
    let right = sides.iter().find(|s| Some(s.0) == of("facing")).map(|s| s.1);
    let sign = match of("type") {
        Some("left") => 1,
        Some("right") => -1,
        _ => return Some((named(pos), None)),
    };
    let [dx, dz] = right?;
    let other = [pos[0] + sign * dx, pos[1], pos[2] + sign * dz];
    Some((named(pos.min(other)), Some(named(pos.max(other)))))
}
/// Which of the nine sets in the menu of armour or equipment sets, whose items are described in
/// `slots`, the player wears: the button under it says so. The others may speak of being equipped
/// too, "ready to be equipped": only the surest sign that any of the nine has counts.
pub fn worn_set(slots: &[Vec<String>]) -> Option<usize> {
    let signs: [fn(&str) -> bool; 3] = [
        |line| line.starts_with("slot ") && line.ends_with(": equipped"),
        |line| line.ends_with("lime_dye"),
        |line| line.contains("click to unequip"),
    ];
    signs.iter().find_map(|sign| {
        slots.iter().skip(36).take(9).position(|lines| lines.iter().any(|line| sign(crate::data::plain(line).trim().to_lowercase().as_str())))
    })
}
/// The four pieces of equipment the player wears, in the menu of the loadouts as in that of the
/// equipment.
pub const PIECES: [usize; 4] = [10, 19, 28, 37];
/// The page of the menu of the loadouts titled so: "(1/3) Loadouts".
pub fn loadouts(title: &str) -> Option<u32> {
    let (name, page) = paged(title);
    (name == "Loadouts").then_some(page)
}
/// The loadout "You equipped Loadout 5!" tells of.
pub fn swapped(said: &str) -> Option<u32> {
    said.trim().strip_prefix("You equipped Loadout ")?.strip_suffix('!')?.parse().ok()
}
/// Which loadout is worn, in the page `page` of their menu: twelve to a page, in three columns. The
/// others say how to equip or to make them. Outer: whether they are there at all.
pub fn worn_loadout(slots: &[Vec<String>], page: u32) -> Option<Option<u32>> {
    let icons: Vec<_> = (0..12).filter_map(|n| Some((n, slots.get(14 + n / 3 * 9 + n % 3).filter(|l| !l.is_empty())?))).collect();
    if icons.is_empty() {
        return None;
    }
    let other = |line: &String| {
        let line = crate::data::plain(line);
        line.contains("Left-click to equip!") || line.contains("You must customize this loadout") || line.trim_end().ends_with(" Locked") || line.ends_with("gray_dye") || line.ends_with("red_dye") || line.ends_with("_pane")
    };
    let worn: Vec<_> = icons.iter().filter(|i| i.1.len() > 1 && !i.1.iter().any(other)).collect();
    Some(if let [one] = worn[..] { Some(page.saturating_sub(1) * 12 + one.0 as u32 + 1) } else { None })
}
fn equipment(rift: bool) -> &'static str {
    if rift { "rift_equipment" } else { "equipment" }
}
fn loadout(n: u32, rift: bool) -> String {
    format!("{}loadout_{n}", if rift { "rift_" } else { "" })
}
/// Whether a place holds copies only, of what is worn with a loadout.
fn copies(place: &str) -> bool {
    place.trim_start_matches("rift_").starts_with("loadout_")
}
/// How long the menu may still show what was worn before, in milliseconds.
const LATE: u64 = 2000;
/// Where the chest of a place is.
pub fn position(place: &str) -> Option<[i32; 3]> {
    let mut parts = place.strip_prefix("chest_")?.split('_').map(|n| n.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// The tabs of the search, all of them first: a name and an icon.
pub const TABS: [(&str, &str); 7] = [
    ("hql.find.all", "minecraft:nether_star"),
    ("hql.find.own", "minecraft:leather_chestplate"),
    ("hql.find.storage", "minecraft:ender_chest"),
    ("hql.find.sacks", "minecraft:bundle"),
    ("hql.find.island", "minecraft:grass_block"),
    ("hql.find.museum", "minecraft:gold_block"),
    ("hql.find.rift", "minecraft:mycelium"),
];
pub const RIFT_TAB: usize = 6;
/// The tab a place is under.
pub fn tab(place: &str) -> usize {
    let starts = [("page_", 2), ("sack_", 3), ("chest_", 4), ("museum_", 5), ("rift_", RIFT_TAB)];
    starts.iter().find(|s| place.starts_with(s.0)).map_or(1, |s| s.1)
}
fn capitals(text: &str) -> String {
    let word = |w: &str| {
        let mut chars = w.chars();
        chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
    };
    text.split([' ', '_']).filter(|w| !w.is_empty()).map(word).collect::<Vec<_>>().join(" ")
}
/// What the player calls a place.
pub fn label(world: &dyn World, place: &str) -> String {
    if let Some(n) = place.strip_prefix("page_").and_then(|n| n.parse().ok()) {
        return crate::storage::name(n);
    }
    if let Some([x, y, z]) = position(place) {
        return format!("{} {x}, {y}, {z}", world.say("hql.place.chest"));
    }
    if let Some(sack) = place.strip_prefix("sack_") {
        return capitals(sack);
    }
    if let Some(kind) = place.strip_prefix("museum_") {
        return format!("{}: {}", world.say("hql.find.museum"), capitals(kind));
    }
    let (rift, own) = place.strip_prefix("rift_").map_or((false, place), |own| (true, own));
    let (kind, page) = own.rsplit_once('_').map_or((own, String::new()), |(kind, n)| (kind, format!(" {n}")));
    let name = world.say(&format!("hql.place.{kind}")) + &page;
    if rift { format!("Rift: {name}") } else { name }
}
/// The command that leads to a place, `None` when a mark on its chest is all it takes; or, as a
/// key of the language file, why the player can't go there. `area` is where they are.
pub fn way(place: &str, area: &str) -> Result<Option<String>, &'static str> {
    let rift = area == RIFT;
    let own = match (place.strip_prefix("rift_"), rift) {
        (Some(own), true) => own,
        (None, false) => place,
        (Some(_), false) => return Err("hql.find.in_rift"),
        (None, true) => return Err("hql.find.not_in_rift"),
    };
    if let Some(n) = own.strip_prefix("page_").and_then(|n| n.parse().ok()) {
        return Ok(Some(crate::storage::command(n)));
    }
    if own.starts_with("chest_") {
        return Ok((!area.starts_with(ISLAND)).then(|| "warp island".to_owned()));
    }
    let (kind, page) = own.split_once('_').unwrap_or((own, ""));
    Ok(Some(match kind {
        "sack" => "sacks".into(),
        "museum" => "warp museum".into(),
        "storage" => format!("enderchest {page}"),
        "vault" => "bank".into(),
        "accessories" => "accessories".into(),
        "wardrobe" => format!("wd {page}"),
        "sets" => format!("eq {page}"),
        "equipment" => "stats".into(),
        _ => return Err("hql.find.here"),
    }))
}

#[derive(Default)]
pub struct Places {
    /// What the files' names start with, another for each profile.
    folder: Option<String>,
    all: BTreeMap<String, Vec<String>>,
    changed: BTreeSet<String>,
    since: u64,
    /// What was last seen in some, so that the same isn't written out as text again.
    seen: HashMap<String, Vec<Option<ItemStack>>>,
    looked: u64,
    /// Whether the museum last entered is the player's own.
    pub mine: bool,
    /// The loadout last told of by the chat, and when.
    swap: Option<(u32, u64)>,
}
impl Places {
    fn file(&self, name: &str) -> String {
        format!("{}{name}.json", self.folder.as_deref().unwrap_or("storage/default/"))
    }
    /// The places of the profile whose files are in `folder`.
    pub fn at(&mut self, world: &dyn World, folder: String) {
        if self.folder.as_ref() == Some(&folder) {
            return;
        }
        self.save(world, true);
        *self = Self { folder: Some(folder), mine: self.mine, ..Self::default() };
        let list = world.load(&self.file("places")).and_then(|text| Json::parse(&text));
        for name in list.as_ref().and_then(|l| l.get("places")?.list()).unwrap_or_default().iter().filter_map(Json::text) {
            let kept = world.load(&self.file(name)).and_then(|text| Json::parse(&text));
            let items = kept.as_ref().and_then(|k| k.get("items")?.list()).unwrap_or_default();
            self.all.insert(name.to_owned(), items.iter().filter_map(Json::text).map(str::to_owned).collect());
        }
    }
    /// Writes what changed: a moment after it did, or `now` at once.
    pub fn save(&mut self, world: &dyn World, now: bool) {
        if self.changed.is_empty() || (!now && world.millis().saturating_sub(self.since) < WAIT) {
            return;
        }
        for name in std::mem::take(&mut self.changed) {
            let items: Vec<_> = self.all.get(&name).into_iter().flatten().map(|s| quoted(s)).collect();
            world.keep(&self.file(&name), &format!("{{\"items\":[\n{}\n]}}\n", items.join(",\n")));
        }
        let names: Vec<_> = self.all.keys().map(|n| quoted(n)).collect();
        world.keep(&self.file("places"), &format!("{{\"places\":[{}]}}\n", names.join(",\n")));
    }
    /// Whether it is time to read the open menu again; at most every `wait` milliseconds.
    pub fn looks(&mut self, now: u64, wait: u64) -> bool {
        let time = now.saturating_sub(self.looked) >= wait;
        if time {
            self.looked = now;
        }
        time
    }
    /// The menu of the loadouts shows `worn`, the equipment that goes with loadout `n` when it tells.
    pub fn learn_loadout(&mut self, world: &dyn World, n: Option<u32>, worn: Vec<Option<ItemStack>>, rift: bool) {
        if self.swap.is_some_and(|(new, at)| n != Some(new) && world.millis().saturating_sub(at) < LATE) {
            return;
        }
        if let Some(n) = n {
            self.learn(world, &loadout(n, rift), worn.clone());
        }
        self.learn(world, equipment(rift), worn);
    }
    /// The player changed to loadout `n`: what it had is worn, when it was seen once.
    pub fn swap(&mut self, world: &dyn World, n: u32, rift: bool) {
        self.swap = Some((n, world.millis()));
        if let Some(items) = self.all.get(&loadout(n, rift)).cloned() {
            self.seen.remove(equipment(rift));
            self.put(world, equipment(rift), items);
        }
    }
    /// What a place holds now. A museum's menus may show a part: what they held stays.
    pub fn learn(&mut self, world: &dyn World, place: &str, stacks: Vec<Option<ItemStack>>) {
        if self.seen.get(place) == Some(&stacks) {
            return;
        }
        self.put(world, place, stacks.iter().flatten().filter_map(|s| world.snbt(s)).collect());
        if self.seen.len() > 4 {
            self.seen.clear();
        }
        self.seen.insert(place.to_owned(), stacks);
    }
    pub fn put(&mut self, world: &dyn World, place: &str, mut items: Vec<String>) {
        let old = self.all.get(place);
        if place.starts_with("museum_") {
            let more = old.into_iter().flatten().filter(|s| !items.contains(s)).cloned().collect::<Vec<_>>();
            items.extend(more);
            items.sort();
        }
        if old == Some(&items) || (old.is_none() && items.is_empty() && !copies(place)) {
            return;
        }
        self.all.insert(place.to_owned(), items);
        self.change(world, place);
    }
    fn change(&mut self, world: &dyn World, place: &str) {
        if self.changed.is_empty() {
            self.since = world.millis();
        }
        self.changed.insert(place.to_owned());
    }
    pub fn forget(&mut self, world: &dyn World, place: &str) {
        self.seen.remove(place);
        if self.all.remove(place).is_some() {
            self.change(world, place);
        }
    }
    /// Forgets the chests that are gone: `is` tells whether one stands at a place, `None` too far
    /// to see. Only where most of those in sight stand: this may be someone else's island.
    pub fn prune(&mut self, world: &dyn World, is: impl Fn([i32; 3]) -> Option<bool>) {
        let seen: Vec<_> = self.all.keys().filter_map(|name| Some((name.clone(), is(position(name)?)?))).collect();
        let gone: Vec<_> = seen.iter().filter(|s| !s.1).collect();
        if gone.len() < seen.len() - gone.len() {
            gone.iter().for_each(|(name, _)| self.forget(world, name));
        }
    }
    /// The items of one place.
    pub fn of(&self, place: &str) -> &[String] {
        self.all.get(place).map_or(&[], Vec::as_slice)
    }
    /// Every item kept, with its place.
    pub fn items(&self) -> impl Iterator<Item = (&str, &str)> {
        self.all.iter().filter(|(place, _)| !copies(place)).flat_map(|(place, items)| items.iter().map(move |item| (place.as_str(), item.as_str())))
    }
}
