//! A rede de baús e o vaivém de itens entre ela e o jogador.
use mod_api::{
    Capability, Compound, Direction, Host, ITEMS, ItemPlace, ItemResource, ItemStack, LevelRef, PlayerRef,
    ResourceHandler, ServerHost, Tag, Transaction,
};

use crate::cofre::Vault;
use crate::jogo::{block_id, block_property, keep_slots};
use crate::receitas::Ids;
use crate::TOWER_ID;

/// Até quantos blocos vai o sinal do terminal e de cada torre, para cada lado.
pub const RANGE: i32 = 5;

pub type Handler = Capability<dyn ResourceHandler<ItemResource>>;

pub fn step(p: [i32; 3], d: Direction) -> [i32; 3] {
    let v = match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    };
    [p[0] + v[0], p[1] + v[1], p[2] + v[2]]
}

/// Só o que é feito para guardar item: baú, baú com armadilha, baú de cobre, barril e caixa de shulker (de
/// qualquer mod). Fornalha, funil e afins ficam de fora, e o baú do End é de cada jogador.
pub fn is_storage(id: &str) -> bool {
    let path = id.rsplit(':').next().unwrap_or(id);
    path != "ender_chest" && (path.ends_with("chest") || path.ends_with("barrel") || path.ends_with("shulker_box"))
}

pub fn handler(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Handler> {
    level.capability(host, &ITEMS, pos, None)
}

/// A outra metade de um baú duplo. O jogo responde os 54 espaços por qualquer uma das metades, então a outra
/// não pode entrar na conta.
pub fn other_half(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let kind = block_property(host, level, pos, "type")?;
    let facing = block_property(host, level, pos, "facing")?;
    half_direction(&kind, &facing).map(|d| step(pos, d))
}

pub fn half_direction(kind: &str, facing: &str) -> Option<Direction> {
    let (clockwise, counter) = match facing {
        "north" => (Direction::East, Direction::West),
        "east" => (Direction::South, Direction::North),
        "south" => (Direction::West, Direction::East),
        "west" => (Direction::North, Direction::South),
        _ => return None,
    };
    match kind {
        "left" => Some(clockwise),
        "right" => Some(counter),
        _ => None,
    }
}

/// A quantos blocos os dois estão, pelo lado mais longe.
pub fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap_or(0)
}

const CHESTS: &str = "terminal_baus_ligados";
const TOWERS: &str = "terminal_baus_torres";

/// O que está ligado ao terminal, gravado no próprio bloco: quebrar o terminal esquece tudo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
    pub chests: Vec<[i32; 3]>,
    pub towers: Vec<[i32; 3]>,
}

pub fn links(host: &dyn Host, level: LevelRef, term: [i32; 3]) -> Links {
    let data = host.block_entity(level, term).and_then(|e| e.data(host));
    let list = |name: &str| match data.as_ref().and_then(|d| d.get(&name.into())) {
        Some(Tag::IntArray(v)) => v.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect(),
        _ => Vec::new(),
    };
    Links { chests: list(CHESTS), towers: list(TOWERS) }
}

fn set_links(host: &mut dyn ServerHost, level: LevelRef, term: [i32; 3], links: &Links) -> bool {
    let Some(entity) = host.block_entity(level, term) else { return false };
    let mut data = Compound::new();
    for (name, list) in [(CHESTS, &links.chests), (TOWERS, &links.towers)] {
        data.insert(name.into(), Tag::IntArray(list.iter().flatten().copied().collect()));
    }
    let _ = entity.merge_data(host, data);
    keep_slots(host, entity);
    // Vale o que ficou gravado, não a resposta da gravação.
    self::links(&*host, level, term) == *links
}

/// Solta tudo do terminal. `false` se não havia nada.
pub fn unlink_all(host: &mut dyn ServerHost, level: LevelRef, term: [i32; 3]) -> bool {
    let had = links(&*host, level, term) != Links::default();
    if had {
        set_links(host, level, term, &Links::default());
    }
    had
}

/// De onde sai sinal: o terminal e cada torre que está lá, a até [`RANGE`] blocos de outro ponto com sinal.
/// Uma torre quebrada apaga as que dependiam dela; posta de volta no mesmo lugar, tudo volta.
pub fn signal(host: &dyn Host, level: LevelRef, term: [i32; 3], towers: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut on = vec![term];
    let mut dark: Vec<[i32; 3]> = towers.iter().copied().filter(|r| block_id(host, level, *r) == TOWER_ID).collect();
    let mut k = 0;
    while k < on.len() {
        let from = on[k];
        dark.retain(|r| {
            let far = distance(from, *r) > RANGE;
            if !far {
                on.push(*r);
            }
            far
        });
        k += 1;
    }
    on
}

/// O ponto com sinal mais perto de `pos` (ou da outra metade do baú), e a quantos blocos está.
pub fn nearest(signal: &[[i32; 3]], pos: [i32; 3], half: Option<[i32; 3]>) -> ([i32; 3], i32) {
    let far = |s: [i32; 3]| distance(s, pos).min(half.map_or(i32::MAX, |h| distance(s, h)));
    signal.iter().map(|s| (*s, far(*s))).min_by_key(|(_, far)| *far).unwrap_or((pos, i32::MAX))
}

/// O que aconteceu com o clique do Conector.
#[derive(Debug, PartialEq)]
pub enum Linked {
    /// Quantos baús ficaram ligados.
    On(usize),
    Off(usize),
    TowerOn,
    /// Quantos baús ficaram sem sinal.
    TowerOff(usize),
    Far(i32),
    /// O terminal não guardou: é de uma versão antiga do mod e precisa ser recolocado.
    Refused,
}

/// Liga o baú ou a torre ao terminal; já ligado, solta. As duas metades de um baú duplo são o mesmo baú.
pub fn toggle_link(host: &mut dyn ServerHost, level: LevelRef, term: [i32; 3], pos: [i32; 3]) -> Linked {
    let id = block_id(&*host, level, pos);
    let tower = id == TOWER_ID;
    let half = other_half(&*host, level, pos).filter(|h| block_id(&*host, level, *h) == id);
    // O que não está mais lá (foi quebrado) sai da lista. Área não carregada responde vazio e fica.
    let mut now = links(&*host, level, term);
    let there = |p: &[i32; 3], is: fn(&str) -> bool| {
        let id = block_id(&*host, level, *p);
        id.is_empty() || is(&id)
    };
    now.chests.retain(|p| there(p, is_storage));
    // Uma torre quebrada só sai quando se mexe em torre: até lá, basta pôr outra no lugar.
    if tower {
        now.towers.retain(|p| there(p, |id| id == TOWER_ID));
    }
    let list = if tower { &mut now.towers } else { &mut now.chests };
    let had = list.len();
    list.retain(|p| *p != pos && Some(*p) != half);
    let on = list.len() == had;
    if on {
        list.push(pos);
        let old: Vec<[i32; 3]> = now.towers.iter().copied().filter(|r| *r != pos).collect();
        let (_, far) = nearest(&signal(&*host, level, term, &old), pos, half);
        if far > RANGE {
            return Linked::Far(far);
        }
    }
    let lit = network(host, level, term).0.len();
    match (set_links(host, level, term, &now), tower, on) {
        (false, ..) => Linked::Refused,
        (_, false, true) => Linked::On(now.chests.len()),
        (_, false, false) => Linked::Off(now.chests.len()),
        (_, true, true) => Linked::TowerOn,
        (_, true, false) => Linked::TowerOff(lit.saturating_sub(network(host, level, term).0.len())),
    }
}

/// Os baús ligados ao terminal que estão lá e abertos para uso agora, e quantos ficaram sem sinal.
pub fn network(host: &mut dyn ServerHost, level: LevelRef, term: [i32; 3]) -> (Vec<[i32; 3]>, usize) {
    let links = links(&*host, level, term);
    let signal = signal(&*host, level, term, &links.towers);
    let (mut out, mut lost): (Vec<[i32; 3]>, usize) = (Vec::new(), 0);
    for p in links.chests {
        if !is_storage(&block_id(&*host, level, p)) {
            continue;
        }
        // Dois simples ligados que depois viraram um duplo contam uma vez.
        let half = other_half(&*host, level, p);
        if half.is_some_and(|h| out.contains(&h)) {
            continue;
        }
        if nearest(&signal, p, half).1 > RANGE {
            lost += 1;
        } else if handler(host, level, p).is_some() {
            out.push(p);
        }
    }
    (out, lost)
}

// ---------------------------------------------------------------------------------------------------------
// O inventário do jogador
// ---------------------------------------------------------------------------------------------------------

pub fn max_stack(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64).max(1)
}

pub fn carried(player: PlayerRef, slot: usize) -> ItemPlace {
    ItemPlace::PlayerSlot { player: player.uuid(), slot: slot as i32 }
}

/// Quantos de `stack` ainda cabem no espaço `slot` (0..9 a barra, 9..36 o resto). Sem `empty`, só conta espaço
/// que já tem o mesmo item; com ele, só espaço vazio.
pub fn fits(host: &mut dyn ServerHost, player: PlayerRef, slot: usize, stack: &ItemStack, empty: bool) -> u32 {
    let max = max_stack(&*host, stack);
    match carried(player, slot).stack(host) {
        Some(h) if !empty && h.is_stackable_with(stack) => max.saturating_sub(h.count()),
        None if empty => max,
        _ => 0,
    }
}

pub fn room(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) -> u32 {
    (0..36).map(|slot| fits(host, player, slot, stack, false) + fits(host, player, slot, stack, true)).sum()
}

/// Põe `stack` no inventário, completando pilhas antes de usar espaço vazio. Não cabendo tudo, é erro, e a
/// transação inteira volta atrás.
pub fn give(host: &mut dyn ServerHost, tx: &Transaction, player: PlayerRef, stack: &ItemStack) -> Result<(), ()> {
    let res = ItemResource::of(stack);
    let mut left = stack.count();
    for empty in [false, true] {
        for slot in 0..36 {
            let put = fits(host, player, slot, stack, empty).min(left);
            if put > 0 {
                if carried(player, slot).insert(host, tx, &res, put) != put {
                    return Err(());
                }
                left -= put;
            }
        }
    }
    if left == 0 { Ok(()) } else { Err(()) }
}

/// Tira até `want` dos baús para o jogador, nunca mais do que cabe no inventário.
pub fn take_to_player(host: &mut dyn ServerHost, ids: &mut Ids, player: PlayerRef, vault: &mut Vault, id: i64, want: u32) -> u32 {
    let Some(sample) = vault.stock.get(&id).map(|l| l.sample.clone()) else { return 0 };
    let want = want.min(room(host, player, &sample));
    vault
        .run(host, ids, |vault, host, tx, _| {
            let got = vault.take(host, tx, id, want);
            if let Some(stack) = ItemResource::of(&sample).to_stack(got).filter(|_| got > 0) {
                give(host, tx, player, &stack)?;
            }
            Ok(got)
        })
        .unwrap_or(0)
}

/// Quantos de `stack` ainda cabem neste lugar (o cursor ou um espaço da grade).
pub fn place_room(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack) -> u32 {
    let max = max_stack(&*host, stack);
    match place.stack(host) {
        Some(h) if h.is_stackable_with(stack) => max.saturating_sub(h.count()),
        Some(_) => 0,
        None => max,
    }
}

/// Tira até `want` dos baús para o cursor.
pub fn take_to_place(host: &mut dyn ServerHost, ids: &mut Ids, vault: &mut Vault, id: i64, want: u32, place: &ItemPlace) -> u32 {
    let Some(sample) = vault.stock.get(&id).map(|l| l.sample.clone()) else { return 0 };
    let want = want.min(place_room(host, place, &sample));
    vault
        .run(host, ids, |vault, host, tx, _| {
            let got = vault.take(host, tx, id, want);
            if got > 0 && place.insert(host, tx, &ItemResource::of(&sample), got) != got {
                return Err(());
            }
            Ok(got)
        })
        .unwrap_or(0)
}

/// Guarda nos baús até `n` itens de cada um destes lugares. O que não couber fica onde está.
pub fn store(host: &mut dyn ServerHost, ids: &mut Ids, vault: &mut Vault, places: &[ItemPlace], n: u32) -> u32 {
    vault
        .run(host, ids, |vault, host, tx, ids| {
            let mut all = 0;
            for place in places {
                let Some(stack) = place.stack(host) else { continue };
                let went = vault.put(host, tx, ids, &stack, n.min(stack.count()));
                if went > 0 && place.extract(host, tx, &ItemResource::of(&stack), went) != went {
                    return Err(());
                }
                all += went;
            }
            Ok(all)
        })
        .unwrap_or(0)
}
