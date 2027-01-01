//! The party as Wynncraft's chat tells it, and the commands the party menu sends.
use crate::items::clean;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Party {
    /// None until the server has said who is in it.
    pub members: Option<Vec<String>>,
    pub leader: Option<String>,
    pub invited_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    List,
    Create,
    Leave,
    Disband,
    Invite(String),
    Kick(String),
    Promote(String),
    Join(String),
}

impl Order {
    /// The command, or None for a name that isn't a player's: nothing else may reach the server.
    pub fn command(&self) -> Option<String> {
        let (verb, name) = match self {
            Self::List => ("list", None),
            Self::Create => ("create", None),
            Self::Leave => ("leave", None),
            Self::Disband => ("disband", None),
            Self::Invite(name) => ("invite", Some(name)),
            Self::Kick(name) => ("kick", Some(name)),
            Self::Promote(name) => ("promote", Some(name)),
            Self::Join(name) => ("join", Some(name)),
        };
        match name {
            None => Some(format!("/party {verb}")),
            Some(name) => is_player_name(name).then(|| format!("/party {verb} {name}")),
        }
    }
    /// These can't be taken back, so the menu asks for a second click.
    pub fn needs_a_second_click(&self) -> bool {
        matches!(self, Self::Leave | Self::Disband | Self::Kick(_) | Self::Promote(_))
    }
}

pub fn is_player_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Party {
    /// Reads one chat message. The wordings are those Wynntils' PartyModel knows. Player chat
    /// starts with a rank or a name and a colon, which none of these lines can.
    ///
    /// `leader` is the name the message colours as one, `own` the player's.
    pub fn hear(&mut self, message: &str, leader: Option<String>, own: &str) {
        let line = clean(message);
        let player = |name: &str| is_player_name(name).then(|| name.to_owned());
        if let Some(list) = line.strip_prefix("Party members: ") {
            let names = list.replace(", and ", ", ").replace(" and ", ", ");
            let names: Option<Vec<String>> = names.split(", ").map(|n| player(n.trim())).collect();
            if names.is_some() {
                self.members = names;
                // Your own name isn't coloured when you lead.
                self.leader = leader.or_else(|| player(own));
            }
        } else if line.starts_with("You have successfully created a party") {
            self.members = Some(player(own).into_iter().collect());
            self.leader = player(own);
        } else if let Some(name) = between(&line, "You have been invited to join ", " party!") {
            self.invited_by = player(name.strip_suffix("'s").or_else(|| name.strip_suffix('\'')).unwrap_or(name));
        } else if line.starts_with("Your previous party was restored") {
            *self = Self::default();
        } else if let Some(name) = before(&line, " has joined your party").and_then(player) {
            if name == own {
                // Joining someone's party says nothing about who else is in it.
                *self = Self::default();
                return;
            }
            let members = self.members.get_or_insert_default();
            if !members.contains(&name) {
                members.push(name);
            }
        } else if let Some(name) = before(&line, " has left the party")
            .or_else(|| before(&line, " has been kicked from the party"))
            .and_then(player)
        {
            if let Some(members) = &mut self.members {
                members.retain(|m| *m != name);
            }
        } else if let Some(name) = before(&line, " is now the Party Leader!").and_then(player) {
            self.leader = Some(name);
        } else if [
            "You must be in a party to use this",
            "You have left your current party",
            "You have been kicked from your party",
            "Your party has been disbanded",
        ]
        .iter()
        .any(|start| line.starts_with(start))
        {
            self.members = Some(Vec::new());
            self.leader = None;
        }
    }
}

/// The names typed into the invite box, parted by spaces or commas.
pub fn names(typed: &str) -> Vec<String> {
    typed.split([' ', ',', ';']).filter(|n| is_player_name(n)).map(str::to_owned).collect()
}

fn before<'a>(line: &'a str, rest: &str) -> Option<&'a str> {
    line.split_once(rest).map(|(name, _)| name)
}

fn between<'a>(line: &'a str, start: &str, end: &str) -> Option<&'a str> {
    before(line.strip_prefix(start)?, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn members(party: &Party) -> Vec<&str> {
        party.members.iter().flatten().map(String::as_str).collect()
    }

    #[test]
    fn colour_codes_are_no_part_of_a_name() {
        let mut party = Party::default();
        let line = crate::feeds::bare("\u{CFFFC}\u{E001}\u{D0006} Party members: §bReal_1§7, and §fOther");
        party.hear(&line, None, "Real_1");
        assert_eq!(party.members, Some(vec!["Real_1".to_owned(), "Other".to_owned()]));
    }

    #[test]
    fn a_party_is_followed_through_chat() {
        let mut party = Party::default();
        let mut hear = |line: &str, leader: Option<&str>| {
            party.hear(line, leader.map(str::to_owned), "Alpha");
            (members(&party).join(" "), party.leader.clone().unwrap_or_default())
        };
        let list = "\u{e001}\u{d0004} Party members: Alpha, Bravo_1, and Charlie";
        assert_eq!(hear(list, Some("Bravo_1")), ("Alpha Bravo_1 Charlie".into(), "Bravo_1".into()));
        assert_eq!(hear("Delta has joined your party, say hello!", None).0, "Alpha Bravo_1 Charlie Delta");
        assert_eq!(hear("Bravo_1 has left the party!", None).0, "Alpha Charlie Delta");
        assert_eq!(hear("Alpha is now the Party Leader! Use /party help", None).1, "Alpha");
        assert_eq!(hear("Your party has been disbanded", None), (String::new(), String::new()));
        assert_eq!(hear("You have successfully created a party.", None), ("Alpha".into(), "Alpha".into()));
        hear("Alpha has joined your party, say hello!", None);
        assert_eq!(party.members, None);
    }

    #[test]
    fn an_invitation_names_who_sent_it() {
        for (line, name) in [
            ("You have been invited to join Bravo_1's party!", "Bravo_1"),
            ("You have been invited to join Charles' party!", "Charles"),
        ] {
            let mut party = Party::default();
            party.hear(line, None, "Alpha");
            assert_eq!(party.invited_by.as_deref(), Some(name));
        }
    }

    #[test]
    fn player_chat_changes_nothing() {
        let mut party = Party::default();
        party.hear("[75/Kn] Mallory: You have been invited to join Mallory's party!", None, "Alpha");
        party.hear("Mallory: x has joined your party", None, "Alpha");
        party.hear("Mallory: Party members: Mallory", None, "Alpha");
        assert_eq!(party, Party::default());
    }

    #[test]
    fn typed_names_are_parted() {
        assert_eq!(names("Alpha, Bravo_1  no! Charlie"), ["Alpha", "Bravo_1", "Charlie"]);
    }

    #[test]
    fn only_player_names_reach_a_command() {
        assert_eq!(Order::Invite("Alpha_1".into()).command().as_deref(), Some("/party invite Alpha_1"));
        assert_eq!(Order::Invite("a b".into()).command(), None);
        assert_eq!(Order::Join("x\n/kill".into()).command(), None);
        assert_eq!(Order::List.command().as_deref(), Some("/party list"));
    }
}
