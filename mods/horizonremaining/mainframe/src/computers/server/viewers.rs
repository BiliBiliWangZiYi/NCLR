// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Players at a terminal: opening one, what they type, and what they see.

use super::*;

impl Server {
    /// The players with a computer's screen open, and which.
    pub fn viewers(&self) -> Vec<(u128, u32)> {
        self.viewers.iter().map(|(player, (computer, _))| (*player, *computer)).collect()
    }
}

/// A player right-clicked a computer: turn it on and open its terminal for them. For a turtle
/// (`menu`), the terminal goes inside the container menu the game opens next. Without the add-ons' leave there's no menu.
/// None if there's no computer, or whether they may use it.
pub fn use_computer(host: &mut dyn ServerHost, pos: [i32; 3], player: u128, menu: bool) -> Option<bool> {
    let opened = with(host, |s| {
        let id = s.id_at(host.dimension(), pos)?;
        let entry = s.computers.get_mut(&id)?;
        if !entry.machine.is_on() {
            entry.machine.turn_on();
        }
        let title = entry
            .machine
            .label()
            .unwrap_or_else(|| format!("Computer #{id}"));
        s.viewers.insert(player, (id, None));
        Some((id, title))
    })
    .flatten();
    let (id, title) = opened?;
    let menu = menu && crate::computers::addon::may_use(player, id) && !crate::computers::addon::whole_screen(id);
    crate::computers::send_open(
        host,
        player,
        &protocol::Open {
            computer: VarInt(id as i32),
            title,
            menu: VarInt(i32::from(menu)),
        },
    );
    Some(menu)
}

/// A player's input at a terminal.
pub fn input(host: &dyn ServerHost, player: u128, input: &protocol::Input) {
    with(host, |s| {
        let id = input.computer.0 as u32;
        if input.kind.0 == protocol::kind::CLOSE {
            s.viewers.remove(&player);
            return;
        }
        // Only the player who has this terminal open may type into it.
        if s.viewers.get(&player).map(|v| v.0) != Some(id) || !crate::computers::addon::may_use(player, id) {
            return;
        }
        let Some(entry) = s.computers.get_mut(&id) else {
            return;
        };
        if tracing() && s.trace.is_none() {
            s.trace = Some(std::time::Instant::now());
        }
        let m = &mut entry.machine;
        use protocol::kind::*;
        match input.kind.0 {
            KEY | KEY_REPEAT => m.queue_event(
                "key",
                [Value::from(input.code.0), Value::Bool(input.kind.0 == KEY_REPEAT)],
            ),
            KEY_UP => m.queue_event("key_up", [Value::from(input.code.0)]),
            CHAR => {
                // The terminal's character set is 8-bit: printable Latin-1 only.
                if let Some(c) = input.text.chars().next().filter(|c| (' '..='\u{ff}').contains(c) && *c != '\u{7f}') {
                    m.queue_event("char", [Value::String(vec![c as u32 as u8])]);
                }
            }
            PASTE => {
                let text: Vec<u8> = input
                    .text
                    .chars()
                    .filter(|c| (' '..='\u{ff}').contains(c))
                    .take(512)
                    .map(|c| c as u32 as u8)
                    .collect();
                if !text.is_empty() {
                    m.queue_event("paste", [Value::String(text)]);
                }
            }
            MOUSE_CLICK | MOUSE_UP | MOUSE_DRAG | MOUSE_SCROLL => {
                let name = match input.kind.0 {
                    MOUSE_CLICK => "mouse_click",
                    MOUSE_UP => "mouse_up",
                    MOUSE_DRAG => "mouse_drag",
                    _ => "mouse_scroll",
                };
                m.queue_event(name, [Value::from(input.code.0), Value::from(input.x.0), Value::from(input.y.0)]);
            }
            TERMINATE => m.queue_event("terminate", []),
            REBOOT => m.reboot(),
            SHUTDOWN => m.shutdown(),
            _ => {}
        }
    });
}

pub(super) fn frame(id: u32, t: &crate::computers::machine::terminal::Terminal, on: bool) -> Frame {
    let (w, h) = t.size();
    let hex = |row: &[u8]| -> String { row.iter().map(|&c| b"0123456789abcdef"[c as usize & 15] as char).collect() };
    let (cx, cy) = t.cursor();
    Frame {
        computer: VarInt(id as i32),
        width: VarInt(w as i32),
        height: VarInt(h as i32),
        text: (0..h).map(|y| t.line(y).iter().map(|&b| b as char).collect()).collect(),
        fg: (0..h).map(|y| hex(t.line_fg(y))).collect(),
        bg: (0..h).map(|y| hex(t.line_bg(y))).collect(),
        cursor_x: VarInt(cx),
        cursor_y: VarInt(cy),
        blink: VarInt(i32::from(t.blink())),
        palette: t.palette().iter().map(|&c| VarInt(c as i32)).collect(),
        on: VarInt(i32::from(on)),
        graphics: t.graphics().cloned(),
    }
}

impl Server {
    /// The terminals that changed since the players looking at them last got them.
    pub(super) fn new_frames(&mut self) -> Vec<(u128, Frame)> {
        let mut frames = Vec::new();
        for (player, (id, sent)) in &mut self.viewers {
            let Some(entry) = self.computers.get(id) else {
                continue;
            };
            let term = entry.machine.terminal();
            if *sent == Some(term.version()) || !crate::computers::addon::may_use(*player, *id) {
                continue;
            }
            *sent = Some(term.version());
            frames.push((*player, frame(*id, &term, entry.machine.is_on())));
        }
        if !frames.is_empty()
            && let Some(at) = self.trace.take()
        {
            eprintln!("mainframe: input to frame {:.1} ms", at.elapsed().as_secs_f64() * 1000.0);
        }
        frames
    }
}
