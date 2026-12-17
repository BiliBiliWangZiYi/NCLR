# TouchController 触控模组（.hmod）

把 [TouchController](https://github.com/TouchController/TouchController)（Fabric/NeoForge/Forge，LGPL-3.0-or-later）的触控系统移植成 NCLR 的 `.hmod`。上游是 Java + Jetpack Compose 的 UI，Horizon 的引擎是 Rust，模组只能通过模组 API 重写，所以这里是**按功能重写**，不是逐行翻译。

## 组成

| 部分 | 位置 | 作用 |
| --- | --- | --- |
| 模组 API 钩子 `touch_input` | `crates/horizon-mod-vocab/src/hooks/touch_input.rs`、`native_hooks/touch_input.rs`、`game/interface/pointer_capture.rs` | 把每根手指的 id、阶段、归一化坐标交给模组，模组可 `canceled` 认领 |
| 模组包 | `mods/touch-controller/` | `touch_controller.hmod`（wasm 代码模组） |

引擎侧改动包含在 `scripts/prepare-horizon.sh` 为 87f37a 分支应用的单一补丁 `patches/nclr-engine-87f37a.patch` 中；旧的 `patches/mod-api-touch-input.patch` 仅作历史参考，本分支不再逐个应用。

## 已实现

**19 种控件**：摇杆、D-Pad、攻击、使用、跳跃、潜行、疾跑、背包、换手、菜单、聊天、上升、下降、左划船、右划船、隐藏 HUD、切换视角、前进、自定义按钮。

**每个控件的属性**：位置、大小、独立不透明度、锁定、名称、按钮文字与颜色、贴图类型（空/填充/精灵）、按下表现（换图/变亮/不变）、动作、D-Pad 中心附加键（普通/滑动/滑动锁定）、摇杆头大小与“推到底疾跑”、自定义按钮的物品图标。

**手势**：按下（含按住持续）、双击（间隔可调）、四向滑动（含滑动锁定）、抓取、长按（时间与距离阈值可调）。

**图层**：一个预设可以有多个图层，每层带显示条件（总是/从不/准星对准方块/准星对准实体/以上组合的 all、any、not），图层可增删切换。

**预设**：内置 Default（摇杆）、Classic（D-Pad）、Click to interact（点按交互）；可另存为自定义预设、切换、删除。自定义预设存成 JSON（`horizon-mod-data/touch_controller/presets/*.json`），可手改、可带走。

**游戏内界面**（摸黑键或用菜单按钮打开）：General（移动方式、控制风格、疾跑键位置、贴图组、尺寸、不透明度、死区、左手、长按判定、创造破坏按住时间、双击间隔）、Layout（控件列表、新增/删除/复制、动作/锚点/贴图/按下表现切换、缩放、不透明度、锁定、拖动、吸附、文字与物品 id 输入）、Presets、Layers、About。

**编辑方式**：在 Layout 页直接拖动控件（鼠标或手指），或用按钮微调；锚点一键吸附；选中描边。

## 与上游的差异（受 API/生态限制，逐项说明）

| 项 | 状态 | 原因 |
| --- | --- | --- |
| 截图、全景截图 | ❌ | 模组 API 没有触发截图的接口 |
| 玩家列表按钮 | ❌ | `key.playerlist` 不属于可按键的类别 |
| JEI/REI/EMI/NEI 物品列表 | ❌ | Horizon 没有这些模组生态 |
| “在地面/飞行中/可飞行/手持物品”图层条件 | ⚠️ 恒为 false | 客户端模组读不到本地玩家状态（引擎把这些读取留在服务端宿主里）；目前可用的只有准星对准方块/实体 |
| 任意第三方按键绑定 | ⚠️ 改为动作列表 | 模组 API 只能按原版 gameplay/inventory 键位 + 自带动作 + 发命令；无法注入任意键 |
| 顶栏自定义 | ⚠️ 用自由摆放代替 | 本实现没有“顶栏”这个容器，控件任意摆放（含屏幕顶部） |
| 九宫格贴图的边距/边框颜色编辑 | ⚠️ 只有填充色/边框在 JSON 里 | 界面里只切换贴图类型，颜色值在预设文件里改 |
| 物品选择界面 | ⚠️ 输入物品 id | 还没有可搜索的物品网格（`item_keys()` 可用，界面未做） |
| 四套贴图 | ⚠️ 映射到四组原版精灵 | 不附带上游贴图；资源包缺精灵时退化成填充块 |
| 上游那种 Compose 风格 UI | ⚠️ 列表式界面 | 模组只能在自己的 Screen 上用矩形/文字/精灵绘制 |

## 构建与安装

```sh
HORIZON_DIR="$PWD/.local/horizon" bash scripts/prepare-horizon.sh   # 引擎补丁（含 touch_input）
bash mods/touch-controller/build.sh                                 # 产出 touch_controller.hmod
```

把 `touch_controller.hmod` 导入 NCLR 的模组页（或放进 `Documents/horizon-mods/touch_controller.hmod`）并打开；需要带 `touch_input` 钩子和 `horizon-wasm-std-1.99.1.wasm` 的 IPA（本仓库构建）。

进游戏后第一次触摸时控件出现；建议在 NCLR 启动器的触控编辑器里把重复的内建控件隐藏，保留暂停等想要的按钮。

## 许可

LGPL-3.0-or-later，与上游一致。控件外观、默认布局、文案、JSON 格式为本次移植新写，不含上游 Java 代码或贴图。
