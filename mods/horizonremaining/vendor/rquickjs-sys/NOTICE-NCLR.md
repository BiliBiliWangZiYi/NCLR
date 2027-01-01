# NCLR WASM PIC adaptation

This directory is `rquickjs-sys` 0.15.0 from crates.io, used through
`[patch.crates-io]` only so that the Cobblemon port can be linked as a
position-independent NCLR WASM module.

- Upstream source and checksum: see `Cargo.toml.orig` and the workspace
  `Cargo.lock` history. Upstream repository: https://github.com/DelSkayn/rquickjs
- One binary changed: `vendor/wasi-libc/lib/libc.a`. The upstream
  archive from wasi-sysroot 24.0 is built without `-fPIC`; wasm-ld refuses its
  `R_WASM_MEMORY_ADDR_*` relocations when linking a shared NCLR `.hmod`.
- The replacement archive has the same 748 wasi-libc 24.0 members, rebuilt
  with the official wasi-sdk 24.0 clang from the `wasi-sdk-24` tag of
  https://github.com/WebAssembly/wasi-libc using
  `EXTRA_CFLAGS="-O2 -DNDEBUG -fPIC -fvisibility=default"`.
- `build.rs` now requires an LLVM archiver (`AR_wasm32_unknown_unknown` or
  `LLVM_AR`) for `wasm32-unknown-unknown`. macOS's default BSD-format `ar`
  produced a thin native archive beside the rlib; wasm-ld processed it after
  the bundled wasi-libc members and left `malloc`, `free` and `strlen` as
  unresolved host imports. LLVM's GNU-format archive keeps QuickJS and the
  wasi-libc allocator objects in the same archive index.
- QuickJS core C sources and the Rust bindings are unchanged. rquickjs-sys and
  QuickJS are MIT licensed (see `LICENSE` and the upstream notices).
- The target-only adapter `wasm-shim/shim.c` supplies clock, stdio, error-string
  and libc weak-symbol definitions for wasm32, avoiding unresolved host/WASI
  imports in an NCLR shared module. Its `__rquickjs_host_now_us` declaration is
  an ordinary external symbol resolved by the module's own cached clock
  definition in `cobblemon`.
