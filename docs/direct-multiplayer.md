# NCLR Direct v1 测试说明

在单人世界的暂停菜单选择“邀请好友联机”，创建房间，复制或分享六位数。朋友在多人游戏页选择“通过邀请码加入”。房主逐人确认、拒绝或踢出，也可关闭房间。默认共 4 人，申请占位，服务端配置上限 8 人。仅同意认识的玩家。申请昵称由对方填写，不能证明账号身份。批准后双方会交换用于直连的网络地址。UDP 不通时可换网络或更换房主重试。没有中继回退。

## 接入和协议

基线为 Horizon 87f37a793e5d08fbce702adf80f12c1f943157de，游戏 26.3，协议 777。补丁已并入 patches/nclr-engine-87f37a.patch。游戏端持有 Room 和状态快照，传输实现在 port/hzr-p2p。独立服务 [NCLR-Multiplayer](https://github.com/NativeCraftLauncherRust/NCLR-Multiplayer/tree/codex/direct-multiplayer) 的 README 包含部署、更新和回滚。两仓共享格式以 src/wire.rs 为准。

1. 集成服务端通过 publish_bound 调用 Lan::bind，取得真实端口并交给 listen_on。新开端口只监听 IPv4 回环，不做 LAN 广播。若用户已开放局域网，复用该端口，结束邀请时保留其原有 LAN 可见性。P2P 入站只连房主本机该端口，信令没有目标端口参数。
2. 所有控制消息为 WSS 到 nclauncher.top/direct/v1 的 JSON 文本，t 为类型标记。Host 返回 Created。Join 同时查房并申请，客户端提交游戏版本、协议号、wire=1、昵称和最多 32 条格式受支持的 Both 模组 id:version。只比较房主声明的必要项。元数据可能不完整，保留原游戏检查，不自动同步模组。服务端不提供房间列表。
3. 服务端将身份绑定到 socket，申请者收到 Waiting，房主收到 Pending。Admit 后 Go 下发一次性的 32 字节随机数。加入者发送 Offer，房主回复 Answer，服务端检验房间、角色、阶段和凭证。协商限时 75 秒。Remove 对应拒绝或移除，Beat 每 12 秒一次。房间默认 4 小时到期。邀请码可有前导零。
4. 信令传递 ICE 用户名、口令、SHA-256 证书指纹、消息上限和最多 32 个 UDP host/srflx 地址。客户端本地构造单条 SCTP 媒体描述。只用 stun:nclauncher.top:3478 和本机多接口 UDP4/UDP6。webrtc-rs 0.17.3 传递依赖含 turn 库，产品仅接受 STUN URL，无 TURN 配置、凭证或分配服务。选中候选对两端均须为 host、srflx 或 prflx。信令和证书指纹交换依赖服务端及 TLS 的可信性。
5. DTLS 上只使用预协商的可靠有序通道 0，关闭额外通道，双方核对一次性凭证。加入者发送 Ready，并在 127.0.0.1 监听随机端口，10 秒内只接收独立本地令牌验证通过的连接。horizon-net 的 friend: 分支写入令牌后走现有 Connection。游戏收到原始字节流，握手目标为回环地址。签入房主保留 Horizon LAN 在线认证和原有加密，离线模式不会因此变成正版认证。依赖外部域名或来源 IP 的第三方逻辑未验证。
6. 共享双工作线程 Tokio 运行时，每人独立 peer，分片不超过对端上限和 16 KiB，发送水位 256 KiB，接收端逐条等待 TCP 写完。空二进制消息传达 EOF，半关闭后最多等反向 5 秒。房主关闭、退世界、切到后台会释放房间并中止任务。信令单独丢失时已建数据通道可继续，无法继续邀请时需重建。没有无缝网络切换，也没有额外后台权限。

## 2026-12-12 测试记录

- P0 临时验证树把上游 capability 测试改为真实 TCP 回环，7 个网络用例与 1 个注册用例通过。临时补齐旧测试夹具的缺失字段，未带入产品。正式回归使用下述 lan_bot。
- scripts/test-direct.sh 在本机检查双仓 wire 一致、服务端状态机、非法邀请码、relay 及 Payload 字段拒绝、房主拒绝再同意、双向字节一致性和踢出。服务端 3 项覆盖版本、满员、越权、重放、TTL、限流和 Binding。独立隧道本地样本建立 142 ms，应用 RTT 0.823 ms，双向合计 4,194,394 字节用时 1.474 s。
- 正式 WSS 同机双端单次采样，建立 9.590 s（包含审批流程），应用 RTT 1.659 ms，双向合计 4,194,394 字节用时 1.639 s，约 20.47 Mbit/s。数据为单次应用层测量。跨 NAT 有效样本为 0，成功率未知。
- Horizon lan_bot 共 4 项通过。真实 Hub、测试平坦世界及协议客户端经正式 WSS 直连登录，校验传送、至少 9 个区块和光照、服务器实际坐标、聊天广播事件、放置方块和确认。另测 LAN 状态与登录、两名 LAN 客户端互见、签入房主对客人的认证挑战。首次直连用例错误地从普通 Packet 队列检查聊天和移动，改用 Hub 的 PlayerChat 与实际玩家坐标后通过。合跑时另有非主测试线程 Broken pipe 警告，未定位。没有测完整渲染客户端与真实账号服务。
- iOS 15 arm64 引擎静态库、启动器源码与 UI 对象编译、两份 IPA、WASM、Java 运行时及符号检查通过。打包后仅修改 lan_bot 测试断言，不改变引擎。干净基线正序应用、重复 prepare 和一次性副本逆序移除通过。未运行模拟器。独立探针安装成功，锁屏阻止启动，按要求暂停真机验证。
- 既有主机部署服务端 48419a5，二进制 SHA-256 为 35d146e6e260d09b0f6fd884483b8585b51cbe6d4a0eaf03cd1a5b0c5e19f051。WSS 101、健康检查、IPv4 Binding 和网站、Mods、API 回归通过。3 次 Allocate 无回复。启动时服务约 0.8 MiB，无负载下的 CPU 和流量数据。现有域名仅 A 记录，IPv6 端到端尚待测试。

## 复测和待验收

独立服务端默认与 NCLR 同级，可用 NCLR_MULTIPLAYER 指定。运行 scripts/test-direct.sh。真实 WSS 用例会临时建房，只在受控环境执行。完成 prepare 和 Java overlay 后，在 Horizon 树的 .local/horizon-client/26.3 放入合法的 items.json、registries.json 和 data/，执行以下命令。

```sh
cargo test -p horizon-client-lib --no-default-features --profile fast --test lan_bot -- status_and_join guests_see_each_other_and_the_world_entities a_signed_in_hosts_lan_authenticates_guests_but_not_its_own_player --include-ignored --test-threads=1
```

| 待验收组 | 做法与判据 |
| --- | --- |
| 网络 | 同 LAN、异地宽带、IPv4、IPv6 优先或仅 IPv6、双栈、Wi-Fi 与蜂窝、双方蜂窝、严格 NAT 各互换房主重复建房。记录样本数、成功数、建立耗时、候选类型、RTT、吞吐和失败阶段。不可用时确认无中继。 |
| 中断 | 在隔离环境分别停 STUN、阻断 UDP、进入游戏后关闭信令、切换网络。确认无 STUN 时仍尝试可用直连，信令中断不切断既有直连，路径断开后可重新加入。权限问题目前只提供检查建议，不能精确区分拒绝授权与网络不可达。 |
| 游戏 | 两台真机和四人满房，触控、手柄、键鼠，小屏、iPad 和 LiveContainer。测试分享、拒绝、踢出、重复开关、切世界、异常退出、后台、版本冲突、普通远程服务器、账号、客户端专用模组与必要模组。检查昵称限制（目前仅 ASCII 标识符）、触控输入和错误展示。 |
| 性能 | 低内存设备连续跑图 60 分钟再反复退出重建，记录帧率、客户端 CPU、峰值和退出后内存、socket 与任务数，采集服务器 CPU、内存和网卡计数。对照空房与区块传输时控制面流量，确认游戏字节仅在对端路径。以上性能数据均待测。 |
| 安全 | 在本地隔离实例补测非法字段、超大帧、枚举与消息洪泛、角色伪造、重复凭证、越权连接、任意目标及 relay 注入、二进制游戏负载。预期拒绝或断开，禁止向第三方地址发送测试流量。 |
