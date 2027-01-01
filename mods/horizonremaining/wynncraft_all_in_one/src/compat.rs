//! Compatibility shims for client-only convenience APIs removed from the WASM host surface.
//! Data-backed methods read the currently exposed host where possible; unsupported UI/network
//! helpers degrade to an explicit unavailable result.
#![allow(dead_code, unused_variables)]

pub use mod_api::*;

#[derive(Clone, Debug, Default)]
pub struct ClientLivingSnapshot {
    pub alive: Option<bool>,
    pub health: Option<f32>,
    pub max_health: Option<f32>,
    pub baby: Option<bool>,
    pub equipment: Option<Vec<Option<ItemStack>>>,
}

#[derive(Clone, Debug, Default)]
pub struct MapData {
    pub colors: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct PlayerSkinEntry {
    pub uuid: u128,
    pub skin: String,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerSkins {
    pub entries: Vec<PlayerSkinEntry>,
}

pub trait ClientCompat {
    fn client_living_snapshot(&self, entity: EntityRef) -> Option<ClientLivingSnapshot>;
    fn local_equipment(&self, slot: EquipmentSlot) -> Option<ItemStack>;
    fn clipboard_text(&self) -> Option<String>;
    fn set_clipboard_text(&self, text: &str) -> bool;
    fn open_url(&self, url: &str) -> bool;
    fn http_get(&mut self, url: &str, token: u64) -> Result<(), HttpRefusal>;
    fn window_size(&self) -> Option<[u32; 2]>;
    fn map_data(&self, id: i32) -> Option<MapData>;
    fn clear_chat(&mut self, keep_history: bool);
    fn set_title(&mut self, title: Text) -> bool;
    fn set_subtitle(&mut self, subtitle: Text) -> bool;
    fn set_title_times(&mut self, fade_in: i32, stay: i32, fade_out: i32);
    fn jumpable_vehicle(&self) -> Option<EntityRef>;
}

impl ClientCompat for dyn ClientHost + '_ {
    fn client_living_snapshot(&self, entity: EntityRef) -> Option<ClientLivingSnapshot> {
        let living = self.living(entity)?;
        let equipment = Some(
            EquipmentSlot::ALL
                .iter()
                .map(|slot| living.equipment(self, *slot))
                .collect(),
        );
        Some(ClientLivingSnapshot {
            alive: living.alive(self),
            health: living.health(self),
            max_health: living.max_health(self),
            baby: living.baby(self),
            equipment,
        })
    }

    fn local_equipment(&self, slot: EquipmentSlot) -> Option<ItemStack> {
        let player = self.local_player()?;
        self.living(player.entity())?.equipment(self, slot)
    }

    fn clipboard_text(&self) -> Option<String> { None }
    fn set_clipboard_text(&self, _text: &str) -> bool { false }
    fn open_url(&self, _url: &str) -> bool { false }
    fn http_get(&mut self, _url: &str, _token: u64) -> Result<(), HttpRefusal> {
        Err(HttpRefusal::NotPermitted)
    }
    fn window_size(&self) -> Option<[u32; 2]> { None }
    fn map_data(&self, _id: i32) -> Option<MapData> { None }
    fn clear_chat(&mut self, _keep_history: bool) {}
    fn set_title(&mut self, _title: Text) -> bool { false }
    fn set_subtitle(&mut self, _subtitle: Text) -> bool { false }
    fn set_title_times(&mut self, _fade_in: i32, _stay: i32, _fade_out: i32) {}
    fn jumpable_vehicle(&self) -> Option<EntityRef> { None }
}

pub trait SessionCompat {
    fn client_player_skins(&self) -> Option<PlayerSkins>;
}
impl SessionCompat for dyn ClientSession + '_ {
    fn client_player_skins(&self) -> Option<PlayerSkins> { None }
}

pub struct ClientHttpResponseEvent<'a>(std::marker::PhantomData<&'a ()>);
pub struct RenderNonLivingPreEvent<'a>(std::marker::PhantomData<&'a ()>);
pub struct HudElement;
impl HudElement { pub fn new(_: &str, _: GuiLayerPlacement, _: &str) -> Self { Self } }
pub struct RegisterHudElementsEvent<'a> { pub elements: Vec<HudElement>, pub _life: std::marker::PhantomData<&'a ()> }

pub trait MenuCompat {
    fn inventory_type(&self, host: &dyn ClientHost) -> Option<&'static str>;
    fn quick_craft_slot_count(&self, host: &dyn ClientHost) -> Option<usize>;
    fn cancel_quick_craft(&self, host: &mut dyn ClientHost);
}
impl MenuCompat for MenuRef {
    fn inventory_type(&self, _host: &dyn ClientHost) -> Option<&'static str> { None }
    fn quick_craft_slot_count(&self, _host: &dyn ClientHost) -> Option<usize> { None }
    fn cancel_quick_craft(&self, _host: &mut dyn ClientHost) {}
}
