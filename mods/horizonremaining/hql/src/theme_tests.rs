use super::*;
use crate::storage::Store;
use crate::theme::{self, Slot};

/// A menu as the game and HQL draw it in turn; `F` are boxes, `T` texts.
pub fn painted(menu: Option<&str>, title: Option<&str>, rows: usize) -> (String, [f32; 4], Vec<Slot>) {
    let p = Player::new(640.0, 360.0, if menu.is_some() { 114.0 + rows as f32 * 18.0 } else { 166.0 });
    let rect = p.window;
    let panel = theme::panel(menu, title).expect("a panel that is known");
    let mut slots = Vec::new();
    let mut slot = |x: f32, y: f32, filler| slots.push(Slot { at: [rect[0] + x, rect[1] + y], filler });
    if menu.is_some() {
        for i in 0..rows * 9 {
            let edge = i < 9 || i >= (rows - 1) * 9 || i % 9 == 0 || i % 9 == 8;
            slot(8.0 + (i % 9) as f32 * 18.0, 18.0 + (i / 9) as f32 * 18.0, edge);
        }
    } else {
        (0..4).for_each(|i| slot(8.0, 8.0 + i as f32 * 18.0, false));
        (0..4).for_each(|i| slot(98.0 + (i % 2) as f32 * 18.0, 18.0 + (i / 2) as f32 * 18.0, false));
        slot(154.0, 28.0, false);
        slot(77.0, 62.0, false);
    }
    for i in 0..36 {
        let gap = if i < 27 { 0.0 } else { 4.0 };
        slot(8.0 + (i % 9) as f32 * 18.0, rect[3] - 82.0 + (i / 9) as f32 * 18.0 + gap, false);
    }
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
    draw.fill(rect, 0xFFC6_C6C6);
    theme::draw(&mut draw, panel, rect, &slots);
    // The game's titles and items.
    let at = if menu.is_some() { [8.0, 6.0] } else { [97.0, 6.0] };
    draw.text(title.unwrap_or("Fabrication"), [rect[0] + at[0], rect[1] + at[1]], 0xFF40_4040, false);
    if menu.is_some() {
        draw.text("Inventaire", [rect[0] + 8.0, rect[1] + rect[3] - 94.0], 0xFF40_4040, false);
    }
    for slot in slots.iter().filter(|s| s.filler) {
        draw.fill([slot.at[0], slot.at[1], 16.0, 16.0], 0xFF00_0000);
    }
    theme::finish(&mut draw, &p.world, panel, rect, title.map(Text::literal).as_ref(), &slots);
    (draw.log, rect, slots)
}
/// The colour the pixel at `x`, `y` ends up with.
fn pixel(log: &str, x: f32, y: f32) -> Option<u32> {
    log.lines().rev().filter_map(|l| l.strip_prefix("F\t")).find_map(|l| {
        let n: Vec<&str> = l.split('\t').collect();
        let [bx, by, w, h] = std::array::from_fn(|i| n[i].parse::<f32>().unwrap());
        inside([bx, by, w, h], [x, y]).then(|| u32::from_str_radix(n[4], 16).unwrap())
    })
}

#[test]
fn containers_take_the_colours_of_the_mod() {
    for (menu, title, rows) in [(Some("minecraft:generic_9x6"), Some("SkyBlock Menu"), 6), (Some("minecraft:generic_9x3"), Some("Chest"), 3), (None, None, 0)] {
        let (log, rect, slots) = painted(menu, title, rows);
        // Nothing of the game's grey is left, on any pixel.
        for y in 0..rect[3] as i32 {
            for x in 0..rect[2] as i32 {
                let colour = pixel(&log, rect[0] + x as f32 + 0.5, rect[1] + y as f32 + 0.5).unwrap();
                assert!(![0xFFC6_C6C6, 0xFF00_0000].contains(&colour), "{menu:?} at {x} {y}: {colour:08X}");
            }
        }
        for slot in &slots {
            let is = pixel(&log, slot.at[0] + 8.5, slot.at[1] + 8.5).unwrap();
            assert_eq!(is, if slot.filler { crate::paint::FLOOR } else { crate::paint::WELL });
            // A pane that fills leaves the frames of its neighbours whole.
            if !slot.filler {
                assert_eq!(pixel(&log, slot.at[0] - 0.5, slot.at[1] + 8.5), Some(crate::paint::EDGE));
                assert_eq!(pixel(&log, slot.at[0] + 16.5, slot.at[1] + 8.5), Some(crate::paint::EDGE));
            }
        }
        // The titles are written again, in a light colour, over a box that hides the game's.
        let said = title.unwrap_or("Fabrication");
        let texts: Vec<_> = log.lines().filter(|l| l.starts_with("T\t") && l.ends_with(said)).collect();
        assert!(texts.len() == 2 && texts[0].contains("FF404040") && texts[1].contains(&format!("{:08X}", crate::paint::PEACH)), "{texts:?}");
        assert_eq!(texts[0].split('\t').take(3).collect::<Vec<_>>(), texts[1].split('\t').take(3).collect::<Vec<_>>());
        let between = &log[log.find(texts[0]).unwrap()..log.find(texts[1]).unwrap()];
        assert!(between.contains(&format!("{:08X}", crate::paint::FLOOR)));
    }
}

#[test]
fn what_is_not_known_is_left_alone() {
    for menu in ["minecraft:generic_9x1", "minecraft:hopper", "minecraft:furnace", "minecraft:anvil", "minecraft:crafting"] {
        assert!(theme::panel(Some(menu), Some("Title")).is_some(), "{menu}");
    }
    for menu in ["minecraft:merchant", "minecraft:beacon", "minecraft:loom", "mod:machine"] {
        assert!(theme::panel(Some(menu), Some("Title")).is_none(), "{menu}");
    }
    // A picture drawn by a pack's font is the panel itself.
    assert!(theme::panel(Some("minecraft:generic_9x6"), Some("\u{E012}Bazaar")).is_none());
    assert!(theme::panel(None, Some("Large Chest")).is_none());
}

#[test]
fn only_nameless_black_panes_fill() {
    assert!(theme::filler("minecraft:black_stained_glass_pane", Some(" ")));
    assert!(theme::filler("minecraft:black_stained_glass_pane", Some("")));
    assert!(!theme::filler("minecraft:black_stained_glass_pane", Some("Locked")));
    assert!(!theme::filler("minecraft:black_stained_glass_pane", None));
    assert!(!theme::filler("minecraft:lime_stained_glass_pane", Some(" ")));
}

#[test]
fn without_the_colours_the_controls_are_grey() {
    let coloured = |log: &str| {
        log.lines().filter(|l| l.starts_with("F\t") || l.starts_with("T\t")).any(|l| {
            let at = if l.starts_with('F') { 5 } else { 3 };
            let argb = u32::from_str_radix(l.split('\t').nth(at).unwrap(), 16).unwrap();
            let [_, red, green, blue] = argb.to_be_bytes();
            red != green || green != blue
        })
    };
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.world.keep("buttons.json", &buttons::shared(&buttons::presets()[0]));
    assert!(coloured(&p.look()));
    p.options.colours = false;
    p.mouse = [0.0, 0.0];
    let log = p.look();
    assert!(!p.ui.buttons.shown.is_empty() && !coloured(&log), "{log}");
    // Pointed at, chosen and typed in too.
    for control in [Action::Search, Action::Settings, Action::Filter(2), Action::Page(1), Action::Tile(0)] {
        p.point(|a| a == control);
        assert!(!coloured(&p.look()), "{control:?}");
    }
    p.search("terminator");
    assert!(!coloured(&p.look()));
    // The storage too.
    let mut s = storage_tests::stocked(640.0, 360.0);
    s.ui.storage.enter_menu(&s.world, crate::storage::Shown::Page(0), 54);
    assert!(coloured(&s.look()));
    s.options.colours = false;
    for store in [Store::Page(1), Store::Page(2), Store::Search, Store::Plain, Store::Bar] {
        s.point(|a| a == Action::Store(store));
        let log = s.look();
        assert!(!coloured(&log), "{store:?}");
        assert!(log.contains("\tFF404040\tStockage"));
    }
    // The mod's own windows too, and what the other themes do to them.
    p.point(|a| a == Action::Settings);
    p.click(0);
    assert!(coloured(&p.look()));
    crate::paint::set_theme(crate::paint::Theme::Vanilla);
    let log = p.look();
    crate::paint::set_theme(crate::paint::Theme::Own);
    // But for the switches: green is on and red is off, whatever the theme.
    let log: Vec<_> = log.lines().filter(|l| !["FF1F6B2A", "FF45C95A", "FF6E1620", "FFD03440"].iter().any(|c| l.contains(c))).collect();
    let log = log.join("\n");
    assert!(!coloured(&log), "{log}");
}

#[test]
fn a_theme_turns_every_colour_of_the_mod() {
    use crate::paint::{self, Theme, from_hsl, hsl, ink, set_theme};
    for colour in [paint::ORANGE, 0xFF4A_86F0, 0xFF4C_C35A, 0xFF80_8080, 0xFF00_0000] {
        assert!([16, 8, 0].iter().all(|at| (from_hsl(hsl(colour)) >> at & 0xFF).abs_diff(colour >> at & 0xFF) <= 1), "{colour:X}");
    }
    let blue = 0xFF4A_86F0;
    set_theme(Theme::Of(blue));
    let (accent, edge, shade) = (ink(paint::ORANGE), ink(paint::EDGE), ink(paint::SHADE));
    let kept = [ink(paint::WHITE), ink(paint::GOLD), ink(paint::RED), ink(0xFF55_FF55)];
    set_theme(Theme::Own);
    assert_eq!(accent, blue);
    assert!((hsl(edge)[0] - hsl(blue)[0]).abs() < 0.02 && (hsl(edge)[2] - hsl(paint::EDGE)[2]).abs() < 0.01);
    assert_eq!(shade >> 24, 0xB0, "what shows through stays");
    assert_eq!(kept, [paint::WHITE, paint::GOLD, paint::RED, 0xFF55_FF55]);
    assert_eq!(ink(paint::EDGE), paint::EDGE);
}

#[test]
fn the_games_recipe_button_goes_but_not_while_its_book_is_open() {
    let rect = [232.0, 97.0, 176.0, 166.0];
    let button = theme::book_button(rect, &[[410.0, 97.0, 120.0, 32.0]]).unwrap();
    assert_eq!(button, [336.0, 158.0, 20.0, 18.0]);
    assert_eq!(theme::book_button(rect, &[[158.0, 97.0, 147.0, 166.0]]), None, "only it closes the book");
    for (painted, colour) in [(true, "FF2A1710"), (false, "FFC6C6C6")] {
        let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: String::new() };
        theme::hide_button(&mut draw, button, painted, None);
        assert_eq!(draw.log, format!("F\t336\t158\t20\t18\t{colour}\n"));
    }
}
