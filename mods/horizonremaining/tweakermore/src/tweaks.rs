//! The mc_tweaks that go through the mod API's own hooks (the others are the mixins).
use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockJumpFactorEvent, BlockPart, BlockSpeedFactorEvent, BounceRestitutionEvent, ClientHost, ClientParticleAddedEvent, ComputeFovEvent, Flow,
    HurtCameraEvent, LevelSide, LoopContext, LoopSide, ParticleKey, Registrar, SkyEnvironmentEvent,
};

use crate::flags::{list, number, on, string};

static DUST: OnceLock<ParticleKey> = OnceLock::new();

/// disableHoneyBlockEffect: walking and jumping on honey as on any block. Only the player is
/// simulated by a client.
struct Honey;

#[mod_api::horizon_part]
impl BlockPart for Honey {
    fn block_speed_factor(&self, cx: &dyn LoopContext, event: &mut BlockSpeedFactorEvent) {
        if matches!(cx.side(), LoopSide::Client) && on("disableHoneyBlockEffect") {
            event.factor = 1.0;
        }
    }

    fn block_jump_factor(&self, cx: &dyn LoopContext, event: &mut BlockJumpFactorEvent) {
        if matches!(cx.side(), LoopSide::Client) && on("disableHoneyBlockEffect") {
            event.factor = 1.0;
        }
    }
}

/// disableSlimeBlockBouncing: the player lands on slime and beds as if sneaking.
struct Bouncy;

#[mod_api::horizon_part]
impl BlockPart for Bouncy {
    fn bounce_restitution(&self, level: LevelSide<'_>, event: &mut BounceRestitutionEvent<'_>) {
        if matches!(level, LevelSide::Client(_)) && event.kind == "minecraft:player" && on("disableSlimeBlockBouncing") {
            event.factor = 0.0;
        }
    }
}

const COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown",
    "green", "red", "black",
];

pub fn register(r: &mut dyn Registrar) {
    let _ = DUST.set(r.particle_key("minecraft:dust"));
    let honey = r.block_key("minecraft:honey_block");
    r.block_part(honey, Honey);
    let slime = r.block_key("minecraft:slime_block");
    r.block_part(slime, Bouncy);
    for color in COLORS {
        let bed = r.block_key(&format!("minecraft:{color}_bed"));
        r.block_part(bed, Bouncy);
    }
}

/// fovOverride.
pub fn fov(event: &mut ComputeFovEvent) {
    if on("fovOverrideEnabled") {
        event.degrees = (number("fovOverrideValue") as f32).clamp(1.0, 179.0);
    }
}

/// daytimeOverride and weatherOverride.
pub fn sky(event: &mut SkyEnvironmentEvent) {
    if on("daytimeOverride") {
        event.day_time = number("daytimeOverrideValue") as i64;
    }
    if on("weatherOverride") {
        (event.rain, event.thunder) = match &*string("weatherOverrideValue") {
            "rain" => (1.0, 0.0),
            "thunder" => (1.0, 1.0),
            _ => (0.0, 0.0),
        };
    }
}

/// disableTiltViewWhenHurt.
pub fn hurt(event: &mut HurtCameraEvent) -> Flow {
    if on("disableTiltViewWhenHurt") {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// disableRedstoneParticle.
pub fn particle(event: &mut ClientParticleAddedEvent<'_>) -> Flow {
    if DUST.get() == Some(&event.options.ty) && on("disableRedstoneParticle") {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Where explosions sounded this tick, and how often (`LowerExplosionSoundLimitPerTickHelper`).
static EXPLOSIONS: Mutex<Vec<([u64; 3], i64)>> = Mutex::new(Vec::new());

pub fn tick() {
    EXPLOSIONS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Whether lowerExplosionSoundLimitPerTick drops an explosion's sound.
fn one_explosion_too_many(pos: [f64; 3]) -> bool {
    let limit = number("lowerExplosionSoundLimitPerTick") as i64;
    if limit <= 0 {
        return limit == 0;
    }
    let at = pos.map(f64::to_bits);
    let mut counts = EXPLOSIONS.lock().unwrap_or_else(|e| e.into_inner());
    let i = counts.iter().position(|c| c.0 == at).unwrap_or_else(|| {
        counts.push((at, 0));
        counts.len() - 1
    });
    counts[i].1 += 1;
    counts[i].1 > limit
}

/// playerNameTagRenderStrategy: a white or black list of the players whose name tag is drawn.
pub fn name_tag(host: &dyn ClientHost, event: &mut mod_api::RenderNameTagEvent<'_>) {
    let strategy = string("playerNameTagRenderStrategyType");
    if &*strategy == "none" || event.kind != "minecraft:player" {
        return;
    }
    let name = host.entity(event.entity_id).and_then(|e| e.name(host));
    if let Some(name) = name {
        let listed = list("playerNameTagRenderStrategyList").iter().any(|n| *n == name);
        event.visible &= listed == (&*strategy == "whitelist");
    }
}

/// The first position of the mouse on this container screen and whether it has moved since.
static MOUSE: Mutex<Option<([i32; 2], bool)>> = Mutex::new(None);

pub fn tooltip_reset() {
    *MOUSE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// itemTooltipHideUntilMouseMove, asked each frame of a screen and before each item tooltip.
pub fn tooltip_hidden(host: &dyn ClientHost) -> bool {
    if !on("itemTooltipHideUntilMouseMove") {
        return false;
    }
    let at = host.cursor().map(|v| v.floor() as i32);
    let mut mouse = MOUSE.lock().unwrap_or_else(|e| e.into_inner());
    let (first, moved) = mouse.get_or_insert((at, false));
    *moved |= *first != at;
    !*moved
}

pub fn tooltip(host: &dyn ClientHost, event: &mut mod_api::RenderTooltipPreEvent<'_>) -> Flow {
    if event.stack.is_some() && tooltip_hidden(host) {
        event.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

/// netherPortalSoundChance: a portal's sound has one chance in a hundred a tick, thinned out here.
pub fn sound(event: &mut mod_api::PlaySoundEvent<'_>) {
    if event.starting && event.original.identifier == "minecraft:entity.generic.explode" && on("lowerExplosionSound") {
        if one_explosion_too_many(event.original.position) {
            *event.sound = None;
        } else if let Some(sound) = event.sound {
            sound.volume = (f64::from(sound.volume) * number("lowerExplosionSoundPercent") / 100.0) as f32;
        }
    }
    if event.starting
        && event.original.identifier == "minecraft:block.portal.ambient"
        && let Some(chance) = crate::flags::modified("netherPortalSoundChance")
        && crate::flags::random() >= chance * 100.0
    {
        *event.sound = None;
    }
}
