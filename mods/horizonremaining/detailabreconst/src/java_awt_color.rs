//! `java.awt.Color`, the colour type the Java mod passes around (JDK, not a mod file): the parts
//! the mod calls. Colours are packed ARGB as `getRGB()` returns them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(u32);

impl Color {
    pub const WHITE: Color = Color(0xFFFF_FFFF);

    /// `new Color(r, g, b)`: opaque. Components are clamped as AWT would refuse them; the mod only
    /// passes 0..=255.
    pub fn rgb(r: i32, g: i32, b: i32) -> Self {
        Self::rgba(r, g, b, 255)
    }

    /// `new Color(r, g, b, a)`.
    pub fn rgba(r: i32, g: i32, b: i32, a: i32) -> Self {
        let c = |v: i32| v.clamp(0, 255) as u32;
        Color((c(a) << 24) | (c(r) << 16) | (c(g) << 8) | c(b))
    }

    /// `new Color(rgb)`: the low 24 bits, opaque.
    pub fn from_rgb(rgb: i32) -> Self {
        Color(0xFF00_0000 | (rgb as u32 & 0xFF_FFFF))
    }

    /// `new Color(argb, true)`.
    pub fn from_argb(argb: i32) -> Self {
        Color(argb as u32)
    }

    pub fn get_red(self) -> i32 {
        ((self.0 >> 16) & 0xFF) as i32
    }
    pub fn get_green(self) -> i32 {
        ((self.0 >> 8) & 0xFF) as i32
    }
    pub fn get_blue(self) -> i32 {
        (self.0 & 0xFF) as i32
    }
    pub fn get_alpha(self) -> i32 {
        (self.0 >> 24) as i32
    }
    /// `getRGB()`: packed ARGB.
    pub fn get_rgb(self) -> i32 {
        self.0 as i32
    }
}
