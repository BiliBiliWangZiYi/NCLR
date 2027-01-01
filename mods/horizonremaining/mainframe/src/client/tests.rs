use super::*;

fn desk() -> Ui {
    let window = |id, x, y| WindowInfo { id: VarInt(id), x: VarInt(x), y: VarInt(y), width: VarInt(20), height: VarInt(5), ..WindowInfo::default() };
    let layout = Layout { focus: VarInt(2), windows: vec![window(1, 60, 10), window(2, 100, 20)], apps: vec![Default::default()], ..Layout::default() };
    Ui { computer: Some(1), layout: Some(layout), size: [427.0, 240.0], ..Ui::default() }
}
fn did(ui: &mut Ui) -> Vec<(&'static str, i32, [i32; 3])> {
    ui.acts.drain(..).map(|a| (KINDS[a.kind.0 as usize], a.window.0, [a.a.0, a.b.0, a.c.0])).collect()
}

#[test]
fn the_top_window_is_hit_first() {
    let ui = desk();
    assert_eq!(ui.hit([103.0, 34.0]), Hit::Cell(2, [1, 1]));
    assert_eq!(ui.hit([62.0, 12.0]), Hit::Title(1));
    assert_eq!(ui.hit([225.0, 81.0]), Hit::Corner(2));
    assert_eq!(ui.hit([10.0, 10.0]), Hit::App(0));
    assert_eq!(ui.hit([400.0, 100.0]), Hit::Desk);
}

#[test]
fn a_window_moves_here_first_and_is_told_once() {
    let mut ui = desk();
    ui.down([64.0, 14.0], 0);
    ui.drag([84.0, 34.0], 0);
    ui.drag([74.0, 24.0], 0);
    ui.up([74.0, 24.0], 0);
    assert_eq!(did(&mut ui), [("focus", 1, [0; 3]), ("move", 1, [70, 20, 0])]);
    assert_eq!(ui.layout.as_ref().unwrap().windows[1].id.0, 1);
    // It can't be lost off the screen.
    ui.down([74.0, 24.0], 0);
    ui.drag([-900.0, 900.0], 0);
    ui.up([-900.0, 900.0], 0);
    assert_eq!(did(&mut ui), [("move", 1, [48 - 126, 240 - 24 - 14, 0])]);
}

#[test]
fn a_window_that_opens_too_big_is_fitted() {
    let mut ui = desk();
    let mut layout = ui.layout.clone().unwrap();
    layout.windows.push(WindowInfo { id: VarInt(3), x: VarInt(76), y: VarInt(4), width: VarInt(76), height: VarInt(24), ..WindowInfo::default() });
    let update = Update { computer: VarInt(1), layout: Some(layout), ..Update::default() };
    ui.receive(update.clone());
    assert_eq!(did(&mut ui), [("size", 3, [70, 22, 0]), ("move", 3, [1, 1, 0])]);
    ui.receive(update);
    assert_eq!(did(&mut ui), [], "only when it opens");
}

#[test]
fn items_are_dragged_from_place_to_place() {
    let mut ui = desk();
    let plate = |place, x, name: &str| Plate { kind: VarInt(19), x: VarInt(x), width: VarInt(18), height: VarInt(18), place: VarInt(place), of: VarInt(7), name: name.into(), ..Plate::default() };
    let frame = Plate { kind: VarInt(1), x: VarInt(36), width: VarInt(18), height: VarInt(18), ..Plate::default() };
    let all = vec![plate(1, 0, "minecraft:coal"), plate(2, 18, ""), plate(3, 36, "minecraft:dirt"), frame];
    ui.views.insert(2, View { plates: all, ..View::default() });
    let at = |x: f32| [103.0 + x, 34.0 + 5.0];
    let go = |ui: &mut Ui, from, to, button| {
        ui.down(at(from), button);
        ui.up(at(to), button);
        did(ui)
    };
    assert_eq!(go(&mut ui, 5.0, 25.0, 0), [("item", 7, [1, 2, 0])]);
    assert_eq!(go(&mut ui, 5.0, 25.0, 1), [("item", 7, [1, 2, 1])], "the right button takes one");
    assert_eq!(go(&mut ui, 5.0, 9.0, 0), [("mouse_click", 2, [1, 1, 1]), ("mouse_up", 2, [1, 1, 1])], "let go where it was: a click");
    assert_eq!(ui.dragged(), Some((2, 1)), "and it's in the hand");
    assert_eq!(go(&mut ui, 25.0, 25.0, 1), [("item", 7, [1, 2, 1])], "one of it there");
    assert_eq!(go(&mut ui, 25.0, 25.0, 0), [("item", 7, [1, 2, 0])], "and the rest");
    assert_eq!(ui.dragged(), None);
    go(&mut ui, 5.0, 5.0, 0);
    assert_eq!(go(&mut ui, 5.0, 5.0, 0), [], "back where it was");
    assert_eq!(ui.dragged(), None);
    go(&mut ui, 5.0, 5.0, 0);
    assert_eq!(go(&mut ui, 80.0, 80.0, 0)[0].0, "mouse_click", "elsewhere it's a click like any other");
    assert_eq!(ui.dragged(), None);
    assert_eq!(go(&mut ui, 5.0, 5.0, 1)[0], ("mouse_click", 2, [2, 1, 1]), "the right button is for its menu");
    assert_eq!(ui.dragged(), None);
    assert_eq!(go(&mut ui, 5.0, 80.0, 0), [], "nowhere");
    assert_eq!(go(&mut ui, 5.0, 40.0, 0), [], "a menu covers it");
    assert_eq!(go(&mut ui, 25.0, 5.0, 0)[0], ("mouse_click", 2, [1, 5, 1]), "nothing there to drag");
    assert_eq!(KINDS[crate::desk::ITEM as usize], "item");
}

#[test]
fn a_window_is_sized_in_cells() {
    let mut ui = desk();
    ui.down([225.0, 81.0], 0);
    ui.drag([225.0 + 13.0, 81.0 + 17.0], 0);
    ui.up([238.0, 98.0], 0);
    assert_eq!(did(&mut ui), [("size", 2, [22, 7, 0])]);
}

#[test]
fn buttons_act_when_released_on_them() {
    let mut ui = desk();
    let close = Ui::button(ui.frame(ui.window(2).unwrap()), 0);
    let at = [close[0] + 4.0, close[1] + 4.0];
    ui.down(at, 0);
    ui.up([300.0, 200.0], 0);
    assert_eq!(did(&mut ui), []);
    ui.down(at, 0);
    ui.up(at, 0);
    assert_eq!(did(&mut ui), [("close", 2, [0; 3])]);
}

#[test]
fn a_drag_inside_goes_to_the_program_cell_by_cell() {
    let mut ui = desk();
    ui.down([104.0, 35.0], 1);
    ui.drag([105.0, 36.0], 1);
    ui.drag([110.0, 36.0], 1);
    ui.up([0.0, 0.0], 1);
    assert_eq!(did(&mut ui), [("mouse_click", 2, [2, 1, 1]), ("mouse_drag", 2, [2, 2, 1]), ("mouse_up", 2, [2, 1, 1])]);
}

#[test]
fn the_menu_opens_programs_and_closes() {
    let mut ui = desk();
    let middle = |r: [f32; 4]| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
    let button = middle(ui.slot(0));
    ui.down(button, 0);
    ui.up(button, 0);
    assert!(ui.menu);
    let row = middle(ui.menu_row(2));
    ui.down(row, 0);
    ui.up(row, 0);
    assert!(!ui.menu);
    assert_eq!(did(&mut ui), [("power", 0, [0; 3])]);
}

#[test]
fn a_picture_shows_only_through_its_holes() {
    let row = |y: i32, text: &str| Row { y: VarInt(y), text: text.into(), ..Row::default() };
    let mut view = View {
        size: [4, 3],
        rows: vec![row(0, "bar "), row(1, "\u{8}\u{8}\u{8}\u{8}"), row(2, "\u{8}\u{8}\u{8}\u{8}")],
        place: Place { x: VarInt(6), y: VarInt(9), zoom: VarInt(6) },
        picture: Picture { rows: vec!["ee1".into(), " e".into()] },
        ..View::default()
    };
    assert_eq!(view.holes(), [[0.0, 9.0, 24.0, 18.0]]);
    let (red, orange) = (PICTURE[14], PICTURE[1]);
    let all = [([6.0, 9.0, 12.0, 9.0], red), ([18.0, 9.0, 6.0, 9.0], orange), ([6.0, 18.0, 6.0, 9.0], CLEAR[1]), ([12.0, 18.0, 6.0, 9.0], red), ([18.0, 18.0, 6.0, 9.0], CLEAR[1])];
    assert_eq!(view.picture_fills(), all);
    // A dialog over its middle, and the picture moved up and left and closer: nothing leaves the holes.
    view.rows[1].text = "\u{8}ok\u{8}".into();
    view.place = Place { x: VarInt(-5), y: VarInt(1), zoom: VarInt(24) };
    for ([x, y, w, h], _) in view.picture_fills() {
        assert!(x >= 0.0 && y >= 9.0 && x + w <= 24.0 && y + h <= 27.0, "{x} {y} {w} {h}");
        assert!(y >= 18.0 || x + w <= 6.0 || x >= 18.0, "over the dialog: {x} {y} {w} {h}");
    }
    view.place.zoom = VarInt(0);
    assert!(view.picture_fills().is_empty());
}

#[test]
fn icons_keep_their_places_when_a_disk_comes() {
    let app = |id: &str, icon: &str| crate::desk::App { id: id.into(), name: id.into(), icon: icon.into(), cell: VarInt(0) };
    let programs = |n: usize| (0..n).map(|n| app(&format!("app{n}"), "files")).collect::<Vec<_>>();
    let show = |ui: &mut Ui, apps: Vec<crate::desk::App>| {
        ui.receive(Update { computer: VarInt(1), layout: Some(Layout { apps, turtles: VarInt(1), ..Layout::default() }), ..Update::default() });
    };
    let mut ui = Ui { computer: Some(1), size: [427.0, 240.0], ..Ui::default() };
    show(&mut ui, programs(8));
    assert!((0..8).all(|n| ui.cells[&format!("app{n}")] == n && ui.app_rect(n)[1] + ui.app_rect(n)[3] <= 240.0 - DOCK));
    assert_eq!((ui.app_rect(7)[0], ui.app_rect(7)[1]), (67.0, 4.0), "seven in a column");
    // A disk takes the next place, and keeps it when a program comes before it in the list.
    let mut apps = programs(8);
    apps.push(app("disk", "disk"));
    show(&mut ui, apps);
    assert_eq!(ui.cells["disk"], 8);
    let mut apps = programs(9);
    apps.push(app("disk", "disk"));
    show(&mut ui, apps.clone());
    assert_eq!((ui.cells["disk"], ui.cells["app8"]), (8, 9));
    let disk = ui.app_rect(9);
    assert_eq!(ui.menu_rows(), 11, "the menu has only programs");
    // Its own menu.
    let middle = |r: [f32; 4]| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
    let at = middle(disk);
    ui.down(at, 1);
    ui.up(at, 1);
    let eject = middle(ui.pop_row(1));
    assert_eq!(ui.hit(eject), Hit::PopRow(1));
    ui.down(eject, 0);
    ui.up(eject, 0);
    assert!(ui.pop.is_none());
    let act = ui.acts.last().unwrap();
    assert_eq!((KINDS[act.kind.0 as usize], act.text.as_str()), ("eject", "disk"));
    // A click elsewhere only closes it.
    ui.down(at, 1);
    ui.down([200.0, 150.0], 0);
    assert!(ui.pop.is_none() && ui.acts.len() == 1);
    // Dragged to a free place, and then onto another icon, which takes its place. A click still opens.
    let drag = |ui: &mut Ui, n: usize, to: usize| {
        let (from, to) = (middle(ui.app_rect(n)), middle(ui.cell_rect(to)));
        ui.down(from, 0);
        ui.drag(to, 0);
        ui.up(to, 0);
    };
    drag(&mut ui, 0, 30);
    assert_eq!((ui.cells["app0"], ui.cells["app1"]), (30, 1), "the others stay");
    drag(&mut ui, 0, 1);
    assert_eq!((ui.cells["app0"], ui.cells["app1"]), (1, 30));
    let act = ui.acts.last().unwrap();
    assert!(KINDS[act.kind.0 as usize] == "icons" && act.text.starts_with("app0=2,app1=31,app2=3"), "{}", act.text);
    let at = middle(ui.app_rect(3));
    ui.down(at, 0);
    ui.up(at, 0);
    assert_eq!(ui.acts.last().unwrap().text, "app3");
    // Another time it opens as the computer kept it; and in order again, once asked.
    apps[0].cell = VarInt(2);
    apps[1].cell = VarInt(31);
    let mut ui = Ui { computer: Some(1), size: [427.0, 240.0], ..Ui::default() };
    show(&mut ui, apps);
    assert_eq!((ui.cells["app0"], ui.cells["app1"], ui.cells["app2"]), (1, 30, 0));
    ui.line_up();
    assert!((0..9).all(|n| ui.cells[&format!("app{n}")] == n) && ui.cells["disk"] == 9);
}

#[test]
fn a_locked_computer_only_takes_its_password() {
    let mut ui = desk();
    ui.receive(Update { computer: VarInt(1), locked: VarInt(1), ..Update::default() });
    assert!(ui.layout.is_none() && ui.views.is_empty());
    "aby".chars().for_each(|c| ui.lock_key(Key::Char(c)));
    ui.lock_key(Key::Down { code: 259, repeat: false, modifiers: 0 });
    ui.lock_key(Key::Down { code: 257, repeat: false, modifiers: 0 });
    assert_eq!((ui.acts[0].kind.0, ui.acts[0].text.as_str(), ui.typed.as_str()), (crate::desk::UNLOCK, "ab", ""));
    ui.acts.clear();
    assert!((0..80).all(|_| ui.take_acts().is_none()), "asking again would take away what's said of the password");
    ui.receive(Update { computer: VarInt(1), locked: VarInt(0), ..Update::default() });
    assert_eq!(ui.locked, 0);
}

#[test]
fn pasted_text_goes_in_parts_that_fit() {
    let mut ui = desk();
    ui.paste(2, &format!("a\r\n\u{201c}b\u{201d}\t\u{4e2d}{}", "\u{e7}".repeat(20_000)));
    let mut all = String::new();
    let mut sent = 0;
    while let Some((_, acts)) = ui.take_acts() {
        assert!(acts.iter().map(|a| a.text.len()).sum::<usize>() <= 2 * PASTE);
        for act in acts {
            let args = crate::desk::event(&act).unwrap();
            assert_eq!(args[2], crate::computers::machine::Value::from(sent));
            let crate::computers::machine::Value::String(text) = &args[5] else { panic!() };
            all.extend(text.iter().map(|&b| b as char));
            sent += 1;
        }
    }
    assert_eq!((sent, all), (3, format!("a\n\"b\"\t?{}", "\u{e7}".repeat(20_000))));
}

#[test]
fn a_program_fills_the_clipboard_only_when_asked() {
    let mut ui = desk();
    let update = || Update { computer: VarInt(1), copied: Some("text".into()), ..Update::default() };
    ui.computer = Some(1);
    ui.receive(update());
    assert_eq!(ui.copied, None);
    ui.asked = Some(Instant::now());
    ui.receive(update());
    assert_eq!(ui.copied.take().as_deref(), Some("text"));
    ui.receive(update());
    assert_eq!(ui.copied, None, "once for each time");
    // The one Ctrl+C already put there isn't put again.
    (ui.asked, ui.put) = (Some(Instant::now()), Some("text".into()));
    ui.receive(update());
    assert_eq!(ui.copied, None);
}
