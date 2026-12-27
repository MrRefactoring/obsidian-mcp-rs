<img align="right" width="72" alt="obsidian-mcp-rs" src="https://raw.githubusercontent.com/MrRefactoring/obsidian-mcp-rs/master/assets/logo.svg"/>

# obsidian-mcp-rs

[Русский](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/README.ru.md) · [Releases](https://github.com/MrRefactoring/obsidian-mcp-rs/releases) · [npm](https://www.npmjs.com/package/obsidian-mcp-rs) · [crates.io](https://crates.io/crates/obsidian-mcp-rs) · [Official MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers/io.github.MrRefactoring%2Fobsidian-mcp-rs/versions/0.10.0)

**Search local Obsidian vaults, review tasks and preview what a note move would change.**
A filesystem tool can move a file. This Obsidian MCP server also plans the updates to wikilinks and Canvas cards before you commit to the move.

> **Demo** · Move Budget.md → Archive/Forecast.md · Update Index.md and Board.canvas · **3 changes planned, 0 applied**.
> [Reproduce the preview and see the captured response](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/workflows.md#captured-preview).

Works with Obsidian closed. No plugin or REST API key required. The installed Rust binary needs neither Node.js nor Rust at runtime.
Installer targets include Claude Desktop, Claude Code, Codex, Cursor, VS Code and OpenCode. [Client checks and version caveats](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/clients.md).

## Quick start with read-only access

1. Copy [Demo](https://github.com/MrRefactoring/obsidian-mcp-rs/tree/master/docs/examples/Demo) from this repository. Change the code in Start.md to a value your assistant cannot guess.
2. In a **fresh project**, replace the absolute path below. This example uses Cursor and Node.js 22+ for setup only.
   For a standalone install, verify the release binary against `checksums.txt` and replace `npx -y obsidian-mcp-rs` with its path.

```sh
npx -y obsidian-mcp-rs install cursor --no-edit --no-auto-update "/absolute/path/Demo"
npx -y obsidian-mcp-rs list
```

3. Inspect the command and both the path and `--no-edit` in the client config. Stop on a conflict, even if 0.9.0 exits successfully.
   Restart the client, review trust prompts and enable only this server for the test.
4. Ask **“Use Obsidian MCP to call list_vaults and read_note on Demo/Start.md. Return only the verification code.”**
   Verify the tool history and compare the code. A configuration entry alone cannot prove access.

**Prefer AI-assisted setup?** “Follow https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/INSTALL.md for my client. Confirm my vault path, use read-only mode, explain shared updates and stop on conflicts. Verify with a real read.”

## Try it with Obsidian closed

- “Find the active budget by filename or text. Cite its source and compare it with Reference.”
- “List unfinished tasks due January 4–10, 2027, with source lines.”
- “Preview moving Budget.md to Archive/Forecast.md. Include affected links and Canvas cards. Do not apply.”

[Example vaults and prompts](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/workflows.md) · [Weekly reviews](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/task-workflows.md) · [Tool reference and performance](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md)

## Permissions, privacy and removal

- **Default access includes writes and deletion without another server prompt.** Keep backups. `delete_note` normally uses the vault's `.trash`. With `permanent: true`, deletion bypasses it.
- `--no-edit` blocks writes through this server. To allow edits only in Demo/Inbox, replace it with `--write-folder Demo=Inbox`. Other folders are still readable. Other tools have their own permissions.
- Processing is local. Your AI client may send results to a model provider. Logs can contain queries and paths. [Security](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/SECURITY.md).
- Installed copies check GitHub daily by default and wait at least 48 hours after release. The example disables automatic updates **for all clients sharing the binary**. Omit the update flag to keep an existing preference. Review [staged updates and rollback](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/RELEASING.md#compatibility-gate-for-0x-releases).
- **From 0.10.0** `uninstall cursor` keeps the shared binary and preference even with `--force`. Preview full cleanup with `uninstall --remove-binary --dry-run`. Only use `uninstall --remove-binary` after checking other projects. Visible connections block cleanup. **0.9.0 can delete the binary automatically** and break another project.

[Setup and troubleshooting](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#setup) · [Import](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/import.md) · [Changelog](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/CHANGELOG.md) · [Contributing](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/CONTRIBUTING.md) · [MIT](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/LICENSE)

<details>
<summary>Reference index</summary>

<a id="ask-your-ai-to-connect-obsidian"></a>[INSTALL.md](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/INSTALL.md)

<a id="setup"></a>[Setup](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#setup)

<a id="cargo"></a>[Cargo](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#cargo)

<a id="npm"></a>[npm](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#npm)

<a id="what-install-actually-writes"></a>[What `install` actually writes](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#what-install-actually-writes)

<a id="updating"></a>[Updating](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#updating)

<a id="upgrading-from-a-config-written-before-070"></a>[Upgrading from a config written before 0.7.0](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#upgrading-from-a-config-written-before-070)

<a id="known-issues-that-are-not-ours"></a>[Known issues that are not ours](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#known-issues-that-are-not-ours)

<a id="features"></a>[Features](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#features)

<a id="search"></a>[Search](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#search)

<a id="performance"></a>[Performance](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#performance)

<a id="configuration"></a>[Configuration](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#configuration)

<a id="claude-desktop-claude_desktop_configjson"></a>[Claude Desktop (`claude_desktop_config.json`)](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#claude-desktop-claude_desktop_configjson)

<a id="multiple-vaults"></a>[Multiple vaults](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#multiple-vaults)

<a id="claude-code-mcpjson--claudejson"></a>[Claude Code (`.mcp.json` / `~/.claude.json`)](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#claude-code-mcpjson--claudejson)

<a id="cursor"></a>[Cursor](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#cursor)

<a id="openclaw-openclawopenclawjson"></a>[OpenClaw (`~/.openclaw/openclaw.json`)](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#openclaw-openclawopenclawjson)

<a id="read-only-mode---no-edit"></a>[Read-only mode (`--no-edit`)](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#read-only-mode---no-edit)

<a id="limit-writes-to-selected-folders"></a>[Limit writes to selected folders](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#limit-writes-to-selected-folders)

<a id="manual-config-with---no-edit"></a>[Manual config with `--no-edit`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#manual-config-with---no-edit)

<a id="via-install-wizard"></a>[Via `install` wizard](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#via-install-wizard)

<a id="platform-support"></a>[Platform Support](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#platform-support)

<a id="import-notes"></a>[Import notes](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#import-notes)

<a id="tool-reference"></a>[Tool Reference](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#tool-reference)

<a id="read_note"></a>[`read_note`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#read_note)

<a id="create_note"></a>[`create_note`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#create_note)

<a id="edit_note"></a>[`edit_note`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#edit_note)

<a id="delete_note"></a>[`delete_note`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#delete_note)

<a id="move_note"></a>[`move_note`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#move_note)

<a id="create_folder"></a>[`create_folder`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#create_folder)

<a id="search_notes"></a>[`search_notes`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#search_notes)

<a id="vault_links"></a>[`vault_links`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#vault_links)

<a id="note_properties"></a>[`note_properties`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#note_properties)

<a id="vault_info"></a>[`vault_info`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#vault_info)

<a id="periodic_notes"></a>[`periodic_notes`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#periodic_notes)

<a id="add_note_tags"></a>[`add_note_tags`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#add_note_tags)

<a id="remove_note_tags"></a>[`remove_note_tags`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#remove_note_tags)

<a id="rename_vault_tag"></a>[`rename_vault_tag`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#rename_vault_tag)

<a id="list_vaults"></a>[`list_vaults`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#list_vaults)

<a id="get_writing_guide"></a>[`get_writing_guide`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#get_writing_guide)

<a id="task-tools"></a>[Task tools](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#task-tools)

<a id="canvas-tools"></a>[Canvas tools](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#canvas-tools)

<a id="batch_move_notes"></a>[`batch_move_notes`](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#batch_move_notes)

<a id="development"></a>[Development](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#development)

<a id="prerequisites"></a>[Prerequisites](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#prerequisites)

<a id="build-from-source"></a>[Build from source](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#build-from-source)

<a id="testing"></a>[Testing](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#testing)

<a id="benchmarks"></a>[Benchmarks](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#benchmarks)

<a id="cross-compilation"></a>[Cross-compilation](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#cross-compilation)

<a id="environment-variables"></a>[Environment variables](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#environment-variables)

<a id="troubleshooting"></a>[Troubleshooting](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#troubleshooting)

<a id="log-file-location"></a>[Log file location](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#log-file-location)

<a id="view-logs-and-get-a-bug-report-link"></a>[View logs and get a bug-report link](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#view-logs-and-get-a-bug-report-link)

<a id="verbose-output-to-stderr"></a>[Verbose output to stderr](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#verbose-output-to-stderr)

<a id="custom-log-file"></a>[Custom log file](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#custom-log-file)

<a id="reporting-a-bug"></a>[Reporting a bug](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#reporting-a-bug)

<a id="architecture"></a>[Architecture](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#architecture)

<a id="contributing"></a>[Contributing](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#contributing)

<a id="license"></a>[License](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#license)

</details>
