# ReGlass for NCLR

基于 RedxAx 的 ReGlass 26.3 / 2.1.1（原包标注 MIT），用 Rust 和 WGSL 独立重写。仅在客户端运行。

## 安装

1. 以 NCLR c18267c 为基线，在仓库根目录执行 git apply NCLR-ReGlass.patch。已包含本改动的分支可跳过。
2. 按仓库正常流程重新构建并安装 IPA。引擎准备脚本会自动应用 patches/nclr-reglass.patch，需重新编译 Horizon 静态库。
3. 将 reglass-2.1.1-nclr.1.hmod 导入本地模组，启用后重启游戏。禁用后重启恢复原样。未带补丁的客户端不会显示玻璃效果。

## 构建与调整

Python 3.11 或更新版本运行 python mods/reglass/build.py 即可在同目录生成内容模组。默认启用控件、快捷栏、容器。可以重新打包，例如只启用按钮和快捷栏时运行

    python mods/reglass/build.py --parts controls hotbar --radius 8 --bend 5

--bend 为折射位移（0 到 16 个画面像素），--radius 为控件圆角（1 到 20 个 GUI 单位，快捷栏和容器上限 4）。只保留一份同 ID 模组。

## 实现与限制

内容包的 assets/reglass/textures/gui 下有 controls、hotbar、containers 三张配置 PNG。存在即启用，宽度减一为折射位移，高度为圆角。引擎从图集读取配置，按界面矩形生成玻璃几何。无新 WASM import 或 export。引擎在 HUD 前复制一次可读画面，在片元着色器里计算圆角、模糊、色散、边缘高光和状态色。分层 HDR 或无法复制画面时使用半透明底色。覆盖公共按钮、滑块、快捷栏以及使用 texture_blit_baked 的大型容器背景。专用界面可能绕过这些路径。

未实现原 Fabric 配置屏、Playground、指针跟随动画、独立全屏多阶段泛光、潜影盒染色和各工作站专用布局。渲染开销包含一张全分辨率背景纹理，需在 iOS 上测量帧率和内存。

## 验证

安装 Python wgpu 0.33 后运行

    python mods/reglass/test_gpu.py /path/to/horizon/crates/horizon-client-render/src/hud.wgsl

实机需检查主菜单、暂停、滑块、背包、双箱和快捷栏，切换 GUI 缩放并检查触控命中、禁用状态和拖拽。禁用模组重启后检查原版样式。
