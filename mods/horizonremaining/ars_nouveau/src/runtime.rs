// The pure rules of the Ars Nouveau slice: source storage, the agronomic
// sourcelink's field sampling, the jar's fill level and the spell turret's
// cast.
//
// Injected into the game as `crate::game::ars_nouveau`; nothing here touches
// the world, so `cargo test` exercises it standalone. The values and formulas
// are upstream's, read from Ars Nouveau 1.21.1-5.13.4 (see `FINDINGS.md`).

/// The link's own store: `SourcelinkTile.createDefaultStorage`'s
/// `SourceStorage(20000, 10000, 10000, 0)`, which can never receive.
pub const LINK_CAPACITY: i32 = 20_000;
/// That storage's maximum extract, the most one push can move.
pub const LINK_MAX_TRANSFER: i32 = 10_000;
/// `SourceJarTile.createDefaultStorage`'s `SourceStorage(10000, 10000)`.
pub const JAR_CAPACITY: i32 = 10_000;
/// The jar's highest `fill` state (`SourceJar.fill`, `IntegerProperty 0..11`).
pub const JAR_FILL_STEPS: u8 = 11;
/// `AgronomicSourcelinkTile.cropGrow`'s mana for a plain crop.
pub const SOURCE_PER_GROWTH: i32 = 20;
/// `SourcelinkTile.tick` transfers on `gameTime % 100 == 0`.
pub const PUSH_PERIOD: i64 = 100;
/// `SourceUtil.canGiveSource(worldPosition, level, 5)`: a Manhattan box of 5.
pub const PUSH_RANGE: i32 = 5;
/// `SourcelinkTile.eventInRange`: `BlockUtil.distanceFrom(...) <= 15`.
pub const LINK_RANGE: i32 = 15;
/// `MethodProjectile.getDefaultManaCost()` (10) + `EffectHarm`'s (15).
pub const CAST_COST: i32 = 25;
/// `EffectHarm`'s `addDamageConfig(builder, 5.0)`.
pub const CAST_DAMAGE: f32 = 5.0;
/// The slice's projectile reach. Upstream spawns a projectile entity that can
/// miss; this slice hits the nearest living mob within this many blocks.
pub const TURRET_RANGE: f64 = 8.0;
/// `SourceUtil.takeSourceMultipleWithParticles(pos, level, 10, manaCost)`.
pub const SOURCE_RANGE: i32 = 10;
/// `MycelialSourcelinkTile.tick`: intake runs on `gameTime % 40 == 0`.
pub const MYCELIAL_PERIOD: i64 = 40;
/// `VolcanicSourcelinkTile.tick`: intake runs on `gameTime % 20 == 0`.
pub const VOLCANIC_PERIOD: i64 = 20;
/// `AlchemicalSourcelinkTile.tick`: intake runs on `gameTime % 20 == 0`.
pub const ALCHEMICAL_PERIOD: i64 = 20;
/// `PotionJarTile.getMaxFill`: a potion jar holds this much potion.
pub const POTION_JAR_CAPACITY: i32 = 10_000;
/// One potion bottle into a potion jar, and one drain out of it, is 100
/// (`PotionJar.useItemOn` / `AlchemicalSourcelinkTile.tick`'s `remove(100)`).
pub const POTION_JAR_DRAIN: i32 = 100;
/// `AlchemicalSourcelinkTile.tick`: the value before any effect is counted.
pub const POTION_BASE_SOURCE: i32 = 75;

/// The vanilla crops the field counts, with the `age` they are grown at
/// (`CropBlock`'s 0..7, `BeetrootBlock`'s 0..3, `SweetBerryBushBlock`'s 0..3,
/// `NetherWartBlock`'s 0..3, `TorchflowerCropBlock`'s 0..2,
/// `PitcherCropBlock`'s 0..4). Ars Nouveau's own magic plants earn an extra 25
/// source upstream (`BlockTagProvider.MAGIC_PLANTS`); this slice carries no
/// plant of its own, so the plain 20 stands.
const CROPS: &[(&str, u8)] = &[
    ("minecraft:wheat", 7),
    ("minecraft:carrots", 7),
    ("minecraft:potatoes", 7),
    ("minecraft:beetroots", 3),
    ("minecraft:melon_stem", 7),
    ("minecraft:pumpkin_stem", 7),
    ("minecraft:sweet_berry_bush", 3),
    ("minecraft:nether_wart", 3),
    ("minecraft:torchflower_crop", 2),
    ("minecraft:pitcher_crop", 4),
];

/// A source store: a jar's or a link's source, never outside `0..=capacity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Store {
    source: i32,
    capacity: i32,
}

impl Store {
    /// An empty store of `capacity` source; a negative capacity reads as 0.
    #[must_use]
    pub fn new(capacity: i32) -> Self {
        Self {
            source: 0,
            capacity: capacity.max(0),
        }
    }

    /// The source held now.
    #[must_use]
    pub fn source(&self) -> i32 {
        self.source
    }

    /// The most this store ever holds.
    #[must_use]
    pub fn capacity(&self) -> i32 {
        self.capacity
    }

    /// The room left; 0 for a full store.
    #[must_use]
    pub fn room(&self) -> i32 {
        self.capacity - self.source
    }

    /// Adds `amount` source and answers how much fitted.
    pub fn insert(&mut self, amount: i32) -> i32 {
        let accepted = amount.clamp(0, self.room());
        self.source += accepted;
        accepted
    }

    /// Removes up to `amount` source and answers how much came out.
    pub fn extract(&mut self, amount: i32) -> i32 {
        let taken = amount.clamp(0, self.source);
        self.source -= taken;
        taken
    }
}

/// The jar's `fill` block state for `source`, as `SourceJarTile.updateBlock`
/// computes it: 0 empty, 1 for anything under 1,000, then one step per 1,000,
/// never past 11.
#[must_use]
pub fn fill_state(source: i32, capacity: i32) -> u8 {
    let source = source.clamp(0, capacity.max(0));
    if source == 0 || capacity <= 0 {
        return 0;
    }
    let step = if source < 1_000 {
        1
    } else {
        source / 1_000 + 1
    };
    step.clamp(0, i32::from(JAR_FILL_STEPS)) as u8
}

/// Pushes source from a link into a jar, as `AbstractSourceMachine.transferSource`
/// does: the smallest of the link's transfer rate, its source and the jar's
/// room. Answers the source moved.
pub fn transfer(link: &mut Store, jar: &mut Store) -> i32 {
    let rate = LINK_MAX_TRANSFER.min(link.source()).min(jar.room());
    let taken = link.extract(rate);
    jar.insert(taken)
}

/// Whether a link pushes on this game tick (`gameTime % 100 == 0`).
#[must_use]
pub fn push_due(game_time: i64) -> bool {
    game_time.rem_euclid(PUSH_PERIOD) == 0
}

/// The source a sampled field is worth: one growth's 20 for every mature crop.
/// Saturates rather than wrapping, so a huge farm cannot mint negative source.
#[must_use]
pub fn field_source(mature: usize) -> i32 {
    i32::try_from(mature)
        .unwrap_or(i32::MAX)
        .saturating_mul(SOURCE_PER_GROWTH)
}

/// The source one food item is worth to the mycelial sourcelink, as
/// `MycelialSourcelinkTile.getSourceValue` computes it:
/// `11 * nutrition + (int)(30.0 * (saturation_modifier * 2.0))`, and for a
/// magic food then `+10` and a further `(int)(mana * 1.5)` on the running
/// total. `saturation()` there is the modifier (see the gate log), not the
/// saturation amount. A negative or non-finite input earns nothing.
#[must_use]
pub fn food_source(nutrition: i32, saturation_modifier: f32, magic: bool) -> i32 {
    let nutrition = nutrition.max(0);
    let modifier = if saturation_modifier.is_finite() && saturation_modifier > 0.0 {
        saturation_modifier
    } else {
        0.0
    };
    let mut mana = nutrition
        .saturating_mul(11)
        .saturating_add((30.0 * (modifier * 2.0)) as i32);
    if magic {
        mana = mana.saturating_add(10);
        mana = mana.saturating_add((mana as f32 * 1.5) as i32);
    }
    mana
}

/// The saturation modifier behind a food component's saturation amount:
/// vanilla's amount is `nutrition * modifier * 2`, so the modifier is the
/// amount over twice the nutrition (measured in game: bread carries 6.0).
/// No nutrition, or a non-finite or negative amount, has no modifier.
#[must_use]
pub fn saturation_modifier(nutrition: i32, saturation: f32) -> f32 {
    if nutrition <= 0 || !saturation.is_finite() || saturation <= 0.0 {
        return 0.0;
    }
    saturation / (2.0 * nutrition as f32)
}

/// The random-action progress one fed food earns upstream: 1, plus 4 more for
/// a magic food (`MycelialSourcelinkTile.getSourceValue`).
#[must_use]
pub fn food_progress(magic: bool) -> i32 {
    if magic { 5 } else { 1 }
}

/// Whether `item` is in upstream's `ars_nouveau:magic_food` tag
/// (`ItemTagProvider`: the source berry pie and roll; neither is carried by
/// this port yet, so the check is inert for every item that can exist here).
#[must_use]
pub fn is_magic_food(item: &str) -> bool {
    matches!(
        item,
        "ars_nouveau:source_berry_pie" | "ars_nouveau:source_berry_roll"
    )
}

/// Whether the mycelial link takes food on this game tick (`gameTime % 40 == 0`).
#[must_use]
pub fn intake_due(game_time: i64) -> bool {
    game_time.rem_euclid(MYCELIAL_PERIOD) == 0
}

/// The source one fuel item is worth to the volcanic sourcelink, as
/// `VolcanicSourcelinkTile.getSourceValue` computes it for a plain fuel:
/// `burnTime / 12` over the stack's smelting burn time in ticks (coal 1600
/// earns exactly 133). No burn time, or none left, earns nothing. The
/// blazing-log/archwood/fire-essence branches are not here: those items are
/// not carried by this port (see notes.md).
#[must_use]
pub fn fuel_source(burn_time: i32) -> i32 {
    if burn_time <= 0 { 0 } else { burn_time / 12 }
}

/// The random-action progress one consumed fuel earns upstream
/// (`VolcanicSourcelinkTile.getSourceValue`: `progress += 1` for a burnable
/// item). Cited once here because upstream adds it inside the value call
/// (and again in its consume check); this port credits it once per item.
#[must_use]
pub fn fuel_progress() -> i32 {
    1
}

/// Whether the volcanic link takes fuel on this game tick (`gameTime % 20 == 0`).
#[must_use]
pub fn volcanic_intake_due(game_time: i64) -> bool {
    game_time.rem_euclid(VOLCANIC_PERIOD) == 0
}

/// One potion effect as the alchemical link values it: its id, its
/// duration in ticks and its amplifier (`MobEffectInstance`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PotionEffect {
    /// The effect id (`minecraft:strength`).
    pub id: String,
    /// Duration in ticks.
    pub duration: i32,
    /// Amplifier (0 is level I).
    pub amplifier: i32,
}

/// The potion contents a potion jar holds, as this port can read them:
/// the registered potion id (possibly empty for a custom-effects-only
/// potion) and the custom effects. Upstream stores a whole
/// `PotionContents` and expands the potion id's own effects when
/// valuing; the pin has no surface for that expansion
/// (`blocked(Host::potion_effects)` in the gate log), so only the
/// custom effects are valued here.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PotionContents {
    /// The registered potion id, empty when the potion carries none.
    pub potion: String,
    /// The custom effects in the contents.
    pub effects: Vec<PotionEffect>,
}

impl PotionContents {
    /// Whether these contents may go into a potion jar at all
    /// (`PotionJarTile.validContentTypeForJar`: never water or mundane).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        !matches!(
            self.potion.as_str(),
            "minecraft:water" | "minecraft:mundane"
        )
    }

    /// Whether there is anything in the jar at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.potion.is_empty() && self.effects.is_empty()
    }
}

/// The source 100 drained units of a potion are worth to the alchemical
/// sourcelink, as `AlchemicalSourcelinkTile.tick` computes it: 75 base,
/// then per effect `duration / 50 + amplifier * 250 + 150`, and when
/// more than one distinct effect type is present the running total is
/// multiplied by `2.1 ^ distinct_types` (the Java `int *= double`
/// cast). Durations and amplifiers are clamped at 0: a valid potion
/// never carries negative ones, and a corrupt jar must not mint a
/// negative drain.
#[must_use]
pub fn potion_source(effects: &[PotionEffect]) -> i32 {
    let mut source = POTION_BASE_SOURCE;
    let mut distinct: Vec<&str> = Vec::new();
    for effect in effects {
        source = source
            .saturating_add(effect.duration.max(0) / 50)
            .saturating_add(effect.amplifier.max(0).saturating_mul(250))
            .saturating_add(150);
        if !distinct.contains(&effect.id.as_str()) {
            distinct.push(&effect.id);
        }
    }
    if distinct.len() > 1 {
        source = (f64::from(source) * 2.1f64.powi(distinct.len() as i32)) as i32;
    }
    source
}

/// Whether the alchemical link takes its 20-tick drain on this game tick
/// (`gameTime % 20 == 0`).
#[must_use]
pub fn alchemical_intake_due(game_time: i64) -> bool {
    game_time.rem_euclid(ALCHEMICAL_PERIOD) == 0
}

/// The alchemical guard (`AlchemicalSourcelinkTile.tick:38`):
/// `(source > 0 && canAcceptSource(source)) || getSource() <= 0`, where
/// `canAcceptSource` simulates a receive and answers whether anything
/// fits. An empty link therefore always accepts; a non-empty link
/// accepts while it holds less than its capacity.
#[must_use]
pub fn alchemical_accepts(current: i32, value: i32) -> bool {
    value > 0 && (current <= 0 || current < LINK_CAPACITY)
}

/// Whether a potion jar under the link drains this pass
/// (`findNearbyPotion`: `tile.getAmount() >= 100`).
#[must_use]
pub fn potion_jar_ready(fill: i32) -> bool {
    fill >= POTION_JAR_DRAIN
}

/// Whether a potion jar holding `fill` of `stored` contents accepts
/// `incoming` (`PotionJarTile.canAccept` for one 100-unit bottle):
/// valid contents only, and either the jar is empty or the contents
/// match and the bottle fits whole.
#[must_use]
pub fn potion_can_accept(fill: i32, stored: &PotionContents, incoming: &PotionContents) -> bool {
    incoming.is_valid()
        && (fill <= 0
            || (POTION_JAR_DRAIN <= POTION_JAR_CAPACITY - fill.max(0) && stored == incoming))
}

/// The fill after adding `amount` (`PotionJarTile.add`): clamped to the
/// jar's capacity, a negative fill reading as empty.
#[must_use]
pub fn potion_add(fill: i32, amount: i32) -> i32 {
    fill.max(0)
        .saturating_add(amount.max(0))
        .min(POTION_JAR_CAPACITY)
}

/// The fill after removing `amount`, and whether the contents clear
/// with it (`PotionJarTile.remove`: at 0 the data resets to empty; this
/// port's jar is never locked, see the gate log P6).
#[must_use]
pub fn potion_remove(fill: i32, amount: i32) -> (i32, bool) {
    let remaining = fill.max(0).saturating_sub(amount.max(0)).max(0);
    (remaining, remaining == 0)
}

/// The `age` at which `block` is grown, if it is a crop this slice counts.
#[must_use]
pub fn crop_max_age(block: &str) -> Option<u8> {
    CROPS
        .iter()
        .find(|(name, _)| *name == block)
        .map(|(_, age)| *age)
}

/// Whether `block` at `age` is a crop ready to be counted: a crop of this
/// slice's list at exactly its grown age.
#[must_use]
pub fn is_mature_crop(block: &str, age: Option<u8>) -> bool {
    let Some(age) = age else {
        return false;
    };
    crop_max_age(block).is_some_and(|grown| grown == age)
}

/// Every block offset within `radius` blocks of the origin (a sphere, as
/// `BlockUtil.distanceFrom` measures), the origin itself left out.
#[must_use]
pub fn offsets_within(radius: i32) -> Vec<[i32; 3]> {
    let radius = radius.max(0);
    let limit = i64::from(radius) * i64::from(radius);
    let mut offsets = Vec::new();
    for x in -radius..=radius {
        for y in -radius..=radius {
            for z in -radius..=radius {
                let distance = i64::from(x) * i64::from(x)
                    + i64::from(y) * i64::from(y)
                    + i64::from(z) * i64::from(z);
                if distance != 0 && distance <= limit {
                    offsets.push([x, y, z]);
                }
            }
        }
    }
    offsets
}

/// Whether `to` lies in the Manhattan box of `radius` around `from`
/// (`BlockPos.withinManhattan`).
#[must_use]
pub fn within_manhattan(from: [i32; 3], to: [i32; 3], radius: i32) -> bool {
    let distance = (i64::from(to[0]) - i64::from(from[0])).abs()
        + (i64::from(to[1]) - i64::from(from[1])).abs()
        + (i64::from(to[2]) - i64::from(from[2])).abs();
    distance <= i64::from(radius.max(0))
}

/// The first jar of `jars` the link may push into, as `SourcelinkTile.tick`
/// takes `providers.getFirst()`: the first one inside its Manhattan box. The
/// caller passes only jars with room, so a full jar is not a target.
#[must_use]
pub fn push_target(link: [i32; 3], jars: &[[i32; 3]]) -> Option<[i32; 3]> {
    jars.iter()
        .copied()
        .find(|jar| within_manhattan(link, *jar, PUSH_RANGE))
}

/// A living mob as a cast sees it: its id, where it stands, and its health.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mob {
    /// The mob's server id (`native_mobs`).
    pub id: u32,
    /// Its feet position.
    pub pos: [f64; 3],
    /// Health now.
    pub health: f32,
    /// Health when full; a hit cannot take more than a mob has.
    pub max_health: f32,
}

/// The mob a cast lands on: the nearest one above no health inside the
/// turret's reach, the lower id when two are equally near.
#[must_use]
pub fn cast_target(turret: [i32; 3], mobs: &[Mob]) -> Option<Mob> {
    let reach = TURRET_RANGE * TURRET_RANGE;
    mobs.iter()
        .filter(|mob| mob.health > 0.0)
        .filter_map(|mob| {
            let dx = mob.pos[0] - f64::from(turret[0]);
            let dy = mob.pos[1] - f64::from(turret[1]);
            let dz = mob.pos[2] - f64::from(turret[2]);
            let distance = dx * dx + dy * dy + dz * dz;
            (distance <= reach).then_some((*mob, distance))
        })
        .min_by(|(mob, a), (other, b)| a.total_cmp(b).then(mob.id.cmp(&other.id)))
        .map(|(mob, _)| mob)
}

/// Takes `cost` source across `jars` in the order given, as
/// `SourceUtil.takeSourceMultiple` walks its providers: nothing is taken at all
/// unless they hold it together, so a refusal never half-drains a roomful of
/// jars.
pub fn take_across(jars: &mut [Store], cost: i32) -> bool {
    let cost = cost.max(0);
    let available: i64 = jars.iter().map(|jar| i64::from(jar.source())).sum();
    if available < i64::from(cost) {
        return false;
    }
    let mut needed = cost;
    for jar in jars.iter_mut() {
        if needed == 0 {
            break;
        }
        needed -= jar.extract(needed);
    }
    true
}

/// What Harm does to a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// The target is left with this much health.
    Damage(f32),
    /// The target's health ran out; it is killed rather than left at 0.
    Kill,
}

/// `EffectHarm`'s damage against a target at `health` of at most `max_health`.
#[must_use]
pub fn hit(max_health: f32, health: f32) -> Hit {
    let left = health.min(max_health) - CAST_DAMAGE;
    if left <= 0.0 {
        Hit::Kill
    } else {
        Hit::Damage(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_never_holds_more_than_its_capacity() {
        let mut jar = Store::new(JAR_CAPACITY);
        assert_eq!(jar.insert(4_000), 4_000);
        assert_eq!(jar.insert(8_000), 6_000, "only the room left is accepted");
        assert_eq!(jar.source(), JAR_CAPACITY);
        assert_eq!(jar.room(), 0);
        assert_eq!(jar.insert(1), 0, "a full jar accepts nothing");
    }

    #[test]
    fn a_store_gives_back_only_what_it_holds() {
        let mut link = Store::new(LINK_CAPACITY);
        link.insert(300);
        assert_eq!(link.extract(1_000), 300);
        assert_eq!(link.source(), 0);
        assert_eq!(link.extract(1), 0, "an empty store gives nothing");
    }

    #[test]
    fn a_negative_amount_never_creates_source() {
        let mut jar = Store::new(JAR_CAPACITY);
        assert_eq!(jar.insert(-5), 0);
        assert_eq!(jar.source(), 0);
        jar.insert(100);
        assert_eq!(jar.extract(-5), 0);
        assert_eq!(jar.source(), 100);
    }

    #[test]
    fn the_jar_fill_state_follows_upstream() {
        assert_eq!(fill_state(0, JAR_CAPACITY), 0);
        assert_eq!(fill_state(1, JAR_CAPACITY), 1);
        assert_eq!(fill_state(999, JAR_CAPACITY), 1);
        assert_eq!(fill_state(1_000, JAR_CAPACITY), 2);
        assert_eq!(fill_state(5_000, JAR_CAPACITY), 6);
        assert_eq!(fill_state(9_999, JAR_CAPACITY), 10);
        assert_eq!(fill_state(10_000, JAR_CAPACITY), 11);
        assert_eq!(fill_state(0, 0), 0, "a store with no capacity is empty");
    }

    #[test]
    fn a_sourcelink_pushes_at_most_its_transfer_rate() {
        let mut link = Store::new(LINK_CAPACITY);
        let mut jar = Store::new(JAR_CAPACITY);
        link.insert(12_000);
        assert_eq!(transfer(&mut link, &mut jar), LINK_MAX_TRANSFER);
        assert_eq!(link.source(), 2_000);
        assert_eq!(jar.source(), LINK_MAX_TRANSFER);
    }

    #[test]
    fn a_push_stops_at_the_jars_room() {
        let mut link = Store::new(LINK_CAPACITY);
        let mut jar = Store::new(JAR_CAPACITY);
        link.insert(500);
        jar.insert(9_800);
        assert_eq!(transfer(&mut link, &mut jar), 200);
        assert_eq!(link.source(), 300);
        assert_eq!(jar.source(), JAR_CAPACITY);
        assert_eq!(transfer(&mut link, &mut jar), 0, "a full jar takes nothing");
    }

    #[test]
    fn the_link_moves_source_every_hundred_ticks() {
        assert!(push_due(0));
        assert!(push_due(100));
        assert!(push_due(1_000));
        assert!(!push_due(1));
        assert!(!push_due(99));
        assert!(!push_due(101));
    }

    #[test]
    fn each_mature_crop_is_worth_one_growth() {
        assert_eq!(field_source(0), 0);
        assert_eq!(field_source(1), SOURCE_PER_GROWTH);
        assert_eq!(field_source(81), 81 * SOURCE_PER_GROWTH);
        assert_eq!(
            field_source(usize::MAX),
            i32::MAX,
            "the sum saturates, never wraps"
        );
    }

    #[test]
    fn only_a_fully_grown_vanilla_crop_counts() {
        assert!(is_mature_crop("minecraft:wheat", Some(7)));
        assert!(!is_mature_crop("minecraft:wheat", Some(6)));
        assert!(
            !is_mature_crop("minecraft:wheat", None),
            "no age, no growth"
        );
        assert!(is_mature_crop("minecraft:beetroots", Some(3)));
        assert!(
            !is_mature_crop("minecraft:beetroots", Some(7)),
            "beetroots stop at 3"
        );
        assert!(is_mature_crop("minecraft:sweet_berry_bush", Some(3)));
        assert!(
            !is_mature_crop("minecraft:oak_log", Some(7)),
            "a log is not a crop"
        );
    }

    #[test]
    fn the_field_is_sampled_within_fifteen_blocks() {
        let near = offsets_within(LINK_RANGE);
        assert!(near.contains(&[15, 0, 0]));
        assert!(near.contains(&[0, -15, 0]));
        assert!(!near.contains(&[16, 0, 0]));
        assert!(
            !near.contains(&[11, 11, 0]),
            "13 does not fit 15 squared on the diagonal"
        );
        assert!(near.contains(&[10, 10, 0]));
        assert_eq!(
            near.len(),
            14_146,
            "every offset of a 31-cube within 15 blocks"
        );
        assert!(
            !offsets_within(0).contains(&[0, 0, 0]),
            "the link itself is not a crop"
        );
    }

    #[test]
    fn the_jar_search_is_a_manhattan_box_of_five() {
        assert!(within_manhattan([0, 0, 0], [5, 0, 0], PUSH_RANGE));
        assert!(within_manhattan([0, 0, 0], [2, 2, 1], PUSH_RANGE));
        assert!(!within_manhattan([0, 0, 0], [6, 0, 0], PUSH_RANGE));
        assert!(!within_manhattan([0, 0, 0], [3, 3, 0], PUSH_RANGE));
    }

    #[test]
    fn the_link_pushes_into_the_first_jar_below_it() {
        let link = [10, 64, 10];
        let jars = [[30, 64, 10], [10, 63, 10], [11, 64, 10]];
        assert_eq!(push_target(link, &jars), Some([10, 63, 10]));
        assert_eq!(push_target(link, &[]), None);
        assert_eq!(push_target(link, &[[40, 64, 40]]), None, "out of the box");
    }

    #[test]
    fn the_turret_casts_at_the_nearest_living_mob() {
        let turret = [0, 64, 0];
        let mobs = [
            Mob {
                id: 7,
                pos: [7.0, 64.0, 0.0],
                health: 4.0,
                max_health: 10.0,
            },
            Mob {
                id: 9,
                pos: [2.0, 64.0, 0.0],
                health: 10.0,
                max_health: 10.0,
            },
            Mob {
                id: 11,
                pos: [30.0, 64.0, 0.0],
                health: 10.0,
                max_health: 10.0,
            },
        ];
        assert_eq!(cast_target(turret, &mobs).map(|mob| mob.id), Some(9));
        assert_eq!(cast_target(turret, &[]), None);
        assert_eq!(
            cast_target(
                turret,
                &[Mob {
                    id: 3,
                    pos: [30.0, 64.0, 0.0],
                    health: 10.0,
                    max_health: 10.0,
                }],
            ),
            None,
        );
    }

    #[test]
    fn a_broken_target_is_not_cast_at() {
        let turret = [0, 64, 0];
        assert_eq!(
            cast_target(
                turret,
                &[Mob {
                    id: 4,
                    pos: [2.0, 64.0, 0.0],
                    health: -1.0,
                    max_health: 10.0,
                }],
            ),
            None,
            "a mob at or below no health is gone"
        );
    }

    #[test]
    fn a_cast_is_worth_ten_and_fifteen_source() {
        assert_eq!(CAST_COST, 25, "Projectile 10 + Harm 15");
        assert_eq!(CAST_DAMAGE, 5.0, "EffectHarm's default damage");
    }

    #[test]
    fn harm_takes_five_health() {
        assert_eq!(hit(10.0, 10.0), Hit::Damage(5.0));
        assert_eq!(hit(10.0, 6.0), Hit::Damage(1.0));
        assert_eq!(hit(10.0, 5.0), Hit::Kill);
        assert_eq!(hit(10.0, 2.5), Hit::Kill);
    }

    #[test]
    fn a_cast_draws_from_every_jar_in_turn() {
        let mut jars = [Store::new(JAR_CAPACITY), Store::new(JAR_CAPACITY)];
        jars[0].insert(10);
        jars[1].insert(100);
        assert!(take_across(&mut jars, CAST_COST));
        assert_eq!(jars[0].source(), 0);
        assert_eq!(jars[1].source(), 85);
    }

    #[test]
    fn a_cast_without_enough_source_takes_nothing() {
        let mut jars = [Store::new(JAR_CAPACITY)];
        jars[0].insert(CAST_COST - 1);
        assert!(!take_across(&mut jars, CAST_COST));
        assert_eq!(
            jars[0].source(),
            CAST_COST - 1,
            "no jar is drained on a refusal"
        );
    }

    #[test]
    fn bread_is_worth_ninety_one_source() {
        // MycelialSourcelinkTile.getSourceValue: 11*5 + (int)(30*(0.6*2)) = 55+36.
        assert_eq!(food_source(5, 0.6, false), 91);
    }

    #[test]
    fn food_source_follows_the_upstream_formula_per_food() {
        assert_eq!(food_source(4, 0.3, false), 62, "apple: 44 + 18");
        assert_eq!(food_source(8, 0.8, false), 136, "cooked beef: 88 + 48");
        assert_eq!(food_source(6, 1.2, false), 138, "golden carrot: 66 + 72");
        assert_eq!(food_source(6, 0.6, false), 102, "mushroom stew: 66 + 36");
        assert_eq!(
            food_source(0, 0.0, false),
            0,
            "a zero food is worth nothing"
        );
    }

    #[test]
    fn a_magic_food_earns_the_upstream_bonus() {
        // mana += 10, then mana += (int)(mana * 1.5): bread 91 -> 101 + 151 = 252.
        assert_eq!(food_source(5, 0.6, true), 252);
        assert_eq!(food_progress(false), 1, "one progress per food fed");
        assert_eq!(food_progress(true), 5, "magic food adds four more progress");
    }

    #[test]
    fn only_the_magic_food_tag_members_are_magic() {
        assert!(is_magic_food("ars_nouveau:source_berry_pie"));
        assert!(is_magic_food("ars_nouveau:source_berry_roll"));
        assert!(!is_magic_food("minecraft:bread"));
        assert!(!is_magic_food("minecraft:mushroom_stew"));
    }

    #[test]
    fn a_negative_food_never_creates_source() {
        assert_eq!(food_source(-3, 0.6, false), 36, "nutrition clamps at 0");
        assert_eq!(food_source(5, -1.0, false), 55, "the modifier clamps at 0");
        assert_eq!(food_source(5, f32::NAN, false), 55, "NaN reads as no bonus");
    }

    #[test]
    fn the_food_component_saturation_is_an_amount_not_a_modifier() {
        // Measured in game at 11cd443: bread's component carries saturation
        // 6.0 (= 5 * 0.6 * 2), so the modifier upstream's formula wants is
        // amount / (2 * nutrition). One bread must come back to exactly 91.
        assert!((saturation_modifier(5, 6.0) - 0.6).abs() < 1e-6);
        assert_eq!(food_source(5, saturation_modifier(5, 6.0), false), 91);
        assert_eq!(food_source(4, saturation_modifier(4, 2.4), false), 62);
        assert_eq!(
            saturation_modifier(0, 6.0),
            0.0,
            "no nutrition, no modifier"
        );
        assert_eq!(saturation_modifier(5, f32::NAN), 0.0);
    }

    #[test]
    fn the_mycelial_link_feeds_every_forty_ticks() {
        assert_eq!(
            MYCELIAL_PERIOD, 40,
            "MycelialSourcelinkTile.tick: gameTime % 40"
        );
        assert!(intake_due(0));
        assert!(intake_due(40));
        assert!(intake_due(400));
        assert!(!intake_due(39));
        assert!(!intake_due(41));
    }

    #[test]
    fn coal_is_worth_a_hundred_thirty_three_source() {
        // VolcanicSourcelinkTile.getSourceValue: burnTime / 12, coal 1600.
        assert_eq!(fuel_source(1600), 133);
    }

    #[test]
    fn fuel_source_follows_burn_time_over_twelve_per_fuel() {
        assert_eq!(fuel_source(1600), 133, "charcoal: 1600 / 12");
        assert_eq!(fuel_source(300), 25, "oak log: 300 / 12");
        assert_eq!(fuel_source(100), 8, "stick: 100 / 12");
        assert_eq!(fuel_source(2400), 200, "blaze rod: 2400 / 12");
        assert_eq!(fuel_source(20_000), 1666, "lava bucket: 20000 / 12");
        assert_eq!(fuel_source(16_000), 1333, "coal block: 16000 / 12");
    }

    #[test]
    fn a_non_fuel_is_worth_nothing_to_the_volcanic_link() {
        assert_eq!(fuel_source(0), 0, "bread has no burn time");
        assert_eq!(fuel_source(-100), 0, "a negative burn time is no fuel");
        assert_eq!(fuel_progress(), 1, "one progress per fuel consumed");
    }

    #[test]
    fn the_volcanic_link_feeds_every_twenty_ticks() {
        assert_eq!(
            VOLCANIC_PERIOD, 20,
            "VolcanicSourcelinkTile.tick: gameTime % 20"
        );
        assert!(volcanic_intake_due(0));
        assert!(volcanic_intake_due(20));
        assert!(volcanic_intake_due(400));
        assert!(!volcanic_intake_due(19));
        assert!(!volcanic_intake_due(21));
    }

    fn effect(id: &str, duration: i32, amplifier: i32) -> PotionEffect {
        PotionEffect {
            id: id.to_string(),
            duration,
            amplifier,
        }
    }

    #[test]
    fn an_empty_potion_is_worth_the_base_seventy_five() {
        // AlchemicalSourcelinkTile.tick: int source = 75, then per-effect adds.
        assert_eq!(potion_source(&[]), 75);
    }

    #[test]
    fn one_custom_effect_adds_duration_amplifier_and_flat() {
        // 75 + 1200/50 + 0*250 + 150 = 249.
        assert_eq!(potion_source(&[effect("minecraft:strength", 1200, 0)]), 249);
        // 75 + 3600/50 + 1*250 + 150 = 547.
        assert_eq!(potion_source(&[effect("minecraft:strength", 3600, 1)]), 547);
    }

    #[test]
    fn two_distinct_effects_multiply_by_two_point_one_squared() {
        // base 75 + (24+150) + (12+150) = 411; distinct=2: (int)(411 * 2.1^2) = 1812.
        let effects = [
            effect("minecraft:strength", 1200, 0),
            effect("minecraft:speed", 600, 0),
        ];
        assert_eq!(potion_source(&effects), 1812);
    }

    #[test]
    fn the_same_effect_twice_does_not_multiply() {
        let effects = [
            effect("minecraft:strength", 1200, 0),
            effect("minecraft:strength", 1200, 0),
        ];
        assert_eq!(potion_source(&effects), 423, "75 + 2*(24+150), distinct=1");
    }

    #[test]
    fn the_alchemical_link_feeds_every_twenty_ticks() {
        assert_eq!(ALCHEMICAL_PERIOD, 20, "gameTime % 20 == 0");
        assert!(alchemical_intake_due(0));
        assert!(alchemical_intake_due(20));
        assert!(alchemical_intake_due(400));
        assert!(!alchemical_intake_due(19));
        assert!(!alchemical_intake_due(21));
    }

    #[test]
    fn the_alchemical_guard_follows_can_accept_source() {
        assert!(alchemical_accepts(0, 249), "an empty link always accepts");
        assert!(alchemical_accepts(100, 249), "room left accepts");
        assert!(
            !alchemical_accepts(LINK_CAPACITY, 249),
            "a full link refuses"
        );
        assert!(!alchemical_accepts(0, 0), "no value, no drain");
    }

    #[test]
    fn a_potion_jar_only_drains_at_a_hundred_or_more() {
        // findNearbyPotion: tile.getAmount() >= 100.
        assert!(!potion_jar_ready(0));
        assert!(!potion_jar_ready(99));
        assert!(potion_jar_ready(100));
        assert!(potion_jar_ready(POTION_JAR_CAPACITY));
    }

    #[test]
    fn a_potion_jar_accepts_only_matching_valid_contents() {
        let strength = PotionContents {
            potion: String::new(),
            effects: vec![effect("minecraft:strength", 1200, 0)],
        };
        let water = PotionContents {
            potion: "minecraft:water".to_string(),
            effects: vec![],
        };
        let empty = PotionContents::default();
        assert!(
            potion_can_accept(0, &empty, &strength),
            "an empty jar takes any valid contents"
        );
        assert!(
            potion_can_accept(500, &strength, &strength),
            "the same contents top up"
        );
        assert!(
            !potion_can_accept(500, &strength, &water),
            "water is never valid jar contents"
        );
        assert!(
            !potion_can_accept(POTION_JAR_CAPACITY, &strength, &strength),
            "a full jar takes no more"
        );
    }

    #[test]
    fn potion_fill_adds_and_clamps_at_capacity() {
        assert_eq!(potion_add(0, POTION_JAR_DRAIN), 100);
        assert_eq!(potion_add(9_950, 100), POTION_JAR_CAPACITY);
        assert_eq!(potion_add(-5, 100), 100, "a negative fill reads as empty");
    }

    #[test]
    fn potion_remove_drains_and_clears_at_zero() {
        assert_eq!(potion_remove(100, 100), (0, true));
        assert_eq!(potion_remove(250, 100), (150, false));
        assert_eq!(potion_remove(50, 100), (0, true), "never below zero");
    }
}
