# smooth_gui (Horizon mod)

An unofficial, independent Horizon port of [Smooth GUI](https://github.com/Ezzenix/SmoothGui)
(MIT (c) Ezzenix), as a native mod. Not affiliated with Ezzenix. No code, assets,
textures or lang files from the original Java mod are included; this is a Rust
reimplementation of the logic core.

## What is ported (1:1)

- `config/EasingStyle.java`: all ten styles with their exact formulas
  (`FLAT`, `SINE`, `QUAD`, `CUBIC`, `QUART`, `QUINT`, `EXPO`, `CIRC`, `BACK`,
  `ELASTIC`), `apply` and `applyReverse`.
- `config/AnimationDirection.java`, `config/ScreenMode.java` (ON, OFF,
  DEFAULT, with `next()` cycling).
- `config/ModConfig.java`: every field, default and range, plus
  `getScreenMode`/`nextScreenMode` on the sets of force-enabled and
  force-disabled screens.
- `SmoothGui.java`'s static logic core: the blocked-screen lists, the
  timestamps, `onRender`, `onScreenChanged` (curios-compat branches
  included), `getAlphaSince`, `calculateDisplacement` (upstream multiplies
  the scale twice; the port keeps that), `getAppliedDisplacement`,
  `shouldAnimateScreen`, `push`/`pop`/`wrap`/`wrapInverse`.

The config fields register as Horizon settings (Options > Mods), same
defaults and ranges; `/smoothgui` (short form `/sg`) reads and writes them.

## What is not wired yet

The client mod API has no screen callback surface: no `onRender`,
`onScreenChanged`, or a graphics push/pop around screen drawing, and no
`AbstractContainerScreen`/`AbstractSelectionList`/`Minecraft.level` facts.
Those ports take the facts as parameters and run their tests; the seams stay
in `runtime.rs`'s module doc. Nothing of this is visible in game yet.

## Licence

MIT. The port of the logic core carries the upstream MIT licence
(Ezzenix), reproduced in `LICENSE`.
