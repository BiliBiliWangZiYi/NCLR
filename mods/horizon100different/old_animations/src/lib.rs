//! Horizon 1.7 Old Animations — Standalone Client Native Mod.
//!
//! Brings back classic Minecraft 1.7 first-person punch-while-using animations:
//! 1. 1.7 Sword Blockhit animation when holding left + right click on a block
//!    (or clicking left while blocking with a sword).
//! 2. 1.7 Punch-while-eating / drinking / drawing-bow animation when holding
//!    left + right click on a block.
//!
//! 100% client-side visual only: sends zero extra packets and never alters
//! gameplay timing or clicks, making it safe on Hypixel and other servers.

mod math;

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use math::{SwingState, swing_hand_delta};
use mod_api::{
    ClickInput, ClientClickInputEvent, ClientHost, ClientSetupEvent, ClientTickPostEvent, Command,
    CommandEvent, CrosshairTarget, Flow, Hand, Hooks, InputKeyEvent, ItemKey, KeyAction,
    RegisterClientCommandsEvent, RenderHandEvent, Text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnimCategory {
    Sword,
    Consumable,
    Bow,
}

struct ItemCatalog {
    initialized: bool,
    swords: HashSet<ItemKey>,
    consumables: HashSet<ItemKey>,
    bows: HashSet<ItemKey>,
}

impl Default for ItemCatalog {
    fn default() -> Self {
        Self {
            initialized: false,
            swords: HashSet::new(),
            consumables: HashSet::new(),
            bows: HashSet::new(),
        }
    }
}

impl ItemCatalog {
    fn ensure_loaded(&mut self, host: &dyn ClientHost) {
        if self.initialized {
            return;
        }
        let ids = host.item_ids();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            let Some(key) = host.item_key(&id) else {
                continue;
            };
            let path = id.path();
            if path.ends_with("_sword") {
                self.swords.insert(key);
                continue;
            }
            if path == "bow" {
                self.bows.insert(key);
                continue;
            }
            let is_consumable = host
                .item_default_component(key, "minecraft:consumable")
                .is_some()
                || host
                    .item_default_component(key, "minecraft:food")
                    .is_some()
                || matches!(
                    path,
                    "potion" | "milk_bucket" | "honey_bottle" | "ominous_bottle"
                );
            if is_consumable {
                self.consumables.insert(key);
            }
        }
        self.initialized = true;
    }

    fn classify(&self, key: ItemKey) -> Option<AnimCategory> {
        if self.swords.contains(&key) {
            Some(AnimCategory::Sword)
        } else if self.bows.contains(&key) {
            Some(AnimCategory::Bow)
        } else if self.consumables.contains(&key) {
            Some(AnimCategory::Consumable)
        } else {
            None
        }
    }
}

struct AnimState {
    enabled: bool,
    blockhit: bool,
    consume: bool,
    bow: bool,
    swing_duration: i32,
    attack_down: bool,
    use_down: bool,
    attack_clicked: bool,
    tick_counter: u64,
    last_vanilla_sword_swing_tick: u64,
    swing: SwingState,
    catalog: ItemCatalog,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            enabled: true,
            blockhit: true,
            consume: true,
            bow: true,
            swing_duration: 6,
            attack_down: false,
            use_down: false,
            attack_clicked: false,
            tick_counter: 0,
            last_vanilla_sword_swing_tick: 0,
            swing: SwingState::default(),
            catalog: ItemCatalog::default(),
        }
    }
}

impl AnimState {
    fn category_enabled(&self, cat: AnimCategory) -> bool {
        if !self.enabled {
            return false;
        }
        match cat {
            AnimCategory::Sword => self.blockhit,
            AnimCategory::Consumable => self.consume,
            AnimCategory::Bow => self.bow,
        }
    }
}

static STATE: OnceLock<Mutex<AnimState>> = OnceLock::new();

fn state() -> &'static Mutex<AnimState> {
    STATE.get_or_init(|| Mutex::new(AnimState::default()))
}

#[derive(Default)]
pub struct OldAnimationsMod;

#[mod_api::horizon_mod]
impl Hooks for OldAnimationsMod {
    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        if let Ok(mut st) = state().lock() {
            st.catalog.ensure_loaded(host);
        }
    }

    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("oldanim"));
        event.commands.push(Command::new("oldanim toggle"));
        event.commands.push(Command::new("oldanim blockhit"));
        event.commands.push(Command::new("oldanim consume"));
        event.commands.push(Command::new("oldanim bow"));
        event.commands.push(Command::new("oldanim speed <ticks:int>"));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let cmd = event.command.trim();
        let rest = if cmd == "oldanim" {
            ""
        } else if let Some(after) = cmd.strip_prefix("oldanim ") {
            after.trim()
        } else {
            return Flow::Continue;
        };

        let Ok(mut st) = state().lock() else {
            return Flow::Cancel;
        };

        if rest.is_empty() {
            let on_off = |b: bool| if b { "§a開" } else { "§c關" };
            let _ = host.chat_line(Text::literal(format!(
                "§6[1.7 動畫] §f總開關: {} §7| §f劍格擋揮擊: {} §7| §f吃喝揮手: {} §7| §f拉弓揮手: {} §7| §f揮動幀數: §e{}t",
                on_off(st.enabled),
                on_off(st.blockhit),
                on_off(st.consume),
                on_off(st.bow),
                st.swing_duration
            )));
            let _ = host.chat_line(Text::literal(
                "§7用法: /oldanim toggle | blockhit | consume | bow | speed <3-12> (或按 F7 切換)",
            ));
            return Flow::Cancel;
        }

        let (sub, arg) = match rest.split_once(' ') {
            Some((s, a)) => (s.trim(), a.trim()),
            None => (rest, ""),
        };

        let reply = match sub {
            "toggle" => {
                st.enabled = !st.enabled;
                if !st.enabled {
                    st.swing.reset();
                }
                if st.enabled {
                    "§a[1.7 動畫] 已開啟 1.7 經典動畫 (按 F7 切換)".to_owned()
                } else {
                    "§e[1.7 動畫] 已關閉 1.7 經典動畫 (按 F7 切換)".to_owned()
                }
            }
            "blockhit" => {
                st.blockhit = !st.blockhit;
                format!(
                    "§6[1.7 動畫] §f劍格擋揮擊 (Blockhit): {}",
                    if st.blockhit { "§a開" } else { "§c關" }
                )
            }
            "consume" => {
                st.consume = !st.consume;
                format!(
                    "§6[1.7 動畫] §f吃東西/喝藥水揮手: {}",
                    if st.consume { "§a開" } else { "§c關" }
                )
            }
            "bow" => {
                st.bow = !st.bow;
                format!(
                    "§6[1.7 動畫] §f拉弓揮手: {}",
                    if st.bow { "§a開" } else { "§c關" }
                )
            }
            "speed" => match arg.parse::<i32>() {
                Ok(n) if (3..=12).contains(&n) => {
                    st.swing_duration = n;
                    format!("§6[1.7 動畫] §f揮動時長已設為 §e{n} ticks §7(預設 6)")
                }
                _ => "§c[1.7 動畫] 請輸入 3 到 12 之間的整數，例如 /oldanim speed 6".to_owned(),
            },
            _ => "§e[1.7 動畫] 未知子指令，請輸入 §f/oldanim §e查看用法".to_owned(),
        };

        let _ = host.chat_line_tagged("old_animations_status", Text::literal(reply));
        Flow::Cancel
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || event.key != "key.keyboard.f7" {
            return;
        }
        if !host.playing() {
            return;
        }
        if let Ok(mut st) = state().lock() {
            st.enabled = !st.enabled;
            if !st.enabled {
                st.swing.reset();
            }
            let msg = if st.enabled {
                "§a[1.7 動畫] 已開啟 1.7 經典動畫 (F7 切換 / /oldanim 設定)"
            } else {
                "§e[1.7 動畫] 已關閉 1.7 經典動畫 (F7 切換 / /oldanim 設定)"
            };
            let _ = host.chat_line_tagged("old_animations_status", Text::literal(msg));
        }
    }

    fn client_click_input(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut ClientClickInputEvent,
    ) -> Option<ClickInput> {
        if let Ok(mut st) = state().lock() {
            st.attack_down = event.vanilla.attack_down;
            st.use_down = event.vanilla.use_down;
            if !event.held_repeat && event.vanilla.attack_clicks > 0 {
                st.attack_clicked = true;
            }
        }
        // Leave vanilla clicks and packets completely untouched.
        None
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let Ok(mut st) = state().lock() else {
            return;
        };
        if !st.enabled || !host.playing() {
            st.swing.reset();
            st.attack_down = false;
            st.use_down = false;
            st.attack_clicked = false;
            return;
        }

        st.tick_counter = st.tick_counter.wrapping_add(1);
        st.catalog.ensure_loaded(host);

        let attack_down = host
            .mapping("key.attack")
            .ok()
            .flatten()
            .map_or(st.attack_down, |m| m.down);
        st.attack_down = attack_down;
        let use_down = host
            .mapping("key.use")
            .ok()
            .flatten()
            .map_or(st.use_down, |m| m.down);
        st.use_down = use_down;

        let aiming_at_block = matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. }));

        st.swing.tick();

        if use_down && ((attack_down && aiming_at_block) || st.attack_clicked) {
            let duration = st.swing_duration;
            st.swing.start_if_able(duration);
        } else if !use_down {
            st.swing.reset();
        }

        st.attack_clicked = false;
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        if event.render.hand != Hand::Main {
            return Flow::Continue;
        }
        let Some(stack) = event.render.stack else {
            return Flow::Continue;
        };

        let (progress, use_down) = {
            let Ok(mut st) = state().lock() else {
                return Flow::Continue;
            };
            if !st.enabled || !st.use_down {
                return Flow::Continue;
            }
            st.catalog.ensure_loaded(host);
            let Some(cat) = st.catalog.classify(stack.item()) else {
                return Flow::Continue;
            };
            if !st.category_enabled(cat) {
                return Flow::Continue;
            }

            // For swords, Horizon's `legacy_item_pose` already applies `attack` when vanilla
            // itself is swinging (`render.swing > 0`). On servers like Hypixel where vanilla
            // swings intermittently run between shield/block updates, reset our synthetic swing
            // and wait a 2-tick grace window so we never fight vanilla or inject 1-frame snaps
            // when vanilla's swing wraps through 0.0.
            if cat == AnimCategory::Sword {
                if event.render.swing > 1e-3 {
                    st.last_vanilla_sword_swing_tick = st.tick_counter;
                    st.swing.reset();
                    return Flow::Continue;
                }
                if st.tick_counter.saturating_sub(st.last_vanilla_sword_swing_tick) < 2 {
                    return Flow::Continue;
                }
            }

            let p = st.swing.progress(event.render.partial);
            (p, st.use_down)
        };

        if !use_down || progress <= 1e-4 {
            return Flow::Continue;
        }

        let left = host.gui_options().main_hand_left;
        let (translation, rotation) = swing_hand_delta(left, event.render.equip, progress);

        event.render.translation[0] += translation[0];
        event.render.translation[1] += translation[1];
        event.render.translation[2] += translation[2];
        event.render.rotation[0] += rotation[0];
        event.render.rotation[1] += rotation[1];
        event.render.rotation[2] += rotation[2];

        Flow::Continue
    }
}
