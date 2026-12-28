# Установка · Installation

[Русский](#русский) · [English](#english) · [GitHub Releases](https://github.com/realfamousbae/lcommit-recap/releases/latest)

## Русский

Откройте последний **опубликованный** выпуск и скачайте нужный файл из Assets. Проверьте `git --version` в терминале. Рекомендуется Git 2.36 или новее. GitHub-аккаунт для просмотра локальной истории не нужен.

### Проверка файла

Скачайте `SHA256SUMS` из того же выпуска. Вычислите SHA-256 и сравните с соответствующей строкой списка. Ниже вместо FILE укажите путь к скачанному файлу.

| Система | Команда |
| --- | --- |
| macOS | `shasum -a 256 FILE` |
| Linux | `sha256sum FILE` |
| Windows PowerShell | `Get-FileHash -Algorithm SHA256 -LiteralPath FILE` |

При несовпадении не открывайте файл. Контрольная сумма из того же источника помогает заметить повреждённую загрузку. Встроенный механизм обновления дополнительно проверяет цифровую подпись манифеста по открытому ключу выпуска.

### macOS

Откройте `macos-universal.pkg`. Мастер устанавливает команду для Intel и Apple Silicon в `/usr/local/bin/lcommit-recap`. Может потребоваться пароль администратора. Откройте новую вкладку терминала и выполните `lcommit-recap --version`.

Проверяйте статус Developer ID и нотарификации в описании выпуска. Если macOS блокирует установщик, проверьте происхождение файла. В качестве альтернативы доступна сборка из исходников. Не отключайте Gatekeeper.

Если раньше использовали Cargo, выполните `type -a lcommit-recap`. Проверьте, какая копия запускается первой. Пакет не трогает `~/.cargo/bin`. Если системная версия работает и копия Cargo больше не нужна, удалите её через `cargo uninstall lcommit-recap`.

### Linux x64

Для Debian и Ubuntu из каталога загрузок выполните `sudo apt install ./lcommit-recap-0.4.0-linux-amd64.deb`, подставив актуальную версию. Команда устанавливается в `/usr/bin`. Для переносимого архива нужен совместимый с Ubuntu 24.04 пользовательский Linux x64 с glibc и libdbus. Для сохранения настроек нужна активная пользовательская сессия D-Bus с Secret Service, например GNOME Keyring. На сервере без сервиса можно работать с `--memory`.

### Windows x64

Установите Git for Windows с доступом из командной строки. Запустите MSI. Он добавит каталог `%ProgramFiles%\lcommit-recap` в системный Path. Откройте новое окно Windows Terminal и выполните `lcommit-recap --version`. Если запускается другая копия, проверьте `Get-Command lcommit-recap -All`. Подпись манифеста обновления и подпись издателя MSI — разные проверки. В текущей схеме Authenticode не настроен.

### Архивы и исходники

Распакуйте архив для своей архитектуры в отдельную пользовательскую папку. Выполните `./lcommit-recap` на macOS или Linux, `.\lcommit-recap.exe` на Windows. Если архиватор потерял право запуска в Unix, верните его командой `chmod u+x ./lcommit-recap`. Можно добавить эту папку в свой PATH. Из исходников устанавливайте командой `cargo install --path . --locked` из корня проекта после [подготовки среды](development.md).

### Обновление и удаление

Нажмите U. Доступны ручная проверка, список изменений, напоминание через сутки и пропуск версии. Перед установкой сохраните текущие настройки и подтвердите загрузку. Загрузку можно свернуть по U или отменить по Esc. Если пакет загрузился в фоне, вернитесь по U и выберите установку. Для системных пакетов запускается Installer, Windows Installer или dpkg с запросом прав. На Windows скачанный MSI остаётся во временной папке системы до её очистки. Утилита сообщит об успехе после запуска новой версии с сохранённым профилем. Переносимый бинарник заменяется на месте с резервной копией на время замены. При ошибке запуска программа попытается восстановить прежний файл. Для обновления сборки Cargo сначала получите новые исходники, затем повторите установку.

Удаление пакета оставляет личные данные. Для полной очистки **до удаления программы** выберите S → «Удалить данные приложения» и подтвердите выбор. «Очистить кэш» сохраняет профили и настройки.

| Установка | Удаление |
| --- | --- |
| macOS PKG | Удалите `/usr/local/bin/lcommit-recap` и `/usr/local/share/doc/lcommit-recap`, затем выполните `sudo pkgutil --forget io.github.realfamousbae.lcommit-recap` |
| Windows MSI | Параметры → Приложения → Установленные приложения → lcommit-recap |
| Linux DEB | `sudo apt remove lcommit-recap` |
| Архив | Удалите папку программы и её запись в PATH, если добавляли |
| Cargo | `cargo uninstall lcommit-recap` |

## English

Download the right file from the latest published [GitHub Release](https://github.com/realfamousbae/lcommit-recap/releases/latest). Run `git --version` first. Git 2.36 or later is recommended. Local history works without a GitHub account.

Download `SHA256SUMS` from the same release. Compare the entry for your file with `shasum -a 256 FILE` on macOS, `sha256sum FILE` on Linux or `Get-FileHash -Algorithm SHA256 -LiteralPath FILE` in PowerShell. Stop if they differ. The built-in updater also authenticates the manifest against its embedded release key.

- **macOS** — open the universal PKG for Apple Silicon and Intel. The wizard installs `/usr/local/bin/lcommit-recap`. Check the release notes for Developer ID signing and notarization status. If Gatekeeper blocks a package, verify its origin or build from source. Keep Gatekeeper enabled. Use `type -a lcommit-recap` to check for an older Cargo installation.
- **Linux x64** — on Debian or Ubuntu use `sudo apt install ./lcommit-recap-0.4.0-linux-amd64.deb` with the actual filename. The package installs `/usr/bin/lcommit-recap`. Portable builds target Ubuntu 24.04-compatible glibc and libdbus. For persistent storage run a desktop Secret Service such as GNOME Keyring in a D-Bus session. Use `--memory` on headless systems without it.
- **Windows x64** — install Git for Windows, run the MSI and open a fresh terminal. The installer adds `%ProgramFiles%\lcommit-recap` to the machine Path. Use `Get-Command lcommit-recap -All` to spot duplicates. The update manifest signature is independent of Authenticode. This workflow does not sign the MSI with Authenticode.
- **Portable** — extract the matching archive to a writable folder. Run `./lcommit-recap` or `.\lcommit-recap.exe`. On Unix, restore execute permission with `chmod u+x ./lcommit-recap` if necessary. Adding the folder to PATH is optional.
- **Cargo** — [install build prerequisites](development.md), then run `cargo install --path . --locked` from the checkout.

Verify with `lcommit-recap --version`. Press U to check, view notes, postpone for one day or skip a release. Confirm to download. U minimizes the download and Esc cancels it. Reopen U to install a package that finished in the background. System installations launch Installer, Windows Installer or dpkg and may require approval. Windows keeps the downloaded MSI in the temporary folder until cleanup. Portable copies restart after replacement and attempt rollback if the new executable cannot start. For Cargo, obtain current sources and repeat the install command.

Removing the program leaves your data intact. To remove both database and key, choose **S → Erase application data** before uninstalling. On Windows remove the installed app in Settings. On Linux use `sudo apt remove lcommit-recap`. For PKG, remove the binary and documentation directory listed above and forget the package receipt. For portable copies remove the extracted files and optional PATH entry. For Cargo run `cargo uninstall lcommit-recap`.
