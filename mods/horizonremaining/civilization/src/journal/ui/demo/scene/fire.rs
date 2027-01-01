//! Two portions of the chosen tinder. One stays in the hearth until the ember
//! arrives from the board. Both use the same item renderers as the world.
use super::*;
use crate::{hearth, tinder::FLUFF};
use mod_api::{BlockEntityDrawContext, SceneClock, SceneParticle};

pub(super) const DRILL: i32 = -1;
pub(super) const GRASS: i32 = -2;
const HEARTH: [i32; 3] = [1, 0, 0];
const PICK_UP: f32 = 0.125;
const IGNITE: f32 = 0.50;

impl Stage<'_> {
    pub(super) fn fire(&mut self, step: usize, t: f32, time: u64, tinder: &str) {
        let tick = time / 50;
        self.scene.clock = Some(SceneClock::new(1, tick, (time % 50) as f32 / 50.));
        if step == 3 && t >= IGNITE {
            self.block(HEARTH, "civilization:hearth[stage=small]");
            if let Some((period, smoke)) = hearth::smoke(0, HEARTH)
                && tick.is_multiple_of(period as u64)
            {
                self.scene.particles.push(smoke);
            }
        } else {
            // Keep the entity data stable during drilling so Horizon's scene
            // clock can advance the smoke independently of the moving bow.
            let pose = if step == 2 { 0. } else { t };
            self.hearth_preview(
                HEARTH,
                "civilization:hearth[stage=unlit]",
                if tinder == FLUFF { DRILL } else { GRASS },
                step,
                pose,
            );
        }
        if step > 0 {
            self.block([0, 0, 0], hearth::bow::BOARD);
        }
        if step == 2 {
            self.drill(TRAVEL * (t * TAU * 8.).sin());
            if let Some(period) = hearth::bow::smoke_period(t)
                && tick.is_multiple_of(period)
                && let Some(smoke) = hearth::drill_smoke()
            {
                self.scene.particles.push(SceneParticle::new(
                    smoke,
                    [0.5, 0.32, 0.5],
                    [0., 0.01, 0.],
                ));
            }
        }
    }
}

pub(super) fn tinder(
    h: &dyn ClientHost,
    d: &mut dyn BlockEntityDrawContext,
    step: usize,
    t: f32,
    use_fluff: bool,
) {
    let Some(material) = icon(h, if use_fluff { FLUFF } else { hearth::NEST }) else {
        return;
    };
    let lift = if step == 0 {
        0.52 * (1. - (t * 2.).min(1.).powi(2))
    } else {
        0.
    };
    hearth::frame::draw_tinder(d, material, true, lift);
    if step == 0 || (step == 1 && t < 0.22) {
        return;
    }
    // Draw relative to the hearth. The fireboard is one block to its left.
    let (x, y) = match step {
        1 => (-1., 0.44 * (1. - ((t - 0.22) * 3.).min(1.).powi(2))),
        3 => {
            let u = ((t - PICK_UP) / (IGNITE - PICK_UP)).clamp(0., 1.);
            (u - 1., 0.50 * (PI * u).sin() - 0.1 * u)
        }
        _ => (-1., 0.),
    };
    d.push();
    d.translate([x, y, 0.]);
    hearth::bow::draw_layer(d, &ItemStack::of(material), true);
    d.pop();
}
