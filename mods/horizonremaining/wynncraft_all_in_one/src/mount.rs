//! What to feed each mount in the stable's menu. It only shows; feeding is the player's.
//! After WynnExtras' mount helper (GPL-3.0).
use crate::feeds::clean;
use crate::live::clock;
use crate::paint::{GOLD, GREY, WHITE};
use crate::settings::{number, on};
use mod_api::{ClientHost, DrawContext};

const STATS: [&str; 8] = ["Speed", "Acceleration", "Altitude", "Energy", "Handling", "Toughness", "Boost", "Training"];
/// Each material's last word and which of `GAINS` it gives each stat, 0 for nothing.
const MATERIALS: [(&str, [usize; 8]); 8] = [
    ("Ingot", [0, 0, 0, 4, 0, 5, 0, 0]),
    ("Gem", [2, 0, 0, 1, 0, 0, 0, 3]),
    ("Plank", [1, 3, 0, 0, 0, 2, 0, 0]),
    ("Paper", [0, 0, 5, 0, 0, 0, 4, 0]),
    ("String", [0, 1, 0, 0, 2, 0, 3, 0]),
    ("Grains", [5, 0, 4, 0, 0, 0, 0, 0]),
    ("Oil", [0, 0, 1, 0, 3, 0, 0, 2]),
    ("Meat", [0, 4, 0, 5, 0, 0, 0, 0]),
];
const LEVELS: [u32; 14] = [1, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 105, 110, 115];
/// By level: the two gains of a material with three stats, its third, then those of one with two.
const GAINS: [[i32; 5]; 14] = [
    [2, 4, 6, 4, 8],
    [2, 5, 8, 5, 10],
    [3, 6, 9, 5, 12],
    [3, 6, 11, 6, 14],
    [3, 7, 12, 6, 16],
    [4, 8, 14, 7, 18],
    [4, 9, 15, 8, 20],
    [4, 10, 17, 8, 22],
    [4, 10, 18, 9, 24],
    [5, 11, 20, 9, 26],
    [5, 12, 21, 10, 28],
    [5, 12, 22, 10, 29],
    [5, 13, 23, 11, 30],
    [5, 13, 23, 11, 31],
];
/// What each profession's material of a level is called: mined, chopped, farmed and fished.
const NAMES: [[&str; 14]; 4] = [
    ["Copper", "Granite", "Gold", "Sandstone", "Iron", "Silver", "Cobalt", "Kanderstone", "Diamond", "Molten", "Voidstone", "Dernic", "Titanium", "Cinnabar"],
    ["Oak", "Birch", "Willow", "Acacia", "Spruce", "Jungle", "Dark", "Light", "Pine", "Avo", "Sky", "Dernic", "Maple", "Redwood"],
    ["Wheat", "Barley", "Oat", "Malt", "Hops", "Rye", "Millet", "Decay", "Rice", "Sorghum", "Hemp", "Dernic", "Jute", "Heather"],
    ["Gudgeon", "Trout", "Salmon", "Carp", "Icefish", "Piranha", "Koi", "Gylia", "Bass", "Molten", "Starfish", "Dernic", "Sturgeon", "Mahseer"],
];
/// First slots of the menu's rows; the food lies two to eight further.
const ROWS: [usize; 5] = [9, 18, 27, 36, 45];
const FOOD: std::ops::Range<usize> = 2..9;

type Eight = [i32; 8];
/// A material and how good it is, as places in the lists.
type Food = (usize, usize);

pub fn is_stable(title: &str) -> bool {
    title.contains("\u{CFFED}\u{E058}")
}

fn name((material, level): Food) -> String {
    format!("{} {}", NAMES[material / 2][level], MATERIALS[material].0)
}

fn gain((material, level): Food) -> Eight {
    MATERIALS[material].1.map(|which| if which == 0 { 0 } else { GAINS[level][which - 1] })
}

fn food(item: &str) -> Option<Food> {
    let words: Vec<&str> = item.split_whitespace().collect();
    let material = MATERIALS.iter().position(|(kind, _)| words.contains(kind))?;
    let level = NAMES[material / 2].iter().position(|name| words.contains(name))?;
    Some((material, level))
}

/// `Speed 10/20 (30)`: the stat, what it is, may become now and may ever become.
fn stat(line: &str) -> Option<(usize, [i32; 3])> {
    let line = clean(line).replace("Jump Height", "Altitude");
    let stat = STATS.iter().position(|stat| line.contains(stat))?;
    let numbers: Vec<i32> = line.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
    (line.contains('/') && line.contains('(')).then_some(())?;
    Some((stat, *numbers.first_chunk::<3>()?))
}

/// `Feeding in 1h 2m 3s`
fn left(lore: &[String], what: &str) -> Option<u64> {
    let line = lore.iter().map(|line| clean(line)).find(|line| line.contains(what))?;
    let (_, rest) = line.split_once(what)?;
    let part = |word: &str| {
        let (number, unit) = word.split_at_checked(word.len().checked_sub(1)?)?;
        let seconds = match unit {
            "h" => 3600,
            "m" => 60,
            "s" => 1,
            _ => return None,
        };
        Some(number.parse::<u64>().ok()? * seconds)
    };
    Some(rest.split_whitespace().map_while(part).sum()).filter(|seconds| *seconds > 0)
}

/// The fewest materials of a level that fill `need`, those that help most first.
fn least(need: Eight, level: usize) -> Vec<Food> {
    const MOST_STEPS: u32 = 20_000;
    struct Search {
        gains: [Eight; 8],
        best: Vec<usize>,
        steps: u32,
    }
    impl Search {
        fn go(&mut self, need: Eight, taken: &mut Vec<usize>) {
            // The stat that needs the most food says how much more there must be at least.
            let most = |stat: usize| self.gains.iter().map(|g| g[stat]).max().unwrap_or(1).max(1);
            let worst = (0..8).map(|stat| ((need[stat].max(0) + most(stat) - 1) / most(stat), stat)).max();
            let Some((more, stat)) = worst else { return };
            if more == 0 {
                if taken.len() < self.best.len() {
                    self.best.clone_from(taken);
                }
                return;
            }
            self.steps += 1;
            if taken.len() + more as usize >= self.best.len() || self.steps > MOST_STEPS {
                return;
            }
            let useful = |m: usize| (0..8).map(|s| self.gains[m][s].min(need[s].max(0))).sum::<i32>();
            let mut choices: Vec<usize> = (0..8).filter(|m| self.gains[*m][stat] > 0).collect();
            choices.sort_by_key(|m| std::cmp::Reverse(useful(*m)));
            for material in choices {
                taken.push(material);
                let rest = std::array::from_fn(|s| need[s] - self.gains[material][s]);
                self.go(rest, taken);
                taken.pop();
            }
        }
    }
    let gains = std::array::from_fn(|m| gain((m, level)));
    // One by one is always enough, so it is the first thing to beat.
    let mut search = Search { gains, best: vec![0; 1 + need.iter().map(|n| n.max(&0)).sum::<i32>() as usize], steps: 0 };
    search.go(need, &mut Vec::new());
    let mut order = Vec::new();
    let mut need = need;
    while !search.best.is_empty() {
        let useful = |m: usize| (0..8).map(|s| gains[m][s].min(need[s].max(0))).sum::<i32>();
        let next = (0..search.best.len()).max_by_key(|i| useful(search.best[*i])).unwrap_or(0);
        let material = search.best.swap_remove(next);
        need = std::array::from_fn(|s| need[s] - gains[material][s]);
        order.push((material, level));
    }
    order
}

/// Minutes a meal takes when the stats may reach `limits`.
fn minutes(limits: &Eight) -> u64 {
    match (limits.iter().sum::<i32>() + 7) / 8 {
        ..=10 => 1,
        11 | 12 => 5,
        13 => 15,
        14 => 30,
        15 => 60,
        n @ 16..=19 => (n as u64 - 14) * 60,
        _ => 360,
    }
}

pub struct Plan {
    /// Free food slots with what to put there.
    puts: Vec<(usize, Food)>,
    lines: Vec<String>,
}

/// A slot as its name and lore.
pub type Held = (String, Vec<String>);

/// `level` is the materials' level, 0 for the best the mount's stats allow.
pub fn plans(slots: &[Option<Held>], level: u32) -> Vec<Plan> {
    ROWS.iter().filter_map(|row| plan(slots, *row, level)).collect()
}

fn plan(slots: &[Option<Held>], row: usize, level: u32) -> Option<Plan> {
    let (mount, lore) = slots.get(row)?.as_ref()?;
    let mut stats = [None; 8];
    for (stat, values) in lore.iter().filter_map(|line| stat(line)) {
        stats[stat] = Some(values);
    }
    let stats: Vec<[i32; 3]> = stats.into_iter().collect::<Option<_>>()?;
    let level = if level > 0 { level } else { stats.iter().map(|s| s[0]).max().unwrap_or(1).max(1) as u32 };
    let level = LEVELS.iter().rposition(|l| *l <= level).unwrap_or(0);
    let slot = |i: usize| slots.get(row + i).and_then(Option::as_ref);
    let given: Vec<Food> = FOOD.filter_map(|i| food(&clean(&slot(i)?.0))).collect();
    let mut limits: Eight = std::array::from_fn(|i| stats[i][1]);
    let feed = |limits: &mut Eight, food: Food| {
        for ((limit, more), stat) in limits.iter_mut().zip(gain(food)).zip(&stats) {
            *limit = (*limit + more).min(stat[2]);
        }
    };
    let full = |limits: &Eight| limits.iter().zip(&stats).all(|(limit, stat)| *limit >= stat[2]);
    let done = full(&limits);
    let begun = left(lore, "Feeding in");
    let mut seconds = 0;
    let mut queued = None;
    for (i, food) in given.iter().enumerate() {
        seconds += begun.filter(|_| i == 0).unwrap_or(minutes(&limits) * 60);
        feed(&mut limits, *food);
        queued = Some(seconds);
    }
    let foods = least(std::array::from_fn(|i| stats[i][2] - limits[i]), level);
    let free: Vec<usize> = FOOD.filter(|i| slot(*i).is_none_or(|(name, _)| food(&clean(name)).is_none() && !clean(name).to_lowercase().contains("lock"))).collect();
    for food in &foods {
        seconds += minutes(&limits) * 60;
        feed(&mut limits, *food);
    }
    let mut counts: Vec<(Food, u32)> = Vec::new();
    for food in &foods {
        match counts.iter_mut().find(|(known, _)| known == food) {
            Some((_, count)) => *count += 1,
            None => counts.push((*food, 1)),
        }
    }
    let status = if let Some(seconds) = left(lore, "Breeding in") {
        format!("breeding, {}", clock(seconds))
    } else if done {
        "ready to breed".to_owned()
    } else {
        match queued {
            Some(queued) => format!("refill {}, ready {}", clock(queued), clock(seconds)),
            None => format!("not feeding, needs {}", clock(seconds)),
        }
    };
    let mut lines = vec![clean(mount), format!("  {status}")];
    lines.extend(counts.into_iter().map(|(food, count)| format!("  {count}x {}", name(food))));
    Some(Plan { puts: free.into_iter().map(|i| row + i).zip(foods).collect(), lines })
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, plans: &[Plan], boxes: &[Option<[f32; 4]>], right: f32, y: f32) {
    const LINE: f32 = 10.0;
    if !on(host, "mounts") {
        return;
    }
    for (slot, (material, _)) in plans.iter().flat_map(|plan| &plan.puts) {
        if let Some([x, y, ..]) = boxes.get(*slot).copied().flatten() {
            let word = &MATERIALS[*material].0;
            crate::paint::outlined(draw, word, [x + 8.0, y + 8.0], 0.55, 0x80_FF80, 0.9);
        }
    }
    let lines: Vec<&String> = plans.iter().flat_map(|plan| &plan.lines).collect();
    let title = "Mounts";
    let width = lines.iter().map(|line| draw.text_width(line)).fold(draw.text_width(title), f32::max);
    let x = (right - width - 10.0).max(4.0);
    draw.fill([x - 4.0, y, width + 8.0, (lines.len() + 1) as f32 * LINE + 8.0], 0xE010_1218);
    draw.text(title, [x, y + 4.0], GOLD, true);
    for (i, line) in lines.iter().enumerate() {
        draw.text(line, [x, y + 4.0 + (i + 1) as f32 * LINE], if line.starts_with(' ') { GREY } else { WHITE }, true);
    }
}

pub fn level(host: &dyn ClientHost) -> u32 {
    number(host, "mount_food") as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(now: i32, limit: i32, most: i32) -> Option<Held> {
        let lore = STATS.iter().map(|stat| format!("\u{E000} {stat}  {now}/{limit} ( {most})")).collect();
        Some(("Swift Horse".to_owned(), lore))
    }

    #[test]
    fn food_fills_every_stat() {
        for level in 0..LEVELS.len() {
            let foods = least([30, 12, 7, 0, 25, 3, 18, 9], level);
            let mut need = [30, 12, 7, 0, 25, 3, 18, 9];
            for food in &foods {
                need = std::array::from_fn(|i| need[i] - gain(*food)[i]);
            }
            assert!(need.iter().all(|n| *n <= 0) && foods.len() <= 20, "{level}: {foods:?}");
        }
        assert!(least([0; 8], 3).is_empty());
        assert_eq!(least([0, 0, 0, 0, 0, 8, 0, 0], 0), [(0, 0)]);
    }

    #[test]
    fn names_tell_materials_apart() {
        assert_eq!((food("Copper Gem"), food("Dernic Oil"), food("Oak Paper x"), food("Copper Sword")), (Some((1, 0)), Some((6, 11)), Some((3, 0)), None));
        assert_eq!(name((7, 2)), "Salmon Meat");
        assert_eq!(left(&["Feeding in 1h 2m 3s".to_owned()], "Feeding in"), Some(3723));
    }

    #[test]
    fn what_was_fed_counts() {
        let mut slots: Vec<Option<Held>> = vec![None; 54];
        slots[9] = mount(5, 10, 14);
        let empty = plans(&slots, 0);
        assert_eq!((empty.len(), empty[0].puts[0].0), (1, 11));
        slots[11] = Some(("Copper Ingot".to_owned(), Vec::new()));
        let fed = plans(&slots, 0);
        assert!(fed[0].puts.iter().all(|(slot, _)| *slot != 11) && fed[0].lines[1].contains("refill"));
        slots[9] = mount(5, 14, 14);
        assert!(plans(&slots, 0)[0].lines[1].contains("ready to breed"));
    }
}
