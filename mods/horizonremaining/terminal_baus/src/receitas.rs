//! O que tem nos baús (a contagem), o livro de receitas e a conta de cada craft.
//!
//! Tudo aqui é conta em memória: nada mexe em item. Quem mexe é [`Bill::pay`], numa transação só.
use std::collections::HashMap;
use std::sync::Arc;

use mod_api::{
    Host, ItemKey, ItemPlace, ItemResource, ItemStack, LevelRef, PlayerRef, RecipeMatch, ServerHost, Transaction,
};

use crate::cofre::Vault;
use crate::rede::{give, max_stack};

pub type Grid = [Option<ItemStack>; 9];

/// O que diferencia um item do outro: o id e os componentes (encantamento, nome, poção...).
pub fn key_of(host: &dyn Host, stack: &ItemStack) -> String {
    format!("{}|{:?}", stack.item().id(host), stack.components())
}

/// O nome curto da chave para viajar pela rede (FNV-1a).
pub fn id_of(key: &str) -> i64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)) as i64
}

/// Os nomes curtos já calculados dos itens comuns. Quase tudo num baú é item comum, então a varredura não monta
/// texto nenhum depois da primeira vez.
pub type Ids = HashMap<ItemKey, i64>;

pub fn id_with(ids: &mut Ids, host: &dyn Host, stack: &ItemStack) -> i64 {
    match stack.components() {
        None => *ids.entry(stack.item()).or_insert_with(|| id_of(&key_of(host, stack))),
        Some(_) => id_of(&key_of(host, stack)),
    }
}

/// Um tipo de item e quantos há dele somando todos os baús.
#[derive(Clone)]
pub struct Line {
    pub sample: ItemStack,
    pub total: u64,
}

impl Line {
    /// Item comum, sem encantamento, nome nem dano: só esses o craft em cadeia gasta por conta própria.
    fn plain(&self) -> bool {
        self.sample.components().is_none()
    }
}

pub type Stock = HashMap<i64, Line>;

/// Uma receita de bancada: o que cada espaço da grade aceita e o que sai.
pub struct Craft {
    pub id: String,
    pub cells: [Option<Arc<[ItemKey]>>; 9],
    pub out: ItemStack,
    /// Como o livro do jogo a guarda: o grupo e a aba.
    pub group: String,
    pub tab: i32,
}

#[derive(Default)]
pub struct Book {
    pub crafts: Vec<Craft>,
}

impl Book {
    /// As receitas em vigor no mundo, as dos mods e datapacks também. As especiais (fogos, tinta em armadura)
    /// não têm lista fixa de ingredientes e ficam de fora: essas só montando na grade.
    pub fn read(host: &dyn Host) -> Self {
        let mut crafts = Vec::new();
        for r in host.recipes_of_type("minecraft:crafting").iter() {
            let (Some(out), None) = (r.results.first(), &r.rule) else { continue };
            let mut accepts = Vec::new();
            for i in &r.ingredients {
                match i.item_keys(host) {
                    Ok(keys) if !keys.is_empty() => accepts.push(keys),
                    _ => break,
                }
            }
            if accepts.is_empty() || accepts.len() != r.ingredients.len() || accepts.len() > 9 {
                continue;
            }
            let pattern: Option<Vec<String>> = r.json.get("pattern").and_then(|p| p.as_array()).map(|rows| {
                rows.iter().filter_map(|row| row.as_str().map(str::to_string)).collect()
            });
            let Some(places) = places(pattern.as_deref(), accepts.len()) else { continue };
            let mut cells: [Option<Arc<[ItemKey]>>; 9] = Default::default();
            for (place, keys) in places.into_iter().zip(accepts) {
                cells[place] = Some(keys);
            }
            let tab = crate::livro::tab_of(r.json.get("category").and_then(|c| c.as_str()).unwrap_or(""));
            crafts.push(Craft { id: r.id.clone(), cells, out: out.clone(), group: r.group.clone(), tab });
        }
        Book { crafts }
    }

    /// As receitas que dá para fazer agora com o que está guardado.
    pub fn possible(&self, stock: &Stock) -> Vec<&Craft> {
        let mut spare = Spare::new(stock);
        self.crafts.iter().filter(|c| spare.fits(c)).collect()
    }

    /// O mesmo, só entre estas, pelo nome.
    pub fn possible_of(&self, which: &[usize], stock: &Stock) -> Vec<String> {
        let mut spare = Spare::new(stock);
        which.iter().map(|k| &self.crafts[*k]).filter(|c| spare.fits(c)).map(|c| c.id.clone()).collect()
    }
}

/// Em que espaços da grade ficam os ingredientes, na ordem em que a receita os lista.
fn places(pattern: Option<&[String]>, ingredients: usize) -> Option<Vec<usize>> {
    let Some(rows) = pattern else { return Some((0..ingredients).collect()) };
    let mut out = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if c != ' ' {
                if x > 2 || y > 2 {
                    return None;
                }
                out.push(y * 3 + x);
            }
        }
    }
    (out.len() == ingredients).then_some(out)
}

/// A grade da receita preenchida com o que há, o que mais tem primeiro. No espaço que falta entra o primeiro item que
/// ela aceita, marcado com `true`.
pub fn fill(craft: &Craft, stock: &Stock) -> [Option<(ItemStack, bool)>; 9] {
    let mut spare = Spare::new(stock);
    std::array::from_fn(|k| {
        let keys = craft.cells[k].as_ref()?;
        spare.pick(keys).map(|s| (s, false)).or_else(|| Some((ItemStack::new(keys[0], 1)?, true)))
    })
}

/// Soma estes itens à contagem.
pub fn add(host: &dyn Host, ids: &mut Ids, stock: &mut Stock, items: impl IntoIterator<Item = ItemStack>) {
    for item in items {
        let n = u64::from(item.count());
        let id = id_with(ids, host, &item);
        stock.entry(id).or_insert(Line { sample: item, total: 0 }).total += n;
    }
}

/// A contagem dos baús e o que já foi separado dela.
struct Spare<'a> {
    stock: &'a Stock,
    used: HashMap<i64, u64>,
    plain: HashMap<ItemKey, i64>,
}

impl<'a> Spare<'a> {
    fn new(stock: &'a Stock) -> Self {
        let plain = stock.iter().filter(|(_, l)| l.plain()).map(|(id, l)| (l.sample.item(), *id)).collect();
        Spare { stock, used: HashMap::new(), plain }
    }
    /// Separa um dos aceitos, o que mais tem. Só item comum.
    fn pick(&mut self, keys: &[ItemKey]) -> Option<ItemStack> {
        let left = |id: &i64| self.stock.get(id).map_or(0, |l| l.total).saturating_sub(self.used.get(id).copied().unwrap_or(0));
        let (id, _) = keys.iter().filter_map(|k| self.plain.get(k)).map(|id| (*id, left(id))).filter(|(_, n)| *n > 0).max_by_key(|(id, n)| (*n, *id))?;
        *self.used.entry(id).or_default() += 1;
        self.stock.get(&id).map(|l| l.sample.clone())
    }
    fn fits(&mut self, craft: &Craft) -> bool {
        let ok = craft.cells.iter().flatten().all(|keys| self.pick(keys).is_some());
        self.used.clear();
        ok
    }
}

/// O que o jogo faz com uma grade.
pub fn recipe_of(host: &dyn Host, level: LevelRef, grid: &Grid) -> Option<RecipeMatch> {
    grid.iter().any(Option::is_some).then(|| crate::jogo::recipe_of(host, level, grid)).flatten()
}

/// Para onde vai o que ficou pronto.
pub enum Dest<'a> {
    Bag,
    Place(&'a ItemPlace),
}

/// A conta fechada de um pedido de craft, já somando todas as vezes: o que sai dos baús, o que sai da própria grade e
/// o que vai para o jogador.
#[derive(Default)]
pub struct Bill {
    take: HashMap<i64, u32>,
    /// O que sai da própria grade, espaço por espaço, quando a rede não tem.
    own: [u32; 9],
    /// O que as receitas devolvem (balde vazio, garrafa).
    back: Vec<(ItemStack, u32)>,
    pub times: u32,
}

impl Bill {
    /// Soma uma vez a receita tirando da rede o que ela tem, e o resto da própria grade, onde sobram `left`.
    /// `false`, sem mudar nada, quando nem assim dá.
    pub fn add(&mut self, host: &dyn Host, ids: &mut Ids, stock: &Stock, grid: &Grid, made: &RecipeMatch, left: &mut [u32; 9]) -> bool {
        let (mut take, mut own) = (self.take.clone(), [0; 9]);
        for (k, cell) in grid.iter().enumerate() {
            let Some(cell) = cell else { continue };
            let id = id_with(ids, host, cell);
            let n = take.get(&id).copied().unwrap_or(0);
            if stock.get(&id).is_some_and(|l| l.total > u64::from(n)) {
                take.insert(id, n + 1);
            } else if left[k] > 0 {
                own[k] = 1;
            } else {
                return false;
            }
        }
        self.take = take;
        for k in 0..9 {
            self.own[k] += own[k];
            left[k] -= own[k];
        }
        for back in made.remainders.iter().flatten().filter(|r| r.count() > 0) {
            match self.back.iter_mut().find(|(s, _)| s.is_stackable_with(back)) {
                Some((_, n)) => *n += back.count(),
                None => self.back.push((back.clone(), back.count())),
            }
        }
        self.times += 1;
        true
    }

    /// Paga a conta numa transação só: falhando qualquer parte (faltou item, não coube), nada muda.
    #[allow(clippy::too_many_arguments)]
    pub fn pay(&self, host: &mut dyn ServerHost, ids: &mut Ids, player: PlayerRef, vault: &mut Vault, cells: &[ItemPlace], made: &RecipeMatch, dest: &Dest) -> bool {
        vault
            .run(host, ids, |vault, host, tx, ids| {
                for (id, n) in &self.take {
                    if vault.take(host, tx, *id, *n) != *n {
                        return Err(());
                    }
                }
                for (cell, n) in cells.iter().zip(self.own).filter(|(_, n)| *n > 0) {
                    let res = cell.stack(host).map(|s| ItemResource::of(&s)).ok_or(())?;
                    if cell.extract(host, tx, &res, n) != n {
                        return Err(());
                    }
                }
                let all = made.output.count() * self.times;
                match dest {
                    Dest::Bag => give_many(host, tx, player, &made.output, all)?,
                    Dest::Place(place) => {
                        if place.insert(host, tx, &ItemResource::of(&made.output), all) != all {
                            return Err(());
                        }
                    }
                }
                // Volta para os baús, ou para o jogador sem espaço lá.
                for (item, n) in &self.back {
                    let left = n - vault.put(host, tx, ids, item, *n);
                    give_many(host, tx, player, item, left)?;
                }
                Ok(())
            })
            .is_some()
    }
}

fn give_many(host: &mut dyn ServerHost, tx: &Transaction, player: PlayerRef, item: &ItemStack, mut n: u32) -> Result<(), ()> {
    let max = max_stack(&*host, item);
    while n > 0 {
        let stack = ItemResource::of(item).to_stack(n.min(max)).ok_or(())?;
        give(host, tx, player, &stack)?;
        n -= stack.count();
    }
    Ok(())
}
