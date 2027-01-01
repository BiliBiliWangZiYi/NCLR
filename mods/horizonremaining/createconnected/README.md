# Create: Connected (Horizon port)

Clean-room rewrite of Create: Connected by Lysine
(https://github.com/hlysine/create_connected), AGPL-3.0-or-later.

Slices 1–16 (0.1.14): the shear pin and the crank family with its handle
side, its preferred facing axis and its waterlogged state, the gearbox
derivatives (cross connector, parallel gearbox, six-way gearbox, kinetic
bridge) as kinetic junctions with their lateral relay, the encased cross
connector variants, the wrench's own axis turn on the cross family and the
pillar gearboxes, the sneak-wrench dismantle of the junctions (the bridge
destination retargets its source), and the vertical item variants of both
gearboxes with upstream's drop mapping.

- **Shear pin** — a coaxial connector bound to the whole landed
  `create_reborn` kinetic set. It mirrors the speed class of a coaxial parent
  neighbour: axial blocks (`shaft`, `cogwheel`, `large_cogwheel`, the encased
  variants, `clutch`, `gearshift`, `gearbox`, `sequenced_gearshift`,
  `large_water_wheel`, `crushing_wheel`) by their `axis`, the
  dispenser-template blocks (`creative_motor`, `hand_crank`, `water_wheel`,
  `speedometer`, `stressometer`, `mechanical_saw`, `mechanical_press`,
  `basin`, `deployer`, `encased_fan`) by their `facing`, belt/chain runs along
  their run axis, and the `millstone` around its fixed vertical axis.
  Its upstream recipe (cut from a shaft on a mechanical saw) is blocked on the
  parent's compiled sawing table (no registerable recipe type) and its
  overstress snap on the absent stress model.
- **Crank wheels** (`crank_wheel`, `large_crank_wheel`) — player-driven kinetic
  sources. A right-click arms a 100-tick turn window that carries `fwd` speed
  to a coaxial neighbour; the window expiry drains the line back to `stop`.
  Crafted from `create_reborn:hand_crank` + `create_reborn:cogwheel` /
  `large_cogwheel`. Placement derives both the rotation `axis` and the handle
  side `facing` from the clicked face (upstream `CrankWheelBlock
  .getStateForPlacement`); when an adjacent cogwheel reports a rotation axis
  different from the side it sits on, that axis is preferred and the handle
  side takes the sign opposite the nearest look direction (upstream
  `getPreferredFacing`, bypassed while sneaking). Both wheels are
  waterloggable as upstream's `SimpleWaterloggedBlock`: placed into water they
  keep it, an empty bucket drains one into a water bucket and a water bucket
  fills a dry one, and removing a waterlogged wheel leaves its water.
- **Gearbox derivatives** (`cross_connector`, `parallel_gearbox`,
  `six_way_gearbox`, `kinetic_bridge`) — kinetic junctions the shear pin's
  connection walks through: the cross connector passes it perpendicular to its
  axis and isolates the axis, the parallel gearbox relays it between its shaft
  faces and the six-way between any two of its six faces (each inverted by
  upstream's axis-direction rule), and the kinetic bridge pair carries it
  along the facing axis (the source owns the destination it points at and the
  halves go together). Each crafts from the parent's own items.
- **Encased cross connector** (`andesite_encased_cross_connector`,
  `brass_encased_cross_connector`) — the cross connector with a casing around
  it (upstream `EncasableBlock`/`EncasedBlock`): a click with
  `create_reborn:andesite_casing` or `create_reborn:brass_casing` encases it in
  place, keeping the axis and consuming one casing; it forwards exactly as the
  plain cross does; its loot drops the plain cross; a sneak click with
  `create_reborn:wrench` strips the casing back.
- **Wrench turn** — a non-sneak click with `create_reborn:wrench` on the plain
  or encased cross connector, or on a parallel or six-way gearbox, turns its
  `axis` 90° around the clicked face's axis (upstream
  `IWrenchable.getRotatedBlockState`): a click on the block's own axis keeps
  it, any other face swaps in the third axis. The turned cross forwards what it
  isolated before, the turned gearbox relays from what was its axis face, and a
  second click turns both back. The bridge pair answers PASS to the wrench and
  never turns.
- **Sneak-wrench dismantle** — a sneak click with `create_reborn:wrench` on a
  junction destroys it (upstream `IWrenchable.onSneakWrenched`, inherited by
  the cross, both gearboxes and both bridge halves): a survival player's drop
  goes into their inventory, a creative player gets none. A bridge destination
  retargets its still-valid source, so the pair goes with exactly one item. The
  non-sneak click still turns the cross's axis (and never dismantles), and on
  the encased variant a sneak wrench still strips the casing.
- **Vertical gearbox items** (`vertical_parallel_gearbox`,
  `vertical_six_way_gearbox`) — the other item form of the two gearboxes,
  matching upstream `ParallelGearboxBlock`/`SixWayGearboxBlock.getDrops`: a
  horizontal block (`axis=x|z`) drops the vertical item variant while a
  vertical one (`axis=y`) drops the block itself, so the axis alone decides
  between the two items. Each variant places its gearbox.

See `notes.md` for the parent-binding table and coverage.

Every texture, model and lang file is regenerated by `tools/gen_assets.py`;
zero bytes come from the upstream jar. Build with
`cargo horizon-mod build`; run `tools/e2e.sh` against a launcher-built game.
