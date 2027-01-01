// Presets of `"type"` (pistol, rifle, shotgun): everything a gun file does not say comes from here.
// Linked to: guns (the reload listener calls `expand` before reading a gun file).

use mod_api::serde_json::{self, json, Value};

const TYPES: [(&str, &str); 3] = [
    ("pistol", r#"{"draw":0,"shield":{"wear":5,"disable_chance":0.0},"damage":10.0,"wear":1,"rate":6,"magazine":1,"reload":74,"pellets":1,"spread":0.0,"speed":4.0,"life":50,"falloff":{"start":15.0,"end":37.5,"min":0.45},"sounds":{"fire":"scguns:item.blackpowder.fire","fire_volume":2.0,"reload":[[0.2083,"scguns:item.gun_rustle.gun_rustle"],[0.7083,"scguns:item.slap.slap"],[1.5,"scguns:item.rack.rack"],[2.375,"scguns:item.rusty_gnat.copper_jam"],[2.7083,"scguns:item.rack.rack"]]},"particles":[{"type":"scguns:muzzle_flash"},{"type":"scguns:muzzle_flash","offset":[0,0,-0.08]},{"type":"scguns:muzzle_flash","offset":[0,0,-0.16]},{"type":"scguns:gun_smoke","count":15,"spread":0.7,"ring":0.7,"delay":5}],"heavy":false,"muzzle":[0.26,-0.04,0.4]}"#),
    ("rifle", r#"{"draw":8,"pierce":1,"steady":0.35,"shield":{"wear":10,"disable_chance":0.25},"damage":12.0,"wear":1,"rate":6,"magazine":1,"reload":78,"pellets":1,"spread":0.0,"speed":7.0,"life":40,"falloff":{"start":35.0,"end":81.25,"min":0.75},"sounds":{"fire":"scguns:item.blackpowder.fire","fire_volume":2.0,"reload":[[1.5,"scguns:item.rack.rack"],[2.125,"scguns:item.gun_sounds.metal"],[3.3333,"scguns:item.rack.rack"]],"shot":[[0.2083,"scguns:item.gun_sounds.metal"]]},"particles":[{"type":"scguns:muzzle_flash"},{"type":"scguns:muzzle_flash","offset":[0,0,-0.08]},{"type":"scguns:muzzle_flash","offset":[0,0,-0.16]},{"type":"scguns:gun_smoke","count":25,"spread":0.7,"ring":0.7,"delay":5}],"heavy":false,"muzzle":[0.26,-0.04,0.4]}"#),
    ("shotgun", r#"{"draw":8,"heavy":true,"shield":{"wear":10,"disable_chance":1.0},"damage":17.0,"wear":1,"rate":6,"magazine":1,"reload":78,"pellets":25,"spread":3.5,"speed":5.0,"life":35,"falloff":{"start":7.5,"end":22.5,"min":0.3},"sounds":{"fire":"scguns:item.blackpowder.fire","fire_volume":2.0,"reload":[[0.6667,"scguns:item.slap.slap"],[1.5,"scguns:item.rack.rack"],[2.125,"scguns:item.rusty_gnat.copper_jam"],[3.3333,"scguns:item.rack.rack"]]},"particles":[{"type":"scguns:muzzle_flash"},{"type":"scguns:muzzle_flash","offset":[0,0,-0.08]},{"type":"scguns:muzzle_flash","offset":[0,0,-0.16]},{"type":"scguns:gun_smoke","count":25,"spread":0.7,"ring":0.7,"delay":5}],"muzzle":[0.26,-0.04,0.4]}"#),
];

// A gun file completed by its type. Without `type` (or with an unknown one) it stays as is, apart from the
// `shoot_particles` and `smoke` shortcuts.
pub fn expand(file: &Value) -> Value {
    let kind = file.get("type").and_then(Value::as_str);
    let mut gun = TYPES
        .iter()
        .find(|(name, _)| Some(*name) == kind)
        .and_then(|(_, preset)| serde_json::from_str(preset).ok())
        .unwrap_or_else(|| json!({}));
    merge(&mut gun, file);
    // `shoot_particles`: a single particle on firing; empty means none. The file's `particles` list wins over it.
    if let (Some(name), None) = (
        file.get("shoot_particles").and_then(Value::as_str),
        file.get("particles"),
    ) {
        gun["particles"] = if name.is_empty() {
            json!([])
        } else {
            json!([{ "type": name }])
        };
    }
    // `smoke`: only the amount of smoke.
    if let Some(count) = file.get("smoke") {
        if let Some(bursts) = gun.get_mut("particles").and_then(Value::as_array_mut) {
            for burst in bursts {
                if burst["type"] == "scguns:gun_smoke" {
                    burst["count"] = count.clone();
                }
            }
        }
    }
    gun
}

fn merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) => {
            for (key, value) in over {
                merge(base.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (base, over) => *base = over.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_tipo_completa_e_o_arquivo_vale_por_cima() {
        let gun = expand(&json!({ "type": "shotgun", "damage": 18, "shield": { "wear": 3 } }));
        assert_eq!(gun["damage"], 18);
        assert_eq!(gun["heavy"], true);
        assert_eq!(gun["shield"]["wear"], 3);
        assert_eq!(gun["shield"]["disable_chance"], 1.0);
    }

    #[test]
    fn particula_em_branco_nao_poe_nada_e_smoke_muda_a_fumaca() {
        let gun = expand(&json!({ "type": "pistol", "shoot_particles": "" }));
        assert_eq!(gun["particles"], json!([]));
        let gun = expand(&json!({ "type": "shotgun", "smoke": 15 }));
        assert_eq!(gun["particles"][3]["count"], 15);
    }
}
