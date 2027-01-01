//! `config.EasingStyle`.
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EasingStyle {
    Flat,
    Sine,
    Quad,
    Cubic,
    Quart,
    Quint,
    Expo,
    Circ,
    Back,
    Elastic,
}

impl EasingStyle {
    pub fn apply(self, x: f64) -> f64 {
        match self {
            EasingStyle::Flat => x,
            EasingStyle::Sine => 0.5 - (x * PI).cos() / 2.0,
            EasingStyle::Quad => x * x,
            EasingStyle::Cubic => x * x * x,
            EasingStyle::Quart => x * x * x * x,
            EasingStyle::Quint => x * x * x * x * x,
            EasingStyle::Expo => {
                if x == 0.0 { 0.0 } else { 2f64.powf(10.0 * x - 10.0) }
            }
            EasingStyle::Circ => 1.0 - (1.0 - x.powi(2)).sqrt(),
            EasingStyle::Back => 2.70158 * x * x * x - 1.70158 * x * x,
            EasingStyle::Elastic => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -2f64.powf(10.0 * x - 10.0) * ((x * 10.0 - 10.75) * ((2.0 * PI) / 3.0)).sin()
                }
            }
        }
    }
}
