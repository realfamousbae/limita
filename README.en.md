<div align="center">
  <img src="docs/assets/logo.svg" width="72" alt="">
  <h1>lcommit-recap</h1>
  <p><strong>Explore a year in Git, down to a single changed line.</strong></p>
  <p>An interactive recap of your local repositories, right in the terminal.</p>
  <p><a href="README.md">Русский</a> · <strong>English</strong></p>

  <a href="https://github.com/realfamousbae/lcommit-recap/releases/latest"><img alt="Download from GitHub Releases" src="https://img.shields.io/badge/Download-GitHub%20Releases-5ddbb2?style=for-the-badge&amp;labelColor=24283b"></a>
  <p><a href="https://github.com/realfamousbae/lcommit-recap/actions/workflows/ci.yml"><img src="https://github.com/realfamousbae/lcommit-recap/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-7aa2f7" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-24283b" alt="macOS, Linux, Windows"></p>
</div>

![From the yearly calendar to a commit and its diff](docs/assets/tour-en.svg)

**Which day did you make the most commits?** Select it on the calendar, open the commit list and see exactly what changed. Or press **Space** to flip through six stories about your projects, streaks and personal records.

[Installation](#installation) · [First run](#first-run) · [Keyboard shortcuts](#keyboard-shortcuts) · [Gallery](#gallery) · [Privacy](#privacy)

## Installation

You need Git on your `PATH` and a terminal at least 40 columns wide and 12 rows tall. At 80×24, the full year and both lower panels fit on one screen. Prebuilt packages run without Rust.

Open the [latest release](https://github.com/realfamousbae/lcommit-recap/releases/latest) and choose a file whose name ends with the suffix for your platform. Packages appear once a release is published.

| Platform | Installer | Portable archive |
| --- | --- | --- |
| macOS, Apple Silicon | `macos-universal.pkg` | `macos-arm64.tar.gz` |
| macOS, Intel | The same universal `.pkg` | `macos-x64.tar.gz` |
| Linux, x64 | `linux-amd64.deb` for Debian and Ubuntu | `linux-x64.tar.gz` |
| Windows, x64 | `windows-x64.msi` | `windows-x64.zip` |

On macOS and Windows, open the installer and follow the prompts. On Debian and Ubuntu, run `sudo apt install ./lcommit-recap-<version>-linux-amd64.deb` from the download directory, replacing `<version>` with the version in the filename. Then open a new terminal window and run

```sh
lcommit-recap
```

The [platform installation guide](docs/installation.md) covers checksums, signing status, Cargo builds, switching installation methods and uninstalling. If there’s no published release yet, you can [build from source](docs/development.md).

## First run

1. **Folders.** Press **L** on the first screen to switch to English. Add the folders that contain your projects. The wizard suggests `~/Projects` if it exists. You can also turn off GitHub update checks here.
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
| **S** / **U** | Open Settings or Updates |
| **?** / **Q** | Open Help or quit from the dashboard |

In the commit details, select a file and press **Enter** to see its diff. Press **D** for the entire patch, including files excluded from the statistics. At 110 columns or wider, the viewer opens **Before** and **After** side by side. Press **V** to switch views. Below 80 columns, the viewer stays in unified mode. Use **/** for a literal, case-sensitive search and **N** or **Shift+N** to move between matches. Use `[` and `]` to switch files, the arrow keys and **PgUp**/**PgDn** to scroll, and **Home**/**End** to jump to the beginning or end of the loaded text.

The viewer initially loads **5,000 lines**, including headers and context. Press **L** to load the rest after confirmation, or **Esc** to stop loading. Change the limit under **S → Diff → Preview lines**. Leave the field blank to restore the default of 5,000. Lines longer than 8 KiB are marked `[>8 KiB]` and stay truncated even after you load the rest of the patch. Search covers the loaded text up to each line’s cutoff.

## Gallery

| Projects and details | Analysis |
| :---: | :---: |
| [![Projects](docs/assets/projects-en.svg)](docs/assets/projects-en.svg) | [![Analysis](docs/assets/analysis-en.svg)](docs/assets/analysis-en.svg) |
| **On this device** | **Stories for the selected period** |
| [![Activity timeline](docs/assets/device-en.svg)](docs/assets/device-en.svg) | [![Recap stories](docs/assets/story-en.svg)](docs/assets/story-en.svg) |
| **Color palettes** | **App updates** |
| [![Themes](docs/assets/palettes-en.svg)](docs/assets/palettes-en.svg) | [![Updates](docs/assets/updates-en.svg)](docs/assets/updates-en.svg) |

The illustrations and animation use fictional data. Version 0.4.1 appears only as an example of an update notification. In Settings, choose Russian or English, pick a palette (Ocean, Mint, Amber or Violet) and select a light, dark or monochrome theme. Auto mode uses `COLORFGBG`. Set `NO_COLOR` to disable color.

## How to read the numbers

- The recap identifies authors by email. A public SSH key serves as a shortcut to a profile. A commit can’t tell you which computer or key was used to push it. The recap includes history in local copies regardless of the protocol used to access the repository.
- The scan includes commits reachable from local branches, locally available remote-tracking branches, tags and the HEAD of each selected worktree. Linked worktrees count as one repository. After filtering, each commit hash counts once, in the first project by path. Select a single clone to see its full local history.
- Author timestamps use your local time zone. Weeks start on Monday. For a period still in progress, the comparison covers the same elapsed portion of the previous period. If the previous count was zero, the recap shows the absolute increase.
- Merge commits count separately. Commit size is the sum of lines added and deleted. File paths and extensions determine languages, and each language’s share reflects the number of lines changed. Binary files count toward file change frequency. You can turn off the [exclusions for dependencies and build output](src/stats/files.rs).
- **On this device** shows the remaining HEAD reflog entries for checkouts, resets and completed rebases. The author filter here matches the person who performed the operation. Older entries can expire. Press **I** to see repositories with partial history and any read errors.

## Together with Limita

[Limita](https://github.com/realfamousbae/limita) shows Claude Code and Codex limits and tokens. The two apps complement each other, and each works without the other.

- If this computer has Limita history, the recap gains a seventh story and the analysis tab a line with tokens, favorite model and peak hour. The history covers the whole computer, so it appears only with the **All repositories** and **My profiles** filters. Turn it off in **S → Data**.
- `lcommit-recap export --json` gives Limita numbers for the last 26 weeks: commits and lines per day, and short repository names. Paths, email addresses, commit subjects and hashes are never printed. Choose folders in a normal session first. While the recap is open in a terminal, storage is busy and the command exits with code 4.

## Privacy

```sh
lcommit-recap --offline          # Disable network access
lcommit-recap --memory           # Skip the credential store and database
lcommit-recap --offline --memory # Apply both restrictions
```

lcommit-recap reads Git history locally. It never runs `git fetch`, uploads statistics, requires tokens or reads private SSH keys. Diffs and commit subjects stay in memory only while you view them. Limita’s `activity.json` is only read, and never opened with `--memory`.

SQLCipher encrypts profiles, paths, author email addresses, commit metadata, counts and settings. The encryption key lives in macOS Keychain, Linux Secret Service or Windows Credential Manager. If storage is unavailable, the session runs in memory. An open terminal can show code and author email addresses.

By default, the app checks GitHub Releases every three hours while it’s running. GitHub receives the usual network metadata for each request. Installation starts only after you confirm. Press **U** to open Updates or **S** to disable automatic checks in Settings. Official builds verify the manifest’s Ed25519 signature and the package’s SHA-256 checksum. Cargo and third-party builds show instructions for updating manually.

## Contributing

[Contribution guide](CONTRIBUTING.md) · [Development](docs/development.md) · [Changelog](CHANGELOG.md) · [Report a vulnerability](SECURITY.md) · [MIT](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)
