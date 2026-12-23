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
3. 在可访问宿主的阶段用 `keep_model` 缓存支持的几何。通过 `register_entity_renderers` 注册实体类型的渲染器，在 `EntityRenderer::submit` 按 `entity.id` 查找当前选择并用 `draw.kept_model` 绘制。网络实体 ID 仅用于当前世界，持久化选择应关联模组自己的稳定标识。
4. 实体移除及换世界时清理映射，最后一个引用释放后调用 `free_model`。不要每帧重新读文件或构建模型。

## 支持边界

文件选择器仅负责本地导入。当前没有直接将加密 `.ysm` 转为骨骼、网格、UV、贴图和动画的接口，也没有完整的 YSM 控制器或通用实体动态贴图绑定。上述渲染流程适用于模组已经能解析且能映射到引擎模型和材质的数据。参见 [#79](https://github.com/NativeCraftLauncherRust/NCLR/issues/79)。
