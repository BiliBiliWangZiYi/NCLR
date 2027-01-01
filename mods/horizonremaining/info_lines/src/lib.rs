//! Three lines in the top left corner: the clock, where you are and which way you face. Text,
//! size, place and colours are those MiniHUD draws with its player's settings; written from
//! scratch, none of its code is here.
use mod_api::{
    ClientHost, ClientTickPostEvent, Hooks, KeyConflictContext, KeyRegistration,
    RegistrationContext, Registrar, RenderGuiPostEvent,
};
use std::sync::atomic::{AtomicBool, Ordering};

const ID: &str = "info_lines";
const KEY: &str = "toggle";
const SCALE: f32 = 0.5;
const TEXT: u32 = 0xFFE0_E0E0;
const BACKGROUND: u32 = 0xA050_5050;

fn facing(yaw: f32) -> &'static str {
    match (yaw / 90.0 + 0.5).floor().rem_euclid(4.0) as i32 {
        0 => "Facing: SOUTH (Positive Z)",
        1 => "Facing: WEST (Negative X)",
        2 => "Facing: NORTH (Negative Z)",
        _ => "Facing: EAST (Positive X)",
    }
}

fn coordinates([x, y, z]: [f64; 3]) -> String {
    format!("x: {x:.1} y: {y:.1} z: {z:.1}")
}

/// Hidden until the key is pressed, as the player's MiniHUD starts.
#[derive(Default)]
struct InfoLines {
    shown: AtomicBool,
}

#[mod_api::horizon_mod]
impl Hooks for InfoLines {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(KEY, "key.keyboard.h")
                .label("key.info_lines.toggle")
                .context(KeyConflictContext::InGame),
        );
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        while host.consume_click(ID, KEY) {
            self.shown.fetch_xor(true, Ordering::Relaxed);
        }
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        if !self.shown.load(Ordering::Relaxed) || host.debug_overlay_visible() {
            return;
        }
        let Some(entity) = host.local_player().map(|p| p.entity()) else {
            return;
        };
        let (Some(at), Some([yaw, _])) = (entity.position(host), entity.rotation(host)) else {
            return;
        };
        let clock = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let lines = [clock, coordinates(at), facing(yaw).to_owned()];
        let draw = &mut *event.draw;
        for (i, line) in lines.iter().enumerate() {
            let y = 1.0 + 11.0 * SCALE * i as f32;
            let width = (draw.text_width(line) + 2.0) * SCALE;
            draw.fill([1.0, y, width, 11.0 * SCALE], BACKGROUND);
            draw.text_scaled(line, [2.0, y + 1.0], TEXT, false, SCALE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directions_are_the_games() {
        for (yaw, name) in [
            (0.0, "SOUTH"),
            (90.0, "WEST"),
            (-180.0, "NORTH"),
            (179.0, "NORTH"),
            (-90.0, "EAST"),
            (630.0, "EAST"),
        ] {
            assert!(facing(yaw).contains(name), "{yaw}");
        }
        assert_eq!(coordinates([1.26, 64.0, -3.0]), "x: 1.3 y: 64.0 z: -3.0");
    }
}
