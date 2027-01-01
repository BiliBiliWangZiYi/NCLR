//! What each tab of `/pv` shows.

use super::*;

/// The collections of each skill: those that take the same amounts, and these amounts.
const COLLECTIONS: [(&str, &str, &str); 6] = [
    ("Farming", "golden_hoe", "INK_SACK:3=75 200 500 2000 5000 10000 20000 50000 100000|MOONFLOWER DOUBLE_PLANT WILD_ROSE=1000 5000 10000 25000 100000 250000 500000 1000000|CARROT_ITEM=100 250 500 1750 5000 10000 25000 50000 100000|CACTUS=100 250 500 1000 2500 5000 10000 25000 50000|RAW_CHICKEN MUTTON=50 100 250 1000 2500 5000 10000 25000 50000 100000|SUGAR_CANE=100 250 500 1000 2000 5000 10000 20000 50000|PUMPKIN=40 100 250 1000 2500 5000 10000 25000 50000 100000 250000|WHEAT=50 100 250 500 1000 2500 10000 15000 25000 50000 100000|SEEDS=50 100 250 1000 2500 5000 25000|MUSHROOM_COLLECTION RABBIT PORK FEATHER=50 100 250 1000 2500 5000 10000 25000 50000|NETHER_STALK=50 100 250 1000 2500 5000 10000 25000 50000 75000 100000 250000|MELON=250 500 1250 5000 15000 25000 50000 100000 250000|POTATO_ITEM=100 200 500 1750 5000 10000 25000 50000 100000|LEATHER=50 100 250 500 1000 2500 5000 10000 25000 50000 100000"),
    ("Mining", "stone_pickaxe", "INK_SACK:4=250 500 1250 5000 12500 25000 50000 125000 250000|REDSTONE=100 250 750 1500 2500 5000 25000 100000 250000|UMBER TUNGSTEN GLACITE=100 1000 5000 10000 25000 50000 100000 250000 500000|COAL COPPER_INGOT QUARTZ SAND IRON_INGOT DIAMOND COBBLESTONE GOLD_INGOT EMERALD=50 100 250 1000 2500 5000 10000 25000 50000|MYCEL=50 500 750 1000 2500 10000 15000 25000 50000 100000|ENDER_STONE=50 100 250 1000 2500 5000 10000 15000 25000 50000|GEMSTONE_COLLECTION=100 250 1000 2500 5000 25000 100000 250000 500000 1000000 2000000|OBSIDIAN=50 100 250 1000 2500 5000 10000 25000 50000 100000|GLOWSTONE_DUST=50 100 1000 2500 5000 10000 25000|GRAVEL=50 100 250 1000 2500 5000 10000 15000 50000|HARD_STONE=50 1000 5000 50000 150000 300000 1000000|MITHRIL_ORE=50 250 2500 10000 50000 100000 250000 500000 1000000|SAND:1=50 500 2500 10000 15000 25000 50000 100000|ICE=50 100 250 500 1000 5000 10000 50000 100000 250000 500000|SULPHUR_ORE=200 1000 2500 5000 10000 15000 25000 50000 100000|NETHERRACK=50 250 500 1000 5000"),
    ("Combat", "stone_sword", "ENDER_PEARL=50 250 1000 2500 5000 10000 15000 25000 50000|CHILI_PEPPER=10 25 75 250 500 1000 2500 5000 10000|SLIME_BALL SULPHUR SPIDER_EYE STRING=50 100 250 1000 2500 5000 10000 25000 50000|MAGMA_CREAM BLAZE_ROD=50 250 1000 2500 5000 10000 25000 50000|GHAST_TEAR=20 250 1000 2500 5000 10000 25000|ROTTEN_FLESH=50 100 250 1000 2500 5000 10000 25000 50000 100000|BONE=50 100 250 500 1000 5000 10000 25000 50000 150000"),
    ("Foraging", "jungle_sapling", "LOG LOG:1 LOG:2 LOG_2:1 LOG_2 LOG:3=50 100 250 500 1000 2000 5000 10000 25000|MANGROVE_LOG FIG_LOG=500 1000 2500 5000 10000 25000 50000 100000 150000|HELIX_LOG=500 1000 2500 5000 10000 25000 50000 100000 250000|SEA_LUMIES=25 50 100 250 500 750 1000 2500 5000 10000|RUBY_VEILSHROOM=25 100 250 500 1000 2500 5000 10000 25000|VINESAP TENDER_WOOD=10 25 50 100 200 400 600 800 1000|LUSHLILAC=25 50 100 250 500|HONEYCOMB=50 200 500 1000 2000 5000 10000 20000 50000"),
    ("Fishing", "fishing_rod", "RAW_FISH SPONGE=25 50 100 250 500 1000 2500 5000 10000|RAW_FISH:1=20 50 100 250 500 1000 2500 5000 10000|RAW_FISH:2=10 25 50 100 200 400 800 1600 4000|RAW_FISH:3=20 50 100 150 400 800 2400 4800 9000|WATER_LILY=50 100 250 500 1000 2500 5000 10000 25000|PRISMARINE_SHARD PRISMARINE_CRYSTALS=25 50 75 100 200 400 800|INK_SACK=20 40 100 200 400 800 1500 2500 4000|LOTUS=25 100 250 1000 2500 5000 10000 25000 50000 100000 250000|MAGMA_FISH=20 100 500 1000 5000 15000 30000 50000 75000 100000 250000 500000|CLAY_BALL=25 100 250 500 1000 2500 5000 10000 25000"),
    ("Rift", "mycelium", "WILTED_BERBERIS=20 60 140 400|METAL_HEART=1 10 25 50 100|CADUCOUS_STEM=20 60 150 500|AGARICUS_CAP=20 60 100 200|HEMOVIBE=50 250 1000 2500 5000 10000 25000 50000 100000|HALF_EATEN_CARROT=50 400 1000 3500|TIMITE=25 50 100 250 500 750"),
];
/// The perks of the two trees: name, column, line from the top, highest level and the powder it takes.
const MOUNTAIN: &str = "mining_speed 3 9 50 M|mining_speed_boost 1 8 1 M|precision_mining 2 8 1 M|mining_fortune 3 8 50 M|titanium_insanium 4 8 50 M|pickobulus 5 8 1 M|luck_of_the_cave 1 7 45 M|efficient_miner 3 7 100 M|quick_forge 5 7 20 M|sky_mall 0 6 1 M|old_school 1 6 20 G|professional 2 6 140 G|mole 3 6 200 G|gem_lover 4 6 20 G|seasoned_mineman 5 6 100 G|front_loaded 6 6 1 G|daily_grind 1 5 1 L|core_of_the_mountain 3 5 10 -|daily_powder 5 5 1 G|anomalous_desire 0 4 1 G|blockhead 1 4 20 G|subterranean_fisher 2 4 40 G|keep_it_cool 3 4 50 G|lonesome_miner 4 4 45 G|great_explorer 5 4 20 G|maniac_miner 6 4 1 G|speedy_mineman 1 3 50 G|powder_buff 3 3 50 G|fortunate_mineman 5 3 50 G|miners_blessing 0 2 1 L|no_stone_unturned 1 2 50 L|strong_arm 2 2 100 L|steady_hand 3 2 100 L|warm_heart 4 2 50 L|surveyor 5 2 20 L|mineshaft_mayhem 6 2 1 L|metal_head 1 1 20 L|rags_to_riches 3 1 50 L|eager_adventurer 5 1 100 L|gemstone_infusion 0 0 1 L|crystalline 1 0 50 L|gifts_from_the_departed 2 0 100 L|mining_master 3 0 10 L|dead_mans_chest 4 0 50 L|vanguard_seeker 5 0 50 L|sheer_force 6 0 1 L";
const FOREST: &str = "sweep 3 7 50 F|damage_boost 1 6 1 F|luck_of_the_forest 2 6 40 F|foraging_fortune 3 6 50 F|collector 4 6 50 F|axe_toss 5 6 1 F|deep_waters 1 5 50 F|hunters_luck 3 5 50 F|galateas_might 5 5 50 F|lottery 0 4 1 F|foraging_madness 1 4 1 F|iron_lungs 2 4 50 F|250_gifts 3 4 40 F|daily_wishes 4 4 100 F|early_bird 5 4 1 F|precision_cutting 6 4 1 F|tree_whisperer 1 3 1 F|center_of_the_forest 3 3 5 -|free_trial 5 3 1 F|homing_axe 0 2 1 F|forest_fisher 1 2 40 F|strength_boost 2 2 50 F|starlyn_supreme 3 2 100 F|speed_boost 4 2 50 F|efficient_forager 5 2 100 F|maniac_slicer 6 2 1 F|half_empty 1 1 25 F|ricochet 3 1 10 F|half_full 5 1 25 F|monster_hunter 0 0 1 F|forest_speed 1 0 50 F|essence_fortune 2 0 50 F|timber 3 0 10 F|two_for_one 4 0 100 F|forest_strength 5 0 50 F|beekeeper 6 0 1 F";
const STEP: f32 = 21.0;

/// The crops, their icon, and how the milestones of each go up.
const CROPS: [(&str, &str); 13] = [
    ("WHEAT", "x1"), ("CARROT_ITEM", "own"), ("POTATO_ITEM", "own"), ("PUMPKIN", "x1"), ("MELON", "x5"), ("SUGAR_CANE", "x2"), ("CACTUS", "x2"),
    ("INK_SACK:3", "x3"), ("NETHER_STALK", "x3"), ("MUSHROOM_COLLECTION", "x1"), ("DOUBLE_PLANT", "x1"), ("MOONFLOWER", "x1"), ("WILD_ROSE", "x2"),
];
const PLOTS: &str = "expert_1 advanced_1 advanced_2 advanced_3 expert_2 advanced_4 intermediate_1 beginner_1 intermediate_2 advanced_5 advanced_6 beginner_2 - beginner_3 advanced_7 advanced_8 intermediate_3 beginner_4 intermediate_4 advanced_9 expert_3 advanced_10 advanced_11 advanced_12 expert_4";
const MEDALS: [(&str, &str, &str); 5] =
    [("bronze", "§c", "copper_ingot"), ("silver", "§f", "iron_ingot"), ("gold", "§6", "gold_ingot"), ("platinum", "§3", "prismarine_crystals"), ("diamond", "§b", "diamond")];
const FISH: [&str; 18] = [
    "sulphur_skitter", "obfuscated_fish_1", "steaming_hot_flounder", "gusher", "blobfish", "obfuscated_fish_2", "slugfish", "flyfish", "obfuscated_fish_3",
    "lava_horse", "mana_ray", "volcanic_stonefish", "vanille", "skeleton_fish", "moldfin", "soul_fish", "karate_fish", "golden_fish",
];
const METALS: [(&str, &str); 4] = [("bronze", "§c"), ("silver", "§7"), ("gold", "§6"), ("diamond", "§b")];

/// Something with its icon, its name, how much of it, and how far the next step is.
pub(super) struct Card {
    icon: String,
    name: String,
    right: String,
    part: Option<f64>,
    tip: Vec<String>,
}
fn of(level: &Level) -> f64 {
    if level.need > 0.0 { level.part } else { 1.0 }
}
/// The game's name of an item, or one made of its id.
fn called(page: &Page<'_, '_>, id: &str) -> String {
    page.data.find(id).map_or_else(|| nice(id), |i| plain(page.data.item(i).name))
}
fn money(n: f64) -> String {
    match n {
        n if n >= 1e9 => format!("{:.2}B", n / 1e9),
        n if n >= 1e6 => format!("{:.1}M", n / 1e6),
        n => return long(n),
    }
    .replace('.', ",")
}

impl Page<'_, '_> {
    fn say(&self, key: &str) -> String {
        self.world.say(key)
    }
    /// A box with a title, as tall as what `inside` puts in it.
    fn boxed(&mut self, title: &str, [x, y, w]: [f32; 3], inside: impl FnOnce(&mut Self, [f32; 3]) -> f32) -> f32 {
        let top = self.head(title, x, y, w);
        let end = inside(self, [x + 4.0, top + 1.0, w - 8.0]) + 1.0;
        for edge in [[x, y, 1.0, end - y], [x + w - 1.0, y, 1.0, end - y], [x, end - 1.0, w, 1.0]] {
            self.p.fill(edge, paint::EDGE);
        }
        end + 4.0
    }
    fn facts(&mut self, title: &str, lines: &[(String, String)], at: [f32; 3]) -> f32 {
        self.boxed(title, at, |page, [x, y, w]| page.lines(lines, x - 3.0, y, w + 6.0) - 3.0)
    }
    fn middle(&mut self, text: &str, [x, y, w, h]: Rect) {
        let wide = self.p.width(&plain(text)).min(w);
        self.p.rich(text, x + ((w - wide) / 2.0).floor(), y + ((h - 8.0) / 2.0).floor(), w);
    }
    fn bar(&mut self, [x, y, w, h]: Rect, part: f64) {
        self.p.fill([x, y, w, h], 0x60FF_FFFF);
        let full = part >= 1.0;
        self.p.fill([x, y, (w * part.clamp(0.0, 1.0) as f32).floor(), h], if full { paint::GOLD } else { paint::ORANGE });
    }
    fn cards(&mut self, cards: Vec<Card>, [x, mut y, w]: [f32; 3], least: f32) -> f32 {
        let across = ((w + 3.0) / (least + 3.0)).floor().max(1.0);
        let wide = ((w - 3.0 * (across - 1.0)) / across).floor();
        for line in cards.chunks(across as usize) {
            for (n, card) in line.iter().enumerate() {
                let left = x + n as f32 * (wide + 3.0);
                let rect = [left, y, wide, 23.0];
                let lit = self.p.hover(rect);
                self.p.framed(rect, if lit { paint::ORANGE } else { paint::EDGE }, paint::WELL);
                self.icon(&card.icon, &plain(&card.name), [left + 3.0, y + 3.0], 16.0);
                let right = self.p.width(&plain(&card.right));
                let lower = if card.part.is_some() { 4.0 } else { 8.0 };
                self.p.rich(&card.name, left + 22.0, y + lower, wide - 28.0 - right);
                self.p.rich(&card.right, left + wide - 4.0 - right, y + lower, right + 1.0);
                if let Some(part) = card.part {
                    self.bar([left + 22.0, y + 15.0, wide - 26.0, 3.0], part);
                }
                self.hint(rect, Hint::Lines(card.tip.clone()));
            }
            y += 26.0;
        }
        y + 1.0
    }
    /// The parts of a tab: `icon` and name of each, the chosen one lit.
    fn chips(&mut self, chips: &[(String, String)], chosen: usize, [x, mut y, w]: [f32; 3]) -> f32 {
        let full: f32 = chips.iter().map(|c| self.p.width(&c.1) + 27.0).sum();
        let named = full <= w;
        let mut left = x + ((w - if named { full } else { chips.len() as f32 * 24.0 }) / 2.0).floor().max(0.0);
        for (n, (icon, label)) in chips.iter().enumerate() {
            let wide = if named { self.p.width(label) + 25.0 } else { 22.0 };
            if left + wide > x + w {
                (left, y) = (x, y + 20.0);
            }
            let rect = [left, y, wide, 18.0];
            self.p.plate(rect, n == chosen);
            self.icon(icon, label, [left + 3.0, y + 1.0], 16.0);
            if named {
                self.p.text(label, left + 21.0, y + 5.0, if n == chosen { paint::PEACH } else { paint::WHITE });
            }
            if y >= self.view[1] && y + 18.0 <= self.view[1] + self.view[3] {
                self.p.zone(rect, Action::Profile(Pv::Place(n)));
            }
            left += wide + 2.0;
        }
        self.chips.extend(chips.iter().map(|c| c.1.clone()));
        y + 24.0
    }
    /// Several pages of slots side by side, each under its name.
    fn sheets(&mut self, sheets: &[(String, &str, &[Json], Vec<usize>)], [x, y, w]: [f32; 3]) -> f32 {
        let wide = 9.0 * CELL;
        let across = ((w + 8.0) / (wide + 8.0)).floor().clamp(1.0, sheets.len().max(1) as f32);
        let left = x + ((w - across * wide - (across - 1.0) * 8.0) / 2.0).floor();
        let (mut top, mut end) = (y, y);
        for line in sheets.chunks(across as usize) {
            for (n, (title, place, slots, order)) in line.iter().enumerate() {
                let from = left + n as f32 * (wide + 8.0);
                self.p.centred(title, [from, top, wide, 11.0], paint::SOFT);
                end = end.max(self.grid(place, slots, order, 9, from, top + 12.0));
            }
            top = end;
        }
        end
    }
    /// A tree of perks; gives where it ends.
    fn tree(&mut self, perks: &str, on: Option<&Json>, reached: u32, [x, y]: [f32; 2]) -> f32 {
        let perks: Vec<_> = perks.split('|').filter_map(|perk| {
            let [id, column, line, most, powder] = perk.split(' ').collect::<Vec<_>>()[..] else { return None };
            let [column, line, most] = [column, line, most].map(|n| n.parse::<u32>().unwrap_or(0));
            Some((id, column, line, most, powder, on.map_or(0.0, |on| number(on, id)) as u32))
        }).collect();
        let lines = perks.iter().map(|p| p.2).max().unwrap_or(0) + 1;
        let spot = |column: u32, line: u32| [x + 14.0 + column as f32 * STEP, y + line as f32 * STEP];
        for line in 0..lines {
            let tier = lines - line;
            let [left, top] = spot(0, line);
            let open = tier <= reached;
            self.p.text(&tier.to_string(), x, top + 6.0, if open { paint::GOLD } else { paint::FAINT });
            self.p.fill([left - 2.0, top + STEP - 2.0, 7.0 * STEP, 1.0], 0x20FF_FFFF);
        }
        // What leads from one to the next.
        for (_, column, line, .., n) in &perks {
            let [left, top] = spot(*column, *line);
            for (over, down) in [(1, 0), (0, 1)] {
                let Some(next) = perks.iter().find(|p| p.1 == column + over && p.2 == line + down) else { continue };
                let colour = if *n > 0 && next.5 > 0 { paint::ORANGE } else { paint::EDGE };
                let rect = if over == 1 { [left + 9.0, top + 7.0, STEP, 3.0] } else { [left + 7.0, top + 9.0, 3.0, STEP] };
                self.p.fill(rect, colour);
            }
        }
        for (id, column, line, most, powder, n) in perks {
            let [left, top] = spot(column, line);
            let off = on.and_then(|on| on.get(&format!("toggle_{id}"))).is_some_and(|t| *t == Json::Bool(false));
            let icon = match (most, n) {
                _ if off => "redstone",
                (_, 0) if powder == "-" => "bedrock",
                _ if powder == "-" => "redstone_block",
                (1, 0) => "coal_block",
                (1, _) => "emerald_block",
                (_, 0) => "coal",
                (most, n) if n >= most => "diamond",
                _ => "emerald",
            };
            let rect = [left, top, 18.0, 18.0];
            let edge = if self.p.hover(rect) || n > 0 { paint::ORANGE } else { paint::EDGE };
            self.p.framed(rect, edge, paint::WELL);
            let name = titled(id);
            self.icon(&format!("minecraft:{icon}"), &name, [left + 1.0, top + 1.0], 16.0);
            if n > 0 && most > 1 {
                let text = n.to_string();
                let wide = self.p.width(&text);
                self.p.text(&text, left + 19.0 - wide, top + 10.0, if n >= most { paint::GOLD } else { paint::WHITE });
            }
            let mut tip = vec![format!("{}{name}", if n > 0 { "§a" } else { "§c" }), format!("§7{} §f{n}§7/{most}", self.say("hql.pv.rank"))];
            if let Some((_, colour, kind)) = [("M", "§2", "Mithril Powder"), ("G", "§d", "Gemstone Powder"), ("L", "§b", "Glacite Powder"), ("F", "§3", "Forest Whispers")].iter().find(|p| p.0 == powder) {
                tip.push(format!("{colour}{kind}"));
            }
            if off {
                tip.push(format!("§c{}", self.say("hql.pv.toggled")));
            }
            self.hint(rect, Hint::Lines(tip));
        }
        y + lines as f32 * STEP + 2.0
    }
    /// The perks that are on but have no place in the tree.
    fn others(&mut self, perks: &str, on: Option<&Json>, at: [f32; 3]) -> f32 {
        let known = |id: &str| perks.split('|').any(|p| p.split(' ').next() == Some(id));
        let more: Vec<_> = entries(on).iter().filter(|(id, n)| n.number().is_some_and(|n| n > 0.0) && !known(id)).map(|(id, n)| (titled(id), format!("§f{}", n.number().unwrap_or(0.0)))).collect();
        if more.is_empty() { at[1] } else { self.facts("hql.pv.others", &more, at) }
    }
}
/// `nice`, with the small words small.
fn titled(id: &str) -> String {
    [" Of ", " The ", " It ", " To ", " From ", " For "].iter().fold(nice(id), |name, word| name.replace(word, &word.to_lowercase()))
}
/// Two columns where there is room, one above the other where there is not.
fn halves([x, y, w]: [f32; 3], first: f32) -> ([f32; 3], impl Fn(f32) -> [f32; 3]) {
    let apart = w >= first + 130.0;
    let one = [x, y, if apart { first } else { w }];
    (one, move |end| if apart { [x + first + 8.0, y, w - first - 8.0] } else { [x, end + 4.0, w] })
}

impl Viewer {
    /// The open tab, from `x`, `y` and as wide as `w`; gives where it ends.
    pub(super) fn content(&self, page: &mut Page<'_, '_>, profile: &Json, at: [f32; 3]) -> f32 {
        static NOTHING: Json = Json::Null;
        let member = profile.get("member").unwrap_or(&NOTHING);
        match self.tab {
            0 => self.general(page, profile, member, at),
            1 => dungeons(page, member, at),
            2 => slayers(page, member, at),
            3 => self.items(page, at),
            4 => pets(page, member, at),
            5 => self.collections(page, member, at),
            6 => self.mining(page, member, at),
            7 => self.foraging(page, member, at),
            8 => self.farming(page, profile, member, at),
            9 => fishing(page, member, at),
            10 => self.rift(page, member, at),
            _ => attributes(page, member, at, (&self.seek, self.seeking)),
        }
    }

    fn general(&self, page: &mut Page<'_, '_>, profile: &Json, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
        // What it is all worth, over the rest and apart from it.
        let banner = [x, y, w, 22.0];
        let lit = page.p.hover(banner);
        page.p.framed(banner, if lit { paint::PEACH } else { paint::ORANGE }, paint::WELL);
        let (said, tip) = match &self.fortune {
            Some(fortune) => {
                let mut tip = vec![format!("§6Networth: {} Coins", long(fortune.total.floor())), String::new()];
                tip.extend(fortune.parts.iter().filter(|p| p.1 >= 1.0).map(|(key, n)| format!("§7{}: §6{}", page.say(key), money(*n))));
                if fortune.bound > 0.0 {
                    tip.push(format!("§8{}: {}", page.say("hql.pv.bound"), money(fortune.bound)));
                }
                if !fortune.best.is_empty() {
                    tip.extend([String::new(), format!("§7{}", page.say("hql.pv.dearest"))]);
                    tip.extend(fortune.best.iter().map(|(name, n)| format!("{name} §6{}", money(*n))));
                }
                tip.extend([String::new(), format!("§8{}", page.say("hql.pv.guess"))]);
                (format!("§7Networth: §6{} Coins", money(fortune.total)), tip)
            }
            None => (format!("§7Networth: §8{}", page.say("hql.pv.prices")), Vec::new()),
        };
        page.middle(&said, banner);
        if !tip.is_empty() {
            page.hint(banner, Hint::Lines(tip));
        }
        let y = y + 32.0;

        let (left, right) = ((w * 0.36).floor(), (w * 0.4).floor());
        let middle = w - left - right - 8.0;
        let all: Vec<Level> = SKILLS.iter().map(|s| skill(member, *s)).collect();
        let counted: Vec<_> = SKILLS.iter().zip(&all).filter(|(s, _)| s.3).map(|(_, l)| f64::from(l.level)).collect();
        let (kills, deaths) = (number(member, "player_stats/kills/total"), number(member, "player_stats/deaths/total"));
        let mut info = vec![
            (page.say("hql.pv.purse"), format!("§6{}", big(number(member, "currencies/coin_purse")))),
            (page.say("hql.pv.bank"), match (profile.get("bank").and_then(Json::number), at(member, "profile/bank_account").and_then(Json::number)) {
                (Some(shared), Some(own)) => format!("§6{} §7/ §6{}", big(shared), big(own)),
                (Some(one), None) | (None, Some(one)) => format!("§6{}", big(one)),
                (None, None) => format!("§8{}", page.say("hql.pv.hidden")),
            }),
        ];
        if let Some(on) = at(member, "profile/cookie_buff_active") {
            info.push((page.say("hql.pv.cookie"), if on.is_true() { format!("§a{}", page.say("hql.pv.on")) } else { format!("§c{}", page.say("hql.pv.off")) }));
        }
        let first = number(member, "profile/first_join");
        info.extend([
            (page.say("hql.pv.level"), format!("§b{:.2}", number(member, "leveling/experience") / 100.0)),
            (page.say("hql.pv.first"), format!("§f{}", if first > 0.0 { levels::day(first) } else { "-".into() })),
            (page.say("hql.pv.average"), format!("§f{:.1}", counted.iter().sum::<f64>() / counted.len() as f64)),
            (page.say("hql.pv.fairy"), format!("§d{}", number(member, "fairy_soul/total_collected"))),
            (page.say("hql.pv.kd"), format!("§f{}/{} §7({:.2})", short(kills).to_uppercase(), short(deaths).to_uppercase(), kills / deaths.max(1.0))),
            (page.say("hql.pv.power"), format!("§6{}", number(member, "accessory_bag_storage/highest_magical_power"))),
        ]);
        let mut end = page.facts("hql.pv.info", &info, [x, y, left]);
        // Only a whole profile has it, from a server that knows of it.
        if let Some(mates) = profile.get("coop").and_then(Json::list) {
            let mut mates: Vec<_> = mates.iter().enumerate().map(|(n, m)| (m.get("name").and_then(Json::text).map(str::to_owned), number(m, "experience") / 100.0, n)).collect();
            mates.sort_by(|a, b| b.1.total_cmp(&a.1));
            let none = format!("\u{a7}8{}", page.say("hql.pv.alone"));
            end = page.boxed("hql.pv.coop", [x, end, left], |page, [x, mut y, w]| {
                if mates.is_empty() {
                    page.p.rich(&none, x, y, w);
                    y += 11.0;
                }
                for (name, level, n) in &mates {
                    // A click opens their own profiles; one without a name can't be asked for.
                    let row = [x - 1.0, y - 1.0, w + 2.0, 11.0];
                    let (top, under) = (row[1].max(page.view[1]), (row[1] + row[3]).min(page.view[1] + page.view[3]));
                    let mut colour = 'f';
                    if name.is_some() && under > top {
                        let row = [row[0], top, row[2], under - top];
                        if page.p.hover(row) {
                            page.p.fill(row, paint::RAISED);
                            colour = 'e';
                        }
                        page.p.zone(row, Action::Profile(Pv::Mate(*n)));
                    }
                    let name = name.as_deref().unwrap_or("?");
                    let level = format!("{level:.2}");
                    let wide = page.p.width(&level);
                    page.p.rich(&format!("\u{a7}{colour}{name}"), x, y, w - wide - 4.0);
                    page.p.rich(&format!("\u{a7}b{level}"), x + w - wide, y, wide + 1.0);
                    y += 11.0;
                }
                y + 1.0
            });
        }

        // The player as they look, with what they wear below.
        let from = x + left + 4.0;
        page.p.framed([from, y, middle, 116.0], paint::EDGE, paint::WELL);
        let box_ = [from + 1.0, y + 14.0, from + middle - 1.0, y + 115.0];
        let shown = [box_[0], box_[1].max(page.view[1]), box_[2], box_[3].min(page.view[1] + page.view[3])];
        // Cut off by the scrolling it would be drawn elsewhere, so then it isn't.
        if shown == box_ {
            let view = GuiEntityView::new(box_, 44.0, 0.0625, GuiEntityLook::At(page.p.mouse));
            // Refused while the skin is on its way: it shows a moment later.
            let _ = page.p.draw.player_profile(&GuiPlayerProfile::ByName(self.name.clone()), view);
        }
        page.p.centred(&self.name, [from, y + 2.0, middle, 12.0], paint::WHITE);
        let mut under = y + 120.0;
        for (place, slots) in self.places(false).into_iter().filter(|p| ["armor", "equipment"].contains(&p.0)) {
            let order = order(place, slots.len());
            let across = ((middle / CELL).floor() as usize).clamp(1, 4);
            let room = ((middle - across as f32 * CELL) / 2.0).floor();
            under = page.grid(place, slots, &order, across, from + room, under) - 4.0;
        }
        end = end.max(under);

        let from = from + middle + 4.0;
        let cells = SKILLS.iter().zip(&all).map(|((name, icon, ..), level)| (format!("minecraft:{icon}"), level.level.to_string(), progress(&nice(name), level)));
        let top = page.boxed("hql.pv.skills", [from, y, right], |page, [x, y, w]| page.cells(cells.collect(), x, y, w) - 2.0);
        let cells = SLAYERS.iter().map(|(name, icon)| {
            let (level, tip) = slayer(member, name);
            (format!("minecraft:{icon}"), level.to_string(), tip)
        });
        let top = page.boxed("hql.pv.slayers", [from, top, right], |page, [x, y, w]| page.cells(cells.collect(), x, y, w) - 2.0);
        let cells = entries(at(member, "currencies/essence")).iter().map(|(name, have)| {
            let have = number(have, "current");
            (format!("ESSENCE_{name}"), short(have).to_uppercase(), vec![format!("§d{} Essence", nice(name)), format!("§7{}", long(have))])
        });
        end.max(page.boxed("hql.pv.essence", [from, top, right], |page, [x, y, w]| page.cells(cells.collect(), x, y, w) - 2.0))
    }

    /// What is worn beside the inventory; `other` stands in the inventory's place.
    fn outfit(&self, page: &mut Page<'_, '_>, rift: bool, other: Option<&str>, [x, y, w]: [f32; 3]) -> f32 {
        let places = self.places(rift);
        let find = |name: &str| places.iter().find(|p| p.0.strip_prefix("rift_").unwrap_or(p.0) == name).copied();
        let wide = 2.0 * CELL + 10.0 + 9.0 * CELL;
        let left = x + ((w - wide) / 2.0).floor();
        for (n, name) in ["armor", "equipment"].into_iter().enumerate() {
            let from = left + n as f32 * CELL;
            match find(name) {
                Some((place, slots)) => _ = page.grid(place, slots, &order(place, slots.len()), 1, from, y),
                None => (0..4).for_each(|n| crate::gear::slot(page.p.draw, [from + 1.0, y + n as f32 * CELL + 1.0], false)),
            }
        }
        let from = left + 2.0 * CELL + 10.0;
        let end = y + 4.0 * CELL + 4.0;
        match (other, find(other.unwrap_or("inventory"))) {
            (None, Some((place, slots))) => {
                let order = order(place, slots.len());
                let cut = order.len().saturating_sub(9);
                // The hotbar is a little apart, as in the game.
                let under = page.grid(place, slots, &order[..cut], 9, from, y) - 6.0;
                page.grid(place, slots, &order[cut..], 9, from, under + 4.0).max(end)
            }
            (Some(_), Some((place, slots))) => page.grid(place, slots, &(0..slots.len()).collect::<Vec<_>>(), 9, from, y).max(end),
            _ => page.note("hql.pv.closed", from, y + 12.0, 9.0 * CELL).max(end),
        }
    }

    fn items(&self, page: &mut Page<'_, '_>, [x, y, w]: [f32; 3]) -> f32 {
        let places = self.places(false);
        if places.is_empty() {
            return page.note("hql.pv.closed", x, y + 12.0, w);
        }
        let kind = |place: &str| place.split('_').next().unwrap_or("").to_owned();
        let all = [("inventory", "chest"), ("ender", "ender_chest"), ("backpack", "bundle"), ("wardrobe", "leather_chestplate"), ("accessories", "gold_nugget"), ("vault", "gold_block")];
        let has = |name: &str| places.iter().any(|p| kind(p.0) == name || name == "inventory" && ["armor", "equipment"].contains(&p.0));
        let parts: Vec<_> = all.into_iter().filter(|p| has(p.0)).collect();
        let chosen = self.place.min(parts.len() - 1);
        let chips: Vec<_> = parts.iter().map(|(name, icon)| {
            let label = if *name == "backpack" { "Backpacks".to_owned() } else { place_name(page.world, name) };
            (format!("minecraft:{icon}"), label)
        }).collect();
        let top = page.chips(&chips, chosen, [x, y, w]);
        let what = parts[chosen].0;
        if what == "inventory" {
            let top = self.outfit(page, false, None, [x, top + 6.0, w]) + 6.0;
            let Some(fortune) = &self.fortune else { return top };
            // What each place is worth, under what is worn and carried.
            let lines: Vec<_> = fortune.parts.iter().filter(|p| p.1 >= 1.0).map(|(key, n)| (page.say(key), format!("§6{}", money(*n)))).collect();
            let wide = w.min(350.0);
            return page.boxed("hql.pv.worth", [x + ((w - wide) / 2.0).floor(), top, wide], |page, [x, y, w]| {
                let (half, cut) = ((w / 2.0).floor(), lines.len().div_ceil(2));
                page.lines(&lines[..cut], x - 3.0, y, half).max(page.lines(&lines[cut..], x + half, y, half)) - 3.0
            });
        }
        let mine: Vec<_> = places.iter().filter(|p| kind(p.0) == what).collect();
        let full = |slot: &Json| slot.list().is_some_and(|s| s.len() > 2);
        if what == "accessories" {
            let (place, slots) = *mine[0];
            let order: Vec<_> = (0..slots.len()).filter(|&n| full(&slots[n])).collect();
            let across = ((w / CELL).floor() as usize).min(18);
            return page.grid(place, slots, &order, across, x + ((w - across as f32 * CELL) / 2.0).floor(), top);
        }
        let mut sheets = Vec::new();
        for (place, slots) in mine {
            // A chest of five lines is a page; the wardrobe's have four.
            let each = if what == "wardrobe" { 36 } else { 45 };
            for (n, part) in slots.chunks(each).enumerate() {
                let title = match what {
                    "backpack" => place_name(page.world, place),
                    _ if slots.len() <= each => String::new(),
                    _ => format!("{} {}", page.say("hql.pv.page"), n + 1),
                };
                if part.iter().any(full) {
                    sheets.push((title, *place, *slots, (n * each..n * each + part.len()).collect()));
                }
            }
        }
        if sheets.is_empty() { page.note("hql.pv.nothing", x, top + 12.0, w) } else { page.sheets(&sheets, [x, top, w]) }
    }

    fn collections(&self, page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
        if entries(at(member, "collection")).is_empty() {
            return page.note("hql.pv.closed", x, y + 12.0, w);
        }
        let chosen = self.place.min(COLLECTIONS.len() - 1);
        let chips: Vec<_> = COLLECTIONS.iter().map(|c| (format!("minecraft:{}", c.1), c.0.to_owned())).collect();
        let top = page.chips(&chips, chosen, [x, y, w]);
        let mut maxed = 0;
        let mut cards = Vec::new();
        for group in COLLECTIONS[chosen].2.split('|') {
            let Some((ids, steps)) = group.split_once('=') else { continue };
            let steps: Vec<f64> = steps.split(' ').filter_map(|n| n.parse().ok()).collect();
            for id in ids.split(' ') {
                let have = at(member, "collection").and_then(|c| c.get(id)).and_then(Json::number).unwrap_or(0.0);
                let tier = steps.iter().filter(|s| have >= **s).count();
                let next = steps.get(tier);
                maxed += usize::from(next.is_none());
                let icon = id.replace(':', "-");
                let name = called(page, &icon);
                let colour = if next.is_none() { "§6" } else if tier > 0 { "§f" } else { "§8" };
                let mut tip = vec![format!("§f{name} §7{}", crate::price::roman(tier as i64)), format!("§7{}", long(have))];
                tip.push(match next {
                    Some(next) => format!("§7{} {}: §e{}§7/{}", page.say("hql.pv.rank"), crate::price::roman(tier as i64 + 1), long(have), long(*next)),
                    None => "§6MAX".into(),
                });
                tip.push(format!("§8{}", page.say("hql.pv.own")));
                cards.push(Card { icon, name: format!("{colour}{name}"), right: format!("§7{} {colour}{}", short(have).to_uppercase(), if tier > 0 { crate::price::roman(tier as i64) } else { "-".into() }), part: Some(next.map_or(1.0, |n| have / n)), tip });
            }
        }
        page.middle(&format!("§6{maxed}§7/{} {}", cards.len(), page.say("hql.pv.maxed")), [x, top, w, 10.0]);
        page.cards(cards, [x, top + 14.0, w], 136.0)
    }

    fn farming(&self, page: &mut Page<'_, '_>, profile: &Json, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
        let garden = profile.get("garden");
        let chips = [("GARDEN", "grass_block", "hql.pv.garden"), ("", "wheat", "hql.pv.crops"), ("", "gold_ingot", "hql.pv.jacob")];
        let chosen = self.place.min(2);
        let chips = chips.map(|(_, icon, key)| (format!("minecraft:{icon}"), page.say(key)));
        let y = page.chips(&chips, chosen, [x, y, w]);
        match chosen {
            0 => the_garden(page, garden, member, [x, y, w]),
            1 => crops(page, garden, member, [x, y, w]),
            _ => jacob(page, member, [x, y, w]),
        }
    }

    fn rift(&self, page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
        let all = number(member, "rift/lifetime_motes_earned");
        let lines = [
            (page.say("hql.pv.motes"), format!("§d{}", big(number(member, "currencies/motes_purse")))),
            (page.say("hql.pv.motes_all"), if all > 0.0 { format!("§d{}", big(all)) } else { "§8-".into() }),
            (page.say("hql.pv.timecharms"), format!("§f{}/8", count(at(member, "rift/gallery/secured_trophies")))),
            (page.say("hql.pv.cats"), format!("§f{}/9", count(at(member, "rift/dead_cats/found_cats")))),
            (page.say("hql.pv.enigma"), format!("§f{}", count(at(member, "rift/enigma/found_souls")))),
        ];
        let y = page.boxed("hql.pv.rift", [x, y, w], |page, [x, y, w]| {
            let half = (w / 2.0).floor();
            page.lines(&lines[..3], x - 3.0, y, half).max(page.lines(&lines[3..], x + half, y, half)) - 3.0
        }) + 4.0;
        if self.places(true).is_empty() {
            return page.note("hql.pv.closed", x, y + 8.0, w);
        }
        // The inventory, or the ender chest: a button for each beside it.
        let ender = self.place == 1;
        let left = x + ((w - 208.0) / 2.0).floor() + 214.0;
        for (n, icon) in ["chest", "ender_chest"].into_iter().enumerate() {
            let rect = [left.min(x + w - 20.0), y + n as f32 * 22.0, 20.0, 20.0];
            page.p.plate(rect, (n == 1) == ender);
            page.icon(&format!("minecraft:{icon}"), "", [rect[0] + 2.0, rect[1] + 2.0], 16.0);
            if rect[1] >= page.view[1] && rect[1] + 20.0 <= page.view[1] + page.view[3] {
                page.p.zone(rect, Action::Profile(Pv::Place(n)));
            }
        }
        page.chips.extend([place_name(page.world, "inventory"), place_name(page.world, "ender")]);
        self.outfit(page, true, ender.then_some("ender"), [x, y, w])
    }
}

/// The level of a slayer and all there is to say of it.
fn slayer(member: &Json, name: &str) -> (u32, Vec<String>) {
    let boss = at(member, "slayer/slayer_bosses").and_then(|b| b.get(name));
    let xp = boss.map_or(0.0, |b| number(b, "xp"));
    let level = levels::slayer(name, xp);
    let mut tip = vec![format!("§f{} Slayer §e{level}", nice(name)), format!("§7{} XP", long(xp))];
    for tier in 0..5 {
        let kills = boss.map_or(0.0, |b| number(b, &format!("boss_kills_tier_{tier}")));
        if kills > 0.0 {
            tip.push(format!("§7Tier {}: §f{}", tier + 1, long(kills)));
        }
    }
    (level, tip)
}
fn slayers(page: &mut Page<'_, '_>, member: &Json, [x, mut y, w]: [f32; 3]) -> f32 {
    let across = ((w + 4.0) / 138.0).floor().clamp(1.0, 3.0);
    let wide = ((w - 4.0 * (across - 1.0)) / across).floor();
    for line in SLAYERS.chunks(across as usize) {
        let mut end = y;
        for (n, (name, icon)) in line.iter().enumerate() {
            let boss = at(member, "slayer/slayer_bosses").and_then(|b| b.get(name));
            let xp = boss.map_or(0.0, |b| number(b, "xp"));
            let (level, _) = slayer(member, name);
            let next = levels::slayer_next(name, xp);
            let at = [x + n as f32 * (wide + 4.0), y, wide];
            end = end.max(page.boxed(&format!("{} Slayer", nice(name)), at, |page, [x, y, w]| {
                page.icon(&format!("minecraft:{icon}"), name, [x, y], 20.0);
                page.p.rich(&format!("§7{} §e{level}{}", page.say("hql.pv.rank"), if next.is_none() { " §6MAX" } else { "" }), x + 25.0, y + 1.0, w - 25.0);
                page.p.rich(&next.map_or_else(|| format!("§f{} XP", big(xp)), |next| format!("§f{}§7/{} XP", big(xp), big(next))), x + 25.0, y + 11.0, w - 25.0);
                page.bar([x, y + 24.0, w, 3.0], next.map_or(1.0, |next| xp / next));
                let tiers = if *name == "zombie" || *name == "vampire" { 5 } else if *name == "spider" { 5 } else { 4 };
                let lines: Vec<_> = (0..5).filter_map(|tier| {
                    let kills = boss.map_or(0.0, |b| number(b, &format!("boss_kills_tier_{tier}")));
                    (tier < tiers || kills > 0.0).then(|| (format!("Tier {}", tier + 1), format!("{}{}", if kills > 0.0 { "§f" } else { "§8" }, long(kills))))
                }).collect();
                page.lines(&lines, x - 3.0, y + 32.0, w) - 3.0
            }));
        }
        y = end;
    }
    y
}

fn dungeons(page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
    let half = (w / 2.0).floor() - 2.0;
    let far = x + half + 4.0;
    let types = at(member, "dungeons/dungeon_types");
    let xp = types.map_or(0.0, |t| number(t, "catacombs/experience"));
    let level = levels::catacombs(xp);
    let classes: Vec<_> = CLASSES.iter().map(|(name, icon)| {
        (*name, *icon, levels::catacombs(number(member, &format!("dungeons/player_classes/{name}/experience"))))
    }).collect();
    let runs = |kind: &str| -> Vec<(String, f64)> {
        let done = entries(types.and_then(|t| at(t, &format!("{kind}/tier_completions"))));
        let mut done: Vec<_> = done.iter().filter(|e| e.0 != "total").filter_map(|(n, c)| Some((n.clone(), c.number()?))).collect();
        done.sort_by(|a, b| a.0.cmp(&b.0));
        done
    };
    let (normal, master) = (runs("catacombs"), runs("master_catacombs"));
    let total: f64 = normal.iter().chain(&master).map(|r| r.1).sum();
    let secrets = number(member, "dungeons/secrets");
    let average = classes.iter().map(|c| f64::from(c.2.level) + c.2.part).sum::<f64>() / classes.len() as f64;
    let chosen = at(member, "dungeons/selected_dungeon_class").and_then(Json::text).unwrap_or("-");
    let mut lines = vec![
        (page.say("hql.pv.catacombs"), format!("§c{}", exact(&level))),
        ("XP".into(), format!("§f{}", big(xp))),
        (page.say("hql.pv.class"), format!("§f{}", nice(chosen))),
        (page.say("hql.pv.class_average"), format!("§f{average:.2}")),
        (page.say("hql.pv.secrets"), format!("§b{} §7({:.1}/run)", long(secrets), secrets / total.max(1.0))),
        (page.say("hql.pv.runs"), format!("§f{}", long(total))),
    ];
    if secrets <= 0.0 {
        // Hidden by the player, or none at all.
        lines[4].1 = "§8-".into();
    }
    let left = page.boxed("hql.pv.dungeons", [x, y, half], |page, [x, y, w]| {
        page.bar([x, y + 1.0, w, 3.0], of(&level));
        page.lines(&lines, x - 3.0, y + 8.0, w + 6.0) - 3.0
    });
    let cards = classes.iter().map(|(name, icon, level)| Card {
        icon: format!("minecraft:{icon}"),
        name: format!("{}{}", if *name == chosen { "§a" } else { "§f" }, nice(name)),
        right: format!("§e{}", level.level),
        part: Some(of(level)),
        tip: progress(&nice(name), level),
    }).collect();
    let start = left.max(page.boxed("hql.pv.classes", [far, y, half], |page, at| page.cards(cards, at, 84.0)));
    let mut end = start;
    for (from, title, kind, letter, runs) in [(x, "hql.pv.floors", "catacombs", "F", normal), (far, "hql.pv.master", "master_catacombs", "M", master)] {
        let lines: Vec<_> = runs.iter().map(|(floor, done)| {
            let best = types.map_or(0.0, |t| number(t, &format!("{kind}/fastest_time_s_plus/{floor}")));
            let best = if best > 0.0 { format!(" §7S+ §e{}", clock(best)) } else { String::new() };
            let name = if floor == "0" { page.say("hql.pv.entrance") } else { format!("{letter}{floor}") };
            (name, format!("§f{}{best}", long(*done)))
        }).collect();
        end = end.max(page.facts(title, &lines, [from, start, half]));
    }
    end
}

fn pets(page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
    let all = at(member, "pets_data/pets").and_then(Json::list).unwrap_or_default();
    let mut found: Vec<_> = all.iter().filter_map(|pet| {
        let kind = pet.get("type")?.text()?;
        let tier = levels::TIERS.iter().position(|t| Some(*t) == pet.get("tier").and_then(Json::text))?;
        let xp = number(pet, "exp");
        Some((pet.get("active").is_some_and(Json::is_true), tier, xp, kind, levels::pet(kind, tier, xp), pet))
    }).collect();
    if found.is_empty() {
        return page.note("hql.pv.nothing", x, y + 12.0, w);
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.total_cmp(&a.2)));
    let across = ((w / 26.0).floor()).max(1.0);
    let (from, mut top) = (x + ((w - across * 26.0) / 2.0).floor(), y);
    let mut shown = 0;
    for (active, tier, _, kind, level, pet) in found {
        let name = nice(kind);
        let mut tip = vec![format!("§7[Lvl {}] {}{name}", level.level, COLOURS[tier]), format!("{}{}", COLOURS[tier], nice(levels::TIERS[tier]))];
        tip.extend(progress("", &level).into_iter().skip(1));
        if let Some(held) = pet.get("heldItem").and_then(Json::text) {
            tip.push(format!("§6{}", called(page, held)));
        }
        // A mythic one may be in the table by its legendary look only.
        let ids = [format!("{kind};{tier}"), format!("{kind};{}", tier.saturating_sub(1))];
        let id = ids.iter().find(|id| page.data.find(id).is_some()).unwrap_or(&ids[0]).clone();
        if active {
            tip.push(format!("§a{}", page.say("hql.pv.active")));
            let card = Card { icon: id, name: format!("§7[Lvl {}] {}{name}", level.level, COLOURS[tier]), right: format!("§a{}", page.say("hql.pv.active")), part: Some(of(&level)), tip };
            top = page.cards(vec![card], [x, top, w], w) + 4.0;
            continue;
        }
        let rect = [from + (shown % across as usize) as f32 * 26.0, top + (shown / across as usize) as f32 * 30.0, 24.0, 28.0];
        shown += 1;
        let tint = paint::spans(&format!("{}x", COLOURS[tier])).first().map_or(0, |s| s.rgb);
        let lit = page.p.hover(rect);
        page.p.framed(rect, if lit { paint::ORANGE } else { paint::EDGE }, paint::WELL);
        page.p.fill([rect[0] + 1.0, rect[1] + 1.0, 22.0, 26.0], 0x5000_0000 | tint);
        page.icon(&id, &name, [rect[0] + 4.0, rect[1] + 1.0], 16.0);
        page.p.centred(&level.level.to_string(), [rect[0], rect[1] + 18.0, 24.0, 9.0], if level.need > 0.0 { paint::WHITE } else { paint::GOLD });
        page.hint(rect, Hint::Lines(tip));
    }
    top + shown.div_ceil(across as usize) as f32 * 30.0
}

impl Viewer {
/// The perks of the preset chosen, and where the rest starts: Hypixel keeps several.
fn preset<'a>(&self, page: &mut Page<'_, '_>, member: &'a Json, kind: &str, [x, y, w]: [f32; 3]) -> (Option<&'a Json>, [f32; 3]) {
    let nodes = |n: usize| at(member, &format!("skill_tree/nodes/{kind}{}", if n > 1 { format!("_{n}") } else { String::new() }));
    let used: Vec<_> = (1..=9).filter_map(|n| Some((n, nodes(n)?))).filter(|(_, on)| entries(Some(*on)).iter().any(|e| e.1.number().is_some_and(|n| n > 0.0))).collect();
    if used.len() < 2 {
        return (used.first().map(|u| u.1), [x, y, w]);
    }
    let chosen = self.place.min(used.len() - 1);
    let chips: Vec<_> = used.iter().map(|(n, _)| ("minecraft:emerald".to_owned(), format!("Preset {n}"))).collect();
    let y = page.chips(&chips, chosen, [x, y, w]);
    (Some(used[chosen].1), [x, y, w])
}
fn mining(&self, page: &mut Page<'_, '_>, member: &Json, all: [f32; 3]) -> f32 {
    // It was in one place, then moved to the other.
    let xp = number(member, "skill_tree/experience/mining").max(number(member, "mining_core/experience"));
    let level = levels::mountain(xp);
    let (nodes, all) = self.preset(page, member, "mining", all);
    let nodes = nodes.or_else(|| at(member, "mining_core/nodes"));
    let (first, rest) = halves(all, 14.0 + 7.0 * STEP + 8.0);
    let left = page.boxed("hql.pv.mountain", first, |page, [x, y, w]| page.tree(MOUNTAIN, nodes, level.level, [x + ((w - 14.0 - 7.0 * STEP) / 2.0).floor().max(0.0), y]));
    let [x, y, w] = rest(left);
    let lines = [
        (page.say("hql.pv.rank"), format!("§5{}§7/10", exact(&level))),
        ("XP".into(), if level.need > 0.0 { format!("§f{}§7/{}", big(level.have), big(level.need)) } else { "§6MAX".into() }),
        ("Mining".into(), format!("§f{}", exact(&skill(member, SKILLS[3])))),
    ];
    let mut top = page.boxed("hql.pv.mining", [x, y, w], |page, [x, y, w]| {
        page.bar([x, y + 1.0, w, 3.0], of(&level));
        page.lines(&lines, x - 3.0, y + 8.0, w + 6.0) - 3.0
    });
    let powders: Vec<_> = [("mithril", "§2"), ("gemstone", "§d"), ("glacite", "§b")].iter().map(|(kind, colour)| {
        let (have, spent) = (number(member, &format!("mining_core/powder_{kind}")), number(member, &format!("mining_core/powder_spent_{kind}")));
        (nice(kind), format!("{colour}{} §7({} {})", big(have), big(have + spent), page.say("hql.pv.in_all")))
    }).collect();
    top = page.facts("hql.pv.powder", &powders, [x, top, w]);
    let crystals: Vec<_> = entries(at(member, "mining_core/crystals")).iter().map(|(name, crystal)| {
        let name = name.strip_suffix("_crystal").unwrap_or(name);
        let found = crystal.get("state").and_then(Json::text).is_some_and(|s| s != "NOT_FOUND");
        let times = |key: &str| number(crystal, key);
        let sign = if found { "§a✔" } else { "§c✖" };
        (format!("FINE_{}_GEM", name.to_uppercase()), sign.to_owned(), vec![
            format!("§f{} Crystal {sign}", nice(name)),
            format!("§7{}: §f{}", page.say("hql.pv.found"), long(times("total_found"))),
            format!("§7{}: §f{}", page.say("hql.pv.placed"), long(times("total_placed"))),
        ])
    }).collect();
    if !crystals.is_empty() {
        top = page.boxed("hql.pv.crystals", [x, top, w], |page, [x, y, w]| page.cells(crystals, x, y, w) - 2.0);
    }
    let shafts = number(member, "glacite_player_data/mineshafts_entered");
    let fossils = at(member, "glacite_player_data/fossils_donated").and_then(Json::list).unwrap_or_default();
    if shafts > 0.0 || !fossils.is_empty() {
        let mut lines = vec![
            (page.say("hql.pv.shafts"), format!("§f{}", long(shafts))),
            (page.say("hql.pv.fossils"), format!("§f{}§7/8", fossils.len())),
            (page.say("hql.pv.dust"), format!("§f{}", long(number(member, "glacite_player_data/fossil_dust")))),
        ];
        lines.extend(entries(at(member, "glacite_player_data/corpses_looted")).iter().map(|(kind, n)| (format!("{} {}", nice(kind), page.say("hql.pv.corpses")), format!("§f{}", long(n.number().unwrap_or(0.0))))));
        top = page.facts("Glacite", &lines, [x, top, w]);
    }
    left.max(page.others(MOUNTAIN, nodes, [x, top, w]))
}

fn foraging(&self, page: &mut Page<'_, '_>, member: &Json, all: [f32; 3]) -> f32 {
    let level = levels::forest(number(member, "skill_tree/experience/foraging"));
    let (nodes, all) = self.preset(page, member, "foraging", all);
    let (first, rest) = halves(all, 14.0 + 7.0 * STEP + 8.0);
    let left = page.boxed("Heart of the Forest", first, |page, [x, y, w]| page.tree(FOREST, nodes, level.level, [x + ((w - 14.0 - 7.0 * STEP) / 2.0).floor().max(0.0), y]));
    let [x, y, w] = rest(left);
    let lines = [
        ("Heart of the Forest".into(), format!("§a{}§7/8", exact(&level))),
        ("XP".into(), if level.need > 0.0 { format!("§f{}§7/{}", big(level.have), big(level.need)) } else { "§6MAX".into() }),
        ("Foraging".into(), format!("§f{}", exact(&skill(member, SKILLS[4])))),
        (page.say("hql.pv.trees"), format!("§f{}", long(number(member, "foraging_core/daily_trees_cut")))),
        (page.say("hql.pv.family"), format!("§f{}", count(at(member, "foraging/fish_family")))),
    ];
    let mut top = page.boxed("Foraging", [x, y, w], |page, [x, y, w]| {
        page.bar([x, y + 1.0, w, 3.0], of(&level));
        page.lines(&lines, x - 3.0, y + 8.0, w + 6.0) - 3.0
    });
    let whispers: Vec<_> = entries(at(member, "foraging_core/whispers")).iter().map(|(kind, all)| {
        let spent: f64 = entries(Some(all)).iter().map(|slot| number(&slot.1, "spent")).sum();
        (nice(kind), format!("§3{} §7({} {})", big(number(all, "total")), big(spent), page.say("hql.pv.spent")))
    }).collect();
    if !whispers.is_empty() {
        top = page.facts("Whispers", &whispers, [x, top, w]);
    }
    let trees = ["FIG", "MANGROVE", "HELIX"];
    let cards = trees.iter().map(|tree| {
        let gifts = number(member, &format!("foraging/tree_gifts/{tree}"));
        let step = number(member, &format!("foraging/tree_gifts/milestone_tier_claimed/{tree}"));
        let best = number(member, &format!("foraging/starlyn/personal_bests/{tree}_LOG"));
        let mut tip = vec![format!("§f{} Tree Gifts", nice(tree)), format!("§7{}", long(gifts)), format!("§7{}: §e{step}", page.say("hql.pv.milestone"))];
        if best > 0.0 {
            tip.push(format!("§7{}: §f{}", page.say("hql.pv.best"), long(best)));
        }
        Card { icon: format!("{tree}_LOG"), name: format!("§f{}", nice(tree)), right: format!("§a{}", big(gifts)), part: None, tip }
    }).collect();
    top = page.boxed("Tree Gifts", [x, top, w], |page, at| page.cards(cards, at, 84.0));
    let bests: Vec<_> = entries(at(member, "foraging/starlyn/personal_bests")).iter().map(|(what, n)| (nice(what), format!("§f{}", long(n.number().unwrap_or(0.0))))).collect();
    if !bests.is_empty() {
        top = page.facts("hql.pv.starlyn", &bests, [x, top, w]);
    }
    left.max(page.others(FOREST, nodes, [x, top, w]))
}
}

fn the_garden(page: &mut Page<'_, '_>, garden: Option<&Json>, member: &Json, all: [f32; 3]) -> f32 {
    let Some(garden) = garden else { return page.note("hql.pv.no_garden", all[0], all[1] + 12.0, all[2]) };
    let level = levels::garden(number(garden, "garden_experience"));
    let (first, rest) = halves(all, (all[2] / 2.0).floor() - 4.0);
    let discovered = count(at(member, "garden_player_data/discovered_greenhouse_crops"));
    let lines = [
        (page.say("hql.pv.garden"), format!("§a{}§7/15", exact(&level))),
        ("XP".into(), if level.need > 0.0 { format!("§f{}§7/{}", big(level.have), big(level.need)) } else { "§6MAX".into() }),
        ("Farming".into(), format!("§f{}", exact(&skill(member, SKILLS[1])))),
        ("Copper".into(), format!("§c{}", long(number(member, "garden_player_data/copper")))),
        (page.say("hql.pv.visitors"), format!("§f{}§7/148", number(garden, "commission_data/unique_npcs_served"))),
        (page.say("hql.pv.visits"), format!("§f{}", long(number(garden, "commission_data/total_completed")))),
        (page.say("hql.pv.greenhouse"), format!("§f{discovered}")),
        (page.say("hql.pv.barn"), format!("§f{}", at(garden, "selected_barn_skin").and_then(Json::text).map_or("-".into(), nice))),
    ];
    let mut left = page.boxed("hql.pv.garden", first, |page, [x, y, w]| {
        page.bar([x, y + 1.0, w, 3.0], of(&level));
        page.lines(&lines, x - 3.0, y + 8.0, w + 6.0) - 3.0
    });
    // The plots as they lie, the barn in the middle.
    let open = at(garden, "unlocked_plots_ids").and_then(Json::list).unwrap_or_default();
    left = page.boxed("hql.pv.plots", [first[0], left, first[2]], |page, [x, y, w]| {
        let from = x + ((w - 5.0 * 18.0) / 2.0).floor();
        for (n, plot) in PLOTS.split(' ').enumerate() {
            let rect = [from + (n % 5) as f32 * 18.0, y + (n / 5) as f32 * 18.0, 17.0, 17.0];
            let has = plot == "-" || open.iter().any(|o| o.text() == Some(plot));
            page.p.framed(rect, if has { paint::ORANGE } else { paint::EDGE }, paint::WELL);
            let icon = if plot == "-" { "oak_door" } else if has { "grass_block" } else { "coarse_dirt" };
            page.icon(&format!("minecraft:{icon}"), "", [rect[0] + 1.5, rect[1] + 1.5], 14.0);
            let name = if plot == "-" { page.say("hql.pv.barn") } else { nice(plot) };
            page.hint(rect, Hint::Lines(vec![format!("{}{name}", if has { "§a" } else { "§c" })]));
        }
        page.middle(&format!("§f{}§7/24", open.len()), [x, y + 92.0, w, 10.0]);
        y + 104.0
    });
    let [x, y, w] = rest(left);
    let kinds = [("speed", "clock"), ("multi_drop", "hopper"), ("fuel_cap", "lava_bucket"), ("organic_matter_cap", "bone_meal"), ("cost_reduction", "gold_ingot")];
    let cards = kinds.iter().map(|(kind, icon)| {
        let n = number(garden, &format!("composter_data/upgrades/{kind}"));
        Card { icon: format!("minecraft:{icon}"), name: format!("§f{}", nice(kind)), right: format!("§e{n}§7/25"), part: Some(n / 25.0), tip: vec![format!("§f{}", nice(kind)), format!("§7{} §e{n}§7/25", page.say("hql.pv.rank"))] }
    }).collect();
    let mut top = page.boxed("Composter", [x, y, w], |page, at| page.cards(cards, at, 110.0));
    let chips = entries(at(member, "player_data/garden_chips"));
    if !chips.is_empty() {
        let lines: Vec<_> = chips.iter().map(|(name, n)| (nice(name), format!("§e{}", n.number().unwrap_or(0.0)))).collect();
        top = page.facts("Garden Chips", &lines, [x, top, w]);
    }
    left.max(top)
}
fn crops(page: &mut Page<'_, '_>, garden: Option<&Json>, member: &Json, at_: [f32; 3]) -> f32 {
    let Some(garden) = garden else { return page.note("hql.pv.no_garden", at_[0], at_[1] + 12.0, at_[2]) };
    let of_crop = |from: &Json, group: &str, id: &str| at(from, group).and_then(|g| g.get(id)).and_then(Json::number).unwrap_or(0.0);
    let cards = CROPS.iter().map(|(id, kind)| {
        let have = of_crop(garden, "resources_collected", id);
        let level = levels::crop(id, kind, have);
        let up = of_crop(garden, "crop_upgrade_levels", id);
        let icon = id.replace(':', "-");
        let name = called(page, &icon);
        let mut tip = vec![format!("§f{name}"), format!("§7{}: §e{}§7/46", page.say("hql.pv.milestone"), level.level), format!("§7{}: §f{}", page.say("hql.pv.gathered"), long(have))];
        tip.push(if level.need > 0.0 { format!("§f{}§7/{} §8({:.1}%)", long(level.have), long(level.need), level.part * 100.0) } else { "§6MAX".into() });
        tip.push(format!("§7{}: §a{up}§7/9", page.say("hql.pv.upgrade")));
        let best = of_crop(member, "jacobs_contest/personal_bests", id);
        if best > 0.0 {
            tip.push(format!("§7{}: §f{}", page.say("hql.pv.best"), long(best)));
        }
        Card { icon, name: format!("§f{name}"), right: format!("§e{} §a+{up}", level.level), part: Some(of(&level)), tip }
    }).collect();
    let [x, y, w] = at_;
    page.middle(&format!("§e{} §7· §a+{}", page.say("hql.pv.milestone"), page.say("hql.pv.upgrade")), [x, y, w, 10.0]);
    page.cards(cards, [x, y + 14.0, w], 136.0)
}
fn jacob(page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
    let half = (w / 2.0).floor() - 2.0;
    let medals: Vec<_> = MEDALS[..3].iter().rev().map(|(kind, colour, _)| (page.say(&format!("hql.pv.{kind}")), format!("{colour}{}", number(member, &format!("jacobs_contest/medals_inv/{kind}"))))).collect();
    let left = page.facts("hql.pv.medals", &medals, [x, y, half]);
    let lines = [
        (page.say("hql.pv.drops"), format!("§a+{}%", 2.0 * number(member, "jacobs_contest/perks/double_drops"))),
        (page.say("hql.pv.cap"), format!("§f+{}", number(member, "jacobs_contest/perks/farming_level_cap"))),
        (page.say("hql.pv.contests"), format!("§f{}", long(number(member, "jacobs_contest/played")))),
    ];
    let top = left.max(page.facts("hql.pv.jacob", &lines, [x + half + 4.0, y, w - half - 4.0]));
    let cards = CROPS.iter().map(|(id, _)| {
        let icon = id.replace(':', "-");
        let name = called(page, &icon);
        let best = at(member, "jacobs_contest/personal_bests").and_then(|b| b.get(id)).and_then(Json::number).unwrap_or(0.0);
        let medal = MEDALS.iter().rev().find(|(kind, ..)| at(member, &format!("jacobs_contest/unique_brackets/{kind}")).and_then(Json::list).is_some_and(|l| l.iter().any(|c| c.text() == Some(id))));
        let won = medal.map_or("§8-".to_owned(), |(kind, colour, _)| format!("{colour}{}", nice(kind)));
        let tip = vec![format!("§f{name}"), format!("§7{}: {won}", page.say("hql.pv.medal")), format!("§7{}: §f{}", page.say("hql.pv.best"), long(best))];
        Card { icon, name: format!("§f{name}"), right: format!("§7{} {won}", short(best).to_uppercase()), part: None, tip }
    }).collect();
    page.boxed("hql.pv.bests", [x, top, w], |page, at| page.cards(cards, at, 136.0))
}

/// The attributes, by level: what went into each and what is kept in the Hunting Box.
fn attributes(page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3], (seek, seeking): (&crate::field::Field, bool)) -> f32 {
    let stacks = at(member, "attributes/stacks");
    let owned = at(member, "shards/owned").and_then(Json::list).unwrap_or_default();
    if entries(stacks).is_empty() && owned.is_empty() {
        return page.note("hql.pv.no_attributes", x, y + 12.0, w);
    }
    let mut all: Vec<_> = crate::shards::ALL.iter().map(|shard| {
        let had = stacks.and_then(|s| s.get(&shard.id)).and_then(Json::number).unwrap_or(0.0).clamp(0.0, 1e6) as u32;
        let kind = shard.market.trim_start_matches("SHARD_");
        let kept = owned.iter().find(|o| o.get("type").and_then(Json::text).is_some_and(|t| t.eq_ignore_ascii_case(kind)));
        (shard, had, shard.level(had), kept.map_or(0.0, |o| number(o, "amount_owned")))
    }).collect();
    all.sort_by(|a, b| b.2.0.cmp(&a.2.0).then(b.0.tier.cmp(&a.0.tier)).then(a.0.attribute.cmp(&b.0.attribute)));
    let (open, full) = (all.iter().filter(|a| a.2.0 > 0).count(), all.iter().filter(|a| a.2.2 == 0).count());
    let missing: u32 = all.iter().map(|a| a.0.most().saturating_sub(a.1)).sum();
    let half = (w / 2.0).floor() - 2.0;
    let lines = [
        (page.say("hql.pv.unlocked"), format!("§f{open}§7/{}", all.len())),
        (page.say("hql.shards.maxed"), format!("§6{full}§7/{}", all.len())),
    ];
    let left = page.facts("hql.pv.attributes", &lines, [x, y, half]);
    let lines = [
        (page.say("hql.shards.missing"), format!("§f{}", long(f64::from(missing)))),
        (page.say("hql.pv.fusions"), format!("§f{}", long(number(member, "shards/fused")))),
    ];
    let top = left.max(page.facts("hql.shards.count", &lines, [x + half + 4.0, y, w - half - 4.0]));
    // The search, in the way of the other boxes.
    let rect = [x, top, w, 16.0];
    let lit = seeking || page.p.hover(rect);
    page.p.framed(rect, if lit { paint::ORANGE } else { paint::EDGE }, paint::WELL);
    page.p.glass(x + 4.0, top + 4.0, if seeking { paint::ORANGE } else { paint::FAINT });
    if seek.text.is_empty() && !seeking {
        let hint = page.p.fit(&page.say("hql.pv.seek"), w - 22.0);
        page.p.text(&hint, x + 16.0, top + 4.0, paint::FAINT);
    } else {
        seek.draw(page.p, [x + 16.0, top + 4.0], w - 22.0, paint::WHITE, seeking, page.world.millis());
    }
    // What of it shows can be clicked.
    let (from, to) = (top.max(page.view[1]), (top + 16.0).min(page.view[1] + page.view[3]));
    if to > from {
        page.p.zone([x, from, w, to - from], Action::Profile(super::Pv::Seek));
    }
    let top = top + 20.0;
    let asked = seek.text.to_lowercase();
    all.retain(|a| a.0.is(&asked));
    if all.is_empty() {
        return page.note("hql.nothing", x, top + 12.0, w);
    }
    let cards = all.into_iter().map(|(shard, had, (level, into, need), kept)| {
        let colour = if level > 0 { COLOURS[shard.tier] } else { "§8" };
        let sign = if level > 0 { crate::price::roman(level as i64) } else { "-".into() };
        // As the shard itself tells it, then how far the player is.
        let mut tip = vec![format!("{} Shard", shard.short())];
        tip.extend(shard.about().map(str::to_owned));
        if level > 1 {
            tip.push(format!("§8{}", page.say("hql.pv.first_level")));
        }
        tip.extend([String::new(), shard.kind().to_owned()]);
        let (own, end) = (if kept > 0.0 { "§a" } else { "§c" }, if need == 0 { "§a" } else { "§e" });
        tip.push(format!("§7{}: {own}{}", page.say("hql.shards.in_box"), long(kept)));
        tip.push(format!("§7{}: {end}{}§7/§a{}", page.say("hql.pv.syphoned"), had.min(shard.most()), shard.most()));
        tip.push(format!("§7{}: {end}{level}§7/§a10", page.say("hql.pv.rank")));
        if need > 0 {
            tip.push(format!("§7{} {}: §e{into}§7/{need}", page.say("hql.pv.rank"), crate::price::roman(level as i64 + 1)));
        }
        let right = if need == 0 { format!("§6{sign}") } else { format!("{}{sign}", if level > 0 { "§f" } else { "§8" }) };
        let part = if need == 0 { 1.0 } else { f64::from(had) / f64::from(shard.most()) };
        Card { icon: shard.item.to_owned(), name: format!("{colour}{}", shard.attribute), right, part: Some(part), tip }
    }).collect();
    page.cards(cards, [x, top, w], 136.0)
}

fn fishing(page: &mut Page<'_, '_>, member: &Json, [x, y, w]: [f32; 3]) -> f32 {
    let half = (w / 2.0).floor() - 2.0;
    let level = skill(member, SKILLS[2]);
    let stat = |path: &str| format!("§f{}", long(number(member, path)));
    let lines = [
        ("Fishing".into(), format!("§b{}", exact(&level))),
        (page.say("hql.pv.creatures"), stat("player_stats/sea_creature_kills")),
        (page.say("hql.pv.sharks"), stat("leveling/fishing_festival_sharks_killed")),
        (page.say("hql.pv.rank_trophy"), {
            let rank = at(member, "trophy_fish/rewards").and_then(Json::list).unwrap_or_default().iter().filter_map(Json::number).fold(0.0, f64::max);
            METALS.get((rank as usize).wrapping_sub(1)).map_or("§8-".into(), |(kind, colour)| format!("{colour}{}", nice(kind)))
        }),
    ];
    let left = page.boxed("hql.pv.fishing", [x, y, half], |page, [x, y, w]| {
        page.bar([x, y + 1.0, w, 3.0], of(&level));
        page.lines(&lines, x - 3.0, y + 8.0, w + 6.0) - 3.0
    });
    let lines = [
        (page.say("hql.pv.in_all_caught"), stat("player_stats/items_fished/total")),
        (page.say("hql.pv.normal"), stat("player_stats/items_fished/normal")),
        (page.say("hql.pv.treasure"), stat("player_stats/items_fished/treasure")),
        (page.say("hql.pv.large"), stat("player_stats/items_fished/large_treasure")),
        (page.say("hql.pv.trophies"), stat("trophy_fish/total_caught")),
    ];
    let top = left.max(page.facts("hql.pv.caught", &lines, [x + half + 4.0, y, w - half - 4.0]));
    // "sulphur_skitter_gold" is how many of the gold ones; without a metal, how many in all.
    let caught = |name: &str| at(member, "trophy_fish").and_then(|t| t.get(name)).and_then(Json::number).unwrap_or(0.0);
    let cards = FISH.iter().map(|name| {
        let each = METALS.map(|(metal, colour)| (metal, colour, caught(&format!("{name}_{metal}"))));
        let best = each.iter().rev().find(|e| e.2 > 0.0).map_or("bronze", |e| e.0);
        let icon = format!("{}_{}", name.to_uppercase(), best.to_uppercase());
        let shown = called(page, &icon);
        let shown = [" BRONZE", " SILVER", " GOLD", " DIAMOND"].iter().fold(shown, |n, m| n.trim_end_matches(m).to_owned());
        let colour = each.iter().find(|e| e.0 == best && e.2 > 0.0).map_or("§8", |e| e.1);
        let mut tip = vec![format!("{colour}{shown}"), format!("§7{}: §f{}", page.say("hql.pv.in_all_caught"), long(caught(name)))];
        tip.extend(each.iter().map(|(metal, colour, n)| format!("{colour}{}: §f{}", nice(metal), long(*n))));
        let had = each.iter().filter(|e| e.2 > 0.0).count();
        Card { icon, name: format!("{colour}{shown}"), right: format!("§7{}", short(caught(name)).to_uppercase()), part: Some(had as f64 / 4.0), tip }
    }).collect();
    page.boxed("hql.pv.trophies", [x, top, w], |page, at| page.cards(cards, at, 130.0))
}

/// What a profile is worth.
#[derive(Debug, Default)]
pub(super) struct Fortune {
    pub total: f64,
    /// Of the items, those nobody can sell.
    pub bound: f64,
    /// Keys of the language file.
    pub parts: Vec<(&'static str, f64)>,
    pub best: Vec<(String, f64)>,
}
/// What the server said is on an item, as the game has it.
fn compound(json: &Json) -> Compound {
    entries(Some(json)).iter().map(|(key, value)| (key.as_str().into(), tagged(value))).collect()
}
fn tagged(json: &Json) -> Tag {
    match json {
        Json::Null => Tag::Byte(0),
        Json::Bool(on) => Tag::Byte(i8::from(*on)),
        Json::Number(n) if n.fract() == 0.0 => Tag::Long(*n as i64),
        Json::Number(n) => Tag::Double(n.to_bits()),
        Json::Words(text) => Tag::String(text.as_str().into()),
        Json::List(all) => Tag::List(all.iter().map(tagged).collect()),
        Json::Map(_) => Tag::Compound(compound(json)),
    }
}
/// The id, the count, the lines and what is on it of slot `n` of `place`.
pub(super) fn read_item(profile: &Json, place: &str, n: usize) -> Option<(String, f64, Vec<String>, Option<Compound>)> {
    let slot = profile.get("items")?.get(place)?.list()?.get(n)?.list()?;
    let [Json::Words(id), Json::Number(count), lines @ ..] = slot else { return None };
    let on = profile.get("on").and_then(|on| on.get(place)?.get(&n.to_string())).map(compound);
    Some((id.clone(), *count, lines.iter().filter_map(Json::text).map(str::to_owned).collect(), on))
}
pub(super) fn fortune(prices: &Prices, data: &Data, profile: &Json) -> Fortune {
    let mut found = Fortune::default();
    let member = profile.get("member").unwrap_or(&Json::Null);
    let coins = number(member, "currencies/coin_purse") + number(profile, "bank") + number(member, "profile/bank_account");
    let mut best: Vec<(String, f64)> = Vec::new();
    let mut parts = [("hql.pv.w_coins", coins), ("hql.pv.w_worn", 0.0), ("hql.pv.w_inventory", 0.0), ("hql.pv.w_storage", 0.0), ("hql.pv.w_accessories", 0.0), ("hql.pv.w_pets", 0.0), ("hql.pv.w_sacks", 0.0), ("hql.pv.w_essence", 0.0)];
    for (place, slots) in entries(profile.get("items")) {
        let part = match place.as_str() {
            place if place.starts_with("rift_") => continue,
            "armor" | "equipment" => 1,
            place if place.starts_with("wardrobe") => 1,
            "inventory" => 2,
            "accessories" => 4,
            _ => 3,
        };
        for n in 0..count(Some(slots)) {
            let Some((id, many, lines, on)) = read_item(profile, place, n) else { continue };
            let each = prices.each(data, on.as_ref(), &lines, data.find(&id));
            let worth = if each > 0.0 { each } else { prices.any(&id).unwrap_or(0.0) } * many;
            if worth <= 0.0 {
                continue;
            }
            parts[part].1 += worth;
            if lines.iter().skip(1).any(|l| l.contains("Soulbound")) {
                found.bound += worth;
            }
            best.push((lines.first().cloned().unwrap_or(id), worth));
        }
    }
    for pet in at(member, "pets_data/pets").and_then(Json::list).unwrap_or_default() {
        let text = |key: &str| pet.get(key).and_then(Json::text);
        let (Some(kind), Some(tier)) = (text("type"), text("tier")) else { continue };
        let Some(rank) = levels::TIERS.iter().position(|t| *t == tier) else { continue };
        let level = levels::pet(kind, rank, number(pet, "exp")).level;
        let price = |level: u32| prices.any(&format!("LVL_{level}_{tier}_{kind}"));
        // Between two that are sold, its price goes with its level.
        let between = |low: u32, high: u32| match (price(low), price(high)) {
            (Some(a), Some(b)) => Some(a + (b - a).max(0.0) * f64::from(level.min(high) - low) / f64::from(high - low)),
            (a, b) => if level >= high { b.or(a) } else { a },
        };
        let own = if level > 100 { between(100, 200) } else { between(1, 100) }.unwrap_or(0.0);
        let held = text("heldItem").and_then(|id| prices.any(id)).unwrap_or(0.0);
        let skin = text("skin").and_then(|id| prices.any(&format!("PET_SKIN_{id}"))).unwrap_or(0.0);
        let worth = own + held + skin;
        parts[5].1 += worth;
        if pet.get("petSoulbound").is_some_and(Json::is_true) {
            found.bound += worth;
        }
        best.push((format!("§7[Lvl {level}] {}{}", COLOURS[rank], nice(kind)), worth));
    }
    let sum = |all: Option<&Json>, each: &dyn Fn(&str, &Json) -> f64| entries(all).iter().map(|(id, n)| each(id, n)).sum::<f64>();
    parts[6].1 = sum(at(member, "inventory/sacks_counts"), &|id, n| n.number().unwrap_or(0.0).max(0.0) * prices.any(id).unwrap_or(0.0));
    parts[7].1 = sum(at(member, "currencies/essence"), &|id, n| number(n, "current") * prices.any(&format!("ESSENCE_{id}")).unwrap_or(0.0));
    best.sort_by(|a, b| b.1.total_cmp(&a.1));
    best.truncate(5);
    best.retain(|b| b.1 > 0.0);
    found.total = parts.iter().map(|p| p.1).sum();
    (found.parts, found.best) = (parts.to_vec(), best);
    found
}