// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The panels a server is added, changed or gone to by its address in.
use super::{Ask, Panel, look, names};
use crate::{
    kit::Rect,
    lang::{fill, game, tr},
    ui::{Button, ERROR, MUTED, Ui, WHITE, half},
    worlds::list,
};

const PAD: f32 = 15.0;
const TITLE: f32 = 1.5;
const FORM: f32 = 217.0;
const NAME: usize = 64;
const ADDRESS: usize = 128;

/// What is typed.
#[derive(Default)]
pub struct View {
    name: String,
    address: String,
    /// The name is the player's own, not made from the address.
    named: bool,
    /// The keyboard was given to a field.
    began: bool,
}

fn frame([w, h]: [f32; 2], tall: f32) -> Rect {
    [16.0, (half(h) - half(tall)).max(6.0), (w * 0.4).floor().clamp(206.0, 256.0), tall]
}

fn direct_height(recent: usize) -> f32 {
    if recent == 0 { 133.0 } else { 151.0 + 13.0 * recent as f32 - 4.0 + PAD }
}

impl View {
    pub fn new(panel: &Panel) -> Self {
        match panel {
            Panel::Form { name, address, .. } => {
                let named = !name.trim().is_empty() && *name != game("selectServer.defaultName");
                Self { name: name.clone(), address: address.clone(), named, began: false }
            }
            Panel::Direct { address, .. } => Self { address: address.clone(), ..Self::default() },
            Panel::Delete { .. } => Self::default(),
        }
    }

    pub fn typed(&self) -> [String; 2] {
        [self.name.clone(), self.address.clone()]
    }

    /// The name goes after the address until the player gives one.
    fn follow(&mut self, [name, address]: [String; 2]) {
        if self.name != name {
            self.named = !self.name.trim().is_empty();
        } else if self.address != address && !self.named {
            let made = names::from_address(&self.address);
            self.name = if made.is_empty() { game("selectServer.defaultName") } else { made.chars().take(NAME).collect() };
        }
    }

    pub fn edit(&mut self, ui: &mut Ui<'_>, [edits, valid]: [bool; 2], packs: Option<bool>, asks: &mut Vec<Ask>) {
        let rect @ [x, y, wide, _] = frame([ui.w, ui.h], FORM);
        let (left, inner) = (x + PAD, wide - 2.0 * PAD);
        list::backed(ui, rect);
        title(ui, &game(if edits { "manageServer.edit.title" } else { "selectServer.add" }), [left, y + PAD], inner);
        let (name, address) = ([left, y + 51.0, inner, 20.0], [left, y + 94.0, inner, 20.0]);
        if !std::mem::replace(&mut self.began, true) {
            ui.type_into(if edits { name } else { address });
        }
        let before = self.typed();
        ui.text(&game("manageServer.enterName"), [left, y + 38.0], MUTED);
        let mut entered = ui.field(name, "", &mut self.name, NAME, 1.0);
        ui.text(&game("manageServer.enterIp"), [left, y + 81.0], MUTED);
        entered |= ui.field(address, "", &mut self.address, ADDRESS, 1.0);
        self.follow(before);
        if !valid && !self.address.trim().is_empty() {
            ui.text(&tr("space.connect.invalid"), [left, y + 116.0], ERROR);
        }
        let taken = match packs {
            Some(true) => "enabled",
            Some(false) => "disabled",
            None => "prompt",
        };
        let taken = game(&format!("manageServer.resourcePack.{taken}"));
        let label = fill(&game("options.generic_value"), &[&game("manageServer.resourcePack"), &taken]);
        if ui.button(&Button::new([left, y + 128.0, inner, 20.0], label)) {
            asks.push(Ask::Packs);
        }
        let ready = valid && !self.name.trim().is_empty();
        let done = Button::new([left, y + 158.0, inner, 20.0], game("gui.done")).active(ready).primary(true);
        if ui.button(&done) || entered && ready {
            asks.push(Ask::Save);
        }
        cancel(ui, [left, y + 182.0, inner, 20.0], game("gui.cancel"), asks);
        ui.pressed(rect, 0);
    }

    pub fn direct(&mut self, ui: &mut Ui<'_>, valid: bool, recent: &[String], hides: bool, asks: &mut Vec<Ask>) {
        let rect @ [x, y, wide, _] = frame([ui.w, ui.h], direct_height(recent.len()));
        let (left, inner) = (x + PAD, wide - 2.0 * PAD);
        list::backed(ui, rect);
        title(ui, &game("selectServer.direct"), [left, y + PAD], inner);
        let field = [left, y + 38.0, inner, 20.0];
        if !std::mem::replace(&mut self.began, true) {
            ui.type_into(field);
        }
        let entered = ui.field(field, &tr("space.connect.address"), &mut self.address, ADDRESS, 1.0);
        if !valid && !self.address.trim().is_empty() {
            ui.text(&tr("space.connect.invalid"), [left, y + 61.0], ERROR);
        }
        let connect = Button::new([left, y + 74.0, inner, 20.0], tr("space.connect")).active(valid).primary(true);
        if ui.button(&connect) || entered && valid {
            asks.push(Ask::Connect);
        }
        cancel(ui, [left, y + 98.0, inner, 20.0], tr("space.back"), asks);
        if !recent.is_empty() {
            ui.fill([left, y + 128.0, inner, 1.0], 0x2BFF_FFFF);
            ui.text(&look::servers("recent"), [left, y + 138.0], MUTED);
        }
        for (i, address) in recent.iter().enumerate() {
            let row = [left, y + 151.0 + 13.0 * i as f32, inner, 12.0];
            let over = ui.over(row);
            if over {
                ui.fill(row, 0x16FF_FFFF);
            }
            let said = if hides { game("selectServer.hiddenAddress") } else { address.clone() };
            let said = ui.cut(&said, inner - 4.0, "...");
            ui.text(&said, [left + 2.0, row[1] + 2.0], if over { WHITE } else { 0xFFBC_C6D6 });
            if ui.clicked(row) {
                self.address.clone_from(address);
            }
        }
        ui.pressed(rect, 0);
    }
}

fn title(ui: &mut Ui<'_>, text: &str, at: [f32; 2], wide: f32) {
    let text = ui.cut(text, wide / TITLE, "...");
    ui.draw.text_scaled(&text, at, WHITE, true, TITLE);
}

fn cancel(ui: &mut Ui<'_>, rect: Rect, label: String, asks: &mut Vec<Ask>) {
    if ui.button(&Button::new(rect, label)) || ui.key("escape").is_some() {
        asks.push(Ask::Cancel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panels_fit_the_screen() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [960.0, 540.0]] {
            for tall in [FORM, direct_height(0), direct_height(3)] {
                let [x, y, wide, tall] = frame(size, tall);
                assert!(x + wide <= w && y + tall <= h, "{size:?}");
            }
        }
    }

    #[test]
    fn the_name_goes_after_the_address_until_it_is_typed() {
        let mut view = View::default();
        let mut types = |name: Option<&str>, address: &str| {
            let before = view.typed();
            if let Some(name) = name {
                view.name = name.into();
            }
            view.address = address.into();
            view.follow(before);
            view.name.clone()
        };
        assert_eq!(types(None, "play.abcd.net"), "Abcd");
        assert_eq!(types(None, "play.abcde.net"), "Abcde");
        assert_eq!(types(Some("Mine"), "play.abcde.net"), "Mine");
        assert_eq!(types(None, "other.net"), "Mine");
        // Emptied, it is made again.
        assert_eq!(types(Some(""), "other.net"), "");
        assert_eq!(types(None, "others.net"), "Others");
    }
}
