# iOS 启动诊断

Issue #64 的 V2.0.1 日志在 `Error while loading narrator` 后直接中断，没有
`FATAL signal`。Rust panic、ObjC 异常和普通信号（SIGABRT/SIGSEGV/SIGBUS/SIGILL/SIGFPE）
都会由 `nclr-startup.log` 里的崩溃处理器留下记录；这几种都没有，通常说明进程是被系统
直接杀掉的 SIGKILL：要么是 Jetsam 内存压力（`.ips` 里是 `JetsamEvent`），要么是主线程
长时间不响应（`.ips` 里是 `0x8badf00d`）。这两种情况只看 `engine.log` 分不出来，所以
启动路径现在会留下下面这些记录。

## nclr-startup.log

- `memory baseline: footprint=… resident=… available=… physical=…`：启动器完成
  `didFinishLaunching` 时的内存基线和设备物理内存。
- `launch probe:`：每次点「启动游戏」、调用 `horizon_ios_run` 之前启动一个探针，前 15 秒
  每 250 ms 追加一行，之后每秒一行，60 秒后写一行 `startup window closed` 并停止，
  不拖慢正常游玩。每行包含
  `t`（启动后的秒数）、`main_stall`（主线程心跳停止了多少秒）、`footprint`
  （`phys_footprint`）、`resident`、`available`（`os_proc_available_memory()`）、
  `limit`（`footprint + available`，接近系统给这个进程的上限）、`physical` 和
  `warnings`（收到的内存警告次数）。
- `memory warning: footprint=… resident=… available=…`：UIKit 发来内存警告时记下当时的
  用量；引擎的 iOS 事件循环同时会调用 `malloc_zone_pressure_relief` 释放空闲页，并在
  `engine.log` 写 `Horizon: memory warning; releasing free heap pages`。
- `launch probe: stopped after … peak_footprint=… limit=…`：`horizon_ios_run` 正常返回
  后由 `engine returned N` 前的这一行收尾。

探针直接用 `O_APPEND` 写 `nclr-startup.log`，不经过 Objective-C 对象或 stdio 缓冲，
所以进程被 SIGKILL 时最后一行仍在文件里。读法：

- 最后一行 `footprint` 接近 `limit`，或 `available` 接近 0：内存压力，先看 `.ips`
  的 `JetsamEvent` / `reason` 以及 peak；同时记下 `memory warning` 是否出现过。
- `footprint` 不高，但 `main_stall` 持续增长直到最后一行：主线程卡住（或启动的同步阶段
  还没回到 run loop），看 `.ips` 是否为 watchdog；`engine.log` 最后停在哪个阶段。
- 出现 `startup window closed at 60s` 之后才结束、且之后没有 `launch probe` 行：问题
  不在启动窗口，按 `engine.log` 后面的阶段排查。
- 结尾有 `launch probe: stopped` 和 `engine returned`：引擎正常返回，不是静默崩溃。

## engine.log

引擎侧在启动主路径上加了立即写入 stderr（也就是 `engine.log`）的阶段行：

- `Horizon: iOS run: …`：C ABI 入口、`prepare_ios`、平台安装、`entry::start`。
- `Horizon: startup: …`：`entry::start`、mod/wasm 清单加载、hook 安装、`run_with`、
  选项读取、narrator 前后、进入 loading screen、`run_loading` 各步、事件循环创建/运行、
  窗口创建、boot renderer 构建、资源加载线程开始/结束。
- `winit: iOS …`：`EventLoop::new`、`will_launch`、late-start 重放
  `did_finish_launching`、run-loop 观察者送出 `Resumed`。

这样最后一条阶段行就能把静默退出定位到：引擎入口、事件循环创建、late-start 重放、
窗口创建、boot renderer、资源加载线程，或 loading 循环。`Horizon: startup:
event loop returned` / `Horizon: startup: game loop returned cleanly` 出现说明是正常收尾。

## 进世界和跑图时的内存保护

查看 `engine.log` 的 `Horizon: iOS terrain` 记录。启动时写入物理内存、进程估算上限、
剩余内存（MiB）和初始预算。主循环每 500 ms 至多采样一次，收紧预算时再写一行。
系统内存警告立即进入最紧档。零值表示没有可靠的估算值。

| 满足任意条件时采用最紧的一档 | 渲染 / 模拟距离上限（区块） | 远景上限（区块） | 任务预算按最多几名工作线程计算 | 慢帧任务倍率上限 | 每名工作线程的网格上限 |
| --- | --- | --- | --- | --- | --- |
| 未触发限制 | 原设置 | 原设置 | 原设置 | 8 | 32 |
| 物理内存 ≤ 4096、启动上限 ≤ 2800 或剩余 ≤ 768 MiB | 7 / 5 | 32 | 3 | 2 | 16 |
| 物理内存 ≤ 3072、启动上限 ≤ 1800 或剩余 ≤ 512 MiB | 5 / 5 | 关闭 | 2 | 1 | 8 |
| 剩余 ≤ 256 MiB 或系统内存警告 | 3 / 3 | 关闭 | 1 | 1 | 4 |

上限只在本次游戏进程内收紧，避免重复加载刚卸载的区块。玩家设置得更低时沿用玩家的值。
此策略同时限制客户端请求的视距和内置服务器的加载范围，无法控制远端服务器的模拟距离。
新工作受限时，原有任务继续完成，待处理的区块由引擎按距离调度。视距缩小后沿用引擎
原有的区块卸载与缓存回收流程。代价是远处地形出现得较晚，部分实体的模拟范围变小。
阈值是初始调优值，不代表已实测的安全边界。

复测时用同一台设备、同一存档副本和相同模组，分别测试进入世界、快速连续跑图和返回
菜单后重进。对照旧版与新版的峰值内存、进入耗时、警告记录和画面加载情况。启动探针
只覆盖最初 60 秒，更长时间的峰值需要用 Instruments 记录。若进程退出，结合系统报告
确认是否确实因内存终止。修改前后的 `options.txt` 中视距应保持一致。

## 仍然需要用户提供的

1. `Documents/nclr-startup.log`（含 `launch probe` 行）。
2. `Documents/engine.log`（含 `Horizon: startup` / `winit: iOS` 行）。
3. 系统的 `.ips` 崩溃/终止报告。没有它仍无法在 Jetsam、watchdog 和其他系统终止之间
   下结论：前两个日志可以说明"停在哪里、用量如何"，`.ips` 才能给出终止原因和调用栈。
4. LiveContainer 版本；是否在非 LiveContainer（普通签名侧载）下也复现。

