use mod_api::{ClientHost, ConfigPath};
#[derive(Default)]
pub struct Groups {
    pub list: Vec<([u8; 16], String)>,
    pub selected: usize,
    pub current: Option<[u8; 16]>,
    pub notice: Option<&'static str>,
}
pub fn path() -> ConfigPath {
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
}
