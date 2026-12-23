# HMOD 本地模型导入与显示

## 在 iOS 选择文件

在模组自己的界面按钮中调用 `ClientHost`。扩展名用小写，不带点。

```rust
let started = host.pick_data_files(mod_id, &["ysm".into()]);
```

若返回 `false`，检查模组 ID、平台支持和是否已有请求。成功后在后续界面更新中轮询 `host.data_file_import(mod_id)`。不要阻塞游戏线程。

- `Picking` 表示仍在选择，`Idle` 表示没有待处理的结果。
- `Done { copied }` 只报告成功复制的数量。零可能表示取消或没有符合条件的文件。
- `Unavailable` 表示无法显示选择器。读取完成或不可用状态后结果会清空。为以后新增的状态保留匹配分支。

单个文件上限为 128 MiB。同名文件在复制完成并核对大小后替换。大小一致不能证明模型内容有效。请在重新解析成功后再释放旧模型。

## 刷新与切换

1. 导入完成后用 `Host::data_files` 获取模组目录的文件接口，按页列出文件，通过 `ConfigPath` 读取。目录位于游戏目录下的 `horizon-mod-data/<mod_id>/`。返回值不包含用户的外部文件路径。
2. 对模组已支持的开放几何和贴图格式，先检查版本、尺寸和资源预算。缓存键应包含内容版本，同名重导入也需刷新。解析失败时保留上次可用的渲染结果并提示原因。
3. 使用下方的 `EntitySkins` 缓存模型与 RGBA8 贴图。重复安装相同 ID 会更新共享该皮肤的所有实体。如果只想更新一只，请使用另一个 ID 并单独选择。

## 每只实体独立换肤

更新 SDK 后用 `mod_api::entity_skins`。这组工具调用现有 ABI 1 接口。模组需要在自己的实体渲染器和选择界面中接入。下面的 `maid:fox` 和 `maid` 是示例，请替换为实际实体类型和模组命名空间。

- 每个世界创建一个 `EntitySkins::new(&key())`，让选择界面和对应渲染器使用同一份缓存。将 `register(event)` 放入 `register_entity_render_state_modifiers`。在 `register_entity_renderers` 中注册已有渲染器，避免重复覆盖同类型注册。
- 在有可写宿主的客户端回调中用 `load` 安装模型。保留模型 ID 和 `entity_skins/<模型路径>/0`、`/1` 两个贴图名供缓存使用。单模型上限为 256 个部件、8192 个面。贴图每边最多 2048 像素，每模组共 16 MiB。重载时新旧图要能同时放入图集。上传或模型校验失败时显示错误，沿用旧选择。
- 玩家点击某个实体后调用 `choose`。没有已知 UUID 或皮肤未安装时返回 `false`。先等待服务器同步稳定标识。不要用可复用的网络编号代替 UUID。此选择仅在本客户端生效。
- 在渲染器的 `submit` 内调用 `render`，传入对应模型本帧的骨骼姿势，静态模型传 `&[]`。`original` 应是原来的渲染器，不能传包装器自身。根据模型的局部坐标调整朝向和缩放。每帧都可单独设置姿势，不影响共享模型的其他实体。

```rust
use mod_api::{
    BlockEntityDrawContext, ClientHost, EntityRef, EntityRenderer, EntityRenderState,
    Identifier, ModelPart, PartOverride, RegisterEntityRenderStateModifiersEvent,
    entity_skins::{EntitySkins, SkinError, SkinIdentity},
};

fn key() -> Identifier {
    Identifier::from_parts("maid", "skin_uuid").unwrap()
}

fn register(event: &mut RegisterEntityRenderStateModifiersEvent<'_>) {
    event.modifiers.register("maid:fox".into(), std::sync::Arc::new(SkinIdentity(key())));
}

fn load(
    cache: &mut EntitySkins, host: &mut dyn ClientHost, id: Identifier,
    root: &ModelPart, size: [u32; 2], pixels: &[u8],
) -> Result<(), SkinError> {
    cache.install(host, id, root, size, pixels)
}

fn choose(
    cache: &mut EntitySkins, host: &dyn ClientHost, fox: EntityRef, skin: &Identifier,
) -> bool {
    cache.select_entity(host, fox, skin)
}

fn render(
    cache: &EntitySkins, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext,
    pose: &[PartOverride], original: &dyn EntityRenderer,
) -> Result<(), String> {
    if let Some(skin) = cache.resolve(entity) {
        let yaw = entity.living.as_ref().map_or(entity.yaw, |living| living.body_rot);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -yaw, [0.0; 3]);
        let drawn = skin.draw(draw, pose, 0xffffffff);
        draw.pop();
        if drawn {
            return Ok(());
        }
    }
    original.submit(entity, draw)
}
```

## 存档与释放

`selected(uuid)` 返回可持久化的皮肤 ID。需要重进恢复时，将 UUID 和皮肤 ID 按世界保存到模组数据，在下次加载相应模型后用 `select(uuid, &id)` 恢复。不要持久化渲染句柄。模组自行决定存档时机。

`reset(uuid)` 只重置一只。实体永久删除时清除对应选择。暂时离开视野不需要重置。`unload(host, &id)` 释放一套资源并清除引用它的选择。切换维度或离开世界时，在 `client_level_unload` 调用 `clear(host)`，重新进入后再加载。

## 支持边界

文件选择器可复制 `.ysm`。SDK 接受模组已经能读取的模型树和 RGBA8 像素，没有内置加密 `.ysm` 解析器或 YSM 动画控制器。文件复制成功不代表模型可以显示。参见 [#79](https://github.com/NativeCraftLauncherRust/NCLR/issues/79)。
