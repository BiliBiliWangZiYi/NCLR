use mod_api::{ClientHost, ConfigPath, DrawContext};
#[derive(Default)]
pub struct Groups {
    pub open: bool,
    list: Vec<([u8; 16], String)>,
    selected: usize,
    current: Option<[u8; 16]>,
    notice: Option<&'static str>,
}
fn path() -> ConfigPath {
    ConfigPath::new("voice_groups_v1.bin").unwrap()
}
impl Groups {
    pub fn poll(&mut self, h: &dyn ClientHost) {
        for _ in 0..8 {
            let Ok(msg) = h.data_files().read(&path()) else {
                break;
            };
            if msg.is_empty() {
                break;
            }
            self.on(&msg);
        }
    }
    fn on(&mut self, b: &[u8]) -> Option<()> {
        let id = |offset| -> Option<[u8; 16]> { b.get(offset..offset + 16)?.try_into().ok() };
        match b[0] {
            1 => {
                let k = id(1)?;
                let n = usize::from(*b.get(17)?);
                if n == 0 || n > 96 || b.len() != 18 + n + 5 || b[20 + n] != 0 {
                    return None;
                }
                let mut title: String = std::str::from_utf8(&b[18..18 + n])
                    .ok()?
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(12)
                    .collect();
                if b[18 + n] != 0 {
                    title.insert(0, '*');
                }
                self.list.retain(|e| e.0 != k);
                if self.list.len() < 128 {
                    self.list.push((k, title))
                }
            }
            2 => {
                let k = id(1)?;
                self.list.retain(|e| e.0 != k);
                if self.current == Some(k) {
                    self.current = None
                }
            }
            3 => {
                if *b.last()? != 0 {
                    self.notice = Some("加入失败")
                } else {
                    self.current = if *b.get(1)? != 0 { Some(id(2)?) } else { None };
                    self.notice = None
                }
            }
            4 => *self = Self::default(),
            _ => return None,
        }
        self.selected = self.selected.min(self.list.len().saturating_sub(1));
        Some(())
    }
    pub fn tap(&mut self, h: &dyn ClientHost, x: f32, y: f32) -> bool {
        if (0.64..0.715).contains(&x) && (0.08..0.20).contains(&y) {
            self.open = !self.open;
            return true;
        }
        if !self.open || !(0.48..0.92).contains(&x) || !(0.21..0.45).contains(&y) {
            return false;
        }
        let n = self.list.len();
        let mut b = vec![];
        self.notice = None;
        if y < 0.33 {
            if n > 0 {
                self.selected = (self.selected + if x < 0.70 { n - 1 } else { 1 }) % n
            }
        } else if x < 0.63 {
            b.push(4);
        } else if x < 0.78 {
            if let Some((k, title)) = self.list.get(self.selected) {
                if title.starts_with('*') {
                    b.push(5);
                    b.extend(k);
                } else {
                    b.push(2);
                    b.extend(k);
                    b.push(0)
                }
            }
        } else {
            b.push(3)
        }
        if !b.is_empty() {
            let _ = h.data_files().write(&path(), &b);
            self.notice = Some("等待服务器")
        }
        true
    }
    pub fn draw(&self, d: &mut dyn DrawContext) {
        let [w, h] = d.size();
        let mut btn = |x: f32, y: f32, width: f32, t: &str, color: u32| {
            d.fill([w * x, h * y, w * width, h * 0.115], color);
            d.text(t, [w * x + 3., h * (y + 0.057) - 4.], 0xffffffff, true);
        };
        btn(
            0.64,
            0.08,
            0.075,
            "群组",
            if self.current.is_some() {
                0xdc138458
            } else {
                0xdb203550
            },
        );
        if !self.open {
            return;
        }
        let title = self
            .list
            .get(self.selected)
            .map(|(k, s)| {
                format!(
                    "< {} {} >",
                    if self.current == Some(*k) {
                        "已加入"
                    } else {
                        ""
                    },
                    s
                )
            })
            .unwrap_or_else(|| "暂无群组".into());
        btn(0.48, 0.21, 0.44, self.notice.unwrap_or(&title), 0xeb172435);
        btn(0.48, 0.33, 0.145, "创建", 0xdf244461);
        btn(0.63, 0.33, 0.145, "加入", 0xdf146957);
        btn(0.78, 0.33, 0.14, "退出", 0xdf843c42);
    }
}
