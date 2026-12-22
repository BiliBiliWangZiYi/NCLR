# WASM 自定义生物控制（#62 #63 #71）

在既有接口末尾追加宿主调用 2083–2088。此前 2083 个 import、1029 个 export 的编号与线格式不变，`check-media-abi.py` 验证旧模组无需重编译。新增接口仅在服务端 WASM 宿主可用，客户端不获得控制接口。

## 多部位受击框 #62

- `mob_set_hit_part(mob, part, center, size) -> bool`（2085）：自定义生物（非 `minecraft:` 类型）最多 8 个稳定编号的部位，`part=0..7`；`center` 为实体局部坐标，每轴 ±32；`size` 为完整宽高厚，各轴 0.01..16 格。位置随实体位置、模型缩放与身体朝向变换。`center=None` 清除该编号，没有部位时沿用原版单体框。
- `mob_hit_part(mob) -> Option<u32>`（2083）：在本次近战或投射物伤害回调中读取命中部位。伤害始终归父实体且只结算一次；重叠时取离射线起点最近的框，盒子之间的空隙不算命中。
- 本地选中、触摸加宽、联机近战的射程校验、箭与投掷物都读取这些框。盒子几何随同步数据发给旁观客户端，仅用于选中定位。父实体死亡或移除时不再提供命中框，控制数据也不单独写入存档。
- 首版不含每部位独立伤害倍率。

## 骑乘动态座位 #63

- `mob_set_seat_offset(mob, seat, offset) -> bool`（2086）：`seat` 是现有 `passenger_attachments` 的座位下标，0..座位数-1（类型未声明座位时为 0）。`offset` 为有限局部块坐标，每轴 ±16 格（含边界），按模型比例与身体朝向随车转动。`None` 清除并恢复声明的默认座位。越界、非有限值及原生 `minecraft:` 实体被拒绝。
- 服务端 `passenger_attachment_at`、玩家定位和普通生物乘客定位共用该覆盖。几何通过 synched data 的 NCLR 专用字段 0xfb 同步给骑手和旁观客户端，原版客户端不接收该字段。

## 骑乘接管与飞行输入 #71

- `mob_set_flight_rider(mob, Some(rider)) -> bool`（2087）：只允许自定义生物、AI 启用、未骑乘另一载具，且 `rider` 是当前已登乘该实体的首位玩家（主机或联机客人）。授权后该玩家经由 `getControllingPassenger` 路径取得驾驶权。`None` 撤销。无效句柄、非玩家、未登乘或非首位乘客被拒绝。
- `mob_flight_input(mob, rider) -> Option<[f32; 5]>`（2084）：返回 `[strafe, forward, vertical, yaw, pitch]`。移动和视角取引擎验证过的当前骑手输入，pitch 限制 ±90°。vertical 为跳跃键 +1、疾跑键 -1、其余 0。未授权、未乘坐、断线、死亡或失效返回 None。
- `mob_set_flight_intent(mob, rider, [strafe, forward, vertical]) -> bool`（2088）：只有授权骑手能提交一个 tick 的三轴有限输入，各轴必须在 [-1,1]，否则拒绝且不保留意图。授权期间跳过自主 AI/导航步进并保留原路径，每个 tick 消费一次意图，无意图为零输入并减速。实际位移、碰撞与视角朝向仍经过引擎飞行移动路径。下坐骑、断线、死亡或手动撤销会清除控制及残留输入并恢复自主控制。不更换实体、UUID 或驯养状态。

## 验证范围

- ABI 检查覆盖 1459 个旧调用、846 个回调和 9 个媒体调用，旧编号前缀不变。
- Rust 单元测试覆盖座位偏移往返/清除/范围与旁观序列化、头身尾多框/空隙/重叠/朝向/死亡、狼模板接管的授权/输入/撤销。
- `NCLR/scripts/prepare-horizon.sh` 将 `patches/nclr-custom-mob-controls.patch` 作为第六个 overlay 应用，`build-launcher.sh` 将其列入构建输入。
- 本机尚未做 iPad 实机和双客户端真人联机验收，联机部分为引擎代码路径与同步协议验证。

