"""Build a small independent Fabric fixture and verify two different ID orders."""
import argparse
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
        jar.write(root / "lab/PlainCargo.class", "lab/PlainCargo.class")
        jar.writestr("fabric.mod.json", json.dumps({
            "schemaVersion": 1, "id": "plaincargo", "version": "1.0.0", "name": "Plain Cargo",
            "entrypoints": {"main": ["lab.PlainCargo"]},
        }))
        for name, kind, color in (
            ("parcel", "item", (67, 170, 139)), ("ticket", "item", (35, 88, 213)),
            ("zinc", "block", (95, 131, 143)), ("amber", "block", (255, 150, 27)),
        ):
            prefix = "assets/plaincargo"
            path = f"{kind}/{name}"
            full = f"plaincargo:{path}"
            jar.writestr(f"{prefix}/items/{name}.json", json.dumps({
                "model": {"type": "minecraft:model", "model": full},
            }))
            if kind == "block":
                jar.writestr(f"{prefix}/blockstates/{name}.json",
                             json.dumps({"variants": {"": {"model": full}}}))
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
            ], env={**os.environ, "NCLR_TEST_ORDER": order}, stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT, text=True)
            print(result.stdout, flush=True)
            result.check_returncode()
            match = re.search(r"PlainCargo ticket=(\d+) zinc=(\d+) miles=(\d+)", result.stdout)
            if not match or f"COMPONENT plaincargo:miles ID {match[3]}" not in result.stdout:
                raise RuntimeError("client and server component IDs did not match")
            observed.append(match.groups())
    if any(a == b for a, b in zip(*observed)):
        raise RuntimeError(f"fixture did not reorder every table: {observed}")
    print("PASS one Fabric JAR, two registration orders (ticket, zinc, miles)", observed)


if __name__ == "__main__":
    main()
