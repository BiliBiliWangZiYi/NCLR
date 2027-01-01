// The lines added to a gun's tooltip, like the original mod: damage, fire mode, ammo type, ammo and type of gun.
//
// Linked to: lib.rs (`item_tooltip`), guns.rs (gun data and magazine), ammo.rs (which ammo), lang files (the
// `info.scguns.*`, `fire_mode.*` and `desc.scguns.*` keys come from the original mod).
//
// The numbers come from the gun data, which only the server loads: they show in singleplayer and LAN hosts.

use super::*;
use mod_api::text::TextStyle;

const GRAY: &str = "gray";

fn styled(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_string());
    text.with_style(style)
}

// "label" in gray followed by a value.
fn line(label: Text, value: Text) -> Text {
    styled(label, GRAY).append(value)
}

fn key(name: impl Into<String>) -> Text {
    Text::translate(name, Vec::new())
}

fn number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

pub fn add(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let Some(gun) = gun_for(host, event.stack) else {
        return;
    };
    let value = |text: String| styled(Text::literal(text), "white");
    let mut lines = vec![
        line(
            key("info.scguns.damage").append(Text::literal(": ")),
            value(number(gun.damage)),
        ),
        line(
            key("info.scguns.fire_mode"),
            styled(key("fire_mode.scguns:semi_automatic"), "white"),
        ),
    ];
    let ammo = ammo::loaded_in(&gun, event.stack).unwrap_or_else(|| ammo::default_for(&gun));
    let name = key(format!("item.{}", ammo.replace(':', ".")));
    lines.push(styled(
        Text::translate("info.scguns.ammo_type", vec![styled(name, "white")]),
        GRAY,
    ));
    lines.push(line(
        key("info.scguns.ammo").append(Text::literal(": ")),
        value(format!("{}/{}", loaded(event.stack), gun.magazine)),
    ));
    if let Some(kind) = &gun.kind {
        lines.push(line(
            key("info.scguns.weapon_type").append(Text::literal(": ")),
            styled(key(format!("desc.scguns.{kind}")), "aqua"),
        ));
    }
    // Right below the item name.
    let at = event.lines.len().min(1);
    event
        .lines
        .splice(at..at, lines.into_iter().map(|text| (text, u32::MAX)));
}
