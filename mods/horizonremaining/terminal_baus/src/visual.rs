//! Como o painel fica: o que o jogador escolheu ([`Look`]), as cores ([`Paint`]) e onde cai cada coisa ([`Layout`]).
use crate::livro;
use std::fmt::Write;

/// Em que lado do painel fica uma parte dele.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dock {
    Top,
    Bottom,
    Left,
    Right,
    Hidden,
}

pub const DOCKS: [Dock; 5] = [Dock::Top, Dock::Bottom, Dock::Left, Dock::Right, Dock::Hidden];

/// Como os itens aparecem: só o desenho, em linhas com o nome, ou grandes com o nome embaixo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Icons,
    Rows,
    Cards,
}

pub const MODES: [Mode; 3] = [Mode::Icons, Mode::Rows, Mode::Cards];
pub const ICONS: [f32; 7] = [12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0];
/// O tamanho dos espaços do craft e do inventário. O item dentro deles o jogo desenha sempre com 16.
pub const UNITS: [f32; 4] = [18.0, 20.0, 23.0, 27.0];
pub const GLASS: [u32; 4] = [100, 90, 75, 55];

/// O arranjo do painel, guardado no computador do jogador.
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    /// O tamanho pedido para a área dos itens. O que cabe de verdade é conta do [`Layout`].
    pub size: [f32; 2],
    /// Onde o painel fica no espaço que sobra na janela, de 0 a 1.
    pub at: [f32; 2],
    pub mode: Mode,
    pub icon: usize,
    pub craft: Dock,
    pub bag: Dock,
    pub unit: usize,
    pub theme: usize,
    pub glass: usize,
    /// Os números: 0 pequenos, 1 grandes, 2 escondidos.
    pub count: usize,
    /// O quadradinho em volta de cada item.
    pub frames: bool,
    pub hints: bool,
    pub sort: usize,
    pub backwards: bool,
    /// O livro de receitas aberto, e só com o que dá para fazer.
    pub book: bool,
    pub only: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            size: [198.0, 126.0],
            at: [0.5, 0.5],
            mode: Mode::Icons,
            icon: 1,
            craft: Dock::Bottom,
            bag: Dock::Bottom,
            unit: 0,
            theme: 0,
            glass: 0,
            count: 0,
            frames: true,
            hints: true,
            sort: 0,
            backwards: false,
            book: false,
            only: false,
        }
    }
}

/// Arranjos prontos. Mudam o formato e deixam cor, números e ordem como estão.
pub const PRESETS: [&str; 4] = ["Base", "Largo", "Lado", "Mini"];

impl Look {
    pub fn preset(&mut self, which: usize) {
        let (size, icon, craft, bag, unit) = match which {
            1 => ([396.0, 144.0], 1, Dock::Bottom, Dock::Bottom, 0),
            2 => ([198.0, 198.0], 1, Dock::Right, Dock::Right, 0),
            3 => ([150.0, 90.0], 1, Dock::Hidden, Dock::Hidden, 0),
            _ => ([198.0, 126.0], 1, Dock::Bottom, Dock::Bottom, 0),
        };
        *self = Look { size, icon, craft, bag, unit, at: [0.5, 0.5], mode: Mode::Icons, ..self.clone() };
    }

    pub fn to_text(&self) -> String {
        let place = |d: Dock| DOCKS.iter().position(|x| *x == d).unwrap_or(0);
        let mut out = String::new();
        for (k, v) in [
            ("largura", self.size[0]),
            ("altura", self.size[1]),
            ("x", self.at[0]),
            ("y", self.at[1]),
            ("modo", MODES.iter().position(|m| *m == self.mode).unwrap_or(0) as f32),
            ("icone", self.icon as f32),
            ("craft", place(self.craft) as f32),
            ("inventario", place(self.bag) as f32),
            ("vao", self.unit as f32),
            ("cor", self.theme as f32),
            ("fundo", self.glass as f32),
            ("numeros", self.count as f32),
            ("quadros", f32::from(u8::from(self.frames))),
            ("dicas", f32::from(u8::from(self.hints))),
            ("ordem", self.sort as f32),
            ("inverso", f32::from(u8::from(self.backwards))),
            ("livro", f32::from(u8::from(self.book))),
            ("so_da", f32::from(u8::from(self.only))),
        ] {
            let _ = writeln!(out, "{k}={v}");
        }
        out
    }

    /// Lê o que [`Look::to_text`] escreveu. Linha estranha ou valor fora do que existe fica no padrão.
    pub fn from_text(text: &str) -> Self {
        let mut l = Look::default();
        for (k, v) in text.lines().filter_map(|line| line.split_once('=')) {
            let Some(v) = v.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0) else { continue };
            let n = v as usize;
            let pick = |place: &mut usize, len: usize| {
                if n < len {
                    *place = n;
                }
            };
            match k.trim() {
                "largura" => l.size[0] = v,
                "altura" => l.size[1] = v,
                "x" => l.at[0] = v.min(1.0),
                "y" => l.at[1] = v.min(1.0),
                "modo" => l.mode = MODES.get(n).copied().unwrap_or(l.mode),
                "icone" => pick(&mut l.icon, ICONS.len()),
                "craft" => l.craft = DOCKS.get(n).copied().unwrap_or(l.craft),
                "inventario" => l.bag = DOCKS.get(n).copied().unwrap_or(l.bag),
                "vao" => pick(&mut l.unit, UNITS.len()),
                "cor" => pick(&mut l.theme, PAINTS.len()),
                "fundo" => pick(&mut l.glass, GLASS.len()),
                "numeros" => pick(&mut l.count, 3),
                "quadros" => l.frames = n > 0,
                "dicas" => l.hints = n > 0,
                "ordem" => pick(&mut l.sort, 3),
                "inverso" => l.backwards = n > 0,
                "livro" => l.book = n > 0,
                "so_da" => l.only = n > 0,
                _ => {}
            }
        }
        l
    }
}

/// As cores de um tema.
pub struct Paint {
    pub name: &'static str,
    pub panel: u32,
    pub head: u32,
    pub edge: u32,
    pub light: u32,
    pub slot: u32,
    pub slot_edge: u32,
    pub button: u32,
    pub ink: u32,
    pub soft: u32,
    pub accent: u32,
}

pub const PAINTS: [Paint; 6] = [
    Paint { name: "Grafite", panel: 0xFF23262E, head: 0xFF2C303A, edge: 0xFF0E1014, light: 0xFF3D4351, slot: 0xFF171920, slot_edge: 0xFF343946, button: 0xFF363C49, ink: 0xFFECEFF5, soft: 0xFF9AA3B5, accent: 0xFF2FD3B0 },
    Paint { name: "Claro", panel: 0xFFD3D6E1, head: 0xFFE3E6EF, edge: 0xFF3B3F4E, light: 0xFFF8F9FD, slot: 0xFF9CA1B4, slot_edge: 0xFF6E7389, button: 0xFFF0F2F8, ink: 0xFF262A38, soft: 0xFF5C6277, accent: 0xFF0F8F78 },
    Paint { name: "Pedra", panel: 0xFFC6C6C6, head: 0xFFB4B4B4, edge: 0xFF1E1E1E, light: 0xFFFFFFFF, slot: 0xFF8B8B8B, slot_edge: 0xFF454545, button: 0xFFDCDCDC, ink: 0xFF333333, soft: 0xFF5A5A5A, accent: 0xFF3E7D2A },
    Paint { name: "Ametista", panel: 0xFF2A2140, head: 0xFF372B54, edge: 0xFF120C1F, light: 0xFF56447F, slot: 0xFF1B142C, slot_edge: 0xFF44366A, button: 0xFF463769, ink: 0xFFF1EBFF, soft: 0xFFB0A1D4, accent: 0xFFC78BFF },
    Paint { name: "Cobre", panel: 0xFF33241D, head: 0xFF453026, edge: 0xFF160E0A, light: 0xFF6E4B39, slot: 0xFF20160F, slot_edge: 0xFF553B2E, button: 0xFF573D30, ink: 0xFFFFEFE4, soft: 0xFFCBA48F, accent: 0xFFF08A4B },
    Paint { name: "Oceano", panel: 0xFF152A3D, head: 0xFF1D3850, edge: 0xFF08131D, light: 0xFF356084, slot: 0xFF0D1C2A, slot_edge: 0xFF2A4C69, button: 0xFF274967, ink: 0xFFE8F5FF, soft: 0xFF94B7D2, accent: 0xFF4FB9FF },
];

pub type Rect = [f32; 4];

pub fn inside(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

pub const PAD: f32 = 6.0;
pub const GAP: f32 = 6.0;
/// A faixa de arrastar e a linha da busca com os botões.
pub const GRIP: f32 = 13.0;
pub const TOOLS: f32 = 18.0;
const BAR: f32 = 9.0;
/// A borda que, arrastada, muda o tamanho.
const EDGE: f32 = 5.0;
/// O espaço livre em volta do painel.
const AIR: f32 = 4.0;

/// Os botões da linha da busca, da esquerda para a direita.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Sort,
    Making,
    StoreAll,
    Options,
}
pub const TOOL_LIST: [Tool; 4] = [Tool::Sort, Tool::Making, Tool::StoreAll, Tool::Options];

/// Onde fica cada coisa, para um arranjo e um tamanho de janela.
#[derive(Clone, Debug)]
pub struct Layout {
    pub panel: Rect,
    pub items: Rect,
    pub cols: usize,
    pub rows: usize,
    pub cell_h: f32,
    pub craft: Option<Rect>,
    pub craft_tall: bool,
    pub bag: Option<Rect>,
    pub unit: f32,
}

fn craft_size(u: f32, tall: bool) -> [f32; 2] {
    if tall { [3.0 * u, 3.0 * u + 14.0 + u + 8.0 + 11.0] } else { [3.0 * u + 24.0 + (u + 8.0).max(46.0), 3.0 * u] }
}
fn bag_size(u: f32) -> [f32; 2] {
    [9.0 * u, 4.0 * u + 4.0]
}

/// O tamanho mínimo que um item ocupa em cada jeito de mostrar.
fn cell(look: &Look) -> [f32; 2] {
    let icon = ICONS[look.icon];
    match look.mode {
        Mode::Icons => [icon + 2.0, icon + 2.0],
        Mode::Rows => [icon + 104.0, icon.max(10.0) + 2.0],
        Mode::Cards => [(icon + 22.0).max(54.0), icon + 16.0],
    }
}

impl Layout {
    /// Se a janela for pequena demais para tudo, primeiro some o inventário, depois o craft: os itens sempre aparecem.
    pub fn new(look: &Look, win: [f32; 2]) -> Self {
        [(look.craft, look.bag), (look.craft, Dock::Hidden), (Dock::Hidden, Dock::Hidden)]
            .into_iter()
            .find_map(|(craft, bag)| Self::with(look, win, craft, bag, false))
            .or_else(|| Self::with(look, win, Dock::Hidden, Dock::Hidden, true))
            .expect("forçado sempre dá um arranjo")
    }

    fn with(look: &Look, win: [f32; 2], craft: Dock, bag: Dock, force: bool) -> Option<Self> {
        let u = UNITS[look.unit];
        let [cw, ch] = cell(look);
        let craft_tall = matches!(craft, Dock::Left | Dock::Right);
        let (c, b) = (craft_size(u, craft_tall), bag_size(u));
        // As colunas dos lados.
        let column = |side: Dock| {
            let parts: Vec<[f32; 2]> = [(craft, c), (bag, b)].into_iter().filter(|(d, _)| *d == side).map(|(_, s)| s).collect();
            let w = parts.iter().map(|s| s[0]).fold(0.0, f32::max);
            let h = parts.iter().map(|s| s[1]).sum::<f32>() + GAP * parts.len().saturating_sub(1) as f32;
            [if w > 0.0 { w + GAP } else { 0.0 }, h]
        };
        let (left, right) = (column(Dock::Left), column(Dock::Right));
        let level = |d: Dock| matches!(d, Dock::Top | Dock::Bottom);
        let row_min = [(craft, c), (bag, b)].into_iter().filter(|(d, _)| level(*d)).map(|(_, s)| s[0]).fold(138.0, f32::max);
        let sides = left[0] + right[0] + BAR;
        let min_items = cw.max(if look.mode == Mode::Icons { 3.0 * cw } else { cw }).max(54.0);
        let most = win[0] - 2.0 * (PAD + AIR);
        let inner = (look.size[0].min(4000.0) + sides).max(row_min).max(min_items + sides).min(most).floor();
        if !force && (inner < row_min || inner < min_items + sides) {
            return None;
        }
        // As faixas de cima e de baixo. No mesmo lado e com largura para isso, craft e inventário dividem a faixa.
        let together = craft == bag && level(craft) && inner >= c[0] + b[0] + 2.0 * GAP;
        let band = |side: Dock| {
            let hs: Vec<f32> = [(craft, c), (bag, b)].into_iter().filter(|(d, _)| *d == side).map(|(_, s)| s[1] + GAP).collect();
            if together { hs.iter().copied().fold(0.0, f32::max) } else { hs.iter().sum() }
        };
        let (top, bottom) = (band(Dock::Top), band(Dock::Bottom));
        let head = GRIP + TOOLS + 4.0;
        let most = win[1] - 2.0 * AIR - head - PAD - top - bottom;
        let least = ch.max(left[1]).max(right[1]);
        if !force && most < least {
            return None;
        }
        let rows = (look.size[1].min(4000.0).max(left[1]).max(right[1]).min(most) / ch).floor().max(1.0);
        let body = (rows * ch).max(left[1]).max(right[1]);
        let (w, h) = (inner + 2.0 * PAD, head + top + body + bottom + PAD);
        let (x, y) = ((look.at[0] * (win[0] - w)).max(0.0).round(), (look.at[1] * (win[1] - h)).max(0.0).round());
        let (x0, y0) = (x + PAD, y + head + top);
        let iw = (inner - sides).max(cw);
        let place = |dock: Dock, size: [f32; 2], after: f32, end: bool| -> Option<Rect> {
            let mid = ((inner - size[0]) / 2.0).floor();
            let bx = if !together { mid } else if end { inner - size[0] } else { 0.0 };
            let (px, py) = match dock {
                Dock::Hidden => return None,
                Dock::Top => (x0 + bx, y + head + after),
                Dock::Bottom => (x0 + bx, y0 + body + GAP + after),
                Dock::Left => (x0 + ((left[0] - GAP - size[0]) / 2.0).floor(), y0 + after),
                Dock::Right => (x0 + inner - right[0] + GAP + ((right[0] - GAP - size[0]) / 2.0).floor(), y0 + after),
            };
            Some([px, py, size[0], size[1]])
        };
        let after = if craft == bag && !together { c[1] + GAP } else { 0.0 };
        Some(Layout {
            panel: [x, y, w, h],
            items: [x0 + left[0], y0, iw, rows * ch],
            cols: ((iw / cw).floor() as usize).max(1),
            rows: rows as usize,
            cell_h: ch,
            craft: place(craft, c, 0.0, false),
            craft_tall,
            bag: place(bag, b, after, true),
            unit: u,
        })
    }

    pub fn item(&self, i: usize) -> Rect {
        let [x, y, w, _] = self.items;
        let (col, row) = (i % self.cols, i / self.cols);
        let edge = |c: usize| (c as f32 * w / self.cols as f32).round();
        [x + edge(col), y + row as f32 * self.cell_h, edge(col + 1) - edge(col), self.cell_h]
    }
    pub fn bar(&self) -> Rect {
        [self.items[0] + self.items[2] + 3.0, self.items[1], BAR - 3.0, self.items[3]]
    }
    /// A faixa de cima, que arrasta o painel.
    pub fn grip(&self) -> Rect {
        [self.panel[0], self.panel[1], self.panel[2], GRIP]
    }
    pub fn tool(&self, i: usize) -> Rect {
        let right = self.panel[0] + self.panel[2] - PAD;
        [right - (TOOL_LIST.len() - i) as f32 * 17.0 + 1.0, self.panel[1] + GRIP + 1.0, 16.0, 16.0]
    }
    pub fn search(&self) -> Rect {
        let x = self.panel[0] + PAD;
        [x, self.panel[1] + GRIP + 1.0, self.tool(0)[0] - x - 3.0, 16.0]
    }
    pub fn cell(&self, k: usize) -> Option<Rect> {
        let [x, y, ..] = self.craft?;
        Some([x + (k % 3) as f32 * self.unit, y + (k / 3) as f32 * self.unit, self.unit, self.unit])
    }
    pub fn result(&self) -> Option<Rect> {
        let ([x, y, w, _], g, s) = (self.craft?, 3.0 * self.unit, self.unit + 8.0);
        Some(if self.craft_tall { [x + ((w - s) / 2.0).floor(), y + g + 14.0, s, s] } else { [x + g + 24.0 + ((w - g - 24.0 - s) / 2.0).floor(), y + ((g - s - 10.0) / 2.0).floor(), s, s] })
    }
    pub fn clear(&self) -> Option<Rect> {
        let [x, y, w, _] = self.craft?;
        let g = 3.0 * self.unit;
        Some(if self.craft_tall { [x + w - 10.0, y + g + 3.0, 10.0, 10.0] } else { [x + g + 3.0, y, 10.0, 10.0] })
    }
    /// O botão do livro, embaixo da seta; na coluna, ao lado do resultado.
    pub fn book_button(&self) -> Option<Rect> {
        let ([x, y, ..], r, g) = (self.craft?, self.result()?, 3.0 * self.unit);
        Some(if self.craft_tall { [x, r[1] + 7.0, 13.0, 12.0] } else { [x + g + 2.0, y + g - 18.0, 20.0, 18.0] })
    }
    /// O canto do livro, à esquerda do painel.
    pub fn book(&self, win: [f32; 2]) -> [f32; 2] {
        let [w, h] = livro::SIZE;
        let x = (self.panel[0] - w - 2.0).min(win[0] - w - 2.0).max(livro::TABS);
        [x.floor(), (self.panel[1] + 8.0).min(win[1] - h - 2.0).max(2.0).floor()]
    }
    /// Com o livro aberto, o painel dá licença para a direita, como a bancada do jogo.
    pub fn beside_book(self, win: [f32; 2]) -> Self {
        let need = livro::SIZE[0] + livro::TABS + 2.0;
        let x = self.panel[0].max(need.min(win[0] - self.panel[2] - 2.0)).max(0.0).floor();
        let by = x - self.panel[0];
        self.shift(by)
    }
    fn shift(mut self, by: f32) -> Self {
        for r in [Some(&mut self.panel), Some(&mut self.items), self.craft.as_mut(), self.bag.as_mut()].into_iter().flatten() {
            r[0] += by;
        }
        self
    }

    /// Os espaços do inventário pelo número do jogo: 0..9 a barra, embaixo.
    pub fn slot(&self, s: usize) -> Option<Rect> {
        let ([x, y, ..], u) = (self.bag?, self.unit);
        let row = if s < 9 { 3.0 * u + 4.0 } else { (s / 9 - 1) as f32 * u };
        Some([x + (s % 9) as f32 * u, y + row, u, u])
    }

    /// Que bordas o ponteiro pega para mudar o tamanho: esquerda, direita e embaixo.
    pub fn edges(&self, p: [f32; 2]) -> Option<[bool; 3]> {
        let [x, y, w, h] = self.panel;
        if !inside([x - 3.0, y + GRIP, w + 6.0, h - GRIP + 3.0], p) {
            return None;
        }
        let low = p[1] >= y + h - EDGE;
        // Perto do canto, as duas bordas de uma vez.
        let near = if p[1] >= y + h - 12.0 { 12.0 } else { EDGE };
        let (l, r) = (p[0] < x + if low { near } else { EDGE - 1.0 }, p[0] >= x + w - if low { near } else { EDGE - 1.0 });
        (l || r || low).then_some([l, r, low || (r && p[1] >= y + h - 12.0)])
    }

    /// O quadro das opções: ao lado do painel se couber, para ver a mudança na hora; senão no canto, por cima dele.
    pub fn options(&self, win: [f32; 2], rows: usize) -> Rect {
        let (w, h) = (OPTIONS_W, 20.0 + rows as f32 * OPTION_H + 4.0);
        let [x, y, pw, _] = self.panel;
        let ox = if x + pw + 4.0 + w <= win[0] {
            x + pw + 4.0
        } else if x - 4.0 - w >= 0.0 {
            x - 4.0 - w
        } else {
            (win[0] - w - 2.0).max(0.0)
        };
        [ox, y.min(win[1] - h - 2.0).max(0.0), w, h]
    }

    /// Com as opções abertas: o painel dá licença para o lado quando os dois cabem na janela mas não onde ele está.
    pub fn beside_options(self, win: [f32; 2]) -> Self {
        let [x, _, w, _] = self.panel;
        let room = win[0] - w - OPTIONS_W - 6.0;
        if x > room && x < OPTIONS_W + 4.0 && room >= 0.0 {
            return self.shift(room - x);
        }
        self
    }
}

pub const OPTIONS_W: f32 = 190.0;
pub const OPTION_H: f32 = 17.0;
