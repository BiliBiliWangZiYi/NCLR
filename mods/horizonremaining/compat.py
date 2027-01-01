#!/usr/bin/env python3
"""Compare two NCLR loaders using an already verified offline community snapshot."""
import argparse
import base64
import plistlib
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tomllib
from zipfile import ZipFile

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

from build import ROOT, STD, inventory


def read_catalog(envelope, catalog):
    def decode(value):
        return base64.urlsafe_b64decode(value + '==')

    key = plistlib.loads((ROOT / 'ios/Info-launcher.plist').read_bytes())['NCLRCommunityRegistryPublicKey']
    signed = json.loads(envelope.read_bytes())
    payload = decode(signed['payload'])
    Ed25519PublicKey.from_public_bytes(decode(key)).verify(decode(signed['signature']), payload)
    root = json.loads(payload)
    snapshot = catalog.read_bytes()
    if hashlib.sha256(snapshot).hexdigest() != root['catalogJson']['sha256']:
        raise ValueError('Catalog digest differs from signed root')
    print('Verified snapshot', root['revision'], root['generatedAt'])
    return json.loads(snapshot)


def run(binary, args, success):
    process = subprocess.run([binary.resolve(), *args], stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True, errors='replace',
                             env={**os.environ, 'RAYON_NUM_THREADS': '4'}, timeout=240)
    if process.returncode == 0 and success in process.stdout:
        return True, process.stdout
    if process.returncode != 1 or 'package load refused' not in process.stdout:
        raise RuntimeError(f'Unexpected verifier result ({process.returncode})\n{process.stdout}')
    return False, process.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path, help='signed registry root.json')
    parser.add_argument('catalog', type=Path)
    parser.add_argument('directory', type=Path, help='files named <sha256>.hmod')
    parser.add_argument('output', type=Path, help='new directory for results')
    for name in ('before', 'after', 'before-content', 'after-content'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    catalog = read_catalog(args.root, args.catalog)
    ids = set(inventory())
    # Check every Horizon batch present in this checkout (the current 274 are
    # already in `inventory`; earlier batches live beside it on main).
    for origins in sorted((ROOT / 'mods').glob('*/origins.json')):
        if origins.is_file():
            ids.update(item['id'] for item in json.loads(origins.read_text())['projects'])
    packages = {}
    providers = {}
    for mod in catalog['mods']:
        if mod['internalId'] in ids:
            raise SystemExit(f"Duplicate ID {mod['internalId']}")
        for v in mod['versions']:
            if v['revoked'] or not v['available']:
                continue
            descriptor = v['file']
            digest = descriptor['sha256']
            if len(digest) != 64 or not all(c in '0123456789abcdef' for c in digest):
                raise ValueError('Invalid SHA-256')
            package = args.directory / (digest + '.hmod')
            if package.stat().st_size != descriptor['size'] or hashlib.sha256(package.read_bytes()).hexdigest() != digest:
                raise ValueError(package)
            with ZipFile(package) as archive:
                manifest = tomllib.loads(archive.read('horizon-mod.toml').decode('utf-8-sig'))
                if manifest['id'] in ids:
                    raise ValueError(f"Duplicate package ID {manifest['id']}")
                if 'wasm' in manifest:
                    providers[manifest['wasm']['sha512']] = package
            packages[package] = manifest
    if not packages:
        raise ValueError('Empty catalog')
    args.output.mkdir(parents=True)
    results = []
    for package, manifest in packages.items():
        wasm = manifest.get('wasm')
        if wasm:
            group = [package] + [providers[h] for h in wasm.get('linked', {}).values()]
            params = [STD, '--load-only', *group]
            success = f'package registration passed for {len(group)} packages'
            tools = (args.before, args.after)
        else:
            params, success = [package], 'Ok(())'
            tools = (args.before_content, args.after_content)
        row = dict(id=manifest['id'], version=manifest['version'], sha256=package.stem,
                   kind='wasm' if wasm else 'content')
        for label, tool in zip(('before', 'after'), tools):
            row[label], log = run(tool, params, success)
            (args.output / f'{package.stem}-{label}.log').write_text(log)
        results.append(row)
        print(row, flush=True)
    (args.output / 'results.json').write_text(json.dumps(results, ensure_ascii=False, indent=2))
    failures = [r for r in results if r['before'] and not r['after']]
    if failures:
        raise SystemExit(f'{len(failures)} regressions')
    print(f"{len(results)} packages, {sum(not r['before'] for r in results)} baseline failures, no new failures")


if __name__ == '__main__':
    main()
