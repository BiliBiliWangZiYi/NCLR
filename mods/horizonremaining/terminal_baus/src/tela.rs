//! O painel, no cliente. Só desenha e pede: quem mexe em item é o servidor, e o inventário, a grade e o cursor são os
//! do próprio jogo. O arranjo (tamanho, lugar, o que fica
//! onde, cores) é do jogador, em `visual.rs`.
use std::collections::HashMap;

use mod_api::{
    ClientHost, CursorShape, DragKind, DrawContext, ItemResource, ItemStack, MenuClick, MouseButton, SwapWith, Text, text::TextStyle,
};

use crate::visual::{
    DOCKS, Dock, GLASS, GRIP, ICONS, Layout, Look, MODES, Mode, OPTION_H, PAD, PAINTS, PRESETS, Paint, Rect, TOOL_LIST, Tool,
    UNITS, inside,
};
use crate::livro::{self, Livro, On};
use crate::{Ask, State, To, jogo};

const MAX_SEARCH: usize = 48;
const WHITE: u32 = 0xFFFFFFFF;
const RED: u32 = 0xFFFF6B5E;
const GRAY: u32 = 0xFFAAAAAA;

/// Um item pronto para desenhar.
#[derive(Clone)]
pub struct Shown {
    pub id: i64,
    pub stack: ItemStack,
    pub name: String,
    /// Nome no idioma do jogador e id, minúsculos e sem acento.
    pub find: String,
    pub space: String,
    pub total: i64,
    /// Na lista "dá para fazer": a receita.
    pub recipe: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Shelf(usize),
    Cell(usize),
    Result,
    Clear,
    Slot(usize),
    /// O botão do livro, e o livro.
    BookButton,
    Book(On),
    Tap(usize),
    Search,
    Bar,
    Grip,
    Edge([bool; 3]),
    /// Uma escolha nas opções: a linha e qual delas.
    Pick(usize, usize),
    /// O quadro das opções, fora das escolhas, e o X dele.
    Board,
    Shut,
}

/// O que o botão esquerdo está arrastando.
#[derive(Clone, Copy, Debug)]
enum Pull {
    /// O painel, preso no ponto dele em que foi pego.
    Move([f32; 2]),
    /// O quadro das opções, do mesmo jeito.
    Board([f32; 2]),
    /// Bordas: quais, onde o ponteiro começou, o tamanho dos itens e o painel de então.
    Size([bool; 3], [f32; 2], [f32; 2], Rect),
    Bar,
}

/// O que uma tecla faz no espaço que está sob o ponteiro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum KeyAct {
    Hotbar(u8),
    Offhand,
    Drop,
}

impl KeyAct {
    /// Pelo nome do controle do jogo.
    pub fn of(id: &str) -> Option<Self> {
        match id {
            "key.swapOffhand" => Some(Self::Offhand),
            "key.drop" => Some(Self::Drop),
            _ => id.strip_prefix("key.hotbar.")?.parse().ok().filter(|n| (1..=9).contains(n)).map(|n: u8| Self::Hotbar(n - 1)),
        }
    }
}

/// O espaço `slot` do inventário (0 a 8 é a barra) na ordem do menu: a grade, o resultado, o inventário e a barra.
pub fn menu_slot(slot: usize) -> usize {
    if slot < 9 { slot + 37 } else { slot + 1 }
}

/// Dois cliques em menos disto juntam o item todo, como no jogo.
const TWICE: f64 = 0.25;

/// O cursor cheio, com o botão apertado, passando pelos espaços.
#[derive(Clone, Debug)]
struct Spread {
    right: bool,
    slots: Vec<usize>,
}

/// As linhas do quadro das opções.
const OPTIONS: [&str; 11] =
    ["Modelo", "Itens", "Tamanho", "Craft", "Inventário", "Espaços", "Cor", "Fundo", "Números", "Quadros", "Dicas"];

#[derive(Default)]
pub struct Ui {
    /// O menu do Terminal está na tela.
    pub shown: bool,
    pub close: bool,
    pub asks: Vec<Ask>,
    /// Os cliques nos espaços de verdade, para o jogo.
    pub clicks: Vec<MenuClick>,
    pub look: Look,
    /// O arranjo guardado já foi lido, e mudou desde então.
    loaded: bool,
    dirty: bool,
    pub options: bool,
    /// Para onde o jogador arrastou o quadro das opções.
    board_at: Option<[f32; 2]>,
    pull: Option<Pull>,
    spread: Option<Spread>,
    /// O último espaço clicado, com que botão e quando; e se o clique de agora é o segundo seguido.
    last: Option<(usize, i32, f64)>,
    twice: bool,
    size: [f32; 2],
    mouse: [f32; 2],
    handheld: bool,
    chests: i32,
    items: Vec<Shown>,
    /// Itens que acabaram nos baús com a tela aberta: se voltarem, já estão lidos.
    gone: HashMap<i64, Shown>,
    possible: Vec<Shown>,
    /// Quantas vezes dá para fazer o que está na grade.
    times: i64,
    /// O que o jogo mostra nos espaços de verdade.
    seen: Option<jogo::Seen>,
    /// Os lugares, em `items` ou `possible`, do que passa na busca, na ordem.
    view: Vec<usize>,
    search: String,
    /// A busca está escolhida: as letras vão para ela.
    typing: bool,
    making: bool,
    row: usize,
    book: Livro,
}

/// Minúsculas e sem acento: "Poção" acha "pocao".
pub fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'î' | 'ì' | 'ï' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' | 'ö' => 'o',
            'ú' | 'û' | 'ù' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// O total que cabe num espaço: 999, 1.2K, 12K, 3.4M.
pub fn short(n: i64) -> String {
    for (unit, name) in [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")] {
        if n >= unit {
            let whole = n / unit;
            let tenth = n % unit * 10 / unit;
            return if whole < 10 && tenth > 0 { format!("{whole}.{tenth}{name}") } else { format!("{whole}{name}") };
        }
    }
    n.to_string()
}

/// 1234567 vira 1.234.567.
pub fn grouped(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn read(host: &dyn ClientHost, text: &str, id: i64, total: i64, recipe: Option<String>) -> Option<Shown> {
    let (stack, name) = jogo::read_item(host, text)?;
    let full = stack.item().id(host);
    let (space, path) = full.split_once(':').unwrap_or(("minecraft", &full));
    let find = format!("{} {}", plain(&name), path.replace('_', " "));
    Some(Shown { id, space: space.to_string(), find, name, stack, total, recipe })
}

impl Ui {
    /// O estado novo do servidor.
    pub fn receive(&mut self, host: &dyn ClientHost, s: State) {
        self.handheld = s.handheld;
        self.chests = s.chests;
        self.times = s.times;
        let mut lists = false;
        if !s.items.is_empty() {
            lists = true;
            let mut place: HashMap<i64, usize> = self.items.iter().enumerate().map(|(k, i)| (i.id, k)).collect();
            for i in &s.items {
                match place.get(&i.id) {
                    Some(k) => self.items[*k].total = i.total,
                    // Sumiu e voltou: o cliente já leu este item uma vez.
                    None if i.item.is_empty() => {
                        if let Some(mut old) = self.gone.remove(&i.id) {
                            old.total = i.total;
                            place.insert(i.id, self.items.len());
                            self.items.push(old);
                        }
                    }
                    None => {
                        if let Some(new) = read(host, &i.item, i.id, i.total, None) {
                            place.insert(i.id, self.items.len());
                            self.items.push(new);
                        }
                    }
                }
            }
            let (kept, gone) = std::mem::take(&mut self.items).into_iter().partition(|i| i.total > 0);
            self.items = kept;
            let gone: Vec<Shown> = gone;
            self.gone.extend(gone.into_iter().map(|i| (i.id, i)));
        }
        if s.first && self.look.book {
            self.asks.push(Ask::Book { open: true });
        }
        if let Some(entries) = &s.book {
            self.book.receive(host, entries);
        }
        if let Some(can) = &s.can {
            self.book.can(can);
        }
        if let Some(ghost) = &s.ghost {
            self.book.show_ghost(host, ghost);
        }
        if let Some(possible) = &s.possible {
            lists = true;
            let mut old: HashMap<String, Shown> =
                std::mem::take(&mut self.possible).into_iter().filter_map(|i| Some((i.recipe.clone()?, i))).collect();
            self.possible = possible
                .iter()
                .filter_map(|p| old.remove(&p.recipe).or_else(|| read(host, &p.item, 0, 0, Some(p.recipe.clone()))))
                .collect();
        }
        if lists {
            self.refresh();
        }
    }

    /// Tela nova. O arranjo do jogador fica.
    pub fn reset(&mut self) {
        let book = Livro::new(self.look.only);
        *self = Ui { book, look: std::mem::take(&mut self.look), loaded: self.loaded, dirty: self.dirty, size: self.size, ..Ui::default() };
    }

    /// O arranjo guardado da outra vez.
    pub fn load(&mut self, host: &dyn ClientHost) {
        if !std::mem::replace(&mut self.loaded, true) {
            self.look = jogo::load_look(host).map(|t| Look::from_text(&t)).unwrap_or_default();
            self.book = Livro::new(self.look.only);
        }
    }

    pub fn tick(&mut self, host: &dyn ClientHost) {
        if self.dirty && self.pull.is_none() {
            self.dirty = false;
            jogo::save_look(host, &self.look.to_text());
        }
        self.look_at(host);
        let now = self.seen.is_some();
        // Fechada com Esc, com E ou pelo jogo: o que era desta abertura vai embora.
        if self.shown && !now {
            self.reset();
        }
        self.shown = now;
    }

    /// O que está no cursor, na grade e no resultado neste instante.
    pub fn look_at(&mut self, host: &dyn ClientHost) {
        self.seen = jogo::seen(host);
    }
    fn holding(&self) -> bool {
        self.seen.as_ref().is_some_and(|s| s.held.is_some())
    }

    fn layout(&self) -> Layout {
        let mut l = Layout::new(&self.look, self.size);
        if self.look.book && l.craft.is_some() {
            l = l.beside_book(self.size);
        }
        if self.options { l.beside_options(self.size) } else { l }
    }

    /// O canto do livro, se ele está à vista. Sem a grade não há onde montar, e ele some junto.
    fn book_at(&self, l: &Layout) -> Option<[f32; 2]> {
        (self.look.book && l.craft.is_some()).then(|| l.book(self.size))
    }

    fn list(&self) -> &[Shown] {
        if self.making { &self.possible } else { &self.items }
    }
    /// O item no espaço `i` da tela.
    fn at(&self, cols: usize, i: usize) -> Option<&Shown> {
        self.view.get(self.row * cols + i).and_then(|k| self.list().get(*k))
    }

    /// A lista com a busca e a ordem de agora.
    fn refresh(&mut self) {
        let from = self.list();
        let search = plain(self.search.trim());
        let words: Vec<&str> = search.split_whitespace().collect();
        let fits = |i: &Shown| {
            words.iter().all(|w| match w.strip_prefix('@') {
                Some(m) => i.space.contains(m),
                None => i.find.contains(w),
            })
        };
        let mut view: Vec<usize> = (0..from.len()).filter(|k| fits(&from[*k])).collect();
        view.sort_by(|a, b| {
            let (a, b) = (&from[*a], &from[*b]);
            let first = match self.look.sort {
                0 => b.total.cmp(&a.total),
                2 => a.space.cmp(&b.space),
                _ => std::cmp::Ordering::Equal,
            };
            first.then_with(|| a.find.cmp(&b.find)).then_with(|| a.id.cmp(&b.id))
        });
        if self.look.backwards {
            view.reverse();
        }
        self.view = view;
        self.clamp();
    }

    fn last_row(&self, l: &Layout) -> usize {
        self.view.len().div_ceil(l.cols).saturating_sub(l.rows)
    }
    fn clamp(&mut self) {
        self.row = self.row.min(self.last_row(&self.layout()));
    }

    /// O arranjo mudou: guarda depois, e a linha de cima continua sendo a mesma.
    fn changed(&mut self, cols_before: usize) {
        self.dirty = true;
        self.row = self.row * cols_before / self.layout().cols;
        self.clamp();
    }

    /// A roda. Com Ctrl, muda o tamanho dos itens; com Shift em cima deles, guarda um do cursor ou pega mais um.
    pub fn scroll(&mut self, at: [f32; 2], by: f64, ctrl: bool, shift: bool) {
        let l = self.layout();
        let hit = self.hit(&l, at);
        if let Some(Hit::Book(_)) = hit {
            self.book.turn(if by > 0.0 { -1 } else { 1 });
        } else if ctrl {
            self.look.icon = if by > 0.0 { (self.look.icon + 1).min(ICONS.len() - 1) } else { self.look.icon.saturating_sub(1) };
            self.changed(l.cols);
        } else if let (true, false, Some(Hit::Shelf(i))) = (shift, self.making, hit) {
            let id = self.at(l.cols, i).map(|i| i.id);
            self.asks.push(Ask::Roll { id, put: by > 0.0 });
        } else if !(matches!(hit, Some(Hit::Slot(_) | Hit::Cell(_))) || self.options && inside(self.board(&l), at)) {
            self.row = if by > 0.0 { self.row.saturating_sub(1) } else { (self.row + 1).min(self.last_row(&l)) };
        }
    }

    /// Uma letra. `false` deixa para o jogo.
    pub fn typed(&mut self, c: char) -> bool {
        if self.book.typing {
            self.book.typed(c);
            return true;
        }
        if !self.typing {
            return false;
        }
        if !c.is_control() && self.search.chars().count() < MAX_SEARCH {
            self.search.push(c);
            self.row = 0;
            self.refresh();
        }
        true
    }

    /// Uma tecla. `false` deixa para o jogo.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "escape" if self.options => {
                self.options = false;
                return true;
            }
            "escape" => return false,
            "backspace" | "delete" if self.book.typing => {
                self.book.erase(key == "delete");
                return true;
            }
            "enter" if self.book.typing => {
                self.book.typing = false;
                return true;
            }
            _ if self.book.typing => return key == "space" || key.chars().count() == 1,
            "home" => self.row = 0,
            "end" => self.row = usize::MAX / 2,
            "page.up" => self.row = self.row.saturating_sub(self.layout().rows),
            "page.down" => self.row += self.layout().rows,
            "backspace" if self.typing => {
                self.search.pop();
            }
            "delete" if self.typing => self.search.clear(),
            "enter" if self.typing => self.typing = false,
            _ if !self.typing => return false,
            _ => return key == "space" || key.chars().count() == 1,
        }
        self.refresh();
        true
    }

    /// 1 a 9, F e Q em cima de um espaço, como em qualquer inventário. `false` se não há o que fazer.
    pub fn slot_key(&mut self, act: KeyAct, ctrl: bool) -> bool {
        let Some(slot) = self.hit(&self.layout(), self.mouse).and_then(real).filter(|_| !self.typing && !self.book.typing) else { return false };
        if !self.holding() {
            self.clicks.push(match act {
                KeyAct::Hotbar(n) => MenuClick::Swap { slot, with: SwapWith::Hotbar(n) },
                KeyAct::Offhand => MenuClick::Swap { slot, with: SwapWith::Offhand },
                KeyAct::Drop => MenuClick::Throw { slot, whole_stack: ctrl },
            });
        }
        true
    }

    fn board(&self, l: &Layout) -> Rect {
        let b = l.options(self.size, OPTIONS.len());
        match self.board_at {
            Some(at) => [at[0].clamp(0.0, (self.size[0] - b[2]).max(0.0)), at[1].clamp(0.0, (self.size[1] - b[3]).max(0.0)), b[2], b[3]],
            None => b,
        }
    }

    fn hit(&self, l: &Layout, p: [f32; 2]) -> Option<Hit> {
        if self.options {
            let b = self.board(l);
            if inside(b, p) {
                for row in 0..OPTIONS.len() {
                    if let Some(n) = (0..choices(row)).find(|n| inside(choice(b, row, *n), p)) {
                        return Some(Hit::Pick(row, n));
                    }
                }
                return Some(if inside(shut(b), p) { Hit::Shut } else { Hit::Board });
            }
        }
        if let Some(on) = self.book_at(l).and_then(|at| self.book.hit(at, p)) {
            return Some(Hit::Book(on));
        }
        if let Some(e) = l.edges(p) {
            return Some(Hit::Edge(e));
        }
        if !inside(l.panel, p) {
            return None;
        }
        let on = |r: Option<Rect>| r.is_some_and(|r| inside(r, p));
        if inside(l.items, p) {
            return (0..l.rows * l.cols).find(|i| inside(l.item(*i), p)).map(Hit::Shelf);
        }
        (0..TOOL_LIST.len())
            .find(|b| inside(l.tool(*b), p))
            .map(Hit::Tap)
            .or_else(|| inside(l.grip(), p).then_some(Hit::Grip))
            .or_else(|| inside(l.search(), p).then_some(Hit::Search))
            .or_else(|| inside(l.bar(), p).then_some(Hit::Bar))
            .or_else(|| (0..9).find(|k| on(l.cell(*k))).map(Hit::Cell))
            .or_else(|| (0..36).find(|s| on(l.slot(*s))).map(Hit::Slot))
            .or_else(|| on(l.result()).then_some(Hit::Result))
            .or_else(|| on(l.clear()).then_some(Hit::Clear))
            .or_else(|| on(l.book_button()).then_some(Hit::BookButton))
    }

    /// O ponteiro andou até aqui. O que ficou no caminho conta, por mais rápido que ele tenha passado.
    pub fn point(&mut self, host: &dyn ClientHost, to: [f32; 2]) {
        self.look_at(host);
        let from = std::mem::replace(&mut self.mouse, to);
        if self.spread.is_none() {
            return;
        }
        let Some(held) = self.seen.as_ref().and_then(|s| s.held.clone()) else { return self.spread = None };
        let l = self.layout();
        let steps = ((to[0] - from[0]).hypot(to[1] - from[1]) / 4.0).ceil().max(1.0);
        for i in 1..=steps as usize {
            let part = i as f32 / steps;
            let at = [from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part];
            let (Some(slot), Some(s)) = (self.hit(&l, at).and_then(real), &mut self.spread) else { continue };
            if !s.slots.contains(&slot) && s.slots.len() < held.count() as usize && jogo::takes(host, slot, &held) {
                s.slots.push(slot);
            }
        }
    }

    /// Um clique num espaço de verdade, como o jogo faz: de mão vazia pega já; de mão cheia, só ao soltar o botão, para
    /// dar tempo de espalhar.
    fn press_slot(&mut self, host: &dyn ClientHost, slot: usize, button: i32) {
        let now = jogo::now();
        let before = self.last.replace((slot, button, now));
        self.twice = before.is_some_and(|(s, b, t)| (s, b) == (slot, button) && now - t < TWICE);
        match (button, self.holding()) {
            (2, _) => self.clicks.push(MenuClick::Clone { slot }),
            (_, false) => self.clicks.push(MenuClick::Pickup { slot: Some(slot), button: side(button == 1) }),
            _ => {
                self.spread = Some(Spread { right: button == 1, slots: Vec::new() });
                self.point(host, self.mouse);
            }
        }
    }

    /// Um botão do mouse.
    pub fn press(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32, shift: bool) {
        self.point(host, at);
        // O outro botão no meio do caminho desiste de espalhar, como no jogo.
        if self.spread.take().is_some() {
            return;
        }
        self.twice = false;
        let l = self.layout();
        let (left, right, middle) = (button == 0, button == 1, button == 2);
        let hit = self.hit(&l, at);
        self.typing = hit == Some(Hit::Search);
        self.book.typing = hit == Some(Hit::Book(On::Find));
        // Mexeu na grade: a receita apagada sai, como no jogo.
        if matches!(hit, Some(Hit::Cell(_) | Hit::Clear)) {
            self.book.drop_ghost();
        }
        if let Some(slot) = hit.and_then(real).filter(|_| !shift && (0..3).contains(&button)) {
            return self.press_slot(host, slot, button);
        }
        match hit {
            Some(Hit::Pick(row, n)) if left => self.pick(&l, row, n),
            Some(Hit::Board) if left => {
                let b = self.board(&l);
                self.pull = Some(Pull::Board([at[0] - b[0], at[1] - b[1]]));
            }
            Some(Hit::Shut) => self.options = false,
            Some(Hit::Pick(..) | Hit::Board) => {}
            Some(Hit::Edge(e)) if left => self.pull = Some(Pull::Size(e, at, [l.items[2], l.items[3]], l.panel)),
            Some(Hit::Grip) if left => self.pull = Some(Pull::Move([at[0] - l.panel[0], at[1] - l.panel[1]])),
            Some(Hit::Grip) if right => {
                self.look.at = [0.5, 0.5];
                self.dirty = true;
            }
            Some(Hit::Bar) if left => {
                self.pull = Some(Pull::Bar);
                self.drag(at);
            }
            Some(Hit::Shelf(i)) => match self.at(l.cols, i).map(|i| (i.id, i.recipe.clone())) {
                Some((id, None)) if middle => {
                    self.asks.push(Ask::Where { id });
                    self.close = true;
                }
                Some((_, Some(recipe))) if !self.holding() && !middle => {
                    self.book.drop_ghost();
                    self.asks.push(Ask::Lay { recipe, all: shift });
                }
                item if left || right => {
                    // Na lista do que dá para fazer não há item da rede para pegar: só guardar o do cursor.
                    let id = item.filter(|(_, recipe)| recipe.is_none()).map(|(id, _)| id);
                    if id.is_some() || self.holding() {
                        self.asks.push(Ask::Shelf { id, right, shift });
                    }
                }
                _ => {}
            },
            Some(Hit::Cell(k)) if left || right => self.asks.push(Ask::StoreCell { cell: k as u8 }),
            Some(Hit::Slot(s)) if left || right => self.asks.push(Ask::Store { slot: s as u8 }),
            Some(Hit::Result) if left || right => {
                self.asks.push(Ask::Craft { to: if shift { To::Bag } else if right { To::HandPile } else { To::Hand } });
            }
            Some(Hit::Clear) => self.asks.push(Ask::Clear),
            Some(Hit::BookButton) => {
                self.look.book = !self.look.book;
                self.dirty = true;
                self.book = Livro::new(self.look.only);
                self.asks.push(Ask::Book { open: self.look.book });
            }
            Some(Hit::Book(on)) if left || right => {
                if let Some(recipe) = self.book.press(on, right, at, self.size) {
                    self.asks.push(Ask::Lay { recipe, all: shift });
                }
                if self.book.only() != self.look.only {
                    self.look.only = self.book.only();
                    self.dirty = true;
                }
            }
            Some(Hit::Tap(b)) => match TOOL_LIST[b] {
                Tool::Sort => {
                    if right {
                        self.look.backwards = !self.look.backwards;
                    } else {
                        self.look.sort = (self.look.sort + 1) % 3;
                    }
                    self.dirty = true;
                    self.refresh();
                }
                Tool::Making => {
                    self.making = !self.making;
                    self.row = 0;
                    self.asks.push(Ask::WantPossible { on: self.making });
                    self.refresh();
                }
                Tool::StoreAll => self.asks.push(Ask::StoreAll),
                Tool::Options => {
                    self.options = !self.options;
                    self.board_at = None;
                }
            },
            Some(Hit::Search) if right => {
                self.search.clear();
                self.refresh();
            }
            // Fora do painel, solta no chão, como fora de um baú.
            None if (left || right) && self.holding() => self.clicks.push(MenuClick::Pickup { slot: None, button: side(right) }),
            _ => {}
        }
    }

    /// Soltou o botão com o cursor cheio: vários espaços dividem; um só recebe ou troca.
    fn release_slot(&mut self, Spread { right, slots }: Spread) {
        let l = self.layout();
        let under = self.hit(&l, self.mouse);
        let pickup = |slot| MenuClick::Pickup { slot, button: side(right) };
        match (&slots[..], under) {
            ([_, _, ..], _) => self.clicks.push(MenuClick::Drag { kind: if right { DragKind::One } else { DragKind::Split }, slots }),
            ([slot], _) => self.clicks.push(pickup(Some(*slot))),
            // Arrastado até a rede: guarda.
            (_, Some(Hit::Shelf(_))) => self.asks.push(Ask::Shelf { id: None, right, shift: false }),
            (_, None) => self.clicks.push(pickup(None)),
            (_, Some(hit)) => self.clicks.extend(real(hit).map(|slot| pickup(Some(slot)))),
        }
    }

    /// Soltou o botão.
    pub fn release(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32) {
        self.point(host, at);
        let spread = self.spread.take_if(|s| s.right == (button == 1) && button < 2);
        let under = self.hit(&self.layout(), at).and_then(real);
        if let Some((slot, ..)) = self.last.take_if(|l| self.twice && button == 0 && under == Some(l.0)) {
            self.twice = false;
            self.clicks.push(MenuClick::PickupAll { slot });
        } else if let Some(s) = spread {
            self.release_slot(s);
        }
        if button != 0 {
            return;
        }
        if let Some(Pull::Size([l, r, low], ..)) = self.pull.take() {
            // Fica o tamanho que coube, não o quanto o ponteiro andou.
            let now = self.layout();
            if l || r {
                self.look.size[0] = now.items[2];
            }
            if low {
                self.look.size[1] = now.items[3];
            }
        }
    }

    /// Leva o que está sendo arrastado até o ponteiro.
    fn drag(&mut self, to: [f32; 2]) {
        let Some(pull) = self.pull else { return };
        if let Pull::Board(grab) = pull {
            self.board_at = Some([(to[0] - grab[0]).round(), (to[1] - grab[1]).round()]);
            return;
        }
        let before = self.layout();
        if let Pull::Bar = pull {
            let b = before.bar();
            let part = ((to[1] - b[1]) / b[3]).clamp(0.0, 1.0);
            self.row = (part * self.last_row(&before) as f32).round() as usize;
            return;
        }
        let corner = match pull {
            Pull::Size([l, r, low], from, size, panel) => {
                let by = [to[0] - from[0], to[1] - from[1]];
                if l || r {
                    self.look.size[0] = (size[0] + if l { -by[0] } else { by[0] }).max(24.0);
                }
                if low {
                    self.look.size[1] = (size[1] + by[1] + before.cell_h / 2.0).max(before.cell_h);
                }
                // O lado oposto ao arrastado não sai do lugar.
                [if l { panel[0] + panel[2] - self.layout().panel[2] } else { panel[0] }, panel[1]]
            }
            Pull::Move(grab) => [to[0] - grab[0], to[1] - grab[1]],
            Pull::Bar | Pull::Board(_) => return,
        };
        let now = self.layout().panel;
        for i in 0..2 {
            let free = self.size[i] - now[i + 2];
            self.look.at[i] = if free > 0.0 { (corner[i] / free).clamp(0.0, 1.0) } else { 0.5 };
        }
        self.changed(before.cols);
    }

    /// Qual escolha vale agora em cada linha das opções.
    fn picked(&self, row: usize) -> Option<usize> {
        let k = &self.look;
        let dock = |d: Dock| DOCKS.iter().position(|x| *x == d);
        match row {
            0 => (0..PRESETS.len()).find(|n| {
                let mut p = k.clone();
                p.preset(*n);
                p.at = k.at;
                p == *k
            }),
            1 => MODES.iter().position(|m| *m == k.mode),
            2 => Some(k.icon),
            3 => dock(k.craft),
            4 => dock(k.bag),
            5 => Some(k.unit),
            6 => Some(k.theme),
            7 => Some(k.glass),
            8 => Some(k.count),
            9 => Some(usize::from(!k.frames)),
            _ => Some(usize::from(!k.hints)),
        }
    }

    fn pick(&mut self, l: &Layout, row: usize, n: usize) {
        let k = &mut self.look;
        match row {
            0 => k.preset(n),
            1 => k.mode = MODES[n],
            2 => k.icon = n,
            3 => k.craft = DOCKS[n],
            4 => k.bag = DOCKS[n],
            5 => k.unit = n,
            6 => k.theme = n,
            7 => k.glass = n,
            8 => k.count = n,
            9 => k.frames = n == 0,
            _ => k.hints = n == 0,
        }
        self.changed(l.cols);
    }

    fn paint(&self) -> &'static Paint {
        &PAINTS[self.look.theme]
    }

    pub fn draw(&mut self, host: &dyn ClientHost, d: &mut dyn DrawContext, mouse: [f32; 2]) {
        let size = d.size();
        if size != self.size {
            self.size = size;
            self.clamp();
        }
        self.point(host, mouse);
        self.drag(mouse);
        let (l, p) = (self.layout(), self.paint());
        // O que o ponteiro toca; arrastando, nada acende no caminho.
        let hit = if self.pull.is_some() { None } else { self.hit(&l, self.mouse) };
        // A letra pequena só fica nítida em tamanhos que caem certo nos pontos da janela.
        let step = jogo::gui_scale(host) as f32;
        let snap = |s: f32| (s * step).round().max(1.0) / step;

        if !jogo::DRAWS_HELD {
            d.fill([0.0, 0.0, size[0], size[1]], 0x70080A10);
        }
        self.draw_frame(d, &l, p);
        self.draw_tools(d, &l, p, hit);
        self.draw_items(d, &l, p, hit, &snap);
        self.draw_bar(d, &l, p);
        self.draw_craft(d, &l, p, &snap);
        for s in 0..36 {
            let Some(r) = l.slot(s) else { break };
            slot(d, p, r);
        }
        self.draw_real(host, d, &l, p, hit);

        let edges = match (self.pull, hit) {
            (Some(Pull::Size(e, ..)), _) | (_, Some(Hit::Edge(e))) => Some(e),
            _ => None,
        };
        match (edges, hit) {
            (Some([false, false, _]), _) => d.request_cursor(CursorShape::ResizeNs),
            (Some([_, _, true]), _) => d.request_cursor(CursorShape::ResizeAll),
            (Some(_), _) => d.request_cursor(CursorShape::ResizeEw),
            (_, Some(Hit::Search | Hit::Book(On::Find))) => d.request_cursor(CursorShape::Ibeam),
            (_, Some(Hit::Grip | Hit::Board)) => d.request_cursor(CursorShape::ResizeAll),
            (_, Some(Hit::Tap(_) | Hit::Clear | Hit::Result | Hit::Pick(..) | Hit::Shut | Hit::BookButton)) => d.request_cursor(CursorShape::PointingHand),
            _ if matches!(self.pull, Some(Pull::Move(_) | Pull::Board(_))) => d.request_cursor(CursorShape::ResizeAll),
            _ => {}
        }
    }

    /// Por cima dos itens que o jogo desenha: as opções e a dica.
    pub fn draw_over(&mut self, host: &dyn ClientHost, d: &mut dyn DrawContext) {
        let (l, p) = (self.layout(), self.paint());
        let hit = if self.pull.is_some() { None } else { self.hit(&l, self.mouse) };
        if let Some(at) = self.book_at(&l) {
            let on = if let Some(Hit::Book(on)) = hit { Some(on) } else { None };
            self.book.draw(d, p, at, on);
        }
        if self.options {
            self.draw_options(d, &l, p, hit);
        }
        if !jogo::DRAWS_HELD {
            if let Some(held) = self.seen.as_ref().and_then(|s| s.held.as_ref()) {
                d.gui_draw_item_with(held, [self.mouse[0] - 8.0, self.mouse[1] - 8.0], None);
            }
        }
        if self.holding() {
            return;
        }
        let lines = match hit.and_then(|h| self.stack_at(h)) {
            Some(stack) => jogo::item_tip(host, stack),
            None => hit.map(|h| self.tooltip(&l, h)).unwrap_or_default(),
        };
        if !lines.is_empty() {
            let _ = d.gui_tooltip(&lines, self.mouse);
        }
    }

    /// O item do espaço de verdade sob o ponteiro.
    fn stack_at(&self, hit: Hit) -> Option<&ItemStack> {
        let seen = self.seen.as_ref()?;
        match hit {
            // Na grade vazia, o que a receita apagada quer ali.
            Hit::Cell(k) if seen.grid.iter().all(Option::is_none) => self.book.ghost(k).map(|(s, _)| s),
            Hit::Cell(k) => seen.grid[k].as_ref(),
            Hit::Result => seen.result.as_ref(),
            Hit::Slot(s) => seen.bag.get(s)?.as_ref(),
            _ => None,
        }
    }

    /// Onde fica cada espaço de verdade, na ordem do menu do jogo: a grade, o resultado, o inventário e a barra.
    /// Escondido, não tem lugar.
    pub fn places(&self) -> Vec<Option<[f32; 2]>> {
        let l = self.layout();
        let middle = |r: Rect| [r[0] + ((r[2] - 16.0) / 2.0).floor(), r[1] + ((r[3] - 16.0) / 2.0).floor()];
        let rects = (0..9).map(|k| l.cell(k)).chain([l.result()]).chain((9..36).chain(0..9).map(|s| l.slot(s)));
        rects.map(|r| r.map(middle)).collect()
    }

    fn has_result(&self) -> bool {
        self.seen.as_ref().is_some_and(|s| s.result.is_some())
    }

    /// A grade, o resultado, o inventário e a barra de verdade. O jogo não deixa a tela de um mod mover os espaços depois
    /// de aberta; por isso o painel os desenha e clica neles por conta própria, e pode mudar de lugar e de tamanho.
    fn draw_real(&self, host: &dyn ClientHost, d: &mut dyn DrawContext, l: &Layout, p: &Paint, hit: Option<Hit>) {
        let over = match hit {
            Some(Hit::Cell(k)) => l.cell(k),
            Some(Hit::Slot(s)) => l.slot(s),
            Some(Hit::Result) if self.has_result() => l.result(),
            _ => None,
        };
        if let Some(r) = over {
            glow(d, p, r);
        }
        let Some(seen) = &self.seen else { return };
        // A receita que não deu, apagada: em vermelho o que falta. Com qualquer coisa na grade, ela sai da frente.
        if seen.grid.iter().all(Option::is_none) {
            for (k, at) in self.places().into_iter().enumerate().take(10) {
                let (Some([x, y]), Some((stack, missing))) = (at, self.book.ghost(k)) else { continue };
                d.fill([x, y, 16.0, 16.0], if missing { 0x90FF2020 } else { 0x30FFFFFF });
                d.item_stack(stack, [x, y], 16.0);
                d.fill([x, y, 16.0, 16.0], if missing { 0x50FF4040 } else { 0x60808080 });
                if missing {
                    livro::draw_missing(d, [x, y]);
                }
            }
        }
        // Espalhando, cada espaço já mostra quanto vai receber.
        let spread = self.spread.as_ref().filter(|s| s.slots.len() > 1).zip(seen.held.as_ref()).map(|(s, held)| {
            let each = if s.right { 1 } else { held.count() / s.slots.len() as u32 };
            (&s.slots, held, each, jogo::most(host, held))
        });
        let stacks = seen.grid.iter().chain([&seen.result]).chain(seen.bag[9..].iter()).chain(seen.bag[..9].iter());
        for (slot, (stack, at)) in stacks.zip(self.places()).enumerate() {
            let Some([x, y]) = at else { continue };
            match &spread {
                Some((slots, held, each, most)) if slots.contains(&slot) => {
                    d.fill([x, y, 16.0, 16.0], 0x40FFFFFF);
                    let n = (stack.as_ref().map_or(0, ItemStack::count) + each).min(*most);
                    if let Some(s) = ItemResource::of(held).to_stack(n) {
                        d.gui_draw_item_with(&s, [x, y], None);
                    }
                }
                _ => {
                    if let Some(s) = stack {
                        d.gui_draw_item_with(s, [x, y], None);
                    }
                }
            }
        }
    }

    fn draw_frame(&self, d: &mut dyn DrawContext, l: &Layout, p: &Paint) {
        let see = |c: u32| (c & 0xFF_FFFF) | ((255 * GLASS[self.look.glass] / 100) << 24);
        let [x, y, w, h] = l.panel;
        // Sombra, borda de cantos cortados, corpo e faixa de cima.
        d.fill([x + 2.0, y + 2.0, w, h], 0x50000000);
        d.fill([x + 1.0, y, w - 2.0, 1.0], p.edge);
        d.fill([x + 1.0, y + h - 1.0, w - 2.0, 1.0], p.edge);
        d.fill([x, y + 1.0, 1.0, h - 2.0], p.edge);
        d.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], p.edge);
        d.fill([x + 1.0, y + 1.0, w - 2.0, GRIP - 1.0], see(p.head));
        d.fill([x + 1.0, y + GRIP, w - 2.0, h - GRIP - 1.0], see(p.panel));
        d.fill([x + 1.0, y + 1.0, w - 2.0, 1.0], p.light);
        d.fill([x + 1.0, y + GRIP - 1.0, w - 2.0, 1.0], p.accent);

        let title = if self.handheld { "Terminal de Mão" } else { "Terminal" };
        d.text(title, [x + PAD, y + 3.0], p.ink, false);
        let kinds = self.items.len();
        let info = format!("{} baú{}  {kinds} ite{}", self.chests, if self.chests == 1 { "" } else { "s" }, if kinds == 1 { "m" } else { "ns" });
        let info_w = d.text_width(&info);
        let end = x + PAD + d.text_width(title);
        if end + info_w + 16.0 < x + w - PAD {
            d.text(&info, [x + w - PAD - info_w, y + 3.0], p.soft, false);
        }
        // Os pontinhos de "arraste aqui", no meio, se houver espaço.
        let mid = (x + w / 2.0).round();
        if end + 10.0 < mid - 9.0 && mid + 19.0 < x + w - PAD - info_w {
            for i in 0..5 {
                d.fill([mid - 9.0 + 4.0 * i as f32, y + 5.0, 2.0, 1.0], p.soft);
                d.fill([mid - 9.0 + 4.0 * i as f32, y + 7.0, 2.0, 1.0], p.soft);
            }
        }
        // O canto que muda o tamanho.
        for (i, j) in [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2)] {
            d.fill([x + w - 3.0 - 2.0 * i as f32, y + h - 3.0 - 2.0 * j as f32, 1.0, 1.0], p.accent);
        }
    }

    fn draw_tools(&self, d: &mut dyn DrawContext, l: &Layout, p: &Paint, hit: Option<Hit>) {
        let r = l.search();
        let find = if self.search.is_empty() && !self.typing { p.slot_edge } else { p.accent };
        d.fill(r, find);
        d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], p.slot);
        glyph(d, &LENS, [r[0] + 4.0, r[1] + 4.0], WHITE & 0xB0FFFFFF);
        if self.search.is_empty() && !self.typing {
            let mut hint = "Buscar item".to_string();
            clip(d, &mut hint, r[2] - 20.0, 1.0);
            d.text(&hint, [r[0] + 16.0, r[1] + 4.0], WHITE & 0x80FFFFFF, false);
        } else {
            // O fim do que foi digitado, quando não cabe tudo.
            fill_text(d, format!("{}{}", self.search, if self.typing { "_" } else { "" }), [r[0] + 16.0, r[1] + 4.0], r[2] - 20.0, WHITE);
        }
        for (b, tool) in TOOL_LIST.iter().enumerate() {
            let on = matches!((tool, self.making, self.options), (Tool::Making, true, _) | (Tool::Options, _, true));
            let r = l.tool(b);
            button(d, p, r, on, hit == Some(Hit::Tap(b)));
            let art = match (tool, self.look.sort) {
                (Tool::Sort, 0) => &AMOUNT,
                (Tool::Sort, 1) => &NAME,
                (Tool::Sort, _) => &MOD,
                (Tool::Making, _) => &MAKE,
                (Tool::StoreAll, _) => &STORE,
                (Tool::Options, _) => &SLIDERS,
            };
            glyph(d, art, [r[0] + 4.0, r[1] + 4.0], if on { p.slot } else { p.ink });
            if matches!(tool, Tool::Sort) && self.look.backwards {
                d.fill([r[0] + 2.0, r[1] + 13.0, 12.0, 1.0], p.accent);
            }
        }
    }

    fn draw_items(&self, d: &mut dyn DrawContext, l: &Layout, p: &Paint, hit: Option<Hit>, snap: &dyn Fn(f32) -> f32) {
        let icon = ICONS[self.look.icon];
        let boxed = self.look.frames;
        if !boxed {
            d.fill(l.items, p.slot);
        }
        let grow = (icon / 16.0).sqrt();
        // Nos temas claros, a cor de destaque some em cima do espaço cinza.
        let bright = if p.slot & 0xFF > 0x80 { WHITE } else { p.accent };
        let scale = snap(if self.look.count == 1 { 0.95 } else { 0.6 } * grow);
        for i in 0..l.rows * l.cols {
            let r = l.item(i);
            let item = self.at(l.cols, i);
            let over = hit == Some(Hit::Shelf(i)) && item.is_some();
            match self.look.mode {
                _ if !boxed => {}
                Mode::Icons => slot(d, p, r),
                _ => {
                    d.fill([r[0], r[1], r[2] - 1.0, r[3] - 1.0], p.slot);
                    d.fill([r[0], r[1], 2.0, r[3] - 1.0], p.slot_edge);
                }
            }
            if over {
                glow(d, p, r);
            }
            let Some(item) = item else { continue };
            let label = match (&item.recipe, self.look.count) {
                (_, 2) => String::new(),
                (Some(_), _) if item.stack.count() < 2 => String::new(),
                (Some(_), _) => item.stack.count().to_string(),
                _ => short(item.total),
            };
            match self.look.mode {
                Mode::Icons => {
                    let at = [r[0] + ((r[2] - icon) / 2.0).floor(), r[1] + 1.0];
                    d.item_stack(&item.stack, at, icon);
                    if !label.is_empty() {
                        number(d, [at[0] - 1.0, r[1], icon + 2.0, r[3]], &label, WHITE, scale);
                    }
                }
                Mode::Rows => {
                    let mid = r[1] + ((r[3] - 8.0) / 2.0).floor();
                    d.item_stack(&item.stack, [r[0] + 3.0, r[1] + ((r[3] - 1.0 - icon) / 2.0).floor()], icon);
                    let w = d.text_width(&label);
                    d.text(&label, [r[0] + r[2] - 5.0 - w, mid], bright, true);
                    let mut name = item.name.clone();
                    clip(d, &mut name, r[2] - icon - w - 16.0, 1.0);
                    d.text(&name, [r[0] + icon + 7.0, mid], WHITE, true);
                }
                Mode::Cards => {
                    let at = [r[0] + ((r[2] - icon) / 2.0).floor(), r[1] + 2.0];
                    d.item_stack(&item.stack, at, icon);
                    if !label.is_empty() {
                        number(d, [r[0], r[1], r[2] - 2.0, icon + 3.0], &label, bright, snap(0.8));
                    }
                    let (mut name, s) = (item.name.clone(), snap(0.7));
                    clip(d, &mut name, r[2] - 6.0, s);
                    let w = d.text_width(&name) * s;
                    d.text_scaled(&name, [r[0] + ((r[2] - w) / 2.0), r[1] + icon + 5.0], WHITE, true, s);
                }
            }
        }
        if self.view.is_empty() {
            let lines: &[&str] = match (self.search.is_empty(), self.making, self.chests) {
                (false, ..) => &["Nada com esse nome"],
                (_, true, _) => &["Falta material", "para tudo"],
                (.., 0) => &["Nenhum baú ligado", "Use o Conector: clique no", "Terminal, depois no baú"],
                _ => &["Os baús estão vazios"],
            };
            let [x, y, w, h] = l.items;
            let top = (y + (h - 11.0 * lines.len() as f32) / 2.0).floor();
            d.fill([x, top - 4.0, w, 11.0 * lines.len() as f32 + 6.0], 0xC0101218);
            for (i, line) in lines.iter().enumerate() {
                let s = (w / (d.text_width(line) + 6.0)).min(1.0);
                d.text_scaled(line, [x + (w - d.text_width(line) * s) / 2.0, top + 11.0 * i as f32], if i == 0 { p.accent } else { WHITE }, true, s);
            }
        }
    }

    fn draw_bar(&self, d: &mut dyn DrawContext, l: &Layout, p: &Paint) {
        let [x, y, w, h] = l.bar();
        d.fill([x, y, w, h], p.slot);
        let last = self.last_row(l);
        if last > 0 {
            let tall = (h * l.rows as f32 / (last + l.rows) as f32).max(12.0).round();
            let top = y + ((h - tall) * self.row as f32 / last as f32).round();
            let on = matches!(self.pull, Some(Pull::Bar)) || inside([x, y, w, h], self.mouse);
            d.fill([x + 1.0, top, w - 2.0, tall], if on { p.accent } else { p.light });
        }
    }

    fn draw_craft(&self, d: &mut dyn DrawContext, l: &Layout, p: &Paint, snap: &dyn Fn(f32) -> f32) {
        let (Some(area), Some(r), Some(c)) = (l.craft, l.result(), l.clear()) else { return };
        for k in 0..9 {
            if let Some(r) = l.cell(k) {
                slot(d, p, r);
            }
        }
        if self.seen.as_ref().is_some_and(|s| s.grid.iter().any(Option::is_some)) {
            button(d, p, c, false, inside(c, self.mouse));
            cross(d, c, RED);
        }
        // A seta, para o lado ou para baixo.
        let ready = if self.has_result() { p.accent } else { p.slot_edge };
        if l.craft_tall {
            let x = area[0] + (area[2] / 2.0).floor();
            let y = r[1] - 11.0;
            d.fill([x - 1.0, y, 3.0, 4.0], ready);
            (0..4).for_each(|i| d.fill([x - 3.0 + i as f32, y + 4.0 + i as f32, 7.0 - 2.0 * i as f32, 1.0], ready));
        } else {
            let x = area[0] + 3.0 * l.unit + 6.0;
            let y = r[1] + (r[3] / 2.0).floor();
            d.fill([x, y - 1.0, 9.0, 3.0], ready);
            (0..5).for_each(|i| d.fill([x + 9.0 + i as f32, y - 4.0 + i as f32, 1.0, 9.0 - 2.0 * i as f32], ready));
        }
        d.fill(r, ready);
        d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], p.slot);
        if let Some(b) = l.book_button() {
            livro::draw_button(d, p, b, inside(b, self.mouse) && self.pull.is_none());
        }
        if !self.has_result() || self.times < 1 {
            return;
        }
        let text = format!("dá {}x", short(self.times));
        let s = snap(0.85).min(46.0 / d.text_width(&text));
        d.text_scaled(&text, [r[0] + (r[2] - d.text_width(&text) * s) / 2.0, r[1] + r[3] + 3.0], p.ink, false, s);
    }

    fn draw_options(&self, d: &mut dyn DrawContext, l: &Layout, p: &Paint, hit: Option<Hit>) {
        let b = self.board(l);
        let [x, y, w, h] = b;
        d.fill([x + 2.0, y + 2.0, w, h], 0x60000000);
        d.fill(b, p.edge);
        d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], p.panel);
        d.fill([x + 1.0, y + 1.0, w - 2.0, 14.0], p.head);
        d.fill([x + 1.0, y + 15.0, w - 2.0, 1.0], p.accent);
        d.text("Monte o seu painel", [x + 6.0, y + 4.0], p.ink, false);
        cross(d, shut(b), if hit == Some(Hit::Shut) { p.accent } else { p.ink });
        for (row, name) in OPTIONS.iter().enumerate() {
            d.text(name, [x + 6.0, y + 24.0 + row as f32 * OPTION_H], p.soft, false);
            let now = self.picked(row);
            for n in 0..choices(row) {
                let r = choice(b, row, n);
                let on = now == Some(n);
                button(d, p, r, on, hit == Some(Hit::Pick(row, n)));
                let ink = if on { p.slot } else { p.ink };
                let text = match row {
                    0 => PRESETS[n].to_string(),
                    1 => ["Ícones", "Lista", "Cartões"][n].to_string(),
                    2 => ICONS[n].to_string(),
                    3 | 4 => {
                        dock_art(d, r, DOCKS[n], ink);
                        continue;
                    }
                    5 => ["18", "20", "23", "27"][n].to_string(),
                    6 => {
                        let c = &PAINTS[n];
                        d.fill([r[0] + 3.0, r[1] + 3.0, r[2] - 6.0, r[3] - 6.0], c.edge);
                        d.fill([r[0] + 4.0, r[1] + 4.0, r[2] - 8.0, r[3] - 8.0], c.panel);
                        d.fill([r[0] + r[2] / 2.0, r[1] + 4.0, r[2] / 2.0 - 4.0, r[3] - 8.0], c.accent);
                        continue;
                    }
                    7 => format!("{}%", GLASS[n]),
                    8 => ["Mini", "Grande", "Não"][n].to_string(),
                    _ => ["Sim", "Não"][n].to_string(),
                };
                let s = ((r[2] - 4.0) / d.text_width(&text)).min(1.0);
                d.text_scaled(&text, [r[0] + (r[2] - d.text_width(&text) * s) / 2.0, r[1] + 3.0 + 4.0 * (1.0 - s)], ink, false, s);
            }
        }
    }

    fn tooltip(&self, l: &Layout, hit: Hit) -> Vec<Text> {
        let title = |t: &str| Text::literal(t);
        let hint = |t: &str| colored(t, GRAY);
        let mut out = Vec::new();
        match hit {
            Hit::Shelf(i) => {
                let Some(item) = self.at(l.cols, i) else { return out };
                out.push(title(&item.name));
                if item.recipe.is_some() {
                    out.push(hint("Clique para montar na grade"));
                } else {
                    out.push(colored(&format!("Guardado: {}", grouped(item.total)), 0xFF55FFFF));
                    out.push(hint("Esquerdo: pilha  Direito: meia"));
                    out.push(hint("Shift: vai para o inventário"));
                    out.push(hint("Meio: mostra em que baú está"));
                }
            }
            // Vazios: com item, a dica é a do jogo.
            Hit::Cell(_) | Hit::Result | Hit::Slot(_) => {}
            Hit::Tap(b) => match TOOL_LIST[b] {
                Tool::Sort => {
                    out.push(title(["Ordem: quantidade", "Ordem: nome", "Ordem: mod"][self.look.sort]));
                    out.push(hint("Direito: inverte"));
                }
                Tool::Making => {
                    out.push(title(if self.making { "Voltar aos itens" } else { "O que dá para fazer agora" }));
                    out.push(hint("Receitas com o que está guardado"));
                }
                Tool::StoreAll => {
                    out.push(title("Guardar tudo"));
                    out.push(hint("Menos a barra de baixo"));
                }
                Tool::Options => out.push(title("Montar o painel")),
            },
            Hit::Search => {
                out.push(hint("Clique e digite. @ procura por mod"));
                out.push(hint("Botão direito limpa"));
            }
            Hit::Clear => out.push(title("Devolver a grade aos baús")),
            Hit::BookButton => out.push(title(if self.look.book { "Fechar o livro de receitas" } else { "Livro de receitas" })),
            Hit::Book(on) => {
                let (name, about) = self.book.tip(on);
                if !name.is_empty() {
                    out.push(title(&name));
                    out.extend(about.into_iter().map(hint));
                }
            }
            Hit::Grip => {
                out.push(hint("Arraste para mover"));
                out.push(hint("Direito: volta para o meio"));
            }
            Hit::Pick(2, _) => out.push(hint("Ou Ctrl + roda do mouse")),
            Hit::Pick(3 | 4, n) => out.push(title(["Em cima", "Embaixo", "Esquerda", "Direita", "Escondido"][n])),
            Hit::Pick(6, n) => out.push(title(PAINTS[n].name)),
            Hit::Edge(_) | Hit::Bar | Hit::Pick(..) | Hit::Board | Hit::Shut => {}
        }
        if !self.look.hints {
            // Sem dicas ficam o nome do item e o que é aviso; o cinza é só explicação.
            let gray = Some(hex(GRAY));
            out.retain(|t| t.style.color != gray);
        }
        out
    }
}

/// O espaço de verdade em que se pode clicar, na ordem do menu. O resultado não entra: tirar dele é pela rede.
fn real(hit: Hit) -> Option<usize> {
    match hit {
        Hit::Cell(k) => Some(k),
        Hit::Slot(s) => Some(menu_slot(s)),
        _ => None,
    }
}

fn side(right: bool) -> MouseButton {
    if right { MouseButton::Right } else { MouseButton::Left }
}

/// O X que fecha o quadro das opções.
fn shut(b: Rect) -> Rect {
    [b[0] + b[2] - 13.0, b[1] + 3.0, 10.0, 10.0]
}

/// Um X no meio de um quadradinho de 10.
pub fn cross(d: &mut dyn DrawContext, r: Rect, argb: u32) {
    for i in 0..4 {
        let i = i as f32;
        d.fill([r[0] + 3.0 + i, r[1] + 3.0 + i, 1.0, 1.0], argb);
        d.fill([r[0] + 6.0 - i, r[1] + 3.0 + i, 1.0, 1.0], argb);
    }
}

/// Quantas escolhas tem cada linha das opções.
fn choices(row: usize) -> usize {
    [PRESETS.len(), MODES.len(), ICONS.len(), DOCKS.len(), DOCKS.len(), UNITS.len(), PAINTS.len(), GLASS.len(), 3, 2, 2][row]
}

/// Onde fica a escolha `n` da linha `row` no quadro `b`.
pub fn choice(b: Rect, row: usize, n: usize) -> Rect {
    let (left, wide) = (b[0] + 60.0, b[2] - 65.0);
    let edge = |n: usize| (n as f32 * wide / choices(row) as f32).round();
    [left + edge(n), b[1] + 20.0 + row as f32 * OPTION_H, edge(n + 1) - edge(n) - 1.0, OPTION_H - 2.0]
}

/// Um painel em miniatura com a parte escolhida acesa.
fn dock_art(d: &mut dyn DrawContext, r: Rect, dock: Dock, ink: u32) {
    let [x, y, w, h] = [r[0] + (r[2] / 2.0).floor() - 6.0, r[1] + 3.0, 13.0, 9.0];
    for line in [[x, y, w, 1.0], [x, y + h - 1.0, w, 1.0], [x, y, 1.0, h], [x + w - 1.0, y, 1.0, h]] {
        d.fill(line, ink);
    }
    match dock {
        Dock::Top => d.fill([x, y, w, 4.0], ink),
        Dock::Bottom => d.fill([x, y + h - 4.0, w, 4.0], ink),
        Dock::Left => d.fill([x, y, 5.0, h], ink),
        Dock::Right => d.fill([x + w - 5.0, y, 5.0, h], ink),
        Dock::Hidden => (0..5).for_each(|i| d.fill([x + 4.0 + i as f32, y + 2.0 + i as f32, 1.0, 1.0], ink)),
    }
}

fn hex(argb: u32) -> String {
    format!("#{:06x}", argb & 0xFF_FFFF)
}

fn colored(text: &str, argb: u32) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(hex(argb));
    Text::literal(text).with_style(style)
}

fn slot(d: &mut dyn DrawContext, p: &Paint, [x, y, w, h]: Rect) {
    d.fill([x, y, w, h], p.slot_edge);
    d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], p.slot);
}

fn button(d: &mut dyn DrawContext, p: &Paint, [x, y, w, h]: Rect, on: bool, over: bool) {
    d.fill([x, y, w, h], if over { p.accent } else { p.edge });
    d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], if on { p.accent } else { p.button });
}

/// O que está sob o ponteiro.
fn glow(d: &mut dyn DrawContext, p: &Paint, [x, y, w, h]: Rect) {
    d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0x30FFFFFF);
    for line in [[x, y, w, 1.0], [x, y + h - 1.0, w, 1.0], [x, y + 1.0, 1.0, h - 2.0], [x + w - 1.0, y + 1.0, 1.0, h - 2.0]] {
        d.fill(line, p.accent);
    }
}

/// Um número no canto de baixo, à direita, do quadro.
pub fn number(d: &mut dyn DrawContext, [x, y, w, h]: Rect, text: &str, argb: u32, scale: f32) {
    let wide = d.text_width(text) * scale;
    d.text_scaled(text, [x + w - 1.0 - wide + scale, y + h - 1.0 - 8.0 * scale], argb, true, scale);
}

/// O fim do texto que cabe em `width`.
pub fn fill_text(d: &mut dyn DrawContext, mut text: String, at: [f32; 2], width: f32, argb: u32) {
    while d.text_width(&text) > width && text.chars().count() > 1 {
        text.remove(0);
    }
    d.text(&text, at, argb, false);
}

/// Corta o nome que não cabe em `width`.
fn clip(d: &dyn DrawContext, text: &mut String, width: f32, scale: f32) {
    if d.text_width(text) * scale <= width {
        return;
    }
    let dots = d.text_width("..");
    while !text.is_empty() && (d.text_width(text) + dots) * scale > width {
        text.pop();
    }
    text.truncate(text.trim_end().len());
    text.push_str("..");
}

type Art = [&'static str; 8];
const LENS: Art = [".###....", "#...#...", "#...#...", "#...#...", ".###....", "....##..", ".....##.", "........"];
const AMOUNT: Art = ["......##", "......##", "...##.##", "...##.##", "...##.##", "##.##.##", "##.##.##", "##.##.##"];
const NAME: Art = [".##...#.", "#..#..#.", "####..#.", "#..#..#.", "#..##.##", ".....###", "......#.", "........"];
const MOD: Art = ["########", "#......#", "#.##.#.#", "#.##.#.#", "#......#", "#.####.#", "#......#", "########"];
const MAKE: Art = ["##.##.##", "##.##.##", "........", "##.##.##", "##.##.##", "........", "##.##.##", "##.##.##"];
const STORE: Art = ["...##...", "...##...", ".######.", "..####..", "#..##..#", "#......#", "#......#", "########"];
const SLIDERS: Art = [".##.....", "########", ".##.....", "....##..", "########", "....##..", "########", "..##...."];

/// Um desenho de 8x8, em faixas, para gastar poucos retângulos.
fn glyph(d: &mut dyn DrawContext, art: &Art, [x, y]: [f32; 2], argb: u32) {
    for (row, line) in art.iter().enumerate() {
        let (mut from, line) = (0, line.as_bytes());
        while from < line.len() {
            let run = line[from..].iter().take_while(|c| **c == line[from]).count();
            if line[from] == b'#' {
                d.fill([x + from as f32, y + row as f32, run as f32, 1.0], argb);
            }
            from += run;
        }
    }
}
