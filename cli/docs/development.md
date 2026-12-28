# Разработка · Development

[Установка готовой версии / Install a release](installation.md) · [Выпуск / Release process](releasing.md)

## Среда / Prerequisites

Используйте актуальный стабильный Rust, Cargo, Git и компилятор C. Для работы в терминале нужен UTF-8. Для проверки интерфейса используйте вымышленные данные. Команды ниже предназначены для разработки. Обычным пользователям достаточно готового пакета.

Use current stable Rust with Cargo, Git, a C compiler and a UTF-8 terminal. Build with the committed lockfile. Release users can skip all build tools.

| Платформа / Platform | Подготовка / Setup |
| --- | --- |
| macOS | Xcode Command Line Tools, native Apple frameworks and Keychain |
| Ubuntu / Debian | `build-essential pkg-config perl libdbus-1-dev`. For persistent storage use a Secret Service provider in the user's D-Bus session |
| Windows x64 | MSVC Rust host, Visual Studio C++ Build Tools, Windows SDK, Git for Windows, Perl and a native build environment for vendored OpenSSL |

```sh
cargo build --locked
cargo run --locked -- --offline --memory
cargo install --path . --locked
```

Команда установки помещает бинарник в каталог Cargo. Сборка из исходников не заменяет себя через встроенный updater. Чтобы обновить её, получите исходники нужной версии и повторите установку.

The last command installs into Cargo's binary directory. A source build can notify you of a release but never replaces itself. Update the checkout and repeat the install command to upgrade.

## Карта проекта / Code map

| Модуль / Module | Назначение / Responsibility |
| --- | --- |
| `src/app.rs`, `src/app/` | Application state, keyboard navigation and asynchronous scan results |
| `src/menu.rs`, `src/menu/` | First run, settings drafts, input validation and detail pages |
| `src/git.rs`, `src/git/history.rs`, `src/git/patch.rs` | Repository discovery, incremental history, reflog and bounded patch streaming |
| `src/stats.rs`, `src/stats/` | Author filters, deduplication, calendar periods, file and language statistics |
| `src/export.rs`, `src/limita.rs` | JSON totals for other local tools, AI token history read from Limita |
| `src/patch.rs`, `src/viewer.rs` | Diff row mapping, cancellation, search and scrolling |
| `src/ui/charts.rs`, `src/ui/activity/` | Dashboard layout and activity calendar |
| `src/ui/explore/`, `src/ui/story/`, `src/ui/diff/` | Projects, analysis, device history, recap chapters and patch rows |
| `src/ui.rs`, `src/ui/chrome.rs`, `src/ui/dialog.rs` | Shared rendering, keyboard hints and dialogs |
| `src/vault.rs`, `src/vault/` | Encrypted settings and snapshots, per-user filesystem checks and native credential stores |
| `src/updates.rs`, `src/updates/`, `src/ui/updates.rs` | Release checks, confirmation, download verification and platform handoff |
| `packaging/` | Native installers, portable archives, release metadata and CI verification |

## Проверки / Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Обычные тесты используют синтетические репозитории и локальный HTTP-сервер с временным ключом. Платформенные проверки установки выполняются только на одноразовых машинах CI. Не запускайте сценарии упаковки на рабочем компьютере. В них есть команды системной установки и удаления.

Ordinary tests use synthetic repositories and a loopback release server with a disposable signing key. Installer checks belong on ephemeral CI runners. Packaging scripts install and remove system software.

Two checks are explicitly opt-in. The first creates and removes a unique credential and a temporary vault. The second compares an actual complete local repository against Git. Set the environment variable to a path list using the separator for your OS.

```sh
cargo test --locked vault::tests::disposable_keychain_roundtrip -- --ignored --exact
LCOMMIT_SMOKE_REPOS="$HOME/Projects/example" cargo test --locked local_repository_smoke -- --ignored
```

## Материалы / Project assets

- `python3 scripts/render-readme.py` reproduces the bilingual SVGs from fictional fixtures. Keep paths, personal addresses, patches and screenshots from real repositories out of the tour.
- When the dependency graph changes, use `cargo fetch --locked` followed by `python3 scripts/licenses.py`. Check the generated notices, including the native SQLCipher and OpenSSL components.
- Keep the RU and EN user-facing text in sync. Cover 40×12, 80×24 and wide terminals. Verify a narrow-to-wide transition while a dialog, diff, filter or story is active.
