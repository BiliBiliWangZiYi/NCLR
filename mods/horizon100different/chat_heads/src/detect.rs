// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.
//
// A Rust port of the sender detection in Chat Heads by dzwdz
// (ChatHeads.java and ComponentProcessor.java, https://github.com/dzwdz/chat_heads).

//! Whose message a chat line is, and where in the line their head goes.
//!
//! Free of the game's API, so it has tests: `lib.rs` mirrors the game's text into [`Node`]s,
//! asks [`detect`], and puts the head into the real text at the [`Spot`] it answers.

/// One step from a component to a component inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Child(usize),
    Arg(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Literal(String),
    Translatable { key: String, args: Vec<Node> },
    /// A player head that is in the text already.
    Head,
    /// Anything else: a selector, a score, a key name, a sprite.
    Other,
}

/// What a component's own style says about clicking it.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    /// Nothing: the enclosing component's click applies.
    Inherit,
    /// Suggests `/tell <name>`, as vanilla's player names do.
    Tell(String),
    /// Some other action.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub kind: Kind,
    pub click: Click,
    pub children: Vec<Node>,
}

/// One player from the Tab list.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub uuid: u128,
    /// The account name.
    pub name: String,
    /// The name as the Tab list draws it, without styles.
    pub display: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    /// At the very start of the line.
    Front,
    /// Right before the component at this path.
    Before(Vec<Step>),
    /// Inside the literal at this path, before this byte of its text.
    Inside(Vec<Step>, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub uuid: u128,
    /// The account name of the player whose head it is.
    pub name: String,
    pub spot: Spot,
}

/// The names a message is searched for, each with the player it belongs to.
#[derive(Default)]
struct Names<'a> {
    entries: Vec<(String, Vec<char>, &'a Player)>,
}

impl<'a> Names<'a> {
    fn position(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|(n, _, _)| n == name)
    }

    fn get(&self, name: &str) -> Option<&'a Player> {
        self.position(name).and_then(|i| self.entries.get(i)).map(|(_, _, p)| *p)
    }

    /// An account name: it wins over whatever had the name before.
    fn add_profile(&mut self, player: &'a Player) {
        let name = strip_codes(&player.name);
        if name.is_empty() {
            return;
        }
        match self.position(&name) {
            Some(i) => {
                if let Some(entry) = self.entries.get_mut(i) {
                    entry.2 = player;
                }
            }
            None => self.insert(name, player),
        }
    }

    /// A Tab list name: it never takes a name that is in use.
    fn add_display(&mut self, player: &'a Player) {
        let name = strip_codes(&player.display);
        if name.trim().is_empty() || self.position(&name).is_some() {
            return;
        }
        self.insert(name, player);
    }

    /// A nickname for a name that is here already.
    fn add_alias(&mut self, nickname: &str, target: &str) {
        let Some(player) = self.get(target) else {
            return;
        };
        if nickname.is_empty() || self.position(nickname).is_some() {
            return;
        }
        self.insert(nickname.to_owned(), player);
    }

    fn insert(&mut self, name: String, player: &'a Player) {
        let chars: Vec<char> = name.chars().collect();
        // Longest first, so that of two names starting alike the fuller one is tried first.
        let at = self.entries.partition_point(|(_, c, _)| c.len() >= chars.len());
        self.entries.insert(at, (name, chars, player));
    }
}

/// `text` without its `§` formatting codes.
pub fn strip_codes(text: &str) -> String {
    visible_chars(text).map(|(_, c)| c).collect()
}

/// The characters of `text` that are drawn, each with the byte it starts at.
fn visible_chars(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut chars = text.char_indices();
    std::iter::from_fn(move || loop {
        let (at, c) = chars.next()?;
        if c == '§' {
            chars.next();
            continue;
        }
        return Some((at, c));
    })
}

/// Splits a literal's text before byte `at`. A `§` code lasts until the end of its literal, so
/// the codes in force at the split are repeated at the start of the right part, which becomes a
/// literal of its own.
pub fn split_legacy(text: &str, at: usize) -> (String, String) {
    let at = if text.is_char_boundary(at) { at } else { 0 };
    let (left, right) = text.split_at(at);
    let mut colour: Option<char> = None;
    let mut decorations: Vec<char> = Vec::new();
    let mut chars = left.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            continue;
        }
        let Some(code) = chars.next() else { break };
        let code = code.to_ascii_lowercase();
        match code {
            '0'..='9' | 'a'..='f' => {
                colour = Some(code);
                decorations.clear();
            }
            'k'..='o' => {
                if !decorations.contains(&code) {
                    decorations.push(code);
                }
            }
            'r' => {
                colour = None;
                decorations.clear();
            }
            _ => {}
        }
    }
    let mut rest = String::new();
    for code in colour.into_iter().chain(decorations) {
        rest.push('§');
        rest.push(code);
    }
    rest.push_str(right);
    (left.to_owned(), rest)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The first place in `text` where one of the names stands as a word of its own.
fn scan<'a>(text: &[char], names: &Names<'a>) -> Option<(usize, &'a Player)> {
    let mut inside_word = false;
    for (i, &c) in text.iter().enumerate() {
        // "tom" is not in "custom".
        if inside_word && is_word(c) {
            continue;
        }
        for (_, name, player) in &names.entries {
            let end = i + name.len();
            let Some(candidate) = text.get(i..end) else {
                continue;
            };
            if candidate != name.as_slice() {
                continue;
            }
            // "tom" is not in "tomato".
            let ends_as_word = name.last().is_some_and(|&c| is_word(c));
            if ends_as_word && text.get(end).is_some_and(|&c| is_word(c)) {
                continue;
            }
            return Some((i, *player));
        }
        inside_word = is_word(c);
    }
    None
}

/// How many arguments of a translatable may hold the sender's name. Vanilla's `<%s> %s` has the
/// name first and the message second; the message is not searched.
fn searched_args(key: &str, count: usize) -> usize {
    if key == "chat.type.text" { count.min(1) } else { count }
}

fn has_head(node: &Node) -> bool {
    if node.children.iter().any(has_head) {
        return true;
    }
    match &node.kind {
        Kind::Head => true,
        Kind::Translatable { args, .. } => args.iter().any(has_head),
        _ => false,
    }
}

fn found(player: &Player, spot: Spot) -> Found {
    Found { uuid: player.uuid, name: player.name.clone(), spot }
}

/// The first component that suggests `/tell <a known name>` when clicked.
fn find_tell(node: &Node, inherited: Option<&str>, path: &mut Vec<Step>, names: &Names) -> Option<Found> {
    let click = match &node.click {
        Click::Inherit => inherited,
        Click::Tell(name) => Some(name.as_str()),
        Click::Other => None,
    };
    let empty = node.children.is_empty() && matches!(&node.kind, Kind::Literal(t) if t.is_empty());
    if !empty
        && let Some(player) = click.and_then(|name| names.get(name))
    {
        let spot = if path.is_empty() { Spot::Front } else { Spot::Before(path.clone()) };
        return Some(found(player, spot));
    }
    if let Kind::Translatable { key, args } = &node.kind {
        for (i, arg) in args.iter().enumerate().take(searched_args(key, args.len())) {
            path.push(Step::Arg(i));
            let hit = find_tell(arg, None, path, names);
            path.pop();
            if hit.is_some() {
                return hit;
            }
        }
    }
    for (i, child) in node.children.iter().enumerate() {
        path.push(Step::Child(i));
        let hit = find_tell(child, click, path, names);
        path.pop();
        if hit.is_some() {
            return hit;
        }
    }
    None
}

/// Literals that follow each other, read as one text: a name may be split over several of them,
/// each with its own colour.
type Run<'t> = Vec<(Vec<Step>, &'t str)>;

fn scan_run(run: &Run, names: &Names) -> Option<Found> {
    let mut chars = Vec::new();
    let mut origins = Vec::new();
    for (index, (_, text)) in run.iter().enumerate() {
        for (byte, c) in visible_chars(text) {
            chars.push(c);
            origins.push((index, byte));
        }
    }
    let (at, player) = scan(&chars, names)?;
    let &(index, byte) = origins.get(at)?;
    let (path, _) = run.get(index)?;
    Some(found(player, Spot::Inside(path.clone(), byte)))
}

fn walk<'t>(node: &'t Node, path: &mut Vec<Step>, run: &mut Run<'t>, names: &Names) -> Option<Found> {
    match &node.kind {
        Kind::Literal(text) => {
            if !text.is_empty() {
                run.push((path.clone(), text.as_str()));
            }
        }
        other => {
            // Anything that is not a literal ends the run.
            if let Some(hit) = scan_run(run, names) {
                return Some(hit);
            }
            run.clear();
            if let Kind::Translatable { key, args } = other {
                for (i, arg) in args.iter().enumerate().take(searched_args(key, args.len())) {
                    path.push(Step::Arg(i));
                    let hit = find_name(arg, path, names);
                    path.pop();
                    if hit.is_some() {
                        return hit;
                    }
                }
            }
        }
    }
    for (i, child) in node.children.iter().enumerate() {
        path.push(Step::Child(i));
        let hit = walk(child, path, run, names);
        path.pop();
        if hit.is_some() {
            return hit;
        }
    }
    None
}

fn find_name(node: &Node, path: &mut Vec<Step>, names: &Names) -> Option<Found> {
    let mut run = Run::new();
    walk(node, path, &mut run, names).or_else(|| scan_run(&run, names))
}

/// Whose head `message` gets and where. `sender` is the player the server says sent it, when it
/// says so; without one the sender is guessed from the text among all `players`. `aliases` are
/// `(nickname, account name)` pairs.
pub fn detect(
    message: &Node,
    sender: Option<&Player>,
    players: &[Player],
    aliases: &[(String, String)],
) -> Option<Found> {
    if has_head(message) {
        return None;
    }
    let candidates: Vec<&Player> = match sender {
        Some(player) => vec![player],
        None => players.iter().collect(),
    };
    let mut names = Names::default();
    for player in &candidates {
        names.add_profile(player);
    }
    if let Some(hit) = find_tell(message, None, &mut Vec::new(), &names) {
        return Some(hit);
    }
    for player in &candidates {
        names.add_display(player);
    }
    for (nickname, target) in aliases {
        names.add_alias(nickname, target);
    }
    if let Some(hit) = find_name(message, &mut Vec::new(), &names) {
        return Some(hit);
    }
    sender.map(|player| found(player, Spot::Front))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(text: &str) -> Node {
        Node { kind: Kind::Literal(text.to_owned()), click: Click::Inherit, children: Vec::new() }
    }

    fn with(mut node: Node, children: Vec<Node>) -> Node {
        node.children = children;
        node
    }

    fn translated(key: &str, args: Vec<Node>) -> Node {
        Node { kind: Kind::Translatable { key: key.to_owned(), args }, click: Click::Inherit, children: Vec::new() }
    }

    fn clicking(mut node: Node, click: Click) -> Node {
        node.click = click;
        node
    }

    fn player(uuid: u128, name: &str) -> Player {
        Player { uuid, name: name.to_owned(), display: name.to_owned() }
    }

    fn online() -> Vec<Player> {
        vec![player(1, "Steve"), player(2, "Alex"), player(3, "tom")]
    }

    fn guess(message: &Node) -> Option<Found> {
        detect(message, None, &online(), &[])
    }

    #[test]
    fn a_vanilla_message_gets_the_head_before_the_clickable_name() {
        let name = clicking(lit("Steve"), Click::Tell("Steve".to_owned()));
        let message = translated("chat.type.text", vec![name, lit("hi Alex")]);
        let hit = guess(&message).unwrap();
        assert_eq!(hit.uuid, 1);
        assert_eq!(hit.spot, Spot::Before(vec![Step::Arg(0)]));
    }

    #[test]
    fn a_click_is_inherited_by_the_children() {
        let inner = with(lit(""), vec![lit("[Mod] "), lit("whoever")]);
        let message = with(lit(""), vec![clicking(inner, Click::Tell("Alex".to_owned())), lit(": hi")]);
        let hit = guess(&message).unwrap();
        assert_eq!((hit.uuid, hit.spot), (2, Spot::Before(vec![Step::Child(0)])));
    }

    #[test]
    fn a_click_on_the_whole_line_puts_the_head_in_front() {
        let message = clicking(lit("someone whispers"), Click::Tell("Steve".to_owned()));
        assert_eq!(guess(&message).unwrap().spot, Spot::Front);
    }

    #[test]
    fn a_plugin_line_gets_the_head_before_the_name() {
        let hit = guess(&lit("[VIP] Steve: hello")).unwrap();
        assert_eq!((hit.uuid, hit.spot), (1, Spot::Inside(vec![], 6)));
    }

    #[test]
    fn a_name_split_over_two_colours_is_found() {
        let message = with(lit(""), vec![lit("Ste"), lit("ve: hello")]);
        assert_eq!(guess(&message).unwrap().spot, Spot::Inside(vec![Step::Child(0)], 0));
    }

    #[test]
    fn a_name_that_starts_in_the_second_literal_points_there() {
        let message = with(lit(""), vec![lit("[Admin] "), lit(">> Alex: hey")]);
        assert_eq!(guess(&message).unwrap().spot, Spot::Inside(vec![Step::Child(1)], 3));
    }

    #[test]
    fn something_that_is_not_text_ends_the_run() {
        let gap = Node { kind: Kind::Other, click: Click::Inherit, children: Vec::new() };
        let message = with(lit(""), vec![lit("Ste"), gap, lit("ve: hello")]);
        assert_eq!(guess(&message), None);
    }

    #[test]
    fn a_name_inside_a_word_does_not_count() {
        assert_eq!(guess(&lit("custom")), None);
        assert_eq!(guess(&lit("tomato")), None);
        assert_eq!(guess(&lit("Steve_2 joined")), None);
        assert_eq!(guess(&lit("so tom, hi")).unwrap().uuid, 3);
    }

    #[test]
    fn the_first_name_in_the_line_wins() {
        assert_eq!(guess(&lit("Alex: where is Steve")).unwrap().uuid, 2);
    }

    #[test]
    fn of_two_names_starting_alike_the_longer_one_wins() {
        let players = vec![player(1, "Bob"), player(2, "Bob-2")];
        let hit = detect(&lit("Bob-2: hi"), None, &players, &[]).unwrap();
        assert_eq!(hit.uuid, 2);
    }

    #[test]
    fn colour_codes_do_not_hide_a_name() {
        // `§` is two bytes, so the name starts at byte 3.
        assert_eq!(guess(&lit("§aSteve§r: hi")).unwrap().spot, Spot::Inside(vec![], 3));
        assert_eq!(guess(&lit("§aSte§lve: hi")).unwrap().uuid, 1);
    }

    #[test]
    fn a_split_keeps_the_colour_and_style_in_force() {
        assert_eq!(split_legacy("§aSteve: hi", 3), ("§a".to_owned(), "§aSteve: hi".to_owned()));
        assert_eq!(split_legacy("§c§l[VIP] Steve", 12), ("§c§l[VIP] ".to_owned(), "§c§lSteve".to_owned()));
        assert_eq!(split_legacy("§c[!]§r Steve", 10), ("§c[!]§r ".to_owned(), "Steve".to_owned()));
        assert_eq!(split_legacy("§l§bX Steve", 8), ("§l§bX ".to_owned(), "§bSteve".to_owned()));
        assert_eq!(split_legacy("[VIP] Steve", 6), ("[VIP] ".to_owned(), "Steve".to_owned()));
    }

    #[test]
    fn a_split_off_a_character_boundary_does_not_panic() {
        assert_eq!(split_legacy("§a", 1), (String::new(), "§a".to_owned()));
        assert_eq!(split_legacy("abc", 99), (String::new(), "abc".to_owned()));
    }

    #[test]
    fn the_message_text_of_vanilla_chat_is_not_searched() {
        let message = translated("chat.type.text", vec![lit("Server"), lit("hello Steve")]);
        assert_eq!(guess(&message), None);
    }

    #[test]
    fn other_translatables_are_searched_in_every_argument() {
        let message = translated("death.attack.mob", vec![lit("Zombie"), lit("Alex")]);
        assert_eq!(guess(&message).unwrap().spot, Spot::Inside(vec![Step::Arg(1)], 0));
    }

    #[test]
    fn a_known_sender_is_the_only_candidate() {
        let players = online();
        let steve = players.first();
        let hit = detect(&lit("Alex says hi to Steve"), steve, &players, &[]).unwrap();
        assert_eq!((hit.uuid, hit.spot), (1, Spot::Inside(vec![], 16)));
    }

    #[test]
    fn a_known_sender_whose_name_is_nowhere_gets_the_head_in_front() {
        let players = online();
        let hit = detect(&lit("???: hi"), players.first(), &players, &[]).unwrap();
        assert_eq!((hit.uuid, hit.spot), (1, Spot::Front));
    }

    #[test]
    fn a_line_without_a_player_gets_nothing() {
        assert_eq!(guess(&lit("The server restarts in 5 minutes")), None);
        assert_eq!(guess(&lit("")), None);
    }

    #[test]
    fn a_line_with_a_head_already_is_left_alone() {
        let head = Node { kind: Kind::Head, click: Click::Inherit, children: Vec::new() };
        assert_eq!(guess(&with(lit(""), vec![head.clone(), lit("Steve: hi")])), None);
        assert_eq!(guess(&translated("chat.type.text", vec![head, lit("hi")])), None);
    }

    #[test]
    fn the_tab_list_name_is_found() {
        let players = vec![Player { uuid: 7, name: "xX_dark_Xx".to_owned(), display: "§6Максим".to_owned() }];
        let hit = detect(&lit("Максим: привет"), None, &players, &[]).unwrap();
        assert_eq!((hit.uuid, hit.name.as_str()), (7, "xX_dark_Xx"));
    }

    #[test]
    fn a_tab_list_name_does_not_take_another_players_account_name() {
        let players = vec![
            Player { uuid: 1, name: "Steve".to_owned(), display: "Steve".to_owned() },
            Player { uuid: 2, name: "impostor".to_owned(), display: "Steve".to_owned() },
        ];
        assert_eq!(detect(&lit("Steve: hi"), None, &players, &[]).unwrap().uuid, 1);
    }

    #[test]
    fn a_nickname_points_at_its_player() {
        let aliases = vec![("Boss".to_owned(), "Alex".to_owned()), ("Ghost".to_owned(), "nobody".to_owned())];
        assert_eq!(detect(&lit("Boss: hi"), None, &online(), &aliases).unwrap().uuid, 2);
        assert_eq!(detect(&lit("Ghost: hi"), None, &online(), &aliases), None);
    }
}
