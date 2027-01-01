# perkgate_horizonmatica

NCLR WASM 版不再静态依赖 `serverkeys` crate，也不在 `horizon-mod.toml` 声明对 `serverkeys` 的模组依赖。

## 替代实现与 channel 冲突结论

- 原实现调用 `serverkeys::client_perk_tier("printer")` 读取 `serverkeys:perks` 推送的逗号分隔 perk 列表（`progression:<name>` 为 tier 1，`progression:<name>#<n>` 为 tier n）。
- 引擎不允许两个模组重复声明同一个 negotiated `play_to_client` payload channel：`PartRegistrar::declare_payload` 会以 `duplicate payload registration` 拒绝加载，命名空间也要求归属声明者（`serverkeys`）；`RegisterClientPayloadHandlersEvent` 同样只允许声明者模组附加且该 payload 尚未绑定回调。`play_raw` 虽支持多模组监听同一原始 channel，但它只能接收服务端 handler，不能接收 clientbound 推送，且会与已有的 negotiated `serverkeys:perks` 声明冲突。
- 因此本模组改为通过 `Hooks::client_packet` 只读监听客户端收到的 `serverkeys:perks` 自定义数据包（`event.packet.custom_payload`），在 crate 内用 `Mutex` 保存 perk 列表并内嵌相同的 `client_perk_tier` 逻辑。`client_packet` 在数据包分发前触发，不要求本模组声明该 channel，因此**可以与 `serverkeys` 客户端同时加载而互不冲突**，也彻底消除了静态链接 `serverkeys` 导致两个 `horizon_mod_abi` 导出符号冲突的问题。
- 状态在收到 perk 列表前视为“未知”（`None`，不锁门，与原 `serverkeys` 行为一致），在 `client_disconnecting` 与 `client_player_logging_out` 时清空。

## 已知边界

- 本模组只被动读取服务端已发出的 `serverkeys:perks` 数据包，不代发 `serverkeys:action` 的 `hello:5` 握手（避免让服务端误以为客户端装有完整的 `serverkeys` 键位/界面模组）。如果某服务端只在收到官方 `serverkeys` 客户端 hello 后才推送 perk 列表，那么在没有 `serverkeys` 客户端的环境里本模组收不到列表并保持不锁门；服务端主动推送 perk 列表的环境不受影响。
- 打包脚本 `mods/horizonremaining/build.py` 若仍把 `perkgate_horizonmatica` 列在 `LINKED_PROVIDERS["perkgate_horizonmatica"] = "serverkeys"` 中，`build.py` 的 `inventory()`/`validate()` 仍会要求 manifest 声明 `serverkeys` 依赖并检查 `[wasm.linked]`。本目录按解耦要求已移除该 manifest 依赖，外层构建流程需同步去掉该映射及 `Cargo.lock` 中 `port-perkgate_horizonmatica` 的 `port-serverkeys` 条目（这些文件不在本次允许修改范围内）。
