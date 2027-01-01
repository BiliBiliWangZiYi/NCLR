// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Shows the game's own screen for a new world in the panel beside the planets, and does there what
//! is asked in it. The world is made by the game, which keeps all that is chosen.
use super::{Game, fnr_dreams_create_packs::PackList};
use horizon_client::{
    clipboard::Clipboard,
    gamerules::{self, GameRules},
    lang,
    save::WorldPreset,
    title::{Action, DIFFICULTIES, Mode, Title, WorldOptions, experimental_flag},
};
use mod_dreamsmenu::{
    lang::{game as words, tr},
    worlds::{
        self,
        create::{self as panel, Ask, Biome, Cycle, Experiment, Form, Layer, Page, Preset, Question, Rule, Value, read},
    },
};
use std::{path::PathBuf, sync::Arc};

/// The game's lists are pressed as if its window were this high, where they need no scrolling.
const TALL: f32 = 1.0e5;

/// Where the game's lists have their first row, and how far apart the rows are.
const LAYERS: [f32; 2] = [59.0, 20.0];
const PRESETS: [f32; 2] = [82.0, 24.0];
const BIOMES: [f32; 2] = [40.0, 20.0];
/// Within the field with a flat world's code.
const CODE: f32 = 50.0;

#[derive(Default)]
enum View {
    #[default]
    Form,
    Rules(Arc<Vec<Rule>>),
    Experiments(Arc<Vec<Experiment>>),
    Packs(PackList),
}

/// What is asked before it is done.
enum Pending {
    Unfit(String),
    Dropped(Vec<PathBuf>),
    /// These packs are taken, with experiments of these names among them.
    Experiments(Vec<String>, Vec<String>),
}

/// What is known of the chosen packs, as it is read from files.
struct Known {
    packs: Vec<String>,
    experimental: bool,
}

#[derive(Default)]
pub struct Create {
    /// The world is made after another one.
    pub recreates: bool,
    view: View,
    pending: Option<Pending>,
    /// The name, and the folder a world with that name gets.
    folder: Option<(String, String)>,
    known: Option<Known>,
    presets: Option<Arc<Vec<Preset>>>,
    biomes: Option<Arc<Vec<Biome>>>,
}

/// Whether the game is on the way to a new world, whoever draws that.
pub fn is_open(title: &Title) -> bool {
    match &title.mode {
        Mode::Select { .. } => title.preparing(),
        Mode::Create { .. } | Mode::CreateFlat { .. } | Mode::CreateBuffet { .. } => true,
        Mode::CreatePreset { .. } | Mode::ConfirmCreation { .. } => true,
        Mode::Error { return_to, .. } => matches!(**return_to, Mode::Create { .. }),
        _ => false,
    }
}

impl Create {
    /// The game shows something else.
    pub fn leave(&mut self) {
        *self = Self { recreates: self.recreates, ..Self::default() };
        panel::tell(None);
    }

    /// Does what was asked, and tells the panel what the game holds then.
    pub fn serve(&mut self, game: &mut Game<'_>) {
        let asks = panel::take_asks();
        if let View::Packs(list) = &mut self.view {
            list.look_again(game);
        }
        for ask in asks {
            // While the game reads the packs, only what presses none of its buttons is done.
            let waits = game.title.as_ref().is_some_and(Title::preparing);
            let presses = match ask {
                Ask::Name(_) | Ask::Seed(_) | Ask::Tab(_) | Ask::OpenRules | Ask::Rules(_) => false,
                Ask::Back => matches!(self.view, View::Form),
                _ => true,
            };
            if waits && presses {
                continue;
            }
            // Anything else may lead to another screen, where the rest was not meant.
            let goes_on = matches!(ask, Ask::Name(_) | Ask::Seed(_) | Ask::Code(_));
            self.answer(game, ask);
            if !goes_on {
                break;
            }
        }
        // Another screen would open only after this, and be seen for a frame without the panel.
        game.settle_title_mode();
        panel::tell(self.page(game));
    }

    /// The picture of the pack `icons` asks for by this name.
    pub fn icon(&self, name: &str) -> Option<Vec<u8>> {
        match &self.view {
            View::Packs(list) => list.icon(name),
            _ => None,
        }
    }

    fn answer(&mut self, game: &mut Game<'_>, ask: Ask) {
        match ask {
            Ask::Name(text) => {
                if let Some(Mode::Create { name, .. }) = mode(game) {
                    *name = text;
                }
            }
            Ask::Seed(text) => {
                if let Some(Mode::Create { seed, .. }) = mode(game) {
                    *seed = text;
                }
            }
            Ask::Tab(tab) => turn_to(game, tab),
            Ask::Cycle(what, back) => cycle(game, what, back),
            Ask::Customize => {
                turn_to(game, 1);
                press(game, &["customize"], None);
            }
            Ask::OpenRules => self.view = View::Rules(Arc::new(game_rules(game).as_ref().map_or_else(Vec::new, rules))),
            Ask::OpenExperiments => self.view = View::Experiments(Arc::new(experiments(game))),
            Ask::OpenPacks => {
                turn_to(game, 2);
                if let Some(Action::DataPacks { dir, selected }) = press(game, &["data-packs"], None) {
                    self.view = View::Packs(PackList::open(game, dir, &selected));
                }
            }
            Ask::Create => make(game, &["create-new-world"]),
            Ask::Back if matches!(self.view, View::Form) => {
                press(game, &["cancel"], None);
            }
            Ask::Back => self.view = View::Form,
            Ask::Done => {
                if let View::Packs(list) = &self.view {
                    self.offer(game, list.chosen());
                } else {
                    press(game, &["done", "use-preset"], None);
                }
            }
            Ask::Rules(changes) => {
                if let Some(mut rules) = game_rules(game)
                    && let Some(options) = options(game)
                {
                    for (id, value) in changes {
                        let value = match value {
                            Value::Switch(on) => gamerules::Value::Bool(on),
                            Value::Number(number) => gamerules::Value::Int(number),
                        };
                        if !rules.set(&id, value) {
                            eprintln!("dreamsmenu: the game rule {id} can't be {value:?}");
                        }
                    }
                    options.rules = rules;
                }
                self.view = View::Form;
            }
            Ask::Experiments(on) => self.take_experiments(game, on),
            Ask::RemoveLayer(i) => {
                click(game, row(LAYERS, i));
                press(game, &["remove-layer"], Some(TALL));
            }
            Ask::OpenPresets => {
                press(game, &["presets"], None);
            }
            Ask::Preset(i) => click(game, row(PRESETS, i)),
            Ask::Code(text) => {
                if let Some(code) = code(game) {
                    *code = text;
                }
            }
            Ask::Copy(text) => game.clipboard.set(&text),
            Ask::Biome(i) => self.take_biome(game, i),
            Ask::Answer(yes) => self.decide(game, yes),
            Ask::Take(_) | Ask::Leave(_) | Ask::Move { .. } | Ask::Folder | Ask::Dropped(_) => self.change_packs(ask),
        }
    }

    fn change_packs(&mut self, ask: Ask) {
        let View::Packs(list) = &mut self.view else { return };
        match ask {
            Ask::Take(id) if list.unfit(&id).is_some() => self.pending = Some(Pending::Unfit(id)),
            Ask::Take(id) => list.take(&id),
            Ask::Leave(id) => list.leave(&id),
            Ask::Move { id, up } => list.shift(&id, up),
            Ask::Folder => list.open_folder(),
            Ask::Dropped(files) => self.pending = Some(Pending::Dropped(files)),
            _ => {}
        }
    }

    /// Answers the question the panel shows, this mod's own or the game's.
    fn decide(&mut self, game: &mut Game<'_>, yes: bool) {
        match (self.pending.take(), &mut self.view) {
            (None, _) => make(game, if yes { &["button-106"] } else { &["button-107"] }),
            (Some(Pending::Unfit(id)), View::Packs(list)) if yes => list.take(&id),
            (Some(Pending::Dropped(files)), View::Packs(list)) if yes => list.bring(game, &files),
            (Some(Pending::Experiments(ids, _)), _) if yes => self.apply(game, ids),
            _ => {}
        }
    }

    fn take_experiments(&mut self, game: &mut Game<'_>, on: Vec<String>) {
        let View::Experiments(listed) = &self.view else { return };
        let Some(options) = options(game) else { return };
        let is_listed = |id: &String| listed.iter().any(|e| e.id == *id);
        let mut ids: Vec<_> = options.data_packs.iter().filter(|id| !is_listed(id)).cloned().collect();
        ids.extend(on.into_iter().rev());
        self.apply(game, ids);
    }

    /// Asks before packs with experiments are taken.
    fn offer(&mut self, game: &mut Game<'_>, ids: Vec<String>) {
        let names: Vec<_> = experiments(game).into_iter().filter(|e| ids.contains(&e.id)).map(|e| e.name).collect();
        if names.is_empty() {
            self.apply(game, ids);
        } else {
            self.pending = Some(Pending::Experiments(ids, names));
        }
    }

    /// Has the game read the world's data again with these packs.
    fn apply(&mut self, game: &mut Game<'_>, ids: Vec<String>) {
        self.view = View::Form;
        if options(game).is_none_or(|o| o.data_packs == ids) {
            return;
        }
        let resources = game.vanilla_root();
        let Some([w, _]) = size(game) else { return };
        let Some(title) = game.title.as_mut() else { return };
        title.offer_data_packs(&resources, ids);
        if !title.preparing() {
            // It asks whether experiments are wanted, which was answered here.
            let proceed = (((w - 310.0) / 2.0).trunc() + 75.0, TALL - 35.0);
            title.press_rules(&game.gui.atlas, proceed, (w, TALL));
        }
        if !title.preparing() {
            eprintln!("dreamsmenu: the game didn't take the data packs");
            title.escape();
        }
    }

    fn take_biome(&self, game: &mut Game<'_>, i: usize) {
        let Some(wanted) = self.biomes.as_ref().and_then(|b| b.get(i)) else { return };
        click(game, row(BIOMES, i));
        if matches!(mode(game), Some(Mode::CreateBuffet { buffet, .. }) if buffet.biome() == wanted.id) {
            press(game, &["done"], None);
        } else {
            eprintln!("dreamsmenu: the biome {} can't be chosen", wanted.id);
            worlds::say(words("selectWorld.recreate.error.text"));
        }
    }

    /// What the panel shows; nothing for what only the game's own screens do.
    fn page(&mut self, game: &mut Game<'_>) -> Option<Page> {
        if let Some(pending) = &self.pending {
            return Some(Page::Question(self.question(pending)));
        }
        let title = game.title.as_mut()?;
        let busy = title.preparing();
        if !matches!(title.mode, Mode::CreateFlat { .. }) {
            self.presets = None;
        }
        if !matches!(title.mode, Mode::CreateBuffet { .. }) {
            self.biomes = None;
        }
        match &title.mode {
            Mode::Select { .. } if busy => Some(Page::Form(Form { waits: true, ..Form::default() })),
            Mode::Create { .. } => Some(match &self.view {
                View::Form => Page::Form(self.form(title)?),
                View::Rules(rules) => Page::Rules(rules.clone()),
                View::Experiments(experiments) => Page::Experiments(experiments.clone()),
                View::Packs(list) => Page::Packs(list.shown.clone()),
            }),
            Mode::ConfirmCreation { .. } => Some(Page::Question(Question {
                title: words("selectWorld.warning.experimental.title"),
                message: words("selectWorld.warning.experimental.question"),
                details: Vec::new(),
                yes: words("gui.yes"),
                no: words("gui.no"),
            })),
            Mode::CreateFlat { flat, .. } => {
                let layers = flat.settings().layers.iter().rev().map(|l| layer(&l.block, l.height)).collect();
                let presets = self.presets.get_or_insert_with(|| Arc::new(presets(&format!("{flat:?}")))).clone();
                // Only the page with the presets has the field for the code.
                match code(game) {
                    Some(code) => (!presets.is_empty()).then(|| Page::Presets(presets, code.clone())),
                    None => Some(Page::Layers(layers)),
                }
            }
            Mode::CreateBuffet { buffet, .. } => {
                let biomes = self.biomes.get_or_insert_with(|| Arc::new(biomes(&format!("{buffet:?}")))).clone();
                (!biomes.is_empty()).then(|| Page::Biomes(biomes, buffet.biome().to_owned()))
            }
            _ => None,
        }
    }

    fn question(&self, pending: &Pending) -> Question {
        let unfit = |id: &String| match &self.view {
            View::Packs(list) => list.unfit(id),
            _ => None,
        };
        let (title, message, details, [yes, no]) = match pending {
            Pending::Unfit(id) => {
                let message = unfit(id).map(|kind| words(&format!("pack.incompatible.confirm.{kind}")));
                (words("pack.incompatible.confirm.title"), message.unwrap_or_default(), Vec::new(), ["yes", "no"])
            }
            Pending::Dropped(files) => {
                let names = files.iter().filter_map(|f| f.file_name()).map(|name| name.to_string_lossy().into_owned());
                (words("pack.dropConfirm"), names.collect::<Vec<_>>().join(", "), Vec::new(), ["yes", "no"])
            }
            Pending::Experiments(_, names) => {
                let message = words("selectWorld.experimental.message");
                (words("selectWorld.experimental.title"), message, names.clone(), ["proceed", "back"])
            }
        };
        Question { title, message, details, yes: words(&format!("gui.{yes}")), no: words(&format!("gui.{no}")) }
    }

    fn form(&mut self, title: &Title) -> Option<Form> {
        let Mode::Create { name, seed, creative, options, .. } = &title.mode else { return None };
        if self.folder.as_ref().is_none_or(|(known, _)| known != name)
            && let Action::Create { folder, .. } = title.create_action()
        {
            self.folder = Some((name.clone(), folder));
        }
        if self.known.as_ref().is_none_or(|k| k.packs != options.data_packs) {
            let features = options.enabled_features(&title.resources);
            self.known = Some(Known {
                packs: options.data_packs.clone(),
                experimental: features.iter().any(|flag| experimental_flag(flag)),
            });
        }
        let flat = matches!(options.world_type, WorldPreset::Flat | WorldPreset::SingleBiomeSurface);
        let kind = options.preset_id();
        let unnamed = is_unnamed(options);
        let note = match () {
            () if kind == WorldPreset::Amplified.id() => Some((words("generator.minecraft.amplified.info"), true)),
            () if unnamed => Some((tr("create.type_custom"), false)),
            () => None,
        };
        Some(Form {
            recreates: self.recreates,
            waits: false,
            busy: title.preparing(),
            tab: options.tab,
            name: name.clone(),
            seed: seed.clone(),
            mode: match () {
                () if options.hardcore => "hardcore",
                () if *creative => "creative",
                () => "survival",
            },
            difficulty: DIFFICULTIES[options.difficulty()],
            cheats: options.commands(*creative),
            debug: kind == WorldPreset::Debug.id(),
            folder: self.folder.as_ref().map(|f| f.1.clone()).unwrap_or_default(),
            experimental: self.known.as_ref().is_some_and(|k| k.experimental),
            kind: words(&if unnamed { "generator.custom".into() } else { format!("generator.{}", kind.replace([':', '/'], ".")) }),
            note,
            customizes: options.custom_preset.is_none() && flat || title.preset_editor().is_some(),
            structures: options.structures,
            bonus: options.bonus_chest(),
            changed_rules: options.rules.available_rules().filter(|r| options.rules.get(&r.name) != Some(r.default)).count(),
            packs: options.data_packs.len(),
        })
    }
}

/// Whether the world it is made after had settings that are none of the game's presets. The game
/// doesn't let the type itself be named here.
fn is_unnamed(options: &WorldOptions) -> bool {
    options.restored_preset.as_ref().is_some_and(|p| format!("{p:?}") == "Unnamed")
}

fn mode<'a>(game: &'a mut Game<'_>) -> Option<&'a mut Mode> {
    game.title.as_mut().map(|t| &mut t.mode)
}

fn options<'a>(game: &'a mut Game<'_>) -> Option<&'a mut WorldOptions> {
    match mode(game)? {
        Mode::Create { options, .. } => Some(options),
        _ => None,
    }
}

fn turn_to(game: &mut Game<'_>, tab: usize) {
    if let Some(options) = options(game) {
        options.tab = tab;
    }
}

/// How large the game's screen is in its own pixels.
fn size(game: &Game<'_>) -> Option<[f32; 2]> {
    Some(game.pointer_metrics()?.gui.size.map(|v| v as f32))
}

/// Presses the first of the game's own buttons with one of these names, in a window of another
/// height if one is given.
pub fn press(game: &mut Game<'_>, ids: &[&str], tall: Option<f32>) -> Option<Action> {
    let (at, size) = find(game, ids, tall)?;
    Some(game.title.as_mut()?.click(at.0, at.1, size).0)
}

/// The middle of that button, and the size of the window it is in.
fn find(game: &Game<'_>, ids: &[&str], tall: Option<f32>) -> Option<((f32, f32), (f32, f32))> {
    let [w, h] = size(game)?;
    let h = tall.unwrap_or(h);
    let buttons = game.title.as_ref()?.init_children(w, h, &game.gui.atlas);
    let button = buttons.into_iter().find(|b| b.active && ids.iter().any(|id| b.id == *id))?;
    let [x, y, wide, high] = button.bounds;
    Some(((x + wide / 2.0, y + high / 2.0), (w, h)))
}

/// Presses the middle of the screen at this height, where the game's lists are.
fn click(game: &mut Game<'_>, y: f32) {
    if let Some([w, _]) = size(game)
        && let Some(title) = game.title.as_mut()
    {
        title.click((w / 2.0).floor(), y, (w, TALL));
    }
}

fn row([top, tall]: [f32; 2], i: usize) -> f32 {
    top + tall * (i as f32 + 0.5)
}

fn cycle(game: &mut Game<'_>, what: Cycle, back: bool) {
    let (tab, id) = match what {
        Cycle::Mode => (0, "game-mode"),
        Cycle::Difficulty => (0, "difficulty"),
        Cycle::Cheats => (0, "allow-cheats"),
        Cycle::Kind => (1, "world-type"),
        Cycle::Structures => (1, "generate-structures"),
        Cycle::Bonus => (1, "bonus-chest"),
    };
    turn_to(game, tab);
    // The wheel goes both ways over the game's buttons.
    if let Some((at, size)) = find(game, &[id], None)
        && let Some(title) = game.title.as_mut()
    {
        title.scroll_worlds(if back { 1.0 } else { -1.0 }, at, size);
    }
}

/// Presses what may make the world, and makes it as the game does.
fn make(game: &mut Game<'_>, ids: &[&str]) {
    if let Some(Action::Create { folder, name, seed, creative, options }) = press(game, ids, None)
        && let Err(e) = game.open_world(&folder, Some(&name), seed, creative, Some(&options))
    {
        eprintln!("dreamsmenu: the world {folder} can't be made: {e:#}");
        worlds::say(tr("space.load_failed.title"));
    }
}

/// The code of the flat world that is chosen, on the page with the presets.
fn code<'a>(game: &'a mut Game<'_>) -> Option<&'a mut String> {
    if !matches!(mode(game)?, Mode::CreateFlat { .. }) || find(game, &["presets"], None).is_some() {
        return None;
    }
    click(game, CODE);
    game.title.as_mut()?.focused_field().map(|field| field.1)
}

/// The rules there are with the chosen packs, as they are set.
fn game_rules(game: &mut Game<'_>) -> Option<GameRules> {
    let title = game.title.as_ref()?;
    let Mode::Create { options, .. } = &title.mode else { return None };
    Some(options.rules.copy_with_features(&options.enabled_features(&title.resources)))
}

fn rules(rules: &GameRules) -> Vec<Rule> {
    let value = |value| match value {
        gamerules::Value::Bool(on) => Value::Switch(on),
        gamerules::Value::Int(number) => Value::Number(number),
    };
    let of = |rule: &gamerules::Rule| {
        let key = format!("gamerule.{}", rule.name.replace(':', "."));
        let about = format!("{key}.description");
        Rule {
            id: rule.name.clone(),
            category: rule.category.clone(),
            name: words(&key),
            about: lang::has(&about).then(|| words(&about)),
            value: value(rules.get(&rule.name).unwrap_or(rule.default)),
            default: value(rule.default),
            range: [rule.min, rule.max],
        }
    };
    rules.available_rules().map(of).collect()
}

fn experiments(game: &mut Game<'_>) -> Vec<Experiment> {
    let resources = game.vanilla_root();
    let Some(options) = options(game) else { return Vec::new() };
    let packs = horizon_client::datapack::feature_repository(&resources, &options.additional_data_packs);
    let shown = packs.iter().filter(|pack| pack.selection.as_ref().is_none_or(|s| !s.hidden));
    let of = |pack: &horizon_client::datapack::DataPack| {
        let said = |kind| Some(format!("dataPack.{}.{kind}", pack.id)).filter(|key| lang::has(key)).map(|key| words(&key));
        let info = pack.selection.as_ref();
        Experiment {
            id: pack.id.clone(),
            name: said("name").or_else(|| info.map(|i| i.title.plain())).unwrap_or_else(|| pack.id.clone()),
            about: info.map(|i| i.description.plain()).or_else(|| said("description")).unwrap_or_default(),
            on: options.data_packs.contains(&pack.id),
        }
    };
    shown.map(of).collect()
}

fn layer(block: &str, height: i32) -> Layer {
    let item = match block {
        "minecraft:water" | "minecraft:lava" => format!("{block}_bucket"),
        _ => block.to_owned(),
    };
    let key = |kind| format!("{kind}.{}", item.replace([':', '/'], "."));
    let name = [key("block"), key("item")].into_iter().find(|key| lang::has(key));
    Layer { name: name.map_or_else(|| item.clone(), |key| words(&key)), item, height }
}

fn presets(printed: &str) -> Vec<Preset> {
    let of = |[id, item]: [String; 2]| Preset { item, name: words(&format!("flat_world_preset.{}", id.replace([':', '/'], "."))) };
    read::pairs(printed, "Preset", ["id", "display"]).into_iter().map(of).collect()
}

fn biomes(printed: &str) -> Vec<Biome> {
    read::pairs(printed, "Biome", ["id", "name"]).into_iter().map(|[id, name]| Biome { id, name }).collect()
}
