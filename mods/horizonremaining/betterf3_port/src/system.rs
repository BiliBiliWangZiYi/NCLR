//! `SystemModule`'s reads that Horizon has no call for on macOS: the local time in a
//! `DateTimeFormatter` pattern, the process's memory, and the allocation rate.

use std::ffi::{c_char, c_void};

use crate::local_civil::{self, Tm};

/// `LocalDateTime.now().format(DateTimeFormatter.ofPattern(pattern))`; `None` for a pattern Java
/// refuses or one with a field not written here, which then shows as the default pattern.
pub fn local_time(host: &dyn mod_api::ClientHost, pattern: &str) -> Option<String> {
    let tm = local_civil::now(host);
    let nanos = local_civil::subsec_millis(host.unix_millis()) * 1_000_000;
    format(&tm, nanos, pattern).or_else(|| format(&tm, nanos, "HH:mm:ss"))
}

fn format(tm: &Tm, nanos: u32, pattern: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
        "December",
    ];
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                out.push('\'');
                i += 2;
                continue;
            }
            let end = i + 1 + chars[i + 1..].iter().position(|&c| c == '\'')?;
            out.extend(&chars[i + 1..end]);
            i = end + 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            if matches!(c, '#' | '{' | '}') {
                return None;
            }
            out.push(c);
            i += 1;
            continue;
        }
        let n = chars[i..].iter().take_while(|&&x| x == c).count();
        i += n;
        let pad = |v: i32| format!("{v:0n$}");
        let two = |v: i32| (n <= 2).then(|| pad(v));
        let year = tm.year + 1900;
        out.push_str(&match c {
            'y' | 'u' if n == 2 => format!("{:02}", year % 100),
            'y' | 'u' => pad(year),
            'M' | 'L' if n >= 4 => MONTHS[tm.month as usize % 12].to_owned(),
            'M' | 'L' if n == 3 => MONTHS[tm.month as usize % 12][..3].to_owned(),
            'M' | 'L' => pad(tm.month + 1),
            'd' => two(tm.day)?,
            'D' => pad(tm.yday + 1),
            'E' if n >= 4 => DAYS[tm.wday as usize % 7].to_owned(),
            'E' => DAYS[tm.wday as usize % 7][..3].to_owned(),
            'H' => two(tm.hour)?,
            'k' => two(if tm.hour == 0 { 24 } else { tm.hour })?,
            'h' => two((tm.hour + 11) % 12 + 1)?,
            'K' => two(tm.hour % 12)?,
            'm' => two(tm.min)?,
            's' => two(tm.sec)?,
            'S' => {
                let digits = format!("{nanos:09}");
                digits.get(..n.min(9))?.to_owned()
            }
            'a' if n == 1 => (if tm.hour < 12 { "AM" } else { "PM" }).to_owned(),
            _ => return None,
        });
    }
    Some(out)
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut c_void) -> i32;
    fn sysctlbyname(name: *const c_char, old: *mut c_void, size: *mut usize, new: *const c_void, new_size: usize) -> i32;
}

/// Used (the physical footprint), allocated (resident) and the machine's memory, in bytes: the
/// three Horizon reports where it reports memory at all (not on macOS).
#[cfg(target_os = "macos")]
pub fn memory() -> Option<[u64; 3]> {
    // `rusage_info_v2`: a 16 byte uuid, then `u64`s; resident size is the 6th, footprint the 7th.
    let mut usage = [0u64; 32];
    // SAFETY: the buffer is larger than `rusage_info_v2` (flavor 2).
    if unsafe { proc_pid_rusage(std::process::id() as i32, 2, usage.as_mut_ptr().cast()) } != 0 {
        return None;
    }
    let (resident, footprint) = (usage[8], usage[9]);
    let mut total = 0u64;
    let mut size = size_of::<u64>();
    // SAFETY: `hw.memsize` writes one `u64`, whose size is given.
    let read = unsafe { sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut total).cast(), &raw mut size, std::ptr::null(), 0) };
    (read == 0 && total > 0).then_some([footprint, resident, total])
}

#[cfg(not(target_os = "macos"))]
pub fn memory() -> Option<[u64; 3]> {
    let _: Option<*const c_void> = None;
    None
}

/// `SystemModule.allocationRate`: the growth of the used memory over half a second or more; a
/// shrink (a collection, in Java) keeps the last rate.
#[derive(Default)]
pub struct AllocationMeter {
    at: u64,
    used: u64,
    rate: i64,
}

impl AllocationMeter {
    pub fn rate(&mut self, used: u64, now: u64) -> i64 {
        if now.saturating_sub(self.at) >= 500 {
            if self.at != 0 && used >= self.used {
                let per_second = 1000.0 / (now - self.at) as f64;
                self.rate = ((used - self.used) as f64 * per_second).round() as i64;
            }
            self.at = now;
            self.used = used;
        }
        self.rate
    }
}
