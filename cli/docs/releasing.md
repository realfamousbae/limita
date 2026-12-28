# Выпуск lcommit-recap

Обычный push в ветку, pull request и ручной запуск [CI](../.github/workflows/ci.yml) проверяют весь процесс с одноразовой парой Ed25519. У такого запуска нет ключей выпуска. Файлы из его артефакта `checked-bundle` предназначены только для проверки.

Push тега вида `v0.4.0` запускает [подготовку черновика](../.github/workflows/release.yml) в `realfamousbae/lcommit-recap`. Публикация остаётся за владельцем репозитория. Только у задания `draft` есть право `contents: write`. Оно скачивает проверенный комплект без checkout и вызывает [gh release create](https://cli.github.com/manual/gh_release_create) с параметрами `--verify-tag --draft`.

## Ключ обновлений

В настройках **Settings → Secrets and variables → Actions** задайте два значения для одной пары Ed25519. Используйте стандартный Base64 с заполнением, одной строкой.

| Тип | Имя | Содержимое перед кодированием |
| --- | --- | --- |
| Variable | `LCOMMIT_UPDATE_PUBLIC_KEY` | 32 байта открытого ключа без заголовка DER |
| Secret | `LCOMMIT_UPDATE_PRIVATE_KEY` | Закрытый ключ PKCS#8 в формате DER без шифрования |

Храните резервную копию закрытого ключа в защищённом хранилище вне репозитория. Ограничьте право на создание и изменение тегов `v*` и проверяйте изменения workflow и скриптов упаковки до выпуска. Замена пары влияет на уже установленные версии. Они доверяют встроенному открытому ключу и отклонят подпись другой пары.

Для первой публикации создайте отдельную пару Ed25519 на доверенной машине. Задайте `KEY_FILE` как новый абсолютный путь вне рабочего каталога, в приватной папке. Не используйте для релизов ключ SSH. Команда OpenSSL 3 запросит пароль для защиты PEM.

```bash
(umask 077 && test ! -e "${KEY_FILE:?Set KEY_FILE outside the checkout}" && openssl genpkey -algorithm ED25519 -aes-256-cbc -out "$KEY_FILE")
```

Для уже созданного ключа пропустите генерацию. Чтобы перенести ключ в Actions из доверенной оболочки с OpenSSL 3 и GitHub CLI, укажите путь в `KEY_FILE`, проверьте активный аккаунт и репозиторий. Следующие команды **изменяют настройки репозитория** и нужны только при первичной настройке или согласованной смене ключа.

```bash
set -euo pipefail
repo=realfamousbae/lcommit-recap
openssl pkey -in "$KEY_FILE" -pubout -outform DER |
  tail -c 32 | openssl base64 -A |
  gh variable set LCOMMIT_UPDATE_PUBLIC_KEY --repo "$repo"
openssl pkcs8 -in "$KEY_FILE" -topk8 -nocrypt -outform DER |
  openssl base64 -A |
  gh secret set LCOMMIT_UPDATE_PRIVATE_KEY --repo "$repo"
```

Сборки получают только открытый ключ. Закрытый ключ выпуска поступает в шаг подписи задания `manifest` после проверок установщиков. Несовпадение пары останавливает выпуск. Подписываются точные байты UTF-8 файла `latest.json` вместе с завершающим переводом строки. Файл `latest.json.sig` содержит Base64 от 64 байт подписи. Переформатирование JSON меняет подпись.

## Подпись пакета macOS

Без секретов Apple CI формирует обычный установщик без подписи Developer ID. Исполняемые файлы получают локальную подпись ad hoc. В описании черновика появится предупреждение о Gatekeeper. Подпись Ed25519 для обновлений обязательна при любом варианте.

Для подписи Developer ID задайте все четыре секрета.

| Секрет | Содержимое |
| --- | --- |
| `APPLE_CERTIFICATES_P12` | Base64 одного PKCS#12 с сертификатами Developer ID Application и Developer ID Installer, их закрытыми ключами и промежуточными сертификатами |
| `APPLE_CERTIFICATES_PASSWORD` | Пароль от PKCS#12 |
| `APPLE_APPLICATION_IDENTITY` | Полное имя сертификата Developer ID Application |
| `APPLE_INSTALLER_IDENTITY` | Полное имя сертификата Developer ID Installer |

Для нотарификации дополнительно задайте `APPLE_NOTARY_KEY` с Base64 файла `.p8` команды App Store Connect, `APPLE_NOTARY_KEY_ID` и `APPLE_NOTARY_ISSUER`. Задание ждёт статус `Accepted` и прикрепляет подтверждение к PKG. Неполный комплект секретов останавливает сборку. Подписанный PKG можно выпускать и без нотарификации, если не задан ни один секрет нотарификации. Отдельная нотарификация переносимых архивов не выполняется.

## Проверки и установка

[Общий workflow](../.github/workflows/build.yml) запускает Gitleaks по истории Git, actionlint, ShellCheck, проверку синтаксиса Node.js и аудит Cargo.lock по базе RustSec. Внешние actions закреплены по SHA коммита, загружаемые Gitleaks и actionlint проверяются по SHA-256.

На каждом из четырёх [нативных GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) выполняются форматирование в режиме проверки, Clippy, обычные тесты и отдельный `disposable_keychain_roundtrip`. Linux запускает проверку Secret Service в отдельной сессии D-Bus с временной связкой ключей. Тест `local_repository_smoke` требует личных рабочих копий и в CI не запускается.

| Runner | Архитектура | Системная установка |
| --- | --- | --- |
| `macos-15` | Apple silicon | Универсальный PKG, `/usr/local/bin/lcommit-recap` |
| `macos-15-intel` | Intel | Тот же PKG, проверка обоих срезов Mach-O |
| `ubuntu-24.04` | x86-64 | DEB, `/usr/bin/lcommit-recap`, версии системных библиотек определяет `dpkg-shlibdeps` |
| `windows-2025` | x86-64 MSVC | MSI WiX 3, `%ProgramFiles%\lcommit-recap` и системный Path |

Каждая платформа собирает отдельные исполняемые файлы с `LCOMMIT_DISTRIBUTION=portable` и с системным каналом `pkg`, `deb` или `msi`. Скрипты запускают `--version` и `--help`. Архивы проверяются после распаковки. В корне каждого архива находятся ровно пять файлов — исполняемый файл, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `README.md` и `README.en.md`.

Сценарии установки рассчитаны на одноразовые машины CI. Они действительно меняют системные каталоги. Для проверки замены файлов устанавливается синтетический пакет версии `0.0.1` с переносимым бинарником текущего кода, затем поверх него ставится новый системный пакет. Это проверяет переход установщика между версиями. Совместимость с конкретной предыдущей опубликованной сборкой требует отдельной проверки. На Windows и Linux CI также удаляет установленный пакет, на Windows проверяет очистку Path.

## Подготовка и публикация

1. Сверьте версию пакета в Cargo.toml и Cargo.lock. Подготовьте `docs/releases/X.Y.Z.ru.md` и `docs/releases/X.Y.Z.en.md` без префикса `v` в имени. Нужны оба непустых текста. Используйте стабильную версию без суффиксов. Для MSI максимальные значения частей версии составляют 255, 255 и 65535.
2. Дождитесь успешного CI на выбранном коммите. После согласования выпуска отправьте соответствующий тег `vX.Y.Z`. Существующий черновик вручную проверьте перед повторным запуском. Workflow не заменяет файлы существующего релиза.
3. В черновике проверьте тексты на обоих языках, статус Apple и десять вложений. Для версии 0.4.0 ожидается следующий комплект.

```text
lcommit-recap-0.4.0-macos-universal.pkg
lcommit-recap-0.4.0-macos-arm64.tar.gz
lcommit-recap-0.4.0-macos-x64.tar.gz
lcommit-recap-0.4.0-linux-amd64.deb
lcommit-recap-0.4.0-linux-x64.tar.gz
lcommit-recap-0.4.0-windows-x64.msi
lcommit-recap-0.4.0-windows-x64.zip
latest.json
latest.json.sig
SHA256SUMS
```

4. Опубликуйте проверенный черновик вручную как стабильный релиз и выберите его как Latest. [Проверка опубликованной версии](../.github/workflows/published.yml) по [событию published](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#release) скачает вложения по тегу, проверит подпись, версии, тексты, размеры, имена и хеши. Затем она скачает манифест и подпись через публичный адрес приложения без токена и сравнит с проверенным комплектом. У неё есть только доступ на чтение. При ошибке владелец решает, нужно ли отозвать релиз.

Для независимой проверки поместите только десять вложений в `bundle/files` в чистой рабочей копии соответствующего тега. Передайте заранее известный открытый ключ через переменную окружения `LCOMMIT_UPDATE_PUBLIC_KEY` и выполните `node packaging/release.mjs verify` из корня проекта. Понадобятся Cargo и Node.js. Для отдельной сверки девяти контрольных сумм в каталоге вложений подойдут `sha256sum --check SHA256SUMS` на Linux или `shasum -a 256 -c SHA256SUMS` на macOS.
