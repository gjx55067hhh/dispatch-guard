//! Minimal date/time helpers (no external time crate). Civil-time arithmetic
//! follows Howard Hinnant's algorithms; timestamps are treated as naive local
//! wall-clock values, exactly like the reference scripts.

/// Days since 1970-01-01 for a proleptic Gregorian date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Inverse of [`days_from_civil`].
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Naive local timestamp with minute resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Minute {
    /// Minutes since 1970-01-01 00:00 (naive).
    pub mins: i64,
}

impl Minute {
    pub fn from_parts(y: i64, mo: u32, d: u32, h: u32, mi: u32) -> Self {
        Minute {
            mins: days_from_civil(y, mo, d) * 1440 + (h * 60 + mi) as i64,
        }
    }
    pub fn with_hm(self, h: u32, mi: u32) -> Self {
        Minute {
            mins: self.mins.div_euclid(1440) * 1440 + (h * 60 + mi) as i64,
        }
    }
    pub fn hm(self) -> (u32, u32) {
        let m = self.mins.rem_euclid(1440);
        ((m / 60) as u32, (m % 60) as u32)
    }
    pub fn format_hm(self) -> String {
        let (h, m) = self.hm();
        format!("{h:02}:{m:02}")
    }
    pub fn format(self) -> String {
        let (y, mo, d) = civil_from_days(self.mins.div_euclid(1440));
        let (h, mi) = self.hm();
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
    }
}

/// Parse `YYYY-MM-DD HH:MM` (seconds optional).
pub fn parse_minute(s: &str) -> Option<Minute> {
    let s = s.trim();
    let (date, time) = s.split_once([' ', 'T'])?;
    let mut dp = date.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let mo: u32 = dp.next()?.parse().ok()?;
    let d: u32 = dp.next()?.parse().ok()?;
    let mut tp = time.split(':');
    let h: u32 = tp.next()?.parse().ok()?;
    let mi: u32 = tp.next()?.parse().ok()?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 {
        return None;
    }
    Some(Minute::from_parts(y, mo, d, h, mi))
}

/// Parse `HH:MM`.
pub fn parse_hm(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.trim().split_once(':')?;
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some((h, m))
}

fn local_offset_secs() -> i64 {
    // Ask the system's date tool for the UTC offset; fall back to UTC.
    if let Ok(out) = std::process::Command::new("date").arg("+%z").output() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.len() >= 5 {
            let sign = if s.starts_with('-') { -1 } else { 1 };
            let h: i64 = s[1..3].parse().unwrap_or(0);
            let m: i64 = s[3..5].parse().unwrap_or(0);
            return sign * (h * 3600 + m * 60);
        }
    }
    0
}

/// Current local wall-clock minute.
pub fn now_local() -> Minute {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + local_offset_secs();
    Minute {
        mins: secs.div_euclid(60),
    }
}

/// Current Unix time in seconds (fractional).
pub fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Local timestamp string `YYYY-MM-DD HH:MM:SS` for logs.
pub fn now_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + local_offset_secs();
    let m = Minute {
        mins: secs.div_euclid(60),
    };
    format!("{}:{:02}", m.format(), secs.rem_euclid(60))
}
