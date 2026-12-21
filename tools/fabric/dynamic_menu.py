"""Compile an unrelated dynamic menu fixture and check a real Fabric connection."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

from registry_order import HERE, tile

# Compile-only signature for the access-widened MenuScreens method. No
# Minecraft classes or libraries are copied into the test mod.
SCREENS = """
package net.minecraft.client.gui.screens;
import net.minecraft.world.inventory.*;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.network.chat.Component;
public final class MenuScreens {
    public interface ScreenConstructor<T extends AbstractContainerMenu, U extends Screen> {
        U create(T menu, Inventory inv, Component title);
    }
    public static native <T extends AbstractContainerMenu, U extends Screen>
        void register(MenuType<T> type, ScreenConstructor<T,U> constructor);
}
"""


def fixture(source, client_jar, root):
    for name in ("fabric.jar", "server.jar", "versions", "libraries", ".fabric"):
        if (source / name).exists():
            (root / name).symlink_to(source / name)
    mods = root / "mods"
    mods.mkdir()
    api, = (source / "mods").glob("fabric-api-*.jar")
    (mods / api.name).symlink_to(api)
    with zipfile.ZipFile(api) as archive:
        menu, = (name for name in archive.namelist() if re.fullmatch(
            r"META-INF/jars/fabric-menu-api-v1-[^/]+\.jar", name))
        (root / "menu.jar").write_bytes(archive.read(menu))
    (root / "MenuScreens.java").write_text(SCREENS)
    jars = [client_jar, root / "menu.jar", *(source / "libraries").rglob("*.jar")]
    subprocess.run(["javac", "-proc:none", "-cp", os.pathsep.join(map(str, jars)),
                    "-d", root, root / "MenuScreens.java", HERE / "fixtures/ParcelDesk.java",
                    HERE / "fixtures/ParcelClient.java"], check=True)
    with zipfile.ZipFile(mods / "parceldesk.jar", "w", zipfile.ZIP_DEFLATED) as jar:
        for path in sorted((root / "lab").glob("Parcel*.class")):
            jar.write(path, path.relative_to(root))
        jar.writestr("fabric.mod.json", json.dumps({
            "schemaVersion": 1, "id": "parceldesk", "version": "1.0.0", "name": "Parcel Desk",
            "entrypoints": {"main": ["lab.ParcelDesk"], "client": ["lab.ParcelClient"]},
        }))
        for name, kind, color in (
            ("postage", "item", (84, 202, 158)), ("receipt", "item", (212, 125, 14)),
            ("counter", "block", (155, 178, 195)),
        ):
            prefix = "assets/parceldesk"
            path = f"{kind}/{name}"
            full = f"parceldesk:{path}"
            if kind == "block":
                jar.writestr(f"{prefix}/blockstates/{name}.json", json.dumps(
                    {"variants": {"": {"model": full}}}))
                model = {"parent": "minecraft:block/cube_all", "textures": {"all": full}}
            else:
                jar.writestr(f"{prefix}/items/{name}.json", json.dumps(
                    {"model": {"type": "minecraft:model", "model": full}}))
                model = {"parent": "minecraft:item/generated", "textures": {"layer0": full}}
            jar.writestr(f"{prefix}/models/{path}.json", json.dumps(model))
            jar.writestr(f"{prefix}/textures/{path}.png", tile(color))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("server", "assets", "client", "client-jar", "work"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--port", type=int, default=34978)
    parser.add_argument("--accept-eula", action="store_true", required=True,
                        help="only if you accept https://aka.ms/MinecraftEULA")
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.work.resolve()) as directory:
        root = Path(directory)
        fixture(args.server.resolve(), args.client_jar.resolve(), root)
        result = subprocess.run([
            sys.executable, HERE / "loopback.py", "--server", root, "--assets", args.assets,
            "--client", args.client, "--work", args.work, "--port", str(args.port),
            "--accept-eula", "--registry", "parceldesk:postage", "parceldesk:receipt",
            "parceldesk:counter", "--jar", "parceldesk.jar", "--menu", "parceldesk:dispatch",
            "1", "minecraft:amethyst_shard",
        ], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(result.stdout, flush=True)
        result.check_returncode()
        windows = re.findall(r"MENU parceldesk:dispatch window=\d+ slots=(\d+) .* draws=(\d+)", result.stdout)
        assert windows == [("41", "1"), ("39", "1")], windows
        assert re.findall(r"Desk opened with (\d+) positions", result.stdout) == ["5", "3"]
        print("PASS mixed slot order and two live menu sizes from the same factory")


if __name__ == "__main__":
    main()
