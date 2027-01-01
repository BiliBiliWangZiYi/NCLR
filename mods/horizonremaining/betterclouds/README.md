# Better Clouds (Unofficial) for Horizon

An unofficial port of [Better Clouds](https://modrinth.com/mod/better-clouds) by Qendolin and orangishcat to
[Horizon](https://playhorizon.dev). It is not affiliated with or endorsed by the original authors.
Please report problems with this port here, not to them.

It replaces the vanilla clouds with soft volumetric ones that stay in the vanilla style.

![Volumetric clouds under a midday sun](docs/media/clouds.png)

## Features

- Clouds made of many small cubes that drift with the wind and fade out in the distance.
- Colours for day, sunset, night, sunrise, rain and thunder, with halos around the sun and moon.
- A settings screen with live changes, presets and a colour picker, in English and Russian.
  Open it from **Options > Mods > Better Clouds > Config**.

## Install

Needs Horizon **Nightly 2026-12-06 (`11cd443`)**. This is a native mod, so it works on that exact build only.

1. Download `betterclouds.hmod` from the latest release.
2. Put it in your profile's `horizon-native-mods/` folder and turn the mod on in Horizon Launcher.
3. Choose **Build and play** and accept the native code prompt. Native mods run with your rights, so install
   only ones you trust.

The cloud distance follows the game's **Cloud Distance** video setting.

## Known limitations

- **Glass and water seen from below the clouds look wrong.** Horizon `11cd443` only lets a mod draw after
  translucent blocks. With Improved Transparency on, clouds show in front of glass, water and rain;
  with it off, clouds behind glass or water are cut out. From above the clouds it looks right.
- **With an Iris shader pack the mod steps aside** and you get the pack's own clouds.
- Not compared side by side with the original in game. The noise and cloud placement maths are covered
  by unit tests against values from the original.

## Performance

Not slower than vanilla clouds in Horizon's `standard` benchmark. Median average FPS of three runs per
scene, four scenes (Radeon 760M laptop, 1280x720, render distance 15, Improved Transparency on, no shader pack):

| Cloud Distance | Vanilla clouds | Better Clouds |
|---|---|---|
| 32 | 205 to 338 | 199 to 355 |
| 128 | 182 to 293 | 195 to 331 |

Flying while looking up at the sky it was not slower either, and memory stayed level over a 10-minute
looped flight. Other hardware and views will differ.

## Credits and license

- Original mod: [Better Clouds](https://github.com/Qendolin/better-clouds) by Qendolin and orangishcat.
- The code is under [MPL-2.0](LICENSE), as the original.
- The files in `assets/` come from the original and are under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/); some were adapted, the shaders for `wgpu`.
- The icon is this port's own, not the original's logo.
- The project was started with [Hopper](https://usehopper.dev) and written with the help of AI agents.

## Support

If you like the port, you can [support me on DonationAlerts](https://www.donationalerts.com/r/sivorytks).
