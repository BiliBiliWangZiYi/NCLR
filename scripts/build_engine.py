"""Reuse a library only with a receipt from a successful build of these exact inputs."""
import os
from pathlib import Path
import subprocess

from build_cache import ROOT, apple_tools, key, output, read_json, save, sha
from prepare_horizon import tree_hash

TOOLCHAIN = "+1.99.1"
VERIFY = ["--profile", "fast", "-p", "horizon-mod-wasm", "--features", "release-verifier",
          "--bin", "nclr-wasm-verify"]


def settings(root):
    prefixes = ("CARGO_PROFILE_", "CARGO_TARGET_", "CARGO_BUILD_", "CARGO_ENCODED_",
                "RUST", "CFLAGS", "CXXFLAGS", "CC_", "CXX_", "AR_", "BINDGEN_")
    names = ("CC", "CXX", "AR", "LDFLAGS", "MACOSX_DEPLOYMENT_TARGET", "IPHONEOS_DEPLOYMENT_TARGET",
             "SDKROOT", "DEVELOPER_DIR", "TOOLCHAINS", "NCLR_MOD_ABI", "PATH")
    # Keep purely scheduling/path overrides out of the code generation identity.
    env = {k: v for k, v in os.environ.items() if (k.startswith(prefixes) or k in names)
           and k not in ("CARGO_TARGET_DIR", "CARGO_BUILD_JOBS", "RUST_LOG", "RUST_BACKTRACE")}
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    configs = [folder / ".cargo" for folder in (root, *root.parents)] + [home]
    return key([str(root), sha(Path(__file__)), output("rustc", TOOLCHAIN, "-vV"),
                output("cargo", TOOLCHAIN, "-V"), apple_tools(os.environ["SDK_NAME"]), env,
                [(str(p), sha(p)) for d in configs for p in (d / "config", d / "config.toml") if p.is_file()]])


def receipt(path):
    return path.with_name(path.name + ".nclr.json")


def identity(root, state, config, args):
    lockfile = root / "Cargo.lock"
    return {"schema": 1, "base": state["base"], "source": state["tree"], "settings": config,
            "lock": sha(lockfile) if lockfile.is_file() else None, "args": args}


def matches(path, inputs):
    record = read_json(receipt(path))
    return (record.get("inputs") == inputs and path.is_file() and path.stat().st_size > 0
            and record.get("sha256") == sha(path))


def build(root, target, state, launcher, check_inputs):
    env = dict(os.environ, HORIZON_DIR=str(root), CARGO_TARGET_DIR=str(target))
    triple = env["RUST_TARGET"]
    config = settings(root)

    def library(profile):
        return (target / triple / profile / "libhorizon_ios.a",
                ["-p", "horizon-ios", "--target", triple, "--profile", profile])

    def ensure(path, args):
        inputs = identity(root, state, config, args)
        if matches(path, inputs):
            print(f"Reusing verified {path}", flush=True)
            return
        previous = read_json(receipt(path))
        print(f"Checking/building {path.name} with Cargo ({args})", flush=True)
        subprocess.run(["cargo", TOOLCHAIN, "build", *args], cwd=root, env=env, check=True)
        if not path.is_file() or path.stat().st_size == 0 or tree_hash(root) != state["tree"]:
            raise SystemExit(f"Missing output or sources changed during build: {path}")
        # The first Cargo resolution may add the overlay crates to Cargo.lock.
        digest = sha(path)
        if previous.get("inputs") == inputs and previous.get("sha256") != digest:
            # An externally modified library might also have corrupted Cargo's hard link.
            # Do not give it a new identity after a Cargo no-op.
            raise SystemExit(f"Invalid cached output: {path}. Use another CARGO_TARGET_DIR.")
        save(receipt(path), {"inputs": identity(root, state, config, args), "sha256": digest})

    profile = env["PROFILE"]
    if env.get("NCLR_PREFER_RELEASE") == "1" and profile == "fast":
        release, args = library("release")
        if matches(release, identity(root, state, config, args)):
            profile = "release"
    path, args = library(profile)
    ensure(path, args)
    if not launcher:
        check_inputs()
        return
    verifier = target / "fast/nclr-wasm-verify"
    ensure(verifier, VERIFY)
    if not (ROOT / "fixtures/wasm-smoke/wasm_smoke.hmod").is_file():
        ensure(target / "fast/cargo-horizon-mod", ["--profile", "fast", "-p", "cargo-horizon-mod"])
    check_inputs()
    if not matches(path, identity(root, state, config, args)) or not matches(
            verifier, identity(root, state, config, VERIFY)):
        raise SystemExit("Engine or verifier changed before packaging. Re-run the build.")
    env.update(PROFILE=profile, NCLR_USE_PREBUILT_WASM_VERIFIER="1",
               NCLR_EXPECTED_ENGINE=read_json(receipt(path))["sha256"],
               NCLR_EXPECTED_VERIFIER=read_json(receipt(verifier))["sha256"])
    subprocess.run(["bash", ROOT / "scripts/build-launcher.sh", "--package-prepared"],
                   cwd=ROOT, env=env, check=True)
