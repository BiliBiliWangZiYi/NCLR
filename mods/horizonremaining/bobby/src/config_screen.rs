//! `BobbyConfigScreenFactory`, on the Cloth Config port.

use std::cell::{Cell, RefCell};

use cloth::host::{self, ModScreen};
use cloth::{BooleanToggle, ClothScreen, ConfigBuilder, IntSlider, TextField};
use mod_api::*;

use crate::MODID;
use crate::config::{self, Config, DEFAULT};

thread_local!(pub static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(MODID)) });
thread_local!(static EDITED: Cell<Config> = const { Cell::new(DEFAULT) });

fn tr(key: &str) -> Text {
    Text::translate(key.to_owned(), vec![])
}

fn option(key: &str) -> Text {
    tr(&format!("option.bobby.{key}"))
}

fn tooltip(key: &str) -> Vec<Text> {
    vec![tr(&format!("tooltip.option.bobby.{key}"))]
}

fn edit(set: impl FnOnce(&mut Config)) {
    let mut c = EDITED.get();
    set(&mut c);
    EDITED.set(c);
}

fn create_screen(_: &dyn ClientHost) -> ClothScreen {
    let v = config::get();
    EDITED.set(v);
    let mut builder = ConfigBuilder::create(tr("title.bobby.config"));
    // one new config out of all the entries, then written
    builder.set_saving_runnable(|host| {
        config::set(EDITED.get());
        crate::save(host);
    });
    let general = builder.get_or_create_category(tr("category.bobby.general"));
    let general = builder.category(general);

    let toggle = |key: &str, value: bool, default: bool, save: fn(&mut Config, bool)| {
        BooleanToggle::new(option(key), value).set_default_value(default).set_save_consumer(move |b| edit(|c| save(c, b)))
    };
    let number = |key: &str, value: i32, default: i32, save: fn(&mut Config, i32)| {
        TextField::int(option(key), value)
            .set_default_int(default)
            .set_tooltip(tooltip(key))
            .save_int(move |n| edit(|c| save(c, n)))
    };

    general.add_entry(toggle("enabled", v.enabled, DEFAULT.enabled, |c, b| c.enabled = b));
    general.add_entry(
        toggle("dynamic_multi_world", v.dynamic_multi_world, DEFAULT.dynamic_multi_world, |c, b| c.dynamic_multi_world = b)
            .set_tooltip(tooltip("dynamic_multi_world")),
    );
    general.add_entry(
        toggle("no_block_entities", v.no_block_entities, DEFAULT.no_block_entities, |c, b| c.no_block_entities = b)
            .set_tooltip(tooltip("no_block_entities")),
    );
    general.add_entry(
        toggle("taint_fake_chunks", v.taint_fake_chunks, DEFAULT.taint_fake_chunks, |c, b| c.taint_fake_chunks = b)
            .set_tooltip(tooltip("taint_fake_chunks")),
    );
    general.add_entry(number("unload_delay", v.unload_delay_secs, DEFAULT.unload_delay_secs, |c, n| c.unload_delay_secs = n));
    general.add_entry(number(
        "delete_unused_regions_after_days",
        v.delete_unused_regions_after_days,
        DEFAULT.delete_unused_regions_after_days,
        |c, n| c.delete_unused_regions_after_days = n,
    ));
    general.add_entry(number("max_render_distance", v.max_render_distance, DEFAULT.max_render_distance, |c, n| c.max_render_distance = n));
    general.add_entry(
        IntSlider::new(option("view_distance_overwrite"), v.view_distance_overwrite, 0, 32)
            .set_default_value(DEFAULT.view_distance_overwrite)
            .set_tooltip(tooltip("view_distance_overwrite"))
            .set_save_consumer(|n| edit(|c| c.view_distance_overwrite = n)),
    );

    builder.build()
}

pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    host::render(&SCREEN, host, event, create_screen);
}

pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ClothScreen)) -> Flow {
    host::input(&SCREEN, host, create_screen, f)
}
