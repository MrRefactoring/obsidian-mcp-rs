# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
# Build / run
cargo build                              # debug
cargo build --release                    # release (LTO, opt-level=3, stripped)
cargo run -- /path/to/vault              # run server against a vault
cargo run -- --no-edit /path/to/vault    # read-only mode

# Tests
cargo test                               # all tests (the unit tests live in the lib target)
cargo test --lib <name>                  # single test — tests compile under the lib crate

# Benchmarks (criterion, harness = false; see benches/vault_bench.rs)
cargo bench                              # run search / rename_tag benchmarks
RAYON_NUM_THREADS=1 cargo bench          # single-threaded baseline for comparison
cargo bench --no-run                     # compile-only — this is what CI gates on

# Lint gates enforced by CI (.github/workflows/ci.yml)
cargo fmt --check
cargo clippy -- -D warnings

# Coverage (matches CI)
cargo llvm-cov --lcov --output-path lcov-rust.info

# Cross-platform check (CI matrix mirrors release: aarch64/x86_64 darwin,
# aarch64/x86_64 linux gnu, x86_64 linux musl, aarch64/x86_64 windows-msvc)
cargo check --target <triple>

# npm wrapper (in npm/obsidian-mcp-rs/)
npm install && npm run build && npm test   # TS build + vitest
```

Toolchain is pinned to **stable** (`rust-toolchain.toml`); MSRV is **1.89**. `rustfmt`: 100-col, 4-space, edition 2024. `clippy.toml` sets `msrv = "1.89.0"`.

## Architecture

This is a Rust **library** (`src/lib.rs`, crate `obsidian_mcp_rs`) holding all domain logic, with a **thin binary** (`src/main.rs`) that wires up the CLI/logging and speaks MCP over stdio. Splitting lib/bin lets `benches/` and integration tests link against the code. There is also an **npm wrapper** that distributes prebuilt binaries via the optional-dependencies pattern.

### Transport invariant (do not break)

The `http` cargo feature (off by default) adds a Streamable HTTP transport (`src/http.rs`, `--http`). It does **not** relax the stdout rule: stdio mode must stay sterile, and `tests/mcp_stdio.rs` proves it. The HTTP server validates the `Origin` header — the MCP spec requires it of local servers, and it is the only thing standing between a malicious web page and a vault the server will happily read and rewrite without authentication.

The server uses `(stdin, stdout)` for the MCP JSON-RPC stream (`main.rs::run_server`). **Anything that writes to stdout will corrupt the protocol.** All diagnostics go to stderr or to a size-rotated file log (`~/Library/Logs/obsidian-mcp-rs/obsidian-mcp-rs.log` on macOS, `~/.local/share/...` on Linux, `%LOCALAPPDATA%\...` on Windows). `tracing_subscriber` is configured in `main::setup_logging`: stderr layer = WARN by default, file layer = always on. Both use `main::OUR_DEBUG` (`warn,obsidian_mcp_rs=debug`) rather than a bare `debug`, and that distinction is load-bearing — a bare `debug` turns on DEBUG for dependencies too, and two of them are actively harmful: `rmcp` logs every response payload (so the full text of any note read or searched lands in a plaintext file on disk — the very file users paste into bug reports), and `ignore` logs a line per directory entry (~1,000 lines per vault-wide call on a 5,000-note vault, measured). `tests/mcp_stdio.rs::note_contents_never_reach_the_log_file` pins this. Note that *queries* are still logged, deliberately: they are what the model asked for, and without them the log cannot explain a result. What must never be logged is what the vault answered. Rotation is size-based and runs at startup — `main::rotate_if_large` renames the log to `<path>.1` once it passes `MAX_LOG_BYTES` (5 MiB), keeping one backup, so the current path stays stable.

### Protocol versions (measured, not assumed)

`rmcp` 3 speaks five revisions, and the server offers all of them because `Service::supported_protocol_versions` defaults to the full list. Two things about that are counter-intuitive enough to have already cost one wrong design in review:

- **`initialize` can never agree on 2026-07-28 or later.** That revision replaced the handshake with per-request metadata, so `rmcp`'s `negotiate_protocol_version` answers any client naming it with the newest revision that *does* have a handshake — 2025-11-25 today. Setting `ServerInfo::with_protocol_version(V_2026_07_28)` therefore changes nothing on the wire; it is silently overwritten. Worse, a server that narrowed `supported_protocol_versions` to non-handshake revisions only would refuse `initialize` outright.
- **2026-07-28 works anyway, through `server/discover`.** A client that drives the new lifecycle gets `supportedVersions`, our capabilities, our instructions and our `serverInfo` from the `ServerHandler::discover` default, which derives them from `get_info()`. Tools list and run normally over it. None of this needed code — which is exactly why it needs tests, and `tests/mcp_stdio.rs` has four: one per handshake revision, one for the fallback, one full new-lifecycle session, and one pinning that a *refused* handshake still puts nothing but protocol on stdout.

`tools/list` is 48,627 bytes over the handshake and 48,683 over the new lifecycle, excluding the trailing newline. Measure the response after changes to the tool schemas.

### Process lifetime (do not break)

stdin EOF is the primary shutdown signal and the only portable one — the spec asks servers for exactly that, and `tests/orphan_exit.rs` pins it. It is not sufficient on its own: the write end of our stdin is refcounted, so a client that dies while any other process holds a copy never delivers EOF, and the server sits there forever with write access to the vault. `parent.rs::watch_parent` is the backstop, wired into `run_server` only — the `install`/`uninstall`/`list`/`logs` subcommands are short-lived and their parent shell may legitimately exit first.

Two traps that already bit this code once, both pinned by tests:

- **A parent of pid 1 at startup means we were *already* orphaned**, not "nothing to watch" — the parent can die between spawn and our first `getppid`. Reading it as "no host" is how the fastest-created orphans become the permanent ones. Being pid 1 ourselves (container entrypoint, `getppid() == 0`) is the only genuine no-host case.
- **No idle timeout, no stdin-state heuristics, no parent-identity checks beyond the pid.** Each is a documented false-positive in another MCP server; see the module docs for which and why.

### Module layout

| Module       | Role                                                                                                                 |
|--------------|----------------------------------------------------------------------------------------------------------------------|
| `lib.rs`     | crate root — re-exports `error`/`handler`/`install`/`tools`/`update`/`vault` as the public library surface                    |
| `main.rs`    | Thin CLI over the library. Sets up logging and dispatches management and import subcommands or starts the MCP server. |
| `handler.rs` | `ObsidianHandler` with `#[tool_router]` routes 25 MCP tools, including Markdown tasks, Canvas, batch moves, and the offline writing guide. |
| `parent.rs`  | parent-liveness watch — exits when the client that spawned us dies without closing stdin (`getppid` poll on Unix, parent-handle wait on Windows) |
| `vault/`     | `VaultManager` (`mod.rs`) + submodules: `path` (**`safe_join` sandbox**), `frontmatter` (parse + line-surgery edits), `tags`, `patch` (heading/block targets + outline), `links`, `search`, `info` (tags/recent/stats), `periodic` (Obsidian's daily-note settings), `walk` (`md_files` via `ignore`). Vault walks run in parallel with `rayon` |
| `vault/{tasks,canvas,batch_move,import}` | Task operations, JSON Canvas edits, note move plans and recovery, and local Markdown import plans. |
| `import_cli.rs` | Uses an existing client connection for offline Markdown import and opens the official Obsidian Importer on request. |
| `tools/*.rs` | `serde` + `schemars::JsonSchema` param structs only — one per tool                                                   |
| `install/`   | Writes/removes MCP-server entries in 16 AI-client configs (JSON / TOML for Codex / YAML for Goose). `binary` places the server itself; `writer::Launch` is the one description of what an entry runs |
| `update/`    | Self-update: `version` (semver), `target` (this build's triple → asset name), `source` (release feed + downloads), `consent` (the opt-out marker), `state` (the once-a-day stamp). `mod.rs` decides and applies |
| `error.rs`   | `VaultError` + `From<VaultError> for rmcp::ErrorData`                                                                |

Tools are wired via the `#[tool_router]` / `#[tool_handler]` rmcp macros — adding a new tool means: new `tools/foo.rs` with a `Params` struct, plus a method on `ObsidianHandler` annotated `#[tool(name = "foo")]`.

### Security model (load-bearing — don't regress)

All paths that touch the filesystem **must** route through `vault::safe_join(root, folder, filename)`. It canonicalises the deepest existing ancestor and rejects anything that escapes the canonicalised vault root. This covers `..` traversal, absolute paths, and symlink escapes. There is a dedicated test block in `vault.rs` (`rejects_parent_traversal_*`, `rejects_symlink_escape`, `*_blocks_traversal`) — when adding any tool that accepts a user-supplied path component, add a matching block-traversal test.

The `--no-edit` flag is enforced by `ObsidianHandler::check_write()`. Write-only tools are hidden. Tools that can read or write check the action before writing. For example, `batch_move_notes` can preview in read-only mode and checks write access when it receives a preview ID.

When a launch defines `--write-folder` rules, `VaultManager::ensure_write_allowed` checks both the vault-relative path and its canonical location before every write. A vault without a rule is read-only. The installer pins each rule to a canonical vault path. Multi-file moves and tag renames check indirect changes before making any writes. The delete path can use the vault's own `.trash` for an allowed source.

Note and Canvas revisions are based on the complete file. Compare the current bytes against the expected revision while holding the write guard. Batch and import plans also recheck the source state and write policy when applying a preview.

**Every mutating `VaultManager` method must take `self.write_guard()` as its first statement, and hold it for the whole read-modify-write.** The MCP server answers requests concurrently; `atomic_write` makes a single write atomic but not the read→edit→write *pair*, so without the guard two concurrent calls on one note both read the old text and the second write silently discards the first one's edit. Reads intentionally don't take the lock — `atomic_write` renames into place, so a reader sees the old note or the new one, never a torn one.

The guard is **two** locks (`vault/lock.rs`): a mutex for the threads in this process, and an advisory file lock for the other *processes*. There is more than one server — clients duplicate-spawn them, and users point several clients at one vault — and two live servers lose an edit exactly as two threads would. The lock file sits in the OS cache directory, never in the vault, where it would sync and show up in the user's own files; one lock covers every vault, which is what keeps `write_guard()` callable before the vault argument has been resolved. When it can't be taken the server warns and carries on with in-process locking, because refusing every write over a missing cache directory is the worse failure. It is per machine: two devices writing one cloud-synced vault is a sync conflict and not ours to solve.

### What an installed config runs (do not regress)

`install` copies the running binary — `current_exe()`, since `install` is a subcommand of the very binary being installed — to a fixed per-user path under `dirs::data_local_dir()`, and writes **that absolute path** into every client config. Never `npx`.

Three separate reasons, and losing any one of them is a regression:

1. `npx -y obsidian-mcp-rs` starts three processes (npm → the Node wrapper → the server). Clients that terminate "the server" kill only the first.
2. The resolved npx path lives under a `_npx/<hash>` directory keyed on the package spec, so it changes on every version bump — four such directories were observed on one machine. A config holding one silently breaks on update.
3. It defeats `parent.rs`: our parent becomes npm's process rather than the client, so the client's death is invisible. Only a direct child can watch the right process.

`writer::Launch` is the single description of command + args; all four backends (JSON/TOML/YAML) encode it and status detection compares against it. It compares the **command as well as the args** — an entry left from the npx era has the right trailing arguments and entirely the wrong command, and comparing args alone reported it as already installed.

The configured path stays put forever, which is what lets the copy be replaced underneath it — by `install`, by `update`, or by the server updating itself. Because the copy no longer only changes when `install` runs, it can be *ahead* of the package as well as behind, so `list` compares them as versions rather than as strings and names the drift in whichever direction it runs. `uninstall` retains the binary and update preference unless explicitly invoked with `--remove-binary`. Block cleanup on visible references or unreadable configs. Other projects may be invisible.

**`InstallStatus::Installed` carries the command the entry actually runs, and every consumer must ask.** An entry existing is not the same as the server working: a config written before 0.7.0 runs `npx`, and one left by a build that has since moved names a file that is not there. Both were reported as a bare `installed` — including, observed on a real machine, a config pointing at a deleted binary, dead for weeks with nothing in the CLI willing to say so. `install` cannot be the one to say it either: it declines to overwrite an entry it did not write (that entry may be hand-tuned), so a conflicting install now fails before replacing the shared copy. `list` is therefore the only standing account, and `points_at_installed_server` is what it and `remove_binary_if_unused` both go through. Adding a config backend means extracting the command in its `check_status` too — returning `Installed { command: None }` from a format that has one is a silent false `outdated`.

### Auto-update (do not regress)

The installed copy replaces itself from GitHub Releases, on by default. Six things here look like defects and are not; the full reasoning, with the alternatives that were rejected, is in the `Decision - Auto-update` ADR.

- **Going *down* is deliberate.** `update` follows `releases/latest` in both directions. Withdrawing a bad release means marking it a prerelease, which drops it out of `releases/latest` — so refusing to move backwards would strand everyone who already took the bad one, on the bad one, with the withdrawal doing nothing for exactly the people it exists for. Downgrade protection guards against an attacker who can publish releases, and such an attacker publishes a *higher* version instead.
- **The asset names are a cross-file contract.** `update::target` builds `obsidian-mcp-rs-<triple>[.exe]` and `release.yml` uploads exactly that. Renaming assets breaks every updater already in the field, and no test can catch it because both sides change together. Old names cannot be dropped, only added to.
- **`is_same_file`, not `==`.** The guard that keeps us off a cargo-, distro- or npx-managed binary compares resolved files. `stable_path()` and `current_exe()` routinely spell the same file differently (`/Users/x` vs `/System/Volumes/Data/Users/x`), and a string comparison refuses to update precisely where it should.
- **`update.lock` is not `write.lock`.** Sharing the vault write lock would stall every write in every server for the length of a 7 MB download.
- **A build with extra features must not replace itself.** Releases are built with default features, so a binary carrying `http` would *lose* it by being updated — `--http` silently becomes "this build has no HTTP transport". `matches_published_builds()` refuses in that case. This is the hole the "only touch what `install` placed" guard does not cover: the binary is ours, at our path, and still not interchangeable with what we would fetch. Any future non-default feature has to be added to that check.
- **The background path never calls `self_replace`; the `update` subcommand does.** On Windows `self_replace` renames the executable aside, copies the new one in and renames it back, and `parent::watch_parent` answers a dead client with `std::process::exit(0)` — uncatchable, and no chance for the thread to finish. Land in that window and the path all 14 configs name is empty with nothing to retry from. So a background update leaves a verified binary at `<dest>.pending` and `install_pending()` puts it in place at the next start, before anything is served. `Swap::Now` vs `Swap::AtNextStart` is that distinction; do not collapse it.
- **`OBSIDIAN_MCP_UPDATE_ENDPOINT` is loopback-only.** It exists for the integration tests, and it replaces the GitHub allowlist wholesale — the host it names supplies both the binary and the `checksums.txt` it is verified against, and `smoke_test` *executes* the download before the swap. It is reachable in a release build (an `env` entry in a client config, a shell profile, a launchd plist), so `from_env` ignores any authority that is not `127.0.0.1`, `::1` or `localhost` and falls back to GitHub. Widening it re-opens the hole.
- **Consent has three states, not two.** `Consent::Keep` exists because an `install` run that carries no auto-update flag must change nothing: configuring a second client would otherwise silently switch auto-update back on for someone who had turned it off.

`update --force` lifts the 48-hour hold; nothing lifts it on the unattended path. Without the flag the real update path cannot be exercised until two days after a release, which would make its first live run an unattended one on other people's machines.

The background check is a detached thread started *before* the MCP handshake (a client that connects slowly or never still gets checked), it never writes to stdout, and every failure is a `debug!` and silence — an offline machine must never be slowed or broken by it. Both of those are pinned by tests.

### Multi-vault model

`VaultManager` uses each vault's directory basename. On a collision it prefixes a later name with the parent folder, and adds a numeric suffix if that name is also taken. Use the names returned by `list_vaults` for the MCP `vault` parameter.

### npm wrapper

`npm/obsidian-mcp-rs/` is a TypeScript launcher that resolves the correct platform-specific binary subpackage (`@obsidian-mcp-rs/darwin-arm64`, etc.) at install time via npm's `optionalDependencies`. The seven `npm/<triple>/` directories are the per-platform packages that get published alongside the main wrapper. **Versions across all eight packages must stay in lockstep**; `scripts/prepare-release.sh` handles the bump.

### CI gates that block merge

`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `cargo check` across the 7-target matrix, and the npm wrapper's `build` + `vitest`. **That matrix mirrors `release.yml`'s build matrix exactly — same targets, and `cross` on the same two of them.** They used to differ, which was harmless while the crate was pure Rust and stopped being so the moment `rustls` pulled in `ring`: its C code needs a cross toolchain the bare runner does not have, so a green musl check no longer meant a buildable musl release. Adding a release target without adding it here puts the first build attempt on a pushed tag. Coverage from both Rust (`llvm-cov`) and TypeScript (`vitest --coverage`) is uploaded to Codecov as separate flags.

## Conventions worth knowing

- Use `git mv` to rename/move files — preserves history.
- YAML is parsed with `noyalib 0.0.62`. The shared configuration in `src/yaml.rs` preserves serde-yaml scalar resolution and rejects duplicate keys. `frontmatter::extract_tags` reads only `tags:`; invalid YAML returns an empty list without line-by-line recovery. `find_closing_fm` independently finds the block boundaries. `serde_yaml_ng` and `unsafe-libyaml` are absent from the dependency tree.
- The closing-frontmatter marker is detected by `find_closing_fm`, which requires `---` to stand alone on a line. Use this helper anywhere you previously would have written `s.find("\n---")`.
- **A `///` on anything that derives `JsonSchema` is shipped to the model.** `schemars` promotes rustdoc into the tool's `inputSchema` or `outputSchema`. Keep model-facing descriptions short and actionable. Measure `tools/list` after schema changes.
- **Never round-trip a file you were only asked to change one key in.** This applies to *user files of every kind*, not just notes:
  - **frontmatter** → line surgery via `frontmatter::edit_frontmatter` (below).
  - **AI-client configs** (`install/`) → a CST edit, not a parse-and-reserialize. JSON goes through `jsonc-parser`'s CST (comments are legal in VS Code's `mcp.json` and must survive), TOML through `toml_edit`, Goose YAML through `noyalib::cst::Document`. `serde_json::Value` is a `BTreeMap` and `to_string_pretty` reflows everything, so a round-trip used to re-sort the user's keys and explode their formatting — the same sin, committed against their config instead of their notes.
- **Never round-trip the frontmatter through `noyalib` to write it.** Every rewrite is line surgery on the one key being changed, via `frontmatter::edit_frontmatter` (the single split/reassemble point — hand-rolled reassembly is what previously glued the closing `---` onto the last tag line) plus `find_field`. A full YAML round-trip is less code but reformats the user's whole block: comments dropped, key order normalised, quoting churned. `frontmatter::set_field` does let serde *render* the one `key: value` it is writing, so quoting and escaping stay serde's problem.
- Inline-tag rewrites must go through `replace_inline_tag` (right-boundary check), so `#foo` does not match inside `#foobar`/`#foo-extra`.
- Heading and block-reference scanning lives in `vault::patch` and skips code fences (via `links::code_spans`) and the frontmatter. `read_note view=outline` and the `edit_note` patcher share those scanners on purpose: every target the outline offers must be one the patcher can actually find.
- Vault-wide walks (`search`, `rename_tag`) go through `walk::md_files` (the `ignore` crate, so `.gitignore` and hidden files are respected) and process files in parallel via `rayon`. `follow_links(false)` keeps the walk inside the vault.
- **`vault::cache::ContentCache` serves read-only vault-wide reads, and only those.** Search, `vault_info` and the link graph read through it; every mutating method reads from disk. That split is load-bearing, not stylistic: a stale entry served to `search_notes` is a wrong snippet, while the same entry served to the read half of a read-modify-write would be edited and written back, silently destroying another writer's change. `an_edit_never_builds_on_a_cached_read` pins it, and is mutation-checked. Validity is `(mtime, len)` per file, so a walk + `stat` still happens on every call — that is how a write by Obsidian, another agent or an arriving sync gets noticed — and only changed files are re-read. Measured on 5,000 notes: walk ~5 ms, stat-all ~4 ms, read-all ~50 ms, which is why the read is what gets cached and the walk is not.

## Engineering Principles

Apply these to **everything** written in this repo — production code, tests, scripts, config.

- **KISS** — keep it simple. Prefer the most straightforward solution that works. No clever code where plain code does the job.
- **YAGNI** — build only what the current task requires. No speculative features, options, abstractions, or "future-proofing" for requirements that don't exist yet.
- **DRY** — no duplicated knowledge. Extract a shared helper when the *same* logic appears in multiple places — but don't over-DRY: two superficially similar lines that may diverge are not duplication. KISS/YAGNI win ties.
- **SOLID**
  - **S** — Single responsibility: each module, component, hook, or function does one thing.
  - **O** — Open/closed: extend behavior via new code (new ports, props, variants), not by editing stable internals.
  - **L** — Liskov substitution: implementations of a port/interface must be interchangeable without surprising callers.
  - **I** — Interface segregation: keep props and trait surfaces narrow; don't force consumers to depend on what they don't use.
  - **D** — Dependency inversion: keep the domain layer (`vault/`) free of transport/CLI concerns; concretes are wired together in `main::run_server` (`VaultManager` → `Arc` → `ObsidianHandler`). This repo has no `*Provider`/port abstraction layer and doesn't need one — a full DI/hexagonal setup for a single-process CLI MCP server would be over-engineering (YAGNI/KISS win here).

Principle conflicts resolve toward simplicity: KISS and YAGNI take precedence over premature SOLID/DRY structure.
