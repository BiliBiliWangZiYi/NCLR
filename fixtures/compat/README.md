# Old-mod compatibility fixtures

These `.hmod` packages were built by previous NCLR engine versions and are kept as
load regression fixtures for newer engines. Run them with the current engine's
`nclr-wasm-verify` and `ios/wasm-std`:

```bash
nclr-wasm-verify ios/wasm-std fixtures/compat/<name>.hmod
```

| Fixture | Built by | sha256 | Expected on 2da1c007 |
| --- | --- | --- | --- |
| `87f37a-wasm-smoke.hmod` | 87f37a port (`wasm_smoke`, 3,513,702 bytes) | `28db4d135b44c83a547bde32e30850ffc5cbf14daed44bc0ef52e1f6b73a6bbc` | **Passes `nclr-wasm-verify`** (linking, API and initialization passed for 1 package) on the 2da1c007 engine as an old-layout guest. This proves load/initialization compatibility only; the smoke's listener hooks are not fired here. The 16 changed export hooks have separate runtime tests (see below). |
| `nclr_legacy_listener-0.1.0-87f37a.hmod` | Real 87f37a SDK (`horizon-mod-api` from the 87f37a tree), `cargo-horizon-mod` from the same old tree; source `engine87/local-mods/legacy-listener` (`nclr_legacy_listener` 0.1.0, 3,539,967 bytes) | `925115dc828939d771270764639f9f5f99f54db39e772e8c30a9a649d84d419f` | **Passes `nclr-wasm-verify`** on the 2da1c007 engine (linking, API and initialization passed for 1 package). This verifier run is load-only; the package's two changed-export listeners (`toast_add`, `play_sound`) are actually fired by `horizon-mod-wasm` lib tests `runtime_tests::legacy_exports::real_87f37a_listener_*`. |

The current 2da1c007-built smoke is `fixtures/wasm-smoke/wasm_smoke.hmod` and passes.

## Running the fixtures

The regression runner reads `expectations.json` and invokes the current engine's
`nclr-wasm-verify` (built with `--features release-verifier`):

```bash
python3 scripts/check-mod-compat.py \
  --verifier /path/to/nclr-wasm-verify --std ios/wasm-std --verbose
```

`nclr-wasm-verify` returns success when a fixture passes linking, API and
initialization; that is a load test only.

## Legacy hook payload projections (runtime-tested: synthetic guests + real old SDK listener)

Coverage is 16/16 changed export hooks: 15 explicit old-payload projections plus
the allowlist-safe `CommandArgumentType::kind` enum append. The three sound hooks
use `SoundPlayV1` (`play_sound` also lifts the old `Option<SoundPlay>` reply); the
two screen hooks lift old `Option<ScreenV1>` replies; `Hooks::run_mod_command`
uses `CommandInvocationV1`; `Hooks::validate_tickets` uses the old u32 slot for
`TicketController`; `EntityRenderStateV1` backs the four render-state hooks;
`Hooks::register_render_pipelines` projects request and reply through
`RenderPipelineV1`; `Hooks::toast_add` maps new `ToastKind::Mod` to old `Other`;
`Hooks::item_attribute_modifier` uses the
`ItemAttributeModifiersV1`/`ItemAttributeModifierV1`/`NamedSlotGroupV1` chain
(old String named-group shape; old replies lift with `slots: None`);
`BlockEntityPart::can_place_item` encodes the old four fields (pos, entity, slot,
stack, no state) and lifts the old `[i32; 3]` pos + slot reply into `BlockPos`
while keeping the current state.

The runtime regression lives in the engine crate, not in this `.hmod` runner:
`crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs` (in
`patches/nclr-engine-2da1c007.patch`). It is part of the normal lib tests:

```bash
cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports
```

16 of the 19 tests instantiate a hand-written WAT guest through the production
`WasmMod` runtime with a layout fingerprint different from the current
`LAYOUT` (so the generated wrapper takes its `layout_mismatch` branch) and with
the real 87f37a export signature hash in its CALLS table (so the load-time
`COMPATIBLE_CHANGED_EXPORTS` path is used). The guest records the bytes the host
writes, the test compares them with the old `*V1` wire encoding, and then checks
that the old-shaped reply is decoded, lifted and written back into the event.

The other three tests load the **real 87f37a-built** `nclr_legacy_listener`
package above through the production package loader with `ios/wasm-std`
(`Package::read` -> `horizon_mod_wasm::load` -> `loaded.initialize`), check its old
subscriptions and then actually fire its two changed-export listeners (direct
`WasmMod` wrappers and `mod_api::dispatch_toast_add` / `dispatch_play_sound` over
`loaded.mods`):

- `toast_add`: `ToastKind::Mod` reaches the old guest as `Other`; the old reply
  writes back `title = "NCLR87-TOAST[kind=Other;title=<plain>;description=<plain>]"`
  and `description = Some("NCLR87-TOAST-ACK")` and returns `Flow::Cancel` (direct
  call keeps `cancelled == false`; `dispatch_toast_add` sets `cancel == true`).
- `play_sound`: the old guest decodes the 9-field `SoundPlay` and echoes the
  deterministic changes (identifier `nclr87:echo/...`, volume/pitch swapped,
  position `+[1,2,3]`, looping/relative flipped, delay `+11`); the lifted reply has
  `effects == SoundEffects::NONE` (default) and unchanged `instance`/`starting`.
  `nclr87:probe/cancel` lifts to `sound == None`.

**What this does not prove:** only `toast_add` and `play_sound` are exercised with a
real old-SDK listener; the other 14 changed exports have synthetic-WAT-guest
assertions only. The 69ab572 legacy numeric-id profile path is not covered, and the
import-side `held-EntityRenderLayer::submit` / `held-EntityRenderer::submit`
callbacks still only have an allowlist entry (no old render-state payload adapter
for `EntityRenderState::item`). The `.hmod` runner above remains load/initialization
only. Details and the per-hook table are in `docs/nclr-runtime-regression-plan.md`
at the repository root.

## The 16 changed export hooks

All are accepted with their old signature hashes via `COMPATIBLE_CHANGED_EXPORTS`
and all now have a projection or an allowlist-safe enum append:

`BlockEntityPart::{can_place_item,screen}`, `CommandArgumentType::kind`,
`EntityRenderLayer::submit`, `EntityRenderer::submit`,
`Hooks::{item_attribute_modifier,living_model_posed,play_sound,play_sound_source,play_streaming_source,register_render_pipelines,render_first_person_body,run_mod_command,toast_add,validate_tickets}`,
`MenuPart::menu_screen`.
