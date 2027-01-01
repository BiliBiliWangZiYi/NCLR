// `MixinCommandBlockEditScreen` (`tweakCommandBlockExtraFields`): a name box, "Set name" and the
// "Loops" switch on the command block screen. Added to the game beside its command blocks.
use super::*;
use std::sync::{Mutex, MutexGuard};

struct Fields {
    name: EditBox,
    last_name: String,
    /// `updateExecValue`, and the switch's label when it last changed from outside.
    update: bool,
    label: &'static str,
    /// The screen's width as last drawn, which the positions hang from.
    width: f32,
}

static FIELDS: Mutex<Option<Fields>> = Mutex::new(None);

const ON: &str = "Loops: \u{a7}aON";
const OFF: &str = "Loops: \u{a7}cOFF";
const SET_NAME: &str = "Set name";

fn fields() -> MutexGuard<'static, Option<Fields>> {
    FIELDS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The "Set name" and "Loops" buttons' rects.
fn buttons(game: &Game<'_>, w: f32) -> ([f32; 4], [f32; 4]) {
    let font = &game.gui.atlas.font;
    let x = (w / 2.0).floor() - 152.0 + 204.0;
    let set = font.width_text(&Text::literal(SET_NAME)) + 10.0;
    let off = font.width_text(&Text::literal(OFF)) + 10.0;
    ([x, 181.0, set, 20.0], [x + set + 4.0, 181.0, off, 20.0])
}

pub(super) fn open(game: &mut Game<'_>) {
    *fields() = None;
    if !mod_tweakeroo_port::flags::tweak(mod_tweakeroo_port::options::tw::COMMAND_BLOCK_EXTRA_FIELDS) {
        return;
    }
    let Some(s) = game.command_block_screen.as_ref().filter(|s| s.cart.is_none()) else { return };
    let Some(block) = game.command_block(s.pos) else { return };
    let (w, _) = game.gui_size();
    let mut name = EditBox::new((w / 2.0).floor() - 152.0, 181.0, 200.0, 20.0);
    name.focused = false;
    let current = Text::plain(&block.name());
    name.set_value(&current);
    let update = block.update_last_execution;
    *fields() = Some(Fields {
        name,
        last_name: current,
        update,
        label: if update { ON } else { OFF },
        width: w,
    });
}

pub(super) fn close() {
    *fields() = None;
}

pub(super) fn draw(game: &mut Game<'_>, batch: &mut HudBatch) {
    let mut guard = fields();
    let Some(f) = guard.as_mut() else { return };
    let Some(pos) = game.command_block_screen.as_ref().map(|s| s.pos) else { return };
    // `tick`: what the server changed since.
    if let Some(block) = game.command_block(pos) {
        let current = Text::plain(&block.name());
        if current != f.last_name {
            f.name.set_value(&current);
            f.last_name = current;
        }
        if block.update_last_execution != f.update {
            f.update = block.update_last_execution;
            // The Java asks for a translation key that does not exist, so the key shows.
            f.label = "tweakeroo.gui.button.misc.command_block.update_execution";
        }
    }
    let cursor = game.cursor.input();
    f.width = batch.width;
    f.name.x = (batch.width / 2.0).floor() - 152.0;
    let (set, loops) = buttons(game, f.width);
    let atlas = &game.gui.atlas;
    let hovered = f.name.hovered_at(cursor);
    f.name.draw_hovered(batch, atlas, None, hovered);
    for (rect, label) in [(set, SET_NAME), (loops, f.label)] {
        let [x, y, w, h] = rect;
        let hover = ui::hovered(cursor, x, y, w, h);
        ui::button(batch, atlas, x, y, w, h, &Text::literal(label), true, hover);
    }
}

/// True when the click was the added widgets'.
pub(super) fn click(game: &mut Game<'_>) -> bool {
    let mut guard = fields();
    let Some(f) = guard.as_mut() else { return false };
    let Some(pos) = game.command_block_screen.as_ref().map(|s| s.pos) else { return false };
    let (x, y) = game.cursor.input();
    if f.name.hovered_at((x, y)) {
        let shift = game.has_shift_down();
        f.name.focused = true;
        f.name.click(&game.gui.atlas, x, shift, false);
        if let Some(s) = game.command_block_screen.as_mut() {
            s.command.input.focused = false;
        }
        return true;
    }
    if std::mem::replace(&mut f.name.focused, false)
        && let Some(s) = game.command_block_screen.as_mut()
    {
        s.command.input.focused = true;
    }
    let (set, loops) = buttons(game, f.width);
    let on = |[rx, ry, rw, rh]: [f32; 4]| ui::hovered((x, y), rx, ry, rw, rh);
    let at = [pos.0, pos.1, pos.2];
    if on(set) {
        game.audio.play_button_click();
        let name = f.name.value.clone();
        // The Java's own string: the component JSON, as a string.
        game.send_command(&format!(
            "data merge block {} {} {} {{\"CustomName\":\"{{\\\"text\\\":\\\"{name}\\\"}}\"}}",
            at[0], at[1], at[2]
        ));
        return true;
    }
    if on(loops) {
        game.audio.play_button_click();
        f.update = !f.update;
        f.label = if f.update { ON } else { OFF };
        if let Some(block) = command_block_mut(&mut game.world, pos) {
            block.update_last_execution = f.update;
        }
        let value = if f.update { "1b" } else { "0b" };
        game.send_command(&format!(
            "data merge block {} {} {} {{\"UpdateLastExecution\":{value}}}",
            at[0], at[1], at[2]
        ));
        return true;
    }
    false
}

/// A key while the name box has the focus; Enter and Escape stay the screen's.
pub(super) fn key(
    game: &mut Game<'_>,
    key: KeyCode,
    shortcut: Option<horizon_client::clipboard::EditShortcut>,
    text: Option<&str>,
) -> bool {
    if matches!(key, KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter) {
        return false;
    }
    let ctrl = game.has_control_down_with_quirk();
    let shift = game.has_shift_down();
    let types_text = game.types_text();
    let mut guard = fields();
    let Some(f) = guard.as_mut().filter(|f| f.name.focused) else { return false };
    if let Some(shortcut) = shortcut {
        f.name.shortcut(shortcut, &mut game.clipboard);
    } else if !f.name.key(key, ctrl, shift) && types_text {
        insert(f, text.unwrap_or(""));
    }
    true
}

fn insert(f: &mut Fields, typed: &str) {
    let allowed: String = typed.chars().filter(|&c| c != '\u{a7}' && c >= ' ' && c != '\u{7f}').collect();
    if !allowed.is_empty() {
        f.name.insert_text(&allowed);
    }
}

pub(super) fn typed(typed: &str) -> bool {
    let mut guard = fields();
    let Some(f) = guard.as_mut().filter(|f| f.name.focused) else { return false };
    insert(f, typed);
    true
}
