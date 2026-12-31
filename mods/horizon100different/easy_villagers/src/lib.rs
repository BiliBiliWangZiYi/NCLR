//! Horizon port of Easy Villagers (`easy_villagers`).
//!
//! Pure domain rules and state machines live in `rules.rs` (zero Horizon types);
//! NBT serialization & host helpers live in `game.rs`; Horizon `Hooks`, `Parts`,
//! commands, and events live here.

pub mod rules;
mod game;

use game::ChamberState;
use mod_api::*;
use rules::{BlockKind, ChamberEvent, Config, CropKind, Rng, VillagerInfo};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Commands registered under `/easyvillagers`.
/// Uses Horizon typed argument placeholders (`<name:id>`, `<name:integer>`).
const COMMANDS: [&str; 7] = [
    "easyvillagers info",
    "easyvillagers config",
    "easyvillagers give_villager <profession:id>",
    "easyvillagers status <x:integer> <y:integer> <z:integer>",
    "easyvillagers cycle <x:integer> <y:integer> <z:integer>",
    "easyvillagers next_trade <x:integer> <y:integer> <z:integer>",
    "easyvillagers advance <x:integer> <y:integer> <z:integer> <ticks:integer>",
];

type Place = (String, [i32; 3]);

/// Shared runtime state across hooks and Parts.
pub struct State {
    config: Mutex<Config>,
    game_time: Mutex<u64>,
    rng: Mutex<Rng>,
    /// Loaded chamber states synced with block entity NBT.
    chambers: Mutex<HashMap<Place, ChamberState>>,
    /// Chamber states cached right before removal so `block_drops` can release stored contents.
    pending_drops: Mutex<HashMap<Place, ChamberState>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            config: Mutex::new(Config::default()),
            game_time: Mutex::new(0),
            rng: Mutex::new(Rng::new(0xE457_7111_A6E2)),
            chambers: Mutex::new(HashMap::new()),
            pending_drops: Mutex::new(HashMap::new()),
        }
    }
}

impl State {
    fn cfg(&self) -> Config {
        game::lock(&self.config).clone()
    }

    fn current_tick(&self) -> u64 {
        *game::lock(&self.game_time)
    }

    fn advance_tick(&self) -> u64 {
        let mut t = game::lock(&self.game_time);
        *t = t.wrapping_add(1);
        *t
    }

    fn get_or_load(&self, dim: &str, pos: [i32; 3], kind: BlockKind, nbt: &Compound) -> ChamberState {
        let key = (dim.to_string(), pos);
        let mut map = game::lock(&self.chambers);
        map.entry(key)
            .or_insert_with(|| game::load_chamber_nbt(kind, nbt))
            .clone()
    }

    fn put(&self, dim: &str, pos: [i32; 3], state: ChamberState) {
        game::lock(&self.chambers).insert((dim.to_string(), pos), state);
    }

    fn take(&self, dim: &str, pos: [i32; 3]) -> Option<ChamberState> {
        game::lock(&self.chambers).remove(&(dim.to_string(), pos))
    }

    /// Tick a single chamber by one tick. Returns `(event, dirty)`.
    fn tick_chamber(state: &mut ChamberState, game_time: u64, cfg: &Config, rng: &mut Rng) -> (ChamberEvent, bool) {
        let ev = match state {
            ChamberState::Trader(s) => s.tick_restock(cfg.trader_min_restock_time, cfg.trader_max_restock_time, rng),
            ChamberState::AutoTrader(s) => s.tick(game_time, cfg, rng),
            ChamberState::Farmer(s) => s.tick(game_time, cfg, rng),
            ChamberState::Breeder(s) => s.tick(cfg),
            ChamberState::Converter(s) => s.tick(cfg),
            ChamberState::IronFarm(s) => s.tick(cfg, rng),
            ChamberState::Incubator(s) => s.tick(game_time, cfg),
            ChamberState::InventoryViewer(_) => ChamberEvent::None,
        };
        let dirty = !matches!(ev, ChamberEvent::None);
        (ev, dirty)
    }
}

/// Root mod entry point.
#[derive(Default)]
pub struct EasyVillagers {
    s: Arc<State>,
}

/// Shared Part attached ONLY via `r.block_entity_part` (never also `r.block_part`).
struct MachinePart(Arc<State>);

impl MachinePart {
    fn kind_for_block(host: &dyn Host, block: BlockKey) -> Option<BlockKind> {
        BlockKind::from_id(game::block_name(host, block))
    }

    fn interact(&self, host: &mut dyn ServerHost, state: BlockState, click: &BlockClick<'_>) -> Option<InteractionResult> {
        if click.hand != Hand::Main {
            return None;
        }
        let kind = Self::kind_for_block(host, state.block())?;
        let dim = host.dimension().to_string();
        let pos = click.pos;
        let player = click.player;

        let mut chamber = {
            let map = game::lock(&self.0.chambers);
            map.get(&(dim.clone(), pos)).cloned()
        }
        .unwrap_or_else(|| ChamberState::default_for(kind));

        let sneaking = game::is_sneaking(host, player);
        let cfg = self.0.cfg();

        // Handle held item interactions first.
        if let Some(stack) = click.stack {
            let id = game::item_id(host, stack);
            if id == rules::VILLAGER_ITEM_ID {
                let info = game::read_villager_stack(stack);
                if insert_villager_into(&mut chamber, info) {
                    game::consume_one_from_hand(host, player, click.hand, stack);
                    self.0.put(&dim, pos, chamber.clone());
                    game::tell(host, player, format!("[Easy Villagers] Inserted villager into {}.", kind.display_name()));
                    return Some(InteractionResult::Success);
                }
                game::tell(host, player, format!("[Easy Villagers] {} has no free villager slot.", kind.display_name()));
                return Some(InteractionResult::Fail);
            }

            if let Some(msg) = try_insert_catalyst(&mut chamber, id) {
                game::consume_one_from_hand(host, player, click.hand, stack);
                self.0.put(&dim, pos, chamber);
                game::tell(host, player, format!("[Easy Villagers] {msg}"));
                return Some(InteractionResult::Success);
            }
        }

        // Sneak + empty hand (or any non-catalyst click while sneaking): extract villager.
        if sneaking {
            if let Some(v) = extract_villager_from(&mut chamber) {
                self.0.put(&dim, pos, chamber);
                if let Some(v_stack) = game::villager_stack(host, &v) {
                    game::give_or_drop(host, player, v_stack);
                }
                game::tell(host, player, format!("[Easy Villagers] Picked up {} from {}.", v.label(), kind.display_name()));
                return Some(InteractionResult::Success);
            }
        }

        // Regular right-click: collect ready outputs first, then print concise status.
        let collected = collect_outputs(host, player, &mut chamber);
        if collected > 0 {
            self.0.put(&dim, pos, chamber.clone());
            game::tell(host, player, format!("[Easy Villagers] Collected {collected} output item(s) from {}.", kind.display_name()));
        } else {
            game::tell(host, player, format!("[Easy Villagers] {}", chamber.describe(&cfg)));
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockPart for MachinePart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        self.interact(host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        self.interact(host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MachinePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_on_load(&self, host: HostSide<'_>, event: &mut BlockEntityOnLoadEvent) {
        let HostSide::Server(server) = host else { return };
        game::warm_names(server);
        let id_str = event.id.id(server);
        let Some(kind) = BlockKind::from_id(&id_str) else { return };
        let dim = server.dimension().to_string();
        if let Some(nbt) = event.entity.data(server) {
            let state = game::load_chamber_nbt(kind, &nbt);
            if let Some(pos) = event.entity.position(&*server) { self.0.put(&dim, pos, state); }
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(kind) = BlockKind::from_id(event.entity.id()) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let dim = host.dimension().to_string();
        let mut state = self.0.get_or_load(&dim, event.pos, kind, &event.entity.nbt);
        let tick = self.0.current_tick();
        let cfg = self.0.cfg();
        let (_ev, dirty) = {
            let mut rng = game::lock(&self.0.rng);
            State::tick_chamber(&mut state, tick, &cfg, &mut rng)
        };
        let nbt_changed = game::save_chamber_nbt_if_changed(&mut event.entity.nbt, &state);
        if dirty || nbt_changed {
            self.0.put(&dim, event.pos, state);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(Tag::Compound(sub)) = event.entity.nbt.get(&rules::CHAMBER_NBT_KEY.into()) {
            tag.insert(rules::CHAMBER_NBT_KEY.into(), Tag::Compound(sub.clone()));
        }
        Some(tag)
    }
}

/// Item part for `easy_villagers:villager`: right-clicking a block releases the villager entity.
struct VillagerItemPart;

#[mod_api::horizon_part]
impl ItemPart for VillagerItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        let HostSide::Server(server) = host else {
            return Some(InteractionResult::Success);
        };
        let info = game::read_villager_stack(event.stack);
        let spawn_pos = [
            f64::from(event.pos[0] + event.face[0]) + 0.5,
            f64::from(event.pos[1] + event.face[1]),
            f64::from(event.pos[2] + event.face[2]) + 0.5,
        ];
        let dim = server.dimension().to_string();
        let nbt = game::villager_entity_nbt(&info);
        if server.summon(&dim, "minecraft:villager", spawn_pos, nbt).is_some() {
            game::consume_one_from_hand(server, event.player, event.hand, event.stack);
            game::tell(server, event.player, format!("[Easy Villagers] Released {}.", info.label()));
            Some(InteractionResult::Success)
        } else {
            Some(InteractionResult::Fail)
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for EasyVillagers {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        for kind in BlockKind::ALL {
            let block_id = kind.id();
            let be = r
                .block_entity_type(kind.short_id())
                .blocks(&[block_id])
                .build();
            // Attach ONLY via `block_entity_part` (BlockEntityPart: BlockPart).
            let _ = r.block_entity_part(&be, MachinePart(self.s.clone()));
        }
        let villager_item = r.item_key(rules::VILLAGER_ITEM_ID);
        r.item_part(villager_item, VillagerItemPart);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut ServerTickEvent) {
        game::warm_names(host);
        let _ = self.s.advance_tick();
    }

    fn entity_interact(&self, host: HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main || event.kind != "minecraft:villager" {
            return None;
        }
        let HostSide::Server(server) = host else {
            return None;
        };
        let player = server.players().acting_player()?.uuid();
        if !game::is_sneaking(server, player) {
            return None;
        }
        let entity = server.entity(event.entity as u32)?;
        let nbt = entity.nbt(server).unwrap_or_default();
        let info = game::villager_info_from_entity_nbt(&nbt);
        let stack = game::villager_stack(server, &info)?;
        if !entity.discard(server) {
            return Some(InteractionResult::Fail);
        }
        game::give_or_drop(server, player, stack);
        game::tell(server, player, format!("[Easy Villagers] Picked up {}.", info.label()));
        Some(InteractionResult::Success)
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(kind) = BlockKind::from_id(game::known_block_name(event.state.block())) else {
            return Flow::Continue;
        };
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mut chamber = self
            .s
            .take(dim, pos)
            .or_else(|| game::lock(&self.s.pending_drops).remove(&(dim.to_string(), pos)))
            .or_else(|| {
                let be = event.block_entity?;
                let nbt = level.block_entity_data(be)?;
                Some(game::load_chamber_nbt(kind, &nbt))
            });
        let Some(mut state) = chamber.take() else { return Flow::Continue };
        let drop_pos = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        for v in state.drain_villagers() {
            if let Some(stack) = game::known_villager_stack(&v) {
                event.drops.push(ItemDrop::new(stack, drop_pos, [0.0, 0.15, 0.0], 10));
            }
        }
        for s in state.drain_items() {
            if let Some(stack) = game::known_make_stack(&s.id, s.count) {
                event.drops.push(ItemDrop::new(stack, drop_pos, [0.0, 0.15, 0.0], 10));
            }
        }
        Flow::Continue
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(msg) => {
                if let Some(line) = msg {
                    let _ = host.commands().feedback(Text::literal(line));
                }
                Flow::Cancel
            }
        }
    }
}

// ---- Interaction Helpers ----

fn insert_villager_into(chamber: &mut ChamberState, info: VillagerInfo) -> bool {
    match chamber {
        ChamberState::Trader(s) => s.insert_villager(info).is_none(),
        ChamberState::AutoTrader(s) => s.trader.insert_villager(info).is_none(),
        ChamberState::Farmer(s) => {
            if s.villager.is_none() {
                s.villager = Some(info);
                true
            } else {
                false
            }
        }
        ChamberState::Breeder(s) => s.insert_villager(info).is_none(),
        ChamberState::Converter(s) => {
            if s.villager.is_none() && s.output.is_none() {
                s.villager = Some(info);
                s.timer = 0;
                true
            } else {
                false
            }
        }
        ChamberState::IronFarm(s) => {
            if s.villager.is_none() {
                s.villager = Some(info);
                s.timer = 0;
                true
            } else {
                false
            }
        }
        ChamberState::Incubator(s) => s.insert_villager(info).is_none(),
        ChamberState::InventoryViewer(s) => {
            if s.villager.is_none() {
                s.villager = Some(info);
                true
            } else {
                false
            }
        }
    }
}

fn extract_villager_from(chamber: &mut ChamberState) -> Option<VillagerInfo> {
    match chamber {
        ChamberState::Trader(s) => {
            let v = s.villager.take();
            s.offers.clear();
            v
        }
        ChamberState::AutoTrader(s) => {
            let v = s.trader.villager.take();
            s.trader.offers.clear();
            v
        }
        ChamberState::Farmer(s) => s.villager.take(),
        ChamberState::Breeder(s) => s.remove_villager(),
        ChamberState::Converter(s) => s.output.take().or_else(|| {
            s.timer = 0;
            s.villager.take()
        }),
        ChamberState::IronFarm(s) => {
            s.timer = 0;
            s.villager.take()
        }
        ChamberState::Incubator(s) => {
            if !s.output.is_empty() {
                Some(s.output.remove(0))
            } else {
                s.active.take().or_else(|| {
                    (!s.input.is_empty()).then(|| s.input.remove(0))
                })
            }
        }
        ChamberState::InventoryViewer(s) => s.villager.take(),
    }
}

fn try_insert_catalyst(chamber: &mut ChamberState, item_id: &str) -> Option<String> {
    match chamber {
        ChamberState::Trader(s) => s
            .set_workstation(item_id)
            .then(|| format!("Set workstation to {item_id}.")),
        ChamberState::AutoTrader(s) => {
            if s.trader.set_workstation(item_id) {
                Some(format!("Set workstation to {item_id}."))
            } else if rules::insert_stack(&mut s.input, item_id, 1, rules::AutoTraderState::MAX_INPUT_SLOTS) == 0 {
                Some(format!("Loaded 1x {item_id} into Auto Trader input."))
            } else {
                None
            }
        }
        ChamberState::Farmer(s) => {
            let crop = CropKind::from_item(item_id)?;
            s.set_crop(crop);
            Some(format!("Planted {} in Farmer.", crop.id()))
        }
        ChamberState::Breeder(s) => {
            let pts = rules::food_points(item_id);
            if pts == 0 {
                return None;
            }
            if rules::insert_stack(&mut s.food, item_id, 1, rules::BreederState::MAX_FOOD_SLOTS) == 0 {
                Some(format!("Added food (+{pts} pt, total {}).", rules::total_food_points(&s.food)))
            } else {
                None
            }
        }
        ChamberState::Converter(s) => {
            if item_id == "minecraft:golden_apple" && !s.has_golden_apple {
                s.has_golden_apple = true;
                Some("Inserted Golden Apple into Converter.".to_string())
            } else if rules::is_weakness_item(item_id) && !s.has_weakness_potion {
                s.has_weakness_potion = true;
                Some("Inserted Weakness Potion into Converter.".to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn collect_outputs(host: &mut dyn ServerHost, player: u128, chamber: &mut ChamberState) -> u32 {
    let mut moved = 0u32;
    match chamber {
        ChamberState::Breeder(s) => {
            while let Some(baby) = s.output_babies.pop() {
                if let Some(stack) = game::villager_stack(host, &baby) {
                    game::give_or_drop(host, player, stack);
                    moved += 1;
                }
            }
        }
        ChamberState::Converter(s) => {
            if let Some(cured) = s.output.take() {
                if let Some(stack) = game::villager_stack(host, &cured) {
                    game::give_or_drop(host, player, stack);
                    moved += 1;
                }
            }
        }
        ChamberState::Incubator(s) => {
            for adult in s.output.drain(..) {
                if let Some(stack) = game::villager_stack(host, &adult) {
                    game::give_or_drop(host, player, stack);
                    moved += 1;
                }
            }
        }
        ChamberState::Farmer(s) => {
            for st in s.output.drain(..) {
                if let Some(stack) = game::make_stack(host, &st.id, st.count) {
                    moved += st.count;
                    game::give_or_drop(host, player, stack);
                }
            }
        }
        ChamberState::IronFarm(s) => {
            for st in s.output.drain(..) {
                if let Some(stack) = game::make_stack(host, &st.id, st.count) {
                    moved += st.count;
                    game::give_or_drop(host, player, stack);
                }
            }
        }
        ChamberState::AutoTrader(s) => {
            for st in s.output.drain(..) {
                if let Some(stack) = game::make_stack(host, &st.id, st.count) {
                    moved += st.count;
                    game::give_or_drop(host, player, stack);
                }
            }
        }
        _ => {}
    }
    moved
}

// ---- Command Dispatcher ----

fn int_arg(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

fn id_arg(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name)? {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(w) => Some(w.clone()),
        _ => None,
    }
}

fn run_command(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Option<Option<String>> {
    run_command_in_dim(s, host, source, cmd, None)
}

fn run_command_in_dim(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    dim_override: Option<&str>,
) -> Option<Option<String>> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"easyvillagers") {
        return None;
    }
    let cfg = s.cfg();
    let resolve_dim = |host: &dyn ServerHost| -> String {
        if let Some(d) = dim_override {
            return d.to_string();
        }
        cmd.dimension
            .id(host)
            .unwrap_or_else(|| "minecraft:overworld".into())
    };

    match words.as_slice() {
        ["easyvillagers", "info"] => {
            let names = BlockKind::ALL
                .iter()
                .map(|k| k.short_id())
                .collect::<Vec<_>>()
                .join(", ");
            Some(Some(format!(
                "Easy Villagers (Horizon port) | blocks={}/{} [{}] | item={}",
                BlockKind::ALL.len(),
                BlockKind::ALL.len(),
                names,
                rules::VILLAGER_ITEM_ID
            )))
        }
        ["easyvillagers", "config"] => Some(Some(format!(
            "Easy Villagers config | breed={}t convert={}t farm_speed=1/{} golem={}t incubator={}x restock={}..{}t auto_cd={}t cycling={}",
            cfg.breeding_time,
            cfg.converting_time,
            cfg.farm_speed,
            cfg.golem_spawn_time,
            cfg.incubator_speed,
            cfg.trader_min_restock_time,
            cfg.trader_max_restock_time,
            cfg.auto_trader_cooldown,
            cfg.trade_cycling
        ))),
        ["easyvillagers", "give_villager"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(Some("give_villager must be run by a player.".into()));
            };
            let prof = id_arg(cmd, "profession").unwrap_or_else(|| "minecraft:none".into());
            let info = VillagerInfo::adult(&prof);
            if let Some(stack) = game::villager_stack(host, &info) {
                game::give_or_drop(host, player.uuid(), stack);
                Some(Some(format!("Gave {}.", info.label())))
            } else {
                Some(Some("Item easy_villagers:villager is not registered.".into()))
            }
        }
        ["easyvillagers", "status"] => {
            let (Some(x), Some(y), Some(z)) = (int_arg(cmd, "x"), int_arg(cmd, "y"), int_arg(cmd, "z")) else {
                return Some(Some("Usage: /easyvillagers status <x> <y> <z>".into()));
            };
            let pos = [x, y, z];
            let dim = resolve_dim(host);
            let entry = game::lock(&s.chambers).get(&(dim, pos)).cloned();
            match entry {
                Some(st) => Some(Some(st.describe(&cfg))),
                None => Some(Some(format!("No loaded Easy Villagers chamber at {x} {y} {z}."))),
            }
        }
        ["easyvillagers", "cycle"] => {
            let (Some(x), Some(y), Some(z)) = (int_arg(cmd, "x"), int_arg(cmd, "y"), int_arg(cmd, "z")) else {
                return Some(Some("Usage: /easyvillagers cycle <x> <y> <z>".into()));
            };
            let pos = [x, y, z];
            let dim = resolve_dim(host);
            let mut map = game::lock(&s.chambers);
            let Some(st) = map.get_mut(&(dim, pos)) else {
                return Some(Some(format!("No loaded chamber at {x} {y} {z}.")));
            };
            let ok = match st {
                ChamberState::Trader(t) => t.cycle_trades(&cfg),
                ChamberState::AutoTrader(a) => a.trader.cycle_trades(&cfg),
                _ => false,
            };
            Some(Some(if ok {
                "Cycled trades.".into()
            } else {
                "Cannot cycle trades (locked XP, baby, no profession, or not a trader).".into()
            }))
        }
        ["easyvillagers", "next_trade"] => {
            let (Some(x), Some(y), Some(z)) = (int_arg(cmd, "x"), int_arg(cmd, "y"), int_arg(cmd, "z")) else {
                return Some(Some("Usage: /easyvillagers next_trade <x> <y> <z>".into()));
            };
            let pos = [x, y, z];
            let dim = resolve_dim(host);
            let mut map = game::lock(&s.chambers);
            let Some(ChamberState::AutoTrader(a)) = map.get_mut(&(dim, pos)) else {
                return Some(Some(format!("No Auto Trader at {x} {y} {z}.")));
            };
            a.next_trade();
            Some(Some(format!("Selected trade index {}.", a.trade_index)))
        }
        ["easyvillagers", "advance"] => {
            let (Some(x), Some(y), Some(z), Some(ticks)) = (
                int_arg(cmd, "x"),
                int_arg(cmd, "y"),
                int_arg(cmd, "z"),
                int_arg(cmd, "ticks"),
            ) else {
                return Some(Some("Usage: /easyvillagers advance <x> <y> <z> <ticks>".into()));
            };
            let steps = ticks.clamp(1, 20_000) as u64;
            let pos = [x, y, z];
            let dim = resolve_dim(host);
            let mut map = game::lock(&s.chambers);
            let Some(st) = map.get_mut(&(dim, pos)) else {
                return Some(Some(format!("No loaded chamber at {x} {y} {z}.")));
            };
            let mut tick = s.current_tick();
            let mut rng = game::lock(&s.rng);
            for _ in 0..steps {
                tick = tick.wrapping_add(1);
                let _ = State::tick_chamber(st, tick, &cfg, &mut rng);
            }
            Some(Some(format!("Advanced {steps}t -> {}", st.describe(&cfg))))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_all_block_entities_and_item_part_cleanly() {
        let entries = vec![ModEntry::new("easy_villagers", Box::new(EasyVillagers::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let _ = host;
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(BlockKind::ALL.len(), 8);
        });
    }

    #[test]
    fn chamber_nbt_roundtrip_all_kinds() {
        for kind in BlockKind::ALL {
            let mut st = ChamberState::default_for(kind);
            assert!(insert_villager_into(&mut st, VillagerInfo::adult("minecraft:librarian")));
            let mut nbt = Compound::new();
            assert!(game::save_chamber_nbt_if_changed(&mut nbt, &st));
            let loaded = game::load_chamber_nbt(kind, &nbt);
            assert_eq!(st.kind(), loaded.kind());
            assert_eq!(st.to_nbt(), loaded.to_nbt());
        }
    }

    #[test]
    fn catalyst_and_villager_interaction_flow() {
        let mut breeder = ChamberState::default_for(BlockKind::Breeder);
        assert!(insert_villager_into(&mut breeder, VillagerInfo::adult("minecraft:farmer")));
        assert!(insert_villager_into(&mut breeder, VillagerInfo::adult("minecraft:cleric")));
        assert!(!insert_villager_into(&mut breeder, VillagerInfo::adult("minecraft:mason")));
        for _ in 0..6 {
            assert!(try_insert_catalyst(&mut breeder, "minecraft:bread").is_some());
        }
        let cfg = Config::default();
        let mut rng = Rng::new(42);
        let mut produced = false;
        for t in 1..=cfg.breeding_time {
            let (ev, _) = State::tick_chamber(&mut breeder, t, &cfg, &mut rng);
            if ev == ChamberEvent::ProducedBaby {
                produced = true;
            }
        }
        assert!(produced);
        assert!(breeder.describe(&cfg).contains("babies=1"));
    }

    #[test]
    fn command_info_and_config_run_on_fake_host() {
        let entries = vec![ModEntry::new("easy_villagers", Box::new(EasyVillagers::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let s = State::default();
            let src = CommandSource::Console { permission: PermissionLevel::Owners };
            let dim = DimensionKey::OVERWORLD;
            let info_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "info".into()],
                vec![],
                dim,
                [0.0, 64.0, 0.0],
            );
            let out = run_command(&s, &mut host, &src, &info_cmd).flatten().unwrap();
            assert!(out.contains("blocks=8/8"));
            assert!(out.contains("easy_villagers:villager"));

            let cfg_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "config".into()],
                vec![],
                dim,
                [0.0, 64.0, 0.0],
            );
            let cfg_out = run_command(&s, &mut host, &src, &cfg_cmd).flatten().unwrap();
            assert!(cfg_out.contains("breed=1200t"));
            assert!(cfg_out.contains("golem=4800t"));
        });
    }

    #[test]
    fn command_status_cycle_next_trade_and_advance() {
        let entries = vec![ModEntry::new("easy_villagers", Box::new(EasyVillagers::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let s = State::default();
            let src = CommandSource::Console { permission: PermissionLevel::Owners };
            let dim = DimensionKey::OVERWORLD;

            // Missing chamber returns descriptive message.
            let pos_arg = |x: i32, y: i32, z: i32| {
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(x)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(y)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(z)),
                ]
            };
            let missing = CommandInvocation::new(
                vec!["easyvillagers".into(), "status".into()],
                pos_arg(1, 100, 2),
                dim,
                [0.0, 100.0, 0.0],
            );
            assert!(
                run_command_in_dim(&s, &mut host, &src, &missing, Some("minecraft:overworld"))
                    .flatten()
                    .unwrap()
                    .contains("No loaded")
            );

            // Seed an Auto Trader with a villager + workstation.
            let mut auto = ChamberState::default_for(BlockKind::AutoTrader);
            assert!(try_insert_catalyst(&mut auto, "minecraft:lectern").is_some());
            assert!(insert_villager_into(&mut auto, VillagerInfo::adult("none")));
            s.put("minecraft:overworld", [1, 100, 2], auto);

            let status_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "status".into()],
                pos_arg(1, 100, 2),
                dim,
                [0.0, 100.0, 0.0],
            );
            let out = run_command_in_dim(&s, &mut host, &src, &status_cmd, Some("minecraft:overworld"))
                .flatten()
                .unwrap();
            assert!(out.contains("Auto Trader"));
            assert!(out.contains("Librarian"));

            let cycle_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "cycle".into()],
                pos_arg(1, 100, 2),
                dim,
                [0.0, 100.0, 0.0],
            );
            assert_eq!(
                run_command_in_dim(&s, &mut host, &src, &cycle_cmd, Some("minecraft:overworld"))
                    .flatten()
                    .unwrap(),
                "Cycled trades."
            );

            let next_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "next_trade".into()],
                pos_arg(1, 100, 2),
                dim,
                [0.0, 100.0, 0.0],
            );
            assert!(
                run_command_in_dim(&s, &mut host, &src, &next_cmd, Some("minecraft:overworld"))
                    .flatten()
                    .unwrap()
                    .contains("index 1")
            );

            // Seed a Breeder and advance 1200 ticks via command.
            let mut breeder = ChamberState::default_for(BlockKind::Breeder);
            assert!(insert_villager_into(&mut breeder, VillagerInfo::adult("farmer")));
            assert!(insert_villager_into(&mut breeder, VillagerInfo::adult("cleric")));
            for _ in 0..6 {
                assert!(try_insert_catalyst(&mut breeder, "minecraft:bread").is_some());
            }
            s.put("minecraft:overworld", [3, 100, 4], breeder);
            let mut adv_args = pos_arg(3, 100, 4);
            adv_args.push(CommandArgument::new("ticks".into(), CommandArgumentValue::Integer(1200)));
            let adv_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "advance".into()],
                adv_args,
                dim,
                [0.0, 100.0, 0.0],
            );
            let adv_out = run_command_in_dim(&s, &mut host, &src, &adv_cmd, Some("minecraft:overworld"))
                .flatten()
                .unwrap();
            assert!(adv_out.contains("babies=1"), "unexpected advance output: {adv_out}");

            // Console cannot run give_villager.
            let gv_cmd = CommandInvocation::new(
                vec!["easyvillagers".into(), "give_villager".into()],
                vec![CommandArgument::new("profession".into(), CommandArgumentValue::String("librarian".into()))],
                dim,
                [0.0, 100.0, 0.0],
            );
            assert!(
                run_command_in_dim(&s, &mut host, &src, &gv_cmd, Some("minecraft:overworld"))
                    .flatten()
                    .unwrap()
                    .contains("player")
            );
        });
    }

    #[test]
    fn command_literals_do_not_shadow_each_other() {
        let mut seen = std::collections::HashSet::new();
        for usage in COMMANDS {
            let lits: Vec<&str> = usage.split_whitespace().take_while(|t| !t.starts_with('<')).collect();
            assert!(seen.insert(lits.clone()), "duplicate literal prefix: {lits:?}");
        }
    }

    #[test]
    fn insert_extract_and_catalysts_cover_all_chambers() {
        // Trader workstation + villager insert/extract.
        let mut trader = ChamberState::default_for(BlockKind::Trader);
        assert!(try_insert_catalyst(&mut trader, "minecraft:lectern").is_some());
        assert!(try_insert_catalyst(&mut trader, "minecraft:dirt").is_none());
        assert!(insert_villager_into(&mut trader, VillagerInfo::adult("none")));
        assert!(!insert_villager_into(&mut trader, VillagerInfo::adult("farmer")));
        let v = extract_villager_from(&mut trader).unwrap();
        assert_eq!(v.profession, "minecraft:librarian");

        // Converter catalysts.
        let mut conv = ChamberState::default_for(BlockKind::Converter);
        assert!(insert_villager_into(&mut conv, VillagerInfo::adult("librarian")));
        assert!(try_insert_catalyst(&mut conv, "minecraft:golden_apple").is_some());
        assert!(try_insert_catalyst(&mut conv, "minecraft:golden_apple").is_none());
        assert!(try_insert_catalyst(&mut conv, "minecraft:splash_potion").is_some());
        assert!(try_insert_catalyst(&mut conv, "minecraft:splash_potion").is_none());
        assert!(extract_villager_from(&mut conv).is_some());

        // Farmer crop insertion.
        let mut farmer = ChamberState::default_for(BlockKind::Farmer);
        assert!(insert_villager_into(&mut farmer, VillagerInfo::adult("farmer")));
        assert!(try_insert_catalyst(&mut farmer, "minecraft:carrot").is_some());
        assert!(try_insert_catalyst(&mut farmer, "minecraft:stone").is_none());

        // Iron farm, Incubator, InventoryViewer single-slot/queue rules.
        let mut iron = ChamberState::default_for(BlockKind::IronFarm);
        assert!(insert_villager_into(&mut iron, VillagerInfo::adult("none")));
        assert!(!insert_villager_into(&mut iron, VillagerInfo::adult("none")));
        assert!(extract_villager_from(&mut iron).is_some());

        let mut inc = ChamberState::default_for(BlockKind::Incubator);
        assert!(insert_villager_into(&mut inc, VillagerInfo::baby()));
        assert!(insert_villager_into(&mut inc, VillagerInfo::adult("mason")));
        assert!(extract_villager_from(&mut inc).is_some()); // output preferred
        assert!(extract_villager_from(&mut inc).is_some()); // then active

        let mut iv = ChamberState::default_for(BlockKind::InventoryViewer);
        assert!(insert_villager_into(&mut iv, VillagerInfo::adult("farmer")));
        assert!(!insert_villager_into(&mut iv, VillagerInfo::adult("farmer")));
        assert!(extract_villager_from(&mut iv).is_some());
    }

    #[test]
    fn id_arg_accepts_both_id_and_string() {
        let dim = DimensionKey::OVERWORLD;
        let id = Identifier::from_parts("minecraft", "farmer").unwrap();
        let cmd_id = CommandInvocation::new(
            vec!["easyvillagers".into(), "give_villager".into()],
            vec![CommandArgument::new("profession".into(), CommandArgumentValue::Id(id))],
            dim,
            [0.0, 100.0, 0.0],
        );
        let cmd_str = CommandInvocation::new(
            vec!["easyvillagers".into(), "give_villager".into()],
            vec![CommandArgument::new("profession".into(), CommandArgumentValue::String("librarian".into()))],
            dim,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(id_arg(&cmd_id, "profession").as_deref(), Some("minecraft:farmer"));
        assert_eq!(id_arg(&cmd_str, "profession").as_deref(), Some("librarian"));
    }

    #[test]
    fn nbt_diff_detects_in_memory_chamber_updates() {
        let mut chamber = ChamberState::default_for(BlockKind::InventoryViewer);
        let mut host_nbt = Compound::new();
        assert!(game::save_chamber_nbt_if_changed(&mut host_nbt, &chamber));
        assert!(!game::save_chamber_nbt_if_changed(&mut host_nbt, &chamber));
        assert!(insert_villager_into(&mut chamber, VillagerInfo::adult("cleric")));
        assert!(game::save_chamber_nbt_if_changed(&mut host_nbt, &chamber));
        assert!(!game::save_chamber_nbt_if_changed(&mut host_nbt, &chamber));
    }
}
