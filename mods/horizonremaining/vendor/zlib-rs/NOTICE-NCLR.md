# NCLR WASM allocator adaptation

This directory is `zlib-rs` 0.6.10 from crates.io (Zlib license; see `LICENSE`).
Two build-facing items differ. `Cargo.toml` keeps `std` (which enables
`rust-allocator`) and drops `c-allocator` from the default feature set.
`src/deflate.rs`, `src/stable.rs` and `src/lib.rs` replace the production
`CStr` helpers in zlib's error and gzip-header paths with a small Rust scanner.
The NCLR game standard library has no C runtime, so referring to `strlen`
would leave unresolved host imports in members that do not link libc. Defining
our own `strlen` instead collides with Cobblemon's QuickJS libc during group
linking. The Rust scanner works in both cases and does not change the
compression or decompression algorithms.

The unmodified default enables both allocators when other workspace crates
request `rust-allocator`. In an NCLR ABI 1 shared WASM module, the C allocator
leaves `malloc`, `free` and `strlen` as imports the host does not provide.
The Rust allocator uses the shared group's Rust global allocator and needs no
host C runtime. The compression algorithms and the rest of the crate source,
including its tests, are unchanged aside from the Rust string helpers above.
