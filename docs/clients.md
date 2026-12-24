# Client setup and verification

From a fresh project use `npx -y obsidian-mcp-rs install CLIENT --no-edit "/absolute/path/Demo"`.
Replace CLIENT with an ID below. Use `--global` for the user scope of a dual-scope client.
Use the same ID and scope with `uninstall`. Inspect the file before approving the launch.
The installed command must be the absolute binary path, with the read-only flag and the right vault.

Checks on macOS arm64, 2026-12-24, server 0.9.0 except the OpenCode candidate.
P = project, U = user. “File” covers writing and reading configuration outside the app.
A dash means unverified. No row claims a tool call inside the client. The installer offers
install and uninstall for each listed scope. Other OS and app versions need independent checks.

| Client ID | Scope | Format | File | Client observation |
|---|---|---|---|---|
| opencode | P/U | JSON or JSONC, command array | P/U | 2.2.6 connected in both scopes on second check, candidate only |
| codex | P/U | TOML | P/U | CLI 0.180.0 recognized user config and trusted project |
| claude-code | P/U | JSON | P | 2.1.317 awaiting approval |
| claude (Desktop) | U | JSON | U | — |
| cursor | P/U | JSON | P | — |
| vscode (Copilot) | P/U | JSONC | P | — |
| gemini | P/U | JSON | P | — |
| windsurf | U | JSON | U | — |
| openclaw | U | JSON | — | — |
| antigravity | U | JSON | — | — |
| cline | U | JSON | — | — |
| kiro | P/U | JSON | — | — |
| lmstudio | U | JSON | — | — |
| factory | P/U | JSON | — | — |
| amp | P/U | JSON | — | — |
| goose | U | YAML | — | — |

## OpenCode

0.9.0 writes legacy `.opencode.json` files that 2.2.6 ignored. For that release use
[manual configuration](https://opencode.ai/docs/mcp-servers/) with a local command array
containing the absolute server path, `--no-edit` and the absolute vault path.
The 0.10.0 installer uses `opencode.json` or `opencode.jsonc` in the project (including existing
files under `.opencode/`) or `$XDG_CONFIG_HOME/opencode/` (default `~/.config/opencode/`).
Review the legacy file, reinstall explicitly with `--no-edit` and verify before retiring the old key.
Never delete unrelated settings. Resolve ambiguous files with `opencode debug config` locally.
Check `opencode mcp list` again after startup. Do not share raw configuration output.

## Where did setup stop?

1. **Written** — inspect `list` and the entry. On conflict, compare permissions and back up the file before any deliberate `--force`.
2. **Recognized** — open the correct project and profile. Check `codex mcp list` or `claude mcp list`. Review trust and approval prompts.
3. **Connected** — look for a successful client handshake. If missing, verify executable permissions, paths and stderr.
4. **Discovered** — refresh tools. Expect 12 tools in read-only mode on 0.9.0, including `read_note`.
5. **Called** — inspect the client's tool trace for the changed [Demo code](workflows.md).
6. **Useful** — verify all three planned move changes yourself.

Report the last confirmed step, versions and scope. Redact paths, queries, note text and environment values.
