//! Сканирование размещения и сравнение с блоками мира.

use std::collections::BTreeMap;

use mod_api::{ClientHost, LevelRef};

use crate::placement::placement::Placement;
use crate::schematic::palette::PaletteEntry;
use crate::schematic::transform::LocalBlockPos;

use super::block_state::{BlockStateSnapshot, CellStatus};

/// Максимальный объём области (в блоках) для поиска лишних блоков.
pub const MAX_EXTRA_SCAN_VOLUME: usize = 1_000_000;

/// Результат сканирования одного чанка.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkScanResult {
    /// Координаты чанка (block x, block z).
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// Количество совпавших блоков.
    pub matches: usize,
    /// Количество отсутствующих.
    pub missing: usize,
    /// Количество неправильных блоков.
    pub wrong_blocks: usize,
    /// Количество неправильных свойств.
    pub wrong_states: usize,
    /// Количество лишних блоков.
    pub extras: usize,
}

impl ChunkScanResult {
    /// Общее количество проверенных блоков.
    pub fn total_checked(&self) -> usize {
        self.matches + self.missing + self.wrong_blocks + self.wrong_states + self.extras
    }
}

/// Результат проверки одной клетки (для подсветки/отчёта).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScannedCell {
    /// Мировая позиция.
    pub world: LocalBlockPos,
    /// Позиция в схеме.
    pub schematic: LocalBlockPos,
    /// Статус.
    pub status: CellStatus,
}

/// Провайдер блоков мира для сравнения (чистый интерфейс, без зависимости от API).
pub trait WorldDataProvider {
    /// Блок в позиции (id и свойства); `None` если не загружен/недоступен.
    fn get_block(&self, x: i32, y: i32, z: i32) -> Option<(String, Vec<(String, String)>)>;
    /// Загружен ли чанк.
    fn is_chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool;
    /// Минимальная Y мира.
    fn min_y(&self) -> i32;
    /// Высота мира (количество блоков по Y).
    fn height(&self) -> i32;

    /// Максимальная Y мира.
    fn max_y(&self) -> i32 {
        self.min_y().saturating_add(self.height()).saturating_sub(1)
    }

    /// Снимок состояния блока (по умолчанию из `get_block`).
    fn get_state(&self, x: i32, y: i32, z: i32) -> Option<BlockStateSnapshot> {
        let (block_id, properties) = self.get_block(x, y, z)?;
        Some(BlockStateSnapshot::new(block_id, properties))
    }
}

/// Провайдер мира через `ClientHost` (клиентский уровень).
pub struct HostWorldProvider<'a> {
    host: &'a dyn ClientHost,
    level: LevelRef,
    dimension: String,
    min_y: i32,
    height: i32,
}

impl<'a> HostWorldProvider<'a> {
    /// Создать провайдер для измерения `dimension`, если уровень доступен.
    pub fn new(host: &'a dyn ClientHost, dimension: &str) -> Option<Self> {
        let level = host.level(dimension)?;
        let (min_y, height) = level.height(host).unwrap_or((-64, 384));
        Some(Self {
            host,
            level,
            dimension: dimension.to_string(),
            min_y,
            height,
        })
    }

    /// Уровень, с которым работает провайдер.
    pub fn level(&self) -> LevelRef {
        self.level
    }

    /// Измерение.
    pub fn dimension(&self) -> &str {
        &self.dimension
    }
}

impl WorldDataProvider for HostWorldProvider<'_> {
    fn get_block(&self, x: i32, y: i32, z: i32) -> Option<(String, Vec<(String, String)>)> {
        let state = self.level.block_state(self.host, [x, y, z])?;
        let text = self.host.block_state_string(state)?;
        let entry = PaletteEntry::parse_state_string(&text)?;
        Some((entry.block_id, entry.properties))
    }

    fn is_chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.level.is_loaded(
            self.host,
            [chunk_x.saturating_mul(16), self.min_y, chunk_z.saturating_mul(16)],
        )
    }

    fn min_y(&self) -> i32 {
        self.min_y
    }

    fn height(&self) -> i32 {
        self.height
    }
}

/// Проверить размещение и вернуть агрегированные результаты по чанкам.
pub fn scan_placement(
    placement: &Placement,
    world: &dyn WorldDataProvider,
) -> Vec<ChunkScanResult> {
    let (results, _) = scan_placement_detailed(placement, world, None);
    results
}

/// Проверить размещение и вернуть результаты по чанкам и список клеток.
pub fn scan_placement_detailed(
    placement: &Placement,
    world: &dyn WorldDataProvider,
    player_world_y: Option<i32>,
) -> (Vec<ChunkScanResult>, Vec<ScannedCell>) {
    let chunks = scan_cells(placement, world, player_world_y);

    let mut per_chunk: BTreeMap<(i32, i32), ChunkScanResult> = BTreeMap::new();
    for cell in &chunks {
        let key = (cell.world.x >> 4, cell.world.z >> 4);
        let entry = per_chunk.entry(key).or_insert_with(|| ChunkScanResult {
            chunk_x: key.0,
            chunk_z: key.1,
            matches: 0,
            missing: 0,
            wrong_blocks: 0,
            wrong_states: 0,
            extras: 0,
        });
        match cell.status {
            CellStatus::Match => entry.matches += 1,
            CellStatus::Missing => entry.missing += 1,
            CellStatus::WrongBlock => entry.wrong_blocks += 1,
            CellStatus::WrongState => entry.wrong_states += 1,
            CellStatus::Extra => entry.extras += 1,
            CellStatus::Unknown => {}
        }
    }
    (per_chunk.into_values().collect(), chunks)
}

/// Проверить блоки размещения в мире; вернуть статусы для каждой клетки.
pub fn scan_cells(
    placement: &Placement,
    world: &dyn WorldDataProvider,
    player_world_y: Option<i32>,
) -> Vec<ScannedCell> {
    let mut cells = Vec::new();
    if placement.schematic.regions.is_empty() {
        return cells;
    }
    let world_min_y = world.min_y();
    let world_max_y = world.max_y();

    // Ожидаемые (не воздушные) блоки схемы.
    for block in placement.iter_blocks(player_world_y) {
        let wx = block.world.x;
        let wy = block.world.y;
        let wz = block.world.z;
        if !world.is_chunk_loaded(wx >> 4, wz >> 4) {
            continue;
        }
        if wy < world_min_y || wy > world_max_y {
            cells.push(ScannedCell {
                world: block.world,
                schematic: block.schematic,
                status: CellStatus::Missing,
            });
            continue;
        }
        let expected = BlockStateSnapshot::from_entry(block.entry);
        let status = match world.get_state(wx, wy, wz) {
            Some(real) if !real.is_air() => {
                expected.compare_status(&real.block_id, &real.properties)
            }
            _ => CellStatus::Missing,
        };
        cells.push(ScannedCell {
            world: block.world,
            schematic: block.schematic,
            status,
        });
    }

    // Лишние блоки внутри границ схемы (где в схеме воздух).
    if let Some((min_x, min_y, min_z, max_x, max_y, max_z)) = placement.world_bounds() {
        let volume = (max_x as i64 - min_x as i64 + 1)
            .max(0)
            .saturating_mul((max_y as i64 - min_y as i64 + 1).max(0))
            .saturating_mul((max_z as i64 - min_z as i64 + 1).max(0));
        if volume <= MAX_EXTRA_SCAN_VOLUME as i64 {
            for wy in min_y.max(world_min_y)..=max_y.min(world_max_y) {
                for wz in min_z..=max_z {
                    for wx in min_x..=max_x {
                        let Some((sx, sy, sz)) = placement.world_to_schematic(wx, wy, wz) else {
                            continue;
                        };
                        let Some(region) = placement.schematic.region_at(sx, sy, sz) else {
                            continue;
                        };
                        let layer = placement.layer_of_schematic_y(sy);
                        if !placement.layer_matches(layer, player_world_y) {
                            continue;
                        }
                        let expected_id = region.palette_id_at(sx, sy, sz).unwrap_or(0);
                        let expected_entry = region.palette.get(expected_id);
                        let expected_is_air = expected_entry.map(|e| e.is_air()).unwrap_or(true);
                        if !expected_is_air {
                            continue;
                        }
                        if !world.is_chunk_loaded(wx >> 4, wz >> 4) {
                            continue;
                        }
                        if let Some((real_id, _)) = world.get_block(wx, wy, wz) {
                            if !crate::schematic::palette::is_air_block(&real_id) {
                                cells.push(ScannedCell {
                                    world: LocalBlockPos::new(wx, wy, wz),
                                    schematic: LocalBlockPos::new(sx, sy, sz),
                                    status: CellStatus::Extra,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    cells.sort_by_key(|c| (c.world.x, c.world.y, c.world.z));
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::placement::placement::{ComparisonMode, Placement};
    use crate::schematic::palette::{Palette, PaletteEntry};
    use crate::schematic::region::RegionInfo;
    use crate::schematic::litematic::Schematic;
    use std::collections::HashMap;
    use std::sync::Arc;

    struct FakeWorld {
        blocks: HashMap<(i32, i32, i32), (String, Vec<(String, String)>)>,
        loaded: bool,
        min_y: i32,
        height: i32,
    }

    impl FakeWorld {
        fn new() -> Self {
            Self {
                blocks: HashMap::new(),
                loaded: true,
                min_y: -64,
                height: 384,
            }
        }
        fn set(&mut self, x: i32, y: i32, z: i32, state: &str) {
            let entry = PaletteEntry::parse_state_string(state).unwrap();
            self.blocks.insert((x, y, z), (entry.block_id, entry.properties));
        }
    }

    impl WorldDataProvider for FakeWorld {
        fn get_block(&self, x: i32, y: i32, z: i32) -> Option<(String, Vec<(String, String)>)> {
            if !self.loaded {
                return None;
            }
            self.blocks.get(&(x, y, z)).cloned()
        }
        fn is_chunk_loaded(&self, _chunk_x: i32, _chunk_z: i32) -> bool {
            self.loaded
        }
        fn min_y(&self) -> i32 {
            self.min_y
        }
        fn height(&self) -> i32 {
            self.height
        }
    }

    fn placement() -> Placement {
        let mut palette = Palette::new();
        palette.add(PaletteEntry::new("minecraft:air".into(), vec![]));
        palette.add(PaletteEntry::new("minecraft:stone".into(), vec![]));
        palette.add(PaletteEntry::new(
            "minecraft:oak_stairs".into(),
            vec![
                ("facing".into(), "east".into()),
                ("half".into(), "bottom".into()),
            ],
        ));
        // 2x1x2 region
        let size = LocalBlockPos::new(2, 1, 2);
        // (0,0,0)=air, (1,0,0)=stone, (0,0,1)=stairs, (1,0,1)=stone
        let ids = vec![0u32, 1, 2, 1];
        let region = RegionInfo::from_ids(
            "Main".into(),
            LocalBlockPos::new(0, 0, 0),
            size,
            palette,
            &ids,
        )
        .unwrap();
        let schematic = Arc::new(Schematic::from_regions("Test", vec![region]));
        Placement::new(schematic, LocalBlockPos::new(0, 64, 0))
    }

    #[test]
    fn counts_match_missing_wrong_block_wrong_state_and_extras() {
        let p = placement();
        let mut world = FakeWorld::new();
        // (1,64,0) expected stone -> stone (Match)
        world.set(1, 64, 0, "minecraft:stone");
        // (0,64,1) expected stairs[east,bottom] -> stairs[west,bottom] (WrongState)
        world.set(0, 64, 1, "minecraft:oak_stairs[facing=west,half=bottom]");
        // (1,64,1) expected stone -> dirt (WrongBlock)
        world.set(1, 64, 1, "minecraft:dirt");
        // (0,64,0) expected air -> extra glass (Extra)
        world.set(0, 64, 0, "minecraft:glass");
        // (5,64,5) missing expected? add a second region? Instead remove match to test missing separately.
        let (chunks, cells) = scan_placement_detailed(&p, &world, Some(64));
        assert_eq!(chunks.len(), 1);
        let c = &chunks[0];
        assert_eq!(c.chunk_x, 0);
        assert_eq!(c.chunk_z, 0);
        assert_eq!(c.matches, 1);
        assert_eq!(c.wrong_states, 1);
        assert_eq!(c.wrong_blocks, 1);
        assert_eq!(c.extras, 1);
        assert_eq!(c.missing, 0);
        assert_eq!(cells.len(), 4);
        assert!(cells
            .iter()
            .any(|c| c.status == CellStatus::Extra && c.world == LocalBlockPos::new(0, 64, 0)));
    }

    #[test]
    fn missing_block_and_unloaded_chunks() {
        let p = placement();
        let mut world = FakeWorld::new();
        world.set(1, 64, 0, "minecraft:stone");
        // Air in a loaded chunk is also a missing block, not a wrong block.
        world.set(0, 64, 1, "minecraft:air");
        // other positions empty -> missing
        let chunks = scan_placement(&p, &world);
        assert_eq!(chunks[0].matches, 1);
        assert_eq!(chunks[0].missing, 2);
        assert_eq!(chunks[0].wrong_blocks, 0);

        world.loaded = false;
        let chunks = scan_placement(&p, &world);
        assert!(chunks.is_empty());
    }

    #[test]
    fn negative_coordinates_and_boundary_fix() {
        // Regression for cz_min bug (was .min instead of .max) and negative chunks.
        let mut palette = Palette::new();
        palette.add(PaletteEntry::new("minecraft:air".into(), vec![]));
        palette.add(PaletteEntry::new("minecraft:stone".into(), vec![]));
        let region = RegionInfo::from_ids(
            "Neg".into(),
            LocalBlockPos::new(-17, 0, -17),
            LocalBlockPos::new(3, 1, 3),
            palette,
            &[1; 9],
        )
        .unwrap();
        let schematic = Arc::new(Schematic::from_regions("Neg", vec![region]));
        let mut p = Placement::new(schematic, LocalBlockPos::new(0, 64, 0));
        p.comparison_mode = ComparisonMode::On;
        let mut world = FakeWorld::new();
        for x in -17..=-15 {
            for z in -17..=-15 {
                world.set(x, 64, z, "minecraft:stone");
            }
        }
        let chunks = scan_placement(&p, &world);
        assert_eq!(chunks.len(), 4); // spans chunks (-2,-2), (-2,-1), (-1,-2), (-1,-1)
        let total: usize = chunks.iter().map(|c| c.matches).sum();
        assert_eq!(total, 9);
        assert!(chunks.iter().all(|c| c.wrong_blocks == 0 && c.missing == 0));
    }
}
