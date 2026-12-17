#!/usr/bin/env python3
"""Compare the current Horizon engine surface with the committed NCLR baseline.

This is the P1 automatic ABI difference report / gate for the NCLR fork.

Usage:
  python3 scripts/check-abi-diff.py --stage /path/to/horizon-stage --engine-root ENGINE_DIR
  python3 scripts/check-abi-diff.py --stage ... --engine-root ... --report-only

The script runs upstream's `horizon-stage surface` on ENGINE_DIR (a prepared Horizon
checkout, e.g. a freshly replayed engine tree), decompresses the committed baseline
(abi/nclr-surface-baseline.json.gz and abi/nclr-calls-baseline.json.gz), runs upstream's
`horizon-stage surface-diff`, writes the JSON report and gates breaking changes:

  * added calls/surface items (class additive) are allowed automatically;
  * changed/removed calls (ids `call:<Owner::method>`) must be declared in
    abi/nclr-call-adapters.json (`adapted_calls[].key`);
  * changed/removed non-call surface items (hooks/types/members; e.g. payload fields)
    must be declared in abi/nclr-payload-projections.json (`projected_ids`).

An undeclared breaking change exits non-zero and lists the missing declarations.
`--update-baseline` is for the deliberate, reviewed step after adding the adapters:
it overwrites the baseline with the just-generated surface and calls.
"""

import argparse
import gzip
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ABI = ROOT / "abi"
SURFACE_BASELINE = ABI / "nclr-surface-baseline.json.gz"
CALLS_BASELINE = ABI / "nclr-calls-baseline.json.gz"
ADAPTERS = ABI / "nclr-call-adapters.json"
PROJECTIONS = ABI / "nclr-payload-projections.json"


def run_stage(stage, args):
    proc = subprocess.run(
        [str(stage), *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        print("horizon-stage failed:", " ".join(args), file=sys.stderr)
        print("\n".join((proc.stdout or "").splitlines()[-20:]), file=sys.stderr)
        raise SystemExit(proc.returncode)
    return proc.stdout or ""


def load_declarations(path, list_key):
    if not path.is_file():
        return set()
    data = json.loads(path.read_text(encoding="utf-8"))
    values = set()
    for item in data.get(list_key, []):
        if isinstance(item, str):
            values.add(item)
        elif isinstance(item, dict):
            for field in ("key", "id"):
                if field in item:
                    values.add(item[field])
                    break
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--stage", default=os.environ.get("HORIZON_STAGE"), help="path to horizon-stage (or HORIZON_STAGE)")
    parser.add_argument("--engine-root", default=os.environ.get("NCLR_ENGINE_ROOT"), help="prepared Horizon engine tree (or NCLR_ENGINE_ROOT)")
    parser.add_argument("--out", default=str(ROOT / "target" / "nclr-abi"), help="directory for generated surface/calls/report")
    parser.add_argument("--abi-dir", default=str(ABI), help="directory with baselines and declaration JSON files")
    parser.add_argument("--report-only", action="store_true", help="write the report but do not enforce the gate")
    parser.add_argument("--update-baseline", action="store_true", help="replace the committed baseline with the current surface/calls")
    args = parser.parse_args()
    if not args.stage:
        parser.error("--stage is required (or set HORIZON_STAGE)")
    if not args.engine_root:
        parser.error("--engine-root is required (or set NCLR_ENGINE_ROOT)")
    stage = Path(args.stage).resolve()
    engine_root = Path(args.engine_root).resolve()
    if not stage.is_file():
        parser.error(f"horizon-stage not found: {stage}")
    if not engine_root.is_dir():
        parser.error(f"engine root not found: {engine_root}")
    abi_dir = Path(args.abi_dir)
    surface_baseline = abi_dir / SURFACE_BASELINE.name
    calls_baseline = abi_dir / CALLS_BASELINE.name
    adapters_path = abi_dir / ADAPTERS.name
    projections_path = abi_dir / PROJECTIONS.name
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    new_surface = out / "surface.json"
    new_calls = out / "calls.json"
    old_surface = out / "baseline-surface.json"
    old_calls = out / "baseline-calls.json"
    report_path = out / "abi-diff.json"

    print(f"generating surface for {engine_root} ...", flush=True)
    run_stage(stage, ["surface", str(engine_root), str(new_surface), "--calls", str(new_calls)])

    if args.update_baseline:
        for src, dst in ((new_surface, surface_baseline), (new_calls, calls_baseline)):
            raw = src.read_bytes()
            with gzip.GzipFile(filename=str(dst), mode="wb", mtime=0) as gz:
                gz.write(raw)
            print(f"updated baseline {dst.relative_to(ROOT)} ({len(raw)} bytes)")
        return 0

    for src, dst in ((surface_baseline, old_surface), (calls_baseline, old_calls)):
        if not src.is_file():
            print(f"error: baseline missing: {src}", file=sys.stderr)
            return 2
        dst.write_bytes(gzip.decompress(src.read_bytes()))

    print("diffing baseline vs current ...", flush=True)
    summary = run_stage(
        stage,
        [
            "surface-diff", str(old_surface), str(new_surface),
            "--calls", str(old_calls), str(new_calls),
            "--json", str(report_path),
        ],
    )
    for line in summary.splitlines():
        if line.strip():
            print("  " + line)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    changes = report.get("changes", [])
    if not changes:
        print("ABI gate: no changes")
        return 0

    adapted_calls = load_declarations(adapters_path, "adapted_calls")
    projected_ids = load_declarations(projections_path, "projected_ids")
    additive = 0
    undeclared = []
    for change in changes:
        ident = change.get("id", "")
        kind = change.get("kind", "")
        klass = change.get("class", "")
        if klass == "additive" or kind == "added":
            additive += 1
            continue
        if ident.startswith("call:"):
            key = ident[len("call:"):]
            declared = key in adapted_calls
            declared_by = "abi/nclr-call-adapters.json adapted_calls"
        else:
            declared = ident in projected_ids
            declared_by = "abi/nclr-payload-projections.json projected_ids"
        if not declared:
            undeclared.append((ident, kind, klass, declared_by))
    print(f"ABI changes: {len(changes)} total, {additive} additive; undeclared breaking: {len(undeclared)}")
    for ident, kind, klass, declared_by in undeclared:
        print(f"  UNDECLARED [{klass}/{kind}] {ident}  (declare in {declared_by})")

    # Persist a compact summary next to the raw upstream report for CI/log consumption.
    (out / "abi-gate.json").write_text(
        json.dumps(
            {
                "old": report.get("old"),
                "new": report.get("new"),
                "verdict": report.get("verdict"),
                "changes": len(changes),
                "additive": additive,
                "undeclared_breaking": [u[0] for u in undeclared],
            },
            ensure_ascii=False,
            indent=2,
        ) + "\n",
        encoding="utf-8",
    )
    if undeclared and not args.report_only:
        print("ABI gate FAILED: add adapters/projections (or rebaseline only when the change is intentionally accepted).")
        return 1
    print("ABI gate OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
