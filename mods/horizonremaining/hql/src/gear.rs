//! The player's equipment (necklace, cloak, belt, gloves) beside them in their inventory, in the
//! place of the off hand, which SkyBlock has no use for.

use crate::data::plain;
use crate::paint::{self, Painter, Rect};
use crate::price::Prices;
use crate::theme;
use crate::ui::{Action, World};
use mod_api::{DrawContext, ItemStack};

/// The first of the four, from the inventory's corner.
const FIRST: [f32; 2] = [77.0, 8.0];
/// The off hand's slot, and where the game has it.
pub const OFF_HAND: usize = 45;
pub const HAND_HOME: [f32; 2] = [77.0, 62.0];
/// Its frame in the game's own background, painted over.
pub fn hide_hand(draw: &mut dyn DrawContext, [x, y, ..]: Rect) {
    draw.fill([x + HAND_HOME[0] - 1.0, y + HAND_HOME[1] - 1.0, 18.0, 18.0], paint::PANEL);
}

/// Which of the four an item is, by the last lines of its description: "LEGENDARY CLOAK".
fn part(lines: &[String]) -> Option<usize> {
    lines.iter().skip(1).rev().take(4).find_map(|line| {
        let line = plain(line);
        line.split_whitespace().find_map(|word| match word {
            "NECKLACE" => Some(0),
            "CLOAK" => Some(1),
            "BELT" => Some(2),
            "GLOVES" | "BRACELET" => Some(3),
            _ => None,
        })
    })
}

#[derive(Default)]
pub struct Gear {
    /// What the pieces were read from.
    from: Vec<String>,
    pieces: [Option<(Option<ItemStack>, Vec<String>)>; 4],
}
impl Gear {
    /// Takes the pieces out of all that the equipment's menu held.
    pub fn read(&mut self, world: &dyn World, prices: &Prices, kept: &[String]) {
        if self.from == kept {
            return;
        }
        *self = Self { from: kept.to_vec(), ..Self::default() };
        for snbt in kept {
            if let Some(thing) = world.thing(snbt, prices)
                && let Some(n) = part(&thing.lines)
                && self.pieces[n].is_none()
            {
                self.pieces[n] = Some((thing.stack, thing.lines));
            }
        }
    }
    pub fn lines(&self, n: usize) -> Option<&[String]> {
        self.pieces.get(n)?.as_ref().map(|piece| &piece.1[..])
    }
    pub fn stack(&self, n: usize) -> Option<&ItemStack> {
        self.pieces.get(n)?.as_ref()?.0.as_ref()
    }
    /// The four slots in the inventory at `rect`, `tints` when rarities show.
    pub fn draw(&self, p: &mut Painter<'_, Action>, [x, y, ..]: Rect, tints: bool) {
        for (n, piece) in self.pieces.iter().enumerate() {
            let at = [x + FIRST[0], y + FIRST[1] + n as f32 * 18.0];
            slot(p.draw, at, p.plain);
            let rect = [at[0], at[1], 16.0, 16.0];
            match piece {
                Some((Some(stack), _)) => {
                    if tints {
                        theme::tint(p.draw, stack, at);
                    }
                    p.draw.gui_draw_item_with(stack, at, Some(""));
                }
                Some((None, lines)) => {
                    let first: String = lines.first().map(|l| plain(l)).unwrap_or_default().chars().take(1).collect();
                    p.centred(&first, rect, paint::SOFT);
                }
                None => {}
            }
            if p.hover(rect) {
                p.draw.fill(rect, 0x60FF_FFFF);
            }
            p.zone([at[0] - 1.0, at[1] - 1.0, 18.0, 18.0], Action::Gear(n));
        }
    }
}

/// An empty slot whose item goes at `x`, `y`: the mod's, or the game's own.
pub fn slot(draw: &mut dyn DrawContext, [x, y]: [f32; 2], plain: bool) {
    let boxes = if plain {
        [([-1.0, -1.0, 18.0, 18.0], paint::WHITE), ([-1.0, -1.0, 17.0, 17.0], 0xFF37_3737), ([0.0, 0.0, 16.0, 16.0], paint::HOLE)]
    } else {
        [([-1.0, -1.0, 18.0, 18.0], paint::EDGE), ([0.0, 0.0, 16.0, 16.0], paint::WELL), ([0.0, 0.0, 16.0, 16.0], paint::WELL)]
    };
    for (rect, colour) in boxes {
        draw.fill([x + rect[0], y + rect[1], rect[2], rect[3]], if plain { colour } else { paint::ink(colour) });
    }
}
