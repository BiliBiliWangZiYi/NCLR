// Client screen of the blueprint: recipe pages with the name and description of each gun (from the lang files).
// Linked to: blueprint (sends the chosen page to the server), bench (recipes).

use crate::bench;
use mod_api::*;
use std::sync::Mutex;
use crate::locks::MutexExt;

const MOD_ID: &str = "scguns";
const PAPER: &str = "scguns:gui/blueprint";
const CHECK: &str = "scguns:gui/blueprint_check";
// The part of the image that holds the sheet (the rest is transparent).
const PAPER_SRC: [f32; 4] = [16.0, 3.0, 155.0, 177.0];
// The check mark in blueprint_check.png (the sheet cut-out, with its origin at (16, 3) of blueprint.png).
const CHECK_SRC: [f32; 4] = [13.0, 144.0, 34.0, 26.0];
const WINDOW_WIDTH: f32 = 192.0;
// From the top of the sheet to the bottom of the last button.
const ASSEMBLY_HEIGHT: f32 = 235.0;
const RESULT_AT: usize = 10;
const BLUEPRINT_AT: usize = 11;
const TEXT_COLOR: u32 = 0xFF1A2760;
const DESCRIPTION_WIDTH: f32 = 139.0;
// The description stops above the check mark and buttons: 6 lines of 9 pixels.
const DESCRIPTION_LINES: usize = 6;

#[derive(Clone, Copy)]
struct Layout {
    origin: [f32; 2],
    prev: [f32; 4],
    next: [f32; 4],
    done: [f32; 4],
    set: [f32; 4],
}

impl Layout {
    // Sheet and buttons centered on screen.
    fn new(width: f32, height: f32) -> Self {
        let ox = ((width - WINDOW_WIDTH) / 2.0).floor();
        let oy = (((height - ASSEMBLY_HEIGHT) / 2.0).floor() - 3.0).max(0.0);
        let wide_x = ((width - 200.0) / 2.0).floor();
        Self {
            origin: [ox, oy],
            prev: [ox + 117.0, oy + 151.0, 20.0, 20.0],
            next: [ox + 142.0, oy + 151.0, 20.0, 20.0],
            done: [wide_x, oy + 194.0, 200.0, 20.0],
            set: [wide_x, oy + 218.0, 200.0, 20.0],
        }
    }
}

struct State {
    // The page (recipe) the screen shows.
    page: usize,
    // The page of the recipe the blueprint holds, if any.
    set: Option<usize>,
    // Requests carried out by the client tick, because screen hooks cannot write.
    send: Option<usize>,
    close: bool,
    layout: Option<Layout>,
}

static STATE: Mutex<State> = Mutex::new(State {
    page: 0,
    set: None,
    send: None,
    close: false,
    layout: None,
});

// The message that takes the chosen recipe to the server.
static SET_RECIPE: Mutex<Option<ToServer<VarInt>>> = Mutex::new(None);

pub fn keep(token: ToServer<VarInt>) {
    *SET_RECIPE.guard() = Some(token);
}

fn inside(point: [f32; 2], rect: [f32; 4]) -> bool {
    point[0] >= rect[0]
        && point[0] < rect[0] + rect[2]
        && point[1] >= rect[1]
        && point[1] < rect[1] + rect[3]
}

// Name and description of a gun, in the player's language (lang files: `item.*` and `scguns.desc.*`).
fn info(host: &dyn ClientHost, id: &str) -> (String, String) {
    let short = id.split_once(':').map_or(id, |(_, path)| path);
    (
        tr(host, &format!("item.scguns.{short}")),
        tr(host, &format!("scguns.desc.{short}")),
    )
}

// The text of a translation key, or the key itself when there is none.
fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_string())
}

// Minecraft's book page sound, for this player only (client interface sound).
fn page_turn(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:item.book.page_turn"), 0);
}

// Opens the screen at the page of the recipe the blueprint already holds (or the first).
pub fn open(host: &mut dyn ClientHost, page: usize, set: Option<usize>) {
    {
        let mut state = STATE.guard();
        state.page = page;
        state.set = set;
        state.send = None;
        state.close = false;
    }
    let _ = host.mod_screen_open(MOD_ID);
}

fn icon(
    host: &dyn ClientHost,
    event: &mut ScreenRenderPostEvent<'_>,
    origin: [f32; 2],
    at: [f32; 2],
    id: &str,
    count: u32,
) {
    let Ok(identifier) = Identifier::parse(id) else {
        return;
    };
    let Some(key) = host.item_key(&identifier) else {
        return;
    };
    let Some(stack) = ItemStack::new(key, count) else {
        return;
    };
    let _ = event
        .draw
        .item_stack(&stack, [origin[0] + at[0], origin[1] + at[1]], 16.0);
}

pub fn draw(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let [width, height] = event.draw.size();
    let layout = Layout::new(width, height);
    let (page, set) = {
        let mut state = STATE.guard();
        state.layout = Some(layout);
        (state.page.min(bench::defs().len() - 1), state.set)
    };
    let selected = set == Some(page);
    let [ox, oy] = layout.origin;
    let mouse = event.screen.mouse;
    let def = &bench::defs()[page];

    event.draw.fill([0.0, 0.0, width, height], 0x40000000);
    if !event
        .draw
        .sprite(PAPER, PAPER_SRC, [ox + 16.0, oy + 3.0, 155.0, 177.0], None)
    {
        event.draw.fill([ox + 16.0, oy + 3.0, 155.0, 177.0], 0xFFB2DFFF);
    }

    // The ingredient grid, the blueprint and the result.
    for (i, need) in def.needs.iter().enumerate() {
        if let Some(id) = need {
            icon(
                host,
                event,
                layout.origin,
                bench::SLOT_POS[i],
                crate::blueprint::display_id(id),
                1,
            );
        }
    }
    icon(
        host,
        event,
        layout.origin,
        bench::SLOT_POS[BLUEPRINT_AT],
        def.blueprint,
        1,
    );
    icon(
        host,
        event,
        layout.origin,
        bench::SLOT_POS[RESULT_AT],
        def.result,
        def.count,
    );

    // The gun name (above the line on the sheet) and the description, wrapped in lines.
    let (name, description) = info(host, def.result);
    event
        .draw
        .text(&name, [ox + 28.0, oy + 77.0], TEXT_COLOR, false);
    let mut line = String::new();
    let mut y = oy + 92.0;
    let mut drawn = 0;
    for word in description.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && event.draw.text_width(&candidate) > DESCRIPTION_WIDTH {
            event.draw.text(&line, [ox + 21.0, y], TEXT_COLOR, false);
            drawn += 1;
            if drawn == DESCRIPTION_LINES {
                line.clear();
                break;
            }
            y += 9.0;
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        event.draw.text(&line, [ox + 21.0, y], TEXT_COLOR, false);
    }

    // The green check, when this page's recipe is the one the blueprint holds.
    if selected {
        let _ = event.draw.sprite(
            CHECK,
            CHECK_SRC,
            [
                ox + 16.0 + CHECK_SRC[0],
                oy + 3.0 + CHECK_SRC[1],
                CHECK_SRC[2],
                CHECK_SRC[3],
            ],
            None,
        );
    }

    // The buttons. With the recipe already set, the lower button is greyed out.
    let set_label = tr(
        host,
        if selected {
            "scguns.blueprint.recipe_set"
        } else {
            "scguns.blueprint.set_recipe"
        },
    );
    let done_label = tr(host, "gui.done");
    let buttons = [
        (layout.prev, "<", true),
        (layout.next, ">", true),
        (layout.done, done_label.as_str(), true),
        (layout.set, set_label.as_str(), !selected),
    ];
    for (rect, label, active) in buttons {
        let highlighted = active && inside(mouse, rect);
        let _ = event
            .draw
            .widget_button(rect, &Text::literal(label), active, highlighted);
    }
}

// A click on the screen: previous page, next, Set recipe or Done. Every click is consumed.
pub fn pressed(host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some(MOD_ID) {
        return Flow::Continue;
    }
    if event.button == 0 {
        let mouse = event.screen.mouse;
        let count = bench::defs().len();
        let mut state = STATE.guard();
        if let Some(layout) = state.layout {
            if inside(mouse, layout.prev) {
                state.page = (state.page + count - 1) % count;
                page_turn(host);
            } else if inside(mouse, layout.next) {
                state.page = (state.page + 1) % count;
                page_turn(host);
            } else if inside(mouse, layout.set) {
                let page = state.page.min(count - 1);
                if state.set != Some(page) {
                    state.set = Some(page);
                    state.send = Some(page);
                }
            } else if inside(mouse, layout.done) {
                state.close = true;
            }
        }
    }
    Flow::Cancel
}

// Screen hooks only get a read-only client, so sending to the server and
// "Done" happen here, on the client tick.
pub fn tick(host: &mut dyn ClientHost) {
    let (close, send) = {
        let mut state = STATE.guard();
        (std::mem::take(&mut state.close), state.send.take())
    };
    if let Some(page) = send {
        if let Some(token) = SET_RECIPE.guard().as_ref() {
            let _ = token.send(host, &VarInt(page as i32));
        }
    }
    if close {
        host.mod_screen_close(MOD_ID);
    }
}
