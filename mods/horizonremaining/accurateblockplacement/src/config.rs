//! `AccurateBlockPlacementConfig`: `config/accurateblockplacement.properties`.

use std::sync::Mutex;

use mod_api::{ClientHost, ConfigPath};

use crate::MODID;

const PLACEMENT_KEY: &str = "accurateplace-enabled";
const BREAKING_KEY: &str = "fastbreak-enabled";
const CONFIRMATION_KEY: &str = "confirmation";
const CONFIRMATION_TYPE_KEY: &str = "confirmationType";
const TOOLS_ENABLED_KEY: &str = "tools-enabled";
const BUCKET_ENABLED_KEY: &str = "bucket-enabled";
const ARMOR_STAND_ENABLED_KEY: &str = "armorstand-enabled";
const ITEM_FRAME_ENABLED_KEY: &str = "itemframe-enabled";
const SPAWN_EGGS_ENABLED_KEY: &str = "spawneggs-enabled";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values {
    /// `AccurateBlockPlacementMod.isAccurateBlockPlacementEnabled`
    pub placement: bool,
    /// `AccurateBlockPlacementMod.isFastBlockBreakingEnabled`
    pub fast_breaking: bool,
    pub confirmation: bool,
    /// true: the action bar ("HUD"); false: chat.
    pub confirmation_type: bool,
    pub tools: bool,
    pub bucket: bool,
    pub armor_stand: bool,
    pub item_frame: bool,
    pub spawn_eggs: bool,
}

pub const DEFAULTS: Values = Values {
    // Off until the player turns it on: some servers don't allow it.
    placement: false,
    fast_breaking: false,
    confirmation: true,
    confirmation_type: true,
    tools: true,
    bucket: true,
    armor_stand: true,
    item_frame: true,
    spawn_eggs: true,
};

/// The Java statics before `load`: everything false.
const UNLOADED: Values = Values {
    placement: false,
    fast_breaking: false,
    confirmation: false,
    confirmation_type: false,
    tools: false,
    bucket: false,
    armor_stand: false,
    item_frame: false,
    spawn_eggs: false,
};

static VALUES: Mutex<Values> = Mutex::new(UNLOADED);

pub fn get() -> Values {
    *VALUES.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set(f: impl FnOnce(&mut Values)) {
    f(&mut VALUES.lock().unwrap_or_else(|e| e.into_inner()))
}

fn path() -> Option<ConfigPath> {
    ConfigPath::new(&format!("{MODID}.properties")).ok()
}

/// `Properties.store`: a date comment, then the keys in order.
fn store(v: Values, date: &str) -> String {
    let mut lines = [
        (PLACEMENT_KEY, v.placement),
        (BREAKING_KEY, v.fast_breaking),
        (CONFIRMATION_KEY, v.confirmation),
        (CONFIRMATION_TYPE_KEY, v.confirmation_type),
        (TOOLS_ENABLED_KEY, v.tools),
        (BUCKET_ENABLED_KEY, v.bucket),
        (ARMOR_STAND_ENABLED_KEY, v.armor_stand),
        (ITEM_FRAME_ENABLED_KEY, v.item_frame),
        (SPAWN_EGGS_ENABLED_KEY, v.spawn_eggs),
    ];
    lines.sort_by_key(|(key, _)| *key);
    let mut text = format!("#{date}\n");
    for (key, value) in lines {
        text.push_str(&format!("{key}={value}\n"));
    }
    text
}

/// `Properties.load` and `Boolean.parseBoolean` (true only for "true", any case).
fn parse(text: &str) -> Values {
    let get = |key: &str, default: bool| {
        text.lines()
            .map(str::trim_start)
            .filter(|line| !line.starts_with('#') && !line.starts_with('!'))
            .filter_map(|line| line.split_once(['=', ':']))
            .filter(|(k, _)| k.trim_end() == key)
            .last()
            .map_or(default, |(_, v)| v.trim_start().eq_ignore_ascii_case("true"))
    };
    Values {
        placement: get(PLACEMENT_KEY, DEFAULTS.placement),
        fast_breaking: get(BREAKING_KEY, DEFAULTS.fast_breaking),
        confirmation: get(CONFIRMATION_KEY, DEFAULTS.confirmation),
        confirmation_type: get(CONFIRMATION_TYPE_KEY, DEFAULTS.confirmation_type),
        tools: get(TOOLS_ENABLED_KEY, DEFAULTS.tools),
        bucket: get(BUCKET_ENABLED_KEY, DEFAULTS.bucket),
        armor_stand: get(ARMOR_STAND_ENABLED_KEY, DEFAULTS.armor_stand),
        item_frame: get(ITEM_FRAME_ENABLED_KEY, DEFAULTS.item_frame),
        spawn_eggs: get(SPAWN_EGGS_ENABLED_KEY, DEFAULTS.spawn_eggs),
    }
}

pub fn save(host: &mut dyn ClientHost) {
    let Some(path) = path() else { return };
    let text = store(get(), &java_date_now());
    if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
        eprintln!("[{MODID}] the config could not be written: {e:?}");
    }
}

pub fn load(host: &mut dyn ClientHost) {
    let Some(path) = path() else { return };
    match host.config_files().read(&path) {
        Ok(bytes) => {
            let values = parse(&String::from_utf8_lossy(&bytes));
            set(|v| *v = values);
        }
        Err(_) => {
            set(|v| *v = DEFAULTS);
            save(host);
        }
    }
}

/// `new Date().toString()` (`EEE MMM dd HH:mm:ss zzz yyyy`), in UTC: the comment `Properties.store` writes.
fn java_date_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    java_date(secs)
}

fn java_date(secs: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, time) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{} {} {day:02} {:02}:{:02}:{:02} UTC {year}",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[month as usize - 1],
        time / 3600,
        time % 3600 / 60,
        time % 60,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_file_round_trips() {
        let file = "#Sun Dec 20 18:43:51 CST 2026\naccurateplace-enabled=false\narmorstand-enabled=true\nbucket-enabled=true\nconfirmation=true\nconfirmationType=true\nfastbreak-enabled=true\nitemframe-enabled=true\nspawneggs-enabled=true\ntools-enabled=true\n";
        let v = parse(file);
        assert!(!v.placement && v.fast_breaking && v.confirmation_type);
        assert_eq!(store(v, "Sun Dec 20 18:43:51 CST 2026"), file);
    }

    #[test]
    fn date() {
        assert_eq!(java_date(1_797_813_831), "Mon Dec 21 00:43:51 UTC 2026");
    }
}
