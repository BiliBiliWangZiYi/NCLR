//! What `MinecraftMixin` reads from and calls on `Minecraft`, on Horizon's `Game`.

use crate::game::Game;
use crate::game::remote::dry_level::DryLevel;
use horizon_client::interaction_input::Button;
use mod_accurateblockplacement::place::{Client, Hit, Item, Target};

pub(crate) fn pick(game: &mut Game<'_>) {
    if game.player.is_some() && game.remote.is_some() && game.title.is_none() {
        mod_accurateblockplacement::picked(&mut Minecraft(game));
    }
}

/// `instanceof BonemealableBlock` for the vanilla blocks (an interface, so not in the class chains).
const BONEMEALABLE: &str = "acacia_sapling azalea bamboo bamboo_sapling beetroots big_dripleaf big_dripleaf_stem \
    birch_sapling brown_mushroom bush carrots cave_vines cave_vines_plant cherry_sapling cocoa crimson_fungus \
    crimson_nylium dark_oak_sapling fern firefly_bush flowering_azalea glow_lichen grass_block jungle_sapling kelp \
    kelp_plant lilac mangrove_leaves mangrove_propagule melon_stem moss_block netherrack oak_sapling \
    pale_hanging_moss pale_moss_block pale_moss_carpet pale_oak_sapling peony pink_petals pitcher_crop \
    poplar_sapling potatoes pumpkin_stem red_mushroom red_shrub rooted_dirt rose_bush sea_pickle seagrass \
    shelf_mushroom short_dry_grass short_grass small_dripleaf spruce_sapling sunflower sweet_berry_bush \
    tall_dry_grass torchflower_crop twisting_vines twisting_vines_plant warped_fungus warped_nylium weeping_vines \
    weeping_vines_plant wheat wildflowers";

/// `Items`: `BucketItem` and its `MobBucketItem`s (not milk, not the powder snow `SolidBucketItem`).
fn is_bucket(id: &str) -> bool {
    matches!(id, "bucket" | "water_bucket" | "lava_bucket")
        || id.ends_with("_bucket") && !matches!(id, "milk_bucket" | "powder_snow_bucket")
}

struct Minecraft<'g, 'a>(&'g mut Game<'a>);

impl Minecraft<'_, '_> {
    fn place_context(&self, hit: &Hit, item: String) -> horizon_world::level::PlaceContext {
        let face = horizon_core::geometry::Direction::ALL
            .into_iter()
            .find(|d| d.normal() == hit.face)
            .unwrap_or(horizon_core::geometry::Direction::ALL[1]);
        horizon_world::level::PlaceContext {
            clicked_pos: horizon_core::position::BlockPos::new(hit.pos[0], hit.pos[1], hit.pos[2]),
            face,
            hit: horizon_core::geometry::Vec3::new(hit.point[0], hit.point[1], hit.point[2]),
            inside: hit.inside,
            source: horizon_world::level::PlacementSource::Player {
                yaw: self.0.yaw,
                pitch: self.0.pitch,
                sneaking: self.0.remote_shift_down(),
            },
            item,
            can_use_game_master_blocks: self.0.can_use_game_master_blocks(),
        }
    }

    fn state_at(&self, pos: [i32; 3]) -> &horizon_items::blocks::StateFacts {
        let state = self.0.world.block(pos[0], pos[1], pos[2]);
        &self.0.res.facts().states[state.0 as usize]
    }

    fn stack(&self, off_hand: bool) -> Option<&horizon_items::items::ItemStack> {
        if off_hand { self.0.offhand.as_ref() } else { self.0.held() }
    }
}

impl Client for Minecraft<'_, '_> {
    fn block_hit(&mut self) -> Option<Hit> {
        // An entity in front of the block makes `hitResult` an entity.
        if self.0.remote_use_targets_entity() {
            return None;
        }
        self.0.pick().map(|h| Hit { pos: h.pos, face: h.face, point: h.point, inside: h.inside })
    }

    fn use_pressed(&self) -> bool {
        self.0.remote.as_ref().is_some_and(|r| r.input.queued()[Button::Use as usize] > 0)
    }

    fn consume_use_click(&mut self) -> bool {
        let Some(r) = self.0.remote.as_mut() else { return false };
        let queued = r.input.queued()[Button::Use as usize];
        if queued == 0 {
            return false;
        }
        r.input.set_queued(Button::Use, queued - 1);
        true
    }

    fn use_down(&self) -> bool {
        self.0.right
    }

    fn using_item(&self) -> bool {
        self.0.using.is_some()
    }

    fn item(&self, off_hand: bool) -> Option<Item> {
        let stack = self.stack(off_hand).filter(|s| s.count > 0)?;
        let def = self.0.res.items().get(&stack.item);
        let id = stack.item.strip_prefix("minecraft:").unwrap_or(&stack.item);
        let block_item = self.0.res.items().block_items.contains_key(&*stack.item);
        Some(Item {
            block_item,
            tool: def.is_some_and(|d| d.block_transformer.is_some()) || id == "flint_and_steel",
            bucket: is_bucket(id),
            armor_stand: id == "armor_stand",
            item_frame: matches!(id, "item_frame" | "glow_item_frame"),
            spawn_egg: id.ends_with("_spawn_egg"),
            scaffolding: id == "scaffolding",
            compostable: def.is_some_and(|d| d.compostable.is_some()),
            bone_meal: id == "bone_meal",
        })
    }

    fn target(&self, pos: [i32; 3]) -> Target {
        let facts = self.state_at(pos);
        let id = facts.name.strip_prefix("minecraft:").unwrap_or(&facts.name);
        Target {
            base_entity_block: facts.has_class("BaseEntityBlock"),
            bed: facts.has_class("BedBlock"),
            scaffolding: facts.has_class("ScaffoldingBlock"),
            composter: facts.has_class("ComposterBlock"),
            bonemealable: BONEMEALABLE.split_whitespace().any(|b| b == id),
        }
    }

    fn block_at(&self, pos: [i32; 3]) -> String {
        self.state_at(pos).name.to_string()
    }

    fn clicked_pos(&mut self, hit: &Hit, off_hand: bool) -> [i32; 3] {
        let item = self.stack(off_hand).map(|s| s.item.to_string()).unwrap_or_default();
        let ctx = self.place_context(hit, item);
        // `BlockPlaceContext.replacingClickedOnBlock`
        let replacing = self.0.with_level(|blocks, level, _| {
            let mut level = DryLevel::new(level);
            blocks.directional_can_place(&mut level, &mut horizon_world::level::Ticks::default(), &ctx)
        });
        if replacing {
            hit.pos
        } else {
            [hit.pos[0] + hit.face[0], hit.pos[1] + hit.face[1], hit.pos[2] + hit.face[2]]
        }
    }

    fn position(&self) -> [f64; 3] {
        self.0.player.as_ref().map_or([0.0; 3], |p| [p.position.x, p.position.y, p.position.z])
    }

    fn cooldown(&self) -> u32 {
        self.0.use_delay
    }

    fn start_use_item(&mut self, at: Option<Hit>) {
        // MultiPlayerGameMode.ensureHasSentCarriedItem
        self.0.remote_send_carried();
        let saved = self.0.forced_hit;
        if let Some(h) = at {
            self.0.forced_hit = Some(crate::game::Hit { pos: h.pos, face: h.face, point: h.point, inside: h.inside });
        }
        self.0.remote_use(mod_api::InteractionAttempt::Press);
        self.0.forced_hit = saved;
    }
}
