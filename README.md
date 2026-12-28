<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/banner-dark.png">
    <img src="docs/banner-light.png" alt="Limita" width="520">
  </picture>
</p>

<p align="center">
  <b>AI usage limits, API balances and spending from the macOS menu bar or Windows tray.</b>
</p>

<p align="center">
  <a href="https://limita.up.railway.app">Website</a> · <a href="https://limita.up.railway.app/ru/">На русском</a>
</p>

<p align="center">
  <img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-000?logo=apple">
  <img alt="Windows 10+" src="https://img.shields.io/badge/Windows-10%2B-0078D4?logo=windows">
  <img alt="Swift 5.9" src="https://img.shields.io/badge/Swift-5.9-F05138?logo=swift&logoColor=white">
  <a href="https://github.com/realfamousbae/limita/releases/latest"><img alt="Latest stable release" src="https://img.shields.io/github/v/release/realfamousbae/limita?color=171A1E"></a>
  <img alt="License" src="https://img.shields.io/badge/license-MIT-22D3EE">
</p>

---

Limita shows AI subscription limits, API balances and spending from the macOS menu bar or Windows tray. It supports **Claude Code**, **Codex**, **DeepSeek**, **Z.ai**, **Qwen**, **OpenCode** and **OpenRouter**.

## Features

- **Hover pill.** Rest the cursor at the top edge of any screen and a compact pill slides in with a headline limit or balance for each service. Click it for the full dashboard.
- **Stays away from the notch.** On macOS the hover pill leaves 80 pt clear on either side of the camera housing. The keyboard shortcut opens the dashboard below the menu bar.
- **Menu bar.** Left-click the icon for the dashboard, right-click for the menu: **Show Limits**, **Refresh**, **Settings…** and **Quit**; the Windows tray icon works the same way. Clicking elsewhere closes an unpinned dashboard. On macOS the button next to **⚙** in the dashboard hides or shows the icon until Limita quits; the icon is back on every launch.
- **Settings.** Everything you can change is in one window, opened with **Settings…** in the menu (⌘, on macOS) or the **⚙** button in the dashboard: **General**, **Dashboard**, **Providers** (connect and disconnect each service, how often its API is asked, API keys, service sign-in and the DeepSeek low-balance alert), **Shortcuts** and **Updates**.
- **Keyboard shortcuts.** **⌃⌥L** (**Ctrl+Alt+L** on Windows) opens the dashboard at the top centre of the screen under the cursor. Press it again to close it. In the active dashboard, **⌘,** or **Ctrl+,** opens Settings and **⌘R** or **Ctrl+R** refreshes data. **⌃⌥H** turns the hover pill on or off and **⌃⌥P** pins the floating window. Each one can be changed or turned off in **Settings → Shortcuts**; if another app already uses a combination, Limita says so there.
- **Floating window.** **⌃⌥P** (**Ctrl+Alt+P** on Windows), the dashboard pin or **Floating window** in Settings keeps the dashboard on top across desktops. Opening with the dashboard shortcut requests keyboard focus even when pinned. Hover and login leave focus with your current app. **Esc** closes the active menu first, then hides the dashboard without losing the pin. To centre the focused floating panel, press **Globe (Fn) + Control + C** on macOS or **Ctrl+Alt+C** on Windows. Limita remembers the new position, just as it does after a drag.
- **Holiday look.** From December 1 to January 14 light snow falls behind the numbers and settles on the top edge of the dashboard and on the pill. The snowflake button in the dashboard, or **Holiday look** in **Settings → General**, turns it off, and Limita remembers that.
- **iTerm2 status bar.** An optional plugin shows your 5-hour and weekly limits in iTerm2's status bar while Claude Code or Codex runs in the tab, and a click on them opens the dashboard. See [iTerm2](#iterm2).
- **Only what you use.** Connect or disconnect providers in **Settings → Providers**; disconnected services are neither shown nor queried. On first launch Limita can detect Claude Code and Codex. Connect other providers in Settings.
- **Live numbers.** Claude is queried every 3 minutes, other connected providers every 5 minutes by default, and all of them on **Refresh**; local sources are re-read every minute. Each interval can be set from 1 to 30 minutes in **Settings → Providers**. If a service answers "too many requests", Limita leaves it alone for 5 minutes, doubling up to half an hour (or longer if it asks), and says when it will try again.
- **DeepSeek balance.** DeepSeek gets a column of its own: how much of your last top-up is left, as a bar with the money beside it, how long it lasts at your pace, what you spent today and this month, the average per day, and what the balance is made of (topped up and granted, other currencies). Set a **low balance alert** and the dot turns red at it, with a notification once per drop and another if DeepSeek starts rejecting calls. See [DeepSeek](#deepseek).
- **One row per limit.** Each limit is a row: its name on top, then the percentage, as tall as the bar and the reset countdown that follow it. On plans with a separate weekly limit for one model (Fable on Claude Max), that limit gets its own row. Its share of the weekly limit shows twice: as the first, lighter part of the **7 DAYS** bar, and right of its own bar, e.g. **12% OF WEEKLY · MAX 50%**, as in Claude's settings.
- **Fold what you don't need.** On both platforms the per-model limits, credits and unlimited five-hour window have a **⌄** next to their name that folds them into a small capsule, e.g. **FABLE ⌃**, on the line of the **ACTIVITY** button; click the capsule to bring the row back. Folded rows stay folded across launches.
- **Your plan.** Each column is titled with your plan, e.g. "Claude Ultra" or "Codex Pro 200". A plan without a 5-hour limit, such as a verified Ultra or any Codex Pro, gets a purple ∞ meter instead of the percentage.
- **Balances.** Codex limit resets and credits (credits and USD, $1 = 25 credits). Claude usage credits and cloud session credits are rows like the limits, as in Claude's settings: the percentage and the bar show what is spent, and the dollars right of the bar what is left (e.g. "$163 OF $250 LEFT"). Cloud credits are a grant that ends, so their row says when they expire, or when it will disappear once all are spent, and goes away on that date. A balance a service does not report is hidden, and so are usage credits that are turned off.
- **Readable at a glance.** Claude shows what is **used**, Codex what is **left**, and the dashboard labels which is which. Each service's dot follows its 5-hour limit: green, yellow from 70 % used (30 % left), red from 90 %; stale data keeps its colour, dimmed. Percentages stay plain white, and the dashboard counts down to each reset to the minute. If a live update fails, the reason is shown right in the dashboard.
- **Activity.** **ACTIVITY** at the bottom right of the dashboard drops down token charts for Claude and Codex and token or spending charts for API connections, each under its own card; on macOS the button stays in place and the graph opens below it. **WEEK** shows the last 7 days, **MONTH** the last 5 weeks as a calendar, **ALL** as many recent weeks as fit the column; weeks start on Monday. In **ALL**, square cells keep their size as the window changes width. Above the Claude and Codex graphs: total tokens, favorite model (e.g. "Opus 5.5", "Sol 6"), peak hour, input, output and cache reads. Hover a day (or click it) to see its date and a chip with its tokens in thousands. Each request is counted once, even when resumed sessions copy it into several transcripts, so totals can be lower than Claude Code's `/stats`. Claude Code deletes transcripts after 30 days by default, so Limita keeps the daily totals it has seen in `activity.json`.
- **Commits next to tokens.** On macOS, connect **Git** in **Settings → Providers** and **ACTIVITY** gains a **GIT** view: a commit calendar with commits, lines, tokens, active days, your best streak and your busiest projects for **WEEK**, **MONTH** or **ALL**. Hover a day to see the same for that day. See [Git](#git).
- **Limita in the terminal.** Type `limita` for an interactive recap of your local repositories with your AI tokens. See [Limita in the terminal](#limita-in-the-terminal).
- **Prime time.** During a service's peak hours, when usage limits run out faster, the dashboard header shows a burning-gauge badge: "CLAUDE PEAK HOURS" with one service connected, the name in bold when only one of two connected services is in peak hours, "PEAK HOURS FOR ALL PROVIDERS" when every connected service is. DeepSeek has no peak hours, so with it connected the badge names the others, e.g. "CLAUDE & CODEX PEAK HOURS". The badge sits in the middle of the header. Claude: weekdays 5–11 AM Pacific time; Codex: weekdays 12:00–18:00 UTC. Both are shown in your local time.
- **Limit resets.** Each column says when the service last reset limits for everyone, e.g. **RESET FOR EVERYONE · 5 HOURS AGO**, or **BANKED RESET · USE BY OCT 22** for a reset you apply yourself; click the line for the announcement. Limita also notices when your own weekly limit starts over early, and when Codex gives you a new limit reset to redeem. New resets come as a system notification; on macOS, click it for the dashboard. **Limit resets** in **Settings → General** turns them off. A line stays for 48 hours, a banked reset for as long as it can be applied. The first launch only records what is there, so an old reset is never announced. Global resets come from [codex-reset.com](https://codex-reset.com) and [claude-resets.com](https://claude-resets.com), credited under each line; see [Data sources](#data-sources).
- **Opens where you can see it.** Starting Limita from Launchpad, Finder or the Start menu, or opening it again while it runs, shows the dashboard right away. Started at login, it waits in the menu bar or tray.
- **Updates in one click.** When a new version is out, an **⤓** button appears in the dashboard header next to the others; the first time you see it, it spells out the new version for a few seconds. Click it and Limita downloads the update, checks its signature, installs it and reopens. **Settings → Updates** shows the version, checks now, or stops the automatic checks. See [Updates](#updates).
- Multiple displays and full-screen Spaces. JetBrains Mono everywhere.

## Screenshots

Limita on macOS, with example data. The dashboard shows Claude and Codex limits, and OpenRouter spending with Models selected.

<p align="center">
  <img src="docs/screenshots/dashboard-all.png" alt="Limita Dashboard with Claude, Codex and OpenRouter, with the monthly activity calendars and OpenRouter's spending summary" width="1000">
</p>

<p align="center">
  <img src="docs/screenshots/settings-providers.png" alt="Limita Settings, Providers tab showing Claude Code, Codex, DeepSeek and Z.ai Coding Plan" width="560">
</p>

## Install

1. Download `Limita-<version>.pkg` from [Releases](https://github.com/realfamousbae/limita/releases/latest). The `.dmg` next to it is what installed copies update themselves from.
2. Open it. The installer is not notarized yet, so macOS blocks it. On macOS 14, right-click the file → **Open** → **Open**. On macOS 15 or later, close the warning, then click **System Settings → Privacy & Security → Open Anyway** and confirm with your password. If that doesn't work, see [If macOS won't open Limita](#if-macos-wont-open-limita).
3. Follow the steps. The installer puts **Limita** in Applications, adds the [`limita` command](#limita-in-the-terminal) for the terminal and opens the app.

Limita lives in the menu bar only; it has no Dock icon.

On the first Claude refresh, macOS asks whether Limita may read `Claude Code-credentials` from the Keychain. Choose **Always Allow**. The same may happen once for Limita's own DeepSeek key after an update.

### If macOS won't open Limita

If there is no **Open Anyway** button, or macOS says the installer "is damaged and can't be opened", remove the download quarantine from that file alone and open it again:

```bash
xattr -d com.apple.quarantine ~/Downloads/Limita-*.pkg
```

If it is the installed app that macOS blocks, do the same for the app:

```bash
xattr -dr com.apple.quarantine /Applications/Limita.app
```

This only touches Limita; every other app is still checked as before. Updates installed with the **⤓** button need nothing of the kind.

As a last resort, you can turn off Gatekeeper, the check that blocks the app, for the whole Mac. This is not recommended: while it is off, macOS no longer checks any app you open.

1. Run `sudo spctl --master-disable`.
2. On macOS 15 or later this only unlocks a setting: open **System Settings → Privacy & Security** and set **Allow applications from** to **Anywhere**.
3. Open the installer or Limita once.
4. Turn the check back on with `sudo spctl --master-enable`. Limita should keep opening; if macOS blocks it again, use the `xattr` command above.

## Updates

Limita checks GitHub Releases at launch and every 3 hours. You can turn that off, or check right away, in **Settings → Updates**. While a newer version is out, an **⤓** button shows in the dashboard header. The first time the dashboard shows it after launch, the button spells out the new version for 8 seconds with a **CLICK TO UPDATE** prompt and then folds back; nothing else changes until you click it.

Updates are installed only after their signature checks out:

- **macOS.** Each release's DMG is signed with an Ed25519 key that only the maintainer holds, and the signature is published next to it as `Limita-<version>.dmg.sig`. Limita downloads both, checks the signature against the public key built into the app, and checks that the DMG holds Limita itself (bundle id and version) before touching anything. Only then is the old copy in Applications set aside, the new one copied in and opened. If copying fails, the old copy is put back. A tampered or unsigned download is refused and the installed copy stays as it is.
- **Windows.** The installer is signed for [Tauri's updater](https://v2.tauri.app/plugin/updater/), and `latest.json` on the release carries its signature. The app checks it against the public key built into the app before running the installer, which then reopens Limita.

The private keys are not in this repository. Updates come only from this repository's releases, over HTTPS. Since 0.24.1 the Mac app reads them from github.com itself rather than GitHub's API, which allows only 60 requests an hour per address without a login and so could answer "403" on a shared network or VPN.

The `limita` command is part of the app, so an update brings both. If Limita runs from a folder it cannot write to, the button opens the release page instead. The first version with the button is 0.13.0: from an older version, install the latest release by hand once. On macOS, every new build asks again for access to `Claude Code-credentials` in the Keychain, and to Limita's own DeepSeek key if you connected DeepSeek, as a manual reinstall does; choose **Always Allow**.

## iTerm2

The plugin adds a **Limita** component to iTerm2's status bar:

```text
🟢 Claude 5h 52% · 7d 49% used  │  🟢 Codex 5h 80% · 7d 64% left  │  🟢 DeepSeek ¥86.40
```

It appears only in tabs where Claude Code or Codex is running and lists every service
you have connected in Limita. In other tabs the plugin hides the whole status bar, so it
takes no room. When the bar is short of room only the 5-hour limits are shown. A click
opens the Limita dashboard. The plugin reads what the running app shows, so Limita must
be running; without it the component says `Limita: not running`.

1. Download `limita.py` from [Releases](https://github.com/realfamousbae/limita/releases/latest).
2. In iTerm2, open **Settings → General → Magic** and turn on **Enable Python API**.
3. Put the plugin into iTerm2's AutoLaunch folder, so it starts with iTerm2:

   ```bash
   mkdir -p ~/Library/Application\ Support/iTerm2/Scripts/AutoLaunch
   mv ~/Downloads/limita.py ~/Library/Application\ Support/iTerm2/Scripts/AutoLaunch/
   ```

4. Start it once from the menu bar: **Scripts → AutoLaunch → limita.py** (restart iTerm2 if
   AutoLaunch is not there yet). The first run asks to download iTerm2's Python runtime;
   allow it.
5. **Settings → Profiles → Session**: turn on **Status bar enabled** and click
   **Configure Status Bar**. Drag **Limita** from the component menu down into
   **Active Components** and click **OK**.

To make it look like the rest of the terminal, open **Configure Status Bar → Advanced…**:

- **Font**: choose the font of your profile (**Profiles → Text**).
- **Centred**: choose the **Tight packing** layout, then put a **Spring** on each side of
  Limita.
To keep the status bar and the limits in every tab, select Limita in **Configure Status
Bar**, click **Configure Component** and turn off **Only while Claude Code or Codex runs**.
The plugin hides the bar only in profiles whose bar holds Limita; the profile itself is
left as it is. Other components in that bar hide with it.

With a script in AutoLaunch, iTerm2 stops opening a window at startup. To keep that window,
turn on **Settings → General → Startup → Always open at least one terminal window at
startup**.

## Git

The **GIT** view shows what you committed next to what you spent on tokens. It is off until you connect it. macOS only for now.

1. In **Settings → Providers** click **Open in Terminal** under **Git**, at the top, and choose your project folders and Git addresses there. Close it when you are done.
2. Click **Connect** next to **Git**. macOS may ask for access to the **Limita CLI** Keychain item, or to a folder such as Documents that holds your projects.
3. Open **ACTIVITY** in the dashboard and choose **GIT**.

- Commits are read when the panel is open, at most every 5 minutes, and on **Refresh**. While `limita` is open in a terminal its storage is locked, so the dashboard keeps the last numbers and says when they are from.
- Your own commits count, without merges, for up to 26 weeks. Authors, folders and excluded files follow the settings you made in the terminal.
- Tokens belong to the project whose folder the Claude Code or Codex session ran in; sessions elsewhere are under **Other**. **No project data** is what was spent on days whose session logs are gone: Claude Code deletes its own after 30 days by default.
- The view puts commits and tokens of the same day side by side. It does not say which code an AI wrote.

## Limita in the terminal

```sh
limita
```

opens an interactive recap of your local repositories: a calendar, projects, languages, records and diffs, with your AI tokens for the same period. [`cli/README.md`](cli/README.md) covers its keys, filters and privacy ([на русском](cli/README.ru.md)).

On macOS you can also open it from Limita: **Open in Terminal** in the **GIT** view or in **Settings → Providers**. The first time, Limita asks which of your terminals to use: Ghostty, iTerm, Warp, kitty, WezTerm, Alacritty, macOS's own Terminal or any other that can run programs. Change the choice next to that button in Settings. Some terminals ask for permission before they run it.

The command ships inside the app and works on macOS and Windows. The installer puts it on your `PATH`; open a new terminal window after installing. On a Mac that updated with the **⤓** button from a version without the command, click **Add limita Command…** in **Settings → Providers** once.

It replaces lcommit-recap. The first start copies your folders, profiles and settings from it.

## DeepSeek

DeepSeek bills per token from a prepaid balance, with no 5-hour or weekly limits, so Limita shows the balance instead, on macOS and Windows alike.

1. Create an API key at [platform.deepseek.com/api_keys](https://platform.deepseek.com/api_keys). A separate key just for Limita is a good idea: it only needs to read the balance.
2. In Limita open **Settings → Providers**, paste the key next to **DeepSeek** and click **Connect**. Limita checks it with DeepSeek first; a key DeepSeek rejects is not saved.
3. Optionally set a **Low balance alert**, in the balance's currency.

What the column shows:

- **BALANCE LEFT**: the balance as a share of what it was right after your last top-up, with the money beside the bar. Under it, how many days the balance lasts at your average pace, or **CALLS REJECTED · TOP UP** once DeepSeek stops serving requests.
- **SPENT TODAY**, **THIS MONTH** and **PER DAY** (the average over the last week), plus **TOPPED UP** and **GRANTED** when part of the balance is a grant, and any balance in a second currency.

DeepSeek's API reports only the current balance (its documented `GET /user/balance`), so spending is worked out by Limita: every time the balance drops between two readings, the drop counts as spent; a rise is a top-up. That has a few consequences:

- The history starts when you connect DeepSeek and grows only while Limita runs. **PER DAY** and the forecast appear after a day of history; until then they read **Collecting data**. Spending while Limita was not running shows up at the next reading.
- Granted money that expires also lowers the balance and counts as spent; DeepSeek does not say which is which.
- The numbers are for the whole account, not per key, and there is no per-model or per-token breakdown.

The key is kept in your login Keychain on macOS (item `com.limita.app.deepseek`) and in the Windows Credential Manager on Windows (`Limita/deepseek-api-key`), and only sent to `api.deepseek.com`. **Disconnect** removes the key and the balance history.

## Provider subscriptions and API billing

Open **Settings → Providers** to connect each plan or API account. Limita uses read-only usage and billing requests.

- **Z.ai** uses a plan API key for **Coding Plan**. Sign in to the Z.ai billing console from **Z.ai API** to read the balance and charges. Reconnect if the session expires.
- **Qwen** uses the [Bailian CLI](https://docs.modelstudio.console.alibabacloud.com/en/model-studio/cli/installation) for **Coding Plan** and **Token Plan**. Sign in with `bl auth login --console --console-site international`. For **Qwen API**, install [Alibaba Cloud CLI](https://www.alibabacloud.com/help/en/cli/quickly-start-using-alibaba-cloud-cli) with Model Studio, STS and billing commands and configure a profile with read access to those resources.
- **OpenCode Go** uses an OpenCode API key. For **OpenCode API**, enter a Console key with Usage read access and your workspace ID. For balance access, use a key with Billing read access or sign in as a workspace owner or admin.
- **OpenRouter** accepts a standard key for its own usage, or a Management key for account credits and model history.

API cards show available balances and spending totals. A balance bar appears when the provider reports a reference amount, and an estimated runway appears when seven completed days of spending support it. Each API graph opens on **Tokens** where the provider reports them: OpenRouter with a Management key, OpenCode API and Z.ai API. It can switch to **Models** (spending by model) and **Money**. DeepSeek, Qwen API and OpenRouter with a regular key do not give Limita token counts, so their graphs stay in money. Local activity stays in its own card. To disconnect a provider, choose **Disconnect** in its card menu or in Settings. The summary covers the visible days and shows the total, top model, peak day, average per reported day, active days and reported days, in tokens or money to match the graph. Missing data and a reported zero have distinct tooltips. **Week** uses bars. **Month** and **All** use the same calendar grid and hover details as the local activity cards. DeepSeek spending is estimated from balance changes.

To try the providers locally, run `scripts/fake-api.py serve` and launch Limita with `LIMITA_FAKE_PROVIDERS=1`. The script header lists the demo keys. Demo settings, history and keys use separate storage.

## Keeping Claude up to date

Claude Code's login token is **short-lived**, and only Claude Code itself renews it, while it is running. Limita reads that token but never renews it, because renewing it from outside could sign Claude Code out.

So after a long break from Claude Code, typically several hours, Claude's numbers stop updating:

- the dashboard shows **"Claude Code login expired … — open Claude Code to renew it"**;
- the last known numbers stay visible, dimmed and marked **STALE DATA**.

**To fix it, start Claude Code** (run `claude` in a terminal, or open it in your editor), then press **↻** in Limita or wait for the next refresh. Live data comes back as soon as Claude Code has renewed the login. Codex is not affected.

A long-lived token from `claude setup-token` does not help here: it only allows model requests, not reading usage limits.

## Wrong system clock

Limita compares each reset time with your computer's clock. A window whose reset time has passed is treated as reset, so it shows **0 %** and **"window reset"** until fresh numbers arrive.

If the clock runs ahead, a 5-hour window that is still open looks reset: the 5-hour limit seems to vanish while the weekly limit, whose reset is days away, still shows normally. This can happen after reinstalling or downgrading macOS, when the date and time are no longer set automatically.

**To fix it,** turn on **System Settings → General → Date & Time → Set time and date automatically** and check the time zone (on Windows: **Settings → Time & language → Date & time → Set time automatically**), then press **↻** in Limita.

## Data sources

| | Claude | Codex | DeepSeek |
|---|---|---|---|
| **Live** | `GET api.anthropic.com/api/oauth/usage` with Claude Code's OAuth token | `codex app-server` → `account/rateLimits/read` (official; auth stays in the CLI) | `GET api.deepseek.com/user/balance` with your API key (official) |
| **Fallback** | Claude Code status line, set up when you connect Claude Code | Latest `rate_limits` in `~/.codex/sessions/**/rollout-*.jsonl` | The last reading, marked stale |
| **Extras** | Usage credits, cloud session credits; plan from `GET api.anthropic.com/api/oauth/profile` | Limit resets, credit balance | Spending and forecast from Limita's own balance history |
| **Resets for everyone** | `GET claude-resets.com/api/resets` | `GET codex-reset.com/api/forecast` | none: no limits to reset |

**Reset trackers.** Resets that a service gives everyone are taken from two independent trackers, not from Anthropic or OpenAI: [claude-resets.com](https://claude-resets.com) (data under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)) and [codex-reset.com](https://codex-reset.com). Thanks to both. Each line in the dashboard credits its tracker. Limita asks the tracker of each connected service at launch and every 15 minutes, with a `User-Agent` that names Limita, and backs off when a tracker asks it to. A reset Claude's tracker has not confirmed yet is shown but not announced.

**Claude usage API.** The endpoint is undocumented, the same one Claude Code's `/usage` uses, and it may change without notice. Limita reads the token from Claude Code's Keychain item `Claude Code-credentials`; macOS asks once. The token is only sent to `api.anthropic.com`. Limita never stores or refreshes it; see [Keeping Claude up to date](#keeping-claude-up-to-date).

**Claude status line.** **Connect** next to Claude Code in **Settings → Providers** adds Limita to `statusLine` in `~/.claude/settings.json`:

- An existing status line is wrapped, not replaced. Limita saves the limits and runs your command with the same input, so its output is unchanged.
- **Disconnect** restores it. A backup is kept as `settings.json.limita-backup`.
- Connect from `/Applications`: a build-folder path disappears after a clean build.

## Privacy

- Limita requires no separate account and collects no analytics. Connected providers can require an API key, a CLI profile or a provider sign-in.
- Limita sends usage and billing requests to the providers you connect and checks GitHub for updates. It talks to `claude-resets.com` and `codex-reset.com` for the reset trackers, only for connected services. These requests carry nothing about you or your usage.
- The DeepSeek API key stays in your Keychain (the Credential Manager on Windows) and is only sent to `api.deepseek.com`. The balance history, `deepseek-balance.json` in `~/Library/Application Support/Limita/` (`%APPDATA%\Limita\` on Windows), holds dated balances and nothing else.
- Limita stores its API keys and provider session credentials in Keychain or Windows Credential Manager. Its local spending history contains daily totals and model breakdowns. Disconnect removes the selected API connection and its local history. Claude and Codex activity is aggregated locally from the session logs in `~/.claude/projects` and `~/.codex`, so sessions in a container, a virtual machine or on another computer are not included. Limita does not upload prompt or response text.
- With Git connected, Limita runs its own `limita` command on this Mac and passes it the working folders found in your session logs. It gets back daily counts and short repository names, without paths, addresses, commit titles or code. Limita keeps them in memory only.
- The Claude status-line cache (`~/Library/Application Support/Limita/claude-status.json`) holds only the two windows and a timestamp.
- For the iTerm2 plugin, the app writes what the dashboard shows to `~/Library/Application Support/Limita/snapshot.json`: percentages, reset times, the DeepSeek balance and status, nothing else. The file is removed when Limita quits.

## Build from source

The macOS app lives in `macos/`; the Windows app in [`windows/`](windows/README.md).
Requires macOS 14+, Xcode 15+, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and [Rust](https://rustup.rs) for the `limita` command in `cli/`. A Release build is universal: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

```bash
cd macos
swift test
xcodegen generate
xcodebuild -project Limita.xcodeproj -scheme Limita -configuration Release build
```

`macos/Limita.xcodeproj` is generated from `macos/project.yml`. Run `xcodegen generate` after adding or removing files.

`macos/scripts/make-pkg.sh` builds a Release copy and packages it as `macos/build/Limita-<version>.pkg`, the installer for new users. `macos/scripts/make-dmg.sh` packages the same app as `macos/build/Limita-<version>.dmg`, which installed copies update from, and signs it with `macos/scripts/sign-update.sh` (the key is read from `~/.limita-signing/macos-ed25519.key` or `LIMITA_SIGNING_KEY`). To try plans you do not have, `scripts/fake-api.py` serves made-up limits, balances and spending, and `LIMITA_CLI=<path to scripts/fake-cli>` gives made-up commits. See [Provider subscriptions and API billing](#provider-subscriptions-and-api-billing). To try an update locally, serve a release JSON shaped like GitHub's and start Limita with `LIMITA_UPDATE_FEED=<its URL>`; `LIMITA_UPDATE_INSTALL=1` installs it without a click. The prime-time badge animation, `prime-time.webp` for both apps, is built from `assets/design/prime-time-source.webm` by `scripts/prime-time-sprite.sh` (needs ffmpeg and cwebp). Artwork both apps use (that animation, the status glyph, the service logos) lives once in `assets/shared/`; `scripts/sync-assets.sh` copies it to the asset catalog and the Windows folders, and `--check` verifies the copies, including the status glyph and app icons used by the site. Run `scripts/render-brand-icons.sh` on macOS to regenerate the icons from `assets/design/limita-mark.svg`. It requires `rsvg-convert`, ImageMagick and `iconutil`.

Live-update failures are logged: `log show --predicate 'subsystem == "com.limita.app"' --last 1h`.

```text
macos/
├── Limita/
│   ├── App/        lifecycle, status item, CLI entry for the status-line hook
│   ├── Data/       readers, live clients, Claude status-line setup
│   ├── Models/     limit windows, service state, balances
│   ├── UI/         panel controller, pill, dashboard, layout, font
│   └── Resources/  app icon, menu-bar icon, bundled font
├── Tests/LimitaTests/
├── integrations/   the iTerm2 status-bar plugin
├── Packages/CZstd/ decoder for Codex's compressed logs
├── scripts/        the `limita` build phase, packaging and update signing
└── installer/      texts and script of the PKG
cli/                the `limita` command (Rust), bundled with both apps
windows/            the Windows app (Tauri + Rust)
assets/             artwork shared by both apps (shared/) and its sources (design/)
scripts/            asset sync, prime-time sprite
docs/               banners and screenshots
```

## Windows

Limita also runs on Windows 10 and 11: a tray icon coloured by the highest alert level, the same
dashboard next to it, and the hover pill in the middle of the top edge of any screen. The
pill stays out of the corners, where menus and window buttons are, and never appears over
full-screen apps and games, borderless ones included. Both apps share one version and one
release.

1. Download `Limita_<version>_x64-setup.exe` from the latest of the [Releases](https://github.com/realfamousbae/limita/releases/latest); as on macOS, 0.13.0 and later update themselves.
2. Run it; it installs for your user, no administrator rights needed. The installer is not
   signed yet: on the SmartScreen warning choose **More info → Run anyway**.
3. For the [recap in the terminal](#limita-in-the-terminal), open a new terminal window and run `limita`, or choose **Limita CLI** in the Start menu.

Provider connections, spending charts, Settings and rebindable shortcuts are available on Windows. The Windows
app is built with Tauri and Rust in [`windows/`](windows/README.md), which
covers the differences from macOS, troubleshooting and building from source;
[`docs/platform-parity.md`](docs/platform-parity.md) tracks every difference between the two apps.

## License

MIT, see [LICENSE](LICENSE). The bundled JetBrains Mono Nerd Font is under the SIL Open Font License 1.1, see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Limita is not affiliated with the providers it supports. Provider logos only name the service whose numbers are shown; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
