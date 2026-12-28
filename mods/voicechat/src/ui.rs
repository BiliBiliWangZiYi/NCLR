use super::State;
use mod_api::DrawContext;
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Page {
    #[default]
    Hud,
    Home,
    Settings,
    Players,
    Groups,
}
#[derive(Clone, Copy)]
pub enum Action {
    Go(Page),
    Link,
    Talk,
    Set(u8, u8),
    Slide(u8),
    Next(bool),
    Group(u8),
    Noop,
}
use Action::*;
type Rect = [f32; 4];
struct Canvas<'a> {
    d: &'a mut dyn DrawContext,
    hits: &'a mut Vec<(Action, Rect)>,
    w: f32,
    h: f32,
}
const WHITE: u32 = 0xffffffff;
const BLACK: u32 = 0xff101010;
impl Canvas<'_> {
    fn hit(&mut self, [x, y, w, h]: Rect, a: Action) {
        self.hits
            .push((a, [x / self.w, y / self.h, w / self.w, h / self.h]))
    }
    fn label(&mut self, x: f32, y: f32, t: &str, c: u32) {
        let width = self.d.text_width(t);
        self.d.text(t, [x - width * 0.5, y - 4.], c, c != BLACK);
    }
    fn bevel(&mut self, [x, y, w, h]: Rect, light: bool, selected: bool) {
        let (top, face, base) = if light {
            (WHITE, 0xffc6c6c6, 0xff555555)
        } else if selected {
            (0xff434343, 0xff505050, 0xff929292)
        } else {
            (0xffaaaaaa, 0xff747474, 0xff454545)
        };
        self.d.fill([x, y, w, h], BLACK);
        self.d.fill([x + 1., y + 1., w - 2., h - 2.], base);
        self.d.fill([x + 1., y + 1., w - 3., h - 3.], top);
        self.d.fill([x + 2., y + 2., w - 4., h - 4.], face)
    }
    fn button(&mut self, r: Rect, t: &str, a: Action, on: bool) {
        self.hit(r, a);
        self.bevel(r, false, on);
        self.label(
            r[0] + r[2] / 2.,
            r[1] + r[3] / 2.,
            t,
            if on { 0xffffff88 } else { WHITE },
        )
    }
    fn slider(&mut self, [x, y, w, h]: Rect, t: &str, k: u8, v: u8) {
        self.hit([x, y, w, h], Slide(k));
        self.d.fill([x, y, w, h], BLACK);
        self.d.fill([x + 1., y + 1., w - 2., h - 2.], 0xff373737);
        let frac = if k == 3 {
            (65. - v as f32) / 45.
        } else {
            v as f32 / 200.
        };
        self.bevel([x + (w - 8.) * frac, y, 8., h], false, false);
        let text = if k == 3 {
            format!("{t}  -{v} dB")
        } else {
            format!("{t}  {v}%")
        };
        self.label(x + w / 2., y + h / 2., &text, WHITE)
    }
    fn selector(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str) {
        self.button([x, y, h, h], "<", Next(false), false);
        self.button([x + w - h, y, h, h], ">", Next(true), false);
        self.d.fill([x + h + 1., y, w - 2. * h - 2., h], 0xff252525);
        let mut title = t;
        while !title.is_empty() && self.d.text_width(title) > w - 2. * h - 6. {
            title = &title[..title.char_indices().next_back().unwrap().0]
        }
        self.label(x + w / 2., y + h / 2., title, WHITE)
    }
}
impl State {
    pub fn draw(&mut self, d: &mut dyn DrawContext) {
        use Page::*;
        let [w, h] = d.size();
        if w <= 0. || h <= 0. {
            return;
        }
        self.hits.clear();
        let mut c = Canvas {
            d,
            w,
            h,
            hits: &mut self.hits,
        };
        let v = self.panel.values;
        let live = self.enabled && self.status == 2;
        let active = live && (self.finger.is_some() || v[6] != 0);
        let state = match self.status {
            255 => "需升级宿主",
            _ if !self.enabled => "语音关闭",
            2 if active => "说话中",
            2 => ["按住说话", "自由麦", "按住耳语", "已静音"][v[0].min(3) as usize],
            3 => "网络错误",
            4 => "麦克风受限",
            5 => "密钥超时",
            6 => "地址不同",
            7 => "参数错误",
            8 => "认证超时",
            9 => "确认超时",
            10 => "心跳超时",
            11 => "暂停过久",
            _ => "连接中",
        };
        if self.page == Hud {
            let size = (h * 0.105).clamp(20., 34.).round();
            let x = (w * 0.025).round() + size + 1.;
            let y = h - size - 3.;
            let color = if active {
                0xff74ff74
            } else if !live || v[0] == 3 {
                0xffff7777
            } else {
                WHITE
            };
            c.d.fill([x - size - 1., y, size, size], 0x99000000);
            c.d.fill([x, y, 49., size], 0x99000000);
            let a = x - size / 2. - 1.;
            let b = y + size / 2. - 7.;
            for [dx, dy, r, s] in [
                [-2., 1., 4., 7.],
                [-1., 0., 2., 9.],
                [-4., 5., 1., 5.],
                [3., 5., 1., 5.],
                [-3., 10., 6., 1.],
                [-1., 11., 2., 2.],
                [-3., 13., 6., 1.],
            ] {
                c.d.fill([a + dx, b + dy, r, s], color);
            }
            if !live || v[0] == 3 {
                for i in 0..11 {
                    let i = i as f32;
                    c.d.fill([a - 6. + i, b + 11. - i, 2., 2.], 0xffff3030)
                }
            }
            c.hit([x - size - 1., y, size, size], Go(Home));
            c.hit(
                [x, y, 49., size],
                if live && matches!(v[0], 0 | 2) {
                    Talk
                } else {
                    Go(Home)
                },
            );
            c.label(x + 24., y + size / 2., state, color);
            if active {
                c.d.fill(
                    [x, y + size - 2., 49. * v[7].min(80) as f32 / 80., 2.],
                    color,
                )
            }
            return;
        }
        c.d.fill([0., 0., w, h], 0x78000000);
        let rows = if self.page == Settings && live {
            7.
        } else if live {
            4.
        } else {
            2.
        };
        let step = ((h - 28.) / rows).clamp(14., 25.).floor();
        let width = (w - 12.).min(if rows == 7. { 248. } else { 196. });
        let height = rows * step + 24.;
        let x = ((w - width) / 2.).floor() + 6.;
        let y = ((h - height) / 2.).floor() + 19.;
        let inner = width - 12.;
        let half = (inner - 2.) / 2.;
        let bh = step - 2.;
        c.bevel([x - 6., y - 19., width, height], true, false);
        c.label(
            w / 2.,
            y - 9.,
            match self.page {
                _ if !live => "语音聊天",
                Settings => "语音聊天设置",
                Groups => "语音群组",
                Players => "玩家音量",
                _ => "语音聊天",
            },
            BLACK,
        );
        let row = |i: f32| [x, y + i * step, inner, bh];
        let pair = |i: f32, j: f32| [x + j * (half + 2.), y + i * step, half, bh];
        if !live {
            c.label(w / 2., y + bh / 2., state, BLACK);
            c.button(
                pair(1., 0.),
                if !self.enabled {
                    "开启语音"
                } else if self.status > 2 {
                    "重试"
                } else {
                    "取消连接"
                },
                Link,
                false,
            );
            c.button(pair(1., 1.), "关闭", Go(Hud), false);
        } else {
            match self.page {
                Home | Hud => {
                    c.button(pair(0., 0.), "设置", Go(Settings), false);
                    c.button(
                        pair(0., 1.),
                        "群组",
                        Go(Groups),
                        self.groups.current.is_some(),
                    );
                    c.button(
                        pair(1., 0.),
                        if v[0] == 3 { "取消静音" } else { "静音" },
                        Set(0, if v[0] == 3 { 0 } else { 3 }),
                        v[0] == 3,
                    );
                    c.button(pair(1., 1.), "玩家音量", Go(Players), false);
                    c.button(row(2.), "断开语音", Link, false);
                    c.button(row(3.), "完成", Go(Hud), false);
                }
                Settings => {
                    for (i, t) in ["按住", "自由麦", "耳语", "静音"].iter().enumerate() {
                        let q = (inner + 2.) / 4.;
                        c.button(
                            [x + i as f32 * q, y, q - 2., bh],
                            t,
                            Set(0, i as u8),
                            v[0] == i as u8,
                        )
                    }
                    for (i, t) in [(1, "麦克风增益"), (2, "语音音量"), (3, "激活阈值")]
                    {
                        c.slider(row(i as f32), t, i, v[i as usize])
                    }
                    c.button(
                        pair(4., 0.),
                        if v[4] == 1 {
                            "方向音效 开"
                        } else {
                            "方向音效 关"
                        },
                        Set(4, v[4] ^ 1),
                        v[4] == 1,
                    );
                    c.button(
                        pair(4., 1.),
                        if v[5] == 1 {
                            "低频过滤 开"
                        } else {
                            "低频过滤 关"
                        },
                        Set(5, v[5] ^ 1),
                        v[5] == 1,
                    );
                    c.button(row(5.), "调整玩家音量", Go(Players), false);
                    c.button(row(6.), "完成", Go(Home), false);
                }
                Players => {
                    if let Some((_, name, vol)) = self.panel.people.get(self.panel.idx) {
                        c.selector(x, y, inner, bh, name);
                        c.slider(row(1.), "玩家音量", 6, *vol);
                        c.button(row(2.), "恢复默认音量", Set(6, 100), false)
                    } else {
                        c.label(w / 2., y + step, "暂无发言者", BLACK)
                    }
                    c.button(row(3.), "完成", Go(Home), false);
                }
                Groups => {
                    let g = &self.groups;
                    let entry = g.list.get(g.selected);
                    c.selector(x, y, inner, bh, entry.map_or("暂无群组", |e| &e.1));
                    let joined = entry.is_some_and(|e| Some(e.0) == g.current);
                    c.label(
                        w / 2.,
                        y + step + bh / 2.,
                        g.notice.unwrap_or(if joined {
                            "已加入此群组"
                        } else {
                            "* 表示需要密码"
                        }),
                        BLACK,
                    );
                    let q = (inner + 2.) / 3.;
                    for (i, (t, op)) in [("创建", 4), ("加入", 2), ("退出", 3)].iter().enumerate()
                    {
                        c.button(
                            [x + i as f32 * q, y + step * 2., q - 2., bh],
                            t,
                            Group(*op),
                            false,
                        )
                    }
                    c.button(row(3.), "完成", Go(Home), false)
                }
            }
        }
        c.hit([x - 6., y - 19., width, height], Noop);
    }
}
