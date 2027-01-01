//! The refinery (`TileRefinery`, `RenderRefinery`, `GuiRefinery`).

use super::{facing, is_pipe, is_wrench, label, mj, named, pipe_filters};
use bc::Direction;
use bc::energy::engine::in_container;
use bc::oil::refinery::{Refinery, TANK_MB, TANK_OFFSETS, magnet_model, magnet_offsets};
use mod_api::fluid_util::{first_stack_contained, interact_with_fluid_handler};
use mod_api::*;
use rekkit_hooks::model_box::{ModelBox, block_box};
use rekkit_hooks::page::{LABEL, Page, fluid_sprite};
use rekkit_hooks::{Game, machine};

const REFINERY: &str = "buildrust:refinery";
/// What the clients draw, and when that was.
const SHOWN: &str = "shown";
const AT: &str = "at";
/// `updateNetworkTime.markTimeIfDelay(2 * updateFactor)`.
const SHOW_EVERY: i64 = 20;
const SIZE: [f32; 2] = [175.0, 207.0];
const WHITE: u32 = 0x00FF_FFFF;
/// The two filters and what they make.
const CELLS: [[f32; 2]; 3] = [[38.0, 54.0], [126.0, 54.0], [82.0, 54.0]];

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(REFINERY);
    let entity = r.block_entity_type("refinery").blocks(&["refinery"]);
    let entity = entity.build();
    if let Err(error) = r.block_entity_part(&entity, RefineryBlock) {
        log::error!("{REFINERY}: {error:?}");
    }
    mj::receives(r, &entity);
    let mut own = ModFluidTanks::default();
    own.tanks = vec![TANK_MB as i32; 3];
    own.inputs = vec![0, 1];
    own.outputs = vec![2];
    own.faces = std::array::from_fn(|_| vec![0, 1, 2]);
    r.block_fluids(&block, own);
    r.block_entity_capability_before_game(&FLUIDS, &entity, |_, at| {
        at.side?;
        Some(Box::new(Filtered(at)))
    });
    // Only there to open the screen: its filters are fluids, not items.
    r.block_container(
        &block,
        ModContainer {
            facing: None,
            slots: 9,
            menu: Some("buildrust:generic_9x1".into()),
            inputs: Vec::new(),
            outputs: Vec::new(),
            faces: std::array::from_fn(|_| Vec::new()),
        },
    );
}

/// Its tanks, the first two behind their filters.
struct Filtered(BlockSide);

impl Filtered {
    fn own(
        &self,
        host: &mut dyn ServerHost,
    ) -> Option<Capability<dyn ResourceHandler<FluidResource>>> {
        self.0.level.capability(host, &FLUIDS, self.0.pos, None)
    }
}

impl ResourceHandler<FluidResource> for Filtered {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        3
    }

    fn resource(&self, host: &mut dyn ServerHost, tank: usize) -> Option<FluidResource> {
        self.own(host)?.resource(host, tank)
    }

    fn amount(&self, host: &mut dyn ServerHost, tank: usize) -> u32 {
        self.own(host).map_or(0, |own| own.amount(host, tank))
    }

    fn capacity(&self, host: &mut dyn ServerHost, tank: usize, fluid: &FluidResource) -> u32 {
        let own = self.own(host);
        own.map_or(0, |own| own.capacity(host, tank, fluid))
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        tank: usize,
        fluid: &FluidResource,
        amount: u32,
    ) -> u32 {
        let key = fluid.fluid().key();
        let id = key.map_or_else(String::new, |key| key.id(&*host));
        let entity = host.block_entity(self.0.level, self.0.pos);
        let state = entity.and_then(|entity| machine::load::<Refinery>(&entity.data(&*host)?));
        if tank > 1 || !state.unwrap_or_default().takes(tank, &id) {
            return 0;
        }
        let own = self.own(host);
        own.map_or(0, |own| own.insert(host, tx, tank, fluid, amount))
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        tank: usize,
        fluid: &FluidResource,
        amount: u32,
    ) -> u32 {
        let own = self.own(host).filter(|_| tank == 2);
        own.map_or(0, |own| own.extract(host, tx, tank, fluid, amount))
    }
}

struct RefineryBlock;

#[mod_api::horizon_part]
impl BlockPart for RefineryBlock {
    /// A wrench turns it, a full bucket fills it, anything else opens its screen.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let (click, held) = (event.click, event.click.stack?);
        let mut game = Game::new(host)?.with_player(click.player, Some(held));
        let id = game.item_id(held.item());
        if game.is_sneaking() || is_pipe(&id) {
            return Some(InteractionResult::Pass);
        }
        if is_wrench(&id) {
            let to = match facing(&game, click.pos) {
                Direction::West => Direction::South,
                Direction::East => Direction::North,
                Direction::North => Direction::West,
                _ => Direction::East,
            };
            game.native_set_block_property(click.pos, "facing", label(to));
            return Some(InteractionResult::Success);
        }
        let hand = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        first_stack_contained(host, &hand)?;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let side = Some(rekkit_hooks::game::face(Direction::Up));
        interact_with_fluid_handler(host, player, click.hand, level, click.pos, side);
        Some(InteractionResult::Success)
    }
}

/// The state with its tanks and its power, which other mods reach apart from it.
fn load(nbt: &Compound) -> Refinery {
    let mut state: Refinery = machine::load(nbt).unwrap_or_default();
    state.ingredient1 = machine::tank(nbt, 0, TANK_MB);
    state.ingredient2 = machine::tank(nbt, 1, TANK_MB);
    state.result = machine::tank(nbt, 2, TANK_MB);
    state.power = mj::load(nbt);
    state
}

fn store(nbt: &mut Compound, state: &Refinery) {
    machine::store(nbt, state);
    machine::set_tanks(
        nbt,
        &[&state.ingredient1, &state.ingredient2, &state.result],
    );
    mj::store(nbt, &state.power);
}

/// Copies the state for the clients if it changed since the last copy.
fn show(game: &mut Game, pos: [i32; 3], nbt: &mut Compound) {
    let state = nbt.get(&"state".into()).cloned();
    if let Some(state) = state.filter(|state| nbt.get(&SHOWN.into()) != Some(state)) {
        nbt.insert(SHOWN.into(), state);
        nbt.insert(AT.into(), Tag::Long(game.game_time()));
        game.sync(pos);
    }
}

fn shown(nbt: &Compound) -> Option<Refinery> {
    match nbt.get(&SHOWN.into()) {
        Some(Tag::String(text)) => ::serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for RefineryBlock {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let now = game.game_time();
        let mut nbt = event.entity.nbt.clone();
        let mut state = load(&nbt);
        state.tick(now);
        store(&mut nbt, &state);
        if now % SHOW_EVERY == 0 {
            show(&mut game, event.pos, &mut nbt);
        }
        if nbt != event.entity.nbt {
            event.entity.nbt = nbt;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        for key in [SHOWN, AT] {
            if let Some(tag) = event.entity.nbt.get(&key.into()) {
                sent.insert(key.into(), tag.clone());
            }
        }
        Some(sent)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let mut state = shown(&event.entity.nbt).unwrap_or_default();
        if let Some(Tag::Long(at)) = event.entity.nbt.get(&AT.into()) {
            // At rest after one round of slowing down.
            for _ in 0..(event.draw.game_time() - at).clamp(0, 400) {
                state.simple_animation();
            }
        }
        let facing = host.block_state_string(event.state).and_then(|state| {
            let (_, rest) = state.split_once("facing=")?;
            named(rest.split([',', ']']).next()?)
        });
        let turn = match facing {
            Some(Direction::North) => 90.0,
            Some(Direction::South) => 270.0,
            Some(Direction::West) => 180.0,
            _ => 0.0,
        };
        event.draw.push();
        event.draw.rotate_about([0.0, 1.0, 0.0], turn, [0.5; 3]);
        let row = magnet_model(state.animation_speed) as f32 * 8.0;
        let magnet = ModelBox::new([8.0, 0.0, 0.0], [8.0, 4.0, 4.0], [32.0, row]);
        for at in magnet_offsets(state.animation_stage) {
            for (corners, uv) in magnet.quads() {
                let corners = corners.map(|corner| std::array::from_fn(|i| corner[i] + at[i]));
                let sprite = "buildrust:block/refinery";
                event.draw.quad(sprite, corners, uv, WHITE);
            }
        }
        let tanks = [&state.ingredient1, &state.ingredient2, &state.result];
        for ((tank, stage), at) in tanks.iter().zip(state.fluid_stages()).zip(TANK_OFFSETS) {
            let (Some(fluid), Some(stage)) = (tank.fluid_id(), stage) else {
                continue;
            };
            let (sprite, tint) = fluid_sprite(fluid);
            let high = [0.74, stage as f32 / 100.0, 0.74];
            for (corners, uv) in block_box([0.26, 0.0, 0.26], high) {
                let corners = corners.map(|corner| std::array::from_fn(|i| corner[i] + at[i]));
                event.draw.quad(&sprite, corners, uv, tint.unwrap_or(WHITE));
            }
        }
        event.draw.pop();
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            slots: vec![None; 9],
            inventory_x: 8.0,
            inventory_y: 123.0,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let [x, y] = event.at;
        let inside = |[left, top]: &[f32; 2]| {
            (*left..left + 16.0).contains(&x) && (*top..top + 16.0).contains(&y)
        };
        let cell = CELLS[..2].iter().position(inside)?;
        Some(cell as i32)
    }

    /// A click with a full bucket sets the filter; there is no way to clear one, as in the original.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let held = event.carried.as_ref();
        let held = held.map(|stack| game.item_id(stack.item()));
        let fluid = held.and_then(|id| in_container(&id, false));
        if let (Some(fluid), Ok(slot)) = (fluid, usize::try_from(event.context.id)) {
            let mut state = load(&event.entity.nbt);
            state.set_filter(slot, Some(&fluid.fluid_id.to_string()));
            store(&mut event.entity.nbt, &state);
            show(&mut game, event.context.pos, &mut event.entity.nbt);
        }
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let entity = pipe_filters::behind(host, event.pos);
        let state = entity.and_then(|nbt| shown(&nbt));
        let texture = "buildrust:gui/refinery_filter";
        let mut page = Page::new(event.draw, event.origin, texture, SIZE);
        if let Some(state) = state {
            let [a, b] = &state.filters;
            let cells = [a.as_deref(), b.as_deref(), state.product()];
            for (fluid, [x, y]) in cells.into_iter().zip(CELLS) {
                if let Some(fluid) = fluid {
                    page.fluid(fluid, [x, y + 16.0], 16.0);
                }
            }
        }
        page.title("Refinery", SIZE[0], 6.0);
        page.text("->", [63.0, 59.0], LABEL);
        page.text("<-", [106.0, 59.0], LABEL);
        page.text("Inventory", [8.0, SIZE[1] - 94.0], LABEL);
    }
}
