//! Mana of party members who play with this mod too. Wynncraft tells nobody the mana of others, so
//! the mods tell each other, through the small server in `server/`.
use crate::json::Json;
use crate::rules::Stat;
use std::collections::HashMap;

pub const SERVER: &str = "https://wynn-party.wynn-all-in-one.workers.dev/v1";
/// The server's free plan answers 100,000 questions a day for all players together.
pub const QUICK_TICKS: u32 = 60;
pub const IDLE_TICKS: u32 = 300;

/// What `from` leaves for `to`: FNV-1a over both names, so the server is sent no names. Someone
/// who knows both can work it out.
fn code(from: &str, to: &str) -> String {
    let text = format!("wynn-party-1 {} {}", from.to_lowercase(), to.to_lowercase());
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

pub fn question(own: &str, mana: Option<Stat>, others: &[String]) -> String {
    let list = |pair: &dyn Fn(&String) -> String| others.iter().take(9).map(pair).collect::<Vec<_>>().join(",");
    let from = list(&|name| code(name, own));
    match mana {
        Some(mana) => format!("{SERVER}?m={},{}&to={}&from={from}", mana.now, mana.max, list(&|name| code(own, name))),
        None => format!("{SERVER}?from={from}"),
    }
}

pub fn read(json: &Json, own: &str, others: &[String]) -> HashMap<String, Stat> {
    let number = |value: &Json| value.number().map(|n| n.clamp(0.0, 99_999.0) as u32);
    let one = |name: &String| {
        let [now, max] = json.at(&[&code(name, own)]).items() else { return None };
        Some((name.clone(), Stat { now: number(now)?, max: number(max)? }))
    };
    others.iter().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_players_find_each_other() {
        let asked = question("Me", Some(Stat { now: 85, max: 120 }), &["Pal".to_owned()]);
        let left = asked.split("to=").nth(1).unwrap().split('&').next().unwrap();
        let answer = Json::parse(&format!("{{\"{left}\":[85,120]}}")).unwrap();
        assert_eq!(read(&answer, "pal", &["Me".to_owned()])["Me"], Stat { now: 85, max: 120 });
        assert!(read(&answer, "Me", &["Pal".to_owned()]).is_empty());
        assert!(!question("Me", None, &["Pal".to_owned()]).contains("to="));
    }
}
