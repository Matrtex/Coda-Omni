// 喜欢曲目收藏时间戳归一化：兼容毫秒、秒、数字串与 ISO-8601 格式，写入标准 likedAt（Unix 毫秒）。

use serde_json::Value;

const LIKED_AT_KEYS: &[&str] = &[
    "likedAt",
    "liked_at",
    "addedAt",
    "added_at",
    "addTime",
    "add_time",
    "addtime",
    "favTime",
    "fav_time",
    "dateAdded",
    "date_added",
    "at",
];

fn normalize_epoch_ms(raw: f64) -> Option<u64> {
    if !raw.is_finite() || raw <= 0.0 {
        return None;
    }
    let val = raw.trunc() as u64;
    if (100_000_000_000..=9_999_999_999_999).contains(&val) {
        Some(val)
    } else if (100_000_000..=9_999_999_999).contains(&val) {
        val.checked_mul(1000)
    } else {
        None
    }
}

fn parse_ascii_digits(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok()
}

fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if !(1970..=2999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return None,
    };
    if day == 0 || day > max_day {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe as i64 - 719_468)
}

fn parse_iso_timestamp_ms(s: &str) -> Option<u64> {
    let text = s.trim();
    if text.len() < 10 {
        return None;
    }
    let b = text.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = parse_ascii_digits(text.get(0..4)?)?;
    let month = u32::try_from(parse_ascii_digits(text.get(5..7)?)?).ok()?;
    let day = u32::try_from(parse_ascii_digits(text.get(8..10)?)?).ok()?;
    let days = days_from_civil(year, month, day)?;
    let mut secs = days.checked_mul(86_400)?;
    let mut millis: i64 = 0;
    if text.len() > 10 {
        let sep = b[10];
        if sep != b'T' && sep != b't' && sep != b' ' {
            return None;
        }
        let rest = text.get(11..)?;
        if rest.len() < 8 || rest.as_bytes()[2] != b':' || rest.as_bytes()[5] != b':' {
            return None;
        }
        let hour = parse_ascii_digits(rest.get(0..2)?)?;
        let min = parse_ascii_digits(rest.get(3..5)?)?;
        let sec = parse_ascii_digits(rest.get(6..8)?)?;
        if !(0..24).contains(&hour) || !(0..60).contains(&min) || !(0..=60).contains(&sec) {
            return None;
        }
        secs = secs.checked_add(hour * 3600 + min * 60 + sec)?;
        let mut tail = rest.get(8..).unwrap_or("");
        if let Some(frac_rest) = tail.strip_prefix('.') {
            let frac_len = frac_rest.bytes().take_while(u8::is_ascii_digit).count();
            if frac_len == 0 || frac_len > 9 {
                return None;
            }
            let mut ms_val = 0_i64;
            for i in 0..3 {
                let d = frac_rest
                    .as_bytes()
                    .get(i)
                    .filter(|&&ch| i < frac_len && ch.is_ascii_digit())
                    .map_or(0, |&ch| i64::from(ch - b'0'));
                ms_val = ms_val * 10 + d;
            }
            millis = ms_val;
            tail = &frac_rest[frac_len..];
        }
        if !tail.is_empty() && !tail.eq_ignore_ascii_case("Z") {
            let sign = match tail.as_bytes()[0] {
                b'+' => 1_i64,
                b'-' => -1_i64,
                _ => return None,
            };
            let tz = &tail[1..];
            let (tzh, tzm) = if let Some((h, m)) = tz.split_once(':') {
                if !(1..=2).contains(&h.len()) || m.len() != 2 {
                    return None;
                }
                (parse_ascii_digits(h)?, parse_ascii_digits(m)?)
            } else if tz.len() == 4 && tz.is_ascii() && tz.bytes().all(|b| b.is_ascii_digit()) {
                (
                    parse_ascii_digits(tz.get(0..2)?)?,
                    parse_ascii_digits(tz.get(2..4)?)?,
                )
            } else {
                return None;
            };
            if !(0..=23).contains(&tzh) || !(0..60).contains(&tzm) {
                return None;
            }
            secs = secs.checked_sub(sign * (tzh * 3600 + tzm * 60))?;
        }
    }
    let total = secs.checked_mul(1000)?.checked_add(millis)?;
    u64::try_from(total)
        .ok()
        .filter(|&v| (100_000_000_000..=9_999_999_999_999).contains(&v))
}

pub(crate) fn parse_liked_timestamp_ms(val: &Value) -> Option<u64> {
    match val {
        Value::Number(n) => n.as_f64().and_then(normalize_epoch_ms),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed
                .parse::<f64>()
                .ok()
                .and_then(normalize_epoch_ms)
                .or_else(|| parse_iso_timestamp_ms(trimmed))
        }
        _ => None,
    }
}

pub(crate) fn normalize_liked_at(item: &mut Value) {
    let Some(obj) = item.as_object_mut() else {
        return;
    };
    let found = LIKED_AT_KEYS
        .iter()
        .find_map(|k| obj.get(*k).and_then(parse_liked_timestamp_ms))
        .or_else(|| {
            obj.get("data")
                .and_then(Value::as_object)
                .and_then(|d| {
                    LIKED_AT_KEYS
                        .iter()
                        .find_map(|k| d.get(*k).and_then(parse_liked_timestamp_ms))
                })
        });
    if let Some(ms) = found {
        obj.insert("likedAt".to_string(), Value::from(ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_milliseconds_seconds_strings_and_iso_timestamps() {
        let mut ms_item = json!({"id": "1", "at": 1_715_000_123_456_u64});
        normalize_liked_at(&mut ms_item);
        assert_eq!(ms_item["likedAt"], json!(1_715_000_123_456_u64));

        let mut sec_item = json!({"id": "2", "addtime": 1_715_000_123_u64});
        normalize_liked_at(&mut sec_item);
        assert_eq!(sec_item["likedAt"], json!(1_715_000_123_000_u64));

        let mut nested_str = json!({"id": "3", "data": {"added_at": "1715000999"}});
        normalize_liked_at(&mut nested_str);
        assert_eq!(nested_str["likedAt"], json!(1_715_000_999_000_u64));

        let mut iso_item = json!({"id": "4", "dateAdded": "2024-05-01T08:00:00+08:00"});
        normalize_liked_at(&mut iso_item);
        assert_eq!(iso_item["likedAt"], json!(1_714_521_600_000_u64));
    }

    #[test]
    fn ignores_zero_small_numbers_and_release_timestamps() {
        let mut ignored = json!({
            "id": "5",
            "at": 0,
            "addtime": 42,
            "publishTime": 1_715_000_123_456_u64
        });
        normalize_liked_at(&mut ignored);
        assert!(ignored.get("likedAt").is_none());
    }

    #[test]
    fn rejects_non_ascii_timezone_invalid_dates_overlong_fraction_and_handles_12_digit_ms() {
        // 非 ASCII 四字节时区后缀不得触发字节切片 panic。
        for bad in [
            "2024-05-01T08:00:00+😀",
            "2024-05-01T08:00:00+一a",
            "2024-05-01T08:00:00-😀",
            "2023-02-29T00:00:00Z",
            "2024-04-31T00:00:00Z",
            "2024-05-01T08:00:00.Z",
            "2024-05-01T08:00:00.1234567890Z",
        ] {
            assert_eq!(parse_liked_timestamp_ms(&json!(bad)), None, "bad={bad}");
        }
        // 合法紧凑时区、闰日与 9 位纳秒小数应正常解析。
        assert_eq!(
            parse_liked_timestamp_ms(&json!("2024-05-01T08:00:00+0800")),
            Some(1_714_521_600_000)
        );
        assert_eq!(
            parse_liked_timestamp_ms(&json!("2024-02-29T00:00:00.5Z")),
            Some(1_709_164_800_500)
        );
        assert_eq!(
            parse_liked_timestamp_ms(&json!("2024-05-01T00:00:00.123456789Z")),
            Some(1_714_521_600_123)
        );
        // 1973-2001 的 12 位毫秒时间戳不应被二次乘以 1000。
        assert_eq!(
            parse_liked_timestamp_ms(&json!(946_684_800_000_u64)),
            Some(946_684_800_000)
        );
        assert_eq!(
            parse_liked_timestamp_ms(&json!(100_000_000_000_u64)),
            Some(100_000_000_000)
        );
        assert_eq!(
            parse_liked_timestamp_ms(&json!(946_684_800_u64)),
            Some(946_684_800_000)
        );
        // 11 位区间存在歧义，应拒绝。
        assert_eq!(parse_liked_timestamp_ms(&json!(50_000_000_000_u64)), None);
    }
}
