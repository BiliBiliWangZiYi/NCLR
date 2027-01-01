//! `impl/memory/metadata`: a memory bank's settings and their codec.
use crate::json::J;
use crate::util::{lit, tr, tr_with};
use crate::{item, nbt};
use mod_api::*;

/// An `optionalFieldOf` value: absent keeps the default, and a wrong one fails the whole codec.
trait Field: Sized {
    fn save(&self) -> J;
    fn load(j: &J) -> Option<Self>;
}
impl Field for bool {
    fn save(&self) -> J {
        J::Bool(*self)
    }
    fn load(j: &J) -> Option<Self> {
        j.bool()
    }
}

macro_rules! choices {
    ($($(#[$doc:meta])* $name:ident { $($variant:ident $text:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant,)* }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];
            /// `Enum.name`.
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $text,)* }
            }
        }
        impl Field for $name {
            fn save(&self) -> J {
                J::s(self.name())
            }
            fn load(j: &J) -> Option<Self> {
                let s = j.str()?;
                Self::ALL.iter().copied().find(|v| v.name() == s)
            }
        }
    )*};
}

macro_rules! settings {
    ($($(#[$doc:meta])* $name:ident { $($field:ident $key:literal: $ty:ty = $default:expr,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $(pub $field: $ty,)* }
        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
        impl Field for $name {
            fn save(&self) -> J {
                J::Obj(vec![$(($key.to_owned(), self.$field.save()),)*])
            }
            fn load(j: &J) -> Option<Self> {
                j.obj()?;
                let mut out = Self::default();
                $(if let Some(v) = j.get($key) {
                    out.$field = Field::load(v)?;
                })*
                Some(out)
            }
        }
    )*};
}

choices! {
    NameFilterMode { NoFilter "NO_FILTER", Ascii "ASCII", BasicUnicode "BASIC_UNICODE", }
    /// `NameRenderMode`.
    NameRenderMode { Full "FULL", HoveredOnly "HOVERED_ONLY", Disabled "DISABLED", }
    RememberedContainers { All "ALL", Common "COMMON", }
    AutoAddPlacedBlocks { Yes "YES", ShulkerBoxesOnly "SHULKER_BOXES_ONLY", No "NO", }
    LifetimeCountMode { RealTime "REAL_TIME", WorldTime "WORLD_TIME", LoadedTime "LOADED_TIME", }
    MemoryLifetime {
        TenSeconds "TEN_SECONDS", FiveMinutes "FIVE_MINUTES", TwentyMinutes "TWENTY_MINUTES",
        FortyMinutes "FORTY_MINUTES", OneHour "ONE_HOUR", TwoHours "TWO_HOURS", FourHours "FOUR_HOURS",
        SixHours "SIX_HOURS", TwelveHours "TWELVE_HOURS", OneDay "ONE_DAY", TwoDays "TWO_DAYS",
        FiveDays "FIVE_DAYS", SevenDays "SEVEN_DAYS", Never "NEVER",
    }
    StackMergeMode { All "ALL", WithinContainers "WITHIN_CONTAINERS", Never "NEVER", }
}

settings! {
    CompatibilitySettings {
        name_filter_mode "nameFilterMode": NameFilterMode = NameFilterMode::NoFilter,
        name_render_mode "nameRenderMode": NameRenderMode = NameRenderMode::Full,
    }
    FilteringSettings {
        manual_mode "manualMode": bool = false,
        only_remember_named "onlyRememberNamed": bool = false,
        remembered_containers "rememberedContainers": RememberedContainers = RememberedContainers::All,
        remember_ender_chests "rememberEnderChests": bool = true,
        auto_add_placed_blocks "autoAddPlacedBlocks": AutoAddPlacedBlocks = AutoAddPlacedBlocks::ShulkerBoxesOnly,
    }
    IntegritySettings {
        remove_on_player_block_break "removeOnPlayerBlockBreak": bool = true,
        check_periodically_for_missing_blocks "checkPeriodicallyForMissingBlocks": bool = true,
        memory_lifetime "memoryLifetime": MemoryLifetime = MemoryLifetime::TwelveHours,
        preserve_named "preserveNamed": bool = true,
        lifetime_count_mode "lifetimeCountMode": LifetimeCountMode = LifetimeCountMode::LoadedTime,
    }
    SearchSettings {
        item_list_range "itemListRange": Range = Range(256),
        search_range "searchRange": Range = Range(256),
        stack_merge_mode "stackMergeMode": StackMergeMode = StackMergeMode::All,
        unpack_nested "unpackNested": bool = true,
    }
}

const BANK: &str = "chesttracker.gui.editMemoryBank";

impl NameFilterMode {
    fn key(self) -> &'static str {
        match self {
            Self::NoFilter => "none",
            Self::Ascii => "ascii",
            Self::BasicUnicode => "basicUnicode",
        }
    }
    pub fn label(self) -> Text {
        tr(&format!("{BANK}.compatibility.nameFilterMode.{}", self.key()))
    }
    pub fn tooltip(self) -> Text {
        tr(&format!("{BANK}.compatibility.nameFilterMode.{}.tooltip", self.key()))
    }
    /// `filterRegex`: each run of one style without the characters above the limit.
    pub fn filter(self, h: &dyn Host, text: &Text) -> Text {
        let limit = match self {
            Self::NoFilter => return text.clone(),
            Self::Ascii => '\u{7F}',
            Self::BasicUnicode => '\u{33FF}',
        };
        let mut base = lit("");
        for (run, style) in crate::text::runs(h, text) {
            let kept: String = run.chars().filter(|c| *c <= limit).collect();
            if !kept.trim().is_empty() {
                let mut part = lit(kept);
                part.style = style;
                base.children.push(part);
            }
        }
        base
    }
}

fn is_shulker(h: &dyn Host, state: BlockState) -> bool {
    let key = h.block_key(&crate::util::block_id(h, state));
    key.and_then(|k| h.block_in_tag(k, "minecraft:shulker_boxes")) == Some(true)
}

impl RememberedContainers {
    pub fn test(self, h: &dyn Host, state: BlockState) -> bool {
        let block = crate::util::block_id(h, state);
        self == Self::All
            || block == "minecraft:ender_chest"
            || block == "minecraft:barrel"
            || crate::util::is_chest(h, state)
            || is_shulker(h, state)
    }
    fn key(self) -> &'static str {
        if self == Self::All { "all" } else { "common" }
    }
    pub fn label(self) -> Text {
        tr(&format!("{BANK}.filtering.rememberedContainers.{}", self.key()))
    }
    pub fn tooltip(self) -> Text {
        tr(&format!("{BANK}.filtering.rememberedContainers.{}.tooltip", self.key()))
    }
}

impl AutoAddPlacedBlocks {
    pub fn test(self, h: &dyn Host, state: BlockState) -> bool {
        match self {
            Self::Yes => true,
            Self::ShulkerBoxesOnly => is_shulker(h, state),
            Self::No => false,
        }
    }
    pub fn label(self) -> Text {
        let key = match self {
            Self::Yes => "yes",
            Self::ShulkerBoxesOnly => "shulkerBoxesOnly",
            Self::No => "no",
        };
        tr(&format!("{BANK}.filtering.autoAddPlacedBlocks.{key}"))
    }
}

impl NameRenderMode {
    fn key(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::HoveredOnly => "hoveredOnly",
            Self::Disabled => "disabled",
        }
    }
    pub fn label(self) -> Text {
        tr(&format!("{BANK}.compatibility.nameRenderMode.{}", self.key()))
    }
    pub fn tooltip(self) -> Text {
        tr(&format!("{BANK}.compatibility.nameRenderMode.{}.tooltip", self.key()))
    }
}

impl LifetimeCountMode {
    pub fn label(self) -> Text {
        let key = match self {
            Self::RealTime => "realTime",
            Self::WorldTime => "worldTime",
            Self::LoadedTime => "loadedTime",
        };
        tr(&format!("{BANK}.integrity.lifetimeCountMode.{key}"))
    }
}

impl StackMergeMode {
    pub fn label(self) -> Text {
        let key = match self {
            Self::All => "all",
            Self::WithinContainers => "withinContainers",
            Self::Never => "never",
        };
        tr(&format!("{BANK}.search.stackMergeMode.{key}"))
    }
}

impl MemoryLifetime {
    /// `seconds`; the twenty and forty minutes ones are fifteen and thirty, as in Java.
    pub fn seconds(self) -> Option<i64> {
        const HOUR: i64 = 3600;
        Some(match self {
            Self::TenSeconds => 10,
            Self::FiveMinutes => 60 * 5,
            Self::TwentyMinutes => 60 * 15,
            Self::FortyMinutes => 60 * 30,
            Self::OneHour => HOUR,
            Self::TwoHours => HOUR * 2,
            Self::FourHours => HOUR * 4,
            Self::SixHours => HOUR * 6,
            Self::TwelveHours => HOUR * 12,
            Self::OneDay => HOUR * 24,
            Self::TwoDays => HOUR * 24 * 2,
            Self::FiveDays => HOUR * 24 * 5,
            Self::SevenDays => HOUR * 24 * 7,
            Self::Never => return None,
        })
    }
    pub fn label(self) -> Text {
        let n = |unit: &str, n: i64| tr_with(&format!("chesttracker.generic.{unit}"), [lit(n.to_string())]);
        let hours = |v: i64| if v == 1 { tr("chesttracker.generic.hour") } else { n("hours", v) };
        let days = |v: i64| if v == 1 { tr("chesttracker.generic.day") } else { n("days", v) };
        let value = match self.seconds() {
            None => tr(&format!("{BANK}.integrity.memoryLifetime.never")),
            Some(s) if s < 60 => n("seconds", s),
            Some(s) if s < 3600 => n("minutes", s / 60),
            Some(s) if s < 86400 => hours(s / 3600),
            Some(s) => days(s / 86400),
        };
        tr_with("options.generic_value", [tr(&format!("{BANK}.integrity.memoryLifetime")), value])
    }
}

/// A search range: 4 to 1024, or "infinite", `Integer.MAX_VALUE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range(pub i32);
impl Range {
    pub const INFINITE: Self = Self(i32::MAX);
}
impl Field for Range {
    fn save(&self) -> J {
        if *self == Self::INFINITE { J::s("infinite") } else { J::int(self.0) }
    }
    fn load(j: &J) -> Option<Self> {
        if j.str() == Some("infinite") {
            return Some(Self::INFINITE);
        }
        j.i32().filter(|v| (4..=1024).contains(v)).map(Self)
    }
}

/// `SEARCH_RANGES`, and without the last one `SEARCH_RANGES_NO_INFINITE`.
pub fn search_ranges(with_infinite: bool) -> Vec<i32> {
    let steps = [(4, 16, 1), (16, 32, 2), (32, 64, 4), (64, 128, 8), (128, 256, 16), (256, 512, 32), (512, 1024, 64)];
    let mut out: Vec<i32> = steps.into_iter().flat_map(|(from, to, step)| (from..to).step_by(step)).collect();
    out.push(1024);
    if with_infinite {
        out.push(i32::MAX);
    }
    out
}

/// `MemoryKeyIcon`.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyIcon {
    pub id: String,
    pub icon: ItemStack,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisualSettings {
    pub icons: Vec<KeyIcon>,
    pub use_default_icon_order: bool,
}
impl Default for VisualSettings {
    fn default() -> Self {
        Self { icons: Vec::new(), use_default_icon_order: true }
    }
}

impl VisualSettings {
    pub fn key_order(&self) -> Vec<String> {
        self.icons.iter().map(|i| i.id.clone()).collect()
    }
    pub fn move_icon(&mut self, from: usize, to: usize) {
        let icon = self.icons.remove(from);
        self.icons.insert(to, icon);
        self.use_default_icon_order = false;
    }
    pub fn get_or_create_icon(&mut self, h: &dyn Host, key: &str) -> Option<ItemStack> {
        if let Some(icon) = self.icons.iter().find(|i| i.id == key) {
            return Some(icon.icon.clone());
        }
        let default = crate::providers::icons().into_iter().find(|i| i.0 == key).map(|i| i.1);
        // `GuiConstants.UNKNOWN_ICON`.
        let icon = item::of(h, default.unwrap_or("minecraft:crafting_table"))?;
        self.icons.push(KeyIcon { id: key.to_owned(), icon: icon.clone() });
        self.reorder_if_necessary();
        Some(icon)
    }
    pub fn set_icon(&mut self, key: &str, icon: ItemStack) {
        match self.icons.iter_mut().find(|i| i.id == key) {
            Some(old) => old.icon = icon,
            None => self.icons.push(KeyIcon { id: key.to_owned(), icon }),
        }
        self.reorder_if_necessary();
    }
    pub fn remove_icon(&mut self, key: &str) {
        if let Some(i) = self.icons.iter().position(|i| i.id == key) {
            self.icons.remove(i);
        }
    }
    /// `reorderIfNecessary`, with `Misc.bringToFront`.
    pub fn reorder_if_necessary(&mut self) {
        if !self.use_default_icon_order || crate::providers::current().is_none() {
            return;
        }
        let head = crate::providers::icons();
        self.icons.sort_by_key(|i| head.iter().position(|d| d.0 == i.id).unwrap_or(usize::MAX));
    }

    fn save(&self, h: &dyn Host) -> J {
        let icon = |i: &KeyIcon| {
            let json = h.item_to_json(Some(&i.icon)).ok().and_then(|s| J::parse(&s).ok());
            let nbt = || Some(crate::memory::plain(&nbt::Tag::Compound(item::compound_from_api(&i.icon.to_nbt(h)?))));
            let ordered = |j: J| if let J::Obj(o) = j { J::Obj(crate::memory::in_codec_order(o)) } else { j };
            let icon = json.or_else(nbt).map(ordered).unwrap_or_else(|| J::s(item::id(h, &i.icon)));
            J::Obj(vec![("id".into(), J::s(i.id.as_str())), ("icon".into(), icon)])
        };
        J::Obj(vec![
            ("icons".into(), J::Arr(self.icons.iter().map(icon).collect())),
            ("useDefaultIconOrder".into(), J::Bool(self.use_default_icon_order)),
        ])
    }
    fn load(h: &dyn Host, j: &J) -> Option<Self> {
        j.obj()?;
        let mut out = Self::default();
        if let Some(icons) = j.get("icons") {
            let one = |i: &J| Some(KeyIcon { id: i.get("id")?.str()?.to_owned(), icon: load_icon(h, i.get("icon")?)? });
            out.icons = icons.arr()?.iter().map(one).collect::<Option<_>>()?;
        }
        if let Some(v) = j.get("useDefaultIconOrder") {
            out.use_default_icon_order = v.bool()?;
        }
        Some(out)
    }
}

/// `ItemStack.CODEC`, else the older `ITEM_STACK_IGNORE_COUNT`.
fn load_icon(h: &dyn Host, j: &J) -> Option<ItemStack> {
    if let Some(id) = j.str() {
        return item::of(h, id);
    }
    if let Some(patch) = j.get("patch") {
        let j = J::Obj(vec![("id".into(), j.get("id")?.clone()), ("components".into(), patch.clone())]);
        return h.item_from_json(&j.compact()).ok()?;
    }
    h.item_from_json(&j.compact()).ok()?
}

#[derive(Clone, Debug, PartialEq)]
pub struct Metadata {
    pub name: Option<String>,
    /// `Instant`: seconds since 1970 and nanoseconds.
    pub last_modified: Instant,
    pub loaded_time: i64,
    pub uses_global_defaults: bool,
    pub compatibility: CompatibilitySettings,
    pub filtering: FilteringSettings,
    pub integrity: IntegritySettings,
    pub search: SearchSettings,
    pub visual: VisualSettings,
}

pub use crate::time::Instant;

impl Metadata {
    /// `blank`.
    pub fn blank() -> Self {
        Self {
            name: None,
            last_modified: Instant::now(),
            loaded_time: 0,
            uses_global_defaults: false,
            compatibility: Default::default(),
            filtering: Default::default(),
            integrity: Default::default(),
            search: Default::default(),
            visual: Default::default(),
        }
    }
    pub fn from_defaults(name: Option<String>, defaults: &Self, uses_global_defaults: bool) -> Self {
        Self { name, last_modified: Instant::now(), loaded_time: 0, uses_global_defaults, ..defaults.clone() }
    }
    pub fn copy_as_defaults(&self) -> Self {
        Self::from_defaults(None, self, false)
    }
    pub fn copy_with_settings_from(&self, source: &Self) -> Self {
        Self {
            name: self.name.clone(),
            last_modified: self.last_modified,
            loaded_time: self.loaded_time,
            uses_global_defaults: self.uses_global_defaults,
            ..source.clone()
        }
    }

    /// `Metadata.CODEC`.
    pub fn save(&self, h: &dyn Host) -> J {
        let mut out: Vec<(String, J)> = Vec::new();
        out.extend(self.name.iter().map(|n| ("name".into(), J::s(n.as_str()))));
        out.push(("lastModified".into(), J::s(self.last_modified.to_string())));
        out.push(("loadedTime".into(), J::Num(self.loaded_time.to_string())));
        out.push(("usesGlobalDefaults".into(), J::Bool(self.uses_global_defaults)));
        out.push(("compatibility".into(), self.compatibility.save()));
        out.push(("filtering".into(), self.filtering.save()));
        out.push(("integrity".into(), self.integrity.save()));
        out.push(("search".into(), self.search.save()));
        out.push(("visual".into(), self.visual.save(h)));
        J::Obj(out)
    }
    /// `None` where one of the values is of the wrong kind.
    pub fn load(h: &dyn Host, j: &J) -> Option<Self> {
        let mut out = Self::blank();
        out.loaded_time = match j.get("loadedTime")? {
            J::Num(n) => n.parse::<i64>().ok().or_else(|| n.parse::<f64>().ok().map(|v| v as i64))?,
            _ => return None,
        };
        if let Some(name) = j.get("name") {
            out.name = Some(name.str()?.to_owned());
        }
        if let Some(at) = j.get("lastModified") {
            out.last_modified = Instant::parse(at.str()?)?;
        }
        if let Some(v) = j.get("usesGlobalDefaults") {
            out.uses_global_defaults = v.bool()?;
        }
        if let Some(v) = j.get("compatibility") {
            out.compatibility = Field::load(v)?;
        }
        if let Some(v) = j.get("filtering") {
            out.filtering = Field::load(v)?;
        }
        if let Some(v) = j.get("integrity") {
            out.integrity = Field::load(v)?;
        }
        if let Some(v) = j.get("search") {
            out.search = Field::load(v)?;
        }
        if let Some(v) = j.get("visual") {
            out.visual = VisualSettings::load(h, v)?;
        }
        Some(out)
    }

    /// The codec over `NbtOps`, for `memory_bank_defaults.dat`.
    pub fn save_nbt(&self, h: &dyn Host) -> nbt::Compound {
        fn tag(key: &str, j: &J) -> nbt::Tag {
            match j {
                J::Null => nbt::Tag::Byte(0),
                J::Bool(v) => nbt::Tag::Byte((*v).into()),
                J::Num(n) if key == "loadedTime" => nbt::Tag::Long(n.parse().unwrap_or(0)),
                J::Num(n) => nbt::Tag::Int(n.parse().unwrap_or(0)),
                J::Str(s) => nbt::Tag::str(s.as_str()),
                J::Arr(a) => nbt::Tag::list(a.iter().map(|v| tag("", v)).collect()),
                J::Obj(o) => nbt::Tag::Compound(nbt::Compound(o.iter().map(|(k, v)| (k.clone(), tag(k, v))).collect())),
            }
        }
        let mut plain = self.clone();
        let icons = std::mem::take(&mut plain.visual.icons);
        let nbt::Tag::Compound(mut out) = tag("", &plain.save(h)) else { return nbt::Compound::new() };
        let icon = |i: &KeyIcon| {
            let mut c = nbt::Compound::new();
            c.put_str("id", i.id.as_str());
            let stack = i.icon.to_nbt(h).map(|c| item::compound_from_api(&c)).unwrap_or_default();
            c.put("icon", nbt::Tag::Compound(stack));
            nbt::Tag::Compound(c)
        };
        let mut visual = out.compound("visual");
        visual.put("icons", nbt::Tag::list(icons.iter().map(icon).collect()));
        out.put("visual", nbt::Tag::Compound(visual));
        out
    }
    pub fn load_nbt(h: &dyn Host, c: &nbt::Compound) -> Option<Self> {
        fn json(t: &nbt::Tag) -> J {
            match t {
                nbt::Tag::Byte(v) => J::Bool(*v != 0),
                nbt::Tag::String(s) => J::s(s.as_str()),
                nbt::Tag::Compound(c) => J::Obj(c.0.iter().map(|(k, v)| (k.clone(), json(v))).collect()),
                nbt::Tag::List(_, l) => J::Arr(l.iter().map(json).collect()),
                t => t.as_i64().map_or(J::Null, |v| J::Num(v.to_string())),
            }
        }
        let mut plain = c.clone();
        let mut visual = plain.compound("visual");
        let icons = visual.list("icons").to_vec();
        visual.0.retain(|e| e.0 != "icons");
        if plain.contains("visual") {
            plain.put("visual", nbt::Tag::Compound(visual));
        }
        let mut out = Self::load(h, &json(&nbt::Tag::Compound(plain)))?;
        for icon in &icons {
            let icon = icon.as_compound()?;
            let stack = match icon.get("icon")? {
                nbt::Tag::String(id) => item::of(h, id)?,
                nbt::Tag::Compound(c) => {
                    let mut c = c.clone();
                    if let Some(i) = c.0.iter().position(|e| e.0 == "patch") {
                        c.0[i].0 = "components".into();
                    }
                    ItemStack::from_nbt(h, &item::compound_to_api(&c))?
                }
                _ => return None,
            };
            out.visual.icons.push(KeyIcon { id: icon.get("id")?.as_str()?.to_owned(), icon: stack });
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let all = search_ranges(true);
        assert_eq!((all[0], all[12], all[13], all[all.len() - 2], all[all.len() - 1]), (4, 16, 18, 1024, i32::MAX));
        assert_eq!(Range::load(&J::int(3)), None);
        assert_eq!(Range::load(&J::s("infinite")), Some(Range::INFINITE));
    }
}
