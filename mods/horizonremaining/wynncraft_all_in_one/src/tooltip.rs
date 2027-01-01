//! Tooltips: what is added to an item's lines, and drawing several at once or one that would
//! not fit.
use crate::MOD_ID;
use crate::items::{self, Roll, Share};
use crate::settings::{chosen, on};
use crate::styled;
use mod_api::client::hud_layout::PoseOp;
use mod_api::text::TextStyle;
use mod_api::{ClientHost, DrawContext, GuiDraw, ItemStack, Tag, Text, TooltipElement};
use std::collections::BTreeMap;

pub const COMPARE_KEY: &str = "compare";
pub const SELECT_KEY: &str = "compare_select";
pub const RANGE_KEY: &str = "roll_range";
pub const CHANCE_KEY: &str = "roll_chances";
/// Held, items show just what the game wrote, as in Wynntils.
const ORIGINAL_KEY: &str = "key.keyboard.right.shift";
const LINE: i32 = 10;
/// From the text to the edge of the box around it.
const EDGE: f32 = 4.0;
const BACK: u32 = 0xFF10_0010;
const PLAIN_BORDER: u32 = 0xFF50_00A0;
const GAP: f32 = 14.0;

pub fn text(label: impl Into<String>, colour: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(colour.to_owned());
    style.font = Some("minecraft:default".to_owned());
    style.italic = Some(false);
    Text::literal(label.into()).with_style(style)
}

const RED: &str = "#ff5555";
const GOLD: &str = "#ffaa00";
const YELLOW: &str = "#ffff55";
const GREEN: &str = "#55ff55";
const AQUA: &str = "#55ffff";

/// How rolls are written, from the settings.
#[derive(Clone, Copy, Default)]
struct Style {
    decimals: usize,
    /// 0 blends the colours, 1 has steps, 2 Wynntils' old steps.
    colours: usize,
    /// Where the steps turn aqua, in percent.
    aqua: f32,
    ranges: bool,
    /// Bad stats show the end nearer zero first, as Wynncraft does.
    near_first: bool,
}

impl Style {
    fn of(host: &dyn ClientHost) -> Self {
        Self {
            decimals: chosen(host, "roll_decimals"),
            colours: chosen(host, "roll_colours"),
            aqua: [95.0, 96.0][chosen(host, "roll_aqua").min(1)],
            ranges: on(host, "item_ranges"),
            near_first: !on(host, "best_last"),
        }
    }

    /// Cut, not rounded, so only a perfect roll shows 100 %.
    fn percent(&self, quality: f32) -> String {
        let ten = 10_f64.powi(self.decimals as i32);
        format!("{:.*}%", self.decimals, (f64::from(quality) * 100.0 * ten + 1e-3).floor() / ten)
    }

    fn colour(&self, quality: f32) -> String {
        let percent = quality * 100.0;
        match self.colours {
            0 => return ramp(quality),
            1 if percent < 20.0 => RED,
            1 if percent < 50.0 => GOLD,
            2 if percent < 30.0 => RED,
            _ if percent < 80.0 => YELLOW,
            _ if percent < self.aqua => GREEN,
            _ => AQUA,
        }
        .to_owned()
    }
}

/// Wynntils' ramp: red, gold at 40 %, yellow at 70 %, green at 90 % and aqua for the best.
fn ramp(quality: f32) -> String {
    const STEPS: [(f32, [f32; 3]); 5] = [
        (0.0, [255.0, 85.0, 85.0]),
        (0.4, [255.0, 170.0, 0.0]),
        (0.7, [255.0, 255.0, 85.0]),
        (0.9, [85.0, 255.0, 85.0]),
        (1.0, [85.0, 255.0, 255.0]),
    ];
    let quality = quality.clamp(0.0, 1.0);
    let next = STEPS.iter().position(|(at, _)| quality <= *at).unwrap_or(4).max(1);
    let ((from, a), (to, b)) = (STEPS[next - 1], STEPS[next]);
    let share = (quality - from) / (to - from);
    let [r, g, b] = [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * share).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Letters in moving rainbow colours. `turn` runs from 0 to 1.
fn rainbow(label: &str, turn: f32) -> Text {
    let mut out = text("", "#ffffff");
    for (i, c) in label.chars().enumerate() {
        let hue = (turn + i as f32 / 14.0).fract() * 6.0;
        let part = |shift: f32| (((hue + shift) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        let [r, g, b] = [0.0, 4.0, 2.0].map(|shift| (90.0 + part(shift) * 165.0) as u8);
        out.children.push(text(c, &format!("#{r:02x}{g:02x}{b:02x}")));
    }
    out
}

fn turn() -> f32 {
    const CYCLE: u128 = 3000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis());
    (now % CYCLE) as f32 / CYCLE as f32
}

#[derive(Clone, Copy, PartialEq)]
enum Detail {
    Percent,
    Range,
    Chances,
    Internal,
}

fn roll_label(roll: &Roll, detail: Detail, style: &Style) -> String {
    let percent = style.percent(roll.quality);
    // Without the item's data the roll is read off the dial, so only near.
    let Some(known) = &roll.known else {
        let near = if roll.quality > 0.0 && roll.quality < 1.0 { "~" } else { "" };
        return format!(" {near}{percent}");
    };
    let (worst, best) = known.range;
    let (first, last) = if style.near_first && worst.abs() > best.abs() { (best, worst) } else { (worst, best) };
    match detail {
        Detail::Range => format!(" [{first}, {last}]"),
        Detail::Chances => {
            let [best, up, down] = known.chances.map(|share| share * 100.0);
            format!(" ★{best:.1}% ↑{up:.1}% ↓{down:.1}%")
        }
        Detail::Internal if known.internal.0 == known.internal.1 => format!(" <{}%>", known.internal.0),
        Detail::Internal => format!(" <{}-{}%>", known.internal.0, known.internal.1),
        Detail::Percent if style.ranges => format!(" {percent} [{first}, {last}]"),
        Detail::Percent => format!(" {percent}"),
    }
}

/// The game colours the dial of a stat that got the best hidden roll with its rainbow.
pub fn is_full_roll(line: &Text) -> bool {
    const RAINBOW: &str = "#00f000";
    let hand = line.plain().chars().rev().find(|c| ('\u{E000}'..='\u{E023}').contains(c));
    hand.is_some_and(|hand| styled::has(line, RAINBOW, hand))
}

pub fn held(host: &dyn ClientHost, id: &str) -> bool {
    host.mod_key(MOD_ID, id).is_some_and(|(key, _)| host.is_key_down(&key))
}

/// What each stat counts: all of it, or with `earned` how much of it the roll brought in.
fn weight_rows(shares: &[Share], earned: bool, style: &Style) -> Vec<Text> {
    let mut shares: Vec<&Share> = shares.iter().collect();
    shares.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let title = if earned { "- Earned of each stat's weight:" } else { "- What each stat counts:" };
    let rows = shares.into_iter().map(|share| {
        let mut row = text(format!("  {} ", share.stat), "#aaaaaa");
        let quality = share.earned / share.weight.max(f32::EPSILON);
        row.children.push(text(style.percent(if earned { share.earned } else { share.weight }), &style.colour(quality)));
        if earned {
            row.children.push(text(format!(" of {}", style.percent(share.weight)), "#555555"));
        }
        row
    });
    std::iter::once(text(title, "#aaaaaa")).chain(rows).collect()
}

/// Adds everything the settings ask for to an item's lines, its name first.
pub fn adorn(host: &dyn ClientHost, name: &Text, lines: &mut Vec<Text>) {
    if host.is_key_down(ORIGINAL_KEY) {
        return;
    }
    let plain: Vec<String> = lines.iter().map(Text::plain).collect();
    let title = items::clean(&name.plain());
    let at = plain.iter().rposition(|line| items::clean(line) == title).unwrap_or(0);
    let style = Style::of(host);
    let (range, chances) = (held(host, RANGE_KEY), held(host, CHANCE_KEY));
    let rolls = items::rolls(&name.plain(), &plain);
    let full: Vec<bool> = rolls.iter().map(|roll| on(host, "roll_rainbow") && is_full_roll(&lines[roll.line])).collect();
    let coloured = |label: String, quality, full| if full { rainbow(&label, turn()) } else { text(label, &style.colour(quality)) };
    if on(host, "item_rolls") {
        let detail = match (range, chances) {
            (true, true) => Detail::Internal,
            (true, false) => Detail::Range,
            (false, true) => Detail::Chances,
            (false, false) => Detail::Percent,
        };
        for (roll, full) in rolls.iter().zip(&full) {
            lines[roll.line].children.push(coloured(roll_label(roll, detail, &style), roll.quality, *full));
        }
    }
    let shares = if on(host, "item_weights") { crate::web::weighted(&title, &plain) } else { None };
    if let Some(shares) = &shares {
        let score: f32 = shares.iter().map(|share| share.earned).sum();
        lines[at].children.push(text(format!(" [weighted {}]", style.percent(score)), &style.colour(score)));
    }
    if on(host, "item_overall")
        && let Some((quality, exact)) = items::overall(&rolls)
    {
        let words = exact && on(host, "perfect_names");
        lines[at].children.push(match quality {
            1.0.. if words => rainbow(" [Perfect]", turn()),
            0.0 if words => text(" [Defective]", "#dc143c"),
            _ => {
                let near = if exact || quality == 0.0 || quality == 1.0 { "" } else { "~" };
                coloured(format!(" [{near}{}]", style.percent(quality)), quality, full.iter().all(|full| *full))
            }
        });
    }
    if let Some(order) = chosen(host, "stat_order").checked_sub(1) {
        crate::order::sort(lines, order, on(host, "stat_groups"));
    }
    if let Some(shares) = shares.filter(|_| range) {
        lines.extend(weight_rows(&shares, chances, &style));
    }
    if on(host, "item_guess") && name.plain().contains('\u{E008}') {
        let wide = lines.iter().filter_map(|line| host.text_width(line).ok()).max().unwrap_or(0).max(160);
        let fits = |line: &Text| host.text_width(line).unwrap_or(0) <= wide;
        lines.extend(guesses(&styled::coded(name), &plain, on(host, "guess_price"), fits));
    }
    if on(host, "pouch_sort") && title.ends_with(" Pouch") {
        *lines = sorted_pouch(std::mem::take(lines));
    }
}

/// What an unidentified item can turn out to be, by level.
fn guesses(name: &str, lines: &[String], priced: bool, fits: impl Fn(&Text) -> bool) -> Vec<Text> {
    // Tier, colour, and what identifying costs: a base and so much a level.
    const TIERS: [(char, &str, &str, f32, f32); 5] = [
        ('e', "unique", "#ffff55", 3.0, 0.5),
        ('d', "rare", "#ff55ff", 8.0, 1.2),
        ('b', "legendary", "#55ffff", 12.0, 4.5),
        ('c', "fabled", "#ff5555", 16.0, 8.0),
        ('5', "mythic", "#aa00aa", 90.0, 18.0),
    ];
    let Some((before, kind)) = name.split_once("Unidentified ") else { return Vec::new() };
    let Some((_, code)) = before.rsplit_once('§') else { return Vec::new() };
    let Some((_, tier, colour, base, each)) = TIERS.iter().find(|(c, ..)| code.starts_with(*c)) else { return Vec::new() };
    let Some((low, high)) = lines.iter().find_map(|line| {
        let line = items::clean(line);
        let (low, high) = line.strip_suffix(" Level Range")?.split_once('-')?;
        Some((low.trim().parse().ok()?, high.trim().parse().ok()?))
    }) else {
        return Vec::new();
    };
    let kind = items::clean(kind.split('§').next().unwrap_or_default()).to_lowercase();
    let mut levels: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    for gear in items::boxed(&kind, tier).filter(|gear| (low..=high).contains(&gear.level)) {
        levels.entry(gear.level).or_default().push(gear.name);
    }
    let mut out = Vec::new();
    if !levels.is_empty() {
        out.push(text("- Possibilities:", "#aaaaaa"));
    }
    for (level, names) in levels {
        let price = base + (level as f32 * each).ceil();
        let price = if priced { format!(" [{price}²]") } else { String::new() };
        out.push(text(format!("  Lv. {level}{price}"), "#aaaaaa"));
        let mut row = String::new();
        for name in names {
            let longer = if row.is_empty() { format!("    {name}") } else { format!("{row}, {name}") };
            if !row.is_empty() && !fits(&text(longer.clone(), colour)) {
                out.push(text(std::mem::replace(&mut row, format!("    {name}")), colour));
            } else {
                row = longer;
            }
        }
        out.push(text(row, colour));
    }
    out
}

/// An ingredient pouch with equal stacks added up, best and highest ingredients first.
fn sorted_pouch(lines: Vec<Text>) -> Vec<Text> {
    const COLOURS: [&str; 4] = ["#555555", "#ffff55", "#ff55ff", "#55ffff"];
    let mut found: BTreeMap<_, u32> = BTreeMap::new();
    let mut at = None;
    let mut out = Vec::new();
    for line in lines {
        let plain = items::clean(&line.plain());
        let known = plain.split_once(" x ").and_then(|(count, name)| {
            let (stars, level) = items::ingredient(name)?;
            Some((count.parse::<u32>().ok()?, name.to_owned(), stars, level))
        });
        if let Some((count, name, stars, level)) = known {
            at.get_or_insert(out.len());
            *found.entry((std::cmp::Reverse((stars, level)), name)).or_default() += count;
        } else {
            out.push(line);
        }
    }
    let rows = found.into_iter().map(|((std::cmp::Reverse((stars, _)), name), count)| {
        let mut row = text(format!("{count} x "), "#aaaaaa");
        row.children.push(text(name, COLOURS[stars]));
        row.children.push(text(format!(" {}", "✫".repeat(stars)), COLOURS[stars]));
        row.children.push(text("✫".repeat(3 - stars), COLOURS[0]));
        row
    });
    let at = at.unwrap_or(out.len());
    out.splice(at..at, rows);
    out
}

/// The lines F3+H adds: the item's id, its component count and its damage.
pub fn is_technical(line: &str) -> bool {
    let id = line.split_once(':').is_some_and(|(space, path)| {
        let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_/.-".contains(c));
        word(space) && word(path)
    });
    id || line.ends_with(" component(s)") || line.starts_with("Durability: ")
}

/// One tooltip ready to draw.
pub struct Sheet {
    lines: Vec<Text>,
    border: u32,
    size: [i32; 2],
}

impl Sheet {
    pub fn new(host: &dyn ClientHost, lines: Vec<Text>, stack: Option<&ItemStack>) -> Self {
        let width = lines.iter().filter_map(|line| host.text_width(line).ok()).max().unwrap_or(0);
        let height = lines.len() as i32 * LINE;
        Self { lines, border: stack.and_then(border).unwrap_or(PLAIN_BORDER), size: [width, height] }
    }

    /// The whole tooltip of a stack that isn't under the mouse, with a line above it.
    pub fn of(host: &dyn ClientHost, stack: &ItemStack, tag: &str) -> Self {
        let name = stack.display_name(host).unwrap_or_else(|| Text::literal(""));
        let mut lines = vec![name.clone()];
        lines.extend(stack.lore(host));
        adorn(host, &name, &mut lines);
        if !tag.is_empty() {
            lines.insert(0, text(tag, "#ffff55"));
        }
        Self::new(host, lines, Some(stack))
    }

    /// A line below the tooltip.
    pub fn hint(&mut self, host: &dyn ClientHost, line: &str) {
        let line = text(line, "#55ffff");
        self.size[0] = self.size[0].max(host.text_width(&line).unwrap_or(0));
        self.size[1] += LINE;
        self.lines.push(line);
    }

    pub fn tag(&mut self, host: &dyn ClientHost, tag: &str) {
        self.lines.insert(0, text(tag, "#ffff55"));
        self.size = [self.size[0].max(host.text_width(&self.lines[0]).unwrap_or(0)), self.size[1] + LINE];
    }

    pub fn height(&self) -> i32 {
        self.size[1]
    }

    fn draw(self, draw: &mut dyn DrawContext, [x, y]: [f32; 2], scale: f32) {
        let [w, h] = self.size;
        let [w, h] = [w as f32 * scale, h as f32 * scale];
        for (edge, colour) in [(EDGE + 1.0, BACK), (EDGE, self.border), (EDGE - 1.0, BACK)] {
            draw.fill([x - edge, y - edge, w + 2.0 * edge, h + 2.0 * edge], colour);
        }
        let mut ops = vec![GuiDraw::Push(vec![PoseOp::Translate(x, y), PoseOp::Scale(scale, scale)])];
        for (row, line) in self.lines.into_iter().enumerate() {
            ops.push(GuiDraw::Text { text: line, x: 0, y: row as i32 * LINE, color: u32::MAX, shadow: true });
        }
        ops.push(GuiDraw::Pop);
        let _ = draw.gui_paint(&ops);
    }
}

/// The rarity's colour, from the tooltip style Wynncraft gives the item.
fn border(stack: &ItemStack) -> Option<u32> {
    let Tag::String(style) = stack.components()?.as_nbt().get(&"minecraft:tooltip_style".into())? else { return None };
    let style = style.to_string_lossy();
    let rarity = style.rsplit(':').next()?.trim_end_matches("_shiny");
    Some(match rarity {
        "normal" => 0xFFFF_FFFF,
        "unique" => 0xFFFF_FF55,
        "rare" => 0xFFFF_55FF,
        "legendary" => 0xFF55_FFFF,
        "fabled" => 0xFFFF_5555,
        "mythic" => 0xFFAA_00AA,
        "crafted" => 0xFF00_AAAA,
        _ => return None,
    })
}

/// Tooltips side by side in the middle of the screen, shrunk until they fit.
pub fn draw_row(draw: &mut dyn DrawContext, sheets: Vec<Sheet>, screen: [f32; 2]) {
    let wide: i32 = sheets.iter().map(|sheet| sheet.size[0]).sum();
    let high = sheets.iter().map(|sheet| sheet.size[1]).max().unwrap_or(1).max(1);
    let gaps = (sheets.len() + 1) as f32 * GAP;
    let scale = ((screen[0] - gaps) / wide.max(1) as f32).min((screen[1] - 2.0 * GAP) / high as f32).min(1.0);
    let mut x = (screen[0] - wide as f32 * scale - gaps) / 2.0 + GAP;
    for sheet in sheets {
        let [w, h] = sheet.size.map(|side| side as f32 * scale);
        sheet.draw(draw, [x, (screen[1] - h) / 2.0], scale);
        x += w + GAP;
    }
}

/// A tooltip too tall for the screen, shrunk and beside the mouse.
/// Beside the mouse as the game draws tooltips, made smaller only when it wouldn't fit.
pub fn draw_beside(draw: &mut dyn DrawContext, sheet: Sheet, mouse: [f32; 2], screen: [f32; 2]) {
    let edge = EDGE + 1.0;
    if sheet.size[1] as f32 + 2.0 * edge > screen[1] {
        return draw_fitted(draw, sheet, mouse, screen);
    }
    let [wide, tall] = sheet.size.map(|side| side as f32);
    let right = mouse[0] + 12.0;
    let x = if right + wide + edge > screen[0] { (mouse[0] - 12.0 - wide).max(edge) } else { right };
    sheet.draw(draw, [x, (mouse[1] - 12.0).clamp(edge, screen[1] - edge - tall)], 1.0);
}

pub fn draw_fitted(draw: &mut dyn DrawContext, sheet: Sheet, mouse: [f32; 2], screen: [f32; 2]) {
    let edge = EDGE + 1.0;
    let scale = (screen[1] - 2.0 * edge) / sheet.size[1] as f32;
    let wide = sheet.size[0] as f32 * scale;
    let right = mouse[0] + 12.0;
    let x = if right + wide + edge > screen[0] { (mouse[0] - 12.0 - wide).max(edge) } else { right };
    sheet.draw(draw, [x, edge], scale);
}

/// The lines of a tooltip that is only text.
pub fn only_text(elements: &[TooltipElement]) -> Option<Vec<Text>> {
    elements
        .iter()
        .map(|element| match element {
            TooltipElement::Text(line, _) => Some(line.clone()),
            TooltipElement::Image(_) => None,
        })
        .collect()
}

pub fn comparing(host: &dyn ClientHost) -> bool {
    held(host, COMPARE_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(lines: &[Text]) -> Vec<String> {
        lines.iter().map(Text::plain).collect()
    }

    #[test]
    fn a_box_lists_what_it_can_be_by_level() {
        let lore = vec!["\u{CFFFF}70-75 Level Range".to_owned()];
        let lines = plain(&guesses("§f\u{E008}\u{D0002}§bUnidentified Boots", &lore, true, |_| true));
        assert_eq!(lines[0], "- Possibilities:");
        let level = lines.iter().position(|line| line.starts_with("  Lv. 73 [341²]")).unwrap();
        assert!(lines[level + 1].contains("Passus Lux"), "{lines:?}");
        assert!(guesses("§f\u{E008}§bUnidentified Boots", &[], true, |_| true).is_empty());
    }

    #[test]
    fn a_pouch_is_added_up_and_sorted() {
        let line = |s: &str| Text::literal(s.to_owned());
        let lines = ["Pouch", "2 x Acid Magma", "1 x Accursed Effigy", "3 x Acid Magma", "1 x Some Junk"];
        let sorted = plain(&sorted_pouch(lines.map(line).to_vec()));
        assert_eq!(sorted, ["Pouch", "1 x Accursed Effigy ✫✫✫", "5 x Acid Magma ✫✫✫", "1 x Some Junk"]);
    }

    #[test]
    fn only_technical_lines_are_hidden() {
        assert!(is_technical("minecraft:potion") && is_technical("11 component(s)"));
        assert!(!is_technical("Quest: Reincarnation") && !is_technical("Combat Level 75"));
    }

    #[test]
    fn only_a_perfect_roll_shows_a_hundred() {
        let style = |decimals| Style { decimals, ..Style::default() };
        assert_eq!([0.9996, 1.0, 0.29, 0.0].map(|q| style(1).percent(q)), ["99.9%", "100.0%", "29.0%", "0.0%"]);
        assert_eq!(style(0).percent(0.55), "55%");
    }

    #[test]
    fn steps_turn_where_wynntils_steps_do() {
        let style = |colours, aqua| Style { colours, aqua, ..Style::default() };
        assert_eq!([0.1, 0.2, 0.5, 0.8, 0.95].map(|q| style(1, 95.0).colour(q)), [RED, GOLD, YELLOW, GREEN, AQUA]);
        assert_eq!([0.29, 0.3, 0.8, 0.955].map(|q| style(2, 96.0).colour(q)), [RED, YELLOW, GREEN, GREEN]);
    }

    #[test]
    fn a_bad_stat_can_start_near_zero() {
        let known = items::Known { range: (-10, -6), chances: [0.1, 0.2, 0.3], internal: (100, 104) };
        let roll = Roll { line: 0, quality: 0.5, known: Some(known) };
        let label = |near_first| roll_label(&roll, Detail::Range, &Style { near_first, ..Style::default() });
        assert_eq!([label(false), label(true)], [" [-10, -6]", " [-6, -10]"]);
    }

    #[test]
    fn the_games_rainbow_marks_a_full_roll() {
        let mut line = text("Loot +13% \u{E023}", "#aaaaaa");
        line.children.push(text("\u{E01A}", "#00F000"));
        assert!(is_full_roll(&line));
        line.children[0] = text("\u{E01A}", "#55ff55");
        assert!(!is_full_roll(&line));
    }

    #[test]
    fn weights_are_listed_heaviest_first() {
        let share = |stat: &str, weight, earned| Share { stat: stat.to_owned(), weight, earned };
        let shares = [share("Loot", 0.25, 0.25), share("Walk Speed", 0.75, 0.3)];
        let style = Style { decimals: 1, ..Style::default() };
        assert_eq!(plain(&weight_rows(&shares, false, &style)[1..]), ["  Walk Speed 75.0%", "  Loot 25.0%"]);
        assert_eq!(plain(&weight_rows(&shares, true, &style)[1..]), ["  Walk Speed 30.0% of 75.0%", "  Loot 25.0% of 25.0%"]);
    }

    #[test]
    fn the_ramp_ends_on_wynntils_colours() {
        assert_eq!([0.0, 0.4, 0.9, 1.0].map(ramp), ["#ff5555", "#ffaa00", "#55ff55", "#55ffff"]);
    }
}
