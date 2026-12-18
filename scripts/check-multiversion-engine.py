#!/usr/bin/env python3
"""Reject stale iOS links that lack the current Java protocol tables."""
import hashlib
import mmap
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]


def verify(executable):
    tables = (ROOT / 'port/hzr-legacy/protocol/ids.bin').read_bytes()
    if not tables:
        raise SystemExit("empty protocol mapping table")
    with executable.open('rb') as source, mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as binary:
        for marker in (b'nclrProtocol', b'nclr.protocol.title', b'HORIZON_OLDER_SERVERS',
                       b'NCLRMoreServerVersions', b'nclr.settings.moreServerVersions'):
            if binary.find(marker) < 0:
                raise SystemExit(f"missing multiplayer marker {marker.decode()} in {executable.name}")
        if binary.find(tables) < 0:
            raise SystemExit("the executable lacks this checkout's version mappings, rebuild horizon-ios")
    print("Embedded Java protocol mappings verified", hashlib.sha256(tables).hexdigest())


if __name__ == '__main__':
    verify(Path(sys.argv[1]))
