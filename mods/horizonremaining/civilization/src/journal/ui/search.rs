use super::*;
use mod_api::{
    TextEdit,
    client::widgets::{Outcome, TextField, WidgetId, Widgets},
};

pub(super) struct Search {
    fields: Widgets,
    id: WidgetId,
    preview: Option<TextEdit>,
}
impl Default for Search {
    fn default() -> Self {
        let mut fields = Widgets::new();
        let id = fields.add_text_field(TextField::new([0.; 4], 32));
        Self {
            fields,
            id,
            preview: None,
        }
    }
}

// The IME caret indexes UTF-8 bytes. The SDK's EditBox uses character indices.
// Preview on a copy so cancellation also restores the original selection.
fn compose(edit: &TextEdit, text: &str, byte: usize) -> TextEdit {
    let mut shown = edit.clone();
    let start = shown.selected().0;
    shown.max_length += text.encode_utf16().count();
    shown.insert_text(text);
    let caret = text[..text.floor_char_boundary(byte.min(text.len()))]
        .chars()
        .count();
    shown.set_cursor((start + caret).min(shown.cursor), false);
    shown.highlight = start;
    shown
}
impl Search {
    pub(super) fn value(&self) -> &str {
        self.fields.text_field(self.id).unwrap().value()
    }
    pub(super) fn clear(&mut self) {
        self.fields.text_field_mut(self.id).unwrap().set_value("");
        self.preview = None;
    }
    pub(super) fn blur(&mut self) {
        self.preview = None;
        self.fields.mouse_released(0);
    }
    pub(super) fn draw(&mut self, h: &dyn ClientHost, p: &mut Page, mut rect: Rect, typing: bool) {
        let field = self.fields.text_field_mut(self.id).unwrap();
        if !field.value().is_empty() {
            rect[2] -= 19.;
            p.button(
                [rect[0] + rect[2] + 2., rect[1], 17., rect[3]],
                "X",
                Action::ClearSearch,
                false,
            );
        }
        field.rect = rect;
        p.hits.push((rect, Action::Search));
        if !typing {
            let [x, y, w, height] = rect;
            p.d.fill(
                rect,
                if inside(rect, p.mouse) {
                    RUST
                } else {
                    0xffc7a16b
                },
            );
            p.d.fill([x + 1., y + 1., w - 2., height - 2.], 0xfffff5db);
            let empty = field.value().is_empty();
            let label = if empty {
                tr(h, "search")
            } else {
                field.value().to_owned()
            };
            p.text(
                x + 5.,
                y + 5.,
                &p.fit(&label, w - 10.),
                if empty { MUTED } else { INK },
            );
            self.fields.set_focus(h, None);
            return;
        }
        let original = self
            .preview
            .as_ref()
            .map(|edit| std::mem::replace(&mut field.edit, edit.clone()));
        self.fields.set_focus(h, Some(self.id));
        let _ = self.fields.draw(p.d, h, p.mouse);
        if let Some(edit) = original {
            self.fields.text_field_mut(self.id).unwrap().edit = edit;
        }
    }
    pub(super) fn focus(
        &mut self,
        h: &dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
    ) {
        if self.fields.focused().is_some() {
            self.fields.mouse_pressed(h, mouse, button, modifiers);
        }
        self.fields.set_focus(h, Some(self.id));
    }
}
pub(crate) fn preedit(screen: &ScreenView, text: &str, byte: usize) -> bool {
    active(screen)
        && with(|s| {
            if !s.open || !s.typing {
                return false;
            }
            let q = &mut s.search;
            q.preview = (!text.is_empty())
                .then(|| compose(&q.fields.text_field(q.id).unwrap().edit, text, byte));
            true
        })
}
pub(crate) fn typed(h: &dyn ClientHost, c: char) -> bool {
    with(|s| {
        if s.open && s.typing {
            s.search.preview = None;
            if matches!(s.search.fields.char_typed(h, c), Outcome::Changed(_)) {
                s.filter()
            }
        }
        s.open
    })
}
impl Journal {
    pub(super) fn edit_key(&mut self, h: &dyn ClientHost, key: &str, modifiers: u32) {
        if self.search.preview.is_some() {
            if key == "escape" {
                self.search.preview = None;
            }
            return;
        }
        if matches!(key, "escape" | "enter" | "keypad.enter") {
            self.blur();
        } else if key != "tab"
            && matches!(
                self.search
                    .fields
                    .key_pressed(h, &format!("key.keyboard.{key}"), modifiers),
                Outcome::Changed(_)
            )
        {
            self.filter()
        }
    }
    pub(super) fn blur(&mut self) {
        self.typing = false;
        self.search.blur();
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn chinese_names(j: &mut Journal) {
        let lang: mod_api::serde_json::Value = mod_api::serde_json::from_slice(include_bytes!(
            "../../../assets/civilization/lang/zh_cn.json"
        ))
        .unwrap();
        j.names = entries()
            .iter()
            .map(|e| {
                lang[format!("item.civilization.{}", e.name)]
                    .as_str()
                    .unwrap_or(e.name)
                    .to_owned()
            })
            .collect();
        j.aliases = entries()
            .iter()
            .map(|e| {
                lang[format!("journal.civilization.pinyin.{}", e.name)]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
    }

    #[test]
    fn search_across_finds_does_not_expose_unseen_items_and_clears_to_the_grid() {
        let names = [
            "minecraft:flint",
            "civilization:firewood",
            "civilization:hearth",
            "civilization:bundle_torch",
        ];
        let mut j = progression_tests::notes(&names, &[], &[]);
        chinese_names(&mut j);
        let all = j.visible();
        for (query, expected) in [
            ("火", &names[1..]),
            ("Huo", &names[1..]),
            ("bundle_torch", &names[3..]),
            ("huo gong", &names[..0]),
        ] {
            j.apply(Action::Search, false);
            j.search
                .fields
                .text_field_mut(j.search.id)
                .unwrap()
                .set_value(query);
            j.filter();
            let found: Vec<_> = j
                .visible()
                .into_iter()
                .map(|i| entries()[i].id.as_str())
                .collect();
            assert_eq!(found, expected, "{query}");
            assert_eq!(j.selected, expected.first().and_then(|id| index(id)));
            j.apply(Action::ClearSearch, false);
            assert!(j.search.value().is_empty() && !j.typing);
            assert_eq!(j.visible(), all);
        }
    }

    #[test]
    fn preedit_does_not_filter_and_fire_bow_search_survives_playback() {
        let mut j = Journal::default();
        chinese_names(&mut j);
        j.show();
        j.debug = true;
        j.apply(Action::Tab(Tab::All), false);
        j.apply(Action::Search, false);
        j.search.preview = Some(compose(&TextEdit::new(32), "huo", 3));
        assert_eq!(j.visible().len(), entries().len());
        j.search
            .fields
            .text_field_mut(j.search.id)
            .unwrap()
            .set_value("Huo Tang");
        j.filter();
        let fire = index("civilization:hearth").unwrap();
        assert_eq!(j.visible(), [fire]);
        j.apply(Action::Mode(true), false);
        j.apply(Action::Demo(j.lessons()[0]), false);
        assert!(j.search.preview.is_none() && !j.typing);
        j.demo_key("escape");
        assert_eq!(j.selected, Some(fire));
        assert_eq!(j.search.value(), "Huo Tang");
        assert!(j.book.records.is_empty());
    }
    #[test]
    fn preedit_replaces_selection_only_in_preview() {
        let mut edit = TextEdit::new(4);
        edit.set_value("燧火片");
        edit.set_cursor(1, false);
        edit.set_cursor(2, true);
        let preview = compose(&edit, "石shi", 4);
        assert_eq!((&preview.value[..], preview.cursor), ("燧石shi片", 3));
        assert_eq!(compose(&edit, "石", 1).cursor, 1);
        assert_eq!(edit.value, "燧火片");
        edit.insert_text("石");
        assert_eq!(edit.value, "燧石片");
    }
}
