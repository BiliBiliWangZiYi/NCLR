//! Horizon 0342a42 (MC 26.4.1) clean-room port of Reliquary Reincarnations (`reliquary`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic/`).
//! Horizon host glue, parts, commands, and event hooks live here.

pub mod rules;
mod game;

use game::lock;
use mod_api::*;
use rules::{
    AltarState, AltarTickResult, BulletType, PlayerRelicState, DYE_COLORS, MOB_CHARMS,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "reliquary info",
    "reliquary status",
    "reliquary tome status",
    "reliquary tome charge <amount:integer>",
    "reliquary tome craft <item:id>",
    "reliquary medallion status",
    "reliquary medallion add <xp:integer>",
    "reliquary medallion withdraw <xp:integer>",
    "reliquary charm list",
    "reliquary coin toggle",
    "reliquary handgun status",
    "reliquary handgun load <magazine:id>",
    "reliquary altar status",
    "reliquary tear value <item:id>",
];

/// Passive protections seen in a player's hands/inventory during the recent tick window.
#[derive(Clone, Debug, Default)]
pub struct PassiveCache {
    pub entity_id: u32,
    pub last_tick: u64,
    pub has_angelheart_vial: bool,
    pub has_phoenix_down: bool,
    pub has_angelic_feather: bool,
    pub has_witherless_rose: bool,
    pub has_kraken_shell: bool,
    pub has_infernal_claws: bool,
    pub has_salamander_eye: bool,
    pub has_twilight_cloak: bool,
    pub has_fortune_coin: bool,
    pub has_hero_medallion: bool,
    pub charmed_entities: HashSet<&'static str>,
}

/// Shared runtime state across hooks and attached Parts.
#[derive(Default)]
pub struct State {
    pub tick: Mutex<u64>,
    pub players: Mutex<HashMap<u128, PlayerRelicState>>,
    pub passives: Mutex<HashMap<u128, PassiveCache>>,
    pub entity_to_player: Mutex<HashMap<u32, u128>>,
    pub altars: Mutex<HashMap<(String, [i32; 3]), AltarState>>,
    pub lilypads: Mutex<HashSet<(String, [i32; 3])>>,
}

impl State {
    fn player_state<R>(&self, player: u128, f: impl FnOnce(&mut PlayerRelicState) -> R) -> R {
        let mut map = lock(&self.players);
        f(map.entry(player).or_default())
    }

    fn note_passive(&self, entity_id: u32, item_id: &str) {
        let tick = *lock(&self.tick);
        let maybe_uuid = lock(&self.entity_to_player).get(&entity_id).copied();
        let Some(uuid) = maybe_uuid else { return };
        let mut map = lock(&self.passives);
        let cache = map.entry(uuid).or_default();
        if tick > cache.last_tick + 2 {
            cache.has_angelheart_vial = false;
            cache.has_phoenix_down = false;
            cache.has_angelic_feather = false;
            cache.has_witherless_rose = false;
            cache.has_kraken_shell = false;
            cache.has_infernal_claws = false;
            cache.has_salamander_eye = false;
            cache.has_twilight_cloak = false;
            cache.has_fortune_coin = false;
            cache.has_hero_medallion = false;
            cache.charmed_entities.clear();
        }
        cache.entity_id = entity_id;
        cache.last_tick = tick;
        match item_id {
            "reliquary:angelheart_vial" => cache.has_angelheart_vial = true,
            "reliquary:phoenix_down" => cache.has_phoenix_down = true,
            "reliquary:angelic_feather" => cache.has_angelic_feather = true,
            "reliquary:witherless_rose" => cache.has_witherless_rose = true,
            "reliquary:kraken_shell" => cache.has_kraken_shell = true,
            "reliquary:infernal_claws" => cache.has_infernal_claws = true,
            "reliquary:salamander_eye" => cache.has_salamander_eye = true,
            "reliquary:twilight_cloak" => cache.has_twilight_cloak = true,
            "reliquary:fortune_coin" => cache.has_fortune_coin = true,
            "reliquary:hero_medallion" => cache.has_hero_medallion = true,
            _ => {}
        }
    }

    fn passive_for_entity(&self, entity_id: u32) -> Option<PassiveCache> {
        let uuid = lock(&self.entity_to_player).get(&entity_id).copied()?;
        lock(&self.passives).get(&uuid).cloned()
    }

    pub fn should_cancel_fall(&self, entity_id: u32) -> bool {
        self.passive_for_entity(entity_id)
            .is_some_and(|c| c.has_angelic_feather || c.has_phoenix_down)
    }

    pub fn should_cancel_damage(&self, entity_id: u32, damage_type: &str) -> bool {
        let Some(cache) = self.passive_for_entity(entity_id) else {
            return false;
        };
        (cache.has_witherless_rose && rules::is_wither_damage(damage_type))
            || (cache.has_infernal_claws && rules::is_fire_damage(damage_type))
            || (cache.has_salamander_eye && rules::is_fire_projectile(damage_type))
            || (cache.has_kraken_shell && rules::is_drowning_damage(damage_type))
            || (cache.has_angelic_feather && rules::is_fall_damage(damage_type))
    }

    pub fn tick_world(&self) -> Vec<(String, [i32; 3])> {
        {
            let mut t = lock(&self.tick);
            *t = t.wrapping_add(1);
        }
        {
            let mut players = lock(&self.players);
            for p in players.values_mut() {
                p.handgun.tick();
            }
        }
        let mut altars = lock(&self.altars);
        let mut done = Vec::new();
        for ((dim, pos), altar) in altars.iter_mut() {
            if matches!(altar.tick(1), AltarTickResult::Completed) {
                done.push((dim.clone(), *pos));
            }
        }
        done
    }

    pub fn advance_server_tick(&self, host: &mut dyn ServerHost) {
        for (dim, pos) in self.tick_world() {
            let above = [pos[0], pos[1] + 1, pos[2]];
            if let Some(level) = host.level(&dim) {
                let _ = game::set_block(host, level, above, "minecraft:glowstone");
            }
        }
    }

    pub fn try_death_protection(&self, entity_id: u32) -> bool {
        let Some(cache) = self.passive_for_entity(entity_id) else {
            return false;
        };
        if cache.has_angelheart_vial || cache.has_phoenix_down {
            let uuid = lock(&self.entity_to_player).get(&entity_id).copied();
            if let Some(u) = uuid {
                self.player_state(u, |p| {
                    if cache.has_angelheart_vial {
                        p.angelheart_saves += 1;
                    } else {
                        p.phoenix_down_saves += 1;
                    }
                });
            }
            true
        } else {
            false
        }
    }
}

/// Passive relic hook anchor attached to protection/utility items.
struct PassiveRelicPart(Arc<State>, &'static str);

#[mod_api::horizon_part]
impl ItemPart for PassiveRelicPart {
    fn inventory_tick(&self, _host: &mut dyn ServerHost, _event: &mut InventoryTickEvent<'_>) {
        // Active flag scanning runs in player_tick_post where we have the owning PlayerRef.
        let _ = (&self.0, self.1);
    }
}

/// Right-click handler for active Reliquary items.
struct ActiveRelicPart(Arc<State>, &'static str);

#[mod_api::horizon_part]
impl ItemPart for ActiveRelicPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else { return None };
        let player = event.player;
        lock(&self.0.entity_to_player).insert(event.player_entity_id as u32, player);

        let msg = match self.1 {
            "reliquary:fortune_coin" => {
                let on = self.0.player_state(player, |p| {
                    p.fortune_coin_enabled = !p.fortune_coin_enabled;
                    p.fortune_coin_enabled
                });
                format!("Fortune Coin magnet: {}", if on { "ON" } else { "OFF" })
            }
            "reliquary:handgun" => {
                let res = self.0.player_state(player, |p| {
                    let level = 0;
                    if let Some(bullet) = p.handgun.try_fire(level) {
                        Ok((bullet, p.handgun.rounds))
                    } else if p.handgun.cooldown_ticks > 0 {
                        Err(format!("Handgun cooling down ({} ticks).", p.handgun.cooldown_ticks))
                    } else {
                        Err("Handgun empty. Load a magazine with /reliquary handgun load <magazine:id>.".to_string())
                    }
                });
                match res {
                    Ok((bullet, rem)) => {
                        format!(
                            "Fired {} shot (dmg {:.1}). Rounds left: {}.",
                            bullet.as_str(),
                            bullet.base_damage(),
                            rem
                        )
                    }
                    Err(e) => e,
                }
            }
            "reliquary:ender_staff" => {
                let mode = self.0.player_state(player, |p| {
                    p.ender_staff_mode = p.ender_staff_mode.next();
                    (p.ender_staff_mode, p.ender_staff_pearls)
                });
                format!("Ender Staff mode: {} (pearls: {}).", mode.0.as_str(), mode.1)
            }
            "reliquary:rending_gale" => {
                let state = self.0.player_state(player, |p| {
                    p.rending_gale_mode = p.rending_gale_mode.next();
                    (p.rending_gale_mode, p.rending_gale_charge)
                });
                format!("Rending Gale mode: {} (charge: {}).", state.0.as_str(), state.1)
            }
            "reliquary:alkahestry_tome" => {
                let charge = self.0.player_state(player, |p| p.tome.charge);
                format!(
                    "Alkahestry Tome charge: {}/{}. Use /reliquary tome craft <item:id>.",
                    charge,
                    rules::config::TOME_CHARGE_LIMIT
                )
            }
            "reliquary:hero_medallion" => {
                let (xp, on) = self.0.player_state(player, |p| {
                    p.hero_medallion_enabled = !p.hero_medallion_enabled;
                    (p.hero_medallion_xp, p.hero_medallion_enabled)
                });
                format!(
                    "Hero Medallion XP absorb: {} (stored XP: {}).",
                    if on { "ON" } else { "OFF" },
                    xp
                )
            }
            "reliquary:void_tear" => {
                let (item, count) = self.0.player_state(player, |p| {
                    (p.void_tear_item.clone().unwrap_or_else(|| "empty".into()), p.void_tear_count)
                });
                format!("Void Tear holds: {} x{}", item, count)
            }
            "reliquary:infernal_tear" => {
                "Infernal Tear ready. Check values with /reliquary tear value <item:id>.".to_string()
            }
            "reliquary:sojourner_staff" => {
                let torches = self.0.player_state(player, |p| p.sojourner_torches);
                format!(
                    "Sojourner's Staff torches stored: {}/{}.",
                    torches,
                    rules::config::SOJOURNER_TORCH_LIMIT
                )
            }
            "reliquary:twilight_cloak" => {
                let on = self.0.player_state(player, |p| {
                    p.twilight_cloak_enabled = !p.twilight_cloak_enabled;
                    p.twilight_cloak_enabled
                });
                format!(
                    "Twilight Cloak stealth: {} (max light {}).",
                    if on { "ON" } else { "OFF" },
                    rules::config::TWILIGHT_CLOAK_MAX_LIGHT_LEVEL
                )
            }
            _ => return None,
        };

        game::tell(server, player, msg);
        Some(InteractionResult::Success)
    }
}

/// Melee weapon bonus handler for Mercy Cross (2x undead) & Magicbane (enchant scaling).
struct RelicWeaponPart(Arc<State>, &'static str);

#[mod_api::horizon_part]
impl ItemPart for RelicWeaponPart {
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        let _ = &self.0;
        let bonus = match self.1 {
            "reliquary:mercy_cross" => {
                let mult = rules::mercy_cross_damage_multiplier(event.kind);
                if mult > 1.0 { 6.0 } else { 0.0 }
            }
            "reliquary:magicbane" => {
                let ench_count = event
                    .stack
                    .components()
                    .map(|c| match c.as_nbt().get(&"minecraft:enchantments".into()) {
                        Some(Tag::Compound(m)) => m.len() as u32,
                        _ => 0,
                    })
                    .unwrap_or(0);
                rules::magicbane_bonus_damage(ench_count)
            }
            _ => 0.0,
        };
        if bonus > 0.0 {
            if let Some(target) = host.entity(event.entity) {
                let _ = target.hurt(host, "minecraft:magic", bonus, None, None);
            }
        }
    }
}

/// Main Horizon mod struct for Reliquary Reincarnations.
#[derive(Default)]
pub struct Reliquary {
    state: Arc<State>,
}

impl Reliquary {
    fn run_command(&self, host: &mut dyn ServerHost, cmd: &CommandInvocation, player: Option<u128>) -> Option<String> {
        let lits: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
        if lits.first() != Some(&"reliquary") {
            return None;
        }
        let pid = player.unwrap_or(0);
        match lits.as_slice() {
            ["reliquary", "info"] => Some(format!(
                "Reliquary Reincarnations v{} (Horizon 26.4.1 clean-room port): 39 blocks, 84 items, {} mob charms, {} alkahestry recipes.",
                rules::MOD_VERSION,
                MOB_CHARMS.len(),
                rules::ALKAHESTRY_RECIPES.len()
            )),
            ["reliquary", "status"] => Some(self.state.player_state(pid, |p| {
                format!(
                    "Tome: {}/{} | Medallion XP: {} ({}) | Ender pearls: {}/{} ({}) | Coin: {} | Gale: {}/{} ({}) | Handgun: {} ({} rounds)",
                    p.tome.charge,
                    rules::config::TOME_CHARGE_LIMIT,
                    p.hero_medallion_xp,
                    if p.hero_medallion_enabled { "ON" } else { "OFF" },
                    p.ender_staff_pearls,
                    rules::config::ENDER_STAFF_PEARL_LIMIT,
                    p.ender_staff_mode.as_str(),
                    if p.fortune_coin_enabled { "ON" } else { "OFF" },
                    p.rending_gale_charge,
                    rules::config::RENDING_GALE_CHARGE_LIMIT,
                    p.rending_gale_mode.as_str(),
                    p.handgun.loaded_bullet.map(BulletType::as_str).unwrap_or("empty"),
                    p.handgun.rounds
                )
            })),
            ["reliquary", "tome", "status"] => Some(self.state.player_state(pid, |p| {
                format!(
                    "Alkahestry Tome charge: {}/{}",
                    p.tome.charge,
                    rules::config::TOME_CHARGE_LIMIT
                )
            })),
            ["reliquary", "tome", "charge"] => {
                let amount = arg_int(cmd, 0).max(0) as u32;
                let (added, total) = self.state.player_state(pid, |p| {
                    let added = p.tome.add_charge(amount);
                    (added, p.tome.charge)
                });
                Some(format!(
                    "Charged Alkahestry Tome +{} (now {}/{}).",
                    added,
                    total,
                    rules::config::TOME_CHARGE_LIMIT
                ))
            }
            ["reliquary", "tome", "craft"] => {
                let id = arg_str(cmd, 0);
                let result = self.state.player_state(pid, |p| p.tome.craft(&id));
                match result {
                    Ok(recipe) => {
                        if let Some(u) = player {
                            if host.player(u).is_some() {
                                if let Some(stack) = game::stack(host, recipe.item_id, recipe.result_count) {
                                    let _ = game::give(host, u, stack);
                                }
                            }
                        }
                        let rem = self.state.player_state(pid, |p| p.tome.charge);
                        Some(format!(
                            "Transmuted {} x{} (cost {}, remaining charge {}).",
                            recipe.item_id, recipe.result_count, recipe.charge_cost, rem
                        ))
                    }
                    Err(e) => Some(format!("Alkahestry craft failed: {}.", e)),
                }
            }
            ["reliquary", "medallion", "status"] => Some(self.state.player_state(pid, |p| {
                format!(
                    "Hero Medallion XP: {} (absorb: {})",
                    p.hero_medallion_xp,
                    if p.hero_medallion_enabled { "ON" } else { "OFF" }
                )
            })),
            ["reliquary", "medallion", "add"] => {
                let xp = arg_int(cmd, 0).max(0) as u64;
                let total = self.state.player_state(pid, |p| {
                    p.deposit_medallion_xp(xp);
                    p.hero_medallion_xp
                });
                Some(format!("Deposited {} XP into Hero Medallion (total: {}).", xp, total))
            }
            ["reliquary", "medallion", "withdraw"] => {
                let xp = arg_int(cmd, 0).max(0) as u64;
                let (taken, rem) = self.state.player_state(pid, |p| {
                    let taken = p.withdraw_medallion_xp(xp);
                    (taken, p.hero_medallion_xp)
                });
                Some(format!("Withdrew {} XP from Hero Medallion (remaining: {}).", taken, rem))
            }
            ["reliquary", "charm", "list"] => {
                let names: Vec<&str> = MOB_CHARMS.iter().map(|c| c.charm_id).collect();
                Some(format!("Mob Charms ({}): {}", names.len(), names.join(", ")))
            }
            ["reliquary", "coin", "toggle"] => {
                let on = self.state.player_state(pid, |p| {
                    p.fortune_coin_enabled = !p.fortune_coin_enabled;
                    p.fortune_coin_enabled
                });
                Some(format!("Fortune Coin magnet: {}", if on { "ON" } else { "OFF" }))
            }
            ["reliquary", "handgun", "status"] => Some(self.state.player_state(pid, |p| {
                format!(
                    "Handgun: {} ({}/{} rounds, cooldown {} ticks)",
                    p.handgun.loaded_bullet.map(BulletType::as_str).unwrap_or("empty"),
                    p.handgun.rounds,
                    rules::config::HANDGUN_MAGAZINE_CAPACITY,
                    p.handgun.cooldown_ticks
                )
            })),
            ["reliquary", "handgun", "load"] => {
                let mag = arg_str(cmd, 0);
                let Some(bullet) = BulletType::from_magazine_item(&mag) else {
                    return Some(format!("Unknown magazine: {}.", mag));
                };
                self.state.player_state(pid, |p| p.handgun.load_magazine(bullet, 0));
                Some(format!(
                    "Loaded {} magazine ({} rounds).",
                    bullet.as_str(),
                    rules::config::HANDGUN_MAGAZINE_CAPACITY
                ))
            }
            ["reliquary", "altar", "status"] => {
                let altars = lock(&self.state.altars);
                if altars.is_empty() {
                    Some("No active Alkahestry Altars tracked.".to_string())
                } else {
                    let active = altars.values().filter(|a| a.active).count();
                    Some(format!("Tracked Alkahestry Altars: {} ({} active).", altars.len(), active))
                }
            }
            ["reliquary", "tear", "value"] => {
                let id = arg_str(cmd, 0);
                match rules::infernal_tear_xp(&id) {
                    Some(xp) => Some(format!(
                        "Infernal Tear value for {}: {} XP.",
                        rules::normalize_item_id(&id),
                        xp
                    )),
                    None => Some(format!("{} has no Infernal Tear XP value.", id)),
                }
            }
            _ => None,
        }
    }
}

fn arg_int(cmd: &CommandInvocation, index: usize) -> i32 {
    match cmd.arguments.get(index).map(|a| &a.value) {
        Some(CommandArgumentValue::Integer(v)) => *v,
        Some(CommandArgumentValue::Long(v)) => *v as i32,
        _ => 0,
    }
}

fn arg_str(cmd: &CommandInvocation, index: usize) -> String {
    match cmd.arguments.get(index).map(|a| &a.value) {
        Some(CommandArgumentValue::Id(id)) => id.to_string(),
        Some(CommandArgumentValue::String(s)) => s.clone(),
        _ => String::new(),
    }
}

#[mod_api::horizon_mod]
impl Hooks for Reliquary {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        let pedestals: Vec<String> = DYE_COLORS.iter().map(|c| format!("reliquary:{c}_pedestal")).collect();
        let passive_pedestals: Vec<String> = DYE_COLORS
            .iter()
            .map(|c| format!("reliquary:{c}_passive_pedestal"))
            .collect();
        let ped_refs: Vec<&str> = pedestals.iter().map(String::as_str).collect();
        let pped_refs: Vec<&str> = passive_pedestals.iter().map(String::as_str).collect();

        let _ = r.block_entity_type("alkahestry_altar").blocks(&["reliquary:alkahestry_altar"]).build();
        let _ = r.block_entity_type("apothecary_cauldron").blocks(&["reliquary:apothecary_cauldron"]).build();
        let _ = r.block_entity_type("apothecary_mortar").blocks(&["reliquary:apothecary_mortar"]).build();
        let _ = r.block_entity_type("pedestal").blocks(&ped_refs).build();
        let _ = r.block_entity_type("passive_pedestal").blocks(&pped_refs).build();

        for id in [
            "reliquary:fortune_coin",
            "reliquary:handgun",
            "reliquary:ender_staff",
            "reliquary:rending_gale",
            "reliquary:alkahestry_tome",
            "reliquary:hero_medallion",
            "reliquary:void_tear",
            "reliquary:infernal_tear",
            "reliquary:sojourner_staff",
            "reliquary:twilight_cloak",
        ] {
            let key = r.item_key(id);
            r.item_part(key, ActiveRelicPart(s.clone(), id));
        }

        for id in [
            "reliquary:angelheart_vial",
            "reliquary:phoenix_down",
            "reliquary:angelic_feather",
            "reliquary:witherless_rose",
            "reliquary:kraken_shell",
            "reliquary:infernal_claws",
            "reliquary:salamander_eye",
            "reliquary:twilight_cloak",
            "reliquary:fortune_coin",
            "reliquary:hero_medallion",
        ] {
            let key = r.item_key(id);
            r.item_part(key, PassiveRelicPart(s.clone(), id));
        }

        for id in ["reliquary:mercy_cross", "reliquary:magicbane"] {
            let key = r.item_key(id);
            r.item_part(key, RelicWeaponPart(s.clone(), id));
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let player = event
            .command
            .entity
            .and_then(|e| lock(&self.state.entity_to_player).get(&e.id()).copied());
        match self.run_command(host, event.command, player) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        self.state.advance_server_tick(host);
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(server) = host else { return };
        let uuid = event.player.uuid();
        let entity_id = event.player.entity().id();
        lock(&self.state.entity_to_player).insert(entity_id, uuid);

        if let Some(living) = server.living(event.player.entity()) {
            for hand in [Hand::Main, Hand::Off] {
                if let Some(stack) = living.hand_item(server, hand) {
                    let id = game::item_id(server, &stack);
                    if id.starts_with("reliquary:") {
                        self.state.note_passive(entity_id, id);
                    }
                }
            }
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(server) = host else { return Flow::Continue };
        let pos = event.click.pos;
        let dim = server.dimension().to_string();
        let block = server
            .level(server.dimension())
            .and_then(|l| l.block_state(server, pos))
            .map(|s| game::block_id(server, Some(s.block())))
            .unwrap_or("");

        match block {
            "reliquary:alkahestry_altar" => {
                let tick = *lock(&self.state.tick);
                let seed = tick
                    ^ ((pos[0] as u64).wrapping_mul(31))
                    ^ ((pos[2] as u64).wrapping_mul(17));
                let activated = {
                    let mut altars = lock(&self.state.altars);
                    let altar = altars
                        .entry((dim, pos))
                        .or_insert_with(|| AltarState::new(server.dimension(), pos));
                    altar.insert_redstone(seed)
                };
                if activated {
                    *event.cancellation_result = InteractionResult::Success;
                    event.cancelled = true;
                    return Flow::Cancel;
                }
            }
            "reliquary:fertile_lily_pad" => {
                lock(&self.state.lilypads).insert((dim, pos));
            }
            _ => {}
        }
        Flow::Continue
    }

    fn living_fall(&self, _context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        if self.state.should_cancel_fall(event.entity) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn living_incoming_damage(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if event.entity >= 0 && self.state.should_cancel_damage(event.entity as u32, event.source.damage_type) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn living_death_protection(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingDeathProtectionEvent<'_>,
    ) -> Flow {
        if event.entity >= 0 && self.state.try_death_protection(event.entity as u32) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn pickup_xp(&self, _host: &mut dyn ServerHost, event: &mut PickupXpEvent<'_>) -> Flow {
        let absorbed = self.state.player_state(event.player, |p| {
            if p.hero_medallion_enabled && event.value > 0 {
                p.deposit_medallion_xp(event.value as u64);
                true
            } else {
                false
            }
        });
        if absorbed {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let Some((entity_id, kind)) = event.context.entity else { return };
        let rules_for_mob = rules::mob_drops_for_entity(kind);
        if rules_for_mob.is_empty() {
            return;
        }
        let tick = *lock(&self.state.tick);
        for (idx, rule) in rules_for_mob.iter().enumerate() {
            let seed = tick
                .wrapping_mul(6364136223846793005)
                .wrapping_add(u64::from(entity_id))
                .wrapping_add((idx as u64) * 131);
            if rules::should_drop_mob_item(*rule, 0, seed) {
                if let Some(stack) = game::stack(host, rule.drop_item, 1) {
                    event.drops.push(stack);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("reliquary", Box::new(Reliquary::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("reliquary"));
        });
    }

    #[test]
    fn command_placeholders_follow_horizon_rules() {
        for usage in COMMANDS {
            assert!(!usage.contains(":int>"), "bad placeholder in {usage}");
            assert!(!usage.contains(":word>"), "bad placeholder in {usage}");
        }
    }

    #[test]
    fn reliquary_commands_execute_state_transitions() {
        let entries = vec![ModEntry::new("reliquary", Box::new(Reliquary::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mod_inst = Reliquary::default();
            let mut host = FakeHost::new();
            let dim = DimensionKey::OVERWORLD;

            let info_cmd = CommandInvocation::new(
                vec!["reliquary".into(), "info".into()],
                vec![],
                dim,
                [0.0; 3],
            );
            let info = mod_inst.run_command(&mut host, &info_cmd, Some(42)).unwrap();
            assert!(info.contains("Reliquary Reincarnations"));
            assert!(info.contains("39 blocks"));

            let charge_cmd = CommandInvocation::new(
                vec!["reliquary".into(), "tome".into(), "charge".into()],
                vec![CommandArgument::new("amount".into(), CommandArgumentValue::Integer(100))],
                dim,
                [0.0; 3],
            );
            let charged = mod_inst.run_command(&mut host, &charge_cmd, Some(42)).unwrap();
            assert!(charged.contains("+100"));

            let craft_cmd = CommandInvocation::new(
                vec!["reliquary".into(), "tome".into(), "craft".into()],
                vec![CommandArgument::new("item".into(), CommandArgumentValue::String("minecraft:diamond".into()))],
                dim,
                [0.0; 3],
            );
            let crafted = mod_inst.run_command(&mut host, &craft_cmd, Some(42)).unwrap();
            assert!(crafted.contains("minecraft:diamond x2"));
            assert!(crafted.contains("remaining charge 36"));

            let tear_cmd = CommandInvocation::new(
                vec!["reliquary".into(), "tear".into(), "value".into()],
                vec![CommandArgument::new("item".into(), CommandArgumentValue::String("minecraft:nether_star".into()))],
                dim,
                [0.0; 3],
            );
            let tear = mod_inst.run_command(&mut host, &tear_cmd, Some(42)).unwrap();
            assert!(tear.contains("192 XP"));

            let load_cmd = CommandInvocation::new(
                vec!["reliquary".into(), "handgun".into(), "load".into()],
                vec![CommandArgument::new("magazine".into(), CommandArgumentValue::String("reliquary:exorcism_magazine".into()))],
                dim,
                [0.0; 3],
            );
            let loaded = mod_inst.run_command(&mut host, &load_cmd, Some(42)).unwrap();
            assert!(loaded.contains("exorcism magazine (8 rounds)"));
        });
    }

    #[test]
    fn passive_cache_protects_against_wither_fire_drown_fall() {
        let state = State::default();
        lock(&state.entity_to_player).insert(7, 99);
        state.note_passive(7, "reliquary:witherless_rose");
        state.note_passive(7, "reliquary:infernal_claws");
        state.note_passive(7, "reliquary:kraken_shell");
        state.note_passive(7, "reliquary:angelic_feather");
        state.note_passive(7, "reliquary:angelheart_vial");

        assert!(state.should_cancel_fall(7));
        assert!(state.should_cancel_damage(7, "minecraft:wither"));
        assert!(state.should_cancel_damage(7, "minecraft:lava"));
        assert!(state.should_cancel_damage(7, "minecraft:drown"));
        assert!(state.should_cancel_damage(7, "minecraft:fall"));
        assert!(!state.should_cancel_damage(7, "minecraft:mob_attack"));

        assert!(state.try_death_protection(7));
        assert_eq!(state.player_state(99, |p| p.angelheart_saves), 1);
        assert!(!state.try_death_protection(1234));
    }

    #[test]
    fn hero_medallion_absorbs_xp_pickup() {
        let mod_inst = Reliquary::default();
        let mut host = FakeHost::new();
        mod_inst.state.player_state(55, |p| p.hero_medallion_enabled = true);
        let mut ev = PickupXpEvent {
            player: 55,
            dimension: "minecraft:overworld",
            orb: 1,
            value: 17,
            count: 1,
            cancelled: false,
        };
        assert_eq!(mod_inst.pickup_xp(&mut host, &mut ev), Flow::Cancel);
        assert!(ev.cancelled);
        assert_eq!(mod_inst.state.player_state(55, |p| p.hero_medallion_xp), 17);
    }

    #[test]
    fn altar_state_machine_completes_on_server_tick() {
        let entries = vec![ModEntry::new("reliquary", Box::new(Reliquary::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mod_inst = Reliquary::default();
            let mut host = FakeHost::new();
            let mut altar = AltarState::new("minecraft:overworld", [0, 64, 0]);
            altar.insert_redstone(0);
            altar.insert_redstone(0);
            assert!(altar.insert_redstone(0));
            altar.ticks_remaining = 2;
            lock(&mod_inst.state.altars).insert(("minecraft:overworld".into(), [0, 64, 0]), altar);

            assert!(mod_inst.state.tick_world().is_empty());
            assert!(lock(&mod_inst.state.altars)[&("minecraft:overworld".into(), [0, 64, 0])].active);
            let completed = mod_inst.state.tick_world();
            assert_eq!(completed, vec![("minecraft:overworld".to_string(), [0, 64, 0])]);
            assert!(!lock(&mod_inst.state.altars)[&("minecraft:overworld".into(), [0, 64, 0])].active);
            let _ = &mut host;
        });
    }

    #[test]
    fn additional_commands_and_id_arguments_work() {
        let entries = vec![ModEntry::new("reliquary", Box::new(Reliquary::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mod_inst = Reliquary::default();
            let mut host = FakeHost::new();
            let dim = DimensionKey::OVERWORLD;

            let status = mod_inst
                .run_command(&mut host, &CommandInvocation::new(vec!["reliquary".into(), "status".into()], vec![], dim, [0.0; 3]), Some(7))
                .unwrap();
            assert!(status.contains("Tome: 0/1000"));
            assert!(status.contains("Medallion XP: 0 (OFF)"));

            let add_xp = mod_inst
                .run_command(
                    &mut host,
                    &CommandInvocation::new(
                        vec!["reliquary".into(), "medallion".into(), "add".into()],
                        vec![CommandArgument::new("xp".into(), CommandArgumentValue::Integer(125))],
                        dim,
                        [0.0; 3],
                    ),
                    Some(7),
                )
                .unwrap();
            assert!(add_xp.contains("total: 125"));

            let withdraw_xp = mod_inst
                .run_command(
                    &mut host,
                    &CommandInvocation::new(
                        vec!["reliquary".into(), "medallion".into(), "withdraw".into()],
                        vec![CommandArgument::new("xp".into(), CommandArgumentValue::Integer(50))],
                        dim,
                        [0.0; 3],
                    ),
                    Some(7),
                )
                .unwrap();
            assert!(withdraw_xp.contains("Withdrew 50 XP"));
            assert!(withdraw_xp.contains("remaining: 75"));

            let coin_on = mod_inst
                .run_command(&mut host, &CommandInvocation::new(vec!["reliquary".into(), "coin".into(), "toggle".into()], vec![], dim, [0.0; 3]), Some(7))
                .unwrap();
            assert!(coin_on.contains("ON"));

            let charms = mod_inst
                .run_command(&mut host, &CommandInvocation::new(vec!["reliquary".into(), "charm".into(), "list".into()], vec![], dim, [0.0; 3]), Some(7))
                .unwrap();
            assert!(charms.contains("Mob Charms (14)"));
            assert!(charms.contains("guardian"));

            let altar = mod_inst
                .run_command(&mut host, &CommandInvocation::new(vec!["reliquary".into(), "altar".into(), "status".into()], vec![], dim, [0.0; 3]), Some(7))
                .unwrap();
            assert!(altar.contains("No active Alkahestry Altars"));

            let bad_mag = mod_inst
                .run_command(
                    &mut host,
                    &CommandInvocation::new(
                        vec!["reliquary".into(), "handgun".into(), "load".into()],
                        vec![CommandArgument::new("magazine".into(), CommandArgumentValue::String("reliquary:fake_magazine".into()))],
                        dim,
                        [0.0; 3],
                    ),
                    Some(7),
                )
                .unwrap();
            assert!(bad_mag.contains("Unknown magazine"));

            let tear_diamond = mod_inst
                .run_command(
                    &mut host,
                    &CommandInvocation::new(
                        vec!["reliquary".into(), "tear".into(), "value".into()],
                        vec![CommandArgument::new("item".into(), CommandArgumentValue::String("minecraft:diamond".into()))],
                        dim,
                        [0.0; 3],
                    ),
                    Some(7),
                )
                .unwrap();
            assert!(tear_diamond.contains("32 XP"));
        });
    }

    #[test]
    fn phoenix_down_and_stale_passive_cache_reset() {
        let state = State::default();
        lock(&state.entity_to_player).insert(11, 101);
        state.note_passive(11, "reliquary:phoenix_down");
        assert!(state.should_cancel_fall(11));
        assert!(state.try_death_protection(11));
        assert_eq!(state.player_state(101, |p| p.phoenix_down_saves), 1);

        // Advancing past the 2-tick window clears stale protections on next note_passive.
        *lock(&state.tick) = 10;
        state.note_passive(11, "reliquary:fortune_coin");
        assert!(!state.should_cancel_fall(11));
        assert!(!state.try_death_protection(11));
    }

    #[test]
    fn handgun_cooldown_ticks_down_and_fires_again() {
        let state = State::default();
        state.player_state(3, |p| p.handgun.load_magazine(BulletType::Neutral, 0));
        assert_eq!(state.player_state(3, |p| p.handgun.cooldown_ticks), rules::config::HANDGUN_BASE_RELOAD_TICKS);
        for _ in 0..rules::config::HANDGUN_BASE_RELOAD_TICKS {
            state.tick_world();
        }
        let fired = state.player_state(3, |p| p.handgun.try_fire(0));
        assert_eq!(fired, Some(BulletType::Neutral));
        assert_eq!(state.player_state(3, |p| p.handgun.rounds), 7);
    }
}
