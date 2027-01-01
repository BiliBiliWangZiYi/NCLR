//! `addon.universal`: item, fluid, energy and progress storage.
use crate::accessor::*;
use crate::client::*;
use crate::names::tag_str;
use crate::render::{self, human_number, scaled, theme};
use crate::text::*;
use crate::ui::{self, Fluid, Node, NodeExt, Orientation, Part, ProgressStyle, ProgressView, Tooltip};
use crate::cx;
use mod_api::*;

pub static TABLE: &[Provider] = &[
    p("minecraft:item_storage", any_block, item_storage).at(1000),
    p("minecraft:item_storage", any_entity, item_storage).at(1000),
    p("minecraft:fluid_storage", any_block, fluid_storage).at(1000),
    p("minecraft:fluid_storage", any_entity, fluid_storage).at(1000),
    p("minecraft:energy_storage", any_block, energy_storage).at(1000),
    p("minecraft:energy_storage", any_entity, energy_storage).at(1000),
    p("minecraft:progress", any_block, progress).at(1000).required(),
    p("minecraft:progress", any_entity, progress).at(1000).required(),
];

/// `ClientViewGroup` before its views are read.
struct Group<'a> {
    provider: String,
    views: &'a [Tag],
    title: Option<Text>,
    box_progress: f32,
    extra: Option<&'a Tag>,
}

fn groups<'a>(c: &'a Ctx<'_>, key: &str) -> Vec<Group<'a>> {
    let Some(t) = c.a.get(key) else { return Vec::new() };
    let provider = t.get("id").and_then(tag_str).unwrap_or_default();
    let Some(Tag::List(list)) = t.get("groups") else { return Vec::new() };
    list.iter()
        .map(|g| {
            let extra = g.get("extra");
            Group {
                provider: provider.clone(),
                views: match g.get("views") {
                    Some(Tag::List(v)) => v,
                    _ => &[],
                },
                title: None,
                box_progress: extra.and_then(|e| e.get("Progress")).and_then(crate::vanilla::float).unwrap_or(0.0),
                extra,
            }
        })
        .collect()
}

fn renders_group(g: &[Group<'_>]) -> bool {
    g.len() > 1 || g.first().is_some_and(|g| g.title.is_some() || g.box_progress > 0.0)
}

/// `ClientViewGroup.tooltip`.
fn each<'a>(t: &mut Tooltip, list: &[Group<'a>], boxed: bool, mut f: impl FnMut(&mut Tooltip, &Group<'a>)) {
    for g in list {
        if !boxed {
            f(t, g);
            continue;
        }
        let mut inner = Tooltip::default();
        f(&mut inner, g);
        if let Some(style) = theme().map(|t| t.view_group_style.clone()) {
            t.add(ui::boxed(inner, style).flex_grow(1));
        }
    }
}

/// `renderHeader`.
fn header(t: &mut Tooltip, g: &Group<'_>) {
    if let Some(title) = &g.title {
        t.add(render::horizontal_line());
        t.append(scaled(render::text(title.clone()), 0.5));
        t.append(render::horizontal_line().flex_grow(1));
    }
}

struct ItemView {
    stack: Option<ItemStack>,
    count: i64,
    amount: Option<String>,
}

fn views(c: &Ctx<'_>, g: &Group<'_>) -> Vec<ItemView> {
    let campfire = g.provider == "minecraft:campfire";
    let read = |t: &Tag| {
        let (stack, count) = get_item(c.h, t).map_or((None, 0), |s| (Some(s.0), s.1));
        let amount = t.get("cooking").and_then(int).map(|v| cx::string(&seconds(v as i32, c.tick_rate(), false)));
        (!campfire || amount.is_some()).then_some(ItemView { stack, count, amount })
    };
    g.views.iter().filter_map(read).collect()
}

fn item_storage(c: &Ctx<'_>, t: &mut Tooltip) {
    if c.a.block().is_some_and(BlockAcc::is_furnace) {
        return;
    }
    if c.a.get("minecraft:item_storage").is_none() {
        if c.a.int("Loot") == Some(1) {
            t.add_text(tr("jade.loot_not_generated", []));
        } else if c.a.int("Locked") == Some(1) {
            t.add_text(tr("jade.locked", []));
        }
        return;
    }
    let list = groups(c, "minecraft:item_storage");
    if list.is_empty() {
        return;
    }
    let amount = |n: i64| human_number(n as f64, "", false, false);
    let (mut names, mut widest, mut total) = (true, 0, 0);
    let limit = c.int("minecraft:item_storage.show_name_amount");
    for v in list.iter().flat_map(|g| views(c, g)) {
        names &= v.amount.is_none();
        if v.stack.is_some() {
            total += 1;
            names &= total != limit;
        }
        if names {
            widest = widest.max(cx::text_width(&lit(amount(v.count))));
        }
    }
    let boxed = renders_group(&list);
    each(t, &list, boxed, |t, g| {
        if boxed {
            t.add(render::horizontal_line());
            if let Some(title) = &g.title {
                t.append(scaled(render::text(title.clone()), 0.5));
                t.append(render::horizontal_line().flex_grow(1));
            }
        }
        let all = views(c, g);
        if let Some(e) = g.extra.filter(|_| all.is_empty()) {
            let done = e.get("Collecting").and_then(crate::vanilla::float).unwrap_or(-1.0);
            if (0.0..1.0).contains(&done) {
                let mut line = tr("jade.collectingItems", []);
                if done != 0.0 {
                    line = line.append(lit(format!(" {}%", (done * 100.0) as i32)));
                }
                t.add_text(line);
            }
        }
        let max = c.int(if c.a.details {
            "minecraft:item_storage.detailed_amount"
        } else {
            "minecraft:item_storage.normal_amount"
        });
        let row = c.int("minecraft:item_storage.items_per_line");
        let (mut drawn, mut line): (i32, Vec<Node>) = (0, Vec::new());
        for (i, v) in all.into_iter().take(usize::try_from(max).unwrap_or(0)).enumerate() {
            let Some(mut stack) = v.stack else { continue };
            if i > 0 && (names || drawn >= row) {
                t.add_line(std::mem::take(&mut line));
                t.set_line_margin(-1, false, 0);
                drawn = 0;
            }
            if names {
                let name = strip_color(hover(c.h, &stack));
                line.push(ui::small_item(Some(stack)));
                let s = amount(v.count);
                let width = cx::text_width(&lit(s.clone()));
                if width < widest {
                    line.push(ui::spacer(widest - width, 0));
                }
                line.push(render::text(lit(s).append(lit("\u{d7} ")).append(name)).silent());
            } else {
                // A stack drawn with more than it may hold keeps its number as text.
                let text = v.amount.or_else(|| {
                    let _ = stack.set_count(1);
                    (v.count > 1).then(|| amount(v.count))
                });
                line.push(ui::item(Some(stack), 1.0, text));
            }
            drawn += 1;
        }
        if !line.is_empty() {
            t.add_line(line);
        }
    });
}

// ---- fluids ----------------------------------------------------------------

const BUCKET: i64 = 81000;

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// `FluidTextHelper.getUnicodeFraction`, simplified.
fn fraction(n: i64, d: i64) -> String {
    let g = gcd(n, d).max(1);
    let digits = |v: i64, zero: &[char; 10]| -> String {
        v.to_string().bytes().map(|b| zero[usize::from(b - b'0')]).collect()
    };
    const UP: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    const DOWN: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
    format!("{}\u{2044}{}", if n == 0 { String::new() } else { digits(n / g, &UP) }, digits(d / g, &DOWN))
}

/// `getMillibuckets(amount, true)`: the text and what is said for it.
fn millibuckets(v: i64) -> (String, String) {
    let mb = v / 81;
    let left = v % BUCKET;
    let grouped = |v: i64| message_format("{0}", &[Arg::N(v as f64)]).unwrap_or_default();
    let make = |int_text: String, whole: i64, n: i64, d: i64, unit: &str| {
        let said_fraction = || {
            let g = gcd(n, d).max(1);
            let key = format!("narration.jade.{}/{}", n / g, d / g);
            template(&key).unwrap_or_else(|| {
                format_string("narration.jade.N/N", &[Arg::N((n / g) as f64), Arg::N((d / g) as f64)])
            })
        };
        let (shown, said) = if d == 0 {
            (format!("{int_text}{unit}"), int_text.clone())
        } else if int_text.is_empty() {
            (format!("{}{unit}", fraction(n, d)), said_fraction())
        } else {
            let said = format_string("narration.jade.integer_and_fraction", &[int_text.as_str().into(), said_fraction().into()]);
            (format!("{int_text} {}{unit}", fraction(n, d)), said)
        };
        let number = whole as f64 + if d == 0 { 0.0 } else { n as f64 / d as f64 };
        let said = format_string(&format!("narration.jade.unit.{unit}"), &[said.into(), Arg::N(number)]);
        (shown, said)
    };
    let text = |whole: i64, d: i64| if whole == 0 && d != 0 { String::new() } else { grouped(whole) };
    if left == 0 || v >= BUCKET * 100 {
        let s = human_number(mb as f64, "B", true, true);
        return match s.strip_suffix("mB") {
            Some(n) => make(n.into(), mb, 0, 0, "mB"),
            None => make(s.trim_end_matches('B').into(), mb / 1000, 0, 0, "B"),
        };
    }
    if v % 81 == 0 {
        return make(text(mb, 0), mb, 0, 0, "mB");
    }
    let g = gcd(left, BUCKET);
    if g >= 1000 {
        return make(text(mb / 1000, 1), mb / 1000, left / g, BUCKET / g, "B");
    }
    make(text(mb, 1), mb, v % 81, 81, "mB")
}

fn fluid_storage(c: &Ctx<'_>, t: &mut Tooltip) {
    if !c.a.details && c.on("minecraft:fluid_storage.detailed") {
        return;
    }
    let list = groups(c, "minecraft:fluid_storage");
    let boxed = renders_group(&list);
    let style = c.mode("minecraft:fluid_storage.style");
    each(t, &list, boxed, |t, g| {
        if boxed {
            header(t, g);
        }
        for v in g.views {
            let n = |k: &str| v.get(k).and_then(int).unwrap_or(0);
            let (amount, capacity) = (n("amount"), n("capacity"));
            if capacity <= 0 {
                continue;
            }
            let fluid = v.get("fluid").and_then(tag_str).unwrap_or_default();
            let (now, max) = (millibuckets(amount), millibuckets(capacity));
            let key = if style == "PLAIN_TEXT" { "jade.fluid.text" } else { "jade.fluid" };
            let (text, said) = if fluid == "minecraft:empty" {
                let empty = tr("jade.fluid.empty", []);
                (tr("jade.fluid", [empty.clone(), lit(max.0.clone())]), tr("jade.fluid", [empty, lit(max.1.clone())]))
            } else {
                let name = info(strip_color(tr(&block_key(&fluid), [])));
                let full = c.a.details || style != "PROGRESS_BAR";
                let amount = if full {
                    tr("jade.fluid.with_capacity", [info(lit(now.0.clone())), lit(max.0.clone())])
                } else {
                    info(lit(now.0.clone()))
                };
                let said = if full {
                    format_string("narration.jade.withCapacity", &[now.1.as_str().into(), max.1.as_str().into()])
                } else {
                    now.1.clone()
                };
                (tr(key, [name.clone(), amount]), tr(key, [name, lit(said)]))
            };
            match style.as_str() {
                "PLAIN_TEXT" => t.add(render::text(text).narrate(said)),
                "ICON" => {
                    t.add(ui::small_item(c.item("minecraft:bucket")));
                    t.append(render::text(text).narrate(said));
                }
                _ => {
                    let overlay = ui::fluid(Fluid { id: fluid, amount, components: v.get("components").cloned() });
                    let ratio = (amount as f64 / capacity as f64) as f32;
                    let style = ProgressStyle { can_decrease: true, ..ProgressStyle::default() };
                    bar(t, Part::overlay(ratio, overlay), text, style, Some(said));
                }
            }
        }
        if let Some(more) = g.extra.and_then(|e| e.get("+")).and_then(int).filter(|v| *v > 0) {
            t.add_text(tr("jade.fluid.more_tanks", [lit(more.to_string())]));
        }
    });
}

fn bar(t: &mut Tooltip, part: Part, text: Text, style: ProgressStyle, said: Option<Text>) {
    let Some(box_style) = theme().map(|t| t.nested_box_style.clone()) else { return };
    let width = cx::text_width(&text);
    let n = ui::progress(ProgressView { parts: vec![part], style, box_style, text: Some(text) }, Some(width));
    t.add(match said {
        Some(s) => n.narrate(s),
        None => n,
    });
}

/// `JadeUI.horizontalTiledSprite(GUI_TEXTURED, energy_progress, 16, 16)`.
fn energy_overlay() -> Node {
    let kind = ui::Kind::Sprite {
        sprite: id("jade:energy_progress"),
        tiled: Some(Orientation::Horizontal),
        ow: 16,
        oh: 16,
        color: u32::MAX,
        floating: None,
    };
    ui::node(16, 16, None, kind)
}

/// No block or entity of the game has an energy storage; the format is ready for
/// a server that sends one.
fn energy_storage(c: &Ctx<'_>, t: &mut Tooltip) {
    if !c.a.details && c.on("minecraft:energy_storage.detailed") {
        return;
    }
    let list = groups(c, "minecraft:energy_storage");
    let boxed = renders_group(&list);
    let style = c.mode("minecraft:energy_storage.style");
    each(t, &list, boxed, |t, g| {
        if boxed {
            header(t, g);
        }
        let unit = g.extra.and_then(|e| e.get("Unit")).and_then(tag_str).unwrap_or_else(|| "E".into());
        for v in g.views {
            let n = |k: &str| v.get(k).and_then(int).unwrap_or(0) as f64;
            if n("capacity") <= 0.0 {
                continue;
            }
            let mut now = human_number(n("current"), &unit, false, true);
            let max = human_number(n("capacity"), &unit, false, true);
            if style == "PROGRESS_BAR" {
                now.insert_str(0, "\u{a7}f");
            }
            let text = tr("jade.fe", [lit(now), lit(max)]);
            match style.as_str() {
                "PLAIN_TEXT" => t.add_text(tr("jade.energy.text", [text])),
                "ICON" => {
                    t.add(ui::sprite(id("jade:energy"), 10, 10).size(10, 9).offset(0, -1));
                    t.append_text(text);
                }
                _ => {
                    let ratio = (n("current") as f32 / n("capacity") as f32).clamp(0.0, 1.0);
                    bar(t, Part::overlay(ratio, energy_overlay()), text, ProgressStyle::default(), None);
                }
            }
        }
    });
}

/// No provider of Jade's own sends progress groups; the parts are fractions.
fn progress(c: &Ctx<'_>, t: &mut Tooltip) {
    let list = groups(c, "minecraft:progress");
    let boxed = renders_group(&list);
    each(t, &list, boxed, |t, g| {
        if boxed {
            header(t, g);
        }
        for v in g.views {
            let Some(Tag::List(parts)) = v.get("parts") else { continue };
            let parts = parts.iter().filter_map(crate::vanilla::float).map(Part::of).collect();
            let Some(box_style) = theme().map(|t| t.nested_box_style.clone()) else { return };
            t.add(ui::progress(ProgressView { parts, style: ProgressStyle::default(), box_style, text: None }, None));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_are_simplified() {
        assert_eq!(fraction(27000, 81000), "¹\u{2044}₃");
        assert_eq!(gcd(27000, BUCKET), 27000);
    }
}
