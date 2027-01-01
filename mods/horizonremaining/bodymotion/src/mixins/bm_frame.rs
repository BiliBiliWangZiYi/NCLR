// The frame hook: refresh settings (and the local player's
// powder-snow flag) for the animation half, once a frame.
fn bm_frame(game: &mut crate::game::Game<'_>) {
    // The settings screen's frame: sounds and closing.
    crate::game::native_bm_screen::frame(game);
    // Hold the settings borrow for the whole hook instead of copying them:
    // the item lists would otherwise be cloned every frame.
    bodymotion::glue::with_settings(|s| {
    use bodymotion::runtime as m;
    use crate::game::native_bm_anim as anim;
    anim::set_bm(anim::BmSettings {
        master: s.enabled,
        eat_drink: s.eat_drink,
        ladder: s.ladder,
        rotate_to_ladder: s.rotate_to_ladder,
        ladder_amplifier: s.ladder_amplifier,
        ladder_arm_height: s.ladder_arm_height,
        ladder_arm_speed: s.ladder_arm_speed,
        boat: s.boat,
        item_swap: s.item_swap,
        burning: s.burning,
        freezing: s.freezing,
        crawling: s.crawling,
        sleep: s.sleep,
        maps: s.maps,
        lanterns: s.animate_lanterns,
        offhand_hiding: s.offhand_hiding,
        hug: s.hug,
        pet: s.pet,
        naruto: s.naruto,
        falling: s.falling,
        horse: s.horse,
        horse_leg: s.horse_leg,
        rotation_lock: s.rotation_lock,
        rotation_mode: match s.rotation_mode {
            m::RotationLock::None => anim::RotationLock::None,
            m::RotationLock::Fixed => anim::RotationLock::Fixed,
            m::RotationLock::Smooth => anim::RotationLock::Smooth,
        },
        limit_rotation_fp: s.limit_rotation_fp,
        rotation_everyone: s.rotation_everyone,
        max_normal_angle: s.max_normal_angle,
        max_blocking_angle: s.max_blocking_angle,
        clamp_crossbow: s.clamp_crossbow,
        tweak_elytra: s.tweak_elytra,
        smoothing: s.smoothing,
        disable_leg_smoothing: s.disable_leg_smoothing,
        smoothing_speed: s.smoothing_speed,
        hold_up_mode: match s.hold_up_mode {
            m::HoldUpMode::Config => anim::HoldUpMode::Config,
            m::HoldUpMode::All => anim::HoldUpMode::All,
            m::HoldUpMode::None => anim::HoldUpMode::None,
            m::HoldUpMode::ConfigInverted => anim::HoldUpMode::ConfigInverted,
        },
        hold_up_target: match s.hold_up_target {
            m::HoldUpTarget::None => anim::HoldUpTarget::None,
            m::HoldUpTarget::Camera => anim::HoldUpTarget::Camera,
        },
        hold_up_item_offset: s.hold_up_item_offset,
        hold_up_camera_offset: s.hold_up_camera_offset,
        hold_up_only_self: s.hold_up_only_self,
    });
    // The Hold Up Items list (the tab's toggles).
    anim::set_holding_list(&s.holding_items);
    anim::set_lantern_list(&s.lantern_items);

    let Some(p) = game.player.as_mut() else {
        anim::set_powder_snow(false);
        anim::set_fire_ticks(0);
        anim::set_climbing(false);
        anim::set_ladder_lock(false);
        anim::set_burning(false);
        anim::set_freezing(false);
        anim::set_local_sprinting(false);
        anim::set_local_spin(false);
        anim::set_local_dying(false);
        anim::set_local_falling(false, 0.0, 0.0);
        anim::set_local_k(1.0);
        anim::set_offhand_crossbow(false, 25.0);
        anim::set_hug(false);
        anim::set_pet(false, None);
        anim::set_horse_riders(Default::default());
        anim::set_horse_pump(0.0);
        anim::set_horse_stand(0.0);
        crate::game::native_bm_lantern::reset();
        anim::reset_animation_state();
        return;
    };

    // LadderAnimation: onClimbable && !onGround && lastClimbable is a
    // ladder or trapdoor. `last_climbable` is set only when the player is on
    // a climbable block, so its presence stands in for `climbable()`.
    // `PlayerMotion.on_climbable` is the client's own `onClimbable()` result
    // for this tick; not on the ground, it means the player is climbing
    // (matching `onClimbable() && !onGround`).
    let climbing = p.on_climbable && !p.ground.on_ground;
    // The body locks to the ladder's own block: its `facing` points away from
    // the wall, so the player faces the opposite way. `last_climbable` is the
    // block the player occupies, so its position is the ladder itself. Vines
    // and scaffolding have no `facing` and keep the vanilla body and head.
    let mut ladder_face = 0.0;
    let mut ladder_lock = false;
    if climbing
        && let Some(pos) = p.last_climbable
    {
        let id = game.world.block(pos.x, pos.y, pos.z);
        if let Some(state) = game.pack.assets.registry.state(id)
            && let Some(facing) = state.properties.get("facing")
        {
            ladder_face = match facing.as_str() {
                "north" => 0.0,
                "south" => std::f32::consts::PI,
                "west" => 3.0 * std::f32::consts::FRAC_PI_2,
                "east" => std::f32::consts::FRAC_PI_2,
                _ => 0.0,
            };
            ladder_lock = true;
        }
    }
    anim::set_climbing(climbing);
    anim::set_ladder_face(ladder_face);
    // `enableRotateToLadder`: only then does the body lock and the head clamp.
    let ladder_lock = ladder_lock && s.rotate_to_ladder;
    anim::set_ladder_lock(ladder_lock);
    // The model's world yaw is what actually turns the body: lock it to the
    // ladder so the player's own turning does not rotate it.
    if climbing && ladder_lock && s.enabled && s.ladder {
        if let Some(m) = game.player_model.as_mut() {
            let deg = ladder_face.to_degrees();
            m.body_yaw = deg;
            m.previous_body_yaw = deg;
        }
    }

    // The Freezing effect (from powder snow) is active while the freeze timer
    // ticks, not only while standing inside the block.
    let freezing = p.ticks_frozen > 0 && p.can_freeze();
    anim::set_freezing(freezing);

    // BurningAnimation: on fire without fire resistance.
    let burning = p.fire_ticks > 0 && !p.status.fire_resistance;
    anim::set_burning(burning);

    // FreezingAnimation: the local player stands in powder snow (the
    // game already tracks it on `PlayerMotion`). BurningAnimation reads the
    // local player's remaining fire ticks, since the model's own field is
    // only synced for remote players.
    anim::set_powder_snow(p.in_powder_snow);
    anim::set_fire_ticks(p.fire_ticks);

    // ItemSwapAnimation: the hands traded since the last frame.
    let main = game.inventory[game.selected]
        .as_ref()
        .map(|s| s.item.clone());
    let off = game.offhand.as_ref().map(|s| s.item.clone());
    let age = game.player_model.as_ref().map_or(0, |m| m.age);
    anim::update_hands(age as f32, main, off);

    // BoatAnimation: the boat the local player rides, and its paddles.
    let boat = game
        .riding
        .and_then(|id| game.boats.iter().find(|b| b.id == id))
        .map(|b| (b.paddling, b.paddles));
    anim::update_boat(boat);

    // The local player's mob entry: the use/block/sprint extras the synced
    // fields carry for it too.
    anim::set_local_sprinting(p.sprinting);
    anim::set_local_spin(p.auto_spin_attack_ticks > 0);
    anim::set_local_dying(p.health.dead_or_dying());
    anim::set_local_k((p.velocity.length_squared() as f32 / 0.2).powi(3).max(1.0));

    // The game tracks the loaded crossbow and its charge time in the main hand
    // only (`Perspective::update_model`); the mod mirrors the off-hand pose and
    // hides the main-hand map from these.
    let (off_charged, off_charge_max) = game.offhand.as_ref().map_or((false, 25.0), |s| {
        let level = s
            .enchantments()
            .iter()
            .find(|(id, _)| &**id == "minecraft:quick_charge")
            .map_or(0, |(_, l)| *l);
        (
            &*s.item == "minecraft:crossbow"
                && s.data().is_some_and(|d| !d.charged.is_empty()),
            (25.0 - 5.0 * level as f32).max(1.0),
        )
    });
    anim::set_offhand_crossbow(off_charged, off_charge_max);

    // Falling: free fall, not gliding, climbing, flying (creative or
    // spectator) or swimming. The spread scales with the fall's vertical
    // speed; the trigger needs more than 4 blocks of fall distance.
    let falling_ok = !p.fall_flying
        && !p.ground.on_ground
        && !climbing
        && !p.flying
        && !p.spectator
        && !p.swimming;
    let fall_speed = if falling_ok {
        (-p.velocity.y) as f32
    } else {
        0.0
    };
    anim::set_local_falling(
        falling_ok && p.fall_distance > 4.0,
        fall_speed,
        game.player_model.as_ref().map_or(0.0, |m| m.age as f32),
    );

    // HorseAnimation: the mob ids riding a horse-family mount.
    //
    // the mod checks the mount is saddled (`AbstractHorse.isSaddled`),
    // but riding is only possible on a saddled mount anyway, and the flag is
    // not always synced to the client's mob list yet.
    let is_horse = |m: &horizon_client_lib::mobs::Mob| {
        matches!(
            m.kind.id.as_str(),
            "minecraft:horse"
                | "minecraft:donkey"
                | "minecraft:mule"
                | "minecraft:skeleton_horse"
                | "minecraft:zombie_horse"
                | "minecraft:llama"
                | "minecraft:trader_llama"
                | "minecraft:camel"
        )
    };
    let mut riders = crate::fast_hash::FxHashSet::default();
    // Mount kinds first: one pass, then each rider is checked against the set
    // instead of scanning every mob for its mount.
    let horse_ids: crate::fast_hash::FxHashSet<u32> = game
        .mobs
        .iter()
        .filter(|m| is_horse(m))
        .map(|m| m.id)
        .collect();
    let mut horse_walk = 0.0;
    let mut horse_standing = false;
    let mut ridden = false;
    if let Some(v) = game.riding
        && horse_ids.contains(&v)
        && let Some(vm) = game.mobs.iter().find(|m| m.id == v)
    {
        riders.insert(0);
        ridden = true;
        horse_walk = vm.limb_position;
        // `AbstractHorse.isStanding`: the synced rear flag.
        horse_standing = vm.extra.counter > 0;
        // The rear animation (`AbstractHorse.standAnim`): the horse's body
        // pitches up by 45°, and the rider's legs follow it.
        anim::set_horse_stand(vm.anim.lerp(1, game.clock.fraction() as f32));
        // The pump follows the mount's horizontal speed (0 when idle or
        // mid-jump), so the rider's legs and arms stop with it.
        let vel = vm.velocity;
        let speed = ((vel.x * vel.x + vel.z * vel.z).sqrt() / 0.25) as f32;
        anim::set_horse_pump(speed.clamp(0.0, 1.0));
    }
    for m in game.mobs.iter() {
        if m.extra.mount.is_some_and(|v| horse_ids.contains(&v)) {
            riders.insert(m.id);
        }
    }
    anim::set_horse_riders(riders);
    anim::set_horse_walk(horse_walk);
    anim::set_horse_standing(horse_standing);
    if !ridden {
        anim::set_horse_stand(0.0);
    }
    if !ridden || horse_standing {
        anim::set_horse_pump(0.0);
    }

    // HugAnimation: aim at another player and hold the middle mouse button.
    // PetAnimation: crouch with a wolf or cat in front of the eyes, on about
    // the same height. A ray along the view vector stands in for the vanilla's
    // entity hit test.
    let middle_held = game.screen == crate::game::Screen::Playing
        && game
            .physical_buttons
            .contains(&winit::event::MouseButton::Middle);
    let mut hug = false;
    let mut pet = false;
    let mut pet_target: Option<[f32; 3]> = None;
    let mut best_pet = f64::INFINITY;
    if (p.local_crouching || middle_held)
        && !climbing
        && !boat.map_or(false, |(paddling, _)| paddling[0] || paddling[1])
    {
        let yaw = p.yaw.to_radians() as f64;
        let pitch = p.pitch.to_radians() as f64;
        let view = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let eye_height = if p.local_crouching { 1.27 } else { 1.62 };
        let eye = [
            p.position.x,
            p.position.y + eye_height,
            p.position.z,
        ];
        for m in game.mobs.iter() {
            if m.removed || m.id == 0 {
                continue;
            }
            let center = [
                m.position.x,
                m.position.y + m.kind.height / 2.0,
                m.position.z,
            ];
            let rel = [center[0] - eye[0], center[1] - eye[1], center[2] - eye[2]];
            let t = rel[0] * view[0] + rel[1] * view[1] + rel[2] * view[2];
            if !(0.0..=2.0).contains(&t) {
                continue;
            }
            let perp = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2] - t * t).max(0.0).sqrt();
            if perp > m.kind.width / 2.0 + 0.35 {
                continue;
            }
            let dy = (m.position.y - p.position.y).abs();
            if middle_held && m.kind.id == "minecraft:player" && dy < 1.2 {
                hug = true;
            }
            if p.local_crouching
                && matches!(m.kind.id.as_str(), "minecraft:wolf" | "minecraft:cat")
                && dy < 1.2
            {
                pet = true;
                // The hand reaches for the animal's center, so it follows it as
                // it moves. The offset is from the model's root (the feet),
                // and `target_in_model` rotates it by the interpolated body
                // yaw, so a pet beside or behind the player turns the hand the
                // right way.
                let d2 = rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2];
                if d2 < best_pet {
                    best_pet = d2;
                    pet_target = Some([
                        (center[0] - p.position.x) as f32,
                        (center[1] - p.position.y) as f32,
                        (center[2] - p.position.z) as f32,
                    ]);
                }
            }
        }
    }
    anim::set_hug(hug);
    anim::set_pet(pet, pet_target);

    // The rotation lock: the body follows the head. The
    // camera entity obeys `limitRotationLockToFP`; other players need
    // `applyRotationLockToEveryone`.
    if s.enabled {
        if let Some(m) = game.player_model.as_mut() {
            anim::rotate_local_body(m, game.camera_type.is_first_person());
        }
        anim::rotate_remote_bodies(game.mobs.iter_mut());
    }

    // `tick_player_model` copies the hands into the model once a tick. A slot
    // switch between ticks would draw the new item in the old item's pose
    // (a lantern held up, a map in front) for that frame. Follow the live
    // inventory instead: the pose and the 3D item draws see the switch at once.
    // Compare before copying: a filled map's stack carries its decorations,
    // and cloning it every frame is needless work.
    if let Some(m) = game.player_model.as_mut() {
        let live_main = game.inventory[game.selected].as_ref();
        if m.extra.main_hand_stack() != live_main {
            m.extra.set_main_hand_stack(live_main.cloned());
        }
        // The whole stack, not just its id: a filled map's data carries the
        // map id the flat-icon resolver checks, and `set_slot_id` would drop it.
        let live_off = game.offhand.as_ref();
        if m.extra.slot_stack(crate::game::shield::OFFHAND_SLOT) != live_off {
            m.extra
                .set_slot_stack(crate::game::shield::OFFHAND_SLOT, live_off.cloned());
        }
    }
    // Warm the local player's held maps for the 3D draw: `warm_bm` runs on
    // the remote-entity pass, which never covers the own body.
    for slot in [game.selected, crate::game::shield::OFFHAND_SLOT] {
        if let Some(stack) = game.__horizon_mixins_bodymotion_stack_in(slot)
            && let Some(id) = stack.data().and_then(|d| d.map_id)
            && let Some(rect) = game.__horizon_mixins_bodymotion_map_texture(id)
        {
            crate::game::native_bm_maps::remember_rect(id, rect);
        }
    }

    // The animation reaches the model as its BodyPose, applied after the
    // vanilla pose (Horizon's own emote poses are left alone). The inventory
    // and creative screens draw that model as their picture, so there the
    // game's own pose is kept and ours is dropped: the world pose would be
    // drawn in the screen's box at the wrong angle.
    let alpha = game.clock.fraction() as f32;
    let picture = anim::picture_screen(game);
    if let Some(m) = game.player_model.as_mut() {
        if picture {
            anim::clear_emote(m);
        } else {
            anim::set_emote(m, alpha);
        }
    }
    for m in game.mobs.iter_mut() {
        anim::set_emote(m, alpha);
    }

    // Forget per-mob animation state for entities that left the world this
    // frame (fall data, rotation ticks, smoothing, lantern springs).
    let mut alive = crate::fast_hash::FxHashSet::default();
    if let Some(m) = game.player_model.as_ref() {
        alive.insert(m.id);
    }
    for m in &game.mobs {
        alive.insert(m.id);
    }
    anim::prune_stale(&alive);
    crate::game::native_bm_lantern::prune_stale(&alive);
    });
}
