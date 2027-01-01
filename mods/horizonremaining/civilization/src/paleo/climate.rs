//! Thermal comfort is a signed exposure index, not degrees. Only the server
//! samples the environment and applies fatigue. The HUD receives changes.
use super::*;
use std::sync::{Mutex, OnceLock};

const SPEED: &str = "minecraft:movement_speed";
const CHILL: &str = "civilization:chill";
const COLD: i32 = -55;
const HOT: i32 = 65;

#[derive(Clone, Copy, PartialEq, Eq, PayloadCodec)]
enum Cause {
    Air,
    Rain,
    Water,
    Snow,
    Height,
    Sun,
    Shade,
    Hearth,
    Cloak,
    Coat,
}

#[derive(Clone, Copy, PartialEq, Eq, PayloadCodec)]
struct Reading {
    value: i32,
    trend: i32,
    cause: Cause,
    chilled: bool,
}

const BODY: AttachmentType<Option<Reading>> = AttachmentType {
    namespace: "civilization",
    name: "thermal_comfort",
    default: || None,
    copy_on_death: false,
    sync: false,
    codec: None,
};
static DOWN: OnceLock<ToClient<Option<Reading>>> = OnceLock::new();
static DISPLAY: Mutex<Option<Reading>> = Mutex::new(None);

pub(super) fn register(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    let mut channels = handlers.registrar("1");
    let _ = DOWN.set(channels.play_to_client_typed(
        PayloadId("civilization:comfort".into()),
        |reading, _| {
            *DISPLAY.lock().unwrap() = reading;
            Ok(())
        },
    ));
}
pub fn clear() {
    *DISPLAY.lock().unwrap() = None;
}

#[derive(Clone, Copy)]
struct Climate {
    temperature: f32,
    downfall: f32,
}

impl Climate {
    // Interpolate on a fixed world grid so walking across a biome edge is
    // continuous in either direction. Never request a chunk load at the edge.
    fn around([x, y, z]: [f64; 3], mut read: impl FnMut([i32; 3]) -> Option<Self>) -> Option<Self> {
        const STEP: i32 = 8;
        let axis = |v: f64| {
            let start = (v.floor() as i32).div_euclid(STEP) * STEP;
            let f = ((v - start as f64) / STEP as f64) as f32;
            [(start, 1. - f), (start + STEP, f)]
        };
        let mut temperature = 0.;
        let mut downfall = 0.;
        let mut total = 0.;
        for (i, wx) in axis(x) {
            for (j, wz) in axis(z) {
                let w = wx * wz;
                if w > 0.
                    && let Some(c) = read([i, y.floor() as i32, j])
                {
                    temperature += w * c.temperature;
                    downfall += w * c.downfall;
                    total += w;
                }
            }
        }
        if total == 0. {
            return read([x, y, z].map(|v| v.floor() as i32));
        }
        Some(Self {
            temperature: temperature / total,
            downfall: downfall / total,
        })
    }

    fn air(self, altitude: f32, night: f32) -> f32 {
        // temperature_at already accounts for altitude and frozen oceans.
        // Add wind exposure gradually above the same elevation, particularly
        // on high peaks. Downfall is the biome's long-term moisture level.
        let t = self.temperature;
        let moisture = self.downfall.clamp(0., 1.);
        let height = (altitude - 17.).max(0.);
        let wind = 1.25 * height * height / (height + 60.);
        let dry_heat = (t - 0.8).clamp(0., 1.) * (1. - moisture);
        let muggy = (t - 0.72).clamp(0., 0.5) * (moisture - 0.4).max(0.);
        60. * (t - 0.8) - 44. * (0.32 - t).max(0.) + 100. * muggy + 12. * dry_heat
            - wind
            - night * (14. + 92. * dry_heat)
    }
}

fn night_fraction(time: i64) -> f32 {
    let phase = time.rem_euclid(24000) as f32 * std::f32::consts::TAU / 24000.;
    (1. - phase.sin()) * 0.5
}

struct Exposure {
    climate: Climate,
    altitude: f32,
    night: f32,
    shade: bool,
    rain: bool,
    swimming: bool,
    fire: bool,
    coat: bool,
    cloak: bool,
}

impl Exposure {
    fn target(&self) -> (i32, Cause) {
        use Cause::*;
        // Cap unprotected exposure before insulation. Even the coldest
        // mountain biome can be mitigated with a dry coat and shelter.
        let air = self
            .climate
            .air(self.altitude, self.night)
            .clamp(-100., 100.);
        let wet = self.rain && !self.cloak;
        let (value, cause) = if self.swimming {
            (
                air.min(0.) + air.max(0.) * 0.38 - 32. - 38. * self.night,
                Water,
            )
        } else {
            let (mut value, mut cause) = if wet {
                (air - 36. - 32. * self.night, Rain)
            } else if self.shade {
                (air * if air > 0. { 0.42 } else { 0.68 }, Shade)
            } else if self.rain {
                (air, Cloak)
            } else if self.climate.temperature < 0.15 {
                (air, Snow)
            } else if self.altitude > 17. {
                (air, Height)
            } else {
                (air, Air)
            };
            if self.coat && !wet {
                value = value.min(0.) * 0.35 + value.max(0.) + 16.;
                if !self.shade || air <= 0. {
                    cause = Coat;
                }
            }
            if self.fire && value < 26. {
                (26., Hearth)
            } else {
                (value, cause)
            }
        };
        let target = value.round().clamp(-100., 100.) as i32;
        (target, if target >= HOT { Sun } else { cause })
    }

    fn advance(&self, last: i32) -> Reading {
        let (target, cause) = self.target();
        // Roughly fourteen seconds to feel sustained cold. Recovery takes
        // less time and shelter from an active fire gives immediate relief.
        let rate = if cause == Cause::Hearth {
            8
        } else if last.abs() > target.abs() || last.signum() != target.signum() && last != 0 {
            5
        } else {
            2
        };
        let value = last + (target - last).clamp(-rate, rate);
        Reading {
            value,
            trend: (target - value).signum(),
            cause,
            chilled: value <= COLD && target <= COLD,
        }
    }
}

fn sample(h: &dyn Host, p: PlayerRef, l: LevelRef, last: i32) -> Option<Reading> {
    let a = p.entity();
    if p.is_creative(h)?
        || p.is_spectator(h)?
        || !a.is_alive(h)?
        || l.dimension().id(h)? != "minecraft:overworld"
    {
        return None;
    }
    let pos = a.block_position(h)?;
    let climate = Climate::around(a.position(h)?, |cell| {
        let temperature = l.biome_at(h, cell)
            .and_then(|id| l.biome_properties(h, &id))
            .map_or(0.8, |b| b.temperature);
        let downfall = l
            .biome_at(h, cell)
            .and_then(|id| l.biome_properties(h, &id))
            .map_or(0.4, |b| b.downfall);
        Some(Climate {
            temperature,
            downfall,
        })
    })?;
    let time = l.day_time(h)?.rem_euclid(24000);
    let shade = !l.can_see_sky(h, pos)? || camp::covered(h, l, pos);
    let chest = LivingRef::new(a)
        .equipment(h, EquipmentSlot::Chest)
        .map(|s| s.item().id(h))
        .unwrap_or_default();
    let env = Exposure {
        climate,
        altitude: (pos[1] - l.sea_level(h)?) as f32,
        night: night_fraction(time),
        shade,
        rain: !shade && l.is_raining_at(h, pos)?,
        swimming: a.is_in_water(h)?,
        fire: camp::warm(h, l, pos),
        coat: chest == "civilization:fur_coat",
        cloak: rainproof(&chest),
    };
    Some(env.advance(last))
}

pub(super) fn tick(h: &mut dyn ServerHost, p: PlayerRef, l: LevelRef, now: i64) {
    let holder = Holder::Player(p.uuid());
    let last = BODY
        .get_existing(h.attachments(), holder)
        .ok()
        .flatten()
        .flatten();
    let next = sample(h, p, l, last.map_or(0, |r| r.value));
    if next.is_some_and(|r| r.chilled || (r.value >= HOT && r.cause == Cause::Sun)) {
        p.add_exhaustion(h, 0.025);
    }
    let chilled = next.is_some_and(|r| r.chilled);
    if last.is_some_and(|r| r.chilled) != chilled {
        let living = LivingRef::new(p.entity());
        let id = Identifier::parse(CHILL).unwrap();
        if chilled {
            let modifier =
                AttributeModifier::new(id, -0.08, AttributeOperation::AddMultipliedTotal);
            living.replace_attribute_modifier(h, SPEED, modifier, ModifierLifetime::Transient);
        } else {
            living.remove_attribute_modifier(h, SPEED, &id);
        }
    }
    if last != next {
        let _ = BODY.set(h.attachments(), holder, next);
    }
    // A client may have reloaded its level without the server changing its reading.
    if (last != next || (next.is_some() && now % 100 == 0))
        && let Some(tx) = DOWN.get()
    {
        let _ = tx.send(h, p, &next);
    }
}

// The experience level is a separate draw even when the bar is empty.
// Leave the locator and the mount's jump meter in control of their row.
pub fn status_layout(layout: &mut HudStatusLayout) {
    layout.show_experience_level = false;
    if layout.contextual_bar == ContextualBar::Experience {
        layout.contextual_bar = ContextualBar::Empty;
    }
}

// Ten 9px food sprites with an 8px stride end at centre + 91.
// Use the original five-pixel XP row, just above the hotbar.
const WIDTH: f32 = 9. + 9. * 8.;
const HEIGHT: f32 = 5.;
fn position([w, h]: [f32; 2]) -> [f32; 2] {
    [(w * 0.5).floor() + 91. - WIDTH, h - 29.]
}

fn marker(value: i32) -> f32 {
    let fraction = (value.clamp(-100, 100) + 100) as f32 / 200.;
    1. + (fraction * (WIDTH - 3.)).round()
}

pub fn hud(h: &dyn ClientHost, e: &mut GuiLayerPostEvent) {
    if e.layer != "minecraft:player_health"
        || !matches!(
            h.current_contextual_bar(),
            ContextualBar::Experience | ContextualBar::Empty
        )
    {
        return;
    }
    let Some(reading) = *DISPLAY.lock().unwrap() else {
        return;
    };
    draw(e.draw, reading.value);
}

fn draw(d: &mut dyn DrawContext, value: i32) {
    let [x, y] = position(d.size());
    const EDGE: u32 = 0xff161418;
    const STOPS: [u32; 5] = [0xff3176ef, 0xff67ccff, 0xfff6efd2, 0xffffac45, 0xffed3930];
    d.fill([x, y, WIDTH, HEIGHT], EDGE);
    // Interpolate across the coloured interior. Both halves meet at zero.
    let vertex = |i: usize, dy: f32| GuiVertex {
        pos: [x + 1. + (WIDTH - 2.) * i as f32 / 4., y + dy],
        argb: STOPS[i],
    };
    for i in 0..STOPS.len() - 1 {
        let a = vertex(i, 1.);
        let b = vertex(i + 1, 1.);
        let c = vertex(i + 1, HEIGHT - 1.);
        let d0 = vertex(i, HEIGHT - 1.);
        d.triangles(&[[a, b, c], [c, d0, a]]);
    }
    let pin = x + marker(value);
    d.fill([pin - 1., y, 3., HEIGHT], EDGE);
    d.fill([pin, y, 1., HEIGHT], 0xffffffff);

    // Anchor the number outside the right edge, leaving the centre free.
    let number = if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    };
    let ink = match value {
        ..=COLD => 0xff92d9ff,
        HOT.. => 0xffffa688,
        _ => 0xfffff8e6,
    };
    d.text_scaled(&number, [x + WIDTH + 2., y], ink, true, 2. / 3.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_only_the_experience_display() {
        use ContextualBar::*;
        for (bar, expected) in [
            (Experience, Empty),
            (Empty, Empty),
            (Locator, Locator),
            (JumpableVehicle, JumpableVehicle),
        ] {
            let mut rows = HudStatusLayout {
                vehicle_health_offset: -10,
                show_food_while_riding: true,
                air_vehicle_health_hearts: 10,
                contextual_bar: bar,
                show_experience_level: true,
            };
            let before = rows;
            status_layout(&mut rows);
            assert_eq!(
                rows,
                HudStatusLayout {
                    contextual_bar: expected,
                    show_experience_level: false,
                    ..before
                }
            );
        }
    }

    #[test]
    fn thermometer_follows_the_food_sprites_on_even_and_odd_screens() {
        for (width, height) in [(320, 180), (385, 257), (640, 360)] {
            let [x, y] = position([width as f32, height as f32]);
            let centre = (width / 2) as f32;
            assert_eq!(x, centre + 10.);
            assert_eq!(x + WIDTH, centre + 91.);
            assert_eq!(y, height as f32 - 29.);
            assert!(y + HEIGHT < height as f32 - 22.);
        }
        assert_eq!(marker(-100), 1.);
        assert_eq!(marker(0), 40.);
        assert_eq!(marker(100), 79.);
        for n in -100..100 {
            assert!(marker(n) <= marker(n + 1));
        }
    }

    fn outside(temperature: f32, downfall: f32) -> Exposure {
        Exposure {
            climate: Climate {
                temperature,
                downfall,
            },
            altitude: 0.,
            night: night_fraction(6000),
            shade: false,
            rain: false,
            swimming: false,
            fire: false,
            coat: false,
            cloak: false,
        }
    }

    #[test]
    fn noon_biomes_and_dry_nights_are_distinct() {
        let noon = [
            (0., 0.5),
            (0.25, 0.8),
            (0.7, 0.8),
            (0.8, 0.4),
            (0.95, 0.9),
            (2., 0.),
        ]
        .map(|(temp, rain)| outside(temp, rain).target().0);
        assert_eq!(noon, [-62, -36, -6, 0, 21, 84]);
        let mut desert = outside(2., 0.);
        desert.night = night_fraction(18000);
        assert_eq!(desert.target().0, -22);
        assert!(outside(0.95, 0.9).target().0 > outside(0.95, 0.4).target().0);
        for time in 0..24000 {
            assert!((night_fraction(time) - night_fraction(time + 1)).abs() < 0.001);
        }
    }

    #[test]
    fn climate_blends_across_negative_coordinates_and_unloaded_edges() {
        let at = |x| {
            Climate::around([x, 65., 4.], |[i, _, j]| {
                (j == 0).then_some(Climate {
                    temperature: if i < 0 { 0.2 } else { 1.4 },
                    downfall: if i < 0 { 1. } else { 0. },
                })
            })
            .unwrap()
        };
        assert!((at(-4.).temperature - 0.8).abs() < 0.001);
        assert_eq!(at(-4.).downfall, 0.5);
        assert!((at(-0.001).temperature - at(0.001).temperature).abs() < 0.001);
        for step in 0..200 {
            let t = step as f32 * 0.01;
            let a = outside(t, 0.4).target().0;
            let b = outside(t + 0.01, 0.4).target().0;
            assert!((0..=2).contains(&(b - a)));
        }
        let mut air = outside(0.8, 0.4);
        for height in 0..160 {
            air.altitude = height as f32;
            let before = air.target().0;
            air.altitude += 1.;
            assert!((0..=2).contains(&(before - air.target().0)));
        }
    }

    #[test]
    fn wet_nights_have_a_grace_period_and_quick_relief() {
        let mut env = outside(0.8, 0.4);
        env.night = 1.;
        env.rain = true;
        let mut value = 0;
        for _ in 0..27 {
            let r = env.advance(value);
            assert!(!r.chilled && r.trend < 0);
            value = r.value;
        }
        let cold = env.advance(value);
        assert!(cold.chilled);
        env.fire = true;
        let warming = env.advance(-80);
        assert!(!warming.chilled && warming.trend > 0 && warming.cause == Cause::Hearth);
        assert_eq!(warming.value, -72);
    }

    #[test]
    fn each_cloak_blocks_rain_but_not_immersion_or_altitude() {
        for item in ["civilization:grass_cloak", "civilization:bark_poncho"] {
            let mut env = outside(0.8, 0.4);
            env.night = 1.;
            env.rain = true;
            env.cloak = rainproof(item);
            assert!(env.target() == (-14, Cause::Cloak));
            assert!(!env.advance(-80).chilled);
            env.altitude = 97.;
            assert!(env.advance(-80).chilled);
            env.swimming = true;
            env.fire = true;
            assert!(env.target() == (-100, Cause::Water));
        }
    }

    #[test]
    fn shelter_reduces_exposure_and_fur_protects_against_dry_cold() {
        for (height, temp) in [(97., 0.8), (0., 0.), (97., 0.), (225., -0.75)] {
            let mut env = outside(temp, 0.4);
            env.altitude = height;
            let (cold, _) = env.target();
            assert!(cold <= COLD);
            env.shade = true;
            assert!(env.target().0 > cold);
            env.shade = false;
            env.coat = true;
            assert!(env.target().0 > COLD && env.target().1 == Cause::Coat);
            assert!(!env.advance(cold).chilled);
        }
        assert!(!rainproof("civilization:fur_coat"));
    }

    #[test]
    fn sun_and_shade_change_heat_gradually_without_a_speed_debuff() {
        let mut env = outside(2., 0.);
        let (hot, _) = env.target();
        assert!(hot >= HOT);
        let sun = env.advance(hot);
        assert!(!sun.chilled && sun.value >= HOT && sun.cause == Cause::Sun);
        env.coat = true;
        assert!(env.target().0 > hot);
        env.shade = true;
        let cool = env.advance(hot);
        assert!(cool.trend < 0 && cool.value < hot && cool.cause == Cause::Shade);
        env.swimming = true;
        assert!(env.target().0.abs() <= 1);
    }
}
