//! 1:1 port of upstream `com/ezzenix/smoothgui/SmoothGui.java`'s static
//! logic core (MIT (c) Ezzenix). Field names, defaults, formulas, blocked
//! lists and the curios-compat branches are upstream's exactly. Where the
//! method took a `Screen` or a `GuiGraphicsExtractor`, the port takes the
//! facts that type would supply (the client mod API has no screen callback
//! surface); every seam is listed in the README and the honest status below.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{AnimationDirection, ModConfig, ScreenMode};

/// `MOD_ID` and `MOD_NAME`, exactly.
pub const MOD_ID: &str = "smoothgui";
pub const MOD_NAME: &str = "SmoothGui";

/// `SmoothGui.BLOCKED_SCREEN_CLASSES`, as the classes' canonical names (the
/// port has no class objects; 1.20.4+ selects `GenericMessageScreen`).
pub const BLOCKED_SCREEN_CLASSES: [&str; 6] = [
    "net.minecraft.client.gui.screens.ChatScreen",
    "net.minecraft.client.gui.screens.LevelLoadingScreen",
    "net.minecraft.client.gui.screens.GenericMessageScreen",
    "net.minecraft.client.gui.screens.multiplayer.ConnectScreen",
    "net.minecraft.client.gui.screens.ConnectScreen",
    "net.minecraft.client.gui.screens.InBedChatScreen",
];

/// `SmoothGui.BLOCKED_SCREEN_NAMES`, exactly.
pub const BLOCKED_SCREEN_NAMES: [&str; 1] = ["net.createmod.ponder.foundation.ui.PonderUI"];

/// The upstream FADE_OFFSET constant.
const FADE_OFFSET: f32 = 9.0;

/// The statics upstream keeps on `SmoothGui`, exactly: timestamps in
/// milliseconds (upstream `System.currentTimeMillis`), the partial tick,
/// the displacement and the applied flag.
struct State {
    last_screen_opened_time: i64,
    last_screen_changed_time: i64,
    partial_tick: f32,
    displacement: f32,
    applied: bool,
    /// `initialize()` also resets `ModConfig.configMode = false`.
    config: ModConfig,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn state() -> &'static Mutex<State> {
    static STATE: std::sync::LazyLock<Mutex<State>> =
        std::sync::LazyLock::new(|| Mutex::new(State::new()));
    &STATE
}

impl State {
    fn new() -> Self {
        State {
            last_screen_opened_time: 0,
            last_screen_changed_time: 0,
            partial_tick: 0.0,
            displacement: 0.0,
            applied: false,
            config: ModConfig {
                enable_animation: true,
                animation_time: 220,
                animation_scale: 1.0,
                animation_style: crate::config::EasingStyle::Back,
                animation_direction: AnimationDirection::Down,
                modify_background: true,
                background_opacity: 0.65,
                background_fade_time: 150,
                always_blur_background: false,
                repeat_same_screen: false,
                default_only_inventories: false,
                config_mode: false,
                smooth_hotbar: true,
                hotbar_speed: 35,
                screens_force_enabled: HashSet::new(),
                screens_force_disabled: HashSet::new(),
            },
        }
    }
}

/// `SmoothGui.initialize()`: load config, reset `configMode`.
pub fn initialize(config: ModConfig) {
    let mut s = state().lock().unwrap();
    s.config = config;
    s.config.config_mode = false;
}

/// Read the live config copy.
pub fn config() -> ModConfig {
    state().lock().unwrap().config.clone()
}

/// Replace the live config copy (the settings surface writes through here).
pub fn set_config(config: ModConfig) {
    state().lock().unwrap().config = config;
}

/// `SmoothGui.onRender(screen)`, on the facts the screen would supply (see
/// `should_animate_screen`).
pub fn on_render(
    screen: Option<&str>,
    is_container_screen: bool,
    has_selection_list: bool,
    in_level_or_player: bool,
) {
    // Upstream reads its statics freely; the guarded state needs the decision
    // made on one held lock, without re-entering it, so the shared decision
    // core runs on a config reference and the alpha comes from the timestamp
    // already in hand.
    let mut s = state().lock().unwrap();
    s.displacement = if s.config.enable_animation
        && should_animate_screen_with(
            screen,
            is_container_screen,
            has_selection_list,
            in_level_or_player,
            &s.config,
        ) {
        calculate_displacement(
            get_alpha_since_with(s.last_screen_changed_time, s.config.animation_time as f32),
            &s.config,
        )
    } else {
        0.0
    };
}

/// `SmoothGui.onScreenChanged(oldScreen, newScreen)`, on the screens' simple
/// and canonical names (`None` old screen means no screen was open).
pub fn on_screen_changed(old_screen: Option<&str>, new_screen: Option<&str>) {
    if new_screen.is_none() {
        return;
    }
    let now = now_millis();

    // if screen is same type
    if let (Some(old), Some(new)) = (old_screen, new_screen) {
        if old == new && !s_config().repeat_same_screen {
            return;
        }
    }

    // curios mod compatibility (simple-name checks, exactly upstream's)
    let new_name = simple_name(new_screen);
    let old_name = old_screen.map(|c| simple_name(Some(c))).unwrap_or_default();
    if new_name == "CuriosScreen" {
        return;
    }
    if new_name.contains("InventoryScreen") && old_name == "CuriosScreen" {
        return;
    }

    let mut s = state().lock().unwrap();
    s.last_screen_changed_time = now;
    if old_screen.is_none() {
        s.last_screen_opened_time = now;
    }
}

/// The screen's simple name from its canonical name, as Java's
/// `getSimpleName()` would answer.
fn simple_name(canonical: Option<&str>) -> String {
    canonical
        .and_then(|c| c.rsplit('.').next())
        .unwrap_or("")
        .to_string()
}

fn s_config() -> ModConfig {
    state().lock().unwrap().config.clone()
}

/// `SmoothGui.getAlphaSince(time)`.
pub fn get_alpha_since(time: i64) -> f32 {
    get_alpha_since_with(time, s_config().animation_time as f32)
}

/// `SmoothGui.getAlphaSince(time, animationTime)`.
pub fn get_alpha_since_with(time: i64, animation_time: f32) -> f32 {
    if animation_time <= 0.0 {
        return 1.0;
    }
    let time_since_open = (now_millis() - time) as f32;
    time_since_open.min(animation_time) / animation_time
}

/// `SmoothGui.calculateDisplacement(alpha)`; upstream multiplies the scale
/// twice, and the port keeps that exactly.
pub fn calculate_displacement(alpha: f32, config: &ModConfig) -> f32 {
    let direction = match config.animation_direction {
        AnimationDirection::Down => 1.0f32,
        AnimationDirection::Up => -1.0f32,
    };
    FADE_OFFSET * (config.animation_scale as f32)
        * config.animation_style.apply((1.0 - alpha) as f64) as f32
        * (config.animation_scale as f32)
        * direction
}

/// `SmoothGui.getAppliedDisplacement()`.
pub fn get_applied_displacement() -> f32 {
    let s = state().lock().unwrap();
    if s.applied {
        s.displacement
    } else {
        0.0
    }
}

/// `SmoothGui.isScreenFullyBlocked(screen)`.
pub fn is_screen_fully_blocked(screen: Option<&str>) -> bool {
    let Some(screen) = screen else {
        return false;
    };
    if BLOCKED_SCREEN_CLASSES.contains(&screen) {
        return true;
    }
    BLOCKED_SCREEN_NAMES.contains(&screen)
}

/// `SmoothGui.shouldAnimateScreen(screen)`, on the facts the screen would
/// supply: its canonical name, whether it is an `AbstractContainerScreen`,
/// whether any child is an `AbstractSelectionList`, and whether the client
/// is in a level or has a player.
pub fn should_animate_screen(
    screen: Option<&str>,
    is_container_screen: bool,
    has_selection_list: bool,
    in_level_or_player: bool,
) -> bool {
    should_animate_screen_with(
        screen,
        is_container_screen,
        has_selection_list,
        in_level_or_player,
        &s_config(),
    )
}

/// The shared decision core, on a config reference so the callers already
/// holding the state lock stay re-entrancy free.
fn should_animate_screen_with(
    screen: Option<&str>,
    is_container_screen: bool,
    has_selection_list: bool,
    in_level_or_player: bool,
    config: &ModConfig,
) -> bool {
    if is_screen_fully_blocked(screen) {
        return false;
    }
    let mode = config.get_screen_mode(screen);
    if mode == ScreenMode::On {
        return true;
    }
    if mode == ScreenMode::Off {
        return false;
    }
    if !in_level_or_player {
        return false;
    }
    if config.default_only_inventories {
        return is_container_screen;
    }
    !has_selection_list
}

/// `SmoothGui.push(graphics)`: the graphics translate the host applies; the
/// port returns the delta it would translate by (`None` when upstream
/// returns without translating).
pub fn push() -> Option<f32> {
    let mut s = state().lock().unwrap();
    if !s.config.enable_animation || s.applied || s.displacement == 0.0 {
        return None;
    }
    s.applied = true;
    Some(-s.displacement)
}

/// `SmoothGui.pop(graphics)`.
pub fn pop() -> Option<f32> {
    let mut s = state().lock().unwrap();
    if !s.applied {
        return None;
    }
    s.applied = false;
    Some(s.displacement)
}

/// `SmoothGui.wrap(graphics, runnable)`: the body's delta and the unwind
/// delta, or just the body when a push is already applied.
pub fn wrap() -> (Option<f32>, Option<f32>) {
    if !state().lock().unwrap().applied {
        let push = push();
        let pop = pop();
        (push, pop)
    } else {
        (None, None)
    }
}

/// `SmoothGui.wrapInverse(graphics, runnable)`.
pub fn wrap_inverse() -> (Option<f32>, Option<f32>) {
    if state().lock().unwrap().applied {
        let pop = pop();
        let push = push();
        (pop, push)
    } else {
        (None, None)
    }
}

/// Set `SmoothGui.partialTick`.
pub fn set_partial_tick(value: f32) {
    state().lock().unwrap().partial_tick = value;
}

/// `SmoothGui.partialTick`.
pub fn partial_tick() -> f32 {
    state().lock().unwrap().partial_tick
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EasingStyle;

    fn fresh(config: ModConfig) {
        initialize(config);
        let s = state();
        let mut s = s.lock().unwrap();
        s.last_screen_opened_time = 0;
        s.last_screen_changed_time = 0;
        s.displacement = 0.0;
        s.applied = false;
    }

    #[test]
    fn easing_matches_upstream_values() {
        // FLAT: identity.
        assert_eq!(EasingStyle::Flat.apply(0.4), 0.4);
        // SINE: 0.5 - cos(x*pi)/2.
        assert!((EasingStyle::Sine.apply(0.0) - 0.0).abs() < 1e-9);
        assert!((EasingStyle::Sine.apply(0.5) - 0.5).abs() < 1e-9);
        // QUAD at 0.5: 0.25. CUBIC at 0.5: 0.125.
        assert_eq!(EasingStyle::Quad.apply(0.5), 0.25);
        assert_eq!(EasingStyle::Cubic.apply(0.5), 0.125);
        // EXPO at 0: 0; at 0.5: 2^(10*0.5-10) = 2^-5.
        assert_eq!(EasingStyle::Expo.apply(0.0), 0.0);
        assert!((EasingStyle::Expo.apply(0.5) - 0.03125).abs() < 1e-9);
        // CIRC at 0.5: 1 - sqrt(0.75).
        assert!((EasingStyle::Circ.apply(0.5) - (1.0 - (1.0f64 - 0.25).sqrt())).abs() < 1e-9);
        // BACK at 0.5: 2.70158*0.125 - 1.70158*0.25.
        assert!((EasingStyle::Back.apply(0.5) - (2.70158 * 0.125 - 1.70158 * 0.25)).abs() < 1e-9);
        // ELASTIC endpoints and a negative dip before 0.5.
        assert_eq!(EasingStyle::Elastic.apply(0.0), 0.0);
        assert_eq!(EasingStyle::Elastic.apply(1.0), 1.0);
        assert!(EasingStyle::Elastic.apply(0.25) < 0.0);
        // applyReverse: 1 - apply(1 - x).
        assert!((EasingStyle::Quad.apply_reverse(0.75) - 0.9375).abs() < 1e-9);
        // Declaration order matches the enum.
        assert_eq!(EasingStyle::Back.index(), 8);
        assert_eq!(EasingStyle::from_index(9), Some(EasingStyle::Elastic));
    }

    #[test]
    fn defaults_match_upstream_config() {
        let c = ModConfig::default();
        assert!(c.enable_animation);
        assert_eq!(c.animation_time, 220);
        assert_eq!(c.animation_scale, 1.0);
        assert_eq!(c.animation_style, EasingStyle::Back);
        assert_eq!(c.animation_direction, AnimationDirection::Down);
        assert!(c.modify_background);
        assert_eq!(c.background_opacity, 0.65);
        assert_eq!(c.background_fade_time, 150);
        assert!(!c.always_blur_background);
        assert!(!c.repeat_same_screen);
        assert!(!c.default_only_inventories);
        assert!(!c.config_mode);
        assert!(c.smooth_hotbar);
        assert_eq!(c.hotbar_speed, 35);
    }

    #[test]
    fn screen_mode_next_cycles_on_off_default() {
        assert_eq!(ScreenMode::On.next(), ScreenMode::Off);
        assert_eq!(ScreenMode::Off.next(), ScreenMode::Default);
        assert_eq!(ScreenMode::Default.next(), ScreenMode::On);
    }

    #[test]
    fn get_and_next_screen_mode_track_the_sets() {
        let mut c = ModConfig::default();
        assert_eq!(c.get_screen_mode(Some("a.B")), ScreenMode::Default);
        assert_eq!(c.get_screen_mode(None), ScreenMode::Default);
        c.next_screen_mode(Some("a.B"));
        assert_eq!(c.get_screen_mode(Some("a.B")), ScreenMode::On);
        c.next_screen_mode(Some("a.B"));
        assert_eq!(c.get_screen_mode(Some("a.B")), ScreenMode::Off);
        c.next_screen_mode(Some("a.B"));
        assert_eq!(c.get_screen_mode(Some("a.B")), ScreenMode::Default);
        assert!(c.screens_force_enabled.is_empty() && c.screens_force_disabled.is_empty());
    }

    #[test]
    fn blocked_screens_match_upstream_lists() {
        assert!(is_screen_fully_blocked(Some("net.minecraft.client.gui.screens.ChatScreen")));
        assert!(is_screen_fully_blocked(Some(
            "net.createmod.ponder.foundation.ui.PonderUI"
        )));
        assert!(!is_screen_fully_blocked(Some("net.minecraft.client.gui.screens.TitleScreen")));
    }

    #[test]
    fn should_animate_screen_follows_upstream_branches() {
        fresh(ModConfig::default());
        // Blocked lists win first.
        assert!(!should_animate_screen(
            Some("net.minecraft.client.gui.screens.ChatScreen"),
            false,
            false,
            true
        ));
        // No level and no player: no animation.
        assert!(!should_animate_screen(Some("a.Title"), false, false, false));
        // defaultOnlyInventories gates to container screens.
        let mut c = ModConfig::default();
        c.default_only_inventories = true;
        fresh(c);
        assert!(!should_animate_screen(Some("a.Title"), false, false, true));
        assert!(should_animate_screen(Some("a.Inventory"), true, false, true));
        // A selection-list child disables.
        fresh(ModConfig::default());
        assert!(!should_animate_screen(Some("a.List"), false, true, true));
        assert!(should_animate_screen(Some("a.Title"), false, false, true));
        // Force-on and force-off bypass everything.
        let mut c = ModConfig::default();
        c.screens_force_enabled.insert("a.X".into());
        c.screens_force_disabled.insert("a.Y".into());
        fresh(c);
        assert!(should_animate_screen(Some("a.X"), false, true, false));
        assert!(!should_animate_screen(Some("a.Y"), true, false, true));
    }

    #[test]
    fn screen_changed_tracks_times_and_curios_compat() {
        fresh(ModConfig::default());
        // newScreen == null: no-op.
        on_screen_changed(Some("a.Title"), None);
        let s = state().lock().unwrap();
        assert_eq!(s.last_screen_changed_time, 0);
        drop(s);
        // First screen (old None): both timestamps set.
        let t = now_millis();
        on_screen_changed(None, Some("a.Title"));
        {
            let s = state().lock().unwrap();
            assert!(s.last_screen_changed_time >= t);
            assert!(s.last_screen_opened_time >= t);
        }
        // Same-type repeat without repeatSameScreen: unchanged.
        let before = state().lock().unwrap().last_screen_changed_time;
        on_screen_changed(Some("a.Title"), Some("a.Title"));
        assert_eq!(state().lock().unwrap().last_screen_changed_time, before);
        // Curios: a CuriosScreen open is ignored.
        let before = state().lock().unwrap().last_screen_changed_time;
        on_screen_changed(Some("a.Title"), Some("top.mod.CuriosScreen"));
        assert_eq!(state().lock().unwrap().last_screen_changed_time, before);
        // Curios -> InventoryScreen is ignored too.
        let before = state().lock().unwrap().last_screen_changed_time;
        on_screen_changed(Some("top.mod.CuriosScreen"), Some("a.InventoryScreen"));
        assert_eq!(state().lock().unwrap().last_screen_changed_time, before);
        // A real change updates the timestamp.
        std::thread::sleep(std::time::Duration::from_millis(2));
        on_screen_changed(Some("a.Title"), Some("a.InventoryScreen"));
        assert!(state().lock().unwrap().last_screen_changed_time > before);
    }

    #[test]
    fn displacement_matches_upstream_formula() {
        let c = ModConfig::default();
        // FADE_OFFSET * scale * style(1-alpha) * scale * direction.
        let expected = 9.0f32 * 1.0 * EasingStyle::Back.apply(1.0 - 0.25) as f32 * 1.0 * 1.0;
        assert!((calculate_displacement(0.25, &c) - expected).abs() < 1e-5);
        // UP flips the sign.
        let mut up = c.clone();
        up.animation_direction = AnimationDirection::Up;
        assert!((calculate_displacement(0.25, &up) + expected).abs() < 1e-5);
        // Scale applies twice, as upstream does.
        let mut scaled = c.clone();
        scaled.animation_scale = 2.0;
        let expected_scaled =
            9.0f32 * 2.0 * EasingStyle::Back.apply(1.0 - 0.25) as f32 * 2.0 * 1.0;
        assert!((calculate_displacement(0.25, &scaled) - expected_scaled).abs() < 1e-5);
    }

    #[test]
    fn on_render_zeroes_when_disabled_or_blocked() {
        fresh(ModConfig::default());
        // The screen just opened: the animation is mid-flight, so the
        // displacement is its full stroke (alpha ~ 0 -> style(1) = 1).
        state().lock().unwrap().last_screen_changed_time = now_millis();
        on_render(Some("a.Title"), false, false, true);
        assert!(state().lock().unwrap().displacement != 0.0);
        // Blocked screen: displacement 0.
        on_render(Some("net.minecraft.client.gui.screens.ChatScreen"), false, false, true);
        assert_eq!(state().lock().unwrap().displacement, 0.0);
        // Disabled: displacement 0.
        let mut c = ModConfig::default();
        c.enable_animation = false;
        fresh(c);
        state().lock().unwrap().last_screen_changed_time = now_millis();
        on_render(Some("a.Title"), false, false, true);
        assert_eq!(state().lock().unwrap().displacement, 0.0);
    }

    #[test]
    fn push_pop_wrap_follow_the_applied_flag() {
        fresh(ModConfig::default());
        // Nothing rendered yet: push declines (displacement still 0).
        assert_eq!(push(), None);
        // Render a just-opened unblocked screen, then push/pop pairs.
        state().lock().unwrap().last_screen_changed_time = now_millis();
        on_render(Some("a.Title"), false, false, true);
        let d = state().lock().unwrap().displacement;
        assert!(d != 0.0);
        assert_eq!(push(), Some(-d));
        // Second push while applied is a no-op.
        assert_eq!(push(), None);
        assert_eq!(get_applied_displacement(), d);
        assert_eq!(pop(), Some(d));
        assert_eq!(pop(), None);
        assert_eq!(get_applied_displacement(), 0.0);
        // wrap applies nothing when already applied.
        assert_eq!(push(), Some(-d));
        assert_eq!(wrap(), (None, None));
        assert_eq!(get_applied_displacement(), d);
    }

    #[test]
    fn initialize_resets_config_mode() {
        let mut c = ModConfig::default();
        c.config_mode = true;
        initialize(c);
        assert!(!config().config_mode);
    }
}

/// The `/smoothgui status` line: the live config in the original's terms.
pub fn summary(config: &ModConfig) -> String {
    let direction = match config.animation_direction {
        AnimationDirection::Up => "UP",
        AnimationDirection::Down => "DOWN",
    };
    format!(
        "smoothgui: {} | {}ms | x{:.1} | {} | {}",
        if config.enable_animation { "on" } else { "off" },
        config.animation_time,
        config.animation_scale,
        config.animation_style.name(),
        direction,
    )
}
