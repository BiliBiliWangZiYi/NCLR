#!/usr/bin/env python3
"""Reproduce NCLR's Java Edition protocol checks against isolated vanilla servers.

Only loopback addresses and test profiles are used. No launcher profiles or access
tokens are read. Retain per-run folders until results have been reviewed.
"""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from urllib.request import urlopen
import uuid

HERE = Path(__file__).resolve().parent
VERSIONS = {v: int(p) for p, v in json.loads((HERE / 'versions.json').read_text()).items()}
VERSIONS['1.20'] = 763
PINS = json.loads((HERE / 'servers.json').read_text())
PROFILES = ['HorizonProbe', 'NclrTarget', 'NclrGuard']
LOOPBACK_TEST = 'multiversion::loopback::join_disconnect_reconnect'
ENGINE_TEST = 'game::remote::interaction_event_tests::mapping_press_tests::nclr_live_tests::terrain_and_touch_combat'


def record(root, message):
    with (root / 'activity.log').open('a') as log:
        print(time.strftime('%Y-%m-%d %H:%M:%S %z'), message, file=log)


def verify(path, sha1, sha256):
    with path.open('rb') as f:
        first, second = hashlib.sha1(), hashlib.sha256()
        for chunk in iter(lambda: f.read(1 << 20), b''):
            first.update(chunk)
            second.update(chunk)
    if (first.hexdigest(), second.hexdigest()) != (sha1, sha256):
        raise ValueError(f'Server JAR digest mismatch at {path}')


def server_file(args, version):
    pin = PINS[version]
    source = pin['url']
    match = re.fullmatch(
        r'https://(?:piston-data|launcher)\.mojang\.com/v1/objects/([0-9a-f]{40})/server\.jar',
        source,
    )
    if not match:
        raise ValueError(f'Unexpected server download source for {version}')
    cache = args.work_dir / 'jars'
    cache.mkdir(exist_ok=True)
    path = cache / f'{version}.jar'
    if not path.exists():
        if args.offline:
            raise FileNotFoundError(path)
        with tempfile.TemporaryDirectory(dir=cache) as temporary:
            download = Path(temporary) / path.name
            with urlopen(source, timeout=60) as resp, download.open('wb') as out:
                shutil.copyfileobj(resp, out)
            verify(download, match[1], pin['sha256'])
            download.replace(path)
        record(args.work_dir, f'DOWNLOAD {path.name}')
    verify(path, match[1], pin['sha256'])
    return path


def java_command(args, protocol):
    java = args.java8 if protocol <= 754 else args.java21 if protocol < 775 else args.java26
    return [java, '-Djava.awt.headless=true', '-Dlog4j2.formatMsgNoLookups=true',
            '-XX:ActiveProcessorCount=3', '-Xms192M', '-Xmx1024M']


def generate_reports(args, version, jar, protocol):
    folder = args.work_dir / 'registry-reports' / version
    folder.mkdir(parents=True, exist_ok=True)
    cmd = java_command(args, protocol)
    if protocol >= 757:
        cmd += ['-DbundlerMainClass=net.minecraft.data.Main', '-jar', jar]
    else:
        cmd += ['-cp', jar, 'net.minecraft.data.Main']
    cmd += ['--reports', '--output', 'generated']
    with (folder / 'generate.log').open('w') as log:
        subprocess.run(cmd, cwd=folder, stdout=log, stderr=subprocess.STDOUT,
                       check=True, timeout=180)
    for name in ('blocks.json', 'items.json' if protocol < 477 else 'registries.json'):
        json.loads((folder / 'generated/reports' / name).read_text())


def offline_profile(name):
    digest = hashlib.md5(b'OfflinePlayer:' + name.encode('ascii')).digest()
    return dict(uuid=str(uuid.UUID(bytes=digest, version=3)), name=name)


def stop_process(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


@contextmanager
def server(args, version, jar, folder, combat=False, offset=0):
    protocol = VERSIONS[version]
    port = args.port + offset
    folder.mkdir(parents=True)
    # Fail before launching if this slot is in use. A ready message must
    # additionally come from our process before any test client is started.
    with socket.socket() as sock:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        sock.bind(('127.0.0.1', port))
    (folder / 'whitelist.json').write_text(json.dumps(list(map(offline_profile, PROFILES))))
    (folder / 'eula.txt').write_text('eula=true\n')
    (folder / 'server.properties').write_text(f"""server-ip=127.0.0.1
server-port={port}
online-mode=false
enable-rcon=false
enable-query=false
enable-command-block=false
enable-status=true
enforce-secure-profile=false
level-type={'minecraft:flat' if protocol >= 757 else 'flat'}
level-name=local-test
level-seed=592718
generate-structures=false
spawn-monsters=false
spawn-animals=true
spawn-npcs=true
max-players=4
view-distance=3
simulation-distance=3
spawn-protection=0
gamemode=creative
difficulty={'normal' if combat else 'peaceful'}
pvp=true
network-compression-threshold=256
sync-chunk-writes=false
entity-broadcast-range-percentage=75
""")
    cmd = java_command(args, protocol) + ['-jar', jar, 'nogui']
    proc = subprocess.Popen(cmd, cwd=folder, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT)
    label = f'{version} 127.0.0.1:{port} PID {proc.pid} {folder.relative_to(args.work_dir)}'
    ready = threading.Event()
    done = threading.Event()

    def log_server():
        with (folder / 'console.log').open('wb') as log:
            for line in proc.stdout:
                log.write(line)
                log.flush()
                if b'Done (' in line or b'Done!' in line:
                    ready.set()
        done.set()

    def command(text):
        proc.stdin.write((text + '\n').encode())
        proc.stdin.flush()

    reader = threading.Thread(target=log_server, daemon=True)
    reader.start()
    try:
        record(args.work_dir, f'START {label}')
        deadline = time.monotonic() + 120
        while not ready.wait(0.1):
            if done.is_set() or time.monotonic() > deadline:
                raise RuntimeError(f'Server did not start, see {folder}/console.log')
        yield port, command
    finally:
        try:
            if proc.poll() is None:
                command('stop')
                proc.wait(timeout=25)
        except (BrokenPipeError, subprocess.TimeoutExpired):
            stop_process(proc)
        finally:
            stop_process(proc)
            reader.join(timeout=3)
            proc.stdout.close()
            proc.stdin.close()
            record(args.work_dir, f'STOP {label} exit={proc.returncode}')
    if proc.returncode:
        raise RuntimeError(f'Server exited with {proc.returncode}')


def fixture_commands(protocol, command):
    p = protocol
    x = y = z = None

    def send(*lines):
        for line in lines:
            if p < 393:
                line = line.replace('gamemode creative', 'gamemode 1')
                line = line.replace('gamemode survival', 'gamemode 0')
            command(line)

    def portal():
        for dx in range(-1, 3):
            for dy in range(-1, 4):
                block = 'obsidian' if dx in (-1, 2) or dy in (-1, 3) else 'air'
                command(f'setblock {x + dx} {y + dy} {z} {block}')
        send(f'setblock {x} {y} {z} fire', f'tp HorizonProbe {x} {y} {z}')

    def platform():
        if p >= 47:
            send(f'fill {x-3} {y} {z-4} {x+3} {y+3} {z+4} air',
                 f'fill {x-3} {y-1} {z-4} {x+3} {y-1} {z+4} stone')
        else:
            for dx in range(-2, 4):
                for dz in range(-4, 5):
                    command(f'setblock {x+dx} {y-1} {z+dz} stone')
            send(f'setblock {x+2} {y} {z} air', f'setblock {x} {y} {z+2} air')

    def apply(line):
        nonlocal x, y, z
        _, event, *coordinates = line.split()
        if event in ('arena', 'setup', 'touch', 'book'):
            x, y, z = map(int, coordinates)
            send('time set day', 'weather clear')
            platform()
        if event == 'map':
            send('gamemode survival HorizonProbe', 'clear HorizonProbe',
                 'give HorizonProbe minecraft:map 1' if p >= 47 else 'give HorizonProbe 395 1')
        elif event == 'book':
            send('gamemode survival HorizonProbe', 'clear HorizonProbe',
                 f'tp HorizonProbe {x+0.5} {y}.0 {z+0.5}',
                 'give HorizonProbe minecraft:writable_book 1' if p >= 47 else 'give HorizonProbe 386 1')
        elif event == 'merchant':
            trader = 'minecraft:villager' if p >= 315 else 'Villager'
            if p >= 477:
                attributes = ' {VillagerData:{profession:"minecraft:farmer",level:2,type:"minecraft:plains"}}'
            else:
                emerald, stone = ('"minecraft:emerald"', '"minecraft:stone"') if p >= 47 else ('388s', '1s')
                attributes = (' {Profession:0,Age:0,NoAI:1b,Offers:{Recipes:[{buy:{id:' + emerald
                              + ',Count:1b,Damage:0s},sell:{id:' + stone + ',Count:1b,Damage:0s},maxUses:10}]}}')
            send('clear HorizonProbe', f'summon {trader} {x+0.5} {y} {z+2.5}{attributes}')
        elif event == 'touch':
            pig = 'minecraft:pig' if p >= 315 else 'Pig'
            attributes = ' {NoAI:1b}' if p >= 47 else ''
            send('gamemode survival HorizonProbe', 'clear HorizonProbe',
                 f'tp HorizonProbe {x+0.5} {y}.0 {z+0.5}',
                 'give HorizonProbe minecraft:wooden_sword 1' if p >= 47 else 'give HorizonProbe 268 1',
                 f'summon {pig} {x+0.5} {y} {z+2.5}{attributes}')
        elif event == 'arena':
            if p >= 774:
                send('gamerule minecraft:natural_health_regeneration false',
                     'gamerule minecraft:spawn_mobs false')
            else:
                send('gamerule naturalRegeneration false', 'gamerule doMobSpawning false')
            for name, dz in zip(PROFILES, (0, 2, -2)):
                send(f'gamemode survival {name}', f'clear {name}',
                     f'tp {name} {x+0.5} {y}.0 {z+dz+0.5}')
                if name != 'NclrTarget':
                    command(f'give {name} minecraft:wooden_sword 1' if p >= 47
                            else f'give {name} 268 1')
        elif event == 'shield':
            command('give NclrGuard minecraft:shield 1')
        elif event == 'setup':
            pig = 'minecraft:pig' if p >= 315 else 'Pig'
            attributes = ' {NoAI:1b}' if p >= 47 else ''
            send('gamemode creative HorizonProbe', 'clear HorizonProbe',
                 f'setblock {x} {y} {z+2} chest', f'tp HorizonProbe {x+0.5} {y}.0 {z+0.5}',
                 'give HorizonProbe minecraft:stone 32' if p >= 47 else 'give HorizonProbe 1 32',
                 f'summon {pig} {x-0.5} {y} {z+0.5}{attributes}')
        elif event == 'move':
            if p >= 393:
                command(f'execute positioned {x+0.7} {y} {z+0.5} if entity '
                        '@a[name=HorizonProbe,distance=..0.04] run say nclr_moved')
            else:
                command('tp HorizonProbe ~ ~ ~')
            if p >= 47:
                stack = 'id:"minecraft:stone",count:2' if p >= 766 else 'id:"minecraft:stone",Count:2b'
                item = 'minecraft:item' if p >= 315 else 'Item'
                command(f'summon {item} {x+0.7} {y} {z+0.5} ' + '{Item:{' + stack + '}}')
        elif event == 'death' or (event == 'overworld' and p < 477):
            send('gamemode survival HorizonProbe',
                 'kill HorizonProbe' if p >= 47 else 'effect HorizonProbe 7 1 10')
        elif event == 'nether':
            send('gamemode creative HorizonProbe')
            if p >= 477:
                command(f'execute in minecraft:the_nether run tp HorizonProbe {x+0.5} 90 {z+0.5}')
            else:
                portal()
        elif event == 'overworld':
            command(f'execute in minecraft:overworld run tp HorizonProbe {x+0.5} {y} {z+0.5}')
        else:
            raise ValueError(f'Unrecognized fixture event {event}')

    return apply


def exercise(args, version, port, command, folder, combat):
    apply = fixture_commands(VERSIONS[version], command)
    env = dict(os.environ, TMPDIR=str(folder) + os.sep)
    if args.case == 'engine':
        cmd = [args.engine, '--ignored', '--exact', ENGINE_TEST, '--nocapture']
        env.update(HORIZON_TEST_RESOURCES=str(args.assets), HORIZON_OLDER_SERVERS='1',
                   NCLR_TEST_PORT=str(port), NCLR_TEST_PROTOCOL=str(VERSIONS[version]),
                   RUST_MIN_STACK='67108864', HOME=str(folder))
    else:
        cmd = [args.probe, str(port), str(VERSIONS[version]), args.assets / 'registries.json']
        if combat or args.case in ('menus', 'records'):
            cmd.append('--' + args.case)
    proc = subprocess.Popen(cmd, cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, errors='replace', env=env)
    deadline = threading.Timer(150 if args.case == 'engine' else 75, stop_process, args=(proc,))
    deadline.start()
    report = folder / 'acceptance.log'
    summary = None
    try:
        with report.open('w') as log:
            for line in proc.stdout:
                log.write(line)
                log.flush()
                if line.startswith('FIXTURE '):
                    apply(line)
                if line.startswith(('RESULT ', 'COMBAT ', 'ENGINE ', 'MENUS ', 'RECORDS ')):
                    summary = line.rstrip()
        if proc.wait() != 0 or not summary:
            raise RuntimeError(f'Acceptance failed, see {report}')
    finally:
        deadline.cancel()
        stop_process(proc)
        proc.stdout.close()
    return summary


def client(args, folder, jobs, enabled=True, refusal_port=None):
    env = dict(os.environ, NCLR_TEST_ASSETS=str(args.assets), NCLR_TEST_LOOPBACK=jobs,
               HORIZON_OLDER_SERVERS='1' if enabled else '0', TMPDIR=str(folder) + os.sep)
    env.pop('NCLR_TEST_REFUSAL_PORT', None)
    if refusal_port is not None:
        env['NCLR_TEST_REFUSAL_PORT'] = str(refusal_port)
    report = folder / ('client.log' if enabled else 'disabled.log')
    with report.open('w') as log:
        result = subprocess.run([args.client, '--ignored', '--exact', LOOPBACK_TEST, '--nocapture'],
                                cwd=folder, env=env, stdout=log, stderr=subprocess.STDOUT, timeout=240)
    log = report.read_text(errors='replace')
    lines = [s.strip() for s in log.splitlines() if s.startswith('CLIENT ')]
    count = (len(jobs.split(',')) * 2) if enabled else 1
    if result.returncode or len(lines) != count or '1 passed' not in log:
        raise RuntimeError(f'Client test failed, see {report}')
    if refusal_port is not None:
        if 'REFUSED protocol=777 target=763' not in log:
            raise RuntimeError(f'Missing version rejection, see {report}')
        lines.insert(0, 'refused=777->763')
    return ' '.join(lines)


def run_case(args, case, version, folder):
    if case == 'switch':
        with server(args, '26.3', server_file(args, '26.3'), folder / 'native') as (a, _), \
                server(args, '1.20.1', server_file(args, '1.20.1'), folder / 'old', offset=1) as (b, _):
            trip = client(args, folder, f'{a}/777,{b}/763,{a}/777', refusal_port=b)
            disabled = client(args, folder, f'{a}/777', enabled=False, refusal_port=b)
        return f'{trip} disabled={disabled}'
    jar = server_file(args, version)
    protocol = VERSIONS[version]
    if case == 'reports':
        generate_reports(args, version, jar, protocol)
        return 'registry reports generated'
    if case == 'verify':
        return 'JAR verified'
    combat = case == 'combat'
    with server(args, version, jar, folder, combat) as (port, command):
        if case == 'client':
            return client(args, folder, f'{port}/{protocol}')
        return exercise(args, version, port, command, folder, combat)


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', choices=['verify', 'reports', 'game', 'combat', 'menus', 'records', 'client', 'engine', 'switch'])
    parser.add_argument('versions', nargs='*', help='version strings, e.g. 1.8.9 1.9 26.3 or all')
    parser.add_argument('--work-dir', required=True, type=Path, help='dedicated disposable test folder')
    parser.add_argument('--accept-eula', action='store_true',
                        help='confirm agreement to https://aka.ms/MinecraftEULA for the local servers')
    parser.add_argument('--offline', action='store_true', help='only use the verified local JAR cache')
    parser.add_argument('--assets', type=Path, help='26.3 assets folder containing registries.json')
    parser.add_argument('--probe', type=Path, help='built nclr_acceptance example executable')
    parser.add_argument('--client', type=Path, help='built horizon-client-lib test executable')
    parser.add_argument('--engine', type=Path, help='built horizon-client game test executable')
    parser.add_argument('--port', type=int, default=34810, help='loopback port, switch uses the next one too')
    for number in (8, 21, 26):
        parser.add_argument(f'--java{number}', default=os.getenv(f'JAVA{number}', 'java'))
    args = parser.parse_args()
    if not args.accept_eula:
        parser.error('Please read the Minecraft EULA first. Use --accept-eula only if you agree.')
    if not 1024 <= args.port <= 65534:
        parser.error('expected 1024 <= port <= 65534')
    if args.case == 'switch':
        if args.versions:
            parser.error('switch always tests 26.3, 1.20.1, then 26.3')
        args.versions = ['switch']
    elif args.versions == ['all']:
        args.versions = list(PINS)
        if args.case == 'reports':
            args.versions = [v for v in PINS if 393 <= VERSIONS[v] <= 764 and v != '1.20']
    elif not args.versions or any(v not in PINS for v in args.versions):
        parser.error('specify supported version(s) or all')
    if len(set(args.versions)) != len(args.versions):
        parser.error('duplicate version')
    if args.case == 'reports' and any(not 393 <= VERSIONS[v] <= 764 for v in args.versions):
        parser.error('reports require 1.13 through 1.20.2')
    if args.case not in ('verify', 'reports'):
        if not args.assets or not (args.assets / 'registries.json').is_file():
            parser.error('missing --assets with a 26.3 registries.json')
        args.assets = args.assets.resolve()
        option = 'client' if args.case in ('client', 'switch') else 'probe'
        if args.case == 'engine':
            option = 'engine'
            if not (args.assets / 'facts.json').is_file():
                parser.error('engine requires full NCLR assets, including facts.json')
        exe = getattr(args, option)
        if not exe or not exe.is_file() or not os.access(exe, os.X_OK):
            parser.error(f'provide an executable file via --{option}')
        setattr(args, option, exe.resolve())
    args.work_dir = args.work_dir.resolve()
    args.work_dir.mkdir(parents=True, exist_ok=True)
    return args


def main():
    args = parse_args()
    run = Path(tempfile.mkdtemp(dir=args.work_dir, prefix=f'run-{args.case}-'))
    record(args.work_dir, f'RUN {run.name} {" ".join(args.versions)}')
    print(f'Local test resources: {run}', flush=True)
    failed = []
    with (run / 'summary.log').open('w') as log:
        for version in args.versions:
            try:
                result = run_case(args, args.case, version, run / version)
                message = f'PASS {version} {result}'
            except Exception as error:
                failed.append(version)
                message = f'FAIL {version} {error}'
            print(message, file=log, flush=True)
            print(message, flush=True)
    print(f'{len(args.versions)-len(failed)} passed, {len(failed)} failed', flush=True)
    return int(bool(failed))


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    sys.exit(main())
