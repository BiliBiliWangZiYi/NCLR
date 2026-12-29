"""Materialize the pinned engine and synchronize only owned, unmodified overlays."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from build_cache import CACHE, ROOT, key, lock, read_json, replace, save, sha

STATE = ".nclr-prepared.json"


def files(root, prepared=False):
    if not root.is_dir() or root.is_symlink():
        raise SystemExit(f"Invalid source directory: {root}")
    for folder, dirs, names in os.walk(root, onerror=raise_error):
        dirs[:] = sorted(d for d in dirs if d != ".git" and
                         not (d == "target" and (not prepared or Path(folder) == root)))
        for name in dirs:
            if (Path(folder) / name).is_symlink():
                raise SystemExit(f"Unexpected directory link in {folder}: {name}")
        for name in sorted(names):
            path = Path(folder) / name
            if path.is_symlink() and (not prepared or not path.resolve().is_relative_to(root)):
                raise SystemExit(f"Unexpected source symlink: {path}")
            if name != ".DS_Store" and not name.startswith("._"):
                yield path.relative_to(root)


def raise_error(error):
    raise error


def tree_hash(root):
    # Cargo owns the workspace lockfile. It is separately hashed before library reuse.
    entries = {}
    for name in files(root, prepared=True):
        if str(name) in (STATE, "Cargo.lock"):
            continue
        path = root / name
        entries[str(name)] = "link:" + os.readlink(path) if path.is_symlink() else sha(path)
    return key(entries)


def recipe(args):
    parts = sorted((ROOT / "vendor").glob(f"horizon-{args.pin[:8]}.tar.gz.??"))
    patches = [ROOT / "patches" / (name + ".patch") for name in args.overlays]
    if not parts or len(patches) != len(set(patches)):
        raise SystemExit("Missing vendor archive or repeated overlay")
    inputs = parts + patches + [ROOT / "scripts/prepare-horizon.sh", Path(__file__).resolve(),
                                ROOT / "scripts/brand-client.py", ROOT / "ios/icons/NCLRMark.png"]
    return parts, patches, key([args.pin, args.crates, [(str(p.relative_to(ROOT)), sha(p)) for p in inputs]])


def sources(crates):
    data = {}

    def directory(src, dest):
        parent = ROOT / src
        for name in files(parent):
            data[str(Path(dest) / name)] = (parent / name).read_bytes()

    for crate in ["horizon-ios", *crates]:
        directory("port/" + crate, "crates/" + crate)
        manifest = f"crates/{crate}/Cargo.toml"
        lines = data[manifest].decode().splitlines()
        data[manifest] = ("\n".join(s for s in lines if s.strip() != "[workspace]").rstrip() + "\n").encode()
    directory("port/winit", "third_party/winit")
    client = "crates/horizon-client/src/"
    protocol = "crates/horizon-protocol/"
    remote = client + "game/network/remote/"
    directory("port/hzr-legacy/protocol", protocol + "src/adapter/pre_config")
    directory("port/hzr-legacy/client", client + "multiversion")
    data[protocol + "examples/nclr_acceptance.rs"] = (ROOT / "tools/multiversion/acceptance.rs").read_bytes()
    data[remote + "nclr_live_tests.rs"] = (ROOT / "tools/multiversion/game.rs").read_bytes()
    data[remote + "fabric_item_tests.rs"] = (ROOT / "tools/fabric/game.rs").read_bytes()
    fabric = ROOT / "port/hzr-fabric"
    for name in ("wire-1.21.1.txt registry.rs assets.rs behavior.rs inheritance.rs layouts.rs "
                 "local_states.rs nested.rs vanilla-states-1.21.1.txt states.rs screens.rs state_decl.rs "
                 "mod_protocol.rs mod_protocol_tests.rs adapt.rs runtime.rs semantic.rs").split():
        data[client + "fabric_items/" + name] = (fabric / name).read_bytes()
    directory("port/hzr-fabric/runtime", client + "fabric_items/runtime")
    data[client + "fabric_items.rs"] = (fabric / "mod.rs").read_bytes()
    data[client + "polymer.rs"] = (fabric / "polymer.rs").read_bytes()
    data[remote + "fabric_runtime.rs"] = (fabric / "game_runtime.rs").read_bytes()
    render = "crates/horizon-client-render/src/"
    directory("port/menu-background", render + "gfx/panorama")
    directory("assets/bedrock-touch", render + "touch/assets")
    for folder in ("controller", "ui"):
        directory("assets/controlify/" + folder, render + "controlify_assets/" + folder)
    return data


def workspace(root, crates):
    path = root / "Cargo.toml"
    text = path.read_text()
    for member in ["crates/horizon-ios", *("crates/" + c for c in crates), "nclrf/engine-api"]:
        marker = f'"{member}"'
        if marker not in text:
            text = text.replace("members = [", "members = [\n    " + marker + ",", 1)
    patch = '[patch.crates-io]'
    winit = 'winit = { path = "third_party/winit" }'
    if patch not in text:
        text = text.rstrip() + "\n\n" + patch + "\n" + winit + "\n"
    elif winit not in text:
        text = text.replace(patch, patch + "\n" + winit, 1)
    path.write_text(text)


def content_hashes(data):
    return {name: hashlib.sha256(content).hexdigest() for name, content in data.items()}


def synchronize(root, data, previous):
    # Only remove files owned by the previous overlay and still byte-identical.
    removed = previous.keys() - data.keys()
    for name in removed:
        if not name.startswith(("crates/", "third_party/winit/")) or ".." in Path(name).parts:
            raise SystemExit(f"Invalid overlay path: {name}")
        if sha(root / name) != previous[name]:
            raise SystemExit(f"Changed overlay in prepared tree: {name}")
    hashes = content_hashes(data)
    for name in removed:
        (root / name).unlink()
    changed = 0
    for name, digest in hashes.items():
        if previous.get(name) != digest:
            replace(root / name, data[name])
            changed += 1
    print(f"Horizon overlays: {changed} written, {len(removed)} removed", flush=True)
    return hashes


def check_abi(root):
    subprocess.run([sys.executable, ROOT / "scripts/check-media-abi.py", root], check=True)
    subprocess.run([sys.executable, ROOT / "scripts/check-voice-contract.py", root], check=True)


def write_state(root, base, hashes):
    state = {"base": base, "tree": tree_hash(root), "files": hashes, "inventory": key(hashes)}
    save(root / STATE, state)
    return state


def prepare(root, args, parts, patches, base):
    saved = read_json(root / STATE)
    if root.exists() and any(root.iterdir()):
        if (saved.get("base") != base or not isinstance(saved.get("files"), dict)
                or saved.get("inventory") != key(saved["files"]) or saved.get("tree") != tree_hash(root)):
            raise SystemExit(f"Unmanaged, modified or outdated engine at {root}. "
                             "Preserved existing files. Use a fresh HORIZON_DIR with the same CARGO_TARGET_DIR.")
        data = sources(args.crates)
        hashes = synchronize(root, data, saved["files"])
        check_abi(root)
        return saved if hashes == saved["files"] else write_state(root, base, hashes)
    # Failures only affect this staging tree. A new recipe gets a new default directory.
    with tempfile.TemporaryDirectory(dir=root.parent, prefix=".prepare-") as tmp:
        dest = Path(tmp).resolve()
        subprocess.run(["bash", "-o", "pipefail", "-c",
                        'cat "$@" | tar -xzf - --strip-components=1', "extract", *parts],
                       cwd=dest, check=True)
        data = sources(args.crates)
        early = {k: v for k, v in data.items()
                 if k.startswith(("crates/horizon-ios/", "crates/nclr-voice/", "crates/hzr-", "third_party/winit/"))}
        hashes = synchronize(dest, early, {})
        workspace(dest, args.crates)
        for patch in patches:
            subprocess.run(["git", "apply", "--unidiff-zero", patch], cwd=dest, check=True,
                           env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(dest.parent)))
        subprocess.run([sys.executable, ROOT / "scripts/brand-client.py", dest], check=True)
        hashes = synchronize(dest, data, hashes)
        check_abi(dest)
        state = write_state(dest, base, hashes)
        os.replace(dest, root)
        return state


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pin", required=True)
    parser.add_argument("--crates", nargs="+", required=True)
    parser.add_argument("--overlays", nargs="+", required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--list", action="store_true")
    mode.add_argument("--compare", action="store_true")
    mode.add_argument("--path", action="store_true")
    mode.add_argument("--launcher", action="store_true")
    mode.add_argument("--engine", action="store_true")
    args = parser.parse_args()
    if args.list:
        print(json.dumps({"overlays": args.overlays, "crates": args.crates}))
        return
    parts, patches, base = recipe(args)
    custom = os.getenv("HORIZON_DIR")
    root = Path(custom or CACHE / ("horizon-" + base[:16])).resolve()
    if args.path:
        print(root)
        return
    if args.compare:
        # Legacy trees have no receipt. Compare a clean reference without writing
        # to the user's engine, its Cargo.lock, or its target directory.
        if not custom or not (root / "crates/horizon-core").is_dir():
            raise SystemExit("A prepared HORIZON_DIR is required")
        with tempfile.TemporaryDirectory(prefix="nclr-reference-") as tmp:
            reference = prepare(Path(tmp).resolve() / "source", args, parts, patches, base)
            if tree_hash(root) != reference["tree"]:
                raise SystemExit("Prebuilt engine tree differs from current source. Use a fresh HORIZON_DIR.")
        print("Verified external engine source against clean Horizon and ordered overlays")
        return
    target = Path(os.getenv("CARGO_TARGET_DIR") or (root / "target" if custom else CACHE / "cargo-target")).resolve()
    with lock(root.parent / ("." + root.name + ".nclr.lock")):
        state = prepare(root, args, parts, patches, base)
        print(f"prepared {root} at {args.pin}", flush=True)
        if args.launcher or args.engine:
            from build_engine import build
            with lock(target / ".nclr-build.lock"):
                def check_inputs():
                    if recipe(args)[2] != base or content_hashes(sources(args.crates)) != state["files"]:
                        raise SystemExit("Engine inputs changed during the build. Please run again.")

                build(root, target, state, args.launcher, check_inputs)


if __name__ == "__main__":
    main()
