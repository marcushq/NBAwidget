//! NBA days, which follow the US calendar. A day is a number like 20261221.

/// The nearest day with games before (-1) or after (1) `from`.
pub fn neighbor(calendar: &[u32], from: u32, step: i32) -> Option<u32> {
    let days = calendar.iter().copied();
    if step < 0 { days.filter(|d| *d < from).max() } else { days.filter(|d| *d > from).min() }
}

/// Parses the date at the start of "2026-12-21" or "2026-12-21T08:00Z".
pub fn parse(text: &str) -> Option<u32> {
    let date = text.get(..10)?.as_bytes();
    if date[4] != b'-' || date[7] != b'-' {
        return None;
    }
    let digits: String = text[..10].split('-').collect();
    let day: u32 = digits.parse().ok()?;
    (digits.len() == 8 && (1..=12).contains(&(day / 100 % 100)) && (1..=31).contains(&(day % 100))).then_some(day)
}

/// Midnight UTC at the start of a day, in seconds since 1970.
pub fn unix(year: i64, month: i64, day: i64) -> i64 {
    // Days since 1970 in the Gregorian calendar, counting years from March.
    let y = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    (y * 365 + y / 4 - y / 100 + y / 400 + day_of_year - 719_468) * 86_400
}

/// When a typical game of an NBA day starts: 7 p.m. in New York. In Vietnam that is already the next day.
pub fn evening(day: u32) -> i64 {
    let day = day as i64;
    unix(day / 10_000, day / 100 % 100, day % 100) + 24 * 3_600
}

/// The season a day belongs to, as "2026–27". It starts in October.
pub fn season(year: u16, month: u16) -> String {
    let first = if month >= 9 { year } else { year - 1 };
    format!("{first}–{:02}", (first + 1) % 100)
}

/// "Thứ Hai, 21/12"
pub fn label(year: u16, month: u16, date: u16) -> String {
    // Sakamoto's method; 0 is Sunday.
    let y = if month < 3 { year - 1 } else { year };
    let offset = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(month as usize + 11) % 12];
    let weekday = (y + y / 4 - y / 100 + y / 400 + offset + date) % 7;
    let name = ["Chủ Nhật", "Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy"][weekday as usize];
    format!("{name}, {date:02}/{month:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_days_without_games() {
        let calendar = [20261222, 20261223, 20261225];
        assert_eq!(neighbor(&calendar, 20261223, 1), Some(20261225));
        assert_eq!(neighbor(&calendar, 20261225, -1), Some(20261223));
        assert_eq!(neighbor(&calendar, 20261224, -1), Some(20261223)); // from a day off
        assert_eq!(neighbor(&calendar, 20261225, 1), None);
        assert_eq!(neighbor(&[], 20261225, -1), None);
    }

    #[test]
    fn parses() {
        assert_eq!(parse("2026-12-21"), Some(20261221));
        assert_eq!(parse("2027-01-02T08:00Z"), Some(20270102));
        for bad in ["", "2026-12", "2026/12/21", "2026-13-01", "abcd-ef-gh", "2026-1é-01"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn labels() {
        assert_eq!(label(2026, 12, 21), "Thứ Hai, 21/12");
        assert_eq!(label(2027, 1, 3), "Chủ Nhật, 03/01");
        assert_eq!(label(2028, 2, 29), "Thứ Ba, 29/02");
        assert_eq!(evening(20261222), 1_797_984_000); // 2026-12-23T00:00Z
        assert_eq!((season(2026, 12), season(2027, 6), season(2099, 10)), ("2026–27".into(), "2026–27".into(), "2099–00".into()));
    }
}
