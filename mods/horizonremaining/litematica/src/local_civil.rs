//! Local civil time cached from the NCLR host, without libc's `localtime_r`.
use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};

#[derive(Clone, Copy, Debug, Default)]
pub struct Tm {
    pub sec: i32,
    pub min: i32,
    pub hour: i32,
    pub day: i32,
    pub month: i32,
    pub year: i32,
    pub wday: i32,
    pub yday: i32,
    pub isdst: i32,
    pub gmtoff: i64,
}

static HOST_MS: AtomicI64 = AtomicI64::new(0);
static HOST_OFFSET: AtomicI32 = AtomicI32::new(0);

pub fn sync(host: &dyn mod_api::ClientHost) {
    let ms = host.unix_millis();
    let offset = host.utc_offset_at(ms.div_euclid(1000)).unwrap_or(0);
    HOST_MS.store(ms, Ordering::Relaxed);
    HOST_OFFSET.store(offset, Ordering::Relaxed);
}

pub fn current_ms() -> i64 {
    let ms = HOST_MS.load(Ordering::Relaxed);
    if ms != 0 {
        return ms;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        return std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
    }
    #[cfg(target_arch = "wasm32")]
    0
}

pub fn cached(ms: i64) -> Tm {
    from_unix_ms(ms, HOST_OFFSET.load(Ordering::Relaxed))
}

pub fn from_unix_ms(ms: i64, offset_seconds: i32) -> Tm {
    let utc_secs = ms.div_euclid(1000);
    let local_secs = utc_secs + i64::from(offset_seconds);
    let days = local_secs.div_euclid(86_400);
    let rem = local_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let jan1 = days_from_civil(year, 1, 1);
    Tm {
        sec: (rem % 60) as i32,
        min: ((rem / 60) % 60) as i32,
        hour: (rem / 3_600) as i32,
        day: day as i32,
        month: (month as i32) - 1,
        year: year - 1900,
        wday: (days + 4).rem_euclid(7) as i32,
        yday: (days - jan1) as i32,
        isdst: 0,
        gmtoff: i64::from(offset_seconds),
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = i64::from(month) + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        y += 1;
    }
    (y as i32, month as u32, day as u32)
}
