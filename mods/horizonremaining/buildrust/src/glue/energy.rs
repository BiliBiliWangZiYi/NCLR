//! The three engines (`BlockEngine`, `TileEngine`, `ContainerEngine`, `RenderEngine`).

use super::{burst, facing, is_pipe, is_wrench, label, mj, named};
use bc::Direction;
use bc::energy::engine::{self, Around, Engine, Kind, Shown, TANK_MB};
use mod_api::*;
use rekkit_hooks::model_box::{ModelBox, lay};
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Entity, Game, machine, power};

const ENGINES: [(&str, Kind); 3] = [
    ("engine_wood", Kind::Wood),
    ("engine_stone", Kind::Stone),
    ("engine_iron", Kind::Iron),
];

/// The tag clients draw the piston from: when, how far, how fast.
const SHOWN: [&str; 3] = ["since", "progress", "speed"];

pub fn register(r: &mut dyn Registrar) {
    for (name, kind) in ENGINES {
        let block = r.block_key(&format!("buildrust:{name}"));
        let entity = r.block_entity_type(name).blocks(&[name]).build();
        if let Err(error) = r.block_entity_part(&entity, EngineBlock(kind)) {
            log::error!("buildrust:{name}: {error:?}");
        }
        mj::receives(r, &entity);
        if kind != Kind::Wood {
            // A vanilla menu with the one slot; its other places are not shown.
            r.block_container(
                &block,
                ModContainer {
            facing: None,
                    slots: 9,
                    menu: Some("buildrust:generic_9x1".into()),
                    inputs: vec![0],
                    outputs: vec![0],
                    faces: std::array::from_fn(|_| vec![0]),
                },
            );
        }
        if kind == Kind::Iron {
            let mut tanks = ModFluidTanks::default();
            tanks.tanks = vec![TANK_MB as i32; 2];
            tanks.inputs = vec![0, 1];
            tanks.faces = std::array::from_fn(|_| vec![0, 1]);
            let fuels = ["minecraft:lava", "buildrust:oil", "buildrust:fuel"];
            tanks.filters = vec![
                fuels.map(String::from).to_vec(),
                vec!["minecraft:water".into()],
            ];
            r.block_fluids(&block, tanks);
        }
    }
}

struct EngineBlock(Kind);

/// Turns the engine to the next side with something to power, from the side after `from`
/// (`TileEngine.switchOrientation`).
fn turn(game: &mut Game, pos: [i32; 3], from: Direction) -> bool {
    let at = Direction::ALL.iter().position(|&d| d == from).unwrap_or(0);
    let mut sides = (1..=6).map(|i| Direction::ALL[(at + i) % 6]);
    match sides.find(|&side| power::receiver(game, pos, side).is_some()) {
        Some(side) => game.native_set_block_property(pos, "facing", label(side)),
        None => false,
    }
}

#[mod_api::horizon_part]
impl BlockPart for EngineBlock {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        if let Some(mut game) = Game::new(host) {
            turn(&mut game, event.pos, Direction::Up);
        }
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = event.click.stack?;
        let game = Game::new(host)?;
        let mut game = game.with_player(event.click.player, Some(held));
        let id = game.item_id(held.item());
        if game.is_sneaking() || is_pipe(&id) {
            return Some(InteractionResult::Pass);
        }
        if is_wrench(&id) {
            let from = facing(&game, event.click.pos);
            turn(&mut game, event.click.pos, from);
            return Some(InteractionResult::Success);
        }
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for EngineBlock {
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
        tick(&mut game, event.pos, &mut entity, self.0);
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let shown = machine::load::<Engine>(&event.entity.nbt)?.shown;
        let mut sent = Compound::default();
        sent.insert(SHOWN[0].into(), Tag::Long(shown.since));
        sent.insert(SHOWN[1].into(), Tag::Float(shown.progress.to_bits()));
        sent.insert(SHOWN[2].into(), Tag::Float(shown.speed.to_bits()));
        Some(sent)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let state = host.block_state_string(event.state);
        let front = state.as_deref().and_then(|s| {
            Some(
                s.split_once("facing=")?
                    .1
                    .split([',', ']'])
                    .next()?
                    .to_string(),
            )
        });
        let front = front.as_deref().and_then(named).map_or("up", label);
        draw(self.0, &event.entity.nbt, front, event.draw);
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let slot = match self.0 {
            Kind::Wood => return None,
            Kind::Stone => [80.0, 41.0],
            Kind::Iron => [52.0, 41.0],
        };
        let mut slots = vec![Some(ScreenSlot { position: slot, no_item_icon: None })];
        slots.resize(9, None);
        Some(Screen {
            width: 176.0,
            height: 166.0,
            slots,
            inventory_x: 8.0,
            inventory_y: 84.0,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_draw_v2(&self, _: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        screen(self.0, event.data, event.origin, event.draw);
    }
}

fn tick(game: &mut Game, pos: [i32; 3], entity: &mut Entity, kind: Kind) {
    let mut state = machine::load::<Engine>(&entity.nbt).unwrap_or_else(|| Engine::new(kind));
    state.power = mj::load(&entity.nbt);
    state.fuel = machine::tank(&entity.nbt, 0, TANK_MB);
    state.coolant = machine::tank(&entity.nbt, 1, TANK_MB);
    if kind == Kind::Iron {
        pour(game, entity, &mut state);
    }

    let side = facing(game, pos);
    let receiver = power::receiver(game, pos, side);
    let takes = receiver.as_ref().map(|r| r.store(game.host));
    let around = Around {
        now: game.game_time(),
        lit: game.native_neighbor_signal(pos) > 0,
        receiver: takes.map(|store| (store.min_in as f32, store.max_in as f32)),
        item_burn_time: match (kind, slot(entity)) {
            (Kind::Stone, Some(item)) => game.host.item_burn_time(item.item()).unwrap_or(0),
            _ => 0,
        },
    };
    let done = state.tick(&around);

    if let Some(receiver) = receiver.filter(|_| done.push > 0.0) {
        receiver.receive(game.host, done.push.into());
    }
    if done.ate {
        eat(game, entity);
    }
    if state.is_burning(around.lit) {
        smoke(game, pos, around.now);
    }
    let stage = state.stage().name();
    if game.native_block_property(pos, "stage").as_deref() != Some(stage) {
        game.native_set_block_property(pos, "stage", stage);
    }

    machine::store(&mut entity.nbt, &state);
    mj::store(&mut entity.nbt, &state.power);
    if kind == Kind::Iron {
        machine::set_tanks(&mut entity.nbt, &[&state.fuel, &state.coolant]);
    }
    if kind != Kind::Wood {
        entity.data = data(&state);
    }
    if done.show {
        game.sync(pos);
    }
    if done.explode {
        burst(game, pos, kind.explosion_range());
    }
}

fn slot(entity: &Entity) -> Option<&ItemStack> {
    entity.items.first()?.as_ref()
}

/// Uses one of the item in the slot, leaving its container (`Utils.consumeItem`).
fn eat(game: &mut Game, entity: &mut Entity) {
    let Some(item) = slot(entity) else { return };
    let left = if item.count() > 1 {
        let mut rest = game.stack(item);
        rest.count -= 1;
        game.engine(&rest)
    } else {
        game.host.item_crafting_remainder(item)
    };
    entity.items[0] = left;
}

/// Empties a full bucket from the slot into its tank, if all of it fits (`EngineIron.update`).
fn pour(game: &mut Game, entity: &mut Entity, state: &mut Engine) {
    let hot = state.heat > engine::COOLANT_THRESHOLD;
    let held = slot(entity).map(|item| game.item_id(item.item()));
    let Some(fluid) = held.and_then(|id| engine::in_container(&id, hot)) else {
        return;
    };
    if state.fill(fluid.clone(), false) == fluid.amount_mb {
        state.fill(fluid, true);
        eat(game, entity);
    }
}

/// Red dust at the four sides, as often as a block's random display tick comes.
fn smoke(game: &mut Game, pos: [i32; 3], now: i64) {
    let mix = (now ^ i64::from(pos[0] * 31 + pos[1] * 17 + pos[2] * 7)).wrapping_mul(0x5DEE_CE66D);
    let roll = (mix >> 16).unsigned_abs();
    if !roll.is_multiple_of(33) {
        return;
    }
    let part = |shift: u32| (roll >> shift & 0xFF) as f64 / 255.0;
    let [x, y, z] = pos.map(f64::from);
    let (y, along) = (y + part(6) * 6.0 / 16.0, part(14) * 0.6 - 0.3);
    for [dx, dz] in [[-0.52, along], [0.52, along], [along, -0.52], [along, 0.52]] {
        game.red_dust([x + 0.5 + dx, y, z + 0.5 + dz]);
    }
}

/// What the screens show; the menu carries 16 bits a slot.
fn data(state: &Engine) -> Vec<i32> {
    let fluid = |id: Option<&str>| match id {
        Some("minecraft:lava") => 1,
        Some("buildrust:oil") => 2,
        Some("buildrust:fuel") => 3,
        Some("minecraft:water") => 4,
        _ => 0,
    };
    let scaled = |part: i32, whole: i32, size: i32| part * size / whole.max(1);
    let tank = |mb: u32| scaled(mb as i32, TANK_MB as i32, 58);
    vec![
        scaled(state.burn_time, state.total_burn_time, 12),
        fluid(state.fuel.fluid_id()),
        tank(state.fuel.amount_mb()),
        fluid(state.coolant.fluid_id()),
        tank(state.coolant.amount_mb()),
    ]
}

fn screen(kind: Kind, data: &[i32], origin: [f32; 2], draw: &mut dyn DrawContext) {
    const SIZE: [f32; 2] = [176.0, 166.0];
    let at = |i: usize| data.get(i).copied().unwrap_or(0);
    let (texture, title) = match kind {
        Kind::Wood => return,
        Kind::Stone => ("buildrust:gui/steam_engine_gui", "Stirling Engine"),
        Kind::Iron => ("buildrust:gui/combustion_engine_gui", "Combustion Engine"),
    };
    let mut page = Page::new(draw, origin, texture, SIZE);
    if kind == Kind::Stone {
        let flame = at(0) as f32;
        if flame > 0.0 {
            page.part(
                [80.0, 36.0 - flame],
                [176.0, 12.0 - flame],
                [14.0, flame + 2.0],
            );
        }
    } else {
        for (tank, x) in [(1, 104.0), (3, 122.0)] {
            let fluid = match at(tank) {
                1 => "minecraft:lava",
                2 => "buildrust:oil",
                3 => "buildrust:fuel",
                4 => "minecraft:water",
                _ => continue,
            };
            page.fluid(fluid, [x, 77.0], at(tank + 1) as f32);
            page.part([x, 19.0], [176.0, 0.0], [16.0, 60.0]);
        }
    }
    page.title(title, SIZE[0], 6.0);
    page.text("Inventory", [8.0, SIZE[1] - 94.0], LABEL);
}

/// The piston and the chamber it opens; the rest of the engine is its block model.
fn draw(kind: Kind, nbt: &Compound, front: &str, draw: &mut dyn BlockEntityDrawContext) {
    const PISTON: ModelBox = ModelBox::new([0.0, 4.0, 0.0], [16.0, 4.0, 16.0], [0.0, 1.0]);
    const CHAMBER: ModelBox = ModelBox::new([3.0, 4.0, 3.0], [10.0, 2.0, 10.0], [1.0, 1.0]);
    const WHITE: u32 = 0x00FF_FFFF;
    let float = |key: &str| match nbt.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    };
    let shown = Shown {
        since: match nbt.get(&SHOWN[0].into()) {
            Some(Tag::Long(since)) => *since,
            _ => 0,
        },
        progress: float(SHOWN[1]),
        speed: float(SHOWN[2]),
    };
    let lift = engine::lift(shown.at(draw.game_time() as f64 + f64::from(draw.partial())));
    let base = match kind {
        Kind::Wood => "buildrust:block/base_wood",
        Kind::Stone => "buildrust:block/base_stone",
        Kind::Iron => "buildrust:block/base_iron",
    };
    draw.push();
    let (axis, degrees) = lay(front);
    draw.rotate_about(axis, degrees, [0.5; 3]);
    let mut show = |model: ModelBox, up: f32, sprite: &str| {
        let [x, y, z] = model.at;
        let model = ModelBox {
            at: [x, y + up, z],
            ..model
        };
        for (corners, uv) in model.quads() {
            draw.quad(sprite, corners, uv, WHITE);
        }
    };
    show(PISTON, lift, base);
    for i in 0..=((lift + 2.0) / 2.0) as u8 {
        // At rest its top is level with the piston's, and the original draws it last.
        show(
            CHAMBER,
            f32::from(i) * 2.0 + 0.01,
            "buildrust:block/chamber",
        );
    }
    draw.pop();
}
