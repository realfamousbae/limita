use jiff::ToSpan;
use jiff::civil::{Date, DateTime};

use crate::model::{Period, Span};

impl Span {
    pub fn contains(self, day: Date) -> bool {
        self.start <= day && day <= self.end
    }
}

impl Period {
    pub fn span(self) -> Option<Span> {
        Some(match self {
            Self::All => {
                return None;
            }
            Self::Custom(span) => span,
            Self::Day(day) => Span {
                start: day,
                end: day,
            },
            Self::Week(day) => {
                let offset = day.weekday().to_monday_zero_offset();
                Span {
                    start: day.saturating_sub(offset.days()),
                    end: day.saturating_add((6 - offset).days()),
                }
            }
            Self::Month(day) => Span {
                start: day.first_of_month(),
                end: day.last_of_month(),
            },
            Self::Quarter(day) => {
                let first_month = (day.month() - 1) / 3 * 3 + 1;
                let start = Date::new(day.year(), first_month, 1).ok()?;
                let end = start.checked_add(2.months()).ok()?.last_of_month();
                Span { start, end }
            }
            Self::Year(day) => Span {
                start: day.first_of_year(),
                end: day.last_of_year(),
            },
        })
    }

    pub fn shift(self, by: i32) -> Self {
        let by = i64::from(by);
        let days = |day: Date, step: i32| {
            let delta = jiff::Span::new().try_days(by * i64::from(step)).ok()?;
            day.checked_add(delta).ok()
        };
        let months = |day: Date, step: i64| {
            let delta = jiff::Span::new().try_months(by * step).ok()?;
            day.checked_add(delta).ok()
        };

        match self {
            Self::All => None,
            Self::Day(day) => days(day, 1).map(Self::Day),
            Self::Week(day) => days(day, 7).map(Self::Week),
            Self::Month(day) => months(day, 1).map(Self::Month),
            Self::Quarter(day) => months(day, 3).map(Self::Quarter),
            Self::Year(day) => months(day, 12).map(Self::Year),
            Self::Custom(Span { start, end }) => {
                let inclusive_days = (end - start).get_days() + 1;
                days(start, inclusive_days)
                    .zip(days(end, inclusive_days))
                    .map(|(start, end)| Self::Custom(Span { start, end }))
            }
        }
        .unwrap_or(self)
    }
}

pub(super) struct ReportWindow {
    selected: Option<Span>,
    cutoff: Option<DateTime>,
    previous: Option<Span>,
    previous_cutoff: Option<DateTime>,
}

impl ReportWindow {
    pub fn new(period: Period, now: DateTime) -> Self {
        let selected = period.span();
        let previous = period
            .shift(-1)
            .span()
            .filter(|previous| selected.is_some_and(|span| previous.end < span.start));

        // Compare local calendar days and wall-clock time, even across a
        // daylight-saving transition. A shorter previous month ends earlier.
        let current = selected.filter(|span| span.contains(now.date()));
        let previous_cutoff = current.zip(previous).and_then(|(active, prior)| {
            let elapsed_days = now.date() - active.start;
            let day = prior.start.checked_add(elapsed_days).ok()?;
            Some(day.to_datetime(now.time()))
        });

        Self {
            selected,
            cutoff: current.map(|_| now),
            previous,
            previous_cutoff,
        }
    }

    pub fn has_previous(&self) -> bool {
        self.previous.is_some()
    }

    pub fn includes(&self, time: DateTime) -> bool {
        self.selected.is_none_or(|span| span.contains(time.date()))
            && self.cutoff.is_none_or(|limit| time <= limit)
    }

    pub fn includes_previous(&self, time: DateTime) -> bool {
        self.previous.is_some_and(|span| span.contains(time.date()))
            && self.previous_cutoff.is_none_or(|limit| time <= limit)
    }
}
