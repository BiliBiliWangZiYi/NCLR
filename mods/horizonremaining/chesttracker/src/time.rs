//! `java.time.Instant` as `ExtraCodecs.INSTANT_ISO8601` writes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant {
    pub seconds: i64,
    pub nanos: u32,
}

impl Instant {
    pub const EPOCH: Self = Self { seconds: 0, nanos: 0 };

    /// `Instant.now()`, in whole microseconds as Java's clock gives.
    pub fn now() -> Self {
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Self { seconds: d.as_secs() as i64, nanos: d.subsec_micros() * 1000 }
    }

    /// `DateTimeFormatter.ISO_INSTANT.parse`.
    pub fn parse(s: &str) -> Option<Self> {
        let (date, time) = s.strip_suffix(['Z', 'z'])?.split_once(['T', 't'])?;
        let (sign, date) = date.strip_prefix('-').map_or((1, date), |d| (-1, d));
        let mut d = date.trim_start_matches('+').split('-').map(|p| p.parse::<i64>().ok());
        let (y, m, day) = (sign * d.next()??, d.next()??, d.next()??);
        let mut t = time.split(':');
        let (hour, min) = (t.next()?.parse::<i64>().ok()?, t.next()?.parse::<i64>().ok()?);
        let (sec, frac) = t.next()?.split_once('.').unwrap_or_else(|| (time.rsplit(':').next().unwrap_or("0"), ""));
        let nanos = format!("{frac:0<9}").get(..9)?.parse().ok()?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&day) || hour > 24 || min > 59 {
            return None;
        }
        let y2 = if m <= 2 { y - 1 } else { y };
        let era = y2.div_euclid(400);
        let yoe = y2.rem_euclid(400);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
        let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
        Some(Self { seconds: days * 86400 + hour * 3600 + min * 60 + sec.parse::<i64>().ok()?, nanos })
    }

    /// Year, month, day, hour, minute, second in UTC.
    fn parts(self) -> [i64; 6] {
        let (days, s) = (self.seconds.div_euclid(86400), self.seconds.rem_euclid(86400));
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        [yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60]
    }
}

/// `Instant.toString`: no fraction, or three, six or nine digits.
impl std::fmt::Display for Instant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [y, m, d, h, min, s] = self.parts();
        write!(f, "{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}")?;
        match self.nanos {
            0 => {}
            n if n % 1_000_000 == 0 => write!(f, ".{:03}", n / 1_000_000)?,
            n if n % 1000 == 0 => write!(f, ".{:06}", n / 1000)?,
            n => write!(f, ".{n:09}")?,
        }
        f.write_str("Z")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instants_come_back_the_same() {
        for s in ["2025-12-30T09:02:57.568453Z", "1970-01-01T00:00:00Z", "2024-02-29T23:59:59.120Z", "2026-03-01T00:00:00.000000001Z"] {
            assert_eq!(Instant::parse(s).map(|i| i.to_string()).as_deref(), Some(s));
        }
        assert_eq!(Instant::parse("1970-01-02T00:00:00Z"), Some(Instant { seconds: 86400, nanos: 0 }));
        assert_eq!(Instant::parse("yesterday"), None);
    }
}
