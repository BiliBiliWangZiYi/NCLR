//! `HitContext.java` and `WeaponKinds.java`: how something was hurt.

use crate::body::{Body, Who};
use crate::config;
use crate::vec::{V3, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    None,
    Blade,
    Axe,
    Mace,
    Arrow,
    Spear,
    Explosion,
    Fall,
    Other,
}

const WOUNDS: [(&str, Weapon); 6] = [
    ("blade", Weapon::Blade),
    ("axe", Weapon::Axe),
    ("mace", Weapon::Mace),
    ("arrow", Weapon::Arrow),
    ("spear", Weapon::Spear),
    ("other", Weapon::Other),
];

/// The entity behind a hit.
#[derive(Clone, Debug, Default)]
pub struct Attacker {
    pub id: i32,
    pub pos: V3,
    /// `isLocalPlayer`
    pub me: bool,
    pub living: Option<Living>,
    /// A projectile's `getDeltaMovement`.
    pub flight: Option<V3>,
}

#[derive(Clone, Debug, Default)]
pub struct Living {
    pub eye_y: f64,
    pub on_ground: bool,
    pub fall_flying: bool,
    /// The item in the main hand, if any.
    pub held: Option<Held>,
}

#[derive(Clone, Debug)]
pub struct Held {
    pub id: String,
    pub weapon: Weapon,
}

/// `DamageSource`
#[derive(Clone, Debug, Default)]
pub struct Source {
    /// The damage type, with its namespace.
    pub kind: String,
    pub is_explosion: bool,
    pub is_projectile: bool,
    pub position: Option<V3>,
    pub direct: Option<Attacker>,
    pub attacker: Option<Attacker>,
}

impl Source {
    fn is(&self, path: &str) -> bool {
        self.kind.strip_prefix("minecraft:") == Some(path)
    }
    fn direct_is_attacker(&self) -> bool {
        match (&self.direct, &self.attacker) {
            (Some(d), Some(a)) => d.id == a.id,
            (None, None) => true,
            _ => false,
        }
    }
    /// `getSourcePosition`, else the direct entity's place.
    fn place(&self) -> Option<V3> {
        self.position.or_else(|| self.direct.as_ref().map(|d| d.pos))
    }

}

/// `SimpleBlood.shouldBleedFrom`, with what another mod registered for the entity; `in_tag` asks whether the
/// damage type is in a tag.
pub fn bleeds_from(body: &Body, source: &Source, in_tag: impl Fn(&str) -> bool) -> bool {
    let config = config::get();
    let Some(api) = body.api() else { return kind_draws_blood(&config, &source.kind, in_tag) };
    let always = config.general.bleed_damage_types.contains(&source.kind);
    if !always && blacklisted(&config, &source.kind, in_tag) {
        return false;
    }
    if let Some(told) = &api.bleed_predicate {
        return told(body, source);
    }
    always
        || (api.bleed_when_asphyxiating == Some(true) || !ASPHYXIATION.contains(&source.kind.as_str()))
            && !crate::api::is_non_bleeding_damage_type(&source.kind)
}

const ASPHYXIATION: [&str; 3] = ["minecraft:drown", "minecraft:in_wall", "minecraft:dry_out"];

/// `blacklisted`
fn blacklisted(config: &config::Config, kind: &str, in_tag: impl Fn(&str) -> bool) -> bool {
    let named = |id: &str| if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") };
    let entries = config.general.no_bleed_damage_types.iter().map(|e| e.trim()).filter(|e| !e.is_empty());
    entries.into_iter().any(|e| match e.strip_prefix('#') {
        Some(tag) => in_tag(&named(tag)),
        None => named(e) == kind,
    })
}

/// `SimpleBlood.drawsBlood`, for a damage type.
pub fn kind_draws_blood(config: &config::Config, kind: &str, in_tag: impl Fn(&str) -> bool) -> bool {
    let general = &config.general;
    if general.bleed_damage_types.iter().any(|t| t == kind) {
        return true;
    }
    !blacklisted(config, kind, in_tag) && !ASPHYXIATION.contains(&kind) && !crate::api::is_non_bleeding_damage_type(kind)
}

/// `WeaponKinds.How`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Tag,
    Type,
    Attack,
    Name,
    None,
}

/// `WeaponKinds.of`, the kind alone.
pub fn weapon_kind(id: &str, in_tag: impl Fn(&str) -> bool, pierces: bool, max_stack: i32) -> Weapon {
    weapon_told(id, in_tag, pierces, max_stack).0
}

/// `WeaponKinds.of`: from the item's tags, class, components and name.
pub fn weapon_told(id: &str, in_tag: impl Fn(&str) -> bool, pierces: bool, max_stack: i32) -> (Weapon, How) {
    const TAGS: [(Weapon, &[&str]); 5] = [
        (Weapon::Spear, &["minecraft:spears", "c:tools/spear", "c:tools/spears", "c:tools/trident", "c:tools/tridents"]),
        (Weapon::Mace, &["minecraft:maces", "c:tools/mace", "c:tools/maces"]),
        (
            Weapon::Arrow,
            &[
                "c:tools/bow",
                "c:tools/bows",
                "c:tools/crossbow",
                "c:tools/crossbows",
                "c:tools/ranged_weapon",
                "c:tools/ranged_weapons",
            ],
        ),
        (Weapon::Blade, &["minecraft:swords", "c:tools/sword", "c:tools/swords"]),
        (Weapon::Axe, &["minecraft:axes", "c:tools/axe", "c:tools/axes"]),
    ];
    if let Some((weapon, _)) = TAGS.iter().find(|(_, tags)| tags.iter().any(|t| in_tag(t))) {
        return (*weapon, How::Tag);
    }
    match id {
        "minecraft:mace" => return (Weapon::Mace, How::Type),
        "minecraft:trident" => return (Weapon::Spear, How::Type),
        "minecraft:bow" | "minecraft:crossbow" => return (Weapon::Arrow, How::Type),
        _ if pierces => return (Weapon::Spear, How::Attack),
        _ if max_stack > 1 => return (Weapon::Other, How::None),
        _ => {}
    }
    let path = id.split_once(':').map_or(id, |(_, path)| path);
    let has = |words: &[&str]| words.iter().any(|w| path.contains(w));
    let weapon = if has(&["spear", "lance", "trident", "javelin"]) || path == "pike" || path.ends_with("_pike") {
        Weapon::Spear
    } else if path.ends_with("sword")
        || has(&["blade", "dagger", "katana", "rapier", "saber", "cutlass", "scythe"])
    {
        Weapon::Blade
    } else if path.ends_with("_axe") || path == "axe" || has(&["battleaxe", "cleaver", "halberd", "tomahawk"]) {
        Weapon::Axe
    } else if has(&["mace", "hammer", "club", "flail"]) {
        Weapon::Mace
    } else {
        Weapon::Other
    };
    (weapon, if weapon == Weapon::Other { How::None } else { How::Name })
}

/// `HitContext.rememberLocalCharge`: the player's own last swing, if it was at this entity
/// within 400 ms.
#[derive(Clone, Copy, Debug)]
pub struct Swing {
    pub charge: f32,
    pub point: Option<V3>,
    pub smash: bool,
}

/// `Blasts.Blast`
#[derive(Clone, Copy, Debug)]
pub struct Blast {
    pub centre: V3,
    pub radius: f32,
    pub tick: i64,
}

const BLAST_REACH: f64 = 2.0;
const TYPICAL_RADIUS: f32 = 4.0;
const BLAST_REMEMBER_TICKS: i64 = 10;

/// `Blasts.push`
pub fn blast_push(distance: f64, radius: f64) -> f32 {
    if radius <= 0.0 { 0.0 } else { (1.0 - distance / (radius * BLAST_REACH)).clamp(0.0, 1.0) as f32 }
}

/// `Blasts.nearest`
pub fn nearest_blast(blasts: &[Blast], now: i64, at: V3) -> Option<Blast> {
    let mut best: Option<(f64, Blast)> = None;
    for blast in blasts.iter().filter(|b| (now - b.tick).abs() <= BLAST_REMEMBER_TICKS) {
        let distance = (blast.centre - at).length();
        if distance <= f64::from(blast.radius) * BLAST_REACH + 1.0 && best.is_none_or(|(d, _)| distance < d) {
            best = Some((distance, *blast));
        }
    }
    best.map(|(_, blast)| blast)
}

#[derive(Clone, Debug)]
pub struct HitContext {
    pub damage: f32,
    pub severity: f32,
    pub direction: Option<V3>,
    pub crit: bool,
    pub weapon: Weapon,
    pub style: Weapon,
    pub overkill: bool,
    pub charge: f32,
    pub wound: Option<V3>,
    pub smash: bool,
    pub blast: f32,
}

impl HitContext {
    /// `BLAST_BLOOD`
    pub const BLAST_BLOOD: f32 = 1.5;

    /// `selfBlast`
    pub fn self_blast(body: &Body) -> Self {
        Self {
            damage: body.health.max(1.0),
            severity: 1.0,
            direction: None,
            crit: false,
            weapon: Weapon::Explosion,
            style: Weapon::Explosion,
            overkill: true,
            charge: 1.0,
            wound: None,
            smash: false,
            blast: 1.0,
        }
    }

    /// `replay`: a hit as the settings' scene shows it.
    pub fn replay(body: &Body, damage: f32, direction: V3, weapon: Weapon, item: Option<&str>, wound: V3) -> Self {
        let max = body.max_health.max(1.0);
        Self {
            damage,
            severity: (0.6 * (damage / 20.0).min(1.0) + 0.4 * (damage / max).min(1.0)).min(1.0),
            direction: Some(direction),
            crit: false,
            weapon,
            style: style_of(weapon, item),
            overkill: false,
            charge: 1.0,
            wound: Some(wound),
            smash: false,
            blast: 0.0,
        }
    }

    pub fn of(
        body: &Body,
        damage: f32,
        source: Option<&Source>,
        crit: bool,
        health_before: f32,
        swing: Option<Swing>,
        blast: Option<Blast>,
    ) -> Self {
        let max = body.max_health.max(1.0);
        let mut severity = (0.6 * (damage / 20.0).min(1.0) + 0.4 * (damage / max).min(1.0)).min(1.0);
        if crit {
            severity = (severity * 1.3).min(1.0);
        }
        let mut weapon = weapon_of(source);
        let center = body.middle();
        let mut source_pos = source.and_then(Source::place);
        let mut direction = source_pos.and_then(|from| {
            let d = center - from;
            let d = v3(d.x(), d.y() * 0.35, d.z());
            (d.length_sqr() > 0.01).then(|| d.normalize())
        });
        // `shotFlight`
        if let Some(s) = source
            && !s.direct_is_attacker()
            && let Some(flight) = s.direct.as_ref().and_then(|d| d.flight)
            && flight.length_sqr() > 0.05 * 0.05
        {
            direction = Some(flight.normalize());
        }
        if direction.is_none() && body.hurt_time > 0 && body.is_player() {
            let angle = f64::from(body.y_rot + body.hurt_dir).to_radians();
            direction = Some((v3(angle.cos(), 0.0, angle.sin()) * -1.0).normalize());
        }
        let mut push = 0.0;
        if weapon == Weapon::Explosion {
            direction = None;
            if let Some(from) = blast.map(|b| b.centre).or(source_pos) {
                let away = center - from;
                let distance = away.length();
                direction = Some(if distance > 0.3 { away * (1.0 / distance) } else { v3(0.0, 1.0, 0.0) });
                source_pos = Some(from);
                push = blast_push(distance, f64::from(blast.map_or(TYPICAL_RADIUS, |b| b.radius)));
            }
        } else if weapon == Weapon::Fall {
            direction = None;
        }
        let killed = health_before > 0.0 && damage >= health_before;
        let mut charge = 1.0;
        let mut wound = None;
        let mut smash = false;
        let attacker = source.and_then(|s| s.attacker.as_ref());
        let direct = source.and_then(|s| s.direct.as_ref());
        let same = source.is_none_or(Source::direct_is_attacker);
        let own_swing = attacker.is_some_and(|a| a.me) && same;
        if let Some(swing) = swing.filter(|_| own_swing) {
            charge = swing.charge.clamp(0.0, 1.0);
            wound = swing.point.map(|p| clamp_to_body(body, p));
            smash = weapon == Weapon::Mace && swing.smash;
        } else if weapon == Weapon::Mace && !own_swing {
            smash = damage >= 11.0
                || killed
                    && attacker.and_then(|a| a.living.as_ref()).is_some_and(|l| !l.on_ground && !l.fall_flying);
        }
        if wound.is_none() && !matches!(weapon, Weapon::Explosion | Weapon::Fall) {
            if let Some(direct) = direct.filter(|_| !same) {
                wound = Some(clamp_to_body(body, direct.pos));
            } else if let Some(direction) = direction {
                let hit_y = match (attacker.and_then(|a| a.living.as_ref()), source_pos) {
                    (Some(living), _) => living.eye_y - 0.25,
                    (None, Some(from)) => from.y(),
                    (None, None) => center.y(),
                };
                let near = center - direction * (body.width * 0.5);
                wound = Some(clamp_to_body(body, v3(near.x(), hit_y, near.z())));
            }
        }
        let above = source.is_some_and(|s| s.is("falling_anvil") || s.is("falling_stalactite"));
        if above || source.is_some_and(|s| s.is("stalagmite")) {
            weapon = Weapon::Mace;
            direction = Some(v3(0.0, if above { -1.0 } else { 1.0 }, 0.0));
            wound = Some(clamp_to_body(body, body.pos + v3(0.0, if above { body.height } else { 0.0 }, 0.0)));
            smash = damage >= health_before;
        }
        // `heldItem`
        let item = attacker.filter(|_| same).and_then(|a| a.living.as_ref()?.held.as_ref()).map(|h| h.id.as_str());
        Self {
            damage,
            severity,
            direction,
            crit,
            weapon,
            style: style_of(weapon, item),
            overkill: killed && damage >= max * 0.5,
            charge,
            wound,
            smash,
            blast: push,
        }
    }

    /// `boundaryPoint(-1)`
    pub fn entry(&self, body: &Body) -> V3 {
        self.boundary(body, -1.0)
    }
    /// `boundaryPoint(1)`
    pub fn exit(&self, body: &Body) -> V3 {
        self.boundary(body, 1.0)
    }
    fn boundary(&self, body: &Body, sign: f64) -> V3 {
        let center = body.middle();
        let Some(d) = self.direction else { return center };
        let half = [body.width * 0.5, body.height * 0.5, body.width * 0.5];
        let t = (0..3).filter(|&i| d.0[i].abs() > 1e-6).map(|i| half[i] / d.0[i].abs()).fold(f64::MAX, f64::min);
        if t == f64::MAX { center } else { center + d * (sign * t) }
    }
}

fn weapon_of(source: Option<&Source>) -> Weapon {
    let Some(source) = source else { return Weapon::None };
    if source.is("fall") {
        Weapon::Fall
    } else if source.is_explosion {
        Weapon::Explosion
    } else if source.is("spear") {
        Weapon::Spear
    } else if source.is_projectile
        || !source.direct_is_attacker() && source.direct.as_ref().is_some_and(|d| d.flight.is_some())
    {
        Weapon::Arrow
    } else {
        let held = source.attacker.as_ref().and_then(|a| a.living.as_ref()?.held.as_ref());
        held.map(|h| h.weapon).filter(|w| *w != Weapon::Arrow).unwrap_or(Weapon::Other)
    }
}

/// `styleOf`: the wound the settings give a weapon.
fn style_of(weapon: Weapon, item: Option<&str>) -> Weapon {
    let config = config::get();
    let directional = &config.directional;
    let named = |name: &str| WOUNDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, w)| *w);
    if let Some(own) = item.and_then(|i| directional.item_wounds.get(i)).and_then(|n| named(n)) {
        return own;
    }
    let picked = match weapon {
        Weapon::Blade => &directional.sword_wound,
        Weapon::Axe => &directional.axe_wound,
        Weapon::Mace => &directional.mace_wound,
        Weapon::Arrow => &directional.arrow_wound,
        Weapon::Spear => &directional.spear_wound,
        Weapon::Other | Weapon::None => &directional.fist_wound,
        Weapon::Explosion | Weapon::Fall => return weapon,
    };
    picked.as_deref().and_then(named).unwrap_or(weapon)
}

fn clamp_to_body(body: &Body, p: V3) -> V3 {
    let (hw, h) = (body.width * 0.5, body.height);
    let reach = hw - (hw * 0.3).min(0.06);
    let across = |centre: f64, at: f64| at.min(centre + reach).max(centre - reach);
    v3(
        across(body.pos.x(), p.x()),
        p.y().min(body.pos.y() + h * 0.92).max(body.pos.y() + h * 0.12),
        across(body.pos.z(), p.z()),
    )
}

/// Whether a player in this game mode bleeds: `playerBleed`, not creative or spectator.
pub fn player_may_bleed(body: &Body, creative_or_spectator: bool) -> bool {
    body.who == Who::Mob || config::get().player.player_bleed && !creative_or_spectator
}
