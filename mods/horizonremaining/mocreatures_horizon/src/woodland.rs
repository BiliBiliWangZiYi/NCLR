use mod_api::{
    EntityInteractEvent, EntityRef, GameMode, GoalSpec, Host, HostSide, HostTransaction,
    InteractionResult, ServerHost, Tag,
};

const HEALTH: f32 = 8.0;

pub fn join(host: &mut dyn ServerHost, id: u32, loaded: bool) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::Panic { speed: 1.0, water_range: None });
    mob.add_goal(host, 5, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 6, &GoalSpec::Stroll { speed: 1.0, interval: 105, water_avoiding: Some(0.8), swim: false, flying: false });
    mob.add_goal(host, 7, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, HEALTH as f64);
    if !loaded && id % 3 == 1 && host.living(entity).is_some_and(|animal| animal.owner(host).is_none() && animal.baby(host) == Some(false))
        && entity.nbt(host).is_some_and(|data| !matches!(data.get(&"PersistenceRequired".into()), Some(Tag::Byte(1))))
    {
        let _ = entity.merge_nbt(host, [("Age".into(), Tag::Int(-24_000))].into());
    }
}

pub fn interact(side: HostSide<'_>, event: &EntityInteractEvent<'_>, fox: bool) -> Option<InteractionResult> {
    let stack = event.stack?;
    let host: &dyn Host = match &side {
        HostSide::Client(host) => &**host,
        HostSide::Server(host) => &**host,
    };
    let item = stack.item().id(host);
    if matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears") {
        return Some(InteractionResult::Consume);
    }
    let turkey = item == "mocreatures_horizon:raw_turkey";
    let rat = item == "mocreatures_horizon:raw_rat";
    let edible = host.item_default_component(stack.item(), "minecraft:food").is_some()
        || matches!(item.as_str(), "minecraft:wheat_seeds" | "minecraft:beetroot_seeds" |
            "minecraft:melon_seeds" | "minecraft:pumpkin_seeds" | "minecraft:wheat" |
            "minecraft:sugar" | "minecraft:cake" | "minecraft:egg");
    if if fox { !turkey && !rat } else { !edible } {
        return if fox && item != "minecraft:name_tag" { Some(InteractionResult::Consume) } else { None };
    }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let entity = host.entity(event.entity as u32)?;
    let animal = host.living(entity)?;
    let player = host.players().acting_player()?;
    let uuid = player.uuid();
    let owner = animal.owner(host);
    if animal.alive(host) != Some(true) || owner.is_some_and(|current| current != uuid)
        || (fox && rat && owner.is_none()) {
        return Some(InteractionResult::Consume);
    }
    let mut updates = mod_api::Compound::default();
    if owner.is_none() {
        updates.insert("Owner".into(), Tag::IntArray([96, 64, 32, 0].map(|shift| (uuid >> shift) as i32).to_vec()));
        updates.insert("PersistenceRequired".into(), Tag::Byte(1));
    }
    if animal.baby(host) == Some(true) && (!fox || turkey) {
        if let Some(Tag::Int(age)) = entity.nbt(host)?.get(&"Age".into()) {
            updates.insert("Age".into(), Tag::Int((*age + 600).min(0)));
        }
    }
    if updates.is_empty() && animal.health(host).is_some_and(|health| health >= HEALTH) {
        return Some(InteractionResult::Consume);
    }
    host.transaction(|host, _| {
        super::eggs::spend_one(host, player, event.hand, stack)?;
        if !updates.is_empty() && !entity.merge_nbt(host, updates) { return Err(()); }
        animal.set_health(host, HEALTH).then_some(()).ok_or(())
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

fn fits_fox_prey(host: &dyn Host, entity: EntityRef) -> bool {
    entity.bounding_box(host).is_some_and(|[min, max]| {
        (0..3).all(|axis| max[axis] - min[axis] <= 0.71)
    })
}

fn prey(host: &dyn Host, entity: EntityRef, fox: bool) -> bool {
    let Some(kind) = entity.kind(host).map(|kind| kind.id(host)) else { return false; };
    if fox {
        if !fits_fox_prey(host, entity) { return false; }
        return matches!(kind.as_str(), "minecraft:chicken" | "minecraft:parrot" | "minecraft:rabbit" | "mocreatures_horizon:duck")
            || kind.strip_prefix("mocreatures_horizon:").is_some_and(|name| {
                ["bunny_", "bird_", "snake_"].iter().any(|prefix| name.starts_with(prefix))
            });
    }
    kind == "minecraft:rabbit" || kind.strip_prefix("mocreatures_horizon:").is_some_and(|name| {
        ["bunny", "crab", "fishy", "small_fish", "fly", "dragonfly", "butterfly", "bee",
            "ant", "cricket", "maggot", "snail"].iter().any(|prefix| {
                name == *prefix || name.strip_prefix(prefix).is_some_and(|suffix| suffix.starts_with('_'))
            })
    })
}

pub fn tick(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let fox = super::fox::is_fox(kind);
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    let Some(animal) = host.living(entity) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    if (time + i64::from(id)).rem_euclid(20) != 0 || mob.no_ai(host) != Some(false) { return; }
    let Some(pos) = entity.position(host) else { return; };
    let baby = animal.baby(host) == Some(true);
    if let Some(owner) = animal.owner(host) {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        if let Some(player) = level.online_players(host).unwrap_or_default().into_iter()
            .find(|player| player.uuid() == owner && player.game_mode(host) != Some(GameMode::Spectator))
        {
            if let Some(at) = player.entity().position(host).filter(|_| {
                player.entity().distance_to_sqr(host, pos).is_some_and(|d| d > 4.0 && d <= 256.0)
            }) {
                let _ = mob.move_to(host, at, 0.8);
            }
        }
        return;
    }

    let nearest = |radius: f64, matches: &dyn Fn(EntityRef) -> bool| {
        level.entities_in(host, pos.map(|v| v - radius), pos.map(|v| v + radius))
            .unwrap_or_default().into_iter().filter_map(|other| {
                if other == entity || !matches(other) { return None; }
                let d = other.distance_to_sqr(host, pos)?;
                (d < radius * radius).then_some((d, other))
            }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, entity)| entity)
    };
    if baby {
        if let Some([x, _, z]) = level.online_players(host).unwrap_or_default().into_iter()
            .filter(|p| matches!(p.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)))
            .map(|p| p.entity()).find(|p| p.distance_to_sqr(host, pos).is_some_and(|d| d < 16.0))
            .and_then(|p| p.position(host))
        {
            let dx = pos[0] - x;
            let dz = pos[2] - z;
            let length = dx.hypot(dz).max(0.2);
            let _ = mob.move_to(host, [pos[0] + 5.0 * dx / length, pos[1], pos[2] + 5.0 * dz / length], 1.0);
        } else if let Some(at) = nearest(9.0, &|other| {
            other.kind(host).is_some_and(|kind| if fox { super::fox::is_fox(&kind.id(host)) } else { kind.id(host) == super::raccoon::ID })
                && host.living(other).is_some_and(|adult| adult.baby(host) == Some(false) && adult.alive(host) == Some(true))
        }).filter(|adult| adult.distance_to_sqr(host, pos).is_some_and(|d| d > 4.0)).and_then(|adult| adult.position(host)) {
            let _ = mob.move_to(host, at, 1.0);
        }
        return;
    }

    let retaliation = animal.last_attacker(host).filter(|&other| {
        other != entity && (!fox || fits_fox_prey(host, other)) && other.kind(host).is_some_and(|kind| if fox { !super::fox::is_fox(&kind.id(host)) } else { kind.id(host) != super::raccoon::ID })
            && other.distance_to_sqr(host, pos).is_some_and(|d| d < 81.0)
            && host.living(other).is_some_and(|target| target.alive(host) == Some(true))
    });
    let target = retaliation.or_else(|| nearest(8.0, &|other| {
        prey(host, other, fox) && host.living(other).is_some_and(|target| target.alive(host) == Some(true))
            && other.position(host).is_some_and(|[x, y, z]| {
                level.line_of_sight(host, [pos[0], pos[1] + 0.32, pos[2]], [x, y + 0.2, z]) == Some(true)
            })
    })).and_then(|other| host.living(other));
    if mob.target(host) != target { let _ = mob.set_target(host, target); }
}




