// SPDX-License-Identifier: GPL-3.0-only
//! Native smooth-scrolling adapter for non-chat `ui::EditBox`, `ui::Caret`, and
//! menu `screen_draw::TextField` widgets across Horizon 26.3 screens.
use super::{Game, HudAtlas, HudBatch, Screen};
use horizon_client::{
    creative::Creative,
    game_rules_screen::RulesScreen,
    graphics_style, multiplayer,
    options_ui::{FocusId, OptionsUi, Page},
    pack_screen::Focus as PackFocus,
    preedit,
    screen_draw::{Measure, TextField},
    text::Text,
    title::{Mode as TitleMode, Title},
    ui::{self, EditBox},
};
use smooth_scrolling_core::{
    settings,
    text_input::{TextInputMotion, clicked_room},
    touchpad,
};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    time::{Duration, Instant},
};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};

const TAG_CREATIVE: u8 = 1;
const TAG_LANGUAGE: u8 = 2;
const TAG_VIDEO: u8 = 3;
const TAG_CONTROLS: u8 = 4;
const TAG_KEY_BINDS: u8 = 5;
const TAG_MOD_BROWSER: u8 = 6;
const TAG_ANVIL: u8 = 7;
const TAG_SHELL_GRAPHICS: u8 = 8;
const TAG_SHELL_EXTRAS: u8 = 9;
const TAG_SHELL_CONTROLLER: u8 = 10;
const TAG_SHELL_SHADERS: u8 = 11;
const TAG_PACKS: u8 = 12;
const TAG_PACK_BROWSER: u8 = 13;
const TAG_MODS: u8 = 14;
const TAG_RECIPE_BOOK: u8 = 15;
const TAG_DEBUG_OPTIONS: u8 = 16;
const TAG_SOCIAL: u8 = 17;
const TAG_COMMAND_PREVIOUS: u8 = 18;
const TAG_TITLE_CARET: u8 = 19;
const TAG_GAME_RULES: u8 = 20;
const TAG_BLOCK_EDITOR: u8 = 21;

struct FieldSpec<'a> {
    value: &'a str,
    cursor: usize,
    highlight: usize,
    native_display: usize,
    max_length: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    bordered: bool,
    centered: bool,
    focused: bool,
    blink_ms: u64,
    color: u32,
    invert_highlight: bool,
    suggestion: Option<&'a str>,
}

impl<'a> FieldSpec<'a> {
    fn from_edit_box(field: &'a EditBox, focused: bool, atlas: &HudAtlas) -> Self {
        let (native_display, blink_ms) = field.clone().view_state(atlas);
        let color = if field.editable {
            field.text_color
        } else {
            field.text_color_uneditable
        };
        Self {
            value: &field.value,
            cursor: field.cursor,
            highlight: field.highlight,
            native_display,
            max_length: field.max_length,
            x: field.x,
            y: field.y,
            width: field.width,
            height: field.height,
            bordered: field.bordered,
            centered: field.centered,
            focused,
            blink_ms,
            color,
            invert_highlight: field.invert_highlighted_text_color,
            suggestion: field.suggestion.as_deref(),
        }
    }

    fn from_text_field(
        field: &'a TextField,
        focused: bool,
        blink_ms: u64,
        pos_override: Option<(i32, i32)>,
    ) -> Self {
        let (x, y) = pos_override.unwrap_or((field.x, field.y));
        Self {
            value: &field.value,
            cursor: field.cursor,
            highlight: field.highlight,
            native_display: field.display,
            max_length: field.max_length,
            x: x as f32,
            y: y as f32,
            width: field.width as f32,
            height: field.height as f32,
            bordered: field.bordered,
            centered: false,
            focused,
            blink_ms,
            color: horizon_client::hud_layout::abgr(field.text_color as u32),
            invert_highlight: true,
            suggestion: field.suggestion.as_deref(),
        }
    }

    fn inner_width(&self) -> f32 {
        if self.bordered { self.width - 8.0 } else { self.width }
    }

    fn text_x(&self) -> f32 {
        if self.bordered { self.x + 4.0 } else { self.x }
    }

    fn text_y(&self) -> f32 {
        if self.bordered {
            self.y + ((self.height - 8.0) / 2.0).floor()
        } else {
            self.y
        }
    }
}

#[derive(Default)]
struct BoxState {
    key: Option<(usize, u8)>,
    motion: TextInputMotion,
    value: String,
    cursor: usize,
    highlight: usize,
    last: Option<Instant>,
    first: usize,
    offset: f32,
    pending_display: Option<(usize, u8, usize)>,
    pending_click: Option<((usize, u8), usize, usize)>,
}

thread_local! {
    static BOX: RefCell<BoxState> = RefCell::default();
    static CREATIVE_SPAN: Cell<(Option<usize>, Option<usize>)> = const { Cell::new((None, None)) };
    static ANVIL_START: Cell<Option<usize>> = const { Cell::new(None) };
    static HORIZONTAL: Cell<f64> = const { Cell::new(0.0) };
}

fn prefix(value: &str, chars: usize) -> &str {
    &value[..value.char_indices().nth(chars).map_or(value.len(), |(byte, _)| byte)]
}

fn measured_prefix(atlas: &HudAtlas, value: &str, chars: usize) -> u32 {
    atlas.font.width(prefix(value, chars)).round().max(0.0) as u32
}

fn options_tag(page: Page) -> Option<u8> {
    match page {
        Page::Language => Some(TAG_LANGUAGE),
        Page::Video => Some(TAG_VIDEO),
        Page::Controls => Some(TAG_CONTROLS),
        Page::KeyBinds => Some(TAG_KEY_BINDS),
        Page::ModBrowser => Some(TAG_MOD_BROWSER),
        _ => None,
    }
}

fn options_box(options: &OptionsUi) -> Option<(u8, &EditBox, bool)> {
    if options.resource_error.is_some() {
        return None;
    }
    let tag = options_tag(options.page())?;
    let field = if tag == TAG_LANGUAGE {
        &options.language_search
    } else {
        &options.settings_search
    };
    let focused = field.focused || options.focus == Some(FocusId::Search);
    Some((tag, field, focused))
}

fn options_box_mut(options: &mut OptionsUi) -> Option<(u8, &mut EditBox)> {
    if options.resource_error.is_some() {
        return None;
    }
    let tag = options_tag(options.page())?;
    let field = if tag == TAG_LANGUAGE {
        &mut options.language_search
    } else {
        &mut options.settings_search
    };
    Some((tag, field))
}

fn options_shell_box(options: &OptionsUi) -> Option<(u8, &EditBox)> {
    if options.resource_error.is_some() {
        return None;
    }
    match options.page() {
        Page::Extras => Some((TAG_SHELL_EXTRAS, &options.extras.search)),
        Page::Graphics | Page::GraphicsAdvanced | Page::GraphicsHdr => {
            Some((TAG_SHELL_GRAPHICS, &options.graphics.search))
        }
        Page::Controller | Page::PadBinds => {
            Some((TAG_SHELL_CONTROLLER, &options.controller.search))
        }
        Page::ControllerRadial => Some((TAG_SHELL_CONTROLLER, &options.radial.search)),
        Page::ControllerRadialPick => Some((TAG_SHELL_CONTROLLER, &options.radial_pick.search)),
        Page::ShaderPacks | Page::ShaderOptions => {
            Some((TAG_SHELL_SHADERS, &options.shader.search))
        }
        Page::PackOptions => Some((TAG_SHELL_SHADERS, &options.pack_options.search)),
        _ => None,
    }
}

fn options_shell_box_mut(options: &mut OptionsUi) -> Option<(u8, &mut EditBox)> {
    if options.resource_error.is_some() {
        return None;
    }
    match options.page() {
        Page::Extras => Some((TAG_SHELL_EXTRAS, &mut options.extras.search)),
        Page::Graphics | Page::GraphicsAdvanced | Page::GraphicsHdr => {
            Some((TAG_SHELL_GRAPHICS, &mut options.graphics.search))
        }
        Page::Controller | Page::PadBinds => {
            Some((TAG_SHELL_CONTROLLER, &mut options.controller.search))
        }
        Page::ControllerRadial => Some((TAG_SHELL_CONTROLLER, &mut options.radial.search)),
        Page::ControllerRadialPick => Some((TAG_SHELL_CONTROLLER, &mut options.radial_pick.search)),
        Page::ShaderPacks | Page::ShaderOptions => {
            Some((TAG_SHELL_SHADERS, &mut options.shader.search))
        }
        Page::PackOptions => Some((TAG_SHELL_SHADERS, &mut options.pack_options.search)),
        _ => None,
    }
}

fn pack_browser_search_pos(width: i32) -> (i32, i32) {
    let total = 200 + 4 + 56;
    let left = 60 + 16;
    (((width - total) / 2).max(left), 5)
}

fn options_text_field(
    options: &OptionsUi,
) -> Option<(u8, &TextField, bool, u64, Option<(i32, i32)>)> {
    if options.resource_error.is_some() {
        return None;
    }
    let blink = options.pack_focus.elapsed().as_millis() as u64;
    match options.page() {
        Page::Packs => {
            let pack = options.pack_screen.as_ref()?;
            if pack.confirm.is_some() {
                return None;
            }
            if pack.browser.is_some() {
                let pos = pack_browser_search_pos(pack.width);
                Some((
                    TAG_PACK_BROWSER,
                    &pack.browser_search,
                    pack.browser_search.focused,
                    0,
                    Some(pos),
                ))
            } else {
                let focused = pack.search.focused || pack.focus == PackFocus::Search;
                Some((TAG_PACKS, &pack.search, focused, blink, None))
            }
        }
        Page::Mods => {
            let mods = options.mods_screen.as_ref()?;
            Some((TAG_MODS, &mods.search, mods.search.focused, blink, None))
        }
        _ => None,
    }
}

fn options_text_field_mut(options: &mut OptionsUi) -> Option<(u8, &mut TextField)> {
    if options.resource_error.is_some() {
        return None;
    }
    match options.page() {
        Page::Packs => {
            let pack = options.pack_screen.as_mut()?;
            if pack.confirm.is_some() {
                return None;
            }
            if pack.browser.is_some() {
                let (qx, qy) = pack_browser_search_pos(pack.width);
                pack.browser_search.x = qx;
                pack.browser_search.y = qy;
                Some((TAG_PACK_BROWSER, &mut pack.browser_search))
            } else {
                Some((TAG_PACKS, &mut pack.search))
            }
        }
        Page::Mods => {
            let mods = options.mods_screen.as_mut()?;
            Some((TAG_MODS, &mut mods.search))
        }
        _ => None,
    }
}

fn recipe_box<'a>(game: &'a Game<'_>) -> Option<&'a EditBox> {
    if game.screen != Screen::Inventory || game.spectator() || game.recipe_ui.overlay.is_some() {
        return None;
    }
    let book = game.active_book()?;
    if !game.book_open(book) {
        return None;
    }
    game.recipe_ui.search.as_ref()
}

fn recipe_box_mut<'a>(game: &'a mut Game<'_>) -> Option<&'a mut EditBox> {
    if game.screen != Screen::Inventory || game.spectator() || game.recipe_ui.overlay.is_some() {
        return None;
    }
    let book = game.active_book()?;
    if !game.book_open(book) {
        return None;
    }
    game.recipe_ui.search.as_mut()
}

fn title_has_active_caret(title: &Title) -> bool {
    if title.preparing || title.rules.try_borrow().map_or(true, |r| r.is_some()) {
        return false;
    }
    match &title.mode {
        TitleMode::Select { .. } => title.search_focused,
        TitleMode::Edit { focused, .. } => *focused,
        TitleMode::Create { focus, .. } => *focus <= 1,
        TitleMode::Multiplayer(
            multiplayer::Screen::Edit { .. }
            | multiplayer::Screen::Direct { .. }
            | multiplayer::Screen::Friend { .. }
            | multiplayer::Screen::Page(_),
        ) => true,
        TitleMode::Realms(_) => true,
        TitleMode::CreateFlat { flat, .. } => flat.share_focused,
        TitleMode::CreateBuffet { buffet, .. } => buffet.query_focused,
        _ => false,
    }
}

fn caret_key(caret: &ui::Caret) -> Option<(usize, u8)> {
    let (name, idx) = caret.field?;
    Some((name.as_ptr().addr() ^ idx.wrapping_mul(0x9e37_79b9), TAG_TITLE_CARET))
}

impl BoxState {
    fn reset_if_tag(&mut self, min_tag: u8, max_tag: u8) {
        if self.key.is_some_and(|(_, tag)| (min_tag..=max_tag).contains(&tag)) {
            let pending = self.pending_click;
            *self = Self {
                pending_click: pending,
                ..Self::default()
            };
        }
    }

    fn ensure_owner(&mut self, key: (usize, u8), spec: &FieldSpec<'_>, atlas: &HudAtlas) {
        let now = Instant::now();
        let expired = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) > Duration::from_millis(500));
        if self.key == Some(key) && !expired {
            return;
        }
        let pending = self.pending_click;
        *self = Self {
            key: Some(key),
            value: spec.value.to_owned(),
            cursor: spec.cursor,
            highlight: spec.highlight,
            last: Some(now),
            first: spec.native_display,
            pending_click: pending,
            ..Self::default()
        };
        self.motion.snap_to(measured_prefix(atlas, spec.value, spec.native_display));
    }

    fn sync_edits(&mut self, spec: &FieldSpec<'_>, atlas: &HudAtlas) {
        if self.value == spec.value && self.cursor == spec.cursor && self.highlight == spec.highlight {
            return;
        }
        let options = settings::current().text_input;
        let target_pos = if self.value != spec.value || self.cursor != spec.cursor {
            spec.cursor
        } else {
            spec.highlight
        };
        if options.custom_cursor_update {
            let cursor_px = measured_prefix(atlas, spec.value, target_pos);
            let width = atlas.font.width(spec.value).round().max(0.0) as u32;
            self.motion
                .cursor_moved(cursor_px, spec.inner_width().max(0.0) as u32, width, options);
        } else {
            self.motion
                .sync_host_display(measured_prefix(atlas, spec.value, spec.native_display));
        }
        self.value.clear();
        self.value.push_str(spec.value);
        self.cursor = spec.cursor;
        self.highlight = spec.highlight;
    }
}

pub fn capture(game: &Game<'_>, event: &WindowEvent) {
    HORIZONTAL.set(0.0);
    if game.pad_synthetic_input() {
        return;
    }
    let eligible = game.title.is_some()
        || matches!(
            game.screen,
            Screen::Creative
                | Screen::Options
                | Screen::Inventory
                | Screen::DebugOptions
                | Screen::Social
                | Screen::CommandBlock
                | Screen::WorldOptions
                | Screen::BlockEditor
        );
    if !eligible {
        return;
    }
    let WindowEvent::MouseWheel { delta, .. } = event else { return };
    let raw = match delta {
        MouseScrollDelta::LineDelta(x, _) => f64::from(*x),
        MouseScrollDelta::PixelDelta(position) => position.x / 30.0,
    };
    let amount = if game.settings.discrete_scroll {
        horizon_client::mouse::java_signum(raw)
    } else {
        raw
    };
    HORIZONTAL.set(amount * f64::from(game.settings.mouse_wheel_sensitivity));
}

fn apply_wheel_spec(
    key: (usize, u8),
    spec: &FieldSpec<'_>,
    atlas: &HudAtlas,
    horizontal: f64,
    vertical: f64,
) -> bool {
    if preedit::composing()
        || spec.centered
        || !horizontal.is_finite()
        || !vertical.is_finite()
        || (horizontal == 0.0 && vertical == 0.0)
    {
        return false;
    }
    BOX.with_borrow_mut(|state| {
        state.ensure_owner(key, spec, atlas);
        state.sync_edits(spec, atlas);
        let width = atlas.font.width(spec.value).round().max(0.0) as u32;
        let options = settings::current().text_input;
        state
            .motion
            .scroll(horizontal, vertical, width, touchpad::event_is_touchpad(), options);
        touchpad::set_wheel_accepted(width > 0 && options.pixels_per_notch != 0.0);
        true
    })
}

fn apply_wheel(
    key: (usize, u8),
    field: &EditBox,
    atlas: &HudAtlas,
    horizontal: f64,
    vertical: f64,
) -> bool {
    let spec = FieldSpec::from_edit_box(field, field.focused, atlas);
    apply_wheel_spec(key, &spec, atlas, horizontal, vertical)
}

pub fn creative_wheel(game: &Game<'_>, horizontal: f64, vertical: f64) -> bool {
    if game.screen != Screen::Creative || !game.creative_screen.tab().search {
        return false;
    }
    let field = &game.creative_screen.search;
    if !ui::hovered(game.cursor, field.x, field.y, 80.0, 9.0) {
        return false;
    }
    apply_wheel(
        (std::ptr::from_ref(field).addr(), TAG_CREATIVE),
        field,
        &game.gui.atlas,
        horizontal,
        vertical,
    )
}

pub fn options_wheel(game: &Game<'_>, vertical: f32) -> bool {
    let horizontal = HORIZONTAL.replace(0.0);
    if game.screen != Screen::Options || game.pad_stick_scroll() {
        return false;
    }
    options_wheel_xy(game, horizontal, f64::from(vertical))
}

fn options_wheel_xy(game: &Game<'_>, horizontal: f64, vertical: f64) -> bool {
    if let Some((tag, field, _)) = options_box(&game.ui.options) {
        if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
            return apply_wheel(
                (std::ptr::from_ref(field).addr(), tag),
                field,
                &game.gui.atlas,
                horizontal,
                vertical,
            );
        }
        return false;
    }
    if let Some((tag, field)) = options_shell_box(&game.ui.options) {
        let Some([rx, ry, rw, rh]) = field.frame else { return false };
        if ui::hovered(game.cursor, rx, ry, rw, rh) {
            return apply_wheel(
                (std::ptr::from_ref(field).addr(), tag),
                field,
                &game.gui.atlas,
                horizontal,
                vertical,
            );
        }
        return false;
    }
    if let Some((tag, field, focused, blink, pos)) = options_text_field(&game.ui.options) {
        let spec = FieldSpec::from_text_field(field, focused, blink, pos);
        if ui::hovered(game.cursor, spec.x, spec.y, spec.width, spec.height) {
            return apply_wheel_spec(
                (std::ptr::from_ref(field).addr(), tag),
                &spec,
                &game.gui.atlas,
                horizontal,
                vertical,
            );
        }
    }
    false
}

pub fn anvil_wheel(game: &Game<'_>, horizontal: f64, vertical: f64) -> bool {
    if game.screen != Screen::Inventory {
        return false;
    }
    let Some(station) = game.station.as_ref() else { return false };
    if station.kind != super::stations::Kind::Anvil {
        return false;
    }
    let field = &station.rename;
    let w = if field.width > 0.0 { field.width } else { 103.0 };
    let h = if field.height > 0.0 { field.height } else { 12.0 };
    if !ui::hovered(game.cursor, field.x, field.y, w, h) {
        return false;
    }
    apply_wheel(
        (std::ptr::from_ref(field).addr(), TAG_ANVIL),
        field,
        &game.gui.atlas,
        horizontal,
        vertical,
    )
}

pub fn recipe_wheel(game: &Game<'_>, horizontal: f64, vertical: f64) -> bool {
    let Some(field) = recipe_box(game) else { return false };
    if !ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
        return false;
    }
    apply_wheel(
        (std::ptr::from_ref(field).addr(), TAG_RECIPE_BOOK),
        field,
        &game.gui.atlas,
        horizontal,
        vertical,
    )
}

pub fn debug_options_wheel(game: &Game<'_>, vertical: f32) -> bool {
    let horizontal = HORIZONTAL.replace(0.0);
    if game.screen != Screen::DebugOptions || game.pad_stick_scroll() {
        return false;
    }
    let Some(s) = game.debug_options.as_ref() else { return false };
    let field = &s.search;
    if !ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
        return false;
    }
    apply_wheel(
        (std::ptr::from_ref(field).addr(), TAG_DEBUG_OPTIONS),
        field,
        &game.gui.atlas,
        horizontal,
        f64::from(vertical),
    )
}

pub fn social_wheel(game: &Game<'_>, vertical: f32) -> bool {
    let horizontal = HORIZONTAL.replace(0.0);
    if game.screen != Screen::Social || game.pad_stick_scroll() {
        return false;
    }
    let field = &game.social.search;
    if !ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
        return false;
    }
    apply_wheel(
        (std::ptr::from_ref(field).addr(), TAG_SOCIAL),
        field,
        &game.gui.atlas,
        horizontal,
        f64::from(vertical),
    )
}

pub fn command_previous_wheel(game: &Game<'_>, vertical: f32) -> bool {
    let horizontal = HORIZONTAL.replace(0.0);
    if game.screen != Screen::CommandBlock {
        return false;
    }
    let Some(s) = game.command_block_screen.as_ref() else { return false };
    let field = &s.previous;
    if field.value.is_empty()
        || !ui::hovered(game.cursor, field.x, field.y, field.width, field.height)
    {
        return false;
    }
    apply_wheel(
        (std::ptr::from_ref(field).addr(), TAG_COMMAND_PREVIOUS),
        field,
        &game.gui.atlas,
        horizontal,
        f64::from(vertical),
    )
}

fn rules_wheel(rules: &RulesScreen, cursor: (f32, f32), atlas: &HudAtlas, h: f64, v: f64) -> bool {
    if rules.confirm {
        return false;
    }
    if ui::hovered(cursor, rules.search.x, rules.search.y, rules.search.width, rules.search.height) {
        return apply_wheel(
            (std::ptr::from_ref(&rules.search).addr(), TAG_GAME_RULES),
            &rules.search,
            atlas,
            h,
            v,
        );
    }
    for (_, b) in &rules.numbers {
        if b.width > 0.0 && ui::hovered(cursor, b.x, b.y, b.width, b.height) {
            return apply_wheel(
                (std::ptr::from_ref(b).addr(), TAG_GAME_RULES),
                b,
                atlas,
                h,
                v,
            );
        }
    }
    false
}

pub fn world_options_wheel(game: &Game<'_>, vertical: f32) -> bool {
    let horizontal = HORIZONTAL.replace(0.0);
    if game.screen != Screen::WorldOptions || game.pad_stick_scroll() {
        return false;
    }
    let Some(o) = game.world_options.as_ref() else { return false };
    let Some(rules) = o.rules.as_ref() else { return false };
    rules_wheel(rules, game.cursor, &game.gui.atlas, horizontal, f64::from(vertical))
}

pub fn before_window_event(game: &mut Game<'_>, event: &WindowEvent) {
    end_screen_frame(game);
    if game.title.is_none() {
        match event {
            WindowEvent::MouseWheel { delta, .. }
                if game.screen == Screen::BlockEditor && !game.pad_synthetic_input() =>
            {
                let (raw_x, raw_y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (f64::from(*x), f64::from(*y)),
                    MouseScrollDelta::PixelDelta(p) => (p.x / 30.0, p.y / 30.0),
                };
                let discrete = game.settings.discrete_scroll;
                let sens = f64::from(game.settings.mouse_wheel_sensitivity);
                let scale = |v: f64| {
                    (if discrete { horizon_client::mouse::java_signum(v) } else { v }) * sens
                };
                let (hx, vy) = (scale(raw_x), scale(raw_y));
                let cursor = game.cursor;
                let atlas = &game.gui.atlas;
                if let Some(screen) = game.block_editor.as_mut() {
                    for edit in screen.editor.edits().iter() {
                        if edit.width > 0.0
                            && ui::hovered(cursor, edit.x, edit.y, edit.width, edit.height)
                        {
                            apply_wheel(
                                (std::ptr::from_ref(edit).addr(), TAG_BLOCK_EDITOR),
                                edit,
                                atlas,
                                hx,
                                vy,
                            );
                            break;
                        }
                    }
                }
                return;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                match game.screen {
                    Screen::Inventory => begin_recipe_click(game, false),
                    Screen::DebugOptions | Screen::Social | Screen::WorldOptions => {
                        begin_screen_click(game);
                    }
                    Screen::BlockEditor => begin_block_editor_click(game),
                    _ => {}
                }
                return;
            }
            _ => {}
        }
    }
    title_event(game, event);
}

pub fn after_mouse_button(game: &mut Game<'_>, button: i32, pressed: bool) {
    if !pressed || button != 0 {
        return;
    }
    let Some(tag) = BOX.with_borrow(|state| state.pending_click.map(|(k, _, _)| k.1)) else {
        return;
    };
    if game.title.is_some() && matches!(tag, TAG_TITLE_CARET | TAG_GAME_RULES) {
        end_title_mouse(game);
        return;
    }
    match tag {
        TAG_RECIPE_BOOK => end_recipe_click(game),
        TAG_DEBUG_OPTIONS | TAG_SOCIAL | TAG_GAME_RULES => end_screen_click(game),
        TAG_BLOCK_EDITOR => end_block_editor_click(game),
        _ => {}
    }
}

pub fn title_event(game: &mut Game<'_>, event: &WindowEvent) {
    if !game.title_input_active() || game.screen != Screen::Playing || game.prompt_open() {
        return;
    }
    match event {
        WindowEvent::MouseWheel { delta, .. } if !game.pad_synthetic_input() => {
            let (raw_x, raw_y) = match delta {
                MouseScrollDelta::LineDelta(x, y) => (f64::from(*x), f64::from(*y)),
                MouseScrollDelta::PixelDelta(p) => (p.x / 30.0, p.y / 30.0),
            };
            let discrete = game.settings.discrete_scroll;
            let sens = f64::from(game.settings.mouse_wheel_sensitivity);
            let scale = |v: f64| {
                (if discrete { horizon_client::mouse::java_signum(v) } else { v }) * sens
            };
            let (hx, vy) = (scale(raw_x), scale(raw_y));
            let Some(title) = game.title.as_ref() else { return };
            if let Ok(rules_ref) = title.rules.try_borrow()
                && let Some(rules) = rules_ref.as_ref()
            {
                rules_wheel(rules, game.cursor, &game.gui.atlas, hx, vy);
                return;
            }
            if !title_has_active_caret(title) {
                return;
            }
            if let Ok(caret) = title.caret.try_borrow()
                && let Some(key) = caret_key(&caret)
            {
                let field = &caret.edit;
                if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
                    apply_wheel(key, field, &game.gui.atlas, hx, vy);
                }
            }
        }
        WindowEvent::MouseInput {
            state: ElementState::Pressed,
            button: MouseButton::Left,
            ..
        } => {
            BOX.with_borrow_mut(|state| state.pending_click = None);
            if preedit::composing() {
                return;
            }
            let Some(title) = game.title.as_ref() else { return };
            if let Ok(rules_ref) = title.rules.try_borrow()
                && let Some(rules) = rules_ref.as_ref()
            {
                record_rules_click(rules, game.cursor, &game.gui.atlas);
                return;
            }
            if !title_has_active_caret(title) {
                return;
            }
            if let Ok(caret) = title.caret.try_borrow()
                && let Some(key) = caret_key(&caret)
            {
                let field = &caret.edit;
                if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
                    record_box_click(key, field, &game.gui.atlas, game.cursor.0);
                }
            }
        }
        _ => {}
    }
}

pub fn end_title_mouse(game: &mut Game<'_>) {
    let Some((key, pos, first)) = BOX.with_borrow_mut(|state| state.pending_click.take()) else {
        return;
    };
    let shift = game.has_shift_down();
    let Some(title) = game.title.as_mut() else { return };
    if key.1 == TAG_GAME_RULES {
        if let Some(rules) = title.rules.get_mut() {
            apply_rules_click(rules, key.0, pos, first, shift);
        }
        return;
    }
    if key.1 == TAG_TITLE_CARET {
        title.edit_focused_text_field(|edit| {
            apply_editbox_click(edit, pos, first, shift);
        });
    }
}

pub fn post_scroll(game: &Game<'_>, scroll: [f64; 2]) {
    HORIZONTAL.set(0.0);
    if scroll[1] != 0.0 || scroll[0] == 0.0 {
        return;
    }
    match game.screen {
        Screen::Creative => {
            creative_wheel(game, scroll[0], 0.0);
        }
        Screen::Inventory => {
            if !anvil_wheel(game, scroll[0], 0.0) {
                recipe_wheel(game, scroll[0], 0.0);
            }
        }
        Screen::Options => {
            options_wheel_xy(game, scroll[0], 0.0);
        }
        Screen::DebugOptions => {
            if let Some(s) = game.debug_options.as_ref()
                && ui::hovered(game.cursor, s.search.x, s.search.y, s.search.width, s.search.height)
            {
                apply_wheel(
                    (std::ptr::from_ref(&s.search).addr(), TAG_DEBUG_OPTIONS),
                    &s.search,
                    &game.gui.atlas,
                    scroll[0],
                    0.0,
                );
            }
        }
        Screen::Social => {
            let field = &game.social.search;
            if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
                apply_wheel(
                    (std::ptr::from_ref(field).addr(), TAG_SOCIAL),
                    field,
                    &game.gui.atlas,
                    scroll[0],
                    0.0,
                );
            }
        }
        Screen::CommandBlock => {
            if let Some(s) = game.command_block_screen.as_ref()
                && !s.previous.value.is_empty()
                && ui::hovered(
                    game.cursor,
                    s.previous.x,
                    s.previous.y,
                    s.previous.width,
                    s.previous.height,
                )
            {
                apply_wheel(
                    (std::ptr::from_ref(&s.previous).addr(), TAG_COMMAND_PREVIOUS),
                    &s.previous,
                    &game.gui.atlas,
                    scroll[0],
                    0.0,
                );
            }
        }
        Screen::WorldOptions => {
            if let Some(o) = game.world_options.as_ref()
                && let Some(rules) = o.rules.as_ref()
            {
                rules_wheel(rules, game.cursor, &game.gui.atlas, scroll[0], 0.0);
            }
        }
        _ => {}
    }
}

fn click_index_spec(
    key: (usize, u8),
    value: &str,
    text_x: f32,
    atlas: &HudAtlas,
    cursor_x: f32,
) -> Option<(usize, usize)> {
    if preedit::composing() {
        return None;
    }
    BOX.with_borrow(|state| {
        if state.key != Some(key) || state.value != value {
            return None;
        }
        let first = state.first.min(ui::char_len(value));
        let rest = &value[prefix(value, first).len()..];
        let room = clicked_room(cursor_x, state.offset, text_x);
        Some((first + atlas.font.fit(rest, room), first))
    })
}

fn record_box_click(key: (usize, u8), field: &EditBox, atlas: &HudAtlas, cursor_x: f32) {
    if let Some((pos, first)) = click_index_spec(key, &field.value, field.text_x(), atlas, cursor_x) {
        BOX.with_borrow_mut(|state| state.pending_click = Some((key, pos, first)));
    }
}

fn record_rules_click(rules: &RulesScreen, cursor: (f32, f32), atlas: &HudAtlas) {
    if rules.confirm {
        return;
    }
    if ui::hovered(cursor, rules.search.x, rules.search.y, rules.search.width, rules.search.height) {
        let key = (std::ptr::from_ref(&rules.search).addr(), TAG_GAME_RULES);
        record_box_click(key, &rules.search, atlas, cursor.0);
        return;
    }
    for (_, b) in &rules.numbers {
        if b.width > 0.0 && ui::hovered(cursor, b.x, b.y, b.width, b.height) {
            let key = (std::ptr::from_ref(b).addr(), TAG_GAME_RULES);
            record_box_click(key, b, atlas, cursor.0);
            return;
        }
    }
}

fn apply_editbox_click(field: &mut EditBox, pos: usize, first: usize, shift: bool) {
    if !shift && field.cursor != field.highlight {
        return;
    }
    field.set_cursor(pos, shift);
    field.set_scroll(first);
}

fn apply_rules_click(rules: &mut RulesScreen, addr: usize, pos: usize, first: usize, shift: bool) {
    if std::ptr::from_ref(&rules.search).addr() == addr && rules.search.focused {
        apply_editbox_click(&mut rules.search, pos, first, shift);
        return;
    }
    for (_, b) in &mut rules.numbers {
        if std::ptr::from_ref(b).addr() == addr && b.focused {
            apply_editbox_click(b, pos, first, shift);
            return;
        }
    }
}

pub fn creative_click(game: &mut Game<'_>, ox: f32, oy: f32) -> bool {
    if !game.creative_screen.tab().search || preedit::composing() {
        return false;
    }
    let (x, y, w, h) = (ox + 82.0, oy + 6.0, 80.0, 9.0);
    if !ui::hovered(game.cursor, x, y, w, h) {
        return false;
    }
    let shift = game.modifiers.shift_key();
    let field = &mut game.creative_screen.search;
    field.x = x;
    field.y = y;
    field.width = w;
    let key = (std::ptr::from_ref(&*field).addr(), TAG_CREATIVE);
    let Some((pos, first)) =
        click_index_spec(key, &field.value, field.text_x(), &game.gui.atlas, game.cursor.0)
    else {
        return false;
    };
    field.set_cursor(pos, shift);
    field.set_scroll(first);
    true
}

pub fn anvil_click(game: &mut Game<'_>, ox: f32, oy: f32) -> bool {
    if game.screen != Screen::Inventory
        || preedit::composing()
        || !game.station.as_ref().is_some_and(|s| s.kind == super::stations::Kind::Anvil)
    {
        return false;
    }
    let (x, y, w, h) = (ox + 62.0, oy + 24.0, 103.0, 12.0);
    if !ui::hovered(game.cursor, x, y, w, h) {
        return false;
    }
    let shift = game.has_shift_down();
    let Some(station) = game.station.as_mut() else { return false };
    let field = &mut station.rename;
    field.x = x;
    field.y = y;
    field.width = w;
    let key = (std::ptr::from_ref(&*field).addr(), TAG_ANVIL);
    let Some((pos, first)) =
        click_index_spec(key, &field.value, field.text_x(), &game.gui.atlas, game.cursor.0)
    else {
        return false;
    };
    field.set_cursor(pos, shift);
    field.set_scroll(first);
    true
}

pub fn begin_options_mouse(game: &Game<'_>, pressed: bool, right: bool) {
    BOX.with_borrow_mut(|state| state.pending_click = None);
    if !pressed || right || game.screen != Screen::Options || preedit::composing() {
        return;
    }
    if let Some((tag, field, _)) = options_box(&game.ui.options) {
        if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
            record_box_click((std::ptr::from_ref(field).addr(), tag), field, &game.gui.atlas, game.cursor.0);
        }
        return;
    }
    if let Some((tag, field)) = options_shell_box(&game.ui.options) {
        if let Some([rx, ry, rw, rh]) = field.frame
            && ui::hovered(game.cursor, rx, ry, rw, rh)
        {
            record_box_click((std::ptr::from_ref(field).addr(), tag), field, &game.gui.atlas, game.cursor.0);
        }
        return;
    }
    if let Some((tag, field, focused, blink, pos)) = options_text_field(&game.ui.options) {
        let spec = FieldSpec::from_text_field(field, focused, blink, pos);
        if ui::hovered(game.cursor, spec.x, spec.y, spec.width, spec.height) {
            let key = (std::ptr::from_ref(field).addr(), tag);
            if let Some((idx, first)) =
                click_index_spec(key, spec.value, spec.text_x(), &game.gui.atlas, game.cursor.0)
            {
                BOX.with_borrow_mut(|state| state.pending_click = Some((key, idx, first)));
            }
        }
    }
}

pub fn end_options_mouse(game: &mut Game<'_>) {
    let Some((key, pos, first)) = BOX.with_borrow_mut(|state| state.pending_click.take()) else {
        return;
    };
    if game.screen != Screen::Options {
        return;
    }
    let shift = game.has_shift_down();
    if (TAG_LANGUAGE..=TAG_MOD_BROWSER).contains(&key.1) {
        let focused_search = game.ui.options.focus == Some(FocusId::Search);
        if let Some((current_tag, field)) = options_box_mut(&mut game.ui.options)
            && current_tag == key.1
            && (field.focused || focused_search)
        {
            apply_editbox_click(field, pos, first, false);
        }
        return;
    }
    if (TAG_SHELL_GRAPHICS..=TAG_SHELL_SHADERS).contains(&key.1) {
        if let Some((current_tag, field)) = options_shell_box_mut(&mut game.ui.options)
            && current_tag == key.1
        {
            field.set_cursor(pos, shift);
            field.set_scroll(first);
        }
        return;
    }
    if matches!(key.1, TAG_PACKS | TAG_PACK_BROWSER | TAG_MODS) {
        let m = Measure(&game.gui.atlas.font);
        if let Some((current_tag, field)) = options_text_field_mut(&mut game.ui.options)
            && current_tag == key.1
        {
            if field.cursor == field.highlight {
                field.move_cursor_to(&m, pos, false);
                field.display = first.min(field.value.chars().count());
            }
        }
    }
}

pub fn begin_recipe_click(game: &Game<'_>, right: bool) {
    BOX.with_borrow_mut(|state| state.pending_click = None);
    if right || preedit::composing() {
        return;
    }
    let Some(field) = recipe_box(game) else { return };
    if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
        record_box_click(
            (std::ptr::from_ref(field).addr(), TAG_RECIPE_BOOK),
            field,
            &game.gui.atlas,
            game.cursor.0,
        );
    }
}

pub fn end_recipe_click(game: &mut Game<'_>) {
    let Some((key, pos, first)) = BOX.with_borrow_mut(|state| state.pending_click.take()) else {
        return;
    };
    if key.1 != TAG_RECIPE_BOOK {
        return;
    }
    if let Some(field) = recipe_box_mut(game)
        && field.focused
    {
        apply_editbox_click(field, pos, first, false);
    }
}

pub fn begin_screen_click(game: &Game<'_>) {
    BOX.with_borrow_mut(|state| state.pending_click = None);
    if preedit::composing() {
        return;
    }
    match game.screen {
        Screen::DebugOptions => {
            if let Some(s) = game.debug_options.as_ref()
                && ui::hovered(game.cursor, s.search.x, s.search.y, s.search.width, s.search.height)
            {
                record_box_click(
                    (std::ptr::from_ref(&s.search).addr(), TAG_DEBUG_OPTIONS),
                    &s.search,
                    &game.gui.atlas,
                    game.cursor.0,
                );
            }
        }
        Screen::Social => {
            let field = &game.social.search;
            if ui::hovered(game.cursor, field.x, field.y, field.width, field.height) {
                record_box_click(
                    (std::ptr::from_ref(field).addr(), TAG_SOCIAL),
                    field,
                    &game.gui.atlas,
                    game.cursor.0,
                );
            }
        }
        Screen::WorldOptions => {
            if let Some(o) = game.world_options.as_ref()
                && let Some(rules) = o.rules.as_ref()
            {
                record_rules_click(rules, game.cursor, &game.gui.atlas);
            }
        }
        _ => {}
    }
}

pub fn end_screen_click(game: &mut Game<'_>) {
    let Some((key, pos, first)) = BOX.with_borrow_mut(|state| state.pending_click.take()) else {
        return;
    };
    let shift = game.has_shift_down();
    match (game.screen, key.1) {
        (Screen::DebugOptions, TAG_DEBUG_OPTIONS) => {
            if let Some(s) = game.debug_options.as_mut()
                && s.search.focused
            {
                apply_editbox_click(&mut s.search, pos, first, shift);
            }
        }
        (Screen::Social, TAG_SOCIAL) => {
            apply_editbox_click(&mut game.social.search, pos, first, shift);
        }
        (Screen::WorldOptions, TAG_GAME_RULES) => {
            if let Some(o) = game.world_options.as_mut()
                && let Some(rules) = o.rules.as_mut()
            {
                apply_rules_click(rules, key.0, pos, first, shift);
            }
        }
        _ => {}
    }
}

pub fn begin_block_editor_click(game: &mut Game<'_>) {
    BOX.with_borrow_mut(|state| state.pending_click = None);
    if preedit::composing() || game.screen != Screen::BlockEditor {
        return;
    }
    let cursor = game.cursor;
    let atlas = &game.gui.atlas;
    let Some(screen) = game.block_editor.as_mut() else { return };
    for edit in screen.editor.edits() {
        if edit.width > 0.0 && ui::hovered(cursor, edit.x, edit.y, edit.width, edit.height) {
            record_box_click(
                (std::ptr::from_ref(&*edit).addr(), TAG_BLOCK_EDITOR),
                edit,
                atlas,
                cursor.0,
            );
            return;
        }
    }
}

pub fn end_block_editor_click(game: &mut Game<'_>) {
    let Some((key, pos, first)) = BOX.with_borrow_mut(|state| state.pending_click.take()) else {
        return;
    };
    if game.screen != Screen::BlockEditor || key.1 != TAG_BLOCK_EDITOR {
        return;
    }
    let Some(screen) = game.block_editor.as_mut() else { return };
    for (i, edit) in screen.editor.edits().iter_mut().enumerate() {
        if std::ptr::from_ref(&*edit).addr() == key.0 && screen.focus == Some(i) {
            apply_editbox_click(edit, pos, first, false);
            return;
        }
    }
}

fn step_spec(key: (usize, u8), spec: &FieldSpec<'_>, atlas: &HudAtlas) -> Option<(usize, f32)> {
    BOX.with_borrow_mut(|state| {
        if preedit::composing() || spec.centered {
            *state = BoxState {
                key: Some(key),
                value: spec.value.to_owned(),
                cursor: spec.cursor,
                highlight: spec.highlight,
                last: Some(Instant::now()),
                first: spec.native_display,
                pending_click: state.pending_click,
                ..BoxState::default()
            };
            state
                .motion
                .snap_to(measured_prefix(atlas, spec.value, spec.native_display));
            return None;
        }
        state.ensure_owner(key, spec, atlas);
        if spec.value.is_empty() && !spec.focused {
            state.motion.snap_to(0);
            state.value.clear();
            state.cursor = spec.cursor;
            state.highlight = spec.highlight;
            state.first = 0;
            state.offset = 0.0;
            state.last = Some(Instant::now());
            state.pending_display = Some((key.0, key.1, 0));
            return None;
        }
        let now = Instant::now();
        let elapsed = state
            .last
            .map(|last| now.saturating_duration_since(last))
            .unwrap_or_default();
        state.last = Some(now);
        state.sync_edits(spec, atlas);
        let options = settings::current().text_input;
        let limit = state.motion.frame(elapsed.as_secs_f32() * 20.0, options);
        let total_width = atlas.font.width(spec.value).round().max(0.0) as u32;
        state.first = atlas.font.fit(spec.value, limit.min(total_width) as f32);
        let before = prefix(spec.value, state.first);
        state.offset = state
            .motion
            .draw_offset(atlas.font.width(before).round().max(0.0) as u32);
        state.pending_display = Some((key.0, key.1, state.first));
        let rest = &spec.value[before.len()..];
        let overflows_right =
            state.first + atlas.font.fit(rest, spec.inner_width()) < ui::char_len(spec.value);
        if state.first == spec.native_display && state.offset.abs() < 0.01 && !overflows_right {
            return None;
        }
        Some((state.first, state.offset))
    })
}

fn splice_inner_spec(
    batch: &mut HudBatch,
    range: Range<usize>,
    spec: &FieldSpec<'_>,
    atlas: &HudAtlas,
    first: usize,
    offset: f32,
    clip_y: Option<(f32, f32)>,
) {
    let old_start = range.start;
    let old_end = range.end as u32;
    let tail = batch.vertices.split_off(range.end);
    let mut later_blends = Vec::new();
    for (r, blend) in &mut batch.blends {
        if r.end > old_end {
            later_blends.push((r.start.max(old_end)..r.end, *blend));
        }
        r.end = r.end.min(old_start as u32);
    }
    batch.blends.retain(|(r, _)| !r.is_empty());
    batch.vertices.truncate(old_start);

    let color = spec.color;
    let total_chars = ui::char_len(spec.value);
    let first = first.min(total_chars);
    let rest = &spec.value[prefix(spec.value, first).len()..];
    let inner = spec.inner_width();
    let base_len = atlas.font.fit(rest, inner);
    let shown_len = if first + base_len >= total_chars || base_len == 0 {
        base_len
    } else {
        let mut first_char = [0u8; 4];
        let first_str = rest.chars().next().map_or("", |c| c.encode_utf8(&mut first_char));
        let first_w = atlas.font.width(first_str);
        let after = &rest[prefix(rest, base_len).len()..];
        let extra = atlas.font.fit(after, first_w);
        let total = base_len + extra;
        total + usize::from(first + total < total_chars)
    };
    let displayed = prefix(rest, shown_len);
    let rel_cursor = spec.cursor as isize - first as isize;
    let on_screen = rel_cursor >= 0 && (rel_cursor as usize) <= shown_len;
    let caret = spec.focused && (spec.blink_ms / 300).is_multiple_of(2);
    let show_cursor = caret && on_screen;

    let (tx, ty) = (spec.text_x(), spec.text_y());
    let mut draw_x = tx;
    if !displayed.is_empty() {
        let half = if on_screen { rel_cursor as usize } else { shown_len };
        let head = Text::literal(prefix(displayed, half));
        batch.text_styled(atlas, &head, draw_x, ty, color, true);
        draw_x += atlas.font.width_text(&head) + 1.0;
    }
    let insert = spec.cursor < total_chars || ui::utf16_len(spec.value) >= spec.max_length;
    let mut cursor_x = draw_x;
    if !on_screen {
        cursor_x = if rel_cursor > 0 {
            tx + inner - offset.min(0.0)
        } else {
            tx - offset.max(0.0)
        };
    } else if insert {
        cursor_x -= 1.0;
        draw_x -= 1.0;
    }
    if !displayed.is_empty() && on_screen && (rel_cursor as usize) < shown_len {
        let tail_text = Text::literal(&displayed[prefix(displayed, rel_cursor as usize).len()..]);
        batch.text_styled(atlas, &tail_text, draw_x, ty, color, true);
    }
    if !insert && let Some(s) = spec.suggestion {
        batch.text(
            atlas,
            s,
            cursor_x - 1.0,
            ty,
            horizon_client::hud::rgba(128, 128, 128, 255),
            true,
        );
    }
    let rel_highlight =
        (spec.highlight as isize - first as isize).clamp(0, shown_len as isize) as usize;
    if rel_highlight as isize != rel_cursor {
        let hx = tx + atlas.font.width(prefix(displayed, rel_highlight));
        let right = tx + inner - offset.min(0.0);
        let (x0, x1) = (cursor_x.min(right), (hx - 1.0).min(right));
        let (a, b) = (x0.min(x1), x0.max(x1));
        batch.text_highlight(atlas, (a, ty - 1.0, b - a, 11.0), spec.invert_highlight);
    }
    if show_cursor {
        if insert {
            batch.fill(atlas, cursor_x, ty - 1.0, 1.0, 11.0, color);
        } else {
            batch.text(atlas, "_", cursor_x, ty, color, true);
        }
    }
    for vertex in &mut batch.vertices[old_start..] {
        vertex.pos[0] += offset;
    }
    let (mut y0, mut y1) = (ty - 10.0, ty + 10.0);
    if let Some((min_y, max_y)) = clip_y {
        y0 = y0.max(min_y);
        y1 = y1.min(max_y);
    }
    batch.clip_since(old_start, tx, y0, tx + inner, y1);
    if settings::current().mask_debug {
        batch.fill(atlas, tx, y0, inner, (y1 - y0).max(0.0), 0x32ff_ff00);
    }
    if spec.focused {
        preedit::report_caret((cursor_x + offset).clamp(tx, tx + inner), ty, 10.0);
    }

    let new_end = batch.vertices.len() as u32;
    batch.vertices.extend(tail);
    for (r, blend) in later_blends {
        batch.blends.push((new_end + r.start - old_end..new_end + r.end - old_end, blend));
    }
    if batch.blur_at >= old_end {
        batch.blur_at = new_end + batch.blur_at - old_end;
    }
}

fn find_pattern_backwards(batch: &HudBatch, pattern: &HudBatch) -> Option<usize> {
    let pat_len = pattern.vertices.len();
    let end = batch.vertices.len();
    if pat_len == 0 || end < pat_len {
        return None;
    }
    let mut pos = end - pat_len;
    loop {
        if batch.vertices[pos..pos + pat_len]
            .iter()
            .zip(&pattern.vertices)
            .all(|(a, b)| a.pos == b.pos && a.uv == b.uv)
        {
            return Some(pos);
        }
        if pos < 6 {
            return None;
        }
        pos -= 6;
    }
}

fn find_bordered_inner_range(
    batch: &HudBatch,
    atlas: &HudAtlas,
    spec: &FieldSpec<'_>,
) -> Option<Range<usize>> {
    let sprite = if spec.focused {
        "gui/sprites/widget/text_field_highlighted"
    } else {
        "gui/sprites/widget/text_field"
    };
    let mut border = HudBatch::scratch([1, 1]);
    ui::nine_slice(
        &mut border,
        atlas,
        sprite,
        spec.x,
        spec.y,
        spec.width,
        spec.height,
        u32::MAX,
    );
    let border_pos = find_pattern_backwards(batch, &border)?;
    let inner_start = border_pos + border.vertices.len();
    let ty = spec.text_y();
    let quads = batch.vertices[inner_start..]
        .chunks_exact(6)
        .take_while(|quad| {
            quad.iter().all(|v| {
                v.pos[0] >= spec.x + 2.0
                    && v.pos[0] <= spec.x + spec.width + 3.0
                    && v.pos[1] >= ty - 2.0
                    && v.pos[1] <= ty + 12.0
            })
        })
        .count();
    Some(inner_start..inner_start + quads * 6)
}

fn find_shell_inner_range(
    batch: &HudBatch,
    atlas: &HudAtlas,
    field: &EditBox,
    spec: &FieldSpec<'_>,
) -> Option<Range<usize>> {
    let [rx, ry, _, rh] = field.frame?;
    let mut well = HudBatch::scratch([1, 1]);
    graphics_style::well(&mut well, atlas, [rx, ry, graphics_style::CONTROL_W, rh]);
    let well_pos = find_pattern_backwards(batch, &well)?;
    let inner_start = well_pos + well.vertices.len();
    let quads = batch.vertices[inner_start..]
        .chunks_exact(6)
        .take_while(|quad| {
            quad.iter().all(|v| {
                v.pos[0] >= spec.x - 1.5
                    && v.pos[0] <= spec.x + spec.width + 2.0
                    && v.pos[1] >= spec.y - 1.5
                    && v.pos[1] <= spec.y + 11.5
            })
        })
        .count();
    Some(inner_start..inner_start + quads * 6)
}

fn paint_bordered_spec(
    key: (usize, u8),
    spec: &FieldSpec<'_>,
    atlas: &HudAtlas,
    batch: &mut HudBatch,
    clip_y: Option<(f32, f32)>,
) {
    let Some(range) = find_bordered_inner_range(batch, atlas, spec) else {
        return;
    };
    if let Some((first, offset)) = step_spec(key, spec, atlas) {
        splice_inner_spec(batch, range, spec, atlas, first, offset, clip_y);
    } else if settings::current().mask_debug {
        let (mut y0, mut y1) = (spec.text_y() - 10.0, spec.text_y() + 10.0);
        if let Some((min_y, max_y)) = clip_y {
            y0 = y0.max(min_y);
            y1 = y1.min(max_y);
        }
        batch.fill(
            atlas,
            spec.text_x(),
            y0,
            spec.inner_width(),
            (y1 - y0).max(0.0),
            0x32ff_ff00,
        );
    }
}

fn paint_rules_screen(rules: &RulesScreen, atlas: &HudAtlas, batch: &mut HudBatch) -> Option<(usize, usize)> {
    if rules.confirm {
        return None;
    }
    let active_addr = BOX.with_borrow(|s| s.key.filter(|k| k.1 == TAG_GAME_RULES).map(|k| k.0));
    if let Some((_, b)) = rules
        .numbers
        .iter()
        .find(|(_, b)| b.focused || Some(std::ptr::from_ref(b).addr()) == active_addr)
        .filter(|(_, b)| b.focused || rules.numbers.iter().all(|(_, o)| !o.focused) && !rules.search.focused)
    {
        let spec = FieldSpec::from_edit_box(b, b.focused, atlas);
        let key = (std::ptr::from_ref(b).addr(), TAG_GAME_RULES);
        paint_bordered_spec(key, &spec, atlas, batch, Some((57.0, batch.height - 33.0)));
    } else {
        let spec = FieldSpec::from_edit_box(&rules.search, rules.search.focused, atlas);
        let key = (std::ptr::from_ref(&rules.search).addr(), TAG_GAME_RULES);
        paint_bordered_spec(key, &spec, atlas, batch, None);
    }
    BOX.with_borrow_mut(|s| {
        s.pending_display
            .take_if(|(_, tag, _)| *tag == TAG_GAME_RULES)
            .map(|(addr, _, first)| (addr, first))
    })
}

fn apply_rules_scroll(rules: &mut RulesScreen, addr: usize, first: usize) {
    if std::ptr::from_ref(&rules.search).addr() == addr {
        rules.search.set_scroll(first);
        return;
    }
    for (_, b) in &mut rules.numbers {
        if std::ptr::from_ref(b).addr() == addr {
            b.set_scroll(first);
            return;
        }
    }
}

pub fn begin_creative_frame(game: &Game<'_>) {
    CREATIVE_SPAN.set((None, None));
    if !game.creative_screen.tab().search {
        BOX.with_borrow_mut(|state| state.reset_if_tag(TAG_CREATIVE, TAG_CREATIVE));
    }
}

pub fn mark_creative_background(game: &Game<'_>, batch: &HudBatch) {
    if game.screen == Screen::Creative && game.creative_screen.tab().search {
        CREATIVE_SPAN.set((Some(batch.vertices.len()), None));
    }
}

pub fn mark_creative_slots(game: &Game<'_>, batch: &HudBatch) {
    if game.screen == Screen::Creative && game.creative_screen.tab().search {
        let (bg, slot) = CREATIVE_SPAN.get();
        if bg.is_some() && slot.is_none() {
            CREATIVE_SPAN.set((bg, Some(batch.vertices.len())));
        }
    }
}

pub fn end_creative_frame(game: &mut Game<'_>, batch: &mut HudBatch) {
    if game.screen == Screen::Inventory {
        if let Some((_, _, first)) = BOX.with_borrow_mut(|s| {
            s.pending_display.take_if(|(_, tag, _)| *tag == TAG_RECIPE_BOOK)
        }) && let Some(field) = recipe_box_mut(game)
        {
            field.set_scroll(first);
        }
        return;
    }
    let (Some(bg_end), Some(slot_end)) = CREATIVE_SPAN.take() else { return };
    if game.screen != Screen::Creative || !game.creative_screen.tab().search {
        return;
    }
    if bg_end > slot_end || slot_end > batch.vertices.len() {
        return;
    }
    let (ox, oy) = batch.centered_origin(Creative::WIDTH, Creative::HEIGHT);
    let title = game.creative_tab_title(game.creative_screen.tab());
    let mut tmp = HudBatch::scratch([1, 1]);
    tmp.text(&game.gui.atlas, &title, ox + 8.0, oy + 6.0, u32::MAX, false);
    let title_verts = tmp.vertices.len();

    let first_header = batch.vertices[bg_end..slot_end]
        .chunks_exact(6)
        .position(|quad| quad.iter().all(|v| v.pos[1] >= oy + 4.0 && v.pos[1] <= oy + 18.0))
        .map(|quad_idx| bg_end + quad_idx * 6);
    let search_start = first_header.map_or(slot_end, |idx| (idx + title_verts).min(slot_end));
    let field = &game.creative_screen.search;
    let spec = FieldSpec::from_edit_box(field, true, &game.gui.atlas);
    let key = (std::ptr::from_ref(field).addr(), TAG_CREATIVE);
    if let Some((first, offset)) = step_spec(key, &spec, &game.gui.atlas) {
        splice_inner_spec(batch, search_start..slot_end, &spec, &game.gui.atlas, first, offset, None);
    } else if settings::current().mask_debug {
        batch.fill(
            &game.gui.atlas,
            spec.text_x(),
            spec.text_y() - 10.0,
            spec.inner_width(),
            20.0,
            0x32ff_ff00,
        );
    }
    if let Some((_, _, first)) = BOX.with_borrow_mut(|s| {
        s.pending_display.take_if(|(_, tag, _)| *tag == TAG_CREATIVE)
    }) {
        game.creative_screen.search.set_scroll(first);
    }
}

pub fn paint_screen_foreground(game: &Game<'_>, batch: &mut HudBatch) {
    if game.screen == Screen::Playing && let Some(title) = game.title.as_ref() {
        if let Ok(mut rules_opt) = title.rules.try_borrow_mut()
            && let Some(rules) = rules_opt.as_mut()
        {
            if let Some((addr, first)) = paint_rules_screen(rules, &game.gui.atlas, batch) {
                apply_rules_scroll(rules, addr, first);
            }
            return;
        }
        if !title_has_active_caret(title) {
            BOX.with_borrow_mut(|s| s.reset_if_tag(TAG_TITLE_CARET, TAG_TITLE_CARET));
            return;
        }
        if let Ok(mut caret) = title.caret.try_borrow_mut()
            && let Some(key) = caret_key(&caret)
        {
            let spec = FieldSpec::from_edit_box(&caret.edit, caret.edit.focused, &game.gui.atlas);
            paint_bordered_spec(key, &spec, &game.gui.atlas, batch, None);
            if let Some((_, _, first)) = BOX.with_borrow_mut(|s| {
                s.pending_display.take_if(|(_, tag, _)| *tag == TAG_TITLE_CARET)
            }) {
                caret.edit.set_scroll(first);
            }
        }
        return;
    }

    match game.screen {
        Screen::Options => {
            if let Some((tag, field, focused)) = options_box(&game.ui.options) {
                let spec = FieldSpec::from_edit_box(field, focused, &game.gui.atlas);
                paint_bordered_spec(
                    (std::ptr::from_ref(field).addr(), tag),
                    &spec,
                    &game.gui.atlas,
                    batch,
                    None,
                );
                return;
            }
            if let Some((tag, field)) = options_shell_box(&game.ui.options) {
                let spec = FieldSpec::from_edit_box(field, field.focused, &game.gui.atlas);
                let Some(range) = find_shell_inner_range(batch, &game.gui.atlas, field, &spec)
                else {
                    return;
                };
                let key = (std::ptr::from_ref(field).addr(), tag);
                if let Some((first, offset)) = step_spec(key, &spec, &game.gui.atlas) {
                    splice_inner_spec(batch, range, &spec, &game.gui.atlas, first, offset, None);
                } else if settings::current().mask_debug {
                    batch.fill(
                        &game.gui.atlas,
                        spec.text_x(),
                        spec.text_y() - 10.0,
                        spec.inner_width(),
                        20.0,
                        0x32ff_ff00,
                    );
                }
                return;
            }
            if let Some((tag, field, focused, blink, pos)) = options_text_field(&game.ui.options) {
                let spec = FieldSpec::from_text_field(field, focused, blink, pos);
                paint_bordered_spec(
                    (std::ptr::from_ref(field).addr(), tag),
                    &spec,
                    &game.gui.atlas,
                    batch,
                    None,
                );
                return;
            }
            BOX.with_borrow_mut(|state| state.reset_if_tag(TAG_LANGUAGE, TAG_MODS));
        }
        Screen::Inventory => {
            if let Some(field) = recipe_box(game) {
                let spec = FieldSpec::from_edit_box(field, field.focused, &game.gui.atlas);
                paint_bordered_spec(
                    (std::ptr::from_ref(field).addr(), TAG_RECIPE_BOOK),
                    &spec,
                    &game.gui.atlas,
                    batch,
                    None,
                );
            } else {
                BOX.with_borrow_mut(|state| state.reset_if_tag(TAG_RECIPE_BOOK, TAG_RECIPE_BOOK));
            }
        }
        Screen::DebugOptions => {
            if let Some(s) = game.debug_options.as_ref() {
                let spec = FieldSpec::from_edit_box(&s.search, s.search.focused, &game.gui.atlas);
                paint_bordered_spec(
                    (std::ptr::from_ref(&s.search).addr(), TAG_DEBUG_OPTIONS),
                    &spec,
                    &game.gui.atlas,
                    batch,
                    None,
                );
            }
        }
        Screen::Social => {
            let field = &game.social.search;
            let spec = FieldSpec::from_edit_box(field, field.focused, &game.gui.atlas);
            paint_bordered_spec(
                (std::ptr::from_ref(field).addr(), TAG_SOCIAL),
                &spec,
                &game.gui.atlas,
                batch,
                None,
            );
        }
        Screen::CommandBlock => {
            if let Some(s) = game.command_block_screen.as_ref()
                && !s.previous.value.is_empty()
            {
                let spec = FieldSpec::from_edit_box(&s.previous, false, &game.gui.atlas);
                paint_bordered_spec(
                    (std::ptr::from_ref(&s.previous).addr(), TAG_COMMAND_PREVIOUS),
                    &spec,
                    &game.gui.atlas,
                    batch,
                    None,
                );
            }
        }
        Screen::WorldOptions => {
            if let Some(o) = game.world_options.as_ref()
                && let Some(rules) = o.rules.as_ref()
            {
                let _ = paint_rules_screen(rules, &game.gui.atlas, batch);
            }
        }
        _ => {}
    }
}

pub fn end_options_frame(game: &mut Game<'_>) {
    let Some((_, tag, first)) = BOX.with_borrow_mut(|state| state.pending_display.take()) else {
        return;
    };
    if game.screen != Screen::Options {
        return;
    }
    if (TAG_LANGUAGE..=TAG_MOD_BROWSER).contains(&tag) {
        if let Some((current, field)) = options_box_mut(&mut game.ui.options)
            && current == tag
        {
            field.set_scroll(first);
        }
    } else if (TAG_SHELL_GRAPHICS..=TAG_SHELL_SHADERS).contains(&tag) {
        if let Some((current, field)) = options_shell_box_mut(&mut game.ui.options)
            && current == tag
        {
            field.set_scroll(first);
        }
    } else if matches!(tag, TAG_PACKS | TAG_PACK_BROWSER | TAG_MODS)
        && let Some((current, field)) = options_text_field_mut(&mut game.ui.options)
        && current == tag
    {
        field.display = first.min(field.value.chars().count());
    }
}

pub fn end_screen_frame(game: &mut Game<'_>) {
    let Some((addr, tag, first)) = BOX.with_borrow_mut(|state| {
        state
            .pending_display
            .take_if(|(_, tag, _)| (TAG_DEBUG_OPTIONS..=TAG_GAME_RULES).contains(tag))
    }) else {
        return;
    };
    match (game.screen, tag) {
        (Screen::DebugOptions, TAG_DEBUG_OPTIONS) => {
            if let Some(s) = game.debug_options.as_mut() {
                s.search.set_scroll(first);
            }
        }
        (Screen::Social, TAG_SOCIAL) => {
            game.social.search.set_scroll(first);
        }
        (Screen::CommandBlock, TAG_COMMAND_PREVIOUS) => {
            if let Some(s) = game.command_block_screen.as_mut() {
                s.previous.set_scroll(first);
            }
        }
        (Screen::WorldOptions, TAG_GAME_RULES) => {
            if let Some(o) = game.world_options.as_mut()
                && let Some(rules) = o.rules.as_mut()
            {
                apply_rules_scroll(rules, addr, first);
            }
        }
        _ => {}
    }
}

pub fn end_block_editor_draw(game: &mut Game<'_>, batch: &mut HudBatch) {
    if game.screen != Screen::BlockEditor {
        BOX.with_borrow_mut(|s| s.reset_if_tag(TAG_BLOCK_EDITOR, TAG_BLOCK_EDITOR));
        return;
    }
    let atlas = &game.gui.atlas;
    let Some(screen) = game.block_editor.as_mut() else { return };
    let focus_idx = screen.focus;
    let edits = screen.editor.edits();
    let active_addr = BOX.with_borrow(|s| s.key.filter(|k| k.1 == TAG_BLOCK_EDITOR).map(|k| k.0));
    let target_idx = active_addr
        .and_then(|addr| edits.iter().position(|e| std::ptr::from_ref(e).addr() == addr))
        .filter(|&idx| {
            focus_idx.is_none_or(|f| {
                f == idx
                    || BOX.with_borrow(|s| {
                        s.motion.position() != s.motion.target()
                    })
            })
        })
        .or(focus_idx);
    let Some(idx) = target_idx else { return };
    let Some(edit) = edits.get_mut(idx) else { return };
    let focused = focus_idx == Some(idx);
    let spec = FieldSpec::from_edit_box(edit, focused, atlas);
    let key = (std::ptr::from_ref(&*edit).addr(), TAG_BLOCK_EDITOR);
    paint_bordered_spec(key, &spec, atlas, batch, None);
    if let Some((_, _, first)) = BOX.with_borrow_mut(|s| {
        s.pending_display.take_if(|(_, tag, _)| *tag == TAG_BLOCK_EDITOR)
    }) {
        edit.set_scroll(first);
    }
}

pub fn begin_anvil_draw(game: &Game<'_>, batch: &HudBatch) {
    ANVIL_START.set(None);
    if game.screen == Screen::Inventory
        && game.station.as_ref().is_some_and(|s| s.kind == super::stations::Kind::Anvil)
    {
        ANVIL_START.set(Some(batch.vertices.len()));
    } else {
        BOX.with_borrow_mut(|state| state.reset_if_tag(TAG_ANVIL, TAG_ANVIL));
    }
}

pub fn end_anvil_draw(game: &mut Game<'_>, batch: &mut HudBatch) {
    let Some(start) = ANVIL_START.take() else { return };
    if game.screen != Screen::Inventory || start > batch.vertices.len() {
        return;
    }
    let Some(station) = game
        .station
        .as_ref()
        .filter(|s| s.kind == super::stations::Kind::Anvil)
    else {
        return;
    };
    let field = &station.rename;
    let spec = FieldSpec::from_edit_box(field, true, &game.gui.atlas);
    let key = (std::ptr::from_ref(field).addr(), TAG_ANVIL);
    let end = batch.vertices.len();
    if let Some((first, offset)) = step_spec(key, &spec, &game.gui.atlas) {
        splice_inner_spec(batch, start..end, &spec, &game.gui.atlas, first, offset, None);
    } else if settings::current().mask_debug {
        batch.fill(
            &game.gui.atlas,
            spec.text_x(),
            spec.text_y() - 10.0,
            spec.inner_width(),
            20.0,
            0x32ff_ff00,
        );
    }
    if let Some((_, _, first)) =
        BOX.with_borrow_mut(|s| s.pending_display.take_if(|(_, tag, _)| *tag == TAG_ANVIL))
        && let Some(station) = game.station.as_mut()
    {
        station.rename.set_scroll(first);
    }
}
