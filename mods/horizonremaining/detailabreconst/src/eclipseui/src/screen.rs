//! `EclipseConfigScreen` with its `CategoryListWidget`, `OptionListWidget` and footer buttons, and the
//! two screens it opens. A mod keeps one `ConfigScreen` while its `mod_screen` is open and closes it
//! when [`ConfigScreen::is_closed`].

use mod_api::{ClientHost, DrawContext, Text};

use crate::color_picker::ColorPickerScreen;
use crate::confirmation;
use crate::gfx::{Dim, Gfx, LINE_HEIGHT, inside, tr};
use crate::theme;
use crate::widgets::{LEFT, OptionRow, PickerRequest};

const SIDEBAR_WIDTH: i32 = 120;
const PADDING: i32 = 8;
const HEADER_HEIGHT: i32 = 30;
const FOOTER_HEIGHT: i32 = 40;
const ITEM_HEIGHT: i32 = 24;
const SCROLLBAR_WIDTH: i32 = 6;

pub struct Category {
    name: Text,
    options: Vec<OptionRow>,
}

impl Category {
    pub fn new(name: Text) -> Self {
        Category { name, options: Vec::new() }
    }
    pub fn option(mut self, option: OptionRow) -> Self {
        self.options.push(option);
        self
    }
}

enum Sub {
    None,
    Picker(Box<ColorPickerScreen>, usize),
    Confirm,
}

pub struct ConfigScreen {
    title: Text,
    on_save: Box<dyn Fn()>,
    categories: Vec<Category>,
    current: usize,
    width: i32,
    height: i32,
    scroll: f64,
    target: f64,
    scrolling: bool,
    scrollbar_drag: i32,
    sub: Sub,
    closed: bool,
}

/// Save, Reset and Done.
fn footer(width: i32, height: i32) -> [Dim; 3] {
    let y = height - FOOTER_HEIGHT + (FOOTER_HEIGHT - 20) / 2;
    let done = width - PADDING - 80;
    [Dim::new(done - 16 - 160, y, 80, 20), Dim::new(done - 8 - 80, y, 80, 20), Dim::new(done, y, 80, 20)]
}

impl ConfigScreen {
    pub fn new(title: Text, on_save: impl Fn() + 'static) -> Self {
        ConfigScreen {
            title,
            on_save: Box::new(on_save),
            categories: Vec::new(),
            current: 0,
            width: 0,
            height: 0,
            scroll: 0.0,
            target: 0.0,
            scrolling: false,
            scrollbar_drag: 0,
            sub: Sub::None,
            closed: false,
        }
    }

    pub fn category(mut self, category: Category) -> Self {
        self.categories.push(category);
        self
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn category_dim(&self) -> Dim {
        Dim::new(0, HEADER_HEIGHT, SIDEBAR_WIDTH, self.height - FOOTER_HEIGHT - HEADER_HEIGHT)
    }

    fn list_dim(&self) -> Dim {
        Dim::new(
            SIDEBAR_WIDTH + PADDING,
            HEADER_HEIGHT,
            self.width - SIDEBAR_WIDTH - PADDING * 2,
            self.height - FOOTER_HEIGHT - HEADER_HEIGHT,
        )
    }

    fn options(&self) -> &[OptionRow] {
        self.categories.get(self.current).map_or(&[], |c| &c.options)
    }

    fn options_mut(&mut self) -> &mut [OptionRow] {
        self.categories.get_mut(self.current).map_or(&mut [], |c| &mut c.options)
    }

    /// `populateOptions`.
    fn populate(&mut self) {
        let list = self.list_dim();
        self.scroll = 0.0;
        self.target = 0.0;
        for (i, option) in self.options_mut().iter_mut().enumerate() {
            option.dim = Dim::new(list.x + 2, list.y + i as i32 * ITEM_HEIGHT, list.width - SCROLLBAR_WIDTH - 4, ITEM_HEIGHT - 2);
        }
    }

    fn content_height(&self) -> i32 {
        self.options().len() as i32 * ITEM_HEIGHT
    }

    fn max_scroll(&self) -> i32 {
        (self.content_height() - self.list_dim().height).max(0)
    }

    fn has_scrollbar(&self) -> bool {
        self.content_height() > self.list_dim().height
    }

    /// The scrollbar's left edge, thumb top and thumb height.
    fn thumb(&self) -> (i32, i32, i32) {
        let list = self.list_dim();
        let ratio = list.height as f32 / self.content_height() as f32;
        let height = 20.max((list.height as f32 * ratio) as i32);
        let max = self.max_scroll();
        let progress = if max > 0 { self.scroll as f32 / max as f32 } else { 0.0 };
        (list.limit_x() - SCROLLBAR_WIDTH - 1, list.y + ((list.height - height) as f32 * progress) as i32, height)
    }

    /// Moves option `i` to where the scroll puts it; false when it is out of sight.
    fn place(&mut self, i: usize) -> bool {
        let list = self.list_dim();
        let y = list.y + i as i32 * ITEM_HEIGHT - self.scroll as i32;
        if y + ITEM_HEIGHT < list.y || y > list.limit_y() {
            return false;
        }
        self.options_mut()[i].dim.y = y;
        true
    }

    pub fn tick(&mut self) {
        if let Sub::Picker(picker, _) = &mut self.sub {
            picker.tick();
        }
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], delta: f32) {
        let [w, h] = draw.size();
        let (width, height) = (w as i32, h as i32);
        if width != self.width || height != self.height {
            (self.width, self.height) = (width, height);
            self.populate();
        }
        let mouse = [mouse[0] as f64, mouse[1] as f64];
        let g = &mut Gfx { host, draw };
        match &self.sub {
            Sub::Picker(picker, _) => picker.render(g, width, height, mouse, delta),
            Sub::Confirm => confirmation::render(g, width, height, mouse),
            Sub::None => self.render_main(g, mouse),
        }
    }

    fn render_main(&mut self, g: &mut Gfx, mouse: [f64; 2]) {
        let (width, height) = (self.width, self.height);
        g.menu_background(width, height);
        g.fill(0, 0, width, height, 0x9000_0000);

        // `renderHeader`
        g.fill(0, 0, width, HEADER_HEIGHT, theme::BACKGROUND_SECONDARY);
        g.fill(0, HEADER_HEIGHT - 1, width, HEADER_HEIGHT, theme::DIVIDER);
        g.centered(&self.title, width / 2, (HEADER_HEIGHT - LINE_HEIGHT) / 2, theme::TEXT_PRIMARY);

        g.fill(0, height - FOOTER_HEIGHT, width, height, theme::BACKGROUND_SECONDARY);
        g.fill(0, height - FOOTER_HEIGHT, width, height - FOOTER_HEIGHT + 1, theme::DIVIDER);

        // `CategoryListWidget`
        let side = self.category_dim();
        g.rect(side.x, side.y, side.width, side.height, theme::CATEGORY_BACKGROUND);
        for (i, category) in self.categories.iter().enumerate() {
            let y = side.y + i as i32 * ITEM_HEIGHT;
            let selected = i == self.current;
            if selected {
                g.rect(side.x, y, side.width, ITEM_HEIGHT, theme::CATEGORY_SELECTED);
                g.rect(side.x, y, 3, ITEM_HEIGHT, theme::ACCENT_PRIMARY);
            } else if inside(mouse[0], mouse[1], side.x, y, side.width, ITEM_HEIGHT) {
                g.rect(side.x, y, side.width, ITEM_HEIGHT, theme::CATEGORY_HOVER);
            }
            let color = if selected { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY };
            g.text(&category.name, side.x + 4 + 3, y + (ITEM_HEIGHT - LINE_HEIGHT) / 2, color, false);
        }
        g.rect(side.limit_x() - 1, side.y, 1, side.height, theme::DIVIDER);

        // `OptionListWidget.renderWithoutOverlays`
        if self.scroll != self.target {
            self.scroll += 0.3f32 as f64 * (self.target - self.scroll);
            if (self.scroll - self.target).abs() < 0.5 {
                self.scroll = self.target;
            }
        }
        let list = self.list_dim();
        if g.scissor(list.x, list.y, list.limit_x(), list.limit_y()) {
            for i in 0..self.options().len() {
                if self.place(i) {
                    self.options_mut()[i].render(g, mouse);
                }
            }
            g.end_scissor();
        }
        if self.has_scrollbar() {
            let (x, y, thumb_height) = self.thumb();
            g.rect(x, list.y, SCROLLBAR_WIDTH, list.height, theme::SCROLLBAR_TRACK);
            let over = inside(mouse[0], mouse[1], x, y, SCROLLBAR_WIDTH, thumb_height);
            let color = if self.scrolling || over { theme::SCROLLBAR_THUMB_HOVER } else { theme::SCROLLBAR_THUMB };
            g.rect(x, y, SCROLLBAR_WIDTH, thumb_height, color);
        }

        for (dim, key) in footer(width, height).into_iter().zip(["eclipseui.button.save", "eclipseui.button.reset", "eclipseui.button.done"]) {
            let bg = if dim.contains(mouse[0], mouse[1]) { theme::BUTTON_BACKGROUND_HOVER } else { theme::BUTTON_BACKGROUND };
            g.rect(dim.x, dim.y, dim.width, dim.height, bg);
            g.frame(dim.x, dim.y, dim.width, dim.height, theme::BUTTON_BORDER);
            let label = tr(key);
            let w = g.width(&label);
            g.text(&label, dim.center_x() - w / 2, dim.center_y() - LINE_HEIGHT / 2, theme::TEXT_PRIMARY, false);
        }

        for option in self.options_mut() {
            option.render_overlay(g, mouse, height);
        }
        self.render_tooltip(g, mouse);
    }

    fn render_tooltip(&self, g: &mut Gfx, mouse: [f64; 2]) {
        let (mx, my) = (mouse[0] as i32, mouse[1] as i32);
        if self.options().iter().any(OptionRow::expanded) || mx < SIDEBAR_WIDTH || my < HEADER_HEIGHT || my > self.height - FOOTER_HEIGHT {
            return;
        }
        let Some(description) = self.options().iter().filter(|o| o.hovered).find_map(|o| o.description.as_ref()) else { return };
        let lines = g.split(description, 200);
        let h = lines.len() as i32 * (LINE_HEIGHT + 2);
        let w = 200;
        let x = (mx + 12).min(self.width - w - 4);
        let y = (my + 12).min(self.height - h - 4);
        g.fill(x - 3, y - 3, x + w + 3, y + h + 3, 0xF010_0010);
        g.fill(x - 4, y - 3, x - 3, y + h + 3, 0x5050_00FF);
        g.fill(x + w + 3, y - 3, x + w + 4, y + h + 3, 0x5028_007F);
        g.fill(x - 3, y - 4, x + w + 3, y - 3, 0x5050_00FF);
        g.fill(x - 3, y + h + 3, x + w + 3, y + h + 4, 0x5028_007F);
        for (i, line) in lines.iter().enumerate() {
            g.text(line, x, y + i as i32 * (LINE_HEIGHT + 2), 0xFFFF_FFFF, true);
        }
    }

    fn open_picker(&mut self, request: PickerRequest, option: usize) {
        self.sub = Sub::Picker(Box::new(ColorPickerScreen::new(request)), option);
    }

    /// Back from one of the two screens: `setScreen(this)` runs `init` again.
    fn back(&mut self) {
        if let Sub::Picker(picker, option) = std::mem::replace(&mut self.sub, Sub::None) {
            if let Some(option) = self.options_mut().get_mut(option) {
                option.modified |= picker.changed;
            }
        }
        self.populate();
    }

    /// `onClose`: only the shown category's options are asked whether they changed.
    fn close(&mut self) {
        if self.options().iter().any(|o| o.modified) {
            self.sub = Sub::Confirm;
        } else {
            self.closed = true;
        }
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, mouse: [f32; 2], button: i32) {
        let mouse = [mouse[0] as f64, mouse[1] as f64];
        let (width, height) = (self.width, self.height);
        match &mut self.sub {
            Sub::Picker(picker, _) => {
                if picker.mouse_clicked(width, height, mouse, button) {
                    self.back();
                }
                return;
            }
            Sub::Confirm => {
                match confirmation::clicked(host, width, height, mouse, button) {
                    Some(true) => self.closed = true,
                    Some(false) => self.back(),
                    None => {}
                }
                return;
            }
            Sub::None => {}
        }
        if self.category_dim().contains(mouse[0], mouse[1]) && button == LEFT {
            let index = (mouse[1] as i32 - HEADER_HEIGHT) / ITEM_HEIGHT;
            if (index as usize) < self.categories.len() {
                self.current = index as usize;
                self.populate();
                return;
            }
        }
        if self.list_dim().contains(mouse[0], mouse[1]) && self.list_clicked(host, mouse, button) {
            return;
        }
        let [save, reset, done] = footer(width, height);
        if button != LEFT {
            return;
        }
        if save.contains(mouse[0], mouse[1]) {
            (self.on_save)();
            for option in self.options_mut() {
                option.modified = false;
            }
        } else if reset.contains(mouse[0], mouse[1]) {
            for option in self.options_mut() {
                option.reset_to_default();
            }
        } else if done.contains(mouse[0], mouse[1]) {
            self.close();
        }
    }

    /// `OptionListWidget.onMouseClicked`.
    fn list_clicked(&mut self, host: &dyn ClientHost, mouse: [f64; 2], button: i32) -> bool {
        let width = |s: &str| if s.is_empty() { 0 } else { host.text_width(&Text::literal(s)).unwrap_or(0) };
        let height = self.height;
        let mut picker = None;
        if let Some(i) = self.options().iter().position(OptionRow::expanded) {
            let y = self.list_dim().y + i as i32 * ITEM_HEIGHT - self.scroll as i32;
            let option = &mut self.options_mut()[i];
            option.dim.y = y;
            if !option.expanded_click(mouse, button) {
                option.close_expanded();
            }
            return true;
        }
        if self.has_scrollbar() {
            let (x, thumb_y, _) = self.thumb();
            if mouse[0] >= x as f64 && mouse[0] < (x + SCROLLBAR_WIDTH) as f64 {
                self.scrolling = true;
                self.scrollbar_drag = mouse[1] as i32 - thumb_y;
                return true;
            }
        }
        for i in 0..self.options().len() {
            if !self.place(i) {
                continue;
            }
            if self.options_mut()[i].clicked(width, mouse, button, height, &mut picker) {
                for (j, other) in self.options_mut().iter_mut().enumerate() {
                    if j != i {
                        other.set_focused(false);
                    }
                }
                if let Some(request) = picker {
                    self.open_picker(request, i);
                }
                return true;
            }
        }
        for option in self.options_mut() {
            option.set_focused(false);
        }
        false
    }

    pub fn mouse_released(&mut self, button: i32) {
        match &mut self.sub {
            Sub::Picker(picker, _) => picker.mouse_released(),
            Sub::Confirm => {}
            Sub::None => {
                self.scrolling = false;
                for option in self.options_mut() {
                    option.released(button);
                }
            }
        }
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, mouse: [f32; 2]) {
        let mouse = [mouse[0] as f64, mouse[1] as f64];
        let (width, height) = (self.width, self.height);
        match &mut self.sub {
            Sub::Picker(picker, _) => picker.mouse_dragged(width, height, mouse),
            Sub::Confirm => {}
            Sub::None if self.scrolling => {
                let list = self.list_dim();
                let (_, _, thumb_height) = self.thumb();
                let track = list.height - thumb_height;
                let y = mouse[1] as i32 - self.scrollbar_drag - list.y;
                let progress = if track > 0 { (y as f32 / track as f32).clamp(0.0, 1.0) } else { 0.0 };
                self.target = (progress * self.max_scroll() as f32) as f64;
                self.scroll = self.target;
            }
            Sub::None => {
                let text_width = |s: &str| if s.is_empty() { 0 } else { host.text_width(&Text::literal(s)).unwrap_or(0) };
                for option in self.options_mut() {
                    if option.dragged(text_width, mouse[0]) {
                        break;
                    }
                }
            }
        }
    }

    pub fn mouse_scrolled(&mut self, mouse: [f32; 2], vertical: f64) {
        if matches!(self.sub, Sub::None) && self.list_dim().contains(mouse[0] as f64, mouse[1] as f64) && self.has_scrollbar() {
            self.target = (self.target - vertical * 20.0).clamp(0.0, self.max_scroll() as f64);
        }
    }

    /// `key` is vanilla's name (`key.keyboard.escape`).
    pub fn key_pressed(&mut self, key: &str) {
        let key = key.strip_prefix("key.keyboard.").unwrap_or(key);
        match &mut self.sub {
            Sub::Picker(picker, _) => {
                if picker.key_pressed(key) {
                    self.back();
                }
            }
            Sub::Confirm => {
                if key == "escape" {
                    self.back();
                }
            }
            Sub::None => {
                let mut picker = None;
                let mut opened = None;
                for (i, option) in self.options_mut().iter_mut().enumerate() {
                    if option.key_pressed(key, &mut picker) {
                        opened = Some(i);
                        break;
                    }
                }
                if let (Some(request), Some(i)) = (picker, opened) {
                    self.open_picker(request, i);
                } else if opened.is_none() && key == "escape" {
                    self.close();
                }
            }
        }
    }

    pub fn char_typed(&mut self, c: char) {
        if let Sub::Picker(picker, _) = &mut self.sub {
            picker.char_typed(c);
        }
    }
}
