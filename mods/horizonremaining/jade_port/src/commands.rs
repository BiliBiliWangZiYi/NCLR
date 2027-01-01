//! `JadeClientCommand`, `JadeServerCommand` and `DumpGenerator`.
use crate::client::ORDER;
use crate::config::{Id, PluginConfig, write};
use crate::dump_table::TABLE;
use crate::text::{lit, named, tr};
use crate::{PRIORITIES, dir, net, server, state};
use mod_api::*;

pub const CLIENT: [&str; 6] = [
    "jadec handlers",
    "jadec config",
    "jadec use_profile <index:integer(0,3)>",
    "jadec pin",
    "jadec generate_server_overrides",
    "jadec generate_server_overrides <pattern:text>",
];
pub const SERVER: [&str; 2] = ["jade show <targets:players>", "jade hide <targets:players>"];

/// A client command; false when it is not Jade's.
pub fn client(host: &mut dyn ClientHost, line: &str) -> bool {
    let line = line.trim_start_matches('/');
    let Some(rest) = line.strip_prefix("jadec ") else { return false };
    let (word, argument) = rest.split_once(' ').unwrap_or((rest, ""));
    let answer = match (word, argument) {
        ("handlers", "") => match std::fs::write("jade_handlers.md", dump()) {
            Ok(()) => Ok(tr("command.jade.dump.success", [])),
            Err(e) => Err(lit(format!("IOException: {e}"))),
        },
        ("config", "") => {
            crate::gui::ask(false);
            return true;
        }
        ("pin", "") => {
            crate::gui::ask(true);
            return true;
        }
        ("use_profile", i) => {
            let Some(i) = i.trim().parse().ok().filter(|i| *i <= 3) else { return false };
            crate::use_profile(i);
            return true;
        }
        ("generate_server_overrides", p) => generate(Some(p).filter(|p| !p.is_empty())),
        _ => return false,
    };
    let line = answer.unwrap_or_else(|e| named(e, "red"));
    if let Err(e) = host.chat_line(line) {
        log::debug!("not said: {e:?}");
    }
    true
}

fn generate(pattern: Option<&str>) -> Result<Text, Text> {
    let regex = match pattern.map(|p| regex::Regex::new(&format!("^(?:{p})$"))) {
        Some(Err(e)) => {
            let key = "command.jade.generate_server_overrides.invalid_pattern";
            return Err(tr(key, [lit(e.to_string())]));
        }
        Some(Ok(r)) => Some(r),
        None => None,
    };
    let config = state::cfg();
    let on = |id: &Id| regex.as_ref().is_none_or(|r| r.is_match(&id.to_string()));
    let values: Vec<_> = config.plugin.values().filter(|v| on(&v.0)).cloned().collect();
    if values.is_empty() && regex.is_some() {
        return Err(tr("command.jade.generate_server_overrides.no_match", []));
    }
    let mut name = "server-plugin-overrides.json".to_owned();
    let mut i = 1;
    while dir().join(&name).exists() {
        name = format!("server-plugin-overrides.{i}.json");
        i += 1;
    }
    let json = PluginConfig::of(values).encode();
    write(&dir().join(&name), &json).map_err(|e| lit(format!("IOException: {e}")))?;
    let mut file = lit(name);
    file.style.underlined = Some(true);
    Ok(tr("command.jade.generate_server_overrides.success", [file]))
}

/// `showOrHideFromServer`.
pub fn server(host: &mut dyn ServerHost, command: &CommandInvocation) -> bool {
    let show = match command.literals.get(1).map(String::as_str) {
        Some("show") => true,
        Some("hide") => false,
        _ => return false,
    };
    let Some(CommandArgumentValue::Players(players)) = command.arguments.first().map(|a| &a.value) else { return false };
    for p in players.iter().filter(|p| server::is_connected(p.uuid())) {
        net::to_player(host, *p, net::SHOW, vec![u8::from(show)]);
    }
    true
}

/// `ZonedDateTime.now(ZoneOffset.UTC)`.
fn now() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (secs, micros) = (now.as_secs() as i64, now.subsec_micros());
    let (days, s) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Days since 0000-03-01 to a date.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{micros:06}Z", s / 3600, s / 60 % 60, s % 60)
}

/// `generateInfoDump`.
fn dump() -> String {
    let mut out = format!("# Jade Handler Dump\nGenerated at {}\n", now());
    let priority = |uid: &str| {
        let id = crate::accessor::id(uid);
        PRIORITIES.with_borrow(|p| p.get(&id).copied()).unwrap_or(0)
    };
    let parts: [(&str, [(&str, u8); 4]); 4] = [
        ("Block", [("Icon Providers", 0), ("Component Providers", 1), ("Data Providers", 2), ("", 255)]),
        ("Entity", [("Icon Providers", 3), ("Component Providers", 4), ("Data Providers", 5), ("", 255)]),
        ("Common Extension", [("Item Storage", 6), ("Fluid Storage", 7), ("Energy Storage", 8), ("Progress", 9)]),
        ("Client Extension", [("Item Storage", 10), ("Fluid Storage", 11), ("Energy Storage", 12), ("Progress", 13)]),
    ];
    for (part, sections) in parts {
        out += &format!("\n## {part}");
        for (title, kind) in sections {
            const BLOCK: &str = "net.minecraft.world.level.block.Block";
            let others = crate::api::all();
            let others: Vec<_> = others.iter().map(|e| (1, BLOCK, e.plugin.uid, e.plugin.provider)).collect();
            let rows: Vec<_> = others.iter().chain(TABLE).filter(|r| r.0 == kind).collect();
            if rows.is_empty() {
                continue;
            }
            out += &format!("\n### {title}");
            if kind >= 10 {
                for (_, _, uid, class) in rows {
                    out += &format!("\n\n#### {uid}\n* {uid}, {class}");
                }
            } else {
                let mut targets: Vec<&str> = Vec::new();
                for r in &rows {
                    if !targets.contains(&r.1) {
                        targets.push(r.1);
                    }
                }
                for t in targets {
                    out += &format!("\n\n#### {t}");
                    let mut of: Vec<_> = rows.iter().filter(|r| r.1 == t).collect();
                    of.sort_by_key(|r| priority(r.2));
                    for (_, _, uid, class) in of {
                        out += &format!("\n* {uid}, {}, {class}", priority(uid));
                    }
                }
            }
            out += "\n\n";
        }
    }
    out += "\n## Priorities";
    for id in ORDER.read().unwrap_or_else(|e| e.into_inner()).iter() {
        out += &format!("\n* {id}");
    }
    out
}
