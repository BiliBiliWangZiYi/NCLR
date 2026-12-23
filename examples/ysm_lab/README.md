# YSM Lab

独立客户端 HMOD，使用原版狐狸测试本地模型，无需安装女仆模组。需要含本次补丁的 iOS 启动器才能使用目录选择器。

1. 安装 ysm_lab.hmod，启用后进入有狐狸的测试世界。
2. 空手与狐狸交互，点击「导入目录」，选中包含 ysm.json 的 orbit 文件夹。请先解压示例包。也可把目录放进 horizon-mod-data/ysm_lab/models/。
3. 选 amber 或 ice，旋转、缩放并点击「应用」。模型作为额外渲染层显示在狐狸上方，原版外观保留。静止时示例旋转并发射粒子，行走时切换动画并播放轻响。
4. 对另一只狐狸选不同贴图。退出重进后检查两只狐狸，再对其中一只恢复默认。取消预览不会修改选择。

本模组使用一个本地测试配置 fox_lab，按实体 UUID 保存。复制世界时相同 UUID 会共享选择。正式模组请为不同存档或服务器提供独立的稳定世界键。不会写入实体 NBT。没有同步 UUID 时无法选择。

## 构建

在已应用 NCLR 补丁的 Horizon 引擎内，把本目录复制到 target/ai-mod-build/ysm_lab，保持 Cargo.toml 的相对路径。在该目录执行 `cargo horizon-mod build --wasm`，输出在 target/horizon-mod/ysm_lab.hmod。使用 `cargo horizon-mod check target/horizon-mod/ysm_lab.hmod` 检查包。

## 支持范围

- 导入完整开放目录，限 4096 个条目、32 层路径、128 MiB。拒绝符号链接和特殊文件。同名目录另存，不会覆盖之前的选择。
- 预览使用 128×128 深度缓冲渲染真实模型和贴图，支持旋转、缩放以及自动动画。透明像素跳过，半透明表面只保留最近层。超出像素预算时提示错误。
- 读取 files.player.animation 映射和 animation_controllers 列表。自动选取未被 ysm-entry- 子状态引用的根控制器。没有控制器时按片段尾名匹配 idle、stand、default 及 walk、move、run。单片段可直接播放。复杂控制器可由 HMOD 显式指定。
- 从清单根、files.player 和 resources 依次读取 sound_effects、particle_effects、locators，同名后者优先。几何骨骼的 locators 自动转为局部坐标。声音和粒子 ID 缺省命名空间为 minecraft。测试模组注册 cloud、flame、smoke、heart、end_rod、happy_villager。未注册的粒子跳过。只映射游戏已有资源，不加载自定义音频或粒子脚本。
- 不支持加密单文件。
