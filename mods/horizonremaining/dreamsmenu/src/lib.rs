// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Dreams Menu for Horizon: an unofficial port of Dreams Menu by MrDmCreeepeR.
//! All Rights Reserved, under the original Dreams Menu License.
use mod_api::{
    CameraDetachedEvent, CameraPoseEvent, CameraRollEvent, ClientHost, ClientTickPostEvent, ClosingSaveOperation,
    ClosingSaveScreenDrawEvent, ComputeFovEvent, GuiRenderPostEvent, InputKeyEvent, KeyAction, KeyMappingPreEvent,
    MouseButtonPreEvent, MouseScrollingEvent, PlayerTurnEvent, RenderGuiPreEvent, RenderHandEvent, RenderLevelStage,
    RenderLevelStageEvent, RenderPlayerPreEvent, ScreenOpening, ScreenOpeningEvent,
    Flow, Hooks, Identifier, MusicEvent,
    RenderFramePreEvent,
    ScreenCharTypedPreEvent, ScreenFilesDroppedEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderBackgroundEvent,
    ScreenRenderPostEvent, ScreenRenderPreEvent,
};
use std::{sync::{Mutex, atomic::{AtomicBool, AtomicU32, Ordering}}};

pub mod audio;
pub mod clips;
pub mod config;
pub mod cutscene;
pub mod face;
pub mod figure;
pub mod files;
pub mod firstlaunch;
pub mod info;
pub mod kit;
pub mod lang;
pub mod loading;
pub mod moves;
pub mod portrait;
pub mod mth;
pub mod music;
pub mod presents;
pub mod scenes;
pub mod settings;
pub mod shaders;
pub mod skin;
pub mod skins;
pub mod styles;
pub mod tips;
pub mod title;
pub mod ui;
pub mod wallpaper;
pub mod worlds;
mod texts;

/// The picture the scene is drawn into (`engine/menu.rs`) and the title screen shows.
pub const SCENE: &str = "dreamsmenu:scene";

/// Over space, under the game's own screens.
const SPACE_SHADE: u32 = 0x9005_0810;

/// The monitor's wallpaper, behind a screen that is on it.
pub const WALLPAPER: &str = "dreamsmenu:wallpaper";

/// Whether the open screen is on the monitor, and whether the camera is there yet.
static MONITOR: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

pub fn set_monitor(used: bool, ready: bool) {
    MONITOR[0].store(used, Ordering::Relaxed);
    MONITOR[1].store(ready, Ordering::Relaxed);
}

fn monitor() -> [bool; 2] {
    [0, 1].map(|i| MONITOR[i].load(Ordering::Relaxed))
}

/// The screen in GUI pixels, as the title last drew it.
static GUI: [AtomicU32; 2] = [AtomicU32::new(1), AtomicU32::new(1)];

/// Says how big the screen is before the title was ever drawn.
pub fn start_gui([w, h]: [f32; 2]) {
    for (at, size) in GUI.iter().zip([w, h]) {
        let _ = at.compare_exchange(1, size as u32, Ordering::Relaxed, Ordering::Relaxed);
    }
}

pub fn gui_size() -> [f32; 2] {
    [0, 1].map(|i| GUI[i].load(Ordering::Relaxed).max(1) as f32)
}

/// Whether the title screen itself was the last screen drawn, with no panel over it.
static ON_TITLE: AtomicBool = AtomicBool::new(false);
/// Where the scene was clicked, in GUI pixels, until the scene takes it.
static CLICK: Mutex<Option<[f32; 2]>> = Mutex::new(None);

/// Whether the title screen is drawn, even if a panel is over it. It is the first screen there is.
static TITLE_SHOWN: AtomicBool = AtomicBool::new(true);

pub fn title_shown() -> bool {
    TITLE_SHOWN.load(Ordering::Relaxed)
}

/// Where the mouse is seen, in GUI pixels: the game is told of another place where the mod moved
/// what is under it.
static MOUSE: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

pub fn set_mouse(at: [f32; 2]) {
    MOUSE[0].store(at[0].to_bits(), Ordering::Relaxed);
    MOUSE[1].store(at[1].to_bits(), Ordering::Relaxed);
}

pub fn mouse() -> [f32; 2] {
    [0, 1].map(|i| f32::from_bits(MOUSE[i].load(Ordering::Relaxed)))
}

/// Where the mouse really is over the window, in GUI pixels.
static POINTER: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

pub fn set_pointer(at: [f32; 2]) {
    POINTER[0].store(at[0].to_bits(), Ordering::Relaxed);
    POINTER[1].store(at[1].to_bits(), Ordering::Relaxed);
}

pub fn pointer() -> [f32; 2] {
    [0, 1].map(|i| f32::from_bits(POINTER[i].load(Ordering::Relaxed)))
}

/// Whether the left button is down.
static HELD: AtomicBool = AtomicBool::new(false);

pub fn left_held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// Something the mods aren't told of is over the title.
pub fn cover_title() {
    ON_TITLE.store(false, Ordering::Relaxed);
}

pub fn on_title() -> bool {
    ON_TITLE.load(Ordering::Relaxed)
}

pub fn take_click() -> Option<[f32; 2]> {
    CLICK.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Whether the game's options show their first page, where the mod's own button is.
static ON_OPTIONS: AtomicBool = AtomicBool::new(false);

pub fn on_options() -> bool {
    ON_OPTIONS.load(Ordering::Relaxed)
}

/// The view the open page wants of the scene.
static VIEW: Mutex<ui::View> = Mutex::new(ui::View::Same);

pub fn view() -> ui::View {
    *VIEW.lock().unwrap_or_else(|e| e.into_inner())
}

/// The scene to show, by its place in `scenes::SCENES`: the chosen one, or by itself the
/// campfire in winter and else the room.
pub fn scene() -> usize {
    if let Some(i) = config::read(|c| settings::SCENES.iter().position(|id| c.scene == *id)) {
        return i;
    }
    own_scene()
}

/// The scene that is shown when none is chosen.
pub fn own_scene() -> usize {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() / 86_400);
    if matches!(month(days), 12 | 1 | 2) { 2 } else { 0 }
}

/// The month of a day counted from 1970.
fn month(days: u64) -> u64 {
    // Counted in years that start in March, so a leap day comes last.
    let days = days + 719_468;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let march = (5 * of_year + 2) / 153;
    if march < 10 { march + 3 } else { march - 9 }
}

#[derive(Default)]
struct Mod {
    /// The picture's size, once made.
    size: Mutex<Option<[u32; 2]>>,
    /// Whether the wallpaper's picture is made.
    wallpaper: AtomicBool,
    /// The portrait's, once made.
    portrait: Mutex<Option<[u32; 2]>>,
    /// Whether the settings have been read.
    loaded: AtomicBool,
    title: Mutex<title::Title>,
    /// The mod's own screens, over the game's options or its title.
    pages: Mutex<ui::Pages>,
    /// When the panel was last drawn.
    drawn: Mutex<Option<std::time::Instant>>,
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        audio::tick(host);
        cutscene::tick(host);
        tips::tick(host);
        self.move_wallpaper(host);
        self.move_thumbnails(host);
        worlds::icons::tick(host);
        if let Some(ask) = portrait::asked() {
            self.fit_portrait(host, ask.pixels);
        }
    }

    /// The scene's texture is there before anything is drawn, or the plain title would show first.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        if !self.loaded.swap(true, Ordering::Relaxed) {
            config::load(host);
            worlds::order::load(host);
        }
        cutscene::frame(host);
        let Some(size @ [w, h]) = Some([320u32, 240u32]).filter(|s| !s.contains(&0)) else { return };
        let mut made = self.size.lock().unwrap_or_else(|e| e.into_inner());
        if *made == Some(size) {
            return;
        }
        let Ok(id) = Identifier::parse(SCENE) else { return };
        let first = [0, 0, 0, 255].repeat(w as usize * h as usize);
        let result = if made.is_some() {
            host.update_dynamic_texture(&id, w, h, &first)
        } else { host.create_dynamic_texture(&id, w, h, &first)
        };
        match result {
            Ok(()) => *made = Some(size),
            Err(e) => eprintln!("dreamsmenu: no picture for the menu: {e:?}"),
        }
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        let size = *self.size.lock().unwrap_or_else(|e| e.into_inner());
        tips::draw(host, event.batch, event.gui_hidden);
        let [expects, plays] = cutscene::arrives();
        if loading::covers_world() {
            if cutscene::waits() {
                loading::wait();
            }
            loading::draw(event.batch, size.unwrap_or([1, 1]), expects, plays);
        } else {
            cutscene::draw_over(event.batch);
            loading::draw(event.batch, size.unwrap_or([1, 1]), false, false);
        }
    }

    fn closing_save_screen_draw(&self, host: &dyn ClientHost, event: &mut ClosingSaveScreenDrawEvent<'_>) -> Option<()> {
        (event.operation == ClosingSaveOperation::LeaveWorld && cutscene::draw_saving(host, event.draw)).then_some(())
    }

    fn camera_pose(&self, _: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        cutscene::place(event.position, &mut event.yaw, &mut event.pitch);
    }

    fn camera_roll(&self, _: &dyn ClientHost, event: &mut CameraRollEvent) {
        cutscene::roll(&mut event.roll);
    }

    fn compute_fov(&self, _: &dyn ClientHost, event: &mut ComputeFovEvent) {
        cutscene::fov(&mut event.degrees);
    }

    fn camera_detached(&self, _: &dyn ClientHost, _: &mut CameraDetachedEvent) -> Option<bool> {
        cutscene::detached().then_some(true)
    }

    fn render_player_pre(&self, _: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        cancel_if(event.who.local && cutscene::hides_player())
    }

    fn render_hand(&self, _: &dyn ClientHost, _: &mut RenderHandEvent<'_, '_>) -> Flow {
        cancel_if(cutscene::holds())
    }

    fn render_gui_pre(&self, _: &dyn ClientHost, _: &mut RenderGuiPreEvent) -> Flow {
        cancel_if(cutscene::holds() || loading::covers_world())
    }

    fn render_level_stage(&self, _: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage == RenderLevelStage::AfterLevel {
            cutscene::draw_world(event.draw, event.view);
        }
    }

    fn player_turn(&self, _: &dyn ClientHost, _: &mut PlayerTurnEvent) -> Flow {
        cancel_if(cutscene::holds() || loading::covers_world())
    }

    fn input_key(&self, _: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Repeat {
            cutscene::key(event.key, event.action != KeyAction::Release);
        }
    }

    fn mouse_button_pre(&self, _: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        if tips::press(event.button, event.pressed) {
            return Flow::Cancel;
        }
        cutscene::key(&format!("mouse{}", event.button), event.pressed);
        cancel_if(event.pressed && cutscene::takes_input())
    }

    fn mouse_scrolling(&self, _: &mut dyn ClientHost, _: &mut MouseScrollingEvent) -> Flow {
        cancel_if(cutscene::takes_input())
    }

    fn key_mapping_pre(&self, _: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        cancel_if(event.pressed && (cutscene::takes_input() || loading::covers_world()))
    }

    fn screen_opening(&self, _: &dyn ClientHost, event: &mut ScreenOpeningEvent<'_>) -> Option<ScreenOpening> {
        cutscene::keeps_closed(event.new.id).then_some(ScreenOpening::Cancel)
    }

    fn music(&self, host: &dyn ClientHost, event: &mut MusicEvent<'_>) {
        if audio::silences_game(host) {
            *event.music = None;
            // A song that already plays only stops by fading out.
            event.volume = 0.0;
        }
    }

    fn screen_render_pre(&self, host: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
        let options = event.screen.id == "options";
        let mut pages = self.pages();
        if !options && event.screen.id != "title" {
            pages.close(host);
        }
        if let Some(tab) = options.then(tips::take_tab).flatten() {
            pages.close(host);
            pages.open(Box::new(settings::Settings::from_tip(tab)));
        }
        if event.screen.id == "title" && !pages.is_open() && firstlaunch::is_due(host) {
            pages.open(Box::<firstlaunch::FirstLaunch>::default());
        }
        // The mod's own screens take the place of the game's under them.
        let flow = if pages.is_open() { Flow::Cancel } else { Flow::Continue };
        *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = pages.view();
        drop(pages);
        let first = options && flow == Flow::Continue && host.options_page().as_deref() == Some("main");
        ON_OPTIONS.store(first, Ordering::Relaxed);
        // As the original, under every screen that has the panorama: those outside a world.
        if host.local_player().is_some() {
            return flow;
        }
        let flow = if is_lost(event.screen.id) || worlds::covers(event.screen.id) { Flow::Cancel } else { flow };
        let made = *self.size.lock().unwrap_or_else(|e| e.into_inner());
        if let Some([w, h]) = made {
            let [_, _, gui_w, gui_h] = event.screen.rect;
            GUI[0].store(gui_w as u32, Ordering::Relaxed);
            GUI[1].store(gui_h as u32, Ordering::Relaxed);
            let shown = event.screen.id == "title" && flow == Flow::Continue;
            TITLE_SHOWN.store(shown, Ordering::Relaxed);
            ON_TITLE.store(shown, Ordering::Relaxed);
            event.draw.sprite(SCENE, [0.0, 0.0, w as f32, h as f32], event.screen.rect, None);
            if worlds::is_up() && flow == Flow::Continue {
                // The game's words would be lost in front of the sun.
                event.draw.fill(event.screen.rect, SPACE_SHADE);
            }
        }
        flow
    }

    fn screen_render_background(&self, _: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        if monitor()[0] {
            event.draw.sprite(WALLPAPER, [0.0, 0.0, wallpaper::W as f32, wallpaper::H as f32], event.screen.rect, None);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let [_, _, w, h] = event.screen.rect;
        let now = std::time::Instant::now();
        let last = self.drawn.lock().unwrap_or_else(|e| e.into_inner()).replace(now);
        let dt = last.map_or(0.0, |last| (now - last).as_secs_f32().min(0.1));
        if is_lost(event.screen.id) && host.local_player().is_none() {
            let scale = Some([320u32, 240u32]).map_or(1.0, |size| size[0] as f32 / w);
            return cutscene::thrown::draw(host, event.draw, [w, h], mouse(), scale, dt);
        }
        if worlds::covers(event.screen.id) {
            let scale = Some([320u32, 240u32]).map_or(1.0, |size| size[0] as f32 / w);
            return worlds::draw(host, event.draw, [w, h], event.screen.mouse, scale, dt);
        }
        let mut pages = self.pages();
        if pages.is_open() {
            if monitor()[0] {
                event.draw.sprite(WALLPAPER, [0.0, 0.0, wallpaper::W as f32, wallpaper::H as f32], event.screen.rect, None);
                if !pages.has_backdrop() {
                    event.draw.fill(event.screen.rect, 0xFF0F_1424);
                }
            } else if pages.view() == ui::View::Same && pages.has_backdrop() {
                event.draw.blur_behind();
                event.draw.draw_menu_background(event.screen.rect, host.local_player().is_some());
            }
            let scale = Some([320u32, 240u32]).map_or(1.0, |size| size[0] as f32 / w);
            pages.draw(host, event.draw, [w, h], event.screen.mouse, scale, dt);
        } else if on_options() {
            settings::draw_entry(event.draw, [w, h], event.screen.mouse);
        }
        let covered = pages.is_open();
        drop(pages);
        if monitor()[0] {
            // Marks where the screen ends: `engine/monitor.rs` leaves the rest on the window.
            event.draw.sprite(WALLPAPER, [0.0, 0.0, 1.0, 1.0], [-2.0, -2.0, 1.0, 1.0], None);
        }
        if event.screen.id == "title" && !covered {
            // Marks where the title ends: `engine/title.rs` moves what it drew.
            event.draw.sprite(SCENE, [0.0, 0.0, 1.0, 1.0], [-2.0, -2.0, 1.0, 1.0], None);
            self.title().draw(event.draw, [w, h], mouse(), dt);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if let [true, false] = monitor() {
            return Flow::Cancel;
        }
        if is_lost(event.screen.id) && cutscene::thrown::skip() {
            return Flow::Cancel;
        }
        if event.button == 0 {
            HELD.store(true, Ordering::Relaxed);
        }
        let mouse = event.screen.mouse.map(|m| m as f32);
        if worlds::covers(event.screen.id) {
            worlds::press(event.button, mouse);
            return Flow::Cancel;
        }
        let [_, _, w, h] = event.screen.rect;
        let mut pages = self.pages();
        if pages.is_open() {
            pages.memory.input.pressed.push((event.button, mouse));
            pages.memory.input.held |= event.button == 0;
            return Flow::Cancel;
        }
        if on_options() && event.button == 0 && ui::inside(settings::entry([w, h]), mouse) {
            ui::click_sound(host);
            pages.open(Box::<settings::Settings>::default());
            return Flow::Cancel;
        }
        if event.screen.id != "title" || event.button != 0 {
            return Flow::Continue;
        }
        let mouse = self::mouse();
        match self.title().click(host, mouse) {
            title::Click::Missed => {
                *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = Some(mouse);
                return Flow::Continue;
            }
            title::Click::Taken => {}
            title::Click::Looks => pages.open(skin::page()),
            title::Click::About => pages.open(Box::<info::Info>::default()),
        }
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        let mut pages = self.pages();
        if event.button == 0 {
            HELD.store(false, Ordering::Relaxed);
            worlds::release();
            pages.memory.input.held = false;
        }
        cancel_if(pages.is_open() || worlds::covers(event.screen.id))
    }

    fn screen_mouse_dragged_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if worlds::covers(event.screen.id) {
            return Flow::Cancel;
        }
        let mut pages = self.pages();
        if !pages.is_open() {
            return Flow::Continue;
        }
        if event.button == 1 {
            pages.memory.input.turned += event.delta[0] as f32;
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(&self, _: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if is_lost(event.screen.id) {
            cutscene::thrown::wheel(event.scroll[1] as f32);
            return Flow::Cancel;
        }
        if worlds::covers(event.screen.id) {
            worlds::wheel(event.scroll[1] as f32);
            return Flow::Cancel;
        }
        let mut pages = self.pages();
        if pages.is_open() {
            pages.memory.input.scrolled += event.scroll[1] as f32;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if is_lost(event.screen.id) && cutscene::thrown::key(event.key) {
            return Flow::Cancel;
        }
        if worlds::covers(event.screen.id) {
            worlds::key(event.key, event.modifiers, event.repeat);
            if event.key == "key.keyboard.v" && event.modifiers & 2 != 0 {
                String::new().chars().for_each(worlds::typed);
            }
            return Flow::Cancel;
        }
        let mut pages = self.pages();
        if pages.is_open() {
            pages.memory.input.keys.push((event.key.to_owned(), event.modifiers));
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_char_typed_pre(&self, _: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if worlds::covers(event.screen.id) {
            worlds::typed(event.c);
            return Flow::Cancel;
        }
        let mut pages = self.pages();
        if !pages.is_open() {
            return Flow::Continue;
        }
        pages.memory.input.typed.push(event.c);
        Flow::Cancel
    }

    fn screen_files_dropped(&self, _: &dyn ClientHost, event: &mut ScreenFilesDroppedEvent<'_>) {
        worlds::create::drop_files(event.paths);
        let mut pages = self.pages();
        if pages.is_open() {
            pages.memory.input.dropped.extend(event.paths.iter().cloned());
        }
    }
}

/// Whether it is the game's screen for a lost connection, which the mod draws itself.
fn is_lost(screen: &str) -> bool {
    screen == "disconnected" && cutscene::thrown::is_up()
}

fn cancel_if(canceled: bool) -> Flow {
    if canceled { Flow::Cancel } else { Flow::Continue }
}

impl Mod {
    /// Draws the wallpaper's next frame while a screen is in front of it.
    fn move_wallpaper(&self, host: &mut dyn ClientHost) {
        if !self.wallpaper.load(Ordering::Relaxed) || monitor()[0] {
            let made = show(host, WALLPAPER, &wallpaper::rgba());
            self.wallpaper.store(made, Ordering::Relaxed);
        }
    }

    /// And the small ones' next, while they can be picked.
    fn move_thumbnails(&self, host: &mut dyn ClientHost) {
        if self.pages().top().is_some_and(ui::Page::shows_wallpapers) {
            let own = wallpaper::own::picture().map(|_| wallpaper::own::ID);
            for id in wallpaper::ALL.into_iter().chain(own) {
                show(host, &settings::thumbnail(id), &wallpaper::draw(id, wallpaper::time()).rgba());
            }
        }
    }

    /// Makes the portrait's picture as big as the page has it.
    fn fit_portrait(&self, host: &mut dyn ClientHost, size @ [w, h]: [u32; 2]) {
        let mut made = self.portrait.lock().unwrap_or_else(|e| e.into_inner());
        if *made == Some(size) {
            return;
        }
        let Ok(id) = Identifier::parse(portrait::PICTURE) else { return };
        let clear = vec![0; w as usize * h as usize * 4];
        let result = if made.is_some() {
            host.update_dynamic_texture(&id, w, h, &clear)
        } else { host.create_dynamic_texture(&id, w, h, &clear)
        };
        match result {
            Ok(()) => *made = Some(size),
            Err(e) => eprintln!("dreamsmenu: no picture for the portrait: {e:?}"),
        }
    }

    fn pages(&self) -> std::sync::MutexGuard<'_, ui::Pages> {
        self.pages.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn title(&self) -> std::sync::MutexGuard<'_, title::Title> {
        self.title.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Gives a wallpaper's picture to the game; whether it is there now.
fn show(host: &mut dyn ClientHost, name: &str, rgba: &[u8]) -> bool {
    let Ok(id) = Identifier::parse(name) else { return false };
    let [w, h] = [wallpaper::W, wallpaper::H].map(|v| v as u32);
    if host.update_dynamic_texture(&id, w, h, rgba).is_ok() {
        return true;
    }
    let made = host.create_dynamic_texture(&id, w, h, rgba);
    if let Err(e) = &made {
        eprintln!("dreamsmenu: no wallpaper {name}: {e:?}");
    }
    made.is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn months() {
        // 1970-01-01, 2000-02-29, 2026-11-30, 2026-12-01, 2027-03-01
        assert_eq!([0, 11_016, 20_787, 20_788, 20_878].map(super::month), [1, 2, 11, 12, 3]);
    }
}
