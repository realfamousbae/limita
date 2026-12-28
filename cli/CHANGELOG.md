# Changelog

## Unreleased

- Add `lcommit-recap export --json`: daily commit and line counts with short repository names, for Limita and other local tools.
- Show AI tokens from Limita in the recap stories and the analysis tab. The switch is in Settings.
- Wait up to three seconds for busy storage at startup instead of opening with empty settings.

## 0.4.0 · First public release

- Ship a universal macOS PKG, a Windows x64 MSI, a Linux amd64 DEB and four portable archives.
- Add optional GitHub release checks, a signed update manifest, explicit installation confirmation and `--offline`.
- Support encrypted storage through macOS Keychain, Windows Credential Manager and Linux Secret Service.
- Suggest profiles by unique author address and retain existing user settings.
- Add bilingual documentation, keyboard tour and reproducible illustrations.

## 0.3.0 · Local preview

- Inspect commit and file patches in unified or split view. Search, navigate files and opt in to loading beyond the first 5,000 lines.
- Preview Ocean, Mint, Amber and Violet in the settings dialog.

## 0.2.0 · Local preview

- Add keyboard focus to the calendar, top projects and records. Adapt panels to terminal sizes down to 40×12.
- Show a project preview on wide terminals and make all six recap stories responsive.

## 0.1.0 · Local preview

- Introduce local Git discovery, author profiles, time filters, commit statistics, reflog activity and an encrypted macOS cache.
