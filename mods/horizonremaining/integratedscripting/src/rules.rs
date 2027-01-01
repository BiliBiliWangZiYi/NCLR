//! Pure domain rules for IntegratedScripting (zero Horizon types; unit-tested in tests/logic).
//!
//! Constants and validation rules match IntegratedScripting 1.0.27 (`GeneralConfig`,
//! `ContainerTerminalScripting`, `LanguageHandlerJavaScript`, `ScriptingData`,
//! `ItemScriptingDisk`, `BlockMendesiteConfig`, `BlockScriptingDriveConfig`).

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "integratedscripting";

/// Block / item IDs owned by this port.
pub const BLOCK_MENDESITE: &str = "integratedscripting:mendesite";
pub const BLOCK_SCRIPTING_DRIVE: &str = "integratedscripting:scripting_drive";
pub const BLOCK_TERMINAL_SCRIPTING: &str = "integratedscripting:part_terminal_scripting";
pub const ITEM_SCRIPTING_DISK: &str = "integratedscripting:scripting_disk";

/// Block entity type ID for the Scripting Drive.
pub const BE_SCRIPTING_DRIVE: &str = "integratedscripting:scripting_drive";

/// Data component storing the disk ID integer on a Scripting Disk item stack.
pub const COMPONENT_DISK_ID: &str = "integratedscripting:disk_id";

/// Global counter key in upstream `ItemScriptingDisk.generateScriptingId()`.
pub const COUNTER_KEY_DISK_IDS: &str = "integratedscripting:scripting-ids";

/// World subdirectory matching `ScriptingData.LEVEL_RESOURCE`.
pub const WORLD_DIR_NAME: &str = "integratedscripting";
pub const DISKS_SUBDIR: &str = "disks";
pub const TYPINGS_FILENAME: &str = "integratedscripting.d.ts";

/// Energy / tick defaults matching `GeneralConfig`.
pub const SCRIPTING_DRIVE_BASE_CONSUMPTION: i32 = 2;
pub const TERMINAL_SCRIPTING_BASE_CONSUMPTION: i32 = 1;
pub const TERMINAL_CLIENT_SYNC_TICK_INTERVAL: u32 = 20;

/// Sandbox execution budget matching `GeneralConfig.graalStatementLimit`.
pub const DEFAULT_STATEMENT_LIMIT: usize = 16_384;

/// Stdout/stderr line cap matching `GeneralConfig.maxLogLines`.
pub const MAX_LOG_LINES: usize = 2_096;

/// Supported JavaScript file extensions matching `LanguageHandlerJavaScript.getExtensions()`.
pub const JS_EXTENSIONS: [&str; 3] = ["js", "cjs", "mjs"];

/// Highlighted JavaScript keywords matching `LanguageHandlerJavaScript`.
pub const JS_KEYWORDS: [&str; 6] = ["const", "delete", "let", "var", "function", "return"];

/// Highlighted JavaScript constants matching `LanguageHandlerJavaScript`.
pub const JS_CONSTANTS: [&str; 4] = ["true", "false", "null", "undefined"];

/// Highlighted JavaScript symbols matching `LanguageHandlerJavaScript`.
pub const JS_SYMBOLS: [&str; 9] = ["{", "}", "(", ")", "[", "]", ".", ";", "="];

/// Sentinel ID for an unassigned Scripting Disk or empty Scripting Drive.
pub const NO_DISK: i32 = -1;

/// NBT key storing the exposed disk ID on `BlockEntityScriptingDrive`.
pub const NBT_EXPOSED_DISK_ID: &str = "exposedDiskId";

/// Maps a player/placer yaw (degrees) to Minecraft's `HORIZONTAL_FACING` direction,
/// matching `BlockScriptingDrive.getStateForPlacement` (`context.getHorizontalDirection()`).
pub fn horizontal_facing_from_yaw(yaw: f32) -> &'static str {
    let norm = yaw.rem_euclid(360.0);
    if !(45.0..315.0).contains(&norm) {
        "south"
    } else if norm < 135.0 {
        "west"
    } else if norm < 225.0 {
        "north"
    } else {
        "east"
    }
}

/// Splits `/iscript eval` argument text into individual literal arguments while respecting
/// `"..."`/`'...'` quotes and nested `[...]`/`{...}` delimiters.
pub fn split_eval_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut depth: usize = 0;
    let mut escaped = false;

    for ch in input.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '[' | '{' | '(' => {
                depth += 1;
                cur.push(ch);
            }
            ']' | '}' | ')' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Returns whether a string is a valid namespaced or bare resource ID.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Validates a bound script member name matching `ContainerTerminalScripting.VALID_MEMBER_NAME` (`[0-9a-zA-Z_]+`).
pub fn is_valid_member_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Validates a relative script path (no traversal, non-empty, allowed JS extension).
pub fn is_valid_script_path(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.starts_with('\\') || path.contains('\\') {
        return false;
    }
    if path.contains('\0') || path.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return false;
    }
    let Some((_, ext)) = path.rsplit_once('.') else {
        return false;
    };
    JS_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

/// Returns whether a path ends with a supported scripting language extension.
pub fn is_supported_language(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| JS_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Generates the next unused default script filename (`script0.js`, `script1.js`, ...),
/// matching `ContainerTerminalScripting.createNewServerScript`.
pub fn next_new_script_path<'a>(existing: impl IntoIterator<Item = &'a str>) -> String {
    let used: BTreeSet<&str> = existing.into_iter().collect();
    let mut i = 0u64;
    loop {
        let candidate = format!("script{i}.js");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        i += 1;
    }
}

/// Sandbox configuration mirroring `GeneralConfig.graalAllow*` defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxConfig {
    pub allow_create_process: bool,
    pub allow_create_thread: bool,
    pub allow_io: bool,
    pub allow_host_class_loading: bool,
    pub allow_experimental_options: bool,
    pub allow_environment: bool,
    pub allow_native: bool,
    pub allow_host_public_access: bool,
    pub allow_host_array_access: bool,
    pub allow_host_list_access: bool,
    pub allow_host_map_access: bool,
    pub statement_limit: usize,
    pub max_log_lines: usize,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            allow_create_process: false,
            allow_create_thread: false,
            allow_io: false,
            allow_host_class_loading: false,
            allow_experimental_options: false,
            allow_environment: false,
            allow_native: false,
            allow_host_public_access: false,
            allow_host_array_access: true,
            allow_host_list_access: true,
            allow_host_map_access: true,
            statement_limit: DEFAULT_STATEMENT_LIMIT,
            max_log_lines: MAX_LOG_LINES,
        }
    }
}

/// Token classification matching `LanguageHandlerJavaScript.markupLine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Constant,
    Symbol,
    Comment,
    StringLit,
    Number,
}

/// Splits a single line of JavaScript source into syntax-highlighted spans.
pub fn markup_line(line: &str) -> Vec<(TokenKind, String)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Line comment `// ...`
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            out.push((TokenKind::Comment, line[i..].to_string()));
            break;
        }
        // String literal `'...'` or `"..."`
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let quote = bytes[i];
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push((TokenKind::StringLit, line[start..i].to_string()));
            continue;
        }
        // Whitespace
        if bytes[i].is_ascii_whitespace() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((TokenKind::Plain, line[start..i].to_string()));
            continue;
        }
        // Identifier / keyword / constant
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' || bytes[i] == b'$' {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$')
            {
                i += 1;
            }
            let word = &line[start..i];
            let kind = if JS_KEYWORDS.contains(&word) {
                TokenKind::Keyword
            } else if JS_CONSTANTS.contains(&word) {
                TokenKind::Constant
            } else {
                TokenKind::Plain
            };
            out.push((kind, word.to_string()));
            continue;
        }
        // Number literal
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            out.push((TokenKind::Number, line[start..i].to_string()));
            continue;
        }
        // Single-char symbol
        let ch = line[i..].chars().next().unwrap();
        let next = i + ch.len_utf8();
        let s = &line[i..next];
        let kind = if JS_SYMBOLS.contains(&s) {
            TokenKind::Symbol
        } else {
            TokenKind::Plain
        };
        out.push((kind, s.to_string()));
        i = next;
    }

    out
}

/// Bounded log buffer for `.stdout` / `.stderr` script outputs (capped at `max_lines`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLogBuffer {
    max_lines: usize,
    lines: Vec<String>,
}

impl ScriptLogBuffer {
    pub fn new(max_lines: usize) -> Self {
        Self {
            max_lines: max_lines.max(1),
            lines: Vec::new(),
        }
    }

    pub fn push(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
        if self.lines.len() > self.max_lines {
            let excess = self.lines.len() - self.max_lines;
            self.lines.drain(0..excess);
        }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn to_text(&self) -> String {
        self.lines.join("\n")
    }
}

impl Default for ScriptLogBuffer {
    fn default() -> Self {
        Self::new(MAX_LOG_LINES)
    }
}

/// A reference binding a Variable Card to a specific member inside a script on a disk.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptBinding {
    pub disk_id: i32,
    pub path: String,
    pub member: String,
}

impl ScriptBinding {
    pub fn new(disk_id: i32, path: impl Into<String>, member: impl Into<String>) -> Result<Self, String> {
        let path = path.into();
        let member = member.into();
        if disk_id < 0 {
            return Err(format!("Invalid disk id: {disk_id}"));
        }
        if !is_valid_script_path(&path) {
            return Err(format!("Invalid script path: \"{path}\""));
        }
        if !is_valid_member_name(&member) {
            return Err(format!("Invalid member name: \"{member}\""));
        }
        Ok(Self { disk_id, path, member })
    }

    /// Formats tooltip lines matching `script.integratedscripting.tooltip.*`.
    pub fn tooltip_lines(&self) -> [String; 3] {
        [
            format!("Disk ID: {}", self.disk_id),
            format!("Script Path: {}", self.path),
            format!("Member: {}", self.member),
        ]
    }
}

/// In-memory repository for scripts stored on Scripting Disks (`ScriptingData` port).
#[derive(Debug, Clone)]
pub struct ScriptingData {
    next_disk_id: i32,
    disks: BTreeMap<i32, BTreeMap<String, String>>,
    stdout_logs: BTreeMap<(i32, String), ScriptLogBuffer>,
    stderr_logs: BTreeMap<(i32, String), ScriptLogBuffer>,
    dirty: BTreeSet<(i32, String)>,
    dirty_logs: BTreeSet<(i32, String)>,
    deleted: BTreeSet<(i32, String)>,
    revision: u64,
    max_log_lines: usize,
}

impl Default for ScriptingData {
    fn default() -> Self {
        Self::new(MAX_LOG_LINES)
    }
}

impl ScriptingData {
    pub fn new(max_log_lines: usize) -> Self {
        Self {
            next_disk_id: 0,
            disks: BTreeMap::new(),
            stdout_logs: BTreeMap::new(),
            stderr_logs: BTreeMap::new(),
            dirty: BTreeSet::new(),
            dirty_logs: BTreeSet::new(),
            deleted: BTreeSet::new(),
            revision: 0,
            max_log_lines: max_log_lines.max(1),
        }
    }

    /// Generates the next unique disk ID monotonically (0, 1, 2, ...).
    pub fn generate_disk_id(&mut self) -> i32 {
        let id = self.next_disk_id;
        self.next_disk_id = self.next_disk_id.saturating_add(1);
        self.disks.entry(id).or_default();
        self.revision += 1;
        id
    }

    pub fn next_disk_id(&self) -> i32 {
        self.next_disk_id
    }

    pub fn set_next_disk_id(&mut self, next: i32) {
        if next > self.next_disk_id {
            self.next_disk_id = next;
        }
    }

    pub fn ensure_disk(&mut self, disk_id: i32) {
        if disk_id >= 0 {
            self.disks.entry(disk_id).or_default();
            if disk_id >= self.next_disk_id {
                self.next_disk_id = disk_id.saturating_add(1);
            }
        }
    }

    pub fn disk_ids(&self) -> Vec<i32> {
        self.disks.keys().copied().collect()
    }

    pub fn disk_bytes(&self, disk_id: i32) -> usize {
        self.disks
            .get(&disk_id)
            .map(|m| m.values().map(|s| s.len()).sum())
            .unwrap_or(0)
    }

    pub fn script_count(&self, disk_id: i32) -> usize {
        self.disks.get(&disk_id).map(|m| m.len()).unwrap_or(0)
    }

    pub fn list_scripts(&self, disk_id: i32) -> Vec<String> {
        self.disks
            .get(&disk_id)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn get_script(&self, disk_id: i32, path: &str) -> Option<&str> {
        self.disks.get(&disk_id)?.get(path).map(|s| s.as_str())
    }

    pub fn set_script(&mut self, disk_id: i32, path: impl Into<String>, source: impl Into<String>) -> Result<(), String> {
        if disk_id < 0 {
            return Err(format!("Invalid disk id: {disk_id}"));
        }
        let path = path.into();
        if !is_valid_script_path(&path) {
            return Err(format!("Invalid script path: \"{path}\" (expected relative .js/.cjs/.mjs)"));
        }
        self.ensure_disk(disk_id);
        let source = source.into();
        self.disks
            .entry(disk_id)
            .or_default()
            .insert(path.clone(), source);
        let key = (disk_id, path);
        self.deleted.remove(&key);
        self.dirty.insert(key);
        self.revision += 1;
        Ok(())
    }

    pub fn create_new_script(&mut self, disk_id: i32, path: Option<&str>) -> Result<String, String> {
        if disk_id < 0 {
            return Err(format!("Invalid disk id: {disk_id}"));
        }
        self.ensure_disk(disk_id);
        let chosen = match path {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => {
                let existing: Vec<String> = self.list_scripts(disk_id);
                next_new_script_path(existing.iter().map(|s| s.as_str()))
            }
        };
        if !is_valid_script_path(&chosen) {
            return Err(format!("Invalid script path: \"{chosen}\" (expected relative .js/.cjs/.mjs)"));
        }
        if self.get_script(disk_id, &chosen).is_some() {
            return Err(format!("Script \"{chosen}\" already exists on disk {disk_id}"));
        }
        self.set_script(disk_id, chosen.clone(), "")?;
        Ok(chosen)
    }

    pub fn delete_script(&mut self, disk_id: i32, path: &str) -> bool {
        let removed = self
            .disks
            .get_mut(&disk_id)
            .and_then(|m| m.remove(path))
            .is_some();
        if removed {
            let key = (disk_id, path.to_string());
            self.dirty.remove(&key);
            self.dirty_logs.remove(&key);
            self.deleted.insert(key.clone());
            self.stdout_logs.remove(&key);
            self.stderr_logs.remove(&key);
            self.revision += 1;
        }
        removed
    }

    pub fn append_stdout(&mut self, disk_id: i32, path: &str, lines: impl IntoIterator<Item = String>) {
        let key = (disk_id, path.to_string());
        let mut appended = false;
        let buf = self
            .stdout_logs
            .entry(key.clone())
            .or_insert_with(|| ScriptLogBuffer::new(self.max_log_lines));
        for line in lines {
            buf.push(line);
            appended = true;
        }
        if appended {
            self.dirty_logs.insert(key);
        }
    }

    pub fn append_stderr(&mut self, disk_id: i32, path: &str, lines: impl IntoIterator<Item = String>) {
        let key = (disk_id, path.to_string());
        let mut appended = false;
        let buf = self
            .stderr_logs
            .entry(key.clone())
            .or_insert_with(|| ScriptLogBuffer::new(self.max_log_lines));
        for line in lines {
            buf.push(line);
            appended = true;
        }
        if appended {
            self.dirty_logs.insert(key);
        }
    }

    pub fn stdout(&self, disk_id: i32, path: &str) -> &[String] {
        self.stdout_logs
            .get(&(disk_id, path.to_string()))
            .map(|b| b.lines())
            .unwrap_or(&[])
    }

    pub fn stderr(&self, disk_id: i32, path: &str) -> &[String] {
        self.stderr_logs
            .get(&(disk_id, path.to_string()))
            .map(|b| b.lines())
            .unwrap_or(&[])
    }

    pub fn drain_dirty(&mut self) -> Vec<(i32, String)> {
        let out: Vec<_> = self.dirty.iter().cloned().collect();
        self.dirty.clear();
        out
    }

    pub fn drain_dirty_logs(&mut self) -> Vec<(i32, String)> {
        let out: Vec<_> = self.dirty_logs.iter().cloned().collect();
        self.dirty_logs.clear();
        out
    }

    pub fn drain_deleted(&mut self) -> Vec<(i32, String)> {
        let out: Vec<_> = self.deleted.iter().cloned().collect();
        self.deleted.clear();
        out
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// Network tracking active Scripting Drives and the disk IDs they expose.
#[derive(Debug, Default, Clone)]
pub struct ScriptingNetwork {
    /// Maps `(dimension, [x, y, z])` -> exposed `disk_id` (`NO_DISK` if empty).
    drives: BTreeMap<(String, [i32; 3]), i32>,
    /// Count of active drives exposing each disk ID (handles duplicate disk IDs cleanly).
    disk_refs: BTreeMap<i32, usize>,
}

impl ScriptingNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_drive_disk(&mut self, dimension: impl Into<String>, pos: [i32; 3], disk_id: i32) {
        let key = (dimension.into(), pos);
        if let Some(old) = self.drives.insert(key, disk_id) {
            self.dec_ref(old);
        }
        self.inc_ref(disk_id);
    }

    pub fn get_drive_disk(&self, dimension: &str, pos: [i32; 3]) -> i32 {
        self.drives
            .get(&(dimension.to_string(), pos))
            .copied()
            .unwrap_or(NO_DISK)
    }

    pub fn remove_drive(&mut self, dimension: &str, pos: [i32; 3]) -> i32 {
        if let Some(old) = self.drives.remove(&(dimension.to_string(), pos)) {
            self.dec_ref(old);
            old
        } else {
            NO_DISK
        }
    }

    pub fn available_disks(&self) -> Vec<i32> {
        self.disk_refs.keys().copied().collect()
    }

    pub fn has_disk(&self, disk_id: i32) -> bool {
        self.disk_refs.contains_key(&disk_id)
    }

    pub fn drive_count(&self) -> usize {
        self.drives.len()
    }

    fn inc_ref(&mut self, disk_id: i32) {
        if disk_id >= 0 {
            *self.disk_refs.entry(disk_id).or_insert(0) += 1;
        }
    }

    fn dec_ref(&mut self, disk_id: i32) {
        if disk_id >= 0
            && let Some(count) = self.disk_refs.get_mut(&disk_id)
        {
            if *count <= 1 {
                self.disk_refs.remove(&disk_id);
            } else {
                *count -= 1;
            }
        }
    }
}

/// Generates TypeScript typings (`integratedscripting.d.ts`) for the clean-room runtime API.
pub fn generate_typescript_typings() -> String {
    r#"// Auto-generated by IntegratedScripting for Horizon (clean-room port).
// Do not edit manually; regenerated on server start.

declare interface IdItemStack {
  id(): string;
  stacksize(): number;
  maxStackSize(): number;
  stackable(): boolean;
  mod(): string;
  isDamageable(): boolean;
  block(): IdBlock;
}

declare interface IdBlock {
  isPlantable(): boolean;
  stepSound(): string;
}

declare interface IdOps {
  arithmeticAddition(a: number, b: number): number;
  arithmeticSubtraction(a: number, b: number): number;
  arithmeticMultiplication(a: number, b: number): number;
  arithmeticDivision(a: number, b: number): number;
  arithmeticModulus(a: number, b: number): number;
  relationalEquals(a: any, b: any): boolean;
  relationalNotEquals(a: any, b: any): boolean;
  relationalLt(a: number, b: number): boolean;
  relationalLte(a: number, b: number): boolean;
  relationalGt(a: number, b: number): boolean;
  relationalGte(a: number, b: number): boolean;
  logicalAnd(a: boolean, b: boolean): boolean;
  logicalOr(a: boolean, b: boolean): boolean;
  logicalNot(a: boolean): boolean;
  stringConcat(a: string, b: string): string;
  stringLength(a: string): number;
  listLength(a: any[]): number;
  listContains(list: any[], value: any): boolean;
  itemstackStackable(item: IdItemStack): boolean;
  itemstackCount(item: IdItemStack): number;
  itemstackMaxStackSize(item: IdItemStack): number;
  itemstackMod(item: IdItemStack): string;
  itemstackIsDamageable(item: IdItemStack): boolean;
}

declare const idContext: {
  ops: IdOps;
};

declare const console: {
  log(...args: any[]): void;
  error(...args: any[]): void;
};
"#
    .to_string()
}

/// Formats a disk tooltip matching `item.integratedscripting.scripting_disk.id` & `.bytes`.
pub fn format_disk_tooltip(disk_id: i32, bytes: Option<usize>) -> Vec<String> {
    if disk_id < 0 {
        return Vec::new();
    }
    let mut lines = vec![format!("ID: {disk_id}")];
    if let Some(b) = bytes {
        lines.push(format!("Bytes: {b}"));
    }
    lines
}
