# Legacy PvP (1.8) 模组

`mods/legacy-pvp/legacy_pvp.hmod` 是一个仅客户端的 Horizon 模组，面向 Hypixel
Bed Wars 这类“服务端已按 1.8 处理现代客户端”的 1.8 兼容服务器。它不伪装协议版本、
不改卡包/客户端版本，也不发自定义网络包。

## 它做什么

1. **剑可以右键格挡**：注册一个 `ItemPart` 到原版物品标签 `minecraft:swords`，
   对 `can_perform_action` 的 `shield_block` 能力回答 `true`。这样即使服务器没有给
   剑下发 `blocks_attacks`（或客户端只负责预测），引擎也会给剑 72000 tick 的
   `UseAnimation::Block` 和格挡状态；右键使用路径会把这次 UseItem 发给服务器。
   Hypixel 的 1.8 战斗逻辑因此把它当作剑格挡处理（含 1.8 的爆炸减伤）。
2. **隐藏攻击冷却指示器**：`hotbar_attack_indicator_progress` 返回 1（满蓄力）；
   另外在 `client_tick_pre` 中，只要世界开着就把原版 Attack Indicator 临时设为
   `Off`，连没有 mod hook 的准星模式也一并隐藏。进入世界前的值会保存，离开世界或
   通过 Options → Mods 关闭模组时恢复；若在世界内强杀游戏，选项可能保持 `Off`。

Hypixel 服务端本来就不要求现代客户端蓄力，也不限制连点；因此“攻击无间隔”来自
Hypixel 的 1.8 规则，不需要也不能由客户端模组单方面修改。这个模组只去掉本地的冷却
指示器和冷却表现。

## 第一人称 1.8 外观

引擎 26.3 自带 **Options → Horizon Settings… → PvP & HUD → Combat feel → Legacy
(1.8.9)**，提供完整的 1.8 第一人称持物/举剑格挡姿势与挥击表现（以及可选的 1.8 击打
音效）。本模组不重复实现它；需要完整外观时把该选项设为 Legacy。该选项只改画面，
不改变发往服务器的内容。

## 用的现有 API，没有扩引擎

- `Registrar::item_part_tag("minecraft:swords", …)`
- `ItemPart::can_perform_action` → `shield_block`
- `ClientHost::set_client_option(ClientOption::AttackIndicator, Int(0))`
- `Hooks::hotbar_attack_indicator_progress`
- `Hooks::client_tick_pre`

没有新 host import、没有新 hook、没有新 wire 类型；所以没有引擎补丁或 std 变更。
模组构建于当前 2da1c007 引擎的 1.99.1 wasm 工具链，产物：

- `mods/legacy-pvp/legacy_pvp.hmod`，3,610,019 bytes
- SHA-256 `e2b9cd625c7f6846da0d96300a9460ea8a4e95db71ad61bd0df46308692cc03d`

## 验证

本机（Windows host，debug verifier，当前 `ios/wasm-std`）：

```text
nclr-wasm-verify ios/wasm-std mods/legacy-pvp/legacy_pvp.hmod
→ package linking, API and initialization passed for 1 packages
cargo-horizon-mod check mods/legacy-pvp/legacy_pvp.hmod --json
→ {"ok":true,...}
```

CI 的 `Verify Legacy PvP (1.8) mod loads` 步骤会重复加载检查。真机/游戏内格挡与
Hypixel 对局仍需设备验收；本机无法联网启动 Hypixel。
