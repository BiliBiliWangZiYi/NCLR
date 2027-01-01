# Waypoints for Horizon

Waypoints you create, list, edit and see in the world, for Minecraft 26.3 on Horizon.

- **N**: new waypoint where you stand: name, X/Y/Z, dimension, colour, visible or hidden. Enter saves, Tab moves between fields, Esc cancels.
- **M**: the waypoint list, with filters for All / Overworld / Nether / End. Each row shows its colour, name, coordinates, dimension and distance, with **Hide/Show**, **Edit** and **Delete** (click twice) buttons.
- **In the world**: each visible waypoint of your dimension shows its name, its distance and a marker in its colour. F1 hides them with the rest of the HUD.
- **When you die**: a red `Death 1`, `Death 2`... waypoint marks the block you died on. The newest 5 stay, and the oldest goes when you die again; rename one to keep it for good.
- **Options > Mods > Waypoints**: turn the in-world labels and the death waypoints on or off (both start on). **Options > Controls** changes the two keys.

## Install

Install it from the launcher's **Mods** page, or download `waypoints.hmod` from the
[releases](https://github.com/Nirokx/horizon-waypoints/releases) and add the file there.

## Multiplayer

Waypoints is client-only: servers don't need it, and it sends nothing to them. It uses only your own
position and the place of your last death, which the game already knows. Some servers may still
disallow waypoint mods, so check a server's rules first. Death waypoints can be turned off in
the settings.

## What it reads, writes and sends

- **Reads** your position, dimension and last death, the camera, and the name of the world's save folder or the server's address, which name the waypoint file.
- **Writes** one text file per single player world or server in `horizon-mod-data/waypoints/` in the game folder, and its two settings in `horizon-mods/.horizon-mod-data/waypoints/`.
- **Sends** nothing. There is no network access.

### Waypoints from version 1

Version 1 kept its files in `horizon-mods/.horizon-mod-data/waypoints/`. The first time you open a
world or join a server with version 2, its waypoints are copied from there. The old files are only
read, never changed or deleted, and a world that already has a new file is left as it is.

- Version 1 could keep a single player world under its display name instead of its save folder, so worlds with the same name shared a file. Each of those worlds now starts with a copy of the shared waypoints and has its own file from then on.
- For a friend's world joined by a short invite code, the file is found by the first half of the code. Longer invite codes are not shown to mods: friends' worlds joined with one share a single file, and their waypoints from version 1 stay in the old folder.

## Build

```sh
cargo horizon-mod build     # target/horizon-mod/waypoints.hmod
cargo horizon-mod check target/horizon-mod/waypoints.hmod
cargo test                  # after the first build, which fetches the SDK
```

`src/runtime.rs` is the mod without the game, `src/storage.rs` its files, and `src/lib.rs` the hooks.

## Tested

- Built and checked with `cargo horizon-mod` against Horizon `c666da0`; it uses only the mod API.
- Unit tests for the waypoint file format, copying version 1's files, both screens, the labels and the death waypoints.
