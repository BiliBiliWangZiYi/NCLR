//! A trough that feeds the animals around it. A port of Animal Feeding Trough by Slexom.
use mod_api::*;

mod animals;
mod feeding;
mod golems;
mod hunger;
mod trough;

pub const ID: &str = "animal_feeding_trough";
/// The plain trough, and the type of what every trough holds.
pub const TROUGH: &str = "animal_feeding_trough:feeding_trough";
/// The woods with a trough of their own, as the creative inventory orders them.
const WOODS: [&str; 13] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "pale_oak", "mangrove", "cherry", "poplar", "bamboo", "crimson", "warped"];

fn troughs() -> impl Iterator<Item = String> { std::iter::once(TROUGH.to_owned()).chain(WOODS.iter().map(|wood| format!("{ID}:{wood}_feeding_trough"))) }

pub fn is_trough(block: &str) -> bool {
    block == TROUGH || block.strip_prefix(ID).and_then(|name| name.strip_prefix(':')?.strip_suffix("_feeding_trough")).is_some_and(|wood| WOODS.contains(&wood))
}

#[derive(Default)]
pub struct FeedingTrough;

#[mod_api::horizon_mod]
impl Hooks for FeedingTrough {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let blocks: Vec<String> = troughs().collect();
        let entity = registrar.block_entity_type(TROUGH).blocks(&blocks.iter().map(String::as_str).collect::<Vec<_>>()).build();
        if let Err(error) = registrar.block_entity_part(&entity, trough::Trough) { eprintln!("{ID}: no block entity: {error:?}"); }
        #[cfg(not(target_arch = "wasm32"))]
        for kind in animals::KINDS { registrar.entity_part(kind, hunger::Hungry); }
        registrar.menu_part(TROUGH, trough::TroughMenu);
        for name in &blocks {
            let block = registrar.block_key(name);
            registrar.block_container(&block, ModContainer { facing: None, slots: 1, faces: std::array::from_fn(|_| vec![0]), inputs: vec![0], outputs: vec![0], menu: Some(TROUGH.to_owned()) });
        }
    }

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) { feeding::forget(); }
    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) { golems::release_all(host); }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.loaded_from_disk && event.kind == golems::GOLEM { golems::joined(host, event.entity); }
        Flow::Continue
    }

    fn level_tick_post(&self, side: HostSide<'_>, _: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = side { feeding::tick(host); }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_wood_is_a_trough() {
        assert!(troughs().count() == 14 && troughs().all(|name| is_trough(&name)));
        assert!(!["minecraft:composter", "animal_feeding_trough:_feeding_trough", "other:oak_feeding_trough"].into_iter().any(is_trough));
    }
}