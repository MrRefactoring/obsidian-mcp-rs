<img align="right" width="72" alt="obsidian-mcp-rs" src="https://raw.githubusercontent.com/MrRefactoring/obsidian-mcp-rs/master/assets/logo.svg"/>

# obsidian-mcp-rs

[Русский](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/README.ru.md) · [Releases](https://github.com/MrRefactoring/obsidian-mcp-rs/releases) · [npm](https://www.npmjs.com/package/obsidian-mcp-rs) · [crates.io](https://crates.io/crates/obsidian-mcp-rs)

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
- **Next release:** `uninstall cursor` keeps the shared binary and preference even with `--force`. Preview full cleanup with `uninstall --remove-binary --dry-run`. Only use `uninstall --remove-binary` after checking other projects. Visible connections block cleanup. **0.9.0 can delete the binary automatically** and break another project.

[Setup and troubleshooting](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md#setup) · [Import](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/import.md) · [Changelog](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/CHANGELOG.md) · [Contributing](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/CONTRIBUTING.md) · [MIT](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/LICENSE)

<a id="ask-your-ai-to-connect-obsidian"></a><a id="setup"></a><a id="cargo"></a><a id="npm"></a><a id="what-install-actually-writes"></a><a id="updating"></a><a id="upgrading-from-a-config-written-before-070"></a><a id="known-issues-that-are-not-ours"></a><a id="features"></a><a id="search"></a><a id="performance"></a><a id="configuration"></a><a id="claude-desktop-claude_desktop_configjson"></a><a id="multiple-vaults"></a><a id="claude-code-mcpjson--claudejson"></a><a id="cursor"></a><a id="openclaw-openclawopenclawjson"></a><a id="read-only-mode---no-edit"></a><a id="limit-writes-to-selected-folders"></a><a id="manual-config-with---no-edit"></a><a id="via-install-wizard"></a><a id="platform-support"></a><a id="import-notes"></a><a id="tool-reference"></a><a id="read_note"></a><a id="create_note"></a><a id="edit_note"></a><a id="delete_note"></a><a id="move_note"></a><a id="create_folder"></a><a id="search_notes"></a><a id="vault_links"></a><a id="note_properties"></a><a id="vault_info"></a><a id="periodic_notes"></a><a id="add_note_tags"></a><a id="remove_note_tags"></a><a id="rename_vault_tag"></a><a id="list_vaults"></a><a id="get_writing_guide"></a><a id="task-tools"></a><a id="canvas-tools"></a><a id="batch_move_notes"></a><a id="development"></a><a id="prerequisites"></a><a id="build-from-source"></a><a id="testing"></a><a id="benchmarks"></a><a id="cross-compilation"></a><a id="environment-variables"></a><a id="troubleshooting"></a><a id="log-file-location"></a><a id="view-logs-and-get-a-bug-report-link"></a><a id="verbose-output-to-stderr"></a><a id="custom-log-file"></a><a id="reporting-a-bug"></a><a id="architecture"></a><a id="contributing"></a><a id="license"></a>

[Full reference](https://github.com/MrRefactoring/obsidian-mcp-rs/blob/master/docs/reference.md)
