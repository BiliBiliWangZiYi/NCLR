//! Horizon 胶水层：把 Horizon 的世界、实体与渲染接到物理内核上。
//!
//! * `server`：服务端权威模拟 + 快照广播（对应 Java 的 `ServerRagdolls`）。
//! * `command`：`/galaxyproline ragdoll ...` 命令。
//! * `state`：客户端的姿态仓库与插值（对应 Java 的 `ClientRagdolls`）。
//! * `net`：原始 play 频道上的消息格式。
//! * `collision`：Horizon 方块盒与流体 → 物理内核的 `CollisionWorld` 接口。
//! * `topology`：玩家布娃娃的拓扑（宽手臂 / 细手臂）。
//! * `skin`：从玩家档案判断是不是细手臂。
//! * `playerskin`：从玩家档案解出皮肤贴图的 atlas 名与手臂粗细。
//! * `equipment`：死者身上的盔甲与手持物（渲染用）。
//! * `grab`：拖动交互（右键抓住、拖动、放下）的控制频道与鼠标钩子。
//! * `player_model`：物理骨骼 → 玩家模型部件的映射（段名 + 模型空间中心）。
//! * `renderer`：用玩家真实皮肤把布娃娃画成玩家模型（注册渲染器）。
//! * `sha1`：手写的 SHA-1（皮肤在共享图集里的 sprite 名要它）。
//! * `render`：线框退路（没有锚点实体时）。

pub mod collision;
pub mod command;
pub mod equipment;
pub mod grab;
pub mod net;
pub mod player_model;
pub mod playerskin;
pub mod render;
pub mod renderer;
pub mod server;
pub mod sha1;
pub mod skin;
pub mod state;
pub mod topology;
