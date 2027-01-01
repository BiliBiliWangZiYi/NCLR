//! The shapes a program puts in its window: plates, slots, gauges, the face and what it says.

use super::*;

/// A shape a program put under its text, by its kind: `PLATES` in lua/mainframe/ui.lua.
pub(super) fn plate(draw: &mut dyn DrawContext, kind: i32, r: [f32; 4]) {
    let [x, y, w, h] = r;
    if kind == 10 {
        // A bar of a graph.
        draw.fill(r, COPPER[1]);
        return;
    }
    if kind == 12 || kind == 13 {
        // A wave under a mistake, or under what may be one.
        let colour = if kind == 12 { 0xFFE0_5A4C } else { 0xFFF2_C85C };
        for i in 0..(w / 2.0) as i32 {
            draw.fill([x + i as f32 * 2.0, y + (i % 2) as f32, 2.0, 1.0], colour);
        }
        return;
    }
    if w < 4.0 || h < 2.0 {
        return;
    }
    let pressed = |[face, light, dark]: Tone| [face, dark, light];
    match kind {
        // A window's frame, its shadow and its title.
        1 => {
            draw.fill([x + 2.0, y + 2.0, w, h], 0x5000_0000);
            panel(draw, r, SLATE);
        }
        2 => {
            panel(draw, r, COPPER);
            draw.fill([x + 3.0, y + 6.0, 2.0, 2.0], COPPER[2]);
        }
        // The close button: copper, with its cross.
        3 => {
            panel(draw, r, COPPER);
            glyph(draw, 0, r, false);
        }
        // Buttons: the one Enter presses, the others, and either held down.
        4 => panel(draw, r, COPPER),
        5 => panel(draw, r, OXIDE),
        6 => panel(draw, r, pressed(COPPER)),
        7 => panel(draw, r, pressed(OXIDE)),
        // A hollow to write in.
        8 => {
            panel(draw, r, pressed(SLATE));
            draw.fill([x + 2.0, y + 2.0, w - 4.0, h - 4.0], INK);
        }
        // A groove across a menu.
        9 => {
            draw.fill([x, y, w, 1.0], SLATE[2]);
            draw.fill([x, y + 1.0, w, 1.0], SLATE[1]);
        }
        // A button that can't be used now.
        11 => panel(draw, r, SLATE_LIT),
        _ => {}
    }
}

/// The parts of a turtle's controls: which one is at a point, from its corner. Lua's are the same, in cells (`PADS` in
/// lua/mainframe/network.lua). 0 is none; then forward, right, back, left and the middle. The lift has up and down.
pub(super) fn part(kind: i32, [x, y]: [f32; 2], [w, h]: [f32; 2]) -> i32 {
    let third = |v: f32, size: f32, middle: f32| i32::from(v >= (size - middle) / 2.0) + i32::from(v >= (size + middle) / 2.0);
    if kind == 15 {
        return if y < h / 2.0 - 4.5 { 1 } else if y >= h / 2.0 + 4.5 { 2 } else { 0 };
    }
    match (third(x, w, 30.0), third(y, h, 27.0)) {
        (1, 0) => 1,
        (2, 1) => 2,
        (1, 2) => 3,
        (0, 1) => 4,
        (1, 1) => 5,
        _ => 0,
    }
}

/// The shapes that show or take something: the controls and gauges of Network.
pub(super) fn gauge(draw: &mut dyn DrawContext, p: &Plate, r: [f32; 4], mouse: Option<[f32; 2]>) {
    let [x, y, w, h] = r;
    let whole = |draw: &mut dyn DrawContext, name: &str, [sw, sh]: [f32; 2]| {
        let at = [(x + (w - sw) / 2.0).floor(), (y + (h - sh) / 2.0).floor(), sw, sh];
        draw.sprite(&format!("mainframe:{name}"), [0.0, 0.0, sw, sh], at, None);
    };
    match p.kind.0 {
        // The cross that drives a turtle, and the one that lifts it.
        14 | 15 => {
            let (name, size) = if p.kind.0 == 14 { ("pad", [78.0, 78.0]) } else { ("lift", [30.0, 78.0]) };
            let held = p.value.0;
            let over = mouse.map_or(0, |m| part(p.kind.0, m, [w, h]));
            let state = if held > 0 { format!("_down_{held}") } else if over > 0 { format!("_lit_{over}") } else { String::new() };
            whole(draw, &format!("{name}{state}"), size);
        }
        // A round button with a picture.
        16 => {
            let state = if p.value.0 == 2 { "_on" } else if p.value.0 > 0 { "_down" } else if mouse.is_some() { "_lit" } else { "" };
            whole(draw, &format!("{}{state}", p.name), [24.0, 26.0]);
        }
        17 | 18 => tank(draw, p, r),
        19 | 20 | BAG | CHIP | ANCHOR => socket(draw, p, r, mouse),
        BALLOON => balloon(draw, p, r),
        STATION => station(draw, p, r),
        // A picture of 16 by 16.
        21 => icon(draw, &p.name, [x, y]),
        25 => swatch(draw, p, r),
        FACE => face(draw, r, p.value.0),
        _ => {}
    }
}

/// A tank, standing or lying: how full, of 1000.
fn tank(draw: &mut dyn DrawContext, p: &Plate, r: [f32; 4]) {
    let [x, y, w, h] = r;
    panel(draw, r, [SLATE[0], SLATE[2], SLATE[1]]);
    let [ix, iy, iw, ih] = [x + 2.0, y + 2.0, w - 4.0, h - 4.0];
    draw.fill([ix, iy, iw, ih], INK);
    let level = (p.value.0 as f32 / 1000.0).clamp(0.0, 1.0);
    let low = p.name == "low";
    let [light, dark] = if low { [0xFFE0_5A4C, 0xFF8E_2A20] } else if level < 0.35 { [0xFFF2_C85C, 0xFFA8_7A20] } else { [0xFF7C_BBAA, 0xFF3E_6F63] };
    if p.kind.0 == 17 {
        let full = (ih * level).round();
        draw.fill_gradient([ix, iy + ih - full, iw, full], light, dark);
        if full >= 1.0 {
            draw.fill([ix, iy + ih - full, iw, 1.0], CREAM_FAINT);
        }
        for n in 1..4 {
            draw.fill([ix, (iy + ih * n as f32 / 4.0).floor(), if n == 2 { 7.0 } else { 4.0 }, 1.0], CREAM_FAINT);
        }
        draw.fill([ix + iw - 4.0, iy + 1.0, 2.0, ih - 2.0], 0x30FF_FFFF);
    } else {
        draw.fill_gradient([ix, iy, (iw * level).round(), ih], light, dark);
        for n in 1..4 {
            draw.fill([(ix + iw * n as f32 / 4.0).floor(), iy + ih - 2.0, 1.0, 2.0], CREAM_FAINT);
        }
    }
    if low && beat(1000) < 0.5 {
        outline(draw, r, 0xFFE0_5A4C);
    }
    if p.kind.0 == 17 {
        draw.sprite("mainframe:glyph_fuel", [0.0, 0.0, 9.0, 9.0], [(x + (w - 9.0) / 2.0).floor(), y + h - 13.0, 9.0, 9.0], None);
    }
}

/// A place for an item, and the one that's in use.
fn socket(draw: &mut dyn DrawContext, p: &Plate, r: [f32; 4], mouse: Option<[f32; 2]>) {
    let [x, y, w, h] = r;
    panel(draw, r, [INK, SLATE[2], SLATE[1]]);
    if p.kind.0 == 20 {
        outline(draw, r, COPPER_LIT[1]);
        outline(draw, [x + 1.0, y + 1.0, w - 2.0, h - 2.0], COPPER[0]);
    }
    if p.kind.0 == CHIP && p.name.is_empty() {
        // Where a processor goes: its legs and its core.
        for n in 0..3 {
            let at = 5.0 + 3.0 * n as f32;
            for [lx, ly] in [[at, 3.0], [at, h - 4.0], [3.0, at], [w - 4.0, at]] {
                draw.fill([x + lx, y + ly, 1.0, 1.0], SLATE[1]);
            }
        }
        outline(draw, [x + 4.0, y + 4.0, w - 8.0, h - 8.0], SLATE[1]);
        draw.fill([x + 7.0, y + 7.0, w - 14.0, h - 14.0], SLATE[0]);
    }
    if p.kind.0 == ANCHOR && p.name.is_empty() {
        // A pearl between its corners.
        for [cx, cy] in [[4.0, 4.0], [w - 7.0, 4.0], [4.0, h - 7.0], [w - 7.0, h - 7.0]] {
            draw.fill([x + cx, y + cy, 3.0, 3.0], SLATE[0]);
        }
        draw.fill([x + 6.0, y + 7.0, w - 12.0, h - 14.0], SLATE[1]);
        draw.fill([x + 7.0, y + 6.0, w - 14.0, h - 12.0], SLATE[1]);
    }
    if mouse.is_some() {
        draw.fill([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 0x30FF_FFFF);
    }
}

/// What a turtle says: paper, with a tail up to its face, `value` pixels from the left.
fn balloon(draw: &mut dyn DrawContext, p: &Plate, r: [f32; 4]) {
    let [x, y, w, h] = r;
    let inner = |draw: &mut dyn DrawContext, grow: f32, colour: u32| {
        draw.fill([x + 1.0 - grow, y + 2.0 - grow, w - 2.0 + 2.0 * grow, h - 4.0 + 2.0 * grow], colour);
        draw.fill([x + 2.0 - grow, y + 1.0 - grow, w - 4.0 + 2.0 * grow, h - 2.0 + 2.0 * grow], colour);
    };
    draw.fill([x + 3.0, y + h, w - 3.0, 1.0], 0x5000_0000);
    inner(draw, 1.0, INK);
    inner(draw, 0.0, PAPER);
    draw.fill([x + 2.0, y + h - 2.0, w - 4.0, 1.0], PAPER_DARK);
    let tail = x + p.value.0 as f32;
    for (grow, colour) in [(1.0, INK), (0.0, PAPER)] {
        for n in 0..6 {
            let n = n as f32;
            draw.fill([tail - n - grow, y - 5.0 + n - grow, 2.0 * n + 1.0 + 2.0 * grow, 1.0], colour);
        }
    }
}

/// A GPS station: a computer and one above, one behind and one beside it. Two bits of `value` for each:
/// nothing there, something, ready, a base. Then which one this computer is, from 1.
fn station(draw: &mut dyn DrawContext, p: &Plate, r: [f32; 4]) {
    let [x, y, _, h] = r;
    let [cx, cy] = [(x + 82.0).floor(), (y + h / 2.0 + 7.0).floor()];
    let state = |n: i32| p.value.0 >> (2 * n) & 3;
    let mut here = None;
    for (n, dx, dy, name, left) in [(2, 30.0, -15.0, "behind", false), (0, 0.0, 0.0, "base", true), (1, 0.0, -30.0, "above", true), (3, 30.0, 15.0, "beside", false)] {
        let (sx, sy, state) = (cx + dx, cy + dy, state(n));
        draw.sprite(&format!("mainframe:cube_{state}"), [0.0, 0.0, 34.0, 34.0], [sx - 17.0, sy - 17.0, 34.0, 34.0], None);
        if state == 3 && beat(1200) < 0.5 {
            draw.fill([sx - 2.0, sy - 9.0, 4.0, 2.0], 0xFFFF_F0B0);
        }
        let at = if left { sx - 21.0 - draw.text_width(name) } else { sx + 21.0 };
        draw.text(name, [at, sy - 4.0], if state >= 2 { TEXT } else { FADED }, true);
        if p.value.0 >> 8 == n + 1 {
            here = Some([sx - 19.0, sy - 19.0, 38.0, 38.0]);
        }
    }
    // Over all of them.
    if let Some(at) = here {
        draw.sprite("mainframe:cube_here", [0.0, 0.0, 38.0, 38.0], at, None);
    }
}

/// A colour of Paint's: 16 is none, and with 100 more it's the one in use.
fn swatch(draw: &mut dyn DrawContext, p: &Plate, r: [f32; 4]) {
    let [x, y, w, h] = r;
    draw.fill(r, INK);
    let [ix, iy, iw, ih] = [x + 1.0, y + 1.0, w - 2.0, h - 2.0];
    match PICTURE.get((p.value.0 % 100) as usize) {
        Some(colour) => draw.fill([ix, iy, iw, ih], *colour),
        None => {
            draw.fill([ix, iy, iw, ih], CLEAR[1]);
            draw.fill([ix, iy, iw / 2.0, ih], CLEAR[0]);
        }
    }
    if p.value.0 >= 100 {
        outline(draw, r, TEXT);
    }
}

pub(super) fn mark(host: &dyn ClientHost, draw: &mut dyn DrawContext, p: &Plate, [x, y, w, h]: [f32; 4]) {
    if p.value.0 / 10 == 1 {
        // A shadow of what goes there.
        if let Some(key) = Identifier::parse(&p.name).ok().and_then(|id| host.item_key(&id)) {
            draw.item(key, [x + (w - 16.0) / 2.0, y + (h - 16.0) / 2.0], 16.0);
        }
        draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xA04C_555B);
    }
    let picture = if p.value.0 % 10 == 1 { "mainframe:mark_fuel" } else { "mainframe:mark_keep" };
    draw.sprite(picture, [0.0, 0.0, 7.0, 7.0], [x, y, 7.0, 7.0], None);
}

/// What a shape is or does, said beside the pointer.
pub(super) fn hint(host: &dyn ClientHost, p: &Plate, bag: &[Option<ItemStack>]) -> String {
    let said = match (p.kind.0, p.name.as_str()) {
        (MARK, item) => {
            let name = item.rsplit(':').next().unwrap_or(item).replace('_', " ");
            return match (p.value.0 / 10, p.value.0 % 10) {
                (0, 1) => format!("My fuel: {name}"),
                (0, _) => format!("I keep my {name}"),
                (_, 1) => format!("This slot is for my fuel, {name}"),
                _ => format!("This slot is for {name}"),
            };
        }
        (BAG, _) => return bag.get(p.value.0 as usize).and_then(Option::as_ref).map(|s| host.hover_name(s)).unwrap_or_default(),
        (19 | 20 | CHIP | ANCHOR, "") => match p.place.0 {
            17 | 18 => "Tool or modem",
            19 => "Processor",
            20 => "Chunk anchor, to work far away",
            _ => "",
        },
        (19 | 20 | CHIP | ANCHOR, item) => {
            let name = item.rsplit(':').next().unwrap_or(item).replace('_', " ");
            return name.split(' ').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ");
        }
        (16, name) => match name {
            "dig_up" => "Dig above",
            "dig_down" => "Dig below",
            "refuel" => "Refuel",
            "round_home" => "Come home",
            "round_set_home" => "This is home",
            "round_call" => "Come to me",
            "round_follow" => "Follow me",
            "round_record" => "Record what I do",
            "round_terminal" => "Terminal",
            "round_folder" => "Its files",
            "round_disk" => "Disk",
            "round_bag" => "Your items",
            "round_back" => "Back",
            "round_play" => "Try it",
            "round_stop" => "Stop",
            "round_save" => "Keep it",
            "round_code" => "Write it in Lua",
            "round_go_to" => "Go to a point",
            "round_mine" => "Mine ahead",
            "round_build" => "Build a drawing",
            "round_take" => "Take from a chest",
            "round_chest" => "Look in the chest",
            "round_any" => "Anything",
            "round_fuel" => "Its fuel",
            "round_refuel" => "Refuel",
            "round_unload" => "Leave items in a chest",
            "round_wait" => "Wait",
            "round_again" => "Do it all again",
            _ => "",
        },
        _ => "",
    };
    said.to_string()
}

/// Draw it over everything, inside the screen.
pub(super) fn say(draw: &mut dyn DrawContext, text: &str, mouse: [f32; 2], screen: [f32; 2]) {
    let wide = draw.text_width(text) + 8.0;
    let x = (mouse[0] + 9.0).min(screen[0] - wide - 2.0).max(2.0);
    let y = if mouse[1] > 18.0 { mouse[1] - 16.0 } else { mouse[1] + 12.0 };
    panel(draw, [x, y, wide, 14.0], [INK, SLATE[2], SLATE[1]]);
    draw.text(text, [x + 4.0, y + 3.0], TEXT, true);
}

/// A turtle's face, on its screen: 0 asleep, 1 awake, 2 working, 3 out of fuel, 4 asking something.
pub(super) fn face(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], mood: i32) {
    panel(draw, [x + 1.0, y, w - 2.0, h], if mood == 0 { SLATE } else { OXIDE });
    let [sx, sy, sw, sh] = [x + 4.0, y + 4.0, w - 8.0, h - 8.0];
    draw.fill([sx, sy, sw, sh], INK);
    let [cx, cy] = [(sx + sw / 2.0).floor(), sy + 4.0];
    let light = match mood { 0 => 0xFF4C_555B, 2 => 0xFFF2_C85C, 3 => 0xFFE0_5A4C, 4 => 0xFF99_B2F2, _ => 0xFF9C_E8B4 };
    let (t, blink) = (beat(6000), beat(3700) > 0.95);
    // It looks around while it waits, and from side to side at work.
    let look = match mood { 1 if t > 0.7 => 2.0, 1 if t > 0.45 => -2.0, 2 => if beat(900) < 0.5 { -2.0 } else { 2.0 }, _ => 0.0 };
    let (tall, down) = match mood { 0 => (1.0, 3.0), _ if blink => (1.0, 3.0), 2 => (4.0, 1.0), 3 => (3.0, 3.0), _ => (6.0, 0.0) };
    for side in [-7.0, 3.0] {
        draw.fill([cx + side + look, cy + down, 4.0, tall], light);
    }
    match mood {
        0 => draw.text("z", [cx + 6.0, sy + if beat(2000) < 0.5 { 0.0 } else { 1.0 }], light, false),
        // A smile, a straight mouth, a sad one and an open one.
        1 => {
            draw.fill([cx - 3.0, cy + 9.0, 6.0, 1.0], light);
            draw.fill([cx - 4.0, cy + 8.0, 1.0, 1.0], light);
            draw.fill([cx + 3.0, cy + 8.0, 1.0, 1.0], light);
        }
        3 => {
            draw.fill([cx - 3.0, cy + 8.0, 6.0, 1.0], light);
            draw.fill([cx - 4.0, cy + 9.0, 1.0, 1.0], light);
            draw.fill([cx + 3.0, cy + 9.0, 1.0, 1.0], light);
        }
        4 => draw.fill([cx - 1.0, cy + 8.0, 2.0, 2.0], light),
        _ => draw.fill([cx - 3.0, cy + 8.0, 6.0, 1.0], light),
    }
}

/// What is in a place, or `one` of it.
pub(super) fn item(host: &dyn ClientHost, draw: &mut dyn DrawContext, p: &Plate, at: [f32; 2], bag: &[Option<ItemStack>], one: bool) {
    let (drawn, count) = if p.kind.0 == BAG {
        let Some(stack) = bag.get(p.value.0 as usize).and_then(Option::as_ref) else { return };
        (draw.item_stack(stack, at, 16.0), stack.count())
    } else {
        if p.name.is_empty() {
            return;
        }
        let key = Identifier::parse(&p.name).ok().and_then(|id| host.item_key(&id));
        (key.is_some_and(|key| draw.item(key, at, 16.0)), p.value.0.max(1) as u32)
    };
    if !drawn {
        draw.text("?", [at[0] + 5.0, at[1] + 4.0], TEXT, true);
    }
    if count > 1 && !one {
        let text = count.to_string();
        let wide = draw.text_width(&text);
        draw.text(&text, [at[0] + 17.0 - wide, at[1] + 9.0], TEXT, true);
    }
}

/// The player's inventory by its own numbers, from the menu that's always there.
pub(super) fn bag(host: &dyn ClientHost) -> Option<Vec<Option<ItemStack>>> {
    let menu = host.local_player()?.container_menu(host)?;
    let mut bag = vec![None; 36];
    for slot in 0..menu.slot_count(host)? {
        if let Some(MenuSlotBacking::Player(n)) = menu.slot_backing(host, slot)
            && let Some(place) = bag.get_mut(n)
        {
            *place = menu.slot(host, slot).flatten();
        }
    }
    Some(bag)
}
