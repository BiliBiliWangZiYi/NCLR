//! `/seedcracker`: the commands of SeedCrackerX that mean something here. They run on the client and are never sent.
use crate::scx_finder::FinderType;
use crate::scx_known::Verdict;
use crate::scx_scanner::bit;
use crate::scx_session::{say, say_plain, seed_line, Session, Settings, ID};
use mod_api::{ClientHost, Command};

pub fn usages() -> Vec<Command> {
    let mut out: Vec<String> = [
        "",
        " cracker ON",
        " cracker OFF",
        " cracker debug ON",
        " cracker debug OFF",
        " data bits",
        " data clear",
        " data restore",
        " data fresh",
        " finder",
        " finder reload",
        " seed check",
        " render distance 64",
        " render distance 128",
        " render distance 256",
        " render distance ALL",
        " render outlines OFF",
        " render outlines ON",
        " render outlines XRAY",
    ]
    .map(str::to_owned)
    .to_vec();
    for t in FinderType::ALL {
        out.push(format!(" finder type {} ON", t.name()));
        out.push(format!(" finder type {} OFF", t.name()));
    }
    out.iter().map(|u| Command::new(&format!("seedcracker{u}"))).collect()
}

fn set(host: &mut dyn ClientHost, session: &mut Option<Session>, key: &str, value: &str, message: &str) {
    host.set_setting(ID, key, value);
    if let Some(s) = session {
        s.apply(Settings::read(host));
    }
    say_plain(host, message);
}

fn on(word: &str) -> Option<bool> {
    match word.to_ascii_uppercase().as_str() {
        "ON" => Some(true),
        "OFF" => Some(false),
        _ => None,
    }
}

pub fn run(host: &mut dyn ClientHost, session: &mut Option<Session>, words: &[&str]) {
    let done = match words {
        [] | ["data", "bits"] => {
            status(host, session.as_ref());
            true
        }
        ["cracker", flag] if on(flag).is_some() => {
            let flag = on(flag) == Some(true);
            set(host, session, "active", if flag { "true" } else { "false" }, if flag { "Searching is on." } else { "Searching is off." });
            true
        }
        ["cracker", "debug", flag] if on(flag).is_some() => {
            let flag = on(flag) == Some(true);
            set(host, session, "debug", if flag { "true" } else { "false" }, if flag { "Debug lines are on." } else { "Debug lines are off." });
            true
        }
        ["data", "clear"] => {
            if let Some(s) = session {
                s.clear(host);
            }
            say_plain(host, "Forgot the seed and everything found in this world. Chunks near you are read again.");
            true
        }
        ["data", "restore"] => {
            let n = session.as_mut().map_or(0, Session::restore);
            let line = if n == 0 { "Nothing is saved for this world.".to_owned() } else { format!("Using {n} saved finds.") };
            say_plain(host, &line);
            true
        }
        ["data", "fresh"] => {
            let n = session.as_mut().map_or(0, |s| s.fresh(host));
            say_plain(host, &format!("Dropped what earlier visits found. {n} find{} from this visit stay{}.", if n == 1 { "" } else { "s" }, if n == 1 { "s" } else { "" }));
            true
        }
        ["seed", "check"] => {
            check_seed(host, session);
            true
        }
        ["finder"] | ["finder", "type"] => {
            let kinds = Settings::read(host).kinds;
            let (on, off): (Vec<FinderType>, Vec<FinderType>) = FinderType::ALL.into_iter().partition(|t| kinds & bit(*t) != 0);
            let names = |l: &[FinderType]| if l.is_empty() { "nothing".to_owned() } else { l.iter().map(|t| t.name()).collect::<Vec<_>>().join(", ") };
            say_plain(host, &format!("Looking for: {}.", names(&on)));
            say_plain(host, &format!("Not looking for: {}.", names(&off)));
            say_plain(host, "Change one with /seedcracker finder type NAME ON or OFF.");
            true
        }
        ["finder", "reload"] => {
            if let Some(s) = session {
                s.rescan();
            }
            say_plain(host, "Reading the loaded chunks again.");
            true
        }
        ["finder", "type", name, flag] => match (FinderType::ALL.into_iter().find(|t| t.name().eq_ignore_ascii_case(name)), on(flag)) {
            (Some(t), Some(flag)) => {
                let line = format!("{}: {}.", t.title(), if flag { "on" } else { "off" });
                set(host, session, &t.setting(), if flag { "true" } else { "false" }, &line);
                true
            }
            _ => false,
        },
        ["render", "distance", far] => {
            let choice = match far.to_ascii_uppercase().as_str() {
                "64" => Some("0"),
                "128" => Some("1"),
                "256" => Some("2"),
                "ALL" => Some("3"),
                _ => None,
            };
            if let Some(value) = choice {
                let line = if value == "3" { "Outlines are drawn at any distance.".to_owned() } else { format!("Outlines are drawn up to {far} blocks away.") };
                set(host, session, "distance", value, &line);
            }
            choice.is_some()
        }
        ["render", "outlines", mode] => {
            let (value, line) = match mode.to_ascii_uppercase().as_str() {
                "OFF" => ("0", "Outlines are off."),
                "ON" => ("1", "Outlines are on, hidden behind blocks."),
                "XRAY" => ("2", "Outlines are on, through walls."),
                _ => ("", ""),
            };
            if !value.is_empty() {
                set(host, session, "render", value, line);
            }
            !value.is_empty()
        }
        _ => false,
    };
    if !done {
        say_plain(host, "Unknown command. Type /seedcracker and a space to see what there is.");
    }
}

fn check_seed(host: &mut dyn ClientHost, session: &mut Option<Session>) {
    let Some(s) = session else { return say_plain(host, "No world is open.") };
    let Some((seed, ..)) = s.known() else { return say_plain(host, "No seed is known for this world yet.") };
    let verdict = s.check_seed(host);
    let (fit, all) = s.known().map_or((0, 0), |k| (k.1, k.2));
    match verdict {
        Some(Verdict::Same) => say(host, seed_line(&format!("Still right: {fit} of the last {all} finds fit ${{SEED}}"), seed)),
        Some(Verdict::Changed) => say(host, seed_line("The world changed, so ${SEED} is forgotten. Searching for the new seed with what was found on this visit.", seed)),
        _ => say(host, seed_line(&format!("Too little found on this visit to tell ({all} so far). Explore a little and try again. ${{SEED}} is kept. To forget it now, use /seedcracker data clear."), seed)),
    }
}

fn status(host: &mut dyn ClientHost, session: Option<&Session>) {
    let Some(s) = session else {
        say_plain(host, "No world is open.");
        return;
    };
    let p = s.progress();
    let found: Vec<String> = s.found().iter().map(|(name, n)| if *n == 1 || name.ends_with('s') { format!("{n} {name}") } else { format!("{n} {name}s") }).collect();
    say_plain(host, &if found.is_empty() { "Nothing found yet.".to_owned() } else { format!("Found: {}.", found.join(", ")) });
    match p.confirmed {
        Some(seed) => {
            say(host, seed_line("World seed: ${SEED}", seed));
            if let Some((_, fit, all)) = s.known().filter(|k| k.2 > 0) {
                say_plain(host, &format!("{fit} of the last {all} finds fit it."));
            }
        }
        None => say_plain(host, &p.next()),
    }
    let (scans, bytes) = s.work();
    if Settings::read(host).debug {
        say_plain(host, &format!("{scans} chunks scanned in full, {} KB of copies held.", bytes / 1024));
    }
}
