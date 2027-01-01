//! As telas dos móveis que guardam itens: cada uma é o próprio móvel aberto, com os espaços nas prateleiras dele.
//!
//! Os espaços, os cliques e os itens são os do jogo; daqui saem só o lugar de cada espaço e a imagem do fundo. Com a tela
//! fechada, nada roda.
use crate::estado::{self, Kind, NS, Pos};
use crate::lock;
use crate::tabela::COLORS;
use crate::tabela_telas::{LAYOUTS, Layout, PAINT};
use mod_api::{ClientHost, DrawContext, Screen, ScreenDrawEvent, ScreenView, Tag};
use std::sync::Mutex;

fn layout(block: &str) -> Option<(&'static Layout, Option<&'static str>)> {
    let (kind, color) = estado::kind(block)?;
    Some((LAYOUTS.iter().find(|l| l.kind == kind)?, color))
}

pub fn screen(block: &str) -> Option<Screen> {
    let (l, _) = layout(block)?;
    Some(Screen {
        width: l.size[0],
        height: l.size[1],
        slots: l.slots.iter().map(|[x, y]| Some(mod_api::ScreenSlot { position: [f32::from(*x), f32::from(*y)], no_item_icon: None })).collect(),
        inventory_x: l.bag[0],
        inventory_y: l.bag[1],
        own_labels: true,
        own_background: true,
        ..Screen::default()
    })
}

pub fn draw(event: &mut ScreenDrawEvent<'_>) {
    let Some((l, color)) = layout(event.block) else { return };
    let [x, y] = event.origin;
    let [w, h] = l.size;
    event.draw.sprite(l.sprite, [0.0, 0.0, w, h], [x, y, w, h], None);
    let Some(paint) = color.and_then(paint_of) else { return };
    // A pintura do móvel e, abaixo dela, a do inventário, que nos móveis pretos é mais clara para o item escuro aparecer.
    let cut = l.bag[1] - 5.0;
    let over = format!("{}_paint", l.sprite);
    event.draw.sprite(&over, [0.0, 0.0, w, cut], [x, y, w, cut], Some(opaque(paint)));
    event.draw.sprite(&over, [0.0, cut, w, h - cut], [x, y + cut, w, h - cut], Some(opaque(bag_paint(paint))));
    if let Some([nx, ny]) = l.name {
        event.draw.sprite(&format!("{NS}screen/cabinet_name"), [0.0, 0.0, 27.0, 8.0], [x + nx, y + ny, 27.0, 8.0], Some(opaque(name_paint(paint))));
    }
}

fn opaque(rgb: u32) -> u32 {
    0xFF00_0000 | rgb
}

fn paint_of(color: &str) -> Option<u32> {
    COLORS.iter().position(|(c, _)| *c == color).map(|i| PAINT[i])
}

fn channels(rgb: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| ((rgb >> s) & 0xFF) as f32)
}

fn mix(rgb: [f32; 3], to: f32, k: f32) -> [f32; 3] {
    rgb.map(|v| v * (1.0 - k) + to * k)
}

fn bag_paint(paint: u32) -> u32 {
    if channels(paint).iter().sum::<f32>() < 140.0 { 0x56616F } else { paint }
}

/// O nome fica claro em cor escura e escuro em cor clara.
fn name_paint(paint: u32) -> u32 {
    let c = channels(paint);
    let dark = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 < 150.0;
    let c = if dark { mix(mix(c, 255.0, 0.24), 255.0, 0.72) } else { mix(c.map(|v| v * 0.62), 0.0, 0.55) };
    c.iter().fold(0, |rgb, v| rgb << 8 | *v as u32)
}

/// O fogão é a fornalha do jogo: o clique diz se a janela que vai abrir é a dele ou a de uma fornalha comum.
static STOVE: Mutex<Option<Pos>> = Mutex::new(None);
/// Quanto da imagem do fogão fica acima da janela da fornalha.
const TOP: f32 = 30.0;

pub fn clicked(pos: Pos, kind: Option<Kind>) {
    *lock(&STOVE) = (kind == Some(Kind::Stove)).then_some(pos);
}

/// O fogão da janela aberta, se for a de um.
pub fn stove(screen: &ScreenView<'_>) -> Option<Pos> {
    if screen.menu == Some("minecraft:furnace") { *lock(&STOVE) } else { None }
}

/// Quanto há de chama, de 0 a 14 pixels, e de seta, de 0 a 24, e se o fogão está aceso.
fn progress(host: &dyn ClientHost, pos: Pos) -> (f32, f32, bool) {
    let Some(level) = host.client_session().client_level() else { return (0.0, 0.0, false) };
    let lit = level.block_state(host, pos).and_then(|s| crate::visual::read(host, s)).is_some_and(|s| s.on("lit"));
    let data = host.block_entity(level, pos).and_then(|e| e.data(host));
    let read = |key: &str| match data.as_ref().and_then(|d| d.get(&key.into())) {
        Some(Tag::Int(v)) => *v as f32,
        Some(Tag::Short(v)) => f32::from(*v),
        _ => 0.0,
    };
    let (flame, arrow) = bars([read("lit_time_remaining"), read("lit_total_time"), read("cooking_time_spent"), read("cooking_total_time")]);
    (if lit && flame == 0.0 { 14.0 } else { flame }, arrow, lit || flame > 0.0)
}
/// As mesmas contas da fornalha do jogo.
pub fn bars([left, whole, done, need]: [f32; 4]) -> (f32, f32) {
    let flame = if left > 0.0 { ((left / if whole > 0.0 { whole } else { 200.0 }).min(1.0) * 13.0).ceil() + 1.0 } else { 0.0 };
    let arrow = if done > 0.0 && need > 0.0 { ((done / need).min(1.0) * 24.0).ceil() } else { 0.0 };
    (flame, arrow)
}
fn stove_sprite(lit: bool) -> &'static str {
    if lit { "modern_house:screen/stove_lit" } else { "modern_house:screen/stove" }
}

/// Por cima do fundo da fornalha e por baixo dos itens.
pub fn draw_stove(host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let Some(pos) = stove(screen) else { return };
    let [x, y, w, h] = screen.rect;
    draw.sprite(stove_sprite(progress(host, pos).2), [0.0, 0.0, w, h + TOP], [x, y - TOP, w, h + TOP], None);
}

/// O jogo desenha a chama, a seta e o título da fornalha dele por cima do fundo, com um quadrado cinza atrás: aqui o fundo do
/// fogão volta nesses lugares, e por cima vão os do fogão.
pub fn finish_stove(host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let Some(pos) = stove(screen) else { return };
    let (flame, arrow, lit) = progress(host, pos);
    let [x, y, w, _] = screen.rect;
    for [px, py, pw, ph] in [[56.0, 36.0, 14.0, 14.0], [79.0, 34.0, 24.0, 16.0], [36.0, 4.0, w - 72.0, 10.0]] {
        draw.sprite(stove_sprite(lit), [px, py + TOP, pw, ph], [x + px, y + py, pw, ph], None);
    }
    if flame > 0.0 {
        draw.sprite("modern_house:screen/stove_flame", [0.0, 14.0 - flame, 14.0, flame], [x + 56.0, y + 50.0 - flame, 14.0, flame], None);
    }
    if arrow > 0.0 {
        draw.sprite("modern_house:screen/stove_arrow", [0.0, 0.0, arrow, 16.0], [x + 79.0, y + 34.0, arrow, 16.0], None);
    }
    let name = host.translate("block.modern_house.stove").unwrap_or_else(|| "Stove".into());
    let left = x + ((w - draw.text_width(&name)) / 2.0).floor();
    draw.text(&name, [left, y + 6.0], 0xFF40_4040, false);
}

/// Um clique nas bocas do fogão: para o jogo elas estão fora da janela, e ele jogaria no chão o item da mão.
pub fn on_burners(screen: &ScreenView<'_>) -> bool {
    let [x, y, w, _] = screen.rect;
    let [mx, my] = screen.mouse;
    stove(screen).is_some() && mx >= x && mx < x + w && my >= y - TOP && my < y
}
