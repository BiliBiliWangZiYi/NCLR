//! The dragons' own models: code-defined entity renderers drawing the carried
//! Tabula geometry with the mod's own textures.
//!
//! Upstream draws each dragon with a Tabula model (`firedragon_base_male.tbl`,
//! 104 boxes; `icedragon_base_male.tbl`, 110) and a 512x256 skin whose model
//! space is 256x128. The geometry is carried as data (`model_data.rs`, generated
//! by `tools/tabula_model.py`) and drawn here box by box: each box's pivot, one
//! axis-angle rotation, its offset and size, and the six face UVs of vanilla's
//! `ModelPart.Cube` net (`runtime::face_uvs`). The pose into vanilla's model
//! frame is `runtime::dragon_pose`.
//!
//! This replaces the wandering-trader template model the types drew with
//! before; the renderers are registered per entity id
//! (`iceandfire:fire_dragon`, `iceandfire:ice_dragon`).
//!
//! The skull trophy is another renderer: the jar's `DragonSkullEntityRenderer`
//! draws only the dragon model's head, so [`DragonSkullRenderer`] filters the
//! head's boxes and poses them onto the trophy ([`runtime::skull_pose`]).

use std::sync::Arc;

use mod_api::{BlockEntityDrawContext, CubeFace, EntityRenderState, EntityRenderer};

use crate::model_data::{ICE_PARTS, PARTS, Part};
use crate::runtime::{
    AGE0_RENDER_SIZE, PoseOp, SKULL_DEFAULT_AGE, SKULL_DEFAULT_STAGE, dragon_pose, face_uvs,
    is_head_part, skull_pose, skull_render_size,
};

/// The fire dragon's texture, carried in this package's assets
/// (`assets/iceandfire/textures/entity/firedragon/red_1.png`).
pub const TEXTURE: &str = "iceandfire:entity/firedragon/red_1";

/// The ice dragon's texture, the jar's blue stage-1 skin
/// (`assets/iceandfire/textures/entity/icedragon/blue_1.png`).
pub const ICE_TEXTURE: &str = "iceandfire:entity/icedragon/blue_1";

/// The skull's texture, the dragon's skeleton skin at the default component's
/// stage (`DragonSkullEntityRenderer.getTextureLocation` reads the entity's
/// stage, which is not synced to the client; see `notes.md`).
pub const SKULL_TEXTURE: &str = "iceandfire:entity/firedragon/fire_skeleton_4";

/// The ice skull's texture, the ice dragon's skeleton skin at the default
/// component's stage.
pub const ICE_SKULL_TEXTURE: &str = "iceandfire:entity/icedragon/ice_skeleton_4";

/// Draws every box of the carried fire dragon model, turned with the dragon.
pub struct FireDragonRenderer;

impl EntityRenderer for FireDragonRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        for op in dragon_pose(entity.yaw, AGE0_RENDER_SIZE as f32) {
            apply(draw, op);
        }
        for part in PARTS.iter() {
            draw_part(draw, part, TEXTURE);
        }
        Ok(())
    }
}

/// Draws every box of the carried ice dragon model with the ice dragon's skin.
pub struct IceDragonRenderer;

impl EntityRenderer for IceDragonRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        for op in dragon_pose(entity.yaw, AGE0_RENDER_SIZE as f32) {
            apply(draw, op);
        }
        for part in ICE_PARTS.iter() {
            draw_part(draw, part, ICE_TEXTURE);
        }
        Ok(())
    }
}

/// Draws the dragon's head as the skull trophy, at the default component's
/// size and anchored onto its block (`DragonSkullEntityRenderer`).
pub struct DragonSkullRenderer;

impl EntityRenderer for DragonSkullRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        submit_skull(&PARTS, SKULL_TEXTURE, entity, draw)
    }
}

/// Draws the ice dragon's head as its skull trophy, the same shape with the
/// ice model and skeleton skin.
pub struct IceDragonSkullRenderer;

impl EntityRenderer for IceDragonSkullRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        submit_skull(&ICE_PARTS, ICE_SKULL_TEXTURE, entity, draw)
    }
}

/// One skull trophy: the model's head at the default component's size,
/// anchored onto its block.
fn submit_skull(
    parts: &[Part],
    texture: &str,
    entity: &EntityRenderState,
    draw: &mut dyn BlockEntityDrawContext,
) -> Result<(), String> {
    let head = parts
        .iter()
        .find(|part| part.name == "Head")
        .map_or([0.0; 3], |part| part.pivot);
    let size = skull_render_size(SKULL_DEFAULT_STAGE, SKULL_DEFAULT_AGE) / 3.0;
    for op in skull_pose(entity.yaw, size, head) {
        apply(draw, op);
    }
    for part in parts.iter().filter(|part| is_head_part(part.name)) {
        draw_part(draw, part, texture);
    }
    Ok(())
}

/// One pose step as the draw call it names.
fn apply(draw: &mut dyn BlockEntityDrawContext, op: PoseOp) {
    match op {
        PoseOp::Turn(degrees) => draw.rotate_about([0.0, 1.0, 0.0], degrees, [0.0; 3]),
        PoseOp::Scale(k) => draw.scale(k),
        PoseOp::Move(d) => draw.translate(d),
    }
}

/// One carried box, textured with `texture`.
fn draw_part(draw: &mut dyn BlockEntityDrawContext, part: &Part, texture: &str) {
    draw.push();
    draw.translate(part.pivot);
    draw.rotate_about(part.axis, part.degrees, [0.0; 3]);
    draw.translate(part.from);
    let uvs = face_uvs(part.uv, part.size, part.mirror);
    let face = |uv: [f32; 4]| Some(CubeFace::new(texture).with_uv(uv));
    draw.cube(
        [0.0; 3],
        part.size,
        [
            face(uvs[0]),
            face(uvs[1]),
            face(uvs[2]),
            face(uvs[3]),
            face(uvs[4]),
            face(uvs[5]),
        ],
        0xFFFFFF,
    );
    draw.pop();
}

/// Registers the renderers: every `iceandfire:fire_dragon` and
/// `iceandfire:ice_dragon` in view is drawn by its own renderer in place of its
/// template's model, every `iceandfire:dragon_skull` by [`DragonSkullRenderer`]
/// and every `iceandfire:dragon_skull_ice` by [`IceDragonSkullRenderer`].
pub fn register(event: &mut mod_api::RegisterEntityRenderersEvent<'_>) {
    event.renderers.register(
        "iceandfire:fire_dragon".to_string(),
        Arc::new(FireDragonRenderer),
    );
    event.renderers.register(
        "iceandfire:ice_dragon".to_string(),
        Arc::new(IceDragonRenderer),
    );
    event.renderers.register(
        "iceandfire:dragon_skull".to_string(),
        Arc::new(DragonSkullRenderer),
    );
    event.renderers.register(
        "iceandfire:dragon_skull_ice".to_string(),
        Arc::new(IceDragonSkullRenderer),
    );
}
