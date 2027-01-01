//! BedWars AI bots (`minecraft:mannequin`):
//! - Zero-IPC bounded 3D A* with admissible heuristic, backoff, dynamic Y window & real fall physics
//! - Lightweight virtual economy: NO home-island pickup; passive 25% of own team's base generator rate
//!   (scales with Forge upgrades & time multiplier) + low-priority mid-island XP pickup
//! - Unified 0.7x XP kill transfer (no floor) + 100% diamond transfer
//! - Phase-1 utilities ONLY (NO golden apple / fireball / TNT / pearl / water / ladder / potions):
//!   Bridge Egg, Rescue Platform, upgraded Bow (Owner + LOS + arc + wind-up + visual swap),
//!   Knockback Stick, virtual tool tiers + block hardness, Heal Pool & Haste sync, Netherite gear,
//!   and Defender bed-shell wrapping!
//! - All `hurt()` / `/damage` calls deferred via `state.deferred_host_actions` so `STATE` mutex is NEVER held during callbacks.
use crate::arena::{cmd_ok, is_protected_build_cell, set_block};
use crate::game::{
    break_team_bed, broadcast_arena, end_match, give_or_drop_diamonds, resolve_pending_projectiles,
    resolve_valid_killer, send_bedwars_sidebar, spawn_bridge_egg_at, spawn_rescue_platform_at,
    team_base_xp_per_tick,
};
use crate::keys;
use crate::model::{
    ARENA_LEVEL, ATTACKER_MEMORY_TICKS, Attacker, BotRole, BotState, DeferredHostAction, GamePhase,
    ModState, PlayerZone, RESCUE_COOLDOWN_TICKS, RESPAWN_TICKS, TeamColor, XP_PER_EMERALD,
    XP_PER_GOLD, XP_PER_IRON,
};
use crate::storage::{find_level, save_player_record, update_showcase_summary};
use mod_api::{ServerHost, SoundSource};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};

pub fn will_spawn_any_bot(state: &ModState) -> bool {
    if !state.ai_enabled {
        return false;
    }
    let target = state.effective_team_size() as usize;
    for team in state.map_config.enabled_teams() {
        let humans = state.players.values().filter(|p| p.team == team).count();
        if humans > 0 && !state.fill_player_team {
            continue;
        }
        if target > humans {
            return true;
        }
    }
    false
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct Node {
    f: i32,
    g: i32,
    pos: [i32; 3],
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.cmp(&self.f).then_with(|| other.g.cmp(&self.g))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[inline]
fn passable(state: &ModState, pos: [i32; 3]) -> bool {
    !state.is_solid(pos)
}

#[inline]
fn headroom_ok(state: &ModState, feet: [i32; 3]) -> bool {
    passable(state, feet) && passable(state, [feet[0], feet[1] + 1, feet[2]])
}

#[inline]
fn has_ground(state: &ModState, feet: [i32; 3]) -> bool {
    state.is_solid([feet[0], feet[1] - 1, feet[2]])
}

fn heuristic(a: [i32; 3], b: [i32; 3]) -> i32 {
    ((a[0] - b[0]).abs() + (a[1] - b[1]).abs() * 2 + (a[2] - b[2]).abs()) * 10
}

fn can_mine_through_cell(state: &ModState, feet: [i32; 3]) -> bool {
    let head = [feet[0], feet[1] + 1, feet[2]];
    let feet_ok = !state.is_solid(feet) || state.placed_blocks.contains(&feet);
    let head_ok = !state.is_solid(head) || state.placed_blocks.contains(&head);
    feet_ok && head_ok && (state.placed_blocks.contains(&feet) || state.placed_blocks.contains(&head))
}

/// Fast bounded 3D A* pathfinder with strictly admissible tie-breaking lane bias.
/// Never teleports through solid walls; routes through placed walls only when BOTH halves are breakable!
fn find_path_3d(
    state: &ModState,
    start: [i32; 3],
    goal: [i32; 3],
    flank_bias: usize,
    can_bridge: bool,
) -> VecDeque<[i32; 3]> {
    let mut start = start;
    // Half-slab / stair tolerance: lift `start` by +1 if feet cell is solid but `y + 1` has clean headroom.
    if !headroom_ok(state, start)
        && !can_mine_through_cell(state, start)
        && headroom_ok(state, [start[0], start[1] + 1, start[2]])
    {
        start[1] += 1;
    }
    if !headroom_ok(state, start) && !can_mine_through_cell(state, start) {
        return VecDeque::new();
    }

    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<[i32; 3], i32> = HashMap::new();
    let mut came_from: HashMap<[i32; 3], [i32; 3]> = HashMap::new();

    g_score.insert(start, 0);
    open.push(Node {
        f: heuristic(start, goal),
        g: 0,
        pos: start,
    });

    let mut best_pos = start;
    let mut best_h = heuristic(start, goal);
    let mut expanded = 0usize;

    let min_x = state.map_config.build_bounds.min[0] - 8;
    let max_x = state.map_config.build_bounds.max[0] + 8;
    let min_z = state.map_config.build_bounds.min[2] - 8;
    let max_z = state.map_config.build_bounds.max[2] + 8;
    let bridge_min_y = (state.map_config.void_y as i32 + 6).max(state.map_config.build_bounds.min[1]);
    let bridge_max_y = state.map_config.build_bounds.max[1].max(state.map_config.center[1] + 24);
    let max_nodes = state.map_config.astar_max_nodes.clamp(400, 4000);

    let base_dirs = [[1i32, 0], [-1, 0], [0, 1], [0, -1]];
    let dirs = [
        base_dirs[flank_bias % 4],
        base_dirs[(flank_bias + 1) % 4],
        base_dirs[(flank_bias + 2) % 4],
        base_dirs[(flank_bias + 3) % 4],
    ];

    while let Some(cur) = open.pop() {
        let p = cur.pos;
        if let Some(&known) = g_score.get(&p) {
            if cur.g > known {
                continue;
            }
        }
        let h_cur = heuristic(p, goal);
        if h_cur < best_h {
            best_h = h_cur;
            best_pos = p;
        }
        if (p[0] - goal[0]).abs() <= 1 && (p[2] - goal[2]).abs() <= 1 && (p[1] - goal[1]).abs() <= 2 {
            best_pos = p;
            break;
        }
        expanded += 1;
        if expanded >= max_nodes {
            break;
        }

        for (dir_idx, &[dx, dz]) in dirs.iter().enumerate() {
            let nx = p[0] + dx;
            let nz = p[2] + dz;
            if nx < min_x || nx > max_x || nz < min_z || nz > max_z {
                continue;
            }
            // Admissible penalty (+1 on non-preferred flank; step cost stays >= 10!).
            let bias_cost = if (flank_bias % 3 == 1 && dir_idx == 1) || (flank_bias % 3 == 2 && dir_idx == 2) {
                0
            } else {
                1
            };

            let flat = [nx, p[1], nz];
            if headroom_ok(state, flat) {
                let grounded = has_ground(state, flat);
                let is_bed_cell = state.team_of_bed(flat).is_some();
                let step_cost = if grounded {
                    10 + bias_cost + if is_bed_cell { 18 } else { 0 }
                } else if can_bridge && p[1] >= bridge_min_y && p[1] <= bridge_max_y {
                    34
                } else {
                    9999
                };
                if step_cost < 9999 {
                    let ng = cur.g + step_cost;
                    if ng < *g_score.get(&flat).unwrap_or(&i32::MAX) {
                        g_score.insert(flat, ng);
                        came_from.insert(flat, p);
                        open.push(Node { f: ng + heuristic(flat, goal), g: ng, pos: flat });
                    }
                }
            } else if can_mine_through_cell(state, flat) {
                let ng = cur.g + 42;
                if ng < *g_score.get(&flat).unwrap_or(&i32::MAX) {
                    g_score.insert(flat, ng);
                    came_from.insert(flat, p);
                    open.push(Node { f: ng + heuristic(flat, goal), g: ng, pos: flat });
                }
            }

            // Allow ±1 vertical step (including bridging up 1 block when `can_bridge`!)
            let up = [nx, p[1] + 1, nz];
            if up[1] <= bridge_max_y
                && passable(state, [p[0], p[1] + 2, p[2]])
                && headroom_ok(state, up)
                && (has_ground(state, up) || (can_bridge && up[1] >= bridge_min_y))
            {
                let cost = if has_ground(state, up) { 18 } else { 44 };
                let ng = cur.g + cost;
                if ng < *g_score.get(&up).unwrap_or(&i32::MAX) {
                    g_score.insert(up, ng);
                    came_from.insert(up, p);
                    open.push(Node { f: ng + heuristic(up, goal), g: ng, pos: up });
                }
            }

            if headroom_ok(state, flat) {
                for drop in 1i32..=10 {
                    let down = [nx, p[1] - drop, nz];
                    if down[1] < state.map_config.build_bounds.min[1]
                        || down[1] < state.map_config.void_y as i32 + 2
                    {
                        break;
                    }
                    // Require the drop column itself to be clear so bots never clip through floors/roofs.
                    if !passable(state, down) {
                        break;
                    }
                    if headroom_ok(state, down)
                        && (has_ground(state, down) || (can_bridge && drop == 1 && down[1] >= bridge_min_y))
                    {
                        let cost = if has_ground(state, down) {
                            if drop <= 2 { 14 + drop * 2 } else { 20 + drop * 5 }
                        } else {
                            40
                        };
                        let ng = cur.g + cost;
                        if ng < *g_score.get(&down).unwrap_or(&i32::MAX) {
                            g_score.insert(down, ng);
                            came_from.insert(down, p);
                            open.push(Node { f: ng + heuristic(down, goal), g: ng, pos: down });
                        }
                        break;
                    }
                }
            }
        }
    }

    if best_pos == start {
        return VecDeque::new();
    }
    let mut path = Vec::new();
    let mut cur = best_pos;
    while cur != start {
        path.push(cur);
        match came_from.get(&cur) {
            Some(&prev) => cur = prev,
            None => break,
        }
    }
    path.reverse();
    VecDeque::from(path)
}

/// Checks 3D line-of-sight using 0.35-block voxel raymarching.
/// Stops on any solid or placed block (excluding `ignore_cells` like the target bed itself).
fn first_solid_along_ray(
    state: &ModState,
    from: [f64; 3],
    to: [f64; 3],
    ignore_a: Option<[i32; 3]>,
    ignore_b: Option<[i32; 3]>,
) -> Option<[i32; 3]> {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = ((len / 0.35).ceil() as usize).max(1);
    for s in 1..steps {
        let t = s as f64 / steps as f64;
        let cell = [
            (from[0] + dx * t).floor() as i32,
            (from[1] + dy * t).floor() as i32,
            (from[2] + dz * t).floor() as i32,
        ];
        if Some(cell) == ignore_a || Some(cell) == ignore_b {
            continue;
        }
        if state.is_solid(cell) {
            return Some(cell);
        }
    }
    None
}

pub fn clear_all_bots(host: &mut dyn ServerHost, state: &mut ModState) {
    let radius = state.map_config.entity_radius();
    let origin = state.map_config.center_f64();
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run kill @e[tag=bw_ai,distance=..{radius}]",
        origin[0], origin[1], origin[2]
    ));
    state.bots.clear();
}

fn bot_gear_ids(tier: u8, armor_tier: u8) -> (&'static str, &'static str, &'static str, bool) {
    let sword = match tier {
        0 => "minecraft:wooden_sword",
        1 => "minecraft:stone_sword",
        2 => "minecraft:iron_sword",
        3 => "minecraft:diamond_sword",
        _ => "minecraft:netherite_sword",
    };
    let (legs, boots, dyed_legs) = match armor_tier {
        0 => ("minecraft:leather_leggings", "minecraft:leather_boots", true),
        1 => ("minecraft:chainmail_leggings", "minecraft:chainmail_boots", false),
        2 => ("minecraft:iron_leggings", "minecraft:iron_boots", false),
        3 => ("minecraft:diamond_leggings", "minecraft:diamond_boots", false),
        _ => ("minecraft:netherite_leggings", "minecraft:netherite_boots", false),
    };
    (sword, legs, boots, dyed_legs)
}

fn tool_item_id(kind: &str, tier: u8) -> Option<&'static str> {
    match (kind, tier) {
        ("pick", 1) => Some("minecraft:wooden_pickaxe"),
        ("pick", 2) => Some("minecraft:stone_pickaxe"),
        ("pick", 3) => Some("minecraft:iron_pickaxe"),
        ("pick", 4) => Some("minecraft:diamond_pickaxe"),
        ("pick", 5) => Some("minecraft:netherite_pickaxe"),
        ("axe", 1) => Some("minecraft:wooden_axe"),
        ("axe", 2) => Some("minecraft:stone_axe"),
        ("axe", 3) => Some("minecraft:iron_axe"),
        ("axe", 4) => Some("minecraft:diamond_axe"),
        ("axe", 5) => Some("minecraft:netherite_axe"),
        ("shears", 1) => Some("minecraft:shears"),
        _ => None,
    }
}

fn equip_snbt(id: &str, dyed_rgb: Option<i32>, sharp: u8, prot: u8) -> String {
    let mut comps: Vec<String> = vec!["\"minecraft:unbreakable\":{}".to_string()];
    if let Some(rgb) = dyed_rgb {
        comps.push(format!("\"minecraft:dyed_color\":{}", rgb & 0x00FF_FFFF));
    }
    let mut ench = Vec::new();
    if sharp > 0 {
        ench.push(format!("\"minecraft:sharpness\":{sharp}"));
    }
    if prot > 0 {
        ench.push(format!("\"minecraft:protection\":{prot}"));
    }
    if !ench.is_empty() {
        comps.push(format!("\"minecraft:enchantments\":{{{}}}", ench.join(",")));
    }
    format!("{{id:\"{id}\",count:1,components:{{{}}}}}", comps.join(","))
}

fn set_bot_mainhand(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    idx: usize,
    item_id: &'static str,
    ench_snbt: &str,
) {
    if state.bots[idx].last_held_item == item_id {
        return;
    }
    let radius = state.map_config.entity_radius();
    let origin = state.map_config.center_f64();
    let tag = &state.bots[idx].tag;
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={tag},limit=1,distance=..{radius}] weapon.mainhand with {item_id}{ench_snbt}",
        origin[0], origin[1], origin[2]
    ));
    state.bots[idx].last_held_item = item_id;
}

pub fn spawn_bot_entity(host: &mut dyn ServerHost, state: &ModState, bot: &BotState) -> (bool, Option<u32>) {
    let Some(tc) = state.map_config.team(bot.team) else {
        return (false, None);
    };
    let radius = state.map_config.entity_radius();
    let origin = state.map_config.center_f64();
    let (spawn, [yaw, _]) = tc.spawn_pos();
    let rgb = keys::team_dyed_rgb(bot.team);
    let up = state.team_state(bot.team).upgrades;
    let (sword, legs, boots, dyed_legs) = bot_gear_ids(bot.tier, bot.armor_tier);
    let mainhand = equip_snbt(sword, None, up.sharpness, 0);
    let head = equip_snbt("minecraft:leather_helmet", Some(rgb), 0, up.protection);
    let chest = equip_snbt("minecraft:leather_chestplate", Some(rgb), 0, up.protection);
    let legs_s = equip_snbt(legs, dyed_legs.then_some(rgb), 0, up.protection);
    let feet_s = equip_snbt(boots, dyed_legs.then_some(rgb), 0, up.protection);
    let label = keys::snbt_escape(&bot.name);
    let color = bot.team.text_color();
    let tag = &bot.tag;
    let team_id = bot.team.id();

    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run kill @e[tag={tag},distance=..{radius}]",
        origin[0], origin[1], origin[2]
    ));
    let cmd = format!(
        "execute in {ARENA_LEVEL} run summon minecraft:mannequin {:.2} {:.2} {:.2} {{PersistenceRequired:1b,hide_description:1b,Rotation:[{:.1}f,0.0f],Tags:[\"bw_ai\",\"bw_ai_{team_id}\",\"{tag}\"],CustomName:{{\"text\":\"{label}\",\"color\":\"{color}\",\"bold\":true}},CustomNameVisible:1b,drop_chances:{{mainhand:0.0f,offhand:0.0f,head:0.0f,chest:0.0f,legs:0.0f,feet:0.0f}},equipment:{{mainhand:{mainhand},head:{head},chest:{chest},legs:{legs_s},feet:{feet_s}}}}}",
        spawn[0], spawn[1], spawn[2], yaw
    );
    crate::clear_arena_join_buffer();
    let ok = cmd_ok(host, &cmd);
    let eid = if ok {
        // Capture exact entity_id synchronously via `entity_join_level` buffer (works across runtime levels!).
        crate::take_last_arena_join_id("minecraft:mannequin").or_else(|| {
            find_level(host, ARENA_LEVEL)
                .and_then(|l| l.all_entities(host))
                .and_then(|ents| {
                    ents.into_iter()
                        .find(|e| e.tags(host).is_some_and(|ts| ts.iter().any(|t| t == tag)))
                        .map(|e| e.id())
                })
        })
    } else {
        log::warn!("horizon_bedwars: failed summoning bot {tag}");
        None
    };
    (ok, eid)
}

/// Refreshes equipment & team enchantments on a single living AI bot.
pub fn refresh_single_bot_gear(host: &mut dyn ServerHost, state: &mut ModState, idx: usize) {
    let (team, tag, tier, armor_tier, alive_ok) = match state.bots.get(idx) {
        Some(b) => (b.team, b.tag.clone(), b.tier, b.armor_tier, !b.eliminated && b.alive_entity),
        None => return,
    };
    if !alive_ok {
        return;
    }
    let radius = state.map_config.entity_radius();
    let origin = state.map_config.center_f64();
    let rgb = keys::team_dyed_rgb(team);
    let up = state.team_state(team).upgrades;
    let (sword, legs, boots, dyed_legs) = bot_gear_ids(tier, armor_tier);
    let ench_s = if up.sharpness > 0 {
        format!("[minecraft:unbreakable={{}},minecraft:enchantments={{\"minecraft:sharpness\":{}}}]", up.sharpness)
    } else {
        "[minecraft:unbreakable={}]".to_string()
    };
    let ench_p = if up.protection > 0 {
        format!("[minecraft:unbreakable={{}},minecraft:dyed_color={rgb},minecraft:enchantments={{\"minecraft:protection\":{}}}]", up.protection)
    } else {
        format!("[minecraft:unbreakable={{}},minecraft:dyed_color={rgb}]")
    };
    let ench_metal_p = if up.protection > 0 {
        format!("[minecraft:unbreakable={{}},minecraft:enchantments={{\"minecraft:protection\":{}}}]", up.protection)
    } else {
        "[minecraft:unbreakable={}]".to_string()
    };
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={tag},limit=1,distance=..{radius}] weapon.mainhand with {sword}{ench_s}",
        origin[0], origin[1], origin[2]
    ));
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={tag},limit=1,distance=..{radius}] armor.head with minecraft:leather_helmet{ench_p}",
        origin[0], origin[1], origin[2]
    ));
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={tag},limit=1,distance=..{radius}] armor.chest with minecraft:leather_chestplate{ench_p}",
        origin[0], origin[1], origin[2]
    ));
    let l_comp = if dyed_legs { &ench_p } else { &ench_metal_p };
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={tag},limit=1,distance=..{radius}] armor.legs with {legs}{l_comp}",
        origin[0], origin[1], origin[2]
    ));
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={tag},limit=1,distance=..{radius}] armor.feet with {boots}{l_comp}",
        origin[0], origin[1], origin[2]
    ));
    state.bots[idx].last_held_item = sword;
}

/// Refreshes equipment & team enchantments on all living AI bots belonging to `team`.
pub fn refresh_team_bot_gear(host: &mut dyn ServerHost, state: &ModState, team: TeamColor) {
    let radius = state.map_config.entity_radius();
    let origin = state.map_config.center_f64();
    let rgb = keys::team_dyed_rgb(team);
    let up = state.team_state(team).upgrades;
    for bot in state.bots.iter().filter(|b| b.team == team && !b.eliminated && b.alive_entity) {
        let (sword, legs, boots, dyed_legs) = bot_gear_ids(bot.tier, bot.armor_tier);
        let ench_s = if up.sharpness > 0 {
            format!("[minecraft:unbreakable={{}},minecraft:enchantments={{\"minecraft:sharpness\":{}}}]", up.sharpness)
        } else {
            "[minecraft:unbreakable={}]".to_string()
        };
        let ench_p = if up.protection > 0 {
            format!("[minecraft:unbreakable={{}},minecraft:dyed_color={rgb},minecraft:enchantments={{\"minecraft:protection\":{}}}]", up.protection)
        } else {
            format!("[minecraft:unbreakable={{}},minecraft:dyed_color={rgb}]")
        };
        let ench_metal_p = if up.protection > 0 {
            format!("[minecraft:unbreakable={{}},minecraft:enchantments={{\"minecraft:protection\":{}}}]", up.protection)
        } else {
            "[minecraft:unbreakable={}]".to_string()
        };
        let _ = host.commands().run_command(&format!(
            "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={},limit=1,distance=..{radius}] weapon.mainhand with {sword}{ench_s}",
            origin[0], origin[1], origin[2], bot.tag
        ));
        let _ = host.commands().run_command(&format!(
            "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={},limit=1,distance=..{radius}] armor.head with minecraft:leather_helmet{ench_p}",
            origin[0], origin[1], origin[2], bot.tag
        ));
        let _ = host.commands().run_command(&format!(
            "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={},limit=1,distance=..{radius}] armor.chest with minecraft:leather_chestplate{ench_p}",
            origin[0], origin[1], origin[2], bot.tag
        ));
        let l_comp = if dyed_legs { &ench_p } else { &ench_metal_p };
        let _ = host.commands().run_command(&format!(
            "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={},limit=1,distance=..{radius}] armor.legs with {legs}{l_comp}",
            origin[0], origin[1], origin[2], bot.tag
        ));
        let _ = host.commands().run_command(&format!(
            "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run item replace entity @e[tag={},limit=1,distance=..{radius}] armor.feet with {boots}{l_comp}",
            origin[0], origin[1], origin[2], bot.tag
        ));
    }
}

pub fn apply_team_heal_pool_to_bots(host: &mut dyn ServerHost, state: &ModState) {
    let Some(level) = find_level(host, ARENA_LEVEL) else {
        return;
    };
    let Some(ents) = level.all_entities(host) else {
        return;
    };
    let mut by_id = HashMap::new();
    for e in ents {
        by_id.insert(e.id(), e);
    }
    for bot in state.bots.iter().filter(|b| !b.eliminated && b.respawn_ticks == 0 && b.alive_entity) {
        let up = state.team_state(bot.team).upgrades;
        if !up.heal_pool {
            continue;
        }
        let near = state
            .map_config
            .team(bot.team)
            .is_some_and(|tc| tc.is_near_base(bot.pos, state.map_config.island_heal_radius));
        if near {
            if let Some(eid) = bot.entity_id {
                if let Some(ent) = by_id.get(&eid) {
                    if let Some(lv) = host.living(*ent) {
                        if let Some(eff) = keys::make_effect("minecraft:regeneration", 80, 0, false) {
                            let _ = lv.add_effect(host, &eff);
                        }
                    }
                }
            }
        }
    }
}

/// Spawns AI bots to fill each team up to `state.effective_team_size()`.
/// Starts role assignment from `roles[0]` (`Rusher`)!
pub fn spawn_match_bots(host: &mut dyn ServerHost, state: &mut ModState) {
    clear_all_bots(host, state);
    if !state.ai_enabled {
        return;
    }
    let target_size = state.effective_team_size() as usize;
    let mut next_id = 1u32;
    let roles = [BotRole::Rusher, BotRole::Defender, BotRole::Collector, BotRole::Balanced];

    for team in state.map_config.enabled_teams() {
        let humans = state.players.values().filter(|p| p.team == team).count();
        if humans > 0 && !state.fill_player_team {
            continue;
        }
        let needed = target_size.saturating_sub(humans);
        if needed == 0 {
            continue;
        }
        let Some(tc) = state.map_config.team(team) else {
            continue;
        };
        let (spawn, _) = tc.spawn_pos();
        for i in 0..needed {
            let tag = format!("bw_bot_{next_id}");
            let role = roles[((next_id - 1) as usize) % roles.len()];
            next_id += 1;
            let mut bot = BotState {
                tag,
                name: format!("{} AI-{}", team.display_zh(), i + 1),
                team,
                role,
                entity_id: None,
                last_attacker: None,
                prev_human_attacker: None,
                eliminated: false,
                respawn_ticks: 0,
                pos: spawn,
                bed_mine_ticks: 0,
                wall_break_ticks: 0,
                wall_target: None,
                tier: 0,      // starts with wooden_sword (matches humans!)
                armor_tier: 0,
                pick_tier: 0,
                axe_tier: 0,
                has_shears: false,
                xp: 8.0,      // small starting pocket money so Defenders can immediately wrap bed / Rushers buy wool
                diamonds: 0,
                wool_stock: 0,
                def_wool_stock: 0,
                def_planks_stock: 0,
                def_end_stone_stock: 0,
                has_bow: false,
                arrows: 0,
                has_kb_stick: false,
                bridge_eggs: 0,
                rescue_platforms: 0,
                alive_entity: false,
                last_warn_tick: 0,
                attack_cooldown: 0,
                bow_cooldown: 40,
                bow_windup_ticks: 0,
                egg_cooldown: 60,
                rescue_cooldown: 0,
                strafe_sign: if i % 2 == 0 { 1.0 } else { -1.0 },
                hit_count: 0,
                path: VecDeque::new(),
                path_cooldown: 0,
                stuck_ticks: 0,
                stuck_anchor: spawn,
                stalled_ticks: 0,
                fallback_dir: 255,
                fallback_steps: 0,
                falling_start_y: None,
                last_held_item: "",
            };
            let (ok, eid) = spawn_bot_entity(host, state, &bot);
            bot.alive_entity = ok;
            bot.entity_id = eid;
            if ok {
                bot.last_held_item = bot_gear_ids(bot.tier, bot.armor_tier).0;
            }
            state.bots.push(bot);
        }
    }
}

/// Decrements bot respawn timers every server tick so respawns hit exact `RESPAWN_TICKS` (5.00s).
pub fn tick_bot_respawn_timers(host: &mut dyn ServerHost, state: &mut ModState) {
    let mut to_respawn = Vec::new();
    for (idx, b) in state.bots.iter_mut().enumerate() {
        if b.eliminated || b.respawn_ticks == 0 {
            continue;
        }
        b.respawn_ticks -= 1;
        if b.respawn_ticks == 0 {
            to_respawn.push(idx);
        }
    }
    for idx in to_respawn {
        let team = state.bots[idx].team;
        let Some(tc) = state.map_config.team(team) else {
            continue;
        };
        let (sp, _) = tc.spawn_pos();
        state.bots[idx].pos = sp;
        state.bots[idx].last_attacker = None;
        state.bots[idx].prev_human_attacker = None;
        state.bots[idx].path.clear();
        state.bots[idx].falling_start_y = None;
        state.bots[idx].bed_mine_ticks = 0;
        state.bots[idx].wall_break_ticks = 0;
        state.bots[idx].wall_target = None;
        state.bots[idx].stuck_anchor = sp;
        state.bots[idx].stalled_ticks = 0;
        state.bots[idx].fallback_dir = 255;
        state.bots[idx].fallback_steps = 0;
        state.bots[idx].last_held_item = "";
        let bot_clone = state.bots[idx].clone();
        let (ok, eid) = spawn_bot_entity(host, state, &bot_clone);
        state.bots[idx].alive_entity = ok;
        state.bots[idx].entity_id = eid;
        if ok {
            state.bots[idx].last_held_item = bot_gear_ids(bot_clone.tier, bot_clone.armor_tier).0;
        }
    }
}

/// Finds the best matching living bot index when a player attacks a mannequin in `ARENA_LEVEL`.
/// When `entity_id` isn't cached yet, prefers **enemy** bots close to `attacker_pos` so a friendly bot
/// standing closer never shadows/cancels a legitimate attack on an enemy!
pub fn resolve_bot_for_attack(
    state: &ModState,
    entity_id: u32,
    attacker_team: Option<TeamColor>,
    attacker_pos: Option<[f64; 3]>,
) -> Option<usize> {
    if let Some(idx) = state
        .bots
        .iter()
        .position(|b| b.entity_id == Some(entity_id) && !b.eliminated && b.respawn_ticks == 0)
    {
        return Some(idx);
    }
    let apos = attacker_pos?;
    let mut best_enemy: Option<(f64, usize)> = None;
    let mut best_any: Option<(f64, usize)> = None;
    for (idx, b) in state.bots.iter().enumerate() {
        if b.eliminated || b.respawn_ticks > 0 || !b.alive_entity {
            continue;
        }
        let d2 = dist2_xz(apos, b.pos) + (apos[1] - b.pos[1]).powi(2);
        if d2 <= 36.0 {
            if attacker_team.is_some() && Some(b.team) != attacker_team {
                if best_enemy.is_none_or(|(bd, _)| d2 < bd) {
                    best_enemy = Some((d2, idx));
                }
            }
            if best_any.is_none_or(|(bd, _)| d2 < bd) {
                best_any = Some((d2, idx));
            }
        }
    }
    best_enemy.or(best_any).map(|(_, i)| i)
}

pub fn handle_bot_death(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    bot_idx: usize,
    _pos: [f64; 3],
    _void_death: bool,
    explicit_killer: Option<Attacker>,
) {
    if state.phase != GamePhase::Running {
        return;
    }
    let (bot_name, bot_team, last_att, prev_human, victim_xp, victim_diamonds) = match state.bots.get(bot_idx) {
        Some(bot) if !bot.eliminated && bot.respawn_ticks == 0 => (
            bot.name.clone(),
            bot.team,
            bot.last_attacker,
            bot.prev_human_attacker,
            bot.xp.max(0.0).floor() as u32,
            bot.diamonds,
        ),
        _ => return,
    };

    // Validate explicit killer first so a teammate/self accidental hit never burns an enemy's kill credit!
    let killer_opt = explicit_killer
        .and_then(|a| resolve_valid_killer(state, bot_team, Attacker::Bot(bot_idx), Some((a, state.tick))))
        .or_else(|| resolve_valid_killer(state, bot_team, Attacker::Bot(bot_idx), last_att));

    let bed_alive = state.team_state(bot_team).bed_alive;
    let Some(bot) = state.bots.get_mut(bot_idx) else {
        return;
    };
    bot.alive_entity = false;
    bot.entity_id = None;
    bot.last_attacker = None;
    bot.prev_human_attacker = None;
    bot.bed_mine_ticks = 0;
    bot.wall_break_ticks = 0;
    bot.wall_target = None;
    bot.stalled_ticks = 0;
    bot.fallback_dir = 255;
    bot.fallback_steps = 0;
    bot.path.clear();
    bot.falling_start_y = None;
    // Death economy & standalone item reset (matches humans!):
    bot.xp = 0.0;
    bot.diamonds = 0;
    bot.tier = 0;
    bot.pick_tier = 0;
    bot.axe_tier = 0;
    bot.wool_stock = 0;
    bot.def_wool_stock = 0;
    bot.def_planks_stock = 0;
    bot.def_end_stone_stock = 0;
    bot.has_bow = false;
    bot.arrows = 0;
    bot.has_kb_stick = false;
    bot.bridge_eggs = 0;
    bot.rescue_platforms = 0;
    // armor_tier and has_shears persist!
    if bed_alive {
        bot.respawn_ticks = RESPAWN_TICKS;
    } else {
        bot.eliminated = true;
        bot.respawn_ticks = 0;
    }

    // Confirmed rule: transfer floor(victim_xp * 0.7) (NO floor!) + 100% diamonds.
    // Unattributed death (void/expired/self/teammate) burns resources cleanly.
    let transfer_xp = ((victim_xp as f64) * 0.7).floor() as i32;
    let mut killer_name: Option<String> = None;

    match killer_opt {
        Some(Attacker::Player(ku)) => {
            if let Some(kp) = state.players.get_mut(&ku) {
                kp.kills += 1;
                if !bed_alive {
                    kp.final_kills += 1;
                }
                killer_name = Some(kp.name.clone());
            }
            let updated = if let Some(rec) = state.player_records.get_mut(&ku) {
                rec.bw_kills += 1;
                Some(rec.clone())
            } else {
                None
            };
            if let Some(rec) = updated {
                update_showcase_summary(state, ku, &rec);
            }
            save_player_record(host, state, ku);
            if let Some(killer) = host.player(ku) {
                if victim_diamonds > 0 {
                    let mut stacks = Vec::new();
                    let mut rem = victim_diamonds;
                    while rem > 0 {
                        let chunk = rem.min(64);
                        if let Some(dst) = keys::make_item(host, "minecraft:diamond", chunk) {
                            stacks.push(dst);
                        }
                        rem -= chunk;
                    }
                    if !stacks.is_empty() {
                        give_or_drop_diamonds(host, killer, stacks);
                    }
                }
                if transfer_xp > 0 {
                    let _ = killer.give_levels(host, transfer_xp);
                }
                let _ = killer.play_sound(
                    host,
                    "minecraft:entity.experience_orb.pickup",
                    SoundSource::Players,
                    0.7,
                    1.35,
                );
                let msg = if victim_diamonds > 0 {
                    format!("击杀 {bot_name}！+{transfer_xp} 经验 +{victim_diamonds} 钻")
                } else {
                    format!("击杀 {bot_name}！+{transfer_xp} 经验")
                };
                let _ = killer.action_bar(host, keys::bold(msg, "green"));
                send_bedwars_sidebar(host, state, killer);
            }
        }
        Some(Attacker::Bot(bi)) => {
            if let Some(kb) = state.bots.get_mut(bi) {
                kb.xp += transfer_xp as f64;
                kb.diamonds = kb.diamonds.saturating_add(victim_diamonds);
                killer_name = Some(kb.name.clone());
            }
            if let Some((au, at)) = prev_human {
                if state.tick.saturating_sub(at) <= ATTACKER_MEMORY_TICKS
                    && state.zones.get(&au) == Some(&PlayerZone::Bedwars)
                    && state.players.get(&au).is_some_and(|p| p.team != bot_team && !p.eliminated)
                {
                    if let Some(ap) = host.player(au) {
                        let _ = ap.action_bar(host, keys::colored(format!("助攻: {bot_name}"), "yellow"));
                    }
                }
            }
        }
        None => {}
    }

    let suffix = if bed_alive { "（5 秒后复活）" } else { " [终极击杀!]" };
    let msg = match killer_name {
        Some(kn) => format!("{bot_name} 被 {kn} 击杀了！{suffix}"),
        None => format!("{bot_name} 被击败了！{suffix}"),
    };
    broadcast_arena(host, state, keys::colored(msg, if bed_alive { "gray" } else { "aqua" }));

    if !bed_alive {
        if let Some(w) = state.check_winner() {
            end_match(host, state, Some(w), None);
        } else if state.alive_teams().is_empty() {
            end_match(host, state, None, None);
        }
    }
}

/// Runs AI virtual shop purchases using real `bot.xp` deductions (NO golden apple / fireball / TNT / pearl / water / ladder / potions!).
fn bot_try_buy(host: &mut dyn ServerHost, state: &mut ModState, idx: usize) {
    let team = state.bots[idx].team;
    let role = state.bots[idx].role;
    let bed_alive = state.team_state(team).bed_alive;
    let mut upgraded_gear = false;

    // 1. Bridging wool (priority so bots can move across void!)
    if state.bots[idx].wool_stock < 12 && state.bots[idx].xp >= 4.0 {
        state.bots[idx].xp -= 4.0;
        state.bots[idx].wool_stock += 16;
    }

    // 2. Defender bed-shell blocks (wool -> oak planks / end stone)
    if role == BotRole::Defender && bed_alive {
        let total_def = state.bots[idx].def_wool_stock
            + state.bots[idx].def_planks_stock
            + state.bots[idx].def_end_stone_stock;
        if total_def < 8 {
            if state.bots[idx].xp >= 24.0 && state.elapsed_ticks >= 2400 {
                state.bots[idx].xp -= 24.0;
                state.bots[idx].def_end_stone_stock += 12;
            } else if state.bots[idx].xp >= 16.0 && state.elapsed_ticks >= 900 {
                state.bots[idx].xp -= 16.0;
                state.bots[idx].def_planks_stock += 16;
            } else if state.bots[idx].xp >= 4.0 {
                state.bots[idx].xp -= 4.0;
                state.bots[idx].def_wool_stock += 16;
            }
        }
    }

    // 3. Early core gear: Stone sword -> Rescue Platform -> Chain armor (save before luxury tools!)
    if state.bots[idx].tier == 0 && state.bots[idx].xp >= 10.0 {
        state.bots[idx].xp -= 10.0;
        state.bots[idx].tier = 1;
        upgraded_gear = true;
    }
    if state.bots[idx].rescue_platforms == 0 && state.bots[idx].xp >= 20.0 {
        state.bots[idx].xp -= 20.0;
        state.bots[idx].rescue_platforms += 1;
    }
    if state.bots[idx].armor_tier == 0 && state.bots[idx].xp >= 40.0 {
        state.bots[idx].xp -= 40.0;
        state.bots[idx].armor_tier = 1; // chainmail
        upgraded_gear = true;
    }

    // Only spend on secondary gear/tools/utilities after securing stone sword + chainmail armor!
    if state.bots[idx].tier >= 1 && state.bots[idx].armor_tier >= 1 {
        // 4. Iron sword & Iron armor
        if state.bots[idx].tier == 1 && state.bots[idx].xp >= 28.0 {
            state.bots[idx].xp -= 28.0;
            state.bots[idx].tier = 2;
            upgraded_gear = true;
        }
        if state.bots[idx].armor_tier == 1 && state.bots[idx].xp >= 48.0 {
            state.bots[idx].xp -= 48.0;
            state.bots[idx].armor_tier = 2;
            upgraded_gear = true;
        }

        // 5. Phase-1 combat/mobility utilities (NO golden apple!)
        if !state.bots[idx].has_bow && state.bots[idx].xp >= 48.0 {
            state.bots[idx].xp -= 48.0;
            state.bots[idx].has_bow = true;
            state.bots[idx].arrows += 8;
        } else if state.bots[idx].has_bow && state.bots[idx].arrows < 4 && state.bots[idx].xp >= 8.0 {
            state.bots[idx].xp -= 8.0;
            state.bots[idx].arrows += 8;
        }
        if !state.bots[idx].has_kb_stick && role != BotRole::Defender && state.bots[idx].xp >= 20.0 {
            state.bots[idx].xp -= 20.0;
            state.bots[idx].has_kb_stick = true;
        }
        if state.bots[idx].bridge_eggs == 0 && matches!(role, BotRole::Rusher | BotRole::Balanced) && state.bots[idx].xp >= 32.0 {
            state.bots[idx].xp -= 32.0;
            state.bots[idx].bridge_eggs = 1;
        }

        // 6. Tools (virtual tiers; pick/axe lost on death, shears permanent; includes tier-5 Netherite!)
        if !state.bots[idx].has_shears && state.bots[idx].xp >= 20.0 {
            state.bots[idx].xp -= 20.0;
            state.bots[idx].has_shears = true;
        }
        if state.bots[idx].pick_tier == 0 && state.bots[idx].xp >= 16.0 {
            state.bots[idx].xp -= 16.0;
            state.bots[idx].pick_tier = 2; // stone pick
        } else if state.bots[idx].pick_tier == 2 && state.bots[idx].xp >= 24.0 {
            state.bots[idx].xp -= 24.0;
            state.bots[idx].pick_tier = 3; // iron pick
        } else if state.bots[idx].pick_tier == 3 && state.bots[idx].xp >= 48.0 {
            state.bots[idx].xp -= 48.0;
            state.bots[idx].pick_tier = 4; // diamond pick
        } else if state.bots[idx].pick_tier == 4 && state.bots[idx].armor_tier >= 3 && state.bots[idx].xp >= 72.0 {
            state.bots[idx].xp -= 72.0;
            state.bots[idx].pick_tier = 5; // netherite pick
        }
        if state.bots[idx].axe_tier == 0 && state.bots[idx].xp >= 16.0 {
            state.bots[idx].xp -= 16.0;
            state.bots[idx].axe_tier = 2; // stone axe
        } else if state.bots[idx].axe_tier == 2 && state.bots[idx].xp >= 24.0 {
            state.bots[idx].xp -= 24.0;
            state.bots[idx].axe_tier = 3; // iron axe
        } else if state.bots[idx].axe_tier == 3 && state.bots[idx].xp >= 48.0 {
            state.bots[idx].xp -= 48.0;
            state.bots[idx].axe_tier = 4; // diamond axe
        } else if state.bots[idx].axe_tier == 4 && state.bots[idx].armor_tier >= 3 && state.bots[idx].xp >= 72.0 {
            state.bots[idx].xp -= 72.0;
            state.bots[idx].axe_tier = 5; // netherite axe
        }

        // 7. Late-game Diamond / Netherite sword & armor
        if state.bots[idx].armor_tier >= 2 {
            if state.bots[idx].tier == 2 && state.bots[idx].xp >= 64.0 {
                state.bots[idx].xp -= 64.0;
                state.bots[idx].tier = 3;
                upgraded_gear = true;
            } else if state.bots[idx].tier == 3 && state.bots[idx].armor_tier >= 3 && state.bots[idx].xp >= 96.0 {
                state.bots[idx].xp -= 96.0;
                state.bots[idx].tier = 4;
                upgraded_gear = true;
            }
            if state.bots[idx].armor_tier == 2 && state.bots[idx].xp >= 96.0 {
                state.bots[idx].xp -= 96.0;
                state.bots[idx].armor_tier = 3;
                upgraded_gear = true;
            } else if state.bots[idx].armor_tier == 3 && state.bots[idx].xp >= 128.0 {
                state.bots[idx].xp -= 128.0;
                state.bots[idx].armor_tier = 4;
                upgraded_gear = true;
            }
        }
    }

    if upgraded_gear {
        refresh_single_bot_gear(host, state, idx);
    }
}

/// Computes block break duration (in ticks) based on actual material hardness + AI virtual tool tier + team Haste!
fn break_ticks_for_block(
    host: &dyn ServerHost,
    level: Option<mod_api::LevelRef>,
    state: &ModState,
    bot: &BotState,
    pos: [i32; 3],
) -> (u32, Option<&'static str>) {
    let haste = state.team_state(bot.team).upgrades.haste;
    let haste_mult = match haste {
        0 => 1.0,
        1 => 0.80,
        _ => 0.65,
    };
    let bk = level.and_then(|l| l.block(host, pos));
    let is_key = |name: &str| bk.is_some() && bk == keys::block_key(name);

    let (base_ticks, tool_id): (f64, Option<&'static str>) = if is_key("minecraft:obsidian") {
        let t = match bot.pick_tier {
            5 => 48.0,
            4 => 60.0,
            _ => 240.0,
        };
        (t, tool_item_id("pick", bot.pick_tier))
    } else if is_key("minecraft:end_stone")
        || is_key("minecraft:red_terracotta")
        || is_key("minecraft:blue_terracotta")
        || is_key("minecraft:green_terracotta")
        || is_key("minecraft:yellow_terracotta")
        || is_key("minecraft:white_terracotta")
        || is_key("minecraft:cobblestone")
    {
        let t = match bot.pick_tier {
            5 => 10.0,
            4 => 12.0,
            3 => 18.0,
            2 => 24.0,
            1 => 32.0,
            _ => 48.0,
        };
        (t, tool_item_id("pick", bot.pick_tier))
    } else if is_key("minecraft:oak_planks") || is_key("minecraft:spruce_planks") {
        let t = match bot.axe_tier {
            5 => 8.0,
            4 => 10.0,
            3 => 14.0,
            2 => 18.0,
            1 => 24.0,
            _ => 36.0,
        };
        (t, tool_item_id("axe", bot.axe_tier))
    } else if is_key("minecraft:glass")
        || is_key("minecraft:red_stained_glass")
        || is_key("minecraft:blue_stained_glass")
        || is_key("minecraft:lime_stained_glass")
        || is_key("minecraft:yellow_stained_glass")
        || is_key("minecraft:white_stained_glass")
        || is_key("minecraft:light_blue_stained_glass")
        || is_key("minecraft:black_stained_glass")
    {
        (18.0, None)
    } else {
        // Wool or soft player blocks
        let t = if bot.has_shears { 6.0 } else { 18.0 };
        (t, if bot.has_shears { Some("minecraft:shears") } else { None })
    };

    (((base_ticks * haste_mult).round() as u32).max(6), tool_id)
}

/// Defender bed-shell builder: places budgeted Wool / Planks / End Stone around own bed,
/// excluding bed blocks, spawn, shop NPCs, generators, and chests!
fn try_wrap_own_bed(host: &mut dyn ServerHost, state: &mut ModState, idx: usize) {
    let team = state.bots[idx].team;
    if !state.team_state(team).bed_alive {
        return;
    }
    let Some(tc) = state.map_config.team(team) else {
        return;
    };
    let [bf, bh] = tc.bed_blocks();
    let bot_pos = state.bots[idx].pos;
    let bed_f = [bf[0] as f64 + 0.5, bf[1] as f64, bf[2] as f64 + 0.5];
    if dist2_xz(bot_pos, bed_f) > 7.5 * 7.5 || (bot_pos[1] - bed_f[1]).abs() > 10.0 {
        return;
    }

    let (block_name, stock_kind): (&'static str, u8) = if state.bots[idx].def_end_stone_stock > 0 {
        ("minecraft:end_stone", 2)
    } else if state.bots[idx].def_planks_stock > 0 {
        ("minecraft:oak_planks", 1)
    } else if state.bots[idx].def_wool_stock > 0 {
        (team.wool_block(), 0)
    } else {
        return;
    };

    // Shell around both bed halves (faces + top).
    let mut candidates = Vec::new();
    for b in [bf, bh] {
        for d in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0]] {
            let p = [b[0] + d[0], b[1] + d[1], b[2] + d[2]];
            if p != bf && p != bh && !candidates.contains(&p) {
                candidates.push(p);
            }
        }
    }
    let bcell = [bot_pos[0].floor() as i32, bot_pos[1].floor() as i32, bot_pos[2].floor() as i32];
    let bhead = [bcell[0], bcell[1] + 1, bcell[2]];
    let min_y = state.map_config.void_y as i32 + 1;
    let max_y = state.map_config.build_bounds.max[1].max(state.map_config.waiting_box.pos[1] - 2);
    let (bmin, bmax) = (state.map_config.build_bounds.min, state.map_config.build_bounds.max);

    for p in candidates {
        if p == bcell || p == bhead || state.is_solid(p) {
            continue;
        }
        if p[1] < min_y
            || p[1] > max_y
            || p[0] < bmin[0] - 8
            || p[0] > bmax[0] + 8
            || p[2] < bmin[2] - 8
            || p[2] > bmax[2] + 8
        {
            continue;
        }
        // Keep spawn/gens/shops/chests/beds strictly clear via shared helper!
        if is_protected_build_cell(state, p) {
            continue;
        }
        state.building_world = true;
        let ok = set_block(host, ARENA_LEVEL, p, block_name);
        state.building_world = false;
        if ok {
            state.placed_blocks.insert(p);
            match stock_kind {
                2 => state.bots[idx].def_end_stone_stock = state.bots[idx].def_end_stone_stock.saturating_sub(1),
                1 => state.bots[idx].def_planks_stock = state.bots[idx].def_planks_stock.saturating_sub(1),
                _ => state.bots[idx].def_wool_stock = state.bots[idx].def_wool_stock.saturating_sub(1),
            }
            if let Some(lvl) = find_level(host, ARENA_LEVEL) {
                let _ = lvl.play_sound(
                    host,
                    if stock_kind == 0 { "minecraft:block.wool.place" } else { "minecraft:block.stone.place" },
                    [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5],
                    SoundSource::Blocks,
                    0.5,
                    1.0,
                );
            }
            break;
        }
    }
}

/// Low-priority mid-island XP drop pickup (NEVER touches home-island generators!).
fn find_mid_pickup_item(
    state: &ModState,
    bot_pos: [f64; 3],
    all_items: &[(u32, [f64; 3], &'static str, u32)],
) -> Option<(u32, [f64; 3], &'static str, u32)> {
    let mut best: Option<(f64, (u32, [f64; 3], &'static str, u32))> = None;
    for &(eid, ipos, kind, count) in all_items {
        // Strictly allow ONLY items near center emerald generators (mid island)!
        let near_mid = state.map_config.emerald_gens.iter().any(|&[ex, ey, ez]| {
            let gp = [ex as f64 + 0.5, ey as f64, ez as f64 + 0.5];
            dist2_xz(ipos, gp) <= 5.5 * 5.5 && (ipos[1] - gp[1]).abs() <= 4.0
        });
        if !near_mid {
            continue;
        }
        let d2 = dist2_xz(bot_pos, ipos);
        if best.is_none_or(|(bd, _)| d2 < bd) {
            best = Some((d2, (eid, ipos, kind, count)));
        }
    }
    best.map(|(_, v)| v)
}

#[derive(Clone)]
enum BotTarget {
    Human(u128, [f64; 3]),
    Bot(usize, [f64; 3], String),
}

impl BotTarget {
    fn pos(&self) -> [f64; 3] {
        match self {
            Self::Human(_, p) | Self::Bot(_, p, _) => *p,
        }
    }
}

/// Called every 6 ticks (0.3s) during `GamePhase::Running`.
/// Queues ALL `hurt()` / `/damage` calls into `state.deferred_host_actions` so `STATE` is unlocked first!
pub fn tick_bots(host: &mut dyn ServerHost, state: &mut ModState) {
    if state.bots.is_empty() || state.phase != GamePhase::Running {
        return;
    }

    // Single entity scan per bot tick (replaces redundant per-bot `if entity` & `all_entities` scans!).
    let mut live_bot_entities: HashMap<String, (u32, [f64; 3])> = HashMap::new();
    let mut live_entity_by_id: HashMap<u32, mod_api::EntityRef> = HashMap::new();
    let mut dropped_xp_items: Vec<(u32, [f64; 3], &'static str, u32)> = Vec::new();
    let level_opt = find_level(host, ARENA_LEVEL);
    let mut entity_scan_ok = false;
    if let Some(lvl) = level_opt {
        if let Some(ents) = lvl.all_entities(host) {
            entity_scan_ok = true;
            for e in ents {
                let eid = e.id();
                live_entity_by_id.insert(eid, e);
                if let Some(tags) = e.tags(host) {
                    if tags.iter().any(|t| t == "bw_ai") {
                        if let Some(bot_tag) = tags.iter().find(|t| t.starts_with("bw_bot_")) {
                            if let Some(p) = e.position(host) {
                                live_bot_entities.insert(bot_tag.clone(), (eid, p));
                            }
                        }
                    }
                }
            }
        }
        if let Some(items) = lvl.item_entities(host) {
            for (e, st) in items {
                let eid = e.id();
                live_entity_by_id.insert(eid, e);
                if let Some(pos) = e.position(host) {
                    let id = st.item().id(host);
                    let matched: Option<&'static str> = match id.as_str() {
                        "minecraft:iron_ingot" => Some("iron"),
                        "minecraft:gold_ingot" => Some("gold"),
                        "minecraft:emerald" => Some("emerald"),
                        _ => None,
                    };
                    if let Some(kind) = matched {
                        dropped_xp_items.push((eid, pos, kind, st.count()));
                    }
                }
            }
        }
    }

    for b in &mut state.bots {
        if b.eliminated || b.respawn_ticks > 0 {
            continue;
        }
        if let Some(&(eid, pos)) = live_bot_entities.get(&b.tag) {
            b.entity_id = Some(eid);
            b.pos = pos;
            b.alive_entity = true;
        }
    }

    let mut human_targets: Vec<(u128, TeamColor, [f64; 3])> = Vec::new();
    for (&uuid, bp) in &state.players {
        if bp.eliminated || bp.respawn_ticks > 0 {
            continue;
        }
        if let Some(p) = host.player(uuid) {
            if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(ARENA_LEVEL) {
                if let Some(pos) = p.entity().position(host) {
                    human_targets.push((uuid, bp.team, pos));
                }
            }
        }
    }

    let mut bot_targets: Vec<(usize, TeamColor, [f64; 3], String)> = Vec::new();
    for (i, b) in state.bots.iter().enumerate() {
        if !b.eliminated && b.respawn_ticks == 0 && b.alive_entity {
            bot_targets.push((i, b.team, b.pos, b.tag.clone()));
        }
    }

    let mut to_die: Vec<(usize, [f64; 3], bool)> = Vec::new();
    let mut bed_breaks: Vec<(TeamColor, String)> = Vec::new();
    let mut warn_players: Vec<(TeamColor, String)> = Vec::new();
    let origin = state.map_config.center_f64();
    let radius = state.map_config.entity_radius();

    for idx in 0..state.bots.len() {
        if state.bots[idx].eliminated || state.bots[idx].respawn_ticks > 0 {
            continue;
        }
        let tag = state.bots[idx].tag.clone();
        let team = state.bots[idx].team;
        let name = state.bots[idx].name.clone();
        let role = state.bots[idx].role;

        // Passive 25% of own team's base generator XP rate (NO home-island pickup!).
        let passive = team_base_xp_per_tick(state, team) * 6.0 * 0.25;
        state.bots[idx].xp += passive;

        state.bots[idx].attack_cooldown = state.bots[idx].attack_cooldown.saturating_sub(6);
        state.bots[idx].path_cooldown = state.bots[idx].path_cooldown.saturating_sub(6);
        state.bots[idx].bow_cooldown = state.bots[idx].bow_cooldown.saturating_sub(6);
        state.bots[idx].egg_cooldown = state.bots[idx].egg_cooldown.saturating_sub(6);
        state.bots[idx].rescue_cooldown = state.bots[idx].rescue_cooldown.saturating_sub(6);

        if !live_bot_entities.contains_key(&tag) {
            if entity_scan_ok {
                to_die.push((idx, state.bots[idx].pos, false));
            }
            continue;
        }

        let cur = state.bots[idx].pos;
        if cur[1] < state.map_config.void_y {
            state.deferred_host_actions.push(DeferredHostAction::RunCommand(format!(
                "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run kill @e[tag={tag},distance=..{radius}]",
                origin[0], origin[1], origin[2]
            )));
            to_die.push((idx, cur, true));
            continue;
        }

        // Void shopping: AI may spend virtual XP anywhere (Defender bed-shell wrapping still requires own base!).
        bot_try_buy(host, state, idx);
        let near_own_base = state
            .map_config
            .team(team)
            .is_some_and(|tc| tc.is_near_base(cur, state.map_config.island_heal_radius));
        if near_own_base && role == BotRole::Defender {
            try_wrap_own_bed(host, state, idx);
        }

        // Track long-term stagnation for last-resort suicide when bed is alive and bot is truly trapped!
        let adx = cur[0] - state.bots[idx].stuck_anchor[0];
        let ady = cur[1] - state.bots[idx].stuck_anchor[1];
        let adz = cur[2] - state.bots[idx].stuck_anchor[2];
        if adx * adx + ady * ady + adz * adz > 2.5 * 2.5 {
            state.bots[idx].stuck_anchor = cur;
            state.bots[idx].stalled_ticks = 0;
        } else if !(near_own_base && role == BotRole::Defender && state.team_state(team).bed_alive && state.elapsed_ticks < 2400) {
            state.bots[idx].stalled_ticks = state.bots[idx].stalled_ticks.saturating_add(6);
        }

        let raw_cell = [cur[0].floor() as i32, cur[1].floor() as i32, cur[2].floor() as i32];
        // Sample all 4 hitbox corners (±0.3) so edge-standing bots don't false-trigger falling!
        let grounded_now = state.is_solid(raw_cell)
            || has_ground(state, raw_cell)
            || [[-0.3, -0.3], [0.3, -0.3], [-0.3, 0.3], [0.3, 0.3]].iter().any(|&[ox, oz]| {
                has_ground(
                    state,
                    [(cur[0] + ox).floor() as i32, cur[1].floor() as i32, (cur[2] + oz).floor() as i32],
                )
            });
        // Half-slab / stair standing offset (e.g. y=74.5 / 68.5): lift path start cell if raw floor cell is solid.
        let start_cell = if !headroom_ok(state, raw_cell)
            && !can_mine_through_cell(state, raw_cell)
            && headroom_ok(state, [raw_cell[0], raw_cell[1] + 1, raw_cell[2]])
        {
            [raw_cell[0], raw_cell[1] + 1, raw_cell[2]]
        } else {
            raw_cell
        };

        // Natural vanilla gravity physics (NO feather-fall teleporting!) + Rescue Platform deployment!
        if !grounded_now {
            let start_y = *state.bots[idx].falling_start_y.get_or_insert(cur[1]);
            state.bots[idx].path.clear();
            let fallen = start_y - cur[1];
            if fallen >= 4.5 && state.bots[idx].rescue_platforms > 0 && state.bots[idx].rescue_cooldown == 0 {
                let (placed, cy) = spawn_rescue_platform_at(host, state, team, cur);
                if placed > 0 {
                    state.bots[idx].rescue_platforms -= 1;
                    state.bots[idx].rescue_cooldown = RESCUE_COOLDOWN_TICKS as u32;
                    state.bots[idx].falling_start_y = None;
                    if let Some(eid) = state.bots[idx].entity_id {
                        if let Some(ent) = live_entity_by_id.get(&eid) {
                            let _ = ent.reset_fall_distance(host);
                            let _ = ent.set_velocity(host, [0.0, 0.08, 0.0]);
                        }
                    }
                    if cur[1] < cy as f64 + 0.6 {
                        let safe_y = cy as f64 + 1.05;
                        let _ = host.commands().run_command(&format!(
                            "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run tp @e[tag={tag},limit=1,distance=..{radius}] {:.2} {:.2} {:.2}",
                            origin[0], origin[1], origin[2], cur[0], safe_y, cur[2]
                        ));
                        state.bots[idx].pos = [cur[0], safe_y, cur[2]];
                    }
                    continue;
                }
            }
            // Let vanilla gravity, knockback, and fireball-jump arcs execute naturally!
            continue;
        } else {
            state.bots[idx].falling_start_y = None;
        }

        // Dynamic target selection (defense with dy & bed center & nearest enemy -> aggro -> bed raid -> endgame hunt -> low-priority mid pickup!)
        let mut goal_f = state.map_config.mid_pos();
        let aggro_range = if role == BotRole::Rusher { 22.0 } else { 18.0 };
        let mut best_dist2 = aggro_range * aggro_range;
        let mut target_enemy: Option<BotTarget> = None;
        let mut target_bed_team: Option<TeamColor> = None;

        // 1. Own bed defense (centered on bed, dy <= 12, picks NEAREST intruder!)
        if matches!(role, BotRole::Defender | BotRole::Balanced) && state.team_state(team).bed_alive {
            if let Some(my_tc) = state.map_config.team(team) {
                let bf = my_tc.bed_blocks()[0];
                let bed_f = [bf[0] as f64 + 0.5, bf[1] as f64, bf[2] as f64 + 0.5];
                let mut best_int_d2 = 18.0 * 18.0;
                for &(huuid, ht, hpos) in &human_targets {
                    if ht != team && (hpos[1] - bed_f[1]).abs() <= 12.0 {
                        let d2 = dist2_xz(bed_f, hpos);
                        if d2 <= best_int_d2 {
                            best_int_d2 = d2;
                            goal_f = hpos;
                            target_enemy = Some(BotTarget::Human(huuid, hpos));
                        }
                    }
                }
                for &(oi, bt, bpos, ref btag) in &bot_targets {
                    if oi != idx && bt != team && (bpos[1] - bed_f[1]).abs() <= 12.0 {
                        let d2 = dist2_xz(bed_f, bpos);
                        if d2 <= best_int_d2 {
                            best_int_d2 = d2;
                            goal_f = bpos;
                            target_enemy = Some(BotTarget::Bot(oi, bpos, btag.clone()));
                        }
                    }
                }
            }
        }

        // 2. General aggro range
        if target_enemy.is_none() {
            for &(huuid, ht, hpos) in &human_targets {
                if ht == team || (hpos[1] - cur[1]).abs() > 14.0 {
                    continue;
                }
                let d2 = dist2_xz(cur, hpos);
                if d2 <= best_dist2 {
                    best_dist2 = d2;
                    goal_f = hpos;
                    target_enemy = Some(BotTarget::Human(huuid, hpos));
                }
            }
            for &(other_idx, bt, bpos, ref btag) in &bot_targets {
                if other_idx == idx || bt == team || (bpos[1] - cur[1]).abs() > 14.0 {
                    continue;
                }
                let d2 = dist2_xz(cur, bpos);
                if d2 <= best_dist2 {
                    best_dist2 = d2;
                    goal_f = bpos;
                    target_enemy = Some(BotTarget::Bot(other_idx, bpos, btag.clone()));
                }
            }
        }

        // 3. Role objectives (bed raid / patrol / endgame hunt / low-priority mid-island XP pickup!)
        if target_enemy.is_none() {
            // Check bed raids first (unless Defender early game patrol)
            let defender_patrol = role == BotRole::Defender && state.team_state(team).bed_alive && state.elapsed_ticks < 2400;
            if defender_patrol {
                if let Some(tc) = state.map_config.team(team) {
                    let [bf, _] = tc.bed_blocks();
                    let cx = state.map_config.center[0] as f64 - bf[0] as f64;
                    let cz = state.map_config.center[2] as f64 - bf[2] as f64;
                    let len = (cx * cx + cz * cz).sqrt().max(1.0);
                    let nx = cx / len;
                    let nz = cz / len;
                    let sway = ((state.tick / 80 + idx as u64) % 3) as f64 - 1.0;
                    goal_f = [
                        bf[0] as f64 + 0.5 + nx * 3.0 + (-nz) * (sway * 2.0),
                        bf[1] as f64,
                        bf[2] as f64 + 0.5 + nz * 3.0 + nx * (sway * 2.0),
                    ];
                }
            } else if state.elapsed_ticks >= 180 {
                // Enemy team with living bed
                if let Some(enemy_team) = state
                    .map_config
                    .enabled_teams()
                    .into_iter()
                    .filter(|&t| t != team && state.team_state(t).bed_alive)
                    .filter(|&t| {
                        state.players.values().any(|p| p.team == t && !p.eliminated)
                            || state.bots.iter().any(|b| b.team == t && !b.eliminated)
                    })
                    .min_by(|a, b| {
                        let fa = state.map_config.team(*a).map(|c| c.bed_blocks()[0]).unwrap_or([0, 65, 0]);
                        let fb = state.map_config.team(*b).map(|c| c.bed_blocks()[0]).unwrap_or([0, 65, 0]);
                        let pa = [fa[0] as f64 + 0.5, fa[1] as f64, fa[2] as f64 + 0.5];
                        let pb = [fb[0] as f64 + 0.5, fb[1] as f64, fb[2] as f64 + 0.5];
                        dist2_xz(cur, pa).total_cmp(&dist2_xz(cur, pb))
                    })
                {
                    if let Some(tc) = state.map_config.team(enemy_team) {
                        let bed = tc.bed_blocks()[0];
                        goal_f = [bed[0] as f64 + 0.5, bed[1] as f64, bed[2] as f64 + 0.5];
                        target_bed_team = Some(enemy_team);
                    }
                } else {
                    // Endgame hunt: hunt surviving bedless enemies across the whole arena!
                    let mut hunt_best: Option<(f64, BotTarget)> = None;
                    for &(huuid, ht, hpos) in &human_targets {
                        if ht != team {
                            let d2 = dist2_xz(cur, hpos);
                            if hunt_best.as_ref().is_none_or(|(bd, _)| d2 < *bd) {
                                hunt_best = Some((d2, BotTarget::Human(huuid, hpos)));
                            }
                        }
                    }
                    for &(oi, bt, bpos, ref btag) in &bot_targets {
                        if oi != idx && bt != team {
                            let d2 = dist2_xz(cur, bpos);
                            if hunt_best.as_ref().is_none_or(|(bd, _)| d2 < *bd) {
                                hunt_best = Some((d2, BotTarget::Bot(oi, bpos, btag.clone())));
                            }
                        }
                    }
                    if let Some((_, ht)) = hunt_best {
                        goal_f = ht.pos();
                        target_enemy = Some(ht);
                    }
                }
            }

            // LOWEST priority: mid-island XP item pickup ONLY if truly idle (never pulls Defenders off early patrol!)
            let can_idle_loot = target_enemy.is_none()
                && !defender_patrol
                && (target_bed_team.is_none()
                    || (role == BotRole::Collector && state.bots[idx].xp < 40.0));
            if can_idle_loot {
                if let Some((item_eid, ipos, kind, count)) = find_mid_pickup_item(state, cur, &dropped_xp_items) {
                    goal_f = ipos;
                    target_bed_team = None;
                    if dist2_xz(cur, ipos) <= 2.3 * 2.3 && (ipos[1] - cur[1]).abs() <= 2.5 {
                        if let Some(ent) = live_entity_by_id.get(&item_eid) {
                            if ent.discard(host) {
                                let gain = match kind {
                                    "iron" => count * XP_PER_IRON,
                                    "gold" => count * XP_PER_GOLD,
                                    _ => count * XP_PER_EMERALD,
                                };
                                state.bots[idx].xp += gain as f64;
                                dropped_xp_items.retain(|&(id, _, _, _)| id != item_eid);
                            }
                        }
                    }
                }
            }
        }

        let dx = goal_f[0] - cur[0];
        let dz = goal_f[2] - cur[2];
        let dist = (dx * dx + dz * dz).sqrt();
        let yaw = (-dx).atan2(dz).to_degrees();
        let tier = state.bots[idx].tier;
        let sharp = state.team_state(team).upgrades.sharpness;
        let base_dmg = 2.6 + (tier as f32) * 0.9 + (sharp as f32) * 1.1;

        // Reset bed mining progress when not actively mining that bed!
        let actively_mining_bed = target_bed_team.is_some()
            && dist <= 3.6
            && (goal_f[1] - cur[1]).abs() <= 2.5;
        if !actively_mining_bed {
            state.bots[idx].bed_mine_ticks = 0;
        }

        // Upgraded Bow harassment (LOS + accurate ballistic arc + Owner + visual bow swap + wind-up pause!)
        if let Some(ref enemy) = target_enemy {
            let epos = enemy.pos();
            if state.bots[idx].has_bow
                && state.bots[idx].arrows > 0
                && dist >= 6.5
                && dist <= 22.0
                && (epos[1] - cur[1]).abs() <= 8.0
                && state.bots[idx].bow_cooldown == 0
            {
                let eye = [cur[0], cur[1] + 1.5, cur[2]];
                let aim = [epos[0], epos[1] + 1.15, epos[2]];
                if first_solid_along_ray(state, eye, aim, None, None).is_none() {
                    state.bots[idx].wall_break_ticks = 0;
                    state.bots[idx].wall_target = None;
                    state.bots[idx].stalled_ticks = 0;
                    // Face target cleanly during wind-up & release.
                    let _ = host.commands().run_command(&format!(
                        "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run tp @e[tag={tag},limit=1,distance=..{radius}] {:.2} {:.2} {:.2} {:.1} 0",
                        origin[0], origin[1], origin[2], cur[0], cur[1], cur[2], yaw
                    ));
                    if state.bots[idx].bow_windup_ticks == 0 {
                        state.bots[idx].bow_windup_ticks = 12;
                        set_bot_mainhand(host, state, idx, "minecraft:bow", "[minecraft:unbreakable={}]");
                        continue;
                    }
                    state.bots[idx].bow_windup_ticks = state.bots[idx].bow_windup_ticks.saturating_sub(6);
                    if state.bots[idx].bow_windup_ticks == 0 {
                        state.bots[idx].bow_cooldown = 72 + (idx as u32 % 3) * 12;
                        state.bots[idx].arrows -= 1;
                        let adx = aim[0] - eye[0];
                        let adz = aim[2] - eye[2];
                        let horiz = (adx * adx + adz * adz).sqrt().max(0.1);
                        let speed = 2.05;
                        let flight_t = horiz / speed;
                        // Gravity compensation: 0.5 * g * t^2 (arrow g ~ 0.05 blocks/tick^2)
                        let ady = (aim[1] - eye[1]) + 0.025 * flight_t * flight_t * 1.15;
                        let len = (adx * adx + ady * ady + adz * adz).sqrt().max(0.01);
                        let seq = state.next_proj_seq;
                        state.next_proj_seq = state.next_proj_seq.wrapping_add(1);
                        let ptag = format!("bw_ar_{seq}");
                        let arrow_cmd = format!(
                            "execute in {ARENA_LEVEL} run summon minecraft:arrow {:.2} {:.2} {:.2} {{Tags:[\"bw_ar\",\"{ptag}\"],Motion:[{:.3},{:.3},{:.3}],damage:2.2d,pickup:0b,life:1100s}}",
                            eye[0] + adx / len * 0.9,
                            eye[1],
                            eye[2] + adz / len * 0.9,
                            adx / len * speed,
                            ady / len * speed,
                            adz / len * speed,
                        );
                        // Summon & capture exact entity_id synchronously via `entity_join_level` buffer!
                        crate::clear_arena_join_buffer();
                        if host.commands().run_command(&arrow_cmd) {
                            if let Some(eid) = crate::take_last_arena_join_id("minecraft:arrow") {
                                state.projectile_owner.insert(eid, (Attacker::Bot(idx), state.tick));
                            } else {
                                state.pending_arrow_spawns.push((ptag, Attacker::Bot(idx), state.tick));
                                resolve_pending_projectiles(host, state);
                            }
                        }
                        if let Some(lvl) = level_opt {
                            let _ = lvl.play_sound(
                                host,
                                "minecraft:entity.arrow.shoot",
                                eye,
                                SoundSource::Players,
                                0.7,
                                1.0,
                            );
                        }
                        // Swap back to sword visually
                        let (sword, _, _, _) = bot_gear_ids(tier, state.bots[idx].armor_tier);
                        let ench_s = if sharp > 0 {
                            format!("[minecraft:unbreakable={{}},minecraft:enchantments={{\"minecraft:sharpness\":{sharp}}}]")
                        } else {
                            "[minecraft:unbreakable={}]".to_string()
                        };
                        set_bot_mainhand(host, state, idx, sword, &ench_s);
                    }
                    continue;
                }
            }
        }
        state.bots[idx].bow_windup_ticks = 0;

        // Melee combat (with Knockback Stick near void/bridge edge!)
        let mut fighting_close = false;
        if let Some(ref enemy) = target_enemy {
            let epos = enemy.pos();
            if dist <= 3.1 && (epos[1] - cur[1]).abs() <= 2.3 {
                state.bots[idx].wall_break_ticks = 0;
                state.bots[idx].wall_target = None;
                if state.bots[idx].attack_cooldown == 0 {
                    state.bots[idx].attack_cooldown = 18;
                    state.bots[idx].hit_count += 1;
                    let is_crit = state.bots[idx].hit_count % 3 == 0;
                    // Use Knockback Stick if enemy stands near a void drop!
                    let ecell = [epos[0].floor() as i32, epos[1].floor() as i32, epos[2].floor() as i32];
                    let near_void_edge = [[1, 0], [-1, 0], [0, 1], [0, -1]]
                        .iter()
                        .any(|&[ox, oz]| !has_ground(state, [ecell[0] + ox * 2, ecell[1], ecell[2] + oz * 2]));
                    let use_kb = state.bots[idx].has_kb_stick && near_void_edge;
                    let (dmg, kb_str, kb_y) = if use_kb {
                        set_bot_mainhand(
                            host,
                            state,
                            idx,
                            "minecraft:stick",
                            "[minecraft:unbreakable={},minecraft:enchantments={\"minecraft:knockback\":1}]",
                        );
                        (1.5, 0.95, 0.42)
                    } else {
                        let (sword, _, _, _) = bot_gear_ids(tier, state.bots[idx].armor_tier);
                        let ench_s = if sharp > 0 {
                            format!("[minecraft:unbreakable={{}},minecraft:enchantments={{\"minecraft:sharpness\":{sharp}}}]")
                        } else {
                            "[minecraft:unbreakable={}]".to_string()
                        };
                        set_bot_mainhand(host, state, idx, sword, &ench_s);
                        (if is_crit { base_dmg * 1.35 } else { base_dmg }, 0.38, if is_crit { 0.34 } else { 0.25 })
                    };

                    match enemy {
                        BotTarget::Human(huuid, _) => {
                            let aeid = state.bots[idx].entity_id;
                            state.deferred_host_actions.push(DeferredHostAction::HurtPlayer {
                                victim: *huuid,
                                attacker_tag: tag.clone(),
                                attacker_entity_id: aeid,
                                attacker_pos: cur,
                                dmg,
                                is_crit,
                                kb_strength: kb_str,
                                kb_y,
                            });
                        }
                        BotTarget::Bot(tidx, tpos, ttag) => {
                            let teid = state.bots.get(*tidx).and_then(|b| b.entity_id);
                            state.deferred_host_actions.push(DeferredHostAction::DamageBot {
                                attacker_tag: tag.clone(),
                                target_tag: ttag.clone(),
                                target_entity_id: teid,
                                attacker_idx: idx,
                                target_idx: *tidx,
                                attacker_pos: cur,
                                target_pos: *tpos,
                                dmg,
                                kb_strength: kb_str,
                                kb_y,
                            });
                        }
                    }
                    state.bots[idx].strafe_sign = -state.bots[idx].strafe_sign;
                }
                if dist <= 2.4 {
                    fighting_close = true;
                }
            }
        }
        if fighting_close {
            state.bots[idx].stalled_ticks = 0;
            state.bots[idx].path.clear();
            state.bots[idx].wall_break_ticks = 0;
            state.bots[idx].wall_target = None;
            state.bots[idx].fallback_dir = 255;
            state.bots[idx].fallback_steps = 0;
            let perp_x = if dist > 0.1 { -dz / dist } else { 1.0 };
            let perp_z = if dist > 0.1 { dx / dist } else { 0.0 };
            let ssign = state.bots[idx].strafe_sign;
            let sx = cur[0] + perp_x * 0.45 * ssign;
            let sz = cur[2] + perp_z * 0.45 * ssign;
            let scell = [sx.floor() as i32, cur[1].floor() as i32, sz.floor() as i32];
            let (tx, tz) = if headroom_ok(state, scell) && has_ground(state, scell) {
                (sx, sz)
            } else {
                (cur[0], cur[2])
            };
            let _ = host.commands().run_command(&format!(
                "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run tp @e[tag={tag},limit=1,distance=..{radius}] {:.2} {:.2} {:.2} {:.1} 0",
                origin[0], origin[1], origin[2], tx, cur[1], tz, yaw
            ));
            state.bots[idx].pos = [tx, cur[1], tz];
            continue;
        }

        // Bed mining WITH 3D LOS check (NO mining through Obsidian/End Stone/Wool defenses!)
        if let Some(bt) = target_bed_team {
            if actively_mining_bed {
                let bed_blocks = state.map_config.team(bt).map(|c| c.bed_blocks()).unwrap_or([[0, 0, 0]; 2]);
                let eye = [cur[0], cur[1] + 1.5, cur[2]];
                let aim = [bed_blocks[0][0] as f64 + 0.5, bed_blocks[0][1] as f64 + 0.4, bed_blocks[0][2] as f64 + 0.5];
                if let Some(blocker) = first_solid_along_ray(state, eye, aim, Some(bed_blocks[0]), Some(bed_blocks[1])) {
                    state.bots[idx].bed_mine_ticks = 0;
                    if state.placed_blocks.contains(&blocker) {
                        mine_player_block(host, level_opt, state, idx, blocker);
                        continue;
                    }
                } else {
                    let haste = state.team_state(team).upgrades.haste;
                    let req = match haste {
                        0 => 84u32,
                        1 => 66u32,
                        _ => 54u32,
                    };
                    state.bots[idx].stalled_ticks = 0;
                    state.bots[idx].bed_mine_ticks += 6;
                    if state.tick.saturating_sub(state.bots[idx].last_warn_tick) >= 40 {
                        state.bots[idx].last_warn_tick = state.tick;
                        warn_players.push((bt, name.clone()));
                    }
                    if state.bots[idx].bed_mine_ticks >= req {
                        state.bots[idx].bed_mine_ticks = 0;
                        bed_breaks.push((bt, name.clone()));
                    }
                    continue;
                }
            }
        }

        // Phase-1 Bridge Egg deployment when aiming across a wide void gap!
        if state.bots[idx].bridge_eggs > 0
            && state.bots[idx].egg_cooldown == 0
            && dist >= 10.0
            && dist <= 28.0
            && (goal_f[1] - cur[1]).abs() <= 4.0
        {
            let ahead_x = (cur[0] + dx / dist * 2.5).floor() as i32;
            let ahead_z = (cur[2] + dz / dist * 2.5).floor() as i32;
            let ahead_ground = has_ground(state, [ahead_x, cur[1].floor() as i32, ahead_z]);
            if !ahead_ground {
                let dir = [dx / dist, ((goal_f[1] - cur[1]) / dist).clamp(-0.1, 0.2), dz / dist];
                if spawn_bridge_egg_at(host, state, team, cur, dir) {
                    state.bots[idx].bridge_eggs -= 1;
                    state.bots[idx].egg_cooldown = 120;
                    state.bots[idx].path.clear();
                    continue;
                }
            }
        }

        // Invalidate cached path if bot diverged > 2.5 blocks (e.g. knocked back!).
        if let Some(&first) = state.bots[idx].path.front() {
            let fpos = [first[0] as f64 + 0.5, first[1] as f64, first[2] as f64 + 0.5];
            if dist2_xz(cur, fpos) > 2.5 * 2.5 || (cur[1] - fpos[1]).abs() > 2.5 {
                state.bots[idx].path.clear();
                state.bots[idx].path_cooldown = 0;
            }
        }

        let goal_cell = [goal_f[0].floor() as i32, goal_f[1].floor() as i32, goal_f[2].floor() as i32];
        // Allow bridging across void even when `wool_stock == 0` (charges 0.25 XP per wool block placed!).
        let can_bridge = true;
        if state.bots[idx].path.is_empty() && state.bots[idx].path_cooldown == 0 {
            let new_path = find_path_3d(state, start_cell, goal_cell, idx, can_bridge);
            if new_path.is_empty() {
                state.bots[idx].stuck_ticks = state.bots[idx].stuck_ticks.saturating_add(12).min(90);
                state.bots[idx].path_cooldown = 36 + state.bots[idx].stuck_ticks;
            } else {
                state.bots[idx].path = new_path;
                state.bots[idx].path_cooldown = 36;
            }
        } else if state.bots[idx].path_cooldown == 0 {
            let new_path = find_path_3d(state, start_cell, goal_cell, idx, can_bridge);
            if !new_path.is_empty() {
                state.bots[idx].path = new_path;
            }
            state.bots[idx].path_cooldown = 36;
        }

        let next_opt = state.bots[idx].path.front().copied();
        if let Some(next_cell) = next_opt {
            // Re-check step-up ceiling & blocker dynamically!
            if next_cell[1] > start_cell[1] && !passable(state, [start_cell[0], start_cell[1] + 2, start_cell[2]]) {
                let ceil_cell = [start_cell[0], start_cell[1] + 2, start_cell[2]];
                if state.placed_blocks.contains(&ceil_cell) {
                    mine_player_block(host, level_opt, state, idx, ceil_cell);
                    continue;
                }
                state.bots[idx].path.clear();
                state.bots[idx].stuck_ticks = state.bots[idx].stuck_ticks.saturating_add(12).min(90);
                state.bots[idx].path_cooldown = 24 + state.bots[idx].stuck_ticks;
                continue;
            }
            if !headroom_ok(state, next_cell) {
                let head_cell = [next_cell[0], next_cell[1] + 1, next_cell[2]];
                let blocker = if state.placed_blocks.contains(&next_cell) {
                    Some(next_cell)
                } else if state.placed_blocks.contains(&head_cell) {
                    Some(head_cell)
                } else {
                    None
                };
                if let Some(bp) = blocker {
                    mine_player_block(host, level_opt, state, idx, bp);
                    continue;
                }
                state.bots[idx].path.clear();
                state.bots[idx].stuck_ticks = state.bots[idx].stuck_ticks.saturating_add(12).min(90);
                state.bots[idx].path_cooldown = 24 + state.bots[idx].stuck_ticks;
                continue;
            }
            state.bots[idx].wall_break_ticks = 0;
            state.bots[idx].wall_target = None;
            state.bots[idx].fallback_dir = 255;
            state.bots[idx].fallback_steps = 0;

            let below = [next_cell[0], next_cell[1] - 1, next_cell[2]];
            let below2 = [next_cell[0], next_cell[1] - 2, next_cell[2]];
            if !state.is_solid(below) && !state.is_solid(below2) {
                if is_protected_build_cell(state, below) {
                    state.bots[idx].path.clear();
                    state.bots[idx].path_cooldown = 24;
                    continue;
                }
                if state.bots[idx].wool_stock > 0 {
                    state.bots[idx].wool_stock -= 1;
                } else {
                    // Void wool still deducts exact unit price (4 XP / 16 wool = 0.25 XP/block)!
                    state.bots[idx].xp = (state.bots[idx].xp - 0.25).max(-8.0);
                }
                state.building_world = true;
                set_block(host, ARENA_LEVEL, below, team.wool_block());
                state.building_world = false;
                state.placed_blocks.insert(below);
            }

            state.bots[idx].path.pop_front();
            state.bots[idx].stuck_ticks = 0;

            let tx = next_cell[0] as f64 + 0.5;
            let tz = next_cell[2] as f64 + 0.5;
            // For safe ledge drops >= 2 blocks, step horizontally off the edge so vanilla gravity drops cleanly!
            let is_drop = next_cell[1] <= start_cell[1] - 2;
            let ty = if is_drop {
                cur[1].max(start_cell[1] as f64)
            } else {
                next_cell[1] as f64
            };
            if is_drop {
                state.bots[idx].path.clear();
                state.bots[idx].path_cooldown = 0;
            }
            let step_yaw = (-(tx - cur[0])).atan2(tz - cur[2]).to_degrees();
            let _ = host.commands().run_command(&format!(
                "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run tp @e[tag={tag},limit=1,distance=..{radius}] {:.2} {:.2} {:.2} {:.1} 0",
                origin[0], origin[1], origin[2], tx, ty, tz, step_yaw
            ));
            state.bots[idx].pos = [tx, ty, tz];
        } else {
            // Ultimate fallback: only when A* genuinely failed (`stuck_ticks >= 12`) or mid-walk,
            // pick ONE coherent direction and walk 4 straight steps (never spin/reverse every 0.3s!).
            let arrived = dist <= 2.2 && (goal_f[1] - cur[1]).abs() <= 1.5;
            let should_wander = !arrived
                && (state.bots[idx].fallback_steps > 0 || state.bots[idx].stuck_ticks >= 12);
            if arrived {
                state.bots[idx].fallback_dir = 255;
                state.bots[idx].fallback_steps = 0;
                state.bots[idx].stalled_ticks = 0;
            }
            // Last-resort suicide: if own bed is still alive and bot has been completely stuck >= 8s (160 ticks),
            // respawn cleanly at home base (unattributed suicide burns XP/diamonds per v0.3.0 rule!).
            if !arrived && state.team_state(team).bed_alive && state.bots[idx].stalled_ticks >= 160 {
                state.bots[idx].stalled_ticks = 0;
                state.bots[idx].fallback_dir = 255;
                state.bots[idx].fallback_steps = 0;
                state.deferred_host_actions.push(DeferredHostAction::RunCommand(format!(
                    "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run kill @e[tag={tag},distance=..{radius}]",
                    origin[0], origin[1], origin[2]
                )));
                to_die.push((idx, cur, true));
                continue;
            }
            let preferred_dir = if should_wander {
                if state.bots[idx].fallback_steps > 0 && state.bots[idx].fallback_dir < 4 {
                    state.bots[idx].fallback_dir
                } else {
                    let seed = state
                        .tick
                        .wrapping_mul(17)
                        ^ (idx as u64).wrapping_mul(29)
                        ^ ((start_cell[0].wrapping_mul(7) ^ start_cell[2].wrapping_mul(13)) as u64);
                    let d = (seed % 4) as u8;
                    state.bots[idx].fallback_dir = d;
                    state.bots[idx].fallback_steps = 4;
                    d
                }
            } else {
                255
            };
            let fallback = if should_wander && preferred_dir < 4 {
                pick_fallback_walk_step(state, start_cell, preferred_dir as usize)
            } else {
                None
            };
            if let Some((fb_cell, chosen_dir, is_drop)) = fallback {
                let tx = fb_cell[0] as f64 + 0.5;
                let tz = fb_cell[2] as f64 + 0.5;
                let ty = if is_drop {
                    cur[1].max(start_cell[1] as f64)
                } else {
                    fb_cell[1] as f64
                };
                let step_yaw = (-(tx - cur[0])).atan2(tz - cur[2]).to_degrees();
                let _ = host.commands().run_command(&format!(
                    "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run tp @e[tag={tag},limit=1,distance=..{radius}] {:.2} {:.2} {:.2} {:.1} 0",
                    origin[0], origin[1], origin[2], tx, ty, tz, step_yaw
                ));
                state.bots[idx].pos = [tx, ty, tz];
                state.bots[idx].fallback_dir = chosen_dir;
                state.bots[idx].fallback_steps = state.bots[idx].fallback_steps.saturating_sub(1);
                if state.bots[idx].fallback_steps == 0 {
                    // Finished 4-step wander: immediately retry real A* from the new spot!
                    state.bots[idx].fallback_dir = 255;
                    state.bots[idx].path_cooldown = 0;
                    state.bots[idx].stuck_ticks = 0;
                } else {
                    // Keep `path_cooldown` above 0 while finishing the straight walk so A* doesn't interrupt step 2..4.
                    state.bots[idx].path_cooldown = state.bots[idx].path_cooldown.max(6);
                }
            } else {
                state.bots[idx].fallback_dir = 255;
                state.bots[idx].fallback_steps = 0;
                let _ = host.commands().run_command(&format!(
                    "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run tp @e[tag={tag},limit=1,distance=..{radius}] {:.2} {:.2} {:.2} {:.1} 0",
                    origin[0], origin[1], origin[2], cur[0], cur[1], cur[2], yaw
                ));
            }
        }
    }

    for (idx, pos, is_void) in to_die {
        handle_bot_death(host, state, idx, pos, is_void, None);
        if state.phase != GamePhase::Running {
            return;
        }
    }
    for (bt, bname) in warn_players {
        for (uuid, bp) in &state.players {
            if bp.team == bt && !bp.eliminated {
                if let Some(p) = host.player(*uuid) {
                    let _ = p.action_bar(host, keys::bold(format!("⚠ 你的床正在被 {bname} 攻击！"), "red"));
                    let _ = p.play_sound(host, "minecraft:block.note_block.pling", SoundSource::Players, 0.9, 0.6);
                }
            }
        }
    }
    for (bt, bname) in bed_breaks {
        // Single unified broadcast handled inside `break_team_bed`!
        let _ = break_team_bed(host, state, bt, None, Some(&bname));
    }
}

fn mine_player_block(
    host: &mut dyn ServerHost,
    level: Option<mod_api::LevelRef>,
    state: &mut ModState,
    idx: usize,
    bp: [i32; 3],
) {
    if state.bots[idx].wall_target != Some(bp) {
        state.bots[idx].wall_target = Some(bp);
        state.bots[idx].wall_break_ticks = 0;
    }
    state.bots[idx].stalled_ticks = 0;
    let (req_ticks, tool_opt) = break_ticks_for_block(host, level, state, &state.bots[idx], bp);
    if let Some(tid) = tool_opt {
        set_bot_mainhand(host, state, idx, tid, "[minecraft:unbreakable={}]");
    }
    state.bots[idx].wall_break_ticks += 6;
    if state.bots[idx].wall_break_ticks >= req_ticks {
        state.bots[idx].wall_break_ticks = 0;
        state.bots[idx].wall_target = None;
        state.placed_blocks.remove(&bp);
        state.building_world = true;
        set_block(host, ARENA_LEVEL, bp, "minecraft:air");
        state.building_world = false;
        let _ = host.commands().run_command(&format!(
            "execute in {ARENA_LEVEL} positioned {} {} {} run playsound minecraft:block.stone.break block @a ~ ~ ~ 0.7 1.0",
            bp[0], bp[1], bp[2]
        ));
    }
}

/// Ultimate unstuck fallback: walks in `preferred_dir` clockwise order (`straight`, `right`, `left`, `back`)
/// across safe walkable tiles (flat, ±1, or safe 2..=10 ledge drop). Never steps straight into the void.
fn pick_fallback_walk_step(
    state: &ModState,
    start: [i32; 3],
    preferred_dir: usize,
) -> Option<([i32; 3], u8, bool)> {
    // Clockwise order: East, South, West, North so +1=right, +3=left, +2=reverse (last resort!).
    let base_dirs = [[1i32, 0], [0, 1], [-1, 0], [0, -1]];
    let order = [
        preferred_dir % 4,
        (preferred_dir + 1) % 4,
        (preferred_dir + 3) % 4,
        (preferred_dir + 2) % 4,
    ];
    let min_x = state.map_config.build_bounds.min[0] - 8;
    let max_x = state.map_config.build_bounds.max[0] + 8;
    let min_z = state.map_config.build_bounds.min[2] - 8;
    let max_z = state.map_config.build_bounds.max[2] + 8;
    let min_y = state.map_config.void_y as i32 + 2;
    let max_y = state.map_config.build_bounds.max[1].max(state.map_config.center[1] + 24);

    // Pass 1: flat / gentle ±1 step onto solid ground
    for d_idx in order {
        let [dx, dz] = base_dirs[d_idx];
        let nx = start[0] + dx;
        let nz = start[2] + dz;
        if nx < min_x || nx > max_x || nz < min_z || nz > max_z {
            continue;
        }
        let flat = [nx, start[1], nz];
        if flat[1] >= min_y && headroom_ok(state, flat) && has_ground(state, flat) {
            return Some((flat, d_idx as u8, false));
        }
        let up = [nx, start[1] + 1, nz];
        if up[1] <= max_y
            && passable(state, [start[0], start[1] + 2, start[2]])
            && headroom_ok(state, up)
            && has_ground(state, up)
        {
            return Some((up, d_idx as u8, false));
        }
        let down1 = [nx, start[1] - 1, nz];
        if down1[1] >= min_y && headroom_ok(state, flat) && headroom_ok(state, down1) && has_ground(state, down1) {
            return Some((down1, d_idx as u8, false));
        }
    }

    // Pass 2: safe ledge drop (2..=10 blocks down onto real solid ground, clear column)
    for d_idx in order {
        let [dx, dz] = base_dirs[d_idx];
        let nx = start[0] + dx;
        let nz = start[2] + dz;
        if nx < min_x || nx > max_x || nz < min_z || nz > max_z {
            continue;
        }
        let flat = [nx, start[1], nz];
        if !headroom_ok(state, flat) {
            continue;
        }
        for drop in 2i32..=10 {
            let down = [nx, start[1] - drop, nz];
            if down[1] < min_y || !passable(state, down) {
                break;
            }
            if headroom_ok(state, down) && has_ground(state, down) {
                return Some((down, d_idx as u8, true));
            }
        }
    }
    None
}

fn dist2_xz(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    dx * dx + dz * dz
}
