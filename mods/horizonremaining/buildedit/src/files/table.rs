//! The selection as a table: a line for each block.
use super::cells;
use crate::world::P;
use crate::world::clip::Clip;
use crate::world::states::{States, is};

/// `x,y,z,block` with places in the world; air only where `air`.
pub fn csv(clip: &Clip, at: P, air: bool, states: &States) -> String {
    let mut out = String::from("x,y,z,block\n");
    for (p, s) in cells(clip).filter(|c| air || !states.is(c.1, is::AIR)) {
        let text = states.text(s);
        // Properties hold commas.
        let text = if text.contains(',') { format!("\"{text}\"") } else { text };
        out += &format!("{},{},{},{text}\n", p[0] + at[0], p[1] + at[1], p[2] + at[2]);
    }
    out
}
