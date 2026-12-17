# Old-mod compatibility fixtures

These `.hmod` packages were built by previous NCLR engine versions and are kept as
load regression fixtures for newer engines. Run them with the current engine's
`nclr-wasm-verify` and `ios/wasm-std`:

```bash
nclr-wasm-verify ios/wasm-std fixtures/compat/<name>.hmod
```

| Fixture | Built by | sha256 | Expected on 2da1c007 |
| --- | --- | --- | --- |
| `87f37a-wasm-smoke.hmod` | 87f37a port (`wasm_smoke`, 3,513,702 bytes) | `28db4d135b44c83a547bde32e30850ffc5cbf14daed44bc0ef52e1f6b73a6bbc` | **Currently refused**: passes the widened-enum calls (`Backend::level_block_shape`, `level_clip`, `level_clip_typed`) and the old `LevelDimensionType` reply shape, then stops at `Backend::level_mod_forced_chunks changed` (2da1c007 added a private `registered_id` field to `TicketController`, so old and new argument encodings differ). |

The current 2da1c007-built smoke is `fixtures/wasm-smoke/wasm_smoke.hmod` and passes.
