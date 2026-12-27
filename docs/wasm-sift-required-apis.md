# The Sift 所需 WASM 接口清单

本清单来自 The Sift（Mielon's The Sift 2.0.7，命名空间 `the_sift`）移植到 NCLR V2.2.0 / Horizon WASM 后的实测与只读盘点。当前版本已注册 121 个方块、166 个创造物品、11 个群系、21 个结构与 13 个实体类型，但以下能力在 WASM 侧仍缺少接口，无法 1:1 还原原版；清单只记录需求与建议契约，不代表这些 API 已存在。

## 1. 自定义 FeatureType / 自定义配置特征

**现状与阻塞**：`crates/horizon-mod-vocab/src/parts/features.rs` 的 `FeaturesRegistrar::add_feature_type` 在 WASM 侧直接 panic，并注明 "a wasm mod cannot register a feature type, only name one a native mod registered"。The Sift 的 67 个 `worldgen/feature`、82 个 `placed_feature`（灰柳/蔓生柳树、地表花丛、菌毯斑块、悬垂根、地层边缘、独石碑、悬崖拱门、魂灵峡谷、化石、地表/洞穴脓液湖与泉、洞穴地质等）因此不会在 WASM 内容包中运行，当前只能用 `oregen.rs` 的程序化方块近似。

**建议最小接口**：

- 让 WASM 模组可以声明一个配置特征类型（类型 id、配置字段 schema、放置回调），并接收放置请求。
- 或退一步提供声明式特征模板（树、斑块/矿脉团、液体池/泉、悬挂根、地层边缘、化石），由数据包 JSON 参数驱动、引擎内执行，无需回调 WASM。
- 放置接口需要能读写体素、读取种子/群系/高度图/方块标签，并受 `ensure_can_write` 与随机源约束（与现有 native `ModFeature` 契约一致）。

## 2. 自定义 BiomeSource / 多噪声群系参数

**现状与阻塞**：维度配置目前使用的是 `BiomeSourceKind::Points`（11 个群系靠气候点最近邻分配到 `src/biomes.rs`），无法载入原版 The Sift 的 11 个群系多噪声气候参数、洞穴群系深度分布与群系选择器；洞穴群系只能靠手工调 depth 近似。

**建议最小接口**：

- 允许 `BiomeSourceKind` 接受原版 `minecraft:multi_noise` 的 biome parameter list（可直接消费内容包内 `worldgen/biome` 与多噪声参数），或提供 WASM 可注册的自定义 BiomeSource 回调。
- 同步开放多维度的气候采样查询（供特征/结构放置时判断群系）。

## 3. 自定义世界时钟 / 潮汐时间轴

**现状与阻塞**：原版 The Sift 维度有独立于主世界 `day_time` 的 `the_sift:the_sift` 世界时钟（25200 tick）与 `thrive_tide` / `flow_tide` / `endure_tide` 三阶段及 `sift_tides` 时间轴。当前 WASM 只能读 `level.game_time`，无法定义按维度推进的自定义时钟、阶段事件或让客户端时间/天空表现同步。

**建议最小接口**：

- 按维度注册自定义时钟（周期、当前 tick、是否暂停）并允许读取；提供阶段切换或每 tick 推进回调。
- 或者允许在维度配置/数据包中声明世界时钟并在 host 暴露 `clock_id` 查询。

## 4. 非生物/特殊实体模板（船、裂隙、投射物、返回点）

**现状与阻塞**：当前 `data/the_sift/horizon/entity_type` 只有 12 个生物模板与 `the_sift:ichor_snowball`。原版还缺 12 个实体类型：`rift`、`mini_rift`、`siftite_return`、4 个 `*_boat` / `*_chest_boat`、`pollinator_projectile`、`scavenger_projectile`、`monarch_echo`、`monarch_summon_projectile`、`monarch_explosion_projectile`。WASM 目前不能定义非生物、非投掷物、带座位/箱子/返回点/区域触发逻辑的实体模板，船物品放下不会生成对应木船实体。

**建议最小接口**：

- 提供可数据声明的实体模板：`boat` / `chest_boat`（木种贴图、座位、箱子库存）、`area_effect_cloud`/`marker` 类区域实体（用于 rift / mini_rift / siftite_return 的触发半径与生命周期）、`throwable_projectile`（速度、重力、命中效果、穿透/爆炸/药水效果）。
- 或提供 WASM 自定义实体注册与 tick/碰撞回调（需同时开放实体 part/渲染绑定，见第 5 项）。

## 5. WASM EntityPart / 生物 Brain 与动画接口

**现状与阻塞**：WASM `wasm_goal` 只能读取 `&dyn Host` 与向队列写 `MoveTo` / `LookAt` / `SetTarget` / `AddDeltaMovement` / `Jump`，不能直接 `hurt` / `play_sound`；当前 The Sift 的 12 个生物只能靠 `server_tick` 的通用追击/近战/定时音波近似，无法还原原版目标组、阶段 Boss AI、GeckoLib 动画、驯服/繁殖/交易/潜行追踪/钻地等行为。

**建议最小接口**：

- WASM 侧可读写的 `EntityPart`（头/身体/四肢等部件变换与命中盒）或至少让 WASM 绑定原版实体模型部件。
- 生物 brain/Goal 回调：允许在 goal 内读写实体状态、造成伤害、播放音效、生成投射物/召唤物，或提供可注册的 tick/受伤/死亡/交互钩子与状态机。

## 6. 复杂投射物模板

**现状与阻塞**：`spawn_projectile_from_rotation` 目前以物品栈 + 原版模板发射（The Sift 只能借用 `the_sift:ichor_snowball`），缺少命中后的状态效果、爆炸、召唤、回声弹道等原版逻辑。原版需要 `pollinator_projectile`（花粉/口水）、`scavenger_projectile`、`monarch_echo`、`monarch_summon_projectile`、`monarch_explosion_projectile` 五种独立投射物及其命中/爆炸效果。

**建议最小接口**：

- 支持注册自定义投射物行为类型（id、渲染物品/粒子、重力/速度、命中实体/方块回调、AoE 半径、状态效果、召唤/爆炸参数），或允许 WASM 在投射物命中事件中接管结算。
- 命中事件需带投射物所有者、命中实体/方块与命中位置。

## 7. 附魔台燃料接口（次辉石替代青金石）

**现状与阻塞**：原版 `charoite` 可在附魔台替代青金石消耗并触发 `better_enchanter` 进度与容器文案（`container.the_sift.enchanting_fuel` / `charoite_used`）。当前 WASM 只能通过右键事件拦截附魔台或自己在背包扣物品，无法接入原版附魔台菜单的燃料槽、等级消耗与经验逻辑。

**建议最小接口**：

- host 级注册附魔台燃料（物品 id、每点消耗数量、优先级）或开放附魔台燃料槽读写与菜单点击钩子；让原版附魔台在选择附魔/扣除等级时调用。

## 8. 自定义结构类型与模板池 / 原生 NBT 生成

**现状与阻塞**：`level.generate_structure` 仅能调用引擎已知的结构类型；The Sift 的 21 个结构、296 个 NBT、17 个 `template_pool`、3 个 `processor_list` 无法完整拼装，`sculkers_lair` 使用的自定义结构类型 `the_sift:sculkers_lair` 与 `monarch_room` 模板池在当前内容加载器中不可用，只能用代码搭 11×11 祭坛、营地、穹顶近似。

**建议最小接口**：

- 让内容包声明的自定义结构类型/结构集/模板池被引擎加载并走原版结构生成管线；或提供 host API 直接按模板池/NBT 清单在指定位置拼装结构（含 jigsaw 连接与 processor）。
- 至少允许 `generate_structure` 接受已注册的自定义结构类型 id 并返回生成结果。

## 9. 密度函数 / 自定义区块生成器（P2，视第 2 项落地情况）

**现状与阻塞**：0.8.0 已将维度 `noise_settings` 切到 `the_sift:the_sift` 并保留旧材质重染兜底，但是否被 V2.2.0 内容加载器完整接受（56 个 `density_function`、29 个 `noise`、3 个 `carver`、`material_rule`）尚未实机验证。若仍需原生支持，目前 WASM 不能注册自定义 `ChunkGenerator` / density function / carver。

**建议最小接口**：

- 支持内容包 `worldgen/noise_settings` + `density_function` + `noise` + `carver` 完整加载；或提供 WASM 可注册的密度函数/区块生成器接口。

## 相关已有 PR

- 自定义传送门方块（`Host::register_portal_block`）已随 PR #112 合入 `main`，本清单不重复提出；The Sift 的 `sift_portal` 可迁移到该接口并去掉自写的 `portal_tick` 传送逻辑。
- 推荐优先级：① FeatureType / BiomeSource / 结构模板（世界生成）→ ② 非生物实体模板与复杂投射物 → ③ EntityPart / brain → ④ 自定义时钟与附魔台燃料。
