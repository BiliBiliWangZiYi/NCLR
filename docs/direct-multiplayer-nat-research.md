# NCLR 无中继联机接入评估

2026-12-17，源码评估。客户端 174bc06，信令仓库 48419a5。未改变运行行为，未测公网成功率。

**建议保留现有 WebRTC 直连，同时用独立实验通道验证困难网络的增益。** 第一步先让双方同时收集候选，降低等待和超时。第二步只在常规 ICE 尚未成功时试验增强 UDP 直连。不要假设换库就能提升成功率。

## 上游源码结论

### rustp2p-core 0.2.0，a749a4b，Apache-2.0

- [配置](https://github.com/rustp2p/rustp2p/blob/a749a4b84879dd66893dbde61bf28301be2087fb/rustp2p-core/src/endpoint/config.rs#L38-L107) 默认没有 STUN 地址，辅助套接字上限为零。独立对照组可从 Config::udp(0) 和 TunnelIncoming::bind 开始，避免额外开启 TCP 监听。
- [Puncher::nat_info_with_servers](https://github.com/rustp2p/rustp2p/blob/a749a4b84879dd66893dbde61bf28301be2087fb/rustp2p-core/src/punch/mod.rs#L199-L270) 在临时套接字上探测，返回的 public_udp_ports 和 stun_mapped_ports 均为空。NAT 分类只可用作提示。必须让真正参与连接的套接字取得自己的地址观测。WSS 的 TCP 来源端口也不能替代它。
- [打洞实现](https://github.com/rustp2p/rustp2p/blob/a749a4b84879dd66893dbde61bf28301be2087fb/rustp2p-core/src/punch/mod.rs#L525-L625) 含宽范围端口尝试。移动端不直接运行默认对称 NAT 分支。只向经授权且验证归属的对端地址发包，严格限制尝试范围和消耗。
- [接收循环](https://github.com/rustp2p/rustp2p/blob/a749a4b84879dd66893dbde61bf28301be2087fb/rustp2p-core/src/endpoint/pool.rs#L650-L685) 已拥有接收权。[udp_sockets](https://github.com/rustp2p/rustp2p/blob/a749a4b84879dd66893dbde61bf28301be2087fb/rustp2p-core/src/punch/mod.rs#L138-L148) 返回共享句柄，不能直接再启动一个 QUIC 读循环。要复用完整库，须增加独占移交接口或实现数据报适配器，并验证关闭时的资源回收。优先由 NCLR 自管 socket，按需复用可独立调用的 STUN 编解码，经核实事务 ID 和来源校验后再采用。

### EasyTier 2.7.1，f7d6fc8，LGPLv3

[策略分派](https://github.com/EasyTier/EasyTier/blob/f7d6fc8787a89407ea69a82c8570928bce96fc5f/easytier-core/src/connectivity/hole_punch/udp/common.rs#L81-L151) 按双方组合决定谁主动发起。下表只描述专用 UDP 路径，None 不代表普通直连必然失败。

| 双方观测 | EasyTier 专用路径 | NCLR 建议 |
|---|---|---|
| 两端锥型 | ConeToCone | 保留 ICE |
| 对称型与锥型 | SymToCone，由对称端发起 | 优先验证，发起方与房主身份解耦 |
| 双方均呈规律递增或递减 | EasySymToEasySym | 小规模对照实验，固定一端协调 |
| 一端规律、一端困难，或双方困难对称 | None | 保留普通候选，限时结束，不扩大探测 |
| 公网开放端 | 无需专用打洞 | 优先验证现有直连 |

[模块可见性](https://github.com/EasyTier/EasyTier/blob/f7d6fc8787a89407ea69a82c8570928bce96fc5f/easytier-core/src/connectivity/hole_punch/mod.rs#L7-L12) 限制外部直接调用 UDP/TCP 子模块。[运行时](https://github.com/EasyTier/EasyTier/blob/f7d6fc8787a89407ea69a82c8570928bce96fc5f/easytier-core/src/connectivity/hole_punch/udp/runtime.rs#L313-L353) 将地址观测、监听、原 socket 建连分开，返回内部 UdpSession。建议参考职责划分，自行实现 NCLR 的协调逻辑。完整组网栈、路由和中继均无需引入。

## 具体接入顺序

1. **先记录基线。** 在 [peer.rs](../port/hzr-p2p/src/peer.rs) 区分收集、ICE 选路、通道打开、凭证验证和游戏握手。当前收集最多等 7 秒，外层 start 限 12 秒，connect 限 20 秒。明确记录候选被截断或拒绝的原因，保留 relay 拒绝逻辑。多个 STUN 服务可改善单点故障，但锁定的 [webrtc-ice 0.17.3](https://docs.rs/webrtc-ice/0.17.3/src/webrtc_ice/agent/agent_gather.rs.html#617-655) 对每个 URL 分别创建 socket，不能用这些结果推断同一 socket 的映射变化。该版本 Muxed 模式还跳过常规 srflx 收集，不能直接打开复用开关替换现有路径。
2. **兼容旧版本。** [wire.rs](../port/hzr-p2p/src/wire.rs) 与信令仓库 src/wire.rs 当前一致，wire 固定 1 且拒绝未知字段。建议先部署独立 /direct/v2，保留 v1。两入口共享房间查找，按成员协商能力，任一端旧版就沿用 v1 事件。更新游戏端版本构造处时遵循补丁基线规则。不要为同一次申请重复建房或重复审批。
3. **并行准备。** 当前服务端 src/rooms.rs 的 Admit 只向加入者发 Go，房主在 [accept](../port/hzr-p2p/src/lib.rs#L245-L272) 收到 Offer 后才开始准备。v2 批准后同时通知双方，房主预建 PeerConnection 和通道。要真正并行收集，需验证双方各自预收集或增量 ICE 的实现，单纯提前创建对象不足以启动收集。建议先支持早发 Offer/Answer，追加有限条 Candidate 和 EndOfCandidates，保留现有指纹、凭证和总量限制。调整当前 Answer 后退出信令读取循环的逻辑，让单一读取任务按成员、尝试编号分发事件。超时仍受服务端 75 秒总预算控制。
4. **实验通道。** 新增独立功能开关。对双方批准的会话使用自管 UDP socket，向两个不同公网 IP 的自有观测端请求短时签名地址证明。比较同一 socket 的映射，样本不足归为未知，不能据此推断全部过滤规则。服务端只传会话绑定的候选和协调事件。先做对称端与锥型端的实验，再评估双规律型。保持 ICE 活跃，禁止全端口尝试。每个房间限制并发、套接字总数、字节和时间，到期取消。首版只允许观测端验证的公网端点，预测型实验先限隔离测试网络。
5. **同一 socket 交接。** 探测接收任务完全退出后将命中 socket 移给 QUIC，例如 Tokio 转 std 后交给 Quinn Endpoint。对端地址必须是实际验证过的源地址。固定房主作 QUIC 服务端，双方通过信令固定证书指纹，禁用 0-RTT，验证一次性凭证后只开放一条双向可靠流。不要重新 bind，也不要把增强通道的端口直接写入现有 ICE。若 QUIC 握手失败，仍可采用尚在进行的 ICE。
6. **只建立一条游戏连接。** [lib.rs](../port/hzr-p2p/src/lib.rs) 的 accept 和 guest 之间增加传输选择层。房主在已认证通道上发出选择，加入者在同一通道确认，双方锁定同一尝试再进入本机 TCP 桥接。保留 guest 本地令牌、房主固定回环端口及 Ready 语义。确认前失败可重选，确认后断开须重新协商。踢人、切后台和关房都要取消剩余任务。TCP 穿透单列后续实验，先确认 iOS 同端口绑定与并发连接行为。

## 验收与决策

- 在隔离网络用同一设备对、同一网络条件交替测试现行 v1、增量 ICE、增量 ICE 加实验通道。覆盖同 Wi-Fi、跨运营商蜂窝、双栈、IPv6-only/NAT64、不同映射行为、UDP 禁用、网络切换及多人同时加入。
- 分母为批准的独立申请，重试不重复计数。分别报告认证直连率、成功进入世界率、首次入服 P50/P95、额外救回数和原可用路径退化数。按网络组合给出样本量和置信区间。记录峰值文件描述符、耗电和额外探测流量，不保存原始 IP、邀请码或密钥。
- 强制阻断对端路径但保留 WSS 和 STUN 时必须失败。跑图区块加载期间核对服务器流量只有受限控制消息和地址观测，拒绝二进制转发、过期证明、跨会话重放和任意目标。验证同一成员最多建立一次本机游戏连接。
- 只有在真机对照中确认新增成功、普通路径没有明显退化且无中继检查通过，才扩大开关范围。没有证据支持预设 95% 成功率。
