//! What the desktop adds to every computer: its programs, its device, and its screen in place of the terminal.

use mod_api::{BlockEntityDrawContext, ClientHost, DrawContext, ServerHost, VarInt};

use crate::computers::addon::{Addon, Group, Key, Mouse, Value};
use crate::{client, code, desk, net, rom, wall, wire};

pub struct Desktop;

impl Addon for Desktop {
    fn device(&self) -> &str {
        "mainframe"
    }

    fn rom(&self) -> Vec<(String, Vec<u8>)> {
        rom::FILES.iter().map(|(path, text)| ((*path).to_string(), text.as_bytes().to_vec())).collect()
    }

    fn call(&self, computer: u32, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        code::call(method, args)
            .or_else(|| net::with(|n| n.call(computer, method, args)))
            .unwrap_or_else(|| desk::with(|d| d.call(computer, method, args)))
    }

    fn computer_reset(&self, computer: u32) {
        desk::with(|d| d.remove(computer));
        net::with(|n| n.reset(computer));
    }

    fn whole_screen(&self, turtle: u32) -> bool {
        !desk::with(|d| d.is_plain(turtle))
    }

    fn may_use(&self, player: u128, computer: u32) -> bool {
        net::with(|n| n.may_use(player, computer))
    }

    fn may_mount(&self, computer: u32, turtle: u32) -> bool {
        net::with(|n| n.may_mount(computer, turtle))
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, computer: u32) -> bool {
        client::draw(host, draw, computer)
    }

    fn mouse(&self, host: &dyn ClientHost, computer: u32, mouse: Mouse) -> bool {
        client::copy(host);
        client::mouse(computer, mouse)
    }

    fn key(&self, host: &dyn ClientHost, computer: u32, key: Key<'_>) -> bool {
        // Ctrl+V right after Ctrl+C: the clipboard was read before it had the new text.
        let fresh = client::copy(host);
        let key = match (&fresh, key) {
            (Some(text), Key::Paste(_)) => Key::Paste(text),
            (_, key) => key,
        };
        let used = client::key(computer, key);
        client::copy(host); // Ctrl+C's own text
        used
    }

    fn touch_monitor(&self, host: &mut dyn ServerHost, player: u128, monitor: &Group, at: [f64; 2]) -> bool {
        let Some(wall) = wall::with(|w| w.at(host.dimension(), monitor.origin).cloned()) else { return false };
        // Their own client knows what is drawn there, and answers with what the touch does.
        let [right, down] = at.map(|v| VarInt((v * 1000.0) as i32));
        if net::with(|n| n.may_use(player, wall.computer.0 as u32)) {
            wire::touch(host, player, &wall::Touch { wall, right, down });
        }
        true
    }

    fn draw_monitor(&self, host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, monitor: &Group, cell: (i32, i32)) -> bool {
        wall::draw(host, draw, monitor, cell)
    }

    fn closed(&self, _: u32) {
        client::closed();
    }
}
