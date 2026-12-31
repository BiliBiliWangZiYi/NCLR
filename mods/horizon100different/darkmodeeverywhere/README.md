# Dark Mode Everywhere — Horizon port

Upstream: **Dark Mode Everywhere** by **Buuz135**, version 1.21.1-1.4.0,
<https://github.com/TeamAOF/DarkModeEverywhere>. Licence **MIT** (read from the jar's
`META-INF/neoforge.mods.toml` and its `LICENSE_Dark Mode Everywhere` file; Modrinth id
`bJF8eNMy`). This is a clean-room native rewrite for Horizon pin
`ee172b7b26ebc080a62d0914363e5e3c4de68c84` + horizon-mixins
`4b21053b491513f3991272cca1898e39889de06c` (game 26.4.1, launcher 0.2.123, mod API 0.2).

The port darkens the open screen's container panel on the client through the stamped
`screen_render_post` hook and `DrawContext::fill`, using upstream's default dark shader
divisor (`DivideFactor = 5.5` -> straight-alpha overlay `0xD1000000`). The jar's client
config is exposed as the registered settings `enabled` (`config.darkmodeeverywhere.enabled`)
and `mode` (the five `gui.darkmodeeverywhere.*` modes: dark, light, perfect_dark,
less_perfect_dark, toasted_light) on Options > Mods, and as the client command
`/darkmodeeverywhere status | mode <id> | enabled <true|false> | on | off` which replies in
chat. The pure divisor-to-alpha, settings and command rules live in `src/runtime.rs` with
unit tests; `src/lib.rs` is the single `impl Hooks`.

No jar-derived assets are carried: the jar's shaders, lang files, mixins and metadata are
not copied (0 jar-derived asset bytes).

See `notes.md` for the jar inventory, surface gate, coverage table, verification
evidence and deviations.
