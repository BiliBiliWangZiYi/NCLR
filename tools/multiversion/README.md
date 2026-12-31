# 跨版本协议表与回环验收

运行时只需准备后的 Rust 源和映射数据。服务端、Node、Java 和下列测试命令仅用于开发机。参见[实现记录](../../docs/java-multiversion-implementation.md)。

## 生成映射

[versions.json](versions.json) 保存每个协议的代表正式版，另把 1.20 作为协议 763 的第二份实测样本。[servers.json](servers.json) 固定 Mojang 官方地址与 SHA-256，脚本还检查对象名中的 SHA-1。每次复测请在仓库根目录执行，使用空的专用目录。

```bash
work="$(mktemp -d)"
export HORIZON_DIR="$work/engine" CARGO_TARGET_DIR="$work/target"
export NODE_PATH="$work/spec/node_modules"
npm install --prefix "$work/spec" --ignore-scripts --no-audit --no-fund --save-exact minecraft-data@3.120.0
node tools/multiversion/generate.cjs --check
```

去掉 `--check` 才会写入 [tables.rs](../../port/hzr-legacy/protocol/tables.rs) 和 [ids.bin](../../port/hzr-legacy/protocol/ids.bin)。未扁平化版本使用旧数字 ID 和附加值。1.13.1 的部分注册表复用 1.13.2 的只读数据，旧音效编号修正在 [sound-deltas.json](sound-deltas.json)。1.13 至 1.20.2 可以额外比对原版报告。映射数据来源为 [PrismarineJS minecraft-data](https://github.com/PrismarineJS/minecraft-data) 及本地原版报告，见 [MIT 声明](MIT-minecraft-data.txt)。

## 准备

```bash
bash scripts/prepare-horizon.sh
(
  cd "$HORIZON_DIR"
  cargo test -p horizon-protocol --lib -- adapter:: servers::
  cargo build -p horizon-protocol --example nclr_acceptance
  cargo test -p horizon-client-lib --lib --no-run
  cargo test -p horizon-client --lib --no-run
)
```

最后两步控制台会分别输出 `Executable unittests` 的可执行文件路径。将它们依次设为 `CLIENT`、`ENGINE`。若只测试协议层，不需要这两步。将 `ASSETS` 指向自备的 26.3 资源目录。协议层需要 `registries.json`，真实游戏测试还需要 `facts.json`、语言和其他全量已准备资源。

## 早到区块与下车恢复

1.7.2 至 1.13.2（协议 4–404）不在传送前发送明确的视野中心。客户端现在暂存早到的完整区块列，并在绝对或相对传送解析出真实位置、视野中心改变或行走跨区时，优先恢复落点附近的列。单列或批量地形都适用。暂存只接受有完整地形的列，局部方块与光照更新必须随对应完整列按到达顺序回放；单独更新不会生成地面。重发完整列会覆盖旧列及其更新。

暂存按连接和客户端世界隔离，最多 1024 列、4096 条增量，数据记账上限为 32 MiB（不含索引和分配器开销），最早插入的列满 30 秒后失效。溢出时整列连同更新一起丢弃，避免把半份历史写入世界。明确卸载、切换或重生客户端世界会清除对应暂存；清理驻留区块不会删除范围外仍等待传送的列。现代协议继续使用服务器明确发送的视野中心，不启用此恢复。

1.17 至 1.19.3（协议 755–761）的位置包包含下车标志。桥接层在标志为真且本地玩家确实骑乘时，先发送移除本玩家的乘客表，再发送位置，保留同一载具上其他乘客的 IDs 与顺序。只跟踪本地玩家所在的载具；其他载具或无本玩家的列表不会清错座位，载具或乘客销毁、换乘与重生也会更新跟踪状态。

只验证这些改动可运行：

```bash
(
  cd "$HORIZON_DIR"
  cargo test -p horizon-protocol --lib -- terrain::tests:: recovery_tests::
)
```

## 矛的连续刺击

连接 1.21.11 至 26.2（协议 774–776）时，原版客户端在每次刺击后紧接着发送主手挥动包。适配器将 26.3 的 `STAB` 动作从 8 转为 7，随后发送一次 `Swing(MAIN_HAND)`。26.3 保留单个 `STAB`，更早的无矛版本丢弃该动作。客户端沿用原来的攻击冷却，突进附魔的触发和速度由服务端决定。

在准备好的引擎目录运行以下回归。测试通过内存连接检查连续三次刺击、模拟速度回包和换手顺序。实服验收还需确认每次冷却完成后服务端是否触发附魔并返回位移。

```bash
cargo test -p horizon-protocol --lib -- repeated_spear_stabs spear_stab_is_forwarded
```

## 运行

仅在已接受 [Minecraft EULA](https://aka.ms/MinecraftEULA) 时使用 `--accept-eula`。指定 `JAVA8`、`JAVA21`、`JAVA26` 为各自的 java 可执行文件绝对路径。脚本只在单独的工作目录写入测试服配置，绑定 127.0.0.1，使用本机临时离线角色。默认端口为 34810，切换模式还使用下一端口。多次运行使用不同世界。禁止将这些离线测试服对外开放。

```bash
runner=(python3 tools/multiversion/vanilla.py)
args=(--work-dir "$work" --accept-eula)
"${runner[@]}" verify all "${args[@]}"
args+=(--offline)
"${runner[@]}" reports all "${args[@]}"
node tools/multiversion/generate.cjs --check --reports "$work/registry-reports"
args+=(--assets "$ASSETS")
for test in game combat menus records; do
  "${runner[@]}" "$test" 1.7.2 1.8.9 1.9 1.20.1 26.3 "${args[@]}" --probe "$CARGO_TARGET_DIR/debug/examples/nclr_acceptance"
done
"${runner[@]}" client 1.8.9 1.9 "${args[@]}" --client "$CLIENT"
"${runner[@]}" switch "${args[@]}" --client "$CLIENT"
"${runner[@]}" engine 1.8.9 1.9 "${args[@]}" --engine "$ENGINE"
```

| 模式 | 判据 |
| --- | --- |
| `verify`、`reports` | 校验 JAR，或用 1.13 至 1.20.2 生成原版报告 |
| `client` | 真实网络会话每服自动与手选各加入一次，读取位置、有效区块，主动断开 |
| `switch` | 故意错版被拒，随后同进程 777 → 763 → 777，再测关闭总开关 |
| `engine` | 宿主机客户端逻辑实际退出加载页、出生区块点亮、有地面和实体，检查点按、长按、格挡和攻击顺序 |
| `game` | 心跳、移动、聊天命令、实体、挖放拾取、箱子移物重开、死亡重生与维度往返 |
| `combat` | 三个测试角色，核对木剑连续攻击、剑格挡、松开和盾牌后的伤害 |
| `menus`、`records` | 签署书本、打开真实交易列表，或使用空地图、读取颜色及统计响应 |

将版本参数替换成 `all` 可覆盖该模式全部样本。`switch` 无版本参数。只把已通过的结果计入报告。日志在 `$work/run-*/summary.log` 及各版本子目录，启停记录在 `$work/activity.log`。停服且无构建进程后，可以清理整份专用目录。不要提交 JAR、资源、回放、世界或角色数据。
