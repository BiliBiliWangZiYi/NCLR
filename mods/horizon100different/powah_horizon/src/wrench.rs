//! The Wrench: upstream's `WrenchItem`, `WrenchMode`, the `IWrenchable`
//! halves of `EnergizingOrbBlock`/`EnergizingRodBlock` and `util/Wrench`.
//!
//! Sneak-use in the air (or on a block that takes no click) cycles the mode:
//! config (a cable's side clicked goes to its next transfer type), link (a
//! rod and an orb clicked one after the other are linked, within 4 blocks)
//! and rotate (a Powah block with a facing turns to the next direction that
//! fits). Sneak-use on a Powah energy block or the orb with any
//! `#c:tools/wrench` takes it down into its item (`removeWithWrench`).
//!
//! The mode and the link in progress live in `minecraft:custom_data`
//! (`powah_wrench_mode`, `powah_link_orb_pos`, `powah_link_rod_pos`): the
//! mod's own components don't reach the client here.

use std::sync::OnceLock;

use mod_api::{
    BlockUpdateFlags, ClientHost, Compound, Direction, Host, HostSide, HostTransaction, InteractionResult, ItemKey,
    ItemPart, ItemPlace, ItemStack, LevelRef, ServerHost, Tag, Text, TooltipEvent, UseItemEvent,
};

use crate::energizing::{self, ORB, RANGE};
use crate::ender_cell::{facing, survives};
use crate::items::{CUSTOM_DATA, patch_of};
use crate::screen::tr;

const WRENCH: &str = "powah:wrench";
const MODE_KEY: &str = "powah_wrench_mode";
const LINK_ORB: &str = "powah_link_orb_pos";
const LINK_ROD: &str = "powah_link_rod_pos";
/// `WrenchMode`, in order.
const MODES: [&str; 3] = ["config", "link", "rotate"];
const CONFIG: usize = 0;
const LINK: usize = 1;
const ROTATE: usize = 2;

static KEY: OnceLock<ItemKey> = OnceLock::new();

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar) {
    let key = registrar.item_key(WRENCH);
    let _ = KEY.set(key);
    registrar.item_part(key, Wrench);
}

fn custom(stack: &ItemStack) -> Compound {
    match patch_of(stack).get(&CUSTOM_DATA.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

/// `getWrenchMode`: config when none is set.
fn mode(stack: &ItemStack) -> usize {
    match custom(stack).get(&MODE_KEY.into()) {
        Some(Tag::String(s)) => MODES.iter().position(|m| *m == s.to_string_lossy()).unwrap_or(CONFIG),
        _ => CONFIG,
    }
}

fn read_pos(custom: &Compound, key: &str) -> Option<[i32; 3]> {
    match custom.get(&key.into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

/// Edits the `custom_data` of the stack in `hand`.
fn edit_custom(host: &mut dyn ServerHost, player: u128, hand: mod_api::Hand, edit: impl FnOnce(&mut Compound)) {
    let place = ItemPlace::PlayerHand { player, hand };
    let mut edit = Some(edit);
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        let ok = place.edit(host, tx, |stack| {
            let mut patch = patch_of(stack);
            let mut custom = match patch.get(&CUSTOM_DATA.into()) {
                Some(Tag::Compound(c)) => c.clone(),
                _ => Compound::new(),
            };
            if let Some(edit) = edit.take() {
                edit(&mut custom);
            }
            if custom.is_empty() {
                patch.remove(&CUSTOM_DATA.into());
            } else {
                patch.insert(CUSTOM_DATA.into(), Tag::Compound(custom));
            }
            let _ = stack.set_components(patch);
        });
        if ok { Ok(()) } else { Err(()) }
    });
}

fn sneaking(host: &dyn Host, player: mod_api::PlayerRef) -> bool {
    player.entity().is_crouching(host).unwrap_or(false)
}

fn overlay(host: &mut dyn ServerHost, player: u128, text: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, text);
    }
}

fn styled(key: &str, color: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.to_owned());
    Text::translate(key, Vec::new()).with_style(style)
}

/// `Info.powah.wrench.mode` with the mode in yellow.
fn mode_text(mode: usize) -> Text {
    Text::translate("info.powah.wrench.mode", vec![styled(&format!("info.powah.wrench.mode.{}", MODES[mode]), "yellow")])
}

/// Whether the local player holds a Wrench in link mode (the rods then show
/// their beams, `EnergizingRodRenderer`).
pub(crate) fn link_mode_held(host: &dyn ClientHost) -> bool {
    let Some(key) = KEY.get().copied() else {
        return false;
    };
    let base: &dyn Host = host;
    let Some(player) = host.local_player() else {
        return false;
    };
    let Some(living) = base.living(player.entity()) else {
        return false;
    };
    [mod_api::Hand::Main, mod_api::Hand::Off]
        .into_iter()
        .filter_map(|hand| living.hand_item(base, hand))
        .any(|s| s.item() == key && mode(&s) == LINK)
}

fn block_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    host.block_state_string(state)
}

fn block_id(state: &str) -> &str {
    state.split('[').next().unwrap_or_default()
}

/// `(int) V3d.from(a).distance(b) <= energizing_range`.
fn in_range(a: [i32; 3], b: [i32; 3]) -> bool {
    let d: f64 = (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    d as i32 <= RANGE
}

struct Wrench;

#[mod_api::horizon_part]
impl ItemPart for Wrench {
    /// `WrenchItem.use`: sneaking, the next mode.
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        if !sneaking(&*host, player) {
            return None;
        }
        let next = (mode(event.stack) + 1) % MODES.len();
        edit_custom(host, event.player, event.hand, |custom| {
            custom.insert(MODE_KEY.into(), Tag::String(MODES[next].into()));
        });
        overlay(host, event.player, mode_text(next));
        Some(InteractionResult::Success)
    }

    /// `WrenchItem.onItemUseFirst`.
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        if sneaking(&*host, player) {
            return None;
        }
        let level = player.level(&*host)?;
        let pos = click.pos;
        let state = block_at(&*host, level, pos)?;
        let block = block_id(&state).to_owned();
        let mode = mode(event.stack);
        // `IWrenchable.onWrench`: the rod and the orb, in link mode.
        if mode == LINK && (energizing::is_rod(&block) || block == ORB) {
            link_click(host, level, click, event.stack, &block);
            return Some(InteractionResult::Success);
        }
        if mode == CONFIG && crate::cable::wrench_side(host, level, pos, click.hit.point) {
            return Some(InteractionResult::Success);
        }
        if mode == ROTATE && rotate(host, level, pos, &state) {
            return Some(InteractionResult::Success);
        }
        None
    }

    /// `WrenchItem.appendHoverText`.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let m = mode(event.stack);
        let name = tr(host, &format!("info.powah.wrench.mode.{}", MODES[m]), MODES[m]);
        let line = tr(host, "info.powah.wrench.mode", "Mode: %s").replacen("%s", &format!("§e{name}§r"), 1);
        event.lines.push((Text::literal(line), u32::MAX));
    }
}

/// `EnergizingRodBlock.onWrench`/`EnergizingOrbBlock.onWrench`: the first
/// click keeps the block's position on the Wrench, the second (on the other
/// kind) links them when in range.
fn link_click(host: &mut dyn ServerHost, level: LevelRef, click: &mod_api::BlockClick<'_>, stack: &ItemStack, block: &str) {
    let pos = click.pos;
    let rod_clicked = energizing::is_rod(block);
    let (other_key, own_key) = if rod_clicked { (LINK_ORB, LINK_ROD) } else { (LINK_ROD, LINK_ORB) };
    let custom = custom(stack);
    match read_pos(&custom, other_key) {
        Some(other) => {
            let other_ok = block_at(&*host, level, other).is_some_and(|s| {
                let id = block_id(&s);
                if rod_clicked { id == ORB } else { energizing::is_rod(id) }
            }) && host.block_entity(level, other).is_some();
            if other_ok {
                if in_range(other, pos) {
                    let (rod, orb) = if rod_clicked { (pos, other) } else { (other, pos) };
                    energizing::link(host, level, rod, orb);
                    overlay(host, click.player, styled("chat.powah.wrench.link.done", "gold"));
                } else {
                    overlay(host, click.player, styled("chat.powah.wrench.link.fail", "red"));
                }
            }
            edit_custom(host, click.player, click.hand, |c| {
                c.remove(&other_key.into());
            });
        }
        None => {
            edit_custom(host, click.player, click.hand, |c| {
                c.insert(own_key.into(), Tag::IntArray(pos.to_vec()));
            });
            overlay(host, click.player, styled("chat.powah.wrench.link.start", "yellow"));
        }
    }
}

/// Blocks with a facing upstream (`getFacing`): only sideways, or all six.
fn facings(block: &str) -> Option<&'static [Direction]> {
    const HORIZONTAL: [Direction; 4] = [Direction::North, Direction::South, Direction::West, Direction::East];
    if ["powah:furnator_", "powah:magmator_", "powah:energy_discharger_"].iter().any(|p| block.starts_with(p)) {
        return Some(&HORIZONTAL);
    }
    let all = block == ORB
        || energizing::is_rod(block)
        || block.starts_with("powah:ender_gate_")
        || block.starts_with("powah:energy_hopper_");
    all.then_some(&Direction::ALL)
}

/// `WrenchItem.rotateState`: the next direction (in `Direction` order) the
/// block takes and survives in; a sound when it turned.
fn rotate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: &str) -> bool {
    let block = block_id(state);
    let Some(allowed) = facings(block) else {
        return false;
    };
    let Some(current) = level.block_state(&*host, pos).and_then(|s| facing(&*host, s)) else {
        return false;
    };
    let index = |d: Direction| Direction::ALL.iter().position(|x| *x == d).unwrap_or(0);
    let attached = energizing::is_rod(block) || block.starts_with("powah:ender_gate_");
    let mut rotated = Direction::ALL[(index(current) + 1) % 6];
    let current_name = format!("facing={}", crate::screen::SIDE_NAMES[index(current)]);
    loop {
        if rotated == current {
            return false;
        }
        let name = format!("facing={}", crate::screen::SIDE_NAMES[index(rotated)]);
        let candidate = host.block_state_id(&state.replace(&current_name, &name));
        if let Some(new_state) = candidate
            && allowed.contains(&rotated)
            && (!attached || survives(host, level, pos, rotated))
        {
            let _ = level.set_block(host, pos, new_state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
            let _ = level.play_sound(host, "minecraft:block.metal.place", at, mod_api::SoundSource::Blocks, 1.0, 1.0);
            return true;
        }
        rotated = Direction::ALL[(index(rotated) + 1) % 6];
    }
}

/// `Wrench.removeWithWrench` (the `RightClickBlock` listener): sneaking with
/// any `#c:tools/wrench` on a Powah energy block or the orb takes it down; its
/// item (with its energy) drops unless in creative.
pub(crate) fn right_click_block(host: HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> mod_api::Flow {
    if *event.use_block == mod_api::TriState::False {
        return mod_api::Flow::Continue;
    }
    let HostSide::Server(host) = host else {
        return mod_api::Flow::Continue;
    };
    let click = event.click;
    let Some(stack) = click.stack else {
        return mod_api::Flow::Continue;
    };
    if !is_wrench(&*host, stack) {
        return mod_api::Flow::Continue;
    }
    let Some(player) = host.player(click.player) else {
        return mod_api::Flow::Continue;
    };
    if player.is_spectator(&*host).unwrap_or(false) || !sneaking(&*host, player) {
        return mod_api::Flow::Continue;
    }
    let Some(level) = player.level(&*host) else {
        return mod_api::Flow::Continue;
    };
    let pos = click.pos;
    let Some(state) = block_at(&*host, level, pos) else {
        return mod_api::Flow::Continue;
    };
    let block = block_id(&state).to_owned();
    if !crate::energy_block::is_energy_block(&block) && block != ORB {
        return mod_api::Flow::Continue;
    }
    let data = host.block_entity(level, pos).and_then(|e| e.data(&*host));
    let creative = player.is_creative(&*host).unwrap_or(false);
    let drop = if creative {
        None
    } else if block == ORB {
        ORB_ITEM.get().map(|k| ItemStack::of(*k))
    } else {
        crate::energy_block::stored_stack(&state, data)
    };
    let Some(air) = host.block_state_id("minecraft:air") else {
        return mod_api::Flow::Continue;
    };
    let _ = level.set_block(host, pos, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    if let Some(stack) = drop {
        let _ = level.pop_resource(host, pos, stack);
    }
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let _ = level.play_sound(host, "minecraft:block.metal.break", at, mod_api::SoundSource::Blocks, 1.0, 0.8);
    *event.cancellation_result = InteractionResult::Success;
    mod_api::Flow::Cancel
}

static ORB_ITEM: OnceLock<ItemKey> = OnceLock::new();

pub(crate) fn declare_orb_item(registrar: &mut dyn mod_api::Registrar) {
    let _ = ORB_ITEM.set(registrar.item_key(ORB));
}

fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    if KEY.get().is_some_and(|k| *k == stack.item()) {
        return true;
    }
    let Ok(id) = mod_api::Identifier::parse("c:tools/wrench") else {
        return false;
    };
    host.tags().key(&id).and_then(|key| host.tags().is_in_tag(stack.item(), key)).unwrap_or(false)
}
