//! `ClientUiManager`, `ClientSessionSettings` and the overlay's input: the parts of the mod that
//! live on the client between ticks.

use mod_api::{ClientHost, DrawContext, Flow, Identifier, PackType, Text};
use std::sync::{Mutex, PoisonError};

use crate::groups::{self, Manager, Page};
use crate::items;
use crate::list::ListOverlay;
use crate::net::{self, Reader, RemoteItem};
use crate::overlay::{Switch, Then};
use crate::{config, MOD};

pub const KEY_SWITCHER: &str = "key.itemswapper.itemswitcher";
pub const KEY_RESTOCK: &str = "key.itemswapper.restock";
pub const KEY_STORE_AWAY: &str = "key.itemswapper.storeaway";
pub const KEY_INVENTORY: &str = "key.itemswapper.openInventory";

/// `ClientSessionSettings`; the last item and page outlive a disconnect.
#[derive(Default)]
pub struct Session {
    pub enable_shulkers: bool,
    pub enable_refill: bool,
    pub mod_disabled: bool,
    pub disabled_by_player: bool,
    pub bypass_accepted: bool,
    pub received: Vec<RemoteItem>,
    pub last_item: Option<String>,
    pub last_page: Option<Page>,
}

impl Session {
    pub fn reset(&mut self) {
        let (last_item, last_page) = (self.last_item.take(), self.last_page.take());
        *self = Self { last_item, last_page, ..Self::default() };
    }
}

#[derive(Default)]
pub struct Shared {
    pub groups: Manager,
    pub session: Session,
}

impl Shared {
    pub fn remember(&mut self, item: &str, page: Page) {
        self.session.last_item = Some(item.to_owned());
        self.session.last_page = Some(page);
    }
}

pub enum Open {
    Switch(Box<Switch>),
    List(ListOverlay),
    /// `ConfirmScreen` for a server without the mod.
    Confirm { address: String },
}

/// What a screen hook saw, acted on at the next frame with a host that may change things.
#[derive(Clone, Copy)]
pub enum Input {
    Primary,
    Secondary,
    Scroll(f64),
    Answer(bool),
}

#[derive(Default)]
pub struct Ui {
    pub shared: Shared,
    pub open: Option<Open>,
    loaded: bool,
    pressed: bool,
    queued: Vec<Input>,
    motion: [f64; 2],
    cursor: Option<[f32; 2]>,
    restock_down: bool,
    store_down: bool,
}

static UI: Mutex<Option<Box<Ui>>> = Mutex::new(None);
static FIRST: std::sync::Once = std::sync::Once::new();

/// Runs `f` on the state. A hook the game fires from inside one of our own calls finds the state
/// taken and does nothing.
pub fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    FIRST.call_once(|| *UI.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::default()));
    let mut ui = UI.lock().unwrap_or_else(PoisonError::into_inner).take()?;
    let result = f(&mut ui);
    *UI.lock().unwrap_or_else(PoisonError::into_inner) = Some(ui);
    Some(result)
}

/// The window in GUI pixels (`getGuiScaledWidth`/`Height`).
pub fn gui_size(host: &dyn ClientHost) -> Option<[i32; 2]> {
    let _ = host.gui_scale()?;
    Some([320, 240])
}

/// `SwapperResourceLoader.onResourceManagerReload`.
pub fn load(host: &dyn ClientHost, ui: &mut Ui) {
    let mut files = Vec::new();
    for id in host.list_resources(PackType::ClientResources, "itemgroups", ".json") {
        if let Some(bytes) = host.resource(PackType::ClientResources, &id) {
            let path = id.path().strip_prefix("itemgroups/").unwrap_or(id.path()).to_owned();
            files.push((id.namespace().to_owned(), path, String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
    let known = |item: &str| Identifier::parse_namespaced(item).is_some_and(|i| host.item_key(&i).is_some());
    ui.shared.groups = groups::load(&files, &known);
    ui.shared.session.last_page = None;
    ui.loaded = true;
    log::info!("loaded {} palettes and {} lists", ui.shared.groups.groups.len(), ui.shared.groups.lists.len());
}

/// Whether the key is held; only our own overlay or no screen at all hears it.
fn down(host: &dyn ClientHost, name: &str) -> bool {
    host.mod_key(MOD, name).is_some_and(|(key, _)| host.is_key_down(&key))
}

fn action_bar(host: &mut dyn ClientHost, key: &str, color: &str) {
    let mut text = Text::translate(key, Vec::new());
    text.style.color = Some(color.to_owned());
    let _ = host.show_action_bar(text);
}

/// The address of the remote server we are on.
fn server(host: &dyn ClientHost) -> Option<String> {
    host.client_session().client_server().filter(|s| !s.integrated_local).and_then(|s| s.address)
}

fn playing(host: &dyn ClientHost) -> bool {
    host.current_screen().is_none()
}

fn ours(host: &dyn ClientHost, ui: &Ui) -> bool {
    ui.open.is_some() && host.mod_screen() == Some(MOD)
}

fn overlay_open(host: &dyn ClientHost, ui: &Ui) -> bool {
    ours(host, ui) && !matches!(ui.open, Some(Open::Confirm { .. }))
}

fn close(host: &mut dyn ClientHost, ui: &mut Ui) {
    ui.open = None;
    ui.queued.clear();
    host.mod_screen_close(MOD);
    items::send_pending(host);
}

/// `openScreen`: the pointer stays grabbed, so the movement steers the cursor.
fn open(host: &mut dyn ClientHost, ui: &mut Ui, screen: Open) -> bool {
    let confirm = matches!(screen, Open::Confirm { .. });
    ui.open = Some(screen);
    ui.queued.clear();
    if host.mod_screen() != Some(MOD) && !host.mod_screen_open(MOD) {
        ui.open = None;
        return false;
    }
    ui.motion = host.mod_screen_mouse_motion(MOD).unwrap_or_default();
    ui.cursor = None;
    if !confirm {
        host.mod_screen_grab_pointer(MOD, true);
    }
    true
}

fn open_inventory(host: &mut dyn ClientHost, ui: &mut Ui) {
    if let Some(Open::Switch(switch)) = &mut ui.open {
        switch.open_inventory(host, &ui.shared);
        return;
    }
    let mut switch = Switch::new(host);
    if open(host, ui, Open::Switch(Box::new(Switch::default()))) {
        switch.open_inventory(host, &ui.shared);
        ui.open = Some(Open::Switch(Box::new(switch)));
    }
}

fn open_palette(host: &mut dyn ClientHost, ui: &mut Ui, group: usize) {
    if let Some(Open::Switch(switch)) = &mut ui.open {
        switch.open_group(host, &ui.shared, group);
        return;
    }
    if !open(host, ui, Open::Switch(Box::new(Switch::default()))) {
        return;
    }
    let mut switch = Switch::new(host);
    switch.open_group(host, &ui.shared, group);
    if config::general().start_on_item {
        let held = items::id_of(host, items::main_hand(host).map(|s| s.item()));
        switch.select_icon(&ui.shared.groups, &format!("item|{held}"), [0, 0]);
    }
    ui.open = Some(Open::Switch(Box::new(switch)));
}

/// `openPage`.
fn open_page(host: &mut dyn ClientHost, ui: &mut Ui, page: Page) {
    if let Some(Open::Switch(switch)) = &mut ui.open {
        switch.open_page(host, &ui.shared, page);
        return;
    }
    if !open(host, ui, Open::Switch(Box::new(Switch::default()))) {
        return;
    }
    let mut switch = Switch::new(host);
    switch.open_page(host, &ui.shared, page);
    ui.open = Some(Open::Switch(Box::new(switch)));
}

/// `onPrimaryClick`.
fn primary(host: &mut dyn ClientHost, ui: &mut Ui, force_close: bool) {
    let keep = match &mut ui.open {
        Some(Open::Switch(switch)) => matches!(switch.primary_click(host, &mut ui.shared), Then::Stay),
        Some(Open::List(list)) => {
            list.primary_click(host, &ui.shared);
            false
        }
        _ => return,
    };
    if force_close || !keep {
        close(host, ui);
    }
}

/// `couldOpenScreen`.
fn could_open(host: &mut dyn ClientHost, ui: &mut Ui) -> bool {
    let c = config::general();
    let held = items::main_hand(host);
    let Some(held) = held.filter(|_| !c.always_inventory) else {
        open_inventory(host, ui);
        return true;
    };
    let item = items::id_of(host, Some(held.item()));
    if let Some(list) = ui.shared.groups.list_of(&item) {
        if c.lists_as_palette || ui.shared.groups.lists[list].palette_list {
            open_page(host, ui, Page::List(list));
        } else {
            let overlay = ListOverlay::new(host, &ui.shared, list);
            open(host, ui, Open::List(overlay));
        }
        return true;
    }
    if let Some(group) = ui.shared.groups.last_picked(&item).or_else(|| ui.shared.groups.item_page(&item)) {
        open_palette(host, ui, group);
        return true;
    }
    if c.fallback_inventory {
        open_inventory(host, ui);
        return true;
    }
    false
}

/// `onPress`.
fn press(host: &mut dyn ClientHost, ui: &mut Ui, overlay: bool) {
    if !ui.shared.groups.has_data() && !config::general().always_inventory {
        action_bar(host, "text.itemswapper.resourcepack.notSelected", "red");
    }
    let address = server(host);
    if !ui.pressed {
        let listed = address.as_ref().is_some_and(|a| config::servers().enable_on_ip.contains(a));
        if ui.shared.session.disabled_by_player {
            action_bar(host, "text.itemswapper.disabledByPlayer", "red");
        } else if let Some(address) = address.clone()
            && !listed
            && !ui.shared.session.enable_shulkers
            && !ui.shared.session.bypass_accepted
        {
            open(host, ui, Open::Confirm { address });
        } else if !overlay {
            if !ui.shared.session.bypass_accepted && listed {
                ui.shared.session.bypass_accepted = true;
                action_bar(host, "text.itemswapper.usedwhitelist", "gold");
            }
            if could_open(host, ui) {
                ui.pressed = true;
                return;
            }
        } else {
            primary(host, ui, true);
        }
    }
    ui.pressed = true;
}

/// `clientTick`, with the two keys `createBasicKeybind` polls.
pub fn tick(host: &mut dyn ClientHost, ui: &mut Ui) {
    if host.local_player().is_none() {
        ui.open = None;
        return;
    }
    if !ui.loaded {
        load(host, ui);
    }
    items::send_pending(host);
    if ui.open.is_some() && host.mod_screen() != Some(MOD) {
        ui.open = None;
        ui.queued.clear();
    }
    let listening = playing(host) || overlay_open(host, ui);
    let held = |host: &dyn ClientHost, name: &str| listening && down(host, name);

    let restock = held(host, KEY_RESTOCK);
    if restock && !ui.restock_down {
        items::restock(host);
    }
    ui.restock_down = restock;
    let store = held(host, KEY_STORE_AWAY);
    if store && !ui.store_down {
        items::send_empty_slot(host, &ui.shared.groups, items::selected(host));
    }
    ui.store_down = store;

    let address = server(host);
    if let Some(address) = address
        && config::servers().disable_on_ip.contains(&address)
        && !ui.shared.session.disabled_by_player
    {
        ui.shared.session.disabled_by_player = true;
        log::info!(
            "Itemswapper is deactivated for the server {address}, because the player did not accept the warning!"
        );
    } else if held(host, KEY_SWITCHER) {
        if ui.shared.session.mod_disabled {
            action_bar(host, "text.itemswapper.disabled", "red");
        } else {
            let overlay = overlay_open(host, ui);
            press(host, ui, overlay);
        }
    } else if held(host, KEY_INVENTORY) {
        if ui.shared.session.mod_disabled {
            action_bar(host, "text.itemswapper.disabled", "red");
        } else if playing(host) {
            open_inventory(host, ui);
        }
    } else {
        ui.pressed = false;
        if overlay_open(host, ui) && !config::general().toggle_mode {
            primary(host, ui, true);
        }
    }
}

/// `acceptBypassCallback`.
fn answer(host: &mut dyn ClientHost, ui: &mut Ui, accepted: bool) {
    let Some(Open::Confirm { address }) = &ui.open else { return };
    let address = address.clone();
    if accepted {
        ui.shared.session.bypass_accepted = true;
        config::set_servers(|s| s.enable_on_ip.push(address.clone()));
    } else {
        config::set_servers(|s| s.disable_on_ip.push(address.clone()));
    }
    config::save_servers();
    log::info!("Add {address} to cached ip-addresses");
    close(host, ui);
}

pub fn queue(ui: &mut Ui, input: Input) {
    ui.queued.push(input);
}

/// Every frame: the queued input, then the pointer's movement (`MouseHandler.turnPlayer`).
pub fn frame(host: &mut dyn ClientHost, ui: &mut Ui) {
    if !ours(host, ui) {
        ui.queued.clear();
        return;
    }
    for input in std::mem::take(&mut ui.queued) {
        match input {
            Input::Primary => primary(host, ui, false),
            Input::Secondary => match &mut ui.open {
                Some(Open::Switch(switch)) => switch.secondary_click(host, &mut ui.shared),
                Some(Open::List(list)) => list.secondary_click(host, &ui.shared),
                _ => {}
            },
            Input::Scroll(signum) => {
                if let Some(Open::List(list)) = &mut ui.open {
                    list.scrolled(host, &ui.shared, signum);
                }
            }
            Input::Answer(accepted) => answer(host, ui, accepted),
        }
    }
    if overlay_open(host, ui) {
        steer(host, ui);
    }
}

/// The raw movement since the last frame. A frame with none of it follows the pointer's own
/// position: that is all there is where the game cannot hold the pointer, and a held pointer
/// does not change position.
fn movement(host: &dyn ClientHost, ui: &mut Ui) -> [f64; 2] {
    let total = host.mod_screen_mouse_motion(MOD).unwrap_or_default();
    let mut moved = [total[0] - ui.motion[0], total[1] - ui.motion[1]];
    ui.motion = total;
    let cursor = host.cursor();
    if moved == [0.0, 0.0]
        && let Some(last) = ui.cursor
    {
        moved = [f64::from(cursor[0] - last[0]), f64::from(cursor[1] - last[1])];
    }
    ui.cursor = Some(cursor);
    moved
}

fn steer(host: &mut dyn ClientHost, ui: &mut Ui) {
    let [dx, dy] = movement(host, ui);
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    let locked = !matches!(ui.open, Some(Open::List(_))) || ListOverlay::lock_mouse();
    if !locked {
        // `unlockListMouse`: the mouse keeps looking around while the list is up.
        let options = host.input_options();
        let sensitivity = f64::from(options.sensitivity) * 0.6 + 0.2;
        let turn = sensitivity * sensitivity * sensitivity * 8.0 * 0.15;
        if let Some([yaw, pitch]) = host.local_rotation() {
            let (dx, dy) = (if options.invert_x { -dx } else { dx }, if options.invert_y { -dy } else { dy });
            let _ = host.set_local_rotation(yaw + (dx * turn) as f32, pitch + (dy * turn) as f32);
        }
        return;
    }
    let speed = 0.3 * f64::from(config::general().mouse_speed);
    let factor = speed * speed * speed * 8.0;
    let [x, y] = [dx * factor, dy * factor];
    match &mut ui.open {
        Some(Open::Switch(switch)) => switch.moved(x, y),
        Some(Open::List(list)) => list.moved(host, &ui.shared, y),
        _ => {}
    }
}

/// A clientbound packet of the mod's.
pub fn packet(host: &dyn ClientHost, ui: &mut Ui, channel: &str, data: &[u8]) {
    let mut r = Reader(data);
    match channel {
        net::ENABLE_SHULKER => ui.shared.session.enable_shulkers = r.boolean().unwrap_or(false),
        net::ENABLE_REFILL => ui.shared.session.enable_refill = r.boolean().unwrap_or(false),
        net::DISABLE => ui.shared.session.mod_disabled = r.boolean().unwrap_or(false),
        net::ITEM_AVAILABILITY => {
            let Some(found) = RemoteItem::read_list(host, &mut r) else {
                log::warn!("unreadable {channel}");
                return;
            };
            ui.shared.session.received = found;
            match &mut ui.open {
                Some(Open::Switch(switch)) => switch.remote_update(host, &ui.shared),
                Some(Open::List(list)) => list.refresh(host, &ui.shared),
                _ => {}
            }
        }
        net::CONTAINER_CONTENT => {
            let parsed = (|| Some((r.int()?, r.int()?, r.boolean()?, RemoteItem::read_list(host, &mut r)?)))();
            let Some((request, _, container, content)) = parsed else {
                log::warn!("unreadable {channel}");
                return;
            };
            if let Some(Open::Switch(switch)) = &mut ui.open {
                switch.container_content(host, &ui.shared, request, container, content);
            }
        }
        _ => {}
    }
}

fn confirm_layout(host: &dyn ClientHost) -> Option<(Vec<Text>, i32, [f32; 4], [f32; 4])> {
    let [width, height] = gui_size(host)?;
    let description = Text::translate("text.itemswapper.confirm.description", Vec::new());
    let lines = host.text_split(&description, width - 50).ok()?;
    // `ConfirmScreen`: title, message and buttons centred, 8 apart.
    let total = 9 + 8 + lines.len() as i32 * 9 + 8 + 20;
    let top = height / 2 - total / 2;
    let row = (top + total - 20) as f32;
    let left = (width / 2 - 152) as f32;
    Some((lines, top, [left, row, 150.0, 20.0], [left + 154.0, row, 150.0, 20.0]))
}

fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

pub fn clicked(host: &dyn ClientHost, ui: &mut Ui, button: i32, at: [f32; 2]) -> Flow {
    if !ours(host, ui) {
        return Flow::Continue;
    }
    if matches!(ui.open, Some(Open::Confirm { .. })) {
        if button == 0
            && let Some((_, _, yes, no)) = confirm_layout(host)
        {
            if inside(yes, at) {
                queue(ui, Input::Answer(true));
            } else if inside(no, at) {
                queue(ui, Input::Answer(false));
            }
        }
    } else {
        // Left, then right or middle.
        match button {
            0 => queue(ui, Input::Primary),
            1 | 2 => queue(ui, Input::Secondary),
            _ => {}
        }
    }
    Flow::Cancel
}

pub fn render(host: &dyn ClientHost, ui: &Ui, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    if !ours(host, ui) {
        return;
    }
    match &ui.open {
        Some(Open::Switch(switch)) => switch.render(host, draw, &ui.shared),
        Some(Open::List(list)) => list.render(host, draw),
        Some(Open::Confirm { .. }) => {
            let Some((lines, top, yes, no)) = confirm_layout(host) else { return };
            let Some([width, _]) = gui_size(host) else { return };
            let title = Text::translate("text.itemswapper.confirm.title", Vec::new());
            for (i, line) in std::iter::once(title).chain(lines).enumerate() {
                let y = top + if i == 0 { 0 } else { 17 + (i as i32 - 1) * 9 };
                let w = host.text_width(&line).unwrap_or(0);
                crate::render::text(draw, line, width / 2 - w / 2, y, 0xFFFF_FFFF);
            }
            for (rect, key) in [(yes, "gui.yes"), (no, "gui.no")] {
                let label = Text::translate(key, Vec::new());
                let _ = draw.widget_button(rect, &label, true, inside(rect, mouse));
            }
        }
        None => {}
    }
}
