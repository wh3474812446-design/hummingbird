//! 只展开日期精度用于比较。持久化仍用用户原来给的年、月或日。
use chrono::{Datelike, NaiveDate};

pub(crate) fn span(d: &str) -> Result<(NaiveDate, NaiveDate), String> {
    let format_error = || "日期请用 YYYY、YYYY-MM 或 YYYY-MM-DD，且必须真实存在".to_string();
    if !d.is_ascii()
        || !matches!(d.len(), 4 | 7 | 10)
        || !d.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(format_error());
    }
    let year = d[..4].parse().map_err(|_| format_error())?;
    if year < 1 {
        return Err(format_error());
    }
    let month = if d.len() >= 7 {
        d[5..7].parse().map_err(|_| format_error())?
    } else {
        1
    };
    let day = if d.len() == 10 {
        d[8..].parse().map_err(|_| format_error())?
    } else {
        1
    };
    let start = NaiveDate::from_ymd_opt(year, month, day).ok_or_else(format_error)?;
    let end = match d.len() {
        4 => start.with_ordinal(365 + u32::from(start.leap_year())),
        7 => start
            .checked_add_months(chrono::Months::new(1))
            .and_then(|d| d.pred_opt()),
        _ => Some(start),
    }
    .ok_or_else(format_error)?;
    Ok((start, end))
}

pub(crate) fn range(start: &str, end: &str) -> Result<(NaiveDate, NaiveDate), String> {
    let a = if start.is_empty() {
        NaiveDate::MIN
    } else {
        span(start)?.0
    };
    let b = if end.is_empty() {
        NaiveDate::MAX
    } else {
        span(end)?.1
    };
    if a > b {
        return Err("开始不能晚于结束".into());
    }
    Ok((a, b))
}

pub(crate) fn occurrence(v: &str) -> Result<(NaiveDate, NaiveDate), String> {
    if let Some((a, b)) = v.split_once("..") {
        if a.is_empty() && b.is_empty() {
            return Err("发生区间至少要有一个日期".into());
        }
        range(a, b)
    } else {
        span(v)
    }
}

pub(crate) fn day(s: &str) -> &str {
    s.get(..10).unwrap_or(s)
}

pub(crate) fn before(a: &str, b: &str) -> bool {
    if let (Ok(a), Ok(b)) = (
        chrono::DateTime::parse_from_rfc3339(a),
        chrono::DateTime::parse_from_rfc3339(b),
    ) {
        return a < b;
    }
    if let (Ok((_, end)), Ok((start, _))) = (span(day(a)), span(day(b))) {
        return end < start;
    }
    false
}

pub(crate) fn exact(s: &str) -> Result<(), String> {
    if s.len() != 10 {
        return Err("请填完整日期 YYYY-MM-DD".into());
    }
    span(s).map(|_| ())
}
