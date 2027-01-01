//! A Lua mask: a script that answers true or false for a block, in the language of the brush.
use super::lua::{Answered, Program, Runner};
use super::{Trouble, text};
use super::text::Values;
use crate::api::BlockMask;
use crate::tuning::script as t;
use crate::world::P;
use crate::world::blocks::Reader;
use crate::world::states::States;
use crate::tools::keep::Field;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub struct LuaMask {
    program: Program,
    /// Tells the masks apart that a thread has runners for.
    id: u64,
    /// It has failed: from then on it lets nothing through.
    failed: AtomicBool,
    trouble: Mutex<Option<Trouble>>,
}
static NEXT: AtomicU64 = AtomicU64::new(1);
thread_local! {
    static RUNNERS: RefCell<Vec<(u64, Runner)>> = const { RefCell::new(Vec::new()) };
}
/// A script as a node of the tool mask: its text, what was chosen for its directives, and the
/// mask made of both. Copies share the mask.
#[derive(Clone)]
pub struct Code {
    pub source: String,
    pub values: Values,
    pub asks: Vec<text::Ask>,
    mask: Result<Arc<LuaMask>, Trouble>,
}
impl PartialEq for Code {
    fn eq(&self, o: &Self) -> bool {
        self.source == o.source && self.values == o.values
    }
}
impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lua({:?}, {:?})", self.source, self.values)
    }
}
impl Code {
    pub const FIRST: &str = "-- Runs for every block a tool would change.\n-- true lets the tool change the block at x, y, z.\nreturn isSolid(getBlock(x, y, z)) and getBlock(x, y+1, z) == blocks.air\n";
    pub fn new(source: &str, mut values: Values, states: &Arc<States>) -> Self {
        let source = source.replace("\r\n", "\n").replace('\u{a0}', " ");
        text::found(&mut values, states);
        let stone = states.block("stone").map_or(0, |b| b.default);
        let (asks, mask) = match text::asks(&source, states) {
            Ok((asks, _)) => (asks, LuaMask::new(&source, &values, stone, states).map(Arc::new)),
            Err(e) => (vec![], Err(e)),
        };
        Self { source, values, asks, mask }
    }
    /// What is wrong with it: the way it is written, or what happened when it ran.
    pub fn trouble(&self) -> Option<Trouble> {
        match &self.mask {
            Ok(m) => m.trouble.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            Err(e) => Some(e.clone()),
        }
    }
    /// `lua[[..]]`, with `=` between the brackets if the script holds such ones, and the chosen
    /// values as JSON behind it.
    pub fn write(&self) -> String {
        let level = (0..).map(|n| "=".repeat(n)).find(|l| !self.source.contains(&format!("]{l}]")) && !self.source.ends_with(&format!("]{l}"))).unwrap_or_default();
        let values = if self.values.is_empty() { String::new() } else { Field::get(&self.values).to_string() };
        format!("lua[{level}[{}]{level}]{values}", self.source)
    }
    /// Reads it from behind `lua`, and how far that went.
    pub fn read(text: &str, states: &Arc<States>) -> Option<(Self, usize)> {
        let level = text.strip_prefix('[')?;
        let level = &level[..level.find('[').filter(|n| level[..*n].bytes().all(|b| b == b'='))?];
        let (from, close) = (level.len() + 2, format!("]{level}]"));
        let to = from + text[from..].find(&close)?;
        let (mut end, mut values) = (to + close.len(), Values::new());
        if text[end..].starts_with('{') {
            let mut json = serde_json::Deserializer::from_str(&text[end..]).into_iter::<serde_json::Value>();
            values.set(&json.next()?.ok()?);
            end += json.byte_offset();
        }
        Some((Self::new(&text[from..to], values, states), end))
    }
}
impl BlockMask for Code {
    fn test(&self, blocks: &mut Reader<'_>, states: &States, p: P) -> bool {
        self.mask.as_ref().is_ok_and(|m| m.test(blocks, states, p))
    }
}
impl LuaMask {
    pub fn new(source: &str, values: &Values, active: u32, states: &Arc<States>) -> Result<Self, Trouble> {
        Ok(Self { program: Program::new(source, values, active, 0, states)?, id: NEXT.fetch_add(1, Ordering::Relaxed), failed: AtomicBool::new(false), trouble: Mutex::new(None) })
    }
}
impl BlockMask for LuaMask {
    fn test(&self, blocks: &mut Reader<'_>, _: &States, p: P) -> bool {
        if self.failed.load(Ordering::Relaxed) {
            return false;
        }
        let r = RUNNERS.with_borrow_mut(|all| {
            let i = match all.iter().position(|r| r.0 == self.id) {
                Some(i) => i,
                None => {
                    if all.len() >= 4 {
                        all.remove(0);
                    }
                    all.push((self.id, Runner::new(&self.program, false)?));
                    all.len() - 1
                }
            };
            all[i].1.run(blocks, p, t::ONE)
        });
        match r {
            Ok((_, a)) => matches!(a, Answered::Truth(true)) || matches!(a, Answered::State(s) if s != 0),
            Err(e) => {
                if !self.failed.swap(true, Ordering::Relaxed) {
                    crate::editor::say(format!("Lua mask: {e}"));
                    log::info!("Lua mask: {e}");
                    *self.trouble.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                }
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::masks::Node;
    #[test]
    fn a_script_is_a_node_of_the_mask() {
        let states = Arc::new(crate::world::states::sample());
        let text = "and{ lua[=[return a[b[1]] == y or $boolean(Yes, true)$]=]{\"Yes\":false}, y >= 3 }";
        let n = Node::parse(text, &states).unwrap();
        assert_eq!(n.text(), text);
        let Node::And(l) = &n else { panic!() };
        let Node::Lua(c) = &l[0] else { panic!() };
        assert!(c.trouble().is_none() && c.asks.len() == 1);
        // Written wrongly it stays, says so, and lets nothing through.
        let Node::Lua(bad) = Node::parse("lua[[return ) ]]", &states).unwrap() else { panic!() };
        assert!(bad.trouble().is_some());
        assert!(Node::parse("lua[[return true", &states).is_err());
    }
}
