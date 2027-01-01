// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! The client's half. A player's client owns their movement, so this is where the paraglider
//! opens on a press of jump, slows the fall and rides warm air. It also keeps what the drawing
//! needs (who is gliding, since when, in which paraglider) and makes the particles and sounds.

use crate::flight::{self, Cell, Dice, GliderFlags, Surroundings, TIERS};
use crate::render::{self, ArmorLook, Canopies, LegWear, OwnBody, PilotView};
use crate::{GlideNotice, GlideRequest, Shared, armor, stack};
use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

const FIRST_PERSON: &str = "first_person";
// The key is from when only the arms moved; kept, so a choice already made still holds.
const HANG: &str = "raise_arms";
const THIRD_PERSON: &str = "third_person";
const WIND_PARTICLES: &str = "wind_particles";
const WIND_SOUND: &str = "wind_sound";

pub fn register_settings(r: &mut dyn Registrar) {
    // Labels are translation keys. They are the English words themselves, so they read right
    // with no language file; assets/gliders/lang/ru_ru.json translates them.
    let settings = [
        SettingSpec::toggle(THIRD_PERSON, "Glider Perspective", false)
            .tooltip("Switches to third person when the glider opens, and back when it closes."),
        SettingSpec::toggle(FIRST_PERSON, "Show the paraglider in first person", true)
            .tooltip("Look up while gliding to see it."),
        SettingSpec::toggle(HANG, "Hang from the paraglider", true)
            .tooltip("Your player swings under the glider, arms up. Seen in third person."),
        SettingSpec::toggle(WIND_PARTICLES, "Warm air particles", true)
            .tooltip("Snowflakes rising from campfires, fire and magma near you while you glide."),
        SettingSpec::toggle(WIND_SOUND, "Wind sound", true)
            .tooltip("The rush of air while you glide."),
    ];
    for setting in settings {
        let _ = r.register_setting(setting);
    }
}

#[derive(Clone, Copy)]
pub struct ParticleKeys {
    snowflake: ParticleKey,
    witch: ParticleKey,
    wax_on: ParticleKey,
    wax_off: ParticleKey,
    spore: ParticleKey,
    large_smoke: ParticleKey,
    smoke: ParticleKey,
    lava: ParticleKey,
    dragon_breath: ParticleKey,
}

impl ParticleKeys {
    pub fn request(r: &mut dyn Registrar) -> Self {
        Self {
            snowflake: r.particle_key("minecraft:snowflake"),
            witch: r.particle_key("minecraft:witch"),
            wax_on: r.particle_key("minecraft:wax_on"),
            wax_off: r.particle_key("minecraft:wax_off"),
            spore: r.particle_key("minecraft:warped_spore"),
            large_smoke: r.particle_key("minecraft:large_smoke"),
            smoke: r.particle_key("minecraft:smoke"),
            lava: r.particle_key("minecraft:lava"),
            dragon_breath: r.particle_key("minecraft:dragon_breath"),
        }
    }
}

/// The player's settings, read once a tick.
#[derive(Clone, Copy)]
struct Prefs {
    first_person: bool,
    hang: bool,
    third_person: bool,
    wind_particles: bool,
    wind_sound: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            first_person: true,
            hang: true,
            third_person: false,
            wind_particles: true,
            wind_sound: true,
        }
    }
}

fn read_prefs(host: &dyn ClientHost) -> Prefs {
    let usual = Prefs::default();
    let read = |key: &str, default: bool| host.setting_bool(key).unwrap_or(default);
    Prefs {
        first_person: read(FIRST_PERSON, usual.first_person),
        hang: read(HANG, usual.hang),
        third_person: read(THIRD_PERSON, usual.third_person),
        wind_particles: read(WIND_PARTICLES, usual.wind_particles),
        wind_sound: read(WIND_SOUND, usual.wind_sound),
    }
}

/// How one gliding player looks.
#[derive(Default)]
struct Look {
    tier: usize,
    flags: GliderFlags,
    /// Lightning struck the copper upgrade.
    charged: bool,
    raining: bool,
    space: bool,
    invisible: bool,
    /// The animation clock at the first frame their paraglider was drawn.
    opened: Option<f64>,
    /// The client tick the server last spoke of them.
    heard: u64,
}

#[derive(Default)]
pub struct ClientState {
    /// The players whose paragliders are open, by entity id.
    looks: HashMap<u32, Look>,
    /// This window's own player, by entity id.
    me: Option<u32>,
    open: bool,
    seq: i32,
    /// Whether jump was held last tick, to tell a press from a hold.
    jump_down: bool,
    /// The height this player's fall is measured from.
    top: Option<f64>,
    /// Warm air carries the own player this tick.
    lifted: bool,
    clock: u64,
    /// Warm air blocks near the player, for the snowflakes.
    updrafts: Vec<[i32; 3]>,
    wind: Option<SoundRef>,
    camera_checked: bool,
    camera_before: Option<CameraType>,
    /// Set while the mod draws the own pilot's body.
    body: Option<OwnBody>,
    prefs: Prefs,
    dice: Dice,
}

impl ClientState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_gliding_entity(&self, entity: u32) -> bool {
        if self.me == Some(entity) {
            self.open
        } else {
            self.looks.contains_key(&entity)
        }
    }

    /// What to draw for `entity` at animation time `now`, if their paraglider is open, and seen
    /// unless `always`: an invisible player's glider is hidden, except from its own first person.
    pub fn view(&mut self, entity: u32, now: f64, always: bool) -> Option<PilotView> {
        if !self.is_gliding_entity(entity) {
            return None;
        }
        let body = if self.me == Some(entity) { self.body.clone() } else { None };
        let look = self.looks.get_mut(&entity)?;
        if look.invisible && !always {
            return None;
        }
        let opened = *look.opened.get_or_insert(now);
        Some(PilotView {
            seconds: ((now - opened).max(0.0) / 20.0) as f32,
            texture: TIERS[look.tier.min(TIERS.len() - 1)].texture,
            copper: look.flags.copper,
            nether: look.flags.nether,
            charged: look.charged,
            space: look.space,
            body,
        })
    }

    /// The seconds the own paraglider has been open, by the drawing's clock.
    fn own_seconds(&self, now: f64) -> Option<f32> {
        let look = self.looks.get(&self.me?)?;
        Some(((now - look.opened.unwrap_or(now)).max(0.0) / 20.0) as f32)
    }
}

/// Whether a block's collision box reaches into `area`.
fn solid(host: &dyn Host, level: LevelRef, area: [f64; 6]) -> bool {
    level.collision_boxes(host, area).is_some_and(|boxes| {
        boxes
            .iter()
            .any(|b| (0..3).all(|i| b[i] < area[i + 3] && b[i + 3] > area[i]))
    })
}

fn ground_under(host: &dyn Host, level: LevelRef, at: [f64; 3]) -> bool {
    level
        .collision_boxes(host, flight::feet_area(at))
        .is_some_and(|boxes| flight::stands_on(&boxes, at))
}

fn cell_of(at: [f64; 3]) -> [i32; 3] {
    at.map(|c| c.floor() as i32)
}

/// Reads blocks as the warm air rules look at them.
struct Blocks<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    updraft: Vec<BlockKey>,
    air: Vec<BlockKey>,
}

impl<'a> Blocks<'a> {
    fn new(host: &'a dyn Host, level: LevelRef) -> Self {
        let keys = |ids: &[&str]| ids.iter().filter_map(|id| host.block_key(id)).collect();
        Self {
            host,
            level,
            updraft: keys(&flight::UPDRAFT_BLOCKS),
            air: keys(&["minecraft:air", "minecraft:cave_air", "minecraft:void_air"]),
        }
    }

    fn cell(&self, at: [i32; 3]) -> Cell {
        let Some(state) = self.level.block_state(self.host, at) else {
            return Cell::default();
        };
        let block = state.block();
        let updraft = self.updraft.contains(&block);
        let lit = if updraft {
            self.level.block_property(self.host, at, "lit").map(|v| v == "true")
        } else {
            None
        };
        let air = self.air.contains(&block);
        let [x, y, z] = at.map(f64::from);
        let solid = !air && solid(self.host, self.level, [x + 0.01, y + 0.01, z + 0.01, x + 0.99, y + 0.99, z + 0.99]);
        Cell { updraft, lit, air, solid }
    }

    fn near_updraft(&self, feet: [i32; 3]) -> bool {
        flight::near_updraft(|[dx, dy, dz]| {
            let at = [feet[0] + dx, feet[1] + dy, feet[2] + dz];
            let cell = self.cell(at);
            // The block over it only matters for warm air blocks.
            let above = if cell.updraft { self.cell([at[0], at[1] + 1, at[2]]) } else { Cell::default() };
            (cell, above)
        })
    }

    /// The original's `checkUpdraft`: warm air in the column under the pilot, or nearby.
    fn lifts(&self, at: [f64; 3]) -> bool {
        let [x0, y0, z0, x1, y1, z1] = flight::updraft_column(at);
        for x in x0..=x1 {
            for z in z0..=z1 {
                for y in y0..=y1 {
                    let Some(state) = self.level.block_state(self.host, [x, y, z]) else {
                        continue;
                    };
                    if self.updraft.contains(&state.block()) && flight::column_lifts(&self.cell([x, y, z])) {
                        return true;
                    }
                }
            }
        }
        self.near_updraft(cell_of(at))
    }

    /// The warm air blocks within 8 blocks of `at`.
    fn around(&self, at: [f64; 3]) -> Vec<[i32; 3]> {
        let [x, y, z] = cell_of(at);
        let mut found = Vec::new();
        for dx in -8..=8 {
            for dy in -8..=8 {
                for dz in -8..=8 {
                    let cell = [x + dx, y + dy, z + dz];
                    let centre = cell.map(|c| f64::from(c) + 0.5);
                    let far = (0..3).map(|i| (centre[i] - at[i]).powi(2)).sum::<f64>();
                    if far > 64.0 {
                        continue;
                    }
                    if let Some(state) = self.level.block_state(self.host, cell)
                        && self.updraft.contains(&state.block())
                    {
                        found.push(cell);
                    }
                }
            }
        }
        found
    }
}

/// One tick of this window's player, before the game moves them.
pub fn pilot_tick(shared: &Shared, host: &mut dyn ClientHost, player: PlayerRef) {
    let Some(me) = host.local_player() else {
        return;
    };
    if me.uuid() != player.uuid() {
        return;
    }
    // Read, not listened for: a `movement_input` listener would take over sprinting too.
    let held = host.mapping("key.jump").ok().flatten().is_some_and(|key| key.down);
    let plain: &dyn Host = &*host;
    let entity = player.entity();
    let id = entity.id();
    let (pressed, open, top) = {
        let mut state = shared.client();
        state.me = Some(id);
        let pressed = held && !state.jump_down;
        state.jump_down = held;
        (pressed, state.open, state.top)
    };

    let worn = stack::worn_stack(plain, player);
    let glider = worn.as_ref().map(|(tier, flags, _)| (*tier, *flags)).filter(|(_, flags)| !flags.broken);
    let space = worn.as_ref().is_some_and(|(_, _, space)| *space);
    if glider.is_none() && !open {
        shared.client().top = None;
        return;
    }
    let (Some(at), Some(velocity), Some(level)) =
        (entity.position(plain), entity.velocity(plain), player.level(plain))
    else {
        return;
    };
    let living = plain.living(entity);

    let [x, y, z] = at;
    let grounded = ground_under(plain, level, at);
    let top = match top {
        Some(top) if !open && !grounded && velocity[1] <= 0.0 => top.max(y),
        _ => y,
    };
    let blocks = Blocks::new(plain, level);
    let feet = cell_of(at);
    let below = |depth: i32| blocks.cell([feet[0], feet[1] - depth, feet[2]]);
    let mut around = Surroundings {
        grounded,
        in_water: entity.is_in_water(plain).unwrap_or(false)
            || entity.is_under_water(plain).unwrap_or(false)
            || entity.pose(plain) == Some("swimming"),
        fall_flying: living.and_then(|living| living.is_gliding(plain)).unwrap_or(false),
        flying: player.abilities(plain).is_some_and(|abilities| abilities.flying)
            || player.is_spectator(plain).unwrap_or(false),
        riding: entity.vehicle(plain).is_some(),
        climbing: living.and_then(|living| living.is_climbing(plain)).unwrap_or(false),
        fallen: top - y,
        ..Surroundings::default()
    };
    if pressed && !open {
        around.air_below = below(1).air && below(2).air;
        around.updraft_below = below(1).updraft;
        around.near_updraft = blocks.near_updraft(feet);
    }

    let opening = !open && pressed && glider.is_some() && flight::may_open(&around);
    // The jump that opens it folds it again, when the game would let a jump start an elytra.
    let toggled = pressed && !around.flying && !around.riding && !around.climbing;
    let closing = open && (glider.is_none() || toggled || flight::must_close(&around));
    let gliding = (open || opening) && !closing;
    let lifted = gliding && !flight::suspended(&around) && blocks.lifts([x, y, z]);

    let request = {
        let mut state = shared.client();
        state.top = Some(top);
        state.lifted = lifted;
        if opening {
            state.open = true;
            state.seq += 1;
            let (tier, flags) = glider.unwrap_or_default();
            let heard = state.clock;
            state.looks.insert(id, Look { tier, flags, space, heard, ..Look::default() });
            Some(GlideRequest { open: true, seq: VarInt(state.seq) })
        } else if closing {
            state.open = false;
            state.seq += 1;
            state.looks.remove(&id);
            state.body = None;
            Some(GlideRequest { open: false, seq: VarInt(state.seq) })
        } else {
            if let (Some((tier, flags)), Some(look)) = (glider, state.looks.get_mut(&id)) {
                look.tier = tier;
                look.flags = flags;
                look.space = space;
            }
            None
        }
    };

    if let Some(request) = request
        && let Some(token) = shared.to_server.get()
    {
        let _ = token.send(host, &request);
    }
    if gliding {
        // No sneaking under a glider: the original lets go of the key every tick.
        if host.mapping("key.sneak").ok().flatten().is_some_and(|key| key.down) {
            let _ = host.set_mapping_down("key.sneak", false);
        }
        if !flight::suspended(&around)
            && let Some(next) = flight::steer(velocity, lifted)
        {
            host.set_local_player_velocity(next);
        }
    }
}

/// A press of sneak is dropped while the glider is open.
pub fn key(shared: &Shared, event: &KeyMappingPreEvent<'_>) -> Flow {
    if event.pressed && event.mapping == "key.sneak" && shared.client().is_open() {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// Once a client tick: the settings, the wind's sound, the camera and the particles.
pub fn tick(shared: &Shared, host: &mut dyn ClientHost) {
    let prefs = read_prefs(&*host);
    let player = host.local_player();
    let (open, clock, wind, space) = {
        let mut state = shared.client();
        state.prefs = prefs;
        state.clock += 1;
        let (clock, me) = (state.clock, state.me);
        if player.is_none() {
            state.open = false;
            state.looks.clear();
        } else {
            state
                .looks
                .retain(|id, look| Some(*id) == me || clock.saturating_sub(look.heard) < 100);
        }
        let space = me.and_then(|me| state.looks.get(&me)).is_some_and(|look| look.space);
        (state.open, clock, state.wind, space)
    };

    let window: &dyn ClientHost = &*host;
    let plain: &dyn Host = window;
    let at = player.and_then(|player| player.entity().position(plain));

    // The original's glide sound: the elytra's, or the X-Wing's own, quietly, on the pilot.
    match (open && prefs.wind_sound, wind, at) {
        (true, None, Some(at)) => {
            let event = if space { "gliders:space_glide" } else { "minecraft:item.elytra.flying" };
            let play = SoundPlay::at(event, SoundSource::Players, at).looping(0).with_volume(0.1);
            let sound = window.play_local_sound(&play, 0);
            shared.client().wind = sound;
        }
        (true, Some(sound), Some(at)) => {
            let _ = sound.set_position(window, at);
        }
        (false, Some(sound), _) => {
            let _ = sound.stop(window);
            shared.client().wind = None;
        }
        _ => {}
    }

    camera(shared, window, open, prefs);
    particles(shared, host, player, clock, prefs);
}

/// Third person while gliding, if the player asked for it. The view goes back afterwards unless
/// they have changed it themselves.
fn camera(shared: &Shared, window: &dyn ClientHost, open: bool, prefs: Prefs) {
    let checked = shared.client().camera_checked;
    if open && !checked {
        let now = window.camera_type();
        let switch = prefs.third_person && now != CameraType::ThirdPersonBack;
        {
            let mut state = shared.client();
            state.camera_checked = true;
            state.camera_before = switch.then_some(now);
        }
        if switch {
            window.set_camera_type(CameraType::ThirdPersonBack);
        }
    } else if !open && checked {
        let before = {
            let mut state = shared.client();
            state.camera_checked = false;
            state.camera_before.take()
        };
        if let Some(before) = before
            && window.camera_type() == CameraType::ThirdPersonBack
        {
            window.set_camera_type(before);
        }
    }
}

/// A particle and the sounds, as the original makes them over every gliding player.
enum Effect {
    Puff(ParticleKey, [f64; 3], [f64; 3]),
    Burn([f64; 3], f32, f32),
}

fn particles(shared: &Shared, host: &mut dyn ClientHost, player: Option<PlayerRef>, clock: u64, prefs: Prefs) {
    let (Some(keys), Some(player)) = (shared.particles.get().copied(), player) else {
        return;
    };
    let plain: &dyn Host = &*host;
    let Some(level) = player.level(plain) else {
        return;
    };
    let me = player.entity();
    let mine = me.position(plain);
    let nether = player
        .dimension(plain)
        .is_some_and(|id| id.namespace() == "minecraft" && id.path() == "the_nether");

    // Where each gliding player is, and how fast they move sideways.
    let gliders: Vec<(u32, GliderFlags, bool, bool, bool)> = {
        let state = shared.client();
        state
            .looks
            .iter()
            .filter(|(id, _)| state.is_gliding_entity(**id))
            .map(|(id, look)| (*id, look.flags, look.charged, look.raining, look.space))
            .collect()
    };
    let (own_lifted, own_open) = {
        let state = shared.client();
        (state.lifted, state.open)
    };
    let fresh = (own_open && prefs.wind_particles && clock % 10 == 0)
        .then(|| mine.map(|at| Blocks::new(plain, level).around(at)))
        .flatten();
    let places: Vec<_> = gliders
        .iter()
        .filter_map(|&(id, flags, charged, raining, space)| {
            let entity = if id == me.id() { me } else { plain.entity(id)? };
            let at = entity.position(plain)?;
            let v = entity.velocity(plain).unwrap_or_default();
            let lifted = id == me.id() && own_lifted;
            Some((at, (v[0] * v[0] + v[2] * v[2]).sqrt(), lifted, flags, charged, raining, space))
        })
        .collect();

    let mut effects = Vec::new();
    {
        let mut state = shared.client();
        if let Some(fresh) = fresh {
            state.updrafts = fresh;
        }
        if !own_open || !prefs.wind_particles {
            state.updrafts.clear();
        }
        let ClientState { updrafts, dice, .. } = &mut *state;
        if let Some(at) = mine {
            let feet = cell_of(at);
            for cell in updrafts.iter() {
                let offset = [cell[0] - feet[0], cell[1] - feet[1], cell[2] - feet[2]];
                if dice.unit() < flight::snowflake_chance(offset) {
                    let [x, y, z] = cell.map(f64::from);
                    let side = |dice: &mut Dice| {
                        let sign = if dice.one_in(2) { 1.0 } else { -1.0 };
                        dice.unit() / 3.0 * sign
                    };
                    let from = [x + 0.5 + side(dice), y + dice.unit() * 2.0, z + 0.5 + side(dice)];
                    effects.push(Effect::Puff(keys.snowflake, from, [0.0, 1.0, 0.0]));
                }
            }
        }
        for &(at, speed, lifted, flags, charged, raining, space) in &places {
            let over = |dice: &mut Dice| [dice.around(at[0]), at[1] + 2.5, dice.around(at[2])];
            if raining && !flags.copper && dice.one_in(flight::ONE_IN) {
                for _ in 0..2 {
                    effects.push(Effect::Puff(keys.wax_on, over(dice), [0.2, 1.0, 0.0]));
                    effects.push(Effect::Puff(keys.wax_off, over(dice), [0.0, 0.2, 0.0]));
                    effects.push(Effect::Puff(keys.spore, over(dice), [0.0; 3]));
                }
            }
            if nether && !flags.nether && dice.one_in(flight::ONE_IN) {
                let volume = 1.0 + dice.unit() as f32;
                let pitch = dice.unit() as f32 * 0.7 + 0.3;
                effects.push(Effect::Burn([at[0] + 0.5, at[1] + 0.5, at[2] + 0.5], volume, pitch));
                for _ in 0..2 {
                    effects.push(Effect::Puff(keys.large_smoke, over(dice), [0.2, 1.0, 0.0]));
                    effects.push(Effect::Puff(keys.smoke, over(dice), [0.0, 0.2, 0.0]));
                    effects.push(Effect::Puff(keys.lava, over(dice), [0.0; 3]));
                }
            }
            // Warm air holds them still, and the original makes these only on the move.
            if lifted || speed < 0.01 {
                continue;
            }
            if space {
                for _ in 0..2 {
                    effects.push(Effect::Puff(keys.dragon_breath, over(dice), [1.0, 0.0, 0.0]));
                }
            }
            if flags.copper && charged {
                effects.push(Effect::Puff(keys.witch, over(dice), [0.5, 0.0, 0.0]));
            }
        }
    }
    for effect in effects {
        match effect {
            Effect::Puff(key, from, velocity) => {
                let mut options = ParticleOptions::simple(key);
                // The dragon's breath takes a strength; 1 is how it always looked.
                options.scale = 1.0;
                let _ = host.add_particle(&options, from, velocity);
            }
            Effect::Burn(at, volume, pitch) => {
                let play = SoundPlay::at("minecraft:entity.blaze.burn", SoundSource::Players, at)
                    .with_volume(volume)
                    .with_pitch(pitch);
                let _ = host.play_local_sound(&play, 0);
            }
        }
    }
}

pub fn on_notice(shared: &Shared, notice: GlideNotice) {
    let id = notice.entity.0 as u32;
    let mut state = shared.client();
    if state.me == Some(id) {
        // This client decides when its own paraglider opens; the server may still close it.
        if notice.seq.0 < state.seq {
            return;
        }
        if !notice.open {
            state.open = false;
            state.looks.remove(&id);
            state.body = None;
        } else if let Some(look) = state.looks.get_mut(&id) {
            look.charged = notice.charged;
            look.raining = notice.raining;
            look.invisible = notice.invisible;
        }
        return;
    }
    if !notice.open {
        state.looks.remove(&id);
        return;
    }
    let heard = state.clock;
    let look = state.looks.entry(id).or_default();
    look.tier = (notice.tier.0.max(0) as usize).min(TIERS.len() - 1);
    let bits = notice.flags.0;
    look.flags = GliderFlags::from_bits(bits);
    look.space = bits & crate::SPACE_BIT != 0;
    look.charged = notice.charged;
    look.raining = notice.raining;
    look.invisible = notice.invisible;
    look.heard = heard;
}

/// Forgets everything about the level being left.
pub fn reset(shared: &Shared, window: &dyn ClientHost) {
    let wind = {
        let mut state = shared.client();
        state.open = false;
        state.looks.clear();
        state.me = None;
        state.top = None;
        state.lifted = false;
        state.updrafts.clear();
        state.body = None;
        state.wind.take()
    };
    if let Some(sound) = wind {
        let _ = sound.stop(window);
    }
}

/// How a worn piece is drawn: Some(None) for nothing worn, None for something the mod has no
/// textures for, such as another mod's armour or a pumpkin.
fn worn_look(host: &dyn Host, living: LivingRef, slot: EquipmentSlot, piece: armor::Piece) -> Option<Option<ArmorLook>> {
    let Some(stack) = living.equipment(host, slot) else {
        return Some(None);
    };
    let id = stack.item().id(host);
    if id == "minecraft:air" {
        return Some(None);
    }
    let patch = stack.components().map(|components| Tag::from(components.as_nbt()));
    let component = |key: &str| patch.as_ref().and_then(|all| all.get(key));
    let dye = match component("minecraft:dyed_color") {
        Some(Tag::Int(rgb)) => Some(*rgb as u32),
        Some(dyed @ Tag::Compound(_)) => match dyed.get("rgb") {
            Some(Tag::Int(rgb)) => Some(*rgb as u32),
            _ => None,
        },
        _ => None,
    };
    let glint = match component("minecraft:enchantment_glint_override") {
        Some(Tag::Byte(on)) => *on != 0,
        _ => matches!(
            component("minecraft:enchantments"),
            Some(Tag::Compound(all)) if !all.is_empty()
        ),
    };
    Some(Some(ArmorLook { layers: armor::layers(&id, piece, dye)?, glint }))
}

/// The own pilot swings under the glider as the original animates them. The game would pose them
/// its own way, so their body is left out here and the layer draws it; a head or legs wearing
/// something the mod can't draw stay the game's.
pub fn before_player_draw(shared: &Shared, window: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) {
    if !event.who.local {
        return;
    }
    let now = event.draw.animation_time();
    let posed = {
        let state = shared.client();
        state.open
            && state.prefs.hang
            && state.me == Some(event.player.id)
            && state.own_seconds(now).is_some_and(|t| t < crate::anim::POSE_ENDS)
    };
    let body = posed
        .then(|| {
            let (skin, slim) = window.local_player_arm_skin()?;
            let host: &dyn Host = window;
            let living = host.living(window.local_player()?.entity())?;
            let head = worn_look(host, living, EquipmentSlot::Head, armor::HELMET);
            let legs = match (
                worn_look(host, living, EquipmentSlot::Legs, armor::LEGGINGS),
                worn_look(host, living, EquipmentSlot::Feet, armor::BOOTS),
            ) {
                (Some(leggings), Some(boots)) => Some(LegWear { leggings, boots }),
                _ => None,
            };
            Some(OwnBody { skin: skin.to_owned(), slim, head, legs })
        })
        .flatten();
    if let Some(own) = &body {
        for part in [HumanoidPart::Body, HumanoidPart::RightArm, HumanoidPart::LeftArm] {
            event.hidden.hide(part);
        }
        if own.head.is_some() {
            event.hidden.hide(HumanoidPart::Head);
        }
        if own.legs.is_some() {
            event.hidden.hide(HumanoidPart::RightLeg);
            event.hidden.hide(HumanoidPart::LeftLeg);
        }
    }
    shared.client().body = body;
}

pub fn held_items(shared: &Shared, event: &mut RenderWornEquipmentEvent<'_>) {
    let state = shared.client();
    let id = event.entity.id;
    if !state.is_gliding_entity(id) {
        return;
    }
    event.equipment.hide(EquipmentRenderSlot::MainHand, EquipmentRenderPart::Base);
    event.equipment.hide(EquipmentRenderSlot::OffHand, EquipmentRenderPart::Base);
    // What the layer draws on the pilot, the game leaves out.
    let Some(own) = state.body.as_ref().filter(|_| state.me == Some(id)) else {
        return;
    };
    if let Some(Some(_)) = &own.head {
        event.equipment.hide(EquipmentRenderSlot::Head, EquipmentRenderPart::Base);
    }
    if let Some(wear) = &own.legs {
        if wear.leggings.is_some() {
            event.equipment.hide(EquipmentRenderSlot::Legs, EquipmentRenderPart::Base);
        }
        if wear.boots.is_some() {
            event.equipment.hide(EquipmentRenderSlot::Feet, EquipmentRenderPart::Base);
        }
    }
}

/// In first person the hands give way to the paraglider overhead.
pub fn first_person(shared: &Shared, canopies: &OnceLock<Canopies>, event: &mut RenderHandEvent<'_, '_>) -> Flow {
    let now = event.draw.animation_time();
    let (view, show) = {
        let mut state = shared.client();
        let Some(me) = state.me.filter(|_| state.open) else {
            return Flow::Continue;
        };
        (state.view(me, now, true), state.prefs.first_person)
    };
    if event.render.hand == Hand::Main
        && show
        && let Some(view) = view
    {
        let canopies = canopies.get_or_init(Canopies::new);
        render::draw_in_hand(canopies, &view, event.render.interpolated_pitch, &mut *event.draw);
    }
    Flow::Cancel
}
