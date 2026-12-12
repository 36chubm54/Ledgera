//! Date validation and local calendar helpers.

use super::*;

pub(crate) fn validate_ymd_date(value: &str) -> StorageResult<()> {
    let (year, month, day) = parse_ymd_parts(value)?;
    if (year, month, day) > current_local_date() {
        return Err("Date cannot be in the future".to_owned());
    }
    Ok(())
}

pub(crate) fn validate_ymd_syntax(value: &str) -> StorageResult<()> {
    parse_ymd_parts(value).map(|_| ())
}

pub(crate) fn parse_ymd_parts(value: &str) -> StorageResult<(i32, i32, i32)> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err("Date must use YYYY-MM-DD format".to_owned());
    }
    let year = parse_date_part(value, 0, 4, "year")?;
    let month = parse_date_part(value, 5, 7, "month")?;
    let day = parse_date_part(value, 8, 10, "day")?;
    if !(1..=12).contains(&month) {
        return Err("Date month must be between 01 and 12".to_owned());
    }
    let max_day = days_in_month(year, month);
    if day < 1 || day > max_day {
        return Err(format!("Date day must be between 01 and {max_day:02}"));
    }
    if (year, month, day) < (1970, 1, 1) {
        return Err("Date cannot be earlier than 1970-01-01".to_owned());
    }
    Ok((year, month, day))
}

pub(crate) fn parse_date_part(value: &str, start: usize, end: usize, name: &str) -> StorageResult<i32> {
    let part = &value[start..end];
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("Date {name} must contain digits only"));
    }
    part.parse::<i32>()
        .map_err(|_| format!("Date {name} is invalid"))
}

pub(crate) fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

pub(crate) fn ymd_text(date: (i32, i32, i32)) -> String {
    format!("{:04}-{:02}-{:02}", date.0, date.1, date.2)
}

pub(crate) fn mandatory_auto_pay_target_date(
    period: &str,
    anchor: (i32, i32, i32),
    today: (i32, i32, i32),
) -> Option<(i32, i32, i32)> {
    match period.trim().to_lowercase().as_str() {
        "daily" => Some(today),
        "weekly" => {
            let anchor_weekday = weekday_index(anchor)?;
            let today_weekday = weekday_index(today)?;
            let delta_days = (today_weekday - anchor_weekday).rem_euclid(7);
            add_days(today, -delta_days)
        }
        "monthly" => {
            let day = anchor.2.min(days_in_month(today.0, today.1));
            Some((today.0, today.1, day))
        }
        "yearly" => {
            let day = anchor.2.min(days_in_month(today.0, anchor.1));
            Some((today.0, anchor.1, day))
        }
        _ => None,
    }
}

pub(crate) fn weekday_index(date: (i32, i32, i32)) -> Option<i32> {
    let (mut year, mut month, day) = date;
    if month < 3 {
        month += 12;
        year -= 1;
    }
    let k = year % 100;
    let j = year / 100;
    let h = (day + ((13 * (month + 1)) / 5) + k + (k / 4) + (j / 4) + (5 * j)) % 7;
    Some((h + 5) % 7)
}

pub(crate) fn add_days(date: (i32, i32, i32), delta: i32) -> Option<(i32, i32, i32)> {
    let mut year = date.0;
    let mut month = date.1;
    let mut day = date.2 + delta;
    while day < 1 {
        month -= 1;
        if month < 1 {
            month = 12;
            year -= 1;
        }
        day += days_in_month(year, month);
    }
    while day > days_in_month(year, month) {
        day -= days_in_month(year, month);
        month += 1;
        if month > 12 {
            month = 1;
            year += 1;
        }
    }
    Some((year, month, day))
}

pub(crate) fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn current_local_date() -> (i32, i32, i32) {
    current_local_date_impl().unwrap_or_else(today_utc)
}

pub fn current_local_timestamp_text() -> String {
    current_local_timestamp_impl().unwrap_or_else(|| {
        let (year, month, day) = current_local_date();
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs() % 86_400)
            .unwrap_or(0);
        format!(
            "{day:02}.{month:02}.{year:04} {hour:02}:{minute:02} UTC",
            hour = seconds / 3_600,
            minute = (seconds % 3_600) / 60,
        )
    })
}

#[cfg(windows)]
pub(crate) fn current_local_timestamp_impl() -> Option<String> {
    let mut local_time = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut local_time);
    }
    Some(format!(
        "{:02}.{:02}.{:04} {:02}:{:02}",
        local_time.wDay,
        local_time.wMonth,
        local_time.wYear,
        local_time.wHour,
        local_time.wMinute,
    ))
}

#[cfg(unix)]
pub(crate) fn current_local_timestamp_impl() -> Option<String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| libc::time_t::try_from(duration.as_secs()).ok())?;
    let mut local_time = std::mem::MaybeUninit::<libc::tm>::uninit();
    let result = unsafe { libc::localtime_r(&timestamp, local_time.as_mut_ptr()) };
    if result.is_null() {
        return None;
    }
    let local_time = unsafe { local_time.assume_init() };
    Some(format!(
        "{:02}.{:02}.{:04} {:02}:{:02}",
        local_time.tm_mday,
        local_time.tm_mon + 1,
        local_time.tm_year + 1900,
        local_time.tm_hour,
        local_time.tm_min,
    ))
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn current_local_timestamp_impl() -> Option<String> {
    None
}

#[cfg(windows)]
pub(crate) fn current_local_date_impl() -> Option<(i32, i32, i32)> {
    let mut local_time = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut local_time);
    }
    Some((
        i32::from(local_time.wYear),
        i32::from(local_time.wMonth),
        i32::from(local_time.wDay),
    ))
}

#[cfg(unix)]
pub(crate) fn current_local_date_impl() -> Option<(i32, i32, i32)> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| libc::time_t::try_from(duration.as_secs()).ok())?;
    let mut local_time = std::mem::MaybeUninit::<libc::tm>::uninit();
    let result = unsafe { libc::localtime_r(&timestamp, local_time.as_mut_ptr()) };
    if result.is_null() {
        return None;
    }
    let local_time = unsafe { local_time.assume_init() };
    Some((
        local_time.tm_year + 1900,
        local_time.tm_mon + 1,
        local_time.tm_mday,
    ))
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn current_local_date_impl() -> Option<(i32, i32, i32)> {
    None
}

pub(crate) fn today_utc() -> (i32, i32, i32) {
    let days_since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| (duration.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    civil_from_days(days_since_epoch)
}

pub(crate) fn civil_from_days(days_since_epoch: i64) -> (i32, i32, i32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(month <= 2);
    (year as i32, month as i32, day as i32)
}
