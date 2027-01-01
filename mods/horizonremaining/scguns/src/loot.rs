// The bonus chest of a new world may hold one basic gun and some of its ammo.
//
// Linked to: lib.rs (`loot_table_load`). Only the guns in `STARTERS` can appear: stronger guns added later stay out
// unless they are listed here.

use mod_api::serde_json::{json, Value};
use mod_api::*;

// (gun, its ammo, weight)
const STARTERS: [(&str, &str, u32); 5] = [
    ("scguns:flintlock_pistol", "scguns:powder_and_ball", 4),
    ("scguns:musket", "scguns:powder_and_ball", 2),
    ("scguns:handcannon", "scguns:grapeshot", 2),
    ("scguns:blunderbuss", "scguns:grapeshot", 1),
    ("scguns:doublet", "scguns:grapeshot", 1),
];

pub fn add_to_bonus_chest(event: &mut LootTableLoadEvent<'_>) {
    if event.id != "minecraft:chests/spawn_bonus_chest" {
        return;
    }
    let choices: Vec<Value> = STARTERS
        .iter()
        .map(|(gun, ammo, weight)| {
            json!({
                "type": "minecraft:loot_table",
                "weight": weight,
                "value": { "pools": [
                    { "rolls": 1, "entries": [ { "type": "minecraft:item", "name": gun } ] },
                    { "rolls": 1, "entries": [ { "type": "minecraft:item", "name": ammo, "functions": [
                        { "function": "minecraft:set_count",
                          "count": { "type": "minecraft:uniform", "min": 8, "max": 16 } }
                    ] } ] }
                ] }
            })
        })
        .collect();
    if let Some(pools) = event.table.get_mut("pools").and_then(Value::as_array_mut) {
        pools.push(json!({ "rolls": 1, "entries": choices }));
    }
}
