//! Глобальное состояние мода.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use uuid::Uuid;

use crate::compare::report::ComparisonReport;
use crate::compare::scan::ScannedCell;
use crate::config::ConfigState;
use crate::editor::history::History;
use crate::interaction::easy_place::EasyPlaceState;
use crate::json::{parse_json, Json};
use crate::material_list::MaterialList;
use crate::placement::placement::{ComparisonMode, LayerMode, Placement, PlacementMode, RenderStyle};
use crate::placement::selection::SelectionArea;
use crate::persistence::{FileStorage, SavedState, SchemaIndex, SchemaIndexEntry};
use crate::schematic::litematic::Schematic;
use crate::schematic::transform::{LocalBlockPos, Mirror, Rotation};

/// UUID для этого мода.
pub const MOD_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// ID мира (для инвалидации).
pub type WorldId = u64;

/// Кэш результата сравнения размещения.
#[derive(Clone, Debug)]
pub struct ComparisonCache {
    /// Агрегированный отчёт.
    pub report: ComparisonReport,
    /// Статусы клеток для подсветки.
    pub cells: Vec<ScannedCell>,
    /// Размерность на момент проверки.
    pub dimension: String,
}

/// Кэш списка материалов для GUI (пересчитывается при смене источника).
#[derive(Clone, Debug)]
pub struct MaterialCache {
    /// Ключ источника (`p:<uuid>` для размещения, `s:<schema>` для схемы).
    pub key: String,
    /// Человекочитаемое описание источника.
    pub source_label: String,
    /// Агрегированный список материалов.
    pub list: MaterialList,
}

/// Отпечаток файла схемы (размер + время изменения) для авто-обновления.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaFileStamp {
    /// Размер файла в байтах.
    pub size: u64,
    /// Время последнего изменения.
    pub modified: Option<std::time::SystemTime>,
}

/// Итог синхронизации каталога схем с кэшем.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchemaSyncSummary {
    /// Новые файлы, загруженные в кэш.
    pub added: Vec<String>,
    /// Изменённые файлы, перечитанные в кэш.
    pub updated: Vec<String>,
    /// Удалённые файлы, выгруженные из кэша.
    pub removed: Vec<String>,
    /// Ошибки чтения/разбора (файл, текст ошибки).
    pub failed: Vec<(String, String)>,
    /// Сколько размещений удалено вместе с исчезнувшими схемами.
    pub removed_placements: usize,
    /// Текущее количество загруженных схем.
    pub total: usize,
}

impl SchemaSyncSummary {
    /// Были ли изменения или ошибки при синхронизации.
    pub fn changed(&self) -> bool {
        !self.added.is_empty()
            || !self.updated.is_empty()
            || !self.removed.is_empty()
            || !self.failed.is_empty()
            || self.removed_placements > 0
    }

    /// Короткое описание изменений для статус-бара.
    pub fn status_line(&self) -> Option<String> {
        if !self.changed() {
            return None;
        }
        let mut parts = Vec::new();
        if !self.added.is_empty() {
            parts.push(format!("+{} added", self.added.len()));
        }
        if !self.updated.is_empty() {
            parts.push(format!("~{} updated", self.updated.len()));
        }
        if !self.removed.is_empty() {
            parts.push(format!("-{} removed", self.removed.len()));
        }
        if self.removed_placements > 0 {
            parts.push(format!(
                "{} placement(s) removed",
                self.removed_placements
            ));
        }
        if !self.failed.is_empty() {
            parts.push(format!("{} failed", self.failed.len()));
        }
        let mut message = format!("Schemas: {}", parts.join(", "));
        if let Some((file, error)) = self.failed.first() {
            let detail = error.lines().next().unwrap_or(error);
            message.push_str(&format!(" — {file}: {detail}"));
        }
        Some(message)
    }
}

/// Глобальное состояние мода.
pub struct ModState {
    /// Конфигурация.
    pub config: ConfigState,
    /// Загруженные схемы (ключ — имя без расширения).
    pub schemas: HashMap<String, Arc<Schematic>>,
    /// Активные размещения.
    pub placements: Vec<RwLock<Placement>>,
    /// Выделения (сохранённые).
    pub selections: Vec<SelectionArea>,
    /// Временная точка 1 выделения.
    pub selection_point1: Option<(i32, i32, i32)>,
    /// Временная точка 2 выделения.
    pub selection_point2: Option<(i32, i32, i32)>,
    /// Текущее размещение.
    pub current_placement: Option<Uuid>,
    /// Выбранная в GUI схема (ключ в `schemas`).
    pub selected_schema: Option<String>,
    /// ID текущего мира.
    pub world_id: Option<WorldId>,
    /// Storage.
    pub storage: FileStorage,
    /// Индекс схем.
    pub schema_index: SchemaIndex,
    /// Отпечатки файлов схем, загруженных из `schemas/` (для авто-обновления).
    pub schema_file_stamps: BTreeMap<String, SchemaFileStamp>,
    /// Счётчик тиков авто-обновления схем из папки.
    pub schema_refresh_tick_counter: i32,
    /// Индикатор загружен в мир.
    pub in_world: bool,
    /// Текущая размерность клиента.
    pub dimension: String,
    /// Прогресс фоновой операции.
    pub background_progress: Option<BackgroundProgress>,
    /// История редактирования.
    pub editor_history: History,
    /// Кэш сравнения по ID размещения.
    pub comparisons: HashMap<Uuid, ComparisonCache>,
    /// Состояние Easy Place.
    pub easy_place: EasyPlaceState,
    /// Последнее обновление Easy Place (миллисекунды клиента).
    pub last_easy_place_ms: u64,
    /// Счётчик пропущенных тиков Easy Place.
    pub easy_place_counter: i32,
    /// Флаг необходимости сохранить состояние.
    pub state_dirty: bool,
    /// Активная вкладка GUI (0-5).
    pub current_tab: usize,
    /// Прокрутка списков GUI по вкладкам.
    pub ui_scroll: [usize; 6],
    /// Последнее информационное сообщение для статус-бара.
    pub status_message: Option<String>,
    /// Счётчик тиков для фонового обновления проверки мира.
    pub verify_tick_counter: i32,
    /// Кэш списка материалов для вкладки Materials.
    pub materials_cache: Option<MaterialCache>,
    /// Предыдущее состояние удержания зарегистрированных клавиш (для edge-trigger).
    pub hotkey_was_down: Vec<bool>,
}

/// `Default` должен создавать состояние через `new()`, чтобы `storage`
/// получил реальный путь (`%APPDATA%\rustematica`), а не пустой.
impl Default for ModState {
    fn default() -> Self {
        Self::new()
    }
}

/// Прогресс фоновой операции.
#[derive(Clone, Debug)]
pub struct BackgroundProgress {
    /// Название операции.
    pub operation: String,
    /// Текущий шаг.
    pub current: usize,
    /// Общий шаг.
    pub total: usize,
}

/// Нормализованный ключ схемы (без расширения, нижний регистр).
pub fn normalize_schema_key(name: &str) -> String {
    let trimmed = name.trim().trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower
        .strip_suffix(".litematic")
        .or_else(|| lower.strip_suffix(".schem"))
        .or_else(|| lower.strip_suffix(".schematic"))
        .unwrap_or(&lower);
    stripped.to_string()
}

/// Активный (первый по порядку) файл для каждой группы схем с одинаковым
/// нормализованным именем.
fn schema_group_winners(
    files: &BTreeMap<String, SchemaFileStamp>,
) -> BTreeMap<String, (String, SchemaFileStamp)> {
    let mut winners: BTreeMap<String, (String, SchemaFileStamp)> = BTreeMap::new();
    for (file, stamp) in files {
        let norm = normalize_schema_key(file);
        winners
            .entry(norm)
            .or_insert_with(|| (file.clone(), stamp.clone()));
    }
    winners
}

/// Ключ схемы для отображения (без расширения).
pub fn schema_display_key(name: &str) -> String {
    let trimmed = name.trim().trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();
    for ext in [".litematic", ".schem"] {
        if lower.ends_with(ext) {
            return trimmed[..trimmed.len() - ext.len()].to_string();
        }
    }
    trimmed.to_string()
}

/// Рекурсивно скопировать каталог (для миграции старого хранилища).
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Каталог хранения мода: `<root>/rustematica`, с однократной миграцией из
/// старого `<root>/rustematic` (ошибочная папка 1.0.2) или `<root>/horizon_schematic`,
/// если новый каталог ещё не создан.
pub fn migrate_legacy_storage(root: &Path) -> PathBuf {
    let new_dir = root.join("rustematica");
    if !new_dir.exists() {
        for old_dir in [root.join("rustematic"), root.join("horizon_schematic")] {
            if old_dir.exists() {
                let _ = copy_dir_recursive(&old_dir, &new_dir);
                break;
            }
        }
    }
    new_dir
}

impl ModState {
    /// Создать новое состояние.
    pub fn new() -> Self {
        // Пробуем APPDATA, затем AppData\Local, затем current dir.
        let base = std::env::var("APPDATA")
            .ok()
            .filter(|p| !p.is_empty())
            .map(|p| migrate_legacy_storage(&PathBuf::from(p)))
            .or_else(|| {
                std::env::var("LOCALAPPDATA")
                    .ok()
                    .filter(|p| !p.is_empty())
                    .map(|p| migrate_legacy_storage(&PathBuf::from(p)))
            })
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("rustematica")));

        let storage = FileStorage::new(base);
        let config = ConfigState::default();
        if let Some(saved_config) = storage.load_config() {
            config.set(saved_config);
        }
        let schema_index = storage.load_index();

        Self {
            config,
            schemas: HashMap::new(),
            placements: Vec::new(),
            selections: Vec::new(),
            selection_point1: None,
            selection_point2: None,
            current_placement: None,
            selected_schema: None,
            world_id: None,
            storage,
            schema_index,
            schema_file_stamps: BTreeMap::new(),
            schema_refresh_tick_counter: 0,
            in_world: false,
            dimension: "minecraft:overworld".to_string(),
            background_progress: None,
            editor_history: History::new(64),
            comparisons: HashMap::new(),
            easy_place: EasyPlaceState::default(),
            last_easy_place_ms: 0,
            easy_place_counter: 0,
            state_dirty: false,
            current_tab: 0,
            ui_scroll: [0; 6],
            status_message: None,
            verify_tick_counter: 0,
            materials_cache: None,
            hotkey_was_down: vec![false; crate::keybinds::HOTKEYS.len()],
        }
    }

    /// Установить каталог хранения (из instance dir) и загрузить конфиг/индекс.
    pub fn set_storage(&mut self, base_dir: PathBuf) {
        self.storage = FileStorage::new(base_dir);
        if let Some(config) = self.storage.load_config() {
            self.config.set(config);
        }
        self.schema_index = self.storage.load_index();
        self.schema_file_stamps.clear();
        self.schema_refresh_tick_counter = 0;
    }

    /// Загрузить схему из байтов и положить в кэш.
    pub fn load_schematic(&mut self, data: &[u8], name: &str) -> Result<Arc<Schematic>, String> {
        let mut schematic = crate::schematic::litematic::load_schematic(data).map_err(|e| e.to_string())?;
        let key = schema_display_key(name);
        if schematic.metadata.name.trim().is_empty() {
            schematic.metadata.name = key.clone();
        }
        let arc = Arc::new(schematic);
        self.schemas.insert(key, arc.clone());
        Ok(arc)
    }

    /// Normalize every cached schematic against the running game's block
    /// metadata (fills properties added in newer versions and drops stale ones).
    pub fn normalize_schemas_with_host(&mut self, host: &dyn mod_api::ClientHost) {
        for schema in self.schemas.values_mut() {
            let schematic = Arc::make_mut(schema);
            crate::version_compat::normalize_schematic_with_host(schematic, host);
        }
    }

    /// Найти ключ схемы в кэше (без учёта регистра и расширения).
    pub fn find_schema_key(&self, name: &str) -> Option<String> {
        let target = normalize_schema_key(name);
        if target.is_empty() {
            return None;
        }
        self.schemas
            .keys()
            .find(|k| normalize_schema_key(k) == target)
            .cloned()
    }

    /// Загрузить схему из кэша или файла в `schemas/`.
    pub fn load_schematic_named(&mut self, name: &str) -> Result<(String, Arc<Schematic>), String> {
        if let Some(key) = self.find_schema_key(name) {
            if let Some(schema) = self.schemas.get(&key) {
                return Ok((key, schema.clone()));
            }
        }
        let trimmed = name.trim().trim_matches('"');
        if trimmed.is_empty() {
            return Err("Schematic name is empty".to_string());
        }
        let Some(path) = self.storage.schema_path(trimmed) else {
            return Err(format!("Invalid schematic name: '{trimmed}'"));
        };
        let data = std::fs::read(&path)
            .map_err(|e| format!("Failed to read schematic '{}': {e}", path.display()))?;
        let key = schema_display_key(trimmed);
        let schema = self.load_schematic(&data, &key)?;
        let size = data.len() as u64;
        let modified = std::fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let dimensions = schema
            .size()
            .map(|(x, y, z)| format!("{x}x{y}x{z}"))
            .unwrap_or_else(|| "0x0x0".into());
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(trimmed)
            .to_string();
        let entry = SchemaIndexEntry {
            path: file_name,
            name: schema.metadata.display_name(),
            size,
            modified,
            dimensions,
            valid: schema.is_valid(),
        };
        self.schema_index.entries.retain(|e| e.path != entry.path);
        self.schema_index.entries.push(entry.clone());
        self.schema_index.entries.sort_by(|a, b| a.path.cmp(&b.path));
        let _ = self.storage.add_to_index(entry);
        Ok((key, schema))
    }

    /// Перечитать список файлов схем из каталога хранения в индекс.
    pub fn refresh_schema_index(&mut self) {
        let files = self.storage.list_schema_files();
        let mut entries = Vec::new();
        for file in files {
            let path = self.storage.schemas_dir().join(&file);
            let meta = std::fs::metadata(&path).ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let valid = self.storage.read_schema_file(&file).is_some();
            entries.push(SchemaIndexEntry {
                path: file.clone(),
                name: schema_display_key(&file),
                size,
                modified,
                dimensions: String::new(),
                valid,
            });
        }
        self.schema_index = SchemaIndex { entries };
        let _ = self.storage.save_index(&self.schema_index);
    }

    /// Снять текущие отпечатки `.litematic`/`.schem` из каталога `schemas/`.
    pub fn schema_file_snapshot(&self) -> BTreeMap<String, SchemaFileStamp> {
        let mut snapshot = BTreeMap::new();
        for file in self.storage.list_schema_files() {
            let path = self.storage.schemas_dir().join(&file);
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            snapshot.insert(
                file,
                SchemaFileStamp {
                    size: meta.len(),
                    modified: meta.modified().ok(),
                },
            );
        }
        snapshot
    }

    /// Ключи схем в кэше для каждого размещения (до перезагрузки файлов).
    fn placement_schema_cache_keys(&self) -> Vec<(Uuid, Option<String>)> {
        self.placements
            .iter()
            .filter_map(|p| {
                let guard = p.read().ok()?;
                let key = self
                    .schemas
                    .iter()
                    .find(|(_, schema)| Arc::ptr_eq(schema, &guard.schematic))
                    .map(|(key, _)| key.clone());
                Some((guard.id, key))
            })
            .collect()
    }

    /// Синхронизировать кэш схем с каталогом `schemas/`.
    ///
    /// При `force = false` перечитываются только новые/изменённые файлы
    /// (сравнение по размеру и времени изменения), а исчезнувшие файлы
    /// выгружаются вместе со своими размещениями. При `force = true`
    /// перечитываются все файлы (ручной Reload / старт клиента).
    /// Размещения, ссылавшиеся на перечитанную схему, автоматически получают
    /// новый Arc схемы, а кэш сравнения для них сбрасывается.
    pub fn sync_schemas_from_folder(
        &mut self,
        host: Option<&dyn mod_api::ClientHost>,
        force: bool,
    ) -> SchemaSyncSummary {
        let current = self.schema_file_snapshot();
        let mut summary = SchemaSyncSummary {
            total: self.schemas.len(),
            ..Default::default()
        };
        if !force && current == self.schema_file_stamps {
            return summary;
        }

        let placement_keys = self.placement_schema_cache_keys();
        let old_winners = schema_group_winners(&self.schema_file_stamps);
        let current_winners = schema_group_winners(&current);
        let mut changed = false;

        // В кэше одна схема на нормализованное имя. Если в папке одновременно
        // лежат файлы с совпадающими именами (например, `.litematic` и `.schem`
        // или отличающиеся регистром), активным считается первый по порядку.
        // При его удалении/переименовании автоматически подхватывается следующий.
        for (norm, (file, stamp)) in &current_winners {
            let needs_reload = force
                || old_winners
                    .get(norm)
                    .map(|(old_file, old_stamp)| old_file != file || old_stamp != stamp)
                    .unwrap_or(true);
            if !needs_reload {
                continue;
            }
            let path = self.storage.schemas_dir().join(file);
            let data = match std::fs::read(&path) {
                Ok(data) => data,
                Err(error) => {
                    summary.failed.push((file.clone(), error.to_string()));
                    continue;
                }
            };
            let mut schematic = match crate::schematic::litematic::load_schematic(&data) {
                Ok(schematic) => schematic,
                Err(error) => {
                    summary.failed.push((file.clone(), error.to_string()));
                    continue;
                }
            };
            let key = schema_display_key(file);
            if schematic.metadata.name.trim().is_empty() {
                schematic.metadata.name = key.clone();
            }
            if let Some(host) = host {
                crate::version_compat::normalize_schematic_with_host(&mut schematic, host);
            }
            let arc = Arc::new(schematic);

            let old_key = self
                .find_schema_key(file)
                .filter(|old_key| self.schemas.contains_key(old_key));
            let was_update = old_key.is_some();
            if let Some(old_key) = old_key {
                for (placement_id, placement_key) in &placement_keys {
                    if placement_key.as_deref() == Some(old_key.as_str())
                        && self.update_placement(*placement_id, |p| {
                            p.schematic = arc.clone();
                        })
                    {
                        self.comparisons.remove(placement_id);
                    }
                }
                if self.selected_schema.as_deref() == Some(old_key.as_str()) {
                    self.selected_schema = Some(key.clone());
                }
                self.schemas.remove(&old_key);
            }
            self.schemas.insert(key, arc);
            if was_update {
                summary.updated.push(file.clone());
            } else {
                summary.added.push(file.clone());
            }
            changed = true;
        }

        // Группы, полностью исчезнувшие из папки: выгружаем схему и её размещения.
        // Если у группы остался другой файл, выше он уже был перечитан как новый
        // активный победитель (или сохранён старый кэш при ошибке разбора).
        for (norm, (file, _stamp)) in &old_winners {
            if current_winners.contains_key(norm) {
                continue;
            }
            let Some(old_key) = self
                .find_schema_key(file)
                .filter(|old_key| self.schemas.contains_key(old_key))
            else {
                continue;
            };
            self.schemas.remove(&old_key);
            if self.selected_schema.as_deref() == Some(old_key.as_str()) {
                self.selected_schema = None;
            }
            let remove_ids: Vec<Uuid> = placement_keys
                .iter()
                .filter_map(|(placement_id, placement_key)| {
                    (placement_key.as_deref() == Some(old_key.as_str()))
                        .then_some(*placement_id)
                })
                .collect();
            for placement_id in remove_ids {
                if self.remove_placement(placement_id) {
                    summary.removed_placements += 1;
                }
            }
            summary.removed.push(file.clone());
            changed = true;
        }

        // При полном Reload убираем из кэша схемы, которых уже нет в папке
        // (например, загруженные в обход индекса файлов).
        if force {
            let current_norm_keys: BTreeSet<String> = current_winners.keys().cloned().collect();
            let orphan_keys: Vec<String> = self
                .schemas
                .keys()
                .filter(|key| !current_norm_keys.contains(&normalize_schema_key(key)))
                .cloned()
                .collect();
            for old_key in orphan_keys {
                self.schemas.remove(&old_key);
                if self.selected_schema.as_deref() == Some(old_key.as_str()) {
                    self.selected_schema = None;
                }
                let remove_ids: Vec<Uuid> = placement_keys
                    .iter()
                    .filter_map(|(placement_id, placement_key)| {
                        (placement_key.as_deref() == Some(old_key.as_str()))
                            .then_some(*placement_id)
                    })
                    .collect();
                for placement_id in remove_ids {
                    if self.remove_placement(placement_id) {
                        summary.removed_placements += 1;
                    }
                }
                changed = true;
            }
        }

        self.schema_file_stamps = current.clone();

        let mut entries = Vec::with_capacity(current.len());
        for (file, stamp) in &current {
            let key = schema_display_key(file);
            let modified = stamp
                .modified
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs() as i64)
                .unwrap_or(0);
            let (name, dimensions, valid) = match self.schemas.get(&key) {
                Some(schema) => (
                    schema.metadata.display_name(),
                    schema
                        .size()
                        .map(|(x, y, z)| format!("{x}x{y}x{z}"))
                        .unwrap_or_else(|| "0x0x0".into()),
                    schema.is_valid(),
                ),
                None => (key.clone(), String::new(), false),
            };
            entries.push(SchemaIndexEntry {
                path: file.clone(),
                name,
                size: stamp.size,
                modified,
                dimensions,
                valid,
            });
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        self.schema_index = SchemaIndex { entries };
        let _ = self.storage.save_index(&self.schema_index);

        if changed {
            self.materials_cache = None;
            self.state_dirty = true;
        }
        summary.total = self.schemas.len();
        summary
    }

    /// Выбрать схему в GUI по имени/ключу.
    pub fn select_schema(&mut self, name: &str) -> bool {
        if let Some(key) = self.find_schema_key(name) {
            self.selected_schema = Some(key);
            self.state_dirty = true;
            true
        } else {
            false
        }
    }

    /// Разместить выбранную в GUI схему в точке `origin`.
    pub fn add_selected_placement(&mut self, origin: LocalBlockPos) -> Option<Uuid> {
        let key = self.selected_schema.clone()?;
        self.add_placement(&key, origin)
    }

    /// Создать размещение (в текущей размерности).
    pub fn add_placement(
        &mut self,
        schema_id: &str,
        origin: LocalBlockPos,
    ) -> Option<Uuid> {
        let key = self.find_schema_key(schema_id).unwrap_or_else(|| schema_display_key(schema_id));
        let schematic = self.schemas.get(&key)?.clone();
        let mut placement = Placement::new(schematic, origin);
        if !self.dimension.is_empty() {
            placement.dimension = self.dimension.clone();
        }
        placement.opacity = self.config.get().ghost_opacity;
        let id = placement.id;
        self.placements.push(RwLock::new(placement));
        if self.current_placement.is_none() {
            self.current_placement = Some(id);
        }
        self.state_dirty = true;
        Some(id)
    }

    /// Удалить размещение.
    pub fn remove_placement(&mut self, id: Uuid) -> bool {
        let idx = self.placements.iter().position(|p| {
            p.read().map(|p| p.id == id).unwrap_or(false)
        });
        if let Some(i) = idx {
            self.placements.remove(i);
            self.comparisons.remove(&id);
            if self.current_placement == Some(id) {
                self.current_placement = self.placements.first().and_then(|p| p.read().ok().map(|p| p.id));
            }
            self.state_dirty = true;
            true
        } else {
            false
        }
    }

    /// Удалить все размещения.
    pub fn clear_placements(&mut self) {
        self.placements.clear();
        self.comparisons.clear();
        self.current_placement = None;
        self.state_dirty = true;
    }

    /// ID всех размещений в порядке добавления.
    pub fn placement_ids(&self) -> Vec<Uuid> {
        self.placements
            .iter()
            .filter_map(|p| p.read().ok().map(|p| p.id))
            .collect()
    }

    /// Клонировать текущее размещение.
    pub fn current_placement_clone(&self) -> Option<Placement> {
        let id = self.current_placement?;
        self.placement_clone(id)
    }

    /// Клонировать размещение по ID.
    pub fn placement_clone(&self, id: Uuid) -> Option<Placement> {
        self.placements
            .iter()
            .find_map(|p| {
                let guard = p.read().ok()?;
                (guard.id == id).then(|| guard.clone())
            })
    }

    /// Изменить размещение по ID.
    pub fn update_placement<F: FnOnce(&mut Placement)>(&mut self, id: Uuid, f: F) -> bool {
        for p in &self.placements {
            if let Ok(mut guard) = p.write() {
                if guard.id == id {
                    f(&mut guard);
                    self.state_dirty = true;
                    return true;
                }
            }
        }
        false
    }

    /// Выбрать следующее размещение (по кругу).
    pub fn select_next_placement(&mut self) -> Option<Uuid> {
        let ids = self.placement_ids();
        if ids.is_empty() {
            self.current_placement = None;
            return None;
        }
        let next = match self.current_placement.and_then(|c| ids.iter().position(|id| *id == c)) {
            Some(i) => ids[(i + 1) % ids.len()],
            None => ids[0],
        };
        self.current_placement = Some(next);
        self.state_dirty = true;
        Some(next)
    }

    /// Найти схему по имени Arc (для сохранения привязки).
    pub fn schema_key_of(&self, schematic: &Arc<Schematic>) -> String {
        for (key, schema) in &self.schemas {
            if Arc::ptr_eq(schema, schematic) {
                return key.clone();
            }
        }
        let meta_name = schematic.metadata.display_name();
        if meta_name == "<unnamed>" {
            "schematic".to_string()
        } else {
            meta_name
        }
    }

    /// Войти в мир.
    pub fn enter_world(&mut self, world_id: WorldId, dimension: &str) {
        self.world_id = Some(world_id);
        self.in_world = true;
        self.dimension = dimension.to_string();
    }

    /// Выйти из мира.
    pub fn exit_world(&mut self) {
        self.world_id = None;
        self.in_world = false;
        self.placements.clear();
        self.comparisons.clear();
        self.current_placement = None;
        self.background_progress = None;
        self.easy_place = EasyPlaceState::default();
        self.materials_cache = None;
        self.status_message = None;
    }

    /// Проверить, что в мире.
    pub fn check_world(&self) -> Option<WorldId> {
        self.world_id
    }

    // ─── Сохранение/загрузка размещений и выделений ───

    /// Сохранить состояние мода в `state.json`.
    pub fn save_persistent_state(&mut self) -> bool {
        let mut state = SavedState {
            config_version: 1,
            last_opened: self.config.get().last_opened,
            selections: self.selections.iter().map(SelectionArea::encode).collect(),
            ..Default::default()
        };
        for p in &self.placements {
            if let Ok(placement) = p.read() {
                let schema_name = self.schema_key_of(&placement.schematic);
                state
                    .placements
                    .insert(placement.id.to_string(), encode_placement(&placement, &schema_name));
            }
        }
        state.ui_preferences.insert(
            "current_placement".to_string(),
            self.current_placement.map(|u| u.to_string()).unwrap_or_default(),
        );
        state.ui_preferences.insert(
            "selected_schema".to_string(),
            self.selected_schema.clone().unwrap_or_default(),
        );
        let ok = self.storage.save_state(&state);
        let _ = self.storage.save_config(&self.config.get());
        self.state_dirty = !ok;
        ok
    }

    /// Загрузить сохранённые размещения и выделения из `state.json`.
    /// Возвращает количество восстановленных размещений.
    /// Повторный вызов безопасен: прежние загруженные размещения заменяются,
    /// дубликаты не появляются (client_setup + client_level_load).
    pub fn restore_persistent_state(&mut self) -> usize {
        let state = self.storage.load_state();
        self.placements.clear();
        self.comparisons.clear();
        self.materials_cache = None;
        self.current_placement = None;
        self.selected_schema = None;
        self.selections = state
            .selections
            .iter()
            .filter_map(|s| SelectionArea::decode(s))
            .collect();
        let mut restored = 0usize;
        for (_id, encoded) in state.placements {
            let Some(decoded) = decode_placement(&encoded) else {
                continue;
            };
            let schema = match self.load_schematic_named(&decoded.schema_name) {
                Ok((_, s)) => s,
                Err(_) => continue,
            };
            let mut placement = Placement::new(schema, decoded.origin);
            placement.dimension = decoded.dimension;
            placement.rotation = decoded.rotation;
            placement.mirror = decoded.mirror;
            placement.opacity = decoded.opacity;
            placement.layer_mode = decoded.layer_mode;
            placement.render_style = decoded.render_style;
            placement.comparison_mode = decoded.comparison_mode;
            placement.visible = decoded.visible;
            placement.placement_mode = decoded.placement_mode;
            placement.moving = false;
            if let Some(id) = Uuid::parse_str(&decoded.id).ok() {
                placement.id = id;
            }
            let id = placement.id;
            self.placements.push(RwLock::new(placement));
            restored += 1;
            if self.current_placement.is_none() {
                self.current_placement = Some(id);
            }
        }
        if let Some(pref) = state.ui_preferences.get("current_placement") {
            if let Some(id) = Uuid::parse_str(pref).ok() {
                if self.placements.iter().any(|p| p.read().map(|p| p.id == id).unwrap_or(false)) {
                    self.current_placement = Some(id);
                }
            }
        }
        if let Some(name) = state.ui_preferences.get("selected_schema") {
            if !name.is_empty() {
                if let Some(key) = self.find_schema_key(name) {
                    self.selected_schema = Some(key);
                }
            }
        }
        restored
    }
}

/// Закодированные данные размещения для state.json.
#[derive(Clone, Debug)]
pub struct DecodedPlacement {
    pub id: String,
    pub schema_name: String,
    pub origin: LocalBlockPos,
    pub dimension: String,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub opacity: u8,
    pub layer_mode: LayerMode,
    pub render_style: RenderStyle,
    pub comparison_mode: ComparisonMode,
    pub visible: bool,
    pub placement_mode: PlacementMode,
}

/// Сериализовать режим слоёв в строку.
pub fn encode_layer_mode(mode: &LayerMode) -> String {
    match mode {
        LayerMode::Single { layer } => format!("single:{layer}"),
        LayerMode::Range {
            min_layer,
            max_layer,
        } => format!("range:{min_layer}:{max_layer}"),
        LayerMode::AllAbove { min_layer } => format!("above:{min_layer}"),
        LayerMode::AllBelow { max_layer } => format!("below:{max_layer}"),
        LayerMode::PlayerLayer => "player".to_string(),
        LayerMode::All => "all".to_string(),
    }
}

/// Разобрать режим слоёв из строки.
pub fn decode_layer_mode(text: &str) -> Option<LayerMode> {
    let parts: Vec<&str> = text.split(':').collect();
    match parts.as_slice() {
        ["all"] => Some(LayerMode::All),
        ["player"] => Some(LayerMode::PlayerLayer),
        ["single", layer] => Some(LayerMode::Single {
            layer: layer.parse().ok()?,
        }),
        ["range", min, max] => Some(LayerMode::Range {
            min_layer: min.parse().ok()?,
            max_layer: max.parse().ok()?,
        }),
        ["above", min] => Some(LayerMode::AllAbove {
            min_layer: min.parse().ok()?,
        }),
        ["below", max] => Some(LayerMode::AllBelow {
            max_layer: max.parse().ok()?,
        }),
        _ => None,
    }
}

fn encode_placement(placement: &Placement, schema_name: &str) -> String {
    let value = Json::object(vec![
        ("id", Json::String(placement.id.to_string())),
        ("schema", Json::String(schema_name.to_string())),
        (
            "origin",
            Json::Array(vec![
                Json::Int(placement.origin.x as i64),
                Json::Int(placement.origin.y as i64),
                Json::Int(placement.origin.z as i64),
            ]),
        ),
        ("dimension", Json::String(placement.dimension.clone())),
        ("rotation", Json::String(placement.rotation.as_str().to_string())),
        ("mirror", Json::String(placement.mirror.as_str().to_string())),
        ("opacity", Json::Int(placement.opacity as i64)),
        ("layer", Json::String(encode_layer_mode(&placement.layer_mode))),
        ("style", Json::String(placement.render_style.as_str().to_string())),
        (
            "compare",
            Json::String(placement.comparison_mode.as_str().to_string()),
        ),
        ("visible", Json::Bool(placement.visible)),
        (
            "mode",
            Json::String(placement.placement_mode.as_str().to_string()),
        ),
    ]);
    value.to_string_compact()
}

fn decode_placement(encoded: &str) -> Option<DecodedPlacement> {
    let value = parse_json(encoded).ok()?;
    let schema_name = value.get_str("schema")?.to_string();
    let origin_arr = value.get("origin")?.as_array()?;
    if origin_arr.len() != 3 {
        return None;
    }
    let origin = LocalBlockPos::new(
        origin_arr[0].as_i64()? as i32,
        origin_arr[1].as_i64()? as i32,
        origin_arr[2].as_i64()? as i32,
    );
    let dimension = value
        .get_str("dimension")
        .unwrap_or("minecraft:overworld")
        .to_string();
    let rotation = Rotation::parse(value.get_str("rotation").unwrap_or("0")).unwrap_or(Rotation::R0);
    let mirror = Mirror::parse(value.get_str("mirror").unwrap_or("none")).unwrap_or(Mirror::None);
    let opacity = value.get_i64("opacity").unwrap_or(255).clamp(0, 255) as u8;
    let layer_mode = decode_layer_mode(value.get_str("layer").unwrap_or("all")).unwrap_or(LayerMode::All);
    let render_style =
        RenderStyle::parse(value.get_str("style").unwrap_or("all")).unwrap_or(RenderStyle::All);
    let comparison_mode = ComparisonMode::parse(value.get_str("compare").unwrap_or("off"))
        .unwrap_or(ComparisonMode::Off);
    let visible = value.get_bool("visible").unwrap_or(true);
    let placement_mode = PlacementMode::parse(value.get_str("mode").unwrap_or("free"))
        .unwrap_or(PlacementMode::Free);
    Some(DecodedPlacement {
        id: value.get_str("id").unwrap_or("").to_string(),
        schema_name,
        origin,
        dimension,
        rotation,
        mirror,
        opacity,
        layer_mode,
        render_style,
        comparison_mode,
        visible,
        placement_mode,
    })
}

/// Построить карту `block_id -> count` без использования MaterialList (для отчётов).
pub fn count_blocks_by_id(schematic: &Schematic) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for region in &schematic.regions {
        for (_, _, _, _, entry) in region.iter_blocks() {
            *map.entry(entry.block_id.clone()).or_insert(0) += 1;
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic::palette::{Palette, PaletteEntry};
    use crate::schematic::region::RegionInfo;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustematica_state_{}_{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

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

    #[test]
    fn load_add_rotate_remove_placements() {
        let dir = temp_dir("placements");
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        let bytes = sample_schematic().to_litematic().unwrap();
        let schema = state.load_schematic(&bytes, "house.litematic").unwrap();
        assert!(state.find_schema_key("HOUSE").is_some());
        assert_eq!(schema.metadata.name, "House");
        state.dimension = "minecraft:overworld".into();
        let id = state
            .add_placement("house", LocalBlockPos::new(10, 64, 20))
            .unwrap();
        assert_eq!(state.current_placement, Some(id));
        assert_eq!(state.placement_ids().len(), 1);
        state.update_placement(id, |p| {
            p.rotate_ccw();
            p.mirror = Mirror::X;
            p.set_layer_mode(LayerMode::Single { layer: 2 });
        });
        let cloned = state.placement_clone(id).unwrap();
        assert_eq!(cloned.rotation, Rotation::R90);
        assert_eq!(cloned.mirror, Mirror::X);
        assert_eq!(cloned.layer_mode, LayerMode::Single { layer: 2 });
        assert_eq!(cloned.dimension, "minecraft:overworld");
        assert!(state.remove_placement(id));
        assert!(!state.remove_placement(id));
        assert!(state.placements.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn select_schema_and_add_selected_placement() {
        let dir = temp_dir("selected");
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        let bytes = sample_schematic().to_litematic().unwrap();
        state.load_schematic(&bytes, "house.litematic").unwrap();
        assert!(state.select_schema("HOUSE"));
        assert_eq!(state.selected_schema.as_deref(), Some("house"));
        assert!(!state.select_schema("missing"));
        assert_eq!(state.selected_schema.as_deref(), Some("house"));
        let id = state.add_selected_placement(LocalBlockPos::new(4, 70, 8)).unwrap();
        assert_eq!(state.current_placement, Some(id));
        assert_eq!(state.placement_ids(), vec![id]);
        let p = state.placement_clone(id).unwrap();
        assert_eq!(p.origin, LocalBlockPos::new(4, 70, 8));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persist_and_restore_placements_and_selections() {
        let dir = temp_dir("persist");
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        let bytes = sample_schematic().to_litematic().unwrap();
        state.storage.write_schema_file("house", &bytes);
        let (_, schema) = state.load_schematic_named("house").unwrap();
        state.dimension = "minecraft:the_nether".into();
        let mut placement = Placement::new(schema, LocalBlockPos::new(1, 70, -3));
        placement.dimension = "minecraft:the_nether".into();
        placement.rotation = Rotation::R270;
        placement.mirror = Mirror::Z;
        placement.opacity = 120;
        placement.layer_mode = LayerMode::Range {
            min_layer: 1,
            max_layer: 4,
        };
        placement.render_style = RenderStyle::Missing;
        placement.comparison_mode = ComparisonMode::OnHighlight;
        placement.visible = false;
        placement.placement_mode = PlacementMode::Crosshair;
        let id = placement.id;
        state.placements.push(RwLock::new(placement));
        state.current_placement = Some(id);
        state.selected_schema = Some("house".into());
        state.selections.push(SelectionArea::new(
            "my sel".into(),
            (1, 2, 3),
            (4, 5, 6),
        ));
        state.config.set({
            let mut c = state.config.get();
            c.ghost_opacity = 77;
            c
        });
        assert!(state.save_persistent_state());

        // Fresh state restores from disk.
        let mut other = ModState::new();
        other.set_storage(dir.clone());
        assert_eq!(other.config.get().ghost_opacity, 77);
        let restored = other.restore_persistent_state();
        assert_eq!(restored, 1);
        assert_eq!(other.selections.len(), 1);
        assert_eq!(other.selections[0].name, "my sel");
        assert_eq!(other.current_placement, Some(id));
        assert_eq!(other.selected_schema.as_deref(), Some("house"));
        let p = other.current_placement_clone().unwrap();
        assert_eq!(p.origin, LocalBlockPos::new(1, 70, -3));
        assert_eq!(p.dimension, "minecraft:the_nether");
        assert_eq!(p.rotation, Rotation::R270);
        assert_eq!(p.mirror, Mirror::Z);
        assert_eq!(p.opacity, 120);
        assert_eq!(
            p.layer_mode,
            LayerMode::Range {
                min_layer: 1,
                max_layer: 4
            }
        );
        assert_eq!(p.render_style, RenderStyle::Missing);
        assert_eq!(p.comparison_mode, ComparisonMode::OnHighlight);
        assert!(!p.visible);
        assert_eq!(p.placement_mode, PlacementMode::Crosshair);
        assert!(!p.moving);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_legacy_storage_directory() {
        let root = temp_dir("migrate_root");
        let old = root.join("horizon_schematic");
        std::fs::create_dir_all(old.join("schemas")).unwrap();
        std::fs::write(old.join("state.json"), "test-state").unwrap();
        std::fs::write(old.join("schemas").join("house.schem"), b"data").unwrap();
        let new_dir = migrate_legacy_storage(&root);
        assert_eq!(new_dir, root.join("rustematica"));
        assert_eq!(std::fs::read_to_string(new_dir.join("state.json")).unwrap(), "test-state");
        assert_eq!(
            std::fs::read(new_dir.join("schemas").join("house.schem")).unwrap(),
            b"data"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrates_previous_rustematic_storage_directory() {
        let root = temp_dir("migrate_rustematic_root");
        let old = root.join("rustematic");
        std::fs::create_dir_all(old.join("schemas")).unwrap();
        std::fs::write(old.join("config.json"), "test-config").unwrap();
        std::fs::write(old.join("schemas").join("house.litematic"), b"data").unwrap();
        let new_dir = migrate_legacy_storage(&root);
        assert_eq!(new_dir, root.join("rustematica"));
        assert_eq!(std::fs::read_to_string(new_dir.join("config.json")).unwrap(), "test-config");
        assert_eq!(
            std::fs::read(new_dir.join("schemas").join("house.litematic")).unwrap(),
            b"data"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn auto_sync_adds_updates_and_removes_schematics() {
        let dir = temp_dir("auto_sync");
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        state.dimension = "minecraft:overworld".into();

        let bytes = sample_schematic().to_litematic().unwrap();
        assert!(state.storage.write_schema_file("house.litematic", &bytes));

        let added = state.sync_schemas_from_folder(None, false);
        assert_eq!(added.added, vec!["house.litematic".to_string()]);
        assert!(added.updated.is_empty());
        assert!(added.removed.is_empty());
        assert!(state.schemas.contains_key("house"));
        let first_arc = state.schemas.get("house").unwrap().clone();

        // Без изменений файл повторно не перечитывается.
        let unchanged = state.sync_schemas_from_folder(None, false);
        assert!(!unchanged.changed());
        assert!(Arc::ptr_eq(&first_arc, state.schemas.get("house").unwrap()));

        assert!(state.select_schema("house"));
        let placement_id = state
            .add_placement("house", LocalBlockPos::new(2, 64, -3))
            .unwrap();
        state.materials_cache = Some(MaterialCache {
            key: format!("p:{placement_id}"),
            source_label: "test".into(),
            list: MaterialList::new(),
        });

        // Заменяем файл схемой большего размера.
        let mut bigger = sample_schematic();
        bigger.metadata.name = "Bigger".into();
        let mut palette = Palette::new();
        palette.add(PaletteEntry::new("minecraft:air".into(), vec![]));
        palette.add(PaletteEntry::new("minecraft:stone".into(), vec![]));
        palette.add(PaletteEntry::new("minecraft:oak_planks".into(), vec![]));
        bigger.regions.push(
            RegionInfo::from_ids(
                "Extra".into(),
                LocalBlockPos::new(4, 0, 0),
                LocalBlockPos::new(3, 1, 1),
                palette,
                &[2, 2, 1],
            )
            .unwrap(),
        );
        bigger.metadata.block_count = bigger.total_block_count() as i64;
        assert!(bigger.total_block_count() > first_arc.total_block_count());
        let bigger_bytes = bigger.to_litematic().unwrap();
        assert!(state.storage.write_schema_file("house.litematic", &bigger_bytes));

        let updated = state.sync_schemas_from_folder(None, false);
        assert_eq!(updated.updated, vec!["house.litematic".to_string()]);
        assert!(updated.added.is_empty());
        assert!(updated.failed.is_empty());
        assert_eq!(state.selected_schema.as_deref(), Some("house"));
        assert!(state.materials_cache.is_none());
        let new_arc = state.schemas.get("house").unwrap().clone();
        assert!(!Arc::ptr_eq(&first_arc, &new_arc));
        assert_eq!(new_arc.total_block_count(), bigger.total_block_count());
        let placement = state.placement_clone(placement_id).unwrap();
        assert!(Arc::ptr_eq(&placement.schematic, &new_arc));
        assert_eq!(placement.origin, LocalBlockPos::new(2, 64, -3));

        // Удаляем файл: схема и её размещение выгружаются.
        std::fs::remove_file(state.storage.schema_path("house.litematic").unwrap()).unwrap();
        let removed = state.sync_schemas_from_folder(None, false);
        assert_eq!(removed.removed, vec!["house.litematic".to_string()]);
        assert_eq!(removed.removed_placements, 1);
        assert!(!state.schemas.contains_key("house"));
        assert!(state.placements.is_empty());
        assert_eq!(state.selected_schema, None);
        assert!(removed.changed());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_sync_falls_back_to_remaining_duplicate_schema_file() {
        let dir = temp_dir("auto_sync_duplicate");
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        state.dimension = "minecraft:overworld".into();

        let first = sample_schematic();
        let first_bytes = first.to_litematic().unwrap();
        assert!(state.storage.write_schema_file("house.litematic", &first_bytes));
        let added = state.sync_schemas_from_folder(None, false);
        assert_eq!(added.added, vec!["house.litematic".to_string()]);
        let first_arc = state.schemas.get("house").unwrap().clone();
        assert_eq!(first_arc.metadata.name, "House");

        assert!(state.select_schema("house"));
        let placement_id = state
            .add_placement("house", LocalBlockPos::new(1, 64, 1))
            .unwrap();

        // Второй файл с тем же именем, но другим расширением не вытесняет
        // активный файл и не считается обновлением схемы.
        let mut second = sample_schematic();
        second.metadata.name = "Second".into();
        let second_bytes = second.to_litematic().unwrap();
        assert!(state.storage.write_schema_file("house.schem", &second_bytes));
        let collided = state.sync_schemas_from_folder(None, false);
        assert!(!collided.changed());
        assert!(Arc::ptr_eq(&first_arc, state.schemas.get("house").unwrap()));

        // Удаление активного файла переключает кэш и размещения на оставшийся.
        std::fs::remove_file(state.storage.schema_path("house.litematic").unwrap()).unwrap();
        let switched = state.sync_schemas_from_folder(None, false);
        assert_eq!(switched.updated, vec!["house.schem".to_string()]);
        assert!(switched.removed.is_empty());
        let second_arc = state.schemas.get("house").unwrap().clone();
        assert_eq!(second_arc.metadata.name, "Second");
        assert!(!Arc::ptr_eq(&first_arc, &second_arc));
        assert_eq!(state.selected_schema.as_deref(), Some("house"));
        let placement = state.placement_clone(placement_id).unwrap();
        assert!(Arc::ptr_eq(&placement.schematic, &second_arc));

        // Удаление последнего файла выгружает схему и её размещение.
        std::fs::remove_file(state.storage.schema_path("house.schem").unwrap()).unwrap();
        let removed = state.sync_schemas_from_folder(None, false);
        assert_eq!(removed.removed, vec!["house.schem".to_string()]);
        assert_eq!(removed.removed_placements, 1);
        assert!(!state.schemas.contains_key("house"));
        assert!(state.placements.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_sync_keeps_previous_schema_when_update_is_invalid() {
        let dir = temp_dir("auto_sync_invalid");
        let mut state = ModState::new();
        state.set_storage(dir.clone());
        let bytes = sample_schematic().to_litematic().unwrap();
        assert!(state.storage.write_schema_file("house.litematic", &bytes));
        let added = state.sync_schemas_from_folder(None, false);
        assert_eq!(added.added.len(), 1);
        let original_arc = state.schemas.get("house").unwrap().clone();

        assert!(state.storage.write_schema_file("house.litematic", b"not a schematic"));
        let failed = state.sync_schemas_from_folder(None, false);
        assert!(failed.updated.is_empty());
        assert_eq!(failed.failed.len(), 1);
        assert_eq!(failed.failed[0].0, "house.litematic");
        assert!(state.schemas.contains_key("house"));
        assert!(Arc::ptr_eq(&original_arc, state.schemas.get("house").unwrap()));

        // Ошибка не повторяется каждые 2 секунды до следующего изменения файла.
        let stable = state.sync_schemas_from_folder(None, false);
        assert!(!stable.changed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn layer_mode_encoding_round_trips() {
        let modes = [
            LayerMode::All,
            LayerMode::PlayerLayer,
            LayerMode::Single { layer: 5 },
            LayerMode::Range {
                min_layer: -1,
                max_layer: 3,
            },
            LayerMode::AllAbove { min_layer: 2 },
            LayerMode::AllBelow { max_layer: 7 },
        ];
        for mode in modes {
            assert_eq!(decode_layer_mode(&encode_layer_mode(&mode)), Some(mode));
        }
        assert_eq!(decode_layer_mode("bogus"), None);
    }
}
