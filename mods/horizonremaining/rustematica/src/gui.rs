//! GUI мода: общий layout используется и для отрисовки, и для кликов/прокрутки.

use uuid::Uuid;

use crate::placement::placement::{ComparisonMode, LayerMode, PlacementMode};
use crate::state::{MaterialCache, ModState};
use crate::material_list::MaterialList;

pub const TAB_COUNT: usize = 6;
pub const TAB_LABELS: [&str; TAB_COUNT] = ["Schemas", "Places", "Layers", "Verify", "Mats", "Settings"];
pub const TAB_Y: f32 = 22.0;
pub const TAB_H: f32 = 20.0;
pub const MARGIN: f32 = 12.0;
pub const CONTENT_TOP: f32 = 48.0;
pub const STATUS_H: f32 = 22.0;
pub const ROW_H: f32 = 16.0;
pub const BTN_H: f32 = 18.0;
pub const GAP: f32 = 4.0;
pub const SCROLL_BUTTON_STEP: usize = 3;

const LIST_TOP: f32 = 26.0;
const MATERIALS_TOP: f32 = 38.0;
const LIST_FOOTER: f32 = 16.0;
const PLACEMENT_ROWS: usize = 2;
const PLACEMENT_BTN_H: f32 = 16.0;
pub const WHEEL_STEP: i32 = 2;

const COL_PANEL: u32 = 0xFF0D0D1A;
const COL_TOP: u32 = 0xFF1A1A2E;
const COL_SEP: u32 = 0xFF3A3A4E;
const COL_TEXT: u32 = 0xFFFFFFFF;
const COL_DIM: u32 = 0xFFB8BCD0;
const COL_MUTED: u32 = 0xFF7A7E92;
const COL_SELECTED_ROW: u32 = 0xFF25335C;
const COL_HOVER_ROW: u32 = 0xFF1B2238;
const COL_TAB_ACTIVE: u32 = 0xFF3E4E86;
const COL_TAB: u32 = 0xFF24263C;
const COL_BTN: u32 = 0xFF2C3354;
const COL_BTN_ON: u32 = 0xFF3A64A8;
const COL_BTN_GREEN: u32 = 0xFF2E6A48;
const COL_BTN_RED: u32 = 0xFF7A2E3A;
const COL_BTN_DISABLED: u32 = 0xFF1C1E2E;
const COL_DISABLED_TEXT: u32 = 0xFF666677;
const COL_OK: u32 = 0xFF55DD66;
const COL_BAD: u32 = 0xFFFF6666;
const COL_WARN: u32 = 0xFFFFAA33;
const COL_STATE: u32 = 0xFFFF66FF;
const COL_EXTRA: u32 = 0xFFAAAAAA;

/// Действие GUI, определённое по клику мыши.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuiAction {
    /// Переключить вкладку.
    SwitchTab(usize),
    /// Прокрутить список текущей вкладки вверх.
    ScrollUp,
    /// Прокрутить список текущей вкладки вниз.
    ScrollDown,
    /// Выбрать схему по ключу.
    SelectSchema(String),
    /// Добавить размещение выбранной схемы.
    AddPlacement,
    /// Перечитать каталог схем.
    ReloadSchemas,
    /// Сделать размещение текущим.
    SelectPlacement(Uuid),
    /// Удалить текущее размещение.
    DeletePlacement,
    /// Повернуть текущее размещение против часовой.
    RotateCcw,
    /// Повернуть текущее размещение по часовой.
    RotateCw,
    /// Отразить текущее размещение.
    Mirror,
    /// Перенести текущее размещение к игроку.
    MoveToPlayer,
    /// Показать/скрыть текущее размещение.
    ToggleVisible,
    /// Следующий стиль рендера.
    StyleNext,
    /// Следующий режим сравнения.
    CompareNext,
    /// Проверить текущее размещение.
    RunVerify,
    /// Уменьшить прозрачность текущего размещения.
    OpacityDown,
    /// Увеличить прозрачность текущего размещения.
    OpacityUp,
    /// Установить режим слоёв.
    SetLayerMode(LayerMode),
    /// Слой вниз.
    LayerDown,
    /// Слой вверх.
    LayerUp,
    /// Слой по позиции игрока.
    LayerToPlayer,
    /// Уменьшить верхнюю границу диапазона.
    RangeShrink,
    /// Увеличить верхнюю границу диапазона.
    RangeExpand,
    /// Уменьшить глобальную прозрачность.
    ConfigOpacityDown,
    /// Увеличить глобальную прозрачность.
    ConfigOpacityUp,
    /// Уменьшить throttle Easy Place.
    ThrottleDown,
    /// Увеличить throttle Easy Place.
    ThrottleUp,
    /// Переключить контур региона.
    ToggleOutline,
    /// Переключить окантовку неустановленных блоков.
    ToggleBlockOutline,
    /// Переключить маркер начала координат.
    ToggleOrigin,
    /// Включить/выключить Easy Place.
    ToggleEasyPlace,
    /// Переключить режим перемещения (Free / Crosshair).
    ToggleMoveMode,
    /// Начать/завершить перемещение текущего размещения.
    ToggleMoving,
    /// Сместить текущее размещение по X/Y/Z.
    ShiftOrigin(i32, i32, i32),
    /// Сохранить состояние и конфиг.
    SaveState,
}

#[derive(Clone, Debug, PartialEq)]
enum ElementKind {
    Tab { active: bool },
    Button { enabled: bool, fill: u32 },
    Row { selected: bool },
    Text { color: u32 },
}

#[derive(Clone, Debug)]
struct GuiElement {
    rect: [f32; 4],
    label: String,
    action: Option<GuiAction>,
    kind: ElementKind,
}

fn point_in_rect(x: f32, y: f32, rect: &[f32; 4]) -> bool {
    x >= rect[0] && x <= rect[0] + rect[2] && y >= rect[1] && y <= rect[1] + rect[3]
}

fn max_chars(width: f32) -> usize {
    ((width / 5.5).floor() as usize).max(4)
}

fn fit(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_string();
    }
    if limit <= 2 {
        return text.chars().take(limit).collect();
    }
    let mut out: String = text.chars().take(limit - 2).collect();
    out.push_str("..");
    out
}

fn brighten(color: u32, add: u32) -> u32 {
    let a = color & 0xFF00_0000;
    let r = (((color >> 16) & 0xFF) + add).min(255);
    let g = (((color >> 8) & 0xFF) + add).min(255);
    let b = ((color & 0xFF) + add).min(255);
    a | (r << 16) | (g << 8) | b
}

fn short_uuid(id: &Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

fn sorted_schema_keys(state: &ModState) -> Vec<String> {
    let mut keys: Vec<String> = state.schemas.keys().cloned().collect();
    keys.sort();
    keys
}

fn layer_kind(mode: &LayerMode) -> u8 {
    match mode {
        LayerMode::All => 0,
        LayerMode::Single { .. } => 1,
        LayerMode::Range { .. } => 2,
        LayerMode::AllAbove { .. } => 3,
        LayerMode::AllBelow { .. } => 4,
        LayerMode::PlayerLayer => 5,
    }
}

fn layer_short(mode: &LayerMode) -> String {
    match mode {
        LayerMode::All => "all".into(),
        LayerMode::Single { layer } => format!("s{layer}"),
        LayerMode::Range { min_layer, max_layer } => format!("r{min_layer}-{max_layer}"),
        LayerMode::AllAbove { min_layer } => format!("a{min_layer}"),
        LayerMode::AllBelow { max_layer } => format!("b{max_layer}"),
        LayerMode::PlayerLayer => "player".into(),
    }
}

fn layer_full(mode: &LayerMode) -> String {
    match mode {
        LayerMode::All => "all".into(),
        LayerMode::Single { layer } => format!("single #{}", layer),
        LayerMode::Range { min_layer, max_layer } => {
            format!(
                "range {}..{}",
                (*min_layer).min(*max_layer),
                (*min_layer).max(*max_layer)
            )
        }
        LayerMode::AllAbove { min_layer } => format!("above #{}", min_layer),
        LayerMode::AllBelow { max_layer } => format!("below #{}", max_layer),
        LayerMode::PlayerLayer => "player".into(),
    }
}

fn layer_anchor(mode: &LayerMode) -> i32 {
    match mode {
        LayerMode::Single { layer } => *layer,
        LayerMode::Range { min_layer, .. } => *min_layer,
        LayerMode::AllAbove { min_layer } => *min_layer,
        LayerMode::AllBelow { max_layer } => *max_layer,
        _ => 0,
    }
}

/// Пересчитать кэш материалов, если сменился источник (текущее размещение или выбранная схема).
pub fn ensure_materials_cache(state: &mut ModState) {
    let current = state.current_placement_clone();
    let (key, source_label, list) = if let Some(pl) = current {
        let schema_name = state.schema_key_of(&pl.schematic);
        (
            format!("p:{}", pl.id),
            format!("placement {} ({})", short_uuid(&pl.id), schema_name),
            MaterialList::from_placement(&pl),
        )
    } else if let Some(key) = state.selected_schema.clone() {
        if let Some(schema) = state.schemas.get(&key) {
            (
                format!("s:{}", key),
                format!("schema {}", key),
                MaterialList::from_schematic(schema),
            )
        } else {
            (String::new(), String::new(), MaterialList::new())
        }
    } else {
        (String::new(), String::new(), MaterialList::new())
    };
    if key.is_empty() {
        state.materials_cache = None;
        return;
    }
    let fresh = state
        .materials_cache
        .as_ref()
        .map(|c| c.key == key)
        .unwrap_or(false);
    if !fresh {
        state.materials_cache = Some(MaterialCache {
            key,
            source_label,
            list,
        });
    }
}

fn list_visible_rows(ch: f32, top: f32) -> usize {
    (((ch - top - LIST_FOOTER) / ROW_H).floor() as usize).max(1)
}

/// Максимальное смещение прокрутки для вкладки.
pub fn max_scroll_for_tab(state: &ModState, tab: usize, w: f32, h: f32) -> usize {
    let cw = w - 2.0 * MARGIN;
    let ch = h - CONTENT_TOP - STATUS_H;
    if cw < 80.0 || ch < 40.0 {
        return 0;
    }
    match tab {
        0 => state.schemas.len().saturating_sub(list_visible_rows(ch, LIST_TOP)),
        1 => state.placements.len().saturating_sub(PLACEMENT_ROWS),
        4 => state
            .materials_cache
            .as_ref()
            .map(|c| c.list.unique_count())
            .unwrap_or(0)
            .saturating_sub(list_visible_rows(ch, MATERIALS_TOP)),
        _ => 0,
    }
}

/// Прокрутить список текущей вкладки на `delta` строк (отрицательное — вверх).
pub fn apply_scroll(state: &mut ModState, delta: i32, w: f32, h: f32) {
    let tab = state.current_tab.min(TAB_COUNT - 1);
    let max = max_scroll_for_tab(state, tab, w, h);
    let current = state.ui_scroll[tab].min(max) as i32;
    state.ui_scroll[tab] = (current + delta).clamp(0, max as i32) as usize;
}

struct LayoutBuilder {
    elements: Vec<GuiElement>,
    cx: f32,
    cy: f32,
    cw: f32,
    ch: f32,
    w: f32,
}

impl LayoutBuilder {
    fn new(w: f32, h: f32) -> Option<Self> {
        let cw = w - 2.0 * MARGIN;
        let ch = h - CONTENT_TOP - STATUS_H;
        if cw < 80.0 || ch < 40.0 {
            return None;
        }
        Some(Self {
            elements: Vec::new(),
            cx: MARGIN,
            cy: CONTENT_TOP,
            cw,
            ch,
            w,
        })
    }

    fn text(&mut self, x: f32, y: f32, text: impl Into<String>, color: u32) {
        let width = (self.cx + self.cw - x).max(0.0);
        self.elements.push(GuiElement {
            rect: [x, y, width, 10.0],
            label: text.into(),
            action: None,
            kind: ElementKind::Text { color },
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn button(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: impl Into<String>,
        action: GuiAction,
        enabled: bool,
        fill: u32,
    ) {
        self.elements.push(GuiElement {
            rect: [x, y, w, h],
            label: label.into(),
            action: Some(action),
            kind: ElementKind::Button { enabled, fill },
        });
    }

    fn row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: impl Into<String>,
        action: GuiAction,
        selected: bool,
    ) {
        self.elements.push(GuiElement {
            rect: [x, y, w, h],
            label: label.into(),
            action: Some(action),
            kind: ElementKind::Row { selected },
        });
    }

    fn button_row(&mut self, y: f32, h: f32, buttons: Vec<(String, GuiAction, bool, u32)>) {
        let n = buttons.len();
        if n == 0 {
            return;
        }
        let inner_x = self.cx + 4.0;
        let avail = self.cw - 8.0;
        let bw = (avail - GAP * (n as f32 - 1.0)) / n as f32;
        for (i, (label, action, enabled, fill)) in buttons.into_iter().enumerate() {
            let x = inner_x + i as f32 * (bw + GAP);
            self.button(x, y, bw, h, label, action, enabled, fill);
        }
    }

    fn header_buttons_right(&mut self, buttons: Vec<(f32, String, GuiAction, bool, u32)>) {
        let y = self.cy + 4.0;
        let mut x = self.cx + self.cw - 4.0;
        for (width, label, action, enabled, fill) in buttons {
            x -= width;
            self.button(x, y, width, BTN_H, label, action, enabled, fill);
            x -= GAP;
        }
    }

    fn can_add(&self, state: &ModState) -> bool {
        state
            .selected_schema
            .as_ref()
            .map(|key| state.schemas.contains_key(key))
            .unwrap_or(false)
    }
}

fn build_tab(lb: &mut LayoutBuilder, state: &ModState, tab: usize) {
    let cx = lb.cx;
    let cy = lb.cy;
    let cw = lb.cw;
    let ch = lb.ch;
    let w = lb.w;

    match tab {
        0 => build_schemas_tab(lb, state, cx, cy, cw, w),
        1 => build_placements_tab(lb, state, cx, cy, cw),
        2 => build_layers_tab(lb, state, cx, cy, cw),
        3 => build_verify_tab(lb, state, cx, cy, cw),
        4 => build_materials_tab(lb, state, cx, cy, cw, ch),
        _ => build_settings_tab(lb, state, cx, cy, cw),
    }
}

fn build_schemas_tab(lb: &mut LayoutBuilder, state: &ModState, cx: f32, cy: f32, cw: f32, w: f32) {
    let keys = sorted_schema_keys(state);
    let n = keys.len();
    let list_y = cy + LIST_TOP;
    let footer_y = cy + lb.ch - LIST_FOOTER;
    let visible = list_visible_rows(lb.ch, LIST_TOP);
    let max_scroll = n.saturating_sub(visible);
    let scroll = state.ui_scroll[0].min(max_scroll);
    let can_add = lb.can_add(state);

    lb.text(cx + 8.0, cy + 8.0, "Schemas", COL_TEXT);
    lb.header_buttons_right(vec![
        (
            84.0,
            "Add placement".into(),
            GuiAction::AddPlacement,
            can_add,
            if can_add { COL_BTN_GREEN } else { COL_BTN_DISABLED },
        ),
        (48.0, "Reload".into(), GuiAction::ReloadSchemas, true, COL_BTN),
        (18.0, "v".into(), GuiAction::ScrollDown, n > visible, COL_BTN),
        (18.0, "^".into(), GuiAction::ScrollUp, n > visible, COL_BTN),
    ]);

    if keys.is_empty() {
        lb.text(cx + 10.0, list_y + 4.0, "No schemas loaded.", COL_DIM);
        let dir = state.storage.schemas_dir().display().to_string();
        lb.text(
            cx + 10.0,
            list_y + 22.0,
            fit(&format!("Put .litematic/.schem files into: {}", dir), max_chars(w - 30.0)),
            COL_MUTED,
        );
        lb.text(
            cx + 10.0,
            list_y + 40.0,
            "Files are picked up automatically (~2s); Reload forces refresh.",
            COL_MUTED,
        );
    } else {
        for (di, key) in keys.iter().enumerate().skip(scroll).take(visible) {
            let schema = &state.schemas[key];
            let is_selected = state.selected_schema.as_deref() == Some(key.as_str());
            let (sx, sy, sz) = schema.size().unwrap_or((0, 0, 0));
            let label = format!(
                "{} {} [{}x{}x{}]",
                if is_selected { "★" } else { "•" },
                key,
                sx,
                sy,
                sz
            );
            let ry = list_y + (di - scroll) as f32 * ROW_H;
            lb.row(
                cx + 2.0,
                ry,
                cw - 4.0,
                ROW_H,
                fit(&label, max_chars(cw - 20.0)),
                GuiAction::SelectSchema(key.clone()),
                is_selected,
            );
        }
    }

    let selected = state.selected_schema.as_deref().unwrap_or("none");
    let foot = if n == 0 {
        format!("Selected: {}", selected)
    } else {
        format!(
            "{}-{} of {} | Selected: {} | click row, then Add placement",
            scroll + 1,
            (scroll + visible).min(n),
            n,
            selected
        )
    };
    lb.text(cx + 8.0, footer_y, fit(&foot, max_chars(cw - 16.0)), COL_MUTED);
}

fn build_placements_tab(lb: &mut LayoutBuilder, state: &ModState, cx: f32, cy: f32, cw: f32) {
    let ids = state.placement_ids();
    let n = ids.len();
    let current = state.current_placement;
    let current_pl = state.current_placement_clone();
    let can_add = lb.can_add(state);

    lb.text(cx + 8.0, cy + 8.0, "Placements", COL_TEXT);
    lb.header_buttons_right(vec![
        (
            38.0,
            "Add".into(),
            GuiAction::AddPlacement,
            can_add,
            if can_add { COL_BTN_GREEN } else { COL_BTN_DISABLED },
        ),
        (
            38.0,
            "Del".into(),
            GuiAction::DeletePlacement,
            current.is_some(),
            if current.is_some() { COL_BTN_RED } else { COL_BTN_DISABLED },
        ),
        (18.0, "v".into(), GuiAction::ScrollDown, n > PLACEMENT_ROWS, COL_BTN),
        (18.0, "^".into(), GuiAction::ScrollUp, n > PLACEMENT_ROWS, COL_BTN),
    ]);

    let list_y = cy + 20.0;
    let max_scroll = n.saturating_sub(PLACEMENT_ROWS);
    let scroll = state.ui_scroll[1].min(max_scroll);

    if n == 0 {
        lb.text(cx + 10.0, list_y + 2.0, "No placements yet.", COL_DIM);
        lb.text(
            cx + 10.0,
            list_y + 16.0,
            "Select a schema on Schemas tab, then press Add.",
            COL_MUTED,
        );
    } else {
        for (di, id) in ids.iter().enumerate().skip(scroll).take(PLACEMENT_ROWS) {
            let Some(pl) = state.placement_clone(*id) else {
                continue;
            };
            let is_selected = current == Some(*id);
            let sname = fit(&state.schema_key_of(&pl.schematic), 14);
            let mode_tag = if pl.moving {
                if pl.placement_mode == PlacementMode::Crosshair {
                    " [aim]"
                } else {
                    " [free]"
                }
            } else {
                ""
            };
            let label = format!(
                "{} {} {} R:{} M:{} L:{} C:{}{}{}",
                if is_selected { "★" } else { "•" },
                short_uuid(id),
                sname,
                pl.rotation.degrees(),
                pl.mirror.as_str().to_uppercase(),
                layer_short(&pl.layer_mode),
                pl.comparison_mode.as_str(),
                if pl.visible { "" } else { " [hidden]" },
                mode_tag
            );
            let ry = list_y + (di - scroll) as f32 * ROW_H;
            lb.row(
                cx + 2.0,
                ry,
                cw - 4.0,
                ROW_H,
                fit(&label, max_chars(cw - 20.0)),
                GuiAction::SelectPlacement(*id),
                is_selected,
            );
        }
    }

    let detail_y = list_y + PLACEMENT_ROWS as f32 * ROW_H + 4.0;
    if let Some(pl) = current_pl {
        let dim = pl.dimension.strip_prefix("minecraft:").unwrap_or(&pl.dimension);
        lb.text(
            cx + 8.0,
            detail_y,
            fit(
                &format!("Origin: {}, {}, {} | Dim: {}", pl.origin.x, pl.origin.y, pl.origin.z, dim),
                max_chars(cw - 16.0),
            ),
            COL_DIM,
        );
        lb.text(
            cx + 8.0,
            detail_y + 12.0,
            fit(
                &format!(
                    "Layer: {} | Opacity: {} | Style: {} | Compare: {}",
                    layer_full(&pl.layer_mode),
                    pl.opacity,
                    pl.render_style.as_str(),
                    pl.comparison_mode.as_str()
                ),
                max_chars(cw - 16.0),
            ),
            COL_DIM,
        );
        lb.button_row(
            detail_y + 22.0,
            PLACEMENT_BTN_H,
            vec![
                ("Rot CCW".into(), GuiAction::RotateCcw, true, COL_BTN),
                ("Rot CW".into(), GuiAction::RotateCw, true, COL_BTN),
                ("Mirror".into(), GuiAction::Mirror, true, COL_BTN),
                ("To player".into(), GuiAction::MoveToPlayer, true, COL_BTN),
            ],
        );
        lb.button_row(
            detail_y + 40.0,
            PLACEMENT_BTN_H,
            vec![
                (
                    if pl.visible { "Hide" } else { "Show" }.into(),
                    GuiAction::ToggleVisible,
                    true,
                    if pl.visible { COL_BTN } else { COL_BTN_ON },
                ),
                (
                    format!("Style: {}", pl.render_style.as_str()),
                    GuiAction::StyleNext,
                    true,
                    COL_BTN,
                ),
                (
                    format!("Cmp: {}", pl.comparison_mode.as_str()),
                    GuiAction::CompareNext,
                    true,
                    if pl.comparison_mode == ComparisonMode::Off { COL_BTN } else { COL_BTN_ON },
                ),
                ("Verify".into(), GuiAction::RunVerify, true, COL_BTN_GREEN),
            ],
        );
        lb.button_row(
            detail_y + 58.0,
            PLACEMENT_BTN_H,
            vec![
                ("Layer -".into(), GuiAction::LayerDown, true, COL_BTN),
                ("Layer +".into(), GuiAction::LayerUp, true, COL_BTN),
                ("Opacity -".into(), GuiAction::OpacityDown, true, COL_BTN),
                ("Opacity +".into(), GuiAction::OpacityUp, true, COL_BTN),
            ],
        );
        let crosshair = pl.placement_mode == PlacementMode::Crosshair;
        lb.button_row(
            detail_y + 76.0,
            PLACEMENT_BTN_H,
            vec![
                (
                    if crosshair { "Mode: Crosshair" } else { "Mode: Free" }.into(),
                    GuiAction::ToggleMoveMode,
                    true,
                    if crosshair { COL_BTN_ON } else { COL_BTN },
                ),
                (
                    if pl.moving { "Move: ON" } else { "Move: OFF" }.into(),
                    GuiAction::ToggleMoving,
                    true,
                    if pl.moving { COL_BTN_GREEN } else { COL_BTN },
                ),
                ("X -".into(), GuiAction::ShiftOrigin(-1, 0, 0), true, COL_BTN),
                ("X +".into(), GuiAction::ShiftOrigin(1, 0, 0), true, COL_BTN),
            ],
        );
        lb.button_row(
            detail_y + 94.0,
            PLACEMENT_BTN_H,
            vec![
                ("Y -".into(), GuiAction::ShiftOrigin(0, -1, 0), true, COL_BTN),
                ("Y +".into(), GuiAction::ShiftOrigin(0, 1, 0), true, COL_BTN),
                ("Z -".into(), GuiAction::ShiftOrigin(0, 0, -1), true, COL_BTN),
                ("Z +".into(), GuiAction::ShiftOrigin(0, 0, 1), true, COL_BTN),
            ],
        );
    } else {
        lb.text(
            cx + 10.0,
            detail_y + 10.0,
            "Select a placement above, or press Add (select a schema first).",
            COL_MUTED,
        );
    }
}

fn build_layers_tab(lb: &mut LayoutBuilder, state: &ModState, cx: f32, cy: f32, cw: f32) {
    lb.text(cx + 8.0, cy + 8.0, "Layers", COL_TEXT);
    let Some(pl) = state.current_placement_clone() else {
        lb.text(cx + 10.0, cy + 30.0, "No active placement. Select or add one on Places tab.", COL_MUTED);
        return;
    };
    let (min_y, max_y) = pl.schematic.bounds().map(|b| (b.1, b.4)).unwrap_or((0, 0));
    let max_layer = (max_y - min_y).max(0);
    let anchor = layer_anchor(&pl.layer_mode).clamp(0, max_layer);

    lb.text(
        cx + 8.0,
        cy + 30.0,
        fit(
            &format!(
                "Local layers: 0..{} | World Y: {}..{} | Current: {}",
                max_layer,
                pl.origin.y + min_y,
                pl.origin.y + max_y,
                layer_full(&pl.layer_mode)
            ),
            max_chars(cw - 16.0),
        ),
        COL_DIM,
    );
    lb.text(
        cx + 8.0,
        cy + 45.0,
        "Mode below; Q = layer up, Z = layer down, range +/- edits upper bound.",
        COL_MUTED,
    );

    let mode_candidates: [(&str, LayerMode); 6] = [
        ("All", LayerMode::All),
        ("Single", LayerMode::Single { layer: anchor }),
        (
            "Range",
            LayerMode::Range {
                min_layer: anchor,
                max_layer: (anchor + 2).min(max_layer),
            },
        ),
        ("Above", LayerMode::AllAbove { min_layer: anchor }),
        ("Below", LayerMode::AllBelow { max_layer: anchor }),
        ("Player", LayerMode::PlayerLayer),
    ];
    let active_kind = layer_kind(&pl.layer_mode);
    lb.button_row(
        cy + 64.0,
        BTN_H,
        mode_candidates
            .into_iter()
            .map(|(label, mode)| {
                let active = layer_kind(&mode) == active_kind;
                (
                    label.to_string(),
                    GuiAction::SetLayerMode(mode),
                    true,
                    if active { COL_BTN_ON } else { COL_BTN },
                )
            })
            .collect(),
    );
    lb.button_row(
        cy + 88.0,
        BTN_H,
        vec![
            ("Layer -".into(), GuiAction::LayerDown, true, COL_BTN),
            ("Layer +".into(), GuiAction::LayerUp, true, COL_BTN),
            ("From player".into(), GuiAction::LayerToPlayer, true, COL_BTN),
            ("Range -".into(), GuiAction::RangeShrink, true, COL_BTN),
            ("Range +".into(), GuiAction::RangeExpand, true, COL_BTN),
        ],
    );
    if let Some((min_x, _min_y, min_z, max_x, _max_y, max_z)) = pl.world_bounds() {
        lb.text(
            cx + 8.0,
            cy + 114.0,
            fit(
                &format!(
                    "World bounds: X {}..{} Z {}..{} | Origin: {}, {}, {}",
                    min_x, max_x, min_z, max_z, pl.origin.x, pl.origin.y, pl.origin.z
                ),
                max_chars(cw - 16.0),
            ),
            COL_DIM,
        );
    }
    lb.text(
        cx + 8.0,
        cy + 132.0,
        "Range +/- edits the upper bound; from Single creates a 3-layer range.",
        COL_MUTED,
    );
    lb.text(
        cx + 8.0,
        cy + 146.0,
        "Player mode shows the layer at your feet while walking.",
        COL_MUTED,
    );
}

fn build_verify_tab(lb: &mut LayoutBuilder, state: &ModState, cx: f32, cy: f32, cw: f32) {
    lb.text(cx + 8.0, cy + 8.0, "Verify", COL_TEXT);
    let Some(pl) = state.current_placement_clone() else {
        lb.text(cx + 10.0, cy + 30.0, "No active placement. Select one on the Places tab.", COL_MUTED);
        return;
    };
    let cmp_fill = if pl.comparison_mode == ComparisonMode::Off {
        COL_BTN
    } else {
        COL_BTN_ON
    };
    lb.header_buttons_right(vec![
        (76.0, "Run verify".into(), GuiAction::RunVerify, true, COL_BTN_GREEN),
        (
            82.0,
            format!("Cmp: {}", pl.comparison_mode.as_str()),
            GuiAction::CompareNext,
            true,
            cmp_fill,
        ),
    ]);
    lb.text(
        cx + 8.0,
        cy + 30.0,
        fit(
            &format!(
                "Placement {} | Compare mode: {} | Dim: {}",
                short_uuid(&pl.id),
                pl.comparison_mode.as_str(),
                pl.dimension
            ),
            max_chars(cw - 16.0),
        ),
        COL_DIM,
    );

    if let Some(cache) = state.comparisons.get(&pl.id) {
        let r = &cache.report;
        lb.text(
            cx + 8.0,
            cy + 46.0,
            fit(
                &format!(
                    "Status: {} | {:.0}% | Checked: {} | Chunks: {}",
                    r.primary_status(),
                    r.completion_percent(),
                    r.total_checked,
                    r.chunk_results.len()
                ),
                max_chars(cw - 16.0),
            ),
            COL_TEXT,
        );
        let lx = cx + 12.0;
        let rx = cx + cw * 0.5;
        lb.text(lx, cy + 64.0, format!("Matches: {}", r.matches), COL_OK);
        lb.text(lx, cy + 80.0, format!("Missing: {}", r.missing), COL_BAD);
        lb.text(lx, cy + 96.0, format!("Wrong block: {}", r.wrong_blocks), COL_WARN);
        lb.text(rx, cy + 64.0, format!("Wrong state: {}", r.wrong_states), COL_STATE);
        lb.text(rx, cy + 80.0, format!("Extra: {}", r.extras), COL_EXTRA);
        let dim = cache.dimension.strip_prefix("minecraft:").unwrap_or(&cache.dimension);
        lb.text(
            rx,
            cy + 96.0,
            fit(&format!("Scanned dim: {}", dim), max_chars(cx + cw - rx - 8.0)),
            COL_DIM,
        );
        lb.text(
            cx + 8.0,
            cy + 118.0,
            fit(
                "Ghosts use cached scan: red=missing, orange=wrong block, magenta=state.",
                max_chars(cw - 16.0),
            ),
            COL_MUTED,
        );
        lb.text(
            cx + 8.0,
            cy + 134.0,
            fit(
                "Gray = extra block. Auto refresh ~2s while Compare is On/Highlight.",
                max_chars(cw - 16.0),
            ),
            COL_MUTED,
        );
        lb.text(
            cx + 8.0,
            cy + 150.0,
            fit("Hotkey C runs verify on the current placement.", max_chars(cw - 16.0)),
            COL_MUTED,
        );
    } else {
        lb.text(
            cx + 8.0,
            cy + 50.0,
            "No verification data yet. Press Run verify or hotkey C.",
            COL_DIM,
        );
        lb.text(
            cx + 8.0,
            cy + 68.0,
            "Compare: Off = normal ghosts, On = colors, Highlight = only missing/wrong.",
            COL_MUTED,
        );
    }
}

fn build_materials_tab(
    lb: &mut LayoutBuilder,
    state: &ModState,
    cx: f32,
    cy: f32,
    cw: f32,
    ch: f32,
) {
    lb.text(cx + 8.0, cy + 8.0, "Materials", COL_TEXT);
    let cache = state.materials_cache.as_ref();
    let n = cache.map(|c| c.list.unique_count()).unwrap_or(0);
    let list_y = cy + MATERIALS_TOP;
    let footer_y = cy + ch - LIST_FOOTER;
    let visible = list_visible_rows(ch, MATERIALS_TOP);
    let max_scroll = n.saturating_sub(visible);
    let scroll = state.ui_scroll[4].min(max_scroll);

    lb.header_buttons_right(vec![
        (38.0, "Down".into(), GuiAction::ScrollDown, n > visible, COL_BTN),
        (26.0, "Up".into(), GuiAction::ScrollUp, n > visible, COL_BTN),
    ]);

    let Some(c) = cache else {
        lb.text(
            cx + 10.0,
            cy + 34.0,
            "Select a placement or schema to see the material list.",
            COL_MUTED,
        );
        return;
    };

    let info = format!(
        "Source: {} | {} blocks, {} types",
        c.source_label,
        c.list.total_blocks(),
        c.list.unique_count()
    );
    lb.text(cx + 8.0, cy + 24.0, fit(&info, max_chars(cw - 16.0)), COL_DIM);

    if n == 0 {
        lb.text(cx + 10.0, list_y + 4.0, "No materials (empty schematic).", COL_MUTED);
    } else {
        for (di, entry) in c.list.iter().enumerate().skip(scroll).take(visible) {
            let label = format!("{}. {}  x{}", di + 1, entry.block_id, entry.total);
            let ry = list_y + (di - scroll) as f32 * ROW_H;
            lb.text(
                cx + 10.0,
                ry + 3.0,
                fit(&label, max_chars(cw - 20.0)),
                if entry.total > 0 { COL_TEXT } else { COL_MUTED },
            );
        }
    }

    let foot = if n == 0 {
        "No entries".to_string()
    } else {
        format!(
            "{}-{} of {} | wheel or Up/Down to scroll",
            scroll + 1,
            (scroll + visible).min(n),
            n
        )
    };
    lb.text(cx + 8.0, footer_y, fit(&foot, max_chars(cw - 16.0)), COL_MUTED);
}

fn build_settings_tab(lb: &mut LayoutBuilder, state: &ModState, cx: f32, cy: f32, cw: f32) {
    lb.text(cx + 8.0, cy + 8.0, "Settings", COL_TEXT);
    let c = state.config.get();
    let ep = if state.easy_place.active { "ON" } else { "OFF" };
    lb.text(
        cx + 8.0,
        cy + 30.0,
        fit(
            &format!(
                "Ghost opacity: {} | Easy Place throttle: {} ticks | Easy Place: {}",
                c.ghost_opacity, c.easy_place_throttle, ep
            ),
            max_chars(cw - 16.0),
        ),
        COL_DIM,
    );
    lb.button_row(
        cy + 48.0,
        BTN_H,
        vec![
            ("Opacity -".into(), GuiAction::ConfigOpacityDown, true, COL_BTN),
            ("Opacity +".into(), GuiAction::ConfigOpacityUp, true, COL_BTN),
            (
                "Throttle -".into(),
                GuiAction::ThrottleDown,
                c.easy_place_throttle > 1,
                if c.easy_place_throttle > 1 { COL_BTN } else { COL_BTN_DISABLED },
            ),
            (
                "Throttle +".into(),
                GuiAction::ThrottleUp,
                c.easy_place_throttle < 40,
                if c.easy_place_throttle < 40 { COL_BTN } else { COL_BTN_DISABLED },
            ),
            (
                "Easy Place".into(),
                GuiAction::ToggleEasyPlace,
                true,
                if state.easy_place.active { COL_BTN_ON } else { COL_BTN },
            ),
        ],
    );
    lb.button_row(
        cy + 70.0,
        BTN_H,
        vec![
            (
                format!("Outline: {}", if c.show_region_outline { "ON" } else { "OFF" }),
                GuiAction::ToggleOutline,
                true,
                if c.show_region_outline { COL_BTN_ON } else { COL_BTN },
            ),
            (
                format!("Blocks: {}", if c.show_block_outline { "ON" } else { "OFF" }),
                GuiAction::ToggleBlockOutline,
                true,
                if c.show_block_outline { COL_BTN_ON } else { COL_BTN },
            ),
            (
                format!("Origin: {}", if c.show_origin_marker { "ON" } else { "OFF" }),
                GuiAction::ToggleOrigin,
                true,
                if c.show_origin_marker { COL_BTN_ON } else { COL_BTN },
            ),
            ("Save state".into(), GuiAction::SaveState, true, COL_BTN_GREEN),
            ("Reload schemas".into(), GuiAction::ReloadSchemas, true, COL_BTN),
        ],
    );
    let storage = state.storage.base_dir.display().to_string();
    lb.text(
        cx + 8.0,
        cy + 96.0,
        fit(&format!("Storage: {}", storage), max_chars(cw - 16.0)),
        COL_DIM,
    );
    lb.text(
        cx + 8.0,
        cy + 111.0,
        fit(
            &format!(
                "Schemas: {} | Placements: {} | In world: {} | Dimension: {}",
                state.schemas.len(),
                state.placements.len(),
                state.in_world,
                state.dimension.strip_prefix("minecraft:").unwrap_or(&state.dimension)
            ),
            max_chars(cw - 16.0),
        ),
        COL_DIM,
    );
    lb.text(
        cx + 8.0,
        cy + 129.0,
        "Keys: Options > Controls > Rustematica (rebindable in game)",
        COL_MUTED,
    );
    lb.text(
        cx + 8.0,
        cy + 143.0,
        "Defaults: O N R M ]/[ K C G/H | Shift+R = rotate CCW",
        COL_MUTED,
    );
    lb.text(
        cx + 8.0,
        cy + 157.0,
        "Auto-refresh: schemas folder every ~2s (Reload forces immediate).",
        COL_MUTED,
    );
}

fn build_layout(state: &ModState, w: f32, h: f32) -> Vec<GuiElement> {
    let mut elements = Vec::new();
    if w < 120.0 || h < 80.0 {
        return elements;
    }
    let active_tab = state.current_tab.min(TAB_COUNT - 1);
    let gap = 2.0;
    let tab_w = ((w - 2.0 * MARGIN - gap * (TAB_COUNT as f32 - 1.0)) / TAB_COUNT as f32).max(16.0);
    for i in 0..TAB_COUNT {
        let x = MARGIN + i as f32 * (tab_w + gap);
        elements.push(GuiElement {
            rect: [x, TAB_Y, tab_w, TAB_H],
            label: TAB_LABELS[i].to_string(),
            action: Some(GuiAction::SwitchTab(i)),
            kind: ElementKind::Tab { active: i == active_tab },
        });
    }
    if let Some(mut lb) = LayoutBuilder::new(w, h) {
        build_tab(&mut lb, state, active_tab);
        elements.extend(lb.elements);
    }
    elements
}

/// Определить, на какой элемент GUI нажат клик в точке `mouse` для экрана `w`×`h`.
pub fn hit_test_gui(state: &ModState, mouse: [f32; 2], w: f32, h: f32) -> Option<GuiAction> {
    for element in build_layout(state, w, h) {
        let Some(action) = element.action else {
            continue;
        };
        let enabled = match element.kind {
            ElementKind::Button { enabled, .. } => enabled,
            _ => true,
        };
        if !enabled {
            continue;
        }
        if point_in_rect(mouse[0], mouse[1], &element.rect) {
            return Some(action);
        }
    }
    None
}

/// Отрисовать GUI мода в логических координатах `w`×`h`.
pub fn render_gui(
    draw: &mut dyn mod_api::DrawContext,
    state: &ModState,
    w: f32,
    h: f32,
    mouse: [f32; 2],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    draw.fill([0.0, 0.0, w, h], COL_TOP);
    draw.text("Rustematica", [MARGIN, 8.0], COL_TEXT, false);
    draw.fill([0.0, 44.0, w, 1.0], COL_SEP);

    let elements = build_layout(state, w, h);
    let panel_h = (h - CONTENT_TOP - STATUS_H).max(0.0);
    if panel_h > 0.0 {
        draw.fill([MARGIN, CONTENT_TOP, w - 2.0 * MARGIN, panel_h], COL_PANEL);
    }

    for el in &elements {
        let hovered = el.action.is_some() && point_in_rect(mouse[0], mouse[1], &el.rect);
        match &el.kind {
            ElementKind::Tab { active } => {
                let base = if *active { COL_TAB_ACTIVE } else { COL_TAB };
                let fill = if hovered && !*active { brighten(base, 18) } else { base };
                draw.fill(el.rect, fill);
                let text = fit(&el.label, max_chars(el.rect[2] - 6.0));
                let text_w = text.chars().count() as f32 * 5.5;
                let tx = el.rect[0] + ((el.rect[2] - text_w).max(0.0)) * 0.5;
                draw.text(
                    &text,
                    [tx, el.rect[1] + 6.0],
                    if *active { COL_TEXT } else { COL_DIM },
                    false,
                );
            }
            ElementKind::Button { enabled, fill } => {
                let base = if *enabled { *fill } else { COL_BTN_DISABLED };
                let color = if hovered && *enabled { brighten(base, 22) } else { base };
                draw.fill(el.rect, color);
                let text = fit(&el.label, max_chars(el.rect[2] - 8.0));
                let text_color = if *enabled { COL_TEXT } else { COL_DISABLED_TEXT };
                let ty = el.rect[1] + ((el.rect[3] - 8.0) * 0.5).max(1.0);
                draw.text(&text, [el.rect[0] + 4.0, ty], text_color, false);
            }
            ElementKind::Row { selected } => {
                if *selected {
                    draw.fill(el.rect, COL_SELECTED_ROW);
                } else if hovered {
                    draw.fill(el.rect, COL_HOVER_ROW);
                }
                let text = fit(&el.label, max_chars(el.rect[2] - 8.0));
                draw.text(
                    &text,
                    [el.rect[0] + 4.0, el.rect[1] + 4.0],
                    if *selected { COL_TEXT } else { COL_DIM },
                    false,
                );
            }
            ElementKind::Text { color } => {
                draw.text(&el.label, [el.rect[0], el.rect[1]], *color, false);
            }
        }
    }

    let status_y = h - STATUS_H;
    draw.fill([0.0, status_y, w, STATUS_H], COL_TOP);
    draw.fill([0.0, status_y, w, 1.0], COL_SEP);
    let default_msg = format!(
        "P: {} | Curr: {} | World: {} | click items, wheel scrolls",
        state.placements.len(),
        state
            .current_placement
            .map(|id| short_uuid(&id))
            .unwrap_or_else(|| "none".into()),
        if state.in_world { "yes" } else { "no" }
    );
    let (msg, color) = match &state.status_message {
        Some(m) => (m.clone(), 0xFFE8E8F0),
        None => (default_msg, COL_MUTED),
    };
    let text = fit(&msg, max_chars(w - 2.0 * MARGIN));
    draw.text(&text, [MARGIN, status_y + 6.0], color, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic::litematic::Schematic;
    use crate::schematic::palette::{Palette, PaletteEntry};
    use crate::schematic::region::RegionInfo;
    use crate::schematic::transform::LocalBlockPos;
    use std::path::PathBuf;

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

    fn state_with_two_schemas() -> (ModState, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rustematica_gui_{}_{}",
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
        state.load_schematic(&bytes, "alpha.litematic").unwrap();
        state.load_schematic(&bytes, "beta.litematic").unwrap();
        let _id = state
            .add_placement("alpha", LocalBlockPos::new(1, 64, 2))
            .unwrap();
        state.in_world = true;
        (state, dir)
    }

    fn element_enabled(el: &GuiElement) -> bool {
        match el.kind {
            ElementKind::Button { enabled, .. } => enabled,
            _ => true,
        }
    }

    fn center_of_layout(state: &ModState, action: &GuiAction, w: f32, h: f32) -> [f32; 2] {
        let el = build_layout(state, w, h)
            .into_iter()
            .find(|el| el.action.as_ref() == Some(action) && element_enabled(el))
            .expect("layout element for action");
        [
            el.rect[0] + el.rect[2] * 0.5,
            el.rect[1] + el.rect[3] * 0.5,
        ]
    }

    #[test]
    fn six_tabs_fit_and_are_hit_testable() {
        let (mut state, dir) = state_with_two_schemas();
        let w = 426.0;
        let h = 240.0;
        let layout = build_layout(&state, w, h);
        let tabs: Vec<_> = layout
            .iter()
            .filter(|e| matches!(e.kind, ElementKind::Tab { .. }))
            .collect();
        assert_eq!(tabs.len(), 6);
        for (i, tab) in tabs.iter().enumerate() {
            assert!(tab.rect[0] >= 0.0);
            assert!(tab.rect[0] + tab.rect[2] <= w);
            assert!(tab.rect[2] >= 50.0, "tab {i} too narrow: {}", tab.rect[2]);
            if i > 0 {
                assert!(tabs[i - 1].rect[0] + tabs[i - 1].rect[2] <= tab.rect[0]);
            }
            let c = [
                tab.rect[0] + tab.rect[2] * 0.5,
                tab.rect[1] + tab.rect[3] * 0.5,
            ];
            assert_eq!(hit_test_gui(&state, c, w, h), Some(GuiAction::SwitchTab(i)));
        }
        // Выбор схемы и размещения кликом по строкам.
        state.current_tab = 0;
        assert_eq!(
            hit_test_gui(
                &state,
                center_of_layout(&state, &GuiAction::SelectSchema("alpha".into()), w, h),
                w,
                h
            ),
            Some(GuiAction::SelectSchema("alpha".into()))
        );
        state.current_tab = 1;
        let pid = state.placement_ids()[0];
        assert_eq!(
            hit_test_gui(
                &state,
                center_of_layout(&state, &GuiAction::SelectPlacement(pid), w, h),
                w,
                h
            ),
            Some(GuiAction::SelectPlacement(pid))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_enabled_actions_on_every_tab_are_clickable() {
        let (mut state, dir) = state_with_two_schemas();
        let w = 426.0;
        let h = 240.0;
        state.select_schema("alpha");
        ensure_materials_cache(&mut state);
        for tab in 0..TAB_COUNT {
            state.current_tab = tab;
            let actions: Vec<GuiAction> = build_layout(&state, w, h)
                .into_iter()
                .filter(|e| e.action.is_some() && element_enabled(e))
                .filter_map(|e| e.action)
                .collect();
            assert!(!actions.is_empty(), "tab {tab} should have clickable actions");
            for action in actions {
                let c = center_of_layout(&state, &action, w, h);
                assert_eq!(
                    hit_test_gui(&state, c, w, h),
                    Some(action.clone()),
                    "tab {tab}, action {action:?}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scroll_moves_schema_window() {
        let (mut state, dir) = state_with_two_schemas();
        let w = 426.0;
        let h = 120.0;
        state.current_tab = 0;
        let max = max_scroll_for_tab(&state, 0, w, h);
        assert_eq!(max, 1);
        let alpha = GuiAction::SelectSchema("alpha".into());
        let beta = GuiAction::SelectSchema("beta".into());
        assert_eq!(
            hit_test_gui(&state, center_of_layout(&state, &alpha, w, h), w, h),
            Some(alpha.clone())
        );
        apply_scroll(&mut state, 1, w, h);
        assert_eq!(state.ui_scroll[0], 1);
        let layout = build_layout(&state, w, h);
        assert!(layout.iter().all(|e| e.action.as_ref() != Some(&alpha)));
        assert!(layout.iter().any(|e| e.action.as_ref() == Some(&beta)));
        apply_scroll(&mut state, 5, w, h);
        assert_eq!(state.ui_scroll[0], 1);
        apply_scroll(&mut state, -5, w, h);
        assert_eq!(state.ui_scroll[0], 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn narrow_window_keeps_tabs_but_skips_content() {
        let (state, dir) = state_with_two_schemas();
        let layout = build_layout(&state, 200.0, 100.0);
        assert_eq!(
            layout
                .iter()
                .filter(|e| matches!(e.kind, ElementKind::Tab { .. }))
                .count(),
            6
        );
        assert!(layout.iter().all(|e| !matches!(e.kind, ElementKind::Button { .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn materials_cache_tracks_source() {
        let (mut state, dir) = state_with_two_schemas();
        ensure_materials_cache(&mut state);
        let cache = state.materials_cache.clone().unwrap();
        assert!(cache.key.starts_with("p:"));
        assert_eq!(cache.list.total_blocks(), 1);
        state.current_placement = None;
        state.select_schema("beta");
        ensure_materials_cache(&mut state);
        let cache = state.materials_cache.clone().unwrap();
        assert_eq!(cache.key, "s:beta");
        assert_eq!(cache.list.total_blocks(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
