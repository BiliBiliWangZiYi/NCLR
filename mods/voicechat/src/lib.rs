use mod_api::{
    ClientHost, ClientTickPreEvent, ConfigPath, Flow, GuiRenderPostEvent, Hooks, Registrar,
    RegistrationContext, TouchInputEvent,
};
use std::sync::Mutex;
mod groups;
mod panel;
mod ui;
use ui::{Action, Page};
#[derive(Default)]
struct State {
    panel: panel::Panel,
    groups: groups::Groups,
    since: u64,
    finger: Option<u64>,
    status: u8,
    tick: u8,
    covered: bool,
    page: Page,
    hits: Vec<(Action, [f32; 4])>,
    drag: Option<(u64, u8, [f32; 4])>,
    captured: Vec<u64>,
    enabled: bool,
    seen: bool,
    attached: Option<bool>,
    can_hold: bool,
}
#[derive(Default)]
pub struct VoiceChat(Mutex<State>);
const PORT: &str = "voice_v1.bin";
fn send(h: &dyn ClientHost, op: u8) {
    // Version, command, compatibility and wire IDs for mic/player/group/location/auth/ack/ping/keepalive/check/ack.
    let _ = h.data_files().write(
        &ConfigPath::new(PORT).unwrap(),
        &[1, op, 20, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    );
}
#[mod_api::horizon_mod]
impl Hooks for VoiceChat {
    fn register(&self, _r: &mut dyn Registrar, _cx: &RegistrationContext) {}
    fn client_tick_pre(&self, h: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        let mut s = self.0.lock().unwrap();
        if !h.on("voicechat") {
            if s.enabled {
                send(h, 0)
            }
            *s = State::default();
            return;
        }
        // ClientTickPre runs on screens too. The native link owns the actual
        // server lifetime. Never close its authenticated socket for a screen.
        let covered = !h.playing();
        let transition = covered != s.covered;
        if transition {
            s.covered = covered;
            s.close();
            s.captured.clear();
            s.finger = None;
        }
        if covered && !s.enabled {
            return;
        }
        s.tick = s.tick.wrapping_add(1);
        let expired = s.finger.is_some() && h.millis().saturating_sub(s.since) > 60000;
        if expired {
            s.finger = None
        }
        if s.seen && !transition && !expired && s.tick % 4 != 0 {
            return;
        }
        s.seen = true;
        let reply = h.data_files().read(&ConfigPath::new(PORT).unwrap());
        let (attached, can_hold) = match reply.as_deref() {
            Ok([1, _, flag]) => (Some(*flag != 0), *flag >= 2),
            Ok([1, _]) => (None, false), // 0.2.1 host: no attachment flag.
            _ => (Some(false), false),
        };
        s.attached = attached;
        s.can_hold = can_hold;
        s.status = match reply.as_deref() {
            Ok([1, v, ..]) => *v,
            _ => 255,
        };
        if s.status == 0 && s.attached != Some(true) {
            // No game connection (old hosts report only state 0). Revoke the
            // previous server's opt-in, so a newly joined server stays off.
            if s.enabled {
                *s = State {
                    seen: true,
                    covered,
                    ..Default::default()
                }
            }
            return;
        }
        if s.status == 255 {
            if s.enabled {
                *s = State {
                    seen: true,
                    status: 255,
                    covered,
                    ..Default::default()
                }
            }
            return;
        }
        if s.attached != Some(true) {
            s.attached = None;
        }
        if !s.enabled || s.status > 2 {
            s.finger = None;
            return;
        }
        if s.status == 0 {
            // A new host is still attached, but a configuration change
            // replaced the voice session. Re-subscribe while keeping opt-in.
            s.finger = None;
        } else if s.status == 2 {
            s.panel.open = s.page == Page::Players;
            s.panel.refresh(h);
            if covered && s.panel.values[0] == 1 && !s.can_hold {
                // Old host: command 1 cannot suppress free-microphone
                // activation. Fall back to push-to-talk while covered.
                s.set(h, 0, 0);
            }
            if !covered {
                s.groups.poll(h)
            }
        }
        let op = if covered && s.can_hold && s.status == 2 {
            3
        } else if !covered && s.finger.is_some() {
            2
        } else {
            1
        };
        send(h, op);
    }
    fn touch_input(&self, h: &mut dyn ClientHost, e: &mut TouchInputEvent) -> Flow {
        if !h.on("voicechat") || !h.playing() {
            return Flow::Continue;
        }
        let mut s = self.0.lock().unwrap();
        let [x, y] = e.point;
        if e.phase == 0 {
            let hit = s
                .hits
                .iter()
                .copied()
                .find(|(_, [a, b, w, t])| x >= *a && x < a + w && y >= *b && y < b + t);
            if hit.is_none() && s.page == Page::Hud {
                return Flow::Continue;
            }
            s.captured.push(e.id);
            if let Some((action, r)) = hit {
                s.act(h, e.id, action, r, x)
            } else {
                s.close()
            }
        } else if !s.captured.contains(&e.id) {
            return Flow::Continue;
        }
        e.cancelled = true;
        if let Some((id, key, r)) = s.drag
            && id == e.id
            && e.phase == 1
        {
            s.slide(h, key, r, x)
        }
        if e.phase >= 2 {
            s.captured.retain(|id| *id != e.id);
            if s.finger == Some(e.id) {
                s.finger = None;
                send(h, 1)
            }
            if s.drag.is_some_and(|d| d.0 == e.id) {
                s.drag = None
            }
        }
        Flow::Continue
    }
    fn gui_render_post(&self, h: &dyn ClientHost, e: &mut GuiRenderPostEvent<'_>) {
        if h.on("voicechat") && h.playing() {
            let mut s = self.0.lock().unwrap();
            if s.seen {
                s.draw(e.batch)
            }
        }
    }
}
impl State {
    fn close(&mut self) {
        self.page = Page::Hud;
        self.hits.clear();
        self.drag = None
    }
    fn set(&mut self, h: &dyn ClientHost, key: u8, v: u8) {
        let mut b = vec![key, v];
        if key == 6 {
            let Some((id, _, vol)) = self.panel.people.get_mut(self.panel.idx) else {
                return;
            };
            if *vol == v {
                return;
            }
            *vol = v;
            b.extend_from_slice(id);
        } else if [key, v] != [0, 1] {
            self.panel.values[key as usize] = v;
        }
        let _ = h.data_files().write(&panel::path(), &b);
    }
    fn slide(&mut self, h: &dyn ClientHost, key: u8, [a, _, w, _]: [f32; 4], x: f32) {
        let t = ((x - a) / w).clamp(0., 1.);
        let v = if key == 3 {
            65 - (45. * t).round() as u8
        } else {
            (200. * t).round() as u8
        };
        if key == 6 || self.panel.values[key as usize] != v {
            self.set(h, key, v)
        }
    }
    fn act(&mut self, h: &dyn ClientHost, id: u64, action: Action, r: [f32; 4], x: f32) {
        use Action::*;
        if self.drag.is_some() {
            return;
        }
        match action {
            Noop => {}
            Go(p) => {
                if self.finger.take().is_some() {
                    send(h, 1)
                }
                self.close();
                self.page = p;
                if p == Page::Players {
                    self.panel.open = true;
                    self.panel.refresh(h)
                }
            }
            Link if self.status != 255 => {
                let start = !self.enabled || self.status > 2;
                if self.enabled {
                    send(h, 0)
                }
                *self = State {
                    seen: true,
                    enabled: start,
                    status: u8::from(start),
                    captured: vec![id],
                    ..Default::default()
                };
                if start {
                    send(h, 1)
                }
            }
            _ if !self.enabled || self.status != 2 => return,
            Talk if self.finger.is_none() && matches!(self.panel.values[0], 0 | 2) => {
                self.since = h.millis();
                self.finger = Some(id);
                send(h, 2)
            }
            Set(k, v) => self.set(h, k, v),
            Slide(k) => {
                self.drag = Some((id, k, r));
                self.slide(h, k, r, x)
            }
            Next(forward) => {
                let (idx, n) = if self.page == Page::Groups {
                    (self.groups.selected, self.groups.list.len())
                } else {
                    (self.panel.idx, self.panel.people.len())
                };
                if n == 0 {
                    return;
                }
                let next = (idx + if forward { 1 } else { n - 1 }) % n;
                if self.page == Page::Groups {
                    self.groups.selected = next;
                    self.groups.notice = None
                } else {
                    self.panel.idx = next
                }
            }
            Group(op) => {
                let mut b = vec![op];
                if op == 2 {
                    let Some((key, title)) = self.groups.list.get(self.groups.selected) else {
                        return;
                    };
                    b.extend(key);
                    if title.starts_with('*') {
                        b[0] = 5
                    } else {
                        b.push(0)
                    }
                }
                self.groups.notice = None;
                let _ = h.data_files().write(&groups::path(), &b);
            }
            _ => {}
        }
    }
}
