//! The filters of the diamond and emerald item pipes (`GuiDiamondPipe`, `GuiEmeraldPipe`). They
//! are pictures of items, never real ones, so they live beside the slots a menu would hand out.

use bc::Stack;
use bc::transport::connect::{Family, Material, Pipe};
use bc::transport::{extract, filter};
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{bridge, game};

const FILTERS: &str = "filters";

/// How many filters the pipe `block` has.
pub fn count(block: &str) -> Option<usize> {
    match Pipe::from_id(block)? {
        Pipe {
            family: Family::Items,
            material: Material::Diamond,
        } => Some(filter::SLOTS),
        Pipe {
            family: Family::Items,
            material: Material::Emerald,
        } => Some(extract::FILTERS),
        _ => None,
    }
}

pub fn register(r: &mut dyn Registrar) {
    for name in ["pipe_items_diamond", "pipe_items_emerald"] {
        let block = r.block_key(&format!("buildrust:{name}"));
        // Only there to open the screen: nothing goes in or out.
        r.block_container(
            &block,
            ModContainer {
            facing: None,
                slots: 9,
                menu: Some("buildrust:generic_9x1".into()),
                inputs: Vec::new(),
                outputs: Vec::new(),
                faces: std::array::from_fn(|_| Vec::new()),
            },
        );
    }
}

/// The filters, as many as there are up to the last one set.
pub fn read(nbt: &Compound) -> Vec<Option<Stack>> {
    match nbt.get(&FILTERS.into()) {
        Some(Tag::String(text)) => {
            ::serde_json::from_str(&text.to_string_lossy()).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

pub fn sent(nbt: &Compound, sent: &mut Compound) {
    if let Some(filters) = nbt.get(&FILTERS.into()) {
        sent.insert(FILTERS.into(), filters.clone());
    }
}

pub fn screen(block: &str) -> Option<Screen> {
    let rows = count(block)? / 9;
    Some(Screen {
        width: 175.0,
        height: if rows == 1 { 132.0 } else { 225.0 },
        slots: vec![None; 9],
        inventory_x: 8.0,
        inventory_y: if rows == 1 { 50.0 } else { 140.0 },
        own_labels: true,
        ..Screen::default()
    })
}

pub fn click(block: &str, at: [f32; 2]) -> Option<i32> {
    let cell = |along: f32, from: f32| {
        let along = along - from;
        (along >= 0.0 && along % 18.0 < 16.0).then_some((along / 18.0) as usize)
    };
    let (column, row) = (cell(at[0], 8.0)?, cell(at[1], 18.0)?);
    let slot = row * 9 + column;
    (column < 9 && slot < count(block)?).then_some(slot as i32)
}

/// A click puts one of the held item in one of the `count` cells, or empties it.
pub fn set(nbt: &mut Compound, count: usize, slot: i32, held: Option<Stack>) -> bool {
    let Some(slot) = usize::try_from(slot).ok().filter(|&slot| slot < count) else {
        return false;
    };
    let mut filters = read(nbt);
    filters.resize(count, None);
    filters[slot] = held.map(|stack| Stack { count: 1, ..stack });
    match ::serde_json::to_string(&filters) {
        Ok(text) => {
            nbt.insert(FILTERS.into(), Tag::String(text.as_str().into()));
            true
        }
        Err(error) => {
            log::error!("a pipe's filters were not saved: {error}");
            false
        }
    }
}

pub fn draw(host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
    let Some(count) = count(event.block) else {
        return;
    };
    let (texture, height, label) = if count == extract::FILTERS {
        ("buildrust:gui/filter_2", 132.0, 93.0)
    } else {
        ("buildrust:gui/filter", 225.0, 97.0)
    };
    let mut page = Page::new(event.draw, event.origin, texture, [175.0, height]);
    page.title("Filters", 175.0, 6.0);
    page.text("Inventory", [8.0, height - label], LABEL);
    let entity = behind(host, event.pos);
    let Some(nbt) = entity else { return };
    for (slot, stack) in read(&nbt).iter().enumerate() {
        let Some(stack) = stack else { continue };
        let x = 8.0 + (slot % 9) as f32 * 18.0;
        let y = 18.0 + (slot / 9) as f32 * 18.0;
        icon(
            host,
            event.draw,
            event.origin,
            &bridge::engine_stack(stack),
            [x, y],
        );
    }
}

/// Draws a stack at a place on the screen, as a slot would.
pub fn icon(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    stack: &rekkit_hooks::Stack,
    at: [f32; 2],
) {
    let key = Identifier::parse(&stack.item).ok();
    let key = key.and_then(|id| host.item_key(&id));
    if let Some(shown) = key.and_then(|key| game::build(key, stack)) {
        let at = [origin[0] + at[0], origin[1] + at[1]];
        draw.item_stack(&shown, at, 16.0);
    }
}

/// The client's copy of the block entity a screen belongs to.
pub fn behind(host: &dyn ClientHost, pos: Option<[i32; 3]>) -> Option<Compound> {
    let level = host.client_session().client_level()?;
    host.block_entity(level, pos?)?.data(host)
}
