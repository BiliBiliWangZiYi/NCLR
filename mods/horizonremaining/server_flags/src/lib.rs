//! Server Flags on Horizon's mod API: the game asks `server_list_row_decorations` for each saved
//! server row of the Multiplayer screen, and the mod draws the server's flag on it (a grey "?"
//! for a server whose location can't be shown), with the country's name, or why it isn't known,
//! on hover. No game patches.
use mod_api::{
    self, ClientHost, ClientTickPostEvent, Hooks, Registrar, RegistrationContext, ServerListRowDecorationsEvent,
    SettingChangedEvent, SettingSpec, Text,
};

/// The mod's logic.
pub mod flags;

use flags::{OPTS, Settings};

/// The settings as the page keeps them.
fn read(host: &dyn ClientHost) -> Settings {
    Settings::from_choices(|key| host.setting_choice(key))
}

#[derive(Default)]
struct ServerFlags;

#[mod_api::horizon_mod]
impl Hooks for ServerFlags {
    /// The settings page: one choice per option.
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let defaults = Settings::default();
        for (i, opt) in OPTS.iter().enumerate() {
            let options = opt.choices.iter().map(|(v, _)| flags::choice_key(opt.key, *v));
            let _ = r.register_setting(SettingSpec::choice(
                opt.key,
                flags::label_key(opt.key),
                options,
                defaults.choice_index(i),
            ));
        }
    }

    /// The player changed an option on the page.
    fn setting_changed(&self, host: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        flags::set_settings(read(&*host));
    }

    /// Each tick, the title screen too: the settings for the server list.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        flags::set_settings(read(&*host));
    }

    /// One saved server's row on the Multiplayer screen: its flag where the row has room for it,
    /// and the country's name (or why it isn't known) when the pointer is over it.
    fn server_list_row_decorations(&self, _: &dyn ClientHost, event: &mut ServerListRowDecorationsEvent<'_>) {
        use flags as m;
        let Some(place) = m::place(event.address) else { return };
        let settings = m::current();
        let [x, y, w, _] = event.rect;
        // The row's content corner, and how far right a flag may reach: the player count and the
        // status icon keep their room.
        let (cx, cy) = (x + 2.0, y + 2.0);
        let room = x + 2.0 + w - 4.0 - 15.0 - 50.0;
        let draw = &mut *event.draw;
        let name_w = draw.text_width(event.name);
        let [fx, fy] = m::flag_at(settings.get(m::o::PLACE), cx, cy, name_w, room);
        // A badge: a dark box with `text` in it.
        let mut badge = |text: &str, color: u32| {
            let tw = draw.text_width(text);
            draw.fill([fx - 1.0, fy - 1.0, tw + 3.0, m::FLAG_H + 2.0], m::argb(0, 0, 0, 170));
            draw.text(text, [fx + 0.5, fy], color, false);
            tw + 1.0
        };
        let width = match &place {
            m::Place::Country(code) => match m::flag(code) {
                Some(cells) => {
                    draw.fill([fx - 1.0, fy - 1.0, m::FLAG_W + 2.0, m::FLAG_H + 2.0], m::argb(0, 0, 0, 160));
                    for (cx, cy, cw, ch, [r, g, b]) in cells {
                        let cell = [fx + f32::from(cx), fy + f32::from(cy), f32::from(cw), f32::from(ch)];
                        draw.fill(cell, m::argb(r, g, b, 255));
                    }
                    m::FLAG_W
                }
                None if settings.on(m::o::CODES) => badge(code, u32::MAX),
                None => return,
            },
            p if m::unknown(p) && settings.on(m::o::UNKNOWN) => badge("?", m::argb(170, 170, 170, 255)),
            _ => return,
        };
        let over = event
            .mouse
            .is_some_and(|[px, py]| px >= fx - 1.0 && px < fx + width + 1.0 && py >= fy - 1.0 && py < fy + m::FLAG_H + 1.0);
        if over && settings.on(m::o::TOOLTIP) {
            if let Some(line) = m::tooltip(&place) {
                event.tooltip.push(Text::literal(line));
            }
        }
    }
}
