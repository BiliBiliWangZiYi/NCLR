# Old-mod compatibility fixtures

These `.hmod` packages were built by previous NCLR engine versions and are kept as
load regression fixtures for newer engines. Run them with the current engine's
`nclr-wasm-verify` and `ios/wasm-std`:

```bash
nclr-wasm-verify ios/wasm-std fixtures/compat/<name>.hmod
```

| Fixture | Built by | sha256 | Expected on 2da1c007 |
| --- | --- | --- | --- |
| `87f37a-wasm-smoke.hmod` | 87f37a port (`wasm_smoke`, 3,513,702 bytes) | `28db4d135b44c83a547bde32e30850ffc5cbf14daed44bc0ef52e1f6b73a6bbc` | **Passes `nclr-wasm-verify`** (linking, API and initialization passed for 1 package) on the 2da1c007 engine as an old-layout guest. This proves load/initialization compatibility only; the smoke's listener hooks are not fired here. The changed export hooks have separate runtime tests (see below). |
| `nclr_legacy_listener-0.1.0-87f37a.hmod` | Real 87f37a SDK (`horizon-mod-api` from the 87f37a tree), `cargo-horizon-mod` from the same old tree; source `engine87/local-mods/legacy-listener` (`nclr_legacy_listener` 0.1.0, 3,539,967 bytes) | `925115dc828939d771270764639f9f5f99f54db39e772e8c30a9a649d84d419f` | **Passes `nclr-wasm-verify`** (load/init only). First real listener: implements `toast_add` and `play_sound`; kept as the old-version fixture. Fired by `runtime_tests::legacy_exports::real_87f37a_listener_*` (3 tests). |
| `nclr_legacy_listener-0.2.0-87f37a.hmod` | Same real 87f37a SDK build tree; `nclr_legacy_listener` 0.2.0, 3,550,954 bytes | `f66dcfba7193bda35799af9e5720b52d3569b63f4317cd6a6b15cc2b7de3d59b` | **Passes `nclr-wasm-verify`** (load/init only). Implements/subscribes to **all 16 changed exports** (same `toast_add`/`play_sound` behavior plus 14 new probe handlers). Fired by `runtime_tests::legacy_exports::real_87f37a_listener_v020_*` (3 tests). |

The current 2da1c007-built smoke is `fixtures/wasm-smoke/wasm_smoke.hmod` and passes.

## Legacy numeric-ID SDK fixtures (registration-gated, 2026-12-19)

The numeric-ID SDKs can share a layout. Production matches generated Guest
methods to their host-call numbers, checks for the intermediate SDK's guest-side
translation and validates the ABI and layout. No package list is needed.
The following SDK families are covered:

- **PreMedia** (layout `7170628247135325645`) uses Frozen69ab wire IDs after
  translating in the guest. Repeating that shift at the host breaks registration.
- **NclrFood** (layout `16269536459122350404`) extends NclrMedia with
  calls 1468–1471. AppleSkin 0.4.1 is a separate regression fixture.
- **Frozen69ab** (layout `7170628247135325645`): Keystrokes 3.0.1, AppleSkin 0.3.1,
  JEI 0.8.2, Chain 0.3.2.
- **NclrMedia** (layout `1390890841654478048`, generated table from the old
  `nclr-media-engine-1214` SDK): Twilight Forest 4.10.3972+horizon.1 / +horizon.2,
  Netease Flow 0.1.8. Its pre-87 `add_dimension` payload (49-field
  `DimensionSettings`) is projected to `DimensionSettingsV1` by
  `legacy_abi1::adapt_host_call`; an earlier generic `legacy_nclr.json` table is
  retired because it did not match any verified package.

The four new `.hmod` fixtures below are **trimmed to the original
`horizon-mod.toml` + `mod.wasm` + `Cargo.toml`/`src/` entries** so the real guest remains byte-identical while
their assets are omitted (the verifier does not render them). Original-package
SHA-256 and trimmed-fixture SHA-256:

| Fixture | Original hmod sha256 | Trimmed fixture sha256 | Profile |
|---|---|---|---|
| `legacy-numeric-appleskin-0.3.1.hmod` | `ac11fef0…18bd7b9` | `e81014dc0c09158e485f04e06824ec4227ccb0a5fb579aecccc2ffe4a2aac8c3` | Frozen69ab |
| `legacy-numeric-twilightforest-4.10.3972-horizon.1.hmod` | `cf90ede1…5f41e4c` | `4717e0483eeb3ebfe140a62a76529bf072247a1a006f72c4ba9d8ad174568516` | NclrMedia |
| `legacy-numeric-twilightforest-4.10.3972-horizon.2.hmod` | `a9bd5d42…540a900` | `26f15a5cdd8db371ba457fbcce8667fdfe7b852da72fa3924c9daa07799e03bd` | NclrMedia |
| `legacy-numeric-netease-flow-0.1.8.hmod` | `dfa73360…35c683` | `8110d1dfb3af1b4caeadc8c48321e455753ca7f22bfa7cd5972005813e334808` | NclrMedia |

`keystrokes-3.0.1.hmod` (already in `fixtures/legacy-wire/`) is the fifth
registration fixture; it is the original full package rather than a trimmed copy.
All five must pass the registration-gated verifier; before 2026-12-19 only
load/initialization was checked, which let Twilight's wrong `item_key` mapping reach
`Hooks::register` and crash.

## Running the fixtures

The regression runner reads `expectations.json` and invokes the current engine's
`nclr-wasm-verify` (built with `--features release-verifier`):

```bash
python3 scripts/check-mod-compat.py \
  --verifier /path/to/nclr-wasm-verify --std ios/wasm-std --verbose
```

`nclr-wasm-verify` now returns success only when a fixture passes linking, API,
initialization **and registration** (`Hooks::register` through `install_parts`, with
a permissive dimension-shape validator because the verifier has no game world). A
wrong numeric profile, a registration trap or a refused registration fails the
fixture. The three original fixtures above are expected to pass this tighter check.
Runtime hook payload projections remain separately tested below.

## Legacy hook payload projections (runtime-tested: synthetic guests + real old SDK listeners)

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

The same `EntityRenderStateV1` decoder is also used on the **import** side for
`held-EntityRenderLayer::submit` / `held-EntityRenderer::submit`: old guests send
the seven-field state, the host passes `item: None` to the held handler, and
current-layout callers keep `item`.

The runtime regression lives in the engine crate, not in this `.hmod` runner:
`crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs` (in
`patches/nclr-engine-2da1c007.patch`). It is part of the normal lib tests:

```bash
cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports
```

That filter runs 27 tests today:

- 16 hand-written old-layout WAT guests (one per changed export): a layout
  fingerprint different from the current `LAYOUT` so the wrapper takes its
  `layout_mismatch` branch, and the real 87f37a export signature hash in CALLS so
  the load-time `COMPATIBLE_CHANGED_EXPORTS` path is used. The guest records the
  bytes the host writes; the test compares them with the old `*V1` wire encoding
  and checks the old-shaped reply is decoded, lifted and written back.
- 3 tests against the v0.1.0 **real 87f37a-built** listener (toast_add direct +
  dispatch, play_sound echo, `nclr87:probe/cancel` → None).
- 3 tests against the v0.2.0 real listener: the 8 Hooks not covered before
  (`play_sound_source`, `play_streaming_source`, `item_attribute_modifier`,
  `run_mod_command`, `validate_tickets`, `living_model_posed`,
  `render_first_person_body`, `register_render_pipelines`); the registered
  `BlockEntityPart` (`can_place_item`, `screen`), `MenuPart::menu_screen` and
  `CommandArgumentType::kind` handlers captured from the real `Hooks::register`
  call with a test Registrar; and the `EntityRenderLayer::submit` /
  `EntityRenderer::submit` handlers captured from the registration events.
- 2 tests for the import-side held render callbacks (old state → `item: None`, plus
  a current-layout control that keeps `item: Some`).
- 2 tests for the frozen 69ab572 legacy profile: a strict WAT guest on layout
  `7170628247135325645` proves old numeric export id 68 (`Hooks::can_eat`) and old
  numeric import id 51 (`Host::is_loaded`) are mapped by name; a non-legacy
  layout is still refused the numeric `horizon.host` transport; and the real
  Keystrokes 3.0.1 (in `fixtures/legacy-wire/`, not in this folder) loads through
  the shipped `ios/wasm-std` candidates with the historical std member, initializes,
  registers and runs one subscribed hook.

All tests that load a real `.hmod` go through the production loader with
`ios/wasm-std` (`Package::read` → `horizon_mod_wasm::load` → `loaded.initialize`).
The v0.2.0 package's `toast_add`/`play_sound` behavior is the same as v0.1.0's
(covered by the v0.1.0 tests), and its other 14 changed-export handlers are all
fired by the new tests, so all 16 changed exports have real old-SDK listener
runtime evidence. Registration captures use `install_parts_fixture` (to resolve
the declared block entity type key) and a test Registrar that records the attached
`Arc<dyn BlockEntityPart/MenuPart/CommandArgumentType>` objects; the old guest's
markers/Reply shapes are asserted in `docs/nclr-runtime-regression-plan.md`.

The frozen 69ab572 legacy path now has its own backward compatibility: `ios/wasm-std`
ships `horizon-wasm-std-69ab572-legacy.wasm` (the historical std, sha256
`123d39c4…296b`, same bytes as `fixtures/wasm-std-legacy.wasm`) as a second
candidate. `link.rs` accepts its missing `horizon_group_words` only for that exact
sha256, and `runtime.rs` requires the group to be on layout `7170628247135325645`
before accepting the legacy std; for that legacy profile it also skips the CALLS
query (the 69ab-era `horizon_hook` predates it) and the per-name call-table check.
The real Keystrokes 3.0.1 regression test uses the production `Inventory` /
`load_packages` path with both candidates; `nclr-wasm-verify ios/wasm-std
fixtures/legacy-wire/keystrokes-3.0.1.hmod` passes as well. Normal new mods still
link with the 1.99.1 member first.

**What this does not prove:** the real listener is a deterministic probe fixture,
not a realistic mod. Keystrokes's load/initialize/register is covered and one
subscribed hook (`client_resources_reloaded`) runs, but its three rendering/GUI
subscriptions need real host callbacks (`Host::on` etc.) which the test `FakeHost`
does not implement. Other import-side `*V1` adapters and iOS/device behavior are
not in this harness. The `nclr-wasm-verify` runner above remains
load/initialization only. Details and the
per-hook table are in `docs/nclr-runtime-regression-plan.md` at the repository
root; run lib tests from a checkout that can see NCLR-work's `fixtures/compat` and
`ios/wasm-std` (or set `NCLR_WORK_ROOT`).

## The 16 changed export hooks

All are accepted with their old signature hashes via `COMPATIBLE_CHANGED_EXPORTS`
and all now have a projection or an allowlist-safe enum append:

`BlockEntityPart::{can_place_item,screen}`, `CommandArgumentType::kind`,
`EntityRenderLayer::submit`, `EntityRenderer::submit`,
`Hooks::{item_attribute_modifier,living_model_posed,play_sound,play_sound_source,play_streaming_source,register_render_pipelines,render_first_person_body,run_mod_command,toast_add,validate_tickets}`,
`MenuPart::menu_screen`.
