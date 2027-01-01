# Chat Heads for Horizon

See who you're chatting with: the sender's head next to their name in chat.

This is a port to Horizon of [Chat Heads](https://modrinth.com/mod/chat-heads) by
[dzwdz](https://github.com/dzwdz/chat_heads), version 1.3.4. The sender detection is translated
from the original Java source to Rust, and the heads are drawn by Horizon's own text renderer.

Client side only: the server and other players don't need it.

## What it does

- Takes the sender from the server when the server names one, and otherwise finds a player's
  name in the message: account names, Tab list names and nicknames.
- Puts the head at the start of the line, or right before the name.
- Works with vanilla chat, with servers that reformat chat, and with colour codes.
- Learns nicknames from EssentialsX's `/realname`. You can add your own to
  `horizon-mod-data/chat_heads/aliases.txt`, one `nickname = account name` per line.

## Settings

In **Options > Mods > Chat Heads**: head position, how the sender is found, smart guessing, heads
in server messages, nickname learning, head shadow and the space after the head. English and
Russian.

## Not in this port

- Heads in the player name suggestions and in books.
- The 3D hat effect.
- "Before the line" doesn't indent the lines that have no head.
- A server can't switch the mod off with a resource pack.
- The hat layer is always drawn, and Dinnerbone's and Grumm's heads aren't upside down.

## Licence

[MPL-2.0](LICENSE), as the original. Chat Heads is by dzwdz and its contributors. `icon.png` is
the original mod's icon, taken unchanged from
[its repository](https://github.com/dzwdz/chat_heads/blob/ccd1656cc814b13c38e7a33409c49f9cd39ce7b5/fabric/src/main/resources/assets/chat_heads/icon.png)
under the same licence.
