// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Dresses the player and the animals: their skins, models, light and the player's name.
use super::{
    fnr_dreams_animals::Bodies,
    fnr_dreams_face::Layers,
    fnr_dreams_fx::Vertex,
    fnr_dreams_monitor as monitor,
    fnr_dreams_model::{self as model, Figure, Model, Paint},
    fnr_dreams_player::{Flight, Player, Worn},
    fnr_dreams_stage::Stage,
};
use glam::{Mat4, Vec3};
use horizon_assets::resource_source::ResourceSource;
use horizon_client::{
    auth,
    mobs::{EntityModelDocument, Part},
    skins::{self, Download, Kind, Textures},
    tab_list::default_skin,
};
use mod_dreamsmenu::{config, face::{self, Face, Shown}, skins as picked};
use std::{collections::HashMap, path::Path, sync::mpsc::Receiver};

/// How bright the original draws figures, beside the lit scene.
const BRIGHTNESS: f32 = 0.7297;

/// The wolf's collar is red.
const COLLAR: [f32; 3] = [0.7, 0.12, 0.12];

/// The signed-in player's name and looks.
pub struct Account {
    name: String,
    /// The skin everyone without their own has.
    fallback: &'static str,
    asked: Option<Receiver<Option<Textures>>>,
    /// What `picked::applied` was when they were asked for.
    applied: u64,
    textures: Option<Textures>,
    /// The skin and cape drawn now, by the game's own names for them.
    skin: Option<String>,
    cape: Option<String>,
}

impl Account {
    pub fn new(name: String) -> Self {
        let session = auth::current();
        let id = session.as_ref().map_or_else(|| horizon_protocol::crypto::offline_uuid(&name), |s| s.uuid);
        Self { name, fallback: default_skin(id), asked: Self::ask(), applied: picked::applied(), textures: None, skin: None, cape: None }
    }

    /// Asks Mojang what the account wears; nothing without one.
    fn ask() -> Option<Receiver<Option<Textures>>> {
        let session = auth::current()?;
        let (send, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(auth::own_textures(&session)));
        Some(asked)
    }

    /// Takes the account's skin once it is there; true when the looks changed.
    fn refresh(&mut self, downloads: &mut skins::Downloader) -> bool {
        if self.applied != picked::applied() {
            (self.asked, self.applied) = (Self::ask(), picked::applied());
        }
        if let Some(Ok(textures)) = self.asked.as_ref().map(Receiver::try_recv) {
            self.textures = textures.or(self.textures.take());
            self.asked = None;
        }
        let Some(textures) = &self.textures else { return false };
        let ready = |kind, url: &str| downloads.state(kind, url);
        let Some(skin) = skins::lookup(textures, false, ready) else { return false };
        let looks = (skin, skins::cape(textures));
        let new = looks != (self.skin.clone(), self.cape.clone());
        (self.skin, self.cape) = looks;
        new
    }

    fn slim(&self) -> bool {
        match (&self.skin, skins::offline_skin()) {
            (Some(_), _) => self.textures.as_ref().is_some_and(|t| t.slim),
            (None, Some((_, slim))) => *slim,
            (None, None) => self.fallback.contains("/slim/"),
        }
    }
}

pub struct Figures {
    paints: HashMap<Paint, wgpu::TextureView>,
    bodies: Option<Bodies>,
    /// The width of each of the font's characters.
    widths: Vec<f32>,
    font: Option<Picture>,
    account: Account,
    /// Which of the picker's looks are on; none before the first are.
    dressed: Option<u64>,
    /// The worn skin as it is, without a moving face.
    skin: Option<Picture>,
    face: Option<Face>,
    /// Whether the face was made to move, whether with a hat, and by which rig; none before it was, and for a new skin.
    faced: Option<(bool, bool, u64)>,
}

impl Figures {
    /// `source` has the player's resource packs, `look` those the scene is to show, and `root` holds the game's prepared files.
    pub fn new(source: &ResourceSource, look: &ResourceSource, root: &Path, mut account: Account, device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        // Put on afresh by `dress`.
        (account.skin, account.cape) = (None, None);
        let mut paints = HashMap::new();
        let mut widths = Vec::new();
        let mut font = None;
        let own = ResourceSource::directory(root.to_path_buf());
        for (paint, path, image) in [
            (Paint::Wolf, "entity/wolf/wolf_tame", animal(look, &own, "wolf", "entity/wolf/wolf_tame")),
            (Paint::Collar, "entity/wolf/wolf_collar", animal(look, &own, "wolf", "entity/wolf/wolf_collar")),
            (Paint::Fox, "entity/fox/fox", animal(look, &own, "fox", "entity/fox/fox")),
            (Paint::FoxSleep, "entity/fox/fox_sleep", animal(look, &own, "fox", "entity/fox/fox_sleep")),
            (Paint::Font, "font/ascii", picture(source, "font/ascii")),
            (Paint::Snowball, "block/snow", picture(look, "block/snow")),
            (Paint::Player, account.fallback, picture(source, account.fallback)),
        ] {
            match image {
                Ok(image) => {
                    if paint == Paint::Font {
                        widths = image.widths();
                    }
                    paints.insert(paint, image.upload(device, queue));
                    if paint == Paint::Font {
                        font = Some(image);
                    }
                }
                Err(e) => eprintln!("dreamsmenu: can't read the texture {path}: {e}"),
            }
        }
        let white = Picture { width: 1, height: 1, rgba: vec![255; 4] };
        paints.insert(Paint::White, white.upload(device, queue));
        for (paint, rgba) in [
            (Paint::Player, skins::offline_skin().map(|(rgba, _)| rgba.as_slice())),
            (Paint::Cape, skins::offline_cape()),
        ] {
            if let Some(rgba) = rgba {
                paints.insert(paint, Picture::skin(rgba).upload(device, queue));
            }
        }
        let bodies = EntityModelDocument::load(root)
            .inspect_err(|e| eprintln!("dreamsmenu: no animals: {e}"))
            .ok()
            .and_then(|all| Some(Bodies { wolf: body(&all.model("minecraft:wolf#main")?), fox: body(&all.model("minecraft:fox#main")?) }));
        Self { paints, bodies, widths, font, account, dressed: None, skin: None, face: None, faced: None }
    }

    /// Puts on what was picked, or else the account's own skin and cape once they are there.
    pub fn dress(&mut self, source: &ResourceSource, downloads: &mut skins::Downloader, device: &wgpu::Device, queue: &wgpu::Queue) {
        let is_new = self.account.refresh(downloads);
        let revision = picked::revision();
        if !is_new && self.dressed == Some(revision) {
            return;
        }
        let game = |name: &str| picture(source, name).inspect_err(|e| eprintln!("dreamsmenu: can't read the texture {name}: {e}")).ok();
        let worn = |name: &Option<String>| name.as_ref().and_then(|name| downloads.image(name)).map(Picture::skin);
        let offline = skins::offline_skin().map(|(rgba, _)| Picture::skin(rgba));
        let own = worn(&self.account.skin).or(offline);
        let is_default = own.is_none();
        let own = own.or_else(|| game(self.account.fallback));
        if let Some(face) = own.as_ref().and_then(|own| picked::face(&own.rgba)) {
            picked::tell_own(picked::Own { face, slim: self.account.slim(), is_default });
        }
        let (skin, cape) = match picked::looks() {
            None => (own, worn(&self.account.cape).or_else(|| skins::offline_cape().map(Picture::skin))),
            Some(looks) => {
                let skin = match &looks.skin {
                    picked::Skin::Picture(rgba) => Some(Picture::skin(rgba)),
                    picked::Skin::Game(name) => game(name),
                };
                (skin, looks.cape.as_deref().map(Picture::skin))
            }
        };
        if skin.is_some() {
            if let Some(skin) = &skin {
                face::desk::tell_worn(&self.account.name, skin.rgba.clone());
            }
            (self.skin, self.faced) = (skin, None);
        }
        match cape {
            Some(cape) => drop(self.paints.insert(Paint::Cape, cape.upload(device, queue))),
            None => drop(self.paints.remove(&Paint::Cape)),
        }
        self.dressed = Some(revision);
    }

    /// Makes the worn skin's face move, or not, as the settings say.
    pub fn set_face(&mut self, has_hat: bool, device: &wgpu::Device, queue: &wgpu::Queue) {
        let wanted = (config::read(|c| c.face_animations), has_hat, face::desk::version());
        let Some(skin) = self.skin.as_ref().filter(|_| self.faced != Some(wanted)) else { return };
        let mut rig = face::desk::rig();
        if !has_hat {
            rig.hat = face::rig::Hat::Hide;
        }
        self.face = Some(skin).filter(|_| wanted.0).and_then(|skin| Face::new(&skin.rgba, &rig));
        let below = self.face.as_ref().map(|face| Picture::skin(face.skin()));
        self.paints.insert(Paint::Player, below.as_ref().unwrap_or(skin).upload(device, queue));
        self.faced = Some(wanted);
    }

    pub fn face(&self) -> Option<&Face> {
        self.face.as_ref()
    }

    /// Takes the face to draw this frame, and what of it is on the hat.
    pub fn show_face(&mut self, shown: &Shown, [on_head, on_hat]: [Paint; 2], device: &wgpu::Device, queue: &wgpu::Queue) {
        for (paint, rgba) in [(on_head, Some(&shown.face)), (on_hat, shown.raised.as_ref())] {
            let Some(rgba) = rgba else { continue };
            let picture = Picture { width: face::DRAWN as u32, height: face::DRAWN as u32, rgba: rgba.clone() };
            match self.paints.get(&paint) {
                Some(view) => picture.write(view.texture(), queue),
                None => drop(self.paints.insert(paint, picture.upload(device, queue))),
            }
        }
    }

    /// Redraws the monitor's clock when it shows another time.
    pub fn set_clock(&mut self, stage: &mut Stage, device: &wgpu::Device, queue: &wgpu::Queue) {
        let minute = chrono::Local::now().format("%H:%M").to_string();
        let wallpaper = mod_dreamsmenu::wallpaper::current();
        if stage.monitor.shows == (minute.clone(), wallpaper) && self.paints.contains_key(&Paint::Monitor) {
            return;
        }
        let font = self.font.as_ref().map(|font| (font, self.widths.as_slice()));
        let welcome = mod_dreamsmenu::lang::trf("monitor.welcome", &[&self.account.name]);
        let shown = monitor::idle(font, &mod_dreamsmenu::wallpaper::draw(wallpaper, mod_dreamsmenu::wallpaper::time()).rgba(), &minute, &welcome);
        self.paints.insert(Paint::Monitor, shown.upload(device, queue));
        stage.monitor.shows = (minute, wallpaper);
    }

    /// The cubes of falling and flying snow.
    pub fn snow(vertices: Vec<Vertex>, brightness: f32) -> Figure {
        let bright = BRIGHTNESS * brightness;
        Figure { paint: Paint::Snow, vertices, color: [bright, bright, bright, 1.0], shaded: false, shadow: false }
    }

    pub fn into_account(self) -> Account {
        self.account
    }

    pub fn paint(&self, paint: Paint) -> wgpu::TextureView {
        self.paints.get(&paint).unwrap_or(&self.paints[&Paint::White]).clone()
    }

    /// What the player wears; `part` tells which of the skin's outer parts are on.
    pub fn worn(&self, part: &impl Fn(&str) -> bool) -> Worn {
        Worn {
            slim: picked::has_slim_arms(),
            cape: self.paints.contains_key(&Paint::Cape) && part("cape"),
            hat: part("hat"),
            jacket: part("jacket"),
            outer: ["right_sleeve", "left_sleeve", "right_pants_leg", "left_pants_leg"].map(part),
        }
    }

    /// The player out in space, in full daylight.
    pub fn floating(&self, player: &mut Player, face: Option<&Shown>, part: impl Fn(&str) -> bool) -> Vec<Figure> {
        Self::in_space(player.draw(&self.worn(&part), face), 0)
    }

    /// The player on the way between the scene and space, `away` of it from 0 to 1.
    pub fn leaving(&self, player: &mut Player, face: Option<&Shown>, part: impl Fn(&str) -> bool, scene: &str, light: &HashMap<[i32; 3], u8>, away: f32) -> Vec<Figure> {
        let place = (player.feet() + Vec3::Y).floor().as_ivec3().to_array();
        let here = lightmap(ambient(scene), light.get(&place).copied().unwrap_or(0), 0).map(|c| c * BRIGHTNESS);
        let mut figures = self.floating(player, face, part);
        for figure in &mut figures {
            for (c, here) in figure.color.iter_mut().zip(here) {
                *c = here + (*c - here) * away;
            }
        }
        figures
    }

    /// The player thrown out, lit a little by themself.
    pub fn thrown(&self, flight: &Flight, face: Option<&Shown>, part: impl Fn(&str) -> bool) -> Vec<Figure> {
        if flight.shown { Self::in_space(flight.draw(&self.worn(&part), face), 11) } else { Vec::new() }
    }

    /// The worn skin's pixels, if it is of the usual size.
    pub fn skin(&self) -> Option<&[u8]> {
        self.skin.as_ref().filter(|skin| [skin.width, skin.height] == [64; 2]).map(|skin| skin.rgba.as_slice())
    }

    fn in_space(layers: Layers, block: u8) -> Vec<Figure> {
        let [r, g, b] = lightmap(ambient("space"), block, 15).map(|c| c * BRIGHTNESS);
        let figure = |(paint, vertices)| Figure { paint, vertices, color: [r, g, b, 1.0], shaded: true, shadow: false };
        layers.into_iter().map(figure).collect()
    }

    /// `light` holds the light of the blocks, `part` which of the skin's outer parts are on.
    pub fn draw(&mut self, stage: &mut Stage, face: Option<&Shown>, dt: f32, light: &HashMap<[i32; 3], u8>, part: impl Fn(&str) -> bool, backdrop: u32) -> Vec<Figure> {
        let ambient = ambient(&stage.room.id);
        let lit = |at: Vec3, rgb: [f32; 3]| {
            let place = at.floor().as_ivec3().to_array();
            let light = lightmap(ambient, light.get(&place).copied().unwrap_or(0), 0);
            [0, 1, 2, 3].map(|i| if i < 3 { rgb[i] * light[i] * BRIGHTNESS } else { 1.0 })
        };
        let figure = |paint, vertices, color| Figure { paint, vertices, color, shaded: true, shadow: false };
        let white = [1.0; 3];
        let camera = stage.camera.pose();
        let mut out = Vec::new();
        let bright = BRIGHTNESS * (1.0 + 0.35 * (1.0 - stage.monitor.power));
        out.push(Figure { shaded: false, ..figure(Paint::Monitor, monitor::face(&stage.room), [bright, bright, bright, 1.0]) });
        if let (Some(animals), Some(bodies)) = (&stage.animals, &mut self.bodies) {
            let drawn = animals.draw(bodies, stage.time, camera.pos);
            let [wolf, fox] = [animals.wolf_at(), animals.fox_at()].map(|at| at + Vec3::Y * 0.5);
            let fur = if drawn.fox_asleep { Paint::FoxSleep } else { Paint::Fox };
            out.push(figure(Paint::Wolf, drawn.wolf.clone(), lit(wolf, white)));
            out.push(figure(Paint::Collar, drawn.wolf, lit(wolf, COLLAR)));
            out.push(figure(fur, drawn.fox, lit(fox, white)));
        }

        if stage.is_left {
            return out;
        }
        let worn = self.worn(&part);
        let color = lit(stage.player.feet() + Vec3::Y, white);
        for (paint, vertices) in stage.player.draw(&worn, face) {
            out.push(Figure { shadow: paint == Paint::Player, ..figure(paint, vertices, color) });
        }

        let mut snow = Vec::new();
        stage.player.draw_snow(&mut snow);
        out.push(figure(Paint::Snowball, snow, color));

        if !stage.shows_name() || !mod_dreamsmenu::config::read(|c| c.nametag) {
            return out;
        }
        let place = stage.player.tag(dt, camera);
        let full = lightmap(ambient, 15, 15).map(|c| c * BRIGHTNESS);
        let label = |paint, vertices, alpha| Figure { shaded: false, ..figure(paint, vertices, [full[0], full[1], full[2], alpha]) };
        let (mut text, mut back) = (Vec::new(), Vec::new());
        let width = |c: u8| match c {
            b' ' => 4.0,
            c => self.widths.get(usize::from(c)).map_or(0.0, |w| w + 1.0),
        };
        let name = self.account.name.as_bytes();
        let half = name.iter().map(|&c| width(c)).sum::<f32>() / 2.0;
        // A little behind the name, or the two would flicker.
        let behind = place * Mat4::from_translation(Vec3::NEG_Z * 0.04);
        model::flat(&behind, [-half - 1.0, -1.0, half, 9.0], [0.0, 0.0, 1.0, 1.0], &mut back);
        let mut x = -half;
        for &c in name {
            let (u, v) = (f32::from(c % 16) / 16.0, f32::from(c / 16) / 16.0);
            let wide = width(c) - 1.0;
            model::flat(&place, [x, 0.0, x + wide, 8.0], [u, v, u + wide / 128.0, v + 1.0 / 16.0], &mut text);
            x += width(c);
        }
        let mut backdrop = label(Paint::White, back, (backdrop >> 24) as f32 / 255.0);
        [backdrop.color[0], backdrop.color[1], backdrop.color[2]] = [0.0; 3];
        out.push(backdrop);
        out.push(label(Paint::Font, text, 1.0));
        out
    }
}

/// Each scene's own light where no block sheds any.
fn ambient(scene: &str) -> [f32; 3] {
    match scene {
        "snowy_glade" => [0.78, 0.82, 0.9],
        "campfire_night" => [0.06, 0.07, 0.11],
        "northern_lights" => [0.12, 0.17, 0.2],
        _ => [0.13, 0.14, 0.22],
    }
}

/// The colour of a place with so much light from blocks and the sky, each up to 15.
fn lightmap(ambient: [f32; 3], block: u8, sky: u8) -> [f32; 3] {
    let curve = |level: u8| {
        let l = f32::from(level) / 15.0;
        l / (4.0 - 3.0 * l)
    };
    let (block, sky) = (curve(block), curve(sky));
    let sources = [[1.05, 0.35], [0.86, 0.4], [0.64, 0.55]];
    std::array::from_fn(|i| {
        let v = (ambient[i] + block * sources[i][0] + sky * sources[i][1]).clamp(0.0, 1.0);
        let lifted = 1.0 - (1.0 - v).powi(4);
        v + (lifted - v) * 0.35
    })
}

/// The game's own model of an animal.
fn body(root: &Part) -> Model {
    fn add(model: &mut Model, part: &Part, parent: Option<usize>) {
        let faces = part.polygons.iter().map(|p| (p.vertices, p.normal)).collect();
        let [x, y, z, xr, yr, zr, ..] = part.pose;
        let at = model.add(&part.name, parent, [x, y, z, xr, yr, zr], faces);
        for child in &part.children {
            add(model, child, Some(at));
        }
    }
    let mut model = Model::default();
    add(&mut model, root, None);
    model
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn picture(source: &ResourceSource, path: &str) -> Result<Picture, String> {
    let bytes = source.read(&format!("assets/minecraft/textures/{path}.png")).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("too big")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    pixels.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::GrayscaleAlpha => pixels.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect(),
        other => return Err(format!("its colours are {other:?}")),
    };
    Ok(Picture { width: info.width, height: info.height, rgba })
}

/// An animal's texture from the packs if it fits the game's own model, else the game's `own`.
fn animal(look: &ResourceSource, own: &ResourceSource, mob: &str, path: &str) -> Result<Picture, String> {
    let plain = picture(own, path);
    let has_model = ["optifine", "emf"].iter().any(|by| look.contains(&format!("assets/minecraft/{by}/cem/{mob}.jem")));
    if has_model && plain.is_ok() {
        return plain;
    }
    match (picture(look, path), plain) {
        (Ok(image), Ok(plain)) if image.width * plain.height != image.height * plain.width => Ok(plain),
        (Err(_), plain) => plain,
        (image, _) => image,
    }
}

impl Picture {
    /// A skin or cape as the game keeps them, 64 pixels square.
    fn skin(rgba: &[u8]) -> Self {
        Self { width: 64, height: (rgba.len() / 256) as u32, rgba: rgba.to_vec() }
    }

    /// The width of each of a font sheet's 256 characters, on an eight-pixel grid.
    fn widths(&self) -> Vec<f32> {
        let (cell, tall) = (self.width / 16, self.height / 16);
        let used = |c: u32, x: u32| {
            (0..tall).any(|y| self.rgba[(((c / 16 * tall + y) * self.width + c % 16 * cell + x) * 4 + 3) as usize] != 0)
        };
        let width = |c| (0..cell).rev().find(|&x| used(c, x)).map_or(0, |x| x + 1);
        (0..256).map(|c| (width(c) * 8) as f32 / cell as f32).collect()
    }

    fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
        let size = wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dreams paint"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.write(&texture, queue);
        texture.create_view(&Default::default())
    }

    /// Into a texture of the same size.
    fn write(&self, texture: &wgpu::Texture, queue: &wgpu::Queue) {
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.width * 4), rows_per_image: None };
        queue.write_texture(texture.as_image_copy(), &self.rgba, layout, texture.size());
    }
}
