// Workstation Showcase, the Easy Magic bonus side on the client: the re-roll button on the
// enchanting screen (ModEnchantmentScreen.renderRerollButton, 38x27 at the screen's left + 14,
// top + 16), its click (clickMenuButton 4), and the enchanting power around a table
// (ModEnchantmentMenu.getEnchantingPower with Homestead's config: lenient_bookshelves,
// chiseled_bookshelf_enchanting_power FACING). A table on a server (singleplayer's
// integrated server included) gets its offers from the server, so its local shelf count is
// filled here for `menu.info`.
//
// Injected as `crate::game::stations::magic_client` (from src/client.rs). Ported from
// archive/easy-magic (Easy Magic 8.0.1 by Fuzs, lavoide's 0.4.2 native/mixins port).
//
// Local 7da7e25c adaptation: the pointer is read through `GuiPointer::pixel()` when drawing
// and its tooltip, and `GuiPointer::input()` for the click hit test, as the game's own
// draw_station / station_click do (7da7e25c turned `Game::cursor` from a tuple into
// `GuiPointer`). Everything else is the 0.4.2 port unchanged.
use super::*;
use horizon_client::hud::{HudBatch, rgba};

/// The menu button the re-roll sends (a vanilla client sends 0..=2).
pub(crate) const REROLL: i32 = 4;
const BX: f32 = 14.0;
const BY: f32 = 16.0;
const BW: f32 = 38.0;
const BH: f32 = 27.0;

// Sprites drawn for this port by tools/easymagic_sprites.py (not upstream's texture): each as runs of
// same-coloured pixels, (x, y, length, r, g, b, a).
type Runs = &'static [(u8, u8, u8, u8, u8, u8, u8)];
const FRAME_OFF: Runs = &[(1, 0, 36, 28, 25, 21, 255), (0, 1, 1, 28, 25, 21, 255), (1, 1, 36, 66, 60, 50, 255), (37, 1, 1, 28, 25, 21, 255), (0, 2, 1, 28, 25, 21, 255), (1, 2, 1, 66, 60, 50, 255), (2, 2, 34, 58, 52, 44, 255), (36, 2, 1, 48, 43, 36, 255), (37, 2, 1, 28, 25, 21, 255), (0, 3, 1, 28, 25, 21, 255), (1, 3, 1, 66, 60, 50, 255), (2, 3, 34, 58, 52, 44, 255), (36, 3, 1, 48, 43, 36, 255), (37, 3, 1, 28, 25, 21, 255), (0, 4, 1, 28, 25, 21, 255), (1, 4, 1, 66, 60, 50, 255), (2, 4, 34, 58, 52, 44, 255), (36, 4, 1, 48, 43, 36, 255), (37, 4, 1, 28, 25, 21, 255), (0, 5, 1, 28, 25, 21, 255), (1, 5, 1, 66, 60, 50, 255), (2, 5, 34, 58, 52, 44, 255), (36, 5, 1, 48, 43, 36, 255), (37, 5, 1, 28, 25, 21, 255), (0, 6, 1, 28, 25, 21, 255), (1, 6, 1, 66, 60, 50, 255), (2, 6, 34, 58, 52, 44, 255), (36, 6, 1, 48, 43, 36, 255), (37, 6, 1, 28, 25, 21, 255), (0, 7, 1, 28, 25, 21, 255), (1, 7, 1, 66, 60, 50, 255), (2, 7, 34, 58, 52, 44, 255), (36, 7, 1, 48, 43, 36, 255), (37, 7, 1, 28, 25, 21, 255), (0, 8, 1, 28, 25, 21, 255), (1, 8, 1, 66, 60, 50, 255), (2, 8, 34, 58, 52, 44, 255), (36, 8, 1, 48, 43, 36, 255), (37, 8, 1, 28, 25, 21, 255), (0, 9, 1, 28, 25, 21, 255), (1, 9, 1, 66, 60, 50, 255), (2, 9, 34, 58, 52, 44, 255), (36, 9, 1, 48, 43, 36, 255), (37, 9, 1, 28, 25, 21, 255), (0, 10, 1, 28, 25, 21, 255), (1, 10, 1, 66, 60, 50, 255), (2, 10, 34, 58, 52, 44, 255), (36, 10, 1, 48, 43, 36, 255), (37, 10, 1, 28, 25, 21, 255), (0, 11, 1, 28, 25, 21, 255), (1, 11, 1, 66, 60, 50, 255), (2, 11, 34, 58, 52, 44, 255), (36, 11, 1, 48, 43, 36, 255), (37, 11, 1, 28, 25, 21, 255), (0, 12, 1, 28, 25, 21, 255), (1, 12, 1, 66, 60, 50, 255), (2, 12, 34, 58, 52, 44, 255), (36, 12, 1, 48, 43, 36, 255), (37, 12, 1, 28, 25, 21, 255), (0, 13, 1, 28, 25, 21, 255), (1, 13, 1, 66, 60, 50, 255), (2, 13, 34, 58, 52, 44, 255), (36, 13, 1, 48, 43, 36, 255), (37, 13, 1, 28, 25, 21, 255), (0, 14, 1, 28, 25, 21, 255), (1, 14, 1, 66, 60, 50, 255), (2, 14, 34, 58, 52, 44, 255), (36, 14, 1, 48, 43, 36, 255), (37, 14, 1, 28, 25, 21, 255), (0, 15, 1, 28, 25, 21, 255), (1, 15, 1, 66, 60, 50, 255), (2, 15, 34, 58, 52, 44, 255), (36, 15, 1, 48, 43, 36, 255), (37, 15, 1, 28, 25, 21, 255), (0, 16, 1, 28, 25, 21, 255), (1, 16, 1, 66, 60, 50, 255), (2, 16, 34, 58, 52, 44, 255), (36, 16, 1, 48, 43, 36, 255), (37, 16, 1, 28, 25, 21, 255), (0, 17, 1, 28, 25, 21, 255), (1, 17, 1, 66, 60, 50, 255), (2, 17, 34, 58, 52, 44, 255), (36, 17, 1, 48, 43, 36, 255), (37, 17, 1, 28, 25, 21, 255), (0, 18, 1, 28, 25, 21, 255), (1, 18, 1, 66, 60, 50, 255), (2, 18, 34, 58, 52, 44, 255), (36, 18, 1, 48, 43, 36, 255), (37, 18, 1, 28, 25, 21, 255), (0, 19, 1, 28, 25, 21, 255), (1, 19, 1, 66, 60, 50, 255), (2, 19, 34, 58, 52, 44, 255), (36, 19, 1, 48, 43, 36, 255), (37, 19, 1, 28, 25, 21, 255), (0, 20, 1, 28, 25, 21, 255), (1, 20, 1, 66, 60, 50, 255), (2, 20, 34, 58, 52, 44, 255), (36, 20, 1, 48, 43, 36, 255), (37, 20, 1, 28, 25, 21, 255), (0, 21, 1, 28, 25, 21, 255), (1, 21, 1, 66, 60, 50, 255), (2, 21, 34, 58, 52, 44, 255), (36, 21, 1, 48, 43, 36, 255), (37, 21, 1, 28, 25, 21, 255), (0, 22, 1, 28, 25, 21, 255), (1, 22, 1, 66, 60, 50, 255), (2, 22, 34, 58, 52, 44, 255), (36, 22, 1, 48, 43, 36, 255), (37, 22, 1, 28, 25, 21, 255), (0, 23, 1, 28, 25, 21, 255), (1, 23, 1, 66, 60, 50, 255), (2, 23, 34, 58, 52, 44, 255), (36, 23, 1, 48, 43, 36, 255), (37, 23, 1, 28, 25, 21, 255), (0, 24, 1, 28, 25, 21, 255), (1, 24, 1, 66, 60, 50, 255), (2, 24, 34, 58, 52, 44, 255), (36, 24, 1, 48, 43, 36, 255), (37, 24, 1, 28, 25, 21, 255), (0, 25, 1, 28, 25, 21, 255), (1, 25, 1, 66, 60, 50, 255), (2, 25, 35, 48, 43, 36, 255), (37, 25, 1, 28, 25, 21, 255), (1, 26, 36, 28, 25, 21, 255)];
const FRAME_ON: Runs = &[(1, 0, 36, 40, 33, 25, 255), (0, 1, 1, 40, 33, 25, 255), (1, 1, 36, 206, 184, 146, 255), (37, 1, 1, 40, 33, 25, 255), (0, 2, 1, 40, 33, 25, 255), (1, 2, 1, 206, 184, 146, 255), (2, 2, 34, 150, 128, 98, 255), (36, 2, 1, 98, 82, 62, 255), (37, 2, 1, 40, 33, 25, 255), (0, 3, 1, 40, 33, 25, 255), (1, 3, 1, 206, 184, 146, 255), (2, 3, 34, 150, 128, 98, 255), (36, 3, 1, 98, 82, 62, 255), (37, 3, 1, 40, 33, 25, 255), (0, 4, 1, 40, 33, 25, 255), (1, 4, 1, 206, 184, 146, 255), (2, 4, 34, 150, 128, 98, 255), (36, 4, 1, 98, 82, 62, 255), (37, 4, 1, 40, 33, 25, 255), (0, 5, 1, 40, 33, 25, 255), (1, 5, 1, 206, 184, 146, 255), (2, 5, 34, 150, 128, 98, 255), (36, 5, 1, 98, 82, 62, 255), (37, 5, 1, 40, 33, 25, 255), (0, 6, 1, 40, 33, 25, 255), (1, 6, 1, 206, 184, 146, 255), (2, 6, 34, 150, 128, 98, 255), (36, 6, 1, 98, 82, 62, 255), (37, 6, 1, 40, 33, 25, 255), (0, 7, 1, 40, 33, 25, 255), (1, 7, 1, 206, 184, 146, 255), (2, 7, 34, 150, 128, 98, 255), (36, 7, 1, 98, 82, 62, 255), (37, 7, 1, 40, 33, 25, 255), (0, 8, 1, 40, 33, 25, 255), (1, 8, 1, 206, 184, 146, 255), (2, 8, 34, 150, 128, 98, 255), (36, 8, 1, 98, 82, 62, 255), (37, 8, 1, 40, 33, 25, 255), (0, 9, 1, 40, 33, 25, 255), (1, 9, 1, 206, 184, 146, 255), (2, 9, 34, 150, 128, 98, 255), (36, 9, 1, 98, 82, 62, 255), (37, 9, 1, 40, 33, 25, 255), (0, 10, 1, 40, 33, 25, 255), (1, 10, 1, 206, 184, 146, 255), (2, 10, 34, 150, 128, 98, 255), (36, 10, 1, 98, 82, 62, 255), (37, 10, 1, 40, 33, 25, 255), (0, 11, 1, 40, 33, 25, 255), (1, 11, 1, 206, 184, 146, 255), (2, 11, 34, 150, 128, 98, 255), (36, 11, 1, 98, 82, 62, 255), (37, 11, 1, 40, 33, 25, 255), (0, 12, 1, 40, 33, 25, 255), (1, 12, 1, 206, 184, 146, 255), (2, 12, 34, 150, 128, 98, 255), (36, 12, 1, 98, 82, 62, 255), (37, 12, 1, 40, 33, 25, 255), (0, 13, 1, 40, 33, 25, 255), (1, 13, 1, 206, 184, 146, 255), (2, 13, 34, 150, 128, 98, 255), (36, 13, 1, 98, 82, 62, 255), (37, 13, 1, 40, 33, 25, 255), (0, 14, 1, 40, 33, 25, 255), (1, 14, 1, 206, 184, 146, 255), (2, 14, 34, 150, 128, 98, 255), (36, 14, 1, 98, 82, 62, 255), (37, 14, 1, 40, 33, 25, 255), (0, 15, 1, 40, 33, 25, 255), (1, 15, 1, 206, 184, 146, 255), (2, 15, 34, 150, 128, 98, 255), (36, 15, 1, 98, 82, 62, 255), (37, 15, 1, 40, 33, 25, 255), (0, 16, 1, 40, 33, 25, 255), (1, 16, 1, 206, 184, 146, 255), (2, 16, 34, 150, 128, 98, 255), (36, 16, 1, 98, 82, 62, 255), (37, 16, 1, 40, 33, 25, 255), (0, 17, 1, 40, 33, 25, 255), (1, 17, 1, 206, 184, 146, 255), (2, 17, 34, 150, 128, 98, 255), (36, 17, 1, 98, 82, 62, 255), (37, 17, 1, 40, 33, 25, 255), (0, 18, 1, 40, 33, 25, 255), (1, 18, 1, 206, 184, 146, 255), (2, 18, 34, 150, 128, 98, 255), (36, 18, 1, 98, 82, 62, 255), (37, 18, 1, 40, 33, 25, 255), (0, 19, 1, 40, 33, 25, 255), (1, 19, 1, 206, 184, 146, 255), (2, 19, 34, 150, 128, 98, 255), (36, 19, 1, 98, 82, 62, 255), (37, 19, 1, 40, 33, 25, 255), (0, 20, 1, 40, 33, 25, 255), (1, 20, 1, 206, 184, 146, 255), (2, 20, 34, 150, 128, 98, 255), (36, 20, 1, 98, 82, 62, 255), (37, 20, 1, 40, 33, 25, 255), (0, 21, 1, 40, 33, 25, 255), (1, 21, 1, 206, 184, 146, 255), (2, 21, 34, 150, 128, 98, 255), (36, 21, 1, 98, 82, 62, 255), (37, 21, 1, 40, 33, 25, 255), (0, 22, 1, 40, 33, 25, 255), (1, 22, 1, 206, 184, 146, 255), (2, 22, 34, 150, 128, 98, 255), (36, 22, 1, 98, 82, 62, 255), (37, 22, 1, 40, 33, 25, 255), (0, 23, 1, 40, 33, 25, 255), (1, 23, 1, 206, 184, 146, 255), (2, 23, 34, 150, 128, 98, 255), (36, 23, 1, 98, 82, 62, 255), (37, 23, 1, 40, 33, 25, 255), (0, 24, 1, 40, 33, 25, 255), (1, 24, 1, 206, 184, 146, 255), (2, 24, 34, 150, 128, 98, 255), (36, 24, 1, 98, 82, 62, 255), (37, 24, 1, 40, 33, 25, 255), (0, 25, 1, 40, 33, 25, 255), (1, 25, 1, 206, 184, 146, 255), (2, 25, 35, 98, 82, 62, 255), (37, 25, 1, 40, 33, 25, 255), (1, 26, 36, 40, 33, 25, 255)];
const FRAME_HOVER: Runs = &[(1, 0, 36, 44, 26, 52, 255), (0, 1, 1, 44, 26, 52, 255), (1, 1, 36, 214, 172, 230, 255), (37, 1, 1, 44, 26, 52, 255), (0, 2, 1, 44, 26, 52, 255), (1, 2, 1, 214, 172, 230, 255), (2, 2, 34, 150, 104, 170, 255), (36, 2, 1, 98, 62, 116, 255), (37, 2, 1, 44, 26, 52, 255), (0, 3, 1, 44, 26, 52, 255), (1, 3, 1, 214, 172, 230, 255), (2, 3, 34, 150, 104, 170, 255), (36, 3, 1, 98, 62, 116, 255), (37, 3, 1, 44, 26, 52, 255), (0, 4, 1, 44, 26, 52, 255), (1, 4, 1, 214, 172, 230, 255), (2, 4, 34, 150, 104, 170, 255), (36, 4, 1, 98, 62, 116, 255), (37, 4, 1, 44, 26, 52, 255), (0, 5, 1, 44, 26, 52, 255), (1, 5, 1, 214, 172, 230, 255), (2, 5, 34, 150, 104, 170, 255), (36, 5, 1, 98, 62, 116, 255), (37, 5, 1, 44, 26, 52, 255), (0, 6, 1, 44, 26, 52, 255), (1, 6, 1, 214, 172, 230, 255), (2, 6, 34, 150, 104, 170, 255), (36, 6, 1, 98, 62, 116, 255), (37, 6, 1, 44, 26, 52, 255), (0, 7, 1, 44, 26, 52, 255), (1, 7, 1, 214, 172, 230, 255), (2, 7, 34, 150, 104, 170, 255), (36, 7, 1, 98, 62, 116, 255), (37, 7, 1, 44, 26, 52, 255), (0, 8, 1, 44, 26, 52, 255), (1, 8, 1, 214, 172, 230, 255), (2, 8, 34, 150, 104, 170, 255), (36, 8, 1, 98, 62, 116, 255), (37, 8, 1, 44, 26, 52, 255), (0, 9, 1, 44, 26, 52, 255), (1, 9, 1, 214, 172, 230, 255), (2, 9, 34, 150, 104, 170, 255), (36, 9, 1, 98, 62, 116, 255), (37, 9, 1, 44, 26, 52, 255), (0, 10, 1, 44, 26, 52, 255), (1, 10, 1, 214, 172, 230, 255), (2, 10, 34, 150, 104, 170, 255), (36, 10, 1, 98, 62, 116, 255), (37, 10, 1, 44, 26, 52, 255), (0, 11, 1, 44, 26, 52, 255), (1, 11, 1, 214, 172, 230, 255), (2, 11, 34, 150, 104, 170, 255), (36, 11, 1, 98, 62, 116, 255), (37, 11, 1, 44, 26, 52, 255), (0, 12, 1, 44, 26, 52, 255), (1, 12, 1, 214, 172, 230, 255), (2, 12, 34, 150, 104, 170, 255), (36, 12, 1, 98, 62, 116, 255), (37, 12, 1, 44, 26, 52, 255), (0, 13, 1, 44, 26, 52, 255), (1, 13, 1, 214, 172, 230, 255), (2, 13, 34, 150, 104, 170, 255), (36, 13, 1, 98, 62, 116, 255), (37, 13, 1, 44, 26, 52, 255), (0, 14, 1, 44, 26, 52, 255), (1, 14, 1, 214, 172, 230, 255), (2, 14, 34, 150, 104, 170, 255), (36, 14, 1, 98, 62, 116, 255), (37, 14, 1, 44, 26, 52, 255), (0, 15, 1, 44, 26, 52, 255), (1, 15, 1, 214, 172, 230, 255), (2, 15, 34, 150, 104, 170, 255), (36, 15, 1, 98, 62, 116, 255), (37, 15, 1, 44, 26, 52, 255), (0, 16, 1, 44, 26, 52, 255), (1, 16, 1, 214, 172, 230, 255), (2, 16, 34, 150, 104, 170, 255), (36, 16, 1, 98, 62, 116, 255), (37, 16, 1, 44, 26, 52, 255), (0, 17, 1, 44, 26, 52, 255), (1, 17, 1, 214, 172, 230, 255), (2, 17, 34, 150, 104, 170, 255), (36, 17, 1, 98, 62, 116, 255), (37, 17, 1, 44, 26, 52, 255), (0, 18, 1, 44, 26, 52, 255), (1, 18, 1, 214, 172, 230, 255), (2, 18, 34, 150, 104, 170, 255), (36, 18, 1, 98, 62, 116, 255), (37, 18, 1, 44, 26, 52, 255), (0, 19, 1, 44, 26, 52, 255), (1, 19, 1, 214, 172, 230, 255), (2, 19, 34, 150, 104, 170, 255), (36, 19, 1, 98, 62, 116, 255), (37, 19, 1, 44, 26, 52, 255), (0, 20, 1, 44, 26, 52, 255), (1, 20, 1, 214, 172, 230, 255), (2, 20, 34, 150, 104, 170, 255), (36, 20, 1, 98, 62, 116, 255), (37, 20, 1, 44, 26, 52, 255), (0, 21, 1, 44, 26, 52, 255), (1, 21, 1, 214, 172, 230, 255), (2, 21, 34, 150, 104, 170, 255), (36, 21, 1, 98, 62, 116, 255), (37, 21, 1, 44, 26, 52, 255), (0, 22, 1, 44, 26, 52, 255), (1, 22, 1, 214, 172, 230, 255), (2, 22, 34, 150, 104, 170, 255), (36, 22, 1, 98, 62, 116, 255), (37, 22, 1, 44, 26, 52, 255), (0, 23, 1, 44, 26, 52, 255), (1, 23, 1, 214, 172, 230, 255), (2, 23, 34, 150, 104, 170, 255), (36, 23, 1, 98, 62, 116, 255), (37, 23, 1, 44, 26, 52, 255), (0, 24, 1, 44, 26, 52, 255), (1, 24, 1, 214, 172, 230, 255), (2, 24, 34, 150, 104, 170, 255), (36, 24, 1, 98, 62, 116, 255), (37, 24, 1, 44, 26, 52, 255), (0, 25, 1, 44, 26, 52, 255), (1, 25, 1, 214, 172, 230, 255), (2, 25, 35, 98, 62, 116, 255), (37, 25, 1, 44, 26, 52, 255), (1, 26, 36, 44, 26, 52, 255)];
const ICON_OFF: Runs = &[(9, 0, 1, 44, 40, 33, 255), (6, 1, 3, 44, 40, 33, 255), (10, 1, 1, 44, 40, 33, 255), (13, 1, 1, 44, 40, 33, 255), (4, 2, 4, 44, 40, 33, 255), (10, 2, 2, 44, 40, 33, 255), (13, 2, 1, 44, 40, 33, 255), (3, 3, 5, 44, 40, 33, 255), (10, 3, 4, 44, 40, 33, 255), (2, 4, 3, 44, 40, 33, 255), (11, 4, 3, 44, 40, 33, 255), (2, 5, 2, 44, 40, 33, 255), (1, 6, 3, 44, 40, 33, 255), (13, 6, 1, 44, 40, 33, 255), (1, 7, 3, 44, 40, 33, 255), (11, 7, 3, 44, 40, 33, 255), (1, 8, 3, 44, 40, 33, 255), (11, 8, 3, 44, 40, 33, 255), (2, 9, 2, 44, 40, 33, 255), (11, 9, 2, 44, 40, 33, 255), (2, 10, 3, 44, 40, 33, 255), (10, 10, 3, 44, 40, 33, 255), (3, 11, 9, 44, 40, 33, 255), (4, 12, 7, 44, 40, 33, 255), (6, 13, 3, 44, 40, 33, 255)];
const ICON_ON: Runs = &[(9, 0, 1, 70, 58, 42, 255), (6, 1, 3, 70, 58, 42, 255), (10, 1, 1, 70, 58, 42, 255), (13, 1, 1, 70, 58, 42, 255), (4, 2, 4, 70, 58, 42, 255), (10, 2, 2, 70, 58, 42, 255), (13, 2, 1, 70, 58, 42, 255), (3, 3, 5, 70, 58, 42, 255), (10, 3, 4, 70, 58, 42, 255), (2, 4, 3, 70, 58, 42, 255), (11, 4, 3, 70, 58, 42, 255), (2, 5, 2, 70, 58, 42, 255), (1, 6, 3, 70, 58, 42, 255), (13, 6, 1, 70, 58, 42, 255), (1, 7, 3, 70, 58, 42, 255), (11, 7, 3, 70, 58, 42, 255), (1, 8, 3, 70, 58, 42, 255), (11, 8, 3, 70, 58, 42, 255), (2, 9, 2, 70, 58, 42, 255), (11, 9, 2, 70, 58, 42, 255), (2, 10, 3, 70, 58, 42, 255), (10, 10, 3, 70, 58, 42, 255), (3, 11, 9, 70, 58, 42, 255), (4, 12, 7, 70, 58, 42, 255), (6, 13, 3, 70, 58, 42, 255)];
const ICON_HOVER: Runs = &[(9, 0, 1, 255, 236, 120, 255), (6, 1, 3, 255, 236, 120, 255), (10, 1, 1, 255, 236, 120, 255), (13, 1, 1, 255, 236, 120, 255), (4, 2, 4, 255, 236, 120, 255), (10, 2, 2, 255, 236, 120, 255), (13, 2, 1, 255, 236, 120, 255), (3, 3, 5, 255, 236, 120, 255), (10, 3, 4, 255, 236, 120, 255), (2, 4, 3, 255, 236, 120, 255), (11, 4, 3, 255, 236, 120, 255), (2, 5, 2, 255, 236, 120, 255), (1, 6, 3, 255, 236, 120, 255), (13, 6, 1, 255, 236, 120, 255), (1, 7, 3, 255, 236, 120, 255), (11, 7, 3, 255, 236, 120, 255), (1, 8, 3, 255, 236, 120, 255), (11, 8, 3, 255, 236, 120, 255), (2, 9, 2, 255, 236, 120, 255), (11, 9, 2, 255, 236, 120, 255), (2, 10, 3, 255, 236, 120, 255), (10, 10, 3, 255, 236, 120, 255), (3, 11, 9, 255, 236, 120, 255), (4, 12, 7, 255, 236, 120, 255), (6, 13, 3, 255, 236, 120, 255)];
const XP_ORB: Runs = &[(5, 0, 2, 40, 70, 20, 255), (3, 1, 2, 40, 70, 20, 255), (5, 1, 2, 120, 210, 70, 255), (7, 1, 2, 40, 70, 20, 255), (2, 2, 1, 40, 70, 20, 255), (3, 2, 6, 120, 210, 70, 255), (9, 2, 1, 40, 70, 20, 255), (1, 3, 1, 40, 70, 20, 255), (2, 3, 2, 120, 210, 70, 255), (4, 3, 1, 220, 255, 170, 255), (5, 3, 5, 120, 210, 70, 255), (10, 3, 1, 40, 70, 20, 255), (1, 4, 1, 40, 70, 20, 255), (2, 4, 1, 120, 210, 70, 255), (3, 4, 2, 220, 255, 170, 255), (5, 4, 5, 120, 210, 70, 255), (10, 4, 1, 40, 70, 20, 255), (0, 5, 1, 40, 70, 20, 255), (1, 5, 10, 120, 210, 70, 255), (11, 5, 1, 40, 70, 20, 255), (0, 6, 1, 40, 70, 20, 255), (1, 6, 10, 120, 210, 70, 255), (11, 6, 1, 40, 70, 20, 255), (1, 7, 1, 40, 70, 20, 255), (2, 7, 8, 120, 210, 70, 255), (10, 7, 1, 40, 70, 20, 255), (1, 8, 1, 40, 70, 20, 255), (2, 8, 8, 120, 210, 70, 255), (10, 8, 1, 40, 70, 20, 255), (2, 9, 1, 40, 70, 20, 255), (3, 9, 6, 120, 210, 70, 255), (9, 9, 1, 40, 70, 20, 255), (3, 10, 2, 40, 70, 20, 255), (5, 10, 2, 120, 210, 70, 255), (7, 10, 2, 40, 70, 20, 255), (5, 11, 2, 40, 70, 20, 255)];
const XP_ORB_OFF: Runs = &[(5, 0, 2, 36, 44, 30, 255), (3, 1, 2, 36, 44, 30, 255), (5, 1, 2, 84, 112, 70, 255), (7, 1, 2, 36, 44, 30, 255), (2, 2, 1, 36, 44, 30, 255), (3, 2, 6, 84, 112, 70, 255), (9, 2, 1, 36, 44, 30, 255), (1, 3, 1, 36, 44, 30, 255), (2, 3, 2, 84, 112, 70, 255), (4, 3, 1, 130, 150, 110, 255), (5, 3, 5, 84, 112, 70, 255), (10, 3, 1, 36, 44, 30, 255), (1, 4, 1, 36, 44, 30, 255), (2, 4, 1, 84, 112, 70, 255), (3, 4, 2, 130, 150, 110, 255), (5, 4, 5, 84, 112, 70, 255), (10, 4, 1, 36, 44, 30, 255), (0, 5, 1, 36, 44, 30, 255), (1, 5, 10, 84, 112, 70, 255), (11, 5, 1, 36, 44, 30, 255), (0, 6, 1, 36, 44, 30, 255), (1, 6, 10, 84, 112, 70, 255), (11, 6, 1, 36, 44, 30, 255), (1, 7, 1, 36, 44, 30, 255), (2, 7, 8, 84, 112, 70, 255), (10, 7, 1, 36, 44, 30, 255), (1, 8, 1, 36, 44, 30, 255), (2, 8, 8, 84, 112, 70, 255), (10, 8, 1, 36, 44, 30, 255), (2, 9, 1, 36, 44, 30, 255), (3, 9, 6, 84, 112, 70, 255), (9, 9, 1, 36, 44, 30, 255), (3, 10, 2, 36, 44, 30, 255), (5, 10, 2, 84, 112, 70, 255), (7, 10, 2, 36, 44, 30, 255), (5, 11, 2, 36, 44, 30, 255)];
const LAPIS_ORB: Runs = &[(5, 1, 2, 14, 26, 70, 255), (4, 2, 1, 14, 26, 70, 255), (5, 2, 2, 52, 96, 200, 255), (7, 2, 1, 14, 26, 70, 255), (3, 3, 1, 14, 26, 70, 255), (4, 3, 1, 52, 96, 200, 255), (5, 3, 1, 190, 210, 250, 255), (6, 3, 2, 52, 96, 200, 255), (8, 3, 1, 14, 26, 70, 255), (2, 4, 1, 14, 26, 70, 255), (3, 4, 1, 52, 96, 200, 255), (4, 4, 2, 190, 210, 250, 255), (6, 4, 3, 52, 96, 200, 255), (9, 4, 1, 14, 26, 70, 255), (1, 5, 1, 14, 26, 70, 255), (2, 5, 8, 52, 96, 200, 255), (10, 5, 1, 14, 26, 70, 255), (1, 6, 1, 14, 26, 70, 255), (2, 6, 8, 52, 96, 200, 255), (10, 6, 1, 14, 26, 70, 255), (2, 7, 1, 14, 26, 70, 255), (3, 7, 6, 52, 96, 200, 255), (9, 7, 1, 14, 26, 70, 255), (3, 8, 1, 14, 26, 70, 255), (4, 8, 4, 52, 96, 200, 255), (8, 8, 1, 14, 26, 70, 255), (4, 9, 1, 14, 26, 70, 255), (5, 9, 2, 52, 96, 200, 255), (7, 9, 1, 14, 26, 70, 255), (5, 10, 2, 14, 26, 70, 255)];
const LAPIS_ORB_OFF: Runs = &[(5, 1, 2, 20, 26, 44, 255), (4, 2, 1, 20, 26, 44, 255), (5, 2, 2, 44, 64, 110, 255), (7, 2, 1, 20, 26, 44, 255), (3, 3, 1, 20, 26, 44, 255), (4, 3, 1, 44, 64, 110, 255), (5, 3, 1, 90, 106, 140, 255), (6, 3, 2, 44, 64, 110, 255), (8, 3, 1, 20, 26, 44, 255), (2, 4, 1, 20, 26, 44, 255), (3, 4, 1, 44, 64, 110, 255), (4, 4, 2, 90, 106, 140, 255), (6, 4, 3, 44, 64, 110, 255), (9, 4, 1, 20, 26, 44, 255), (1, 5, 1, 20, 26, 44, 255), (2, 5, 8, 44, 64, 110, 255), (10, 5, 1, 20, 26, 44, 255), (1, 6, 1, 20, 26, 44, 255), (2, 6, 8, 44, 64, 110, 255), (10, 6, 1, 20, 26, 44, 255), (2, 7, 1, 20, 26, 44, 255), (3, 7, 6, 44, 64, 110, 255), (9, 7, 1, 20, 26, 44, 255), (3, 8, 1, 20, 26, 44, 255), (4, 8, 4, 44, 64, 110, 255), (8, 8, 1, 20, 26, 44, 255), (4, 9, 1, 20, 26, 44, 255), (5, 9, 2, 44, 64, 110, 255), (7, 9, 1, 20, 26, 44, 255), (5, 10, 2, 20, 26, 44, 255)];

fn sprite(batch: &mut HudBatch, game: &Game<'_>, x: f32, y: f32, runs: Runs) {
    for &(rx, ry, n, r, g, b, a) in runs {
        batch.fill(
            &game.gui.atlas,
            x + f32::from(rx),
            y + f32::from(ry),
            f32::from(n),
            1.0,
            rgba(r, g, b, a),
        );
    }
}

/// PlayerExperienceHelper.getTotalExperience: the points of the levels plus the bar.
pub(crate) fn total_xp(level: i32, progress: f32) -> i32 {
    let levels = if level < 17 {
        level * level + 6 * level
    } else if level < 32 {
        (2.5 * (level * level) as f32 - 40.5 * level as f32 + 360.0) as i32
    } else {
        (4.5 * (level * level) as f32 - 162.5 * level as f32 + 2220.0) as i32
    };
    levels + (horizon_client::entities::Experience::needed(level) as f32 * progress) as i32
}

/// ModEnchantmentMenu.canUseReroll: an item in the table with an offer.
fn can_reroll(game: &Game<'_>) -> bool {
    mod_workstation_showcase::easy_magic().reroll_enchantments
        && game.station.as_ref().is_some_and(|s| {
            s.kind == Kind::Enchanting
                && s.inputs[0].is_some()
                && s.offers.costs.iter().any(|c| *c > 0)
        })
}
/// Not "invalid": creative, or the lapis and the points.
fn affordable(game: &Game<'_>) -> bool {
    let lapis = game
        .station
        .as_ref()
        .and_then(|s| s.inputs[1].as_ref())
        .map_or(0, |l| l.count);
    mod_workstation_showcase::easy_magic().reroll_affordable(
        game.creative,
        lapis,
        total_xp(game.experience.level, game.experience.progress),
    )
}
fn on_button(local: (f32, f32)) -> bool {
    local.0 > BX && local.0 <= BX + BW && local.1 > BY && local.1 <= BY + BH
}

thread_local! {
    static DRAWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The screen (draw_station re-entered), then the button, its two cost orbs and its tooltip.
pub(crate) fn draw(game: &mut Game<'_>, batch: &mut HudBatch) -> Option<bool> {
    if DRAWING.with(|d| d.get()) {
        return None;
    }
    DRAWING.with(|d| d.set(true));
    let shown = game.draw_station(batch);
    DRAWING.with(|d| d.set(false));
    if !shown || game.station.as_ref().is_none_or(|s| s.kind != Kind::Enchanting) {
        return Some(shown);
    }
    let em = mod_workstation_showcase::easy_magic();
    if !em.reroll_enchantments {
        return Some(shown);
    }
    let (ox, oy) = game.inventory_origin(batch);
    let (cx, cy) = game.cursor.pixel();
    let local = (cx - ox, cy - oy);
    let hover = on_button(local);
    let usable = can_reroll(game);
    let ok = affordable(game);
    let (x, y) = (ox + BX, oy + BY);
    let frame = if usable && ok {
        if hover { FRAME_HOVER } else { FRAME_ON }
    } else {
        FRAME_OFF
    };
    sprite(batch, game, x, y, frame);
    if usable {
        let icon = if !ok {
            ICON_OFF
        } else if hover {
            ICON_HOVER
        } else {
            ICON_ON
        };
        sprite(batch, game, x + 3.0, y + 6.0, icon);
        let atlas = &game.gui.atlas;
        let orb = |batch: &mut HudBatch, oy2: f32, runs: Runs, cost: String, color| {
            sprite(batch, game, x + 20.0, y + oy2, runs);
            let (tx, ty) = (x + 28.0 - HudBatch::text_width(atlas, &cost) / 2.0, y + oy2 + 3.0);
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                batch.text(atlas, &cost, tx + dx, ty + dy, rgba(0, 0, 0, 255), false);
            }
            batch.text(atlas, &cost, tx, ty, color, false);
        };
        let red = rgba(255, 85, 85, 255);
        if em.reroll_experience_points_cost > 0 {
            orb(
                batch,
                13.0,
                if ok { XP_ORB } else { XP_ORB_OFF },
                em.reroll_experience_points_cost.to_string(),
                if ok { rgba(85, 255, 85, 255) } else { red },
            );
        }
        if em.reroll_catalyst_cost > 0 {
            orb(
                batch,
                1.0,
                if ok { LAPIS_ORB } else { LAPIS_ORB_OFF },
                em.reroll_catalyst_cost.to_string(),
                if ok { rgba(85, 85, 255, 255) } else { red },
            );
        }
    }
    if hover && usable && game.carried.is_none() {
        let gray = 0xFFAA_AAAA_u32;
        let mut lines = vec![(
            horizon_client::lang::get_or("container.enchant.reroll", "Reroll enchantments"),
            gray,
        )];
        if !game.creative {
            let lapis = game
                .station
                .as_ref()
                .and_then(|s| s.inputs[1].as_ref())
                .map_or(0, |l| l.count);
            let points = total_xp(game.experience.level, game.experience.progress);
            let shade = |enough: bool| if enough { gray } else { 0xFFFF_5555_u32 };
            let mut costs = false;
            if em.reroll_catalyst_cost > 0 {
                costs = true;
                let line = if em.reroll_catalyst_cost == 1 {
                    horizon_client::lang::get_or("container.enchant.lapis.one", "1 Lapis Lazuli")
                } else {
                    horizon_client::lang::get_or("container.enchant.lapis.many", "%s Lapis Lazuli")
                        .replace("%s", &em.reroll_catalyst_cost.to_string())
                };
                lines.push((line, shade(lapis >= em.reroll_catalyst_cost)));
            }
            if em.reroll_experience_points_cost > 0 {
                costs = true;
                lines.push((
                    horizon_client::lang::get_or(
                        "container.enchant.experience.many",
                        "%s Experience Points",
                    )
                    .replace("%s", &em.reroll_experience_points_cost.to_string()),
                    shade(points >= em.reroll_experience_points_cost),
                ));
            }
            if costs {
                lines.insert(1, (String::new(), gray));
            }
        }
        game.draw_tooltip_lines(batch, &lines, cx, cy);
    }
    Some(shown)
}

/// ModEnchantmentScreen.mouseClicked: a left click on a usable button sends button 4 and
/// clicks. None leaves the click to the screen.
pub(crate) fn click(game: &mut Game<'_>, right: bool) -> Option<bool> {
    if right || game.station.as_ref().is_none_or(|s| s.kind != Kind::Enchanting) {
        return None;
    }
    if !mod_workstation_showcase::easy_magic().reroll_enchantments {
        return None;
    }
    let size = game.renderer.as_ref().map(|r| [r.config.width, r.config.height])?;
    let batch = HudBatch::new(size, game.settings.gui_scale_inputs());
    let (ox, oy) = game.inventory_origin(&batch);
    let (cx, cy) = game.cursor.input();
    if !on_button((cx - ox, cy - oy)) {
        return None;
    }
    if !can_reroll(game) || !affordable(game) {
        return Some(true);
    }
    game.audio.play("minecraft:ui.button.click", None, 0.25, 1.0);
    game.remote_station_button(REROLL);
    Some(true)
}

/// isValidBookShelf with lenient_bookshelves: a bookshelf two blocks out (vanilla's ring) counts
/// unless the block half way is a full block (a torch or a carpet is fine). Bebpm, when enabled,
/// counts first and this doesn't run.
pub(crate) fn power(game: &Game<'_>, pos: [i32; 3]) -> i32 {
    let tags = &game.items().block_tags;
    let facts = game.res.facts();
    let Some(providers) = tags.get("minecraft:enchantment_power_provider") else {
        return 0;
    };
    horizon_client::stations::bookshelf_offsets()
        .into_iter()
        .filter(|o| {
            let p = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
            let m = [pos[0] + o[0] / 2, pos[1] + o[1], pos[2] + o[2] / 2];
            providers.contains(&*facts.get(game.world.block(p[0], p[1], p[2])).name)
                && !facts.get(game.world.block(m[0], m[1], m[2])).full_collision
        })
        .count() as i32
}

/// ChiseledBookshelfHelper.findValidBooks with FACING, added to whichever count ran: a third of
/// the books in the chiseled bookshelves two blocks out that face the table, with no full
/// block half way.
pub(crate) fn chiseled_power(game: &Game<'_>, pos: [i32; 3]) -> i32 {
    let em = mod_workstation_showcase::easy_magic();
    if em.chiseled_bookshelf_enchanting_power == mod_workstation_showcase::ChiseledPower::None {
        return 0;
    }
    let facts = game.res.facts();
    let reg = game.pack.assets.registry;
    let mut books = 0;
    for o in horizon_client::stations::bookshelf_offsets() {
        let p = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
        let state = game.world.block(p[0], p[1], p[2]);
        if &*facts.get(state).name != "minecraft:chiseled_bookshelf" {
            continue;
        }
        let Some(st) = reg.state(state) else { continue };
        // The shelf's front faces the table: facing.getOpposite() points back along the offset.
        let toward = match st.properties.get("facing").map(String::as_str) {
            Some("north") => o[2] == 2,
            Some("south") => o[2] == -2,
            Some("west") => o[0] == 2,
            Some("east") => o[0] == -2,
            _ => false,
        };
        let m = [pos[0] + o[0] / 2, pos[1] + o[1], pos[2] + o[2] / 2];
        let mid_state = game.world.block(m[0], m[1], m[2]);
        let mid_ok = if em.lenient_bookshelves {
            !facts.get(mid_state).full_collision
        } else {
            game.items()
                .block_tags
                .get("minecraft:enchantment_power_transmitter")
                .is_some_and(|tag| tag.contains(&*facts.get(mid_state).name))
        };
        if !mid_ok
            || (em.chiseled_bookshelf_enchanting_power
                == mod_workstation_showcase::ChiseledPower::Facing
                && !toward)
        {
            continue;
        }
        books += (0..6)
            .filter(|i| {
                st.properties.get(format!("slot_{i}_occupied").as_str()).map(String::as_str)
                    == Some("true")
            })
            .count() as i32;
    }
    books / 3
}

/// A server's enchanting menu carries the offers in its data slots but not the
/// shelf count. Count it on the client as the local branch does
/// (`count_bookshelves` = lenient ring power + facing chiseled shelves) so
/// `station_info`'s `bookcases` is populated on server-side enchanting tables.
/// Called at the start of `station_changed` and `remote_station_data` (opening
/// a server's menu creates the station without `station_changed`, then fills
/// its slots from data packets); the original remote branches do not overwrite
/// the field. Offers are still the server's.
pub(crate) fn refresh_remote_bookcases(game: &mut Game<'_>) {
    if game.remote.is_none() {
        return;
    }
    let Some(pos) = game
        .station
        .as_ref()
        .filter(|s| s.kind == Kind::Enchanting)
        .map(|s| s.pos)
    else {
        return;
    };
    let bookcases = game.count_bookshelves(pos);
    if let Some(s) = game.station.as_mut() {
        s.bookcases = bookcases;
    }
}

/// Rebuilds the server-side anvil snapshot from the server game's own
/// registries: `Game::enchantments()`, `item_ids()`, `item_key()` and
/// `enchantment_supports()` read the server's current tables, which `/reload`
/// replaces. The client game (`remote` Some) is skipped: its prediction keeps
/// the client snapshot built by `client_tick_pre`.
///
/// Called at the start of `station_changed` (a station opens, or its inputs
/// change on the local path) and of `lan_station_created` (the owner/LAN
/// station click path, which does not go through `station_changed` on the
/// server), both before the body asks the mods (`anvil_update`). The item
/// cross-product is only collected when the snapshot is actually stale.
pub(crate) fn refresh_server_facts(game: &Game<'_>) {
    if game.remote.is_some() {
        return;
    }
    let infos = game.enchantments();
    if !mod_workstation_showcase::server_snapshot_stale(&infos) {
        return;
    }
    let items: Vec<mod_api::ItemKey> = game
        .item_ids()
        .iter()
        .filter_map(|id| game.item_key(id))
        .collect();
    let supported: Vec<(String, Vec<mod_api::ItemKey>)> = infos
        .iter()
        .filter(|info| info.id.starts_with("minecraft:"))
        .map(|info| {
            let accepted = items
                .iter()
                .copied()
                .filter(|item| game.enchantment_supports(&info.id, *item))
                .collect();
            (info.id.clone(), accepted)
        })
        .collect();
    mod_workstation_showcase::refresh_server_enchantments(&infos, &supported);
}
