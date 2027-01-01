# MineLights (Horizon port)

> **WASM build notes (NCLR):** Secure randomness on `wasm32-unknown-unknown` uses `getrandom` without JS bindings (the vendored no-JS backend returns `Error::UNSUPPORTED` explicitly — no `wasm-bindgen`/`js-sys` imports, no panic, and no fixed-seed PRNG fallback). Because the engine exposes no general CSPRNG import (`media_nonce` is phase-restricted), protocol operations that require fresh randomness — authentication client nonces and secrets (`authenticate`), new client identity/secret generation (`new_identity`), and random request/ID byte generation — fail closed with `Err` on WASM rather than emitting predictable secrets. Operations that do not need fresh entropy are unaffected, and native non-WASM builds still use the OS CSPRNG.

