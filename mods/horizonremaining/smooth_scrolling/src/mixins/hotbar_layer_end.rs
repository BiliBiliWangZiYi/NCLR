// SPDX-License-Identifier: GPL-3.0-only
fn hotbar_layer_end(game: &Game<'_>, layer: &str, draw: &mut HudBatch) {
    use smooth_scrolling_core::horizon_hotbar::{draw_selector, layer_end};

    if layer != "minecraft:hotbar" {
        return;
    }
    let Some((start, offsets)) = layer_end() else {
        return;
    };
    let Some(sprite) = game.gui.atlas.sprites.get("gui/sprites/hud/hotbar_selection") else {
        return;
    };
    let origin = (draw.width as i32 / 2 - 92) as f32;
    let selected = game.selected as i32;
    let position = [origin + 20.0 * selected as f32, (draw.height as i32 - 23) as f32];
    let Some(vertices) = draw.vertices.get(start..) else {
        return;
    };
    let Some(at) = vertices.chunks_exact(6).position(|quad| {
        quad[0].pos == position
            && quad[0].uv == [sprite.u0, sprite.v0]
            && quad[2].uv == [sprite.u1, sprite.v1]
            && quad[2].pos == [position[0] + 24.0, position[1] + 23.0]
    }) else {
        return;
    };
    let at = start + at * 6;
    let end = at + 6;
    if let Some(offsets) = offsets {
        for vertex in &mut draw.vertices[at..end] {
            vertex.pos[0] += 80.0 - 20.0 * selected as f32;
        }
        let Some(frame) = game.gui.atlas.sprites.get("gui/sprites/hud/hotbar") else { return };
        let left = origin + 1.0;
        let top = (draw.height as i32 - 22) as f32;
        let Some(index) = draw.vertices[start..at].chunks_exact(6).position(|quad| {
            quad[0].pos == [left, top] && quad[2].pos == [left + 182.0, top + 22.0]
                && quad[0].uv == [frame.u0, frame.v0] && quad[2].uv == [frame.u1, frame.v1]
        }) else { return };
        let at = start + index * 6;
        let end = at + 6;
        let mut original = [draw.vertices[at]; 6];
        original.copy_from_slice(&draw.vertices[at..end]);
        let mut replacement = Vec::with_capacity(12);
        for offset in offsets {
            let lo = (-offset).max(0.0);
            let hi = (182.0 - offset).min(182.0);
            if hi <= lo { continue }
            replacement.extend(original.map(|mut vertex| {
                let source = if vertex.pos[0] == left { lo } else { hi };
                vertex.pos[0] = left + source + offset;
                vertex.uv[0] = frame.u0 + (frame.u1 - frame.u0) * source / 182.0;
                vertex
            }));
        }
        let extra = (replacement.len() - 6) as u32;
        draw.vertices.splice(at..end, replacement);
        for (range, _) in &mut draw.blends {
            if range.start >= end as u32 {
                range.start += extra;
                range.end += extra;
            } else if range.end >= end as u32 {
                range.end += extra;
            }
        }
        if draw.blur_at >= end as u32 { draw.blur_at += extra; }
        if smooth_scrolling_core::settings::current().mask_debug {
            draw.fill(&game.gui.atlas, left, top - 1.0, 182.0, 24.0, 0x32ff_ff00);
        }
        return;
    }
    let mut original = [draw.vertices[at]; 6];
    original.copy_from_slice(&draw.vertices[at..end]);
    let uv_width = sprite.u1 - sprite.u0;
    let ([first, second], masked) = draw_selector(selected, 24.0);
    let (first, second) = (first.or(second), first.and(second));
    let Some(first) = first else {
        return;
    };
    let translate = |blit: smooth_scrolling_core::horizon_hotbar::SelectorBlit| {
        original.map(|mut vertex| {
            let right = vertex.pos[0] > position[0];
            let edge = if right { blit.width } else { 0.0 };
            vertex.pos[0] = origin + blit.x + edge;
            vertex.uv[0] = sprite.u0 + uv_width * ((blit.source_x + edge) / 24.0);
            vertex
        })
    };
    draw.vertices[at..end].copy_from_slice(&translate(first));
    if let Some(second) = second {
        draw.vertices.splice(end..end, translate(second));
        let end = end as u32;
        for (range, _) in &mut draw.blends {
            if range.start >= end {
                range.start += 6;
                range.end += 6;
            } else if range.end >= end && range.end > at as u32 {
                range.end += 6;
            }
        }
        if draw.blur_at >= end {
            draw.blur_at += 6;
        }
    }
    if smooth_scrolling_core::settings::current().mask_debug && masked {
        draw.fill(&game.gui.atlas, origin, (draw.height as i32 - 23) as f32, 184.0, 24.0, 0x32ff_ff00);
    }
}
