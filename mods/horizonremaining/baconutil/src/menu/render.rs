use super::*;

fn fit(draw: &dyn DrawContext, text: &str, width: f32) -> String {
    if draw.text_width(text) <= width {
        return text.into();
    }
    let mut end = text.len();
    let mut start = 0;
    let room = width - draw.text_width("..");
    while start < end {
        let mid = text.ceil_char_boundary(start + (end - start).div_ceil(2));
        if draw.text_width(&text[..mid]) <= room {
            start = mid;
        } else {
            end = text.floor_char_boundary(mid - 1);
        }
    }
    format!("{}..", &text[..start])
}

struct Canvas<'mouse_x> {
    draw: &'mouse_x mut dyn DrawContext,
    mouse: [f32; 2],
    hits: Vec<(Rect, Hit)>,
}

impl Canvas<'_> {
    fn label(&mut self, rect: Rect, text: &str, center: bool) {
        let label = fit(self.draw, text, rect[2] - 4.);
        let x = if center {
            rect[0] + (rect[2] - self.draw.text_width(&label)) * 0.5
        } else {
            rect[0] + 3.
        };
        self.draw.text(
            &label,
            [x.floor(), (rect[1] + (rect[3] - 8.) * 0.5).floor()],
            WHITE,
            false,
        );
    }

    fn row(&mut self, rect: Rect, text: &str, background: u32, hit: Hit, center: bool) {
        self.draw.fill(rect, background);
        if inside(rect, self.mouse) {
            self.draw.fill(rect, 0x32ffffff);
        }
        self.label(rect, text, center);
        self.hits.push((rect, hit));
    }

    fn divider(&mut self, x: f32, y: f32, width: f32, title: &str) {
        self.draw.fill([x, y, width, 13.], BG);
        let len = (width - self.draw.text_width(title)) * 0.5 - 7.;
        for left in [x + 3., x + width - 3. - len] {
            self.draw.fill([left, y + 6., len, 1.], 0x97ffffff);
        }
        self.label([x, y, width, 13.], title, true);
    }

    fn check(&mut self, rect: Rect, label: &str, checked: bool, hit: Hit) {
        self.row(rect, label, BG, hit, false);
        let [x, y, width, _] = rect;
        self.draw
            .fill([x + width - 14., y + 2., 11., 11.], 0xff080808);
        self.draw.fill(
            [x + width - 12., y + 4., 7., 7.],
            if checked { ON } else { 0xff292929 },
        );
    }
}

fn key_name(host: &dyn ClientHost, id: &str) -> String {
    host.mod_key(ID, id)
        .map(|(binding, mods)| {
            let key = binding
                .trim_start_matches("key.keyboard.")
                .replace('.', " ");
            if key == "unknown" {
                return "None".into();
            }
            format!(
                "{}{}{}{}",
                if mods.control() { "Ctrl + " } else { "" },
                if mods.alt() { "Alt + " } else { "" },
                if mods.shift() { "Shift + " } else { "" },
                key.to_uppercase()
            )
        })
        .unwrap_or_else(|| "None".into())
}

pub fn draw(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let [width, height] = event.draw.size();
    let mut canvas = Canvas {
        draw: event.draw,
        mouse: event.screen.mouse,
        hits: vec![],
    };
    canvas.draw.fill([0., 0., width, height], 0x33000000);
    let freecam = Mod.state().freecam_enabled;
    let fullbright = session_light() || host.fullbright();
    let mut session = data();
    let prefs = session.prefs.clone();
    let mut values = prefs.flags;
    values[Freecam as usize] = freecam;
    values[Fullbright as usize] = fullbright;
    let ui = &mut session.ui;
    ui.size = [width, height];
    let tab = ui.tab;
    let total_width = TABS
        .iter()
        .map(|(_, label)| canvas.draw.text_width(label) + 14.)
        .sum::<f32>();
    let mut left = ((width - total_width) / 2.).floor();
    for (page, label) in TABS {
        let tab_width = canvas.draw.text_width(label) + 14.;
        canvas.row(
            [left, 2., tab_width, 16.],
            label,
            if tab == page { 0xee404049 } else { BG },
            Hit::Tab(page),
            true,
        );
        left += tab_width;
    }
    let panel_width = (width - 16.).clamp(1., 268.);
    let x = ((width - panel_width) * 0.5).floor();

    let mut hint = if let Some(feature) = ui.detail {
        draw_detail(
            &mut canvas,
            host,
            ui,
            &prefs,
            feature,
            values[feature as usize],
            x,
            panel_width,
        )
    } else {
        match tab {
            Tab::Modules => draw_modules(&mut canvas, ui, &values),
            Tab::Config => draw_config(&mut canvas, host, ui, &prefs, x, panel_width),
            Tab::Hud => draw_hud(&mut canvas, ui, &prefs),
            Tab::Waypoints | Tab::ChatHistory => {
                draw_history(&mut canvas, &mut session, x, panel_width)
            }
        }
    };
    if session.read_only {
        hint = "Can't read settings.txt so changes won't save".into();
    } else if session.retry_save.is_some() {
        hint = "Couldn't save settings yet, retrying".into();
    } else if !session.ui.notice.is_empty() {
        hint = session.ui.notice.clone();
    }
    canvas.draw.fill(
        [
            3.,
            height - 15.,
            (canvas.draw.text_width(&hint) + 7.).min(width - 6.),
            14.,
        ],
        0x88000000,
    );
    canvas.label([3., height - 14., width - 6., 13.], &hint, false);
    session.ui.hits = canvas.hits;
}

fn draw_detail(
    canvas: &mut Canvas<'_>,
    host: &dyn ClientHost,
    ui: &Ui,
    prefs: &Prefs,
    feature: Feature,
    active: bool,
    x: f32,
    panel_width: f32,
) -> String {
    let height = ui.size[1];
    let FeatureInfo { name, help, .. } = feature.info();
    let y = 26.;
    canvas.row([x, y, panel_width, 15.], name, RED, Hit::Back, true);
    canvas.label([x + 2., y, 18., 15.], "<", false);
    let mut row_y = y + 15.;
    let mut line = String::new();
    for word in help.split_whitespace() {
        if canvas.draw.text_width(&(line.clone() + word)) > panel_width - 8. {
            canvas.draw.fill([x, row_y, panel_width, 12.], BG);
            canvas.label([x, row_y, panel_width, 12.], &line, false);
            row_y += 12.;
            line.clear();
        }
        line.push_str(word);
        line.push(' ');
    }
    canvas.draw.fill([x, row_y, panel_width, 14.], BG);
    canvas.label([x, row_y, panel_width, 14.], &line, false);
    row_y += 14.;
    canvas.check(
        [x, row_y, panel_width, 15.],
        "Active",
        active,
        Hit::Toggle(feature),
    );
    row_y += 15.;
    if height >= 224. && feature != AutoClick {
        canvas.divider(x, row_y, panel_width, "Bind");
        row_y += 13.;
    }
    let binding = if ui.bind.is_some() {
        "Press a key or Delete to clear".into()
    } else {
        key_name(host, feature.id())
    };
    canvas.row(
        [x, row_y, panel_width, 15.],
        &format!("Bind   {binding}"),
        BG,
        Hit::ModuleBind(feature),
        false,
    );
    row_y += 15.;
    if height >= 240. && matches!(feature, Photo | Freecam | Chunks | Light | Zoom | MiniMap) {
        canvas.divider(x, row_y, panel_width, "Settings");
        row_y += 13.;
    }

    draw_options(canvas, ui, prefs, feature, x, row_y, panel_width)
}

fn draw_options(
    canvas: &mut Canvas<'_>,
    ui: &Ui,
    prefs: &Prefs,
    feature: Feature,
    x: f32,
    mut row_y: f32,
    panel_width: f32,
) -> String {
    let mut hint = String::new();
    match feature {
        AutoClick => {
            canvas.row(
                [x, row_y, panel_width, 16.],
                &format!("Click   {}", prefs.clicks.button.label()),
                BG,
                Hit::Adjust(Adjustment::ClickButton),
                false,
            );
            let value = match &ui.delay {
                Some(text) => format!("{text}_"),
                None => prefs.clicks.delay_ms.to_string(),
            };
            canvas.row(
                [x, row_y + 16., panel_width, 16.],
                &format!("Delay   {value} ms"),
                BG,
                Hit::EditDelay,
                false,
            );
            hint = if ui.delay.is_some() {
                "Enter to save   Esc to cancel"
            } else {
                "Click the delay and type it in ms"
            }
            .into();
        }
        Photo => {
            for (i, label) in LAYERS.iter().enumerate() {
                canvas.check(
                    [x, row_y, panel_width, 15.],
                    label,
                    prefs.layers[i],
                    Hit::Adjust(Adjustment::PhotoLayer(i)),
                );
                row_y += 15.;
            }
        }
        MiniMap => {
            let zoom = 2f32.powi(prefs.map_zoom);
            canvas.row(
                [x, row_y, panel_width, 15.],
                &format!("Zoom   {zoom}x"),
                BG,
                Hit::Adjust(Adjustment::MapZoom),
                false,
            );
            canvas.check(
                [x, row_y + 15., panel_width, 15.],
                "Rotate with camera",
                prefs.rotate_map,
                Hit::Adjust(Adjustment::RotateMap),
            );
            canvas.check(
                [x, row_y + 30., panel_width, 15.],
                "Extra 2x zoom in caves",
                prefs.cave_zoom,
                Hit::Adjust(Adjustment::CaveZoom),
            );
            hint = "Zoom   Left +   Right -".into();
        }
        Zoom | Freecam | Chunks | Light => {
            let (label, action) = match feature {
                Zoom => (
                    format!("Starting zoom   {:.2}x", prefs.zoom),
                    Hit::Adjust(Adjustment::StartingZoom),
                ),
                Freecam => (
                    if prefs.fov == 0. {
                        "Field of view   Default".into()
                    } else {
                        format!("Field of view   {}", prefs.fov)
                    },
                    Hit::Adjust(Adjustment::CameraFov),
                ),
                Light => (
                    format!("Scan radius   {}", prefs.radius),
                    Hit::Adjust(Adjustment::ScanRadius),
                ),
                _ => (
                    format!(
                        "Line color   {}",
                        ["Orange", "Cyan", "Gold", "Green", "Pink"][prefs.color]
                    ),
                    Hit::Adjust(Adjustment::LineColor),
                ),
            };
            canvas.row([x, row_y, panel_width, 15.], &label, BG, action, false);
            if feature == Freecam {
                for sub in [Marker, Smooth] {
                    row_y += 15.;
                    canvas.check(
                        [x, row_y, panel_width, 15.],
                        sub.info().name,
                        prefs.on(sub),
                        Hit::Adjust(Adjustment::CameraSetting(sub)),
                    );
                }
            }
            hint = "Left +   Right -".into();
        }
        _ => {}
    }
    if hint.is_empty() {
        hint = "Right click Bind to reset   Click the title to go back".into();
    }

    hint
}

fn draw_modules(canvas: &mut Canvas<'_>, ui: &mut Ui, values: &[bool; ALL.len()]) -> String {
    let [width, height] = ui.size;
    let mut hint = String::new();
    let gap = 2.;
    let column_width = ((width - 14.) / 4.).floor().min(109.);
    let start = ((width - 4. * column_width - 3. * gap) * 0.5).floor();
    let row = ((height - 68.) / 10.).floor().clamp(12., 15.);
    let count = ((height - 65.) / row).floor().max(1.) as usize;
    let query = ui.search.to_lowercase();
    let mut max = 0;
    for i in 0..4 {
        let left = start + (column_width + gap) * i as f32;
        canvas.row(
            [left, 28., column_width, 15.],
            ["Player", "Render", "Misc", "Search"][i],
            RED,
            Hit::Fold(i),
            true,
        );
        for bar in 0..4 {
            let offset = if ui.folded[i] { 3 - bar } else { bar } as f32;
            canvas.draw.fill(
                [
                    left + column_width - 12. + offset,
                    34. + bar as f32,
                    8. - offset * 2.,
                    1.,
                ],
                0xff2d0b09,
            );
        }
        if ui.folded[i] {
            continue;
        }
        if i == 3 {
            canvas.draw.fill([left, 43., column_width, 28.], BG);
            canvas.row(
                [left + 4., 48., column_width - 8., 17.],
                &format!("{}{}", ui.search, if ui.typing { "_" } else { "" }),
                0xf2111316,
                Hit::Search,
                false,
            );
            continue;
        }
        let list: Vec<_> = ALL
            .iter()
            .copied()
            .filter(|feature| {
                !matches!(feature, Marker | Smooth)
                    && feature.info().column == i
                    && (query.is_empty() || feature.info().name.to_lowercase().contains(&query))
            })
            .collect();
        let limit = list.len().saturating_sub(count);
        max = max.max(limit);
        for (j, feature) in list
            .into_iter()
            .skip((ui.scroll as usize).min(limit))
            .take(count)
            .enumerate()
        {
            let rect = [left, 43. + j as f32 * row, column_width, row];
            if inside(rect, canvas.mouse) {
                hint = feature.info().help.into();
            }
            canvas.row(
                rect,
                feature.info().name,
                if values[feature as usize] { ON } else { BG },
                Hit::Module(feature),
                true,
            );
        }
    }
    ui.scroll = ui.scroll.min(max as i32);
    if hint.is_empty() {
        hint = "Click to toggle   Right click for settings".into();
    }

    hint
}

fn draw_config(
    canvas: &mut Canvas<'_>,
    host: &dyn ClientHost,
    ui: &Ui,
    prefs: &Prefs,
    x: f32,
    panel_width: f32,
) -> String {
    canvas.row(
        [x, 30., panel_width, 16.],
        "baconutil",
        RED,
        Hit::Tab(Tab::Modules),
        true,
    );
    canvas.row(
        [x, 46., panel_width, 16.],
        &format!(
            "Menu key   {}",
            if ui.bind.is_some() {
                "Press a key".into()
            } else {
                key_name(host, MENU)
            }
        ),
        BG,
        Hit::Bind(MENU),
        false,
    );
    canvas.check(
        [x, 62., panel_width, 16.],
        "Blur background",
        prefs.on(Blur),
        Hit::Toggle(Blur),
    );
    canvas.row(
        [x, 78., panel_width, 16.],
        "Reset minimap position",
        BG,
        Hit::ResetHud,
        false,
    );
    "It saves automatically   Binds are in Controls".into()
}

fn draw_hud(canvas: &mut Canvas<'_>, ui: &Ui, prefs: &Prefs) -> String {
    let [width, height] = ui.size;
    let [a, b] = prefs.map_position;
    let rect = [
        (a * width).min((width - 86.).max(0.)),
        (b * height).clamp(21., (height - 30.).max(21.)),
        85.,
        15.,
    ];
    canvas.row(
        rect,
        MiniMap.info().name,
        if prefs.on(MiniMap) { ON } else { BG },
        Hit::Drag,
        true,
    );
    "Drag to move it   Right click to toggle".into()
}

fn draw_history(
    canvas: &mut Canvas<'_>,
    session: &mut Session,
    x: f32,
    panel_width: f32,
) -> String {
    let height = session.ui.size[1];
    let max_rows = ((height - 66.) / 14.).floor().max(1.) as usize;
    let points = session.ui.tab == Tab::Waypoints;
    canvas.row(
        [x, 28., panel_width, 15.],
        if points {
            "+ Save this spot"
        } else {
            "Chat history"
        },
        RED,
        if points {
            Hit::Add
        } else {
            Hit::Tab(Tab::ChatHistory)
        },
        true,
    );
    let scroll = session.ui.scroll as usize;
    let mut list = Vec::new();
    if points {
        for (i, point) in session
            .points
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, point)| point.world == session.world)
        {
            let [block_x, block_y, z] = point.xyz.map(f64::floor);
            list.push((
                i,
                format!(
                    "{}  {}  {:.0} {:.0} {:.0}",
                    point.label,
                    point.dim.trim_start_matches("minecraft:"),
                    block_x,
                    block_y,
                    z
                ),
            ));
        }
    } else {
        list.extend(session.history.iter().cloned().enumerate().rev());
    }
    let offset = scroll.min(list.len().saturating_sub(max_rows));
    session.ui.scroll = offset as i32;
    if list.is_empty() {
        canvas.label(
            [x, 48., panel_width, 16.],
            if points {
                "No points here yet"
            } else {
                "Turn on Better Chat to save messages"
            },
            true,
        );
    }
    for (j, (i, text)) in list.into_iter().skip(offset).take(max_rows).enumerate() {
        let y = 43. + 14. * j as f32;
        canvas.row(
            [x, y, panel_width - if points { 16. } else { 0. }, 14.],
            &text,
            BG,
            if points {
                Hit::CopyPoint(i)
            } else {
                Hit::CopyLine(i)
            },
            false,
        );
        if points {
            canvas.row(
                [x + panel_width - 16., y, 16., 14.],
                "x",
                RED,
                Hit::Delete(i),
                true,
            );
        }
    }
    if points {
        "Click to copy coords   Right click to convert"
    } else {
        "Click a message to copy it"
    }
    .into()
}
