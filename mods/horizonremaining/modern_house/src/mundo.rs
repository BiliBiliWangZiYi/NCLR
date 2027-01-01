//! O que leva tempo no servidor. Cada lista vazia custa só a pergunta de se está vazia.
use crate::estado::{self, Kind, NS, Pos, St, at, back, door_pair, joined};
use crate::regras::{host_look, refit, show, show_whole, sound};
use crate::lock;
use mod_api::{Compound, LevelRef, ParticleKey, ParticleOptions, PlayerRef, ServerHost, SoundSource, Tag, Text};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// Quanto dura o movimento de uma porta, em ticks.
pub const SWING: u64 = 8;
/// E uma cortina.
pub const DRAPE: u64 = 14;
pub const SEAT: &str = "modern_house_seat";
/// A distância maior entre um interruptor e uma lâmpada dele.
const REACH: i32 = 48;
/// Depois disso sem terminar, a escolha das lâmpadas se encerra sozinha.
const PATIENCE: u64 = 20 * 120;

enum What {
    Open(u128),
    /// `open`, `closing` ou `closed`.
    Door(&'static str),
    /// Portas de vidro e cortinas que acabam de andar.
    Still(Vec<Pos>),
    /// O café ficou pronto.
    Coffee,
    /// O botão da campainha volta.
    Bell,
}
struct Later {
    dim: String,
    pos: Pos,
    due: u64,
    what: What,
}
struct Seat {
    dim: String,
    pos: Pos,
    stand: u32,
    since: u64,
}
/// Um jogador escolhendo as lâmpadas de um interruptor.
struct Linking {
    dim: String,
    switch: Pos,
    lamps: Vec<Pos>,
    since: u64,
}

#[derive(Default)]
struct World {
    /// Axolotes de aquários que acabaram de quebrar, até o próximo tick.
    freed: Vec<(String, Pos, String)>,
    /// Conta os ticks do mundo principal; os outros mundos andam junto.
    now: u64,
    later: Vec<Later>,
    /// Quem está com cada armário aberto.
    viewers: HashMap<(String, Pos), HashSet<u128>>,
    seats: Vec<Seat>,
    linking: HashMap<u128, Linking>,
    /// Os chuveiros ligados, pela metade de baixo: só estes têm barulho e vapor.
    showers: Vec<(String, Pos)>,
    /// Quem apertou a tecla do vaso.
    farts: Vec<(u128, u64)>,
    last_fart: HashMap<u128, u64>,
    /// A última vez que cada um ligou ou desligou a TV pelo controle.
    last_power: HashMap<u128, u64>,
}
static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn world<T>(f: impl FnOnce(&mut World) -> T) -> T {
    f(lock(&WORLD).get_or_insert_with(World::default))
}
/// Os números de um mundo não valem no próximo.
pub fn reset() {
    *lock(&WORLD) = None;
}

pub fn tell(host: &mut dyn ServerHost, player: u128, key: &str, n: Option<usize>) {
    let key = format!("message.{}.{key}", NS.trim_end_matches(':'));
    let line = Text::translate(&key, n.map(|n| Text::literal(n.to_string())).into_iter().collect::<Vec<_>>());
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, line);
    }
}

/// Pedaços do mundo que voltaram do arquivo: onde, quando olhar e quantas vezes já se esperou pelos vizinhos.
struct Old {
    dim: String,
    chunk: [i32; 2],
    due: u64,
    tries: u8,
}
/// À parte do resto: os pedaços em volta de onde se nasce chegam antes de o servidor dizer que começou.
static OLD: Mutex<Vec<Old>> = Mutex::new(Vec::new());
pub fn came_back(dim: &str, chunk: [i32; 2]) {
    let now = world(|w| w.now);
    lock(&OLD).push(Old { dim: dim.into(), chunk, due: now + 20, tries: 0 });
}
pub fn forget_old() {
    lock(&OLD).clear();
}
/// Acerta uma vez, quando o mundo abre, o abajur e o aquário postos antes de eles saberem encostar no rack e emendar para a frente.
/// Os outros já nasceram sabendo. Num pedaço sem nenhum deles, custa só a pergunta.
fn mend(host: &mut dyn ServerHost, level: LevelRef) {
    let now = world(|w| w.now);
    let mut todo = Vec::new();
    lock(&OLD).retain(|o| {
        let go = todo.len() < 4 && o.due <= now && host.level(&o.dim) == Some(level);
        if go {
            todo.push((o.dim.clone(), o.chunk, o.tries));
        }
        !go
    });
    let ours = |id: &str| matches!(estado::kind(id), Some((Kind::TableLamp | Kind::Aquarium, _)));
    for (dim, [x, z], tries) in todo {
        let Some(chunk) = level.chunk_ref(&*host, [x, z]).filter(|c| c.loaded(&*host)) else { continue };
        let keys = crate::tabela::BLOCKS.iter().map(|b| format!("{NS}{b}")).filter(|b| ours(b)).filter_map(|b| host.block_key(&b));
        let has: HashSet<i32> = keys.filter_map(|k| chunk.sections_with_block(&*host, k)).flatten().collect();
        if has.is_empty() {
            continue;
        }
        // Sem os vizinhos, um aquário na divisa pareceria acabar ali.
        let whole = (-1..=1).all(|a| (-1..=1).all(|b| level.chunk_ref(&*host, [x + a, z + b]).is_some_and(|c| c.loaded(&*host))));
        if !whole {
            if tries < 30 {
                lock(&OLD).push(Old { dim, chunk: [x, z], due: now + 40, tries: tries + 1 });
            }
            continue;
        }
        let mut found = Vec::new();
        for s in chunk.sections(&*host).unwrap_or_default().iter().filter(|s| has.contains(&s.y)) {
            let wanted: Vec<bool> = s.block_palette.iter().map(|b| ours(b.split('[').next().unwrap_or(b))).collect();
            for (i, _) in s.blocks.iter().enumerate().filter(|(_, b)| wanted.get(usize::from(**b)) == Some(&true)) {
                let i = i as i32;
                found.push([x * 16 + (i & 15), s.y * 16 + (i >> 8), z * 16 + (i >> 4 & 15)]);
            }
        }
        refit(host, level, found);
    }
}

fn later(dim: &str, pos: Pos, wait: u64, what: What) {
    world(|w| w.later.push(Later { dim: dim.into(), pos, due: w.now + wait, what }));
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let main = host.level("minecraft:overworld") == Some(level);
    let idle = world(|w| {
        w.now += u64::from(main);
        if w.seats.is_empty() {
            w.farts.clear();
        }
        w.later.is_empty() && w.seats.is_empty() && w.linking.is_empty() && w.showers.is_empty() && w.freed.is_empty()
    });
    if !lock(&OLD).is_empty() {
        mend(host, level);
    }
    if idle {
        return;
    }
    let here = |host: &dyn ServerHost, dim: &str| host.level(dim) == Some(level);
    let due: Vec<Later> = world(|w| {
        let now = w.now;
        let (go, wait) = std::mem::take(&mut w.later).into_iter().partition(|l| l.due <= now && here(&*host, &l.dim));
        w.later = wait;
        go
    });
    for l in due {
        run(host, level, l);
    }
    farts(host, level);
    seats(host, level);
    showers(host, level);
    if main {
        release(host);
        tend_linking(host);
    }
}

/// As portas e cortinas que ainda têm um fim de movimento marcado.
fn still_moving(later: &[Later], dim: &str) -> HashSet<Pos> {
    later.iter().filter(|l| l.dim == dim).filter_map(|l| if let What::Still(all) = &l.what { Some(all) } else { None }).flatten().copied().collect()
}

fn run(host: &mut dyn ServerHost, level: LevelRef, l: Later) {
    match l.what {
        What::Open(uuid) => {
            let (Some(entity), Some(player)) = (host.block_entity(level, l.pos), host.player(uuid)) else { return };
            if player.open_menu(host, entity) != Ok(true) {
                eprintln!("[modern_house] o móvel em {:?} não abriu", l.pos);
            }
        }
        What::Door(to) => {
            let Some(st) = host_look(&*host, level)(l.pos) else { return };
            let now = st.get("door");
            // Fecharam outra vez no meio do caminho: quem acaba é o último fechamento.
            if to == "closed" && world(|w| w.later.iter().any(|n| n.dim == l.dim && n.pos == l.pos && matches!(n.what, What::Door("closed")))) {
                return;
            }
            // Abriram de novo antes de fechar, ou o móvel já não está mais lá.
            if now.is_empty() || now == to || to == "closed" && now != "closing" || to == "closing" && now != "open" {
                return;
            }
            show_whole(host, level, l.pos, "door", to);
            let (open, close, pitch) = match st.kind() {
                Some(Kind::Fridge) => ("block.iron_trapdoor.open", "block.iron_trapdoor.close", 0.7),
                Some(Kind::Stand) => ("block.barrel.open", "block.barrel.close", 1.3),
                _ => ("block.barrel.open", "block.barrel.close", 1.0),
            };
            match to {
                "open" => sound(host, level, l.pos, open, 0.5, pitch),
                "closing" => {
                    later(&l.dim, l.pos, SWING, What::Door("closed"));
                    sound(host, level, l.pos, close, 0.5, pitch);
                }
                _ => {}
            }
        }
        What::Coffee => {
            let st = host_look(&*host, level)(l.pos).filter(|s| s.kind() == Some(Kind::CoffeeMaker) && s.is("stage", "brewing"));
            if let Some(st) = st {
                show(host, level, l.pos, &st.with("stage", "ready"));
                sound(host, level, l.pos, "block.note_block.bell", 0.5, 1.6);
            }
        }
        What::Bell => {
            let st = host_look(&*host, level)(l.pos).filter(|s| s.kind() == Some(Kind::Doorbell));
            if let Some(st) = st {
                show(host, level, l.pos, &st.flag("pressed", false));
            }
        }
        What::Still(all) => {
            // Quem foi clicado de novo ainda está andando: só o fim do último movimento o para.
            let busy = world(|w| still_moving(&w.later, &l.dim));
            for p in all.into_iter().filter(|p| !busy.contains(p)) {
                let st = host_look(&*host, level)(p);
                if let Some(st) = st.filter(|s| s.on("moving")) {
                    show(host, level, p, &st.flag("moving", false));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- armários

pub fn open_later(dim: &str, pos: Pos, player: u128) {
    later(dim, pos, 0, What::Open(player));
}
pub fn opened(player: u128, dim: &str, pos: Pos) {
    // Vale para qualquer tela do jogo; o que não é nosso não tem porta, e a troca não acontece.
    let first = world(|w| {
        let v = w.viewers.entry((dim.into(), pos)).or_default();
        v.insert(player);
        v.len() == 1
    });
    if first {
        later(dim, pos, 0, What::Door("open"));
    }
}
/// Se alguém está com o móvel aberto.
pub fn in_use(dim: &str, pos: Pos) -> bool {
    world(|w| w.viewers.contains_key(&(dim.to_string(), pos)))
}
pub fn closed(player: u128, dim: &str, pos: Pos) {
    let last = world(|w| {
        let key = (dim.to_string(), pos);
        let Some(v) = w.viewers.get_mut(&key) else { return false };
        v.remove(&player);
        let last = v.is_empty();
        if last {
            w.viewers.remove(&key);
        }
        last
    });
    if last {
        later(dim, pos, 1, What::Door("closing"));
    }
}

// ---------------------------------------------------------------- porta de vidro

/// Abre ou fecha a porta e a dupla dela. Enquanto anda, o terreno não a mostra: quem desenha é `visual.rs`.
pub fn door_click(host: &mut dyn ServerHost, level: LevelRef, dim: &str, p: Pos, st: &St) {
    let to = !st.on("open");
    let mut leaves = vec![(p, st.clone())];
    leaves.extend(door_pair(&host_look(&*host, level), p, st));
    let mut moved = Vec::new();
    let v = if st.is("half", "lower") { "up" } else { "down" };
    for (q, leaf) in leaves {
        for (r, s) in [(q, Some(leaf)), (at(q, v), None)] {
            let Some(s) = s.or_else(|| host_look(&*host, level)(r)).filter(|s| s.id == st.id) else { continue };
            show(host, level, r, &s.flag("open", to).flag("moving", true));
            moved.push(r);
        }
    }
    later(dim, p, SWING, What::Still(moved));
    sound(host, level, p, if to { "block.copper_door.open" } else { "block.copper_door.close" }, 0.7, 1.3);
}

/// A cortina inteira, todos os blocos emendados, abre ou fecha junto.
pub fn curtain_click(host: &mut dyn ServerHost, level: LevelRef, dim: &str, p: Pos, open: bool) {
    let all = joined(&host_look(&*host, level), p, 1024);
    let mut moved = Vec::new();
    for (q, s) in all {
        if s.on("open") != open {
            show(host, level, q, &s.flag("open", open).flag("moving", true));
            moved.push(q);
        }
    }
    later(dim, p, DRAPE, What::Still(moved));
    sound(host, level, p, "block.wool.step", 1.0, if open { 1.2 } else { 1.0 });
}

// ---------------------------------------------------------------- assentos

/// Senta o jogador num suporte invisível, que some quando ele levanta.
pub fn sit(host: &mut dyn ServerHost, dim: &str, p: Pos, player: PlayerRef, front: &str, height: f64) -> bool {
    if player.entity().vehicle(&*host).is_some() || world(|w| w.seats.iter().any(|s| s.pos == p && s.dim == dim)) {
        return false;
    }
    let mut nbt = Compound::new();
    for k in ["Invisible", "Marker", "NoGravity", "Invulnerable", "Silent"] {
        nbt.insert(k.into(), Tag::Byte(1));
    }
    // O corpo de quem senta segue o do suporte: os dois olham para a frente do móvel, um pouco longe do encosto.
    let yaw = match front {
        "west" => 90.0,
        "north" => 180.0,
        "east" => -90.0,
        _ => 0.0f32,
    };
    nbt.insert("Rotation".into(), Tag::List(vec![Tag::Float(yaw.to_bits()), Tag::Float(0)]));
    let (f, o) = (at([0; 3], front), at([0; 3], back(front)));
    let ahead = |i: usize| f64::from(f[i] - o[i]) * 0.04;
    // Quem senta encosta no suporte pela altura do assento.
    let spot = [f64::from(p[0]) + 0.5 + ahead(0), f64::from(p[1]) + height, f64::from(p[2]) + 0.5 + ahead(2)];
    player.entity().teleport_to(host, spot, Some([yaw, 0.0]));
    let Some(id) = host.summon(dim, "minecraft:armor_stand", spot, nbt) else { return false };
    let Some(stand) = host.entity(id) else { return false };
    stand.add_tag(host, SEAT);
    if !player.entity().start_riding(host, stand, true) {
        stand.discard(host);
        return false;
    }
    world(|w| w.seats.push(Seat { dim: dim.into(), pos: p, stand: id, since: w.now }));
    true
}

fn seats(host: &mut dyn ServerHost, level: LevelRef) {
    let (mine, others): (Vec<Seat>, Vec<Seat>) = world(|w| std::mem::take(&mut w.seats)).into_iter().partition(|s| host.level(&s.dim) == Some(level));
    let now = world(|w| w.now);
    let mut keep = others;
    for s in mine {
        let Some(stand) = host.entity(s.stand) else { continue };
        // O número de uma entidade pode ser de outra depois: só mexe na que tem a marca.
        if !stand.tags(&*host).is_some_and(|t| t.iter().any(|t| t == SEAT)) {
            continue;
        }
        let ridden = stand.passengers(&*host).is_some_and(|p| !p.is_empty());
        let there = host_look(&*host, level)(s.pos).is_some_and(|b| matches!(b.kind(), Some(Kind::Sofa | Kind::Chair | Kind::Toilet)));
        if there && (ridden || now - s.since < 5) {
            keep.push(s);
        } else {
            if ridden {
                stand.eject_passengers(host);
            }
            stand.discard(host);
        }
    }
    world(|w| w.seats.extend(keep));
}

// ---------------------------------------------------------------- banheiro e café

/// Quanto demora um café, em ticks.
const BREW: u64 = 100;
/// De quanto em quanto o chuveiro ligado repete o barulho e o vapor.
const SPRAY: u64 = 20;

pub struct Puffs {
    pub dust: ParticleKey,
    pub splash: ParticleKey,
    pub cloud: ParticleKey,
}
pub static PUFFS: OnceLock<Puffs> = OnceLock::new();

pub fn brew(host: &mut dyn ServerHost, level: LevelRef, dim: &str, p: Pos, st: &St) {
    show(host, level, p, &st.clone().with("stage", "brewing"));
    later(dim, p, BREW, What::Coffee);
    sound(host, level, p, "block.brewing_stand.brew", 0.8, 1.2);
}
/// Um café que ficou no meio quando o mundo fechou: o clique o recomeça.
pub fn brew_again(dim: &str, p: Pos) {
    if !world(|w| w.later.iter().any(|l| l.pos == p && l.dim == dim && matches!(l.what, What::Coffee))) {
        later(dim, p, BREW, What::Coffee);
    }
}

pub fn shower_click(host: &mut dyn ServerHost, level: LevelRef, dim: &str, p: Pos, on: bool) {
    show_whole(host, level, p, "running", if on { "true" } else { "false" });
    sound(host, level, p, "block.lever.click", 0.4, if on { 0.8 } else { 0.6 });
    if on {
        shower_runs(dim, p);
    }
}
pub fn shower_runs(dim: &str, p: Pos) {
    world(|w| {
        if !w.showers.iter().any(|(d, q)| *q == p && d == dim) {
            w.showers.push((dim.into(), p));
        }
    });
}
fn showers(host: &mut dyn ServerHost, level: LevelRef) {
    let (now, any) = world(|w| (w.now, !w.showers.is_empty()));
    if !any || now % SPRAY != 0 {
        return;
    }
    let all = world(|w| w.showers.clone());
    let mut off = Vec::new();
    for (dim, p) in all {
        if host.level(&dim) != Some(level) {
            continue;
        }
        if !host_look(&*host, level)(p).is_some_and(|s| s.kind() == Some(Kind::Shower) && s.on("running")) {
            off.push((dim, p));
            continue;
        }
        sound(host, level, p, "weather.rain", 0.12, 1.5);
        let Some(puffs) = PUFFS.get() else { continue };
        let mid = |y: f64| [f64::from(p[0]) + 0.5, f64::from(p[1]) + y, f64::from(p[2]) + 0.5];
        level.send_particles(host, &ParticleOptions::simple(puffs.splash), None, mid(0.2), [0.2, 0.0, 0.2], 0.0, 6);
        level.send_particles(host, &ParticleOptions::simple(puffs.cloud), None, mid(1.2), [0.25, 0.4, 0.25], 0.005, 1);
    }
    world(|w| w.showers.retain(|s| !off.contains(s)));
}

/// A tecla do vaso, vinda de um jogador.
pub fn fart(player: u128) {
    world(|w| {
        let soon = w.last_fart.get(&player).is_some_and(|t| w.now < t + 8);
        if !soon && !w.farts.iter().any(|f| f.0 == player) {
            w.farts.push((player, w.now));
        }
    });
}
/// Só vale para quem está sentado num vaso, e toca para todos em volta.
fn farts(host: &mut dyn ServerHost, level: LevelRef) {
    if world(|w| w.farts.is_empty()) {
        return;
    }
    let toilets: Vec<(u32, Pos)> = world(|w| w.seats.iter().map(|s| (s.dim.clone(), s.stand, s.pos)).collect::<Vec<_>>())
        .into_iter()
        .filter(|(d, _, p)| host.level(d) == Some(level) && host_look(&*host, level)(*p).is_some_and(|b| b.kind() == Some(Kind::Toilet)))
        .map(|(_, stand, p)| (stand, p))
        .collect();
    for (stand, p) in toilets {
        let riders = host.entity(stand).and_then(|s| s.passengers(&*host)).unwrap_or_default();
        let who = world(|w| w.farts.clone()).into_iter().map(|f| f.0).find(|u| host.player(*u).is_some_and(|q| riders.contains(&q.entity())));
        let Some(who) = who else { continue };
        let now = world(|w| {
            w.farts.retain(|f| f.0 != who);
            w.last_fart.insert(who, w.now);
            w.now
        });
        let at = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.55, f64::from(p[2]) + 0.5];
        level.play_sound(host, &format!("{NS}toilet.fart"), at, SoundSource::Players, 1.0, 0.85 + (now % 7) as f32 * 0.05);
        if let Some(puffs) = PUFFS.get() {
            level.send_particles(host, &ParticleOptions::dust(puffs.dust, [0.48, 0.55, 0.2], 1.4), None, at, [0.25, 0.12, 0.25], 0.01, 12);
        }
    }
    // Depois de todos os mundos terem a sua vez, quem não está num vaso não faz nada.
    world(|w| {
        let now = w.now;
        w.farts.retain(|f| now < f.1 + 3);
    });
}

// ---------------------------------------------------------------- axolote

pub fn free_axolotl(dim: String, pos: Pos, bucket: String) {
    world(|w| w.freed.push((dim, pos, bucket)));
}
/// O aquário quebrou: o axolote sai dele vivo, com a cor, a vida, a idade e o nome que tinha. Se não der, cai no balde, para não sumir.
fn release(host: &mut dyn ServerHost) {
    for (dim, p, bucket) in world(|w| std::mem::take(&mut w.freed)) {
        let Some(stack) = host.item_from_snbt(&bucket) else { continue };
        let spot = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.1, f64::from(p[2]) + 0.5];
        let nbt = axolotl_nbt(stack.to_nbt(&*host).as_ref(), estado::axolotl_look(&bucket) % 5);
        if host.summon(&dim, "minecraft:axolotl", spot, nbt).is_none() {
            if let Some(level) = host.level(&dim) {
                let _ = level.pop_resource(host, p, stack);
            }
        }
    }
}
fn axolotl_nbt(item: Option<&Compound>, color: i32) -> Compound {
    let part = |k: &str| match item?.get(&"components".into())? {
        Tag::Compound(c) => c.get(&k.into()).cloned(),
        _ => None,
    };
    let mut nbt = match part("minecraft:bucket_entity_data") {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    nbt.insert("Variant".into(), Tag::Int(color));
    // Quem veio de um balde não some sozinho.
    nbt.insert("FromBucket".into(), Tag::Byte(1));
    if let Some(name) = part("minecraft:custom_name") {
        nbt.insert("CustomName".into(), name);
    }
    nbt
}

// ---------------------------------------------------------------- campainha e controle

/// Quanto o botão da campainha fica apertado: o tempo do "ding dong".
const RING: u64 = 24;

/// Toca a campainha. Com o botão ainda apertado, espera; assim, segurar o clique não embola o som.
pub fn ring(host: &mut dyn ServerHost, level: LevelRef, dim: &str, p: Pos) {
    if world(|w| w.later.iter().any(|l| l.pos == p && l.dim == dim && matches!(l.what, What::Bell))) {
        return;
    }
    let Some(st) = host_look(&*host, level)(p) else { return };
    show(host, level, p, &st.flag("pressed", true));
    later(dim, p, RING, What::Bell);
    // Volume 2: ouve-se a 32 blocos, dentro da casa.
    level.play_sound(host, &format!("{NS}doorbell.ring"), p.map(|v| f64::from(v) + 0.5), SoundSource::Blocks, 2.0, 1.0);
}
/// Se este é um aperto novo do botão de ligar: com o clique segurado, o jogo repete o uso a cada 4 ticks e a TV piscaria.
pub fn fresh_press(player: u128) -> bool {
    world(|w| w.last_power.insert(player, w.now).is_none_or(|t| w.now >= t + 6))
}

// ---------------------------------------------------------------- lâmpadas e interruptores

fn is_lamp(st: &St) -> bool {
    matches!(st.kind(), Some(Kind::CeilingLamp | Kind::FloorLamp | Kind::LedStrip | Kind::TableLamp | Kind::Pendant | Kind::Sconce | Kind::Post)) && !st.is("half", "upper")
}
fn lamps_of(host: &dyn ServerHost, level: LevelRef, switch: Pos) -> Vec<Pos> {
    let data = host.block_entity(level, switch).and_then(|e| e.data(host));
    match data.as_ref().and_then(|d| d.get(&"lamps".into())) {
        Some(Tag::IntArray(v)) => v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
        _ => Vec::new(),
    }
}
fn save_lamps(host: &mut dyn ServerHost, level: LevelRef, switch: Pos, lamps: &[Pos]) {
    let mut data = Compound::new();
    data.insert("lamps".into(), Tag::IntArray(lamps.iter().flatten().copied().collect()));
    if let Some(entity) = host.block_entity(level, switch) {
        let _ = entity.merge_data(host, data);
    }
}
fn set_switch(host: &mut dyn ServerHost, level: LevelRef, p: Pos, state: &str) {
    let st = host_look(&*host, level)(p).filter(|s| s.kind() == Some(Kind::Switch));
    if let Some(st) = st {
        show(host, level, p, &st.with("state", state));
    }
}
/// Acende ou apaga a lâmpada inteira: a fita toda, o poste todo, as duas metades da luminária.
fn light(host: &mut dyn ServerHost, level: LevelRef, p: Pos, on: bool) {
    let v = if on { "true" } else { "false" };
    let all = estado::lamp(&host_look(&*host, level), p);
    if all.len() < 2 {
        return show_whole(host, level, p, "lit", v);
    }
    for (q, s) in all {
        if s.on("lit") != on {
            show(host, level, q, &s.with("lit", v));
        }
    }
}
fn lit(host: &dyn ServerHost, level: LevelRef, lamps: &[Pos]) -> bool {
    let look = host_look(host, level);
    lamps.iter().any(|p| look(*p).is_some_and(|s| s.on("lit")))
}

/// Um clique numa lâmpada: escolhe para o interruptor, se o jogador está escolhendo; senão, acende ou apaga só ela.
pub fn lamp_click(host: &mut dyn ServerHost, level: LevelRef, dim: &str, lamp: Pos, player: u128) {
    // Outro pedaço da mesma fita ou do mesmo poste é a mesma lâmpada.
    let same: Vec<Pos> = estado::lamp(&host_look(&*host, level), lamp).into_iter().map(|a| a.0).collect();
    let choice = world(|w| {
        let l = w.linking.get_mut(&player).filter(|l| l.dim == dim)?;
        if (0..3).any(|i| (l.switch[i] - lamp[i]).abs() > REACH) {
            return Some(Err(()));
        }
        let had = l.lamps.iter().position(|p| *p == lamp || same.contains(p));
        match had {
            Some(i) => drop(l.lamps.remove(i)),
            None => l.lamps.push(lamp),
        }
        Some(Ok((had.is_none(), l.lamps.len())))
    });
    match choice {
        Some(Err(())) => tell(host, player, "far", None),
        Some(Ok((on, n))) => {
            show_whole(host, level, lamp, "linking", if on { "true" } else { "false" });
            sound(host, level, lamp, "block.note_block.hat", 0.6, if on { 1.6 } else { 1.0 });
            tell(host, player, "linked", Some(n));
        }
        None => {
            let on = !lit(&*host, level, &[lamp]);
            show_whole(host, level, lamp, "linking", "false");
            light(host, level, lamp, on);
            sound(host, level, lamp, "block.lever.click", 0.3, if on { 0.6 } else { 0.5 });
        }
    }
}

pub fn switch_click(host: &mut dyn ServerHost, level: LevelRef, dim: &str, p: Pos, player: u128, sneaking: bool) {
    let mine = world(|w| w.linking.get(&player).map(|l| l.dim == dim && l.switch == p));
    if mine == Some(true) {
        return finish(host, player);
    }
    if sneaking {
        finish(host, player);
        let mut lamps = lamps_of(&*host, level, p);
        lamps.retain(|q| host_look(&*host, level)(*q).is_none_or(|s| is_lamp(&s)));
        for q in &lamps {
            show_whole(host, level, *q, "linking", "true");
        }
        set_switch(host, level, p, "linking");
        world(|w| w.linking.insert(player, Linking { dim: dim.into(), switch: p, lamps, since: w.now }));
        sound(host, level, p, "block.note_block.hat", 0.6, 1.3);
        return tell(host, player, "linking", None);
    }
    press(host, level, p, player);
}

/// Acende tudo se está tudo apagado; senão, apaga tudo. Os outros interruptores das mesmas lâmpadas acompanham.
fn press(host: &mut dyn ServerHost, level: LevelRef, p: Pos, player: u128) {
    let all = lamps_of(&*host, level, p);
    let on = !lit(&*host, level, &all);
    if all.is_empty() {
        tell(host, player, "none", None);
    }
    let mut left = Vec::new();
    for q in &all {
        let now = host_look(&*host, level)(*q);
        match now {
            Some(s) if is_lamp(&s) => {
                left.push(*q);
                if s.on("lit") != on {
                    light(host, level, *q, on);
                }
            }
            // Quebrada: sai da ligação. Numa área não carregada, fica como está.
            Some(_) => {}
            None => left.push(*q),
        }
    }
    if left.len() != all.len() {
        save_lamps(host, level, p, &left);
    }
    let state = if on && !left.is_empty() { "on" } else { "off" };
    set_switch(host, level, p, state);
    let (min, max) = (p.map(|v| v - REACH), p.map(|v| v + REACH + 1));
    let others = if left.is_empty() { None } else { level.block_entities(&*host, min, max) };
    for other in others.unwrap_or_default() {
        if other.pos != p && other.id == format!("{NS}light_switch") && lamps_of(&*host, level, other.pos).iter().any(|q| left.contains(q)) {
            set_switch(host, level, other.pos, state);
        }
    }
    sound(host, level, p, "block.lever.click", 0.4, if on { 1.4 } else { 1.2 });
}

/// Guarda a escolha e apaga as marcas.
fn finish(host: &mut dyn ServerHost, player: u128) {
    let Some(l) = world(|w| w.linking.remove(&player)) else { return };
    let Some(level) = host.level(&l.dim) else { return };
    for q in &l.lamps {
        show_whole(host, level, *q, "linking", "false");
    }
    save_lamps(host, level, l.switch, &l.lamps);
    let on = lit(&*host, level, &l.lamps);
    set_switch(host, level, l.switch, if on { "on" } else { "off" });
    sound(host, level, l.switch, "block.note_block.pling", 0.5, 1.6);
    tell(host, player, "linked", Some(l.lamps.len()));
}

/// Encerra a escolha de quem saiu, esqueceu ou quebrou o interruptor.
fn tend_linking(host: &mut dyn ServerHost) {
    let now = world(|w| w.now);
    if now % 20 != 0 {
        return;
    }
    let open: Vec<(u128, String, Pos, u64)> = world(|w| w.linking.iter().map(|(u, l)| (*u, l.dim.clone(), l.switch, l.since)).collect());
    for (player, dim, switch, since) in open {
        let stands = host.level(&dim).is_some_and(|l| host_look(&*host, l)(switch).is_some_and(|s| s.kind() == Some(Kind::Switch)));
        if now - since > PATIENCE || !stands || host.player(player).is_none() {
            finish(host, player);
        }
    }
}

#[cfg(test)]
#[test]
fn clicar_rapido_nao_para_a_cortina_antes_da_hora() {
    let still = |dim: &str, due, all: &[Pos]| Later { dim: dim.into(), pos: all[0], due, what: What::Still(all.to_vec()) };
    let (a, b) = ([0, 64, 0], [1, 64, 0]);
    // O primeiro clique acaba com o segundo ainda marcado: `a` segue andando, `b` pode parar.
    let later = [still("overworld", 20, &[a]), still("nether", 20, &[b])];
    let busy = still_moving(&later, "overworld");
    assert!(busy.contains(&a) && !busy.contains(&b));
}
