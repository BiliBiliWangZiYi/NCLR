//! Mercurial filters' pure rules (`content/behaviour/filter/Filter*.java`,
//! `ListFilter.java`, `AttributeFilter.java`): a list filter holds up to 18
//! ghost entries (items, or buckets standing for fluids) with an allow/deny
//! mode and a respect-data flag; an attribute filter with no configured
//! attributes passes every item and blocks every fluid. Both filters on a
//! logistics pair (extractor and inserter) must pass for a transfer.

/// The list filter item (`ItemRegistry.LIST_FILTER`).
pub const LIST_FILTER: &str = "theurgy:list_filter";
/// The attribute filter item (`ItemRegistry.ATTRIBUTE_FILTER`).
pub const ATTRIBUTE_FILTER: &str = "theurgy:attribute_filter";
/// Ghost slots upstream (`ListFilterMenu.createGhostInventory`: 18).
pub const MAX_ENTRIES: usize = 18;

/// The fluid a bucket entry stands for (`ListFilter.resolveFluids` reads the
/// item's fluid handler; the port's buckets are these three).
#[must_use]
pub fn bucket_fluid(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:water_bucket" => Some("minecraft:water"),
        "minecraft:lava_bucket" => Some("minecraft:lava"),
        "theurgy:sal_ammoniac_bucket" => Some("theurgy:sal_ammoniac"),
        _ => None,
    }
}

/// One ghost entry: an item id plus its data fingerprint (the stack's
/// `custom_data` text; only compared when the list respects data).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilterEntry {
    pub item: String,
    pub data: String,
}

/// How an attribute filter's tests combine (`FilterMode` upstream).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttributeMode {
    /// Pass when any test matches (`ACCEPT_LIST_OR`, the upstream default).
    #[default]
    AcceptOr,
    /// Pass only when every test matches (`ACCEPT_LIST_AND`).
    AcceptAnd,
    /// Refuse when any test matches (`DENY_LIST`).
    DenyList,
}

impl AttributeMode {
    /// The readout word (`FilterMode`'s serialized name upstream).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AcceptOr => "accept_or",
            Self::AcceptAnd => "accept_and",
            Self::DenyList => "deny_list",
        }
    }

    /// The mode for a stored int (0 accept-or, 1 accept-and, 2 deny-list);
    /// anything else is the upstream default.
    #[must_use]
    pub fn from_int(value: i32) -> Self {
        match value {
            1 => Self::AcceptAnd,
            2 => Self::DenyList,
            _ => Self::AcceptOr,
        }
    }

    /// The stored int for this mode.
    #[must_use]
    pub fn to_int(self) -> i32 {
        match self {
            Self::AcceptOr => 0,
            Self::AcceptAnd => 1,
            Self::DenyList => 2,
        }
    }
}

/// The fixed `StandardAttributes` traits this port reads from a stack
/// (`StandardAttributes.appliesTo` upstream): each one is a predicate over
/// the stack facts [`StackFacts`] carries, so the rule stays pure here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardTrait {
    /// `DAMAGED`: the stack carries nonzero damage.
    Damaged,
    /// `BADLY_DAMAGED`: damaged and past three quarters of its durability.
    BadlyDamaged,
    /// `ENCHANTED`: the stack carries at least one enchantment.
    Enchanted,
    /// `RENAMED`: the stack carries a custom display name.
    Renamed,
    /// `NOT_STACKABLE`: a slot holds one.
    NotStackable,
    /// `EQUIPABLE`: the stack has an equippable slot.
    Equipable,
    /// `FURNACE_FUEL`: the item burns in a furnace.
    FurnaceFuel,
    /// `SMELTABLE`: a furnace recipe takes the stack.
    Smeltable,
    /// `SMOKABLE`: a smoker recipe takes the stack.
    Smokable,
    /// `BLASTABLE`: a blast furnace recipe takes the stack.
    Blastable,
    /// `COMPOSTABLE`: the item raises a composter's level.
    Compostable,
    /// `PLACEABLE`: the item places a block.
    Placeable,
    /// `CONSUMABLE`: the item carries the food component.
    Consumable,
}

impl StandardTrait {
    /// Every shipped trait, in upstream's enum order (minus `DUMMY`, which
    /// is the GUI's placeholder and never user-configured, and the traits
    /// this port records as `blocked` in `notes.md`).
    pub const ALL: [Self; 13] = [
        Self::Placeable,
        Self::Consumable,
        Self::Enchanted,
        Self::Renamed,
        Self::Damaged,
        Self::BadlyDamaged,
        Self::NotStackable,
        Self::Equipable,
        Self::FurnaceFuel,
        Self::Smeltable,
        Self::Smokable,
        Self::Blastable,
        Self::Compostable,
    ];

    /// The command/readout word (upstream's lowercased enum name).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Damaged => "damaged",
            Self::BadlyDamaged => "badly_damaged",
            Self::Enchanted => "enchanted",
            Self::Renamed => "renamed",
            Self::NotStackable => "not_stackable",
            Self::Equipable => "equipable",
            Self::FurnaceFuel => "furnace_fuel",
            Self::Smeltable => "smeltable",
            Self::Smokable => "smokable",
            Self::Blastable => "blastable",
            Self::Compostable => "compostable",
            Self::Placeable => "placeable",
            Self::Consumable => "consumable",
        }
    }

    /// The trait for a configured word, if this port ships it.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|trait_| trait_.as_str() == word)
    }

    /// `StandardAttributes.<trait>.appliesTo(stack)`, from the facts.
    #[must_use]
    pub fn applies(self, facts: &StackFacts) -> bool {
        match self {
            Self::Damaged => facts.damaged,
            Self::BadlyDamaged => {
                facts.damaged
                    && facts.max_damage > 0
                    && u64::from(facts.damage) * 4 > u64::from(facts.max_damage) * 3
            }
            Self::Enchanted => !facts.enchantments.is_empty(),
            Self::Renamed => facts.renamed,
            Self::NotStackable => !stackable(facts),
            Self::Equipable => facts.equippable,
            Self::FurnaceFuel => facts.burn_time > 0,
            Self::Smeltable => facts.smeltable,
            Self::Smokable => facts.smokable,
            Self::Blastable => facts.blastable,
            Self::Compostable => facts.compostable,
            Self::Placeable => facts.placeable,
            Self::Consumable => facts.consumable,
        }
    }
}

/// `ItemStack::isStackable`: room for more than one, and not a damaged
/// damageable stack.
fn stackable(facts: &StackFacts) -> bool {
    facts.max_stack_size > 1 && (facts.max_damage == 0 || !facts.damaged)
}

/// The namespace of an item id (`theurgy:mercury_shard` -> `theurgy`),
/// which is vanilla's default `Item.getCreatorModId` - the value
/// `AddedByAttribute.appliesTo` compares its configured mod id against.
fn item_namespace(item: &str) -> &str {
    item.split_once(':')
        .map_or(item, |(namespace, _)| namespace)
}

/// What one attribute test reads: the upstream `ItemAttribute` kinds this
/// port ships. `InTag` is the class `InTagAttribute`; `Standard` the
/// `StandardAttributes` enum; `Enchant` a named `EnchantAttribute`; `Name`
/// the `ItemNameAttribute`'s display-name comparison; `AddedBy` the
/// `AddedByAttribute`'s mod-id comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeKind {
    /// The item is a member of the tag (`#namespace:path` form, no `#`).
    InTag(String),
    /// One fixed standard trait.
    Standard(StandardTrait),
    /// The stack carries the named enchantment.
    Enchant(String),
    /// The stack's display name equals this plain text.
    Name(String),
    /// The item id's namespace equals this mod id (`AddedByAttribute`).
    AddedBy(String),
}

/// One configured attribute test: what it reads and whether it is inverted
/// upstream (`Pair.of(attribute, Inverted)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeTest {
    /// The attribute kind and its configured value.
    pub kind: AttributeKind,
    /// Whether this test is inverted upstream.
    pub inverted: bool,
}

/// The facts one stack offers the attribute tests. The game fills them
/// (glue); every combination rule reads them here.
#[derive(Debug, Clone, Default)]
pub struct StackFacts {
    /// The item id (`minecraft:diamond_pickaxe`).
    pub item: String,
    /// The stack's `custom_data` fingerprint (respect-data matching).
    pub data: String,
    /// Stored damage.
    pub damage: u32,
    /// `ItemStack::is_damaged`: a nonzero stored damage override.
    pub damaged: bool,
    /// The item's durability, 0 when unknown.
    pub max_damage: u32,
    /// The enchantments the stack carries: (registry id, level).
    pub enchantments: Vec<(String, u32)>,
    /// The effective `minecraft:item_name` as plain characters (what the
    /// Name attribute compares, as upstream reads it).
    pub name: String,
    /// `minecraft:custom_name` is present (upstream `RENAMED`).
    pub renamed: bool,
    /// The item's furnace burn time in ticks (0: not a fuel).
    pub burn_time: i32,
    /// A furnace recipe takes the item (`SMELTABLE`).
    pub smeltable: bool,
    /// A smoker recipe takes the item (`SMOKABLE`).
    pub smokable: bool,
    /// A blast furnace recipe takes the item (`BLASTABLE`).
    pub blastable: bool,
    /// The most one slot holds of the item (0 when unknown).
    pub max_stack_size: u32,
    /// The stack has an equippable slot.
    pub equippable: bool,
    /// The item raises a composter's level.
    pub compostable: bool,
    /// The item places a block.
    pub placeable: bool,
    /// The item carries the food component.
    pub consumable: bool,
}

impl StackFacts {
    /// Facts carrying only what a bare item id and data fingerprint offer
    /// (the legacy entry point: every stack-only trait reads false).
    #[must_use]
    pub fn of(item: &str, data: &str) -> Self {
        Self {
            item: item.to_owned(),
            data: data.to_owned(),
            ..Self::default()
        }
    }
}

/// A filter applied to a logistics leaf node.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AppliedFilter {
    /// No filter item on the node (`EmptyFilter`: everything passes).
    #[default]
    None,
    /// A list filter (`ListFilter`): allow-list by default, deny when set.
    List {
        entries: Vec<FilterEntry>,
        deny: bool,
        respect: bool,
    },
    /// An attribute filter (`AttributeFilter`): configured `InTag` tests
    /// combined by `mode`; with no tests, items pass and fluids never do
    /// (`test(fluid)` hard-false upstream regardless of configuration).
    Attribute {
        /// The configured tests (empty = upstream unconfigured semantics).
        tests: Vec<AttributeTest>,
        /// How the tests combine.
        mode: AttributeMode,
    },
}

impl AppliedFilter {
    /// An attribute filter with no configured tests (upstream default):
    /// items pass, fluids never do.
    #[must_use]
    pub fn attribute_unconfigured() -> Self {
        Self::Attribute {
            tests: Vec::new(),
            mode: AttributeMode::AcceptOr,
        }
    }

    /// Whether the node carries no usable filter (`Filter.isEmpty`): no
    /// filter, or a list filter with no entries. An attribute filter item
    /// is never empty upstream, so it can be applied unconfigured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::None => true,
            Self::List { entries, .. } => entries.is_empty(),
            Self::Attribute { .. } => false,
        }
    }

    /// Whether `item` (with data fingerprint `data`) may pass when no
    /// tag predicate is available: an attribute filter's `InTag` tests
    /// read as not-applicable, which for the unconfigured filter is the
    /// upstream pass. Callers with a tag host use [`Self::test_item_tagged`].
    #[must_use]
    pub fn test_item(&self, item: &str, data: &str) -> bool {
        self.test_item_tagged(item, data, &|_, _| false)
    }

    /// Whether `item` may pass, with `in_tag(item, tag)` deciding each
    /// `InTag` test (`AttributeFilter.test` mode table, inverted tests
    /// flip their own match first). Facts beyond the item id read empty.
    #[must_use]
    pub fn test_item_tagged(
        &self,
        item: &str,
        data: &str,
        in_tag: &dyn Fn(&str, &str) -> bool,
    ) -> bool {
        self.test_item_facts(&StackFacts::of(item, data), in_tag)
    }

    /// Whether a stack with `facts` may pass, with `in_tag` deciding each
    /// `InTag` test and every other kind reading `facts`
    /// (`AttributeFilter.test` mode table; inverted tests flip their own
    /// match first).
    #[must_use]
    pub fn test_item_facts(&self, facts: &StackFacts, in_tag: &dyn Fn(&str, &str) -> bool) -> bool {
        match self {
            Self::None => true,
            Self::List {
                entries,
                deny,
                respect,
            } => {
                let matched = entries.iter().any(|entry| {
                    entry.item == facts.item && (!respect || entry.data == facts.data)
                });
                matched != *deny
            }
            Self::Attribute { tests, mode } => {
                if tests.is_empty() {
                    // `AttributeFilter.test` with no tests passes.
                    return true;
                }
                for test in tests {
                    let matches = match &test.kind {
                        AttributeKind::InTag(tag) => in_tag(&facts.item, tag),
                        AttributeKind::Standard(trait_) => trait_.applies(facts),
                        AttributeKind::Enchant(id) => {
                            facts.enchantments.iter().any(|(carried, _)| carried == id)
                        }
                        AttributeKind::Name(name) => facts.name == *name,
                        AttributeKind::AddedBy(mod_id) => item_namespace(&facts.item) == mod_id,
                    } != test.inverted;
                    match mode {
                        AttributeMode::DenyList if matches => return false,
                        AttributeMode::AcceptAnd if !matches => return false,
                        AttributeMode::AcceptOr if matches => return true,
                        _ => {}
                    }
                }
                match mode {
                    AttributeMode::AcceptOr => false,
                    AttributeMode::AcceptAnd | AttributeMode::DenyList => true,
                }
            }
        }
    }

    /// Whether `fluid` may pass. Bucket entries resolve to their fluid.
    #[must_use]
    pub fn test_fluid(&self, fluid: &str) -> bool {
        match self {
            Self::None => true,
            // `AttributeFilter.test(fluid)` is hard-false upstream.
            Self::Attribute { .. } => false,
            Self::List { entries, deny, .. } => {
                let matched = entries
                    .iter()
                    .any(|entry| bucket_fluid(&entry.item) == Some(fluid));
                matched != *deny
            }
        }
    }

    /// The readout words `/theurgy info` and the click feedback print.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::None => "none".to_owned(),
            Self::Attribute {
                tests,
                mode: AttributeMode::AcceptOr,
            } if tests.is_empty() => "attribute".to_owned(),
            Self::Attribute { tests, mode } => {
                let joined = tests
                    .iter()
                    .map(test_summary)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("attribute {} [{joined}]", mode.as_str())
            }
            Self::List {
                entries,
                deny,
                respect,
            } => {
                let mode = if *deny { "deny" } else { "allow" };
                let joined = entries
                    .iter()
                    .map(|entry| entry.item.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let respect = if *respect { " respect" } else { "" };
                format!("list {mode} [{joined}]{respect}")
            }
        }
    }
}

/// One test as the readout prints it: the InTag form stays `#tag`
/// (the harness pins it), the other kinds use the upstream
/// translation-key style.
#[must_use]
fn test_summary(test: &AttributeTest) -> String {
    let body = match &test.kind {
        AttributeKind::InTag(tag) => format!("#{tag}"),
        AttributeKind::Standard(trait_) => trait_.as_str().to_owned(),
        AttributeKind::Enchant(id) => format!("has_enchant[{id}]"),
        AttributeKind::Name(name) => format!("has_name[{name}]"),
        AttributeKind::AddedBy(mod_id) => format!("added_by[{mod_id}]"),
    };
    if test.inverted {
        format!("!{body}")
    } else {
        body
    }
}

// ---------------------------------------------------------------------------
// The attribute filter's menu (0.2.32)
// ---------------------------------------------------------------------------

/// The filter menu's own container slots (3 chest rows): the two ghost slots
/// upstream's `AttributeFilterMenu` declares
/// (`ComponentItemHandler(FILTER_ITEMS, 2)`), the derived-attribute rows and
/// the Add / Add-inverted / Clear buttons. The player inventory follows.
pub const MENU_SLOTS: usize = 27;
/// The chest rows [`MENU_SLOTS`] is opened with.
pub const MENU_ROWS: u8 = 3;
/// The reference ghost slot (upstream ghost inventory slot 0).
pub const MENU_REFERENCE_SLOT: usize = 0;
/// The selected-attributes display (upstream ghost slot 1, take-disabled).
pub const MENU_SELECTED_SLOT: usize = 1;
/// The first derived-attribute row.
pub const MENU_ATTRIBUTE_FIRST: usize = 9;
/// How many derived-attribute rows the menu shows.
pub const MENU_ATTRIBUTE_ROWS: usize = 9;
/// The Add button: appends the selected row's test.
pub const MENU_ADD_SLOT: usize = 18;
/// The Add-inverted button.
pub const MENU_ADD_INVERTED_SLOT: usize = 19;
/// The Clear button: empties every test.
pub const MENU_CLEAR_SLOT: usize = 20;
/// The accept-or mode button (upstream `ACCEPT_LIST_OR`).
pub const MENU_MODE_OR_SLOT: usize = 21;
/// The accept-and mode button (upstream `ACCEPT_LIST_AND`).
pub const MENU_MODE_AND_SLOT: usize = 22;
/// The deny-list mode button (upstream `DENY_LIST`).
pub const MENU_MODE_DENY_SLOT: usize = 23;
/// The three mode buttons' slots, in [`AttributeMode`] order.
pub const MENU_MODE_SLOTS: [usize; 3] =
    [MENU_MODE_OR_SLOT, MENU_MODE_AND_SLOT, MENU_MODE_DENY_SLOT];

/// The mode a clicked menu slot sets (the three buttons of upstream's
/// `AttributeFilterScreen`); `None` for every other slot.
#[must_use]
pub fn mode_click(slot: usize) -> Option<AttributeMode> {
    let index = MENU_MODE_SLOTS.iter().position(|button| *button == slot)?;
    Some(match index {
        0 => AttributeMode::AcceptOr,
        1 => AttributeMode::AcceptAnd,
        _ => AttributeMode::DenyList,
    })
}

/// The mode buttons' counts for the filter's current `mode`: the active
/// button counts two (upstream's indicator beside it is on), the others one.
#[must_use]
pub fn mode_button_counts(mode: AttributeMode) -> [u32; 3] {
    let mut counts = [1; 3];
    let active = match mode {
        AttributeMode::AcceptOr => 0,
        AttributeMode::AcceptAnd => 1,
        AttributeMode::DenyList => 2,
    };
    counts[active] = 2;
    counts
}

/// One stack as the menu's click rules see it: the item id and count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuStack {
    /// The item id (`theurgy:mercury_shard`).
    pub item: String,
    /// The stack's count.
    pub count: u32,
}

/// The attributes one reference stack contributes, in the menu's row order:
/// the creator-mod attribute first (the row the brief's Add clicks), then the
/// standard traits that apply, the carried enchantments, the effective name
/// and finally the item's tags (`ItemAttribute.listAttributesOf` upstream, in
/// this port's own fixed order).
#[must_use]
pub fn derive_tests(facts: &StackFacts, tags: &[String]) -> Vec<AttributeTest> {
    let one = |kind| AttributeTest {
        kind,
        inverted: false,
    };
    let mut tests = vec![one(AttributeKind::AddedBy(
        item_namespace(&facts.item).to_owned(),
    ))];
    for trait_ in StandardTrait::ALL {
        if trait_.applies(facts) {
            tests.push(one(AttributeKind::Standard(trait_)));
        }
    }
    for (id, _) in &facts.enchantments {
        tests.push(one(AttributeKind::Enchant(id.clone())));
    }
    if !facts.name.is_empty() {
        tests.push(one(AttributeKind::Name(facts.name.clone())));
    }
    for tag in tags {
        tests.push(one(AttributeKind::InTag(tag.clone())));
    }
    tests
}

/// Append `test` to `tests` unless an equal test is already there (upstream
/// disables Add for an attribute already selected); whether it was appended.
pub fn add_test(tests: &mut Vec<AttributeTest>, test: &AttributeTest) -> bool {
    if tests.contains(test) {
        return false;
    }
    tests.push(test.clone());
    true
}

/// The reference ghost slot after a click with `carried` on the cursor: a
/// carried stack places a one-count copy and the cursor keeps its stack
/// (upstream `GhostItemMenu.clicked`), an empty cursor clears the slot.
#[must_use]
pub fn ghost_click(carried: Option<&MenuStack>) -> Option<MenuStack> {
    carried.map(|stack| MenuStack {
        item: stack.item.clone(),
        count: 1,
    })
}

/// Which side of a pickup click a move goes between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupSide {
    /// The menu's cursor.
    Cursor,
    /// The clicked slot.
    Slot,
}

/// What a pickup click in the menu's player inventory does (vanilla `Slot`
/// pickup): the same item merges up to the cap, else the two swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupPlan {
    /// Nothing to do (both empty, or a merge with no room).
    Nothing,
    /// Move the whole stack from one side to the other.
    MoveAll {
        /// Where it comes from.
        from: PickupSide,
        /// Where it goes.
        to: PickupSide,
    },
    /// Move `amount` from the slot onto the cursor.
    Merge {
        /// How many move.
        amount: u32,
    },
    /// Exchange the two stacks.
    Swap,
}

/// The pickup click plan for the cursor and the clicked slot
/// ([`PickupPlan`]).
#[must_use]
pub fn pickup_plan(cursor: Option<&MenuStack>, slot: Option<&MenuStack>, max: u32) -> PickupPlan {
    match (cursor, slot) {
        (None, None) => PickupPlan::Nothing,
        (None, Some(_)) => PickupPlan::MoveAll {
            from: PickupSide::Slot,
            to: PickupSide::Cursor,
        },
        (Some(_), None) => PickupPlan::MoveAll {
            from: PickupSide::Cursor,
            to: PickupSide::Slot,
        },
        (Some(cursor), Some(slot)) if cursor.item == slot.item => {
            let amount = max.saturating_sub(cursor.count).min(slot.count);
            if amount == 0 {
                PickupPlan::Nothing
            } else {
                PickupPlan::Merge { amount }
            }
        }
        (Some(_), Some(_)) => PickupPlan::Swap,
    }
}

/// Whether a `use_item` dispatch may open the filter menu: a programmatic
/// click delivers the block press and an item release as two packets, and
/// the release must not count as an air click when the press hit a block -
/// otherwise applying a filter leaves the menu open. `last_block_use` is
/// the last block click's (player, game tick); a block click up to two ticks
/// before the item use swallows it (the release reached the server a tick
/// after the press in the measured run).
#[must_use]
pub fn use_item_opens_menu(last_block_use: Option<(u128, i64)>, player: u128, tick: i64) -> bool {
    !matches!(last_block_use, Some((p, t)) if p == player && t <= tick && tick - t <= 2)
}

/// Add a ghost entry; false past the 18-slot ghost inventory.
pub fn add_entry(entries: &mut Vec<FilterEntry>, entry: FilterEntry) -> bool {
    if entries.len() >= MAX_ENTRIES {
        return false;
    }
    entries.push(entry);
    true
}

/// Remove the first entry for `item`; whether one was there.
pub fn remove_entry(entries: &mut Vec<FilterEntry>, item: &str) -> bool {
    let Some(index) = entries.iter().position(|entry| entry.item == item) else {
        return false;
    };
    entries.remove(index);
    true
}

// ---------------------------------------------------------------------------
// The list filter's menu (0.2.35)
// ---------------------------------------------------------------------------

/// The list filter menu's own container slots (3 chest rows): upstream's
/// `ListFilterMenu` declares an 18-slot ghost inventory
/// (`ComponentItemHandler(FILTER_ITEMS, 18)`, two rows of nine) and four
/// option buttons; the player inventory follows the 27.
pub const LIST_MENU_SLOTS: usize = 27;
/// The chest rows [`LIST_MENU_SLOTS`] is opened with.
pub const LIST_MENU_ROWS: u8 = 3;
/// The first ghost slot (upstream ghost inventory slot 0).
pub const LIST_GHOST_FIRST: usize = 0;
/// The accept-list button (upstream `ACCEPT_LIST` and its indicator).
pub const LIST_ACCEPT_SLOT: usize = 18;
/// The deny-list button (upstream `DENY_LIST` and its indicator).
pub const LIST_DENY_SLOT: usize = 19;
/// The respect-data-components button.
pub const LIST_RESPECT_SLOT: usize = 20;
/// The ignore-data-components button.
pub const LIST_IGNORE_SLOT: usize = 21;
/// The four option buttons: the accept/deny pair, then respect/ignore. The
/// port's slot order is accept, deny, respect, ignore (upstream's screen draws
/// the deny button beside the accept one; the pin has no mod screen).
pub const LIST_BUTTON_SLOTS: [usize; 4] = [
    LIST_ACCEPT_SLOT,
    LIST_DENY_SLOT,
    LIST_RESPECT_SLOT,
    LIST_IGNORE_SLOT,
];

/// One of the list filter menu's four option buttons (`ListFilterScreen`'s
/// accept-list, deny-list, respect-data and ignore-data pairs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListButton {
    /// Entries are an allow list.
    Accept,
    /// Entries are a deny list.
    Deny,
    /// Matching also compares the entry's data fingerprint.
    Respect,
    /// Matching compares the item id only (the upstream default).
    Ignore,
}

/// The option button a clicked menu slot is; `None` for every other slot.
#[must_use]
pub fn list_button_click(slot: usize) -> Option<ListButton> {
    let index = LIST_BUTTON_SLOTS
        .iter()
        .position(|button| *button == slot)?;
    Some(match index {
        0 => ListButton::Accept,
        1 => ListButton::Deny,
        2 => ListButton::Respect,
        _ => ListButton::Ignore,
    })
}

/// The option buttons' counts for the filter's current flags: the active one
/// of each pair counts two (upstream's indicator is on), the other one.
#[must_use]
pub fn list_button_counts(deny: bool, respect: bool) -> [u32; 4] {
    [
        if deny { 1 } else { 2 },
        if deny { 2 } else { 1 },
        if respect { 2 } else { 1 },
        if respect { 1 } else { 2 },
    ]
}

/// The ghost slot after a click with `carried` on the cursor: a carried entry
/// is kept as a one-count ghost (upstream `GhostItemMenu.clicked` never takes
/// the cursor), an empty cursor clears the slot.
#[must_use]
pub fn ghost_entry(carried: Option<&FilterEntry>) -> Option<FilterEntry> {
    carried.cloned()
}

/// Where a shift-click from the player inventory inserts `entry`: the first
/// empty ghost slot, refused once the same item and data is already there
/// (upstream `allowRepeats` is false) or when the 18 slots are full.
#[must_use]
pub fn list_quick_insert(ghost: &[Option<FilterEntry>], entry: &FilterEntry) -> Option<usize> {
    for (index, slot) in ghost.iter().enumerate() {
        match slot {
            Some(existing) if existing == entry => return None,
            Some(_) => {}
            None => return Some(index),
        }
    }
    None
}

/// The filter entries a ghost inventory saves: the filled slots, in slot
/// order (upstream's component handler keeps each slot's own stack).
#[must_use]
pub fn list_saved(ghost: &[Option<FilterEntry>]) -> Vec<FilterEntry> {
    ghost.iter().flatten().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(item: &str) -> FilterEntry {
        FilterEntry {
            item: item.to_owned(),
            data: String::new(),
        }
    }

    fn list(entries: Vec<FilterEntry>, deny: bool, respect: bool) -> AppliedFilter {
        AppliedFilter::List {
            entries,
            deny,
            respect,
        }
    }

    /// No filter passes everything (`EmptyFilter`); an empty list filter is
    /// empty (so it cannot be applied) and, as an object, its allow test
    /// passes nothing while the deny test passes everything
    /// (`ListFilter.test` falls through to `isDenyList`).
    #[test]
    fn empty_filters_have_the_jars_emptiness() {
        assert!(AppliedFilter::None.is_empty());
        assert!(AppliedFilter::None.test_item("minecraft:stone", ""));
        assert!(AppliedFilter::None.test_fluid("minecraft:water"));
        let empty_allow = list(vec![], false, false);
        assert!(empty_allow.is_empty());
        assert!(!empty_allow.test_item("minecraft:stone", ""));
        assert!(list(vec![], true, false).test_item("minecraft:stone", ""));
        assert!(!list(vec![entry("minecraft:stone")], false, false).is_empty());
        assert!(!AppliedFilter::attribute_unconfigured().is_empty());
    }

    /// An allow list passes only its entries, data ignored by default.
    #[test]
    fn allow_list_passes_only_listed_items() {
        let filter = list(vec![entry("minecraft:stone")], false, false);
        assert!(filter.test_item("minecraft:stone", "any-data"));
        assert!(!filter.test_item("minecraft:dirt", ""));
    }

    /// A deny list blocks only its entries.
    #[test]
    fn deny_list_blocks_only_listed_items() {
        let filter = list(vec![entry("minecraft:stone")], true, false);
        assert!(!filter.test_item("minecraft:stone", ""));
        assert!(filter.test_item("minecraft:dirt", ""));
    }

    /// Respect-data compares the entry's fingerprint, not just the id.
    #[test]
    fn respect_data_compares_the_fingerprint() {
        let mut marked = entry("minecraft:stone");
        marked.data = "marked".to_owned();
        let filter = list(vec![marked], false, true);
        assert!(filter.test_item("minecraft:stone", "marked"));
        assert!(!filter.test_item("minecraft:stone", "other"));
        assert!(!filter.test_item("minecraft:stone", ""));
    }

    /// Bucket entries become fluid entries (`resolveFluids`); other items
    /// never match a fluid.
    #[test]
    fn fluids_resolve_through_bucket_entries() {
        let allow = list(vec![entry("minecraft:water_bucket")], false, false);
        assert!(allow.test_fluid("minecraft:water"));
        assert!(!allow.test_fluid("minecraft:lava"));
        assert!(!allow.test_fluid("theurgy:sal_ammoniac"));
        let deny = list(vec![entry("theurgy:sal_ammoniac_bucket")], true, false);
        assert!(!deny.test_fluid("theurgy:sal_ammoniac"));
        assert!(deny.test_fluid("minecraft:water"));
        let items_only = list(vec![entry("minecraft:stone")], false, false);
        assert!(!items_only.test_fluid("minecraft:water"));
    }

    /// The unconfigured attribute filter passes items and blocks fluids.
    #[test]
    fn attribute_filter_passes_items_and_blocks_fluids() {
        assert!(AppliedFilter::attribute_unconfigured().test_item("minecraft:stone", ""));
        assert!(!AppliedFilter::attribute_unconfigured().test_fluid("minecraft:water"));
    }

    fn in_dirt_tag(item: &str, tag: &str) -> bool {
        tag == "minecraft:dirt" && (item == "minecraft:dirt" || item == "minecraft:coarse_dirt")
    }

    fn intag(tag: &str, inverted: bool) -> AttributeTest {
        AttributeTest {
            kind: AttributeKind::InTag(tag.to_owned()),
            inverted,
        }
    }

    /// ACCEPT_LIST_OR with one InTag test: tagged items pass, untagged
    /// stay; an inverted test inverts that (`AttributeFilter.test`).
    #[test]
    fn attribute_intag_accept_or() {
        let filter = AppliedFilter::Attribute {
            tests: vec![intag("minecraft:dirt", false)],
            mode: AttributeMode::AcceptOr,
        };
        assert!(filter.test_item_tagged("minecraft:dirt", "", &in_dirt_tag));
        assert!(!filter.test_item_tagged("minecraft:stone", "", &in_dirt_tag));
        assert!(!filter.test_fluid("minecraft:water"));
        let inverted = AppliedFilter::Attribute {
            tests: vec![intag("minecraft:dirt", true)],
            mode: AttributeMode::AcceptOr,
        };
        assert!(!inverted.test_item_tagged("minecraft:dirt", "", &in_dirt_tag));
        assert!(inverted.test_item_tagged("minecraft:stone", "", &in_dirt_tag));
    }

    /// DENY_LIST inverts: a tagged item is refused, an untagged passes.
    /// ACCEPT_LIST_AND needs every test to pass.
    #[test]
    fn attribute_modes_deny_and_and() {
        let deny = AppliedFilter::Attribute {
            tests: vec![intag("minecraft:dirt", false)],
            mode: AttributeMode::DenyList,
        };
        assert!(!deny.test_item_tagged("minecraft:dirt", "", &in_dirt_tag));
        assert!(deny.test_item_tagged("minecraft:stone", "", &in_dirt_tag));
        let and = AppliedFilter::Attribute {
            tests: vec![
                intag("minecraft:dirt", false),
                intag("minecraft:dirt", true),
            ],
            mode: AttributeMode::AcceptAnd,
        };
        // dirt matches test1 but inverted test2 fails it; stone fails test1.
        assert!(!and.test_item_tagged("minecraft:dirt", "", &in_dirt_tag));
        assert!(!and.test_item_tagged("minecraft:stone", "", &in_dirt_tag));
    }

    /// Configured summaries are pinned (the harness parses them); the
    /// unconfigured form stays exactly `attribute` for the phase-U leg.
    #[test]
    fn attribute_summary_words() {
        assert_eq!(
            AppliedFilter::attribute_unconfigured().summary(),
            "attribute"
        );
        let filter = AppliedFilter::Attribute {
            tests: vec![
                intag("minecraft:dirt", false),
                intag("minecraft:logs", true),
            ],
            mode: AttributeMode::AcceptOr,
        };
        assert_eq!(
            filter.summary(),
            "attribute accept_or [#minecraft:dirt, !#minecraft:logs]"
        );
        assert!(!filter.is_empty());
    }

    /// The ghost inventory holds 18 entries; the 19th is refused.
    #[test]
    fn entries_cap_at_the_ghost_inventory_size() {
        let mut entries = Vec::new();
        for index in 0..MAX_ENTRIES {
            assert!(
                add_entry(
                    &mut entries,
                    FilterEntry {
                        item: format!("minecraft:item{index}"),
                        data: String::new(),
                    },
                ),
                "entry {index} fits"
            );
        }
        assert!(!add_entry(&mut entries, entry("minecraft:stone")));
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert!(remove_entry(&mut entries, "minecraft:item7"));
        assert!(!remove_entry(&mut entries, "minecraft:absent"));
        assert_eq!(entries.len(), MAX_ENTRIES - 1);
    }

    /// Only the shipped buckets resolve to fluids.
    #[test]
    fn bucket_fluid_mapping() {
        assert_eq!(
            bucket_fluid("minecraft:water_bucket"),
            Some("minecraft:water")
        );
        assert_eq!(
            bucket_fluid("minecraft:lava_bucket"),
            Some("minecraft:lava")
        );
        assert_eq!(
            bucket_fluid("theurgy:sal_ammoniac_bucket"),
            Some("theurgy:sal_ammoniac")
        );
        assert_eq!(bucket_fluid("minecraft:stone"), None);
        assert_eq!(bucket_fluid("minecraft:bucket"), None);
    }

    /// The readout words are pinned: the harness parses them.
    #[test]
    fn summary_words() {
        assert_eq!(AppliedFilter::None.summary(), "none");
        assert_eq!(
            AppliedFilter::attribute_unconfigured().summary(),
            "attribute"
        );
        assert_eq!(
            list(
                vec![entry("minecraft:stone"), entry("minecraft:dirt")],
                false,
                false
            )
            .summary(),
            "list allow [minecraft:stone, minecraft:dirt]"
        );
        assert_eq!(
            list(vec![entry("minecraft:stone")], true, true).summary(),
            "list deny [minecraft:stone] respect"
        );
        assert_eq!(list(vec![], false, false).summary(), "list allow []");
    }

    fn facts() -> StackFacts {
        StackFacts {
            item: "minecraft:diamond_pickaxe".to_owned(),
            data: String::new(),
            damage: 0,
            damaged: false,
            max_damage: 1561,
            enchantments: Vec::new(),
            name: String::new(),
            renamed: false,
            burn_time: 0,
            smeltable: false,
            smokable: false,
            blastable: false,
            max_stack_size: 64,
            equippable: false,
            compostable: false,
            placeable: false,
            consumable: false,
        }
    }

    /// Every shipped standard trait reads its fact; a fresh stack carries
    /// none of them, and the damage boundary is upstream's strict 3/4.
    #[test]
    fn standard_traits_read_the_stack_facts() {
        let fresh = facts();
        for trait_ in StandardTrait::ALL {
            assert!(!trait_.applies(&fresh), "{trait_:?} on a fresh stack");
        }
        let mut hurt = facts();
        hurt.damage = 10;
        hurt.damaged = true;
        assert!(StandardTrait::Damaged.applies(&hurt));
        assert!(!StandardTrait::BadlyDamaged.applies(&hurt));
        hurt.damage = 1171; // 1171 / 1561 > 3/4
        assert!(StandardTrait::BadlyDamaged.applies(&hurt));
        hurt.damage = 1170; // 1170 / 1561 < 3/4
        assert!(!StandardTrait::BadlyDamaged.applies(&hurt));
        // Vanilla `isStackable` also refuses a damaged damageable stack even
        // when the item's slot max is above one.
        assert!(StandardTrait::NotStackable.applies(&hurt));
        assert!(!StandardTrait::NotStackable.applies(&facts()));
        let mut rich = facts();
        rich.enchantments = vec![("minecraft:sharpness".to_owned(), 2)];
        rich.name = "SpecialPickaxe".to_owned();
        rich.renamed = true;
        rich.max_stack_size = 1;
        rich.equippable = true;
        rich.burn_time = 100;
        rich.compostable = true;
        rich.placeable = true;
        rich.consumable = true;
        for trait_ in [
            StandardTrait::Enchanted,
            StandardTrait::Renamed,
            StandardTrait::NotStackable,
            StandardTrait::Equipable,
            StandardTrait::FurnaceFuel,
            StandardTrait::Compostable,
            StandardTrait::Placeable,
            StandardTrait::Consumable,
        ] {
            assert!(trait_.applies(&rich), "{trait_:?} reads its fact");
        }
    }

    /// The recipe-backed traits read their own recipe fact: a stack the
    /// furnace takes is smeltable, not smokable or blastable unless its own
    /// facts say so (each station is a separate predicate).
    #[test]
    fn recipe_traits_read_the_recipe_facts() {
        let mut cookable = facts();
        cookable.smeltable = true;
        assert!(StandardTrait::Smeltable.applies(&cookable));
        assert!(!StandardTrait::Smokable.applies(&cookable));
        assert!(!StandardTrait::Blastable.applies(&cookable));
        cookable.smokable = true;
        assert!(StandardTrait::Smokable.applies(&cookable));
        assert!(!StandardTrait::Blastable.applies(&cookable));
        cookable.blastable = true;
        assert!(StandardTrait::Blastable.applies(&cookable));
        let bare = facts();
        for trait_ in [
            StandardTrait::Smeltable,
            StandardTrait::Smokable,
            StandardTrait::Blastable,
        ] {
            assert!(!trait_.applies(&bare), "{trait_:?} on a plain stack");
        }
    }

    /// Every shipped trait word round-trips through the command parser.
    #[test]
    fn standard_trait_words_round_trip() {
        for trait_ in StandardTrait::ALL {
            assert_eq!(StandardTrait::parse(trait_.as_str()), Some(trait_));
        }
        assert_eq!(StandardTrait::parse("dummy"), None);
        assert_eq!(StandardTrait::parse("nonsense"), None);
    }

    /// An enchant test matches only the enchantments the stack carries, a
    /// name test the stack's display name; the inverted form flips each.
    #[test]
    fn attribute_enchant_and_name_tests() {
        fn one(kind: AttributeKind, inverted: bool) -> AppliedFilter {
            AppliedFilter::Attribute {
                tests: vec![AttributeTest { kind, inverted }],
                mode: AttributeMode::AcceptOr,
            }
        }
        let mut enchanted = facts();
        enchanted.enchantments = vec![("minecraft:sharpness".to_owned(), 3)];
        enchanted.name = "Sharp".to_owned();
        let sharp = one(
            AttributeKind::Enchant("minecraft:sharpness".to_owned()),
            false,
        );
        assert!(sharp.test_item_facts(&enchanted, &|_, _| false));
        let mending = one(
            AttributeKind::Enchant("minecraft:mending".to_owned()),
            false,
        );
        assert!(!mending.test_item_facts(&enchanted, &|_, _| false));
        let not_mending = one(AttributeKind::Enchant("minecraft:mending".to_owned()), true);
        assert!(not_mending.test_item_facts(&enchanted, &|_, _| false));
        let named = one(AttributeKind::Name("Sharp".to_owned()), false);
        assert!(named.test_item_facts(&enchanted, &|_, _| false));
        assert!(!named.test_item_facts(&facts(), &|_, _| false));
    }

    /// A standard trait rides the same mode table as the InTag tests:
    /// accept-or passes a damaged stack, deny refuses it, both pass a fresh one.
    #[test]
    fn attribute_standard_trait_modes() {
        let mut hurt = facts();
        hurt.damage = 100;
        hurt.damaged = true;
        let damaged = AttributeTest {
            kind: AttributeKind::Standard(StandardTrait::Damaged),
            inverted: false,
        };
        let accept = AppliedFilter::Attribute {
            tests: vec![damaged.clone()],
            mode: AttributeMode::AcceptOr,
        };
        assert!(accept.test_item_facts(&hurt, &|_, _| false));
        assert!(!accept.test_item_facts(&facts(), &|_, _| false));
        let deny = AppliedFilter::Attribute {
            tests: vec![damaged],
            mode: AttributeMode::DenyList,
        };
        assert!(!deny.test_item_facts(&hurt, &|_, _| false));
        assert!(deny.test_item_facts(&facts(), &|_, _| false));
    }

    /// The readout words of the new kinds are pinned: the harness parses them.
    #[test]
    fn attribute_summary_words_beyond_intag() {
        let damaged = AttributeTest {
            kind: AttributeKind::Standard(StandardTrait::Damaged),
            inverted: false,
        };
        let sharp = AttributeTest {
            kind: AttributeKind::Enchant("minecraft:sharpness".to_owned()),
            inverted: true,
        };
        let named = AttributeTest {
            kind: AttributeKind::Name("Sharp".to_owned()),
            inverted: false,
        };
        let filter = AppliedFilter::Attribute {
            tests: vec![damaged, sharp, named],
            mode: AttributeMode::AcceptOr,
        };
        assert_eq!(
            filter.summary(),
            "attribute accept_or [damaged, !has_enchant[minecraft:sharpness], has_name[Sharp]]"
        );
    }

    /// The AddedBy attribute matches the item id's namespace (vanilla's
    /// default `getCreatorModId`): a theurgy shard is added by theurgy, stone
    /// by minecraft, and the inverted form flips each. Its summary word is
    /// pinned because the harness parses it.
    #[test]
    fn attribute_addedby_matches_the_item_namespace() {
        fn one(mod_id: &str, inverted: bool) -> AppliedFilter {
            AppliedFilter::Attribute {
                tests: vec![AttributeTest {
                    kind: AttributeKind::AddedBy(mod_id.to_owned()),
                    inverted,
                }],
                mode: AttributeMode::AcceptOr,
            }
        }
        let shard = StackFacts::of("theurgy:mercury_shard", "");
        let stone = StackFacts::of("minecraft:stone", "");
        let from_theurgy = one("theurgy", false);
        assert!(from_theurgy.test_item_facts(&shard, &|_, _| false));
        assert!(!from_theurgy.test_item_facts(&stone, &|_, _| false));
        let from_minecraft = one("minecraft", false);
        assert!(from_minecraft.test_item_facts(&stone, &|_, _| false));
        assert!(!from_minecraft.test_item_facts(&shard, &|_, _| false));
        let not_theurgy = one("theurgy", true);
        assert!(!not_theurgy.test_item_facts(&shard, &|_, _| false));
        assert!(not_theurgy.test_item_facts(&stone, &|_, _| false));
        assert!(
            !one("botania", false).test_item_facts(&shard, &|_, _| false),
            "a mod id matching no namespace passes nothing"
        );
        assert_eq!(
            from_theurgy.summary(),
            "attribute accept_or [added_by[theurgy]]"
        );
        assert_eq!(
            one("theurgy", true).summary(),
            "attribute accept_or [!added_by[theurgy]]"
        );
    }

    /// The menu derives a reference stack's attributes with the creator-mod
    /// attribute first: for a plain mercury shard that one row is the whole
    /// list, so the brief's `ctl click-slot` into ghost slot 0 then Add makes
    /// exactly `attribute accept_or [added_by[theurgy]]` - the summary the
    /// harness parses.
    #[test]
    fn the_menu_derives_the_reference_items_attributes() {
        let shard = StackFacts {
            item: "theurgy:mercury_shard".to_owned(),
            max_stack_size: 64,
            ..StackFacts::default()
        };
        let derived = derive_tests(&shard, &[]);
        assert_eq!(
            derived,
            vec![AttributeTest {
                kind: AttributeKind::AddedBy("theurgy".to_owned()),
                inverted: false,
            }]
        );
        let filter = AppliedFilter::Attribute {
            tests: derived,
            mode: AttributeMode::AcceptOr,
        };
        assert_eq!(filter.summary(), "attribute accept_or [added_by[theurgy]]");
        let stone = StackFacts {
            item: "minecraft:stone".to_owned(),
            max_stack_size: 64,
            ..StackFacts::default()
        };
        assert_eq!(
            derive_tests(&stone, &[])[0].kind,
            AttributeKind::AddedBy("minecraft".to_owned())
        );
    }

    /// The derivation lists the other classes too, in the port's row order:
    /// standard traits that apply, carried enchantments, the effective name
    /// and the item's tags (each as a non-inverted test).
    #[test]
    fn the_menu_derivation_lists_traits_enchantments_name_and_tags() {
        let mut rich = facts();
        rich.item = "minecraft:diamond_sword".to_owned();
        rich.enchantments = vec![("minecraft:sharpness".to_owned(), 2)];
        rich.name = "Sharp".to_owned();
        let derived = derive_tests(&rich, &["minecraft:swords".to_owned()]);
        assert_eq!(
            derived[0].kind,
            AttributeKind::AddedBy("minecraft".to_owned())
        );
        let has = |kind: AttributeKind| {
            derived
                .iter()
                .any(|test| test.kind == kind && !test.inverted)
        };
        assert!(has(AttributeKind::Enchant(
            "minecraft:sharpness".to_owned()
        )));
        assert!(has(AttributeKind::Name("Sharp".to_owned())));
        assert!(has(AttributeKind::InTag("minecraft:swords".to_owned())));
        // A damaged stack contributes its damaged traits.
        let mut hurt = facts();
        hurt.damaged = true;
        hurt.damage = 10;
        assert!(
            derive_tests(&hurt, &[])
                .iter()
                .any(|test| test.kind == AttributeKind::Standard(StandardTrait::Damaged))
        );
    }

    /// Add refuses an attribute the filter already carries, inverting included.
    #[test]
    fn adding_a_test_refuses_duplicates() {
        let mut tests = Vec::new();
        let test = AttributeTest {
            kind: AttributeKind::AddedBy("theurgy".to_owned()),
            inverted: false,
        };
        assert!(add_test(&mut tests, &test));
        assert!(!add_test(&mut tests, &test));
        let inverted = AttributeTest {
            inverted: true,
            ..test
        };
        assert!(add_test(&mut tests, &inverted));
        assert_eq!(tests.len(), 2);
    }

    /// A ghost slot keeps a one-count copy of the cursor and never takes it;
    /// an empty cursor clears it.
    #[test]
    fn a_ghost_slot_keeps_a_copy_and_never_takes_the_cursor() {
        let carried = MenuStack {
            item: "theurgy:mercury_shard".to_owned(),
            count: 5,
        };
        assert_eq!(
            ghost_click(Some(&carried)),
            Some(MenuStack {
                item: "theurgy:mercury_shard".to_owned(),
                count: 1,
            })
        );
        assert_eq!(ghost_click(None), None);
    }

    /// A pickup click takes, places, merges up to the cap or swaps, as vanilla.
    #[test]
    fn a_pickup_click_merges_swaps_or_takes_as_vanilla() {
        let shard = MenuStack {
            item: "theurgy:mercury_shard".to_owned(),
            count: 2,
        };
        let stone = MenuStack {
            item: "minecraft:stone".to_owned(),
            count: 5,
        };
        assert_eq!(
            pickup_plan(None, Some(&shard), 64),
            PickupPlan::MoveAll {
                from: PickupSide::Slot,
                to: PickupSide::Cursor,
            }
        );
        assert_eq!(
            pickup_plan(Some(&shard), None, 64),
            PickupPlan::MoveAll {
                from: PickupSide::Cursor,
                to: PickupSide::Slot,
            }
        );
        assert_eq!(
            pickup_plan(Some(&shard), Some(&stone), 64),
            PickupPlan::Swap
        );
        let almost = MenuStack {
            item: "theurgy:mercury_shard".to_owned(),
            count: 60,
        };
        assert_eq!(
            pickup_plan(Some(&almost), Some(&shard), 64),
            PickupPlan::Merge { amount: 2 }
        );
        assert_eq!(pickup_plan(None, None, 64), PickupPlan::Nothing);
    }

    /// A block click up to two ticks before an item use swallows it (the ctl's
    /// press and release are two packets); later ticks, other players, no
    /// record and a future record all open the menu.
    #[test]
    fn a_block_click_swallows_the_item_use_that_follows_it() {
        assert!(!use_item_opens_menu(Some((7, 100)), 7, 100));
        assert!(!use_item_opens_menu(Some((7, 100)), 7, 101));
        assert!(!use_item_opens_menu(Some((7, 100)), 7, 102));
        assert!(use_item_opens_menu(Some((7, 100)), 7, 103));
        assert!(use_item_opens_menu(Some((7, 100)), 8, 100));
        assert!(use_item_opens_menu(None, 7, 100));
        assert!(use_item_opens_menu(Some((7, 101)), 7, 100));
    }

    /// The three mode buttons map to the three modes in order (upstream's
    /// `AttributeFilterScreen` buttons) and the active one is marked: its
    /// count is two, the others one.
    #[test]
    fn the_menu_mode_buttons_set_the_three_modes() {
        assert_eq!(mode_click(MENU_MODE_OR_SLOT), Some(AttributeMode::AcceptOr));
        assert_eq!(
            mode_click(MENU_MODE_AND_SLOT),
            Some(AttributeMode::AcceptAnd)
        );
        assert_eq!(
            mode_click(MENU_MODE_DENY_SLOT),
            Some(AttributeMode::DenyList)
        );
        assert_eq!(mode_click(MENU_CLEAR_SLOT), None);
        assert_eq!(mode_click(MENU_ATTRIBUTE_FIRST), None);
        assert_eq!(mode_button_counts(AttributeMode::AcceptOr), [2, 1, 1]);
        assert_eq!(mode_button_counts(AttributeMode::AcceptAnd), [1, 2, 1]);
        assert_eq!(mode_button_counts(AttributeMode::DenyList), [1, 1, 2]);
    }

    /// The list filter menu's four option buttons set its two flags: the
    /// accept/deny pair and the respect/ignore pair, the active button of each
    /// pair marked by a count of two (the upstream indicator).
    #[test]
    fn the_list_menu_buttons_set_deny_and_respect() {
        assert_eq!(
            list_button_click(LIST_ACCEPT_SLOT),
            Some(ListButton::Accept)
        );
        assert_eq!(list_button_click(LIST_DENY_SLOT), Some(ListButton::Deny));
        assert_eq!(
            list_button_click(LIST_RESPECT_SLOT),
            Some(ListButton::Respect)
        );
        assert_eq!(
            list_button_click(LIST_IGNORE_SLOT),
            Some(ListButton::Ignore)
        );
        assert_eq!(list_button_click(LIST_GHOST_FIRST), None);
        assert_eq!(list_button_counts(false, false), [2, 1, 1, 2]);
        assert_eq!(list_button_counts(true, false), [1, 2, 1, 2]);
        assert_eq!(list_button_counts(false, true), [2, 1, 2, 1]);
        assert_eq!(list_button_counts(true, true), [1, 2, 2, 1]);
    }

    /// A ghost slot keeps the cursor's entry (its data fingerprint included)
    /// and an empty cursor clears it; a shift-click fills the first empty slot
    /// but refuses a duplicate (upstream disallows repeats) and a 19th entry.
    #[test]
    fn the_list_ghost_inventory_keeps_inserts_and_caps() {
        let stone = entry("minecraft:stone");
        assert_eq!(ghost_entry(None), None);
        assert_eq!(ghost_entry(Some(&stone)), Some(stone.clone()));
        let mut ghost: [Option<FilterEntry>; MAX_ENTRIES] = std::array::from_fn(|_| None);
        assert_eq!(list_quick_insert(&ghost, &stone), Some(0));
        ghost[0] = Some(stone.clone());
        assert_eq!(list_quick_insert(&ghost, &stone), None, "no repeats");
        let mut marked = entry("minecraft:stone");
        marked.data = "marked".to_owned();
        assert_eq!(list_quick_insert(&ghost, &marked), Some(1));
        for (index, slot) in ghost.iter_mut().enumerate().skip(1) {
            *slot = Some(entry(&format!("minecraft:item{index}")));
        }
        assert_eq!(
            list_quick_insert(&ghost, &entry("minecraft:dirt")),
            None,
            "full"
        );
    }

    /// The menu saves its ghost inventory as the filter's entries in slot
    /// order, so the summary the harness parses is upstream's own words.
    #[test]
    fn the_list_menu_saves_the_harness_summary() {
        let mut ghost: [Option<FilterEntry>; MAX_ENTRIES] = std::array::from_fn(|_| None);
        ghost[2] = Some(entry("minecraft:stone"));
        ghost[0] = Some(entry("minecraft:dirt"));
        assert_eq!(
            list_saved(&ghost),
            vec![entry("minecraft:dirt"), entry("minecraft:stone")]
        );
        let filter = list(list_saved(&ghost), true, false);
        assert_eq!(
            filter.summary(),
            "list deny [minecraft:dirt, minecraft:stone]"
        );
    }
}
