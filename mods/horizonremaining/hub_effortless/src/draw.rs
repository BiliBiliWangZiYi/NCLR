//! World lines and labels gathered in one go (boxes as their twelve edges), and the player as
//! the client sees them.

use mod_api::*;

/// What a frame draws in the world.
#[derive(Default)]
pub struct Primitives {
    pub lines: Vec<WorldLine>,
    pub texts: Vec<WorldText>,
}

impl Primitives {
    pub fn box_outline(&mut self, min: [f64; 3], max: [f64; 3], color: u32, width: f32, through: bool) {
        let depth = if through { WorldDepth::ThroughWalls } else { WorldDepth::Tested };
        let corner = |i: usize| -> [f64; 3] { std::array::from_fn(|a| if i & (1 << a) == 0 { min[a] } else { max[a] }) };
        for i in 0..8usize {
            for a in 0..3 {
                if i & (1 << a) == 0 {
                    self.lines.push(WorldLine::new(corner(i), corner(i | (1 << a)), color, width, depth));
                }
            }
        }
    }

    pub fn label(&mut self, at: [f64; 3], text: &str) {
        self.texts.push(WorldText::new(at, text, 0xFFFF_FFFF, WorldDepth::ThroughWalls).scale_with_distance());
    }

    pub fn submit(self, draw: &mut dyn WorldDrawContext) {
        if !self.lines.is_empty() {
            let _ = draw.lines(&self.lines);
        }
        for t in &self.texts {
            let _ = draw.text(t);
        }
    }
}

/// The local player's eye and look (yaw, pitch).
pub fn view(host: &dyn ClientHost) -> Option<([f64; 3], f32, f32)> {
    let e = host.local_player()?.entity();
    let eye = e.eye_position(host)?;
    let [yaw, pitch] = e.rotation(host)?;
    Some((eye, yaw, pitch))
}

/// The block in the main hand (its item's id, when that is a block's), and how many of it the
/// player carries.
pub fn held_block(host: &dyn ClientHost) -> Option<(String, u32)> {
    let p = host.local_player()?;
    let l = LivingRef::new(p.entity());
    let held = l.hand_item(host, Hand::Main)?;
    let id = held.item().id(host);
    host.block_key(&id)?;
    let key = held.item();
    let off = l.hand_item(host, Hand::Off);
    let carried = p.inventory(host).unwrap_or_default().iter().chain(off.iter()).filter(|s| s.item() == key).map(|s| s.count()).sum();
    Some((id, carried))
}

pub fn send(host: &mut dyn ClientHost, text: &str) -> bool {
    host.send_payload_to_server(&PayloadId(crate::core::protocol::C2S.to_owned()), PayloadBytes(text.as_bytes().to_vec())).is_ok()
}
