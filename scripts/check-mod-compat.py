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
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXPECTATIONS = ROOT / "fixtures" / "compat" / "expectations.json"


def main() -> int:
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
