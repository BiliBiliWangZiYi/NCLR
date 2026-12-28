"""Run the ignored Game fixture in a new loopback-only server directory."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
import re
import shutil
import subprocess
import tempfile
import threading
import time
import uuid

ITEM = "netherite_nugget:netherite_nugget"
PLAYER = "horizonprobe"
DUCK_ITEMS = ("duck_spawn_egg", "white_egg", "green_egg", "cream_egg", "raw_duck", "cooked_duck")
DUCK = "@e[type=duckmod:duck,tag=nclr_target,limit=1]"


def stream(proc, label, lines):
    for line in proc.stdout:
        print(f"[{label}] {line}", end="", flush=True)
        lines.put((label, line.strip()))
    lines.put((label, None))


def run(args, scratch):
    # Use only local, already installed inputs. Keep all world writes in scratch.
    for name in ("fabric.jar", "server.jar", "mods", "libraries", ".fabric", "versions"):
        path = args.server / name
        if path.exists():
            if path.is_dir():
                shutil.copytree(path, scratch / name)
            else:
                shutil.copyfile(path, scratch / name)
    if args.registry:
        if args.server_config:
            config = scratch / "config"
            config.mkdir(exist_ok=True)
            shutil.copyfile(args.server_config, config / args.server_config.name)
        jars = [scratch / "mods" / name for name in args.jar]
        if not jars or not all(j.is_file() and j.parent == scratch / "mods" for j in jars):
            raise ValueError("specify the --jar filenames to import from server/mods")
        fixture = "fabric_dynamic_round_trip"
    elif args.moretools:
        jar = scratch / "mods/moretools.jar"
        checksum = "84f5809253a6e04e8a74b9a2185fee430ae671869892690f4667fe89a29a1321"
        fixture, variable = "fabric_moretools_round_trip", "NCLR_MORETOOLS_JAR"
    elif args.duck:
        jar = scratch / "mods/mcduckmod.jar"
        checksum = "35f71f200cef0985012af88c55da6bd61c832c5e66f2f91b3b8f55dc84223f23"
        fixture, variable = "fabric_duck_round_trip", "NCLR_DUCK_JAR"
    elif args.block_lookup:
        jar = scratch / "mods/blocklookup.jar"
        checksum = None
        fixture, variable = "fabric_block_lookup_round_trip", "NCLR_BLOCK_LOOKUP_JAR"
    else:
        jar = scratch / "mods/netherite-nuggets.jar"
        checksum = "92b837b720d557d4f8605e9f5c08e5580f7cc620925c740744ecbc0a38d1b70a"
        fixture, variable = "fabric_nugget_round_trip", "NCLR_NUGGET_JAR"
    if not args.registry and checksum is not None and hashlib.sha256(jar.read_bytes()).hexdigest() != checksum:
        raise ValueError(f"unexpected archive for {fixture}")
    # Check the selected test binary before bringing up a world. A cold
    # translated host executable can take longer to start than a live session.
    listing = subprocess.run(
        [str(args.client.resolve()), fixture, "--ignored", "--list", "--format", "terse"],
        cwd=scratch, check=True, capture_output=True, text=True, timeout=360,
    )
    tests = [line.removesuffix(": test") for line in listing.stdout.splitlines()
             if line.endswith(": test") and line.removesuffix(": test").split("::")[-1] == fixture]
    if len(tests) != 1:
        raise RuntimeError(f"expected one ignored {fixture} test in {args.client}, found {len(tests)}")
    print(f"Host test ready: {tests[0]}", flush=True)
    (scratch / "eula.txt").write_text("eula=true\n")
    flat = json.dumps(dict(biome="minecraft:plains", layers=[
        dict(block="minecraft:bedrock", height=1),
        dict(block="minecraft:dirt", height=2),
        dict(block="minecraft:grass_block", height=1),
    ]))
    (scratch / "server.properties").write_text(f"""server-ip=127.0.0.1
server-port={args.port}
gamemode={"creative" if args.moretools or args.registry else "survival"}
online-mode=false
enforce-secure-profile=false
white-list=true
enable-query=false
enable-rcon=false
max-players=1
allow-flight=true
view-distance=3
simulation-distance=3
level-type=minecraft:flat
generator-settings={flat}
generate-structures=false
difficulty=peaceful
spawn-protection=0
""")
    player_id = uuid.UUID(bytes=hashlib.md5(f"OfflinePlayer:{PLAYER}".encode()).digest(), version=3)
    (scratch / "whitelist.json").write_text(json.dumps([dict(uuid=str(player_id), name=PLAYER)]))
    lines = queue.Queue()

    def launch(command, label, **kwargs):
        proc = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, **kwargs)
        threading.Thread(target=stream, args=(proc, label, lines), daemon=True).start()
        return proc

    server = launch([args.java, "-XX:ActiveProcessorCount=3", "-Xmx1500M", "-jar", "fabric.jar", "nogui"],
                    "server", cwd=scratch)
    client = None

    def console(command):
        print(">", command, flush=True)
        print(command, file=server.stdin, flush=True)

    stages = ["IMPORTED", "MODELS", "JOINED", "DROPPED", "PICKED_UP", "CRAFTED", "REJOINED"]
    if args.registry:
        patch = "[" + ",".join(args.component) + "]" if args.component else ""
        receipt = next(item for item in ("minecraft:brick", "minecraft:flint", "minecraft:coal", "minecraft:clay_ball")
                       if item not in args.registry[:2] and (not args.menu or item != args.menu[2]))
        stages = ["IMPORTED", "JOINED", "TAKEN"]
        if args.place and args.survival:
            stages.append("PLACED")
        if args.armor:
            stages.extend(["WORN", "RESTORED", "REMOVED", "USED"])
        if args.menu:
            stages.extend(["MENU", "MENU_RETURNED", "MENU_OK"])
        if args.wear:
            stages.extend(["EQUIPPED", "UNEQUIPPED"])
        stages.append("REJOINED")
    elif args.moretools:
        stages = ["IMPORTED", "JOINED", "MODELS", "TAKEN", "REJOINED"]
    elif args.duck:
        stages = ["IMPORTED", "MODELS", "JOINED", "HIT", "REJOINED", "SPAWNED"]
    elif args.block_lookup:
        stages = ["IMPORTED", "JOINED", "LOOKED_UP"]
    verified = False
    checking_return = False
    return_verified = False
    expected_health = None
    try:
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline:
            label, line = lines.get(timeout=90)
            if label == "server":
                if line is None:
                    raise RuntimeError("server stopped early")
                if "Done (" in line and client is None:
                    env = dict(os.environ, RUST_MIN_STACK="67108864", HORIZON_TEST_RESOURCES=str(args.assets.resolve()),
                               NCLR_TEST_PORT=str(args.port), HOME=str(scratch),
                               TMPDIR=str(scratch) + os.sep)
                    if args.registry:
                        env.update(NCLR_COMPONENTS=",".join(value.split("=", 1)[0] for value in args.component),
                                   NCLR_MODEL=",".join(args.model or []),
                                   NCLR_UNWEAR=",".join(args.unwear or []),
                                   NCLR_WEAR=",".join(args.wear or []),
                                   NCLR_MENU=",".join(args.menu or []),
                                   NCLR_MENU_RECEIPT=receipt,
                                   NCLR_PLACE=str(int(args.place)),
                                   NCLR_SURVIVAL=str(int(args.survival)),
                                   NCLR_OLD_IMPORT=str(int(args.old_import)),
                                   NCLR_REFRESH_IMPORT=args.refresh_import or "",
                                   NCLR_EXPECT_CONFIG=args.server_config.name if args.server_config else "",
                                   NCLR_TABS=",".join(args.tab),
                                   NCLR_ARMOR=";".join(",".join(kit) for kit in args.armor),
                                   NCLR_TEST_JARS=os.pathsep.join(map(str, jars)), NCLR_STATES=";".join(args.state),
                                   NCLR_TAKE=args.registry[0], NCLR_GIVE=args.registry[1], NCLR_BLOCK=args.registry[2])
                    else:
                        env[variable] = str(jar)
                    client = launch([str(args.client.resolve()), tests[0], "--exact", "--ignored",
                                     "--nocapture", "--test-threads=1"], "client", cwd=scratch, env=env)
                if expected_health is not None:
                    match = re.search(r"has the following entity data: ([0-9.]+)f$", line)
                    if match:
                        if abs(float(match[1]) - expected_health) > 1e-5:
                            raise RuntimeError(f"server and client disagree on health: {line}, {expected_health}")
                        expected_health = None
                        verified = True
                        console(f"give {PLAYER} minecraft:stick")
                if args.block_lookup and "BLOCKLOOKUP " in line:
                    payload = line.split("BLOCKLOOKUP ", 1)[1]
                    match = re.fullmatch(
                        r"be:(-?\d+):live\|block:true:live\|self:(-?\d+)\|fallback:live", payload)
                    if not match or match[1] != match[2]:
                        raise RuntimeError(f"unexpected BlockApiLookup result: {line}")
                    verified = True
                count = 1 if args.moretools or args.registry else 11
                if checking_return and f"matching item(s) on player {PLAYER}" in line:
                    if f"Found 1 matching item(s) on player {PLAYER}" not in line:
                        raise RuntimeError(f"wrong quantity after withdrawal: {line}")
                    checking_return = False
                    return_verified = True
                    console(f"give {PLAYER} {receipt}")
                elif not verified and not args.duck and f"Found {count} matching item(s) on player {PLAYER}" in line:
                    verified = True
                    if args.survival:
                        console(f"gamemode survival {PLAYER}")
                    console(f"give {PLAYER} minecraft:stick")
                continue
            if line is None:
                if client.wait() or stages:
                    raise RuntimeError(f"client failed, outstanding {stages}")
                if not verified or (args.menu and not return_verified):
                    raise RuntimeError("missing independent server verification")
                return
            if not line.startswith("FABRIC "):
                continue
            stage = line.split()[1]
            if not stages or stage != stages.pop(0):
                raise RuntimeError(f"unexpected milestone {line}")
            if args.registry:
                take, give, block = args.registry
                if stage == "JOINED":
                    console(f"give {PLAYER} {give}{patch}")
                    tag = ""
                    if args.block_stack:
                        key, stack = args.block_stack
                        tag = f'{{{key}:{{id:"{stack}",count:1}}}}'
                    if not args.place:
                        console(f"execute at {PLAYER} run setblock ~2 ~ ~ {block}{tag}")
                    for i, state in enumerate(args.state):
                        console(f"execute at {PLAYER} run setblock ~{2+i%6} ~ ~{1+i//6} {state}")
                elif stage == "PLACED":
                    console(f"execute as {PLAYER} at @s if block ~2 ~ ~ {block} "
                            f"unless items entity @s container.* {give} run give @s {give}{patch}")
                elif stage == "EQUIPPED":
                    console(f"execute as {PLAYER} unless items entity @s inventory.* {give} "
                            f"unless items entity @s hotbar.* {give} unless items entity @s hotbar.* minecraft:stick "
                            "unless items entity @s inventory.* minecraft:stick run give @s minecraft:paper")
                elif stage == "UNEQUIPPED":
                    console(f"execute as {PLAYER} if items entity @s container.* {give} "
                            "if items entity @s container.* minecraft:stick run give @s minecraft:apple")
                elif stage == "MENU":
                    # The creative-count receipt already survived the rejoin.
                    # Reuse it when requested, otherwise provide the actual test item.
                    if args.menu[2] != "minecraft:stick":
                        console(f"give {PLAYER} {args.menu[2]}")
                elif stage == "MENU_RETURNED":
                    checking_return = True
                    console(f"clear {PLAYER} {args.menu[2]} 0")
                elif stage == "TAKEN":
                    time.sleep(0.5)
                    console(f"clear {PLAYER} {take} 0")
                elif stage in ("WORN", "RESTORED", "REMOVED", "USED"):
                    # Only the Java server can award the stage-specific receipt.
                    # The client sends ordinary clicks and use packets, never /item.
                    time.sleep(0.4)
                    checks = []
                    for location, item in zip(("head", "chest", "legs", "feet"), args.armor[0]):
                        if stage == "REMOVED":
                            checks.append(f"unless items entity @s armor.{location} *")
                        else:
                            checks.append(f"if items entity @s armor.{location} {item}")
                    action = {"WORN": "give @s minecraft:flint", "RESTORED": "gamemode survival @s",
                              "REMOVED": "give @s minecraft:clay_ball", "USED": "give @s minecraft:apple"}[stage]
                    console(f"execute as {PLAYER} {' '.join(checks)} run {action}")
            elif args.moretools:
                if stage == "TAKEN":
                    # Let the enqueued creative slot reach the next server tick.
                    time.sleep(0.5)
                    console(f"clear {PLAYER} moretools:diamond_hammer 0")
            elif args.duck and stage == "JOINED":
                for i, variant in enumerate(("temperate", "warm", "cold")):
                    for baby in (0, 1):
                        offset = 2 * i + baby
                        tags = '["nclr_probe","nclr_target"]' if offset == 0 else '["nclr_probe"]'
                        console(f'execute at {PLAYER} run summon duckmod:duck ~{offset} ~ ~2 '
                                f'{{Tags:{tags},variant:"duckmod:{variant}",Age:{-12000 * baby},'
                                'NoAI:1b,PersistenceRequired:1b,Health:4.0f}')
                for path in DUCK_ITEMS:
                    console(f"give {PLAYER} duckmod:{path}")
            elif args.duck and stage == "HIT":
                expected_health = float(line.split()[2])
                if not 0 < expected_health < 4:
                    raise RuntimeError(f"expected a wounded duck: {expected_health}")
                console(f"data get entity {DUCK} Health")
            elif args.duck and stage == "SPAWNED":
                console(f"execute at {PLAYER} if entity @e[type=duckmod:duck,tag=!nclr_probe,distance=..5] "
                        f"run give {PLAYER} minecraft:apple")
            elif stage == "JOINED":
                console(f"give {PLAYER} {ITEM} 2")
            elif stage == "DROPPED":
                console(f"execute at {PLAYER} run tp @e[type=minecraft:item,distance=..12] {PLAYER}")
            elif stage == "PICKED_UP":
                console(f"give {PLAYER} minecraft:netherite_ingot")
            elif stage == "CRAFTED":
                console(f"clear {PLAYER} {ITEM} 0")
        raise TimeoutError("Fabric round trip timed out")
    finally:
        if client and client.poll() is None:
            client.terminate()
            try:
                client.wait(timeout=10)
            except subprocess.TimeoutExpired:
                client.kill()
                client.wait(timeout=10)
        if server.poll() is None:
            console("stop")
            try:
                server.wait(timeout=30)
            except subprocess.TimeoutExpired:
                server.terminate()
                server.wait(timeout=15)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for name in ("server", "assets", "client", "work"):
        parser.add_argument("--" + name, required=True, type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--moretools", action="store_true", help="use More Tools 1.10.1 with Polymer")
    mode.add_argument("--duck", action="store_true", help="use Duck Mod 5.0.1 instead of Nuggets")
    mode.add_argument("--block-lookup", action="store_true", help="use the BlockApiLookup probe fixture")
    mode.add_argument("--registry", nargs=3, metavar=("TAKE", "GIVE", "BLOCK"),
                      help="test server-assigned IDs, a creative item in the first 45 slots, a distinct given item and a block")
    placement = parser.add_mutually_exclusive_group()
    placement.add_argument("--block-stack", nargs=2, metavar=("KEY", "ITEM"), help="seed a placed block's item field")
    placement.add_argument("--place", action="store_true",
                           help="sneak and use the given item on the ground instead of using setblock")
    parser.add_argument("--survival", action="store_true",
                        help="switch to survival after creative and registry checks, before opening menus")
    parser.add_argument("--model", nargs=3, metavar=("ITEM","SPRITE","QUADS"), help="verify every baked face of an item in both display modes")
    parser.add_argument("--unwear", nargs="+", metavar="COORD", help="x y pairs to expand controls and remove the equipped item")
    parser.add_argument("--wear", nargs=6, metavar=("MENU", "KEY", "X", "Y", "SLOTS", "SLOT"),
                        help="use the given item, deposit a stick, equip, reopen with a key, rejoin and unequip")
    parser.add_argument("--menu", nargs=3, metavar=("ID", "SLOT", "ITEM"),
                        help="open the registry block, test slot hitboxes, insert/retrieve one item and reopen")
    parser.add_argument("--state", action="append", default=[], metavar="ID[KEY=VALUE,...]",
                        help="check exact state properties and baked models on update and rejoin")
    parser.add_argument("--jar", action="append", default=[], help="filename in mods/ to import for --registry")
    parser.add_argument("--component", action="append", default=[], metavar="ID=VALUE",
                        help="attach a simple data component to the given item for --registry")
    parser.add_argument("--armor", nargs=4, action="append", default=[], metavar=("HEAD", "CHEST", "LEGS", "FEET"),
                        help="check the given sets and wear the first one in creative and survival")
    parser.add_argument("--tab", action="append", default=[], help="expected mod tab IDs, in order on page two")
    imports = parser.add_mutually_exclusive_group()
    imports.add_argument("--old-import", action="store_true", help="keep a passive package without reimporting it")
    imports.add_argument("--refresh-import", choices=("passive", "protocol"),
                         help="reimport over an older package after checking every retained member")
    parser.add_argument("--server-config", type=Path, help="seed a server TOML file in the isolated server only")
    parser.add_argument("--port", type=int, default=34978)
    parser.add_argument("--java", default="java")
    parser.add_argument("--accept-eula", action="store_true", required=True,
                        help="only if you accept https://aka.ms/MinecraftEULA")
    a = parser.parse_args()
    if a.server_config and (not a.registry or not a.server_config.is_file()
                            or not re.fullmatch(r"[a-zA-Z0-9_.-]+\.toml", a.server_config.name)
                            or a.server_config.stat().st_size > 256 * 1024):
        parser.error("--server-config requires --registry and a local TOML file up to 256 KiB")
    if a.survival and (not (a.menu or a.wear) or a.armor):
        parser.error("--survival requires --wear or --menu and cannot be combined with --armor")
    if a.refresh_import and not a.registry:
        parser.error("--refresh-import requires --registry")
    if a.model and (not a.registry or not all(re.fullmatch(r"[a-z0-9_.-]+:[a-z0-9_./-]+", x) for x in a.model[:2])
                    or not re.fullmatch(r"[1-9][0-9]{0,4}",a.model[2])):
        parser.error("--model expects two IDs and a positive face count")
    if a.place and not (a.registry and a.menu):
        parser.error("--place requires --registry and --menu")
    if a.block_stack and (not a.menu or not re.fullmatch(r"[A-Za-z0-9_]{1,64}",a.block_stack[0])
                          or not re.fullmatch(r"[a-z0-9_.-]+:[a-z0-9_./-]+",a.block_stack[1])):
        parser.error("--block-stack expects a menu, field and item")
    if a.unwear and (not a.wear or len(a.unwear)%2 or len(a.unwear)>12 or not all(
            x.isdecimal() and int(x)<=512 for x in a.unwear)):
        parser.error("--unwear requires --wear and up to six coordinate pairs")
    if a.wear and (not a.registry or a.registry[0] == a.registry[1] or a.old_import
                   or not all(x.isdecimal() and int(x) <= 512 for x in a.wear[2:])
                   or int(a.wear[5]) >= int(a.wear[4]) - 36):
        parser.error("--wear requires a distinct given item, current or refreshed import and valid coordinates/slot counts")
    if a.menu and (not a.registry or a.old_import or not all(
            re.fullmatch(r"[a-z0-9_.-]+:[a-z0-9_./-]+", x) for x in a.menu[::2])
            or not re.fullmatch(r"[0-9]{1,3}", a.menu[1]) or int(a.menu[1]) >= 256):
        parser.error("--menu requires --registry, a fresh import, a menu ID, slot index and item ID")
    if a.registry and not all(re.fullmatch(r"[a-z0-9_.-]+:[a-z0-9_./-]+", x) for x in a.registry):
        parser.error("expected namespaced identifiers")
    if (a.old_import or a.component or a.armor or a.tab or a.state) and not a.registry:
        parser.error("--old-import, --component, --armor, --tab and --state require --registry")
    if len(a.state) > 96 or not all(re.fullmatch(
            r"[a-z0-9_.-]+:[a-z0-9_./-]+(?:\[[a-z0-9_]+=[a-z0-9_]+(?:,[a-z0-9_]+=[a-z0-9_]+)*\])?", s)
            for s in a.state):
        parser.error("expected up to 96 namespaced block states")
    if not all(re.fullmatch(r"[a-z0-9_.-]+:[a-z0-9_./-]+", name)
               for name in a.tab + [item for kit in a.armor for item in kit]):
        parser.error("expected namespaced armor and tab identifiers")
    if a.old_import and a.component:
        parser.error("old exports lack component metadata")
    if not all(re.fullmatch(r'[a-z0-9_.-]+:[a-z0-9_./-]+=(?:-?[0-9]+|true|false|"[a-z0-9_./:-]+"|\[[0-9,\[\]-]*\])', x)
               for x in a.component):
        parser.error("expected a namespaced component with an integer, boolean, quoted ID or list")
    a.work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="fabric-", dir=a.work.resolve()) as folder:
        run(a, Path(folder))
    if a.registry:
        print("PASS dynamic registries, models, server IDs, block update and chunk palette after rejoin")
        if a.place:
            print("PASS player sneak placement via use input and persistence after rejoin")
        if a.survival:
            print("PASS server switched to survival before container interactions")
        if a.menu:
            print("PASS container screen, slot hitboxes, server pickup, deposit, withdrawal and reopen")
        if a.wear:
            print("PASS item menu, server storage, equip, touch key, rejoin, retrieval and unequip")
        if a.state:
            print(f"PASS {len(a.state)} exact server states and baked block models, live and rejoined")
        if a.armor:
            print(f"PASS {4 * len(a.armor)} armor models, creative slots, rejoin, survival removal and hand equip")
        if a.tab:
            print(f"PASS {len(a.tab)} server tabs share page 2/2 before and after rejoin")
    elif a.moretools:
        print("PASS Polymer tab, icon, 35 tools, search, GUI and hand models, creative slot, server ID and rejoin")
    elif a.duck:
        print("PASS Duck Mod registries, six items, spawn, mesh, crosshair attack, server health, rejoin and spawn egg")
    elif a.block_lookup:
        print("PASS live client BlockApiLookup block, block entity, self and fallback providers")
    else:
        print("PASS Fabric registry, model, give, move, drop, pickup, craft and rejoin")
