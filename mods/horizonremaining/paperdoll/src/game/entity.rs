// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// `GuiGraphicsExtractor.entity` for the paper doll: the player `mob`, already posed, with all the layers
// of `AvatarRenderer`, as Horizon's own `draw_player_preview` submits them.

use super::*;
use mod_paperdoll::mixin::client::submit_node_collection_mixin::submit_model;

const FULL_BRIGHT: u32 = 240 | 240 << 8;

pub(in crate::game) fn draw(
    game: &Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
    mut m: Mob,
    view: mod_api::GuiEntityView,
    [cx, cy]: [f32; 2],
    camera_x_rot: f32,
) {
    m.extra.vehicle_body = None;
    // `AvatarRenderer.getRenderOffset`: a crouching player is drawn 2/16 lower.
    let lower = if m.extra.crouching { 0.125 } else { 0.0 };
    let camera = glam::DVec3::new(m.position.x, m.position.y + lower, m.position.z);
    let atlas = &game.gui.atlas;
    let lookup = |name: &str| atlas.sprites.get(name).map(|r| [r.u0, r.v0, r.u1, r.v1]);
    let mut verts = Vec::new();
    let layer_plan = game.entity_layer_plan(&m);
    let _stock_layers = (!layer_plan.hidden.is_empty())
        .then(|| horizon_client::mobs::stock_layer_mask::StockLayerScope::enter(layer_plan.hidden));
    let mut parts = None;
    let want_parts = layer_plan.layers.is_some();
    let (data, armour) = (game.res.mob_data(), game.player_armor_layers());
    let _model_posed = game.mod_model_posed_scope(true);
    let dynamic_skin = m.skin.as_deref().and_then(|s| game.dynamic_textures.lookup(s).map(|(h, _)| h));
    horizon_client::mobs::cem_anim::in_gui(|| {
        horizon_client::mobs::render::with_dynamic_skin(dynamic_skin, || {
            horizon_client::mobs::render::render_with_hidden(
                &m,
                1.0,
                camera,
                &lookup,
                FULL_BRIGHT,
                data,
                &Default::default(),
                &armour,
                Default::default(),
                want_parts.then_some(&mut parts),
                &mut verts,
            );
        });
    });
    let chest = game.armor[1].as_ref().map(|s| &*s.item);
    let name = game.own_profile_name();
    game.player_cape_geometry(&m, chest, camera, 1.0, FULL_BRIGHT, &mut verts);
    game.player_ears_geometry(&m, &name, camera, 1.0, FULL_BRIGHT, &mut verts);
    game.own_layers_geometry(
        &m,
        horizon_hooks::players::Pass::Picture,
        camera,
        glam::Vec3::ZERO,
        1.0,
        FULL_BRIGHT,
        &mut verts,
    );
    let wings_start = verts.len();
    game.player_elytra_geometry(&m, chest, camera, 1.0, FULL_BRIGHT, &mut verts);
    let wings = wings_start..verts.len();
    game.shoulder_parrots_geometry(&m, camera, 1.0, FULL_BRIGHT, &mut verts);
    // SubmitNodeCollectionMixin.submitModel: the models take the alpha; items (`submitItem`) don't.
    for v in &mut verts {
        v.color = submit_model(v.color);
    }
    game.held_item_geometry(&m, camera, 1.0, FULL_BRIGHT, false, None, &mut verts);
    game.head_item_geometry(&m, camera, 1.0, FULL_BRIGHT, false, &mut verts);
    let mut redrawn = Vec::new();
    if want_parts {
        let who = PlayerRender { name: &name, local: true };
        let stock_context = crate::game::native_entity_layers::StockLayerContext {
            hidden: layer_plan.hidden,
            modded_renderer: false,
            in_world: false,
            invisible: false,
            hidden_parts: Default::default(),
            first_person: None,
            player_name: Some(&name),
            local_player: true,
            in_gui: true,
        };
        redrawn = game.mod_layer_geometry(
            &m,
            Some(who),
            parts,
            layer_plan.layers,
            stock_context,
            1.0,
            camera,
            FULL_BRIGHT,
            &mut verts,
        );
    }
    let wings = if redrawn.is_empty() { std::slice::from_ref(&wings) } else { &redrawn[..] };
    let gui = glam::Mat4::from_translation(glam::Vec3::new(cx, cy, 0.0))
        * glam::Mat4::from_scale(glam::Vec3::new(view.size, view.size, -view.size))
        * glam::Mat4::from_translation(glam::Vec3::new(0.0, m.height() / 2.0 + view.offset_y, 0.0))
        * glam::Mat4::from_rotation_z(std::f32::consts::PI)
        * glam::Mat4::from_rotation_x(camera_x_rot.to_radians());
    let fire = game
        .player
        .as_ref()
        .filter(|p| p.fire_ticks > 0 && !p.spectator)
        .map(|p| (p.dimensions.width, p.dimensions.height));
    let glints = preview_glint_quads(&verts, gui, wings, game.glint_frame);
    let quads = player_preview_quads_no_cull(verts, gui, fire, &atlas.sprites, wings);
    emit_preview(batch, quads, glints, view.rect);
}
