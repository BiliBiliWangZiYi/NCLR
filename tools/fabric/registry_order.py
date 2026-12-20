"""Build a small independent Fabric fixture and verify two different ID orders."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import zipfile
import zlib

HERE = Path(__file__).resolve().parent

GAUGE = {
    f"level={level},powered={power},facing={direction}": turn
    for direction, turn in (("west", 270), ("south", 180), ("east", 90), ("north", 0))
    for level in (2, 0, 1) for power in ("false", "true")
}
STATES = ["plaincargo:amber", "plaincargo:zinc",
          *(f"plaincargo:gauge[{selector}]" for selector in GAUGE),
          *(f"plaincargo:sensor[lit={lit},powered={power}]"
            for lit in ("true", "false") for power in ("false", "true"))]


def check_models(output):
    # Check both snapshots against the Java fixture's model selectors. A
    # correct property tuple alone does not prove the baker used that tuple.
    seen = Counter()
    for line in output.splitlines():
        match = re.search(r"STATE (\d+) plaincargo:(\w+) (.*?) model=plaincargo:block/(\w+) rotation=\[0, (\d+), 0\]", line)
        if not match:
            continue
        _, block, props, model, turn = match.groups()
        if block != model:
            raise RuntimeError(f"wrong model for state: {line}")
        pairs = re.findall(r'\("(\w+)", "(\w+)"\)', props)
        seen[block, tuple(sorted(pairs)), int(turn)] += 1
    expected = Counter()
    for spec in STATES:
        name, _, selector = spec.removeprefix("plaincargo:").partition("[")
        selector = selector.removesuffix("]")
        pairs = tuple(sorted(re.findall(r"(\w+)=(\w+)", selector)))
        expected[name, pairs, GAUGE.get(selector, 0) // 90] += 2
        if name == "sensor" and "true" in selector:
            expected[name, pairs, 1] += 2
    if expected != seen:
        raise RuntimeError(f"model mismatch: missing {expected-seen}, extra {seen-expected}")


def tile(color):
    """One solid 16x16 RGB texture per test model."""
    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data)))

    header = struct.pack(">IIBBBBB", 16, 16, 8, 2, 0, 0, 0)
    pixels = (b"\x00" + bytes(color) * 16) * 16
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def fixture(source, root):
    for name in ("fabric.jar", "server.jar", "versions", "libraries", ".fabric"):
        if (source / name).exists():
            (root / name).symlink_to(source / name)
    mods = root / "mods"
    mods.mkdir()
    api, = (source / "mods").glob("fabric-api-*.jar")
    (mods / api.name).symlink_to(api)
    jars = [source / "versions/26.3/server-26.3.jar", *(source / "libraries").rglob("*.jar")]
    subprocess.run(["javac", "-proc:none", "-cp", os.pathsep.join(map(str, jars)),
                    "-d", root, HERE / "fixtures/PlainCargo.java"], check=True)
    with zipfile.ZipFile(mods / "plaincargo.jar", "w", zipfile.ZIP_DEFLATED) as jar:
        for path in sorted((root / "lab").glob("PlainCargo*.class")):
            jar.write(path, path.relative_to(root))
        jar.writestr("fabric.mod.json", json.dumps({
            "schemaVersion": 1, "id": "plaincargo", "version": "1.0.0", "name": "Plain Cargo",
            "entrypoints": {"main": ["lab.PlainCargo"]},
        }))
        for name, kind, color in (
            ("parcel", "item", (67, 170, 139)), ("ticket", "item", (35, 88, 213)),
            ("zinc", "block", (95, 131, 143)), ("amber", "block", (255, 150, 27)),
            ("gauge", "block", (218, 36, 70)), ("sensor", "block", (96, 240, 132)),
        ):
            prefix = "assets/plaincargo"
            path = f"{kind}/{name}"
            full = f"plaincargo:{path}"
            jar.writestr(f"{prefix}/items/{name}.json", json.dumps({
                "model": {"type": "minecraft:model", "model": full},
            }))
            if kind == "block":
                definition = {"variants": {"": {"model": full}}}
                if name == "gauge":
                    # Every level draws the same model while switched off.
                    variants = {}
                    for key, turn in GAUGE.items():
                        selector = key.split(",", 1)[1] if "powered=false" in key else key
                        variants[selector] = {"model": full, "y": turn}
                    definition = {"variants": variants}
                elif name == "sensor":
                    definition = {"multipart": [
                        {"apply": {"model": full}},
                        {"when": {"OR": [{"lit": True}, {"powered": "true"}]},
                         "apply": {"model": full, "y": 90}},
                    ]}
                jar.writestr(f"{prefix}/blockstates/{name}.json", json.dumps(definition))
                model = {"parent": "minecraft:block/cube_all", "textures": {"all": full}}
            else:
                model = {"parent": "minecraft:item/generated", "textures": {"layer0": full}}
            jar.writestr(f"{prefix}/models/{path}.json", json.dumps(model))
            jar.writestr(f"{prefix}/textures/{path}.png", tile(color))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("server", "assets", "client", "work"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--port", type=int, default=34978)
    parser.add_argument("--accept-eula", action="store_true", required=True,
                        help="only if you accept https://aka.ms/MinecraftEULA")
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    observed = []
    with tempfile.TemporaryDirectory(dir=args.work.resolve()) as directory:
        root = Path(directory)
        fixture(args.server.resolve(), root)
        for order in ("forward", "reverse"):
            result = subprocess.run([
                sys.executable, HERE / "loopback.py", "--server", root, "--assets", args.assets,
                "--client", args.client, "--work", args.work, "--port", str(args.port),
                "--accept-eula", "--registry", "plaincargo:ticket", "plaincargo:parcel",
                "plaincargo:zinc", "--jar", "plaincargo.jar", "--component", "plaincargo:miles=5791",
                "--component", "plaincargo:loaded=true",
                *(arg for state in STATES for arg in ("--state", state)),
            ], env={**os.environ, "NCLR_TEST_ORDER": order}, stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT, text=True)
            print(result.stdout, flush=True)
            result.check_returncode()
            check_models(result.stdout)
            match = re.search(r"PlainCargo ticket=(\d+) zinc=(\d+) miles=(\d+)", result.stdout)
            if not match or f"COMPONENT plaincargo:miles ID {match[3]}" not in result.stdout:
                raise RuntimeError("client and server component IDs did not match")
            observed.append(match.groups())
    if any(a == b for a, b in zip(*observed)):
        raise RuntimeError(f"fixture did not reorder every table: {observed}")
    print("PASS one Fabric JAR, two registration orders (ticket, zinc, miles)", observed)


if __name__ == "__main__":
    main()
