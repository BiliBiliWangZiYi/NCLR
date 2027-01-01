//! Призрачные блоки схемы — рендеринг через model instances (primary path).
//!
//! Путь рендеринга:
//! 1. Resolve ModelRef через `host.render_assets().model(&Identifier)` — по block_id из state_string
//! 2. Собрать `ModelInstance` для каждого блока схемы
//! 3. Вызвать `draw_model_instances(model, &instances)` — batch per model
//! 4. Alpha < 0xFF → translucent, sorted far-to-near автоматически

use std::collections::BTreeMap;

use mod_api::{ClientHost, Identifier};

use crate::compare::block_state::CellStatus;
use crate::compare::scan::ScannedCell;
use crate::placement::placement::{ComparisonMode, Placement, RenderStyle};
use crate::schematic::transform::LocalBlockPos;

// ─── ModelRef cache ───

/// Кэш resolved моделей для ghost blocks.
/// Ключ: block state string (canonical `/setblock` format).
/// Значение: `Option<ModelRef>` (None = unknown/unresolved).
#[derive(Default)]
pub struct ModelStateCache {
    pub cache: BTreeMap<String, Option<mod_api::ModelRef>>,
}

impl ModelStateCache {
    pub fn new() -> Self {
        Self { cache: BTreeMap::new() }
    }
    pub fn refresh_generation(&mut self) {
        self.cache.clear();
    }
    pub fn resolve_model(
        &mut self,
        state_string: &str,
        host: &mut dyn ClientHost,
    ) -> Option<mod_api::ModelRef> {
        if let Some(cached) = self.cache.get(state_string) {
            return *cached;
        }
        // Resolve model from block identifier.
        // The identifier is the block name part of the state string
        // (e.g. "minecraft:stone" from "minecraft:stone[variant=cobble]").
        let block_id = state_string.split('[').next().unwrap_or(state_string);
        let Ok(ident) = Identifier::parse(block_id) else {
            self.cache.insert(state_string.to_string(), None);
            return None;
        };
        let result = host.render_assets().model(&ident).ok();
        self.cache.insert(state_string.to_string(), result);
        result
    }
}

// ─── Ghost block data ───

/// Один ghost блок с полной информацией.
#[derive(Clone, Debug)]
pub struct GhostBlockData {
    pub world_x: i32,
    pub world_y: i32,
    pub world_z: i32,
    pub state_string: String,
    pub color: u32,
    /// Статус сравнения (для тонировки модели); `None` — без сравнения/маркер.
    pub status: Option<CellStatus>,
    /// Красить ли блок цветом статуса (Compare: on/highlight). Установленные
    /// блоки (Match) подсвечиваются зелёным всегда, чтобы быть видными в темноте.
    pub color_by_status: bool,
}

impl GhostBlockData {
    pub fn new(x: i32, y: i32, z: i32, state_string: String, color: u32) -> Self {
        Self {
            world_x: x,
            world_y: y,
            world_z: z,
            state_string,
            color,
            status: None,
            color_by_status: false,
        }
    }

    pub fn with_status(mut self, status: Option<CellStatus>) -> Self {
        self.status = status;
        self
    }

    pub fn with_color_by_status(mut self, color_by_status: bool) -> Self {
        self.color_by_status = color_by_status;
        self
    }
}

// ─── World-space cube quads builder (fallback path) ───

/// Построить AABB quads для одного блока (fallback для model instances).
/// Возвращает до 6 faces (куб) в world-space.
pub fn build_cube_quads(world_x: i32, world_y: i32, world_z: i32, color: u32) -> Vec<mod_api::WorldQuad> {
    use mod_api::WorldDepth;
    // Чуть раздвигаем куб, чтобы fallback-куб не z-fight-ил с реальными блоками мира.
    const EPS: f64 = 0.004;
    let x0 = world_x as f64 - EPS;
    let y0 = world_y as f64 - EPS;
    let z0 = world_z as f64 - EPS;
    let x1 = world_x as f64 + 1.0 + EPS;
    let y1 = world_y as f64 + 1.0 + EPS;
    let z1 = world_z as f64 + 1.0 + EPS;
    let faces: Vec<[[f64; 3]; 4]> = vec![
        [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]],
        [[x0, y1, z1], [x0, y1, z0], [x1, y1, z0], [x1, y1, z1]],
        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
        [[x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [x0, y0, z1]],
        [[x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [x0, y0, z0]],
        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
    ];
    faces
        .into_iter()
        .map(|corners| mod_api::WorldQuad::new(corners, color, WorldDepth::Tested))
        .collect()
}

// ─── Layer & style filtering ───

/// Применить фильтр по слоям.
pub fn filter_by_layer(
    _schematic: &crate::schematic::litematic::Schematic,
    placement: &Placement,
    schematic_x: i32,
    schematic_y: i32,
    schematic_z: i32,
) -> bool {
    let tpos = placement
        .transform()
        .transform(LocalBlockPos::new(schematic_x, schematic_y, schematic_z));
    let layer = tpos.y;
    match &placement.layer_mode {
        crate::placement::placement::LayerMode::Single { layer: l } => layer == *l,
        crate::placement::placement::LayerMode::Range {
            min_layer,
            max_layer,
        } => layer >= *min_layer && layer <= *max_layer,
        crate::placement::placement::LayerMode::AllAbove { min_layer } => layer >= *min_layer,
        crate::placement::placement::LayerMode::AllBelow { max_layer } => layer <= *max_layer,
        crate::placement::placement::LayerMode::PlayerLayer => true,
        crate::placement::placement::LayerMode::All => true,
    }
}

/// Проверить render style. MVP: только `All`.
pub fn matches_render_style(_style: RenderStyle, _world_block: Option<&str>) -> bool {
    true
}

// ─── Frustum culling ───

/// Простая проверка: расстояние от камеры до центра блока <= порог.
pub fn is_in_view(
    camera: [f64; 3],
    world_x: i32,
    world_y: i32,
    world_z: i32,
    view_distance: f64,
) -> bool {
    let cx = world_x as f64 + 0.5 - camera[0];
    let cy = world_y as f64 + 0.5 - camera[1];
    let cz = world_z as f64 + 0.5 - camera[2];
    (cx * cx + cy * cy + cz * cz).sqrt() <= view_distance
}

// ─── Complete ghost block renderer ───

/// Состояние рендера ghost blocks.
pub struct GhostRendererState {
    pub model_cache: ModelStateCache,
    /// Резолвер blockstate JSON -> ванильные модели (модели регистрируются в `standalone_models`).
    pub block_models: crate::render::block_models::BlockModelResolver,
}

impl GhostRendererState {
    pub fn new() -> Self {
        Self {
            model_cache: ModelStateCache::new(),
            block_models: crate::render::block_models::BlockModelResolver::new(),
        }
    }
    pub fn refresh_on_reload(&mut self) {
        self.model_cache.refresh_generation();
        self.block_models.clear();
    }

    // Старые методы сбора удалены; используйте `collect_placement_blocks`.
}

fn default_ghost_color(opacity: u8) -> u32 {
    ((opacity as u32) << 24) | 0x0040_C040
}

/// 12 рёбер проволочного параллелепипеда (мировые координаты).
pub fn box_lines(
    min: [f64; 3],
    max: [f64; 3],
    color: u32,
    width: f32,
) -> Vec<mod_api::WorldLine> {
    use mod_api::{WorldDepth, WorldLine};
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let corners = [
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y0, z1],
        [x0, y0, z1],
        [x0, y1, z0],
        [x1, y1, z0],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    EDGES
        .iter()
        .map(|&(a, b)| {
            WorldLine::new(corners[a], corners[b], color, width, WorldDepth::ThroughWalls)
        })
        .collect()
}

/// Проволочный маркер начала координат размещения.
pub fn origin_marker_lines(placement: &Placement, opacity: u8) -> Vec<mod_api::WorldLine> {
    let (x, y, z) = (placement.origin.x, placement.origin.y, placement.origin.z);
    let alpha = opacity.clamp(120, 255);
    let color = ((alpha as u32) << 24) | 0x0000_DFFF;
    // Небольшой куб 0.3 блока в центре блока начала координат.
    let (cx, cy, cz) = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    box_lines(
        [cx - 0.15, cy - 0.15, cz - 0.15],
        [cx + 0.15, cy + 0.15, cz + 0.15],
        color,
        2.0,
    )
}

/// Проволочный контур региона размещения (12 рёбер, не перекрывает блоки).
pub fn region_outline_lines(placement: &Placement, opacity: u8) -> Vec<mod_api::WorldLine> {
    let Some((min_x, min_y, min_z, max_x, max_y, max_z)) = placement.world_bounds() else {
        return Vec::new();
    };
    let alpha = opacity.clamp(90, 230);
    let color = ((alpha as u32) << 24) | 0x00FF_D24A;
    box_lines(
        [min_x as f64, min_y as f64, min_z as f64],
        [
            max_x as f64 + 1.0,
            max_y as f64 + 1.0,
            max_z as f64 + 1.0,
        ],
        color,
        2.0,
    )
}

// ─── Тонкая окантовка неустановленных блоков ───

/// Ширина линий окантовки блоков (в пикселях экрана).
pub const BLOCK_OUTLINE_WIDTH: f32 = 1.0;

/// Неустановленный блок схемы: его ещё нет в мире (без проверки мира — все
/// призрачные блоки, с проверкой — отсутствующие/неправильные). Air-маркеры
/// лишних блоков не обводятся.
pub fn is_unplaced_ghost(block: &GhostBlockData) -> bool {
    if block.state_string == "minecraft:air" || block.state_string.starts_with("minecraft:air[") {
        return false;
    }
    matches!(
        block.status,
        None | Some(CellStatus::Missing)
            | Some(CellStatus::WrongBlock)
            | Some(CellStatus::WrongState)
    )
}

fn block_outline_color(status: Option<CellStatus>, opacity: u8) -> u32 {
    let rgb = match status {
        Some(CellStatus::Missing) => 0x00FF_A0A0,
        Some(CellStatus::WrongBlock) => 0x00FF_C08A,
        Some(CellStatus::WrongState) => 0x00FF_A0FF,
        _ => 0x009F_CBFF,
    };
    let alpha = ((opacity as u16 * 40 / 100) as u8).min(88);
    ((alpha as u32) << 24) | rgb
}

/// Тонкая полупрозрачная окантовка по границам неустановленных блоков.
///
/// Каждый блок даёт 12 рёбер куба; общие рёбра соседних блоков не дублируются,
/// чтобы линии не накладывались и не становились ярче. `blocks` должны идти
/// в порядке приоритета (ближайшие первыми), `max_lines` ограничивает выдачу
/// бюджетом линий кадра.
pub fn unplaced_block_outline_lines(
    blocks: &[GhostBlockData],
    max_lines: usize,
) -> Vec<mod_api::WorldLine> {
    use std::collections::HashSet;

    use mod_api::{WorldDepth, WorldLine};

    let mut lines: Vec<WorldLine> = Vec::new();
    if max_lines == 0 {
        return lines;
    }
    let mut seen: HashSet<(u8, i32, i32, i32)> = HashSet::new();
    let push_edge = |seen: &mut HashSet<(u8, i32, i32, i32)>,
                         lines: &mut Vec<WorldLine>,
                         key: (u8, i32, i32, i32),
                         from: [f64; 3],
                         to: [f64; 3],
                         color: u32|
     -> bool {
        if seen.contains(&key) {
            return true;
        }
        if lines.len() >= max_lines {
            return false;
        }
        seen.insert(key);
        lines.push(WorldLine::new(
            from,
            to,
            color,
            BLOCK_OUTLINE_WIDTH,
            WorldDepth::Tested,
        ));
        true
    };

    'blocks: for block in blocks {
        if !is_unplaced_ghost(block) {
            continue;
        }
        let opacity = ((block.color >> 24) & 0xFF) as u8;
        let color = block_outline_color(block.status, opacity);
        let (x, y, z) = (block.world_x, block.world_y, block.world_z);
        let (fx, fy, fz) = (x as f64, y as f64, z as f64);

        for dy in [0i32, 1] {
            for dz in [0i32, 1] {
                let yy = fy + dy as f64;
                let zz = fz + dz as f64;
                if !push_edge(
                    &mut seen,
                    &mut lines,
                    (0, x, y + dy, z + dz),
                    [fx, yy, zz],
                    [fx + 1.0, yy, zz],
                    color,
                ) {
                    break 'blocks;
                }
            }
        }
        for dx in [0i32, 1] {
            for dz in [0i32, 1] {
                let xx = fx + dx as f64;
                let zz = fz + dz as f64;
                if !push_edge(
                    &mut seen,
                    &mut lines,
                    (1, x + dx, y, z + dz),
                    [xx, fy, zz],
                    [xx, fy + 1.0, zz],
                    color,
                ) {
                    break 'blocks;
                }
            }
        }
        for dx in [0i32, 1] {
            for dy in [0i32, 1] {
                let xx = fx + dx as f64;
                let yy = fy + dy as f64;
                if !push_edge(
                    &mut seen,
                    &mut lines,
                    (2, x + dx, y + dy, z),
                    [xx, yy, fz],
                    [xx, yy, fz + 1.0],
                    color,
                ) {
                    break 'blocks;
                }
            }
        }
    }

    lines
}

/// Собрать ghost-блоки одного размещения с учётом стиля, режима сравнения
/// и фильтра слоёв. Маркеры начала/контура рисуются отдельно линиями.
pub fn collect_placement_blocks(
    placement: &Placement,
    scan_cells: Option<&[ScannedCell]>,
    camera: [f64; 3],
    view_distance: f64,
    player_world_y: Option<i32>,
) -> Vec<GhostBlockData> {
    let mut blocks = Vec::new();
    if !placement.visible {
        return blocks;
    }
    let opacity = placement.opacity;

    match placement.render_style {
        RenderStyle::OriginMarker | RenderStyle::RegionOutline => return blocks,
        _ => {}
    }

    if opacity == 0 {
        return blocks;
    }

    // Кэш сравнения теперь используется и при Compare: off — чтобы не прятать
    // установленные блоки под призраком, даже когда цветовая подсветка выключена.
    let has_scan_data = scan_cells.is_some();
    let show_status = placement.comparison_mode != ComparisonMode::Off;
    let status_map: BTreeMap<(i32, i32, i32), CellStatus> = if has_scan_data {
        scan_cells
            .unwrap_or(&[])
            .iter()
            .map(|c| ((c.world.x, c.world.y, c.world.z), c.status))
            .collect()
    } else {
        BTreeMap::new()
    };

    for block in placement.iter_blocks(player_world_y) {
        let (wx, wy, wz) = (block.world.x, block.world.y, block.world.z);
        if !is_in_view(camera, wx, wy, wz, view_distance) {
            continue;
        }
        let status = status_map.get(&(wx, wy, wz)).copied();
        if show_status && has_scan_data {
            if matches!(placement.comparison_mode, ComparisonMode::OnHighlight)
                && !matches!(
                    status,
                    Some(CellStatus::Missing)
                        | Some(CellStatus::WrongBlock)
                        | Some(CellStatus::WrongState)
                )
            {
                continue;
            }
            match placement.render_style {
                RenderStyle::Missing => {
                    if status != Some(CellStatus::Missing) {
                        continue;
                    }
                }
                RenderStyle::WrongBlock => {
                    if !matches!(
                        status,
                        Some(CellStatus::WrongBlock) | Some(CellStatus::WrongState)
                    ) {
                        continue;
                    }
                }
                _ => {}
            }
        }
        let color = if show_status && has_scan_data {
            match status {
                Some(st) => st.color_with_alpha(opacity),
                None => default_ghost_color(opacity),
            }
        } else {
            default_ghost_color(opacity)
        };
        blocks.push(
            GhostBlockData::new(
                wx,
                wy,
                wz,
                block.entry.state_string().to_string(),
                color,
            )
            // Статус храним всегда при наличии скана: Match рисуется плотной
            // зелёной подсветкой (виден ночью), остальные — по режиму сравнения.
            .with_status(if has_scan_data { status } else { None })
            .with_color_by_status(show_status),
        );
    }

    // Лишние реальные блоки внутри границ схемы (Extra) не рисуем призрачными
    // кубами: они просто находятся в зоне и не мешают, а полупрозрачные кубы
    // поверх реальных блоков давали z-fighting/артефакты. В отчёте verify они
    // по-прежнему учитываются.
    blocks
}

impl Default for GhostRendererState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_lines_has_twelve_edges() {
        let lines = box_lines([0.0, 0.0, 0.0], [1.0, 2.0, 3.0], 0xFFFFFFFF, 2.0);
        assert_eq!(lines.len(), 12);
        assert!(lines.iter().all(|l| l.width == 2.0 && l.color == 0xFFFFFFFF));
    }

    #[test]
    fn unplaced_outline_only_for_unplaced_blocks() {
        let missing = GhostBlockData::new(0, 0, 0, "minecraft:stone".into(), 0xAAFF3333)
            .with_status(Some(CellStatus::Missing));
        let matched = GhostBlockData::new(0, 1, 0, "minecraft:stone".into(), 0xAA33DD33)
            .with_status(Some(CellStatus::Match));
        let plain = GhostBlockData::new(0, 2, 0, "minecraft:stone".into(), 0xAA40C040);
        let air_marker = GhostBlockData::new(0, 3, 0, "minecraft:air".into(), 0xAAAAAAAA)
            .with_status(Some(CellStatus::Extra));

        assert!(is_unplaced_ghost(&missing));
        assert!(!is_unplaced_ghost(&matched));
        assert!(is_unplaced_ghost(&plain));
        assert!(!is_unplaced_ghost(&air_marker));

        let lines = unplaced_block_outline_lines(&[missing.clone(), matched, plain], 100);
        assert_eq!(lines.len(), 24);
        for line in &lines {
            assert_eq!(line.width, BLOCK_OUTLINE_WIDTH);
            assert_eq!(line.depth, mod_api::WorldDepth::Tested);
            let alpha = (line.color >> 24) & 0xFF;
            assert!(alpha > 0 && alpha < 128);
        }
    }

    #[test]
    fn unplaced_outline_dedupes_shared_edges_and_respects_budget() {
        let a = GhostBlockData::new(0, 0, 0, "minecraft:stone".into(), 0xAAFF3333)
            .with_status(Some(CellStatus::Missing));
        let b = GhostBlockData::new(1, 0, 0, "minecraft:stone".into(), 0xAAFF3333)
            .with_status(Some(CellStatus::Missing));
        // 12 + 12 рёбер минус 4 общих на смежной грани.
        assert_eq!(unplaced_block_outline_lines(&[a.clone(), b], 1000).len(), 20);
        assert_eq!(unplaced_block_outline_lines(&[a.clone()], 5).len(), 5);
        assert!(unplaced_block_outline_lines(&[a], 0).is_empty());
    }

    #[test]
    fn build_cube_returns_6_faces() {
        let quads = build_cube_quads(0, 0, 0, 0x8040C040);
        assert_eq!(quads.len(), 6);
        for q in &quads {
            assert_eq!(q.depth, mod_api::WorldDepth::Tested);
        }
    }

    #[test]
    fn is_in_view_close() {
        let cam: [f64; 3] = [0.0, 0.0, 0.0];
        assert!(is_in_view(cam, 0, 0, 0, 64.0));
    }

    #[test]
    fn is_in_view_far() {
        let cam: [f64; 3] = [0.0, 0.0, 0.0];
        assert!(!is_in_view(cam, 100, 0, 0, 64.0));
    }
}
