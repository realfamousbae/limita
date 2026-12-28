# Как помочь · Contributing

Спасибо за интерес к lcommit-recap! Обсуждать задачи и присылать изменения можно на русском и английском.

## Сообщить о проблеме

Проверьте существующие Issues. Для новой ошибки укажите версию программы и Git, систему, способ установки, размер терминала, язык и последовательность клавиш. Если результат зависит от даты, приложите часовой пояс и вымышленный пример. Перед публикацией удалите имена организаций, проекты, email, пути и содержимое кода. Уязвимости сообщайте [приватно](SECURITY.md).

## Подготовить изменение

1. Для крупной функции сначала опишите сценарий использования в Issue. Для небольшой правки достаточно pull request.
2. Создайте ветку в своём форке. Старайтесь решать одну задачу за раз.
3. Следуйте [руководству разработчика](docs/development.md). Разделяйте подготовку, ввод-вывод и обработку результата. Используйте понятные имена и ранние выходы. Комментарий должен объяснять причину ограничения.
4. Для исправления ошибки добавьте воспроизводимый тест. Для интерфейса обновите оба языка, проверьте клавиатуру, изменение размера и режим без цвета.
5. Если меняется поведение, обновите оба README. Приложите результаты проверок или перечислите, что осталось проверить в Actions.

Изменения принимаются под [лицензией MIT](LICENSE). Учитывайте [правила общения](CODE_OF_CONDUCT.md).

## English

Issues and pull requests in either English or Russian are welcome.

- Search existing issues first. Include the app and Git versions, OS, install method, terminal dimensions, locale, active filters and exact keystrokes. For time-related bugs include the time zone.
- Use fictional examples. Remove personal and organization identifiers, local paths and source code from reports. Send vulnerabilities through the [security process](SECURITY.md).
- Discuss substantial changes before writing code. Work in a branch of your fork and keep each pull request focused. Small fixes can go directly to a PR.
- Follow the [development guide](docs/development.md). Keep preparation, I/O and validation distinct. Prefer clear names and early returns. Explain unusual constraints in comments.
- Cover regressions with tests. Check both languages, keyboard navigation, resizing and monochrome mode for UI changes. Update both READMEs when behavior changes.
- Describe checks performed and any platforms you could not verify. Contributions are licensed under [MIT](LICENSE). Please observe the [code of conduct](CODE_OF_CONDUCT.md).
