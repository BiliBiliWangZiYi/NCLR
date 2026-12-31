//! Thin helpers bridging pure domain rules and Horizon host traits / JSON loot tables.

use crate::rules::{self, LootTableAction};
use mod_api::serde_json::{self, Value, json};
use mod_api::*;

/// Converts a Horizon `Direction` to its unit integer block offset `[dx, dy, dz]`.
pub fn facing_offset(dir: Direction) -> [i32; 3] {
    match dir {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

/// Checks whether a pooled loot entry already matches our uniform 1..=3 `minecraft:armadillo_scute` addition.
fn is_hardened_armadillo_scute_pool(pool: &Value) -> bool {
    let rolls_one = pool.get("rolls").and_then(Value::as_i64) == Some(1);
    if !rolls_one {
        return false;
    }
    let Some(entries) = pool.get("entries").and_then(Value::as_array) else {
        return false;
    };
    if entries.len() != 1 {
        return false;
    }
    let entry = &entries[0];
    let is_scute = entry.get("type").and_then(Value::as_str) == Some("minecraft:item")
        && entry.get("name").and_then(Value::as_str) == Some(rules::ARMADILLO_SCUTE_ITEM);
    if !is_scute {
        return false;
    }
    let Some(functions) = entry.get("functions").and_then(Value::as_array) else {
        return false;
    };
    functions.iter().any(|f| {
        f.get("function").and_then(Value::as_str) == Some("minecraft:set_count")
            && f.get("count")
                .and_then(|c| {
                    let is_uniform =
                        c.get("type").and_then(Value::as_str) == Some("minecraft:uniform");
                    let min = c.get("min").and_then(Value::as_i64);
                    let max = c.get("max").and_then(Value::as_i64);
                    Some(
                        is_uniform
                            && min == Some(i64::from(rules::SCUTE_DROP_MIN))
                            && max == Some(i64::from(rules::SCUTE_DROP_MAX)),
                    )
                })
                .unwrap_or(false)
    })
}

/// Mutates a loot table JSON document according to `rules::loot_table_action(table_id)`.
///
/// Preserves existing `type` and `random_sequence` fields (Horizon drops nothing for entity
/// tables missing `random_sequence`). Pool appending is idempotent if called more than once.
pub fn mutate_loot_table(table_id: &str, table: &mut Value) {
    match rules::loot_table_action(table_id) {
        LootTableAction::Keep => {}
        LootTableAction::ClearPools => {
            if let Some(obj) = table.as_object_mut() {
                obj.insert("pools".to_owned(), json!([]));
            } else {
                *table = json!({ "pools": [] });
            }
        }
        LootTableAction::AppendArmadilloScutePool => {
            let Ok(pool) = serde_json::from_str::<Value>(rules::armadillo_scute_pool_json()) else {
                return;
            };
            if !table.is_object() {
                *table = json!({ "pools": [] });
            }
            let obj = table.as_object_mut().expect("ensured object above");
            let pools = obj
                .entry("pools".to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
            if !pools.is_array() {
                *pools = Value::Array(Vec::new());
            }
            let arr = pools.as_array_mut().expect("ensured array above");
            if !arr.iter().any(is_hardened_armadillo_scute_pool) {
                arr.push(pool);
            }
        }
    }
}

/// Resolves an `ItemStack`'s registry ID string on any host side.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Appends the clean-room `#FFC864` scute tooltip line using `TextStyle.color` and `u32::MAX`
/// so rendering does not depend on packed `rgba` byte order.
pub fn apply_scute_tooltip(lines: &mut Vec<(Text, u32)>) {
    let mut text = Text::literal(rules::SCUTE_TOOLTIP_TEXT);
    text.style.color = Some(rules::SCUTE_TOOLTIP_HEX.to_owned());
    lines.push((text, rules::SCUTE_TOOLTIP_LINE_COLOR));
}

/// Returns `true` when `entity` is a live, adult `minecraft:armadillo`.
pub fn is_adult_armadillo(host: &dyn ServerHost, entity: EntityRef) -> bool {
    let Some(kind) = entity.kind(host) else {
        return false;
    };
    if kind.id(host) != rules::ARMADILLO_ENTITY {
        return false;
    }
    let Some(living) = host.living(entity) else {
        return false;
    };
    let alive = living.alive(host).unwrap_or(true);
    let baby = living.baby(host).unwrap_or(false);
    alive && !baby
}

/// Returns `true` when a dispenser at `pos` facing `dir` targets a block containing an adult armadillo.
pub fn has_adult_armadillo_in_front(
    host: &dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    facing: Direction,
) -> bool {
    let Some(level) = host.level(dimension) else {
        return false;
    };
    let (min, max) = rules::target_block_aabb(pos, facing_offset(facing));
    let Some(entities) = level.entities_in(host, min, max) else {
        return false;
    };
    entities
        .into_iter()
        .any(|entity| is_adult_armadillo(host, entity))
}
