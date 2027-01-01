// The pure half of the Super Factory Manager port: the SFML subset it runs and
// the item moves one program tick makes.
//
// Injected into the game as `crate::game::sfm` and built standalone as this
// crate's library, so every number and rule here is unit-tested without a
// world. Nothing in this file touches the game.
//
// Behaviour read from Super Factory Manager 4.34.0 (`ca.teamdman.sfml.ast`:
// `Program`, `TimerTrigger`, `Interval`, `InputStatement`, `OutputStatement`,
// `IfStatement`, `BoolExpr`, the `Bool*` forms, `SetOperator`,
// `ComparisonOperator`, `ResourceLimit`, `Limit`, `LabelAccess`, `Side`;
// `ca.teamdman.sfm.common.
// program`: `ProgramContext`, the four input/output trackers, `LimitedInputSlot`,
// `LimitedOutputSlot`; `ca.teamdman.sfm.common.blockentity.ManagerBlockEntity`).
// See `../../FINDINGS.md`.

/// Ticks in one SFML `SECOND` (`Interval` counts game ticks, 20 a second).
pub const TICKS_PER_SECOND: u64 = 20;

/// A block position in the level the program runs in.
pub type Pos = [i32; 3];

/// What a slot or a move carries: an item stack or a fluid tank. A resource id's
/// first field is this type (`SFMResourceTypes`: `sfm:item`, `sfm:fluid`), and
/// the type decides which capability the glue reads and writes for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceKind {
    /// An item slot (`sfm:item`): an item id and a stack count.
    #[default]
    Item,
    /// A fluid tank (`sfm:fluid`): a fluid id and an amount in millibuckets.
    Fluid,
}

impl ResourceKind {
    /// The resource type id upstream gives this kind, as (namespace, name).
    pub fn type_id(self) -> (&'static str, &'static str) {
        match self {
            ResourceKind::Item => ("sfm", "item"),
            ResourceKind::Fluid => ("sfm", "fluid"),
        }
    }
}

/// What a buffer block holds, from upstream's `BufferBlockEntityContents`: every
/// resource type has its own handler, but only one of them can be non-empty at a
/// time, and a new type is offered only while the buffer is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BufferContents {
    /// The stored item: its id and count (the item handler's one slot).
    pub item: Option<(String, u32)>,
    /// The stored fluid: its id and millibuckets (the fluid handler's one tank).
    pub fluid: Option<(String, u32)>,
}

impl BufferContents {
    /// One item stack in the item slot (vanilla's stack limit, `ItemStackHandler`).
    pub const ITEM_CAPACITY: u32 = 64;
    /// The fluid tank's capacity: an `int`'s worth of millibuckets (`FluidTank(i32::MAX)`).
    pub const FLUID_CAPACITY: u32 = i32::MAX as u32;

    /// How much of `kind` the buffer holds at most.
    pub fn capacity(kind: ResourceKind) -> u32 {
        match kind {
            ResourceKind::Item => Self::ITEM_CAPACITY,
            ResourceKind::Fluid => Self::FLUID_CAPACITY,
        }
    }

    /// The stored pair of `kind`.
    fn stored(&mut self, kind: ResourceKind) -> &mut Option<(String, u32)> {
        match kind {
            ResourceKind::Item => &mut self.item,
            ResourceKind::Fluid => &mut self.fluid,
        }
    }

    /// Whether nothing is held.
    pub fn is_empty(&self) -> bool {
        self.item.is_none() && self.fluid.is_none()
    }

    /// Which kind is held, if any.
    pub fn kind(&self) -> Option<ResourceKind> {
        match (self.item.is_some(), self.fluid.is_some()) {
            (true, _) => Some(ResourceKind::Item),
            (false, true) => Some(ResourceKind::Fluid),
            (false, false) => None,
        }
    }

    /// Whether the `kind` handler is offered: it holds that kind, or the buffer
    /// is empty (upstream's `getCapability` answers an empty handler only while
    /// every handler is empty).
    pub fn offers(&self, kind: ResourceKind) -> bool {
        self.is_empty() || self.kind() == Some(kind)
    }

    /// Takes up to `amount` of `resource` of `kind`: 0 for the other kind, 0 for
    /// a different resource, and no more than the capacity left.
    pub fn insert(&mut self, kind: ResourceKind, resource: &str, amount: u32) -> u32 {
        if !self.offers(kind) {
            return 0;
        }
        let capacity = Self::capacity(kind);
        let stored = self.stored(kind);
        match stored {
            Some((id, held)) if id == resource => {
                let accepted = amount.min(capacity.saturating_sub(*held));
                *held += accepted;
                accepted
            }
            Some(_) => 0,
            None => {
                let accepted = amount.min(capacity);
                *stored = Some((resource.to_owned(), accepted));
                accepted
            }
        }
    }

    /// Gives up to `amount` of `resource` of `kind` back: 0 for the other kind or
    /// another resource. An emptied buffer holds nothing again.
    pub fn extract(&mut self, kind: ResourceKind, resource: &str, amount: u32) -> u32 {
        let stored = self.stored(kind);
        let Some((id, held)) = stored else {
            return 0;
        };
        if id != resource {
            return 0;
        }
        let taken = amount.min(*held);
        *held -= taken;
        if *held == 0 {
            *stored = None;
        }
        taken
    }

    /// The block state's `resource` value: the held kind's name, `unknown` when empty
    /// (upstream's `ContainedResource`).
    pub fn state_word(&self) -> &'static str {
        match self.kind() {
            Some(ResourceKind::Item) => "item",
            Some(ResourceKind::Fluid) => "fluid",
            None => "unknown",
        }
    }
}

/// The sides an SFML statement may name, in `Direction::ALL`'s order
/// (`down`, `up`, `north`, `south`, `west`, `east`), which the game's
/// `Direction` indexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Down,
    Up,
    North,
    South,
    West,
    East,
    /// `FRONT`: the direction the block's own `facing` property names.
    Front,
    /// `BACK`: the direction opposite `FRONT`.
    Back,
    /// `LEFT`: `FRONT` turned clockwise (upstream's `Direction.getClockWise`).
    Left,
    /// `RIGHT`: `FRONT` turned counter-clockwise.
    Right,
}

impl Side {
    /// The side's index in the game's `Direction::ALL`.
    ///
    /// The relative sides (`FRONT`/`BACK`/`LEFT`/`RIGHT`) resolve against the
    /// target block's own `facing` property, passed as the same index
    /// (upstream's `Side.resolve` reads `HORIZONTAL_FACING`, else `FACING`):
    /// `FRONT` is the facing, `BACK` its opposite, `LEFT`/`RIGHT` the
    /// clockwise/counter-clockwise turn. A block without a facing leaves them
    /// unresolved, as does `LEFT`/`RIGHT` on a vertically-facing block
    /// (upstream catches the rotation exception). An absolute side ignores it.
    pub fn index(self, facing: Option<u8>) -> Option<u8> {
        match self {
            Side::Down => Some(0),
            Side::Up => Some(1),
            Side::North => Some(2),
            Side::South => Some(3),
            Side::West => Some(4),
            Side::East => Some(5),
            Side::Front => facing,
            Side::Back => facing.map(opposite),
            Side::Left => facing.and_then(clockwise),
            Side::Right => facing.and_then(counter_clockwise),
        }
    }
}

/// The opposite direction (`Direction.getOpposite`): `BACK` from a facing.
fn opposite(side: u8) -> u8 {
    match side {
        0 => 1, // down -> up
        1 => 0, // up -> down
        2 => 3, // north -> south
        3 => 2, // south -> north
        4 => 5, // west -> east
        5 => 4, // east -> west
        other => other,
    }
}

/// One quarter turn clockwise (`Direction.getClockWise`): `LEFT` from a facing.
/// A vertical direction has no clockwise turn (upstream catches the exception,
/// the fix for its issue #445).
fn clockwise(side: u8) -> Option<u8> {
    match side {
        2 => Some(5), // north -> east
        5 => Some(3), // east -> south
        3 => Some(4), // south -> west
        4 => Some(2), // west -> north
        _ => None,
    }
}

/// One quarter turn counter-clockwise (`Direction.getCounterClockWise`):
/// `RIGHT` from a facing. A vertical direction has no turn either.
fn counter_clockwise(side: u8) -> Option<u8> {
    match side {
        2 => Some(4), // north -> west
        4 => Some(3), // west -> south
        3 => Some(5), // south -> east
        5 => Some(2), // east -> north
        _ => None,
    }
}

/// One observed container slot: a position, the side it was reached through,
/// its slot number, what it holds and whether that side may take it.
///
/// A slot is an item stack (the `ITEMS` capability) or a fluid tank (the
/// `FLUIDS` capability, in millibuckets); `kind` says which and `resource` is
/// its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub pos: Pos,
    pub side: u8,
    pub index: usize,
    /// Whether this is an item slot or a fluid tank.
    pub kind: ResourceKind,
    /// The resource id: an item id, or a fluid id for a tank.
    pub resource: String,
    pub count: u64,
    pub can_take: bool,
}

/// One label on a position, as the manager's label table holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labelled {
    pub label: String,
    pub pos: Pos,
}

/// The label gun's click mode: upstream's modifier keys, chosen by command here
/// (the pin has no mod keybinds, so `/sfm gun mode` is the stand-in).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GunMode {
    /// Plain click: put the active label on the target, or take it off.
    #[default]
    Toggle,
    /// On a manager: copy its labels back onto the gun.
    Pull,
    /// Take the active label off the targets.
    Clear,
    /// Adopt a target's label as the active one.
    Pick,
}

impl GunMode {
    /// Every mode, in the order `/sfm gun mode` lists them.
    pub const ALL: [GunMode; 4] = [
        GunMode::Toggle,
        GunMode::Pull,
        GunMode::Clear,
        GunMode::Pick,
    ];

    /// Reads a mode name (`toggle`, `pull`, `clear`, `pick`), case-insensitively.
    pub fn parse(text: &str) -> Option<GunMode> {
        match text.trim().to_ascii_lowercase().as_str() {
            "toggle" => Some(GunMode::Toggle),
            "pull" => Some(GunMode::Pull),
            "clear" => Some(GunMode::Clear),
            "pick" => Some(GunMode::Pick),
            _ => None,
        }
    }

    /// The mode's command name.
    pub fn name(self) -> &'static str {
        match self {
            GunMode::Toggle => "toggle",
            GunMode::Pull => "pull",
            GunMode::Clear => "clear",
            GunMode::Pick => "pick",
        }
    }
}

/// The manager's label table: one label → the positions it names.
///
/// Upstream keeps it in `LabelPositionHolder` on the program disk
/// (`LabelPositionHolder.java`); the port keeps the same shape in the
/// manager's saved compound and in the disk's payload, so one type serves both
/// and the label-gun rules (toggle one label on a block, merge a gun's table
/// into the manager's) are testable without a world.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelTable {
    entries: std::collections::BTreeMap<String, std::collections::BTreeSet<Pos>>,
}

impl LabelTable {
    /// Whether no label names any position.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Put `pos` under `label`. False when that label already names it.
    pub fn add(&mut self, label: &str, pos: Pos) -> bool {
        self.entries
            .entry(label.to_owned())
            .or_default()
            .insert(pos)
    }

    /// Take `pos` off `label`; a label with nothing left goes away. False when
    /// it did not name it.
    pub fn remove(&mut self, label: &str, pos: Pos) -> bool {
        let Some(positions) = self.entries.get_mut(label) else {
            return false;
        };
        let removed = positions.remove(&pos);
        if positions.is_empty() {
            self.entries.remove(label);
        }
        removed
    }

    /// Add `pos` under `label` when missing, remove it when there: the label
    /// gun's click. Answers whether the label now names it.
    pub fn toggle(&mut self, label: &str, pos: Pos) -> bool {
        if self.remove(label, pos) {
            false
        } else {
            self.add(label, pos);
            true
        }
    }

    /// Take every entry of `other` that this table lacks. Answers how many
    /// (label, position) pairs were new: the gun's push to the manager.
    pub fn merge(&mut self, other: &LabelTable) -> usize {
        let mut added = 0;
        for (label, positions) in &other.entries {
            for pos in positions {
                if self.add(label, *pos) {
                    added += 1;
                }
            }
        }
        added
    }

    /// The positions `label` names, sorted.
    pub fn positions(&self, label: &str) -> Option<&std::collections::BTreeSet<Pos>> {
        self.entries.get(label)
    }

    /// Every label with its positions, sorted by label.
    pub fn labels(&self) -> impl Iterator<Item = (&str, &std::collections::BTreeSet<Pos>)> {
        self.entries
            .iter()
            .map(|(label, positions)| (label.as_str(), positions))
    }

    /// How many (label, position) pairs the table holds.
    pub fn count(&self) -> usize {
        self.entries
            .values()
            .map(std::collections::BTreeSet::len)
            .sum()
    }

    /// One entry per (label, position), sorted by label then position.
    pub fn to_labelled(&self) -> Vec<Labelled> {
        self.entries
            .iter()
            .flat_map(|(label, positions)| {
                positions.iter().map(|pos| Labelled {
                    label: label.clone(),
                    pos: *pos,
                })
            })
            .collect()
    }

    /// Toggle `label` over `targets` as one gesture: when any target lacks it,
    /// put it on every target; otherwise take it off every target (upstream's
    /// `LabelGunToggleLabelAction`). Answers whether the label is now on; None
    /// when there is no active label or no target.
    pub fn toggle_targets(&mut self, label: &str, targets: &[Pos]) -> Option<bool> {
        if label.is_empty() || targets.is_empty() {
            return None;
        }
        let any_missing = targets.iter().any(|pos| {
            self.entries
                .get(label)
                .is_none_or(|positions| !positions.contains(pos))
        });
        if any_missing {
            for pos in targets {
                self.add(label, *pos);
            }
            Some(true)
        } else {
            for pos in targets {
                self.remove(label, *pos);
            }
            Some(false)
        }
    }

    /// Take `label` off every target. Answers how many (label, position) pairs
    /// went (upstream's `LabelGunUnsetBlockLabelsAction`).
    pub fn clear_targets(&mut self, label: &str, targets: &[Pos]) -> usize {
        let mut removed = 0;
        for pos in targets {
            if self.remove(label, *pos) {
                removed += 1;
            }
        }
        removed
    }

    /// The label a pick adopts: among the labels naming any target, the one
    /// after `active` sorted and wrapping (the first when `active` is not among
    /// them; upstream's `LabelGunPickLabelAction`). None when no target carries
    /// a label.
    pub fn pick_next(&self, active: &str, targets: &[Pos]) -> Option<String> {
        let mut labels: Vec<&str> = Vec::new();
        for (label, positions) in &self.entries {
            if targets.iter().any(|pos| positions.contains(pos)) {
                labels.push(label.as_str());
            }
        }
        // The map iterates sorted by label already.
        let index = labels
            .iter()
            .position(|label| *label == active)
            .map_or(0, |index| (index + 1) % labels.len());
        labels.get(index).map(|label| (*label).to_owned())
    }
}

/// What one program tick sees.
///
/// The glue builds it from the manager's cable network (which positions the
/// network reaches, upstream's `CableNetwork`), its label table (upstream keeps
/// it on the disk, `LabelPositionHolder`) and every labelled container's slots
/// through each side.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct World {
    /// The positions the manager's network reaches: its cables and managers,
    /// and the blocks touching them. Sorted.
    pub reachable: Vec<Pos>,
    /// The manager's labels. Sorted by label then position.
    pub labels: Vec<Labelled>,
    /// The slots of the labelled, reachable containers. Sorted by position,
    /// side and slot number.
    pub slots: Vec<Slot>,
    /// The strongest redstone signal reaching the manager block this tick
    /// (vanilla's `SignalGetter.getBestNeighborSignal`), 0 to 15: what a
    /// `REDSTONE` condition compares (upstream's `BoolRedstone` reads it at the
    /// manager's position).
    pub redstone: i32,
    /// The item tags of the slots above (vanilla's `Holder.tags()`), which a
    /// `WITH TAG` clause matches. Empty when the game could not resolve them.
    pub tags: TagTable,
    /// The `facing` state property of the labelled blocks that have one, as a
    /// `Direction::ALL` index: what `LEFT`/`RIGHT`/`FRONT`/`BACK` resolve
    /// through (upstream's `Side.resolve`). A block without one is absent.
    pub facing: Vec<(Pos, u8)>,
}

impl World {
    /// The reachable positions carrying `label`, in position order.
    pub fn labelled(&self, label: &str) -> Vec<Pos> {
        self.labels
            .iter()
            .filter(|entry| entry.label == label && self.reachable.contains(&entry.pos))
            .map(|entry| entry.pos)
            .collect()
    }

    /// The slots at `pos` reached through `side`.
    pub fn slots_at(&self, pos: Pos, side: u8) -> Vec<&Slot> {
        self.slots
            .iter()
            .filter(|slot| slot.pos == pos && slot.side == side)
            .collect()
    }

    /// The sides of `pos` whose list of slots is not empty, in `Side::ALL`
    /// order: a block reached from several sides (a chest) is one container.
    pub fn sides_with_slots(&self, pos: Pos) -> Vec<u8> {
        (0..6)
            .filter(|side| {
                self.slots
                    .iter()
                    .any(|slot| slot.pos == pos && slot.side == *side)
            })
            .collect()
    }

    /// The `facing` recorded at `pos`, if its block has one.
    pub fn facing_at(&self, pos: Pos) -> Option<u8> {
        self.facing
            .iter()
            .find(|(at, _)| *at == pos)
            .map(|(_, facing)| *facing)
    }
}

/// One resource move a program tick makes: how much of `resource` may go from
/// one container side to another. The glue runs it through the capability of
/// the move's `kind` (`ITEMS` or `FLUIDS`), moving resource by resource and
/// keeping what the target refuses, so a move never loses anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub from: Pos,
    pub from_side: u8,
    /// The source slot a `SLOTS` range selected: the glue extracts from that
    /// exact slot instead of the first one holding the resource.
    pub from_slot: Option<usize>,
    pub to: Pos,
    pub to_side: u8,
    /// The target slot an `EMPTY SLOTS IN` or `SLOTS` statement selected: the
    /// glue inserts there instead of letting the handler choose.
    pub to_slot: Option<usize>,
    /// What the move carries: an item stack or a fluid tank.
    pub kind: ResourceKind,
    /// The resource id: an item id, or a fluid id for a tank.
    pub resource: String,
    pub max: u64,
}

/// A resource id pattern.
///
/// A **bare** token without a type field keeps the port's own rule: `` * ``
/// matches any run of characters, a bare id without a namespace is
/// `minecraft:`'s, and anything else is exact. A token with a type field
/// (3-4 colon parts, `fluid::`, `sfm:fluid:*:water`) or a **quoted** token is
/// upstream's `ResourceIdentifier` (`SFML.g4`: `resourceId : (identifier)
/// (COLON …)? # Resource | string # StringResource`):
/// `ResourceIdentifier.fromString` splits it on `:` into a resource type and a
/// resource namespace and name, and each resource part is a Java regex when it
/// holds a regex metacharacter, else a case-insensitive exact string
/// (`RegexCache.buildPredicate`). The port reads the regex subset documented
/// on [`Regex`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(PatternKind);

#[derive(Debug, Clone, PartialEq, Eq)]
enum PatternKind {
    /// A bare token with no type field: the port's own exact/glob rule, an item.
    Id(String),
    /// A token naming a resource type (3-4 colon parts) or any quoted token:
    /// upstream's `ResourceIdentifier` fields.
    Typed {
        /// The resource type's namespace (`sfm`).
        type_namespace: String,
        /// The resource type's name (`item`, `fluid`).
        type_name: String,
        namespace: Matcher,
        name: Matcher,
    },
}

/// One part of a quoted resource id: upstream's `RegexCache.buildPredicate`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Matcher {
    /// The `.*` upstream gives a one-part pattern's namespace.
    Any,
    /// No metacharacter: `equalsIgnoreCase`.
    Exact(String),
    /// A metacharacter: a full-match Java-style regex, in the subset.
    Regex(Regex),
}

impl Matcher {
    fn from_part(part: &str) -> Result<Matcher, String> {
        if has_metacharacters(part) {
            Regex::parse(part)
                .map(Matcher::Regex)
                .map_err(|message| format!("regex \"{part}\": {message}"))
        } else {
            Ok(Matcher::Exact(part.to_owned()))
        }
    }

    fn matches(&self, text: &str) -> bool {
        match self {
            Matcher::Any => true,
            Matcher::Exact(expected) => expected.eq_ignore_ascii_case(text),
            Matcher::Regex(regex) => regex.matches(text),
        }
    }

    /// A tag-matcher part (`ASTBuilder.visitTagMatcher`): upstream first turns
    /// every `*` into `.*`, then applies the same regex-or-exact rule.
    fn from_tag(part: &str) -> Result<Matcher, String> {
        Matcher::from_part(&part.replace('*', ".*"))
    }

    /// Upstream's deep-match-all: the path element `**` (its `.*.*` after the
    /// replacement), which matches the rest of the path.
    fn is_deep(&self) -> bool {
        matches!(self, Matcher::Regex(regex) if regex.source == ".*.*")
    }
}

/// Upstream's `RegexCache.isRegexPattern`: one of these makes a part a regex.
fn has_metacharacters(text: &str) -> bool {
    text.chars()
        .any(|character| ".?*+^$[](){}|\\".contains(character))
}

impl Pattern {
    /// Reads one resource token: a bare token keeps the port's rule, a typed
    /// or quoted one is upstream's `ResourceIdentifier` (`SFML.g4`:
    /// `resourceId : (identifier) (COLON …)? # Resource | string # StringResource`).
    ///
    /// Upstream's unquoted rewrite (`ASTBuilder.visitResource`) runs first: a
    /// `::` keeps an empty part, a trailing `:` means `*`, and `*` is a regex
    /// run. Then the text splits on `:` into 1-4 parts: `type`, `namespace`,
    /// `name` from the right, with the type defaulting to `sfm:item`
    /// (`ResourceIdentifier.fromString`).
    fn new(token: &str) -> Result<Pattern, String> {
        if !is_quoted(token) {
            if token.matches(':').count() < 2 {
                return Ok(Pattern(PatternKind::Id(token.to_owned())));
            }
            let mut text = token.replace("::", ":*:");
            if text.ends_with(':') {
                text.push('*');
            }
            let text = text.replace('*', ".*");
            let parts: Vec<&str> = text.split(':').collect();
            return Pattern::typed(&parts);
        }
        let text = unquote(token);
        let parts: Vec<&str> = text.split(':').collect();
        Pattern::typed(&parts)
    }

    /// The typed pattern of 1-4 colon parts: a part is a regex when it holds a
    /// metacharacter, else an exact string (`RegexCache.buildPredicate`), and a
    /// one-part pattern's namespace is `.*`.
    fn typed(parts: &[&str]) -> Result<Pattern, String> {
        let full_match = Matcher::from_part;
        let (type_namespace, type_name, namespace, name) = match parts {
            [name] => (
                "sfm".to_owned(),
                "item".to_owned(),
                Matcher::Any,
                full_match(name)?,
            ),
            [namespace, name] => (
                "sfm".to_owned(),
                "item".to_owned(),
                full_match(namespace)?,
                full_match(name)?,
            ),
            [resource_type, namespace, name] => (
                "sfm".to_owned(),
                resource_type.to_ascii_lowercase(),
                full_match(namespace)?,
                full_match(name)?,
            ),
            [type_namespace, resource_type, namespace, name] => (
                type_namespace.to_ascii_lowercase(),
                resource_type.to_ascii_lowercase(),
                full_match(namespace)?,
                full_match(name)?,
            ),
            _ => {
                return Err(format!(
                    "{} names more than four resource fields",
                    parts.join(":")
                ));
            }
        };
        Ok(Pattern(PatternKind::Typed {
            type_namespace,
            type_name,
            namespace,
            name,
        }))
    }

    /// Whether `resource` (`minecraft:iron_ingot`) of `kind` matches. A bare
    /// token is an item id; a typed one must name the kind's resource type
    /// (`sfm:item` / `sfm:fluid`) and then read the id.
    pub fn matches(&self, kind: ResourceKind, resource: &str) -> bool {
        match &self.0 {
            PatternKind::Id(pattern) => {
                if kind != ResourceKind::Item {
                    return false;
                }
                if pattern.contains('*') {
                    return glob(pattern, resource);
                }
                if pattern.contains(':') {
                    return pattern == resource;
                }
                resource == pattern || resource.strip_prefix("minecraft:") == Some(pattern)
            }
            PatternKind::Typed {
                type_namespace,
                type_name,
                namespace,
                name,
            } => {
                let (kind_namespace, kind_name) = kind.type_id();
                type_namespace.eq_ignore_ascii_case(kind_namespace)
                    && type_name.eq_ignore_ascii_case(kind_name)
                    && {
                        let (id_namespace, id_name) =
                            resource.split_once(':').unwrap_or(("", resource));
                        namespace.matches(id_namespace) && name.matches(id_name)
                    }
            }
        }
    }
}

/// A regular expression in the subset this port reads.
///
/// Upstream compiles a resource-id part with Java's `Pattern` when it holds a
/// metacharacter. The port cannot add a regex crate (the pin's lock is the
/// dependency allow list), so it reads this documented subset: literals, `.`,
/// character classes (`[a-z]`, `[^…]`), the quantifiers `*` `+` `?` and
/// `{n}` `{n,}` `{n,m}`, groups `(…)` with `|`, escapes (a metacharacter as a
/// literal, `\n` `\t` `\r`, and `\d` `\w` `\s` with their negations), and `^`
/// `$` at the two ends only (matching is a full match either way, as Java's
/// `asMatchPredicate` is). Anything else is refused, never matched
/// differently.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Regex {
    /// The pattern as written (kept for Debug and equality).
    source: String,
    program: RegexNode,
}

/// One parsed regex node.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RegexNode {
    /// Matches the empty string (an anchor, or an empty branch).
    Empty,
    Literal(char),
    /// `.`: any one character.
    Any,
    /// `[…]`: one character in (or, negated, out of) the ranges.
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
    Sequence(Vec<RegexNode>),
    Alternate(Vec<RegexNode>),
    Repeat {
        node: Box<RegexNode>,
        min: usize,
        max: Option<usize>,
    },
}

impl Regex {
    fn parse(source: &str) -> Result<Regex, String> {
        let mut parser = RegexParser {
            chars: source.chars().collect(),
            index: 0,
        };
        let program = parser.alternation()?;
        if let Some(leftover) = parser.peek() {
            return Err(format!("a regex has an unmatched {leftover:?}"));
        }
        Ok(Regex {
            source: source.to_owned(),
            program,
        })
    }

    /// Whether `text` matches the whole pattern (Java's `asMatchPredicate`).
    fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        regex_ends(&self.program, &text, 0).contains(&text.len())
    }
}

/// A recursive-descent reader over one regex.
struct RegexParser {
    chars: Vec<char>,
    index: usize,
}

impl RegexParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.index).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.index + offset).copied()
    }

    fn next(&mut self) -> Option<char> {
        let character = self.peek();
        if character.is_some() {
            self.index += 1;
        }
        character
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn alternation(&mut self) -> Result<RegexNode, String> {
        let mut options = vec![self.sequence()?];
        while self.eat('|') {
            options.push(self.sequence()?);
        }
        Ok(if options.len() == 1 {
            options.pop().expect("one option")
        } else {
            RegexNode::Alternate(options)
        })
    }

    fn sequence(&mut self) -> Result<RegexNode, String> {
        let mut nodes = Vec::new();
        while let Some(character) = self.peek() {
            if character == '|' || character == ')' {
                break;
            }
            nodes.push(self.repeated()?);
        }
        Ok(match nodes.len() {
            0 => RegexNode::Empty,
            1 => nodes.pop().expect("one node"),
            _ => RegexNode::Sequence(nodes),
        })
    }

    fn repeated(&mut self) -> Result<RegexNode, String> {
        let mut node = self.atom()?;
        loop {
            match self.peek() {
                Some('*') => {
                    self.index += 1;
                    node = RegexNode::Repeat {
                        node: Box::new(node),
                        min: 0,
                        max: None,
                    };
                }
                Some('+') => {
                    self.index += 1;
                    node = RegexNode::Repeat {
                        node: Box::new(node),
                        min: 1,
                        max: None,
                    };
                }
                Some('?') => {
                    self.index += 1;
                    node = RegexNode::Repeat {
                        node: Box::new(node),
                        min: 0,
                        max: Some(1),
                    };
                }
                Some('{') => {
                    let (min, max) = self.braces()?;
                    node = RegexNode::Repeat {
                        node: Box::new(node),
                        min,
                        max,
                    };
                }
                _ => return Ok(node),
            }
        }
    }

    /// `{n}`, `{n,}` or `{n,m}` after an atom.
    fn braces(&mut self) -> Result<(usize, Option<usize>), String> {
        self.index += 1; // the '{'
        let min = self
            .number()
            .ok_or_else(|| "a repetition needs a number inside {…}".to_owned())?;
        let max = if self.eat(',') {
            if self.peek() == Some('}') {
                None
            } else {
                Some(
                    self.number()
                        .ok_or_else(|| "a repetition needs a number after its comma".to_owned())?,
                )
            }
        } else {
            Some(min)
        };
        if !self.eat('}') {
            return Err("a repetition is never closed".to_owned());
        }
        if let Some(max) = max
            && max < min
        {
            return Err(format!(
                "the repetition {{{min},{max}}} ends before it starts"
            ));
        }
        Ok((min, max))
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.index;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.index += 1;
        }
        if self.index == start {
            return None;
        }
        self.chars[start..self.index]
            .iter()
            .collect::<String>()
            .parse()
            .ok()
    }

    fn atom(&mut self) -> Result<RegexNode, String> {
        let Some(character) = self.next() else {
            return Err("a regex ends after a quantifier".to_owned());
        };
        match character {
            '(' => {
                if self.peek() == Some('?') {
                    return Err("inline flags (?…) are not in this regex subset".to_owned());
                }
                let inner = self.alternation()?;
                if !self.eat(')') {
                    return Err("a regex group is never closed".to_owned());
                }
                Ok(inner)
            }
            '[' => self.class(),
            '.' => Ok(RegexNode::Any),
            '\\' => self.escape(),
            '^' => {
                if self.index == 1 {
                    Ok(RegexNode::Empty)
                } else {
                    Err("^ is only read at the start of a regex".to_owned())
                }
            }
            '$' => {
                if self.index == self.chars.len() {
                    Ok(RegexNode::Empty)
                } else {
                    Err("$ is only read at the end of a regex".to_owned())
                }
            }
            '*' | '+' | '?' => Err(format!("the quantifier {character} has nothing before it")),
            ')' => Err("a regex has an unmatched ')'".to_owned()),
            '{' => Err("a repetition needs something before it".to_owned()),
            other => Ok(RegexNode::Literal(other)),
        }
    }

    /// The node after a `\`.
    fn escape(&mut self) -> Result<RegexNode, String> {
        let Some(character) = self.next() else {
            return Err("a regex ends after a backslash".to_owned());
        };
        Ok(match character {
            'd' => digit_class(false),
            'D' => digit_class(true),
            'w' => word_class(false),
            'W' => word_class(true),
            's' => space_class(false),
            'S' => space_class(true),
            'n' => RegexNode::Literal('\n'),
            't' => RegexNode::Literal('\t'),
            'r' => RegexNode::Literal('\r'),
            other => RegexNode::Literal(other),
        })
    }

    /// `[…]`, the `[` already consumed.
    fn class(&mut self) -> Result<RegexNode, String> {
        let negated = self.eat('^');
        let mut ranges: Vec<(char, char)> = Vec::new();
        let mut first = true;
        loop {
            let Some(character) = self.peek() else {
                return Err("a regex class is never closed".to_owned());
            };
            if character == ']' && !first {
                self.index += 1;
                break;
            }
            first = false;
            let start = match self.next() {
                Some('\\') => match self.escape()? {
                    RegexNode::Class {
                        negated: false,
                        ranges: inner,
                    } => {
                        ranges.extend(inner);
                        continue;
                    }
                    RegexNode::Literal(character) => character,
                    _ => return Err("this escape is not read inside a class".to_owned()),
                },
                Some(character) => character,
                None => return Err("a regex class is never closed".to_owned()),
            };
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|next| next != ']') {
                self.index += 1;
                let end = match self.next() {
                    Some('\\') => match self.escape()? {
                        RegexNode::Literal(character) => character,
                        _ => return Err("a class range ends at one character".to_owned()),
                    },
                    Some(character) => character,
                    None => return Err("a class range has no end".to_owned()),
                };
                if end < start {
                    return Err(format!(
                        "the class range {start}-{end} ends before it starts"
                    ));
                }
                ranges.push((start, end));
            } else {
                ranges.push((start, start));
            }
        }
        if ranges.is_empty() {
            return Err("a regex class names nothing".to_owned());
        }
        Ok(RegexNode::Class { negated, ranges })
    }
}

fn digit_class(negated: bool) -> RegexNode {
    RegexNode::Class {
        negated,
        ranges: vec![('0', '9')],
    }
}

fn word_class(negated: bool) -> RegexNode {
    RegexNode::Class {
        negated,
        ranges: vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')],
    }
}

fn space_class(negated: bool) -> RegexNode {
    RegexNode::Class {
        negated,
        ranges: vec![(' ', ' '), ('\t', '\t'), ('\n', '\n'), ('\r', '\r')],
    }
}

/// Every end position `node` can reach from `start` in `text`.
fn regex_ends(node: &RegexNode, text: &[char], start: usize) -> Vec<usize> {
    match node {
        RegexNode::Empty => vec![start],
        RegexNode::Literal(expected) => {
            if text.get(start) == Some(expected) {
                vec![start + 1]
            } else {
                Vec::new()
            }
        }
        RegexNode::Any => {
            if start < text.len() {
                vec![start + 1]
            } else {
                Vec::new()
            }
        }
        RegexNode::Class { negated, ranges } => match text.get(start) {
            Some(character)
                if ranges
                    .iter()
                    .any(|(first, last)| (*first..=*last).contains(character))
                    != *negated =>
            {
                vec![start + 1]
            }
            _ => Vec::new(),
        },
        RegexNode::Sequence(nodes) => {
            let mut positions = vec![start];
            for node in nodes {
                positions = sorted_dedup(
                    positions
                        .iter()
                        .flat_map(|&position| regex_ends(node, text, position))
                        .collect(),
                );
                if positions.is_empty() {
                    break;
                }
            }
            positions
        }
        RegexNode::Alternate(options) => sorted_dedup(
            options
                .iter()
                .flat_map(|option| regex_ends(option, text, start))
                .collect(),
        ),
        RegexNode::Repeat { node, min, max } => {
            let mut results = Vec::new();
            let mut positions = vec![start];
            let mut count = 0usize;
            loop {
                if count >= *min {
                    results.extend(positions.iter().copied());
                }
                if max.is_some_and(|max| count >= max) || count > text.len() {
                    break;
                }
                let next = sorted_dedup(
                    positions
                        .iter()
                        .flat_map(|&position| regex_ends(node, text, position))
                        .collect(),
                );
                if next.is_empty() {
                    break;
                }
                if next == positions {
                    // Repeating an empty match adds no position; it still
                    // satisfies a minimum.
                    if count < *min {
                        results.extend(next.iter().copied());
                    }
                    break;
                }
                positions = next;
                count += 1;
            }
            sorted_dedup(results)
        }
    }
}

fn sorted_dedup(mut positions: Vec<usize>) -> Vec<usize> {
    positions.sort_unstable();
    positions.dedup();
    positions
}

/// `*` matches any run of characters; everything else is literal.
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if index == 0 {
            let Some(after) = rest.strip_prefix(part) else {
                return false;
            };
            rest = after;
        } else if index == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// The tags the game resolved for a program tick: a resource kind, an id and
/// the tag ids it belongs to (vanilla's `Holder.tags()` for items,
/// `FluidState.getTags()` for fluids), sorted. A `WITH TAG` clause matches
/// against it; the glue fills it from the pin's merged-tag service, and a world
/// without tags (a unit test) matches no tag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagTable(Vec<(ResourceKind, String, Vec<String>)>);

impl TagTable {
    /// Builds the table from `(kind, id, tag ids)` triples, merging an id's
    /// entries, sorting each tag list and the table itself.
    pub fn new(entries: impl IntoIterator<Item = (ResourceKind, String, Vec<String>)>) -> TagTable {
        let mut table: Vec<(ResourceKind, String, Vec<String>)> = Vec::new();
        for (kind, resource, tags) in entries {
            match table
                .iter_mut()
                .find(|(seen_kind, id, _)| *seen_kind == kind && *id == resource)
            {
                Some((_, _, list)) => list.extend(tags),
                None => table.push((kind, resource, tags)),
            }
        }
        for (_, _, tags) in &mut table {
            tags.sort();
            tags.dedup();
        }
        table.sort();
        TagTable(table)
    }

    /// The tag ids `resource` of `kind` belongs to; empty for one with none
    /// (the empty id no slot holds).
    pub fn tags_of(&self, kind: ResourceKind, resource: &str) -> &[String] {
        match self
            .0
            .iter()
            .find(|(seen_kind, id, _)| *seen_kind == kind && id == resource)
        {
            Some((_, _, tags)) => tags,
            None => &[],
        }
    }
}

/// A tag id pattern: upstream's `TagMatcher` (`SFML.g4`:
/// `tagMatcher : identifier COLON identifier (SLASH identifier)*
/// | identifier (SLASH identifier)*`).
///
/// Every identifier is `*`-expanded to `.*` and read as a full regex when it
/// holds a metacharacter, else as a case-insensitive exact string
/// (`RegexCache.buildPredicate`). A path element `**` matches the rest of the
/// path (`TagMatcher.testPath`), and a pattern written without a namespace
/// matches any namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagMatcher {
    namespace: Matcher,
    path: Vec<Matcher>,
}

impl TagMatcher {
    /// Reads one tag token (`minecraft:planks`, `c:ingots/*`, `#logs/**`).
    fn new(token: &str) -> Result<TagMatcher, String> {
        let text = token.strip_prefix('#').unwrap_or(token);
        if text.is_empty() {
            return Err("TAG needs a tag name".to_owned());
        }
        let (namespace, path) = match text.split_once(':') {
            Some((namespace, path)) => (Some(namespace), path),
            None => (None, text),
        };
        if namespace == Some("") {
            return Err(format!("\"{text}\" has an empty namespace"));
        }
        let namespace = match namespace {
            Some(namespace) => Matcher::from_tag(namespace)?,
            None => Matcher::Any,
        };
        let mut elements = Vec::new();
        for element in path.split('/') {
            if element.is_empty() {
                return Err(format!("\"{text}\" has an empty path element"));
            }
            elements.push(Matcher::from_tag(element)?);
        }
        Ok(TagMatcher {
            namespace,
            path: elements,
        })
    }

    /// Whether `tag` (`minecraft:planks`, `c:ingots/iron`) matches.
    fn matches(&self, tag: &str) -> bool {
        let (namespace, path) = tag.split_once(':').unwrap_or(("", tag));
        let elements: Vec<&str> = path.split('/').collect();
        // Upstream fails when the tag has fewer path elements than the pattern.
        if elements.len() < self.path.len() || !self.namespace.matches(namespace) {
            return false;
        }
        for (index, element) in elements.iter().enumerate() {
            // More tag elements than pattern elements fails (upstream), unless
            // a `**` already matched the rest.
            let Some(pattern) = self.path.get(index) else {
                return false;
            };
            if pattern.is_deep() {
                return true;
            }
            if !pattern.matches(element) {
                return false;
            }
        }
        true
    }
}

/// `WITH <clause>` / `WITHOUT <clause>`: upstream's `With`. The clause is a
/// boolean combination of tag matchers, and `WITHOUT` negates the whole clause.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct With {
    clause: WithClause,
    without: bool,
}

/// The boolean clause inside a [`With`] (upstream's `WithClause` family).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum WithClause {
    /// No `WITH` at all: every stack matches (upstream's `WithAlwaysTrue`).
    #[default]
    AlwaysTrue,
    Tag(TagMatcher),
    Not(Box<WithClause>),
    And(Box<WithClause>, Box<WithClause>),
    Or(Box<WithClause>, Box<WithClause>),
}

impl With {
    /// Whether `resource` of `kind` passes: its tags are tested against the
    /// clause, and `WITHOUT` negates the whole answer (upstream's
    /// `With.matchesStack`).
    fn matches(&self, kind: ResourceKind, resource: &str, tags: &TagTable) -> bool {
        self.clause.matches(kind, resource, tags) != self.without
    }
}

impl WithClause {
    fn matches(&self, kind: ResourceKind, resource: &str, tags: &TagTable) -> bool {
        match self {
            WithClause::AlwaysTrue => true,
            WithClause::Tag(matcher) => tags
                .tags_of(kind, resource)
                .iter()
                .any(|tag| matcher.matches(tag)),
            WithClause::Not(inner) => !inner.matches(kind, resource, tags),
            WithClause::And(left, right) => {
                left.matches(kind, resource, tags) && right.matches(kind, resource, tags)
            }
            WithClause::Or(left, right) => {
                left.matches(kind, resource, tags) || right.matches(kind, resource, tags)
            }
        }
    }
}

/// What an `INPUT`/`OUTPUT` statement takes or gives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// The ids it accepts; empty means every id.
    pub ids: Vec<Pattern>,
    /// The ids it leaves alone (`EXCEPT`).
    pub except: Vec<Pattern>,
    /// `WITH`/`WITHOUT` after the resource ids (upstream `ResourceLimit.with`).
    pub with: With,
}

impl Filter {
    /// Whether `resource` is one this statement handles as an item: the id
    /// patterns accept it, its tags pass the `WITH` clause, and no `EXCEPT`
    /// pattern names it.
    pub fn matches(&self, resource: &str, tags: &TagTable) -> bool {
        self.matches_resource(ResourceKind::Item, resource, tags)
    }

    /// Whether `resource` of `kind` is one this statement handles: the id
    /// patterns accept it, its tags pass the `WITH` clause, and no `EXCEPT`
    /// pattern names it.
    ///
    /// An entry with no resource id is upstream's `MATCH_ALL`, an **item**
    /// identifier (`ResourceIdentifier.MATCH_ALL` is built with the item
    /// type), so it never reads a fluid tank.
    pub fn matches_resource(&self, kind: ResourceKind, resource: &str, tags: &TagTable) -> bool {
        let accepted = if self.ids.is_empty() {
            kind == ResourceKind::Item
        } else {
            self.ids
                .iter()
                .any(|pattern| pattern.matches(kind, resource))
        };
        accepted
            && self.with.matches(kind, resource, tags)
            && !self
                .except
                .iter()
                .any(|pattern| pattern.matches(kind, resource))
    }
}

/// A quantity or retention budget: one total shared by every resource id, or
/// one per matching id (`EACH`), or none at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Budget {
    Unlimited,
    Shared(u64),
    Each(u64),
}

impl Budget {
    /// What is left of this budget for `item` after `spent`.
    fn left(self, item: &str, spent: &Spent) -> u64 {
        match self {
            Budget::Unlimited => u64::MAX,
            Budget::Shared(total) => total.saturating_sub(spent.total),
            Budget::Each(total) => total.saturating_sub(spent.of(item)),
        }
    }
}

/// What a budget has been spent on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Spent {
    total: u64,
    by_item: Vec<(String, u64)>,
}

impl Spent {
    fn of(&self, item: &str) -> u64 {
        self.by_item
            .iter()
            .find(|(id, _)| id == item)
            .map_or(0, |(_, amount)| *amount)
    }

    fn add(&mut self, item: &str, amount: u64) {
        self.total = self.total.saturating_add(amount);
        match self.by_item.iter_mut().find(|(id, _)| id == item) {
            Some((_, total)) => *total = total.saturating_add(amount),
            None => self.by_item.push((item.to_owned(), amount)),
        }
    }
}

/// The slots a statement names: `SLOTS 1`, `SLOTS 1-3`, `SLOTS 0,2-4`
/// (inclusive ranges; upstream's `slotqualifier : (SLOTS | SLOT) rangeset`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotRanges(Vec<(usize, usize)>);

impl SlotRanges {
    /// Whether `index` is one of the named slots.
    pub fn contains(&self, index: usize) -> bool {
        self.0
            .iter()
            .any(|(start, end)| (*start..=*end).contains(&index))
    }
}

/// What `ROUND ROBIN` rotates over: every labelled block, or the label list
/// (upstream's `RoundRobin.Behaviour`; the grammar is
/// `roundrobin : ROUND ROBIN BY (LABEL | BLOCK)`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RoundRobinBehaviour {
    /// No modifier: every labelled block is used.
    #[default]
    Unmodified,
    /// One block per execution, rotating over the expanded block list.
    ByBlock,
    /// One label per execution, rotating over the label list; every block of
    /// the chosen label is used.
    ByLabel,
}

/// `ROUND ROBIN BY BLOCK|BY LABEL` after a label access: use one target per
/// execution and rotate the pick, instead of using every target each time.
///
/// Upstream keeps the cursor (`nextIndex`) inside the parsed `RoundRobin`
/// node, so it lives and dies with the compiled program and is never saved;
/// the port keeps the same cursor here, in the manager's unsaved tick state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoundRobin {
    behaviour: RoundRobinBehaviour,
    /// Executions so far: upstream's `nextIndex`, advanced once per execution.
    next: usize,
}

impl RoundRobin {
    /// What this modifier rotates over.
    pub fn behaviour(&self) -> RoundRobinBehaviour {
        self.behaviour
    }

    /// The positions a label access reaches this execution, advancing the
    /// cursor: upstream's `RoundRobin.getPositionsForLabels`.
    fn positions(&mut self, labels: &[String], world: &World) -> Vec<Pos> {
        match self.behaviour {
            RoundRobinBehaviour::Unmodified => labels
                .iter()
                .flat_map(|label| world.labelled(label))
                .collect(),
            RoundRobinBehaviour::ByLabel => match self.advance(labels.len()) {
                // One label: every block it names.
                Some(index) => labels
                    .get(index)
                    .map(|label| world.labelled(label))
                    .unwrap_or_default(),
                None => Vec::new(),
            },
            RoundRobinBehaviour::ByBlock => {
                // Every labelled block once, in label then position order, and
                // one of them per execution.
                let mut seen: std::collections::BTreeSet<Pos> = std::collections::BTreeSet::new();
                let mut candidates: Vec<Pos> = Vec::new();
                for label in labels {
                    for pos in world.labelled(label) {
                        if seen.insert(pos) {
                            candidates.push(pos);
                        }
                    }
                }
                match self.advance(candidates.len()) {
                    Some(index) => vec![candidates[index]],
                    None => Vec::new(),
                }
            }
        }
    }

    /// The index this execution uses, then one step: upstream's
    /// `nextIndex++ % length`. An empty list uses no index and does not step.
    fn advance(&mut self, length: usize) -> Option<usize> {
        if length == 0 {
            return None;
        }
        let index = self.next % length;
        self.next = self.next.wrapping_add(1);
        Some(index)
    }
}

/// How a `HAS` condition combines the per-block results (upstream's
/// `SetOperator`): the comparison on the overall count, or a count of the
/// blocks whose own comparison holds. The grammar's `setOp` is optional and
/// defaults to `OVERALL` (`ASTBuilder.visitSetOp`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SetOperator {
    /// The comparison on the total across every block (the default).
    #[default]
    Overall,
    /// At least one block satisfies it.
    Some,
    /// Every block satisfies it; no block at all is vacuously true
    /// (upstream's `allMatch` on an empty stream).
    Every,
    /// Exactly one block satisfies it.
    One,
    /// At most one block satisfies it.
    Lone,
}

impl SetOperator {
    /// Reads a set operator word (`EACH` is upstream's alias for `EVERY`).
    fn parse(word: &str) -> Option<SetOperator> {
        match word.to_ascii_uppercase().as_str() {
            "OVERALL" => Some(SetOperator::Overall),
            "SOME" => Some(SetOperator::Some),
            "EVERY" | "EACH" => Some(SetOperator::Every),
            "ONE" => Some(SetOperator::One),
            "LONE" => Some(SetOperator::Lone),
            _ => None,
        }
    }
}

/// How a `HAS` condition compares a count (upstream's `ComparisonOperator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Greater,
    Lesser,
    Equal,
    LesserOrEqual,
    GreaterOrEqual,
}

impl Comparison {
    /// Reads a comparison word or symbol (`GT`/`>`, `LT`/`<`, `EQ`/`=`,
    /// `LE`/`<=`, `GE`/`>=`).
    fn parse(word: &str) -> Option<Comparison> {
        match word.to_ascii_uppercase().as_str() {
            "GT" | ">" => Some(Comparison::Greater),
            "LT" | "<" => Some(Comparison::Lesser),
            "EQ" | "=" => Some(Comparison::Equal),
            "LE" | "<=" => Some(Comparison::LesserOrEqual),
            "GE" | ">=" => Some(Comparison::GreaterOrEqual),
            _ => None,
        }
    }

    fn test(self, left: u64, right: u64) -> bool {
        match self {
            Comparison::Greater => left > right,
            Comparison::Lesser => left < right,
            Comparison::Equal => left == right,
            Comparison::LesserOrEqual => left <= right,
            Comparison::GreaterOrEqual => left >= right,
        }
    }
}

/// A block access of a condition: the labels, the sides and the slots it reads.
/// It is the grammar's `labelAccess` without `ROUND ROBIN`, which a condition
/// refuses in this slice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Access {
    pub labels: Vec<String>,
    pub sides: Vec<Side>,
    pub slots: Option<SlotRanges>,
}

/// `[setOp] <access> HAS <comparison> <number> [resources] [WITH …] [EXCEPT …]`,
/// upstream's `BoolHas`: the condition holds per the set operator over what the
/// labelled blocks hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Has {
    pub set: SetOperator,
    pub access: Access,
    pub comparison: Comparison,
    pub quantity: u64,
    pub filter: Filter,
}

/// A condition of an `IF` statement (upstream's `BoolExpr`): the boolean
/// operators, `TRUE`/`FALSE`, the `HAS` form and the `REDSTONE` signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoolExpr {
    True,
    False,
    Not(Box<BoolExpr>),
    And(Box<BoolExpr>, Box<BoolExpr>),
    Or(Box<BoolExpr>, Box<BoolExpr>),
    Has(Box<Has>),
    /// `REDSTONE [<comparison> <number>]`: the manager block's strongest
    /// neighbour signal tested against the number (upstream's `BoolRedstone`).
    /// The comparison defaults to `>= 0`, as `ASTBuilder.visitBooleanRedstone`
    /// sets it when the program omits it.
    Redstone {
        comparison: Comparison,
        quantity: u64,
    },
}

impl BoolExpr {
    /// Whether the condition holds on this tick's snapshot (upstream's
    /// `BoolExpr.test`).
    pub fn test(&self, world: &World) -> bool {
        match self {
            BoolExpr::True => true,
            BoolExpr::False => false,
            BoolExpr::Not(inner) => !inner.test(world),
            BoolExpr::And(left, right) => left.test(world) && right.test(world),
            BoolExpr::Or(left, right) => left.test(world) || right.test(world),
            BoolExpr::Has(has) => has.test(world),
            BoolExpr::Redstone {
                comparison,
                quantity,
            } => comparison.test(u64::try_from(world.redstone).unwrap_or(0), *quantity),
        }
    }
}

impl Has {
    /// Upstream's `BoolHas.test`: each labelled position's own count gets the
    /// comparison, the total gets it once, and the set operator combines them.
    fn test(&self, world: &World) -> bool {
        let mut overall = 0u64;
        let mut results: Vec<bool> = Vec::new();
        for label in &self.access.labels {
            // Every labelled position is tested, reachable or not: upstream
            // reads the label's positions and an unreachable one simply holds
            // nothing (its capability is refused). One entry per (label, pos).
            for entry in world.labels.iter().filter(|entry| entry.label == *label) {
                let mut held = 0u64;
                for side in resolve_sides(&self.access.sides, world, entry.pos) {
                    for slot in world.slots_at(entry.pos, side) {
                        if self
                            .access
                            .slots
                            .as_ref()
                            .is_some_and(|range| !range.contains(slot.index))
                        {
                            continue;
                        }
                        if self
                            .filter
                            .matches_resource(slot.kind, &slot.resource, &world.tags)
                        {
                            held = held.saturating_add(slot.count);
                        }
                    }
                }
                overall = overall.saturating_add(held);
                results.push(self.comparison.test(held, self.quantity));
            }
        }
        match self.set {
            SetOperator::Overall => self.comparison.test(overall, self.quantity),
            SetOperator::Some => results.iter().any(|satisfied| *satisfied),
            SetOperator::Every => results.iter().all(|satisfied| *satisfied),
            SetOperator::One => results.iter().filter(|satisfied| **satisfied).count() == 1,
            SetOperator::Lone => results.iter().filter(|satisfied| **satisfied).count() <= 1,
        }
    }
}

/// One entry of a statement's resource-limit list (upstream's `ResourceLimit`):
/// its own id filter with `WITH` clause, and its own quantity/retention budgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceLimit {
    pub quantity: Budget,
    pub retention: Budget,
    pub filter: Filter,
}

/// An `INPUT` or `OUTPUT` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Io {
    /// The comma-separated resource-limit list (upstream's
    /// `inputResourceLimits`/`outputResourceLimits`): every entry is its own
    /// tracker. `EXCEPT` is copied into each entry's filter because it is
    /// statement-wide upstream (`ResourceLimits.withExclusions`).
    pub limits: Vec<ResourceLimit>,
    /// The labels the statement names.
    pub labels: Vec<String>,
    /// The sides it names; empty means every side.
    pub sides: Vec<Side>,
    /// `EACH` after `FROM`/`TO`: a separate tracker per block. Parsed and
    /// recorded, but inert in this slice (recorded gap).
    pub each_block: bool,
    /// `EMPTY SLOTS IN`: keep only the empty slots of the named blocks.
    pub empty_slots: bool,
    /// `SLOTS <rangeset>` after the label access: keep only the named slots.
    pub slots: Option<SlotRanges>,
    /// `ROUND ROBIN BY BLOCK|BY LABEL` after the label list: rotate the pick.
    pub round_robin: RoundRobin,
}

/// One statement of a trigger's block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Input(Io),
    Output(Io),
    /// `FORGET [<labels>]`: drop what the inputs gathered from those source
    /// blocks, so a later `OUTPUT` moves nothing of it; no label drops
    /// everything (upstream's `USED_LABELS`).
    Forget {
        labels: Vec<String>,
    },
    /// `IF <condition> THEN … [ELSE …] END`: runs one block or the other.
    If(Box<IfStatement>),
}

/// One parsed `IF` (upstream's `IfStatement`): the condition and the two
/// blocks. An `ELSE IF` chain is a nested `IF` in the `else_block`, as
/// upstream's parser builds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfStatement {
    pub condition: BoolExpr,
    pub then_block: Vec<Statement>,
    pub else_block: Vec<Statement>,
}

/// Which clock an `EVERY` interval reads (upstream's `Interval.IntervalAlignment`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IntervalAlignment {
    /// The manager's own tick counter (upstream's default).
    #[default]
    Local,
    /// The level's game time (`GLOBAL`).
    Global,
}

/// One parsed `EVERY` interval (upstream's `Interval`): the modulus, the clock
/// it is taken on and the residue that fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    /// The modulus in game ticks (`SECONDS` counts 20; 1 when no number is written).
    pub ticks: u64,
    /// Which clock the modulus is taken on.
    pub alignment: IntervalAlignment,
    /// The residue that fires: `clock % ticks == offset` (upstream's `shouldTick`).
    pub offset: u64,
}

impl Interval {
    /// Upstream's `Interval.shouldTick`: the residue on the interval's clock.
    fn fires(self, clocks: Clocks) -> bool {
        let clock = match self.alignment {
            IntervalAlignment::Local => Some(clocks.manager_tick),
            IntervalAlignment::Global => clocks.game_time,
        };
        self.ticks > 0 && clock.is_some_and(|tick| tick % self.ticks == self.offset)
    }
}

/// The two clocks one program tick reads (upstream's `Interval` alignments).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clocks {
    /// The manager's own tick counter, the one `/sfm tick` sets.
    pub manager_tick: u64,
    /// The level's game time (`Level.getGameTime`); `None` when the level is
    /// not in place, so a `GLOBAL` interval never fires.
    pub game_time: Option<u64>,
}

/// What makes a trigger run its block (upstream's `Trigger` kinds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    /// `EVERY <interval> …`: fires when the interval's clock reaches its residue.
    Timer(Interval),
    /// `EVERY REDSTONE PULSE`: fires once per unprocessed redstone pulse.
    Redstone,
}

/// `EVERY <interval> DO … END` or `EVERY REDSTONE PULSE DO … END`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    pub statements: Vec<Statement>,
}

/// A parsed program: its name and its triggers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    pub name: Option<String>,
    pub triggers: Vec<Trigger>,
}

impl Program {
    /// Parses SFML.
    ///
    /// # Errors
    ///
    /// A line this slice cannot read: an unknown keyword, a trigger or `IF`
    /// that never ends, a statement outside a trigger, a number that is not
    /// one, a condition the grammar refuses.
    pub fn parse(text: &str) -> Result<Program, ParseError> {
        let mut program = Program::default();
        let mut scopes: Vec<Scope> = Vec::new();
        let mut condition: Option<ConditionDraft> = None;
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let tokens = tokenise(raw).map_err(|message| ParseError { line, message })?;
            let error = |message: String| ParseError { line, message };
            // A condition runs over its lines until THEN: every token belongs
            // to it until then.
            if let Some(draft) = condition.take() {
                condition = feed_condition(draft, &tokens, &mut scopes)?;
                continue;
            }
            let Some(first) = tokens.first() else {
                continue;
            };
            let keyword = first.to_ascii_uppercase();
            if scopes.is_empty() {
                match keyword.as_str() {
                    "NAME" => {
                        let name = tokens
                            .get(1)
                            .ok_or_else(|| error("NAME needs a name".into()))?;
                        program.name = Some(unquote(name).to_owned());
                    }
                    "EVERY" => scopes.push(Scope::Trigger(parse_every(&tokens).map_err(error)?)),
                    _ => {
                        return Err(error(format!(
                            "{keyword} outside EVERY … DO … END, which this slice needs first"
                        )));
                    }
                }
                continue;
            }
            match keyword.as_str() {
                "END" => match scopes.pop() {
                    Some(Scope::Trigger(trigger)) => program.triggers.push(trigger),
                    Some(Scope::If(frame)) => {
                        push_statement(&mut scopes, frame.build()).map_err(error)?
                    }
                    None => unreachable!("scopes is not empty here"),
                },
                "IF" => {
                    let draft = ConditionDraft {
                        words: Vec::new(),
                        line,
                        chained: false,
                    };
                    condition = feed_condition(draft, &tokens[1..], &mut scopes)?;
                }
                "ELSE" => {
                    let chained = tokens.get(1).is_some_and(|word| is_keyword(word, "IF"));
                    let already = match scopes.last() {
                        Some(Scope::If(frame)) => frame.otherwise.is_some(),
                        _ => return Err(error("ELSE without IF".into())),
                    };
                    if already {
                        return Err(error("a second ELSE in one IF".into()));
                    }
                    if chained {
                        let draft = ConditionDraft {
                            words: Vec::new(),
                            line,
                            chained: true,
                        };
                        condition = feed_condition(draft, &tokens[2..], &mut scopes)?;
                    } else if let Some(Scope::If(frame)) = scopes.last_mut() {
                        frame.otherwise = Some(Vec::new());
                    }
                }
                "FORGET" => push_statement(
                    &mut scopes,
                    Statement::Forget {
                        labels: parse_forget(&tokens[1..]),
                    },
                )
                .map_err(error)?,
                "INPUT" => push_statement(
                    &mut scopes,
                    Statement::Input(parse_io(&tokens).map_err(error)?),
                )
                .map_err(error)?,
                "OUTPUT" => push_statement(
                    &mut scopes,
                    Statement::Output(parse_io(&tokens).map_err(error)?),
                )
                .map_err(error)?,
                _ => {
                    return Err(error(format!(
                        "{keyword} is not a statement this slice runs"
                    )));
                }
            }
        }
        if let Some(draft) = condition {
            return Err(ParseError {
                line: draft.line,
                message: "IF … THEN has no THEN".into(),
            });
        }
        if let Some(scope) = scopes.last() {
            return Err(ParseError {
                line: text.lines().count().max(1),
                message: match scope {
                    Scope::Trigger(_) => "EVERY … DO has no END".into(),
                    Scope::If(_) => "IF … THEN has no END".into(),
                },
            });
        }
        Ok(program)
    }

    /// Whether the program can do nothing: no trigger, or triggers with no
    /// statement.
    pub fn is_empty(&self) -> bool {
        self.triggers
            .iter()
            .all(|trigger| trigger.statements.is_empty())
    }
}

/// A program this slice cannot read, with the line it stopped at (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// One open block while parsing: a trigger's own or an `IF`'s.
enum Scope {
    Trigger(Trigger),
    If(IfFrame),
}

/// An `IF` being parsed: one (condition, block) per `IF`/`ELSE IF` branch and
/// `ELSE`'s block once it is read.
struct IfFrame {
    branches: Vec<(BoolExpr, Vec<Statement>)>,
    otherwise: Option<Vec<Statement>>,
}

impl IfFrame {
    /// Folds the branch chain into nested `IF`s, the last branch's else being
    /// `ELSE`'s block (upstream's parser nests an `ELSE IF` the same way).
    fn build(self) -> Statement {
        let mut tail = self.otherwise.unwrap_or_default();
        for (condition, block) in self.branches.into_iter().rev() {
            tail = vec![Statement::If(Box::new(IfStatement {
                condition,
                then_block: block,
                else_block: tail,
            }))];
        }
        tail.pop().expect("an if has a branch")
    }
}

/// An `IF`/`ELSE IF` condition being read across its lines, before `THEN`.
struct ConditionDraft {
    words: Vec<String>,
    /// The line the `IF` started on (errors name it).
    line: usize,
    /// `ELSE IF`: the condition starts a new branch of the open `IF`, not a
    /// new block.
    chained: bool,
}

/// Adds words to a condition being read and finishes it once `THEN` appears:
/// parses the condition and opens its block (or its `ELSE IF` branch). Returns
/// the draft still being read, None once the condition is complete.
fn feed_condition(
    mut draft: ConditionDraft,
    words: &[String],
    scopes: &mut Vec<Scope>,
) -> Result<Option<ConditionDraft>, ParseError> {
    draft.words.extend(split_parens(words));
    let Some(then_at) = draft.words.iter().position(|word| is_keyword(word, "THEN")) else {
        return Ok(Some(draft));
    };
    if then_at + 1 != draft.words.len() {
        return Err(ParseError {
            line: draft.line,
            message: "THEN ends the condition; a statement starts on its own line".into(),
        });
    }
    let words = std::mem::take(&mut draft.words);
    let parsed = parse_condition(&words[..then_at]).map_err(|message| ParseError {
        line: draft.line,
        message,
    })?;
    if draft.chained {
        match scopes.last_mut() {
            Some(Scope::If(frame)) => frame.branches.push((parsed, Vec::new())),
            _ => {
                return Err(ParseError {
                    line: draft.line,
                    message: "ELSE IF without an IF".into(),
                });
            }
        }
    } else {
        scopes.push(Scope::If(IfFrame {
            branches: vec![(parsed, Vec::new())],
            otherwise: None,
        }));
    }
    Ok(None)
}

/// Appends a statement to the block being parsed: the trigger's own or the
/// open `IF`'s current branch (its `ELSE` once read).
fn push_statement(scopes: &mut [Scope], statement: Statement) -> Result<(), String> {
    match scopes.last_mut() {
        Some(Scope::Trigger(trigger)) => trigger.statements.push(statement),
        Some(Scope::If(frame)) => match frame.otherwise.as_mut() {
            Some(block) => block.push(statement),
            None => frame
                .branches
                .last_mut()
                .expect("an if has a branch")
                .1
                .push(statement),
        },
        None => return Err("a statement outside EVERY … DO … END".to_owned()),
    }
    Ok(())
}

/// Whether a trigger runs on this program tick. A timer is upstream's
/// `Interval.shouldTick` on its own clock (the manager tick, or the level's
/// game time for `GLOBAL`) against its offset; the pulse trigger runs while
/// the manager has an unprocessed pulse (upstream's `RedstoneTrigger.shouldTick`).
pub fn due(trigger: &Trigger, clocks: Clocks, redstone_pulses: u32) -> bool {
    executions(trigger, clocks, redstone_pulses) > 0
}

/// How many times a trigger runs its block this tick: once for a due timer,
/// once per pulse for the redstone trigger (upstream's `RedstoneTrigger.tick`
/// loops its block over the manager's unprocessed pulse count).
pub fn executions(trigger: &Trigger, clocks: Clocks, redstone_pulses: u32) -> u32 {
    match trigger.kind {
        TriggerKind::Timer(interval) => u32::from(interval.fires(clocks)),
        TriggerKind::Redstone => redstone_pulses,
    }
}

/// Splits one line into tokens: whitespace and commas separate, `"…"` keeps a
/// token whole (a label with spaces), and `--` starts a comment.
fn tokenise(line: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    fn flush(current: &mut String, tokens: &mut Vec<String>) {
        if !current.is_empty() {
            tokens.push(std::mem::take(current));
        }
    }
    while let Some(character) = chars.next() {
        match character {
            '"' => {
                quoted = !quoted;
                current.push('"');
            }
            '-' if !quoted && chars.peek() == Some(&'-') => break,
            // A comma is a separator, but the resource-limit list needs to know
            // where one was: it stays a token of its own (upstream's COMMA).
            ',' if !quoted => {
                flush(&mut current, &mut tokens);
                tokens.push(",".to_owned());
            }
            ' ' | '\t' if !quoted => flush(&mut current, &mut tokens),
            other => current.push(other),
        }
    }
    if quoted {
        return Err("a quoted string is never closed".into());
    }
    flush(&mut current, &mut tokens);
    Ok(tokens)
}

/// Whether a token was written in quotes (the tokeniser keeps them, so a
/// consumer can tell a quoted resource pattern from a bare one).
fn is_quoted(word: &str) -> bool {
    word.len() >= 2 && word.starts_with('"') && word.ends_with('"')
}

/// A token's value: a quoted token loses its surrounding quotes.
fn unquote(word: &str) -> &str {
    if is_quoted(word) {
        &word[1..word.len() - 1]
    } else {
        word
    }
}

/// `EVERY <interval> (TICKS|SECONDS) DO` or `EVERY REDSTONE PULSE DO`
/// (upstream's `TimerTrigger` and `PulseTrigger`).
fn parse_every(tokens: &[String]) -> Result<Trigger, String> {
    if tokens
        .get(1)
        .is_some_and(|word| is_keyword(word, "REDSTONE"))
    {
        let pulse = tokens
            .get(2)
            .ok_or_else(|| "EVERY REDSTONE needs PULSE".to_owned())?;
        if !is_keyword(pulse, "PULSE") {
            return Err(format!("{pulse} where PULSE belongs"));
        }
        let do_word = tokens
            .get(3)
            .ok_or_else(|| "EVERY REDSTONE PULSE needs DO".to_owned())?
            .to_ascii_uppercase();
        if do_word != "DO" {
            return Err(format!("{do_word} where DO belongs"));
        }
        return Ok(Trigger {
            kind: TriggerKind::Redstone,
            statements: Vec::new(),
        });
    }
    // The interval grammar (upstream's `interval`): an optional number (the
    // modulus, default 1), an optional `GLOBAL`, an optional `+offset`, and the
    // unit. The number may also carry a `g` suffix, which is the GLOBAL form.
    let mut index = 1;
    let mut ticks = 1u64;
    let mut alignment = IntervalAlignment::Local;
    if let Some(word) = tokens.get(index) {
        let number = if word.starts_with('+') {
            None
        } else {
            parse_number(word)
        };
        if let Some(number) = number {
            ticks = number;
            index += 1;
        } else if let Some(number) = parse_number_with_g_suffix(word) {
            ticks = number;
            alignment = IntervalAlignment::Global;
            index += 1;
        }
    }
    if tokens
        .get(index)
        .is_some_and(|word| is_keyword(word, "GLOBAL") || is_keyword(word, "G"))
    {
        alignment = IntervalAlignment::Global;
        index += 1;
    }
    let mut offset = 0u64;
    if let Some(word) = tokens.get(index) {
        if word == "+" {
            let number = tokens
                .get(index + 1)
                .ok_or_else(|| "EVERY + needs a number".to_owned())?;
            offset = parse_number(number).ok_or_else(|| format!("{number} is not an offset"))?;
            index += 2;
        } else if let Some(number) = word.strip_prefix('+') {
            offset = parse_number(number).ok_or_else(|| format!("{word} is not an offset"))?;
            index += 1;
        }
    }
    let unit = tokens
        .get(index)
        .ok_or_else(|| "EVERY needs TICKS or SECONDS".to_owned())?
        .to_ascii_uppercase();
    index += 1;
    let seconds = match unit.as_str() {
        "TICKS" | "TICK" => false,
        "SECONDS" | "SECOND" => true,
        other => return Err(format!("{other} is not TICKS or SECONDS")),
    };
    if seconds {
        ticks = ticks.saturating_mul(TICKS_PER_SECOND);
        offset = offset.saturating_mul(TICKS_PER_SECOND);
    }
    if ticks == 0 {
        return Err("an interval of 0 ticks never fires".into());
    }
    let do_word = tokens
        .get(index)
        .ok_or_else(|| "EVERY … TICKS needs DO".to_owned())?
        .to_ascii_uppercase();
    if do_word != "DO" {
        return Err(format!("{do_word} where DO belongs"));
    }
    Ok(Trigger {
        kind: TriggerKind::Timer(Interval {
            ticks,
            alignment,
            offset,
        }),
        statements: Vec::new(),
    })
}

fn parse_number(word: &str) -> Option<u64> {
    word.parse::<u64>().ok()
}

/// `[0-9]+[gG]`: a number that names `GLOBAL` alignment (upstream's
/// `NUMBER_WITH_G_SUFFIX`).
fn parse_number_with_g_suffix(word: &str) -> Option<u64> {
    let front = word.strip_suffix('g').or_else(|| word.strip_suffix('G'))?;
    parse_number(front)
}

fn is_keyword(token: &str, keyword: &str) -> bool {
    token.eq_ignore_ascii_case(keyword)
}

/// Reads a `WITH`/`WITHOUT` clause starting at `index` (upstream's `with?` on a
/// resource limit or a `HAS` condition): the clause and the index after it.
///
/// Parentheses attached to a word (`(TAG`) are split off for the clause parser
/// ([`split_parens`], the same rule the condition parser uses), and the index
/// the caller gets back always moves past a whole original token.
fn parse_with(words: &[String], index: usize) -> Result<(With, usize), String> {
    let mut logical: Vec<String> = Vec::new();
    let mut owners: Vec<usize> = Vec::new();
    for (offset, token) in words[index..].iter().enumerate() {
        for word in split_parens(std::slice::from_ref(token)) {
            logical.push(word);
            owners.push(index + offset);
        }
    }
    let mut parser = WithParser {
        words: &logical,
        index: 0,
    };
    let with = parser.parse()?;
    // Resume at the first word the clause did not consume, so the caller keeps
    // the tokens after it (FROM, AND, EXCEPT, …).
    let next = owners.get(parser.index).copied().unwrap_or(words.len());
    Ok((with, next))
}

/// A recursive-descent reader over a `WITH` clause. Precedence follows the
/// grammar's alternative order: `NOT` binds tighter than `AND`, which binds
/// tighter than `OR`; parentheses group.
struct WithParser<'a> {
    words: &'a [String],
    index: usize,
}

impl WithParser<'_> {
    fn peek(&self) -> Option<&str> {
        self.words.get(self.index).map(String::as_str)
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        self.peek().is_some_and(|word| is_keyword(word, keyword))
    }

    fn take_keyword(&mut self, keyword: &str) -> bool {
        if self.at_keyword(keyword) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    /// `WITH withClause` or `WITHOUT withClause` (upstream's `With`).
    fn parse(&mut self) -> Result<With, String> {
        let without = if self.take_keyword("WITH") {
            false
        } else if self.take_keyword("WITHOUT") {
            true
        } else {
            return Err("WITH or WITHOUT expected".to_owned());
        };
        let clause = self.disjunction()?;
        Ok(With { clause, without })
    }

    fn disjunction(&mut self) -> Result<WithClause, String> {
        let mut left = self.conjunction()?;
        while self.at_keyword("OR") && self.starts_clause(self.index + 1) {
            self.index += 1;
            let right = self.conjunction()?;
            left = WithClause::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn conjunction(&mut self) -> Result<WithClause, String> {
        let mut left = self.unary()?;
        while self.at_keyword("AND") && self.starts_clause(self.index + 1) {
            self.index += 1;
            let right = self.unary()?;
            left = WithClause::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<WithClause, String> {
        if self.take_keyword("NOT") {
            return Ok(WithClause::Not(Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<WithClause, String> {
        if self.peek() == Some("(") {
            self.index += 1;
            let inner = self.disjunction()?;
            if self.peek() != Some(")") {
                return Err("a WITH parenthesis is never closed".to_owned());
            }
            self.index += 1;
            return Ok(inner);
        }
        let token = self
            .peek()
            .ok_or_else(|| "WITH needs TAG <tag> or #<tag>".to_owned())?;
        let tag = if is_keyword(token, "TAG") {
            self.index += 1;
            self.peek()
                .ok_or_else(|| "TAG needs a tag name".to_owned())?
        } else if token.starts_with('#') {
            token
        } else {
            return Err(format!("{token} is not TAG <tag> or #<tag>"));
        };
        if is_with_keyword(tag) {
            return Err(format!("{tag} is a keyword, not a tag name"));
        }
        let matcher = TagMatcher::new(tag)?;
        self.index += 1;
        Ok(WithClause::Tag(matcher))
    }

    /// Whether a clause can start at `index` (`TAG`, `#tag`, `NOT` or a paren),
    /// so an `AND`/`OR` after a clause is only taken when it belongs to it and
    /// not to the surrounding condition.
    fn starts_clause(&self, index: usize) -> bool {
        self.words.get(index).is_some_and(|word| {
            is_keyword(word, "TAG")
                || word.starts_with('#')
                || is_keyword(word, "NOT")
                || word == "("
        })
    }
}

/// Words that can never be a tag name: the clause's own operators and the
/// statement words around it.
fn is_with_keyword(word: &str) -> bool {
    [
        "WITH", "WITHOUT", "TAG", "AND", "OR", "NOT", "FROM", "TO", "EXCEPT", "THEN", "ELSE",
        "END", "HAS", "DO",
    ]
    .iter()
    .any(|keyword| is_keyword(word, keyword))
}

/// `INPUT … FROM …` or `OUTPUT … TO …`, as `ASTBuilder` reads it.
fn parse_io(tokens: &[String]) -> Result<Io, String> {
    let heading = tokens[0].to_ascii_uppercase();
    let input = heading == "INPUT";
    let mut index = 1;

    // Upstream's defaults (`TAKE_ALL_LEAVE_NONE` for INPUT,
    // `ACCEPT_ALL_WITHOUT_RESTRAINT` for OUTPUT) fill each entry's unset parts.
    let default_quantity = Budget::Unlimited;
    let default_retention = if input {
        Budget::Shared(0)
    } else {
        Budget::Unlimited
    };
    // `resourceLimitList : resourceLimit (COMMA resourceLimit)* COMMA?`
    let mut limits: Vec<ResourceLimit> = Vec::new();
    loop {
        if tokens.get(index).is_none_or(|token| {
            is_keyword(token, "FROM") || is_keyword(token, "TO") || is_keyword(token, "EXCEPT")
        }) {
            break;
        }
        let start = index;
        let mut quantity = None;
        if let Some(amount) = tokens.get(index).and_then(|word| parse_number(word)) {
            quantity = Some(Budget::Shared(amount));
            index += 1;
            if tokens
                .get(index)
                .is_some_and(|token| is_keyword(token, "EACH"))
            {
                quantity = Some(Budget::Each(amount));
                index += 1;
            }
        }
        let mut retention = None;
        if tokens
            .get(index)
            .is_some_and(|token| is_keyword(token, "RETAIN"))
        {
            index += 1;
            let word = tokens
                .get(index)
                .ok_or_else(|| "RETAIN needs a number".to_owned())?;
            let amount = parse_number(word).ok_or_else(|| format!("{word} is not a number"))?;
            index += 1;
            retention = Some(Budget::Shared(amount));
            if tokens
                .get(index)
                .is_some_and(|token| is_keyword(token, "EACH"))
            {
                retention = Some(Budget::Each(amount));
                index += 1;
            }
        }
        let mut ids = Vec::new();
        while let Some(token) = tokens.get(index) {
            if token == ","
                || is_keyword(token, "FROM")
                || is_keyword(token, "TO")
                || is_keyword(token, "EXCEPT")
                || is_keyword(token, "WITH")
                || is_keyword(token, "WITHOUT")
            {
                break;
            }
            ids.push(Pattern::new(token)?);
            index += 1;
        }
        let mut with = With::default();
        if tokens
            .get(index)
            .is_some_and(|token| is_keyword(token, "WITH") || is_keyword(token, "WITHOUT"))
        {
            let (parsed, next) = parse_with(tokens, index)?;
            with = parsed;
            index = next;
        }
        if index == start {
            return Err(format!("{heading} has an empty resource limit"));
        }
        limits.push(ResourceLimit {
            quantity: quantity.unwrap_or(default_quantity),
            retention: retention.unwrap_or(default_retention),
            filter: Filter {
                ids,
                except: Vec::new(),
                with,
            },
        });
        if tokens.get(index).is_some_and(|token| token == ",") {
            index += 1;
            continue;
        }
        break;
    }
    // `resourceExclusion : EXCEPT resourceIdList` is statement-wide: upstream
    // applies it to the whole `ResourceLimits`, so every entry carries it.
    let mut except = Vec::new();
    if tokens
        .get(index)
        .is_some_and(|token| is_keyword(token, "EXCEPT"))
    {
        index += 1;
        while let Some(token) = tokens.get(index) {
            if is_keyword(token, "FROM") || is_keyword(token, "TO") {
                break;
            }
            if token != "," {
                except.push(Pattern::new(token)?);
            }
            index += 1;
        }
    }
    for limit in &mut limits {
        limit.filter.except.clone_from(&except);
    }
    if limits.is_empty() {
        limits.push(ResourceLimit {
            quantity: default_quantity,
            retention: default_retention,
            filter: Filter {
                ids: Vec::new(),
                except,
                with: With::default(),
            },
        });
    }

    let joint = if input { "FROM" } else { "TO" };
    match tokens.get(index) {
        Some(token) if is_keyword(token, joint) => index += 1,
        _ => return Err(format!("{heading} needs {joint} <labels>")),
    }

    // `TO EMPTY SLOTS IN <labels>` (upstream's `emptyslots`, an OUTPUT-only
    // modifier): insert only into the empty slots of the named blocks.
    let mut empty_slots = false;
    if !input
        && tokens
            .get(index)
            .is_some_and(|token| is_keyword(token, "EMPTY"))
    {
        let slots = tokens
            .get(index + 1)
            .is_some_and(|token| is_keyword(token, "SLOTS") || is_keyword(token, "SLOT"));
        let in_word = tokens
            .get(index + 2)
            .is_some_and(|token| is_keyword(token, "IN"));
        if !slots || !in_word {
            return Err("EMPTY needs SLOTS IN after TO".into());
        }
        empty_slots = true;
        index += 3;
    }

    let mut each_block = false;
    if tokens
        .get(index)
        .is_some_and(|token| is_keyword(token, "EACH"))
    {
        each_block = true;
        index += 1;
    }

    // The slot qualifier: `SLOTS <rangeset>` (or `SLOT`) trails the label
    // access, after the side qualifier (the jar's slots_and_sides template:
    // `from a top, west side slots 0,1,3-4`).
    // `ROUND ROBIN BY BLOCK|BY LABEL` trails the label list (upstream's
    // `labelAccess : label (COMMA label)* roundrobin? sidequalifier? slotqualifier?`,
    // `roundrobin : ROUND ROBIN BY (LABEL | BLOCK)`).
    let mut rest: Vec<String> = tokens[index..].to_vec();
    let mut round_robin = RoundRobin::default();
    if let Some(at) = rest.iter().position(|token| is_keyword(token, "ROUND")) {
        let tail = &rest[at + 1..];
        let robin = tail.first().is_some_and(|token| is_keyword(token, "ROBIN"));
        let by = tail.get(1).is_some_and(|token| is_keyword(token, "BY"));
        if !robin || !by {
            return Err("ROUND ROBIN needs BY BLOCK or BY LABEL".into());
        }
        round_robin.behaviour = match tail
            .get(2)
            .map(|token| token.to_ascii_uppercase())
            .as_deref()
        {
            Some("BLOCK") => RoundRobinBehaviour::ByBlock,
            Some("LABEL") => RoundRobinBehaviour::ByLabel,
            Some(other) => return Err(format!("ROUND ROBIN BY {other} is not BLOCK or LABEL")),
            None => return Err("ROUND ROBIN needs BY BLOCK or BY LABEL".into()),
        };
        rest.drain(at..at + 4);
    }

    // The label access: labels, a `SIDE` list and `SLOTS` ranges (the jar's
    // slots_and_sides template: `from a top, west side slots 0,1,3-4`).
    let Access {
        labels,
        sides,
        slots,
    } = split_label_access(&rest)?;
    for word in &labels {
        if is_keyword(word, "EMPTY") || is_keyword(word, "IN") {
            return Err(
                "EMPTY SLOTS IN is an OUTPUT modifier; it belongs right after TO, before the labels"
                    .into(),
            );
        }
    }
    if labels.is_empty() {
        return Err(format!("{heading} names no label"));
    }

    Ok(Io {
        limits,
        labels,
        sides,
        each_block,
        empty_slots,
        slots,
        round_robin,
    })
}

/// One `SLOTS` item: `n` or the inclusive range `n-m`.
fn parse_slot_range(word: &str) -> Result<(usize, usize), String> {
    let (start, end) = match word.split_once('-') {
        Some((start, end)) => (start, end),
        None => (word, word),
    };
    let not_a_number = || format!("{word} is not a slot number or range");
    let start: usize = start.parse().map_err(|_| not_a_number())?;
    let end: usize = end.parse().map_err(|_| not_a_number())?;
    if end < start {
        return Err(format!("the slot range {word} ends before it starts"));
    }
    Ok((start, end))
}

fn parse_side(word: &str) -> Result<Side, String> {
    match word.to_ascii_uppercase().as_str() {
        "TOP" => Ok(Side::Up),
        "BOTTOM" => Ok(Side::Down),
        "NORTH" => Ok(Side::North),
        "SOUTH" => Ok(Side::South),
        "WEST" => Ok(Side::West),
        "EAST" => Ok(Side::East),
        "LEFT" => Ok(Side::Left),
        "RIGHT" => Ok(Side::Right),
        "FRONT" => Ok(Side::Front),
        "BACK" => Ok(Side::Back),
        other => Err(format!("{other} is not a side")),
    }
}

/// Splits parentheses off condition words: the tokeniser keeps `(a` whole, but
/// the condition grammar has `(` and `)` as their own tokens.
fn split_parens(tokens: &[String]) -> Vec<String> {
    let mut words = Vec::new();
    for token in tokens {
        // A quoted token is one value (a quoted regex may hold parentheses);
        // only bare words have their parentheses split off.
        if is_quoted(token) {
            words.push(token.clone());
            continue;
        }
        let mut rest = token.as_str();
        while let Some(stripped) = rest.strip_prefix('(') {
            words.push("(".to_owned());
            rest = stripped;
        }
        let mut closing = 0;
        while let Some(stripped) = rest.strip_suffix(')') {
            closing += 1;
            rest = stripped;
        }
        if !rest.is_empty() {
            words.push(rest.to_owned());
        }
        for _ in 0..closing {
            words.push(")".to_owned());
        }
    }
    words
}

/// Parses a condition from its words (upstream's `boolexpr`).
fn parse_condition(words: &[String]) -> Result<BoolExpr, String> {
    let mut parser = ConditionParser { words, index: 0 };
    let condition = parser.disjunction()?;
    if let Some(left) = words.get(parser.index) {
        return Err(format!("{left} is not part of the condition"));
    }
    Ok(condition)
}

/// A recursive-descent reader over condition words. Precedence follows the
/// grammar's alternative order: `NOT` binds tighter than `AND`, which binds
/// tighter than `OR`; `HAS` is a primary.
struct ConditionParser<'a> {
    words: &'a [String],
    index: usize,
}

impl ConditionParser<'_> {
    fn peek(&self) -> Option<&str> {
        self.words.get(self.index).map(String::as_str)
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        self.peek().is_some_and(|word| is_keyword(word, keyword))
    }

    fn take_keyword(&mut self, keyword: &str) -> bool {
        if self.at_keyword(keyword) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn disjunction(&mut self) -> Result<BoolExpr, String> {
        let mut left = self.conjunction()?;
        while self.take_keyword("OR") {
            let right = self.conjunction()?;
            left = BoolExpr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn conjunction(&mut self) -> Result<BoolExpr, String> {
        let mut left = self.unary()?;
        while self.take_keyword("AND") {
            let right = self.unary()?;
            left = BoolExpr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<BoolExpr, String> {
        if self.take_keyword("NOT") {
            return Ok(BoolExpr::Not(Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<BoolExpr, String> {
        if self.take_keyword("TRUE") {
            return Ok(BoolExpr::True);
        }
        if self.take_keyword("FALSE") {
            return Ok(BoolExpr::False);
        }
        if self.peek() == Some("(") {
            self.index += 1;
            let inner = self.disjunction()?;
            if self.peek() != Some(")") {
                return Err("a condition parenthesis is never closed".to_owned());
            }
            self.index += 1;
            return Ok(inner);
        }
        if self.at_keyword("REDSTONE") && self.redstone_is_a_condition() {
            return self.redstone();
        }
        self.has()
    }

    /// Whether the `REDSTONE` at the cursor starts the signal condition rather
    /// than a label named `redstone`: the grammar's `identifier` includes the
    /// keyword, so `redstone HAS …` (or `redstone, b`, `redstone TOP SIDE …`)
    /// is a label access.
    fn redstone_is_a_condition(&self) -> bool {
        let Some(next) = self.words.get(self.index + 1) else {
            return true;
        };
        !(is_keyword(next, "HAS")
            || next == ","
            || is_keyword(next, "SIDE")
            || is_keyword(next, "SLOTS")
            || is_keyword(next, "SLOT")
            || parse_side(next).is_ok())
    }

    /// `REDSTONE [<comparison> <number>]`: the manager's strongest neighbour
    /// signal (upstream's `BoolRedstone`; `ASTBuilder` defaults the comparison
    /// to `>= 0` and refuses a strength past an integer).
    fn redstone(&mut self) -> Result<BoolExpr, String> {
        self.index += 1;
        let mut comparison = Comparison::GreaterOrEqual;
        let mut quantity = 0u64;
        if let Some(parsed) = self.peek().and_then(Comparison::parse) {
            comparison = parsed;
            self.index += 1;
            let number = self
                .words
                .get(self.index)
                .ok_or_else(|| "REDSTONE needs a number after its comparison".to_owned())?;
            quantity = parse_number(number).ok_or_else(|| format!("{number} is not a number"))?;
            if quantity > i32::MAX as u64 {
                return Err("a redstone signal is at most 2147483647".to_owned());
            }
            self.index += 1;
        }
        Ok(BoolExpr::Redstone {
            comparison,
            quantity,
        })
    }

    /// `[setOp] <labelAccess> HAS <comparison> <number> [resource] [EXCEPT …]`.
    fn has(&mut self) -> Result<BoolExpr, String> {
        let set = match self.peek().and_then(SetOperator::parse) {
            Some(set) => {
                self.index += 1;
                set
            }
            None => SetOperator::Overall,
        };
        let start = self.index;
        let has_at = self.words[start..]
            .iter()
            .position(|word| is_keyword(word, "HAS"))
            .map(|at| at + start)
            .ok_or_else(|| "a condition needs <labels> HAS <comparison> <number>".to_owned())?;
        let access = split_label_access(&self.words[start..has_at])?;
        if access.labels.is_empty() {
            return Err("HAS names no label".to_owned());
        }
        self.index = has_at + 1;
        let comparison_word = self
            .words
            .get(self.index)
            .ok_or_else(|| "HAS needs a comparison".to_owned())?;
        let comparison = Comparison::parse(comparison_word)
            .ok_or_else(|| format!("{comparison_word} is not a comparison (GT, LT, EQ, LE, GE)"))?;
        self.index += 1;
        let quantity_word = self
            .words
            .get(self.index)
            .ok_or_else(|| "HAS needs a number".to_owned())?;
        let quantity = parse_number(quantity_word)
            .ok_or_else(|| format!("{quantity_word} is not a number"))?;
        self.index += 1;
        // The resource list is the grammar's
        // `resourceIdDisjunction : resourceId (OR resourceId)*`: one id, and
        // every `OR <resourceId>` that does not instead begin a new `HAS`
        // operand. `WITH` starts the condition's tag clause, not a resource id.
        let mut ids = Vec::new();
        if let Some(word) = self.peek()
            && starts_resource_id(word)
        {
            ids.push(Pattern::new(word)?);
            self.index += 1;
            while self.at_keyword("OR") && self.or_continues_resource_list() {
                self.index += 1;
                let word = self.peek().expect("the lookahead read a word");
                ids.push(Pattern::new(word)?);
                self.index += 1;
            }
        }
        let mut with = With::default();
        if self.at_keyword("WITH") || self.at_keyword("WITHOUT") {
            let (parsed, next) = parse_with(self.words, self.index)?;
            with = parsed;
            self.index = next;
        }
        let mut except = Vec::new();
        if self.take_keyword("EXCEPT") {
            while let Some(word) = self.peek() {
                if is_keyword(word, "AND") || is_keyword(word, "OR") || word == ")" {
                    break;
                }
                if word != "," {
                    except.push(Pattern::new(word)?);
                }
                self.index += 1;
            }
        }
        Ok(BoolExpr::Has(Box::new(Has {
            set,
            access,
            comparison,
            quantity,
            filter: Filter { ids, except, with },
        })))
    }

    /// Whether the `OR` at the cursor continues the resource list. Both
    /// readings are grammatically possible (`stone OR dirt` is one list;
    /// `stone OR b HAS …` is a boolean), so the list continues only while the
    /// word after `OR` can start a resource id **and** does not begin a new
    /// `HAS` operand (`<labels> [qualifiers] HAS`) - upstream's parser picks
    /// whichever alternative completes.
    fn or_continues_resource_list(&self) -> bool {
        let Some(first) = self.words.get(self.index + 1) else {
            return false;
        };
        if !starts_resource_id(first) {
            return false;
        }
        let begins_has = self.words.get(self.index + 2).is_some_and(|next| {
            is_keyword(next, "HAS")
                || next == ","
                || is_keyword(next, "SIDE")
                || is_keyword(next, "SLOTS")
                || is_keyword(next, "SLOT")
                || is_keyword(next, "ROUND")
        });
        !begins_has
    }
}

/// Whether `word` can start a resource id (the grammar's `resourceId`): a
/// quoted string, or a bare word that is not one of the reserved words the
/// surrounding SFML uses - the grammar's `identifier` excludes the keywords.
fn starts_resource_id(word: &str) -> bool {
    if is_quoted(word) {
        return true;
    }
    if word.starts_with('#') {
        return false;
    }
    for reserved in [
        "THEN", "ELSE", "END", "AND", "OR", "EXCEPT", "WITH", "WITHOUT",
    ] {
        if is_keyword(word, reserved) {
            return false;
        }
    }
    for reserved in ["TRUE", "FALSE", "NOT", "HAS", "DO", "(", ")", ","] {
        if word == reserved {
            return false;
        }
    }
    true
}

/// Splits the trailing qualifiers off a label access
/// (`labelAccess : label (COMMA label)* roundrobin? sidequalifier? slotqualifier?`):
/// the label words, the `SIDE` list and the `SLOTS` range set.
fn split_label_access(words: &[String]) -> Result<Access, String> {
    // A comma separates list items here (labels, sides, slot ranges); it is
    // meaningful only in the resource-limit list, which is read before this.
    let words: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|word| *word != ",")
        .collect();
    let (access, slots) = match words
        .iter()
        .position(|word| is_keyword(word, "SLOTS") || is_keyword(word, "SLOT"))
    {
        Some(at) => {
            let mut ranges = Vec::new();
            for word in &words[at + 1..] {
                ranges.push(parse_slot_range(word)?);
            }
            if ranges.is_empty() {
                return Err("SLOTS needs a slot number or a range".to_owned());
            }
            (&words[..at], Some(SlotRanges(ranges)))
        }
        None => (&words[..], None),
    };
    let mut sides = Vec::new();
    let mut labels = access;
    if let Some(side_at) = access.iter().rposition(|word| is_keyword(word, "SIDE")) {
        let mut start = side_at;
        while start > 0 && parse_side(access[start - 1]).is_ok() {
            start -= 1;
        }
        for word in &access[start..side_at] {
            sides.push(parse_side(word)?);
        }
        labels = &access[..start];
    }
    Ok(Access {
        labels: labels.iter().map(|word| unquote(word).to_owned()).collect(),
        sides,
        slots,
    })
}

/// `FORGET [<label>][, <label>]*[,]` (upstream's `forgetStatement`): the labels
/// whose gathered resources are dropped, in written order and without repeats
/// (upstream collects them into a set). A comma separates items; no label
/// drops every gathered resource (upstream's `USED_LABELS`).
fn parse_forget(words: &[String]) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    for word in words {
        if word == "," {
            continue;
        }
        let label = unquote(word).to_owned();
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels
}

/// One slot an `INPUT` statement gathered, and how much of it may still move.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    pos: Pos,
    side: u8,
    /// The exact slot a `SLOTS` range named; None lets the glue take the first
    /// slot holding the resource.
    slot: Option<usize>,
    /// Whether this is an item stack or a fluid tank.
    kind: ResourceKind,
    resource: String,
    remaining: u64,
}

/// The sides of `pos` a statement or condition reads, one per distinct set of
/// slots: a chest reports the same 27 slots through every face (one side), a
/// furnace reports input, fuel and output through different ones (three).
fn resolve_sides(sides: &[Side], world: &World, pos: Pos) -> Vec<u8> {
    let candidates: Vec<u8> = if sides.is_empty() {
        world.sides_with_slots(pos)
    } else {
        sides
            .iter()
            .filter_map(|side| side.index(world.facing_at(pos)))
            .filter(|side| !world.slots_at(pos, *side).is_empty())
            .collect()
    };
    let mut kept: Vec<(Vec<(ResourceKind, usize)>, u8)> = Vec::new();
    for side in candidates {
        let indices: Vec<(ResourceKind, usize)> = world
            .slots_at(pos, side)
            .iter()
            .map(|slot| (slot.kind, slot.index))
            .collect();
        if kept.iter().any(|(seen, _)| *seen == indices) {
            continue;
        }
        kept.push((indices, side));
    }
    kept.into_iter().map(|(_, side)| side).collect()
}

/// The quantity/retention spend of one resource-limit entry: one pair shared by
/// every block the statement touches, or one pair per block (`EACH` after
/// `FROM`/`TO`, upstream's expanded trackers). Every entry has its own pair.
#[derive(Debug)]
enum Ledger {
    Shared(Vec<(usize, Spent, Spent)>),
    PerBlock(Vec<(Pos, usize, Spent, Spent)>),
}

impl Ledger {
    fn new(each_block: bool) -> Self {
        if each_block {
            Ledger::PerBlock(Vec::new())
        } else {
            Ledger::Shared(Vec::new())
        }
    }

    /// The (quantity, retention) pair entry `entry` spends from at `pos`: the
    /// shared pair for that entry, or that block's and entry's own.
    fn of(&mut self, pos: Pos, entry: usize) -> (&mut Spent, &mut Spent) {
        match self {
            Ledger::Shared(entries) => {
                let index = match entries.iter().position(|(seen, _, _)| *seen == entry) {
                    Some(index) => index,
                    None => {
                        entries.push((entry, Spent::default(), Spent::default()));
                        entries.len() - 1
                    }
                };
                let (_, quantity, retention) = &mut entries[index];
                (quantity, retention)
            }
            Ledger::PerBlock(blocks) => {
                let index = match blocks
                    .iter()
                    .position(|(seen, seen_entry, _, _)| *seen == pos && *seen_entry == entry)
                {
                    Some(index) => index,
                    None => {
                        blocks.push((pos, entry, Spent::default(), Spent::default()));
                        blocks.len() - 1
                    }
                };
                let (_, _, quantity, retention) = &mut blocks[index];
                (quantity, retention)
            }
        }
    }
}

/// What `INPUT` statements have gathered so far in this tick.
fn gather(io: &mut Io, world: &World, pending: &mut Vec<Pending>) {
    let mut ledger = Ledger::new(io.each_block);
    for pos in io.round_robin.positions(&io.labels, world) {
        for side in resolve_sides(&io.sides, world, pos) {
            for slot in world.slots_at(pos, side) {
                // A `SLOTS` range keeps only its slots; an `EMPTY SLOTS IN`
                // statement reads only the empty slots (they hold nothing
                // to gather, so the rule is recorded here).
                if io
                    .slots
                    .as_ref()
                    .is_some_and(|range| !range.contains(slot.index))
                {
                    continue;
                }
                if slot.count == 0 || !slot.can_take || (io.empty_slots && slot.count > 0) {
                    continue;
                }
                let resource = slot.resource.as_str();
                // Every entry whose filter matches gets the slot, as upstream
                // offers it to every tracker; each is bounded by its own pair.
                for (entry, limit) in io.limits.iter().enumerate() {
                    if !limit
                        .filter
                        .matches_resource(slot.kind, resource, &world.tags)
                    {
                        continue;
                    }
                    let (quantity_spent, retention_spent) = ledger.of(pos, entry);
                    // Upstream dedicates up to `retention` of each slot to what
                    // stays behind, then caps the move by the quantity.
                    let obligation = slot
                        .count
                        .min(limit.retention.left(resource, retention_spent));
                    retention_spent.add(resource, obligation);
                    let movable = slot.count.saturating_sub(obligation);
                    let take = movable.min(limit.quantity.left(resource, quantity_spent));
                    if take == 0 {
                        continue;
                    }
                    quantity_spent.add(resource, take);
                    pending.push(Pending {
                        pos,
                        side,
                        slot: io.slots.as_ref().map(|_| slot.index),
                        kind: slot.kind,
                        resource: slot.resource.clone(),
                        remaining: take,
                    });
                }
            }
        }
    }
}

/// `OUTPUT`: what the inputs gathered goes into the output labels' slots, in
/// order, capped by the statement's quantity and retention.
fn output(io: &mut Io, world: &World, pending: &mut [Pending], moves: &mut Vec<Move>) {
    if pending.is_empty() {
        return;
    }
    // One target per (block, side); an `EMPTY SLOTS IN` statement also selects
    // the first empty slot of that target, and skips a target with none.
    let mut targets: Vec<(Pos, u8, Option<usize>)> = Vec::new();
    for pos in io.round_robin.positions(&io.labels, world) {
        for side in resolve_sides(&io.sides, world, pos) {
            let slots = world.slots_at(pos, side);
            let in_range: Vec<&Slot> = slots
                .iter()
                .copied()
                .filter(|slot| {
                    io.slots
                        .as_ref()
                        .is_none_or(|range| range.contains(slot.index))
                })
                .collect();
            // `EMPTY SLOTS IN` selects the first empty slot (of the range),
            // `SLOTS` selects every named slot, and the plain form lets the
            // handler choose.
            let mut selected: Vec<Option<usize>> = Vec::new();
            if io.empty_slots {
                match in_range.iter().find(|slot| slot.count == 0) {
                    Some(slot) => selected.push(Some(slot.index)),
                    None => continue,
                }
            } else if io.slots.is_some() {
                for slot in &in_range {
                    selected.push(Some(slot.index));
                }
                if selected.is_empty() {
                    continue;
                }
            } else {
                selected.push(None);
            }
            for slot in selected {
                if targets.iter().any(|(seen, seen_side, seen_slot)| {
                    *seen == pos && *seen_side == side && *seen_slot == slot
                }) {
                    continue;
                }
                targets.push((pos, side, slot));
            }
        }
    }
    if targets.is_empty() {
        return;
    }
    let mut ledger = Ledger::new(io.each_block);
    // The output retention is measured against what the target already holds
    // (`updateRetentionObservation`) plus what has gone in this tick; an empty
    // slot holds nothing, so an `EMPTY SLOTS IN` statement observes only those,
    // and a `SLOTS` statement only its named slots. Every entry observes with
    // its own filter and spends from its own pair.
    for (entry, limit) in io.limits.iter().enumerate() {
        for (pos, side, selected) in &targets {
            for slot in world.slots_at(*pos, *side) {
                if selected.is_some_and(|index| slot.index != index)
                    || (io.empty_slots && slot.count > 0)
                    || !limit
                        .filter
                        .matches_resource(slot.kind, &slot.resource, &world.tags)
                {
                    continue;
                }
                let (_, retention_spent) = ledger.of(*pos, entry);
                retention_spent.add(&slot.resource, slot.count);
            }
        }
    }
    for entry in pending.iter_mut() {
        // Every output entry whose filter matches is its own tracker: upstream
        // makes one limited output slot per matching tracker, each with its own
        // quantity/retention pair.
        for (index, limit) in io.limits.iter().enumerate() {
            if entry.remaining == 0 {
                break;
            }
            if !limit
                .filter
                .matches_resource(entry.kind, &entry.resource, &world.tags)
            {
                continue;
            }
            for (pos, side, selected) in &targets {
                if entry.remaining == 0 {
                    break;
                }
                // A target reaches the entry's resource only if it has a slot
                // of that kind (the selected one, or any for the plain form):
                // a fluid is never booked into an item slot.
                let reaches_kind = world.slots_at(*pos, *side).iter().any(|slot| {
                    slot.kind == entry.kind && selected.is_none_or(|index| slot.index == index)
                });
                if !reaches_kind {
                    continue;
                }
                let resource = entry.resource.as_str();
                let (quantity_spent, retention_spent) = ledger.of(*pos, index);
                let room = limit
                    .retention
                    .left(resource, retention_spent)
                    .min(limit.quantity.left(resource, quantity_spent))
                    .min(entry.remaining);
                if room == 0 {
                    continue;
                }
                entry.remaining -= room;
                quantity_spent.add(resource, room);
                retention_spent.add(resource, room);
                moves.push(Move {
                    from: entry.pos,
                    from_side: entry.side,
                    from_slot: entry.slot,
                    to: *pos,
                    to_side: *side,
                    to_slot: *selected,
                    kind: entry.kind,
                    resource: entry.resource.clone(),
                    max: room,
                });
            }
        }
    }
}

/// The moves one trigger makes on one tick, in program order.
///
/// `INPUT` gathers the slots its labels reach and `OUTPUT` moves what they
/// gathered, as upstream's `OutputStatement.tick` walks its input slots into
/// its output slots. An `IF` runs one of its blocks in the same sequence, so
/// what it gathers is still pending after it. Nothing here changes the world:
/// the glue runs the moves.
///
/// The trigger is `&mut` because a `ROUND ROBIN` statement's cursor is part of
/// the parsed program (upstream's `RoundRobin.nextIndex`): each execution
/// advances it, and the glue keeps the compiled program across ticks.
pub fn plan(trigger: &mut Trigger, world: &World) -> Vec<Move> {
    let mut moves = Vec::new();
    let mut pending: Vec<Pending> = Vec::new();
    plan_block(&mut trigger.statements, world, &mut pending, &mut moves);
    moves
}

/// Runs one block of statements: the trigger's own or the branch an `IF`
/// chose (upstream's `Block.tick`, all in one `ProgramContext`).
fn plan_block(
    statements: &mut [Statement],
    world: &World,
    pending: &mut Vec<Pending>,
    moves: &mut Vec<Move>,
) {
    for statement in statements {
        match statement {
            Statement::Input(io) => gather(io, world, pending),
            Statement::Output(io) => output(io, world, pending, moves),
            Statement::Forget { labels } => {
                if labels.is_empty() {
                    pending.clear();
                } else {
                    // Upstream forgets the inputs addressed by those labels
                    // (`ForgetStatement.tick` filters each input statement's
                    // label list); the port's ledger is keyed by source block,
                    // so a block carrying a forgotten label loses everything
                    // gathered from it.
                    let forgotten: std::collections::BTreeSet<Pos> = labels
                        .iter()
                        .flat_map(|label| world.labelled(label))
                        .collect();
                    pending.retain(|entry| !forgotten.contains(&entry.pos));
                }
            }
            Statement::If(branch) => {
                let chosen = if branch.condition.test(world) {
                    &mut branch.then_block
                } else {
                    &mut branch.else_block
                };
                plan_block(chosen, world, pending, moves);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The network walk, the move's settlement and the diagnostics gate
// ---------------------------------------------------------------------------

/// The six neighbour offsets, in vanilla's `Direction.values()` order.
pub const FACE_OFFSETS: [Pos; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// One cable walk's visit budget: the most members a single traversal reads. Players extend a
/// manager's network with craftable cable, so its size is not ours to trust; the walk stops at
/// the budget and the caller sees the part it reached.
pub const MAX_NETWORK_VISITS: usize = 4_096;

/// The cable family's six blocks, every one a network member (upstream's `ICableBlock`):
/// the plain, fancy, tough, tough fancy, tunnelled and tunnelled fancy cables. The names are
/// the jar's own block ids (`assets/sfm/blockstates/<name>.json`).
pub const CABLE_BLOCKS: [&str; 6] = [
    "sfm:cable",
    "sfm:fancy_cable",
    "sfm:tough_cable",
    "sfm:tough_fancy_cable",
    "sfm:tunnelled_cable",
    "sfm:tunnelled_fancy_cable",
];

/// Whether `id` is one of the cable family's blocks: every variant joins a manager's network
/// as the plain cable does, so a variant beside a chest carries the manager's moves.
#[must_use]
pub fn is_cable_block(id: &str) -> bool {
    CABLE_BLOCKS.contains(&id) || is_facade_block(id)
}

/// The face a tunnelled block answers from when it is asked on `side`: the opposite one,
/// upstream's `blockPos.relative(side.getOpposite())` (`createCapabilityProxy`). `side` and
/// the answer index [`FACE_OFFSETS`]: down<->up, north<->south, west<->east.
#[must_use]
pub fn opposite_face(side: u8) -> u8 {
    // The pairs sit next to each other in vanilla's Direction order.
    side ^ 1
}

/// The 26 neighbour offsets (faces, edges and corners), in a fixed order so a flood is
/// deterministic.
pub const NEIGHBOUR_OFFSETS_26: [Pos; 26] = {
    let mut offsets = [[0i32; 3]; 26];
    let mut index = 0;
    let mut x = -1;
    while x <= 1 {
        let mut y = -1;
        while y <= 1 {
            let mut z = -1;
            while z <= 1 {
                if x != 0 || y != 0 || z != 0 {
                    offsets[index] = [x, y, z];
                    index += 1;
                }
                z += 1;
            }
            y += 1;
        }
        x += 1;
    }
    offsets
};

/// The contiguous run of one block from `start`: a 26-neighbour flood that only enters
/// positions holding the same block and touching the cable network (upstream's
/// `LabelGunPlanTargets.getTargets` with the contiguous modifier). `start` is always
/// included; `budget` caps the positions read.
#[must_use]
pub fn contiguous_targets(
    start: Pos,
    budget: usize,
    is_same_block: impl Fn(Pos) -> bool,
    adjacent_to_cable: impl Fn(Pos) -> bool,
) -> Vec<Pos> {
    let mut seen = std::collections::BTreeSet::new();
    let mut order = Vec::new();
    if budget == 0 {
        return order;
    }
    seen.insert(start);
    order.push(start);
    let mut index = 0;
    while index < order.len() {
        let current = order[index];
        index += 1;
        for offset in NEIGHBOUR_OFFSETS_26 {
            if order.len() >= budget {
                break;
            }
            let beside = [
                current[0] + offset[0],
                current[1] + offset[1],
                current[2] + offset[2],
            ];
            if !seen.contains(&beside) && is_same_block(beside) && adjacent_to_cable(beside) {
                seen.insert(beside);
                order.push(beside);
            }
        }
    }
    order.sort_unstable();
    order
}

/// The positions `start`'s network reaches by six-way adjacency, up to `budget` visited members,
/// in visit order. `is_member` answers whether a position is part of the network, and is asked
/// once per position thanks to the set.
#[must_use]
pub fn walk_members(start: Pos, budget: usize, is_member: impl Fn(Pos) -> bool) -> Vec<Pos> {
    let mut seen = std::collections::BTreeSet::new();
    let mut order = Vec::new();
    if budget == 0 {
        return order;
    }
    seen.insert(start);
    order.push(start);
    let mut index = 0;
    while index < order.len() {
        let current = order[index];
        index += 1;
        for offset in FACE_OFFSETS {
            if order.len() >= budget {
                return order;
            }
            let beside = [
                current[0] + offset[0],
                current[1] + offset[1],
                current[2] + offset[2],
            ];
            if is_member(beside) && seen.insert(beside) {
                order.push(beside);
            }
        }
    }
    order
}

/// Why a move cannot be committed: the source refused the part the target did not take, so
/// committing would destroy those items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemainderLost;

impl std::fmt::Display for RemainderLost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the source refused the remainder of an extraction")
    }
}

impl std::error::Error for RemainderLost {}

/// What a move's extraction settled to. `taken` left the source, `inserted` was accepted by the
/// target and `returned` went back into the source slot. `Ok` is what actually moved;
/// `RemainderLost` means the caller must roll the transaction back — committing it would
/// destroy those items (the review finding).
pub fn settle(taken: u32, inserted: u32, returned: u32) -> Result<u32, RemainderLost> {
    if inserted >= taken || inserted.saturating_add(returned) >= taken {
        Ok(inserted.min(taken))
    } else {
        Err(RemainderLost)
    }
}

/// The capacity of one water tank in a network of `active_members` active tanks, in
/// millibuckets: upstream's `2^(n-1) * 1000` (`WaterTankBlockEntity.updateTankCapacity`),
/// an inactive network holding nothing. Saturates at `i32::MAX`, the largest tank capacity.
#[must_use]
pub fn water_tank_capacity(active_members: u32) -> u32 {
    let Some(doublings) = active_members.checked_sub(1) else {
        return 0;
    };
    let factor = 1u64.checked_shl(doublings).unwrap_or(u64::MAX);
    1_000u64.saturating_mul(factor).min(i32::MAX as u64) as u32
}

/// Whether a water tank is active: upstream's `WaterTankBlock.hasWaterNeighbours` wants two
/// adjacent water source fluids.
#[must_use]
pub fn water_tank_active(water_sources: u32) -> bool {
    water_sources >= 2
}

// ---------------------------------------------------------------------------
// The cable facades
// ---------------------------------------------------------------------------

/// Each cable with the facade that wraps it, in [`CABLE_BLOCKS`]' order (upstream's
/// `IFacadableBlock`: `CABLE_FACADE` wraps `CABLE`, …). A facade is a cable itself -
/// upstream's facade blocks extend their cable and implement `ICableBlock` - so a
/// manager's network and every capability of the wrapped cable keep working through it;
/// what it adds is the painted block state its block entity holds.
pub const CABLE_FACADES: [(&str, &str); 6] = [
    ("sfm:cable", "sfm:cable_facade"),
    ("sfm:fancy_cable", "sfm:fancy_cable_facade"),
    ("sfm:tough_cable", "sfm:tough_cable_facade"),
    ("sfm:tough_fancy_cable", "sfm:tough_fancy_cable_facade"),
    ("sfm:tunnelled_cable", "sfm:tunnelled_cable_facade"),
    (
        "sfm:tunnelled_fancy_cable",
        "sfm:tunnelled_fancy_cable_facade",
    ),
];

/// Whether `id` is one of the six facade blocks.
#[must_use]
pub fn is_facade_block(id: &str) -> bool {
    CABLE_FACADES.iter().any(|(_, facade)| *facade == id)
}

/// The facade that wraps the cable `id`, none for anything else.
#[must_use]
pub fn facade_for_cable(id: &str) -> Option<&'static str> {
    CABLE_FACADES
        .iter()
        .find(|(cable, _)| *cable == id)
        .map(|(_, facade)| *facade)
}

/// The cable a facade wraps, none for anything else.
#[must_use]
pub fn cable_for_facade(id: &str) -> Option<&'static str> {
    CABLE_FACADES
        .iter()
        .find(|(_, facade)| *facade == id)
        .map(|(cable, _)| *cable)
}

/// The facade block `id` stands for: a facade's own, or a cable's pair.
#[must_use]
pub fn facade_block_of(id: &str) -> Option<&str> {
    if is_facade_block(id) {
        Some(id)
    } else {
        facade_for_cable(id)
    }
}

/// Whether `id` can carry a facade: every cable and every facade (upstream's
/// `IFacadableBlock`; the manager is not one).
#[must_use]
pub fn is_facadable_block(id: &str) -> bool {
    is_cable_block(id) || is_facade_block(id)
}

/// The six faces in the game's `Direction::ALL` order (the order of [`FACE_OFFSETS`]).
pub const FACE_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

/// The name of face `index`, none past the sixth.
#[must_use]
pub fn face_name(index: u8) -> Option<&'static str> {
    FACE_NAMES.get(usize::from(index)).copied()
}

/// The index of the face named `name` (the saved form of a facade's direction).
#[must_use]
pub fn face_index(name: &str) -> Option<u8> {
    FACE_NAMES
        .iter()
        .position(|face| *face == name)
        .and_then(|index| u8::try_from(index).ok())
}

/// The face index a click's direction vector names: `BlockHit::face` is the
/// clicked direction as its offset, the same values and order as
/// [`FACE_OFFSETS`]. Anything that is not one of the six directions is no face.
#[must_use]
pub fn face_of_offset(offset: [i32; 3]) -> Option<u8> {
    FACE_OFFSETS
        .iter()
        .position(|face| *face == offset)
        .and_then(|index| u8::try_from(index).ok())
}

/// How a facade's painted texture covers it (upstream `FacadeTextureMode`). The planner
/// only ever makes [`Self::Fill`]; [`Self::Stretch`] is kept because saved data can name it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FacadeTextureMode {
    /// The texture repeated to fill the face.
    #[default]
    Fill,
    /// The whole texture stretched over the face.
    Stretch,
}

impl FacadeTextureMode {
    /// Both modes, `Fill` first.
    pub const ALL: [Self; 2] = [Self::Fill, Self::Stretch];

    /// The saved name (upstream's `StringRepresentable`: the variant name).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Fill => "FILL",
            Self::Stretch => "STRETCH",
        }
    }

    /// The mode a saved name means, none for anything else.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == word)
    }
}

/// What a facade block entity holds (upstream `FacadeData`): the painted block state, the
/// face it was painted on and the texture mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeData {
    /// The painted state, canonical text (`minecraft:oak_stairs[facing=east,...]`).
    pub state: String,
    /// The painted face, an index into [`FACE_NAMES`].
    pub direction: u8,
    /// How the texture fills the face.
    pub texture_mode: FacadeTextureMode,
}

impl FacadeData {
    /// The saved fields, as the block entity's compound keeps them: the state text, the
    /// face name and the texture mode name (upstream's `FacadeData.save`). An unknown
    /// direction saves as the first face, as a fresh paint of a command defaults there.
    #[must_use]
    pub fn saved(&self) -> (&str, &str, &str) {
        (
            self.state.as_str(),
            face_name(self.direction).unwrap_or(FACE_NAMES[0]),
            self.texture_mode.name(),
        )
    }

    /// The facade the three saved fields name, none when the face or the mode is unknown
    /// (upstream's `FacadeData.load` drops such data).
    #[must_use]
    pub fn from_saved(state: &str, direction: &str, texture_mode: &str) -> Option<Self> {
        Some(Self {
            state: state.to_owned(),
            direction: face_index(direction)?,
            texture_mode: FacadeTextureMode::parse(texture_mode)?,
        })
    }
}

/// Whether a painted block hides what is behind it (upstream `FacadeTransparency`): a
/// solid-render state is opaque, anything else translucent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FacadeTransparency {
    /// A solid-render paint.
    Opaque,
    /// A paint with holes, such as glass.
    Translucent,
}

impl FacadeTransparency {
    /// Both values, opaque first.
    pub const ALL: [Self; 2] = [Self::Opaque, Self::Translucent];

    /// The transparency a paint state's solid render implies.
    #[must_use]
    pub fn from_solid_render(solid: bool) -> Self {
        if solid {
            Self::Opaque
        } else {
            Self::Translucent
        }
    }

    /// The state property's value (upstream's serialized name).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Opaque => "opaque",
            Self::Translucent => "translucent",
        }
    }

    /// The value a saved name means, none for anything else.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == word)
    }
}

/// What a facade click spreads over (upstream `FacadeSpreadLogic`): the clicked cable
/// alone, the whole network, or only matching blocks across or contiguous with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FacadeSpread {
    /// The clicked position only.
    #[default]
    Single,
    /// Every cable of the network.
    Network,
    /// Every network block holding the same block and facade data.
    GlobalSamePaint,
    /// The contiguous run of matching network blocks from the click.
    ContiguousSamePaint,
}

impl FacadeSpread {
    /// All four, in upstream's order.
    pub const ALL: [Self; 4] = [
        Self::Single,
        Self::Network,
        Self::GlobalSamePaint,
        Self::ContiguousSamePaint,
    ];

    /// The spread the modifier keys ask for (upstream's `fromParts`): ctrl spreads
    /// contiguously, alt over matching blocks, both over the whole network.
    #[must_use]
    pub fn from_parts(ctrl: bool, alt: bool) -> Self {
        match (ctrl, alt) {
            (true, true) => Self::Network,
            (false, true) => Self::GlobalSamePaint,
            (true, false) => Self::ContiguousSamePaint,
            (false, false) => Self::Single,
        }
    }

    /// The command word.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Network => "network",
            Self::GlobalSamePaint => "same",
            Self::ContiguousSamePaint => "contiguous",
        }
    }

    /// The spread a command word means, none for anything else.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|spread| spread.name() == word)
    }
}

/// What one facade click changes (upstream's three `IFacadePlan`s).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FacadePlan {
    /// Paint the appearance on every position (upstream's `ApplyFacadesFacadePlan`).
    Apply {
        /// The appearance to store.
        facade: FacadeData,
        /// Whether the paint hides what is behind it.
        transparency: FacadeTransparency,
        /// The positions to paint.
        positions: Vec<Pos>,
    },
    /// Take the facades off (upstream's `ClearFacadesFacadePlan`).
    Clear {
        /// The positions to clear.
        positions: Vec<Pos>,
    },
    /// Change the cable under the kept appearance (upstream's `ChangeWorldBlockFacadePlan`).
    ChangeWorldBlock {
        /// The facade block the cable changes to.
        facade_block: &'static str,
        /// The positions to change.
        positions: Vec<Pos>,
    },
}

impl FacadePlan {
    /// The word the command reports.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Apply { .. } => "applied",
            Self::Clear { .. } => "cleared",
            Self::ChangeWorldBlock { .. } => "changed",
        }
    }

    /// The positions the plan touches.
    #[must_use]
    pub fn positions(&self) -> &[Pos] {
        match self {
            Self::Apply { positions, .. }
            | Self::Clear { positions }
            | Self::ChangeWorldBlock { positions, .. } => positions,
        }
    }
}

/// What a facade plan can see of the world: the block at a position and the facade it
/// holds. The game glue implements it over a level, the tests over plain maps.
pub trait FacadeWorld {
    /// The block id at `pos`, none when nothing is loaded there.
    fn block(&self, pos: Pos) -> Option<String>;
    /// The facade stored at `pos`, none when the block holds no facade data.
    fn facade(&self, pos: Pos) -> Option<FacadeData>;
}

/// The plan one facade click makes (upstream `FacadePlanner.getFacadePlan`), or none when
/// the clicked block cannot carry a facade. `paint_block` is the block the paint stack
/// places (`minecraft:air` clears), `paint_state` its canonical state text, `direction`
/// the clicked face and `transparency` the paint's render shape.
#[must_use]
pub fn facade_plan(
    hit: Pos,
    paint_block: &str,
    paint_state: &str,
    direction: u8,
    spread: FacadeSpread,
    transparency: FacadeTransparency,
    world: &dyn FacadeWorld,
) -> Option<FacadePlan> {
    let hit_block = world.block(hit)?;
    if !is_facadable_block(&hit_block) {
        return None;
    }
    let positions = facade_positions(hit, spread, &hit_block, world);
    if paint_block == "minecraft:air" {
        return Some(FacadePlan::Clear { positions });
    }
    if is_cable_block(paint_block) {
        let paint_cable = match cable_for_facade(paint_block) {
            Some(cable) => cable,
            None => paint_block,
        };
        let hit_cable = match cable_for_facade(&hit_block) {
            Some(cable) => cable,
            None => hit_block.as_str(),
        };
        if hit_cable == paint_cable {
            return Some(FacadePlan::Clear { positions });
        }
        return Some(FacadePlan::ChangeWorldBlock {
            facade_block: facade_for_cable(paint_cable)?,
            positions,
        });
    }
    Some(FacadePlan::Apply {
        facade: FacadeData {
            state: paint_state.to_owned(),
            direction,
            texture_mode: FacadeTextureMode::Fill,
        },
        transparency,
        positions,
    })
}

/// The hand a network tool click paints from (the other one than the hand that
/// holds the tool).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacadeHand {
    /// The main hand (the selected hotbar slot).
    Main,
    /// The off hand (vanilla slot 40).
    Off,
}

/// Which hand's stack a network tool click paints from: the other hand than
/// the tool's. This port lets the tool work from either hand - held in the main
/// hand it paints from the off hand (the brief's arrangement), held in the off
/// hand it paints from the main one (upstream's tooltip arrangement) - and with
/// no tool in either hand the click is not the tool's. When both hands hold
/// one, the held tool is the one being used, so the off hand is the paint.
#[must_use]
pub fn network_tool_paint_hand(held_is_tool: bool, offhand_is_tool: bool) -> Option<FacadeHand> {
    match (held_is_tool, offhand_is_tool) {
        (true, _) => Some(FacadeHand::Off),
        (false, true) => Some(FacadeHand::Main),
        (false, false) => None,
    }
}

/// The positions a facade click of `spread` reaches from `hit`: the clicked block, the
/// network, or the network filtered to the same block and facade data - all of it or the
/// contiguous run. Only facadable blocks stay (upstream drops the manager's positions and
/// warns about the rest at apply time).
fn facade_positions(
    hit: Pos,
    spread: FacadeSpread,
    hit_block: &str,
    world: &dyn FacadeWorld,
) -> Vec<Pos> {
    let is_member = |pos: Pos| is_network_block(world, pos);
    let mut positions = match spread {
        FacadeSpread::Single => vec![hit],
        FacadeSpread::Network => walk_members(hit, MAX_NETWORK_VISITS, is_member),
        FacadeSpread::GlobalSamePaint | FacadeSpread::ContiguousSamePaint => {
            let members = walk_members(hit, MAX_NETWORK_VISITS, is_member);
            let hit_facade = world.facade(hit);
            let same = |pos: Pos| {
                world.block(pos).as_deref() == Some(hit_block) && world.facade(pos) == hit_facade
            };
            if spread == FacadeSpread::GlobalSamePaint {
                members.into_iter().filter(|pos| same(*pos)).collect()
            } else {
                let network: std::collections::BTreeSet<Pos> = members.into_iter().collect();
                contiguous_targets(hit, MAX_NETWORK_VISITS, same, |pos| network.contains(&pos))
            }
        }
    };
    positions.retain(|pos| is_facadable_at(world, *pos));
    positions.sort_unstable();
    positions.dedup();
    positions
}

/// Whether `pos` holds a cable or a facade (a network member).
fn is_network_block(world: &dyn FacadeWorld, pos: Pos) -> bool {
    world.block(pos).is_some_and(|id| is_cable_block(&id))
}

/// Whether `pos` holds a block that can carry a facade.
fn is_facadable_at(world: &dyn FacadeWorld, pos: Pos) -> bool {
    world.block(pos).is_some_and(|id| is_facadable_block(&id))
}

/// `Commands.LEVEL_GAMEMASTERS`: an operator may read a manager anywhere.
pub const DIAGNOSTIC_PERMISSION: u8 = 2;

/// The reach that makes a diagnostic the ordinary interaction path (the server's block reach,
/// rounded up: 4.5 standing, 5 in creative).
pub const DIAGNOSTIC_REACH: f64 = 6.0;

/// Whether a command source may read a manager's diagnostics: an operator anywhere, the console
/// anywhere, everyone else only within reach. An unreadable distance is not close.
#[must_use]
pub fn diagnostics_permitted(permission: Option<u8>, distance: Option<f64>) -> bool {
    match permission {
        None => true,
        Some(level) if level >= DIAGNOSTIC_PERMISSION => true,
        Some(_) => {
            distance.is_some_and(|distance| distance.is_finite() && distance <= DIAGNOSTIC_REACH)
        }
    }
}

// ---------------------------------------------------------------------------
// The printing press
// ---------------------------------------------------------------------------

/// The three ingredient fields of one printing-press recipe file, each kept as its
/// ingredient JSON text so the glue can resolve it through the host's own parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PressRecipeFields {
    pub form: String,
    pub ink: String,
    pub paper: String,
}

impl PressRecipeFields {
    /// The field a press slot is matched against: form for the form slot, and so on.
    #[must_use]
    pub fn ingredient(&self, slot: PressSlot) -> &str {
        match slot {
            PressSlot::Form => &self.form,
            PressSlot::Ink => &self.ink,
            PressSlot::Paper => &self.paper,
        }
    }
}

/// The three slots of a printing press, in upstream's NBT and insert order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressSlot {
    Form,
    Ink,
    Paper,
}

impl PressSlot {
    /// The slot's saved-compound key, upstream's `form`/`ink`/`paper`.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            PressSlot::Form => "form",
            PressSlot::Ink => "ink",
            PressSlot::Paper => "paper",
        }
    }
}

/// Upstream's insert order for a clicked stack: the form first, then the ink,
/// then the paper.
pub const PRESS_INSERT_ORDER: [PressSlot; 3] = [PressSlot::Form, PressSlot::Ink, PressSlot::Paper];

/// Upstream's extract order for an empty-hand click: the paper first, then the
/// form, then the ink.
pub const PRESS_EXTRACT_ORDER: [PressSlot; 3] = [PressSlot::Paper, PressSlot::Form, PressSlot::Ink];

/// The first slot of `order` that `accepts`, as upstream's `acceptStack` tries
/// its three handlers in turn and stops at the first that takes something.
#[must_use]
pub fn press_first(
    order: [PressSlot; 3],
    accepts: impl Fn(PressSlot) -> bool,
) -> Option<PressSlot> {
    order.into_iter().find(|slot| accepts(*slot))
}

/// Read the `form`, `ink` and `paper` ingredients out of a printing-press
/// recipe's JSON text, each as raw JSON for the host's ingredient parser (26.3
/// writes a bare id string or a `#tag` string; 1.21.1 wrote an object).
///
/// None when the text is not one flat object carrying all three fields: a
/// recipe missing one is not a press recipe.
#[must_use]
pub fn press_recipe_fields(json: &str) -> Option<PressRecipeFields> {
    Some(PressRecipeFields {
        form: json_object_field(json, "form")?,
        ink: json_object_field(json, "ink")?,
        paper: json_object_field(json, "paper")?,
    })
}

// ---------------------------------------------------------------------------
// The disk reset
// ---------------------------------------------------------------------------

/// One crafting-grid cell as the disk reset recipe sees it: empty, a disk
/// (whatever it carries), or another item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetCell {
    Empty,
    Disk,
    Other,
}

/// The output count of upstream's `DiskResetRecipe` (`countDisks`): a grid
/// holding only disks, at least one, yields that many empty disks; any other
/// item in the grid yields nothing.
#[must_use]
pub fn disk_reset_count(cells: &[ResetCell]) -> Option<u32> {
    let mut disks = 0u32;
    for cell in cells {
        match cell {
            ResetCell::Empty => {}
            ResetCell::Disk => disks += 1,
            ResetCell::Other => return None,
        }
    }
    (disks > 0).then_some(disks)
}

/// The raw JSON of the object-valued top-level field `field` of `json`, or None.
///
/// A scanner, not a full parser: the port adds no JSON crate, and a recipe file
/// is one flat object whose values are strings, numbers, arrays or objects. It
/// tracks strings and nesting, so a `}` inside a string or a nested object
/// cannot end a value early.
fn json_object_field(json: &str, field: &str) -> Option<String> {
    let text: Vec<char> = json.chars().collect();
    let mut at = 0;
    skip_json_space(&text, &mut at);
    if text.get(at) != Some(&'{') {
        return None;
    }
    at += 1;
    loop {
        skip_json_space(&text, &mut at);
        match text.get(at).copied() {
            Some('}') => return None,
            Some('"') => {}
            _ => return None,
        }
        let key = read_json_string(&text, &mut at)?;
        skip_json_space(&text, &mut at);
        if text.get(at) != Some(&':') {
            return None;
        }
        at += 1;
        skip_json_space(&text, &mut at);
        let start = at;
        skip_json_value(&text, &mut at)?;
        let value: String = text[start..at].iter().collect();
        if key == field {
            return Some(value);
        }
        skip_json_space(&text, &mut at);
        match text.get(at).copied() {
            Some(',') => at += 1,
            Some('}') => return None,
            _ => return None,
        }
    }
}

fn skip_json_space(text: &[char], at: &mut usize) {
    while text.get(*at).is_some_and(|c| c.is_whitespace()) {
        *at += 1;
    }
}

/// Read one JSON string, returning its unescaped content; leaves `at` after the
/// closing quote. The escapes are kept as written (only the quote is handled),
/// which is all a key comparison needs.
fn read_json_string(text: &[char], at: &mut usize) -> Option<String> {
    if text.get(*at) != Some(&'"') {
        return None;
    }
    *at += 1;
    let mut out = String::new();
    loop {
        match *text.get(*at)? {
            '"' => {
                *at += 1;
                return Some(out);
            }
            '\\' => {
                out.push(*text.get(*at)?);
                out.push(*text.get(*at + 1)?);
                *at += 2;
            }
            c => {
                out.push(c);
                *at += 1;
            }
        }
    }
}

/// Move `at` past one JSON value (string, object, array or bare scalar).
fn skip_json_value(text: &[char], at: &mut usize) -> Option<()> {
    match *text.get(*at)? {
        '"' => {
            read_json_string(text, at)?;
        }
        '{' | '[' => {
            let mut depth = 0usize;
            while let Some(&c) = text.get(*at) {
                match c {
                    '"' => {
                        read_json_string(text, at)?;
                        continue;
                    }
                    '{' | '[' => depth += 1,
                    '}' | ']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            *at += 1;
                            return Some(());
                        }
                    }
                    _ => {}
                }
                *at += 1;
            }
            return None;
        }
        _ => {
            while text
                .get(*at)
                .is_some_and(|c| !c.is_whitespace() && *c != ',' && *c != '}')
            {
                *at += 1;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32) -> Pos {
        [x, 0, 0]
    }

    fn program(source: &str) -> Program {
        Program::parse(source).expect("the program parses")
    }

    fn trigger(source: &str) -> Trigger {
        program(source).triggers.remove(0)
    }

    /// One program tick with a fresh ROUND ROBIN cursor: the shape most tests
    /// use. A test that needs the cursor across ticks calls `super::plan` with
    /// its own `&mut Trigger`.
    fn plan(trigger: &Trigger, world: &World) -> Vec<Move> {
        let mut trigger = trigger.clone();
        super::plan(&mut trigger, world)
    }

    /// A world of one label per position, every position reachable.
    fn scene(slots: &[(Pos, u8, &str, u64)], labels: &[(&str, Pos)]) -> World {
        World {
            reachable: labels.iter().map(|(_, pos)| *pos).collect(),
            labels: labels
                .iter()
                .map(|(label, pos)| Labelled {
                    label: (*label).to_owned(),
                    pos: *pos,
                })
                .collect(),
            slots: slots
                .iter()
                .map(|(pos, side, item, count)| Slot {
                    pos: *pos,
                    side: *side,
                    index: 0,
                    kind: ResourceKind::Item,
                    resource: (*item).to_owned(),
                    count: *count,
                    can_take: true,
                })
                .collect(),
            redstone: 0,
            tags: TagTable::default(),
            facing: Vec::new(),
        }
    }

    // ---------------------------------------------------------------------
    // The language
    // ---------------------------------------------------------------------

    #[test]
    fn a_name_and_one_timer_trigger_parse() {
        let parsed = program(
            "NAME \"A simple program\"\n\nEVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND\n",
        );
        assert_eq!(parsed.name.as_deref(), Some("A simple program"));
        assert_eq!(parsed.triggers.len(), 1);
        let expected = Interval {
            ticks: 20,
            alignment: IntervalAlignment::Local,
            offset: 0,
        };
        assert_eq!(parsed.triggers[0].kind, TriggerKind::Timer(expected));
        assert_eq!(parsed.triggers[0].statements.len(), 2);
    }

    #[test]
    fn keywords_are_case_insensitive_and_seconds_are_ticks() {
        let parsed = program("every 300 seconds do\n  forget\nend");
        let expected = Interval {
            ticks: 6000,
            alignment: IntervalAlignment::Local,
            offset: 0,
        };
        assert_eq!(parsed.triggers[0].kind, TriggerKind::Timer(expected));
        assert_eq!(
            parsed.triggers[0].statements,
            vec![Statement::Forget { labels: Vec::new() }]
        );
    }

    #[test]
    fn forget_reads_a_comma_separated_label_list() {
        let parsed = trigger("EVERY 20 TICKS DO\n    FORGET a, \"my label\",\nEND");
        assert_eq!(
            parsed.statements,
            vec![Statement::Forget {
                labels: vec!["a".to_owned(), "my label".to_owned()],
            }]
        );
    }

    #[test]
    fn comments_and_blank_lines_are_skipped() {
        let parsed = program(
            "-- a header\n\nEVERY 20 TICKS DO\n    -- move it\n    INPUT FROM a -- trailing\nEND\n",
        );
        assert_eq!(parsed.triggers[0].statements.len(), 1);
    }

    #[test]
    fn an_input_reads_its_quantity_retention_filter_and_sides() {
        let parsed = trigger("EVERY 20 TICKS DO\n    INPUT 5 RETAIN 3 stone FROM a\nEND");
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert_eq!(io.limits[0].quantity, Budget::Shared(5));
        assert_eq!(io.limits[0].retention, Budget::Shared(3));
        assert!(
            io.limits[0]
                .filter
                .matches("minecraft:stone", &TagTable::default())
        );
        assert!(
            !io.limits[0]
                .filter
                .matches("minecraft:dirt", &TagTable::default())
        );
        assert_eq!(io.labels, vec!["a".to_owned()]);
        assert!(io.sides.is_empty());
    }

    #[test]
    fn each_expands_the_quantity_and_the_retention_per_resource() {
        let parsed =
            trigger("EVERY 20 TICKS DO\n    INPUT 5 EACH RETAIN 3 EACH *ingot* FROM a\nEND");
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert_eq!(io.limits[0].quantity, Budget::Each(5));
        assert_eq!(io.limits[0].retention, Budget::Each(3));
        assert!(
            io.limits[0]
                .filter
                .matches("minecraft:iron_ingot", &TagTable::default())
        );
        assert!(
            !io.limits[0]
                .filter
                .matches("minecraft:stone", &TagTable::default())
        );
    }

    #[test]
    fn a_statement_without_a_limit_has_upstreams_defaults() {
        let parsed = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        let Statement::Input(input) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        let Statement::Output(output) = &parsed.statements[1] else {
            panic!("expected an output");
        };
        // `TAKE_ALL_LEAVE_NONE` and `ACCEPT_ALL_WITHOUT_RESTRAINT`.
        assert_eq!(input.limits[0].quantity, Budget::Unlimited);
        assert_eq!(input.limits[0].retention, Budget::Shared(0));
        assert_eq!(output.limits[0].quantity, Budget::Unlimited);
        assert_eq!(output.limits[0].retention, Budget::Unlimited);
    }

    #[test]
    fn labels_can_be_quoted_or_a_comma_separated_list() {
        let parsed =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM \"to be smelted\"\n    OUTPUT TO a, b\nEND");
        let Statement::Input(input) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        let Statement::Output(output) = &parsed.statements[1] else {
            panic!("expected an output");
        };
        assert_eq!(input.labels, vec!["to be smelted".to_owned()]);
        assert_eq!(output.labels, vec!["a".to_owned(), "b".to_owned()]);
    }

    #[test]
    fn a_side_qualifier_is_read_after_the_label() {
        let parsed =
            trigger("EVERY 20 TICKS DO\n    OUTPUT RETAIN 1 coal TO furnace BOTTOM SIDE\nEND");
        let Statement::Output(io) = &parsed.statements[0] else {
            panic!("expected an output");
        };
        assert_eq!(io.labels, vec!["furnace".to_owned()]);
        assert_eq!(io.sides, vec![Side::Down]);
    }

    #[test]
    fn several_sides_and_the_each_keyword_after_from_parse() {
        let parsed = trigger(
            "EVERY 20 TICKS DO\n    INPUT 1 \"redstone\" FROM EACH a TOP, BOTTOM SIDE\nEND",
        );
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert!(io.each_block);
        assert_eq!(io.sides, vec![Side::Up, Side::Down]);
        assert_eq!(
            io.limits[0].filter.ids,
            vec![Pattern::new("\"redstone\"").expect("the quoted pattern parses")]
        );
    }

    #[test]
    fn except_and_a_trailing_comma_are_read() {
        let parsed = trigger(
            "EVERY 20 TICKS DO\n    INPUT *ingot* EXCEPT iron_ingot, gold_ingot, FROM a\n    OUTPUT 5 EXCEPT copper_ingot TO b\nEND",
        );
        let Statement::Input(input) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert!(
            input.limits[0]
                .filter
                .matches("minecraft:iron_ingot_2", &TagTable::default())
        );
        assert!(
            !input.limits[0]
                .filter
                .matches("minecraft:iron_ingot", &TagTable::default())
        );
        let Statement::Output(output) = &parsed.statements[1] else {
            panic!("expected an output");
        };
        assert!(
            !output.limits[0]
                .filter
                .matches("minecraft:copper_ingot", &TagTable::default())
        );
        assert!(
            output.limits[0]
                .filter
                .matches("minecraft:gold_ingot", &TagTable::default())
        );
    }

    // ---------------------------------------------------------------------
    // Quoted resource patterns (upstream's `StringResource`)
    // ---------------------------------------------------------------------

    fn filter_of(source: &str) -> Filter {
        let parsed = trigger(source);
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        io.limits[0].filter.clone()
    }

    #[test]
    fn a_quoted_pattern_is_a_regex_over_the_resource_name() {
        let filter =
            filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:(iron|gold)_ingot\" FROM a\nEND");
        assert!(filter.matches("minecraft:iron_ingot", &TagTable::default()));
        assert!(filter.matches("minecraft:gold_ingot", &TagTable::default()));
        assert!(!filter.matches("minecraft:stone", &TagTable::default()));
    }

    #[test]
    fn a_quoted_pattern_without_metacharacters_is_exact_and_namespace_free() {
        let filter = filter_of("EVERY 20 TICKS DO\n    INPUT \"redstone\" FROM a\nEND");
        assert!(filter.matches("minecraft:redstone", &TagTable::default()));
        // Upstream's fromString gives a one-part pattern the namespace `.*`.
        assert!(filter.matches("mymod:redstone", &TagTable::default()));
        assert!(!filter.matches("minecraft:redstone_torch", &TagTable::default()));
    }

    #[test]
    fn a_quoted_pattern_splits_its_namespace_from_its_name() {
        let filter = filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:.*_ingot\" FROM a\nEND");
        assert!(filter.matches("minecraft:iron_ingot", &TagTable::default()));
        assert!(!filter.matches("mymod:iron_ingot", &TagTable::default()));
        assert!(!filter.matches("minecraft:iron_ore", &TagTable::default()));
    }

    #[test]
    fn a_regex_reads_dot_star_plus_question_and_a_class() {
        let filter =
            filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:iron_[a-z]+\" FROM a\nEND");
        assert!(filter.matches("minecraft:iron_ingot", &TagTable::default()));
        assert!(!filter.matches("minecraft:iron_INGOT", &TagTable::default()));
        assert!(!filter.matches("minecraft:iron_", &TagTable::default()));
        let optional =
            filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:iron_?ingot\" FROM a\nEND");
        assert!(optional.matches("minecraft:iron_ingot", &TagTable::default()));
        assert!(optional.matches("minecraft:ironingot", &TagTable::default()));
        let counted =
            filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:iron_[a-z]{2,3}\" FROM a\nEND");
        assert!(counted.matches("minecraft:iron_in", &TagTable::default()));
        assert!(!counted.matches("minecraft:iron_i", &TagTable::default()));
    }

    #[test]
    fn a_regex_is_a_full_match_not_a_substring() {
        let filter = filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:.*in\" FROM a\nEND");
        assert!(!filter.matches("minecraft:iron_ingot", &TagTable::default()));
        let anchored =
            filter_of("EVERY 20 TICKS DO\n    INPUT \"^minecraft:.*_ingot$\" FROM a\nEND");
        assert!(anchored.matches("minecraft:iron_ingot", &TagTable::default()));
    }

    #[test]
    fn an_escaped_metacharacter_is_literal() {
        let filter =
            filter_of("EVERY 20 TICKS DO\n    INPUT \"minecraft:iron\\.ingot\" FROM a\nEND");
        assert!(filter.matches("minecraft:iron.ingot", &TagTable::default()));
        assert!(!filter.matches("minecraft:iron_ingot", &TagTable::default()));
    }

    #[test]
    fn a_quoted_star_is_a_regex_quantifier_and_needs_something_before_it() {
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT \"*ingot*\" FROM a\nEND")
            .expect_err("a quoted star is a regex, not a glob");
        assert!(error.message.contains("regex"), "{}", error.message);
    }

    #[test]
    fn a_regex_the_subset_cannot_read_is_refused() {
        let error =
            Program::parse("EVERY 20 TICKS DO\n    INPUT \"minecraft:iron(?i)_ingot\" FROM a\nEND")
                .expect_err("an inline flag group is not in the subset");
        assert!(error.message.contains("regex"), "{}", error.message);
    }

    #[test]
    fn a_quoted_resource_reads_its_type_field() {
        // Upstream's four fields (type, namespace, name) with the type the pin
        // serves: a fluid pattern reads fluid tanks only.
        let filter = filter_of("EVERY 20 TICKS DO\n    INPUT \"sfm:fluid:.*:water\" FROM a\nEND");
        let tags = TagTable::default();
        assert!(filter.matches_resource(ResourceKind::Fluid, "minecraft:water", &tags));
        assert!(!filter.matches_resource(ResourceKind::Item, "minecraft:water", &tags));
    }

    #[test]
    fn a_resource_id_with_more_than_four_fields_is_refused() {
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT a:b:c:d:e FROM a\nEND")
            .expect_err("five fields is not a resource id");
        assert!(
            error.message.contains("more than four"),
            "{}",
            error.message
        );
    }

    #[test]
    fn the_fluid_shorthand_names_the_fluid_type_and_matches_water() {
        // The jar's resource_types.sfml: `INPUT fluid:: from a` is
        // `INPUT sfm:fluid:*:* FROM a`, and `fluid::water` is `sfm:fluid:*:water`.
        let tags = TagTable::default();
        let any = filter_of("EVERY 20 TICKS DO\n    INPUT fluid:: FROM a\nEND");
        assert!(any.matches_resource(ResourceKind::Fluid, "minecraft:water", &tags));
        assert!(any.matches_resource(ResourceKind::Fluid, "minecraft:lava", &tags));
        assert!(!any.matches_resource(ResourceKind::Item, "minecraft:water", &tags));
        let water = filter_of("EVERY 20 TICKS DO\n    INPUT fluid::water FROM a\nEND");
        assert!(water.matches_resource(ResourceKind::Fluid, "minecraft:water", &tags));
        assert!(!water.matches_resource(ResourceKind::Fluid, "minecraft:lava", &tags));
    }

    #[test]
    fn a_full_resource_id_names_its_type_namespace_and_name() {
        // `sfm:fluid:*:water`: type sfm:fluid, namespace any, name water.
        let tags = TagTable::default();
        let filter = filter_of("EVERY 20 TICKS DO\n    INPUT sfm:fluid:*:water FROM a\nEND");
        assert!(filter.matches_resource(ResourceKind::Fluid, "minecraft:water", &tags));
        // `minecraft:iron_ingot`: the port's bare two-part rule stays an item.
        let item = filter_of("EVERY 20 TICKS DO\n    INPUT minecraft:iron_ingot FROM a\nEND");
        assert!(item.matches_resource(ResourceKind::Item, "minecraft:iron_ingot", &tags));
        assert!(!item.matches_resource(ResourceKind::Fluid, "minecraft:iron_ingot", &tags));
    }

    #[test]
    fn a_bare_pattern_keeps_its_glob() {
        // The differential: an unquoted token is the port's glob, not a regex.
        let filter = filter_of("EVERY 20 TICKS DO\n    INPUT *ingot* FROM a\nEND");
        assert!(filter.matches("minecraft:iron_ingot", &TagTable::default()));
        assert!(!filter.matches("minecraft:stone", &TagTable::default()));
    }

    // ---------------------------------------------------------------------
    // WITH clauses (upstream's `With`, 0.2.12)
    // ---------------------------------------------------------------------

    /// A tag table from `(item id, tag ids)` pairs.
    fn tags(entries: &[(&str, &[&str])]) -> TagTable {
        TagTable::new(entries.iter().map(|(item, list)| {
            (
                ResourceKind::Item,
                (*item).to_owned(),
                list.iter().map(|tag| (*tag).to_owned()).collect(),
            )
        }))
    }

    fn tagged(mut world: World, entries: &[(&str, &[&str])]) -> World {
        world.tags = tags(entries);
        world
    }

    #[test]
    fn a_with_clause_is_not_a_resource_id() {
        let parsed = trigger("EVERY 20 TICKS DO\n    INPUT WITH TAG minecraft:planks FROM a\nEND");
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert!(
            io.limits[0].filter.ids.is_empty(),
            "WITH TAG is a clause, not an id: {:?}",
            io.limits[0].filter.ids
        );
    }

    #[test]
    fn a_with_clause_after_a_resource_keeps_the_resource() {
        let parsed =
            trigger("EVERY 20 TICKS DO\n    INPUT stone WITH #minecraft:planks FROM a\nEND");
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert_eq!(
            io.limits[0].filter.ids,
            vec![Pattern::new("stone").expect("a pattern")]
        );
    }

    #[test]
    fn a_condition_reads_a_with_clause() {
        let parsed = program(
            "EVERY 20 TICKS DO\n    IF a HAS >= 1 stone WITH TAG minecraft:planks THEN\n        FORGET\n    END\nEND",
        );
        assert_eq!(parsed.triggers.len(), 1);
    }

    #[test]
    fn a_with_clause_needs_a_tag() {
        for source in [
            "EVERY 20 TICKS DO\n    INPUT WITH FROM a\nEND",
            "EVERY 20 TICKS DO\n    INPUT WITH TAG FROM a\nEND",
            "EVERY 20 TICKS DO\n    INPUT WITH ( TAG minecraft:planks FROM a\nEND",
        ] {
            assert!(
                Program::parse(source).is_err(),
                "WITH without a complete tag clause is an error: {source}"
            );
        }
    }

    #[test]
    fn a_tag_matcher_reads_a_namespace_and_its_path() {
        let matcher = TagMatcher::new("minecraft:planks").expect("a tag parses");
        assert!(matcher.matches("minecraft:planks"));
        assert!(!matcher.matches("c:planks"), "the namespace is read");
        assert!(!matcher.matches("minecraft:logs"));
        assert!(
            !matcher.matches("minecraft:mineable/axe"),
            "a deeper path fails a shorter pattern"
        );
    }

    #[test]
    fn a_tag_matcher_wildcards_one_element_and_double_star_takes_the_rest() {
        let one = TagMatcher::new("*:planks").expect("a tag parses");
        assert!(one.matches("c:planks"));
        assert!(one.matches("minecraft:planks"));
        let single = TagMatcher::new("minecraft:*").expect("a tag parses");
        assert!(single.matches("minecraft:planks"));
        assert!(
            !single.matches("minecraft:mineable/axe"),
            "`*` is one element"
        );
        let deep = TagMatcher::new("minecraft:enchantable/**").expect("a tag parses");
        assert!(deep.matches("minecraft:enchantable/mining"));
        assert!(deep.matches("minecraft:enchantable/mining/loot"));
        assert!(
            !deep.matches("minecraft:enchantable"),
            "`**` needs an element"
        );
    }

    #[test]
    fn a_tag_matcher_without_a_namespace_matches_every_namespace() {
        let matcher = TagMatcher::new("#ingots").expect("a tag parses");
        assert!(matcher.matches("c:ingots"));
        assert!(matcher.matches("forge:ingots"));
        assert!(!matcher.matches("forge:ingots/iron"));
    }

    /// A source at 0 with planks, a log and stone, and an empty target at 1.
    fn tag_scene() -> World {
        tagged(
            scene(
                &[
                    (at(0), 0, "minecraft:oak_planks", 3),
                    (at(0), 0, "minecraft:oak_log", 3),
                    (at(0), 0, "minecraft:stone", 3),
                    (at(1), 0, "", 0),
                ],
                &[("a", at(0)), ("b", at(1))],
            ),
            &[
                ("minecraft:oak_planks", &["minecraft:planks"]),
                ("minecraft:oak_log", &["minecraft:logs"]),
            ],
        )
    }

    #[test]
    fn a_with_clause_filters_an_input_by_the_items_tags() {
        let moves = plan(
            &trigger(
                "EVERY 20 TICKS DO\n    INPUT WITH TAG minecraft:planks FROM a\n    OUTPUT TO b\nEND",
            ),
            &tag_scene(),
        );
        assert_eq!(moves.len(), 1, "{moves:?}");
        assert_eq!(moves[0].resource, "minecraft:oak_planks");
        assert_eq!(moves[0].max, 3);
    }

    #[test]
    fn without_tag_is_the_negation_of_the_clause() {
        let moves = plan(
            &trigger(
                "EVERY 20 TICKS DO\n    INPUT WITHOUT TAG minecraft:planks FROM a\n    OUTPUT TO b\nEND",
            ),
            &tag_scene(),
        );
        let items: Vec<&str> = moves.iter().map(|step| step.resource.as_str()).collect();
        assert_eq!(items, vec!["minecraft:oak_log", "minecraft:stone"]);
    }

    #[test]
    fn a_with_clause_composes_with_not_and_or_parens() {
        let moves = plan(
            &trigger(
                "EVERY 20 TICKS DO\n    INPUT WITH (TAG minecraft:planks OR TAG minecraft:logs) AND NOT TAG minecraft:planks FROM a\n    OUTPUT TO b\nEND",
            ),
            &tag_scene(),
        );
        assert_eq!(moves.len(), 1, "{moves:?}");
        assert_eq!(moves[0].resource, "minecraft:oak_log");
    }

    #[test]
    fn an_output_with_a_tag_clause_still_fills_an_empty_slot() {
        let world = tagged(
            scene(
                &[(at(0), 0, "minecraft:oak_planks", 2), (at(1), 0, "", 0)],
                &[("a", at(0)), ("b", at(1))],
            ),
            &[("minecraft:oak_planks", &["minecraft:planks"])],
        );
        let moves = plan(
            &trigger(
                "EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT WITH TAG minecraft:planks TO b\nEND",
            ),
            &world,
        );
        assert_eq!(moves.len(), 1, "{moves:?}");
        assert_eq!(moves[0].to, at(1));
        assert_eq!(moves[0].max, 2);
    }

    #[test]
    fn a_has_condition_reads_a_with_clause() {
        let world = tagged(
            scene(&[(at(0), 0, "minecraft:oak_planks", 2)], &[("a", at(0))]),
            &[("minecraft:oak_planks", &["minecraft:planks"])],
        );
        let parsed = trigger(
            "EVERY 20 TICKS DO\n    IF a HAS >= 2 WITH TAG minecraft:planks THEN\n        FORGET\n    ELSE\n        FORGET\n    END\nEND",
        );
        let Statement::If(branch) = &parsed.statements[0] else {
            panic!("expected an IF");
        };
        assert!(branch.condition.test(&world));
        // The differential: the same count under a tag the planks are not in.
        let parsed = trigger(
            "EVERY 20 TICKS DO\n    IF a HAS >= 2 WITH TAG minecraft:logs THEN\n        FORGET\n    ELSE\n        FORGET\n    END\nEND",
        );
        let Statement::If(branch) = &parsed.statements[0] else {
            panic!("expected an IF");
        };
        assert!(!branch.condition.test(&world));
    }

    #[test]
    fn a_with_clause_ends_before_the_rest_of_a_condition() {
        // `AND b HAS …` belongs to the condition, not to the with clause: the
        // token after AND is no clause start.
        let parsed = program(
            "EVERY 20 TICKS DO\n    IF a HAS >= 1 stone WITH TAG minecraft:planks AND b HAS >= 1 diamond THEN\n        FORGET\n    END\nEND",
        );
        let Statement::If(branch) = &parsed.triggers[0].statements[0] else {
            panic!("expected an IF");
        };
        assert!(
            matches!(branch.condition, BoolExpr::And(_, _)),
            "{:?}",
            branch.condition
        );
    }

    // ---------------------------------------------------------------------
    // The comma-separated resource-limit list (upstream's `resourceLimitList`)
    // ---------------------------------------------------------------------

    /// A world with one labelled source holding the given stacks on side 1 and
    /// one empty labelled target.
    fn list_scene(source: &[(&str, u64)], target: &str) -> World {
        let mut slots: Vec<(Pos, u8, &str, u64)> = source
            .iter()
            .map(|(item, count)| (at(0), 1, *item, *count))
            .collect();
        slots.push((at(1), 1, "", 0));
        scene(&slots, &[("src", at(0)), (target, at(1))])
    }

    /// How many of `item` the planned moves carry, summed.
    fn moved(moves: &[Move], item: &str) -> u64 {
        moves
            .iter()
            .filter(|entry| entry.resource == item)
            .map(|entry| entry.max)
            .sum()
    }

    #[test]
    fn a_resource_limit_list_gives_every_entry_its_own_quantity() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 3 stone, 4 dirt FROM src\n    OUTPUT TO dst\nEND",
        );
        let world = list_scene(&[("minecraft:stone", 5), ("minecraft:dirt", 5)], "dst");
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:stone"), 3);
        assert_eq!(moved(&moves, "minecraft:dirt"), 4);
    }

    #[test]
    fn a_space_separated_id_list_stays_one_entry_with_one_budget() {
        // The port's lenient extension: `stone dirt` without a comma is one
        // entry, so its ids share the quantity (upstream wants `OR`).
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT 3 stone dirt FROM src\n    OUTPUT TO dst\nEND");
        let world = list_scene(&[("minecraft:stone", 5), ("minecraft:dirt", 5)], "dst");
        let moves = plan(&tick, &world);
        assert_eq!(
            moved(&moves, "minecraft:stone") + moved(&moves, "minecraft:dirt"),
            3
        );
    }

    #[test]
    fn a_resource_limit_entry_reads_its_own_with_clause() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 3 WITH TAG minecraft:mineable/axe, 3 stone FROM src\n    OUTPUT TO dst\nEND",
        );
        let mut world = list_scene(&[("minecraft:oak_log", 5), ("minecraft:stone", 5)], "dst");
        world.tags = TagTable::new([(
            ResourceKind::Item,
            "minecraft:oak_log".to_owned(),
            vec!["minecraft:mineable/axe".to_owned()],
        )]);
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:oak_log"), 3);
        assert_eq!(moved(&moves, "minecraft:stone"), 3);
    }

    #[test]
    fn a_with_entry_moves_only_the_items_whose_tags_match() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 3 WITH TAG minecraft:mineable/axe FROM src\n    OUTPUT TO dst\nEND",
        );
        let mut world = list_scene(&[("minecraft:oak_log", 5), ("minecraft:stone", 5)], "dst");
        world.tags = TagTable::new([(
            ResourceKind::Item,
            "minecraft:oak_log".to_owned(),
            vec!["minecraft:mineable/axe".to_owned()],
        )]);
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:oak_log"), 3);
        assert_eq!(moved(&moves, "minecraft:stone"), 0);
    }

    #[test]
    fn the_statement_wide_except_applies_to_every_entry() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 3 stone, 4 dirt, 2 gold_ingot EXCEPT dirt FROM src\n    OUTPUT TO dst\nEND",
        );
        let world = list_scene(
            &[
                ("minecraft:stone", 5),
                ("minecraft:dirt", 5),
                ("minecraft:gold_ingot", 5),
            ],
            "dst",
        );
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:stone"), 3);
        assert_eq!(
            moved(&moves, "minecraft:dirt"),
            0,
            "EXCEPT applies to the dirt entry"
        );
        assert_eq!(moved(&moves, "minecraft:gold_ingot"), 2);
    }

    #[test]
    fn a_resource_limit_entry_reads_its_own_retention() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 3 RETAIN 1 stone, 2 RETAIN 2 dirt FROM src\n    OUTPUT TO dst\nEND",
        );
        let world = list_scene(&[("minecraft:stone", 5), ("minecraft:dirt", 5)], "dst");
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:stone"), 3);
        assert_eq!(moved(&moves, "minecraft:dirt"), 2);
    }

    #[test]
    fn an_output_resource_limit_list_caps_each_entry() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM src\n    OUTPUT 2 stone, 1 dirt TO dst\nEND",
        );
        let world = list_scene(&[("minecraft:stone", 5), ("minecraft:dirt", 5)], "dst");
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:stone"), 2);
        assert_eq!(moved(&moves, "minecraft:dirt"), 1);
    }

    #[test]
    fn a_resource_limit_entry_can_be_a_bare_with_clause() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 1 stone, WITH TAG minecraft:planks FROM src\n    OUTPUT TO dst\nEND",
        );
        let mut world = list_scene(
            &[("minecraft:stone", 5), ("minecraft:oak_planks", 5)],
            "dst",
        );
        world.tags = TagTable::new([(
            ResourceKind::Item,
            "minecraft:oak_planks".to_owned(),
            vec!["minecraft:planks".to_owned()],
        )]);
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:stone"), 1);
        assert_eq!(moved(&moves, "minecraft:oak_planks"), 5);
    }

    #[test]
    fn a_resource_limit_list_entry_cannot_be_empty() {
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT 3 stone, , 4 dirt FROM a\nEND")
            .expect_err("an empty entry is an error");
        assert_eq!(error.line, 2);
    }

    #[test]
    fn a_trailing_comma_before_from_is_allowed() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT 3 stone, FROM src\n    OUTPUT TO dst\nEND");
        let world = list_scene(&[("minecraft:stone", 5)], "dst");
        assert_eq!(moved(&plan(&tick, &world), "minecraft:stone"), 3);
    }

    #[test]
    fn each_block_and_the_resource_limit_list_compose() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 3 stone, 4 dirt FROM EACH src\n    OUTPUT TO dst\nEND",
        );
        let mut world = scene(
            &[
                (at(0), 1, "minecraft:stone", 5),
                (at(0), 1, "minecraft:dirt", 5),
                (at(2), 1, "minecraft:stone", 5),
                (at(2), 1, "minecraft:dirt", 5),
                (at(1), 1, "", 0),
            ],
            &[("src", at(0)), ("dst", at(1))],
        );
        world.labels.push(Labelled {
            label: "src".to_owned(),
            pos: at(2),
        });
        world.reachable.push(at(2));
        let moves = plan(&tick, &world);
        assert_eq!(moved(&moves, "minecraft:dirt"), 8);
    }

    #[test]
    fn a_condition_reads_a_quoted_pattern_too() {
        let parsed = program(
            "EVERY 20 TICKS DO\n    IF a HAS >= 1 \"minecraft:(iron|gold)_ingot\" THEN\n        FORGET\n    END\nEND",
        );
        let Statement::If(statement) = &parsed.triggers[0].statements[0] else {
            panic!("expected an if");
        };
        let BoolExpr::Has(has) = &statement.condition else {
            panic!("expected a has");
        };
        assert!(
            has.filter
                .matches("minecraft:gold_ingot", &TagTable::default())
        );
        assert!(!has.filter.matches("minecraft:stone", &TagTable::default()));
    }

    #[test]
    fn a_line_this_slice_cannot_read_names_its_line() {
        let error = Program::parse("EVERY 20 TICKS DO\n    IF a\nEND")
            .expect_err("an unsupported statement is an error");
        assert_eq!(error.line, 2);
        assert!(error.message.contains("IF"), "{}", error.message);
    }

    #[test]
    fn an_unclosed_trigger_is_an_error() {
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT FROM a\n")
            .expect_err("a trigger without END is an error");
        assert!(error.message.contains("END"), "{}", error.message);
    }

    #[test]
    fn a_statement_outside_a_trigger_is_an_error() {
        let error = Program::parse("INPUT FROM a").expect_err("no trigger to hold it");
        assert!(error.message.contains("EVERY"), "{}", error.message);
    }

    // ---------------------------------------------------------------------
    // The tick
    // ---------------------------------------------------------------------

    /// The clocks of one program tick: a manager tick and no level.
    fn ticking(manager_tick: u64) -> Clocks {
        Clocks {
            manager_tick,
            game_time: None,
        }
    }

    #[test]
    fn a_timer_fires_on_the_manager_tick_its_interval_divides() {
        let every_twenty = trigger("EVERY 20 TICKS DO\n    FORGET\nEND");
        // Upstream's `Interval.shouldTick` is `tick % ticks == offset`; the
        // manager counts up before it ticks its program, so 0 is never seen.
        assert!(due(&every_twenty, ticking(0), 0));
        assert!(!due(&every_twenty, ticking(1), 0));
        assert!(!due(&every_twenty, ticking(19), 0));
        assert!(due(&every_twenty, ticking(20), 0));
        assert!(!due(&every_twenty, ticking(21), 0));
        assert!(due(&every_twenty, ticking(40), 0));
    }

    #[test]
    fn a_timer_offset_is_a_residue_not_a_delay() {
        let offset = trigger("EVERY 20 +5 TICKS DO\n    FORGET\nEND");
        assert!(
            !due(&offset, ticking(20), 0),
            "20 % 20 is 0, not the offset 5"
        );
        assert!(!due(&offset, ticking(21), 0));
        assert!(due(&offset, ticking(25), 0));
        assert!(due(&offset, ticking(45), 0));
    }

    #[test]
    fn a_global_timer_reads_the_level_game_time() {
        let global = trigger("EVERY 20 GLOBAL TICKS DO\n    FORGET\nEND");
        fn with_time(manager_tick: u64, game_time: u64) -> Clocks {
            Clocks {
                manager_tick,
                game_time: Some(game_time),
            }
        }
        assert_eq!(
            executions(&global, with_time(20, 21), 0),
            0,
            "the manager tick is not the GLOBAL clock"
        );
        assert_eq!(executions(&global, with_time(21, 20), 0), 1);
        assert_eq!(
            executions(
                &global,
                Clocks {
                    manager_tick: 20,
                    game_time: None,
                },
                0
            ),
            0,
            "no level, no game time, no fire"
        );
    }

    #[test]
    fn an_interval_reads_its_whole_grammar() {
        fn interval(source: &str) -> Interval {
            match trigger(&format!("EVERY {source} DO\n    FORGET\nEND")).kind {
                TriggerKind::Timer(interval) => interval,
                TriggerKind::Redstone => panic!("EVERY {source} is not a timer"),
            }
        }
        assert_eq!(
            interval("TICKS"),
            Interval {
                ticks: 1,
                alignment: IntervalAlignment::Local,
                offset: 0,
            },
            "a missing number is one tick"
        );
        assert_eq!(
            interval("2 SECONDS"),
            Interval {
                ticks: 40,
                alignment: IntervalAlignment::Local,
                offset: 0,
            },
            "SECONDS is 20 ticks apiece"
        );
        assert_eq!(
            interval("20g TICKS"),
            Interval {
                ticks: 20,
                alignment: IntervalAlignment::Global,
                offset: 0,
            },
            "the g suffix is GLOBAL"
        );
        assert_eq!(
            interval("20 GLOBAL TICKS"),
            Interval {
                ticks: 20,
                alignment: IntervalAlignment::Global,
                offset: 0,
            },
            "GLOBAL is the level clock"
        );
        assert_eq!(
            interval("20 TICK"),
            Interval {
                ticks: 20,
                alignment: IntervalAlignment::Local,
                offset: 0,
            },
            "TICK is TICKS"
        );
        assert_eq!(
            interval("2 +1 SECONDS"),
            Interval {
                ticks: 40,
                alignment: IntervalAlignment::Local,
                offset: 20,
            },
            "SECONDS scales the offset too"
        );
        assert_eq!(
            interval("20 + 5 TICKS"),
            Interval {
                ticks: 20,
                alignment: IntervalAlignment::Local,
                offset: 5,
            },
            "the plus and the number may be separate tokens"
        );
    }

    #[test]
    fn a_pulse_trigger_is_due_only_when_a_pulse_is_pending() {
        let pulse = trigger("EVERY REDSTONE PULSE DO\n    FORGET\nEND");
        assert_eq!(pulse.kind, TriggerKind::Redstone);
        assert!(!due(&pulse, ticking(0), 0));
        assert!(!due(&pulse, ticking(20), 0));
        assert!(due(&pulse, ticking(7), 1), "a pulse is due off the timer");
        assert_eq!(executions(&pulse, ticking(7), 3), 3, "one run per pulse");
        let timer = trigger("EVERY 20 TICKS DO\n    FORGET\nEND");
        assert_eq!(
            executions(&timer, ticking(20), 5),
            1,
            "a timer runs once, not once per pulse"
        );
    }

    // ---------------------------------------------------------------------
    // The moves
    // ---------------------------------------------------------------------

    #[test]
    fn a_whole_stack_moves_from_the_input_label_to_the_output_label() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:diamond", 5),
                (at(1), 1, "minecraft:dirt", 1),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        assert_eq!(
            plan(&tick, &world),
            vec![Move {
                from: at(0),
                from_side: 1,
                from_slot: None,
                to: at(1),
                to_side: 1,
                to_slot: None,
                kind: ResourceKind::Item,
                resource: "minecraft:diamond".to_owned(),
                max: 5,
            }]
        );
    }

    /// A world of one label per position, every position reachable, with fluid
    /// tanks (a fluid id and a millibucket amount) instead of item slots.
    fn fluid_scene(tanks: &[(Pos, u8, &str, u64)], labels: &[(&str, Pos)]) -> World {
        let mut world = scene(&[], labels);
        world.slots = tanks
            .iter()
            .map(|(pos, side, fluid, amount)| Slot {
                pos: *pos,
                side: *side,
                index: 0,
                kind: ResourceKind::Fluid,
                resource: (*fluid).to_owned(),
                count: *amount,
                can_take: *amount > 0,
            })
            .collect();
        world
    }

    #[test]
    fn a_fluid_input_gathers_a_tank_and_the_output_targets_one() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 1000 fluid:: FROM asrc\n    OUTPUT fluid:: TO bdst\nEND",
        );
        let world = fluid_scene(
            &[(at(0), 1, "minecraft:water", 1000), (at(1), 1, "", 0)],
            &[("asrc", at(0)), ("bdst", at(1))],
        );
        assert_eq!(
            plan(&tick, &world),
            vec![Move {
                from: at(0),
                from_side: 1,
                from_slot: None,
                to: at(1),
                to_side: 1,
                to_slot: None,
                kind: ResourceKind::Fluid,
                resource: "minecraft:water".to_owned(),
                max: 1000,
            }]
        );
    }

    #[test]
    fn the_item_form_moves_nothing_from_a_fluid_tank() {
        // The differential: the same tank read as an item gathers nothing.
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        let world = fluid_scene(
            &[(at(0), 1, "minecraft:water", 1000), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_fluid_limit_does_not_gather_an_item_slot() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT fluid:: FROM a\n    OUTPUT TO b\nEND");
        let world = scene(
            &[(at(0), 1, "minecraft:water", 1000)],
            &[("a", at(0)), ("b", at(1))],
        );
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_fluid_quantity_is_capped_in_millibuckets() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 500 fluid:: FROM asrc\n    OUTPUT fluid:: TO bdst\nEND",
        );
        let world = fluid_scene(
            &[(at(0), 1, "minecraft:water", 1000), (at(1), 1, "", 0)],
            &[("asrc", at(0)), ("bdst", at(1))],
        );
        assert_eq!(plan(&tick, &world).first().map(|step| step.max), Some(500));
    }

    #[test]
    fn a_has_condition_counts_a_fluid_tank() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    IF a HAS >= 1000 fluid:: THEN\n        INPUT fluid:: FROM a\n        OUTPUT fluid:: TO b\n    ELSE\n        INPUT fluid:: FROM a\n        OUTPUT fluid:: TO c\n    END\nEND",
        );
        let world = fluid_scene(
            &[
                (at(0), 1, "minecraft:water", 1000),
                (at(1), 1, "", 0),
                (at(2), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(2))],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].to, at(1), "the condition counted the tank");
    }

    #[test]
    fn a_with_clause_filters_a_fluid_by_its_fluid_tags() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT fluid:: WITH TAG minecraft:water FROM a\n    OUTPUT fluid:: TO b\nEND",
        );
        let mut world = fluid_scene(
            &[(at(0), 1, "minecraft:water", 1000), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        world.tags = TagTable::new([(
            ResourceKind::Fluid,
            "minecraft:water".to_owned(),
            vec!["minecraft:water".to_owned()],
        )]);
        assert_eq!(plan(&tick, &world).len(), 1);
        // A tank of another fluid carries no matching tag.
        world.slots[0].resource = "minecraft:lava".to_owned();
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_quantity_is_shared_by_every_slot_it_gathers() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT 5 FROM a\n    OUTPUT TO b\nEND");
        let mut observed = scene(
            &[
                (at(0), 1, "minecraft:stone", 3),
                (at(2), 1, "minecraft:stone", 4),
                (at(1), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        observed.labels.push(Labelled {
            label: "a".to_owned(),
            pos: at(2),
        });
        observed.reachable.push(at(2));
        let moves = plan(&tick, &observed);
        assert_eq!(moves.len(), 2);
        assert_eq!((moves[0].from, moves[0].max), (at(0), 3));
        assert_eq!((moves[1].from, moves[1].max), (at(2), 2));
    }

    #[test]
    fn each_after_from_gives_every_block_its_own_quantity() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT 5 FROM EACH a\n    OUTPUT TO b\nEND");
        let mut observed = scene(
            &[
                (at(0), 1, "minecraft:stone", 3),
                (at(2), 1, "minecraft:stone", 4),
                (at(1), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        observed.labels.push(Labelled {
            label: "a".to_owned(),
            pos: at(2),
        });
        observed.reachable.push(at(2));
        let moves = plan(&tick, &observed);
        assert_eq!(moves.len(), 2);
        assert_eq!((moves[0].from, moves[0].max), (at(0), 3));
        assert_eq!((moves[1].from, moves[1].max), (at(2), 4));
    }

    #[test]
    fn each_after_to_gives_every_target_block_its_own_quantity() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT 1 TO EACH b\nEND");
        let mut observed = scene(
            &[
                (at(0), 1, "minecraft:stone", 9),
                (at(1), 1, "", 0),
                (at(3), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        observed.labels.push(Labelled {
            label: "b".to_owned(),
            pos: at(3),
        });
        observed.reachable.push(at(3));
        let moves = plan(&tick, &observed);
        assert_eq!(moves.len(), 2);
        assert_eq!((moves[0].to, moves[0].max), (at(1), 1));
        assert_eq!((moves[1].to, moves[1].max), (at(3), 1));
    }

    #[test]
    fn each_gives_every_matching_resource_its_own_quantity() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT 5 EACH *ingot* FROM a\n    OUTPUT TO b\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:iron_ingot", 8),
                (at(0), 1, "minecraft:gold_ingot", 2),
                (at(1), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 2);
        assert_eq!(
            (moves[0].resource.as_str(), moves[0].max),
            ("minecraft:iron_ingot", 5)
        );
        assert_eq!(
            (moves[1].resource.as_str(), moves[1].max),
            ("minecraft:gold_ingot", 2)
        );
    }

    #[test]
    fn a_retention_leaves_that_many_in_the_source() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT 10 RETAIN 3 FROM a\n    OUTPUT TO b\nEND");
        let world = scene(
            &[(at(0), 1, "minecraft:stone", 10), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].max, 7);
    }

    #[test]
    fn a_retention_larger_than_the_stack_moves_nothing() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT RETAIN 3 FROM a\n    OUTPUT TO b\nEND");
        let world = scene(
            &[(at(0), 1, "minecraft:stone", 2), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_filter_only_moves_what_it_names() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT stone FROM a\n    OUTPUT TO b\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:stone", 3),
                (at(0), 1, "minecraft:dirt", 3),
                (at(1), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].resource, "minecraft:stone");
    }

    #[test]
    fn an_output_quantity_and_retention_cap_what_goes_in() {
        let capped = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT 4 TO b\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:stone", 9),
                (at(1), 1, "minecraft:dirt", 1),
                (at(1), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        assert_eq!(plan(&capped, &world)[0].max, 4);

        let topped_up =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT RETAIN 5 TO b\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:stone", 9),
                (at(1), 1, "minecraft:stone", 3),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        assert_eq!(plan(&topped_up, &world)[0].max, 2);

        let already_full =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT RETAIN 5 TO b\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:stone", 9),
                (at(1), 1, "minecraft:stone", 5),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        assert!(plan(&already_full, &world).is_empty());
    }

    #[test]
    fn forget_drops_what_the_inputs_gathered() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    FORGET\n    OUTPUT TO b\nEND");
        let world = scene(
            &[(at(0), 1, "minecraft:stone", 9), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_forget_label_drops_only_what_that_label_gathered() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a, b\n    FORGET a\n    OUTPUT TO c\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:diamond", 5),
                (at(1), 1, "minecraft:gold_ingot", 5),
                (at(2), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(2))],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(
            (moves[0].from, moves[0].resource.as_str(), moves[0].max),
            (at(1), "minecraft:gold_ingot", 5)
        );
    }

    #[test]
    fn a_forget_of_a_label_that_gathered_nothing_keeps_everything() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    FORGET b\n    OUTPUT TO c\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:stone", 3),
                (at(1), 1, "", 0),
                (at(2), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(2))],
        );
        assert_eq!(plan(&tick, &world)[0].max, 3);
    }

    #[test]
    fn a_second_output_takes_what_the_first_left() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT 4 TO b\n    OUTPUT TO c\nEND");
        let world = scene(
            &[
                (at(0), 1, "minecraft:stone", 9),
                (at(1), 1, "", 0),
                (at(3), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(3))],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 2);
        assert_eq!((moves[0].to, moves[0].max), (at(1), 4));
        assert_eq!((moves[1].to, moves[1].max), (at(3), 5));
    }

    #[test]
    fn a_label_off_the_network_moves_nothing() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        let mut world = scene(
            &[(at(0), 1, "minecraft:stone", 9), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        // The source is labelled but no cable reaches it.
        world.reachable.retain(|pos| *pos != at(0));
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_side_qualifier_picks_the_face_and_an_unqualified_label_the_first_with_slots() {
        let named =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a BOTTOM SIDE\n    OUTPUT TO b\nEND");
        let world = scene(
            &[
                (at(0), 0, "minecraft:stone", 4),
                (at(0), 1, "minecraft:dirt", 7),
                (at(1), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1))],
        );
        let moves = plan(&named, &world);
        assert_eq!(
            (moves[0].from_side, moves[0].resource.as_str()),
            (0, "minecraft:stone")
        );

        let unqualified = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        let moves = plan(&unqualified, &world);
        assert_eq!(
            (moves[0].from_side, moves[0].resource.as_str()),
            (0, "minecraft:stone")
        );
    }

    #[test]
    fn a_slot_the_side_cannot_take_is_left_alone() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        let mut world = scene(
            &[(at(0), 1, "minecraft:stone", 4), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        world.slots[0].can_take = false;
        assert!(plan(&tick, &world).is_empty());
    }

    #[test]
    fn a_program_with_no_statement_makes_no_move() {
        let empty = program("NAME \"nothing\"");
        assert!(empty.is_empty());
        let tick = trigger("EVERY 20 TICKS DO\nEND");
        assert!(plan(&tick, &World::default()).is_empty());
    }

    // ---------------------------------------------------------------------
    // EMPTY SLOTS IN: the slot-selection rule (upstream #365, OUTPUT only)
    // ---------------------------------------------------------------------

    /// A world where `pos` has the given (index, item, count) slots on side 1.
    fn with_slots(mut world: World, pos: Pos, slots: &[(usize, &str, u64)]) -> World {
        world.slots.retain(|slot| slot.pos != pos);
        for (index, item, count) in slots {
            world.slots.push(Slot {
                pos,
                side: 1,
                index: *index,
                kind: ResourceKind::Item,
                resource: (*item).to_owned(),
                count: *count,
                can_take: *count > 0,
            });
        }
        world
    }

    #[test]
    fn empty_slots_in_is_read_before_the_labels() {
        let parsed = trigger("EVERY 20 TICKS DO\n    OUTPUT TO EMPTY SLOTS IN b\nEND");
        let Statement::Output(io) = &parsed.statements[0] else {
            panic!("expected an output");
        };
        assert!(io.empty_slots);
        assert_eq!(io.labels, vec!["b".to_owned()]);
        let plain = trigger("EVERY 20 TICKS DO\n    OUTPUT TO b\nEND");
        let Statement::Output(io) = &plain.statements[0] else {
            panic!("expected an output");
        };
        assert!(!io.empty_slots);
        // A half-written modifier is still a line this slice cannot read.
        let error = Program::parse("EVERY 20 TICKS DO\n    OUTPUT TO EMPTY b\nEND")
            .expect_err("EMPTY without SLOTS IN is an error");
        assert!(error.message.contains("SLOTS"), "{}", error.message);
    }

    #[test]
    fn an_output_to_empty_slots_selects_the_empty_slot_not_the_occupied_one() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO EMPTY SLOTS IN b\nEND");
        let world = with_slots(
            scene(
                &[(at(0), 1, "minecraft:diamond", 5)],
                &[("a", at(0)), ("b", at(1))],
            ),
            at(1),
            &[(0, "minecraft:diamond", 3), (1, "", 0)],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(
            moves[0].to_slot,
            Some(1),
            "the empty slot, not the occupied one"
        );
        // The same program without the modifier lets the handler choose.
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        assert_eq!(plan(&plain, &world)[0].to_slot, None);
    }

    #[test]
    fn an_output_to_empty_slots_plans_nothing_when_every_slot_is_occupied() {
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO EMPTY SLOTS IN b\nEND");
        let world = with_slots(
            scene(
                &[(at(0), 1, "minecraft:stone", 9)],
                &[("a", at(0)), ("b", at(1))],
            ),
            at(1),
            &[(0, "minecraft:diamond", 3), (1, "minecraft:dirt", 2)],
        );
        assert!(plan(&tick, &world).is_empty(), "no empty slot, no target");
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        assert_eq!(
            plan(&plain, &world).len(),
            1,
            "the plain form stacks on the occupied slot"
        );
    }

    #[test]
    fn empty_slots_retention_counts_only_what_empty_slots_hold() {
        // b holds 5 diamonds in one occupied slot and has one empty slot.
        let with_empty = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT RETAIN 5 TO EMPTY SLOTS IN b\nEND",
        );
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT RETAIN 5 TO b\nEND");
        let world = with_slots(
            scene(
                &[
                    (at(0), 1, "minecraft:diamond", 9),
                    (at(1), 1, "minecraft:diamond", 5),
                ],
                &[("a", at(0)), ("b", at(1))],
            ),
            at(1),
            &[(0, "minecraft:diamond", 5), (1, "", 0)],
        );
        assert_eq!(
            plan(&with_empty, &world)[0].max,
            5,
            "the occupied stack is not counted against the retention"
        );
        assert!(
            plan(&plain, &world).is_empty(),
            "the plain form sees the 5 already there"
        );
    }

    // ---------------------------------------------------------------------
    // SLOT RANGES: `SLOTS <n>` / `SLOTS <n>-<m>` after a label access
    // (upstream's `slotqualifier : (SLOTS | SLOT) rangeset`)
    // ---------------------------------------------------------------------

    #[test]
    fn an_input_from_a_slot_range_gathers_only_the_named_slots() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a SLOTS 1\n    OUTPUT TO b\nEND");
        let world = with_slots(
            with_slots(
                scene(&[], &[("a", at(0)), ("b", at(1))]),
                at(0),
                &[(0, "minecraft:diamond", 5), (1, "minecraft:stone", 5)],
            ),
            at(1),
            &[(0, "", 0)],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1, "only slot 1 is read");
        assert_eq!(moves[0].resource, "minecraft:stone");
        // The plain form reads both slots.
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        assert_eq!(plan(&plain, &world).len(), 2);
    }

    #[test]
    fn a_slot_range_set_keeps_every_named_slot() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a SLOTS 0,2-4\n    OUTPUT TO b\nEND");
        let world = with_slots(
            with_slots(
                scene(&[], &[("a", at(0)), ("b", at(1))]),
                at(0),
                &[
                    (0, "minecraft:stone", 1),
                    (1, "minecraft:stone", 1),
                    (2, "minecraft:stone", 1),
                    (3, "minecraft:stone", 1),
                    (4, "minecraft:stone", 1),
                ],
            ),
            at(1),
            &[(0, "", 0)],
        );
        assert_eq!(plan(&tick, &world).len(), 4, "slots 0, 2, 3 and 4, not 1");
    }

    #[test]
    fn a_slot_qualifier_follows_the_side_qualifier() {
        // The jar's slots_and_sides template: `from a top, west side slots 0,1,3-4`.
        let tick =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a TOP SIDE SLOT 1\n    OUTPUT TO b\nEND");
        let world = with_slots(
            with_slots(
                scene(&[], &[("a", at(0)), ("b", at(1))]),
                at(0),
                &[(0, "minecraft:diamond", 5), (1, "minecraft:stone", 5)],
            ),
            at(1),
            &[(0, "", 0)],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].resource, "minecraft:stone");
    }

    #[test]
    fn a_slot_range_input_extracts_from_that_slot() {
        // Diamonds in slots 0 and 2: the range must name slot 2 for the move,
        // not merely filter the plan - the glue extracts from `from_slot`.
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a SLOTS 2\n    OUTPUT TO b\nEND");
        let world = with_slots(
            with_slots(
                scene(&[], &[("a", at(0)), ("b", at(1))]),
                at(0),
                &[
                    (0, "minecraft:diamond", 5),
                    (1, "minecraft:stone", 5),
                    (2, "minecraft:diamond", 5),
                ],
            ),
            at(1),
            &[(0, "", 0)],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].resource, "minecraft:diamond");
        assert_eq!(moves[0].from_slot, Some(2), "not the first diamond slot");
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        assert_eq!(plan(&plain, &world)[0].from_slot, None);
    }

    #[test]
    fn an_output_to_a_slot_range_selects_that_slot() {
        let tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b SLOTS 1\nEND");
        let world = with_slots(
            with_slots(
                scene(
                    &[(at(0), 1, "minecraft:stone", 5)],
                    &[("a", at(0)), ("b", at(1))],
                ),
                at(0),
                &[(0, "minecraft:stone", 5)],
            ),
            at(1),
            &[(0, "", 0), (1, "", 0), (2, "", 0)],
        );
        let moves = plan(&tick, &world);
        assert_eq!(moves.len(), 1);
        assert_eq!(
            moves[0].to_slot,
            Some(1),
            "the named slot, not the handler's choice"
        );
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO b\nEND");
        assert_eq!(plan(&plain, &world)[0].to_slot, None);
    }

    #[test]
    fn slot_range_retention_counts_only_the_named_slots() {
        // b holds 5 diamonds in slot 0 and is empty in slot 1.
        let ranged =
            trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT RETAIN 5 TO b SLOTS 1\nEND");
        let plain = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT RETAIN 5 TO b\nEND");
        let world = with_slots(
            with_slots(
                scene(
                    &[(at(0), 1, "minecraft:diamond", 9)],
                    &[("a", at(0)), ("b", at(1))],
                ),
                at(0),
                &[(0, "minecraft:diamond", 9)],
            ),
            at(1),
            &[(0, "minecraft:diamond", 5), (1, "", 0)],
        );
        assert_eq!(
            plan(&ranged, &world)[0].max,
            5,
            "the occupied slot outside the range is not counted against the retention"
        );
        assert!(
            plan(&plain, &world).is_empty(),
            "the plain form sees the 5 already there"
        );
    }

    #[test]
    fn a_slot_range_that_ends_before_it_starts_is_an_error() {
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT FROM a SLOTS 3-1\nEND")
            .expect_err("a reversed range is an error");
        assert!(error.message.contains("3-1"), "{}", error.message);
    }

    #[test]
    fn slots_needs_a_number() {
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT FROM a SLOTS\nEND")
            .expect_err("SLOTS with no range is an error");
        assert!(error.message.contains("SLOTS"), "{}", error.message);
        // The old parser read `SLOTS nope` as two labels; it must name the token.
        let error = Program::parse("EVERY 20 TICKS DO\n    INPUT FROM a SLOTS nope\nEND")
            .expect_err("a non-number after SLOTS is an error");
        assert!(error.message.contains("nope"), "{}", error.message);
    }

    // ---------------------------------------------------------------------
    // ROUND ROBIN: one target per execution, rotating
    // (upstream's `roundrobin : ROUND ROBIN BY (LABEL | BLOCK)`)
    // ---------------------------------------------------------------------

    #[test]
    fn round_robin_is_read_after_the_labels() {
        let parsed = trigger("EVERY 20 TICKS DO\n    OUTPUT TO r1, r2 ROUND ROBIN BY BLOCK\nEND");
        let Statement::Output(io) = &parsed.statements[0] else {
            panic!("expected an output");
        };
        assert_eq!(io.round_robin.behaviour(), RoundRobinBehaviour::ByBlock);
        assert_eq!(io.labels, vec!["r1".to_owned(), "r2".to_owned()]);
        let parsed = trigger("EVERY 20 TICKS DO\n    INPUT FROM a ROUND ROBIN BY LABEL\nEND");
        let Statement::Input(io) = &parsed.statements[0] else {
            panic!("expected an input");
        };
        assert_eq!(io.round_robin.behaviour(), RoundRobinBehaviour::ByLabel);
        // The grammar requires BY: `ROUND ROBIN` alone is not a modifier.
        let error = Program::parse("EVERY 20 TICKS DO\n    OUTPUT TO a ROUND ROBIN\nEND")
            .expect_err("ROUND ROBIN needs BY BLOCK or BY LABEL");
        assert!(error.message.contains("ROUND ROBIN"), "{}", error.message);
    }

    #[test]
    fn a_round_robin_output_alternates_between_its_targets() {
        let mut tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT 1 TO r1, r2 ROUND ROBIN BY BLOCK\nEND",
        );
        let world = with_slots(
            scene(
                &[(at(0), 1, "minecraft:diamond", 9)],
                &[("a", at(0)), ("r1", at(1)), ("r2", at(2))],
            ),
            at(0),
            &[(0, "minecraft:diamond", 9)],
        );
        let world = {
            let world = with_slots(world, at(1), &[(0, "", 0)]);
            with_slots(world, at(2), &[(0, "", 0)])
        };
        let first = super::plan(&mut tick, &world);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].to, at(1), "the first execution targets r1");
        let second = super::plan(&mut tick, &world);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].to, at(2), "the second execution rotates to r2");
        let third = super::plan(&mut tick, &world);
        assert_eq!(third[0].to, at(1), "and wraps back to r1");
    }

    #[test]
    fn a_plain_output_fills_the_first_target_every_tick() {
        let mut tick = trigger("EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT 1 TO r1, r2\nEND");
        let world = with_slots(
            scene(
                &[(at(0), 1, "minecraft:diamond", 9)],
                &[("a", at(0)), ("r1", at(1)), ("r2", at(2))],
            ),
            at(0),
            &[(0, "minecraft:diamond", 9)],
        );
        let world = {
            let world = with_slots(world, at(1), &[(0, "", 0)]);
            with_slots(world, at(2), &[(0, "", 0)])
        };
        assert_eq!(super::plan(&mut tick, &world)[0].to, at(1));
        assert_eq!(
            super::plan(&mut tick, &world)[0].to,
            at(1),
            "without the modifier the first target is used every tick"
        );
    }

    #[test]
    fn a_round_robin_input_alternates_between_its_sources() {
        let mut tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT 1 FROM s1, s2 ROUND ROBIN BY BLOCK\n    OUTPUT TO b\nEND",
        );
        let world = with_slots(
            scene(
                &[
                    (at(0), 1, "minecraft:diamond", 5),
                    (at(1), 1, "minecraft:stone", 5),
                ],
                &[("s1", at(0)), ("s2", at(1)), ("b", at(2))],
            ),
            at(2),
            &[(0, "", 0)],
        );
        let first = super::plan(&mut tick, &world);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].from, at(0), "the first execution reads s1");
        let second = super::plan(&mut tick, &world);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].from, at(1), "the second execution rotates to s2");
    }

    #[test]
    fn round_robin_by_label_rotates_the_labels_not_the_blocks() {
        let mut tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM a\n    OUTPUT TO r1, r2 ROUND ROBIN BY LABEL\nEND",
        );
        let world = with_slots(
            scene(
                &[(at(0), 1, "minecraft:diamond", 9)],
                &[("a", at(0)), ("r1", at(1)), ("r1", at(3)), ("r2", at(2))],
            ),
            at(0),
            &[(0, "minecraft:diamond", 9)],
        );
        let world = {
            let world = with_slots(world, at(1), &[(0, "", 0)]);
            let world = with_slots(world, at(2), &[(0, "", 0)]);
            with_slots(world, at(3), &[(0, "", 0)])
        };
        assert_eq!(super::plan(&mut tick, &world)[0].to, at(1));
        assert_eq!(
            super::plan(&mut tick, &world)[0].to,
            at(2),
            "the next label, not the next block of r1"
        );
        assert_eq!(super::plan(&mut tick, &world)[0].to, at(1));
    }

    // ---------------------------------------------------------------------
    // IF/THEN/ELSE: a condition over the world snapshot runs one block or the
    // other (upstream's
    // `ifStatement : IF boolexpr THEN block (ELSE IF boolexpr THEN block)* (ELSE block)? END`)
    // ---------------------------------------------------------------------

    /// The two-branch program most of these tests run: move what `a` has into
    /// `b` when the condition holds, into `c` otherwise.
    fn branching(condition: &str) -> Trigger {
        trigger(&format!(
            "EVERY 20 TICKS DO\n    INPUT FROM a\n    IF {condition} THEN\n        OUTPUT TO b\n    ELSE\n        OUTPUT TO c\n    END\nEND"
        ))
    }

    /// A world with `a` at 0 holding `count` diamonds and empty targets at 1, 2.
    fn branching_scene(count: u64) -> World {
        scene(
            &[
                (at(0), 1, "minecraft:diamond", count),
                (at(1), 1, "", 0),
                (at(2), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(2))],
        )
    }

    /// Which branch the condition takes: the target every move of the run names.
    fn branch_taken(condition: &str, world: &World) -> Pos {
        let moves = plan(&branching(condition), world);
        assert!(!moves.is_empty(), "a branch runs: {condition}");
        let target = moves[0].to;
        assert!(
            moves.iter().all(|step| step.to == target),
            "one branch runs: {condition}"
        );
        target
    }

    #[test]
    fn a_true_condition_runs_the_then_block() {
        assert_eq!(
            branch_taken("a HAS >= 3 diamond", &branching_scene(3)),
            at(1)
        );
    }

    #[test]
    fn a_false_condition_runs_the_else_block() {
        assert_eq!(
            branch_taken("a HAS >= 3 diamond", &branching_scene(2)),
            at(2)
        );
    }

    #[test]
    fn the_default_set_operator_is_overall() {
        // Two `a` chests hold 2 + 2 diamonds: no single chest has 4, the total does.
        let mut world = branching_scene(2);
        world.labels.push(Labelled {
            label: "a".to_owned(),
            pos: at(3),
        });
        world.reachable.push(at(3));
        world.slots.push(Slot {
            pos: at(3),
            side: 1,
            index: 0,
            kind: ResourceKind::Item,
            resource: "minecraft:diamond".to_owned(),
            count: 2,
            can_take: true,
        });
        assert_eq!(
            branch_taken("a HAS >= 4 diamond", &world),
            at(1),
            "the total, not one block"
        );
        assert_eq!(
            branch_taken("EVERY a HAS >= 4 diamond", &world),
            at(2),
            "no block holds four"
        );
        assert_eq!(
            branch_taken("EVERY a HAS >= 2 diamond", &world),
            at(1),
            "every block holds two"
        );
    }

    #[test]
    fn some_one_and_lone_count_the_satisfied_positions() {
        // Three `a` chests hold 2, 2 and 9 diamonds: `= 2` is satisfied twice,
        // `= 9` once, `= 7` never.
        let mut world = branching_scene(2);
        for (x, count) in [(3, 2), (5, 9)] {
            world.labels.push(Labelled {
                label: "a".to_owned(),
                pos: at(x),
            });
            world.reachable.push(at(x));
            world.slots.push(Slot {
                pos: at(x),
                side: 1,
                index: 0,
                kind: ResourceKind::Item,
                resource: "minecraft:diamond".to_owned(),
                count,
                can_take: true,
            });
        }
        assert_eq!(branch_taken("SOME a HAS = 2 diamond", &world), at(1));
        assert_eq!(
            branch_taken("ONE a HAS = 2 diamond", &world),
            at(2),
            "two blocks satisfy it"
        );
        assert_eq!(branch_taken("LONE a HAS = 2 diamond", &world), at(2));
        assert_eq!(branch_taken("ONE a HAS = 9 diamond", &world), at(1));
        assert_eq!(branch_taken("LONE a HAS = 9 diamond", &world), at(1));
        assert_eq!(
            branch_taken("ONE a HAS = 7 diamond", &world),
            at(2),
            "none satisfies one"
        );
        assert_eq!(
            branch_taken("LONE a HAS = 7 diamond", &world),
            at(1),
            "none is at most one"
        );
    }

    #[test]
    fn a_condition_reads_resources_and_slot_ranges() {
        // b holds stone in slot 0 and diamonds in slot 1.
        let world = with_slots(
            scene(
                &[
                    (at(0), 1, "minecraft:gold_ingot", 3),
                    (at(1), 1, "", 0),
                    (at(2), 1, "", 0),
                    (at(3), 1, "", 0),
                ],
                &[("s", at(0)), ("b", at(1)), ("t", at(2)), ("u", at(3))],
            ),
            at(1),
            &[(0, "minecraft:stone", 5), (1, "minecraft:diamond", 4)],
        );
        let diamond = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM s\n    IF b HAS >= 3 diamond THEN\n        OUTPUT TO t\n    ELSE\n        OUTPUT TO u\n    END\nEND",
        );
        assert_eq!(plan(&diamond, &world)[0].to, at(2), "the diamond count");
        let stone_in_one = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM s\n    IF b SLOTS 1 HAS >= 3 stone THEN\n        OUTPUT TO t\n    ELSE\n        OUTPUT TO u\n    END\nEND",
        );
        assert_eq!(
            plan(&stone_in_one, &world)[0].to,
            at(3),
            "SLOTS 1 holds no stone"
        );
    }

    #[test]
    fn not_and_or_and_parentheses_read_as_boolean_logic() {
        let world = branching_scene(3);
        assert_eq!(
            branch_taken(
                "NOT a HAS > 3 diamond AND (a HAS >= 3 diamond OR FALSE)",
                &world
            ),
            at(1)
        );
        assert_eq!(
            branch_taken(
                "NOT a HAS > 3 diamond AND (a HAS >= 4 diamond OR FALSE)",
                &world
            ),
            at(2)
        );
        assert_eq!(branch_taken("TRUE OR FALSE", &world), at(1));
    }

    #[test]
    fn a_has_condition_reads_a_resource_disjunction() {
        // 2 stone + 2 dirt in one chest: `stone OR dirt` counts 4, `stone` alone 2.
        let mut world = branching_scene(0);
        world = with_slots(
            world,
            at(0),
            &[(0, "minecraft:stone", 2), (1, "minecraft:dirt", 2)],
        );
        assert_eq!(
            branch_taken("a HAS >= 4 stone OR dirt", &world),
            at(1),
            "the disjunction counts both named ids"
        );
        assert_eq!(
            branch_taken("a HAS >= 4 stone", &world),
            at(2),
            "one id counts only its own resource"
        );
    }

    #[test]
    fn a_resource_disjunction_reads_every_named_id() {
        let parsed = program(
            "EVERY 20 TICKS DO\n    IF a HAS >= 1 stone OR dirt OR sand THEN\n        FORGET\n    END\nEND",
        );
        let Statement::If(statement) = &parsed.triggers[0].statements[0] else {
            panic!("expected an if");
        };
        let BoolExpr::Has(has) = &statement.condition else {
            panic!("expected a has");
        };
        assert_eq!(has.filter.ids.len(), 3);
    }

    #[test]
    fn a_resource_disjunction_ends_before_a_new_has_operand() {
        // `b HAS …` after the OR is a boolean operand, not a resource id: the
        // grammar resolves the ambiguity by what can complete a parse.
        let parsed = program(
            "EVERY 20 TICKS DO\n    IF a HAS >= 1 stone OR b HAS >= 1 diamond THEN\n        FORGET\n    END\nEND",
        );
        let Statement::If(statement) = &parsed.triggers[0].statements[0] else {
            panic!("expected an if");
        };
        assert!(
            matches!(statement.condition, BoolExpr::Or(_, _)),
            "{:?}",
            statement.condition
        );
        let world = branching_scene(3);
        assert_eq!(
            branch_taken("(a HAS >= 3 diamond) OR (a HAS >= 9 diamond)", &world),
            at(1)
        );
    }

    #[test]
    fn an_else_if_chain_takes_the_first_true_branch() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM a\n    IF a HAS >= 5 diamond THEN\n        OUTPUT TO b\n    ELSE IF a HAS >= 3 diamond THEN\n        OUTPUT TO c\n    ELSE\n        OUTPUT TO d\n    END\nEND",
        );
        let world = scene(
            &[
                (at(0), 1, "minecraft:diamond", 3),
                (at(1), 1, "", 0),
                (at(2), 1, "", 0),
                (at(3), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(2)), ("d", at(3))],
        );
        assert_eq!(plan(&tick, &world)[0].to, at(2), "the second branch");
    }

    #[test]
    fn a_nested_if_runs_inside_its_parent_block() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    INPUT FROM a\n    IF TRUE THEN\n        IF a HAS > 0 stone THEN\n            OUTPUT TO b\n        ELSE\n            OUTPUT TO c\n        END\n    ELSE\n        OUTPUT TO d\n    END\nEND",
        );
        let world = scene(
            &[
                (at(0), 1, "minecraft:diamond", 3),
                (at(1), 1, "", 0),
                (at(2), 1, "", 0),
                (at(3), 1, "", 0),
            ],
            &[("a", at(0)), ("b", at(1)), ("c", at(2)), ("d", at(3))],
        );
        assert_eq!(
            plan(&tick, &world)[0].to,
            at(2),
            "the inner else, not the outer"
        );
    }

    #[test]
    fn what_a_block_gathers_is_still_pending_after_it() {
        let tick = trigger(
            "EVERY 20 TICKS DO\n    IF TRUE THEN\n        INPUT FROM a\n    END\n    OUTPUT TO b\nEND",
        );
        let world = scene(
            &[(at(0), 1, "minecraft:diamond", 3), (at(1), 1, "", 0)],
            &[("a", at(0)), ("b", at(1))],
        );
        assert_eq!(plan(&tick, &world)[0].max, 3);
    }

    // ---------------------------------------------------------------------
    // REDSTONE: the pulse trigger and the signal condition (upstream's
    // `PulseTrigger`, `RedstoneTrigger` and `BoolRedstone`)
    // ---------------------------------------------------------------------

    #[test]
    fn a_redstone_pulse_trigger_parses() {
        let parsed = trigger("EVERY REDSTONE PULSE DO\n    FORGET\nEND");
        assert_eq!(
            parsed.statements,
            vec![Statement::Forget { labels: Vec::new() }]
        );
    }

    #[test]
    fn a_redstone_pulse_trigger_needs_the_pulse_word() {
        let error = Program::parse("EVERY REDSTONE DO\n    FORGET\nEND")
            .expect_err("REDSTONE without PULSE is an error");
        assert!(error.message.contains("PULSE"), "{}", error.message);
    }

    #[test]
    fn a_redstone_condition_parses_inside_an_if() {
        let parsed =
            trigger("EVERY 20 TICKS DO\n    IF REDSTONE > 0 THEN\n        FORGET\n    END\nEND");
        assert_eq!(parsed.statements.len(), 1);
    }

    #[test]
    fn a_redstone_condition_is_a_comparison_on_the_signal() {
        // No power reaches the manager in `branching_scene`, so only `>= 0` holds.
        assert_eq!(branch_taken("REDSTONE > 0", &branching_scene(3)), at(2));
        assert_eq!(branch_taken("REDSTONE >= 0", &branching_scene(3)), at(1));
    }

    #[test]
    fn a_bare_redstone_condition_defaults_to_greater_or_equal_zero() {
        // `ASTBuilder.visitBooleanRedstone`: GREATER_OR_EQUAL and 0 when omitted.
        assert_eq!(branch_taken("REDSTONE", &branching_scene(3)), at(1));
    }

    #[test]
    fn a_redstone_condition_reads_the_measured_level() {
        let mut world = branching_scene(3);
        world.redstone = 15;
        assert_eq!(branch_taken("REDSTONE > 0", &world), at(1));
        assert_eq!(branch_taken("REDSTONE = 15", &world), at(1));
        assert_eq!(branch_taken("REDSTONE > 15", &world), at(2));
        world.redstone = 7;
        assert_eq!(branch_taken("REDSTONE >= 8", &world), at(2));
        assert_eq!(branch_taken("NOT REDSTONE >= 8", &world), at(1));
    }

    #[test]
    fn a_redstone_comparison_is_at_most_an_integer() {
        let error = Program::parse(
            "EVERY 20 TICKS DO\n    IF REDSTONE > 99999999999 THEN\n        FORGET\n    END\nEND",
        )
        .expect_err("a redstone strength past i32 is refused");
        assert!(
            error.message.contains("redstone signal"),
            "{}",
            error.message
        );
    }

    #[test]
    fn redstone_is_still_a_label_name() {
        // The grammar's `identifier` includes REDSTONE, so `redstone HAS …` is a
        // label access, not the signal condition.
        let mut world = branching_scene(3);
        world.labels.push(Labelled {
            label: "redstone".to_owned(),
            pos: at(0),
        });
        assert_eq!(branch_taken("redstone HAS >= 3 diamond", &world), at(1));
    }

    #[test]
    fn an_if_without_its_end_is_an_error() {
        let error =
            Program::parse("EVERY 20 TICKS DO\n    IF a HAS > 0 stone THEN\n        FORGET\n")
                .expect_err("an if without END is an error");
        assert!(error.message.contains("END"), "{}", error.message);
    }

    /// The review finding: the cable walk read its membership list linearly and had no visit
    /// budget, so a configured manager's growing network turned one tick into quadratic work.
    #[test]
    fn the_cable_walk_is_a_set_walk_with_a_budget() {
        // A line of 1,000 cables east of the start.
        let is_member = |pos: Pos| (0..=1_000).contains(&pos[0]) && pos[1] == 0 && pos[2] == 0;
        let whole = walk_members(at(0), 2_000, is_member);
        assert_eq!(whole.len(), 1_001, "a small network is walked whole");
        assert_eq!(whole.first(), Some(&at(0)));
        assert!(whole.contains(&at(1_000)));

        let bounded = walk_members(at(0), 10, is_member);
        assert_eq!(bounded.len(), 10, "the budget caps the visited members");
        assert!(!bounded.contains(&at(1_000)), "the far end is not reached");
        assert!(walk_members(at(0), 0, is_member).is_empty(), "no visits");
        // Six-way adjacency, not just east/west.
        let plus = walk_members(at(0), 10, |pos| pos == at(0) || pos == [0, 1, 0]);
        assert_eq!(plus, vec![at(0), [0, 1, 0]]);
    }

    /// The cable family: every variant the jar ships is one network member, so a variant
    /// placed beside a chest carries a manager's moves exactly as the plain cable does.
    #[test]
    fn every_cable_variant_is_a_network_member() {
        assert_eq!(
            CABLE_BLOCKS,
            [
                "sfm:cable",
                "sfm:fancy_cable",
                "sfm:tough_cable",
                "sfm:tough_fancy_cable",
                "sfm:tunnelled_cable",
                "sfm:tunnelled_fancy_cable",
            ]
        );
        for id in CABLE_BLOCKS {
            assert!(is_cable_block(id), "{id} is a cable");
        }
        // The manager is a member by its own key, and an ordinary block is no cable.
        assert!(!is_cable_block("sfm:manager"));
        assert!(!is_cable_block("sfm:water_tank"));
        assert!(!is_cable_block("minecraft:chest"));
    }

    /// A tunnelled block answers a side from the block on the opposite side (upstream's
    /// capability proxy): the pairing, in [`FACE_OFFSETS`] order.
    #[test]
    fn a_tunnel_face_answers_from_the_opposite_one() {
        assert_eq!(
            [0u8, 1, 2, 3, 4, 5].map(opposite_face),
            [1, 0, 3, 2, 5, 4],
            "down<->up, north<->south, west<->east"
        );
        for side in 0..6u8 {
            assert_eq!(opposite_face(opposite_face(side)), side, "an involution");
        }
    }

    /// The facade family: every cable has its facade, a facade wraps its cable, and a
    /// facade is a network member exactly as the cable it wraps is (upstream's facade
    /// blocks extend their cable and implement `ICableBlock`).
    #[test]
    fn every_cable_facade_wraps_its_cable_and_joins_the_network() {
        let pairs = [
            ("sfm:cable", "sfm:cable_facade"),
            ("sfm:fancy_cable", "sfm:fancy_cable_facade"),
            ("sfm:tough_cable", "sfm:tough_cable_facade"),
            ("sfm:tough_fancy_cable", "sfm:tough_fancy_cable_facade"),
            ("sfm:tunnelled_cable", "sfm:tunnelled_cable_facade"),
            (
                "sfm:tunnelled_fancy_cable",
                "sfm:tunnelled_fancy_cable_facade",
            ),
        ];
        for (cable, facade) in pairs {
            assert_eq!(
                facade_for_cable(cable),
                Some(facade),
                "{cable} has a facade"
            );
            assert_eq!(
                cable_for_facade(facade),
                Some(cable),
                "{facade} wraps {cable}"
            );
            assert_eq!(facade_block_of(cable), Some(facade));
            assert_eq!(
                facade_block_of(facade),
                Some(facade),
                "its own facade block"
            );
            assert!(is_facade_block(facade), "{facade} is a facade");
            assert!(is_facadable_block(facade), "{facade} can be painted again");
            assert!(is_cable_block(facade), "a facade is a cable upstream");
        }
        assert_eq!(facade_for_cable("minecraft:stone"), None);
        assert_eq!(cable_for_facade("sfm:cable"), None);
        assert_eq!(facade_block_of("sfm:manager"), None);
        assert!(!is_facade_block("sfm:manager"));
        assert!(
            !is_facadable_block("sfm:manager"),
            "the manager carries no facade"
        );
    }

    /// The four spreads and the modifier keys that choose them (upstream's
    /// `FacadeSpreadLogic.fromParts`): ctrl is contiguous, alt is matching, both is the
    /// whole network, neither is the clicked block alone.
    #[test]
    fn a_facade_spread_reads_the_modifier_keys() {
        assert_eq!(FacadeSpread::from_parts(false, false), FacadeSpread::Single);
        assert_eq!(
            FacadeSpread::from_parts(true, false),
            FacadeSpread::ContiguousSamePaint
        );
        assert_eq!(
            FacadeSpread::from_parts(false, true),
            FacadeSpread::GlobalSamePaint
        );
        assert_eq!(FacadeSpread::from_parts(true, true), FacadeSpread::Network);
        for spread in FacadeSpread::ALL {
            assert_eq!(FacadeSpread::parse(spread.name()), Some(spread));
        }
        assert_eq!(FacadeSpread::parse("everything"), None);
    }

    /// The facade's saved fields round-trip, and data naming a face or a mode the game
    /// does not know is dropped instead of crashing (upstream's `FacadeData.load`).
    #[test]
    fn a_facade_round_trips_through_its_saved_fields() {
        let facade = FacadeData {
            state: "minecraft:oak_stairs[facing=east,half=bottom]".to_owned(),
            direction: 5,
            texture_mode: FacadeTextureMode::Stretch,
        };
        let (state, direction, texture) = facade.saved();
        assert_eq!(
            (state, direction, texture),
            (
                "minecraft:oak_stairs[facing=east,half=bottom]",
                "east",
                "STRETCH"
            )
        );
        assert_eq!(
            FacadeData::from_saved(state, direction, texture),
            Some(facade.clone())
        );
        // What a fresh paint writes.
        assert_eq!(
            FacadeData::from_saved("minecraft:stone", "north", "FILL"),
            Some(FacadeData {
                state: "minecraft:stone".to_owned(),
                direction: 2,
                texture_mode: FacadeTextureMode::Fill,
            })
        );
        // A face or a mode the game does not know drops the facade.
        assert_eq!(
            FacadeData::from_saved("minecraft:stone", "sideways", "FILL"),
            None
        );
        assert_eq!(
            FacadeData::from_saved("minecraft:stone", "north", "TILT"),
            None
        );
    }

    /// A facade world for the tests: block ids and facade data by position.
    #[derive(Default)]
    struct FacadeMap {
        blocks: std::collections::BTreeMap<Pos, &'static str>,
        facades: std::collections::BTreeMap<Pos, FacadeData>,
    }

    impl FacadeMap {
        fn with_blocks(blocks: &[(Pos, &'static str)]) -> Self {
            Self {
                blocks: blocks.iter().copied().collect(),
                facades: Default::default(),
            }
        }

        fn painted(mut self, pos: Pos, state: &str) -> Self {
            self.facades.insert(
                pos,
                FacadeData {
                    state: state.to_owned(),
                    direction: 2,
                    texture_mode: FacadeTextureMode::Fill,
                },
            );
            self
        }
    }

    impl FacadeWorld for FacadeMap {
        fn block(&self, pos: Pos) -> Option<String> {
            self.blocks.get(&pos).map(|id| (*id).to_owned())
        }

        fn facade(&self, pos: Pos) -> Option<FacadeData> {
            self.facades.get(&pos).cloned()
        }
    }

    /// One click's plan (upstream's `FacadePlanner`): a paint applies its appearance,
    /// the same cable shape clears, another cable shape changes the world block, air
    /// clears, and a block that is no cable gets no plan.
    #[test]
    fn a_facade_plan_applies_clears_and_changes_the_world_block() {
        let world = FacadeMap::with_blocks(&[
            (at(0), "sfm:cable"),
            (at(1), "sfm:fancy_cable"),
            (at(2), "sfm:manager"),
        ]);
        assert_eq!(
            facade_plan(
                at(0),
                "minecraft:stone",
                "minecraft:stone",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &world
            ),
            Some(FacadePlan::Apply {
                facade: FacadeData {
                    state: "minecraft:stone".to_owned(),
                    direction: 3,
                    texture_mode: FacadeTextureMode::Fill,
                },
                transparency: FacadeTransparency::Opaque,
                positions: vec![at(0)],
            })
        );
        // The same cable shape on a cable clears the facade.
        assert_eq!(
            facade_plan(
                at(0),
                "sfm:cable",
                "sfm:cable",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &world
            ),
            Some(FacadePlan::Clear {
                positions: vec![at(0)]
            })
        );
        // Air clears too (the network tool with an empty main hand).
        assert_eq!(
            facade_plan(
                at(0),
                "minecraft:air",
                "minecraft:air",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &world
            ),
            Some(FacadePlan::Clear {
                positions: vec![at(0)]
            })
        );
        // A different cable shape changes the world block under the facade.
        assert_eq!(
            facade_plan(
                at(0),
                "sfm:fancy_cable",
                "sfm:fancy_cable",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &world
            ),
            Some(FacadePlan::ChangeWorldBlock {
                facade_block: "sfm:fancy_cable_facade",
                positions: vec![at(0)],
            })
        );
        // A manager is not facadable, and an unloaded position has no plan.
        assert_eq!(
            facade_plan(
                at(2),
                "minecraft:stone",
                "minecraft:stone",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &world
            ),
            None
        );
        assert_eq!(
            facade_plan(
                at(9),
                "minecraft:stone",
                "minecraft:stone",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &world
            ),
            None
        );
        // A painted cable painted with its own cable shape clears, and painted with
        // another block replaces the appearance.
        let painted = FacadeMap::with_blocks(&[(at(0), "sfm:cable_facade")])
            .painted(at(0), "minecraft:stone");
        assert_eq!(
            facade_plan(
                at(0),
                "sfm:cable",
                "sfm:cable",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Opaque,
                &painted
            ),
            Some(FacadePlan::Clear {
                positions: vec![at(0)]
            })
        );
        assert_eq!(
            facade_plan(
                at(0),
                "minecraft:dirt",
                "minecraft:dirt",
                3,
                FacadeSpread::Single,
                FacadeTransparency::Translucent,
                &painted
            ),
            Some(FacadePlan::Apply {
                facade: FacadeData {
                    state: "minecraft:dirt".to_owned(),
                    direction: 3,
                    texture_mode: FacadeTextureMode::Fill,
                },
                transparency: FacadeTransparency::Translucent,
                positions: vec![at(0)],
            })
        );
    }

    /// A click's face is the direction the facade saves: `BlockHit::face` is the
    /// clicked direction as its offset vector, in `FACE_OFFSETS`/`Direction::ALL`
    /// order, and the saved face name is the same one `/sfm facade show` prints.
    #[test]
    fn a_click_face_reads_as_its_direction() {
        for (index, offset) in FACE_OFFSETS.into_iter().enumerate() {
            let face = face_of_offset(offset).expect("every direction is a face");
            assert_eq!(usize::from(face), index, "{offset:?} is face {index}");
            assert_eq!(face_name(face), Some(FACE_NAMES[index]));
        }
        assert_eq!(face_of_offset([0, 0, 0]), None, "no direction is no face");
        assert_eq!(face_of_offset([1, 1, 0]), None, "a diagonal is no face");
    }

    /// The network tool paints with the other hand's stack, whichever hand holds
    /// it; with no tool in either hand the click is not the tool's, and with one
    /// in both the held one is used, so the off hand paints.
    #[test]
    fn the_network_tool_paints_from_the_other_hand() {
        assert_eq!(
            network_tool_paint_hand(true, false),
            Some(FacadeHand::Off),
            "a held tool paints from the off hand"
        );
        assert_eq!(
            network_tool_paint_hand(false, true),
            Some(FacadeHand::Main),
            "an off-hand tool paints from the main hand"
        );
        assert_eq!(
            network_tool_paint_hand(true, true),
            Some(FacadeHand::Off),
            "the held tool wins"
        );
        assert_eq!(network_tool_paint_hand(false, false), None);
    }

    /// The spread: `SINGLE` is the clicked block, `NETWORK` every member (the manager is
    /// not facadable and is dropped), and the two same-paint spreads keep only matching
    /// blocks - globally, or the contiguous run from the click.
    #[test]
    fn a_facade_network_spread_paints_the_matching_cables() {
        let world = FacadeMap::with_blocks(&[
            (at(0), "sfm:cable"),
            (at(1), "sfm:cable"),
            (at(2), "sfm:cable"),
            (at(3), "sfm:manager"),
        ])
        .painted(at(1), "minecraft:stone");
        let positions = |spread| {
            facade_plan(
                at(0),
                "minecraft:dirt",
                "minecraft:dirt",
                2,
                spread,
                FacadeTransparency::Opaque,
                &world,
            )
            .expect("a plan")
            .positions()
            .to_vec()
        };
        assert_eq!(positions(FacadeSpread::Single), vec![at(0)]);
        assert_eq!(
            positions(FacadeSpread::Network),
            vec![at(0), at(1), at(2)],
            "the manager is dropped"
        );
        assert_eq!(
            positions(FacadeSpread::GlobalSamePaint),
            vec![at(0), at(2)],
            "cable 1 carries another paint"
        );
        assert_eq!(
            positions(FacadeSpread::ContiguousSamePaint),
            vec![at(0)],
            "cable 1 breaks the run"
        );
        // Without the facade the run is all three.
        let plain = FacadeMap::with_blocks(&[
            (at(0), "sfm:cable"),
            (at(1), "sfm:cable"),
            (at(2), "sfm:cable"),
        ]);
        assert_eq!(
            facade_plan(
                at(0),
                "minecraft:dirt",
                "minecraft:dirt",
                2,
                FacadeSpread::ContiguousSamePaint,
                FacadeTransparency::Opaque,
                &plain,
            )
            .expect("a plan")
            .positions()
            .to_vec(),
            vec![at(0), at(1), at(2)]
        );
    }

    /// The review finding: an extraction the target only partly took committed the loss when
    /// the source could not take the remainder back.
    #[test]
    fn a_move_settles_to_what_the_target_took_and_rolls_back_a_lost_remainder() {
        assert_eq!(settle(10, 10, 0), Ok(10), "everything accepted");
        assert_eq!(settle(10, 4, 6), Ok(4), "the remainder went back");
        assert_eq!(settle(10, 0, 10), Ok(0), "nothing accepted, all back");
        assert_eq!(
            settle(10, 4, 0),
            Err(RemainderLost),
            "the remainder is lost"
        );
        assert_eq!(
            settle(10, 4, 5),
            Err(RemainderLost),
            "a partial return is a loss"
        );
    }

    /// The review finding: `/sfm show` and `/sfm labels` disclosed counters and label names at
    /// arbitrary coordinates. A source needs reach or an operator's permission; the console
    /// may read anywhere, and an unreadable distance is refused.
    #[test]
    fn a_manager_diagnostic_needs_reach_or_permission() {
        assert!(!diagnostics_permitted(
            Some(0),
            Some(DIAGNOSTIC_REACH + 1.0)
        ));
        assert!(diagnostics_permitted(Some(0), Some(DIAGNOSTIC_REACH)));
        assert!(diagnostics_permitted(Some(0), Some(2.0)), "at the manager");
        assert!(diagnostics_permitted(
            Some(DIAGNOSTIC_PERMISSION),
            Some(500.0)
        ));
        assert!(diagnostics_permitted(None, Some(500.0)), "the console");
        assert!(diagnostics_permitted(None, None), "the console");
        assert!(!diagnostics_permitted(Some(0), None), "unreadable");
        assert!(
            !diagnostics_permitted(Some(1), Some(f64::NAN)),
            "not a distance"
        );
    }

    // -----------------------------------------------------------------
    // The label table (support's saved compound and the disk payload)
    // -----------------------------------------------------------------

    #[test]
    fn a_label_toggles_on_and_off_a_position() {
        let mut table = LabelTable::default();
        assert!(table.is_empty());
        assert!(
            table.toggle("a", at(4)),
            "the first toggle puts the label on"
        );
        assert!(!table.toggle("a", at(4)), "the second toggle takes it off");
        assert!(table.is_empty(), "an emptied label leaves the table empty");
    }

    #[test]
    fn adding_the_same_position_twice_is_one_entry_and_removing_it_empties_the_label() {
        let mut table = LabelTable::default();
        assert!(table.add("a", at(4)));
        assert!(!table.add("a", at(4)), "the same pair is already there");
        assert_eq!(table.count(), 1);
        assert!(table.add("a", at(6)));
        assert_eq!(table.count(), 2);
        assert!(table.remove("a", at(4)));
        assert!(!table.remove("a", at(4)));
        assert!(table.remove("a", at(6)));
        assert!(
            table.positions("a").is_none(),
            "a label with nothing left has no entry"
        );
    }

    #[test]
    fn merging_a_gun_table_keeps_one_entry_per_block() {
        let mut gun = LabelTable::default();
        gun.add("a", at(4));
        gun.add("a", at(6));
        gun.add("b", at(4));
        let mut manager = LabelTable::default();
        manager.add("a", at(4));
        assert_eq!(manager.merge(&gun), 2, "only the two new pairs count");
        assert_eq!(manager.count(), 3);
        assert_eq!(manager.merge(&gun), 0, "a second push adds nothing");
    }

    #[test]
    fn a_table_reads_back_sorted_by_label_then_position() {
        let mut table = LabelTable::default();
        table.add("b", at(6));
        table.add("a", at(6));
        table.add("a", at(4));
        let flat = table.to_labelled();
        assert_eq!(
            flat,
            vec![
                Labelled {
                    label: "a".to_owned(),
                    pos: at(4)
                },
                Labelled {
                    label: "a".to_owned(),
                    pos: at(6)
                },
                Labelled {
                    label: "b".to_owned(),
                    pos: at(6)
                },
            ]
        );
        let labels: Vec<&str> = table.labels().map(|(label, _)| label).collect();
        assert_eq!(labels, vec!["a", "b"]);
    }

    // -----------------------------------------------------------------
    // The label gun's modes (upstream's LabelGunPlanner actions)
    // -----------------------------------------------------------------

    #[test]
    fn a_gun_mode_round_trips_through_its_name() {
        for mode in GunMode::ALL {
            assert_eq!(GunMode::parse(mode.name()), Some(mode), "{mode:?}");
        }
        assert_eq!(GunMode::parse(" Toggle "), Some(GunMode::Toggle));
        assert_eq!(GunMode::parse("PULL"), Some(GunMode::Pull));
        assert_eq!(GunMode::parse("nonsense"), None);
        assert_eq!(GunMode::default(), GunMode::Toggle);
    }

    #[test]
    fn a_contiguous_run_is_one_block_touching_the_cables() {
        // Four chests in a row; only the first two stand beside a cable.
        let chests = [at(4), at(5), at(6), at(10)];
        let is_chest = |pos: Pos| chests.contains(&pos);
        let cable_beside = |pos: Pos| pos == at(4) || pos == at(5);
        let run = contiguous_targets(at(5), 100, is_chest, cable_beside);
        assert_eq!(
            run,
            vec![at(4), at(5)],
            "the flood stops where the cable does"
        );
        // Diagonals count (26-neighbour) when the block touches a cable.
        let diagonal = |pos: Pos| pos == [0, 0, 0] || pos == [1, 1, 1];
        assert_eq!(
            contiguous_targets([0, 0, 0], 100, diagonal, |_| true),
            vec![[0, 0, 0], [1, 1, 1]]
        );
        // The clicked block is always in, even when it touches no cable (upstream
        // accepts the start before it filters the expansion).
        assert_eq!(
            contiguous_targets(at(0), 100, |_| true, |_| false),
            vec![at(0)]
        );
        // The budget caps the positions read.
        assert_eq!(contiguous_targets(at(0), 2, |_| true, |_| true).len(), 2);
        assert!(contiguous_targets(at(0), 0, |_| true, |_| true).is_empty());
    }

    #[test]
    fn a_toggle_over_a_run_puts_the_label_on_all_or_takes_it_off_all() {
        let mut table = LabelTable::default();
        assert_eq!(table.toggle_targets("", &[at(4)]), None, "no active label");
        assert_eq!(table.toggle_targets("q", &[]), None, "no target");
        assert_eq!(
            table.toggle_targets("q", &[at(4), at(5)]),
            Some(true),
            "any missing puts it on every target"
        );
        assert_eq!(table.count(), 2);
        // One target lacks it: still "put on all", not a per-block flip.
        table.remove("q", at(5));
        assert_eq!(table.toggle_targets("q", &[at(4), at(5)]), Some(true));
        assert_eq!(table.count(), 2);
        // Every target has it: the gesture takes it off all.
        assert_eq!(table.toggle_targets("q", &[at(4), at(5)]), Some(false));
        assert_eq!(table.count(), 0);
    }

    #[test]
    fn a_clear_takes_the_active_label_off_every_target() {
        let mut table = LabelTable::default();
        table.add("q", at(4));
        table.add("q", at(5));
        table.add("r", at(4));
        assert_eq!(table.clear_targets("q", &[at(4), at(5), at(6)]), 2);
        assert_eq!(table.count(), 1, "the other label stays");
        assert_eq!(table.clear_targets("q", &[at(4)]), 0, "already gone");
    }

    #[test]
    fn a_pick_adopts_the_label_after_the_active_one_wrapping() {
        let mut table = LabelTable::default();
        table.add("b", at(4));
        table.add("a", at(5));
        table.add("c", at(6));
        // Labels at the targets, sorted: a, b. After a is b; after b wraps to a.
        assert_eq!(table.pick_next("a", &[at(4), at(5)]), Some("b".to_owned()));
        assert_eq!(table.pick_next("b", &[at(4), at(5)]), Some("a".to_owned()));
        // Not among them: the first.
        assert_eq!(table.pick_next("z", &[at(4)]), Some("b".to_owned()));
        // No labels at the targets: nothing to pick.
        assert_eq!(table.pick_next("a", &[at(9)]), None);
    }

    // ---------------------------------------------------------------------
    // RELATIVE SIDES: LEFT/RIGHT/FRONT/BACK through the target block's facing
    // (upstream's `Side.resolve` reads HORIZONTAL_FACING, else FACING)
    // ---------------------------------------------------------------------

    /// A world where `pos` carries a `facing` state property.
    fn with_facing(mut world: World, pos: Pos, facing: u8) -> World {
        world.facing.push((pos, facing));
        world
    }

    #[test]
    fn a_relative_side_resolves_through_the_blocks_facing() {
        // A north-facing block (index 2): FRONT is north, BACK south,
        // LEFT east (clockwise) and RIGHT west (counter-clockwise).
        assert_eq!(Side::Front.index(Some(2)), Some(2));
        assert_eq!(Side::Back.index(Some(2)), Some(3));
        assert_eq!(Side::Left.index(Some(2)), Some(5));
        assert_eq!(Side::Right.index(Some(2)), Some(4));
    }

    #[test]
    fn a_vertical_facing_has_no_left_or_right() {
        // Up (index 1): FRONT is up, BACK down; a vertical facing cannot be
        // rotated into a horizontal one (upstream's caught exception).
        assert_eq!(Side::Front.index(Some(1)), Some(1));
        assert_eq!(Side::Back.index(Some(1)), Some(0));
        assert_eq!(Side::Left.index(Some(1)), None);
        assert_eq!(Side::Right.index(Some(1)), None);
    }

    #[test]
    fn a_relative_side_gathers_the_side_it_resolves_to() {
        // A furnace-like block: input on top (1), fuel on the north side (2).
        let world = with_facing(
            scene(
                &[
                    (at(0), 1, "minecraft:dirt", 1),
                    (at(0), 2, "minecraft:coal", 5),
                    (at(1), 1, "", 0),
                ],
                &[("f", at(0)), ("t", at(1))],
            ),
            at(0),
            2,
        );
        let front = plan(
            &trigger("EVERY 20 TICKS DO\n    INPUT FROM f FRONT SIDE\n    OUTPUT TO t\nEND"),
            &world,
        );
        assert_eq!(front.len(), 1, "{front:?}");
        assert_eq!(front[0].resource, "minecraft:coal");
        assert_eq!(front[0].from_side, 2);
        // The differential: TOP is the input side, not the fuel side.
        let top = plan(
            &trigger("EVERY 20 TICKS DO\n    INPUT FROM f TOP SIDE\n    OUTPUT TO t\nEND"),
            &world,
        );
        assert_eq!(top.len(), 1, "{top:?}");
        assert_eq!(top[0].resource, "minecraft:dirt");
        assert_eq!(top[0].from_side, 1);
    }

    #[test]
    fn an_absolute_side_ignores_the_facing() {
        assert_eq!(Side::North.index(Some(5)), Some(2));
        assert_eq!(Side::Down.index(None), Some(0));
    }

    #[test]
    fn a_relative_side_without_a_facing_resolves_to_nothing() {
        assert_eq!(Side::Front.index(None), None);
        assert_eq!(Side::Back.index(None), None);
        assert_eq!(Side::Left.index(None), None);
        assert_eq!(Side::Right.index(None), None);
    }

    // ---------------------------------------------------------------------
    // The water tank
    // ---------------------------------------------------------------------

    #[test]
    fn a_water_tank_network_doubles_its_capacity_per_active_member() {
        // Upstream's `updateTankCapacity`: 2^(n-1) * 1000 mB, 0 for an inactive network.
        assert_eq!(water_tank_capacity(0), 0);
        assert_eq!(water_tank_capacity(1), 1_000);
        assert_eq!(water_tank_capacity(2), 2_000);
        assert_eq!(water_tank_capacity(3), 4_000);
        assert_eq!(water_tank_capacity(5), 16_000);
        // 2^21 * 1000 still fits an i32; the next doubling does not.
        assert_eq!(water_tank_capacity(22), 2_097_152_000);
        assert_eq!(water_tank_capacity(23), i32::MAX as u32);
        // Java's int multiply wraps to 0 from 30 members on; the port saturates.
        assert_eq!(water_tank_capacity(30), i32::MAX as u32);
        assert_eq!(water_tank_capacity(u32::MAX), i32::MAX as u32);
    }

    #[test]
    fn a_water_tank_is_active_from_two_water_sources() {
        // Upstream's `hasWaterNeighbours` counts source fluids and stops at two.
        assert!(!water_tank_active(0));
        assert!(!water_tank_active(1));
        assert!(water_tank_active(2));
        assert!(water_tank_active(6));
    }

    // ---------------------------------------------------------------------
    // The buffer
    // ---------------------------------------------------------------------

    #[test]
    fn an_empty_buffer_offers_every_resource_kind() {
        let contents = BufferContents::default();
        assert!(contents.is_empty());
        assert_eq!(contents.kind(), None);
        assert!(contents.offers(ResourceKind::Item));
        assert!(contents.offers(ResourceKind::Fluid));
        assert_eq!(contents.state_word(), "unknown");
    }

    #[test]
    fn a_buffer_holding_one_kind_refuses_the_other() {
        // Upstream's `getCapability`: a handler is answered only when it is the
        // non-empty one, or when every handler is empty.
        let mut contents = BufferContents::default();
        assert_eq!(
            contents.insert(ResourceKind::Item, "minecraft:diamond", 5),
            5
        );
        assert!(!contents.offers(ResourceKind::Fluid));
        assert_eq!(
            contents.insert(ResourceKind::Fluid, "minecraft:water", 1000),
            0
        );
        assert_eq!(contents.fluid, None);
    }

    #[test]
    fn an_item_insert_is_capped_at_one_stack() {
        let mut contents = BufferContents::default();
        assert_eq!(
            contents.insert(ResourceKind::Item, "minecraft:diamond", 70),
            64
        );
        assert_eq!(contents.item, Some(("minecraft:diamond".to_owned(), 64)));
        assert_eq!(
            contents.insert(ResourceKind::Item, "minecraft:diamond", 1),
            0
        );
    }

    #[test]
    fn a_tank_holds_an_ints_worth_of_millibuckets() {
        let mut contents = BufferContents::default();
        assert_eq!(
            contents.insert(ResourceKind::Fluid, "minecraft:water", u32::MAX),
            i32::MAX as u32
        );
        assert_eq!(
            contents.extract(ResourceKind::Fluid, "minecraft:water", 1000),
            1000
        );
        assert_eq!(
            contents.fluid,
            Some(("minecraft:water".to_owned(), i32::MAX as u32 - 1000))
        );
    }

    #[test]
    fn one_slot_takes_no_other_resource() {
        let mut contents = BufferContents::default();
        contents.insert(ResourceKind::Item, "minecraft:diamond", 5);
        assert_eq!(
            contents.insert(ResourceKind::Item, "minecraft:gold_ingot", 5),
            0
        );
        assert_eq!(
            contents.extract(ResourceKind::Item, "minecraft:gold_ingot", 5),
            0
        );
        assert_eq!(
            contents.extract(ResourceKind::Fluid, "minecraft:diamond", 5),
            0
        );
    }

    #[test]
    fn extracting_everything_frees_the_buffer_for_another_kind() {
        let mut contents = BufferContents::default();
        contents.insert(ResourceKind::Item, "minecraft:diamond", 5);
        assert_eq!(
            contents.extract(ResourceKind::Item, "minecraft:diamond", 5),
            5
        );
        assert!(contents.is_empty());
        assert!(contents.offers(ResourceKind::Fluid));
        assert_eq!(
            contents.insert(ResourceKind::Fluid, "minecraft:water", 1000),
            1000
        );
    }

    #[test]
    fn the_state_word_names_what_is_held() {
        let mut contents = BufferContents::default();
        contents.insert(ResourceKind::Item, "minecraft:diamond", 1);
        assert_eq!(contents.state_word(), "item");
        contents.extract(ResourceKind::Item, "minecraft:diamond", 1);
        assert_eq!(contents.state_word(), "unknown");
        contents.insert(ResourceKind::Fluid, "minecraft:water", 1);
        assert_eq!(contents.state_word(), "fluid");
    }

    // -- the printing press -------------------------------------------------

    /// Whitespace-insensitive view of a captured JSON value.
    fn compact(text: &str) -> String {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    }

    #[test]
    fn a_press_recipe_reads_its_form_ink_and_paper() {
        // The jar's data/sfm/recipe/map_copy.json, verbatim.
        let json = r#"{
  "type": "sfm:printing_press",
  "form": {
    "item": "minecraft:filled_map"
  },
  "ink": {
    "tag": "c:dyes/black"
  },
  "paper": {
    "item": "minecraft:map"
  }
}"#;
        let fields = press_recipe_fields(json).expect("the jar's map copy reads");
        assert_eq!(compact(&fields.form), r#"{"item":"minecraft:filled_map"}"#);
        assert_eq!(compact(&fields.ink), r#"{"tag":"c:dyes/black"}"#);
        assert_eq!(compact(&fields.paper), r#"{"item":"minecraft:map"}"#);
        assert_eq!(fields.ingredient(PressSlot::Ink), fields.ink.as_str());
    }

    #[test]
    fn a_press_recipe_reads_bare_string_ingredients() {
        // The port's 26.3 dialect of the same file: bare id strings.
        let json = r#"{
  "type": "sfm:printing_press",
  "form": "minecraft:filled_map",
  "ink": "minecraft:black_dye",
  "paper": "minecraft:map"
}"#;
        let fields = press_recipe_fields(json).expect("string ingredients read");
        assert_eq!(fields.form, r#""minecraft:filled_map""#);
        assert_eq!(fields.ink, r#""minecraft:black_dye""#);
        assert_eq!(fields.paper, r#""minecraft:map""#);
    }

    #[test]
    fn a_press_recipe_missing_a_field_reads_none() {
        let json = r#"{
            "type": "sfm:printing_press",
            "form": {"item": "minecraft:book"},
            "paper": {"item": "minecraft:book"}
        }"#;
        assert_eq!(press_recipe_fields(json), None);
        assert_eq!(press_recipe_fields("[]"), None);
        assert_eq!(press_recipe_fields("not json"), None);
    }

    #[test]
    fn a_nested_object_does_not_end_the_field() {
        let json = r#"{
            "form": {"item": "minecraft:book", "nested": {"a": [1, 2]}},
            "ink": {"item": "sfm:xp_goop"},
            "paper": {"item": "minecraft:book"}
        }"#;
        let fields = press_recipe_fields(json).expect("a nested value reads");
        assert_eq!(
            compact(&fields.form),
            r#"{"item":"minecraft:book","nested":{"a":[1,2]}}"#
        );
    }

    #[test]
    fn a_brace_inside_a_string_does_not_end_the_field() {
        let json = r#"{
            "form": {"item": "minecraft:book", "note": "a } and a {"},
            "ink": {"item": "sfm:xp_goop"},
            "paper": {"item": "minecraft:book"}
        }"#;
        let fields = press_recipe_fields(json).expect("a brace in a string reads");
        assert_eq!(
            compact(&fields.form),
            r#"{"item":"minecraft:book","note":"a}anda{"}"#
        );
    }

    #[test]
    fn the_insert_order_is_form_ink_paper_and_the_extract_order_reverses_it() {
        let all = |_: PressSlot| true;
        assert_eq!(press_first(PRESS_INSERT_ORDER, all), Some(PressSlot::Form));
        assert_eq!(
            press_first(PRESS_EXTRACT_ORDER, all),
            Some(PressSlot::Paper)
        );
        let only_paper = |slot: PressSlot| slot == PressSlot::Paper;
        assert_eq!(
            press_first(PRESS_INSERT_ORDER, only_paper),
            Some(PressSlot::Paper)
        );
        let only_ink = |slot: PressSlot| slot == PressSlot::Ink;
        assert_eq!(
            press_first(PRESS_EXTRACT_ORDER, only_ink),
            Some(PressSlot::Ink)
        );
    }

    #[test]
    fn a_stack_no_slot_accepts_is_not_inserted() {
        assert_eq!(press_first(PRESS_INSERT_ORDER, |_| false), None);
        assert_eq!(press_first(PRESS_EXTRACT_ORDER, |_| false), None);
    }

    // -- the disk reset -----------------------------------------------------

    #[test]
    fn a_grid_of_only_disks_yields_that_many() {
        assert_eq!(disk_reset_count(&[ResetCell::Disk]), Some(1));
        assert_eq!(
            disk_reset_count(&[ResetCell::Disk, ResetCell::Empty, ResetCell::Disk]),
            Some(2)
        );
    }

    #[test]
    fn an_empty_grid_or_a_foreign_item_yields_none() {
        assert_eq!(disk_reset_count(&[]), None);
        assert_eq!(disk_reset_count(&[ResetCell::Empty]), None);
        assert_eq!(disk_reset_count(&[ResetCell::Disk, ResetCell::Other]), None);
        assert_eq!(disk_reset_count(&[ResetCell::Other]), None);
    }
}
