//! `SimpleDateFormat` in local time.
use crate::local_civil::Tm;

/// `dateFormatString` with the `SimpleDateFormat` fields it commonly holds.
pub fn date(pattern: &str) -> String {
    date_of(crate::schematic::now_ms(), pattern)
}
fn local(ms: i64) -> Tm {
    crate::local_civil::cached(ms)
}
/// `RFC_1123_DATE_TIME`, now.
pub fn rfc1123() -> String {
    let t = local(crate::schematic::now_ms());
    let day = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][t.wday as usize % 7];
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][t.month as usize % 12];
    let off = t.gmtoff / 60;
    let zone = if off == 0 { "GMT".into() } else { format!("{}{:02}{:02}", if off < 0 { '-' } else { '+' }, off.abs() / 60, off.abs() % 60) };
    format!("{day}, {} {month} {} {:02}:{:02}:{:02} {zone}", t.day, t.year + 1900, t.hour, t.min, t.sec)
}
pub fn date_of(ms: i64, pattern: &str) -> String {
    let tm = local(ms);
    pattern
        .replace("yyyy", &format!("{:04}", tm.year + 1900))
        .replace("MM", &format!("{:02}", tm.month + 1))
        .replace("dd", &format!("{:02}", tm.day))
        .replace("HH", &format!("{:02}", tm.hour))
        .replace("mm", &format!("{:02}", tm.min))
        .replace("ss", &format!("{:02}", tm.sec))
        .replace("SSS", &format!("{:03}", ms.rem_euclid(1000)))
}
