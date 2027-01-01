// O Pillager com uma arma do mod: o jogo so estica os bracos dele com a besta do proprio jogo, entao o mod esconde
// os bracos e a arma originais e desenha os dele, com os angulos da pose de besta carregada.

use crate::locks::MutexExt;
use crate::{animation, guns};
use mod_api::*;
use std::collections::BTreeSet;
use std::f32::consts::FRAC_PI_2;
use std::sync::Mutex;

// Quem foi desenhado com os bracos do mod neste quadro: a arma original dele nao aparece.
static POSED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

// O desenho dos mods so enxerga o atlas da interface; `assets/scguns/atlases/illager.json` poe nele a textura do
// proprio jogo, com este nome.
const TEXTURE: &str = "scguns:gui/atlases/illager/scguns/pillager";
// A escala com que o jogo desenha os illagers, e a altura da origem do modelo.
const SCALE: f32 = 0.9375;
const HEIGHT: f32 = 1.501;

pub fn atlas(atlases: &mut Vec<TextureAtlasRegistration>) {
    if let Ok(id) = Identifier::parse("scguns:illager") {
        atlases.push(TextureAtlasRegistration {
            atlas: id.clone(),
            definition: id,
        });
    }
}

pub fn pre(host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) {
    let mob = event.entity;
    if mob.kind != "minecraft:pillager" {
        return;
    }
    POSED.guard().remove(&mob.id);
    if mob.death_time > 0 {
        return;
    }
    let Some(stack) = host
        .entity(mob.id)
        .and_then(|entity| host.living(entity))
        .and_then(|living| living.hand_item(host, Hand::Main))
    else {
        return;
    };
    if guns::gun_id(host, &stack).is_none() {
        return;
    }
    let head_yaw = mob.head_yaw.clamp(-60.0, 60.0).to_radians();
    let pitch = mob.pitch.clamp(-80.0, 80.0).to_radians();
    // `CrossbowHold` do jogo: (ombro, giro x, giro y) de cada braco, no espaco do modelo.
    let right = (-5.0, -FRAC_PI_2 + 0.1 + pitch, -0.3 + head_yaw);
    let left = (5.0, -1.5 + pitch, 0.6 + head_yaw);

    let draw = &mut *event.draw;
    draw.push();
    draw.scale([SCALE; 3]);
    // Do espaco dos pes (y para cima, frente +z) para o do modelo (y para baixo, frente -z).
    draw.translate([0.0, HEIGHT, 0.0]);
    draw.rotate_about([1.0, 0.0, 0.0], 180.0, [0.0; 3]);
    let mut drew = false;
    for ((shoulder, x_rot, y_rot), mirrored) in [(right, false), (left, true)] {
        draw.push();
        draw.translate([shoulder / 16.0, 2.0 / 16.0, 0.0]);
        draw.rotate_about([0.0, 1.0, 0.0], y_rot.to_degrees(), [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], x_rot.to_degrees(), [0.0; 3]);
        let x = if mirrored { -1.0 } else { -3.0 };
        for (corners, mut uv) in animation::arm_faces([x, -2.0, -2.0], [4.0, 12.0, 4.0], [40.0, 46.0], 0.0) {
            if mirrored {
                uv.swap(0, 2);
            }
            drew |= draw.quad(TEXTURE, corners, uv, 0xFFFFFF);
        }
        // A arma vai na mao direita, como a camada de item do jogo a coloca. So depois de o braco aparecer.
        if !mirrored && drew {
            draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
            draw.translate([1.0 / 16.0, 2.0 / 16.0, -10.0 / 16.0]);
            draw.item(&stack, ItemDisplayContext::ThirdPersonRightHand, None, 0);
        }
        draw.pop();
    }
    draw.pop();
    // Sem textura, fica o desenho original.
    if drew {
        for part in ["arms", "right_arm", "left_arm"] {
            let _ = event.hidden.hide_named(part);
        }
        POSED.guard().insert(mob.id);
    }
}

pub fn equipment(event: &mut RenderWornEquipmentEvent<'_>) {
    if POSED.guard().contains(&event.entity.id) {
        event
            .equipment
            .hide(EquipmentRenderSlot::MainHand, EquipmentRenderPart::Base);
    }
}
