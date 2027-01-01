//! Pure GUI-darkening rule for Dark Mode Everywhere.
//!
//! Upstream `dark_position_tex.fsh` divides neutral GUI colours by its
//! `DivideFactor` (5.5 in the shipped shader) and eases the divisor toward 1.0
//! for saturated colours. Horizon's `DrawContext::fill` composites a
//! straight-alpha black quad over the screen panel, so a mode's divisor becomes
//! `alpha = round(255 * (1 - 1 / divisor))`. The module holds no `mod_api`
//! types, which keeps the rule testable on its own.
//!
//! The same module holds the jar's client config model: the `enabled` toggle
//! (`config.darkmodeeverywhere.enabled`) and the five-mode selector
//! (`gui.darkmodeeverywhere.*`), plus the `/darkmodeeverywhere` command parser
//! the in-game readback uses.

/// Upstream `DivideFactor` of the shipped dark fragment shader.
pub const DARK_DIVIDE_FACTOR: f32 = 5.5;

/// The jar's `en_us.json` lang key naming the default dark mode.
pub const DARK_KEY: &str = "gui.darkmodeeverywhere.dark_mode";

/// The jar's `en_us.json` lang key naming the enabled toggle.
pub const ENABLED_KEY: &str = "config.darkmodeeverywhere.enabled";

/// The five GUI shading modes the jar's lang file names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DarkMode {
    /// Default darkening: upstream's `DivideFactor = 5.5`.
    Dark,
    /// No darkening (divisor 1.0, transparent overlay).
    Light,
    /// Stepped darkening tiers beside the default.
    PerfectDark,
    /// Stepped darkening tiers beside the default.
    LessPerfectDark,
    /// Stepped darkening tiers beside the default.
    ToastedLight,
}

impl DarkMode {
    /// The five modes in selector order.
    pub const ALL: [Self; 5] = [
        Self::Dark,
        Self::Light,
        Self::PerfectDark,
        Self::LessPerfectDark,
        Self::ToastedLight,
    ];

    /// Resolves a mode from the jar's lang key for it.
    #[must_use]
    pub fn from_lang_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.lang_key() == key)
    }

    /// The shader divisor this mode applies to neutral GUI pixels.
    #[must_use]
    pub fn divide_factor(self) -> f32 {
        match self {
            Self::Dark => DARK_DIVIDE_FACTOR,
            Self::Light => 1.0,
            Self::PerfectDark => 15.0,
            Self::LessPerfectDark => 3.0,
            Self::ToastedLight => 1.5,
        }
    }

    /// Straight-alpha black overlay matching this mode's divisor.
    #[must_use]
    pub fn overlay_argb(self) -> u32 {
        overlay_argb(self)
    }

    /// The mode's selector id (the word `/darkmodeeverywhere mode` takes).
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::PerfectDark => "perfect_dark",
            Self::LessPerfectDark => "less_perfect_dark",
            Self::ToastedLight => "toasted_light",
        }
    }

    /// The jar's lang key naming this mode.
    #[must_use]
    pub fn lang_key(self) -> &'static str {
        match self {
            Self::Dark => "gui.darkmodeeverywhere.dark_mode",
            Self::Light => "gui.darkmodeeverywhere.light_mode",
            Self::PerfectDark => "gui.darkmodeeverywhere.perfect_dark",
            Self::LessPerfectDark => "gui.darkmodeeverywhere.less_perfect_dark",
            Self::ToastedLight => "gui.darkmodeeverywhere.toasted_light",
        }
    }

    /// The mode named by a selector id or one of the jar's lang keys.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.id() == id)
            .or_else(|| Self::from_lang_key(id))
    }

    /// The mode's index in the selector order (0..5).
    #[must_use]
    pub fn index(self) -> u8 {
        match self {
            Self::Dark => 0,
            Self::Light => 1,
            Self::PerfectDark => 2,
            Self::LessPerfectDark => 3,
            Self::ToastedLight => 4,
        }
    }

    /// The mode at a selector index; an out-of-range index reads as the default.
    #[must_use]
    pub fn from_index(index: u8) -> Self {
        Self::ALL
            .get(usize::from(index))
            .copied()
            .unwrap_or(Self::Dark)
    }
}

/// The client's live shading state: whether the overlay is on and which mode it uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Whether the darkening overlay is drawn at all (`config.darkmodeeverywhere.enabled`).
    pub enabled: bool,
    /// Which shading mode is selected.
    pub mode: DarkMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: DarkMode::Dark,
        }
    }
}

impl Settings {
    /// The straight-alpha overlay colour drawn for these settings; 0 when disabled.
    #[must_use]
    pub fn overlay_argb(self) -> u32 {
        if self.enabled {
            self.mode.overlay_argb()
        } else {
            0
        }
    }

    /// The `/darkmodeeverywhere status` readback line.
    #[must_use]
    pub fn status_line(self) -> String {
        format!(
            "darkmodeeverywhere: status enabled={} mode={}",
            self.enabled,
            self.mode.id()
        )
    }
}

/// What one `/darkmodeeverywhere ...` command line changes and answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutcome {
    /// The settings after the command.
    pub settings: Settings,
    /// The chat readback line.
    pub reply: String,
}

const MODES_LIST: &str = "dark, light, perfect_dark, less_perfect_dark, toasted_light";

const USAGE: &str = "darkmodeeverywhere: usage: darkmodeeverywhere status | mode <dark|light|perfect_dark|less_perfect_dark|toasted_light> | enabled <true|false> | on | off";

/// Parses one `/darkmodeeverywhere ...` line; `None` when the line is not this mod's.
#[must_use]
pub fn handle_command(line: &str, current: Settings) -> Option<CommandOutcome> {
    let line = line.trim();
    let line = line.strip_prefix('/').unwrap_or(line);
    let rest = line.strip_prefix("darkmodeeverywhere")?;
    if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let args: Vec<&str> = rest.split_whitespace().collect();
    let outcome = match args.as_slice() {
        ["status"] => CommandOutcome {
            settings: current,
            reply: current.status_line(),
        },
        ["mode", id] => match DarkMode::from_id(id) {
            Some(mode) => {
                let settings = Settings { mode, ..current };
                CommandOutcome {
                    settings,
                    reply: format!(
                        "darkmodeeverywhere: mode={} enabled={}",
                        settings.mode.id(),
                        settings.enabled
                    ),
                }
            }
            None => CommandOutcome {
                settings: current,
                reply: format!("darkmodeeverywhere: unknown mode '{id}'; modes: {MODES_LIST}"),
            },
        },
        ["enabled", value] if *value == "true" || *value == "false" => {
            let settings = Settings {
                enabled: *value == "true",
                ..current
            };
            CommandOutcome {
                settings,
                reply: format!(
                    "darkmodeeverywhere: enabled={} mode={}",
                    settings.enabled,
                    settings.mode.id()
                ),
            }
        }
        ["on"] => {
            let settings = Settings {
                enabled: true,
                ..current
            };
            CommandOutcome {
                settings,
                reply: format!(
                    "darkmodeeverywhere: enabled={} mode={}",
                    settings.enabled,
                    settings.mode.id()
                ),
            }
        }
        ["off"] => {
            let settings = Settings {
                enabled: false,
                ..current
            };
            CommandOutcome {
                settings,
                reply: format!(
                    "darkmodeeverywhere: enabled={} mode={}",
                    settings.enabled,
                    settings.mode.id()
                ),
            }
        }
        _ => CommandOutcome {
            settings: current,
            reply: USAGE.to_owned(),
        },
    };
    Some(outcome)
}

/// Converts a mode's divisor into the `0xAARRGGBB` black overlay colour.
///
/// A divisor of 1.0 darkens nothing, so its alpha is zero.
#[must_use]
pub fn overlay_argb(mode: DarkMode) -> u32 {
    let alpha = 255.0 * (1.0 - 1.0 / mode.divide_factor());
    let alpha = alpha.round().clamp(0.0, 255.0) as u32;
    alpha << 24
}

/// Returns the GUI panel rectangle when it is finite and has positive area.
#[must_use]
pub fn panel_rect(rect: [f32; 4]) -> Option<[f32; 4]> {
    let [x, y, w, h] = rect;
    (x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0)
        .then_some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_mode_alpha_matches_upstream_divide_factor() {
        // 255 * (1 - 1/5.5) = 208.636... -> 209 (0xD1).
        assert_eq!(DarkMode::Dark.overlay_argb(), 0xD1_00_00_00);
        assert_eq!(overlay_argb(DarkMode::Dark), 0xD1_00_00_00);
    }

    #[test]
    fn light_mode_draws_no_overlay_and_darker_modes_are_monotonic() {
        assert_eq!(DarkMode::Light.overlay_argb(), 0x00_00_00_00);
        let light = (DarkMode::ToastedLight.overlay_argb() >> 24) & 0xFF;
        let dark = (DarkMode::Dark.overlay_argb() >> 24) & 0xFF;
        let perfect = (DarkMode::PerfectDark.overlay_argb() >> 24) & 0xFF;
        assert!(light < dark && dark < perfect, "{light} {dark} {perfect}");
        assert_eq!(DarkMode::ToastedLight.overlay_argb(), 0x55_00_00_00);
        assert_eq!(DarkMode::LessPerfectDark.overlay_argb(), 0xAA_00_00_00);
        assert_eq!(DarkMode::PerfectDark.overlay_argb(), 0xEE_00_00_00);
    }

    #[test]
    fn lang_keys_map_to_the_five_jar_modes() {
        assert_eq!(DarkMode::from_lang_key(DARK_KEY), Some(DarkMode::Dark));
        assert_eq!(
            DarkMode::from_lang_key("gui.darkmodeeverywhere.light_mode"),
            Some(DarkMode::Light)
        );
        assert_eq!(
            DarkMode::from_lang_key("gui.darkmodeeverywhere.perfect_dark"),
            Some(DarkMode::PerfectDark)
        );
        assert_eq!(
            DarkMode::from_lang_key("gui.darkmodeeverywhere.less_perfect_dark"),
            Some(DarkMode::LessPerfectDark)
        );
        assert_eq!(
            DarkMode::from_lang_key("gui.darkmodeeverywhere.toasted_light"),
            Some(DarkMode::ToastedLight)
        );
        assert_eq!(
            DarkMode::from_lang_key("gui.darkmodeeverywhere.unknown"),
            None
        );
    }

    #[test]
    fn panel_rect_rejects_empty_or_non_finite_geometry() {
        assert_eq!(
            panel_rect([10.0, 20.0, 176.0, 166.0]),
            Some([10.0, 20.0, 176.0, 166.0])
        );
        assert_eq!(panel_rect([0.0, 0.0, 0.0, 100.0]), None);
        assert_eq!(panel_rect([0.0, 0.0, f32::NAN, 100.0]), None);
        assert_eq!(panel_rect([0.0, 0.0, -1.0, 100.0]), None);
    }

    #[test]
    fn mode_ids_round_trip_for_the_five_modes() {
        for (id, mode) in [
            ("dark", DarkMode::Dark),
            ("light", DarkMode::Light),
            ("perfect_dark", DarkMode::PerfectDark),
            ("less_perfect_dark", DarkMode::LessPerfectDark),
            ("toasted_light", DarkMode::ToastedLight),
        ] {
            assert_eq!(mode.id(), id);
            assert_eq!(DarkMode::from_id(id), Some(mode));
            assert_eq!(DarkMode::from_index(mode.index()), mode);
        }
        assert_eq!(DarkMode::from_id("bogus"), None);
        assert_eq!(DarkMode::from_index(99), DarkMode::Dark);
    }

    #[test]
    fn overlay_follows_enabled_and_mode() {
        let dark = Settings::default();
        assert_eq!(dark.overlay_argb(), 0xD1_00_00_00);
        let light = Settings {
            enabled: true,
            mode: DarkMode::Light,
        };
        assert_eq!(light.overlay_argb(), 0x00_00_00_00);
        let off = Settings {
            enabled: false,
            mode: DarkMode::Dark,
        };
        assert_eq!(off.overlay_argb(), 0);
    }

    #[test]
    fn status_command_reports_the_default_state() {
        let options = Settings::default();
        let outcome = handle_command("darkmodeeverywhere status", options)
            .expect("status is one of the mod's commands");
        assert_eq!(outcome.settings, options);
        assert_eq!(
            outcome.reply,
            "darkmodeeverywhere: status enabled=true mode=dark"
        );
    }

    #[test]
    fn mode_command_switches_and_off_disables_the_overlay() {
        let base = Settings::default();
        let light = handle_command("darkmodeeverywhere mode light", base);
        let light = light.expect("mode light is ours");
        assert_eq!(light.settings.mode, DarkMode::Light);
        assert!(light.settings.enabled);
        assert_eq!(light.settings.overlay_argb(), 0);
        assert_eq!(light.reply, "darkmodeeverywhere: mode=light enabled=true");
        let off = handle_command("darkmodeeverywhere off", base).expect("off is ours");
        assert!(!off.settings.enabled);
        assert_eq!(off.settings.overlay_argb(), 0);
        assert_eq!(off.reply, "darkmodeeverywhere: enabled=false mode=dark");
        let on = handle_command("darkmodeeverywhere on", off.settings).expect("on is ours");
        assert!(on.settings.enabled);
        assert_eq!(on.settings.overlay_argb(), 0xD1_00_00_00);
        let bogus = handle_command("darkmodeeverywhere mode bogus", base);
        let bogus = bogus.expect("an unknown mode still gets a reply");
        assert_eq!(bogus.settings, base);
        assert_eq!(
            bogus.reply,
            "darkmodeeverywhere: unknown mode 'bogus'; modes: dark, light, perfect_dark, less_perfect_dark, toasted_light"
        );
        let usage = handle_command("darkmodeeverywhere", base).expect("bare usage is ours");
        assert!(usage.reply.starts_with("darkmodeeverywhere: usage"));
        assert_eq!(handle_command("gamemode creative", base), None);
        assert_eq!(handle_command("darkmodeeverywherex status", base), None);
    }

    #[test]
    fn enabled_command_toggles_the_overlay() {
        let base = Settings::default();
        let off = handle_command("darkmodeeverywhere enabled false", base)
            .expect("enabled false is ours");
        assert!(!off.settings.enabled);
        assert_eq!(off.settings.overlay_argb(), 0);
        assert_eq!(off.reply, "darkmodeeverywhere: enabled=false mode=dark");
        let on = handle_command("darkmodeeverywhere enabled true", off.settings)
            .expect("enabled true is ours");
        assert!(on.settings.enabled);
        assert_eq!(on.settings.overlay_argb(), 0xD1_00_00_00);
        assert_eq!(on.reply, "darkmodeeverywhere: enabled=true mode=dark");
        let bad = handle_command("darkmodeeverywhere enabled maybe", base)
            .expect("a malformed toggle is still our command");
        assert_eq!(bad.settings, base);
        assert!(bad.reply.starts_with("darkmodeeverywhere: usage"));
    }

    #[test]
    fn every_mode_command_selects_that_mode() {
        let base = Settings::default();
        for mode in DarkMode::ALL {
            let line = format!("darkmodeeverywhere mode {}", mode.id());
            let outcome = handle_command(&line, base).expect("mode command is ours");
            let expected = Settings {
                enabled: true,
                mode,
            };
            assert_eq!(outcome.settings, expected);
            assert_eq!(
                outcome.reply,
                format!("darkmodeeverywhere: mode={} enabled=true", mode.id())
            );
            assert_eq!(outcome.settings.overlay_argb(), mode.overlay_argb());
        }
        let slash = handle_command("/darkmodeeverywhere status", base)
            .expect("a leading slash is accepted");
        assert_eq!(
            slash.reply,
            "darkmodeeverywhere: status enabled=true mode=dark"
        );
    }
}
