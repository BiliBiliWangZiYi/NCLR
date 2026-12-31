//! A mod's own recipe types. The game refuses a recipe file whose `"type"`
//! names an unregistered serializer (a fatal load error), so every type the
//! mod's data uses is declared here with the raw serializer, which keeps the
//! JSON for the machine code to read (`Recipe::json`).

use mod_api::Registrar;

/// Declares each of `types` (`"ns:path"`) as a recipe type with the raw serializer.
pub(crate) fn register_raw(registrar: &mut dyn Registrar, types: &[&str]) {
    for kind in types {
        registrar.register_recipe_type(kind);
        registrar.register_raw_recipe_serializer(kind, kind);
    }
}
