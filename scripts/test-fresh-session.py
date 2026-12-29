#!/usr/bin/env python3
"""Compile the real session cells, launcher state machine and account accessors on a host."""
from pathlib import Path
import argparse
import os
import subprocess
import tempfile

def main():
    args = argparse.ArgumentParser()
    args.add_argument('engine', type=Path, help='prepared Horizon directory')
    root = args.parse_args().engine / 'crates'
    def read(crate, file):
        return (root / ('horizon-' + crate) / 'src' / file).read_text(encoding='utf-8')
    def fragment(source, start, end):
        a = source.index(start)
        return source[a:source.index(end, a)]
    entry = fragment(read('client', 'entry.rs'), 'pub mod ios_launcher {', '/// Validated startup state')
    auth = fragment(read('client-render', 'auth.rs'), 'static CURRENT:', '/// The longest wait')
    stack = fragment(read('guest-stack', 'lib.rs'), 'static MOBILE_BYTES:', '/// Spawn guarantees')
    cells = read('core', 'session.rs')
    # Exercise the iOS implementation on non-Apple CI without spoofing the target OS.
    cells = cells.replace('target_os = "ios"', 'nclr_mobile_test')
    suite = r"""
extern crate self as horizon_core;
use std::sync::{Arc, Barrier};
struct AuthSession { name: String, yggdrasil_api: Option<String> }
const GUEST_STACK_BYTES: usize = 128 * 1024 * 1024;
const HOST_HEADROOM: usize = 8 * 1024 * 1024;

#[test]
fn swap_accounts_packs_and_budget() {
    static STORE: session::Slot<Vec<u8>> = session::Slot::new();
    static MOD_ID: session::Published<String> = session::Published::new();
    static CACHE: session::Slot<String> = session::Slot::new();
    for i in 0..100 {
        let name = format!("player-{i}");
        let stack = [32, 128, 64][i % 3];
        // This test runs alone in a disposable single-threaded test process.
        unsafe { std::env::set_var("NCLR_GUEST_STACK_MIB", stack.to_string()) };
        refresh_ios_budget();
        assert_eq!(guest_bytes(), stack * 1024 * 1024);
        assert!(game_account().is_none() && current().is_none());
        assert!(STORE.get().is_none() && MOD_ID.get().is_none());
        let login = match i % 3 {
            0 => None,
            _ => {
                set_current(AuthSession { name: name.clone(), yggdrasil_api: (i%3 == 1).then(String::new) });
                assert_eq!(current().is_some(), i%3 == 2);
                let user = game_account().unwrap();
                assert_eq!(user.name, name);
                Some(Arc::downgrade(&user))
            }
        };
        if i % 2 == 0 {
            MOD_ID.set(name.clone()).unwrap();
            assert!(MOD_ID.set("duplicate".into()).is_err());
            assert_eq!(MOD_ID.get().unwrap(), &name);
        }
        STORE.set(vec![1; 1024 * 1024]).unwrap();
        let weak = Arc::downgrade(&STORE.get().unwrap());
        assert!(STORE.set(Vec::new()).is_err());
        assert_eq!(*CACHE.get_or_init(|| name.clone()), name);
        session::finish();
        session::finish();
        assert!(weak.upgrade().is_none());
        assert!(login.is_none_or(|login| login.upgrade().is_none()));
    }

    STORE.set(vec![42]).unwrap();
    let gate = Arc::new(Barrier::new(2));
    let other = gate.clone();
    let first = std::thread::spawn(move || {
        let old = STORE.get().unwrap();
        other.wait();
        other.wait();
        assert_eq!(old[0], 42);
    });
    gate.wait();
    session::finish();
    STORE.set(vec![43]).unwrap();
    gate.wait();
    first.join().unwrap();
    assert_eq!(STORE.get().unwrap()[0], 43);
    session::finish();
}
"""
    with tempfile.TemporaryDirectory() as temp:
        src = Path(temp) / 'sessions.rs'
        binary = src.with_suffix('.exe' if os.name == 'nt' else '')
        src.write_text('mod session {\n' + cells + '\n}\n' + entry + auth + stack + suite, encoding='utf-8')
        subprocess.run(['rustc', '--test', '--edition=2024', '--cfg', 'nclr_mobile_test',
                        '--cfg', 'feature="mobile-verifier"', str(src), '-o', str(binary)], check=True)
        subprocess.run([str(binary), '--test-threads=1'], check=True)

if __name__ == '__main__':
    main()
