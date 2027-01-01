//! Telling the computers that have a peripheral what happened to it.

use mod_api::ServerHost;
use mainframe::computers::addon::{Value, attached, queue_event};

/// An event for each computer with a peripheral of this kind.
pub fn tell_all(host: &dyn ServerHost, kind: &str, event: &str, args: &[Value]) {
    let mut told = Vec::new();
    for (computer, ..) in attached(host, kind) {
        if !told.contains(&computer) {
            queue_event(host, computer, event, args.to_vec());
            told.push(computer);
        }
    }
}
