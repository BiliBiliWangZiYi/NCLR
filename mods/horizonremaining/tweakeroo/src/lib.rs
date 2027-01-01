//! Tweakeroo's adapter to Horizon: the trait mod the launcher links into the
//! game. It turns Horizon's typed hooks into the core's configuration, menu
//! and rule calls, and acts through the `ClientHost`.
//!
//! Two small mixins (`horizon-mod.toml`) cover what the mod API has no route
//! for: the gamma override and the block breaking cooldown (`native_tick`),
//! and the mouse look while the free camera or aim lock holds the player
//! (`native_look_turn`).
//!
//! Rust adaptation of Tweakeroo and MaLiLib by masa, sakura-ryoko and
//! contributors. LGPL-3.0-or-later.
#![deny(unsafe_code)]

use mod_api::{
    CalculatePlayerTurnEvent, CameraPoseEvent, ClientHost, ClientLevelUnloadEvent,
    ClientMiningPredictEvent, ClientTickPreEvent, CommandEvent, CrosshairTarget, Flow,
    GuiLayerPreEvent, Hooks, InputKeyEvent, InteractionAttempt, InteractionKey,
    InteractionKeyMappingTriggeredEvent, ItemStack, LivingFlyingSpeedEvent, LoopContext, MenuClick,
    MouseScrollingEvent, MovementInputEvent, RegisterClientCommandsEvent, RenderFogEvent,
    RenderFramePreEvent, RenderHandEvent, RenderLivingPreEvent, ScreenCharTypedPreEvent,
    ScreenKeyPressedPreEvent, ScreenKeyReleasedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, SwapWith, Text, Zoom, ZoomEvent,
};
use serde_json::json;
use std::sync::Mutex;
use tweakeroo_core::{self as core, ui::Draw};

/// The mod id: its screen, its config file's name.
pub const MOD_ID: &str = "tweakeroo";
/// The sprite the game shows the mod's uploaded image as (`ClientHost::mod_image`).
const MOD_IMAGE: &str = "horizon/modimage";
const USAGE: &str =
    "/tweakeroo config | get <option> | set <option> <value> | bind <action> <keys>";

/// What the window's last client tick knew, for hooks that get no host
/// (`living_flying_speed`) and for the mixin helpers.
#[derive(Default)]
struct Shared {
    /// The local player's entity id and whether it is flying.
    player: Option<(u32, bool)>,
    /// The fly speed the player's abilities give, for scaling sprint flight.
    fly_speed: f32,
    /// The fly speed Tweakeroo sets, while `tweakFlySpeed` is on.
    fly_override: Option<f32>,
    /// The gamma Tweakeroo sets, while `tweakGammaOverride` is on.
    gamma: Option<f32>,
    /// The override was on last tick: the game's own gamma is put back once.
    gamma_applied: bool,
    no_break_cooldown: bool,
    /// The free camera or aim lock is holding the player's look.
    look: LookHold,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum LookHold {
    #[default]
    None,
    FreeCamera,
    AimLock,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

/// What the client tick mixin applies to the game's own state.
pub struct NativeTick {
    pub gamma: Option<f32>,
    pub restore_gamma: bool,
    pub no_break_cooldown: bool,
}

/// Called by the `client-tick` mixin once a client tick, before the game's
/// tick: the gamma override and the breaking cooldown, which have no API.
pub fn native_tick() -> NativeTick {
    shared(|s| {
        let restore_gamma = s.gamma.is_none() && s.gamma_applied;
        s.gamma_applied = s.gamma.is_some();
        NativeTick {
            gamma: s.gamma,
            restore_gamma,
            no_break_cooldown: s.no_break_cooldown,
        }
    })
}

/// Called by the `look-turn` mixin with each mouse or controller look, in
/// `Entity.turn` units. True takes the look away from the player: the free
/// camera turns instead, or aim lock keeps the view.
pub fn native_look_turn(x: f64, y: f64) -> bool {
    match shared(|s| s.look) {
        LookHold::None => false,
        LookHold::AimLock => true,
        LookHold::FreeCamera => {
            if let Some(camera) = core::state().runtime.camera.as_mut() {
                camera.turn(x, y);
            }
            true
        }
    }
}

#[derive(Default)]
struct Tweakeroo;

fn our_screen(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(MOD_ID)
}

fn list_allows(cfg: &core::Config, mode: &str, black: &str, white: &str, id: &str) -> bool {
    match cfg.string(mode) {
        "blacklist" => !cfg.list(black).contains(&id),
        "whitelist" => cfg.list(white).contains(&id),
        _ => true,
    }
}

/// The side index MaLiLib's `PositionUtils` gives a face normal.
fn side(face: [i32; 3]) -> u8 {
    if face[0] != 0 {
        u8::from(face[0] > 0)
    } else if face[1] != 0 {
        2 + u8::from(face[1] > 0)
    } else {
        4 + u8::from(face[2] > 0)
    }
}

/// Whether a vanilla mapping (`key.attack`, `key.forward`…) is held.
fn mapping_down(host: &dyn ClientHost, name: &str) -> bool {
    host.mapping(name).ok().flatten().is_some_and(|m| m.down)
}

fn item_id(host: &dyn ClientHost, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Two stacks of one item with the same components, apart from count and damage.
fn same_kind(a: &ItemStack, b: &ItemStack) -> bool {
    if a.item() != b.item() {
        return false;
    }
    let mut a = a.clone();
    if a.set_count(b.count()).is_err() {
        return false;
    }
    if b.damage_component().is_some() {
        a.set_damage(b.damage());
    } else {
        a.clear_damage();
    }
    a == *b
}

/// MaLiLib `EquipmentUtils.isAnyTool`: the regular tool items and miscellaneous tools.
fn is_tool(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack.filter(|s| s.count() > 0) else {
        return false;
    };
    let name = item_id(host, stack);
    if matches!(
        name.as_str(),
        "minecraft:shears"
            | "minecraft:flint_and_steel"
            | "minecraft:fishing_rod"
            | "minecraft:brush"
    ) {
        return true;
    }
    let tagged = host
        .registry_entry("minecraft:item", &name)
        .and_then(|entry| host.registry_entry_in_tag(&entry, "minecraft:enchantable/mining"))
        .unwrap_or(false);
    let regular = tagged
        || ["_pickaxe", "_axe", "_hoe", "_shovel"]
            .iter()
            .any(|suffix| name.contains(suffix));
    regular
        && host
            .item_default_component(stack.item(), "minecraft:tool")
            .is_some()
}

/// The local player's inventory as the menu's slots: the held hotbar slot, the
/// stacks by inventory index (hotbar 0-8, then the main inventory 9-35) and
/// whether the cursor carries a stack.
struct Inventory {
    menu: mod_api::MenuRef,
    selected: usize,
    stacks: Vec<Option<ItemStack>>,
    offhand: Option<ItemStack>,
    carrying: bool,
}

/// The inventory menu's slot of inventory index `i` (vanilla `InventoryMenu`).
fn menu_slot(i: usize) -> usize {
    if i < 9 { 36 + i } else { i }
}

fn inventory(host: &dyn ClientHost) -> Option<Inventory> {
    let player = host.local_player()?;
    let menu = player.container_menu(host)?;
    // Only the player's own inventory menu has this slot order.
    if menu.container_id(host)? != 0 {
        return None;
    }
    let selected = player.selected_slot(host)?;
    let stacks = (0..36)
        .map(|i| menu.slot(host, menu_slot(i)).flatten())
        .collect();
    Some(Inventory {
        menu,
        selected,
        stacks,
        offhand: menu.slot(host, 45).flatten(),
        carrying: menu.carried(host).flatten().is_some(),
    })
}

impl Inventory {
    fn held(&self) -> Option<&ItemStack> {
        self.stacks.get(self.selected)?.as_ref()
    }
}

/// The block under the crosshair: its position, face and id.
fn target_block(host: &dyn ClientHost) -> Option<([i32; 3], [i32; 3], String)> {
    match host.crosshair_target()? {
        CrosshairTarget::Block { pos, state, hit } => Some((
            [pos.x, pos.y, pos.z],
            hit.face,
            state.block().id(host).to_owned(),
        )),
        _ => None,
    }
}

impl Tweakeroo {
    /// The actions hotkeys queued, the menu's opening and closing, and the
    /// widget atlas upload. Runs on the window's frames.
    fn frame(&self, host: &mut dyn ClientHost) {
        let mut s = core::state();
        s.initialize(&host.instance_dir().join("config"));
        let actions = std::mem::take(&mut s.runtime.actions);
        for action in actions {
            match action.as_str() {
                "openConfigGui" => {
                    drop(s);
                    let opened = host.mod_screen_open(MOD_ID);
                    s = core::state();
                    s.ui.open = opened;
                }
                "toggleAccuratePlacementProtocol" => s.config.toggle("accuratePlacementProtocol"),
                "freeCameraPlayerInputs" => s.config.toggle("freeCameraPlayerInputs"),
                "freeCameraPlayerMovement" => s.config.toggle("freeCameraPlayerMovement"),
                name if name.starts_with("hotbarSwap") && name != "hotbarSwapBase" => {
                    if s.config.enabled("tweakHotbarSwap")
                        && let Ok(row) = name.trim_start_matches("hotbarSwap").parse::<usize>()
                        && (1..=3).contains(&row)
                    {
                        drop(s);
                        if let Some(inv) = inventory(host).filter(|inv| !inv.carrying) {
                            let clicks: Vec<_> = (0..9u8)
                                .map(|i| MenuClick::Swap {
                                    slot: row * 9 + usize::from(i),
                                    with: SwapWith::Hotbar(i),
                                })
                                .collect();
                            inv.menu.click(host, &clicks);
                        }
                        s = core::state();
                    }
                }
                "freeCameraPresetAdd" => {
                    if let Some(c) = s.runtime.camera {
                        s.runtime.camera_presets.push(c);
                    }
                }
                "freeCameraPresetCycle" => {
                    if !s.runtime.camera_presets.is_empty() {
                        s.runtime.camera_preset =
                            (s.runtime.camera_preset + 1) % s.runtime.camera_presets.len();
                        s.runtime.camera = Some(s.runtime.camera_presets[s.runtime.camera_preset]);
                    }
                }
                "freeCameraPresetDeleteAll" => s.runtime.camera_presets.clear(),
                "freeCameraPresetDelete" => {
                    let index = s.runtime.camera_preset;
                    if index < s.runtime.camera_presets.len() {
                        s.runtime.camera_presets.remove(index);
                        s.runtime.camera_preset = 0;
                    }
                }
                name if name.starts_with("flyPreset") => {
                    if let Ok(index) = name.trim_start_matches("flyPreset").parse::<usize>() {
                        s.runtime.fly_preset = index;
                        s.runtime.fly_adjustment = 0.;
                    }
                }
                name if name.starts_with("flyIncrement") => {
                    let increment =
                        s.config
                            .number(&name.replacen("flyIncrement", "flySpeedIncrement", 1));
                    s.runtime.fly_adjustment += increment;
                }
                name if name.starts_with("placementRestrictionMode") => {
                    let mode = name
                        .trim_start_matches("placementRestrictionMode")
                        .to_lowercase();
                    s.config.set("placementRestrictionMode", json!(mode));
                }
                name if name.starts_with("breakingRestrictionMode") => {
                    let mode = name
                        .trim_start_matches("breakingRestrictionMode")
                        .to_lowercase();
                    s.config.set("breakingRestrictionMode", json!(mode));
                }
                _ => (),
            }
        }
        if s.ui.close {
            let core::State { ui, config, .. } = &mut *s;
            ui.finish(config);
            drop(s);
            host.mod_screen_close(MOD_ID);
            s = core::state();
        }
        if s.ui.open && !our_screen(host) {
            let core::State { ui, config, .. } = &mut *s;
            ui.finish(config);
        }
        let upload = s.ui.open && !s.runtime.icons_ready;
        if !s.ui.open {
            s.runtime.icons_ready = false;
        }
        if upload {
            drop(s);
            let uploaded = upload_widgets(host);
            s = core::state();
            s.runtime.icons_ready = uploaded;
        }
        let gamma = s
            .config
            .enabled("tweakGammaOverride")
            .then(|| s.config.number("gammaOverrideValue") as f32);
        let fly = s.config.enabled("tweakFlySpeed").then(|| {
            let preset = s.runtime.fly_preset.max(1);
            (s.config.number(&format!("flySpeedPreset{preset}")) + s.runtime.fly_adjustment).max(0.)
                as f32
        });
        let no_break_cooldown = s.config.enabled("disableBlockBreakCooldown");
        if !s.ui.open
            && let Err(e) = s.save()
        {
            eprintln!("tweakeroo: {e}");
        }
        drop(s);
        shared(|sh| {
            sh.gamma = gamma;
            sh.fly_override = fly;
            sh.no_break_cooldown = no_break_cooldown;
        });
    }

    /// The window's client tick: free camera movement, held and periodic
    /// clicks, aim snapping and the inventory tweaks.
    fn tick(&self, host: &mut dyn ClientHost) {
        let playing = host.playing();
        let player = host.local_player();
        let abilities = player.and_then(|p| p.abilities(host));
        shared(|sh| {
            sh.player = player
                .zip(abilities)
                .map(|(p, a)| (p.entity().id(), a.flying));
            sh.fly_speed = abilities.map_or(0.05, |a| a.fly_speed);
        });
        let mut s = core::state();
        if !playing {
            let release_attack = std::mem::take(&mut s.runtime.synthetic_attack);
            let release_use = std::mem::take(&mut s.runtime.synthetic_use);
            s.runtime.attack.reset();
            s.runtime.use_key.reset();
            s.runtime.aim = None;
            drop(s);
            if release_attack {
                let _ = host.set_mapping_down("key.attack", false);
            }
            if release_use {
                let _ = host.set_mapping_down("key.use", false);
            }
            shared(|sh| sh.look = LookHold::None);
            return;
        }
        if s.config.enabled("disableParticles") {
            host.clear_particles();
        }
        let camera = host.camera();
        // The player's own view, not the camera's: third person and the free camera move the camera.
        let player_look = player.and_then(|p| p.entity().rotation(&*host));
        let free_camera = s.config.enabled("tweakFreeCamera");
        if free_camera {
            if s.runtime.camera.is_none()
                && let Some(c) = camera.as_ref()
            {
                s.runtime.camera = Some(core::Camera {
                    position: c.position,
                    yaw: c.yaw,
                    pitch: c.pitch,
                });
            }
            if !s.config.enabled("freeCameraPlayerMovement") {
                let axis = |positive: &str, negative: &str| {
                    f64::from(
                        i32::from(mapping_down(host, positive))
                            - i32::from(mapping_down(host, negative)),
                    )
                };
                let forward = axis("key.forward", "key.back");
                let strafe = axis("key.left", "key.right");
                let up = axis("key.jump", "key.sneak");
                let speed = if s.config.enabled("tweakFlySpeed") {
                    s.config
                        .number(&format!("flySpeedPreset{}", s.runtime.fly_preset.max(1)))
                        * 20.
                } else {
                    0.5
                };
                if let Some(c) = s.runtime.camera.as_mut() {
                    c.move_by(forward, strafe, up, speed);
                }
            }
        } else {
            s.runtime.camera = None;
        }
        s.runtime.tick = s.runtime.tick.wrapping_add(1);

        let attack_hold = s.config.enabled("tweakHoldAttack");
        let use_hold = s.config.enabled("tweakHoldUse");
        let periodic_attack = s.config.enabled("tweakPeriodicAttack");
        let periodic_use = s.config.enabled("tweakPeriodicUse");
        let mut attack_click = false;
        let mut use_click = false;
        let ai = s.config.number("periodicAttackInterval").max(0.) as u64;
        let ui = s.config.number("periodicUseInterval").max(0.) as u64;
        let ah = s.config.enabled("tweakPeriodicHoldAttack");
        let uh = s.config.enabled("tweakPeriodicHoldUse");
        let a_interval = s.config.number("periodicHoldAttackInterval").max(0.) as u64;
        let a_duration = s.config.number("periodicHoldAttackDuration").max(0.) as u64;
        let u_interval = s.config.number("periodicHoldUseInterval").max(0.) as u64;
        let u_duration = s.config.number("periodicHoldUseDuration").max(0.) as u64;
        let attack = attack_hold
            || if ah {
                s.runtime.attack.hold(a_interval, a_duration)
            } else if periodic_attack {
                attack_click = s.runtime.attack.click(ai);
                false
            } else {
                s.runtime.attack.reset();
                false
            };
        let use_key = use_hold
            || if uh {
                s.runtime.use_key.hold(u_interval, u_duration)
            } else if periodic_use {
                use_click = s.runtime.use_key.click(ui);
                false
            } else {
                s.runtime.use_key.reset();
                false
            };
        let set_attack = (attack != s.runtime.synthetic_attack).then_some(attack);
        let set_use = (use_key != s.runtime.synthetic_use).then_some(use_key);
        attack_click |= attack && !s.runtime.synthetic_attack;
        use_click |= use_key && !s.runtime.synthetic_use;
        s.runtime.synthetic_attack = attack;
        s.runtime.synthetic_use = use_key;

        let attack_down = attack || mapping_down(host, "key.attack");
        let use_down = use_key || mapping_down(host, "key.use");
        let inv = inventory(host);
        let held = inv.as_ref().and_then(|i| i.held());
        let creative = abilities.is_some_and(|a| a.instabuild);
        let fast_left = s.config.enabled("tweakFastLeftClick")
            && (creative || s.config.enabled("fastLeftClickAllowTools") || !is_tool(host, held));
        let fast_right = s.config.enabled("tweakFastRightClick")
            && self.fast_right_allowed(host, &s.config, inv.as_ref());
        let attacks = if fast_left && attack_down {
            s.config.number("fastLeftClickCount").max(1.) as u32
        } else {
            u32::from(attack_click)
        };
        let uses = if fast_right && use_down {
            s.config.number("fastRightClickCount").max(1.) as u32
        } else {
            u32::from(use_click)
        };

        let aim_lock = s.config.enabled("tweakAimLock");
        let mut rotation = None;
        if aim_lock {
            if let Some(look) = player_look {
                let aim = *s.runtime.aim.get_or_insert(look);
                if look != aim {
                    rotation = Some(aim);
                }
            }
        } else {
            s.runtime.aim = None;
            if s.config.enabled("tweakSnapAim")
                && let Some([player_yaw, player_pitch]) = player_look
            {
                let mode = s.config.string("snapAimMode");
                let close = s.config.enabled("snapAimOnlyCloseToAngle");
                let (mut yaw, mut pitch) = (player_yaw, player_pitch);
                if mode == "yaw" || mode == "both" {
                    yaw = core::rules::snap(
                        yaw as f64,
                        s.config.number("snapAimYawStep"),
                        close.then(|| s.config.number("snapAimThresholdYaw")),
                    ) as f32;
                }
                if mode == "pitch" || mode == "both" {
                    pitch = core::rules::snap(
                        pitch as f64,
                        s.config.number("snapAimPitchStep"),
                        close.then(|| s.config.number("snapAimThresholdPitch")),
                    ) as f32;
                }
                if [yaw, pitch] != [player_yaw, player_pitch] {
                    rotation = Some([yaw, pitch]);
                }
            }
        }
        let look = if free_camera && !s.config.enabled("freeCameraPlayerInputs") {
            LookHold::FreeCamera
        } else if aim_lock {
            LookHold::AimLock
        } else {
            LookHold::None
        };
        let inventory_tweak = self.inventory_tweak(host, &s.config, inv.as_ref());
        drop(s);

        shared(|sh| sh.look = look);
        if let Some(down) = set_attack {
            let _ = host.set_mapping_down("key.attack", down);
        }
        if let Some(down) = set_use {
            let _ = host.set_mapping_down("key.use", down);
        }
        for _ in 0..attacks {
            let _ = host.click_mapping("key.attack");
        }
        for _ in 0..uses {
            let _ = host.click_mapping("key.use");
        }
        if let Some([yaw, pitch]) = rotation {
            let _ = host.set_local_rotation(yaw, pitch);
        }
        if let (Some(inv), Some(source)) = (inv, inventory_tweak) {
            inv.menu.click(
                host,
                &[MenuClick::Swap {
                    slot: menu_slot(source),
                    with: SwapWith::Hotbar(inv.selected as u8),
                }],
            );
        }
    }

    fn fast_right_allowed(
        &self,
        host: &dyn ClientHost,
        cfg: &core::Config,
        inv: Option<&Inventory>,
    ) -> bool {
        if let Some(inv) = inv {
            for stack in [inv.held(), inv.offhand.as_ref()].into_iter().flatten() {
                if stack.count() > 0
                    && !list_allows(
                        cfg,
                        "fastRightClickListType",
                        "fastRightClickBlackList",
                        "fastRightClickWhiteList",
                        &item_id(host, stack),
                    )
                {
                    return false;
                }
            }
        }
        let block = target_block(host).map(|(_, _, id)| id);
        list_allows(
            cfg,
            "fastRightClickBlockListType",
            "fastRightClickBlockBlackList",
            "fastRightClickBlockWhiteList",
            block.as_deref().unwrap_or("minecraft:air"),
        )
    }

    /// `tweakSwapAlmostBrokenTools` and `tweakHandRestock`: the inventory
    /// index to swap into the held slot.
    fn inventory_tweak(
        &self,
        host: &dyn ClientHost,
        cfg: &core::Config,
        inv: Option<&Inventory>,
    ) -> Option<usize> {
        let inv = inv.filter(|inv| !inv.carrying)?;
        let held = inv.held()?;
        let capacity = host.max_damage(held.item()).unwrap_or(0);
        let protect = cfg.enabled("tweakSwapAlmostBrokenTools")
            && capacity > 0
            && capacity.saturating_sub(held.damage())
                <= cfg.number("itemSwapDurabilityThreshold") as u32;
        let restock = cfg.enabled("tweakHandRestock")
            && held.count() <= cfg.number("handRestockPreThreshold") as u32;
        if !protect && !restock {
            return None;
        }
        if restock
            && !list_allows(
                cfg,
                "handRestockListType",
                "handRestockBlackList",
                "handRestockWhiteList",
                &item_id(host, held),
            )
        {
            return None;
        }
        (0..36)
            .filter(|i| *i != inv.selected)
            .filter_map(|i| {
                let stack = inv.stacks[i].as_ref()?;
                if stack.count() == 0 || !same_kind(stack, held) {
                    return None;
                }
                if protect && stack.damage() >= held.damage() {
                    return None;
                }
                if restock && !protect && stack.count() <= held.count() {
                    return None;
                }
                Some((i, stack.count(), stack.damage()))
            })
            .max_by_key(|(_, count, damage)| (*count, u32::MAX - *damage))
            .map(|(i, _, _)| i)
    }

    /// Whether breaking may go on at `pos`: the free camera's input rule, the
    /// block type restriction and the breaking pattern and grid.
    fn allow_break(&self, host: &dyn ClientHost, pos: [i32; 3], face: [i32; 3]) -> bool {
        let mut s = core::state();
        if s.config.enabled("tweakFreeCamera") && !s.config.enabled("freeCameraPlayerInputs") {
            return false;
        }
        if s.config.enabled("tweakBlockTypeBreakRestriction")
            && let Some((at, _, name)) = target_block(host)
            && at == pos
            && !list_allows(
                &s.config,
                "blockTypeBreakRestrictionListType",
                "blockTypeBreakRestrictionBlackList",
                "blockTypeBreakRestrictionWhiteList",
                &name,
            )
        {
            return false;
        }
        if !s.config.enabled("tweakBreakingRestriction") && !s.config.enabled("tweakBreakingGrid") {
            return true;
        }
        let (first, first_side) = *s.runtime.first_break.get_or_insert((pos, side(face)));
        core::rules::position_allowed(
            pos,
            first,
            side(face),
            first_side,
            s.config
                .enabled("tweakBreakingRestriction")
                .then(|| s.config.string("breakingRestrictionMode")),
            s.config
                .enabled("tweakBreakingGrid")
                .then(|| s.config.number("breakingGridSize") as i32),
            1,
        )
    }

    fn command_reply(&self, rest: &str) -> Option<String> {
        let mut args = rest.trim().splitn(3, ' ');
        let verb = args.next().unwrap_or("");
        if verb.is_empty() || verb == "config" {
            core::state().runtime.actions.push("openConfigGui".into());
            return None;
        }
        let key = args.next().unwrap_or("");
        let mut s = core::state();
        Some(match verb {
            "set" => {
                let raw = args.next().unwrap_or("");
                let value = serde_json::from_str(raw).unwrap_or_else(|_| json!(raw));
                if s.config.set(key, value) {
                    format!("{key}: {}", s.config.values[key])
                } else {
                    format!("Invalid option or value: {key}")
                }
            }
            "bind" => {
                let keys = args.next().unwrap_or("");
                if s.config.hotkeys.contains_key(key) {
                    s.config.hotkeys.insert(key.into(), keys.into());
                    s.config.dirty = true;
                    format!("{key}: {keys}")
                } else {
                    format!("Unknown hotkey: {key}")
                }
            }
            "get" => s.config.values.get(key).map_or_else(
                || format!("Unknown option: {key}"),
                |v| format!("{key}: {v}"),
            ),
            _ => USAGE.into(),
        })
    }
}

/// Uploads MaLiLib's widget atlas as the mod's image, for the menu's icons.
fn upload_widgets(host: &mut dyn ClientHost) -> bool {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(core::GUI_WIDGETS));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let Some(size) = reader.output_buffer_size() else {
        return false;
    };
    let mut bytes = vec![0; size];
    let Ok(info) = reader.next_frame(&mut bytes) else {
        return false;
    };
    host.mod_image(info.width, info.height, &bytes[..info.buffer_size()])
}

#[mod_api::horizon_mod]
impl Hooks for Tweakeroo {
    fn render_frame_pre(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePreEvent) {
        self.frame(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        self.tick(host);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action == mod_api::KeyAction::Repeat {
            return;
        }
        let pressed = event.action != mod_api::KeyAction::Release;
        // The menu takes its own keys through the screen hooks; a release
        // still reaches the chord tracker here.
        if pressed && our_screen(host) {
            return;
        }
        let playing = host.playing();
        core::state().key(event.key, pressed, playing);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !our_screen(host) {
            return;
        }
        let draw = &mut *event.draw;
        let size = draw.size();
        let cursor = host.cursor();
        let done = host.translate("gui.done").unwrap_or_else(|| "Done".into());
        let language = host
            .client_session()
            .client_language()
            .unwrap_or_else(|| "en_us".into());
        let draws = {
            let mut s = core::state();
            let core::State { ui, config, .. } = &mut *s;
            let language = if config.string("translationMode") == "independent" {
                config.string("translationLanguage").to_owned()
            } else {
                language
            };
            ui.set_language(&language, &done);
            ui.draw(config, size, cursor, |text| draw.text_width(text))
        };
        for item in draws {
            match item {
                Draw::Fill(r, c) => draw.fill(r, c),
                Draw::Text(t, p, c) => draw.text(&t, p, c, false),
                Draw::Button {
                    rect,
                    text,
                    color,
                    enabled,
                    hovered,
                } => {
                    let sprite = if !enabled {
                        "gui/sprites/widget/button_disabled"
                    } else if hovered {
                        "gui/sprites/widget/button_highlighted"
                    } else {
                        "gui/sprites/widget/button"
                    };
                    draw.gui_nine_slice(sprite, rect, 0xffffffff);
                    let x = rect[0] + (rect[2] - draw.text_width(&text)) / 2.;
                    draw.text(
                        &text,
                        [x, rect[1] + 6.],
                        if enabled { color } else { 0xffa0a0a0 },
                        true,
                    );
                }
                Draw::Tooltip(lines, at) => {
                    let lines: Vec<_> = lines.into_iter().map(Text::literal).collect();
                    let _ = draw.gui_tooltip(&lines, at);
                }
                Draw::Icon { src, dst } => {
                    draw.sprite(MOD_IMAGE, src, dst, None);
                }
            }
        }
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !our_screen(host) {
            return Flow::Continue;
        }
        let mut s = core::state();
        let core::State { ui, config, .. } = &mut *s;
        ui.key(config, event.key, true);
        Flow::Cancel
    }

    fn screen_key_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyReleasedPreEvent<'_>,
    ) -> Flow {
        if !our_screen(host) {
            return Flow::Continue;
        }
        let mut s = core::state();
        s.key(event.key, false, false);
        let core::State { ui, config, .. } = &mut *s;
        ui.key(config, event.key, false);
        Flow::Cancel
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if !our_screen(host) {
            return Flow::Continue;
        }
        core::state().ui.character(event.c);
        Flow::Cancel
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !our_screen(host) {
            return Flow::Continue;
        }
        let cursor = host.cursor();
        let mut s = core::state();
        let core::State { ui, config, .. } = &mut *s;
        ui.click(config, cursor, event.button == 1);
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if event.button == 0 && our_screen(host) && core::state().ui.drag(host.cursor()) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if event.button == 0 && our_screen(host) && core::state().ui.release() {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if !our_screen(host) {
            return Flow::Continue;
        }
        core::state().ui.wheel(event.scroll[1]);
        Flow::Cancel
    }

    fn mouse_scrolling(&self, _host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        let mut s = core::state();
        if s.config.enabled("tweakZoom") && s.held("zoomActivate") {
            let step = s.config.number(if event.modifiers & 2 != 0 {
                "zoomFovDifferenceCtrl"
            } else {
                "zoomFovDifference"
            });
            let min = s.config.number("zoomMinimumFov").max(0.01);
            let max = s.config.number("zoomMaximumFov").max(min);
            let value = (s.config.number("zoomFov") - event.scroll[1] * step).clamp(min, max);
            s.config.set("zoomFov", json!(value));
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn movement_input(&self, _host: &dyn ClientHost, event: &mut MovementInputEvent) {
        let s = core::state();
        if s.config.enabled("tweakFreeCamera") && !s.config.enabled("freeCameraPlayerMovement") {
            event.forward = 0.;
            event.strafe = 0.;
            event.jump = false;
            event.sneak = false;
            event.forward_key = false;
            event.backward_key = false;
            event.left_key = false;
            event.right_key = false;
            event.sprint = false;
            return;
        }
        if s.config.enabled("tweakPermanentSneak") {
            event.sneak = true;
        }
    }

    fn zoom(&self, host: &dyn ClientHost, _event: &mut ZoomEvent) -> Option<Zoom> {
        let s = core::state();
        if !(s.config.enabled("tweakZoom") && s.held("zoomActivate")) {
            return None;
        }
        let fov = s.config.number("zoomFov").clamp(0.01, 179.) as f32;
        let base = host.graphics_options().fov;
        Some(Zoom {
            factor: (base / fov).max(1.),
            smooth: false,
            turn: if s.config.enabled("zoomAdjustMouseSensitivity") {
                fov / base
            } else {
                1.
            },
        })
    }

    fn camera_pose(&self, _host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        if let Some(camera) = core::state().runtime.camera {
            *event.position = camera.position;
            event.yaw = camera.yaw;
            event.pitch = camera.pitch;
        }
    }

    fn calculate_player_turn(&self, _host: &dyn ClientHost, event: &mut CalculatePlayerTurnEvent) {
        // The free camera turns with the mouse while the player keeps still,
        // so the cinematic camera's smoothing must not carry the player on.
        if shared(|s| s.look) != LookHold::None {
            event.cinematic_camera_enabled = false;
        }
    }

    fn render_fog(&self, _host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        let s = core::state();
        let fog = &mut *event.fog;
        if s.config.enabled("disableAllTerrainFog")
            || s.config.enabled("disableAtmosphericFog")
                && event.fog_type == mod_api::client::fog::FogType::Atmospheric
        {
            fog.environmental_start = 1e6;
            fog.environmental_end = 1e7;
            fog.render_distance_start = 1e6;
            fog.render_distance_end = 1e7;
        } else if s.config.enabled("disableRenderDistanceFog") {
            fog.render_distance_start = 1e6;
            fog.render_distance_end = 1e7;
        }
    }

    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        let layer = event
            .layer
            .strip_prefix("minecraft:")
            .unwrap_or(event.layer);
        let s = core::state();
        // The menu is drawn over the HUD; keep the hotbar and crosshair from bleeding through.
        if s.ui.open
            && matches!(
                layer,
                "hotbar"
                    | "crosshair"
                    | "player_health"
                    | "contextual_info_bar"
                    | "selected_item_name"
            )
            && our_screen(host)
        {
            return Flow::Cancel;
        }
        if s.config.enabled("tweakFreeCamera") {
            let hide = match layer {
                "hotbar" => !s.config.enabled("freeCameraShowHotBar"),
                "player_health" | "contextual_info_bar" => {
                    !s.config.enabled("freeCameraShowStatusBars")
                }
                _ => false,
            };
            if hide {
                return Flow::Cancel;
            }
        }
        let option = match layer {
            "boss_overlay" | "boss_health" => "disableBossBar",
            "scoreboard_sidebar" => "disableScoreboardRendering",
            _ => return Flow::Continue,
        };
        if s.config.enabled(option) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn render_hand(&self, _host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        let s = core::state();
        let off = event.render.hand == mod_api::client::first_person::Hand::Off;
        if off && s.config.enabled("disableOffhandRendering")
            || s.config.enabled("tweakFreeCamera") && !s.config.enabled("freeCameraShowHands")
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn render_living_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut RenderLivingPreEvent<'_>,
    ) -> Flow {
        let s = core::state();
        if s.config.enabled("disableEntityRendering")
            || event.entity.death_time > 0 && s.config.enabled("disableDeadMobRendering")
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn interaction_key_mapping_triggered(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        let mut s = core::state();
        if event.attempt == InteractionAttempt::Press {
            match event.key {
                InteractionKey::Attack => s.runtime.first_break = None,
                InteractionKey::Use => {
                    s.runtime.first_place = None;
                    s.runtime.placements = 0;
                }
                _ => (),
            }
        }
        if s.config.enabled("tweakFreeCamera")
            && !s.config.enabled("freeCameraPlayerInputs")
            && matches!(event.key, InteractionKey::Attack | InteractionKey::Use)
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn client_mining_predict(
        &self,
        host: &dyn ClientHost,
        event: &mut ClientMiningPredictEvent,
    ) -> Flow {
        let p = &event.prediction;
        if self.allow_break(host, p.pos, p.face) {
            Flow::Continue
        } else {
            Flow::Cancel
        }
    }

    fn living_flying_speed(
        &self,
        context: &dyn LoopContext,
        event: &mut LivingFlyingSpeedEvent<'_>,
    ) {
        if context.side() != mod_api::LoopSide::Client {
            return;
        }
        let (player, base, speed) = shared(|s| (s.player, s.fly_speed, s.fly_override));
        if let (Some((id, true)), Some(speed)) = (player, speed)
            && id == event.entity
        {
            // Vanilla doubles the abilities' fly speed while sprinting.
            let factor = if base > 0. { event.speed / base } else { 1. };
            event.speed = speed * factor;
        }
    }

    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        for usage in ["tweakeroo", "tweakeroo [arguments:text]"] {
            event.commands.push(mod_api::Command::new(usage));
        }
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let Some(rest) = event
            .command
            .trim_start()
            .strip_prefix("tweakeroo")
            .filter(|r| r.is_empty() || r.starts_with(' '))
        else {
            return Flow::Continue;
        };
        if let Some(reply) = self.command_reply(rest)
            && let Err(e) = host.chat_line(Text::literal(reply))
        {
            eprintln!("tweakeroo: chat line refused: {e:?}");
        }
        Flow::Cancel
    }

    fn client_level_unload(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientLevelUnloadEvent<'_>,
    ) {
        let mut s = core::state();
        s.config.set("tweakFreeCamera", json!(false));
        s.runtime = core::Runtime::default();
        drop(s);
        shared(|sh| {
            sh.player = None;
            sh.look = LookHold::None;
        });
    }
}
