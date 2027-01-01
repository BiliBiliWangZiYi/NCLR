//! `ChestTrackerConfigScreenBuilder` and `WhereIsItConfigScreenBuilder`: the screens the settings
//! are changed in, made with YetAnotherConfigLib. The last page shows; the ones before it are its
//! parents.
use crate::colour::{BLACK, Gradient};
use crate::config::{Backend, *};
use crate::util::{lit, magnitude_space, styled, tr, tr_with};
use mod_api::client::hud_layout::PoseOp;
use mod_api::text::TextStyle;
use mod_api::{ClientHost, DrawContext, GuiDraw, Identifier, Text};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use yacl::api::*;
use yacl::controllers::*;
use yacl::gfx::{Gfx, MouseEvent};
use yacl::gui::{ScreenOverrides, YaclScreen};

struct Plain;
impl ScreenOverrides for Plain {}

type Any = Rc<dyn AnyOption>;

thread_local! {
    static PAGES: RefCell<Vec<YaclScreen>> = const { RefCell::new(Vec::new()) };
    /// A button opened a page over the one that shows.
    static OPEN: Cell<Option<fn() -> YetAnotherConfigLib>> = const { Cell::new(None) };
    /// `refreshConfigScreen`.
    static REFRESH: Cell<bool> = const { Cell::new(false) };
    static BACKEND: Cell<Option<Backend>> = const { Cell::new(None) };
    static SAVE_BANK: Cell<bool> = const { Cell::new(false) };
    /// `RequireRestartScreen` is up, over a window of this size.
    static RESTART: Cell<Option<[f32; 2]>> = const { Cell::new(None) };
}

fn screen(config: YetAnotherConfigLib) -> YaclScreen {
    YaclScreen::new(config, Rc::new(Plain))
}

// ---- the open pages ----------------------------------------------------------

pub fn open() {
    PAGES.with_borrow_mut(|p| *p = vec![screen(chest_tracker())]);
}
pub fn is_open() -> bool {
    PAGES.with_borrow(|p| !p.is_empty())
}
/// The game took the screen away.
pub fn removed() {
    PAGES.take();
    RESTART.set(None);
}

/// Runs `f` on the page that shows, then does what its options asked for. True when there was one.
fn with(h: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> bool {
    // Taken out: what an option does may ask for the pages.
    let mut pages = PAGES.take();
    let Some(mut top) = pages.pop() else { return false };
    crate::cx::scope(h, || {
        f(&mut top);
        if let Some(backend) = BACKEND.take() {
            crate::storage::set_backend(h, backend);
        }
        if SAVE_BANK.take() {
            crate::storage::save(h);
        }
        if REFRESH.take() {
            top = screen(chest_tracker()).with_tab(top.current_tab());
        }
        if !top.is_closed() {
            pages.push(top);
        }
        if let Some(page) = OPEN.take() {
            pages.push(screen(page()));
        }
    });
    PAGES.set(pages);
    true
}

// `RequireRestartScreen`, a `ConfirmScreen`: title, message, then the two buttons 16 below.
fn confirm_buttons(size: [f32; 2]) -> (f32, [[f32; 4]; 2]) {
    let top = ((size[1] - 70.0) / 2.0).floor();
    let left = ((size[0] - 304.0) / 2.0).floor();
    (top, [[left, top + 50.0, 150.0, 20.0], [left + 154.0, top + 50.0, 150.0, 20.0]])
}
fn inside([x, y, w, h]: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
}
fn render_confirm(h: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], in_world: bool) {
    let size = draw.size();
    RESTART.set(Some(size));
    draw.blur_behind();
    draw.draw_menu_background([0.0, 0.0, size[0], size[1]], in_world);
    let (top, buttons) = confirm_buttons(size);
    let title = styled(tr("yacl.restart.title"), |s| {
        s.color = Some("red".into());
        s.bold = Some(true);
    });
    for (text, y) in [(title, top), (tr("yacl.restart.message"), top + 17.0)] {
        let x = (size[0] as i32 - h.text_width(&text).unwrap_or(0)) / 2;
        let _ = draw.gui_paint(&[GuiDraw::Text { text, x, y: y as i32, color: 0xFFFF_FFFF, shadow: true }]);
    }
    for (at, key) in buttons.into_iter().zip(["yacl.restart.yes", "yacl.restart.no"]) {
        let _ = draw.widget_button(at, &tr(key), true, inside(at, mouse));
    }
}

pub fn render(h: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], in_world: bool) {
    if RESTART.get().is_some() {
        return render_confirm(h, draw, mouse, in_world);
    }
    let ticks = draw.game_time_delta_ticks();
    with(h, |s| s.render(h, draw, mouse, ticks, in_world));
}
pub fn tick(h: &dyn ClientHost) {
    with(h, |s| s.tick(h));
}
fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}
pub fn mouse_clicked(h: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> bool {
    if let Some(size) = RESTART.get() {
        let (_, [yes, no]) = confirm_buttons(size);
        if button == 0 && inside(yes, at) {
            RESTART.set(None);
            crate::later(crate::Later::Quit);
        } else if button == 0 && inside(no, at) {
            RESTART.set(None);
        }
        return true;
    }
    with(h, |s| s.mouse_clicked(h, &mouse(at, button, modifiers)))
}
pub fn mouse_released(h: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> bool {
    with(h, |s| s.mouse_released(h, &mouse(at, button, modifiers)))
}
pub fn mouse_dragged(h: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> bool {
    with(h, |s| s.mouse_dragged(h, &mouse(at, button, modifiers)))
}
pub fn mouse_scrolled(h: &dyn ClientHost, at: [f32; 2], by: [f64; 2]) -> bool {
    with(h, |s| s.mouse_scrolled(h, f64::from(at[0]), f64::from(at[1]), by[0], by[1]))
}
pub fn key_pressed(h: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
    if RESTART.get().is_some() {
        if key == "key.keyboard.escape" {
            RESTART.set(None);
        }
        return true;
    }
    with(h, |s| s.key_pressed(h, key, modifiers))
}
pub fn char_typed(h: &dyn ClientHost, c: char) -> bool {
    with(h, |s| s.char_typed(h, c))
}

// ---- shared ------------------------------------------------------------------

fn red(text: Text) -> Text {
    coloured(text, "red")
}
fn coloured(text: Text, colour: &str) -> Text {
    styled(text, |s: &mut TextStyle| s.color = Some(colour.into()))
}
fn of(keys: &[&str]) -> OptionDescription {
    OptionDescription::of(keys.iter().map(|k| tr(k)))
}
fn picture(namespace: &str, name: &str) -> Identifier {
    Identifier::from_parts(namespace, &format!("textures/gui/config/{name}.png")).expect("a valid texture path")
}
fn on(name: &str, b: bool) -> String {
    format!("{name}_{}", if b { "enabled" } else { "disabled" })
}
fn yes_no() -> BooleanController {
    BooleanController::create().format_value(BooleanController::yes_no_formatter).coloured(true)
}
fn on_off() -> BooleanController {
    BooleanController::create().format_value(BooleanController::on_off_formatter).coloured(true)
}
fn number_arg(key: &'static str) -> impl Fn(i32) -> Text {
    move |i| tr_with(key, [lit(i.to_string())])
}
fn percent(f: f32) -> Text {
    tr_with("mco.download.percent", [lit(((f * 100.0) as i32).to_string())])
}
fn button(name: &str, text: Text, page: fn() -> YetAnotherConfigLib) -> yacl::api::ButtonOptionBuilder {
    ButtonOption::create_builder().name(tr(name)).text(text).action(move |_, _| OPEN.set(Some(page)))
}

/// An option bound to a setting of Chest Tracker.
macro_rules! ct {
    ($name:expr, $($f:ident).+) => {
        YaclOption::create_builder().name(tr($name)).binding(
            ChestTrackerConfig::default().$($f).+,
            || ct().$($f).+.clone(),
            |v| edit_ct(|c| c.$($f).+ = v),
        )
    };
}
/// An option bound to a setting of Where Is It.
macro_rules! wii {
    ($name:expr, $($f:ident).+) => {
        YaclOption::create_builder().name(tr($name)).binding(
            WhereIsItConfig::default().$($f).+,
            || wii().$($f).+.clone(),
            |v| edit_wii(|c| c.$($f).+ = v),
        )
    };
}
/// A description of a picture that shows the setting on or off, with `keys` above it.
fn shown(name: &'static str, [w, h]: [i32; 2], keys: &'static [&'static str]) -> impl Fn(bool) -> OptionDescription {
    move |b| {
        let d = OptionDescription::create_builder().image(picture("chesttracker", &on(name, b)), w, h);
        d.text(keys.iter().map(|k| tr(k))).build()
    }
}

// ---- Chest Tracker -----------------------------------------------------------

pub fn chest_tracker() -> YetAnotherConfigLib {
    YetAnotherConfigLib::create_builder()
        .title(tr("chesttracker.title"))
        .category(
            ConfigCategory::create_builder()
                .name(tr("chesttracker.title"))
                .group(gui_group())
                .group(inventory_button_group())
                .group(rendering_group())
                .group(dev_group())
                .build(),
        )
        .category(
            ConfigCategory::create_builder()
                .name(tr("chesttracker.config.memoryAndStorage"))
                .group(storage_group())
                .build(),
        )
        .category(compatibility())
        .save(save_ct)
        .build()
}

fn gui_group() -> Group {
    const SEARCHABLES: &[&str] = &["chesttracker.config.searchables.required"];
    let size = |b: OptionBuilder<i32>, image: &str, min: i32| {
        b.description(OptionDescription::create_builder().image(picture("chesttracker", image), 135, 102).build())
            .controller(
                // Java gives the width the greatest height as well.
                IntegerSliderController::create(min, MAX_GRID_HEIGHT, 1)
                    .format_value(number_arg("chesttracker.config.gui.gridSizeSlider")),
            )
            .build()
            .any()
    };
    OptionGroup::create_builder()
        .name(tr("chesttracker.config.gui"))
        .option(
            ct!("chesttracker.config.gui.autofocusSearchBar", gui.autofocus_search_bar)
                .description(of(&["chesttracker.config.gui.autofocusSearchBar.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.gui.showAutocomplete", gui.show_autocomplete)
                .description_function(shown("show_autocomplete", [85, 59], SEARCHABLES))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.gui.autocompleteShowsRegularNames", gui.autocomplete_shows_regular_names)
                .description_function(shown("show_unnamed_in_autocomplete", [118, 85], SEARCHABLES))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.gui.showResizeWidget", gui.show_resize_widget)
                .description_function(shown("show_resize", [52, 52], &[]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(size(ct!("chesttracker.config.gui.gridWidth", gui.grid_width), "grid_width", MIN_GRID_COLUMNS))
        .option(size(ct!("chesttracker.config.gui.gridHeight", gui.grid_height), "grid_height", MIN_GRID_ROWS))
        .option(
            ct!("chesttracker.config.gui.hideMemoryBankIds", gui.hide_memory_ids)
                .description_function(shown(
                    "hide_memory_bank_ids",
                    [143, 81],
                    &["chesttracker.config.gui.hideMemoryBankIds.description"],
                ))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.gui.itemListTextScale", gui.item_list_text_scale)
                .description(of(&["chesttracker.config.gui.itemListTextScale.description"]))
                .controller(IntegerSliderController::create(-6, 0, 1))
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.gui.useCustomNamesInGUIs", gui.use_custom_name_in_g_u_is)
                .description_function(shown(
                    "use_custom_names_in_gui",
                    [600, 400],
                    &["chesttracker.config.gui.useCustomNamesInGUIs.description"],
                ))
                .controller(yes_no())
                .build()
                .any(),
        )
        .build()
}

fn inventory_button_group() -> Group {
    let path = std::env::current_dir().unwrap_or_default().join(crate::gui::position::export_path());
    let path = coloured(lit(path.display().to_string()), "gold");
    OptionGroup::create_builder()
        .name(tr("chesttracker.config.inventoryButton"))
        .option(
            ct!("chesttracker.config.inventoryButton.enabled", gui.inventory_button.enabled)
                .description_function(shown("inventory_button", [128, 128], &[]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.inventoryButton.showExtra", gui.inventory_button.show_extra)
                .description_function(shown(
                    "inventory_button_show_extra",
                    [344, 224],
                    &["chesttracker.config.inventoryButton.showExtra.description"],
                ))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.inventoryButton.alwaysShowExtra", gui.inventory_button.always_show_extra)
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.inventoryButton.export", gui.inventory_button.show_export)
                .description(OptionDescription::of([tr_with(
                    "chesttracker.config.inventoryButton.export.description",
                    [path],
                )]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            button("chesttracker.config.inventoryButton.manageCustom", tr("chesttracker.gui.open"), manage_positions)
                .build()
                .any(),
        )
        .build()
}

fn rendering_group() -> Group {
    OptionGroup::create_builder()
        .name(tr("chesttracker.config.rendering"))
        .option(
            ct!("chesttracker.config.rendering.nameRenderRange", rendering.name_range)
                .controller(
                    IntegerSliderController::create(4, 24, 1).format_value(number_arg("chesttracker.generic.blocks")),
                )
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.dev.disableContainerNames", debug.disable_container_names)
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            button("chesttracker.config.whereisit", tr("chesttracker.gui.open"), where_is_it)
                .description(of(&["chesttracker.config.whereisit.description"]))
                .build()
                .any(),
        )
        .build()
}

fn dev_group() -> Group {
    OptionGroup::create_builder()
        .name(tr("chesttracker.config.dev"))
        .collapsed(true)
        .option(ct!("chesttracker.config.dev.showDevHud", debug.show_dev_hud).controller(yes_no()).build().any())
        .build()
}

fn directory_size(path: &std::path::Path) -> u64 {
    let Ok(all) = std::fs::read_dir(path) else { return 0 };
    let size = |e: std::fs::DirEntry| match e.file_type() {
        Ok(t) if t.is_dir() => directory_size(&e.path()),
        Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
        _ => 0,
    };
    all.flatten().map(size).sum()
}

/// `Blaze3D.openPath`.
fn open_folder() {
    let Ok(path) = std::env::current_dir().map(|d| d.join(crate::storage::DIR)) else { return };
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(program).arg(&path).spawn() {
        log::error!("Couldn't open {}: {e}", path.display());
    }
}

fn storage_group() -> Group {
    let size = format!("{}B", magnitude_space(directory_size(std::path::Path::new(crate::storage::DIR)), 2));
    let backend = YaclOption::create_builder()
        .name(tr("chesttracker.config.storage.storageBackend"))
        .description_function(|b: Backend| {
            const KEY: &str = "chesttracker.config.storage.storageBackend.description";
            let line = tr(&format!("{KEY}.{}", b.name().to_lowercase()));
            let mut d = OptionDescription::create_builder().text([
                tr(KEY),
                lit("\n"),
                coloured(lit(format!("{}: ", b.name())), "gold").append(coloured(line, "white")),
            ]);
            if b == Backend::Memory {
                d = d.text([lit("\n"), red(tr(&format!("{KEY}.memoryLossOnReboot")))]);
            }
            d.build()
        })
        .controller(EnumController::create(Backend::ALL.iter().copied(), |b| lit(b.name())))
        .binding(
            ChestTrackerConfig::default().storage.storage_backend,
            || ct().storage.storage_backend,
            |b| {
                edit_ct(|c| c.storage.storage_backend = b);
                BACKEND.set(Some(b));
                REFRESH.set(true);
            },
        );
    let readable = YaclOption::create_builder()
        .name(tr("chesttracker.config.storage.json.readableJsonMemories"))
        .description_function(shown(
            "readable_json_memories",
            [468, 244],
            &["chesttracker.config.storage.json.readableJsonMemories.description"],
        ))
        .controller(yes_no())
        .binding(
            ChestTrackerConfig::default().storage.readable_json_memories,
            || ct().storage.readable_json_memories,
            |b| {
                edit_ct(|c| c.storage.readable_json_memories = b);
                SAVE_BANK.set(true);
                REFRESH.set(true);
            },
        );
    OptionGroup::create_builder()
        .name(tr("chesttracker.config.storage"))
        .option(
            ButtonOption::create_builder()
                .name(tr("chesttracker.config.storage.openFolder"))
                .action(|_, _| open_folder())
                .text(lit(size))
                .build()
                .any(),
        )
        .option(backend.build().any())
        .option(
            ct!("chesttracker.config.storage.entityMemories", storage.entity_memories)
                .description(of(&["chesttracker.config.storage.entityMemories.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            ct!("chesttracker.config.storage.asyncSaving", storage.async_saving)
                .description(of(&["chesttracker.config.storage.asyncSaving.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(readable.build().any())
        .build()
}

fn compatibility() -> ConfigCategory {
    const KEY: &str = "chesttracker.config.compatibility";
    let key = |k: &str| format!("{KEY}.{k}");
    ConfigCategory::create_builder()
        .name(tr("whereisit.config.compatibility"))
        .option(
            ct!(&key("shulkerboxtooltip"), compatibility.shulker_box_tooltip_integration)
                .description(OptionDescription::of([
                    tr(&key("shulkerboxtooltip.description")),
                    lit(""),
                    red(tr("chesttracker.config.requiresRestart")),
                ]))
                .flag(OptionFlag { id: "game_restart", accept: Rc::new(|| RESTART.set(Some([0.0; 2]))) })
                .controller(on_off())
                .build()
                .any(),
        )
        .option(
            ct!(&key("wthit"), compatibility.wthit_integration)
                .description(of(&[&key("wthit.description")]))
                .controller(on_off())
                .build()
                .any(),
        )
        .group(
            OptionGroup::create_builder()
                .name(tr(&key("litematica")))
                .option(
                    ct!(
                        &key("litematica.materialListSearchButtons"),
                        compatibility.litematica.material_list_search_buttons
                    )
                    .controller(on_off())
                    .build()
                    .any(),
                )
                .option(
                    ct!(&key("litematica.countEnderChestMaterials"), compatibility.litematica.count_ender_chest_materials)
                        .description(of(&[&key("litematica.countEnderChestMaterials.description")]))
                        .controller(on_off())
                        .build()
                        .any(),
                )
                .option(
                    ct!(&key("litematica.countNearbyMaterials"), compatibility.litematica.count_nearby_materials)
                        .description(of(&[
                            &key("litematica.countNearbyMaterials.description1"),
                            &key("litematica.countNearbyMaterials.description2"),
                        ]))
                        .controller(on_off())
                        .build()
                        .any(),
                )
                .build(),
        )
        .build()
}

/// `getDeobfName`.
fn deobf_name(class: &str) -> &str {
    let name = match class.strip_prefix("net.minecraft.class_") {
        Some("471") => "AnvilScreen",
        Some("466") => "BeaconScreen",
        Some("3871") => "BlastFurnaceScreen",
        Some("472") => "BrewingStandScreen",
        Some("3934") => "CartographyTableScreen",
        Some("476") => "GenericContainerScreen",
        Some("8898") => "CrafterScreen",
        Some("479") => "CraftingScreen",
        Some("481") => "CreativeInventoryScreen",
        Some("480") => "Generic3x3ContainerScreen",
        Some("486") => "EnchantmentScreen",
        Some("3873") => "FurnaceScreen",
        Some("3802") => "GrindstoneScreen",
        Some("488") => "HopperScreen",
        Some("491") => "HorseScreen",
        Some("490") => "InventoryScreen",
        Some("494") => "LoomScreen",
        Some("492") => "MerchantScreen",
        Some("495") => "ShulkerBoxScreen",
        Some("4895") => "SmithingScreen",
        Some("3874") => "SmokerScreen",
        Some("3979") => "StonecutterScreen",
        _ => class,
    };
    name
}

/// `managePreferences`.
fn manage_positions() -> YetAnotherConfigLib {
    let mut category = ConfigCategory::create_builder().name(tr("chesttracker.config.inventoryButton.manageCustom"));
    let mut classes: Vec<_> = crate::gui::position::user_positions().into_iter().map(|p| p.0).collect();
    classes.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    for class in classes {
        let name = deobf_name(&class);
        let raw = if name == class { class.clone() } else { format!("net.minecraft.client.gui.screen.ingame.{name}") };
        let short = raw.rsplit('.').next().unwrap_or_default().to_owned();
        category = category.option(
            ButtonOption::create_builder()
                .name(lit(short))
                .description(OptionDescription::of([lit(raw)]))
                .text(tr("mco.configure.world.buttons.delete"))
                .action(move |_, button| {
                    button.set_available(false);
                    crate::gui::position::remove_user(&class);
                })
                .build()
                .any(),
        );
    }
    YetAnotherConfigLib::create_builder()
        .title(tr("chesttracker.config.inventoryButton.manageCustom"))
        .category(category.build())
        .build()
}

// ---- Where Is It -------------------------------------------------------------

pub fn where_is_it() -> YetAnotherConfigLib {
    YetAnotherConfigLib::create_builder()
        .title(tr("whereisit.config.title"))
        .category(
            ConfigCategory::create_builder()
                .name(tr("whereisit.config.title"))
                .group(client_group())
                .group(Group::List(blocked_names()))
                .group(common_group())
                .group(Group::List(command_aliases()))
                .build(),
        )
        .category(
            ConfigCategory::create_builder()
                .name(tr("whereisit.config.compatibility"))
                .group(client_compatibility_group())
                .build(),
        )
        .category(
            ConfigCategory::create_builder()
                .name(tr("whereisit.config.debug"))
                .group(client_debug_group())
                .group(common_debug_group())
                .build(),
        )
        .save(|| {
            save_wii();
            crate::colour::refresh();
        })
        .build()
}

fn client_group() -> Group {
    const HIGHLIGHTS: &str = "whereisit.config.client.showSlotHighlights";
    let factor = |b: OptionBuilder<f32>, key: &str, min: f32| {
        b.description(of(&[key]))
            .controller(FloatSliderController::create(min, 4.0, 0.01).format_value(percent))
            .build()
            .any()
    };
    OptionGroup::create_builder()
        .name(tr("whereisit.config.client"))
        .option(
            wii!("whereisit.config.client.searchUsingItemInHand", client.search_using_item_in_hand)
                .description(of(&["whereisit.config.client.searchUsingItemInHand.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            wii!("whereisit.config.client.playSoundOnRequest", client.play_sound_on_request)
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            wii!("whereisit.config.client.closeGuiOnFoundResults", client.close_gui_on_found_results)
                .description(of(&["whereisit.config.client.closeGuiOnFoundResults.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            wii!(HIGHLIGHTS, client.show_slot_highlights)
                .description_function(|b| {
                    OptionDescription::create_builder()
                        .text([tr(&format!("{HIGHLIGHTS}.description"))])
                        .image(picture("whereisit", &on("slot_highlight_example", b)), 108, 44)
                        .build()
                })
                .controller(on_off())
                .build()
                .any(),
        )
        .option(factor(
            wii!(&format!("{HIGHLIGHTS}.mouseFactor"), client.slot_highlight_mouse_factor),
            &format!("{HIGHLIGHTS}.mouseFactor.description"),
            0.0,
        ))
        .option(factor(
            wii!(&format!("{HIGHLIGHTS}.xFactor"), client.slot_highlight_x_factor),
            &format!("{HIGHLIGHTS}.xFactor.description"),
            0.0,
        ))
        .option(factor(
            wii!("whereisit.config.client.highlightTimeFactor", client.highlight_time_factor),
            "whereisit.config.client.highlightTimeFactor.description",
            0.1,
        ))
        .options(label_options())
        .options(colour_options())
        .options(highlight_options())
        .build()
}

fn label_options() -> [Any; 3] {
    let scaled = |f: f32| OptionDescription::create_builder().custom_image(Rc::new(LabelPreview(f))).build();
    let size = wii!("whereisit.config.client.containerNameLabelScale", client.container_name_label_scale)
        .description_function(scaled)
        .controller(FloatSliderController::create(0.25, 2.0, 0.01).format_value(percent))
        .build();
    let pending = size.clone();
    let names = wii!("whereisit.config.client.showContainerNamesInResults", client.show_container_names_in_results)
        .description_function(move |b| scaled(if b { pending.pending_value() } else { 0.0 }))
        .controller(yes_no())
        .build();
    let y = wii!("whereisit.config.client.yPositionText", client.ypositiontext)
        .description(of(&["whereisit.config.client.yPositionText.description"]))
        .controller(FloatSliderController::create(-1.0, 1.0, 0.01))
        .build();
    [names.any(), size.any(), y.any()]
}

fn blocked_names() -> Rc<ListOption<String>> {
    ListOption::create_builder()
        .name(tr("whereisit.config.client.blockedContainerLabelNames"))
        .description(of(&["whereisit.config.client.blockedContainerLabelNames.description"]))
        .controller(StringController::create())
        .binding(
            WhereIsItConfig::default().client.blocked_container_label_names,
            || wii().client.blocked_container_label_names.clone(),
            |l| edit_wii(|c| c.client.blocked_container_label_names = l),
        )
        .initial("Example Chest Name".to_owned())
        .insert_entries_at_end(true)
        .build()
}

fn command_aliases() -> Rc<ListOption<String>> {
    ListOption::create_builder()
        .name(tr("whereisit.config.common.commandAliases"))
        .description(OptionDescription::of([
            tr("whereisit.config.common.commandAliases.description"),
            red(tr("whereisit.config.common.commandAliases.requiresDataReload")),
        ]))
        .controller(StringController::create())
        .binding(
            WhereIsItConfig::default().common.command_aliases,
            || wii().common.command_aliases.clone(),
            |l| edit_wii(|c| c.common.command_aliases = l),
        )
        .initial("find".to_owned())
        .insert_entries_at_end(true)
        .build()
}

/// `getLabelImage`: a chest's name at the chosen size over a picture of the world; 0 hides it.
struct LabelPreview(f32);

impl ImageRenderer for LabelPreview {
    fn render(&self, g: &mut Gfx, x: i32, y: i32, width: i32) -> i32 {
        const SIZE: [i32; 2] = [700, 536];
        const MID: [i32; 2] = [340, 146];
        const REF: [f32; 2] = [136.0, 54.0];
        let ratio = width as f32 / SIZE[0] as f32;
        let height = (SIZE[1] as f32 * ratio) as i32;
        let f = self.0;
        let mut all = vec![
            GuiDraw::Push(vec![PoseOp::Translate(x as f32, y as f32), PoseOp::Scale(ratio, ratio)]),
            GuiDraw::Texture {
                id: picture("whereisit", "show_container_names_example"),
                x: 0,
                y: 0,
                w: SIZE[0],
                h: SIZE[1],
                uv: [0.0; 2],
                src: SIZE,
                tex: SIZE,
                color: 0xFFFF_FFFF,
            },
        ];
        if f != 0.0 {
            let [w, h] = REF.map(|v| (v / 2.0 * f) as i32);
            let colour = ((g.cx.host.gui_options().background_opacity(0.25) * 255.0) as u32) << 24;
            all.push(GuiDraw::Fill { x0: MID[0] - w, y0: MID[1] - h, x1: MID[0] + w, y1: MID[1] + h, color: colour });
            let pose = vec![PoseOp::Translate(MID[0] as f32, MID[1] as f32), PoseOp::Scale(f * 5.0, f * 5.0)];
            all.push(GuiDraw::Push(pose));
            let text = lit("Tools");
            let x = -g.cx.width(&text) / 2;
            all.push(GuiDraw::Text { text, x, y: -4, color: 0xFFFF_FFFF, shadow: false });
            all.push(GuiDraw::Pop);
        }
        all.push(GuiDraw::Pop);
        let _ = g.draw.gui_paint(&all);
        height
    }
}

/// `getGradientPreview`.
struct GradientPreview(ColourScheme, Color);

impl ImageRenderer for GradientPreview {
    fn render(&self, g: &mut Gfx, x: i32, y: i32, width: i32) -> i32 {
        const BORDER: i32 = 8;
        const HEIGHT: i32 = 64;
        let mut all = crate::gui::sprite::draws("whereisit:colour_preview_border", [x, y, width, HEIGHT], 0xFFFF_FFFF);
        let solid = self.1.0;
        let gradient = match self.0 {
            ColourScheme::Solid => Gradient::solid(solid),
            ColourScheme::Flashing => Gradient::of(&[solid, BLACK, solid]).repeat(2),
            scheme => scheme.gradient(),
        };
        // `GradientUtils.drawHorizontalGradient`: a `fillGradient` for each pair of frames, which
        // on this version of the game runs downwards.
        let (left, w) = ((x + BORDER) as f32, (width - 2 * BORDER) as f32);
        let points = gradient.points();
        for pair in points.windows(2) {
            let [(a, from), (b, to)] = [pair[0], pair[1]];
            all.push(GuiDraw::FillGradient {
                x0: (left + w * a).floor() as i32,
                y0: y + BORDER,
                x1: (left + w * b).ceil() as i32,
                y1: y + HEIGHT - BORDER,
                top: from,
                bottom: to,
            });
        }
        let _ = g.draw.gui_paint(&all);
        HEIGHT
    }
}

fn colour_options() -> [Any; 3] {
    let preview = |scheme, colour| {
        OptionDescription::create_builder().custom_image(Rc::new(GradientPreview(scheme, colour))).build()
    };
    let takes_solid = |s: ColourScheme| matches!(s, ColourScheme::Solid | ColourScheme::Flashing);
    let solid = YaclOption::create_builder()
        .name(tr("whereisit.config.client.solidColour"))
        .binding(
            Color(WhereIsItConfig::default().client.solid_colour as u32),
            || Color(wii().client.solid_colour as u32),
            |c: Color| edit_wii(|w| w.client.solid_colour = c.0 as i32),
        )
        .controller(ColorController::create().allow_alpha(false))
        .description_function(move |c| preview(ColourScheme::Solid, c))
        .build();
    let (shown, available) = (solid.clone(), solid.clone());
    let scheme = wii!("whereisit.config.client.colourScheme", client.colour_scheme)
        .description_function(move |s| preview(s, shown.pending_value()))
        .controller(EnumController::create(ColourScheme::ALL.iter().copied(), |s| lit(s.name())))
        .add_listener(move |o, _| available.set_available(takes_solid(o.pending_value())))
        .build();
    let (a, b) = (solid.clone(), scheme.clone());
    let random = wii!("whereisit.config.client.randomScheme", client.random_scheme)
        .description(of(&["whereisit.config.client.randomScheme.description"]))
        .controller(on_off())
        .add_listener(move |o, _| {
            a.set_available(!o.pending_value() && takes_solid(b.pending_value()));
            b.set_available(!o.pending_value());
        })
        .build();
    [random.any(), scheme.any(), solid.any()]
}

fn highlight_options() -> [Any; 2] {
    let opacity = wii!("whereisit.config.client.highlightOpacity", client.highlight_opacity)
        .description(of(&["whereisit.config.client.highlightOpacity.description"]))
        .controller(IntegerSliderController::create(0, 255, 1).format_value(|i| percent(i as f32 / 255.0)))
        .build();
    let above = wii!("whereisit.config.client.renderHighlightAboveItems", client.render_highlight_above_items)
        .description(of(&["whereisit.config.client.renderHighlightAboveItems.description"]))
        .controller(yes_no())
        .build();
    [above.any(), opacity.any()]
}

fn common_group() -> Group {
    const NESTED: &str = "whereisit.config.common.nestedSearching";
    OptionGroup::create_builder()
        .name(tr("whereisit.config.common"))
        .option(
            wii!("whereisit.config.common.searchRange", common.search_range_blocks)
                .description(of(&["whereisit.config.common.searchRange.description"]))
                .controller(
                    IntegerSliderController::create(4, 24, 1)
                        .format_value(number_arg("whereisit.config.common.searchRange.slider")),
                )
                .build()
                .any(),
        )
        .option(
            wii!(NESTED, common.do_nested_search)
                .description_function(|b| {
                    OptionDescription::create_builder()
                        .text([tr(&format!("{NESTED}.description"))])
                        .image(picture("whereisit", &on("nested_search_example", b)), 200, 92)
                        .build()
                })
                .controller(on_off())
                .build()
                .any(),
        )
        .option(
            wii!("whereisit.config.common.fadeoutTime", common.fadeout_time_ticks)
                .description(of(&[
                    "whereisit.config.common.fadeoutTime.description1",
                    "whereisit.config.common.fadeoutTime.description2",
                ]))
                .controller(IntegerSliderController::create(100, 600, 1).format_value(|i| {
                    let seconds = java_format(f64::from(i as f32 / 20.0), 2, false);
                    tr_with("whereisit.config.common.fadeoutTime.slider", [lit(seconds)])
                }))
                .build()
                .any(),
        )
        .build()
}

fn client_compatibility_group() -> Group {
    const KEY: &str = "whereisit.config.compatibility";
    // `makeRecipeViewerOption`; JEI is there once it has called `api::set_viewer`.
    let viewer = |id: &str, b: OptionBuilder<bool>| {
        let there = id == "jei" && crate::api::has_viewer();
        let mut lines =
            vec![tr(&format!("{KEY}.client.{id}Support.description")), tr(&format!("{KEY}.requiresModInstalled"))];
        if !there {
            lines.push(red(tr(&format!("{KEY}.modNotInstalled"))));
        }
        b.name(tr(&format!("{KEY}.client.{id}Support")))
            .description(OptionDescription::of(lines))
            .available(there)
            .controller(on_off())
            .build()
            .any()
    };
    let own_labels = format!("{KEY}.client.disableOwnContainerNameLabelsWhenChestTrackerLoaded");
    OptionGroup::create_builder()
        .name(tr("whereisit.config.client"))
        .option(
            wii!(&format!("{KEY}.client.recipeBookSupport"), client.compatibility.recipe_book_support)
                .description(
                    OptionDescription::create_builder()
                        .text([tr(&format!("{KEY}.client.recipeBookSupport.description"))])
                        .image(picture("whereisit", "recipe_book_example"), 152, 66)
                        .build(),
                )
                .controller(on_off())
                .build()
                .any(),
        )
        .option(viewer("jei", wii!("", client.compatibility.jei_support)))
        .option(viewer("rei", wii!("", client.compatibility.rei_support)))
        .option(viewer("emi", wii!("", client.compatibility.emi_support)))
        .option(
            wii!(&own_labels, client.compatibility.disable_own_container_name_labels_when_chest_tracker_loaded)
                .description(of(&[&format!("{own_labels}.description")]))
                .controller(on_off())
                .build()
                .any(),
        )
        .build()
}

fn client_debug_group() -> Group {
    OptionGroup::create_builder()
        .name(tr("whereisit.config.client"))
        .option(
            wii!("whereisit.config.debug.client.printSearchRequestsInChat", client.debug.print_search_requests_in_chat)
                .controller(yes_no())
                .build()
                .any(),
        )
        .build()
}

fn common_debug_group() -> Group {
    OptionGroup::create_builder()
        .name(tr("whereisit.config.common"))
        .option(
            wii!("whereisit.config.debug.common.printSearchTime", common.debug.print_search_time)
                .description(of(&["whereisit.config.debug.common.printSearchTime.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            wii!("whereisit.config.common.enableDefaultSearchers", common.debug.enable_default_searchers)
                .description(of(&["whereisit.config.common.enableDefaultSearchers.description"]))
                .controller(yes_no())
                .build()
                .any(),
        )
        .option(
            wii!(
                "whereisit.config.debug.common.forceServerSideHighlightsOnly",
                common.debug.force_server_side_highlights_only
            )
            .description(of(&["whereisit.config.debug.common.forceServerSideHighlightsOnly.description"]))
            .controller(yes_no())
            .build()
            .any(),
        )
        .option(
            wii!("whereisit.config.debug.common.labelsAreSeeThrough", common.debug.labels_are_see_through)
                .controller(yes_no())
                .build()
                .any(),
        )
        .build()
}
