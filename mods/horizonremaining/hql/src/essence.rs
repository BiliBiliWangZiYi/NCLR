//! The essence shops: what each upgrade still takes to be at its most, and what the bazaar asks
//! for that much essence. The costs are those of the NotEnoughUpdates item repository.

use crate::data::{brief, long, plain};
use crate::paint::{self, Painter, Rect};
use crate::price::Bazaar;
use crate::ui::{Action, World};

/// How often the open shop is read, in milliseconds.
pub const LOOK: u64 = 250;

/// Each shop: the essence, then every upgrade with what its levels cost. `100..500` goes up by
/// its first number, `100x10` is the same ten times.
const SHOPS: [(&str, &str); 11] = [
    ("Undead Essence", "Boss Luck:100,1000,10000,100000|Looting:1000,2000,3000,4000,5000|Help of the Fairies:100000|Health Essence:1000,2500,5000,10000,25000|Defense Essence:1000,4000,6000,8000,10000|Strength Essence:1000,4000,6000,8000,10000|Intelligence Essence:1000,4000,6000,8000,10000|Critical Essence:1000,3000,10000,20000,50000"),
    ("Wither Essence", "Forbidden Health:100,250,500,1000,1500|Forbidden Defense:100,250,500,1000,1500|Forbidden Intelligence:100,250,500,1000,1500|Forbidden Strength:100,250,500,1000,1500|Forbidden Speed:100,250|Forbidden Blessing:200..2000|Echos of the Lost:250,500,1000,2000,5000"),
    ("Dragon Essence", "One Punch:100..500|Recharge:100x10|Rageborn:125,250,500,1000,1500|Zealuck:150,500,1250,2000,3000|Ender Training:250,1250,5000|Infused Dragon:500,1500,2500,3500,4500|Two-Headed Strike:1500,2250,3250,4500,6500|Dragon Piper:5000|Unbridled Rage:1000,1500,2000,3000,5000"),
    ("Spider Essence", "Empowered Agility:50,75,100,150,250,400,750,1000,1750,2500|Vermin Control:100,500,1000,3000,5000|Bane:100,500,1000,3000,5000|Spider Training:250,1250,5000|Toxophilite:1000,1500,2000,3000,5000"),
    ("Ice Essence", "Cold Efficiency:1000,1500,2000,3000,5000|Cooled Forges:100,1000,2000,3000,5000|Frozen Skin:1000,1500,2000,3000,5000|Season of Joy:200,400,800,1500,2100,3000,3000,4000,4000,4000|Drake Piper:2000"),
    ("Crimson Essence", "Strongarm:1000,2000|Fresh Tools:200,400,600,800,1000|Headstart:100..500|Kuudra Master:5000|Fungus Fortuna:100..1000|Harena Fortuna:100..1000|Crimson Training:250,1250,5000|Wither Piper:500,750,1250,2000,3000"),
    ("Gold Essence", "Heart of Gold:1000,1500,2000,3000,5000|Treasure of the Earth:150,500,1250,2000,3000|Dwarven Training:250,1250,5000|Unbreaking:150,500,1250,2000,3000|Eager Miner:100..1000|Midas Lure:200..2000"),
    ("Diamond Essence", "Radiant Fisher:200..2000|Diamond in the Rough:1000,1500,2000,3000,5000|Rhinestone Infusion:100..1000|Under Pressure:125,250,500,1000,1500|High Roller:5000|Return to Sender:50,75,100,150,250,400,750,1000,1750,2500"),
    ("Forest Essence", "Trapped:100..500|Axed:5000|Extreme Pressure:100..1000|Lumberjack:125,250,500,1000,1500,2000,2500,3000,3500,4000|Tasty:125,250,500,1000,1500|Forest Training:250,1250,5000"),
    ("Fossil Essence", "Prehistorian:50..500|Resourceful:2500,5000,7500,10000,12500|Chilled To The Bone:200..2000|Dwarven Expertise:100..1000|Sleight Of Hand:2000|Cut Loose:500,1000,1500,2000,2500"),
    ("Safari Essence", "Critter Catcher:100..800|Critter Master:10000|Floortunate:200,400,600,800,1000|Fresh Footprints:50..500|Head Start:5000|Hunting Hotspot:200,400,600,800,1000|Thawing:50..500|Deep Diver:50..500|Quickdraw:50..500|Amateur Hour:50..500|Sparkling Specialist:10000|Eagle's Advantage:500,1000,1500,2000,2500"),
];
fn costs(text: &str) -> Vec<f64> {
    let number = |text: &str| text.parse().unwrap_or(0.0);
    if let Some((step, most)) = text.split_once("..") {
        let (step, most): (f64, f64) = (number(step), number(most));
        return (1..=(most / step) as u32).map(|n| f64::from(n) * step).collect();
    }
    if let Some((one, times)) = text.split_once('x') {
        return vec![number(one); times.parse().unwrap_or(0)];
    }
    text.split(',').map(number).collect()
}
/// The essence whose shop is titled `title`: its place among the shops.
pub fn titled(title: &str) -> Option<usize> {
    let name = title.trim().strip_suffix(" Shop")?;
    SHOPS.iter().position(|s| s.0 == name)
}
/// What the markets call it.
pub fn market(shop: usize) -> String {
    format!("ESSENCE_{}", SHOPS[shop].0.trim_end_matches(" Essence").to_uppercase())
}
/// "Forbidden Speed II" as its name and 2; no number is 1.
pub fn level(name: &str) -> (&str, usize) {
    let name = name.trim();
    let cut = name.rsplit_once(' ').and_then(|(name, sign)| Some((name.trim_end(), unroman(sign)?)));
    cut.unwrap_or((name, 1))
}
/// The number a sign such as "XIV" stands for.
pub fn unroman(sign: &str) -> Option<usize> {
    (1..40).find(|&n| crate::price::roman(n) == sign).map(|n| n as usize)
}

/// A shop as last seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    pub which: usize,
    /// The upgrades not at their most, and the essence they still take.
    pub left: Vec<(&'static str, f64)>,
    /// How much of it the player has.
    pub owned: f64,
    /// Whether the player went to the bazaar from here, and when it was last on screen.
    pub away: bool,
    pub seen: u64,
    /// When it was last read.
    pub looked: u64,
}
impl Shop {
    /// What the menu's items, name and description of each, say; `None` until they came.
    pub fn read(which: usize, items: &[Vec<String>], now: u64) -> Option<Self> {
        let (essence, list) = SHOPS[which];
        let mut shop = Self { which, left: Vec::new(), owned: 0.0, away: false, seen: now, looked: now };
        let mut some = false;
        let known: Vec<_> = list.split('|').filter_map(|u| u.split_once(':')).collect();
        for lines in items {
            let clean: Vec<_> = lines.iter().map(|l| plain(l)).collect();
            let Some((name, lore)) = clean.split_first() else { continue };
            if let Some(count) = lore.iter().find_map(|l| l.trim().strip_prefix(&format!("Your {essence}:")).map(str::to_owned)) {
                shop.owned = count.trim().replace(',', "").parse().unwrap_or(shop.owned);
            }
            let (name, next) = level(name);
            // "Catacombs Looting" is "Looting" in the list; the longest name that fits is the one.
            let found = known.iter().filter(|(known, _)| name == *known || name.ends_with(&format!(" {known}"))).max_by_key(|k| k.0.len());
            let Some((name, prices)) = found else { continue };
            some = true;
            if lore.iter().any(|l| l.contains("UNLOCKED")) {
                continue;
            }
            let prices = costs(prices);
            // What it says the next level costs is surer than the number in its name.
            let said = lore.iter().find_map(|l| l.trim().strip_suffix(essence)?.trim().replace(',', "").parse::<f64>().ok());
            let next = match said {
                Some(cost) if prices.get(next - 1) != Some(&cost) => prices.iter().position(|p| *p == cost).unwrap_or(next - 1),
                _ => next - 1,
            };
            let left: f64 = prices.iter().skip(next).sum();
            if left > 0.0 {
                shop.left.push((name, left));
            }
        }
        some.then_some(shop)
    }
    /// Whether it stays over a menu titled `title`: one of the bazaar's, right after the shop.
    pub fn follows(&self, title: &str, now: u64) -> bool {
        const MENUS: [&str; 8] = ["Bazaar", "➜", "How many", "How much", "Confirm", "Instant", "Order", "At what price"];
        self.away && now.saturating_sub(self.seen) < 60_000 && MENUS.iter().any(|m| title.contains(m))
    }
    pub fn essence(&self) -> &'static str {
        SHOPS[self.which].0
    }
    pub fn total(&self) -> f64 {
        self.left.iter().map(|l| l.1).sum()
    }

    /// The box left of the menu at `panel`, over it where there is no room; `cookie`: the bazaar can be opened from afar.
    pub fn draw(&self, p: &mut Painter<'_, Action>, world: &dyn World, panel: Rect, price: Option<Bazaar>, cookie: bool) {
        let each = price.map_or(0.0, |b| if b.buy > 0.0 { b.buy } else { b.sell });
        let money = |essence: f64| if each > 0.0 { brief(essence * each) } else { "?".into() };
        let (total, count) = (self.total(), self.left.len());
        let lines = if count == 0 { 1 } else { 1 + usize::from(self.owned > 0.0) };
        // Over the menu, as many columns as it takes to stay on the screen.
        let tall = |columns: usize| 19.0 + (count.div_ceil(columns) as f32 + lines as f32) * 9.0;
        let beside = panel[0] >= 100.0;
        let columns = if beside { 1 } else { (2..=3).find(|&n| tall(n) + 4.0 <= panel[1]).unwrap_or(3) };
        let wide = if beside { (panel[0] - 6.0).min(190.0).floor() } else { (columns as f32 * 118.0 + 6.0).max(panel[2]) };
        // Where it is narrow, the price alone.
        let sum = |label: String, essence: f64| {
            let line = |many: String| format!("§7{label} : {many}§6{} Coins", money(essence));
            let whole = line(format!("§f{} §7= ", long(essence)));
            if p.width(&plain(&whole)) <= wide - 10.0 { whole } else { line(String::new()) }
        };
        let mut foot = Vec::new();
        if count == 0 {
            foot.push(format!("§a{}", world.say("hql.essence.done")));
        } else {
            foot.push(sum(world.say("hql.essence.total"), total));
            if self.owned > 0.0 {
                foot.push(sum(world.say("hql.essence.missing"), (total - self.owned).max(0.0)));
            }
        }
        let high = tall(columns);
        let each_wide = ((wide - 6.0) / columns as f32).floor();
        // The list of items is at the right.
        let left = if beside { panel[0] - 3.0 - wide } else { (panel[0] + panel[2] - wide).min(panel[0] + (panel[2] - wide) / 2.0 + 10.0) }.max(2.0).floor();
        let top = if beside { panel[1] } else { (panel[1] - high - 3.0).max(1.0) };
        p.framed([left, top, wide, high], paint::ORANGE, paint::WINDOW);
        p.zone([left, top, wide, high], Action::Window);
        let whole = p.width(self.essence()) + 64.0 <= wide;
        p.text(if whole { self.essence() } else { self.essence().trim_end_matches(" Essence") }, left + 5.0, top + 4.0, paint::ORANGE);
        let button = [left + wide - 54.0, top + 2.0, 51.0, 12.0];
        if cookie {
            p.button(button, "Bazaar", false, Action::Bazaar(self.essence()));
        } else {
            p.disabled(button, "Bazaar");
        }
        let rows = count.div_ceil(columns);
        for (n, (name, essence)) in self.left.iter().enumerate() {
            let (x, y) = (left + 5.0 + (n / rows.max(1)) as f32 * each_wide, top + 16.0 + (n % rows.max(1)) as f32 * 9.0);
            let cost = money(*essence);
            let room = each_wide - 8.0 - p.width(&cost);
            let name = p.fit(name, room);
            p.text(&name, x, y, paint::WHITE);
            p.text(&cost, x + each_wide - 5.0 - p.width(&cost), y, paint::GOLD);
        }
        for (n, line) in foot.iter().enumerate() {
            p.rich(line, left + 5.0, top + 17.0 + (rows + n) as f32 * 9.0, wide - 8.0);
        }
        if !cookie && p.hover(button) {
            let line = paint::styled(&format!("§c{}", world.say("hql.essence.cookie")));
            let _ = p.draw.gui_tooltip(&[line], p.mouse);
        }
    }
}
/// Whether the player list's foot says the booster cookie is active; so it is taken when it says nothing.
pub fn cookie(foot: &str) -> bool {
    let foot = plain(foot);
    let after = foot.split_once("Cookie Buff").map_or("", |f| f.1);
    !after.trim_start().to_lowercase().starts_with("not active")
}
