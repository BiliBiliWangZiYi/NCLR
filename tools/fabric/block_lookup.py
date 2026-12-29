"""Compile the BlockApiLookup fixture and check a real Fabric connection."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

from registry_order import HERE, tile

STUB = """package net.minecraft.client.player;
public class LocalPlayer {
    public net.minecraft.world.level.Level level() { return null; }
}
"""


def compile_fixture(source, root):
    compile_dir = root / "compile"
    compile_dir.mkdir()
    server_jar = source / "versions/26.3/server-26.3.jar"
    if not server_jar.is_file():
        with zipfile.ZipFile(source / "server.jar") as archive:
            server_jar = compile_dir / "server-26.3.jar"
            server_jar.write_bytes(archive.read("META-INF/versions/26.3/server-26.3.jar"))
    libs = list((source / "libraries").rglob("*.jar")) if (source / "libraries").is_dir() else []
    with zipfile.ZipFile(source / "server.jar") as archive:
        for name in archive.namelist():
            if name.startswith("META-INF/libraries/") and name.endswith(".jar"):
                out = compile_dir / "libs" / Path(name).name
                out.parent.mkdir(parents=True, exist_ok=True)
                out.write_bytes(archive.read(name))
                libs.append(out)
    api_jar, = (source / "mods").glob("fabric-api-*.jar")
    api_dir = compile_dir / "api"
    api_dir.mkdir()
    with zipfile.ZipFile(api_jar) as archive:
        for name in archive.namelist():
            if name.startswith("META-INF/jars/") and name.endswith(".jar"):
                (api_dir / Path(name).name).write_bytes(archive.read(name))
    api_jars = list(api_dir.glob("*.jar"))
    stub_src = compile_dir / "stub/net/minecraft/client/player/LocalPlayer.java"
    stub_src.parent.mkdir(parents=True)
    stub_src.write_text(STUB)
    stub_classes = compile_dir / "stubclasses"
    stub_classes.mkdir()
    base_cp = [str(server_jar), *map(str, libs)]
    subprocess.run(["javac", "-proc:none", "-cp", os.pathsep.join(base_cp),
                    "-d", str(stub_classes), str(stub_src)], check=True)
    classes = compile_dir / "classes"
    classes.mkdir()
    cp = [str(stub_classes), *base_cp, *map(str, api_jars)]
    subprocess.run(["javac", "-proc:none", "-cp", os.pathsep.join(cp), "-d", str(classes),
                    HERE / "fixtures/BlockLookupProbe.java",
                    HERE / "fixtures/BlockLookupClient.java"], check=True)
    mods = root / "mods"
    mods.mkdir()
    (mods / api_jar.name).symlink_to(api_jar)
    with zipfile.ZipFile(mods / "blocklookup.jar", "w", zipfile.ZIP_DEFLATED) as jar:
        for path in sorted(classes.rglob("*.class")):
            jar.write(path, path.relative_to(classes))
        jar.writestr("fabric.mod.json", json.dumps({
            "schemaVersion": 1, "id": "blocklookup", "version": "1.0.0",
            "name": "Block Lookup Probe",
            "entrypoints": {"main": ["lab.BlockLookupProbe"],
                            "client": ["lab.BlockLookupClient"]},
        }))
        prefix = "assets/blocklookup"
        jar.writestr(f"{prefix}/blockstates/probe.json", json.dumps({
            "variants": {"": {"model": "blocklookup:block/probe"}}}))
        jar.writestr(f"{prefix}/models/block/probe.json", json.dumps({
            "parent": "minecraft:block/cube_all",
            "textures": {"all": "blocklookup:block/probe"}}))
        jar.writestr(f"{prefix}/textures/block/probe.png", tile((84, 202, 158)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("server", "assets", "client", "work"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--port", type=int, default=34978)
    parser.add_argument("--accept-eula", action="store_true", required=True,
                        help="only if you accept https://aka.ms/MinecraftEULA")
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.work.resolve()) as directory:
        root = Path(directory)
        for name in ("fabric.jar", "server.jar", "versions", "libraries", ".fabric"):
            if (args.server / name).exists():
                (root / name).symlink_to(args.server.resolve() / name)
        compile_fixture(args.server.resolve(), root)
        result = subprocess.run([
            sys.executable, HERE / "loopback.py", "--server", root, "--assets", args.assets,
            "--client", args.client, "--work", args.work, "--port", str(args.port),
            "--accept-eula", "--block-lookup",
        ], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(result.stdout, flush=True)
        result.check_returncode()
        assert "PASS live client BlockApiLookup" in result.stdout


if __name__ == "__main__":
    main()
