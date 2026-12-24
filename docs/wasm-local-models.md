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


`reset(uuid)` 只重置一只。实体永久删除时清除对应选择。暂时离开视野不需要重置。`unload(host, &id)` 释放一套资源并清除引用它的选择。切换维度或离开世界时，在 `client_level_unload` 调用 `clear(host)`，重新进入后再加载。

## YSM 动画控制器

示例让酒狐在待机时轻摆尾巴，移动时加快摆动。模型树中需要一个名为 `tail` 的子部件。下面是可以直接传入的完整 JSON。模型和贴图仍由模组提供。

```json
{
  "animations": {
    "animation.fox.rest": {
      "loop": true,
      "animation_length": 2,
      "bones": {
        "tail": { "rotation": [0, "math.sin(q.anim_time * 180) * 8", 0] }
      }
    },
    "animation.fox.move": {
      "loop": true,
      "animation_length": 1,
      "bones": {
        "tail": {
          "rotation": { "0": [0, -25, 0], "0.5": [0, 25, 0], "1": [0, -25, 0] }
        }
      }
    }
  },
  "animation_controllers": {
    "player.main": {
      "initial_state": "rest",
      "states": {
        "rest": {
          "animations": ["fox.rest"],
          "blend_transition": 0.15,
          "transitions": [{ "move": "ctrl.walk || ctrl.run" }]
        },
        "move": {
          "animations": ["fox.move"],
          "blend_transition": 0.2,
          "transitions": [{ "rest": "!ctrl.walk && !ctrl.run" }]
        }
      }
    }
  }
}
```

把静态安装函数替换为下方的 `install`，保留前面的 UUID 注册、选择和回退逻辑。用 `draw_fox` 替代手工传姿势的绘制函数，返回 `false` 时调用原渲染器。如果共享缓存使用互斥锁，请只在取得 `animated_frame` 快照时持锁，绘制前释放。

```rust
use mod_api::{
    BlockEntityDrawContext, ClientHost, EntityRenderState, Identifier, ModelPart,
    entity_skins::{EntitySkins, SkinError, ysm::Inputs},
};

fn install(
    cache: &mut EntitySkins, host: &mut dyn ClientHost, id: Identifier,
    model: &ModelPart, size: [u32; 2], rgba: &[u8], json: &[u8],
) -> Result<(), SkinError> {
    cache.install_animated(host, id, model, size, rgba, &[json], &["player.main"])
}

fn draw_fox(
    cache: &mut EntitySkins, entity: &EntityRenderState,
    draw: &mut dyn BlockEntityDrawContext, running: bool,
) -> bool {
    let mut input = Inputs::from_entity(entity);
    input.set("ctrl.run", u8::from(running) as f32);
    let Some((skin, pose)) = cache.animated_frame(entity, &input) else {
        return false;
    };
    let yaw = entity.living.as_ref().map_or(entity.yaw, |living| living.body_rot);
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], -yaw, [0.0; 3]);
    let ok = skin.draw(draw, &pose, 0xffffffff);
    draw.pop();
    ok
}
```

### 数据与生命周期

- 模组按 `ysm.json` 清单读取普通 JSON 文件。可把动画与控制器分开放入 `files`，传入所有需要的文件字节。根控制器使用文件中的完整 ID，按调用方指定的顺序叠加。动画名先精确匹配，再尝试添加 `animation.` 前缀。
- `install_animated` 先编译再上传。引用缺失、语法错误或资源超限会返回 `SkinError::Animation`。贴图或模型上传失败也会保留旧资源。静态安装会清除该皮肤的动画。
- 模型共享编译结果，UUID 各自保存时钟、变量及混合状态。每秒按 20 tick 计算。重复渲染同一时刻只推进一次，时间倒退时重置。换肤或重载后重新计时。实体离开跟踪范围时调用 `stop_animation(uuid)` 释放播放状态，选择仍保留。
- 不使用皮肤缓存时，可将 `ysm::Program::compile` 的结果放入 `Arc`，每只实体调用一次 `program.player()`。逐帧传入 `player.sample(秒数, &inputs)`，通过 `player.state(控制器名)` 查询活动状态。

### 当前支持范围

| 项目 | 行为 |
| --- | --- |
| 状态 | 默认从 `default` 或指定的 `initial_state` 开始。条件按数组顺序取首个命中。空状态同帧继续，遇到重复状态停止。离开状态时按 `blend_transition` 秒从前一帧姿势淡出。 |
| 子控制器 | `ysm-entry-x` 调用父名称加 `.x`，最多五层。优先检查父级，退出时从深到浅执行退出赋值。`ysm-builtin` 用 `uses_builtin` 通知模组自行提供默认动作。 |
| 骨骼 | 按唯一名称或 `body/tail` 路径绑定。平移使用模型局部像素，旋转从度转为弧度，缩放按基准姿势计算。按权重叠加各通道，保留部件可见性。 |
| 关键帧 | 常量、线性、阶梯、Catmull-Rom、`pre` 和 `post`，支持循环、单次、末帧保持。 |
| 数值表达式 | 支持四则、取余、比较、逻辑、三元、括号、角度制正余弦、绝对值、向上和向下取整。支持 `on_entry` 和 `on_exit` 中的变量赋值。可查询时间、任一或全部动画完成情况。 |
| 输入 | 从实体帧读取移动、潜行、睡眠、游泳、受伤、死亡、头部角度等。用 `Inputs::set` 补充或覆盖数值。物品和骑乘条件需由模组逐帧传入匹配结果，例如 `input.predicate("hold", "mainhand", "$minecraft:apple", true)`。未提供的变量按零处理。 |
| 限制 | 最多 64 份文件共 4 MiB，32 个根层、128 个控制器、1024 个状态、1024 段动画、关键帧与事件合计 32768 个。每层单次采样最多访问 64 个连续跳转状态，表达式最多 512 字节。 |

### MoLang 与动画事件

在上面的移动动画对象内加入以下字段。时间以秒计。相同时间点先执行变量赋值，再生成声音与粒子。状态中的 `sound_effects` 和 `particle_effects` 使用事件数组，在进入状态时触发一次。动画片段使用时间表，支持同一时间多个事件。

```json
{
  "timeline": { "0.25": "v.gain = math.clamp(q.modified_move_speed, 0.2, 1);" },
  "sound_effects": {
    "0.25": { "effect": "step", "volume": "v.gain", "pitch": 1.1 },
    "0.75": { "effect": "step", "volume": "v.gain" }
  },
  "particle_effects": {
    "0.25": { "effect": "dust", "locator": "foot", "bind_to_actor": false,
              "pre_effect_script": "v.steps += 1;" }
  }
}
```

渲染采样只入队。下一次可写的客户端回调中调用 `cache.take_effects(uuid)`，或对独立播放器调用 `player.take_effects()`。取出后释放缓存锁，再把结果传给下面的函数。示例中的 `dust` 是模组已注册的简单粒子键，此处演示直接传入世界坐标。下方的资源映射接口也能自动计算骨骼挂点。只有示例映射的别名会播放。未知别名、无效坐标或宿主拒绝时 `emit` 返回 `false`。声音仅在本客户端播放。`bind_to_actor` 保留在事件中供模组处理，单次发射不会自动跟随骨骼。

```rust
use mod_api::{ClientHost, ParticleKey, ParticleOptions, entity_skins::ysm::Effect};

fn play(
    host: &mut dyn ClientHost, events: Vec<Effect>, origin: [f64; 3],
    foot: [f64; 3], dust: ParticleKey,
) {
    for event in events {
        let at = match &event {
            Effect::Particle { locator: Some(bone), .. } if bone == "foot" => foot,
            _ => origin,
        };
        let _ = event.emit(
            host, at, [0.0, 0.02, 0.0],
            |name| (name == "step").then(|| "minecraft:block.grass.step".to_owned()),
            |name| (name == "dust").then(|| ParticleOptions::simple(dust)),
        );
    }
}
```

- 每个 UUID 独立排队，取出后清空。重复采样不会重放。换肤、重载、停止跟踪或时间回退会丢弃积压事件。每个状态或片段最多 256 条事件，每个播放器最多缓存 128 条。长时间跳帧只补最近 8 个循环，每个活动层一次最多处理 256 条时间表记录。不同层按根控制器顺序处理。
- `q.delta_time` 是本次采样距上次采样的秒数。支持 `v.` 持久变量、`t.` 临时变量、`c.` 上下文输入、`??` 缺省值、复合赋值和带局部计算的返回表达式，例如 `t.a = v.gain ?? 1; return math.lerp(0.5, 1, t.a);`。状态和时间表脚本可以写持久变量，数值返回表达式只允许写临时变量。
- 新增最值、限幅、幂、开方、指数、自然对数、反三角、四舍五入、截断、取模、角度归一、线性及最短角插值、Hermite 平滑等函数。例子包括 `math.atan2(1,0)`、`math.lerprotate(170,-170,0.5)` 和 `q.in_range(q.life_time,1,3)`。表达式拒绝未知函数或错误参数数量。

### 字符串、数组、循环与随机数

以下字段演示在控制器文件顶层声明数组，在进入状态时选择动作并累加数值。用 `input.set_string("context.prefix", "fox_")?` 提供前缀，也可用 `Inputs::set_array` 覆盖文件内的数组。

```json
{
  "arrays": {
    "array.actions": ["idle", "wave"],
    "array.weights": [1, 2, 3]
  },
  "animation_controllers": {
    "maid.misc": {
      "states": {
        "default": {
          "on_entry": [
            "v.action = c.prefix + array.actions[math.random_integer(0,1)];",
            "v.sum = 0; for_each(t.w, array.weights, { v.sum += t.w; });",
            "loop(3, { v.sum += 1; v.sum >= 8 ? break; });"
          ],
          "transitions": [{"wave": "v.action == 'fox_wave'"}]
        },
        "wave": {"animations": ["wave"]}
      }
    }
  }
}
```

示例需要同时提供 `wave` 动画，并把 `maid.misc` 放进根控制器列表。用 `Player::string`、`Player::number` 查看变量。

- 单引号字符串支持拼接、相等和不等比较，比较区分大小写。字符串上限为 512 字节，拼接超限保留左值。数值运算中的字符串作零处理。
- 数组只读，元素支持数字、布尔值和字符串。每个数组 1 到 1024 项。下标截断为整数，负值取第一项，过大则按长度循环。未知数组读取为零。
- `loop` 与 `for_each` 支持嵌套、`break`、`continue` 和条件跳出。单次循环上限 1024，每个实体每次采样共享 8192 步语句及迭代预算，耗尽后停止执行剩余脚本语句。
- `math.random(min,max)` 为浮点随机数，`math.random_integer(min,max)` 包含两端。`math.die_roll(count,min,max)` 和 `math.die_roll_integer` 累加最多 128 次投掷。皮肤缓存用 UUID 初始化独立序列。独立播放器可调用 `seed`。重复绘制同一采样时刻不重新投掷。

### 粒子挂点与资源映射

使用 SDK 映射表把事件别名关联到游戏资源。先在注册阶段申请粒子键，下面的 `particle` 对应 `minecraft:cloud`。根据实际模型修改骨骼名或路径。每个模型编译一次映射并缓存，重载时同步重建。

```rust
use mod_api::{ClientHost, ModelPart, ParticleKey, PartOverride, entity_skins::ysm::{Effect, Resources}};

fn prepare(model: &ModelPart, particle: ParticleKey) -> Result<Resources, String> {
    Resources::compile(model, br#"{
      "sound_effects": {"step": "minecraft:block.grass.step"},
      "particle_effects": {"dust": "minecraft:cloud"},
      "locators": {"foot": {"bone": "body/leg", "offset": [0, 6, 0]}}
    }"#, |id| (id == "minecraft:cloud").then_some(particle))
}

fn play_frame(
    resources: &Resources, host: &mut dyn ClientHost, events: Vec<Effect>,
    pose: &[PartOverride], origin: [f64; 3], body_yaw: f32, scale: f32,
) -> usize {
    resources.emit(host, events, pose, origin, body_yaw, scale, [0.0, 0.02, 0.0])
}
```

将 `animated_frame` 返回的姿势和对应实体的事件一起传入。挂点偏移使用骨骼局部像素。SDK 逐级计算缩放、ZYX 旋转和平移，再应用传入的整体缩放、身体朝向和世界原点。传入参数应与绘制时一致。可用 `Resources::position` 单独求坐标。没有指定挂点的粒子从实体原点发射，指定了不存在的挂点则跳过。映射表支持简单粒子，复杂粒子参数仍使用前面的自定义回调。跳帧积压事件按传入的姿势发射，不重建历史姿势。

这是公开 JSON 格式的子集。尚未实现任意 MoLang 脚本、自动插槽排序或特定第三方模组的内置动作。其他未识别的扩展字段可能被忽略。文件选择器可复制 `.ysm`，SDK 不包含加密容器解析器。

格式参考 [YSM 动画控制器](https://github.com/YesSteveModel/YSM-Wiki-Issues/blob/main/docs/notes/wiki/模型包制作/动画控制器.md) 和 [基岩版控制器文档](https://learn.microsoft.com/en-us/minecraft/creator/reference/content/animationsreference/examples/animationcontroller)。跟踪进度见 [#79](https://github.com/NativeCraftLauncherRust/NCLR/issues/79)。

## 开放模型目录与两只狐狸的换肤示例

把完整目录放到模组数据目录的 `models/fox/` 下。在模型列表点击「导入目录」可保留文件夹结构。这里读取开放的 `ysm.json` 和相对路径引用的资源，不支持加密的单文件模型。

用 `local_pack::discover(host.data_files(), "models")` 扫描当前目录和下一层目录。示例使用 `files.player.model.main` 指向含骨骼和方块的 Bedrock 几何文件，`texture` 数组依次放红狐与雪狐的 PNG 路径。动画文件在 `animation` 映射中，控制器文件在 `animation_controllers` 列表中。把示例里的 `main` 换成实际根控制器名。静态模型传 `&[]`。

世界键由模组提供，使用稳定、不同且符合文件名规则的标识，最长 96 字节。进入世界调用 `enter_world`，玩家确认时调用 `choose_pair`，重进时只调用前者。存档在 `skin-selections/<世界键>.json`，最多 4096 个 UUID。写入失败时本次选择仍可能在内存中生效，应提示玩家并重试保存。退出时调用 `skins.clear(host)` 释放资源。

```rust
use mod_api::{ClientHost, Identifier, entity_skins::{EntitySkins, local_pack::Pack}};

pub fn enter_world(host: &mut dyn ClientHost, world: &str) -> Result<EntitySkins, String> {
    let files = host.data_files();
    let mut skins = EntitySkins::new(&Identifier::from_parts("maid", "fox").unwrap());
    skins.restore_world(files, world)?;
    for (index, name) in ["red", "snow"].into_iter().enumerate() {
        let id = Identifier::from_parts("maid", name).unwrap();
        if let Err(e) = Pack::load(files, "models/fox", index, &["main"])
            .and_then(|pack| pack.install(&mut skins, host, id))
        {
            skins.clear(host);
            return Err(e);
        }
    }
    Ok(skins)
}

pub fn choose_pair(host: &dyn ClientHost, skins: &mut EntitySkins,
                   world: &str, first: u128, second: u128) -> Result<(), String> {
    if first == second || first == 0 || second == 0 {
        return Err("expected two distinct UUIDs".into());
    }
    for (uuid, name) in [(first, "red"), (second, "snow")] {
        if !skins.select(uuid, &Identifier::from_parts("maid", name).unwrap()) {
            return Err(format!("missing skin {name}"));
        }
    }
    skins.save_world(host.data_files(), world)
}
```

## 游戏内模型选择器

完整接入见 [YSM Lab](../examples/ysm_lab/README.md)。目录选择请求用 `host.pick_data_files(mod_id, &["ysmfolder".into()])`，目的目录固定为模组数据目录下的 `models`。仅在 `Picker::open` 的目录为 `models` 时启用导入。选择器关闭时继续调用 tick 直到返回 true，世界卸载时提前调用 dispose 释放预览贴图。

单独加载可用 `Pack::load_auto(files, dir, texture)`。给 `tick` 和 `reload_selected` 同时传 `&["@auto"]` 开启自动绑定，空列表仍是静态模式。模组注册阶段将 `Registrar::particle_key` 返回的键交给 `EntitySkins::bind_particle`，安装后用 `resources(uuid)` 取得自动解析的映射。事件仍由模组在可写回调调用 emit。

支持同一骨骼混合使用 `cubes` 和 `poly_mesh`。网格使用 `positions`、`normals`、`uvs` 和 `polys`。每个角的索引顺序为位置、法线、UV，支持三角形、四边形及等长数组的 `tri_list`、`quad_list`。超过四个角的面请先三角化。默认按贴图像素换算 UV，`normalized_uvs: true` 直接使用归一化 UV。渲染器每面只接收一条法线，使用角法线的归一化平均值。三角形复用末顶点。方块与网格共享 8192 面预算。

下面的 HMOD 示例在主手空手与 `maid:fox` 交互时打开列表。把这些钩子合并到模组现有的 Hooks 实现。用实际模组 ID、实体类型、渲染器的身份键替换示例值。模组应在进入世界时调用 `enter` 并提供稳定的独立世界键，离开时关闭界面、清空世界键并调用 `skins.clear(host)`。渲染器需使用同一个 EntitySkins。示例以静态模式加载，启用动画时给 `reload_selected` 和 `tick` 传相同的根控制器列表。

将模型放在 `horizon-mod-data/maid/models/<目录名>/ysm.json` 及其相对资源路径下。刷新会重新扫描列表，点击某项进入可旋转和缩放的 3D 预览，点击「应用」才安装本次预览的资源。替换资源后重进世界或调用 `reload_selected`。保留 `local/p` 开头的模型路径给选择器使用。保存键取决于目录和贴图序号，避免重命名目录或调整贴图顺序。扫描最多读取 4 MiB 清单，每包最多 256 张贴图，合计最多 1024 个选项。取消不改变选择，恢复默认只重置当前实体。

```rust
use mod_api::{
    ClientHost, ClientTickPreEvent, EntityInteractEvent, Flow, Hand, Hooks, HostSide,
    InteractionResult, ScreenMouseButtonPressedPreEvent, ScreenRenderPostEvent,
    entity_skins::{EntitySkins, local_pack::picker::Picker},
};
use std::sync::Mutex;

pub struct FoxUi {
    pub world: Mutex<String>,
    pub skins: Mutex<EntitySkins>,
    pub screen: Mutex<Option<Picker>>,
}

impl Default for FoxUi {
    fn default() -> Self {
        let key = mod_api::Identifier::from_parts("maid", "fox").unwrap();
        Self { world: Mutex::new(String::new()), skins: Mutex::new(EntitySkins::new(&key)),
               screen: Mutex::new(None) }
    }
}

impl FoxUi {
    pub fn enter(&self, host: &mut dyn ClientHost, world: &str) -> Result<Vec<String>, String> {
        let mut skins = self.skins.lock().unwrap();
        let mut key = self.world.lock().unwrap();
        key.clear();
        skins.clear(host);
        skins.restore_world(host.data_files(), world)?;
        *key = world.to_owned();
        mod_api::entity_skins::local_pack::picker::reload_selected(
            host, &mut skins, "maid", "models", &[])
    }
}

#[mod_api::horizon_mod]
impl Hooks for FoxUi {
    fn entity_interact(&self, side: HostSide<'_>, e: &mut EntityInteractEvent<'_>)
        -> Option<InteractionResult>
    {
        let HostSide::Client(host) = side else { return None };
        if e.kind != "maid:fox" || e.hand != Hand::Main || e.stack.is_some() {
            return None;
        }
        let uuid = host.entity(e.entity as u32)?.known_uuid(host)?;
        let picker = Picker::open(host, &self.skins.lock().unwrap(),
            "maid", "models", &self.world.lock().unwrap(), uuid).ok()?;
        *self.screen.lock().unwrap() = Some(picker);
        Some(InteractionResult::Consume)
    }

    fn screen_render_post(&self, host: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
        if let Some(p) = self.screen.lock().unwrap().as_mut() {
            p.render(host, e);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost,
        e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        self.screen.lock().unwrap().as_mut().map_or(Flow::Continue, |p| p.press(host, e))
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        let mut screen = self.screen.lock().unwrap();
        if let Some(p) = screen.as_mut() {
            if p.tick(host, &mut self.skins.lock().unwrap(), &self.world.lock().unwrap(), &[]) {
                *screen = None;
            }
        }
    }
}
```
