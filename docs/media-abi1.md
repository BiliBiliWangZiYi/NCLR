# ABI 1 客户端流媒体接口

本次扩展基于 NCLR e854acab。已有模组无需更换 SDK 或重新打包。新模组需要使用含 0045 补丁的 API 构建，并在带此扩展的客户端上运行。仅检查 MOD_ABI=1 无法判断宿主是否提供媒体接口。

## 调用约定

客户端在游戏线程调用 ClientHost。下载和解码在工作线程进行。只允许 HTTPS 音频地址，支持 MP3 和 Ogg Vorbis。打开后每个客户端 tick 调用 audio_poll，驱动缓冲并读取状态。暂停期间继续轮询。换歌、退出或出错时调用 audio_stop 释放资源。

| 调用编号 | 方法 | 返回值 |
| --- | --- | --- |
| 1459 | audio_open(url) | u64 句柄，0 表示无法分配资源 |
| 1460 | audio_poll(handle) | Option<AudioStatus>，已播和排队毫秒数、结束标志、错误信息 |
| 1461 | audio_seek(handle, position_ms) | bool |
| 1462 | audio_analyze(handle) | Option<AudioAnalysis>，RMS、16 个频段和节拍强度 |
| 1463 | audio_pause(handle, paused) | bool |
| 1464 | audio_volume(handle, volume) | 无返回值 |
| 1465 | audio_stop(handle) | 无返回值 |
| 1466 | media_nonce() | 系统随机源产生的 16 字节，失败时返回 None，调用方应停止本次登录 |
| 1467 | media_local_minutes() | 当地时间从午夜起的分钟数 |

音频服务最多同时保存四条媒体流，独立于已有的 64 个语音源。当前实现整首下载后解码，单次下载上限 64 MiB，解码时长约 8 分钟。流句柄属于进程内资源，不要跨启动保存。

登录、搜索及封面请求复用 Host.http_start、http_poll 和 http_cancel。请求头和响应头使用字符串二元组。调用方必须处理 Pending、Ready、Failed 和 Unknown，并逐条读取 Set-Cookie。不要把账号会话写入日志或打包进模组。

## 兼容性回归

原 e854acab 的 JSON 导入表和实际生成代码存在差异。补丁按变更前通过生成器校验的实际分派表核对前 1459 项，包含持有对象的方法。回调 846 项顺序不变。宿主和客体共用编号生成逻辑。旧布局 7170628247135325645 继续使用原有映射和载荷转换，两份标准库保持原样。

运行 scripts/prepare-horizon.sh 后会自动执行 scripts/check-media-abi.py。上游 87f37a 分支的 NclRf ABI 1 层已包含在单一引擎补丁里，不再运行 69ab572 时期的 scripts/apply-nclrf.py。Rust 构建仍校验源码和生成宿主代码的 SHA-256。发布工作流中的 wasm-smoke 编译检查新接口，legacy-wire-probe 使用原始 Keystrokes 3.0.1 包验证适配器关闭时失败、开启时可注册。发行前还应在目标设备验证音频输出、扫码、切歌及与语音模组同时运行。
