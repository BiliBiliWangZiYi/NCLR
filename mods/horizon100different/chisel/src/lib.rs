//! Chisel Reborn for Horizon — the andesite, blackstone, nether-brick, white-wool, black-wool,
//! blue-wool, brown-wool, cyan-wool, green-wool, gray-wool, light-blue-wool, light-gray-wool,
//! lime-wool, magenta-wool, orange-wool, pink-wool, purple-wool, red-wool, yellow-wool, lapis-block,
//! diamond-block, dirt, acacia-planks, birch-planks, crimson-planks, dark-oak-planks, emerald-block,
//! gold-block, jungle-planks, oak-planks, spruce-planks, iron-block, glass, redstone-block,
//! black-concrete, blue-concrete, brown-concrete, bricks, cobblestone, cyan-concrete, diorite,
//! end-stone, glowstone, granite, gray-concrete, green-concrete, ice, light-blue-concrete,
//! light-gray-concrete, lime-concrete, magenta-concrete, orange-concrete, pink-concrete,
//! prismarine, purple-concrete, purpur, quartz, red-concrete, white-concrete,
//! yellow-concrete, coal-block, stone-block, sandstone, red-sandstone and deepslate families,
//! the chisel that converts between the variants of each, and the block a chisel carries to lock
//! it to one variant.
//!
//! Upstream converts on a **mining attempt**: `ChiselItem.canMine` runs where a dig starts, and
//! returns `false`, so the block is never mined (`ChiselItem.java:126-171`). It has two branches:
//! with a block in the chisel's bundle it writes **that** block, and an empty bundle writes a
//! member of the block's chisel group — in the port, the next member. The SDK hears that moment
//! as [`Hooks::left_click_block`], which may cancel the click so the block "isn't attacked, dug
//! or broken on the server" — the same observable result, once per dig. The rule itself (the
//! groups, the next member and the lock) lives in [`runtime`], game-free; this file only reads
//! the click and the held item, and writes the answer back.
use mod_api::{
    self, BlockUpdateFlags, ComponentId, Flow, Hooks, Host, ItemResource, ItemStack,
    LeftClickBlockEvent, ServerHost, Tag,
};

pub mod runtime;

/// The chisel's item id (`Chisel.init`: `Identifier.of("chisel", "chisel")`).
const CHISEL: &str = "chisel:chisel";

/// The mod's creative tab id (`ItemGroupRegistry.CLAY_GROUP`).
const CREATIVE_TAB: &str = "chisel:chisel";

/// The component a chisel carries its chosen block in (`ChiselItem` is a `BundleItem`).
const BUNDLE_CONTENTS: &str = "minecraft:bundle_contents";

/// What a dig does to the clicked block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dig<'a> {
    /// No chisel in the acting hand: the dig is the game's own.
    Allow,
    /// The chisel is in hand and a block is to be written over the clicked one: convert, and
    /// refuse the dig. The member is the lock's block when the chisel carries one, else the next
    /// member of the clicked block's family.
    Convert(&'a str),
    /// The chisel is in hand but nothing is to be written: refuse the dig, change nothing.
    Refuse,
}

/// The dig `held` (the acting hand's item id, if any) makes on the block `current`, carrying
/// `chosen` (the front block of the chisel's bundle, if it holds one).
///
/// Upstream's `canMine` returns `false` for **every** block a chisel is held over, including one
/// outside every group, so a chisel never mines anything; only the conversion needs a group
/// member. A non-empty bundle replaces the group walk altogether: the carried block is written
/// when its material matches the clicked block's, and nothing is written when it does not — a
/// locked chisel never falls back to walking.
fn dig<'a>(held: Option<&str>, chosen: Option<&'a str>, current: &str, may_build: bool) -> Dig<'a> {
    if held != Some(CHISEL) {
        return Dig::Allow;
    }
    // `left_click_block` runs after the dig's reach and spawn-protection checks but before the
    // adventure restriction that would refuse the break. A player who may not build (adventure
    // or spectator, `Player.mayBuild`) must not have a block converted either, so the write is
    // refused here rather than trusted to a later hook that never runs.
    if !may_build {
        return Dig::Refuse;
    }
    if let Some(chosen) = chosen {
        return if runtime::lock_matches(current, chosen) {
            Dig::Convert(chosen)
        } else {
            Dig::Refuse
        };
    }
    match runtime::next_variant(current) {
        Some(next) => Dig::Convert(next),
        None => Dig::Refuse,
    }
}

/// The front block of `stack`'s `minecraft:bundle_contents`, if it carries one.
///
/// The chisel's contents are the game's own bundle component, so the game's inventory inserts a
/// block clicked onto it and its tooltip lists it; the conversion only has to read the front
/// item, which is the one a bundle gives back first (`BundleContents.get(0)`).
fn bundle_front(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    let component = ComponentId::new(BUNDLE_CONTENTS)?;
    let value = ItemResource::of(stack).value(host, &component)?;
    bundle_ids(&value).into_iter().next()
}

/// The item ids a `minecraft:bundle_contents` value holds, front first.
///
/// 26.3 stores them as a list of item templates: a compound with `id` (and `count`, and an
/// optional `components` patch), or a bare id string.
fn bundle_ids(value: &Tag) -> Vec<String> {
    let Tag::List(entries) = value else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| match entry {
            Tag::String(id) => Some(id.to_string_lossy()),
            entry => match entry.get("id") {
                Some(Tag::String(id)) => Some(id.to_string_lossy()),
                _ => None,
            },
        })
        .collect()
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// A player starts digging the block at `event.pos` with a chisel in the acting hand: the
    /// block becomes the chisel's carried block when it holds one, else the next member of its
    /// family, and the dig never starts.
    ///
    /// The target is written as the chosen block's default state (`block_state_default`), which
    /// is upstream's `getDefaultState()`: a conversion into `pillar`/`twist` always lands on
    /// `axis=y`. The click is cancelled even where nothing converts, so — as upstream — a chisel
    /// never mines.
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let Some(level) = player.level(&*host) else {
            return Flow::Continue;
        };
        let held = living.hand_item(&*host, mod_api::Hand::Main);
        let held_id = held.as_ref().map(|stack| stack.item().id(&*host));
        let chosen = held.as_ref().and_then(|stack| bundle_front(&*host, stack));
        let current = event.state.block().id(&*host);
        // A stale player handle answers nothing; treat that as "may not build" rather than
        // letting an unreadable actor write.
        let may_build = player.may_build(&*host) == Some(true);
        match dig(held_id.as_deref(), chosen.as_deref(), &current, may_build) {
            Dig::Allow => Flow::Continue,
            Dig::Refuse => Flow::Cancel,
            Dig::Convert(target) => {
                // The target is one of the carried family or the chisel's own carried block, so
                // a missing key or default state means the content half is absent (or the bundle
                // holds something that is not a block): refuse the dig and leave the block as it
                // is, rather than break something upstream never breaks. The SDK has no logger,
                // so this is silent (gaps in `notes.md`).
                let state = host
                    .block_key(target)
                    .and_then(|key| host.block_state_default(key));
                let Some(state) = state else {
                    return Flow::Cancel;
                };
                if level
                    .set_block(
                        &mut *host,
                        event.pos,
                        state,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    )
                    .unwrap_or(false)
                {
                    // `ChiselItem.chiselSound` after the write: the mod's own event at the
                    // converted block (vanilla's `Level.playSound(null, pos, …)` centres a
                    // block position), BLOCKS category, volume and pitch 1.
                    let at = [
                        f64::from(event.pos[0]) + 0.5,
                        f64::from(event.pos[1]) + 0.5,
                        f64::from(event.pos[2]) + 0.5,
                    ];
                    level.play_sound(
                        &mut *host,
                        runtime::CHISEL_SOUND,
                        at,
                        mod_api::SoundSource::Blocks,
                        1.0,
                        1.0,
                    );
                }
                Flow::Cancel
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_held_item_allows_the_dig() {
        assert_eq!(dig(None, None, "chisel:array/andesite", true), Dig::Allow);
    }

    #[test]
    fn another_tool_allows_the_dig() {
        assert_eq!(
            dig(
                Some("minecraft:stone_pickaxe"),
                None,
                "chisel:array/andesite",
                true
            ),
            Dig::Allow
        );
        assert_eq!(
            dig(
                Some("minecraft:andesite"),
                None,
                "chisel:array/andesite",
                true
            ),
            Dig::Allow
        );
    }

    #[test]
    fn the_chisel_converts_a_family_member_in_order() {
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/andesite", true),
            Dig::Convert("chisel:braid/andesite")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:andesite", true),
            Dig::Convert("minecraft:polished_andesite")
        );
    }

    #[test]
    fn the_chisel_wraps_the_last_member_to_vanilla() {
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/andesite", true),
            Dig::Convert("minecraft:andesite")
        );
    }

    #[test]
    fn the_chisel_refuses_a_block_outside_the_family() {
        for block in [
            "minecraft:gravel",
            "minecraft:air",
            "chisel:array/netherrack",
        ] {
            assert_eq!(
                dig(Some(CHISEL), None, block, true),
                Dig::Refuse,
                "a held chisel never mines {block}"
            );
        }
    }

    #[test]
    fn a_restricted_player_converts_nothing() {
        // The hook fires before the adventure check, so the port enforces it: an adventure or
        // spectator player (`mayBuild` false) must not turn andesite into another variant.
        for block in ["minecraft:andesite", "chisel:array/andesite"] {
            assert_eq!(
                dig(Some(CHISEL), None, block, false),
                Dig::Refuse,
                "a restricted player must not convert {block}"
            );
        }
    }

    #[test]
    fn the_chisel_converts_a_blackstone_member_inside_its_own_family() {
        // `dig` asks the family table, so the second family needs no branch of its own; this
        // covers the route rather than the rule (the rule's tests are in `runtime`).
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:blackstone", true),
            Dig::Convert("minecraft:polished_blackstone")
        );
        assert_eq!(
            dig(
                Some(CHISEL),
                None,
                "minecraft:cracked_polished_blackstone_bricks",
                true
            ),
            Dig::Convert("chisel:pillar/blackstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:pillar/blackstone", true),
            Dig::Convert("minecraft:blackstone"),
            "the blackstone style wraps inside blackstone, not into andesite"
        );
    }

    #[test]
    fn the_chisel_converts_a_nether_brick_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:nether_bricks", true),
            Dig::Convert("minecraft:chiseled_nether_bricks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:cracked_nether_bricks", true),
            Dig::Convert("chisel:mosaic/nether_brick")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:slant/nether_brick", true),
            Dig::Convert("minecraft:nether_bricks"),
            "the last nether-brick style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_white_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:white_wool", true),
            Dig::Convert("chisel:legacy/white_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:legacy/white_wool", true),
            Dig::Convert("chisel:llama/white_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/white_wool", true),
            Dig::Convert("minecraft:white_wool"),
            "the last white-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_black_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:black_wool", true),
            Dig::Convert("chisel:legacy/black_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/black_wool", true),
            Dig::Convert("minecraft:black_wool"),
            "the last black-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_blue_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:blue_wool", true),
            Dig::Convert("chisel:legacy/blue_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/blue_wool", true),
            Dig::Convert("minecraft:blue_wool"),
            "the last blue-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_brown_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:brown_wool", true),
            Dig::Convert("chisel:legacy/brown_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/brown_wool", true),
            Dig::Convert("minecraft:brown_wool"),
            "the last brown-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_cyan_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:cyan_wool", true),
            Dig::Convert("chisel:legacy/cyan_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/cyan_wool", true),
            Dig::Convert("minecraft:cyan_wool"),
            "the last cyan-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_green_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:green_wool", true),
            Dig::Convert("chisel:legacy/green_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/green_wool", true),
            Dig::Convert("minecraft:green_wool"),
            "the last green-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_gray_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:gray_wool", true),
            Dig::Convert("chisel:legacy/gray_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/gray_wool", true),
            Dig::Convert("minecraft:gray_wool"),
            "the last gray-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_light_blue_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:light_blue_wool", true),
            Dig::Convert("chisel:legacy/light_blue_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/light_blue_wool", true),
            Dig::Convert("minecraft:light_blue_wool"),
            "the last light_blue-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_light_gray_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:light_gray_wool", true),
            Dig::Convert("chisel:legacy/light_gray_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/light_gray_wool", true),
            Dig::Convert("minecraft:light_gray_wool"),
            "the last light_gray-wool style wraps inside its own family"
        );
    }

    #[test]
    fn a_chisel_carrying_a_block_writes_that_block() {
        // Upstream's second branch: the bundle wins over the group walk.
        assert_eq!(
            dig(
                Some(CHISEL),
                Some("chisel:panel/andesite"),
                "minecraft:andesite",
                true
            ),
            Dig::Convert("chisel:panel/andesite"),
            "the lock replaces the walk's next member"
        );
        assert_eq!(
            dig(
                Some(CHISEL),
                Some("chisel:panel/andesite"),
                "chisel:array/andesite",
                true
            ),
            Dig::Convert("chisel:panel/andesite")
        );
    }

    #[test]
    fn a_lock_of_another_material_writes_nothing() {
        // A locked chisel never falls back to walking: it refuses the dig and changes nothing.
        assert_eq!(
            dig(
                Some(CHISEL),
                Some("chisel:panel/andesite"),
                "minecraft:blackstone",
                true
            ),
            Dig::Refuse
        );
        assert_eq!(
            dig(
                Some(CHISEL),
                Some("minecraft:blackstone"),
                "chisel:pillar/andesite",
                true
            ),
            Dig::Refuse
        );
    }

    #[test]
    fn a_restricted_player_converts_nothing_even_with_a_lock() {
        assert_eq!(
            dig(
                Some(CHISEL),
                Some("chisel:panel/andesite"),
                "minecraft:andesite",
                false
            ),
            Dig::Refuse
        );
    }

    #[test]
    fn bundle_contents_decode_to_the_ids_inside() {
        let value = Tag::List(vec![
            Tag::compound([("id", Tag::String("chisel:panel/andesite".into()))]),
            Tag::String("minecraft:andesite".into()),
            Tag::compound([
                ("id", Tag::String("minecraft:dirt".into())),
                ("count", Tag::Int(3)),
            ]),
        ]);
        assert_eq!(
            bundle_ids(&value),
            [
                "chisel:panel/andesite",
                "minecraft:andesite",
                "minecraft:dirt"
            ],
            "the front item first, a bare id accepted"
        );
    }

    #[test]
    fn bundle_contents_that_hold_nothing_decode_to_nothing() {
        assert!(bundle_ids(&Tag::List(Vec::new())).is_empty());
        assert!(bundle_ids(&Tag::compound(Vec::<(&str, Tag)>::new())).is_empty());
        assert!(bundle_ids(&Tag::Int(1)).is_empty());
        assert!(
            bundle_ids(&Tag::List(vec![Tag::compound([("count", Tag::Int(1))])])).is_empty(),
            "an entry without an id is not an item"
        );
    }

    #[test]
    fn the_chisel_converts_a_lime_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:lime_wool", true),
            Dig::Convert("chisel:legacy/lime_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/lime_wool", true),
            Dig::Convert("minecraft:lime_wool"),
            "the last lime-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_magenta_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:magenta_wool", true),
            Dig::Convert("chisel:legacy/magenta_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/magenta_wool", true),
            Dig::Convert("minecraft:magenta_wool"),
            "the last magenta-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_orange_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:orange_wool", true),
            Dig::Convert("chisel:legacy/orange_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/orange_wool", true),
            Dig::Convert("minecraft:orange_wool"),
            "the last orange-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_pink_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:pink_wool", true),
            Dig::Convert("chisel:legacy/pink_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/pink_wool", true),
            Dig::Convert("minecraft:pink_wool"),
            "the last pink-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_purple_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:purple_wool", true),
            Dig::Convert("chisel:legacy/purple_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/purple_wool", true),
            Dig::Convert("minecraft:purple_wool"),
            "the last purple-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_red_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:red_wool", true),
            Dig::Convert("chisel:legacy/red_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/red_wool", true),
            Dig::Convert("minecraft:red_wool"),
            "the last red-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_yellow_wool_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:yellow_wool", true),
            Dig::Convert("chisel:legacy/yellow_wool")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:llama/yellow_wool", true),
            Dig::Convert("minecraft:yellow_wool"),
            "the last yellow-wool style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_lapis_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:lapis_block", true),
            Dig::Convert("chisel:chunky/lapis_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zelda/lapis_block", true),
            Dig::Convert("minecraft:lapis_block"),
            "the last lapis style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_diamond_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:diamond_block", true),
            Dig::Convert("chisel:bismuth/diamond_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zelda/diamond_block", true),
            Dig::Convert("minecraft:diamond_block"),
            "the last diamond style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_dirt_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:dirt", true),
            Dig::Convert("chisel:bricks/dirt")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/dirt", true),
            Dig::Convert("minecraft:dirt"),
            "the last dirt style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_acacia_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:acacia_planks", true),
            Dig::Convert("chisel:braid/acacia_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/acacia_planks", true),
            Dig::Convert("minecraft:acacia_planks"),
            "the last acacia-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_birch_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:birch_planks", true),
            Dig::Convert("chisel:braid/birch_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:stacked/birch_planks", true),
            Dig::Convert("chisel:vertical/birch_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/birch_planks", true),
            Dig::Convert("minecraft:birch_planks"),
            "the last birch-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_crimson_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:crimson_planks", true),
            Dig::Convert("chisel:braid/crimson_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:stacked/crimson_planks", true),
            Dig::Convert("chisel:vertical/crimson_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/crimson_planks", true),
            Dig::Convert("minecraft:crimson_planks"),
            "the last crimson-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_dark_oak_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:dark_oak_planks", true),
            Dig::Convert("chisel:braid/dark_oak_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:stacked/dark_oak_planks", true),
            Dig::Convert("chisel:vertical/dark_oak_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/dark_oak_planks", true),
            Dig::Convert("minecraft:dark_oak_planks"),
            "the last dark-oak-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_emerald_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:emerald_block", true),
            Dig::Convert("chisel:bismuth/emerald_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:four/emerald_block", true),
            Dig::Convert("chisel:fourornate/emerald_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zelda/emerald_block", true),
            Dig::Convert("minecraft:emerald_block"),
            "the last emerald-block style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_gold_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:gold_block", true),
            Dig::Convert("chisel:brick/gold_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:star/gold_block", true),
            Dig::Convert("minecraft:gold_block"),
            "the last gold style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_jungle_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:jungle_planks", true),
            Dig::Convert("chisel:braid/jungle_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:stacked/jungle_planks", true),
            Dig::Convert("chisel:vertical/jungle_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/jungle_planks", true),
            Dig::Convert("minecraft:jungle_planks"),
            "the last jungle-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_oak_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:oak_planks", true),
            Dig::Convert("chisel:braid/oak_planks")
        );
        assert_eq!(
            dig(
                Some(CHISEL),
                None,
                "chisel:crude_horizontal/oak_planks",
                true
            ),
            Dig::Convert("chisel:crude_paneling/oak_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/oak_planks", true),
            Dig::Convert("minecraft:oak_planks"),
            "the last oak-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_spruce_planks_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:spruce_planks", true),
            Dig::Convert("chisel:braid/spruce_planks")
        );
        assert_eq!(
            dig(
                Some(CHISEL),
                None,
                "chisel:crude_horizontal/spruce_planks",
                true
            ),
            Dig::Convert("chisel:crude_paneling/spruce_planks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vertical/spruce_planks", true),
            Dig::Convert("minecraft:spruce_planks"),
            "the last spruce-planks style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_iron_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:iron_block", true),
            Dig::Convert("chisel:brick/iron_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:coin_heads/iron_block", true),
            Dig::Convert("chisel:coin_tails/iron_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:vents/iron_block", true),
            Dig::Convert("minecraft:iron_block"),
            "the last iron-block style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_glass_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:glass", true),
            Dig::Convert("chisel:bubble/glass")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:bubble/glass", true),
            Dig::Convert("chisel:chinese/glass")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:thin/glass", true),
            Dig::Convert("minecraft:glass"),
            "the last glass style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_redstone_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:redstone_block", true),
            Dig::Convert("chisel:array/redstone_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:pillar/redstone_block", true),
            Dig::Convert("chisel:prism/redstone_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:twist/redstone_block", true),
            Dig::Convert("minecraft:redstone_block"),
            "the last redstone style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_black_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:black_concrete", true),
            Dig::Convert("chisel:array/black_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/black_concrete", true),
            Dig::Convert("chisel:braid/black_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/black_concrete", true),
            Dig::Convert("minecraft:black_concrete"),
            "the last black-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_blue_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:blue_concrete", true),
            Dig::Convert("chisel:array/blue_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/blue_concrete", true),
            Dig::Convert("chisel:braid/blue_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/blue_concrete", true),
            Dig::Convert("minecraft:blue_concrete"),
            "the last blue-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_brown_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:brown_concrete", true),
            Dig::Convert("chisel:array/brown_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/brown_concrete", true),
            Dig::Convert("chisel:braid/brown_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/brown_concrete", true),
            Dig::Convert("minecraft:brown_concrete"),
            "the last brown-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_cobblestone_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:cobblestone", true),
            Dig::Convert("chisel:array/cobblestone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/cobblestone", true),
            Dig::Convert("chisel:braid/cobblestone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/cobblestone", true),
            Dig::Convert("minecraft:cobblestone"),
            "the last cobblestone style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_cyan_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:cyan_concrete", true),
            Dig::Convert("chisel:array/cyan_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/cyan_concrete", true),
            Dig::Convert("chisel:braid/cyan_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/cyan_concrete", true),
            Dig::Convert("minecraft:cyan_concrete"),
            "the last cyan-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_diorite_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:diorite", true),
            Dig::Convert("minecraft:polished_diorite")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:polished_diorite", true),
            Dig::Convert("chisel:array/diorite")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/diorite", true),
            Dig::Convert("chisel:braid/diorite")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/diorite", true),
            Dig::Convert("minecraft:diorite"),
            "the last diorite style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_end_stone_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:end_stone", true),
            Dig::Convert("minecraft:end_stone_bricks")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:end_stone_bricks", true),
            Dig::Convert("chisel:array/end_stone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/end_stone", true),
            Dig::Convert("chisel:braid/end_stone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/end_stone", true),
            Dig::Convert("minecraft:end_stone"),
            "the last end-stone style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_glowstone_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:glowstone", true),
            Dig::Convert("chisel:array/glowstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/glowstone", true),
            Dig::Convert("chisel:bismuth/glowstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:twist/glowstone", true),
            Dig::Convert("minecraft:glowstone"),
            "the last glowstone style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_granite_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:granite", true),
            Dig::Convert("minecraft:polished_granite")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:polished_granite", true),
            Dig::Convert("chisel:array/granite")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/granite", true),
            Dig::Convert("minecraft:granite"),
            "the last granite style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_gray_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:gray_concrete", true),
            Dig::Convert("chisel:array/gray_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/gray_concrete", true),
            Dig::Convert("chisel:braid/gray_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/gray_concrete", true),
            Dig::Convert("minecraft:gray_concrete"),
            "the last gray-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_green_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:green_concrete", true),
            Dig::Convert("chisel:array/green_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/green_concrete", true),
            Dig::Convert("chisel:braid/green_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/green_concrete", true),
            Dig::Convert("minecraft:green_concrete"),
            "the last green-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_ice_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:ice", true),
            Dig::Convert("chisel:array/ice")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/ice", true),
            Dig::Convert("chisel:braid/ice")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/ice", true),
            Dig::Convert("minecraft:ice"),
            "the last ice style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_light_blue_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:light_blue_concrete", true),
            Dig::Convert("chisel:array/light_blue_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/light_blue_concrete", true),
            Dig::Convert("chisel:braid/light_blue_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/light_blue_concrete", true),
            Dig::Convert("minecraft:light_blue_concrete"),
            "the last light-blue-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_light_gray_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:light_gray_concrete", true),
            Dig::Convert("chisel:array/light_gray_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/light_gray_concrete", true),
            Dig::Convert("chisel:braid/light_gray_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/light_gray_concrete", true),
            Dig::Convert("minecraft:light_gray_concrete"),
            "the last light-gray-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_lime_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:lime_concrete", true),
            Dig::Convert("chisel:array/lime_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/lime_concrete", true),
            Dig::Convert("chisel:braid/lime_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/lime_concrete", true),
            Dig::Convert("minecraft:lime_concrete"),
            "the last lime-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_magenta_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:magenta_concrete", true),
            Dig::Convert("chisel:array/magenta_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/magenta_concrete", true),
            Dig::Convert("chisel:braid/magenta_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/magenta_concrete", true),
            Dig::Convert("minecraft:magenta_concrete"),
            "the last magenta-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_an_orange_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:orange_concrete", true),
            Dig::Convert("chisel:array/orange_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/orange_concrete", true),
            Dig::Convert("chisel:braid/orange_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/orange_concrete", true),
            Dig::Convert("minecraft:orange_concrete"),
            "the last orange-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_pink_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:pink_concrete", true),
            Dig::Convert("chisel:array/pink_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/pink_concrete", true),
            Dig::Convert("chisel:braid/pink_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/pink_concrete", true),
            Dig::Convert("minecraft:pink_concrete"),
            "the last pink-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_prismarine_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:prismarine", true),
            Dig::Convert("chisel:array/prismarine")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/prismarine", true),
            Dig::Convert("chisel:braid/prismarine")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/prismarine", true),
            Dig::Convert("minecraft:prismarine"),
            "the last prismarine style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_purple_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:purple_concrete", true),
            Dig::Convert("chisel:array/purple_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/purple_concrete", true),
            Dig::Convert("chisel:braid/purple_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/purple_concrete", true),
            Dig::Convert("minecraft:purple_concrete"),
            "the last purple-concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_purpur_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:purpur_block", true),
            Dig::Convert("minecraft:purpur_pillar")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:purpur_pillar", true),
            Dig::Convert("chisel:array/purpur")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/purpur", true),
            Dig::Convert("chisel:braid/purpur")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/purpur", true),
            Dig::Convert("minecraft:purpur_block"),
            "the last purpur style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_quartz_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:quartz_block", true),
            Dig::Convert("minecraft:chiseled_quartz_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:smooth_quartz", true),
            Dig::Convert("chisel:array/quartz")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/quartz", true),
            Dig::Convert("chisel:braid/quartz")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/quartz", true),
            Dig::Convert("minecraft:quartz_block"),
            "the last quartz style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_red_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:red_concrete", true),
            Dig::Convert("chisel:array/red_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/red_concrete", true),
            Dig::Convert("chisel:braid/red_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/red_concrete", true),
            Dig::Convert("minecraft:red_concrete"),
            "the last red_concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_white_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:white_concrete", true),
            Dig::Convert("chisel:array/white_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/white_concrete", true),
            Dig::Convert("chisel:braid/white_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/white_concrete", true),
            Dig::Convert("minecraft:white_concrete"),
            "the last white_concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_yellow_concrete_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:yellow_concrete", true),
            Dig::Convert("chisel:array/yellow_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/yellow_concrete", true),
            Dig::Convert("chisel:braid/yellow_concrete")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/yellow_concrete", true),
            Dig::Convert("minecraft:yellow_concrete"),
            "the last yellow_concrete style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_coal_block_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:coal_block", true),
            Dig::Convert("chisel:array/coal_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/coal_block", true),
            Dig::Convert("chisel:braid/coal_block")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/coal_block", true),
            Dig::Convert("minecraft:coal_block"),
            "the last coal_block style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_stone_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/stone", true),
            Dig::Convert("chisel:braid/stone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:stone", true),
            Dig::Convert("minecraft:smooth_stone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/stone", true),
            Dig::Convert("minecraft:stone"),
            "the last stone style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_sandstone_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/sandstone", true),
            Dig::Convert("chisel:bevel_creeper/sandstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:bevel_creeper/sandstone", true),
            Dig::Convert("chisel:braid/sandstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:sandstone", true),
            Dig::Convert("minecraft:chiseled_sandstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/sandstone", true),
            Dig::Convert("minecraft:sandstone"),
            "the last sandstone style wraps inside its own family"
        );
        // A different material outside every carried family is refused.
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:netherrack", true),
            Dig::Refuse
        );
    }

    #[test]
    fn the_chisel_converts_a_red_sandstone_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/red_sandstone", true),
            Dig::Convert("chisel:bevel_skeleton/red_sandstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:red_sandstone", true),
            Dig::Convert("minecraft:chiseled_red_sandstone")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/red_sandstone", true),
            Dig::Convert("minecraft:red_sandstone"),
            "the last red_sandstone style wraps inside its own family"
        );
    }

    #[test]
    fn the_chisel_converts_a_deepslate_member_inside_its_own_family() {
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:array/deepslate", true),
            Dig::Convert("chisel:braid/deepslate")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "minecraft:chiseled_deepslate", true),
            Dig::Convert("chisel:array/deepslate")
        );
        assert_eq!(
            dig(Some(CHISEL), None, "chisel:zag/deepslate", true),
            Dig::Convert("minecraft:deepslate"),
            "the last deepslate style wraps inside its own family"
        );
    }
}
