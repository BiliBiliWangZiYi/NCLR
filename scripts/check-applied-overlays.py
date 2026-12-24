#!/usr/bin/env python3
"""Recognize an applied patch series without reverse-applying anything to a build tree."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def applied(source, patches):
    # Only materialize files touched by these patches. The engine delta alone
    # is several hundred files and the full tree can contain a Cargo target.
    with tempfile.TemporaryDirectory(prefix='nclr-verify-') as directory:
        scratch = Path(directory)
        env = dict(os.environ, GIT_CEILING_DIRECTORIES=str(scratch.resolve().parent))
        for patch in patches:
            paths = subprocess.check_output(
                ['git', 'apply', '--numstat', '-z', patch], cwd=scratch, env=env)
            for entry in paths.split(b'\0'):
                if not entry:
                    continue
                path = Path(os.fsdecode(entry.split(b'\t', 2)[2]))
                if path.is_absolute() or '..' in path.parts:
                    raise ValueError(path)
                if (source / path).is_file() and not (scratch / path).exists():
                    (scratch / path).parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(source / path, scratch / path)
        # brand-client.py changes these exact lines after patching. Restore
        # their pre-branding spelling only in the disposable reverse-check copy.
        languages = scratch / "crates/horizon-client/assets/horizon/lang"
        for locale, key, label in (
            ("en_us", "horizon.multiplayer.build_mismatch.build", "%s"),
            ("en_us", "horizon.pages.open.horizon_graphics", "Graphics..."),
            ("zh_cn", "horizon.pages.open.horizon_graphics", "图形…"),
        ):
            file = languages / f"{locale}.json"
            if file.is_file():
                branded = f'"{key}": "NCLR {label}"'.encode()
                file.write_bytes(file.read_bytes().replace(branded, branded.replace(b"NCLR", b"Horizon")))
        for patch in reversed(patches):
            if subprocess.run(['git', 'apply', '--reverse', '--whitespace=nowarn', patch],
                              cwd=scratch, env=env, stderr=subprocess.DEVNULL).returncode:
                return False
        return True


if __name__ == '__main__':
    raise SystemExit(0 if applied(Path(sys.argv[1]), sys.argv[2:]) else 1)
