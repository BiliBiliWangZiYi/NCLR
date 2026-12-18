# 服务端交易刷新 API（`TradeCycling`）

对应引擎补丁：`patches/nclr-engine-2da1c007.patch`（NCLR issue #55；main 的
`0074-nclr-trade-cycling.patch` 语义已移植进 2da1c007 的单一引擎补丁，旧 0074 补丁
不用于本分支）。

## 用途

Trade Cycling 一类的服务端模组需要在玩家打开村民交易界面时重新生成当前这一级的交易，并把新报价推送给打开界面的客户端。原有 ABI1 商人物 API 只能改未打开交易界面的村民或 LAN 访客的会话；主机自己打开的交易界面（`mob.extra.flag2`）会被 `merchant_write` 拒绝，也没有重新生成并推送 `MerchantOffers` 的入口。

本补丁新增服务端导入 trait：

```rust
pub trait TradeCycling {
    fn can_cycle_trades(&self, player: PlayerRef) -> bool;
    fn cycle_trades(&mut self, player: PlayerRef) -> bool;
}
```

它作为 `ServerHost` 的 supertrait 暴露，服务端模组可通过已有 `host: &mut dyn ServerHost` 直接调用；`mod_api::prelude::*` 与 `mod_api` 根也会导出 `TradeCycling`。

## 行为

玩家必须是该开放交易对应的玩家：主机自己的交易窗口，或 LAN 访客自己的交易窗口。`can_cycle_trades` 只读，`cycle_trades` 在条件不满足时不会改动任何状态。

`can_cycle_trades(player)` 为 true 需要同时满足：

- `player` 是当前有效、在线的玩家句柄（陈旧/UUID 不匹配的句柄返回 false）。
- 该玩家有打开的村民交易界面，且对应 mob 仍在当前 `mobs` 中。
- 交易 mob 是存活的 **Villager**（不是流浪商人或其他种类）。
- 交易会话是村民会话（`session.villager`），且 `session.xp <= 0`。
- 村民有 **JOB_SITE** memory（当前引擎中对应 `mob.extra.home.is_some()`）。

`cycle_trades(player)` 在上述条件成立时：

1. 用 `trading.set_for(profession, level)` 取得当前等级的交易集，并调用与 `AbstractVillager.getOffers()` 相同的 `Game::offers_from_set`（使用世界 `rand_sequences`）生成新报价；不改变村民的职业、等级、变体、经验或位置。
2. 把新报价放回当前打开的交易会话，调用 `session.update_special_prices()`，并追加 `merchant::Event::OffersRefreshed`。
3. 对 LAN 访客通过 `lan_trade_edit` 更新会话并重发 `MerchantOffers` 与容器内容；对主机自己打开的界面直接更新其会话（并修正滚动/焦点范围），本地界面立即使用新报价。
4. 返回 true 表示已成功刷新；条件不满足、会话已消失或刷新失败返回 false，且不产生部分修改。

这是只读条件检查 + 单次重生成；`can_cycle_trades` 不抽取随机数、不改变界面或存档。
2da1c007 的 `merchant_sync_out`/`interact_trader` 语义是“界面打开期间村民就是 live
offers 的持有者”（`The mob owns the live offers even while a menu is open`），因此本
移植在更新开关交易会话的同时把新 offers 也写回村民（host 窗口直接同步；LAN 访客经
`lan_trade_edit`/`merchant_update` 同步），关闭界面后保持新报价；之后的存档/读档沿用
既有交易数据规则。

## ABI 与兼容性

- 新 trait 作为两个追加 import 加入 **2da1c007 当前 2071 项** import 表之后：
  `TradeCycling.can_cycle_trades` 为 **2071**，`TradeCycling.cycle_trades` 为
  **2072**（合并前本分支最后一项是 id 2070
  `ResourceHandler<FluidResource>::backing`；main 树曾用的 1472/1473 是旧 1472 项表上
  的编号，在本树不适用）。
- 旧 import **0..2070 全部不变**（更早的 frozen 0..1471 也逐一保持）；生成器的
  `numbered_imports` 把 `TradeCycling` 两个调用固定排在所有既有和非 frozen 调用之后。
  `legacy_abi1.json` 的冻结布局/映射、旧回调顺序、`MOD_ABI=1` 均未改动。旧模组无需重编。
- 该扩展只增加 host 方法和一个非 Wire 的 trait，不增加 Wire 类型，因此不产生新的 wire layout/profile；现有 `legacy_abi1` 冻结布局（7170628247135325645）继续服务旧模组。无需新增其它 profile。
- 使用本 API 的模组需要用含 `TradeCycling` 的新 SDK 重新编译；旧 SDK 模组仍可按 ABI1 兼容加载。

## 限制

- 只刷新**当前等级**的交易集；不会重建 1..当前等级的全部交易，也不改变等级/经验。
- 只支持村民（有 JOB_SITE）且尚未获得交易经验（`xp <= 0`）；流浪商人、其他实体、已获得经验的村民返回 false。
- 只影响当前已打开的交易会话；玩家没有打开对应交易界面时无法凭空刷新。
- 主机窗口只在本机作为集成服务器运行时可用；远程专用服务器只有访客会话。该 API 不新增网络自定义包，也不改变现有 `MerchantOffers`/容器协议。
- `PlayerRef` 必须来自当前服务器世界；陈旧或不匹配的句柄会被拒绝。
