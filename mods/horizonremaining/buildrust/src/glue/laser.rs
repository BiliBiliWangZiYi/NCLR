//! The laser (`TileLaser`, `EntityEnergyLaser`).

use super::kept::Kept;
use super::markers::{array, block_pos, reach};
use super::{beams, facing, mj, put_on, tables};
use bc::BlockPos;
use bc::silicon::laser::{Around, Beam, Laser, Texture};
use mod_api::*;
use rekkit_hooks::{Game, machine};
use std::cell::RefCell;

const LASER: &str = "buildrust:laser";
/// The beam the clients draw: its ends from the laser's corner, and its sprite's number.
const BEAM: &str = "beam";

type Shown = ([f32; 3], [f32; 3], u8);

/// The beam and its average power are not saved, as in the original.
static LASERS: Kept<Laser> = Kept::new();

pub fn register(r: &mut dyn Registrar) {
    let entity = r.block_entity_type("laser").blocks(&["laser"]).build();
    if let Err(error) = r.block_entity_part(&entity, LaserBlock) {
        log::error!("{LASER}: {error:?}");
    }
    mj::receives(r, &entity);
}

struct World<'a, 'g>(RefCell<&'a mut Game<'g>>);

impl Around for World<'_, '_> {
    fn now(&self) -> i64 {
        self.0.borrow().game_time()
    }

    fn has_work(&self, pos: BlockPos) -> bool {
        tables::has_work(&self.0.borrow(), array(pos))
    }

    fn random(&self, below: u32) -> u32 {
        super::ground::roll(&mut self.0.borrow_mut(), below as usize) as u32
    }
}

struct LaserBlock;

#[mod_api::horizon_part]
impl BlockPart for LaserBlock {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        put_on(level, event)
    }
}

fn shown(nbt: &Compound) -> Option<Shown> {
    match nbt.get(&BEAM.into()) {
        Some(Tag::String(text)) => ::serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

fn tick(game: &mut Game, pos: [i32; 3], nbt: &mut Compound) {
    let (now, level) = (game.game_time(), game.level);
    let kept = LASERS.take(level, pos, now);
    let toward = facing(game, pos);
    let mut laser = kept
        .or_else(|| machine::load(nbt))
        .unwrap_or_else(|| Laser::new(block_pos(pos), toward));
    laser.facing = toward;
    laser.power = mj::load(nbt);
    let step = laser.tick(&World(RefCell::new(&mut *game)));
    if let Some((at, mj)) = step.give {
        tables::receive(game, array(at), mj);
    }

    let before = shown(nbt);
    let look = match laser.texture() {
        Texture::Laser1 => 1,
        Texture::Laser2 => 2,
        Texture::Laser3 => 3,
        Texture::Laser4 => 4,
    };
    let beam = match step.beam {
        Beam::Remove => None,
        Beam::Show { ends: Some(ends) } => {
            let near = |(x, y, z): (f64, f64, f64)| {
                let at = [x, y, z];
                std::array::from_fn(|i| (at[i] - f64::from(pos[i])) as f32)
            };
            Some((near(ends.head), near(ends.tail), look))
        }
        _ => before
            .filter(|_| laser.beam)
            .map(|(head, tail, _)| (head, tail, look)),
    };
    if beam != before {
        match beam.and_then(|beam| ::serde_json::to_string(&beam).ok()) {
            Some(text) => {
                nbt.insert(BEAM.into(), Tag::String(text.as_str().into()));
            }
            None => {
                nbt.remove(&BEAM.into());
            }
        }
        game.sync(pos);
    }
    mj::shut(nbt, laser.power_request() == 0);
    mj::store(nbt, &laser.power);
    machine::store(nbt, &laser);
    LASERS.put(level, pos, now, laser);
}

#[mod_api::horizon_part]
impl BlockEntityPart for LaserBlock {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if let Some(mut game) = Game::new(host) {
            let mut nbt = event.entity.nbt.clone();
            tick(&mut game, event.pos, &mut nbt);
            if nbt != event.entity.nbt {
                event.entity.nbt = nbt;
            }
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        if let Some(beam) = event.entity.nbt.get(&BEAM.into()) {
            sent.insert(BEAM.into(), beam.clone());
        }
        Some(sent)
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        if let Some((_, tail, _)) = shown(&event.entity.nbt) {
            let to = std::array::from_fn(|i| event.pos[i] + tail[i].floor() as i32);
            reach(event.bounds, event.pos, event.pos, to);
        }
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some((head, tail, look)) = shown(&event.entity.nbt) else {
            return;
        };
        // `displayStage` counts frames, ten to a texel: three texels in half a second.
        let time = event.draw.game_time().rem_euclid(400) as f32 + event.draw.partial();
        let shift = 40.0 - (time * 0.3).floor() % 40.0;
        let sprite = format!("buildrust:block/laser_{look}");
        beams::beam(event.draw, &sprite, head, tail, shift);
    }
}
