//! Smart Block Placement for Horizon: Enderium's Smart Block Placement 2.1 (MIT), translated.
//!
//! | Java | Rust |
//! | --- | --- |
//! | `SmartBlockPlacementCommon`, `ModColors`, `ComponentUtils`, `TextGetter` | this file (constants, `with_color`) |
//! | `client/SmartBlockPlacementClient` (key, `clientTick`) | `client_tick` here, `client_tick_post` hook |
//! | `config/SmartBlockPlacementConfig` (`smartblockplacement.properties`) | `config` here |
//! | `config/SmartBlockPlacementConfigScreen` (Cloth Config, opened from Mod Menu) | `config_screen` here on `src/cloth`, opened by the Mods page's Config button |
//! | `data/FastPlaceData` | `FastPlaceData` here |
//! | `mixin/GameRendererMixin` (TAIL of `GameRenderer.render`) | `render_frame_post` hook + `src/mixin/game_renderer_mixin.rs` |
//! | `mixin/MinecraftAccessor` (`callStartUseItem`) | `src/mixin/game_renderer_mixin.rs` (`Game::remote_use`) |
//! | `mixin/MinecraftMixin` | `src/mixin/minecraft_mixin.rs`, `minecraft_mixin_attack.rs` |
//! | `mixin/MultiPlayerGameModeMixin` | `src/mixin/multi_player_game_mode_mixin.rs` |
//! | `mixin/BlockItemMixin` | `src/mixin/block_item_mixin.rs` |

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use mod_api::{
    self, ClientHost, ClientTickPostEvent, CrosshairTarget, Hand, Hooks, KeyRegistration, PlayerRef,
    Registrar, RegistrationContext, RenderFramePostEvent, SettingSpec, Text,
};

/// SmartBlockPlacementCommon.MODID
pub const MODID: &str = "smartblockplacement";

/// ModColors (ARGB; `Style.withColor(int)` keeps the RGB).
mod mod_colors {
    pub const WHITE_MOD_COLOR: u32 = 0xFBDAFFC0;
    pub const GREEN_MOD_COLOR: u32 = 0xFBA9FF6D;
    pub const RED_MOD_COLOR: u32 = 0xFBFF7A65;
}

/// ComponentUtils.withColor
fn with_color(component: Text, color: u32) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(format!("#{:06X}", color & 0xFFFFFF));
    component.with_style(style)
}

/// SmartBlockPlacementCommon.LABEL
fn label() -> Text {
    with_color(Text::literal("[SmartBlockPlacement]"), mod_colors::GREEN_MOD_COLOR)
}

/// SmartBlockPlacementClient.DebugType (ERROR: DyeColor.RED.getTextColor()).
const DEBUG_TYPE_ERROR: u32 = 0xFF0000;

/// SmartBlockPlacementClient.sendLiteralToPlayer(DebugType.ERROR, msg): a system chat line.
fn send_error_to_player(host: &mut dyn ClientHost, msg: &str) {
    let line = with_color(
        with_color(label(), DEBUG_TYPE_ERROR).append(Text::literal(" ")).append(Text::literal(msg)),
        DEBUG_TYPE_ERROR,
    );
    let _ = host.chat_line(line);
}

/// `new Date().toString()` (`EEE MMM dd HH:mm:ss zzz yyyy`), in UTC: the comment `Properties.store` writes.
fn java_date_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!(
        "{} {} {:02} {:02}:{:02}:{:02} UTC {}",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(month - 1) as usize],
        day,
        rem / 3600,
        rem / 60 % 60,
        rem % 60,
        year
    )
}

/// SmartBlockPlacementConfig
mod config {
    use super::*;
    use mod_api::ConfigPath;

    pub const ENABLED_KEY: &str = "fastplace-enabled";
    pub const CREATIVE_ONLY_KEY: &str = "creative-only";

    // Off until the player turns it on: some servers do not allow placement helpers (the original starts on).
    pub const ENABLED_VALUE: bool = false;
    pub const CREATIVE_ONLY_VALUE: bool = false;

    pub struct Values {
        pub fast_place_enabled: bool,
        pub creative_only: bool,
    }
    pub static VALUES: Mutex<Values> =
        Mutex::new(Values { fast_place_enabled: ENABLED_VALUE, creative_only: CREATIVE_ONLY_VALUE });

    pub fn values<R>(f: impl FnOnce(&mut Values) -> R) -> R {
        f(&mut VALUES.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn get_config_path() -> Option<ConfigPath> {
        ConfigPath::new(&format!("{MODID}.properties")).ok()
    }

    /// `Properties.store`: a comment line, then `key=value` lines in the order Java's table gives.
    pub fn save(host: &mut dyn ClientHost) {
        let Some(path) = get_config_path() else { return };
        let (enabled, creative_only) = values(|v| (v.fast_place_enabled, v.creative_only));
        let text = format!(
            "#{}\n{CREATIVE_ONLY_KEY}={creative_only}\n{ENABLED_KEY}={enabled}\n",
            java_date_now()
        );
        if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
            eprintln!("[{MODID}] Error saving configuration: {e:?}");
            send_error_to_player(host, "Error saving configuration");
        }
    }

    /// `Properties.load` and `Boolean.parseBoolean` (true only for "true", any case).
    pub fn load(host: &mut dyn ClientHost) {
        let Some(path) = get_config_path() else { return };
        let files = host.config_files();
        let bytes = match files.read(&path) {
            Ok(bytes) => bytes,
            Err(_) => {
                save(host);
                match files.read(&path) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        eprintln!("[{MODID}] Error loading configuration: {e:?}");
                        send_error_to_player(host, "Error loading configuration");
                        return;
                    }
                }
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        let property = |key: &str| {
            text.lines()
                .map(str::trim_start)
                .filter(|line| !line.starts_with('#') && !line.starts_with('!'))
                .find_map(|line| {
                    let (k, v) = line.split_once(['=', ':'])?;
                    (k.trim() == key).then(|| v.trim().to_string())
                })
        };
        let parse = |key: &str, default: bool| {
            property(key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
        };
        values(|v| {
            v.fast_place_enabled = parse(ENABLED_KEY, ENABLED_VALUE);
            v.creative_only = parse(CREATIVE_ONLY_KEY, CREATIVE_ONLY_VALUE);
        });
    }
}

/// SmartBlockPlacementConfigScreen, on `src/cloth`.
mod config_screen {
    use super::*;
    use std::cell::RefCell;

    use cloth::host::{self, ModScreen};
    use cloth::{BooleanToggle, ClothScreen, ConfigBuilder, IntSlider, KeyCode};

    const RED_COLOR: u32 = 0xFF5555;
    const DARKNESS_RED_COLOR: u32 = 0xD64949;
    const DARKNESS_YELLOW_COLOR: u32 = 0xC9BD3A;
    const GREEN_COLOR: u32 = 0x55FF55;

    thread_local!(pub static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(MODID)) });

    fn tr(key: &str) -> Text {
        Text::translate(format!("text.smartblockplacement.config_menu.{key}"), vec![])
    }

    /// createScreen(parent)
    pub fn create_screen(host: &dyn ClientHost) -> ClothScreen {
        let (enabled, creative_only) = config::values(|v| (v.fast_place_enabled, v.creative_only));
        let delay = data(|d| d.tick_placement_delay);
        let key = host.mod_key(MODID, SWITCH_KEY).map_or_else(|| SWITCH_KEY_DEFAULT.to_owned(), |(k, _)| k);

        let mut builder = ConfigBuilder::create(tr("title"));
        builder.set_saving_runnable(config::save);
        let general = builder.get_or_create_category(tr("title"));
        let general = builder.category(general);

        general.add_entry(
            BooleanToggle::new(tr("values.fast_place"), enabled)
                .set_default_value(config::ENABLED_VALUE)
                .set_tooltip([with_color(tr("values.fast_place.tooltip_warning"), DARKNESS_RED_COLOR)])
                .set_yes_no_text_supplier(|active| {
                    if active {
                        with_color(tr("values.fast_place.enabled"), GREEN_COLOR)
                    } else {
                        with_color(tr("values.fast_place.disabled"), RED_COLOR)
                    }
                })
                .set_save_consumer(|replace| config::values(|v| v.fast_place_enabled = replace)),
        );

        general.add_entry(KeyCode::new(
            Text::translate("key.smartblockplacement.switch_smart_placement", vec![]),
            MODID,
            SWITCH_KEY,
            &key,
            SWITCH_KEY_DEFAULT,
        ));

        general.add_entry(
            BooleanToggle::new(tr("values.creative_only"), creative_only)
                .set_default_value(config::CREATIVE_ONLY_VALUE)
                .set_save_consumer(|replace| config::values(|v| v.creative_only = replace)),
        );

        general.add_entry(
            IntSlider::new(tr("values.place_delay"), delay, 1, 10)
                .set_default_value(4)
                .set_tooltip([
                    tr("values.place_delay.tooltip"),
                    with_color(tr("values.place_delay.tooltip_warning"), DARKNESS_RED_COLOR),
                    with_color(tr("values.place_delay.tooltip_save"), DARKNESS_YELLOW_COLOR),
                ])
                .set_text_getter(|value| {
                    Text::translate(
                        "text.smartblockplacement.config_menu.values.place_delay.value",
                        vec![Text::literal(value.to_string())],
                    )
                })
                // Not saved after exit: FastPlaceData.tickPlacementDelay only.
                .set_save_consumer(|replace| data(|d| d.tick_placement_delay = replace)),
        );

        builder.build()
    }

    pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        host::render(&SCREEN, host, event, create_screen);
    }

    pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ClothScreen)) -> mod_api::Flow {
        host::input(&SCREEN, host, create_screen, f)
    }
}

/// FastPlaceData
#[derive(Default)]
struct FastPlaceData {
    tick_placement: i32,
    tick_placement_delay: i32,
    last_use_block: bool,
    is_start: bool,
    /// (block pos, direction)
    last_block_hit: Option<([i32; 3], [i32; 3])>,
    last_hit_pos: Option<[f64; 3]>,
    last_direction_pos: Option<[i32; 3]>,
    last_direction: Option<[i32; 3]>,
    max_distance: f64,
    missed: bool,
}

static DATA: Mutex<Option<FastPlaceData>> = Mutex::new(None);

fn data<R>(f: impl FnOnce(&mut FastPlaceData) -> R) -> R {
    let mut guard = DATA.lock().unwrap_or_else(|e| e.into_inner());
    let d = guard.get_or_insert_with(|| FastPlaceData { tick_placement_delay: 4, ..Default::default() });
    f(d)
}

/// The block a `BlockHitResult` of type BLOCK names: position, direction (as its normal) and location.
type BlockHitResult = ([i32; 3], [i32; 3], [f64; 3]);

/// What `MC.hitResult` is: a block hit, a miss (`BlockHitResult` of type MISS) or another kind.
enum HitResult {
    Block(BlockHitResult),
    /// A `BlockHitResult` of type MISS, when the player can be read.
    Miss(Option<BlockHitResult>),
    Other,
}

/// `BlockHitResult.miss(to, Direction.getApproximateNearest(from - to), BlockPos.containing(to))`,
/// with `to` the end of `LocalPlayer.pick`'s ray. Horizon's crosshair carries nothing for a miss.
fn miss_result(host: &dyn ClientHost) -> Option<BlockHitResult> {
    let player = host.local_player()?;
    let entity = player.entity();
    let h = host as &dyn mod_api::Host;
    let (pos, eye) = (entity.position(h)?, entity.eye_height(h)?);
    let [yaw, pitch] = host.local_rotation()?;
    let living = host.living(entity)?;
    let range = |name| living.attribute_value(host, name);
    let max_range = range("minecraft:block_interaction_range")?.max(range("minecraft:entity_interaction_range")?);
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let to = [pos[0] + look[0] * max_range, pos[1] + eye + look[1] * max_range, pos[2] + look[2] * max_range];
    // DOWN, UP, NORTH, SOUTH, WEST, EAST; a later one wins only when strictly nearer.
    let mut face = [0, 0, -1];
    let mut highest = f64::from(f32::MIN_POSITIVE);
    for normal in [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]] {
        let dot: f64 = (0..3).map(|i| -look[i] * f64::from(normal[i])).sum();
        if dot > highest {
            highest = dot;
            face = normal;
        }
    }
    Some(([to[0].floor() as i32, to[1].floor() as i32, to[2].floor() as i32], face, to))
}

fn hit_result(host: &dyn ClientHost) -> HitResult {
    match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, hit, .. }) => HitResult::Block(([pos.x, pos.y, pos.z], hit.face, hit.point)),
        None => HitResult::Miss(miss_result(host)),
        _ => HitResult::Other,
    }
}

/// FastPlaceData.playerDistanceTo
fn player_distance_to(host: &dyn ClientHost, player: PlayerRef, vec3: [f64; 3]) -> f64 {
    let entity = player.entity();
    let h = host as &dyn mod_api::Host;
    let (Some(pos), Some(eye)) = (entity.position(h), entity.eye_height(h)) else {
        return 0.0;
    };
    // vec3 = vec3.subtract(player.getEyePosition().subtract(player.position()));
    let v = [vec3[0], vec3[1] - eye, vec3[2]];
    // player.distanceToSqr(vec3)
    (pos[0] - v[0]).powi(2) + (pos[1] - v[1]).powi(2) + (pos[2] - v[2]).powi(2)
}

/// FastPlaceData.centerVec
fn center_vec(vec: [f64; 3]) -> [f64; 3] {
    [vec[0].floor() + 0.5, vec[1].floor() + 0.5, vec[2].floor() + 0.5]
}

impl FastPlaceData {
    fn start_placement_delay(&mut self) {
        self.tick_placement = self.tick_placement_delay;
    }

    fn check_values(&mut self, host: &dyn ClientHost, player: PlayerRef) -> bool {
        if self.last_use_block {
            return true;
        }
        let block_item = |hand| host.local_held_stack(hand).is_some_and(|s| host.item_block(s.item()).is_some());
        if !(block_item(Hand::Main) || block_item(Hand::Off)) {
            return true;
        }
        let result = match hit_result(host) {
            HitResult::Other => return true,
            HitResult::Miss(_) => {
                self.missed = true;
                return false;
            }
            HitResult::Block(result) => result,
        };
        if self.last_block_hit.is_some_and(|(pos, dir)| pos == result.0 && dir == result.1) {
            return false;
        }
        if self.last_direction_pos != Some(result.0) {
            return true;
        }
        let Some(last_direction) = self.last_direction else {
            self.last_direction = Some(result.1);
            return false;
        };
        if last_direction == result.1 {
            return self
                .last_hit_pos
                .is_some_and(|hit| player_distance_to(host, player, hit) > self.max_distance);
        }
        false
    }

    fn set_post_values(&mut self, host: &dyn ClientHost, player: PlayerRef) {
        self.is_start = true;
        if let HitResult::Block((pos, direction, location)) | HitResult::Miss(Some((pos, direction, location))) = hit_result(host) {
            self.last_block_hit = Some((pos, direction));
            let hit_pos = self.last_hit_pos;
            let last_hit_pos = center_vec(location);
            self.last_hit_pos = Some(last_hit_pos);
            self.last_direction_pos = Some([pos[0] + direction[0], pos[1] + direction[1], pos[2] + direction[2]]);
            let mut force_update_distance = false;
            if self.missed {
                force_update_distance = true;
            } else if let Some(hit_pos) = hit_pos {
                let s = [last_hit_pos[0] - hit_pos[0], last_hit_pos[1] - hit_pos[1], last_hit_pos[2] - hit_pos[2]];
                if (s[0] + s[1] + s[2]) > 1.0 {
                    force_update_distance = true;
                }
            }
            if force_update_distance || self.max_distance == 0.0 {
                self.max_distance = (player_distance_to(host, player, last_hit_pos) + 1.5).max(1.0);
            }
            self.last_direction = None;
            self.missed = false;
        }
    }

    fn reset(&mut self) {
        if !self.is_start {
            return;
        }
        self.is_start = false;
        self.last_block_hit = None;
        self.last_hit_pos = None;
        self.last_direction_pos = None;
        self.last_direction = None;
        self.max_distance = 0.0;
        self.tick_placement = 0;
    }
}

/// FastPlaceData.isEnabled; `creative` is `MC.gameMode.getPlayerMode().isCreative()`, None without a game mode.
pub fn is_enabled(creative: Option<bool>) -> bool {
    config::values(|v| {
        if v.creative_only && !creative.unwrap_or(false) {
            return false;
        }
        v.fast_place_enabled
    })
}

/// `ci.cancel()` in MinecraftMixin returns from `handleKeybinds` itself, so that tick's
/// `continueAttack` does not run either.
static SKIP_ATTACK: AtomicBool = AtomicBool::new(false);
pub fn cancel_handle_keybinds() {
    SKIP_ATTACK.store(true, Ordering::Relaxed);
}
pub fn take_skip_attack() -> bool {
    SKIP_ATTACK.swap(false, Ordering::Relaxed)
}

/// MultiPlayerGameModeMixin: `FastPlaceData.lastUseBlock = use.consumesAction()`.
pub fn set_last_use_block(consumes_action: bool) {
    data(|d| d.last_use_block = consumes_action);
}

/// BlockItemMixin: `FastPlaceData.tickPlacement = 0`.
pub fn reset_tick_placement() {
    data(|d| d.tick_placement = 0);
}

/// GameRendererMixin's `callStartUseItem()`, made by game_renderer_mixin.rs after the hook.
static START_USE: AtomicBool = AtomicBool::new(false);
pub fn take_start_use() -> bool {
    START_USE.swap(false, Ordering::Relaxed)
}

static LOADED: AtomicBool = AtomicBool::new(false);

/// SmartBlockPlacementClient.init: `SmartBlockPlacementConfig.load()`.
fn init(host: &mut dyn ClientHost) {
    if LOADED.swap(true, Ordering::Relaxed) {
        return;
    }
    config::load(host);
}

fn local_creative(host: &dyn ClientHost) -> Option<bool> {
    host.local_player().and_then(|p| p.is_creative(host as &dyn mod_api::Host))
}

/// SmartBlockPlacementClient.smartPlacementKey
const SWITCH_KEY: &str = "switch_smart_placement";
const SWITCH_KEY_DEFAULT: &str = "key.keyboard.grave.accent";

pub fn opened_from_mods_page() {
    cloth::host::opened_from_mods_page(&config_screen::SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    cloth::host::take_opened_from_mods_page(&config_screen::SCREEN)
}

#[derive(Default)]
struct SmartBlockPlacement;

#[mod_api::horizon_mod]
impl Hooks for SmartBlockPlacement {
    /// SmartBlockPlacementClientFabric.onInitializeClient: the key; Mod Menu's config screen.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(SWITCH_KEY, SWITCH_KEY_DEFAULT)
                .label("key.smartblockplacement.switch_smart_placement")
                .category("key.category.smartblockplacement.main"),
        );
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = SettingSpec::toggle("config_screen", "text.smartblockplacement.config_menu.title", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[{MODID}] config button refused: {e}");
        }
    }

    /// SmartBlockPlacementClient.clientTick (ClientTickEvents.END_CLIENT_TICK)
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        init(host);
        data(|d| {
            if d.tick_placement > 0 {
                d.tick_placement -= 1;
            }
        });
        if host.consume_click(MODID, SWITCH_KEY) {
            let enabled = config::values(|v| {
                v.fast_place_enabled = !v.fast_place_enabled;
                v.fast_place_enabled
            });
            let enable_component = with_color(
                Text::translate(format!("text.smartblockplacement.{enabled}"), vec![]),
                if enabled { mod_colors::GREEN_MOD_COLOR } else { mod_colors::RED_MOD_COLOR },
            );
            let component = with_color(
                Text::translate("text.smartblockplacement.enabled_smart_placement", vec![enable_component]),
                mod_colors::WHITE_MOD_COLOR,
            );
            let _ = host.show_action_bar(component);
            config::save(host);
        }
    }

    /// GameRendererMixin.tickUse (TAIL of GameRenderer.render)
    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        init(host);
        // A Save pressed on the config screen: the save consumers, the saving runnable, the close.
        cloth::host::apply(&config_screen::SCREEN, host);
        if !is_enabled(local_creative(host)) {
            return;
        }
        let Some(player) = host.local_player() else { return };
        let use_down = host.mapping("key.use").ok().flatten().is_some_and(|m| m.down);
        let using_item = host.local_item_in_use().is_some();
        data(|d| {
            if use_down && !using_item {
                if d.tick_placement == 0 && d.check_values(host, player) {
                    d.start_placement_delay();
                    START_USE.store(true, Ordering::Relaxed);
                    d.set_post_values(host, player);
                }
            } else {
                d.reset();
            }
        });
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        config_screen::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
        config_screen::input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> mod_api::Flow {
        config_screen::input(host, |s| s.mouse_released(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> mod_api::Flow {
        config_screen::input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        config_screen::input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
        config_screen::input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> mod_api::Flow {
        config_screen::input(host, |s| s.key_released(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
        config_screen::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        cloth::host::closed(&config_screen::SCREEN);
    }
}
