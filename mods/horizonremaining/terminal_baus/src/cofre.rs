//! Os baús ligados vistos como um cofre só. Uma volta por todos os espaços anota onde está cada item, e daí em diante
//! tirar e guardar vai direto no espaço certo, sem procurar de novo.
use std::collections::HashMap;

use mod_api::{HostTransaction, ItemResource, ItemStack, LevelRef, ServerHost, Transaction};

use crate::receitas::{Ids, Line, Stock, id_with};
use crate::rede::{Handler, handler};

/// Um espaço: qual baú e qual lugar nele.
type Spot = (usize, usize);

pub struct Vault {
    level: LevelRef,
    chests: Vec<([i32; 3], Handler)>,
    /// O total de cada item. Acompanha tudo que entra e sai por aqui.
    pub stock: Stock,
    at: HashMap<i64, Vec<Spot>>,
    /// Os espaços vazios, o primeiro do primeiro baú por último, que é de onde se tira.
    empty: Vec<Spot>,
}

impl Vault {
    pub fn open(host: &mut dyn ServerHost, ids: &mut Ids, level: LevelRef, net: &[[i32; 3]]) -> Self {
        let chests = net.iter().filter_map(|p| Some((*p, handler(host, level, *p)?))).collect();
        let mut v = Vault { level, chests, stock: Stock::new(), at: HashMap::new(), empty: Vec::new() };
        v.scan(host, ids);
        v
    }

    fn scan(&mut self, host: &mut dyn ServerHost, ids: &mut Ids) {
        self.stock.clear();
        self.at.clear();
        self.empty.clear();
        for (c, (_, h)) in self.chests.iter().enumerate() {
            for s in 0..h.size(host) {
                let amount = h.amount(host, s);
                let Some(sample) = h.resource(host, s).and_then(|r| r.to_stack(1)).filter(|_| amount > 0) else {
                    self.empty.push((c, s));
                    continue;
                };
                let id = id_with(ids, &*host, &sample);
                self.at.entry(id).or_default().push((c, s));
                self.stock.entry(id).or_insert(Line { sample, total: 0 }).total += u64::from(amount);
            }
        }
        self.empty.reverse();
    }

    /// Faz `f` numa transação só. Dando errado, nada muda, e as anotações são refeitas.
    pub fn run<T>(
        &mut self,
        host: &mut dyn ServerHost,
        ids: &mut Ids,
        f: impl FnOnce(&mut Self, &mut dyn ServerHost, &Transaction, &mut Ids) -> Result<T, ()>,
    ) -> Option<T> {
        let done = host.transaction(|host, tx| f(self, host, tx, ids));
        if done.is_err() {
            let net: Vec<_> = self.chests.iter().map(|(p, _)| *p).collect();
            *self = Vault::open(host, ids, self.level, &net);
        }
        done.ok()
    }

    /// Tira até `amount` do item.
    pub fn take(&mut self, host: &mut dyn ServerHost, tx: &Transaction, id: i64, amount: u32) -> u32 {
        let (Some(spots), Some(line)) = (self.at.get_mut(&id), self.stock.get_mut(&id)) else { return 0 };
        let res = ItemResource::of(&line.sample);
        let mut got = 0;
        for i in (0..spots.len()).rev() {
            if got >= amount {
                break;
            }
            let (c, s) = spots[i];
            let h = &self.chests[c].1;
            got += h.extract(host, tx, s, &res, amount - got);
            if h.amount(host, s) == 0 {
                spots.remove(i);
                self.empty.push((c, s));
            }
        }
        line.total = line.total.saturating_sub(u64::from(got));
        if line.total == 0 {
            self.stock.remove(&id);
            self.at.remove(&id);
        }
        got
    }

    /// Guarda até `amount`: primeiro completa pilhas do mesmo item, depois usa espaço vazio.
    pub fn put(&mut self, host: &mut dyn ServerHost, tx: &Transaction, ids: &mut Ids, item: &ItemStack, amount: u32) -> u32 {
        let res = ItemResource::of(item);
        let Some(sample) = res.to_stack(1) else { return 0 };
        let id = id_with(ids, &*host, &sample);
        let spots = self.at.entry(id).or_default();
        let mut went = 0;
        for (c, s) in spots.iter().rev() {
            if went >= amount {
                break;
            }
            went += self.chests[*c].1.insert(host, tx, *s, &res, amount - went);
        }
        // Um espaço vazio pode não aceitar o item (caixa de shulker dentro de caixa de shulker): fica para outro.
        let mut i = self.empty.len();
        while went < amount && i > 0 {
            i -= 1;
            let (c, s) = self.empty[i];
            let n = self.chests[c].1.insert(host, tx, s, &res, amount - went);
            if n > 0 {
                went += n;
                self.empty.remove(i);
                spots.push((c, s));
            }
        }
        if spots.is_empty() {
            self.at.remove(&id);
        }
        if went > 0 {
            self.stock.entry(id).or_insert(Line { sample, total: 0 }).total += u64::from(went);
        }
        went
    }

    /// Os baús que têm o item.
    pub fn chests_with(&self, id: i64) -> Vec<[i32; 3]> {
        let mut out: Vec<_> = self.at.get(&id).into_iter().flatten().map(|(c, _)| self.chests[*c].0).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}
