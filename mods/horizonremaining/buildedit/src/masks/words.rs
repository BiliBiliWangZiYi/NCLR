//! What a mask does, in plain words.
use super::{Compare, Node, Part, Set, groups};
use crate::world::states::States;

/// "a, b and c"
fn list(l: &[String], and: &str) -> String {
    match l {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} {and} {last}", most.join(", ")),
    }
}
/// One name of a [`Set`]: "Oak Log", "logs", "Oak Stairs (exact state)".
pub fn name(name: &str, states: &States) -> String {
    if let Some(word) = name.strip_prefix('@') {
        return groups::find(word).map_or(word, |g| g.name).to_lowercase();
    }
    if let Some(tag) = name.strip_prefix('#') {
        return tag.trim_start_matches("minecraft:").replace(['_', '/'], " ");
    }
    let id = name.split('[').next().unwrap_or(name);
    let block = states.block(id).map_or(id, |b| &b.name);
    if name.contains('[') { format!("{block} (exact state)") } else { block.to_owned() }
}
fn blocks(s: &Set, states: &States, and: &str) -> String {
    let all: Vec<String> = s.names.iter().map(|n| name(n, states)).collect();
    if all.len() < 5 {
        return if all.is_empty() { "nothing".into() } else { list(&all, and) };
    }
    format!("{} {and} {} more", all[..3].join(", "), all.len() - 3)
}
/// "3 down, 1 east"
fn way(by: [i32; 3]) -> String {
    let words = [(by[1], "up", "down"), (by[0], "east", "west"), (by[2], "south", "north")];
    let l: Vec<String> = words.iter().filter(|w| w.0 != 0).map(|(n, more, less)| format!("{} {}", n.abs(), if *n > 0 { more } else { less })).collect();
    if l.is_empty() { "itself".into() } else { l.join(", ") }
}
/// One condition, to stand behind "blocks".
fn clause(n: &Node, so: bool, states: &States) -> String {
    let not = if so { "" } else { "not " };
    let of = |s: &Set| blocks(s, states, "or");
    let either = |yes: &str, no: &str| if so { yes.to_owned() } else { no.to_owned() };
    let many = |l: &[Node], so: bool, and: &str| list(&l.iter().map(|n| clause(n, so, states)).collect::<Vec<_>>(), and);
    match n {
        Node::Not(n) => clause(n, !so, states),
        Node::And(l) if l.len() == 1 => clause(&l[0], so, states),
        Node::Or(l) if l.len() == 1 => clause(&l[0], so, states),
        Node::And(l) if so => many(l, true, "and"),
        Node::Or(l) if !so => many(l, false, "and"),
        Node::Or(l) => format!("either {}", many(l, true, "or")),
        Node::And(l) => format!("either {}", many(l, false, "or")),
        Node::Offset(by, n) => format!("where the block {} is one {}", way(*by), clause(n, so, states)),
        Node::Block(s) => format!("{}made of {}", not, of(s)),
        Node::Above(s) => format!("{}under {}", not, of(s)),
        Node::Below(s) => format!("{}on top of {}", not, of(s)),
        Node::Near(r, s) if so => format!("within {r} blocks of {}", of(s)),
        Node::Near(r, s) => format!("more than {r} blocks from {}", of(s)),
        Node::Neighbour(s) => format!("{not}touching {}", of(s)),
        Node::Adjacent(s) => format!("{not}beside {}", of(s)),
        Node::Y(how, y) => match if so { *how } else { how.turned() } {
            Compare::Less => format!("below height {y}"),
            Compare::LessEqual => format!("up to height {y}"),
            Compare::Equal => format!("at height {y}"),
            Compare::NotEqual => format!("at any height but {y}"),
            Compare::GreaterEqual => format!("from height {y} up"),
            Compare::Greater => format!("above height {y}"),
        },
        Node::Slope(how, a) => {
            let how = match how {
                Compare::Less => "less than",
                Compare::LessEqual => "at most",
                Compare::Equal => "exactly",
                Compare::NotEqual => "other than",
                Compare::GreaterEqual => "at least",
                Compare::Greater => "more than",
            };
            format!("where the slope is {not}{how} {a}°")
        }
        Node::Angle(a, r) => format!("where the slope is {not}{} to {}°", (a - r).max(0.0), (a + r).min(180.0)),
        Node::Selection => either("in the selection", "outside the selection"),
        Node::Sky => either("under open sky", "under cover"),
        Node::Surface => either("on the surface", "not on the surface"),
        Node::Part(p) => {
            let place = match p {
                Part::Top => "on top surfaces",
                Part::Underside => "on undersides",
                Part::Wall => "on walls",
                Part::Edge => "on edges",
                Part::Nook => "in inner corners",
            };
            format!("{not}{place}")
        }
        Node::Random(part, _) => format!("in a random {}% of all places", if so { *part } else { 100 - part }),
        Node::Patches(_, part, _) => format!("in random patches over {}% of the area", if so { *part } else { 100 - part }),
        Node::Lua(_) => either("where the script says yes", "where the script says no"),
    }
}
fn flat<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
    if let Node::And(l) = n { l.iter().for_each(|n| flat(n, out)) } else { out.push(n) }
}
/// "Tools change only Stone and Andesite on the surface and from height 64 up."
pub fn tell(n: &Node, states: &States) -> String {
    let mut all = Vec::new();
    flat(n, &mut all);
    let (mut subject, mut never, mut rest) = (None, Vec::new(), Vec::new());
    for n in all {
        match n {
            Node::Block(s) if subject.is_none() => subject = Some(blocks(s, states, "and")),
            Node::Not(n) if matches!(&**n, Node::Block(_)) => {
                if let Node::Block(s) = &**n {
                    never.push(blocks(s, states, "and"));
                }
            }
            n => rest.push(clause(n, true, states)),
        }
    }
    // "a and b or c" would leave open what belongs together: what has an "or" comes last.
    rest.sort_by_key(|r| r.starts_with("either "));
    let (only, never) = (subject.is_some() || !rest.is_empty(), list(&never, "and"));
    match (only, never.is_empty()) {
        (false, true) => "Tools change every block.".into(),
        (false, false) => format!("Tools change every block except {never}."),
        _ => {
            let mut out = format!("Tools change only {}", subject.as_deref().unwrap_or("blocks"));
            if !rest.is_empty() {
                out += &format!(" {}", list(&rest, "and"));
            }
            if !never.is_empty() {
                out += &format!(", but never {never}");
            }
            out + "."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    use std::sync::Arc;
    #[test]
    fn masks_in_plain_words() {
        let s = Arc::new(sample());
        for (text, words) in [
            ("block = (stone, oak_stairs), surface, y >= 64", "Tools change only stone and oak_stairs on the surface and from height 64 up."),
            ("block != (@liquid, stone)", "Tools change every block except water and lava and stone."),
            ("top, !(near(3) = @liquid), block != stone", "Tools change only blocks on top surfaces and more than 3 blocks from water and lava, but never stone."),
            ("and{ block = @air, below = @solid }", "Tools change only air on top of solid blocks."),
            ("block = oak_stairs[half=top] !sky", "Tools change only oak_stairs (exact state) under cover."),
            ("block = stone | y < 4", "Tools change only blocks either made of stone or below height 4."),
            ("top | y > 80, sky", "Tools change only blocks under open sky and either on top surfaces or above height 80."),
            ("!(sky | selection)", "Tools change only blocks under cover and outside the selection."),
            ("random(30) slope >= 45", "Tools change only blocks in a random 30% of all places and where the slope is at least 45°."),
            ("offset(0, -2, 0){ surface }", "Tools change only blocks where the block 2 down is one on the surface."),
            ("not{ y > 4 }", "Tools change only blocks up to height 4."),
        ] {
            assert_eq!(tell(&Node::parse(text, &s).unwrap(), &s), words, "{text}");
        }
        assert_eq!(tell(&Node::And(vec![]), &s), "Tools change every block.");
    }
}
