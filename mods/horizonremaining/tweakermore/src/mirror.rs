//! `fixChestMirroring`: a mirrored double chest changes sides (`ChestBlockMixin`).
use mod_api::{BlockPart, MirrorEvent, Registrar, StructureMirror, WorldgenHost};

struct Chest;

#[mod_api::horizon_part]
impl BlockPart for Chest {
    fn mirror(&self, context: &dyn WorldgenHost, event: &mut MirrorEvent<'_>) {
        if event.mirror == StructureMirror::None || !crate::flags::on("fixChestMirroring") {
            return;
        }
        let other = match context.state_property(event.state, "type").as_deref() {
            Some("left") => "right",
            Some("right") => "left",
            _ => return,
        };
        if let Some(state) = context.state_with_property(*event.mirrored, "type", other) {
            *event.mirrored = state;
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let mut names = vec!["minecraft:chest".to_string(), "minecraft:trapped_chest".to_string()];
    for age in ["", "exposed_", "weathered_", "oxidized_"] {
        names.push(format!("minecraft:{age}copper_chest"));
        names.push(format!("minecraft:waxed_{age}copper_chest"));
    }
    for name in names {
        let key = r.block_key(&name);
        r.block_part(key, Chest);
    }
}
