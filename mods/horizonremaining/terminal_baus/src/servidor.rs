//! O lado do servidor: quem está com a tela aberta, os pedidos e o que cada um muda.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use mod_api::{Compound, Hand, Host, ItemStack, LevelRef, PlayerRef, ServerHost, Tag, Text};

use crate::cofre::Vault;
use crate::jogo::Hands;
use crate::receitas::{self, Bill, Book, Dest, Grid, Ids, Stock};
use crate::rede::{self, Linked, RANGE};
use crate::{Ask, Entry, Ghost, Possible, State, Stored, TERMINAL, To, jogo, lock};

/// De quantos em quantos ticks a tela aberta confere se os baús mudaram. Cada milissegundo que a conferida levar
/// põe mais este tanto de espera: uma rede enorme nunca passa de uns 0,1% do tempo do servidor.
const REFRESH_TICKS: u32 = 20;
/// O máximo de espera, para a tela não ficar velha.
const REFRESH_MAX: u32 = 200;
/// Os limites de uma mensagem.
const MAX_ITEMS: usize = 3000;
const MAX_POSSIBLE: usize = 1000;
const MAX_TEXT: usize = 4000;
const MAX_BYTES: usize = 700_000;
/// Por quantos ticks o "onde está?" marca os baús.
const MARK_TICKS: u32 = 120;

struct Session {
    dim: String,
    term: [i32; 3],
    handheld: bool,
    book: Book,
    /// A grade de verdade, como estava na última olhada: a amostra e quantos em cada espaço.
    grid: Grid,
    counts: [u32; 9],
    want_possible: bool,
    stock: Stock,
    /// O total de cada item que o cliente já tem: só a diferença é mandada.
    seen: HashMap<i64, u64>,
    /// Os itens que o cliente já viu nesta tela, que não precisam ir escritos de novo.
    known: HashSet<i64>,
    /// A lista "dá para fazer" que o cliente tem.
    possible: Option<Vec<String>>,
    /// O livro está aberto; o que dele o cliente já tem; e o inventário, que também conta para as receitas.
    want_book: bool,
    book_sent: bool,
    can: Option<Vec<String>>,
    /// O inventário ou a grade mudaram desde essa conta.
    stale: bool,
    bag: Vec<Option<ItemStack>>,
    /// As receitas que o jogador conhece, pelo lugar em `book`.
    learned: Vec<usize>,
    ghost: Option<Vec<Ghost>>,
    chests: usize,
    /// O tick da próxima conferida.
    next: u32,
    /// A primeira tela já foi.
    sent: bool,
    /// Quantos ticks o menu do jogo ainda tem para aparecer.
    wait: u8,
}

/// Baús marcados para um jogador.
struct Mark {
    uuid: u128,
    dim: String,
    chests: Vec<[i32; 3]>,
    left: u32,
}

#[derive(Default)]
pub struct Server {
    opens: Mutex<Vec<(u128, String, [i32; 3], bool)>>,
    sessions: Mutex<HashMap<u128, Session>>,
    marks: Mutex<Vec<Mark>>,
    ticks: Mutex<u32>,
    ids: Mutex<Ids>,
    /// Quem está com o Terminal de Mão aberto: para esses, a distância não fecha a tela.
    pub far: Arc<Mutex<HashSet<u128>>>,
}

type Reach = (LevelRef, PlayerRef, Vec<[i32; 3]>);

/// Um aviso em cima da barra do jogador.
pub fn tell(host: &mut dyn ServerHost, uuid: u128, text: &str) {
    if let Some(player) = host.player(uuid) {
        let _ = player.action_bar(host, Text::literal(text));
    }
}

/// Grava no item da mão qual é o terminal dele. Vale para o Terminal de Mão e para o Conector.
fn remember(host: &mut dyn ServerHost, uuid: u128, hand: Hand, stack: &ItemStack, dim: &str, pos: [i32; 3]) -> bool {
    let (mut stack, Some(player)) = (stack.clone(), host.player(uuid)) else { return false };
    let mut data = Compound::new();
    data.insert("terminal_dim".into(), Tag::String(dim.into()));
    for (name, v) in ["terminal_x", "terminal_y", "terminal_z"].into_iter().zip(pos) {
        data.insert(name.into(), Tag::Int(v));
    }
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let slot = match hand {
        Hand::Main => player.selected_slot(&*host).map(|s| s as u32),
        _ => Some(40),
    };
    stack.apply_components(&patch).is_ok()
        && slot.is_some_and(|slot| jogo::set_slot(host, player, slot, stack))
}

pub fn bind(host: &mut dyn ServerHost, uuid: u128, hand: Hand, stack: &ItemStack, dim: &str, pos: [i32; 3]) {
    let done = remember(host, uuid, hand, stack, dim, pos);
    tell(host, uuid, if done { "Terminal de Mão ligado: agora ele abre de qualquer lugar" } else { "Não deu para ligar o Terminal de Mão" });
}

fn chests(n: usize) -> String {
    if n == 1 { "1 baú ligado".into() } else { format!("{n} baús ligados") }
}

pub fn bound(stack: &ItemStack) -> Option<(String, [i32; 3])> {
    let Some(Tag::Compound(data)) = stack.components()?.as_nbt().get(&"minecraft:custom_data".into()) else { return None };
    let int = |k: &str| match data.get(&k.into()) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    };
    let Some(Tag::String(dim)) = data.get(&"terminal_dim".into()) else { return None };
    Some((dim.to_string_lossy(), [int("terminal_x")?, int("terminal_y")?, int("terminal_z")?]))
}

/// O item escrito como o jogo o salva. O que não couber na mensagem (um livro cheio) vai sem os detalhes: só o
/// desenho dele muda, o item de verdade é o do baú.
fn write(host: &dyn Host, stack: &ItemStack) -> String {
    jogo::write_item(host, stack).filter(|s| s.len() <= MAX_TEXT).unwrap_or_else(|| format!("{{id:\"{}\",count:1}}", stack.item().id(host)))
}

impl Server {
    /// O Conector num terminal: passa a ligar baús nele e mostra os que já estão. Agachado, solta todos.
    pub fn choose(&self, host: &mut dyn ServerHost, uuid: u128, hand: Hand, stack: &ItemStack, dim: &str, pos: [i32; 3], sneaking: bool) {
        let Some(level) = host.level(dim) else { return };
        if sneaking {
            let had = rede::unlink_all(host, level, pos);
            return tell(host, uuid, if had { "Soltei tudo desse terminal" } else { "Esse terminal não tem baú ligado" });
        }
        if !remember(host, uuid, hand, stack, dim, pos) {
            return tell(host, uuid, "Não deu para escolher esse terminal");
        }
        let (mut net, lost) = rede::network(host, level, pos);
        let dark = if lost > 0 { format!(" e {lost} sem sinal") } else { String::new() };
        tell(host, uuid, &format!("Terminal escolhido, {}{dark}. Clique nos baús ou torres a até {RANGE} blocos", chests(net.len())));
        // Brilham as torres com sinal e os baús.
        let towers = rede::links(&*host, level, pos).towers;
        net.splice(0..0, rede::signal(&*host, level, pos, &towers).into_iter().skip(1));
        self.mark(uuid, dim, net, 40);
    }

    /// O Conector num baú ou torre: liga ao terminal escolhido, ou solta se já estava ligado.
    pub fn connect(&self, host: &mut dyn ServerHost, uuid: u128, stack: &ItemStack, dim: &str, pos: [i32; 3]) {
        let Some((home, term)) = bound(stack) else {
            return tell(host, uuid, "Primeiro clique com o Conector no Terminal, depois no baú");
        };
        let Some(level) = host.level(dim).filter(|_| home == dim) else {
            return tell(host, uuid, "O terminal escolhido está em outra dimensão");
        };
        if jogo::block_id(&*host, level, term) != TERMINAL {
            return tell(host, uuid, "O terminal escolhido não está mais lá: clique em outro");
        }
        let text = match rede::toggle_link(host, level, term, pos) {
            Linked::On(n) => format!("Conectado! {}", chests(n)),
            Linked::Off(n) => format!("Desconectado. {}", chests(n)),
            Linked::Far(far) => format!("Longe demais: {far} blocos até o terminal ou torre mais perto, e o limite é {RANGE}"),
            Linked::TowerOn => format!("Torre ligada! Agora clique nos baús a até {RANGE} blocos dela"),
            Linked::TowerOff(0) => "Torre desligada".into(),
            Linked::TowerOff(1) => "Torre desligada: 1 baú ficou sem sinal".into(),
            Linked::TowerOff(n) => format!("Torre desligada: {n} baús ficaram sem sinal"),
            Linked::Refused => "O terminal não guardou a ligação: quebre e coloque ele de novo".into(),
        };
        if text.starts_with("Conectado") || text.starts_with("Torre ligada") {
            // Brilham os dois lados da ligação.
            let towers: Vec<_> = rede::links(&*host, level, term).towers.into_iter().filter(|r| *r != pos).collect();
            let from = rede::nearest(&rede::signal(&*host, level, term, &towers), pos, None).0;
            self.mark(uuid, dim, vec![pos, from], 20);
        }
        tell(host, uuid, &text);
    }

    fn mark(&self, uuid: u128, dim: &str, chests: Vec<[i32; 3]>, left: u32) {
        let mut marks = lock(&self.marks);
        marks.retain(|m| m.uuid != uuid);
        marks.push(Mark { uuid, dim: dim.into(), chests, left });
    }

    pub fn open_later(&self, uuid: u128, dim: String, term: [i32; 3], handheld: bool) {
        lock(&self.opens).push((uuid, dim, term, handheld));
    }

    /// O nível, o jogador e os baús; o motivo quando o terminal não alcança. A distância quem confere é o jogo.
    fn reach(host: &mut dyn ServerHost, uuid: u128, dim: &str, term: [i32; 3], handheld: bool) -> Result<Reach, &'static str> {
        const GONE: &str = "O terminal não está mais lá";
        let player = host.player(uuid).ok_or(GONE)?;
        if player.dimension(&*host).map(|d| d.to_string()).as_deref() != Some(dim) {
            return Err("Esse terminal está em outra dimensão");
        }
        let level = host.level(dim).ok_or("Essa dimensão não está carregada")?;
        let id = jogo::block_id(&*host, level, term);
        if id != TERMINAL {
            return Err(if handheld && id.is_empty() { "O terminal está numa área que não está carregada" } else { GONE });
        }
        let (net, _) = rede::network(host, level, term);
        Ok((level, player, net))
    }

    fn now(&self) -> u32 {
        *lock(&self.ticks)
    }

    fn open(&self, host: &mut dyn ServerHost, uuid: u128, dim: String, term: [i32; 3], handheld: bool) {
        let reach = match Self::reach(host, uuid, &dim, term, handheld) {
            Ok(r) => r,
            Err(why) => return tell(host, uuid, why),
        };
        if handheld {
            lock(&self.far).insert(uuid);
        } else {
            lock(&self.far).remove(&uuid);
        }
        if !jogo::open_menu(host, reach.0, reach.1, term) {
            return tell(host, uuid, "O terminal não abriu: quebre e coloque ele de novo");
        }
        let book = jogo::book(&*host);
        let mut s = Session {
            dim,
            term,
            handheld,
            book,
            grid: Grid::default(),
            counts: [0; 9],
            want_possible: false,
            stock: Stock::new(),
            seen: HashMap::new(),
            known: HashSet::new(),
            possible: None,
            want_book: false,
            book_sent: false,
            can: None,
            stale: false,
            bag: Vec::new(),
            learned: Vec::new(),
            ghost: None,
            chests: 0,
            next: 0,
            sent: false,
            wait: 5,
        };
        let vault = self.read(host, &mut s, reach.0, &reach.2);
        if let Some(hands) = jogo::hands(host, reach.1) {
            look(host, &mut s, &hands);
        }
        if self.show(host, &mut s, (reach.0, reach.1), reach.2.len(), Some(vault.stock), false) {
            lock(&self.sessions).insert(uuid, s);
        }
    }

    /// Lê os baús e marca quando ler de novo.
    fn read(&self, host: &mut dyn ServerHost, s: &mut Session, level: LevelRef, net: &[[i32; 3]]) -> Vault {
        let (vault, ms) = jogo::timed(|| Vault::open(host, &mut lock(&self.ids), level, net));
        s.next = self.now().wrapping_add((REFRESH_TICKS * (1 + ms)).min(REFRESH_MAX));
        vault
    }

    /// Manda o que mudou em relação ao que o cliente tem. Sem `stock`, o que está nos baús não mudou. `false` acaba
    /// com a sessão.
    fn show(&self, host: &mut dyn ServerHost, s: &mut Session, (level, player): (LevelRef, PlayerRef), chests: usize, stock: Option<Stock>, only_if_changed: bool) -> bool {
        if let Some(stock) = stock {
            s.stock = stock;
        }
        s.chests = chests;
        let same = s.stock.len() == s.seen.len() && s.stock.iter().all(|(id, l)| s.seen.get(id) == Some(&l.total));
        if only_if_changed && same {
            return true;
        }
        let first = !std::mem::replace(&mut s.sent, true);
        let state = State { first, ..state_of(&*host, &mut lock(&self.ids), level, s, same) };
        jogo::send(host, player, &state)
    }

    /// O terminal não alcança mais: avisa e fecha a tela.
    fn lost(&self, host: &mut dyn ServerHost, uuid: u128, why: &str) {
        tell(host, uuid, why);
        lock(&self.far).remove(&uuid);
        if let Some(player) = host.player(uuid) {
            jogo::close_menu(host, player);
        }
    }

    /// O que é do servidor inteiro: o relógio e o brilho.
    pub fn clock(&self, host: &mut dyn ServerHost) {
        let now = {
            let mut t = lock(&self.ticks);
            *t = t.wrapping_add(1);
            *t
        };
        if now % 10 == 0 && !lock(&self.marks).is_empty() {
            self.glow(host);
        }
    }

    /// O que é dos jogadores de um nível. Sem `level`, de todos. Devolve os pedidos de quem está em outro.
    pub fn work(&self, host: &mut dyn ServerHost, level: Option<LevelRef>, asks: Vec<(u128, Ask)>) -> Vec<(u128, Ask)> {
        let here = |host: &dyn ServerHost, dim: &str| level.is_none() || host.level(dim) == level;
        let opens = std::mem::take(&mut *lock(&self.opens));
        for (uuid, dim, term, handheld) in opens {
            // Vale o nível em que o jogador está: é nele que a tela abre, ou que o aviso faz sentido.
            let at = host.player(uuid).and_then(|p| p.dimension(&*host)).map(|d| d.to_string());
            match at {
                Some(at) if here(&*host, &at) => self.open(host, uuid, dim, term, handheld),
                Some(_) => lock(&self.opens).push((uuid, dim, term, handheld)),
                None => {}
            }
        }
        // Os pedidos de um jogador no mesmo tick usam a mesma volta pelos baús e uma resposta só.
        let (mut by_player, mut later): (HashMap<u128, Vec<Ask>>, Vec<_>) = Default::default();
        for (uuid, ask) in asks {
            let dim = lock(&self.sessions).get(&uuid).map(|s| s.dim.clone());
            match dim {
                Some(d) if here(&*host, &d) => by_player.entry(uuid).or_default().push(ask),
                Some(_) => later.push((uuid, ask)),
                None => {}
            }
        }
        let all: Vec<(u128, String)> = lock(&self.sessions).iter().map(|(u, s)| (*u, s.dim.clone())).collect();
        for (uuid, dim) in all {
            if here(&*host, &dim) {
                self.turn(host, uuid, by_player.remove(&uuid).unwrap_or_default());
            }
        }
        later
    }


    /// A vez de um jogador com a tela aberta.
    fn turn(&self, host: &mut dyn ServerHost, uuid: u128, asks: Vec<Ask>) {
        // A sessão sai do mapa enquanto trabalha: nenhuma chamada ao jogo roda com ele trancado.
        let Some(mut s) = lock(&self.sessions).remove(&uuid) else { return };
        let Some(hands) = host.player(uuid).and_then(|p| jogo::hands(host, p)) else {
            // Fechou a tela. O "onde está?" fecha ela no mesmo instante em que pede: ainda vale.
            for ask in asks {
                if let (Ask::Where { id }, Ok((level, _, net))) = (ask, Self::reach(host, uuid, &s.dim, s.term, s.handheld)) {
                    let vault = Vault::open(host, &mut lock(&self.ids), level, &net);
                    self.point_at(host, uuid, &s.dim, &vault, id);
                }
            }
            // Logo depois de abrir, o jogo pode ainda não ter posto o menu.
            s.wait = s.wait.saturating_sub(1);
            if s.wait > 0 && host.player(uuid).is_some() {
                lock(&self.sessions).insert(uuid, s);
            } else {
                lock(&self.far).remove(&uuid);
            }
            return;
        };
        s.wait = 1;
        let mut moved = look(host, &mut s, &hands);
        if let Some(player) = host.player(uuid).filter(|_| s.want_book) {
            moved |= look_bag(host, &mut s, player);
        }
        let due = s.next.wrapping_sub(self.now()) > REFRESH_MAX || s.next == self.now();
        if asks.is_empty() && !due {
            // Nos baús nada mudou; na grade, sim: só as contas do craft são refeitas.
            let keep = !moved || match (host.level(&s.dim), host.player(uuid)) {
                (Some(level), Some(player)) => {
                    let chests = s.chests;
                    self.show(host, &mut s, (level, player), chests, None, false)
                }
                _ => false,
            };
            if keep {
                lock(&self.sessions).insert(uuid, s);
            }
            return;
        }
        let (level, player, net) = match Self::reach(host, uuid, &s.dim, s.term, s.handheld) {
            Ok(r) => r,
            Err(why) => return self.lost(host, uuid, why),
        };
        let mut vault = self.read(host, &mut s, level, &net);
        let quiet = asks.is_empty() && !moved;
        for ask in asks {
            self.act(host, player, level, &mut vault, &mut s, &hands, ask);
            look(host, &mut s, &hands);
        }
        if self.show(host, &mut s, (level, player), net.len(), Some(vault.stock), quiet) {
            lock(&self.sessions).insert(uuid, s);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn act(&self, host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, vault: &mut Vault, s: &mut Session, hands: &Hands, ask: Ask) {
        let moves = !matches!(ask, Ask::Where { .. } | Ask::WantPossible { .. } | Ask::Book { .. });
        if moves && !jogo::bag_is_readable(&*host, player) {
            tell(host, player.uuid(), "Tem um item desconhecido no teu inventário: tire ele para mexer nos baús");
            return;
        }
        let ids = &mut lock(&self.ids);
        let stack_of = |host: &dyn ServerHost, vault: &Vault, id: i64| {
            vault.stock.get(&id).map_or(0, |l| rede::max_stack(host, &l.sample).min(u32::try_from(l.total).unwrap_or(u32::MAX)))
        };
        match ask {
            // Igual ao Applied Energistics 2: com Shift vai para o inventário; com a mão cheia, guarda; com ela vazia,
            // pega uma pilha, ou meia com o botão direito.
            Ask::Shelf { id: Some(id), shift: true, .. } => {
                let n = stack_of(&*host, vault, id);
                rede::take_to_player(host, ids, player, vault, id, n);
            }
            Ask::Shelf { id, right, .. } => {
                if let Some(held) = hands.cursor.stack(host) {
                    if rede::store(host, ids, vault, std::slice::from_ref(&hands.cursor), if right { 1 } else { u32::MAX }) == 0 && held.count() > 0 {
                        tell(host, player.uuid(), "Os baús não têm espaço para isso");
                    }
                } else if let Some(id) = id {
                    let n = stack_of(&*host, vault, id);
                    rede::take_to_place(host, ids, vault, id, if right { n.div_ceil(2) } else { n }, &hands.cursor);
                }
            }
            Ask::Roll { put: true, .. } => {
                rede::store(host, ids, vault, std::slice::from_ref(&hands.cursor), 1);
            }
            Ask::Roll { id: Some(id), .. } => {
                rede::take_to_place(host, ids, vault, id, 1, &hands.cursor);
            }
            Ask::Roll { .. } => {}
            Ask::Clear => clear(host, ids, player, vault, hands),
            Ask::Craft { to } => craft(host, ids, player, level, vault, s, hands, to),
            Ask::Store { slot } => {
                let slot = usize::from(slot);
                if slot < 36 && rede::store(host, ids, vault, &[rede::carried(player, slot)], u32::MAX) == 0 {
                    tell(host, player.uuid(), "Os baús não têm espaço para isso");
                }
            }
            Ask::StoreCell { cell } => {
                if let Some(cell) = hands.cells.get(usize::from(cell)) {
                    rede::store(host, ids, vault, std::slice::from_ref(cell), u32::MAX);
                }
            }
            Ask::StoreAll => {
                let bag: Vec<_> = (9..36).map(|s| rede::carried(player, s)).collect();
                rede::store(host, ids, vault, &bag, u32::MAX);
            }
            Ask::Where { id } => self.point_at(host, player.uuid(), &s.dim, vault, id),
            Ask::Lay { recipe, all } => {
                if let Some(c) = s.book.crafts.iter().find(|c| c.id == recipe) {
                    s.ghost = Some(lay(host, ids, player, vault, c, hands, all));
                }
            }
            Ask::Book { open } => {
                (s.want_book, s.book_sent, s.can) = (open, false, None);
                if open {
                    let known = jogo::known_recipes(&*host, player);
                    s.learned = (0..s.book.crafts.len()).filter(|k| known.as_ref().is_none_or(|all| all.contains(&s.book.crafts[*k].id))).collect();
                    look_bag(host, s, player);
                }
            }
            Ask::WantPossible { on } => {
                s.want_possible = on;
                s.possible = None;
            }
        }
    }

    /// Mostra no mundo os baús que têm o item.
    fn point_at(&self, host: &mut dyn ServerHost, uuid: u128, dim: &str, vault: &Vault, id: i64) {
        let chests = vault.chests_with(id);
        if chests.is_empty() {
            return;
        }
        tell(host, uuid, &(if chests.len() == 1 { "Está em 1 baú: siga o brilho".into() } else { format!("Está em {} baús: siga o brilho", chests.len()) }));
        self.mark(uuid, dim, chests, MARK_TICKS);
    }

    /// O brilho em cima dos baús marcados.
    fn glow(&self, host: &mut dyn ServerHost) {
        let mut marks = std::mem::take(&mut *lock(&self.marks));
        for m in &mut marks {
            m.left = m.left.saturating_sub(10);
            let Some(name) = host.player(m.uuid).and_then(|p| p.name(&*host)) else {
                m.left = 0;
                continue;
            };
            for [x, y, z] in m.chests.iter().take(32) {
                host.commands().run_command(&format!(
                    "execute in {} run particle minecraft:end_rod {x}.5 {y}.8 {z}.5 0.25 0.5 0.25 0.01 8 force {name}",
                    m.dim
                ));
            }
        }
        marks.retain(|m| m.left > 0);
        lock(&self.marks).append(&mut marks);
    }
}

fn names(host: &dyn Host, grid: &Grid) -> [Option<i64>; 9] {
    std::array::from_fn(|k| grid[k].as_ref().map(|s| receitas::id_of(&receitas::key_of(host, s))))
}

/// Vê o que está na grade agora. `true` se mudou.
fn look(host: &mut dyn ServerHost, s: &mut Session, hands: &Hands) -> bool {
    let now: Vec<Option<ItemStack>> = hands.cells.iter().map(|c| c.stack(host)).collect();
    let counts = std::array::from_fn(|k| now[k].as_ref().map_or(0, ItemStack::count));
    let same = counts == s.counts && now.iter().zip(&s.grid).all(|(a, b)| match (a, b) {
        (Some(a), Some(b)) => a.is_stackable_with(b),
        (None, None) => true,
        _ => false,
    });
    if !same {
        s.stale = true;
        s.counts = counts;
        s.grid = std::array::from_fn(|k| now[k].as_ref().and_then(|s| mod_api::ItemResource::of(s).to_stack(1)));
    }
    !same
}

/// Tira tudo da grade: para os baús, e o que não couber, para o jogador.
fn clear(host: &mut dyn ServerHost, ids: &mut Ids, player: PlayerRef, vault: &mut Vault, hands: &Hands) {
    rede::store(host, ids, vault, &hands.cells, u32::MAX);
    vault.run(host, ids, |_, host, tx, _| {
        for cell in &hands.cells {
            let Some(stack) = cell.stack(host) else { continue };
            // O que não couber em lugar nenhum fica na grade.
            if rede::room(host, player, &stack) >= stack.count() {
                rede::give(host, tx, player, &stack)?;
                if cell.extract(host, tx, &mod_api::ItemResource::of(&stack), stack.count()) != stack.count() {
                    return Err(());
                }
            }
        }
        Ok(())
    });
}

/// O inventário do jogador agora. `true` se mudou.
fn look_bag(host: &mut dyn ServerHost, s: &mut Session, player: PlayerRef) -> bool {
    let now: Vec<_> = (0..36).map(|slot| rede::carried(player, slot).stack(host)).collect();
    let same = now == s.bag;
    s.bag = now;
    if !same {
        s.stale = true;
    }
    !same
}

/// Monta a receita na grade com itens de verdade, dos baús e, faltando lá, do inventário: uma vez, ou com `all`
/// quantas der. Faltando material nada é posto, e volta a receita com o que falta, para a tela mostrar.
fn lay(host: &mut dyn ServerHost, ids: &mut Ids, player: PlayerRef, vault: &mut Vault, c: &receitas::Craft, hands: &Hands, all: bool) -> Vec<Ghost> {
    clear(host, ids, player, vault, hands);
    if hands.cells.iter().any(|c| c.stack(host).is_some()) {
        tell(host, player.uuid(), "A grade não esvaziou: abra espaço nos baús");
        return Vec::new();
    }
    let mut stock = vault.stock.clone();
    let bag: Vec<_> = (0..36).filter_map(|s| rede::carried(player, s).stack(host)).collect();
    receitas::add(&*host, ids, &mut stock, bag);
    let want = receitas::fill(c, &stock);
    if want.iter().flatten().any(|(_, missing)| *missing) {
        let cell = |w: &Option<(ItemStack, bool)>| match w {
            Some((s, missing)) => Ghost { item: write(&*host, s), missing: *missing },
            None => Ghost { item: String::new(), missing: false },
        };
        return want.iter().map(cell).collect();
    }
    let names: Vec<Option<i64>> = want.iter().map(|w| w.as_ref().map(|(s, _)| receitas::id_with(ids, &*host, s))).collect();
    let mut times = 1;
    if all {
        let most = want.iter().flatten().map(|(s, _)| rede::max_stack(&*host, s)).min().unwrap_or(1);
        let fits = |id: &i64| {
            let cells = names.iter().filter(|n| **n == Some(*id)).count() as u64;
            stock.get(id).map_or(0, |l| l.total) / cells
        };
        times = u32::try_from(names.iter().flatten().map(fits).min().unwrap_or(1)).unwrap_or(u32::MAX).clamp(1, most);
    }
    let done = vault.run(host, ids, |vault, host, tx, _| {
        for (cell, (w, id)) in hands.cells.iter().zip(want.iter().zip(&names)) {
            let (Some((sample, _)), Some(id)) = (w, id) else { continue };
            let res = mod_api::ItemResource::of(sample);
            let mut got = vault.take(host, tx, *id, times);
            for place in (0..36).map(|s| rede::carried(player, s)) {
                if got == times {
                    break;
                }
                if place.stack(host).is_some_and(|s| s.is_stackable_with(sample)) {
                    got += place.extract(host, tx, &res, times - got);
                }
            }
            if got != times || cell.insert(host, tx, &res, got) != got {
                return Err(());
            }
        }
        Ok(())
    });
    if done.is_none() {
        eprintln!("[terminal_baus] o jogo não deixou montar {} na grade", c.id);
        tell(host, player.uuid(), "O jogo não deixou montar essa receita: nada saiu do lugar");
    }
    Vec::new()
}

/// O clique no resultado, como no Applied Energistics 2: cada vez gasta o que está na rede e só mexe na grade quando
/// lá não tem. Assim a receita continua montada.
#[allow(clippy::too_many_arguments)]
fn craft(host: &mut dyn ServerHost, ids: &mut Ids, player: PlayerRef, level: LevelRef, vault: &mut Vault, s: &Session, hands: &Hands, to: To) {
    let Some(made) = receitas::recipe_of(&*host, level, &s.grid) else { return };
    let (out, each) = (&made.output, made.output.count().max(1));
    let pile = if matches!(to, To::Hand) { 1 } else { (rede::max_stack(&*host, out) / each).max(1) };
    let room = match to {
        To::Bag => rede::room(host, player, out),
        _ => rede::place_room(host, &hands.cursor, out),
    };
    let mut times = pile.min(room / each);
    if times == 0 && matches!(to, To::Bag) {
        tell(host, player.uuid(), "Não coube: abra espaço no inventário");
    }
    while times > 0 {
        // A conta inteira na memória, uma vez atrás da outra, e só no fim os itens se mexem.
        let (mut bill, mut left) = (Bill::default(), s.counts);
        while bill.times < times && bill.add(&*host, ids, &vault.stock, &s.grid, &made, &mut left) {}
        if bill.times == 0 {
            return;
        }
        let dest = if matches!(to, To::Bag) { Dest::Bag } else { Dest::Place(&hands.cursor) };
        if bill.pay(host, ids, player, vault, &hands.cells, &made, &dest) {
            return;
        }
        // As sobras não couberam: tenta a metade.
        times = bill.times / 2;
    }
}

/// Os itens que mudaram desde a última vez, e anota que o cliente passa a tê-los.
fn news_of(host: &dyn Host, s: &mut Session) -> Vec<Stored> {
    let mut lines: Vec<_> = s.stock.iter().filter(|(id, l)| s.seen.get(id) != Some(&l.total)).collect();
    // Só passa do limite quem tem milhares de itens diferentes: aí ficam os de maior quantidade.
    lines.sort_unstable_by(|a, b| b.1.total.cmp(&a.1.total).then(a.0.cmp(b.0)));
    let mut bytes = 0;
    let mut out: Vec<Stored> = Vec::new();
    for (id, l) in lines {
        let item = if s.known.contains(id) { String::new() } else { write(host, &l.sample) };
        bytes += item.len() + 20;
        if out.len() < MAX_ITEMS && bytes < MAX_BYTES {
            s.known.insert(*id);
            out.push(Stored { id: *id, item, total: l.total as i64 });
        }
    }
    out.extend(s.seen.keys().filter(|id| !s.stock.contains_key(id)).map(|id| Stored { id: *id, item: String::new(), total: 0 }));
    s.seen = s.stock.iter().map(|(id, l)| (*id, l.total)).collect();
    out
}

/// A lista "dá para fazer", se é para mostrar e mudou.
fn possible_of(host: &dyn Host, s: &mut Session, same: bool) -> Option<Vec<Possible>> {
    if !s.want_possible || (same && s.possible.is_some()) {
        return None;
    }
    let list: Vec<_> = s.book.possible(&s.stock).into_iter().take(MAX_POSSIBLE).collect();
    if s.possible.as_ref().is_some_and(|p| p.iter().eq(list.iter().map(|c| &c.id))) {
        return None;
    }
    let out = list.iter().map(|c| Possible { recipe: c.id.clone(), item: write(host, &c.out) }).collect();
    s.possible = Some(list.iter().map(|c| c.id.clone()).collect());
    Some(out)
}

/// O livro, na primeira vez que ele abre.
fn book_of(host: &dyn Host, s: &mut Session) -> Option<Vec<Entry>> {
    if !s.want_book || std::mem::replace(&mut s.book_sent, true) {
        return None;
    }
    let mut bytes = 0;
    let entry = |k: &usize| {
        let c = &s.book.crafts[*k];
        Entry { recipe: c.id.clone(), item: write(host, &c.out), group: c.group.clone(), tab: c.tab }
    };
    let fits = |e: &Entry| {
        bytes += e.recipe.len() + e.item.len() + e.group.len() + 20;
        bytes < MAX_BYTES
    };
    Some(s.learned.iter().map(entry).take_while(fits).collect())
}

/// Quais receitas do livro dão agora, com os baús, o inventário e a grade, se mudou desde a última vez.
fn can_of(host: &dyn Host, ids: &mut Ids, s: &mut Session, same: bool) -> Option<Vec<String>> {
    if !s.want_book || (same && !std::mem::take(&mut s.stale) && s.can.is_some()) {
        return None;
    }
    let mut stock = s.stock.clone();
    let grid = s.grid.iter().zip(s.counts).filter_map(|(g, n)| mod_api::ItemResource::of(g.as_ref()?).to_stack(n));
    receitas::add(host, ids, &mut stock, s.bag.iter().flatten().cloned().chain(grid));
    let can = s.book.possible_of(&s.learned, &stock);
    if s.can.as_ref() == Some(&can) {
        return None;
    }
    s.can = Some(can.clone());
    Some(can)
}

fn state_of(host: &dyn Host, ids: &mut Ids, level: LevelRef, s: &mut Session, same: bool) -> State {
    let items = news_of(host, s);
    let possible = possible_of(host, s, same);
    let book = book_of(host, s);
    let can = can_of(host, ids, s, same);
    let ghost = s.ghost.take();
    // Quantas vezes a receita da grade dá, com o que tem na rede e nela mesma.
    let times = receitas::recipe_of(host, level, &s.grid).map_or(0, |_| {
        let mut need: HashMap<i64, (u64, u64)> = HashMap::new();
        for (id, n) in names(host, &s.grid).iter().zip(s.counts) {
            let Some(id) = id else { continue };
            let (cells, own) = need.entry(*id).or_default();
            (*cells, *own) = (*cells + 1, *own + u64::from(n));
        }
        need.iter().map(|(id, (cells, own))| (own + s.stock.get(id).map_or(0, |l| l.total)) / cells).min().unwrap_or(0)
    });
    State { first: false, handheld: s.handheld, items, times: times as i64, possible, chests: s.chests as i32, book, can, ghost }
}
