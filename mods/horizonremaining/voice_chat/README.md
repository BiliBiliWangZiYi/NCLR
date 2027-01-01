> **WASM build notes (NCLR):** `getrandom 0.2` no longer enables its `js` feature on WASM, and `cpal` remains non-WASM only. On `wasm32-unknown-unknown`, `getrandom` uses the vendored no-JS backend and returns `Error::UNSUPPORTED` explicitly — no `wasm-bindgen` imports and no weak PRNG fallback. Because the engine exposes no general CSPRNG import (`media_nonce` is restricted to `ClientSetup`/`World` phases), AES-GCM encryption for outgoing voice datagrams cannot obtain a fresh random IV on WASM: `Link::write` returns an error and the worker skips sending that datagram rather than reusing or faking IVs. The worker's `std::net::UdpSocket` transport also cannot open a socket on `wasm32-unknown-unknown`, so live voice sessions cannot start there. Native non-WASM builds use the OS CSPRNG and real UDP sockets unchanged.

<p align="center">
  <img src="icon.png" alt="Voice Chat microphone icon" width="128">
</p>

<h1 align="center">Voice Chat</h1>

<p align="center">
  An unofficial native client for the Simple Voice Chat protocol on Horizon.
</p>


## Features

- Simple Voice Chat 2.6.x and 2.7.x protocol support.
- Proximity audio with distance attenuation and stereo positioning.
- Push-to-talk, dB or speech-based voice activation, optional RNNoise noise suppression, and automatic microphone gain.
- Microphone loopback and speaker tests with the selected devices and processing settings.
- Server-permitted WAV recording with separate microphone and remote-source tracks.
- Password-protected groups, group types, a member roster, and player invitations.
- Per-player and per-source volume controls, including compatible modded audio sources and Simple Voice Chat volume categories.
- Speaking indicators, player heads, and group icons in the HUD.
- Optional shortcuts for settings, groups, player volumes, and HUD visibility in Horizon's controls.
- Adjustable output buffering, packet reordering, and normal, reduced, or disabled spatial audio.
- Interface localization in English, Russian, Ukrainian, German, Spanish, French, Brazilian Portuguese, Simplified Chinese, Polish, and Italian.

## Interface

Press **V** to open the voice controls

![Voice Chat main menu with a four-player group roster](docs/screenshots/main.png)

<details>
<summary><strong>Settings, groups, and volume controls</strong></summary>

**Settings** – select audio devices, adjust voice levels and the activation threshold, and review hotkeys.

![Audio settings and activation meter](docs/screenshots/settings.png)

**Groups** – see your current group, its members, and other available groups.

![Current and available voice groups](docs/screenshots/groups.png)

**Create group** – set a name, an optional password, and how the group interacts with nearby players.

![Group creation form](docs/screenshots/create-group.png)

**Player volumes** – search players and audio sources, then adjust each source with a slider.

![Per-player and audio-source volume sliders](docs/screenshots/player-volumes.png)

</details>

## Installation

1. Download the `.hmod` package from the project's releases.
2. Add it to the instance as a native mod in Horizon Launcher.
3. Rebuild the instance. The bundled icons are loaded from the mod's assets automatically.
4. Join a server running Simple Voice Chat and press **V** to open the menu.

Release packages include a minisign signature (`voice_chat.hmod.minisig`). Verify it with the public key in `minisign.pub`:

```sh
minisign -Vm voice_chat.hmod -p minisign.pub
```

The server's voice UDP port must be reachable. A server without Simple Voice Chat cannot provide voice connectivity.

## Privacy and local data

While voice chat is enabled, the microphone remains open for the live level meter, including in push-to-talk mode. In push-to-talk mode, audio is sent only while PTT or Whisper is held, plus a short release tail. Captured audio is written to disk only while you have a recording active and the server permits recording: each recording is saved to `voice_chat/recordings/` in the game directory as aligned WAV tracks for the microphone and remote sources. Disable Voice Chat closes the audio streams and clears queued microphone samples.

Voice traffic uses client-server UDP only, with no peer-to-peer connections. The Simple Voice Chat server selects the voice host and port; an empty voice host falls back to the game server's address.

The local `voice_chat-client.toml` stores audio and interface preferences, selected device names, per-player and category volume overrides, and the negotiated protocol version for each server address. It does not store audio, group passwords, or voice encryption secrets.

## Compatibility

- A server running Simple Voice Chat 2.6.x or 2.7.x is required. The protocol version is negotiated automatically for each server.
- The Simple Voice Chat client mod is not required.
- The package is portable across Horizon Nightlies while the mod API items it uses stay unchanged. The launcher rebuilds it for a newer build when `uses.json` fits that build, so players do not need a new release for every Nightly.
- The Horizon build used for building and checking the project is pinned in `horizon-mod.toml`; move the pin intentionally with `cargo horizon-mod update --horizon nightly` when adopting newer APIs.

CI verifies the pinned build on every change and runs a scheduled compatibility check against the current Nightly.

## Building from source

Run the engine checks:

```sh
cargo test --offline
cargo test --manifest-path src/opus-rs/Cargo.toml --offline
cargo horizon-mod check
```

From the project root, build the package:

```sh
cargo horizon-mod build
```

The resulting package is written to `target/horizon-mod/voice_chat.hmod`.

To check the package against the current Nightly without moving the pin:

```sh
cargo horizon-mod fits --build nightly
```

## Contributing

Open an issue before starting a change, then link it from the pull request.
See [CONTRIBUTING.md](CONTRIBUTING.md) for the contribution, verification,
and AI-assisted development rules.

## Licence

Project code and original assets are available under the [MIT Licence](LICENSE).

The vendored `opus-rs` code is covered by its BSD-3-Clause licence in `COPYING.OPUS`.
Noise suppression uses the BSD-3-Clause licensed `nnnoiseless` Rust port of RNNoise.

Simple Voice Chat is copyright Max Henkel and marked All Rights Reserved. This project is unofficial, is not affiliated with Max Henkel, and does not include Simple Voice Chat's original assets. The name is used only to describe protocol compatibility.
