// `Minecraft client` as PlacementFeature.useItem / executeReacharound reach it from the
// `UseItemCallback`, on Horizon's client `Game` (this module sits in the copy of
// `game::remote::use_item`, beside `Game::remote_use_item`, MultiPlayerGameMode.useItem).

use mod_reacharound::client::feature::placement_feature::{self, Client, GameModeClient};
use mod_reacharound::mc::{BlockHitResult, BlockPos, InteractionHand, InteractionResult, SlabType};

pub struct GameClient<'a, 'g> {
    pub game: &'a mut super::Game<'g>,
}

fn hand_of(hand: InteractionHand) -> super::Hand {
    match hand {
        InteractionHand::MainHand => super::Hand::Main,
        InteractionHand::OffHand => super::Hand::Off,
    }
}

impl GameClient<'_, '_> {
    /// `player.getItemInHand(hand)`.
    fn item_in_hand(&self, hand: InteractionHand) -> Option<&horizon_client::items::ItemStack> {
        match hand {
            InteractionHand::MainHand => self.game.stack_in(self.game.selected),
            InteractionHand::OffHand => self.game.offhand.as_ref(),
        }
    }
}

impl Client for GameClient<'_, '_> {
    type BlockState = horizon_world::registry::BlockStateId;

    fn player_x_rot(&self) -> f32 {
        self.game.pitch
    }

    fn player_y_rot(&self) -> f32 {
        self.game.yaw
    }

    fn get_block_state(&self, pos: BlockPos) -> Self::BlockState {
        self.game.world.block(pos.x, pos.y, pos.z)
    }

    fn is_slab_type(&self, block: Self::BlockState, slab: SlabType) -> bool {
        self.game
            .pack
            .assets
            .registry
            .state(block)
            .is_some_and(|s| s.properties.get("type").map(String::as_str) == Some(slab.serialized_name()))
    }
}

impl GameModeClient for GameClient<'_, '_> {
    /// `client.gameMode.useItemOn(player, hand, hit)`: Horizon's useItemOn runs on the crosshair's
    /// hit (`Game::pick`), which `forced_hit` stands in for during the call. Its answer is
    /// whether the click ends; `consumesAction()` is a placement it predicted (BlockItem.place's
    /// SUCCESS) or, for an item that places no block, the click ending.
    fn use_item_on(&mut self, hand: InteractionHand, hit: BlockHitResult) -> InteractionResult {
        let held_block = self
            .item_in_hand(hand)
            .and_then(|stack| self.game.items().get(&stack.item))
            .is_some_and(|info| info.block.is_some());
        let saved = self.game.forced_hit;
        self.game.forced_hit = Some(crate::game::Hit {
            pos: hit.block_pos.to_array(),
            face: hit.direction.normal(),
            point: hit.location.to_array(),
            inside: hit.inside,
        });
        if let Some(r) = self.game.remote.as_mut() {
            r.placing = None;
        }
        let ends = self.game.remote_use_item_on(hand_of(hand));
        self.game.forced_hit = saved;
        let placed = self.game.remote.as_ref().is_some_and(|r| r.placing.is_some());
        if ends && (placed || !held_block) { InteractionResult::Success } else { InteractionResult::Pass }
    }

    /// `client.player.swing(hand, …)`: Horizon's useItemOn already swings this hand when it
    /// places the block (`remote_use_item_on`), so that swing is this one.
    fn swing(&mut self, _hand: InteractionHand) {}

    fn item_count(&self, hand: InteractionHand) -> u32 {
        self.item_in_hand(hand).map_or(0, |stack| stack.count)
    }

    fn is_creative(&self) -> bool {
        self.game.creative
    }

    fn item_used(&mut self, hand: InteractionHand) {
        self.game.heights.item_used(hand_of(hand));
    }
}

/// The `UseItemCallback` at the start of `MultiPlayerGameMode.useItem` (`Game::remote_use_item`).
pub fn use_item_callback(game: &mut super::Game<'_>, hand: super::Hand) -> ::core::ops::ControlFlow<bool> {
    // MultiPlayerGameMode.useItem: a spectator passes before the callback; Minecraft.startUseItem
    // asks useItem only for a hand that holds something.
    if game.spectator() || game.with_hand(hand, |g| g.held().is_none()) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let interaction_hand = match hand {
        super::Hand::Main => InteractionHand::MainHand,
        super::Hand::Off => InteractionHand::OffHand,
    };
    let mut client = GameClient { game: &mut *game };
    if placement_feature::use_item(&mut client, interaction_hand) != InteractionResult::Success {
        return ::core::ops::ControlFlow::Continue(());
    }
    // Fabric's MultiPlayerGameMode.useItem: a SUCCESS from the callback sends the use under
    // startPrediction (ServerboundUseItemPacket) and is useItem's answer.
    let seq = game.next_sequence();
    game.send(super::S::UseItem(super::play::UseItem {
        hand: super::hand_id(hand),
        sequence: seq,
        yaw: game.yaw,
        pitch: game.pitch,
    }));
    // Minecraft.startUseItem: a SUCCESS (SwingSource.CLIENT) swings this hand and ends the click;
    // its itemUsed is the caller's `heights.item_used`.
    game.with_hand(hand, super::Game::swing_arm);
    ::core::ops::ControlFlow::Break(true)
}
