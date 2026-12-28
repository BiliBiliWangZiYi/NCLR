use mod_api::{
    ClientHost, ClientTickPreEvent, ConfigPath, Flow, GuiRenderPostEvent, Hooks, Registrar,
    RegistrationContext, TouchInputEvent,
};
use std::sync::Mutex;
mod groups;
mod panel;
#[derive(Default)]
struct State {
    panel: panel::Panel,
    groups: groups::Groups,
    since: u64,
    finger: Option<u64>,
    status: u8,
    tick: u8,
    enabled: bool,
    seen: bool,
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
        if !h.on("voicechat") || !h.playing() {
            if s.enabled {
                send(h, 0)
            }
            *s = State::default();
            return;
        }
        s.tick = s.tick.wrapping_add(1);
        if !s.seen || s.tick % 5 == 0 {
            s.seen = true;
            s.status = match h
                .data_files()
                .read(&ConfigPath::new(PORT).unwrap())
                .as_deref()
            {
                Ok([1, v]) => *v,
                _ => 255,
            };
            if s.status == 255 {
                s.enabled = false
            }
            if s.enabled && s.status == 2 {
                s.groups.poll(h);
                s.panel.refresh(h)
            } else {
                s.groups = groups::Groups::default();
                s.panel = panel::Panel::default();
                s.finger = None
            }
        }
        if s.finger.is_some() && h.millis().saturating_sub(s.since) > 60000 {
            s.finger = None;
            send(h, 1)
        }
        if s.enabled && s.tick % 4 == 0 {
            send(h, if s.finger.is_some() { 2 } else { 1 })
        }
    }
    fn touch_input(&self, h: &mut dyn ClientHost, e: &mut TouchInputEvent) -> Flow {
        if !h.on("voicechat") || !h.playing() {
            return Flow::Continue;
        }
        let mut s = self.0.lock().unwrap();
        let [x, y] = e.point;
        if e.phase == 0 && s.enabled && s.status == 2 && s.panel.tap(h, x, y) {
            s.groups.open = false;
            e.cancelled = true;
            return Flow::Continue;
        }
        if e.phase == 0 && s.enabled && s.status == 2 && s.groups.tap(h, x, y) {
            s.panel.open = false;
            e.cancelled = true;
            return Flow::Continue;
        }
        if s.finger == Some(e.id) {
            e.cancelled = true;
            if e.phase != 1 {
                s.finger = None;
                send(h, 1)
            }
        } else if e.phase == 0
            && (0.72..0.92).contains(&x)
            && (0.08..0.20).contains(&y)
            && s.seen
            && s.status != 255
        {
            e.cancelled = true;
            if x < 0.78 {
                s.enabled = !s.enabled;
                s.finger = None;
                send(h, u8::from(s.enabled))
            } else if s.enabled
                && s.status == 2
                && s.finger.is_none()
                && matches!(s.panel.values[0], 0 | 2)
            {
                s.since = h.millis();
                s.finger = Some(e.id);
                send(h, 2)
            }
        }
        Flow::Continue
    }
    fn gui_render_post(&self, h: &dyn ClientHost, e: &mut GuiRenderPostEvent<'_>) {
        if !h.on("voicechat") || !h.playing() {
            return;
        }
        let s = self.0.lock().unwrap();
        if !s.seen {
            return;
        }
        let [w, b] = e.batch.size();
        let y = b * 0.08;
        let active = s.finger.is_some() || s.panel.values[6] != 0;
        if s.enabled && s.status == 2 {
            s.groups.draw(e.batch);
            s.panel.draw(e.batch)
        }
        e.batch.fill(
            [w * 0.72, y, w * 0.06, b * 0.12],
            if s.enabled { 0xd0148068 } else { 0xd0475569 },
        );
        e.batch.fill(
            [w * 0.78, y, w * 0.14, b * 0.12],
            if active { 0xee138458 } else { 0xc0121d30 },
        );
        let t = if s.status == 255 {
            "需升级宿主"
        } else if !s.enabled {
            "语音关闭"
        } else if s.status == 3 {
            "网络错误"
        } else if s.status == 4 {
            "麦克风受限"
        } else if s.status >= 5 {
            match s.status {
                5 => "密钥超时",
                6 => "地址不同",
                7 => "参数错误",
                8 => "认证超时",
                9 => "确认超时",
                10 => "心跳超时",
                11 => "暂停过久",
                _ => "连接异常",
            }
        } else if s.status != 2 {
            "连接中"
        } else if s.panel.values[0] == 3 {
            "已静音"
        } else if s.panel.values[0] == 2 {
            "按住耳语"
        } else if s.panel.values[0] == 1 && !active {
            "自由麦"
        } else if active {
            "说话中"
        } else {
            "按住说话"
        };
        e.batch.text(
            if s.enabled { "ON" } else { "OFF" },
            [w * 0.725, y + b * 0.06 - 4.],
            0xffffffff,
            true,
        );
        e.batch
            .text(t, [w * 0.79, y + b * 0.06 - 4.], 0xffffffff, true);
    }
}
