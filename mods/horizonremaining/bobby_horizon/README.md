<p align="center">
  <img src="docs/images/icon.png" width="128" height="128" alt="Bobby Horizon icon">
</p>

<h1 align="center">Bobby Horizon</h1>

<p align="center">
  Client-side chunk cache for <a href="https://github.com/horizon-rust/horizon">Horizon</a>
  (Minecraft Java 26.3 in Rust).<br>
  Keeps the chunks you have seen on a server so they stay visible past the server's view distance.
</p>

---

Many servers send only a few chunks around you. Bobby Horizon saves every chunk the server sends on
your computer. When you come back near it, the saved copy is shown until the server sends the real one.
The far terrain stays visible, as real blocks, even on servers with a short view distance.

It is a native Horizon mod written in Rust, inspired by [Bobby](https://github.com/Johni0702/bobby)
for Fabric. It shares no code with the original.

<p align="center">
  <img src="docs/images/how-it-works.svg" alt="The server sends the chunks near you; Bobby Horizon keeps a wider ring from its cache">
</p>

<!--
  Screenshots: put them in docs/images/ and list them here, for example:
  <p align="center"><img src="docs/images/before.png" width="45%"> <img src="docs/images/after.png" width="45%"></p>
-->

## Features

- **Real chunks, not a preview.** Saved chunks keep their blocks, biomes and light. Chests, signs, beds,
  banners and other block entities are saved too.
- **Per server and per world.** The cache is kept by server address, dimension and world seed, so
  worlds behind one proxy (a lobby and a survival world, for example) never mix.
- **The server always wins.** A saved chunk is replaced as soon as the server sends the real one, and
  is never saved again over it.
- **Light on your computer.** Chunks load a few per frame, closest first. Cache files are written in
  32×32-chunk regions, compressed with zlib (about 7 KiB per chunk).
- **Cleanup.** Optionally delete chunks you have not seen for a number of days.

## Requirements

- Horizon **Nightly**, the exact build the release names. Native mods are compiled for one game build;
  each release of this mod says which Nightly it is for.
- Native mods turned on in the launcher. Native mods run unsandboxed, with your rights; read the
  source before you install any native mod.
- On servers: Bobby Horizon only shows what the server already sent you, but some servers forbid mods
  that keep or extend the terrain you see, and an anticheat may flag them. Check the server's rules first.

## Install

**From the launcher:** open **Mods > Add from GitHub** and paste `https://github.com/zclut/bobby-horizon`. Or from a
terminal:

```sh
horizon-launcher mods add-github https://github.com/zclut/bobby-horizon --trust-native-code
horizon-launcher native-build
```

**By hand:** download `bobby_horizon-<version>.hmod` from the release that matches your Nightly, then:

1. Copy it into `horizon-native-mods/` in your game folder (the folder with `options.txt`).
2. Add the line `mod.bobby_horizon:true` to `horizon-mods.txt` in the same folder.
3. Run `horizon-launcher native-build`.

## Settings

In game: **Options > Mods > Bobby Horizon**.

| Setting | Default | What it does |
| --- | --- | --- |
| Keep chunks | Off | Turns the mod on or off. Off until you turn it on: check the server's rules first. |
| Distance | 32 | How far (in chunks) saved chunks are shown. Your render distance is still the limit. |
| Delete unused chunks after (days) | 0 (never) | Deletes chunks you have not seen for that many days, when you join the server. |

The cache is in `horizon-mod-data/bobby_horizon/` in your game folder, one folder per server. To
clear it, delete that folder while the game is closed.

## Building

You need Rust and [`cargo-horizon-mod`](https://github.com/horizon-rust/horizon/tree/main/crates/cargo-horizon-mod).
The scripts in `tools/` install it in its own folder (`~/.bobby-horizon-tools`) and remove it again:

```sh
tools/install-horizon-tools.sh                 # install cargo-horizon-mod
source tools/horizon-env.sh                    # use it in this shell
cargo horizon-mod check                        # check the mod crate
horizon-launcher native-build . --instance <instance>   # compile it into the game
cargo horizon-mod build                        # pack target/horizon-mod/bobby_horizon.hmod
tools/uninstall-horizon-tools.sh --dry-run     # see what uninstalling would remove
```

The mod pins one Horizon build in `horizon-mod.toml` (`[native] horizon`). To move to another Nightly:
`cargo horizon-mod update --horizon <build commit>`. `tools/latest-nightly.py` prints the newest
Nightly that has an SDK.

### Releases

The **Release for a Nightly** workflow (`.github/workflows/release.yml`) runs every Monday. When a newer
Nightly with a served SDK is out, it moves the pin, bumps the patch version, checks the mod crate, packs
the `.hmod` and makes a **draft** release. CI can't compile the mod into the game (that needs a game
prepared from a Minecraft copy), so compile and try it locally on that Nightly
(`horizon-launcher native-build .`), then publish the draft. Run the workflow by hand from the Actions
tab to pick a Nightly; a version with no release yet for the pin already on `main` is published at once.
Publishing a release on Horizon's registry: [docs/publishing.md](docs/publishing.md).

## How it works

| Part | Where |
| --- | --- |
| Captures each chunk as it leaves, keeps the ones within the distance, injects cached chunks | `src/game_side/bobby.rs` (game-side module) and `src/mixins/` |
| Region files, cache paging and cleanup | `src/cache.rs` |
| Hand-off between the game side and the mod's hooks | `src/bridge.rs` |
| Hooks, settings and translations | `src/lib.rs`, `src/settings.rs`, `assets/bobby_horizon/lang/` |

Chunks are stored with Horizon's own save codec, so a cached chunk is read back exactly as it was
written.

## Credits

- [Bobby](https://github.com/Johni0702/bobby) by Johni0702, the Fabric mod that inspired this one.
- [Horizon](https://github.com/horizon-rust/horizon) and its modding API.

## License

GNU Lesser General Public License, version 3 or (at your option) any later version
(`LGPL-3.0-or-later`), the same license as Bobby. See [LICENSE.LESSER](LICENSE.LESSER) and
[LICENSE](LICENSE) (the GPL it builds on).
