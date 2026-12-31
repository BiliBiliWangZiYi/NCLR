# NCLR · Horizon Native 第四批 100 个不同模组

本目录包含 100 个与前三批（40 + 50 + 100）以及本次校验的 nclauncher.top 社区目录均不重名的
Horizon Native Mod 源码移植。项目均编译为 NCLR ABI 1 的独立 WASM `.hmod`，不修改引擎，
不修改线上社区目录，也不自动安装或启用任何包。

## 来源与组成

- 来源：Horizon 官方 native-mod 索引 `2026-12-31T10:09:28Z`，
  逐包核对了索引中的大小与 SHA-256；完整链接、作者、许可、版本和原始文件摘要见 `origins.json`。
- 上游清单版本：`26.3` 38 个，`26.4.1` 62 个；安装端：
  `both` 89、`client` 8、`server` 3。
- 许可：`Apache-2.0` 5、`CC0-1.0` 1、`GPL-2.0-only` 1、`GPL-3.0` 1、`GPL-3.0-only` 8、`GPL-3.0-or-later` 2、`LGPL-2.1-only` 2、`LGPL-3.0` 2、`LGPL-3.0-only` 12、`LGPL-3.0-or-later` 4、`MIT` 57、`MPL-2.0` 5。其中 15 个上游包只提供 `NOTICE` 而没有独立 `LICENSE`，本仓库根据上游清单的
  MIT 声明和作者元数据生成了明确标注来源的 MIT `LICENSE` 文本，并完整保留原 `NOTICE`。若干 clean-room
  项目的 `NOTICE` 还记录了上游 Java 作品的 ARR/混合许可或原创资产声明；再分发前请一并阅读各项目的
  `LICENSE*` 与 `NOTICE*`。
- `26.4.1` 来源包在本轮统一以 NCLR 的 26.3/ABI 1 SDK 编译；没有附带 Horizon 原始 `[native]`、
  `[native.*]` 或外部 mixin。所有包初始为独立构建，运行时若缺少对应基础模组，集成类功能只会在其
  依赖存在时生效。

## 使用

1. 使用包含当前 `origin/main` 时钟接口的 NCLR 客户端。解压压缩包后，在启动器模组管理页按需导入
   `mods/` 中的 `.hmod`；安装包不会自行启用或联网更新。
2. 同一批内 `functionalstoragecreateaero`、`integratedterminals`、`refinedstorage_curios_integration`、
   `oritechsablecompat`、`sophisticatedstoragecreateintegration` 等集成包只有安装对应基础模组时才有
   完整玩法。先逐项启用，确认没有 HUD、物品查看、世界生成或网络玩法重叠后再组合使用。
3. 所有 ID 与该批次外的 190 个移植 ID、签名 nclauncher.top revision 665 的 398 个项目/590 个版本均不冲突。

## WASM 适配与已知边界

这些移植保留官方发布 Rust 源码的实际能力，并把桌面 native 依赖替换为 NCLR ABI 1 调用。以下行为差异
是明确的移植边界：

- `merequester`、`safespawn`、`christmas_village` 的持久数据改走世界存档数据文件服务；WASM 没有
  主机文件系统路径。`safespawn` 不扫描 `<world>/players/data` 迁移旧版玩家 UUID。
- `waypoints` 当前数据使用 `ConfigFiles`；WASM 下不读取旧版 v1 文件系统目录，原生构建保留迁移路径。
- `rftoolspower`、`mcwbridges`、`moderndynamics`、`pneumaticcraft`、`shared_soul` 修正为新 ABI 的
  放置、邻接更新、方块能力、扩展处理程序和 packet hook 签名；核心逻辑保留。
- `forbidden_arcanus` 的 `prepare_smithing_result` 与 `prepare_item_craft_result` 因 NCLR 没有相应结果
  钩子而未编入 WASM，因此“神化铸造模板修改装备组件”和“两个 Aureal Tank 在工作台中合并”两条自定义
  配方结果路径不可用；其余物品、方块、注册数据和钩子保留。
- `cataclysm` 的 `living_heal` 因 `LivingHealEvent` 不提供 living effect 查询而未编入 WASM。该项目
  上游本身是约 48% parity 的 alpha clean-room 重写，原版的自定义 Boss AI、投射物、Boss 血条、专属
  渲染器、完整结构/掉落/进度及 GUI 本来就没有全部包含。
- `chisel` 的 `/chisel creativetabs` 客户端创意标签诊断命令依赖当前不存在于 NCLR API 的
  `CreativeModeTabs`/`creative_search_items`，因此未编入 WASM；凿子转换和方块家族保留。
- `yungsextras` 因 NCLR WASM 不允许 `register_feature_type`，不会在 `.hmod` 中注册 11 个自定义特征类型；
  自动 biome 世界生成不可用。62 个结构模板、3 个战利品表、内嵌模板表与纯规则仍随包提供，可用
  `/place template yungsextras:...` 手动放置；133 个配置特征、已放置特征和 biome modifier JSON 保留在
  `src/native-worldgen/`，不进入活动 `data/`。原生构建与单测继续注册并测试全部 11 个放置器。官方
  `.hmod` 未携带 4 个只读审计测试所需的 `tools/carry/` 快照，所以这 4 项标为 ignored；`shared_soul`
  另有 1 项上游原有 ignored 测试。
- `mns` 是数据驱动结构切片。索引中大量项目标注 clean-room parity（例如 `immersiveengineering` 34%、
  `railcraft` 36%、`simulatedcoasters` 36%、`stevescarts` 42%、`cataclysm` 48%），应把本批视为
  Horizon 已发布功能切片的可加载移植，不等同于完整 Java 原版功能一一复刻。

## 验证摘要

- 100/100 原生 Rust 单测项目通过，共 2439 项通过、6 项 ignored、0 失败。
- 100 个 WASM 包逐包在真实 `nclr-wasm-verify` 中完成链接、API、初始化与注册检查；另做同进程组合注册。
- 最新 `origin/main`（`107ebb3f8603859151f6905cf6b459d4e0279d1b`）的已准备引擎为 ABI 1、2120 个导入、
  1052 个回调。本分支只增加 `mods/horizon100different/`，没有引擎补丁，不改变旧导入、回调、事件布局、
  社区目录或任何既有模组文件。

## 模组清单

| 模组文件 | 版本 | 上游版本 | 作用端 | 功能摘要 | 单测 |
| --- | --- | --- | --- | --- | ---: |
| `accelerateddecay.hmod` | 0.2.4 | 26.3 | both | 原木被砍后，加速周围已满足衰减条件的树叶在一秒后洪泛式脱落。 | 26 |
| `allthearcanistgear.hmod` | 0.1.4 | 26.3 | both | Arcanist 系列装备、物品与配套机制的上游切片。 | 13 |
| `allthecompressed.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 将大量材料压缩为高密度存储方块的 AllTheCompressed；上游 clean-room 移植自述约 94% parity。 | 8 |
| `allthemodium.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Allthemodium 矿石、合金、装备及相关世界内容；上游 clean-room 移植自述约 72% parity。 | 3 |
| `apothic_enchanting.hmod` | 0.1.2 | 26.4.1 | both | Apothic Enchanting 的附魔台、附魔词条与相关机制。 | 28 |
| `armorstatues.hmod` | 0.4.0 | 26.3 | both | 空手潜行右键盔甲架，调整姿势、装饰和位置。 | 10 |
| `ars_technica.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Ars Technica 的法术科技机器与装置；上游移植自述约 58% parity。 | 7 |
| `betterdays.hmod` | 0.4.0 | 26.3 | both | 按配置加快或减慢昼夜循环。 | 2 |
| `betterthanmending.hmod` | 0.4.0 | 26.3 | both | 潜行使用经验修复带有经验修补的装备。 | 4 |
| `blockrunner.hmod` | 0.4.0 | 26.3 | both | 在道路类方块上提高行走速度。 | 1 |
| `botanypots.hmod` | 0.2.42 | 26.3 | both | 植物盆方块：土壤与种子槽、生长、骨粉催熟和点击收获。 | 78 |
| `chat_heads.hmod` | 0.1.1 | 26.3 | client | 在聊天栏的发送者名字旁显示玩家头像。 | 27 |
| `comforts.hmod` | 0.2.14 | 26.3 | both | 睡袋、吊床等舒适的睡眠与休息辅助物品。 | 48 |
| `crafting_on_a_stick.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 可在手持物品上直接使用合成配方；上游移植自述约 93% parity。 | 16 |
| `create_hypertube.hmod` | 0.2.19 | 26.3 | both | Create 超级管道：从入口高速移动到远端出口。 | 66 |
| `createenchantmentindustry.hmod` | 0.1.4 | 26.3 | both | Create 附魔工业的经验接口及相关处理机器。 | 19 |
| `createstockbridge.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Create Stock Bridge 库存桥接与请求组件；上游自述约 68% parity。 | 6 |
| `createthrusters_bundled.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Create Gadgets & Gizmos 的助推器与小装置合集；上游 clean-room 自述约 48% parity。 | 4 |
| `darkmodeeverywhere.hmod` | 0.1.1 | 26.4.1 | client | 把游戏内各类界面统一为深色主题。 | 10 |
| `dawnoftime_jp.hmod` | 0.4.10 | 26.4.1 | both | Dawn of Time 时间主题内容，含 638 个方块、配方与本地化。 | 0 |
| `deeperdarker.hmod` | 0.1.32 | 26.3 | both | Deeper and Darker 的深暗维度内容与机制，按上游发布切片移植。 | 52 |
| `dynamic_crosshair.hmod` | 0.1.1 | 26.3 | client | 根据目标、工具和可交互对象动态改变或隐藏准星。 | 35 |
| `elytra_contrails.hmod` | 0.1.2 | 26.3 | both | 在鞘翅翼尖生成可配置颜色和形状的飞行尾迹。 | 27 |
| `energymeter.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 能源计量器与 FE 能量测量工具；上游 clean-room 自述约 76% parity。 | 8 |
| `excessive_utilities.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Excessive Utilities 的实用机器与工具；上游自述约 55% parity。 | 4 |
| `expandedae.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Expanded AE 的 AE2 扩展样板和合成存储内容；上游自述约 64% parity。 | 6 |
| `fallingtrees.hmod` | 0.4.0 | 26.3 | both | 砍断树的基部后让整棵树倒下。 | 7 |
| `farmingforblockheads.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 农贸市场、种子交易与农业便捷方块；上游自述约 91% parity。 | 7 |
| `fuelgoeshere.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 燃料槽与附近设备的燃料自动供给；上游自述约 95% parity。 | 5 |
| `functionalstoragecreateaero.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Functional Storage 与 Create/Aero 的存储集成；上游自述约 74% parity。 | 7 |
| `galaxy_physics.hmod` | 0.1.0 | 26.3 | both | 玩家死亡后的布娃娃物理，并允许右键抓取和拖动。 | 33 |
| `gliders.hmod` | 0.1.4 | 26.3 | both | 滑翔伞、滑翔飞行与营火/火焰/岩浆热气流。 | 51 |
| `gtceu.hmod` | 0.2.1 | 26.3 | both | GregTech CEu Modern 的蒸汽链：固体锅炉、蒸汽涡轮和电动研磨机。 | 30 |
| `hardenedarmadillos.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Hardened Armadillos 的犰狳内容与材料；上游自述约 97% parity。 | 0 |
| `hellish_trials.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Hellish Trials 的挑战与相关内容；上游自述约 97% parity。 | 7 |
| `immersiveengineering.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Immersive Engineering 的早期 clean-room 工业切片；上游自述约 34% parity。 | 8 |
| `integratedterminals.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Integrated Terminals 的集成终端与存储交互；上游自述约 63% parity。 | 8 |
| `invtweaks.hmod` | 0.1.10 | 26.4.1 | both | 背包与容器界面的整理、排序及 HUD 调整。 | 61 |
| `ironfurnaces.hmod` | 0.2.30 | 26.3 | both | 多等级铁炉、升级与熔炼功能。 | 108 |
| `itemcollectors.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 收集附近掉落物的物品收集器方块；上游自述约 88% parity。 | 10（1 ignored） |
| `kotost_firstperson.hmod` | 0.3.0 | 26.4.1 | client | 第一人称显示自己的身体和手持物，并优化鞘翅滑翔视野。 | 0 |
| `kotost_handlight.hmod` | 0.1.1 | 26.3 | client | 手持火把或发光方块时提供动态光照。 | 8 |
| `let_me_despawn.hmod` | 0.1.1 | 26.3 | server | 让捡起或装备物品的怪物重新可以自然消失。 | 0 |
| `mahoutsukai.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Mahou Tsukai 魔法内容；上游 clean-room 移植自述约 64% parity。 | 7 |
| `megacells.hmod` | 0.2.0-alpha.1 | 26.4.1 | both | MEGA Cells 的大容量 AE2 存储元件；上游自述约 68% parity。 | 8 |
| `mekanisticrouters.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Mekanistic Routers 的机器路由和物流组件；上游自述约 74% parity。 | 6 |
| `mffs.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 模块化力场系统 MFFS；上游 clean-room 自述约 68% parity。 | 2 |
| `minecolonies.hmod` | 0.2.31 | 26.3 | both | 用市政厅建立殖民地，让市民加入并自动务农。 | 188 |
| `mns.hmod` | 0.1.5 | 26.3 | both | Moog's Nether Structures 的下界结构数据驱动切片。 | 6 |
| `mob_grinding_utils_horizon.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Mob Grinding Utils 的刷怪塔与掉落物处理设备；上游自述约 80% parity。 | 5 |
| `mysticalautomation.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Mystical Agriculture 的自动化集成；上游自述约 78% parity。 | 8 |
| `mysticalcustomization.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Mystical Agriculture 的自定义配置与扩展内容；上游自述约 80% parity。 | 5 |
| `old_animations.hmod` | 0.1.0 | 26.4.1 | client | 1.7 旧版剑格挡、进食时出拳及拉弓时出拳动画。 | 2 |
| `oritechsablecompat.hmod` | 0.2.0-alpha.1 | 26.4.1 | both | Oritech 与 Sable 的兼容层；上游自述约 74% parity。 | 6 |
| `oritechthings.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Oritech Things 的附加机器和组件；上游自述约 68% parity。 | 7 |
| `pipez.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 物品、流体、能源和气体管道；上游自述约 78% parity。 | 7 |
| `powah_horizon.hmod` | 0.1.0 | 26.4.1 | both | Powah 的发电机、反应堆、能量单元、线缆、末影网络与无线充能。 | 0 |
| `productivemetalworks.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Productive Metalworks 的金属加工机器；上游自述约 72% parity。 | 7 |
| `railcraft.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Railcraft Reborn 的铁路设备；上游 clean-room 自述约 36% parity。 | 5 |
| `rechiseled.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Rechiseled 的方块变体与转换系统；上游自述约 93% parity。 | 9 |
| `rechiseled_chipped.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Rechiseled 的 Chipped 装饰方块兼容；上游自述约 85% parity。 | 5 |
| `refinedstorage_curios_integration.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Refined Storage 与 Curios 饰品栏的集成；上游自述约 75% parity。 | 16 |
| `refurbished_furniture.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | MrCrayfish's Refurbished Furniture 家具；上游 clean-room 自述约 54% parity。 | 7 |
| `relics.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Relics 饰品与能力；上游自述约 60% parity。 | 9 |
| `reliquary.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Reliquary Reincarnations 圣物与物品；上游自述约 66% parity。 | 9 |
| `reliquified_artifacts.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Reliquified Artifacts 饰品扩展；上游自述约 52% parity。 | 8 |
| `seedheart.hmod` | 0.1.4 | 26.4.1 | both | 可升级的作物生长加速器，消耗种子加快附近农田生长。 | 6 |
| `sfm.hmod` | 0.2.28 | 26.3 | both | Super Factory Manager 的工厂自动化管理与执行。 | 174 |
| `silkspawner.hmod` | 0.1.1 | 26.4.1 | both | 用精准采集移动刷怪笼并保留生物和设置，物品内显示 3D 生物模型。 | 0 |
| `simplemagnets.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | 磁铁、反磁铁与无线线圈；上游自述约 86% parity。 | 9 |
| `simulatedcoasters.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Create: Coasters Simulated 的轨道与过山车切片；上游自述约 36% parity。 | 7 |
| `solcarrot.hmod` | 0.2.9 | 26.3 | both | Spice of Life: Carrot Edition 的饮食多样性与生命提升。 | 43 |
| `sophisticateditemactions.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Sophisticated 系列的高级物品操作；上游自述约 72% parity。 | 9 |
| `sophisticatedstorage.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Sophisticated Storage 的高级存储方块与升级；上游自述约 74% parity。 | 10 |
| `sophisticatedstoragecreateintegration.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Sophisticated Storage 与 Create 的集成；上游自述约 60% parity。 | 5 |
| `stevescarts.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Steve's Carts 的动力矿车与模块；上游自述约 42% parity。 | 5 |
| `struts.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Strut Your Stuff 的支撑柱和装饰结构；上游自述约 68% parity。 | 5 |
| `utilityvest.hmod` | 0.1.18 | 26.3 | both | Utility Vest 工具背心及附加存储/能力。 | 72 |
| `wits.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Wits 的无线与物流工具；上游自述约 98% parity。 | 16 |
| `bellsandwhistles.hmod` | 0.3.15 | 26.3 | both | Bells & Whistles 的 36 个车站、地铁和列车装饰方块，含抓杆与台阶。 | 35 |
| `extradisks.hmod` | 0.2.33 | 26.3 | both | Extra Disks 为 Refined Storage 增加的存储磁盘和元件。 | 60 |
| `quarryplus.hmod` | 0.2.41 | 26.3 | both | FE 供能采石场，开采有界 3×3 竖井并收集掉落物。 | 141 |
| `vastbackpacks.hmod` | 0.3.1 | 26.3 | both | 18 至 54 格背包，安装 Vast Depths 后可分页扩展到 180 格。 | 7 |
| `waypoints.hmod` | 2.0.0 | 26.3 | client | 用 N 创建、M 管理路径点，并在世界中显示名称与距离。 | 24 |
| `productivetrees.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Productive Trees 的果树与木材内容；上游自述约 64% parity。 | 8 |
| `easy_villagers.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Easy Villagers 的村民交易、繁殖和职业便捷功能；上游自述约 78% parity。 | 9 |
| `ae2wtlib.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | AE2WTLib 无线终端与 AE2 附加工具；上游自述约 66% parity。 | 10 |
| `christmas_village.hmod` | 1.0.0 | 26.3 | server | 世界出生点附近每个世界生成一次的雪地圣诞村和大型装饰树。 | 5 |
| `enhancedvisuals.hmod` | 1.0.4 | 26.3 | client | 受伤血液、心跳、爆炸和雨水等视觉反馈，并带独立模糊着色器。 | 30 |
| `horizon_hammers.hmod` | 0.2.3 | 26.4.1 | both | Just Hammers 锤子，可按等级进行 3×3×1 至 5×5×5 范围挖掘。 | 3 |
| `merequester.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | ME Requester 自动维护 AE2 合成请求；上游自述约 68% parity。 | 6 |
| `safespawn.hmod` | 0.4.0 | 26.3 | both | 把新玩家生成在安全位置。 | 5 |
| `yungsextras.hmod` | 0.2.10 | 26.3 | both | YUNG's Extras 的沼泽和沙漠装饰结构模板，共 11 类、62 个模板；WASM 保留模板与纯逻辑供 `/place template` 手动放置，原生构建保留 11 类自动特征。 | 45（4 ignored） |
| `cataclysm.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | L_Ender's Cataclysm 的 clean-room alpha 切片；上游自述约 48% parity。 | 4 |
| `pneumaticcraft.hmod` | 0.2.21 | 26.3 | both | PneumaticCraft: Repressurized 的气动机械与装置，按上游发布切片移植。 | 166 |
| `mcwbridges.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Macaw's Bridges 的桥梁和桥段方块；上游自述约 95% parity。 | 6 |
| `shared_soul.hmod` | 1.0.0 | 26.4.1 | server | 合作共享生命、饥饿、背包、护甲、经验和状态效果，一人死亡则全员死亡。 | 32（1 ignored） |
| `moderndynamics.hmod` | 0.2.22 | 26.3 | both | Modern Dynamics 物品管道与提取附件，每 40 tick 传输物品。 | 56 |
| `forbidden_arcanus.hmod` | 0.1.0-alpha.1 | 26.4.1 | both | Forbidden Arcanus 的 clean-room 内容，自述约 72% parity；两项配方结果钩子受现行 API 限制未移植。 | 5 |
| `chisel.hmod` | 0.2.70 | 26.3 | both | Chisel Reborn 凿子与 65 个方块家族的原地转换；客户端创意标签诊断命令未移植。 | 231 |

## 构建与回归

在独立 NCLR worktree 中先用 `scripts/prepare-horizon.sh` 以新的 `HORIZON_DIR` 准备引擎，然后从该
worktree 根目录运行：

```sh
python3 mods/horizon100different/build.py \
  --engine /absolute/prepared-engine \
  --tool /absolute/cargo-horizon-mod \
  --verifier /absolute/nclr-wasm-verify \
  --output /absolute/new-output-directory --test
```

`build.py` 从 `origins.json` 读取清单，验证 100 个 ID、包内 manifest、资源、LICENSE/NOTICE 和 WASM
SHA-512，并对每个包单独执行加载注册。`compat.py` 可对已校验的离线签名社区快照做加载前后对照。
