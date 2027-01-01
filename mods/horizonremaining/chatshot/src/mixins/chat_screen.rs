// `ChatScreenMixin.onDraw`: the copy button beside the line under the mouse, the button that
// takes the whole chat, their tooltips, and `ChatCopyUtil` when one is clicked.
fn chatshot_screen(game: &mut Game<'_>, batch: &mut HudBatch) {
    use horizon_client::hud_layout::{Blend, GuiDraw, PoseOp};
    use horizon_client::text::Text;

    let click = mod_chatshot::take_click();
    let clicked = click.is_some();
    let config = mod_chatshot::config();
    let (mouse_x, mouse_y) = game.cursor.pixel();
    let (mouse_x, mouse_y) = (mouse_x as i32, mouse_y as i32);
    let (width, height) = (batch.width as i32, batch.height as i32);
    let options = game.ui.chat.options;
    let chat_scale = options.scale as f32;
    let line_height = options.line_height();
    let chat_width = options.width_px();
    let chat_bottom = ((height - 40) as f32 / chat_scale).floor() as i32;
    let background = if game.settings.file.bool("backgroundForChatOnly") {
        0x8000_0000u32
    } else {
        game.settings.text_background(0.0)
    };

    // The lines on show, the bottom one first (`trimmedMessages` from the scroll position), and
    // the message each belongs to.
    let lines_of = |chat: &horizon_client::chat::Chat| -> Vec<Text> {
        let mut texts: Vec<Text> = chat
            .layout(height, 0.0, true)
            .into_iter()
            .filter_map(|draw| match draw {
                GuiDraw::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        if chat.queue > 0 {
            texts.pop();
        }
        texts.reverse();
        texts
    };
    let message_of = |chat: &horizon_client::chat::Chat, index: usize| -> Option<(usize, String)> {
        let y = (chat_bottom as f32 - index as f32 * line_height as f32 - line_height as f32 / 2.0) * chat_scale;
        chat.message_at(height, f64::from(4.0 * chat_scale + 1.0), f64::from(y))
            .map(|m| (m.as_ptr() as usize, m.to_owned()))
    };
    let lines = lines_of(&game.ui.chat);

    let mut draws = Vec::new();
    let mut tooltip: Option<&str> = None;
    let mut copy_message: Option<Vec<Text>> = None;
    let mut hovered: Option<String> = None;
    let mut copy_all = false;

    // `drawLineButton`. Java truncates, so just under the chat still counts as its bottom line.
    let chat_line_y = ((f64::from(height) - f64::from(mouse_y) - 40.0)
        / (f64::from(chat_scale) * f64::from(line_height))) as i32;
    let button_x = (chat_width as f32 + 14.0 * chat_scale) as i32;
    let under_mouse = usize::try_from(chat_line_y).ok().filter(|i| *i < lines.len());
    if let Some(index) = under_mouse
        && mouse_x as f32 <= button_x as f32 + 14.0 * chat_scale
        && let Some((id, message)) = message_of(&game.ui.chat, index)
    {
        let color = ((255.0 * options.background_opacity) as u32) << 24;
        let button_size = (9.0 * chat_scale) as i32;
        let x = (chat_width as f32 / chat_scale + 14.0) as i32;
        let y = chat_bottom - (chat_line_y + 1) * line_height + (f64::from(line_height - 9) / 2.0).ceil() as i32;
        let button_y = y as f32 * chat_scale;
        let hovering = mouse_x >= button_x
            && mouse_x <= button_x + button_size
            && mouse_y as f32 >= button_y
            && mouse_y as f32 <= button_y + button_size as f32;
        draws.push(GuiDraw::Push(vec![PoseOp::Scale(chat_scale, chat_scale)]));
        draws.push(GuiDraw::Fill { x0: x, y0: y, x1: x + 9, y1: y + 9, color: if hovering { 0xFF_FFFF | color } else { color } });
        draws.push(GuiDraw::Sprite {
            sprite: ::std::borrow::Cow::Borrowed("chatshot:copy"),
            x,
            y,
            w: 9,
            h: 9,
            region: None,
            color: 0xFFFF_FFFF,
            blend: Blend::Textured,
        });
        draws.push(GuiDraw::Pop);
        if hovering && config.tooltip {
            tooltip = Some("line");
        }
        if hovering {
            hovered = Some(message);
        }
        if hovering && clicked {
            // The whole message, lines scrolled out of view included.
            let same = |chat: &horizon_client::chat::Chat, i: usize| message_of(chat, i).is_some_and(|m| m.0 == id);
            let mut from = index;
            while from > 0 && same(&game.ui.chat, from - 1) {
                from -= 1;
            }
            let mut to = index;
            while to + 1 < lines.len() && same(&game.ui.chat, to + 1) {
                to += 1;
            }
            let mut parts: Vec<Text> = lines[from..=to].to_vec();
            if from == 0 || to + 1 == lines.len() {
                // Unroll the whole history for a moment to reach them.
                let shown = format!("{lines:?}");
                let count = lines.len();
                let focused_height = game.ui.chat.options.height_focused;
                game.ui.chat.reset_scroll();
                game.ui.chat.options.height_focused = 1.0e6;
                let all = lines_of(&game.ui.chat);
                game.ui.chat.options.height_focused = focused_height;
                let scrolled = (0..=all.len().saturating_sub(count))
                    .find(|k| all.get(*k..*k + count).is_some_and(|w| format!("{w:?}") == shown))
                    .unwrap_or(0);
                // Where the message starts and ends in the whole list.
                game.ui.chat.options.height_focused = 1.0e6;
                let every = lines_of(&game.ui.chat);
                let mut low = scrolled + from;
                while low > 0 && same(&game.ui.chat, low - 1) {
                    low -= 1;
                }
                let mut high = scrolled + to;
                while high + 1 < every.len() && same(&game.ui.chat, high + 1) {
                    high += 1;
                }
                game.ui.chat.options.height_focused = focused_height;
                game.ui.chat.scroll_by(scrolled as i32, true);
                if let Some(found) = every.get(low..=high) {
                    parts = found.to_vec();
                }
            }
            parts.reverse();
            copy_message = Some(parts);
        }
    }

    // `drawScreenshotButton`.
    let (x, y) = (width - 12, height - 26);
    let hovering = mouse_x >= x && mouse_x <= x + 10 && mouse_y >= y && mouse_y <= y + 10;
    draws.push(GuiDraw::Fill {
        x0: x,
        y0: y,
        x1: x + 10,
        y1: y + 10,
        color: if hovering { 0x00FF_FFFFu32.wrapping_add(background) } else { background },
    });
    draws.push(GuiDraw::Sprite {
        sprite: ::std::borrow::Cow::Borrowed("chatshot:screenshot"),
        x,
        y,
        w: 10,
        h: 10,
        region: None,
        color: 0xFFFF_FFFF,
        blend: Blend::Textured,
    });
    if hovering && config.tooltip {
        tooltip = Some("all");
    }
    if hovering && clicked {
        copy_all = true;
    }
    horizon_client::hud_layout::paint(batch, &game.gui.atlas, &draws);

    if let Some(which) = tooltip {
        let mut keys = vec!["chatshot.copy"];
        if which == "line" {
            keys.push(if config.click_action == mod_chatshot::config::TEXT { "chatshot.clickText" } else { "chatshot.clickImage" });
            keys.push(if config.shift_click_action == mod_chatshot::config::TEXT {
                "chatshot.shiftClickText"
            } else {
                "chatshot.shiftClickImage"
            });
        } else {
            keys.push("chatshot.clickImage");
        }
        let rows: Vec<(Text, u32)> =
            keys.into_iter().flat_map(|k| game.wrapped_rows(&Text::translate(k, &[]), i32::MAX)).collect();
        game.draw_tooltip_lines(batch, &rows, mouse_x as f32, mouse_y as f32);
    }

    mod_chatshot::set_hovered(hovered);

    // `ChatCopyUtil`. Text is on the clipboard already (the click itself put it there).
    let shift = click.is_some_and(|c| c.shift);
    let mut picture: Option<Vec<Text>> = None;
    if let Some(parts) = copy_message {
        if mod_chatshot::action(&config, shift) == mod_chatshot::config::TEXT {
            if config.show_copy_message {
                game.chat_line(Text::translate("chatshot.text.success", &[]));
            }
        } else {
            picture = Some(parts);
        }
    }
    if copy_all {
        picture = Some(lines.iter().rev().cloned().collect());
    }
    let Some(picture) = picture else { return };
    let font = &game.gui.atlas.font;
    let wide = picture.iter().map(|t| font.width_text(t).ceil() as i32).max().unwrap_or(0);
    let scale = config.scale.max(0) as u32;
    let (image_width, image_height) = (wide.max(0) as u32 * scale, picture.len() as u32 * 9 * scale);
    if image_width == 0 || image_height == 0 || image_width > 16384 || image_height > 16384 {
        game.chat_line(Text::translate("chatshot.noMessageFound", &[]));
        return;
    }
    let atlas = &game.gui.atlas;
    // Every glyph of the picture is put into the atlas again, so that its pixels come with it.
    atlas.font.reset_cache();
    let window = [(wide as u32 + 16).max(320), (picture.len() as u32 * 9 + 16).max(240)];
    let mut own = HudBatch::new(window, horizon_client::hud::GuiScale { requested: 1, unicode: false });
    let text: Vec<GuiDraw> = picture
        .into_iter()
        .enumerate()
        .map(|(i, text)| GuiDraw::Text { text, x: 0, y: i as i32 * 9, color: 0xFFFF_FFFF, shadow: config.shadow })
        .collect();
    horizon_client::hud_layout::paint(&mut own, atlas, &text);
    let mut patches = std::mem::take(&mut own.patches);
    patches.extend(atlas.font.take_patches());
    let mut pixels = atlas.pixels().into_owned();
    for patch in &patches {
        for row in 0..patch.height {
            let to = (((patch.y + row) * atlas.width + patch.x) * 4) as usize;
            let from = (row * patch.width * 4) as usize;
            let length = (patch.width * 4) as usize;
            if let (Some(out), Some(new)) = (pixels.get_mut(to..to + length), patch.rgba.get(from..from + length)) {
                out.copy_from_slice(new);
            }
        }
    }
    let vertices: Vec<mod_chatshot::raster::Vertex> = own
        .vertices
        .iter()
        .map(|v| mod_chatshot::raster::Vertex { pos: v.pos, uv: v.uv, color: v.color })
        .collect();
    let rgba = mod_chatshot::raster::draw(
        &vertices,
        &mod_chatshot::raster::Atlas { rgba: &pixels, width: atlas.width, height: atlas.height },
        image_width,
        image_height,
        scale as f32,
    );
    // The screen's texture still has to receive them.
    batch.patches.extend(patches);
    match mod_chatshot::copy::save_and_copy(&rgba, image_width, image_height, config.save_image) {
        Some(true) if config.show_copy_message => game.chat_line(Text::translate("chatshot.image.success", &[])),
        Some(false) => game.chat_line(Text::translate("chatshot.image.fail", &[])),
        _ => {}
    }
}
