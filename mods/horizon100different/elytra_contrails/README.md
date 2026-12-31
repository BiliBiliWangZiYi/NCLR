# Elytra Contrails for Horizon

Contrails from your elytra's wingtips, and twirls in flight. This is a Horizon port of
[Elytra Contrails](https://modrinth.com/mod/elytra-contrails-mod) by dbrighthd
([source](https://github.com/dbrighthd/elytratrails)), under the same license, MPL-2.0. The trail
mechanics, the presets, the trail textures and the twirls are dbrighthd's; this is the Rust code
that brings them to Horizon.

## What it does

- Two trails follow the wingtips of every player who glides with elytra. They taper in and out,
  fade with age, curve smoothly between their points and stay where the wings really are: the
  wingtips move as the wings spread and as the angle of attack changes, as in the original.
- Every setting of the original is on **Options > Mods > Elytra Contrails**, for your own trail
  and for other players' trails: width, duration, colour and opacity (each side apart if you like),
  flag textures, glow, wireframe, fades, speed and angle-of-attack effects, wind, splines, and the
  twelve built-in presets.
- With the mod on the server too, each player's trail looks to everyone as they set it, within the
  limits each player sets for others' trails. Game rules `elytra_contrails:enable_trails` and
  `elytra_contrails:enable_twirls` turn that off on a server.
- **Twirls**: set the keys on Options > Controls > Elytra Contrails (unbound at first). A twirl
  rolls your flight with an ease of your choice; other players with the mod see your trail spiral.
  The camera can roll with it.
- Optional: particles around you in fast flight, and trails behind arrows, experience orbs and
  allays (the original's optional packs), each off at first.

## Differences from the original

- During a twirl your player model does not spin (Horizon gives mods no way to turn the player
  model); the trails, the camera roll and the angle of attack follow the twirl as in the original.
- The camera rolls only with twirls about the Y axis (the default): Horizon rolls the camera only
  about the view.
- Settings are on Horizon's mod settings page: colours from a picker plus an opacity slider,
  textures and particles from lists. There is no preset export to files and no "open settings" key.
- No Entity Model Features, CustomPlayerModels, Iris or Flashback support, and no resource-pack
  trail definitions; the arrow, experience-orb and allay trails are built-in toggles.
- The trail is lit by the light at the point where it was left; its transparency changes along it
  in small steps rather than smoothly from vertex to vertex.

## License

MPL-2.0, as the original. See LICENSE.
