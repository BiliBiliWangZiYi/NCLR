use mod_api::{BlockEntityDrawContext, EntityRenderer, EntityRenderState, EntityRef, Registrar, ServerHost};

// Standing height of each stock template before minecraft:scale is applied.
pub const WOLF_HEIGHT: f32 = 0.85;
pub const ZOMBIE_HEIGHT: f32 = 1.95;
pub const CAT_HEIGHT: f32 = 0.70;
pub const PARROT_HEIGHT: f32 = 0.90;
pub const TRADER_HEIGHT: f32 = 1.95;

const DEFINITIONS: &[(&[&str], &str, &[(&str, f64)])] = &[
    (&["rat_brown", "rat_black", "rat_white"], "minecraft:zombie", &[
        ("minecraft:max_health", 16.0),
        ("minecraft:movement_speed", 0.30),
        ("minecraft:attack_damage", 3.0),
        ("minecraft:armor", 0.0),
        ("minecraft:follow_range", 16.0),
        ("minecraft:safe_fall_distance", 1024.0),
        ("minecraft:scale", 0.2333333),
        ("minecraft:spawn_reinforcements", 0.0),
    ]),
    (&["hell_rat"], "minecraft:zombie", &[
        ("minecraft:max_health", 40.0),
        ("minecraft:movement_speed", 0.325),
        ("minecraft:attack_damage", 4.5),
        ("minecraft:armor", 7.0),
        ("minecraft:follow_range", 16.0),
        ("minecraft:safe_fall_distance", 1024.0),
        ("minecraft:scale", 0.755 / 1.95),
        ("minecraft:spawn_reinforcements", 0.0),
    ]),
    (&["mouse_beige", "mouse_brown", "mouse_white"], "minecraft:cat", &[
        ("minecraft:max_health", 8.0),
        ("minecraft:movement_speed", 0.35),
        ("minecraft:scale", 0.4285714),
        ("minecraft:safe_fall_distance", 1024.0),
    ]),
    (&["duck"], "minecraft:wolf", &[
        ("minecraft:max_health", 4.0),
        ("minecraft:movement_speed", 0.25),
        ("minecraft:scale", 0.8235294),
    ]),
    (
        &["bear_black"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 2.0),
            ("minecraft:max_health", 15.0),
            ("minecraft:scale", 1.3823529),
        ],
    ),
    (
        &["bear_brown"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 4.0),
            ("minecraft:max_health", 20.0),
            ("minecraft:scale", 1.8470588),
        ],
    ),
    (
        &["bird_black", "bird_blue", "bird_green", "bird_red", "bird_white", "bird_yellow"],
        "minecraft:parrot",
        &[
            ("minecraft:max_health", 6.0),
            ("minecraft:movement_speed", 0.3),
            ("minecraft:scale", 1.0),
            ("minecraft:step_height", 1.0),
        ],
    ),
    (
        &["boar"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 2.0),
            ("minecraft:follow_range", 12.0),
            ("minecraft:max_health", 10.0),
            ("minecraft:movement_speed", 0.27),
            ("minecraft:scale", 1.0588235),
        ],
    ),
    (
        &["deer_doe", "deer_stag"],
        "minecraft:wandering_trader",
        &[
            ("minecraft:max_health", 10.0),
            ("minecraft:movement_speed", 0.35),
            ("minecraft:scale", 0.7307692),
        ],
    ),
    (
        &["elephant_african"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 5.0),
            ("minecraft:knockback_resistance", 1.0),
            ("minecraft:max_health", 40.0),
            ("minecraft:movement_speed", 0.19),
            ("minecraft:scale", 3.5294118),
        ],
    ),
    (
        &["elephant_asian"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 5.0),
            ("minecraft:knockback_resistance", 1.0),
            ("minecraft:max_health", 30.0),
            ("minecraft:movement_speed", 0.19),
            ("minecraft:scale", 2.8235294),
        ],
    ),
    (
        &["mammoth_steppe"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 5.0),
            ("minecraft:knockback_resistance", 1.0),
            ("minecraft:max_health", 60.0),
            ("minecraft:movement_speed", 0.19),
            ("minecraft:scale", 4.2352941),
        ],
    ),
    (
        &["mammoth_woolly"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 5.0),
            ("minecraft:knockback_resistance", 1.0),
            ("minecraft:max_health", 50.0),
            ("minecraft:movement_speed", 0.19),
            ("minecraft:scale", 3.5294118),
        ],
    ),
    (
        &["ostrich_albino", "ostrich_male"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 3.0),
            ("minecraft:max_health", 25.0),
            ("minecraft:movement_speed", 0.25),
            ("minecraft:scale", 2.6176471),
        ],
    ),
    (
        &["ostrich_female"],
        "minecraft:wolf",
        &[
            ("minecraft:attack_damage", 3.0),
            ("minecraft:max_health", 20.0),
            ("minecraft:movement_speed", 0.25),
            ("minecraft:scale", 2.6176471),
        ],
    ),
    (
        &["turkey"],
        "minecraft:parrot",
        &[
            ("minecraft:max_health", 6.0),
            ("minecraft:movement_speed", 0.29),
            ("minecraft:scale", 1.0),
        ],
    ),
];

pub fn register_attributes(registrar: &mut dyn Registrar) {
    // Content definitions supply initial values, but the API needs the
    // declarations for live attributes and client synchronization.
    for &(ids, template, attributes) in DEFINITIONS {
        for &id in ids {
            let bases = attributes.iter().map(|&(name, value)| (name.into(), value)).collect();
            registrar.declare_entity_attributes(id, template, bases)
                .unwrap_or_else(|error| panic!("could not register {id} attributes: {error:?}"));
        }
    }
}

pub fn restore_wolf_max_health(host: &mut dyn ServerHost, entity: EntityRef, maximum: f64) {
    let Some(living) = host.living(entity) else { return; };
    // Loading the wolf template sets health to eight or forty after the
    // custom type's attributes have been read. Keep saved damage and other bases.
    let base = living.attribute_base(host, "minecraft:max_health");
    if (base == Some(8.0) || (base == Some(40.0) && living.owner(host).is_some()))
        && living.set_attribute_base(host, "minecraft:max_health", maximum)
        && living.health(host).is_some_and(|health| f64::from(health) > maximum) {
        let _ = living.set_health(host, maximum as f32);
    }
}

/// Convert the model to the template's block height, then apply the
/// synchronized entity and age scales exactly once.
pub fn model_scale(scale: f32, age_scale: f32, template_height: f32, model_height: f32) -> f32 {
    scale * age_scale * (template_height / model_height)
}

pub struct SizedRenderer<R> {
    pub renderer: R,
    nominal_scale: f32,
}
impl<R> SizedRenderer<R> {
    pub fn new(renderer: R, id: &str) -> Self {
        let path = id.strip_prefix("mocreatures_horizon:").unwrap_or(id);
        let nominal_scale = DEFINITIONS.iter()
            .find(|(ids, _, _)| ids.contains(&path))
            .and_then(|(_, _, attributes)| attributes.iter().find(|(name, _)| *name == "minecraft:scale"))
            .map_or(1.0, |(_, scale)| *scale as f32);
        Self { renderer, nominal_scale }
    }
}
impl<R: EntityRenderer> EntityRenderer for SizedRenderer<R> {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        // The stock client reports 1 when its copy has no scale update yet.
        // Apply the species default in that case so models agree with the
        // server's declared size instead of drawing at the template height.
        if !entity.living.as_ref().is_some_and(|living| living.scale == 1.0) || self.nominal_scale == 1.0 {
            return self.renderer.submit(entity, draw);
        }
        draw.push();
        draw.scale([self.nominal_scale; 3]);
        let result = self.renderer.submit(entity, draw);
        draw.pop();
        result
    }
}

