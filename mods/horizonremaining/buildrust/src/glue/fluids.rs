//! The tank and the pump (`TileTank`, `RenderTank`, `TilePump`).

use super::kept::Kept;
use super::{mj, pipe_liquids};
use bc::factory::pump::{self, Action, Around, Pump};
use bc::factory::tank;
use bc::{BlockPos, Direction, FluidTank};
use mod_api::*;
use rekkit_hooks::model_box::block_box;
use rekkit_hooks::page::fluid_sprite;
use rekkit_hooks::{Entity, Game, game, machine};

const TANK: &str = "buildrust:tank";
/// The fluid and mB the clients draw in a tank.
const SHOWN: &str = "liquid";
/// Where the clients draw the end of a pump's tube.
const TUBE: &str = "tube";
/// `tracker.markTimeIfDelay(2 * updateFactor)`.
const SHOW_EVERY: i64 = 20;
/// `BuildRustCore.consumeWaterSources`, on unless the config says otherwise.
const CONSUME_WATER: bool = true;

static PUMPS: Kept<Pump> = Kept::new();

pub fn register(r: &mut dyn Registrar) {
    let tank = r.block_key(TANK);
    let entity = r.block_entity_type("tank").blocks(&["tank"]).build();
    if let Err(error) = r.block_entity_part(&entity, TankBlock) {
        log::error!("{TANK}: {error:?}");
    }
    let mut own = ModFluidTanks::default();
    own.tanks = vec![tank::CAPACITY_MB as i32];
    own.inputs = vec![0];
    own.outputs = vec![0];
    own.faces = std::array::from_fn(|_| vec![0]);
    r.block_fluids(&tank, own);
    // A face reaches the whole column; no face at all reaches the one block's own tank.
    r.block_entity_capability_before_game(&FLUIDS, &entity, |_, at| {
        at.side?;
        Some(Box::new(Column(at)))
    });

    let pump = r.block_key("buildrust:pump");
    let entity = r.block_entity_type("pump").blocks(&["pump"]).build();
    if let Err(error) = r.block_entity_part(&entity, PumpBlock) {
        log::error!("buildrust:pump: {error:?}");
    }
    let mut own = ModFluidTanks::default();
    own.tanks = vec![pump::TANK_MB as i32];
    own.outputs = vec![0];
    own.faces = std::array::from_fn(|_| vec![0]);
    r.block_fluids(&pump, own);
    mj::receives(r, &entity);

    let bucket = r.item_key("buildrust:bucket_fuel");
    r.item_part(bucket, FuelBucket);
}

/// The fuel bucket places nothing in the world. A block that takes fuel has had its turn before the item's.
struct FuelBucket;

#[mod_api::horizon_part]
impl ItemPart for FuelBucket {
    fn use_on(&self, _: HostSide, _: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::Fail)
    }

    fn use_item(&self, _: HostSide, _: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::Fail)
    }
}

/// A column of tanks: filled from the bottom up, drained at the bottom (`TileTank.fill`, `drain`).
struct Column(BlockSide);

type Tank = Capability<dyn ResourceHandler<FluidResource>>;

impl Column {
    fn tanks(&self, host: &mut dyn ServerHost) -> Vec<Tank> {
        let level = self.0.level;
        let is_tank = |host: &mut dyn ServerHost, pos: [i32; 3]| {
            let block = level.block(&*host, pos);
            block.is_some_and(|block| block.id(&*host) == TANK)
        };
        let [x, mut y, z] = self.0.pos;
        while is_tank(host, [x, y - 1, z]) {
            y -= 1;
        }
        let mut tanks = Vec::new();
        while is_tank(host, [x, y, z]) {
            tanks.extend(level.capability(host, &FLUIDS, [x, y, z], None));
            y += 1;
        }
        tanks
    }
}

impl ResourceHandler<FluidResource> for Column {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, _: usize) -> Option<FluidResource> {
        self.tanks(host).first()?.resource(host, 0)
    }

    fn amount(&self, host: &mut dyn ServerHost, _: usize) -> u32 {
        let tanks = self.tanks(host);
        tanks.iter().map(|tank| tank.amount(host, 0)).sum()
    }

    fn capacity(&self, host: &mut dyn ServerHost, _: usize, fluid: &FluidResource) -> u32 {
        let tanks = self.tanks(host);
        tanks.iter().map(|tank| tank.capacity(host, 0, fluid)).sum()
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        _: usize,
        fluid: &FluidResource,
        amount: u32,
    ) -> u32 {
        let tanks = self.tanks(host);
        let bottom = tanks.first().and_then(|tank| tank.resource(host, 0));
        if bottom.is_some_and(|held| !fluid.matches(&held.to_stack(1))) {
            return 0;
        }
        let mut went = 0;
        for tank in &tanks {
            if went < amount {
                went += tank.insert(host, tx, 0, fluid, amount - went);
            }
        }
        went
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        _: usize,
        fluid: &FluidResource,
        amount: u32,
    ) -> u32 {
        let tanks = self.tanks(host);
        let bottom = tanks.first();
        bottom.map_or(0, |tank| tank.extract(host, tx, 0, fluid, amount))
    }
}

struct TankBlock;

#[mod_api::horizon_part]
impl BlockPart for TankBlock {
    /// A bucket fills it or is filled from it.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let side = Some(game::face(Direction::Up));
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
            .then_some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TankBlock {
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
        let pos = event.pos;
        let below = [pos[0], pos[1] - 1, pos[2]];
        let joined = game.native_block(below) == TANK;
        let shown = if joined { "true" } else { "false" };
        if game.native_block_property(pos, "joined").as_deref() != Some(shown) {
            game.native_set_block_property(pos, "joined", shown);
        }
        let mut own = machine::tank(&event.entity.nbt, 0, tank::CAPACITY_MB);
        // `moveLiquidBelow`.
        if joined && let Some(held) = own.contents.clone() {
            let sunk = game.fill_fluid(below, None, &held.fluid_id, held.amount_mb, true);
            if sunk > 0 {
                own.drain(sunk, true);
                machine::set_tanks(&mut event.entity.nbt, &[&own]);
            }
        }
        if game.game_time() % SHOW_EVERY == 0 && picture(&own) != read(&event.entity.nbt) {
            match picture(&own).and_then(|shown| ::serde_json::to_string(&shown).ok()) {
                Some(text) => {
                    let text = Tag::String(text.as_str().into());
                    event.entity.nbt.insert(SHOWN.into(), text);
                }
                None => {
                    event.entity.nbt.remove(&SHOWN.into());
                }
            }
            game.sync(pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        if let Some(shown) = event.entity.nbt.get(&SHOWN.into()) {
            sent.insert(SHOWN.into(), shown.clone());
        }
        Some(sent)
    }

    /// `RenderTank`: a hundred stages, the last one never reached.
    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some((fluid, mb)) = read(&event.entity.nbt) else {
            return;
        };
        let stage = mb.min(tank::CAPACITY_MB) * 99 / tank::CAPACITY_MB;
        if stage == 0 {
            return;
        }
        let (sprite, tint) = fluid_sprite(&fluid);
        let high = [0.865, stage as f32 / 100.0, 0.865];
        for (corners, uv) in block_box([0.135, 0.0, 0.135], high) {
            let tint = tint.unwrap_or(0x00FF_FFFF);
            event.draw.quad(&sprite, corners, uv, tint);
        }
    }
}

fn picture(tank: &FluidTank) -> Option<(String, u32)> {
    let held = tank.contents.as_ref()?;
    Some((held.fluid_id.to_string(), held.amount_mb))
}

fn read(nbt: &Compound) -> Option<(String, u32)> {
    match nbt.get(&SHOWN.into()) {
        Some(Tag::String(text)) => ::serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

/// The world as the pump sees it.
struct Below<'a, 'g>(&'a Game<'g>);

impl Below<'_, '_> {
    fn at(pos: BlockPos) -> [i32; 3] {
        [pos.0, pos.1, pos.2]
    }
}

impl Around for Below<'_, '_> {
    type Block = BlockKey;

    fn bottom(&self) -> i32 {
        self.0.native_world_height().0
    }

    fn now(&self) -> i64 {
        self.0.game_time()
    }

    fn block_at(&self, pos: BlockPos) -> Option<BlockKey> {
        let block = self.0.level.block(&*self.0.host, Self::at(pos))?;
        let air = matches!(
            block.id(&*self.0.host).as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        );
        (!air).then_some(block)
    }

    /// `Utils.liquidFromBlockId`.
    fn fluid_at(&self, pos: BlockPos) -> Option<&'static str> {
        fluid_of(&self.0.native_block(Self::at(pos)))
    }

    fn is_source(&self, pos: BlockPos) -> bool {
        let level = self.0.native_block_property(Self::at(pos), "level");
        level.as_deref() == Some("0")
    }

    fn consume_water_sources(&self) -> bool {
        CONSUME_WATER
    }
}

/// The fluid a block is.
pub fn fluid_of(block: &str) -> Option<&'static str> {
    let fluids = [
        "minecraft:water",
        "minecraft:lava",
        "buildrust:oil",
        "buildrust:fuel",
    ];
    fluids.into_iter().find(|&fluid| fluid == block)
}

/// `TilePump.isActive`: whether it knows of a source to take.
pub fn pumping(game: &Game, pos: [i32; 3]) -> bool {
    let active = PUMPS.look(game.level, pos, game.game_time(), Pump::active);
    active == Some(true)
}

struct PumpBlock;

#[mod_api::horizon_part]
impl BlockPart for PumpBlock {}

#[mod_api::horizon_part]
impl BlockEntityPart for PumpBlock {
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
        let mut entity = Entity::new(event.entity.id().to_string(), (*event.entity).clone());
        pump(&mut game, event.pos, &mut entity);
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let tube = machine::load::<Pump>(&event.entity.nbt)?.tube;
        let mut sent = Compound::default();
        sent.insert(TUBE.into(), Tag::Float((tube as f32).to_bits()));
        Some(sent)
    }

    /// The tube is an `EntityBlock` half a block wide, from its end up to the pump.
    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(Tag::Float(bits)) = event.entity.nbt.get(&TUBE.into()) else {
            return;
        };
        let mut low = f32::from_bits(*bits) - event.pos[1] as f32;
        while low < 0.0 {
            let high = (low + 1.0).min(0.0);
            // Each block of it shows the sprite from its foot up.
            for (corners, uv) in block_box([0.25, 0.0, 0.25], [0.75, high - low, 0.75]) {
                let corners = corners.map(|[x, y, z]| [x, y + low, z]);
                let sprite = "buildrust:block/blocks_102";
                event.draw.quad(sprite, corners, uv, 0x00FF_FFFF);
            }
            low = high;
        }
    }
}

fn pump(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let now = game.game_time();
    let level = game.level;
    let mut state = PUMPS
        .take(level, pos, now)
        .or_else(|| machine::load(&entity.nbt))
        .unwrap_or_else(|| Pump::new(BlockPos(pos[0], pos[1], pos[2]), f64::from(pos[1])));
    state.power = mj::load(&entity.nbt);
    state.tank = machine::tank(&entity.nbt, 0, pump::TANK_MB);
    match state.tick(&Below(game)) {
        Action::Take { at, clear: true } => {
            game.set_block([at.0, at.1, at.2], "minecraft:air");
        }
        Action::Lower(_) => game.sync(pos),
        _ => {}
    }
    for side in Direction::ALL {
        let (to, from) = (super::pipes::next(pos, side), side.opposite());
        state.offer(|fluid, mb| match super::pipes::pipe_at(game, to) {
            Some(_) => pipe_liquids::push(game, to, from, fluid, mb),
            None => game.fill_fluid(to, game::face(from), fluid, mb, true),
        });
    }
    machine::store(&mut entity.nbt, &state);
    machine::set_tanks(&mut entity.nbt, &[&state.tank]);
    mj::store(&mut entity.nbt, &state.power);
    PUMPS.put(level, pos, now, state);
}
