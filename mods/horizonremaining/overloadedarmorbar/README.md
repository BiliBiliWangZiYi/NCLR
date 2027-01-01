# Overloaded Armor Bar — Horizon port

A clean-room Rust rewrite of Overloaded Armor Bar 2 (CC0-1.0; original authors
Jared / Tfarcenim, repo `Tfarcenim/OverloadedArmorBar`) for Minecraft Java 26.4.1
at the campaign pin `ee172b7b26ebc080a62d0914363e5e3c4de68c84`.

The vanilla armor bar stops at diamond's 20 points. This mod draws every
further 20 points as a new *scale* in its own colour, from the jar's default
palette `#FFFFFF`, `#FF5500`, `#FFC747`, `#27FFE3`, `#00FF00` and `#7F00FF`.
Ten 2-point icons show the current scale; a half icon shows the previous
scale on its right side. The jar's exact-wrap rule (20, 40, … points) reuses
the preceding scale's colour instead of drawing an empty row.

The mod ports the icon rule and the HUD replacement through the SDK's
`health_hud` hook, and reads the jar's client config — `showEmptyArmorIcons`,
`alwaysShowArmorBar` and the six `colorValues` — from
`config/overloadedarmorbar-client.toml` through the SDK's **client-side**
`ConfigFiles`/`ConfigEntry` service. With both flags on, the NONE slots draw
`armor_empty` sprites and the parsed `/oab hud` readout reports `empty=5`.
The hearts, food and air rows are reproduced because the hook replaces the
whole pass. The mod ships no blocks, items, recipes or data packs, so there
is no carried content.

Build: `cargo horizon-mod check`, `cargo test`, `cargo clippy --all-targets --
-D warnings`, `cargo fmt --check`, then `cargo horizon-mod build`. In-game
proof: `tools/e2e.sh` with an unmodded control game and a `SELFTEST=1`
inversion; both end in a captured `EXIT:` line.

The tree is at the campaign pin `ee172b7` (0.1.4, game 26.4.1); the delivered
package is built and verified by the hosted Tier G pipeline on
`test/github-actions-overloadedarmorbar` in `AdLf0208/overloadedarmorbar`.
The in-game harness proves the parsed plan, the live HUD readback, the
changed tier colour in the drawn frame (green icons, `orange == 0`), the
client config write, and the external `overloadedarmorbar-client.toml`
reload behind the port's back, with an unmodded control game and a
`SELFTEST=1` inversion that ends `EXIT:1`.
