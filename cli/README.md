<div align="center">
  <img src="docs/assets/logo.svg" width="72" alt="">
  <h1>Limita CLI</h1>
  <p><strong>Explore a year in Git, down to a single changed line.</strong></p>
  <p>The terminal side of <a href="../README.md">Limita</a>: your local repositories and AI tokens.</p>
  <p><strong>English</strong> · <a href="README.ru.md">Русский</a></p>
</div>

![From the yearly calendar to a commit and its diff](docs/assets/tour-en.svg)

**Which day did you make the most commits?** Select it on the calendar, open the commit list and see exactly what changed. Or press **Space** to flip through the stories about your projects, streaks and personal records.

[Start](#start) · [First run](#first-run) · [Keyboard shortcuts](#keyboard-shortcuts) · [Gallery](#gallery) · [Privacy](#privacy)

## Start

The command comes with the Limita app for macOS and Windows and is updated together with it. After [installing Limita](../README.md#install), open a new terminal window and run

```sh
limita
```

You need Git on your `PATH` and a terminal at least 40 columns wide and 12 rows tall. At 80×24, the full year and both lower panels fit on one screen. You can also open it from Limita on macOS: **Settings → Providers → Open in Terminal**. The first time, it asks which terminal to use.

If you used lcommit-recap before, close it first. On the first start, `limita` copies its folders, profiles and settings, and macOS may ask for access to its Keychain item. The old data stays where it is, so you can uninstall lcommit-recap whenever you like.

## First run

1. **Folders.** Press **L** on the first screen to switch to English. Add the folders that contain your projects. The wizard suggests `~/Projects` if it exists.
2. **Repositories.** Press **Enter** on **Find repositories**, then exclude any folders you want to skip. The scan skips symbolic links and nested `target`, `node_modules`, `dist`, `build`, `.venv` and `vendor` directories. You can select one of those directories directly as a scan root.
3. **Profiles.** Review the suggested Git email addresses. Add any older addresses and GitHub noreply addresses you’ve used. Each profile can have several email addresses and public key fingerprints. If you leave the addresses empty, the recap defaults to all authors.

Choose **Save and open recap** or, if you left the addresses empty, **View all authors**. To see last year’s stories, press `[`, then **Space**. To explore one project, press **F**, then **/** and type part of the path. For a specific date range, press **P**, select **Custom range…** and enter a range such as `2025-01-01..2025-12-31`. Both dates are included.

## Keyboard shortcuts

A ◆ on the border marks the active panel. A › marks the selected row. The shortcuts at the bottom change as you move between panels. Your terminal keeps its usual mouse controls.

| Keys | Action |
| --- | --- |
| **1** … **4** | Switch between Recap, Projects, Analysis and On this device |
| **Tab** / **Shift+Tab** | Move to the next or previous panel |
| **↑ ↓** / **← →** | Move through a list or by day and week on the calendar |
| **Enter** / **Esc** | Open details or go back |
| **P** / `[` / `]` | Choose a period or step backward or forward |
| **F** / **A** | Choose a folder or repository, or filter by profile or author |
| **C** / **D** | Open the commit list or view the selected commit’s full diff |
| **Space** | Open stories, then use ← → to flip through them |
| **/** | Search a list |
| **R** / **I** | Rescan repositories or review scan coverage and errors |
| **S** | Open Settings |
| **?** / **Q** | Open Help or quit from the dashboard |

In the commit details, select a file and press **Enter** to see its diff. Press **D** for the entire patch, including files excluded from the statistics. At 110 columns or wider, the viewer opens **Before** and **After** side by side. Press **V** to switch views. Below 80 columns, the viewer stays in unified mode. Use **/** for a literal, case-sensitive search and **N** or **Shift+N** to move between matches. Use `[` and `]` to switch files, the arrow keys and **PgUp**/**PgDn** to scroll, and **Home**/**End** to jump to the beginning or end of the loaded text.

The viewer initially loads **5,000 lines**, including headers and context. Press **L** to load the rest after confirmation, or **Esc** to stop loading. Change the limit under **S → Diff → Preview lines**. Leave the field blank to restore the default of 5,000. Lines longer than 8 KiB are marked `[>8 KiB]` and stay truncated even after you load the rest of the patch. Search covers the loaded text up to each line’s cutoff.

## Gallery

| Projects and details | Analysis |
| :---: | :---: |
| [![Projects](docs/assets/projects-en.svg)](docs/assets/projects-en.svg) | [![Analysis](docs/assets/analysis-en.svg)](docs/assets/analysis-en.svg) |
| **On this device** | **Stories for the selected period** |
| [![Activity timeline](docs/assets/device-en.svg)](docs/assets/device-en.svg) | [![Recap stories](docs/assets/story-en.svg)](docs/assets/story-en.svg) |
| **Color palettes** | |
| [![Themes](docs/assets/palettes-en.svg)](docs/assets/palettes-en.svg) | |

The illustrations and animation use fictional data. In Settings, choose Russian or English, pick a palette (Ocean, Mint, Amber or Violet) and select a light, dark or monochrome theme. Auto mode uses `COLORFGBG`. Set `NO_COLOR` to disable color.

## How to read the numbers

- The recap identifies authors by email. A public SSH key serves as a shortcut to a profile. A commit can’t tell you which computer or key was used to push it. The recap includes history in local copies regardless of the protocol used to access the repository.
- The scan includes commits reachable from local branches, locally available remote-tracking branches, tags and the HEAD of each selected worktree. Linked worktrees count as one repository. After filtering, each commit hash counts once, in the first project by path. Select a single clone to see its full local history.
- Author timestamps use your local time zone. Weeks start on Monday. For a period still in progress, the comparison covers the same elapsed portion of the previous period. If the previous count was zero, the recap shows the absolute increase.
- Merge commits count separately. Commit size is the sum of lines added and deleted. File paths and extensions determine languages, and each language’s share reflects the number of lines changed. Binary files count toward file change frequency. You can turn off the [exclusions for dependencies and build output](src/stats/files.rs).
- **On this device** shows the remaining HEAD reflog entries for checkouts, resets and completed rebases. The author filter here matches the person who performed the operation. Older entries can expire. Press **I** to see repositories with partial history and any read errors.

## AI tokens

The recap has a story and the analysis tab a line with the tokens of Claude Code and Codex, your favorite model and the peak hour. They are counted like in the app: `limita` takes the history the app saved and reads the session logs that changed since. Until that is done, it shows the saved numbers. Tokens belong to the whole computer, so they appear only with the **All repositories** and **My profiles** filters. Turn them off in **S → Data**.

## For other programs

`limita export --json` prints numbers for the last 26 weeks: commits and lines per day, and short repository names. The app shows them in its GIT view. Paths, email addresses, commit subjects and hashes are never printed. Choose folders in a normal session first.

| Exit code | Meaning |
| --- | --- |
| 0 | JSON on standard output |
| 1 | The input could not be read, or another error |
| 2 | Unknown command |
| 3 | No folders chosen yet |
| 4 | Storage is busy, usually because `limita` is open in a terminal, or unavailable |

To match folders with projects, send `{"directories": ["/path"]}` on standard input. The answer has a project id or `null` for each of them, in the same order.

## Privacy

`limita` works offline: it makes no network requests. It never runs `git fetch` or reads private SSH keys. Diffs and commit subjects stay in memory only while you view them. The session logs of Claude Code and Codex and the app’s `activity.json` are only read, never written.

`limita --memory` skips the credential store, the database and the token history.

SQLCipher encrypts profiles, paths, author email addresses, commit metadata, counts and settings. The encryption key lives in macOS Keychain or Windows Credential Manager. If storage is unavailable, the session runs in memory. An open terminal can show code and author email addresses.

[Development](docs/development.md) · [MIT](../LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)
