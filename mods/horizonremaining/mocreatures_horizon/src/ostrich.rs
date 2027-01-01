use mod_api::{
    BlockEntityDrawContext, EntityInteractEvent, EntityRenderState, EntityRenderer, GoalSpec,
    AttachmentHolder, AttachmentQueries, AttachmentType, ClientHost, EntityRef, Holder,
    Host, HostSide, InteractionResult, LivingChangeTargetEvent, ServerHost,
};
static HIDDEN: AttachmentType<i64> = AttachmentType {
    sync: true, ..super::wild_horse::timer("ostrich_hidden")
};

thread_local! {
    static HIDDEN_RENDERERS: std::cell::RefCell<std::collections::BTreeSet<u32>> = Default::default();
}

pub fn update_client(host: &dyn ClientHost) {
    HIDDEN_RENDERERS.with_borrow_mut(|hidden| {
        hidden.clear();
        if let Ok(rows) = host.query(&HIDDEN) {
            hidden.extend(rows.iter().filter_map(Result::ok).filter_map(|row| {
                match row.holder {
                    AttachmentHolder::Entity(body) if *row.value != 0 => Some(body.id()),
                    _ => None,
                }
            }));
        }
    });
}

pub fn hiding(host: &mut dyn ServerHost, body: EntityRef) -> bool {
    HIDDEN.get_existing(host, Holder::Entity(body.id())).ok().flatten() == Some(1)
}

pub fn toggle_hiding(host: &mut dyn ServerHost, body: EntityRef) {
    let key = Holder::Entity(body.id());
    if hiding(host, body) {
        let _ = HIDDEN.remove(host, key);
    } else if HIDDEN.set(host, key, 1).is_ok() {
        keep_hidden(host, body);
    }
}

pub fn keep_hidden(host: &mut dyn ServerHost, body: EntityRef) {
    if !hiding(host, body) { return; }
    if let Some(mob) = host.mob(body) {
        let _ = mob.stop(host);
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
    }
    if let Some([_, vertical, _]) = body.velocity(host) {
        let _ = body.set_velocity(host, [0.0, vertical, 0.0]);
    }
}

pub const HABITAT: &str = "mocreatures_horizon:ostrich_habitats";
pub const VARIANTS: [(&str, u32, u32); 3] = [
    ("ostrich_female", 0x86776a, 0xceae98),
    ("ostrich_male", 0x282729, 0xce9f9c),
    ("ostrich_albino", 0xe6dace, 0xd8b7b2),
];

pub fn is_ostrich(id: &str) -> bool {
    let Some(path) = id.strip_prefix("mocreatures_horizon:") else { return false };
    VARIANTS.iter().any(|&(variant, _, _)| variant == path)
}

pub fn register_goals(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    if hiding(host, entity) { let _ = HIDDEN.set(host, Holder::Entity(id), 1); }
    if let Some(living) = host.living(entity)
        && let Some(scale) = living.attribute_base(host, "minecraft:scale")
    {
        // Publish a live value for the client that positions the rider.
        let _ = living.set_attribute_base(host, "minecraft:scale", scale);
    }
    let Some(mob) = host.mob(entity) else { return };
    for name in ["panic", "melee_attack", "leap_at_target", "breed", "sit_when_ordered"] {
        mob.remove_goal(host, name);
    }
    if let Some(inherited) = mob.target_goals(host) {
        for goal in inherited {
            mob.remove_target_goal(host, goal.id);
        }
    }
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.18, follow_unseen: false });
    mob.add_goal(host, 3, &GoalSpec::Panic { speed: 1.32, water_range: None });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
}

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let entity = event.mob.entity();
    if event.new_target.is_none()
        || !entity.kind(host).is_some_and(|kind| is_ostrich(&kind.id(host)))
    {
        return;
    }
    let adult = host.living(entity).and_then(|living| living.baby(host)) == Some(false);
    let peaceful = entity.level(host).and_then(|level| level.difficulty(host)) == Some("peaceful");
    if !adult || peaceful {
        *event.new_target = None;
    }
}

pub fn interact(host: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let stack = event.stack?;
    let id = match host {
        HostSide::Server(host) => stack.item().id(&*host),
        HostSide::Client(host) => stack.item().id(&*host),
    };
    (id == "minecraft:bone").then_some(InteractionResult::Consume)
}

pub struct Ostrich {
    pub plumage: u32,
    pub skin: u32,
}

impl EntityRenderer for Ostrich {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()) };
        let hidden = HIDDEN_RENDERERS.with_borrow(|rows| rows.contains(&entity.id));
        let feather = 0xded1c0;
        let eye = 0x242020;
        let beak = 0xb89b88;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([super::sizes::model_scale(
            living.scale, living.age_scale, super::sizes::WOLF_HEIGHT, 2.075,
        ); 3]);
        if living.is_upside_down {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.83, 0.0]);
        } else if living.death_time > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0, [0.0, 0.86, 0.0]);
        }
        if hidden { draw.translate([0.0, -0.56, 0.0]); }
        if !super::color_box(draw, [-0.27, 0.77, -0.43], [0.27, 1.31, 0.41], self.plumage) {
            draw.pop();
            return Err("Missing ostrich feather sprite".into());
        }
        super::color_box(draw, [-0.19, 1.02, -0.65], [0.19, 1.24, -0.34], feather);
        for side in [-1.0, 1.0] {
            let leg_x = side * 0.137;
            let wing_x = side * 0.242;
            super::color_box(draw, [wing_x - 0.053, 0.93, -0.48], [wing_x + 0.053, 1.18, 0.26], self.plumage);
            super::color_box(draw, [wing_x - 0.05, 0.87, -0.38], [wing_x + 0.05, 0.99, 0.07], feather);
            draw.push();
            let phase = (living.walk_animation_pos * 0.65).cos();
            let angle = if hidden { -64.0 } else { phase * side * 45.0 * living.walk_animation_speed };
            draw.rotate_about([1.0, 0.0, 0.0], angle, [leg_x, 0.87, 0.02]);
            super::color_box(draw, [leg_x - 0.043, 0.44, -0.06], [leg_x + 0.043, 0.86, 0.06], self.skin);
            super::color_box(draw, [leg_x - 0.031, 0.046, -0.038], [leg_x + 0.031, 0.5, 0.045], self.skin);
            super::color_box(draw, [leg_x - 0.06, 0.0, -0.032], [leg_x + 0.061, 0.062, 0.151], beak);
            draw.pop();
        }
        let pivot = [0.0, 1.18, 0.31];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, pivot);
        draw.rotate_about([1.0, 0.0, 0.0], if hidden { 108.0 } else { living.x_rot }, pivot);
        super::color_box(draw, [-0.067, 1.13, 0.245], [0.067, 1.74, 0.382], self.skin);
        super::color_box(draw, [-0.051, 1.69, 0.259], [0.051, 1.96, 0.371], self.skin);
        super::color_box(draw, [-0.083, 1.88, 0.209], [0.083, 2.075, 0.435], self.skin);
        super::color_box(draw, [-0.062, 1.89, 0.416], [0.062, 1.965, 0.573], beak);
        for x in [-0.084, 0.084] {
            super::color_box(draw, [x - 0.007, 1.987, 0.348], [x + 0.007, 2.026, 0.395], eye);
        }
        draw.pop();
        Ok(())
    }
}


