//! Draws a screen over its own texture, in GUI pixels from its top left.

use mod_api::{DrawContext, GuiDraw, Identifier, Text};

/// The originals' colour for a screen's labels.
pub const LABEL: u32 = 0x40_4040;

pub struct Page<'a> {
    draw: &'a mut dyn DrawContext,
    origin: [f32; 2],
    texture: &'static str,
}

impl<'a> Page<'a> {
    /// Draws the `size` background of `texture` (`"<mod>:gui/<file>"`).
    pub fn new(
        draw: &'a mut dyn DrawContext,
        origin: [f32; 2],
        texture: &'static str,
        size: [f32; 2],
    ) -> Self {
        let mut page = Self {
            draw,
            origin,
            texture,
        };
        page.part([0.0, 0.0], [0.0, 0.0], size);
        page
    }

    /// As `new`, for a 512 by 512 sheet: the original draws those at half size.
    pub fn new_half(
        draw: &'a mut dyn DrawContext,
        origin: [f32; 2],
        texture: &'static str,
        size: [f32; 2],
    ) -> Self {
        let mut page = Self {
            draw,
            origin,
            texture,
        };
        page.half(texture, size);
        page
    }

    /// Lays the top left `size` of another 512 by 512 sheet over the page, at half size.
    pub fn half(&mut self, texture: &str, [w, h]: [f32; 2]) {
        let to = [self.origin[0], self.origin[1], w, h];
        self.draw
            .sprite(texture, [0.0, 0.0, w * 2.0, h * 2.0], to, None);
    }

    /// The `size` part of the texture at `from`, at `at`.
    pub fn part(&mut self, at: [f32; 2], from: [f32; 2], size: [f32; 2]) {
        self.sprite(self.texture, [from[0], from[1], size[0], size[1]], at, None);
    }

    /// The part `[x, y, w, h]` of any texture, at `at`.
    pub fn sprite(&mut self, texture: &str, part: [f32; 4], at: [f32; 2], rgb: Option<u32>) {
        let [_, _, w, h] = part;
        if w > 0.0 && h > 0.0 {
            let to = [self.origin[0] + at[0], self.origin[1] + at[1], w, h];
            let tint = rgb.map(|rgb| 0xFF00_0000 | rgb);
            if texture.ends_with(".png") {
                self.file(texture, part, to);
            } else {
                self.draw.sprite(texture, part, to, tint);
            }
        }
    }

    /// Part of one of the game's own screens (`minecraft:textures/gui/container/<name>.png`, 256 by 256).
    fn file(&mut self, texture: &str, [u, v, w, h]: [f32; 4], [x, y, ..]: [f32; 4]) {
        let Ok(id) = Identifier::parse(texture) else {
            return;
        };
        let draw = GuiDraw::Texture {
            id,
            x: x as i32,
            y: y as i32,
            w: w as i32,
            h: h as i32,
            uv: [u, v],
            src: [w as i32, h as i32],
            tex: [256, 256],
            color: 0xFFFF_FFFF,
        };
        if let Err(error) = self.draw.gui_paint_checked(&[draw]) {
            log::error!("{texture}: {error:?}");
        }
    }

    pub fn text(&mut self, text: &str, at: [f32; 2], rgb: u32) {
        let at = [self.origin[0] + at[0], self.origin[1] + at[1]];
        self.draw.text(text, at, 0xFF00_0000 | rgb, false);
    }

    /// A rectangle `[x, y, w, h]` of one colour.
    pub fn fill(&mut self, [x, y, w, h]: [f32; 4], argb: u32) {
        let to = [self.origin[0] + x, self.origin[1] + y, w, h];
        self.draw.fill(to, argb);
    }

    /// One of the game's own buttons.
    pub fn button(&mut self, [x, y, w, h]: [f32; 4], label: &str) {
        let to = [self.origin[0] + x, self.origin[1] + y, w, h];
        let drawn = self
            .draw
            .widget_button(to, &Text::literal(label), true, false);
        if let Err(error) = drawn {
            log::error!("button {label}: {error:?}");
        }
    }

    /// A line in the middle of a screen `width` wide.
    pub fn title(&mut self, text: &str, width: f32, y: f32) {
        let left = ((width - self.draw.text_width(text)) / 2.0).floor();
        self.text(text, [left, y], LABEL);
    }

    /// `height` pixels of a fluid, 16 wide, its foot at `foot`.
    pub fn fluid(&mut self, fluid: &str, foot: [f32; 2], height: f32) {
        let (sprite, rgb) = fluid_sprite(fluid);
        let mut done = 0.0;
        while done < height {
            let part = (height - done).min(16.0);
            done += part;
            let at = [foot[0], foot[1] - done];
            self.sprite(&sprite, [0.0, 16.0 - part, 16.0, part], at, rgb);
        }
    }
}

/// A fluid's still sprite and the colour it is shown in.
pub fn fluid_sprite(fluid: &str) -> (String, Option<u32>) {
    match fluid {
        "minecraft:water" => ("minecraft:block/water_still".to_string(), Some(0x3F_76E4)),
        _ => {
            let (space, name) = fluid.split_once(':').unwrap_or(("minecraft", fluid));
            (format!("{space}:block/{name}_still"), None)
        }
    }
}
