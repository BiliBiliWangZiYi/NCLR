//! The Solar Panel: upstream's `SolarBlock`, `SolarBlockEntity`,
//! `SolarMenu`, `SolarScreen` and the Lens of Ender's use on it, seven tiers.
//!
//! A one-pixel-thick generator that makes its tier's passive generation
//! every tick while it sees the sky (checked every 40 ticks) or holds a Lens
//! of Ender, in a dimension with sky light while the sky darkens less than 4,
//! and redstone allows. Its energy is only on its bottom face
//! (`isEnergyPresent`). Panels side by side join: a side touching another
//! panel of the same tier drops its frame.

use std::sync::OnceLock;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockState, ClientHost,
    Compound, Direction, ENERGY, EnergyHandler, Host, HostTransaction, InteractionResult, ItemKey, ItemPlace, ItemStack, LevelHost,
    MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent,
    ServerHost, Tag, UseItemOnEvent,
};

use crate::compat;
use crate::energy_block;
use crate::machine::{self, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, unpack45};
use crate::screen::{self, Layout, TEXT, Tex};
use crate::tier::{GENERATOR_CAPACITY, GENERATOR_TRANSFER, NORMAL, PASSIVE_PRODUCTION, TIERS};

const SLOTS: usize = 1;
const CAN_SEE_SKY: &str = "can_see_sky";
const HAS_LENS: &str = "has_lens_of_ender";
const LENS: &str = "powah:lens_of_ender";

/// `data/powah/horizon/menu/solar_panel_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA;

const BG: Tex = Tex::new("powah:gui/container/wide_energy", 176.0, 141.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new("powah:gui/container/wide_energy", 164.0, 37.0, 0.0, 141.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

static LENS_KEY: OnceLock<ItemKey> = OnceLock::new();

fn block_id(tier: usize) -> String {
    format!("powah:solar_panel_{}", TIERS[tier])
}

fn spec(tier: usize) -> Spec {
    Spec {
        capacity: GENERATOR_CAPACITY.get(tier),
        transfer: GENERATOR_TRANSFER.get(tier),
        transfer_type: EXTRACT,
        creative: false,
        redstone_gates_io: false,
        down_only: true,
    }
}

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext) {
    let _ = LENS_KEY.set(registrar.item_key(LENS));
    for tier in 0..NORMAL {
        let id = block_id(tier);
        let key = registrar.block_key(&id);
        registrar.block_container(
            &key,
            compat::container(SLOTS, vec![0], vec![0], vec![0], Some(id.clone())),
        );
        let s = spec(tier);
        // `isEnergyPresent`: the bottom face only (and internal queries).
        let present = |asked: &compat::Asked<'_>| matches!(asked.side, None | Some(Direction::Down)).then_some(());
        compat::provide(registrar, &ENERGY, &key, false, present, move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, SolarBlock);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, SolarPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, Some(PASSIVE_PRODUCTION.get(tier)));
    }
}

const HORIZONTAL: [(Direction, &str); 4] =
    [(Direction::North, "north"), (Direction::South, "south"), (Direction::West, "west"), (Direction::East, "east")];

fn offset(pos: [i32; 3], dir: Direction) -> [i32; 3] {
    let [dx, dy, dz] = dir.normal();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// `SolarBlock`: the frame state (`createState`/`updateShape`) and the
/// Lens of Ender (`LensOfEnderItem.onItemUseFirst`).
struct SolarBlock;

#[mod_api::horizon_part]
impl mod_api::BlockPart for SolarBlock {
    /// `createState`: a side shows its frame unless the same panel is there.
    fn state_for_placement(
        &self,
        host: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let own = host.state_block(event.state)?.to_owned();
        let p = event.context.pos;
        let pos = [p.x, p.y, p.z];
        let mut state = event.state;
        for (dir, name) in HORIZONTAL {
            let joined = host.block_state(offset(pos, dir)).and_then(|s| host.state_block(s)) == Some(own.as_str());
            state = host.state_with_property(state, name, if joined { "false" } else { "true" })?;
        }
        Some(Some(state))
    }

    fn update_shape(&self, host: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        let (_, name) = HORIZONTAL.into_iter().find(|(d, _)| *d == event.direction)?;
        let own = host.state_block(event.state)?.to_owned();
        let joined = host.state_block(event.neighbour) == Some(own.as_str());
        host.state_with_property(event.state, name, if joined { "false" } else { "true" })
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let lens = *LENS_KEY.get()?;
        if click.stack.map(|s| s.item()) != Some(lens) {
            return None;
        }
        let level = host.level(host.dimension())?;
        let entity = host.block_entity(level, click.pos)?;
        let saved = Tag::Compound(entity.data(&*host)?);
        if matches!(saved.get(HAS_LENS), Some(Tag::Byte(b)) if *b != 0) {
            return None;
        }
        let _ = entity.merge_data(host, Compound::from([(HAS_LENS.into(), Tag::Byte(1))]));
        let creative = host.player(click.player).and_then(|p| p.is_creative(&*host)) == Some(true);
        if !creative {
            let place = ItemPlace::PlayerHand { player: click.player, hand: click.hand };
            let _ = host.transaction(|host, tx| -> Result<(), ()> {
                let resource = place.resource(host).ok_or(())?;
                if place.extract(host, tx, &resource, 1) == 1 { Ok(()) } else { Err(()) }
            });
        }
        Some(InteractionResult::Success)
    }
}

struct SolarPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl BlockEntityPart for SolarPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let spec = spec(self.tier);
        let pos = event.pos;
        let e = &mut *event.entity;
        if e.items.len() != SLOTS {
            e.items.resize(SLOTS, None);
        }
        let before_items = e.items.clone();
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        let Some(level) = host.level(host.dimension()) else {
            return;
        };

        let mut energy = machine::energy(&saved, &spec);
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }

        // `postTick`: charge and push first, then generate.
        energy -= machine::charge_items(host, &mut e.items, 0..SLOTS, spec.transfer, energy);
        machine::extract_from_sides(host, level, pos, &saved, &spec, &mut energy);
        if machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved)) {
            let has_lens = matches!(saved.get(HAS_LENS), Some(Tag::Byte(b)) if *b != 0);
            if !has_lens && level.game_time(&*host).unwrap_or(0) % 40 == 0 {
                let above = [pos[0], pos[1] + 1, pos[2]];
                let sees = level.can_see_sky(&*host, above) == Some(true);
                machine::put(&mut saved, CAN_SEE_SKY, Tag::Byte(i8::from(sees)));
            }
            let can_see_sky = matches!(saved.get(CAN_SEE_SKY), Some(Tag::Byte(b)) if *b != 0);
            if energy < spec.capacity && (can_see_sky || has_lens) {
                let sky_light = level.dimension_type(&*host).is_some_and(|t| t.has_skylight);
                let darken = level.get_sky_darken(&*host).unwrap_or(15);
                if sky_light && darken < 4 {
                    energy += (spec.capacity - energy).min(PASSIVE_PRODUCTION.get(self.tier));
                }
            }
        }
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));

        let data = machine::base_data(&saved, &spec, energy);
        let changed = saved != original || e.items != before_items || e.data != data;
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
        e.data = data;
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// `preRemoveSideEffects`: the lens comes back out.
    fn pre_remove_side_effects(&self, _host: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::PreRemoveSideEffectsEvent<'_>) {
        let has_lens = matches!(event.entity.nbt.get(&HAS_LENS.into()), Some(Tag::Byte(b)) if *b != 0);
        if has_lens && let Some(lens) = LENS_KEY.get() {
            event.drops.push(ItemStack::of(*lens));
        }
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let spec = spec(self.tier);
        let e = &mut *event.entity;
        let mut saved = Tag::Compound(e.nbt.clone());
        if !machine::menu_button(&mut saved, &spec, event.context.id) {
            return;
        }
        let energy = machine::energy(&saved, &spec);
        e.data = machine::base_data(&saved, &spec, energy);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 141.0,
            // `SolarMenu` shows no slot of its own; the inventory at (8, 59).
            slots: vec![None],
            inventory_x: 8.0,
            inventory_y: 59.0,
            own_background: true,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let origin = event.origin;
        let data = event.data;
        let draw = &mut *event.draw;
        let o = |x: f32, y: f32| [origin[0] + x, origin[1] + y];
        BG.draw(draw, origin);
        LAYOUT.draw(draw, origin, data);
        let stored = unpack45(data, D_STORED);
        let capacity = unpack45(data, D_CAPACITY);
        let fill = if capacity > 0 { stored as f32 / capacity as f32 } else { 0.0 };
        GAUGE.draw_scalable_w(draw, fill, o(6.0, 6.0));
        screen::draw_title(host, draw, origin, 176.0, event.block);
        let line = format!("{}/{} FE", screen::add_commas(stored), screen::num_format(capacity));
        draw.text(&line, o(12.0, 13.0), TEXT, false);
        let rate = format!("{} FE/t", screen::num_format(unpack45(data, D_TRANSFER)));
        draw.text(&rate, o(12.0, 27.0), TEXT, false);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        LAYOUT.click(event.at)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if let Some(lines) = LAYOUT.tooltip(host, event.at, event.data) {
            event.lines.extend(lines);
        }
    }
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for SolarPart {}
