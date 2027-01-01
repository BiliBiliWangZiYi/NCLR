use super::*;
use crate::hearth::cooking;
use mod_api::{
    BlockEntityDrawContext, BlockEntitySubmitEvent, ItemDisplayContext, SceneBlockEntity,
    item::containers::ModBlockEntityFields,
};
const PREVIEW: i32 = 0x4a524e4c;

fn slot(method: &Method) -> usize {
    match method.action {
        "ash" => 3,
        "spit" => 7,
        "plate" => 9,
        _ => unreachable!(),
    }
}

impl Stage<'_> {
    pub(super) fn hearth_preview(
        &mut self,
        pos: [i32; 3],
        state: &str,
        recipe: i32,
        step: usize,
        t: f32,
    ) {
        // Ephemeral data slots are local to the scene and never saved.
        if let Some(state) = self.host.block_state_id(state) {
            let mut fields = ModBlockEntityFields::default();
            fields.data = vec![PREVIEW, recipe, step as i32, (1000. * t) as i32];
            let be =
                SceneBlockEntity::new(Identifier::parse("civilization:hearth").unwrap(), fields);
            self.scene
                .blocks
                .push(SceneBlock::new(pos, state, Some(be)));
        }
    }
    pub(super) fn workshop(&mut self, i: usize, step: usize, t: f32) {
        let m = &methods()[i];
        if !m.hearth_demo() {
            return;
        }
        self.hearth_preview(
            [0, 0, 0],
            "civilization:hearth[stage=coals]",
            i as i32,
            step,
            t,
        );
        if m.action == "harden" && step == 2 {
            for i in 0..7 {
                let u = (t * 4. + i as f32 / 7.).fract();
                let a = 2.4 * i as f32;
                self.piece(
                    [
                        0.5 + 0.22 * u * a.sin(),
                        0.32 + 0.54 * u,
                        0.5 + 0.2 * u * a.cos(),
                    ],
                    [0.021, 0.04, 0.021],
                    a,
                    CORD,
                    0xff9833,
                );
            }
        }
        if m.cooking() {
            let [x, y, z] = cooking::point(slot(m));
            if step < 2 {
                for i in 0..8 {
                    let a = TAU * (i as f32 / 8. + t);
                    self.piece(
                        [x + 0.155 * a.cos(), y + 0.02, z + 0.155 * a.sin()],
                        [0.064, 0.023, 0.024],
                        a + PI / 2.,
                        CORD,
                        0xffbb33,
                    );
                }
            }
            if (step == 2 && cooking::preview_progress(step, t) >= 1.) || (step == 3 && t < 0.24) {
                for i in 0..5 {
                    let f = (t * 4. + i as f32 / 5.).fract();
                    let d = 0.024 + f * 0.042;
                    self.piece(
                        [x + 0.065 * (f * 6. + t * 9.).sin(), y + 0.1 + f * 0.35, z],
                        [d, d, d],
                        f * PI,
                        "minecraft:block/white_wool",
                        0xc8eeee,
                    );
                }
            }
        }
    }
}

// Invoked within draw_scene_with_quads. Don't acquire the journal mutex here.
pub(crate) fn submit_preview(h: &dyn ClientHost, e: &mut BlockEntitySubmitEvent) -> bool {
    let &[PREVIEW, i, step, ms] = e.entity.data.as_slice() else {
        return false;
    };
    if !(0..4).contains(&step) || !(0..=1000).contains(&ms) {
        return false;
    }
    let t = ms as f32 / 1000.;
    if matches!(i, fire::DRILL | fire::GRASS) {
        fire::tinder(h, e.draw, step as usize, t, i == fire::DRILL);
        return true;
    }
    let Some(m) = methods().get(i as usize) else {
        return false;
    };
    if m.cooking() {
        cooking::preview(h, e, slot(m), &m.inputs[0].ids[0], step as usize, t);
    } else if m.action == "harden" {
        harden(h, e.draw, m, step as usize, t);
    } else {
        return false;
    }
    true
}
fn harden(h: &dyn ClientHost, d: &mut dyn BlockEntityDrawContext, m: &Method, step: usize, t: f32) {
    let reach = match step {
        0 => 0.,
        1 => ease(t * 1.6),
        2 => 1.,
        _ => 1. - ease(t * 1.6),
    };
    let stick = if step > 2 || (step == 2 && t > 0.48) {
        &m.outputs[0]
    } else {
        &m.inputs[0]
    };
    let Some(k) = icon(h, &stick.ids[0]) else {
        return;
    };
    d.push();
    d.translate([0.20, 0.83 - 0.23 * reach, 0.51]);
    d.rotate_about([0., 0., 1.], -45. - 48. * reach, [0.; 3]);
    d.scale([0.76; 3]);
    d.item(&ItemStack::of(k), ItemDisplayContext::None, None, 0);
    d.pop();
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
