#!/usr/bin/env python3
"""Local cache regression tests. No network, SDK, engine compilation or live targets."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import build_engine
from build_cache import lock, save, sha
import prepare_horizon as prep


class CacheTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="nclr-cache-test-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "engine"
        self.root.mkdir()
        self.target = self.root.parent / "target"
        self.lib = self.target / "aarch64-apple-ios/release/libhorizon_ios.a"
        self.verifier = self.target / "fast/nclr-wasm-verify"
        self.state = {"tree": "tree", "base": "pin"}
        (self.root / "Cargo.lock").write_bytes(b"lock")

    def test_incremental(self):
        content = {"crates/horizon-ios/src/lib.rs": b"one", "third_party/winit/src/lib.rs": b"two"}
        files = prep.synchronize(self.root, content, {})
        stable, changed = (self.root / p for p in content)
        before = stable.stat().st_mtime_ns
        digest = prep.tree_hash(self.root)
        sentinel = self.root / "target" / "keep"
        sentinel.parent.mkdir()
        sentinel.write_bytes(b"cached")
        self.assertEqual(digest, prep.tree_hash(self.root))
        content["third_party/winit/src/lib.rs"] = b"three"
        files = prep.synchronize(self.root, content, files)
        self.assertEqual(changed.read_bytes(), b"three")
        self.assertEqual(before, stable.stat().st_mtime_ns)
        self.assertNotEqual(digest, prep.tree_hash(self.root))
        del content["third_party/winit/src/lib.rs"]
        prep.synchronize(self.root, content, files)
        self.assertFalse(changed.exists())
        self.assertEqual(sentinel.read_bytes(), b"cached")

    def test_unmanaged_and_modified_sources_survive(self):
        path = self.root / "user.rs"
        path.write_bytes(b"local")
        def refused():
            with self.assertRaises(SystemExit):
                prep.prepare(self.root, None, [], [], "pin")
        refused()
        prep.write_state(self.root, "other", {})
        refused()
        prep.write_state(self.root, "pin", {})
        path.write_bytes(b"local edit")
        refused()
        self.assertEqual(path.read_bytes(), b"local edit")

    def test_lock(self):
        with lock(self.target / ".lock"):
            with self.assertRaises(SystemExit), lock(self.target / ".lock"):
                self.fail("second writer acquired the cache")

    def test_hit_and_invalidation(self):
        original = ["-p", "horizon-ios", "--target", "aarch64-apple-ios", "--profile", "release"]
        def identity(args=original, config="settings"):
            return build_engine.identity(self.root, self.state, config, args)

        for output, args in [(self.lib, original), (self.verifier, build_engine.VERIFY)]:
            output.parent.mkdir(parents=True)
            output.write_bytes(b"fixture")
            save(build_engine.receipt(output), {"inputs": identity(args), "sha256": sha(output)})
        self.assertTrue(build_engine.matches(self.lib, identity()))
        # A --dev launcher can link a verified release library. Only packaging runs.
        with patch.dict(os.environ, RUST_TARGET="aarch64-apple-ios", PROFILE="fast",
                        NCLR_PREFER_RELEASE="1"), patch.object(build_engine, "settings", return_value="settings"), \
             patch.object(build_engine, "ROOT", self.root), patch.object(build_engine.subprocess, "run") as run:
            smoke = self.root / "fixtures/wasm-smoke/wasm_smoke.hmod"
            smoke.parent.mkdir(parents=True)
            smoke.touch()
            build_engine.build(self.root, self.target, self.state, True, lambda: None)
            run.assert_called_once()
            self.assertEqual(run.call_args.kwargs["env"]["PROFILE"], "release")
            self.assertEqual(run.call_args.kwargs["env"]["NCLR_EXPECTED_VERIFIER"], sha(self.verifier))
        for args in (original[:-1] + ["fast"], original + ["--features", "new"],
                     [s.replace("ios", "ios-sim") for s in original]):
            self.assertFalse(build_engine.matches(self.lib, identity(args)))
        self.assertFalse(build_engine.matches(self.lib, identity(config="new SDK")))
        for field in ("base", "tree"):
            with patch.dict(self.state, {field: "changed"}):
                self.assertFalse(build_engine.matches(self.lib, identity()))
        (self.root / "Cargo.lock").write_bytes(b"new lock")
        self.assertFalse(build_engine.matches(self.lib, identity()))
        (self.root / "Cargo.lock").write_bytes(b"lock")
        self.lib.write_bytes(b"changed binary")
        self.assertFalse(build_engine.matches(self.lib, identity()))
        build_engine.receipt(self.lib).write_bytes(b"{")
        self.assertFalse(build_engine.matches(self.lib, identity()))


if __name__ == "__main__":
    unittest.main()
