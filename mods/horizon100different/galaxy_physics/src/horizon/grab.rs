//! 拖动交互：长按右键抓住布娃娃，拖着走，松手放下。
//!
//! 对应 Fabric 主模组的 `RagdollGrabPayload` / `RagdollReleasePayload` 与
//! `ServerRagdolls.tryGrab` / `release` / `applyGrabs` / `pick`。
//!
//! 走**独立的一条控制频道**（[`CHANNEL`]），不与姿态快照那条混用：服务端
//! 那边的处理器只会收到控制包，混用的话服务端会把快照包当成"坏的控制包"。
//!
//! ⚠️ 这条频道是 **typed（协商过的）serverbound 载荷**，不是 raw 频道：raw 频道
//! 不进协商 offer，客户端手上没有"冻结声明"，`send_payload_to_server` 会直接回
//! `UnknownPayload`，包根本发不出去。
//!
//! 客户端这边只做一件事：把**"使用键（右键）被按下 / 被松开"**变成一个控制包
//! 发给服务端。真正的"能不能抓住"、"抓住哪一段"全部由服务端判定（见
//! `server::try_grab`）——和 Fabric 版一样，服务端说了算。
//!
//! ## "按下 / 松开"从哪来（三个来源，互相兜底）
//!
//! 1. **原版"使用键"钩子**（`interaction_key_mapping_triggered`，`key == Use`，
//!    `attempt == Press`）——语义上的"使用键被按下了"，与玩家把右键绑到哪个
//!    键无关。**真实鼠标右键一定会触发它。**
//! 2. **鼠标按钮钩子**（`mouse_button_pre` / `mouse_button_post`，GLFW 编号
//!    `1 == 右键`）——真实鼠标的按下与松开。
//! 3. **原版按键状态轮询**（每个客户端 tick 读 `host.mapping("key.use").down`）——
//!    "使用键现在按着吗"的权威答案；状态从"按着"变成"松开"时给出松开信号。
//!
//! 三个来源会在同一次点击里先后到达，用 `GRAB_SENT` 标志位去重 ⇒ **一次点击
//! 只发一个"抓住"、一个"放下"**。
//!
//! ⚠️ 为什么第 3 条不能省：Horizon 的"松开使用键"钩子
//! （`player_stop_using_item`）在**空手右键**场景实测根本不触发。
//!
//! ⚠️ 为什么第 2 条在自动化测试里帮不上忙：`horizon-ctl` 的合成鼠标输入
//! **丢掉了按钮号**（左/右/中键一律报 `button = 0`），所以按钮钩子这条分支
//! 只能靠真实鼠标验证；自动化测试走第 1、3 条。
//!
//! ## 与 Fabric 版的两处差别（都是**等价或更严**，不是放宽）
//!
//! 1. **不做客户端的"视线命中"预筛**（Fabric 版的 `GRAB_REACH = 4.0` /
//!    `GRAB_RADIUS = 0.7`）。Fabric 版是"客户端门槛与服务端门槛取交集"，真正
//!    能抓住的距离仍然是服务端的 `GRAB_REACH = 3.2` ⇒ 只保留服务端判定，
//!    **能抓住的范围与 Fabric 版完全一样**，只是每次右键多发一个请求包。
//!    Horizon 这边客户端没有可靠的视线方向 API（只有约定未验证的
//!    `Camera.yaw/pitch`），硬加反而可能"方向算错 ⇒ 永远抓不住"。
//! 2. **只做徒手**：Java 侧空手走 `canDragByHand`、拿着东西走 `canDragWithItem`，
//!    这里不实现后者 ⇒ **主手拿着东西就不抓**（更严）。

use std::cell::Cell;
use std::sync::Arc;

use mod_api::{
    ClientHost, Hand, IPayloadContext, IPayloadHandler, InteractionAttempt, PayloadBytes,
    PayloadHandleError, PayloadId, PayloadWork,
};

/// 控制频道的名字（必须带命名空间）。
///
/// ⚠️ **必须与姿态快照频道分开**：两个频道各挂各的处理器。
pub const CHANNEL: &str = "galaxy_physics:ragdoll_ctrl";

/// 消息种类：抓住。
pub const KIND_GRAB: u8 = 1;
/// 消息种类：松开。
pub const KIND_RELEASE: u8 = 2;

/// GLFW 的鼠标按钮编号：0 左、1 右、2 中、3 后、4 前。
const MOUSE_RIGHT: i32 = 1;

/// 原版"使用键"（右键）的映射名。
///
/// 原版的 `key.use` 就是绑定在鼠标右键上的那个"使用/交互"键。
const USE_MAPPING: &str = "key.use";

thread_local! {
    /// 有没有已经发过"抓住"请求。
    ///
    /// 按下有**三个**来源（原版"使用键"钩子、鼠标右键钩子、原版按键状态轮询），
    /// 松开有**两个**（鼠标右键松开、按键状态从"按着"变成"松开"）。它们都会在
    /// 真实的一次右键里先后到达，所以这里用一个标志位去重：**第一次**信号发包，
    /// 后面的同向信号一律忽略。
    static GRAB_SENT: Cell<bool> = const { Cell::new(false) };

    /// 原版"使用键"当前是不是按着。
    static USE_DOWN: Cell<bool> = const { Cell::new(false) };
}

/// 请求抓住（幂等：已经在抓了就什么都不做）。
pub fn request_grab(host: &mut dyn ClientHost) {
    if GRAB_SENT.replace(true) {
        return;
    }
    // ⚠️ **不要**在这里动 `USE_DOWN`：那是"原版按键状态"的观测值，只有
    // `poll_use_key` 有资格写。在这里清掉的话，下一次轮询会误以为"按键刚刚
    // 被按下"，于是每个 tick 都重复调一次 `request_grab`（虽然会被幂等挡掉、
    // 不会多发包，但会白白刷日志）。
    send(host, KIND_GRAB);
}

/// 请求放下（幂等：没在抓就什么都不做）。
pub fn request_release(host: &mut dyn ClientHost) {
    if !GRAB_SENT.replace(false) {
        return;
    }
    send(host, KIND_RELEASE);
}

/// 真的把控制包发给服务端。
fn send(host: &mut dyn ClientHost, kind: u8) {
    // 发不出去也不吵：引擎会自己报错（比如对端没装本模组）。
    let _ = host.send_payload_to_server(
        &PayloadId(CHANNEL.to_owned()),
        PayloadBytes(vec![kind]),
    );
}

/// 原版"使用键"被按下（右键）。
///
/// 原版钩子 `interaction_key_mapping_triggered`：这是**语义**上的"使用键"，
/// 和玩家按键的绑定无关（右键、键盘上绑到 `key.use` 的键都算）。
///
/// ⚠️ 只认**主手**：原版 `Minecraft.startUseItem` 主手失败后会再试副手，钩子
/// 因此可能报两次；Java 版判定"徒手"只看主手，所以这里也只看主手。
pub fn on_use_key_pressed(host: &mut dyn ClientHost, hand: Hand, attempt: InteractionAttempt) {
    if hand != Hand::Main {
        return;
    }
    // `Held` 是按住时的重复，不是新的一次点击。
    if attempt != InteractionAttempt::Press {
        return;
    }
    request_grab(host);
}

/// 鼠标按钮事件 → 控制包。
///
/// 只对**跳变**发包：按下发"抓住"，松开发"放下"。
pub fn on_mouse_button(host: &mut dyn ClientHost, button: i32, pressed: bool) {
    if button != MOUSE_RIGHT {
        return;
    }
    if pressed {
        request_grab(host);
    } else {
        request_release(host);
    }
}

/// 每个客户端 tick 读一次原版"使用键"的按住状态。
///
/// 按下 → 抓住；从按着变成松开 → 放下。
///
/// 为什么要有这条：真实鼠标的松开**只有**鼠标钩子能报（`player_stop_using_item`
/// 在空手右键时根本不触发），而原版的按键状态是"使用键还按着吗"的权威答案，
/// 两个来源互补。
pub fn poll_use_key(host: &mut dyn ClientHost) {
    let down = host
        .mapping(USE_MAPPING)
        .ok()
        .flatten()
        .map(|mapping| mapping.down)
        .unwrap_or(false);
    let was = USE_DOWN.replace(down);
    if down == was {
        return;
    }
    if down {
        request_grab(host);
    } else {
        request_release(host);
    }
}

/// 控制包的服务端处理器。
pub struct Handler;

impl IPayloadHandler for Handler {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        // 坏包一律**静默忽略**：返回 `Failed` 会把会话打断（SDK 文档："Return
        // `Failed` when application decoding fails; the session ... fails"）。
        let Some(kind) = payload.0.first().copied() else {
            return Ok(());
        };
        if kind != KIND_GRAB && kind != KIND_RELEASE {
            return Ok(());
        }
        // ⚠️ **排到主线程上处理**。
        //
        // 布娃娃的物理状态只存在世界 tick 那条线程的 `thread_local` 里
        // （`server::LEVELS`）。SDK 说网络处理器要用 `enqueue_work` 排到逻辑主
        // 线程上，而"主线程提交会当场执行"⇒ 无论处理器本来在哪条线程，最终都
        // 在**世界 tick 那条线程**上跑，看到的是同一份物理状态。
        //
        // 万一排不上（`enqueue_work` 失败），退回到当场处理：`server::try_grab`
        // 自己会判断"这条线程看不看得见物理世界"，看不见就排队交给世界的 tick。
        let work: Arc<dyn PayloadWork> = Arc::new(Work { kind });
        if context.enqueue_work(work).is_err() {
            dispatch(context, kind);
        }
        Ok(())
    }
}

/// 排到主线程上执行的那份工作。
struct Work {
    kind: u8,
}

impl PayloadWork for Work {
    fn run(&self, context: &mut dyn IPayloadContext) -> Result<(), String> {
        dispatch(context, self.kind);
        Ok(())
    }
}

/// 处理一条控制包。
fn dispatch(context: &mut dyn IPayloadContext, kind: u8) {
    let Ok(player) = context.player() else {
        return;
    };
    match context.server_host() {
        Ok(host) => match kind {
            KIND_GRAB => {
                super::server::try_grab(host, player);
            }
            KIND_RELEASE => {
                super::server::release(host, player);
            }
            _ => {}
        },
        Err(_) => {
            // 拿不到世界宿主（不在主线程）⇒ 只排队，交给世界的 tick 去处理。
            match kind {
                KIND_GRAB => super::server::request_grab(player.uuid()),
                KIND_RELEASE => super::server::request_release(player.uuid()),
                _ => {}
            }
        }
    }
}
