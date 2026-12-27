//! Which services Limita tracks and every other setting, persisted as JSON in the
//! app-data folder. Port of `ServiceSettings.swift`. The DeepSeek API key is not here: it
//! lives in the Credential Manager (`secrets`).
//!
//! On first launch the set is auto-detected from what is installed; after that the
//! user's connect/disconnect choices are kept as they are.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::holiday::{self, Holiday};
use crate::hotkeys::HotKeys;
use crate::locator;
use crate::model::Service;
use crate::paths;

#[derive(Clone, Debug)]
pub struct ServiceSettings {
    pub file: PathBuf,
}

impl Default for ServiceSettings {
    fn default() -> Self {
        Self { file: paths::app_data().join("settings.json") }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    /// Absent until the first launch has stored its detection.
    enabled_services: Option<Vec<String>>,
    /// Absent means on.
    hover_pill: Option<bool>,
    /// Whether the winter look shows in its season (`holiday`). Absent means on.
    holiday_decor: Option<bool>,
    providers_at_once: Option<serde_json::Value>,
    /// Whether the activity panel under the dashboard is open. Absent means closed.
    activity_expanded: Option<bool>,
    /// "week", "month" or "all". Absent means all.
    activity_period: Option<String>,
    /// Whether new limit resets are announced. Absent means on.
    reset_notifications: Option<bool>,
    /// Whether the dashboard floats where the user put it. Absent means off.
    floating: Option<bool>,
    /// Top-left corner of the floating dashboard in physical pixels, once moved.
    floating_position: Option<(i32, i32)>,
    /// How often each service's network API is asked, in seconds, where the user changed
    /// it: `{"claude": 600}`. Kept as JSON so an odd value costs only this setting.
    live_intervals: Option<serde_json::Value>,
    /// The DeepSeek balance at or below which it counts as low. Absent means off.
    deepseek_low_balance: Option<f64>,
    /// Whether a low or exhausted DeepSeek balance is announced. Absent means on.
    deepseek_balance_alerts: Option<bool>,
    /// Whether GitHub is asked for a newer Limita every 3 hours. Absent means on.
    auto_update_check: Option<bool>,
    /// Global shortcuts that differ from the defaults; see `hotkeys::HotKeys::from_stored`.
    hot_keys: Option<serde_json::Value>,
    #[serde(default)]
    collapsed_meters: BTreeSet<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}

// The app, tray worker and both webviews can write the same file concurrently.
// Serialize the complete read-modify-replace operation, including independent handles.
static SAVE_ERRORS: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

impl ServiceSettings {
    fn try_read(&self) -> Result<Stored, String> {
        match std::fs::read(&self.file) {
            Ok(data) => serde_json::from_slice(&data).map_err(|e| format!("Invalid settings.json: {e}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Stored::default()),
            Err(error) => Err(format!("Could not read settings: {error}")),
        }
    }

    fn read(&self) -> Stored {
        self.try_read().unwrap_or_default()
    }

    pub fn save_error(&self) -> Option<String> {
        SAVE_ERRORS.lock().unwrap_or_else(|e| e.into_inner()).get(&self.file).cloned()
            .or_else(|| self.try_read().err())
    }

    fn update(&self, edit: impl FnOnce(&mut Stored)) {
        let mut errors = SAVE_ERRORS.lock().unwrap_or_else(|e| e.into_inner());
        let result = self.try_read().and_then(|mut stored| {
            edit(&mut stored);
            if let Some(parent) = self.file.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let json = serde_json::to_vec_pretty(&stored).map_err(|e| e.to_string())?;
            crate::claude_cache::write_atomically(&self.file, &json)
        });
        if let Err(error) = result {
            errors.insert(self.file.clone(), format!("Could not save settings. {error}"));
        } else {
            errors.remove(&self.file);
        }
    }

    pub fn collapsed_meters(&self) -> BTreeSet<String> {
        self.read().collapsed_meters
    }

    pub fn set_meter_collapsed(&self, service: Service, name: &str, collapsed: bool) {
        let key = format!("{}.{name}", service.id());
        self.update(|stored| {
            if collapsed {
                stored.collapsed_meters.insert(key);
            } else {
                stored.collapsed_meters.remove(&key);
            }
        });
    }

    /// Whether the cursor at the screen edge shows the pill. On unless the user turned it off.
    pub fn hover_pill(&self) -> bool {
        self.read().hover_pill.unwrap_or(true)
    }

    pub fn set_hover_pill(&self, enabled: bool) {
        self.update(|stored| {
            stored.hover_pill = Some(enabled);
        });
    }

    /// Whether the winter look shows in its season. On unless the user turned it off.
    pub fn holiday_decor(&self) -> bool {
        self.read().holiday_decor.unwrap_or(true)
    }

    pub fn set_holiday_decor(&self, enabled: bool) {
        self.update(|stored| {
            stored.holiday_decor = Some(enabled);
        });
    }

    /// The winter look on `date`, the user's local date.
    pub fn holiday(&self, date: chrono::NaiveDate) -> Holiday {
        Holiday { in_season: holiday::in_season(date), enabled: self.holiday_decor() }
    }

    pub fn providers_at_once(&self) -> Option<usize> {
        let count = self.read().providers_at_once?.as_u64()?;
        usize::try_from(count).ok().filter(|count| (1..=Service::ALL.len()).contains(count))
    }

    pub fn set_providers_at_once(&self, count: Option<usize>) {
        self.update(|stored| {
            stored.providers_at_once = count.filter(|count| (1..=Service::ALL.len()).contains(count)).map(serde_json::Value::from);
        });
    }

    /// Whether the dashboard floats where the user put it instead of next to the tray.
    pub fn floating(&self) -> bool {
        self.read().floating.unwrap_or(false)
    }

    pub fn set_floating(&self, enabled: bool) {
        self.update(|stored| {
            stored.floating = Some(enabled);
        });
    }

    /// Where the floating dashboard was last left, as its top-left corner.
    pub fn floating_position(&self) -> Option<(i32, i32)> {
        self.read().floating_position
    }

    pub fn set_floating_position(&self, position: (i32, i32)) {
        self.update(|stored| {
            stored.floating_position = Some(position);
        });
    }

    /// Whether the activity panel is open, so the dashboard opens the way it was left.
    pub fn activity_expanded(&self) -> bool {
        self.read().activity_expanded.unwrap_or(false)
    }

    pub fn set_activity_expanded(&self, expanded: bool) {
        self.update(|stored| {
            stored.activity_expanded = Some(expanded);
        });
    }

    pub fn activity_period(&self) -> crate::activity::Period {
        self.read().activity_period.as_deref().and_then(crate::activity::Period::from_id).unwrap_or_default()
    }

    pub fn set_activity_period(&self, period: crate::activity::Period) {
        self.update(|stored| {
            stored.activity_period = serde_json::to_value(period).ok().and_then(|v| v.as_str().map(String::from));
        });
    }

    /// Whether new limit resets come as a notification. On unless the user turned it off.
    pub fn reset_notifications(&self) -> bool {
        self.read().reset_notifications.unwrap_or(true)
    }

    pub fn set_reset_notifications(&self, enabled: bool) {
        self.update(|stored| {
            stored.reset_notifications = Some(enabled);
        });
    }

    /// Network intervals in seconds per service, only where the user changed them.
    pub fn live_intervals(&self) -> BTreeMap<Service, f64> {
        let Some(serde_json::Value::Object(raw)) = self.read().live_intervals else { return BTreeMap::new() };
        raw.iter()
            .filter_map(|(id, seconds)| Some((Service::from_id(id)?, seconds.as_f64().filter(|s| s.is_finite() && *s > 0.0)?)))
            .collect()
    }

    pub fn set_live_intervals(&self, intervals: &BTreeMap<Service, f64>) {
        self.update(|stored| {
            stored.live_intervals = (!intervals.is_empty()).then(|| {
                serde_json::Value::Object(intervals.iter().map(|(service, seconds)| (service.id().to_string(), (*seconds).into())).collect())
            });
        });
    }

    /// The DeepSeek balance below which it counts as low; `None` while not set.
    pub fn low_balance_threshold(&self) -> Option<f64> {
        self.read().deepseek_low_balance.filter(|value| value.is_finite() && *value > 0.0)
    }

    /// Zero or less turns it off.
    pub fn set_low_balance_threshold(&self, threshold: Option<f64>) {
        self.update(|stored| {
            stored.deepseek_low_balance = threshold.filter(|value| value.is_finite() && *value > 0.0);
        });
    }

    /// Whether a low or exhausted DeepSeek balance is announced. On unless turned off.
    pub fn balance_alerts(&self) -> bool {
        self.read().deepseek_balance_alerts.unwrap_or(true)
    }

    pub fn set_balance_alerts(&self, enabled: bool) {
        self.update(|stored| {
            stored.deepseek_balance_alerts = Some(enabled);
        });
    }

    /// Whether updates are looked for every few hours. On unless turned off; Check Now
    /// in Settings works either way.
    pub fn auto_update_check(&self) -> bool {
        self.read().auto_update_check.unwrap_or(true)
    }

    pub fn set_auto_update_check(&self, enabled: bool) {
        self.update(|stored| {
            stored.auto_update_check = Some(enabled);
        });
    }

    pub fn hot_keys(&self) -> HotKeys {
        HotKeys::from_stored(self.read().hot_keys.as_ref())
    }

    pub fn set_hot_keys(&self, keys: &HotKeys) {
        self.update(|stored| {
            stored.hot_keys = keys.to_stored();
        });
    }

    /// The stored set, or the result of `detect` on first launch (which is then stored).
    pub fn load(&self, detect: impl FnOnce() -> BTreeSet<Service>) -> BTreeSet<Service> {
        let Ok(stored) = self.try_read() else { return BTreeSet::new() };
        if let Some(raw) = stored.enabled_services {
            return raw.iter().filter_map(|id| Service::from_id(id)).collect();
        }
        let detected = detect();
        self.save(&detected);
        detected
    }

    pub fn save(&self, services: &BTreeSet<Service>) {
        self.update(|stored| {
            stored.enabled_services = Some(services.iter().map(|s| s.id().to_string()).collect());
        });
    }
}

/// A service counts as installed when its CLI or its config folder exists. Nothing here
/// reads credentials, so first launch never needs any permission. DeepSeek is never
/// detected: it needs an API key, entered in Settings.
pub fn detect_installed(home: &Path, find_cli: impl Fn(&str) -> Option<PathBuf>) -> BTreeSet<Service> {
    let mut services = BTreeSet::new();
    if find_cli("claude").is_some() || home.join(".claude").exists() {
        services.insert(Service::Claude);
    }
    if find_cli("codex").is_some() || home.join(".codex").exists() {
        services.insert(Service::Codex);
    }
    services
}

pub fn detect_installed_here() -> BTreeSet<Service> {
    if crate::providers::is_demo() { return BTreeSet::new(); }
    detect_installed(&paths::home(), locator::find)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_edits_preserve_folds_and_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        std::fs::write(&settings.file, r#"{"future":42}"#).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| settings.set_meter_collapsed(Service::Claude, "FABLE", true));
            s.spawn(|| settings.set_meter_collapsed(Service::Codex, "5 HOURS", true));
            s.spawn(|| settings.set_floating_position((-900, 12)));
        });
        assert_eq!(settings.collapsed_meters(), ["claude.FABLE".into(), "codex.5 HOURS".into()].into());
        assert_eq!(settings.floating_position(), Some((-900, 12)));
        assert_eq!(settings.read().extra["future"], 42);
        settings.set_meter_collapsed(Service::Claude, "FABLE", false);
        assert_eq!(settings.collapsed_meters().len(), 1);
    }

    #[test]
    fn corrupt_settings_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        std::fs::write(&settings.file, "invalid").unwrap();
        assert!(settings.load(|| panic!("must not detect")).is_empty());
        settings.set_hover_pill(false);
        assert!(settings.save_error().is_some());
        assert_eq!(std::fs::read_to_string(settings.file).unwrap(), "invalid");
    }

    #[test]
    fn detect_once_then_keep_choice() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        let mut detections = 0;
        let codex: BTreeSet<_> = [Service::Codex].into();
        assert_eq!(settings.load(|| { detections += 1; codex.clone() }), codex);
        assert_eq!(settings.load(|| { detections += 1; Service::ALL.into() }), codex, "detection runs only once");
        assert_eq!(detections, 1);

        settings.save(&BTreeSet::new());
        assert_eq!(settings.load(|| [Service::Claude].into()), BTreeSet::new(), "an empty choice is kept");
    }

    #[test]
    fn provider_count_survives_service_changes() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        assert_eq!(settings.providers_at_once(), None);
        settings.set_providers_at_once(Some(2));
        settings.save(&[Service::Codex].into());
        assert_eq!(settings.providers_at_once(), Some(2));
        settings.set_providers_at_once(None);
        assert_eq!(settings.providers_at_once(), None);
        std::fs::write(&settings.file, r#"{"providersAtOnce":"invalid","hoverPill":false}"#).unwrap();
        assert_eq!(settings.providers_at_once(), None);
        assert!(!settings.hover_pill());
    }

    #[test]
    fn hover_pill_defaults_on_and_survives_service_changes() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        assert!(settings.hover_pill());
        settings.set_hover_pill(false);
        settings.save(&[Service::Codex].into());
        assert!(!settings.hover_pill(), "saving services keeps the hover choice");
        assert_eq!(settings.load(BTreeSet::new), [Service::Codex].into());
    }

    #[test]
    fn holiday_decor_defaults_on_and_survives_service_changes() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        assert!(settings.holiday_decor());
        settings.set_holiday_decor(false);
        settings.save(&[Service::Codex].into());
        let winter = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        assert_eq!(settings.holiday(winter), Holiday { in_season: true, enabled: false }, "saving services keeps the choice");
    }

    #[test]
    fn floating_defaults_off_and_remembers_its_corner() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        assert!(!settings.floating());
        assert_eq!(settings.floating_position(), None);
        settings.set_floating(true);
        settings.set_floating_position((-1200, 40));
        settings.save(&[Service::Claude].into());
        assert!(settings.floating(), "saving services keeps the floating choice");
        assert_eq!(settings.floating_position(), Some((-1200, 40)));
    }

    #[test]
    fn detect_installed_uses_cli_or_config_folder() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(detect_installed(home.path(), |_| None), BTreeSet::new());
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        assert_eq!(detect_installed(home.path(), |_| None), [Service::Claude].into());
        let with_codex = detect_installed(home.path(), |name| (name == "codex").then(|| PathBuf::from("/x/codex")));
        assert_eq!(with_codex, [Service::Claude, Service::Codex].into());
    }

    #[test]
    fn intervals_alerts_updates_and_shortcuts_are_saved() {
        let dir = tempfile::tempdir().unwrap();
        let settings = ServiceSettings { file: dir.path().join("settings.json") };
        assert!(settings.live_intervals().is_empty());
        assert_eq!(settings.low_balance_threshold(), None);
        assert!(settings.balance_alerts());
        assert!(settings.auto_update_check());
        assert_eq!(settings.hot_keys(), HotKeys::default());

        settings.set_live_intervals(&[(Service::Claude, 600.0), (Service::DeepSeek, 120.0)].into());
        settings.set_low_balance_threshold(Some(5.0));
        settings.set_balance_alerts(false);
        settings.set_auto_update_check(false);
        let mut keys = HotKeys::default();
        keys.set(crate::hotkeys::HotKeyAction::HoverPill, None);
        settings.set_hot_keys(&keys);
        settings.save(&[Service::DeepSeek].into());

        assert_eq!(settings.live_intervals(), [(Service::Claude, 600.0), (Service::DeepSeek, 120.0)].into());
        assert_eq!(settings.low_balance_threshold(), Some(5.0));
        assert!(!settings.balance_alerts());
        assert!(!settings.auto_update_check());
        assert_eq!(settings.hot_keys(), keys);
        assert_eq!(settings.load(BTreeSet::new), [Service::DeepSeek].into());
        settings.set_low_balance_threshold(Some(0.0));
        assert_eq!(settings.low_balance_threshold(), None, "zero turns it off");

        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings.file).unwrap()).unwrap();
        assert_eq!(json["liveIntervals"], serde_json::json!({"claude": 600.0, "deepseek": 120.0}));
        assert_eq!(json["hotKeys"], serde_json::json!({"hoverPill": null}));
        assert!(json.get("deepseekLowBalance").is_none_or(serde_json::Value::is_null));
        let text = String::from_utf8(std::fs::read(&settings.file).unwrap()).unwrap();
        assert!(!text.contains("sk-"), "no key is ever written here");
    }
}
