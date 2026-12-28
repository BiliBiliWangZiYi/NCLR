use mod_api::{ClientHost, ConfigPath, DrawContext};
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub values: [u8; 8],
    people: Vec<(Vec<u8>, String, u8)>,
    idx: usize,
}
fn path() -> ConfigPath {
    ConfigPath::new("voice_options.bin").unwrap()
}
impl Panel {
    pub fn refresh(&mut self, h: &dyn ClientHost) {
        let Ok(buf) = h.data_files().read(&path()) else {
            return;
        };
        if buf.len() < 8 {
            return;
        }
        self.values.copy_from_slice(&buf[..8]);
        if !self.open {
            return;
        }
        self.people.clear();
        let mut data = &buf[8..];
        while data.len() >= 18 {
            let n = data[17] as usize;
            if data.len() < 18 + n {
                break;
            }
            let name = if n == 0 {
                format!("{:02X}{:02X}{:02X}", data[0], data[1], data[2])
            } else {
                String::from_utf8_lossy(&data[18..18 + n])
                    .chars()
                    .take(12)
                    .collect()
            };
            self.people.push((data[..16].to_vec(), name, data[16]));
            data = &data[18 + n..];
        }
        self.idx = self.idx.min(self.people.len().saturating_sub(1));
    }
    pub fn tap(&mut self, h: &dyn ClientHost, x: f32, y: f32) -> bool {
        if (0.55..0.635).contains(&x) && (0.08..0.2).contains(&y) {
            self.open = !self.open;
            self.refresh(h);
            return true;
        }
        if !self.open || !(0.24..0.76).contains(&x) || !(0.22..0.86).contains(&y) {
            return false;
        }
        let row = ((y - 0.22) / 0.08) as usize;
        let right = x >= 0.50;
        let step = |n: u8| {
            if right {
                n.saturating_add(10).min(200)
            } else {
                n.saturating_sub(10)
            }
        };
        let mut b = vec![row as u8];
        match row {
            0 => b.push(((x - 0.24) / 0.13) as u8),
            1 | 2 => b.push(step(self.values[row])),
            3 => b.push(if right {
                (self.values[3] + 5).min(65)
            } else {
                self.values[3].saturating_sub(5).max(20)
            }),
            4 | 5 => b.push(1 - self.values[row].min(1)),
            6 if !self.people.is_empty() => {
                let n = self.people.len();
                self.idx = (self.idx + if right { 1 } else { n - 1 }) % n;
                return true;
            }
            7 if !self.people.is_empty() => {
                let (id, _, v) = &self.people[self.idx];
                b[0] = 6;
                b.push(step(*v));
                b.extend(id)
            }
            _ => return true,
        }
        let _ = h.data_files().write(&path(), &b);
        self.refresh(h);
        true
    }
    pub fn draw(&self, d: &mut dyn DrawContext) {
        let [w, h] = d.size();
        d.fill([0.55 * w, 0.08 * h, 0.085 * w, 0.115 * h], 0xdf203550);
        d.text("设置", [0.55 * w + 3., 0.14 * h - 4.], 0xffffffff, true);
        if !self.open {
            return;
        }
        let v = self.values;
        d.fill([w * 0.24, h * 0.22, w * 0.52, h * 0.64], 0xf0111c2f);
        for (i, t) in ["按住", "自由麦", "耳语", "静音"].iter().enumerate() {
            let x = w * (0.24 + 0.13 * i as f32);
            if v[0] == i as u8 {
                d.fill([x, h * 0.22, w * 0.13, h * 0.08], 0xff157963)
            }
            d.text(t, [x + 4., h * 0.26 - 4.], 0xffffffff, true);
        }
        let flag = |i: usize| if v[i] != 0 { "开启" } else { "关闭" };
        let who = self.people.get(self.idx);
        for (i, t) in [
            format!("麦克风 {}%", v[1]),
            format!("语音音量 {}%", v[2]),
            format!("触发阈值 -{} dB", v[3]),
            format!("方向音效 {}", flag(4)),
            format!("低频过滤 {}", flag(5)),
            who.map_or("暂无发言者".into(), |(_, n, _)| n.clone()),
            who.map_or("玩家音量".into(), |(_, _, v)| format!("玩家音量 {v}%")),
        ]
        .iter()
        .enumerate()
        {
            let y = (0.34 + 0.08 * i as f32) * h;
            d.text(
                if i == 5 { "<" } else { "-" },
                [w * 0.26, y - 4.],
                0xff85edcf,
                true,
            );
            d.text(t, [w * 0.34, y - 4.], 0xffffffff, true);
            d.text(
                if i == 5 { ">" } else { "+" },
                [w * 0.72, y - 4.],
                0xff85edcf,
                true,
            );
        }
    }
}
