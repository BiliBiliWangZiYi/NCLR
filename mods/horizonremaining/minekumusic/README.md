> **WASM build notes (NCLR):** Audio playback continues to use `ClientHost::open_audio_stream` (no `cpal` dependency). On `wasm32-unknown-unknown`, `getrandom` uses a vendored no-JS backend that returns `Error::UNSUPPORTED` rather than importing `wasm-bindgen` or falling back to weak SplitMix64 randomness. As the engine has no general CSPRNG import (`media_nonce` is restricted to `ClientSetup`/`World` phases), cryptographic API calls requiring fresh entropy — NetEase WeAPI random secret keys (`weapi_encrypt_body`), Kugou token/page AES keys, `dfid` tokens, and RSA PKCS#1 encryption padding, and QQ channel Bot WebSocket `Sec-WebSocket-Key`/masking (native path) — fail closed with an error or skip sending on WASM. Non-secret local labels (Kugou device `mid`/guest MAC-like labels, QQ numeric `guid`, EAPI `requestId` suffix, server-music request UUIDs) use counter/time identifiers when entropy is unavailable and never serve as key material. Native non-WASM builds use the OS CSPRNG as before.

# MineKUmusic-rs for Horizon (Minecraft 26.3)

[中文说明](#中文说明) · [English](#english) · [Differences from the original](#differences-from-the-original)

将开源音乐模组 **[MineKUmusic](https://github.com/kuxiaole/MineKUmusic)**（上游 `v1.9.6`，commit `e364a9c`，作者 **kuxiaole / 小乐**；源流 **Sorihiko DangoMusic**，全服点歌协议源流 **Coloryr AllMusic**）移植到 **Horizon（Rust 版 Minecraft `26.3`）** 的**原生模组**（`.hmod`，`kind = "native-mod"`）。许可证沿用上游 **GPL-3.0-only**（见 `LICENSE`、`NOTICE`、`CREDITS.md`）。

> **运行平台提醒**：本模组不是 Java 版 Fabric / NeoForge 模组，不能放进普通 Java 版 `.minecraft/mods`。Horizon 原生 `.hmod` 是源码包，由 Horizon 官方启动器针对本机精确锁定的构建（SDK pin）在本地编译并组合进游戏。
> - `game = "26.3"`
> - `horizon = "c666da0ce8ba97d5542e9d321d40f9df10455e29"`
> - `mixins = "4b21053b491513f3991272cca1898e39889de06c"`

## 中文说明

### 已实现功能

- **完整音乐播放器 UI（按 `M` 打开）**：主界面（推荐歌单、每日推荐、排行榜、热门歌手/榜单入口）、搜索（支持三音源切换与分页）、歌单详情与歌单轨道侧栏、歌手详情、队列视图、全服点歌页、四模块全部 85 项设置的设置页（带搜索与滚动平滑跟随）、全屏播放详情（流体主色背景、黑胶旋转唱片、封面模糊背景、逐字卡拉 OK 歌词与翻译歌词、音质切换、10 段均衡器与变速变调面板）、悬浮底部播放栏（播放/暂停/上一首/下一首、进度拖动、音量、播放模式、心动模式、收藏喜欢、歌词开关、音效弹窗、听歌识曲/点歌弹窗）、二维码扫码登录弹窗（网易云 / QQ / 酷狗及 QQ 概念版等）、颜色选择器、曲目右键菜单、窗口拖拽与边缘缩放（位置尺寸自动持久化到 `windowX/Y/W/H`）。
- **三音源在线能力**：网易云音乐（weapi/eapi 加密、搜索三级回退、音质回退链与试听处理、LRC/YRC/翻译歌词与云歌词）、QQ 音乐（搜索、直链白名单与试听过滤、QRC 歌词与翻译、会话续期、每日 30 首、云盘、个人歌单与歌手目录、基于 TLS WebSocket 的 MQTT 5.0 扫码登录）、酷狗音乐（网关/网页签名、多链直链与 Symphonia 解码探测、KRC 歌词、个人歌单倒序分页与排序、概念版 VIP 领取、云盘协议、普通与概念版扫码登录），统一 RFC 6265 CookieJar、与上游一致的本地凭据持久化（Cookie/session 明文落盘，Unix 下 session 权限 `0600`）与后台刷新。
- **音频播放与 DSP**：后台线程下载与 Symphonia 解码（MP3 / FLAC / Ogg Vorbis），主线程通过 Horizon 原生 `open_audio_stream`（`SoundSource::Ui` + `StreamPlacement::Flat`）混音输出，主线程零网络/解码阻塞；10 段 RBJ 均衡器（11 个精确预设 + 自动前级增益 + tanh 软限幅）、WSOLA 变速与 Catmull-Rom 变调（含速度/音高联动）、水下低通与 Freeverb 混响、基于 48 条声线追踪的房间声学（Eyring 混响时间）与水下/环境参数实时热同步、响度表、32 段 FFT 频谱与鼓点检测器。所有网络与落盘在固定后台工作线程池执行，经有界非阻塞通道回传主线程。
- **完整歌词引擎**：LRC、YRC（含 10 秒×3 句漂移自动回退 LRC）、KRC（XOR+zlib+类型 1 翻译）、QRC（上游非标准 DES+zlib+XML 反转义）、翻译时间窗对齐、中日韩分行、逐字时间轴估算与二分定位。
- **游戏内 HUD 与 3D 世界歌词**：灵动岛（切歌按 `notifyTime` 展开、迷你频谱条、平滑宽度过渡与避让 Boss 血条）、歌词卡片 SongCard（`scale`/`showPaused`/`posX`/`posY`）、Song info 胶囊、座舱侧歌词（位置/配色模式/半透明玻璃背景/惯性跟随），以及世界投影 3D 歌词（`spread` 扇形展开、`scale`/`distance`、歌词配色、彩虹色、翻译行、按 `wiggleFps` 抖动的摆动、`wordPop` 脉动、`glow` 光晕放大重影近似）和环境声学调试反射线（`envRays` 直接画出真实房间射线追踪线段）。
- **生物随节拍律动（Dance）**：还原上游 Tap 打拍测 BPM（16 次打拍最小二乘拟合、周期 `[250,1500]` ms 校验、8 秒/30 秒锁定等级）、音频鼓点自动拟合 BPM 与相位对齐搜索、压扁拉伸体积守恒近似与随节拍摆动（已接入 `living_model_posed` 钩子，只处理主模型层，避免盔甲层重复缩放）。
- **全服音乐与派对协议**：`dangomusic:channel` / `dangomusic:party` 原始字节通道（`play_raw`），完整 DGMS 分片帧组装（21 字节大端头、24 KiB 分片、1 MiB 上限、10 秒超时、最多 4 并发传输）、`ServerMusic` 状态机（加入/离开恢复原个人队列、点歌报价确认/取消/扣费凭证、投票切歌与本地暂停权限、历史与队列分页、预取音频、漂移校准、服务端扫码登录与共享账号），以及派对协议编解码（上游 v1.9.6 `ListenParty` 自身硬编码 `ENABLED=false`，故独立房间 UI 与上游一致保持关闭）。
- **指令、快捷键与多语言**：客户端指令 `/minekumusic`（别名 `/music`，含 `open`、`search`、`queue`、`history`、`join`、`leave`、`request`、`withdraw`、`vote`、`pause`、`resume`、`skip`、`next`、`prev`、`volume`、`lyrics`、`quality`、`login`、`help` 等子命令）；游戏内快捷键（打开界面、音量加减、暂停、切歌、歌词开关、面板开关等可在设置页录制按键）；中英文 UI 字符串（zh_cn / en_us，跟随客户端语言）并通过 `set_translations` 注册按键绑定名称；后台检查 GitHub Release 新版本（`checkUpdates` 开关控制，仅通知不自动下载）。

### 安装与构建

**从 GitHub Release 一键安装（推荐）**

```bash
horizon-launcher mods add-github https://github.com/tianyasura8/MineKUmusic-Horizon/releases/tag/v0.2.1 --trust-native-code
# 后续更新：
horizon-launcher mods update-github minekumusic
```

也可下载 Release 中的 `minekumusic-0.2.1.hmod` 放入游戏实例目录的 `horizon-native-mods/`，并在启动器的 **Settings > Native mods** 中针对目标游戏 pin 构建后启动。首次连接 Java 版全服音乐服务端时，请确认服务端安装的是兼容 `dangomusic:channel`（DGMS v1）的 DangoMusic / MineKUmusic 插件。

**从源码构建与测试**

```bash
cargo horizon-mod build
cargo horizon-mod check target/horizon-mod/minekumusic.hmod
cargo +1.99.1 test --lib -j 2
```

配置文件与 Java 版字节结构兼容：`<游戏实例目录>/config/dangomusic/config.json`（85 个 `@ModuleValue` 键、模块开关、`#RRGGBB` 大写颜色、原子 `.tmp` 重命名写盘与损坏回退），可直接复用 Java 版配置。注意：账号 Cookie、`<source>_session.json` 与 `netease_cookie.txt` 均按上游方式**明文存放**在实例 `music_data/`（session JSON 在 Unix 下权限设为 `0600`），另有 `music_data/kugou_device.json`；`server-music.properties` 与 `sound_tuning.json` 位于**游戏实例根目录**，请妥善保护实例目录隐私。

网络与本地数据补充说明：QQ 扫码登录仅连接固定主机 `mu.y.qq.com:443`（MQTT 5.0 over TLS WebSocket）；当模组内网易云未登录且 Cookie 无法获取用户 ID 时，Windows 下会尝试读取本地网易云桌面客户端 `%LOCALAPPDATA%\NetEase\CloudMusic\webdata\file\recentListen` 中的 `uid`，并将该用户 ID 作为参数发送到 `music.163.com/api/user/playlist/` 拉取歌单（不会上传该本地文件本身，但本地 Cookie/token 会作为请求凭据发送至对应音乐平台接口）；全服音乐同步曲目封面会从服务端或其他玩家提供的 `coverUrl` 直接加载图片，因此图片请求目标主机不限于上述音乐平台 CDN。自 **v0.2.1** 起已修复 QQ 扫码通道原先把 WebSocket 数据写入裸 TCP `sock` 而绕过 TLS 的问题（改为写入 rustls `StreamOwned`），建议直接使用 0.2.1 及以上版本。

## Differences from the original

**与原版的差异（中文）**：以下所有行均为 `coded` 或 `adapted`（尚无人声称 `done`），因为模组已通过 180 项纯 Rust 规则单测与目标 SDK 原生 `.hmod` 编译/结构检查，但**尚未在运行中的 Horizon 客户端里完成真机试玩验证**：

- **B1、B2、B3、B4、B5、B6（`coded`）**：入口、`M` 按键映射、`play_raw` 自定义通道、非阻塞线程池、85 项配置读写清洗与热同步、模块开关恢复均按上游规则实现并有单测，但尚未在 Horizon 实机中逐项触发核验（`config/dangomusic/config.json` 路径与键名兼容上游）。
- **B7、B15（`adapted`）**：阶段二临时测试开关面板已被完整 `MusicScreen` 取代（B7 现在描述动画开/关生命周期、Esc 优先级与模态框防穿透点击）。与原版差异：Horizon `DrawContext` 不支持绑定自定义 GLSL 着色器，因此毛玻璃模糊以半透明圆角面板与封面主色渐变近似（未使用自定义 `RenderType` shader）；Coverflow 封面流使用 2D 透视缩放与水平偏移近似 3D 卡片流；由于 `gui_render` 固定使用 `scale = 1.0` 绘制 GUI 像素坐标，窗口拖动/缩放逻辑直接映射屏幕 GUI 坐标；原版部分高级动画曲线以等效阻尼弹簧与缓动函数逼近，无法逐像素保证一致。
- **B8、B9、B10、B11、B14、B21（`coded`）**：数据模型、队列与音质回退链、网易/QQ/酷狗 API、CookieJar/加密账号与歌词解析均按上游公开接口与报文规则实现并通过 180 项中的对应单测，但未对所有线上接口与真实扫码登录做过端到端真机联调（线上接口随时可能变更，失败会自动回退到备用链或报错提示）。
- **B12、B13（`coded`）**：音频解码使用 Symphonia，音频输出使用 Horizon 原生 `open_audio_stream`（非上游 OpenAL/`cpal` 自定义空间声道），空间输出为 `Flat` 平面混音（音乐本身不随视角 HRTF 旋转；环境音效低通/混响在模组 DSP 链内完成）；未使用外部音频引擎库。
- **B16（`adapted`）**：灵动岛、SongCard、座舱侧歌词与 3D 世界歌词均使用 Horizon 原生 `DrawContext` / `WorldText` / `WorldLine` 绘制。差异：`WorldText` 字体固定为游戏字体（不支持自定义 `lyricFont`/`smoothFont` 字体文件注入），光晕 `glow` 用放大的半透明文字重影近似而非自定义 shader bloom；`gui_render_post` 在原版界面或手柄隐藏 GUI 时自动隐藏 HUD；3D 歌词投影以相机 yaw/pitch 计算锚点（`ThroughWalls` 保证可读性）而非完整逐帧矩阵裁剪。
- **B17、B18（`coded` / `adapted`）**：DGMS 全服协议与客户端状态机为 `coded`（需搭配兼容服务端联调）；上游 `ListenParty.kt` v1.9.6 自身硬编码 `ENABLED = false`，故独立派对房间界面与上游保持一致处于关闭状态（B18 `adapted`），协议规则库与单测保留。
- **B19（`coded`）**：Dance 公式（Tap 回归、自动 BPM、锁定等级、相位对齐与压扁拉伸）与上游一致，但渲染端通过 `living_model_posed` 在 `#main` 层修改 `FrameModelPoseEdit` 的部件 `x/y/z` 缩放与 `y` 旋转实现，而非直接改骨骼根节点世界矩阵；未对非生物实体或死亡实体生效。
- **B20（`adapted`）**：SMTC（Windows 系统媒体控制）/ MPRIS 系统级媒体会话在 Horizon SDK 中**没有跨平台接口**，因此不做系统级媒体控制注册（相关配置项保留兼容，音量/切歌通过游戏内热键与指令执行）；指令树以 Horizon 客户端指令参数类型实现（`text` 贪婪参数代替部分 Brigadier 歧义解析）；多语言内置 `zh_cn`/`en_us` 字符串并通过 `set_translations` 注册按键翻译；更新检查指向本移植仓库 `tianyasura8/MineKUmusic-Horizon` 的 GitHub Releases 而非上游 Java 仓库，仅通知不自动下载。由于 `check --uses` 会额外检查 `wasm32-unknown-unknown` 目标而本模组为 `[native]` 原生模组（`getrandom` 未开启 `js` feature），wasm 目标检查不适用，原生 `cargo horizon-mod check` 已通过。

### English

**MineKUmusic-rs** is a GPL-3.0-only native Rust port of MineKUmusic `v1.9.6` (upstream author **kuxiaole**, based on Sorihiko's DangoMusic and Coloryr's AllMusic server bridge) for **Horizon (Rust Minecraft 26.3)**.

- **Features**: Full animated `MusicScreen` (home, search across NetEase Cloud Music / QQ Music / Kugou, playlists, artist pages, server music point-song / queue / vote / paid request flow, 85-key settings across 4 modules, full-screen Now Playing with fluid cover colours and karaoke lyrics, bottom player bar, QR login dialogs via MQTT5 over TLS WebSocket for QQ, color picker, context menus, draggable/resizable persisted window); Symphonia decoding + Horizon native `open_audio_stream` mixer playback; 10-band EQ, WSOLA speed and pitch shift, room acoustics DSP, 32-band FFT spectrum and beat detection; LRC/YRC/KRC/QRC lyric parsing; Dynamic Island, SongCard, side cockpit lyrics and 3D world lyrics HUD; beat-synced entity Dance; `dangomusic:channel` server music client; `/minekumusic` (`/music`) client commands, rebindable hotkeys, zh_cn/en_us strings and GitHub release update checks.
- **Non-blocking architecture**: All HTTP, QR sessions, audio download/decoding and config disk I/O run on background workers. The game thread communicates over bounded non-blocking channels and drains a capped inbox per tick.
- **Verification status**: 180 pure-Rust unit tests pass (`cargo test --lib`), `cargo horizon-mod build` builds the native cdylib for pin `c666da0` and produces `target/horizon-mod/minekumusic.hmod`, and `cargo horizon-mod check` passes. **The mod has not yet been played in a live Horizon game session** — per porting guidelines, unit-tested rows are marked `coded` or `adapted`, never `done`.
- **Key differences**: See the **Differences from the original** section above (`B1`–`B21`): no custom GLSL glass-blur shaders (translucent cards + cover gradients used), 2D Coverflow perspective approximation, native mixer `Flat` output instead of OpenAL HRTF, native `WorldText` font and approximated glow halo, Dance applied via `FrameModelPoseEdit` local part scales/rotation on `#main` layer, no OS-level SMTC bridge in the SDK, standalone ListenParty disabled matching upstream `ENABLED = false`, and update checks targeting this Horizon port's GitHub Releases.

## 署名与许可证 / Credits and Licence

- 本项目为 **GPL-3.0-only**，源码公开于 <https://github.com/tianyasura8/MineKUmusic-Horizon>。
- 上游：**MineKUmusic** by **kuxiaole（小乐）**（<https://github.com/kuxiaole/MineKUmusic>）；上游源流 **DangoMusic** by **Sorihiko**（GPL-3.0）；全服点歌通道协议源自 **AllMusic** by **Coloryr**。原始作者不为本移植背书，问题请提交到本移植仓库 Issues。
- 模组图标为带耳机小螃蟹与 “MineKUmusic-rs” 字样的定制原创图标（`icon.png`）。
