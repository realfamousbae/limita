# Platform parity: macOS and Windows

Limita ships two apps from this repository: the native macOS app in `macos/` (Swift, SwiftUI, AppKit) and the Windows app in `windows/` (a Rust core, a Tauri 2 shell and a TypeScript frontend). They share one version and one release, and the Windows app is meant to behave like the macOS one (see the module comment in `windows/core/src/lib.rs`). In practice they drift: a change lands on one platform first.

This file lists every known difference between the two, so the Windows port can catch up and nobody has to rediscover the gap by reading both code bases.

**Keep it current.** Every pull request that changes one platform only (or changes both differently) must add, change or remove the matching row here, in the same pull request. A row is removed once the gap is closed; a deliberate difference stays, with the reason in *Notes*.

How to read it:

- **Notes** starts with a status: **Same** (equivalent behaviour, listed so nobody re-checks it), **Differs** (both have it, but not alike), **Missing on Windows**, **Missing on macOS**, or **Platform-specific** (follows from the operating system and needs no port).
- Code references use file paths and a symbol, constant or string to search for. The comparison describes version 0.31.0. Historical measurements cite the changes that produced them.
- A few facts could not be verified from this repository (they live in a third-party crate) and are marked *unverified*.

## Contents

1. [The differences that matter most](#the-differences-that-matter-most)
2. [Feature comparison](#feature-comparison)
3. [Memory and performance](#memory-and-performance)
4. [Acceptance checks](#acceptance-checks)

## The differences that matter most

- Opening with the dashboard shortcut requests focus on either platform, including when pinned. Opening on hover or at login is passive. Windows also uses the tray and suppresses the pill during full-screen apps and presentations.
- Windows keeps the coloured mark in the tray. macOS uses the system template icon and can hide it for the rest of the session. Both use the same meter folding rules and five settings tabs.
- Windows runs the panel in WebView2. Measure the whole process tree, including renderer and GPU processes. The Rust host alone misses most private memory.
- ARM64 packaging and a Windows equivalent of the iTerm2 integration are outside this pass. macOS changes are confined to dashboard keyboard behaviour and tests.

## Feature comparison

### Data sources

| Feature | macOS | Windows | Notes |
|---|---|---|---|
| Claude login token | Keychain item `Claude Code-credentials`; falls back to `~/.claude/.credentials.json`. Needs a one-time Keychain permission (`macos/Limita/Data/ClaudeLiveClient.swift`, `Claude Code-credentials`) | `%USERPROFILE%\.claude\.credentials.json` only. The Keychain code is not compiled in (`windows/core/src/claude_live.rs`, `platform_credentials`) | **Platform-specific.** Claude Code keeps the login in a file on Windows. If it ever moves to the Credential Manager, Windows needs a reader. |
| Token handling | Never stored or refreshed; an expired `expiresAt` gives "login expired … open Claude Code to renew it" | Same | **Same** (`ClaudeLiveClient.swift`, `claude_live.rs`) |
| Claude usage API | `GET api.anthropic.com/api/oauth/usage`, header `anthropic-beta: oauth-2025-04-20`, 20 s timeout | Same | **Same** |
| Plan name | `GET /api/oauth/profile` in parallel; falls back to the login's plan; Max with a `_20x` or "ultra" tier is **Ultra** (`ClaudeLiveClient.swift`, `planName`) | Same, falls back to `subscriptionType` and `rateLimitTier` in the credentials file (`claude_live.rs`) | **Same** |
| Per-model weekly limit (Fable), weekly share, usage credits, cloud session credits | Parsed from the usage response; cloud credits are the internal key `iguana_necktie` (`ClaudeLiveClient.swift`) | Same keys (`claude_live.rs`, `iguana_necktie`) | **Same** |
| Claude status-line cache | `~/Library/Application Support/Limita/claude-status.json`; stale after 30 min (`macos/Limita/Data/ClaudeLimitsReader.swift`) | `%APPDATA%\Limita\claude-status.json`; stale after 30 min (`windows/core/src/claude_cache.rs`) | **Same** format and rules. |
| Status-line hook command | The app binary itself: `'<Limita exe>' '--capture-claude-status' ['--' '<previous command>']`, run by `/bin/sh` (`macos/Limita/Data/ClaudeStatusLine.swift`, `macos/Limita/App/LimitaApp.swift`) | The sidecar `limita-cli.exe --capture-claude-status`; a previous status line is kept in `wrapped-statusline.json` and run through Git Bash, or `cmd` without it (`windows/core/src/statusline.rs`, `wrapped_command_in`, `git_bash`; `windows/cli/src/main.rs`) | **Differs.** A Windows GUI executable has no usable stdout, hence the separate console binary. Both wrap rather than replace and keep `settings.json.limita-backup`. |
| Hook self-repair | At launch, only when running from `/Applications` or `~/Applications` (`ClaudeStatusLine.swift`) | At launch, only when running from a stable folder, not `target\` (`statusline.rs`, `repair_if_needed`, `is_running_from_stable_location`) | **Same** idea. |
| Codex rate limits, local | Newest `rollout-*.jsonl` under `~/.codex/sessions/**` and `~/.codex/archived_sessions/`, read backwards in 64 KiB chunks (`macos/Limita/Data/CodexLimitsReader.swift`, `macos/Limita/Data/TailLineReader.swift`) | Same layout and chunk size (`windows/core/src/codex_reader.rs`, `windows/core/src/tail.rs`) | **Same.** Windows keeps reading older files until one holds `rate_limits`; see [Memory and performance](#memory-and-performance). |
| Codex rate limits, live | `codex app-server`, JSON-RPC over stdio, `account/rateLimits/read`, 20 s (`macos/Limita/Data/CodexLiveClient.swift`) | Same (`windows/core/src/codex_live.rs`) | **Same** protocol. |
| Finding the Codex CLI | `LIMITA_CODEX_CLI`, then a fixed list of folders (`~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, `~/.npm-global/bin`, `~/.bun/bin`, `~/.volta/bin`, `/usr/bin`, `/bin`) | `LIMITA_CODEX_CLI`, then `windows/core/src/locator.rs`; an npm `.cmd` shim is replaced by its native `codex.exe` | **Platform-specific.** |
| Codex child process | Terminated after the 20 s timeout | Killed with its whole process tree through a job object; `CREATE_NO_WINDOW` (`codex_live.rs`) | **Platform-specific.** |
| DeepSeek balance | `GET https://api.deepseek.com/user/balance` with the user's API key, every 5 min by default; the main currency is the one with the most money, others are listed (`macos/Limita/Data/DeepSeekClient.swift`) | Same endpoint, errors and main-currency rule (`windows/core/src/deepseek_live.rs`, `balance_from_response`) | **Same.** |
| DeepSeek spending and forecast | Limita's own history of the balance: drops are spending, rises are top-ups; spent today and this month, average per day over a week, days left, bar against the last top-up (`macos/Limita/Data/BalanceLedger.swift`, `summarize`) | Same rules and the same `deepseek-balance.json` format; days and months in local time (`windows/core/src/balance_ledger.rs`, `summarize`) | **Same.** |
| DeepSeek API key | Login Keychain, generic password `com.limita.app.deepseek`; checked with DeepSeek before it is stored, removed on Disconnect (`macos/Limita/Data/KeychainStore.swift`) | Windows Credential Manager, generic credential `Limita/deepseek-api-key`, persisted for the user on this machine; checked before it is stored, removed on Disconnect (`windows/core/src/secrets.rs`, `CredentialStore`) | **Platform-specific.** Never in settings or events on either; Settings only sees "sk-…1a2b". A development build on macOS keeps the key in memory. |
| Global reset trackers | `codex-reset.com/api/forecast`, `claude-resets.com/api/resets`, 15 min, at most one request per minute per service (`macos/Limita/Data/ResetFeed.swift`, `macos/Limita/Data/ResetWatcher.swift`, `pollInterval`) | Same URLs and interval (`windows/core/src/resets.rs`, `POLL_INTERVAL`, `CODEX_URL`, `CLAUDE_URL`) | **Same.** |
| Environment overrides for testing | `LIMITA_CLAUDE_API`, `LIMITA_CODEX_CLI`, `LIMITA_CLI` (macOS only), `LIMITA_DEEPSEEK_API`, `LIMITA_RESET_FEED_CODEX`, `LIMITA_RESET_FEED_CLAUDE`, `LIMITA_UPDATE_FEED`, `LIMITA_UPDATE_INSTALL` | The first five (the reset feeds also accept `file://`), plus `CLAUDE_CODE_GIT_BASH_PATH` | **Differs.** No `LIMITA_UPDATE_*` on Windows (see Updates). |
| Fake backends for tests | Fixture accounts via `scripts/fake-api.py` and the demo settings suite | `LIMITA_FAKE_PROVIDERS=1` uses an isolated demo home, local endpoints, separate instance and in-memory credentials. Set `LIMITA_DEMO_HOME` to an absolute fixture path to reuse test data | **Platform-specific.** Demo runs disable Windows updates, autostart changes, system notifications and global registrations. |

### Polling and errors

| Feature | macOS | Windows | Notes |
|---|---|---|---|
| Local sources (Codex logs, Claude cache) | Every 60 s (`macos/Limita/Data/LimitsStore.swift`, `localInterval`) | Every 60 s (`windows/core/src/store.rs`, `LOCAL_INTERVAL`) | **Same.** |
| Live sources | Claude 3 min, Codex 5 min, DeepSeek 5 min by default, each changeable in Settings from 1 to 30 min (`LimitsStore.swift`, `liveInterval`, `liveIntervalChoices`; saved as `liveIntervals`); due when older than the interval minus 30 s | Same defaults, choices and rule, changed in Settings → Providers (`store.rs`, `default_live_interval`, `LIVE_INTERVAL_CHOICES`; saved as `liveIntervals`) | **Same.** |
| 429 backoff (Claude, DeepSeek) | `max(min(5 min · 2^(n−1), 30 min), min(Retry-After, 2 h))` for any service's 429 (`LimitsStore.swift`, `rateLimitPause`, `RateLimitedError`) | Same formula; a 429 carries its service's message (`store.rs`, `rate_limit_pause`; `windows/core/src/live.rs`, `rate_limited`) | **Same.** A 429 pause also holds back a manual Refresh on both. |
| Reset trackers' 429 | Same function, minimum 60 s between requests | Same | **Same.** |
| Update check | At launch, then every 3 h; can be turned off in Settings, with a Check Now button (`AppUpdater.swift`, `autoCheck`) | Same (`windows/app/src-tauri/src/updater.rs`, `auto_check`, `check`) | **Same.** |
| Panel opened | Re-reads local sources if the last read is older than 15 s | Same (`windows/app/src-tauri/src/panel.rs`) | **Same.** |
| Stale data | 30 min for Claude and Codex; DeepSeek after two missed fetches plus a minute, at least 30 min (`staleAfter`); shown as STALE DATA, dimmed (dot 0.4, meter 0.55) | Same numbers in the dashboard (`store.rs`, `stale_after`); the tray dot uses 0.45 (`windows/app/src-tauri/src/tray_icon.rs`) | **Differs** slightly. |
| Wrong system clock | A window past `resetsAt` shows 0 % and "window reset" | Same | **Same.** No clock-skew check on either. |
| Sleep, wake and network change | Not handled specially; the next 60 s tick catches up | Same | **Same.** |

### Dashboard and other surfaces

| Feature | macOS | Windows | Notes |
|---|---|---|---|
| Dashboard layout, rows, thresholds, ∞ meter, used/left wording | `macos/Limita/UI/ExpandedView.swift` | Rendered from `windows/core/src/view.rs`, drawn by `windows/app/src/main.ts` | **Same.** The Windows webview only draws what the Rust view model produces, so the wording is unit-tested there. |
| Folding rows (⌄ button, capsules on the ACTIVITY line) | Model groups, credits and an unlimited 5-hour row | Same rules in `windows/core/src/view.rs` | **Same.** Real primary limits remain visible. |
| Hide the menu-bar or tray icon | A header button hides the icon until quit (`ExpandedView.swift`, `showsMenuBarIcon`); not persisted | Absent | **Missing on Windows.** Low value there: Windows lets the user hide tray icons itself. |
| Header buttons | Update, hover, pin, hide icon, holiday look (in season), Settings, refresh | Update, hover, pin, holiday look (in season), Settings, refresh | **Differs** by the hide-icon button. |
| Holiday look | December 1 to January 14, local time: snow behind the dashboard, lying snow outside on the dashboard's top edge and on the pill; on by default, saved as `holidayDecorEnabled` (`macos/Limita/UI/HolidayDecor.swift`, `macos/Limita/Models/HolidaySeason.swift`) | Same season, formulas and numbers, drawn on a canvas; saved as `holidayDecor` (`windows/app/src/snow.ts`, `windows/core/src/holiday.rs`) | **Same.** Flakes are drawn 30 times a second only while the dashboard is open and the look is on; they stand still when the system asks for less motion. |
| DeepSeek column | BALANCE LEFT meter (share of the last top-up, money beside the bar, days left under it) and tiles: spent today, this month, per day, alert threshold, topped up and granted, other currencies (`ExpandedView.swift`, `balanceMeter`, `balanceRows`); the pill shows the amount, e.g. ¥86.40 | Same meter, tiles, pill and tooltip line (`windows/core/src/view.rs`, `balance_meter`, `balance_rows`, `pill_label`) | **Same.** |
| Low-balance notification | Once per drop to or below the user's threshold, and once when DeepSeek starts rejecting calls; re-armed when the balance recovers (`LimitsStore.swift`, `announceBalance`) | Same rule (`store.rs`, `announce_balance`), shown as a Windows toast through the reset-notification path (`lib.rs`, `set_balance_notifier`) | **Same** rule. A click on the toast is handled as for reset notifications (see below). |
| Settings window | General, Dashboard, Providers, Shortcuts, Updates | The same tabs. The last tab is remembered in process memory, drafts stay in the open settings window | **Platform-specific** controls and sign-in paths. |
| Closing the dashboard | Esc, shortcut or menu bar | Esc, Alt+F4, shortcut or tray | **Same.** Menus get the first Esc. Closing keeps the pin and coordinates. Outside clicks dismiss ordinary panels. |
| Hover pill trigger | Configurable edge area, 300 ms dwell, 700 ms hide delay | Top pixel between 28% and 75% of each screen. Same delays. Movement events with timer fallback | **Platform-specific** trigger area. |
| Notch | Camera housing plus 80 pt each side is left alone (`PanelLayout.swift`, `notchClearance`) | n/a | **Platform-specific.** |
| Full-screen apps | Panel level `.statusBar`, behaviour `.fullScreenAuxiliary`; shows in full-screen Spaces | Pill is suppressed over full-screen and borderless-full-screen windows and games (`windows/app/src-tauri/src/platform.rs`, `foreground_is_fullscreen`, `SHQueryUserNotificationState`) | **Platform-specific.** |
| Placement | Under the menu bar, avoiding the notch | Hangs from the work-area top, 6 px gap; the dashboard can open next to the tray icon on any taskbar edge (`placement.rs`) | **Platform-specific.** |
| Floating window | ⌃⌥P toggles pinning. Fn+⌃C centres the key panel | Ctrl+Alt+P toggles pinning. Ctrl+Alt+C centres the focused panel. Save the position after dragging | **Same.** Esc keeps the pin on both platforms. |
| Activity panel | `macos/Limita/UI/ActivityView.swift`, `macos/Limita/Data/ActivityStore.swift` | `windows/core/src/activity.rs`, `windows/app/src/main.ts` | **Same** periods, tiles and merge rule (per-field maximum, so history only grows). Both scan only while the panel is expanded. Claude and Codex show local token activity. API cards show tokens where the provider reports them, and spending where billing data is available. |
| Provider connections | Z.ai, Qwen, OpenCode and OpenRouter through `ProviderClient.swift`; Limita credentials use Keychain | Same providers in `windows/core/src/providers.rs`; Limita credentials use Windows Credential Manager | **Same** provider coverage. The sign-in UI and credential storage are platform-specific. |
| API spending graphs | `SpendingView.swift` uses the shared calendar, with weekly bars and period totals | `activity::spending_grid`, `activity::token_grid` and the shared calendar in `windows/app/src/main.ts` | **Same** periods, ranked shades, six summary tiles and an independent Tokens / Models / Money selection, limited to what the provider reports. Tokens come first for OpenRouter (Management key), OpenCode API and Z.ai API. |
| Activity scan throttle | Open after 60 s or manually refresh | Same age limit and a single cancellable scan in `activity_cache.rs`. Width, period and billing updates use cached aggregates | **Same** refresh policy. |
| Git view | **TOKENS / GIT** switch in the activity panel once Git is connected: commits, streak, lines, calendar with the same day's tokens, projects with their tokens. Numbers from the bundled `limita export --json` (`macos/Limita/Data/GitRecapClient.swift`, `macos/Limita/Data/GitStore.swift`, `macos/Limita/UI/GitSection.swift`); working folders from the session logs (`macos/Limita/Data/ActivityReader.swift`, `DirectoryTokens`) | Nothing | **Missing on Windows.** The command ships there too. The port needs the folder split in `activity.rs`, the client and the view. |
| Codex tokens | One response at a time from `token_usage_record` lines, or by the growth of the running total in logs from before those; a forked session does not count its parent again; `.jsonl.zst` logs are read too (`macos/Limita/Data/ActivityReader.swift`, `CodexCounter`; decoder in `macos/Packages/CZstd`) | Same rules (`windows/core/src/activity.rs`, `CodexCounter`; decoder `ruzstd`) | **Same.** Both read the made-up logs in `windows/core/tests/codex` in their tests and must get the same numbers. Days saved by 0.30 or older are corrected once and marked with `counting`. |
| `activity.json` | `~/Library/Application Support/Limita/activity.json` | `%APPDATA%\Limita\activity.json`, same format | **Same.** |
| Prime-time badge, schedule | Claude Mon–Fri 05:00–11:00 America/Los_Angeles; Codex Mon–Fri 12:00–18:00 UTC (`macos/Limita/Models/PrimeTime.swift`) | Same; DST rule written by hand (`windows/core/src/prime_time.rs`) | **Same.** |
| Prime-time badge, position | Centered on the panel, whatever the widths of the titles and buttons; the panel widens to keep it clear of both (`ExpandedView.swift`, `headerWidth`). Hidden while the spelled-out update button would reach it (`announcementCoversBadge`) | Centered on the panel by a three-column grid (`windows/app/src/styles.css`, `header`); hidden the same way, measured in the page (`windows/app/src/main.ts`, `hideCoveredBadge`) | **Same.** |
| Prime-time badge, drawing | 196 frames of 78 px cut once into separate 78×78 bitmaps, played by a SwiftUI `TimelineView` at 24 fps (`ExpandedView.swift`, `PrimeTimeSprite`, `cutFrames`) | One element with the whole sheet as a CSS background, two `steps(14)` animations (`windows/app/src/styles.css`, `.burning-gauge`) | **Platform-specific.** Both use the shared `prime-time.webp`. |
| Limit-reset lines | 48 h; banked resets until used; credit line links to the tracker (`macos/Limita/Models/ResetEvent.swift`, `shownFor`) | Same (`windows/core/src/resets.rs`, `SHOWN_FOR`) | **Same.** |
| Reset detection | Global resets, banked resets, early weekly reset (old reset ≥ 30 min away, new one 1 h to just under a week later, usage down ≥ 5 points), new Codex banked credit; first launch only records | Same rules (`ResetWatcher.swift`, `isEarlyWeeklyReset`; `resets.rs`) | **Same.** |
| Reset notifications | `UNUserNotificationCenter` opens the dashboard | A WinRT activation callback opens the dashboard while Limita is running | **Differs.** Check activation after process exit separately. |
| Update button ⤓ | Green button; the first time per launch it spells out "LIMITA x.y.z IS OUT · CLICK TO UPDATE" for 8 s; spinner while installing; failures in the tooltip | Same UX (`main.ts`) | **Same.** |

### Menu-bar menu and tray menu

| Item | macOS (right-click the menu-bar icon) | Windows (right-click the tray icon) | Notes |
|---|---|---|---|
| Show Limits | Hint of the dashboard shortcut, whatever it is set to, if it registered | Same (`tray.rs`, `set_shortcut`) | **Same.** |
| Refresh | ⌘R | Ctrl+R in the active dashboard | **Same** action. |
| Settings… | ⌘, | Ctrl+, in the dashboard | **Same** action. |
| Hover Pill, Floating Window, Reset Notifications, Connect or Disconnect | Moved to Settings → General and → Providers; the setup message is shown there | Same | **Same.** Both menus are Show Limits, Refresh, Settings and Quit. |
| Launch at Login | **Absent** | Moved to Settings → General, state read from the autostart plugin | **Missing on macOS.** |
| Quit | ⌘Q | No shortcut | **Same.** |
| Left click on the icon | Toggles the dashboard under the icon (or at the pinned spot) | Toggles the dashboard next to the icon; a click within 400 ms of a blur-hide is ignored | **Same.** |
| Right click | Opens the menu (also ⌃-click); a non-floating dashboard closes first | Opens the menu | **Same.** |
| Icon | 18 pt system template | Complete mark tinted by the most severe connected service. Muted for stale data, monochrome without readings. Colours adapt to the taskbar | **Platform-specific.** No overlay dot. |
| Tooltip | None | "Limita", then one line per service (`view.rs`) | **Missing on macOS** (not needed there). |
| Source | `macos/Limita/App/AppDelegate.swift` | `windows/app/src-tauri/src/tray.rs` | |

### Hotkeys, launch and updates

| Feature | macOS | Windows | Notes |
|---|---|---|---|
| Global hotkeys | ⌃⌥L dashboard, ⌃⌥H hover pill, ⌃⌥P floating window by default; each can be rebound or turned off in Settings → Shortcuts, and a key another app holds is reported there; Carbon `RegisterEventHotKey`, no Accessibility permission (`macos/Limita/App/GlobalHotKey.swift`, `HotKeyCenter`; saved as `hotKeys`) | Ctrl+Alt+L, Ctrl+Alt+H, Ctrl+Alt+P by default, rebound, turned off and reported the same way; Win32 `RegisterHotKey` on a thread of its own, which re-registers them when asked (`PostThreadMessageW`, `UnregisterHotKey`) (`windows/app/src-tauri/src/hotkeys.rs`; the bindings in `windows/core/src/hotkeys.rs`; saved as `hotKeys`) | **Same.** Shortcuts need ⌃, ⌥ or ⌘ on macOS and Ctrl, Alt or Win on Windows; Windows records the virtual-key code of the key pressed, so a shortcut follows the keyboard layout's labels. |
| Launch at login, switch | None in the app. The user adds Limita in System Settings → Login Items by hand | Settings → General through `tauri-plugin-autostart`, off by default, passes `--autostart` | **Differs.** The registry or Run-key mechanism is inside the plugin and is *unverified* here. |
| Launch at login, behaviour | Wait in the menu bar unless pinned | `--autostart` waits in the tray unless pinned | **Same.** Manual launch opens the dashboard. Windows waits for the frontend and its first size. |
| Second launch | `applicationShouldHandleReopen` shows the dashboard | `tauri-plugin-single-instance` shows the dashboard | **Same.** |
| Launch flags and URL | `--show` forces the dashboard; `limita://dashboard` (the iTerm2 plugin uses it); `limita://settings` or `limita://settings/providers` opens Settings on a tab | No flag and no URL scheme; running `Limita.exe` again opens the dashboard (see Second launch) | **Differs.** The URL scheme exists for the iTerm2 plugin, which Windows lacks. |
| First-launch service detection | Claude if the `claude` CLI or `~/.claude` exists, or a Limita hook is installed; Codex likewise; no Keychain access (`macos/Limita/Data/ServiceSettings.swift`) | Same (`windows/core/src/settings.rs`, `windows/core/src/store.rs`) | **Same.** Detection never installs the hook. |
| Update source | github.com, not the API: `releases/latest` redirects to the tag, then `Limita-<version>.dmg` and `.dmg.sig` under `releases/download/<tag>/`; offered only when the signature is there; drafts and prereleases are never "latest" (`macos/Limita/Data/AppUpdater.swift`, `latestReleaseFromWeb`). The API, limited to 60 anonymous requests an hour per IP, is used only for `LIMITA_UPDATE_FEED` | `releases/latest/download/latest.json`, built by the release workflow, `windows-x86_64` entry only (`windows/app/src-tauri/tauri.conf.json`, `endpoints`) | **Differs** in format; neither depends on the API's rate limit since 0.24.1. |
| Signature | Ed25519 over the whole DMG, key embedded in the app, checked with CryptoKit | Minisign key embedded in `tauri.conf.json` (`pubkey`), checked by Tauri's updater | **Differs.** Different keys and tools; both private keys are outside the repository. |
| Install | Mount with `hdiutil`, check bundle id and version, copy with `ditto`, then a detached script waits for quit, moves the old app to `<app>.previous`, copies the new one in, strips quarantine, reopens; on failure it puts the old one back. In a read-only place or on the DMG it opens the release page instead | NSIS installer in passive mode (`tauri.conf.json`, `installMode`), which reopens Limita | **Platform-specific.** |
| Automatic update checks | Can be turned off in Settings → Updates (`autoUpdateCheck`), with Check Now and the last result | Same (`updater.rs`; saved as `autoUpdateCheck`) | **Same.** |
| Update testing | `LIMITA_UPDATE_FEED` and `LIMITA_UPDATE_INSTALL` | Updater disabled in demo mode. NSIS replacement tested separately in Windows CI on a clean runner | **Differs.** Production signature verification is unchanged. |

### Settings and files

| Setting | macOS (UserDefaults, domain `com.limita.app`) | Windows (`%APPDATA%\Limita\settings.json`) | Notes |
|---|---|---|---|
| Connected services | `enabledServices` (list; detected on first launch) | `enabledServices` | **Same.** |
| Hover pill | `hoverPillEnabled` (default on) | `hoverPill` (absent means on) | **Same.** |
| Floating window | `floatingWindowEnabled` (off) | `floating` (off) | **Same.** |
| Floating position | `floatingWindowOrigin`, `[x, y]` doubles in points | `floatingPosition`, `[x, y]` physical pixels | **Differs** in unit. |
| Folded rows | `collapsedMeters` | `collapsedMeters` | **Same.** A missing key leaves all rows expanded. |
| Polling intervals | `liveIntervals` (seconds per service, only where changed) | `liveIntervals`, same rule | **Same.** |
| Global shortcuts | `hotKeys` (JSON, only changed actions; `null` turns one off) | `hotKeys`, same rule; a binding is `{"key", "modifiers"}`, a virtual-key code and `RegisterHotKey` flags | **Differs** in the key codes (Carbon on macOS). |
| Automatic update checks | `autoUpdateCheck` (on) | `autoUpdateCheck` (absent means on) | **Same.** |
| DeepSeek alert | `deepseekLowBalance` (amount, absent means off), `deepseekBalanceAlerts` (on) | `deepseekLowBalance`, `deepseekBalanceAlerts` (absent means on) | **Same.** |
| DeepSeek API key | Keychain, never in UserDefaults | Credential Manager, never in `settings.json` | **Platform-specific.** |
| Reset notifications | `resetNotificationsEnabled` (on) | `resetNotifications` (absent means on) | **Same.** |
| Activity panel | `activityExpanded` (off), `activityPeriod` (`all`) | `activityExpanded`, `activityPeriod` | **Same.** |
| Git view | `gitConnected` (off), `activityShowsGit` (off) | Nothing | **Missing on Windows**, with the view itself. |
| Reset memory (what was already seen) | UserDefaults key `resetWatcher`, JSON | `%APPDATA%\Limita\resets.json` | **Differs** in storage, same content. |
| Hidden menu-bar icon | Not persisted; the icon is back on every launch | n/a | |
| Files outside settings | `claude-status.json`, `activity.json`, `deepseek-balance.json`, `snapshot.json` (deleted on quit) in `~/Library/Application Support/Limita/` | `claude-status.json`, `activity.json`, `deepseek-balance.json`, `wrapped-statusline.json`, `resets.json` in `%APPDATA%\Limita\` | **Differs** by `snapshot.json` and `wrapped-statusline.json`. |
| Written outside Limita's folder | `~/.claude/settings.json` (hook), `~/.claude/settings.json.limita-backup`; `$TMPDIR/limita-update-*` and `<app>.previous` during an update | `~/.claude/settings.json`, `.limita-backup`; `%TEMP%\limita-dump-*` from `limita-cli --dump` | **Same** for the hook. |
| Logs | `os.Logger`, subsystem `com.limita.app` (`log show …`) | None to a file; `limita-cli --dump` prints a diagnostic | **Differs.** |
| Source | `ServiceSettings.swift`, `ResetWatcher.swift`, `ActivityStore.swift` | `windows/core/src/settings.rs` (`Stored`), `resets.rs` | |

### Terminal integration and command-line helpers

| Feature | macOS | Windows | Notes |
|---|---|---|---|
| iTerm2 status bar | `snapshot.json` after every refresh, with a `balance` object for DeepSeek (`macos/Limita/Data/TerminalSnapshot.swift`) and the plugin `macos/integrations/iterm2/limita.py`, which shows it as "DeepSeek ¥86.40" | Nothing | **Missing on Windows.** A Windows Terminal or VS Code equivalent has not been designed; at minimum the same `snapshot.json` could be written. |
| Hook entry point | `--capture-claude-status [-- '<cmd>']` on the app binary | `--capture-claude-status` on `limita-cli.exe` | **Differs** (see Data sources). Neither has a `--status-line` flag. |
| Diagnostics | None | `limita-cli --dump` checks installation paths only. A fixture profile also prints the demo dashboard. `--remove-hook` removes the Claude hook | **Missing on macOS.** |

### Packaging, tests and CI

| Feature | macOS | Windows | Notes |
|---|---|---|---|
| Project files | `macos/project.yml` (XcodeGen), generated `Limita.xcodeproj`, `macos/Package.swift` for `swift test` | Cargo workspace `windows/Cargo.toml`, Tauri app `windows/app/src-tauri/` | **Platform-specific.** |
| Version | `MARKETING_VERSION` in `project.yml` | Cargo workspace, Tauri config and npm metadata | **Same.** Checked by CI and compared with the release tag when packaging a release. |
| Opening `limita` from the app | **Open in Terminal** in the Git view and Settings; asks once which terminal to use (`macos/Limita/Data/TerminalLauncher.swift`, `macos/Limita/UI/TerminalPicker.swift`) | No button; **Limita CLI** in the Start menu opens in the terminal chosen in Windows | **Platform-specific.** |
| `limita` command (Git recap in the terminal) | `Limita.app/Contents/Helpers/limita`, built by `macos/scripts/build-cli.sh`; linked as `/usr/local/bin/limita` by the installer or in Settings (`macos/Limita/Data/TerminalCommand.swift`). Data in `~/Library/Application Support/Limita/cli`, key in the Keychain | `<install dir>\cli\limita.exe`, on the user's `PATH` and in the Start menu. Data in `%LOCALAPPDATA%\Limita CLI`, key in the Credential Manager | **Same** program (`cli/`). The folders differ because the Windows app itself is installed in `%LOCALAPPDATA%\Limita`. |
| Installer | PKG with the app and a link to the `limita` command, `macos/scripts/make-pkg.sh`; a DMG for updates only, `macos/scripts/make-dmg.sh`; the update signature by `macos/scripts/sign-update.sh` | NSIS per-user installer, no administrator rights; `limita-cli` bundled as a sidecar and `limita` in `cli\` by `windows/app/scripts/sidecar.mjs`; `installer-hooks.nsh` adds that folder to `PATH` | **Platform-specific.** |
| Code signing | Not notarized, no Developer ID; documented Open Anyway and `xattr` workarounds | No Authenticode signature; SmartScreen warns. The updater signature is separate and present | **Same** state. |
| Architectures | Apple silicon and Intel | x64 | **Differs.** Windows ARM64 is deferred. |
| Fonts and artwork | `assets/shared/` copied by `scripts/sync-assets.sh` | Same script; CI runs `--check` | **Same.** |
| Unit tests | XCTest via `swift test` | Core, CLI and Tauri tests, fake provider server and Playwright with mocked IPC | **Platform-specific.** Web tests do not exercise native focus policies. |
| CI | `macos.yml` runs Swift tests and the tests of the `limita` command | `windows.yml` tests and packages x64, the `limita` command included. `windows-release.yml` handles releases | **Platform-specific.** Packaging a local installer does not publish it. |

## Memory and performance

The Windows host keeps provider refresh, tray state and notifications running independently of the panel. Local results and provider responses publish independently. Per-account generations reject old responses after disconnect or replacement. Settings changes serialize the full read, edit and atomic replacement. A write failure is reported in Settings.

The panel starts hidden. Listeners install before `panel_ready`. A presentation includes its revision, the work area and focus intent. The frontend measures the first frame and acknowledges hiding with that revision. Late measurements and old hide completions cannot move or dismiss a newer presentation. Hidden windows skip dashboard broadcasts. After 60 seconds hidden the host requests WebView2 suspension when supported and resumes before presentation. Suspension is best effort.

Activity streams JSONL with a bounded record size. An oversized line is discarded through the next newline. Message deduplication retains hashes. Cache entries use path, file length and modification time. The activity ledger is replaced only after a changed merge. Reverse Codex limit searches also cache misses in unchanged files.

On the development Windows machine the installed 0.28.1 sampled over one minute had 7 processes, about 13.3 MiB private in Limita and 191 MiB in WebView2, or 204–206 MiB combined. CPU was about 0.4% of one core. This is a baseline from one session. Compare on the same machine and record the enabled provider mix, WebView2 version, idle delay and sample duration.

### Reproducing the Windows measurements

The scripts require PowerShell 7.4 or newer and a local build of this branch. They create a fresh empty demo profile in `windows/target`, disable global shortcuts and updates, and track descendants of the launched process only. The stress build is opt-in. The regular installer excludes the probe.

~~~powershell
Set-Location windows/app
npm ci
npm run sidecar
npm run build
Set-Location ..
cargo build --locked -p limita --features panel-bench,tauri/custom-protocol
../scripts/windows-profile.ps1 -Cycles
Set-Location app
npm run tauri build
Set-Location ../..
./scripts/windows-profile.ps1
~~~

The commands above assume the default MSVC build. For a GNU release use `npm run tauri build -- --target x86_64-pc-windows-gnu --bundles nsis` and pass `-TargetTriple x86_64-pc-windows-gnu` to the idle script. To repeat the connected test, start `python scripts/fake-api.py serve` from the repository root in another terminal and pass `-WithProviders` to the profile script.

### Windows 11 x64 results on 15 December 2026

The release executable started with `--autostart` and the hover pill enabled. Sampling began after 75 seconds hidden and ran for about a minute. Private bytes and CPU time cover the Limita process and its own WebView2 children. Both profiles had seven processes.

| Demo profile | Private memory range | CPU as a fraction of one logical core |
|---|---:|---:|
| Empty | 138.93–139.41 MiB | 0.106% |
| Claude, Codex and DeepSeek using local fixtures | 149.66–150.22 MiB | 0.025% |

The connected run peaked 0.22 MiB above the proposed budget. The small CPU differences are close to the resolution of the sampled counters. The installed baseline used a different profile, so these runs cannot establish a percentage improvement for a production account.

In the debug integration test, eight generated Codex JSONL files totalling just over 2 GiB took 31.2 seconds to process on the first scan. With unchanged files the second scan took 10.8 ms and preserved the activity file timestamp. A separate test skipped a single malformed 2 GiB line and read the following valid record.

The debug build completed 500 passive offscreen openings and closings on Windows 11 x64. There were no fallback sizes or hide timeouts. The interval from native presentation request through WebView2 measurement to a visible HWND was 10.7 ms at the median, 24.5 ms at p95 and 58.6 ms maximum. Hide p95 including animation was 173.8 ms. During cycles 150–475 the sampled process tree ranged from 233–242 MiB private and 3,195–3,213 handles. The Limita host had 333–335 handles. Memory grew during initial warm-up. These numbers include IPC and exclude keyboard dispatch and on-screen composition.

## Acceptance checks

- Run `cargo test --workspace --locked` from `windows` after building the CLI sidecar. The 500-cycle test covers native state, geometry, JSON and stale replies. It excludes IPC, DWM, WebView2 rendering and OS handles. Also run the ignored `large_log_is_streamed` test for the synthetic 2 GiB input. Use `cargo test -p limita-core --test large_activity -- --ignored --nocapture` to create eight temporary valid JSONL logs, then verify the aggregate, cache and unchanged history timestamp.
- From `windows/app` run `npm ci`, `npx playwright install chromium --only-shell` and `npm run test:ui`. Compare the 11 provider views on identical fixtures with a macOS build. Check settings drafts, menu focus, reduced motion, narrow work areas and calendar navigation.
- On both Windows 10 and 11 x64 test 100–200% DPI, negative monitor origins, taskbar edges, unplug and wake. Test fullscreen apps and presentations, offline recovery, shortcut conflicts, toast activation and launcher focus. Open Settings from the active dashboard with Ctrl+, or ⌘, and refresh with Ctrl+R or ⌘R.
- Measure 500 real open/close cycles on an interactive test desktop. Record time to first painted frame separately from animation completion. Target warm p95 ≤100 ms and no sustained handle or private-byte growth. After the 60 s idle period, target ≤150 MiB private and ≤0.3% of one core for the whole tree. Confirm that Activity does not read logs while hidden.
- Verify the upgrade from 0.28.1 on a disposable Windows profile. The CI smoke test compares installed binaries and fixture files. Separately check real credential persistence, shortcuts and the first launch after upgrade. Keep publishing separate from validation.
