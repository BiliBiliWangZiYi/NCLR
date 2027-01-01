# CraftEngine Client for Horizon (Minecraft 26.3)

[中文说明](#中文说明) · [English](#english) · [Differences from the original](#differences-from-the-original) · [署名与许可证](#署名与许可证--credits-and-licence)

将开源服务端插件配套客户端模组 **[CraftEngine Client](https://github.com/Xiao-MoMi/craft-engine-client-mod/tree/fabric/26.3)**（上游分支 `fabric/26.3`，版本 `26.9`（commit `0fbbcf8bf9`），作者 **jhqwqmc**）移植到 **Horizon（Rust 版 Minecraft `26.3`）** 的原生客户端模组（mod id `craftengine`，crate `mod-craftengine`）。许可证沿用上游 **GPL-3.0-only**（见 `LICENSE`、`NOTICE`、`PORT.md`）。

> **运行平台提醒**：本模组不是 Java 版 Fabric 模组，不能放进普通 Java 版 `.minecraft/mods`。Horizon `.hmod` 是针对精确锁定构建的原生模组包（本构建锁定如下），由 Horizon 启动器在本机编译加载：
> - `game = "26.3"`
> - `horizon = "c666da0ce8ba97d5542e9d321d40f9df10455e29"`
> - `mixins = "4b21053b491513f3991272cca1898e39889de06c"`
>
> 本模组面向安装 **CraftEngine 服务端插件** 的 **Java Paper / Leaf** 服务器；它不是 Horizon 原生服务端模组，因此 `horizon-mod.toml` 保持 `side = "client"`（官方构建时关于 registry content `side = "client"` 的提示属于预期）。

## 中文说明

> **多人服务器规则警告 / Multiplayer warning**：`enable-client-custom-block` 与 `enable-cancel-block-update` 等影响方块表现或方块更新行为的选项**默认均为关闭**，且仅在服务端主动安装并握手 CraftEngine 时生效；但部分服务器或反作弊系统可能不允许客户端修改方块更新/物理表现。加入服务器前请阅读并遵守服务器规则；本模组不会绕过服务端 opt-out。

### 已实现功能

- **完整 `craftengine:*` 自定义协议**：
  - 上行：`craftengine:handshake`（协议版本 1 + 方块状态总数）、`craftengine:enable_client_custom_block`（vanilla 状态数 + 方块状态总数）、`craftengine:cancel_block_update_request`（空负载）。
  - 下行：`craftengine:visual_block_state_batch_start` / `craftengine:visual_block_states`（精确 little-endian Java `BitSet` 稀疏编码，未置位补 `-1`，批次状态机与上游一致）/ `craftengine:visual_block_state_batch_finished` / `craftengine:cancel_block_update_response` / `craftengine:creative_mode_tab_items`（`ADD`/`CLEAR`/`SET` 动作与 `ItemStack.OPTIONAL_STREAM_CODEC` 非分隔编码解析，支持网络 NBT 与 `!组件` 移除标记）。
  - 发送使用 Horizon 官方 `host.send_packet`（vanilla `minecraft:custom_payload` 封装），不走需要预协商 epoch 的 `send_payload_to_server`，因此可与未在 Horizon 注册原生 payload 的 Java Paper 插件正常收发。
- **服务端自定义方块映射**：默认声明 `10000` 个（可在 0–20000 间配置，重启客户端后调整声明数量生效）单状态占位方块 `craftengine:ce_custom_00000`…，通过自定义 `craftengine:visual` 方块状态模型类型、内置常驻资源包（`data/craftengine/packs/visuals`）与 `instantiate_block_state_definition` 钩子把服务端映射到的 vanilla 视觉方块模型（含旋转、`uvlock`，从合并资源栈读取因此支持服务端材质包覆盖原版模型）应用到占位方块上。
- **视觉物理与音效同步**：通过 Horizon `BlockPart` 同步映射 vanilla 方块的摩擦系数（`friction`）、移动速度系数（`speed_factor`）、跳跃系数（`jump_factor`）与方块音效（`sound_type` 音效事件、音量与音调）。
- **创造模式物品栏**：接收服务端下发的 `creative_mode_tab_items` 包，填充 `CraftEngine` 创造页签（id `craftengine:tab`，图标 `minecraft:nether_star`），支持 ADD / CLEAR / SET 三种更新模式与断开连接清空。
- **配置、原生设置页与指令**：
  - YAML 配置文件 `<实例目录>/config/craftengine/config.yml` 与上游 5 个键名和默认值完全兼容（支持注释、单双引号、CRLF、`yes/no/on/off`、畸形值保留旧值并警告、原子 `.tmp` 重命名写入与损坏回退）。
  - 游戏内 **选项 -> 模组 -> CraftEngine Client**（Horizon 原生 `SettingSpec` 设置页）提供 4 个开关与 `server-side-blocks` 范围滑块，改动即时保存并同步到宿主；替换上游 Mod Menu + Cloth Config 依赖。
  - 客户端指令：`/craftengine-client reload` 与 `/cec reload`（从磁盘重载配置并发送多语言成功提示）；额外扩展 `/craftengine-client settings` 与 `/cec settings`（直接打开本模组原生设置页）。
- **中英文文案**：完整内嵌并随包附带 `en_us` 与 `zh_cn` 上游 18 键语言文件（含 `craftengine.reload.success`、设置页标题与提示、断连提示），通过 `set_translations` 注册到 Horizon 语言表。

### 安装与构建

**通过 GitHub Release 安装（源码 `.hmod` 包，Horizon 按本机 pin 编译）**

```bash
horizon-launcher mods add-github https://github.com/tianyasura8/CraftEngine-Horizon/releases/tag/v0.1.0 --trust-native-code
# 后续更新：
horizon-launcher mods update-github craftengine
```

也可下载 Release 的 `craftengine.hmod` 放入游戏实例目录 `horizon-native-mods/`，并在启动器 **Settings > Native mods** 中针对目标 pin 构建后启动。

**从源码构建与验证**

```bash
export RUSTUP_TOOLCHAIN=1.99.1 CARGO_BUILD_JOBS=2
cargo test --lib -j 2
cargo clippy --all-targets -- -D warnings
cargo horizon-mod check --uses
cargo horizon-mod build
cargo horizon-mod check target/horizon-mod/craftengine.hmod
```

本仓库提交 `native-build.log` 记录了完整的测试、clippy、官方 check 和 `.hmod` 构建输出（52 个单元测试全过、clippy `-D warnings` 零告警、`check` 与原生构建通过，Nightly 兼容性为 `portable`）。

## Differences from the original

以下行在 `PORT.md` 中的状态均非 `done`（所有行都尚未在运行中的 Horizon 客户端里对真实 CraftEngine 服务器完成真机试玩核验，因此不虚标 `done`）。每条对应 ID 与原因如下：

- **B1**（`adapted`）：上游占位方块注册名为 `craftengine:custom_<i>`；Horizon 引擎对声明方块按 ID 字典序排序，为保证全局状态 ID 连续且严格按数字顺序递增，本移植使用 5 位补零的 `craftengine:ce_custom_00000` 起命名。占位方块不生成物品、`occludes` 关闭以免错误遮挡邻面，因此完整碰撞箱/视觉形状继承不如原版逐项字段复制（详见 B5）。
- **B2**（`adapted`）：上游在配置阶段（configuration START）发送 `handshake`；Horizon 的 `send_packet` 只在 Play 阶段（`remote.joined` 且未处于 `reconfiguring`）可用，因此改为在进入 Play（登录/世界加载）时发送，并在收到视觉映射前每 20 tick 做一次有界重试（最多 20 次）。上游 `enable_client_custom_block` 与 `cancel_block_update_request` 的严格 `if / else if` 互斥分支保持一致（两者同时开启时只发前者）。
- **B3**（`coded`）：视觉方块状态批次解码、BitSet 稀疏值与状态机逻辑完整实现并通过单测，但未在真实 Paper 服务器报文流下实机验证（`client_packet` 中收到的批次在 `batch_finished` 后一次性提交映射表）。
- **B4**（`adapted`）：Horizon `BlockStateModelPick::Model` 每个方块状态只支持绑定一个模型，原版 `multipart` 多个同时匹配的模型无法叠加渲染，仅取第一个匹配模型；带权重的 `variants` 确定性取首个模型。模型实例化时会从资源重载阶段缓存的全量原版 blockstate JSON 中按映射惰性解析（不依赖重载 `prepare` 时映射已到达）；晚到的 `visual_block_states` 批次会立即更新内部模型映射表与物理缓存，但 Horizon SDK 无公开客户端模型重烘焙触发接口，新映射要重进世界或触发一次客户端资源重载后才完整反映到已烘焙模型。
- **B5**（`adapted`）：通过 `BlockPart` 同步了 `friction`、`sound_type`（含音量/音调）、`speed_factor` 与 `jump_factor`；上游复制的完整碰撞/交互/遮挡形状（`VoxelShape`）、发光亮度（`lightEmission`）、标签（tags）和局部方块行为（水浸交互、骨粉等）在 Horizon 无对等客户端覆盖能力，不做虚标（客户端碰撞箱仍基于石头模板，方块交互仍由 Java 服务端权威裁决）。
- **B6**（`adapted`）：`cancel_block_update_response` 只改内存运行标志（开启 `enableCancelBlockUpdate` 与 `serverInstalled`）且不写回 YAML、断连重置的行为与上游完全一致；但上游 Mixin 取消的 `tick`、`randomTick` 参数是服务端 `ServerLevel`，在连接 Java Paper/Leaf 服务器时 Horizon 客户端本来就不会像 Fabric 客户端那样执行 `ServerLevel` 方块逻辑，`updateShape` / `neighborChanged` / `updateNeighbourShapes` 的客户端预测取消也不存在 1:1 的 `BlockStateBase` 客户端注入点。请求包发送与内存状态机照常实现。
- **B7**（`adapted`）：创造栏物品支持常用组件编解码（自定义名/物品模型字符串、Lore、Rarity、附魔闪光、CustomModelData 四列表、TooltipDisplay、染色颜色、数量/最大堆叠/伤害等整数组件、Unit 组件、 enchantments 精确消费、药水效果等）；若物品携带 `src/item_wire.rs` 未实现 wire 布局的罕见组件，会整包安全中止并打印错误（与上游 catch 异常后打 warn 一样不会错位或崩溃，但该包物品不会入栏）。另外上游用原版 `ItemStack` 反序列化可支持全部组件，本移植的组件子集相对更窄。
- **B8**（`coded`）：配置文件键名、默认值和容错规则与上游兼容，并额外将 `server-side-blocks` 限制在 `0..=20000`（包内预生成 20000 个 blockstate 文件的安全上限，上游 Java 可动态声明任意数量；配置超过上限会被夹紧并告警）。尚未在真机中触发磁盘配置重载核验。
- **B9**（`adapted`）：用 Horizon 原生设置页替代上游 Mod Menu + Cloth Config 界面（无 Cloth Config 专用自定义控件，`server-side-blocks` 使用 `f64` 滑块并在读取时四舍五入为整数）。`server-side-blocks` 改变占位方块声明数量需重启客户端生效（启动时 `blocks` 钩子只声明一次），其余开关与重载即时生效。
- **B10**（`blocked`）：`force-ghost-recipe-show-input-itemstack-count` 开关已完整实现于 YAML 与原生设置页，但 **Horizon 引擎目前无法修改配方书 ghost 物品的堆叠数量角标渲染**：`recipe_book.rs` 对 ghost 物品走 `ItemCall::Fake` 分支直接调用 `draw_item_model`，绕过 `item_icon_draw` 与物品角标装饰，且 `recipe_book_render` 钩子只暴露 `draw` / `rect` / `covers_menu`。这是已核实的 SDK 能力缺口。
- **B11**（`adapted`）：`disable-resource-pack-loading-screen` 通过 Horizon `reload_overlay` 钩子返回 `Flow::Cancel` 隐藏加载遮罩（效果等同于跳过资源包加载遮罩绘制，但非上游对 Mojang `LoadingOverlay` 的逐字节 Mixin 注入）。未在真机渲染中实测。
- **B12**（`coded`）：上游原有的 `/craftengine-client reload` 和 `/cec reload` 均实现；`settings` 子命令与指令打开设置页是本移植新增的便捷扩展（不改变上游指令行为），尚未在真机聊天栏执行核验。
- **B13**（`blocked`）：当创造栏物品列表变空或收到 `CLEAR` 时，上游会主动把玩家当前选中的创造页签切回原版默认页签；Horizon `ClientHost` 没有公开“编程切换当前选中创造页签”的接口，因此仅清空本页签物品显示（列表为空时自动回落标志已在内部计算并记录差异，玩家手动点切页签即可）。
- **B14**（`coded`）：中英文 18 键文案全部收录并注册到 `set_translations` 与包内 lang JSON；键名与上游完全一致。翻译内容未在真机切换语言界面截图核验。
- **B15**（`dropped`）：上游 Java `LoggerFilter`（过滤 Log4j `Missing model for variant:` 日志）被有意省略——Horizon 是原生 Rust 引擎没有 Log4j，且本移植为全部占位方块提供了 `craftengine:visual` 方块状态模型文件并使用 `ce_custom_` 命名，不会产生该类模型缺失日志噪音。

## English

Native Rust client companion port of `jhqwqmc`'s **CraftEngine Client** (`craft-engine-client-mod`, `fabric/26.3`, `0fbbcf8bf9`) for Horizon Minecraft `26.3`. Implements the `craftengine:*` custom-payload handshake, batched visual block state decoding, model and physics/sound remapping onto zero-padded placeholder blocks, creative mode tab item decoding, the 5-key YAML config at `config/craftengine/config.yml`, a native mod settings page (replacing Mod Menu + Cloth Config), `/craftengine-client reload` and `/cec reload` (plus `settings`), a built-in blockstate resource pack, and `en_us`/`zh_cn` translations.

**Multiplayer warning**: `enable-client-custom-block` and `enable-cancel-block-update` both default to **off** and only activate against servers running CraftEngine, but some servers or anticheats may disallow client-side block-update or physics changes. Check server rules before enabling them. This mod never bypasses server opt-out.

**Key differences**: See the **Differences from the original** section above for every non-`done` ID (`B1`, `B2`, `B3`, `B4`, `B5`, `B6`, `B7`, `B8`, `B9`, `B10`, `B11`, `B12`, `B13`, `B14`, `B15`). In particular: Play-phase handshake timing with bounded retries (`B2`); zero-padded `ce_custom_` block IDs instead of `custom_<i>` (`B1`); single-model-per-state approximation for multipart vanilla blockstates and deferred re-baking of late model batches (`B4`); subset of physical shape/tag overrides (`B5`); no `ServerLevel` tick mixin counterpart (`B6`); bounded item component decoder subset (`B7`); native settings page instead of Cloth Config (`B9`); recipe-book ghost item count rendering blocked by Horizon SDK (`B10`); no programmatic selected-creative-tab setter in SDK (`B13`); Java Log4j filter intentionally dropped (`B15`).

## 署名与许可证 / Credits and Licence

- 本项目为 **GPL-3.0-only**，源码公开于 <https://github.com/tianyasura8/CraftEngine-Horizon>。
- 上游客户端模组：**CraftEngine Client** by **jhqwqmc** and CraftEngine contributors（<https://github.com/Xiao-MoMi/craft-engine-client-mod>，GPL-3.0）。
- 服务端插件与协议：**CraftEngine** by **Xiao-MoMi** and contributors（<https://github.com/Xiao-MoMi/CraftEngine>）。
- 模组图标 `icon.png` 与语言文案来自上游项目。原作者不为本移植背书；本移植问题请提交到本仓库 Issues。
