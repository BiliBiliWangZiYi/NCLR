// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Colours as the editor picks and writes them.

pub type Rgb = [u8; 3];

pub fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn from_hex(text: &str) -> Option<Rgb> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// Hue, saturation and value, each from 0 to 1.
pub fn to_hsv(color: Rgb) -> [f32; 3] {
    let [r, g, b] = color.map(|v| f32::from(v) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = most - least;
    let hue = if d < 1.0e-6 {
        0.0
    } else if most == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if most == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [hue / 6.0, if most < 1.0e-6 { 0.0 } else { d / most }, most]
}

pub fn from_hsv([h, s, v]: [f32; 3]) -> Rgb {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        let light = v - v * s * k.min(4.0 - k).clamp(0.0, 1.0);
        (light * 255.0).round().clamp(0.0, 255.0) as u8
    })
}

pub fn solid([r, g, b]: Rgb) -> u32 {
    u32::from_be_bytes([255, r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_back_the_same() {
        for color in [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255], [12, 200, 99], [181, 68, 30], [123, 79, 163]] {
            assert_eq!(from_hsv(to_hsv(color)), color);
            assert_eq!(from_hex(&hex(color)), Some(color));
        }
        assert_eq!(from_hex("#12345"), None);
        assert_eq!(from_hex("+12345"), None);
    }
}
