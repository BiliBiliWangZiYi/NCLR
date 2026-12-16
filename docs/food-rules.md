# 每玩家饱食规则（`FoodRules`）与同步

对应引擎补丁：`patches/0072-nclr-food-rules.patch`。

本功能让每个玩家拥有自己的饱食上限、疾跑阈值、回血门槛与和平难度饱和度上限；进食结算、`needs_food`/`can_eat`、自然回血、和平恢复、`food_level_changed` hook 回写、存档与客户端 HUD 都读取同一组规则。没有设置规则时保持原版行为（20 / 6.0 / 20 / 18 / 20.0），旧存档与旧模组无需改动。

## 数据模型与取值范围

```rust
pub struct FoodRules {
    pub max_level: i32,
    pub sprint_threshold: f32,
    pub saturated_regen_min_food: i32,
    pub natural_regen_min_food: i32,
    pub peaceful_saturation_cap: f32,
}
```

| 字段 | 原版默认 | 合法范围 | 语义 |
| --- | --- | --- | --- |
| `max_level` | `20` | `1..=20` | 饱食上限；进食把 `food` 截断到 `0..=max_level`，`needs_food` 为 `food < max_level` |
| `sprint_threshold` | `6.0` | 有限，`0.0..=20.0` | `has_enough_food` 为 `food as f32 > sprint_threshold` |
| `saturated_regen_min_food` | `20` | `0..=20` | 高饱和度快速回血的最低饱食值 |
| `natural_regen_min_food` | `18` | `0..=20` | 普通自然回血的最低饱食值 |
| `peaceful_saturation_cap` | `20.0` | 有限，`0.0..=20.0` | 和平难度饱和度恢复上限 |

各字段范围相互独立：阈值和上限可以高于 `max_level`，那只是让对应回血/疾跑路径无法达到；例如 `max_level: 6` 搭配默认的 `20`/`18` 回血门槛是合法的。规则不会随 `max_level` 自动缩放。

修改 `rules` 不会截断玩家当前的 `food`/`saturation`；降低上限后如果希望把当前值压到新上限，模组应自行调用 `player_set_food_level`。`player_feed`、实际进食、HUD 显示和 `needs_food` 会按新规则处理。

## 模组 API

`mod_api::FoodRules` 是可直接构造的 wire 类型，带 `Default` 与 `is_valid()`：

```rust
let rules = mod_api::FoodRules {
    max_level: 6,
    sprint_threshold: 4.0,
    saturated_regen_min_food: 6,
    natural_regen_min_food: 5,
    peaceful_saturation_cap: 6.0,
};
```

`PlayerRef` 上新增：

- `player.food_rules(host)` → `Option<FoodRules>`（两端可读）。服务端读取该玩家的规则；客户端读取本地玩家已有副本（未收到时是原版默认值）。玩家失效或不可用时返回 `None`。服务端与 `player_food` 一样，在 guest 的实体 body 尚未建立时返回 `None`。
- `player.set_food_rules(host, rules)` → `bool`（仅服务端）。规则无效、玩家失效/不可用/死亡时返回 `false` 且不写入。成功后写入玩家规则；当前 `food`/`saturation` 不变；仅改规则不会触发 `food_level_changed`（该 hook 仍只在饱食值变化时触发）。

现有食物接口全部随规则生效：`player.food(host)` 的判定相关方法 `needs_food`/`has_enough_food`/`can_eat`、`server.feed(...)` 等；`Player.causeFoodExhaustion` 与 `player_set_food_level`/`player_set_saturation` 这类原版“未截断”写入保持原语义。

**ABI 说明：** `PlayerFood` 与 `HealthInputs` 的字段布局没有改动，旧模组不会因尾随字段或字段位移而失效；规则通过新增的 `FoodRules` 类型和两个追加在冻结 import 表之后的 host 调用（id 1469/1470）暴露。`MOD_ABI` 仍为 1，`legacy_abi1.json` 未改动。客户端/HUD 模组读取规则请使用 `food_rules()`，不要假设 `PlayerFood` 带有上限字段。

## 服务端到客户端的自动同步

服务端 `set_food_rules` 的改动会通过可选的引擎通道自动送达客户端，不需要模组自己发包，也不修改原版 `ClientboundSetHealth` 布局：

- 通道：`horizon:food_rules`，版本 `"1"`，play 阶段、仅客户端方向、可选声明（`horizon:food_rules` 是保留通道，模组不能用同名声明）。
- 编码：五个规则字段（`max_level`、`saturated_regen_min_food`、`natural_regen_min_food` 为 VarInt；`sprint_threshold`、`peaceful_saturation_cap` 为 f32）；编码与解码都按 `is_valid()` 校验，拒绝越界值、截断数据和尾随字节。
- 服务端：`Guest.food_rules` 是回合间的权威副本，`turns` 在进入/离开 guest turn 时与 body 的 `FoodData.rules` 互相同步；`Hub::sync_player_state` 在首次同步、规则变化和重生后发送规则，并在同一帧的 `SetHealth` 之前发送。`Guest.sent_food_rules` 缓存上次发送值，因此首次同步会发送默认规则，客户端能清掉上一位玩家留下的非默认规则。
- 客户端：收到规则后存入 `Remote.food_rules` 并写入本地玩家的 `FoodData.rules`，不改写当前 `food`/`saturation`；之后 `SetHealth` 只更新生命/饱食/饱和度，不会覆盖规则。客户端进食预测与 `needs_food`/HUD 随即使用新规则。
- 单机、LAN 主机与专用服务器都运行同一套服务端代码；窗口/guest 通过内存连接或网络连接协商通道，因此单机窗口也会收到规则。
- 未协商通道的对端（原版客户端、旧版 Horizon/NCLR 客户端）不会收到规则包：服务端玩法仍按规则运行，但对方 HUD/预测保持 20 点模型。模组若需要让这类客户端也显示自定义上限，应自行使用模组 payload 通道同步；服务端 setter 本身不会向未协商通道的客户端发包。

## 存档与 LAN 数据

- NBT：顶层玩家 compound 增加可选键 `horizon:food_rules`，内容为 compound：`version: 1`、`max_level`、`sprint_threshold`、`saturated_regen_min_food`、`natural_regen_min_food`、`peaceful_saturation_cap`。
- 只有非默认规则才写入；规则恢复默认时删除该键，所以默认存档与旧存档保持原版布局。缺键、非 compound、错误类型或越界值读取时回退默认/被清洗到合法范围；未知字段忽略。
- 写入/读取走真实玩家存档路径（`save.rs` 的 `Level`/`player_tag`），LAN `playerdata`、跨服/交接 `import`、`arrivals` 导出和 `/data` 投影都随玩家数据一起携带规则。`Guest.food_rules` 在重生后保留。
- 服务端存档保留规则；打开旧存档读取默认值。原版或旧引擎客户端读取时 `horizon:food_rules` 是未知键，会被忽略。

## 玩法判定与 HUD

`FoodData`/`FoodRules` 覆盖：

- 进食：`FoodData::eat_properties`、`consume`、蛋糕、药水 `Eat`、饱和度效果与模组效果 tick、客户端预测 `remote_complete_using`。
- 判定：`needs_food`（进食与 `can_eat`）、`has_enough_food`（疾跑、Lunge）。
- 回血：高饱和度快速回血以 `saturated_regen_min_food` 为门槛；普通回血以 `natural_regen_min_food` 为门槛；和平难度饱和度以 `peaceful_saturation_cap` 为上限，饱食值恢复在 `needs_food()` 处停止。
- `food_level_changed` hook 回写仍截断到玩家 `max_level`；取消时恢复原值。
- 重生/新玩家加入：饱食值按当前规则的上限补满，饱和度取 `min(5.0, food)`；重生后客户端会重新收到规则。

HUD：

- 原生食物栏的图标数量改为 `(max_level.clamp(1, 20) + 1) / 2`：20 点仍是 10 格，6 点 3 格，奇数上限（如 7）4 格并保留半格图标；显示用饱食值截断到 `0..=max_level`，上限缩小时不会残留多余容器。抖动动画的分母使用截断后的显示饱食值；默认 20 时与原版逐字节一致（`HealthInputs` 未加字段）。
- HUD 模组仍通过 `health_hud` hook 接收原有 `HealthInputs`；需要规则时用 `local_player()?.food_rules(host)` 读取。
- 着色器状态 uniform 中 `currentPlayerHunger = food / max_food`（分母至少 1）、`maxPlayerHunger = max_food`，默认 20 与旧行为一致。
- **没有**新增独立的“隐藏原生食物行”开关：要完全自绘或隐藏原生行，使用现有的 `health_hud` 替换 hook（它替换整组状态行）。默认上限固定为 `1..=20`；超过 20 点需要多行 HUD/新的协议范围，未在本补丁中支持。
- 规则通道只同步 `FoodRules`；饱食值与饱和度仍走 `SetHealth`，未新增实时饱和度/消耗度流。原生 HUD 只用饱和度决定抖动，自定义饱和度条可读取 `HealthInputs.saturation` 与 `food_rules()`。

## 验证与限制

- 不设置规则时进食、疾跑、回血、和平恢复和 NBT 行为与原版一致。
- `max_level = 6` 时，5 点进食截断为 6，饱和度不超过 6；6 点时 `needs_food()==false`、`can_eat(false)==false`；配置较低回血阈值后低饱食状态按规则回血；`food_level_changed` 改写/取消仍遵守上限；存档/读档与旧存档回退已覆盖；HUD 在 20、6、奇数、1 以及异常上限下不越界、不残留。
- 兼容性：ABI 1 兼容契约保持（`MOD_ABI=1`，旧 import 0..1468 与 legacy profile 不变）；游戏逻辑要求主机与客户端都升级到带本补丁的版本才能享受自动规则同步，旧对端回退 20 点 HUD。
- 新模组需要使用包含 `FoodRules` 的 SDK 重新编译；按 ABI 1 兼容策略，旧 import/旧 profile 的模组无需改代码即可加载。
- 未提供 `food_rules_changed` 事件（客户端 HUD/模组可轮询 `food_rules()`）；未提供客户端本地 setter；未改变 `PlayerFood` 快照字段。
