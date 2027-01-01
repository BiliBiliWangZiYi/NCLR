//! Who is in the party, what its members ask for, and the next run. After NoammAddons' PartyHelper,
//! PartyHUD, AutoRequeue and PartyFinder.

use crate::cfg::{Cat, Feature, checks, choice, feature, is, num, on, pick, slide, ticked, toggle};
use crate::hud::{Element, element};
use crate::item;
use crate::pen::{Pen, WHITE};
use crate::run::{Mate, Class};
use crate::text::{plain, roman};
use crate::world::{What, World};
use mod_api::text::{TextClick, TextHover};
use mod_api::{ClientHost, ScreenView, Text};
use std::collections::{BTreeMap, VecDeque};

const FLOORS: [&str; 8] = ["ENTRANCE", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN"];
const TIERS: [&str; 5] = ["NORMAL", "HOT", "BURNING", "FIERY", "INFERNAL"];
pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "party",
        "Party Helper",
        ["Answers what the party asks for in its chat, beside the commands HQL answers.", "Répond aux demandes de l'équipe dans son chat, en plus des commandes auxquelles HQL répond."],
        &[
            toggle("party.commands", "Party Commands", false),
            toggle("party.leader", "Leader Only", false).on("party.commands").tip("Only does what takes a leader when you are the one.", "Ne fait ce qui demande un chef que si vous l'êtes."),
            checks(
                "party.which",
                "Enabled Commands",
                &[("!f", true), ("!m", true), ("!t", true), ("!kick", true), ("!dt", true), ("!ping", true), ("!fps", true), ("!time", true), ("!reinv", true), ("!coords", true), ("!gay", true), ("!pt", true)],
            )
            .on("party.commands")
            .tip("!pt [name] gives the party to a member, by the start of their name, when you lead it. With HQL installed, !t and !pt alone are its own: they are in its settings.", "!pt [nom] donne la party à un membre, par le début de son pseudo, quand vous en êtes le chef. Avec HQL installé, c'est lui qui s'occupe de !t et de !pt seul : ils sont dans ses réglages."),
            toggle("party.list", "Reformat Party List", true).tip("Writes /p list with buttons to warp, kick and transfer.", "Réécrit /p list avec des boutons pour warp, exclure et transférer."),
            toggle("party.chat", "Auto Party Chat", false).tip("Enters the chat of the party when you join one.", "Entre dans le chat d'équipe quand vous rejoignez une équipe."),
        ],
    ),
    feature(
        Cat::Dungeon,
        "partyhud",
        "Party HUD",
        ["Who is in the party, who leads it, and who is online.", "Qui est dans l'équipe, qui la dirige, et qui est en ligne."],
        &[toggle("partyhud.invites", "Show Pending Invites", true)],
    ),
    feature(
        Cat::Dungeon,
        "requeue",
        "Auto Requeue",
        ["Starts the next run once this one is over.", "Lance la partie suivante une fois celle-ci finie."],
        &[
            pick("requeue.how", "Requeue Command", 0, &["/joininstance", "/instancerequeue"]),
            toggle("requeue.check", "Check Party", true).tip("Only as the leader of a party large enough.", "Seulement si vous dirigez une équipe assez grande."),
            slide("requeue.size", "Minimum Party Size", 5.0, 1.0, 5.0, 1.0, "").on("requeue.check"),
            slide("requeue.delay", "Delay", 5.0, 1.0, 10.0, 1.0, "s"),
            toggle("requeue.tell", "Feedback", true),
        ],
    ),
    feature(
        Cat::Dungeon,
        "finder",
        "Party Finder",
        ["The level a party asks for and the classes it misses, on its head in the Party Finder.", "Le niveau demandé par une équipe et les classes qui lui manquent, sur sa tête dans le Party Finder."],
        &[
            toggle("finder.colors", "Color Parties", true).tip("Green, the party has nobody of your class; red, it has. Your class is known once you opened the Catacombs Gate or were in a run.", "Vert, il manque votre classe à l'équipe ; rouge, elle l'a déjà. Votre classe est connue dès que vous avez ouvert le Catacombs Gate ou fait une partie."),
            toggle("finder.level", "Show Level Req", true),
            toggle("finder.missing", "Show Missing Classes", true),
            toggle("finder.list", "Show Missing List", true).tip("Lists the missing classes in the tooltip, yours in bold.", "Liste les classes manquantes dans l'infobulle, la vôtre en gras."),
        ],
    ),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd, Eq, Ord)]
enum Role {
    Leader,
    Moderator,
    #[default]
    Member,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Member {
    name: String,
    /// "[MVP+]", with its codes.
    rank: String,
    role: Role,
    away: bool,
}
/// Kept from one world to the next.
#[derive(Debug, Default)]
pub struct Party {
    all: Vec<Member>,
    invites: Vec<String>,
    /// Who asked for a break, and why.
    rests: BTreeMap<String, String>,
    /// Who asked to be invited again, and who was here.
    again: Vec<String>,
    former: Vec<String>,
    /// How many lines of dashes the list asked for still has.
    dashes: u8,
    requeue: Option<u64>,
    /// Whom the party is to go to once its list has come, and when that is.
    gives: Option<(String, u64)>,
    /// `/reparty`: when the list asked for is read, and whether it came.
    reforms: Option<(u64, bool)>,
    /// Whom `/reparty` still has to invite, and when the next one is.
    back: (VecDeque<String>, u64),
    heads: Vec<(usize, u32, Vec<Class>)>,
}
/// "§b[MVP§c+§b] Steve", with or without a rank.
fn named(said: &str) -> Option<(String, String)> {
    let said = said.trim();
    let name = plain(said);
    let name = name.trim().rsplit(' ').next()?;
    let good = (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let rank = said.rfind(']').map(|end| said[..=end].to_owned()).unwrap_or_default();
    good.then(|| (name.to_owned(), rank))
}
impl Party {
    fn join(&mut self, said: &str, role: Role) {
        let Some((name, rank)) = named(said) else { return };
        self.invites.retain(|i| *i != name);
        match self.all.iter_mut().find(|m| m.name == name) {
            Some(known) => (known.away, known.role) = (false, known.role.min(role)),
            None => self.all.push(Member { name, rank, role, away: false }),
        }
    }
    fn leave(&mut self, said: &str) {
        if let Some((name, _)) = named(said) {
            self.all.retain(|m| m.name != name);
        }
    }
    fn lead(&mut self, said: &str, own: &str) {
        let Some((name, _)) = named(said) else { return };
        self.join(own, Role::Member);
        self.join(said, Role::Member);
        for member in &mut self.all {
            if member.name == name {
                member.role = Role::Leader;
            } else if member.role == Role::Leader {
                member.role = Role::Moderator;
            }
        }
    }
    fn end(&mut self) {
        self.former.extend(self.all.drain(..).map(|m| m.name.to_lowercase()));
        self.invites.clear();
    }
    /// The member a part of a name stands for: the whole of it, else its start, else any of it; the
    /// shortest name is the nearest.
    fn nearest(&self, part: &str) -> Option<&str> {
        let part = part.to_lowercase();
        let far = |name: &str| {
            let name = name.to_lowercase();
            let how = if name == part { 0 } else if name.starts_with(&part) { 1 } else { 2 };
            name.contains(&part).then_some((how, name.len()))
        };
        self.all.iter().filter_map(|m| Some((far(&m.name)?, m.name.as_str()))).min().map(|m| m.1)
    }
    pub fn leads(&self, own: &str) -> bool {
        self.all.iter().any(|m| m.name == own && m.role == Role::Leader)
    }
    fn invites(&self, own: &str) -> bool {
        self.all.is_empty() || self.all.iter().any(|m| m.name == own && m.role != Role::Member)
    }
    fn list(&mut self, said: &str, role: Role) {
        // "Steve ● [VIP] Alex ●", the dot red for who is away.
        for part in said.split('●') {
            if named(part).is_some() {
                self.join(part, role);
                let away = part.trim_end().ends_with("§c");
                if let Some(last) = self.all.last_mut() {
                    last.away = away;
                }
            }
        }
    }
    /// A line of the chat: whether it is one of the party's.
    fn hear(&mut self, line: &str, said: &str, own: &str) {
        // The part of the coloured line that says as much as `plain` does.
        let tail = |of: &str| line.find(of.split(' ').next().unwrap_or(of)).map_or(of.to_owned(), |_| of.to_owned());
        let coloured = |before: &str| line.split_once(before.trim()).map(|l| l.0.to_owned()).unwrap_or_default();
        if let Some(who) = said.strip_suffix(" joined the party.") {
            let _ = who;
            if self.all.is_empty() {
                self.join(own, Role::Leader);
            }
            self.join(&coloured(" joined the party."), Role::Member);
        } else if let Some(who) = said.strip_prefix("You have joined ").and_then(|w| w.strip_suffix(" party!")) {
            let who = who.trim_end_matches("'s").trim_end_matches('\'');
            self.end();
            self.join(&tail(who), Role::Leader);
            self.join(own, Role::Member);
        } else if let Some(who) = said.strip_suffix(" has left the party.").or(said.strip_suffix(" has been removed from the party.")).or(said.strip_suffix(" was removed from your party because they disconnected.")) {
            if let Some((name, _)) = named(who) {
                self.former.push(name.to_lowercase());
            }
            self.leave(who);
        } else if let Some(who) = between(said, "Kicked ", " because they were offline.") {
            self.leave(who);
        } else if let Some(rest) = said.strip_prefix("The party was transferred to ") {
            let who = rest.split(" by ").next().and_then(|r| r.split(" because ").next()).unwrap_or(rest);
            self.lead(who, own);
            if let Some(gone) = between(rest, " because ", " left") {
                self.leave(gone);
            }
        } else if let Some((_, rest)) = said.split_once(" has promoted ") {
            if let Some(who) = rest.strip_suffix(" to Party Leader") {
                self.lead(who, own);
            } else if let Some((name, _)) = rest.strip_suffix(" to Party Moderator").and_then(named) {
                self.all.iter_mut().filter(|m| m.name == name).for_each(|m| m.role = Role::Moderator);
            }
        } else if let Some((_, rest)) = said.split_once(" has demoted ") {
            if let Some((name, _)) = rest.strip_suffix(" to Party Member").and_then(named) {
                self.all.iter_mut().filter(|m| m.name == name).for_each(|m| m.role = Role::Member);
            }
        } else if let Some(who) = said.split(" has disconnected, they have ").next().filter(|w| w.len() < said.len()) {
            if let Some((name, _)) = named(who) {
                self.all.iter_mut().filter(|m| m.name == name).for_each(|m| m.away = true);
            }
        } else if let Some((who, whom)) = said.split_once(" invited ").and_then(|(who, rest)| Some((who, rest.split_once(" to the party! They have 60 seconds to accept.")?.0))) {
            if self.all.is_empty() && named(who).is_some_and(|n| n.0 == own) {
                self.join(own, Role::Leader);
            }
            self.invites.extend(named(whom).map(|n| n.0));
        } else if let Some(who) = said.strip_prefix("The party invite to ").and_then(|w| w.strip_suffix(" has expired")) {
            if let Some((name, _)) = named(who) {
                self.invites.retain(|i| *i != name);
            }
        } else if let Some(all) = said.strip_prefix("You'll be partying with: ") {
            all.split(", ").for_each(|who| self.join(who, Role::Member));
        } else if let Some(who) = said.strip_prefix("Party Finder > ").and_then(|s| Some(s.split_once(" joined the dungeon group! (")?.0)) {
            // Whoever comes to somebody alone comes to a group of their own.
            let first = self.all.is_empty() && named(who).is_some_and(|n| n.0 != own);
            self.join(own, if first { Role::Leader } else { Role::Member });
            self.join(who, Role::Member);
        } else if let Some(many) = said.strip_prefix("Party Members (") {
            let _ = many;
            self.all.clear();
            if let Some(asked) = &mut self.reforms {
                asked.1 = true;
            }
        } else if let Some((role, _)) = [(Role::Leader, "Party Leader: "), (Role::Moderator, "Party Moderators: "), (Role::Member, "Party Members: ")].iter().find(|r| said.starts_with(r.1)) {
            self.list(line.split_once(": ").map_or(line, |l| l.1), *role);
        } else if said == "You left the party."
            || said == "You are not currently in a party."
            || said == "You are not in a party."
            || said.starts_with("The party was disbanded because ")
            || said.ends_with(" has disbanded the party!")
            || said.starts_with("You have been kicked from the party by ")
        {
            self.end();
        }
    }
}
use crate::text::between;

pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Said(line, said) => {
            let had = w.all.party.all.len();
            let own = w.own.clone();
            w.all.party.hear(line, said, &own);
            if let Some(class) = said.strip_prefix("You have selected the ").and_then(|s| s.strip_suffix(" Dungeon Class!")) {
                choose(w, Class::named(class));
            }
            if on("party") {
                if had == 0 && said.starts_with("You have joined ") && is("party.chat") {
                    w.out.command("chat p");
                }
                again(w, said);
                if is("party.commands") && let Some((who, asked)) = crate::text::party(said) {
                    ask(w, host, who, asked);
                }
            }
        }
        What::Over => over(w),
        What::Tick => {
            if w.all.party.requeue.is_some_and(|at| w.now >= at) {
                w.all.party.requeue = None;
                requeue(w);
            }
            if let Some((part, _)) = w.all.party.gives.take_if(|g| w.now >= g.1) {
                give(w, &part);
            }
            reform(w);
            choose(w, w.run.class());
            if on("finder") && w.ticks % 4 == 0 {
                read_finder(w, host);
            }
        }
        _ => {}
    }
}
/// How long between `/reparty`'s disband and each of its invites, in milliseconds.
const APART: u64 = 600;
/// `/reparty`: asks who is in the party, to disband it and invite them all again.
pub fn reparty(w: &mut World) {
    if w.all.party.reforms.is_none() && w.all.party.back.0.is_empty() {
        w.out.command("p list");
        w.all.party.reforms = Some((w.now + LISTS, false));
    }
}
/// The rest of `/reparty`, once the list has come.
fn reform(w: &mut World) {
    if let Some((_, listed)) = w.all.party.reforms.take_if(|r| w.now >= r.0) {
        let others: VecDeque<String> = w.all.party.all.iter().filter(|m| m.name != w.own).map(|m| m.name.clone()).collect();
        if !listed || others.is_empty() {
            w.out.tell("&cReparty: nobody to invite back, or the party list did not come.");
        } else if !w.all.party.leads(&w.own) {
            w.out.tell("&cReparty: you are not the leader.");
        } else {
            w.out.command("p disband");
            w.all.party.back = (others, w.now + APART);
        }
    }
    if w.now >= w.all.party.back.1 && let Some(who) = w.all.party.back.0.pop_front() {
        w.out.command(format!("p invite {who}"));
        w.all.party.back.1 = w.now + APART;
    }
}
/// Who left and asked to be invited again.
fn again(w: &mut World, said: &str) {
    let party = &mut w.all.party;
    let back: Vec<String> = party.again.iter().filter(|a| !party.all.iter().any(|m| m.name == **a)).cloned().collect();
    party.again.retain(|a| !back.contains(a));
    back.iter().for_each(|who| w.out.command(format!("p invite {who}")));
    let asked = || {
        let (who, said) = said.strip_prefix("From ")?.split_once(": ")?;
        let word = said.trim().strip_prefix(SIGNS)?;
        (word.eq_ignore_ascii_case("reinv") || word.eq_ignore_ascii_case("reinvite")).then(|| named(who)).flatten()
    };
    if is("party.commands") && ticked("party.which", 8) && let Some((who, _)) = asked() {
        let party = &w.all.party;
        let known = party.former.contains(&who.to_lowercase()) && !party.all.iter().any(|m| m.name == who);
        if known && !barred(w, &who) && party.invites(&w.own) && (!is("party.leader") || party.all.is_empty() || party.leads(&w.own)) {
            w.out.command(format!("p invite {who}"));
        }
    }
}
const SIGNS: [char; 9] = ['!', '?', '.', '-', '@', '#', '`', '/', '\\'];
fn bar(name: &str) -> String {
    format!("barred.{}", name.to_lowercase())
}
fn barred(w: &World, name: &str) -> bool {
    w.records.best(&bar(name)).is_some()
}
/// How long the list of the party is waited for, in milliseconds.
const LISTS: u64 = 1500;
/// Gives the party to the member `part` stands for, when it is ours to give.
fn give(w: &mut World, part: &str) {
    let party = &w.all.party;
    let whom = party.nearest(part).filter(|whom| party.leads(&w.own) && *whom != w.own).map(str::to_owned);
    if let Some(whom) = whom {
        w.out.command(format!("p transfer {whom}"));
    }
}
/// Does what `who` asks for in the chat of the party.
fn ask(w: &mut World, host: &dyn ClientHost, who: &str, asked: &str) {
    let Some(asked) = asked.strip_prefix(SIGNS) else { return };
    let mut words = asked.split_whitespace();
    let Some(word) = words.next().map(str::to_lowercase) else { return };
    let rest: Vec<&str> = words.collect();
    if barred(w, who) {
        return;
    }
    let may = !is("party.leader") || w.all.party.leads(&w.own);
    // Only the leader starts a run; a party older than the game has nobody known in it.
    let starts = may && (w.all.party.all.is_empty() || w.all.party.leads(&w.own));
    let ticked = |n: usize| ticked("party.which", n);
    // "f7", or "f 7".
    let floor = |sign: char| word.strip_prefix(sign).and_then(|n| if n.is_empty() { rest.first()?.parse().ok() } else { n.parse::<usize>().ok() });
    match word.as_str() {
        "fps" if ticked(6) => {
            let fps = FRAMES.load(std::sync::atomic::Ordering::Relaxed);
            w.out.party(&format!("FPS: {fps}"));
        }
        "ping" if ticked(5) => {
            let ping = w.ping;
            w.out.party(&format!("Ping: {ping}ms"));
        }
        "time" if ticked(7) => {
            let [hour, minute, second] = crate::text::wall();
            w.out.party(&format!("Time: {hour:02}:{minute:02}:{second:02}"));
        }
        "coords" | "cords" if ticked(9) => {
            let [x, y, z] = crate::world::block_of(w.feet);
            w.out.party(&format!("x: {x}, y: {y}, z: {z}"));
        }
        "dt" | "downtime" if ticked(4) => {
            let why = rest.join(" ");
            let why = if why.is_empty() { "No reason".to_owned() } else { why };
            w.out.tell(format!("&e{who} &fneeds downtime after this run: &7{why}"));
            w.all.party.rests.insert(who.to_owned(), why);
        }
        "undt" | "undowntime" if ticked(4) => drop(w.all.party.rests.remove(who)),
        "kick" | "k" if ticked(3) && may => {
            let whom = rest.first().and_then(|part| w.all.party.all.iter().find(|m| m.name.to_lowercase().contains(&part.to_lowercase()))).map(|m| m.name.clone());
            if let Some(whom) = whom {
                w.out.command(format!("p kick {whom}"));
            }
        }
        // Only the leader can: whoever asks, it is the leader's own game that does it.
        "pt" | "transfer" if ticked(11) && let Some(part) = rest.first() => {
            let party = &w.all.party;
            if party.all.is_empty() || party.leads(&w.own) && party.nearest(part).is_none() {
                // The party may be older than the game: Hypixel is asked who is in it, once.
                if party.gives.is_none() {
                    w.out.command("p list");
                    w.all.party.gives = Some(((*part).to_owned(), w.now + LISTS));
                }
            } else {
                give(w, part);
            }
        }
        "reinv" | "reinvite" if ticked(8) && may && who != w.own && w.all.party.invites(&w.own) => w.all.party.again.push(who.to_owned()),
        "gay" if ticked(10) => {
            let share = host.millis() / 7 % 101;
            let whom = rest.first().copied().unwrap_or(who);
            w.out.party(&format!("{whom} is {share}% gay."));
        }
        _ if ticked(0) && starts && let Some(n) = floor('f').filter(|n| *n < 8) => w.out.command(format!("joininstance {}", instance(n, false))),
        _ if ticked(1) && starts && let Some(n) = floor('m').filter(|n| (1..8).contains(n)) => w.out.command(format!("joininstance {}", instance(n, true))),
        // What is not of the dungeons is HQL's. Asked twice, Hypixel would refuse.
        _ if HQL.load(std::sync::atomic::Ordering::Relaxed) => {}
        _ => {
            if ticked(11) && matches!(word.as_str(), "pt" | "transfer" | "ptme") && rest.is_empty() && who != w.own && w.all.party.leads(&w.own) {
                w.out.command(format!("p transfer {who}"));
            } else if ticked(2) && starts && let Some(n) = floor('t').filter(|n| (1..6).contains(n)) {
                w.out.command(format!("joininstance KUUDRA_{}", TIERS[n - 1]));
            }
        }
    }
}
/// Whether HQL is there: it starts the runs the party asks for.
pub static HQL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How many frames the last second had.
pub static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn instance(floor: usize, master: bool) -> String {
    format!("{}CATACOMBS_{}{}", if master { "MASTER_" } else { "" }, if floor > 0 { "FLOOR_" } else { "" }, FLOORS[floor])
}
fn over(w: &mut World) {
    if on("requeue") {
        let party = &w.all.party;
        let size = party.all.len().max(1);
        let least = num("requeue.size") as usize;
        let why = if !party.rests.is_empty() {
            Some("There are players in downtime!".to_owned())
        } else if !is("requeue.check") {
            None
        } else if party.all.is_empty() {
            Some("Not in a party!".into())
        } else if !party.leads(&w.own) {
            Some("You are not leader.".into())
        } else {
            (size < least).then(|| format!("Not enough players in party! ({size}/{least})"))
        };
        match why {
            Some(why) if is("requeue.tell") => w.out.tell(format!("&bAutoRequeue &f> {why}")),
            Some(_) => {}
            None => w.all.party.requeue = Some(w.now + (num("requeue.delay") * 1000.0) as u64),
        }
    }
    let rests = std::mem::take(&mut w.all.party.rests);
    if on("party") && !rests.is_empty() {
        let names = rests.keys().cloned().collect::<Vec<_>>().join(", ");
        w.out.title("&cDowntime!", &format!("Players needing DT: {names}"), 3.0);
        w.out.sound("minecraft:block.note_block.pling", 0.25, 1.0);
        w.out.party(&format!("Players needing DT: {names}"));
    }
}
fn requeue(w: &mut World) {
    if !on("requeue") || is("requeue.check") && !w.all.party.leads(&w.own) {
        return;
    }
    let command = if choice("requeue.how") == 0 { format!("joininstance {}", instance(usize::from(w.floor.min(7)), w.master)) } else { "instancerequeue".into() };
    w.out.command(command);
}
/// A command the player sends: the list of the party is about to come.
pub fn sends(w: &mut World, command: &str) {
    if on("party") && is("party.list") && matches!(command.to_lowercase().as_str(), "pl" | "party list" | "p list") {
        w.all.party.dashes = 2;
    }
}
/// Whether the line is one of the list asked for, and what is written in its place.
pub fn lists(w: &mut World, said: &str) -> Option<Option<Text>> {
    // Classes are only those of the run being played.
    let team: &[Mate] = if w.dungeon { &w.run.team } else { &[] };
    let party = &mut w.all.party;
    if party.dashes == 0 {
        return None;
    }
    if said.starts_with("-----") {
        party.dashes -= 1;
        return Some((party.dashes == 0 && !party.all.is_empty()).then(|| listed(party, &w.own, team)));
    }
    if said.starts_with("You are not") {
        party.dashes = 0;
        return None;
    }
    let ours = said.trim().is_empty() || ["Party Members", "Party Leader: ", "Party Moderators: "].iter().any(|p| said.starts_with(p));
    ours.then_some(None)
}
fn listed(party: &Party, own: &str, team: &[Mate]) -> Text {
    let line = |text: &str| crate::text::styled(&crate::text::amp(text));
    let button = |text: &str, command: String, tip: &str| {
        let mut text = line(text);
        text.style.click = Some(TextClick::RunCommand(command));
        text.style.hover = Some(TextHover::Text(Box::new(line(tip))));
        text
    };
    let leads = party.leads(own);
    let mut out = line(&format!("&9&m&l----------------------------------\n  &aParty Members ({})\n", party.all.len()));
    if leads {
        out = out.append(button("  &9[Warp] ", "/p warp".into(), "&7Warp Party")).append(button("&e[Invite] ", "/p settings allinvite".into(), "&7Toggle AllInvite")).append(button("&4[Disband]\n", "/p disband".into(), "&c&lBE CAREFUL"));
    }
    let mut all: Vec<&Member> = party.all.iter().collect();
    all.sort_by_key(|m| m.role);
    for member in all {
        let mark = match member.role { Role::Leader => " &e(Leader)", Role::Moderator => " &e(Moderator)", Role::Member => "" };
        out = out.append(line(&format!("\n  {}● {}{mark}", if member.away { "&c" } else { "&a" }, classed(member, team))));
        if leads && member.name != own {
            out = out.append(button(" &c[Kick]", format!("/p kick {}", member.name), &format!("&cKicks {}", member.name))).append(button(" &a[Transfer]", format!("/p transfer {}", member.name), &format!("&aTransfers the party to &f{}", member.name)));
        }
    }
    out.append(line("\n&9&m&l----------------------------------"))
}
/// "[M] > [MVP+] Steve": the initial of their class, in its colour, where it is known.
fn classed(member: &Member, team: &[Mate]) -> String {
    match team.iter().find(|m| m.name == member.name).map(|m| m.class).filter(|c| *c != Class::Empty) {
        Some(class) => format!("{}[{}] §7> §r{}", class.code(), &class.name()[..1], shown(member)),
        None => shown(member),
    }
}
fn shown(member: &Member) -> String {
    if member.rank.is_empty() { format!("§7{}", member.name) } else { format!("{} {}", member.rank, member.name) }
}
/// `/pcbl`: whose requests are not answered.
pub fn command(w: &mut World, words: &str) {
    let (word, name) = words.split_once(' ').unwrap_or((words, ""));
    let name = name.trim();
    match word {
        "add" | "remove" if !name.is_empty() => {
            if word == "add" {
                w.records.all.insert(bar(name), 1.0);
            } else {
                w.records.all.remove(&bar(name));
            }
            w.records.dirty = true;
            w.out.tell(format!("&a{} &b{name}", if word == "add" { "Added" } else { "Removed" }));
        }
        "clear" => {
            w.records.all.retain(|k, _| !k.starts_with("barred."));
            w.records.dirty = true;
            w.out.tell("&aCleared the party command blacklist.");
        }
        _ => {
            let names: Vec<&str> = w.records.all.keys().filter_map(|k| k.strip_prefix("barred.")).collect();
            let line = if names.is_empty() { "&eThe party command blacklist is empty. &7/pcbl <add|remove> <name>".into() } else { format!("&aParty command blacklist: &f{}", names.join(", ")) };
            w.out.tell(line);
        }
    }
}

pub const HUDS: &[Element] = &[element("partyhud", "Party HUD", [10.0, 380.0], || on("partyhud"), hud)];
fn hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let example;
    let party = if sample && w.all.party.all.is_empty() {
        let member = |name: &str, rank: &str, role, away| Member { name: name.into(), rank: rank.into(), role, away };
        example = Party {
            all: vec![member("Alex", "§6[MVP§c++§6]", Role::Leader, false), member("Sunny", "§b[MVP§c+§b]", Role::Moderator, false), member("Steve", "§a[VIP]", Role::Member, true)],
            invites: vec!["Efe".into()],
            ..Party::default()
        };
        &example
    } else {
        &w.all.party
    };
    if party.all.is_empty() {
        return None;
    }
    let mut wide = pen.text(&format!("§d§lParty §7({})", party.all.len()), [0.0; 2], WHITE);
    let mut y = 11.0;
    let mut row = |pen: &mut Pen, mark: &str, text: &str| {
        pen.middle(mark, [4.0, y], WHITE, 1.0);
        wide = wide.max(pen.text(text, [11.0, y], WHITE));
        y += 9.0;
    };
    let mut all: Vec<&Member> = party.all.iter().collect();
    all.sort_by_key(|m| m.role);
    for member in all {
        let mark = match member.role { Role::Leader => "§6♚", Role::Moderator => "§e♦", Role::Member => "§7•" };
        row(pen, mark, &format!("{} {}●", shown(member), if member.away { "§c" } else { "§a" }));
    }
    if is("partyhud.invites") {
        party.invites.iter().for_each(|name| row(pen, "§8»", &format!("§7{name} §8(invited)")));
    }
    Some([wide, y])
}

/// " Steve: Mage (40)"
fn of_party(line: &str) -> Option<(&str, Class, u32)> {
    let (name, rest) = line.trim().split_once(' ')?;
    let (class, level) = rest.trim().strip_suffix(')')?.split_once('(')?;
    let class = Class::named(class.trim());
    (class != Class::Empty).then_some((name.trim_end_matches(':'), class, level.parse().ok()?))
}
const ORDER: [Class; 5] = [Class::Archer, Class::Tank, Class::Berserk, Class::Healer, Class::Mage];
fn missing(lines: &[String]) -> Vec<Class> {
    let has: Vec<Class> = lines.iter().filter_map(|l| of_party(&plain(l)).map(|m| m.1)).collect();
    ORDER.into_iter().filter(|c| !has.contains(c)).collect()
}
fn finder(title: &str) -> bool {
    title.trim() == "Party Finder"
}
/// The class last chosen, kept from one game to the next.
fn choose(w: &mut World, class: Class) {
    let n = f64::from(class as u8);
    if class != Class::Empty && w.records.best("class") != Some(n) {
        w.records.all.insert("class".into(), n);
        w.records.dirty = true;
    }
}
fn chosen(w: &World) -> Class {
    w.records.best("class").and_then(|n| Class::ALL.get(n as usize).copied()).unwrap_or_default()
}
/// Green for a party without the player's class, red for one that has it.
fn party_tint(own: Class, missing: &[Class]) -> Option<u32> {
    (own != Class::Empty).then(|| if missing.contains(&own) { 0xFF14_8C14 } else { 0xFFA0_1414 })
}
fn read_finder(w: &mut World, host: &dyn ClientHost) {
    if !matches!(w.menu.trim(), "Party Finder" | "Catacombs Gate") {
        w.all.party.heads.clear();
        return;
    }
    let Some(menu) = host.screen_menu() else { return };
    let read = |n: usize| menu.slot(host, n).flatten().map(|s| (item::plain_id(host, &s), item::lines(host, &s)));
    if !finder(&w.menu) {
        if let Some(class) = read(45).and_then(|(_, lines)| lines.iter().find_map(|l| plain(l).strip_prefix("Currently Selected: ").map(Class::named))) {
            choose(w, class);
        }
        return;
    }
    // Kuudra's finder has no classes.
    let dungeon = read(50).is_none_or(|(_, lines)| !lines.iter().any(|l| plain(l).starts_with("Combat Level: ")));
    let slots = (10..35).filter(|n| (1..8).contains(&(n % 9))).chain([44]);
    w.all.party.heads = slots
        .filter(|_| dungeon)
        .filter_map(|n| {
            let (_, lines) = read(n).filter(|(id, _)| id == "player_head")?;
            let level = lines.iter().find_map(|l| plain(l).trim().strip_prefix("Dungeon Level Required: ")?.parse().ok()).unwrap_or(0);
            Some((n, level, missing(&lines)))
        })
        .collect();
}
/// Over the items of the Party Finder.
pub fn over_menu(pen: &mut Pen, w: &World, screen: &ScreenView<'_>) {
    if !on("finder") || !finder(&w.menu) {
        return;
    }
    let host = pen.host;
    let (own, menu) = (chosen(w), host.screen_menu().filter(|_| is("finder.colors")));
    if own == Class::Empty && menu.is_some() && !w.all.party.heads.is_empty() {
        pen.text_at("§cYour class is unknown: open the Catacombs Gate once", [screen.rect[0], screen.rect[1] - 10.0], WHITE, 1.0, true);
    }
    for (slot, level, missing) in &w.all.party.heads {
        let Some([x, y]) = host.screen_slot(*slot).map(|[x, y]| [screen.rect[0] + x, screen.rect[1] + y]) else { continue };
        if let (Some(menu), Some(tint)) = (menu, party_tint(own, missing)) {
            crate::chests::tinted(pen, [x, y], tint, menu.slot(host, *slot).flatten().as_ref(), screen.mouse);
        }
        if *level > 0 && is("finder.level") {
            let text = format!("§c{level}");
            pen.text_at(&text, [x + 16.0 - pen.width(&text) * 0.6, y], WHITE, 0.6, true);
        }
        if is("finder.missing") {
            for (n, two) in missing.chunks(2).take(2).enumerate() {
                let text: String = two.iter().map(|c| format!("{}§l{}", c.code(), &c.name()[..1])).collect();
                pen.text_at(&text, [x, y + 10.0 - 6.0 * n as f32], WHITE, 0.65, true);
            }
        }
    }
}
fn level_code(level: u32) -> &'static str {
    ["§7", "§f", "§e", "§a", "§2", "§b", "§9", "§d", "§6", "§c", "§c§l"][(level / 5).min(10) as usize]
}
/// The tooltip of a party: its lines written anew, and the classes it misses.
pub fn tooltip(w: &World, lines: &mut Vec<(Text, u32)>) {
    if !on("finder") || !finder(&w.menu) || w.all.party.heads.is_empty() {
        return;
    }
    let mut left = ORDER.to_vec();
    let mut party = false;
    for line in lines.iter_mut() {
        let said = plain(&crate::text::flat(&line.0));
        party |= said.trim().starts_with("Members:") || said.trim().starts_with("Dungeon: ");
        if let Some((name, class, level)) = of_party(&said) {
            party = true;
            left.retain(|c| *c != class);
            line.0 = crate::text::styled(&format!(" §b{name}: §e{} {}{level}", class.name(), level_code(level)));
        }
    }
    if party && is("finder.list") {
        let own = chosen(w);
        let names: Vec<String> = left.iter().map(|c| if *c == own { format!("{}§l{}§r", c.code(), c.name()) } else { format!("§7{}", c.name()) }).collect();
        lines.push(crate::text::tip(&format!("§cMissing: {}", names.join("§7, "))));
    }
}
/// The floor a line of the chat says is entered: Hypixel then wants half a minute before the next.
pub fn enters(said: &str) -> bool {
    let Some((_, rest)) = said.split_once(" entered ") else { return false };
    let rest = rest.strip_prefix("MM ").unwrap_or(rest);
    let Some(floor) = rest.strip_prefix("The Catacombs, ").and_then(|r| r.strip_suffix('!')) else { return false };
    floor == "Entrance" || floor.strip_prefix("Floor ").is_some_and(|n| (1..=7).contains(&roman(n)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone};

    fn hears(party: &mut Party, line: &str) {
        party.hear(line, &plain(line), "Own");
    }
    #[test]
    fn the_party_is_followed() {
        let mut party = Party::default();
        hears(&mut party, "§6[MVP§c++§6] Own§e invited §b[MVP] Alex §eto the party! They have 60 seconds to accept.");
        assert!(party.leads("Own") && party.invites == ["Alex"]);
        hears(&mut party, "§b[MVP] Alex §ejoined the party.");
        assert_eq!((party.all.len(), party.invites.len()), (2, 0));
        assert_eq!(party.all[1].rank, "§b[MVP]");
        hears(&mut party, "§eThe party was transferred to §b[MVP] Alex §eby §6[MVP§c++§6] Own");
        assert!(party.leads("Alex") && !party.leads("Own"));
        hears(&mut party, "§b[MVP] Alex §ehas left the party.");
        assert_eq!(party.all.len(), 1);
        hears(&mut party, "§eYou left the party.");
        assert!(party.all.is_empty() && party.former.contains(&"alex".to_owned()));
        hears(&mut party, "§eYou have joined §b[MVP] Alex's §eparty!");
        assert!(party.leads("Alex") && party.all.len() == 2);
    }
    #[test]
    fn its_list_is_read_and_written_anew() {
        let _alone = alone();
        let mut w = World::default();
        w.own = "Own".into();
        sends(&mut w, "p list");
        let lines = ["§9-----------------------------", "§6Party Members (3)", "", "§eParty Leader: §6[MVP§c++§6] Own §a●", "", "§eParty Members: §b[MVP] Alex§a ● §7Steve§c ●", "§9-----------------------------"];
        let mut last = None;
        for line in lines {
            let own = w.own.clone();
            w.all.party.hear(line, &plain(line), &own);
            last = lists(&mut w, &plain(line)).unwrap_or_else(|| panic!("{line}"));
        }
        let text = last.unwrap().plain();
        assert!(text.contains("Party Members (3)") && text.contains("[Kick]") && text.contains("[Disband]"), "{text}");
        assert_eq!(w.all.party.all.iter().map(|m| m.away).collect::<Vec<_>>(), [false, false, true]);
        assert!(lists(&mut w, "Hello").is_none());
        assert!(!text.contains("] > "), "{text}");
        // In a dungeon, each one's class goes before the name.
        w.dungeon = true;
        w.run.team = [("Own", Class::Mage), ("Alex", Class::Berserk)].map(|(name, class)| { let mut m = Mate::default(); (m.name, m.class) = (name.into(), class); m }).into();
        sends(&mut w, "p list");
        lists(&mut w, "-----");
        let text = lists(&mut w, "-----").flatten().unwrap().plain();
        assert!(text.contains("[M] > [MVP++] Own") && text.contains("[B] > [MVP] Alex") && !text.contains("] > Steve"), "{text}");
    }
    #[test]
    fn a_reparty_disbands_and_invites_everyone_back() {
        let _alone = alone();
        let mut w = World::default();
        w.own = "Own".into();
        let host = Fake::default();
        let tick = |w: &mut World, later: u64| {
            w.now += later;
            w.out = crate::world::Out::default();
            hear(w, &host, &What::Tick);
            std::iter::from_fn(|| w.out.next_command()).collect::<Vec<_>>()
        };
        reparty(&mut w);
        assert_eq!(w.out.next_command().as_deref(), Some("p list"));
        for line in ["§6Party Members (3)", "§eParty Leader: §6[MVP§c++§6] Own §a●", "§eParty Members: §b[MVP] Alex§a ● §7Steve§c ●", "§cAlex has disbanded nothing"] {
            w.all.party.hear(line, &plain(line), "Own");
        }
        assert_eq!(tick(&mut w, LISTS), ["p disband"]);
        w.all.party.hear("§6Own §ehas disbanded the party!", "Own has disbanded the party!", "Own");
        assert_eq!(tick(&mut w, APART), ["p invite Alex"]);
        assert_eq!(tick(&mut w, APART), ["p invite Steve"]);
        assert!(tick(&mut w, APART).is_empty());
        // A list that never comes disbands nothing.
        w.all.party.join("Own", Role::Leader);
        w.all.party.join("Alex", Role::Member);
        reparty(&mut w);
        assert!(tick(&mut w, LISTS).is_empty() && w.out.lines[0].contains("Reparty"));
    }
    #[test]
    fn requests_are_answered() {
        let _alone = alone();
        let mut w = World::default();
        w.own = "Own".into();
        let host = Fake::default();
        let asked = |w: &mut World, line: &str| {
            w.out = crate::world::Out::default();
            ask(w, &host, "Alex", line);
            w.out.next_command()
        };
        assert_eq!(asked(&mut w, "!m7").as_deref(), Some("joininstance MASTER_CATACOMBS_FLOOR_SEVEN"));
        assert_eq!(asked(&mut w, "!f 0").as_deref(), Some("joininstance CATACOMBS_ENTRANCE"));
        assert_eq!(asked(&mut w, "!t5").as_deref(), Some("joininstance KUUDRA_INFERNAL"));
        HQL.store(true, std::sync::atomic::Ordering::Relaxed);
        let both = [asked(&mut w, "!m6"), asked(&mut w, "!t5")];
        HQL.store(false, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(both, [Some("joininstance MASTER_CATACOMBS_FLOOR_SIX".to_owned()), None], "Kuudra is HQL's");
        for (line, starts) in [("!ping", "pc Ping: "), ("!fps", "pc FPS: "), ("!time", "pc Time: "), ("!coords", "pc x: ")] {
            assert!(asked(&mut w, line).is_some_and(|c| c.starts_with(starts)), "{line}");
        }
        // Someone needs a pause: it is told at once, and to all when the run is over.
        assert_eq!(asked(&mut w, "!dt food"), None);
        assert!(w.out.lines[0].contains("food") && w.all.party.rests["Alex"] == "food");
        over(&mut w);
        assert_eq!(w.out.next_command().as_deref(), Some("pc Players needing DT: Alex"));
        assert!(w.all.party.rests.is_empty());
        assert_eq!(asked(&mut w, "!m8"), None);
        assert_eq!(asked(&mut w, "hello"), None);
        // The party goes to whom the start of a name stands for, when it is ours to give.
        for name in ["Own", "Alex", "Kribbage_Player", "Krib1234", "NotKrib"] {
            w.all.party.join(name, if name == "Own" { Role::Leader } else { Role::Member });
        }
        assert_eq!(asked(&mut w, "!pt krib").as_deref(), Some("p transfer Krib1234"));
        assert_eq!(asked(&mut w, "!pt KRIBB").as_deref(), Some("p transfer Kribbage_Player"));
        assert_eq!(asked(&mut w, "!pt notk").as_deref(), Some("p transfer NotKrib"));
        assert_eq!(asked(&mut w, "!pt").as_deref(), Some("p transfer Alex"));
        assert_eq!(asked(&mut w, "!pt own"), None);
        // Nobody known by that name: the list is asked for, and read before the party goes.
        assert_eq!(asked(&mut w, "!pt ste").as_deref(), Some("p list"));
        assert_eq!(asked(&mut w, "!pt ste"), None, "asked already");
        w.all.party.join("Steve", Role::Member);
        w.out = crate::world::Out::default();
        hear(&mut w, &host, &What::Tick);
        assert_eq!(w.out.next_command(), None);
        w.now += LISTS;
        hear(&mut w, &host, &What::Tick);
        assert_eq!(w.out.next_command().as_deref(), Some("p transfer Steve"));
        w.all.party.lead("Krib1234", "Own");
        assert_eq!(asked(&mut w, "!pt alex"), None);
        command(&mut w, "add Alex");
        assert_eq!(asked(&mut w, "!m7"), None);
    }
    #[test]
    fn parties_take_the_colour_of_whether_they_want_the_player() {
        let _alone = crate::tests::alone();
        let mut w = World::default();
        assert_eq!((chosen(&w), party_tint(chosen(&w), &ORDER)), (Class::Empty, None));
        choose(&mut w, Class::Mage);
        // Not knowing now doesn't forget it, nor does another game.
        choose(&mut w, Class::Empty);
        w.records = crate::world::Records::read(&w.records.write());
        assert_eq!(chosen(&w), Class::Mage);
        assert_eq!(party_tint(Class::Mage, &[Class::Archer, Class::Mage]), Some(0xFF14_8C14));
        assert_eq!(party_tint(Class::Mage, &[Class::Archer]), Some(0xFFA0_1414));
        w.hear(&crate::tests::Fake::default(), "§aYou have selected the §bArcher §aDungeon Class!");
        assert_eq!(chosen(&w), Class::Archer);
    }
    #[test]
    fn the_finder_says_who_is_missing() {
        assert_eq!(of_party(" Steve: Mage (40)"), Some(("Steve", Class::Mage, 40)));
        let lines = ["§5 §7Members:", " §bSteve§f: §eMage§b (§e40§b)", " §bAlex§f: §eTank§b (§e30§b)"].map(str::to_owned);
        assert_eq!(missing(&lines), [Class::Archer, Class::Berserk, Class::Healer]);
        assert!(enters("[MVP+] Steve entered MM The Catacombs, Floor VII!"));
        assert!(!enters("Steve entered the room"));
    }
}
