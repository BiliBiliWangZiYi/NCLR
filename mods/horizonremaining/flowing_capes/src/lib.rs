//! Flowing Capes: player capes as one piece of cloth.
//!
//! The game works out where the cape hangs (crouching, armour, custom models); [`netz`] reads the
//! shoulder edge from that box, [`tuch`] simulates the cloth below it and [`netz`] builds the
//! faces again, bent along the cloth.
pub mod netz;
pub mod tuch;

use mod_api::{ClientHost, Hooks, Registrar, SettingChangedEvent, SettingSpec};
use std::cell::RefCell;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

const ID: &str = "flowing_capes";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wahl {
    pub an: bool,
    pub blockig: bool,
    pub wind: u32,
    pub schwere: f64,
    pub schwung: f64,
}
impl Default for Wahl {
    fn default() -> Self {
        Self { an: true, blockig: false, wind: 1, schwere: 1.0, schwung: 1.0 }
    }
}
static WAHL: Mutex<Option<Wahl>> = Mutex::new(None);
pub fn wahl() -> Wahl {
    WAHL.lock().unwrap_or_else(PoisonError::into_inner).unwrap_or_default()
}

static TUECHER: LazyLock<Mutex<tuch::Tuecher>> = LazyLock::new(Default::default);
pub fn tuecher() -> MutexGuard<'static, tuch::Tuecher> {
    TUECHER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a cape under construction starts: its vertices' number, who wears it, and whether another
/// building of it ran inside this one (an older cape mod asks the game again from within).
struct Bau {
    ab: usize,
    wer: (u32, usize),
    innen: bool,
}
thread_local!(static STAPEL: RefCell<Vec<Bau>> = const { RefCell::new(Vec::new()) });
/// The game starts to build `wer`'s cape behind `ab` vertices.
pub fn beginnt(ab: usize, wer: (u32, usize)) {
    STAPEL.with_borrow_mut(|s| {
        // Only the same cape can be inside; anything else is left over from a build that broke off.
        if s.last().is_some_and(|b| b.wer != wer) || s.len() > 8 {
            s.clear();
        }
        if let Some(b) = s.last_mut() {
            b.innen = true;
        }
        s.push(Bau { ab, wer, innen: false });
    });
}
/// It is built: where it starts, for the innermost building alone. A mod around it that cuts the cape
/// finer comes after.
pub fn fertig() -> Option<usize> {
    STAPEL.with_borrow_mut(|s| s.pop().filter(|b| !b.innen).map(|b| b.ab))
}

fn lies(host: &dyn ClientHost) {
    let v = Wahl::default();
    let neu = Wahl {
        an: host.setting_bool("enabled").unwrap_or(v.an),
        blockig: host.setting_choice("style") == Some(1),
        wind: host.setting_choice("wind").unwrap_or(v.wind),
        schwere: host.setting_f64("gravity").map_or(v.schwere, |x| x / 100.0),
        schwung: host.setting_f64("movement").map_or(v.schwung, |x| x / 100.0),
    };
    *WAHL.lock().unwrap_or_else(PoisonError::into_inner) = Some(neu);
}

#[derive(Default)]
pub struct FlowingCapes;

#[mod_api::horizon_mod]
impl Hooks for FlowingCapes {
    fn register(&self, registrar: &mut dyn Registrar, _: &mod_api::RegistrationContext) {
        let t = |k: &str| format!("{ID}.setting.{k}");
        for spec in [
            SettingSpec::toggle("enabled", t("enabled"), true),
            SettingSpec::choice("style", t("style"), [t("style.smooth"), t("style.blocky")], 0),
            SettingSpec::choice("wind", t("wind"), [t("wind.off"), t("wind.breeze"), t("wind.storm")], 1),
            SettingSpec::range("gravity", t("gravity"), 25.0, 200.0, 5.0, 100.0),
            SettingSpec::range("movement", t("movement"), 0.0, 200.0, 5.0, 100.0),
        ] {
            if let Err(e) = registrar.register_setting(spec) {
                eprintln!("Flowing Capes: setting not registered: {e}");
            }
        }
    }
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPreEvent) {
        let neu = WAHL.lock().unwrap_or_else(PoisonError::into_inner).is_none();
        if neu {
            lies(host);
        }
    }
    fn setting_changed(&self, _: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        // Read again at the next tick.
        *WAHL.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nur_innen_und_nichts_bleibt_haengen() {
        beginnt(4, (1, 9));
        beginnt(4, (1, 9));
        assert_eq!((fertig(), fertig(), fertig()), (Some(4), None, None));
        beginnt(4, (1, 9));
        beginnt(7, (2, 9));
        assert_eq!((fertig(), fertig()), (Some(7), None));
    }
}
