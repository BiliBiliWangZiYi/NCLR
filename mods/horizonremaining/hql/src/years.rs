//! What comes once in a while: the presents, the hidden Jerries, the City Projects, the Stonks
//! Auction, Hoppity's Hunt, the special years and the Century; and the tips for the bingo.

use crate::calendar::{self, DAY};
use crate::data::{brief, long, plain, time};
use crate::digs::{edges, held_id, sees, tracer};
use crate::haul::{Hauls, Kind, RUNS};
use crate::hollows::Fate;
use crate::ui::World;
use crate::waters::ring;
use crate::{DATA, Game, carnival, diana, etherwarp, feasts, hud, isles, lockable, on, own_feet, own_name, own_place, paint, plots, ui};
use mod_api::{ClientHost, DrawContext, EntityRef, Hand, Identifier, SubmitCustomGeometryEvent, WorldDepth};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];
type Rect = [f32; 4];

/// The blocks of text, after those of `feasts`.
const DIG: usize = 8;
const GOALS: usize = 9;
const CLOSES: usize = 10;
const JERRIES: usize = 11;
const CITY: usize = 12;
const STONKS: usize = 13;
const EGGS: usize = 14;
const SPECIAL: usize = 15;

const OFTEN: u64 = 250;
const REACH: f64 = 40.0;
/// How long between two hidden Jerries, in seconds.
const HIDES: u64 = 360;
/// The hidden Jerries, rarest last.
const HIDDEN: [(&str, char, u32); 4] = [("Green", 'a', 0x55_FF55), ("Blue", '9', 0x55_55FF), ("Purple", '5', 0xAA_00AA), ("Golden", '6', 0xFF_AA00)];
/// The eggs of a day of SkyBlock, then those of the next: their name, colour and hour.
pub const MEALS: [(&str, char, u64); 6] = [("Breakfast", '6', 7), ("Lunch", '9', 14), ("Dinner", 'a', 21), ("Brunch", '6', 7), ("Déjeuner", '9', 14), ("Supper", 'a', 21)];
/// Hoppity's Hunt lasts the three months of spring, in days.
const SPRING: u64 = 93;
/// The skins of the orb of the Shiny Pig and of the Bouncy Beach Balls.
const ORB: &str = "82cde068e99a4f98c31f87b4cc06be14b229aca4f7281a416c7e2f553223db74";
const BALLS: [&str; 2] = ["2adf9d71367cd6e505fb48caaa5acdcdff2a09f66c488daf04d045ee0bf528e1", "299ea120bd83d0c81a3c4627f5bce1b12fb03bcb57779c63dcc77e3f4ae8a793"];
const ORB_COSTS: i64 = 5000;
/// The slices of the Century's cakes, and the colour of the team that likes each.
const SLICES: [(&str, char, u32); 5] = [
    ("SLICE_OF_STRAWBERRY_SHORTCAKE", 'd', 0xFF_55FF),
    ("SLICE_OF_BLUEBERRY_CAKE", '9', 0x55_55FF),
    ("SLICE_OF_CHEESECAKE", 'e', 0xFF_FF55),
    ("SLICE_OF_GREEN_VELVET_CAKE", 'a', 0x55_FF55),
    ("SLICE_OF_RED_VELVET_CAKE", 'c', 0xFF_5555),
];
/// The goals of the bingo there are tips for, and how hard each is, from 0.
const BINGO: [(&str, usize); 25] = [
    ("Goblin Slayer", 1), ("Scarf Offensive", 1), ("Enderman Slayer", 0), ("Hunter", 0), ("Lucky Looter", 1), ("A Real Head Scratcher", 0), ("Bone Collector", 2), ("Podium Position", 0), ("Fashionable", 1),
    ("Minion Machine", 0), ("I Am Speed", 0), ("Friend Of The Seas", 1), ("Diamond Collector", 1), ("Cheetah", 1), ("Petsitter", 0), ("Amber Crystal", 1), ("Miner", 0), ("Healthy", 0),
    ("Skill Average", 1), ("Commission Master", 0), ("Dirty Reforger", 0), ("Bedazzled", 1), ("Mushroom Collector", 1), ("Fisherman", 0), ("Divan's Chance", 2),
];
const HARD: [(char, u32, &str); 3] = [('a', 0x55_FF55, "hql.bingo.easy"), ('e', 0xFF_FF55, "hql.bingo.medium"), ('c', 0xFF_5555, "hql.bingo.hard")];

/// Where the eggs are hidden, island by island.
const SPOTS: [(&str, &str); 15] = [
    ("The Park", "-264:84:-21 -303:81:4 -305:76:-82 -316:75:-51 -336:90:77 -364:89:42 -366:102:-94 -373:84:-64 -411:109:74 -416:128:-112 -424:118:-103 -435:107:43 -454:111:30 -460:119:-83 -488:116:-35"),
    ("Hub", "-7:84:156 125:74:168 49:72:-108 20:63:-122 -14:88:-52 -40:73:-22 -1:144:81 -138:73:-14 -186:87:81 161:71:157 150:71:121 46:73:106 -121:75:-178 42:73:-125 -39:190:69 147:113:117 111:69:-37 60:73:-143"),
    ("Golemforge", "20:74:-295 52:94:-316 9:103:-313 -20:81:-262 -13:98:-294 -3:77:-271 -54:79:-261 -64:96:-311 -71:85:-342 36:89:-319 -18:80:-280 -49:86:-327 56:82:-330 11:69:-243 -66:75:-274"),
    ("Crystal Hollows", "494:106:556 533:108:556 513:70:513 472:106:518 553:100:489 557:117:463 530:71:465 509:71:480 510:93:470 477:82:532 532:69:528 485:65:479 463:127:505 553:106:513 508:115:564"),
    ("Deep Caverns", "21:107:-449 -26:114:-469 -33:79:-487 -48:74:-436 21:48:-495 8:19:-495 6:81:-426 -70:76:-438 -27:111:-431 -50:110:-512 -35:13:-416 -59:48:-494 -66:20:-490 -19:42:-408 -29:41:-508"),
    ("The Farming Islands", "143:77:-404 174:78:-357 175:77:-373 116:87:-222 136:74:-215 204:54:-503 284:102:-573 163:92:-599 256:184:-564 142:90:-300 152:72:-217 146:83:-242 95:83:-284 142:70:-453 168:92:-319"),
    ("The End", "-584:211:-272 -672:77:-276 -778:101:-300 -714:41:-315 -502:103:-299 -510:110:-250 -566:7:-316 -600:21:-255 -667:33:-210 -722:56:-232 -591:5:-276 -551:56:-239 -451:50:-274 -539:102:-271 -661:5:-248"),
    ("Dwarven Mines", "13:201:-150 -134:174:-51 -73:222:-139 -93:200:-122 91:199:-123 126:197:187 78:188:126 32:179:103 -17:128:177 -2:147:-52 -146:144:148 87:193:-44 104:151:142 36:128:50 -1:183:26"),
    ("Spider's Den", "-200:174:-313 -353:124:-250 -355:111:-293 -360:85:-356 -202:83:-238 -266:72:-191 -299:97:-167 -165:70:-306 -280:115:-181 -283:129:-185 -303:65:-182 -209:74:-322 -155:86:-351 -293:36:-271 -398:139:-250"),
    ("Crimson Isle", "-358:80:-442 -375:83:-709 -376:63:-802 -469:135:-1020 -375:121:-1009 -695:98:-795 -289:127:-985 -33:114:-937 -295:93:-689 -270:83:-496 -237:108:-605 -62:107:-811 -376:207:-809 -641:101:-822 -631:141:-926"),
    ("Dungeon Hub", "-18:87:-27 -31:126:44 16:125:3 -51:125:20 -61:123:4 -53:120:8 -34:119:9 -52:120:-10 0:146:-78 -23:86:-3 -5:23:98 5:11:-1 -138:21:-7 -52:156:0 0:108:0"),
    ("Backwater Bayou", "74:89:-1 15:71:-16 14:68:4 70:81:-14 36:73:18 56:82:-7 17:71:21 37:73:-23 24:68:-10 -11:73:-5 4:68:7 25:79:-25 59:80:3 61:87:23 23:61:-33"),
    (isles::GALATEA, "-539:115:-30 -578:109:-1 -581:113:-25 -592:113:5 -599:113:-34 -604:107:10 -606:117:-8 -627:117:48 -678:132:-81 -688:88:12 -692:113:-23 -692:120:5 -698:126:80 -704:171:1 -733:95:-44"),
    ("Lotus Atoll", "16:75:31 31:141:-66 90:69:-24 25:74:-39 23:66:-21 62:66:24 92:85:2 84:97:18 -7:71:-4 21:83:-45 32:67:1 8:71:-11 58:67:-40 77:72:-6 63:61:-6"),
    (isles::TORRHUS, "-740:98:180 -758:98:251 -691:102:184 -621:105:200 -559:98:236 -718:96:139 -702:137:149 -564:103:200 -597:125:203 -534:100:213 -629:99:229 -533:110:275 -601:173:235 -681:82:287 -652:161:190"),
];
pub fn spots(area: &str) -> Vec<[i32; 3]> {
    let Some((_, all)) = SPOTS.iter().find(|s| s.0 == area) else { return Vec::new() };
    all.split(' ').filter_map(|s| s.split(':').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>()?.try_into().ok()).collect()
}

/// What is drawn over a menu: the slots framed, and a panel beside it.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sheet {
    pub frames: Vec<(usize, u32)>,
    pub panel: Option<(String, Vec<(String, String)>)>,
}
/// What is kept from one time to the next.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Kept {
    /// The players a present was given to.
    pub given: BTreeSet<String>,
    /// The hidden Jerries found, and when the last was.
    pub jerries: [u64; 4],
    pub jerry: u64,
    /// When there is something to give to a City Project again.
    pub city: u64,
    /// When the Stonks Auction ends, and the player's bid.
    pub stonks: u64,
    pub bid: u64,
    /// When each egg was last taken; the rabbits of the year, new and not; when Hoppity's shop was seen.
    pub eggs: [u64; 6],
    pub rabbits: [u64; 2],
    pub hunt: u64,
    pub shop: u64,
    pub treats: u64,
    pub bounces: u64,
    /// The goals of the Carnival, and their year.
    pub goals: Vec<(String, bool)>,
    pub carnival: u64,
}
pub fn write(k: &Kept) -> String {
    let all = |ns: &[u64]| ns.iter().map(u64::to_string).collect::<Vec<_>>().join(" ");
    let mut out = format!("jerries {}\neggs {}\nrabbits {}\n", all(&k.jerries), all(&k.eggs), all(&k.rabbits));
    for (key, n) in [("jerry", k.jerry), ("city", k.city), ("stonks", k.stonks), ("bid", k.bid), ("hunt", k.hunt), ("shop", k.shop), ("treats", k.treats), ("bounces", k.bounces), ("carnival", k.carnival)] {
        out.push_str(&format!("{key} {n}\n"));
    }
    out.extend(k.goals.iter().map(|(name, done)| format!("goal {} {name}\n", u8::from(*done))));
    out.extend(k.given.iter().map(|name| format!("given {name}\n")));
    out
}
pub fn read(text: &str) -> Kept {
    fn all<const N: usize>(value: &str) -> [u64; N] {
        let mut ns = value.split(' ').map(|n| n.parse().unwrap_or(0));
        std::array::from_fn(|_| ns.next().unwrap_or(0))
    }
    let mut k = Kept::default();
    for (key, value) in text.lines().filter_map(|l| l.split_once(' ')) {
        let n = value.parse::<u64>().unwrap_or(0);
        match key {
            "jerries" => k.jerries = all(value),
            "eggs" => k.eggs = all(value),
            "rabbits" => k.rabbits = all(value),
            "jerry" => k.jerry = n,
            "city" => k.city = n,
            "stonks" => k.stonks = n,
            "bid" => k.bid = n,
            "hunt" => k.hunt = n,
            "shop" => k.shop = n,
            "treats" => k.treats = n,
            "bounces" => k.bounces = n,
            "carnival" => k.carnival = n,
            "goal" => k.goals.extend(value.split_once(' ').map(|(done, name)| (name.to_owned(), done == "1"))),
            "given" => drop(k.given.insert(value.to_owned())),
            _ => {}
        }
    }
    k
}

/// A ball in the air: where it was, tick after tick since its last bounce, and how often it bounced.
#[derive(Default)]
struct Ball {
    giant: bool,
    path: Vec<Point>,
    bounces: u32,
}
#[derive(Default)]
struct Years {
    area: String,
    entered: u64,
    looked: u64,
    file: String,
    kept: Kept,
    saved: Kept,
    hauls: Hauls,
    held: String,
    /// The players and creatures to mark: the colour, and how tall.
    marks: Vec<(EntityRef, u32, f64)>,
    /// When each reminder was last given.
    told: BTreeMap<&'static str, u64>,
    /// The colours of the levels an invitation still wants.
    levels: Vec<[u32; 2]>,
    full: BTreeSet<String>,
    clicked: Option<(String, u64)>,
    rabbit: Option<String>,
    /// The Egglocator: when it was held, what it shows and where that leads.
    seeks: u64,
    trail: Vec<Point>,
    puffed: u64,
    guess: Option<(Point, u64)>,
    spots: (String, Vec<[i32; 3]>),
    /// Until when balls and orbs are looked for.
    plays: u64,
    pigs: u64,
    heads: BTreeMap<u32, Option<String>>,
    balls: BTreeMap<u32, Ball>,
    orb: Option<Point>,
    menu: (String, u64, Sheet),
}
static YEARS: LazyLock<Mutex<Years>> = LazyLock::new(Mutex::default);
fn years() -> MutexGuard<'static, Years> {
    YEARS.lock().unwrap_or_else(PoisonError::into_inner)
}
static HAPPY: Mutex<Option<i32>> = Mutex::new(None);

pub fn leave() {
    let mut y = years();
    let y = &mut *y;
    y.area.clear();
    y.marks.clear();
    y.trail.clear();
    y.heads.clear();
    y.balls.clear();
    y.full.clear();
    (y.looked, y.entered, y.orb, y.guess, y.plays, y.pigs) = (0, 0, None, None, 0, 0);
    *HAPPY.lock().unwrap_or_else(PoisonError::into_inner) = None;
    *teams() = Teams::default();
    carnival::leave();
}
pub fn restart() {
    years().hauls.restart();
}
fn alert(host: &dyn ClientHost, key: &str, title: &str, line: String) {
    if on(host, key) && on(host, "notifs_events") {
        ui().hud.announce(key, title.to_owned(), line, host.millis());
        ring(host);
    }
}
/// Whether reminder `key` is due: not when it was given within the last `every` milliseconds.
fn due(told: &mut BTreeMap<&'static str, u64>, key: &'static str, every: u64, now: u64) -> bool {
    let is = told.get(key).is_none_or(|at| now.saturating_sub(*at) >= every);
    if is {
        told.insert(key, now);
    }
    is
}
fn year(unix: u64) -> u64 {
    calendar::day(unix) / 372 + 1
}

/// The teams of the scoreboard: what stands around the names of theirs, with its colours, and who is in which.
#[derive(Default)]
pub struct Teams {
    around: HashMap<String, String>,
    of: HashMap<String, String>,
}
static TEAMS: LazyLock<Mutex<Teams>> = LazyLock::new(Mutex::default);
fn teams() -> MutexGuard<'static, Teams> {
    TEAMS.lock().unwrap_or_else(PoisonError::into_inner)
}
enum Nbt {
    Words(String),
    List(Vec<Nbt>),
    Map(Vec<(String, Nbt)>),
    Other,
}
fn skip(body: &mut &[u8], n: usize) -> Option<Vec<u8>> {
    let (own, rest) = body.split_at_checked(n)?;
    *body = rest;
    Some(own.to_vec())
}
fn nbt(kind: u8, body: &mut &[u8], deep: usize) -> Option<Nbt> {
    let short = |body: &mut &[u8]| diana::take::<2>(body).map(|n| usize::from(u16::from_be_bytes(n)));
    let int = |body: &mut &[u8]| diana::take::<4>(body).map(|n| u32::from_be_bytes(n) as usize);
    if deep > 32 {
        return None;
    }
    let bytes = match kind {
        0 => 0,
        1 => 1,
        2 => 2,
        3 | 5 => 4,
        4 | 6 => 8,
        7 => int(body)?,
        11 => int(body)?.checked_mul(4)?,
        12 => int(body)?.checked_mul(8)?,
        8 => {
            let n = short(body)?;
            return Some(Nbt::Words(String::from_utf8_lossy(&skip(body, n)?).into_owned()));
        }
        9 => {
            let kind = diana::take::<1>(body)?[0];
            let n = int(body)?;
            return (0..n.min(4096)).map(|_| nbt(kind, body, deep + 1)).collect::<Option<_>>().map(Nbt::List);
        }
        10 => {
            let mut all = Vec::new();
            loop {
                let kind = diana::take::<1>(body)?[0];
                if kind == 0 {
                    return Some(Nbt::Map(all));
                }
                let n = short(body)?;
                let name = String::from_utf8_lossy(&skip(body, n)?).into_owned();
                all.push((name, nbt(kind, body, deep + 1)?));
            }
        }
        _ => return None,
    };
    skip(body, bytes)?;
    Some(Nbt::Other)
}
impl Nbt {
    /// As one line with `§` codes.
    fn flat(&self, out: &mut String) {
        const NAMES: [&str; 16] = [
            "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
        ];
        match self {
            Self::Words(text) => out.push_str(text),
            Self::List(all) => all.iter().for_each(|n| n.flat(out)),
            Self::Map(all) => {
                let of = |key: &str| all.iter().find(|e| e.0 == key).map(|e| &e.1);
                if let Some(Self::Words(name)) = of("color") && let Some(n) = NAMES.iter().position(|c| c == name) {
                    out.extend(['§', char::from_digit(n as u32, 16).unwrap_or('f')]);
                }
                // One of a list that is no compound by itself is under an empty name.
                ["", "text", "extra"].iter().filter_map(|key| of(key)).for_each(|n| n.flat(out));
            }
            Self::Other => {}
        }
    }
}
impl Teams {
    /// Reads the body of a `set_player_team` packet.
    pub fn read(&mut self, mut body: &[u8]) -> Option<()> {
        let body = &mut body;
        fn text(body: &mut &[u8]) -> Option<String> {
            let n = usize::try_from(diana::varint(body)?).ok()?;
            Some(String::from_utf8_lossy(&skip(body, n)?).into_owned())
        }
        let name = text(body)?;
        let method = diana::take::<1>(body)?[0];
        if method == 1 {
            self.around.remove(&name);
            self.of.retain(|_, team| *team != name);
            return Some(());
        }
        if matches!(method, 0 | 2) {
            let mut around = String::new();
            for n in 0..3 {
                let kind = diana::take::<1>(body)?[0];
                let tag = nbt(kind, body, 0)?;
                if n > 0 {
                    tag.flat(&mut around);
                }
            }
            self.around.insert(name.clone(), around);
            diana::varint(body)?;
            diana::varint(body)?;
            if diana::take::<1>(body)?[0] != 0 {
                diana::varint(body)?;
            }
            diana::take::<1>(body)?;
        }
        if matches!(method, 0 | 3 | 4) {
            for _ in 0..diana::varint(body)? {
                let player = text(body)?;
                if method == 4 { self.of.remove(&player) } else { self.of.insert(player, name.clone()) };
            }
        }
        Some(())
    }
    pub fn around(&self, player: &str) -> &str {
        self.of.get(player).and_then(|team| self.around.get(team)).map_or("", String::as_str)
    }
}
pub fn teamed(body: &[u8]) {
    teams().read(body);
}
/// The level before a player's name: "[172] ".
pub fn level(around: &str) -> Option<u32> {
    let text = plain(around);
    text.split_once('[')?.1.split_once(']')?.0.trim().parse().ok()
}

/// When egg `n` last came before `unix`, or when it comes next.
pub fn came(n: usize, unix: u64, next: bool) -> u64 {
    let start = unix - calendar::clock(unix);
    let first = calendar::day(unix) % 372 % 2 == 0;
    let own = MEALS[n].2 * DAY / 24;
    // Those of its days: the first of the year, the third…
    let away = u64::from(first != (n < 3));
    let last = start + own + if away == 1 { DAY } else { 0 };
    let last = if last > unix { last - 2 * DAY } else { last };
    if next { last + 2 * DAY } else { last }
}
/// How long Hoppity's Hunt still lasts, in seconds, when it is on.
pub fn hunt(unix: u64) -> Option<u64> {
    let day = calendar::day(unix) % 372;
    (day < SPRING).then(|| (SPRING - day) * DAY - calendar::clock(unix))
}
/// Whether egg `n` is to be found, taken last at `taken`.
pub fn waits(n: usize, taken: u64, unix: u64) -> bool {
    let at = came(n, unix, false);
    let began = unix - calendar::clock(unix) - calendar::day(unix) % 372 * DAY;
    taken < at && at >= began && hunt(unix).is_some()
}
/// The skins of the eggs: breakfast's and brunch's, lunch's and déjeuner's, dinner's and supper's.
const EGG_SKINS: [&str; 3] = [
    "a49333d85b8a315d0336eb2df37d8a714ca24c51b8c6074f1b5b927deb516c24", "7ae6d2d31d8167bcaf95293b68a4acd872d66e751db5a34f2cbc6766a0356d0a",
    "e5e36165819fd2850f98552edcd763ff986313119283c126ace0c4cc495e76a8",
];
/// Which of the three looks of an egg `skin` is.
pub fn egg_look(skin: &str) -> Option<usize> {
    EGG_SKINS.iter().position(|s| *s == skin)
}
/// Which of the three looks an egg to be found may have now.
pub fn egg_looks(unix: u64) -> [bool; 3] {
    YEARS.try_lock().map_or([false; 3], |y| std::array::from_fn(|n| [n, n + 3].iter().any(|n| waits(*n, y.kept.eggs[*n], unix))))
}
/// When eggs of that look last came.
pub fn egg_came(look: usize, unix: u64) -> u64 {
    came(look, unix, false).max(came(look + 3, unix, false))
}
/// The block an egg shows in, worn by an armour stand at `feet`: the hiding place of the island `spots` has there, if any.
pub fn egg_block(feet: Point, spots: &[[i32; 3]]) -> [i32; 3] {
    let own = [feet[0].floor() as i32, feet[1].floor() as i32 + 2, feet[2].floor() as i32];
    let far = |spot: &[i32; 3]| (0..3).map(|n| (spot[n] - own[n]).pow(2)).sum::<i32>();
    spots.iter().copied().min_by_key(far).filter(|s| far(s) <= 6).unwrap_or(own)
}
/// Where the Egglocator pointed of late.
pub fn egg_pointed(now: u64) -> Option<Point> {
    let y = YEARS.try_lock().ok()?;
    y.guess.filter(|g| now.saturating_sub(g.1) < 120_000).map(|g| g.0)
}
/// How many eggs are to be found now.
pub fn waiting(unix: u64) -> usize {
    YEARS.try_lock().map_or(0, |y| (0..6).filter(|n| waits(*n, y.kept.eggs[*n], unix)).count())
}
pub fn meal(said: &str) -> Option<usize> {
    let words: Vec<_> = said.split_whitespace().collect();
    words.windows(3).find(|w| w[0] == "Chocolate" && w[2].starts_with("Egg")).and_then(|w| MEALS.iter().position(|m| m.0 == w[1]))
}
pub fn egg_lines(k: &Kept, unix: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let Some(left) = hunt(unix) else { return Vec::new() };
    let mut out = vec![format!("§d§lHoppity's Hunt§7: §b{}", time((left / 60 * 60) as f64))];
    for n in 0..3 {
        let part = |n: usize| {
            let (name, colour, _) = MEALS[n];
            if waits(n, k.eggs[n], unix) { format!("§{colour}{name} §a{}", say("hql.egg.there")) } else { format!("§{colour}{name} §8{}", time((came(n, unix, true) - unix) as f64)) }
        };
        out.push(format!("{} §7- {}", part(n), part(n + 3)));
    }
    if k.rabbits != [0; 2] {
        out.push(format!("§e{}§7: §a{} §7- {} §8{}", say("hql.egg.new"), k.rabbits[0], say("hql.egg.twice"), k.rabbits[1]));
    }
    out
}

/// Where a ball that went along `path`, one place a tick, comes down to `floor`.
pub fn lands(path: &[Point], floor: f64) -> Option<Point> {
    let path = &path[path.len().saturating_sub(12)..];
    let n = path.len();
    if n < 4 {
        return None;
    }
    // The curve through its first, middle and last places.
    let (m, l) = (n / 2, n - 1);
    let (tm, tl) = (m as f64, l as f64);
    let (y0, ym, yl) = (path[0][1], path[m][1], path[l][1]);
    let a = ((yl - y0) / tl - (ym - y0) / tm) / (tl - tm);
    let b = (ym - y0) / tm - a * tm;
    if a > -0.001 {
        return None;
    }
    let y = |t: f64| y0 + b * t + a * t * t;
    let end = (n..n + 400).map(|t| t as f64).find(|t| y(*t) <= floor && b + 2.0 * a * t < 0.0)?;
    let flat = |axis: usize| path[l][axis] + (path[l][axis] - path[0][axis]) / tl * (end - tl);
    Some([flat(0), floor, flat(2)])
}

/// What the ranks of the Stonks Auction ask for one stock: the rank, how many, the price of one.
pub fn stonks(lines: &[String]) -> Vec<(String, u64, f64)> {
    let mut out = Vec::new();
    for pair in lines.windows(2) {
        let Some((rank, n)) = pair[0].trim().trim_start_matches('▶').trim().split_once(" - Stock of Stonks x") else { continue };
        let Some(cost) = pair[1].trim().strip_prefix("Minimum Bid: ").and_then(|c| plots::number(c.trim_end_matches(" Coins"))) else { continue };
        let Ok(n) = n.trim().replace(',', "").parse::<u64>() else { continue };
        out.push((rank.to_owned(), n, cost.max(2_000_000.0) / n.max(1) as f64));
    }
    out
}
/// The items a line of a menu asks for: "Enchanted Coal x64".
fn asked(line: &str) -> Option<(String, u64)> {
    let (name, n) = plain(line).trim().rsplit_once(" x").map(|(name, n)| (crate::haul::bare(name), n.replace(',', "")))?;
    Some((name, n.trim().parse().ok()?)).filter(|a| DATA.named(&a.0).is_some())
}
fn blend(all: impl IntoIterator<Item = (String, u64)>) -> Vec<(String, u64)> {
    let mut out = Vec::<(String, u64)>::new();
    for (name, n) in all {
        match out.iter_mut().find(|o| o.0 == name) {
            Some(had) => had.1 += n,
            None => out.push((name, n)),
        }
    }
    out
}
/// The menu of a City Project: what it still asks, the parts to give to, and in how many seconds there is one.
pub fn project(items: &[Option<Vec<String>>]) -> Option<(Vec<(String, u64)>, Vec<usize>, Option<u64>)> {
    items.get(4)?.as_ref()?.get(1).filter(|l| l.trim() == "City Project")?;
    let (mut wants, mut parts, mut next) = (Vec::new(), Vec::new(), None::<u64>);
    for (n, lines) in items.iter().enumerate().filter_map(|(n, l)| Some((n, l.as_ref()?))) {
        let last = lines.last().map(|l| l.trim()).unwrap_or_default();
        if ["Project is being built!", "Project is released!"].contains(&last) {
            continue;
        }
        let mut left = lines.iter().find_map(|l| l.trim().strip_prefix("Contribute again: ")).map(|t| plots::seconds(t).map_or(60, |s| if s < 3600 { s + 60 } else { s }));
        if lines[0].trim() == "Contribute this component!" {
            wants.extend(lines[1..].iter().filter_map(|l| asked(l)));
            left = Some(0);
        }
        if last == "Click to contribute!" {
            parts.push(n);
        }
        next = next.into_iter().chain(left).min();
    }
    Some((blend(wants), parts, next))
}
/// The stews of the Witch: which slots are eaten, and what the others want.
pub fn stews(items: &[Option<Vec<String>>]) -> Vec<(usize, bool, Vec<(String, u64)>)> {
    let each = items.iter().enumerate().filter_map(|(n, l)| Some((n, l.as_ref()?)));
    each.filter_map(|(n, lines)| {
        let from = lines.iter().position(|l| l.trim() == "Requires:")?;
        let eaten = lines.iter().any(|l| l.contains("already eaten this stew"));
        Some((n, eaten, lines[from + 1..].iter().map_while(|l| asked(l)).collect()))
    }).collect()
}
/// The colours of the levels an invitation to a party still wants: "[80] - [119] Yellow".
pub fn wanted(lines: &[String]) -> Vec<[u32; 2]> {
    let after = lines.iter().map(|l| plain(l)).skip_while(|l| !l.contains("Level colors missing")).skip(1);
    after.map_while(|l| {
        let mut ns = l.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok());
        let from = ns.next()?;
        Some([from, ns.next().unwrap_or(u32::MAX)])
    }).collect()
}
/// The number in the first of `lines` that tells of Fishy Treats.
pub fn treats(lines: &[String]) -> Option<u64> {
    let line = lines.iter().find(|l| l.contains("Fishy Treat"))?;
    line.split(|c: char| !(c.is_ascii_digit() || c == ',')).find(|w| w.starts_with(|c: char| c.is_ascii_digit()))?.replace(',', "").parse().ok()
}
/// What the orb of the Shiny Pig gave: "+1,185,000 Coins", "16x Enchanted Potato".
pub fn orb(said: &str) -> Option<Vec<(String, i64)>> {
    let all = said.strip_prefix("SHINY! You received a Shiny Token")?.strip_suffix(" from the Shiny Pig's orb!")?;
    let all = all.replace(", and ", "|").replace(" and ", "|").replace(", ", "|");
    Some(all.split('|').map(str::trim).filter(|r| !r.is_empty() && !r.ends_with(" XP")).filter_map(|r| {
        if let Some(n) = r.strip_prefix('+').and_then(|r| r.strip_suffix(" Coins")) {
            return Some(("Coins".to_owned(), n.replace(',', "").parse().ok()?));
        }
        let (n, name) = r.split_once("x ").and_then(|(n, name)| Some((n.replace(',', "").parse().ok()?, name))).unwrap_or((1, r));
        Some((name.to_owned(), n))
    }).collect())
}
/// Which bingo goal of `BINGO` this is.
pub fn goal(name: &str) -> Option<usize> {
    let name = name.trim();
    BINGO.iter().position(|b| b.0.eq_ignore_ascii_case(name))
}
/// Cuts a text into lines of a tooltip.
pub fn wrap(text: &str, wide: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split_whitespace() {
        let last = out.last_mut().expect("never empty");
        if !last.is_empty() && last.chars().count() + word.chars().count() >= wide {
            out.push(word.to_owned());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    out
}
pub fn tip(host: &dyn ClientHost, lines: &[String]) -> Vec<String> {
    if !on(host, "bingo_tips") || !lines.iter().any(|l| ["Personal Goal", "Community Goal"].iter().any(|w| plain(l).trim().ends_with(w))) {
        return Vec::new();
    }
    let Some(n) = lines.first().and_then(|l| goal(&plain(l))) else { return Vec::new() };
    let game = Game(host);
    let (colour, _, word) = HARD[BINGO[n].1];
    let mut out = vec![String::new(), format!("§6{}§7: §{colour}{}", game.say("hql.bingo.tip"), game.say(word))];
    out.extend(wrap(&game.say(&format!("hql.bingo.{n}")), 46).iter().map(|l| format!("§7{l}")));
    out
}

/// At each tick.
pub fn follow(host: &dyn ClientHost) {
    if !lockable(host) {
        return;
    }
    let (now, Some(feet)) = (host.millis(), own_feet(host)) else { return };
    let mut y = years();
    let y = &mut *y;
    if now.saturating_sub(y.looked) >= OFTEN {
        y.looked = now;
        let area = crate::souls::island(&Game(host).area()).to_owned();
        if area != y.area {
            (y.spots, y.entered) = ((area.clone(), spots(&area)), now);
            y.area = area;
        }
        let held = held_id(host.local_held_stack(Hand::Main).as_ref());
        if held != y.held {
            y.levels = if held == "CENTURY_PARTY_INVITATION" { host.local_held_stack(Hand::Main).map(|s| wanted(&Game(host).lines(&s))).unwrap_or_default() } else { Vec::new() };
            y.held = held;
        }
        match y.held.as_str() {
            "EGGLOCATOR" => y.seeks = now,
            "BOUNCY_BEACH_BALL" | "GIANT_BOUNCY_BEACH_BALL" => y.plays = now + 60_000,
            "SHINY_ORB" | "SHINY_ROD" => y.pigs = now + 60_000,
            _ => {}
        }
        keep(host, y);
        near(host, y, feet, now);
        remind(host, y, now);
        texts(host, y, feet, now);
    }
    roll(host, y, now);
    y.hauls.tick(now);
    y.hauls.save(&Game(host), now);
}
fn keep(host: &dyn ClientHost, y: &mut Years) {
    let game = Game(host);
    let file = {
        let mut ui = ui();
        ui.storage.load(&game);
        y.hauls.at(&game, ui.storage.file("special"));
        ui.storage.file("years")
    };
    if file != y.file {
        y.kept = read(&game.load(&file).unwrap_or_default());
        (y.file, y.saved) = (file, y.kept.clone());
    } else if y.kept != y.saved {
        game.keep(&y.file, &write(&y.kept));
        y.saved = y.kept.clone();
    }
}
/// The players, the Jerries, the balls and the orb around.
fn near(host: &dyn ClientHost, y: &mut Years, feet: Point, now: u64) {
    y.marks.clear();
    let gives = y.held.ends_with("_GIFT") && on(host, "gift_marks");
    let slice = SLICES.iter().find(|s| s.0 == y.held).filter(|_| on(host, "cake_marks"));
    let invites = !y.levels.is_empty() && on(host, "party_marks");
    let jerries = hud::unix().saturating_sub(y.kept.jerry) < HIDES && on(host, "jerry_marks");
    let plays = now < y.plays && on(host, "seal_ball");
    let pigs = now < y.pigs && on(host, "pig_lines");
    if !plays {
        y.balls.clear();
    }
    y.orb = None;
    if !(gives || slice.is_some() || invites || jerries || plays || pigs) {
        return;
    }
    let session = host.client_session();
    let Some(level_) = session.client_level() else { return };
    // Those a person plays, not those who stand for the game's.
    let people: BTreeSet<String> = session.client_tab_list().iter().flat_map(|t| &t.entries).filter(|e| e.uuid >> 76 & 0xF == 4).map(|e| e.name.clone()).collect();
    let (eye, own) = (own_place(host).unwrap_or(feet), own_name(host));
    let (mut players, mut signs, mut there) = (Vec::new(), Vec::new(), Vec::new());
    for entity in level_.entities_in(host, feet.map(|n| n - REACH), feet.map(|n| n + REACH)).unwrap_or_default() {
        let (Some(kind), Some(at)) = (entity.kind(host).map(|k| k.id(host).to_string()), entity.position(host)) else { continue };
        if kind.ends_with(":player") {
            let name = entity.name(host).map(|n| plain(&n)).unwrap_or_default();
            if name != own && people.contains(&name) {
                players.push((entity, name, at));
            }
            continue;
        }
        let tag = entity.custom_name(host).ok().flatten().map(|n| crate::board::flat(&n)).unwrap_or_default();
        if kind.ends_with("armor_stand") {
            if tag.contains('ꤥ') {
                signs.push((tag, at));
                continue;
            }
            if (plays || pigs) && tag.is_empty() {
                let skin = match y.heads.get(&entity.id()) {
                    Some(Some(skin)) => Some(skin.clone()),
                    _ => {
                        let skin = carnival::head(host, entity);
                        y.heads.insert(entity.id(), skin.clone());
                        skin
                    }
                };
                match skin.as_deref() {
                    Some(ORB) => y.orb = Some([at[0], at[1] + 1.8, at[2]]),
                    Some(skin) if plays && let Some(which) = BALLS.iter().position(|b| *b == skin) => {
                        there.push(entity.id());
                        y.balls.entry(entity.id()).or_default().giant = which == 1;
                        y.plays = y.plays.max(now + 15_000);
                    }
                    _ => {}
                }
                continue;
            }
        }
        let tag = plain(&tag);
        if jerries && let Some((_, _, rgb)) = HIDDEN.iter().find(|h| tag.contains(&format!("{} Jerry", h.0))) && sees(host, eye, [at[0], at[1] + 0.5, at[2]]) {
            let low = if kind.ends_with("armor_stand") { 1.0 } else { -1.0 };
            y.marks.push((entity, *rgb, low * 2.0));
        }
        if pigs && tag.contains("SHINY PIG") && sees(host, eye, [at[0], at[1] + 0.5, at[2]]) {
            y.marks.push((entity, 0xFF_55FF, if kind.ends_with("armor_stand") { 2.0 } else { -1.0 }));
        }
    }
    y.balls.retain(|id, _| there.contains(id));
    // The sign beside a player tells whether a present was given already.
    for (_, at) in signs.iter().filter(|s| s.0.contains("§c")) {
        let beside: Vec<_> = players.iter().filter(|p| diana::far(p.2, *at) < 2.0).collect();
        if let [(_, name, _)] = beside[..] {
            y.kept.given.insert(name.clone());
        }
    }
    let teams = teams();
    for (entity, name, at) in players {
        let around = teams.around(&name);
        let rgb = if gives {
            // Those who play alone take none.
            (!y.kept.given.contains(&name) && !around.contains('♲') && !around.contains('Ⓑ')).then_some(0x00_AA00)
        } else if let Some((_, colour, rgb)) = slice {
            (around.contains(&format!("§{colour}⛃")) && !y.full.contains(&name)).then_some(*rgb)
        } else if invites {
            level(around).filter(|n| y.levels.iter().any(|l| (l[0]..=l[1]).contains(n))).map(|_| 0xFF_AA00)
        } else {
            None
        };
        if let Some(rgb) = rgb && sees(host, eye, [at[0], at[1] + 1.2, at[2]]) {
            y.marks.push((entity, rgb, -2.0));
        }
    }
}
/// The balls, at each tick.
fn roll(host: &dyn ClientHost, y: &mut Years, _: u64) {
    for (id, ball) in &mut y.balls {
        let Some(at) = host.entity(*id).and_then(|e| e.position(host)) else { continue };
        if let [.., before, last] = ball.path[..] && last[1] < before[1] - 0.01 && at[1] > last[1] + 0.01 {
            ball.bounces += 1;
            ball.path = vec![last];
        }
        if ball.path.last() != Some(&at) {
            ball.path.push(at);
        }
        if ball.path.len() > 200 {
            ball.path.remove(0);
        }
    }
}
/// Whether the whole month is December, when the Workshop stays open; and when that ends.
pub fn december(unix: u64) -> Option<u64> {
    // Days since the first of March of the year 0, as in the calendar of the west.
    let days = (unix / 86_400) as i64 + 719_468;
    let of = days.rem_euclid(146_097);
    let old = (of - of / 1460 + of / 36_524 - of / 146_096) / 365;
    let day = of - (365 * old + old / 4 - old / 100);
    // December goes from day 275 to day 305 of a year that begins in March.
    (275..306).contains(&day).then(|| (unix / 86_400 + (306 - day) as u64) * 86_400)
}
/// When Jerry's Workshop closes.
fn closes(unix: u64) -> Option<u64> {
    let winter = (calendar::day(unix) % 372 >= 341).then(|| calendar::month_ends(unix));
    december(unix).into_iter().chain(winter).max()
}
fn remind(host: &dyn ClientHost, y: &mut Years, now: u64) {
    // Not at once: the world is still coming.
    if now.saturating_sub(y.entered) < 15_000 {
        return;
    }
    let (game, unix) = (Game(host), hud::unix());
    if y.area == feasts::WORKSHOP && closes(unix).is_some_and(|at| at - unix <= 600) && due(&mut y.told, "pop_workshop", 700_000, now) {
        alert(host, "pop_workshop", "Jerry's Workshop", game.say("hql.year.closing"));
    }
    if y.kept.jerry > 0 && (HIDES..HIDES + 60).contains(&unix.saturating_sub(y.kept.jerry)) && due(&mut y.told, "pop_hiddenready", 120_000, now) {
        alert(host, "pop_hiddenready", "Jerrypocalypse", game.say("hql.year.again"));
    }
    if y.kept.city > 0 && unix >= y.kept.city && unix - y.kept.city < 3 * 86_400 && due(&mut y.told, "pop_city", 3_600_000, now) {
        alert(host, "pop_city", "City Project", game.say("hql.year.city_ready"));
    }
    if y.kept.stonks > unix && y.kept.stonks - unix <= 60 && due(&mut y.told, "pop_stonk", 120_000, now) {
        alert(host, "pop_stonk", "Stonks Auction", game.say("hql.year.stonks_end"));
    }
    if hunt(unix).is_some() {
        if y.kept.hunt != year(unix) {
            (y.kept.hunt, y.kept.rabbits) = (year(unix), [0; 2]);
        }
        if (0..6).all(|n| waits(n, y.kept.eggs[n], unix)) && due(&mut y.told, "pop_egg", 900_000, now) {
            alert(host, "pop_egg", "Hoppity's Hunt", game.say("hql.egg.all"));
        }
        if y.area == "Hub" && y.kept.shop != year(unix) && due(&mut y.told, "pop_hopshop", 3_600_000, now) {
            alert(host, "pop_hopshop", "Hoppity's Shop", game.say("hql.egg.shop"));
        }
    }
    if y.held == "SHINY_ORB" {
        let pig = ui().pets.out.as_ref().is_none_or(|o| o.name.contains("Pig"));
        if !pig && due(&mut y.told, "pig_pet", 300_000, now) {
            alert(host, "pop_pig", "Shiny Pig", game.say("hql.year.pig_pet"));
        }
    }
}
fn texts(host: &dyn ClientHost, y: &mut Years, feet: Point, now: u64) {
    let game = Game(host);
    let say = |key: &str| game.say(key);
    let (unix, open) = (hud::unix(), host.screen_menu().is_some());
    let mut out: [Vec<String>; feasts::TEXTS] = Default::default();
    let hub = y.area == "Hub";
    if hub {
        out[DIG] = carnival::follow(host, feet, &say);
        if carnival::there(feet) && y.kept.carnival == year(unix) && y.kept.goals.iter().any(|g| !g.1) {
            out[GOALS] = carnival::goal_lines(&y.kept.goals, &say);
        }
    }
    if y.area == feasts::WORKSHOP && let Some(at) = closes(unix) {
        out[CLOSES] = vec![format!("§c{}§7: §b{}", say("hql.year.closes"), time((at - unix) as f64))];
    }
    let past = unix.saturating_sub(y.kept.jerry);
    if y.kept.jerry > 0 && past < 1800 {
        let next = if past < HIDES { format!("§b{}", time((HIDES - past) as f64)) } else { format!("§a{}", say("hql.year.ready")) };
        out[JERRIES] = vec![format!("§a§lJerrypocalypse§7: {next}"), HIDDEN.iter().zip(y.kept.jerries).map(|((name, colour, _), n)| format!("§{colour}{name} {n}")).collect::<Vec<_>>().join(" §7- ")];
    }
    if y.kept.city > 0 && (hub || unix >= y.kept.city) && unix.saturating_sub(y.kept.city) < 3 * 86_400 {
        let next = if unix >= y.kept.city { format!("§a{}", say("hql.year.ready")) } else { format!("§b{}", time((y.kept.city - unix) as f64)) };
        out[CITY] = vec![format!("§eCity Project§7: {next}")];
    }
    if let Some(left) = y.kept.stonks.checked_sub(unix).filter(|l| *l > 0 && (hub || *l < 600)) {
        out[STONKS] = vec![format!("§eStonks Auction§7: §b{}", time(left as f64))];
        if y.kept.bid > 0 {
            out[STONKS].push(format!("§e{}§7: §6{} Coins", say("hql.year.bid"), long(y.kept.bid as f64)));
        }
    }
    // None is hidden in the Garden, whose own blocks take the place.
    if y.area != "Garden" {
        out[EGGS] = egg_lines(&y.kept, unix, &say);
    }
    let mut ui = ui();
    let ui = &mut *ui;
    if y.hauls.since(Kind::Orbs, 600_000, now) || crate::haul::paused(Some(Kind::Orbs)) {
        out[SPECIAL] = ui.hud.haul(&y.hauls, Kind::Orbs, on(host, "fest_total"), open, &ui.prices, &DATA, &say);
    } else if now < y.plays {
        out[SPECIAL] = vec![format!("§b§lYear of the Seal§7: §b{} Fishy Treats", long(y.kept.treats as f64)), format!("§e{}§7: §b{}", say("hql.year.best"), y.kept.bounces)];
    }
    for (n, lines) in out.into_iter().enumerate().skip(DIG) {
        ui.hud.fest[n] = lines;
    }
}

/// Hears a message of the chat.
pub fn hear(host: &dyn ClientHost, flat: &str) -> Fate {
    if !lockable(host) {
        return Fate::Stays;
    }
    let line = plain(flat);
    let (said, now, unix, game) = (line.trim(), host.millis(), hud::unix(), Game(host));
    carnival::hear(host, said);
    let mut y = years();
    let y = &mut *y;
    y.kept.goals.iter_mut().filter(|g| carnival::reached(&g.0, said)).for_each(|g| g.1 = true);
    if let Some(name) = said.strip_prefix("+1 Unique Gift given! To ") {
        y.kept.given.insert(name.trim_end_matches('!').to_owned());
    } else if let Some(name) = said.strip_prefix("☺ ").filter(|s| s.contains("Jerry")) {
        if let Some(n) = HIDDEN.iter().position(|h| name.contains(&format!("{} Jerry", h.0))) {
            y.kept.jerries[n] += 1;
            y.kept.jerry = unix;
            alert(host, "pop_hidden", &format!("{} Jerry", HIDDEN[n].0), game.say("hql.year.hidden"));
        }
    } else if let Some(rest) = said.strip_prefix("Successfully placed your Stonk bid of ") {
        y.kept.bid = plots::number(rest.trim_end_matches('!').trim_end_matches(" Coins")).unwrap_or(0.0) as u64;
    } else if let Some(rest) = said.strip_prefix("Successfully increased your Stonk bid by ") {
        y.kept.bid += plots::number(rest.trim_end_matches('!').trim_end_matches(" Coins")).unwrap_or(0.0) as u64;
    } else if said.starts_with("There are no hidden Chocolate Rabbit Eggs nearby!") {
        (0..6).filter(|n| waits(*n, 0, unix)).for_each(|n| y.kept.eggs[n] = unix);
    } else if let Some(n) = meal(said) {
        if said.contains("You found a Chocolate") || said.contains("already collected") {
            y.kept.eggs[n] = unix;
            y.guess = None;
        }
    } else if let Some(name) = said.strip_prefix("HOPPITY'S HUNT You found ") {
        y.rabbit = Some(name.trim_end_matches('!').to_owned());
        if on(host, "egg_short") {
            return Fate::Goes;
        }
    } else if let Some((new, rest)) = said.strip_prefix("NEW RABBIT! ").map(|r| (true, r)).or_else(|| said.strip_prefix("DUPLICATE RABBIT! ").map(|r| (false, r))) {
        y.kept.rabbits[usize::from(!new)] += 1;
        if let Some(name) = y.rabbit.take().filter(|_| on(host, "egg_short")) {
            return Fate::Becomes(format!("§d§lHOPPITY §f{name} {} §6{rest}", if new { "§a§lNEW" } else { "§8§lDUPLICATE" }));
        }
    } else if said.contains("✆ Hoppity ✆") {
        if due(&mut y.told, "pop_hopcall", 10_000, now) {
            alert(host, "pop_hopcall", "✆ Hoppity ✆", game.say("hql.egg.calls"));
        }
    } else if said.contains("Bouncy Beach Ball") && said.contains(" Fishy Treats") {
        let numbers: Vec<u64> = said.split(|c: char| !(c.is_ascii_digit() || c == ',')).filter_map(|n| n.replace(',', "").parse().ok()).collect();
        if let [bounces, .., earned] = numbers[..] {
            y.kept.treats += earned;
            y.kept.bounces = y.kept.bounces.max(bounces);
            y.plays = now + 60_000;
        }
    } else if said.starts_with("BOUNCE BONANZA!") {
        y.plays = now + 120_000;
    } else if said.starts_with("SHINY! The orb is charged!") {
        y.pigs = now + 60_000;
        alert(host, "pop_pig", "Shiny Pig", game.say("hql.year.orb"));
    } else if let Some(given) = orb(said) {
        y.hauls.add(Kind::Orbs, RUNS, 1, now);
        y.hauls.add(Kind::Orbs, "Coins", -ORB_COSTS, now);
        y.hauls.add(Kind::Orbs, "Shiny Token", 1, now);
        given.iter().for_each(|(name, n)| y.hauls.add(Kind::Orbs, name, *n, now));
    } else if said.starts_with("Your Shiny Orb and associated pig expired") {
        alert(host, "pop_pig", "Shiny Pig", game.say("hql.year.orb_gone"));
    } else if said == "This person has had too much cake today!" {
        y.full.extend(y.clicked.take().filter(|c| now.saturating_sub(c.1) < 1500).map(|c| c.0));
    }
    Fate::Stays
}
/// Someone was clicked: a command to send in its place, when there is one.
pub fn clicks(host: &dyn ClientHost, entity: EntityRef) -> Option<String> {
    let at = entity.position(host)?;
    if let Ok(mut y) = YEARS.try_lock() && y.held.starts_with("SLICE_OF_") {
        y.clicked = entity.name(host).map(|n| (plain(&n), host.millis()));
    }
    carnival::again(host, at)
}

/// Reads the body of a packet of particles: the way the Egglocator shows.
pub fn puffs(host: &dyn ClientHost, body: &[u8]) {
    let Ok(mut y) = YEARS.try_lock() else { return };
    let (y, now) = (&mut *y, host.millis());
    if y.seeks == 0 || now.saturating_sub(y.seeks) > 5000 || !on(host, "egg_guess") {
        return;
    }
    let id = *HAPPY.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| {
        let list = Identifier::parse("minecraft:particle_type").ok();
        list.zip(Identifier::parse("minecraft:happy_villager").ok()).and_then(|(list, name)| host.registry_protocol_id(&list, &name)).unwrap_or(-1)
    });
    let Some(puff) = diana::Puff::read(body, &[id, -1, -1, -1, -1]).filter(|p| p.count == 1 && p.speed == 0.0) else { return };
    let Some(feet) = own_feet(host) else { return };
    if now.saturating_sub(y.puffed) > 1000 && diana::far(feet, puff.at) < 5.0 {
        y.trail.clear();
    }
    let near = match y.trail.last() {
        Some(last) => diana::far(*last, puff.at) <= 3.0 && *last != puff.at,
        None => diana::far(feet, puff.at) < 5.0,
    };
    if !near || y.trail.len() > 200 {
        return;
    }
    y.puffed = now;
    y.trail.push(puff.at);
    if y.trail.len() >= 5 && let Some(end) = diana::rough(&y.trail) {
        let end = end.map(|n| f64::from(n) + 0.5);
        let known = y.spots.1.iter().map(|s| s.map(|n| f64::from(n) + 0.5)).min_by(|a, b| diana::far(*a, end).total_cmp(&diana::far(*b, end)));
        y.guess = Some((known.filter(|k| diana::far(*k, end) < 6.0).unwrap_or(end), now));
    }
}
fn guessed(y: &Years, now: u64, from: Point) -> Option<Point> {
    let (at, since) = y.guess?;
    (now.saturating_sub(since) < 120_000 && diana::far(at, from) > 2.5).then_some(at)
}
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    carnival::mark(host, event);
    let Ok(y) = YEARS.try_lock() else { return };
    let camera = event.view.camera;
    let look = host.camera().map(|t| etherwarp::look([t.yaw, t.pitch]));
    let mut lines = Vec::new();
    for (entity, rgb, tall) in &y.marks {
        let Some([x, at, z]) = entity.position(host) else { continue };
        // A name stands over its mob.
        let [from, to] = if *tall > 0.0 { [at - tall, at] } else { [at, at - tall] };
        lines.extend(edges([x - 0.45, from, z - 0.45], [x + 0.45, to, z + 0.45], *rgb, WorldDepth::Tested));
    }
    if let Some(at) = guessed(&y, host.millis(), camera) {
        lines.extend(edges(at.map(|n| n - 0.5), at.map(|n| n + 0.5), 0xFF_55FF, WorldDepth::Tested));
        lines.extend(look.map(|look| tracer(camera, look, at, 0xFF_55FF)));
    }
    if let Some(at) = y.orb {
        lines.extend(edges(at.map(|n| n - 0.4), at.map(|n| n + 0.4), 0xFF_55FF, WorldDepth::Tested));
        lines.extend(look.map(|look| tracer(camera, look, at, 0xFF_55FF)));
    }
    if let Some(feet) = own_feet(host) {
        for ball in y.balls.values() {
            let Some(at) = lands(&ball.path, feet[1]) else { continue };
            let (away, r) = ((at[0] - feet[0]).hypot(at[2] - feet[2]), if ball.giant { 1.2 } else { 0.5 });
            let rgb = if away < r { 0x55_FF55 } else if away < 2.0 * r + 0.5 { 0xFF_AA00 } else { 0xFF_5555 };
            lines.extend(edges([at[0] - r, at[1], at[2] - r], [at[0] + r, at[1] + 0.2, at[2] + r], rgb, WorldDepth::Tested));
        }
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if !lockable(host) {
        return;
    }
    carnival::names(host, draw);
    let (Ok(y), Some(camera)) = (YEARS.try_lock(), host.camera()) else { return };
    let eye: Point = std::array::from_fn(|n| camera.position[n]);
    let mut write = |label: &str, at: Point, rgb: u32| {
        if let Some([x, y]) = host.project(at).map(|p| paint::on_screen(p, draw.size())) {
            draw.text(label, [(x - draw.text_width(label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | rgb, true);
        }
    };
    if let Some([x, h, z]) = guessed(&y, host.millis(), eye) {
        write(&format!("Egg {:.0}m", diana::far([x, h, z], eye)), [x, h + 1.0, z], 0xFF_55FF);
    }
    for ball in y.balls.values() {
        if let Some([x, h, z]) = ball.path.last() {
            write(&ball.bounces.to_string(), [*x, h + 2.4, *z], 0x55_FFFF);
        }
    }
}

/// Reads the menus of the events, and draws over them what serves there.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: Rect, ui: &crate::ui::Ui) {
    let (Some(menu), Ok(mut y), true) = (host.screen_menu(), YEARS.try_lock(), lockable(host)) else { return };
    let (y, now) = (&mut *y, host.millis());
    if y.menu.0 != title || now.saturating_sub(y.menu.1) >= OFTEN {
        y.menu = (title.to_owned(), now, look_in(host, y, menu, title, ui));
    }
    for (n, rgb) in &y.menu.2.frames {
        if let Some([x, y]) = host.screen_slot(*n).map(|[x, y]| [rect[0] + x, rect[1] + y]) {
            for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
                draw.fill(edge, 0xFF00_0000 | rgb);
            }
        }
    }
    if let Some((title, lines)) = &y.menu.2.panel {
        crate::woods::draw_deals(draw, lines, title, rect);
    }
}
fn look_in(host: &dyn ClientHost, y: &mut Years, menu: mod_api::MenuRef, title: &str, ui: &crate::ui::Ui) -> Sheet {
    let (game, unix) = (Game(host), hud::unix());
    if crate::own_menu(host).is_some() || title.is_empty() {
        return Sheet::default();
    }
    let stacks: Vec<_> = (0..54).map_while(|n| menu.slot(host, n)).collect();
    let items: Vec<Option<Vec<String>>> = stacks.iter().map(|s| s.as_ref().map(|s| game.lines(s).iter().map(|l| plain(l)).collect())).collect();
    let price = |name: &str| crate::haul::price(&DATA, &ui.prices, name);
    let coins = |n: f64| if n > 0.0 { format!("§6{}", brief(n)) } else { "§8?".to_owned() };
    match title {
        "Carnival Goals" => {
            let known: Vec<_> = stacks.iter().zip(&items).filter_map(|(s, l)| Some((s.as_ref()?.item().id(host).to_string(), l.clone()?))).collect();
            let goals = carnival::goals(&known);
            if !goals.is_empty() {
                (y.kept.goals, y.kept.carnival) = (goals, year(unix));
            }
            return Sheet::default();
        }
        "Bingo Card" if on(host, "bingo_tips") => {
            let each = items.iter().enumerate().filter_map(|(n, l)| Some((n, l.as_ref()?)));
            let open = each.filter(|(_, l)| !l.iter().any(|l| l.contains("GOAL REACHED")));
            return Sheet { frames: open.filter_map(|(n, l)| Some((n, HARD[BINGO[goal(l.first()?)?].1].1))).collect(), panel: None };
        }
        "Hoppity" => {
            y.kept.shop = year(unix);
            return Sheet::default();
        }
        "Stonks Auction" => {
            let all: Vec<String> = items.iter().flatten().flatten().cloned().collect();
            if let Some(left) = all.iter().find_map(|l| plots::seconds(l.trim().strip_prefix("Auction ends in ")?)) {
                let end = unix + left;
                // It is told to the minute: only a new one counts.
                if y.kept.stonks.abs_diff(end) > 90 {
                    if end > y.kept.stonks + 3600 {
                        y.kept.bid = 0;
                    }
                    y.kept.stonks = end;
                }
            }
            if let Some(bid) = all.iter().find_map(|l| l.trim().strip_prefix("Your current bid: ")) {
                y.kept.bid = plots::number(bid.trim_end_matches(" Coins")).unwrap_or(0.0) as u64;
            }
            let ranks = stonks(&all);
            if ranks.is_empty() || !on(host, "stonk_help") {
                return Sheet::default();
            }
            let best = ranks.iter().map(|r| r.2).fold(f64::INFINITY, f64::min);
            let lines = ranks.iter().map(|(rank, n, each)| (format!("§f{rank} §7x{n}"), format!("§{}{}", if *each <= best { 'a' } else { '6' }, brief(*each)))).collect();
            return Sheet { frames: Vec::new(), panel: Some((game.say("hql.year.per_stock"), lines)) };
        }
        "Lukas the Aquarist" if on(host, "seal_shop") => {
            let mut all: Vec<_> = items.iter().flatten().filter_map(|l| {
                let (name, n) = asked(l.first()?).unwrap_or_else(|| (crate::haul::bare(&l[0]), 1));
                let (worth, cost) = (price(&name) * n as f64, treats(&l[1..])?);
                (worth > 0.0 && cost > 0).then(|| (name, worth / cost as f64))
            }).collect();
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            let lines: Vec<_> = all.iter().enumerate().map(|(n, (name, each))| (format!("§{}{name}", if n == 0 { 'a' } else { 'f' }), coins(*each))).collect();
            return Sheet { frames: Vec::new(), panel: (!lines.is_empty()).then(|| (game.say("hql.year.per_treat"), lines)) };
        }
        "Witches Stew" if on(host, "witch_list") => {
            let stews = stews(&items);
            let mut had = HashMap::<String, f64>::new();
            for (_, id, n) in ui.sacks.items() {
                if let Some(item) = DATA.find(id) {
                    *had.entry(DATA.item(item).plain_name().to_owned()).or_default() += n;
                }
            }
            for stack in host.local_inventory().unwrap_or_default().iter().flatten() {
                *had.entry(crate::haul::bare(game.lines(stack).first().map_or("", |l| l))).or_default() += f64::from(stack.count());
            }
            let has = |(name, n): &(String, u64)| had.get(name).copied().unwrap_or(0.0) >= *n as f64;
            let frames = stews.iter().map(|(n, eaten, wants)| (*n, if *eaten { 0x55_FF55 } else if wants.iter().all(has) { 0xFF_FF55 } else { 0xFF_5555 })).collect();
            let lines: Vec<_> = blend(stews.iter().filter(|s| !s.1).flat_map(|s| s.2.clone())).into_iter().map(|(name, n)| {
                let own = had.get(&name).copied().unwrap_or(0.0);
                (format!("§{}{name}", if own >= n as f64 { 'a' } else { 'f' }), format!("§7{}/{}", long(own.min(n as f64)), long(n as f64)))
            }).collect();
            return Sheet { frames, panel: (!lines.is_empty()).then(|| (game.say("hql.year.stew"), lines)) };
        }
        _ => {}
    }
    if let Some((wants, parts, next)) = project(&items) {
        y.kept.city = match next {
            Some(0) => y.kept.city.min(unix).max(1),
            // To the minute, not written again each time.
            Some(left) if y.kept.city.abs_diff(unix + left) > 90 => unix + left,
            Some(_) => y.kept.city,
            None => 0,
        };
        if next == Some(0) && unix - y.kept.city > 86_400 {
            y.kept.city = unix;
        }
        if !on(host, "city_list") {
            return Sheet::default();
        }
        let mut lines: Vec<_> = wants.iter().map(|(name, n)| (format!("§f{name} §7x{}", long(*n as f64)), coins(price(name) * *n as f64))).collect();
        if lines.len() > 1 {
            lines.push(("§6Total".into(), coins(wants.iter().map(|(name, n)| price(name) * *n as f64).sum())));
        }
        return Sheet { frames: parts.into_iter().map(|n| (n, 0xFF_FF55)).collect(), panel: (!lines.is_empty()).then(|| ("City Project".into(), lines)) };
    }
    carnival::sheet(host, title, &items).unwrap_or_default()
}