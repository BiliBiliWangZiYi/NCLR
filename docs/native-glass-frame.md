# iOS 原生玻璃面板（实验性）

## 01 调用时机与返回值

在自己的模组界面打开后，使用导入 2099，每帧调用一次 ClientHost::native_glass_frame(mod_id, frame)。frame 是 UTF-8 JSON 数组。返回 true 时由 UIKit 显示这组控件，模组跳过对应的游戏内绘制，继续处理输入。返回 false 时当帧用原有 DrawContext 绘制。关闭前传 [] 主动清除。停止刷新约 350 ms 后由主线程计时器移除。

```rust
let frame = r#"[
  {"kind":"glass","rect":[0.06,0.1,0.88,0.8]},
  {"kind":"label","rect":[0.1,0.15,0.3,0.06],"text":"正在播放"},
  {"kind":"search","rect":[0.45,0.15,0.4,0.06],"text":"搜索歌曲"},
  {"kind":"button","rect":[0.42,0.68,0.16,0.08],"text":"播放"},
  {"kind":"slider","rect":[0.15,0.8,0.48,0.05],"value":0.35},
  {"kind":"switch","rect":[0.72,0.8,0.16,0.08],"value":1}
]"#;
let rendered = host.native_glass_frame("netease_flow", frame);
```

## 02 坐标和校验

rect 按左、上、宽、高排列，均相对于游戏根视图，范围 0 到 1，宽高为正，完整矩形必须在视图内。按数组先后从底到顶绘制。最多 48 项，整帧最多 16384 字节，text 最多 256 个 UTF-16 单元。未知类型、越界、无效数据或系统开关放不下时整帧回退。相同数据和视口复用原视图，变化时替换整帧。

## 03 每项能力

| kind | UIKit 控件 | 参数及限制 |
| --- | --- | --- |
| glass | UIVisualEffectView + UIGlassEffect regular | 系统合成背景，连续圆角。折射和模糊由 UIKit 决定 |
| label | UILabel | text，系统中等字重，按高度选取 11–28 pt，单行 |
| button | UIButton | text，系统玻璃按钮样式 |
| search | UISearchTextField | text 为当前可见文本，键盘由原模组管理 |
| slider | UISlider | value 为 0 到 1 的进度 |
| switch | UISwitch | value 用 0 或 1，使用系统固有尺寸并居中 |

## 04 对比度、背景和触摸

文字使用 labelColor 和半透明 systemBackgroundColor，跟随系统明暗外观。逐像素亮度分析和按游戏画面自动切换文字颜色仍待实现。没有把游戏像素回传给模组。需在真机对比 Metal 游戏画面、明暗壁纸以及“降低透明度”设置。原生视图位于整个游戏画面上层，游戏里绘制的文字不能盖到它上方。

UIKit 层触摸穿透，原有模组按相同归一化矩形处理点击、拖动和编辑，再提交新状态。原生层不接管键盘与 VoiceOver。每个窗口使用单组内容，仅用于已打开的模组界面，常驻游戏 HUD 仍走原有实现。

## 05 构建和兼容性

需要同时更新 SDK 和启动器。新增调用追加到配方接口之后，旧包沿用旧编号。旧宿主可能在加载时拒绝含新导入的 WASM，发布时保留旧 SDK 构建。新宿主在非 iOS、系统或 SDK 低于 26、非主线程、找不到活动游戏窗口、显示模态窗口或降低透明度时返回 false。

## 06 合并前检查

- 在全新和复用的 Horizon 目录分别执行 scripts/prepare-horizon.sh，核对旧导入和导出。
- 用 Xcode 26 编译并在 iPad 真机打开示例，确认窗口主线程、材质、字号、横竖屏和暗色模式。
- 验证点击、拖动、搜索输入仍送达原模组。切屏、暂停刷新、传空数组及无效矩形后检查残留。
- 测量连续拖动时整帧重建的 CPU、内存及帧时间。确认其他模组不能替换当前模组的面板，接口会核对调用者、传入 ID 和当前界面。
