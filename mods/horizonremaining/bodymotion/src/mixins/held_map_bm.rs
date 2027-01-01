// Draws a filled map held in a player's or mannequin's hand as a flat board
// instead of the item icon, and an empty map as its paper. Inlined at the
// start of `held_item_geometry`; `map_hide_bm` then makes the resolver return
// an empty state for the same third-person map so the flat icon is not drawn.
fn bm_held_map(
    game: &crate::game::Game<'_>,
    mob: &horizon_client_lib::mobs::Mob,
    camera: glam::DVec3,
    alpha: f64,
    light: u32,
    out: &mut Vec<crate::mesher::Vertex>,
) {
    use bodymotion::glue as glue;
    if !glue::maps_enabled() {
        return;
    }
    // The inventory and creative screens draw the held item as part of their
    // picture; there the vanilla icon is kept instead of the 3D board.
    if crate::game::native_bm_anim::picture_screen(game) {
        return;
    }
    if &*mob.kind.id != "minecraft:player"
        && mob.species() != horizon_client_lib::mobs::Species::Mannequin
    {
        return;
    }
    // While a bow or crossbow is charging, both arms aim the weapon, so the
    // 3D map is skipped; `map_hide_bm` keeps the flat icon hidden too. The
    // same goes for a loaded crossbow held up in either hand. The game tracks
    // the loaded crossbow in the main hand only, so the local off hand reads
    // its stack here; a remote off hand has no stack data.
    let local_player = game
        .player_model
        .as_ref()
        .is_some_and(|p| std::ptr::eq(p, mob));
    let using_hand: Option<&str> = if mob.extra.using_off_hand {
        mob.extra.off_hand_id()
    } else {
        mob.extra.main_hand_id()
    };
    let main_charged =
        mob.extra.main_hand_id() == Some("minecraft:crossbow") && mob.extra.charged;
    let off_charged = local_player
        && game.offhand.as_ref().is_some_and(|s| {
            &*s.item == "minecraft:crossbow"
                && s.data().is_some_and(|d| !d.charged.is_empty())
        });
    let two_handed = (mob.extra.using_item > 0
        && matches!(
            using_hand,
            Some("minecraft:bow") | Some("minecraft:crossbow")
        ))
        || main_charged
        || off_charged;
    if two_handed {
        return;
    }
    let data = game.res.mob_data();
    for (item, off_hand) in [
        (mob.extra.main_hand_id(), false),
        (mob.extra.off_hand_id(), true),
    ] {
        let Some(item) = item else { continue };
        // An empty map stays vanilla: a flat item, never the 3D map render.
        if item == "minecraft:map" {
            continue;
        }
        let left = off_hand != mob.main_arm_left();
        let stack: &crate::items::ItemStack = if local_player {
            let Some(stack) = game.__horizon_mixins_bodymotion_stack_in(if off_hand {
                super::shield::OFFHAND_SLOT
            } else {
                game.selected
            }) else {
                continue;
            };
            stack
        } else {
            let slot = if off_hand {
                horizon_items::equipment::OFFHAND
            } else {
                horizon_items::equipment::MAINHAND
            };
            let Some(stack) = mob.extra.slot_stack(slot) else {
                continue;
            };
            stack
        };
        let main_hand = !off_hand;
        // While a Body Motion animation claims the arms (swimming, elytra,
        // falling, climbing, riding, eating, ...), the map rides the hand like
        // any held item, one-handed, so the arm keeps its own animation and the
        // map stays fixed in the palm. The model's captured state knows which
        // animation is active; the mob's own fields are the fallback for
        // previews that carry no captured state. The swim amount, not
        // `in_water`, says whether the player is actually swimming: floating
        // or wading keeps the two-handed land pose.
        let swimming = mob.extra.swim.amount(alpha as f32) > 0.0;
        let falling = !mob.on_ground && mob.velocity.y < -0.5;
        let special = swimming || mob.extra.fall_flying || falling;
        let captured = mob.emote.as_ref().and_then(|pose| {
            (&**pose as &dyn core::any::Any)
                .downcast_ref::<crate::game::native_bm_anim::BmPose>()
                .map(|pose| &pose.0)
        });
        let rides = captured.map_or(special, crate::game::native_bm_anim::map_rides_hand);
        // Only the poses that throw the arm around (swimming, elytra, the
        // falling flail) strap the board to the hand's own axes. The calmer
        // poses (riding, rowing, climbing, eating) keep the board's usual
        // one-handed pose, upright on the body like a map in the other hand;
        // strapping it there would lay it flat along a bent wrist.
        let strapped = rides && special;
        let off_hand_empty = main_hand && mob.extra.off_hand_id().is_none();
        let two_handed = main_hand && off_hand_empty;
        // A map in the other hand too: spread the two apart.
        let other_map = if off_hand {
            mob.extra.main_hand_id() == Some("minecraft:map")
        } else {
            mob.extra.off_hand_id() == Some("minecraft:map")
        };
        let Some(hand) =
            horizon_client_lib::mobs::render::held_item_transform(mob, alpha as f32, camera, data, left)
        else {
            continue;
        };
        // The board follows the body's drawn yaw (interpolated the same way the
        // model is), not the head yaw, so it does not swing when the camera turns.
        // Its two-handed pitch follows the head's, so it comes up to the face
        // when the player looks down and sinks away when they look up.
        let yaw = horizon_client_lib::mobs::anim::body_rot(mob, alpha as f32);
        let pitch = mob.previous_head_pitch
            + (mob.head_pitch - mob.previous_head_pitch) * alpha as f32;
        // Any of those animations takes the hands, so a board that would span
        // the body is carried one-handed in its own hand, small like a
        // one-handed map.
        let board_two_handed = two_handed && !rides;
        let m = crate::game::native_bm_render::held_map_matrix(
            hand,
            board_two_handed,
            other_map,
            left,
            yaw,
            pitch,
            strapped,
        );
        let Some(id) = stack.data().and_then(|d| d.map_id) else {
            continue;
        };
        let Some(rect) = crate::game::native_bm_maps::map_rect(game, id) else {
            continue;
        };
        crate::game::native_bm_maps::map_quads(game, id, rect, false, m, light, out);
    }
}
