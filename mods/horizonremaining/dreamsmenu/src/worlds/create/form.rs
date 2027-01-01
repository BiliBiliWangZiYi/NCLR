// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The panel's first page: the world's name, its seed and what else it is made with.
use super::{Ask, Frame, PAD, WARN, dots, title};
use crate::{
    kit::Rect,
    lang::{fill, game, tr, trf},
    ui::{BODY, Button, MUTED, Ui, WHITE, click_sound, faded, half},
};

const LABEL: f32 = 13.0;
/// The game takes no longer names and seeds in its own fields.
const LONGEST: usize = 32;

/// What the game's screen holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    /// Made after another world.
    pub recreates: bool,
    /// The game still reads what worlds are made of, and nothing below is known.
    pub waits: bool,
    /// It reads that again, or makes the world.
    pub busy: bool,
    pub tab: usize,
    pub name: String,
    pub seed: String,
    /// The names of the choices, as in the game's language files.
    pub mode: &'static str,
    pub difficulty: &'static str,
    pub cheats: bool,
    /// A world to look at all blocks, where little can be chosen.
    pub debug: bool,
    /// Where the world goes.
    pub folder: String,
    pub experimental: bool,
    pub kind: String,
    /// What to know of the kind, and whether it is a warning.
    pub note: Option<(String, bool)>,
    pub customizes: bool,
    pub structures: bool,
    pub bonus: bool,
    pub changed_rules: usize,
    pub packs: usize,
}

/// What a button goes through the choices of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cycle {
    Mode,
    Difficulty,
    Cheats,
    Kind,
    Structures,
    Bonus,
}

/// How far below each other the last page's three buttons are.
fn step(frame: Frame) -> f32 {
    ((frame.footer() - 16.0 - frame.y - 61.0) / 3.0).floor().clamp(36.0, 43.0)
}

pub fn draw(ui: &mut Ui<'_>, frame: Frame, form: &Form, asks: &mut Vec<Ask>) {
    title(ui, frame, &if form.recreates { game("selectWorld.recreate") } else { tr("space.new_world") });
    tabs(ui, frame, form.tab, asks);
    let top = frame.y + 61.0;
    match form.tab {
        _ if form.waits => waiting(ui, frame, top),
        0 => first(ui, frame, form, top, asks),
        1 => world(ui, frame, form, top, asks),
        _ => more(ui, frame, form, top, asks),
    }
    let free = !form.waits && !form.busy;
    let wide = (frame.inner * 0.62).floor();
    let label = game(if form.recreates { "selectWorld.recreate" } else { "selectWorld.create" });
    let create = Button::new([frame.left, frame.footer(), wide, 20.0], label).primary(true).active(free).alpha(frame.alpha);
    let back = Button::new([frame.left + wide + 4.0, frame.footer(), frame.inner - wide - 4.0, 20.0], tr("space.back")).active(free).alpha(frame.alpha);
    let mut creates = ui.button(&create);
    if ui.button(&back) {
        asks.push(Ask::Back);
    }
    // A button the keyboard is on has taken it by now.
    creates |= ui.key("enter").is_some() || ui.key("keypad.enter").is_some();
    if creates && free {
        asks.push(Ask::Create);
    }
    for tab in 0..3 {
        if ui.key(["1", "2", "3"][tab]).is_some_and(|modifiers| modifiers & 2 != 0) {
            asks.push(Ask::Tab(tab));
        }
    }
}

fn tabs(ui: &mut Ui<'_>, frame: Frame, open: usize, asks: &mut Vec<Ask>) {
    let (wide, y, alpha) = ((frame.inner / 3.0).floor(), frame.y + 35.0, frame.alpha);
    ui.fill([frame.left, y + 16.0, frame.inner, 1.0], faded(0x33FF_FFFF, alpha));
    for (i, name) in ["game", "world", "more"].into_iter().enumerate() {
        let x = frame.left + i as f32 * wide;
        let place = [x, y, wide, 16.0];
        let over = ui.over(place);
        let label = ui.cut(&game(&format!("createWorld.tab.{name}.title")), wide - 4.0, "...");
        let color = match () {
            () if i == open => WHITE,
            () if over => 0xFFE0_E6F0,
            () => MUTED,
        };
        ui.centered(&label, [x + half(wide), y + 3.0], faded(color, alpha));
        if i == open {
            ui.fill([x + 4.0, y + 15.0, wide - 8.0, 2.0], faded(0xFFC4_C4C4, alpha));
        } else if over {
            ui.fill([x + 10.0, y + 16.0, wide - 20.0, 1.0], faded(0x88C4_C4C4, alpha));
        }
        if ui.clicked(place) && i != open {
            click_sound(ui.host);
            asks.push(Ask::Tab(i));
        }
    }
}

fn label(ui: &mut Ui<'_>, frame: Frame, key: &str, y: f32) {
    let text = ui.cut(&game(key), frame.inner, "...");
    ui.text(&text, [frame.left, y], faded(BODY, frame.alpha));
}

/// A button that goes to the next choice, and to the one before with shift or the wheel.
fn cycle(ui: &mut Ui<'_>, button: Button, what: Cycle, active: bool, asks: &mut Vec<Ask>) {
    let rect = button.rect;
    if ui.button(&button.active(active)) {
        asks.push(Ask::Cycle(what, ui.host.modifiers().shift()));
    }
    let turned = if active { ui.scrolled(rect) } else { 0.0 };
    if turned != 0.0 {
        asks.push(Ask::Cycle(what, turned > 0.0));
    }
}

fn first(ui: &mut Ui<'_>, frame: Frame, form: &Form, top: f32, asks: &mut Vec<Ask>) {
    let (left, wide, alpha) = (frame.left, frame.inner, frame.alpha);
    let y = top + LABEL;
    let folder = fill(&game("selectWorld.targetFolder"), &[&form.folder]);
    label(ui, frame, "selectWorld.enterName", top);
    let mut name = form.name.clone();
    let place = [left, y, wide, 20.0];
    ui.field(place, "", &mut name, LONGEST, alpha);
    if name != form.name {
        asks.push(Ask::Name(name));
    }
    if ui.over(place) {
        ui.tip(&*folder);
    }
    let [mode, difficulty] = frame.halves(y + 30.0);
    let hardcore = form.mode == "hardcore";
    let button = |rect, key: &str| Button::new(rect, game(key)).tip(game(&format!("{key}.info"))).alpha(alpha);
    cycle(ui, button(mode, &format!("selectWorld.gameMode.{}", form.mode)), Cycle::Mode, !form.debug && !form.busy, asks);
    let level = format!("options.difficulty.{}", form.difficulty);
    cycle(ui, button(difficulty, &level), Cycle::Difficulty, !hardcore && !form.busy, asks);
    let on = game(if form.cheats { "options.on" } else { "options.off" });
    let cheats = Button::new([left, y + 54.0, wide, 20.0], format!("{}: {on}", game("selectWorld.allowCommands")));
    let cheats = cheats.tip(game("selectWorld.allowCommands.info")).alpha(alpha);
    cycle(ui, cheats, Cycle::Cheats, !hardcore && !form.debug && !form.busy, asks);
    let folder = ui.cut(&folder, wide, "...");
    ui.text(&folder, [left, y + 82.0], faded(MUTED, alpha));
    if form.experimental {
        badge(ui, [left, y + 96.0], &game("selectWorld.experimental"), alpha);
    }
}

fn badge(ui: &mut Ui<'_>, [x, y]: [f32; 2], text: &str, alpha: f32) {
    let wide = ui.width(text) + 14.0;
    ui.fill([x, y, wide, 12.0], faded(0x55FF_D060, alpha));
    ui.fill([x, y, 2.0, 12.0], faded(WARN, alpha));
    ui.text(text, [x + 7.0, y + 2.0], faded(WARN, alpha));
}

fn world(ui: &mut Ui<'_>, frame: Frame, form: &Form, top: f32, asks: &mut Vec<Ask>) {
    let (left, wide, alpha) = (frame.left, frame.inner, frame.alpha);
    let y = top + LABEL;
    label(ui, frame, "selectWorld.enterSeed", top);
    let mut seed = form.seed.clone();
    ui.field([left, y, wide, 20.0], &game("selectWorld.seedInfo"), &mut seed, LONGEST, alpha);
    if seed != form.seed {
        asks.push(Ask::Seed(seed));
    }
    let customize = game("selectWorld.customizeType");
    let beside = (ui.width(&customize) + 14.0).max(56.0).min(half(wide));
    let kind: Rect = [left, y + 30.0, wide - beside - 4.0, 20.0];
    let mut button = Button::new(kind, &*form.kind).alpha(alpha);
    if let Some((note, _)) = &form.note {
        button = button.tip(&**note);
    }
    cycle(ui, button, Cycle::Kind, !form.busy, asks);
    let customizes = form.customizes && !form.debug && !form.busy;
    if ui.button(&Button::new([left + wide - beside, y + 30.0, beside, 20.0], customize).active(customizes).alpha(alpha)) {
        asks.push(Ask::Customize);
    }
    if let Some((note, warns)) = &form.note {
        for (i, line) in ui.split(note, wide).iter().take(2).enumerate() {
            ui.text(line, [left, y + 54.0 + i as f32 * 10.0], faded(if *warns { WARN } else { MUTED }, alpha));
        }
    }
    let (structures, bonus): (Rect, Rect) = ([left, y + 75.0, wide, 14.0], [left, y + 93.0, wide, 14.0]);
    let free = !form.debug && !form.busy;
    if ui.switch(structures, &game("selectWorld.mapFeatures"), form.structures, free, alpha) {
        asks.push(Ask::Cycle(Cycle::Structures, false));
    }
    if ui.over(structures) {
        ui.tip(game("selectWorld.mapFeatures.info"));
    }
    if ui.switch(bonus, &game("selectWorld.bonusItems"), form.bonus, free && form.mode != "hardcore", alpha) {
        asks.push(Ask::Cycle(Cycle::Bonus, false));
    }
}

fn more(ui: &mut Ui<'_>, frame: Frame, form: &Form, top: f32, asks: &mut Vec<Ask>) {
    let (left, wide, alpha) = (frame.left, frame.inner, frame.alpha);
    let rules = match form.changed_rules {
        0 => tr("create.rules_default"),
        changed => trf("create.rules_changed", &[&changed]),
    };
    let experiments = tr(if form.experimental { "create.experiments_on" } else { "create.experiments_off" });
    let packs = trf("create.packs_enabled", &[&form.packs]);
    let parts = [
        ("gameRules", rules, MUTED, true, Ask::OpenRules),
        ("experiments", experiments, if form.experimental { WARN } else { MUTED }, !form.busy, Ask::OpenExperiments),
        ("dataPacks", packs, MUTED, !form.busy, Ask::OpenPacks),
    ];
    for (i, (key, said, color, active, ask)) in parts.into_iter().enumerate() {
        let y = top + i as f32 * step(frame);
        if ui.button(&Button::new([left, y, wide, 20.0], game(&format!("selectWorld.{key}"))).active(active).alpha(alpha)) {
            asks.push(ask);
        }
        let said = ui.cut(&said, wide - 2.0, "...");
        ui.text(&said, [left + 2.0, y + 23.0], faded(color, alpha));
    }
    if form.busy {
        let said = ui.cut(&(game("dataPack.validation.working") + dots()), wide, "");
        ui.text(&said, [left, top + 2.0 * step(frame) + 38.0], faded(MUTED, alpha));
    }
}

fn waiting(ui: &mut Ui<'_>, frame: Frame, y: f32) {
    let (left, wide, alpha) = (frame.left, frame.inner, frame.alpha);
    let said = ui.cut(&(game("createWorld.preparing") + dots()), wide, "");
    ui.text(&said, [left, y + PAD], faded(MUTED, alpha));
    let part = (wide / 4.0).floor();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis() % 1400);
    let sweep = 0.5 - 0.5 * (now as f32 / 1400.0 * std::f32::consts::TAU).cos();
    ui.fill([left, y + PAD + 14.0, wide, 2.0], faded(0x33FF_FFFF, alpha));
    ui.fill([left + ((wide - part) * sweep).floor(), y + PAD + 14.0, part, 2.0], faded(0xFFC4_C4C4, alpha));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_ends_above_the_buttons() {
        for size in [[320.0, 240.0], [427.0, 240.0], [960.0, 540.0]] {
            let frame = Frame::new(size, 1.0);
            let top = frame.y + 61.0;
            assert!(top + LABEL + 93.0 + 14.0 <= frame.footer(), "{size:?}");
            assert!(top + LABEL + 96.0 + 12.0 <= frame.footer(), "{size:?}");
            assert!(top + 2.0 * step(frame) + 31.0 <= frame.footer(), "{size:?}");
        }
    }
}
