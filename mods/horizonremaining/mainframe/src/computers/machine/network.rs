// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Modems and the messages between them.
//!
//! Every attached modem registers here with where it is, how far it reaches and which channels it
//! listens on. A transmission reaches every modem listening on its channel within range of the sender,
//! as a `modem_message` event. The same registry answers what a machine can reach right now, which is
//! the only view of the network anything outside the game gets.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use super::{Events, Value};

/// How far a wireless modem reaches, in blocks (CC's default).
pub const WIRELESS_RANGE: f64 = 64.0;
/// The channels a modem may use.
pub const MAX_CHANNEL: u32 = 65535;
/// The most channels one modem may have open, as in CC.
pub const MAX_OPEN: usize = 128;

/// A modem: the computer it belongs to and the side it's on.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModemKey {
    pub computer: u32,
    pub side: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// Within this many blocks, in the same dimension.
    Range(f64),
    /// Anywhere, in any dimension (an ender modem).
    Everywhere,
}

#[derive(Clone, Debug)]
struct Modem {
    dimension: String,
    pos: [f64; 3],
    reach: Reach,
    open: BTreeSet<u32>,
}

/// A message on its way to one modem.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    pub to: ModemKey,
    /// The `modem_message` event: side, channel, reply channel, message, distance.
    pub event: Vec<Value>,
}

#[derive(Default)]
pub struct Network {
    modems: HashMap<ModemKey, Modem>,
    /// The channels a hibernated computer's modems had open, for when they attach again.
    parked: HashMap<ModemKey, BTreeSet<u32>>,
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn channel(v: Option<&Value>, n: usize) -> Result<u32, String> {
    let c = v
        .and_then(Value::as_number)
        .ok_or_else(|| format!("bad argument #{n} (number expected)"))?;
    if c < 0.0 || c > f64::from(MAX_CHANNEL) || c.fract() != 0.0 {
        return Err("Expected number in range 0-65535".into());
    }
    Ok(c as u32)
}

impl Network {
    /// Attach (or move) a modem. Its open channels survive a move.
    pub fn attach(&mut self, key: ModemKey, dimension: &str, pos: [f64; 3], reach: Reach) {
        let mut open = self.modems.remove(&key).map(|m| m.open).unwrap_or_default();
        open.extend(self.parked.remove(&key).unwrap_or_default());
        self.modems.insert(
            key,
            Modem {
                dimension: dimension.to_string(),
                pos,
                reach,
                open,
            },
        );
    }

    pub fn detach(&mut self, key: &ModemKey) {
        self.modems.remove(key);
    }

    /// Every modem of a computer goes (it was removed or unloaded).
    pub fn detach_computer(&mut self, computer: u32) {
        self.modems.retain(|k, _| k.computer != computer);
    }

    /// Each of a computer's modems' open channels, by side, to save with it when it hibernates.
    pub fn open_channels(&self, computer: u32) -> Vec<(String, Vec<u32>)> {
        let mut out: Vec<_> = self
            .modems
            .iter()
            .filter(|(k, m)| k.computer == computer && !m.open.is_empty())
            .map(|(k, m)| (k.side.clone(), m.open.iter().copied().collect()))
            .collect();
        out.sort();
        out
    }

    /// A resumed computer's modems open these channels again when they attach.
    pub fn park(&mut self, computer: u32, channels: &[(String, Vec<u32>)]) {
        for (side, open) in channels {
            let key = ModemKey { computer, side: side.clone() };
            self.parked.insert(key, open.iter().copied().filter(|c| *c <= MAX_CHANNEL).take(MAX_OPEN).collect());
        }
    }

    pub fn has(&self, key: &ModemKey) -> bool {
        self.modems.contains_key(key)
    }

    fn reaches(from: &Modem, to: &Modem) -> Option<f64> {
        if from.reach == Reach::Everywhere || to.reach == Reach::Everywhere {
            return Some(if from.dimension == to.dimension {
                distance(from.pos, to.pos)
            } else {
                f64::INFINITY
            });
        }
        if from.dimension != to.dimension {
            return None;
        }
        let d = distance(from.pos, to.pos);
        // Either end's range counts, as a strong transmitter or a big receiver would.
        let range = match (from.reach, to.reach) {
            (Reach::Range(a), Reach::Range(b)) => a.max(b),
            _ => f64::INFINITY,
        };
        (d <= range).then_some(d)
    }

    /// Send `message` on `channel` from `from`. Who hears it, each as the event to queue.
    pub fn transmit(&self, from: &ModemKey, channel: u32, reply: u32, message: &Value) -> Vec<Delivery> {
        let Some(sender) = self.modems.get(from) else {
            return Vec::new();
        };
        let mut out: Vec<Delivery> = self
            .modems
            .iter()
            .filter(|(k, m)| *k != from && m.open.contains(&channel))
            .filter_map(|(k, m)| {
                let d = Self::reaches(sender, m)?;
                Some(Delivery {
                    to: k.clone(),
                    event: vec![
                        Value::str("modem_message"),
                        Value::str(&k.side),
                        Value::from(channel),
                        Value::from(reply),
                        message.clone(),
                        if d.is_finite() { Value::Number(d) } else { Value::Nil },
                    ],
                })
            })
            .collect();
        out.sort_by(|a, b| a.to.cmp(&b.to));
        out
    }

    /// The computers a computer's modems can reach right now, with the nearest distance to each
    /// (`None` across dimensions). Open channels don't matter: this is who *could* hear it.
    pub fn reachable(&self, computer: u32) -> Vec<(u32, Option<f64>)> {
        let mut best: HashMap<u32, Option<f64>> = HashMap::new();
        for (k, m) in self.modems.iter().filter(|(k, _)| k.computer == computer) {
            let _ = k;
            for (other_key, other) in self.modems.iter().filter(|(o, _)| o.computer != computer) {
                if let Some(d) = Self::reaches(m, other) {
                    let d = d.is_finite().then_some(d);
                    let e = best.entry(other_key.computer).or_insert(d);
                    if let (Some(old), Some(new)) = (*e, d)
                        && new < old
                    {
                        *e = Some(new);
                    }
                }
            }
        }
        let mut out: Vec<_> = best.into_iter().collect();
        out.sort_by_key(|(id, _)| *id);
        out
    }

    /// Run a `modem` peripheral method. `transmit` returns the deliveries for the caller to queue.
    pub fn call(&mut self, key: &ModemKey, method: &str, args: &[Value]) -> Result<(Vec<Value>, Vec<Delivery>), String> {
        let Some(m) = self.modems.get_mut(key) else {
            return Err("No modem attached".into());
        };
        Ok(match method {
            "open" => {
                let c = channel(args.first(), 1)?;
                if !m.open.contains(&c) && m.open.len() >= MAX_OPEN {
                    return Err("Too many open channels".into());
                }
                m.open.insert(c);
                (vec![], vec![])
            }
            "close" => {
                let c = channel(args.first(), 1)?;
                m.open.remove(&c);
                (vec![], vec![])
            }
            "closeAll" => {
                m.open.clear();
                (vec![], vec![])
            }
            "isOpen" => {
                let c = channel(args.first(), 1)?;
                (vec![Value::Bool(m.open.contains(&c))], vec![])
            }
            "isWireless" => (vec![Value::Bool(true)], vec![]),
            "transmit" => {
                let c = channel(args.first(), 1)?;
                let r = channel(args.get(1), 2)?;
                let message = args.get(2).cloned().unwrap_or(Value::Nil);
                (vec![], self.transmit(key, c, r, &message))
            }
            _ => return Err(format!("No such method {method}")),
        })
    }

    /// The methods a modem peripheral has.
    pub fn methods() -> Vec<Value> {
        ["open", "close", "closeAll", "isOpen", "isWireless", "transmit"]
            .into_iter()
            .map(Value::str)
            .collect()
    }
}

/// The network as computers use it from their own threads: a modem call runs at once, and what it
/// sends goes straight into each receiving computer's event queue, as in CC.
#[derive(Default)]
pub struct Hub {
    network: Mutex<Network>,
    inboxes: Mutex<HashMap<u32, Events>>,
}

impl Hub {
    /// Change the network: attach, move and detach modems.
    pub fn with_network<R>(&self, f: impl FnOnce(&mut Network) -> R) -> R {
        f(&mut self.network.lock().unwrap())
    }

    /// Messages for `computer`'s modems go to these events.
    pub fn connect(&self, computer: u32, events: Events) {
        self.inboxes.lock().unwrap().insert(computer, events);
    }

    /// The computer is gone: its modems leave the network.
    pub fn disconnect(&self, computer: u32) {
        self.inboxes.lock().unwrap().remove(&computer);
        self.network.lock().unwrap().detach_computer(computer);
    }

    /// Queue an event on a computer, if it's connected.
    pub fn notify(&self, computer: u32, event: Vec<Value>) {
        if let Some(events) = self.inboxes.lock().unwrap().get(&computer) {
            events.queue(event);
        }
    }

    pub fn modem_call(&self, key: &ModemKey, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let (out, deliveries) = self.network.lock().unwrap().call(key, method, args)?;
        if !deliveries.is_empty() {
            let inboxes = self.inboxes.lock().unwrap();
            for d in deliveries {
                if let Some(events) = inboxes.get(&d.to.computer) {
                    events.queue(d.event);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: u32) -> ModemKey {
        ModemKey {
            computer: c,
            side: "top".into(),
        }
    }

    fn net() -> Network {
        let mut n = Network::default();
        n.attach(key(1), "overworld", [0.0, 64.0, 0.0], Reach::Range(WIRELESS_RANGE));
        n.attach(key(2), "overworld", [50.0, 64.0, 0.0], Reach::Range(WIRELESS_RANGE));
        n.attach(key(3), "overworld", [200.0, 64.0, 0.0], Reach::Range(WIRELESS_RANGE));
        n.attach(key(4), "nether", [0.0, 64.0, 0.0], Reach::Everywhere);
        n
    }

    #[test]
    fn delivers_to_open_modems_in_range() {
        let mut n = net();
        for c in [2, 3, 4] {
            n.call(&key(c), "open", &[Value::from(7)]).unwrap();
        }
        let (_, out) = n
            .call(&key(1), "transmit", &[Value::from(7), Value::from(8), Value::str("hi")])
            .unwrap();
        let to: Vec<u32> = out.iter().map(|d| d.to.computer).collect();
        assert_eq!(to, [2, 4], "3 is out of range; 4 is an ender modem");
        assert_eq!(out[0].event[4], Value::str("hi"));
        assert_eq!(out[0].event[5], Value::Number(50.0));
        assert_eq!(out[1].event[5], Value::Nil, "across dimensions there's no distance");
    }

    #[test]
    fn closed_channels_hear_nothing() {
        let mut n = net();
        n.call(&key(2), "open", &[Value::from(7)]).unwrap();
        n.call(&key(2), "close", &[Value::from(7)]).unwrap();
        let (_, out) = n
            .call(&key(1), "transmit", &[Value::from(7), Value::from(7), Value::Nil])
            .unwrap();
        assert!(out.is_empty());
        assert!(n.call(&key(1), "open", &[Value::from(70000)]).is_err());
    }

    #[test]
    fn reachable_is_the_topology_view() {
        let n = net();
        assert_eq!(n.reachable(1), vec![(2, Some(50.0)), (4, None)]);
        assert_eq!(n.reachable(3), vec![(4, None)]);
    }

    #[test]
    fn open_channels_survive_a_move() {
        let mut n = net();
        n.call(&key(2), "open", &[Value::from(5)]).unwrap();
        n.attach(key(2), "overworld", [10.0, 64.0, 0.0], Reach::Range(WIRELESS_RANGE));
        let (v, _) = n.call(&key(2), "isOpen", &[Value::from(5)]).unwrap();
        assert_eq!(v, vec![Value::Bool(true)]);
    }
}
