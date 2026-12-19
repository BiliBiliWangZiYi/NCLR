# Fabric 新物品与自定义生物联机测试

Java 26.3，协议 777。客户端可从 JAR 提取资源。下面的联机测试分别验证 Polymer 创造栏同步与两种固定注册表适配。每次测试只启用与服务器对应的内容包。

## 选择启动版本

在「版本」页或首页版本列表中选择内置的 **Java Native Server**，再打开「模组」点「导入 JAR」。第一次启动或升级会保留原本的普通版本选择。专用版的游戏主菜单只提供多人游戏作为游戏模式，保留设置、辅助功能和退出等操作。自建同名配置不会开启此功能。

普通版本只提供 .hmod 导入。切回普通版本后，JAR 转换包会从启动器列表、首页数量以及游戏的已安装列表和资源加载中排除。普通 .hmod 模组保持可用。资源包文件及开关仍保留，再次选择 Java Native Server 时恢复。请在启动游戏前完成切换。

## More Tools 1.10.1+26.3

使用内置的 **Java Native Server**，在模组列表启用 `moretools.hmod`。已成功导入同版本 JAR 的用户可保留原转换包。完全退出再启动，进入装有 More Tools 和 Fabric API 的 26.3 服务器。进入创造模式后打开物品栏，点面板上方的右箭头翻页，选择钻石锤图标。仅有这款模组时它在第 2 页。搜索页输入 `moretools:` 可查看全部 35 把工具。普通物品栏和生存模式不会显示创造标签。

- 通用转换包中的 `data/` 仅存档，加载时只挂载 `assets/`。More Tools 的 `vein_hammer_applicable` 引用了服务器提供的 `#c:ores`，把它混入本地原版方块标签会触发 `unresolved block tags`。挂载规则写入缓存标识，已导入的旧包会按新规则重新构建。Duck Mod 和下界合金粒的专用声明保持不变。
- 服务器的 Polymer 0.18.2 在配置阶段发送 `polymer:hello`。客户端只在专用版和协议 777 下答复，声明支持同步生命周期 v6 和创造栏 v15。服务器会在游戏阶段下发标签名、图标、列表和搜索物品。未收到对应同步时不生成本地物品 ID。
- 物品以原版载体、`minecraft:item_model` 和 `$polymer:stack` 等组件传输。客户端保留原始组件，使用已导入的 JAR 资源渲染，取物走原版创造槽位协议。切换服务器和断开连接都会清空标签。
- 仅接入 Polymer 单独定义的创造标签。向原版分类插入物品、任意 Fabric 注册表、Java 客户端逻辑和 More Tools 范围挖掘描边不在此适配中。
- 回环测试服使用 Fabric Loader 0.20.1，`mods/` 仅放 `fabric-api-0.170.0+26.3.jar` 和原始 JAR 的副本 `moretools.jar`。给下方联机命令加 `--moretools`。测试检查 35 把工具、图标、搜索、界面及手持模型，取出钻石锤后通过服务端 `clear horizonprobe moretools:diamond_hammer 0` 检查身份，随后断开重连。

## Duck Mod 5.0.1

下载 [Duck Mod 5.0.1 Fabric](https://modrinth.com/mod/mcduckmod/version/lvGmqGkc)。选择 Java Native Server，在「模组」页先停用下界合金粒，再点「导入 JAR」选择原始文件。启动器将生成并启用 `horizon-mods/duckmod-5.0.1.hmod`。完全退出并重新打开应用，在多人游戏中连接已装 Duck Mod 和 Fabric API 的 26.3 服务器。服主可用 `/summon duckmod:duck ~ ~ ~2` 和 `/give @s duckmod:duck_spawn_egg` 检查。不要向客户端导入 Fabric API。

如果装过早期鸭子测试包，先备份并移走旧的 `horizon-mods/duckmod-5.0.1.hmod`，再导入原始 JAR。同名异内容的包会被拒绝覆盖。旧包只有温带成鸭贴图和鸡模板，单独更新应用不会补齐模型。

- Rust 在导入时校验原始 JAR 的大小和 SHA-256，读取模型声明及资源。转换产物含 6 件物品、3 套鸭子模型、6 张鸭子贴图、语言及声音资源。实体表注册鸭子与白蛋投射物。鸭子仍使用鸡的物种与动作模板，成年宽 0.4、高 0.7，视点高 0.644。
- 模型层来自 `AdultDuckModel`、`BabyDuckModel`、`ColdDuckModel` 的 `createBodyLayer`。导入器将结果写入 `data/duckmod/horizon_entity_model/duck.json`，游戏按实体类型中的 `model` 和年龄、变体选层。只在当前协议且 Fabric 注册表核验通过的 Duck 会话中识别字段 18 的序列化器 44，按动态注册表 `duckmod:duck_variant` 解析名称。温带与暖带成年共用主层，寒带成年使用冷区层，三种幼鸭共用幼体层。
- 客户端使用预编译 Rust 对限定的模型构造指令做静态求值，不加载 Java 类、启动 JVM 或使用 JIT。客户端仍须导入资源。服务器处理 AI、受击和消耗。声音变体、自定义物品组件、任意 Java 动画与其他模组组合尚未验证。
- 联机测试服务器的 `mods/` 只放对应 Fabric API 和 `mcduckmod.jar`。在下面的命令最后添加 `--duck`。脚本召唤 3 种气候 × 2 种年龄的鸭子并暂时关闭这些探针的 AI。测试依次检查包内 6 张 PNG 原始字节、注册表、物品模型、模型键、图集和 CPU 顶点。再通过准星和触控入口攻击温带成鸭，核对服务端血量，重连后使用刷怪蛋，单独验证新实体和物品消耗。此测试不创建 GPU 窗口。

## 离线骨架检查

对已核验来源的本地 JAR，在仓库根目录执行下列命令。`WORK` 是独立的可写测试目录，`JAR` 指向原始文件。输出含模型数据，请留在本地。

```bash
export CARGO_TARGET_DIR="$WORK/model-target"
cargo run --manifest-path port/hzr-export-models/Cargo.toml \
  --example inspect_skeletons -- "$JAR" > "$WORK/skeletons.json"
```

- `layers` 按类名与工厂名索引已烘焙模型，包含局部姿态、子节点、四边形、法线和 UV。仅识别静态无参的 `LayerDefinition` 入口以及受限的辅助调用和常量分支。每个失败工厂记录在 `diagnostics`，正式导入遇到不支持的工厂会拒绝转换。
- `geo` 按资源路径和序号索引 `.geo.json`。保留原始骨骼、枢轴、旋转和方块定义，生成根节点和子节点下标，检查缺失父级、重名与环。仅供离线检查，未实现 GeckoLib 到游戏渲染坐标的转换或动画播放。
- 扫到一份模型不代表它已绑定实体，也不代表已接入该模组的网络协议。额外样本、结果与未覆盖项见[临时资源表](../../docs/fabric-items-test-resources.md)。通用导入器能够提取资源，额外样本尚未验证联机适配。

按临时资源表摆放本地测试样本及 26.3 `resources/entity-models.json`，将 `NCLR_MODEL_FIXTURES` 设为该目录的绝对路径，再执行下列测试。第二条包含在内存中修改一个骨骼名的来源对照。

```bash
cargo test --manifest-path port/hzr-export-models/Cargo.toml --example inspect_skeletons
cargo test --manifest-path port/hzr-export-models/Cargo.toml -- --include-ignored
```

## Netherite Nuggets 1.7.0

第一阶段采用 [Netherite Nuggets 1.7.0](https://modrinth.com/mod/netherite-nuggets/version/aKdPHwnS)。下载这一版原始 JAR，选择 Java Native Server，在「模组」页点「导入 JAR」。生成的 `horizon-mods/netherite-nuggets-1.7.0.hmod` 会自动启用。若引擎已在运行，退出应用再启动。客户端无需导入 Fabric API、Cloth Config 或任何 Java 运行时。测试时关闭其他新增物品的模组，在多人游戏中输入可达的服务器地址。停用该物品包后重新启动即可恢复原配置。

### 第一阶段兼容范围

* 客户端先校验整包 SHA-256，仅复制物品定义、模型、PNG 和语言文件。物品使用原版铁粒的普通堆叠模板。此模板供显示和背包预测使用。不会引入 JAR 中的类、配方、原版标签修改或掉落逻辑。
* 客户端沿用启用的内容模组注册流程，因此启用期间本地物品表也会有该物品。用独立测试环境，在打开其他存档前停用。不要用已有生产世界做测试。
* 只有当前版本连接收到服务端的 `minecraft:register` 且发现对应通道和本地物品，才回复 `fabric:registry/sync`。核对命名空间、分组、每个原始 ID、完整覆盖和尾部后，回复空的 `fabric:registry/sync/complete`。未匹配的映射不会被确认。每次配置使用独立状态，不改登录品牌或其他版本协议。
* 本阶段不支持多模组 ID 重排、自定义组件、专用 GUI、技能和其他加载器。测试服不需要 Bridge。服务端必须提供模组本身所需的依赖。缺少 Cloth Config 时服务端会提示 `me.shedaniel.autoconfig.ConfigData`。

## 复测环境

使用独立的 Fabric 26.3 服务器工作目录，准备官方启动器 `fabric.jar`、`server.jar` 和 `mods/`，版本与校验值见[临时资源表](../../docs/fabric-items-test-resources.md)。下界合金粒测试将原始模组的服务器副本命名为 `mods/netherite-nuggets.jar`。不要使用生产服目录。另备一套由本人的游戏生成的完整 26.3 资源树，包含 `facts.json`、`registries.json`、`items.json` 和 `assets/`。

在仓库根目录使用 Rust 1.100.0 和 Java 25 或 26。将 WORK 设为本次专用的空目录，SERVER、ASSETS 分别为上述两处目录。

```bash
export HORIZON_DIR="$WORK/engine" CARGO_TARGET_DIR="$WORK/target"
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0
bash scripts/prepare-horizon.sh
(cd "$HORIZON_DIR" && cargo test -p horizon-client-lib --lib -- fabric_items:: polymer::)
(cd "$HORIZON_DIR" && cargo test -p horizon-client-lib --lib java_native_server_menu_switch -- --ignored --test-threads=1)
(cd "$HORIZON_DIR" && cargo test -p horizon-client --lib --no-run)
```

将最后一条输出的 Executable unittests 路径设为 CLIENT。只在已接受 [Minecraft EULA](https://aka.ms/MinecraftEULA) 时运行联机测试。

```bash
# 仅隔离测试需要同时提供两份原始样本，联机仍每次仅启用一份。
NCLR_DUCK_JAR="$DUCK_JAR" NCLR_NUGGET_JAR="$NUGGET_JAR" \
  "$CLIENT" fabric_profile_isolation --ignored --test-threads=1
python3 tools/fabric/loopback.py --server "$SERVER" --assets "$ASSETS" \
  --client "$CLIENT" --work "$WORK/runs" --accept-eula
```

脚本只绑定本机回环地址，临时世界和配置在结束时释放。使用 Rust Game 测试入口，加载实际资源与网络会话。下界合金粒测试第一次入服由控制台给予 2 粒，客户端在背包和快捷栏间移动、丢弃 1 粒，服务端将掉落实体移回玩家脚下触发拾取。随后控制台给予 1 锭，客户端将其放进合成格，等到服务端发回 9 粒结果后取出。服务端通过零数量 clear 查询总数，客户端断线重进后再次检查。模型检查覆盖背包、掉落和第一人称的几何与纹理引用，不创建窗口。
