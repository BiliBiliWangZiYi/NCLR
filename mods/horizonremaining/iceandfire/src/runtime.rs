// Ice and Fire Community Edition — the fire dragon's egg and its flight (pure).
//
// Every number comes from the jar or its upstream source, cited at the constant.
// This module has no game types: the helper in `support.rs` reads the world and
// calls it, so the rules are testable without staging the game.

/// Ticks of flame a fire dragon's egg needs before it hatches
/// (`IafCommonConfig.java:45`, `eggBornTime` default 7200; used at
/// `DragonEggEntity.java:136`).
pub const EGG_BORN_TICKS: i32 = 7200;

/// Ticks of flame each `age` value of the port's egg block stands for. The
/// jar keeps a continuous counter on its egg entity; a block has no counter,
/// so progress lives in the block's own `age` state at this granularity.
/// `EGG_STEP_TICKS * (EGG_LAST_AGE + 1) == EGG_BORN_TICKS`.
pub const EGG_STEP_TICKS: i32 = 100;

/// The highest `age` value; an egg that reaches it in flame hatches.
pub const EGG_LAST_AGE: u8 = 71;

/// Ticks between two scheduled looks at an egg (the port's own cadence, the
/// block equivalent of the entity tick the jar gives its egg).
pub const EGG_SCHEDULE_DELAY: i32 = 100;

// The blockstate's granularity must add up to the jar's own incubation time.
const _: () = assert!(EGG_STEP_TICKS * (EGG_LAST_AGE as i32 + 1) == EGG_BORN_TICKS);

/// The fire dragon entity type (`entity.iceandfire.fire_dragon`,
/// `FireDragonEntity` in the jar).
pub const FIRE_DRAGON: &str = "iceandfire:fire_dragon";

/// The ice dragon entity type (`entity.iceandfire.ice_dragon`,
/// `IceDragonEntity` in the jar: the same `DragonBaseEntity` rules with
/// `IafDragonTypes.ICE`).
pub const ICE_DRAGON: &str = "iceandfire:ice_dragon";

/// Every dragon kind this port drives: the two halves of "Ice and Fire".
pub const DRAGON_KINDS: [&str; 2] = [FIRE_DRAGON, ICE_DRAGON];

/// Which half of "Ice and Fire" a dragon is: the jar's `IafDragonTypes`, whose
/// element picks the loot tables, the harvest items and the corpse's skull.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragonKind {
    /// The fire dragon (`FireDragonEntity`, `IafDragonTypes.FIRE`).
    Fire,
    /// The ice dragon (`IceDragonEntity`, `IafDragonTypes.ICE`).
    Ice,
}

/// The kind `kind` names, if this port drives it (`DragonKind` by entity id).
#[must_use]
pub fn dragon_kind(kind: &str) -> Option<DragonKind> {
    match kind {
        FIRE_DRAGON => Some(DragonKind::Fire),
        ICE_DRAGON => Some(DragonKind::Ice),
        _ => None,
    }
}

/// Whether `kind` is a dragon this port drives.
#[must_use]
pub fn is_dragon_kind(kind: &str) -> bool {
    dragon_kind(kind).is_some()
}

/// Where a wild dragon looks for a player: its `FOLLOW_RANGE` attribute
/// (`IafCommonConfig.java:68` `targetSearchLength` 128, set at
/// `DragonBaseEntity.java:295`).
pub const DRAGON_TARGET_RANGE: f64 = 128.0;

/// How far a dragon wanders from its home before turning back
/// (`wanderFromHomeDistance` 40, `IafCommonConfig.java:69`).
pub const DRAGON_HOME_LEASH: f64 = 40.0;

/// The dragon's flight ceiling (`maxFlight` 256, `IafCommonConfig.java:62`;
/// `isBeyondHeight` at `DragonBaseEntity.java:1443`).
pub const DRAGON_FLIGHT_CEILING: f64 = 256.0;

/// A hovering dragon's lift per tick (`IafDragonLogic.java:143`: `+0.08`
/// upward, `+0.12` in water).
pub const HOVER_RISE: f64 = 0.08;

/// A flying dragon's speed per tick at age 0, from the jar's flight formula
/// (`DragonBaseEntity.java:2090-2165`): `MOVEMENT_SPEED 0.15` × the air speed
/// modifier `5.2` × `0.1`, against the `0.9` per-tick damping of `travel` —
/// terminal speed `0.15 · 5.2 · 0.1 / 0.1 = 0.78` blocks/tick.
pub const FLIGHT_SPEED: f64 = 0.78;

/// The reach at which a flying dragon counts as tackling its target: the
/// dragon's box grown by 2 blocks must meet the target's
/// (`IafDragonLogic.java:112-118`).
pub const TACKLE_REACH: f64 = 2.0;

/// The fire dragon's bite animation length in ticks
/// (`FireDragonEntity.java:52`: `ANIMATION_BITE = Animation.create(35)`).
pub const BITE_ANIM_TICKS: i32 = 35;

/// The first tick of a bite that can land its hit (`IafDragonLogic.java:406`:
/// `getAnimationTick() > 15 && getAnimationTick() < 25`).
pub const BITE_HIT_FROM: i32 = 16;

/// The last tick of that window (`IafDragonLogic.java:406`).
pub const BITE_HIT_UNTIL: i32 = 24;

/// How far the dragon's own box is grown to notice a target it can bite
/// (`FireDragonEntity.java:107`: `inflate(2.5F + getRenderSize() * 0.33F)`).
pub const BITE_AGGRO_INFLATE: f64 = 2.5;

/// The render-size term of that growth (`FireDragonEntity.java:107`).
pub const BITE_AGGRO_SIZE_FACTOR: f64 = 0.33;

/// The reach of a landed bite, before its base
/// (`IafDragonLogic.java:405`: `getRenderSize() * 0.2574 * 2 + 2`).
pub const BITE_REACH_FACTOR: f64 = 0.2574;

/// The base reach of a landed bite (`IafDragonLogic.java:405`).
pub const BITE_REACH_BASE: f64 = 2.0;

/// A stage-1 dragon's render size at age 0: `DragonSize.GROWTH_STAGES[0].x0`
/// is 1 and the per-day step is multiplied by `ageFactor` 0
/// (`DragonSize.java:6-10`, `DragonBaseEntity.getRenderSize():1888`).
pub const AGE0_RENDER_SIZE: f64 = 1.0;

/// A dragon's `ATTACK_DAMAGE` at age 0: `FireDragonEntity.java:48` passes a
/// minimum of 1, `DragonBaseEntity.bakeAttributes` adds 1, and the 125-day
/// interpolation starts there.
pub const AGE0_ATTACK_DAMAGE: f32 = 1.0;

/// An axis-aligned box as `[[min x, y, z], [max x, y, z]]`, the shape the
/// engine's `getBoundingBox` reports.
pub type Box = [[f64; 3]; 2];

/// The dragon's box grown by the aggro inflation: the volume in which it
/// starts a bite. `render_size` is the jar's `getRenderSize()` for its age.
#[must_use]
pub fn aggro_inflate(render_size: f64) -> f64 {
    BITE_AGGRO_INFLATE + render_size * BITE_AGGRO_SIZE_FACTOR
}

/// How far a landed bite reaches. `render_size` is the jar's `getRenderSize()`.
#[must_use]
pub fn bite_reach(render_size: f64) -> f64 {
    render_size * BITE_REACH_FACTOR * 2.0 + BITE_REACH_BASE
}

/// Whether a target `distance` blocks away is inside a bite's reach.
#[must_use]
pub fn within_reach(distance: f64, render_size: f64) -> bool {
    distance < bite_reach(render_size)
}

/// `shape` grown by `by` blocks on every side, as `AABB.inflate` does.
#[must_use]
pub fn grown(shape: Box, by: f64) -> Box {
    let [min, max] = shape;
    [
        [min[0] - by, min[1] - by, min[2] - by],
        [max[0] + by, max[1] + by, max[2] + by],
    ]
}

/// Whether two boxes share any point (`AABB.intersects`).
#[must_use]
pub fn intersects(a: Box, b: Box) -> bool {
    (0..3).all(|i| a[0][i] < b[1][i] && b[0][i] < a[1][i])
}

/// What a bite has done at one tick of its animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BiteTick {
    /// The bite lands its hit on this tick.
    pub hit: bool,
    /// The animation is over; the dragon may start another bite.
    pub over: bool,
}

/// One bite in progress: the animation's own tick and whether its hit has landed.
///
/// Upstream applies the hit on every tick of the window; the engine's hurt cooldown
/// absorbs all but the first, so this state applies it once. The animation counts its
/// own ticks rather than reading the entity's: `EntityRef::tick_count` reads **0** at
/// `entity_tick_pre` on this pin (measured in game, `notes.md`), so an animation keyed
/// on it would never reach its window. One `step` is one dragon tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bite {
    tick: i32,
    landed: bool,
}

impl Bite {
    /// A bite that starts now.
    #[must_use]
    pub fn start() -> Self {
        Bite {
            tick: 0,
            landed: false,
        }
    }

    /// Advance the animation one tick: whether the bite lands now and whether it is over.
    pub fn step(&mut self) -> BiteTick {
        self.tick += 1;
        let tick = bite_tick(self.tick);
        let hit = tick.hit && !self.landed;
        if hit {
            self.landed = true;
        }
        BiteTick {
            hit,
            over: tick.over,
        }
    }
}

/// What a bite does `elapsed` ticks after it started.
#[must_use]
pub fn bite_tick(elapsed: i32) -> BiteTick {
    BiteTick {
        hit: (BITE_HIT_FROM..=BITE_HIT_UNTIL).contains(&elapsed),
        over: elapsed >= BITE_ANIM_TICKS,
    }
}

// --- growth (slice 4) ---------------------------------------------------------

/// Ticks of one dragon day (`IafDragonLogic.java:197`: the attribute refresh at
/// `% 24000 == 0`; `DragonBaseEntity.getAgeInDays():986-988` divides by it).
pub const AGE_TICKS_PER_DAY: i32 = 24_000;

/// The oldest age an attribute refresh follows: `getAgeInDays` clamps to
/// `maxTamedDragonAge` 128 (`IafCommonConfig.java:79`) and 128 for a wild dragon.
pub const MAX_AGE_DAYS: i32 = 128;

/// The age at which the jar stops interpolating (`refreshDirtyAttributes`:951:
/// `Math.min(getAgeInDays(), 125)`).
pub const MAX_GROWTH_DAYS: i32 = 125;

/// The fire dragon's attribute ends at age 0 and 125 days
/// (`FireDragonEntity.java:48`: damage 1..1+17, health 500*0.04..500, speed
/// 0.15..0.4; `DragonBaseEntity.java:261-262`: armor 1..20).
pub const DRAGON_MIN_HEALTH: f64 = 20.0;
pub const DRAGON_MAX_HEALTH: f64 = 500.0;
pub const DRAGON_MIN_DAMAGE: f64 = 1.0;
pub const DRAGON_MAX_DAMAGE: f64 = 18.0;
pub const DRAGON_MIN_SPEED: f64 = 0.15;
pub const DRAGON_MAX_SPEED: f64 = 0.4;
pub const DRAGON_MIN_ARMOR: f64 = 1.0;
pub const DRAGON_MAX_ARMOR: f64 = 20.0;

/// The armor `AttributeModifier` upstream adds on top of the base
/// (`DragonBaseEntity.calculateArmorModifier():1111-1118`): exactly 1.0 with no
/// dragon armor worn, and the port carries no dragon armor.
pub const DRAGON_ARMOR_MODIFIER: f64 = 1.0;

/// The dragon's follow range (`IafCommonConfig.java:72` 128, `min(2048, …)`).
pub const DRAGON_FOLLOW_RANGE: f64 = 128.0;

/// The fire dragon's age-0..125 attribute interpolation
/// (`DragonBaseEntity.refreshDirtyAttributes():951-968`, with
/// `FireDragonEntity.java:48`'s ends: health 20..500, damage 1..18, speed
/// 0.15..0.4, armor 1..20; no dragon armor is carried, so the permanent armor
/// modifier `calculateArmorModifier()` is its bare 1.0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragonAttributes {
    pub max_health: f64,
    pub attack_damage: f64,
    pub movement_speed: f64,
    pub armor: f64,
    pub follow_range: f64,
}

/// The age in days of `ticks` of `AgeTicks`, clamped to [`MAX_AGE_DAYS`]
/// (`DragonBaseEntity.getAgeInDays():986-988`).
#[must_use]
pub fn age_days(ticks: i32) -> i32 {
    (ticks / AGE_TICKS_PER_DAY).clamp(0, MAX_AGE_DAYS)
}

/// The dragon stage of an age: 2 at 25 days, 3 at 50, 4 at 75, 5 at 100
/// (`DragonBaseEntity.getDragonStage():1650-1657`).
#[must_use]
pub fn dragon_stage(days: i32) -> i32 {
    if days >= 100 {
        5
    } else if days >= 75 {
        4
    } else if days >= 50 {
        3
    } else if days >= 25 {
        2
    } else {
        1
    }
}

/// The jar's `getRenderSize()` (`DragonBaseEntity.java:1883-1893`): the stage's
/// `DragonSize` span walked `/25` per day inside the stage.
#[must_use]
pub fn render_size(days: i32) -> f32 {
    span_size(dragon_stage(days), days)
}

/// A stage's `DragonSize` span (`DragonSize.java:6-10`): the size the stage
/// starts at and the size its 25 days end at.
fn stage_span(stage: i32) -> (f32, f32) {
    match stage {
        1 => (1.0_f32, 3.0),
        2 => (3.0, 7.0),
        3 => (7.0, 12.5),
        4 => (12.5, 20.0),
        _ => (20.0, 30.0),
    }
}

/// A stage's span walked `/25` per day past the stage's first 25 days, clamped
/// at the span's end (`DragonBaseEntity.getRenderSize():1883-1893`).
fn span_size(stage: i32, days: i32) -> f32 {
    let (x0, x1) = stage_span(stage);
    let step = (x1 - x0) / 25.0;
    if days > MAX_GROWTH_DAYS {
        return x0 + step * 25.0;
    }
    let factor = if stage > 1 {
        days - 25 * (stage - 1)
    } else {
        days
    };
    x0 + step * factor as f32
}

/// The attribute bases a dragon of `days` should carry
/// (`DragonBaseEntity.refreshDirtyAttributes():951-968`).
#[must_use]
pub fn refresh(days: i32) -> DragonAttributes {
    let age = f64::from(days.min(MAX_GROWTH_DAYS));
    let step = |min: f64, max: f64| (max - min) / f64::from(MAX_GROWTH_DAYS);
    let health_step = step(DRAGON_MIN_HEALTH, DRAGON_MAX_HEALTH);
    let damage_step = step(DRAGON_MIN_DAMAGE, DRAGON_MAX_DAMAGE);
    let speed_step = step(DRAGON_MIN_SPEED, DRAGON_MAX_SPEED);
    let armor_step = step(DRAGON_MIN_ARMOR, DRAGON_MAX_ARMOR);
    DragonAttributes {
        max_health: (DRAGON_MIN_HEALTH + health_step * age).round(),
        attack_damage: (DRAGON_MIN_DAMAGE + damage_step * age).round(),
        movement_speed: DRAGON_MIN_SPEED + speed_step * age,
        // Upstream sets the armor base from the *unclamped* age and then adds
        // the permanent modifier; no dragon armor is carried, so that modifier
        // is its bare 1.0 and is folded into the base here.
        armor: DRAGON_MIN_ARMOR + armor_step * f64::from(days) + DRAGON_ARMOR_MODIFIER,
        follow_range: DRAGON_FOLLOW_RANGE,
    }
}

/// The melee damage of an `ATTACK_DAMAGE` attribute value: the jar truncates it
/// (`IafDragonLogic.java:408`: `(int) …`, `DragonBaseEntity.doHurtTarget`).
#[must_use]
pub fn bite_damage(attack_damage: f64) -> f32 {
    attack_damage as i32 as f32
}

/// What one tick of ageing did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgeStep {
    /// The `AgeTicks` value after the tick.
    pub ticks: i32,
    /// This tick crossed a day boundary: refresh the attributes and save the age.
    pub day: bool,
}

/// A dragon's `AgeTicks` as the port keeps it between ticks
/// (`IafDragonLogic.java:196-199`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Age {
    ticks: i32,
}

impl Age {
    /// The age a dragon starts with, read from its `AgeTicks` tag.
    #[must_use]
    pub fn seed(ticks: i32) -> Self {
        Age { ticks }
    }

    /// The current `AgeTicks`.
    #[must_use]
    pub fn ticks(self) -> i32 {
        self.ticks
    }

    /// One tick of ageing: upstream increments, then refreshes on a day boundary.
    pub fn advance(&mut self) -> AgeStep {
        self.ticks = self.ticks.saturating_add(1);
        AgeStep {
            ticks: self.ticks,
            day: self.ticks % AGE_TICKS_PER_DAY == 0,
        }
    }
}

/// Blocks an egg incubates in. Upstream asks its `uranus` library's
/// `BlockUtil.isBurning` (`DragonEggEntity.java:220`), which is not in the
/// mod's repository; the item's own description says "place in an open flame"
/// (`item.iceandfire.dragonegg.jei_desc`), so the port takes the blocks that
/// are an open flame or hotter.
pub const FLAME_BLOCKS: [&str; 6] = [
    "minecraft:fire",
    "minecraft:soul_fire",
    "minecraft:lava",
    "minecraft:magma_block",
    "minecraft:campfire",
    "minecraft:soul_campfire",
];

/// Whether `block` (a block id as the level holds it) is a flame an egg
/// incubates in.
pub fn is_flame(block: &str) -> bool {
    FLAME_BLOCKS.contains(&block)
}

/// One scheduled look at an egg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EggStep {
    /// The `age` state value the egg should carry now.
    pub age: u8,
    /// Whether the dragon is due: the egg is replaced by it.
    pub hatch: bool,
    /// Whether the egg wants another scheduled tick (`false` once it hatched).
    pub again: bool,
}

/// Advances an egg by one [`EGG_STEP_TICKS`] look: in flame it ages one step,
/// and at [`EGG_LAST_AGE`] it hatches. Outside flame it keeps its age and asks
/// to be looked at again — upstream's egg never cools down
/// (`DragonEggEntity.java:219-225` increments only while burning).
pub fn egg_step(age: u8, burning: bool) -> EggStep {
    if !burning {
        return EggStep {
            age: age.min(EGG_LAST_AGE),
            hatch: false,
            again: true,
        };
    }
    if age >= EGG_LAST_AGE {
        EggStep {
            age: EGG_LAST_AGE,
            hatch: true,
            again: false,
        }
    } else {
        EggStep {
            age: age + 1,
            hatch: false,
            again: true,
        }
    }
}

/// What a dragon is doing this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flight {
    /// Rising in place (`IafDragonLogic.java:143`).
    Hover,
    /// Flying at its target (`DragonBaseEntity.java:2090-2165`).
    Pursue,
    /// At the target, inside tackle reach (`IafDragonLogic.java:112-118`).
    Hold,
    /// No target: flying back toward home (`wanderFromHomeDistance`).
    Return,
}

/// A dragon's next position and what it is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub to: [f64; 3],
    pub flight: Flight,
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn horizontal(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (dx, dz) = (a[0] - b[0], a[2] - b[2]);
    (dx * dx + dz * dz).sqrt()
}

/// The nearest player inside the dragon's search range
/// (`DragonAITargetNonTamedGoal`), as the index of `players`.
pub fn choose_target(pos: [f64; 3], players: &[[f64; 3]]) -> Option<usize> {
    players
        .iter()
        .enumerate()
        .map(|(i, p)| (i, distance(pos, *p)))
        .filter(|(_, d)| *d <= DRAGON_TARGET_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// One tick of a dragon's movement. `tamed` dragons never target a player
/// (`DragonAITargetNonTamedGoal.canUse` returns false when tamed); they hover,
/// or fly back to their home when more than the home leash from it. A dragon
/// never rises above `ceiling` (the level's height or `maxFlight`, whichever
/// is lower).
pub fn dragon_step(
    pos: [f64; 3],
    home: [f64; 3],
    target: Option<[f64; 3]>,
    tamed: bool,
    ceiling: f64,
) -> Motion {
    let ceiling = ceiling.min(DRAGON_FLIGHT_CEILING);
    // A tamed dragon is not a threat to players (upstream's tamed target goal
    // only hunts food animals, which this slice does not implement).
    let target = if tamed { None } else { target };
    if let Some(target) = target {
        let d = distance(pos, target);
        if d <= TACKLE_REACH {
            return Motion {
                to: pos,
                flight: Flight::Hold,
            };
        }
        let step = FLIGHT_SPEED.min(d);
        let scale = step / d;
        let mut to = [
            pos[0] + (target[0] - pos[0]) * scale,
            pos[1] + (target[1] - pos[1]) * scale,
            pos[2] + (target[2] - pos[2]) * scale,
        ];
        to[1] = to[1].min(ceiling);
        return Motion {
            to,
            flight: Flight::Pursue,
        };
    }
    // No target: home is a leash when the dragon has strayed, else hover.
    if tamed && horizontal(pos, home) > DRAGON_HOME_LEASH {
        let d = horizontal(pos, home);
        let step = FLIGHT_SPEED.min(d);
        let scale = step / d;
        let mut to = [
            pos[0] + (home[0] - pos[0]) * scale,
            pos[1] + (home[1] - pos[1]).clamp(-FLIGHT_SPEED, FLIGHT_SPEED),
            pos[2] + (home[2] - pos[2]) * scale,
        ];
        to[1] = to[1].min(ceiling);
        return Motion {
            to,
            flight: Flight::Return,
        };
    }
    let mut to = pos;
    if pos[1] < ceiling {
        to[1] = (pos[1] + HOVER_RISE).min(ceiling);
    }
    Motion {
        to,
        flight: Flight::Hover,
    }
}

// --- riding (slice 10) -------------------------------------------------------

/// `ServerboundPlayerInputPacket`'s bit field as the `player_input` hook delivers it
/// (`horizon-client/src/lan/prediction.rs` `keys`, `lan_vehicles.rs` `input_keys`).
pub const INPUT_FORWARD: i32 = 1;
pub const INPUT_BACKWARD: i32 = 2;
pub const INPUT_LEFT: i32 = 4;
pub const INPUT_RIGHT: i32 = 8;
pub const INPUT_JUMP: i32 = 16;
pub const INPUT_SHIFT: i32 = 32;
pub const INPUT_SPRINT: i32 = 64;

/// The rider's keys for one tick (`LocalPlayer.input`, the packet's flags).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RiderInput {
    /// Forward is held (the jar's `rider.zza` +1).
    pub forward: bool,
    /// Backward is held (`zza` -1).
    pub backward: bool,
    /// Left is held (`xxa` +1).
    pub left: bool,
    /// Right is held (`xxa` -1).
    pub right: bool,
    /// Jump is held: climb (`isGoingUp`).
    pub jump: bool,
    /// Sneak (shift) is held: get off, and dive (`isGoingDown`).
    pub sneak: bool,
    /// Sprint is held (the gliding control; the hover branch does not use it).
    pub sprint: bool,
}

impl RiderInput {
    /// Decode the packet's flags.
    #[must_use]
    pub fn from_flags(flags: i32) -> Self {
        RiderInput {
            forward: flags & INPUT_FORWARD != 0,
            backward: flags & INPUT_BACKWARD != 0,
            left: flags & INPUT_LEFT != 0,
            right: flags & INPUT_RIGHT != 0,
            jump: flags & INPUT_JUMP != 0,
            sneak: flags & INPUT_SHIFT != 0,
            sprint: flags & INPUT_SPRINT != 0,
        }
    }

    /// The forward impulse: +1 forward, -1 back, 0 neither (the jar's `zza`).
    #[must_use]
    pub fn forward_impulse(self) -> f64 {
        f64::from(self.forward as i32 - self.backward as i32)
    }

    /// The strafe impulse: +1 left, -1 right, 0 neither (the jar's `xxa`).
    #[must_use]
    pub fn strafe_impulse(self) -> f64 {
        f64::from(self.left as i32 - self.right as i32)
    }
}

/// A click on a live dragon, as upstream's `mobInteract` decides it
/// (`DragonBaseEntity.java:1197-1212`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MountRequest {
    /// The clicking player owns the dragon (`isOwnedBy`).
    pub owned: bool,
    /// The main hand is empty (`stack.isEmpty`).
    pub empty_hand: bool,
    /// The player is sneaking (`isShiftKeyDown`: the inventory, not the mount).
    pub sneaking: bool,
    /// The dragon's stage (`getDragonStage`).
    pub stage: i32,
    /// The player already rides something (`player.isPassenger`).
    pub player_is_passenger: bool,
    /// The dragon already carries a rider.
    pub dragon_has_rider: bool,
}

/// Whether the click mounts the player on the dragon: upstream's
/// `dragonStage > 2 && !player.isPassenger()` inside an owned dragon's empty-hand,
/// non-sneaking branch (`DragonBaseEntity.java:1197-1207`). The jar forces the
/// mount and could stack riders; this port takes one rider.
#[must_use]
pub fn can_mount(request: MountRequest) -> bool {
    request.owned
        && request.empty_hand
        && !request.sneaking
        && request.stage > 2
        && !request.player_is_passenger
        && !request.dragon_has_rider
}

/// The ridden dragon's speed per tick: `MOVEMENT_SPEED * airSpeedModifier` with the
/// 0.9 damping's terminal value (`DragonBaseEntity.travel():2095-2167`). At age 0
/// that is 0.15 * 5.2 = 0.78 - the port's [`FLIGHT_SPEED`] - at 50 days
/// 0.25 * 5.8 = 1.45, and at 125 days 0.4 * 6.7 = 2.68; the modifier maps the
/// age-scaled speed 0.15..0.4 onto 5.2..6.7
/// (`Mth.map(speed, minimumSpeed, maximumSpeed, 0f, 1.5f)`).
#[must_use]
pub fn rider_speed(days: i32) -> f64 {
    let speed = refresh(days).movement_speed;
    let span = DRAGON_MAX_SPEED - DRAGON_MIN_SPEED;
    let modifier = 5.2 + 1.5 * ((speed - DRAGON_MIN_SPEED) / span).clamp(0.0, 1.0);
    speed * modifier
}

/// One tick of a ridden dragon's movement (`DragonBaseEntity.travel():2080-2168`):
/// the rider's keys in the rider's yaw frame at [`rider_speed`], forward halved
/// astern and strafe scaled 0.4, the climb kept under `ceiling`. The port moves by
/// teleport (its flight model), so this is one tick's terminal step, not the jar's
/// velocity integration.
#[must_use]
pub fn rider_step(pos: [f64; 3], yaw: f32, input: RiderInput, days: i32, ceiling: f64) -> [f64; 3] {
    let mut forward = input.forward_impulse();
    if forward <= 0.0 {
        forward *= 0.5;
    }
    let strafe = input.strafe_impulse() * 0.4;
    let vertical = match (input.jump, input.sneak) {
        (true, false) => 1.0,
        (false, true) => -1.0,
        _ => 0.0,
    };
    let step = [strafe, vertical, forward];
    let length_sqr = step.iter().map(|c| c * c).sum::<f64>();
    if length_sqr < 1e-7 {
        return pos;
    }
    let speed = rider_speed(days);
    let scale = if length_sqr > 1.0 {
        speed / length_sqr.sqrt()
    } else {
        speed
    };
    let step = step.map(|c| c * scale);
    let radians = f64::from(yaw).to_radians();
    let (sin, cos) = (radians.sin(), radians.cos());
    let x = pos[0] + step[0] * cos - step[2] * sin;
    let z = pos[2] + step[2] * cos + step[0] * sin;
    let mut y = pos[1] + step[1];
    if step[1] > 0.0 {
        y = y.min(ceiling);
    }
    [x, y, z]
}

// --- the rider's charge (slices 11 and 19) ----------------------------------

/// The fire charge's fuse in ticks: the jar starts `ANIMATION_FIRECHARGE` on a
/// rider's strike and the charge leaves at the animation's 20th tick
/// (`FireDragonEntity.riderShootFire:155-176`).
pub const CHARGE_FUSE_TICKS: i32 = 20;

/// The ice charge's fuse: `IceDragonEntity.riderShootFire` runs the same
/// animation but fires its charge at the 15th tick (`:206-235`).
pub const ICE_CHARGE_FUSE_TICKS: i32 = 15;

/// `attackDamageFire` (`IafCommonConfig.java:61`, default 2): the fire charge's
/// damage per dragon stage (`DragonChargeEntity.onHit`:
/// `getDamage() * shootingDragon.getDragonStage()`).
pub const CHARGE_DAMAGE_PER_STAGE: f64 = 2.0;

/// `attackDamageIce` (`IafCommonConfig.java:62`, default 2.5): the ice charge's
/// damage per dragon stage (`IceDragonChargeEntity.getDamage`).
pub const ICE_CHARGE_DAMAGE_PER_STAGE: f64 = 2.5;

/// The shot's inaccuracy: the jar's `0.0075 * inaccuracy` gaussian on each
/// component (`FireDragonEntity.riderShootFire:167-169`).
pub const CHARGE_INACCURACY: f64 = 0.0075;

/// How far along the rider's look the charge starts: the jar spawns it at the
/// dragon's `getHeadPosition()`, ahead of the body; the pin's eye position is
/// the body's centre, so the port steps ahead of the rider's own box.
pub const CHARGE_SPAWN_OFFSET: f64 = 1.5;

/// Whether a dragon at `stage` shoots a charge: upstream's travel gate
/// `getDragonStage() > 1` with `riderShootFire`'s `!isBaby()`
/// (`DragonBaseEntity.java:2376`, `isBaby():1673`).
#[must_use]
pub fn can_charge(stage: i32) -> bool {
    stage > 1
}

/// The charge's damage at `stage` for a dragon `kind`: `attackDamageFire * stage`
/// for a fire dragon, `attackDamageIce * stage` for an ice one
/// (`DragonChargeEntity.onHit`).
#[must_use]
pub fn charge_damage(kind: DragonKind, stage: i32) -> f32 {
    let per_stage = match kind {
        DragonKind::Fire => CHARGE_DAMAGE_PER_STAGE,
        DragonKind::Ice => ICE_CHARGE_DAMAGE_PER_STAGE,
    };
    (per_stage * f64::from(stage)) as f32
}

/// The charge's fuse for a dragon `kind`: the jar's animation fires the fire
/// dragon's charge on its 20th tick and the ice dragon's on its 15th.
#[must_use]
pub fn charge_fuse_ticks(kind: DragonKind) -> i32 {
    match kind {
        DragonKind::Fire => CHARGE_FUSE_TICKS,
        DragonKind::Ice => ICE_CHARGE_FUSE_TICKS,
    }
}

/// Whether a charge's impact hurts a target: upstream skips its shooter, the
/// dragon itself and the dragon's allies (`DragonChargeEntity.canHitMob`,
/// `onHit`).
#[must_use]
pub fn charge_damages_target(shooter: bool, same_team: bool) -> bool {
    !shooter && !same_team
}

/// A rider's look direction from yaw and pitch in degrees: vanilla's
/// `Entity.getLookAngle` (yaw 0 faces south, +Z; 90 west, -X; a positive pitch
/// looks down).
#[must_use]
pub fn look_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let yaw = f64::from(yaw).to_radians();
    let pitch = f64::from(pitch).to_radians();
    let (yaw_sin, yaw_cos) = (yaw.sin(), yaw.cos());
    let (pitch_sin, pitch_cos) = (pitch.sin(), pitch.cos());
    [-yaw_sin * pitch_cos, -pitch_sin, yaw_cos * pitch_cos]
}

/// One charge's fuse: the ticks left until the shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChargeFuse {
    remaining: i32,
}

impl ChargeFuse {
    /// A fuse started by a rider's strike of the fire dragon.
    #[must_use]
    pub fn start() -> Self {
        Self::after(CHARGE_FUSE_TICKS)
    }

    /// A fuse `ticks` long: the fire dragon's animation is 20 ticks, the ice
    /// dragon's 15.
    #[must_use]
    pub fn after(ticks: i32) -> Self {
        Self { remaining: ticks }
    }

    /// The ticks left before the shot.
    #[must_use]
    pub fn remaining(self) -> i32 {
        self.remaining
    }

    /// One tick passes: true on the tick the charge fires (the 20th).
    pub fn step(&mut self) -> bool {
        self.remaining -= 1;
        self.remaining <= 0
    }
}

// --- the charge's block-area destruction and fire (slice 12) ----------------

/// The charge's base radius for stages ≤ 3: the jar's `x = y = z = 2`
/// (`IafDragonDestructionManager.destroyAreaCharge:114-116`).
pub const CHARGE_AREA_RADIUS: i32 = 2;

/// The cells one charge walks around its impact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChargeArea {
    /// The radius of the box whose cells the distance roll may destroy.
    pub destroy_radius: [i32; 3],
    /// The radius of the box whose cells are attacked (one wider for stages 4-5).
    pub attack_radius: [i32; 3],
    /// The squared radius `ff` the larger stages limit both steps to; `None` for ≤ 3.
    pub falloff: Option<f64>,
}

/// The jar's charge area at `stage` around the impact
/// (`IafDragonDestructionManager.destroyAreaCharge:114-146`): stages ≤ 3 walk one
/// 5×5×5 box; stages 4-5 draw a jittered radius (`radius` 2 or 3 plus `nextInt(2)`
/// per axis), limit themselves to the sphere `f = (x+y+z)·0.333 + 0.5, ff = f²`,
/// destroy inside it and attack one block further (`x++` after the destroy loop).
#[must_use]
pub fn charge_area(stage: i32, jitter: [i32; 3]) -> ChargeArea {
    if stage <= 3 {
        return ChargeArea {
            destroy_radius: [CHARGE_AREA_RADIUS; 3],
            attack_radius: [CHARGE_AREA_RADIUS; 3],
            falloff: None,
        };
    }
    let radius = if stage == 4 { 2 } else { 3 };
    let r = [radius + jitter[0], radius + jitter[1], radius + jitter[2]];
    let f = (r[0] + r[1] + r[2]) as f32 * 0.333 + 0.5;
    let ff = f * f;
    ChargeArea {
        destroy_radius: r,
        attack_radius: [r[0] + 1, r[1] + 1, r[2] + 1],
        falloff: Some(f64::from(ff)),
    }
}

/// Whether the charge's destroy step breaks a cell `dist_sqr` away on `roll`
/// (`destroyAreaCharge:118-121,135-140`): `roll·3 > distSqr`, and for the larger
/// stages only inside the sphere, as `roll·3 > distSqr/ff`.
#[must_use]
pub fn charge_destroys(falloff: Option<f64>, dist_sqr: f64, roll: f32) -> bool {
    let roll = f64::from(roll) * 3.0;
    match falloff {
        None => roll > dist_sqr,
        Some(ff) => dist_sqr <= ff && roll > dist_sqr / ff,
    }
}

/// Whether the charge's attack step runs on a cell (`destroyAreaCharge:120-122,145-147`):
/// a coin flip for stages ≤ 3; always for 4-5, but only inside the sphere.
#[must_use]
pub fn charge_attacks(falloff: Option<f64>, dist_sqr: f64, coin: bool) -> bool {
    match falloff {
        None => coin,
        Some(ff) => dist_sqr <= ff,
    }
}

/// `uuid` (the pin's `u128` form of a player's UUID) as the hyphenated string
/// the egg's `OwnerUUID` tag holds (`DragonEggEntity.java:71`: `EntityReference`).
pub fn format_uuid(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The model texture's space in texels. The carried Tabula file declares
/// 256x128, but the pack's skin is 512x256 and the model's UVs are pixels of
/// it: sampling at 1:1 leaves 472 of 576 faces fully transparent, at the real
/// size 98 (measured against `red_1.png`).
pub const MODEL_TEXTURE: [f32; 2] = [512.0, 256.0];

/// The draw API's UV unit: a sprite is 16 per side (`CubeFace::uv`).
const DRAW_UV: f32 = 16.0;

/// One step of the pose that takes the entity frame (at the feet, +y up, the
/// front +z) into the dragon model's frame and then to blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PoseOp {
    /// Turn about +y by degrees, counterclockwise seen from above.
    Turn(f32),
    /// Scale about the origin.
    Scale([f32; 3]),
    /// Move the origin.
    Move([f32; 3]),
}

/// The dragon's pose at `yaw` (degrees: 0 south, 90 west) and `render_size`
/// (the jar's `getRenderSize`), as the calls a renderer makes in order:
/// vanilla `LivingEntityRenderer`'s turn, flip, renderer scale,
/// `translate(0, -1.501, 0)` and the texel scale. The model is Tabula's:
/// texels, +y down, the front -z.
pub fn dragon_pose(yaw: f32, render_size: f32) -> [PoseOp; 5] {
    [
        PoseOp::Turn(-yaw),
        PoseOp::Scale([1.0, -1.0, -1.0]),
        PoseOp::Scale([render_size / 3.0; 3]),
        PoseOp::Move([0.0, -1.501, 0.0]),
        PoseOp::Scale([1.0 / 16.0; 3]),
    ]
}

/// `p` (model texels, +y down, the front -z) after `ops`, in blocks from the
/// entity's feet. A draw call composes onto the pose for what is drawn after
/// it, so a point goes through the last op first.
pub fn apply_pose(ops: &[PoseOp], p: [f32; 3]) -> [f32; 3] {
    let mut v = p;
    for op in ops.iter().rev() {
        v = match *op {
            PoseOp::Turn(degrees) => {
                let r = degrees.to_radians();
                let (s, c) = (r.sin(), r.cos());
                [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
            }
            PoseOp::Scale(k) => [v[0] * k[0], v[1] * k[1], v[2] * k[2]],
            PoseOp::Move(d) => [v[0] + d[0], v[1] + d[1], v[2] + d[2]],
        };
    }
    v
}

/// The six face UVs of a box `size` at texture offset `uv`, in the draw API's
/// order (down, up, north, south, west, east) and units (16 per side of the
/// sprite): `ModelPart.Cube`'s net, normalised from the 256x128 texture.
/// `mirror` swaps each face's u, as a mirrored box shows its texture.
pub fn face_uvs(uv: [u16; 2], size: [f32; 3], mirror: bool) -> [[f32; 4]; 6] {
    let [w, h, d] = size;
    let (u, v) = (f32::from(uv[0]), f32::from(uv[1]));
    let (u1, u2, u3) = (u + d, u + d + w, u + d + w + w);
    let (u4, u5) = (u + d + w + d, u + d + w + d + w);
    let (v1, v2) = (v + d, v + d + h);
    let norm = |r: [f32; 4]| {
        [
            r[0] / MODEL_TEXTURE[0] * DRAW_UV,
            r[1] / MODEL_TEXTURE[1] * DRAW_UV,
            r[2] / MODEL_TEXTURE[0] * DRAW_UV,
            r[3] / MODEL_TEXTURE[1] * DRAW_UV,
        ]
    };
    let mut faces = [
        norm([u1, v, u2, v1]),
        norm([u2, v, u3, v1]),
        norm([u1, v1, u2, v2]),
        norm([u4, v1, u5, v2]),
        norm([u, v1, u1, v2]),
        norm([u2, v1, u4, v2]),
    ];
    if mirror {
        for face in &mut faces {
            face.swap(0, 2);
        }
    }
    faces
}

// --- the breath weapon (slice 5) ---------------------------------------------

/// The most ticks a breath lasts per day of the dragon's age
/// (`IafCommonConfig.java:80`: `maxBreathTimeMul` default 2).
pub const MAX_BREATH_TIME_MUL: f64 = 2.0;

/// The progress at which a breath reaches its target
/// (`IafDragonLogic.java:290-291`: `if (burnProgress < 40) burnProgress++`).
pub const BREATH_FULL_PROGRESS: f64 = 40.0;

/// The factor between the head→target distance and the breath's sample length
/// (`DragonBaseEntity.java:2790`: `2.5F * Math.sqrt(distanceToSqr(...))`).
pub const BREATH_DISTANCE_SCALE: f64 = 2.5;

/// The divisor of a breath's sample step
/// (`DragonBaseEntity.java:2792`: `(int) Math.ceil(conqueredDistance / 100)`).
pub const BREATH_STEP_DIVISOR: f64 = 100.0;

/// The damage radius of a breath at the smaller stages
/// (`IafDragonDestructionManager.java:55`: `damageRadius = 3.5`).
pub const BREATH_BASE_RADIUS: f64 = 3.5;

/// The explosion resistance under which a breath may break a block
/// (`DragonUtils.canDragonBreak`: `getExplosionResistance() < 1200`).
pub const DRAGON_BLOCK_RESISTANCE_MAX: f64 = 1200.0;

/// How long a breath may last, in ticks, for a dragon of `days`
/// (`IafDragonLogic.java:284`: `getAgeInDays() * maxBreathTimeMul`).
#[must_use]
pub fn breath_cap(days: i32) -> f64 {
    f64::from(days) * MAX_BREATH_TIME_MUL
}

/// What one tick of breathing did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreathTick {
    /// `burnProgress` after the tick: how far along its target line the breath reaches.
    pub progress: f64,
    /// The age cap was hit: the jar zeroes the counter and stops the breath.
    pub stopped: bool,
}

/// A dragon's breath between ticks: `fireBreathTicks` and `burnProgress`
/// (`DragonBaseEntity.java:222,164`; stepped by `IafDragonLogic.updateDragonCommon:283-292`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    ticks: i32,
    progress: f64,
}

impl Breath {
    /// A breath that has just started.
    #[must_use]
    pub fn new() -> Self {
        Breath {
            ticks: 0,
            progress: 0.0,
        }
    }

    /// The current `burnProgress`.
    #[must_use]
    pub fn progress(self) -> f64 {
        self.progress
    }

    /// The current `fireBreathTicks`.
    #[must_use]
    pub fn ticks(self) -> i32 {
        self.ticks
    }

    /// One tick: `breathing` is whether the dragon wants to breathe now. Past `cap` ticks
    /// the counter and the progress reset to zero and the breath stops; a breathing
    /// dragon advances both; an idle one's progress drops to zero, its count kept.
    pub fn step(&mut self, cap: f64, breathing: bool) -> BreathTick {
        if f64::from(self.ticks) > cap {
            self.ticks = 0;
            self.progress = 0.0;
            return BreathTick {
                progress: 0.0,
                stopped: true,
            };
        }
        if breathing {
            self.ticks += 1;
            if self.progress < BREATH_FULL_PROGRESS {
                self.progress += 1.0;
            }
        } else {
            self.progress = 0.0;
        }
        BreathTick {
            progress: self.progress,
            stopped: false,
        }
    }
}

impl Default for Breath {
    fn default() -> Self {
        Self::new()
    }
}

/// The length of a breath's sample line: `2.5 ×` the head→target distance
/// (`DragonBaseEntity.java:2790`).
#[must_use]
pub fn breath_distance(head: [f64; 3], target: [f64; 3]) -> f64 {
    (BREATH_DISTANCE_SCALE * distance(head, target)).max(0.0)
}

/// The points a breath samples this tick, along the head→target line
/// (`DragonBaseEntity.performNormalBreathAttack:2791-2797`): `progress` of the way to
/// full, scaled by [`BREATH_DISTANCE_SCALE`], stepped by `ceil(conquered / 100)` with a
/// floor of one.
#[must_use]
pub fn breath_samples(head: [f64; 3], target: [f64; 3], progress: f64) -> Vec<[f64; 3]> {
    let distance = breath_distance(head, target);
    if distance <= 0.0 {
        return Vec::new();
    }
    let conquered = progress / BREATH_FULL_PROGRESS * distance;
    let increment = (conquered / BREATH_STEP_DIVISOR).ceil() as i64;
    let mut samples = Vec::new();
    let mut i = 0_i64;
    while (i as f64) < conquered {
        let t = i as f64 / distance;
        samples.push([
            head[0] + (target[0] - head[0]) * t,
            head[1] + (target[1] - head[1]) * t,
            head[2] + (target[2] - head[2]) * t,
        ]);
        i += increment;
    }
    samples
}

/// The cells one breath attacks around a centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreathArea {
    /// The first cell, inclusive.
    pub min: [i32; 3],
    /// The last cell, inclusive.
    pub max: [i32; 3],
    /// The squared radius of the sphere the larger stages fall off in; `None` for the
    /// 3×3×3 of the smaller ones.
    pub falloff: Option<f64>,
    /// The radius of the breath's damage box (`damageRadius`).
    pub damage_radius: f64,
}

/// The jar's attack area at `stage` around `center`
/// (`IafDragonDestructionManager.destroyAreaBreath:57-97`): a 3×3×3 box for stages ≤ 3;
/// for 4-5 a box of `radius` (`4 → 2`, `5 → 3`) around it with a distance falloff
/// (`f = (x+y+z)·0.333 + 0.5`, `ff = f²`, `damageRadius = 2.5 + f·1.2`). Every
/// `nextInt(1)` in the jar's jitter is zero, so the box is exact.
#[must_use]
pub fn breath_area(stage: i32, center: [i32; 3]) -> BreathArea {
    if stage <= 3 {
        return BreathArea {
            min: [center[0] - 1, center[1] - 1, center[2] - 1],
            max: [center[0] + 1, center[1] + 1, center[2] + 1],
            falloff: None,
            damage_radius: BREATH_BASE_RADIUS,
        };
    }
    let radius = if stage == 4 { 2 } else { 3 };
    // The jar's jitter is `nextInt(1)`, always zero: the box is exact.
    let f = (radius + radius + radius) as f32 * 0.333 + 0.5;
    let ff = f * f;
    BreathArea {
        min: [center[0] - radius, center[1] - radius, center[2] - radius],
        max: [center[0] + radius, center[1] + radius, center[2] + radius],
        falloff: Some(f64::from(ff)),
        damage_radius: f64::from(2.5 + f * 1.2),
    }
}

/// Whether a breath attacks the cell `dist_sqr` from its centre
/// (`IafDragonDestructionManager.java:62,81`): the 3×3×3 passes on a coin flip; the
/// larger stages when inside the sphere and under the distance roll
/// (`nextFloat() > distSqr / ff`).
#[must_use]
pub fn breath_attacks(falloff: Option<f64>, dist_sqr: f64, coin: bool, roll: f32) -> bool {
    match falloff {
        None => coin,
        Some(ff) => dist_sqr <= ff && f64::from(roll) > dist_sqr / ff,
    }
}

/// The block families `transformBlockFire` sends to air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FirePlants {
    /// In `minecraft:leaves`.
    pub leaves: bool,
    /// In `minecraft:flowers`.
    pub flowers: bool,
    /// In `minecraft:crops`.
    pub crops: bool,
    /// `minecraft:snow`.
    pub snow: bool,
}

impl FirePlants {
    /// Whether any of the four families is set: the jar sends each of them to air.
    #[must_use]
    pub fn is_burnable(self) -> bool {
        self.leaves || self.flowers || self.crops || self.snow
    }
}

/// What a fire breath leaves of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FireTransform {
    /// Become air (`Blocks.AIR`).
    Burn,
    /// Unchanged: the jar's other transforms (the charred family, ash) are not carried.
    Keep,
}

/// `transformBlockFire` as far as the port carries its results
/// (`IafDragonDestructionManager.java:273-290`): leaves, flowers, crops and snow
/// become air; every other block keeps its state.
#[must_use]
pub fn fire_transform(plants: FirePlants) -> FireTransform {
    if plants.leaves || plants.flowers || plants.crops || plants.snow {
        FireTransform::Burn
    } else {
        FireTransform::Keep
    }
}

/// Whether the jar places fire above an attacked block
/// (`IafDragonDestructionManager.java:224-226`): the transformed block is solid, the
/// cell above takes a replacement and the attacked block occludes.
#[must_use]
pub fn fire_above(transformed_solid: bool, above_replaceable: bool, state_occludes: bool) -> bool {
    transformed_solid && above_replaceable && state_occludes
}

/// Whether a breath may break a block (`DragonUtils.canDragonBreak`): mob griefing is
/// on and the block's explosion resistance is under
/// [`DRAGON_BLOCK_RESISTANCE_MAX`]. The jar's own blacklist tag is not carried.
#[must_use]
pub fn can_breath_break(mob_griefing: bool, explosion_resistance: f64) -> bool {
    mob_griefing && explosion_resistance < DRAGON_BLOCK_RESISTANCE_MAX
}

// --- the breath's entity damage and ignition (slice 6) ----------------------

/// The fire dragon's breath damage scale
/// (`IafCommonConfig.java:61`: `attackDamageFire`, default 2).
pub const BREATH_ATTACK_DAMAGE: f64 = 2.0;

/// How many seconds a fire dragon's breath leaves its target burning
/// (`IafDragonDestructionManager.java:43`: `5 + dragon.getDragonStage() * 5`).
#[must_use]
pub fn breath_status_duration(stage: i32) -> i32 {
    5 + stage * 5
}

/// The fire ticks that ignition sets (`LivingEntity.igniteForSeconds`: seconds × 20).
#[must_use]
pub fn breath_fire_ticks(stage: i32) -> i32 {
    breath_status_duration(stage) * 20
}

/// The damage one breath area attack deals (`IafDragonDestructionManager.java:87`:
/// `float stageDamage = dragon.getDragonStage() * damageScale`).
#[must_use]
pub fn breath_damage(stage: i32) -> f32 {
    stage as f32 * BREATH_ATTACK_DAMAGE as f32
}

/// Whether a breath area attack hits a target
/// (`IafDragonDestructionManager.java:100`): not on the dragon's team, not the dragon
/// itself, and in its line of sight.
#[must_use]
pub fn breath_damages_target(is_dragon: bool, same_team: bool, seen: bool) -> bool {
    !is_dragon && !same_team && seen
}

/// The box a breath's entity damage searches
/// (`IafDragonDestructionManager.java:89-98`): the attacked cell's centre ±
/// `damageRadius`.
#[must_use]
pub fn breath_damage_box(center: [i32; 3], radius: f64) -> ([f64; 3], [f64; 3]) {
    let at = [
        f64::from(center[0]),
        f64::from(center[1]),
        f64::from(center[2]),
    ];
    (
        [at[0] - radius, at[1] - radius, at[2] - radius],
        [at[0] + radius, at[1] + radius, at[2] + radius],
    )
}

// --- the ice breath (slice 16) ----------------------------------------------

/// The ice dragon's breath damage scale
/// (`IafCommonConfig.java:62`: `attackDamageIce`, default 2.5).
pub const ICE_BREATH_ATTACK_DAMAGE: f64 = 2.5;

/// How many seconds an ice dragon's FROZEN effect lasts
/// (`IafDragonDestructionManager.java:46`: `50 * dragon.getDragonStage()`).
#[must_use]
pub fn ice_breath_status_duration(stage: i32) -> i32 {
    50 * stage
}

/// The damage one ice breath area attack deals
/// (`IafDragonDestructionManager.java:87`: `stageDamage = stage * damageScale`).
#[must_use]
pub fn ice_breath_damage(stage: i32) -> f32 {
    stage as f32 * ICE_BREATH_ATTACK_DAMAGE as f32
}

/// The block a spreading snowy block freezes into
/// (`IafDragonDestructionManager.java:294-295`).
pub const FROZEN_GRASS: &str = "iceandfire:frozen_grass";
/// The block dirt and snow freeze into (`:296-297`).
pub const FROZEN_DIRT: &str = "iceandfire:frozen_dirt";
/// The block gravel and sand freeze into (`:298-299`).
pub const FROZEN_GRAVEL: &str = "iceandfire:frozen_gravel";
/// The block cobblestones freeze into (`:300-301`).
pub const FROZEN_COBBLESTONE: &str = "iceandfire:frozen_cobblestone";
/// The block the overworld's base stones freeze into (`:302-303`).
pub const FROZEN_STONE: &str = "iceandfire:frozen_stone";
/// The block a dirt path freezes into (`:304-305`).
pub const FROZEN_DIRT_PATH: &str = "iceandfire:frozen_dirt_path";
/// The block logs and planks freeze into (`:306-307`).
pub const FROZEN_SPLINTERS: &str = "iceandfire:frozen_splinters";
/// The elemental block an ice breath may place above an attacked cell
/// (`:219-221`: `IafBlocks.DRAGON_ICE_SPIKES`).
pub const DRAGON_ICE_SPIKES: &str = "iceandfire:dragon_ice_spikes";

/// The blocks whose class is the pin's `SpreadingSnowyBlock`
/// (`IafDragonDestructionManager.java:294` reads `instanceof SpreadingSnowyBlock`):
/// `minecraft:grass_block` and `minecraft:mycelium` carry the class in the pin's
/// `block-behaviours.json`; `minecraft:podzol` does not.
pub const SPREADING_SNOWY: [&str; 2] = ["minecraft:grass_block", "minecraft:mycelium"];

/// The blocks of NeoForge's `c:gravels` convention tag, mapped at 26.3 (the pin
/// ships no `c:` tags): the one vanilla gravel.
pub const GRAVELS: [&str; 1] = ["minecraft:gravel"];

/// The blocks of NeoForge's `c:cobblestones` convention tag, mapped at 26.3:
/// vanilla's cobblestone and its deepslate equivalent.
pub const COBBLESTONES: [&str; 2] = ["minecraft:cobblestone", "minecraft:cobbled_deepslate"];

/// The block families `transformBlockIce` reads, as the glue resolves them from
/// the level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrostInput<'a> {
    /// The block's id.
    pub block: &'a str,
    /// In `minecraft:dirt`.
    pub dirt_tag: bool,
    /// In `minecraft:snow`.
    pub snow_tag: bool,
    /// In `minecraft:sand`.
    pub sand_tag: bool,
    /// The state has a block entity (`BlockState.hasBlockEntity()`).
    pub has_block_entity: bool,
    /// In `minecraft:base_stone_overworld`.
    pub base_stone_tag: bool,
    /// In `minecraft:logs`.
    pub logs_tag: bool,
    /// In `minecraft:planks`.
    pub planks_tag: bool,
    /// The plants `transformBlockFire` also sends to air.
    pub plants: FirePlants,
}

/// What an ice breath leaves of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrostTransform {
    /// Become ice (`Blocks.WATER` → `Blocks.ICE`).
    Freeze,
    /// Become air (`Blocks.AIR`).
    Burn,
    /// Unchanged.
    Keep,
    /// Become a block of the frozen family.
    Frozen(&'static str),
}

/// `transformBlockIce` (`IafDragonDestructionManager.java:293-313`), in the jar's
/// order: a spreading snowy block becomes frozen grass; the dirt block or any
/// snow becomes frozen dirt; gravel or block-entity-free sand becomes frozen
/// gravel; cobblestones frozen cobblestone; the overworld's base stones frozen
/// stone; a dirt path frozen dirt path; logs and planks frozen splinters; water
/// becomes ice; leaves, flowers, crops and snow-layer become air; anything else
/// keeps its state.
#[must_use]
pub fn frost_transform(input: FrostInput<'_>) -> FrostTransform {
    if SPREADING_SNOWY.contains(&input.block) {
        FrostTransform::Frozen(FROZEN_GRASS)
    } else if (input.dirt_tag && input.block == "minecraft:dirt") || input.snow_tag {
        FrostTransform::Frozen(FROZEN_DIRT)
    } else if GRAVELS.contains(&input.block) || (input.sand_tag && !input.has_block_entity) {
        FrostTransform::Frozen(FROZEN_GRAVEL)
    } else if COBBLESTONES.contains(&input.block) {
        FrostTransform::Frozen(FROZEN_COBBLESTONE)
    } else if input.base_stone_tag && input.block != FROZEN_COBBLESTONE {
        FrostTransform::Frozen(FROZEN_STONE)
    } else if input.block == "minecraft:dirt_path" {
        FrostTransform::Frozen(FROZEN_DIRT_PATH)
    } else if input.logs_tag || input.planks_tag {
        FrostTransform::Frozen(FROZEN_SPLINTERS)
    } else if input.block == "minecraft:water" {
        FrostTransform::Freeze
    } else if input.plants.is_burnable() {
        FrostTransform::Burn
    } else {
        FrostTransform::Keep
    }
}

/// The jar's ice elemental roll (`IafDragonDestructionManager.java:220`:
/// `dragon.getRandom().nextInt(9) == 0`).
#[must_use]
pub fn ice_spike_roll(roll: i32) -> bool {
    roll == 0
}

/// Whether an ice breath places its elemental block above the attacked cell
/// (`IafDragonDestructionManager.java:219-226`): the roll, the transformed block
/// solid, the cell above fluid-free, not occluding, and the attacked block
/// occluding. `DragonUtils.canDragonBreak` on the cell above is the glue's.
#[must_use]
pub fn ice_spike_above(
    do_place: bool,
    transformed_solid: bool,
    above_has_fluid: bool,
    above_occludes: bool,
    state_occludes: bool,
) -> bool {
    do_place && transformed_solid && !above_has_fluid && !above_occludes && state_occludes
}

// --- the dragon's hunger and its corpse loot (slice 7) -----------------------

/// The top of a dragon's hunger (`DragonBaseEntity.setHunger`: `Mth.clamp(hunger, 0, 100)`).
pub const HUNGER_MAX: i32 = 100;

/// Ticks between two hunger losses (`IafCommonConfig.java:74`: `hungerTickRate` 3000).
pub const HUNGER_TICK_RATE: i32 = 3000;

/// A dragon's `Hunger` between ticks (`DragonBaseEntity.java:970-976`, stepped by
/// `IafDragonLogic.updateDragonCommon:202-205`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunger {
    points: i32,
    ticks: i32,
}

impl Hunger {
    /// The hunger a dragon starts with, read from its `Hunger` tag and clamped.
    #[must_use]
    pub fn seed(points: i32) -> Self {
        Hunger {
            points: points.clamp(0, HUNGER_MAX),
            ticks: 0,
        }
    }

    /// The current `Hunger`.
    #[must_use]
    pub fn points(self) -> i32 {
        self.points
    }

    /// One tick: every [`HUNGER_TICK_RATE`]th tick a dragon above zero loses a point,
    /// and the new value is returned (`None` on every other tick).
    pub fn advance(&mut self) -> Option<i32> {
        self.ticks = self.ticks.saturating_add(1);
        if self.ticks % HUNGER_TICK_RATE == 0 && self.points > 0 {
            self.points -= 1;
            return Some(self.points);
        }
        None
    }
}

/// The last death stage of a dragon of `days`: upstream removes the corpse once
/// `getDeathStage() >= getAgeInDays() / 5`, and the harvest stops at 25
/// (`DragonBaseEntity.java:623-628,1142`).
#[must_use]
pub fn death_stage_max(days: i32) -> i32 {
    (days.max(0) / 5).min(25)
}

/// The loot table a dragon corpse rolls at `death_stage`
/// (`FireDragonEntity.java:297-303` and its ice counterpart): the skeleton
/// table from half the stages on, else the male or female one of the kind.
#[must_use]
pub fn dead_loot_table(kind: DragonKind, male: bool, death_stage: i32, days: i32) -> &'static str {
    match (kind, death_stage >= (days.max(0) / 5) / 2, male) {
        (DragonKind::Fire, true, _) => "iceandfire:entities/dragon/fire_dragon_skeleton",
        (DragonKind::Fire, false, true) => "iceandfire:entities/dragon/fire_dragon_male",
        (DragonKind::Fire, false, false) => "iceandfire:entities/dragon/fire_dragon_female",
        (DragonKind::Ice, true, _) => "iceandfire:entities/dragon/ice_dragon_skeleton",
        (DragonKind::Ice, false, true) => "iceandfire:entities/dragon/ice_dragon_male",
        (DragonKind::Ice, false, false) => "iceandfire:entities/dragon/ice_dragon_female",
    }
}

/// The items one dragon kind names at its harvest stages
/// (`DragonBaseEntity.java:1296-1312`, through each kind's `getBloodItem`,
/// `getHeartItem` and `getSkull`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HarvestItems {
    /// The blood a bottle fills (`getBloodItem`).
    pub blood: &'static str,
    /// The heart at the halfway stage (`getHeartItem`).
    pub heart: &'static str,
    /// The skull at the last stage, which discards the body (`getSkull`).
    pub skull: &'static str,
}

/// The harvest items of `kind` (`FireDragonEntity.java:415-430`,
/// `IceDragonEntity.java:540-563`).
#[must_use]
pub fn harvest_items(kind: DragonKind) -> HarvestItems {
    match kind {
        DragonKind::Fire => HarvestItems {
            blood: DRAGON_BLOOD,
            heart: DRAGON_HEART,
            skull: DRAGON_SKULL,
        },
        DragonKind::Ice => HarvestItems {
            blood: ICE_DRAGON_BLOOD,
            heart: ICE_DRAGON_HEART,
            skull: ICE_DRAGON_SKULL,
        },
    }
}

/// The jar's `dragon_loot` loot function applied to one rolled stack
/// (`DragonLootFunction.run`): the dragon's age scales the count, and an egg from
/// an immature dragon becomes scales. `roll` is one draw of the dragon's random.
/// `None` leaves the stack as it rolled.
#[must_use]
pub fn dragon_loot(item: &str, days: i32, roll: u32) -> Option<(&'static str, i32)> {
    let days = days.max(0);
    let roll = i32::try_from(roll).unwrap_or(i32::MAX);
    match item {
        "iceandfire:dragonbone" => Some(("iceandfire:dragonbone", 1 + roll % (1 + days / 25))),
        "iceandfire:dragonscales_red" => Some((
            "iceandfire:dragonscales_red",
            days / 25 + roll % (1 + days / 5),
        )),
        "iceandfire:dragonscales_blue" => Some((
            "iceandfire:dragonscales_blue",
            days / 25 + roll % (1 + days / 5),
        )),
        "iceandfire:fire_dragon_flesh" => {
            Some(("iceandfire:fire_dragon_flesh", 1 + roll % (1 + days / 25)))
        }
        "iceandfire:ice_dragon_flesh" => {
            Some(("iceandfire:ice_dragon_flesh", 1 + roll % (1 + days / 25)))
        }
        "iceandfire:dragonegg_red" => egg_or_scales(
            "iceandfire:dragonegg_red",
            "iceandfire:dragonscales_red",
            days,
            roll,
        ),
        "iceandfire:dragonegg_blue" => egg_or_scales(
            "iceandfire:dragonegg_blue",
            "iceandfire:dragonscales_blue",
            days,
            roll,
        ),
        _ => None,
    }
}

/// The jar's `DragonLootFunction` on an egg: a mature dragon's egg stays as it
/// rolled, an immature one's becomes the kind's scales (`DragonLootFunction.run`).
fn egg_or_scales(
    egg: &'static str,
    scales: &'static str,
    days: i32,
    roll: i32,
) -> Option<(&'static str, i32)> {
    if dragon_stage(days) >= 4 {
        Some((egg, 1))
    } else {
        Some((scales, 1 + roll % (1 + days / 5)))
    }
}

// --- the harvest's other stages and the sounds (slice 8) ---------------------

/// The item a blood click needs in hand (`Items.GLASS_BOTTLE`,
/// `DragonBaseEntity.java:1297`).
pub const GLASS_BOTTLE: &str = "minecraft:glass_bottle";

/// The fire dragon's harvest items (`FireDragonEntity.java:415-430`).
pub const DRAGON_BLOOD: &str = "iceandfire:fire_dragon_blood";
pub const DRAGON_HEART: &str = "iceandfire:fire_dragon_heart";
pub const DRAGON_SKULL: &str = "iceandfire:dragon_skull_fire";

/// The ice dragon's harvest items (`IceDragonEntity.java:540-563`).
pub const ICE_DRAGON_BLOOD: &str = "iceandfire:ice_dragon_blood";
pub const ICE_DRAGON_HEART: &str = "iceandfire:ice_dragon_heart";
pub const ICE_DRAGON_SKULL: &str = "iceandfire:dragon_skull_ice";

/// The sounds the egg plays when it hatches (`DragonEggEntity.java:151,223`).
pub const EGG_HATCH_SOUND: &str = "iceandfire:egg_hatch";
pub const FIRE_EXTINGUISH_SOUND: &str = "minecraft:entity.generic.extinguish_fire";

/// What a harvest click's hand holds: the jar reads the bottle, an empty hand
/// and any other item differently (`DragonBaseEntity.java:1297-1317`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Empty,
    Bottle,
    Other,
}

/// What one click on a dragon corpse does (`DragonBaseEntity.java:1291-1317`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harvest {
    /// A bottle before half the stages: one blood item, one stage.
    Blood,
    /// The halfway empty-hand click: the heart, and a mature female's egg.
    Heart { egg: bool },
    /// The last empty-hand click: the skull, and the body is discarded.
    Skull,
    /// Any other empty-hand click: one roll of the carried table.
    Loot,
    /// Nothing this click: another item in hand, or every stage is used up.
    Nothing,
}

/// One click on a corpse at `stage` of `max` stages (`DragonBaseEntity.java:1291-1317`):
/// the bottle fills blood before half the stages; an empty hand gives the skull at
/// the last stage, the heart at the halfway one (and the egg for a mature female,
/// `getDragonStage() > 3`), else a loot roll. `male` and `dragon_stage` decide the egg.
#[must_use]
pub fn harvest_action(held: Held, stage: i32, max: i32, male: bool, dragon_stage: i32) -> Harvest {
    if stage < 0 || stage >= max {
        return Harvest::Nothing;
    }
    match held {
        Held::Bottle if stage < max / 2 => Harvest::Blood,
        Held::Bottle | Held::Other => Harvest::Nothing,
        Held::Empty if stage >= max - 1 => Harvest::Skull,
        Held::Empty if stage == max / 2 - 1 => Harvest::Heart {
            egg: !male && dragon_stage > 3,
        },
        Held::Empty => Harvest::Loot,
    }
}

/// The sound one random harvest drop plays (`DragonBaseEntity.getRandomDrop:1338-1345`):
/// a dragonbone drop rattles like a skeleton, anything else rustles like armour.
#[must_use]
pub fn harvest_sound(drop: &str) -> &'static str {
    if drop == "iceandfire:dragonbone" {
        "minecraft:entity.skeleton.ambient"
    } else {
        "minecraft:item.armor.equip_leather"
    }
}

// --- the skull trophy and its stage component (slice 14) -------------------

/// The skull trophy entity type (`IafEntities.DRAGON_SKULL`).
pub const SKULL_ENTITY: &str = "iceandfire:dragon_skull";

/// The ice skull's trophy entity type. Upstream has one `DragonSkullEntity`
/// with a synced `DRAGON_TYPE`; the pin has no synced entity data a renderer
/// could read, so each skull kind gets its own trophy type (and renderer).
pub const ICE_SKULL_ENTITY: &str = "iceandfire:dragon_skull_ice";

/// The component that carries a skull's stage and age
/// (`DragonSkullComponent`), on the item and read back from the trophy.
pub const SKULL_COMPONENT: &str = "iceandfire:dragon_skull";

/// The stage a freshly made skull carries
/// (`DragonSkullItem`'s constructor: `new DragonSkullComponent(4, 75)`).
pub const SKULL_DEFAULT_STAGE: i32 = 4;

/// The age in days a freshly made skull carries; see [`SKULL_DEFAULT_STAGE`].
pub const SKULL_DEFAULT_AGE: i32 = 75;

/// Where a skull's head centre is drawn, in blocks from the entity's feet
/// (the trophy stands on its block; the jar draws the head at the origin).
pub const SKULL_HEAD_ANCHOR: [f32; 3] = [0.0, 0.35, 0.25];

/// A skull's stage and age: `DragonSkullComponent`'s two ints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkullData {
    /// The dragon stage at the harvest (`getDragonStage`), 1..=5.
    pub stage: i32,
    /// The dragon's age in days at the harvest (`getAgeInDays`).
    pub dragon_age: i32,
}

/// The component a harvest's skull carries (`DragonBaseEntity.java:1305`:
/// `new DragonSkullComponent(this.getDragonStage(), this.getAgeInDays())`).
#[must_use]
pub fn skull_from_harvest(days: i32) -> SkullData {
    SkullData {
        stage: dragon_stage(days),
        dragon_age: days,
    }
}

/// The trophy entity a skull item places (`DragonSkullItem.useOn` summons one
/// `DragonSkullEntity` of the item's dragon type).
#[must_use]
pub fn skull_entity(item: &str) -> Option<&'static str> {
    match item {
        DRAGON_SKULL => Some(SKULL_ENTITY),
        ICE_DRAGON_SKULL => Some(ICE_SKULL_ENTITY),
        _ => None,
    }
}

/// The item a trophy turns back into (`DragonSkullEntity.turnIntoItem`).
#[must_use]
pub fn skull_item(entity: &str) -> Option<&'static str> {
    match entity {
        SKULL_ENTITY => Some(DRAGON_SKULL),
        ICE_SKULL_ENTITY => Some(ICE_DRAGON_SKULL),
        _ => None,
    }
}

/// The cell a placed skull occupies: the clicked block one step along `face`
/// (`DragonSkullItem.useOn`: `context.getClickedPos().relative(face, 1)`).
#[must_use]
pub fn skull_place_pos(clicked: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    [
        clicked[0] + face[0],
        clicked[1] + face[1],
        clicked[2] + face[2],
    ]
}

/// The yaw a placed skull faces (`DragonSkullItem.useOn`): the player's own
/// yaw when the clicked face is up or down, else the face's direction
/// (`Direction.toYRot()`) turned half around, `+ 180`.
#[must_use]
pub fn skull_yaw(face: [i32; 3], player_yaw: f32) -> f32 {
    let base = match face {
        [0, 0, 1] => 0.0,
        [-1, 0, 0] => 90.0,
        [0, 0, -1] => 180.0,
        [1, 0, 0] => 270.0,
        _ => return player_yaw,
    };
    base + 180.0
}

/// The jar's `getRenderSize` for a placed skull
/// (`DragonSkullEntityRenderer.getRenderSize`): the stage's `DragonSize`
/// span walked `/25` per day past the stage's first 25 days.
#[must_use]
pub fn skull_render_size(stage: i32, days: i32) -> f32 {
    span_size(stage, days)
}

/// Whether a dragon-model part belongs to the head, which is all a skull
/// draws (`DragonSkullEntityRenderer` draws `model.getCube("Head")` and the
/// head's children).
#[must_use]
pub fn is_head_part(name: &str) -> bool {
    matches!(name, "Head" | "HeadFront" | "Jaw")
        || name.starts_with("Teeth")
        || name.starts_with("Horn")
}

/// The skull's pose at `yaw` (degrees), the jar's `render_size` and the head's
/// own centre `head` (model texels): the dragon pose's turn and flip, scaled
/// so the head's centre lands on [`SKULL_HEAD_ANCHOR`].
#[must_use]
pub fn skull_pose(yaw: f32, render_size: f32, head: [f32; 3]) -> [PoseOp; 5] {
    let scale = render_size / 16.0;
    [
        PoseOp::Turn(-yaw),
        PoseOp::Scale([1.0, -1.0, -1.0]),
        PoseOp::Move([
            SKULL_HEAD_ANCHOR[0] - head[0] * scale,
            -SKULL_HEAD_ANCHOR[1] - head[1] * scale,
            -SKULL_HEAD_ANCHOR[2] - head[2] * scale,
        ]),
        PoseOp::Scale([render_size; 3]),
        PoseOp::Scale([1.0 / 16.0; 3]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    /// The same, at f32's own rounding.
    fn close_f32(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    #[test]
    fn flame_blocks_incubate_and_others_do_not() {
        for block in [
            "minecraft:fire",
            "minecraft:soul_fire",
            "minecraft:lava",
            "minecraft:magma_block",
            "minecraft:campfire",
            "minecraft:soul_campfire",
        ] {
            assert!(is_flame(block), "{block} is an open flame");
        }
        for block in [
            "minecraft:stone",
            "minecraft:water",
            "minecraft:air",
            "minecraft:dirt",
        ] {
            assert!(!is_flame(block), "{block} is not a flame");
        }
    }

    #[test]
    fn an_egg_outside_flame_keeps_its_age_and_waits() {
        let step = egg_step(5, false);
        assert_eq!(
            step,
            EggStep {
                age: 5,
                hatch: false,
                again: true
            }
        );
    }

    #[test]
    fn an_egg_in_flame_ages_one_step() {
        let step = egg_step(0, true);
        assert_eq!(
            step,
            EggStep {
                age: 1,
                hatch: false,
                again: true
            }
        );
    }

    #[test]
    fn the_last_step_hatches_and_stops_the_chain() {
        let step = egg_step(EGG_LAST_AGE, true);
        assert_eq!(
            step,
            EggStep {
                age: EGG_LAST_AGE,
                hatch: true,
                again: false
            }
        );
    }

    #[test]
    fn a_full_incubation_is_the_jars_7200_ticks() {
        let mut age = 0;
        let mut ticks = 0;
        loop {
            let step = egg_step(age, true);
            ticks += EGG_STEP_TICKS;
            age = step.age;
            if step.hatch {
                break;
            }
            assert!(step.again, "an egg that has not hatched keeps ticking");
        }
        assert_eq!(
            ticks, EGG_BORN_TICKS,
            "100-tick steps of 72 ages are 7200 ticks"
        );
        assert_eq!(usize::from(EGG_LAST_AGE) + 1, 72);
    }

    #[test]
    fn a_tamed_dragon_hovers_upward() {
        let motion = dragon_step([0.5, 64.0, 0.5], [0.5, 64.0, 0.5], None, true, 320.0);
        assert_eq!(motion.flight, Flight::Hover);
        assert!(
            close(motion.to, [0.5, 64.0 + HOVER_RISE, 0.5]),
            "{:?}",
            motion.to
        );
    }

    #[test]
    fn a_dragon_never_rises_through_the_ceiling() {
        let motion = dragon_step([0.5, 255.99, 0.5], [0.5, 255.99, 0.5], None, true, 320.0);
        assert!(motion.to[1] <= DRAGON_FLIGHT_CEILING, "{:?}", motion.to);
        let at_ceiling = dragon_step(
            [0.5, DRAGON_FLIGHT_CEILING, 0.5],
            [0.5, 0.0, 0.5],
            None,
            true,
            320.0,
        );
        assert!(
            close(at_ceiling.to, [0.5, DRAGON_FLIGHT_CEILING, 0.5]),
            "{:?}",
            at_ceiling.to
        );
    }

    #[test]
    fn a_wild_dragon_flying_at_a_player_closes_by_one_tick_of_flight() {
        let pos = [0.0, 70.0, 0.0];
        let target = [20.0, 70.0, 0.0];
        let motion = dragon_step(pos, pos, Some(target), false, 320.0);
        assert_eq!(motion.flight, Flight::Pursue);
        assert!(
            close(motion.to, [FLIGHT_SPEED, 70.0, 0.0]),
            "{:?}",
            motion.to
        );
        assert!(distance(motion.to, target) < distance(pos, target));
    }

    #[test]
    fn a_pursuing_dragon_climbs_toward_a_target_above_it() {
        let motion = dragon_step(
            [0.0, 70.0, 0.0],
            [0.0, 70.0, 0.0],
            Some([0.0, 80.0, 0.0]),
            false,
            320.0,
        );
        assert!(motion.to[1] > 70.0, "{:?}", motion.to);
    }

    #[test]
    fn a_dragon_inside_tackle_reach_holds_still() {
        let pos = [0.0, 70.0, 0.0];
        let target = [1.0, 70.0, 0.0];
        let motion = dragon_step(pos, pos, Some(target), false, 320.0);
        assert_eq!(motion.flight, Flight::Hold);
        assert!(close(motion.to, pos), "{:?}", motion.to);
    }

    #[test]
    fn a_tamed_dragon_ignores_a_player_it_could_hunt() {
        let pos = [0.0, 70.0, 0.0];
        let motion = dragon_step(pos, pos, Some([1.0, 70.0, 0.0]), true, 320.0);
        assert_ne!(motion.flight, Flight::Hold);
        assert_ne!(motion.flight, Flight::Pursue);
    }

    #[test]
    fn a_tamed_dragon_beyond_its_leash_flies_home() {
        let home = [0.0, 64.0, 0.0];
        let pos = [DRAGON_HOME_LEASH + 10.0, 80.0, 0.0];
        let motion = dragon_step(pos, home, None, true, 320.0);
        assert_eq!(motion.flight, Flight::Return);
        assert!(horizontal(motion.to, home) < horizontal(pos, home));
    }

    #[test]
    fn the_nearest_player_inside_the_search_range_is_the_target() {
        let pos = [0.0, 64.0, 0.0];
        let players = [[10.0, 64.0, 0.0], [3.0, 64.0, 0.0]];
        assert_eq!(choose_target(pos, &players), Some(1));
    }

    #[test]
    fn a_player_beyond_the_search_range_is_not_a_target() {
        let pos = [0.0, 64.0, 0.0];
        let players = [[DRAGON_TARGET_RANGE + 1.0, 64.0, 0.0]];
        assert_eq!(choose_target(pos, &players), None);
    }

    #[test]
    fn an_owner_uuid_is_the_hyphenated_form() {
        assert_eq!(format_uuid(1), "00000000-0000-0000-0000-000000000001");
        assert_eq!(
            format_uuid(0x1234_5678_9abc_def0_1122_3344_5566_7788),
            "12345678-9abc-def0-1122-334455667788"
        );
    }

    // --- the bite (slice 2) -------------------------------------------------------

    #[test]
    fn a_bite_animation_is_the_jars_35_ticks() {
        assert!(
            !bite_tick(34).over,
            "34 ticks is still inside the animation"
        );
        assert!(bite_tick(35).over, "35 ticks ends it (FireDragonEntity:52)");
    }

    #[test]
    fn a_bite_lands_only_inside_its_window() {
        assert!(!bite_tick(15).hit, "tick 15 is before the window");
        assert!(bite_tick(16).hit, "tick 16 is the window's first tick");
        assert!(bite_tick(24).hit, "tick 24 is the window's last tick");
        assert!(!bite_tick(25).hit, "tick 25 is past the window");
    }

    #[test]
    fn a_bite_lands_once_however_the_window_is_walked() {
        let mut bite = Bite::start();
        let mut hits = Vec::new();
        let mut over_at = None;
        for tick in 1..=BITE_ANIM_TICKS {
            let step = bite.step();
            if step.hit {
                hits.push(tick);
            }
            if step.over {
                over_at = Some(tick);
            }
        }
        assert_eq!(
            hits,
            vec![BITE_HIT_FROM],
            "one landed bite, on the window's first tick (the engine's hurt cooldown absorbs the rest)"
        );
        assert_eq!(
            over_at,
            Some(BITE_ANIM_TICKS),
            "the animation ends on its 35th tick"
        );
    }

    #[test]
    fn a_dragon_lands_one_bite_per_animation_and_starts_the_next() {
        let mut bite = Bite::start();
        let mut hits = 0;
        for _ in 1..=(2 * BITE_ANIM_TICKS) {
            let step = bite.step();
            if step.hit {
                hits += 1;
            }
            if step.over {
                bite = Bite::start();
            }
        }
        assert_eq!(hits, 2, "one landed bite per 35-tick animation");
    }

    #[test]
    fn the_aggro_box_at_age_zero_is_the_jars_two_point_eight_three_blocks() {
        let inflate = aggro_inflate(AGE0_RENDER_SIZE);
        assert!(
            (inflate - 2.83).abs() < 1e-9,
            "2.5 + renderSize 1.0 * 0.33 = 2.83, got {inflate}"
        );
    }

    #[test]
    fn a_target_just_inside_the_aggro_box_is_bitten_and_one_outside_is_not() {
        let dragon = [[0.0, 0.0, 0.0], [0.6, 1.95, 0.6]];
        // A 0.6-wide player box whose near face is 2.7 blocks away along x.
        let near = [[3.3, 0.0, 0.0], [3.9, 1.8, 0.6]];
        assert!(
            intersects(grown(dragon, aggro_inflate(AGE0_RENDER_SIZE)), near),
            "a 2.7-block gap is inside the 2.83-block aggro box"
        );
        let far = [[3.5, 0.0, 0.0], [4.1, 1.8, 0.6]];
        assert!(
            !intersects(grown(dragon, aggro_inflate(AGE0_RENDER_SIZE)), far),
            "a 2.9-block gap is outside it"
        );
    }

    #[test]
    fn a_bite_reaches_the_jars_two_and_a_half_blocks() {
        let reach = bite_reach(AGE0_RENDER_SIZE);
        assert!(
            (reach - 2.5148).abs() < 1e-9,
            "renderSize 1.0 * 0.2574 * 2 + 2 = 2.5148, got {reach}"
        );
        assert!(
            within_reach(2.5, AGE0_RENDER_SIZE),
            "2.5 blocks is inside the reach"
        );
        assert!(
            !within_reach(2.6, AGE0_RENDER_SIZE),
            "2.6 blocks is outside it"
        );
    }

    #[test]
    fn at_age_zero_a_bite_takes_the_jars_attack_damage() {
        assert!(
            (AGE0_ATTACK_DAMAGE - 1.0).abs() < f32::EPSILON,
            "FireDragonEntity's ATTACK_DAMAGE attribute is 1 at age 0"
        );
    }

    #[test]
    fn the_model_frame_stands_the_dragon_on_its_feet() {
        // The model's origin is 24 texels above its feet (y down), as vanilla's
        // model frame is; the full pose must bring that point back to the ground.
        let feet = apply_pose(&dragon_pose(0.0, 1.0), [0.0, 24.0, 0.0]);
        assert!(
            feet[1].abs() < 1e-3,
            "feet at {feet:?}, expected the ground"
        );
    }

    #[test]
    fn the_model_turns_with_the_entity() {
        let front = |yaw| apply_pose(&dragon_pose(yaw, 1.0), [0.0, 0.0, -16.0]);
        let south = front(0.0);
        assert!(
            south[2] > 0.3 && south[0].abs() < 1e-6,
            "at yaw 0 (south) the snout points +z: {south:?}"
        );
        let west = front(90.0);
        assert!(
            west[0] < -0.3 && west[2].abs() < 1e-6,
            "at yaw 90 (west) the snout points -x: {west:?}"
        );
    }

    #[test]
    fn the_age_zero_dragon_is_a_third_of_its_model_tall() {
        // 16 texels above the feet is one block at full size; the age-0 render
        // size is 1.0 and the renderer scales it by 1/3 (shadowRadius).
        let top = apply_pose(&dragon_pose(0.0, AGE0_RENDER_SIZE as f32), [0.0, 8.0, 0.0]);
        assert!(
            (top[1] - 1.0 / 3.0).abs() < 1e-3,
            "16 texels at age 0 is {} blocks, expected 1/3: {top:?}",
            top[1]
        );
    }

    #[test]
    fn a_box_face_uv_is_the_models_net_normalised() {
        // A 4x4x4 box at (6,54): u1=10, u2=14, u3=18, u4=18, u5=22, v1=58, v2=62,
        // normalised over the 512x256 texture: x/32, y/16.
        let f = face_uvs([6, 54], [4.0, 4.0, 4.0], false);
        let n = |x: f32, y: f32| [x / 32.0, y / 16.0];
        assert_eq!(
            f[0],
            [
                n(10.0, 54.0)[0],
                n(10.0, 54.0)[1],
                n(14.0, 58.0)[0],
                n(14.0, 58.0)[1]
            ],
            "down"
        );
        assert_eq!(
            f[1],
            [
                n(14.0, 54.0)[0],
                n(14.0, 54.0)[1],
                n(18.0, 58.0)[0],
                n(18.0, 58.0)[1]
            ],
            "up"
        );
        assert_eq!(
            f[2],
            [
                n(10.0, 58.0)[0],
                n(10.0, 58.0)[1],
                n(14.0, 62.0)[0],
                n(14.0, 62.0)[1]
            ],
            "north"
        );
        assert_eq!(
            f[3],
            [
                n(18.0, 58.0)[0],
                n(18.0, 58.0)[1],
                n(22.0, 62.0)[0],
                n(22.0, 62.0)[1]
            ],
            "south"
        );
        assert_eq!(
            f[4],
            [
                n(6.0, 58.0)[0],
                n(6.0, 58.0)[1],
                n(10.0, 62.0)[0],
                n(10.0, 62.0)[1]
            ],
            "west"
        );
        assert_eq!(
            f[5],
            [
                n(14.0, 58.0)[0],
                n(14.0, 58.0)[1],
                n(18.0, 62.0)[0],
                n(18.0, 62.0)[1]
            ],
            "east"
        );
        let mirrored = face_uvs([6, 54], [4.0, 4.0, 4.0], true);
        assert_eq!(
            mirrored[0],
            [
                n(14.0, 54.0)[0],
                n(14.0, 54.0)[1],
                n(10.0, 58.0)[0],
                n(10.0, 58.0)[1]
            ],
            "a mirrored box swaps each face's u"
        );
    }

    // --- growth (slice 4) --------------------------------------------------------

    #[test]
    fn a_day_is_24000_ticks_and_the_age_clamps_at_128_days() {
        assert_eq!(age_days(0), 0);
        assert_eq!(age_days(23_999), 0);
        assert_eq!(age_days(24_000), 1);
        assert_eq!(age_days(1_200_000), 50, "50 days");
        assert_eq!(age_days(MAX_AGE_DAYS * AGE_TICKS_PER_DAY), MAX_AGE_DAYS);
        assert_eq!(
            age_days(i32::MAX),
            MAX_AGE_DAYS,
            "a clamped age never passes 128 days"
        );
    }

    #[test]
    fn the_stage_rises_every_25_days() {
        assert_eq!(dragon_stage(0), 1);
        assert_eq!(dragon_stage(24), 1);
        assert_eq!(dragon_stage(25), 2);
        assert_eq!(dragon_stage(49), 2);
        assert_eq!(dragon_stage(50), 3);
        assert_eq!(dragon_stage(75), 4);
        assert_eq!(dragon_stage(99), 4);
        assert_eq!(dragon_stage(100), 5);
        assert_eq!(dragon_stage(128), 5);
    }

    #[test]
    fn the_render_size_walks_each_stage_span() {
        assert!((render_size(0) - 1.0).abs() < 1e-6);
        assert!((render_size(1) - 1.08).abs() < 1e-6, "stage 1: 1 + 2/25");
        assert!((render_size(24) - 2.92).abs() < 1e-6);
        assert!((render_size(25) - 3.0).abs() < 1e-6, "stage 2 starts at 3");
        assert!((render_size(50) - 7.0).abs() < 1e-6);
        assert!((render_size(75) - 12.5).abs() < 1e-6);
        assert!((render_size(100) - 20.0).abs() < 1e-6);
        assert!((render_size(125) - 30.0).abs() < 1e-6);
        assert!(
            (render_size(128) - 30.0).abs() < 1e-6,
            "past 125 the stage span is full"
        );
    }

    #[test]
    fn a_newborn_dragon_carries_the_jars_age_zero_attributes() {
        let a = refresh(0);
        assert_eq!(a.max_health, 20.0);
        assert_eq!(a.attack_damage, 1.0);
        assert!((a.movement_speed - 0.15).abs() < 1e-9);
        assert!(
            (a.armor - 2.0).abs() < 1e-9,
            "armor base 1 + the no-armor modifier 1"
        );
        assert_eq!(a.follow_range, 128.0);
    }

    #[test]
    fn the_attributes_interpolate_over_125_days() {
        let ten = refresh(10);
        assert_eq!(ten.max_health, 58.0, "round(20 + 3.84 * 10)");
        assert_eq!(ten.attack_damage, 2.0, "round(1 + 0.136 * 10)");
        let fifty = refresh(50);
        assert_eq!(fifty.max_health, 212.0);
        assert_eq!(fifty.attack_damage, 8.0);
        assert!((fifty.movement_speed - 0.25).abs() < 1e-9);
        let full = refresh(MAX_GROWTH_DAYS);
        assert_eq!(full.max_health, 500.0);
        assert_eq!(full.attack_damage, 18.0);
        assert!((full.movement_speed - 0.4).abs() < 1e-9);
        assert!((full.armor - 21.0).abs() < 1e-9);
    }

    #[test]
    fn the_armor_base_reads_the_raw_age_past_125_days() {
        // refreshDirtyAttributes sets the armor from getAgeInDays(), not the clamped `age`.
        let old = refresh(128);
        assert_eq!(old.max_health, 500.0, "health is clamped to 125 days");
        assert!((old.armor - (1.0 + 0.152 * 128.0 + 1.0)).abs() < 1e-9);
    }

    #[test]
    fn a_bite_uses_the_truncated_attack_damage() {
        assert_eq!(bite_damage(1.0), 1.0);
        assert_eq!(bite_damage(8.0), 8.0);
        assert_eq!(bite_damage(8.9), 8.0, "the jar casts to int");
        assert_eq!(bite_damage(0.5), 0.0);
    }

    #[test]
    fn the_age_crosses_a_day_exactly_on_the_24000th_tick() {
        let mut age = Age::seed(23_995);
        let mut steps = Vec::new();
        for _ in 0..6 {
            steps.push(age.advance());
        }
        assert_eq!(steps[4].ticks, 24_000);
        assert!(steps[4].day, "the 24000th tick is the day boundary");
        assert!(!steps[3].day);
        assert!(!steps[5].day, "the next tick is not a boundary");
        assert_eq!(age.ticks(), 24_001);
    }

    #[test]
    fn an_age_seeded_on_a_boundary_does_not_refresh_again_until_the_next() {
        let mut age = Age::seed(24_000);
        let step = age.advance();
        assert!(!step.day, "upstream increments first, then tests % 24000");
        assert_eq!(step.ticks, 24_001);
    }

    // --- the breath weapon (slice 5) ---------------------------------------------

    #[test]
    fn a_breath_lasts_two_ticks_per_day_of_age() {
        assert_eq!(breath_cap(0), 0.0, "a newborn's breath is capped at zero");
        assert_eq!(breath_cap(1), 2.0);
        assert_eq!(breath_cap(50), 100.0, "50 days * maxBreathTimeMul 2");
        assert_eq!(breath_cap(128), 256.0);
    }

    #[test]
    fn a_breathing_dragon_fills_its_progress_in_forty_ticks() {
        let mut breath = Breath::new();
        let mut tick = BreathTick {
            progress: 0.0,
            stopped: false,
        };
        for _ in 0..40 {
            tick = breath.step(breath_cap(50), true);
        }
        assert_eq!(tick.progress, BREATH_FULL_PROGRESS);
        assert_eq!(breath.ticks(), 40);
        assert!(!tick.stopped);
        tick = breath.step(breath_cap(50), true);
        assert_eq!(tick.progress, BREATH_FULL_PROGRESS, "it stays full");
    }

    #[test]
    fn a_newborn_breath_never_fills() {
        let mut breath = Breath::new();
        let cap = breath_cap(0);
        let mut most = 0.0_f64;
        for _ in 0..100 {
            most = most.max(breath.step(cap, true).progress);
        }
        assert_eq!(most, 1.0, "one tick of progress, then the cap resets it");
        assert!(most < BREATH_FULL_PROGRESS, "a newborn never reaches 40");
    }

    #[test]
    fn the_cap_resets_the_breath() {
        let mut breath = Breath::new();
        let cap = breath_cap(1); // 2 ticks
        assert!(!breath.step(cap, true).stopped);
        assert!(!breath.step(cap, true).stopped);
        assert!(
            !breath.step(cap, true).stopped,
            "the counter passes the cap first"
        );
        let past = breath.step(cap, true);
        assert!(past.stopped, "the tick after the cap resets");
        assert_eq!(past.progress, 0.0);
        assert_eq!(breath.ticks(), 0);
    }

    #[test]
    fn an_idle_breath_drops_its_progress_but_keeps_its_count() {
        let mut breath = Breath::new();
        breath.step(breath_cap(50), true);
        breath.step(breath_cap(50), true);
        let idle = breath.step(breath_cap(50), false);
        assert_eq!(idle.progress, 0.0, "not breathing resets burnProgress");
        assert_eq!(breath.ticks(), 2, "fireBreathTicks is kept");
    }

    #[test]
    fn the_breath_length_is_two_and_a_half_distances() {
        let d = breath_distance([0.0, 0.0, 0.0], [3.0, 4.0, 0.0]);
        assert!((d - 12.5).abs() < 1e-9, "2.5 * 5 = 12.5, got {d}");
    }

    #[test]
    fn a_breath_samples_from_the_head_toward_its_target() {
        let head = [1.0, 2.0, 3.0];
        let target = [11.0, 2.0, 3.0];
        assert!(breath_samples(head, target, 0.0).is_empty());
        let samples = breath_samples(head, target, BREATH_FULL_PROGRESS);
        // distance 25, conquered 25, increment 1: 25 samples, the head first.
        assert_eq!(samples.len(), 25);
        assert_eq!(samples[0], head);
        let last = samples[samples.len() - 1];
        assert!(
            (last[0] - 10.6).abs() < 1e-9,
            "the last sample is 24/25 on: {last:?}"
        );
        assert!((last[1] - 2.0).abs() < 1e-9 && (last[2] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_long_breath_steps_by_the_hundredth() {
        let samples = breath_samples([0.0, 0.0, 0.0], [4000.0, 0.0, 0.0], BREATH_FULL_PROGRESS);
        // distance 10000, conquered 10000, increment 100: 100 samples.
        assert_eq!(samples.len(), 100);
        assert!((samples[1][0] - 40.0).abs() < 1e-9, "{:?}", samples[1]);
    }

    #[test]
    fn a_small_dragons_breath_area_is_its_three_cube() {
        let area = breath_area(3, [10, 64, -5]);
        assert_eq!(area.min, [9, 63, -6]);
        assert_eq!(area.max, [11, 65, -4]);
        assert_eq!(area.falloff, None);
        assert!((area.damage_radius - BREATH_BASE_RADIUS).abs() < 1e-9);
    }

    #[test]
    fn a_large_dragons_breath_area_falls_off_with_distance() {
        let stage4 = breath_area(4, [0, 0, 0]);
        assert_eq!(stage4.min, [-2, -2, -2]);
        assert_eq!(stage4.max, [2, 2, 2]);
        let f = 6.0_f32 * 0.333 + 0.5;
        assert!((stage4.falloff.unwrap() - f64::from(f * f)).abs() < 1e-6);
        assert!((stage4.damage_radius - f64::from(2.5 + f * 1.2)).abs() < 1e-6);
        assert_eq!(breath_area(5, [0, 0, 0]).max, [3, 3, 3]);
    }

    #[test]
    fn a_small_area_attacks_on_a_coin_flip_and_a_large_one_by_distance() {
        assert!(breath_attacks(None, 999.0, true, 0.99));
        assert!(!breath_attacks(None, 0.0, false, 0.0));
        let ff = 4.0;
        assert!(
            breath_attacks(Some(ff), 1.0, false, 0.9),
            "inside the sphere, roll above dist/ff"
        );
        assert!(
            !breath_attacks(Some(ff), 1.0, true, 0.2),
            "inside but roll below"
        );
        assert!(
            !breath_attacks(Some(ff), 9.0, true, 0.99),
            "outside the sphere"
        );
    }

    #[test]
    fn fire_burns_only_the_plants_the_jar_turns_to_air() {
        for plants in [
            FirePlants {
                leaves: true,
                ..Default::default()
            },
            FirePlants {
                flowers: true,
                ..Default::default()
            },
            FirePlants {
                crops: true,
                ..Default::default()
            },
            FirePlants {
                snow: true,
                ..Default::default()
            },
        ] {
            assert_eq!(fire_transform(plants), FireTransform::Burn, "{plants:?}");
        }
        assert_eq!(fire_transform(FirePlants::default()), FireTransform::Keep);
    }

    #[test]
    fn fire_is_placed_above_only_a_solid_occluding_block_with_room_above() {
        assert!(fire_above(true, true, true));
        assert!(
            !fire_above(false, true, true),
            "air leaves no solid to sit on"
        );
        assert!(!fire_above(true, false, true), "no room above");
        assert!(!fire_above(true, true, false), "a non-occluding block");
    }

    #[test]
    fn a_breath_breaks_blocks_only_under_mob_griefing() {
        assert!(can_breath_break(true, 1.5), "stone under mob griefing");
        assert!(!can_breath_break(false, 1.5), "mobGriefing off");
        assert!(
            !can_breath_break(true, DRAGON_BLOCK_RESISTANCE_MAX),
            "bedrock-like resistance"
        );
    }

    // --- the breath's entity damage and ignition (slice 6) ----------------------

    #[test]
    fn a_fire_breath_damages_its_stage_times_two() {
        assert_eq!(breath_damage(0), 0.0, "a stage-0 dragon has no bite yet");
        assert_eq!(breath_damage(2), 4.0);
        assert_eq!(breath_damage(3), 6.0, "50 days is stage 3");
        assert_eq!(breath_damage(5), 10.0);
    }

    #[test]
    fn a_fire_breath_burns_five_seconds_more_per_stage() {
        assert_eq!(breath_status_duration(2), 15);
        assert_eq!(breath_status_duration(3), 20, "5 + 3*5");
        assert_eq!(breath_status_duration(5), 30);
        assert_eq!(breath_fire_ticks(3), 400, "20 seconds * 20 ticks");
    }

    #[test]
    fn the_breath_damage_box_is_the_radius_around_the_cell() {
        let (min, max) = breath_damage_box([10, 64, -5], 3.5);
        assert_eq!(min, [6.5, 60.5, -8.5]);
        assert_eq!(max, [13.5, 67.5, -1.5]);
        let (min, max) = breath_damage_box([0, 0, 0], 2.5);
        assert_eq!(min, [-2.5, -2.5, -2.5]);
        assert_eq!(max, [2.5, 2.5, 2.5]);
    }

    #[test]
    fn a_breath_spares_the_dragon_its_team_and_the_unseen() {
        assert!(breath_damages_target(false, false, true), "a seen stranger");
        assert!(
            !breath_damages_target(true, false, true),
            "the dragon itself"
        );
        assert!(!breath_damages_target(false, true, true), "its own team");
        assert!(!breath_damages_target(false, false, false), "behind a wall");
    }

    // --- the ice breath (slice 16) ---------------------------------------------

    /// A frost input of one block id, every family false.
    fn frost(block: &str) -> FrostInput<'_> {
        FrostInput {
            block,
            ..FrostInput::default()
        }
    }

    #[test]
    fn an_ice_breath_freezes_water_and_burns_the_same_plants() {
        assert_eq!(
            frost_transform(frost("minecraft:water")),
            FrostTransform::Freeze,
            "water becomes ice"
        );
        let leaves = FirePlants {
            leaves: true,
            ..FirePlants::default()
        };
        let oak_leaves = FrostInput {
            plants: leaves,
            ..frost("minecraft:oak_leaves")
        };
        assert_eq!(frost_transform(oak_leaves), FrostTransform::Burn);
        assert_eq!(
            frost_transform(frost("minecraft:bedrock")),
            FrostTransform::Keep,
            "an unlisted block keeps its state"
        );
    }

    #[test]
    fn an_ice_breath_turns_the_ground_into_its_frozen_family() {
        // The row the in-game leg builds, in the jar's order.
        let stone = FrostInput {
            base_stone_tag: true,
            ..frost("minecraft:stone")
        };
        assert_eq!(frost_transform(stone), FrostTransform::Frozen(FROZEN_STONE));
        let dirt = FrostInput {
            dirt_tag: true,
            ..frost("minecraft:dirt")
        };
        assert_eq!(frost_transform(dirt), FrostTransform::Frozen(FROZEN_DIRT));
        assert_eq!(
            frost_transform(frost("minecraft:grass_block")),
            FrostTransform::Frozen(FROZEN_GRASS)
        );
        assert_eq!(
            frost_transform(frost("minecraft:gravel")),
            FrostTransform::Frozen(FROZEN_GRAVEL)
        );
        let sand = FrostInput {
            sand_tag: true,
            ..frost("minecraft:red_sand")
        };
        assert_eq!(frost_transform(sand), FrostTransform::Frozen(FROZEN_GRAVEL));
        let log = FrostInput {
            logs_tag: true,
            ..frost("minecraft:oak_log")
        };
        assert_eq!(
            frost_transform(log),
            FrostTransform::Frozen(FROZEN_SPLINTERS)
        );
        let planks = FrostInput {
            planks_tag: true,
            ..frost("minecraft:oak_planks")
        };
        assert_eq!(
            frost_transform(planks),
            FrostTransform::Frozen(FROZEN_SPLINTERS)
        );
        let snow = FrostInput {
            snow_tag: true,
            ..frost("minecraft:powder_snow")
        };
        assert_eq!(frost_transform(snow), FrostTransform::Frozen(FROZEN_DIRT));
        assert_eq!(
            frost_transform(frost("minecraft:cobblestone")),
            FrostTransform::Frozen(FROZEN_COBBLESTONE)
        );
        assert_eq!(
            frost_transform(frost("minecraft:dirt_path")),
            FrostTransform::Frozen(FROZEN_DIRT_PATH)
        );
    }

    #[test]
    fn an_ice_breath_follows_the_jars_transform_order() {
        // `in.is(DIRT) && block == DIRT`: coarse dirt is in the tag but is not dirt.
        let coarse = FrostInput {
            dirt_tag: true,
            ..frost("minecraft:coarse_dirt")
        };
        assert_eq!(frost_transform(coarse), FrostTransform::Keep);
        // `hasBlockEntity()`: suspicious sand is sand but is not frozen gravel.
        let suspicious = FrostInput {
            sand_tag: true,
            has_block_entity: true,
            ..frost("minecraft:suspicious_sand")
        };
        assert_eq!(frost_transform(suspicious), FrostTransform::Keep);
        // The snow tag freezes before the snow-layer burn rule could see it.
        let snow = FrostInput {
            snow_tag: true,
            plants: FirePlants {
                snow: true,
                ..FirePlants::default()
            },
            ..frost("minecraft:snow")
        };
        assert_eq!(frost_transform(snow), FrostTransform::Frozen(FROZEN_DIRT));
        // The base-stone rule skips the frozen cobblestone itself.
        let frozen_cobble = FrostInput {
            base_stone_tag: true,
            ..frost(FROZEN_COBBLESTONE)
        };
        assert_eq!(frost_transform(frozen_cobble), FrostTransform::Keep);
    }

    #[test]
    fn an_ice_breath_places_its_spikes_on_one_roll_in_nine() {
        assert!(ice_spike_roll(0), "the first of nine rolls places");
        assert!(!ice_spike_roll(1));
        assert!(!ice_spike_roll(8));
        assert!(ice_spike_above(true, true, false, false, true));
        assert!(
            !ice_spike_above(false, true, false, false, true),
            "the roll"
        );
        assert!(
            !ice_spike_above(true, false, false, false, true),
            "the transformed block is not solid"
        );
        assert!(
            !ice_spike_above(true, true, true, false, true),
            "the cell above has a fluid"
        );
        assert!(
            !ice_spike_above(true, true, false, true, true),
            "the cell above occludes"
        );
        assert!(
            !ice_spike_above(true, true, false, false, false),
            "the attacked block does not occlude"
        );
    }

    #[test]
    fn an_ice_breath_damages_its_stage_times_2_5() {
        assert_eq!(ice_breath_damage(0), 0.0);
        assert_eq!(ice_breath_damage(2), 5.0);
        assert_eq!(ice_breath_damage(3), 7.5, "50 days is stage 3");
        assert_eq!(ice_breath_damage(5), 12.5);
    }

    #[test]
    fn an_ice_breath_freezes_fifty_seconds_per_stage() {
        assert_eq!(ice_breath_status_duration(2), 100);
        assert_eq!(ice_breath_status_duration(3), 150);
        assert_eq!(ice_breath_status_duration(5), 250);
    }

    // --- the dragon's hunger and its corpse loot (slice 7) ---------------------

    #[test]
    fn hunger_falls_one_point_every_3000_ticks() {
        let mut hunger = Hunger::seed(100);
        for _ in 0..HUNGER_TICK_RATE - 1 {
            assert_eq!(hunger.advance(), None, "no loss before the 3000th tick");
        }
        assert_eq!(hunger.points(), 100);
        assert_eq!(hunger.advance(), Some(99), "the 3000th tick loses one");
        assert_eq!(hunger.points(), 99);
        assert_eq!(hunger.advance(), None);
    }

    #[test]
    fn hunger_seeds_clamped_and_never_goes_negative() {
        assert_eq!(Hunger::seed(150).points(), HUNGER_MAX);
        assert_eq!(Hunger::seed(-3).points(), 0);
        let mut empty = Hunger::seed(0);
        for _ in 0..HUNGER_TICK_RATE {
            assert_eq!(empty.advance(), None, "zero hunger cannot fall");
        }
        assert_eq!(empty.points(), 0);
    }

    #[test]
    fn a_corpse_lasts_a_fifth_of_its_age_in_stages_capped_at_25() {
        assert_eq!(death_stage_max(0), 0);
        assert_eq!(death_stage_max(4), 0);
        assert_eq!(death_stage_max(50), 10);
        assert_eq!(death_stage_max(124), 24);
        assert_eq!(death_stage_max(125), 25);
        assert_eq!(death_stage_max(200), 25);
    }

    #[test]
    fn a_corpse_rolls_the_skeleton_table_from_half_its_stages() {
        assert_eq!(
            dead_loot_table(DragonKind::Fire, false, 0, 50),
            "iceandfire:entities/dragon/fire_dragon_female"
        );
        assert_eq!(
            dead_loot_table(DragonKind::Fire, true, 0, 50),
            "iceandfire:entities/dragon/fire_dragon_male"
        );
        assert_eq!(
            dead_loot_table(DragonKind::Fire, false, 4, 50),
            "iceandfire:entities/dragon/fire_dragon_female",
            "one stage before half"
        );
        assert_eq!(
            dead_loot_table(DragonKind::Fire, false, 5, 50),
            "iceandfire:entities/dragon/fire_dragon_skeleton",
            "half of 10 stages"
        );
    }

    #[test]
    fn an_ice_corpse_rolls_its_own_tables() {
        assert_eq!(
            dead_loot_table(DragonKind::Ice, false, 0, 50),
            "iceandfire:entities/dragon/ice_dragon_female"
        );
        assert_eq!(
            dead_loot_table(DragonKind::Ice, true, 0, 50),
            "iceandfire:entities/dragon/ice_dragon_male"
        );
        assert_eq!(
            dead_loot_table(DragonKind::Ice, false, 5, 50),
            "iceandfire:entities/dragon/ice_dragon_skeleton",
            "half of 10 stages"
        );
    }

    #[test]
    fn the_dragon_loot_function_scales_counts_with_age() {
        // 50 days: scales base 50/25 = 2, bound 1 + 50/5 = 11.
        assert_eq!(
            dragon_loot("iceandfire:dragonscales_red", 50, 0),
            Some(("iceandfire:dragonscales_red", 2))
        );
        assert_eq!(
            dragon_loot("iceandfire:dragonscales_red", 50, 10),
            Some(("iceandfire:dragonscales_red", 12))
        );
        // flesh: 1 + roll % (1 + days/25) = 1 + roll % 3.
        assert_eq!(
            dragon_loot("iceandfire:fire_dragon_flesh", 50, 2),
            Some(("iceandfire:fire_dragon_flesh", 3))
        );
        // bone: the same shape as flesh.
        assert_eq!(
            dragon_loot("iceandfire:dragonbone", 50, 4),
            Some(("iceandfire:dragonbone", 2))
        );
        assert_eq!(dragon_loot("minecraft:stone", 50, 0), None);
    }

    #[test]
    fn an_egg_from_an_immature_dragon_becomes_scales() {
        assert_eq!(
            dragon_loot("iceandfire:dragonegg_red", 50, 0),
            Some(("iceandfire:dragonscales_red", 1)),
            "50 days is stage 3, not mature"
        );
        assert_eq!(
            dragon_loot("iceandfire:dragonegg_red", 74, 0),
            Some(("iceandfire:dragonscales_red", 1))
        );
        assert_eq!(
            dragon_loot("iceandfire:dragonegg_red", 75, 0),
            Some(("iceandfire:dragonegg_red", 1)),
            "75 days is stage 4: the egg drops"
        );
    }

    #[test]
    fn the_ice_loot_function_scales_its_own_items() {
        // The blue scales: 50/25 = 2, bound 1 + 50/5 = 11.
        assert_eq!(
            dragon_loot("iceandfire:dragonscales_blue", 50, 0),
            Some(("iceandfire:dragonscales_blue", 2))
        );
        // The ice flesh: 1 + roll % (1 + days/25).
        assert_eq!(
            dragon_loot("iceandfire:ice_dragon_flesh", 50, 2),
            Some(("iceandfire:ice_dragon_flesh", 3))
        );
        assert_eq!(
            dragon_loot("iceandfire:dragonegg_blue", 50, 0),
            Some(("iceandfire:dragonscales_blue", 1)),
            "50 days is stage 3, not mature"
        );
        assert_eq!(
            dragon_loot("iceandfire:dragonegg_blue", 75, 0),
            Some(("iceandfire:dragonegg_blue", 1)),
            "75 days is stage 4: the egg drops"
        );
    }

    // --- the harvest's other stages and the sounds (slice 8) -------------------

    #[test]
    fn a_bottle_fills_the_blood_before_half_the_stages() {
        for stage in 0..5 {
            assert_eq!(
                harvest_action(Held::Bottle, stage, 10, true, 3),
                Harvest::Blood,
                "stage {stage} of 10"
            );
        }
        assert_eq!(
            harvest_action(Held::Bottle, 5, 10, true, 3),
            Harvest::Nothing,
            "half the stages: the bottle stops"
        );
    }

    #[test]
    fn the_halfway_empty_hand_click_gives_the_heart_and_a_mature_female_an_egg() {
        assert_eq!(
            harvest_action(Held::Empty, 4, 10, true, 5),
            Harvest::Heart { egg: false },
            "a male dragon never drops an egg"
        );
        assert_eq!(
            harvest_action(Held::Empty, 4, 10, false, 5),
            Harvest::Heart { egg: true },
            "a mature female (stage 5) drops one"
        );
        assert_eq!(
            harvest_action(Held::Empty, 4, 10, false, 3),
            Harvest::Heart { egg: false },
            "a 50-day female is stage 3: no egg"
        );
        assert_eq!(
            harvest_action(Held::Empty, 3, 10, false, 5),
            Harvest::Loot,
            "one stage before the heart is still a loot roll"
        );
    }

    #[test]
    fn the_last_empty_hand_click_gives_the_skull() {
        assert_eq!(
            harvest_action(Held::Empty, 9, 10, true, 5),
            Harvest::Skull,
            "the last stage of 10"
        );
        assert_eq!(
            harvest_action(Held::Empty, 8, 10, true, 5),
            Harvest::Loot,
            "one stage before the skull is still a loot roll"
        );
        assert_eq!(
            harvest_action(Held::Empty, 10, 10, true, 5),
            Harvest::Nothing,
            "every stage is used up"
        );
    }

    #[test]
    fn another_item_passes_the_corpse_by() {
        assert_eq!(
            harvest_action(Held::Other, 0, 10, true, 5),
            Harvest::Nothing
        );
        assert_eq!(
            harvest_action(Held::Other, 9, 10, true, 5),
            Harvest::Nothing,
            "even at the last stage"
        );
    }

    #[test]
    fn a_newborn_corpse_offers_no_stage() {
        assert_eq!(
            harvest_action(Held::Empty, 0, death_stage_max(0), true, 1),
            Harvest::Nothing
        );
    }

    #[test]
    fn a_dragonbone_drop_rattles_and_any_other_rustles() {
        assert_eq!(
            harvest_sound("iceandfire:dragonbone"),
            "minecraft:entity.skeleton.ambient"
        );
        assert_eq!(
            harvest_sound("iceandfire:dragonscales_red"),
            "minecraft:item.armor.equip_leather"
        );
    }

    #[test]
    fn each_dragon_kind_harvests_its_own_items() {
        assert_eq!(
            harvest_items(DragonKind::Fire),
            HarvestItems {
                blood: "iceandfire:fire_dragon_blood",
                heart: "iceandfire:fire_dragon_heart",
                skull: "iceandfire:dragon_skull_fire",
            }
        );
        assert_eq!(
            harvest_items(DragonKind::Ice),
            HarvestItems {
                blood: "iceandfire:ice_dragon_blood",
                heart: "iceandfire:ice_dragon_heart",
                skull: "iceandfire:dragon_skull_ice",
            }
        );
        assert_eq!(
            dragon_kind("iceandfire:fire_dragon"),
            Some(DragonKind::Fire)
        );
        assert_eq!(dragon_kind("iceandfire:ice_dragon"), Some(DragonKind::Ice));
        assert_eq!(dragon_kind("minecraft:wandering_trader"), None);
    }

    fn keys(flags: i32) -> RiderInput {
        RiderInput::from_flags(flags)
    }

    fn request() -> MountRequest {
        MountRequest {
            owned: true,
            empty_hand: true,
            sneaking: false,
            stage: 3,
            player_is_passenger: false,
            dragon_has_rider: false,
        }
    }

    #[test]
    fn the_rider_input_is_the_packets_bits() {
        assert_eq!(keys(0), RiderInput::default());
        assert!(keys(INPUT_FORWARD).forward);
        assert!(keys(INPUT_BACKWARD).backward);
        assert!(keys(INPUT_LEFT).left);
        assert!(keys(INPUT_RIGHT).right);
        assert!(keys(INPUT_JUMP).jump);
        assert!(keys(INPUT_SHIFT).sneak);
        assert!(keys(INPUT_SPRINT).sprint);
        let both = keys(INPUT_FORWARD | INPUT_JUMP | INPUT_SHIFT);
        assert!(both.forward && both.jump && both.sneak);
        assert!(!both.left && !both.backward);
    }

    #[test]
    fn the_rider_impulses_are_the_jars_zza_and_xxa() {
        assert_eq!(keys(INPUT_FORWARD).forward_impulse(), 1.0);
        assert_eq!(keys(INPUT_BACKWARD).forward_impulse(), -1.0);
        assert_eq!(keys(INPUT_LEFT).strafe_impulse(), 1.0);
        assert_eq!(keys(INPUT_RIGHT).strafe_impulse(), -1.0);
        assert_eq!(keys(INPUT_FORWARD | INPUT_BACKWARD).forward_impulse(), 0.0);
        assert_eq!(RiderInput::default().forward_impulse(), 0.0);
    }

    #[test]
    fn only_an_owned_grown_dragon_is_mounted_by_an_empty_hand() {
        assert!(can_mount(request()));
        let mut r = request();
        r.owned = false;
        assert!(!can_mount(r));
        r = request();
        r.empty_hand = false;
        assert!(!can_mount(r), "a saddle is not a mount: the jar has none");
        r = request();
        r.sneaking = true;
        assert!(!can_mount(r));
        r = request();
        r.stage = 2;
        assert!(!can_mount(r), "stage 2 cannot ride");
        r = request();
        r.player_is_passenger = true;
        assert!(!can_mount(r));
        r = request();
        r.dragon_has_rider = true;
        assert!(!can_mount(r));
    }

    #[test]
    fn the_ridden_speed_is_the_jars_flight_formula() {
        assert!((rider_speed(0) - FLIGHT_SPEED).abs() < 1e-9);
        assert!((rider_speed(50) - 1.45).abs() < 1e-9);
        assert!((rider_speed(125) - 2.68).abs() < 1e-9);
        assert!((rider_speed(128) - 2.68).abs() < 1e-9, "clamped");
    }

    #[test]
    fn a_ridden_dragon_moves_in_its_riders_yaw_frame() {
        let at = [100.0, 100.0, 100.0];
        // The jar's age-0 terminal speed (0.78), not rider_speed's own answer:
        // a test that derives its expectation from the function under test is vacuous.
        let speed = FLIGHT_SPEED;
        let forward = keys(INPUT_FORWARD);
        let south = [100.0, 100.0, 100.0 + speed];
        assert!(close(rider_step(at, 0.0, forward, 0, 256.0), south));
        let west = [100.0 - speed, 100.0, 100.0];
        assert!(close(rider_step(at, 90.0, forward, 0, 256.0), west));
        let back = keys(INPUT_BACKWARD);
        let astern = [100.0, 100.0, 100.0 - speed * 0.5];
        assert!(close(rider_step(at, 0.0, back, 0, 256.0), astern));
        let left = keys(INPUT_LEFT);
        let east = [100.0 + speed * 0.4, 100.0, 100.0];
        assert!(close(rider_step(at, 0.0, left, 0, 256.0), east));
        let idle = RiderInput::default();
        assert_eq!(rider_step(at, 0.0, idle, 0, 256.0), at);
    }

    #[test]
    fn the_rider_climbs_and_dives_and_never_climbs_past_the_ceiling() {
        let at = [0.0, 100.0, 0.0];
        // The jar's age-0 terminal speed (0.78), not rider_speed's own answer:
        // a test that derives its expectation from the function under test is vacuous.
        let speed = FLIGHT_SPEED;
        let jump = keys(INPUT_JUMP);
        let up = [0.0, 100.0 + speed, 0.0];
        assert!(close(rider_step(at, 0.0, jump, 0, 256.0), up));
        let near_ceiling = [0.0, 255.5, 0.0];
        let capped = [0.0, 256.0, 0.0];
        assert!(close(rider_step(near_ceiling, 0.0, jump, 0, 256.0), capped));
        let sneak = keys(INPUT_SHIFT);
        let down = [0.0, 100.0 - speed, 0.0];
        assert!(close(rider_step(at, 0.0, sneak, 0, 256.0), down));
        let diving = rider_step([0.0, 256.0, 0.0], 0.0, sneak, 0, 256.0);
        assert!(diving[1] < 256.0, "a dive from the ceiling descends");
    }

    #[test]
    fn the_rider_goes_faster_as_the_dragon_grows() {
        let at = [0.0, 0.0, 0.0];
        let forward = keys(INPUT_FORWARD);
        let young = rider_step(at, 0.0, forward, 0, 256.0)[2];
        let grown = rider_step(at, 0.0, forward, 50, 256.0)[2];
        assert!(grown > young, "{grown} > {young}");
    }

    #[test]
    fn the_charge_fuse_fires_on_the_jars_20th_tick() {
        let mut fuse = ChargeFuse::start();
        assert_eq!(fuse.remaining(), CHARGE_FUSE_TICKS);
        for tick in 1..CHARGE_FUSE_TICKS {
            assert!(!fuse.step(), "tick {tick} is before the shot");
        }
        assert_eq!(fuse.remaining(), 1);
        assert!(fuse.step(), "the 20th tick fires the charge");
    }

    #[test]
    fn a_dragon_shoots_a_charge_only_from_stage_two() {
        assert!(!can_charge(0));
        assert!(!can_charge(1));
        assert!(can_charge(2));
        assert!(can_charge(3));
        assert!(can_charge(5));
    }

    #[test]
    fn the_charge_hurts_for_attack_damage_fire_per_stage() {
        assert_eq!(charge_damage(DragonKind::Fire, 0), 0.0);
        assert_eq!(charge_damage(DragonKind::Fire, 1), 2.0);
        assert_eq!(charge_damage(DragonKind::Fire, 3), 6.0);
        assert_eq!(charge_damage(DragonKind::Fire, 5), 10.0);
    }

    #[test]
    fn the_ice_charge_hurts_for_attack_damage_ice_per_stage() {
        assert_eq!(charge_damage(DragonKind::Ice, 0), 0.0);
        assert_eq!(charge_damage(DragonKind::Ice, 1), 2.5);
        assert_eq!(charge_damage(DragonKind::Ice, 3), 7.5);
        assert_eq!(charge_damage(DragonKind::Ice, 5), 12.5);
    }

    #[test]
    fn the_ice_charge_leaves_on_the_jars_fifteenth_tick() {
        assert_eq!(ICE_CHARGE_FUSE_TICKS, 15);
        assert_eq!(charge_fuse_ticks(DragonKind::Fire), CHARGE_FUSE_TICKS);
        assert_eq!(charge_fuse_ticks(DragonKind::Ice), ICE_CHARGE_FUSE_TICKS);
        let mut fuse = ChargeFuse::after(charge_fuse_ticks(DragonKind::Ice));
        for tick in 1..ICE_CHARGE_FUSE_TICKS {
            assert!(!fuse.step(), "tick {tick} is before the ice shot");
        }
        assert!(fuse.step(), "the 15th tick fires the ice charge");
    }

    #[test]
    fn a_charge_spares_its_shooter_and_its_allies() {
        assert!(!charge_damages_target(true, false), "the shooter");
        assert!(!charge_damages_target(false, true), "an ally");
        assert!(!charge_damages_target(true, true));
        assert!(charge_damages_target(false, false), "a stranger");
    }

    #[test]
    fn a_small_charge_walks_a_five_cubed_box() {
        let area = charge_area(3, [0, 0, 0]);
        assert_eq!(area.destroy_radius, [2, 2, 2]);
        assert_eq!(area.attack_radius, [2, 2, 2]);
        assert_eq!(area.falloff, None);
    }

    #[test]
    fn a_larger_charge_grows_with_its_stage_and_jitter() {
        // Stage 4: radius 2 per axis, f = 6·0.333 + 0.5 = 2.498, ff = f².
        let four = charge_area(4, [0, 0, 0]);
        assert_eq!(four.destroy_radius, [2, 2, 2]);
        assert_eq!(four.attack_radius, [3, 3, 3]);
        let ff = four.falloff.expect("a stage-4 charge falls off");
        // f32 rounding: the jar computes in floats.
        assert!((ff - 6.24).abs() < 1e-3, "ff {ff}");
        // Stage 5: radius 3, f = 9·0.333 + 0.5 = 3.497, ff = f².
        let five = charge_area(5, [0, 0, 0]);
        assert_eq!(five.destroy_radius, [3, 3, 3]);
        assert_eq!(five.attack_radius, [4, 4, 4]);
        let ff = five.falloff.expect("a stage-5 charge falls off");
        assert!((ff - 12.229).abs() < 1e-3, "ff {ff}");
        // The jar's nextInt(2) jitter widens one axis at a time.
        assert_eq!(charge_area(5, [1, 0, 1]).destroy_radius, [4, 3, 4]);
        assert_eq!(charge_area(5, [1, 0, 1]).attack_radius, [5, 4, 5]);
    }

    #[test]
    fn the_charge_destroys_on_its_distance_roll() {
        // center.distSqr is the integer cell distance and nextFloat() ∈ [0, 1).
        assert!(
            !charge_destroys(None, 0.0, 0.0),
            "a zero roll spares even the centre"
        );
        assert!(
            charge_destroys(None, 0.0, f32::MIN_POSITIVE),
            "any positive roll breaks the centre"
        );
        assert!(charge_destroys(None, 1.0, 0.34), "0.34·3 = 1.02 > 1");
        assert!(!charge_destroys(None, 1.0, 0.33), "0.33·3 = 0.99 < 1");
        assert!(!charge_destroys(None, 4.0, 1.0), "1·3 = 3 < 4");
    }

    #[test]
    fn a_large_charge_destroys_only_inside_its_sphere() {
        let ff = 6.25;
        assert!(charge_destroys(Some(ff), 4.0, 0.9), "0.9·3 > 4/6.25");
        assert!(!charge_destroys(Some(ff), 4.0, 0.1), "0.1·3 < 4/6.25");
        assert!(
            !charge_destroys(Some(ff), 7.0, 1.0),
            "outside the sphere, whatever the roll"
        );
    }

    #[test]
    fn the_charge_attacks_on_a_coin_or_inside_the_sphere() {
        assert!(charge_attacks(None, 12.0, true));
        assert!(!charge_attacks(None, 12.0, false));
        assert!(
            charge_attacks(Some(6.25), 4.0, false),
            "inside the sphere the jar draws no coin"
        );
        assert!(!charge_attacks(Some(6.25), 7.0, true), "outside the sphere");
    }

    #[test]
    fn a_rider_facing_west_looks_west() {
        assert!(close(look_vector(90.0, 0.0), [-1.0, 0.0, 0.0]));
        assert!(close(look_vector(0.0, 0.0), [0.0, 0.0, 1.0]));
        assert!(close(look_vector(180.0, 0.0), [0.0, 0.0, -1.0]));
        assert!(close(look_vector(270.0, 0.0), [1.0, 0.0, 0.0]));
    }

    #[test]
    fn a_positive_pitch_looks_down_and_every_look_is_a_unit_vector() {
        assert!(close(look_vector(0.0, 90.0), [0.0, -1.0, 0.0]));
        assert!(close(look_vector(0.0, -90.0), [0.0, 1.0, 0.0]));
        for (yaw, pitch) in [(0.0, 0.0), (37.0, 12.0), (-120.0, -45.0), (90.0, 60.0)] {
            let look = look_vector(yaw, pitch);
            let length = look.iter().map(|c| c * c).sum::<f64>().sqrt();
            assert!((length - 1.0).abs() < 1e-9, "{look:?} is not a unit vector");
        }
    }

    #[test]
    fn a_harvests_skull_carries_the_dragons_stage_and_age() {
        assert_eq!(
            skull_from_harvest(50),
            SkullData {
                stage: 3,
                dragon_age: 50
            },
            "a 50-day dragon is stage 3"
        );
        assert_eq!(
            skull_from_harvest(75),
            SkullData {
                stage: 4,
                dragon_age: 75
            },
            "the default component is a 75-day stage-4 skull"
        );
        assert_eq!(
            skull_from_harvest(0),
            SkullData {
                stage: 1,
                dragon_age: 0
            },
            "a newborn is stage 1"
        );
    }

    #[test]
    fn a_skull_kind_pairs_its_item_with_its_trophy() {
        assert_eq!(skull_entity(DRAGON_SKULL), Some(SKULL_ENTITY));
        assert_eq!(skull_item(SKULL_ENTITY), Some(DRAGON_SKULL));
        assert_eq!(skull_entity(ICE_DRAGON_SKULL), Some(ICE_SKULL_ENTITY));
        assert_eq!(skull_item(ICE_SKULL_ENTITY), Some(ICE_DRAGON_SKULL));
        assert_eq!(skull_entity("minecraft:paper"), None);
        assert_eq!(skull_item("minecraft:pig"), None);
    }

    #[test]
    fn a_skull_is_placed_one_block_along_the_clicked_face() {
        assert_eq!(skull_place_pos([10, 64, 10], [0, 0, 1]), [10, 64, 11]);
        assert_eq!(skull_place_pos([10, 64, 10], [0, 1, 0]), [10, 65, 10]);
        assert_eq!(skull_place_pos([10, 64, 10], [-1, 0, 0]), [9, 64, 10]);
        assert_eq!(skull_place_pos([10, 64, 10], [0, -1, 0]), [10, 63, 10]);
    }

    #[test]
    fn a_wall_skull_faces_away_from_its_wall_and_a_floor_one_keeps_the_player_yaw() {
        // south face: Direction.toYRot() 0, + 180
        assert_eq!(skull_yaw([0, 0, 1], 42.0), 180.0);
        assert_eq!(skull_yaw([0, 0, -1], 42.0), 360.0);
        assert_eq!(skull_yaw([-1, 0, 0], 42.0), 270.0);
        assert_eq!(skull_yaw([1, 0, 0], 42.0), 450.0);
        assert_eq!(skull_yaw([0, 1, 0], 42.0), 42.0, "a floor skull keeps it");
        assert_eq!(skull_yaw([0, -1, 0], 42.0), 42.0, "a ceiling one too");
    }

    #[test]
    fn a_skulls_size_walks_its_stages_span() {
        assert_eq!(skull_render_size(1, 0), 1.0);
        assert_eq!(skull_render_size(4, 75), 12.5, "the default component");
        assert_eq!(
            skull_render_size(3, 50),
            render_size(50),
            "stage and age agree: the same walk as the dragon's"
        );
        assert_eq!(skull_render_size(5, 200), 30.0, "clamped at the span's end");
    }

    #[test]
    fn the_head_is_the_skull_and_the_body_is_not() {
        for name in [
            "Head",
            "HeadFront",
            "Jaw",
            "Teeth1",
            "Teeth3",
            "HornR",
            "HornL5",
        ] {
            assert!(is_head_part(name), "{name} is part of the head");
        }
        for name in [
            "BodyUpper",
            "Neck1",
            "spike1",
            "Tail1",
            "armL1",
            "membraneL1",
        ] {
            assert!(!is_head_part(name), "{name} is not part of the head");
        }
    }

    #[test]
    fn the_skull_pose_lands_the_head_on_its_anchor() {
        let head = [0.0, 11.494, -22.576];
        let at = apply_pose(&skull_pose(0.0, 2.0, head), head);
        assert!(
            close_f32(at, SKULL_HEAD_ANCHOR),
            "the head centre is at {at:?}, expected {SKULL_HEAD_ANCHOR:?}"
        );
    }

    #[test]
    fn a_skull_turned_west_puts_its_head_to_the_side() {
        let head = [0.0, 11.494, -22.576];
        let at = apply_pose(&skull_pose(90.0, 2.0, head), head);
        let want = [-SKULL_HEAD_ANCHOR[2], SKULL_HEAD_ANCHOR[1], 0.0];
        assert!(
            close_f32(at, want),
            "the turned head centre is at {at:?}, expected {want:?}"
        );
    }

    #[test]
    fn the_ice_dragon_is_the_second_dragon_kind() {
        assert!(is_dragon_kind(FIRE_DRAGON), "the fire dragon is a dragon");
        assert!(is_dragon_kind(ICE_DRAGON), "the ice dragon is a dragon");
        assert!(
            !is_dragon_kind("minecraft:wandering_trader"),
            "the template mob is not a dragon"
        );
        assert_ne!(FIRE_DRAGON, ICE_DRAGON, "the two kinds are distinct ids");
    }
}
