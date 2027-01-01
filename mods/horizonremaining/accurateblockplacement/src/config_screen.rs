//! `AccurateBlockPlacementConfigScreen`, on the Cloth Config port.

use std::cell::RefCell;

use cloth::host::{self, ModScreen};
use cloth::{BooleanToggle, ClothScreen, ConfigBuilder, Selector, TextDescription};
use mod_api::*;

use crate::MODID;
use crate::config::{self, DEFAULTS};

thread_local!(pub static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(MODID)) });

fn tr(key: &str) -> Text {
    Text::translate(format!("text.autoconfig.accurateblockplacement.{key}"), vec![])
}

fn create_screen(_: &dyn ClientHost) -> ClothScreen {
    let v = config::get();
    let mut builder = ConfigBuilder::create(tr("title"));
    builder.set_saving_runnable(config::save);
    let general = builder.get_or_create_category(tr("title"));
    let general = builder.category(general);

    let toggle = |key: &str, value: bool, default: bool, save: fn(&mut config::Values, bool)| {
        BooleanToggle::new(tr(&format!("option.{key}")), value)
            .set_default_value(default)
            .set_save_consumer(move |replace| config::set(|v| save(v, replace)))
    };

    general.add_entry(toggle("accuratePlacementEnabled", v.placement, DEFAULTS.placement, |v, b| v.placement = b));
    general.add_entry(toggle("fastBreakingEnabled", v.fast_breaking, DEFAULTS.fast_breaking, |v, b| v.fast_breaking = b));
    general.add_entry(toggle("confirmation", v.confirmation, DEFAULTS.confirmation, |v, b| v.confirmation = b));
    // ConfirmTypeLabel: CHAT (false), HUD (true)
    general.add_entry(
        Selector::new(tr("option.confirmationType"), vec![false, true], v.confirmation_type, |hud| {
            tr(if *hud { "option.confirmationType.HUD" } else { "option.confirmationType.CHAT" })
        })
        .set_default_value(true)
        .set_save_consumer(|replace| config::set(|v| v.confirmation_type = replace)),
    );
    general.add_entry(TextDescription::new(tr("section.itemGroups")));

    let group = |key: &str, value: bool, default: bool, save: fn(&mut config::Values, bool)| {
        toggle(key, value, default, save).set_tooltip([tr(&format!("option.{key}.tooltip"))])
    };
    general.add_entry(group("toolsEnabled", v.tools, DEFAULTS.tools, |v, b| v.tools = b));
    general.add_entry(group("bucketEnabled", v.bucket, DEFAULTS.bucket, |v, b| v.bucket = b));
    general.add_entry(group("armorStandEnabled", v.armor_stand, DEFAULTS.armor_stand, |v, b| v.armor_stand = b));
    general.add_entry(group("itemFrameEnabled", v.item_frame, DEFAULTS.item_frame, |v, b| v.item_frame = b));
    general.add_entry(group("spawnEggsEnabled", v.spawn_eggs, DEFAULTS.spawn_eggs, |v, b| v.spawn_eggs = b));

    builder.build()
}

pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    host::render(&SCREEN, host, event, create_screen);
}

pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ClothScreen)) -> Flow {
    host::input(&SCREEN, host, create_screen, f)
}
