//! The five dragons of the master mode's last phase, after NoammAddons' Wither Dragons.
use crate::compat::ClientCompat as _;

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, num, on, pick, slide, toggle};
use crate::hud::{Element, element};
use crate::mark::{Marks, Style};
use crate::pen::Pen;
use crate::rooms::Point;
use crate::run::Class;
use crate::text::cut;
use crate::wire::{Body, puff};
use crate::world::{What, World, far};
use mod_api::ClientHost;

pub const FEATURES: &[Feature] = &[feature(
    Cat::Floor7,
    "dragons",
    "Wither Dragons",
    ["The dragons of M7: when they spawn, where to shoot, and what is left of them.", "Les dragons du M7 : quand ils apparaissent, où tirer, et ce qu'il leur reste."],
    &[
        head("Dragon Timer"),
        toggle("dragons.timer", "Dragon Timer", true),
        pick("dragons.style", "Timer Style", 0, &["Milliseconds", "Seconds", "Ticks"]).on("dragons.timer"),
        toggle("dragons.symbol", "Timer Symbol", true).on("dragons.timer"),
        head("Arrow Stack"),
        toggle("dragons.stack", "Arrow Stack Indicator", true).tip("Where to aim to stack arrows on the dragon that comes.", "Où viser pour empiler des flèches sur le dragon qui arrive."),
        color("dragons.stack_color", "Indicator Color", 0xFF00_FFFF, false).on("dragons.stack"),
        slide("dragons.stack_size", "Indicator Size", 2.0, 0.1, 5.0, 0.1, "").on("dragons.stack"),
        slide("dragons.stack_width", "Indicator Thickness", 3.0, 1.0, 10.0, 0.5, "").on("dragons.stack"),
        head("Dragon Visuals"),
        toggle("dragons.boxes", "Dragon Skip Box", true),
        toggle("dragons.health", "Dragon Health", true),
        toggle("dragons.glow", "Highlight Dragons", true),
        toggle("dragons.line", "Dragon Tracer", true),
        slide("dragons.line_width", "Tracer Width", 2.0, 1.0, 5.0, 0.1, "").on("dragons.line"),
        head("Dragon Alerts"),
        toggle("dragons.time", "Send Dragon Time Alive", false),
        toggle("dragons.spray", "Send Ice Sprayed", false),
        toggle("dragons.arrows", "Send Arrows Hit", false),
        head("Dragon Priority"),
        toggle("dragons.first", "Dragon Priority", true).tip("Picks which of two dragons is yours by your class.", "Choisit lequel de deux dragons est le vôtre selon votre classe."),
        pick("dragons.solo", "Solo Priority", 0, &["Healer", "Tank"]).on("dragons.first"),
        toggle("dragons.only", "First Dragon Only", true).on("dragons.first"),
    ],
)];
pub const HUDS: &[Element] = &[element("dragons", "Dragon Spawn Timer", [480.0, 216.0], || on("dragons") && is("dragons.timer"), dragons_hud).centred().sized(3.0)];

struct Kind {
    name: &'static str,
    code: char,
    argb: u32,
    /// As the scoreboard has it.
    row: &'static str,
    spawn: Point,
    low: Point,
    high: Point,
    /// Where its flames come: x, then z.
    flames: [[f64; 2]; 2],
    /// Until when arrows count, in ticks.
    skip: u64,
    chin: [i32; 2],
    /// Where arrows are best stacked.
    stack: Point,
}
const KINDS: [Kind; 5] = [
    Kind { name: "Red", code: 'c', argb: 0xFFFF_5555, row: "Power Dragon", spawn: [27.0, 14.0, 59.0], low: [14.5, 13.0, 45.5], high: [39.5, 28.0, 70.5], flames: [[24.0, 30.0], [56.0, 62.0]], skip: 50, chin: [32, 59], stack: [28.0, 14.0, 58.0] },
    Kind { name: "Orange", code: '6', argb: 0xFFFF_AA00, row: "Flame Dragon", spawn: [85.0, 14.0, 56.0], low: [72.0, 8.0, 47.0], high: [102.0, 28.0, 77.0], flames: [[82.0, 88.0], [53.0, 59.0]], skip: 62, chin: [80, 56], stack: [85.0, 14.0, 56.0] },
    Kind { name: "Green", code: 'a', argb: 0xFF55_FF55, row: "Apex Dragon", spawn: [27.0, 14.0, 94.0], low: [7.0, 8.0, 80.0], high: [37.0, 28.0, 110.0], flames: [[23.0, 29.0], [91.0, 97.0]], skip: 52, chin: [32, 94], stack: [27.0, 14.0, 90.0] },
    Kind { name: "Blue", code: 'b', argb: 0xFF55_FFFF, row: "Ice Dragon", spawn: [84.0, 14.0, 94.0], low: [71.5, 16.0, 82.5], high: [96.5, 26.0, 107.5], flames: [[82.0, 88.0], [91.0, 97.0]], skip: 47, chin: [79, 94], stack: [84.0, 14.0, 97.0] },
    Kind { name: "Purple", code: '5', argb: 0xFFAA_00AA, row: "Soul Dragon", spawn: [56.0, 14.0, 125.0], low: [45.5, 13.0, 113.5], high: [68.5, 23.0, 136.5], flames: [[53.0, 59.0], [122.0, 128.0]], skip: 38, chin: [56, 128], stack: [56.0, 14.0, 125.0] },
];
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Dead,
    /// How many ticks before it is there.
    Spawning(i64),
    Alive,
}
#[derive(Default)]
struct Dragon {
    state: State,
    id: Option<u32>,
    since: u64,
    sprayed: Option<u64>,
    arrows: u32,
    health: f32,
    /// How long it is out of sight and off the scoreboard.
    lost: u32,
}
#[derive(Default)]
pub struct Dragons {
    all: [Dragon; 5],
    /// The one to go to.
    first: Option<usize>,
    spawned: u32,
    /// Stands that were given something to wear.
    dressed: Vec<u32>,
}

fn shown(ticks: i64) -> String {
    let symbol = |s: &'static str| if is("dragons.symbol") { s } else { "" };
    match choice("dragons.style") {
        0 => format!("{}{}", ticks * 50, symbol("ms")),
        1 => format!("{}{}", cut(ticks as f64 / 20.0, 1), symbol("s")),
        _ => format!("{ticks}{}", symbol("t")),
    }
}
fn dragons_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let dragons = &w.all.dragons;
    let first = dragons.first.and_then(|n| match dragons.all[n].state {
        State::Spawning(left) if left > 0 => Some((KINDS[n].code, left)),
        _ => None,
    });
    let (code, left) = first.or(sample.then_some(('5', 100)))?;
    Some(pen.centred(&[format!("§{code}{}", shown(left))]))
}
/// Health as "1,0b", coloured by how much that is.
fn health(n: f32) -> String {
    let code = match n { n if n >= 7.5e8 => 'a', n if n >= 5e8 => 'e', n if n >= 2.5e8 => '6', _ => 'c' };
    let n = f64::from(n);
    let text = match n { _ if n >= 1e9 => cut(n / 1e9, 1) + "b", _ if n >= 1e6 => format!("{}m", (n / 1e6).floor()), _ if n >= 1e3 => format!("{}k", (n / 1e3).floor()), _ => format!("{}", n.floor()) };
    format!("§{code}{text}")
}

impl Dragons {
    /// The flames of a dragon that is about to spawn.
    fn flames(&mut self, [x, _, z]: Point, own: Class) {
        let (mut soonest, mut latest): (Option<(usize, i64)>, Option<(usize, i64)>) = (None, None);
        for (n, dragon) in self.all.iter_mut().enumerate() {
            let left = match dragon.state {
                State::Spawning(left) => left,
                _ => {
                    let within = |v: f64, [a, b]: [f64; 2]| (a..=b).contains(&v);
                    if !within(x, KINDS[n].flames[0]) || !within(z, KINDS[n].flames[1]) {
                        continue;
                    }
                    *dragon = Dragon { state: State::Spawning(100), ..Dragon::default() };
                    100
                }
            };
            if soonest.is_none_or(|s| left < s.1) {
                soonest = Some((n, left));
            }
            if latest.is_none_or(|l| left > l.1) {
                latest = Some((n, left));
            }
        }
        let splits = is("dragons.first") && !(is("dragons.only") && self.spawned >= 2);
        let solo = own == if choice("dragons.solo") == 0 { Class::Healer } else { Class::Tank };
        self.first = if splits && solo { latest } else { soonest }.map(|d| d.0).or(self.first);
    }
    fn die(&mut self, n: usize, beat: u64) -> Option<String> {
        let dragon = std::mem::take(&mut self.all[n]);
        let was_first = self.first == Some(n);
        if was_first {
            self.first = None;
        }
        if dragon.state != State::Alive {
            return None;
        }
        let mut said = Vec::new();
        if is("dragons.time") {
            said.push(format!("&7Time: &6{}s", cut((beat - dragon.since) as f64 / 20.0, 2)));
        }
        if is("dragons.arrows") && was_first {
            said.push(format!("&fArrows: &6{}", dragon.arrows));
        }
        if let Some(ticks) = dragon.sprayed.filter(|_| is("dragons.spray")) {
            said.push(format!("&bSprayed: &c{ticks}t"));
        }
        (!said.is_empty()).then(|| format!("&{}{}: &f{}", KINDS[n].code, KINDS[n].name, said.join(" &7| ")))
    }
}

pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if w.phase != 5 || !w.master || !on("dragons") {
        return;
    }
    match name {
        "level_particles" => {
            let Some(puff) = puff(body) else { return };
            // The sign of a dragon, among all the flames there are.
            if puff.at[1] == 19.0 && puff.at[0] % 1.0 == 0.0 && puff.at[2] % 1.0 == 0.0 && puff.count == 20 && puff.spread == [2.0, 3.0, 2.0] && puff.speed == [0.0; 3] && puff.far {
                let class = w.run.class();
                w.all.dragons.flames(puff.at, class);
            }
        }
        "set_equipment" => w.all.dragons.dressed.extend(Body(body).id()),
        _ => {}
    }
}
pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    if *what == What::Left {
        w.all.dragons = Dragons::default();
        return;
    }
    if w.phase != 5 || !w.master || !on("dragons") {
        return;
    }
    let beat = w.beat;
    match what {
        What::Beat => {
            for n in 0..5 {
                let dragon = &mut w.all.dragons.all[n];
                match &mut dragon.state {
                    State::Spawning(left) => {
                        *left -= 1;
                        if *left <= -20 {
                            w.all.dragons.die(n, beat);
                        }
                    }
                    State::Alive if dragon.id.is_none_or(|id| w.near.iter().all(|e| e.id != id)) => {
                        let row = w.rows.values().find(|r| r.contains(KINDS[n].row));
                        // What it has left follows its name.
                        let lives = row.is_some_and(|r| r.split_whitespace().last() != Some("0"));
                        dragon.lost = if lives { 0 } else { dragon.lost + 1 };
                        if dragon.lost > 40 {
                            let said = w.all.dragons.die(n, beat);
                            said.into_iter().for_each(|s| w.out.tell(s));
                        }
                    }
                    _ => {}
                }
            }
        }
        What::Tick => follow(w, host),
        What::Block { at, old: "cobblestone_slab", new } if crate::rooms::is_air(new) => {
            if let Some(n) = KINDS.iter().position(|k| k.chin == [at[0], at[2]]) {
                w.all.dragons.die(n, beat);
            }
        }
        What::Sound { name, .. } if name == "entity.arrow.hit_player" => {
            if let Some(n) = w.all.dragons.first {
                let dragon = &mut w.all.dragons.all[n];
                if dragon.state == State::Alive && beat - dragon.since <= KINDS[n].skip {
                    dragon.arrows += 1;
                }
            }
        }
        _ => {}
    }
}
fn follow(w: &mut World, host: &dyn ClientHost) {
    let mut dragons = std::mem::take(&mut w.all.dragons);
    let there: Vec<_> = w.near.iter().filter(|n| n.kind == "ender_dragon").collect();
    let mut dead = Vec::new();
    for near in &there {
        let [x, _, z] = near.at;
        let own = dragons.all.iter().position(|d| d.id == Some(near.id));
        let new = || (0..5).find(|n| matches!(dragons.all[*n].state, State::Spawning(_)) && (KINDS[*n].low[0]..KINDS[*n].high[0]).contains(&x) && (KINDS[*n].low[2]..KINDS[*n].high[2]).contains(&z));
        let Some(n) = own.or_else(new) else { continue };
        if own.is_none() {
            dragons.spawned += 1;
            dragons.all[n] = Dragon { state: State::Alive, id: Some(near.id), since: w.beat, health: 1e9, ..Dragon::default() };
        }
        dragons.all[n].lost = 0;
        if let Some(left) = host.client_living_snapshot(near.entity).and_then(|s| s.health) {
            dragons.all[n].health = left;
            if left <= 0.0 {
                dead.push(n);
            }
        }
    }
    for id in std::mem::take(&mut dragons.dressed) {
        let Some(stand) = w.stands().find(|s| s.id == id) else { continue };
        let iced = host.client_living_snapshot(stand.entity).and_then(|s| s.equipment).is_some_and(|all| all.iter().flatten().any(|i| crate::item::plain_id(host, i) == "packed_ice"));
        for dragon in dragons.all.iter_mut().filter(|d| iced && d.sprayed.is_none() && d.state == State::Alive) {
            if there.iter().any(|n| Some(n.id) == dragon.id && far(n.at, stand.at) <= 8.0) {
                dragon.sprayed = Some(w.beat - dragon.since);
            }
        }
    }
    drop(there);
    for n in dead {
        if let Some(said) = dragons.die(n, w.beat) {
            w.out.tell(said);
        }
    }
    if is("dragons.glow") {
        for (n, dragon) in dragons.all.iter().enumerate() {
            if let Some(id) = dragon.id.filter(|_| dragon.state == State::Alive) {
                w.shine(id, KINDS[n].argb);
            }
        }
    }
    w.all.dragons = dragons;
}

/// How high to aim for arrows at full draw to come down on `to`.
fn lead(eye: Point, to: Point) -> Option<Point> {
    let long = far(eye, to);
    let (mut gone, mut speed, mut fall, mut drop) = (0.0, 3.0, 0.0f64, 0.0);
    for _ in 0..160 {
        gone += speed;
        speed *= 0.99;
        drop += fall;
        fall = (fall - 0.05) * 0.99;
        if gone >= long {
            return Some([to[0], to[1] - drop, to[2]]);
        }
    }
    None
}
pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if w.phase != 5 || !w.master || !on("dragons") {
        return;
    }
    let dragons = &w.all.dragons;
    for (kind, dragon) in KINDS.iter().zip(&dragons.all) {
        if dragon.state == State::Alive && is("dragons.health") && let Some([x, y, z]) = dragon.id.and_then(|id| w.near.iter().find(|n| n.id == id)).and_then(|n| n.entity.position_at(host, marks.partial)) {
            marks.text(&health(dragon.health), [x, y - 1.0, z], 6.0);
        }
        if dragon.state != State::Dead && is("dragons.boxes") {
            marks.bounds(kind.low, kind.high, kind.argb, Style::LINES);
        }
        let State::Spawning(left) = dragon.state else { continue };
        if left > 0 && is("dragons.timer") {
            marks.text(&format!("§{}{}: {}", kind.code, kind.name, shown(left)), kind.spawn, 6.0);
        }
        if is("dragons.stack") {
            let to = [kind.stack[0] + 0.5, kind.stack[1] + 3.5, kind.stack[2] + 0.5];
            if let Some(aim) = lead(w.eye, to) {
                let size = num("dragons.stack_size") * (far(w.eye, to) / 50.0).sqrt().max(0.5);
                marks.disc(aim, size, argb("dragons.stack_color"), num("dragons.stack_width") as f32);
            }
        }
    }
    if is("dragons.line") && let Some(n) = dragons.first && matches!(dragons.all[n].state, State::Spawning(_)) {
        let [x, y, z] = KINDS[n].spawn;
        marks.tracer([x + 0.5, y + 3.5, z + 0.5], KINDS[n].argb, num("dragons.line_width") as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragon_comes_and_goes() {
        let _alone = crate::tests::alone();
        let mut dragons = Dragons::default();
        dragons.flames([27.0, 19.0, 59.0], Class::Mage);
        assert_eq!((dragons.first, dragons.all[0].state), (Some(0), State::Spawning(100)));
        dragons.all[0].state = State::Spawning(60);
        // The next one is later: the first stays the one to go to.
        dragons.flames([85.0, 19.0, 56.0], Class::Mage);
        assert_eq!(dragons.first, Some(0));
        crate::cfg::change().put("dragons.first", crate::cfg::Value::Bool(true));
        dragons.flames([85.0, 19.0, 56.0], Class::Healer);
        assert_eq!(dragons.first, Some(1));
        dragons.all[1] = Dragon { state: State::Alive, since: 100, sprayed: Some(12), arrows: 5, ..Dragon::default() };
        assert_eq!(dragons.die(1, 150).as_deref(), Some("&6Orange: &f&7Time: &62,50s &7| &fArrows: &65 &7| &bSprayed: &c12t"));
        assert_eq!(dragons.die(1, 150), None);
    }
    #[test]
    fn arrows_are_aimed_above() {
        let aim = lead([50.0, 6.0, 90.0], [28.5, 17.5, 58.5]).unwrap();
        assert!(aim[1] > 18.0 && aim[1] < 30.0, "{aim:?}");
        assert_eq!(health(1.25e9), "§a1,2b");
        assert_eq!(health(4.2e8), "§6420m");
    }
}
