// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! Drawing: the paraglider (or the X-Wing) over every gliding player, the own pilot swinging under
//! it, and the paraglider overhead in first person.

use crate::anim::{self, Limb};
use crate::{Shared, model};
use mod_api::*;
use std::sync::Arc;

/// What there is to draw of one gliding player this frame.
pub struct PilotView {
    /// How long their paraglider has been open.
    pub seconds: f32,
    pub texture: &'static str,
    pub copper: bool,
    pub nether: bool,
    /// Lightning has struck the copper upgrade.
    pub charged: bool,
    /// The paraglider is named `xwing`.
    pub space: bool,
    /// Set when the mod draws the pilot's body itself.
    pub body: Option<OwnBody>,
}

/// The own pilot, as the mod draws them: their skin and what they wear that it draws too.
#[derive(Clone)]
pub struct OwnBody {
    pub skin: String,
    pub slim: bool,
    /// Set when the mod draws the head: with the helmet on it, if any. None leaves the head, and
    /// what is on it, to the game.
    pub head: Option<Option<ArmorLook>>,
    /// Set when the mod draws the legs, with what is worn on them. None leaves them to the game.
    pub legs: Option<LegWear>,
}

#[derive(Clone)]
pub struct LegWear {
    pub leggings: Option<ArmorLook>,
    pub boots: Option<ArmorLook>,
}

#[derive(Clone)]
pub struct ArmorLook {
    /// Its textures, bottom first, each with its colour.
    pub layers: Vec<(String, u32)>,
    /// Enchanted.
    pub glint: bool,
}

fn pose_of(limb: &Limb) -> PartPose {
    let [x, y, z] = limb.at;
    let [a, b, c] = limb.turn;
    PartPose::offset_and_rotation(x, y, z, a, b, c)
}

/// Draws the part `name` of `model` at `pose`.
fn draw_posed(draw: &mut dyn BlockEntityDrawContext, model: &ModelPart, name: &str, pose: PartPose, sprite: &str, tint: u32) {
    let mut root = model.clone();
    if let Some(part) = root.get_child_mut(name) {
        part.load_pose(pose);
    }
    draw.model_part(&root, sprite, tint);
}

fn draw_armor(draw: &mut dyn BlockEntityDrawContext, armor: &ArmorLook, model: &ModelPart, name: &str, pose: PartPose) {
    if armor.glint {
        draw.set_glint(true);
    }
    for (sprite, tint) in &armor.layers {
        draw_posed(draw, model, name, pose, sprite, *tint);
    }
    if armor.glint {
        draw.set_glint(false);
    }
}

const NETHER_OVERLAY: &str = "gliders:entity/glider/nether_upgrade_overlay";
const COPPER_OVERLAY: &str = "gliders:entity/glider/copper_overlay";
const CHARGED_OVERLAY: &str = "gliders:entity/glider/copper_overlay_charged";
const XWING_TEXTURE: &str = "gliders:entity/glider/xwing";
/// Full sky and block light.
const FULL_LIGHT: u32 = 0xF0F0;

/// The two shapes a glider takes.
pub struct Canopies {
    pub paraglider: ModelPart,
    pub xwing: ModelPart,
}

impl Canopies {
    pub fn new() -> Self {
        Self { paraglider: model::paraglider(), xwing: model::xwing() }
    }
}

fn draw_paraglider(model: &ModelPart, view: &PilotView, overlays: bool, draw: &mut dyn BlockEntityDrawContext) {
    let mut root = model.clone();
    model::pose_paraglider(&mut root, &anim::canopy(view.seconds));
    draw.model_part(&root, view.texture, 0xFFFFFF);
    if !overlays || !(view.nether || view.copper) {
        return;
    }
    // The upgrades are painted over the same shape, a hair larger so they stay on top.
    if let Some(glider) = root.get_child_mut("Glider") {
        glider.offset_scale([0.002; 3]);
    }
    if view.copper {
        // It glows, as the original's `eyes` render type does.
        let light = draw.light();
        draw.set_light(FULL_LIGHT);
        let overlay = if view.charged { CHARGED_OVERLAY } else { COPPER_OVERLAY };
        draw.model_part(&root, overlay, 0xFFFFFF);
        draw.set_light(light);
    }
    if view.nether {
        draw.model_part(&root, NETHER_OVERLAY, 0xFFFFFF);
    }
}

fn draw_xwing(model: &ModelPart, view: &PilotView, draw: &mut dyn BlockEntityDrawContext) {
    let mut root = model.clone();
    model::pose_xwing(&mut root, anim::xwing(view.seconds));
    draw.model_part(&root, XWING_TEXTURE, 0xFFFFFF);
}

/// The glider over the camera, where the original draws it in the world: 2.4 blocks up and half a
/// block ahead, turned with the view but not tipped with it, at one and a half times its size.
/// The hands' space turns with the view, so the pitch is taken out again.
pub fn draw_in_hand(canopies: &Canopies, view: &PilotView, pitch: f32, draw: &mut dyn BlockEntityDrawContext) {
    draw.push();
    if pitch.is_finite() {
        draw.rotate_about([1.0, 0.0, 0.0], pitch, [0.0; 3]);
    }
    draw.translate([0.0, 2.4, -0.5]);
    // From a model's frame (y down, front -z) to the hands' (y up, front -z).
    draw.scale([-1.5, -1.5, 1.5]);
    if view.space {
        draw.translate([0.0, -0.2, 0.0]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw_xwing(&canopies.xwing, view, draw);
    } else {
        // Only the paraglider itself: the original leaves the upgrades out here.
        draw_paraglider(&canopies.paraglider, view, false, draw);
    }
    draw.pop();
}

/// The layer on both player models.
pub struct PilotLayer {
    shared: Arc<Shared>,
    canopies: Canopies,
    head: ModelPart,
    body: ModelPart,
    /// Right and left arm, wide and then slim.
    arms: [[ModelPart; 2]; 2],
    /// Right and left, as are the two below.
    legs: [ModelPart; 2],
    leggings: [ModelPart; 2],
    boots: [ModelPart; 2],
    waist: ModelPart,
    helmet: ModelPart,
}

impl PilotLayer {
    pub fn new(shared: Arc<Shared>) -> Self {
        let arms = |slim| [model::pilot_arm(true, slim), model::pilot_arm(false, slim)];
        // Armour is grown off the leg as the game grows it: leggings close, boots over them.
        let armor = |grow| [model::armor_leg(true, grow), model::armor_leg(false, grow)];
        Self {
            shared,
            canopies: Canopies::new(),
            head: model::pilot_head(),
            body: model::pilot_body(),
            arms: [arms(false), arms(true)],
            legs: [model::pilot_leg(true), model::pilot_leg(false)],
            leggings: armor(0.4),
            boots: armor(0.9),
            waist: model::armor_waist(),
            helmet: model::armor_head(),
        }
    }

    fn draw_pilot(&self, own: &OwnBody, pose: &anim::PilotPose, draw: &mut dyn BlockEntityDrawContext) {
        let skin = own.skin.as_str();
        let pair = &self.arms[usize::from(own.slim)];
        draw_posed(draw, &pair[0], "arm", pose_of(&pose.right_arm), skin, 0xFFFFFF);
        draw_posed(draw, &pair[1], "arm", pose_of(&pose.left_arm), skin, 0xFFFFFF);
        let body = pose_of(&pose.body);
        draw_posed(draw, &self.body, "body", body, skin, 0xFFFFFF);
        if let Some(helmet) = &own.head {
            let head = pose_of(&pose.head);
            draw_posed(draw, &self.head, "head", head, skin, 0xFFFFFF);
            if let Some(armor) = helmet {
                draw_armor(draw, armor, &self.helmet, "head", head);
            }
        }
        if let Some(wear) = &own.legs {
            for (side, limb) in [(0, &pose.right_leg), (1, &pose.left_leg)] {
                let leg = pose_of(limb);
                draw_posed(draw, &self.legs[side], "leg", leg, skin, 0xFFFFFF);
                if let Some(armor) = &wear.leggings {
                    draw_armor(draw, armor, &self.leggings[side], "leg", leg);
                }
                if let Some(armor) = &wear.boots {
                    draw_armor(draw, armor, &self.boots[side], "leg", leg);
                }
            }
            if let Some(armor) = &wear.leggings {
                draw_armor(draw, armor, &self.waist, "waist", body);
            }
        }
    }
}

impl EntityRenderLayer for PilotLayer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        _parts: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let now = draw.animation_time();
        let Some(view) = self.shared.client().view(entity.id, now, false) else {
            return Ok(());
        };
        draw.push();
        // From the feet into the player model's own frame, as the game draws the model: y down,
        // the front towards -z, at a player's 15/16.
        draw.scale([0.9375, -0.9375, -0.9375]);
        draw.translate([0.0, -1.501, 0.0]);
        if let (Some(own), Some(pose)) = (&view.body, anim::pilot(view.seconds)) {
            self.draw_pilot(own, &pose, draw);
        }
        if view.space {
            draw.translate([0.0, -1.9, -0.5]);
            draw_xwing(&self.canopies.xwing, &view, draw);
        } else {
            draw.translate([0.0, -1.8, 0.0]);
            draw_paraglider(&self.canopies.paraglider, &view, true, draw);
        }
        draw.pop();
        Ok(())
    }
}
