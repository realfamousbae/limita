//! Activity per local day for each service, read from the CLIs' own session logs, and
//! the graph and summary the activity panel shows for a period. Port of
//! `ActivityReader.swift` and `ActivityGrid.swift`; the counting, layout and shading
//! rules are the same.
//!
//! - Claude Code: every assistant line in `~/.claude/projects/**/*.jsonl` carries the
//!   request's `usage` and model; user lines are your prompts. Resumed and forked
//!   sessions copy earlier lines into new files, so a request is counted once by
//!   `message.id` + `requestId` and a prompt once by its `uuid`, whatever file it is in.
//! - Codex: `token_count` events in `~/.codex/sessions/**/rollout-*.jsonl` carry the
//!   session's running total; a day gets the growth of that total during it. Codex
//!   includes cached reads and writes in input. Messages use legacy events or completed
//!   items, and the model comes from `turn_context`.
//!
//! Claude Code deletes old transcripts (30 days by default), so the days are kept in
//! `activity.json` and only ever raised, never lowered because their files are gone.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use std::time::SystemTime;

use chrono::{Datelike, Duration, NaiveDate, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::Service;
use crate::paths;
use crate::time::parse_flexible;

/// "2026-10-16" → that day.
pub type Days = BTreeMap<String, DayStats>;

/// Tokens by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TokenUsage {
    /// Input not served from the cache.
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
}

impl TokenUsage {
    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_write + self.cache_read
    }

    fn minus(&self, other: &TokenUsage) -> TokenUsage {
        TokenUsage {
            input: self.input.saturating_sub(other.input),
            output: self.output.saturating_sub(other.output),
            cache_write: self.cache_write.saturating_sub(other.cache_write),
            cache_read: self.cache_read.saturating_sub(other.cache_read),
        }
    }
}

/// What one service did on one local day. Stored in `activity.json`; the same format
/// on macOS.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, from = "StoredDay")]
pub struct DayStats {
    /// Everything the model processed: the four kinds added up.
    pub tokens: u64,
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    /// Your prompts plus the model's replies.
    pub messages: u64,
    /// Tokens by model id.
    pub models: BTreeMap<String, u64>,
    /// Messages by local hour, 0...23.
    pub hours: Vec<u64>,
}

impl Default for DayStats {
    fn default() -> Self {
        Self {
            tokens: 0,
            input: 0,
            output: 0,
            cache_write: 0,
            cache_read: 0,
            messages: 0,
            models: BTreeMap::new(),
            hours: vec![0; 24],
        }
    }
}

/// Days saved by 0.8.0 are a bare token count.
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredDay {
    Count(u64),
    Full(FullDay),
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct FullDay {
    tokens: u64,
    input: u64,
    output: u64,
    cache_write: u64,
    cache_read: u64,
    messages: u64,
    models: BTreeMap<String, u64>,
    hours: Vec<u64>,
}

impl From<StoredDay> for DayStats {
    fn from(stored: StoredDay) -> Self {
        match stored {
            StoredDay::Count(tokens) => DayStats { tokens, ..DayStats::default() },
            StoredDay::Full(day) => DayStats {
                tokens: day.tokens,
                input: day.input,
                output: day.output,
                cache_write: day.cache_write,
                cache_read: day.cache_read,
                messages: day.messages,
                models: day.models,
                hours: if day.hours.len() == 24 { day.hours } else { vec![0; 24] },
            },
        }
    }
}

impl DayStats {
    pub fn is_active(&self) -> bool {
        self.tokens > 0 || self.messages > 0
    }

    /// Saved days are only ever raised: each count keeps the larger value.
    pub fn merged(&self, other: &DayStats) -> DayStats {
        let mut models = self.models.clone();
        for (model, &tokens) in &other.models {
            let entry = models.entry(model.clone()).or_insert(0);
            *entry = (*entry).max(tokens);
        }
        DayStats {
            tokens: self.tokens.max(other.tokens),
            input: self.input.max(other.input),
            output: self.output.max(other.output),
            cache_write: self.cache_write.max(other.cache_write),
            cache_read: self.cache_read.max(other.cache_read),
            messages: self.messages.max(other.messages),
            models,
            hours: self.hours.iter().zip(&other.hours).map(|(a, b)| *a.max(b)).collect(),
        }
    }

    fn add(&mut self, event: &Event) {
        let tokens = event.usage.total();
        self.tokens += tokens;
        self.input += event.usage.input;
        self.output += event.usage.output;
        self.cache_write += event.usage.cache_write;
        self.cache_read += event.usage.cache_read;
        if event.is_message {
            self.messages += 1;
            self.hours[event.hour as usize] += 1;
        }
        if let (Some(model), true) = (&event.model, tokens > 0) {
            *self.models.entry(model.clone()).or_insert(0) += tokens;
        }
    }

    /// Adds another session's day.
    fn sum(&mut self, other: &DayStats) {
        self.tokens += other.tokens;
        self.input += other.input;
        self.output += other.output;
        self.cache_write += other.cache_write;
        self.cache_read += other.cache_read;
        self.messages += other.messages;
        for (model, tokens) in &other.models {
            *self.models.entry(model.clone()).or_insert(0) += tokens;
        }
        for (hour, count) in self.hours.iter_mut().zip(&other.hours) {
            *hour += count;
        }
    }
}

/// One counted thing in a log: a request's tokens, a message, or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    day: String,
    hour: u32,
    model: Option<String>,
    usage: TokenUsage,
    is_message: bool,
}

// MARK: - Reader

pub struct ActivityReader {
    claude_projects: PathBuf,
    codex_dirs: Vec<PathBuf>,
    history: PathBuf,
    cache: Mutex<Cache>,
}

#[derive(Default)]
struct Cache {
    claude: HashMap<PathBuf, Cached<HashMap<String, Event>>>,
    codex: HashMap<PathBuf, Cached<Days>>,
}

struct Cached<T> {
    size: u64,
    modified: Option<SystemTime>,
    value: T,
}

impl Default for ActivityReader {
    fn default() -> Self {
        Self::new(&paths::home(), paths::app_data().join("activity.json"))
    }
}

impl ActivityReader {
    pub fn new(home: &Path, history: PathBuf) -> Self {
        let codex = home.join(".codex");
        Self {
            claude_projects: home.join(".claude").join("projects"),
            codex_dirs: vec![codex.join("sessions"), codex.join("archived_sessions")],
            history,
            cache: Mutex::new(Cache::default()),
        }
    }

    /// Scans the logs of `services`, merges them into the saved history and returns it.
    /// Slow on first run (every log is parsed); unchanged files are not re-read later.
    pub fn read<Tz: TimeZone>(&self, services: &[Service], tz: &Tz) -> BTreeMap<Service, Days> {
        self.read_while(services, tz, &|| true).unwrap_or_default()
    }

    /// Stop reading when the dashboard closes. A cancelled pass must never commit a partial day.
    pub fn read_while<Tz: TimeZone>(&self, services: &[Service], tz: &Tz, active: &dyn Fn() -> bool) -> Option<BTreeMap<Service, Days>> {
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        // A hidden panel can reopen before the scanner reaches the merge.
        // Once interrupted, the same pass must never become publishable again.
        let interrupted = std::cell::Cell::new(false);
        let active = &|| {
            if interrupted.get() || !active() {
                interrupted.set(true);
                return false;
            }
            true
        };
        if !active() { return None; }
        let loaded = self.load_history();
        let mut history = loaded.clone().unwrap_or_default();
        for &service in services {
            self.scan_into(&mut history, &mut cache, service, None, tz, active);
        }
        if !active() { return None; }
        if loaded.as_ref().is_some_and(|old| *old != history) {
            self.save_history(&history);
        }
        Some(services
            .iter()
            .map(|&service| (service, history.get(service.id()).cloned().unwrap_or_default()))
            .collect())
    }

    /// The saved history of every service, without looking at the logs or changing the
    /// file. `None` when there is a file but it cannot be read.
    pub fn saved(&self) -> Option<BTreeMap<String, Days>> {
        self.load_history()
    }

    /// The saved history brought up to date from the logs, for a reader that does not own
    /// `activity.json` and must not write it. A service's days before its last saved one
    /// are complete, so only logs changed since that day began are read. `None` if
    /// `active` turned false.
    pub fn read_only<Tz: TimeZone>(&self, services: &[Service], tz: &Tz, active: &dyn Fn() -> bool) -> Option<BTreeMap<String, Days>> {
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        let mut history = self.load_history().unwrap_or_default();
        for &service in services {
            let since = history.get(service.id()).and_then(|days| days.keys().next_back()).and_then(|day| start_of_day(day, tz));
            self.scan_into(&mut history, &mut cache, service, since, tz, active);
        }
        active().then_some(history)
    }

    fn scan_into<Tz: TimeZone>(
        &self, history: &mut BTreeMap<String, Days>, cache: &mut Cache, service: Service,
        since: Option<SystemTime>, tz: &Tz, active: &dyn Fn() -> bool,
    ) {
        let scanned = match service {
            Service::Claude => scan_claude(cache, &self.claude_projects, since, tz, active),
            Service::Codex => scan_codex(cache, &self.codex_dirs, since, tz, active),
            // No local logs: DeepSeek is called by whatever tool holds the key.
            _ => return,
        };
        let saved = history.entry(service.id().to_string()).or_default();
        if service == Service::Codex {
            for (key, day) in &scanned {
                if let Some(old) = saved.get_mut(key) {
                    if day.tokens >= old.tokens && day.cache_write > old.cache_write {
                        old.input = day.input;
                        old.output = day.output;
                        old.cache_read = day.cache_read;
                        old.cache_write = day.cache_write;
                    }
                }
            }
        }
        merge(saved, &scanned);
    }

    fn load_history(&self) -> Option<BTreeMap<String, Days>> {
        match std::fs::read(&self.history) {
            Ok(data) => serde_json::from_slice(&data).ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(BTreeMap::new()),
            Err(_) => None,
        }
    }

    fn save_history(&self, history: &BTreeMap<String, Days>) {
        if let Some(parent) = self.history.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_vec(history) {
            let _ = crate::claude_cache::write_atomically(&self.history, &json);
        }
    }
}

pub fn merge(saved: &mut Days, scanned: &Days) {
    for (key, day) in scanned {
        let merged = saved.get(key).map_or_else(|| day.clone(), |old| old.merged(day));
        saved.insert(key.clone(), merged);
    }
}

fn day_and_hour<Tz: TimeZone>(timestamp: &str, tz: &Tz) -> Option<(String, u32)> {
    let local = parse_flexible(timestamp)?.with_timezone(tz);
    Some((local.date_naive().format("%Y-%m-%d").to_string(), local.hour()))
}

/// When a "2026-10-16" day begins. The hour is taken from the first one that exists, for
/// time zones that change the clock at midnight.
fn start_of_day<Tz: TimeZone>(day: &str, tz: &Tz) -> Option<SystemTime> {
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    (0..3).find_map(|hour| tz.from_local_datetime(&date.and_hms_opt(hour, 0, 0)?).earliest()).map(SystemTime::from)
}

// MARK: - Claude Code

fn scan_claude<Tz: TimeZone>(cache: &mut Cache, root: &Path, since: Option<SystemTime>, tz: &Tz, active: &dyn Fn() -> bool) -> Days {
    refresh(&mut cache.claude, jsonl_files(root, |_| true, since, active), active, |data| read_claude(data, tz, active));
    let mut events: HashMap<&str, &Event> = HashMap::new();
    for file in cache.claude.values() {
        for (id, event) in &file.value {
            events.entry(id.as_str()).or_insert(event);
        }
    }
    let mut days = Days::new();
    for event in events.into_values() {
        days.entry(event.day.clone()).or_default().add(event);
    }
    days
}

/// Events in one transcript: requests by `message.id` + `requestId`, prompts by `uuid`.
pub fn claude_events<Tz: TimeZone>(data: &[u8], tz: &Tz) -> HashMap<String, Event> {
    read_claude(data, tz, &|| true).unwrap_or_default()
}

fn read_claude<Tz: TimeZone>(data: impl BufRead, tz: &Tz, active: &dyn Fn() -> bool) -> io::Result<HashMap<String, Event>> {
    let mut events = HashMap::new();
    for_each_line(data, active, b"\"type\"", |object| {
        let kind = object["type"].as_str();
        if kind != Some("assistant") && kind != Some("user") {
            return;
        }
        let message = &object["message"];
        if !message.is_object() {
            return;
        }
        let Some((day, hour)) = object["timestamp"].as_str().and_then(|t| day_and_hour(t, tz)) else { return };
        if kind == Some("assistant") {
            let usage = &message["usage"];
            if !usage.is_object() {
                return;
            }
            let count = |key: &str| usage[key].as_u64().unwrap_or(0);
            let usage = TokenUsage {
                input: count("input_tokens"),
                output: count("output_tokens"),
                cache_write: count("cache_creation_input_tokens"),
                cache_read: count("cache_read_input_tokens"),
            };
            let model = message["model"].as_str().filter(|m| !m.starts_with('<')).map(String::from);
            let request = object["requestId"].as_str().or(object["uuid"].as_str()).unwrap_or("");
            let id = format!("a|{}|{}", message["id"].as_str().unwrap_or(""), request);
            events.insert(id, Event { day, hour, model, usage, is_message: true });
        } else if is_prompt(object, message) {
            if let Some(uuid) = object["uuid"].as_str() {
                let event = Event { day, hour, model: None, usage: TokenUsage::default(), is_message: true };
                events.insert(format!("u|{uuid}"), event);
            }
        }
    })?;
    Ok(events)
}

/// A line you typed: not a tool result, not a subagent's prompt, not command output.
fn is_prompt(object: &Value, message: &Value) -> bool {
    if object["isMeta"].as_bool() == Some(true) || object["isSidechain"].as_bool() == Some(true) {
        return false;
    }
    match &message["content"] {
        Value::String(text) => !text.starts_with("<local-command-"),
        Value::Array(parts) => {
            parts.iter().any(|p| p["type"].as_str() == Some("text"))
                && !parts.iter().any(|p| p["type"].as_str() == Some("tool_result"))
        }
        _ => false,
    }
}

// MARK: - Codex

fn scan_codex<Tz: TimeZone>(cache: &mut Cache, dirs: &[PathBuf], since: Option<SystemTime>, tz: &Tz, active: &dyn Fn() -> bool) -> Days {
    let files = dirs
        .iter()
        .flat_map(|dir| {
            jsonl_files(dir, |path| path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-")), since, active)
        })
        .collect();
    refresh(&mut cache.codex, files, active, |data| read_codex(data, tz, active));
    let mut days = Days::new();
    for file in cache.codex.values() {
        for (key, day) in &file.value {
            days.entry(key.clone()).or_default().sum(day);
        }
    }
    days
}

/// One rollout is one session. Tokens are the growth of its running total by the day
/// of each `token_count` event; repeated events with the same total add nothing.
pub fn codex_days<Tz: TimeZone>(data: &[u8], tz: &Tz) -> Days {
    read_codex(data, tz, &|| true).unwrap_or_default()
}

fn message_key(role: &str, text: &str) -> [u8; 32] {
    Sha256::new().chain_update(role.as_bytes()).chain_update(text.as_bytes()).finalize().into()
}

fn read_codex<Tz: TimeZone>(data: impl BufRead, tz: &Tz, active: &dyn Fn() -> bool) -> io::Result<Days> {
    let mut days = Days::new();
    let mut previous = TokenUsage::default();
    let mut model: Option<String> = None;
    let mut modern_counts: HashMap<[u8; 32], usize> = HashMap::new();
    let mut legacy_messages: Vec<(Event, Option<[u8; 32]>)> = Vec::new();
    let mut item_ids = std::collections::HashSet::new();
    for_each_line(data, active, b"\"payload\"", |object| {
        let payload = &object["payload"];
        match object["type"].as_str() {
            Some("turn_context") => {
                if let Some(name) = payload["model"].as_str() {
                    model = Some(name.to_string());
                }
                return;
            }
            Some("event_msg") => {}
            _ => return,
        }
        let Some((day, hour)) = object["timestamp"].as_str().and_then(|t| day_and_hour(t, tz)) else { return };
        let mut event = Event { day, hour, model: model.clone(), usage: TokenUsage::default(), is_message: false };
        match payload["type"].as_str() {
            Some(kind @ ("user_message" | "agent_message")) => {
                event.is_message = true;
                let role = if kind == "user_message" { "user" } else { "agent" };
                let key = payload["message"].as_str().map(|text| message_key(role, text));
                legacy_messages.push((event, key));
                return;
            }
            Some("item_completed") => {
                let item = &payload["item"];
                let role = match item["type"].as_str() {
                    Some("UserMessage") => "user",
                    Some("AgentMessage") => "agent",
                    _ => return,
                };
                if let Some(id) = item["id"].as_str() {
                    if !item_ids.insert(id.to_string()) { return; }
                }
                event.is_message = true;
                let text: String = item["content"].as_array().into_iter().flatten()
                    .filter_map(|part| part["text"].as_str()).collect();
                let key = (!text.is_empty()).then(|| message_key(role, &text));
                days.entry(event.day.clone()).or_default().add(&event);
                if let Some(key) = key { *modern_counts.entry(key).or_default() += 1; }
                return;
            }
            Some("token_count") => {
                let usage = &payload["info"]["total_token_usage"];
                if !usage.is_object() {
                    return;
                }
                let count = |key: &str| usage[key].as_u64().unwrap_or(0);
                let cached = count("cached_input_tokens");
                let written = count("cache_write_input_tokens");
                let total = TokenUsage {
                    input: count("input_tokens").saturating_sub(cached).saturating_sub(written),
                    output: count("output_tokens"),
                    cache_write: written,
                    cache_read: cached,
                };
                // A smaller total means the count started over.
                event.usage = if total.total() >= previous.total() { total.minus(&previous) } else { total };
                previous = total;
                if event.usage.total() == 0 {
                    return;
                }
            }
            _ => return,
        }
        days.entry(event.day.clone()).or_default().add(&event);
    })?;
    // Match old and new representations one occurrence at a time.
    for (event, key) in legacy_messages {
        let duplicate = key.and_then(|key| modern_counts.get_mut(&key))
            .is_some_and(|count| { if *count > 0 { *count -= 1; true } else { false } });
        if !duplicate { days.entry(event.day.clone()).or_default().add(&event); }
    }
    Ok(days)
}

// MARK: - Files

struct FileInfo {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

fn jsonl_files(root: &Path, include: impl Fn(&Path) -> bool + Copy, since: Option<SystemTime>, active: &dyn Fn() -> bool) -> Vec<FileInfo> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if !active() { break; }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if !active() { break; }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() && path.extension().is_some_and(|e| e == "jsonl") && include(&path) {
                let modified = meta.modified().ok();
                if since.zip(modified).is_some_and(|(since, modified)| modified < since) { continue; }
                files.push(FileInfo { path, size: meta.len(), modified });
            }
        }
    }
    files
}

/// Keeps cached results of unchanged files, parses the rest and forgets deleted ones.
fn refresh<T>(cache: &mut HashMap<PathBuf, Cached<T>>, files: Vec<FileInfo>, active: &dyn Fn() -> bool, parse: impl Fn(BufReader<std::fs::File>) -> io::Result<T>) {
    let mut next = HashMap::with_capacity(files.len());
    for file in files {
        if !active() { break; }
        match cache.remove(&file.path) {
            Some(cached) if cached.size == file.size && cached.modified == file.modified => {
                next.insert(file.path, cached);
            }
            _ => {
                if let Ok(value) = std::fs::File::open(&file.path).and_then(|f| parse(BufReader::with_capacity(64 * 1024, f))) {
                    next.insert(file.path, Cached { size: file.size, modified: file.modified, value });
                }
            }
        }
    }
    if active() {
        *cache = next;
    } else {
        // Keep unvisited entries for the next presentation.
        cache.extend(next);
    }
}

/// Calls `body` with each JSON object line that contains `needle`; the check skips
/// most lines without parsing them.
// Multi-megabyte images can occur in a transcript. Skip oversized records through the
// next newline without allocating a line-sized buffer or losing the next valid event.
const MAX_RECORD: usize = 8 * 1024 * 1024;

fn for_each_line(mut data: impl BufRead, active: &dyn Fn() -> bool, needle: &[u8], mut body: impl FnMut(&Value)) -> io::Result<()> {
    use std::io::Read;
    let mut line = Vec::new();
    let mut until_check = 0usize;
    loop {
        if until_check == 0 {
            if !active() { return Err(io::ErrorKind::Interrupted.into()); }
            until_check = 256 * 1024;
        }
        line.clear();
        let n = (&mut data).take(MAX_RECORD as u64 + 1).read_until(b'\n', &mut line)?;
        if n == 0 { break; }
        until_check = until_check.saturating_sub(n);
        if n > MAX_RECORD {
            if line.last() != Some(&b'\n') {
                while active() {
                    let bytes = data.fill_buf()?;
                    if bytes.is_empty() { break; }
                    let end = bytes.iter().position(|b| *b == b'\n');
                    let consumed = end.map_or(bytes.len(), |i| i + 1);
                    data.consume(consumed);
                    if end.is_some() { break; }
                }
            }
            continue;
        }
        if line.windows(needle.len()).any(|w| w == needle) {
            if let Ok(object) = serde_json::from_slice::<Value>(&line) { body(&object); }
        }
    }
    Ok(())
}

// MARK: - Graph

/// What the activity panel shows: the last week, the last month, or everything saved
/// up to half a year.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Week,
    Month,
    #[default]
    All,
}

impl Period {
    pub fn from_id(id: &str) -> Option<Period> {
        match id {
            "week" => Some(Period::Week),
            "month" => Some(Period::Month),
            "all" => Some(Period::All),
            _ => None,
        }
    }
}

pub const MAX_WEEKS: usize = 26;
/// Enough weeks to fill a column, however short the history.
pub const MIN_WEEKS: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// The last 7 days in one row.
    Row,
    /// The last 5 weeks, a row per week from Monday.
    Calendar,
    /// A column per week, Monday on top.
    Weeks,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDay {
    pub key: String,
    /// 0 for no activity, 1...4 for the four shades.
    pub level: u8,
    /// "SUN, OCT 18, 2026", shown under the graph while the day is hovered.
    pub label: String,
    /// The chip over a hovered day: tokens or spending.
    pub chip: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tile {
    pub label: String,
    pub value: String,
}

/// One service's graph and summary for a period. Port of `ActivityGrid.swift`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityGrid {
    pub id: Service,
    pub layout: Layout,
    /// `cells[row][column]`; `None` after today.
    pub cells: Vec<Vec<Option<ActivityDay>>>,
    /// Over each column: weekday names, or the month where a week starts one.
    pub column_labels: Vec<Option<String>>,
    /// Left of each row: Mon, Wed and Fri in the weeks layout.
    pub row_labels: Vec<Option<String>>,
    /// Three to a row: the totals, then tokens by kind.
    pub summary: Vec<Tile>,
    /// Shown instead of the graph, for a service without local logs.
    pub message: Option<String>,
}

/// The column of a service without local logs to count tokens in (DeepSeek); its
/// spending is in the dashboard column above.
pub fn no_activity(service: Service) -> ActivityGrid {
    ActivityGrid {
        id: service,
        layout: Layout::Row,
        cells: Vec::new(),
        column_labels: Vec::new(),
        row_labels: Vec::new(),
        summary: Vec::new(),
        message: Some(format!("No local activity for {}", service.display_name())),
    }
}

pub fn grid(service: Service, days: &Days, period: Period, today: NaiveDate) -> ActivityGrid {
    grid_with_weeks(service, days, period, today, None)
}

pub fn grid_with_weeks(service: Service, days: &Days, period: Period, today: NaiveDate, visible_weeks: Option<usize>) -> ActivityGrid {
    let first = days.iter().filter(|(_, day)| day.is_active())
        .find_map(|(key, _)| NaiveDate::parse_from_str(key, "%Y-%m-%d").ok());
    let mut grid = calendar_grid(service, period, today, visible_weeks, first);
    let shown_days: Vec<&DayStats> = grid.cells.iter().flatten().flatten()
        .filter_map(|day| days.get(&day.key)).collect();
    let active: Vec<u64> = shown_days.iter().map(|day| day.tokens).filter(|&tokens| tokens > 0).collect();
    for day in grid.cells.iter_mut().flatten().flatten() {
        let tokens = days.get(&day.key).map_or(0, |stats| stats.tokens);
        day.level = level(tokens, &active);
        day.chip = grouped(tokens);
    }
    grid.summary = summary(&shown_days);
    grid
}

pub fn spending_grid(
    service: Service, history: Option<&crate::providers::SpendHistory>, period: Period,
    today: NaiveDate, visible_weeks: Option<usize>,
) -> ActivityGrid {
    let Some(history) = history else { return calendar_grid(service, period, today, visible_weeks, None) };
    let money = |value| crate::view::format_spend(value, &history.currency);
    amounts_grid(service, &history.days, "TOTAL SPENT", &money, period, today, visible_weeks)
}

/// The same graph counted in tokens; `None` when the provider does not report them.
pub fn token_grid(
    service: Service, history: Option<&crate::providers::SpendHistory>, period: Period,
    today: NaiveDate, visible_weeks: Option<usize>,
) -> Option<ActivityGrid> {
    let tokens = history?.tokens.as_ref().filter(|days| !days.is_empty())?;
    let count = |value: f64| grouped(value.round() as u64);
    Some(amounts_grid(service, tokens, "TOTAL TOKENS", &count, period, today, visible_weeks))
}

type Amounts = BTreeMap<String, BTreeMap<String, f64>>;

fn amounts_grid(
    service: Service, days: &Amounts, total_label: &str, format: &dyn Fn(f64) -> String,
    period: Period, today: NaiveDate, visible_weeks: Option<usize>,
) -> ActivityGrid {
    let totals: BTreeMap<_, f64> = days.iter()
        .map(|(key, amounts)| (key.as_str(), amounts.values().sum())).collect();
    let first = totals.iter()
        .find(|(_, total)| **total != 0.0)
        .and_then(|(key, _)| NaiveDate::parse_from_str(key, "%Y-%m-%d").ok());
    let mut grid = calendar_grid(service, period, today, visible_weeks, first);
    let active: Vec<f64> = grid.cells.iter().flatten().flatten()
        .filter_map(|day| totals.get(day.key.as_str()).copied()).filter(|amount| *amount > 0.0).collect();
    for day in grid.cells.iter_mut().flatten().flatten() {
        let amount = totals.get(day.key.as_str()).copied();
        day.level = level(amount.unwrap_or(0.0), &active);
        day.chip = amount.map_or_else(|| "No data".into(), format);
    }
    grid.summary = amounts_summary(&grid, days, &totals, active.len(), total_label, format);
    grid
}

fn amounts_summary(
    grid: &ActivityGrid, days: &Amounts, totals: &BTreeMap<&str, f64>, active_days: usize,
    total_label: &str, format: &dyn Fn(f64) -> String,
) -> Vec<Tile> {
    let reported: Vec<_> = grid.cells.iter().flatten().flatten().filter_map(|day| {
        Some((day, *totals.get(day.key.as_str())?))
    }).collect();
    let total: f64 = reported.iter().map(|(_, value)| value).sum();
    let mut models: BTreeMap<&str, f64> = BTreeMap::new();
    for (day, _) in &reported {
        for (model, amount) in &days[&day.key] {
            if !model.is_empty() && model != "Other" {
                *models.entry(model).or_default() += amount;
            }
        }
    }
    let top = models.into_iter().filter(|(_, value)| *value > 0.0)
        .max_by(|(left_model, left), (right_model, right)| left.total_cmp(right).then_with(|| right_model.cmp(left_model)))
        .map(|(model, _)| model);
    let peak = reported.iter().filter(|(_, value)| *value > 0.0)
        .max_by(|(left_day, left), (right_day, right)| left.total_cmp(right).then_with(|| right_day.key.cmp(&left_day.key)))
        .and_then(|(day, _)| NaiveDate::parse_from_str(&day.key, "%Y-%m-%d").ok())
        .map(|date| date.format("%b %-d").to_string());
    let amount = |value| if reported.is_empty() { "—".into() } else { format(value) };
    [
        (total_label, amount(total)),
        ("TOP MODEL", top.unwrap_or("—").into()),
        ("PEAK DAY", peak.unwrap_or_else(|| "—".into())),
        ("AVG / REPORTED DAY", amount(total / reported.len().max(1) as f64)),
        ("ACTIVE DAYS", grouped(active_days as u64)),
        ("REPORTED DAYS", grouped(reported.len() as u64)),
    ].into_iter().map(|(label, value)| Tile { label: label.into(), value }).collect()
}

fn calendar_grid(
    service: Service, period: Period, today: NaiveDate, visible_weeks: Option<usize>, first: Option<NaiveDate>,
) -> ActivityGrid {
    let this_monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let past = |date: NaiveDate| (date <= today).then_some(date);
    let (layout, dates): (Layout, Vec<Vec<Option<NaiveDate>>>) = match period {
        Period::Week => (Layout::Row, vec![(0..7).map(|d| Some(today - Duration::days(6 - d))).collect()]),
        Period::Month => (
            Layout::Calendar,
            (0..5)
                .map(|week| (0..7).map(|d| past(this_monday + Duration::days((week - 4) * 7 + d))).collect())
                .collect(),
        ),
        Period::All => {
            let span = (this_monday - first.unwrap_or(today)).num_days().max(0) as usize;
            let weeks = visible_weeks.map(|n| n.clamp(1, 520))
                .unwrap_or_else(|| (span.div_ceil(7) + 1).clamp(MIN_WEEKS, MAX_WEEKS)) as i64;
            let dates = (0..7)
                .map(|d| (0..weeks).map(|week| past(this_monday + Duration::days((week - weeks + 1) * 7 + d))).collect())
                .collect();
            (Layout::Weeks, dates)
        }
    };

    let cells = dates.iter().map(|row| row.iter().map(|date| {
        date.map(|date| ActivityDay {
            key: date.format("%Y-%m-%d").to_string(),
            level: 0,
            label: date.format("%a, %b %-d, %Y").to_string().to_uppercase(),
            chip: String::new(),
        })
    }).collect()).collect();

    let (column_labels, row_labels) = match layout {
        Layout::Row => (dates[0].iter().map(|d| d.map(|d| d.format("%a %-d").to_string())).collect(), vec![None]),
        Layout::Calendar => (
            ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(|d| Some(d.to_string())).to_vec(),
            vec![None; 5],
        ),
        Layout::Weeks => {
            let mondays: Vec<NaiveDate> = dates[0].iter().map(|d| d.expect("Mondays are past days")).collect();
            let rows = ["Mon", "", "Wed", "", "Fri", "", ""];
            (month_labels(&mondays), rows.map(|r| (!r.is_empty()).then(|| r.to_string())).to_vec())
        }
    };

    ActivityGrid { id: service, layout, cells, column_labels, row_labels, summary: Vec::new(), message: None }
}

/// A day's shade is its rank among active days, split into quarters.
/// The busiest day always gets the strongest shade, and one huge day does not wash out
/// the rest. The same rule as `ActivityGrid.swift` on macOS.
pub fn level<T: PartialOrd + Copy + Default>(amount: T, active: &[T]) -> u8 {
    if amount <= T::default() || active.is_empty() {
        return 0;
    }
    let at_most = active.iter().filter(|&&value| value <= amount).count();
    ((4 * at_most).div_ceil(active.len())).max(1) as u8
}

/// The month over the first week that starts in it. The first label is left out when
/// the next is too close for both to fit.
fn month_labels(mondays: &[NaiveDate]) -> Vec<Option<String>> {
    let mut labels = vec![None; mondays.len()];
    let mut placed = Vec::new();
    let mut previous = None;
    for (index, monday) in mondays.iter().enumerate() {
        if previous != Some(monday.month()) {
            labels[index] = Some(monday.format("%b").to_string());
            placed.push(index);
        }
        previous = Some(monday.month());
    }
    if placed.len() > 1 && placed[1] - placed[0] < 3 {
        labels[placed[0]] = None;
    }
    labels
}

fn summary(days: &[&DayStats]) -> Vec<Tile> {
    let sum = |f: fn(&DayStats) -> u64| days.iter().map(|d| f(d)).sum::<u64>();
    let mut models: BTreeMap<&str, u64> = BTreeMap::new();
    let mut hours = [0u64; 24];
    for day in days {
        for (model, tokens) in &day.models {
            *models.entry(model).or_insert(0) += tokens;
        }
        for (hour, count) in hours.iter_mut().zip(&day.hours) {
            *hour += count;
        }
    }
    // The most tokens; on a tie, the first id.
    let favorite = models.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(id, _)| model_name(id));
    let busiest = *hours.iter().max().unwrap_or(&0);
    let peak = (busiest > 0).then(|| format!("{:02}:00", hours.iter().position(|&h| h == busiest).unwrap_or(0)));
    let tile = |label: &str, value: String| Tile { label: label.into(), value };
    vec![
        tile("TOTAL TOKENS", grouped(sum(|d| d.tokens))),
        tile("FAVORITE MODEL", favorite.unwrap_or_else(|| "—".into())),
        tile("PEAK HOUR", peak.unwrap_or_else(|| "—".into())),
        tile("INPUT", grouped(sum(|d| d.input))),
        tile("OUTPUT", grouped(sum(|d| d.output))),
        tile("CACHE READ", grouped(sum(|d| d.cache_read))),
    ]
}

/// "claude-opus-5-5" → "Opus 5.5", "claude-3-5-haiku-20241022" → "Haiku 3.5",
/// "gpt-6-sol" → "Sol 6", "gpt-5.1-codex-max" → "Codex Max 5.1", "gpt-5.5" → "GPT 5.5";
/// other ids as they are.
pub fn model_name(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("gpt-") {
        return gpt_model_name(rest).unwrap_or_else(|| id.to_string());
    }
    let Some(rest) = id.strip_prefix("claude-") else { return id.to_string() };
    let parts: Vec<&str> = rest
        .split('-')
        .filter(|p| !(p.len() == 8 && p.chars().all(|c| c.is_ascii_digit())))
        .collect();
    let Some(family) = parts.iter().find(|p| p.chars().next().is_some_and(|c| c.is_alphabetic())) else {
        return id.to_string();
    };
    let version: Vec<&str> = parts.iter().copied().filter(|p| p.chars().all(|c| c.is_ascii_digit())).collect();
    let mut name: String = family[..1].to_uppercase() + &family[1..];
    if !version.is_empty() {
        name += &format!(" {}", version.join("."));
    }
    name
}

/// One version, then words, in any order: "6-sol", "5.5-codex". Anything else, e.g.
/// "4o-2024-08-06", is `None`.
fn gpt_model_name(rest: &str) -> Option<String> {
    let parts: Vec<&str> = rest.split('-').collect();
    let is_version =
        |p: &&str| p.starts_with(|c: char| c.is_ascii_digit()) && p.chars().all(|c| c.is_ascii_digit() || c == '.');
    let versions: Vec<&str> = parts.iter().copied().filter(is_version).collect();
    let words: Vec<&str> =
        parts.iter().copied().filter(|p| !p.is_empty() && p.chars().all(|c| c.is_alphabetic())).collect();
    if versions.len() != 1 || versions.len() + words.len() != parts.len() {
        return None;
    }
    let name = if words.is_empty() {
        "GPT".to_string()
    } else {
        words.iter().map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
    };
    Some(format!("{name} {}", versions[0]))
}

/// "3,685".
pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn moscow() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    /// A Monday.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 19).unwrap()
    }

    fn day(tokens: u64) -> DayStats {
        DayStats { tokens, ..DayStats::default() }
    }

    fn keys(row: &[Option<ActivityDay>]) -> Vec<Option<&str>> {
        row.iter().map(|d| d.as_ref().map(|d| d.key.as_str())).collect()
    }

    #[test]
    fn levels_split_active_days_into_quarters() {
        let active = [10, 20, 30, 40];
        assert_eq!(active.map(|v| level(v, &active)), [1, 2, 3, 4]);
        assert_eq!(level(0, &active), 0);
        assert_eq!(level(5, &[5]), 4, "the busiest day is always the darkest");
        assert_eq!([1, 1_000_000].map(|v| level(v, &[1, 1_000_000])), [2, 4]);
    }

    #[test]
    fn week_is_the_last_seven_days_in_a_row() {
        let days: Days = [("2026-10-13".to_string(), day(5))].into();
        let grid = grid(Service::Claude, &days, Period::Week, today());
        assert_eq!(grid.layout, Layout::Row);
        assert_eq!(
            keys(&grid.cells[0]),
            ["2026-10-13", "2026-10-14", "2026-10-15", "2026-10-16", "2026-10-17", "2026-10-18", "2026-10-19"].map(Some)
        );
        assert_eq!(grid.column_labels[0].as_deref(), Some("Tue 13"));
        assert_eq!(grid.cells[0][0].as_ref().unwrap().level, 4);
        assert_eq!(grid.cells[0][6].as_ref().unwrap().label, "MON, OCT 19, 2026");
    }

    #[test]
    fn month_is_five_calendar_weeks_from_monday() {
        let grid = grid(Service::Claude, &Days::new(), Period::Month, today());
        assert_eq!(grid.layout, Layout::Calendar);
        assert_eq!(grid.cells.len(), 5);
        assert_eq!(grid.cells[0][0].as_ref().unwrap().key, "2026-09-21");
        let last = grid.cells.last().unwrap();
        assert_eq!(last[0].as_ref().unwrap().key, "2026-10-19");
        assert!(last[1].is_none());
        assert_eq!(grid.column_labels[0].as_deref(), Some("Mon"));
    }

    #[test]
    fn all_starts_at_the_first_saved_week_within_half_a_year() {
        let recent = grid(Service::Claude, &[("2026-10-16".to_string(), day(1))].into(), Period::All, today());
        assert_eq!(recent.layout, Layout::Weeks);
        assert_eq!(recent.cells.len(), 7);
        assert_eq!(recent.cells[0].len(), MIN_WEEKS);
        assert_eq!(recent.cells[0][0].as_ref().unwrap().key, "2026-06-22");
        assert_eq!(recent.row_labels[0].as_deref(), Some("Mon"));
        assert!(recent.row_labels[1].is_none());
        assert_eq!(recent.cells[0].last().unwrap().as_ref().unwrap().key, "2026-10-19");
        assert!(recent.cells[1].last().unwrap().is_none());

        let five_months = grid(Service::Claude, &[("2026-05-20".to_string(), day(1))].into(), Period::All, today());
        assert_eq!(five_months.cells[0].len(), 23);
        assert_eq!(five_months.cells[0][0].as_ref().unwrap().key, "2026-05-18");

        let old = grid(Service::Claude, &[("2025-01-01".to_string(), day(1))].into(), Period::All, today());
        assert_eq!(old.cells[0].len(), MAX_WEEKS);
        assert_eq!(old.summary[0].value, "0", "days before the first week are not counted");
    }

    #[test]
    fn all_uses_visible_week_count() {
        let days: Days = [("2026-08-31".into(), day(12)), ("2026-10-19".into(), day(7))].into();
        let narrow = grid_with_weeks(Service::Claude, &days, Period::All, today(), Some(4));
        let wide = grid_with_weeks(Service::Claude, &days, Period::All, today(), Some(12));
        assert_eq!((narrow.cells[0].len(), wide.cells[0].len()), (4, 12));
        assert_eq!(narrow.cells[0].last().unwrap().as_ref().unwrap().key, "2026-10-19");
        assert_eq!(wide.cells[0].last().unwrap().as_ref().unwrap().key, "2026-10-19");
        assert_eq!(narrow.summary[0].value, "7");
        assert_eq!(wide.summary[0].value, "19");
    }

    #[test]
    fn spending_shares_calendar_layout_and_summarizes_visible_dates() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let mut history = crate::providers::SpendHistory::new("USD");
        history.add("2026-11-01", "outside", 100.0);
        history.add("2026-11-23", "glm", 2.0);
        history.days.insert("2026-11-24".into(), BTreeMap::new());
        history.add("2026-11-25", "qwen", 4.0);
        history.add("2026-11-25", "Other", 2.0);

        let activity = grid_with_weeks(Service::Codex, &Days::new(), Period::All, date, Some(2));
        let spending = spending_grid(Service::OpenCodeApi, Some(&history), Period::All, date, Some(2));
        assert_eq!(spending.cells.iter().map(|row| keys(row)).collect::<Vec<_>>(),
                   activity.cells.iter().map(|row| keys(row)).collect::<Vec<_>>());
        assert_eq!(spending.column_labels, activity.column_labels);
        assert_eq!(spending.row_labels, activity.row_labels);

        let day = |key: &str| spending.cells.iter().flatten().flatten().find(|day| day.key == key).unwrap();
        assert_eq!(day("2026-11-23").level, 2);
        assert_eq!(day("2026-11-25").level, 4);
        assert_eq!(day("2026-11-24").chip, "$0.00");
        assert_eq!(day("2026-11-26").chip, "No data");
        let values: Vec<_> = spending.summary.iter().map(|tile| tile.value.as_str()).collect();
        assert_eq!(values, ["$8.00", "qwen", "Nov 25", "$2.67", "2", "3"]);

        assert!(token_grid(Service::OpenCodeApi, Some(&history), Period::All, date, Some(2)).is_none());
        history.add_tokens("2026-11-23", "glm", 3000.0);
        history.add_tokens("2026-11-25", "qwen", 1000.0);
        let tokens = token_grid(Service::OpenCodeApi, Some(&history), Period::All, date, Some(2)).unwrap();
        let day = |key: &str| tokens.cells.iter().flatten().flatten().find(|day| day.key == key).unwrap();
        assert_eq!((day("2026-11-23").level, day("2026-11-23").chip.as_str()), (4, "3,000"));
        assert_eq!(day("2026-11-24").chip, "No data", "spending is known, tokens are not");
        assert_eq!(tokens.summary[0].label, "TOTAL TOKENS");
        let values: Vec<_> = tokens.summary.iter().map(|tile| tile.value.as_str()).collect();
        assert_eq!(values, ["4,000", "glm", "Nov 23", "2,000", "2", "2"]);
    }

    #[test]
    fn summary_counts_the_period() {
        let mut sunday = DayStats { tokens: 300, input: 10, output: 40, cache_write: 50, cache_read: 200, messages: 4, ..DayStats::default() };
        sunday.models = [("claude-opus-5-5".to_string(), 250), ("claude-sonnet-5-5".to_string(), 50)].into();
        sunday.hours[15] = 4;
        sunday.hours[9] = 1;
        let mut saturday = DayStats { tokens: 100, cache_read: 100, messages: 2, ..DayStats::default() };
        saturday.models = [("claude-sonnet-5-5".to_string(), 100)].into();
        saturday.hours[9] = 2;
        let days: Days =
            [("2026-10-17".to_string(), saturday), ("2026-10-18".to_string(), sunday), ("2026-09-01".to_string(), day(999))].into();
        let summary = grid(Service::Claude, &days, Period::Week, today()).summary;
        let values: Vec<(&str, &str)> = summary.iter().map(|t| (t.label.as_str(), t.value.as_str())).collect();
        assert_eq!(
            values,
            [
                ("TOTAL TOKENS", "400"),
                ("FAVORITE MODEL", "Opus 5.5"),
                ("PEAK HOUR", "15:00"),
                ("INPUT", "10"),
                ("OUTPUT", "40"),
                ("CACHE READ", "300"),
            ]
        );
    }

    #[test]
    fn model_names() {
        assert_eq!(model_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_name("claude-3-5-haiku-20241022"), "Haiku 3.5");
        assert_eq!(model_name("claude-sonnet-4-20250514"), "Sonnet 4");
        assert_eq!(model_name("gpt-6-sol"), "Sol 6");
        assert_eq!(model_name("gpt-5.5-codex"), "Codex 5.5");
        assert_eq!(model_name("gpt-5.1-codex-max"), "Codex Max 5.1");
        assert_eq!(model_name("gpt-5.5"), "GPT 5.5");
        assert_eq!(model_name("gpt-4o-2024-08-06"), "gpt-4o-2024-08-06");
        assert_eq!(model_name("o3"), "o3");
    }

    #[test]
    fn token_formats() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(300), "300");
        assert_eq!(grouped(12_340), "12,340");
        assert_eq!(grouped(12_345_678), "12,345,678");
        assert_eq!(grouped(3685), "3,685");
    }

    #[test]
    fn day_stats_read_the_old_format_and_merge_upwards() {
        let old: Days = serde_json::from_str(r#"{"2026-10-16":42}"#).unwrap();
        assert_eq!(old["2026-10-16"], day(42));
        let saved = DayStats { tokens: 10, cache_read: 10, hours: { let mut h = vec![0; 24]; h[3] = 5; h }, ..DayStats::default() };
        let scanned = DayStats { tokens: 8, input: 8, messages: 2, hours: { let mut h = vec![0; 24]; h[3] = 1; h }, ..DayStats::default() };
        let merged = saved.merged(&scanned);
        assert_eq!((merged.tokens, merged.input, merged.cache_read, merged.messages, merged.hours[3]), (10, 8, 10, 2, 5));
        let json = serde_json::to_string(&merged).unwrap();
        assert!(json.contains(r#""cacheRead":10"#), "same keys as macOS: {json}");
    }

    fn reply(id: &str, time: &str, input: u64) -> String {
        format!(
            r#"{{"type":"assistant","sessionId":"s1","requestId":"r{id}","timestamp":"{time}","message":{{"id":"m{id}","model":"claude-opus-5-5","usage":{{"input_tokens":{input},"output_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":3}}}}}}"#
        )
    }

    #[test]
    fn claude_requests_and_prompts_count_once_across_files() {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join(".claude/projects/-p");
        std::fs::create_dir_all(&project).unwrap();
        let prompt = r#"{"type":"user","sessionId":"s1","uuid":"u1","timestamp":"2026-10-16T09:59:00Z","message":{"role":"user","content":"hi"}}"#.to_string();
        let tool_result = r#"{"type":"user","sessionId":"s1","uuid":"u2","timestamp":"2026-10-16T10:00:30Z","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}"#.to_string();
        let original = [prompt.clone(), reply("1", "2026-10-16T10:00:00.000Z", 10), tool_result, reply("2", "2026-10-16T23:30:00Z", 20)];
        std::fs::write(project.join("a.jsonl"), original.join("\n")).unwrap();
        // A resumed session repeats the prompt and request 1, then adds request 3.
        let resumed = [prompt, reply("1", "2026-10-16T10:00:00.000Z", 10), reply("3", "2026-10-17T09:00:00Z", 30)];
        std::fs::write(project.join("b.jsonl"), resumed.join("\n")).unwrap();

        let history = home.path().join("activity.json");
        let reader = ActivityReader::new(home.path(), history.clone());
        let days = &reader.read(&[Service::Claude], &moscow())[&Service::Claude];
        // 23:30 UTC is already the 17th in Moscow.
        let tokens: Vec<(&str, u64)> = days.iter().map(|(k, d)| (k.as_str(), d.tokens)).collect();
        assert_eq!(tokens, [("2026-10-16", 16), ("2026-10-17", 62)]);
        assert_eq!(days["2026-10-16"].messages, 2, "the prompt and one reply; tool results are not prompts");
        assert_eq!((days["2026-10-16"].hours[12], days["2026-10-16"].hours[13]), (1, 1));
        let next = &days["2026-10-17"];
        assert_eq!(next.models, [("claude-opus-5-5".to_string(), 62)].into());
        assert_eq!((next.input, next.output, next.cache_write, next.cache_read), (50, 2, 4, 6));

        std::fs::remove_file(project.join("a.jsonl")).unwrap();
        let fresh = ActivityReader::new(home.path(), history);
        let again = &fresh.read(&[Service::Claude], &moscow())[&Service::Claude];
        assert_eq!(again["2026-10-16"].tokens, 16, "deleted transcripts do not lower saved days");
    }

    #[test]
    fn codex_counts_growth_messages_and_model() {
        // Input 100 of which 30 cached, output 20 at first; 200 / 80 cached / 50 later.
        let event = |time: &str, input: u64, cached: u64, output: u64| {
            format!(
                r#"{{"timestamp":"{time}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output},"total_tokens":{}}}}}}}}}"#,
                input + output
            )
        };
        let log = [
            r#"{"timestamp":"2026-10-16T09:00:01Z","type":"turn_context","payload":{"model":"gpt-5.5-codex"}}"#.to_string(),
            r#"{"timestamp":"2026-10-16T09:59:00Z","type":"event_msg","payload":{"type":"user_message","message":"hi"}}"#.into(),
            event("2026-10-16T10:00:00Z", 100, 30, 20),
            event("2026-10-16T10:00:01Z", 100, 30, 20),
            r#"{"timestamp":"2026-10-16T10:00:02Z","type":"event_msg","payload":{"type":"agent_message","message":"hello"}}"#.into(),
            r#"{"timestamp":"2026-10-16T11:00:00Z","type":"event_msg","payload":{"type":"token_count","info":null}}"#.into(),
            event("2026-10-17T10:00:00Z", 200, 80, 50),
        ]
        .join("\n");
        let days = codex_days(log.as_bytes(), &chrono::Utc);
        let first = &days["2026-10-16"];
        assert_eq!((first.tokens, first.input, first.cache_read, first.output, first.messages), (120, 70, 30, 20, 2));
        assert_eq!(first.models, [("gpt-5.5-codex".to_string(), 120)].into());
        let second = &days["2026-10-17"];
        assert_eq!((second.tokens, second.input, second.cache_read, second.output), (130, 50, 50, 30));
    }
    #[test]
    fn codex_completed_messages_and_cache_writes() {
        let log = [
            r#"{"timestamp":"2026-10-16T21:10:00Z","type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#,
            r#"{"timestamp":"2026-10-16T21:10:01Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u1","content":[{"type":"text","text":"hello"}]}}}"#,
            r#"{"timestamp":"2026-10-16T21:11:00Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"a1","content":[{"type":"Text","text":"answer"}]}}}"#,
            r#"{"timestamp":"2026-10-16T21:11:01Z","type":"event_msg","payload":{"type":"agent_message","message":"answer"}}"#,
            r#"{"timestamp":"2026-10-16T21:12:00Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"a1","content":[{"type":"Text","text":"answer"}]}}}"#,
            r#"{"timestamp":"2026-10-16T21:13:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":30,"cache_write_input_tokens":20,"output_tokens":10}}}}"#,
            r#"{"timestamp":"2026-10-16T21:14:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":30,"cache_write_input_tokens":20,"output_tokens":10}}}}"#,
            r#"{"timestamp":"2026-10-16T21:15:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":200,"cached_input_tokens":50,"cache_write_input_tokens":40,"output_tokens":20}}}}"#,
        ].join("\n");
        let days = codex_days(log.as_bytes(), &chrono::FixedOffset::east_opt(3 * 3600).unwrap());
        let day = &days["2026-10-17"];
        assert_eq!((day.messages, day.hours[0]), (2, 2));
        assert_eq!((day.tokens, day.input, day.cache_read, day.cache_write, day.output), (220, 110, 50, 40, 20));
        assert_eq!(day.merged(day).cache_write, 40);
    }


    #[test]
    fn oversized_and_partial_lines_do_not_poison_later_events() {
        let mut bytes = vec![b'x'; MAX_RECORD + 30];
        bytes.extend_from_slice(b"\ninvalid\n{\"payload\":{}}\r\n{\"payload\":{}}");
        let mut count = 0;
        for_each_line(BufReader::with_capacity(127, bytes.as_slice()), &|| true, b"payload", |_| count += 1).unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn cancellation_cannot_publish_after_immediate_reopen() {
        let home = tempfile::tempdir().unwrap();
        let ledger = home.path().join("activity.json");
        let reader = ActivityReader::new(home.path(), ledger.clone());
        let tick = std::cell::Cell::new(0);
        let result = reader.read_while(&[Service::Codex], &chrono::Utc, &|| {
            tick.set(tick.get() + 1);
            tick.get() != 2
        });
        assert!(result.is_none());
        assert!(!ledger.exists());
    }

    #[test]
    #[ignore = "streams 2 GiB of generated records"]
    fn large_log_is_streamed() {
        use std::io::Read;
        // A 2 GiB malformed line followed by a valid line, without a 2 GiB test artifact.
        let input = io::repeat(b'x').take(2 * 1024 * 1024 * 1024).chain(&b"\n{\"payload\":{}}\n"[..]);
        let mut count = 0;
        for_each_line(BufReader::new(input), &|| true, b"payload", |_| count += 1).unwrap();
        assert_eq!(count, 1);
    }
}
