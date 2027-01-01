//! Horizon port of IntegratedScripting (`integratedscripting`).
//!
//! Pure domain rules live in `rules.rs` and the clean-room sandboxed JavaScript-subset
//! engine lives in `js.rs` (both have zero Horizon types and are unit-tested in `tests/logic`).
//! Horizon host glue lives here and in `game.rs`.

pub mod js;
pub mod rules;
mod game;

use game::lock;
use mod_api::*;
use rules::{
    BLOCK_SCRIPTING_DRIVE, BLOCK_TERMINAL_SCRIPTING, COMPONENT_DISK_ID,
    DEFAULT_STATEMENT_LIMIT, ITEM_SCRIPTING_DISK, MAX_LOG_LINES, NBT_EXPOSED_DISK_ID, NO_DISK,
    SCRIPTING_DRIVE_BASE_CONSUMPTION, ScriptingData, ScriptingNetwork,
    TERMINAL_SCRIPTING_BASE_CONSUMPTION, format_disk_tooltip,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "testscript",
    "iscript status",
    "iscript typings",
    "iscript list",
    "iscript list <disk_id:integer>",
    "iscript new <disk_id:integer>",
    "iscript new <disk_id:integer> <path:string>",
    "iscript set <disk_id:integer> <path:string> <code:text>",
    "iscript get <disk_id:integer> <path:string>",
    "iscript del <disk_id:integer> <path:string>",
    "iscript eval <disk_id:integer> <path:string> <member:word>",
    "iscript eval <disk_id:integer> <path:string> <member:word> <args:text>",
    "iscript exec <code:text>",
    "iscript log <disk_id:integer> <path:string>",
];

/// Shared mod runtime state across hooks and block entity parts.
pub struct State {
    data: Mutex<ScriptingData>,
    network: Mutex<ScriptingNetwork>,
    drives: Mutex<BTreeMap<(String, [i32; 3]), i32>>,
    loaded: AtomicBool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            data: Mutex::new(ScriptingData::new(MAX_LOG_LINES)),
            network: Mutex::new(ScriptingNetwork::new()),
            drives: Mutex::new(BTreeMap::new()),
            loaded: AtomicBool::new(false),
        }
    }
}

impl State {
    fn ensure_loaded(&self, host: &dyn ServerHost) {
        if !self.loaded.swap(true, Ordering::SeqCst) {
            let mut data = lock(&self.data);
            let mut net = lock(&self.network);
            let loaded_drives = game::load_from_world(host, &mut data, &mut net);
            let mut drives = lock(&self.drives);
            drives.clear();
            for (dim, pos, disk_id) in loaded_drives {
                drives.insert((dim, pos), disk_id);
            }
            drop(drives);
            drop(net);
            drop(data);
            game::write_typings_file(host);
        }
    }

    fn set_drive(&self, dimension: &str, pos: [i32; 3], disk_id: i32) {
        let mut net = lock(&self.network);
        let mut drives = lock(&self.drives);
        if disk_id >= 0 {
            net.set_drive_disk(dimension, pos, disk_id);
            drives.insert((dimension.to_string(), pos), disk_id);
        } else {
            net.remove_drive(dimension, pos);
            drives.remove(&(dimension.to_string(), pos));
        }
    }

    fn get_drive(&self, dimension: &str, pos: [i32; 3]) -> i32 {
        lock(&self.drives)
            .get(&(dimension.to_string(), pos))
            .copied()
            .unwrap_or(NO_DISK)
    }

    fn remove_drive(&self, dimension: &str, pos: [i32; 3]) -> i32 {
        lock(&self.network).remove_drive(dimension, pos);
        lock(&self.drives)
            .remove(&(dimension.to_string(), pos))
            .unwrap_or(NO_DISK)
    }

    fn drives_snapshot(&self) -> Vec<(String, [i32; 3], i32)> {
        lock(&self.drives)
            .iter()
            .map(|((d, p), id)| (d.clone(), *p, *id))
            .collect()
    }

    fn save(&self, host: &dyn ServerHost) {
        let snap = self.drives_snapshot();
        let mut data = lock(&self.data);
        game::save_to_world(host, &mut data, &snap);
    }

    fn handle_drive_click(
        &self,
        host: &mut dyn ServerHost,
        dimension: &str,
        pos: [i32; 3],
        player: u128,
        hand: Hand,
    ) -> bool {
        self.ensure_loaded(host);
        let current = self.get_drive(dimension, pos);
        let held_id = game::held_item_id(host, player, hand);
        let sneaking = host
            .player(player)
            .and_then(|p| p.entity().is_shift_key_down(host))
            .unwrap_or(false);

        // Insert a scripting disk into an empty drive.
        if current == NO_DISK && held_id.as_deref() == Some(ITEM_SCRIPTING_DISK) {
            let disk_id = {
                let entity = match host.player(player) {
                    Some(p) => p.entity(),
                    None => return false,
                };
                let living = match host.living(entity) {
                    Some(l) => l,
                    None => return false,
                };
                let stack = match living.hand_item(host, hand) {
                    Some(s) => s,
                    None => return false,
                };
                let existing = game::get_disk_id(&stack);
                let mut data = lock(&self.data);
                if existing >= 0 {
                    data.ensure_disk(existing);
                    existing
                } else {
                    data.generate_disk_id()
                }
            };
            if !game::consume_one_in_hand(host, player, hand) {
                return false;
            }
            self.set_drive(dimension, pos, disk_id);
            game::sync_drive_be_disk(host, dimension, pos, disk_id);
            let count = lock(&self.data).script_count(disk_id);
            game::tell(
                host,
                player,
                format!("[IntegratedScripting] Inserted Scripting Disk #{disk_id} ({count} script(s))."),
            );
            return true;
        }

        // Extract an inserted disk with empty hand or sneak-right-click.
        if current >= 0 && (held_id.is_none() || sneaking) {
            if let Some(mut disk) = game::make_stack(host, ITEM_SCRIPTING_DISK, 1) {
                game::set_disk_id(&mut disk, current);
                let gave = game::give_stack(host, player, disk.clone());
                let dropped = if gave {
                    false
                } else {
                    game::pop_stack(host, dimension, pos, disk)
                };
                if !gave && !dropped {
                    game::tell(
                        host,
                        player,
                        format!(
                            "[IntegratedScripting] Inventory full; could not extract Scripting Disk #{current}."
                        ),
                    );
                    return true;
                }
            }
            self.remove_drive(dimension, pos);
            game::sync_drive_be_disk(host, dimension, pos, NO_DISK);
            game::tell(
                host,
                player,
                format!("[IntegratedScripting] Extracted Scripting Disk #{current}."),
            );
            return true;
        }

        // Inspect drive contents.
        if current >= 0 {
            let data = lock(&self.data);
            let count = data.script_count(current);
            let bytes = data.disk_bytes(current);
            game::tell(
                host,
                player,
                format!(
                    "[IntegratedScripting] Scripting Drive: Disk #{current} ({count} script(s), {bytes} bytes). Sneak or use empty hand to extract."
                ),
            );
        } else {
            game::tell(
                host,
                player,
                "[IntegratedScripting] Scripting Drive is empty. Right-click with a Scripting Disk to insert.",
            );
        }
        true
    }

    fn handle_terminal_click(&self, host: &mut dyn ServerHost, player: u128) {
        self.ensure_loaded(host);
        let disks = lock(&self.network).available_disks();
        let summary = if disks.is_empty() {
            "none (insert a Scripting Disk into a Scripting Drive)".to_string()
        } else {
            let data = lock(&self.data);
            disks
                .iter()
                .map(|id| format!("#{id} ({} scripts)", data.script_count(*id)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        game::tell(
            host,
            player,
            format!(
                "[IntegratedScripting] Scripting Terminal — Network Disks: {summary}. Use /iscript list, /iscript new, /iscript set, /iscript eval, or /testscript."
            ),
        );
    }
}

/// Block entity part for `integratedscripting:scripting_drive`.
struct DriveBePart;

#[mod_api::horizon_part]
impl BlockPart for DriveBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for DriveBePart {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut nbt = event.entity.nbt.clone();
        nbt.entry(NBT_EXPOSED_DISK_ID.into())
            .or_insert(Tag::Int(NO_DISK));
        Some(nbt)
    }
}

/// Separate placement part for `integratedscripting:scripting_drive` (horizontal facing).
/// Kept distinct from `DriveBePart` because `BlockEntityPart: BlockPart`.
struct DrivePlacementPart;

#[mod_api::horizon_part]
impl BlockPart for DrivePlacementPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = rules::horizontal_facing_from_yaw(event.context.yaw);
        level
            .state_with_property(event.state, "facing", facing)
            .map(Some)
    }
}

/// Placement part for `integratedscripting:part_terminal_scripting` (6-way facing).
struct TerminalPlacementPart;

#[mod_api::horizon_part]
impl BlockPart for TerminalPlacementPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = match event.context.face {
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
            Direction::Up => "up",
            Direction::Down => "down",
        };
        level
            .state_with_property(event.state, "facing", facing)
            .map(Some)
    }
}

/// Executes a parsed Horizon `CommandInvocation` against `state`.
pub fn run_invocation(state: &State, cmd: &CommandInvocation) -> Option<String> {
    let mut tokens: Vec<String> = cmd.literals.clone();
    for arg in &cmd.arguments {
        match &arg.value {
            CommandArgumentValue::Integer(i) => tokens.push(i.to_string()),
            CommandArgumentValue::Long(l) => tokens.push(l.to_string()),
            CommandArgumentValue::Number(n) => tokens.push(n.to_string()),
            CommandArgumentValue::Boolean(b) => tokens.push(b.to_string()),
            CommandArgumentValue::String(s) => tokens.push(s.clone()),
            CommandArgumentValue::Id(id) => tokens.push(id.to_string()),
            _ => {}
        }
    }
    run_command(state, &tokens.join(" "))
}

/// Executes `/testscript` or `/iscript ...` and returns `Some(feedback)` if handled.
pub fn run_command(state: &State, line: &str) -> Option<String> {
    let trimmed = line.trim().strip_prefix('/').unwrap_or(line.trim());
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    match parts.as_slice() {
        ["testscript"] => match js::run_test_script(DEFAULT_STATEMENT_LIMIT) {
            Ok(outcome) => {
                let mut msg = format!(
                    "[IntegratedScripting] testscript => {} ({} steps)",
                    outcome.value.to_js_string(),
                    outcome.steps_used
                );
                if !outcome.stdout.is_empty() {
                    msg.push_str(&format!(" | stdout: {}", outcome.stdout.join(" ; ")));
                }
                Some(msg)
            }
            Err(err) => Some(format!("[IntegratedScripting] testscript error: {}", err.message)),
        },
        ["iscript"] | ["iscript", "status"] => {
            let data = lock(&state.data);
            let net = lock(&state.network);
            let all_disks = data.disk_ids();
            let active = net.available_disks();
            let total_scripts: usize = all_disks.iter().map(|id| data.script_count(*id)).sum();
            Some(format!(
                "[IntegratedScripting] status: disks={}/{} active, drives={}, scripts={}, statement_limit={}, max_log_lines={}, energy=(drive:{}, terminal:{})",
                active.len(),
                all_disks.len(),
                net.drive_count(),
                total_scripts,
                DEFAULT_STATEMENT_LIMIT,
                MAX_LOG_LINES,
                SCRIPTING_DRIVE_BASE_CONSUMPTION,
                TERMINAL_SCRIPTING_BASE_CONSUMPTION,
            ))
        }
        ["iscript", "typings"] => {
            let dts = rules::generate_typescript_typings();
            Some(format!(
                "[IntegratedScripting] {} ({} bytes, {} lines) — exposes idContext.ops, console.log/error, IdItemStack, IdBlock.",
                rules::TYPINGS_FILENAME,
                dts.len(),
                dts.lines().count()
            ))
        }
        ["iscript", "list"] => {
            let data = lock(&state.data);
            let ids = data.disk_ids();
            if ids.is_empty() {
                Some("[IntegratedScripting] No scripting disks created yet.".to_string())
            } else {
                let active = lock(&state.network).available_disks();
                let desc = ids
                    .iter()
                    .map(|id| {
                        let mark = if active.contains(id) { "*" } else { "" };
                        format!("#{id}{mark}({} scripts, {}B)", data.script_count(*id), data.disk_bytes(*id))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!("[IntegratedScripting] Disks (*=in drive): {desc}"))
            }
        }
        ["iscript", "list", disk_s] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            let files = lock(&state.data).list_scripts(disk_id);
            if files.is_empty() {
                Some(format!("[IntegratedScripting] Disk #{disk_id} has no scripts."))
            } else {
                Some(format!("[IntegratedScripting] Disk #{disk_id} scripts: {}", files.join(", ")))
            }
        }
        ["iscript", "new", disk_s] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            match lock(&state.data).create_new_script(disk_id, None) {
                Ok(path) => Some(format!("[IntegratedScripting] Created \"{path}\" on disk #{disk_id}.")),
                Err(e) => Some(format!("[IntegratedScripting] Error: {e}")),
            }
        }
        ["iscript", "new", disk_s, path] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            match lock(&state.data).create_new_script(disk_id, Some(path)) {
                Ok(p) => Some(format!("[IntegratedScripting] Created \"{p}\" on disk #{disk_id}.")),
                Err(e) => Some(format!("[IntegratedScripting] Error: {e}")),
            }
        }
        ["iscript", "set", disk_s, path, ..] if parts.len() >= 5 => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            // Preserve spaces in the script body after `<path>`.
            let code = extract_tail_after_tokens(trimmed, 4);
            match lock(&state.data).set_script(disk_id, *path, code) {
                Ok(()) => Some(format!("[IntegratedScripting] Saved \"{path}\" on disk #{disk_id} ({} bytes).", code.len())),
                Err(e) => Some(format!("[IntegratedScripting] Error: {e}")),
            }
        }
        ["iscript", "get", disk_s, path] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            match lock(&state.data).get_script(disk_id, path) {
                Some(src) => Some(format!("[IntegratedScripting] disk#{disk_id}:{path} => {src}")),
                None => Some(format!("[IntegratedScripting] Script \"{path}\" not found on disk #{disk_id}.")),
            }
        }
        ["iscript", "del", disk_s, path] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            if lock(&state.data).delete_script(disk_id, path) {
                Some(format!("[IntegratedScripting] Deleted \"{path}\" from disk #{disk_id}."))
            } else {
                Some(format!("[IntegratedScripting] Script \"{path}\" not found on disk #{disk_id}."))
            }
        }
        ["iscript", "eval", disk_s, path, member, ..] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            if !rules::is_valid_member_name(member) {
                return Some(format!("[IntegratedScripting] Invalid member name: \"{member}\""));
            }
            let src = {
                let data = lock(&state.data);
                data.get_script(disk_id, path).map(|s| s.to_string())
            };
            let Some(src) = src else {
                return Some(format!("[IntegratedScripting] Script \"{path}\" not found on disk #{disk_id}."));
            };
            let raw_args = if parts.len() > 5 {
                extract_tail_after_tokens(trimmed, 5)
            } else {
                ""
            };
            let args: Vec<js::JsValue> = rules::split_eval_args(raw_args)
                .into_iter()
                .map(|s| js::JsValue::parse_literal(&s))
                .collect();
            match js::eval_member(&src, member, args, DEFAULT_STATEMENT_LIMIT) {
                Ok(outcome) => {
                    let mut data = lock(&state.data);
                    if !outcome.stdout.is_empty() {
                        data.append_stdout(disk_id, path, outcome.stdout.clone());
                    }
                    if !outcome.stderr.is_empty() {
                        data.append_stderr(disk_id, path, outcome.stderr.clone());
                    }
                    Some(format!(
                        "[IntegratedScripting] {path}::{member} => {} (type={}, steps={})",
                        outcome.value.to_js_string(),
                        outcome.value.id_type_name(),
                        outcome.steps_used
                    ))
                }
                Err(err) => {
                    let mut data = lock(&state.data);
                    if !err.stdout.is_empty() {
                        data.append_stdout(disk_id, path, err.stdout);
                    }
                    data.append_stderr(disk_id, path, std::iter::once(err.message.clone()));
                    Some(format!("[IntegratedScripting] Error in {path}::{member}: {}", err.message))
                }
            }
        }
        ["iscript", "exec", ..] if parts.len() >= 3 => {
            let code = extract_tail_after_tokens(trimmed, 2);
            match js::eval_script(code, DEFAULT_STATEMENT_LIMIT) {
                Ok(outcome) => {
                    let out_part = if outcome.stdout.is_empty() {
                        String::new()
                    } else {
                        format!(" | stdout: {}", outcome.stdout.join(" ; "))
                    };
                    Some(format!(
                        "[IntegratedScripting] exec => {} (type={}, steps={}){out_part}",
                        outcome.value.to_js_string(),
                        outcome.value.id_type_name(),
                        outcome.steps_used
                    ))
                }
                Err(err) => Some(format!("[IntegratedScripting] exec error: {}", err.message)),
            }
        }
        ["iscript", "log", disk_s, path] => {
            let Ok(disk_id) = disk_s.parse::<i32>() else {
                return Some(format!("[IntegratedScripting] Invalid disk id: {disk_s}"));
            };
            let data = lock(&state.data);
            let out = data.stdout(disk_id, path);
            let err = data.stderr(disk_id, path);
            Some(format!(
                "[IntegratedScripting] logs for disk#{disk_id}:{path} — stdout({}): [{}] | stderr({}): [{}]",
                out.len(),
                out.join(" ; "),
                err.len(),
                err.join(" ; ")
            ))
        }
        _ => None,
    }
}

/// Extracts the substring immediately following the first `skip_tokens` whitespace-delimited tokens.
fn extract_tail_after_tokens(input: &str, skip_tokens: usize) -> &str {
    let mut in_word = false;
    let mut count = 0;
    for (idx, ch) in input.char_indices() {
        if ch.is_whitespace() {
            if in_word {
                in_word = false;
                count += 1;
                if count == skip_tokens {
                    return input[idx..].trim_start();
                }
            }
        } else {
            in_word = true;
        }
    }
    ""
}

#[derive(Default)]
pub struct Integratedscripting {
    state: Arc<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Integratedscripting {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let drive_be = r
            .block_entity_type("scripting_drive")
            .blocks(&[BLOCK_SCRIPTING_DRIVE])
            .build();
        let _ = r.block_entity_part(&drive_be, DriveBePart);
        let drive_key = r.block_key(BLOCK_SCRIPTING_DRIVE);
        r.block_part(drive_key, DrivePlacementPart);
        let terminal_key = r.block_key(BLOCK_TERMINAL_SCRIPTING);
        r.block_part(terminal_key, TerminalPlacementPart);
    }

    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(COMPONENT_DISK_ID.to_string());
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        self.state.loaded.store(false, Ordering::SeqCst);
        self.state.ensure_loaded(host);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        self.state.save(host);
    }

    fn world_lifecycle(&self, host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent<'_>) {
        if matches!(event.phase, WorldPhase::WorldCloseFinal) {
            self.state.save(host);
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id();
        let Some(block_id) = game::block_id_at(host, dim, click.pos) else {
            return Flow::Continue;
        };
        if block_id == BLOCK_SCRIPTING_DRIVE {
            if self.state.handle_drive_click(host, dim, click.pos, click.player, click.hand) {
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        } else if block_id == BLOCK_TERMINAL_SCRIPTING {
            self.state.handle_terminal_click(host, click.player);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let dim = host.dimension();
        if game::block_id_at(host, dim, event.pos).as_deref() == Some(BLOCK_SCRIPTING_DRIVE) {
            let disk_id = self.state.remove_drive(dim, event.pos);
            if disk_id >= 0
                && let Some(mut disk) = game::make_stack(host, ITEM_SCRIPTING_DISK, 1)
            {
                game::set_disk_id(&mut disk, disk_id);
                let player_uuid = host.players().acting_player().map(|p| p.uuid());
                let gave = player_uuid
                    .is_some_and(|uuid| game::give_stack(host, uuid, disk.clone()));
                if gave {
                    if let Some(uuid) = player_uuid {
                        game::tell(
                            host,
                            uuid,
                            format!(
                                "[IntegratedScripting] Recovered Scripting Disk #{disk_id} from broken drive."
                            ),
                        );
                    }
                } else {
                    let _ = game::pop_stack(host, dim, event.pos, disk);
                }
            }
        }
        Flow::Continue
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if event.stack.item().id(host) == ITEM_SCRIPTING_DISK {
            let disk_id = game::get_disk_id(&event.stack);
            let lines = format_disk_tooltip(disk_id, None);
            for line in lines {
                event.lines.push((Text::literal(line), 0xFFAAAAAA));
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        self.state.ensure_loaded(host);
        match run_invocation(&self.state, event.command) {
            Some(msg) => {
                let _ = host.commands().feedback(Text::literal(msg));
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "integratedscripting",
            Box::new(Integratedscripting::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("integratedscripting"));
        });
    }

    #[test]
    fn command_testscript_returns_10() {
        let state = State::default();
        let out = run_command(&state, "testscript").expect("handled");
        assert!(out.contains("=> 10"), "unexpected output: {out}");
        assert!(out.contains("itemstackStackable") || out.contains("stdout:"), "missing stdout: {out}");
    }

    #[test]
    fn command_script_lifecycle_and_eval() {
        let state = State::default();
        let r = run_command(&state, "iscript new 0 hello.js").unwrap();
        assert!(r.contains("Created \"hello.js\" on disk #0"), "{r}");

        let r = run_command(&state, "iscript set 0 hello.js function add(a, b) { return a + b; }").unwrap();
        assert!(r.contains("Saved \"hello.js\""), "{r}");

        let r = run_command(&state, "iscript get 0 hello.js").unwrap();
        assert!(r.contains("function add(a, b)"), "{r}");

        let r = run_command(&state, "iscript eval 0 hello.js add 19 23").unwrap();
        assert!(r.contains("=> 42"), "{r}");
        assert!(r.contains("type=Integer"), "{r}");

        let r = run_command(&state, "iscript list 0").unwrap();
        assert!(r.contains("hello.js"), "{r}");

        let r = run_command(&state, "iscript status").unwrap();
        assert!(r.contains("scripts=1"), "{r}");

        let r = run_command(&state, "iscript del 0 hello.js").unwrap();
        assert!(r.contains("Deleted \"hello.js\""), "{r}");
    }

    #[test]
    fn command_exec_and_typings() {
        let state = State::default();
        let r = run_command(&state, "iscript exec idContext.ops.arithmeticMultiplication(6, 7)").unwrap();
        assert!(r.contains("=> 42"), "{r}");

        let r = run_command(&state, "iscript typings").unwrap();
        assert!(r.contains("integratedscripting.d.ts"), "{r}");
    }

    #[test]
    fn unknown_command_returns_none() {
        let state = State::default();
        assert!(run_command(&state, "say hello").is_none());
    }

    #[test]
    fn run_invocation_bridges_parsed_horizon_command() {
        let state = State::default();
        let dim = DimensionKey::OVERWORLD;
        let new_cmd = CommandInvocation::new(
            vec!["iscript".into(), "new".into()],
            vec![
                CommandArgument::new("disk_id".into(), CommandArgumentValue::Integer(3)),
                CommandArgument::new("path".into(), CommandArgumentValue::String("calc.js".into())),
            ],
            dim,
            [0.0; 3],
        );
        let out = run_invocation(&state, &new_cmd).expect("handled");
        assert!(out.contains("Created \"calc.js\" on disk #3"), "{out}");

        let set_cmd = CommandInvocation::new(
            vec!["iscript".into(), "set".into()],
            vec![
                CommandArgument::new("disk_id".into(), CommandArgumentValue::Integer(3)),
                CommandArgument::new("path".into(), CommandArgumentValue::String("calc.js".into())),
                CommandArgument::new("code".into(), CommandArgumentValue::String("function sq(n) { return n * n; }".into())),
            ],
            dim,
            [0.0; 3],
        );
        assert!(run_invocation(&state, &set_cmd).unwrap().contains("Saved \"calc.js\""));

        let eval_cmd = CommandInvocation::new(
            vec!["iscript".into(), "eval".into()],
            vec![
                CommandArgument::new("disk_id".into(), CommandArgumentValue::Integer(3)),
                CommandArgument::new("path".into(), CommandArgumentValue::String("calc.js".into())),
                CommandArgument::new("member".into(), CommandArgumentValue::String("sq".into())),
                CommandArgument::new("args".into(), CommandArgumentValue::String("9".into())),
            ],
            dim,
            [0.0; 3],
        );
        assert!(run_invocation(&state, &eval_cmd).unwrap().contains("=> 81"));
    }

    #[test]
    fn command_usage_list_is_nonempty_and_valid() {
        for usage in COMMANDS {
            assert!(!usage.is_empty());
            assert!(!usage.starts_with('/'), "Horizon Command::new expects no leading slash: {usage}");
        }
    }

    #[test]
    fn command_eval_handles_arrays_and_quoted_strings_with_spaces() {
        let state = State::default();
        run_command(&state, "iscript new 1 arr.js").unwrap();
        run_command(
            &state,
            "iscript set 1 arr.js function sum(xs, label) { return label + '=' + xs.reduce((a, b) => a + b, 0); }",
        )
        .unwrap();
        let out = run_command(&state, "iscript eval 1 arr.js sum [1, 2, 3, 4] \"total sum\"").unwrap();
        assert!(out.contains("=> total sum=10"), "{out}");
        assert!(out.contains("type=String"), "{out}");
    }

    #[test]
    fn run_invocation_accepts_id_argument_variant() {
        let state = State::default();
        let dim = DimensionKey::OVERWORLD;
        let cmd = CommandInvocation::new(
            vec!["iscript".into(), "exec".into()],
            vec![CommandArgument::new(
                "code".into(),
                CommandArgumentValue::Id(Identifier::from_parts("minecraft", "stone").unwrap()),
            )],
            dim,
            [0.0; 3],
        );
        // Should route cleanly without panicking or dropping the Id token.
        assert!(run_invocation(&state, &cmd).is_some());
    }

    #[test]
    fn command_errors_and_log_capture_work() {
        let state = State::default();
        run_command(&state, "iscript new 2 dbg.js").unwrap();
        run_command(
            &state,
            "iscript set 2 dbg.js function noisy() { console.log('hi'); console.warn('low'); return 7; }",
        )
        .unwrap();
        let out = run_command(&state, "iscript eval 2 dbg.js noisy").unwrap();
        assert!(out.contains("=> 7"), "{out}");

        let log = run_command(&state, "iscript log 2 dbg.js").unwrap();
        assert!(log.contains("stdout(1): [hi]"), "{log}");
        assert!(log.contains("stderr(1): [low]"), "{log}");

        assert!(run_command(&state, "iscript eval 2 dbg.js bad-member").unwrap().contains("Invalid member"));
        assert!(run_command(&state, "iscript eval 2 missing.js foo").unwrap().contains("not found"));
        assert!(run_command(&state, "iscript list abc").unwrap().contains("Invalid disk id"));
        assert!(run_command(&state, "iscript new 2 ../escape.js").unwrap().contains("Error:"));
    }
}
