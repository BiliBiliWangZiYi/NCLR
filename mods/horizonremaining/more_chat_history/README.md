# Chat Memory and History for Horizon

(Formerly "More Chat History"; the id `more_chat_history` and the repository name stay.)

A native Horizon mod (mixin bundle) that raises the chat history from vanilla's 100 messages to 16384,
like [More Chat History](https://modrinth.com/mod/morechathistory) does on Fabric (CC0-1.0, JackFredMods).
No code of that mod is used; this one is written against Horizon's source.

The 16384 entries (messages, wrapped lines and the up-arrow history of sent messages) come from Horizon's
`chat_history_capacity` hook (horizon#20002); before 0.5.0 three mixins did this. The saved command history
(`command_history.txt`) keeps 1000 commands instead of vanilla's 50, through a mixin.

It also keeps the chat between sessions, a feature of [Chat Patches](https://modrinth.com/mod/chatpatches)
(LGPL-3.0, none of its code is used): every message is appended to `chat_history.log` in the game folder, and the
next session shows the last 16384 of them under a grey `--- earlier sessions ---` divider. Only the text is kept,
not colours, hover or click events. Horizon already has timestamps, repeat counting and chat search as extras, so
those are not duplicated.

## Settings page and message sound

Options > Mods > Chat Memory and History > Config:

| Setting | Default | What |
|---|---|---|
| Keep chat between sessions | on | Saves and restores the chat (see above). Off: nothing is written or read. |
| Saved chat size limit (MiB) | 4 | How much of the newest log is kept and read. |
| Sound on chat messages | on | A short keyboard click when a message from another player arrives. |
| Message sound volume | 0.6 | |
| Sound for your own messages | off | |
| Sound for server and system messages | off | Joins, deaths, command output. |

The sound is one event, `more_chat_history:message`, with six sounds in `assets/more_chat_history/sounds.json`; the game
picks one at random each time. It is played with `ClientHost::play_local_sound` from the `client_chat_received` hook.
The settings use `Registrar::register_setting`; the two history settings reach the mixins through
`horizon-mod-data/more_chat_history/settings.txt`, because a mixin helper runs inside the game's crate and cannot call
the host.

Chat animations like [Chat Animation](https://modrinth.com/mod/chatanimation) (MIT: a slide-in and fade for new lines,
and removing the indicator bar) are already in Horizon as extras (`chat_animation` and `chat_indicator` in Horizon
Settings), so the mod does not duplicate them.

## How it works

Two `HEAD` mixins with `cancellable = true`, because both target bodies hold macros or a closure, which horizon-mixins
refuses to rewrite. Each helper is a copy of the target's body with the change in it, and the original is skipped:
`src/mixins/saved_chat.rs` (`Chat::push_message`: saving and restoring) and `src/mixins/command_history.rs`
(`Chat::add_recent`: 1000 saved commands). A Horizon change to those functions needs the helpers updated.

## Sounds

The six sounds are keyboard clicks from [Pixabay](https://pixabay.com/sound-effects/), under the
[Pixabay Content License](https://pixabay.com/service/license-summary/) (free to use in a work, no attribution required;
not MIT, and not to be redistributed on their own). Converted to mono Ogg Vorbis and loudness-normalised, otherwise unchanged.

| File | Track | Author |
|---|---|---|
| `message_1.ogg` | keyboard chSpSil | soundsgreat |
| `message_2.ogg` | MECH-KEYBOARD-02 | freesound_community |
| `message_3.ogg` | Keyboard Click | CreatorsHome |
| `message_4.ogg` | Spacebar Click (Keyboard) | Lightningbulb |
| `message_5.ogg` | keyboard typing one short 1 | NCPRIME |
| `message_6.ogg` | Keyboard Spacebar Hit | freesound_community |

## Licence

The mod's own code and the original files (`src/lib.rs`, the assets' texts, this README) are under the MIT licence
(`LICENSE`).

(The same notice is in `NOTICE`.) `src/mixins/saved_chat.rs` and `src/mixins/command_history.rs` are modified copies of the bodies of two functions of
[Horizon](https://github.com/horizon-rust/horizon) (`Chat::push_message` and `Chat::add_recent` in
`crates/horizon-client-render/src/chat.rs`). Horizon is under the GNU LGPL, version 3 or later, so those two files are
too (`SPDX-License-Identifier: LGPL-3.0-or-later` in each, copyright Ludovic Marie, the Horizon Team and its
contributors for the copied code). The licence texts are in `LICENSE-LGPL-3.0.txt` and `LICENSE-GPL-3.0.txt`; the
registry entry names `MIT AND LGPL-3.0-or-later`. The idea of a longer chat history is from More Chat History by
JackFredMods (CC0-1.0), the saved chat from Chat Patches (LGPL-3.0); none of their code is used. The sounds are under
the Pixabay Content License, see above.

## Status

0.5.3 is pinned to Nightly 2026-12-06 (`11cd443`), a published and signed build: `cargo horizon-mod build` makes the
package and the launcher builds it like any native mod (launcher 0.2.89 or later). Older versions: 0.4.0 is the last one
with three mixins instead of the `chat_history_capacity` hook, pinned to Nightly 2026-11-20 (`0a875da`).

Tested in game on Nightly 2026-12-06, with the same flood on the same build without the mod as the control:

| | Without | With 0.5.3 |
|---|---|---|
| Messages kept of 300 | 100 | 300, `msg1` at the top of the scrollback |
| Up arrow, 250 steps back from `msg300` | stops at `msg201` | `msg51` |
| Saved commands of 60 | 50 | 60 |
| After a restart | | all 300 back in order, under the divider |
| 20,000 line log with a 17,000 line message | | starts, newest restored under the divider |

Settings page: turning "Keep chat between sessions" off stops the saving; "Sound for your own messages" on plays the
sound event once for each of 6 messages (0 while off). The game ran with audio off, so the sounds were not listened to.
Not tested in multiplayer.
