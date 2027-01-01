// Headshots for bullets and other projectiles (1.5x). Head boxes of vanilla creatures from the original mod.
// Linked to: guns (`fly`), lib (projectile and damage hooks), tag `scguns:no_head`.

use super::*;

pub const MULTIPLIER: f32 = 1.5;
const NO_HEAD: &str = "scguns:no_head";

// (entity, width, height, height above the feet, distance forward along the body)
const HEADS: [(&str, f64, f64, f64, f64); 37] = [
    ("zombie", 8.0, 8.0, 24.0, 0.0),
    ("zombified_piglin", 8.0, 8.0, 24.0, 0.0),
    ("husk", 8.0, 8.0, 24.0, 0.0),
    ("piglin", 8.0, 8.0, 24.0, 0.0),
    ("skeleton", 8.0, 8.0, 24.0, 0.0),
    ("wither_skeleton", 8.0, 8.0, 26.0, 0.0),
    ("stray", 8.0, 8.0, 24.0, 0.0),
    ("drowned", 8.0, 8.0, 24.0, 0.0),
    ("creeper", 8.0, 8.0, 18.0, 0.0),
    ("spider", 8.0, 8.0, 5.0, 7.0),
    ("villager", 8.0, 9.0, 23.0, 0.0),
    ("zombie_villager", 8.0, 9.0, 23.0, 0.0),
    ("vindicator", 8.0, 9.0, 23.0, 0.0),
    ("evoker", 8.0, 9.0, 23.0, 0.0),
    ("pillager", 8.0, 9.0, 23.0, 0.0),
    ("illusioner", 8.0, 9.0, 23.0, 0.0),
    ("wandering_trader", 8.0, 9.0, 23.0, 0.0),
    ("witch", 8.0, 9.0, 23.0, 0.0),
    ("sheep", 7.5, 8.0, 15.0, 9.5),
    ("chicken", 4.0, 6.0, 9.0, 5.0),
    ("cow", 7.5, 8.0, 16.0, 10.5),
    ("mooshroom", 7.5, 8.0, 16.0, 10.5),
    ("pig", 8.0, 8.0, 8.0, 10.0),
    ("horse", 10.0, 10.0, 26.0, 16.0),
    ("skeleton_horse", 10.0, 10.0, 26.0, 16.0),
    ("donkey", 7.5, 8.0, 20.0, 13.0),
    ("mule", 7.5, 8.0, 21.0, 14.0),
    ("llama", 8.0, 8.0, 26.0, 10.0),
    ("trader_llama", 8.0, 8.0, 26.0, 10.0),
    ("polar_bear", 9.0, 9.0, 12.0, 20.0),
    ("snow_golem", 10.0, 10.0, 20.5, 0.0),
    ("turtle", 6.0, 5.0, 1.0, 10.0),
    ("iron_golem", 8.0, 10.0, 33.0, 3.5),
    ("phantom", 6.0, 3.0, 1.5, 6.5),
    ("hoglin", 14.0, 16.0, 7.0, 19.0),
    ("zoglin", 14.0, 16.0, 7.0, 19.0),
    ("zombie_horse", 10.0, 10.0, 26.0, 16.0),
];

pub(super) fn head_box(host: &mut dyn ServerHost, entity: EntityRef) -> Option<[[f64; 3]; 2]> {
    let kind = entity.kind(host)?.id(host);
    if host.entity_type_in_tag(&kind, NO_HEAD) {
        return None;
    }
    let feet = entity.position(host)?;
    let eye = entity.eye_position(host)?;
    let [low, high] = entity.bounding_box(host)?;
    let (width, height) = (high[0] - low[0], high[1] - low[1]);
    let around = |center: [f64; 3], half: f64, down: f64, up: f64| {
        [
            [center[0] - half, center[1] - down, center[2] - half],
            [center[0] + half, center[1] + up, center[2] + half],
        ]
    };
    // Players: around the eyes, so crouching and swimming work.
    if kind == "minecraft:player" {
        return Some(around(eye, 0.25, 0.12, 0.38));
    }
    let yaw = f64::from(entity.body_yaw(host).unwrap_or(0.0)).to_radians();
    let ahead = [-yaw.sin(), 0.0, yaw.cos()];
    let known = kind.strip_prefix("minecraft:").and_then(|name| {
        HEADS.iter().find(|(known, ..)| *known == name)
    });
    // A creature much shorter than its eye table says is a baby: use the eyes for it.
    if let Some(&(_, w, h, y, z)) = known {
        if height * 16.0 >= y * 0.75 || z > 0.0 {
            let center = [
                feet[0] + ahead[0] * z / 16.0,
                feet[1],
                feet[2] + ahead[2] * z / 16.0,
            ];
            let half = w / 32.0;
            return Some(around(center, half, -y / 16.0, (y + h) / 16.0));
        }
    }
    // Anything else: a box on the eyes, sized by the body; long bodies have the head in front.
    let size = (width * 0.75).clamp(0.25, 0.6);
    let forward = if width > height * 0.7 { width / 2.0 } else { 0.0 };
    let center = [
        eye[0] + ahead[0] * forward,
        eye[1],
        eye[2] + ahead[2] * forward,
    ];
    Some(around(center, size / 2.0, size / 2.0, size / 2.0))
}

// Whether the segment `from`-`to` goes through the box, and where (0 to 1).
pub(super) fn crosses(from: [f64; 3], to: [f64; 3], corners: [[f64; 3]; 2]) -> Option<f64> {
    let (mut enter, mut exit) = (0.0_f64, 1.0_f64);
    for axis in 0..3 {
        let low = corners[0][axis] - 0.03;
        let high = corners[1][axis] + 0.03;
        let step = to[axis] - from[axis];
        if step.abs() < 1e-12 {
            if from[axis] < low || from[axis] > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - from[axis]) / step, (high - from[axis]) / step);
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
    }
    (enter <= exit).then_some(enter)
}

// The critical hit sparks and sound.
pub(super) fn effects(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    send_burst(host, level, "minecraft:crit", at, 0.2, 0.3, 10, 0.0);
    let _ = level.play_sound(
        host,
        "minecraft:entity.player.attack.crit",
        at,
        SoundSource::Players,
        0.8,
        1.0,
    );
}

// Other projectiles: (projectile, target) pairs that hit a head and still have to deal their damage.
static PENDING: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

// A projectile is about to hit something: remember it if its path crosses the head.
pub fn impact(host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) {
    let Some(target_id) = event.entity else {
        return;
    };
    let (Some(projectile), Some(target), Some(level)) = (
        host.entity(event.projectile),
        host.entity(target_id),
        host.level(event.dimension),
    ) else {
        return;
    };
    let (Some(at), Some(velocity)) = (projectile.position(host), projectile.velocity(host)) else {
        return;
    };
    let Some(head) = head_box(host, target) else {
        return;
    };
    let from = std::array::from_fn(|axis| at[axis] - velocity[axis] * 0.5);
    let to = std::array::from_fn(|axis| at[axis] + velocity[axis] * 1.5);
    if crosses(from, to, head).is_none() {
        return;
    }
    {
        let mut pending = PENDING.guard();
        if pending.len() >= 64 {
            pending.remove(0);
        }
        pending.push((event.projectile, target_id));
    }
    effects(host, level, event.at);
}

// The damage of a projectile remembered above is multiplied.
pub fn damage(event: &mut LivingIncomingDamageEvent<'_>) {
    let mut pending = PENDING.guard();
    let found = pending.iter().position(|&(projectile, target)| {
        i64::from(projectile) == i64::from(event.source.direct)
            && i64::from(target) == i64::from(event.entity)
    });
    if let Some(index) = found {
        pending.remove(index);
        let _ = event.container.scale_original(MULTIPLIER);
    }
}
