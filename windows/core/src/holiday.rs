//! When the dashboard and the pill wear their winter look. Port of `HolidaySeason.swift`.

use chrono::{Datelike, NaiveDate};
use serde::Serialize;

/// What the webviews need: outside the season there is neither snow nor its switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Holiday {
    pub in_season: bool,
    /// The user's choice, kept from winter to winter.
    pub enabled: bool,
}

/// 1 December to 14 January, both included. `date` is the user's local date.
pub fn in_season(date: NaiveDate) -> bool {
    date.month() == 12 || (date.month() == 1 && date.day() <= 14)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn season_runs_from_december_to_mid_january() {
        let on = |year, month, day| in_season(NaiveDate::from_ymd_opt(year, month, day).unwrap());
        assert!(!on(2026, 11, 30));
        assert!(on(2026, 12, 1));
        assert!(on(2026, 12, 31));
        assert!(on(2027, 1, 14));
        assert!(!on(2027, 1, 15));
        assert!(!on(2027, 7, 1));
    }
}
