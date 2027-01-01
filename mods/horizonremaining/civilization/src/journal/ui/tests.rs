use super::*;

pub(super) struct Lang(pub(super) mod_api::serde_json::Value);
impl mod_api::Host for Lang {}
mod_api::impl_host_areas!(Lang);
impl ClientHost for Lang {}
mod_api::impl_client_host_areas!(Lang, except(config, client_input));
impl mod_api::prelude::ClientInputClientHost for Lang {
    fn millis(&self) -> u64 {
        0
    }
}
impl mod_api::prelude::ConfigClientHost for Lang {
    fn translate(&self, key: &str) -> Option<String> {
        Some(
            self.0[key]
                .as_str()
                .unwrap_or_else(|| panic!("missing {key}"))
                .to_owned(),
        )
    }
}

#[derive(Default)]
pub(super) struct Paper(pub(super) Vec<String>, Vec<Rect>);
impl DrawContext for Paper {
    fn text_width(&self, s: &str) -> f32 {
        s.chars()
            .map(|ch| if ch.is_ascii() { 6. } else { 9. })
            .sum()
    }
    fn text(&mut self, s: &str, _: [f32; 2], _: u32, _: bool) {
        self.0.push(s.to_owned());
    }
    fn text_scaled(&mut self, s: &str, _: [f32; 2], _: u32, _: bool, _: f32) {
        self.0.push(s.to_owned());
    }
    fn fill(&mut self, r: Rect, _: u32) {
        self.1.push(r);
    }
    fn request_cursor(&mut self, _: mod_api::CursorShape) {}
    fn push_clip(&mut self, _: Rect) -> Result<(), mod_api::GuiClipRefusal> {
        Ok(())
    }
    fn pop_clip(&mut self) -> Result<(), mod_api::GuiClipRefusal> {
        Ok(())
    }
}

#[test]
fn reading_does_not_grant_items_or_mastery() {
    let mut j = Journal::default();
    j.show();
    assert!(j.visible().is_empty());
    j.debug = true;
    j.apply(Action::Tab(Tab::All), false);
    assert_eq!(j.visible().len(), entries().len());
    let axe = index("civilization:flint_axe_head").unwrap();
    j.jump(axe);
    assert_eq!(j.rank(axe), "unknown");
    assert!(j.book.records.is_empty());
}
#[test]
fn navigation_returns_to_the_same_hearth_method() {
    let mut j = Journal::test_catalog();
    let fire = index("civilization:hearth").unwrap();
    j.select(Some(fire), true);
    j.turn(4);
    j.jump(index("civilization:griddle").unwrap());
    j.apply(Action::Back, false);
    assert_eq!((j.selected, j.uses, j.method), (Some(fire), true, 4));
}
#[test]
fn uses_show_the_selected_tool_and_offer_other_tools() {
    let mut j = Journal::test_catalog();
    j.select(index("civilization:quartzite_pebble"), true);
    assert_eq!(j.alternatives[1], 1);
    j.apply(Action::Link(0, 1, 2), true);
    assert_eq!(j.alternatives[1], 0);
    j.turn(1);
    assert_eq!(j.alternatives[1], 1);
}

fn draw(j: &mut Journal, [width, height]: [f32; 2]) -> Vec<(Rect, Action)> {
    let lang = Lang(
        mod_api::serde_json::from_slice(include_bytes!(
            "../../../assets/civilization/lang/zh_cn.json"
        ))
        .unwrap(),
    );
    let mut paper = Paper::default();
    let mut page = Page {
        d: &mut paper,
        mouse: [-1., -1.],
        hits: vec![],
    };
    j.draw(&lang, &mut page, [width, height], false);
    let hits = page.hits;
    assert_eq!(paper.1[0], [3., 3., width - 6., height - 6.]);
    assert_eq!(paper.1[1], [6., 6., width - 12., height - 12.]);
    for (n, &([x, y, w, h], _)) in hits.iter().enumerate() {
        assert!(x >= 6. && y >= 6. && x + w <= width - 6. && y + h <= height - 6.);
        for &([u, v, a, b], _) in &hits[..n] {
            assert!(
                x + w <= u || u + a <= x || y + h <= v || v + b <= y,
                "overlap in {:?}: {x},{y},{w},{h} and {u},{v},{a},{b}",
                j.nav.tab
            );
        }
    }
    hits
}

fn filled_journal() -> Journal {
    let ids = entries().iter().map(|e| e.id.as_str()).collect::<Vec<_>>();
    let mut j = progression_tests::notes(&ids, &[], &[]);
    j.names = entries().iter().map(|e| e.name.to_owned()).collect();
    j.icons = vec![None; ids.len()];
    j
}

#[test]
fn journal_tabs_and_tree_details_keep_the_maximum_window() {
    let mut j = filled_journal();
    j.debug = true;
    for screen in [[320., 240.], [384., 256.], [640., 360.]] {
        for tab in [Tab::Mine, Tab::Clues, Tab::Tree, Tab::All] {
            j.apply(Action::Tab(tab), false);
            let hits = draw(&mut j, screen);
            assert_eq!(
                hits.iter()
                    .filter(|(_, a)| matches!(a, Action::Tab(_)))
                    .count(),
                4
            );
            if tab == Tab::Tree {
                j.apply(Action::Node(j.nav.node.unwrap()), false);
                draw(&mut j, screen);
            }
        }
    }
}

fn tiles(j: &mut Journal, screen: [f32; 2]) -> Vec<usize> {
    draw(j, screen)
        .into_iter()
        .filter_map(|(_, a)| match a {
            Action::Select(i) => Some(i),
            _ => None,
        })
        .collect()
}

#[test]
fn scrolling_the_grid_keeps_the_record_and_reaches_every_item_without_wrapping() {
    let mut j = filled_journal();
    let screen = [384., 256.];
    let all = j.visible();
    let first = tiles(&mut j, screen);
    assert_eq!(first, all[..15]);
    j.recent.insert(all[3]);
    let record = (j.selected, j.uses, j.method);
    j.grid.scroll(-1.);
    assert_eq!(tiles(&mut j, screen), first);

    let mut shown = first;
    while shown.len() < all.len() {
        assert!(j.grid.key("down"));
        let next = tiles(&mut j, screen);
        // Each scroll retains four of the five rows.
        assert_eq!(next[..12], shown[shown.len() - 12..]);
        assert!(next.len() > 12);
        shown.extend(&next[12..]);
    }
    assert_eq!(shown, all);
    let last = tiles(&mut j, screen);
    j.grid.scroll(100.);
    assert_eq!(tiles(&mut j, screen), last);
    assert_eq!((j.selected, j.uses, j.method), record);
    assert!(j.recent.contains(&all[3]));
    j.grid.key("home");
    assert_eq!(tiles(&mut j, screen), all[..15]);
    j.grid.key("end");
    assert_eq!(tiles(&mut j, screen), last);
}

#[test]
fn dragging_the_scrollbar_only_exposes_clicks_inside_the_grid() {
    let mut j = filled_journal();
    let screen = [384., 256.];
    let all = j.visible();
    let search = |hits: &[(Rect, Action)]| {
        hits.iter()
            .find(|(_, a)| matches!(a, Action::Search))
            .unwrap()
            .0
    };
    let field = search(&draw(&mut j, screen));
    j.grid.scroll(0.5);
    let moved = draw(&mut j, screen);
    assert_eq!(search(&moved), field);
    assert_eq!(tiles(&mut j, screen), all[..18]);
    for (r, a) in moved {
        if matches!(a, Action::Select(_)) {
            assert!(r[1] >= 56. && r[1] + r[3] <= 245.);
        }
    }
    assert!(!j.grid.press([150., 41.]));
    assert!(j.grid.press([150., 67.]));
    j.grid.drag([185., 299.]);
    assert_eq!(tiles(&mut j, screen).last(), all.last());
    assert_eq!(search(&draw(&mut j, screen)), field);
    j.grid.cancel();
    j.grid.drag([150., 0.]);
    assert_eq!(tiles(&mut j, screen).last(), all.last());
    assert!(j.grid.press([150., 56.]));
    j.grid.cancel();
    assert_eq!(tiles(&mut j, screen), all[..15]);
    assert_eq!(j.selected, Some(all[0]));
}

#[test]
fn a_shorter_list_resets_to_the_top_and_needs_no_scrollbar() {
    let mut j = filled_journal();
    let screen = [384., 256.];
    let first = tiles(&mut j, screen);
    j.grid.key("end");
    assert_ne!(tiles(&mut j, screen), first);
    j.apply(Action::ClearSearch, false);
    assert_eq!(tiles(&mut j, screen), first);
    j.grid.key("end");
    j.book
        .records
        .retain(|id, _| first.contains(&index(id).unwrap()));
    assert_eq!(tiles(&mut j, screen), first);
    assert!(!j.grid.press([150., 65.]));
    j.grid.scroll(5.);
    assert_eq!(tiles(&mut j, screen), first);
}

#[test]
fn lookup_and_back_reveal_the_record_even_after_grid_resize() {
    let mut j = filled_journal();
    let screen = [384., 256.];
    let all = j.visible();
    let first = tiles(&mut j, screen);
    let last = *all.last().unwrap();
    j.apply(Action::Select(last), false);
    assert!(tiles(&mut j, screen).contains(&last));
    j.apply(Action::Select(first[0]), false);
    let wide = [640., 360.];
    assert!(tiles(&mut j, wide).len() > first.len());
    j.apply(Action::Back, false);
    assert_eq!(j.selected, Some(last));
    assert!(tiles(&mut j, wide).contains(&last));
    assert!(tiles(&mut j, [320., 240.]).contains(&last));
}
