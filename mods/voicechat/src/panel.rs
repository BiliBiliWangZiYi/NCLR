use mod_api::{ClientHost, ConfigPath};
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub values: [u8; 8],
    pub people: Vec<(Vec<u8>, String, u8)>,
    pub idx: usize,
}
pub fn path() -> ConfigPath {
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
}
