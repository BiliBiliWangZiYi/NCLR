//! The mod's JSON data: the Java codecs of `particle/`, `predicates/`, `override_system/` and
//! `resource/texture/palette/`. Ids are "namespace:path" strings; nothing here touches the engine.

use std::sync::Arc;

use serde_json::{Map, Value};

pub const MOD: &str = "eg_particle_interactions";

pub type Id = String;
pub type Result<T> = std::result::Result<T, String>;

/// `ModCodecs.IDENTIFIER`: no namespace means the mod's.
pub fn mod_id(s: &str) -> Id {
    match s.split_once(':') {
        Some(("", path)) => format!("{MOD}:{path}"),
        Some(_) => s.to_owned(),
        None => format!("{MOD}:{s}"),
    }
}

/// `Identifier.CODEC`: no namespace means `minecraft`.
pub fn mc_id(s: &str) -> Id {
    match s.split_once(':') {
        Some(("", path)) => format!("minecraft:{path}"),
        Some(_) => s.to_owned(),
        None => format!("minecraft:{s}"),
    }
}

/// The level random the value providers draw from.
pub trait Rand {
    fn float(&mut self) -> f32;
    /// `nextInt(bound)`, `bound` > 0.
    fn int(&mut self, bound: i32) -> i32;
}

fn obj<'a>(v: &'a Value, what: &str) -> Result<&'a Map<String, Value>> {
    v.as_object().ok_or_else(|| format!("{what} must be an object, got {v}"))
}

fn field<'a>(o: &'a Map<String, Value>, name: &str) -> Result<&'a Value> {
    o.get(name).ok_or_else(|| format!("missing field `{name}`"))
}

fn num(v: &Value) -> Result<f64> {
    v.as_f64().ok_or_else(|| format!("expected a number, got {v}"))
}

fn int(v: &Value) -> Result<i32> {
    num(v).map(|n| n as i32)
}

fn text(v: &Value) -> Result<&str> {
    v.as_str().ok_or_else(|| format!("expected a string, got {v}"))
}

fn list(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or_else(|| format!("expected a list, got {v}"))
}

fn opt<T>(o: &Map<String, Value>, name: &str, parse: impl FnOnce(&Value) -> Result<T>) -> Result<Option<T>> {
    o.get(name).map(|v| parse(v).map_err(|e| format!("{name}: {e}"))).transpose()
}

fn or<T>(o: &Map<String, Value>, name: &str, default: T, parse: impl FnOnce(&Value) -> Result<T>) -> Result<T> {
    Ok(opt(o, name, parse)?.unwrap_or(default))
}

fn boolean(v: &Value) -> Result<bool> {
    v.as_bool().ok_or_else(|| format!("expected true or false, got {v}"))
}

fn float(v: &Value) -> Result<f32> {
    num(v).map(|n| n as f32)
}

fn vec3(v: &Value) -> Result<[f64; 3]> {
    let l = list(v)?;
    if l.len() != 3 {
        return Err(format!("expected 3 numbers, got {v}"));
    }
    Ok([num(&l[0])?, num(&l[1])?, num(&l[2])?])
}

/// `ModCodecs.COMPACT_VECTOR3D` and `Vec3Component`: a list or one number for all three.
fn compact_vec3(v: &Value) -> Result<[f64; 3]> {
    match v.as_f64() {
        Some(n) => Ok([n; 3]),
        None => vec3(v),
    }
}

fn vec3f(v: &Value) -> Result<[f32; 3]> {
    vec3(v).map(|a| a.map(|c| c as f32))
}

fn range_f(v: &Value) -> Result<(f32, f32)> {
    let l = list(v)?;
    if l.len() != 2 {
        return Err(format!("a range is [min, max], got {v}"));
    }
    let (min, max) = (float(&l[0])?, float(&l[1])?);
    if min > max {
        return Err(format!("range min {min} is larger than max {max}"));
    }
    Ok((min, max))
}

/// `FloatRange.inRange`: the ends are outside.
pub fn in_range(r: (f32, f32), v: f32) -> bool {
    !(v <= r.0 || v >= r.1)
}

/// `RandomFloatProvider` and `RandomIntProvider`.
#[derive(Clone, Debug, PartialEq)]
pub struct Provider {
    range: Option<(f32, f32)>,
    values: Vec<f32>,
}

impl Provider {
    pub fn constant(v: f32) -> Self {
        Self { range: None, values: vec![v] }
    }
    pub fn between(min: f32, max: f32) -> Self {
        Self { range: Some((min, max)), values: Vec::new() }
    }
    fn parse(v: &Value) -> Result<Self> {
        if let Some(n) = v.as_f64() {
            return Ok(Self::constant(n as f32));
        }
        let o = obj(v, "a value provider")?;
        let range = opt(o, "range", range_f)?;
        let values = or(o, "values", Vec::new(), |v| list(v)?.iter().map(float).collect())?;
        if range.is_none() && values.is_empty() {
            return Err("a value provider needs `range` or `values`, or is one number".to_owned());
        }
        Ok(Self { range, values })
    }
    pub fn get(&self, r: &mut dyn Rand) -> f32 {
        if !self.values.is_empty() {
            return self.values[r.int(self.values.len() as i32) as usize];
        }
        let (min, max) = self.range.unwrap_or_default();
        if min == max {
            return max;
        }
        r.float() * (max - min) + min
    }
    pub fn get_int(&self, r: &mut dyn Rand) -> i32 {
        if !self.values.is_empty() {
            return self.values[r.int(self.values.len() as i32) as usize] as i32;
        }
        let (min, max) = self.range.unwrap_or_default();
        if min == max {
            return max as i32;
        }
        (r.float() * (max - min) + min).round() as i32
    }
}

/// `VelocityProvider`
#[derive(Clone, Debug)]
pub struct Velocity {
    pub relative: bool,
    pub value: [f64; 3],
}

impl Velocity {
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a velocity provider")?;
        let relative = or(o, "type", false, |v| Ok(text(v)? == "relative"))?;
        Ok(Self { relative, value: vec3(field(o, "value")?)? })
    }
    pub fn get(&self, velocity: [f64; 3]) -> [f64; 3] {
        if self.relative { std::array::from_fn(|i| velocity[i] * self.value[i]) } else { self.value }
    }
}

/// `FloatMathModifier` / `IntMathModifier`: `value / divide * multiply + add - subtract`.
#[derive(Clone, Debug)]
pub struct Modifier {
    pub divide: f32,
    pub multiply: f32,
    pub add: f32,
    pub subtract: f32,
    pub clamp: Option<(f32, f32)>,
}

impl Modifier {
    fn parse(o: &Map<String, Value>) -> Result<Self> {
        Ok(Self {
            divide: or(o, "divide", 1.0, float)?,
            multiply: or(o, "multiply", 1.0, float)?,
            add: or(o, "add", 0.0, float)?,
            subtract: or(o, "subtract", 0.0, float)?,
            clamp: opt(o, "clamp", range_f)?,
        })
    }
    pub fn apply(&self, v: f32) -> f32 {
        let m = v / self.divide * self.multiply + self.add - self.subtract;
        self.clamp.map_or(m, |(a, b)| m.clamp(a, b))
    }
    pub fn apply_int(&self, v: i32) -> i32 {
        let m = v / (self.divide as i32).max(1) * self.multiply as i32 + self.add as i32 - self.subtract as i32;
        self.clamp.map_or(m, |(a, b)| m.clamp(a as i32, b as i32))
    }
}

/// `Vector3dMathModifier` / `Vector3fMathModifier`
#[derive(Clone, Debug)]
pub struct VecModifier {
    pub divide: [f64; 3],
    pub multiply: [f64; 3],
    pub add: [f64; 3],
    pub subtract: [f64; 3],
    pub clamp: Option<[(f64, f64); 3]>,
}

impl VecModifier {
    fn parse(o: &Map<String, Value>) -> Result<Self> {
        Ok(Self {
            divide: or(o, "divide", [1.0; 3], vec3)?,
            multiply: or(o, "multiply", [1.0; 3], vec3)?,
            add: or(o, "add", [0.0; 3], vec3)?,
            subtract: or(o, "subtract", [0.0; 3], vec3)?,
            clamp: opt(o, "clamp", |v| {
                let l = list(v)?;
                if l.len() != 3 {
                    return Err("clamp needs 3 ranges".to_owned());
                }
                let mut out = [(0.0, 0.0); 3];
                for (i, r) in l.iter().enumerate() {
                    let r = range_f(r)?;
                    out[i] = (f64::from(r.0), f64::from(r.1));
                }
                Ok(out)
            })?,
        })
    }
    pub fn apply(&self, v: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| {
            let m = v[i] / self.divide[i] * self.multiply[i] + self.add[i] - self.subtract[i];
            self.clamp.map_or(m, |c| m.clamp(c[i].0, c[i].1))
        })
    }
}

/// `ColourCodecs.HEX_OR_ARGB_LIST_CODEC`: "#RRGGBB", "#AARRGGBB" or [a, r, g, b].
pub fn colour(v: &Value) -> Result<u32> {
    if let Some(s) = v.as_str() {
        let hex = s.strip_prefix('#').filter(|h| (h.len() == 6 || h.len() == 8) && h.chars().all(|c| c.is_ascii_hexdigit()));
        let hex = hex.ok_or_else(|| format!("invalid hexadecimal colour '{s}'"))?;
        let value = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        return Ok(if hex.len() == 6 { value | 0xff00_0000 } else { value });
    }
    let l = list(v)?;
    if l.len() != 4 {
        return Err(format!("invalid colour {v}: a list of 4 ints"));
    }
    let c: Vec<u32> = l.iter().map(|x| int(x).map(|i| i.clamp(0, 255) as u32)).collect::<Result<_>>()?;
    Ok(c[0] << 24 | c[1] << 16 | c[2] << 8 | c[3])
}

/// `LayerDefinition`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Cutout,
    Translucent,
    CutoutBackface,
    TranslucentBackface,
}

impl Layer {
    fn parse(v: &Value) -> Result<Self> {
        Ok(match text(v)? {
            "cutout" => Self::Cutout,
            "translucent" => Self::Translucent,
            "cutout_backface" => Self::CutoutBackface,
            "translucent_backface" => Self::TranslucentBackface,
            other => return Err(format!("unknown layer '{other}'")),
        })
    }
    pub fn translucent(self) -> bool {
        matches!(self, Self::Translucent | Self::TranslucentBackface)
    }
    pub fn backface(self) -> bool {
        matches!(self, Self::CutoutBackface | Self::TranslucentBackface)
    }
}

/// `SpriteCycleMode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cycle {
    RandomOnSpawn,
    RandomPerTick,
    Age,
}

/// `TextureConfig`
#[derive(Clone, Debug)]
pub enum Texture {
    Sprites { sprites: Vec<Id>, atlas: Id, cycle: Cycle, layer: Layer },
    Block { fallback: Vec<Id>, atlas: Id, layer: Layer },
    Fluid { fallback: Vec<Id>, atlas: Id, layer: Layer, flowing: bool },
}

pub const PARTICLE_ATLAS: &str = "minecraft:particles";

fn id_list(v: &Value) -> Result<Vec<Id>> {
    let out: Vec<Id> = list(v)?.iter().map(|s| text(s).map(mc_id)).collect::<Result<_>>()?;
    Ok(out)
}

fn flowing(v: &Value) -> Result<bool> {
    match text(v)? {
        "still" => Ok(false),
        "flowing" => Ok(true),
        other => Err(format!("unknown fluid sprite source '{other}'")),
    }
}

impl Texture {
    pub fn missing(name: &str) -> Self {
        Self::Sprites {
            sprites: vec![format!("{MOD}:{name}")],
            atlas: PARTICLE_ATLAS.to_owned(),
            cycle: Cycle::RandomOnSpawn,
            layer: Layer::Cutout,
        }
    }
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a texture config")?;
        let kind = o.get("type").and_then(Value::as_str).map(mod_id);
        let atlas = |name: &str| or(o, name, PARTICLE_ATLAS.to_owned(), |v| text(v).map(mc_id));
        let layer = or(o, "layer", Layer::Cutout, Layer::parse)?;
        let fallback = || or(o, "fallback_sprites", vec!["minecraft:missingno".to_owned()], id_list);
        Ok(match kind.as_deref().and_then(|k| k.strip_prefix("eg_particle_interactions:")) {
            Some("block_texture") => Self::Block { fallback: fallback()?, atlas: atlas("fallback_atlas")?, layer },
            Some("fluid_texture") => Self::Fluid {
                fallback: fallback()?,
                atlas: atlas("fallback_atlas")?,
                layer,
                flowing: or(o, "texture_type", false, flowing)?,
            },
            Some("sprites") | None => {
                let sprites = id_list(field(o, "sprites")?)?;
                if sprites.is_empty() {
                    return Err("`sprites` is empty".to_owned());
                }
                Self::Sprites {
                    sprites,
                    atlas: atlas("atlas")?,
                    cycle: or(o, "sprite_cycle_mode", Cycle::RandomOnSpawn, |v| {
                        Ok(match text(v)? {
                            "random_on_spawn" => Cycle::RandomOnSpawn,
                            "random_per_tick" => Cycle::RandomPerTick,
                            "age_cycle" => Cycle::Age,
                            other => return Err(format!("unknown sprite cycle mode '{other}'")),
                        })
                    })?,
                    layer,
                }
            }
            Some(other) => return Err(format!("unknown texture config type '{other}'")),
        })
    }
}

/// `ColourSource`
#[derive(Clone, Debug)]
pub enum Colour {
    Constant(u32),
    Variable { base: u32, variation: f32, uniform: bool },
    Multiply(Vec<Colour>),
    BlockTint { index: i32, fallback: u32 },
    FluidTint { index: i32, fallback: u32 },
    BlockTexture { index: i32, fallback: u32 },
    FluidTexture { flowing: bool, index: i32, fallback: u32 },
    Redstone { fallback_power: i32 },
}

impl Colour {
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a colour source")?;
        let kind = mod_id(text(field(o, "type")?)?);
        let fallback = || or(o, "fallback", 0xffff_ffff, colour);
        let index = |d: i32| {
            or(o, "tint_index", d, |v| {
                let i = int(v)?;
                if i < 0 { Err("tint_index must not be negative".to_owned()) } else { Ok(i) }
            })
        };
        Ok(match kind.strip_prefix("eg_particle_interactions:").unwrap_or("") {
            "constant" => Self::Constant(colour(field(o, "value")?)?),
            "variable" => Self::Variable {
                base: colour(field(o, "base_colour")?)?,
                variation: float(field(o, "variation")?)?,
                uniform: or(o, "uniform", true, boolean)?,
            },
            "multiply" => Self::Multiply(list(field(o, "colours")?)?.iter().map(Self::parse).collect::<Result<_>>()?),
            "block_tint" => Self::BlockTint { index: index(0)?, fallback: fallback()? },
            "fluid_tint" => Self::FluidTint { index: index(0)?, fallback: fallback()? },
            "block_texture" => Self::BlockTexture { index: index(-1)?, fallback: fallback()? },
            "fluid_texture" => Self::FluidTexture {
                flowing: or(o, "texture_type", false, flowing)?,
                index: index(-1)?,
                fallback: fallback()?,
            },
            "redstone_power" => Self::Redstone { fallback_power: or(o, "fallback_power", 15, int)? },
            _ => return Err(format!("unknown colour source '{kind}'")),
        })
    }
}

/// `UVProvider`
#[derive(Clone, Debug)]
pub enum Uv {
    Simple([f32; 4]),
    Random { scale: f32 },
}

impl Uv {
    fn coords(v: &Value) -> Result<[f32; 4]> {
        let l = list(v)?;
        if l.len() != 4 {
            return Err("uv coordinates are [u0, v0, u1, v1]".to_owned());
        }
        Ok([float(&l[0])?, float(&l[1])?, float(&l[2])?, float(&l[3])?])
    }
    fn parse(v: &Value) -> Result<Self> {
        if v.is_array() {
            return Self::coords(v).map(Self::Simple);
        }
        let o = obj(v, "a uv provider")?;
        Ok(match mod_id(text(field(o, "type")?)?).strip_prefix("eg_particle_interactions:").unwrap_or("") {
            "simple" => Self::Simple(Self::coords(field(o, "coordinates")?)?),
            "random_within_sprite" => Self::Random { scale: or(o, "scale", 1.0, float)? },
            other => return Err(format!("unknown uv provider '{other}'")),
        })
    }
}

/// `CustomFacingCameraMode.RotationComponent`
#[derive(Clone, Copy, Debug)]
pub enum Angle {
    Degrees(f32),
    CameraPitch,
    CameraYaw,
    PointPitch,
    PointYaw,
}

fn angle(v: &Value) -> Result<Angle> {
    if let Some(n) = v.as_f64() {
        return Ok(Angle::Degrees(n as f32));
    }
    Ok(match text(v)? {
        "camera_pitch" => Angle::CameraPitch,
        "camera_yaw" => Angle::CameraYaw,
        "point_towards_camera_pitch" => Angle::PointPitch,
        "point_towards_camera_yaw" => Angle::PointYaw,
        other => return Err(format!("Invalid variable '{other}'.")),
    })
}

/// `SpinConfig`
#[derive(Clone, Debug)]
pub struct Spin {
    pub rotation: Provider,
    pub speed: Provider,
    pub max_speed: Provider,
    pub acceleration: Provider,
}

impl Spin {
    pub fn none() -> Self {
        let zero = Provider::between(0.0, 0.0);
        Self { rotation: zero.clone(), speed: zero.clone(), max_speed: zero.clone(), acceleration: zero }
    }
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a spin config")?;
        let zero = || Provider::between(0.0, 0.0);
        Ok(Self {
            rotation: or(o, "initial_rotation", zero(), Provider::parse)?,
            speed: or(o, "starting_speed", zero(), Provider::parse)?,
            max_speed: or(o, "max_speed", Provider::between(1.0, 1.0), Provider::parse)?,
            acceleration: or(o, "acceleration", zero(), Provider::parse)?,
        })
    }
}

/// `ParticleAppearance`
#[derive(Clone, Debug)]
pub struct Appearance {
    pub texture: Texture,
    pub colour: Colour,
    pub light_emission: i32,
    pub spin: Spin,
    pub scale: Provider,
    pub model_offset: [f32; 3],
    pub uv: Uv,
    /// (pitch, yaw) of `facing_camera_mode`.
    pub facing: (Angle, Angle),
    pub events: Arc<Vec<Event>>,
}

impl Appearance {
    pub fn missing(name: &str) -> Self {
        Self {
            texture: Texture::missing(name),
            colour: Colour::Constant(0xffff_ffff),
            light_emission: 0,
            spin: Spin::none(),
            scale: Provider::constant(3.0),
            model_offset: [0.0; 3],
            uv: Uv::Simple([0.0, 0.0, 1.0, 1.0]),
            facing: (Angle::CameraPitch, Angle::CameraYaw),
            events: Arc::default(),
        }
    }
    pub fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a particle appearance")?;
        let mut a = Self::missing("missing_appearance");
        if let Some(t) = opt(o, "texture_config", Texture::parse)? {
            a.texture = t;
        }
        if let Some(c) = opt(o, "colour", Colour::parse)? {
            a.colour = c;
        }
        a.light_emission = or(o, "light_emission", 0, |v| {
            let i = int(v)?;
            if (0..=15).contains(&i) { Ok(i) } else { Err("must be 0 to 15".to_owned()) }
        })?;
        if let Some(s) = opt(o, "spin_config", Spin::parse)? {
            a.spin = s;
        }
        if let Some(s) = opt(o, "scale", Provider::parse)? {
            a.scale = s;
        }
        a.model_offset = or(o, "model_offset", [0.0; 3], vec3f)?;
        if let Some(uv) = opt(o, "uv", Uv::parse)? {
            a.uv = uv;
        }
        if let Some(facing) = o.get("facing_camera_mode") {
            let f = obj(facing, "facing_camera_mode")?;
            a.facing = (or(f, "pitch", Angle::Degrees(0.0), angle)?, or(f, "yaw", Angle::Degrees(0.0), angle)?);
        }
        a.events = Arc::new(or(o, "events", Vec::new(), events)?);
        Ok(a)
    }
}

/// An appearance by id (`appearances/`), or written in place.
#[derive(Clone, Debug)]
pub enum AppearanceRef {
    Id(Id),
    Inline(Arc<Appearance>),
}

impl AppearanceRef {
    fn parse(v: &Value) -> Result<Self> {
        match v.as_str() {
            Some(s) => Ok(Self::Id(mod_id(s))),
            None => Appearance::parse(v).map(|a| Self::Inline(Arc::new(a))),
        }
    }
}

/// `ParticleEventType`
#[derive(Clone, Debug)]
pub enum Trigger {
    Tick,
    OnGround { oneshot: bool },
    InAir { oneshot: bool },
    OnBounce,
    OnSpawn,
    InFluid { oneshot: bool, min_age: i32, predicate: Option<FluidPredicate> },
    ExitedFluid { predicate: Option<FluidPredicate> },
    AfterTicks { oneshot: bool, ticks: i32 },
    AfterLifetime { oneshot: bool, percent: f32 },
    Random { chance: f32, range: (f32, f32) },
}

impl Trigger {
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a trigger")?;
        let kind = mod_id(text(field(o, "type")?)?);
        let oneshot = || or(o, "oneshot", true, boolean);
        let predicate = || opt(o, "fluid_predicate", FluidPredicate::parse);
        Ok(match kind.strip_prefix("eg_particle_interactions:").unwrap_or("") {
            "tick" => Self::Tick,
            "on_ground" => Self::OnGround { oneshot: oneshot()? },
            "in_air" => Self::InAir { oneshot: oneshot()? },
            "on_bounce" => Self::OnBounce,
            "on_spawn" => Self::OnSpawn,
            "in_fluid" => Self::InFluid {
                oneshot: oneshot()?,
                min_age: or(o, "minimum_particle_age", 0, int)?,
                predicate: predicate()?,
            },
            "exited_fluid" => Self::ExitedFluid { predicate: predicate()? },
            "after_ticks" => Self::AfterTicks { oneshot: oneshot()?, ticks: int(field(o, "ticks")?)? },
            "after_lifetime_percent" => {
                Self::AfterLifetime { oneshot: oneshot()?, percent: float(field(o, "lifetime_percentage")?)? }
            }
            "random_chance" => Self::Random {
                chance: float(field(o, "chance")?)?,
                range: or(o, "lifetime_percentage_range", (0.0, 1.0), range_f)?,
            },
            _ => return Err(format!("unknown trigger '{kind}'")),
        })
    }
}

/// `AgeBasedFieldSet`
#[derive(Clone, Copy, Debug)]
pub struct AgeSet {
    pub multiplier: f32,
    pub use_initial: bool,
    pub range: (f32, f32),
}

impl AgeSet {
    /// The value to set at this age, or `None` outside the range.
    pub fn value(&self, age: f32, initial: f32) -> Option<f32> {
        if !in_range(self.range, age) {
            return None;
        }
        let along = (age.clamp(self.range.0, self.range.1) - self.range.0) / (self.range.1 - self.range.0);
        let mut v = 1.0 - along;
        if self.use_initial {
            v *= initial;
        }
        Some(v * self.multiplier)
    }
}

/// `EventAction`
#[derive(Clone, Debug)]
pub enum Action {
    Gravity(Modifier),
    Velocity(VecModifier),
    Spawn { emitter: Box<Emitter>, velocity: Velocity, offset: [f64; 3] },
    Lifetime(Modifier),
    Kill,
    SetAppearance(AppearanceRef),
    Scale(Modifier),
    ModelOffset(VecModifier),
    SetModelOffset([f32; 3]),
    LightEmission(Modifier),
    AgeScale(AgeSet),
    AgeLight(AgeSet),
    AgeAlpha(AgeSet),
    SetUv(Uv),
}

impl Action {
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "an action")?;
        let kind = mod_id(text(field(o, "type")?)?);
        let age = || -> Result<AgeSet> {
            Ok(AgeSet {
                multiplier: or(o, "multiplier", 1.0, float)?,
                use_initial: or(o, "use_initial_value", true, boolean)?,
                range: range_f(field(o, "lifetime_percentage_range")?)?,
            })
        };
        Ok(match kind.strip_prefix("eg_particle_interactions:").unwrap_or("") {
            "modify_gravity" => Self::Gravity(Modifier::parse(o)?),
            "modify_velocity" => Self::Velocity(VecModifier::parse(o)?),
            "spawn_particle" => Self::Spawn {
                emitter: Box::new(Emitter::parse(field(o, "emitter")?)?),
                velocity: Velocity::parse(field(o, "velocity_provider")?)?,
                offset: or(o, "pos_offset", [0.0; 3], vec3)?,
            },
            "modify_lifetime" => Self::Lifetime(Modifier::parse(o)?),
            "kill" => Self::Kill,
            "set_appearance" => Self::SetAppearance(AppearanceRef::parse(field(o, "appearance")?)?),
            "modify_scale" => Self::Scale(Modifier::parse(o)?),
            "modify_model_offset" => Self::ModelOffset(VecModifier::parse(o)?),
            "set_model_offset" => Self::SetModelOffset(vec3f(field(o, "value")?)?),
            "modify_light_emission" => Self::LightEmission(Modifier::parse(o)?),
            "age_based_scale" => Self::AgeScale(age()?),
            "age_based_light_emission" => Self::AgeLight(age()?),
            "age_based_alpha" => Self::AgeAlpha(age()?),
            "set_uv" => Self::SetUv(Uv::parse(field(o, "uv")?)?),
            _ => return Err(format!("unknown action '{kind}'")),
        })
    }
}

#[derive(Clone, Debug)]
pub struct Event {
    pub trigger: Trigger,
    pub action: Action,
}

fn events(v: &Value) -> Result<Vec<Event>> {
    list(v)?
        .iter()
        .map(|e| {
            let o = obj(e, "an event")?;
            Ok(Event { trigger: Trigger::parse(field(o, "trigger")?)?, action: Action::parse(field(o, "action")?)? })
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct Wind {
    pub swirl: Option<(Provider, Provider)>,
    pub flow: [f32; 3],
    pub max_flow: [f32; 3],
}

/// One component in a map: absent, removed with "!name", or set.
pub type Component<T> = Option<Option<T>>;

macro_rules! components {
    ($($field:ident : $ty:ty = $key:literal => $parse:expr),+ $(,)?) => {
        /// `ParticleComponentMap`
        #[derive(Clone, Debug, Default)]
        pub struct Components {
            $(pub $field: Component<$ty>,)+
        }

        impl Components {
            pub fn parse(v: &Value) -> Result<Self> {
                let mut out = Self::default();
                for (key, value) in obj(v, "components")? {
                    let (remove, name) = match key.strip_prefix('!') {
                        Some(n) => (true, mod_id(n)),
                        None => (false, mod_id(key)),
                    };
                    match name.strip_prefix("eg_particle_interactions:").unwrap_or("") {
                        $($key => {
                            out.$field = Some(if remove {
                                None
                            } else {
                                Some($parse(value).map_err(|e: String| format!("{key}: {e}"))?)
                            });
                        })+
                        _ => return Err(format!("unknown particle component '{key}'")),
                    }
                }
                Ok(out)
            }
            /// `Builder.combine`: `self` is the defaults.
            pub fn with(&self, custom: &Self) -> Self {
                Self { $($field: custom.$field.clone().or_else(|| self.$field.clone()),)+ }
            }
        }
    };
}

components! {
    gravity: Provider = "gravity/initial" => Provider::parse,
    gravity_decay: Provider = "gravity/decay" => Provider::parse,
    lifetime: Provider = "lifetime" => Provider::parse,
    velocity_randomness: [f64; 3] = "velocity/initial_randomness" => compact_vec3,
    velocity_decay: [f64; 3] = "velocity/decay" => compact_vec3,
    buoyancy: Provider = "physics/buoyancy" => Provider::parse,
    collision_size: Provider = "physics/collision_size" => Provider::parse,
    friction: Provider = "physics/friction" => Provider::parse,
    bounciness: Provider = "physics/bounciness" => Provider::parse,
    bounciness_decay: Provider = "physics/bounciness_decay" => Provider::parse,
    bypass_collision: bool = "physics/bypass_collision_check" => boolean,
    wind: Wind = "physics/wind_config" => wind,
    intangible: (bool, bool) = "physics/intangible_layers" => intangible,
    appearance: AppearanceRef = "appearance" => AppearanceRef::parse,
    events: Arc<Vec<Event>> = "events" => |v| events(v).map(Arc::new),
}

fn wind(v: &Value) -> Result<Wind> {
    let o = obj(v, "wind_config")?;
    Ok(Wind {
        swirl: opt(o, "swirl", |s| {
            let s = obj(s, "swirl")?;
            Ok((Provider::parse(field(s, "period")?)?, Provider::parse(field(s, "strength")?)?))
        })?,
        flow: or(o, "flow_acceleration", [0.0; 3], vec3f)?,
        max_flow: or(o, "max_flow_speed", [0.0; 3], vec3f)?,
    })
}

fn intangible(v: &Value) -> Result<(bool, bool)> {
    let o = obj(v, "intangible_layers")?;
    Ok((or(o, "terrain", false, boolean)?, or(o, "fluids", false, boolean)?))
}

/// `ParticleBehaviours`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behaviour {
    Simple,
    SparkShape,
    ShatterShape,
}

/// `ParticleDefinition`
#[derive(Clone, Debug)]
pub struct Definition {
    pub components: Components,
    pub behaviour: Behaviour,
}

impl Definition {
    pub fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a particle definition")?;
        Ok(Self {
            components: or(o, "components", Components::default(), Components::parse)?,
            behaviour: or(o, "behaviour", Behaviour::Simple, |v| {
                Ok(match mod_id(text(v)?).strip_prefix("eg_particle_interactions:").unwrap_or("") {
                    "simple" => Behaviour::Simple,
                    "spark_shape" => Behaviour::SparkShape,
                    "shatter_shape" => Behaviour::ShatterShape,
                    _ => return Err(format!("unknown particle behaviour {v}")),
                })
            })?,
        })
    }
}

#[derive(Clone, Debug)]
pub enum DefinitionRef {
    Id(Id),
    Inline(Arc<Definition>),
}

/// `PIParticleOptions`: the built-in particle types (`ParticleTypesRegistry`).
#[derive(Clone, Debug)]
pub enum Special {
    /// "distribution_emitter" and "arc_emitter": their options are read where they spawn.
    Distribution(Arc<Value>),
    Arc(Arc<Value>),
    BlockCrack(Components),
    Block(Components),
    DustPillar(Components),
    FallingDust(Components),
}

/// `Emitter`
#[derive(Clone, Debug)]
pub enum Emitter {
    Empty,
    /// The vanilla particle's options, as written.
    Vanilla { multiplier: [f64; 3], offset: [f64; 3], particle: Arc<Value> },
    Special { multiplier: [f64; 3], offset: [f64; 3], particle: Box<Special> },
    Mod { multiplier: [f64; 3], offset: [f64; 3], particle: DefinitionRef, components: Box<Components> },
    Random(Vec<(Emitter, i32)>),
}

impl Emitter {
    pub fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "an emitter")?;
        let kind = mod_id(text(field(o, "type")?)?);
        let multiplier = || or(o, "velocity_multiplier", [1.0; 3], compact_vec3);
        let offset = || or(o, "position_offset", [0.0; 3], vec3);
        Ok(match kind.strip_prefix("eg_particle_interactions:").unwrap_or("") {
            "empty" => Self::Empty,
            "vanilla" => Self::Vanilla {
                multiplier: multiplier()?,
                offset: offset()?,
                particle: Arc::new(field(o, "particle")?.clone()),
            },
            "special_particle" => Self::Special {
                multiplier: multiplier()?,
                offset: offset()?,
                particle: Box::new(special(field(o, "particle")?)?),
            },
            "particle_interactions" => {
                let particle = field(o, "particle")?;
                Self::Mod {
                    multiplier: multiplier()?,
                    offset: offset()?,
                    particle: match particle.as_str() {
                        Some(s) => DefinitionRef::Id(mod_id(s)),
                        None => DefinitionRef::Inline(Arc::new(Definition::parse(particle)?)),
                    },
                    components: Box::new(or(o, "components", Components::default(), Components::parse)?),
                }
            }
            "random" => Self::Random(
                list(field(o, "emitters")?)?
                    .iter()
                    .map(|e| {
                        let e = obj(e, "a weighted emitter")?;
                        Ok((Self::parse(field(e, "emitter")?)?, int(field(e, "weight")?)?))
                    })
                    .collect::<Result<_>>()?,
            ),
            _ => return Err(format!("unknown emitter '{kind}'")),
        })
    }
}

fn special(v: &Value) -> Result<Special> {
    let o = obj(v, "a particle")?;
    let kind = mod_id(text(field(o, "type")?)?);
    let components = || or(o, "components", Components::default(), Components::parse);
    Ok(match kind.strip_prefix("eg_particle_interactions:").unwrap_or("") {
        "distribution_emitter" => Special::Distribution(Arc::new(v.clone())),
        "arc_emitter" => Special::Arc(Arc::new(v.clone())),
        "block_crack" => Special::BlockCrack(components()?),
        "block" => Special::Block(components()?),
        "dust_pillar" => Special::DustPillar(components()?),
        "falling_dust" => Special::FallingDust(components()?),
        _ => return Err(format!("Unregistered particle type '{kind}'")),
    })
}

/// `ObjectOrTagLocation`
#[derive(Clone, Debug)]
pub struct Location {
    pub id: Id,
    pub tag: bool,
}

impl Location {
    fn parse(v: &Value) -> Result<Self> {
        let s = text(v)?;
        Ok(Self { id: mc_id(&s.replace('#', "")), tag: s.starts_with('#') })
    }
}

fn locations(v: &Value) -> Result<Vec<Location>> {
    list(v)?.iter().map(Location::parse).collect()
}

/// `StatePropertiesPredicate`: every named property must match.
#[derive(Clone, Debug, Default)]
pub struct Properties(pub Vec<(String, PropertyMatch)>);

#[derive(Clone, Debug)]
pub enum PropertyMatch {
    Exact(String),
    Range(Option<String>, Option<String>),
}

fn scalar(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_owned)
}

impl Properties {
    fn parse(v: &Value) -> Result<Self> {
        Ok(Self(
            obj(v, "properties")?
                .iter()
                .map(|(k, v)| {
                    let m = match v.as_object() {
                        Some(o) => PropertyMatch::Range(o.get("min").map(scalar), o.get("max").map(scalar)),
                        None => PropertyMatch::Exact(scalar(v)),
                    };
                    (k.clone(), m)
                })
                .collect(),
        ))
    }
    /// `value` gives a property of the state by name; integer properties compare as numbers.
    pub fn matches<'a>(&self, value: impl Fn(&str) -> Option<&'a str>) -> bool {
        self.0.iter().all(|(name, wanted)| {
            let Some(have) = value(name) else { return false };
            let le = |a: &str, b: &str| match (a.parse::<i64>(), b.parse::<i64>()) {
                (Ok(a), Ok(b)) => a <= b,
                _ => a <= b,
            };
            match wanted {
                PropertyMatch::Exact(w) => have == w,
                PropertyMatch::Range(min, max) => {
                    min.as_deref().is_none_or(|m| le(m, have)) && max.as_deref().is_none_or(|m| le(have, m))
                }
            }
        })
    }
}

/// `BlockStatePredicate` / `FluidStatePredicate`
#[derive(Clone, Debug)]
pub struct StatePredicate {
    pub id: Option<Id>,
    pub properties: Properties,
}

impl StatePredicate {
    fn parse(v: &Value, key: &str) -> Result<Self> {
        let o = obj(v, "a state predicate")?;
        Ok(Self {
            id: opt(o, key, |v| text(v).map(mc_id))?,
            properties: or(o, "properties", Properties::default(), Properties::parse)?,
        })
    }
}

/// A list by id (`lists/…`), or written in place.
#[derive(Clone, Debug)]
pub enum ListRef {
    Id(Id),
    Inline(Vec<Location>),
}

impl ListRef {
    pub fn parse(v: &Value) -> Result<Self> {
        match v.as_str() {
            Some(s) => Ok(Self::Id(mod_id(s))),
            None => locations(v).map(Self::Inline),
        }
    }
}

/// One `lists/<kind>/*.json` file; `block_states` is for block lists only.
#[derive(Clone, Debug, Default)]
pub struct ObjectList {
    pub entries: Vec<Location>,
    pub states: Vec<StatePredicate>,
}

impl ObjectList {
    /// `combine`: add a file of the pack stack. `kind` is "blocks", "fluids", "biomes" or "entities".
    pub fn add_file(&mut self, v: &Value, kind: &str) -> Result<()> {
        let o = obj(v, "a list")?;
        let added = or(o, kind, Vec::new(), locations)?;
        let removed = or(o, &format!("remove_{kind}"), Vec::new(), locations)?;
        self.entries.extend(added);
        for r in removed {
            // `ObjectOrTagLocation.equals` compares the id only.
            if let Some(i) = self.entries.iter().position(|e| e.id == r.id) {
                self.entries.remove(i);
            }
        }
        if kind == "blocks" {
            let states = or(o, "block_states", Vec::new(), |v| {
                list(v)?.iter().map(|s| StatePredicate::parse(s, "block")).collect()
            })?;
            self.states.extend(states);
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum BlockPredicate {
    List(ListRef),
    State(StatePredicate),
}

#[derive(Clone, Debug)]
pub enum FluidPredicate {
    List(ListRef),
    State(StatePredicate),
}

#[derive(Clone, Debug)]
pub enum NamedPredicate {
    List(ListRef),
    Single(Id),
}

fn predicate_kind(o: &Map<String, Value>) -> Result<String> {
    Ok(mod_id(text(field(o, "type")?)?).replace("eg_particle_interactions:", ""))
}

impl BlockPredicate {
    pub fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a block predicate")?;
        Ok(match predicate_kind(o)?.as_str() {
            "list" => Self::List(ListRef::parse(field(o, "blocks")?)?),
            "block_state" => Self::State(StatePredicate::parse(v, "block")?),
            other => return Err(format!("unknown block predicate '{other}'")),
        })
    }
}

impl FluidPredicate {
    pub fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a fluid predicate")?;
        Ok(match predicate_kind(o)?.as_str() {
            "list" => Self::List(ListRef::parse(field(o, "fluids")?)?),
            "fluid_state" => Self::State(StatePredicate::parse(v, "fluid")?),
            other => return Err(format!("unknown fluid predicate '{other}'")),
        })
    }
}

impl NamedPredicate {
    /// Biome ("biome") and entity ("entity") predicates.
    pub fn parse(v: &Value, what: &str) -> Result<Self> {
        let o = obj(v, "a predicate")?;
        Ok(match predicate_kind(o)?.as_str() {
            "list" => {
                let name = if what == "biome" { "biomes" } else { "entities" };
                Self::List(ListRef::parse(field(o, name)?)?)
            }
            k if k == format!("single_{what}") => Self::Single(mc_id(text(field(o, what)?)?)),
            other => return Err(format!("unknown {what} predicate '{other}'")),
        })
    }
}

/// `EmitterCondition`
#[derive(Clone, Debug)]
pub enum Condition {
    Block { offset: [i32; 3], predicate: BlockPredicate },
    Fluid { offset: [i32; 3], predicate: FluidPredicate },
    Biome { offset: [i32; 3], predicate: NamedPredicate },
    Entity { offset: [i32; 3], predicate: NamedPredicate },
    Light { offset: [i32; 3], sky: (i32, i32), block: (i32, i32) },
    RawLight { offset: [i32; 3], min: i32, max: i32 },
    And(Vec<Condition>),
    Or(Vec<Condition>),
    Not(Box<Condition>),
}

fn vec3i(v: &Value) -> Result<[i32; 3]> {
    vec3(v).map(|a| a.map(|c| c as i32))
}

impl Condition {
    fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a condition")?;
        let kind = predicate_kind(o)?;
        let offset = or(o, "pos_offset", [0; 3], vec3i)?;
        let many = || -> Result<Vec<Self>> { list(field(o, "conditions")?)?.iter().map(Self::parse).collect() };
        let light = |name: &str| {
            or(o, name, (0, 15), |v| {
                let r = obj(v, "a light range")?;
                Ok((int(field(r, "min")?)?, int(field(r, "max")?)?))
            })
        };
        Ok(match kind.as_str() {
            "block" => Self::Block { offset, predicate: BlockPredicate::parse(field(o, "predicate")?)? },
            "fluid" => Self::Fluid { offset, predicate: FluidPredicate::parse(field(o, "predicate")?)? },
            "biome" => Self::Biome { offset, predicate: NamedPredicate::parse(field(o, "predicate")?, "biome")? },
            "entity" => Self::Entity { offset, predicate: NamedPredicate::parse(field(o, "predicate")?, "entity")? },
            "light_level" => Self::Light { offset, sky: light("sky")?, block: light("block")? },
            "raw_light" => Self::RawLight { offset, min: int(field(o, "min")?)?, max: int(field(o, "max")?)? },
            "logic/and" => Self::And(many()?),
            "logic/or" => Self::Or(many()?),
            "logic/not" => Self::Not(Box::new(Self::parse(field(o, "condition")?)?)),
            other => return Err(format!("unknown emitter condition '{other}'")),
        })
    }
}

/// `EmitterRule`: it matches when any one of its conditions does.
#[derive(Clone, Debug)]
pub struct Rule {
    pub conditions: Vec<Condition>,
    pub emitter: Emitter,
}

/// `EmitterRuleSet`
#[derive(Clone, Debug)]
pub struct RuleSet {
    pub rules: Vec<Rule>,
    pub fallback: Emitter,
}

impl Default for RuleSet {
    fn default() -> Self {
        Self { rules: Vec::new(), fallback: Emitter::Empty }
    }
}

impl RuleSet {
    /// `combineFiles`: add a file of the pack stack.
    pub fn add_file(&mut self, v: &Value) -> Result<()> {
        let o = obj(v, "an emitter rule file")?;
        let rules: Vec<Rule> = or(o, "rules", Vec::new(), |v| {
            list(v)?
                .iter()
                .map(|r| {
                    let r = obj(r, "a rule")?;
                    Ok(Rule {
                        conditions: or(r, "conditions", Vec::new(), |v| list(v)?.iter().map(Condition::parse).collect())?,
                        emitter: or(r, "emitter", Emitter::Empty, Emitter::parse)?,
                    })
                })
                .collect()
        })?;
        let fallback = Emitter::parse(field(o, "fallback_emitter")?)?;
        self.rules.extend(rules);
        if !matches!(fallback, Emitter::Empty) {
            self.fallback = fallback;
        }
        Ok(())
    }
    pub fn parse(v: &Value) -> Result<Self> {
        let mut set = Self::default();
        set.add_file(v)?;
        Ok(set)
    }
}

/// `ParticleOverride`'s value for one origin: a rule set by id, a rule set, or a bare emitter.
#[derive(Clone, Debug)]
pub enum RulesRef {
    Id(Id),
    Inline(Arc<RuleSet>),
}

impl RulesRef {
    fn parse(v: &Value) -> Result<Self> {
        if let Some(s) = v.as_str() {
            return Ok(Self::Id(mod_id(s)));
        }
        match RuleSet::parse(v) {
            Ok(set) => Ok(Self::Inline(Arc::new(set))),
            Err(set_error) => Emitter::parse(v)
                .map(|fallback| Self::Inline(Arc::new(RuleSet { rules: Vec::new(), fallback })))
                .map_err(|e| format!("{set_error}; {e}")),
        }
    }
}

/// `ParticleOverride`: the rules for each `ParticleOrigin`.
#[derive(Clone, Debug, Default)]
pub struct Override(pub Vec<(Id, RulesRef)>);

impl Override {
    pub fn parse(v: &Value) -> Result<Self> {
        let o = obj(v, "a particle override")?;
        Ok(Self(
            obj(field(o, "emitters")?, "emitters")?
                .iter()
                .map(|(origin, rules)| Ok((origin_id(origin), RulesRef::parse(rules).map_err(|e| format!("{origin}: {e}"))?)))
                .collect::<Result<_>>()?,
        ))
    }
    /// The rules for `origin`, or else the default origin's.
    pub fn rules(&self, origin: &str) -> Option<&RulesRef> {
        let find = |name: &str| self.0.iter().find(|(o, _)| o.strip_prefix("eg_particle_interactions:") == Some(name));
        find(origin).or_else(|| find("default")).map(|(_, r)| r)
    }
}

/// `ParticleOrigin`: the registered ids; anything else is the dummy origin.
pub const ORIGINS: [&str; 19] = [
    "default",
    "block/placed",
    "block/broken",
    "block/brushed",
    "block/stripped",
    "block/tilled",
    "block/flattened",
    "block/crack",
    "block/falling_block_landed",
    "block/falling_block_falling",
    "block/falling_block_unstable",
    "block/ambient_leaves",
    "block/redstone_interacted_with",
    "block/walked_through",
    "block/generic",
    "block/sprinted_on",
    "block/mace_smash",
    "block/sulfur_cube_consumed",
    "fluid/placed",
];
pub const MORE_ORIGINS: [&str; 3] = ["fluid/water/entity_entered", "fluid/water/entity_entered_bubbles", "item/generic"];

fn origin_id(s: &str) -> Id {
    let id = mod_id(s);
    let known = id
        .strip_prefix("eg_particle_interactions:")
        .is_some_and(|p| ORIGINS.contains(&p) || MORE_ORIGINS.contains(&p));
    if known { id } else { format!("{MOD}:dummy") }
}

/// What an override rule tests: a block or a fluid state.
#[derive(Clone, Debug)]
pub enum ObjectPredicate {
    Block(BlockPredicate),
    Fluid(FluidPredicate),
}

/// `OverrideRuleFile`
#[derive(Clone, Debug, Default)]
pub struct OverrideRule {
    pub override_id: Id,
    pub weights: Vec<(Id, i32, Vec<ObjectPredicate>)>,
    pub exclusions: Vec<(Id, Vec<ObjectPredicate>)>,
}

impl OverrideRule {
    /// Add a file of the pack stack (`appendRules`). `fluid` picks the predicate kind.
    pub fn add_file(&mut self, v: &Value, fluid: bool) -> Result<()> {
        let o = obj(v, "an override rule file")?;
        let predicate = |v: &Value| {
            if fluid {
                FluidPredicate::parse(v).map(ObjectPredicate::Fluid)
            } else {
                BlockPredicate::parse(v).map(ObjectPredicate::Block)
            }
        };
        let name = if fluid { "fluid_predicate" } else { "block_predicate" };
        let mut weights = Vec::new();
        if let Some(map) = o.get("weights") {
            for (origin, sections) in obj(map, "weights")? {
                for section in list(sections)? {
                    let section = obj(section, "a weights section")?;
                    let predicates = field(section, name)?;
                    let predicates = match predicates.as_array() {
                        Some(l) => l.iter().map(predicate).collect::<Result<Vec<_>>>()?,
                        None => vec![predicate(predicates)?],
                    };
                    weights.push((origin_id(origin), int(field(section, "weight")?)?, predicates));
                }
            }
        }
        let mut exclusions = Vec::new();
        if let Some(map) = o.get("exclusions") {
            for (origin, predicates) in obj(map, "exclusions")? {
                let predicates = list(predicates)?.iter().map(predicate).collect::<Result<Vec<_>>>()?;
                exclusions.push((origin_id(origin), predicates));
            }
        }
        self.weights.append(&mut weights);
        self.exclusions.append(&mut exclusions);
        Ok(())
    }

    /// `getOverrideWeightForObject`
    pub fn weight(&self, origin: &str, mut matches: impl FnMut(&ObjectPredicate) -> bool) -> i32 {
        let origin = format!("{MOD}:{origin}");
        let default = format!("{MOD}:default");
        let effective = if self.exclusions.iter().any(|(o, _)| *o == origin) { &origin } else { &default };
        for (o, predicates) in &self.exclusions {
            if o == effective && predicates.iter().any(&mut matches) {
                return 0;
            }
        }
        let mut total = 0;
        let mut add = |wanted: &str, total: &mut i32| {
            for (o, weight, predicates) in &self.weights {
                if o == wanted {
                    for p in predicates {
                        if matches(p) {
                            *total += weight;
                        }
                    }
                }
            }
        };
        if origin != default {
            add(&default, &mut total);
        }
        add(&origin, &mut total);
        total
    }
}

/// The jar's `assets/minecraft/eg_particle_interactions/palettes/blocks`: Horizon refuses a mod's
/// files under `minecraft`, so they are built in, below every resource pack.
pub const MINECRAFT_PALETTES: [(&str, &str); 5] = [
    ("bamboo", r#"{
    "default": {
        "type": "texture",
        "texture": "eg_particle_interactions:bamboo",
        "atlas": "eg_particle_interactions:particle_palettes"
    }
}"#),
    ("dirt_path", r#"{
    "default": {
        "type": "texture",
        "texture": "block/dirt_path_top"
    }
}"#),
    ("grass_block", r#"{
    "default": {
        "type": "texture",
        "texture": "block/grass_block_top"
    }
}"#),
    ("hay_block", r#"{
    "default": {
        "type": "texture",
        "texture": "block/hay_block_top"
    }
}"#),
    ("sugar_cane", r#"{
    "default": {
        "type": "texture",
        "texture": "eg_particle_interactions:sugar_cane",
        "atlas": "eg_particle_interactions:particle_palettes"
    }
}"#),
];

/// `PaletteType`
#[derive(Clone, Debug)]
pub enum PaletteType {
    Static(Vec<u32>),
    Texture { texture: Id, atlas: Id },
}

fn palette_type(v: &Value) -> Result<PaletteType> {
    let o = obj(v, "a palette type")?;
    Ok(match predicate_kind(o)?.as_str() {
        "static" => PaletteType::Static(
            list(field(o, "colours")?)?
                .iter()
                .map(colour)
                .collect::<Result<_>>()?,
        ),
        "texture" => PaletteType::Texture {
            texture: mc_id(text(field(o, "texture")?)?),
            atlas: or(o, "atlas", "minecraft:blocks".to_owned(), |v| text(v).map(mc_id))?,
        },
        other => return Err(format!("unknown palette type '{other}'")),
    })
}

/// `PaletteDefinition`
#[derive(Clone, Debug)]
pub struct Palette {
    pub default: PaletteType,
    pub rules: Vec<(StatePredicate, PaletteType)>,
}

impl Palette {
    /// One file; `key` is "block" or "fluid". Files of the stack add their rules and the last
    /// default wins (`combineFiles`).
    pub fn parse(v: &Value, key: &str) -> Result<Self> {
        let o = obj(v, "a palette")?;
        Ok(Self {
            default: palette_type(field(o, "default")?)?,
            rules: or(o, "rules", Vec::new(), |v| {
                list(v)?
                    .iter()
                    .map(|r| {
                        let r = obj(r, "a palette rule")?;
                        let predicate = field(r, &format!("{key}_state_predicate"))?;
                        Ok((StatePredicate::parse(predicate, key)?, palette_type(field(r, "palette")?)?))
                    })
                    .collect()
            })?,
        })
    }
}

#[cfg(test)]
mod builtin_palette_tests {
    #[test]
    fn the_jars_minecraft_palettes_parse() {
        for (name, text) in super::MINECRAFT_PALETTES {
            let value: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            super::Palette::parse(&value, "block").unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
