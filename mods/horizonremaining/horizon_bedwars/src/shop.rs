//! Chest GUI menus: Hub selector, Map selector, Team selector, XP Item Shop, and Diamond Team Upgrades.
use crate::game::{give_armor_set, make_sword_for_team, refresh_team_gear};
use crate::keys;
use crate::model::{GamePhase, MenuKind, ModState, OpenMenu, PlayerZone, ShopTab};
use mod_api::{ItemStack, MenuReplace, PlayerRef, ServerHost, SoundSource, Text};

fn player_xp(host: &dyn ServerHost, player: PlayerRef) -> i32 {
    player.experience(host).map(|e| e.level).unwrap_or(0).max(0)
}

fn consume_xp(host: &mut dyn ServerHost, player: PlayerRef, amount: u32) -> bool {
    let cur = player_xp(host, player);
    if cur < amount as i32 {
        return false;
    }
    player.set_experience_levels(host, cur - amount as i32)
}

fn refund_xp(host: &mut dyn ServerHost, player: PlayerRef, amount: u32) {
    if amount > 0 {
        let cur = player_xp(host, player);
        let _ = player.set_experience_levels(host, cur.saturating_add(amount as i32));
    }
}

fn count_item(host: &dyn ServerHost, player: PlayerRef, item_id: &str) -> u32 {
    let Some(slots) = player.inventory_slots(host) else {
        return 0;
    };
    let mut total = 0u32;
    for (_, stack) in slots {
        if stack.item().id(host) == item_id {
            total = total.saturating_add(stack.count());
        }
    }
    total
}

fn consume_item(host: &mut dyn ServerHost, player: PlayerRef, item_id: &str, amount: u32) -> bool {
    if count_item(host, player, item_id) < amount {
        return false;
    }
    let Some(slots) = player.inventory_slots(host) else {
        return false;
    };
    let mut remain = amount;
    let mut backups: Vec<(u32, ItemStack)> = Vec::new();
    for (slot, mut stack) in slots {
        if remain == 0 {
            break;
        }
        if stack.item().id(host) != item_id {
            continue;
        }
        let orig = stack.clone();
        let c = stack.count();
        let ok = if c <= remain {
            remain -= c;
            player.set_inventory_slot(host, slot, None).is_ok()
        } else {
            let _ = stack.set_count(c - remain);
            remain = 0;
            player.set_inventory_slot(host, slot, Some(stack)).is_ok()
        };
        if !ok {
            for (bs, bst) in backups {
                let _ = player.set_inventory_slot(host, bs, Some(bst));
            }
            return false;
        }
        backups.push((slot, orig));
    }
    if remain > 0 {
        for (bs, bst) in backups {
            let _ = player.set_inventory_slot(host, bs, Some(bst));
        }
        return false;
    }
    true
}

fn has_inventory_space_for(
    host: &dyn ServerHost,
    player: PlayerRef,
    item_id: &str,
    count: u32,
    custom_tag: Option<&str>,
) -> bool {
    let Some(slots) = player.inventory_slots(host) else {
        return false;
    };
    let mut occupied = std::collections::HashSet::new();
    let max_stack = if matches!(
        item_id,
        "minecraft:wooden_sword"
            | "minecraft:stone_sword"
            | "minecraft:iron_sword"
            | "minecraft:diamond_sword"
            | "minecraft:netherite_sword"
            | "minecraft:wooden_pickaxe"
            | "minecraft:stone_pickaxe"
            | "minecraft:iron_pickaxe"
            | "minecraft:diamond_pickaxe"
            | "minecraft:netherite_pickaxe"
            | "minecraft:wooden_axe"
            | "minecraft:stone_axe"
            | "minecraft:iron_axe"
            | "minecraft:diamond_axe"
            | "minecraft:netherite_axe"
            | "minecraft:shears"
            | "minecraft:bow"
            | "minecraft:water_bucket"
            | "minecraft:stick"
            | "minecraft:blaze_rod"
    ) {
        1u32
    } else if matches!(item_id, "minecraft:egg" | "minecraft:ender_pearl") {
        16u32
    } else {
        64u32
    };
    let mut avail_merge = 0u32;
    for (slot, stack) in slots {
        if slot < 36 {
            occupied.insert(slot);
            if max_stack > 1 && stack.item().id(host) == item_id {
                let compatible = match custom_tag {
                    None => stack.components().is_none(),
                    Some(tag) => keys::has_custom_tag(host, &stack, tag),
                };
                if compatible {
                    avail_merge = avail_merge.saturating_add(max_stack.saturating_sub(stack.count()));
                }
            }
        }
    }
    if occupied.len() < 36 {
        return true;
    }
    avail_merge >= count
}

fn give_or_notify(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) -> bool {
    match player.give_stack(host, stack) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("horizon_bedwars: give_stack failed: {e:?}");
            let _ = player.tell(host, keys::colored("背包已满，无法发放物品！", "red"));
            false
        }
    }
}

fn play_buy_ok(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.play_sound(host, "minecraft:entity.experience_orb.pickup", SoundSource::Players, 0.8, 1.3);
}

fn play_buy_fail(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.play_sound(host, "minecraft:block.note_block.bass", SoundSource::Players, 0.8, 0.7);
}

fn fill_bg(host: &dyn ServerHost, items: &mut [Option<ItemStack>]) {
    let pane = keys::make_display_item(
        host,
        "minecraft:gray_stained_glass_pane",
        1,
        keys::plain(" "),
        &[],
    );
    for slot in items.iter_mut() {
        if slot.is_none() {
            *slot = pane.clone();
        }
    }
}

#[derive(Clone, Copy)]
struct ShopEntry {
    slot: usize,
    icon: &'static str,
    count: u32,
    title: &'static str,
    cost_xp: u32,
    action: ShopAction,
}

#[derive(Clone, Copy)]
enum ShopAction {
    TeamWool,
    TeamTerracotta,
    Give(&'static str),
    KnockbackStick,
    BridgeEgg,
    RescuePlatform,
    ReturnScroll,
    Sword(&'static str),
    Tool(&'static str),
    Armor(u8),
    Shears,
}

fn shop_entries(tab: ShopTab) -> &'static [ShopEntry] {
    // 1 铁 = 1 经验, 1 金 = 4 经验, 1 绿宝石 = 16 经验
    match tab {
        ShopTab::Blocks => &[
            ShopEntry { slot: 19, icon: "minecraft:white_wool", count: 16, title: "队伍羊毛 x16", cost_xp: 4, action: ShopAction::TeamWool },
            ShopEntry { slot: 20, icon: "minecraft:white_terracotta", count: 16, title: "队伍陶瓦 x16", cost_xp: 12, action: ShopAction::TeamTerracotta },
            ShopEntry { slot: 21, icon: "minecraft:glass", count: 4, title: "防爆玻璃 x4", cost_xp: 12, action: ShopAction::Give("minecraft:glass") },
            ShopEntry { slot: 22, icon: "minecraft:end_stone", count: 12, title: "末地石 x12", cost_xp: 24, action: ShopAction::Give("minecraft:end_stone") },
            ShopEntry { slot: 23, icon: "minecraft:oak_planks", count: 16, title: "橡木板 x16", cost_xp: 16, action: ShopAction::Give("minecraft:oak_planks") },
            ShopEntry { slot: 24, icon: "minecraft:ladder", count: 8, title: "梯子 x8", cost_xp: 4, action: ShopAction::Give("minecraft:ladder") },
            ShopEntry { slot: 25, icon: "minecraft:obsidian", count: 4, title: "黑曜石 x4", cost_xp: 64, action: ShopAction::Give("minecraft:obsidian") },
        ],
        ShopTab::Melee => &[
            ShopEntry { slot: 19, icon: "minecraft:stone_sword", count: 1, title: "石剑（额外发放）", cost_xp: 10, action: ShopAction::Sword("minecraft:stone_sword") },
            ShopEntry { slot: 20, icon: "minecraft:iron_sword", count: 1, title: "铁剑（额外发放）", cost_xp: 28, action: ShopAction::Sword("minecraft:iron_sword") },
            ShopEntry { slot: 21, icon: "minecraft:diamond_sword", count: 1, title: "钻石剑（额外发放）", cost_xp: 64, action: ShopAction::Sword("minecraft:diamond_sword") },
            ShopEntry { slot: 22, icon: "minecraft:netherite_sword", count: 1, title: "下界合金剑（额外发放）", cost_xp: 96, action: ShopAction::Sword("minecraft:netherite_sword") },
            ShopEntry { slot: 24, icon: "minecraft:stick", count: 1, title: "击退棒 (击退 I)", cost_xp: 20, action: ShopAction::KnockbackStick },
        ],
        ShopTab::Armor => &[
            ShopEntry { slot: 19, icon: "minecraft:chainmail_boots", count: 1, title: "永久锁链护甲", cost_xp: 40, action: ShopAction::Armor(1) },
            ShopEntry { slot: 21, icon: "minecraft:iron_boots", count: 1, title: "永久铁护甲", cost_xp: 48, action: ShopAction::Armor(2) },
            ShopEntry { slot: 23, icon: "minecraft:diamond_boots", count: 1, title: "永久钻石护甲", cost_xp: 96, action: ShopAction::Armor(3) },
            ShopEntry { slot: 25, icon: "minecraft:netherite_boots", count: 1, title: "永久下界合金护甲", cost_xp: 128, action: ShopAction::Armor(4) },
        ],
        ShopTab::Tools => &[
            // Standalone tools (death drops/disappears; no upgrade/downgrade tiering).
            ShopEntry { slot: 19, icon: "minecraft:wooden_pickaxe", count: 1, title: "木镐 (死亡掉落)", cost_xp: 10, action: ShopAction::Tool("minecraft:wooden_pickaxe") },
            ShopEntry { slot: 20, icon: "minecraft:stone_pickaxe", count: 1, title: "石镐 (死亡掉落)", cost_xp: 16, action: ShopAction::Tool("minecraft:stone_pickaxe") },
            ShopEntry { slot: 21, icon: "minecraft:iron_pickaxe", count: 1, title: "铁镐 (死亡掉落)", cost_xp: 24, action: ShopAction::Tool("minecraft:iron_pickaxe") },
            ShopEntry { slot: 22, icon: "minecraft:diamond_pickaxe", count: 1, title: "钻石镐 (死亡掉落)", cost_xp: 48, action: ShopAction::Tool("minecraft:diamond_pickaxe") },
            ShopEntry { slot: 23, icon: "minecraft:netherite_pickaxe", count: 1, title: "下界合金镐 (死亡掉落)", cost_xp: 72, action: ShopAction::Tool("minecraft:netherite_pickaxe") },
            ShopEntry { slot: 25, icon: "minecraft:shears", count: 1, title: "永久剪刀", cost_xp: 20, action: ShopAction::Shears },
            ShopEntry { slot: 28, icon: "minecraft:wooden_axe", count: 1, title: "木斧 (死亡掉落)", cost_xp: 10, action: ShopAction::Tool("minecraft:wooden_axe") },
            ShopEntry { slot: 29, icon: "minecraft:stone_axe", count: 1, title: "石斧 (死亡掉落)", cost_xp: 16, action: ShopAction::Tool("minecraft:stone_axe") },
            ShopEntry { slot: 30, icon: "minecraft:iron_axe", count: 1, title: "铁斧 (死亡掉落)", cost_xp: 24, action: ShopAction::Tool("minecraft:iron_axe") },
            ShopEntry { slot: 31, icon: "minecraft:diamond_axe", count: 1, title: "钻石斧 (死亡掉落)", cost_xp: 48, action: ShopAction::Tool("minecraft:diamond_axe") },
            ShopEntry { slot: 32, icon: "minecraft:netherite_axe", count: 1, title: "下界合金斧 (死亡掉落)", cost_xp: 72, action: ShopAction::Tool("minecraft:netherite_axe") },
        ],
        ShopTab::Ranged => &[
            ShopEntry { slot: 21, icon: "minecraft:bow", count: 1, title: "弓", cost_xp: 48, action: ShopAction::Give("minecraft:bow") },
            ShopEntry { slot: 23, icon: "minecraft:arrow", count: 8, title: "箭 x8", cost_xp: 8, action: ShopAction::Give("minecraft:arrow") },
        ],
        ShopTab::Utility => &[
            ShopEntry { slot: 19, icon: "minecraft:golden_apple", count: 1, title: "金苹果", cost_xp: 12, action: ShopAction::Give("minecraft:golden_apple") },
            ShopEntry { slot: 20, icon: "minecraft:fire_charge", count: 1, title: "烈焰弹 [右键发射]", cost_xp: 40, action: ShopAction::Give("minecraft:fire_charge") },
            ShopEntry { slot: 21, icon: "minecraft:tnt", count: 1, title: "TNT [放置自动点燃]", cost_xp: 16, action: ShopAction::Give("minecraft:tnt") },
            ShopEntry { slot: 22, icon: "minecraft:ender_pearl", count: 1, title: "末影珍珠", cost_xp: 64, action: ShopAction::Give("minecraft:ender_pearl") },
            ShopEntry { slot: 23, icon: "minecraft:water_bucket", count: 1, title: "水桶", cost_xp: 12, action: ShopAction::Give("minecraft:water_bucket") },
            ShopEntry { slot: 24, icon: "minecraft:egg", count: 1, title: "搭桥蛋 [右键自动铺桥]", cost_xp: 32, action: ShopAction::BridgeEgg },
            ShopEntry { slot: 25, icon: "minecraft:blaze_rod", count: 1, title: "自救平台 [右键脚下生成]", cost_xp: 20, action: ShopAction::RescuePlatform },
            ShopEntry { slot: 28, icon: "minecraft:paper", count: 1, title: "回城卷轴 [静止5s回基地]", cost_xp: 20, action: ShopAction::ReturnScroll },
        ],
    }
}

/// Returns `(packs, total_count, total_cost_xp)` for buying one full stack at once.
fn bulk_buy_spec(entry: ShopEntry) -> Option<(u32, u32, u32)> {
    let max_stack = match entry.action {
        ShopAction::TeamWool | ShopAction::TeamTerracotta => 64,
        ShopAction::Give(id) => match id {
            "minecraft:glass"
            | "minecraft:end_stone"
            | "minecraft:oak_planks"
            | "minecraft:ladder"
            | "minecraft:obsidian"
            | "minecraft:arrow"
            | "minecraft:golden_apple"
            | "minecraft:fire_charge"
            | "minecraft:tnt" => 64,
            "minecraft:ender_pearl" => 16,
            _ => return None,
        },
        ShopAction::BridgeEgg => 16,
        _ => return None,
    };
    let packs = max_stack / entry.count;
    if packs <= 1 {
        return None;
    }
    Some((packs, packs * entry.count, packs * entry.cost_xp))
}

fn menu_rows(kind: MenuKind) -> u8 {
    match kind {
        MenuKind::ItemShop(_) => 5,
        _ => 3,
    }
}

fn can_open_menu_kind(state: &ModState, uuid: u128, kind: MenuKind) -> bool {
    let zone = state.zones.get(&uuid).copied();
    match kind {
        MenuKind::HubSelector | MenuKind::BedwarsMapSelector => zone == Some(PlayerZone::Lobby),
        MenuKind::TeamSelector => zone == Some(PlayerZone::Bedwars) && state.phase == GamePhase::Waiting,
        MenuKind::ItemShop(_) | MenuKind::UpgradeShop => {
            zone == Some(PlayerZone::Bedwars)
                && state.phase == GamePhase::Running
                && state
                    .players
                    .get(&uuid)
                    .is_some_and(|bp| !bp.eliminated && bp.respawn_ticks == 0)
        }
    }
}

pub fn close_player_menu(host: &mut dyn ServerHost, state: &mut ModState, uuid: u128) {
    if state.open_menus.remove(&uuid).is_some() {
        host.close_menu(uuid);
    }
}

pub fn open_menu(host: &mut dyn ServerHost, state: &mut ModState, uuid: u128, kind: MenuKind) {
    if !can_open_menu_kind(state, uuid, kind) {
        close_player_menu(host, state, uuid);
        if let Some(p) = host.player(uuid) {
            if matches!(kind, MenuKind::ItemShop(_) | MenuKind::UpgradeShop) {
                let _ = p.tell(host, keys::colored("仅在对局进行中且存活时才能打开商店！", "yellow"));
            }
        }
        return;
    }
    let (rows, title, items) = match kind {
        MenuKind::HubSelector => build_hub_selector(host, state),
        MenuKind::BedwarsMapSelector => build_bedwars_map_selector(host, state),
        MenuKind::TeamSelector => build_team_selector(host, state),
        MenuKind::ItemShop(tab) => build_item_shop(host, state, uuid, tab),
        MenuKind::UpgradeShop => build_upgrade_shop(host, state, uuid),
    };
    let replace = match state.open_menus.get(&uuid) {
        Some(prev) if menu_rows(prev.kind) == rows => MenuReplace::InPlace,
        _ => MenuReplace::CloseFirst,
    };
    match host.open_menu(uuid, rows, title, items, replace) {
        Ok(Some(window)) => {
            state.open_menus.insert(uuid, OpenMenu { window, kind });
        }
        _ => {
            state.open_menus.remove(&uuid);
        }
    }
}

fn team_selector_slots(count: usize) -> &'static [usize] {
    match count {
        0 => &[],
        1 => &[13],
        2 => &[11, 15],
        3 => &[11, 13, 15],
        _ => &[10, 12, 14, 16],
    }
}

fn build_hub_selector(host: &dyn ServerHost, state: &ModState) -> (u8, Text, Vec<Option<ItemStack>>) {
    let mut items = vec![None; 27];
    let bw_online = state.count_in_zone(PlayerZone::Bedwars);
    items[11] = keys::make_display_item(
        host,
        "minecraft:grass_block",
        1,
        keys::bold("正常生存 | Survival", "green"),
        &[
            keys::colored("原汁原味的持久生存世界 | Persistent Survival world", "gray"),
            keys::colored("背包/末影箱/坐标自动独立保存 | Separate saved state", "gray"),
            keys::colored(format!("当前在线 | Online: {}", state.count_in_zone(PlayerZone::Survival)), "yellow"),
        ],
    );
    items[15] = keys::make_display_item(
        host,
        "minecraft:red_bed",
        1,
        keys::bold("起床战争 | BedWars", "red"),
        &[
            keys::colored("点击选择地图（4队 / 2队 / 自定义）", "gold"),
            keys::colored("Click to open map selector", "gray"),
            keys::colored(format!("当前在线 | Online: {bw_online}"), "aqua"),
        ],
    );
    fill_bg(host, &mut items);
    (3, keys::bold("大厅模式选择 | Mode Selector", "gold"), items)
}

fn map_selector_slots(count: usize) -> &'static [usize] {
    match count {
        0 => &[],
        1 => &[13],
        2 => &[11, 15],
        3 => &[11, 13, 15],
        _ => &[10, 12, 14, 16, 19, 21, 23, 25],
    }
}

fn build_bedwars_map_selector(host: &dyn ServerHost, state: &mut ModState) -> (u8, Text, Vec<Option<ItemStack>>) {
    let mut items = vec![None; 27];
    let maps = crate::arena::cached_map_metas(host, state);
    let slots = map_selector_slots(maps.len());
    let bw_online = state.count_in_zone(PlayerZone::Bedwars);
    for (i, meta) in maps.iter().enumerate() {
        let Some(&slot) = slots.get(i) else {
            break;
        };
        let icon = match meta.id.as_str() {
            "autumn_garden_4x5" => "minecraft:red_bed",
            "twin_castle_2x4" => "minecraft:blue_bed",
            _ if meta.team_count <= 2 => "minecraft:yellow_bed",
            _ => "minecraft:lime_bed",
        };
        let status_line = if state.active_map_id == meta.id {
            format!("当前加载中 · 在线: {bw_online}")
        } else {
            "点击切换并进入（切图需 OP 4）".to_string()
        };
        items[slot] = keys::make_display_item(
            host,
            icon,
            1,
            keys::bold(
                format!("{}队伍起床战争 · {}", meta.team_count, meta.display_name),
                if meta.team_count <= 2 { "blue" } else { "red" },
            ),
            &[
                keys::colored(format!("地图 ID: {}", meta.id), "gray"),
                keys::colored(format!("{} 队 × 最多 {} 人", meta.team_count, meta.max_per_team), "gold"),
                keys::colored(status_line, "aqua"),
            ],
        );
    }
    if maps.len() > slots.len() {
        items[18] = keys::make_display_item(
            host,
            "minecraft:paper",
            1,
            keys::bold(format!("共 {} 张地图（显示前 {}）", maps.len(), slots.len()), "gray"),
            &[keys::colored("其余自定义地图可使用 /bw map <id> 切换", "gray")],
        );
    }
    items[26] = keys::make_display_item(
        host,
        "minecraft:compass",
        1,
        keys::bold("返回上一级 | Back", "white"),
        &[keys::colored("返回大厅模式选择菜单", "gray")],
    );
    fill_bg(host, &mut items);
    (3, keys::bold("选择起床战争地图 | Select Map", "red"), items)
}

fn build_team_selector(host: &dyn ServerHost, state: &ModState) -> (u8, Text, Vec<Option<ItemStack>>) {
    let mut items = vec![None; 27];
    let teams = state.map_config.enabled_teams();
    let slots = team_selector_slots(teams.len());
    for (i, team) in teams.iter().enumerate() {
        let Some(&slot) = slots.get(i) else {
            break;
        };
        let count = state.players.values().filter(|p| p.team == *team).count();
        items[slot] = keys::make_display_item(
            host,
            team.bed_item(),
            1,
            keys::bold(format!("加入 {} | {}", team.display_zh(), team.display_en()), team.text_color()),
            &[keys::colored(format!("当前玩家 | Players: {count}/{}", state.max_team_size()), "gray")],
        );
    }
    let ai_on_icon = if state.ai_enabled { "minecraft:lime_dye" } else { "minecraft:gray_dye" };
    let ai_on_label = if state.ai_enabled { "开 | ON" } else { "关 | OFF" };
    let eff_size = state.effective_team_size();
    let max_size = state.max_team_size();
    items[18] = keys::make_display_item(
        host,
        ai_on_icon,
        1,
        keys::bold(format!("AI 补位开关: {ai_on_label} | AI Fill"), if state.ai_enabled { "green" } else { "gray" }),
        &[
            keys::colored("关闭后全场纯玩家（支持 2 人 4 队单挑）", "gray"),
            keys::colored("需要 OP 4 级权限才能修改 | Requires OP 4", "red"),
        ],
    );
    items[19] = keys::make_display_item(
        host,
        "minecraft:iron_sword",
        eff_size as u32,
        keys::bold(format!("队伍人数: {eff_size}/{max_size} (不够补 AI) | Team Size"), "yellow"),
        &[
            keys::colored("真人不够目标人数时，自动用 AI 补齐到该人数", "gray"),
            keys::colored("例：设 2 人且有 1 真人 → 补 1 个 AI", "aqua"),
            keys::colored("需要 OP 4 级权限才能修改 | Requires OP 4", "red"),
        ],
    );
    let tm_icon = if state.fill_player_team { "minecraft:blue_dye" } else { "minecraft:gray_dye" };
    let tm_label = if state.fill_player_team { "开 | ON" } else { "关 | OFF" };
    items[20] = keys::make_display_item(
        host,
        tm_icon,
        1,
        keys::bold(format!("己方队伍补 AI: {tm_label} | Fill Own Team"), if state.fill_player_team { "aqua" } else { "gray" }),
        &[
            keys::colored("开：己方也补 AI 至目标人数（不够补差额）", "gray"),
            keys::colored("关：仅敌方空队补 AI 至目标人数", "gray"),
            keys::colored("需要 OP 4 级权限才能修改 | Requires OP 4", "red"),
        ],
    );
    let summary_bots = if !state.ai_enabled {
        "AI 补位: 已关闭（纯玩家）".to_string()
    } else if state.fill_player_team {
        format!("每队目标 {eff_size} 人（含己方，不够补 AI）")
    } else {
        format!("敌队目标 {eff_size} 人（己方不补 AI）")
    };
    items[22] = keys::make_display_item(
        host,
        "minecraft:nether_star",
        1,
        keys::bold("开始游戏 | Start Match", "gold"),
        &[keys::colored(summary_bots, "yellow")],
    );
    items[26] = keys::make_display_item(
        host,
        "minecraft:compass",
        1,
        keys::bold("返回大厅 | Back to Hub", "white"),
        &[],
    );
    fill_bg(host, &mut items);
    (3, keys::bold("选择队伍 / 开始 | Select Team", "red"), items)
}

fn build_item_shop(
    host: &dyn ServerHost,
    _state: &ModState,
    uuid: u128,
    tab: ShopTab,
) -> (u8, Text, Vec<Option<ItemStack>>) {
    let mut items = vec![None; 45];
    let cur_xp = host.player(uuid).map(|p| player_xp(host, p)).unwrap_or(0);
    let tabs = [
        (0, ShopTab::Blocks, "minecraft:white_wool", "方块 | Blocks"),
        (1, ShopTab::Melee, "minecraft:iron_sword", "近战 | Melee"),
        (2, ShopTab::Armor, "minecraft:iron_chestplate", "护甲 | Armor"),
        (3, ShopTab::Tools, "minecraft:golden_pickaxe", "工具 | Tools"),
        (4, ShopTab::Ranged, "minecraft:bow", "弓箭 | Ranged"),
        (5, ShopTab::Utility, "minecraft:egg", "道具 | Utility"),
    ];
    for (slot, t, icon, label) in tabs {
        let color = if t == tab { "gold" } else { "white" };
        items[slot] = keys::make_display_item(
            host,
            icon,
            1,
            keys::bold(label, color),
            &[keys::colored(if t == tab { "当前 | Active" } else { "点击切换 | Click" }, "gray")],
        );
    }
    items[7] = keys::make_display_item(
        host,
        "minecraft:experience_bottle",
        1,
        keys::bold(format!("余额 | Balance: {cur_xp} XP"), "green"),
        &[keys::colored("铁 Iron=1 | 金 Gold=4 | 绿宝石 Emerald=16", "gray")],
    );
    items[8] = keys::make_display_item(host, "minecraft:barrier", 1, keys::bold("关闭 | Close", "red"), &[]);

    for entry in shop_entries(tab) {
        let price_color = if cur_xp >= entry.cost_xp as i32 { "green" } else { "red" };
        let lore = if let Some((_, total_count, _)) = bulk_buy_spec(*entry) {
            let bulk_color = if cur_xp >= entry.cost_xp as i32 { "aqua" } else { "gray" };
            vec![
                keys::colored(format!("左/右键: x{} ({} 经验)", entry.count, entry.cost_xp), price_color),
                keys::colored(format!("Shift+点击: 最多一组 x{total_count} (不足按余额买)"), bulk_color),
            ]
        } else {
            vec![keys::colored(format!("价格: {} 经验", entry.cost_xp), price_color)]
        };
        items[entry.slot] = keys::make_display_item(
            host,
            entry.icon,
            entry.count,
            keys::bold(entry.title, "yellow"),
            &lore,
        );
    }
    fill_bg(host, &mut items);
    (5, keys::bold(format!("道具商店 · 余额 {cur_xp} 经验"), "gold"), items)
}

fn build_upgrade_shop(
    host: &dyn ServerHost,
    state: &ModState,
    uuid: u128,
) -> (u8, Text, Vec<Option<ItemStack>>) {
    let mut items = vec![None; 27];
    let up = state
        .players
        .get(&uuid)
        .map(|p| state.team_state(p.team).upgrades)
        .unwrap_or_default();

    let sharp_costs = [4, 8];
    let sharp_cost = if (up.sharpness as usize) < sharp_costs.len() {
        format!("{} 钻石", sharp_costs[up.sharpness as usize])
    } else {
        "已满级".into()
    };
    items[10] = keys::make_display_item(
        host,
        "minecraft:iron_sword",
        1,
        keys::bold(format!("锋利附魔 ({}/2)", up.sharpness), "aqua"),
        &[
            keys::colored("全队武器真实附魔锋利 I / II（保留已有其他附魔）", "gray"),
            keys::colored(format!("价格: {sharp_cost}"), "aqua"),
        ],
    );

    let prot_costs = [2, 4, 8, 16];
    let prot_cost = if (up.protection as usize) < prot_costs.len() {
        format!("{} 钻石", prot_costs[up.protection as usize])
    } else {
        "已满级".into()
    };
    items[11] = keys::make_display_item(
        host,
        "minecraft:iron_chestplate",
        1,
        keys::bold(format!("保护附魔 ({}/4)", up.protection), "aqua"),
        &[
            keys::colored("全队护甲真实附魔保护 I / II / III / IV", "gray"),
            keys::colored(format!("价格: {prot_cost}"), "aqua"),
        ],
    );

    let haste_costs = [2, 4];
    let haste_cost = if (up.haste as usize) < haste_costs.len() {
        format!("{} 钻石", haste_costs[up.haste as usize])
    } else {
        "已满级".into()
    };
    items[12] = keys::make_display_item(
        host,
        "minecraft:golden_pickaxe",
        1,
        keys::bold(format!("急迫挖掘 ({}/2)", up.haste), "aqua"),
        &[keys::colored("全队永久急迫效果（同步 AI）", "gray"), keys::colored(format!("价格: {haste_cost}"), "aqua")],
    );

    let forge_costs = [2, 4, 6, 8];
    let forge_cost = if (up.forge as usize) < forge_costs.len() {
        format!("{} 钻石", forge_costs[up.forge as usize])
    } else {
        "已满级".into()
    };
    items[14] = keys::make_display_item(
        host,
        "minecraft:furnace",
        1,
        keys::bold(format!("熔炉加速 ({}/4)", up.forge), "aqua"),
        &[keys::colored("加速基地资源机产出，III级产绿宝石", "gray"), keys::colored(format!("价格: {forge_cost}"), "aqua")],
    );

    let heal_cost = if up.heal_pool { "已解锁" } else { "1 钻石" };
    items[16] = keys::make_display_item(
        host,
        "minecraft:beacon",
        1,
        keys::bold(if up.heal_pool { "治愈光环 (已解锁)" } else { "治愈光环 (0/1)" }, "green"),
        &[keys::colored("站在自家基地范围获得生命恢复（同步 AI）", "gray"), keys::colored(format!("价格: {heal_cost}"), "aqua")],
    );

    items[26] = keys::make_display_item(host, "minecraft:barrier", 1, keys::bold("关闭菜单", "red"), &[]);
    fill_bg(host, &mut items);
    (3, keys::bold("队伍升级 (消耗钻石)", "aqua"), items)
}

pub fn handle_menu_click(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    uuid: u128,
    window: i32,
    slot: i32,
    button: i32,
    mode: i32,
) {
    let Some(open) = state.open_menus.get(&uuid).cloned() else {
        return;
    };
    if open.window != window {
        return;
    }
    let max_slot = (menu_rows(open.kind) as i32) * 9;
    let is_left_click = mode == 0 && button == 0;
    let is_single_shop_click = mode == 0 && (button == 0 || button == 1);
    let is_shift_click = mode == 1 && (button == 0 || button == 1);
    let in_item_shop = matches!(open.kind, MenuKind::ItemShop(_));
    // ItemShop: left/right buys 1 pack, Shift-click buys up to 1 stack (capped by XP). Other menus: left-click only.
    let valid_click = if in_item_shop {
        is_single_shop_click || is_shift_click
    } else {
        is_left_click
    };
    if !valid_click || slot < 0 || slot >= max_slot {
        return;
    }
    if !can_open_menu_kind(state, uuid, open.kind) {
        close_player_menu(host, state, uuid);
        return;
    }
    let Some(player) = host.player(uuid) else {
        state.open_menus.remove(&uuid);
        return;
    };
    let slot = slot as usize;

    match open.kind {
        MenuKind::HubSelector => match slot {
            11 => {
                close_player_menu(host, state, uuid);
                crate::hub::send_to_survival(host, state, player);
            }
            15 => {
                open_menu(host, state, uuid, MenuKind::BedwarsMapSelector);
            }
            _ => {}
        },
        MenuKind::BedwarsMapSelector => {
            if slot == 26 {
                open_menu(host, state, uuid, MenuKind::HubSelector);
                return;
            }
            let maps = crate::arena::cached_map_metas(host, state);
            let slots = map_selector_slots(maps.len());
            if let Some(pos) = slots.iter().position(|&s| s == slot) {
                if let Some(meta) = maps.get(pos) {
                    let target_id = meta.id.clone();
                    close_player_menu(host, state, uuid);
                    crate::game::join_bedwars_map(host, state, player, &target_id);
                }
            }
        }
        MenuKind::TeamSelector => {
            if matches!(slot, 18 | 19 | 20) {
                if !crate::game::is_op4(host, player) {
                    play_buy_fail(host, player);
                    let _ = player.tell(
                        host,
                        keys::colored("需要 OP 4 级权限才能修改 AI 配置！ | Requires OP level 4.", "red"),
                    );
                    return;
                }
                match slot {
                    18 => {
                        state.ai_enabled = !state.ai_enabled;
                        play_buy_ok(host, player);
                    }
                    19 => {
                        let max_sz = state.max_team_size();
                        state.team_size = if state.team_size >= max_sz { 1 } else { state.team_size + 1 };
                        play_buy_ok(host, player);
                    }
                    20 => {
                        state.fill_player_team = !state.fill_player_team;
                        play_buy_ok(host, player);
                    }
                    _ => {}
                }
                open_menu(host, state, uuid, MenuKind::TeamSelector);
                return;
            }
            if slot == 22 {
                close_player_menu(host, state, uuid);
                crate::game::try_start_match(host, state, Some(uuid));
                return;
            }
            if slot == 26 {
                close_player_menu(host, state, uuid);
                crate::hub::send_to_lobby(host, state, player);
                return;
            }
            let teams = state.map_config.enabled_teams();
            let slots = team_selector_slots(teams.len());
            if let Some(pos) = slots.iter().position(|&s| s == slot) {
                if let Some(&team) = teams.get(pos) {
                    crate::game::set_team(host, state, player, team);
                    open_menu(host, state, uuid, MenuKind::TeamSelector);
                }
            }
        }
        MenuKind::ItemShop(tab) => {
            if slot == 8 {
                if is_left_click {
                    close_player_menu(host, state, uuid);
                }
                return;
            }
            let new_tab = match slot {
                0 => Some(ShopTab::Blocks),
                1 => Some(ShopTab::Melee),
                2 => Some(ShopTab::Armor),
                3 => Some(ShopTab::Tools),
                4 => Some(ShopTab::Ranged),
                5 => Some(ShopTab::Utility),
                _ => None,
            };
            if let Some(nt) = new_tab {
                if is_left_click && nt != tab {
                    open_menu(host, state, uuid, MenuKind::ItemShop(nt));
                }
                return;
            }
            if let Some(entry) = shop_entries(tab).iter().find(|e| e.slot == slot).copied() {
                if buy_item(host, state, player, entry, is_shift_click) {
                    open_menu(host, state, uuid, MenuKind::ItemShop(tab));
                }
            }
        }
        MenuKind::UpgradeShop => {
            if slot == 26 {
                close_player_menu(host, state, uuid);
                return;
            }
            if matches!(slot, 10 | 11 | 12 | 14 | 16) {
                if buy_upgrade(host, state, player, slot) {
                    open_menu(host, state, uuid, MenuKind::UpgradeShop);
                }
            }
        }
    }
}

fn buy_item(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    player: PlayerRef,
    entry: ShopEntry,
    bulk: bool,
) -> bool {
    let uuid = player.uuid();
    let Some(bp) = state.players.get(&uuid) else {
        return false;
    };
    if state.zones.get(&uuid) != Some(&PlayerZone::Bedwars)
        || state.phase != GamePhase::Running
        || bp.eliminated
        || bp.respawn_ticks > 0
    {
        return false;
    }
    let team = bp.team;

    match entry.action {
        ShopAction::Armor(tier) => {
            let cur = state.players.get(&uuid).map(|p| p.armor_tier).unwrap_or(0);
            if cur >= tier {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("你已经拥有同级或更高级护甲！", "yellow"));
                return false;
            }
            if !consume_xp(host, player, entry.cost_xp) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("经验不足！需要 {} 经验。", entry.cost_xp), "red"));
                return false;
            }
            if let Some(p) = state.players.get_mut(&uuid) {
                p.armor_tier = tier;
            }
            let prot = state.team_state(team).upgrades.protection;
            give_armor_set(host, player, team, tier, prot);
            play_buy_ok(host, player);
            let _ = player.tell(host, keys::bold("永久护甲升级成功！", "green"));
            true
        }
        ShopAction::Shears => {
            if state.players.get(&uuid).is_some_and(|p| p.has_shears) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("你已经拥有永久剪刀！", "yellow"));
                return false;
            }
            let Some(st) = keys::make_equipment(host, "minecraft:shears", None, &[]) else {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("物品创建失败，未扣除经验。", "red"));
                return false;
            };
            if !has_inventory_space_for(host, player, "minecraft:shears", 1, None) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("背包已满，请先腾出空格！", "red"));
                return false;
            }
            if !consume_xp(host, player, entry.cost_xp) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("经验不足！需要 {} 经验。", entry.cost_xp), "red"));
                return false;
            }
            if !give_or_notify(host, player, st) {
                refund_xp(host, player, entry.cost_xp);
                play_buy_fail(host, player);
                return false;
            }
            if let Some(p) = state.players.get_mut(&uuid) {
                p.has_shears = true;
            }
            play_buy_ok(host, player);
            true
        }
        ShopAction::TeamWool
        | ShopAction::TeamTerracotta
        | ShopAction::Give(_)
        | ShopAction::KnockbackStick
        | ShopAction::BridgeEgg
        | ShopAction::RescuePlatform
        | ShopAction::ReturnScroll
        | ShopAction::Sword(_)
        | ShopAction::Tool(_) => {
            let bulk_spec = if bulk { bulk_buy_spec(entry) } else { None };
            let cur_xp_u = player_xp(host, player).max(0) as u32;
            let (used_bulk, buy_count, buy_cost) = if let Some((max_packs, _, _)) = bulk_spec {
                let afford_packs = cur_xp_u / entry.cost_xp;
                let packs = max_packs.min(afford_packs);
                if packs == 0 {
                    (false, entry.count, entry.cost_xp)
                } else {
                    (true, packs * entry.count, packs * entry.cost_xp)
                }
            } else {
                (false, entry.count, entry.cost_xp)
            };
            // Build item FIRST before charging XP!
            let (check_id, check_count, custom_tag, stack_opt) = match entry.action {
                ShopAction::TeamWool => {
                    let id = team.wool_block();
                    (id, buy_count, None, keys::make_item(host, id, buy_count))
                }
                ShopAction::TeamTerracotta => {
                    let id = team.terracotta_block();
                    (id, buy_count, None, keys::make_item(host, id, buy_count))
                }
                ShopAction::Give(id) => {
                    let st = if id == "minecraft:bow" {
                        keys::make_equipment(host, id, None, &[])
                    } else {
                        keys::make_item(host, id, buy_count)
                    };
                    (id, buy_count, None, st)
                }
                ShopAction::KnockbackStick => {
                    let st = keys::make_tagged_display_item(
                        host,
                        "minecraft:stick",
                        1,
                        keys::bold("击退棒 [击退 I]", "gold"),
                        &[keys::colored("击飞敌人！", "gray")],
                        keys::TAG_KB_STICK,
                        &[("minecraft:knockback", 1)],
                    );
                    ("minecraft:stick", 1, Some(keys::TAG_KB_STICK), st)
                }
                ShopAction::BridgeEgg => {
                    let st = keys::make_tagged_display_item(
                        host,
                        "minecraft:egg",
                        buy_count,
                        keys::bold("搭桥蛋 [右键投掷]", "aqua"),
                        &[keys::colored("沿视线方向自动铺设 2 格宽队伍羊毛桥！", "gray")],
                        keys::TAG_BRIDGE_EGG,
                        &[],
                    );
                    ("minecraft:egg", buy_count, Some(keys::TAG_BRIDGE_EGG), st)
                }
                ShopAction::RescuePlatform => {
                    let st = keys::make_tagged_display_item(
                        host,
                        "minecraft:blaze_rod",
                        1,
                        keys::bold("自救平台 [右键使用]", "gold"),
                        &[
                            keys::colored("坠落虚空时右键，脚下生成 5×5 防护平台（8秒消失）", "gray"),
                            keys::colored("冷却: 30 秒", "aqua"),
                        ],
                        keys::TAG_RESCUE_PLATFORM,
                        &[],
                    );
                    ("minecraft:blaze_rod", 1, Some(keys::TAG_RESCUE_PLATFORM), st)
                }
                ShopAction::ReturnScroll => {
                    let st = keys::make_tagged_display_item(
                        host,
                        "minecraft:paper",
                        1,
                        keys::bold("回城卷轴 [右键使用]", "aqua"),
                        &[
                            keys::colored("原地静止 5 秒传送回自家重生点", "gray"),
                            keys::colored("移动 / 爆炸 / 炸飞 / 受伤会打断（卷轴不消耗）", "yellow"),
                            keys::colored("冷却: 60 秒", "aqua"),
                        ],
                        keys::TAG_RETURN_SCROLL,
                        &[],
                    );
                    ("minecraft:paper", 1, Some(keys::TAG_RETURN_SCROLL), st)
                }
                // User rule: NEVER delete or auto-replace existing swords — always give an extra sword!
                ShopAction::Sword(id) => {
                    let sharp = state.team_state(team).upgrades.sharpness;
                    (id, 1, None, make_sword_for_team(host, id, sharp))
                }
                ShopAction::Tool(id) => (id, 1, None, keys::make_equipment(host, id, None, &[])),
                _ => unreachable!(),
            };

            let Some(st) = stack_opt else {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("物品创建失败，未扣除经验。", "red"));
                return false;
            };
            if !has_inventory_space_for(host, player, check_id, check_count, custom_tag) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("背包已满，请先腾出空格！", "red"));
                return false;
            }
            if !consume_xp(host, player, buy_cost) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("经验不足！需要 {buy_cost} 经验。"), "red"));
                return false;
            }
            if !give_or_notify(host, player, st) {
                refund_xp(host, player, buy_cost);
                play_buy_fail(host, player);
                return false;
            }
            play_buy_ok(host, player);
            if used_bulk {
                let _ = player.action_bar(
                    host,
                    keys::bold(format!("快速购买成功: x{check_count} (-{buy_cost} 经验)"), "green"),
                );
            }
            true
        }
    }
}

fn buy_upgrade(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef, slot: usize) -> bool {
    let uuid = player.uuid();
    let Some(bp) = state.players.get(&uuid) else {
        return false;
    };
    if state.zones.get(&uuid) != Some(&PlayerZone::Bedwars)
        || state.phase != GamePhase::Running
        || bp.eliminated
        || bp.respawn_ticks > 0
    {
        return false;
    }
    let team = bp.team;
    let up = state.team_state(team).upgrades;

    let (label, refresh_gear) = match slot {
        10 => {
            let costs = [4u32, 8];
            if (up.sharpness as usize) >= costs.len() {
                return false;
            }
            let cost = costs[up.sharpness as usize];
            if !consume_item(host, player, "minecraft:diamond", cost) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("需要 {cost} 颗钻石！"), "red"));
                return false;
            }
            let next = up.sharpness + 1;
            state.team_state_mut(team).upgrades.sharpness = next;
            (if next == 1 { "锋利附魔 I" } else { "锋利附魔 II" }, true)
        }
        11 => {
            let costs = [2u32, 4, 8, 16];
            if (up.protection as usize) >= costs.len() {
                return false;
            }
            let cost = costs[up.protection as usize];
            if !consume_item(host, player, "minecraft:diamond", cost) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("需要 {cost} 颗钻石！"), "red"));
                return false;
            }
            let next = up.protection + 1;
            state.team_state_mut(team).upgrades.protection = next;
            (
                match next {
                    1 => "保护附魔 I",
                    2 => "保护附魔 II",
                    3 => "保护附魔 III",
                    _ => "保护附魔 IV",
                },
                true,
            )
        }
        12 => {
            let costs = [2u32, 4];
            if (up.haste as usize) >= costs.len() {
                return false;
            }
            let cost = costs[up.haste as usize];
            if !consume_item(host, player, "minecraft:diamond", cost) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("需要 {cost} 颗钻石！"), "red"));
                return false;
            }
            state.team_state_mut(team).upgrades.haste += 1;
            ("急迫挖掘", false)
        }
        14 => {
            let costs = [2u32, 4, 6, 8];
            if (up.forge as usize) >= costs.len() {
                return false;
            }
            let cost = costs[up.forge as usize];
            if !consume_item(host, player, "minecraft:diamond", cost) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored(format!("需要 {cost} 颗钻石！"), "red"));
                return false;
            }
            state.team_state_mut(team).upgrades.forge += 1;
            ("熔炉加速", false)
        }
        16 => {
            if up.heal_pool {
                return false;
            }
            if !consume_item(host, player, "minecraft:diamond", 1) {
                play_buy_fail(host, player);
                let _ = player.tell(host, keys::colored("需要 1 颗钻石！", "red"));
                return false;
            }
            state.team_state_mut(team).upgrades.heal_pool = true;
            ("治愈光环", false)
        }
        _ => return false,
    };

    if refresh_gear {
        refresh_team_gear(host, state, team);
    }

    play_buy_ok(host, player);
    let msg = keys::bold(format!("{} 购买了队伍升级: {label}！", team.display_zh()), "aqua");
    for (puuid, bp) in &state.players {
        if bp.team == team {
            if let Some(p) = host.player(*puuid) {
                let _ = p.tell(host, msg.clone());
            }
        }
    }
    true
}
