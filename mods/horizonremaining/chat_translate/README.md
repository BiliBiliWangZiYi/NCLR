# Chat Translate

Local chat translation for **Horizon 26.3**. A **client-only native mod** that works on any
server: `/translate <message>` (or `/ts <message>`) sends a translated chat line,
`/ts #<language> <message>` chooses the target language, and `/ts @<player> <message>` sends a
private message. Incoming chat and private messages are translated into your reading language
through an OpenAI-compatible API.

<p align="center"><img src="icon.png" width="128" alt="Chat Translate icon"></p>

| | |
|---|---|
| Mod id | `chat_translate` |
| Version | `0.1.7` |
| Horizon | 26.3, native API 0.2; pinned to `c666da0ce8ba97d5542e9d321d40f9df10455e29` and Mixins `e59da9094f0c2fdda6c627fe9eff22dec6a906f0` |
| Side | `client`; no server install, no join-time mod check |
| Licence | MIT |
| Source | <https://github.com/Awin-G/horizon-chat-translate> |

> 中文简介：Chat Translate 是一个纯客户端聊天翻译模组。`/translate <消息>`（或简写 `/ts`）会先把消息翻译成
> “发送语言”（默认英语），再作为普通聊天发出去；收到的聊天、服务端 `/say` 公告也会翻译成
> “阅读语言”（默认跟随界面语言）。支持 145 个 Minecraft 语言，默认模型是本地
> `translategemma:4b`，通过 OpenAI 兼容 API（默认 Ollama）调用。服务端不需要装模组；API 地址
> 和密钥只从 `OPENAI_BASE_URL` / `OPENAI_API_KEY` 环境变量读取。总开关“启用翻译”默认开启，
> 关闭后收到的消息保持原文且 `/translate` 不可用；`/translate` 的模组本地回显默认关闭，可在
> 设置中打开。默认“折叠原文”会把原文显示为一行灰色文字，长原文会截断并加省略号。
> “翻译系统消息”开关默认开启，关闭后服务器和系统消息（包括 `/say` 公告）保持原文，普通玩家聊天仍然翻译。
> 翻译到简体中文时，如果消息里出现已知的 Minecraft/服务器术语，会附加 Minecraft 提示词、常用服务器缩写和当前消息命中的术语解释；没有命中术语的普通聊天继续使用原来的通用提示词。
> 0.1.5 起，收到聊天和 `/translate` 都会在内存里保留最近 4 条玩家聊天和近期活跃玩家 ID 作为上下文（10 分钟内有效，退出登录清空），提示词里要求玩家名、ID 缩写和 `/命令` 原样保留。始终附带的上下文只含一行可调的 Minecraft 关键词，不附完整 Minecraft 框架。模型在设置页选择；首次启动会优先选中已安装的最小常见翻译模型（推荐 `hy-mt3-1.8b-mc:q8_0`），`CHAT_TRANSLATE_MODEL` 环境变量不再覆盖选择。
> `/ts`（`/translate` 同样）支持 `@玩家` 私聊目标和 `#语言` 目标语言覆盖，`@`/`#` 都有补全；目标语言既可用简写（`#es`、`#ru`、`#zh_tw`），也可用**当前界面语言里的名称**（中文界面 `#西班牙语`、`#俄语`、`#繁体中文`，英文界面 `#chinese`、`#spanish`）。消息从第一个普通词开始，内部空格原样保留；消息本身以 `@`/`#` 开头时用 `--` 转义。设置里的语言列表同样按当前界面语言本地化（CLDR），例如中文界面显示“英语 (美国)”“西班牙语 (西班牙)”。私聊消息会保留“某玩家悄悄对你说”前缀并单独按对端玩家保存上下文。

## Screenshots

| | |
|---|---|
| ![Chat Translate settings](screenshots/01-settings.jpg) | ![Chat Translate in the mod list](screenshots/02-mods-page.jpg) |
| Settings page (scroll for Translation model): Enable translation, Show original, Fold original, Translate system messages, Show translation echo, Send language and Read language | The mod in Horizon's native mod list |
| ![French chat with folded original](screenshots/03-chat-fr-en.jpg) | ![French chat with unfolded original](screenshots/07-chat-fold-off.jpg) |
| Incoming French chat with Fold original on: the original is one gray line (long text is truncated with `…`), then the translation | The same kind of incoming chat with Fold original off: the original keeps its normal styling and wrapping |
| ![A /translate message being sent](screenshots/04-translate-zh-en.jpg) | ![A /translate message with echo off](screenshots/06-translate-echo-off.jpg) |
| `/translate` with Show translation echo on: the mod adds the local `[translate] 你好，世界！ → Hello, world!` line | `/translate` with the default Show translation echo off: only the server's normal chat echo appears |
| ![A server /say message translated](screenshots/05-server-say.jpg) | |
| A server `/say` announcement translated for the receiving player, with the folded gray original above the translation | |

## What it does

- **Enable translation** is the master switch, on by default. When it is off, incoming chat is
  left in its original language, no translation requests are made, and `/translate` reports
  `[chat_translate] Chat Translate is off.` instead of sending.
- **`/translate <message>`** and its short alias **`/ts`** are client commands. Syntax:
  `/ts [@player] [#language] <message>`; the two options may appear in either order.
  Without `#language` the message goes to your **Send language** (English by default).
  With `@player` the translated text is sent with `/msg <player> <translation>` instead of
  public chat. Everything after the leading options is the message, so spaces are preserved;
  use `--` before a message that itself starts with `@` or `#`. A target language may be a
  short code (`#es`, `#ja`, `#zh_tw`, `#zh-Hans`) or the name shown in the current interface
  language (`#西班牙语`, `#俄语`, `#繁体中文`; in English `#chinese`, `#spanish`,
  `#Simplified Chinese`). Names with spaces may be quoted as `#"Traditional Chinese"`.
- **Completion.** `#` completes target languages from the current interface language (tooltip
  shows the short code); `@` completes players from the client Tab list, falling back to recent
  chat peers. Completion replaces only the token being typed and works for a client command
  even though ordinary chat completion cannot see `/` commands.
- **Private messages.** Incoming `/msg` lines are detected from Minecraft's
  `commands.message.display.incoming` / `msg_command_incoming` format and translated even when
  **Translate system messages** is off. The sender prefix and styling are kept, and Show
  original / Fold original still apply. Outgoing vanilla `/msg` lines are left untranslated and
  recorded for context. Private context is kept per peer, separately from public chat, with the
  same 10-minute TTL and 8-line ring; it is cleared on logout.
- **Incoming chat** is translated into your **Read language** (the interface language by
  default). Player names, click/hover components and the original formatting are preserved.
- **Minecraft glossary for Simplified Chinese.** When the target is Simplified Chinese and
  the message contains a known Minecraft/server term (for example `creeper`, `chunks`, `mace`,
  `BedWars`, `mb` or `gm`), the request adds Minecraft framing, a short core list of server
  abbreviations, and only the domain terms matched in that message. Messages without a known
  term keep the generic prompt. The table lives in `src/glossary.rs`; it is original text, not
  bundled game data. Other target languages keep the generic prompt.
- **Recent chat and player-ID context.** Incoming chat and `/translate` / `/ts` requests
  include up to **4 previous player-chat lines** (`Sender: original text`, oldest first) and
  a list of **recently active player IDs** (from the last 8 player-chat lines, within a
  10-minute TTL). The prompt tells the model to translate only the current message and keep
  player names, shorthand forms, `/commands` and Minecraft identifiers verbatim. Context is
  in memory only, capped at 200 characters per line, drops consecutive exact duplicates and
  is cleared on logout. Join/leave lines, system announcements, overlays and cancelled
  messages are not recorded. The local player's own chat is kept as context but is not
  translated back.
- **Tunable context keywords.** The always-on context block uses a short activation line
  (`Game context: ...`), not the full Minecraft framing prompt. The keywords are one
  constant, `CONTEXT_KEYWORDS` in `src/http.rs`; the 0.1.5 value
  (`Minecraft 方块 服务器 玩家 生存 物品 生物 聊天`) is a placeholder meant to be tuned later.
  When the Simplified Chinese glossary is activated, the full framing plus matched terms are
  still used together with the context block. Without context the 0.1.4 prompts are unchanged.
- **Server announcements are translated while Translate system messages is on.** A `/say` line (chat type
  `minecraft:say_command`) is translated for the receiving player **and** for the player who
  sent it. Ordinary chat sent by the local player is not translated back, so the translated
  output does not loop.
- **Translate system messages** is on by default. Turn it off to leave server and other
  non-player messages in their original language, including `/say` announcements and
  advancement/status lines. Ordinary player chat is still translated; join/leave lines stay
  untranslated regardless.
- **Join/leave lines are left alone.** Horizon localizes `multiplayer.player.*` itself in the
  player's own language; translating them only adds a paraphrase.
- **Show original** applies to incoming messages and is on by default: the original line is
  shown first and the translation follows. Turn it off to replace the message body with the
  translation in place. If the translation fails, the original is still shown.
- **Fold original** is on by default while Show original is on. The original is shown as one
  gray line above the translation; the translation keeps the sender/decoration when available.
  Line breaks become spaces and a long original is truncated to about 56 Latin characters
  (wide CJK characters count double) with `…`. Turn it off for the original's normal styling
  and full wrapping. This applies to incoming chat and server announcements.
- **Show translation echo** is off by default. `/translate` sends the translated message and
  the server's normal chat echo appears; turn this on to also show the mod's local
  `[translate] original → translated` line. This is separate from Show original, which applies
  to incoming messages.
- **No client wait.** Translation requests run on a worker thread; the client tick only
  collects finished results and never blocks on the API.
- **Language files** for the mod's own labels, tooltips and language chooser are included for
  all 145 Minecraft languages. The mod's UI labels are original AI-assisted text; localized
  language names come from CLDR through Babel. No Minecraft language file is copied into the
  package.

## Settings

The settings are registered in the normal native settings page:
**Options > Mods > Chat Translate > Config**.

| Setting | Default | Meaning |
|---|---|---|
| Enable translation | `ON` | Master switch for the mod. When off, incoming messages stay in their original language, no translation requests are made, and `/translate` is disabled. |
| Show original | `ON` | Show the original message alongside the translation. `OFF` replaces the body in place. |
| Fold original | `ON` | With Show original on, show the original as one gray line above the translation. Long originals are truncated to about 56 Latin characters (wide characters count double) with `…`. |
| Translate system messages | `ON` | Translate server and other non-player messages, including `/say` announcements. Turn off to leave them in their original language; ordinary player chat still translates. |
| Show translation echo | `OFF` | Show the mod's local `[translate] original → translated` line when `/translate` sends a message. The server's normal chat echo still appears when this is off. |
| Send language | `English` | Default language that `/translate` / `/ts` sends messages in when no `#language` is given. All 145 Minecraft languages are listed with names localized into the current interface language plus their region. |
| Read language | `Same as interface language` | Language incoming messages are translated into. The first option follows the game's current language; the other names are localized the same way as Send language. |
| Translation model | Smallest available translation model | The OpenAI-compatible model used for translation. Built-in choices: **Hy-MT3 Minecraft 1.8B (Recommended)** (`hy-mt3-1.8b-mc:q8_0`), `translategemma:4b`, `translategemma:12b`, `aya-expanse:8b`, `qwen3.5:9b`, plus model IDs discovered at startup from `OPENAI_BASE_URL` and common local OpenAI-compatible gateways (Ollama, Magpie, CC Switch, LM Studio, vLLM). A saved choice always wins; on first run the mod prefers the Minecraft fine-tune, then the smallest common translation model installed, else the first available model. |

There is no config file and no API URL/key setting. The endpoint and key are read from the
environment.

| Variable | Default | Meaning |
|---|---|---|
| `OPENAI_BASE_URL` (or `OPENAI_API_BASE`) | `http://127.0.0.1:11434/v1` | Base URL of an OpenAI-compatible API. The mod POSTs to `<base>/chat/completions`. |
| `OPENAI_API_KEY` | empty | Optional bearer token. It is sent only when non-empty and is never logged. |
| `CHAT_TRANSLATE_SCAN_URLS` | empty | Optional comma-separated extra `/v1` base URLs to scan for model IDs at startup, in addition to `OPENAI_BASE_URL` and the default local gateway ports (`11434`, `11435`, `3425` Magpie, `15721` CC Switch, `1234`, `8000`, `8080`). |

`CHAT_TRANSLATE_MODEL` is no longer used: choose the model in the settings page instead, so the visible choice is always the model that receives requests.

Launchers usually let you set environment variables for the game process; you can also set
them system-wide before starting the launcher. The default URL is Ollama's OpenAI-compatible
endpoint. LM Studio, vLLM and similar local servers work the same way with their own `/v1`
URL.

Only `http://` endpoints are supported by this build. For a TLS endpoint, point the variable
at a local HTTP reverse proxy or use a local server. This keeps the native mod free of a second
bundled TLS provider.

## Models

On first run the mod scans `/v1/models` and picks the **smallest common translation model
available**: the Minecraft-tuned `hy-mt3-1.8b-mc:q8_0` (1.8B) wins when installed, otherwise
the smallest installed translation model (`translategemma:4b` 4B, `aya-expanse:8b` 8B,
`qwen3.5:9b` 9B, `translategemma:12b` 12B), or the first available model if none match. If no
server is reachable at startup it falls back to `translategemma:4b`. Once you choose a model in
settings, that choice is saved and takes precedence.

| Model ID | Notes |
|---|---|
| `hy-mt3-1.8b-mc:q8_0` | Recommended. Tencent Hy-MT3-1.8B fine-tuned for Minecraft chat context, ~1.9 GB Q8_0, fits an 8 GB GPU. Shown as "推荐 · Minecraft 聊天翻译 1.8B（混元）". |
| `translategemma:4b` | Fallback default. Translation-specific, small, fast. |
| `translategemma:12b` | Translation-specific, higher quality, about 8.1 GB; heavier on an 8 GB GPU. |
| `aya-expanse:8b` | Cohere multilingual model, about 5.1 GB. |
| `qwen3.5:9b` | General multilingual model, about 6.6 GB. |

Pull a model with `ollama pull <id>` (or load it in your OpenAI-compatible server) before
translating with it. More models can be added to the built-in list in `src/lang.rs` later.

### Recommended model: Hy-MT3 Minecraft 1.8B

We recommend **Hy-MT3 Minecraft 1.8B** (`hy-mt3-1.8b-mc:q8_0`), a community fine-tune of
Tencent **Hy-MT3-1.8B** (Apache 2.0, official weights by Tencent on Hugging Face and
ModelScope) for this mod's chat context and player-ID preservation. It is **not bundled** with
the mod. The merged Q8_0 GGUF and `Modelfile` are published on ModelScope:
<https://www.modelscope.cn/models/xuebao7735/hy-mt3-1.8b-chat-translate-context-lora>.

Download `hy-mt3-1.8b-mc-q8_0.gguf` and `Modelfile` into one folder, then:

```sh
ollama create hy-mt3-1.8b-mc:q8_0 -f Modelfile
ollama run hy-mt3-1.8b-mc:q8_0
```

Restart the game so startup `/v1/models` discovery sees it; the settings page will show
`推荐 · Minecraft 聊天翻译 1.8B（混元）` and select it automatically on first run. If the
model is not installed, a missing-model error includes the import hint.

## Languages

All 145 Minecraft language files are available in the language settings. Each maps to a
TranslateGemma language code in `src/lang.rs` and `tools/languages.json`:

- Supported languages translate directly, for example `zh_cn → zh-Hans`, `zh_tw → zh-Hant`,
  `pt_br → pt`.
- Joke languages fall back to their parent language: LOLCAT, Pirate Speak, Shakespearean
  English, Upside-down English and Anglish use English; Klingon, Toki Pona, Lojban and Quenya
  use English; Interslavic uses Polish; and so on.
- Small languages the model does not cover directly fall back to a nearby/parent language, for
  example Asturian → Spanish, Bavarian → German, Lombard → Italian, Friulian → Italian and
  Silesian → Polish.

Language names in the settings and in `/ts` are generated from CLDR through Babel and are
localized into the current interface language, with the region appended in settings (for
example `zh_cn` shows `英语 (美国)` and `西班牙语 (西班牙)`; English shows
`Simplified Chinese (China)` and `Spanish (Spain)`). `/ts` target names use the shorter form
without a region (`#西班牙语`, `#Simplified Chinese`) and still accept all short codes. Joke
or constructed Minecraft variants that CLDR cannot name accurately keep their native names
(for example `Pirate Speak`, `LOLCAT` and `Сахалыы`) and fall back to the parent translation
code. The rest of the mod's own labels, tooltips and the "Same as interface language" option
are translated into all 145 languages; those UI translations were machine-generated with a
local model and are not reviewed by native speakers. Mistakes are expected.

## Server messages and multiplayer

- **Client-only.** The manifest declares `side = "client"`; the mod is not compared in
  Horizon's join-time mod list, so a client with it joins a server without it, and a server
  does not need it. Nothing is relayed through the server.
- **`/translate` output is ordinary chat.** The server receives the translated text from the
  local player, so server chat rules, logs and other players see the same message a normal
  chat line would produce.
- **`/say` and similar server announcements** are translated from the final text the client
  receives. The translation is local to that client.
- **Messages already in the target language** are left alone when the API returns the same
  text; an unsuccessful or empty translation falls back to the original. A model may still
  return a paraphrase for a message already in the target language, in which case both the
  original and the paraphrase are shown while Show original is on.
- **Privacy:** message text is sent to the API configured by the player. The default is
  Ollama on `127.0.0.1`, so the default setup keeps text on the same machine. If you point it
  at a remote service, that service receives the message text. No API key or configured remote
  endpoint is bundled; the default localhost URL is built into the code, and the key is never
  logged. With context enabled, the recent chat lines and player IDs in the context block are
  also sent to that API. Context is memory-only, kept for at most 10 minutes of recent player
  chat and cleared on logout.

## Cross-version compatibility

The mod uses only the public mod API: no mixins, modules or game internals. The same `.hmod`
package therefore fits later builds as long as the API items it uses are unchanged. The
launcher still compiles the source for the build it is playing, so the binary is exact to that
build.

Checked with `cargo horizon-mod fits`:

| Build | Result |
|---|---|
| `c666da0` (26.3, the pinned build) | made for |
| `ee172b7` (nightly 2026-12-24, 26.4.1) | fits |
| `0342a42` (nightly 2026-12-25, 26.4.1) | fits |

```sh
cargo horizon-mod fits target/horizon-mod/chat_translate.hmod --build ee172b7
cargo horizon-mod fits target/horizon-mod/chat_translate.hmod --build 0342a42
```

The 0.1.7 package reports `fits` against the current Nightly (`050b304`) while staying built on
the pinned 26.3 SDK; the launcher recompiles it against the build being played.
That is why the single `c666da0` package is kept: it is the oldest build and the launcher
recompiles it against the build actually being played.

If a later Nightly changes an API item this mod uses, `fits` names it; normally only the pinned
SDK and a rebuild are needed, not a code rewrite.

## Install

### From GitHub (no registry)

Use **Add from GitHub** with the repository URL
<https://github.com/Awin-G/horizon-chat-translate> or the release URL
<https://github.com/Awin-G/horizon-chat-translate/releases/tag/v0.1.7>. The launcher resolves the
latest release and installs its `.hmod` asset, which carries `uses.json`; the build is not
reviewed by the Horizon registry.

Use a repository or release URL, not a `.../commit/...` or `.../tree/...` link. With no release
asset, the launcher downloads the source archive and packs it itself; that source packer does
not carry the project's `uses.json`, so the launcher reports that the package was made by an
older tool. This is a launcher source-pack path, not a missing file in this repository.

### From the Horizon mod registry (after it is published)

1. Open the launcher's **Mods** page and choose the **Horizon** catalogue.
2. Find **Chat Translate** and install it. The launcher verifies the package SHA-256 and builds
   the native source against the exact game build your instance plays.
3. Start an OpenAI-compatible endpoint. For the default setup:

   ```sh
   ollama serve
   ollama pull translategemma:4b
   ```

4. Set `OPENAI_BASE_URL` and `OPENAI_API_KEY` if you do not use the default local Ollama
   endpoint. Start the game and open **Options > Mods > Chat Translate > Config**.

The mod is client-only: a server does not need it, and installing it does not change what a
server accepts.

### From this repository

```sh
cargo horizon-mod build
cargo horizon-mod check target/horizon-mod/chat_translate.hmod
# The launcher reads the cross-version uses table from the project root:
unzip -p target/horizon-mod/chat_translate.hmod uses.json > uses.json
```

Install the built `.hmod` through the Horizon launcher, or let the launcher build the folder
with `horizon-launcher native-build`. The launcher's `native-build` reads `uses.json` from the
project folder; without it the launcher assumes the package was made by an older tool and
leaves it out of a newer build.

## Verification

- `cargo test` (36 passed, 3 ignored) covers the HTTP URL parser, the chunked response decoder,
  the message replacement/fold helpers, the system-message classification, glossary matching,
  chat sender extraction, the 4-message context snapshot/active IDs, prompt construction and
  prompt-echo detection, `/ts` language/player parsing, `#`/`@` completion, private-message
  peer/body extraction, per-peer context isolation and key-scoped discovery. The three ignored
  tests need a local OpenAI-compatible endpoint.
- `python3 tools/verify_langs.py` checks that all 145 language files exist and carry the
  setting keys, 145 localized settings language names and 83 localized `/ts` target names.
  `tools/gen_lang_names.py` regenerates those names from CLDR through Babel; `tools/gen_langs.py`
  now runs it after writing the other keys.
- `python3 tools/verify_langs.py` checks that all 145 language files exist and carry the
  setting keys.
- `cargo horizon-mod build` and `check` build and validate the package.
- `cargo horizon-mod fits` checks `ee172b7` and `0342a42` against the package's `uses.json`.
- Live translation smoke tests against `translategemma:4b` verify the generic and glossary
  request paths. A third ignored test runs `hy-mt3-1.8b:q8_0` with context
  (`2Lost4Minecraft: 2 keys`, etc.) and checks that `2Lost` is preserved and the output is
  not `我输了`.

### In-game verification (0.1.3 UI/system-toggle checks, 26.4.1)

The in-game checks below cover the UI and system-toggle behavior; 0.1.4 and 0.1.5 change the
translation prompt/context, covered by the unit tests and live API smoke tests above. The
official-server end-to-end context run is still pending (the isolated test client could not
complete Mojang login without a working proxy).

Tested with two offscreen clients and a local offline dedicated server on the `0342a42`
Nightly (`26.4.1`), using the official launcher's native build of this mod:

- **Settings page:** Options > Mods > Chat Translate > Config shows Enable translation, Show
  original, Fold original, Translate system messages, Show translation echo, Send language,
  Read language and Translation model.
- **Master switch:** with Enable translation off, incoming chat stayed untranslated and
  `/translate` reported `[chat_translate] Chat Translate is off.`; turning it back on restored
  translation.
- **Incoming chat:** a French line from `Awin_x` appeared for `Bob` as the original followed by
  the English translation `Hello Alice, how are you?`.
- **Fold original:** with Fold original on, an incoming longer French line was drawn as one
  gray original line truncated with `…`, followed by the normal-color translation; with Fold
  original off, the original kept its normal styling and wrapping.
- **`/translate`:** `Bob` sent `/translate 你好，世界！`; the server received `Hello, world!` and
  `Awin_x` saw it. With Show translation echo on, Bob's local echo read
  `[translate] 你好，世界！ → Hello, world!`; with the default off, only the server's normal
  `<Bob> Hello, world!` echo appeared.
- **`/ts`:** `/ts 你好，世界！` produced the same translation and send behavior as
  `/translate 你好，世界！`.
- **Send language:** with Send language set to 简体中文, `/translate Hello everyone` sent
  `大家好`.
- **Read language:** with Read language set to 简体中文, `Good evening, friends` appeared as
  `Good evening, friends` plus `晚上好，朋友们`.
- **Show original:** turning it off showed only the translation in drawn chat.
- **Server message:** `/say Serveur: Bonjour à tous les joueurs` appeared for the sender and
  the other player with the English translation `Host: Hello everyone!`.
- **System message toggle:** with Translate system messages off, the same `/say` announcement
  stayed in its original language for both players, while ordinary player chat still
  translated; turning it back on restored the `/say` translation. The unit test covers the
  ordinary-player vs `/say`/no-player classification.
- **Own chat:** the player's own ordinary chat is not translated back; their own `/say`
  announcement is translated for them too.
- **Join/leave:** `Bob joined the game` is not translated or duplicated while the client
  already localizes it.

The `horizon-ctl messages` command's `chat` array can show canceled original lines from the
connection history; the `styled` array is the chat actually drawn.

## Known limitations (v1)

- The translation backend is an **OpenAI-compatible chat-completions API** only. Traditional
  machine-translation APIs such as MyMemory are deliberately out of scope for v1; they use a
  different request/response shape, need their own language-code map and (for MyMemory) HTTPS,
  so they would be a separate provider rather than another model ID. The HTTP call lives in
  `src/http.rs`, so a second provider can be added later without touching the chat and settings
  code.
- Only `http://` endpoints are supported. Use a local endpoint or a local HTTP reverse proxy for
  a TLS service.
- The model is a user choice; the mod does not download, start or manage Ollama. A missing
  model or an unreachable endpoint falls back to the original message.
- Translation quality is the model's; short chat lines, names and slang can be mistranslated.
  The mod's own UI labels were machine-translated with a local model and have not been reviewed
  by native speakers; language names come from CLDR through Babel, with Minecraft's joke
  variants kept in their native form when CLDR has no accurate name.
- There is no per-server translation switch, no custom prompt and no user-editable glossary in
  v1. The built-in glossary is a static Rust table in `src/glossary.rs`, currently used only
  for Simplified Chinese; edit it and rebuild to add terms. Other target languages use the
  generic prompt.
- Context is fixed at the last 4 player-chat lines (active IDs from up to 8 recent lines,
  10-minute TTL, 200 characters per line) and is not user-configurable. The activation
  keyword line is a single tunable constant (`CONTEXT_KEYWORDS`), currently a placeholder.
  Context is in memory only and does not survive a restart; it is not sent in `/translate`
  echo text, only inside the request prompt.
- The five built-in translation model choices are always present; discovery queries
  `/v1/models` on the configured endpoint and common local gateway ports at startup, appends
  discovered model IDs in stable sorted order, and picks the smallest common translation model
  as the first-run default. `CHAT_TRANSLATE_MODEL` is ignored; the settings choice is always
  authoritative.
- The client sends the message text to the configured API. With the default localhost Ollama,
  nothing leaves the machine; a remote endpoint receives the text. Private messages are
  translated through the same configured API and their recent lines are kept in a separate
  per-peer context; they are not mixed into public-chat context.
- The optional `OPENAI_API_KEY` is sent only to the configured `OPENAI_BASE_URL` /
  `OPENAI_API_BASE` endpoint. Startup model-discovery probes on other local ports receive no
  authorization header.
- The join/leave filter covers Horizon's `multiplayer.player.*` localization. Other
  client-localized system lines (for example some modded status lines that are already in the
  target language) are translated while Translate system messages is on.
- Fold original is a one-line view: it replaces line breaks with spaces and truncates the gray
  original at about 56 Latin characters (wide characters count double) with `…`; the translation
  itself is not truncated.

## Credits and licence

Code, original UI translations and glossary hints: **MIT**, by Awin-G. See `LICENSE` and
`NOTICE`.

`TranslateGemma` is a Google model built on Gemma 3; it is not included or bundled. Ollama,
LM Studio, vLLM and other servers are separate projects. This mod is unofficial and not
affiliated with them, Google, Mojang or the Horizon project. Screenshots were captured in a
local test world; in-game imagery belongs to its respective authors.
