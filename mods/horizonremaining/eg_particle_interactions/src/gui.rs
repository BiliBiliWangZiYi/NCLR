//! `YaclConfigScreenCreator` and `ConfigScreenHelper`: the settings screen, and the Config button
//! of the mod's entry in Options > Mods that opens it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, Flow, Identifier, Registrar, ScreenRenderPostEvent, SettingSpec, Text};
use yacl::api::{
    AnyOption, ConfigCategory, ConfigCategoryBuilder, Group, LabelOption, ListOption, OptionDescription, OptionGroup,
    YaclOption, YetAnotherConfigLib,
};
use yacl::controllers::{
    BlockList, BlockLocationController, BooleanController, EnumController, IntegerSliderController,
};
use yacl::gui::{ScreenOverrides, YaclScreen};

use crate::config::{self, Config};
use crate::{MODID, java_format_strings};

const PREFIX: &str = "eg_particle_interactions.config";

struct Screen;
impl ScreenOverrides for Screen {}

thread_local! {
    static SCREEN: RefCell<Option<YaclScreen>> = const { RefCell::new(None) };
    static SAVE_REQUESTED: Cell<bool> = const { Cell::new(false) };
}
/// The screen was opened from the mod's entry in Options > Mods, and closes back to it.
static OPENED_FROM_MODS: AtomicBool = AtomicBool::new(false);

pub fn opened_from_mods_page() {
    OPENED_FROM_MODS.store(true, Ordering::Release);
}

pub fn take_opened_from_mods_page() -> bool {
    OPENED_FROM_MODS.swap(false, Ordering::AcqRel)
}

/// The one setting that gives the mod's entry in Options > Mods its Config button.
pub fn register(r: &mut dyn Registrar) {
    if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", format!("{PREFIX}.title"), true)) {
        eprintln!("[{MODID}] failed to register the config button: {e:?}");
    }
}

fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen().as_deref() == Some(MODID)
}

/// Runs `f` on the open screen, which is made when first asked for.
fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen) -> R) -> Option<R> {
    if !is_open(host) {
        return None;
    }
    SCREEN.with_borrow_mut(|screen| {
        let screen = screen.get_or_insert_with(|| YaclScreen::new(create(host), Rc::new(Screen)));
        Some(f(screen))
    })
}

pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let mouse = event.screen.mouse;
    let in_world = host.local_player().is_some();
    with_screen(host, |s| {
        let ticks = event.draw.game_time_delta_ticks();
        s.render(host, event.draw, mouse, ticks, in_world);
    });
}

/// Hands the screen an input. The game never acts on it itself while the screen is open.
pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    match with_screen(host, f) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

pub fn tick(host: &dyn ClientHost) {
    if is_open(host) {
        with_screen(host, |s| s.tick(host));
    }
}

/// Writes the file after a save, and closes the screen that asked to be closed.
pub fn close_if_done(host: &mut dyn ClientHost) {
    if SAVE_REQUESTED.take() {
        config::save(host);
    }
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(YaclScreen::is_closed)) {
        SCREEN.set(None);
        host.mod_screen_close(MODID);
    }
}

/// The game closed the mod's screen: the next one starts anew.
pub fn closed() {
    OPENED_FROM_MODS.store(false, Ordering::Release);
    let _ = SCREEN.try_with(|s| s.try_borrow_mut().map(|mut s| s.take()));
}

fn block_list(host: &dyn ClientHost) -> Rc<BlockList> {
    let mut list = BlockList::default();
    let mut tags = std::collections::BTreeSet::new();
    for key in host.block_keys() {
        for tag in host.tags().block_tags(key).unwrap_or_default() {
            if let Some(name) = host.tags().name(tag) {
                tags.insert(name.to_string());
            }
        }
        let id = key.id(host);
        if matches!(&*id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") {
            continue;
        }
        let name_key = format!("block.{}", id.replace(':', ".").replace('/', "."));
        if let Some(name) = host.translate(&name_key) {
            list.names.insert(id.clone(), name);
        }
        if let Ok(identifier) = Identifier::parse(&id)
            && let Some(item) = host.item_key(&identifier)
        {
            list.items.insert(id.clone(), item);
        }
        list.ids.push(id);
    }
    list.tags = tags.into_iter().collect();
    Rc::new(list)
}

/// A translation with every `%s` replaced by the particle type's name.
struct Words<'a>(&'a dyn ClientHost);

impl Words<'_> {
    fn get(&self, key: &str) -> String {
        self.0.translate(key).unwrap_or_else(|| key.to_owned())
    }
    fn placeholder(&self, key: &str, particle: &str) -> Text {
        let particle = self.get(&format!("{PREFIX}.particle_type.{particle}"));
        Text::literal(java_format_strings(&self.get(key), &particle))
    }
}

fn tr(key: &str) -> Text {
    Text::translate(key.to_owned(), vec![])
}

fn described(key: &str) -> OptionDescription {
    OptionDescription::of([tr(&format!("{key}.desc"))])
}

type Any = Rc<dyn AnyOption>;

macro_rules! bound {
    ($builder:expr, $field:ident . $name:ident) => {
        $builder.binding(
            Config::default().$field.$name,
            || config::with(|c| c.$field.$name),
            |v| config::with(|c| c.$field.$name = v),
        )
    };
}

fn toggle(name: Text, description: OptionDescription) -> yacl::api::OptionBuilder<bool> {
    YaclOption::create_builder()
        .name(name)
        .description(description)
        .controller(BooleanController::create().format_value(BooleanController::yes_no_formatter).coloured(true))
}

fn slider(name: Text, description: OptionDescription, min: i32, max: i32) -> yacl::api::OptionBuilder<i32> {
    YaclOption::create_builder()
        .name(name)
        .description(description)
        .controller(IntegerSliderController::create(min, max, 1))
}

/// `genericBooleanOption`
macro_rules! generic {
    ($option:literal, $field:ident . $name:ident) => {{
        let key = concat!("eg_particle_interactions.config.global_option.", $option);
        let option: Any = bound!(toggle(tr(key), described(key)), $field.$name).build();
        option
    }};
}

/// `booleanOption(label, particle, …)`
macro_rules! typed {
    ($w:expr, $option:literal, $particle:literal, $field:ident . $name:ident) => {{
        let key = concat!("eg_particle_interactions.config.global_option.", $option);
        let description = OptionDescription::of([$w.placeholder(&format!("{key}.desc"), $particle)]);
        let option: Any = bound!(toggle($w.placeholder(key, $particle), description), $field.$name).build();
        option
    }};
}

/// `integerSliderOption` with and without a particle type.
macro_rules! int {
    ($option:literal, $field:ident . $name:ident, $min:literal, $max:literal) => {{
        let key = concat!("eg_particle_interactions.config.global_option.", $option);
        let option: Any = bound!(slider(tr(key), described(key), $min, $max), $field.$name).build();
        option
    }};
    ($w:expr, $option:literal, $particle:literal, $field:ident . $name:ident, $min:literal, $max:literal) => {{
        let key = concat!("eg_particle_interactions.config.global_option.", $option);
        let description = OptionDescription::of([$w.placeholder(&format!("{key}.desc"), $particle)]);
        let option: Any = bound!(slider($w.placeholder(key, $particle), description, $min, $max), $field.$name).build();
        option
    }};
}

/// `enumCycleOption`
fn cycle(
    option: &'static str,
    values: &'static [&'static str],
    default: &'static str,
    get: fn(&Config) -> &'static str,
    set: fn(&mut Config, &'static str),
) -> Any {
    let key = format!("{PREFIX}.global_option.{option}");
    YaclOption::create_builder()
        .name(tr(&key))
        .description(described(&key))
        .binding(default, move || config::with(|c| get(c)), move |v| config::with(|c| set(c, v)))
        .controller(EnumController::create(values.to_vec(), move |v: &&str| {
            tr(&format!("{PREFIX}.enum_option.{option}.{v}"))
        }))
        .build()
}

/// `createGenericConfigGroup`
fn generic_group(category: &str, group: &str, collapsed: bool, options: Vec<Any>) -> Group {
    let key = format!("{PREFIX}.{category}.{group}");
    OptionGroup::create_builder().name(tr(&key)).description(described(&key)).options(options).collapsed(collapsed).build()
}

/// `createMultipleOptionsConfigGroup`: the group's name and description name its particle.
fn particle_group(w: &Words, category: &str, group: &str, options: Vec<Any>) -> Group {
    let key = format!("{PREFIX}.{category}.{group}");
    let description = OptionDescription::of([w.placeholder(&format!("{key}.desc"), group)]);
    OptionGroup::create_builder()
        .name(w.placeholder(&key, group))
        .description(description)
        .options(options)
        .collapsed(false)
        .build()
}

/// `createSeparator`
fn separator() -> Group {
    let mut name = tr(&format!("{PREFIX}.category_separator"));
    name.style.color = Some("#6c6c6c".into());
    let line: Any = LabelOption::create(Text::literal(""));
    OptionGroup::create_builder().name(name).option(line).collapsed(true).build()
}

/// The collapsed group at a category's top that only holds its description.
fn info_group(key: &str) -> Group {
    let line: Any = LabelOption::create(Text::literal(""));
    OptionGroup::create_builder().name(tr(key)).description(described(key)).option(line).collapsed(true).build()
}

/// `createBlockLocationListOption`
fn block_list_option(
    w: &Words,
    list: &Rc<BlockList>,
    particle: &str,
    category: &str,
    group: &str,
    default: Vec<String>,
    get: fn(&Config) -> Vec<String>,
    set: fn(&mut Config, Vec<String>),
) -> Group {
    let key = format!("{PREFIX}.{category}.{group}");
    let option = ListOption::create_builder()
        .name(w.placeholder(&key, particle))
        .description(OptionDescription::of([w.placeholder(&format!("{key}.desc"), particle)]))
        .binding(default, move || config::with(|c| get(c)), move |v| config::with(|c| set(c, v)))
        .controller(BlockLocationController { list: list.clone() })
        .collapsed(config::with(|c| c.general.auto_collapse_config_lists))
        .initial("minecraft:stone".to_owned())
        .build();
    Group::List(option)
}

fn category(name: &str) -> ConfigCategoryBuilder {
    let key = format!("{PREFIX}.{name}");
    ConfigCategory::create_builder().name(tr(&key)).tooltip([tr(&format!("{key}.desc"))])
}

fn built(name: &str, groups: Vec<Group>) -> ConfigCategory {
    groups.into_iter().fold(category(name), ConfigCategoryBuilder::group).build()
}

fn general() -> ConfigCategory {
    let c = "general";
    built(c, vec![
        info_group("eg_particle_interactions.mod_credits"),
        generic_group(c, "general", false, vec![
            generic!("projectile_particle_velocity_fix", general.projectile_velocity_fix),
            generic!("auto_collapse_config_lists", general.auto_collapse_config_lists),
            generic!("show_button_in_options_screen", general.show_button_in_options_screen),
        ]),
        generic_group(c, "compatibility", false, vec![
            generic!("pixel_consistent_terrain_particles", general.pixel_consistent_terrain_particles),
            generic!("particle_zfighting_fix", general.z_fighting_fix),
            generic!("firefly_fixes", general.firefly_fixes),
        ]),
        generic_group(c, "performance_particles", false, vec![
            generic!("particle_fluid_reactivity", general.fluid_reactivity),
            generic!("particle_bounce_physics_enabled", general.bounce_physics),
            generic!("particle_allow_emissions_enabled", general.allow_emissions),
        ]),
        generic_group(c, "debug", true, vec![
            generic!("debug_show_emitter_bounds", general.debug_emitter_bounds),
            generic!("debug_particle_tick_bounding_boxes", general.debug_tick_bounding_boxes),
            generic!("debug_particle_render_bounding_boxes", general.debug_render_bounding_boxes),
            generic!("debug_info_on_particle_packet_error", general.debug_packet_errors),
            generic!("debug_texture_logging", general.debug_texture_logging),
        ]),
    ])
}

fn blocks(w: &Words, list: &Rc<BlockList>) -> ConfigCategory {
    let c = "block_ambient";
    built(c, vec![
        info_group(&format!("{PREFIX}.{c}.info")),
        separator(),
        particle_group(w, c, "block_place_or_break", vec![
            int!(w, "max_particles_block_place", "block_place", blocks.max_on_place, 0, 20),
            int!(w, "max_particles_block_break", "block_break", blocks.max_on_break, 0, 20),
        ]),
        separator(),
        particle_group(w, c, "underwater_block_bubbles", vec![
            int!(w, "max_particles_block_place", "underwater_block_bubbles", blocks.underwater_bubbles_on_place, 0, 50),
            int!(w, "max_particles_block_break", "underwater_block_bubbles", blocks.underwater_bubbles_on_break, 0, 50),
        ]),
        separator(),
        particle_group(w, c, "block_rustle", vec![
            typed!(w, "is_particle_enabled_with_type", "block_rustle", blocks.rustle_enabled),
        ]),
        block_list_option(
            w, list, "block_rustle", c, "block_rustle_blocks", Config::default().blocks.rustle_blocks,
            |c| c.blocks.rustle_blocks.clone(), |c, v| c.blocks.rustle_blocks = v,
        ),
        separator(),
        particle_group(w, c, "campfire_particles", vec![
            typed!(w, "is_particle_enabled_with_type", "sparks", blocks.campfire_spark_enabled),
            int!(w, "particle_spawn_chance_with_type", "sparks", blocks.campfire_spark_chance, 1, 100),
            typed!(w, "is_particle_enabled_with_type", "embers", blocks.campfire_ember_enabled),
            int!(w, "particle_spawn_chance_with_type", "embers", blocks.campfire_ember_chance, 1, 100),
        ]),
        separator(),
        particle_group(w, c, "fire_particles", vec![
            typed!(w, "is_particle_enabled_with_type", "sparks", blocks.fire_spark_enabled),
            int!(w, "particle_spawn_chance_with_type", "sparks", blocks.fire_spark_chance, 1, 100),
            typed!(w, "is_particle_enabled_with_type", "embers", blocks.fire_ember_enabled),
            int!(w, "particle_spawn_chance_with_type", "embers", blocks.fire_ember_chance, 1, 100),
        ]),
        separator(),
        particle_group(w, c, "anvil_craft_sparks", vec![
            typed!(w, "is_particle_enabled", "anvil_craft_sparks", blocks.anvil_sparks_enabled),
            int!(w, "max_particles_block_craft", "anvil_craft_sparks", blocks.anvil_sparks_max, 1, 32),
        ]),
        separator(),
        particle_group(w, c, "grindstone_craft_sparks", vec![
            typed!(w, "is_particle_enabled", "grindstone_craft_sparks", blocks.grindstone_sparks_enabled),
            int!(w, "max_particles_block_craft", "grindstone_craft_sparks", blocks.grindstone_sparks_max, 1, 32),
        ]),
        separator(),
        particle_group(w, c, "falling_block_effect", vec![
            typed!(w, "is_particle_enabled", "falling_block_effect", blocks.falling_effect_enabled),
            int!(w, "particle_effect_render_distance", "falling_block_effect", blocks.falling_effect_render_distance, 1, 512),
        ]),
        separator(),
        particle_group(w, c, "redstone_interaction_dust", vec![
            typed!(w, "is_particle_enabled", "redstone_interaction_dust", blocks.redstone_dust_enabled),
            int!(w, "amount_to_spawn_on_interact", "redstone_interaction_dust", blocks.redstone_dust_amount, 1, 32),
        ]),
        separator(),
        particle_group(w, c, "smoker_smoke", vec![
            typed!(w, "is_particle_enabled_with_type", "smoker_smoke", blocks.smoker_smoke_enabled),
        ]),
        separator(),
        particle_group(w, c, "furnace_embers", vec![
            typed!(w, "is_particle_enabled_with_type", "furnace_embers", blocks.furnace_embers_enabled),
            typed!(w, "are_vanilla_furnace_particles_enabled", "furnace_embers", blocks.vanilla_furnace_particles_enabled),
        ]),
        separator(),
        particle_group(w, c, "blast_furnace_sparks", vec![
            typed!(w, "is_particle_enabled_with_type", "blast_furnace_sparks", blocks.blast_furnace_sparks_enabled),
        ]),
        separator(),
        generic_group(c, "leaves_ambient", false, vec![cycle(
            "leaves_particle_behaviour",
            &["custom_or_vanilla", "vanilla_only", "none"],
            Config::default().blocks.leaves,
            |c| c.blocks.leaves,
            |c, v| c.blocks.leaves = v,
        )]),
    ])
}

fn items(w: &Words) -> ConfigCategory {
    let c = "items";
    built(c, vec![
        info_group(&format!("{PREFIX}.{c}.info")),
        separator(),
        generic_group(c, "brush_particles", false, vec![cycle(
            "brush_particle_behaviour",
            &["block_override_or_vanilla", "block_override_or_dust", "none"],
            Config::default().items.brush,
            |c| c.items.brush,
            |c, v| c.items.brush = v,
        )]),
        separator(),
        particle_group(w, c, "flint_and_steel_sparks", vec![
            typed!(w, "spawn_particle_on_item_use", "flint_and_steel_sparks", items.flint_sparks_enabled),
            int!(w, "max_particles_item_use", "flint_and_steel_sparks", items.flint_sparks_amount, 1, 32),
        ]),
        separator(),
        particle_group(w, c, "fire_charge_smoke", vec![
            typed!(w, "spawn_particle_on_item_use", "fire_charge_smoke", items.fire_charge_enabled),
            int!(w, "max_particles_item_use", "fire_charge_smoke", items.fire_charge_amount, 1, 32),
        ]),
        separator(),
        particle_group(w, c, "axe_strip_particles", vec![
            typed!(w, "spawn_particle_on_item_use", "axe_strip_particles", items.axe_strip_enabled),
            int!(w, "max_particles_item_use", "axe_strip_particles", items.axe_strip_amount, 1, 50),
        ]),
        separator(),
        particle_group(w, c, "hoe_till_particles", vec![
            typed!(w, "spawn_particle_on_item_use", "hoe_till_particles", items.hoe_till_enabled),
            int!(w, "max_particles_item_use", "hoe_till_particles", items.hoe_till_amount, 1, 50),
        ]),
        separator(),
        particle_group(w, c, "shovel_flatten_particles", vec![
            typed!(w, "spawn_particle_on_item_use", "shovel_flatten_particles", items.shovel_flatten_enabled),
            int!(w, "max_particles_item_use", "shovel_flatten_particles", items.shovel_flatten_amount, 1, 50),
        ]),
        separator(),
        particle_group(w, c, "honey_collection", vec![
            typed!(w, "spawn_particle_on_honey_collected", "honey_collection", items.honey_enabled),
            int!(w, "max_particles_on_honey_collected", "honey_collection", items.honey_amount, 1, 50),
            typed!(w, "replace_vanilla_honey_particles", "honey_collection", items.honey_replace_vanilla),
        ]),
        separator(),
        particle_group(w, c, "mace", vec![typed!(w, "accurate_mace_smash", "mace", items.accurate_mace_smash)]),
    ])
}

fn entity(w: &Words) -> ConfigCategory {
    let c = "entity";
    built(c, vec![
        info_group(&format!("{PREFIX}.{c}.info")),
        separator(),
        particle_group(w, c, "minecart_sparks", vec![
            typed!(w, "spawn_particle_at_minecart_max_speed", "minecart_sparks", entity.minecart_sparks_enabled),
            int!(w, "minecart_wheel_particle_amount", "minecart_sparks", entity.minecart_sparks_chance, 1, 100),
            typed!(w, "minecart_only_with_passenger", "minecart_sparks", entity.minecart_sparks_only_with_passenger),
        ]),
        separator(),
        particle_group(w, c, "lightning_strike", vec![
            typed!(w, "is_particle_enabled", "lightning_strike", entity.lightning_enabled),
            int!(w, "amount_to_spawn_on_lightning_strike", "arcs", entity.lightning_arcs, 0, 16),
            int!(w, "amount_to_spawn_on_lightning_strike", "sparks", entity.lightning_sparks, 0, 32),
        ]),
        separator(),
        particle_group(w, c, "item_frame_dust", vec![
            typed!(w, "is_particle_enabled_with_type", "item_frame_dust", entity.item_frame_enabled),
            int!(w, "amount_to_spawn_on_interact", "item_frame_dust", entity.item_frame_amount, 1, 30),
        ]),
        separator(),
        particle_group(w, c, "sulfur_cube_consume", vec![
            int!(w, "amount_to_spawn_cube_consume", "sulfur_cube_consume", entity.sulfur_cube_amount, 0, 20),
        ]),
    ])
}

fn fluids(w: &Words, list: &Rc<BlockList>) -> ConfigCategory {
    let c = "fluids";
    built(c, vec![
        info_group(&format!("{PREFIX}.{c}.info")),
        separator(),
        particle_group(w, c, "fluid_placement", vec![
            int!(w, "max_particles_fluid_place", "max_particles_fluid_place", fluids.amount_on_place, 0, 30),
        ]),
        separator(),
        particle_group(w, c, "lava_bubble_pop", vec![
            typed!(w, "is_particle_enabled_with_type", "lava_bubble_pop", fluids.lava_pop_enabled),
            int!(w, "particle_spawn_chance_with_type", "lava_bubble_pop", fluids.lava_pop_chance, 1, 100),
        ]),
        separator(),
        particle_group(w, c, "underwater_bubble_streams", vec![
            typed!(w, "is_particle_enabled_with_type", "underwater_bubble_streams", fluids.bubble_stream_enabled),
            int!(w, "particle_spawn_chance_with_type", "underwater_bubble_streams", fluids.bubble_stream_chance, 1, 100),
        ]),
        block_list_option(
            w, list, "underwater_bubble_streams", c, "underwater_bubble_streams_blocks",
            Config::default().fluids.bubble_stream_blocks,
            |c| c.fluids.bubble_stream_blocks.clone(), |c, v| c.fluids.bubble_stream_blocks = v,
        ),
    ])
}

/// `YaclConfigScreenCreator.createScreen`
fn create(host: &dyn ClientHost) -> YetAnotherConfigLib {
    let w = Words(host);
    let list = block_list(host);
    YetAnotherConfigLib::create_builder()
        .title(tr(&format!("{PREFIX}.title")))
        .save(|| SAVE_REQUESTED.set(true))
        .category(general())
        .category(blocks(&w, &list))
        .category(items(&w))
        .category(entity(&w))
        .category(fluids(&w, &list))
        .build()
}
