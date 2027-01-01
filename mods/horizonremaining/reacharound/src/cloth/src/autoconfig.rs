//! `me.shedaniel.autoconfig` (screen side): `AutoConfigClient.getConfigScreen`, i.e.
//! `gui/ConfigScreenProvider`, `gui/DefaultGuiProviders` and `gui/DefaultGuiTransformers`.
//!
//! Java reads the config class by reflection; here the mod lists the class's fields in their
//! declared order as [`Field`]s, with the annotations as methods. Loading and saving the file stay
//! with the mod (its serializer), which gets the whole config back when Save is pressed.
//!
//! Not translated (no mod of the player's uses them): int/long/float/double lists, lists of
//! objects, `Comment`, category backgrounds.

use std::cell::RefCell;
use std::rc::Rc;

use mod_api::{ClientHost, Text};

use crate::builder::ConfigBuilder;
use crate::containers::{StringList, SubCategory, TextDescription};
use crate::dropdown::Dropdown;
use crate::entries::{BooleanToggle, ConfigEntry, IntSlider, LongSlider, Selector, TextField};
use crate::screen::ClothScreen;

pub type Entries = Vec<Box<dyn ConfigEntry>>;
type Get<C, T> = Box<dyn Fn(&C) -> T>;
type Set<C, T> = Rc<dyn Fn(&mut C, T)>;
/// A mod's own `GuiProvider`: the option's translation key, the live config and the defaults.
type Provider<C> = Box<dyn FnOnce(&str, &Rc<RefCell<C>>, &C) -> Entries>;

enum Kind<C> {
    Bool(Get<C, bool>, Set<C, bool>),
    IntSlider(Get<C, i32>, Set<C, i32>, i32, i32),
    LongSlider(Get<C, i64>, Set<C, i64>, i64, i64),
    Int(Get<C, i32>, Set<C, i32>),
    Float(Get<C, f32>, Set<C, f32>),
    Double(Get<C, f64>, Set<C, f64>),
    Str(Get<C, String>, Set<C, String>),
    Color(Get<C, i32>, Set<C, i32>, bool),
    StrList(Get<C, Vec<String>>, Set<C, Vec<String>>),
    /// An enum as the index of its constant in `names` (their `toString`s); `true` for
    /// `EnumHandler(option = BUTTON)`.
    Enum(Get<C, usize>, Set<C, usize>, &'static [&'static str], bool),
    /// `CollapsibleObject` (`startExpanded`) and `TransitiveObject` (`None`).
    Object(Vec<Field<C>>, Option<bool>),
    Custom(Provider<C>),
}

/// One field of the config class.
pub struct Field<C> {
    name: &'static str,
    kind: Kind<C>,
    category: &'static str,
    /// `ConfigEntry.Gui.Tooltip(count)`; `Some(0)` is `NoTooltip`.
    tooltip: Option<u32>,
    prefix_text: bool,
    requires_restart: bool,
}

macro_rules! constructors {
    ($($fn:ident => $variant:ident($t:ty)),* $(,)?) => {$(
        pub fn $fn(name: &'static str, get: impl Fn(&C) -> $t + 'static, set: impl Fn(&mut C, $t) + 'static) -> Self {
            Self::of(name, Kind::$variant(Box::new(get), Rc::new(set)))
        }
    )*};
}

impl<C: 'static> Field<C> {
    fn of(name: &'static str, kind: Kind<C>) -> Self {
        Field { name, kind, category: "default", tooltip: None, prefix_text: false, requires_restart: false }
    }
    constructors!(
        boolean => Bool(bool),
        int => Int(i32),
        float => Float(f32),
        double => Double(f64),
        string => Str(String),
        string_list => StrList(Vec<String>),
    );
    /// `BoundedDiscrete` on an int.
    pub fn int_slider(
        name: &'static str,
        min: i32,
        max: i32,
        get: impl Fn(&C) -> i32 + 'static,
        set: impl Fn(&mut C, i32) + 'static,
    ) -> Self {
        Self::of(name, Kind::IntSlider(Box::new(get), Rc::new(set), min, max))
    }
    /// `BoundedDiscrete` on a long.
    pub fn long_slider(
        name: &'static str,
        min: i64,
        max: i64,
        get: impl Fn(&C) -> i64 + 'static,
        set: impl Fn(&mut C, i64) + 'static,
    ) -> Self {
        Self::of(name, Kind::LongSlider(Box::new(get), Rc::new(set), min, max))
    }
    /// `ColorPicker(allowAlpha)`.
    pub fn color(
        name: &'static str,
        allow_alpha: bool,
        get: impl Fn(&C) -> i32 + 'static,
        set: impl Fn(&mut C, i32) + 'static,
    ) -> Self {
        Self::of(name, Kind::Color(Box::new(get), Rc::new(set), allow_alpha))
    }
    /// An enum: a dropdown, or a cycling button with [`Self::as_button`].
    pub fn enumeration(
        name: &'static str,
        names: &'static [&'static str],
        get: impl Fn(&C) -> usize + 'static,
        set: impl Fn(&mut C, usize) + 'static,
    ) -> Self {
        Self::of(name, Kind::Enum(Box::new(get), Rc::new(set), names, false))
    }
    /// `EnumHandler(option = EnumDisplayOption.BUTTON)`.
    pub fn as_button(mut self) -> Self {
        if let Kind::Enum(_, _, _, button) = &mut self.kind {
            *button = true;
        }
        self
    }
    /// `CollapsibleObject`.
    pub fn collapsible(name: &'static str, start_expanded: bool, fields: Vec<Field<C>>) -> Self {
        Self::of(name, Kind::Object(fields, Some(start_expanded)))
    }
    /// `TransitiveObject`.
    pub fn transitive(name: &'static str, fields: Vec<Field<C>>) -> Self {
        Self::of(name, Kind::Object(fields, None))
    }
    /// A field whose entries a `registerPredicateProvider` of the mod's makes.
    pub fn custom(name: &'static str, provider: impl FnOnce(&str, &Rc<RefCell<C>>, &C) -> Entries + 'static) -> Self {
        Self::of(name, Kind::Custom(Box::new(provider)))
    }
    pub fn category(mut self, category: &'static str) -> Self {
        self.category = category;
        self
    }
    /// `ConfigEntry.Gui.Tooltip(count = n)`.
    pub fn tooltip(mut self, count: u32) -> Self {
        self.tooltip = Some(count);
        self
    }
    pub fn prefix_text(mut self) -> Self {
        self.prefix_text = true;
        self
    }
    pub fn requires_restart(mut self) -> Self {
        self.requires_restart = true;
        self
    }

    /// `getAndTransform`: the provider's entries, then the annotations' transformers.
    fn entries(self, i18n: &str, config: &Rc<RefCell<C>>, defaults: &C) -> Entries {
        let key = format!("{i18n}.{}", self.name);
        let name = Text::translate(key.clone(), vec![]);
        macro_rules! saver {
            ($set:expr) => {{
                let (config, set) = (config.clone(), $set);
                move |v| set(&mut config.borrow_mut(), v)
            }};
        }
        fn one(entry: impl ConfigEntry + 'static) -> Entries {
            vec![Box::new(entry)]
        }
        let now = config.borrow();
        let mut entries: Entries = match self.kind {
            Kind::Bool(get, set) => one(BooleanToggle::new(name, get(&now))
                .set_default_value(get(defaults))
                .set_save_consumer(saver!(set))),
            Kind::IntSlider(get, set, min, max) => one(IntSlider::new(name, get(&now), min, max)
                .set_default_value(get(defaults))
                .set_save_consumer(saver!(set))),
            Kind::LongSlider(get, set, min, max) => one(LongSlider::new(name, get(&now), min, max)
                .set_default_value(get(defaults))
                .set_save_consumer(saver!(set))),
            Kind::Int(get, set) => {
                one(TextField::int(name, get(&now)).set_default_int(get(defaults)).save_int(saver!(set)))
            }
            Kind::Float(get, set) => {
                one(TextField::float(name, get(&now)).set_default_float(get(defaults)).save_float(saver!(set)))
            }
            Kind::Double(get, set) => {
                one(TextField::double(name, get(&now)).set_default_double(get(defaults)).save_double(saver!(set)))
            }
            Kind::Str(get, set) => {
                one(TextField::string(name, &get(&now)).set_default_str(&get(defaults)).save_str(saver!(set)))
            }
            Kind::Color(get, set, alpha) => {
                let field = if alpha { TextField::alpha_color(name, get(&now)) } else { TextField::color(name, get(&now)) };
                one(field.set_default_color(get(defaults)).save_color(saver!(set)))
            }
            Kind::StrList(get, set) => one(StringList::new(name, &get(&now))
                .set_default_value(get(defaults))
                .set_save_consumer(saver!(set))),
            Kind::Enum(get, set, names, button) => {
                let values: Vec<usize> = (0..names.len()).collect();
                let label = move |i: &usize| Text::translate(names[*i], vec![]);
                if button {
                    one(Selector::new(name, values, get(&now), label)
                        .set_default_value(get(defaults))
                        .set_save_consumer(saver!(set)))
                } else {
                    // Java matches the typed text against the names as shown; with untranslated
                    // constants that is the constant's own name.
                    let parse = move |s: &str| names.iter().position(|n| *n == s);
                    one(Dropdown::new(name, get(&now), parse, label, values)
                        .set_default_value(get(defaults))
                        .set_save_consumer(saver!(set)))
                }
            }
            Kind::Object(fields, collapsible) => {
                drop(now);
                let children: Entries = fields.into_iter().flat_map(|f| f.entries(&key, config, defaults)).collect();
                match collapsible {
                    Some(expanded) => one(SubCategory::new(name).with_boxed(children).set_expanded(expanded)),
                    None => children,
                }
            }
            Kind::Custom(provider) => {
                drop(now);
                provider(&key, config, defaults)
            }
        };
        if let Some(count) = self.tooltip {
            let lines: Vec<Text> = match count {
                0 => Vec::new(),
                1 => vec![Text::translate(format!("{key}.@Tooltip"), vec![])],
                n => (0..n).map(|i| Text::translate(format!("{key}.@Tooltip[{i}]"), vec![])).collect(),
            };
            for entry in entries.iter_mut().filter(|e| e.takes_annotation_tooltips()) {
                entry.base_mut().tooltip = lines.clone();
            }
        }
        if self.requires_restart {
            entries.iter_mut().for_each(|e| e.base_mut().requires_restart = true);
        }
        if self.prefix_text {
            let text = TextDescription::new(Text::translate(format!("{key}.@PrefixText"), vec![]))
                .append_search_tags(self.name.split(' ').map(str::to_lowercase));
            entries.insert(0, Box::new(text));
        }
        entries
    }
}

/// `ConfigScreenProvider.get` for `@Config(name = name)`: title `text.autoconfig.<name>.title`,
/// one tab per category, options `text.autoconfig.<name>.option.<field>`. `save` is
/// `ConfigManager.save`, run after every entry has written its value into `config`.
pub fn screen<C: 'static>(
    name: &str,
    config: Rc<RefCell<C>>,
    defaults: &C,
    fields: Vec<Field<C>>,
    mut save: impl FnMut(&C, &mut dyn ClientHost) + 'static,
) -> ClothScreen {
    let base = format!("text.autoconfig.{name}");
    let mut builder = ConfigBuilder::create(Text::translate(format!("{base}.title"), vec![]));
    let saved = config.clone();
    builder.set_saving_runnable(move |host| save(&saved.borrow(), host));
    let options = format!("{base}.option");
    for field in fields {
        let category = builder.get_or_create_category(Text::translate(format!("{base}.category.{}", field.category), vec![]));
        for entry in field.entries(&options, &config, defaults) {
            builder.category(category).entries.push(entry);
        }
    }
    builder.build()
}
