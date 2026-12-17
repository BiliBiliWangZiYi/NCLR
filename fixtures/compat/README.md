# Old-mod compatibility fixtures

These `.hmod` packages were built by previous NCLR engine versions and are kept as
load regression fixtures for newer engines. Run them with the current engine's
`nclr-wasm-verify` and `ios/wasm-std`:

```bash
nclr-wasm-verify ios/wasm-std fixtures/compat/<name>.hmod
```

| Fixture | Built by | sha256 | Expected on 2da1c007 |
| --- | --- | --- | --- |
| `87f37a-wasm-smoke.hmod` | 87f37a port (`wasm_smoke`, 3,513,702 bytes) | `28db4d135b44c83a547bde32e30850ffc5cbf14daed44bc0ef52e1f6b73a6bbc` | **Currently refused**: passes widened-enum calls, the old `LevelDimensionType` reply shape, the TicketController calls, and `BackendMut::player_open_mod_menu`. Set `NCLR_DEBUG_CALL_MISMATCHES=1` on `nclr-wasm-verify` to list every remaining mismatch at once (currently 17 calls: capability/registrar block capabilities, play_local_pcm/sound, client_command_invocation/fishing_hook, Registrar::add_dimension/menu_recipe_book/register_ticket_controller, ServerHost::data_fix/open_menu_type, held-EntityRenderLayer/EntityRenderer::submit). |

The current 2da1c007-built smoke is `fixtures/wasm-smoke/wasm_smoke.hmod` and passes.
