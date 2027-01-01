# Mod Menu (unofficial)

A native Horizon port of [Mod Menu](https://modrinth.com/mod/modmenu) 21.0.3 (MIT), with Mod Menu's layout
in the colours of the Horizon launcher. It is not made or supported by the Mod Menu team.

Install: put the `.hmod` file in `horizon-native-mods`, turn it on in the launcher, press
**Compile**, start the game.

Other mods can use these `[properties]` in their `horizon-mod.toml`:

| Key | Value |
| --- | --- |
| `modmenu_badges` | `library`, `client`, `deprecated`, `modpack`, separated by commas |
| `modmenu_parent` | the id of the mod to nest this one under |
| `modmenu_hidden` | `true` keeps the mod out of the list |
| `modmenu_discord`, `modmenu_source`, `modmenu_wiki`, ... | an `https://` link |

A mod can also translate its name and description with Mod Menu's own language keys,
`modmenu.nameTranslation.<id>` and `modmenu.descriptionTranslation.<id>`.

## What it asks the network

The Horizon mod registry is read for updates; the option Update Checker turns it off. Links open in your browser. Nothing else is sent.

Written with the help of an AI coding agent (Claude Code). Report problems in this repository.
