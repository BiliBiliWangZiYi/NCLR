//! The screen of a gate (`GuiGateInterface`, `ContainerGateInterface`). A pipe may have a screen of
//! its own, so this one is a menu by itself.

use super::pipe_filters::{behind, icon};
use super::pipe_kit::{self, Kit};
use bc::transport::gate::turn;
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Game, Stack};

const MENU: &str = "buildrust:gate";
const SIZE: [f32; 2] = [175.0, 207.0];

pub fn register(r: &mut dyn Registrar) {
    r.menu_part(MENU, GateMenu);
}

/// Opens the screen of the gate at `pos`; false if there is none.
pub fn open(game: &mut Game, player: u128, pos: [i32; 3]) -> bool {
    if !pipe_kit::has_gate(game, pos) {
        return false;
    }
    let host = &mut *game.host;
    let menu = host
        .menu_keys()
        .into_iter()
        .find(|key| key.id(host) == MENU);
    let (Some(menu), Some(player)) = (menu, host.player(player)) else {
        return false;
    };
    let title = Text::literal("");
    let first = MenuReplace::CloseFirst;
    let window = player.open_mod_menu(host, menu, title, Vec::new(), Some(pos), first);
    if let Err(error) = &window {
        log::error!("the gate at {pos:?} did not open: {error:?}");
    }
    window.is_ok_and(|window| window.is_some())
}

/// The cells of the screen: for each row its trigger (0), action (1) and filter (2).
fn cell(kit: &Kit, at: [f32; 2]) -> Option<(usize, usize)> {
    let kind = kit.gate.as_ref()?.kind;
    let inside = |cell: [f32; 2]| (0..2).all(|i| (cell[i]..=cell[i] + 16.0).contains(&at[i]));
    (0..kind.rows()).find_map(|row| {
        let (trigger, action, filter) = kind.cells(row);
        let cells = [Some(trigger), Some(action), filter];
        let hit = cells.into_iter().position(|cell| cell.is_some_and(inside));
        hit.map(|what| (row, what))
    })
}

fn shown(host: &dyn ClientHost) -> Option<Kit> {
    pipe_kit::load(&behind(host, host.screen_pos())?)
}

struct GateMenu;

#[mod_api::horizon_part]
impl MenuPart for GateMenu {
    /// The one slot a menu must have takes nothing.
    fn menu_slot_rules(&self, _: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main {
            event.may_place = false;
        }
    }

    fn blockless_menu_still_valid(
        &self,
        _: &dyn LoopContext,
        event: &mut BlocklessMenuStillValidEvent<'_>,
    ) {
        let Some(pos) = event.pos else {
            return;
        };
        let far = (0..3).map(|i| (event.eye[i] - f64::from(pos[i]) - 0.5).powi(2));
        event.valid = far.sum::<f64>() <= 64.0;
    }

    // ABI 1 exposes `menu_button`, not this parts-level `menu_button_click`.
    // Keep the implementation for a future API but exclude it from builds.
    #[cfg(any())]
    fn menu_button_click(&self, host: &mut dyn ServerHost, event: &mut MenuButtonClickEvent<'_>) {
        let (Some(pos), Ok(id)) = (event.context.pos, usize::try_from(event.context.id)) else {
            return;
        };
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let held = event.carried.as_ref().map(|stack| game.stack(stack).item);
        let Some((triggers, actions)) = pipe_kit::offers(&mut game, pos) else {
            return;
        };
        let (row, what, back) = (id / 6, id % 3, id % 6 >= 3);
        pipe_kit::change(&mut game, pos, |kit| {
            let Some(gate) = &mut kit.gate else {
                return false;
            };
            if row >= gate.kind.rows() {
                return false;
            }
            match what {
                0 => {
                    gate.triggers[row] = turn(&triggers, gate.triggers[row], back);
                    gate.filters[row] = None;
                }
                1 => gate.actions[row] = turn(&actions, gate.actions[row], back),
                _ if gate.triggers[row].is_some_and(|trigger| trigger.takes_filter()) => {
                    gate.filters[row] = held;
                }
                _ => return false,
            }
            true
        });
    }

    fn menu_screen(&self, _: &dyn ClientHost, _: &mut MenuScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            // Off the screen: the engine opens no screen with an unplaced slot.
            slots: vec![Some(ScreenSlot { position: [-9999.0, -9999.0], no_item_icon: None })],
            inventory_x: 8.0,
            inventory_y: 123.0,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn menu_screen_click(
        &self,
        host: &dyn ClientHost,
        event: &mut MenuScreenClickEvent<'_>,
    ) -> Option<i32> {
        let (row, what) = cell(&shown(host)?, event.at)?;
        Some((row * 6 + what + if event.right { 3 } else { 0 }) as i32)
    }

    fn menu_screen_tooltip(&self, host: &dyn ClientHost, event: &mut MenuScreenTooltipEvent<'_>) {
        let Some(kit) = shown(host) else {
            return;
        };
        let (Some((row, what)), Some(gate)) = (cell(&kit, event.at), &kit.gate) else {
            return;
        };
        let name = match what {
            0 => gate.triggers[row].map(|trigger| trigger.icon().1),
            1 => gate.actions[row].map(|action| action.icon().1),
            _ => None,
        };
        event.lines.extend(name.map(String::from));
    }

    fn menu_screen_draw(&self, host: &dyn ClientHost, event: &mut MenuScreenDrawEvent<'_>) {
        let Some(kit) = shown(host) else {
            return;
        };
        let Some(gate) = &kit.gate else {
            return;
        };
        let rows = gate.kind.rows();
        let texture = match rows {
            1 => "buildrust:gui/gate_interface_1",
            2 => "buildrust:gui/gate_interface_2",
            4 => "buildrust:gui/gate_interface_3",
            _ => "buildrust:gui/gate_interface_4",
        };
        let mut page = Page::new(event.draw, event.origin, texture, SIZE);
        for row in 0..rows {
            let ([x, y], action, filter) = gate.kind.cells(row);
            if kit.rows & 1 << row != 0 {
                let right = if filter.is_some() { 35.0 } else { 17.0 };
                page.part([x + right, y + 6.0], [176.0, 18.0], [18.0, 4.0]);
            }
            let trigger = gate.triggers[row];
            if filter.is_some() && !trigger.is_some_and(|trigger| trigger.takes_filter()) {
                page.part([x + 17.0, y - 1.0], [176.0, 0.0], [18.0, 18.0]);
            }
            let icons = [
                (trigger.map(|trigger| trigger.icon().0), [x, y]),
                (gate.actions[row].map(|action| action.icon().0), action),
            ];
            for (icon, at) in icons {
                if let Some(icon) = icon {
                    let sprite = format!("buildrust:gui/sprites/triggers_{icon:03}");
                    page.sprite(&sprite, [0.0, 0.0, 16.0, 16.0], at, None);
                }
            }
        }
        page.title(gate.kind.name(), SIZE[0], 15.0);
        page.text("Inventory", [8.0, SIZE[1] - 97.0], LABEL);
        for row in 0..rows {
            if let (Some(item), Some(at)) = (&gate.filters[row], gate.kind.cells(row).2) {
                let stack = Stack {
                    item: item.clone(),
                    count: 1,
                    damage: 0,
                    extra: None,
                };
                icon(host, event.draw, event.origin, &stack, at);
            }
        }
    }
}
