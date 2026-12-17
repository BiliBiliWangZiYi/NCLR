# WASM standard library members

The full launcher packages this directory as `NCLR.app/horizon-wasm-std/`.
`manifest.json` records the exact member names, sizes, SHA-256 values, compiler,
SDK and build policy. The loader sorts candidates by path, validates their bytes,
deduplicates identical members and tries each candidate against a complete Mod
dependency group. Compatibility is established by symbols, function types and
API subscriptions during loading.

## Current members

| File | Bytes | Provenance and compatibility |
|---|---:|---|
| `horizon-wasm-std-1.99.1.wasm` | 652,958 | Rebuilt for Horizon `87f37a793e5d08fbce702adf80f12c1f943157de` with Rust 1.99.1 (`58cf8f9c35b355199727627d07ae34a4e2846d67`) and the NCLR iOS layer. Passes linking in `nclr-wasm-verify`. |
| `horizon-wasm-std-69ab572-legacy.wasm` | 652,933 | Historical pre-87f37a std (core hash `Cs1SJTbsAhpUU`), byte-identical to `fixtures/wasm-std-legacy.wasm`, sha256 `123d39c44516ea2fed47f9a8099b5a96e35a675cf802a7e9aa4d149cb781296b`. Exact compiler/SDK provenance was not recorded (`null` in the manifest). It predates `horizon_group_words`; the loader accepts it only for the frozen 69ab572 legacy layout and it is only reached after the 1.99.1 candidate fails. It lets real 69ab572 mods (Keystrokes 3.0.1) link with their own std instead of being refused as an unusable std. |

The former single-file `horizon-wasm-std.wasm` is still not shipped under that
name. Its bytes are now shipped as the second, named directory member above so
the production candidate loop can reach the frozen 69ab572 legacy std. The
current loader refuses an unversioned std (no `horizon_group_words`) for any
current-layout mod; only the exact sha256 of this historical member is accepted,
and only when the mod layout is the frozen 69ab572 legacy profile. The same bytes
remain at `fixtures/wasm-std-legacy.wasm` for the fallback regression tests in
`scripts/test-wasm-std.py`.

## Adding a member

1. Use the intended Mod compiler, SDK and build policy to run
   `cargo horizon-mod wasm-std /path/to/new-member.wasm`.
2. Add the file under a distinct name. Record its size and SHA-256, full
   `rustc -vV` output, SDK revision, relevant generator digest and build policy
   in `manifest.json`. Preserve existing compatibility members.
3. Run `python3 scripts/wasm-std.py ios/wasm-std` and
   `bash scripts/verify-wasm-std.sh --check-launcher ios/wasm-std` from the repo
   root. Pass additional representative `.hmod` packages to the Rust verifier
   when introducing a new compatibility family.
4. Build with `scripts/build-launcher.sh` or `ios/build.sh`. The build validates
   source resources before deleting previous outputs. It checks the final IPA
   inventory and hashes, then loads the smoke package with the production loader
   using the iOS Pulley64 backend. Only a passing archive receives the requested
   output filename and its accompanying identity manifest.

`WASM_STD_DIR` defaults to this directory. An explicitly empty, missing or invalid
directory fails the build. `WASM_STD=/path/to/legacy.wasm` additionally packages
the historical single-file location. Installed older bundles containing only
that single file remain readable by the loader.

The standalone legacy launcher built by `ios/build-launcher.sh` has no game
engine. The shared engine IPA validation applies to the full launcher entries.

## Diagnostics and regression checks

The game writes discovery paths, file errors, hashes and candidate selection to
`Documents/nclr-wasm-std-diagnostics.txt`. Load and initialization refusals are
written to `Documents/nclr-wasm-refusals.txt` for the Mods page.

After building the host verifier, run `python3 scripts/test-wasm-std.py`.
Use `--ipa /path/to/NCLR.ipa` to include final archive deletion and corruption
cases. These checks exercise production linking and initialization on the host.
Actual device startup, Mod controls and gameplay require device acceptance.
