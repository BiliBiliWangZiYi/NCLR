//! The filter pipe: an item pipe with a gate. A stack riding the run may leave the pipe
//! through a face only when that face's own gate lets it: every face carries its own mode
//! (apply its list, pass everything, or pass nothing), its own list kind (whitelist or
//! blacklist) and its own registered samples. Entry is never judged — a stack is judged
//! only at the face it would leave by, by that face's settings alone.
//!
//! The gate is set in the pipe's own window — right-click the pipe. A column of coloured
//! tabs down the window's left edge selects the face (the same colour marks that face of
//! the pipe itself); the header's two buttons cycle the selected face's mode and swap its
//! list kind, beside a readout of the face's current settings; and the face's thirty
//! sample slots sit in a 3x10 grid below. The sample slots are ghost slots — clicking one
//! with an item on the cursor registers that item as the sample and consumes nothing, and
//! clicking it empty (or right-clicking it) clears the sample. Settings save the moment
//! they change. Items only; fluids have no filter pipe.
//!
//! How the state is kept: everything lives in the block entity's saved data — the modes
//! under `filter_faces`, the list kinds under `filter_lists`, the samples as the flat
//! positional `filter_samples` string list (face-major, thirty per face), and the window's
//! selected face under `filter_selected` — so a configured pipe survives save/load exactly
//! as it was. The window's thirty sample displays are the block entity's own slots
//! refilled from the selected face's samples whenever the tab changes; the samples
//! themselves are data, never stacks. Routing reads the gate through [`FilterState`]: the
//! ticker's filtered routing (`item_pipe::tick_filtered`) asks it about exit faces only.
use crate::common::{face_index, FILTER_PIPE, NAMESPACE};
use crate::item_pipe::{tick_filtered, Around, PipeState};
use pluto_lib::{
    BlockEntityTick, BlockEntityType, BlockEntityTypeRegistry, Direction, GhostSlot, Identifier, ItemSlot, MenuButton,
    Nbt, NbtCompound, NbtCompoundExt, ScreenCanvas, ScreenClick, ScreenDraw, ScreenHandlerRegistry, ScreenHandlerType,
    ScreenLayout, SidedAccess, SlotRule, TransferMode,
};

/// The block entity's first sample display slot; the six before it are the per-face inbox
/// slots of every item pipe.
pub const FILTER_FIRST: usize = 6;
/// How many samples each face registers (a 3x10 grid in the window).
pub const FILTER_SLOTS: usize = 30;
/// The block entity's slot count: 6 inbox + 30 sample displays, matching the menu below.
pub const SLOT_COUNT: usize = 36;
/// The menu the game opens for the filter pipe: a vanilla 36-slot container window.
const MENU: &str = "minecraft:generic_9x4";
/// The window's button id for the selected face's mode cycle (the face tabs are 0..6).
const MODE_BUTTON: i32 = 6;
/// The window's button id for the selected face's whitelist/blacklist toggle.
const LIST_BUTTON: i32 = 7;
/// The menu data slot the window reads the selected face from; 0..6 hold the face modes
/// and 6..12 the face list kinds, mirrored by the ticker.
const SELECTED_DATA: usize = 12;

/// What one face of the filter pipe does with a stack that would leave through it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceMode {
    /// The face's filter list decides (its whitelist/blacklist below).
    Filter,
    /// Everything leaves, listed or not.
    Open,
    /// Nothing leaves.
    Closed,
}

impl FaceMode {
    fn code(self) -> i32 {
        match self {
            FaceMode::Filter => 0,
            FaceMode::Open => 1,
            FaceMode::Closed => 2,
        }
    }

    fn from_code(code: i32) -> Self {
        match code {
            1 => FaceMode::Open,
            2 => FaceMode::Closed,
            _ => FaceMode::Filter,
        }
    }

    /// The next mode a press of the mode button cycles to.
    fn next(self) -> Self {
        match self {
            FaceMode::Filter => FaceMode::Open,
            FaceMode::Open => FaceMode::Closed,
            FaceMode::Closed => FaceMode::Filter,
        }
    }
}

/// Whether a face's filter list names what may pass or what may not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListMode {
    /// Only listed items pass a filtering face.
    Whitelist,
    /// Listed items are refused at a filtering face; everything else passes.
    Blacklist,
}

/// One face's gate: its mode, its list kind and its own registered samples.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceFilter {
    pub mode: FaceMode,
    pub list: ListMode,
    pub samples: Vec<Identifier>,
}

impl Default for FaceFilter {
    fn default() -> Self {
        FaceFilter { mode: FaceMode::Filter, list: ListMode::Whitelist, samples: Vec::new() }
    }
}

/// The filter pipe's gate: the six faces' own filters. Everything lives in the block
/// entity's saved data — the modes under `filter_faces` / the list kinds under
/// `filter_lists`, the samples as the flat positional `filter_samples` string list the
/// ghost callbacks maintain (face-major, [`FILTER_SLOTS`] entries per face) — so a state
/// is assembled wherever the data is at hand (a tick, a transfer rule, a menu button).
#[derive(Clone, Debug, PartialEq)]
pub struct FilterState {
    pub faces: [FaceFilter; 6],
}

impl Default for FilterState {
    fn default() -> Self {
        FilterState { faces: std::array::from_fn(|_| FaceFilter::default()) }
    }
}

/// The saved sample ids of one face, one per window slot (an empty string is an empty
/// slot): the face's slice of the flat positional `filter_samples` list.
fn sample_slots(data: &NbtCompound, face: usize) -> Vec<String> {
    let mut ids = vec![String::new(); FILTER_SLOTS];
    if let Some(Nbt::List(list)) = data.get("filter_samples") {
        for (slot, entry) in ids.iter_mut().zip(list.iter().skip(face * FILTER_SLOTS)) {
            if let Nbt::String(id) = entry {
                *slot = id.clone();
            }
        }
    }
    ids
}

/// Writes one face's sample ids back into the flat `filter_samples` list, keeping the
/// other faces' slices as they are.
fn save_sample_slots(data: &mut NbtCompound, face: usize, ids: &[String]) {
    let mut all: Vec<String> = (0..6).flat_map(|other| sample_slots(data, other)).collect();
    for (slot, id) in ids.iter().enumerate() {
        all[face * FILTER_SLOTS + slot] = id.clone();
    }
    data.insert("filter_samples".to_owned(), Nbt::List(all.into_iter().map(Nbt::String).collect()));
}

/// The face the window currently shows, from the saved data (the first face until a tab
/// is pressed).
fn selected_face(data: &NbtCompound) -> usize {
    (data.get_int("filter_selected", 0) as usize).min(5)
}

impl FilterState {
    /// The gate as the saved data currently says it is.
    pub fn load(data: &NbtCompound) -> Self {
        let mut state = FilterState::load_modes(data);
        for face in 0..6 {
            state.faces[face].samples =
                sample_slots(data, face).into_iter().filter_map(|id| Identifier::parse(&id).ok()).collect();
        }
        state
    }

    /// Only the modes and list kinds, for the places that judge or change them without
    /// the slots at hand.
    pub fn load_modes(data: &NbtCompound) -> Self {
        let mut state = FilterState::default();
        if let Some(Nbt::IntArray(codes)) = data.get("filter_faces") {
            for (face, code) in state.faces.iter_mut().zip(codes.iter()) {
                face.mode = FaceMode::from_code(*code);
            }
        }
        if let Some(Nbt::IntArray(codes)) = data.get("filter_lists") {
            for (face, code) in state.faces.iter_mut().zip(codes.iter()) {
                if *code != 0 {
                    face.list = ListMode::Blacklist;
                }
            }
        }
        state
    }

    /// Writes the modes and list kinds back to the saved data (the samples have their
    /// own key, below).
    pub fn save_modes(&self, data: &mut NbtCompound) {
        let codes = self.faces.iter().map(|face| face.mode.code()).collect();
        data.insert("filter_faces".to_owned(), Nbt::IntArray(codes));
        let codes = self.faces.iter().map(|face| i32::from(face.list == ListMode::Blacklist)).collect();
        data.insert("filter_lists".to_owned(), Nbt::IntArray(codes));
    }

    /// Writes every face's registered samples back to the saved data as the flat
    /// positional `filter_samples` list (the ghost callbacks maintain the same key in
    /// place, one face's slice at a time).
    pub fn save_samples(&self, data: &mut NbtCompound) {
        let mut all = vec![String::new(); 6 * FILTER_SLOTS];
        for (face, filter) in self.faces.iter().enumerate() {
            for (slot, item) in filter.samples.iter().enumerate().take(FILTER_SLOTS) {
                all[face * FILTER_SLOTS + slot] = item.to_string();
            }
        }
        data.insert("filter_samples".to_owned(), Nbt::List(all.into_iter().map(Nbt::String).collect()));
    }

    pub fn face_mode(&self, face: Direction) -> FaceMode {
        self.faces[face_index(face)].mode
    }

    pub fn face_list(&self, face: Direction) -> ListMode {
        self.faces[face_index(face)].list
    }

    /// Whether `stack` may leave this pipe through `face`: the exit face's own gate
    /// decides — its mode, and for a filtering face its own list read its own way. Entry
    /// is never judged; this is asked only about the face a stack would leave by.
    pub fn allows(&self, face: Direction, stack: &ItemSlot) -> bool {
        let filter = &self.faces[face_index(face)];
        match filter.mode {
            FaceMode::Open => true,
            FaceMode::Closed => false,
            FaceMode::Filter => {
                let listed = filter.samples.iter().any(|item| *item == stack.item);
                match filter.list {
                    ListMode::Whitelist => listed,
                    ListMode::Blacklist => !listed,
                }
            }
        }
    }

    /// Cycles one face's mode (a press of the window's mode button).
    pub fn cycle_face(&mut self, face: Direction) {
        let filter = &mut self.faces[face_index(face)];
        filter.mode = filter.mode.next();
    }

    /// Swaps one face's list between whitelist and blacklist (the window's list button).
    pub fn toggle_list(&mut self, face: Direction) {
        let filter = &mut self.faces[face_index(face)];
        filter.list = match filter.list {
            ListMode::Whitelist => ListMode::Blacklist,
            ListMode::Blacklist => ListMode::Whitelist,
        };
    }
}

/// The window's content column: the face tabs hug the panel's left edge, and everything
/// else (the header, the sample grid, the player's inventory) sits to their right.
const CONTENT_X: f32 = 30.0;

/// A face's tab in the window's left column, in GUI pixels from the window's top left, in
/// `Direction::ALL` order (down, up, north, south, west, east). The draw and the click
/// share these, so what is drawn is what is pressed.
fn tab_rect(face: Direction) -> [f32; 4] {
    [4.0, 16.0 + face_index(face) as f32 * 22.0, 20.0, 20.0]
}

/// A face's colour, the same on its window tab and on the small mark on that face of the
/// pipe itself: a colour-vision-safe set (Okabe-Ito) chosen so no two faces read alike.
fn face_colour(face: Direction) -> u32 {
    match face {
        Direction::Down => 0xFF000000,
        Direction::Up => 0xFFF0E442,
        Direction::North => 0xFF0072B2,
        Direction::South => 0xFFD55E00,
        Direction::West => 0xFF009E73,
        Direction::East => 0xFFCC79A7,
    }
}

/// The colour a face's tab arrow is drawn in: dark on the light faces, light on the dark.
fn arrow_colour(face: Direction) -> u32 {
    match face {
        Direction::Up | Direction::East => 0xFF202020,
        _ => 0xFFFFFFFF,
    }
}

/// The window's mode button, in the header: cycles the selected face's mode.
const MODE_RECT: [f32; 4] = [CONTENT_X, 16.0, 22.0, 22.0];

/// The window's whitelist/blacklist button, in the header beside the mode button.
const LIST_RECT: [f32; 4] = [CONTENT_X + 26.0, 16.0, 22.0, 22.0];

fn inside(at: [f32; 2], rect: [f32; 4]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

/// The window's layout: the panel carries the tab column on its left edge; the six inbox
/// slots are hidden (they are not the window's business), the selected face's thirty
/// sample slots sit in a 3x10 grid right of the column, and the player's inventory sits
/// below them, shifted by the same column. The window draws its own labels: the game's
/// default label spots are fixed for a panel without the column and would land on it.
fn layout() -> ScreenLayout {
    let mut layout = ScreenLayout::new(218.0, 218.0).with_own_labels().inventory_at(CONTENT_X, 136.0);
    for _ in 0..FILTER_FIRST {
        layout = layout.hidden_slot();
    }
    for slot in 0..FILTER_SLOTS {
        layout = layout.slot(CONTENT_X + (slot % 10) as f32 * 18.0, 64.0 + (slot / 10) as f32 * 18.0);
    }
    layout
}

/// A face's name with its first letter raised, for the header readout.
fn face_name(face: Direction) -> String {
    let name = face.name();
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// A mode's name for the header readout.
fn mode_name(mode: FaceMode) -> &'static str {
    match mode {
        FaceMode::Filter => "Filter",
        FaceMode::Open => "Pass All",
        FaceMode::Closed => "Block All",
    }
}

/// Draws a small arrow glyph for `face` into the 12x12 box at `at`: up for up and north,
/// down for down and south, sideways for west and east — the tabs carry no words, so the
/// arrow and the colour together say which face a tab is.
fn draw_arrow(canvas: &mut dyn ScreenCanvas, face: Direction, at: [f32; 2], colour: u32) {
    let rects: &[[f32; 4]] = match face {
        Direction::Up | Direction::North =>
            &[[5.0, 0.0, 2.0, 2.0], [3.0, 2.0, 6.0, 2.0], [1.0, 4.0, 10.0, 2.0], [5.0, 6.0, 2.0, 6.0]],
        Direction::Down | Direction::South =>
            &[[5.0, 10.0, 2.0, 2.0], [3.0, 8.0, 6.0, 2.0], [1.0, 6.0, 10.0, 2.0], [5.0, 0.0, 2.0, 6.0]],
        Direction::West =>
            &[[0.0, 5.0, 2.0, 2.0], [2.0, 3.0, 2.0, 6.0], [4.0, 1.0, 2.0, 10.0], [6.0, 5.0, 6.0, 2.0]],
        Direction::East =>
            &[[10.0, 5.0, 2.0, 2.0], [8.0, 3.0, 2.0, 6.0], [6.0, 1.0, 2.0, 10.0], [0.0, 5.0, 6.0, 2.0]],
    };
    for rect in rects {
        canvas.fill([at[0] + rect[0], at[1] + rect[1], rect[2], rect[3]], colour);
    }
}

/// Draws the window: the face tabs down the left edge (each face's colour and arrow, the
/// selected one framed bright), the header's mode and list buttons wearing the selected
/// face's current icons, the readout of the selected face's settings as separate fields,
/// and the window's labels. The samples themselves are the sample slots' own rendering.
///
/// The canvas paints in absolute GUI pixels and `draw.origin` is the window's top left, so
/// every window-relative rect is shifted by the origin before it is painted — the rects
/// themselves stay window-relative and shared with `click`, whose press point already
/// arrives window-relative.
fn draw(draw: &mut ScreenDraw<'_>) {
    let origin = draw.origin;
    let rect_at = |rect: [f32; 4]| [rect[0] + origin[0], rect[1] + origin[1], rect[2], rect[3]];
    let point_at = |point: [f32; 2]| [point[0] + origin[0], point[1] + origin[1]];
    let selected = (draw.data.get(SELECTED_DATA).copied().unwrap_or(0) as usize).min(5);
    let face = Direction::ALL[selected];
    for tab in Direction::ALL {
        let rect = tab_rect(tab);
        draw.canvas.fill(rect_at(rect), face_colour(tab));
        let frame = if face_index(tab) == selected { 0xFFFFFFFF } else { 0xFF373737 };
        let width = if face_index(tab) == selected { 2.0 } else { 1.0 };
        draw.canvas.fill(rect_at([rect[0], rect[1], rect[2], width]), frame);
        draw.canvas.fill(rect_at([rect[0], rect[1] + rect[3] - width, rect[2], width]), frame);
        draw.canvas.fill(rect_at([rect[0], rect[1], width, rect[3]]), frame);
        draw.canvas.fill(rect_at([rect[0] + rect[2] - width, rect[1], width, rect[3]]), frame);
        draw_arrow(draw.canvas, tab, point_at([rect[0] + 4.0, rect[1] + 4.0]), arrow_colour(tab));
    }
    draw.canvas.fill(rect_at(MODE_RECT), 0xFF606060);
    let mode = FaceMode::from_code(draw.data.get(selected).copied().unwrap_or(0));
    let mode_icon = match mode {
        FaceMode::Filter => "pipes:gui/mode_filter",
        FaceMode::Open => "pipes:gui/mode_open",
        FaceMode::Closed => "pipes:gui/mode_closed",
    };
    if !draw.canvas.sprite(mode_icon, [0.0, 0.0, 16.0, 16.0], rect_at([MODE_RECT[0] + 3.0, MODE_RECT[1] + 3.0, 16.0, 16.0])) {
        let initial = match mode {
            FaceMode::Filter => "F",
            FaceMode::Open => "O",
            FaceMode::Closed => "X",
        };
        draw.canvas.text(initial, point_at([MODE_RECT[0] + 8.0, MODE_RECT[1] + 7.0]), 0xFFFFFF, false);
    }
    draw.canvas.fill(rect_at(LIST_RECT), 0xFF606060);
    let black = draw.data.get(6 + selected).copied().unwrap_or(0) != 0;
    let list_icon = if black { "pipes:gui/blacklist" } else { "pipes:gui/whitelist" };
    if !draw.canvas.sprite(list_icon, [0.0, 0.0, 16.0, 16.0], rect_at([LIST_RECT[0] + 3.0, LIST_RECT[1] + 3.0, 16.0, 16.0])) {
        draw.canvas.text(if black { "B" } else { "W" }, point_at([LIST_RECT[0] + 8.0, LIST_RECT[1] + 7.0]), 0xFFFFFF, false);
    }
    draw.canvas.text(&format!("Face: {}", face_name(face)), point_at([CONTENT_X + 56.0, 16.0]), 0x404040, false);
    draw.canvas.text(&format!("Mode: {}", mode_name(mode)), point_at([CONTENT_X + 56.0, 26.0]), 0x404040, false);
    draw.canvas.text(
        &format!("List: {}", if black { "Blacklist" } else { "Whitelist" }),
        point_at([CONTENT_X + 56.0, 36.0]),
        0x404040,
        false,
    );
    draw.canvas.text("Filter Pipe", point_at([CONTENT_X, 5.0]), 0x404040, false);
    draw.canvas.text("Filter Slots", point_at([CONTENT_X, 52.0]), 0x404040, false);
    draw.canvas.text("Player Inventory", point_at([CONTENT_X, 124.0]), 0x404040, false);
}

/// Answers which of the window's own controls a press over no slot is on: a face tab
/// selects that face, the header buttons are the mode cycle and the list toggle, and
/// anything else is the game's.
fn click(click: &ScreenClick<'_>) -> Option<i32> {
    if click.right {
        return None;
    }
    for face in Direction::ALL {
        if inside(click.at, tab_rect(face)) {
            return Some(face_index(face) as i32);
        }
    }
    if inside(click.at, MODE_RECT) {
        return Some(MODE_BUTTON);
    }
    if inside(click.at, LIST_RECT) {
        return Some(LIST_BUTTON);
    }
    None
}

/// A window button was pressed on the server: a face tab selects that face (the sample
/// displays are refilled from its own samples), the mode button cycles the selected
/// face's mode, and the list button swaps the selected face's list kind. The saved data
/// is the authority; the menu data slots are set too, so the pressing window redraws at
/// once. Settings save as they change — the window has no save or reset button.
fn on_button(button: &mut MenuButton<'_>) {
    if (0..6).contains(&button.id) {
        let face = button.id as usize;
        button.data.insert("filter_selected".to_owned(), Nbt::Int(face as i32));
        button.set_data(SELECTED_DATA, face as i32);
        let ids = sample_slots(button.data, face);
        for (slot, id) in ids.iter().enumerate() {
            button.items[FILTER_FIRST + slot] = Identifier::parse(id).ok().map(|item| ItemSlot::new(item, 1));
        }
    } else if button.id == MODE_BUTTON {
        let face = Direction::ALL[selected_face(button.data)];
        let mut state = FilterState::load_modes(button.data);
        state.cycle_face(face);
        state.save_modes(button.data);
        button.set_data(face_index(face), state.face_mode(face).code());
    } else if button.id == LIST_BUTTON {
        let face = Direction::ALL[selected_face(button.data)];
        let mut state = FilterState::load_modes(button.data);
        state.toggle_list(face);
        state.save_modes(button.data);
        button.set_data(6 + face_index(face), i32::from(state.face_list(face) == ListMode::Blacklist));
    }
}

pub(crate) fn tick_pipe(ctx: &mut BlockEntityTick<'_>) {
    let mut state = PipeState::load(ctx.data);
    let filter = FilterState::load(ctx.data);
    // The open window reads the gate from the menu's data slots; mirror them every tick
    // so a window opened after the settings were changed shows them as they are.
    for face in Direction::ALL {
        ctx.set_menu_data(face_index(face), filter.face_mode(face).code());
        ctx.set_menu_data(6 + face_index(face), i32::from(filter.face_list(face) == ListMode::Blacklist));
    }
    ctx.set_menu_data(SELECTED_DATA, selected_face(ctx.data) as i32);
    let mut world = Around { pos: ctx.pos };
    tick_filtered(&mut state, ctx.items, &mut world, &|face, stack| filter.allows(face, stack));
    state.save(ctx.data);
}

pub fn register() {
    let block = Identifier::new(NAMESPACE, FILTER_PIPE).expect("valid pipe id");
    BlockEntityTypeRegistry::register(
        BlockEntityType::new(block.clone())
            .item_slots(SLOT_COUNT as u32)
            .menu(MENU)
            // Clients are sent the saved data so the renderer can draw the stacks in
            // transit, as with the other item pipes.
            .sync_data()
            .ticker(tick_pipe)
            // One inbox slot per face, inserts only; the sample display slots are not
            // open to automation at all, and nothing may be taken out of a pipe. Entry
            // is never judged by the gate — a stack is judged at the face it leaves by.
            .sided_access(|face| SidedAccess { insert: vec![face_index(face)], take: Vec::new() })
            .item_transfer_rule(|transfer| {
                let Some(face) = transfer.face else { return false };
                transfer.mode == TransferMode::Insert && transfer.slot == face_index(face)
            }),
    );
    let mut window = ScreenHandlerType::new(block, layout()).on_draw(draw).on_click(click).on_button(on_button);
    // A ghost sample is data, never a stack: the game's own routing (a shift-clicked stack
    // looking for a home, a drag) must never place a real stack into a sample slot —
    // samples are registered only through the ghost clicks below.
    window = window.on_slot_rule(|rule: &mut SlotRule<'_>| {
        if (FILTER_FIRST..FILTER_FIRST + FILTER_SLOTS).contains(&rule.slot) {
            rule.may_place = false;
        }
    });
    // The sample slots are ghost slots: a click registers the clicked item as the
    // selected face's sample and consumes nothing, an empty or right click clears it,
    // and the callback mirrors the sample into the selected face's slice of the saved
    // data, where FilterState reads the face's list from.
    for slot in 0..FILTER_SLOTS {
        window = window.on_ghost_slot(FILTER_FIRST + slot, move |ghost: &mut GhostSlot<'_>| {
            let face = selected_face(ghost.data);
            let mut ids = sample_slots(ghost.data, face);
            ids[slot] = ghost.sample.as_ref().map(|stack| stack.item.to_string()).unwrap_or_default();
            save_sample_slots(ghost.data, face, &ids);
        });
    }
    ScreenHandlerRegistry::register(window);
}
