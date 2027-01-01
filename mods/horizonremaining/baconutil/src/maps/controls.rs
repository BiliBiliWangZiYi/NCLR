use super::*;

#[derive(Default, Clone, Copy)]
pub(super) enum Layer {
    #[default]
    Auto,
    Surface,
    Manual(i32),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Options,
    Grid,
    WaypointsButton,
    Closer,
    Further,
    Follow,
    LayerMode,
    Up,
    Down,
    Close,
}
use Action::*;

impl Action {
    fn icon(self) -> [u16; 11] {
        match self {
            Options => [112, 626, 1019, 910, 396, 1935, 396, 910, 1019, 626, 112],
            Grid => [
                2047, 1161, 1161, 2047, 1161, 1161, 1161, 2047, 1161, 1161, 2047,
            ],
            WaypointsButton => [252, 510, 903, 903, 903, 510, 252, 120, 48, 48, 0],
            Closer => [0, 32, 32, 32, 32, 1022, 32, 32, 32, 32, 0],
            Further => [0, 0, 0, 0, 0, 1022, 0, 0, 0, 0, 0],
            Follow => [32, 248, 292, 514, 514, 1571, 514, 514, 292, 248, 32],
            LayerMode => [0, 0, 112, 248, 508, 910, 1799, 1799, 1799, 1799, 0],
            Up => [0, 32, 112, 248, 476, 910, 32, 32, 32, 32, 0],
            Down => [0, 32, 32, 32, 32, 910, 476, 248, 112, 32, 0],
            Close => [0, 771, 903, 462, 252, 120, 252, 462, 903, 771, 0],
        }
    }
}

fn panel(draw: &mut dyn DrawContext, x: f32, y: f32, text: &str) {
    let tw = draw.text_width(text);
    draw.fill([x - 3., y - 2., tw + 6., 12.], 0xb0000000);
    draw.text(text, [x, y], 0xffffffff, true);
}

impl Atlas {
    fn buttons(&self) -> Vec<(Action, [f32; 4])> {
        let [_, _, width, height] = self.rect;
        let side = if height < 215. { 16. } else { 20. };
        let mut buttons = vec![
            (Options, [0., 0., side + 6., side + 6.]),
            (Close, [width - side, 0., side, side]),
        ];
        for (i, action) in [Closer, Further, Follow].into_iter().enumerate() {
            buttons.push((
                action,
                [width - side, height - (9 - i) as f32 * side, side, side],
            ));
        }
        if self.caves_allowed {
            buttons.push((LayerMode, [0., height - 2. * side, side, side]));
        }
        if self.caves_allowed && matches!(self.layer, Layer::Manual(_)) {
            buttons.push((Up, [0., height - 4. * side, side, side]));
            buttons.push((Down, [0., height - 3. * side, side, side]));
        }
        if self.options {
            buttons.push((Grid, [0., side + 6., side, side]));
            buttons.push((WaypointsButton, [0., 2. * side + 6., side, side]));
        }
        buttons
    }

    pub(super) fn button_at(&self, [mx, my]: [f32; 2]) -> Option<Action> {
        self.buttons()
            .into_iter()
            .find(|(_, [x, y, width, height])| {
                mx >= *x && mx < x + width && my >= *y && my < y + height
            })
            .map(|action| action.0)
    }

    pub(super) fn action(&mut self, action: Action) {
        self.drag = None;
        match action {
            Options => self.options ^= true,
            Grid => self.grid ^= true,
            WaypointsButton => self.hide_points ^= true,
            Closer => self.zoom = (self.zoom - 1).max(-4),
            Further => self.zoom = (self.zoom + 1).min(2),
            Follow => {
                self.follow ^= true;
                self.center = self.location;
            }
            Close => data().close = true,
            LayerMode | Up | Down if !self.caves_allowed => return,
            LayerMode => {
                self.layer = match self.layer {
                    Layer::Auto => Layer::Surface,
                    Layer::Surface => Layer::Manual(self.auto_top.unwrap_or(self.feet + 4)),
                    Layer::Manual(_) => Layer::Auto,
                }
            }
            Up | Down => {
                if let Layer::Manual(t) = &mut self.layer {
                    *t = (*t + if action == Up { 8 } else { -8 }).clamp(-60, 320);
                }
            }
        }
    }

    pub(super) fn controls(&self, draw: &mut dyn DrawContext, mouse: [f32; 2], pos: &str) {
        let [_, _, width, height] = self.rect;
        let dim = match self.dim.as_str() {
            "minecraft:overworld" => "Overworld",
            "minecraft:the_nether" => "The Nether",
            "minecraft:the_end" => "The End",
            other => other.trim_start_matches("minecraft:"),
        };
        let zoom = 2f32.powi(-self.zoom);
        let title = format!("{dim}  ({zoom}x)");
        let tx = (width - draw.text_width(&title)) / 2.;
        panel(draw, tx, 5., &title);
        let px = (width - draw.text_width(pos)) / 2.;
        panel(draw, px, height - 13., pos);
        let mode = match self.layer {
            Layer::Surface => "Surface".into(),
            Layer::Manual(t) => format!("Top Y: {t}"),
            Layer::Auto => self
                .auto_top
                .map_or_else(|| "Auto".into(), |t| format!("Auto  Top Y: {t}")),
        };
        panel(draw, 4., height - 13., &mode);
        if self.save_failed {
            panel(draw, 35., 23., "Can't save the map rn");
        }
        let hover = self.button_at(mouse);
        for (action, [x, y, side, _]) in self.buttons() {
            let active = match action {
                Options => self.options,
                Grid => self.grid,
                WaypointsButton => !self.hide_points,
                Follow => self.follow,
                LayerMode => self.band.is_some(),
                _ => false,
            };
            let over = hover == Some(action);
            draw.fill(
                [x, y, side, side],
                if over { 0xffffffff } else { 0xff040404 },
            );
            draw.fill([x + 1., y + 1., side - 2., side - 2.], 0xff373737);
            draw.fill([x + 1., y + 1., side - 3., side - 3.], 0xffbdbdbd);
            let (top_color, bottom_color) = if over {
                (0xff909cc4, 0xff555e90)
            } else if active {
                (0xff647e66, 0xff354a39)
            } else {
                (0xff818181, 0xff555555)
            };
            draw.fill_gradient(
                [x + 2., y + 2., side - 4., side - 4.],
                top_color,
                bottom_color,
            );
            let offset = ((side - 11.) / 2.).floor();
            for (row, bits) in action.icon().into_iter().enumerate() {
                for col in 0..11 {
                    if bits & (1 << col) != 0 {
                        let u = x + offset + col as f32;
                        let v = y + offset + row as f32;
                        draw.fill([u + 1., v + 1., 1., 1.], 0xff222222);
                        draw.fill([u, v, 1., 1.], if active { 0xffadff99 } else { 0xfff6f6f6 });
                    }
                }
            }
        }
        if let Some(action) = hover {
            let tip = match action {
                Options => "Map options",
                Grid => "Toggle grid",
                WaypointsButton => "Show or hide points",
                Closer => "Zoom in",
                Further => "Zoom out",
                Follow => {
                    if self.follow {
                        "Stop following"
                    } else {
                        "Follow me"
                    }
                }
                LayerMode => match self.layer {
                    Layer::Auto => "Show surface",
                    Layer::Surface => "Pick cave height",
                    Layer::Manual(_) => "Back to auto",
                },
                Up => "Cave height +8",
                Down => "Cave height -8",
                Close => "Close map",
            };
            let x = if mouse[0] < width / 2. {
                mouse[0] + 16.
            } else {
                mouse[0] - draw.text_width(tip) - 16.
            };
            panel(draw, x, (mouse[1] - 5.).clamp(4., height - 14.), tip);
        }
    }
}
