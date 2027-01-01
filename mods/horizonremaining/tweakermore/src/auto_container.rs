//! `impl/features/autoContainerProcess`: what is done to a container as soon as its screen opens
//! (drop everything, fill it, put matching items back), and the hint saying which are on.
//! `ContainerMaterialListItemCollector` is in `schematic.rs`: it needs Litematica's material list.
use mod_api::{ClientHost, GameMode, GuiDraw, ItemStack, MenuClick, MenuRef, Text};

use crate::info_view::flag;
use crate::malilib::config::ConfigFile;
use crate::malilib::render::{TextBlock, render_text};
use crate::options::OPTIONS;

const PROCESSORS: [&str; 4] =
    ["autoCleanContainer", "autoFillContainer", "autoPutBackExistedItem", "autoCollectMaterialListItem"];

#[derive(Default)]
pub struct Watch {
    menu: Option<MenuRef>,
    /// Ticks the open menu has waited for its contents.
    waiting: Option<u8>,
}

fn opt(name: &str) -> Option<&'static crate::malilib::options::Opt> {
    OPTIONS.iter().find(|o| o.name == name)
}

fn string(c: &ConfigFile, name: &str) -> String {
    opt(name).map_or_else(String::new, |o| o.string(c).to_string())
}

/// `TweakerMoreConfigOptionList` restriction over the two lists of `name`.
fn allowed(host: &dyn ClientHost, c: &ConfigFile, name: &str, stack: &ItemStack) -> bool {
    let id = stack.item().id(host);
    let listed = |suffix: &str| {
        let list = opt(&format!("{name}{suffix}")).map_or_else(Vec::new, |o| o.list(c));
        list.iter().any(|e| *e == id || format!("minecraft:{e}") == id)
    };
    match string(c, &format!("{name}ListType")).as_str() {
        "blacklist" => !listed("BlackList"),
        "whitelist" => listed("WhiteList"),
        _ => true,
    }
}

fn same(a: &ItemStack, b: &ItemStack) -> bool {
    a.same_item(b) && a.same_components(b)
}

struct Screen {
    menu: MenuRef,
    /// The slots of the container itself, then those of the player's inventory, with what they hold.
    container: Vec<(usize, Option<ItemStack>)>,
    player: Vec<(usize, Option<ItemStack>)>,
    title: String,
}

fn read(host: &dyn ClientHost, menu: MenuRef, kind: &str) -> Option<Screen> {
    let count = menu.slot_count(host)?;
    let mut screen = Screen {
        menu,
        container: Vec::new(),
        player: Vec::new(),
        title: host.screen_title().unwrap_or_default(),
    };
    for i in 0..count {
        let stack = menu.slot(host, i).flatten().filter(|s| s.count() > 0);
        if menu.slot_backing(host, i).is_some() {
            screen.player.push((i, stack));
        } else {
            screen.container.push((i, stack));
        }
    }
    // These keep their result in a second container, which is not the one the screen opens on.
    let results = ["anvil", "smithing", "grindstone", "cartography_table", "stonecutter", "loom"];
    if results.iter().any(|r| kind.strip_prefix("minecraft:") == Some(r)) {
        screen.container.pop();
    }
    (!screen.container.is_empty() && !screen.player.is_empty()).then_some(screen)
}

fn ender_chest(host: &dyn ClientHost, c: &ConfigFile, option: &str, screen: &Screen, kind: &str) -> bool {
    flag(c, option)
        && kind == "minecraft:generic_9x3"
        && host.translate("container.enderchest").is_some_and(|t| t == screen.title)
}

fn say(host: &mut dyn ClientHost, line: String) {
    let _ = host.show_action_bar(Text::literal(line));
}

fn process(host: &mut dyn ClientHost, c: &ConfigFile, screen: &Screen, kind: &str) -> bool {
    if flag(c, "autoCleanContainer") && !ender_chest(host, c, "autoCleanContainerIgnoreEnderChest", screen, kind) {
        let clicks: Vec<MenuClick> = screen
            .container
            .iter()
            .filter(|(_, s)| s.as_ref().is_some_and(|s| allowed(host, c, "autoCleanContainer", s)))
            .map(|&(slot, _)| MenuClick::Throw { slot, whole_stack: true })
            .collect();
        let dropped = clicks.len();
        if dropped > 0 {
            screen.menu.click(host, &clicks);
        }
        say(host, format!("Dropped all items in {dropped} slots inside {}", screen.title));
        // Cancels the other processors.
        return true;
    }
    if flag(c, "autoFillContainer") && !ender_chest(host, c, "autoFillContainerIgnoreEnderChest", screen, kind) {
        let first = screen.container[0].0;
        let mut best: Option<&ItemStack> = None;
        let mut most = opt("autoFillContainerThreshold").map_or(2, |o| o.int(c)) - 1;
        for (_, stack) in &screen.player {
            let Some(stack) = stack else { continue };
            if screen.menu.slot_holds(host, first, stack).unwrap_or(0) == 0 {
                continue;
            }
            let slots = screen.player.iter().filter(|(_, s)| s.as_ref().is_some_and(|s| same(stack, s))).count() as i64;
            if slots > most {
                most = slots;
                best = Some(stack);
            } else if slots == most && best.is_some_and(|b| !same(stack, b)) {
                best = None;
            }
        }
        if let Some(best) = best {
            let name = best.display_name(host).map_or_else(String::new, |t| t.plain());
            let clicks: Vec<MenuClick> = screen
                .player
                .iter()
                .filter(|(_, s)| s.as_ref().is_some_and(|s| same(best, s)))
                .map(|&(slot, _)| MenuClick::QuickMove { slot })
                .collect();
            screen.menu.click(host, &clicks);
            let mut filled = 0;
            let mut full = true;
            for &(slot, _) in &screen.container {
                match screen.menu.slot(host, slot).flatten().filter(|s| s.count() > 0) {
                    Some(s) => {
                        filled += 1;
                        full &= i64::from(s.count()) >= i64::from(host.max_stack_size(s.item()).unwrap_or(64));
                    }
                    None => full = false,
                }
            }
            let tint = if full { 'a' } else { '6' };
            let total = screen.container.len();
            say(host, format!("Filled {} with all {name} items (\u{a7}{tint}{filled}/{total}\u{a7}r)", screen.title));
            return true;
        }
        say(host, "Most suitable item to fill the container not found".to_string());
    }
    if flag(c, "autoPutBackExistedItem") {
        let kept: Vec<&ItemStack> = screen.container.iter().filter_map(|(_, s)| s.as_ref()).collect();
        let matched: Vec<usize> = screen
            .player
            .iter()
            .filter(|(_, s)| s.as_ref().is_some_and(|s| kept.iter().any(|k| same(k, s))))
            .map(|&(slot, _)| slot)
            .collect();
        let clicks: Vec<MenuClick> = matched.iter().map(|&slot| MenuClick::QuickMove { slot }).collect();
        if !clicks.is_empty() {
            screen.menu.click(host, &clicks);
        }
        let moved = matched
            .iter()
            .filter(|&&slot| screen.menu.slot(host, slot).flatten().is_none_or(|s| s.count() == 0))
            .count();
        let tint = match matched.len() {
            0 => 'c',
            n if n == moved => 'a',
            _ => '6',
        };
        say(host, format!("Put back \u{a7}{tint}{moved}/{}\u{a7}r slot items into {}", matched.len(), screen.title));
        return true;
    }
    if flag(c, "autoCollectMaterialListItem") {
        let open = crate::schematic::Container {
            menu: screen.menu,
            slots: screen.container.iter().map(|s| s.0).collect(),
            player: screen.player.iter().map(|s| s.0).collect(),
            title: &screen.title,
        };
        if crate::schematic::collect(host, &open) {
            return flag(c, "autoCollectMaterialListItemCloseGui");
        }
    }
    false
}

/// `AbstractContainerMenu.setAll` on a screen just opened: once a client tick. Whether the screen
/// is to be closed: the caller does, with its state unlocked (`screen_closing` takes it).
pub fn tick(host: &mut dyn ClientHost, c: &ConfigFile, watch: &mut Watch) -> bool {
    let open = host.local_player().and_then(|p| {
        let menu = p.container_menu(host)?;
        // The inventory and the creative screen have no menu type.
        let kind = menu.kind(host)??;
        Some((p, menu, kind))
    });
    let Some((player, menu, kind)) = open else {
        *watch = Watch::default();
        return false;
    };
    if watch.menu != Some(menu) {
        watch.menu = Some(menu);
        watch.waiting = Some(0);
    }
    let Some(waited) = watch.waiting else { return false };
    // The contents arrive after the screen; a menu that has them counts its state from one.
    if menu.state_id(host).unwrap_or(0) == 0 && waited < 20 {
        watch.waiting = Some(waited + 1);
        return false;
    }
    watch.waiting = None;
    if !PROCESSORS.iter().any(|name| flag(c, name))
        || kind == "minecraft:crafting"
        || kind == "minecraft:merchant"
        || player.game_mode(host) == Some(GameMode::Spectator)
    {
        return false;
    }
    read(host, menu, &kind).is_some_and(|screen| process(host, c, &screen, &kind))
}

/// `AutoContainerProcessorHintRenderer`.
pub fn hint(c: &ConfigFile, size: [f32; 2], text_width: &dyn Fn(&str) -> f32, ops: &mut Vec<GuiDraw>) {
    if !flag(c, "containerProcessorHint") {
        return;
    }
    let mut lines: Vec<String> = PROCESSORS
        .iter()
        .filter(|name| flag(c, name))
        .filter_map(|name| opt(name))
        .map(|o| format!("\u{a7}7{}", o.display))
        .collect();
    if lines.is_empty() {
        return;
    }
    lines.insert(0, "\u{a7}nEnabled auto container processing features".to_string());
    let alignment = string(c, "containerProcessorHintPos");
    let block = TextBlock {
        x_off: 0,
        y_off: 0,
        scale: opt("containerProcessorHintScale").map_or(1.0, |o| o.double(c)),
        text_color: 0xFFFF_FFFF,
        bg_color: 0x8000_0000,
        alignment: &alignment,
        background: false,
        shadow: true,
    };
    let lines = lines
        .into_iter()
        .map(|line| {
            let width = text_width(&line).round() as i32;
            (Text::literal(line), width)
        })
        .collect();
    render_text(&block, size[0] as i32, size[1] as i32, lines, ops);
}
