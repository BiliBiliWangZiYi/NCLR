//! O livro de receitas do Minecraft ao lado do painel: as mesmas abas, busca, filtro e desenhos, só que olhando os baús
//! ligados e o inventário. Clicar numa receita a monta na grade; faltando material, ela aparece apagada, como no jogo.
use mod_api::{ClientHost, DrawContext, ItemStack};

use crate::tela::{cross, fill_text, number, plain};
use crate::visual::{Paint, Rect, inside};
use crate::{Entry, Ghost, jogo};

pub const SIZE: [f32; 2] = [147.0, 166.0];
/// O que as abas ocupam à esquerda do livro.
pub const TABS: f32 = 32.0;
const PAGE: usize = 20;
/// Quanto tempo cada opção de uma receita com várias fica à vista.
const TURN: f64 = 1.5;
const MAX_FIND: usize = 50;
/// As abas do jogo, na ordem dele: os ícones e o nome.
const TAB_LIST: [(&str, &str, &str); 5] = [
    ("compass", "", "Tudo"),
    ("iron_axe", "golden_sword", "Ferramentas e combate"),
    ("bricks", "", "Construção"),
    ("lava_bucket", "apple", "Diversos"),
    ("redstone", "", "Redstone"),
];

/// A aba de uma receita, pela categoria escrita no arquivo dela.
pub fn tab_of(category: &str) -> i32 {
    match category {
        "equipment" => 1,
        "building" => 2,
        "redstone" => 4,
        _ => 3,
    }
}

/// O que há sob o ponteiro no livro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum On {
    Tab(usize),
    Find,
    Filter,
    Back,
    Next,
    /// O lugar na página.
    Recipe(usize),
    /// Uma das opções abertas com o botão direito.
    Option(usize),
    /// O resto do livro.
    Page,
}

struct Row {
    recipe: String,
    stack: ItemStack,
    name: String,
    find: String,
    tab: usize,
    can: bool,
}

#[derive(Default)]
pub struct Livro {
    rows: Vec<Row>,
    /// As receitas que o jogo mostra juntas num botão só (as tábuas de cada madeira).
    groups: Vec<Vec<usize>>,
    /// Os grupos que passam na aba, na busca e no filtro.
    view: Vec<usize>,
    icons: Vec<[Option<ItemStack>; 2]>,
    /// Já chegou do servidor.
    ready: bool,
    tab: usize,
    page: usize,
    pub find: String,
    /// As letras vão para a busca do livro.
    pub typing: bool,
    /// Só o que dá para fazer.
    only: bool,
    /// O grupo com as opções abertas e o canto do quadro delas.
    open: Option<(usize, [f32; 2])>,
    /// A receita que falta material, espaço por espaço, e o que ela faria.
    ghost: Vec<Option<(ItemStack, bool)>>,
    ghost_out: Option<ItemStack>,
    last: Option<usize>,
}

/// Um desenho do jogo (ou do pacote de texturas), inteiro ou o pedaço `uv` dele. `false` se não existir.
fn art(d: &mut dyn DrawContext, name: &str, [x, y, w, h]: Rect, [u0, v0, u1, v1]: Rect) -> bool {
    d.sprite(name, [u0, v0, u1, v1], [x, y, w, h], None);
    true
}
const FULL: Rect = [0.0, 0.0, 1.0, 1.0];

/// O botão do livro, igual ao da bancada.
pub fn draw_button(d: &mut dyn DrawContext, p: &Paint, r: Rect, over: bool) {
    if !art(d, if over { "recipe_book/button_highlighted" } else { "recipe_book/button" }, r, FULL) {
        d.fill(r, if over { p.accent } else { p.edge });
        d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF3E8E41);
        d.fill([r[0] + (r[2] / 2.0).floor(), r[1] + 2.0, 1.0, r[3] - 4.0], 0xFFFFFFFF);
    }
}

impl Livro {
    pub fn new(only: bool) -> Self {
        Livro { only, ..Livro::default() }
    }

    /// As receitas que o jogador conhece, do servidor.
    pub fn receive(&mut self, host: &dyn ClientHost, entries: &[Entry]) {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        let mut place = std::collections::HashMap::new();
        self.rows.clear();
        for e in entries {
            let Some((stack, name)) = jogo::read_item(host, &e.item) else { continue };
            let row = self.rows.len();
            let tab = usize::try_from(e.tab).ok().filter(|t| (1..TAB_LIST.len()).contains(t)).unwrap_or(3);
            let find = plain(&name);
            self.rows.push(Row { recipe: e.recipe.clone(), stack, name, find, tab, can: false });
            let key = if e.group.is_empty() { format!("={}", e.recipe) } else { format!("{tab}:{}", e.group) };
            let at = *place.entry(key.clone()).or_insert_with(|| {
                groups.push((key, Vec::new()));
                groups.len() - 1
            });
            groups[at].1.push(row);
        }
        self.groups = groups.into_iter().map(|(_, rows)| rows).collect();
        self.icons = TAB_LIST.iter().map(|(a, b, _)| [a, b].map(|id| jogo::icon(host, id))).collect();
        self.ready = true;
        self.refresh();
    }

    /// Quais dá para fazer agora, pelo lugar na lista mandada.
    pub fn can(&mut self, entries: &[String]) {
        let can: std::collections::HashSet<&str> = entries.iter().map(String::as_str).collect();
        self.rows.iter_mut().for_each(|r| r.can = can.contains(r.recipe.as_str()));
        self.refresh();
    }

    pub fn show_ghost(&mut self, host: &dyn ClientHost, ghost: &[Ghost]) {
        self.ghost = ghost.iter().map(|g| jogo::read_item(host, &g.item).map(|(s, _)| (s, g.missing))).collect();
        self.ghost_out = self.last.filter(|_| !ghost.is_empty()).and_then(|r| self.rows.get(r)).map(|r| r.stack.clone());
    }
    pub fn drop_ghost(&mut self) {
        self.ghost.clear();
        self.ghost_out = None;
    }
    /// O item apagado no espaço `cell` da grade (9 é o resultado) e se ele é o que falta.
    pub fn ghost(&self, cell: usize) -> Option<(&ItemStack, bool)> {
        match cell {
            9 => self.ghost_out.as_ref().map(|s| (s, false)),
            k => self.ghost.get(k)?.as_ref().map(|(s, missing)| (s, *missing)),
        }
    }

    fn refresh(&mut self) {
        let find = plain(self.find.trim());
        let rows = &self.rows;
        let fits = |g: &Vec<usize>| {
            (self.tab == 0 || g.iter().any(|r| rows[*r].tab == self.tab))
                && (!self.only || g.iter().any(|r| rows[*r].can))
                && (find.is_empty() || g.iter().any(|r| find.split_whitespace().all(|w| rows[*r].find.contains(w))))
        };
        self.view = (0..self.groups.len()).filter(|g| fits(&self.groups[*g])).collect();
        self.page = self.page.min(self.pages() - 1);
        self.open = None;
    }
    fn pages(&self) -> usize {
        self.view.len().div_ceil(PAGE).max(1)
    }
    /// O grupo no lugar `i` da página.
    fn group(&self, i: usize) -> Option<&Vec<usize>> {
        self.view.get(self.page * PAGE + i).map(|g| &self.groups[*g])
    }
    /// As receitas do grupo que o botão mostra: as que dão, ou todas se nenhuma der.
    fn choices(&self, group: &[usize]) -> Vec<usize> {
        let can: Vec<usize> = group.iter().copied().filter(|r| self.rows[*r].can).collect();
        if can.is_empty() { group.to_vec() } else { can }
    }
    /// A que está à vista neste instante.
    fn shown(&self, group: &[usize]) -> usize {
        let all = self.choices(group);
        all[(jogo::now() / TURN) as usize % all.len()]
    }

    /// O quadro das opções de um grupo.
    fn board(&self) -> Option<(Rect, usize, &Vec<usize>)> {
        let (g, [x, y]) = self.open?;
        let group = &self.groups[g];
        let cols = group.len().min(if group.len() > 16 { 6 } else { 5 });
        Some(([x, y, cols as f32 * 25.0 + 8.0, group.len().div_ceil(cols) as f32 * 25.0 + 8.0], cols, group))
    }

    pub fn hit(&self, [x, y]: [f32; 2], p: [f32; 2]) -> Option<On> {
        let on = |r: Rect| inside(r, p);
        if let Some((b, cols, group)) = self.board() {
            return Some((0..group.len()).find(|i| on(option(b, cols, *i))).map_or(On::Page, On::Option));
        }
        if let Some(t) = (0..TAB_LIST.len()).find(|t| on(tab([x, y], *t))) {
            return Some(On::Tab(t));
        }
        if !on([x, y, SIZE[0], SIZE[1]]) {
            return None;
        }
        let more = self.pages() > 1;
        Some(match () {
            () if on(find([x, y])) => On::Find,
            () if on(filter([x, y])) => On::Filter,
            () if more && self.page > 0 && on(arrow([x, y], false)) => On::Back,
            () if more && self.page + 1 < self.pages() && on(arrow([x, y], true)) => On::Next,
            () => (0..PAGE).find(|i| on(recipe([x, y], *i)) && self.group(*i).is_some()).map_or(On::Page, On::Recipe),
        })
    }

    /// Um clique. Devolve a receita a montar.
    pub fn press(&mut self, on: On, right: bool, at: [f32; 2], win: [f32; 2]) -> Option<String> {
        if let On::Option(i) = on {
            let row = self.board().map(|(.., group)| group[i])?;
            self.open = None;
            return self.pick(row);
        }
        // Com as opções abertas, clicar fora delas só fecha.
        if self.open.take().is_some() {
            return None;
        }
        match on {
            On::Tab(t) => {
                (self.tab, self.page) = (t, 0);
                self.refresh();
            }
            On::Filter => self.set_only(!self.only),
            On::Find if right => {
                self.find.clear();
                self.refresh();
            }
            On::Back => self.turn(-1),
            On::Next => self.turn(1),
            On::Recipe(i) => {
                let group = self.group(i)?;
                if !right {
                    let row = self.shown(group);
                    return self.pick(row);
                }
                if group.len() > 1 {
                    self.open = Some((self.view[self.page * PAGE + i], [0.0; 2]));
                    let b = self.board().expect("acabou de abrir").0;
                    let corner = std::array::from_fn(|k| (at[k] - 12.0).min(win[k] - b[k + 2] - 2.0).max(2.0).floor());
                    self.open.as_mut().expect("acabou de abrir").1 = corner;
                }
            }
            _ => {}
        }
        None
    }
    fn pick(&mut self, row: usize) -> Option<String> {
        self.last = Some(row);
        self.drop_ghost();
        Some(self.rows[row].recipe.clone())
    }

    pub fn only(&self) -> bool {
        self.only
    }
    fn set_only(&mut self, only: bool) {
        (self.only, self.page) = (only, 0);
        self.refresh();
    }
    pub fn turn(&mut self, by: isize) {
        self.open = None;
        self.page = self.page.saturating_add_signed(by).min(self.pages() - 1);
    }
    pub fn typed(&mut self, c: char) {
        if !c.is_control() && self.find.chars().count() < MAX_FIND {
            self.find.push(c);
            self.page = 0;
            self.refresh();
        }
    }
    /// Apaga uma letra, ou todas.
    pub fn erase(&mut self, all: bool) {
        if all {
            self.find.clear();
        } else {
            self.find.pop();
        }
        self.refresh();
    }

    pub fn draw(&self, d: &mut dyn DrawContext, p: &Paint, [x, y]: [f32; 2], on: Option<On>) {
        for (t, icons) in self.icons.iter().enumerate() {
            let (r, now) = (tab([x, y], t), t == self.tab);
            let left = if now { -2.0 } else { 0.0 };
            if !art(d, if now { "recipe_book/tab_selected" } else { "recipe_book/tab" }, [r[0] + left, r[1], 35.0, 27.0], FULL) {
                d.fill([r[0] + left, r[1], 33.0, 26.0], p.edge);
                d.fill([r[0] + left + 1.0, r[1] + 1.0, 32.0, 24.0], if now { p.panel } else { p.button });
            }
            match icons {
                [Some(a), Some(b)] => {
                    d.item_stack(a, [r[0] + 3.0 + left, r[1] + 5.0], 16.0);
                    d.item_stack(b, [r[0] + 14.0 + left, r[1] + 5.0], 16.0);
                }
                [Some(a), None] => {
                    d.item_stack(a, [r[0] + 9.0 + left, r[1] + 5.0], 16.0);
                }
                _ => {}
            }
        }
        // O desenho do jogo tem 256 pontos de lado, e o livro começa um para dentro.
        let page = [1.0 / 256.0, 1.0 / 256.0, 148.0 / 256.0, 167.0 / 256.0];
        if !art(d, "gui/recipe_book", [x, y, SIZE[0], SIZE[1]], page) {
            d.fill([x, y, SIZE[0], SIZE[1]], p.edge);
            d.fill([x + 1.0, y + 1.0, SIZE[0] - 2.0, SIZE[1] - 2.0], p.panel);
        }
        let r = find([x, y]);
        d.fill(r, if self.typing { 0xFFFFFFFF } else { 0xFFA0A0A0 });
        d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF000000);
        let hint = self.find.is_empty() && !self.typing;
        let text = if hint { "Buscar...".into() } else { format!("{}{}", self.find, if self.typing { "_" } else { "" }) };
        fill_text(d, text, [r[0] + 4.0, r[1] + 3.0], r[2] - 8.0, if hint { 0xFF808080 } else { 0xFFFFFFFF });
        let (r, over) = (filter([x, y]), on == Some(On::Filter));
        let name = format!("recipe_book/filter_{}{}", if self.only { "enabled" } else { "disabled" }, if over { "_highlighted" } else { "" });
        if !art(d, &name, r, FULL) {
            d.fill(r, if over { p.accent } else { p.edge });
            d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], if self.only { p.accent } else { p.button });
        }
        if self.view.is_empty() {
            let line = match (self.ready, self.only) {
                (false, _) => "Abrindo...",
                (_, true) => "Falta material",
                _ => "Nenhuma receita",
            };
            d.text(line, [x + ((SIZE[0] - d.text_width(line)) / 2.0).floor(), y + 76.0], 0xFFFFFFFF, true);
        }
        for i in 0..PAGE {
            let Some(group) = self.group(i) else { break };
            let can = group.iter().any(|r| self.rows[*r].can);
            self.draw_recipe(d, p, recipe([x, y], i), &self.rows[self.shown(group)], can, group.len() > 1, on == Some(On::Recipe(i)));
        }
        if self.pages() > 1 {
            let text = format!("{}/{}", self.page + 1, self.pages());
            d.text(&text, [x + 73.0 - (d.text_width(&text) / 2.0).floor(), y + 141.0], 0xFFFFFFFF, true);
            for (next, live, name) in [(false, self.page > 0, "recipe_book/page_backward"), (true, self.page + 1 < self.pages(), "recipe_book/page_forward")] {
                let (r, over) = (arrow([x, y], next), on == Some(if next { On::Next } else { On::Back }));
                if live && !art(d, &format!("{name}{}", if over { "_highlighted" } else { "" }), r, FULL) {
                    (0..6).for_each(|i| {
                        let i = i as f32;
                        let at = if next { r[0] + 3.0 + i } else { r[0] + 8.0 - i };
                        d.fill([at, r[1] + 3.0 + i, 1.0, 11.0 - 2.0 * i], if over { p.accent } else { p.ink });
                    });
                }
            }
        }
        if let Some((b, cols, group)) = self.board() {
            d.fill([b[0] + 2.0, b[1] + 2.0, b[2], b[3]], 0x60000000);
            d.fill(b, p.edge);
            d.fill([b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0], p.panel);
            for (i, r) in group.iter().enumerate() {
                let row = &self.rows[*r];
                self.draw_recipe(d, p, option(b, cols, i), row, row.can, false, on == Some(On::Option(i)));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_recipe(&self, d: &mut dyn DrawContext, p: &Paint, r: Rect, row: &Row, can: bool, many: bool, over: bool) {
        let name = match (can, many) {
            (true, true) => "recipe_book/slot_many_craftable",
            (true, false) => "recipe_book/slot_craftable",
            (false, true) => "recipe_book/slot_many_uncraftable",
            (false, false) => "recipe_book/slot_uncraftable",
        };
        let real = art(d, name, r, FULL);
        if !real {
            d.fill([r[0], r[1], 24.0, 24.0], if can { p.light } else { 0xFF7A2E2E });
            d.fill([r[0] + 1.0, r[1] + 1.0, 22.0, 22.0], if can { p.slot } else { 0xFF3A1A1A });
        }
        if over && real {
            art(d, "recipe_book/slot_highlight_back", r, FULL);
        }
        d.item_stack(&row.stack, [r[0] + 4.0, r[1] + 4.0], 16.0);
        if row.stack.count() > 1 {
            number(d, [r[0] + 3.0, r[1] + 3.0, 18.0, 18.0], &row.stack.count().to_string(), 0xFFFFFFFF, 1.0);
        }
        if over && !(real && art(d, "recipe_book/slot_highlight_front", r, FULL)) {
            d.fill([r[0] + 1.0, r[1] + 1.0, 22.0, 22.0], 0x40FFFFFF);
        }
    }

    /// O que dizer do que está sob o ponteiro: o nome e a explicação.
    pub fn tip(&self, on: On) -> (String, Vec<&'static str>) {
        let row = match on {
            On::Recipe(i) => self.group(i).map(|g| (self.shown(g), g.len() > 1)),
            On::Option(i) => self.board().map(|(.., g)| (g[i], false)),
            On::Tab(t) => return (TAB_LIST[t].2.into(), vec![]),
            On::Filter => return (if self.only { "Só o que dá para fazer" } else { "Mostrando tudo" }.into(), vec![]),
            _ => None,
        };
        let Some((row, many)) = row else { return (String::new(), vec![]) };
        let mut out = vec![if self.rows[row].can { "Clique para montar na grade" } else { "Falta material: clique para ver o quê" }];
        if self.rows[row].can {
            out.push("Shift: enche a grade");
        }
        if many {
            out.push("Direito: mais opções");
        }
        (self.rows[row].name.clone(), out)
    }
}

/// Um X pequeno em cima do que falta.
pub fn draw_missing(d: &mut dyn DrawContext, [x, y]: [f32; 2]) {
    cross(d, [x + 8.0, y + 8.0, 10.0, 10.0], 0xFFFF5555);
}

fn tab([x, y]: [f32; 2], t: usize) -> Rect {
    [x - 30.0, y + 3.0 + 27.0 * t as f32, 31.0, 27.0]
}
fn find([x, y]: [f32; 2]) -> Rect {
    [x + 25.0, y + 13.0, 81.0, 14.0]
}
fn filter([x, y]: [f32; 2]) -> Rect {
    [x + 110.0, y + 12.0, 26.0, 16.0]
}
fn arrow([x, y]: [f32; 2], next: bool) -> Rect {
    [x + if next { 93.0 } else { 38.0 }, y + 137.0, 12.0, 17.0]
}
fn recipe([x, y]: [f32; 2], i: usize) -> Rect {
    [x + 11.0 + 25.0 * (i % 5) as f32, y + 31.0 + 25.0 * (i / 5) as f32, 25.0, 25.0]
}
fn option(b: Rect, cols: usize, i: usize) -> Rect {
    [b[0] + 4.0 + 25.0 * (i % cols) as f32, b[1] + 4.0 + 25.0 * (i / cols) as f32, 25.0, 25.0]
}
