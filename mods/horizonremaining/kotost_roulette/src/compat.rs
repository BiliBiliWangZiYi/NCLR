//! The old native-mod calls of 0.1 (`game.native_*`, the game's `ItemStack`), rebuilt on the mod API, so the
//! roulette's own code (`roulette.rs`) stays as it was. One `Game` per hook call: the server's host, the
//! client's (read-only in the screen hooks, writable in the client tick), and the window player's inventory.
use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    ClientHost, DrawContext, Host, ItemStack as ApiStack, PayloadBytes, PayloadId, PlayerRef, ServerHost, SoundPlay,
    SoundSource, Text,
};

pub use mod_api::ScreenView as NativeScreenView;

/// An item stack as 0.1 saw one: its id, count, wear and whether it carries anything else (a name, enchantments,
/// any component), plus the game's own stack to draw or hand back.
#[derive(Clone, Debug)]
pub struct ItemStack {
    pub item: String,
    pub count: u32,
    pub damage: u32,
    pub extra: Option<()>,
    pub(crate) raw: Option<ApiStack>,
}

impl ItemStack {
    pub fn new(item: &str, count: u32) -> Self {
        ItemStack { item: item.to_owned(), count, damage: 0, extra: None, raw: None }
    }

    fn of(host: &dyn Host, s: &ApiStack) -> Self {
        ItemStack {
            item: s.item().id(host),
            count: s.count(),
            damage: s.damage(),
            extra: s.components().is_some_and(|c| !c.as_nbt().is_empty()).then_some(()),
            raw: Some(s.clone()),
        }
    }

    /// The game's stack with this count; None for an item this game does not have.
    fn api(&self, host: &dyn Host) -> Option<ApiStack> {
        if let Some(raw) = &self.raw {
            let mut s = raw.clone();
            s.set_count(self.count).ok()?;
            return Some(s);
        }
        ApiStack::new(item_key(host, &self.item)?, self.count)
    }
}

pub fn item_key(host: &dyn Host, id: &str) -> Option<mod_api::ItemKey> {
    let id = mod_api::Identifier::parse(id).ok()?;
    host.item_key(&id)
}

pub enum NativeInventoryKind {
    Player,
}

pub struct NativeInventory {
    pub online: bool,
    /// Slots 0..41 as vanilla numbers them (0..9 the hotbar, 9..36 the main inventory).
    pub slots: Vec<Option<ItemStack>>,
}

/// A player on the server, as 0.1's `native_server_players` listed them.
pub struct NativeServerPlayer {
    pub uuid: u128,
    pub name: String,
    pub dimension: String,
    pub position: [f64; 3],
    pub health: f32,
    #[allow(dead_code)]
    pub player: PlayerRef,
}

impl NativeServerPlayer {
    pub fn of(host: &dyn Host, p: PlayerRef) -> Self {
        let e = p.entity();
        NativeServerPlayer {
            uuid: p.uuid(),
            name: p.name(host).unwrap_or_default(),
            dimension: p.dimension(host).map(|d| d.to_string()).unwrap_or_default(),
            position: e.position(host).unwrap_or([0.0; 3]),
            health: mod_api::LivingRef::new(e).health(host).unwrap_or(0.0),
            player: p,
        }
    }
}

/// `Text::literal(..).with_color(0xRRGGBB)`, as 0.1 wrote it.
pub trait WithColor {
    fn with_color(self, rgb: u32) -> Text;
}

impl WithColor for Text {
    fn with_color(self, rgb: u32) -> Text {
        let mut t = self;
        t.style.color = Some(format!("#{:06X}", rgb & 0xFF_FFFF));
        t
    }
}

/// Each player's client language, as their client last said (`client_information_updated`).
pub static LANGS: Mutex<Option<HashMap<u128, String>>> = Mutex::new(None);

pub struct ClientInfo {
    pub language: String,
}

pub struct Settings {
    pub language: String,
}

pub struct LocalPlayer {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub enum Side<'a> {
    Server(&'a mut dyn ServerHost),
    Client(&'a dyn ClientHost),
    ClientMut(&'a mut dyn ClientHost),
}

pub struct Game<'a> {
    side: Side<'a>,
    /// The window player's inventory (client only), slots 0..41.
    pub inventory: Vec<Option<ItemStack>>,
    pub settings: Settings,
}

impl<'a> Game<'a> {
    pub fn server(host: &'a mut dyn ServerHost) -> Self {
        Game { side: Side::Server(host), inventory: Vec::new(), settings: Settings { language: String::new() } }
    }

    fn client_parts(host: &dyn ClientHost) -> (Vec<Option<ItemStack>>, Settings) {
        let reader: &dyn Host = host;
        let mut inventory = vec![None; 41];
        if host.mod_screen() == Some(crate::roulette::MOD) && let Some(player) = host.local_player() {
            // inventory_slots is server-only. On a network client read the local
            // InventoryMenu. The compressed inventory() list would lose gaps.
            if let Some(menu) = player.container_menu(reader) {
                if menu.slot_count(reader) == Some(46) {
                    for (i, dst) in inventory.iter_mut().take(36).enumerate() {
                        let index = if i < 9 { 36 + i } else { i };
                        if let Some(Some(stack)) = menu.slot(reader, index) {
                            *dst = Some(ItemStack::of(reader, &stack));
                        }
                    }
                }
            } else if let Some(slots) = player.inventory_slots(reader) {
                for (i, stack) in slots {
                    if let Some(dst) = inventory.get_mut(i as usize) {
                        *dst = Some(ItemStack::of(reader, &stack));
                    }
                }
            }
        }
        (inventory, Settings { language: host.client_session().client_language().unwrap_or_default() })
    }

    pub fn client(host: &'a dyn ClientHost) -> Self {
        let (inventory, settings) = Self::client_parts(host);
        Game { side: Side::Client(host), inventory, settings }
    }

    pub fn client_mut(host: &'a mut dyn ClientHost) -> Self {
        let (inventory, settings) = Self::client_parts(&*host);
        Game { side: Side::ClientMut(host), inventory, settings }
    }

    fn host(&self) -> &dyn Host {
        match &self.side {
            Side::Server(h) => &**h,
            Side::Client(h) => &**h,
            Side::ClientMut(h) => &**h,
        }
    }

    fn client_host(&self) -> Option<&dyn ClientHost> {
        match &self.side {
            Side::Server(_) => None,
            Side::Client(h) => Some(*h),
            Side::ClientMut(h) => Some(&**h),
        }
    }

    fn server_host(&mut self) -> Option<&mut dyn ServerHost> {
        match &mut self.side {
            Side::Server(h) => Some(&mut **h),
            _ => None,
        }
    }

    fn player(&self, uuid: u128) -> Option<PlayerRef> {
        self.host().player(uuid)
    }

    // --- both --------------------------------------------------------------------------------------

    pub fn native_max_stack_size(&self, id: &str) -> Option<u32> {
        let host = self.host();
        host.max_stack_size(item_key(host, id)?)
    }

    // --- server ------------------------------------------------------------------------------------

    pub fn native_feedback(&mut self, line: Text) {
        if let Some(h) = self.server_host() {
            let _ = h.commands().feedback(line);
        }
    }

    pub fn native_tell(&mut self, uuid: u128, line: Text) -> Result<(), ()> {
        let p = self.player(uuid).ok_or(())?;
        let h = self.server_host().ok_or(())?;
        p.tell(h, line).map(|_| ()).map_err(|_| ())
    }

    pub fn native_player_client(&self, uuid: u128) -> Option<ClientInfo> {
        let langs = LANGS.lock().unwrap_or_else(|e| e.into_inner());
        langs.as_ref()?.get(&uuid).map(|l| ClientInfo { language: l.clone() })
    }

    pub fn native_net_send_to_player(&mut self, uuid: u128, channel: &str, data: &[u8]) -> Result<(), ()> {
        let p = self.player(uuid).ok_or(())?;
        let h = self.server_host().ok_or(())?;
        p.send_payload(h, &PayloadId(channel.into()), PayloadBytes(data.to_vec())).map(|_| ()).map_err(|_| ())
    }

    pub fn native_server_players(&self) -> Vec<NativeServerPlayer> {
        let Side::Server(h) = &self.side else { return Vec::new() };
        let host = self.host();
        h.players().server_players().into_iter().map(|p| NativeServerPlayer::of(host, p)).collect()
    }

    pub fn native_inventory(&self, uuid: u128, _kind: NativeInventoryKind) -> Result<NativeInventory, ()> {
        let host = self.host();
        let Some(p) = self.player(uuid) else {
            return Ok(NativeInventory { online: false, slots: Vec::new() });
        };
        let slots_in = p.inventory_slots(host).ok_or(())?;
        let mut slots = vec![None; 41];
        for (i, s) in slots_in {
            if let Some(slot) = slots.get_mut(i as usize) {
                *slot = Some(ItemStack::of(host, &s));
            }
        }
        Ok(NativeInventory { online: true, slots })
    }

    /// Sets a slot when it still holds `expected` (by item and count).
    pub fn native_set_inventory_slot(
        &mut self,
        uuid: u128,
        kind: NativeInventoryKind,
        slot: usize,
        expected: Option<&ItemStack>,
        new: Option<ItemStack>,
    ) -> Result<(), ()> {
        let now = self.native_inventory(uuid, kind)?;
        if !now.online {
            return Err(());
        }
        let held = now.slots.get(slot).cloned().flatten();
        let same = match (&held, expected) {
            (None, None) => true,
            (Some(a), Some(b)) => a.item == b.item && a.count == b.count,
            _ => false,
        };
        if !same {
            return Err(());
        }
        let new = match new {
            Some(s) => Some(s.api(self.host()).ok_or(())?),
            None => None,
        };
        let p = self.player(uuid).ok_or(())?;
        let h = self.server_host().ok_or(())?;
        p.set_inventory_slot(h, slot as u32, new).map_err(|_| ())
    }

    /// Gives a stack; what did not fit comes back.
    pub fn native_give_stack(&mut self, uuid: u128, stack: ItemStack) -> Option<ItemStack> {
        let Some(api) = stack.api(self.host()) else { return Some(stack) };
        let Some(p) = self.player(uuid) else { return Some(stack) };
        let Some(h) = self.server_host() else { return Some(stack) };
        match p.give_stack(h, api) {
            Ok(()) => None,
            Err(_) => Some(stack),
        }
    }

    /// Drops a stack at the player's feet; false when it could not be dropped.
    pub fn native_drop(&mut self, uuid: u128, stack: ItemStack) -> bool {
        let Some(api) = stack.api(self.host()) else { return false };
        let Some(p) = self.player(uuid) else { return false };
        let Some(h) = self.server_host() else { return false };
        matches!(p.drop_stack(h, api, false), Ok(None))
    }

    pub fn native_item_from_snbt(&self, snbt: &str) -> Option<ItemStack> {
        let host = self.host();
        host.item_from_snbt(snbt).map(|s| ItemStack::of(host, &s))
    }

    pub fn stack_display_name(&self, stack: &ItemStack) -> String {
        let Some(s) = stack.api(self.host()) else { return String::new() };
        match &self.side {
            // The server has no hover names: the custom name component, as text.
            Side::Server(_) => s.components().and_then(|c| {
                use mod_api::Tag;
                let name = c.as_nbt().get(&"minecraft:custom_name".into())?;
                let text = match name {
                    Tag::Compound(x) => x.get(&"text".into())?,
                    other => other,
                };
                match text {
                    Tag::String(value) => Some(value.to_string_lossy().to_string()),
                    _ => None,
                }
            }).unwrap_or_default(),
            Side::Client(h) => h.hover_name(&s),
            Side::ClientMut(h) => h.hover_name(&s),
        }
    }

    // --- client ------------------------------------------------------------------------------------

    pub fn native_mod_screen(&self) -> Option<&str> {
        self.client_host()?.mod_screen()
    }

    pub fn native_mod_screen_open(&mut self, id: &str) -> bool {
        match &mut self.side {
            Side::ClientMut(h) => h.mod_screen_open(id),
            _ => false,
        }
    }

    pub fn native_net_send_to_server(&mut self, channel: &str, data: &[u8]) -> Result<(), ()> {
        match &mut self.side {
            Side::ClientMut(h) => h
                .send_payload_to_server(&PayloadId(channel.into()), PayloadBytes(data.to_vec()))
                .map(|_| ())
                .map_err(|_| ()),
            _ => Err(()),
        }
    }

    pub fn native_player(&self) -> Option<LocalPlayer> {
        let h = self.client_host()?;
        let [x, y, z] = h.local_player()?.entity().position(self.host())?;
        Some(LocalPlayer { x, y, z })
    }

    pub fn native_play_local_sound(&self, id: &str, at: [f64; 3], volume: f32, pitch: f32, _delay: u32) {
        let Some(h) = self.client_host() else { return };
        let mut play = SoundPlay::at(id, SoundSource::Master, at);
        play.volume = volume;
        play.pitch = pitch;
        let _ = h.play_local_sound(&play, 0);
    }

    pub fn native_text_width(&self, text: &str) -> f32 {
        self.client_host().and_then(|h| h.text_width(&Text::literal(text)).ok()).unwrap_or(0) as f32
    }

    pub fn native_fill(&self, b: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
        b.fill(r, argb);
    }

    pub fn native_quad(&self, b: &mut dyn DrawContext, points: [[f32; 2]; 4], argb: u32) {
        b.quad(points, argb);
    }

    pub fn native_text(&self, b: &mut dyn DrawContext, s: &str, at: [f32; 2], rgb: u32, shadow: bool) {
        b.text(s, at, 0xFF00_0000 | (rgb & 0xFF_FFFF), shadow);
    }

    pub fn native_item(&self, b: &mut dyn DrawContext, id: &str, at: [f32; 2], size: f32) -> bool {
        let Some(key) = item_key(self.host(), id) else { return false };
        b.item(key, at, size)
    }

    pub fn native_item_stack(&self, b: &mut dyn DrawContext, s: &ItemStack, at: [f32; 2], size: f32) -> bool {
        let Some(api) = s.api(self.host()) else { return false };
        b.item_stack(&api, at, size)
    }
}

/// A hook stack as 0.1 saw it.
pub fn stack_of(host: &dyn Host, s: &ApiStack) -> ItemStack {
    ItemStack::of(host, s)
}
