//! The overlays fed by boss bars, labels and chat, and the timers.
use crate::compat::ClientCompat as _;
use crate::extras::{Banner, Pace, wear_colour};
use crate::feeds::{self, Bombs, Gauge, Label, Mob, Tower};
use crate::paint::{GOLD, GREY, WHITE, faded, outlined};
use crate::rules::{Effect, Stat};
use crate::settings::{number, on};
use crate::styled::coded;
use crate::trackers::Trackers;
use crate::work::Work;
use mod_api::{ClientHost, DrawContext, GuiDraw, Hand};
use std::collections::{BTreeMap, VecDeque};

const MINUTE: u64 = 60_000;
const NOTICE: u64 = 3000;
const BIG: u64 = 2500;
/// From an aura's announcement to its strike.
const AURA: u64 = 3200;
const LINE: f32 = 10.0;

#[derive(Default)]
pub struct Live {
    pub bombs: Bombs,
    pub world: String,
    pub watch: Watch,
    pub mob: Option<Mob>,
    gauges: Vec<(Gauge, f32)>,
    tower: Option<Tower>,
    /// By the entity that carries the label: name, seconds and when it said so.
    totems: BTreeMap<i32, (String, u32, u64)>,
    kills: VecDeque<(u64, u64)>,
    /// Kills and their XP since the game started.
    pub killed: [u64; 2],
    counted: BTreeMap<i32, u64>,
    notices: VecDeque<(String, u64)>,
    dead: bool,
    wars: Vec<(u32, String)>,
    siege: Siege,
    /// When the last aura was announced.
    aura: Option<u64>,
    curse: Option<(f32, u64)>,
    /// A large word, until when it stays.
    pub big: Option<(String, u64)>,
    /// Effects already warned about.
    warned: Vec<String>,
    worn_out: Option<u32>,
    pub work: Work,
    pub track: Trackers,
    /// The blood pool's last share, when it last fell far, and when Blood Sorrow was heard.
    blood: Option<f32>,
    spilt: Option<u64>,
    sorrow_heard: Option<u64>,
    sorrow: Option<u64>,
    pub banner: Banner,
    pub pace: Pace,
    /// Worn gear that wears out: name, what is left and the most.
    pub gear: Vec<(String, u32, u32)>,
    /// The last spell and its price, until when it stays.
    pub cast: Option<(String, u64)>,
    /// The totem already warned about, by its entity.
    ending_totem: Option<i32>,
}

/// How fast a tower falls.
#[derive(Default)]
struct Siege {
    place: String,
    /// The tower's health over the last seconds.
    seen: VecDeque<(u64, f64)>,
    /// When it was first hurt, and its health then.
    begun: Option<(u64, f64)>,
}

impl Siege {
    fn look(&mut self, tower: Option<&Tower>, now: u64) {
        const SPAN: u64 = 5000;
        let Some(tower) = tower else { return };
        if self.place != tower.place || self.seen.back().is_some_and(|(at, _)| at + 60_000 < now) {
            *self = Self { place: tower.place.clone(), ..Self::default() };
        }
        if let Some((_, before)) = self.seen.back().filter(|(_, before)| tower.health < *before) {
            self.begun.get_or_insert((now, *before));
        }
        self.seen.push_back((now, tower.health));
        while self.seen.front().is_some_and(|(at, _)| at + SPAN < now) {
            self.seen.pop_front();
        }
    }

    /// Damage a second over the last seconds and since it began, and the seconds left.
    fn pace(&self) -> Option<[f64; 3]> {
        let pace = |(from, high): (u64, f64), (to, low): (u64, f64)| (high - low).max(0.0) * 1000.0 / to.saturating_sub(from).max(1000) as f64;
        let last = *self.seen.back()?;
        let whole = pace(self.begun?, last);
        (whole > 0.0).then(|| [pace(self.seen[0], last), whole, last.1 / whole])
    }
}

/// A stopwatch of the player's own.
#[derive(Default)]
pub struct Watch {
    since: Option<u64>,
    kept: u64,
}

impl Watch {
    pub fn toggle(&mut self, now: u64) {
        match self.since.take() {
            Some(since) => self.kept += now.saturating_sub(since),
            None => self.since = Some(now),
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn shown(&self, now: u64) -> Option<u64> {
        let total = self.kept + self.since.map_or(0, |since| now.saturating_sub(since));
        (self.since.is_some() || total > 0).then_some(total)
    }
}

pub fn clock(seconds: u64) -> String {
    match seconds / 3600 {
        0 => format!("{}:{:02}", seconds / 60, seconds % 60),
        hours => format!("{hours}:{:02}:{:02}", seconds / 60 % 60, seconds % 60),
    }
}

impl Live {
    /// What outlives a change of world.
    pub fn kept(self) -> Self {
        Self { killed: self.killed, bombs: self.bombs, watch: self.watch, work: self.work, ..Self::default() }
    }

    pub fn say(&mut self, line: String, now: u64) {
        const MOST: usize = 3;
        self.notices.retain(|(old, _)| *old != line);
        self.notices.push_back((line, now + NOTICE));
        while self.notices.len() > MOST {
            self.notices.pop_front();
        }
    }

    pub fn label(&mut self, entity: i32, text: &str, own: &str, now: u64) {
        if let Some(seconds) = feeds::curse(text) {
            // Several mobs may be cursed: the one with the most time left counts.
            if self.curse.is_none_or(|(left, seen)| seconds >= left - now.saturating_sub(seen) as f32 / 1000.0) {
                self.curse = Some((seconds, now));
            }
        }
        self.work.label(entity, text, now);
        self.track.label(entity, text, own, now);
        match feeds::label(text, own) {
            Some(Label::Totem { name, seconds }) => {
                self.totems.insert(entity, (name, seconds, now));
            }
            // One label is sent again as it moves and fades.
            Some(Label::Kill { xp }) if self.counted.insert(entity, now).is_none() => {
                self.kills.push_back((now, xp));
                self.killed = [self.killed[0] + 1, self.killed[1] + xp];
            }
            _ => {}
        }
    }

    pub fn shout(&mut self, word: &str, now: u64) {
        self.big = Some((word.to_owned(), now + BIG));
    }

    /// A guild tower's aura is announced as a subtitle and strikes a little later.
    pub fn subtitle(&mut self, text: &str, now: u64) {
        if text.contains("Aura") && self.aura.is_none_or(|at| at + AURA < now) {
            self.aura = Some(now);
        }
    }

    /// The war that starts first.
    pub fn next_war(&self) -> Option<&str> {
        self.wars.iter().min_by_key(|(seconds, _)| *seconds).map(|(_, place)| place.as_str())
    }

    /// Reads the wars to come. True when there is a new one.
    pub fn wars(&mut self, lines: &[String]) -> bool {
        let before = std::mem::replace(&mut self.wars, lines.iter().filter_map(|line| feeds::war(line)).collect());
        self.wars.iter().any(|(_, place)| before.iter().all(|(_, old)| old != place))
    }

    /// True once when your own totem has two seconds left.
    pub fn totem_ends(&mut self, now: u64) -> bool {
        const LAST: u64 = 2000;
        let ends = |(_, seconds, seen): &(String, u32, u64)| seen + u64::from(*seconds) * 1000;
        let soon = self.totems.iter().find(|(_, totem)| totem.0 == "Totem" && ends(totem) <= now + LAST && ends(totem) > now);
        let entity = soon.map(|(entity, _)| *entity);
        let new = entity.is_some() && entity != self.ending_totem;
        self.ending_totem = entity.or(self.ending_totem);
        new
    }

    /// Names an effect once when it has few seconds left.
    pub fn ending(&mut self, effects: &[Effect], limit: u32) -> Option<String> {
        self.warned.retain(|name| effects.iter().any(|e| e.name == *name && e.seconds <= limit));
        let effect = effects.iter().find(|e| e.seconds <= limit && !self.warned.contains(&e.name))?;
        self.warned.push(effect.name.clone());
        Some(format!("{} ends in {} s", effect.name, effect.seconds))
    }

    /// True once each time the held item falls to the limit, and again when it breaks.
    pub fn wearing(&mut self, left: Option<(u32, u32)>, limit: f32) -> Option<bool> {
        let (now, most) = left?;
        let level = if now == 0 { 2 } else { u32::from(now as f32 <= most as f32 * limit) };
        let before = self.worn_out.replace(level);
        (level > before.unwrap_or(0)).then_some(level == 2)
    }

    pub fn hear_sorrow(&mut self, now: u64) {
        self.sorrow_heard = Some(now);
    }

    /// Blood Sorrow begins when its sound comes with the blood pool emptying. How long it lasts
    /// depends on the weapon and the Acolyte aspect.
    fn sorrow(&mut self, host: &dyn ClientHost, now: u64) {
        const TOGETHER: u64 = 500;
        let pool = self.gauges.iter().find(|(gauge, _)| gauge.name == "Blood Pool").map(|(gauge, bar)| gauge.share.unwrap_or(*bar));
        if self.blood.is_some_and(|before| before - pool.unwrap_or(0.0) > 0.5) {
            self.spilt = Some(now);
        }
        self.blood = pool;
        let recent = |at: Option<u64>| at.is_some_and(|at| at + TOGETHER >= now);
        if recent(self.spilt) && recent(self.sorrow_heard) {
            (self.spilt, self.sorrow_heard) = (None, None);
            let resonance = host
                .local_held_stack(Hand::Main)
                .and_then(|stack| stack.display_name_plain(host))
                .is_some_and(|name| name.contains("Resonance"));
            let bonus = [0, 250, 250, 500][(number(host, "acolyte") as usize).min(3)];
            self.sorrow = Some(now + if resonance { 1250 + bonus } else { 5000 + 4 * bonus });
        }
    }

    /// Reads the boss bars and tab list. True when the player has just died.
    pub fn look(&mut self, host: &dyn ClientHost, now: u64) -> bool {
        let session = host.client_session();
        if let Some(world) = session
            .client_tab_list()
            .and_then(|tab| tab.entries.iter().find_map(|entry| feeds::world(&coded(&entry.display))))
        {
            self.world = world;
        }
        self.gauges.clear();
        (self.mob, self.tower) = (None, None);
        let mut dead = false;
        for bar in session.client_boss_bars().unwrap_or_default() {
            let title = coded(&bar.name);
            if let Some(gauge) = feeds::gauge(&title) {
                self.gauges.push((gauge, bar.progress));
            } else if let Some(tower) = feeds::tower(&title) {
                self.tower = Some(tower);
            } else if let Some(mob) = feeds::mob(&title) {
                self.mob = Some(mob);
            } else {
                self.bombs.see(&title, &self.world, now);
                dead |= feeds::is_death(&title);
            }
        }
        self.siege.look(self.tower.as_ref(), now);
        self.track.forget_old(now);
        if dead {
            self.track.died();
        }
        self.sorrow(host, now);
        self.bombs.forget_old(now);
        self.totems.retain(|_, (_, seconds, seen)| now < *seen + u64::from(*seconds) * 1000 + 1000);
        self.kills.retain(|(at, _)| at + MINUTE > now);
        self.counted.retain(|_, at| *at + MINUTE > now);
        self.notices.retain(|(_, until)| *until > now);
        dead && !std::mem::replace(&mut self.dead, dead)
    }

    /// The column at the left, from `y` down. Gives the next free line.
    pub fn draw_column(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mut y: f32, now: u64) -> f32 {
        let mut line = |draw: &mut dyn DrawContext, text: &str, colour: u32| {
            draw.text(text, [4.0, y], colour, true);
            y += LINE;
        };
        if on(host, "totems") {
            for (name, seconds, seen) in self.totems.values() {
                let left = (seen + u64::from(*seconds) * 1000).saturating_sub(now) / 1000;
                line(draw, &format!("{name} {}", clock(left)), 0xFFE0_A0F0);
            }
        }
        if on(host, "trackers") {
            for (text, colour) in self.track.lines() {
                line(draw, &text, colour);
            }
        }
        if let Some(damage) = self.track.damage(now).filter(|_| on(host, "damage")) {
            let [last, mean] = damage.map(feeds::short);
            line(draw, &format!("Damage {last} a second, {mean} over 10 s"), 0xFFFF_B080);
        }
        if on(host, "bombs") {
            for bomb in self.bombs.0.iter().take(number(host, "bombs_most") as usize) {
                let here = bomb.world == self.world;
                let left = clock(bomb.until.saturating_sub(now) / 1000);
                let world = if on(host, "streamer") && here { "Here" } else { &bomb.world };
                line(draw, &format!("{world} {} {left}", bomb.kind.name()), if here { GOLD } else { WHITE });
            }
        }
        if on(host, "combat_xp") && !self.kills.is_empty() {
            let xp: u64 = self.kills.iter().map(|(_, xp)| xp).sum();
            line(draw, &format!("{} kills, {} XP a minute", self.kills.len(), feeds::short(xp as f64)), 0xFF90_E0FF);
        }
        if on(host, "wars") {
            for (seconds, place) in &self.wars {
                line(draw, &format!("{} {place}", clock(u64::from(*seconds))), if *seconds < 60 { 0xFFFF_7070 } else { WHITE });
            }
        }
        if let Some((seconds, seen)) = self.curse.filter(|_| on(host, "curse")) {
            let left = seconds - now.saturating_sub(seen) as f32 / 1000.0;
            if left > 0.0 {
                line(draw, &format!("Curse {left:.1}s"), if left < 2.0 { 0xFFFF_7070 } else { 0xFF80_FF80 });
            }
        }
        if let Some(left) = self.sorrow.and_then(|end| end.checked_sub(now)).filter(|_| on(host, "sorrow")) {
            line(draw, &format!("Blood Sorrow {:.1}s", left as f32 / 1000.0), 0xFFFF_7070);
        }
        if let Some(work) = self.work.status(now).filter(|_| on(host, "work")) {
            line(draw, &work, 0xFFB0_E890);
        }
        if let Some(time) = self.watch.shown(now) {
            line(draw, &format!("{}.{}", clock(time / 1000), time / 100 % 10), GOLD);
        }
        if on(host, "info") {
            let session = host.client_session();
            let fps = session.client_frame_stats().map_or(0, |stats| stats.fps.round() as u32);
            let ping = session.client_latency().unwrap_or(0);
            let pace = self.pace.ticks().map(|ticks| format!(" {ticks:.1} TPS")).unwrap_or_default();
            let world = if on(host, "streamer") { "" } else { &self.world };
            line(draw, &format!("{world} {fps} FPS {ping} ms{pace}"), GREY);
        }
        if on(host, "gear_wear") {
            for (name, now, most) in &self.gear {
                line(draw, &format!("{name} {now}/{most}"), wear_colour(*now, *most));
            }
        }
        y
    }

    /// The tower under attack and notices, stacked up from the hotbar.
    pub fn draw_middle(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, now: u64) {
        const STEP: f32 = 13.0;
        let [width, height] = draw.size();
        // Wynncraft shows the clicks of a spell 62 to 82 above the edge.
        let mut y = height - number(host, "middle_y") as f32;
        if let Some((line, _)) = self.cast.as_ref().filter(|(_, until)| *until > now && on(host, "cast_message")) {
            outlined(draw, line, [width / 2.0, y + 5.0], 1.0, 0x90_E0FF, 1.0);
            y -= STEP;
        }
        if let Some((word, _)) = self.big.as_ref().filter(|(_, until)| *until > now) {
            outlined(draw, word, [width / 2.0, height * 0.3], 2.5, 0xFF_D35C, 1.0);
        }
        if let Some((place, strength)) = self.banner.shown(now).filter(|_| on(host, "place_banner")) {
            outlined(draw, place, [width / 2.0, height * 0.18], 2.0, 0xFF_F2D0, strength);
        }
        let bar = |draw: &mut dyn DrawContext, y: f32, share: f32, colour: u32| {
            const WIDE: f32 = 60.0;
            let x = ((width - WIDE) / 2.0).round();
            draw.fill([x - 1.0, y - 1.0, WIDE + 2.0, 5.0], 0xA000_0000);
            draw.fill([x, y, WIDE * share.clamp(0.0, 1.0), 3.0], colour);
        };
        if on(host, "jump_bar") && host.jumpable_vehicle().is_some() && host.jump_riding_scale() > 0.0 {
            bar(draw, height / 2.0 + 14.0, host.jump_riding_scale(), 0xFF60_D0FF);
        }
        if let Some(left) = host.local_held_cooldown_percent(Hand::Main).filter(|left| *left > 0.0 && on(host, "held_cooldown")) {
            bar(draw, height / 2.0 + 21.0, left, 0xFFFF_C040);
        }
        let mut lines: Vec<(String, u32)> = Vec::new();
        if on(host, "tower")
            && let Some(tower) = &self.tower
        {
            let [low, high] = tower.hits.map(feeds::short);
            lines.push((format!("{}: {} health, hits {low}-{high} a second", tower.place, feeds::short(tower.health)), 0xFF_A0A0));
            if let Some([recent, whole, left]) = self.siege.pace() {
                let [recent, whole] = [recent, whole].map(feeds::short);
                lines.push((format!("Team: {recent} a second now, {whole} overall, falls in {}", clock(left as u64)), 0xFF_E080));
            }
        }
        if let Some(left) = self.aura.and_then(|at| (at + AURA).checked_sub(now)).filter(|_| on(host, "aura")) {
            outlined(draw, &format!("Aura {:.1}", left as f32 / 1000.0), [width / 2.0, height * 0.36], 2.0, 0x60_FFFF, 1.0);
        }
        lines.extend(self.notices.iter().map(|(line, _)| (line.clone(), 0xFF_9060)));
        for (line, colour) in lines {
            outlined(draw, &line, [width / 2.0, y + 5.0], 1.0, colour, 1.0);
            y -= STEP;
        }
    }

    /// Class bars, stacked up at the left of the hotbar, under the chat.
    pub fn draw_gauges(&self, draw: &mut dyn DrawContext) {
        let [width, mut y] = draw.size();
        for (gauge, progress) in &self.gauges {
            y -= BAR_TALL + 1.0;
            draw_bar(draw, [width / 2.0 - HOTBAR - BAR_WIDE, y], &gauge.label(), gauge.share.unwrap_or(*progress), gauge.colour);
        }
    }

    /// How far left of the hotbar the goals may reach.
    pub fn goals_end(&self, host: &dyn ClientHost, width: f32) -> f32 {
        let bars = !self.gauges.is_empty() && on(host, "ability_bars");
        width / 2.0 - HOTBAR - if bars { BAR_WIDE + 8.0 } else { 0.0 }
    }

    pub fn in_war(&self) -> bool {
        self.tower.is_some()
    }

    pub fn replaces(&self, host: &dyn ClientHost, title: &str) -> bool {
        on(host, "ability_bars") && feeds::gauge(title).is_some()
    }
}

/// Wynntils' colour for each kind of activity.
fn activity_colour(kind: &str) -> u32 {
    match kind {
        "Quest" => 0xFF29_CC96,
        "Storyline Quest" => 0xFF33_B33B,
        "Mini-Quest" => 0xFFB3_8FAD,
        "World Event" => 0xFF00_BDBF,
        "Cave" => 0xFFFF_8C19,
        "Dungeon" => 0xFFCC_6677,
        "Raid" => 0xFFD6_401E,
        "Boss Altar" => 0xFFF2_D349,
        "Lootrun Camp" => 0xFF33_99CC,
        "Mount Enclosure" => 0xFF8F_663D,
        "Time Trial" => 0xFF1E_BF97,
        _ => 0xFFA1_C3E6,
    }
}

/// The tracked activity and what to do, under the coordinates in the corner, as Wynntils' content
/// tracker shows it.
pub fn draw_tracker(draw: &mut dyn DrawContext, tracked: &crate::quest::Tracked) {
    const TOP: f32 = 14.0;
    const EDGE: f32 = 5.0;
    const ICON: f32 = 16.0;
    let [width, _] = draw.size();
    let most = (width * 0.36).clamp(100.0, 260.0);
    let lines = crate::quest::wrapped(&tracked.task, |line| draw.text_width(line) <= most);
    let title = crate::quest::wrapped(&format!("{} - {}", tracked.kind, tracked.name), |line| draw.text_width(line) <= most - ICON);
    let wide = lines.iter().map(|line| draw.text_width(line)).chain(title.iter().map(|line| draw.text_width(line) + ICON)).fold(0.0, f32::max);
    let left = width - EDGE - wide;
    let mut paint = crate::paint::Paint::new();
    paint.icon(crate::world::icon(tracked.icon()), [left + 5.0, TOP + 4.0], 0.7, 0.0, 0xFFFF_FFFF);
    paint.draw(draw);
    let colour = activity_colour(&tracked.kind);
    let title = title.iter().map(|line| (line, ICON, colour));
    for (i, (line, indent, colour)) in title.chain(lines.iter().map(|line| (line, 0.0, 0xFFFF_FFFF))).enumerate() {
        draw.text(line, [left + indent, TOP + i as f32 * 10.0], colour, true);
    }
}

/// The daily and weekly objectives in the bottom left corner, below the chat. They stand side by
/// side as far as the hotbar leaves room, and above each other after that.
pub fn draw_goals(draw: &mut dyn DrawContext, goals: &[crate::quest::Goal], end: f32) {
    const TALL: f32 = 23.0;
    let height = draw.size()[1];
    let (mut x, mut y) = (4.0, height - TALL - 1.0);
    for goal in goals {
        let title = format!("{}{}", if goal.bonus { "★ " } else { "" }, goal.title);
        let wide = draw.text_width(&title).max(draw.text_width(&goal.text));
        if x > 4.0 && x + wide > end {
            (x, y) = (4.0, y - TALL - 2.0);
        }
        let colour = if goal.title == "Daily Objective" { 0xFFFF_5555 } else { 0xFF55_FFFF };
        let done = goal.have as f32 / goal.want.max(1) as f32;
        draw.text(&title, [x, y], colour, true);
        draw.text(&goal.text, [x, y + 10.0], if done >= 1.0 { crate::paint::GREEN } else { crate::paint::WHITE }, true);
        draw.fill([x, y + 20.0, wide, 2.0], 0x9000_0000);
        draw.fill([x, y + 20.0, wide * done.min(1.0), 2.0], colour);
        x += wide + 12.0;
    }
}

/// From the middle of the screen to past the leaves around Wynncraft's hotbar.
const HOTBAR: f32 = 106.0;
const BAR_WIDE: f32 = 81.0;
const BAR_TALL: f32 = 18.0;

/// A bar as Wynntils draws it: its words over a rounded strip.
fn draw_bar(draw: &mut dyn DrawContext, at: [f32; 2], words: &str, share: f32, colour: u32) {
    let [x, y] = at.map(f32::round);
    let scale = (BAR_WIDE / draw.text_width(words).max(1.0)).min(1.0);
    outlined(draw, words, [x + BAR_WIDE / 2.0, y + 5.0], scale, colour & 0xFF_FFFF, 1.0);
    let mut paint = crate::paint::Paint::new();
    paint.bar([x as i32, y as i32 + 10], share, colour);
    paint.draw(draw);
}

/// Combat experience at the right of the hotbar; the strip above it only fills in steps of 2%.
pub fn draw_xp(draw: &mut dyn DrawContext, bar: &crate::rules::ActionBar) {
    let Some(xp) = bar.xp else { return };
    let [width, height] = draw.size();
    let percent = xp.share() * 100.0;
    let need = bar.level.filter(|_| !xp.profession).and_then(feeds::level_needs);
    let words = match need {
        Some(need) => format!("{}/{} ({percent:.0}%)", feeds::short(need * f64::from(xp.share())), feeds::short(need)),
        None => format!("{} {percent:.0}%", if xp.profession { "Profession" } else { "XP" }),
    };
    draw_bar(draw, [width / 2.0 + HOTBAR, height - BAR_TALL - 1.0], &words, xp.share(), 0xFF55_FF55);
}

/// The rest of the sidebar, where the game would have drawn it.
pub fn draw_sidebar(draw: &mut dyn DrawContext, lines: &[&str]) {
    const LINE: f32 = 9.0;
    let [width, height] = draw.size();
    let lines: Vec<String> = lines.iter().map(|line| line.replace(['À', '֎'], "")).collect();
    let wide = lines.iter().map(|line| draw.text_width(line)).fold(0.0, f32::max);
    let tall = lines.len() as f32 * LINE;
    let (left, top) = (width - wide - 3.0, (height / 2.0 + tall / 3.0 - tall).round());
    if !lines.is_empty() {
        draw.fill([left - 2.0, top - 1.0, wide + 4.0, tall + 1.0], 0x4D00_0000);
    }
    for (i, line) in lines.iter().enumerate() {
        draw.text(line, [left, top + i as f32 * LINE], 0xFFFF_FFFF, false);
    }
}

/// A red edge that grows as health falls below the chosen share.
pub fn draw_low_health(host: &dyn ClientHost, draw: &mut dyn DrawContext, health: Stat, now: u64) {
    let limit = number(host, "low_health_at") as f32 / 100.0;
    if limit <= 0.0 || health.now == 0 || health.fraction() >= limit {
        return;
    }
    let pulse = 0.85 + 0.15 * (now as f32 / 250.0).sin();
    let alpha = (0.25 + 0.4 * (1.0 - health.fraction() / limit)) * pulse;
    draw_edge(draw, 0xE0_1010, alpha);
}

/// How strong a spell's edge is: the share of the mana that it took. None when mana only ebbed.
pub fn edge(before: Stat, after: Stat) -> Option<f32> {
    const LEAST: u32 = 3;
    let cost = before.now.saturating_sub(after.now);
    (before.max == after.max && cost >= LEAST).then(|| 0.75 * cost as f32 / before.now as f32)
}

/// Coloured bands at the top and bottom of the screen.
pub fn draw_edge(draw: &mut dyn DrawContext, rgb: u32, alpha: f32) {
    let [width, height] = draw.size().map(|v| v as i32);
    let depth = height / 5;
    let (strong, clear) = (faded(rgb, alpha), faded(rgb, 0.0));
    let _ = draw.gui_paint(&[
        GuiDraw::FillGradient { x0: 0, y0: 0, x1: width, y1: depth, top: strong, bottom: clear },
        GuiDraw::FillGradient { x0: 0, y0: height - depth, x1: width, y1: height, top: clear, bottom: strong },
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spell_shows_by_the_mana_it_took() {
        let mana = |now| Stat { now, max: 100 };
        assert_eq!((edge(mana(60), mana(30)), edge(mana(60), mana(59)), edge(mana(60), mana(90))), (Some(0.375), None, None));
        assert_eq!(edge(mana(60), Stat { now: 10, max: 50 }), None);
    }

    #[test]
    fn the_stopwatch_keeps_time_over_pauses() {
        let mut watch = Watch::default();
        assert_eq!(watch.shown(5), None);
        watch.toggle(1000);
        watch.toggle(3000);
        assert_eq!(watch.shown(9000), Some(2000));
        watch.toggle(10_000);
        assert_eq!(watch.shown(10_500), Some(2500));
        assert_eq!((clock(65), clock(3661)), ("1:05".into(), "1:01:01".into()));
    }

    #[test]
    fn a_tower_says_when_it_falls() {
        let tower = |health: f64| Some(Tower { place: "Detlas".into(), health, hits: [1.0, 2.0] });
        let mut siege = Siege::default();
        siege.look(tower(1000.0).as_ref(), 0);
        assert_eq!(siege.pace(), None);
        for (at, health) in [(1000, 1000.0), (2000, 900.0), (3000, 800.0), (4000, 700.0)] {
            siege.look(tower(health).as_ref(), at);
        }
        let [recent, whole, left] = siege.pace().unwrap();
        assert!((recent - 75.0).abs() < 1.0 && (whole - 150.0).abs() < 1.0 && (left - 700.0 / 150.0).abs() < 0.1);
        siege.look(Some(Tower { place: "Ragni".into(), health: 5.0, hits: [1.0, 2.0] }).as_ref(), 5000);
        assert_eq!(siege.pace(), None);
    }

    #[test]
    fn warnings_come_once() {
        let mut live = Live::default();
        let low = [Effect { name: "Agility".into(), seconds: 8, colour: 0 }];
        assert!(live.ending(&low, 10).is_some() && live.ending(&low, 10).is_none());
        live.ending(&[], 10);
        assert!(live.ending(&low, 10).is_some());
        assert_eq!([50, 9, 8, 0, 0, 100, 9].map(|now| live.wearing(Some((now, 100)), 0.1)), [None, Some(false), None, Some(true), None, None, Some(false)]);
    }

    #[test]
    fn a_new_war_and_an_ending_totem_are_told_once() {
        let mut live = Live::default();
        let war = |time: &str| vec![format!("- {time} Detlas Suburbs")];
        assert!(live.wars(&war("05:23")) && !live.wars(&war("05:22")));
        live.totems.insert(7, ("Totem".to_owned(), 5, 1000));
        assert!(!live.totem_ends(2000) && live.totem_ends(4500) && !live.totem_ends(4600));
    }

    #[test]
    fn a_kill_counts_once() {
        let mut live = Live::default();
        for _ in 0..3 {
            live.label(7, "[+100 Combat XP]\n[Me]", "Me", 10);
        }
        live.label(8, "[+50 Combat XP]\n[Me]", "Me", 10);
        assert_eq!(live.kills.iter().map(|k| k.1).sum::<u64>(), 150);
    }
}
