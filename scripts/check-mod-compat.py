#!/usr/bin/env python3
"""Run the current registration-gated nclr-wasm-verify over compatibility fixtures.

Usage:
  python3 scripts/check-mod-compat.py --verifier /path/to/nclr-wasm-verify.exe \
      --std ios/wasm-std

The verifier is the release-verifier binary built from horizon-mod-wasm (built with
`--profile fast -p horizon-mod-wasm --features release-verifier --bin nclr-wasm-verify`).
It now runs linking, API, initialization, Hooks::register + install_parts. A wrong
numeric profile or a registration trap fails the fixture; initialization alone is
no longer accepted as proof.
It is not committed; point at your build with --verifier or NCLR_WASM_VERIFY.
Fixtures and their expected load result live in fixtures/compat/expectations.json.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXPECTATIONS = ROOT / "fixtures" / "compat" / "expectations.json"


def make_sdk_probe(source: Path, target: Path) -> None:
    """Vary a custom section without changing any call or recompiling the guest."""
    with zipfile.ZipFile(source) as src, zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as dst:
        original = src.read("mod.wasm")
        # Custom section 0, length 26, name length 9, 16 bytes of opaque data.
        module = original + b"\x00\x1a\x09sdk_probe" + os.urandom(16)
        digest = hashlib.sha512(original).hexdigest().encode()
        manifest = src.read("horizon-mod.toml")
        if manifest.count(digest) != 1:
            raise ValueError("fixture's declared module digest does not match")
        updated = manifest.replace(digest, hashlib.sha512(module).hexdigest().encode())
        for name in src.namelist():
            data = {"mod.wasm": module, "horizon-mod.toml": updated}.get(name)
            dst.writestr(name, src.read(name) if data is None else data)


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="nclr-sdk-") as work:
        return run(Path(work))


def run(work: Path) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--verifier",
        default=os.environ.get("NCLR_WASM_VERIFY"),
        help="path to nclr-wasm-verify (or set NCLR_WASM_VERIFY)",
    )
    parser.add_argument(
        "--std",
        default=str(ROOT / "ios" / "wasm-std"),
        help="wasm std directory (default: ios/wasm-std)",
    )
    parser.add_argument("--community-dir", type=Path,
                        help="also check each standalone WASM .hmod in this directory")
    parser.add_argument("--only", action="append", help="run only these fixture names")
    parser.add_argument("--verbose", action="store_true", help="show verifier output for passes too")
    args = parser.parse_args()
    if not args.verifier:
        print(
            "error: --verifier is required (or set NCLR_WASM_VERIFY); build it with:\n"
            "  cargo build --profile fast -p horizon-mod-wasm --features release-verifier "
            "--bin nclr-wasm-verify",
            file=sys.stderr,
        )
        return 2
    verifier = Path(args.verifier).resolve()
    if not verifier.is_file():
        print(f"error: verifier not found: {verifier}", file=sys.stderr)
        return 2
    manifest = json.loads(EXPECTATIONS.read_text(encoding="utf-8"))
    if not args.only or "sdk-identity" in args.only:
        probe = work / "appleskin.hmod"
        make_sdk_probe(EXPECTATIONS.parent / "legacy-numeric-appleskin-0.4.1.hmod", probe)
        manifest["fixtures"].append({"name": "sdk-identity", "path": str(probe)})
    if args.community_dir:
        extra = []
        for path in sorted(args.community_dir.resolve().glob("*.hmod")):
            try:
                with zipfile.ZipFile(path) as archive:
                    if "mod.wasm" not in archive.namelist():
                        print(f"SKIP {path.name}: no mod.wasm")
                        continue
            except (OSError, zipfile.BadZipFile) as error:
                print(f"error: {path}: {error}", file=sys.stderr)
                return 2
            extra.append({"name": f"community-{path.stem}", "path": str(path)})
        if not extra:
            print("error: no community WASM packages found", file=sys.stderr)
            return 2
        manifest["fixtures"].extend(extra)
    failures = 0
    ran = 0
    for entry in manifest["fixtures"]:
        name = entry["name"]
        if args.only and name not in args.only:
            continue
        path = ROOT / entry["path"]
        expect = entry.get("expect", "pass")
        ran += 1
        if not path.is_file():
            print(f"FAIL {name}: fixture missing: {path}")
            failures += 1
            continue
        proc = subprocess.run(
            [str(verifier), args.std, str(path)],
            cwd=str(ROOT),
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        output = proc.stdout or ""
        passed = proc.returncode == 0
        ok = (expect == "pass" and passed) or (expect == "fail" and not passed)
        status = "PASS" if ok else "FAIL"
        print(f"{status} {name} ({entry['path']}): expect {expect}, verifier exit {proc.returncode}")
        if ok and args.verbose or not ok:
            for line in output.splitlines()[-8:]:
                print("    " + line)
        if not ok:
            failures += 1
    if ran == 0:
        print("error: no fixtures selected", file=sys.stderr)
        return 2
    print(f"compat fixtures: {ran - failures}/{ran} met expectations")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
