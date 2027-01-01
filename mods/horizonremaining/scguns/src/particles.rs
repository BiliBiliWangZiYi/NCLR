// The `particles` block of a gun file and the math of the muzzle point and smoke ring. `KNOWN` lists the particle
// types a gun may use. Linked to: guns, effects.

use mod_api::serde_json::Value;

// The particle types a gun may use. The game only resolves particles at registration, before the
// gun data exists, so all of them are requested there (`guns::register_particles`) and a type not in this
// list cannot be used. To add one: put its name here. It must really exist: a Minecraft name that
// does not exist, or a mod name without its `assets/<namespace>/particles/<name>.json`, makes the game
// refuse the registration of all particles.
pub const KNOWN: &[&str] = &[
    "scguns:muzzle_flash",
    "scguns:gun_smoke",
    "minecraft:campfire_cosy_smoke",
    "minecraft:campfire_signal_smoke",
    "minecraft:smoke",
    "minecraft:splash",
    "minecraft:item",
    "minecraft:large_smoke",
    "minecraft:flame",
    "minecraft:small_flame",
    "minecraft:poof",
    "minecraft:cloud",
    "minecraft:crit",
];

// How many bursts a gun keeps: only so a wrong file does not fill memory.
const MAX_BURSTS: usize = 16;

// One particle burst of a shot.
#[derive(Debug, Clone, PartialEq)]
pub struct Burst {
    pub name: String,
    pub count: i32,
    pub spread: f64,
    pub speed: f64,
    // How many ticks after the shot the burst appears, and its offset from the muzzle point.
    pub delay: i32,
    pub offset: [f64; 3],
    // Radius of a horizontal ring around the muzzle point; 0 = ordinary burst.
    pub ring: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GunParticles {
    pub bursts: Vec<Burst>,
    // Muzzle point adjustment: [right, up, forward], in blocks.
    pub muzzle: [f64; 3],
}

impl GunParticles {
    pub fn read(json: &Value) -> GunParticles {
        let bursts = json
            .get("particles")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(burst).take(MAX_BURSTS).collect())
            .unwrap_or_default();
        GunParticles {
            bursts,
            muzzle: triple(json.get("muzzle")),
        }
    }
}

fn burst(entry: &Value) -> Option<Burst> {
    let name = entry.get("type")?.as_str()?;
    if !KNOWN.contains(&name) {
        return None;
    }
    // A missing or unusable number takes the default; one out of range is clamped.
    let number = |key: &str, default: f64, min: f64, max: f64| {
        entry
            .get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .unwrap_or(default)
            .clamp(min, max)
    };
    Some(Burst {
        name: name.to_string(),
        count: number("count", 1.0, 1.0, 64.0).round() as i32,
        spread: number("spread", 0.0, 0.0, 4.0),
        speed: number("speed", 0.0, 0.0, 2.0),
        delay: number("delay", 0.0, 0.0, 100.0).round() as i32,
        offset: triple(entry.get("offset")),
        ring: number("ring", 0.0, 0.0, 4.0),
    })
}

// One particle of the ring, with the original's math: offset from the muzzle and velocity.
// `rolls` are random numbers from 0 to 1.
pub fn ring_particle(ring: f64, spread: f64, rolls: [f64; 6]) -> ([f64; 3], [f64; 3]) {
    let [turn, reach, up, side, ahead, fast] = rolls;
    let angle = turn * std::f64::consts::TAU;
    let radius = ring * (0.8 + reach * 0.4);
    let offset = [
        angle.cos() * radius + (side - 0.5) * spread * 0.5,
        (up - 0.5) * spread,
        angle.sin() * radius + (ahead - 0.5) * spread * 0.5,
    ];
    let speed = 0.03 + fast * 0.02;
    let velocity = [offset[0] * speed, offset[1] * speed + 0.01, offset[2] * speed];
    (offset, velocity)
}

// Three finite numbers (-4 to 4), or nothing (no adjustment).
fn triple(value: Option<&Value>) -> [f64; 3] {
    let Some(list) = value.and_then(Value::as_array) else {
        return [0.0; 3];
    };
    if list.len() != 3 {
        return [0.0; 3];
    }
    let mut out = [0.0; 3];
    for (slot, item) in out.iter_mut().zip(list) {
        match item.as_f64().filter(|value| value.is_finite()) {
            Some(value) => *slot = value.clamp(-4.0, 4.0),
            None => return [0.0; 3],
        }
    }
    out
}

// The muzzle point in the world: `origin` (where the bullet starts) moved by `offset` = [right, up, forward] in
// the frame of `look`, the view direction. Without adjustment, or with a look without direction, returns `origin`.
pub fn muzzle_point(origin: [f64; 3], look: [f64; 3], offset: [f64; 3]) -> [f64; 3] {
    let length = (look[0] * look[0] + look[1] * look[1] + look[2] * look[2]).sqrt();
    if !(length > 1e-9) || offset == [0.0; 3] {
        return origin;
    }
    let forward = [look[0] / length, look[1] / length, look[2] / length];
    // The viewer's right: forward times the world's "up". Looking straight up or down there is no
    // definite right, and east is used.
    let (right_x, right_z) = (-forward[2], forward[0]);
    let flat = (right_x * right_x + right_z * right_z).sqrt();
    let right = if flat < 1e-6 {
        [1.0, 0.0, 0.0]
    } else {
        [right_x / flat, 0.0, right_z / flat]
    };
    // The viewer's "up": right times forward.
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    [
        origin[0] + right[0] * offset[0] + up[0] * offset[1] + forward[0] * offset[2],
        origin[1] + right[1] * offset[0] + up[1] * offset[1] + forward[1] * offset[2],
        origin[2] + right[2] * offset[0] + up[2] * offset[1] + forward[2] * offset[2],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn sem_bloco_nao_ha_particulas() {
        let particles = GunParticles::read(&json!({ "damage": 3 }));
        assert!(particles.bursts.is_empty());
        assert_eq!(particles.muzzle, [0.0; 3]);
    }

    #[test]
    fn le_as_rajadas_com_os_padroes_e_os_limites() {
        let particles = GunParticles::read(&json!({
            "particles": [
                { "type": "scguns:muzzle_flash" },
                { "type": "minecraft:campfire_cosy_smoke", "count": 15, "spread": 0.7 },
                { "type": "minecraft:smoke", "count": 9999, "spread": 99.0, "speed": -3.0 },
                { "type": "minecraft:flame", "count": "muitas", "spread": "largo" }
            ],
            "muzzle": [0.1, -0.2, 0.3]
        }));
        assert_eq!(particles.bursts.len(), 4);
        assert_eq!(particles.bursts[0], Burst { name: "scguns:muzzle_flash".into(), count: 1, spread: 0.0, speed: 0.0, delay: 0, offset: [0.0; 3], ring: 0.0 });
        assert_eq!(particles.bursts[1], Burst { name: "minecraft:campfire_cosy_smoke".into(), count: 15, spread: 0.7, speed: 0.0, delay: 0, offset: [0.0; 3], ring: 0.0 });
        assert_eq!((particles.bursts[2].count, particles.bursts[2].spread, particles.bursts[2].speed), (64, 4.0, 0.0));
        assert_eq!((particles.bursts[3].count, particles.bursts[3].spread), (1, 0.0)); // unusable: default
        assert_eq!(particles.muzzle, [0.1, -0.2, 0.3]);
    }

    #[test]
    fn delay_e_offset_de_cada_rajada() {
        let particles = GunParticles::read(&json!({ "particles": [
            { "type": "scguns:gun_smoke", "count": 12, "delay": 5, "offset": [0.1, 0.2, -0.3] },
            { "type": "scguns:muzzle_flash", "delay": 9999, "offset": [99.0, -99.0, 0.0] },
            { "type": "scguns:muzzle_flash", "delay": -4, "offset": [0.1, 0.2] },
            { "type": "scguns:muzzle_flash", "delay": "logo", "offset": "perto" }
        ]}));
        assert_eq!((particles.bursts[0].delay, particles.bursts[0].offset), (5, [0.1, 0.2, -0.3]));
        assert_eq!((particles.bursts[1].delay, particles.bursts[1].offset), (100, [4.0, -4.0, 0.0])); // clamped to the limits
        assert_eq!((particles.bursts[2].delay, particles.bursts[2].offset), (0, [0.0; 3]));           // negative and incomplete offset
        assert_eq!((particles.bursts[3].delay, particles.bursts[3].offset), (0, [0.0; 3]));           // not numbers: default
    }

    #[test]
    fn o_que_esta_errado_e_ignorado_e_o_resto_segue() {
        let particles = GunParticles::read(&json!({
            "particles": [
                { "type": "minecraft:inexistente" },     // not in the list
                { "type": "outro:addon" },               // not in the list
                { "type": 5 },                           // not text
                { "count": 3 },                          // no type
                "texto solto",
                [],
                { "type": "minecraft:poof", "count": 2 } // the only good one
            ],
            "muzzle": [1.0, 2.0]                          // only two numbers: no adjustment
        }));
        assert_eq!(particles.bursts.len(), 1);
        assert_eq!(particles.bursts[0].name, "minecraft:poof");
        assert_eq!(particles.muzzle, [0.0; 3]);
        for muzzle in [json!(["a", 0, 0]), json!([0, 0, null]), json!("x"), json!(5), json!([[], 0, 0])] {
            assert_eq!(GunParticles::read(&json!({ "muzzle": muzzle })).muzzle, [0.0; 3]);
        }
        assert_eq!(GunParticles::read(&json!({ "muzzle": [99.0, -99.0, 0.0] })).muzzle, [4.0, -4.0, 0.0]);
    }

    #[test]
    fn tipos_errados_no_arquivo_inteiro_nao_quebram() {
        for json in [json!({ "particles": 5 }), json!({ "particles": "x" }), json!({ "particles": null }), json!(null), json!([])] {
            assert!(GunParticles::read(&json).bursts.is_empty());
        }
    }

    #[test]
    fn uma_lista_enorme_e_cortada() {
        let list: Vec<Value> = (0..200).map(|_| json!({ "type": "minecraft:smoke" })).collect();
        assert_eq!(GunParticles::read(&json!({ "particles": list })).bursts.len(), MAX_BURSTS);
    }

    #[test]
    fn a_lista_de_tipos_so_tem_nomes_certos() {
        // a repeated or misspelled name would make the game refuse all particles
        let mut sorted: Vec<&str> = KNOWN.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), KNOWN.len());
        assert!(KNOWN.iter().all(|name| name.matches(':').count() == 1 && name.bytes().all(|b| matches!(b, b'a'..=b'z' | b'_' | b':'))));
        assert!(KNOWN.contains(&"scguns:muzzle_flash") && KNOWN.contains(&"scguns:gun_smoke"));
    }

    #[test]
    fn o_anel_fica_no_raio_e_abre_para_fora() {
        for turn in [0.0, 0.25, 0.6, 0.99] {
            let (offset, velocity) = ring_particle(0.7, 0.0, [turn, 0.5, 0.5, 0.5, 0.5, 0.5]);
            assert!((offset[0].hypot(offset[2]) - 0.7).abs() < 1e-9 && offset[1] == 0.0);
            assert!(offset[0] * velocity[0] + offset[2] * velocity[2] > 0.0);
        }
    }

    #[test]
    fn o_ponto_do_cano_segue_o_olhar() {
        let origin = [10.0, 64.0, -5.0];
        // no adjustment: the point itself
        assert_eq!(muzzle_point(origin, [0.0, 0.0, 1.0], [0.0; 3]), origin);
        // looking south (+z): the viewer's right is west (-x), forward is +z, up is +y
        assert!(near(muzzle_point(origin, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), [9.0, 64.0, -5.0]));
        assert!(near(muzzle_point(origin, [0.0, 0.0, 1.0], [0.0, 0.5, 0.0]), [10.0, 64.5, -5.0]));
        assert!(near(muzzle_point(origin, [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]), [10.0, 64.0, -3.0]));
        // looking east (+x): right is south (+z)
        assert!(near(muzzle_point(origin, [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]), [10.0, 64.0, -4.0]));
        // the length of the look does not matter
        assert!(near(muzzle_point(origin, [0.0, 0.0, 30.0], [1.0, 0.0, 0.0]), [9.0, 64.0, -5.0]));
        // looking up or without direction: no NaN
        for look in [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 0.0], [0.3, 0.9, -0.2]] {
            assert!(muzzle_point(origin, look, [0.5, 0.5, 0.5]).iter().all(|v| v.is_finite()));
        }
        // tilted up: forward rises with the look, and right stays horizontal
        let p = muzzle_point(origin, [0.0, 0.6, 0.8], [0.0, 0.0, 1.0]);
        assert!(near(p, [10.0, 64.6, -4.2]));
        assert!(near(muzzle_point(origin, [0.0, 0.6, 0.8], [1.0, 0.0, 0.0]), [9.0, 64.0, -5.0]));
    }
}
