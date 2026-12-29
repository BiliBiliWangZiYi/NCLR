"""Small, shared primitives for NCLR's local build caches."""
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CACHE = Path(os.getenv("NCLR_CACHE_DIR") or ROOT / ".local/nclr-build").resolve()


def sha(path):
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        return digest.hexdigest()


def key(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def read_json(path):
    try:
        value = json.loads(path.read_bytes())
        return value if isinstance(value, dict) else {}
    except (FileNotFoundError, ValueError):
        return {}


def replace(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(data)
    os.replace(tmp.name, path)


def save(path, data):
    replace(path, (json.dumps(data, indent=2, sort_keys=True) + "\n").encode())


@contextmanager
def lock(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a") as handle:
        try:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit(f"Another NCLR build is using {path.parent}. Use separate build paths.")
        yield


def output(*command):
    return subprocess.check_output(command, text=True).strip()


def apple_tools(sdk):
    return [output("xcodebuild", "-version"), output("xcrun", "--sdk", sdk, "--show-sdk-path"),
            output("xcrun", "--sdk", sdk, "--show-sdk-build-version"),
            output("xcrun", "--find", "swiftc"), output("xcrun", "--find", "clang")]
