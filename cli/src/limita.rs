//! AI token history kept by Limita, a separate menu bar app. Read-only and optional.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;

use crate::model::Span;

const MAX_FILE: u64 = 16 * 1024 * 1024;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Day {
    tokens: u64,
    models: HashMap<String, u64>,
    hours: Vec<u64>,
}

// Limita's first versions stored a bare token count.
#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Tokens(u64),
    Day(Day),
}

pub struct Activity {
    days: BTreeMap<Date, Vec<Day>>,
    updated: Date,
}

#[derive(Debug, PartialEq)]
pub struct Usage {
    pub tokens: u64,
    pub model: Option<String>,
    pub peak_hour: Option<usize>,
    pub updated: Date,
}

pub fn default_path() -> Option<PathBuf> {
    // Application Support on macOS, %APPDATA% on Windows. No Limita for Linux.
    if cfg!(target_os = "linux") {
        return None;
    }
    Some(dirs::config_dir()?.join("Limita").join("activity.json"))
}

impl Activity {
    pub fn load(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        let modified = Timestamp::try_from(file.metadata().ok()?.modified().ok()?).ok()?;
        let updated = TimeZone::system().to_datetime(modified).date();

        let mut bytes = Vec::new();
        file.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
        Self::parse(&bytes, updated)
    }

    fn parse(bytes: &[u8], updated: Date) -> Option<Self> {
        let services: HashMap<String, BTreeMap<Date, Entry>> =
            serde_json::from_slice(bytes).ok()?;

        let mut days: BTreeMap<Date, Vec<Day>> = BTreeMap::new();
        for (date, entry) in services.into_values().flatten() {
            let day = match entry {
                Entry::Day(day) => day,
                Entry::Tokens(tokens) => Day {
                    tokens,
                    ..Day::default()
                },
            };
            days.entry(date).or_default().push(day);
        }
        Some(Self { days, updated })
    }

    /// Every service together, or nothing if the period has no tokens.
    pub fn usage(&self, span: Option<Span>) -> Option<Usage> {
        let mut tokens = 0u64;
        let mut models: HashMap<&str, u64> = HashMap::new();
        let mut hours = [0u64; 24];

        let days = self.days.iter();
        for (_, entries) in days.filter(|(day, _)| span.is_none_or(|span| span.contains(**day))) {
            for day in entries {
                tokens = tokens.saturating_add(day.tokens);
                for (model, count) in &day.models {
                    let total = models.entry(model).or_default();
                    *total = total.saturating_add(*count);
                }
                for (total, count) in hours.iter_mut().zip(&day.hours) {
                    *total = total.saturating_add(*count);
                }
            }
        }
        if tokens == 0 {
            return None;
        }

        let model = models
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(id, _)| model_name(id));
        let busiest = hours.iter().copied().max().filter(|&count| count > 0);

        Some(Usage {
            tokens,
            model,
            peak_hour: busiest.and_then(|max| hours.iter().position(|&count| count == max)),
            updated: self.updated,
        })
    }
}

/// `claude-opus-5-5` is "Opus 5.5", as Limita shows it. Other ids stay as they are.
fn model_name(id: &str) -> String {
    let id: String = id.chars().filter(|c| !c.is_control()).collect();
    let Some(rest) = id.strip_prefix("claude-") else {
        return id;
    };

    let is_number = |part: &str| part.bytes().all(|c| c.is_ascii_digit());
    let is_date = |part: &str| part.len() == 8 && is_number(part);
    let parts: Vec<_> = rest.split('-').filter(|part| !is_date(part)).collect();
    let Some(family) = parts.iter().find(|part| !is_number(part)) else {
        return id;
    };

    let version: Vec<_> = parts
        .iter()
        .copied()
        .filter(|part| is_number(part))
        .collect();
    let mut letters = family.chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    let name: String = first.into_iter().chain(letters).collect();
    if version.is_empty() {
        name
    } else {
        format!("{name} {}", version.join("."))
    }
}

#[cfg(test)]
pub fn sample() -> Activity {
    let json = br#"{
        "claude": {
            "2024-03-01": {"tokens": 3400000, "input": 1, "messages": 3,
                "models": {"claude-opus-5-5": 3000000, "claude-3-5-haiku-20241022": 400000},
                "hours": [0,0,0,0,0,0,0,0,0,0,0,0,0,0,5,0,0,0,0,0,0,0,0,0]},
            "2023-01-01": 700
        },
        "codex": {"2024-03-01": {"tokens": 100000, "models": {"gpt-5.5": 100000}}}
    }"#;
    Activity::parse(json, "2024-12-28".parse().unwrap()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn year(year: i16) -> Option<Span> {
        Some(Span {
            start: Date::new(year, 1, 1).unwrap(),
            end: Date::new(year, 12, 31).unwrap(),
        })
    }

    #[test]
    fn sums_services_within_the_period() {
        let activity = sample();
        let usage = activity.usage(year(2024)).unwrap();
        assert_eq!(usage.tokens, 3_500_000);
        assert_eq!(usage.model.as_deref(), Some("Opus 5.5"));
        assert_eq!(usage.peak_hour, Some(14));

        let old = activity.usage(year(2023)).unwrap();
        assert_eq!((old.tokens, old.model, old.peak_hour), (700, None, None));
        assert_eq!(activity.usage(None).unwrap().tokens, 3_500_700);
        assert_eq!(activity.usage(year(2022)), None);
    }

    #[test]
    fn missing_or_foreign_files_are_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("activity.json");
        assert!(Activity::load(&path).is_none());
        std::fs::write(&path, "[1, 2]").unwrap();
        assert!(Activity::load(&path).is_none());
        std::fs::write(&path, r#"{"claude": {"2024-01-01": 5}}"#).unwrap();
        assert_eq!(
            Activity::load(&path).unwrap().usage(None).unwrap().tokens,
            5
        );
    }

    #[test]
    fn model_names_match_limita() {
        assert_eq!(model_name("claude-3-5-haiku-20241022"), "Haiku 3.5");
        assert_eq!(model_name("gpt-5.5\u{1b}[2J"), "gpt-5.5[2J");
        assert_eq!(model_name("claude-20241022"), "claude-20241022");
    }
}
