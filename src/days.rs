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

/// "T2 21/12"
pub fn label(day: u32) -> String {
    let (year, month, date) = (day / 10_000, day / 100 % 100, day % 100);
    // Sakamoto's method; 0 is Sunday.
    let y = if month < 3 { year - 1 } else { year };
    let offset = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(month as usize + 11) % 12];
    let weekday = (y + y / 4 - y / 100 + y / 400 + offset + date) % 7;
    let name = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"][weekday as usize];
    format!("{name} {date:02}/{month:02}")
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
        assert_eq!(label(20261221), "T2 21/12");
        assert_eq!(label(20270103), "CN 03/01");
        assert_eq!(label(20280229), "T3 29/02");
    }
}
