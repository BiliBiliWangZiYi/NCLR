//! `addon.debug`.
use crate::accessor::*;
use crate::client::*;
use crate::names::tag_str;
use crate::render::theme;
use crate::text::*;
use crate::ui::{self, NodeExt, Tooltip};
use mod_api::*;

pub static TABLE: &[Provider] = &[
    p("jade:block_properties", any_block, block_properties),
    p("jade:block_states", any_block, block_states).at(-4500),
    p("jade:registry_name", any_block, registry_name).at(-9900).required(),
    p("jade:registry_name", any_entity, registry_name).at(-9900).required(),
    p("jade:loot_table", any_block, loot_table),
    p("jade:loot_table", any_entity, loot_table),
];

/// `Formatting.registryName`.
fn registry_text(s: &str) -> Text {
    named(lit(s), if theme().is_some_and(|t| t.light) { "dark_gray" } else { "gray" })
}

fn registry_name(c: &Ctx<'_>, t: &mut Tooltip) {
    let mode = c.mode("jade:registry_name");
    if mode == "OFF" || mode == "ADVANCED_TOOLTIPS" && !c.h.gui_options().advanced_item_tooltips {
        return;
    }
    let own = match &c.a.what {
        What::Block(b) => &b.id,
        What::Entity(e) => &e.kind,
        What::Empty => return,
    };
    t.add_text(registry_text(&rep_id(c).unwrap_or_else(|| own.clone())));
    if !c.on("jade:registry_name.special") {
        return;
    }
    let mut add = |kind: &str, id_: &str| {
        let key = format!("config.jade.plugin_jade.registry_name.special.{kind}");
        let line = crate::cx::string(&tr(&key, [lit(id_)]));
        t.add_tagged(registry_text(&line), id("jade:registry_name.special"));
    };
    match &c.a.what {
        What::Block(b) => {
            if b.be.is_some() {
                add("block_entity_type", &b.be_kind);
            }
            if let Some(f) = c.h.state_fluid_state(b.state).filter(|f| f.amount > 0) {
                add("fluid", &f.fluid.id(c.h));
            }
            if let Some(p) = c.h.block_states().poi_type(b.state) {
                add("poi", &p.to_string());
            }
        }
        What::Entity(e) if e.is("painting") => {
            if let Some(v) = c.nbt_str("variant") {
                add("painting", &v);
            }
        }
        _ => {}
    }
}

/// `Float.toString` for the values blocks have.
fn float_text(v: f32) -> String {
    if v.abs() >= 1.0e7 {
        let s = format!("{v:e}").to_uppercase();
        return if s.contains('.') { s } else { s.replace('E', ".0E") };
    }
    if v.fract() == 0.0 { format!("{v:.1}") } else { v.to_string() }
}

fn block_properties(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let i = c.h.block_states();
    let mut add = |key: &str, v: Option<f32>, skip: Option<f32>| {
        if let Some(v) = v.filter(|v| Some(*v) != skip) {
            t.add_text(tr(key, [info(lit(float_text(v)))]));
        }
    };
    add("jade.block_destroy_time", i.destroy_speed(b.state), None);
    add("jade.block_explosion_resistance", i.explosion_resistance(b.state), None);
    add("jade.block_jump_factor", i.jump_factor(b.state), Some(1.0));
    add("jade.block_speed_factor", i.speed_factor(b.state), Some(1.0));
    let odds = match c.a.get("$fire") {
        Some(Tag::IntArray(v)) if v.len() == 2 => [v[0], v[1]],
        _ => [0; 2],
    };
    for (key, v) in ["jade.block_ignite_odds", "jade.block_burn_odds"].iter().zip(odds) {
        if v != 0 {
            t.add_text(tr(key, [info(num(v.into()))]));
        }
    }
}

fn block_states(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(b) = c.a.block() else { return };
    let mut inner = Tooltip::default();
    let _ = b.state.visit_properties(&c.h.block_states(), |name, value| {
        let text = lit(format!(" {value}"));
        let text = match value {
            "true" => success(text),
            "false" => danger(text),
            _ => text,
        };
        inner.add_text(lit(format!("{name}:")).append(text));
    });
    if inner.is_empty() {
        return;
    }
    let Some(style) = theme().map(|t| t.nested_box_style.clone()) else { return };
    t.add(ui::boxed(inner, style).flex_grow(1));
}

fn loot_table(c: &Ctx<'_>, t: &mut Tooltip) {
    let Some(v) = c.a.get("jade:loot_table") else { return };
    if let Some(id) = v.get("id").and_then(tag_str) {
        t.add_text(tr("jade.lootTable", [lit(id)]));
    }
    if let Some(seed) = v.get("seed").and_then(int) {
        t.add_text(tr("jade.lootTableSeed", [lit(seed.to_string())]));
    }
}
