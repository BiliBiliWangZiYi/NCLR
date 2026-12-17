# Old-mod compatibility fixtures

These `.hmod` packages were built by previous NCLR engine versions and are kept as
load regression fixtures for newer engines. Run them with the current engine's
`nclr-wasm-verify` and `ios/wasm-std`:

```bash
nclr-wasm-verify ios/wasm-std fixtures/compat/<name>.hmod
```

| Fixture | Built by | sha256 | Expected on 2da1c007 |
| --- | --- | --- | --- |
| `87f37a-wasm-smoke.hmod` | 87f37a port (`wasm_smoke`, 3,513,702 bytes) | `28db4d135b44c83a547bde32e30850ffc5cbf14daed44bc0ef52e1f6b73a6bbc` | **Passes `nclr-wasm-verify`** (linking, API and initialization passed for 1 package) on the 2da1c007 engine as an old-layout guest. This proves load/initialization compatibility only: the 16 changed export hook layouts listed below are allowlisted, not payload-adapted. An old mod that actually triggers/changes those hook callbacks still needs old payload projections. |

The current 2da1c007-built smoke is `fixtures/wasm-smoke/wasm_smoke.hmod` and passes.

## Running the fixtures

The regression runner reads `expectations.json` and invokes the current engine's
`nclr-wasm-verify` (built with `--features release-verifier`):

```bash
python3 scripts/check-mod-compat.py \
  --verifier /path/to/nclr-wasm-verify --std ios/wasm-std --verbose
```

`nclr-wasm-verify` returns success when a fixture passes linking, API and
initialization; that is a load test only. Hook payload compatibility needs a
separate runtime harness.

## Legacy hook payload projections

Partial progress (11/16): the three sound hooks use `SoundPlayV1` (play_sound also lifts
the old `Option<SoundPlay>` reply); `MenuPart::menu_screen` and `BlockEntityPart::screen`
lift old `Option<ScreenV1>` replies to `Screen`; `Hooks::run_mod_command` encodes its
argument as `CommandInvocationV1`; `Hooks::validate_tickets` uses the old u32 slot for
`TicketController`; `EntityRenderStateV1` now backs `EntityRenderLayer::submit`,
`EntityRenderer::submit`, `Hooks::living_model_posed` and
`Hooks::render_first_person_body` (old EntityRenderState without `item`). The remaining
5 changed export hooks below are still allowlisted only and need analysis/projections;
real runtime regression for old listeners has not been built yet.

## Changed export hooks (allowlisted, not payload-adapted)

These 16 exported callbacks have old hashes and are accepted via
`COMPATIBLE_CHANGED_EXPORTS` so an old guest can load and keep using unrelated
unchanged hooks. Invoking/changing one of these callbacks with an old payload
still needs a legacy payload projection; the smoke-fixture load test does not
exercise them at runtime.

`BlockEntityPart::{can_place_item,screen}`, `CommandArgumentType::kind`,
`EntityRenderLayer::submit`, `EntityRenderer::submit`,
`Hooks::{item_attribute_modifier,living_model_posed,play_sound,play_sound_source,play_streaming_source,register_render_pipelines,render_first_person_body,run_mod_command,toast_add,validate_tickets}`,
`MenuPart::menu_screen`.
