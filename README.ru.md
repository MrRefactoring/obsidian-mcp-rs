<img align="right" width="72" alt="obsidian-mcp-rs" src="https://raw.githubusercontent.com/MrRefactoring/obsidian-mcp-rs/master/assets/logo.svg"/>

# obsidian-mcp-rs

[English](README.md) · [Релизы](https://github.com/MrRefactoring/obsidian-mcp-rs/releases) · [npm](https://www.npmjs.com/package/obsidian-mcp-rs) · [crates.io](https://crates.io/crates/obsidian-mcp-rs) · [Official MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers/io.github.MrRefactoring%2Fobsidian-mcp-rs/versions/0.10.0)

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
- **С версии 0.10.0** `uninstall cursor` сохраняет общий бинарник и настройку даже с `--force`. Проверьте план через `uninstall --remove-binary --dry-run`. Запускайте `uninstall --remove-binary` только после проверки других проектов. Видимые подключения блокируют очистку. **В 0.9.0 бинарник может удалиться автоматически** и нарушить работу другого проекта.

[Установка и диагностика](docs/reference.ru.md#установка) · [Импорт](docs/import.md) · [Изменения](CHANGELOG.md) · [Разработка](CONTRIBUTING.md) · [MIT](LICENSE)

<details>
<summary>Разделы справочника</summary>

<a id="попросите-ai-подключить-obsidian"></a>[INSTALL.md](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/INSTALL.md)

<a id="установка"></a>[Установка](docs/reference.ru.md#установка)

<a id="cargo"></a>[Cargo](docs/reference.ru.md#cargo)

<a id="npm"></a>[npm](docs/reference.ru.md#npm)

<a id="что-именно-записывает-install"></a>[Что именно записывает `install`](docs/reference.ru.md#что-именно-записывает-install)

<a id="обновление"></a>[Обновление](docs/reference.ru.md#обновление)

<a id="обновление-конфига-созданного-до-070"></a>[Обновление конфига, созданного до 0.7.0](docs/reference.ru.md#обновление-конфига-созданного-до-070)

<a id="известные-проблемы-которые-не-на-нашей-стороне"></a>[Известные проблемы, которые не на нашей стороне](docs/reference.ru.md#известные-проблемы-которые-не-на-нашей-стороне)

<a id="возможности"></a>[Возможности](docs/reference.ru.md#возможности)

<a id="поиск"></a>[Поиск](docs/reference.ru.md#поиск)

<a id="производительность"></a>[Производительность](docs/reference.ru.md#производительность)

<a id="настройка"></a>[Настройка](docs/reference.ru.md#настройка)

<a id="claude-desktop-claude_desktop_configjson"></a>[Claude Desktop (`claude_desktop_config.json`)](docs/reference.ru.md#claude-desktop-claude_desktop_configjson)

<a id="несколько-vault"></a>[Несколько vault](docs/reference.ru.md#несколько-vault)

<a id="claude-code-mcpjson--claudejson"></a>[Claude Code (`.mcp.json` / `~/.claude.json`)](docs/reference.ru.md#claude-code-mcpjson--claudejson)

<a id="cursor"></a>[Cursor](docs/reference.ru.md#cursor)

<a id="openclaw-openclawopenclawjson"></a>[OpenClaw (`~/.openclaw/openclaw.json`)](docs/reference.ru.md#openclaw-openclawopenclawjson)

<a id="режим-только-для-чтения---no-edit"></a>[Режим только для чтения (`--no-edit`)](docs/reference.ru.md#режим-только-для-чтения---no-edit)

<a id="запись-только-в-выбранные-папки"></a>[Запись только в выбранные папки](docs/reference.ru.md#запись-только-в-выбранные-папки)

<a id="ручная-настройка-с---no-edit"></a>[Ручная настройка с `--no-edit`](docs/reference.ru.md#ручная-настройка-с---no-edit)

<a id="через-мастер-install"></a>[Через мастер `install`](docs/reference.ru.md#через-мастер-install)

<a id="поддерживаемые-платформы"></a>[Поддерживаемые платформы](docs/reference.ru.md#поддерживаемые-платформы)

<a id="импорт-заметок"></a>[Импорт заметок](docs/reference.ru.md#импорт-заметок)

<a id="справочник-инструментов"></a>[Справочник инструментов](docs/reference.ru.md#справочник-инструментов)

<a id="read_note"></a>[`read_note`](docs/reference.ru.md#read_note)

<a id="create_note"></a>[`create_note`](docs/reference.ru.md#create_note)

<a id="edit_note"></a>[`edit_note`](docs/reference.ru.md#edit_note)

<a id="delete_note"></a>[`delete_note`](docs/reference.ru.md#delete_note)

<a id="move_note"></a>[`move_note`](docs/reference.ru.md#move_note)

<a id="create_folder"></a>[`create_folder`](docs/reference.ru.md#create_folder)

<a id="search_notes"></a>[`search_notes`](docs/reference.ru.md#search_notes)

<a id="vault_links"></a>[`vault_links`](docs/reference.ru.md#vault_links)

<a id="note_properties"></a>[`note_properties`](docs/reference.ru.md#note_properties)

<a id="vault_info"></a>[`vault_info`](docs/reference.ru.md#vault_info)

<a id="periodic_notes"></a>[`periodic_notes`](docs/reference.ru.md#periodic_notes)

<a id="add_note_tags"></a>[`add_note_tags`](docs/reference.ru.md#add_note_tags)

<a id="remove_note_tags"></a>[`remove_note_tags`](docs/reference.ru.md#remove_note_tags)

<a id="rename_vault_tag"></a>[`rename_vault_tag`](docs/reference.ru.md#rename_vault_tag)

<a id="list_vaults"></a>[`list_vaults`](docs/reference.ru.md#list_vaults)

<a id="get_writing_guide"></a>[`get_writing_guide`](docs/reference.ru.md#get_writing_guide)

<a id="задачи"></a>[Задачи](docs/reference.ru.md#задачи)

<a id="canvas"></a>[Canvas](docs/reference.ru.md#canvas)

<a id="batch_move_notes"></a>[`batch_move_notes`](docs/reference.ru.md#batch_move_notes)

<a id="разработка"></a>[Разработка](docs/reference.ru.md#разработка)

<a id="требования"></a>[Требования](docs/reference.ru.md#требования)

<a id="сборка-из-исходников"></a>[Сборка из исходников](docs/reference.ru.md#сборка-из-исходников)

<a id="тестирование"></a>[Тестирование](docs/reference.ru.md#тестирование)

<a id="бенчмарки"></a>[Бенчмарки](docs/reference.ru.md#бенчмарки)

<a id="кросс-компиляция"></a>[Кросс-компиляция](docs/reference.ru.md#кросс-компиляция)

<a id="переменные-окружения"></a>[Переменные окружения](docs/reference.ru.md#переменные-окружения)

<a id="диагностика"></a>[Диагностика](docs/reference.ru.md#диагностика)

<a id="расположение-лог-файла"></a>[Расположение лог-файла](docs/reference.ru.md#расположение-лог-файла)

<a id="просмотр-логов-и-ссылка-на-баг-репорт"></a>[Просмотр логов и ссылка на баг-репорт](docs/reference.ru.md#просмотр-логов-и-ссылка-на-баг-репорт)

<a id="подробный-вывод-в-stderr"></a>[Подробный вывод в stderr](docs/reference.ru.md#подробный-вывод-в-stderr)

<a id="пользовательский-лог-файл"></a>[Пользовательский лог-файл](docs/reference.ru.md#пользовательский-лог-файл)

<a id="как-сообщить-об-ошибке"></a>[Как сообщить об ошибке](docs/reference.ru.md#как-сообщить-об-ошибке)

<a id="архитектура"></a>[Архитектура](docs/reference.ru.md#архитектура)

<a id="участие-в-разработке"></a>[Участие в разработке](docs/reference.ru.md#участие-в-разработке)

<a id="лицензия"></a>[Лицензия](docs/reference.ru.md#лицензия)

</details>
