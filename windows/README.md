# Limita for Windows

Limita for Windows 10 and 11 shows AI subscription limits, API balances and spending in a tray dashboard. The hover pill opens from the top edge of the screen.
Built with [Tauri 2](https://tauri.app) (Rust + WebView2); the macOS app in the repository
root stays native Swift. Windows 10 and 11, x64.

## Install

1. Download `Limita_<version>_x64-setup.exe` from [the latest release](https://github.com/realfamousbae/limita/releases/latest). The
   Windows and macOS apps share a release. The installer targets x64.
2. Run it. It installs for the current user, no administrator rights needed.
3. The installer is not signed yet, so SmartScreen warns about it: **More info → Run anyway**.

Limita lives in the tray only. If Windows hides the icon in the overflow (**^**), drag it
onto the taskbar to keep it visible.

## Using it

- **Tray icon.** Left-click to toggle the dashboard. Right-click for Show Limits,
  Refresh, Settings and Quit. The entire mark follows the most critical connected
  service. It turns yellow at 70% used and red at 90%. Stale readings are muted.
  Without data, the mark is monochrome.
- **Settings.** Use the tray menu, the gear button or **Ctrl+,** in the dashboard.
  General, Dashboard, Providers, Shortcuts and Updates share a single window.
  The selected tab is remembered until Limita quits.
- **Keyboard.** **Ctrl+Alt+L** requests focus even when pinned. **Esc** first
  closes a menu, then hides the dashboard and keeps the pin. **Alt+F4** hides it too.
  Use **Tab** and **Shift+Tab** to move between controls, **Enter** or **Space**
  to activate them, arrows for cards or calendar days, **Ctrl+R** to refresh
  and **Ctrl+Alt+C** to centre a pinned panel.
- **Meters.** Fold per-model rows, credits and unlimited five-hour windows
  into buttons alongside Activity. Real primary limits stay visible.
- **Hover pill.** Push the cursor against the top edge of any screen, between 28% and 75% of its width
  (the corners with menus and window buttons are left alone), for 300 ms. The pill appears and hides 700 ms after you leave it.
  Click it for the dashboard. It never takes keyboard focus and does not appear over
  full-screen or borderless full-screen apps such as games.
- **Holiday look.** From December 1 to January 14 light snow falls behind the numbers. The
  snowflake button in the dashboard or **Settings → General** turns it off.
- **Shortcuts.** By default **Ctrl+Alt+L** opens the dashboard at the top of the screen
  the cursor is on, or closes it; **Ctrl+Alt+H** turns the hover pill on or off;
  **Ctrl+Alt+P** pins the dashboard as a floating window you can drag anywhere. They work
  in other apps too, so Ctrl+Alt+L replaces Reformat Code in JetBrains IDEs and AltGr+L on
  layouts that type a letter with it (Polish ł). Change or turn off any of them in
  **Settings → Shortcuts**: click one and press the new keys with Ctrl, Alt or Win; a
  combination another app already holds is reported there.
- **DeepSeek.** Paste an API key in **Settings → Providers**; Limita checks it with
  DeepSeek and keeps it in the Windows Credential Manager. The column shows the balance,
  what you spent and how long it lasts; see [DeepSeek](../README.md#deepseek).
- **Other providers.** Z.ai, Qwen, OpenCode and OpenRouter use the [same connections as macOS](../README.md#provider-subscriptions-and-api-billing). Each API card has its own spending summary. Money is the default and Models appears when model-level spending is available. Week shows daily bars, while Month and All use the calendar. Use **⋯ → Disconnect** to remove one connection.

What is shown, the refresh intervals, colours and countdowns match the macOS app; see the
[main README](../README.md). macOS also supports hiding
the tray icon from the dashboard and the iTerm2 integration.
[`docs/platform-parity.md`](../docs/platform-parity.md) lists every difference.

## What differs from macOS

| | Windows |
|---|---|
| Claude login | `%USERPROFILE%\.claude\.credentials.json` (Claude Code keeps it there on Windows); no Keychain prompt |
| Limita's files | `%APPDATA%\Limita\` — `settings.json`, `claude-status.json`, `activity.json` (tokens per day), `deepseek-balance.json` (the balance history), `wrapped-statusline.json`, `resets.json` (the limit resets already seen); the Claude hook also edits `~/.claude/settings.json` |
| DeepSeek API key | the Windows Credential Manager, generic credential `Limita/deepseek-api-key` (`Limita/fake/deepseek-api-key` while `LIMITA_DEEPSEEK_API` points at the fake server); never in `settings.json`. **Disconnect** removes it |
| API connections | Limita stores provider keys and session credentials in Windows Credential Manager. Daily spending history is stored in per-provider `*-spend.json` files under `%APPDATA%\Limita`. |
| Status-line hook | `"<install dir>/limita-cli.exe" --capture-claude-status`; your own status line is kept in `wrapped-statusline.json` and run through Git Bash (or `cmd` without it) |
| Updates | [Tauri's updater](https://v2.tauri.app/plugin/updater/) reads `latest.json` from the latest release, checks the installer's signature and runs it in passive mode, then Limita reopens |
| Notifications | limit resets and a low or exhausted DeepSeek balance come as Windows notifications, whose activation opens the running dashboard |
| Codex CLI | an npm install (`%APPDATA%\npm\codex.cmd`) is started through its native `codex.exe`; the process tree is killed if it hangs |

## The two console programs

`cli\limita.exe` in the install folder is the [`limita` command](../README.md#limita-in-the-terminal). It has a folder
of its own because the app is `limita.exe` too. The installer adds that folder to your `PATH` and
**Limita CLI** to the Start menu; uninstalling removes both and leaves your recap settings in
`%LOCALAPPDATA%\Limita CLI`. To remove those, choose **Erase application data…** in `limita` first.

## Checking a machine

`limita-cli.exe` sits next to `Limita.exe` in the install folder
(`%LOCALAPPDATA%\Limita`). Run it from a terminal to check where Limita finds the installed tools,
without the app and without changing anything:

```powershell
& "$env:LOCALAPPDATA\Limita\limita-cli.exe" --dump
```

The default report only checks installation paths and file presence. It skips provider requests, credentials, settings and logs. For a dashboard snapshot, run `scripts/fake-api.py serve`, set `LIMITA_FAKE_PROVIDERS=1` and choose an absolute `LIMITA_DEMO_HOME` for the test profile. Disconnect Claude Code in Settings before uninstalling to restore its status line. If the app cannot open, run `limita-cli.exe --remove-hook` while the executable is still installed.

## Build from source

Needs Rust (stable, MSVC or GNU on Windows), Node.js 22 and, on Windows, WebView2
(preinstalled on Windows 11).

```bash
cd windows
cargo test -p limita-core -p limita-cli   # the core runs and tests on macOS too
cd app
npm ci
npm run sidecar
npm run build
cargo test --locked -p limita
npx playwright install chromium --only-shell
npm run test:ui
npm run tauri dev                         # the app itself; also runs on macOS for UI work
npm run tauri build                       # the NSIS installer, on Windows
```

CI builds x64 with MSVC. When `rustc -vV` reports a GNU host, pass the target
explicitly so the Tauri bundler resolves the CLI sidecar and WebView2 loader
for the installed toolchain.

```powershell
npm run tauri build -- --target x86_64-pc-windows-gnu --bundles nsis
```

The [performance checks](../docs/platform-parity.md#reproducing-the-windows-measurements)
cover an offscreen WebView2 benchmark and a separate idle measurement.

```text
windows/
├── core/   limita-core: sources, store and view model — all logic, no UI, tested anywhere
├── cli/    limita-cli: status-line capture, --dump, --remove-hook (the `limita` command is in ../cli)
└── app/    Tauri app: src-tauri/ (tray, panel, hover pill, Settings window, shortcuts)
            and src/ (the webview UI: main.ts for the panel, settings.ts for Settings)
```

The webview only renders what `core/src/view.rs` produces, so wording, thresholds and
formatting are unit-tested in Rust. `npm run sidecar` builds `limita-cli`, and on
Windows the `limita` command from `../cli`, into `app/src-tauri/binaries/`, where the installer
picks them up. The command needs Perl and a C compiler for its bundled OpenSSL and SQLCipher.
Git Bash's own Perl is incomplete: from there, set `OPENSSL_SRC_PERL` to a full one such as
Strawberry Perl.

CI (`.github/workflows/windows.yml`) checks versions, runs Rust, provider and UI tests and checks an NSIS upgrade on a hosted Windows runner.
