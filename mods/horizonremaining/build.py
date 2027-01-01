#!/usr/bin/env python3
"""Build the 274 remaining standalone Horizon native-mod ports (ABI 1 WASM)."""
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
# Linked members share a group build; providers and consumers must come from
# the same group compilation so [wasm.linked] and crate symbols agree.
LINKED_PROVIDERS = {
    "advancedperipherals": "mainframe",
    "cobblemon_battle_plus": "cobblemon",
    "cobblemon_essentials": "cobblemon",
    "cobblemon_explorer": "cobblemon",
    "cobblemon_league": "cobblemon",
    "litematica_printer": "litematica",
    "pipes": "pluto_lib",
    "stellarsky": "pluto_lib",
    "tconstruct": "pluto_lib",
}


def inventory():
    projects = json.loads((HERE / "origins.json").read_text())["projects"]
    names = [item["id"] for item in projects]
    if len(set(names)) != 274 or len(names) != 274:
        raise ValueError("Expected 274 distinct projects")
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
            or not m.get("license")
            or m.get("license") != item["license"]
        ):
            raise ValueError(f"{mid}: expected unpackaged source with licence metadata")
        expected_dependencies = {LINKED_PROVIDERS[mid]} if mid in LINKED_PROVIDERS else set()
        if set(m.get("dependencies", {})) != expected_dependencies:
            raise ValueError(f"{mid}: unexpected manifest dependency group")
        if item["kind"] != "native-mod" or item["game"] not in {"26.3", "26.4.1"}:
            raise ValueError(mid)
        if not any(next(folder.glob(pat), None) is not None for pat in ("LICENSE*", "COPYING*", "NOTICE*", "NOTICE.md")):
            raise ValueError(f"{mid}: no licence/notice file")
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
        names = set(package.namelist())
        for source in (HERE / mid).iterdir():
            if source.is_file() and source.name.startswith(("LICENSE", "COPYING", "NOTICE")):
                if source.name not in names or package.read(source.name) != source.read_bytes():
                    raise ValueError(f"{mid}: licence/notice mismatch: {source.name}")
        for notice in ("README.md", "icon.png"):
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
    """Copy changed project sources into the isolated build workspace.

    Existing transformed Cargo manifests keep their timestamps so an interrupted
    grouped build can resume incrementally. On a fresh staging tree they are
    copied here and rewritten once below.
    """
    destination.mkdir(parents=True, exist_ok=True)
    shutil.copytree(
        source,
        destination,
        dirs_exist_ok=True,
        ignore=shutil.ignore_patterns(".DS_Store", "target", "mod.wasm"),
    )
    # The grouped cargo-horizon-mod wrapper resolves the SDK pin from each
    # staged Cargo.toml. Some upstream slices only pin the SDK in their native
    # manifest, so add the equivalent wasm pin to the disposable staging copy.
    # Nested helper crates also use a project-relative API path which is rebased
    # onto the prepared engine checkout for this grouped build.
    engine_crates = HERE.parents[2].resolve() / "engine5/crates"
    manifests = [destination / "Cargo.toml"]
    for directory, children, files in os.walk(destination):
        if Path(directory) == destination:
            children[:] = [c for c in children if c != "target"]
        if "Cargo.toml" in files and Path(directory) != destination:
            manifests.append(Path(directory) / "Cargo.toml")
    for manifest in manifests:
        if not manifest.is_file():
            continue
        original = manifest.read_text()
        text = re.sub(
            r'path\s*=\s*"(?:\.\./)+crates/([^"]+)"',
            lambda m: f'path = "{engine_crates}/{m.group(1)}"',
            original,
        )
        if manifest == destination / "Cargo.toml" and "[package]" in text:
            if "[package.metadata.horizon]" not in text:
                text += '\n# NCLR build pin for the grouped WASM build.\n[package.metadata.horizon]\nsdk = "0342a42bd8279d6d5ba4b06ef6f3271b797f5667"\n'
        if text != original:
            manifest.write_text(text)


def build(names, workdir, engine, tool, verifier, run_tests, env):
    workdir.mkdir(parents=True, exist_ok=True)
    for mid in names:
        sync_project(HERE / mid, workdir / mid)
    # Six ports depend on older standalone ports that are already shipped in
    # earlier batches. Keep those path dependencies beside the workspace.
    sync_project(HERE / "vendor_old", workdir / "vendor_old")
    # rquickjs-sys 0.15 bundles a prebuilt wasi-libc archive without PIC.
    # The workspace patches it to this copy whose libc.a was rebuilt with
    # -fPIC; without it Cobblemon fails to link as a shared NCLR WASM module.
    sync_project(HERE / "vendor/rquickjs-sys", workdir / "vendor/rquickjs-sys")
    # zlib-rs 0.6.10 enables its C allocator by default when another crate
    # requests the Rust allocator too. NCLR shared modules have no host C
    # malloc/free/strlen, so the vendored copy uses only rust-allocator.
    sync_project(HERE / "vendor/zlib-rs", workdir / "vendor/zlib-rs")
    for fix_vendor in sorted((HERE / "vendor").glob("fix39-*")):
        if fix_vendor.is_dir():
            sync_project(fix_vendor, workdir / "vendor" / fix_vendor.name)
    # Preserve workspace excludes for vendored nested helper crates.
    shutil.copyfile(HERE / "Cargo.toml", workdir / "Cargo.toml")
    shutil.copyfile(HERE / "Cargo.lock", workdir / "Cargo.lock")
    child_env = dict(env)
    child_env["CARGO_TARGET_DIR"] = str(engine / "target/horizonremaining-suite-test")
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
    group = []

    def add_providers(name):
        provider_name = LINKED_PROVIDERS.get(name)
        if provider_name is None:
            return
        add_providers(provider_name)
        provider = products / f"{provider_name}.hmod"
        if not provider.is_file():
            raise ValueError(f"{name}: missing linked provider package {provider_name}")
        if provider not in group:
            group.append(provider)

    add_providers(mid)
    group.append(package)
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
    if contract["mod_abi"] != 1 or len(contract["imports"]) != 2126 or len(contract["exports"]) != 1052:
        parser.error("expected the prepared ABI 1 baseline with 2126 imports and 1052 callbacks")
    names = inventory()
    if args.output.exists():
        parser.error("use a new output directory")
    env = dict(os.environ)
    env.pop("CARGO_TARGET_DIR", None)
    env["RUSTUP_TOOLCHAIN"] = "1.99.1"
    # rquickjs-sys 0.15 compiles QuickJS C sources without -fPIC for wasm32.
    # NCLR loads mods as PIC shared modules. The cc crate reads the generic
    # CFLAGS variable for this target, so emit PIC for bundled C dependencies.
    env["CFLAGS"] = (env.get("CFLAGS", "") + " -fPIC").strip()
    if not (
        env.get("AR_wasm32_unknown_unknown")
        or env.get("LLVM_AR")
        or shutil.which("llvm-ar")
        or shutil.which("llvm-ar-18")
    ):
        parser.error(
            "wasm32 needs an LLVM archiver: set AR_wasm32_unknown_unknown "
            "(or LLVM_AR) to llvm-ar, or put llvm-ar on PATH"
        )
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
        with tempfile.TemporaryDirectory(dir=engine / "target", prefix="horizonremaining-") as temporary:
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
