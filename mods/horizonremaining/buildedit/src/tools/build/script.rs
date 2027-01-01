//! Script brush: a Lua script runs once for every block of the brush and says what comes there.
//! Its `$..$` directives become options.
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use crate::api::{Cx, Hit, Overlay};
use crate::editor::widgets::slot;
use crate::noise::random_seed;
use crate::script::kit;
use crate::script::lua::{self, Answered, Program, Runner};
use crate::script::text::{self, Ask, Asked, Kind, Value, Values};
use crate::script::Trouble;
use crate::tools::brush::{Brush, BrushTool, Canvas, Cover, Touch, Work, parallel};
use crate::tools::keep::{Keep, Keeper};
use crate::tuning::script as t;
use crate::world::blocks::Reader;
use crate::world::states::States;
use crate::world::P;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// What the last runs had to say.
#[derive(Default)]
struct Report {
    trouble: Option<Trouble>,
    said: Vec<String>,
    /// Lines of `said` already shown over the status bar.
    shown: usize,
}
#[derive(Clone)]
pub struct Script {
    brush: Brush,
    script: String,
    /// The user's own text while a ready rule is used.
    own: String,
    values: Values,
    /// The script `asks` came from.
    read: String,
    asks: Vec<Ask>,
    once: bool,
    editing: bool,
    report: Arc<Mutex<Report>>,
}
const FIRST: &str = "-- Runs for every block of the brush.\n-- x, y, z is its place; what it returns is placed there.\nif isSolid(getBlock(x, y, z)) and getBlock(x, y+1, z) == blocks.air then\n    return $blockState(Block, moss_block)$\nend\n";
/// Rules to choose from: a name, what it does, the script.
const RULES: [(&str, &str, &str); 7] = [
    ("Cover the top", "Lays a block on top of everything the sky side of which is free, such as moss, snow or grass.", "if isSolid(getBlock(x, y, z)) and getBlock(x, y+1, z) == blocks.air\n    and math.random() < $float(Amount, 0.8, 0, 1)$ then\n    return $blockState(Block, moss_block)$\nend\n"),
    ("Scatter plants", "Stands plants or other small things on the ground, two kinds by chance.", "if getBlock(x, y, z) == blocks.air and isSolid(getBlock(x, y-1, z))\n    and math.random() < $float(Amount, 0.25, 0, 1)$ then\n    if math.random() < $float(Share of the second, 0.2, 0, 1)$ then\n        return $blockState(Second plant, poppy)$\n    end\n    return $blockState(Plant, short_grass)$\nend\n"),
    ("Checkerboard", "Turns solid blocks into squares of two kinds.", "if isSolid(getBlock(x, y, z)) then\n    local size = $int(Square size, 1, 1, 16)$\n    local n = math.floor(x / size) + math.floor(y / size) + math.floor(z / size)\n    if n % 2 == 0 then\n        return $blockState(First block, polished_andesite)$\n    end\n    return $blockState(Second block, polished_diorite)$\nend\n"),
    ("Bands by height", "Draws a band of another block round a build every few blocks up.", "if isSolid(getBlock(x, y, z)) and y % $int(Every, 5, 2, 64)$ < $int(Thickness, 1, 1, 16)$ then\n    return $blockState(Block, smooth_stone)$\nend\n"),
    ("Trim the edges", "Changes only the outer edges and corners of a build, as a frame.", "if isSolid(getBlock(x, y, z)) then\n    local open = 0\n    if not isSolid(getBlock(x+1, y, z)) or not isSolid(getBlock(x-1, y, z)) then open = open + 1 end\n    if not isSolid(getBlock(x, y+1, z)) or not isSolid(getBlock(x, y-1, z)) then open = open + 1 end\n    if not isSolid(getBlock(x, y, z+1)) or not isSolid(getBlock(x, y, z-1)) then open = open + 1 end\n    if open >= 2 then\n        return $blockState(Block, polished_deepslate)$\n    end\nend\n"),
    ("Worn patches", "Swaps patches of a wall for an older looking block.", "if isSolid(getBlock(x, y, z)) then\n    local size = $float(Patch size, 6, 1, 64)$\n    local v = getSimplexNoise(x / size, y / size, z / size) * 0.5 + 0.5\n    if v < $float(Amount, 0.35, 0, 1)$ then\n        return $blockState(Block, mossy_cobblestone)$\n    end\nend\n"),
    ("Hang from above", "Hangs chains, roots or vines of different lengths from a ceiling.", "if getBlock(x, y, z) == blocks.air then\n    local v = getSimplexNoise(x * 3.7, 0.5, z * 3.7) * 0.5 + 0.5\n    local length = math.floor((v - 1 + $float(Amount, 0.5, 0, 1)$) * 2 * $int(Longest, 5, 1, 32)$)\n    for n = 1, length do\n        if isSolid(getBlock(x, y+n, z)) then\n            return $blockState(Block, iron_chain)$\n        end\n    end\nend\n"),
];
impl Default for Script {
    fn default() -> Self {
        Self { brush: Brush::default(), script: RULES[0].2.into(), own: FIRST.into(), values: Values::new(), read: String::new(), asks: vec![], once: false, editing: false, report: Arc::default() }
    }
}
impl Keep for Script {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("script", &mut self.script);
        k.field("own_script", &mut self.own);
        k.field("values", &mut self.values);
    }
}
fn lock(m: &Mutex<Report>) -> std::sync::MutexGuard<'_, Report> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl Script {
    /// Reads the directives anew when the text has changed.
    fn look(&mut self, states: &States) {
        text::found(&mut self.values, states);
        if self.read == self.script || states.states.is_empty() {
            return;
        }
        // Scripts copied from elsewhere come with other line ends and spaces.
        self.script = self.script.replace("\r\n", "\n").replace('\u{a0}', " ");
        self.read.clone_from(&self.script);
        match text::asks(&self.script, states) {
            Ok((asks, once)) => {
                (self.asks, self.once) = (asks, once);
                lock(&self.report).trouble = None;
            }
            Err(e) => lock(&self.report).trouble = Some(e),
        }
    }
}
/// The options a script asks for, in its categories.
pub fn widgets(values: &mut Values, asks: &[Ask], ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let mut asks = asks;
    while !asks.is_empty() {
        let n = asks.iter().position(|a| a.what == Asked::Category).unwrap_or(asks.len());
        group(values, &asks[..n], ui, cx);
        let Some(head) = asks.get(n) else { return };
        let rest = &asks[n + 1..];
        let m = rest.iter().position(|a| a.what == Asked::Category).unwrap_or(rest.len());
        form::group(ui, &head.title, true, |ui| group(values, &rest[..m], ui, cx));
        asks = &rest[m..];
    }
}
fn group(values: &mut Values, asks: &[Ask], ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    for a in asks {
        let Some(mut v) = a.value(values, *cx.active) else { continue };
        match (&mut v, &a.what) {
            (Value::Int(i), Asked::Int { min, max, .. }) => _ = form::Number::new(i, *min..=*max, &a.title).hold().show(ui),
            (Value::Float(f), Asked::Float { min, max, .. }) => _ = form::Number::new(f, *min..=*max, &a.title).hold().show(ui),
            (Value::Boolean(b), _) => _ = form::check(ui, b, &a.title),
            (Value::State(s), _) => {
                ui.horizontal(|ui| {
                    slot(ui, cx, ("script block", &a.title), s);
                    ui.label(&a.title);
                });
            }
            _ => {}
        }
        // Blocks without a default follow the active one until chosen.
        if a.value(values, *cx.active) != Some(v.clone()) {
            values.insert(a.title.clone(), v);
        }
    }
}
/// The window a script is written in; `said`: what it printed, `foot`: more below the text.
pub fn window(ctx: &egui::Context, id: egui::Id, title: &str, script: &mut String, trouble: Option<&Trouble>, said: &[String], note: &str, open: &mut bool, foot: impl FnOnce(&mut egui::Ui, &mut String)) {
    *open &= form::float::stays(ctx, id);
    egui::Window::new(title).id(id).open(open).collapsible(false).default_pos(ctx.content_rect().center() - egui::vec2(280.0, 260.0)).default_size([560.0, 460.0]).show(ctx, |ui| {
        let below = 56.0 + if said.is_empty() { 0.0 } else { 80.0 };
        let font = FontId::monospace(13.0);
        egui::ScrollArea::both().id_salt("script text").auto_shrink(false).max_height((ui.available_height() - below).max(120.0)).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let lines = script.split('\n').count();
                let bad = trouble.and_then(|t| t.line);
                let mut numbers = LayoutJob::default();
                for l in 1..=lines {
                    let color = if bad == Some(l) { theme::now().error } else { theme::now().weak };
                    numbers.append(&format!("{l:>4}\n"), 0.0, TextFormat { font_id: font.clone(), color, background: if bad == Some(l) { theme::code().wrong } else { Color32::TRANSPARENT }, ..Default::default() });
                }
                ui.add(egui::Label::new(numbers).selectable(false));
                let mut layout = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| ui.fonts_mut(|f| f.layout_job(colored(text.as_str(), &font, bad)));
                ui.add(egui::TextEdit::multiline(script).id_salt("script").code_editor().desired_width(f32::INFINITY).desired_rows(20).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).layouter(&mut layout));
            });
        });
        match trouble {
            Some(t) => _ = form::problem(ui, t.to_string()),
            None => _ = form::note(ui, note),
        }
        if !said.is_empty() {
            egui::ScrollArea::vertical().id_salt("script said").max_height(70.0).stick_to_bottom(true).auto_shrink([false, true]).show(ui, |ui| said.iter().for_each(|l| _ = ui.monospace(l)));
        }
        foot(ui, script);
    });
}
/// Reads the blocks' colours once, if the script asks for any.
pub fn colors(script: &str, cx: &mut Cx<'_>) {
    if script.contains("RGB") && !lua::has_colors() {
        let defaults: Vec<u32> = cx.states.blocks.iter().map(|b| b.default).collect();
        let found = crate::editor::thumbnail::colors(cx, &defaults);
        lua::colors(cx.states.states.iter().map(|s| found.get(s.block as usize).copied().flatten()).collect());
    }
}
/// The script in colours.
fn colored(source: &str, font: &FontId, bad: Option<usize>) -> LayoutJob {
    const KNOWN: &[&str] = &["getBlock", "getBlockState", "setBlock", "isSolid", "isBlockTagged", "getHighestBlockYAt", "withBlockProperty", "getBlockProperty", "getBlockRGB", "findClosestBlockToRGB", "getSimplexNoise", "getVoroniEdgeNoise", "getFluidBlockStateOrAir", "blocks", "math", "table", "string", "print"];
    let mut job = LayoutJob::default();
    let mut put = |from: usize, to: usize, color: Color32| {
        if from < to {
            job.append(&source[from..to], 0.0, TextFormat { font_id: font.clone(), color, ..Default::default() });
        }
    };
    let (plain, code) = (theme::now().text, theme::code());
    let mut last = 0;
    for p in text::pieces(source) {
        let word = &source[p.from..p.to];
        let color = match p.kind {
            Kind::Comment => code.comment,
            Kind::Text => code.string,
            Kind::Number => code.number,
            Kind::Keyword => code.keyword,
            Kind::Directive => code.directive,
            Kind::Name if KNOWN.contains(&word) || kit::KNOWN.contains(&word) => code.known,
            _ => plain,
        };
        put(last, p.from, plain);
        put(p.from, p.to, color);
        last = p.to;
    }
    put(last, source.len(), plain);
    if let Some(l) = bad {
        // The whole line, wherever its pieces begin.
        let from = source.split('\n').take(l - 1).map(|l| l.len() + 1).sum::<usize>();
        let to = from + source.split('\n').nth(l - 1).map_or(0, str::len);
        for s in &mut job.sections {
            if s.byte_range.start.0 < to && s.byte_range.end.0 > from {
                s.format.background = theme::code().wrong;
            }
        }
    }
    job
}
impl BrushTool for Script {
    const ID: &'static str = "script_brush";
    const ABOUT: crate::api::About = crate::api::About { what: "Paints by a rule. Choose a ready one and set it up, or write your own.", verb: "Paint", hands: &[("use", "Hold and drag to paint")] };
    const NAME: &'static str = "Script brush";
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        form::section(ui, "Rule");
        let mut at = RULES.iter().position(|r| r.2 == self.script).unwrap_or(RULES.len());
        let names: Vec<(usize, &str)> = RULES.iter().map(|r| r.0).chain(["Your own script"]).enumerate().collect();
        let before = at;
        if form::choose(ui, "Paints", &mut at, &names) {
            if before == RULES.len() {
                self.own.clone_from(&self.script);
            }
            self.script = RULES.get(at).map_or_else(|| self.own.clone(), |r| r.2.into());
            self.values.clear();
            self.editing = at == RULES.len();
        }
        self.look(cx.states);
        form::note(ui, RULES.get(at).map_or("Your own rule: a few lines of Lua that decide about each block.", |r| r.1));
        widgets(&mut self.values, &self.asks, ui, cx);
        if let Some(t) = &lock(&self.report).trouble {
            form::problem(ui, t.to_string());
        }
        if form::quiet(ui, if self.editing { "Close the script" } else if at < RULES.len() { "See and change its script" } else { "Edit the script" }).hint("Opens the text of the rule in a window. A changed rule becomes your own script.").clicked() {
            self.editing = !self.editing;
        }
        if self.once {
            form::note(ui, "Runs once for each click.");
        } else {
            form::section(ui, "Brush");
            self.brush.main(ui);
            self.brush.shape.show(ui);
        }
        form::group_with(ui, "Bigger ready-made tools", "6 tools", false, |ui| {
            form::note(ui, "Roofs, bridges, stairs and more. A click puts one into the toolbox as a tool of its own.");
            crate::tools::custom::window::ready(ui);
        });
        if self.editing {
            let (trouble, said) = { let r = lock(&self.report); (r.trouble.clone(), r.said.clone()) };
            let note = if self.once { "Runs once for each click" } else { "Runs for every block of the brush" };
            window(ui.ctx(), egui::Id::unique("buildedit script"), "Script", &mut self.script, trouble.as_ref(), &said, note, &mut self.editing, |_, _| {});
        }
    }
    fn shown(&mut self) -> Option<Brush> {
        (!self.once).then_some(self.brush)
    }
    fn hover(&mut self, _: Option<Hit>, cx: &mut Cx<'_>) {
        self.look(cx.states);
        let mut r = lock(&self.report);
        if r.said.len() > r.shown {
            r.shown = r.said.len();
            crate::editor::say(r.said.last().cloned().unwrap_or_default());
        }
    }
    fn extra(&self, over: Option<Hit>, out: &mut Overlay) {
        if let (true, Some(h)) = (self.once, over) {
            out.cuboid(h.pos.map(|v| f64::from(v) - 0.01), h.pos.map(|v| f64::from(v) + 1.01), [255, 255, 255, 255], 2.0);
        }
    }
    fn work(&mut self, _: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        self.look(cx.states);
        colors(&self.script, cx);
        *lock(&self.report) = Report::default();
        match Program::new(&self.script, &self.values, *cx.active, random_seed(), cx.states) {
            Ok(program) => Some(Box::new(Running { program, brush: self.brush, cover: Cover::default(), report: self.report.clone(), done: false })),
            Err(e) => {
                crate::editor::say(format!("Script: {e}"));
                log::info!("script: {e}");
                lock(&self.report).trouble = Some(e);
                None
            }
        }
    }
}
struct Running {
    program: Program,
    brush: Brush,
    cover: Cover,
    report: Arc<Mutex<Report>>,
    /// It has run once, or failed.
    done: bool,
}
impl Work for Running {
    fn name(&self) -> String {
        "Script brush".into()
    }
    fn effort(&self) -> f64 {
        if self.program.once { 1.0 } else { t::EFFORT }
    }
    fn reach(&self) -> i32 {
        if self.program.once { 48 } else { self.brush.radius + 16 }
    }
    fn step(&mut self, canvas: &mut Canvas, path: &[Touch]) {
        if self.done {
            return;
        }
        let mut new: Vec<P> = Vec::new();
        if self.program.once {
            self.done = true;
            new.extend(path.first().map(|p| p.at));
        } else {
            for p in path {
                let b = self.brush.bounds(p.at);
                for y in b.min[1]..=b.max[1] {
                    for z in b.min[2]..=b.max[2] {
                        for x in b.min[0]..=b.max[0] {
                            let q = [x, y, z];
                            if self.brush.at([x - p.at[0], y - p.at[1], z - p.at[2]]) < 1.0 && !self.cover.has(q) {
                                self.cover.set(q);
                                new.push(q);
                            }
                        }
                    }
                }
            }
        }
        // Few blocks are not worth a thread, and every thread reads the script anew.
        let parts: Vec<&[P]> = new.chunks((new.len() / 32).clamp(256, 4096)).collect();
        let (program, this, began) = (&self.program, &*canvas, Instant::now());
        let limit = if program.once { t::ONCE } else { t::ONE };
        let results = parallel(&parts, |part| {
            let mut out: Vec<(P, u32)> = Vec::new();
            let mut may = this.here();
            let mut reader = Reader::new(&*this.blocks);
            let mut runner = match Runner::new(program, false) {
                Ok(r) => r,
                Err(e) => return (out, vec![], Some(e)),
            };
            for p in *part {
                if !program.once && !may.may(*p) {
                    continue;
                }
                if !program.once && began.elapsed() > t::STEP {
                    return (out, runner.said(), Some(Trouble::new(None, "it takes too long for so many blocks")));
                }
                match runner.run(&mut reader, *p, limit) {
                    Ok((set, answer)) => {
                        out.extend(set);
                        if let Answered::State(s) = answer {
                            out.push((*p, s));
                        }
                        if out.len() > t::BLOCKS {
                            return (out, runner.said(), Some(Trouble::new(None, "it sets too many blocks")));
                        }
                    }
                    Err(e) => return (out, runner.said(), Some(e)),
                }
            }
            (out, runner.said(), None)
        });
        let blocks = canvas.blocks.clone();
        let mut reader = Reader::new(&*blocks);
        for (set, said, trouble) in results {
            for (p, state) in set {
                canvas.put(p, state, &mut reader);
            }
            let mut r = lock(&self.report);
            r.said.extend(said);
            r.said.truncate(t::LINES);
            if let Some(e) = trouble.filter(|_| r.trouble.is_none()) {
                log::info!("script: {e}");
                crate::editor::say(format!("Script: {e}"));
                r.trouble = Some(e);
                self.done = true;
            }
        }
    }
}
