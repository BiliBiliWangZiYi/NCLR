//! R2 PROTOTYPE — a 256-slot-class menu proving menu data delivery on
//! the new API's native menu path (CLASSIFICATION.md §4, requirement
//! R2; gap draft G-H10 is conditional on exactly this prototype).
//!
//! Why this exists: on the old line, the smeltery GUI (256 declared
//! slots) and the part/cast chest grids failed because client-side
//! synced menu data never arrived — the server published correctly,
//! the client's copy stayed zero, and every data-gated element (slot
//! frames, slotted items, dynamic positions) silently vanished
//! (~/workspace/diagnosis-v1/gui/ATTRIBUTION.md). Every proven-working
//! data-driven menu on the old line declared ≤64 slots. R2 therefore
//! requires a 256-slot-class prototype on the NEW line's native path
//! before any Tinkers menu is ported.
//!
//! The native path this prototype exercises, end to end (all surfaces
//! are the pinned SDK's, build 4dc6455d):
//!
//! 1. OPEN + DATA (server): the game's content machinery opens the
//!    menu type [`MENU_TYPE`] for a player at the prototype block;
//!    the `menu_extra_data` hook (Hooks, lib.rs) answers for that
//!    block/menu with the menu's data channel — up to 32 KiB of bytes
//!    the game carries with the open (vocab
//!    src/hooks/menu_extra_data.rs). This is the ONLY data channel
//!    the prototype uses: no BE-NBT diff-sync is recreated.
//! 2. DATA SHAPE: the channel carries [`DATA_VALUES`] = 237 u16
//!    values in the smeltery publisher's own index layout (the real
//!    consumer case: `smeltery_controller` writes indices 0..236).
//!    Encoded: 479 bytes of the 32 KiB budget (see [`encode`]).
//! 3. READ (client): while the screen is open the client reads the
//!    bytes back with `ClientHost::screen_extra_data` and decodes
//!    them in the `screen_render_post` hook ([`draw_proof`]), which
//!    draws the delivered values over the menu screen — slot frames
//!    and dynamic positions are computed from the delivered data,
//!    exactly the elements that vanished on the old line.
//! 4. CLICKS: slot placement rules ride `MenuPart::menu_slot_rules`
//!    ([`R2MenuPart`], asked on server AND client prediction); clicks
//!    the game does not move itself arrive in the `menu_clicked`
//!    hook and are answered with journalled `ItemPlace` writes
//!    ([`handle_click`]) — the changed slots go back to the client
//!    with the game's own container sync. Quick-move rides the block
//!    entity's `menu_quick_move` (already wired in parts.rs).
//! 5. CLOSE: the `menu_closed` hook (lib.rs) needs no mod-side
//!    cleanup — the channel is per-open and state lives in the
//!    game's holders, not in the mod.
//!
//! The menu type itself (256 slots) is a CONTENT declaration in the
//! package, as all menu types are on this API ("The menu remains
//! content-owned", vocab src/parts/menus.rs); this module is the
//! code half that attaches to it. The prototype block is
//! [`BLOCK_ID`], likewise content-declared.
//!
//! Fidelity note: [`extra_data`] answers with [`sample_values`], a
//! fixed smeltery-shaped payload. In the real port the same function
//! reads the block entity's live state at `event.pos` (the host and
//! position are on the event); R2 tests the DELIVERY of the channel,
//! not the provenance of the values, so the payload is fixed here.

use mod_api::{
    ClientHost, Command, CommandSource, Flow, Host, HostTransaction, ItemPlace, ItemResource,
    MenuClickedEvent, MenuContainer, MenuExtraDataEvent, MenuPart, MenuReplace, MenuSlotRulesEvent,
    MenuStillValidEvent, MenuTransferEvent, RecipeTransferResult, RegisterCommandsEvent,
    RunModCommandEvent, ScreenRenderPostEvent, ServerHost, Text,
};

/// The prototype menu type (content-declared, 256 slots).
pub const MENU_TYPE: &str = "pluto:r2_menu";

/// The prototype block whose menu [`MENU_TYPE`] is (content-declared;
/// `menu_extra_data` answers only for this block + menu pair).
pub const BLOCK_ID: &str = "pluto:r2_block";

/// Slots in the prototype menu's own container — the 256-slot class
/// R2 names (the smeltery and the part/cast chests all declare 256).
pub const SLOT_COUNT: usize = 256;

/// Data values in the channel: the smeltery publisher writes indices
/// 0..236, i.e. 237 values. This is the count the channel must carry.
pub const DATA_VALUES: usize = 237;

/// The publisher's index of the formed slot-count word (D_SLOTS in
/// the old publisher): the value the client's dynamic layout is
/// computed from — the first thing that silently vanished on the
/// old line when delivery broke.
pub const D_SLOTS: usize = 10;

/// The publisher's first heat-word index (D_HEAT): four words per
/// melt slot (progress, target, time, max time) from here to 235.
pub const D_HEAT: usize = 124;

/// The publisher's bucket-state index (D_BUCKET), the last value.
pub const D_BUCKET: usize = 236;

/// The menu-extra-data budget the SDK documents: 32 KiB
/// (vocab src/hooks/menu_extra_data.rs). [`ENCODED_LEN`] is checked
/// against this in the tests.
pub const EXTRA_DATA_CAP: usize = 32 * 1024;

/// Wire header: magic + version, then [`DATA_VALUES`] little-endian
/// u16 values.
const MAGIC: &[u8; 4] = b"PLR2";
const VERSION: u8 = 1;

/// The encoded channel length: 5 header bytes + 237 × 2 = 479 bytes.
pub const ENCODED_LEN: usize = 5 + DATA_VALUES * 2;

/// Slots 0..252 are the input region (placement allowed); the last
/// four are take-only gauge/output slots, the smeltery's shape in
/// miniature (its bucket and result positions refuse placement the
/// same way through its own rules).
const INPUT_SLOTS: usize = 252;

/// Encodes the data channel: header + the 237 values, little-endian.
/// The whole smeltery data shape is 479 bytes — 1.5% of the 32 KiB
/// cap (the cap leaves ~138 bytes per value; even an f64 per value
/// would use 1,896 bytes). The cap is not a constraint on this data
/// shape; see R2-STATUS.md for the arithmetic.
pub fn encode(values: &[u16; DATA_VALUES]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ENCODED_LEN);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// Decodes a channel produced by [`encode`]; `None` for anything
/// else (wrong magic, wrong version, wrong length) — the client
/// treats an undecodable channel as "no data", never as data.
pub fn decode(bytes: &[u8]) -> Option<[u16; DATA_VALUES]> {
    if bytes.len() != ENCODED_LEN || &bytes[0..4] != MAGIC || bytes[4] != VERSION {
        return None;
    }
    let mut values = [0u16; DATA_VALUES];
    for (i, value) in values.iter_mut().enumerate() {
        *value = u16::from_le_bytes([bytes[5 + i * 2], bytes[6 + i * 2]]);
    }
    Some(values)
}

/// A fixed smeltery-shaped payload for the prototype: a formed
/// smeltery of 28 melt slots, heat words filled with a deterministic
/// pattern, and a bucket present. Stands in for the block entity's
/// live published state (see the module's fidelity note).
pub fn sample_values() -> [u16; DATA_VALUES] {
    let mut values = [0u16; DATA_VALUES];
    values[D_SLOTS] = 28;
    for slot in 0..28usize {
        let base = D_HEAT + slot * 4;
        values[base] = (slot as u16 * 37) % 1400;
        values[base + 1] = 1400;
        values[base + 2] = (slot as u16 * 11) % 200;
        values[base + 3] = 200;
    }
    values[D_BUCKET] = 1;
    values
}

/// The dynamic layout the client computes FROM THE DELIVERED DATA:
/// the position of slot `index` in a 16-wide grid, present only
/// while `index` is below the delivered slot-count word `slots`.
/// On the old line this is the computation whose input stayed zero,
/// so no frame was ever drawn; here its input is the decoded
/// channel and nothing else.
pub fn slot_position(index: usize, slots: u16) -> Option<(i32, i32)> {
    if index >= slots as usize || index >= SLOT_COUNT {
        return None;
    }
    Some((
        8 + (index % 16) as i32 * 18,
        18 + (index / 16) as i32 * 18,
    ))
}

/// The `menu_extra_data` answer (called from the Hooks override in
/// lib.rs): the encoded channel, for the prototype block opening
/// the prototype menu — and for nothing else (the hook is global;
/// the first mod to answer wins, so answer only for our own pair).
pub fn extra_data(event: &MenuExtraDataEvent<'_>) -> Option<Vec<u8>> {
    if event.menu != MENU_TYPE || event.block != BLOCK_ID {
        return None;
    }
    Some(encode(&sample_values()))
}

/// The client half (called from the `screen_render_post` override in
/// lib.rs): when the open screen is the prototype menu, read the
/// delivered channel back through `screen_extra_data`, decode it,
/// and draw the proof over the screen — the delivered slot-count
/// word, the bucket word, and melt slot 0's heat bar, all computed
/// from the decoded values. If the data did not arrive, nothing is
/// drawn: the absence is the failure signature, as it was on the
/// old line.
pub fn draw_proof(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if event.screen.menu != Some(MENU_TYPE) {
        return;
    }
    let Some(bytes) = host.screen_extra_data() else {
        return;
    };
    let Some(values) = decode(&bytes) else {
        return;
    };
    let slots = values[D_SLOTS];
    let line = format!("R2 MENU DATA slots={slots} bucket={}", values[D_BUCKET]);
    let x = event.screen.rect[0] + 8.0;
    let y = event.screen.rect[1] + 6.0;
    event.draw.fill([x - 2.0, y - 2.0, 200.0, 12.0], 0xC000_0000);
    event.draw.text(&line, [x, y], 0xFFFF_FFFF, true);
    // Melt slot 0's heat bar, from its delivered heat words.
    let heat = values[D_HEAT] as f32;
    let target = (values[D_HEAT + 1]).max(1) as f32;
    let width = 120.0 * (heat / target).clamp(0.0, 1.0);
    event.draw.fill([x, y + 14.0, width, 4.0], 0xFFFF_6600);
    // One frame per formed slot, at the positions the delivered
    // slot-count word computes — the dynamic layout itself.
    for index in 0..SLOT_COUNT {
        let Some((px, py)) = slot_position(index, slots) else {
            break;
        };
        event.draw.fill(
            [
                event.screen.rect[0] + px as f32,
                event.screen.rect[1] + py as f32,
                16.0,
                16.0,
            ],
            0x3FFF_FFFF,
        );
    }
}

/// The click round-trip (called from the `menu_clicked` override in
/// lib.rs): a pickup click on one of the prototype menu's own slots
/// swaps the cursor stack with the slot's stack, as one transaction
/// of journalled `ItemPlace` writes. The game sends each changed
/// slot back to the client with its own container sync
/// (`AbstractContainerMenu.broadcastChanges`, vocab
/// src/host/menus.rs) — the return half of the round-trip rides the
/// game's sync, not a mod packet.
///
/// Only the prototype menu is answered: the open menu is resolved
/// from the click's player + window and its type checked, so clicks
/// in any other menu are left alone. Clicks on the player's own
/// inventory slots (index ≥ [`SLOT_COUNT`]; the menu's own slots
/// come first) are the game's business, not this prototype's.
pub fn handle_click(host: &mut dyn ServerHost, event: &MenuClickedEvent) {
    // ClickType 0 is PICKUP, the only mode this prototype answers.
    if event.mode != 0 || event.slot < 0 {
        return;
    }
    let Some(menu) = host.menu(event.uuid, event.window) else {
        return;
    };
    if menu.kind(host).flatten().as_deref() != Some(MENU_TYPE) {
        return;
    }
    let slot = event.slot as usize;
    if slot >= SLOT_COUNT {
        return;
    }
    let cursor = menu.cursor();
    let slot_place = ItemPlace::MenuSlot { menu, slot };
    let _ = host.transaction(|host, tx| {
        let carried = cursor.stack(host);
        let in_slot = slot_place.stack(host);
        if let Some(stack) = &in_slot {
            let resource = ItemResource::of(stack);
            if slot_place.extract(host, tx, &resource, stack.count()) != stack.count() {
                return Err(());
            }
        }
        if let Some(stack) = &carried {
            let resource = ItemResource::of(stack);
            if cursor.extract(host, tx, &resource, stack.count()) != stack.count() {
                return Err(());
            }
        }
        if let Some(stack) = &carried {
            let resource = ItemResource::of(stack);
            if slot_place.insert(host, tx, &resource, stack.count()) != stack.count() {
                return Err(());
            }
        }
        if let Some(stack) = &in_slot {
            let resource = ItemResource::of(stack);
            if cursor.insert(host, tx, &resource, stack.count()) != stack.count() {
                return Err(());
            }
        }
        Ok(())
    });
}

/// PROTOTYPE HARNESS — the `/pluto r2_open` operator command
/// (registered from the `register_commands` override in lib.rs).
/// This is the test driver for the in-game proof, not a PlutoLib
/// surface: it opens the prototype menu for the running player
/// through the server host's own menu opening
/// (`player_open_mod_menu`), handing the SAME encoded channel as
/// `extra` that the block route hands over through
/// `menu_extra_data`. Both routes converge on the one native data
/// path the client reads with `screen_extra_data`; the command
/// exists because it needs no block/menu association to drive,
/// so the data delivery can be proven even while the block route
/// is exercised separately.
pub fn register_command(event: &mut RegisterCommandsEvent<'_>) {
    event.commands.push(Command::op("pluto r2_open", 2));
}

/// The command's runner (called from the `run_mod_command`
/// override in lib.rs): opens [`MENU_TYPE`] for the player who ran
/// it, with the prototype channel as the open's extra data.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    if event.command.literals != ["pluto", "r2_open"] {
        return Flow::Continue;
    }
    let CommandSource::Player { player, .. } = event.source else {
        let _ = host
            .commands()
            .feedback(Text::literal("Run /pluto r2_open as a player."));
        return Flow::Cancel;
    };
    // Resolve our menu type's key by its canonical id (the key's
    // own `id(host)` read — book concepts/registry-keys.md).
    let key = host
        .menu_keys()
        .into_iter()
        .find(|key| key.id(host) == MENU_TYPE);
    let Some(key) = key else {
        let _ = host
            .commands()
            .feedback(Text::literal("R2 menu type is not in the registry."));
        return Flow::Cancel;
    };
    let opened = player.open_mod_menu(
        host,
        key,
        Text::literal("R2 Menu"),
        encode(&sample_values()),
        None,
        MenuReplace::CloseFirst,
    );
    if opened.is_err() {
        let _ = host
            .commands()
            .feedback(Text::literal("R2 menu open was refused."));
    }
    Flow::Cancel
}

/// The prototype's MenuPart: slot rules for the 256-slot container.
/// Attached to [`MENU_TYPE`] in `register` (lib.rs) beside the
/// skeleton's generic `PlutoMenuPart`.
pub struct R2MenuPart;

#[mod_api::horizon_part]
impl MenuPart for R2MenuPart {
    /// Placement rules over the menu's own 256 slots: the input
    /// region takes stacks up to 64; the last four slots are
    /// take-only. Asked on the server and on client prediction, once
    /// per slot a click plan consults; the answer is a pure function
    /// of the slot index, as the surface requires ("answer from the
    /// stack and the host alone, and fast"). Other containers
    /// (player inventory, crafting grid/result) keep the answers
    /// they arrived with.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let _ = host;
        if event.container != MenuContainer::Main || event.slot >= SLOT_COUNT {
            return;
        }
        if event.slot >= INPUT_SLOTS {
            event.may_place = false;
        } else {
            event.may_place = true;
            event.max_stack = 64;
        }
    }

    /// Validity: the answer the event arrives with (the block entity
    /// is there and in range) is the prototype's answer too.
    fn menu_still_valid(
        &self,
        context: &dyn mod_api::LoopContext,
        event: &mut MenuStillValidEvent<'_>,
    ) {
        let _ = (context, event);
    }

    /// Recipe transfer is not part of the data-delivery proof; no
    /// opinion lets the game try its own crafting-grid transfer.
    fn menu_transfer(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuTransferEvent<'_>,
    ) -> Option<RecipeTransferResult> {
        let _ = (host, event);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_round_trips() {
        let values = sample_values();
        let bytes = encode(&values);
        assert_eq!(decode(&bytes), Some(values));
    }

    #[test]
    fn channel_fits_the_cap_with_headroom() {
        assert_eq!(ENCODED_LEN, 479);
        assert!(ENCODED_LEN <= EXTRA_DATA_CAP);
        // ~68x headroom: the cap would still fit 237 f64 values
        // (1,896 bytes) or a per-slot byte map of all 256 slots
        // many times over.
        assert!(EXTRA_DATA_CAP / ENCODED_LEN >= 68);
    }

    #[test]
    fn decode_rejects_foreign_bytes() {
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[0u8; ENCODED_LEN]), None);
        let mut bytes = encode(&sample_values());
        bytes[4] = 99;
        assert_eq!(decode(&bytes), None);
        bytes.truncate(100);
        assert_eq!(decode(&bytes), None);
    }

    #[test]
    fn sample_has_the_smeltery_shape() {
        let values = sample_values();
        assert_eq!(values[D_SLOTS], 28);
        assert_eq!(values[D_BUCKET], 1);
        // Heat words exist for exactly the formed slots: 28 slots x
        // 4 words fill 124..=235, ending exactly at the bucket word.
        assert_eq!(values[D_HEAT + 27 * 4 + 1], 1400);
        assert_eq!(values[D_BUCKET - 1], 200);
    }

    #[test]
    fn layout_is_computed_from_the_delivered_count() {
        // No formed slots -> no positions at all (the old line's
        // failure signature, reproduced as a pure function).
        assert_eq!(slot_position(0, 0), None);
        // Every formed slot gets a distinct finite position.
        let mut seen = std::collections::HashSet::new();
        for index in 0..256 {
            let pos = slot_position(index, 256).expect("formed slot has a position");
            assert!(seen.insert(pos), "positions must be distinct");
        }
        assert_eq!(slot_position(256, 256), None);
        // A partial formation lays out exactly that many.
        assert!(slot_position(27, 28).is_some());
        assert_eq!(slot_position(28, 28), None);
    }
}
