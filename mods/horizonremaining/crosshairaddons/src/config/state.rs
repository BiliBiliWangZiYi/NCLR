//! `config/State.java`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Elytra,
    Rocket,
    ShieldBreak,
    ShieldIndicator,
    Indicator,
    Hitmarker,
}
