#!/usr/bin/env python3
"""Verify (or rewrite) Horizon's FROZEN_IMPORTS from the frozen NCLR wire contract.

The contract abi/nclr-wire-contract.json in a prepared engine tree is the single source
of truth for the frozen import prefix. FROZEN_IMPORTS in
crates/horizon-mod-api-gen/src/wire/calls.rs must equal the first N contract imports
(N = the existing frozen list length), so manual edits cannot drift from the contract.

Usage:
  python3 scripts/gen-frozen-imports.py --engine-root ENGINE_DIR        # check only
  python3 scripts/gen-frozen-imports.py --engine-root ENGINE_DIR --write
"""

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FROZEN_RE = re.compile(
    r"(?P<prefix>const FROZEN_IMPORTS: &\[\(&str, &str\)\] = &\[\n)"
    r"(?P<body>.*?)"
    r"(?P<suffix>\n\];)",
    re.S,
)
ENTRY_RE = re.compile(r'\("([^"]*)", "([^"]*)"\)')


def render(entries):
    return "\n".join(f'    ("{owner}", "{method}"),' for owner, method in entries)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--engine-root", required=True, help="prepared Horizon engine tree")
    parser.add_argument("--contract", help="contract path (default ENGINE_ROOT/abi/nclr-wire-contract.json)")
    parser.add_argument("--calls-file", help="calls.rs path (default ENGINE_ROOT/crates/horizon-mod-api-gen/src/wire/calls.rs)")
    parser.add_argument("--write", action="store_true", help="rewrite FROZEN_IMPORTS from the contract")
    args = parser.parse_args()
    engine = Path(args.engine_root).resolve()
    contract_path = Path(args.contract) if args.contract else engine / "abi" / "nclr-wire-contract.json"
    calls_path = Path(args.calls_file) if args.calls_file else engine / "crates" / "horizon-mod-api-gen" / "src" / "wire" / "calls.rs"
    if not contract_path.is_file():
        parser.error(f"contract not found: {contract_path}")
    if not calls_path.is_file():
        parser.error(f"calls.rs not found: {calls_path}")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))
    imports = sorted(contract["imports"], key=lambda item: item["id"])
    ids = [item["id"] for item in imports]
    if ids != list(range(len(imports))):
        print("error: contract import ids are not contiguous from 0", file=sys.stderr)
        return 1
    expected_all = [(item["owner"], item["method"]) for item in imports]
    text = calls_path.read_text(encoding="utf-8")
    match = FROZEN_RE.search(text)
    if not match:
        print("error: FROZEN_IMPORTS block not found", file=sys.stderr)
        return 1
    current = ENTRY_RE.findall(match.group("body"))
    count = len(current)
    expected = expected_all[:count]
    if count == 0:
        print("error: FROZEN_IMPORTS block is empty", file=sys.stderr)
        return 1
    if current == expected:
        print(f"FROZEN_IMPORTS OK: {count} frozen imports match contract prefix (of {len(imports)} total)")
        return 0
    if not args.write:
        for i, (have, want) in enumerate(zip(current, expected)):
            if have != want:
                print(f"first drift at frozen index {i}: calls.rs has {have}, contract has {want}", file=sys.stderr)
                break
        if len(current) != len(expected):
            print(f"length mismatch: calls.rs {len(current)}, contract prefix {len(expected)}", file=sys.stderr)
        print("FROZEN_IMPORTS drift from contract; rerun with --write after reviewing the contract", file=sys.stderr)
        return 1
    new_body = render(expected)
    calls_path.write_text(text[: match.start("body")] + new_body + text[match.end("body"):], encoding="utf-8", newline="")
    print(f"rewrote FROZEN_IMPORTS from contract: {count} entries (of {len(imports)} total imports)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
