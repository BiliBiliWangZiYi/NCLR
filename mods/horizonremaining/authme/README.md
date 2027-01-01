# Auth Me (Horizon Rust port)

Exact 1:1 Rust translation of [Auth Me](https://github.com/axieum/authme)
(upstream Java, MIT, v9.3.0+26.3, master @78db0f5), by axieum.

Ported for the Horizon client by sparticle. Upstream credit: axieum (MIT).

- The fabric entrypoint `AuthMeFabric` maps to the carrier's client-init hook
  (`authme::on_initialize`): old `config/authme.json5` migration, then
  `AuthMe::init()`.
- The Mojang/Fabric auth chain (`MicrosoftUtils`: browser auth-code login with
  a local callback server, the Microsoft -> Xbox -> XSTS -> Minecraft token
  chain, profile fetch) is carried 1:1 with HTTP host seams.
- GUI: the five auth screens (`AuthScreen` base, `OfflineAuthScreen`,
  `AuthMethodScreen`, `MicrosoftAuthScreen`) plus the draggable
  `AuthButtonWidget` on the multiplayer screen, ported 1:1 with host seams.
- Mixins: the five accessors (`JoinMultiplayerScreen`, `ReportingContext`,
  `SplashManager`, `RealmsAvailability`, `RealmsClient`, `Minecraft`
  offline-developer-mode), the relogin buttons on the Realms generic-error and
  disconnected screens (upstream's user-related key classifiers verbatim), and
  the multiplayer-screen auth button, all carried 1:1.
- The ModMenu/resourcefulconfig config screen joins the config-screen batch
  later, as with the other ports.

Build: `cargo test` (25 tests). Package: `tools/package.py` (source-only
`.hnmod`, pinned to Horizon revision 3fb4c3138e0c5d8fdd2fdb555cf31368e8897497).

## Mod API wiring (SDK f00125f61f, api 0.2)

- `register` holds the original's config fields as settings on Horizon's
  Options > Mods page, same defaults as the annotated statics: the auth
  button position and draggable flag, the Microsoft OAuth callback port.
  The string/enum fields (prompt, URLs, client id, last username) stay in
  the config file seam.
- `client_setup` runs the fabric entrypoint 1:1 with
  AuthMeFabric.onInitialize (the old `config/authme.json5` migration, then
  `AuthMe#init()`), then syncs the settings into the live config cells the
  mixins and screens read (upstream's mutable statics).
- Gaps, tracked: the five auth screens and the draggable auth button on the
  multiplayer screen are host seams waiting on a screen-widget hook in the
  mod API (the original's JoinMultiplayerScreen mixin and the
  resourcefulconfig config screen); the Microsoft token chain's HTTP is a
  host seam until the carrier exposes an outbound HTTP hook.
