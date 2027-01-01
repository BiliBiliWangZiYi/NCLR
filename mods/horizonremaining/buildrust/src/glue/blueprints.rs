//! The blueprints of the world, in a folder of its own beside the level (`BptRootIndex`), the items that name them
//! (`ItemBptBase`), and the library (`BlockBlueprintLibrary`, `GuiBlueprintLibrary`).

use super::pipe_filters::behind;
use bc::builders::architect::Blueprint;
use bc::builders::library::{self, Act, Button, JOB_TICKS, Library, NAME_CHARS, Shelf};
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Entity, Game, Stack, bridge, machine};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

pub const TEMPLATE: &str = "buildrust:template";
pub const BLUEPRINT: &str = "buildrust:blueprint";
/// A written item's custom data: its blueprint's number (the original's item damage) and name.
const NUMBER: &str = "bpt";
const NAME: &str = "BptName";
const SIZE: [f32; 2] = [176.0, 225.0];

/// The blueprints read so far; one never changes once it has a number.
static READ: LazyLock<Mutex<HashMap<u32, Arc<Blueprint>>>> = LazyLock::new(Mutex::default);

pub fn register(r: &mut dyn Registrar) {
    super::builders::screen_block(r, "blueprint_library", 4, 9, LibraryBlock);
}

/// The world is closed: the next one has blueprints of its own.
pub fn stopped() {
    if let Ok(mut read) = READ.lock() {
        read.clear();
    }
}

fn file(game: &Game, name: &str) -> Option<PathBuf> {
    Some(game.host.world_dir()?.join("buildrust").join(name))
}

/// Writes a file whole or not at all.
fn save(game: &Game, name: &str, what: &impl serde::Serialize) -> bool {
    let write = |path: PathBuf| -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
        let part = path.with_extension("part");
        std::fs::write(&part, ::serde_json::to_vec(what)?)?;
        std::fs::rename(part, path)
    };
    match file(game, name).map(write) {
        Some(Ok(())) => true,
        failed => {
            log::error!("{name} was not saved: {failed:?}");
            false
        }
    }
}

/// None when there is a file that can't be read: it must not be written over.
fn shelf(game: &Game) -> Option<Shelf> {
    let path = file(game, "index.json")?;
    let text = match std::fs::read(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Shelf::default()),
        Err(error) => {
            log::error!("{}: {error}", path.display());
            return None;
        }
    };
    let shelf = ::serde_json::from_slice(&text);
    shelf
        .inspect_err(|error| log::error!("{}: {error}", path.display()))
        .ok()
}

/// `getBluePrint`; None for a blank item.
pub fn read(game: &Game, number: u32) -> Option<Arc<Blueprint>> {
    if number == 0 {
        return None;
    }
    if let Some(known) = READ.lock().ok()?.get(&number) {
        return Some(known.clone());
    }
    let text = std::fs::read(file(game, &format!("{number}.json"))?).ok()?;
    let read: Blueprint = ::serde_json::from_slice(&text)
        .inspect_err(|error| log::error!("blueprint {number}: {error}"))
        .ok()?;
    let read = Arc::new(read);
    READ.lock().ok()?.insert(number, read.clone());
    Some(read)
}

/// `storeBluePrint`: the new blueprint's number.
pub fn add(game: &Game, blueprint: Blueprint) -> Option<u32> {
    let mut shelf = shelf(game)?;
    let number = shelf.store(&blueprint.name);
    if !save(game, &format!("{number}.json"), &blueprint) || !save(game, "index.json", &shelf) {
        return None;
    }
    READ.lock().ok()?.insert(number, Arc::new(blueprint));
    Some(number)
}

/// `getBptItemStack`.
pub fn item(kind: &str, number: u32, name: &str) -> Stack {
    let mut data = Compound::default();
    data.insert(
        NUMBER.into(),
        Tag::String(number.to_string().as_str().into()),
    );
    data.insert(NAME.into(), Tag::String(name.into()));
    let mut patch = Compound::default();
    if number != 0 {
        patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    }
    Stack {
        item: kind.to_string(),
        count: 1,
        damage: 0,
        extra: rekkit_hooks::component_text::write(&patch).filter(|_| number != 0),
    }
}

/// The blueprint's number on an item, 0 for a blank one; None for any other item.
pub fn number(game: &Game, stack: Option<&ItemStack>) -> Option<u32> {
    let stack = stack?;
    if !matches!(game.item_id(stack.item()).as_str(), TEMPLATE | BLUEPRINT) {
        return None;
    }
    let number = bridge::custom_data(stack).remove(NUMBER);
    Some(number.and_then(|n| n.parse().ok()).unwrap_or(0))
}

/// `ItemBptBase.addInformation`.
pub fn tooltip(id: &str, stack: &ItemStack) -> Option<String> {
    if !matches!(id, TEMPLATE | BLUEPRINT) {
        return None;
    }
    let name = bridge::custom_data(stack).remove(NAME);
    name.filter(|name| !name.is_empty())
}

#[derive(Clone, Copy)]
struct LibraryBlock;

impl LibraryBlock {
    /// Whether it is locked and someone else's.
    fn refuses(
        host: &mut dyn ServerHost,
        player: u128,
        pos: [i32; 3],
    ) -> Option<InteractionResult> {
        let mut game = Game::new(host)?.with_player(player, None);
        let state =
            game.native_with_mod_block_entity(pos, |entity| machine::load::<Library>(&entity.nbt));
        let state = state.flatten()?;
        let refused = state.locked && state.owner != player.to_string();
        refused.then_some(InteractionResult::Consume)
    }
}

#[mod_api::horizon_part]
impl BlockPart for LibraryBlock {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Self::refuses(host, event.click.player, event.click.pos)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Self::refuses(host, event.click.player, event.click.pos)
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let owner = event.placer.and_then(|placer| placer.uuid(host));
        let mut game = Game::at(host, event.level);
        let mut state = Library {
            owner: owner.unwrap_or_default().to_string(),
            ..Library::default()
        };
        if let Some(mut shelf) = shelf(&game) {
            state.open(&mut shelf);
        }
        game.native_with_mod_block_entity(event.pos, |entity| {
            machine::store(&mut entity.nbt, &state);
        });
    }
}

fn tick(game: &mut Game, entity: &mut Entity) {
    let mut state: Library = machine::load(&entity.nbt).unwrap_or_default();
    let number_in = |slot: usize| number(game, entity.items.get(slot)?.as_ref());
    let holds = |slot: usize| entity.items.get(slot).is_some_and(Option::is_some);
    let input = number_in(0);
    let slots = [holds(1), number_in(2).is_some(), holds(3)];
    let acts = state.tick((input, slots), || shelf(game).unwrap_or_default());
    for act in acts {
        match act {
            Act::Written(entry) => {
                let kind = entity.items[2].take();
                let kind = kind.map(|blank| game.item_id(blank.item()));
                let (number, name) = entry.map(|e| (e.number, e.name)).unwrap_or_default();
                entity.items[3] = kind.and_then(|kind| game.engine(&item(&kind, number, &name)));
            }
            Act::Stored => {
                entity.items[1] = entity.items[0].take();
                if let (Some(mut shelf), Some(number)) = (shelf(game), input) {
                    state.keep(&mut shelf, number);
                    save(game, "index.json", &shelf);
                }
            }
        }
    }
    machine::store(&mut entity.nbt, &state);
}

#[mod_api::horizon_part]
impl BlockEntityPart for LibraryBlock {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let mut entity = Entity::new(event.entity.id().to_string(), (*event.entity).clone());
        tick(&mut game, &mut entity);
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
            game.sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(super::builders::sent(&event.entity.nbt, &["state"]))
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let places = [[153.0, 61.0], [109.0, 61.0], [109.0, 79.0], [153.0, 79.0]];
        Some(super::builders::screen(SIZE, &places, 9, 140.0))
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        library::click(event.at)
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let (Some(mut shelf), Ok(id)) = (shelf(&game), usize::try_from(event.context.id)) else {
            return;
        };
        let mut state: Library = machine::load(&event.entity.nbt).unwrap_or_default();
        match Button::ALL.get(id) {
            Some(Button::Previous) => state.previous_page(&mut shelf),
            Some(Button::Next) => state.next_page(&mut shelf),
            Some(Button::Lock) => state.locked = !state.locked,
            Some(Button::Delete) => {
                state.delete_selected(&mut shelf);
                save(&game, "index.json", &shelf);
            }
            None => state.select(id - Button::ALL.len()),
        }
        machine::store(&mut event.entity.nbt, &state);
        game.sync(event.context.pos);
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let nbt = behind(host, event.pos).unwrap_or_default();
        let state: Library = machine::load(&nbt).unwrap_or_default();
        let mut page = Page::new(event.draw, event.origin, "buildrust:gui/library_rw", SIZE);
        let run = |ticks: u32| (ticks * 22 / JOB_TICKS) as f32;
        let (read, written) = (run(state.progress_in), run(state.progress_out));
        page.part([150.0 - read, 61.0], [198.0 - read, 16.0], [read, 16.0]);
        page.part([128.0, 78.0], [176.0, 0.0], [written, 16.0]);
        page.title("Blueprint Library", SIZE[0], 6.0);
        for (line, (_, name)) in state.page.iter().enumerate() {
            let y = 24.0 + 9.0 * line as f32;
            if state.selected == Some(line) {
                page.fill([8.0, y, 88.0, 9.0], 0x80FF_FFFF);
            }
            let name: String = name.chars().take(NAME_CHARS).collect();
            page.text(&name, [9.0, y + 1.0], LABEL);
        }
        for button in Button::ALL {
            let label = match button {
                Button::Previous => "<",
                Button::Next => ">",
                Button::Delete => "Del",
                Button::Lock if state.locked => "Unlock",
                Button::Lock => "Lock",
            };
            page.button(button.place(), label);
        }
    }
}
