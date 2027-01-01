//! Rustematica — native Rust мод схем построек для Horizon.

pub mod commands;
pub mod config;
pub mod editor;
pub mod errors;
pub mod gui;
pub mod hotkeys;
pub mod ids;
pub mod keybinds;
pub mod interaction;
pub mod json;
pub mod material_list;
pub mod placement;
pub mod persistence;
pub mod render;
pub mod schematic;
pub mod state;
pub mod compare;
pub mod screens;
pub mod version_compat;

#[cfg(test)]
mod integration_tests;

pub use config::Config;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use mod_api::{self, Hooks};
use uuid::Uuid;

use crate::compare::block_state::CellStatus;
use crate::compare::report::ComparisonReport;
use crate::compare::scan::{scan_placement_detailed, HostWorldProvider};
use crate::gui::{
    apply_scroll, ensure_materials_cache, hit_test_gui, render_gui, GuiAction, SCROLL_BUTTON_STEP,
    TAB_COUNT, WHEEL_STEP,
};
use crate::interaction::easy_place::PlaceTarget;
use crate::placement::placement::{ComparisonMode, LayerMode, Placement, PlacementMode, RenderStyle};
use crate::schematic::transform::LocalBlockPos;
use crate::state::{ComparisonCache, ModState};

/// Основной хуки мода.
#[derive(Default)]
pub struct SchematicHooks {
    /// Global mod state.
    state: Arc<Mutex<ModState>>,
    /// Ghost renderer state (runtime blockstate and model caches).
    ghost_renderer: Arc<Mutex<render::GhostRendererState>>,
}

/// ID мода для хуков Horizon.
const MOD_ID: &str = "rustematica";

/// Радиус отображения призрачных блоков (в блоках).
const GHOST_VIEW_DISTANCE: f64 = 96.0;
/// Интервал авто-проверки мира в тиках (около 2 секунд).
const AUTO_VERIFY_TICKS: i32 = 40;
/// Интервал авто-обновления схем из папки `schemas/` в тиках (около 2 секунд).
const AUTO_SCHEMA_REFRESH_TICKS: i32 = 40;
/// Шаг изменения прозрачности.
const OPACITY_STEP: i32 = 15;

fn short_uuid(id: &Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

fn short_dim(dim: &str) -> &str {
    dim.strip_prefix("minecraft:").unwrap_or(dim)
}

/// Collect candidate standalone model ids for every block referenced by the
/// loaded schematics. The host's block registry is handled separately in
/// `standalone_models`, so schematics loaded later also have candidates.
fn schema_candidate_models(state: &ModState) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for schema in state.schemas.values() {
        for region in &schema.regions {
            for entry in region.palette.iter() {
                if entry.is_air() {
                    continue;
                }
                out.extend(render::candidate_models_for_block(&entry.block_id));
            }
        }
    }
    out
}

fn dye_rgb(name: &str) -> u32 {
    match name {
        "white" => 0xE8ECEC,
        "orange" => 0xE07820,
        "magenta" => 0xC050C0,
        "light_blue" => 0x6AA8D8,
        "yellow" => 0xE0C030,
        "lime" => 0x80C030,
        "pink" => 0xE890A8,
        "gray" => 0x4A5058,
        "light_gray" => 0x9AA0A0,
        "cyan" => 0x208890,
        "purple" => 0x7A30A8,
        "blue" => 0x3038A8,
        "brown" => 0x704020,
        "green" => 0x4A7020,
        "red" => 0xA82820,
        "black" => 0x202428,
        _ => 0xC0C0C0,
    }
}

/// Приблизительный цвет для fallback-куба (полупрозрачные модели вроде стекла).
fn approximate_block_rgb(block_id: &str) -> Option<u32> {
    if block_id == "minecraft:glass" {
        return Some(0xDCECF0);
    }
    if let Some(path) = block_id.strip_prefix("minecraft:") {
        if let Some(dye) = path.strip_suffix("_stained_glass") {
            return Some(dye_rgb(dye));
        }
    }
    match block_id {
        "minecraft:tinted_glass" => Some(0x302838),
        "minecraft:ice" | "minecraft:packed_ice" | "minecraft:frosted_ice" | "minecraft:blue_ice" => {
            Some(0x9BB8F0)
        }
        "minecraft:water" | "minecraft:flowing_water" => Some(0x3F76E4),
        "minecraft:lava" | "minecraft:flowing_lava" => Some(0xE06010),
        "minecraft:slime_block" => Some(0x80C070),
        "minecraft:honey_block" => Some(0xF0A020),
        _ => None,
    }
}

/// Цвет fallback-куба: статус сравнения, иначе цвет материала (стекло и т.п.).
fn fallback_block_color(block: &render::GhostBlockData) -> u32 {
    let raw_alpha = ((block.color >> 24) & 0xFF) as u8;
    let alpha = effective_ghost_alpha(block.status, raw_alpha);
    let block_id = block
        .state_string
        .split('[')
        .next()
        .unwrap_or(&block.state_string);
    if block_id == "minecraft:air" {
        // Маркер/лишний блок: цвет уже задан вызывающей стороной.
        return block.color;
    }
    if let Some(status) = block.status {
        if matches!(status, CellStatus::Extra) {
            return block.color;
        }
        if matches!(
            status,
            CellStatus::WrongBlock | CellStatus::WrongState
        ) {
            return ((alpha as u32) << 24) | 0x00FF_2424;
        }
        if status == CellStatus::Match || block.color_by_status {
            return ((alpha as u32) << 24) | render::status_rgb(Some(status));
        }
    }
    let approx = approximate_block_rgb(block_id);
    let rgb = approx.unwrap_or(0xB8BCC8);
    let fallback_alpha = if approx.is_some() {
        alpha.min(150)
    } else {
        alpha
    };
    ((fallback_alpha as u32) << 24) | rgb
}

/// Итоговая прозрачность: установленные блоки (Match) сильно приглушаются,
/// отсутствующие и неправильные остаются хорошо видимыми.
fn effective_ghost_alpha(status: Option<CellStatus>, alpha: u8) -> u8 {
    render::ghost_alpha(status, alpha)
}

/// Тонировка модели блока: натуральные цвета вне сравнения и подсветка статуса.
fn ghost_model_tint(status: Option<CellStatus>, alpha: u8) -> u32 {
    let alpha = effective_ghost_alpha(status, alpha);
    ((alpha as u32) << 24) | render::status_rgb(status)
}

fn player_position(host: &dyn mod_api::ClientHost) -> Option<[f64; 3]> {
    host.local_player()
        .and_then(|p| p.entity().position(host))
}

fn player_origin(host: &dyn mod_api::ClientHost) -> Option<LocalBlockPos> {
    player_position(host).map(|p| {
        LocalBlockPos::new(p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32)
    })
}

fn player_world_y(host: &dyn mod_api::ClientHost) -> Option<i32> {
    player_position(host).map(|p| p[1].floor() as i32)
}

/// Записать краткий отчёт о схемах в `<storage>/debug.log` для диагностики.
fn write_schema_debug_log(state: &ModState, summary: &crate::state::SchemaSyncSummary) {
    let mut log = String::new();
    log.push_str(&format!(
        "schemas_dir: {}\n",
        state.storage.schemas_dir().display()
    ));
    log.push_str(&format!("index entries: {}\n", state.schema_index.entries.len()));
    let mut keys: Vec<&String> = state.schemas.keys().collect();
    keys.sort();
    for key in keys {
        if let Some(schema) = state.schemas.get(key) {
            log.push_str(&format!(
                "OK {} -> regions={} blocks={}\n",
                key,
                schema.region_count(),
                schema.total_block_count()
            ));
        }
    }
    for (file, error) in &summary.failed {
        log.push_str(&format!("ERR {} -> {}\n", file, error));
    }
    log.push_str(&format!("loaded in cache: {}\n", state.schemas.len()));
    let path = state.storage.base_dir.join("debug.log");
    let _ = std::fs::write(path, log);
}

/// Перечитать каталог схем и догрузить новые/изменённые `.litematic`/`.schem`
/// в кэш (без принудительного перечитывания неизменённых файлов).
fn load_all_schemas(state: &mut ModState) -> crate::state::SchemaSyncSummary {
    let summary = state.sync_schemas_from_folder(None, false);
    if summary.changed() {
        write_schema_debug_log(state, &summary);
    }
    summary
}

/// Полностью перечитать схемы из storage и нормализовать их palette states
/// по block metadata запущенной игры.
fn load_all_schemas_with_host(
    host: &dyn mod_api::ClientHost,
    state: &mut ModState,
) -> crate::state::SchemaSyncSummary {
    let summary = state.sync_schemas_from_folder(Some(host), true);
    write_schema_debug_log(state, &summary);
    summary
}

/// Авто-обновление схем из папки: перечитывает только новые/изменённые файлы
/// и выгружает исчезнувшие.
fn auto_refresh_schemas_with_host(
    host: &dyn mod_api::ClientHost,
    state: &mut ModState,
) -> crate::state::SchemaSyncSummary {
    let summary = state.sync_schemas_from_folder(Some(host), false);
    if summary.changed() {
        write_schema_debug_log(state, &summary);
    }
    summary
}

// ─── Проверка мира ───

/// Проверить размещение по текущему миру и сохранить результат в кэш.
fn verify_placement(host: &dyn mod_api::ClientHost, state: &mut ModState, id: Uuid) -> bool {
    let Some(pl) = state.placement_clone(id) else {
        return false;
    };
    if pl.dimension != state.dimension {
        state.status_message = Some(format!(
            "Verify: placement is in {}, current dimension is {}",
            short_dim(&pl.dimension),
            short_dim(&state.dimension)
        ));
        return false;
    }
    let dim = state.dimension.clone();
    let Some(provider) = HostWorldProvider::new(host, &dim) else {
        state.status_message = Some("Verify: world is not loaded yet".into());
        return false;
    };
    let py = player_world_y(host);
    let (chunks, cells) = scan_placement_detailed(&pl, &provider, py);
    let report = ComparisonReport::from_chunk_results(chunks);
    state.comparisons.insert(
        id,
        ComparisonCache {
            report,
            cells,
            dimension: dim,
        },
    );
    true
}

fn report_summary(report: &ComparisonReport) -> String {
    format!(
        "{} {:.0}% | ok {} miss {} wrong {} state {} extra {}",
        report.primary_status(),
        report.completion_percent(),
        report.matches,
        report.missing,
        report.wrong_blocks,
        report.wrong_states,
        report.extras
    )
}

// ─── Слои и стили ───

fn placement_max_layer(pl: &Placement) -> i32 {
    pl.schematic
        .bounds()
        .map(|b| (b.4 - b.1).max(0))
        .unwrap_or(0)
}

fn layer_anchor(pl: &Placement) -> i32 {
    match &pl.layer_mode {
        LayerMode::Single { layer } => *layer,
        LayerMode::Range { min_layer, .. } => *min_layer,
        LayerMode::AllAbove { min_layer } => *min_layer,
        LayerMode::AllBelow { max_layer } => *max_layer,
        _ => 0,
    }
}

fn step_placement_layer(pl: &mut Placement, delta: i32) {
    let max = placement_max_layer(pl);
    let current = match &pl.layer_mode {
        LayerMode::Single { layer } => *layer,
        _ => layer_anchor(pl),
    };
    let next = (current + delta).clamp(0, max);
    pl.layer_mode = LayerMode::Single { layer: next };
}

fn normalize_layer_mode(mode: LayerMode, max: i32) -> LayerMode {
    match mode {
        LayerMode::Single { layer } => LayerMode::Single {
            layer: layer.clamp(0, max),
        },
        LayerMode::Range {
            min_layer,
            max_layer,
        } => {
            let lo = min_layer.clamp(0, max);
            let hi = max_layer.clamp(0, max);
            LayerMode::Range {
                min_layer: lo.min(hi),
                max_layer: lo.max(hi),
            }
        }
        LayerMode::AllAbove { min_layer } => LayerMode::AllAbove {
            min_layer: min_layer.clamp(0, max),
        },
        LayerMode::AllBelow { max_layer } => LayerMode::AllBelow {
            max_layer: max_layer.clamp(0, max),
        },
        other => other,
    }
}

fn placement_range_shrink(pl: &mut Placement) {
    let max = placement_max_layer(pl);
    let anchor = layer_anchor(pl).clamp(0, max);
    pl.layer_mode = match &pl.layer_mode {
        LayerMode::Range {
            min_layer,
            max_layer,
        } => {
            let lo = (*min_layer).min(*max_layer).clamp(0, max);
            let hi = (*min_layer).max(*max_layer).clamp(0, max);
            LayerMode::Range {
                min_layer: lo,
                max_layer: if hi > lo { hi - 1 } else { hi },
            }
        }
        LayerMode::Single { layer } => {
            let lo = (*layer).clamp(0, max);
            LayerMode::Range {
                min_layer: lo,
                max_layer: lo,
            }
        }
        _ => LayerMode::Range {
            min_layer: anchor,
            max_layer: anchor,
        },
    };
}

fn placement_range_expand(pl: &mut Placement) {
    let max = placement_max_layer(pl);
    let anchor = layer_anchor(pl).clamp(0, max);
    pl.layer_mode = match &pl.layer_mode {
        LayerMode::Range {
            min_layer,
            max_layer,
        } => {
            let lo = (*min_layer).min(*max_layer).clamp(0, max);
            let hi = (*min_layer).max(*max_layer).clamp(0, max);
            LayerMode::Range {
                min_layer: lo,
                max_layer: (hi + 1).min(max),
            }
        }
        LayerMode::Single { layer } => {
            let lo = (*layer).clamp(0, max);
            LayerMode::Range {
                min_layer: lo,
                max_layer: (lo + 2).min(max),
            }
        }
        _ => LayerMode::Range {
            min_layer: anchor,
            max_layer: (anchor + 2).min(max),
        },
    };
}

fn next_render_style(style: &RenderStyle) -> RenderStyle {
    match style {
        RenderStyle::All => RenderStyle::Missing,
        RenderStyle::Missing => RenderStyle::WrongBlock,
        RenderStyle::WrongBlock => RenderStyle::RegionOutline,
        RenderStyle::RegionOutline => RenderStyle::OriginMarker,
        RenderStyle::OriginMarker => RenderStyle::All,
    }
}

fn next_comparison_mode(mode: &ComparisonMode) -> ComparisonMode {
    match mode {
        ComparisonMode::Off => ComparisonMode::On,
        ComparisonMode::On => ComparisonMode::OnHighlight,
        ComparisonMode::OnHighlight => ComparisonMode::Off,
    }
}

// ─── Easy Place ───

/// Блок, соседний с гранью, в которую попал луч взгляда.
pub fn adjacent_target_from_hit(
    bx: i32,
    by: i32,
    bz: i32,
    hx: f64,
    hy: f64,
    hz: f64,
) -> (i32, i32, i32) {
    let fx = (hx - bx as f64).clamp(0.0, 1.0);
    let fy = (hy - by as f64).clamp(0.0, 1.0);
    let fz = (hz - bz as f64).clamp(0.0, 1.0);
    let dx = fx.min(1.0 - fx);
    let dy = fy.min(1.0 - fy);
    let dz = fz.min(1.0 - fz);
    if dx <= dy && dx <= dz {
        (bx + if fx < 0.5 { -1 } else { 1 }, by, bz)
    } else if dy <= dz {
        (bx, by + if fy < 0.5 { -1 } else { 1 }, bz)
    } else {
        (bx, by, bz + if fz < 0.5 { -1 } else { 1 })
    }
}

/// Кандидаты ID предмета в инвентаре для блока схемы.
pub fn item_candidates(block_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |id: String| {
        if !out.contains(&id) {
            out.push(id);
        }
    };
    push(block_id.to_string());
    let path = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    if let Some(base) = path.strip_suffix("_wall_hanging_sign") {
        push(format!("minecraft:{base}_hanging_sign"));
    }
    if let Some(base) = path.strip_suffix("_wall_sign") {
        push(format!("minecraft:{base}_sign"));
    }
    if let Some(base) = path.strip_suffix("_wall_torch") {
        push(format!("minecraft:{base}_torch"));
    }
    if let Some(base) = path.strip_suffix("_wall_fan") {
        push(format!("minecraft:{base}_fan"));
    }
    if let Some(base) = path.strip_suffix("_wall_banner") {
        push(format!("minecraft:{base}_banner"));
    }
    if path.ends_with("_wall_banner") || path.ends_with("_banner") {
        push("minecraft:banner".to_string());
    }
    if path.ends_with("_wall_sign") || path.ends_with("_sign") {
        push("minecraft:sign".to_string());
    }
    match block_id {
        "minecraft:redstone_wire" => push("minecraft:redstone".to_string()),
        "minecraft:tripwire" => push("minecraft:string".to_string()),
        "minecraft:wall_torch" => push("minecraft:torch".to_string()),
        "minecraft:water" | "minecraft:flowing_water" => {
            push("minecraft:water_bucket".to_string())
        }
        "minecraft:lava" | "minecraft:flowing_lava" => push("minecraft:lava_bucket".to_string()),
        "minecraft:farmland" | "minecraft:dirt_path" => push("minecraft:dirt".to_string()),
        "minecraft:snow_layer" => push("minecraft:snow".to_string()),
        "minecraft:cocoa" => push("minecraft:cocoa_beans".to_string()),
        "minecraft:kelp_plant" => push("minecraft:kelp".to_string()),
        "minecraft:big_dripleaf_stem" => push("minecraft:big_dripleaf".to_string()),
        "minecraft:cave_vines_plant" => push("minecraft:glow_berries".to_string()),
        "minecraft:cave_vines" => {
            push("minecraft:glow_berries".to_string());
            push("minecraft:cave_vines".to_string());
        }
        "minecraft:wall_mushroom" => push("minecraft:brown_mushroom".to_string()),
        _ => {}
    }
    out
}

fn placement_block_at(
    pl: &Placement,
    wx: i32,
    wy: i32,
    wz: i32,
    player_y: Option<i32>,
) -> Option<(String, String)> {
    if !pl.visible {
        return None;
    }
    let (sx, sy, sz) = pl.world_to_schematic(wx, wy, wz)?;
    let region = pl.schematic.region_at(sx, sy, sz)?;
    let layer = pl.layer_of_schematic_y(sy);
    if !pl.layer_matches(layer, player_y) {
        return None;
    }
    let palette_id = region.palette_id_at(sx, sy, sz)?;
    let entry = region.palette.get(palette_id)?;
    if entry.is_air() {
        return None;
    }
    Some((entry.block_id.clone(), entry.state_string().to_string()))
}

/// Найти блок схемы в мировой позиции (сначала в текущем размещении, затем в остальных).
fn schematic_block_at(
    state: &ModState,
    wx: i32,
    wy: i32,
    wz: i32,
    player_y: Option<i32>,
) -> Option<(String, String)> {
    let mut order: Vec<Uuid> = Vec::with_capacity(state.placements.len());
    if let Some(id) = state.current_placement {
        order.push(id);
    }
    for p in &state.placements {
        if let Ok(pl) = p.read() {
            if Some(pl.id) != state.current_placement {
                order.push(pl.id);
            }
        }
    }
    for id in order {
        let Some(pl) = state.placement_clone(id) else {
            continue;
        };
        if pl.dimension != state.dimension {
            continue;
        }
        if let Some(found) = placement_block_at(&pl, wx, wy, wz, player_y) {
            return Some(found);
        }
    }
    None
}

pub(crate) enum EasyPlacePrep {
    /// Цели нет: обычное действие игрока не трогаем.
    NoTarget,
    /// Слот выбран (если нужно), ванильный `key.use` поставит нужный блок.
    Ready,
    /// Нужного предмета нет в хотбаре или слот недоступен: блокируем `key.use`,
    /// но Easy Place не выключаем — он заработает сам, когда предмет появится.
    Blocked(String),
}

/// Найти слот хотбара с нужным предметом. На клиенте нет прямого чтения
/// слотов хотбара, зато `select_hotbar_slot` + `local_held_stack` дают
/// точный ответ; при отсутствии предмета возвращаем исходный слот.
fn find_hotbar_slot_with_item(host: &mut dyn mod_api::ClientHost, block_id: &str) -> Option<u8> {
    let candidates = item_candidates(block_id);
    let original = host
        .local_player()
        .and_then(|p| p.selected_slot(host));
    for slot in 0..9u8 {
        if host.select_hotbar_slot(slot).is_err() {
            continue;
        }
        if let Some(stack) = host.local_held_stack(mod_api::Hand::Main) {
            let item_id = stack.item().id(host);
            if candidates.iter().any(|c| *c == item_id) {
                return Some(slot);
            }
        }
    }
    if let Some(orig) = original {
        if orig <= 8 {
            let _ = host.select_hotbar_slot(orig as u8);
        }
    }
    None
}

fn stack_matches_candidates(
    host: &dyn mod_api::ClientHost,
    stack: &mod_api::ItemStack,
    candidates: &[String],
) -> bool {
    let item_id = stack.item().id(host);
    candidates.iter().any(|c| *c == item_id)
}

/// Автовыбор из инвентаря: если предмета нет в хотбаре, ищем его в основном
/// инвентаре (слоты 9..=35 меню игрока) и меняем местами с текущим слотом
/// хотбара обычным menu-кликом (`Swap`). Возвращает true, если предмет теперь
/// в выбранной руке.
fn pull_item_from_inventory(host: &mut dyn mod_api::ClientHost, block_id: &str) -> bool {
    let candidates = item_candidates(block_id);
    let Some(player) = host.local_player() else {
        return false;
    };
    let Some(menu) = player.container_menu(host) else {
        return false;
    };
    let Some(selected) = player.selected_slot(host) else {
        return false;
    };
    if selected > 8 {
        return false;
    }
    let Some(slot_count) = menu.slot_count(host) else {
        return false;
    };
    let mut main_slot = None;
    for slot in 9..=35usize {
        if slot >= slot_count {
            break;
        }
        if let Some(Some(stack)) = menu.slot(host, slot) {
            if stack_matches_candidates(host, &stack, &candidates) {
                main_slot = Some(slot);
                break;
            }
        }
    }
    let Some(slot) = main_slot else {
        return false;
    };
    let submitted = menu.click(
        host,
        &[mod_api::MenuClick::Swap {
            slot,
            with: mod_api::SwapWith::Hotbar(selected as u8),
        }],
    );
    if !submitted {
        return false;
    }
    // Слот хотбара уже выбран; проверяем, что клиентская предсказанная рука
    // содержит нужный предмет (сервер может поправить позже).
    host.local_held_stack(mod_api::Hand::Main)
        .map(|stack| stack_matches_candidates(host, &stack, &candidates))
        .unwrap_or(false)
}

fn easy_place_notice(host: &mut dyn mod_api::ClientHost, state: &mut ModState, message: String) {
    if state.easy_place.last_error.as_deref() != Some(message.as_str()) {
        let _ = host.show_action_bar(mod_api::Text::literal(message.clone()));
    }
    state.easy_place.last_error = Some(message.clone());
    state.status_message = Some(message);
}

/// Подготовить Easy Place к обычному нажатию `key.use` игрока: найти блок схемы
/// под прицелом, при необходимости выбрать нужный слот хотбара. Никаких
/// собственных кликов мод не отправляет — установку делает ванильный `key.use`.
pub(crate) fn easy_place_prepare(
    host: &mut dyn mod_api::ClientHost,
    state: &mut ModState,
) -> EasyPlacePrep {
    if host.current_screen().is_some() {
        state.easy_place.target = None;
        return EasyPlacePrep::NoTarget;
    }
    let Some((_dist, hit)) = host.view_hit() else {
        state.easy_place.target = None;
        state.easy_place.last_error = None;
        return EasyPlacePrep::NoTarget;
    };
    let (tx, ty, tz) = adjacent_target_from_hit(
        hit.block_x,
        hit.block_y,
        hit.block_z,
        hit.x,
        hit.y,
        hit.z,
    );
    let py = player_world_y(host);
    let Some((block_id, _state_str)) = schematic_block_at(state, tx, ty, tz, py) else {
        state.easy_place.target = None;
        state.easy_place.last_error = None;
        return EasyPlacePrep::NoTarget;
    };

    if let Some(eye) = host
        .local_player()
        .and_then(|p| p.entity().eye_position(host))
    {
        let dx = (tx as f64 + 0.5) - eye[0];
        let dy = (ty as f64 + 0.5) - eye[1];
        let dz = (tz as f64 + 0.5) - eye[2];
        if (dx * dx + dy * dy + dz * dz).sqrt() > 5.6 {
            state.easy_place.target = None;
            return EasyPlacePrep::NoTarget;
        }
    }

    let found_hotbar = find_hotbar_slot_with_item(host, &block_id).is_some();
    if !found_hotbar && !pull_item_from_inventory(host, &block_id) {
        state.easy_place.target = None;
        let message = format!(
            "Easy Place: no {} in inventory (waiting, Easy Place stays on)",
            block_id
        );
        easy_place_notice(host, state, message.clone());
        return EasyPlacePrep::Blocked(message);
    }

    state.easy_place.target = Some(PlaceTarget::new(tx, ty, tz, block_id.clone()));
    if state.easy_place.last_error.take().is_some() {
        let _ = host.show_action_bar(mod_api::Text::literal(format!("Easy Place: {}", block_id)));
    }
    state.status_message = Some(format!(
        "Easy Place: {} at {}, {}, {}",
        block_id, tx, ty, tz
    ));
    EasyPlacePrep::Ready
}

fn scroll_placement_into_view(state: &mut ModState) {
    const VISIBLE: usize = 2;
    let ids = state.placement_ids();
    if let Some(cur) = state.current_placement {
        if let Some(idx) = ids.iter().position(|id| *id == cur) {
            let max_scroll = ids.len().saturating_sub(VISIBLE);
            let scroll = state.ui_scroll[1].min(max_scroll);
            if idx < scroll {
                state.ui_scroll[1] = idx;
            } else if idx >= scroll + VISIBLE {
                state.ui_scroll[1] = (idx + 1).saturating_sub(VISIBLE).min(max_scroll);
            }
        }
    }
}

fn with_current_placement<F: FnOnce(&mut Placement)>(
    state: &mut ModState,
    f: F,
) -> Option<Uuid> {
    let id = state.current_placement?;
    if state.update_placement(id, f) {
        Some(id)
    } else {
        None
    }
}

fn apply_gui_action(
    host: &dyn mod_api::ClientHost,
    state: &mut ModState,
    action: GuiAction,
    view_size: [f32; 2],
) {
    apply_gui_action_inner(host, state, action, view_size);
    ensure_materials_cache(state);
}

fn apply_gui_action_inner(
    host: &dyn mod_api::ClientHost,
    state: &mut ModState,
    action: GuiAction,
    view_size: [f32; 2],
) {
    let current_id = state.current_placement;
    match action {
        GuiAction::SwitchTab(tab) => {
            state.current_tab = tab.min(TAB_COUNT - 1);
        }
        GuiAction::ScrollUp => {
            apply_scroll(
                state,
                -(SCROLL_BUTTON_STEP as i32),
                view_size[0],
                view_size[1],
            );
        }
        GuiAction::ScrollDown => {
            apply_scroll(state, SCROLL_BUTTON_STEP as i32, view_size[0], view_size[1]);
        }
        GuiAction::SelectSchema(key) => {
            if state.select_schema(&key) {
                let _ = state.save_persistent_state();
                state.status_message =
                    Some(format!("Schema selected: {} (press Add placement)", key));
            }
        }
        GuiAction::AddPlacement => {
            let Some(origin) = player_origin(host) else {
                state.status_message = Some("Add placement: player position unavailable".into());
                return;
            };
            match state.add_selected_placement(origin) {
                Some(id) => {
                    state.current_placement = Some(id);
                    state.comparisons.remove(&id);
                    scroll_placement_into_view(state);
                    let _ = state.save_persistent_state();
                    state.status_message = Some(format!(
                        "Added placement {} at {}, {}, {}",
                        short_uuid(&id),
                        origin.x,
                        origin.y,
                        origin.z
                    ));
                }
                None => {
                    state.status_message = Some("Select a schema first (Schemas tab)".into());
                }
            }
        }
        GuiAction::ReloadSchemas => {
            let summary = load_all_schemas_with_host(host, state);
            let count = state.schemas.len();
            let dir = state.storage.schemas_dir().display().to_string();
            state.status_message = Some(match summary.status_line() {
                Some(detail) => format!("Reloaded {} schema(s) from {dir} ({detail})", count),
                None => format!("Reloaded {} schema(s) from {dir}", count),
            });
        }
        GuiAction::SelectPlacement(id) => {
            state.current_placement = Some(id);
            state.state_dirty = true;
            let _ = state.save_persistent_state();
            state.status_message = Some(format!("Selected placement {}", short_uuid(&id)));
        }
        GuiAction::DeletePlacement => {
            let Some(id) = current_id else {
                state.status_message = Some("No active placement".into());
                return;
            };
            if state.remove_placement(id) {
                let _ = state.save_persistent_state();
                state.status_message = Some(format!("Deleted placement {}", short_uuid(&id)));
            }
        }
        GuiAction::RotateCcw => {
            if let Some(id) = with_current_placement(state, |p| p.rotate_ccw()) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                let rot = state
                    .placement_clone(id)
                    .map(|p| p.rotation.degrees())
                    .unwrap_or(0);
                state.status_message = Some(format!("Rotated {} to {} deg CCW", short_uuid(&id), rot));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::RotateCw => {
            if let Some(id) = with_current_placement(state, |p| p.rotate_cw()) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                let rot = state
                    .placement_clone(id)
                    .map(|p| p.rotation.degrees())
                    .unwrap_or(0);
                state.status_message = Some(format!("Rotated {} to {} deg CW", short_uuid(&id), rot));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::Mirror => {
            if let Some(id) = with_current_placement(state, |p| p.toggle_mirror()) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                let mirror = state
                    .placement_clone(id)
                    .map(|p| p.mirror.as_str().to_string())
                    .unwrap_or_default();
                state.status_message = Some(format!("Mirror {}: {}", short_uuid(&id), mirror));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::MoveToPlayer => {
            let Some(origin) = player_origin(host) else {
                state.status_message = Some("Player position unavailable".into());
                return;
            };
            let mut placed = origin;
            if let Some(id) = with_current_placement(state, |p| {
                placed = p.origin_for_world_min(origin);
                p.origin = placed;
            }) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                state.status_message = Some(format!(
                    "Moved {} to {}, {}, {}",
                    short_uuid(&id),
                    placed.x,
                    placed.y,
                    placed.z
                ));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::ToggleVisible => {
            if let Some(id) = with_current_placement(state, |p| p.toggle_visibility()) {
                let _ = state.save_persistent_state();
                let visible = state
                    .placement_clone(id)
                    .map(|p| p.visible)
                    .unwrap_or(false);
                state.status_message = Some(format!(
                    "Placement {}: {}",
                    short_uuid(&id),
                    if visible { "visible" } else { "hidden" }
                ));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::StyleNext => {
            if let Some(id) = with_current_placement(state, |p| {
                p.render_style = next_render_style(&p.render_style);
            }) {
                let _ = state.save_persistent_state();
                let style = state
                    .placement_clone(id)
                    .map(|p| p.render_style.as_str().to_string())
                    .unwrap_or_default();
                state.status_message = Some(format!("Render style: {}", style));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::CompareNext => {
            if let Some(id) = with_current_placement(state, |p| {
                p.comparison_mode = next_comparison_mode(&p.comparison_mode);
            }) {
                let _ = state.save_persistent_state();
                let mode = state
                    .placement_clone(id)
                    .map(|p| p.comparison_mode.clone())
                    .unwrap_or(ComparisonMode::Off);
                if mode != ComparisonMode::Off {
                    if verify_placement(host, state, id) {
                        if let Some(cache) = state.comparisons.get(&id) {
                            state.status_message =
                                Some(format!("Verify ({}): {}", mode.as_str(), report_summary(&cache.report)));
                        }
                    }
                } else {
                    state.status_message = Some("Compare mode: off".into());
                }
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::RunVerify => {
            let Some(id) = current_id else {
                state.status_message = Some("No active placement".into());
                return;
            };
            if state
                .placement_clone(id)
                .map(|p| p.comparison_mode == ComparisonMode::Off)
                .unwrap_or(false)
            {
                state.update_placement(id, |p| p.comparison_mode = ComparisonMode::On);
            }
            let _ = state.save_persistent_state();
            if verify_placement(host, state, id) {
                if let Some(cache) = state.comparisons.get(&id) {
                    state.status_message = Some(format!("Verify: {}", report_summary(&cache.report)));
                }
            }
        }
        GuiAction::OpacityDown => {
            if with_current_placement(state, |p| {
                p.opacity = (p.opacity as i32 - OPACITY_STEP).clamp(0, 255) as u8;
            })
            .is_some()
            {
                let _ = state.save_persistent_state();
                let op = state.current_placement_clone().map(|p| p.opacity).unwrap_or(0);
                state.status_message = Some(format!("Placement opacity: {}", op));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::OpacityUp => {
            if with_current_placement(state, |p| {
                p.opacity = (p.opacity as i32 + OPACITY_STEP).clamp(0, 255) as u8;
            })
            .is_some()
            {
                let _ = state.save_persistent_state();
                let op = state.current_placement_clone().map(|p| p.opacity).unwrap_or(0);
                state.status_message = Some(format!("Placement opacity: {}", op));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::SetLayerMode(mode) => {
            if let Some(id) = with_current_placement(state, |p| {
                let max = placement_max_layer(p);
                p.layer_mode = normalize_layer_mode(mode, max);
            }) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                state.status_message = Some("Layer mode updated".into());
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::LayerDown | GuiAction::LayerUp => {
            let delta = if matches!(action, GuiAction::LayerUp) { 1 } else { -1 };
            if let Some(id) = with_current_placement(state, |p| step_placement_layer(p, delta)) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                let layer = state.current_placement_clone().map(|p| layer_anchor(&p)).unwrap_or(0);
                state.status_message = Some(format!("Layer: {}", layer));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::LayerToPlayer => {
            let Some(py) = player_world_y(host) else {
                state.status_message = Some("Player position unavailable".into());
                return;
            };
            if let Some(id) = with_current_placement(state, |p| {
                let max = placement_max_layer(p);
                let layer = p.layer_of_world_y(py).clamp(0, max);
                p.layer_mode = LayerMode::Single { layer };
            }) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                let layer = state.current_placement_clone().map(|p| layer_anchor(&p)).unwrap_or(0);
                state.status_message = Some(format!("Layer from player Y {}: {}", py, layer));
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::RangeShrink | GuiAction::RangeExpand => {
            let expand = matches!(action, GuiAction::RangeExpand);
            if let Some(id) = with_current_placement(state, |p| {
                if expand {
                    placement_range_expand(p);
                } else {
                    placement_range_shrink(p);
                }
            }) {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                state.status_message = Some("Layer range updated".into());
            } else {
                state.status_message = Some("No active placement".into());
            }
        }
        GuiAction::ConfigOpacityDown | GuiAction::ConfigOpacityUp => {
            let delta = if matches!(action, GuiAction::ConfigOpacityUp) {
                OPACITY_STEP
            } else {
                -OPACITY_STEP
            };
            let mut cfg = state.config.get();
            cfg.ghost_opacity = (cfg.ghost_opacity as i32 + delta).clamp(0, 255) as u8;
            let new_opacity = cfg.ghost_opacity;
            state.config.set(cfg);
            if let Some(id) = current_id {
                state.update_placement(id, |p| p.opacity = new_opacity);
            }
            let _ = state.save_persistent_state();
            state.status_message = Some(format!("Ghost opacity: {}", new_opacity));
        }
        GuiAction::ThrottleDown | GuiAction::ThrottleUp => {
            let mut cfg = state.config.get();
            let delta = if matches!(action, GuiAction::ThrottleUp) { 1 } else { -1 };
            cfg.easy_place_throttle = (cfg.easy_place_throttle + delta).clamp(1, 40);
            let value = cfg.easy_place_throttle;
            state.config.set(cfg);
            let _ = state.save_persistent_state();
            state.status_message = Some(format!("Easy Place throttle: {} ticks", value));
        }
        GuiAction::ToggleOutline => {
            let mut cfg = state.config.get();
            cfg.show_region_outline = !cfg.show_region_outline;
            let value = cfg.show_region_outline;
            state.config.set(cfg);
            let _ = state.save_persistent_state();
            state.status_message = Some(format!("Region outline: {}", if value { "on" } else { "off" }));
        }
        GuiAction::ToggleBlockOutline => {
            let mut cfg = state.config.get();
            cfg.show_block_outline = !cfg.show_block_outline;
            let value = cfg.show_block_outline;
            state.config.set(cfg);
            let _ = state.save_persistent_state();
            state.status_message = Some(format!(
                "Block outline: {}",
                if value { "on" } else { "off" }
            ));
        }
        GuiAction::ToggleOrigin => {
            let mut cfg = state.config.get();
            cfg.show_origin_marker = !cfg.show_origin_marker;
            let value = cfg.show_origin_marker;
            state.config.set(cfg);
            let _ = state.save_persistent_state();
            state.status_message = Some(format!("Origin marker: {}", if value { "on" } else { "off" }));
        }
        GuiAction::ToggleMoveMode => {
            cycle_move_mode(host, state);
        }
        GuiAction::ToggleMoving => {
            toggle_moving(host, state);
        }
        GuiAction::ShiftOrigin(dx, dy, dz) => {
            shift_origin(state, dx, dy, dz);
        }
        GuiAction::ToggleEasyPlace => {
            if state.easy_place.active {
                state.easy_place.stop();
                state.easy_place.target = None;
                state.status_message = Some("Easy Place: OFF".into());
            } else {
                state.easy_place.start();
                state.easy_place_counter = 0;
                state.status_message = Some("Easy Place: ON (RMB on a missing block — hotbar item picks itself)".into());
            }
        }
        GuiAction::SaveState => {
            if state.save_persistent_state() {
                state.status_message = Some("Saved state.json and config.json".into());
            } else {
                state.status_message = Some("Save failed (check storage folder permissions)".into());
            }
        }
    }
}

// ─── Перемещение размещения (Free / Crosshair) ───

fn snap_origin_to_player(host: &dyn mod_api::ClientHost, pl: &Placement) -> Option<LocalBlockPos> {
    player_origin(host).map(|player| pl.origin_for_world_min(player))
}

fn crosshair_target_origin(host: &dyn mod_api::ClientHost, pl: &Placement) -> Option<LocalBlockPos> {
    let (_, hit) = host.view_hit()?;
    let (tx, ty, tz) = adjacent_target_from_hit(
        hit.block_x,
        hit.block_y,
        hit.block_z,
        hit.x,
        hit.y,
        hit.z,
    );
    Some(pl.origin_for_world_min(LocalBlockPos::new(tx, ty, tz)))
}

fn set_move_mode(host: &dyn mod_api::ClientHost, state: &mut ModState, mode: PlacementMode) {
    let Some(pl) = state.current_placement_clone() else {
        state.status_message = Some("No active placement".into());
        return;
    };
    let mut new_origin = None;
    if pl.moving {
        match mode {
            PlacementMode::Free => match snap_origin_to_player(host, &pl) {
                Some(origin) => new_origin = Some(origin),
                None => {
                    state.status_message = Some("Player position is unavailable".into());
                    return;
                }
            },
            PlacementMode::Crosshair => {
                new_origin = crosshair_target_origin(host, &pl);
            }
        }
    }
    state.update_placement(pl.id, |p| {
        p.placement_mode = mode.clone();
        if let Some(origin) = new_origin {
            p.origin = origin;
        }
    });
    if new_origin.is_some() {
        state.comparisons.remove(&pl.id);
    }
    let _ = state.save_persistent_state();
    state.status_message = Some(match mode {
        PlacementMode::Free => "Move mode: Free placement (origin at player, shift X/Y/Z)".into(),
        PlacementMode::Crosshair => {
            "Move mode: Crosshair binding (edge snaps to looked-at block)".into()
        }
    });
}

fn cycle_move_mode(host: &dyn mod_api::ClientHost, state: &mut ModState) {
    let Some(pl) = state.current_placement_clone() else {
        state.status_message = Some("No active placement".into());
        return;
    };
    set_move_mode(host, state, pl.placement_mode.next());
}

fn toggle_moving(host: &dyn mod_api::ClientHost, state: &mut ModState) {
    let Some(pl) = state.current_placement_clone() else {
        state.status_message = Some("No active placement".into());
        return;
    };
    if pl.moving {
        state.update_placement(pl.id, |p| p.moving = false);
        let _ = state.save_persistent_state();
        state.status_message = Some(format!(
            "Position fixed at {}, {}, {}",
            pl.origin.x, pl.origin.y, pl.origin.z
        ));
        return;
    }
    let new_origin = match pl.placement_mode {
        PlacementMode::Free => match snap_origin_to_player(host, &pl) {
            Some(origin) => Some(origin),
            None => {
                state.status_message = Some("Player position is unavailable".into());
                return;
            }
        },
        PlacementMode::Crosshair => crosshair_target_origin(host, &pl),
    };
    state.update_placement(pl.id, |p| {
        p.moving = true;
        if let Some(origin) = new_origin {
            p.origin = origin;
        }
    });
    if new_origin.is_some() {
        state.comparisons.remove(&pl.id);
    }
    let _ = state.save_persistent_state();
    state.status_message = Some(match pl.placement_mode {
        PlacementMode::Free => "Moving (Free): Alt+arrows / menu shift X/Y/Z; V stops".into(),
        PlacementMode::Crosshair => "Crosshair binding ON: look at a block; V stops".into(),
    });
}

fn shift_origin(state: &mut ModState, dx: i32, dy: i32, dz: i32) {
    if let Some(id) = with_current_placement(state, |p| p.shift_origin(dx, dy, dz)) {
        state.comparisons.remove(&id);
        let _ = state.save_persistent_state();
        if let Some(origin) = state.placement_clone(id).map(|p| p.origin) {
            state.status_message = Some(format!(
                "Origin: {}, {}, {}",
                origin.x, origin.y, origin.z
            ));
        }
    } else {
        state.status_message = Some("No active placement".into());
    }
}

fn update_crosshair_binding(host: &dyn mod_api::ClientHost, state: &mut ModState) {
    let Some(id) = state.current_placement else {
        return;
    };
    let Some(pl) = state.placement_clone(id) else {
        return;
    };
    if !pl.moving || pl.placement_mode != PlacementMode::Crosshair {
        return;
    }
    if host.current_screen().is_some() {
        return;
    }
    let Some(new_origin) = crosshair_target_origin(host, &pl) else {
        return;
    };
    if new_origin != pl.origin {
        state.update_placement(id, |p| p.origin = new_origin);
        state.comparisons.remove(&id);
        let _ = state.save_persistent_state();
        state.status_message = Some(format!(
            "Crosshair binding: origin {}, {}, {}",
            new_origin.x, new_origin.y, new_origin.z
        ));
    }
}

/// Выполнить действие зарегистрированной клавиши (id из `keybinds::HOTKEYS`).
fn run_hotkey_action(host: &mut dyn mod_api::ClientHost, state: &mut ModState, id: &str) {
    match id {
        "toggle_screen" => {
            if host.mod_screen() == Some(MOD_ID) {
                host.mod_screen_close(MOD_ID);
            } else if host.current_screen().is_none() && state.in_world {
                let _ = host.mod_screen_open(MOD_ID);
            }
        }
        "next_placement" => {
            if let Some(id) = state.select_next_placement() {
                scroll_placement_into_view(state);
                let _ = state.save_persistent_state();
                state.status_message = Some(format!("Selected placement {}", short_uuid(&id)));
            }
        }
        "rotate" => {
            let shift = host.modifiers().shift();
            let result = with_current_placement(state, |p| {
                if shift {
                    p.rotate_ccw();
                } else {
                    p.rotate_cw();
                }
            });
            match result {
                Some(id) => {
                    state.comparisons.remove(&id);
                    let _ = state.save_persistent_state();
                    let rot = state
                        .placement_clone(id)
                        .map(|p| p.rotation.degrees())
                        .unwrap_or(0);
                    state.status_message = Some(format!("Rotated {} to {} deg", short_uuid(&id), rot));
                }
                None => state.status_message = Some("No active placement".into()),
            }
        }
        "mirror" => match with_current_placement(state, |p| p.toggle_mirror()) {
            Some(id) => {
                state.comparisons.remove(&id);
                let _ = state.save_persistent_state();
                let mirror = state
                    .placement_clone(id)
                    .map(|p| p.mirror.as_str().to_string())
                    .unwrap_or_default();
                state.status_message = Some(format!("Mirror {}: {}", short_uuid(&id), mirror));
            }
            None => state.status_message = Some("No active placement".into()),
        },
        "layer_up" | "layer_down" => {
            let delta = if id == "layer_up" { 1 } else { -1 };
            match with_current_placement(state, |p| step_placement_layer(p, delta)) {
                Some(pid) => {
                    state.comparisons.remove(&pid);
                    let _ = state.save_persistent_state();
                    let layer = state
                        .current_placement_clone()
                        .map(|p| layer_anchor(&p))
                        .unwrap_or(0);
                    state.status_message = Some(format!("Layer: {}", layer));
                }
                None => state.status_message = Some("No active placement".into()),
            }
        }
        "easy_place" => {
            if state.easy_place.active {
                state.easy_place.stop();
                state.easy_place.target = None;
                state.status_message = Some("Easy Place: OFF".into());
            } else {
                state.easy_place.start();
                state.easy_place_counter = 0;
                state.status_message =
                    Some("Easy Place: ON (RMB on a missing block — hotbar item picks itself)".into());
            }
        }
        "world_check" => {
            let Some(pid) = state.current_placement else {
                state.status_message = Some("Verify: no active placement".into());
                return;
            };
            if state
                .placement_clone(pid)
                .map(|p| p.comparison_mode == ComparisonMode::Off)
                .unwrap_or(false)
            {
                state.update_placement(pid, |p| p.comparison_mode = ComparisonMode::On);
            }
            let _ = state.save_persistent_state();
            if verify_placement(&*host, state, pid) {
                if let Some(cache) = state.comparisons.get(&pid) {
                    state.status_message = Some(format!("Verify: {}", report_summary(&cache.report)));
                }
            }
        }
        "sel_point1" | "sel_point2" => {
            let hit = host
                .view_hit()
                .map(|(_, h)| (h.block_x, h.block_y, h.block_z));
            let point = hit.or_else(|| player_origin(host).map(|p| (p.x, p.y, p.z)));
            match point {
                Some((x, y, z)) => {
                    if id == "sel_point1" {
                        state.selection_point1 = Some((x, y, z));
                        state.status_message =
                            Some(format!("Selection point 1: {}, {}, {}", x, y, z));
                    } else {
                        state.selection_point2 = Some((x, y, z));
                        state.status_message =
                            Some(format!("Selection point 2: {}, {}, {}", x, y, z));
                    }
                }
                None => state.status_message = Some("No target for selection point".into()),
            }
        }
        "move_toggle" => toggle_moving(host, state),
        "move_x_neg" => shift_origin(state, -1, 0, 0),
        "move_x_pos" => shift_origin(state, 1, 0, 0),
        "move_y_neg" => shift_origin(state, 0, -1, 0),
        "move_y_pos" => shift_origin(state, 0, 1, 0),
        "move_z_neg" => shift_origin(state, 0, 0, -1),
        "move_z_pos" => shift_origin(state, 0, 0, 1),
        _ => {}
    }
}

#[mod_api::horizon_mod]
impl Hooks for SchematicHooks {
    /// Регистрация мода: клавиши для Options > Controls и crash report секция.
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _context: &mod_api::RegistrationContext) {
        for spec in keybinds::HOTKEYS {
            registrar.register_key_mapping(
                mod_api::KeyRegistration::new(spec.id, spec.default_key)
                    .label(spec.label)
                    .modifiers(mod_api::ClientModifiers::new(spec.modifiers))
                    .context(mod_api::KeyConflictContext::InGame),
            );
        }
        let state = self.state.lock().unwrap();
        registrar.crash_section(
            "schematic_caches",
            Arc::new(CrashSectionCaches {
                active_placements: state.placements.len(),
                loaded_schemas: state.schemas.len(),
            }),
        );
    }

    /// Клиентская инициализация.
    fn client_setup(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientSetupEvent,
    ) {
        let mut state = self.state.lock().unwrap();
        load_all_schemas_with_host(host, &mut state);
        state.restore_persistent_state();
        ensure_materials_cache(&mut state);

        drop(state);
        let _ = host;
    }

    /// Клиент загрузил мир.
    fn client_level_load(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientLevelLoadEvent,
    ) {
        let dimension = host
            .local_player()
            .and_then(|p| p.dimension(host))
            .map(|d| d.to_string())
            .unwrap_or_else(|| "minecraft:overworld".to_string());
        let mut state = self.state.lock().unwrap();
        state.enter_world(0, &dimension);
        load_all_schemas_with_host(host, &mut state);
        let restored = state.restore_persistent_state();
        state.ui_scroll = [0; TAB_COUNT];
        state.verify_tick_counter = 0;
        state.schema_refresh_tick_counter = 0;
        state.easy_place_counter = 0;
        state.hotkey_was_down = vec![false; keybinds::HOTKEYS.len()];
        scroll_placement_into_view(&mut state);
        ensure_materials_cache(&mut state);
        state.status_message = Some(format!(
            "World ready ({}): {} schema(s), {} placement(s)",
            short_dim(&dimension),
            state.schemas.len(),
            restored
        ));
        drop(state);
        let _ = host;
    }

    /// Клик мышью по экрану — элементы GUI.
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent,
    ) -> mod_api::Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return mod_api::Flow::Continue;
        }
        if event.button != 0 {
            return mod_api::Flow::Continue;
        }
        let mouse = event.screen.mouse;
        let w = event.screen.rect[2];
        let h = event.screen.rect[3];
        let mut state = self.state.lock().unwrap();
        ensure_materials_cache(&mut state);
        if let Some(action) = hit_test_gui(&state, mouse, w, h) {
            apply_gui_action(host, &mut state, action, [w, h]);
        }
        drop(state);
        mod_api::Flow::Cancel
    }

    /// Прокрутка колеса мыши над экраном мода.
    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent,
    ) -> mod_api::Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return mod_api::Flow::Continue;
        }
        let dy = event.scroll[1];
        if dy == 0.0 {
            return mod_api::Flow::Cancel;
        }
        let w = event.screen.rect[2];
        let h = event.screen.rect[3];
        let mut state = self.state.lock().unwrap();
        ensure_materials_cache(&mut state);
        let tab = state.current_tab.min(TAB_COUNT - 1);
        let max = gui::max_scroll_for_tab(&state, tab, w, h);
        if max > 0 {
            let delta = if dy > 0.0 { -WHEEL_STEP } else { WHEEL_STEP };
            apply_scroll(&mut state, delta, w, h);
        }
        drop(state);
        mod_api::Flow::Cancel
    }

    /// Клиент выгрузил мир.
    fn client_level_unload(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientLevelUnloadEvent,
    ) {
        let mut state = self.state.lock().unwrap();
        state.exit_world();
        drop(state);
        let _ = host;
    }

    /// Ресурсы перезагружены.
    fn client_resources_reloaded(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientResourcesReloadedEvent,
    ) {
        let mut renderer = self.ghost_renderer.lock().unwrap();
        renderer.refresh_on_reload();
        drop(renderer);

        let _ = host;
    }

    /// Клиентский тик: авто-проверка мира и Easy Place.
    fn client_tick_pre(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientTickPreEvent,
    ) {
        let mut state = self.state.lock().unwrap();
        if !state.in_world {
            return;
        }

        // Авто-обновление списка схем из папки `schemas/` (~2 секунды):
        // новые файлы подхватываются, изменённые перечитываются, удалённые выгружаются.
        state.schema_refresh_tick_counter = state.schema_refresh_tick_counter.wrapping_add(1);
        if state.schema_refresh_tick_counter >= AUTO_SCHEMA_REFRESH_TICKS {
            state.schema_refresh_tick_counter = 0;
            let summary = auto_refresh_schemas_with_host(&*host, &mut state);
            if let Some(message) = summary.status_line() {
                ensure_materials_cache(&mut state);
                state.status_message = Some(format!("Auto-refresh: {}", message));
            }
        }

        // Клавиши мода из Options > Controls: consume_click + edge-trigger по удержанию.
        if state.hotkey_was_down.len() != keybinds::HOTKEYS.len() {
            state.hotkey_was_down = vec![false; keybinds::HOTKEYS.len()];
        }
        for (index, spec) in keybinds::HOTKEYS.iter().enumerate() {
            let mut clicks = 0u32;
            while host.consume_click(MOD_ID, spec.id) {
                clicks = clicks.saturating_add(1);
                if clicks >= 1024 {
                    break;
                }
            }
            let down = host.is_down(MOD_ID, spec.id);
            let was_down = state.hotkey_was_down[index];
            if clicks > 0 && !was_down {
                run_hotkey_action(host, &mut state, spec.id);
            }
            state.hotkey_was_down[index] = down;
        }

        // Привязка к прицелу: пока размещение в режиме Crosshair и Moving, его край
        // следует за блоком под прицелом.
        update_crosshair_binding(&*host, &mut state);

        // Авто-обновление кэша сравнения для всех размещений в текущем измерении
        // (в том числе при Compare: off — чтобы установленные блоки не перекрывались
        // призраком). Если кэша ещё нет, сканируем сразу на следующем тике.
        state.verify_tick_counter = state.verify_tick_counter.wrapping_add(1);
        let dimension = state.dimension.clone();
        let mut ids: Vec<Uuid> = Vec::new();
        let mut needs_initial_scan = false;
        for p in &state.placements {
            if let Ok(guard) = p.read() {
                if guard.dimension == dimension {
                    ids.push(guard.id);
                    if !state.comparisons.contains_key(&guard.id) {
                        needs_initial_scan = true;
                    }
                }
            }
        }
        let verify_due = state.verify_tick_counter >= AUTO_VERIFY_TICKS
            || (needs_initial_scan && state.verify_tick_counter >= 10);
        if verify_due {
            state.verify_tick_counter = 0;
            for id in ids {
                verify_placement(&*host, &mut state, id);
            }
        }

    }

    /// Easy Place: перед ванильным `key.use` выбираем нужный предмет в хотбаре.
    /// Клик делает сам игрок (мод не отправляет собственные клики-«принтер»).
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> mod_api::Flow {
        if event.key != mod_api::InteractionKey::Use || event.hand != mod_api::Hand::Main {
            return mod_api::Flow::Continue;
        }
        let mut state = self.state.lock().unwrap();
        if !state.in_world || !state.easy_place.active {
            return mod_api::Flow::Continue;
        }
        match easy_place_prepare(host, &mut state) {
            EasyPlacePrep::NoTarget | EasyPlacePrep::Ready => mod_api::Flow::Continue,
            EasyPlacePrep::Blocked(_) => {
                // Блокируем использование, чтобы не поставить не тот предмет,
                // но Easy Place остаётся включённым и сам заработает позже.
                event.cancelled = true;
                event.swing_hand = false;
                mod_api::Flow::Cancel
            }
        }
    }

    /// Регистрация standalone-моделей всех ванильных блоков (для нормальной отрисовки)
    /// и эвристических моделей блоков из модовых пространств имён.
    /// Ask the host to bake candidate standalone models for every registered
    /// block, plus any extra block ids found in loaded schematics. The model
    /// names are derived from naming rules; blockstate files and geometry are
    /// read from the player's own resources at runtime.
    fn standalone_models(
        &self,
        context: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        let mut models = std::collections::BTreeSet::new();
        if let Ok(blocks) = context.registry("minecraft:block") {
            for block_id in blocks.iter() {
                models.extend(render::candidate_models_for_block(block_id));
            }
        }
        {
            let mut state = self.state.lock().unwrap();
            load_all_schemas(&mut state);
            models.extend(schema_candidate_models(&state));
        }
        event.models.extend(models);
    }

    /// После запекания ресурсов сбрасываем кэш моделей, чтобы взять новые handle.
    fn model_baking_completed(
        &self,
        _host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        if let Ok(mut renderer) = self.ghost_renderer.lock() {
            renderer.refresh_on_reload();
        }
    }

    /// Отрисовка ghost блоков (каждый фрейм, без сканирования мира).
    fn submit_custom_geometry(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::SubmitCustomGeometryEvent,
    ) {
        let state = self.state.lock().unwrap();
        let cfg = state.config.get();
        if !state.in_world || !cfg.enabled || state.placements.is_empty() {
            return;
        }

        let camera = event.view.camera;
        let player_y = player_world_y(host);
        let mut blocks: Vec<render::GhostBlockData> = Vec::new();
        let mut lines: Vec<mod_api::WorldLine> = Vec::new();

        for p in &state.placements {
            let Ok(placement) = p.read() else {
                continue;
            };
            if placement.dimension != state.dimension {
                continue;
            }
            // Кэш сравнения используем всегда (он обновляется и при Compare: off),
            // чтобы установленные блоки рисовались отличной зелёной подсветкой.
            let scan_cells = state
                .comparisons
                .get(&placement.id)
                .filter(|c| c.dimension == placement.dimension)
                .map(|c| c.cells.as_slice());
            let style = placement.render_style.clone();
            if !matches!(
                style,
                RenderStyle::OriginMarker | RenderStyle::RegionOutline
            ) {
                blocks.extend(render::collect_placement_blocks(
                    &placement,
                    scan_cells,
                    camera,
                    GHOST_VIEW_DISTANCE,
                    player_y,
                ));
            }
            let show_origin = matches!(style, RenderStyle::OriginMarker)
                || (cfg.show_origin_marker && !matches!(style, RenderStyle::RegionOutline));
            if show_origin {
                lines.extend(render::origin_marker_lines(&placement, placement.opacity));
            }
            let show_outline = matches!(style, RenderStyle::RegionOutline)
                || (cfg.show_region_outline && !matches!(style, RenderStyle::OriginMarker));
            if show_outline {
                lines.extend(render::region_outline_lines(&placement, placement.opacity));
            }
        }

        for (point, color) in [
            (state.selection_point1, 0xCC00FFFFu32),
            (state.selection_point2, 0xCCFF00FFu32),
        ] {
            if let Some((x, y, z)) = point {
                if render::is_in_view(camera, x, y, z, GHOST_VIEW_DISTANCE) {
                    let (fx, fy, fz) = (x as f64, y as f64, z as f64);
                    lines.extend(render::box_lines(
                        [fx, fy, fz],
                        [fx + 1.0, fy + 1.0, fz + 1.0],
                        color,
                        2.5,
                    ));
                }
            }
        }

        drop(state);
        if !lines.is_empty() {
            let _ = event.draw.lines(&lines);
        }
        if blocks.is_empty() {
            return;
        }

        // Ближайшие блоки важнее при нехватке лимитов instances/quads.
        let dist2 = |b: &render::GhostBlockData| -> f64 {
            let dx = b.world_x as f64 + 0.5 - camera[0];
            let dy = b.world_y as f64 + 0.5 - camera[1];
            let dz = b.world_z as f64 + 0.5 - camera[2];
            dx * dx + dy * dy + dz * dz
        };
        blocks.sort_by(|a, b| {
            dist2(a)
                .partial_cmp(&dist2(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Лёгкая окантовка по границам неустановленных блоков (ближайшие в приоритете).
        if cfg.show_block_outline {
            let usage = event.draw.usage();
            let remaining_lines = usage.line_capacity.saturating_sub(usage.lines) as usize;
            let outlines = render::unplaced_block_outline_lines(&blocks, remaining_lines);
            if !outlines.is_empty() {
                let _ = event.draw.lines(&outlines);
            }
        }

        let usage = event.draw.usage();
        let mut instance_budget =
            usage.instances_capacity.saturating_sub(usage.instances_used) as usize;
        let mut fallback_blocks: Vec<render::GhostBlockData> = Vec::new();
        let mut groups: BTreeMap<
            String,
            (
                mod_api::ModelRef,
                Vec<mod_api::ModelInstance>,
                Vec<render::GhostBlockData>,
            ),
        > = BTreeMap::new();

        {
            let mut renderer = self.ghost_renderer.lock().unwrap();
            for block in blocks {
                let is_wrong = matches!(
                    block.status,
                    Some(CellStatus::WrongBlock) | Some(CellStatus::WrongState)
                );
                if is_wrong
                    || block.state_string == "minecraft:air"
                    || block.state_string.starts_with("minecraft:air[")
                {
                    fallback_blocks.push(block);
                    continue;
                }
                let Some(resolved) = renderer
                    .block_models
                    .resolve_render_state(host, &block.state_string)
                else {
                    fallback_blocks.push(block);
                    continue;
                };
                if resolved.parts.is_empty() || resolved.parts.len() > instance_budget {
                    fallback_blocks.push(block);
                    continue;
                }
                let opacity = ((block.color >> 24) & 0xFF) as u8;
                let tint_status = if block.status == Some(CellStatus::Match) || block.color_by_status {
                    block.status
                } else {
                    None
                };
                let color = ghost_model_tint(tint_status, opacity);
                let _block_tint = resolved
                    .block_state
                    .and_then(|state| {
                        host.block_tint_color(
                            state,
                            0,
                            [block.world_x, block.world_y, block.world_z],
                        )
                    })
                    .map(|rgb| 0xFF00_0000 | (rgb & 0x00FF_FFFF))
                    .unwrap_or_else(|| render::tint_index_color(&resolved.block_id, 0));
                instance_budget -= resolved.parts.len();
                for part in &resolved.parts {
                    let instance = mod_api::ModelInstance::new(
                        [block.world_x as f64, block.world_y as f64, block.world_z as f64],
                        part.transform,
                        color,
                        mod_api::LightCoords::FULL_BRIGHT,
                        mod_api::Overlay::NONE,
                    );
                    if let Some(entry) = groups.get_mut(&part.model) {
                        entry.1.push(instance);
                        entry.2.push(block.clone());
                    } else {
                        groups.insert(
                            part.model.clone(),
                            (part.model_ref, vec![instance], vec![block.clone()]),
                        );
                    }
                }
            }
        }

        let mut stale_models = Vec::new();
        for (model_id, (model_ref, instances, sources)) in groups {
            let mut failed = false;
            for chunk in instances.chunks(8192) {
                if let Err(err) = event.draw.draw_model_instances(model_ref, chunk) {
                    if matches!(err, mod_api::InstanceError::Model(_)) {
                        stale_models.push(model_id.clone());
                    }
                    failed = true;
                    break;
                }
            }
            if failed {
                fallback_blocks.extend(sources);
            }
        }
        if !stale_models.is_empty() {
            if let Ok(mut renderer) = self.ghost_renderer.lock() {
                for model_id in stale_models {
                    renderer.block_models.forget_model(&model_id);
                }
            }
        }

        if !fallback_blocks.is_empty() {
            let usage = event.draw.usage();
            let cube_budget = (usage.quad_capacity.saturating_sub(usage.quads) as usize) / 6;
            let mut quads: Vec<mod_api::WorldQuad> = Vec::with_capacity(fallback_blocks.len() * 6);
            for block in fallback_blocks.iter().take(cube_budget) {
                quads.extend(render::build_cube_quads(
                    block.world_x,
                    block.world_y,
                    block.world_z,
                    fallback_block_color(block),
                ));
            }
            if !quads.is_empty() {
                let _ = event.draw.quads(&quads);
            }
        }
    }

    /// Клиентские команды `/rustematica ...` для подсказок и подсветки в чате.
    fn register_client_commands(
        &self,
        _host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::RegisterClientCommandsEvent<'_>,
    ) {
        for usage in commands::CLIENT_USAGES {
            event.commands.push(mod_api::Command::new(usage));
            if let Some(short) = usage.strip_prefix(commands::ROOT) {
                let alias = format!("{}{}", commands::SHORT_ROOT, short);
                event.commands.push(mod_api::Command::new(&alias));
            }
        }
    }

    /// Выполнение чат-команд мода (локально, до отправки на сервер).
    fn command(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::CommandEvent<'_>,
    ) -> mod_api::Flow {
        let Some(args) = commands::extract_args(event.command) else {
            return mod_api::Flow::Continue;
        };
        let mut state = self.state.lock().unwrap();
        commands::execute(host, &mut state, &args);
        drop(state);
        mod_api::Flow::Cancel
    }

    /// Обработка клавиш (только нажатие, без повторов удержания).
    fn input_key(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::InputKeyEvent<'_>,
    ) {
        if event.action != mod_api::KeyAction::Press {
            return;
        }
        // В игровом мире (без экрана) клавиши обрабатываются в client_tick_pre через
        // consume_click зарегистрированных привязок. Здесь — только когда открыт наш экран,
        // чтобы клавиши работали и в GUI с учётом текущего кеймаппинга из Controls.
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        if event.key == "key.keyboard.escape" {
            host.mod_screen_close(MOD_ID);
            return;
        }
        let mut state = self.state.lock().unwrap();
        for spec in keybinds::HOTKEYS {
            let Some((bound_key, modifiers)) = host.mod_key(MOD_ID, spec.id) else {
                continue;
            };
            if bound_key == event.key
                && (modifiers.bits & event.modifiers) == modifiers.bits
            {
                run_hotkey_action(host, &mut state, spec.id);
                return;
            }
        }
    }

    /// Экран мода — замена/открытие.
    fn screen_opening(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut mod_api::ScreenOpeningEvent,
    ) -> Option<mod_api::ScreenOpening> {
        None
    }

    /// Отрисовка экрана: GUI мод-экрана.
    fn screen_render_post(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ScreenRenderPostEvent,
    ) {
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let size = event.draw.size();
        let w = size[0] as f32;
        let h = size[1] as f32;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let mouse = event.screen.mouse;
        let mut state = self.state.lock().unwrap();
        ensure_materials_cache(&mut state);
        render_gui(&mut *event.draw, &state, w, h, mouse);
    }
}

// ─── Crash Report Section ───

struct CrashSectionCaches {
    active_placements: usize,
    loaded_schemas: usize,
}

impl mod_api::CrashSection for CrashSectionCaches {
    fn value(&self) -> Option<String> {
        Some(format!(
            "schematic: active_placements={} loaded_schemas={}",
            self.active_placements, self.loaded_schemas
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic::litematic::Schematic;
    use crate::schematic::palette::{Palette, PaletteEntry};
    use crate::schematic::region::RegionInfo;

    fn sample_schematic() -> Schematic {
        let mut palette = Palette::new();
        palette.add(PaletteEntry::new("minecraft:air".into(), vec![]));
        palette.add(PaletteEntry::new("minecraft:stone".into(), vec![]));
        let region = RegionInfo::from_ids(
            "Main".into(),
            LocalBlockPos::new(0, 0, 0),
            LocalBlockPos::new(2, 1, 1),
            palette,
            &[1, 0],
        )
        .unwrap();
        Schematic::from_regions("House", vec![region])
    }

    fn sample_placement() -> Placement {
        Placement::new(Arc::new(sample_schematic()), LocalBlockPos::new(0, 64, 0))
    }

    #[test]
    fn adjacent_target_uses_face_normal() {
        assert_eq!(adjacent_target_from_hit(10, 64, 5, 10.0, 64.5, 5.5), (9, 64, 5));
        assert_eq!(adjacent_target_from_hit(10, 64, 5, 11.0, 64.5, 5.5), (11, 64, 5));
        assert_eq!(adjacent_target_from_hit(10, 64, 5, 10.5, 64.0, 5.5), (10, 63, 5));
        assert_eq!(adjacent_target_from_hit(10, 64, 5, 10.5, 65.0, 5.5), (10, 65, 5));
        assert_eq!(adjacent_target_from_hit(10, 64, 5, 10.5, 64.5, 5.0), (10, 64, 4));
        assert_eq!(adjacent_target_from_hit(10, 64, 5, 10.5, 64.5, 6.0), (10, 64, 6));
    }

    #[test]
    fn layer_step_cycles_within_bounds_and_switches_to_single() {
        let mut pl = sample_placement(); // 1 layer high: max_layer = 0
        assert_eq!(placement_max_layer(&pl), 0);
        step_placement_layer(&mut pl, 1);
        assert_eq!(pl.layer_mode, LayerMode::Single { layer: 0 });
        pl.layer_mode = LayerMode::All;
        step_placement_layer(&mut pl, -1);
        assert_eq!(pl.layer_mode, LayerMode::Single { layer: 0 });
    }

    #[test]
    fn range_actions_normalize_bounds() {
        let mut pl = sample_placement();
        pl.schematic = Arc::new({
            let mut palette = Palette::new();
            palette.add(PaletteEntry::new("minecraft:air".into(), vec![]));
            palette.add(PaletteEntry::new("minecraft:stone".into(), vec![]));
            let region = RegionInfo::from_ids(
                "Main".into(),
                LocalBlockPos::new(0, 0, 0),
                LocalBlockPos::new(1, 4, 1),
                palette,
                &[1, 1, 1, 1],
            )
            .unwrap();
            Schematic::from_regions("Tall", vec![region])
        });
        assert_eq!(placement_max_layer(&pl), 3);
        pl.layer_mode = LayerMode::Single { layer: 1 };
        placement_range_expand(&mut pl);
        assert_eq!(pl.layer_mode, LayerMode::Range { min_layer: 1, max_layer: 3 });
        placement_range_shrink(&mut pl);
        assert_eq!(pl.layer_mode, LayerMode::Range { min_layer: 1, max_layer: 2 });
        pl.layer_mode = LayerMode::Range { min_layer: 2, max_layer: 0 };
        placement_range_shrink(&mut pl);
        assert_eq!(pl.layer_mode, LayerMode::Range { min_layer: 0, max_layer: 1 });
        let normalized = normalize_layer_mode(
            LayerMode::Range { min_layer: -5, max_layer: 99 },
            3,
        );
        assert_eq!(normalized, LayerMode::Range { min_layer: 0, max_layer: 3 });
    }

    #[test]
    fn styles_and_compare_modes_cycle_fully() {
        let mut style = RenderStyle::All;
        for _ in 0..5 {
            style = next_render_style(&style);
        }
        assert_eq!(style, RenderStyle::All);
        let mut mode = ComparisonMode::Off;
        for _ in 0..3 {
            mode = next_comparison_mode(&mode);
        }
        assert_eq!(mode, ComparisonMode::Off);
    }

    #[test]
    fn schematic_block_lookup_finds_placed_blocks() {
        let mut state = ModState::new();
        state.in_world = true;
        state.dimension = "minecraft:overworld".into();
        let pl = sample_placement(); // stone at local (0,0,0), (1,0,0); air at (0,0,1)
        let id = pl.id;
        state.current_placement = Some(id);
        state.placements.push(std::sync::RwLock::new(pl));
        let found = schematic_block_at(&state, 0, 64, 0, Some(64)).unwrap();
        assert_eq!(found.0, "minecraft:stone");
        // (1,64,0) — воздух в схеме, не находится.
        assert!(schematic_block_at(&state, 1, 64, 0, Some(64)).is_none());
        assert!(schematic_block_at(&state, 0, 64, 1, Some(64)).is_none());
        assert!(schematic_block_at(&state, 5, 64, 0, Some(64)).is_none());
        // Слой вне фильтра не находится.
        state.update_placement(id, |p| p.layer_mode = LayerMode::Single { layer: 1 });
        assert!(schematic_block_at(&state, 0, 64, 0, Some(64)).is_none());
    }

    #[test]
    fn ghost_model_tint_keeps_alpha_and_status_color() {
        assert_eq!(ghost_model_tint(None, 170), 0xAAFF_FFFF);
        // Отсутствующие блоки полупрозрачные, установленные — плотная зелёная подсветка.
        assert_eq!(effective_ghost_alpha(Some(CellStatus::Missing), 170), 170);
        assert_eq!(
            ghost_model_tint(Some(CellStatus::Missing), 170),
            (170u32 << 24) | 0x00FF_8F8F
        );
        let match_alpha = effective_ghost_alpha(Some(CellStatus::Match), 170);
        assert_eq!(match_alpha, 235);
        assert_eq!(
            ghost_model_tint(Some(CellStatus::Match), 170),
            (235u32 << 24) | 0x009C_FF9C
        );
        assert_eq!(effective_ghost_alpha(Some(CellStatus::WrongBlock), 0), 0);
        assert_eq!(effective_ghost_alpha(Some(CellStatus::WrongBlock), 255), 255);
        assert_eq!(
            ghost_model_tint(Some(CellStatus::WrongBlock), 255),
            (255u32 << 24) | 0x00FF_2424
        );
        assert!(match_alpha > effective_ghost_alpha(Some(CellStatus::Missing), 170));
    }

    #[test]
    fn item_candidates_include_aliases() {
        assert_eq!(item_candidates("minecraft:stone"), vec!["minecraft:stone"]);
        let c = item_candidates("minecraft:redstone_wire");
        assert!(c.contains(&"minecraft:redstone".to_string()));
    }

    #[test]
    fn scroll_placement_into_view_follows_current() {
        let dir = std::env::temp_dir().join(format!(
            "rustematica_scroll_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        let bytes = sample_schematic().to_litematic().unwrap();
        state.load_schematic(&bytes, "house.litematic").unwrap();
        let mut ids = Vec::new();
        for i in 0..5 {
            ids.push(
                state
                    .add_placement("house", LocalBlockPos::new(i, 64, 0))
                    .unwrap(),
            );
        }
        state.current_placement = Some(*ids.last().unwrap());
        state.ui_scroll[1] = 0;
        scroll_placement_into_view(&mut state);
        assert_eq!(state.ui_scroll[1], 3);
        state.current_placement = Some(ids[0]);
        scroll_placement_into_view(&mut state);
        assert_eq!(state.ui_scroll[1], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
