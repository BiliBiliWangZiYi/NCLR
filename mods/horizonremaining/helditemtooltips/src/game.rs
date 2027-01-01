// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// `SelectedItemHandler`, `HoverTextManager`, `TooltipComponentHolder` and `TooltipComponents` of
// Held Item Tooltips. A module of the game crate: the sections are built with the functions the
// game's own item tooltip uses.

use super::*;
use horizon_client::hud_layout::{GuiDraw, argb, fill, paint, width};
use horizon_client::item_tooltip as tip;
use horizon_client::items::ItemStack as Stack;
use horizon_client::text::Text as Line;
use mod_helditemtooltips::{Part, Settings, settings};

/// The sections, in `HoverTextManager`'s registration order.
const ITEM_NAME: usize = 0;
const ADDITIONAL: usize = 1;
const COMPONENTS: usize = 2;
const ATTRIBUTE_MODIFIERS: usize = 3;
const DISABLED: usize = 4;
const DURABILITY: usize = 5;
const IDENTIFIER: usize = 6;
const COMPONENT_COUNT: usize = 7;

/// `TooltipComponentHolder`.
struct Holder {
    lines: Option<Vec<Line>>,
    shown: usize,
}

/// `SelectedItemHandler`'s fields.
struct State {
    remaining: i32,
    item: Option<Stack>,
    slot: usize,
    max_lines: i32,
    holders: [Holder; 8],
}

impl State {
    fn reset(&mut self) {
        for holder in &mut self.holders {
            holder.lines = None;
        }
    }
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State {
        remaining: 0,
        item: None,
        slot: usize::MAX,
        max_lines: 0,
        holders: std::array::from_fn(|_| Holder { lines: None, shown: 0 }),
    });
}

/// `SelectedItemHandler.onEndClientTick`.
pub fn tick(game: &Game<'_>) {
    let stack = game.inventory.get(game.selected).and_then(Option::as_ref);
    mod_helditemtooltips::set_held_item(stack.map(|s| &*s.item));
    if game.pause {
        return;
    }
    let slot = game.selected;
    STATE.with_borrow_mut(|state| {
        let same = match (&state.item, stack) {
            (Some(held), Some(now)) => {
                now.item == held.item
                    && slot == state.slot
                    && game.styled_stack_name(now) == game.styled_stack_name(held)
            }
            _ => false,
        };
        if same {
            let now = stack.expect("a held stack");
            // The instance changes when durability is used.
            let held = state.item.as_ref().expect("a highlighted stack");
            if held.count != now.count || !held.same_item_same_components(now) {
                state.item = Some(now.clone());
                state.reset();
            }
            if state.remaining > 0 {
                state.remaining -= 1;
            }
        } else {
            state.item = stack.cloned();
            state.slot = slot;
            if stack.is_none() {
                state.remaining = 0;
            } else {
                state.remaining = settings().display_time;
                state.reset();
            }
        }
    });
}

/// `SelectedItemHandler.renderSelectedItemName`.
pub fn render(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, can_hurt: bool) {
    STATE.with_borrow_mut(|state| {
        let Some(stack) = state.item.clone() else { return };
        let config = settings();
        let alpha = if config.display_time == 0 {
            255
        } else {
            255.0f32.min(state.remaining as f32 * 255.0 / 10.0) as i32
        };
        if alpha <= 0 {
            return;
        }
        let lines = tooltip_lines(game, state, &stack, &config, can_hurt);
        let scale = config.display_scale as f32 / 6.0;
        // `getPosX`.
        let pos_x = (batch.width as i32 as f32 / (2.0 * scale)) as i32 + config.offset_x;
        // `getPosY`.
        let mut pos_y = (batch.height as i32 as f32 / scale) as i32;
        pos_y = (pos_y as f32 - config.offset_y as f32 / scale) as i32;
        if !can_hurt {
            pos_y += 14;
        }
        let count = lines.len() as i32;
        pos_y -= if count > 1 { (count - 1) * 10 + 2 } else { (count - 1) * 10 };

        let font = &game.gui.atlas.font;
        let widths: Vec<i32> = lines.iter().map(|l| width(font, l)).collect();
        let mut draws = Vec::new();
        background(&mut draws, &config, game, &widths, pos_x, pos_y, alpha);
        for (i, line) in lines.into_iter().enumerate() {
            let line_width = widths[i];
            if alpha & 0xFF != 0 {
                draws.push(GuiDraw::Text {
                    text: line,
                    x: pos_x - line_width / 2,
                    y: pos_y,
                    color: argb(alpha as u32, 255, 255, 255),
                    shadow: true,
                });
            }
            pos_y += if i == 0 { 9 + 3 } else { 9 + 1 };
        }
        let start = batch.vertices.len();
        paint(batch, &game.gui.atlas, &draws);
        // `pose().scale(currentScale, currentScale)`.
        if scale != 1.0 {
            for vertex in &mut batch.vertices[start..] {
                vertex.pos[0] *= scale;
                vertex.pos[1] *= scale;
            }
        }
    });
}

/// `SelectedItemHandler.drawBackground`.
fn background(
    draws: &mut Vec<GuiDraw>,
    config: &Settings,
    game: &Game<'_>,
    widths: &[i32],
    pos_x: i32,
    mut pos_y: i32,
    alpha: i32,
) {
    let alpha = (f64::from(alpha) * f64::from(game.settings.text_background_opacity)) as i32;
    let color = (alpha as u32) << 24;
    let size = widths.len() as i32;
    if config.background == 1 {
        let half = widths.iter().copied().max().unwrap_or(0) / 2;
        draws.push(fill(
            pos_x - half - 2,
            pos_y - 2,
            pos_x + half + 2,
            pos_y + size * (9 + 1) + if size > 1 { 1 } else { -1 } + 2,
            color,
        ));
    } else if config.background == 2 {
        // `textWidth`: 0 outside the list.
        let at = |i: i32| usize::try_from(i).ok().and_then(|i| widths.get(i)).map_or(0, |w| w / 2);
        for i in 0..size {
            let previous = at(i - 1);
            let current = at(i);
            let next = at(i + 1);
            let top = if current < previous { if i == 1 { 1 } else { -1 } } else { 2 };
            let bottom = if current <= next { if i == 0 { 1 } else { -1 } } else { 2 };
            draws.push(fill(pos_x - current - 2, pos_y - top, pos_x + current + 2, pos_y + 9 + bottom, color));
            pos_y += if i == 0 { 9 + 3 } else { 9 + 1 };
        }
    }
}

/// `SelectedItemHandler.getTooltipLines`.
fn tooltip_lines(game: &Game<'_>, state: &mut State, stack: &Stack, config: &Settings, can_hurt: bool) -> Vec<Line> {
    let hidden = config.respect_tooltip_display && !tip::tooltip_display(stack).name_visible(false);
    let max_lines = if mod_helditemtooltips::blacklisted(&stack.item) || hidden {
        1
    } else if game.titles.overlay_time > 0 {
        if can_hurt { 1 } else { 2 }
    } else {
        config.max_lines
    };
    if (config.display_time - state.remaining) % config.update_interval == 0 || state.max_lines != max_lines {
        state.reset();
    }
    state.max_lines = max_lines;
    hover_text(game, state, stack, config, max_lines)
}

/// `HoverTextManager.getTooltipLines`.
fn hover_text(game: &Game<'_>, state: &mut State, stack: &Stack, config: &Settings, mut max_lines: i32) -> Vec<Line> {
    let mut order: Vec<usize> = (0..8).filter(|&i| config.parts[i].include).collect();
    for &i in &order {
        // `TooltipComponentHolder.rebuildIfNecessary`; durability always updates.
        if state.holders[i].lines.is_none() || i == DURABILITY {
            state.holders[i].lines = Some(rebuild(game, stack, config, i));
        }
    }
    let size = |state: &State, i: usize| state.holders[i].lines.as_ref().map_or(0, Vec::len) as i32;
    let include_last_line = config.last_line && max_lines > 1;
    if order.iter().map(|&i| size(state, i)).sum::<i32>() > max_lines && include_last_line {
        max_lines -= 1;
    }
    order.sort_by_key(|&i| std::cmp::Reverse(config.parts[i].priority));
    for &i in &order {
        // `subtractLines`.
        let total = size(state, i);
        state.holders[i].shown = max_lines.clamp(0, total) as usize;
        max_lines -= total;
    }
    order.sort_by_key(|&i| config.parts[i].ordering);
    let mut lines: Vec<Line> = Vec::new();
    for &i in &order {
        let holder = &state.holders[i];
        if let Some(part) = &holder.lines {
            lines.extend_from_slice(&part[..holder.shown]);
        }
    }
    if config.additional_tooltip_lines {
        max_lines = additional_lines(game, stack, &mut lines, max_lines);
    }
    if include_last_line && max_lines < 0 {
        let template = game.translate_with_fallback("item.container.more_items", "and %s more...");
        let more = horizon_client::text::format_translation(&template, &[Line::literal((-max_lines).to_string())]);
        lines.push(more.with_color(horizon_client::text::GRAY).italic());
    }
    lines
}

/// `HoverTextManager.getAdditionalTooltipLines`: what other mods' tooltip callbacks add or change.
fn additional_lines(game: &Game<'_>, stack: &Stack, lines: &mut Vec<Line>, max_lines: i32) -> i32 {
    let old = lines.len();
    if mod_api::__private::listened(mod_api::HookId::ItemTooltip)
        && let Ok(api_stack) = stack.try_into_api()
    {
        let display = mod_api::item::item_tooltip::TooltipDisplay::for_stack(&api_stack);
        let rows: Vec<(Line, u32)> = lines.iter().cloned().map(|l| (l, u32::MAX)).collect();
        if let Ok(mut api_lines) = rows.try_into_api() {
            game.native_item_tooltip(mod_api::__private::ItemTooltipCall {
                player: game.own_uuid(),
                player_entity_id: game.own_entity_id(),
                stack: &api_stack,
                display: &display,
                advanced: false,
                creative: false,
                lines: &mut api_lines,
            });
            let converted: Result<Vec<(Line, u32)>, _> = api_lines.try_into_engine(&());
            if let Ok(converted) = converted {
                *lines = converted.into_iter().map(|(text, color)| colored(text, color)).collect();
            }
        }
    }
    let limit = old + max_lines.max(0) as usize;
    if lines.len() > limit {
        lines.truncate(limit);
    }
    max_lines - (lines.len() as i32 - old as i32)
}

/// A game tooltip line as one component: its colour under the text's own.
fn colored(text: Line, color: u32) -> Line {
    if color == u32::MAX { text } else { text.with_color(rgb_of(color)) }
}

fn literal(s: String, color: u32) -> Line {
    colored(Line::legacy(&s), color)
}

/// The clean-up `rebuildIfNecessary` does: a blank line goes, and a blank root before siblings
/// (an indent) is emptied.
fn trimmed(line: Line) -> Option<Line> {
    if line.plain().trim().is_empty() {
        return None;
    }
    let mut component = line.component();
    let indent = component.as_object().is_some_and(|o| {
        o.get("text").and_then(|t| t.as_str()).is_some_and(|t| !t.is_empty() && t.trim().is_empty())
            && o.contains_key("extra")
    });
    if !indent {
        return Some(line);
    }
    component["text"] = serde_json::Value::String(String::new());
    Some(horizon_client::component::to_text(&component, &mut |_| Line::empty()))
}

/// `settings.style()::applyTo`: the configured formatting over the line's own root style.
fn formatted(line: Line, part: &Part) -> Line {
    if part.color.is_none()
        && !(part.obfuscated || part.bold || part.strikethrough || part.underline || part.italic)
    {
        return line;
    }
    let mut component = line.component();
    if !component.is_object() {
        component = serde_json::json!({ "text": "", "extra": [component] });
    }
    if let Some(root) = component.as_object_mut() {
        if let Some(color) = part.color {
            root.insert("color".into(), format!("#{color:06X}").into());
        }
        for (key, set) in [
            ("obfuscated", part.obfuscated),
            ("bold", part.bold),
            ("strikethrough", part.strikethrough),
            ("underlined", part.underline),
            ("italic", part.italic),
        ] {
            if set {
                root.insert(key.into(), true.into());
            }
        }
    }
    horizon_client::component::to_text(&component, &mut |_| Line::empty())
}

fn rebuild(game: &Game<'_>, stack: &Stack, config: &Settings, index: usize) -> Vec<Line> {
    let part = &config.parts[index];
    // `getTooltipDisplayComponent`: the default one unless the mod respects the stack's.
    let owned;
    let shown = if config.respect_tooltip_display || index == ITEM_NAME {
        stack
    } else {
        let mut copy = stack.clone();
        if copy.data().is_some() {
            copy.data_mut().other.retain(|(key, _)| key != "minecraft:tooltip_display");
        }
        owned = copy;
        &owned
    };
    let lines = match index {
        ITEM_NAME => {
            let props = game.stations().enchantments.props(&stack.item);
            let rarity = tip::rarity(stack, props.map_or("common", |p| p.rarity.as_str()));
            let color = match rarity {
                "uncommon" => Some(horizon_client::text::YELLOW),
                "rare" => Some(horizon_client::text::AQUA),
                "epic" => Some(horizon_client::text::LIGHT_PURPLE),
                _ => None,
            };
            let name = game.styled_stack_name(stack);
            vec![match color {
                Some(color) => name.with_color(color),
                None => name,
            }]
        }
        ADDITIONAL => additional_section(game, shown),
        COMPONENTS => component_section(game, shown, config, part.advanced),
        ATTRIBUTE_MODIFIERS => attribute_section(game, stack),
        DISABLED => {
            let features = game.remote.as_ref().map_or(&game.level.enabled_features, |remote| &remote.features);
            let translate = |k: &str| game.pack.names.display_get(k);
            tip::disabled_line(features, &translate)
                .into_iter()
                .map(|l| Line::legacy(&l).with_color(horizon_client::text::RED))
                .collect()
        }
        DURABILITY => match horizon_client::stations::durability(game.items(), stack) {
            Some((left, max)) if left < max => vec![
                Line::translate("item.durability", &[Line::literal(left.to_string()), Line::literal(max.to_string())])
                    .with_color(horizon_client::text::GRAY),
            ],
            _ => Vec::new(),
        },
        IDENTIFIER => vec![Line::literal(stack.item.to_string()).with_color(horizon_client::text::GRAY)],
        COMPONENT_COUNT => {
            let count = tip::component_count(stack, game.items().get(&stack.item));
            if count > 0 {
                let template = game.translate_with_fallback("item.components", "%s component(s)");
                vec![
                    horizon_client::text::format_translation(&template, &[Line::literal(count.to_string())])
                        .with_color(horizon_client::text::GRAY),
                ]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    };
    lines.into_iter().filter_map(trimmed).map(|l| formatted(l, part)).collect()
}

/// `Item.appendHoverText`.
fn additional_section(game: &Game<'_>, stack: &Stack) -> Vec<Line> {
    let display = tip::tooltip_display(stack);
    let translate = |k: &str| game.pack.names.display_get(k);
    let mut lines = Vec::new();
    for (text, color) in tip::smithing_template_lines(stack, &translate) {
        lines.push(literal(text, color));
    }
    if let Some(text) = tip::disc_fragment_line(stack, &translate) {
        lines.push(Line::legacy(&text).with_color(horizon_client::text::GRAY));
    }
    if &*stack.item == "minecraft:painting"
        && display.shows("minecraft:painting/variant")
        && let Some(variant) = game.painting_variants().of_stack(stack)
    {
        for part in [&variant.title, &variant.author].into_iter().flatten() {
            lines.push(horizon_client::component::to_text(part, &mut |_| Line::empty()));
        }
        let size = [variant.width, variant.height].map(|n| Line::literal(n.to_string()));
        lines.push(Line::translate("painting.dimensions", &size));
    }
    let mut own = Vec::new();
    game.native_tooltip(stack, &mut own);
    lines.extend(own.into_iter().map(|(text, color)| colored(text, color)));
    lines
}

/// `ComponentsTooltipComponent`: every component that is a `TooltipProvider`. Java walks the
/// stack's component map, whose order is a hash order; this walks the order of the item's own
/// tooltip.
fn component_section(game: &Game<'_>, stack: &Stack, config: &Settings, advanced: bool) -> Vec<Line> {
    let display = tip::tooltip_display(stack);
    if !display.name_visible(false) {
        return Vec::new();
    }
    let data = stack.data();
    let e: &horizon_client::enchant::Enchantments = game.active_enchantment_definitions();
    let translate = |k: &str| game.pack.names.display_get(k);
    let tick_rate = game.clock.rate();
    let item_info = game.items().get(&stack.item);
    let gray = horizon_client::text::GRAY;
    let grayed = |s: String| Line::legacy(&s).with_color(horizon_client::text::GRAY);
    let shows = |id: &str| display.shows(id);
    let mut lines: Vec<Line> = Vec::new();

    if shows("minecraft:tropical_fish/pattern") {
        for text in tip::tropical_fish_lines(stack, &display) {
            lines.push(text.with_color(gray));
        }
    }
    if shows("minecraft:instrument") {
        lines.extend(tip::instrument_line(stack, &display, &translate).map(grayed));
    }
    if shows("minecraft:map_id") {
        let map = data
            .and_then(|d| d.map_id)
            .and_then(|id| game.maps.data.get(id))
            .map(|m| (m.locked, m.scale));
        lines.extend(tip::map_id_lines(stack, &display, advanced, map, &translate).into_iter().map(grayed));
    }
    if shows("minecraft:bees") {
        lines.extend(tip::bees_line(stack, &display, &translate).map(grayed));
    }
    if shows("minecraft:container_loot") {
        lines.extend(tip::container_loot_line(stack, item_info, &display, &translate).map(|s| Line::legacy(&s)));
    }
    if shows("minecraft:container") {
        lines.extend(container_section(game, stack, config.combine_container_contents));
    }
    if shows("minecraft:banner_patterns") {
        for layer in horizon_client::banner::tooltip_layers(stack).iter().take(6) {
            let key = game.active_banners().layer_key(layer);
            lines.push(grayed(game.translate_with_fallback(&key, &key)));
        }
    }
    if shows("minecraft:pot_decorations") {
        lines.extend(tip::pot_decoration_lines(stack, &display, &translate).into_iter().map(grayed));
    }
    if shows("minecraft:written_book_content") {
        lines.extend(tip::written_book_lines(stack, &display, &translate).into_iter().map(grayed));
    }
    if shows("minecraft:charged_projectiles") {
        charged_section(game, stack, &mut lines);
    }
    if shows("minecraft:fireworks") || shows("minecraft:firework_explosion") {
        for text in tip::firework_lines(stack, &translate) {
            lines.push(grayed(text.trim_start().to_owned()));
        }
    }
    if shows("minecraft:potion_contents") && (stack.item.ends_with("potion") || &*stack.item == "minecraft:tipped_arrow")
    {
        let scale = match &*stack.item {
            "minecraft:lingering_potion" => 0.25,
            "minecraft:tipped_arrow" => 0.125,
            _ => 1.0,
        };
        for (text, category) in brewing::tooltip(stack, scale, tick_rate, &translate) {
            let color = match category {
                brewing::Category::Beneficial => 0x5555FF,
                brewing::Category::Harmful => 0xFF5555,
                brewing::Category::Neutral => 0xAAAAAA,
            };
            lines.push(Line::legacy(&text).with_color(color));
        }
        for (text, color) in tip::potion_modifier_lines(stack, &translate) {
            lines.push(literal(text, color));
        }
    }
    if shows("minecraft:jukebox_playable") {
        lines.extend(tip::jukebox_line(stack, item_info, &display, &translate).map(grayed));
    }
    if shows("minecraft:trim") {
        lines.extend(trim_line(game, stack));
    }
    for (id, enchantments) in [
        ("minecraft:stored_enchantments", stack.stored_enchantments()),
        ("minecraft:enchantments", stack.enchantments()),
    ] {
        if shows(id) {
            for (text, curse) in e.tooltip_text(enchantments) {
                lines.push(text.with_color(if curse { 0xFF5555 } else { 0xAAAAAA }));
            }
        }
    }
    if shows("minecraft:dyed_color")
        && let Some((text, italic)) = tip::dyed_line(stack, &display, advanced, &translate)
    {
        let line = grayed(text);
        lines.push(if italic { line.italic() } else { line });
    }
    if shows("minecraft:profile") {
        lines.extend(tip::dynamic_profile_line(stack, &display, &translate).map(grayed));
    }
    if shows("minecraft:lore") {
        lines.extend(tip::lore_texts(stack));
    }
    if shows("minecraft:sulfur_cube_content") {
        lines.extend(tip::sulfur_cube_line(stack, &display, &translate));
    }
    // The `UNBREAKABLE` extractor.
    if shows("minecraft:unbreakable") {
        lines.extend(
            tip::unbreakable_line(stack, &display, &translate).map(|s| Line::legacy(&s).with_color(0x5555FF)),
        );
    }
    for (component, title) in [
        ("minecraft:sign_text_front", "sign.front_text"),
        ("minecraft:sign_text_back", "sign.back_text"),
    ] {
        if shows(component) {
            for (text, color) in tip::sign_text_lines(stack, component, title, &display, &translate) {
                lines.push(colored(text, color));
            }
        }
    }
    if shows("minecraft:ominous_bottle_amplifier")
        && let Some((text, color)) = tip::ominous_bottle_line(stack, &display, tick_rate, &translate)
    {
        lines.push(literal(text, color));
    }
    if shows("minecraft:suspicious_stew_effects") {
        for (text, color) in tip::stew_lines(stack, false, &display, tick_rate, &translate) {
            lines.push(literal(text, color));
        }
    }
    if shows("minecraft:block_state") {
        lines.extend(tip::honey_line(stack, &display, &translate).map(grayed));
    }
    if shows("minecraft:entity_data") {
        lines.extend(
            tip::spawn_egg_peaceful_line(
                stack,
                game.items().get(&stack.item),
                game.ui.difficulty == 0,
                &display,
                &|id| game.entity_allowed_in_peaceful(id),
                &translate,
            )
            .map(|s| Line::legacy(&s).with_color(0xFF5555)),
        );
    }
    let block_tag = |tag: &str| {
        let mut blocks: Vec<String> = game
            .items()
            .block_tags
            .get(tag)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        blocks.sort();
        blocks
    };
    for (text, color) in tip::adventure_lines(stack, &display, &block_tag, &translate) {
        lines.push(literal(text, color));
    }
    lines
}

/// The `CONTAINER` extractor: every stack, merged by item when configured.
fn container_section(game: &Game<'_>, stack: &Stack, combine: bool) -> Vec<Line> {
    let Some(data) = stack.data() else { return Vec::new() };
    let mut slots: Vec<&(u8, Stack)> = data.container.iter().collect();
    slots.sort_by_key(|(slot, _)| *slot);
    let mut rows: Vec<(Stack, u32, bool)> = Vec::new();
    for (_, item) in slots {
        if combine && let Some(row) = rows.iter_mut().find(|row| row.0.item == item.item) {
            row.1 += item.count as u32;
        } else {
            // A merged row is a fresh stack of the item: no custom name.
            rows.push((item.clone(), item.count as u32, combine));
        }
    }
    let template = game.translate_with_fallback("item.container.item_count", "%s x%s");
    rows.into_iter()
        .map(|(item, count, fresh)| {
            let name = match item.data().and_then(|d| d.custom_name.as_ref()) {
                Some(name) if !fresh => horizon_client::entity_nbt::name_text(name),
                _ if fresh => Line::literal(game.pack.names.display_item(&item.item)),
                _ => Line::literal(game.stack_hover_name(&item)),
            };
            horizon_client::text::format_translation(&template, &[name, Line::literal(count.to_string())])
                .with_color(horizon_client::text::GRAY)
        })
        .collect()
}

/// `ChargedProjectiles.addToTooltip`.
fn charged_section(game: &Game<'_>, stack: &Stack, lines: &mut Vec<Line>) {
    let charged = stack.data().map_or(&[][..], |d| &d.charged[..]);
    for run in charged.chunk_by(|a, b| a.same_item_same_components(b)) {
        let projectile = &run[0];
        let name = game.stack_hover_name(projectile);
        let line = if run.len() == 1 {
            let mut shown = Line::literal(format!("[{name}]")).with_color(rgb_of(game.rarity_color(projectile)));
            if projectile.custom_name().is_some() {
                shown = shown.italic();
            }
            horizon_client::text::format_translation(
                &game.translate_with_fallback("item.minecraft.crossbow.projectile.single", "Projectile: %s"),
                &[shown],
            )
        } else {
            horizon_client::text::format_translation(
                &game.translate_with_fallback("item.minecraft.crossbow.projectile.multiple", "Projectile: %s x %s"),
                &[Line::literal(run.len().to_string()), Line::literal(name)],
            )
        };
        lines.push(line);
        // The projectile's details, indented by a blank root the mod removes, gray underneath.
        for (text, color) in game.build_stack_tooltip_lines(projectile, true, false, false, false) {
            let color = if color == u32::MAX { horizon_client::text::GRAY } else { rgb_of(color) };
            lines.push(text.with_color(color));
        }
    }
}

/// The `TRIM` extractor: the pattern's line, in the material's colour.
fn trim_line(game: &Game<'_>, stack: &Stack) -> Option<Line> {
    let (material, pattern) = stack
        .data()
        .and_then(|d| d.trim.as_ref())
        .and_then(horizon_client::item_data::trim::named)?;
    let short = |s: &str| s.trim_start_matches("minecraft:").to_owned();
    let key = format!("trim_pattern.minecraft.{}", short(pattern));
    let name = game.pack.names.display_get(&key).unwrap_or_else(|| short(pattern));
    // `data/minecraft/trim_material/*.json`: `description.color`.
    let color = match short(material).as_str() {
        "quartz" => 0xE3D4C4,
        "iron" => 0xECECEC,
        "netherite" => 0x625859,
        "redstone" => 0x971607,
        "copper" => 0xB4684D,
        "gold" => 0xDEB12D,
        "emerald" => 0x11A036,
        "diamond" => 0x6EECD2,
        "lapis" => 0x416E97,
        "amethyst" => 0x9A5CC6,
        "resin" => 0xFC7812,
        _ => horizon_client::text::GRAY,
    };
    Some(Line::literal(name).with_color(color))
}

/// `AttributeModifiersTooltipComponent`: one line per modifier, no slot headings, blue or red.
/// Horizon keeps no `ItemAttributeModifiers.Display` of a modifier, so each reads as the default.
fn attribute_section(game: &Game<'_>, stack: &Stack) -> Vec<Line> {
    let mut modifiers = horizon_client::item_attributes::attribute_modifiers(stack, game.items()).into_owned();
    modifiers.extend(game.active_enchantment_definitions().modifier_rows(stack));
    let translate = |k: &str| game.pack.names.display_get(k);
    let mut lines = Vec::new();
    for group in [
        "any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body", "saddle",
    ] {
        for row in modifiers.iter().filter(|m| m.slot == group) {
            let mut amount = row.amount;
            match row.id.as_str() {
                "minecraft:base_attack_damage" => amount += base_value(game, "minecraft:attack_damage", 1.0),
                "minecraft:base_attack_speed" => {
                    amount += base_value(game, "minecraft:attack_speed", horizon_client::attack_strength::BASE_ATTACK_SPEED)
                }
                _ => {}
            }
            let operation = match row.operation.as_str() {
                "add_multiplied_base" => 1,
                "add_multiplied_total" => 2,
                _ => 0,
            };
            let path = row.attribute.strip_prefix("minecraft:").unwrap_or(&row.attribute);
            let scaled = if operation != 0 {
                amount * 100.0
            } else if path == "knockback_resistance" {
                amount * 10.0
            } else {
                amount
            };
            let (kind, shown) = if amount > 0.0 {
                ("plus", scaled)
            } else if amount < 0.0 {
                ("take", -scaled)
            } else {
                continue;
            };
            let key = format!("attribute.modifier.{kind}.{operation}");
            let template = translate(&key).unwrap_or(key);
            let name_key = format!("attribute.name.{path}");
            let name = translate(&name_key).unwrap_or(name_key);
            // `ATTRIBUTE_MODIFIER_FORMAT`: `#.##`.
            let number = format!("{shown:.2}");
            let number = number.trim_end_matches('0').trim_end_matches('.').to_owned();
            let line = horizon_client::text::format_translation(&template, &[Line::literal(number), Line::literal(name)]);
            lines.push(line.with_color(attribute_style_color(game, &row.attribute, path, amount > 0.0)));
        }
    }
    lines
}

/// `Attribute.getStyle(rises)`.
fn attribute_style_color(game: &Game<'_>, attribute: &str, path: &str, rises: bool) -> u32 {
    use horizon_world::attributes::Sentiment;
    let (blue, red, gray) = (0x5555FF, 0xFF5555, 0xAAAAAA);
    let sentiment = match path {
        "burning_time" | "fall_damage_multiplier" => Sentiment::Negative,
        "gravity" | "scale" | "waypoint_transmit_range" | "waypoint_receive_range" => Sentiment::Neutral,
        _ => game.attribute_style(attribute, false).map_or(Sentiment::Positive, |s| s.tooltip.sentiment),
    };
    match sentiment {
        Sentiment::Positive => {
            if rises {
                blue
            } else {
                red
            }
        }
        Sentiment::Neutral => gray,
        Sentiment::Negative => {
            if rises {
                red
            } else {
                blue
            }
        }
    }
}

/// `Player.getAttributeBaseValue`: the attribute's default where the player has none.
fn base_value(game: &Game<'_>, name: &str, default: f64) -> f64 {
    game.player
        .as_ref()
        .and_then(|player| {
            let key = player.attributes.key(name)?;
            let handle = player.attributes.lookup(Some(&key))?;
            player.attributes.instance(&handle).ok().map(|value| value.base_value())
        })
        .unwrap_or(default)
}
