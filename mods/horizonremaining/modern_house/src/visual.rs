//! O que se mexe no cliente. Um móvel parado é só terreno: aqui ele responde "nada" uma vez, e o jogo guarda a resposta.
use crate::estado::{self, Kind, NS, Pos, Room, St, Tank, at};
use crate::mundo::{DRAPE, SWING};
use crate::tabela::{COLORS, PIECES};
use crate::{lock, tela};
use mod_api::{
    BlockEntityDrawContext, BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockEntityViewDistanceEvent, BlockPart, BlockState, ClientHost, Compound,
    Host, Identifier, ItemKey, LevelRandomHost, PreRemoveSideEffectsEvent, ModelRef, RenderLevelStage, RenderLevelStageEvent, Screen, ScreenDrawEvent, ScreenEvent, Tag, TerrainModelOptions, TerrainShade, WorldDepth, WorldQuad,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Os peixes e as partes dos relógios: modelos que nenhum estado de bloco cita. As portas, gavetas e panos são `PIECES`.
pub const MODELS: &[&str] = &[
    "peixe_bacalhau", "peixe_salmao", "peixe_tropical", "peixe_baiacu", "axolote_lucy", "axolote_lucy_rabo", "axolote_wild", "axolote_wild_rabo", "axolote_gold", "axolote_gold_rabo", "axolote_cyan", "axolote_cyan_rabo",
    "axolote_blue", "axolote_blue_rabo", "relogio_a_hora", "relogio_a_minuto", "relogio_a_centro", "relogio_digito_0", "relogio_digito_1", "relogio_digito_2",
    "relogio_digito_3", "relogio_digito_4", "relogio_digito_5", "relogio_digito_6", "relogio_digito_7", "relogio_digito_8", "relogio_digito_9",
];
static LOADED: Mutex<Vec<(&'static str, ModelRef)>> = Mutex::new(Vec::new());
/// Cada peça, com um modelo por lado.
type Sides = Vec<(&'static str, ModelRef)>;
static LOADED_PIECES: Mutex<Vec<(&'static str, Sides)>> = Mutex::new(Vec::new());
/// O vidro das portas que andam neste quadro, desenhado depois da água: antes dela, ele a esconderia.
struct Pane {
    pos: Pos,
    yaw: f32,
    /// O giro em volta da dobradiça, e onde ela fica.
    turn: f32,
    hinge: f32,
    slide: f32,
    /// A luz do lugar, como o jogo a pinta: vermelho, verde e azul, de 0 a 1.
    light: [f32; 3],
}
static PANES: Mutex<Vec<Pane>> = Mutex::new(Vec::new());

/// Quanto o vidro que anda fica atrás do parado, em pixels.
const BEHIND: f32 = 0.05;

impl Pane {
    /// Um ponto do vidro, em pixels a partir do canto da porta, no mundo. A folha gira na dobradiça ou corre, e tudo gira com
    /// o lado da porta. `z` é a face: 1 atrás, 2 na frente, as mesmas da porta parada.
    fn at(&self, x: f32, y: f32, z: f32) -> [f64; 3] {
        let spin = |[x, z]: [f32; 2], [px, pz]: [f32; 2], degrees: f32| {
            let (s, c) = degrees.to_radians().sin_cos();
            let (x, z) = (x - px, z - pz);
            [px + x * c + z * s, pz - x * s + z * c]
        };
        let p = spin([x * PX, z * PX], [self.hinge, 1.5 * PX], self.turn);
        let [x, z] = spin([p[0] + self.slide, p[1]], [0.5; 2], self.yaw);
        [f64::from(self.pos[0]) + f64::from(x), f64::from(self.pos[1]) + f64::from(y * PX), f64::from(self.pos[2]) + f64::from(z)]
    }
    /// O vidro e o brilho dele, com o mesmo desenho e a mesma cor da porta parada, visto do lado em que a câmera está.
    fn quads(&self, camera: [f64; 3]) -> Vec<WorldQuad> {
        let [a, b] = [self.at(0.0, 0.0, 1.5), self.at(16.0, 0.0, 1.5)];
        // Para que lado da folha a câmera olha: atrás, o desenho é espelhado.
        let front = (b[0] - a[0]) * (camera[2] - a[2]) - (b[2] - a[2]) * (camera[0] - a[0]) > 0.0;
        // Um fio atrás do vidro parado: quando o terreno já o desenhou, ele cobre este; enquanto não, é este que se vê. Sem isso,
        // a porta ficaria uns quadros sem vidro ao parar, ou com dois.
        let z = if front { 2.0 - BEHIND } else { 1.0 + BEHIND };
        let side = shade("frente", self.yaw + self.turn);
        let rgb = [0xCF, 0xEA, 0xF2].iter().zip(self.light).fold(0, |all, (c, l)| all << 8 | (*c as f32 * l * side).round().min(255.0) as u32);
        let quad = |x0: f32, x1: f32, y0: f32, y1: f32, alpha: u32| {
            WorldQuad::new([self.at(x0, y1, z), self.at(x0, y0, z), self.at(x1, y0, z), self.at(x1, y1, z)], alpha << 24 | rgb, WorldDepth::Tested)
        };
        let mut all = vec![quad(1.0, 15.0, 1.0, 31.0, 30)];
        for row in 0..30 {
            for x in (0..14).filter(|x| matches!((x + row) % 22, 6 | 7 | 10)) {
                let x0 = if front { 1 + x } else { 14 - x } as f32;
                all.push(quad(x0, x0 + 1.0, (30 - row) as f32, (31 - row) as f32, 79));
            }
        }
        all
    }
}
/// O vidro das portas em movimento. Sem porta andando, não faz nada.
pub fn panes(event: &mut RenderLevelStageEvent<'_>) {
    if event.stage != RenderLevelStage::AfterTranslucentBlocks {
        return;
    }
    let all = std::mem::take(&mut *lock(&PANES));
    for pane in all {
        let _ = event.draw.quads(&pane.quads(event.view.camera));
    }
}
/// O que muda a luz do mundo: a hora, a dimensão, o tempo e a opção de brilho do jogador.
#[derive(Clone, Copy)]
pub struct Sky {
    pub factor: f32,
    pub ambient: [f32; 3],
    pub sky: [f32; 3],
    pub block: [f32; 3],
    pub gamma: f32,
}
fn sky(host: &dyn ClientHost, p: Pos) -> Sky {
    let level = host.client_session().client_level();
    let at = p.map(|v| f64::from(v) + 0.5);
    let rgb = |_name: &str, other: [f32; 3]| other;
    Sky {
        factor: level.and_then(|l| l.environment_float(host, "visual/sky_light_factor", at)).unwrap_or(1.0),
        ambient: rgb("visual/ambient_light_color", [0.04; 3]),
        sky: rgb("visual/sky_light_color", [1.0; 3]),
        block: rgb("visual/block_light_tint", [1.0, 0.85, 0.66]),
        gamma: host.graphics_options().brightness,
    }
}
/// A mesma conta com que o jogo pinta os blocos parados, para a luz `packed` de um lugar.
pub fn lightmap(packed: u32, s: &Sky) -> [f32; 3] {
    let level = |shift: u32| ((packed >> shift & 0xff) as f32 / 240.0).min(1.0);
    let curve = |l: f32| l / (4.0 - 3.0 * l);
    let (sky, block) = (level(0), level(8));
    let near = 0.9 * (2.0 * block - 1.0).powi(2);
    let c: [f32; 3] = std::array::from_fn(|i| {
        let torch = (s.block[i] + (1.0 - s.block[i]) * near) * curve(block) * 1.4;
        (s.ambient[i] + s.sky[i] * curve(sky) * s.factor + torch).clamp(0.0, 1.0)
    });
    let max = c[0].max(c[1]).max(c[2]).max(1e-6);
    let bright = (1.0 - (1.0 - max).powi(4)) / max;
    c.map(|v| v + (v * bright - v) * s.gamma)
}

/// O último instante desenhado: o tempo das animações nunca anda para trás.
static CLOCK: Mutex<f64> = Mutex::new(0.0);

/// Tudo que o jogo tem de carregar para este arquivo.
pub fn all_models() -> impl Iterator<Item = String> {
    let pieces = PIECES.iter().flat_map(|(n, sides)| sides.iter().map(move |s| format!("{NS}block/{n}_{s}")));
    MODELS.iter().map(|m| format!("{NS}block/{m}")).chain(pieces)
}
/// Os estados já lidos: a cada quadro só se consulta aqui.
static STATES: Mutex<Option<HashMap<BlockState, Arc<St>>>> = Mutex::new(None);

struct Motion {
    open: bool,
    since: f64,
}
/// O lugar de cada bloco de cortina na fila dele, contado uma vez por movimento.
static ROWS: Mutex<Option<HashMap<Pos, (i32, i32)>>> = Mutex::new(None);
static MOVING: Mutex<Option<HashMap<Pos, Motion>>> = Mutex::new(None);
/// O espaço que os peixes de cada bloco têm para nadar, medido de novo a cada segundo.
static BASINS: Mutex<Option<HashMap<Pos, (f64, Room)>>> = Mutex::new(None);

pub fn load(host: &mut dyn ClientHost) {
    let assets = host.render_assets();
    let find = |name: &str| {
        let id = Identifier::parse(&format!("{NS}block/{name}")).ok()?;
        assets.model(&id).map_err(|e| eprintln!("[modern_house] sem o modelo {name}: {e:?}")).ok()
    };
    let models = MODELS.iter().filter_map(|m| Some((*m, find(m)?))).collect();
    let pieces = PIECES.iter().map(|(n, sides)| (*n, sides.iter().filter_map(|s| Some((*s, find(&format!("{n}_{s}"))?))).collect())).collect();
    *lock(&LOADED) = models;
    *lock(&LOADED_PIECES) = pieces;
    *lock(&CLOCK) = 0.0;
    *lock(&STATES) = None;
    *lock(&MOVING) = None;
    *lock(&ROWS) = None;
    *lock(&BASINS) = None;
}

fn model(draw: &mut dyn BlockEntityDrawContext, name: &str, tint: u32) {
    let found = lock(&LOADED).iter().find(|(n, _)| *n == name).map(|(_, r)| r.clone());
    if let Some(m) = found {
        let _ = draw.terrain_model(m, TerrainModelOptions::default().with_tint(tint));
    }
}

/// A sombra que o jogo dá a cada lado de um bloco parado, para uma peça girada em volta do eixo de pé. O jogo ilumina o que
/// se mexe com outra conta, e a peça mudaria de tom ao começar e ao parar.
pub fn shade(side: &str, degrees: f32) -> f32 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    match side {
        "frente" => 0.8 * cos * cos + 0.6 * sin * sin,
        "lado" => 0.8 * sin * sin + 0.6 * cos * cos,
        "baixo" => 0.5,
        _ => 1.0,
    }
}
/// Uma peça que se mexe, girada `degrees` ao todo desde o norte-sul do mundo.
fn piece(draw: &mut dyn BlockEntityDrawContext, name: &str, tint: u32, degrees: f32) {
    let sides = lock(&LOADED_PIECES).iter().find(|(n, _)| *n == name).map(|(_, s)| s.clone()).unwrap_or_default();
    for (side, m) in sides {
        let g = (shade(side, degrees) * 255.0).round() as u32;
        let _ = g;
        let _ = draw.terrain_model(m, TerrainModelOptions::default().with_tint(tint));
    }
}

/// De 0 (fechado) a 1 (aberto), saindo devagar e chegando devagar. `None` quando já parou e o terreno já o mostra.
pub fn progress(open: bool, passed: f64, length: u64) -> f32 {
    let t = (passed / length as f64).clamp(0.0, 1.0) as f32;
    let k = t * t * (3.0 - 2.0 * t);
    if open { k } else { 1.0 - k }
}
/// Depois de parar, a peça ainda é desenhada por estes ticks, até o terreno mostrar o bloco novo.
const LINGER: f64 = 4.0;

/// Quanto a porta deste bloco está aberta agora, ou `None` se não há nada para desenhar.
fn motion(p: Pos, open: bool, busy: bool, now: f64, length: u64) -> Option<f32> {
    let mut all = lock(&MOVING);
    let all = all.get_or_insert_with(HashMap::new);
    let known = all.get(&p).map(|m| (m.open, m.since));
    let since = match known {
        Some((o, s)) if o == open => s,
        // Virou no meio do caminho: continua de onde estava.
        Some((_, s)) => now - length as f64 * f64::from(1.0 - ((now - s) / length as f64).clamp(0.0, 1.0) as f32),
        // Chegou já aberta, ou fechada: sem movimento.
        None if !busy => return None,
        None => now
    };
    all.insert(p, Motion { open, since });
    let passed = now - since;
    if !busy && passed > length as f64 + LINGER {
        all.remove(&p);
        return None;
    }
    Some(progress(open, passed, length))
}
const UP: [f32; 3] = [0.0, 1.0, 0.0];
const PX: f32 = 1.0 / 16.0;

fn yaw_of(facing: &str) -> f32 {
    match facing {
        "west" => -90.0,
        "north" => 180.0,
        "east" => 90.0,
        _ => 0.0,
    }
}

/// O armário, a geladeira, o rack, a porta de vidro e o aquário: a memória deles e o que eles desenham.
#[derive(Clone, Copy)]
pub struct Tile {
    /// Bacalhau, salmão, peixe tropical e baiacu, na ordem dos modelos.
    pub fish: [ItemKey; 4],
}

#[mod_api::horizon_part]
impl BlockPart for Tile {}

#[mod_api::horizon_part]
impl BlockEntityPart for Tile {
    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        tela::screen(event.block)
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        tela::draw(event);
    }

    /// Quebrou o aquário: o axolote sai vivo. Aqui o mundo não pode mudar, então fica para o próximo tick.
    fn pre_remove_side_effects(&self, _: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let text = |k: &str| match event.entity.nbt.get(&k.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        let bucket = text("axolotl");
        if !bucket.is_empty() {
            crate::mundo::free_axolotl(text("axolotl_home"), [event.pos.x, event.pos.y, event.pos.z], bucket);
        }
    }

    /// Para os clientes vai só a lista de peixes; o que há nos armários fica no servidor.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        if event.entity.id() != format!("{NS}aquarium") {
            return None;
        }
        let number = |s: &mod_api::ItemStack| self.fish.iter().position(|f| *f == s.item()).map(|n| n as i32);
        let mut tag = Compound::new();
        tag.insert("fish".into(), Tag::IntArray(event.entity.items.iter().flatten().filter_map(number).collect()));
        // Também quando não há nenhum: o cliente junta isto ao que já tinha, e sem o aviso o axolote tirado continuaria lá.
        let look = match event.entity.nbt.get(&"axolotl_look".into()) {
            Some(Tag::Int(look)) => *look,
            _ => -1,
        };
        tag.insert("axolotl_look".into(), Tag::Int(look));
        Some(tag)
    }

    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut BlockEntityViewDistanceEvent<'_>) {
        event.distance = if event.block.ends_with("aquarium") || event.block.ends_with("clock") { 24.0 } else { 48.0 };
    }

    fn block_entity_render_bounding_box(&self, _: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        // O peixe pode estar longe do bloco em que foi posto.
        *event.bounds = if event.block.ends_with("aquarium") { [-7.0, -7.0, -7.0, 8.0, 8.0, 8.0] } else { [-1.0, 0.0, -1.0, 2.0, 2.0, 2.0] };
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(st) = read(host, event.state) else { return };
        let draw = &mut *event.draw;
        let now = {
            let (t, mut last) = (draw.animation_time(), lock(&CLOCK));
            if t > *last || *last - t > 5.0 {
                *last = t;
            }
            *last
        };
        let yaw = yaw_of(st.facing());
        let tint = st.color().and_then(|c| COLORS.iter().find(|(n, _)| *n == c)).map_or(0xFF_FFFF, |(_, rgb)| *rgb);
        match st.kind() {
            Some(Kind::Aquarium) => {
                let fish = match event.entity.nbt.get(&"fish".into()) {
                    Some(Tag::IntArray(v)) => v.clone(),
                    _ => Vec::new(),
                };
                let axolotl = match event.entity.nbt.get(&"axolotl_look".into()) {
                    Some(Tag::Int(look @ 0..)) => Some(*look as usize),
                    _ => None,
                };
                if fish.is_empty() && axolotl.is_none() {
                    return draw.keep();
                }
                let room = room(host, event.pos, &st, now);
                draw.rotate_about(UP, yaw_of(st.facing()), [0.5; 3]);
                for (i, n) in fish.iter().enumerate() {
                    swim(draw, event.pos, room, i, *n, now);
                }
                if let Some(look) = axolotl {
                    crawl(draw, event.pos, room, look, now);
                }
            }
            Some(kind @ (Kind::Clock | Kind::DigitalClock)) => {
                let Some(time) = host.client_session().client_level().and_then(|l| l.day_time(host)) else { return };
                draw.rotate_about(UP, yaw_of(st.facing()), [0.5; 3]);
                let (h, m) = clock(time);
                if kind == Kind::Clock {
                    hands(draw, h, m);
                } else {
                    digits(draw, h, m);
                }
            }
            Some(Kind::Curtain) => {
                let Some(k) = motion(event.pos, st.on("open"), st.on("moving"), now, DRAPE) else {
                    lock(&ROWS).get_or_insert_with(HashMap::new).remove(&event.pos);
                    return draw.keep();
                };
                let known = lock(&ROWS).get_or_insert_with(HashMap::new).get(&event.pos).copied();
                let (i, wide) = known.unwrap_or_else(|| {
                    let row = row(host, event.pos, &st);
                    lock(&ROWS).get_or_insert_with(HashMap::new).insert(event.pos, row);
                    row
                });
                draw.rotate_about(UP, yaw_of(st.facing()), [0.5; 3]);
                let [a, b] = match st.get("height") {
                    "top" => ["cortina_pano_topo_0", "cortina_pano_topo_1"],
                    "middle" => ["cortina_pano_meio_0", "cortina_pano_meio_1"],
                    "bottom" => ["cortina_pano_baixo_0", "cortina_pano_baixo_1"],
                    _ => ["cortina_pano_unico_0", "cortina_pano_unico_1"],
                };
                for (half, name) in [(0, a), (1, b)] {
                    let (x, s) = drape(2 * i + half, wide, k);
                    draw.push();
                    draw.translate([x - i as f32, 0.0, 0.0]);
                    draw.scale([s, 1.0, 1.0]);
                    draw.translate([-0.5 * half as f32, 0.0, 0.0]);
                    piece(draw, name, tint, yaw);
                    draw.pop();
                }
            }
            Some(Kind::GlassDoor) => {
                // A metade de baixo desenha a porta inteira.
                let k = if st.is("half", "lower") { motion(event.pos, st.on("open"), st.on("moving"), now, SWING) } else { None };
                let Some(k) = k else { return draw.keep() };
                draw.rotate_about(UP, yaw_of(st.facing()), [0.5; 3]);
                let (name, hinge, way) = if st.is("hinge", "right") { ("porta_de_vidro_esquerda_folha", 1.5 * PX, -1.0) } else { ("porta_de_vidro_direita_folha", 1.0 - 1.5 * PX, 1.0) };
                let turn = if st.on("sliding") { 0.0 } else { way * 90.0 * k };
                if st.on("sliding") {
                    draw.translate([way * 13.0 * PX * k, 0.0, 0.0]);
                } else {
                    draw.rotate_about(UP, turn, [hinge, 0.0, 1.5 * PX]);
                }
                let slide = if st.on("sliding") { way * 13.0 * PX * k } else { 0.0 };
                lock(&PANES).push(Pane { pos: event.pos, yaw, turn, hinge, slide, light: lightmap(draw.light(), &sky(host, event.pos)) });
                piece(draw, name, tint, yaw + turn);
            }
            Some(kind @ (Kind::Cabinet | Kind::WallCabinet | Kind::Fridge | Kind::Stand)) => {
                let door = st.get("door");
                let Some(k) = motion(event.pos, door == "open", door != "closed", now, SWING) else { return draw.keep() };
                draw.rotate_about(UP, yaw_of(st.facing()), [0.5; 3]);
                let hinged = |draw: &mut dyn BlockEntityDrawContext, name: &str, x: f32, z: f32, way: f32| {
                    draw.push();
                    draw.rotate_about(UP, way * 95.0 * k, [x, 0.0, z]);
                    piece(draw, name, tint, yaw + way * 95.0 * k);
                    draw.pop();
                };
                match kind {
                    Kind::Cabinet => {
                        hinged(draw, "armario_porta_esquerda", 0.0, 15.0 * PX, -1.0);
                        hinged(draw, "armario_porta_direita", 1.0, 15.0 * PX, 1.0);
                    }
                    Kind::WallCabinet => {
                        hinged(draw, "armario_parede_porta_esquerda", 0.0, 9.0 * PX, -1.0);
                        hinged(draw, "armario_parede_porta_direita", 1.0, 9.0 * PX, 1.0);
                    }
                    Kind::Fridge => hinged(draw, "geladeira_porta", PX, 1.0, -1.0),
                    _ => {
                        let name = match st.get("shape") {
                            "left" => "rack_esquerda_gaveta",
                            "right" => "rack_direita_gaveta",
                            "middle" => return,
                            _ => "rack_so_gaveta",
                        };
                        draw.translate([0.0, 0.0, 9.0 * PX * k]);
                        piece(draw, name, tint, yaw);
                    }
                }
            }
            _ => draw.keep(),
        }
    }
}

/// O estado de um bloco, lido uma vez só.
pub fn read(host: &dyn ClientHost, state: BlockState) -> Option<Arc<St>> {
    let mut all = lock(&STATES);
    let all = all.get_or_insert_with(HashMap::new);
    if let Some(s) = all.get(&state) {
        return Some(s.clone());
    }
    let st = Arc::new(St::parse(&host.block_state_string(state)?));
    all.insert(state, st.clone());
    Some(st)
}

/// Que bloco da fila este é, da esquerda, e quantos a fila tem.
fn row(host: &dyn ClientHost, p: Pos, st: &St) -> (i32, i32) {
    let level = host.client_session().client_level();
    let same = |q: Pos| {
        let s = level.and_then(|l| l.block_state(host, q)).and_then(|s| read(host, s));
        s.is_some_and(|s| s.id == st.id && s.facing() == st.facing())
    };
    let count = |d: &str| {
        let (mut n, mut q) = (0, at(p, d));
        while n < 64 && same(q) {
            n += 1;
            q = at(q, d);
        }
        n
    };
    let l = count(estado::left(st.facing()));
    (l, l + 1 + count(estado::right(st.facing())))
}

/// Onde fica e quanto se aperta cada metade de bloco do pano: a metade esquerda da cortina vai para a ponta esquerda, e a
/// direita para a direita, até ocuparem o que ocupam na cortina aberta. Em blocos, a partir da ponta esquerda.
pub fn drape(column: i32, wide: i32, k: f32) -> (f32, f32) {
    let w = wide as f32;
    let open = if wide == 1 { 4.0 } else { 6.0 } / (8.0 * w);
    let s = 1.0 + (open - 1.0) * k;
    let x = column as f32 / 2.0;
    if column < wide { (x * s, s) } else { (w - (w - x) * s, s) }
}

/// A hora e o minuto do jogo: o dia começa às seis da manhã e tem 24 mil ticks.
pub fn clock(time: i64) -> (u32, u32) {
    let t = (time + 6000).rem_euclid(24_000);
    ((t / 1000) as u32, (t % 1000 * 60 / 1000) as u32)
}

fn hands(draw: &mut dyn BlockEntityDrawContext, h: u32, m: u32) {
    let hour = (h % 12) as f32 * 30.0 + m as f32 / 2.0;
    for (name, turn, z, pivot, scale) in [
        ("relogio_a_hora", hour, 2.05, [7.5, 8.0, 2.0], [1.0, 1.0, 0.3]),
        ("relogio_a_minuto", m as f32 * 6.0, 2.4, [7.5, 8.0, 2.0], [1.0, 1.0, 0.3]),
        ("relogio_a_centro", 0.0, 2.1, [8.0, 8.0, 2.0], [0.5, 0.5, 0.8]),
    ] {
        draw.push();
        draw.translate([0.5, 0.5, z * PX]);
        draw.rotate_about([0.0, 0.0, 1.0], -turn, [0.0; 3]);
        draw.scale(scale);
        draw.translate(pivot.map(|v: f32| -v * PX));
        model(draw, name, 0xFF_FFFF);
        draw.pop();
    }
}

fn digits(draw: &mut dyn BlockEntityDrawContext, h: u32, m: u32) {
    const NAMES: [&str; 10] = [
        "relogio_digito_0", "relogio_digito_1", "relogio_digito_2", "relogio_digito_3", "relogio_digito_4", "relogio_digito_5", "relogio_digito_6", "relogio_digito_7",
        "relogio_digito_8", "relogio_digito_9",
    ];
    for (n, x, y) in [(h / 10, 4.0, 9.0), (h % 10, 9.0, 9.0), (m / 10, 4.0, 2.0), (m % 10, 9.0, 2.0)] {
        draw.push();
        // A face da frente do algarismo fica um fio à frente do painel: no mesmo plano, os dois piscariam.
        draw.translate([x * PX, y * PX, 1.1 * PX]);
        model(draw, NAMES[n as usize], 0xFF_FFFF);
        draw.pop();
    }
}

/// Onde o peixe está: o lugar no aquário e se vai para a direita. Cada um tem o ritmo e a altura dele.
pub fn swim_at(p: Pos, i: usize, t: f64, x0: f64, x1: f64) -> ([f32; 3], bool) {
    let seed = (p[0].wrapping_mul(73_856_093) ^ p[1].wrapping_mul(19_349_663) ^ p[2].wrapping_mul(83_492_791)) as u32;
    let phase = f64::from(seed.wrapping_add((i as u32).wrapping_mul(2_654_435_769)) % 1000) / 1000.0;
    let lap = 150.0 + 40.0 * i as f64;
    let turn = (t / lap + phase) * std::f64::consts::TAU;
    let x = x0 + (x1 - x0) * (0.5 - 0.5 * turn.cos());
    let y = 0.36 + 0.14 * i as f64 + 0.03 * (t / 17.0 + phase * 9.0).sin();
    let z = 0.40 + 0.12 * i as f64 % 0.36 + 0.05 * (turn * 0.5).sin();
    ([x as f32, y as f32, z as f32], turn.sin() > 0.0)
}

/// Um número de 0 a 1 que é sempre o mesmo para o mesmo bicho do mesmo bloco.
fn phase_of(seed: u32) -> f64 {
    f64::from(seed % 1000) / 1000.0
}
/// O mesmo num aquário de vários blocos: cada peixe atravessa o tanque inteiro, subindo e descendo devagar, na frente dos enfeites.
/// Devolve o lugar e para onde ele olha, em graus a partir da esquerda.
pub fn roam(p: Pos, i: usize, t: f64, room: Room) -> ([f32; 3], f32) {
    let Room { left: l, right: r, down, up, back, front } = room;
    let flat = |(p, right): ([f32; 3], bool)| (p, if right { 180.0 } else { 0.0 });
    if room == Room::default() {
        return flat(swim_at(p, i, t, 0.27, 0.73));
    }
    let seed = (p[0].wrapping_mul(73_856_093) ^ p[1].wrapping_mul(19_349_663) ^ p[2].wrapping_mul(83_492_791)) as u32;
    let phase = phase_of(seed.wrapping_add((i as u32).wrapping_mul(2_654_435_769)));
    // Aberto em cima, ninguém põe o lombo para fora da água.
    let (y0, y1) = (0.42 - f64::from(down), if back + front > 0 { 0.62 } else { 0.66 } + f64::from(up));
    let height = |turn: f64| y0 + (y1 - y0) * (0.5 - 0.5 * (turn * 0.382 + phase * 17.0 + 2.1 * i as f64).cos()) + 0.02 * (t / 17.0 + phase * 9.0).sin();
    if back + front > 0 {
        let (x, z, look, turn) = stroll(phase, i, t, 190.0 + 45.0 * i as f64, 0.36, room);
        return ([x, height(turn) as f32, z], look);
    }
    let (x0, x1) = (0.27 - f64::from(l), 0.73 + f64::from(r));
    let lap = (150.0 + 40.0 * i as f64) * 1.1 * ((x1 - x0) / 0.46).sqrt();
    let turn = (t / lap + phase) * std::f64::consts::TAU;
    let x = x0 + (x1 - x0) * (0.5 - 0.5 * turn.cos());
    let z = 0.60 + 0.14 * (phase * 7.0).fract();
    flat(([x as f32, height(turn) as f32, z as f32], turn.sin() > 0.0))
}
/// Num tanque com fundura, o bicho dá voltas largas, ora perto do vidro, ora no meio, metade para cada lado. O nariz segue o caminho.
/// `edge` é a distância do meio dele até a borda do tanque. Devolve x, z, para onde olha e o quanto já andou da volta.
fn stroll(phase: f64, i: usize, t: f64, lap: f64, edge: f64, room: Room) -> (f32, f32, f32, f64) {
    let (w, d) = (f64::from(room.left + room.right + 1), f64::from(room.back + room.front + 1));
    let (a, b) = (w / 2.0 - edge, d / 2.0 - edge);
    let way = if (phase * 1000.0) as usize % 2 == i % 2 { 1.0 } else { -1.0 };
    let speed = std::f64::consts::TAU / (lap * ((a + b) / 0.5).sqrt());
    let turn = t * speed + phase * std::f64::consts::TAU;
    // A volta encolhe e cresce muito mais devagar do que o bicho anda, para ele nunca nadar de lado.
    // Num lado estreito ela não encolhe: a curva ficaria fechada demais.
    let size = |half: f64, turn: f64| if half < 0.3 { half } else { half * (0.71 + 0.29 * turn.sin()) };
    let place = |turn: f64| (size(a, turn * 0.23 + phase * 31.0) * (turn * way).cos(), size(b, turn * 0.17 + phase * 53.0) * (turn * way).sin());
    let ((x, z), (nx, nz)) = (place(turn), place(turn + 0.01));
    let look = (nz - z).atan2(-(nx - x)).to_degrees();
    let (cx, cz) = (f64::from(room.right - room.left + 1) / 2.0, f64::from(room.front - room.back + 1) / 2.0);
    ((cx + x) as f32, (cz + z) as f32, look as f32, turn)
}
fn room(host: &dyn ClientHost, p: Pos, st: &St, now: f64) -> Room {
    let known = lock(&BASINS).get_or_insert_with(HashMap::new).get(&p).copied();
    if let Some((_, room)) = known.filter(|(t, _)| (0.0..20.0).contains(&(now - t))) {
        return room;
    }
    let level = host.client_session().client_level();
    let (side, ahead) = (at([0; 3], estado::right(st.facing())), at([0; 3], st.facing()));
    let kind = estado::tank_of(st);
    let room = estado::basin(&|x, y, z| {
        if x != 0 && kind == Tank::Deep || z != 0 && kind == Tank::Row {
            return false;
        }
        let q = [p[0] + side[0] * x + ahead[0] * z, p[1] + y, p[2] + side[2] * x + ahead[2] * z];
        level.and_then(|l| l.block_state(host, q)).and_then(|s| read(host, s)).is_some_and(|s| estado::same_tank(&s, st))
    });
    lock(&BASINS).get_or_insert_with(HashMap::new).insert(p, (now, room));
    room
}

fn swim(draw: &mut dyn BlockEntityDrawContext, p: Pos, room: Room, i: usize, n: i32, now: f64) {
    /// O meio de cada um, em pixels do modelo (de lado a lado é sempre 8,5), e o tamanho no aquário.
    const FISH: [(&str, f32, f32, f32); 4] = [("peixe_bacalhau", 8.0, 4.5, 0.36), ("peixe_salmao", 9.0, 4.5, 0.35), ("peixe_tropical", 6.5, 5.5, 0.40), ("peixe_baiacu", 6.0, 5.5, 0.42)];
    let Some((name, x, y, size)) = FISH.get(n as usize) else { return };
    let (at, look) = roam(p, i, now, room);
    draw.push();
    draw.translate(at);
    // O desenho olha para a esquerda.
    draw.rotate_about(UP, look + 7.0 * ((now / 4.0 + i as f64).sin() as f32), [0.0; 3]);
    draw.scale([*size; 3]);
    draw.translate([-x * PX, -y * PX, -8.5 * PX]);
    model(draw, name, 0xFF_FFFF);
    draw.pop();
}

/// O axolote passeia perto da areia e, num aquário alto, sobe de vez em quando. Devolve o lugar, para onde olha e o tamanho.
pub fn crawl_at(p: Pos, t: f64, room: Room) -> ([f32; 3], f32, f32) {
    let Room { left: l, right: r, down, up, back, front } = room;
    let alone = room == Room::default();
    let seed = (p[0].wrapping_mul(83_492_791) ^ p[1].wrapping_mul(73_856_093) ^ p[2].wrapping_mul(19_349_663)) as u32;
    let phase = phase_of(seed);
    let high = f64::from(down + up) + 0.12;
    let height = |turn: f64| (0.37 - f64::from(down) + high * (0.5 - 0.5 * (turn * 0.27 + phase * 11.0).cos()).powi(3) + 0.015 * (t / 14.0).sin()) as f32;
    if back + front > 0 {
        let (x, z, look, turn) = stroll(phase, 0, t, 330.0, 0.44, room);
        return ([x, height(turn), z], look, if l + r == 0 { 0.42 } else { 0.5 });
    }
    let edge = if alone { 0.38 } else { 0.42 };
    let (x0, x1) = (edge - f64::from(l), 1.0 - edge + f64::from(r));
    let turn = (t / (260.0 * ((x1 - x0) / 0.24).sqrt()) + phase) * std::f64::consts::TAU;
    let x = x0 + (x1 - x0) * (0.5 - 0.5 * turn.cos());
    ([x as f32, height(turn), if alone { 0.56 } else { 0.62 }], if turn.sin() > 0.0 { 180.0 } else { 0.0 }, if alone { 0.42 } else { 0.5 })
}
fn crawl(draw: &mut dyn BlockEntityDrawContext, p: Pos, room: Room, look: usize, now: f64) {
    /// O meio dele e onde o rabo se prende, em pixels do modelo.
    const MID: [f32; 3] = [10.5, 4.5, 8.5];
    const TAIL: f32 = 13.0;
    let (body, tail) = AXOLOTL_MODELS[look % 5];
    let (at, turned, size) = crawl_at(p, now, room);
    let size = if look >= 5 { size * 0.6 } else { size };
    draw.push();
    draw.translate(at);
    draw.rotate_about(UP, turned + 5.0 * ((now / 7.0).sin() as f32), [0.0; 3]);
    draw.scale([size; 3]);
    draw.translate(MID.map(|v| -v * PX));
    model(draw, body, 0xFF_FFFF);
    draw.rotate_about(UP, 16.0 * ((now / 5.0).sin() as f32), [TAIL * PX, 0.0, MID[2] * PX]);
    model(draw, tail, 0xFF_FFFF);
    draw.pop();
}
/// O corpo e o rabo de cada cor, na ordem do jogo.
const AXOLOTL_MODELS: [(&str, &str); 5] = [("axolote_lucy", "axolote_lucy_rabo"), ("axolote_wild", "axolote_wild_rabo"), ("axolote_gold", "axolote_gold_rabo"), ("axolote_cyan", "axolote_cyan_rabo"), ("axolote_blue", "axolote_blue_rabo")];

#[cfg(test)]
#[test]
fn o_vidro_acompanha_a_folha_da_porta() {
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-5);
    let pane = |yaw, turn, slide| Pane { pos: [10, 64, 10], yaw, turn, hinge: 1.5 * PX, slide, light: [1.0; 3] };
    let px = f64::from(PX);
    // Parada, virada para o sul: na beirada norte do bloco.
    assert!(near(pane(0.0, 0.0, 0.0).at(16.0, 32.0, 1.5), [11.0, 66.0, 10.0 + 1.5 * px]));
    // Aberta: a largura vira fundura, na beirada oeste.
    assert!(near(pane(0.0, -90.0, 0.0).at(16.0, 0.0, 1.5), [10.0 + 1.5 * px, 64.0, 11.0]));
    // Corrida, treze pixels para o lado.
    assert!(near(pane(0.0, 0.0, -13.0 * PX).at(0.0, 0.0, 1.5), [10.0 - 13.0 * px, 64.0, 10.0 + 1.5 * px]));
    // Virada para o norte, tudo troca de lado.
    assert!(near(pane(180.0, 0.0, 0.0).at(0.0, 0.0, 1.5), [11.0, 64.0, 11.0 - 1.5 * px]));
    // O desenho do brilho tem os mesmos pixels da porta parada.
    let lit = (0..30).flat_map(|y| (0..14).map(move |x| (x + y) % 22)).filter(|v| matches!(v, 6 | 7 | 10)).count();
    assert_eq!(pane(0.0, 0.0, 0.0).quads([10.0, 65.0, 20.0]).len(), lit + 1);
    // De qualquer lado, fica atrás do vidro parado, que tem as faces em 1 e 2 pixels.
    let z = |camera: f64| (pane(0.0, 0.0, 0.0).quads([10.5, 65.0, camera])[0].corners[0][2] - 10.0) / px;
    assert!((1.9..2.0).contains(&z(20.0)) && z(0.0) > 1.0 && z(0.0) < 1.1, "{} {}", z(20.0), z(0.0));
}

#[cfg(test)]
#[test]
fn a_luz_do_vidro_e_a_do_jogo() {
    let s = |factor, gamma| Sky { factor, ambient: [0.04; 3], sky: [1.0; 3], block: [1.0, 0.85, 0.66], gamma };
    // Dia aberto: claro inteiro, com qualquer brilho.
    for gamma in [0.0, 0.5, 1.0] {
        assert!(lightmap(0xF0, &s(1.0, gamma)).iter().all(|v| (v - 1.0).abs() < 1e-4));
    }
    // De noite, a opção de brilho clareia: era o que faltava antes.
    let (dim, bright) = (lightmap(0xF0, &s(0.24, 0.0))[0], lightmap(0xF0, &s(0.24, 1.0))[0]);
    assert!((dim - 0.28).abs() < 1e-3 && (bright - 0.7313).abs() < 1e-3, "{dim} {bright}");
    // Colado numa tocha, claro mesmo sem céu; no escuro total, só a luz do ambiente.
    assert!(lightmap(0xF0_00 , &s(0.0, 0.0))[0] > 0.99 && (lightmap(0, &s(1.0, 0.0))[0] - 0.04).abs() < 1e-4);
}
