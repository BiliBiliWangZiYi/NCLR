<div align="center">

# 起床战争 · Horizon BedWars & Hub

<p>
  <a href="https://github.com/zhuimeng1233/BedWars-for-RustMC">GitHub 仓库</a>
  ·
  <a href="https://github.com/zhuimeng1233/BedWars-for-RustMC/releases">发布下载</a>
  ·
  <a href="https://github.com/zhuimeng1233/BedWars-for-RustMC/issues">问题反馈</a>
  ·
  <a href="README.en.md"><strong>English</strong></a>
</p>

<p>
  <img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="License: MIT" />
  <img src="https://img.shields.io/badge/Horizon-26.4.1-2da44e?style=flat-square" alt="Horizon 26.4.1" />
  <img src="https://img.shields.io/badge/Mod%20API-0.2-0969da?style=flat-square" alt="Mod API 0.2" />
  <img src="https://img.shields.io/badge/Side-Server--Only-d97706?style=flat-square" alt="Server-Only" />
  <img src="https://img.shields.io/badge/Version-0.3.0-7c3aed?style=flat-square" alt="Version 0.3.0" />
  <img src="https://img.shields.io/badge/Rust-2024-e34c26?style=flat-square" alt="Rust 2024" />
</p>

<p>
  <strong>开箱即玩，原版客户端零安装直连。</strong><br />
  专为 <strong>Horizon (Minecraft 26.4.1)</strong> 打造的纯服务端原生起床战争与大厅跳转模组。<br />
  可配置大厅与玩家展示台 ↔ 正常生存 ↔ 起床战争（内置 MIT 双图 · 真实附魔 · 下界合金装备 · 时间增产 · 升级版 3D A* AI）。
</p>

</div>

---

## 核心特性

- **三域隔离与可配置大厅 Hub**
  - 通过独立虚空 `RuntimeLevel` 维度隔离 **正常生存（`minecraft:overworld` 等）**、**大厅 Hub（`horizon_bedwars:lobby`）** 与 **起床战争竞技场（`horizon_bedwars:arena`）**。
  - **可配置大厅**：内置经典浮空大厅（含东侧 **玩家展示广场**），支持在 `world/horizon-mod-data/horizon_bedwars/hubs/<id>/` 放入自定义 `config.json` + `hub.rle` 并用 `/hub switch <id>` 热切换（**OP 4**）。
  - **玩家展示台与悬浮排行榜**：自动扫描全服历史战绩（含离线玩家），用 `minecraft:mannequin` 冠军雕像 + `minecraft:text_display` 悬浮榜单展示 **胜场 / 击杀 / 挖床 Top 5**，并在玩家登录时通过 `player_login_profile` 缓存签名皮肤 `textures`（仅存于本地存档，不随 `.hmod` / Git 分发；无缓存时自动回退至玩家名 / 默认模型）。
  - **二级菜单跳转**：指南针 → 一级模式选择（生存 / 起床战争）→ 二级地图选择（自动发现内置与自定义地图）；快捷栏红床直接打开地图选择菜单。
  - **NPC 防误拉自愈**：定期检查大厅与商店村民坐标，若被意外 `/tp @e` 移位会自动归位；生存模式独立保存背包/末影箱/坐标/经验/重生点，下线完整保留原版 `playerdata`。

- **内置两张原创 MIT 地图（零外部下载）**

| 地图 ID | 名称 | 队伍与规模 | 尺寸 / 方块数 | 虚空高度 / 箱子 |
| --- | --- | --- | --- | --- |
| `autumn_garden_4x5` *(默认)* | 秋韵御苑 · Autumn Chinese Garden v3.1 | 4 队 × 最多 5 人 | `201×201` / `49,360` | `61×61` 三层八角阁 · `6` 绿宝石点（二楼 2 个）· `void_y=-31` · 箱子+末影箱 |
| `twin_castle_2x4` | 双堡走廊 · Medieval Twin Castle | 2 队 × 最多 4 人 | `64×256` / `12,986` | `void_y=-31` · 每队队伍箱子 + 末影箱 |

  - 敌方队伍箱子自动上锁防偷窃，开局/重置自动清空箱内物品；切换地图清空**新旧边界并集**并在导入期间自动切观战保护。
  - 亦支持在 `world/horizon-mod-data/horizon_bedwars/maps/<id>/` 放置自定义 `config.json` + `map.rle` 扩展覆盖。

- **快节奏起床战争玩法（`v0.3.0`）**
  - **经验 + 钻石双货币与 4× 绿宝石**：铁（`+1`）、金（`+4`）、绿宝石（`+16`）自动换算经验等级；钻石用于队伍升级。中岛绿宝石单点 `1.0×` 刷新速率提升为原来 **4 倍**（`10s` / 颗，园林 6 点合计 `576 → 1440 XP/min`）。
  - **统一击杀资源转移 & 无归属销毁**：玩家↔玩家、玩家↔AI、AI↔AI 击杀统一转移受害者未花费经验的 **`0.7×`（向下取整、无保底）+ `100%` 钻石**（击杀者满包时溢出钻石自动掉落在脚下并提示）；无有效击杀关系（自走虚空 / 超 10s / 队友 / 自己 / 离场者）直接销毁资源，不转给队友。
  - **时间阶梯基础增产（可配置）**：默认从 **10 分钟**起每 **5 分钟**提升一次基础产出速率至 **20 分钟封顶**（`1.0x → 1.5x → 2.0x → 2.5x`），**与钻石熔炉升级速率相乘**，并支持 `/bw genrate` 与地图配置调整。
  - **商店改版与真实附魔装备**：
    - 全部战斗武器、护甲、工具、剪刀与弓均带有 **`minecraft:unbreakable`**（无耐久损耗），玩家皮革护甲按队伍色染色，局内**末影箱在阵亡/复活时保留**。
    - **快速购买（Shift）**：所有可堆叠商品（方块、箭、金苹果、烈焰弹、TNT、末影珍珠、搭桥蛋）**左/右键均只买 1 份**，按住 **Shift 点击**一次最多买一整组（如羊毛 `x64`、末地石 `x60`、搭桥蛋/珍珠 `x16`），**余额不足一组时自动按当前经验上限购买**。
    - **剑类额外发放**：购买剑**不再自动替换或删除旧剑**，直接额外发一把；升级队伍 **锋利 I / II** 时会合并保留已有其他附魔。
    - **工具独立售卖**：取消升级与死亡降级，按木/石/铁/钻石/下界合金镐与斧单独售卖、死亡掉落消失（剪刀仍为永久）。
    - 包含 **下界合金剑（96 经验）** 与 **永久下界合金护甲（128 经验，护腿 + 靴子）**、**保护 I–IV** 与 **击退棒（击退 I）**。
  - **烈焰弹重调、道具冷却与友伤规则**：
    - 烈焰弹削弱直接伤害（`0.38×` 且封顶 `5.0`）、大幅增强爆炸击退并保留 **烈焰弹跳**；冷却 **`0.5` 秒**（`10` ticks）。同步识别机制区分烈焰弹与 TNT，防止邻近爆炸误伤判定。
    - **爆炸物（烈焰弹 / TNT）不免友伤、不免炸飞**（仍保护商店 NPC 与展示台，误杀队友零奖励）；**弓箭与近战保留防友伤**。
  - **常驻正午、贴身搭桥蛋、自救平台与回城卷轴**：
    - 大厅与竞技场玩家通过独立按玩家 `set_time(6000)` 常驻正午并拦截夜间床睡觉，**不修改全局 `time set` 或 `gamerule`**（不干扰生存主世界昼夜时钟）。
    - **搭桥蛋（32 经验）**：从脚前边缘即刻铺出第 1 块羊毛（无 1 格断层），`0.25` 格步进射线插值生成 2 格宽连续桥，使用严格 `custom_data` 标记匹配。
    - **自救平台（20 经验，冷却 `30` 秒）**：脚下生成 `5×5` 圆角队伍染色玻璃 + 中心防爆粘液块平台（8 秒消失），仅实际坠落时给予短时抗性提升 II（不再 100% 无敌）。
    - **回城卷轴（20 经验，仅限玩家，冷却 `60` 秒）**：实用道具栏购买后右键引导 **`5` 秒**，期间需保持静止；**移动、爆炸、炸飞或任意受伤**均会打断（卷轴不消耗），引导完成瞬间才消耗卷轴并传回己方基地。
    - 禁用竞技场岩浆桶并追踪清扫玩家倒水（保留园林景观水）；**允许在竞技场直接打灭火焰**（`fire` / `soul_fire`，不再被“只能破坏玩家放置的方块”拦截）；**经典慢速自然回血**（饱食度 `20`、`saturation = 0.0`）。

- **轻量虚拟经济与第一批道具的 3D A* Steve AI**
  - **队伍人数语义清晰**：设置 **每队目标人数（`1–5`，不够自动补 AI）** 与 **己方队伍补 AI 开关**。
  - **轻量虚拟经济**：AI **不抢自家主岛掉落物**，改为获得相当于**自家经验池基础速率 `25%` 的持久被动收益**（随熔炉与时间倍率缩放），仅在真正空闲时低优先级拾取**中岛**掉落经验物品（真消耗实体），并支持**全图虚空购物**（守家包床仍限自家基地附近）与**付费虚空搭羊毛**（无库存时按 `0.25 XP/格` 扣费，最多负债 `-8.0` XP，绝不覆盖受保护方块）。
  - **第一批道具（不含金苹果、不含回城卷轴）+ 守家包方块**：支持搭桥蛋、自救平台（同玩家共享 **`30` 秒**冷却）、升级版弓箭（同步召唤+即时归属+LOS+抛物线+蓄力转身+手持切换）、击退棒、按材质硬度的虚拟工具等级（含下界合金镐/斧）、治愈光环/急迫同步、下界合金剑甲梯度及 Defender 守家包方块（羊毛→木板→末地石）；不包含金苹果、回城卷轴、烈焰弹、TNT、末影珍珠、水桶、梯子、药水。
  - **物理与安全性**：全量 `hurt()`/`/damage` 解耦至互斥锁外执行，杜绝重入放行原版死亡；恢复自然重力坠落（移除空中悬空羊毛作弊与羽落瞬移）、3D 视线校验防隔墙挖床、零装备掉落，高处半砖/台阶自适应与 10 格安全跳台、定向直走防原地打转；**床存活且完全卡死满 `8` 秒**时执行无归属自杀重开（正常销毁资源并在基地复活，挖床/挖墙/拉弓蓄力期间不计入卡死）；胜方 AI 在 7 秒结算期间留场庆祝。
  - **存档容灾**：`SavedSurvivalState` 与 `PlayerRecord` 全字段 `#[serde(default)]`、损坏 JSON 单次 `.corrupt` 备份禁覆写、全浮点数有限性校验与失败回滚。

---

## 指令一览

### 大厅与常用指令

| 指令 | 权限 | 说明 |
| --- | :---: | --- |
| `/hub` / `/lobby` | 全体 | 返回大厅 Hub |
| `/hub help` | 全体 | 查看大厅与通用指令帮助 |
| `/hub maps` | 全体 | 查看可用大厅配置 |
| `/hub switch <id>` | **OP 4** | 在线切换大厅配置 |
| `/hub rebuild` | **OP 4** | 清空并重建当前大厅、NPC 与展示台 |
| `/hub showcase` | **OP 4** | 手动刷新大厅玩家展示台与排行榜 |
| `/survival` | 全体 | 进入正常生存（自动恢复独立进度） |
| `/bedwars` | 全体 | 进入起床战争等待室 |
| `/bw help` | 全体 | 查看起床战争指令帮助（按权限分组） |
| `/bw join <红\|蓝\|绿\|黄>` | 全体 | 选择队伍 |
| `/bw start` / `/bw leave` | 全体 | 开始对局 / 返回大厅 |
| `/bw shop` / `/bw upgrade` | 全体 | 打开道具商店 / 队伍升级 |
| `/bw maps` / `/bw status` | 全体 | 查看可用地图 / 当前运行状态 |

### 起床战争管理员指令

| 指令 | 权限 | 说明 |
| --- | :---: | --- |
| `/bw teamsize <1-5>` | **OP 4** | 设置每队目标人数（真人不够补 AI；兼容 `/bw bots`） |
| `/bw ai <on\|off>` | **OP 4** | 开关 AI 补位（关闭为纯玩家模式） |
| `/bw fillteam <on\|off>` | **OP 4** | 开关己方队伍补 AI（兼容 `/bw aiteammates`） |
| `/bw map <id>` | **OP 4** | 在线切换内置或自定义地图 |
| `/bw rebuildmap [id]` | **OP 4** | 清空并重新导入当前或指定地图 |
| `/bw voidy <-64-120>` | **OP 4** | 热调当前地图虚空判定高度（默认 `-31`，即出生平面下 96 格） |
| `/bw genrate [起分 间隔分 止分]` | **OP 4** | 查看或调整时间基础产量增产节点 |
| `/bw forcestart` / `/bw restart` | **OP 4** | 立即强制开局 / 重置并重开一局 |
| `/bw reset` / `/bw forceend [队]` | **OP 4** | 重置场地 / 强行结束（可选指定胜方） |
| `/bw tpall <hub\|arena\|wait>` | **OP 4** | 安全传送全体玩家（绝不拉动 NPC） |
| `/bw killbots` / `/bw breakbed <队>` | **OP 4** | 清理残留 AI / 强制摧毁指定队伍床位 |

> 注：所有配置指令与选队菜单中的 AI 配置按钮均校验 `OP 4` 级管理员权限（服务端控制台不受限制）。

---

## 构建与部署

当前 [horizon-mod.toml](horizon-mod.toml) 固定目标版本：
- Minecraft / Horizon：`26.4.1`（`0ee5716f88bfaa425dfff7755b64244b5e99f17d`）
- Mixins：`4b21053b491513f3991272cca1898e39889de06c`
- Content API：`0.2`

```bash
horizon-launcher native-lock .
horizon-launcher native-build . --version nightly-2026-12-28-0ee5716 --server-output ./out --trust-native-code
```

将输出目录中的服务端文件部署到独立 Horizon 服务端即可，客户端使用原版 Horizon `26.4.1` 直连。

---

## 目录结构

```text
horizon-bedwars/
├── horizon-mod.toml          # Horizon 模组清单（v0.3.0）
├── Cargo.toml / Cargo.lock   # Rust 依赖与锁文件
├── LICENSE                   # MIT 许可证
├── README.md / README.en.md  # 中 / 英双语说明
├── hubs/
│   └── default_hub/          # 内置默认大厅参考配置与 RLE（含展示广场）
├── maps/
│   ├── LICENSE               # 内置原创地图 MIT 许可证
│   ├── autumn_garden_4x5/    # 秋韵园林（config.json + map.rle）
│   ├── twin_castle_2x4/      # 双堡走廊（config.json + map.rle）
│   └── generator/            # 可复现地图生成脚本
└── src/
    ├── lib.rs                # 事件钩子、箱子锁、AI 击杀归因与指令入口
    ├── keys.rs               # 注册表缓存与 SNBT 装备工厂（染色/不可损坏/附魔）
    ├── model.rs              # HubConfig、MapConfig、GenScaleConfig 与状态结构
    ├── storage.rs            # 生存隔离存档与全服战绩扫描
    ├── hub.rs                # 可配置大厅导入、展示台排行榜与 NPC 归位
    ├── builtin_hub.rs        # 内嵌默认大厅纯 Rust 数据模块
    ├── arena.rs              # 多地图导入、箱子重置、3D 碰撞缓存
    ├── builtin_maps.rs       # 内嵌双地图纯 Rust 数据模块
    ├── game.rs               # 对局循环、时间增产、贴身搭桥蛋与自救平台
    ├── shop.rs               # 二级大厅菜单、商店（含下界合金）与升级 GUI
    └── ai.rs                 # 按目标人数补位与角色化 3D A* AI
```

---

## 开源协议

本项目全部代码与内置地图/大厅均采用 [MIT License](LICENSE)（地图许可另见 [maps/LICENSE](maps/LICENSE)）。
