//! Galaxy Physics —— 玩家布娃娃的 Horizon 原生模组。
//!
//! 这是原 Fabric 主模组「No End By Murder」里**布娃娃效果**的独立移植：
//! 只保留布娃娃，不带主模组的战斗、物品、命令与尸体战利品玩法。
//!
//! 目录分工：
//!
//! * `physics/`：Java 原库 `dev.galaxyproline.physics` 的逐文件移植。纯算法、零外部依赖、
//!   完全不认识 Minecraft / Fabric / Horizon。它能独立 `cargo test`。
//! * `horizon/`：胶水层。把 Horizon 的世界、实体与渲染接到物理内核上。
//!
//! 运行模型：**服务端权威**。
//!
//! * 服务端在玩家死亡时生成布娃娃，每 tick 推进一次物理，把姿态快照广播给
//!   该世界的玩家（一条原始 play 频道）。
//! * 客户端只收快照并插值，从不做模拟；渲染是**带玩家真实皮肤的玩家模型**。
//!
//! 渲染那部分绕开了 typed API 的一堵墙：世界空间的绘制上下文没有带贴图的
//! 模型部件，只有实体局部上下文有。布娃娃是永久的、不是实体，所以这里用
//! Horizon 自带的「注册渲染器」：模组声明一个 content 实体类型当锚点实体，
//! 服务端每 tick 把它**贴到**布娃娃根节点上（锚点永远在尸体身上，所以
//! 剔除与碰撞都跟着尸体走），客户端的渲染器按它的 id 找回姿态，把它当成
//! 坐标系原点、按**绝对世界坐标**把布娃娃画出来。详见 `horizon::renderer`。

pub mod horizon;
pub mod physics;

use std::sync::Arc;

use mod_api::{
    ClientHost, ClientPacketEvent, ClientResourcesReloadedEvent, ClientSetupEvent,
    ClientTickPreEvent, EntityInteractEvent, EntityJoinLevelEvent, EntitySizeEvent, Flow, Hooks,
    Host, HostSide, Identifier, InteractionKey, InteractionKeyMappingTriggeredEvent,
    LevelTickPreEvent, LevelUnloadEvent, LivingDeathEvent, MouseButtonPostEvent,
    MouseButtonPreEvent, PayloadId, RegisterCommandsEvent, RegisterEntityRenderersEvent,
    RegistrationContext, Registrar, RenderLevelStageEvent, RenderLivingPreEvent,
    RunModCommandEvent, ServerHost, ServerStoppedEvent,
};

use horizon::grab;
use horizon::net::{self, Message};
use horizon::renderer::RagdollRenderer;

/// 模组本体。
///
/// `Hooks` 要求实现者 `Default + Send + Sync`；本模组不在这里放任何状态：
/// 服务端的状态在 `horizon::server`（线程局部），客户端的在 `horizon::state`（带锁）。
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// 注册布娃娃的网络频道。
    ///
    /// 两条频道**方向不同，所以机制也不同**：
    ///
    /// * `galaxy_physics:ragdoll` —— 服务端 → 客户端的**姿态快照**，走
    ///   **raw（原始）play 频道**：不需要协商版本号，原样字节进出，和 Fabric 版
    ///   "整包透传物理库编码的二进制快照"的做法一致。客户端侧用 `client_packet`
    ///   钩子收，不挂处理器。
    /// * `galaxy_physics:ragdoll_ctrl` —— 客户端 → 服务端的**拖动控制**
    ///   （"抓住" / "放下"），走 **typed（协商过的）serverbound 载荷**，服务端挂
    ///   处理器。
    ///
    /// ⚠️ 两条**必须分开**：服务端控制频道的处理器只认控制包，混用的话服务端
    /// 会把快照包当成坏包。
    ///
    /// ⚠️ **控制频道为什么不能用 raw**：SDK 里 raw 频道"不进协商 offer"
    /// （`Payloads::declarations()` 只列 typed 声明），而
    /// `ClientHost::send_payload_to_server` 要求的是"当前协议的**冻结声明**"——
    /// 客户端手上只有协商过的 typed 声明才有冻结声明。用 raw 发包，引擎直接回
    /// `UnknownPayload`（"没有本地声明"），包**根本发不出去**（这正是之前
    /// "命令能抓、右键抓不到"的根因）。
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        // ① 姿态快照：服务端 → 客户端，raw 频道。
        registrar
            .payload_handlers()
            .registrar("1")
            .play_raw(PayloadId(net::CHANNEL.to_owned()), None);
        // ② 拖动控制：客户端 → 服务端，typed（协商过的）serverbound 载荷。
        //
        // `optional()`：没有装这个模组的普通客户端也**照样能进服**——缺这条
        // 载荷只是抓不了布娃娃，不该把人挡在门外。
        registrar
            .payload_handlers()
            .registrar("1")
            .optional()
            .play_to_server(PayloadId(grab::CHANNEL.to_owned()), Arc::new(grab::Handler));
    }

    /// 注册命令：`/galaxyproline ragdoll ...`。
    fn register_commands(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        horizon::command::register(host, event);
    }

    /// 执行命令：`/galaxyproline ragdoll ...`。
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        horizon::command::run(host, event)
    }

    /// 注册布娃娃实体的客户端渲染器。
    ///
    /// 这是"带贴图的模型部件"唯一能在**世界空间**用的地方：渲染器的姿势栈
    /// 起点就是实体的位置，而 `model_part` 能指定 sprite 名——皮肤在共享图集里
    /// 的 sprite 名就是皮肤 URL ⇒ 布娃娃能用玩家真实皮肤画成玩家模型。
    fn register_entity_renderers(
        &self,
        _context: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        event.renderers.register(
            horizon::renderer::ENTITY_TYPE.to_owned(),
            Arc::new(RagdollRenderer),
        );
    }

    /// 实体尺寸重算：把**锚点实体**的碰撞箱清零。
    ///
    /// 锚点是"只用来渲染"的隐藏实体（布娃娃本体不是实体，画尸体要靠它）。
    /// 它用的是 `minecraft:villager` 模板 ⇒ 自带一个村民大小的碰撞箱 ⇒
    /// 玩家靠近尸体时会被这个看不见的盒子**推开**（用户实测：靠近尸体有
    /// 概率被推开）。
    ///
    /// SDK 没有 `set_collidable` / `set_pushable` 之类接口，实体类型的 JSON
    /// 也没有碰撞盒字段；服务端能改实体盒子的杠杆只有这一个钩子——把 `size`
    /// 三项都写成 0，"零尺寸"是合法的（`entity_size` 的文档明说）。
    ///
    /// ⚠️ 这个钩子**只在服务端对"自己的 mob"生效**；客户端上"别的实体的
    /// 副本保持原版尺寸"，所以客户端的本地预测仍然带着一个村民大小的盒子。
    /// 曾试过用实体类型 JSON 里的 `minecraft:scale`（属性下限 0.0625）压小
    /// 客户端的盒子——**实测无效**（F3+B 的 hitbox 可视化显示仍是
    /// 0.6 × 1.95 的完整村民盒）⇒ 已撤回，实体类型回到纯
    /// `{"template": "minecraft:villager"}`。
    ///
    /// 客户端侧残留的碰撞盒靠**贴体锚点**兜底：锚点每 tick 被服务端挪到
    /// 尸体的根节点上，盒子永远在尸体身上，不会像旧架构那样滞留在尸体滚走
    /// 之后的旧位置（那正是用户截图里红圈标注的"隐形碰撞"）。
    ///
    /// ⚠️ 钩子只给 `EntityRef`，读不到实体的 NBT、名字或类型 ⇒ 只能靠
    /// [`horizon::server::is_anchor`] 里的 id 登记簿认出"这是我们的锚点"。
    /// 登记簿在 `summon_anchor` 成功后写入，所以**刚生成的那一瞬间**（还没
    /// 来得及登记）用的是原版尺寸——那时候玩家正躺在死亡点、还没复活，
    /// 推不到人。
    ///
    /// ⚠️ 锚点**不能冻结 tick**（冻结的实体不 tick，这个钩子就不会触发），
    /// 所以它现在照常 tick，只是每 tick 被服务端挪到尸体的根节点上
    /// （贴体锚点，见 `horizon::server::follow_anchor`）。
    fn entity_size(&self, _host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        if horizon::server::is_anchor(event.entity.id()) {
            event.size[0] = 0.0;
            event.size[1] = 0.0;
            event.size[2] = 0.0;
        }
    }

    /// 玩家右键命中**锚点实体**时：把这次交互"用掉"，但**不挥手**。
    ///
    /// 用户实测（2026-12-02）：拖拽布娃娃时玩家**一直挥手**——准星对着尸体
    /// （锚点实体自带一个村民大小的碰撞盒），右键同时命中了实体，原版就播
    /// 摆手动画；按住右键时原版每 4 tick 重复一次 ⇒ 手臂一直在摆。
    ///
    /// SDK 的 `InteractionResult` 语义（`horizon-mod-vocab/src/item/types.rs`）：
    ///
    /// * `Success` —— 用了，并且**挥手**；
    /// * `SuccessServer` / `Consume` —— 用了，**不挥手**；
    /// * `Fail` / `Pass` / `TryWithEmptyHand` —— 继续往下走。
    ///
    /// 所以返回 `Consume`：这次右键被锚点"吃掉"，**不摆手**，也不会继续命中
    /// 后面的实体。
    ///
    /// ⚠️ **不要**用 `entity_interact_specific`：它的文档明写"a claim swings
    /// the hand and ends the click"——取消反而会摆手。
    ///
    /// ⚠️ **不要**全局改 `interaction_key_mapping_triggered` 的 `swing_hand`：
    /// 那会把吃、放、开这些正常的右键也一起干掉。
    ///
    /// ⚠️ 两边都要答（side=both，"Both logical sides answer independently"）：
    /// 只答客户端的话，服务端仍会把摆手动画广播给所有人。
    ///
    /// 拖拽本身**不受影响**：抓取走的是我们自己的控制频道
    /// （`galaxy_physics:ragdoll_ctrl`），与这次交互无关。
    fn entity_interact(
        &self,
        _host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        if event.kind == horizon::renderer::ENTITY_TYPE {
            return Some(mod_api::InteractionResult::Consume);
        }
        None
    }

    /// 客户端渲染一个生物之前：把锚点实体在**客户端这一帧**的世界坐标记下来。
    ///
    /// 渲染画布的原点就是实体的位置（引擎文档：画布"starts at the entity's
    /// position, not turned"），所以渲染原点必须取**客户端实际画在哪儿**的那个
    /// 坐标——我们自己插值出来的根节点位置与画布原点之间永远差着"一 tick 的
    /// 位移"（下落时约半格），表现为整具尸体在半格上下跳。
    ///
    /// 这个钩子在同类型模组的渲染器**之前**触发（文档：取消它会跳过
    /// `register_entity_renderers` 注册的渲染器），所以同一帧里缓存到的坐标
    /// 就是渲染器马上要用的那个。
    ///
    /// `EntityRef::position` 是 **side=both**：客户端读的是它自己的实体副本。
    fn render_living_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderLivingPreEvent<'_>,
    ) -> Flow {
        if event.entity.kind != horizon::renderer::ENTITY_TYPE {
            return Flow::Continue;
        }
        // `ClientHost` 是 `Host` 的子 trait，rustc 1.99 支持 trait upcasting，
        // 所以 `&dyn ClientHost` 能上转成 `&dyn Host`。
        let host: &dyn Host = host;
        if let Some(entity) = host.entity(event.entity.id) {
            if let Some(position) = entity.position(host) {
                horizon::state::note_anchor_position(event.entity.id, position);
            }
        }
        Flow::Continue
    }

    /// 客户端 setup：烘焙玩家模型。
    ///
    /// 烘一次就够——玩家模型层是"没有生物用的原版层"，**每次调用都要重读资源**。
    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        horizon::renderer::bake(host);
    }

    /// 资源重载之后重新烘焙玩家模型（资源包换了，玩家模型也可能变了）。
    fn client_resources_reloaded(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientResourcesReloadedEvent,
    ) {
        horizon::renderer::bake(host);
    }

    /// 实体进入世界：把随存档回来的**孤儿锚点**拒掉。
    ///
    /// 布娃娃的物理状态只存在服务端内存里（和 Fabric 主模组一样），关服就没了；
    /// 但锚点实体是普通实体，会被写进区块存档。不清理的话，重启后世界里会留下
    /// 一堆看不见、也找不到姿态的锚点实体。
    fn entity_join_level(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        horizon::server::entity_join_level(event);
        Flow::Continue
    }

    /// 玩家死亡：生成布娃娃。
    fn living_death(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingDeathEvent<'_>,
    ) -> Flow {
        horizon::server::living_death(host, event);
        Flow::Continue
    }

    /// 世界的 tick：推进这个世界的布娃娃并广播快照。
    fn level_tick_pre(&self, host: HostSide, event: &mut LevelTickPreEvent) {
        if let HostSide::Server(host) = host {
            horizon::server::level_tick_pre(host, event.level);
        }
    }

    /// 世界卸载：这个世界的布娃娃全部消失。
    fn level_unload(&self, host: &mut dyn ServerHost, event: &mut LevelUnloadEvent<'_>) {
        match host.level(event.dimension) {
            Some(level) => horizon::server::level_unload(level),
            // 认不出是哪个世界就全清：宁可多清，不要留下悬空的布娃娃。
            None => horizon::server::clear(),
        }
    }

    /// 关服：全部清空。
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        horizon::server::clear();
    }

    /// 客户端收到服务端来的包：布娃娃的生成、快照与移除。
    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        let Some(payload) = event.packet.custom_payload.as_ref() else {
            return;
        };
        if payload.channel != net::CHANNEL {
            return;
        }
        match net::decode(&payload.data) {
            Some(Message::Spawn {
                id,
                anchor,
                origin,
                slim,
                skin,
                equipment,
            }) => {
                horizon::state::note_spawn(&id, slim);
                if anchor != 0 {
                    horizon::state::note_anchor(anchor, &id);
                }
                // 渲染原点：锚点实体的世界坐标（锚点是静止的）。
                horizon::state::note_origin(&id, origin);
                if let Some(location) = skin {
                    horizon::state::note_skin(&id, &location);
                }
                horizon::state::note_equipment(&id, &equipment);
                // 两只手的东西的物品键在这里解：渲染线程拿不到 host。
                for (hand, item) in [
                    (mod_api::Hand::Main, &equipment.hand),
                    (mod_api::Hand::Off, &equipment.off_hand),
                ] {
                    let Some(item) = item else {
                        continue;
                    };
                    let Ok(identifier) = Identifier::parse(&item.id) else {
                        continue;
                    };
                    if let Some(key) = host.item_key(&identifier) {
                        horizon::state::note_hand_item(&id, hand, key, item.count);
                    }
                }
            }
            Some(Message::Snapshot {
                anchor,
                slim,
                snapshot,
            }) => {
                horizon::state::note_spawn(&snapshot.id, slim);
                if anchor != 0 {
                    horizon::state::note_anchor(anchor, &snapshot.id);
                } else {
                    // 服务端说锚点没了（又没重建出来）：退回线框。
                    horizon::state::clear_anchor(&snapshot.id);
                }
                horizon::state::accept(snapshot);
            }
            Some(Message::Remove { id }) => horizon::state::remove(&id),
            None => {}
        }
    }

    /// 客户端 tick：推进客户端时钟、把缓冲的快照喂给插值器、清掉陈旧的条目。
    ///
    /// 同时轮询一次原版"使用键"的按住状态：这是"松开"信号的一个来源（见
    /// [`Mod::interaction_key_mapping_triggered`] 与 `horizon::grab` 的文档）。
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        horizon::state::on_client_tick();
        grab::poll_use_key(host);
    }

    /// 原版"使用键"（右键）被按下。
    ///
    /// 这是**语义**上的信号：玩家把"使用"绑到鼠标右键还是键盘上的某个键，都
    /// 走这个钩子（`InteractionKey::Use`）。
    ///
    /// ⚠️ **不取消**这个事件（返回 `Flow::Continue`）：原版的右键（吃、放、开）
    /// 照常，只是额外给服务端发一个控制包。
    ///
    /// 这条是"抓住"信号里最可靠的一个：真实鼠标右键一定会触发它。能不能抓住、
    /// 抓住哪一段，**全在服务端判定**（`horizon::server::try_grab`）。
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key == InteractionKey::Use {
            grab::on_use_key_pressed(host, event.hand, event.attempt);
        }
        Flow::Continue
    }

    /// 鼠标右键按下/松开：请求抓住布娃娃 / 放下。
    ///
    /// ⚠️ **不取消**这个事件（返回 `Flow::Continue`）：原版的右键（吃、放、开）
    /// 照常，只是额外给服务端发一个控制包。
    ///
    /// 能不能抓住、抓住哪一段，**全在服务端判定**（`horizon::server::try_grab`），
    /// 客户端只负责把"右键按下了 / 松开了"告诉服务端。
    ///
    /// pre 与 post 两个钩子都接：SDK 没写死"松开右键时 pre 钩子一定触发"，
    /// 两个都接、靠 `horizon::grab` 里的状态机去重 ⇒ 同一次点击只发一个包。
    fn mouse_button_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut MouseButtonPreEvent,
    ) -> Flow {
        grab::on_mouse_button(host, event.button, event.pressed);
        Flow::Continue
    }

    /// 鼠标右键按下/松开（兜底 + 去重，见 [`Mod::mouse_button_pre`]）。
    fn mouse_button_post(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPostEvent) {
        grab::on_mouse_button(host, event.button, event.pressed);
    }

    /// 世界渲染：给没有锚点的布娃娃画胶囊线框（退路）。
    ///
    /// 有锚点的布娃娃由实体渲染器画成带皮肤的玩家模型，这里不重复画。
    fn render_level_stage(&self, _host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        horizon::render::render_level_stage(event);
    }
}
