//! An entity as programs see it.

use mod_api::{EntityRef, LivingRef, ServerHost};
use mainframe::computers::addon::Value;

use super::table;

pub fn uuid(id: u128) -> String {
    let hex = format!("{id:032x}");
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// The page's "Entity" and "Living Entity", with its place measured from `from`. None for one that's gone.
pub fn describe(host: &mut dyn ServerHost, entity: EntityRef, from: [f64; 3]) -> Option<Value> {
    let id = entity.uuid(host)?;
    let host = &*host;
    let at = entity.position(host)?;
    let living = LivingRef::new(entity);
    let mut fields = vec![
        ("id", Value::from(entity.id())),
        ("uuid", uuid(id).into()),
        ("name", entity.name(host).into()),
        ("tags", Value::list(entity.tags(host).unwrap_or_default().into_iter().map(Value::from))),
        ("isGlowing", entity.glowing(host).unwrap_or(false).into()),
        ("x", (at[0] - from[0]).into()),
        ("y", (at[1] - from[1]).into()),
        ("z", (at[2] - from[2]).into()),
    ];
    if let (Some(health), Some(most)) = (living.health(host), living.max_health(host)) {
        fields.push(("health", f64::from(health).into()));
        fields.push(("maxHealth", f64::from(most).into()));
        fields.push(("canFreeze", living.can_freeze(host).into()));
    }
    Some(table(fields))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_uuid_is_written_in_its_five_parts() {
        assert_eq!(super::uuid(0x380df991_f603_344c_a090_369bad2a924a), "380df991-f603-344c-a090-369bad2a924a");
    }
}
