#!/usr/bin/env python3
"""Build the standalone 26.3 ports inside a prepared NCLR Horizon tree."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
STD = ROOT / "ios/wasm-std"
# Every delivered package loads on its own. Integration behaviour that needs a
# companion mod is documented in the batch README and the project sources.
LINKED_PROVIDERS = {}


def inventory():
    projects = json.loads((HERE / "origins.json").read_text())["projects"]
    names = [item["id"] for item in projects]
    if len(set(names)) != 100 or len(names) != 100:
        raise ValueError("Expected 100 distinct projects")
    for item in projects:
        mid = item["id"]
        if not re.fullmatch("[a-z0-9_]{1,64}", mid):
            raise ValueError(mid)
        folder = HERE / mid
        m = tomllib.loads((folder / "horizon-mod.toml").read_text())
        if (m["id"], m["version"], m["side"]) != (
            mid,
            item["version"],
            item["side"],
        ):
            raise ValueError(f"{mid}: source manifest differs from inventory")
        if (
            "native" in m
            or "wasm" in m
            or not (folder / "LICENSE").is_file()
            or m.get("license") != item["license"]
        ):
            raise ValueError(f"{mid}: expected unpackaged source with licence")
        expected_dependencies = (
            {LINKED_PROVIDERS[mid]} if mid in LINKED_PROVIDERS else set()
        )
        if set(m.get("dependencies", {})) != expected_dependencies:
            raise ValueError(f"{mid}: unexpected manifest dependency group")
        if item["kind"] != "native-mod" or item["game"] not in {"26.3", "26.4.1"}:
            raise ValueError(mid)
    return names


def validate(file, mid):
    with ZipFile(file) as package:
        m = tomllib.loads(package.read("horizon-mod.toml").decode())
        member = package.read("mod.wasm")
        original = tomllib.loads(
            (HERE / mid / "horizon-mod.toml").read_text()
        )
        if any(m.get(k) != v for k, v in original.items()):
            raise ValueError(f"{mid}: manifest changed during packaging")
        if package.read("LICENSE") != (HERE / mid / "LICENSE").read_bytes():
            raise ValueError(f"{mid}: license mismatch")
        for notice in (
            "LICENSE-NOTICE.md",
            "NOTICE",
            "NOTICE.md",
            "README.md",
            "icon.png",
        ):
            source = HERE / mid / notice
            if source.is_file() and package.read(notice) != source.read_bytes():
                raise ValueError(f"{mid}: {notice} mismatch")
        linked = m["wasm"].get("linked", {})
        expected_link = {LINKED_PROVIDERS[mid]} if mid in LINKED_PROVIDERS else set()
        if m["id"] != mid or "native" in m or set(linked) != expected_link:
            raise ValueError(f"{mid}: unexpected WASM linkage")
        for dependency in linked.values():
            if not re.fullmatch("[0-9a-f]{128}", dependency):
                raise ValueError(f"{mid}: invalid linked dependency hash")
        if (
            not member.startswith(b"\0asm")
            or hashlib.sha512(member).hexdigest() != m["wasm"]["sha512"]
        ):
            raise ValueError(f"{mid}: corrupt member")
        names = set(package.namelist())
        for name in ("data", "assets"):
            source = HERE / mid / name
            if not source.is_dir():
                continue
            for p in source.rglob("*"):
                if p.is_file() and p.name != ".DS_Store":
                    entry = p.relative_to(HERE / mid).as_posix()
                    if entry not in names or package.read(entry) != p.read_bytes():
                        raise ValueError(f"{mid}: modified or missing {entry}")
        for entry in names:
            if entry.startswith(("data/", "assets/")) and not entry.endswith("/"):
                if not (HERE / mid / entry).is_file():
                    raise ValueError(f"{mid}: unexpected packaged resource {entry}")


def sync_project(source, destination):
    if destination.exists():
        for child in destination.iterdir():
            if child.name == "target":
                continue
            if child.is_dir():
                shutil.rmtree(child)
            else:
                child.unlink()
    shutil.copytree(
        source,
        destination,
        dirs_exist_ok=True,
        ignore=shutil.ignore_patterns(".DS_Store", "target"),
    )


def build(names, workdir, engine, tool, verifier, run_tests, env):
    for mid in names:
        sync_project(HERE / mid, workdir / mid)
    (workdir / "Cargo.toml").write_text(
        '[workspace]\nresolver = "3"\nmembers = '
        + json.dumps(names)
        + "\n"
    )
    shutil.copyfile(HERE / "Cargo.lock", workdir / "Cargo.lock")
    child_env = dict(env)
    child_env["CARGO_TARGET_DIR"] = str(engine / "target/horizon100-suite-test")
    if run_tests:
        subprocess.run(
            [
                "cargo",
                "+1.99.1",
                "test",
                "--locked",
                "--workspace",
                "--lib",
                "--",
                "--test-threads=1",
            ],
            cwd=workdir,
            env=child_env,
            check=True,
        )
    child_env.pop("CARGO_TARGET_DIR", None)
    cmd = [str(tool.resolve()), "horizon-mod", "build", "--wasm"]
    for name in names[1:]:
        cmd.extend(["--with", str(workdir / name)])
    subprocess.run(cmd, cwd=workdir / names[0], check=True, env=child_env)
    return workdir / names[0] / "target/horizon-mod"


def verify_package(package, mid, products, verifier, env):
    validate(package, mid)
    group = [package]
    if mid in LINKED_PROVIDERS:
        provider = products / f"{LINKED_PROVIDERS[mid]}.hmod"
        if not provider.is_file():
            raise ValueError(f"{mid}: missing linked provider package")
        group.insert(0, provider)
    subprocess.run(
        [str(verifier.resolve()), str(STD), "--load-only", *map(str, group)],
        check=True,
        env=env,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--tool", type=Path, required=True)
    parser.add_argument("--verifier", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--test", action="store_true", help="also run Rust unit tests")
    parser.add_argument(
        "--staging",
        type=Path,
        help="reuse this isolated staging directory instead of a fresh temporary one",
    )
    args = parser.parse_args()
    engine = args.engine.resolve()
    contract = json.loads((engine / "abi/nclr-wire-contract.json").read_text())
    if contract["mod_abi"] != 1 or [
        r["method"] for r in contract["imports"][2116:2118]
    ] != ["unix_millis", "utc_offset_at"]:
        parser.error("prepare this branch with scripts/prepare-horizon.sh first")
    names = inventory()
    if args.output.exists():
        parser.error("use a new output directory")
    env = dict(os.environ)
    env.pop("CARGO_TARGET_DIR", None)
    env["RUSTUP_TOOLCHAIN"] = "1.99.1"
    env.setdefault("RAYON_NUM_THREADS", "3")
    env.setdefault("CARGO_BUILD_JOBS", "2")
    verified = []
    if args.staging:
        staging = args.staging.resolve()
        if not str(staging).startswith(str(engine / "target") + os.sep):
            parser.error("--staging must be an isolated path under the engine target")
        staging.mkdir(parents=True, exist_ok=True)
        products = build(names, staging, engine, args.tool, args.verifier, args.test, env)
        verified.append((products, staging))
    else:
        (engine / "target").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=engine / "target", prefix="horizon100-") as temporary:
            products = build(
                names, Path(temporary), engine, args.tool, args.verifier, args.test, env
            )
            verified.append((products, Path(temporary)))
            args.output.mkdir(parents=True)
            for mid in names:
                package = products / f"{mid}.hmod"
                verify_package(package, mid, products, args.verifier, env)
                shutil.copy2(package, args.output / package.name)
    if args.staging:
        # Validate and register only after the reusable build has returned.
        args.output.mkdir(parents=True)
        for mid in names:
            package = products / f"{mid}.hmod"
            verify_package(package, mid, products, args.verifier, env)
            shutil.copy2(package, args.output / package.name)
    print(f"Built and verified {len(names)} standalone packages in {args.output}")


if __name__ == "__main__":
    main()
