//! `/galaxyproline ragdoll ...` 命令。
//!
//! 对应 Fabric 主模组的 `/nebm ragdoll ...`（主模组里还挂着 `corpse`、调参、
//! 调试一类的子命令，这里**不抄**：那些是给作者自己调试用的，玩家用不到）。
//!
//! | 用法 | 作用 | 权限 |
//! |---|---|---|
//! | `/galaxyproline ragdoll` | 生成一具**自己的**布娃娃 | 谁都能 |
//! | `/galaxyproline ragdoll info [id]` | 打印这具尸体身上的东西 | 谁都能 |
//! | `/galaxyproline ragdoll list` | 列出本世界全部布娃娃的 id | 谁都能 |
//! | `/galaxyproline ragdoll delete [id]` | 删掉一具（不给 id 就删最近的那具） | 谁都能 |
//! | `/galaxyproline ragdoll grab` | **抓住**面前的那具（等于长按右键） | 谁都能 |
//! | `/galaxyproline ragdoll release` | **放下**手里抓着的 | 谁都能 |
//! | `/galaxyproline ragdoll clear` | 删掉本世界全部布娃娃 | 管理员 |
//! | `/galaxyproline ragdoll policy` | 看当前交互策略 | 管理员 |
//! | `/galaxyproline ragdoll policy allow\|deny` | 布娃娃的交互策略（**永久**） | 管理员 |
//!
//! 交互策略在 Fabric 版是"临时放开（调试用）"，这里按用户要求做成永久策略：
//! 改了就一直有效，直到再改一次。

use mod_api::{
    Command, CommandArgumentValue, CommandSource, DimensionKey, Flow, LevelRef,
    RegisterCommandsEvent, RunModCommandEvent, ServerHost, Text,
};

use super::server;

/// 命令的根：后面接子命令。
const ROOT: &str = "galaxyproline";
/// 布娃娃子命令的根。
const RAGDOLL: &str = "ragdoll";

/// 注册命令。
pub fn register(_host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
    // 谁都能用的。
    event.commands.push(Command::new("galaxyproline ragdoll"));
    event.commands.push(Command::new("galaxyproline ragdoll info [id:word]"));
    event.commands.push(Command::new("galaxyproline ragdoll list"));
    event.commands.push(Command::new("galaxyproline ragdoll delete [id:word]"));
    event.commands.push(Command::new("galaxyproline ragdoll grab"));
    event.commands.push(Command::new("galaxyproline ragdoll release"));
    // 动全局的：管理员（level 2，与 Fabric 主模组的中级权限一致）。
    event.commands.push(Command::op("galaxyproline ragdoll clear", 2));
    event.commands.push(Command::op("galaxyproline ragdoll policy", 2));
    event.commands.push(Command::op("galaxyproline ragdoll policy allow", 2));
    event.commands.push(Command::op("galaxyproline ragdoll policy deny", 2));
}

/// 执行命令。
///
/// 返回 [`Flow::Cancel`] 表示"这条命令我处理了"，不要再往下传。
pub fn run(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let literals: Vec<&str> = event
        .command
        .literals
        .iter()
        .map(String::as_str)
        .collect();
    if literals.len() < 2 || literals[0] != ROOT || literals[1] != RAGDOLL {
        return Flow::Continue;
    }

    // `/galaxyproline ragdoll`：生成一具**自己的**布娃娃。
    //
    // 这一条要玩家本人——位置、朝向、装备、皮肤都在他身上。
    let Some(sub) = literals.get(2).copied() else {
        let Some(player) = player_of(event.source) else {
            feedback(host, "这条命令要由玩家执行。");
            return Flow::Cancel;
        };
        match server::spawn_for(host, player.entity().id()) {
            Ok(id) => feedback(host, &format!("已生成布娃娃 {id}")),
            Err(server::SpawnError::Full) => {
                feedback(host, "生成失败：这个世界的布娃娃已经满了。")
            }
            Err(server::SpawnError::NoEntity) => feedback(
                host,
                "生成失败：你现在没有实体（是不是正躺在死亡界面里？）。",
            ),
        }
        return Flow::Cancel;
    };

    // 其余子命令只需要"世界"：从**命令自己的维度**里找，不依赖执行者有没有
    // 实体——玩家躺在死亡界面时也能用（那正是最想查尸体的时候）。
    let Some(level) = level_of(host, event.command.dimension) else {
        feedback(host, "找不到你所在的世界。");
        return Flow::Cancel;
    };

    match sub {
        // 打印这具尸体身上的东西。
        "info" => {
            let Some(id) = target_id(event, level) else {
                feedback(host, "附近没有布娃娃。");
                return Flow::Cancel;
            };
            let Some(equipment) = server::equipment_of_id(level, &id) else {
                feedback(host, &format!("没有这具布娃娃：{id}"));
                return Flow::Cancel;
            };
            let mut lines = vec![format!("布娃娃 {id}")];
            let items = equipment.items();
            if items.is_empty() {
                lines.push("身上没有任何东西。".to_owned());
            } else {
                for (slot, item) in items {
                    lines.push(format!("  {slot}：{} ×{}", item.id, item.count));
                }
            }
            for line in lines {
                feedback(host, &line);
            }
        }
        // 列出本世界全部布娃娃。
        "list" => {
            let ids = server::list(level);
            if ids.is_empty() {
                feedback(host, "这个世界还没有布娃娃。");
            } else {
                feedback(host, &format!("本世界共 {} 具：", ids.len()));
                for id in ids {
                    feedback(host, &format!("  {id}"));
                }
            }
        }
        // 删掉一具。
        "delete" => {
            let Some(id) = target_id(event, level) else {
                feedback(host, "附近没有布娃娃可删。");
                return Flow::Cancel;
            };
            if server::delete(host, level, &id) {
                feedback(host, &format!("已删除 {id}"));
            } else {
                feedback(host, &format!("没有这具布娃娃：{id}"));
            }
        }
        // 清空本世界。
        "clear" => {
            let removed = server::clear_level(host, level);
            feedback(host, &format!("已回收 {removed} 具布娃娃"));
        }
        // 抓住面前的那具布娃娃（等价于长按右键）。
        "grab" => {
            let Some(player) = player_of(event.source) else {
                feedback(host, "这条命令要由玩家执行。");
                return Flow::Cancel;
            };
            match server::try_grab(host, player) {
                server::GrabOutcome::Grabbed(id) => {
                    feedback(host, &format!("抓住了 {id}"));
                }
                server::GrabOutcome::Refused => feedback(
                    host,
                    "没抓住：要空手、看着布娃娃、距离够近，而且交互策略要允许。",
                ),
                server::GrabOutcome::Deferred => {
                    feedback(host, "抓住请求已提交（下一个 tick 生效）。");
                }
            }
        }
        // 放下手里抓着的布娃娃。
        "release" => {
            let Some(player) = player_of(event.source) else {
                feedback(host, "这条命令要由玩家执行。");
                return Flow::Cancel;
            };
            match server::release(host, player) {
                server::ReleaseOutcome::Released(count) if count > 0 => {
                    feedback(host, &format!("放下了 {count} 具布娃娃"));
                }
                server::ReleaseOutcome::Released(_) => feedback(host, "你手里没有布娃娃。"),
                server::ReleaseOutcome::Deferred => {
                    feedback(host, "放下请求已提交（下一个 tick 生效）。");
                }
            }
        }
        // 交互策略（永久）。
        "policy" => match literals.get(3).copied() {
            Some("allow") => {
                server::set_policy(level, true);
                feedback(host, "布娃娃交互策略：允许。");
            }
            Some("deny") => {
                server::set_policy(level, false);
                feedback(host, "布娃娃交互策略：禁止。");
            }
            _ => feedback(
                host,
                &format!(
                    "当前策略：{}（allow / deny）",
                    if server::policy(level) { "允许" } else { "禁止" }
                ),
            ),
        },
        _ => return Flow::Continue,
    }
    Flow::Cancel
}

/// 命令的来源是不是玩家？是的话给出玩家句柄。
fn player_of(source: &CommandSource) -> Option<mod_api::PlayerRef> {
    match source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    }
}

/// 命令所在维度的世界。
///
/// 命令自己带着维度（`execute in` 之后的那个），所以**不需要执行者有实体**：
/// 玩家躺在死亡界面里也能列出、删除布娃娃。
fn level_of(host: &mut dyn ServerHost, dimension: DimensionKey) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.dimension() == dimension)
}

/// 要操作的那具布娃娃：给了 id 就用它，没给就取离执行位置最近的那具。
///
/// 位置取命令的执行位置（玩家的命令就是玩家所在的位置），玩家死了也还在。
fn target_id(event: &RunModCommandEvent<'_>, level: LevelRef) -> Option<String> {
    match event.command.argument("id") {
        Some(CommandArgumentValue::String(id)) => Some(id.clone()),
        _ => nearest_id(level, event.command.position),
    }
}

/// 离执行位置最近的那具布娃娃。
///
/// `info` 与 `delete`（不给 id 时）都用它：玩家看着自己的尸体就能问"这人身上
/// 有什么"、就能把它删掉。
fn nearest_id(level: LevelRef, position: [f64; 3]) -> Option<String> {
    let mut best: Option<(f64, String)> = None;
    for (id, root) in server::positions(level) {
        let dx = root[0] - position[0];
        let dy = root[1] - position[1];
        let dz = root[2] - position[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        if best.as_ref().is_none_or(|(best, _)| distance < *best) {
            best = Some((distance, id));
        }
    }
    best.map(|(_, id)| id)
}

/// 给命令的来源回一句话。
fn feedback(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line.to_owned()));
}
