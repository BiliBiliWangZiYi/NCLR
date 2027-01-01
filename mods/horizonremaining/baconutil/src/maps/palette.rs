pub type Palette = [[u8; 4]; 256];

pub fn load(mut lookup: impl FnMut(u8) -> Option<[u8; 4]>) -> Palette {
    let mut palette = [[0; 4]; 256];
    for (id, shades) in palette.chunks_exact_mut(4).enumerate() {
        let packed = (id as u8) << 2;
        let [red, green, blue, _] = lookup(packed | 2).unwrap_or([119, 119, 119, 255]);
        let rgb = u32::from_be_bytes([0, red, green, blue]);
        for (shade, pixel) in shades.iter_mut().enumerate() {
            *pixel = rgba(packed | shade as u8, rgb);
        }
    }
    palette
}

fn rgba(p: u8, base: u32) -> [u8; 4] {
    let rgb = match p >> 2 {
        0 => 0x384050,
        4 => 0xff7915,
        35 => 0xad4c46,
        1 => 0x88b85b,
        2 => 0xefe2ad,
        62 => 0x79a48a,
        63 => 0x406956,
        7 => 0x497c38,

        _ => base,
    };
    let shade = (p & 3) as usize;
    if p >> 2 == 12 {
        return [
            [43, 65, 123, 255],
            [54, 82, 146, 255],
            [74, 105, 167, 255],
            [103, 144, 193, 255],
        ][shade];
    }
    let light = [132, 179, 223, 255][shade];
    let ch = |s: u32| (((rgb >> s) & 255) * light / 255) as u8;
    [ch(16), ch(8), ch(0), 255]
}
