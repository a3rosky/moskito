//! Horodatage ISO-8601 (UTC) — format des enveloppes de blob
//! (`updatedUtc`) et de `sync-state.json` (`LastSyncUtc`), identique aux
//! `DateTime` .NET du protocole. Lecture tolérante : ISO-8601 avec ou sans
//! fraction, ou RFC 1123 (`Last-Modified` HTTP). Écriture sans fraction
//! (« 2026-11-18T12:34:56Z »), lisible par .NET comme par Rust.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Date courante.
pub(crate) fn now() -> SystemTime {
    SystemTime::now()
}

/// Formate une date en ISO-8601 UTC (secondes).
pub(crate) fn format(time: SystemTime) -> String {
    let (y, mo, d, h, mi, s) = decompose(secs(time));
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// Formate une date en nom de fichier compact (« AAAAMMJJ-HHMMSS », UTC).
pub(crate) fn format_compact(time: SystemTime) -> String {
    let (y, mo, d, h, mi, s) = decompose(secs(time));
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// Analyse une date ISO-8601 ou RFC 1123 ; `None` si illisible.
pub(crate) fn parse(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    parse_iso(text).or_else(|| parse_rfc1123(text))
}

// ----- Découpage interne -----

fn secs(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() as i64,
        Err(ago) => -(ago.duration().as_secs() as i64),
    }
}

fn decompose(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, mo, d) = civil_from_days(days);
    (y, mo, d, (rest / 3600) as u32, ((rest % 3600) / 60) as u32, (rest % 60) as u32)
}

/// « 2026-11-18T12:34:56[.fffffff][Z|+00:00] » — la fraction est ignorée.
fn parse_iso(text: &str) -> Option<SystemTime> {
    let mut text = text;
    if let Some(rest) = text.strip_suffix('Z').or_else(|| text.strip_suffix('z')) {
        text = rest;
    } else if let Some(rest) = text.strip_suffix("+00:00") {
        text = rest;
    }

    let (date, time) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let y: i64 = date_parts.next()?.parse().ok()?;
    let mo: u32 = date_parts.next()?.parse().ok()?;
    let d: u32 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() {
        return None;
    }

    let time = time.split('.').next()?;
    let mut time_parts = time.split(':');
    let h: i64 = time_parts.next()?.parse().ok()?;
    let mi: i64 = time_parts.next()?.parse().ok()?;
    let s: i64 = time_parts.next()?.parse().ok()?;
    if time_parts.next().is_some() {
        return None;
    }

    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 59 {
        return None;
    }

    build(y, mo, d, h, mi, s)
}

/// « Tue, 18 Nov 2026 12:00:00 GMT » (en-tête `Last-Modified` HTTP).
fn parse_rfc1123(text: &str) -> Option<SystemTime> {
    let mut tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.first()?.ends_with(',') {
        tokens.remove(0);
    }
    if tokens.len() < 5 {
        return None;
    }

    let d: u32 = tokens[0].parse().ok()?;
    let mo = month_from_name(tokens[1])?;
    let y: i64 = tokens[2].parse().ok()?;
    let mut time_parts = tokens[3].split(':');
    let h: i64 = time_parts.next()?.parse().ok()?;
    let mi: i64 = time_parts.next()?.parse().ok()?;
    let s: i64 = time_parts.next()?.parse().ok()?;
    if !matches!(tokens[4], "GMT" | "UTC" | "+0000" | "Z") {
        return None;
    }

    build(y, mo, d, h, mi, s)
}

fn build(y: i64, mo: u32, d: u32, h: i64, mi: i64, s: i64) -> Option<SystemTime> {
    let total = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s;
    if total < 0 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::from_secs(total as u64))
}

fn month_from_name(name: &str) -> Option<u32> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    MONTHS.iter().position(|month| month.eq_ignore_ascii_case(name)).map(|index| index as u32 + 1)
}

// ----- Conversion jours ↔ date civile (algorithme de H. Hinnant) -----

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, mo: u32, d: u32) -> i64 {
    let y = if mo <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if mo > 2 { mo - 3 } else { mo + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_iso() {
        let time = UNIX_EPOCH + Duration::from_secs(1_763_467_200); // 2025-11-18T12:00:00Z
        let text = format(time);
        assert_eq!(text, "2025-11-18T12:00:00Z");
        assert_eq!(parse(&text), Some(time));
    }

    #[test]
    fn lit_la_fraction_et_le_rfc1123() {
        let time = UNIX_EPOCH + Duration::from_secs(1_763_467_200);
        assert_eq!(parse("2025-11-18T12:00:00.1234567Z"), Some(time));
        assert_eq!(parse("Tue, 18 Nov 2025 12:00:00 GMT"), Some(time));
    }
}
