# Безопасность · Security

## Сообщить об уязвимости

Используйте **Security → Report a vulnerability** в репозитории GitHub, если кнопка доступна. Если её нет, откройте Issue только с просьбой о приватном канале связи и дождитесь ответа сопровождающего. Не публикуйте детали уязвимости, персональные данные и инструкции по воспроизведению в открытом доступе.

Укажите затронутую версию, ОС, способ установки, последствия и минимальный пример на вымышленных данных. Не присылайте базу, ключи, настоящие патчи или токены. Исправления предназначены для текущей стабильной версии. До первого выпуска принимаются сообщения о состоянии основной ветки.

## Report privately

Use **Security → Report a vulnerability** on GitHub if available. Otherwise, open an issue asking only for a private contact method and wait for a maintainer. Keep technical details out of public issues and pull requests.

Include affected versions, operating system, installation method, impact and a minimal synthetic example. Do not send databases, private patches, keys or tokens. Fixes target the latest stable version, or the default branch before the first release.

## Trust boundaries

- Run the CLI as your own user. Git and the operating system credential service must be trusted. Select folders you control. Git operations are local. The viewer disables external diffs and text conversion and sanitizes terminal controls.
- SQLCipher protects the persistent index at rest. The database includes identities, paths, commit metadata, settings and release status. The application does not persist patch contents. Access to an unlocked account or terminal can expose data. Backups and terminal scrollback are outside the application's control.
- On a locked or unavailable credential store the session falls back to memory. Keep the key and database together if migrating. Never delete or recreate a missing key to try to recover a vault.
- Automatic update checks contact GitHub. `--offline` disables the updater and its release link for this invocation. `--memory` controls local storage only. The client never sends repository metadata in an update request.
- Official packages verify an Ed25519 signature over the exact manifest bytes before trusting artifact names, sizes or SHA-256 digests. Source builds never self-install. If validation fails, keep the current version and report the release tag. The updater signature is separate from Apple Developer ID and Authenticode.

Maintainers should enable private vulnerability reporting before launch. Restrict changes to release tags, signing credentials and the workflows described in [the release guide](docs/releasing.md).
