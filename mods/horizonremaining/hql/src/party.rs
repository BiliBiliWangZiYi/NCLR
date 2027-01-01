//! The commands party members write in the party's chat: `!warp`, `!ptme`, `!allinvite` and
//! `!invite` and `!t5`, which the leader's game carries out, and those that ask for the player's own numbers.
//! Who leads is told by Hypixel's own messages. After the party commands of SBO (Apache-2.0).

/// How long an order waits to learn who leads, and one is kept from being given twice, in
/// milliseconds; and how long after a message Hypixel takes the next.
const WAITS: u64 = 4000;
const AGAIN: u64 = 1500;
const LATER: u64 = 350;
/// How long the leader has to give the party, in milliseconds.
const GIVES: u64 = 3000;

/// What the leader's game does, each with the switch that allows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Warp,
    AllInvite,
    Transfer(String),
    Invite(String),
    /// A tier of Kuudra, from 1. The floors of the Catacombs are Dungeon Explorer's.
    Kuudra(usize),
}
const TIERS: [&str; 5] = ["NORMAL", "HOT", "BURNING", "FIERY", "INFERNAL"];
impl Order {
    pub fn switch(&self) -> &'static str {
        match self {
            Self::Warp => "party_warp",
            Self::AllInvite => "party_allinvite",
            Self::Transfer(_) => "party_transfer",
            Self::Invite(_) => "party_invite",
            Self::Kuudra(_) => "party_kuudra",
        }
    }
    fn command(&self) -> String {
        match self {
            Self::Warp => "p warp".into(),
            Self::AllInvite => "p setting allinvite".into(),
            Self::Transfer(name) => format!("p transfer {name}"),
            Self::Invite(name) => format!("p invite {name}"),
            Self::Kuudra(n) => format!("joininstance KUUDRA_{}", TIERS[*n - 1]),
        }
    }
}
/// What is asked for the player's own numbers.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Since(String),
    Profit,
    Inquisitors,
    Chimeras,
    Burrows,
    Tps,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Order(Order),
    Ask(Ask),
}

/// Whether `name` can be a player's: nothing else goes into a command.
pub fn is_name(name: &str) -> bool {
    (2..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
/// The player `text` starts with, a rank before it or not.
fn who(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let text = if text.starts_with('[') { text.split_once(']')?.1 } else { text };
    let name = text.split_whitespace().next()?;
    let name = name.trim_end_matches([':', '!', '.', ',']);
    let name = name.strip_suffix("'s").unwrap_or(name);
    is_name(name).then_some(name)
}
/// Who wrote a message of the party's, and what.
pub fn message(line: &str) -> Option<(&str, &str)> {
    let (from, said) = line.strip_prefix("Party > ")?.split_once(": ")?;
    Some((who(from)?, said.trim()))
}
/// Whether a message says the player is in a party now, or no more.
pub fn joined(said: &str) -> Option<bool> {
    let starts = |all: &[&str]| all.iter().any(|s| said.starts_with(s));
    if starts(&["You are not in a party", "You are not currently in a party", "You left the party", "You have been kicked from the party"]) || said.contains("the party was disbanded") || said.ends_with("has disbanded the party!") {
        return Some(false);
    }
    let joins = starts(&["Party > ", "Party Members (", "The party was transferred to ", "You'll be partying with: "]) || said.starts_with("You have joined ") && said.contains("party") || said.ends_with("joined the party.") || said.contains(" to the party! They have ");
    joins.then_some(true)
}
/// The run `!t5` or `!t 5` asks for.
fn run(first: &str, second: Option<&str>) -> Option<Order> {
    let kind = first.chars().next()?;
    let own = &first[kind.len_utf8()..];
    let n = match (own.as_bytes(), second.map(str::as_bytes)) {
        ([n @ b'0'..=b'7'], None) | ([], Some([n @ b'0'..=b'7'])) => usize::from(n - b'0'),
        _ => return None,
    };
    match (kind, n) {
        ('t', 1..=5) => Some(Order::Kuudra(n)),
        _ => None,
    }
}
/// The command `said` is, from `from`.
pub fn command(from: &str, said: &str) -> Option<Said> {
    let mut words = said.strip_prefix('!')?.split_whitespace();
    let (first, second) = (words.next()?.to_lowercase(), words.next());
    if words.next().is_some() {
        return None;
    }
    let order = match (first.as_str(), second) {
        ("w" | "warp" | "pwarp", None) => Order::Warp,
        ("allinv" | "allinvit" | "allinvite", None) => Order::AllInvite,
        ("ptme" | "transfer" | "pt", None) => Order::Transfer(from.to_owned()),
        ("inv" | "invit" | "invite", Some(name)) if is_name(name) => Order::Invite(name.to_owned()),
        ("since", what) => return Some(Said::Ask(Ask::Since(what.unwrap_or_default().to_lowercase()))),
        ("profit", None) => return Some(Said::Ask(Ask::Profit)),
        ("inq" | "inqs" | "inquisitor", None) => return Some(Said::Ask(Ask::Inquisitors)),
        ("chim" | "chims" | "chimera", None) => return Some(Said::Ask(Ask::Chimeras)),
        ("burrow" | "burrows", None) => return Some(Said::Ask(Ask::Burrows)),
        ("tps", None) => return Some(Said::Ask(Ask::Tps)),
        (first, second) => run(first, second)?,
    };
    Some(Said::Order(order))
}

#[derive(Default)]
pub struct Party {
    /// `None` when the player is in no party, or its leader isn't known yet.
    leader: Option<String>,
    /// Orders that wait to learn it, and until when.
    waits: Vec<(Order, u64)>,
    /// The last order carried out, and when.
    last: Option<(Order, u64)>,
    /// Commands to send, and from when.
    out: Vec<(String, u64)>,
    /// When the player asked to lead, to warp the party.
    calls: Option<u64>,
}
impl Party {
    pub fn leader(&self) -> Option<&str> {
        self.leader.as_deref()
    }
    /// Follows who leads by a message of Hypixel's; `own` is the player's name.
    pub fn hear(&mut self, line: &str, own: &str, now: u64) {
        let line = line.trim();
        if line.starts_with("Party > ") || line.starts_with("Guild > ") || line.starts_with("Co-op > ") || line.starts_with("From ") || line.starts_with("To ") {
            return;
        }
        let gone = ["The party was disbanded", "You left the party", "You have been kicked from the party", "You are not currently in a party", "You are not in a party", "You must be in a party"];
        if gone.iter().any(|start| line.starts_with(start)) || (line.ends_with("has disbanded the party!") && !line.contains(':')) {
            self.leader = None;
            self.waits.clear();
            self.calls = None;
            return;
        }
        let leads = if let Some(rest) = line.strip_prefix("You have joined ") {
            rest.contains("party").then(|| who(rest)).flatten()
        } else if let Some(rest) = line.strip_prefix("The party was transferred to ").or_else(|| line.strip_prefix("Party Leader: ")) {
            who(rest)
        } else if let Some((_, rest)) = line.split_once(" has promoted ").filter(|_| line.ends_with(" to Party Leader")) {
            who(rest)
        } else if self.leader.is_none() && who(line) == Some(own) && line.contains(" to the party! They have ") {
            // The first invitation makes the party, and its author the leader.
            Some(own)
        } else {
            None
        };
        let Some(leader) = leads.map(str::to_owned) else { return };
        let mine = leader == own;
        self.leader = Some(leader);
        for (order, until) in std::mem::take(&mut self.waits) {
            if mine && now <= until {
                self.carry(order, now);
            }
        }
    }
    fn carry(&mut self, order: Order, now: u64) {
        if self.last.as_ref().is_some_and(|(last, at)| *last == order && now.saturating_sub(*at) < AGAIN) {
            return;
        }
        self.out.push((order.command(), now + LATER));
        self.last = Some((order, now));
    }
    /// A member gave an order; what they ask of themselves isn't one.
    pub fn order(&mut self, order: Order, own: &str, now: u64) {
        if order == Order::Transfer(own.to_owned()) || own.is_empty() {
            return;
        }
        match self.leader.as_deref() {
            Some(leader) if leader == own => self.carry(order, now),
            Some(_) => {}
            None => {
                // The party is older than the game: Hypixel is asked who leads it.
                self.waits.retain(|w| now <= w.1);
                if self.waits.is_empty() {
                    self.out.push(("p list".into(), now + LATER));
                }
                self.waits.push((order, now + WAITS));
            }
        }
    }
    /// The player wants the party with them: they ask to lead it, then warp it.
    pub fn call(&mut self, now: u64) {
        self.out.push(("pc !ptme".into(), now));
        self.calls = Some(now);
    }
    /// Warps the party once `own` leads it; after a while all the same, as who leads may not be known.
    pub fn follow(&mut self, own: &str, now: u64) {
        let Some(asked) = self.calls else { return };
        let leads = self.leader.as_deref() == Some(own);
        if now >= asked + if leads { 2 * LATER } else { GIVES } {
            self.calls = None;
            self.out.push(("p warp".into(), now));
        }
    }
    /// Answers in the party's chat.
    pub fn answer(&mut self, line: &str, now: u64) {
        // One answer after the other, or Hypixel refuses them.
        let from = self.out.iter().map(|o| o.1 + LATER).max().unwrap_or(0);
        self.out.push((format!("pc {line}"), from.max(now + LATER)));
    }
    /// The commands whose time has come.
    pub fn due(&mut self, now: u64) -> Vec<String> {
        let (due, later) = std::mem::take(&mut self.out).into_iter().partition(|o| o.1 <= now);
        self.out = later;
        let due: Vec<(String, u64)> = due;
        due.into_iter().map(|o| o.0).collect()
    }
}