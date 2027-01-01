//! The chat box: reads the chat and writes in it.

mod rules;
mod toast;

use std::sync::Arc;

use mod_api::{Flow, PlayerRef, Registrar, ServerChatEvent, ServerHost, Text};
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::entity::uuid;
use crate::shared::{Answer, answer, cooldown, events, refused};

pub const BLOCK: &str = "advancedperipherals:chat_box";
const KIND: &str = "chat_box";

pub fn register(r: &mut dyn Registrar) {
    register_peripheral(Arc::new(ChatBox));
    toast::register(r);
}

/// A player wrote in the chat.
pub fn heard(host: &mut dyn ServerHost, event: &mut ServerChatEvent<'_>) -> Flow {
    let hidden = rules::hidden(event.raw_text);
    let message = hidden.unwrap_or(event.raw_text);
    let args = [
        Value::from(event.username),
        Value::String(rules::encode(message)),
        Value::from(uuid(event.player)),
        Value::from(hidden.is_some()),
        Value::from(message),
    ];
    events::tell_all(host, KIND, "chat", &args);
    if hidden.is_some() { Flow::Cancel } else { Flow::Continue }
}

struct ChatBox;

impl PeripheralType for ChatBox {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn methods(&self) -> &'static [&'static str] {
        &["sendMessage", "sendFormattedMessage", "sendMessageToPlayer", "sendFormattedMessageToPlayer", "sendToastToPlayer", "sendFormattedToastToPlayer"]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }
    fn upgrade(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let formatted = method.contains("Formatted");
        let to_one = method.ends_with("ToPlayer");
        let toast = method.contains("Toast");
        // The message, then a toast's title and the player if there are any, and then what they all have.
        let common = 1 + usize::from(toast) + usize::from(to_one);
        let letter = Letter::read(&Args(args), common, formatted)?;
        if let Err(why) = cooldown::check(site, "chatMessage") {
            return refused(why);
        }
        let message = match letter.text(args, 0) {
            Ok(message) => message,
            Err(why) => return refused(why),
        };
        let to = if to_one {
            let name = Args(args).text(common - 1)?;
            let Some(player) = host.players().player_by_name(&name).filter(|p| letter.reaches(host, site, *p)) else {
                return refused("Player not found");
            };
            vec![player]
        } else {
            host.players().server_players().into_iter().filter(|p| letter.reaches(host, site, *p)).collect()
        };
        cooldown::start(site, "chatMessage", rules::COOLDOWN);
        if toast {
            let title = match letter.text(args, 1) {
                Ok(title) => title,
                Err(why) => return refused(why),
            };
            toast::send(host, to[0], title, letter.before, message, formatted);
            return answer(true);
        }
        let line = match letter.line(host, &message) {
            Ok(line) => line,
            Err(why) => return refused(why),
        };
        for player in to {
            let _ = player.tell(host, line.clone());
        }
        answer(true)
    }
}

/// What every function of the box has in common: how its texts are written, and how far they go.
struct Letter {
    /// What's before the message, with the game's colour codes.
    before: String,
    range: Option<f64>,
    formatted: bool,
    utf8: bool,
}

impl Letter {
    /// From the arguments that begin at `n`: prefix, brackets, their colour, range and whether they're all UTF-8.
    fn read(args: &Args<'_>, n: usize, formatted: bool) -> Result<Self, String> {
        let utf8 = args.maybe(n + 4, Args::boolean)?.unwrap_or(false);
        let text = |n| args.maybe(n, Args::bytes)?.map(|b| rules::decode(b, utf8)).transpose();
        let before = rules::before(text(n)?.as_deref(), text(n + 1)?.as_deref(), text(n + 2)?.as_deref())?;
        let range = args.maybe(n + 3, Args::number)?.filter(|r| *r >= 0.0);
        Ok(Self { before, range, formatted, utf8 })
    }

    /// The text at `n`, as the game reads it: JSON, or with colour codes.
    fn text(&self, args: &[Value], n: usize) -> Result<String, String> {
        let text = rules::decode(Args(args).bytes(n)?, self.utf8)?;
        if text.chars().count() > rules::MAX_LENGTH {
            return Err(format!("Message is too long, {} characters at most", rules::MAX_LENGTH));
        }
        if self.formatted { rules::formatted(&text) } else { Ok(rules::colours(&text)) }
    }

    fn line(&self, host: &dyn ServerHost, message: &str) -> Result<Text, String> {
        let bad = |e| format!("Incorrect text: {e:?}");
        let message = if self.formatted { host.text_from_json(message).map_err(bad)?.ok_or("Incorrect text")? } else { host.text_from_legacy(message).map_err(bad)? };
        let before = host.text_from_legacy(&self.before).map_err(bad)?;
        // Beside each other: inside one another they'd share a style.
        Ok(Text::literal("").append(before).append(message))
    }

    /// Without a range, players in every dimension. With one, those near in this dimension.
    fn reaches(&self, host: &dyn ServerHost, site: &Site<'_>, player: PlayerRef) -> bool {
        let Some(range) = self.range else { return true };
        let near = |at: [f64; 3]| (0..3).map(|i| (at[i] - f64::from(site.pos[i]) - 0.5).powi(2)).sum::<f64>() <= range * range;
        player.level(host) == Some(site.level) && player.entity().position(host).is_some_and(near)
    }
}
