"""Compile one clang unit, the Swift module or its widget into a persistent cache."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys

from build_cache import CACHE, apple_tools, key, lock, output, read_json, save, sha


def digest_inputs(paths):
    return {str(p): sha(p) for p in paths}


def dependencies(cmd):
    # Ask clang each time: newly shadowing headers must also invalidate the object.
    deps = output(*(arg for arg in cmd if arg != "-c"), "-MM", "-MT", "unit").replace("\\\n", " ")
    return [Path(name.replace("$$", "$")) for name in shlex.split(deps.split(":", 1)[1])]


def swift_map(folder, sources):
    mapping = {"": {"swift-dependencies": str(folder / "master.swiftdeps")}}
    for source in sources:
        mapping[str(source)] = {"object": str(folder / (source.stem + ".o")),
                                "dependencies": str(folder / (source.stem + ".d")),
                                "swift-dependencies": str(folder / (source.stem + ".swiftdeps"))}
    return mapping


def compile_unit(sdk, tool, args):
    assert args[-2] == "-o"
    dest = Path(args[-1])
    cmd = ["xcrun", "--sdk", sdk, tool, *args[:-2]]
    incremental = "-incremental" in cmd
    if tool == "swiftc":
        sources = [Path(arg) for arg in cmd if arg.endswith(".swift")]
        headers = []
        if "-import-objc-header" in cmd:
            bridge = cmd[cmd.index("-import-objc-header") + 1]
            headers = dependencies(["xcrun", "--sdk", sdk, "clang", "-x", "objective-c",
                                    "-target", cmd[cmd.index("-target") + 1],
                                    "-isysroot", cmd[cmd.index("-sdk") + 1], bridge])
    else:
        sources = dependencies(cmd)
        headers = []
    inputs = digest_inputs(sources)
    stamps = {str(p): p.stat().st_mtime_ns for p in sources}
    # A new compiler, platform, flag set or bridging interface starts a fresh Swift graph.
    interface = digest_inputs(headers)
    config = key([os.environ["NCLR_NATIVE_ID"], cmd, interface])
    folder = CACHE / "native" / config
    with lock(folder / ".lock"):
        manifest = folder / "objects.json"
        previous = read_json(manifest)
        objects = ([folder / (p.stem + ".o") for p in sources] if incremental
                   else [folder / dest.name])
        valid = (all(p.is_file() and p.stat().st_size for p in objects)
                 and previous.get("outputs") == digest_inputs(objects))
        if valid and previous.get("inputs") == inputs:
            print(f"native hit: {dest.name}", flush=True)
        else:
            manifest.unlink(missing_ok=True)
            if incremental:
                # Never trust a partial compile or changed bytes with a restored timestamp.
                if not valid or any(
                    previous.get("inputs", {}).get(p) != h and stamps[p] <= previous.get("mtimes", {}).get(p, 0)
                    for p, h in inputs.items()
                ):
                    (folder / "master.swiftdeps").unlink(missing_ok=True)
                    (folder / "master.priors").unlink(missing_ok=True)
                    for obj in objects:
                        obj.unlink(missing_ok=True)
                filemap = folder / "output.json"
                save(filemap, swift_map(folder, sources))
                cmd.extend(["-output-file-map", str(filemap), "-emit-dependencies"])
            else:
                cmd.extend(["-o", str(objects[0])])
            print(f"native compile: {dest.name}", flush=True)
            subprocess.run(cmd, check=True)
            if inputs != digest_inputs(sources) or interface != digest_inputs(headers):
                raise SystemExit(f"Source changed during compilation of {dest.name}")
            save(manifest, {"inputs": inputs, "mtimes": stamps, "outputs": digest_inputs(objects)})
        dest.parent.mkdir(parents=True, exist_ok=True)
        for obj in objects:
            # Linking, signing or cleanup of a bundle must never mutate a cache entry.
            shutil.copy2(obj, dest.with_name(obj.name))


if __name__ == "__main__":
    if sys.argv[1] == "--identity":
        variables = ("CPATH", "C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH", "OBJC_INCLUDE_PATH",
                     "DEVELOPER_DIR", "TOOLCHAINS", "SWIFT_EXEC", "SDKROOT")
        print(key([sha(Path(__file__)), apple_tools(sys.argv[2]), output("xcrun", "swiftc", "-version"),
                   output("xcrun", "clang", "--version"),
                   {v: os.getenv(v) for v in variables}]))
    else:
        compile_unit(sys.argv[1], sys.argv[2], sys.argv[3:])
