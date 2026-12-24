<img align="right" width="72" alt="obsidian-mcp-rs" src="https://raw.githubusercontent.com/MrRefactoring/obsidian-mcp-rs/master/assets/logo.svg"/>

# obsidian-mcp-rs

[English](README.md) · [Релизы](https://github.com/MrRefactoring/obsidian-mcp-rs/releases) · [npm](https://www.npmjs.com/package/obsidian-mcp-rs) · [crates.io](https://crates.io/crates/obsidian-mcp-rs)

**Ищите заметки в локальных хранилищах Obsidian, проверяйте задачи и заранее узнавайте последствия переноса заметки.**
Файловый инструмент может переместить файл. Этот MCP-сервер также показывает, какие вики-ссылки и карточки Canvas нужно обновить.

> **Демо** · Перенести Budget.md → Archive/Forecast.md · Обновить Index.md и Board.canvas · **3 изменения запланированы, 0 применено**.
> [Повторить пример и посмотреть ответ сервера](docs/workflows.md#captured-preview).

Obsidian можно закрыть. Плагин и ключ REST API не нужны. Готовому бинарнику не нужны Node.js и Rust во время работы.
Установщик настраивает Claude Desktop, Claude Code, Codex, Cursor, VS Code и OpenCode. [Проверенные версии и ограничения](docs/clients.md).

## Быстрый старт в режиме чтения

1. Скопируйте [Demo](docs/examples/Demo) из репозитория. Замените код в Start.md на неизвестное ассистенту значение.
2. В **новом проекте** подставьте абсолютный путь. Для примера нужны Cursor и Node.js 22+ на этапе установки.
   Для установки без Node.js сверьте хеш бинарника из релиза с `checksums.txt` и замените `npx -y obsidian-mcp-rs` путём к нему.

```sh
npx -y obsidian-mcp-rs install cursor --no-edit --no-auto-update "/absolute/path/Demo"
npx -y obsidian-mcp-rs list
```

3. Проверьте команду, путь и `--no-edit` в настройках клиента. При конфликте остановитесь, даже если версия 0.9.0 вернула успешный статус.
   Перезапустите клиент, проверьте запросы доверия и на время проверки включите только этот сервер.
4. Попросите **«Через Obsidian MCP вызови list_vaults и read_note для Demo/Start.md. Верни только проверочный код».**
   Проверьте историю вызовов и сравните код. Запись в конфиге сама по себе не подтверждает доступ.

**Установка с ассистентом** — «Следуй https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/INSTALL.md для моего клиента. Уточни путь, включи только чтение, объясни общие настройки обновлений и остановись при конфликте. Проверь доступ реальным чтением».

## Примеры с закрытым Obsidian

- «Найди действующий бюджет по имени файла или тексту. Укажи источник и сравни с Reference».
- «Покажи незавершённые задачи со сроком 4–10 января 2027 года и номера строк».
- «Покажи план переноса Budget.md в Archive/Forecast.md с учётом ссылок и Canvas. Ничего не применяй».

[Примеры](docs/workflows.md) · [Обзор недели](docs/task-workflows.md) · [Инструменты и производительность](docs/reference.ru.md)

## Права, конфиденциальность и удаление

- **По умолчанию разрешены запись и удаление без дополнительного подтверждения сервера.** Делайте резервные копии. Обычно `delete_note` переносит заметку в `.trash` хранилища. С `permanent: true` корзина не используется.
- `--no-edit` блокирует запись через этот сервер. Для записи только в Demo/Inbox замените его на `--write-folder Demo=Inbox`. Другие папки доступны для чтения. У других инструментов свои права.
- Сервер работает локально. Клиент может отправлять результаты провайдеру модели. В логах бывают запросы и пути. [Безопасность](SECURITY.md).
- Установленная копия по умолчанию проверяет GitHub ежедневно и ждёт минимум 48 часов после релиза. Пример отключает автообновления **для всех клиентов с общим бинарником**. Чтобы сохранить прежний выбор, опустите флаг обновлений. [Отложенные обновления и откат](RELEASING.md#compatibility-gate-for-0x-releases).
- **В следующей версии** `uninstall cursor` сохраняет общий бинарник и настройку даже с `--force`. Проверьте план через `uninstall --remove-binary --dry-run`. Запускайте `uninstall --remove-binary` только после проверки других проектов. Видимые подключения блокируют очистку. **В 0.9.0 бинарник может удалиться автоматически** и нарушить работу другого проекта.

[Установка и диагностика](docs/reference.ru.md#установка) · [Импорт](docs/import.md) · [Изменения](CHANGELOG.md) · [Разработка](CONTRIBUTING.md) · [MIT](LICENSE)

<a id="попросите-ai-подключить-obsidian"></a><a id="установка"></a><a id="cargo"></a><a id="npm"></a><a id="что-именно-записывает-install"></a><a id="обновление"></a><a id="обновление-конфига-созданного-до-070"></a><a id="известные-проблемы-которые-не-на-нашей-стороне"></a><a id="возможности"></a><a id="поиск"></a><a id="производительность"></a><a id="настройка"></a><a id="claude-desktop-claude_desktop_configjson"></a><a id="несколько-vault"></a><a id="claude-code-mcpjson--claudejson"></a><a id="cursor"></a><a id="openclaw-openclawopenclawjson"></a><a id="режим-только-для-чтения---no-edit"></a><a id="запись-только-в-выбранные-папки"></a><a id="ручная-настройка-с---no-edit"></a><a id="через-мастер-install"></a><a id="поддерживаемые-платформы"></a><a id="импорт-заметок"></a><a id="справочник-инструментов"></a><a id="read_note"></a><a id="create_note"></a><a id="edit_note"></a><a id="delete_note"></a><a id="move_note"></a><a id="create_folder"></a><a id="search_notes"></a><a id="vault_links"></a><a id="note_properties"></a><a id="vault_info"></a><a id="periodic_notes"></a><a id="add_note_tags"></a><a id="remove_note_tags"></a><a id="rename_vault_tag"></a><a id="list_vaults"></a><a id="get_writing_guide"></a><a id="задачи"></a><a id="canvas"></a><a id="batch_move_notes"></a><a id="разработка"></a><a id="требования"></a><a id="сборка-из-исходников"></a><a id="тестирование"></a><a id="бенчмарки"></a><a id="кросс-компиляция"></a><a id="переменные-окружения"></a><a id="диагностика"></a><a id="расположение-лог-файла"></a><a id="просмотр-логов-и-ссылка-на-баг-репорт"></a><a id="подробный-вывод-в-stderr"></a><a id="пользовательский-лог-файл"></a><a id="как-сообщить-об-ошибке"></a><a id="архитектура"></a><a id="участие-в-разработке"></a><a id="лицензия"></a>

[Справочник](docs/reference.ru.md)
