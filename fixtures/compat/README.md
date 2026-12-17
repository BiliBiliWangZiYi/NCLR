# Old-mod compatibility fixtures

These `.hmod` packages were built by previous NCLR engine versions and are kept as
load regression fixtures for newer engines. Run them with the current engine's
`nclr-wasm-verify` and `ios/wasm-std`:

```bash
nclr-wasm-verify ios/wasm-std fixtures/compat/<name>.hmod
```

| Fixture | Built by | sha256 | Expected on 2da1c007 |
| --- | --- | --- | --- |
| `87f37a-wasm-smoke.hmod` | 87f37a port (`wasm_smoke`, 3,513,702 bytes) | `28db4d135b44c83a547bde32e30850ffc5cbf14daed44bc0ef52e1f6b73a6bbc` | **Currently refused (export side)**: all former import mismatches are now handled or allowlisted, so the first refusal is `BlockEntityPart::can_place_item changed`. `NCLR_DEBUG_CALL_MISMATCHES=1` lists 16 remaining **export** mismatches: `BlockEntityPart::{can_place_item,screen}`, `CommandArgumentType::kind`, `EntityRenderLayer::submit`, `EntityRenderer::submit`, `Hooks::{item_attribute_modifier,living_model_posed,play_sound,play_sound_source,play_streaming_source,register_render_pipelines,render_first_person_body,run_mod_command,toast_add,validate_tickets}`, `MenuPart::menu_screen`. These are old hook callbacks whose payload types changed; they still need old hook payload adapters. |

The current 2da1c007-built smoke is `fixtures/wasm-smoke/wasm_smoke.hmod` and passes.
