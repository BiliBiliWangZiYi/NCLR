//! Time, weather and the rules a builder wants to change; single player only.
use crate::editor::{form, theme};
use crate::api::{Cx, Panel};
use crate::editor::server::{self, Ask};
use mod_api::GameRuleValue;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Properties {
    /// The time asked for, shown until the server has it.
    wanted: Option<(i64, Instant)>,
    /// Since when the sky has shown another time than the world has.
    apart: Option<Instant>,
}

/// The game's rules with the names shown.
const RULES: [(&str, &str); 4] = [("spawn_mobs", "Mob spawning"), ("block_drops", "Block drops"), ("mob_griefing", "Mob griefing"), ("advance_weather", "")];
const TIMES: [(&str, i64); 6] = [("Dawn", 23_000), ("Day", 1_000), ("Noon", 6_000), ("Dusk", 12_500), ("Night", 14_000), ("Midnight", 18_000)];

fn flag(ui: &mut egui::Ui, f: &AtomicBool, name: &str, on_means: bool) {
    let mut on = f.load(Ordering::Acquire) == on_means;
    if form::check(ui, &mut on, name).changed() {
        f.store(on == on_means, Ordering::Release);
    }
}
impl Panel for Properties {
    fn id(&self) -> &'static str {
        "world"
    }
    fn title(&self) -> &'static str {
        "World"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let Some(seen) = server::seen().filter(|_| server::here()) else {
            form::note(ui, "Time, weather and rules can be changed here in a world of your own, not on a server.");
            return;
        };
        let dimension = cx.dimension.to_owned();
        let get = |id: &str| seen.rules.iter().find(|r| r.0.strip_prefix("minecraft:").unwrap_or(&r.0) == id).map(|r| &r.1);
        let is = |id: &str| matches!(get(id), Some(GameRuleValue::Bool(true)));
        let set = |id: &str, on: bool| server::ask(Ask::Rule(id.to_owned(), GameRuleValue::Bool(on)));
        let sky = seen.sky.as_ref().filter(|s| s.0 == dimension);
        let day = sky.and_then(|s| s.1);

        form::group(ui, "Time", true, |ui| {
        let mut frozen = !is("advance_time");
        if form::check(ui, &mut frozen, "Freeze time").changed() {
            set("advance_time", !frozen);
        }
        let Some(day) = day else {
            form::note(ui, "This dimension has no time of day.");
            return;
        };
        let there = day.rem_euclid(24_000);
        // Whatever comes back within a second is from before the wish.
        if self.wanted.is_some_and(|(t, since)| (there - t).rem_euclid(24_000) < 100 || since.elapsed() > Duration::from_secs(1)) {
            self.wanted = None;
        }
        let mut now = self.wanted.map_or(there, |w| w.0);
        let clock = |v: f64| {
            let m = (v as i64 + 6000).rem_euclid(24_000) * 60 / 1000;
            format!("{:02}:{:02}", m / 60, m % 60)
        };
        let mut jump = |t: i64| {
            self.wanted = Some((t, Instant::now()));
            server::ask(Ask::Time { dimension: dimension.clone(), ticks: day.div_euclid(24_000) * 24_000 + t });
        };
        // A mod like Meteor's Time Changer shows one time all day long; what is set here is not seen.
        let sky = cx.game.sky_time().map(|t| t.rem_euclid(24_000)).filter(|t| (200..23_800).contains(&(there - t).rem_euclid(24_000)));
        self.apart = sky.map(|_| self.apart.unwrap_or_else(Instant::now));
        if let Some(t) = sky.filter(|_| self.apart.is_some_and(|a| a.elapsed() > Duration::from_secs(2))) {
            form::problem(ui, format!("Another mod holds the sky at {}, so the time you set does not show. In Meteor it is Time Changer, under Render: switch it off there.", clock(t as f64)));
        }
        if form::Number::new(&mut now, 0..=23_999, "Time of day").step(250.0).shown(clock).hold().big(ui).changed() {
            jump(now);
        }
        let across = if form::room(ui) < 200.0 { 2 } else { 3 };
        for some in TIMES.chunks(across) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::GAP;
                ui.spacing_mut().button_padding.x = 4.0;
                let wide = ((form::room(ui) + theme::GAP) / across as f32 - theme::GAP).floor();
                for (name, t) in some {
                    if ui.add_sized([wide, theme::ROW], egui::Button::new(*name)).clicked() {
                        jump(*t);
                    }
                }
            });
        }
        });
        form::group(ui, "Weather", true, |ui| {
        let mut paused = !is("advance_weather");
        if form::check(ui, &mut paused, "Freeze weather").changed() {
            set("advance_weather", !paused);
        }
        let [rain, thunder] = sky.map_or([false; 2], |s| s.2);
        let mut wanted = u8::from(rain) + u8::from(thunder);
        if form::pick(ui, "Weather", &mut wanted, &[(0, "Clear"), (1, "Rain"), (2, "Thunder")]) {
            let thunder = [None, Some(false), Some(true)][usize::from(wanted.min(2))];
            server::ask(Ask::Weather { dimension: dimension.clone(), thunder });
        }
        });
        form::group(ui, "Rules", true, |ui| {
        flag(ui, &server::INVULNERABLE, "Invulnerability", true);
        flag(ui, &server::NO_TRAMPLING, "Trampling", false);
        flag(ui, &server::NO_GRAVITY, "Block gravity", false);
        for (id, name) in RULES.iter().filter(|r| !r.1.is_empty() && get(r.0).is_some()) {
            let mut on = is(id);
            if form::check(ui, &mut on, *name).changed() {
                set(id, on);
            }
        }
        // Fire spreads round players within this many blocks: 0 stops it.
        if let Some(GameRuleValue::Int(n)) = get("fire_spread_radius_around_player") {
            let mut on = *n != 0;
            if form::check(ui, &mut on, "Fire tick").changed() {
                server::ask(Ask::Rule("fire_spread_radius_around_player".into(), GameRuleValue::Int(if on { 128 } else { 0 })));
            }
        }
        if let Some(GameRuleValue::Int(n)) = get("random_tick_speed") {
            let mut v = *n;
            if form::numbers(ui, "Random tick speed", std::slice::from_mut(&mut v), 0..=10_000, 0.05) {
                if v > 10_000 {
                    crate::editor::say("More than 10 000 random ticks would freeze the game");
                }
                server::ask(Ask::Rule("random_tick_speed".into(), GameRuleValue::Int(v.min(10_000))));
            }
        }
        });
    }
}
