//! Feeding what's before the turtle to the weak core in the selected slot.

use mod_api::{RemovalReason, ServerHost, Tag};
use mainframe::computers::addon::Site;

use super::around::entity_ahead;
use super::rules::{Eaten, Fed, feed};
use super::WEAK;
use crate::shared::custom;

const EATEN: &str = "eaten";

pub fn feed_soul(host: &mut dyn ServerHost, site: &mut Site<'_>) -> Result<&'static str, String> {
    let entity = entity_ahead(host, site).ok_or("No entity find")?;
    let kind = entity.kind(host).map(|k| k.id(host)).ok_or("No entity find")?;
    let turtle = site.turtle.as_deref_mut().ok_or("Not a turtle")?;
    let slot = &mut turtle.slots[turtle.selected];
    let soul = slot.as_mut().filter(|s| s.item == WEAK && s.count == 1).ok_or("The selected slot has no weak automata core")?;
    let eaten: Eaten = match custom::get(&soul.components, EATEN) {
        Some(Tag::Compound(all)) => all.iter().filter_map(|(k, n)| if let Tag::Int(n) = n { Some((k.to_string_lossy(), *n)) } else { None }).collect(),
        _ => Eaten::new(),
    };
    let fed = feed(eaten, &kind);
    if fed == Fed::Refused {
        return Err(format!("The core doesn't take {kind}"));
    }
    if !entity.remove(host, RemovalReason::Discarded) {
        return Err("It got away".into());
    }
    match fed {
        Fed::Becomes(item) => {
            soul.item = item.into();
            custom::set(&mut soul.components, EATEN, None);
        }
        Fed::Hungry(eaten) => {
            let all = eaten.into_iter().map(|(kind, n)| (kind.as_str().into(), Tag::Int(n))).collect();
            custom::set(&mut soul.components, EATEN, Some(Tag::Compound(all)));
        }
        Fed::Refused => {}
    }
    Ok("SUCCESS")
}
