// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Plays the scene on Horizon's title screen, with the game's own block models and textures.
use super::{
    Game,
    fnr_dreams_camera::Pose,
    fnr_dreams_mth::lerp,
    fnr_dreams_figures::{Account, Figures},
    fnr_dreams_fx::{Fx, Layer, Mesh, Vertex},
    fnr_dreams_debris::Tile,
    fnr_dreams_layout::Layout,
    fnr_dreams_orbit::Phase,
    fnr_dreams_monitor::{self as monitor, Open, Screen},
    fnr_dreams_lost as lost,
    fnr_dreams_mesh::{self as mesh, Blocks, Facts, Quad, Sprite},
    fnr_dreams_model::Paint,
    fnr_dreams_portrait::Portrait,
    fnr_dreams_skins as skins,
    fnr_dreams_space::{self as space, Space},
    fnr_dreams_stage::Stage,
    fnr_dreams_throw::Ground,
    fnr_dreams_thrown::Thrown,
    fnr_dreams_title as title,
    fnr_dreams_travel::{self as travel, Travel},
    fnr_dreams_vanilla::{self as vanilla, Look},
};
use horizon_client::{
    block_sounds,
    block_sprites::parse_state,
    mesher::TintSource,
    mipmap,
    options_ui::Page,
    title::Mode,
    streaming::WorkerContext,
};
use mod_dreamsmenu::{audio, cutscene, face::{self, Mood, rig::Rig}, loading, portrait, tips, ui::View};
use horizon_core::position::BlockPos;
use horizon_world::{block_render::FaceVisibility, registry::BlockStateId, world_ray::shape_bounding_box};
use glam::Vec3;
use std::{collections::{BTreeMap, HashMap}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::Duration};

/// The atlas keeps this much of a texture repeated round it, in textures' sides.
const CELL: u32 = 3;
/// How many frames the changes of moving textures are spread over.
const FRAMES_A_TICK: usize = 3;

static MENU: Mutex<Option<Menu>> = Mutex::new(None);
/// Something else than the title was shown at the last frame.
static AWAY: AtomicBool = AtomicBool::new(false);
/// The monitor in the scene was clicked, which opens the options on it.
static MONITOR_CLICKED: AtomicBool = AtomicBool::new(false);

struct Menu {
    device: wgpu::Device,
    /// Its place in `scenes::SCENES`.
    scene: usize,
    fx: Fx,
    stage: Stage,
    /// The last frame's snow and glow, for their memory.
    sparks: [Vec<Vertex>; 2],
    baked: Option<Baked>,
    figures: Option<Figures>,
    /// The button under the mouse that the player answers, and for how long; negative once answered.
    hover: f32,
    output: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// While a world loads.
    space: Option<Space>,
    /// While the player's worlds or servers are in space.
    travel: Option<Travel>,
    /// While the player is thrown out of a server, and the face they make.
    thrown: Option<(Thrown, Mood)>,
    /// Where the camera and the player were among the planets when a new world was made.
    came_from: Option<(Pose, Vec3)>,
    portrait: Option<Portrait>,
}

/// A scene's quads and textures, made from one load of the resource packs.
struct Baked {
    look: Look,
    atlas: Atlas,
    meshes: Vec<(Layer, Mesh)>,
    light: HashMap<[i32; 3], u8>,
    /// The blocks under the player, and the quads without them.
    floor: Vec<Tile>,
    broken: Vec<(Layer, Mesh)>,
}

/// Draws the next frame of the scene into the mod's texture, which the title screen shows.
pub fn frame(game: &mut Game<'_>, elapsed: Duration) {
    mod_dreamsmenu::lang::use_game(horizon_client::lang::get);
    space::close(game);
    space::go_on(game);
    answer_tips(game);
    let server = lost::watch(game);
    if game.title.is_some() {
        cutscene::menu_frame();
    }
    // Nobody comes into view who is dead, or whose connection was lost on the way.
    if game.title.is_some() || game.screen == crate::game::Screen::Dead {
        loading::left();
        cutscene::drop_arrival();
    }
    let gave_up = loading::gave_up();
    if space::loads(game).is_none() {
        loading::idle();
    }
    // The game paused while another window had the focus, but its menu can't be seen under the
    // loading screen: the player goes straight on.
    if game.window_focused() && game.screen == crate::game::Screen::Paused && loading::covers_world() {
        game.set_screen(crate::game::Screen::Playing);
        game.capture(true);
    }
    cutscene::set_away(!game.window_focused() || game.screen != crate::game::Screen::Playing || game.screen_over_playing());
    // The scene goes on until the world is seen.
    let loads = space::progress(game).or_else(|| loading::covers_world().then_some(1.0));
    serve_travel(game, loads.is_some());
    if game.title.is_none() && loads.is_none() {
        if game.player.is_none() || game.remote_screen_up() {
            return;
        }
        let shows = space::arrived() && !gave_up && game.screen != crate::game::Screen::Dead;
        if shows && MENU.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.space.is_some() || m.travel.is_some()) {
            loading::joined();
            cutscene::joined(game.external_server());
            // The game leaves the mouse free if another window has the focus now. This way it
            // takes the mouse once the player is back.
            game.set_mouse_grabbed(true);
            return;
        }
        // A world is being played: give its memory back.
        *MENU.lock().unwrap_or_else(|e| e.into_inner()) = None;
        vanilla::forget();
        lost::plays();
        audio::set_shown(audio::Shown::Nothing);
        monitor::use_screen(game, None);
        return;
    }
    let Some((handle, size)) = game.dynamic_textures.lookup(mod_dreamsmenu::SCENE) else { return };
    if let Some(metrics) = game.pointer_metrics() {
        mod_dreamsmenu::start_gui(metrics.gui.size.map(|v| v as f32));
    }
    let gui = mod_dreamsmenu::gui_size();
    // From -1 to 1, right and up.
    let across = |[x, y]: [f32; 2]| [(x / gui[0]) * 2.0 - 1.0, 1.0 - (y / gui[1]) * 2.0];
    if game.link_prompt.is_some() || loads.is_some() {
        mod_dreamsmenu::cover_title();
    }
    // The first frame of the title after another screen, which the mods aren't told of yet.
    let is_away = game.link_prompt.is_some() || loads.is_some() || game.screen != crate::game::Screen::Playing
        || !game.title.as_ref().is_some_and(|t| matches!(t.mode, Mode::Main))
        || MENU.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.travel.is_some());
    let returns = AWAY.swap(is_away, Ordering::Relaxed) && !is_away;
    let shown = game.title.as_ref().filter(|_| (mod_dreamsmenu::title_shown() || returns) && game.link_prompt.is_none());
    title::watch(shown, &game.gui.atlas, gui);
    let pointer = mod_dreamsmenu::mouse();
    let click = mod_dreamsmenu::take_click().filter(|&at| button_at(game, gui, at).is_none());
    let over = button_at(game, gui, pointer);
    let aspect = size[0] as f32 / size[1] as f32;
    let (look, is_waiting) = vanilla::look(game);
    let open = Open::now(game);
    let store = game.dynamic_textures.gpu_store();
    let root = game.vanilla_root();
    let Some(renderer) = &mut game.renderer else { return };
    let device = &renderer.device;
    let mut slot = MENU.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|m| m.device != *device) {
        *slot = None;
    }
    let scene = mod_dreamsmenu::scene();
    let layout = match &*slot {
        Some(menu) if menu.scene == scene => None,
        _ => match Layout::parse(mod_dreamsmenu::scenes::SCENES[scene]) {
            Ok(layout) => Some(layout),
            Err(e) => return eprintln!("dreamsmenu: a scene can't be read: {e}"),
        },
    };
    match (&mut *slot, layout) {
        (_, None) => {}
        // Another one was chosen.
        (Some(menu), Some(layout)) => {
            menu.stage.swap(layout, aspect);
            (menu.scene, menu.baked) = (scene, None);
        }
        (None, Some(layout)) => *slot = Some(Menu {
            device: device.clone(),
            scene,
            fx: Fx::new(device, wgpu::TextureFormat::Rgba8Unorm),
            stage: Stage::new(layout, true),
            sparks: Default::default(),
            baked: None,
            figures: None,
            hover: 0.0,
            output: None,
            space: None,
            travel: None,
            thrown: None,
            came_from: None,
            portrait: None,
        }),
    }
    let Some(menu) = slot.as_mut() else { return };
    // What is shown stays until the better look is there.
    if menu.baked.as_ref().is_none_or(|b| !is_waiting && b.look.context.render.generation != look.context.render.generation) {
        menu.baked = Some(bake(device, &renderer.queue, &look, scene, &menu.stage.room, &|state| {
            block_sounds::own(&game.res.core.facts.get(state).sounds).break_sound.to_string()
        }));
        let source = game.pack.source.clone();
        let read = move |name: &str| source.read(name).ok();
        audio::set_files(Arc::new(read), Game::game_dir().join("config/dreamsmenu/music"));
        audio::effects::set_makers(menu.stage.room.makers());
        let registry = look.context.assets.registry;
        let boxed = |state: &str| {
            let shape = game.collision.empty_context_shape(parse_state(registry, state)?).ok()??;
            let bounds = shape_bounding_box(&shape, BlockPos::new(0, 0, 0))?;
            Some([bounds.min_position(), bounds.max_position()].map(|p| glam::DVec3::from(p.components()).as_vec3()))
        };
        menu.stage.ground = Some(Ground::new(&menu.stage.room, boxed));
        mod_dreamsmenu::wallpaper::own::use_png(skins::decode_wallpaper);
        mod_dreamsmenu::skins::start(skins::NET, Game::game_dir().join("config/dreamsmenu"));
        let account = menu.figures.take().map(Figures::into_account);
        let account = account.unwrap_or_else(|| Account::new(player_name(game.options.player_name.as_ref())));
        menu.figures = Some(Figures::new(&game.pack.source, &look.source, &root, account, device, &renderer.queue));
    }
    let (Some(baked), Some(figures)) = (&mut menu.baked, &mut menu.figures) else { return };
    figures.dress(&game.pack.source, &mut game.skin_downloads.borrow_mut(), device, &renderer.queue);
    let dt = elapsed.as_secs_f32().min(0.1);
    let looks = mod_dreamsmenu::view();
    if menu.travel.is_none() && loads.is_none() {
        menu.travel = travel::begin(game.title.as_ref(), &menu.stage.room, menu.stage.camera.pose(), &baked.floor);
        if space::take_rise() && let Some(scene) = &mut menu.travel {
            scene.orbit().rise();
        }
    }
    menu.stage.is_left = menu.travel.is_some();
    match loads.filter(|_| menu.travel.is_none()) {
        Some(progress) => menu.space.get_or_insert_with(|| Space::new(&menu.stage.room, menu.came_from.take())).update(dt, progress),
        None => menu.space = None,
    }
    let thrown = cutscene::thrown::advance(if server.is_some() { 0.0 } else { dt });
    if let Some((ban, _)) = thrown.filter(|_| menu.thrown.is_none()) {
        menu.thrown = Some((Thrown::new(ban, &server.unwrap_or_default()), Mood::default()));
        audio::effects::prepare_thrown(ban);
    }
    match (thrown, &mut menu.thrown) {
        (Some((_, time)), Some((scene, _))) => {
            scene.update(time);
            scene.cut(figures.skin(), mod_dreamsmenu::skins::has_slim_arms());
        }
        _ => menu.thrown = None,
    }
    let open = if menu.travel.is_some() { Open::Other } else { open };
    menu.stage.monitor.watch(open, looks != View::Same, dt);
    menu.stage.look(looks);
    menu.stage.player.spin_goal = if looks.is_looks() { menu.stage.player.spin_goal + mod_dreamsmenu::skin::take_spin() } else { 0.0 };
    menu.stage.update(dt, across(pointer), aspect);
    if let Some(scene) = &mut menu.travel {
        if scene.orbit().phase() == Phase::Falling {
            tips::falls(game.settings.file.bool("directionalAudio"));
        }
        scene.orbit().update(dt, across(pointer), aspect, menu.stage.camera.pose());
        scene.tell(game.settings.file.bool("hideServerAddress"), aspect, gui);
    } else {
        travel::hide();
    }
    if let Some(at) = click {
        if menu.stage.on_monitor(across(at), aspect) {
            MONITOR_CLICKED.store(true, Ordering::Relaxed);
        } else {
            menu.stage.click(across(at), aspect);
        }
    }
    if over.is_none() && mod_dreamsmenu::title::own_button(pointer).is_none() && mod_dreamsmenu::on_title() {
        mod_dreamsmenu::title::set_snow(menu.stage.point(across(pointer), aspect));
    }
    if let Some(show) = mod_dreamsmenu::styles::take_show() {
        menu.stage.player.show(&show);
    }
    // Resting on Multiplayer makes the player wave.
    if over.as_deref() != Some("menu.multiplayer") || !menu.stage.camera.arrived() {
        menu.hover = 0.0;
    } else if menu.hover >= 0.0 {
        menu.hover += dt;
        if menu.hover > 0.5 {
            menu.hover = -1.0;
            menu.stage.player.react();
        }
    }

    if menu.output.as_ref().is_none_or(|(t, _)| [t.width(), t.height()] != size) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dreams output"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        menu.output = Some((texture, view));
    }
    let Some((output, output_view)) = &menu.output else { return };
    figures.set_clock(&mut menu.stage, device, &renderer.queue);
    baked.atlas.animate(&renderer.queue, &baked.look.context, (menu.stage.time * 20.0) as u64);

    let mut encoder = device.create_command_encoder(&Default::default());
    let rig = if figures.face().is_some() { face::desk::rig() } else { Rig::default() };
    let orbit = menu.travel.as_mut().filter(|_| menu.thrown.is_none()).map(Travel::orbit);
    let [snow, glow] = match (&mut menu.thrown, &orbit, &menu.space) {
        (Some((scene, _)), ..) => scene.draw(&rig),
        (None, Some(orbit), _) => {
            let mut drawn = orbit.draw();
            if orbit.sees_room() {
                drawn.iter_mut().zip(menu.stage.sparks(std::mem::take(&mut menu.sparks))).for_each(|(all, more)| all.extend(more));
            }
            drawn
        }
        (None, None, Some(space)) => space.draw(),
        (None, None, None) => menu.stage.sparks(std::mem::take(&mut menu.sparks)),
    };
    let pieces = orbit.as_ref().map(|orbit| orbit.pieces(&baked.light)).filter(|p| !p.is_empty());
    let pieces = pieces.map(|pieces| Mesh::quads(device, &pieces));
    let glow_mesh = (!glow.is_empty()).then(|| Mesh::quads(device, &glow));
    let settings = &game.settings;
    let part = |name: &str| settings.file.bool(&format!("modelPart_{name}"));
    figures.set_face(part("hat"), device, &renderer.queue);
    let mut orbit = orbit;
    let player = match (&mut orbit, &mut menu.space) {
        (Some(orbit), _) => &mut orbit.player,
        (None, Some(space)) => &mut space.player,
        (None, None) => &mut menu.stage.player,
    };
    let face = figures.face().map(|face| match &mut menu.thrown {
        Some((scene, mood)) => mood.show(face, scene.flight.emotion, scene.time()),
        None => player.look(face),
    });
    if let Some(shown) = &face {
        figures.show_face(shown, [Paint::Face, Paint::FaceOnHat], device, &renderer.queue);
    }
    let backdrop = settings.text_background(0.35);
    let mut drawn = match (&menu.thrown, &mut orbit, &mut menu.space) {
        (Some((scene, _)), ..) => figures.thrown(&scene.flight, face.as_ref(), part),
        (None, Some(orbit), _) => {
            let mut drawn = Vec::new();
            if orbit.sees_room() {
                drawn = figures.draw(&mut menu.stage, None, dt, &baked.light, part, backdrop);
            }
            if orbit.shows_player() {
                let away = orbit.away();
                drawn.extend(figures.leaving(&mut orbit.player, face.as_ref(), part, &menu.stage.room.id, &baked.light, away));
            }
            drawn
        }
        (None, None, Some(space)) => figures.floating(&mut space.player, face.as_ref(), part),
        (None, None, None) => figures.draw(&mut menu.stage, face.as_ref(), dt, &baked.light, part, backdrop),
    };
    let (view, dim, bright) = match (&menu.thrown, &orbit, &menu.space) {
        (Some((scene, _)), ..) => (scene.view(aspect), scene.sky().0, 1.0),
        (None, Some(orbit), _) => (orbit.view(aspect), 0.0, lerp(orbit.away(), menu.stage.room.snow_brightness, 1.0)),
        (None, None, Some(space)) => (space.view(aspect), 0.0, 1.0),
        (None, None, None) => (menu.stage.view(aspect), menu.stage.dim, menu.stage.room.snow_brightness * (1.0 - menu.stage.dim)),
    };
    drawn.push(Figures::snow(snow, bright));
    let room = match &orbit {
        _ if menu.space.is_some() || menu.thrown.is_some() => &[][..],
        Some(orbit) if !orbit.sees_room() => &[],
        Some(orbit) if orbit.is_broken() => &baked.broken,
        _ => &baked.meshes,
    };
    let meshes: Vec<_> = room.iter().map(|(l, m)| (*l, m)).chain(pieces.as_ref().map(|m| (Layer::Solid, m))).collect();
    let paints = |paint| figures.paint(paint);
    menu.fx.render(device, &mut encoder, output_view, size, &menu.stage.room, &view, &baked.atlas.view, &meshes, &drawn, &paints, glow_mesh.as_ref(), dim, menu.thrown.as_ref().is_some_and(|(scene, _)| scene.sky().1));
    menu.sparks = [drawn.pop().map(|snow| snow.vertices).unwrap_or_default(), glow];
    // The portrait on an open page. Its picture is made after the page asks for it.
    let asked = portrait::asked();
    let target = asked.as_ref().and_then(|ask| game.dynamic_textures.lookup(portrait::PICTURE).filter(|t| t.1 == ask.pixels));
    match (&asked, target) {
        (Some(ask), Some((handle, _))) => {
            let shown = menu.portrait.get_or_insert_with(|| Portrait::new(&ask.style));
            portrait::tell(shown.update(dt, ask));
            let face = figures.face().map(|face| shown.look(face));
            if let Some(face) = &face {
                figures.show_face(face, [Paint::PortraitFace, Paint::PortraitFaceOnHat], device, &renderer.queue);
            }
            let body = shown.draw(ask, &figures.worn(&part), face.as_ref());
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("dreams portrait"),
                size: wgpu::Extent3d { width: ask.pixels[0], height: ask.pixels[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = made.create_view(&Default::default());
            menu.fx.portrait(device, &mut encoder, &view, ask.size, &body, &|paint| figures.paint(paint));
            let (page, _, _) = store.lock().unwrap_or_else(|e| e.into_inner()).view_sampler_and_revision(
                device,
                &mut renderer.uploads,
                &mut encoder,
                handle,
            );
            if page.texture().size() == made.size() {
                encoder.copy_texture_to_texture(made.as_image_copy(), page.texture().as_image_copy(), made.size());
            }
        }
        (None, _) => menu.portrait = None,
        _ => {}
    }
    // Into the texture the title screen draws. Its size lags the window's by a frame, and in the
    // first one it doesn't exist.
    let (shown, _, _) = store.lock().unwrap_or_else(|e| e.into_inner()).view_sampler_and_revision(
        device,
        &mut renderer.uploads,
        &mut encoder,
        handle,
    );
    if shown.texture().size() == output.size() {
        encoder.copy_texture_to_texture(
            output.as_image_copy(),
            shown.texture().as_image_copy(),
            output.size(),
        );
    }
    renderer.uploads.finish(&encoder);
    renderer.queue.submit([encoder.finish()]);
    let pose = menu.stage.camera.pose();
    audio::effects::set_listener(Some(audio::effects::Listener { at: pose.pos.into(), yaw: pose.yaw }));
    audio::set_shown(match (&menu.thrown, &mut menu.travel, &menu.space) {
        (Some(_), ..) => audio::Shown::ThrownOut,
        (None, Some(scene), _) => match scene.orbit().sound_distance() {
            away if away <= 0.0 => audio::Shown::Scene,
            away if away >= 1.0 => audio::Shown::Space,
            away => audio::Shown::Between(away),
        },
        (None, None, Some(_)) => audio::Shown::Space,
        (None, None, None) => audio::Shown::Scene,
    });
    if menu.space.is_some() || menu.travel.is_some() {
        mod_dreamsmenu::set_monitor(false, false);
        drop(slot);
        return monitor::use_screen(game, None);
    }
    mod_dreamsmenu::title::set_feet(menu.stage.feet_seen(&view, gui));
    mod_dreamsmenu::set_monitor(menu.stage.monitor.used, menu.stage.monitor_ready());
    let laid = menu.stage.monitor.used.then(|| (Screen::new(&menu.stage.room, view.projection * view.view, gui), menu.stage.monitor.power));
    drop(slot);
    monitor::use_screen(game, laid);
}

/// Opens what a tip's button leads to, and closes it again.
fn answer_tips(game: &mut Game<'_>) {
    tips::set_toasts(game.toast_slots_used());
    let on_title = game.title.is_some();
    if MONITOR_CLICKED.swap(false, Ordering::Relaxed) && on_title && mod_dreamsmenu::on_title() {
        game.open_options_at(true, Page::Main);
    }
    match tips::take_act() {
        Some(tips::Act::Settings(tab)) => {
            tips::open_tab(tab);
            if game.screen != crate::game::Screen::Options {
                game.open_options_at(on_title, Page::Main);
            }
        }
        Some(tips::Act::Sounds) => game.open_options_at(on_title, Page::Sound),
        None => {}
    }
    if tips::take_leave() && game.screen == crate::game::Screen::Options {
        game.set_screen(if on_title { crate::game::Screen::Playing } else { crate::game::Screen::Paused });
    }
}

/// Goes on with the player's worlds or servers in space, while they are shown.
fn serve_travel(game: &mut Game<'_>, loads: bool) {
    // Without the lock, as the game may open a world here.
    let taken = MENU.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|m| m.travel.take());
    let Some(mut scene) = taken else { return };
    let goes_on = scene.serve(game, loads);
    if let Some(menu) = MENU.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        menu.came_from = (loads && !goes_on).then(|| (scene.orbit().pose(), scene.orbit().feet()));
        menu.travel = goes_on.then_some(scene);
    }
}

/// The signed-in player's name, or the one the game keeps for playing offline.
fn player_name(known: Option<&String>) -> String {
    known.cloned().unwrap_or_else(|| {
        horizon_client::offline_name::load_or_create(&horizon_client::logging::player_dir())
    })
}

/// The name of the title screen's button there, a translation key where it has one.
fn button_at(game: &Game<'_>, [w, h]: [f32; 2], [x, y]: [f32; 2]) -> Option<String> {
    let shown = game.title.as_ref().filter(|_| mod_dreamsmenu::on_title())?;
    let children = shown.init_children(w, h, &game.gui.atlas);
    let hit = children.into_iter().find(|child| {
        let [left, top, wide, tall] = title::seen(child.bounds);
        (left..left + wide).contains(&x) && (top..top + tall).contains(&y)
    })?;
    Some(hit.label)
}

fn bake(device: &wgpu::Device, queue: &wgpu::Queue, look: &Look, scene: usize, room: &Layout, breaks: &dyn Fn(BlockStateId) -> String) -> Baked {
    let mut blocks = GameBlocks::new(device, queue, &look.context, room);
    let made = mesh::build(room, &mut blocks);
    let light = made.light.clone();
    let floor = blocks.floor(room, breaks);
    let broken = Layout::parse(mod_dreamsmenu::scenes::SCENES[scene]).map(|mut left| {
        left.blocks = room.blocks.as_chunks::<4>().0.iter().filter(|b| !under(room, b)).flatten().copied().collect();
        layers(device, mesh::build(&left, &mut blocks))
    });
    Baked {
        look: look.clone(),
        meshes: layers(device, made),
        light,
        floor,
        broken: broken.unwrap_or_default(),
        atlas: blocks.atlas,
    }
}

fn layers(device: &wgpu::Device, made: mesh::Meshes) -> Vec<(Layer, Mesh)> {
    [(Layer::Solid, made.solid), (Layer::Cutout, made.cutout), (Layer::Translucent, made.translucent)]
        .into_iter()
        .filter(|(_, quads)| !quads.is_empty())
        .map(|(layer, quads)| (layer, Mesh::quads(device, &quads)))
        .collect()
}

/// Whether a block is of the floor the player falls through.
fn under(room: &Layout, block: &[i32; 4]) -> bool {
    let [x, y, z] = room.player_pos.map(|v| v.floor() as i32);
    (block[0] - x).abs() <= 1 && (block[2] - z).abs() <= 1 && (block[1] == y || block[1] == y - 1)
}

/// The scene's textures side by side: a page of the game's own array can hold thousands.
struct Atlas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// A texture's side in pixels.
    side: u32,
    across: u32,
    cells: BTreeMap<u32, u32>,
    presents: BTreeMap<&'static str, u32>,
    /// The frame each moving texture shows.
    shown: BTreeMap<u32, horizon_client::sprites::FrameBlend>,
    /// Which of them come first this time.
    turn: usize,
}

impl Atlas {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, context: &WorkerContext, layers: &[u32]) -> Self {
        let render = &context.render;
        let side = render.sprite_size;
        let count = (layers.len() + mod_dreamsmenu::presents::PRESENTS.len()) as u32;
        let limit = device.limits().max_texture_dimension_2d / (side * CELL);
        let across = count.isqrt().saturating_add(1).min(limit.max(1));
        let extent = across * side * CELL;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dreams atlas"),
            size: wgpu::Extent3d { width: extent, height: extent, depth_or_array_layers: 1 },
            mip_level_count: side.ilog2().min(4) + 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let mut atlas = Self {
            texture,
            view,
            side,
            across,
            cells: BTreeMap::new(),
            presents: BTreeMap::new(),
            shown: BTreeMap::new(),
            turn: 0,
        };
        let pixels = render.pixels.get();
        let bytes = (side * side * 4) as usize;
        for (cell, &layer) in layers.iter().enumerate() {
            let settings = render.sprite_mips.get(layer as usize).copied().unwrap_or_default();
            if let Some(image) = pixels.get(layer as usize * bytes..(layer as usize + 1) * bytes) {
                atlas.write(queue, cell as u32, image, settings);
            }
            atlas.cells.insert(layer, cell as u32);
        }
        for (i, (name, image)) in mod_dreamsmenu::presents::PRESENTS.iter().enumerate() {
            let cell = (layers.len() + i) as u32;
            // Sixteen pixels across, like Minecraft's own.
            let scaled: Vec<u8> = (0..side * side)
                .flat_map(|p| {
                    let at = ((p / side * 16 / side) * 16 + p % side * 16 / side) as usize * 4;
                    [image[at], image[at + 1], image[at + 2], image[at + 3]]
                })
                .collect();
            atlas.write(queue, cell, &scaled, Default::default());
            atlas.presents.insert(name, cell);
        }
        atlas
    }

    /// Puts a texture, repeated round itself, and its smaller copies in a cell.
    fn write(&self, queue: &wgpu::Queue, cell: u32, image: &[u8], settings: mipmap::Settings) {
        let base = mipmap::Image {
            width: self.side,
            height: self.side,
            pixels: image.as_chunks::<4>().0.to_vec(),
        };
        let levels = mipmap::generate(base, self.texture.mip_level_count() - 1, settings);
        for (level, image) in levels.iter().enumerate().take(self.texture.mip_level_count() as usize) {
            let (side, wide) = (image.width, image.width * CELL);
            let repeated: Vec<[u8; 4]> = (0..wide * wide)
                .map(|p| image.pixels[(p / wide % side * side + p % wide % side) as usize])
                .collect();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d { x: cell % self.across * wide, y: cell / self.across * wide, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                repeated.as_flattened(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(wide * 4), rows_per_image: None },
                wgpu::Extent3d { width: wide, height: wide, depth_or_array_layers: 1 },
            );
        }
    }

    /// Where a cell's texture is, as left, top, right and bottom.
    fn place(&self, cell: u32) -> [f32; 4] {
        let whole = (self.across * CELL) as f32;
        let at = |c: u32| (c * CELL + 1) as f32 / whole;
        let (x, y) = (at(cell % self.across), at(cell / self.across));
        [x, y, x + 1.0 / whole, y + 1.0 / whole]
    }

    fn animate(&mut self, queue: &wgpu::Queue, context: &WorkerContext, tick: u64) {
        let moving: Vec<_> = context.render.animations.iter().filter_map(|a| Some((a, *self.cells.get(&a.layer)?))).collect();
        // A few a frame: all at once are felt as a stutter.
        let most = moving.len().div_ceil(FRAMES_A_TICK);
        let mut done = 0;
        self.turn = self.turn.wrapping_add(1);
        for i in 0..moving.len() {
            let (animation, cell) = moving[(i + self.turn * most) % moving.len()];
            let blend = animation.blend(tick);
            if done == most {
                break;
            }
            if self.shown.insert(animation.layer, blend) == Some(blend) {
                continue;
            }
            done += 1;
            let mut image = animation.frame_at(blend.frame, self.side);
            if blend.millis > 0 {
                let next = animation.frame_at(blend.next, self.side);
                for (a, b) in image.iter_mut().zip(next) {
                    *a = ((u32::from(*a) * (1000 - blend.millis) + u32::from(b) * blend.millis) / 1000) as u8;
                }
            }
            let settings = context.render.sprite_mips.get(animation.layer as usize).copied().unwrap_or_default();
            self.write(queue, cell, &image, settings);
        }
    }
}

struct GameBlocks {
    context: Arc<WorkerContext>,
    visibility: FaceVisibility,
    /// By palette index; a name this game doesn't know has none.
    states: Vec<Option<BlockStateId>>,
    leaves: Vec<bool>,
    grass: u32,
    foliage: u32,
    atlas: Atlas,
}

impl GameBlocks {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, context: &Arc<WorkerContext>, room: &Layout) -> Self {
        let registry = context.assets.registry;
        let states: Vec<_> = room.palette.iter().map(|s| parse_state(registry, s)).collect();
        for (name, _) in room.palette.iter().zip(&states).filter(|(_, s)| s.is_none()) {
            eprintln!("dreamsmenu: this Minecraft has no block {name}");
        }
        let boxes = room.boxes.iter().filter_map(|b| parse_state(registry, b.texture.as_deref()?));
        let mut layers: Vec<u32> = Vec::new();
        for state in states.iter().copied().flatten().chain(boxes) {
            layers.extend(context.render.model_catalog.particle(state));
            // Every variant a position could pick is baked under the state's own seeds.
            for seed in 0..32 {
                if let Ok(models) = context.render.model_catalog.collect_seeded(state, seed * 977) {
                    layers.extend(models.iter().flat_map(|(_, m)| m.faces.iter().map(|f| f.layer)));
                }
            }
        }
        layers.sort_unstable();
        layers.dedup();
        Self {
            context: context.clone(),
            visibility: context.tables.visibility.clone(),
            states,
            leaves: room.palette.iter().map(|s| s.split('[').next().is_some_and(|n| n.ends_with("_leaves"))).collect(),
            grass: room.grass_tint as u32,
            foliage: room.foliage_tint as u32,
            atlas: Atlas::new(device, queue, context, &layers),
        }
    }

    fn floor(&self, room: &Layout, breaks: &dyn Fn(BlockStateId) -> String) -> Vec<Tile> {
        let tile = |b: &[i32; 4]| {
            let name = &room.palette[b[3] as usize];
            let state = self.states[b[3] as usize]?;
            let Sprite { uv, tint } = self.side(name, mod_api::Direction::Up as usize)?;
            let sound = breaks(state);
            let sounds = sound.strip_prefix("minecraft:block.").and_then(|s| s.strip_suffix(".break")).unwrap_or("stone");
            Some(Tile { at: [b[0], b[1], b[2]], uv, tint, thin: name.contains("carpet"), sounds: sounds.to_owned() })
        };
        room.blocks.as_chunks::<4>().0.iter().filter(|b| under(room, b)).filter_map(tile).collect()
    }

    fn tint(&self, state: BlockStateId, index: i32) -> [f32; 3] {
        let rgb = match self.context.tables.tint_source(state, index) {
            Some(TintSource::Grass) => self.grass,
            Some(TintSource::Foliage) => self.foliage,
            Some(TintSource::Fixed(rgb)) => rgb,
            // What the original answers for every other biome colour.
            Some(_) => 4_159_204,
            None => return [1.0; 3],
        };
        [rgb >> 16, rgb >> 8, rgb].map(|c| (c & 0xFF) as f32 / 255.0)
    }
}

impl Blocks for GameBlocks {
    fn facts(&self, state: usize) -> Facts {
        let known = self.states[state].and_then(|s| self.context.tables.facts(s));
        known.map_or(
            Facts { emission: 0, blocks_light: false, solid: false, permeable: true, full: false, shade: 1.0 },
            |f| Facts {
                emission: f.emission,
                blocks_light: f.solid_render,
                solid: f.solid_render,
                permeable: f.light_permeable,
                full: f.full_collision,
                shade: f.shade,
            },
        )
    }

    fn quads(&self, index: usize, [x, y, z]: [i32; 3], out: &mut Vec<Quad>) {
        let Some(state) = self.states[index] else { return };
        let mut models = Vec::new();
        if self.context.render.model_catalog.models_at(state, BlockPos::new(x, y, z), &mut models).is_err() {
            return;
        }
        let offset = self.context.tables.offset(state, x, z).unwrap_or_default();
        let dark = self.context.tables.facts(state).is_none_or(|f| f.emission == 0);
        for model in models {
            for face in &model.faces {
                let quad = &face.quad;
                let Some(&cell) = self.atlas.cells.get(&face.layer) else { continue };
                let [u0, v0, u1, v1] = self.atlas.place(cell);
                let layer = match (face.translucent, face.opaque && !self.leaves[index]) {
                    (true, _) => Layer::Translucent,
                    (false, true) => Layer::Solid,
                    (false, false) => Layer::Cutout,
                };
                let shaded = quad.shade_direction_override.unwrap_or(quad.facing) as usize;
                out.push(Quad {
                    pos: quad.positions.map(|p| std::array::from_fn(|i| p[i] + offset[i] as f32)),
                    uv: quad.uv.map(|[u, v]| [u0 + (u1 - u0) * u, v0 + (v1 - v0) * v]),
                    facing: quad.facing as usize,
                    cull: quad.cull.map(|d| d as usize),
                    shade: quad.shade.then_some(shaded),
                    emission: quad.light_emission,
                    tint: self.tint(state, quad.tint_index),
                    layer,
                    occlusion: dark && quad.ambient_occlusion.unwrap_or(model.ambient_occlusion),
                });
            }
        }
    }

    fn shows(&mut self, state: usize, neighbor: usize, dir: usize) -> bool {
        let (Some(a), Some(b)) = (self.states[state], self.states[neighbor]) else { return true };
        self.visibility.should_render_face(a, b, mod_api::Direction::ALL[dir], true).unwrap_or(true)
    }

    fn side(&self, block: &str, dir: usize) -> Option<Sprite> {
        let state = parse_state(self.context.assets.registry, block)?;
        let catalog = &self.context.render.model_catalog;
        let models = catalog.collect_seeded(state, 42).ok()?;
        let faces = || models.iter().flat_map(|(_, m)| &m.faces);
        let face = faces()
            .find(|f| f.quad.cull.is_some_and(|d| d as usize == dir))
            .or_else(|| faces().find(|f| f.quad.cull.is_none() && f.quad.facing as usize == dir));
        let layer = face.map(|f| f.layer).or_else(|| catalog.particle(state))?;
        Some(Sprite {
            uv: self.atlas.place(*self.atlas.cells.get(&layer)?),
            tint: face.map_or([1.0; 3], |f| self.tint(state, f.quad.tint_index)),
        })
    }

    fn present(&self, color: &str, top: bool) -> Option<Sprite> {
        let name = format!("{color}_{}", if top { "top" } else { "side" });
        Some(Sprite { uv: self.atlas.place(*self.atlas.presents.get(name.as_str())?), tint: [1.0; 3] })
    }
}
