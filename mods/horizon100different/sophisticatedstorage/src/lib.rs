//! Horizon port of Sophisticated Storage (`sophisticatedstorage`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types; unit-tested in `tests/logic/`).
//! Horizon host glue, block entities, containers, item parts, commands, and `FakeHost` tests
//! live here and in `game.rs`.

pub mod rules;
mod game;

use game::{block_id_at, extract_block, insert_block, item_id, lock, make_stack, nbt_int, nbt_str, read_block_slot, set_block, tell};
use mod_api::*;
use rules::{
    apply_tier_upgrade, decode_upgrades, encode_pos, encode_upgrades, has_infinity_upgrade,
    has_void_upgrade, hopper_config, is_connector_block, is_network_node, packing_tape_max_uses,
    parse_upgrade_kind, scan_controller_network, stack_modifiers_from, storage_page, storage_spec,
    use_packing_tape, DisplayFlags, LimitedBarrelState, NetworkNodeKind, StorageTier,
    StorageToolMode, CONTROLLER_RANGE_DEFAULT, MOD_ID, TIER_UPGRADE_ITEMS,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const NBT_FLAGS: &str = "ss_flags";
const NBT_UPGRADES: &str = "ss_upgrades";
const NBT_LIMITED: &str = "ss_limited";
const NBT_PACKED: &str = "ss_packed";
const NBT_TRIM: &str = "ss_trim";
const NBT_LINKED_CTRL: &str = "ss_ctrl";
const NBT_MANUAL_LINKS: &str = "ss_links";
const NBT_HOPPER_CD: &str = "ss_hopper_cd";

/// Open paged chest menu state for containers with > 54 slots.
#[derive(Clone, Debug)]
struct OpenStorageMenu {
    pos: [i32; 3],
    window: i32,
    page: usize,
    total_slots: usize,
}

/// Shared runtime state across hooks and Parts.
#[derive(Default)]
pub struct State {
    /// Active Storage Tool mode per player UUID.
    tool_modes: Mutex<HashMap<u128, StorageToolMode>>,
    /// Selected controller position per player UUID (when in `Link` mode).
    selected_controller: Mutex<HashMap<u128, [i32; 3]>>,
    /// Currently open paged menus by player UUID.
    open_menus: Mutex<HashMap<u128, OpenStorageMenu>>,
    /// Cached linked controller positions per controller pos.
    controller_links: Mutex<HashMap<[i32; 3], Vec<[i32; 3]>>>,
    /// Per-block limited barrel virtual bulk state (flushed to NBT on tick).
    limited_cache: Mutex<HashMap<[i32; 3], LimitedBarrelState>>,
    /// Per-block display/lock flags cache (flushed to NBT on tick).
    flags_cache: Mutex<HashMap<[i32; 3], DisplayFlags>>,
    /// Per-block installed upgrades cache (flushed to NBT on tick).
    upgrades_cache: Mutex<HashMap<[i32; 3], Vec<String>>>,
    /// Per-block packed state (flushed to NBT on tick).
    packed_cache: Mutex<HashMap<[i32; 3], bool>>,
    /// Per-block trim accent index (flushed to NBT on tick).
    trim_cache: Mutex<HashMap<[i32; 3], i32>>,
    /// Per-block linked controller string (flushed to NBT on tick).
    linked_ctrl_cache: Mutex<HashMap<[i32; 3], Option<String>>>,
    /// Positions whose cached metadata needs flushing into `event.entity.nbt`.
    dirty: Mutex<HashSet<[i32; 3]>>,
}

impl State {
    fn mark_dirty(&self, pos: [i32; 3]) {
        lock(&self.dirty).insert(pos);
    }

    fn flush_dirty_into(&self, pos: [i32; 3], nbt: &mut Compound) -> bool {
        if !lock(&self.dirty).remove(&pos) {
            return false;
        }
        if let Some(flags) = lock(&self.flags_cache).get(&pos).copied() {
            nbt.insert(NBT_FLAGS.into(), Tag::Int(flags.pack_bits() as i32));
        }
        if let Some(upgs) = lock(&self.upgrades_cache).get(&pos).cloned() {
            nbt.insert(NBT_UPGRADES.into(), Tag::String(encode_upgrades(&upgs).as_str().into()));
        }
        if let Some(lim) = lock(&self.limited_cache).get(&pos).cloned() {
            nbt.insert(NBT_LIMITED.into(), Tag::String(lim.encode().as_str().into()));
        }
        if let Some(packed) = lock(&self.packed_cache).get(&pos).copied() {
            nbt.insert(NBT_PACKED.into(), Tag::Int(i32::from(packed)));
        }
        if let Some(trim) = lock(&self.trim_cache).get(&pos).copied() {
            nbt.insert(NBT_TRIM.into(), Tag::Int(trim));
        }
        if let Some(ctrl) = lock(&self.linked_ctrl_cache).get(&pos).cloned() {
            match ctrl {
                Some(s) => {
                    nbt.insert(NBT_LINKED_CTRL.into(), Tag::String(s.as_str().into()));
                }
                None => {
                    nbt.remove(&NBT_LINKED_CTRL.into());
                }
            }
        }
        if let Some(links) = lock(&self.controller_links).get(&pos).cloned() {
            let enc = links.into_iter().map(encode_pos).collect::<Vec<_>>().join(";");
            nbt.insert(NBT_MANUAL_LINKS.into(), Tag::String(enc.as_str().into()));
        }
        true
    }

    fn tool_mode(&self, player: u128) -> StorageToolMode {
        lock(&self.tool_modes).get(&player).copied().unwrap_or_default()
    }

    fn set_tool_mode(&self, player: u128, mode: StorageToolMode) {
        lock(&self.tool_modes).insert(player, mode);
    }

    fn flags(&self, pos: [i32; 3], nbt: Option<&Compound>) -> DisplayFlags {
        if let Some(f) = lock(&self.flags_cache).get(&pos).copied() {
            return f;
        }
        if let Some(c) = nbt
            && let Some(bits) = nbt_int(c, NBT_FLAGS)
        {
            let f = DisplayFlags::unpack_bits(bits as u8);
            lock(&self.flags_cache).insert(pos, f);
            return f;
        }
        DisplayFlags::default()
    }

    fn set_flags(&self, pos: [i32; 3], flags: DisplayFlags) {
        lock(&self.flags_cache).insert(pos, flags);
        self.mark_dirty(pos);
    }

    fn upgrades(&self, pos: [i32; 3], nbt: Option<&Compound>) -> Vec<String> {
        if let Some(u) = lock(&self.upgrades_cache).get(&pos).cloned() {
            return u;
        }
        if let Some(c) = nbt
            && let Some(s) = nbt_str(c, NBT_UPGRADES)
        {
            let u = decode_upgrades(&s);
            lock(&self.upgrades_cache).insert(pos, u.clone());
            return u;
        }
        Vec::new()
    }

    fn set_upgrades(&self, pos: [i32; 3], upgs: Vec<String>) {
        lock(&self.upgrades_cache).insert(pos, upgs);
        self.mark_dirty(pos);
    }

    fn is_packed(&self, pos: [i32; 3], nbt: Option<&Compound>) -> bool {
        if let Some(p) = lock(&self.packed_cache).get(&pos).copied() {
            return p;
        }
        if let Some(c) = nbt
            && let Some(v) = nbt_int(c, NBT_PACKED)
        {
            let p = v != 0;
            lock(&self.packed_cache).insert(pos, p);
            return p;
        }
        false
    }

    fn set_packed(&self, pos: [i32; 3], packed: bool) {
        lock(&self.packed_cache).insert(pos, packed);
        self.mark_dirty(pos);
    }

    fn load_limited(&self, pos: [i32; 3], spec: rules::StorageSpec, nbt: Option<&Compound>) -> LimitedBarrelState {
        let upgs = self.upgrades(pos, nbt);
        let mut map = lock(&self.limited_cache);
        let entry = map.entry(pos).or_insert_with(|| {
            let mut st = LimitedBarrelState::new(spec);
            if let Some(c) = nbt
                && let Some(s) = nbt_str(c, NBT_LIMITED)
            {
                st.decode_into(&s);
            }
            st
        });
        entry.base_multiplier = spec.base_stack_multiplier();
        entry.modifiers = stack_modifiers_from(&upgs);
        entry.void_enabled = has_void_upgrade(&upgs);
        entry.infinity_enabled = has_infinity_upgrade(&upgs);
        entry.clone()
    }

    fn save_limited(&self, pos: [i32; 3], st: LimitedBarrelState) {
        lock(&self.limited_cache).insert(pos, st);
        self.mark_dirty(pos);
    }

    fn manual_links(&self, ctrl_pos: [i32; 3]) -> Vec<[i32; 3]> {
        lock(&self.controller_links).get(&ctrl_pos).cloned().unwrap_or_default()
    }

    fn toggle_manual_link(&self, ctrl_pos: [i32; 3], target_pos: [i32; 3]) -> bool {
        let mut map = lock(&self.controller_links);
        let list = map.entry(ctrl_pos).or_default();
        let linked = if let Some(idx) = list.iter().position(|&p| p == target_pos) {
            list.remove(idx);
            false
        } else {
            list.push(target_pos);
            true
        };
        drop(map);
        lock(&self.linked_ctrl_cache).insert(target_pos, linked.then(|| encode_pos(ctrl_pos)));
        self.mark_dirty(ctrl_pos);
        self.mark_dirty(target_pos);
        linked
    }

    fn read_be_nbt(&self, host: &dyn ServerHost, pos: [i32; 3]) -> Option<Compound> {
        let level = host.level(host.dimension())?;
        let be = host.block_entity(level, pos)?;
        be.data(host)
    }

    fn open_storage_menu(&self, host: &mut dyn ServerHost, player: u128, pos: [i32; 3], block_id: &str, requested_page: usize) -> bool {
        let Some(spec) = storage_spec(block_id) else {
            return false;
        };
        let Some(level) = host.level(host.dimension()) else {
            return false;
        };
        let total = spec.slot_count();
        let rows = spec.menu_rows();
        let page_info = storage_page(total, requested_page);

        let mut items: Vec<Option<ItemStack>> = Vec::with_capacity(rows * 9);
        for slot in page_info.start_slot..page_info.end_slot {
            items.push(read_block_slot(host, level, pos, slot));
        }

        if total > 54 {
            while items.len() < rules::PAGE_DATA_SLOTS {
                items.push(None);
            }
            let prev = make_stack(host, "minecraft:arrow", 1);
            let info = make_stack(host, "minecraft:paper", (page_info.page + 1) as u32);
            let next = make_stack(host, "minecraft:arrow", 1);
            items.push(prev); // 45: Prev
            items.push(None);
            items.push(None);
            items.push(None);
            items.push(info); // 49: Page indicator
            items.push(None);
            items.push(None);
            items.push(None);
            items.push(next); // 53: Next
        } else {
            items.resize(rows * 9, None);
        }

        let title = if page_info.total_pages > 1 {
            format!(
                "{} Storage ({}/{})",
                spec.tier.display_name(),
                page_info.page + 1,
                page_info.total_pages
            )
        } else {
            format!("{} Storage ({} slots)", spec.tier.display_name(), total)
        };

        if let Ok(Some(window)) = host.open_menu(player, rows as u8, Text::literal(title), items, MenuReplace::CloseFirst) {
            lock(&self.open_menus).insert(
                player,
                OpenStorageMenu {
                    pos,
                    window,
                    page: page_info.page,
                    total_slots: total,
                },
            );
            true
        } else {
            false
        }
    }

    fn scan_network_at(&self, host: &dyn ServerHost, ctrl_pos: [i32; 3]) -> rules::NetworkScan {
        let Some(level) = host.level(host.dimension()) else {
            return rules::NetworkScan::default();
        };
        let manual = self.manual_links(ctrl_pos);
        scan_controller_network(ctrl_pos, CONTROLLER_RANGE_DEFAULT, &manual, |p| {
            let id = block_id_at(host, level, p)?;
            if id == "sophisticatedstorage:controller" {
                Some(NetworkNodeKind::Controller)
            } else if is_connector_block(&id) {
                Some(NetworkNodeKind::Connector)
            } else if id == "sophisticatedstorage:storage_link" {
                Some(NetworkNodeKind::Link)
            } else if matches!(
                id.as_str(),
                "sophisticatedstorage:storage_io"
                    | "sophisticatedstorage:storage_input"
                    | "sophisticatedstorage:storage_output"
            ) {
                Some(NetworkNodeKind::Io)
            } else if storage_spec(&id).is_some() {
                Some(NetworkNodeKind::Storage)
            } else {
                None
            }
        })
    }

    fn apply_upgrade_at(&self, host: &mut dyn ServerHost, pos: [i32; 3], upgrade_item: &str) -> Result<String, String> {
        let Some(level) = host.level(host.dimension()) else {
            return Err("no active level".into());
        };
        let Some(current_block) = block_id_at(host, level, pos) else {
            return Err("no block at position".into());
        };

        // Case 1: Tier upgrade (preserves cached limited barrel, flags, upgrades, packed, links!)
        if let Some(target) = apply_tier_upgrade(&current_block, upgrade_item) {
            if !set_block(host, level, pos, target) {
                return Err(format!("could not place target block {target}"));
            }
            if let Some(spec) = storage_spec(target)
                && spec.kind.is_limited()
            {
                let nbt = self.read_be_nbt(host, pos);
                let mut st = self.load_limited(pos, spec, nbt.as_ref());
                st.base_multiplier = spec.base_stack_multiplier();
                self.save_limited(pos, st);
            }
            self.mark_dirty(pos);
            return Ok(format!("Upgraded {current_block} -> {target}"));
        }

        // Case 2: Functional / stack upgrade installed into storage upgrade slots.
        let Some(spec) = storage_spec(&current_block) else {
            return Err(format!("{current_block} is not a Sophisticated Storage container"));
        };
        if parse_upgrade_kind(upgrade_item).is_none() {
            return Err(format!("{upgrade_item} is not a recognized upgrade item"));
        }

        let nbt = self.read_be_nbt(host, pos);
        let mut upgs = self.upgrades(pos, nbt.as_ref());
        if upgs.len() >= spec.upgrade_slots() {
            return Err(format!(
                "{} only supports {} upgrade slot(s) (currently full)",
                current_block,
                spec.upgrade_slots()
            ));
        }
        upgs.push(upgrade_item.to_string());
        self.set_upgrades(pos, upgs.clone());
        if spec.kind.is_limited() {
            let mut st = self.load_limited(pos, spec, nbt.as_ref());
            st.modifiers = stack_modifiers_from(&upgs);
            st.void_enabled = has_void_upgrade(&upgs);
            st.infinity_enabled = has_infinity_upgrade(&upgs);
            self.save_limited(pos, st);
        }
        Ok(format!(
            "Installed {upgrade_item} ({}/{} upgrade slots used)",
            upgs.len(),
            spec.upgrade_slots()
        ))
    }

    fn format_inspect(&self, host: &dyn ServerHost, pos: [i32; 3]) -> String {
        let Some(level) = host.level(host.dimension()) else {
            return "No active level".into();
        };
        let Some(bid) = block_id_at(host, level, pos) else {
            return format!("No block at {}, {}, {}", pos[0], pos[1], pos[2]);
        };
        let nbt = self.read_be_nbt(host, pos);
        let flags = self.flags(pos, nbt.as_ref());
        let packed = self.is_packed(pos, nbt.as_ref());
        let upgs = self.upgrades(pos, nbt.as_ref());

        if let Some(spec) = storage_spec(&bid) {
            if spec.kind.is_limited() {
                let st = self.load_limited(pos, spec, nbt.as_ref());
                let cap = st.slot_capacity(64);
                let fill = st.fill_percent(64);
                let comp = st.comparator_signal(64);
                let summary: Vec<String> = st
                    .slots
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        if s.item_id.is_empty() {
                            format!("[{i}: empty]")
                        } else {
                            format!(
                                "[{i}: {} x{}/{}]{}",
                                s.item_id,
                                s.count,
                                cap,
                                if s.locked { "L" } else { "" }
                            )
                        }
                    })
                    .collect();
                return format!(
                    "{bid} (limited, {} slots, {}/{}, fill={}%, comp={}, packed={}, locked={}, upgs={:?}) {}",
                    spec.slot_count(),
                    upgs.len(),
                    spec.upgrade_slots(),
                    fill,
                    comp,
                    packed,
                    flags.locked,
                    upgs,
                    summary.join(" ")
                );
            }
            return format!(
                "{bid} ({} slots, {}/{} upgrades, packed={}, locked={}, count_vis={}, tier_vis={}, fill_vis={}, upgs={:?})",
                spec.slot_count(),
                upgs.len(),
                spec.upgrade_slots(),
                packed,
                flags.locked,
                flags.show_count,
                flags.show_tier,
                flags.show_fill_level,
                upgs
            );
        }

        if bid == "sophisticatedstorage:controller" {
            let scan = self.scan_network_at(host, pos);
            return format!(
                "{bid} (range={CONTROLLER_RANGE_DEFAULT}, storages={}, connectors={}, links={}, io={})",
                scan.storages.len(),
                scan.connectors.len(),
                scan.links.len(),
                scan.io_blocks.len()
            );
        }

        format!("{bid} at {}, {}, {}", pos[0], pos[1], pos[2])
    }
}

/// Main mod struct implementing Horizon `Hooks`.
#[derive(Default)]
pub struct Sophisticatedstorage {
    s: Arc<State>,
}

/// Full container helper: every face exposes every slot.
fn open_container(slots: usize) -> ModContainer {
    let all: Vec<usize> = (0..slots).collect();
    ModContainer { facing: Some("facing".into()),
        slots,
        faces: [all.clone(), all.clone(), all.clone(), all.clone(), all.clone(), all.clone()],
        inputs: all.clone(),
        outputs: all,
        menu: None,
    }
}

/// Standard barrels / chests / shulker boxes block-entity Part.
struct StorageBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for StorageBePart {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        self.on_use(host, event.click.pos, event.click.player)
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        if let Some(stack) = event.click.stack {
            let iid = item_id(host, stack);
            if iid.starts_with("sophisticatedstorage:")
                && (parse_upgrade_kind(iid).is_some()
                    || rules::parse_tier_upgrade(iid).is_some()
                    || packing_tape_max_uses(iid).is_some()
                    || matches!(
                        iid,
                        "sophisticatedstorage:storage_tool"
                            | "sophisticatedstorage:debug_tool"
                            | "sophisticatedstorage:paintbrush"
                    ))
            {
                return None;
            }
        }
        self.on_use(host, event.click.pos, event.click.player)
    }
}

impl StorageBePart {
    fn on_use(&self, host: &mut dyn ServerHost, pos: [i32; 3], player: u128) -> Option<InteractionResult> {
        let level = host.level(host.dimension())?;
        let bid = block_id_at(host, level, pos)?;
        let nbt = self.0.read_be_nbt(host, pos);
        if self.0.is_packed(pos, nbt.as_ref()) {
            tell(host, player, "This storage is packed with tape! Right-click with Packing Tape to unpack.");
            return Some(InteractionResult::SuccessServer);
        }
        self.0.open_storage_menu(host, player, pos, &bid, 0);
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for StorageBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let mut changed = self.0.flush_dirty_into(pos, &mut event.entity.nbt);

        let Some(level) = host.level(host.dimension()) else {
            *event.reply = if changed { BlockEntityTickReply::Changed } else { BlockEntityTickReply::Unchanged };
            return;
        };
        let Some(bid) = block_id_at(host, level, pos) else {
            *event.reply = if changed { BlockEntityTickReply::Changed } else { BlockEntityTickReply::Unchanged };
            return;
        };
        let Some(spec) = storage_spec(&bid) else {
            *event.reply = if changed { BlockEntityTickReply::Changed } else { BlockEntityTickReply::Unchanged };
            return;
        };

        let upgs = self.0.upgrades(pos, Some(&event.entity.nbt));
        if let Some(hcfg) = hopper_config(&upgs) {
            let cd = nbt_int(&event.entity.nbt, NBT_HOPPER_CD).unwrap_or(0).max(0) as u32;
            if cd > 0 {
                event.entity.nbt.insert(NBT_HOPPER_CD.into(), Tag::Int((cd - 1) as i32));
                changed = true;
            } else {
                event.entity.nbt.insert(NBT_HOPPER_CD.into(), Tag::Int(hcfg.cooldown_ticks as i32));
                changed = true;
                let below = [pos[0], pos[1] - 1, pos[2]];
                let mut moved = 0u32;
                for slot in 0..spec.slot_count() {
                    if moved >= hcfg.items_per_op {
                        break;
                    }
                    let take_count = hcfg.items_per_op - moved;
                    if let Some(extracted) = extract_block(host, level, pos, Direction::Down, slot, take_count) {
                        let got = extracted.count();
                        if let Some(leftover) = insert_block(host, level, below, Direction::Up, extracted) {
                            let returned = leftover.count();
                            let _ = insert_block(host, level, pos, Direction::Up, leftover);
                            moved += got.saturating_sub(returned);
                        } else {
                            moved += got;
                        }
                    }
                }
            }
        }

        *event.reply = if changed {
            BlockEntityTickReply::Changed
        } else {
            BlockEntityTickReply::Unchanged
        };
    }
}

/// Limited Barrels I–IV block-entity Part (virtual bulk storage).
struct LimitedBarrelBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for LimitedBarrelBePart {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let level = host.level(host.dimension())?;
        let bid = block_id_at(host, level, pos)?;
        let spec = storage_spec(&bid)?;
        let nbt = self.0.read_be_nbt(host, pos);
        let mut st = self.0.load_limited(pos, spec, nbt.as_ref());

        let slot_idx = st.slots.iter().position(|s| s.count > 0);
        if let Some(idx) = slot_idx
            && let Some(out) = st.withdraw(idx, 64)
        {
            if let Some(stack) = make_stack(host, &out.item_id, out.taken as u32) {
                let _ = game::give_player(host, player, stack);
            }
            self.0.save_limited(pos, st);
            tell(host, player, format!("Withdrew {} x{}", out.item_id, out.taken));
        } else {
            let msg = self.0.format_inspect(host, pos);
            tell(host, player, msg);
        }
        Some(InteractionResult::SuccessServer)
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        let iid = item_id(host, stack).to_string();
        if iid.starts_with("sophisticatedstorage:")
            && (parse_upgrade_kind(&iid).is_some()
                || rules::parse_tier_upgrade(&iid).is_some()
                || packing_tape_max_uses(&iid).is_some()
                || matches!(
                    iid.as_str(),
                    "sophisticatedstorage:storage_tool"
                        | "sophisticatedstorage:debug_tool"
                        | "sophisticatedstorage:paintbrush"
                ))
        {
            return None;
        }
        let pos = event.click.pos;
        let player = event.click.player;
        let level = host.level(host.dimension())?;
        let bid = block_id_at(host, level, pos)?;
        let spec = storage_spec(&bid)?;
        let nbt = self.0.read_be_nbt(host, pos);
        let mut st = self.0.load_limited(pos, spec, nbt.as_ref());
        let outcome = st.deposit(&iid, stack.count() as i64, 64);
        if outcome.accepted > 0 || outcome.voided > 0 {
            self.0.save_limited(pos, st.clone());
            tell(
                host,
                player,
                format!(
                    "Stored {} x{} (voided {}, fill {}%)",
                    iid,
                    outcome.accepted,
                    outcome.voided,
                    st.fill_percent(64)
                ),
            );
        } else {
            tell(host, player, "Limited barrel is full or locked to another item.");
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for LimitedBarrelBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let changed = self.0.flush_dirty_into(event.pos, &mut event.entity.nbt);
        *event.reply = if changed {
            BlockEntityTickReply::Changed
        } else {
            BlockEntityTickReply::Unchanged
        };
    }
}

/// Storage Controller block-entity Part.
struct ControllerBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ControllerBePart {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let scan = self.0.scan_network_at(host, event.click.pos);
        tell(
            host,
            event.click.player,
            format!(
                "Storage Controller [range={CONTROLLER_RANGE_DEFAULT}]: {} storages, {} connectors, {} links, {} IO",
                scan.storages.len(),
                scan.connectors.len(),
                scan.links.len(),
                scan.io_blocks.len()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        if let Some(stack) = event.click.stack {
            let iid = item_id(host, stack);
            if matches!(iid, "sophisticatedstorage:storage_tool" | "sophisticatedstorage:debug_tool") {
                return None;
            }
        }
        let scan = self.0.scan_network_at(host, event.click.pos);
        tell(
            host,
            event.click.player,
            format!(
                "Storage Controller [range={CONTROLLER_RANGE_DEFAULT}]: {} storages, {} connectors, {} links, {} IO",
                scan.storages.len(),
                scan.connectors.len(),
                scan.links.len(),
                scan.io_blocks.len()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ControllerBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

/// Passive network nodes (`*_storage_connector`, `storage_link`, `storage_io`, `storage_input`, `storage_output`, `decoration_table`).
struct NodeBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for NodeBePart {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let info = self.0.format_inspect(host, event.click.pos);
        tell(host, event.click.player, info);
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for NodeBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

/// Tier upgrade items (Basic + 15 material transitions).
struct TierUpgradeItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for TierUpgradeItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let iid = item_id(host, event.stack).to_string();
        match self.0.apply_upgrade_at(host, event.pos, &iid) {
            Ok(msg) => {
                tell(host, event.player, msg);
                Some(InteractionResult::SuccessServer)
            }
            Err(err) => {
                tell(host, event.player, err);
                None
            }
        }
    }
}

/// Storage Tool item Part: Link / Lock / Toggle 5 Display Flags.
struct StorageToolItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for StorageToolItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let bid = block_id_at(host, level, event.pos)?;
        let player = event.player;
        let mode = self.0.tool_mode(player);

        if mode == StorageToolMode::Link {
            if bid == "sophisticatedstorage:controller" {
                lock(&self.0.selected_controller).insert(player, event.pos);
                tell(
                    host,
                    player,
                    format!(
                        "Selected Storage Controller at {}, {}, {}",
                        event.pos[0], event.pos[1], event.pos[2]
                    ),
                );
                return Some(InteractionResult::SuccessServer);
            }
            if storage_spec(&bid).is_some() || is_network_node(&bid) {
                let ctrl = lock(&self.0.selected_controller).get(&player).copied();
                if let Some(ctrl_pos) = ctrl {
                    let linked = self.0.toggle_manual_link(ctrl_pos, event.pos);
                    tell(
                        host,
                        player,
                        if linked {
                            format!(
                                "Linked {bid} to controller at {}, {}, {}",
                                ctrl_pos[0], ctrl_pos[1], ctrl_pos[2]
                            )
                        } else {
                            format!("Unlinked {bid} from controller")
                        },
                    );
                    return Some(InteractionResult::SuccessServer);
                }
                tell(host, player, "Right-click a Storage Controller first while in Link mode.");
                return Some(InteractionResult::SuccessServer);
            }
            return None;
        }

        if storage_spec(&bid).is_none() {
            return None;
        }
        let nbt = self.0.read_be_nbt(host, event.pos);
        let mut flags = self.0.flags(event.pos, nbt.as_ref());
        if let Some((name, val)) = flags.apply_tool_mode(mode) {
            self.0.set_flags(event.pos, flags);
            tell(host, player, format!("Storage Tool [{name}] -> {val}"));
            return Some(InteractionResult::SuccessServer);
        }
        None
    }
}

/// Packing Tape / Super Packing Tape item Part (8 / 32 uses).
struct PackingTapeItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PackingTapeItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let bid = block_id_at(host, level, event.pos)?;
        if storage_spec(&bid).is_none() {
            return None;
        }
        let iid = item_id(host, event.stack);
        let max_uses = packing_tape_max_uses(iid)?;
        let nbt = self.0.read_be_nbt(host, event.pos);
        let packed = !self.0.is_packed(event.pos, nbt.as_ref());
        self.0.set_packed(event.pos, packed);
        let remaining = use_packing_tape(event.stack.damage(), max_uses)
            .map(|d| max_uses - d)
            .unwrap_or(0);
        tell(
            host,
            event.player,
            if packed {
                format!("Packed {bid} with tape ({remaining}/{max_uses} uses left)")
            } else {
                format!("Unpacked {bid}")
            },
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// Paintbrush item Part (cycles trim accent tag on storage blocks).
struct PaintbrushItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PaintbrushItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let bid = block_id_at(host, level, event.pos)?;
        if storage_spec(&bid).is_none() {
            return None;
        }
        let cur = lock(&self.0.trim_cache).get(&event.pos).copied().unwrap_or(0);
        let next = (cur + 1) % 16;
        lock(&self.0.trim_cache).insert(event.pos, next);
        self.0.mark_dirty(event.pos);
        tell(host, event.player, format!("Painted {bid} trim accent #{next}"));
        Some(InteractionResult::SuccessServer)
    }
}

/// Debug Tool item Part: prints full block entity inspection summary.
struct DebugToolItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for DebugToolItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let msg = self.0.format_inspect(host, event.pos);
        tell(host, event.player, msg);
        Some(InteractionResult::SuccessServer)
    }
}

const COMMANDS: &[&str] = &[
    "sophisticatedstorage info",
    "sophisticatedstorage tiers",
    "sophisticatedstorage inspect <pos:block_pos>",
    "sophisticatedstorage controller scan <pos:block_pos>",
    "sophisticatedstorage tool mode <mode:word>",
    "sophisticatedstorage upgrade <pos:block_pos> <item:id>",
    "sophisticatedstorage limited deposit <pos:block_pos> <item:id> <count:integer>",
    "sophisticatedstorage limited withdraw <pos:block_pos> <slot:integer> <count:integer>",
    "sophisticatedstorage capacity <tier:word> <slots:integer>",
];

fn arg_pos(cmd: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match cmd.argument(name)? {
        CommandArgumentValue::BlockPos(p) => Some(*p),
        _ => None,
    }
}

fn arg_str(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        _ => None,
    }
}

fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

fn run_command(s: &State, host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation) -> Option<Option<Text>> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&MOD_ID) {
        return None;
    }
    let msg = match words.as_slice() {
        ["sophisticatedstorage", "info"] => format!(
            "Sophisticated Storage (Horizon port): {} blocks, 6 tiers, controller range {CONTROLLER_RANGE_DEFAULT}, 7 tool modes, clean-room Rust rules.",
            rules::ALL_BLOCKS.len()
        ),
        ["sophisticatedstorage", "tiers"] => {
            let lines: Vec<String> = StorageTier::ALL
                .iter()
                .map(|t| format!("{}={}({}u)", t.as_str(), t.inventory_slots(), t.upgrade_slots()))
                .collect();
            format!("Tiers: {}", lines.join(", "))
        }
        ["sophisticatedstorage", "inspect"] => {
            let pos = arg_pos(cmd, "pos")?;
            s.format_inspect(host, pos)
        }
        ["sophisticatedstorage", "controller", "scan"] => {
            let pos = arg_pos(cmd, "pos")?;
            let scan = s.scan_network_at(host, pos);
            format!(
                "Controller scan at {},{},{}: {} storages, {} connectors, {} links, {} io (range={CONTROLLER_RANGE_DEFAULT})",
                pos[0],
                pos[1],
                pos[2],
                scan.storages.len(),
                scan.connectors.len(),
                scan.links.len(),
                scan.io_blocks.len()
            )
        }
        ["sophisticatedstorage", "tool", "mode"] => {
            let mode_str = arg_str(cmd, "mode")?;
            let Some(mode) = StorageToolMode::from_name(&mode_str) else {
                return Some(Some(Text::literal(
                    "Unknown mode. Use: link, lock, count_display, lock_display, tier_display, upgrades_display, fill_level_display",
                )));
            };
            if let CommandSource::Player { player, .. } = source {
                s.set_tool_mode(player.uuid(), mode);
            }
            format!("Storage Tool mode set to {} ({})", mode.as_str(), mode.label())
        }
        ["sophisticatedstorage", "upgrade"] => {
            let pos = arg_pos(cmd, "pos")?;
            let item = arg_str(cmd, "item")?;
            match s.apply_upgrade_at(host, pos, &item) {
                Ok(m) => m,
                Err(e) => format!("Upgrade failed: {e}"),
            }
        }
        ["sophisticatedstorage", "limited", "deposit"] => {
            let pos = arg_pos(cmd, "pos")?;
            let item = arg_str(cmd, "item")?;
            let count = arg_int(cmd, "count")? as i64;
            let Some(level) = host.level(host.dimension()) else {
                return Some(Some(Text::literal("No active level")));
            };
            let Some(bid) = block_id_at(host, level, pos) else {
                return Some(Some(Text::literal("No block at position")));
            };
            let Some(spec) = storage_spec(&bid).filter(|sp| sp.kind.is_limited()) else {
                return Some(Some(Text::literal(format!("{bid} is not a Limited Barrel"))));
            };
            let nbt = s.read_be_nbt(host, pos);
            let mut st = s.load_limited(pos, spec, nbt.as_ref());
            let out = st.deposit(&item, count, 64);
            s.save_limited(pos, st.clone());
            format!(
                "Deposited {item} accepted={} voided={} remainder={} fill={}% comp={}",
                out.accepted,
                out.voided,
                out.remainder,
                st.fill_percent(64),
                st.comparator_signal(64)
            )
        }
        ["sophisticatedstorage", "limited", "withdraw"] => {
            let pos = arg_pos(cmd, "pos")?;
            let slot = arg_int(cmd, "slot")?.max(0) as usize;
            let count = arg_int(cmd, "count")?.max(1) as i64;
            let Some(level) = host.level(host.dimension()) else {
                return Some(Some(Text::literal("No active level")));
            };
            let Some(bid) = block_id_at(host, level, pos) else {
                return Some(Some(Text::literal("No block at position")));
            };
            let Some(spec) = storage_spec(&bid).filter(|sp| sp.kind.is_limited()) else {
                return Some(Some(Text::literal(format!("{bid} is not a Limited Barrel"))));
            };
            let nbt = s.read_be_nbt(host, pos);
            let mut st = s.load_limited(pos, spec, nbt.as_ref());
            match st.withdraw(slot, count) {
                Some(out) => {
                    s.save_limited(pos, st.clone());
                    format!(
                        "Withdrew {} x{} from slot {slot} (fill={}%)",
                        out.item_id,
                        out.taken,
                        st.fill_percent(64)
                    )
                }
                None => format!("Slot {slot} is empty"),
            }
        }
        ["sophisticatedstorage", "capacity"] => {
            let tier_name = arg_str(cmd, "tier")?;
            let slots = arg_int(cmd, "slots")?.clamp(1, 4) as u8;
            let Some(tier) = StorageTier::from_name(&tier_name) else {
                return Some(Some(Text::literal("Unknown tier (wood, copper, iron, gold, diamond, netherite)")));
            };
            let mult = tier.limited_base_multiplier(slots);
            format!(
                "Tier {} Limited Barrel {slots}: base_mult=x{mult} ({} items/slot at 64 stack, {} inventory slots standard)",
                tier.as_str(),
                mult * 64,
                tier.inventory_slots()
            )
        }
        _ => return None,
    };
    Some(Some(Text::literal(msg)))
}

#[mod_api::horizon_mod]
impl Hooks for Sophisticatedstorage {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.s;

        let barrels = [
            "sophisticatedstorage:barrel",
            "sophisticatedstorage:copper_barrel",
            "sophisticatedstorage:iron_barrel",
            "sophisticatedstorage:gold_barrel",
            "sophisticatedstorage:diamond_barrel",
            "sophisticatedstorage:netherite_barrel",
        ];
        let chests = [
            "sophisticatedstorage:chest",
            "sophisticatedstorage:copper_chest",
            "sophisticatedstorage:iron_chest",
            "sophisticatedstorage:gold_chest",
            "sophisticatedstorage:diamond_chest",
            "sophisticatedstorage:netherite_chest",
        ];
        let shulkers = [
            "sophisticatedstorage:shulker_box",
            "sophisticatedstorage:copper_shulker_box",
            "sophisticatedstorage:iron_shulker_box",
            "sophisticatedstorage:gold_shulker_box",
            "sophisticatedstorage:diamond_shulker_box",
            "sophisticatedstorage:netherite_shulker_box",
        ];
        let limited: Vec<&'static str> = rules::ALL_BLOCKS
            .iter()
            .copied()
            .filter(|id| storage_spec(id).is_some_and(|sp| sp.kind.is_limited()))
            .collect();
        let connectors: Vec<&'static str> = rules::ALL_BLOCKS
            .iter()
            .copied()
            .filter(|id| is_connector_block(id))
            .collect();

        let be_barrel = r.block_entity_type("barrel").blocks(&barrels).build();
        let be_chest = r.block_entity_type("chest").blocks(&chests).build();
        let be_shulker = r.block_entity_type("shulker_box").blocks(&shulkers).build();
        let be_limited = r.block_entity_type("limited_barrel").blocks(&limited).build();
        let be_controller = r.block_entity_type("controller").blocks(&["sophisticatedstorage:controller"]).build();
        let be_connector = r.block_entity_type("storage_connector").blocks(&connectors).build();
        let be_link = r.block_entity_type("storage_link").blocks(&["sophisticatedstorage:storage_link"]).build();
        let be_io = r
            .block_entity_type("storage_io")
            .blocks(&[
                "sophisticatedstorage:storage_io",
                "sophisticatedstorage:storage_input",
                "sophisticatedstorage:storage_output",
            ])
            .build();
        let be_deco = r
            .block_entity_type("decoration_table")
            .blocks(&["sophisticatedstorage:decoration_table"])
            .build();

        // Attach BlockEntityParts ONLY (never double-attach BlockPart for the same struct).
        let _ = r.block_entity_part(&be_barrel, StorageBePart(s.clone()));
        let _ = r.block_entity_part(&be_chest, StorageBePart(s.clone()));
        let _ = r.block_entity_part(&be_shulker, StorageBePart(s.clone()));
        let _ = r.block_entity_part(&be_limited, LimitedBarrelBePart(s.clone()));
        let _ = r.block_entity_part(&be_controller, ControllerBePart(s.clone()));
        let _ = r.block_entity_part(&be_connector, NodeBePart(s.clone()));
        let _ = r.block_entity_part(&be_link, NodeBePart(s.clone()));
        let _ = r.block_entity_part(&be_io, NodeBePart(s.clone()));
        let _ = r.block_entity_part(&be_deco, NodeBePart(s.clone()));

        // Declare ModContainers for all 42 storage blocks with exact slot counts.
        for bid in barrels.into_iter().chain(chests).chain(shulkers).chain(limited) {
            if let Some(spec) = storage_spec(bid) {
                let key = r.block_key(bid);
                r.block_container(&key, open_container(spec.slot_count()));
                if spec.kind.is_shulker() {
                    r.block_container_keeps_contents(&key);
                }
            }
        }

        // Attach ItemParts for tools and tier upgrades (ItemKey passed by value).
        for item in TIER_UPGRADE_ITEMS {
            let key = r.item_key(item);
            let _ = r.item_part(key, TierUpgradeItemPart(s.clone()));
        }
        let tool_key = r.item_key("sophisticatedstorage:storage_tool");
        let _ = r.item_part(tool_key, StorageToolItemPart(s.clone()));
        for tape in ["sophisticatedstorage:packing_tape", "sophisticatedstorage:super_packing_tape"] {
            let key = r.item_key(tape);
            let _ = r.item_part(key, PackingTapeItemPart(s.clone()));
        }
        let brush_key = r.item_key("sophisticatedstorage:paintbrush");
        let _ = r.item_part(brush_key, PaintbrushItemPart(s.clone()));
        let debug_key = r.item_key("sophisticatedstorage:debug_tool");
        let _ = r.item_part(debug_key, DebugToolItemPart(s.clone()));
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                if let Some(line) = line {
                    let _ = host.commands().feedback(line);
                }
                Flow::Cancel
            }
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        let Some(open) = lock(&self.s.open_menus).get(&event.uuid).cloned() else {
            return;
        };
        if open.window != event.window || open.total_slots <= 54 {
            return;
        }
        let total_pages = open.total_slots.div_ceil(rules::PAGE_DATA_SLOTS);
        if event.slot == 45 || event.slot == 53 || event.slot == 49 {
            let next_page = if event.slot == 45 {
                if open.page == 0 { total_pages - 1 } else { open.page - 1 }
            } else if event.slot == 53 {
                (open.page + 1) % total_pages
            } else {
                open.page
            };
            if let Some(level) = host.level(host.dimension())
                && let Some(bid) = block_id_at(host, level, open.pos)
            {
                let _ = self.s.open_storage_menu(host, event.uuid, open.pos, &bid, next_page);
            }
        }
    }

    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        let mut map = lock(&self.s.open_menus);
        if map.get(&event.uuid).is_some_and(|m| m.window == event.window) {
            map.remove(&event.uuid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_all_blocks_containers_and_parts_without_panic() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(Sophisticatedstorage::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(MOD_ID));
            assert_eq!(rules::ALL_BLOCKS.len(), 59);
            assert_eq!(TIER_UPGRADE_ITEMS.len(), 16);
        });
    }

    #[test]
    fn state_display_flags_and_tool_modes_roundtrip() {
        let state = State::default();
        let pos = [10, 64, -5];
        let mut flags = state.flags(pos, None);
        assert!(!flags.locked);
        assert!(flags.show_count);
        assert_eq!(flags.apply_tool_mode(StorageToolMode::Lock), Some(("locked", true)));
        assert_eq!(flags.apply_tool_mode(StorageToolMode::CountDisplay), Some(("show_count", false)));
        state.set_flags(pos, flags);
        assert_eq!(state.flags(pos, None), flags);

        let player = 0x1234_u128;
        assert_eq!(state.tool_mode(player), StorageToolMode::Link);
        state.set_tool_mode(player, StorageToolMode::FillLevelDisplay);
        assert_eq!(state.tool_mode(player), StorageToolMode::FillLevelDisplay);
    }

    #[test]
    fn state_manual_controller_link_toggle() {
        let state = State::default();
        let ctrl = [0, 64, 0];
        let target = [12, 64, 0];
        assert!(state.toggle_manual_link(ctrl, target));
        assert_eq!(state.manual_links(ctrl), vec![target]);
        assert!(!state.toggle_manual_link(ctrl, target));
        assert!(state.manual_links(ctrl).is_empty());
    }

    #[test]
    fn state_limited_barrel_deposit_withdraw_with_stack_and_void_upgrades() {
        let state = State::default();
        let pos = [4, 70, 4];
        let spec = storage_spec("sophisticatedstorage:limited_iron_barrel_1").unwrap();
        state.set_upgrades(
            pos,
            vec![
                "sophisticatedstorage:stack_upgrade_tier_1".into(),
                "sophisticatedstorage:void_upgrade".into(),
            ],
        );
        let mut st = state.load_limited(pos, spec, None);
        // Iron limited barrel I = 64x base * 2x tier1 = 128 stacks = 8192 items!
        assert_eq!(st.slot_capacity(64), 8192);
        let out = st.deposit("minecraft:cobblestone", 9000, 64);
        assert_eq!(out.accepted, 8192);
        assert_eq!(out.voided, 808);
        assert_eq!(out.remainder, 0);
        assert_eq!(st.comparator_signal(64), 15);
        state.save_limited(pos, st);

        let mut loaded = state.load_limited(pos, spec, None);
        let w = loaded.withdraw(0, 64).unwrap();
        assert_eq!(w.item_id, "minecraft:cobblestone");
        assert_eq!(w.taken, 64);
    }

    #[test]
    fn state_dirty_flush_writes_nbt_and_clears_flag() {
        let state = State::default();
        let pos = [2, 64, 2];
        let mut flags = DisplayFlags::default();
        flags.locked = true;
        state.set_flags(pos, flags);
        state.set_packed(pos, true);
        state.set_upgrades(pos, vec!["sophisticatedstorage:hopper_upgrade".into()]);

        let mut nbt = Compound::new();
        assert!(state.flush_dirty_into(pos, &mut nbt));
        assert!(!state.flush_dirty_into(pos, &mut nbt));
        assert_eq!(nbt_int(&nbt, NBT_FLAGS), Some(flags.pack_bits() as i32));
        assert_eq!(nbt_int(&nbt, NBT_PACKED), Some(1));
        assert_eq!(nbt_str(&nbt, NBT_UPGRADES).as_deref(), Some("sophisticatedstorage:hopper_upgrade"));
    }

    #[test]
    fn state_upgrades_roundtrip_and_hopper_config() {
        let state = State::default();
        let pos = [1, 2, 3];
        let upgs = vec![
            "sophisticatedstorage:advanced_hopper_upgrade".to_string(),
            "sophisticatedstorage:stack_upgrade_tier_2".to_string(),
        ];
        state.set_upgrades(pos, upgs.clone());
        let got = state.upgrades(pos, None);
        assert_eq!(got, upgs);
        let h = hopper_config(&got).unwrap();
        assert_eq!(h.cooldown_ticks, 2);
        assert_eq!(h.items_per_op, 4);
        assert_eq!(h.filter_slots, 4);
    }

    #[test]
    fn container_definition_exposes_all_slots() {
        let c = open_container(132);
        assert_eq!(c.slots, 132);
        assert_eq!(c.inputs.len(), 132);
        assert_eq!(c.outputs.len(), 132);
        for f in &c.faces {
            assert_eq!(f.len(), 132);
        }
        assert!(c.slots <= ModContainer::MAX_SLOTS);
    }

    #[test]
    fn commands_list_uses_typed_placeholders() {
        assert!(!COMMANDS.is_empty());
        for usage in COMMANDS {
            assert!(usage.starts_with("sophisticatedstorage "));
            assert!(!usage.contains("<item>"));
            assert!(!usage.contains(":int>"));
            assert!(!usage.contains("<pos>"));
        }
    }

    #[test]
    fn commands_have_no_shadowed_literal_prefixes() {
        let mut literal_seqs: Vec<Vec<&str>> = Vec::new();
        for usage in COMMANDS {
            let lits: Vec<&str> = usage
                .split_whitespace()
                .take_while(|tok| !tok.starts_with('<'))
                .collect();
            literal_seqs.push(lits);
        }
        for (i, a) in literal_seqs.iter().enumerate() {
            for (j, b) in literal_seqs.iter().enumerate() {
                if i == j {
                    continue;
                }
                assert!(
                    !(a.len() < b.len() && b.starts_with(a.as_slice())),
                    "command literal prefix {:?} shadows {:?}",
                    a,
                    b
                );
            }
        }
    }

    #[test]
    fn state_apply_upgrade_and_storage_specs_cover_all_42_containers() {
        let mut containers = 0;
        let mut shulkers = 0;
        for bid in rules::ALL_BLOCKS {
            if let Some(spec) = storage_spec(bid) {
                let c = open_container(spec.slot_count());
                assert_eq!(c.slots, spec.slot_count());
                assert!(c.slots <= ModContainer::MAX_SLOTS);
                containers += 1;
                if spec.kind.is_shulker() {
                    shulkers += 1;
                }
            }
        }
        assert_eq!(containers, 42);
        assert_eq!(shulkers, 6);
    }
}
