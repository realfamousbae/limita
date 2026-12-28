//! AI tokens per day, counted the way the Limita app counts them: its saved history,
//! brought up to date from the session logs of Claude Code and Codex. Nothing is written.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::thread;

use chrono::Local;
use jiff::civil::Date;
use limita_core::activity::{ActivityReader, DayStats, Days, model_name};
use limita_core::model::Service;

use crate::model::Span;

const SERVICES: [Service; 2] = [Service::Claude, Service::Codex];

pub struct Activity {
    days: BTreeMap<Date, Vec<DayStats>>,
    /// False while only the history the app saved earlier is known.
    complete: bool,
}

#[derive(Debug, PartialEq)]
pub struct Usage {
    pub tokens: u64,
    pub model: Option<String>,
    pub peak_hour: Option<usize>,
    pub complete: bool,
}

impl Activity {
    fn new(services: BTreeMap<String, Days>, complete: bool) -> Self {
        let mut days: BTreeMap<Date, Vec<DayStats>> = BTreeMap::new();
        for (day, stats) in services.into_values().flatten() {
            if let Ok(day) = day.parse() {
                days.entry(day).or_default().push(stats);
            }
        }
        Self { days, complete }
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
            .map(|(id, _)| printable(id));
        let busiest = hours.iter().copied().max().filter(|&count| count > 0);

        Some(Usage {
            tokens,
            model,
            peak_hour: busiest.and_then(|max| hours.iter().position(|&count| count == max)),
            complete: self.complete,
        })
    }
}

/// Model ids come from log files, so they must not carry terminal escapes.
fn printable(id: &str) -> String {
    let id: String = id.chars().filter(|c| !c.is_control()).collect();
    model_name(&id)
}

/// Counts on a thread of its own: the logs of a busy day can take gigabytes.
#[derive(Default)]
pub struct Tokens {
    pub activity: Option<Activity>,
    scan: Option<Scan>,
}

struct Scan {
    results: Receiver<Activity>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Tokens {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn refresh(&mut self) {
        // Shared by all scans, so that a second one skips the files that did not change.
        static READER: OnceLock<ActivityReader> = OnceLock::new();
        self.refresh_with(|| READER.get_or_init(ActivityReader::default));
    }

    fn refresh_with(&mut self, reader: impl FnOnce() -> &'static ActivityReader + Send + 'static) {
        let (send, results) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.scan = Some(Scan {
            results,
            cancelled: cancelled.clone(),
        });
        let has_totals = self.activity.is_some();

        thread::spawn(move || {
            let reader = reader();
            if !has_totals && let Some(saved) = reader.saved() {
                let _ = send.send(Activity::new(saved, false));
            }

            let active = || !cancelled.load(Ordering::Relaxed);
            if let Some(days) = reader.read_only(&SERVICES, &Local, &active) {
                let _ = send.send(Activity::new(days, true));
            }
        });
    }

    /// True if there are new totals to show.
    pub fn update(&mut self) -> bool {
        let Some(scan) = &self.scan else {
            return false;
        };
        match scan.results.try_recv() {
            Ok(activity) => {
                self.activity = Some(activity);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.scan = None;
                false
            }
        }
    }
}

#[cfg(test)]
pub fn sample() -> Tokens {
    let json = br#"{
        "claude": {
            "2024-03-01": {"tokens": 3400000, "input": 1, "messages": 3,
                "models": {"claude-opus-5-5": 3000000, "claude-3-5-haiku-20241022": 400000},
                "hours": [0,0,0,0,0,0,0,0,0,0,0,0,0,0,5,0,0,0,0,0,0,0,0,0]},
            "2023-01-01": 700
        },
        "codex": {"2024-03-01": {"tokens": 100000, "models": {"gpt-5.5": 100000}}}
    }"#;
    Tokens {
        activity: Some(Activity::new(serde_json::from_slice(json).unwrap(), true)),
        scan: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::{ToSpan, Zoned};
    use std::fs;
    use std::path::Path;

    fn year(year: i16) -> Option<Span> {
        Some(Span {
            start: Date::new(year, 1, 1).unwrap(),
            end: Date::new(year, 12, 31).unwrap(),
        })
    }

    #[test]
    fn sums_services_within_the_period() {
        let activity = sample().activity.unwrap();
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
    fn model_ids_cannot_carry_escapes() {
        assert_eq!(printable("claude-3-5-haiku-20241022"), "Haiku 3.5");
        assert_eq!(printable("other\u{1b}[2J"), "other[2J");
    }

    fn rollout(home: &Path, name: &str, time: &Zoned, total: u64) {
        let sessions = home.join(".codex/sessions");
        fs::create_dir_all(&sessions).unwrap();
        let line = format!(
            r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{total},"output_tokens":0}}}}}}}}"#,
            time.timestamp()
        );
        fs::write(sessions.join(name), line + "\n").unwrap();
    }

    fn wait(tokens: &mut Tokens) -> Vec<u64> {
        let mut totals = Vec::new();
        while tokens.scan.is_some() {
            if tokens.update() {
                let usage = tokens.activity.as_ref().unwrap().usage(None);
                totals.push(usage.map_or(0, |usage| usage.tokens));
            }
            thread::yield_now();
        }
        totals
    }

    #[test]
    fn a_stale_history_is_brought_up_to_date_and_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let history = home.path().join("activity.json");
        let now = Zoned::now();
        let yesterday = now.checked_sub(1.day()).unwrap();
        let older = now.checked_sub(40.days()).unwrap();
        let saved = format!(
            r#"{{"codex":{{"{}":12000000,"{}":7000000}},"claude":{{}}}}"#,
            older.date(),
            yesterday.date()
        );
        fs::write(&history, &saved).unwrap();
        // Limita saw 7M of yesterday; the session went on to 800M, and today has 5M more.
        rollout(home.path(), "rollout-a.jsonl", &yesterday, 800_000_000);
        rollout(home.path(), "rollout-b.jsonl", &now, 5_000_000);

        let reader = ActivityReader::new(home.path(), history.clone());
        let reader: &'static ActivityReader = Box::leak(Box::new(reader));
        let mut tokens = Tokens::default();
        tokens.refresh_with(move || reader);
        assert_eq!(wait(&mut tokens), [19_000_000, 817_000_000]);
        assert!(tokens.activity.as_ref().unwrap().complete);
        assert_eq!(fs::read_to_string(&history).unwrap(), saved);

        // The old totals stay on screen during a rescan.
        tokens.refresh_with(move || reader);
        assert_eq!(wait(&mut tokens), [817_000_000]);
    }

    #[test]
    fn logs_count_even_if_the_history_is_missing_or_damaged() {
        for damaged in [false, true] {
            let home = tempfile::tempdir().unwrap();
            let history = home.path().join("activity.json");
            if damaged {
                fs::write(&history, "{\"codex\":").unwrap();
            }
            rollout(home.path(), "rollout-a.jsonl", &Zoned::now(), 3_000);

            let reader = ActivityReader::new(home.path(), history.clone());
            let reader: &'static ActivityReader = Box::leak(Box::new(reader));
            let mut tokens = Tokens::default();
            tokens.refresh_with(move || reader);
            assert_eq!(wait(&mut tokens).last(), Some(&3_000));
            assert_eq!(history.exists(), damaged);
        }
    }
}
