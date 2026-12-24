use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::clients::ConfigFormat;

/// Serialization shape for a Goose extension entry in config.yaml
#[derive(Serialize, Deserialize, Clone)]
struct GooseExtension {
    name: String,
    #[serde(rename = "type")]
    ext_type: String,
    cmd: String,
    args: Vec<String>,
    enabled: bool,
    timeout: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStatus {
    /// obsidian-mcp-rs entry present in config.
    ///
    /// `command` is what that entry actually launches, and it is carried here
    /// because the key existing is not the same as the server working. An entry
    /// written before 0.7.0 runs `npx`; one left by a build that has since moved
    /// names a file that is not there. Reporting both as a bare "installed" is
    /// how a config pointing at a deleted binary went unnoticed — `install`
    /// declines to overwrite what it did not write, so nothing else says it.
    Installed { command: Option<String> },
    /// Config file exists but no obsidian entry
    NotInstalled,
    /// Config file does not exist at all
    FileNotFound,
    /// The file is there but we cannot read it. Reporting this as `NotInstalled`
    /// sent the user to `install`, which then failed on the same parse error —
    /// a dead end. Say so instead.
    Unparseable,
}

pub enum WriteOutcome {
    /// An entry is already there and `--force` was not given, so we left it
    /// alone. `differs` says whether it is the entry the user just asked for:
    /// re-running with `--no-edit` used to be a silent no-op that still printed
    /// "restart your client", leaving people convinced they were read-only when
    /// their config still granted full write access.
    AlreadyInstalled {
        differs: bool,
    },
    Written {
        created: bool,
        backup: Option<PathBuf>,
    },
    DryRun {
        would_create: bool,
    },
}

/// Check whether obsidian-mcp-rs is registered in the given config file
pub fn check_status(path: &Path, format: &ConfigFormat) -> InstallStatus {
    backend(format).check_status(path)
}

pub(crate) fn read_launch(path: &Path, format: &ConfigFormat) -> Result<Launch> {
    backend(format).read_launch(path)
}

/// Add (or overwrite) the obsidian-mcp-rs entry in the config file.
///
/// When `force` is true, an existing entry is replaced. When false,
/// `WriteOutcome::AlreadyInstalled { .. }` is returned and the file is left untouched.
pub fn write_entry(
    path: &Path,
    format: &ConfigFormat,
    launch: &Launch,
    dry_run: bool,
    force: bool,
) -> Result<WriteOutcome> {
    backend(format).write_entry(path, launch, dry_run, force)
}

/// Remove the obsidian-mcp-rs entry from the config file.
/// Returns `true` if an entry was found and removed.
pub fn remove_entry(path: &Path, format: &ConfigFormat, dry_run: bool) -> Result<bool> {
    backend(format).remove_entry(path, dry_run)
}

/// Delete the backup taken alongside `path`, if there is one. Called after a
/// successful uninstall: our entry is gone, so the backup of the file that had
/// it is worthless, and in a project-local config it is litter in the user's
/// repo. Returns where it was.
pub fn discard_backup(path: &Path) -> Option<PathBuf> {
    let bak = backup_path(path);
    if bak.exists() && std::fs::remove_file(&bak).is_ok() {
        Some(bak)
    } else {
        None
    }
}

// ── Backend dispatch ──────────────────────────────────────────────────────────

/// One config-file encoding strategy. A new client format is wired up by
/// mapping it to a backend in [`backend`] — existing impls stay untouched (OCP).
trait ConfigBackend {
    fn check_status(&self, path: &Path) -> InstallStatus;
    fn read_launch(&self, path: &Path) -> Result<Launch>;
    fn write_entry(
        &self,
        path: &Path,
        launch: &Launch,
        dry_run: bool,
        force: bool,
    ) -> Result<WriteOutcome>;
    fn remove_entry(&self, path: &Path, dry_run: bool) -> Result<bool>;
}

fn backend(format: &ConfigFormat) -> Box<dyn ConfigBackend> {
    match format {
        ConfigFormat::Standard => Box::new(JsonBackend {
            entry_path: &["mcpServers", "obsidian"],
            build: build_standard,
        }),
        ConfigFormat::ClaudeApp => Box::new(JsonBackend {
            entry_path: &["mcpServers", "obsidian"],
            build: build_claude_app,
        }),
        ConfigFormat::OpenClaw => Box::new(JsonBackend {
            entry_path: &["mcp", "servers", "obsidian"],
            build: build_openclaw,
        }),
        ConfigFormat::VSCode => Box::new(JsonBackend {
            entry_path: &["servers", "obsidian"],
            build: build_vscode,
        }),
        ConfigFormat::Amp => Box::new(JsonBackend {
            entry_path: &["amp.mcpServers", "obsidian"],
            build: build_standard,
        }),
        ConfigFormat::OpenCode => Box::new(JsonBackend {
            entry_path: &["mcp", "obsidian"],
            build: build_opencode,
        }),
        ConfigFormat::Codex => Box::new(TomlBackend),
        ConfigFormat::Goose => Box::new(YamlBackend),
    }
}

// ── Private helpers ───────────────────────────────────────────────────────────

/// Parse a config as JSONC, keeping every byte we don't mean to change.
///
/// Comments are legal here on purpose: VS Code's `mcp.json` officially permits
/// them, and refusing to parse one turned a supported config into a dead end
/// (`list` said "not set", `install` then failed on "line 2 column 3").
fn parse_jsonc(path: &Path, text: &str) -> Result<CstRootNode> {
    CstRootNode::parse(text, &ParseOptions::default())
        .with_context(|| format!("Cannot parse {}", path.display()))
}

pub(super) fn opencode_has_entry(path: &Path) -> Result<bool> {
    json_has_entry(
        path,
        &parse_jsonc(path, &read_to_string(path)?)?,
        &["mcp", "obsidian"],
    )
}

fn json_has_entry(path: &Path, root: &CstRootNode, keys: &[&str]) -> Result<bool> {
    let mut object = root
        .object_value()
        .with_context(|| format!("Expected an object in {}", path.display()))?;
    for &key in keys {
        let mut props = object
            .properties()
            .into_iter()
            .filter(|prop| prop.decoded_name().as_deref() == Some(key));
        let Some(prop) = props.next() else {
            return Ok(false);
        };
        anyhow::ensure!(
            props.next().is_none(),
            "Duplicate {key} in {}",
            path.display()
        );
        object = prop
            .object_value()
            .with_context(|| format!("Expected an object for {key} in {}", path.display()))?;
    }
    Ok(true)
}

fn read_to_string(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("Cannot read {}", path.display()))
}

// ── JSON backend (6 formats differ only by entry path + entry shape) ──────────

struct JsonBackend {
    /// Key path to the obsidian entry, e.g. `["mcpServers", "obsidian"]`.
    entry_path: &'static [&'static str],
    /// Builds the entry value for this format.
    build: fn(&Launch) -> Value,
}

/// Walk `path` down the CST, creating the intermediate objects that don't exist.
/// Returns the object that should hold the entry, and the entry's key.
fn descend<'a>(root: &CstRootNode, path: &'a [&'a str]) -> (CstObject, &'a str) {
    let (last, parents) = path.split_last().expect("entry_path must be non-empty");
    let mut obj = root.object_value_or_set();
    for key in parents {
        obj = obj.object_value_or_set(key);
    }
    (obj, last)
}

impl ConfigBackend for JsonBackend {
    fn read_launch(&self, path: &Path) -> Result<Launch> {
        let text = read_to_string(path)?;
        let root = CstRootNode::parse(&text, &ParseOptions::default())
            .with_context(|| format!("Invalid JSONC in {}", path.display()))?;
        json_has_entry(path, &root, self.entry_path)?;
        let mut entry = root
            .object_value()
            .and_then(|object| object.to_serde_value())
            .context("Expected a JSON configuration object")?;
        for key in self.entry_path {
            entry = entry
                .get_mut(key)
                .map(Value::take)
                .context("Obsidian entry not found")?;
        }
        anyhow::ensure!(
            entry.get("enabled").and_then(Value::as_bool) != Some(false)
                && entry.get("disabled").and_then(Value::as_bool) != Some(true),
            "The Obsidian entry is disabled"
        );
        match entry.get("command") {
            Some(Value::String(command)) => Ok(Launch {
                command: command.clone(),
                args: json_string_args(entry.get("args").context("Obsidian args not found")?)?,
            }),
            Some(Value::Array(_)) if entry.get("args").is_none() => {
                let mut argv = json_string_args(&entry["command"])?.into_iter();
                Ok(Launch {
                    command: argv.next().context("Obsidian command not found")?,
                    args: argv.collect(),
                })
            }
            _ => anyhow::bail!("Expected a configured local Obsidian MCP command"),
        }
    }

    fn check_status(&self, path: &Path) -> InstallStatus {
        if !path.exists() {
            return InstallStatus::FileNotFound;
        }
        let Ok(text) = read_to_string(path) else {
            return InstallStatus::Unparseable;
        };
        let Ok(root) = CstRootNode::parse(&text, &ParseOptions::default()) else {
            return InstallStatus::Unparseable;
        };
        if json_has_entry(path, &root, self.entry_path).is_err() {
            return InstallStatus::Unparseable;
        }
        let Some(mut obj) = root.object_value() else {
            return InstallStatus::Unparseable;
        };
        let (last, parents) = self
            .entry_path
            .split_last()
            .expect("entry_path must be non-empty");
        for key in parents {
            match obj.object_value(key) {
                Some(next) => obj = next,
                None => return InstallStatus::NotInstalled,
            }
        }
        match obj.get(last) {
            Some(prop) => InstallStatus::Installed {
                command: prop.to_serde_value().as_ref().and_then(entry_command),
            },
            None => InstallStatus::NotInstalled,
        }
    }

    fn write_entry(
        &self,
        path: &Path,
        launch: &Launch,
        dry_run: bool,
        force: bool,
    ) -> Result<WriteOutcome> {
        let file_exists = path.exists();
        let text = if file_exists {
            read_to_string(path)?
        } else {
            "{}\n".to_string()
        };
        let root = parse_jsonc(path, &text)?;
        json_has_entry(path, &root, self.entry_path)?;
        let (obj, key) = descend(&root, self.entry_path);

        let wanted = (self.build)(launch);

        let existing = obj.get(key);
        if let Some(prop) = &existing
            && !force
        {
            return Ok(WriteOutcome::AlreadyInstalled {
                differs: prop.to_serde_value().as_ref() != Some(&wanted),
            });
        }

        let entry = to_cst(&wanted);

        // Only this key is touched. Every other line of the user's config —
        // their other servers, their comments, their key order, their
        // indentation — is carried through untouched. Rewriting the whole file
        // through serde would have been a fraction of the code and would have
        // reformatted a file the user did not ask us to reformat.
        match existing {
            Some(prop) => {
                prop.replace_with(key, entry);
            }
            None => {
                obj.append(key, entry);
            }
        }

        if dry_run {
            return Ok(WriteOutcome::DryRun {
                would_create: !file_exists,
            });
        }

        let backup = write_with_backup(path, &root.to_string())?;
        Ok(WriteOutcome::Written {
            created: !file_exists,
            backup,
        })
    }

    fn remove_entry(&self, path: &Path, dry_run: bool) -> Result<bool> {
        if !path.exists() {
            return Ok(false);
        }
        let text = read_to_string(path)?;
        let root = parse_jsonc(path, &text)?;
        json_has_entry(path, &root, self.entry_path)?;
        let Some(mut obj) = root.object_value() else {
            return Ok(false);
        };
        let (last, parents) = self
            .entry_path
            .split_last()
            .expect("entry_path must be non-empty");
        for key in parents {
            match obj.object_value(key) {
                Some(next) => obj = next,
                None => return Ok(false),
            }
        }
        let Some(prop) = obj.get(last) else {
            return Ok(false);
        };
        prop.remove();
        if !dry_run {
            write_with_backup(path, &root.to_string())?;
        }
        Ok(true)
    }
}

/// The binary an existing JSON entry launches.
///
/// Most clients store it as a string; opencode stores command and arguments as
/// one array, where the binary is the head.
fn entry_command(entry: &Value) -> Option<String> {
    match entry.get("command")? {
        Value::String(s) => Some(s.clone()),
        Value::Array(argv) => argv.first()?.as_str().map(str::to_owned),
        _ => None,
    }
}

fn json_string_args(value: &Value) -> Result<Vec<String>> {
    value
        .as_array()
        .context("Expected an argument array")?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .context("Expected a string argument")
        })
        .collect()
}

/// A `serde_json::Value` as something the CST can splice in. The entry builders
/// stay written in `json!`, which is far easier to read than a CST literal.
fn to_cst(v: &Value) -> CstInputValue {
    match v {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(a) => CstInputValue::Array(a.iter().map(to_cst).collect()),
        Value::Object(o) => {
            CstInputValue::Object(o.iter().map(|(k, v)| (k.clone(), to_cst(v))).collect())
        }
    }
}

/// What an installed entry runs: the binary, and the arguments it is handed.
///
/// The single source of truth — the JSON, TOML and YAML backends all encode
/// this one value, and status detection compares against it. Previously each
/// backend spelled out `npx -y obsidian-mcp-rs` for itself, which is how the
/// same invocation came to exist in five places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Launch {
    /// Absolute path to the installed binary. Never `npx`: see `binary`.
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
}

impl Launch {
    pub(crate) fn new(
        binary: &Path,
        vaults: &[String],
        no_edit: bool,
        write_folders: &[String],
    ) -> Self {
        let mut args = Vec::new();
        if no_edit {
            args.push("--no-edit".to_string());
        }
        for folder in write_folders {
            args.push("--write-folder".to_string());
            args.push(folder.clone());
        }
        args.extend(vaults.iter().cloned());
        Self {
            command: binary.to_string_lossy().into_owned(),
            args,
        }
    }

    fn json_args(&self) -> Vec<Value> {
        self.args.iter().map(|a| json!(a)).collect()
    }

    /// Command and arguments as one list, for the clients that want it that way.
    fn argv(&self) -> Vec<String> {
        let mut argv = vec![self.command.clone()];
        argv.extend(self.args.iter().cloned());
        argv
    }

    /// Does what is already in the config match what we would write?
    ///
    /// Both halves matter now: an entry left over from the `npx` era has the
    /// right arguments after the first two and entirely the wrong command.
    fn matches(&self, installed: Result<Launch>) -> bool {
        installed.is_ok_and(|other| other == *self)
    }
}

fn build_standard(launch: &Launch) -> Value {
    json!({ "command": launch.command, "args": launch.json_args() })
}

fn build_claude_app(launch: &Launch) -> Value {
    json!({ "type": "stdio", "command": launch.command, "args": launch.json_args() })
}

fn build_openclaw(launch: &Launch) -> Value {
    json!({ "command": launch.command, "args": launch.json_args(), "transport": "stdio" })
}

fn build_vscode(launch: &Launch) -> Value {
    json!({ "type": "stdio", "command": launch.command, "args": launch.json_args() })
}

fn build_opencode(launch: &Launch) -> Value {
    // opencode merges command + args into a single array
    json!({ "type": "local", "command": launch.argv().into_iter().map(Value::from).collect::<Vec<_>>() })
}

pub(super) fn check_destination(path: &Path) -> Result<()> {
    for file in [path.to_owned(), backup_path(path)] {
        if file.try_exists()? {
            anyhow::ensure!(file.is_file(), "Expected a file at {}", file.display());
            std::fs::OpenOptions::new()
                .write(true)
                .open(&file)
                .with_context(|| format!("Cannot write {}", file.display()))?;
        } else {
            if let Some(parent) = file.ancestors().skip(1).find(|p| p.exists()) {
                anyhow::ensure!(
                    parent.is_dir() && !parent.metadata()?.permissions().readonly(),
                    "Cannot create files under {}",
                    parent.display()
                );
            }
            break;
        }
    }
    Ok(())
}

/// Create parent dirs, back up any existing file, then write `content`.
/// Shared by every backend so the dir/backup/write dance lives in one place.
///
/// Returns where the previous contents were saved, if there were any. The caller
/// is expected to *tell the user*: an installer that edits files you did not
/// write earns its trust by saying what it did and where the original went.
fn write_with_backup(path: &Path, content: &str) -> Result<Option<PathBuf>> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Cannot create directory {}", parent.display()))?;
    }
    let backup = if path.exists() {
        let bak = backup_path(path);
        std::fs::copy(path, &bak)
            .with_context(|| format!("Cannot write backup to {}", bak.display()))?;
        Some(bak)
    } else {
        None
    };
    std::fs::write(path, content).with_context(|| format!("Cannot write {}", path.display()))?;
    Ok(backup)
}

/// Where the pre-edit contents go: `mcp.json` → `mcp.json.bak`.
///
/// One backup per config, overwritten each time. It used to hunt for a free
/// `.bak.1`, `.bak.2`, … which meant every re-install left another file behind —
/// inside `.cursor/` and `.vscode/`, that is litter in the user's git repo. The
/// backup that matters is the most recent one.
fn backup_path(path: &Path) -> PathBuf {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("bak");
    path.with_extension(format!("{ext}.bak"))
}

// ── TOML backend (Codex CLI) ──────────────────────────────────────────────────

struct TomlBackend;

impl ConfigBackend for TomlBackend {
    fn read_launch(&self, path: &Path) -> Result<Launch> {
        let doc = read_to_string(path)?
            .parse::<toml_edit::DocumentMut>()
            .with_context(|| format!("Invalid TOML in {}", path.display()))?;
        let entry = doc
            .get("mcp_servers")
            .and_then(|servers| servers.get("obsidian"))
            .context("Obsidian entry not found")?;
        anyhow::ensure!(
            entry.get("enabled").and_then(|value| value.as_bool()) != Some(false),
            "The Obsidian entry is disabled"
        );
        Ok(Launch {
            command: toml_obsidian_command(&doc).context("Obsidian command not found")?,
            args: entry
                .get("args")
                .and_then(|value| value.as_array())
                .context("Obsidian args not found")?
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_owned)
                        .context("Expected a string argument")
                })
                .collect::<Result<_>>()?,
        })
    }

    fn check_status(&self, path: &Path) -> InstallStatus {
        if !path.exists() {
            return InstallStatus::FileNotFound;
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            return InstallStatus::Unparseable;
        };
        let Ok(doc) = content.parse::<toml_edit::DocumentMut>() else {
            return InstallStatus::Unparseable;
        };
        if !valid_servers_table(&doc) {
            return InstallStatus::Unparseable;
        }
        if toml_has_obsidian(&doc) {
            InstallStatus::Installed {
                command: toml_obsidian_command(&doc),
            }
        } else {
            InstallStatus::NotInstalled
        }
    }

    fn write_entry(
        &self,
        path: &Path,
        launch: &Launch,
        dry_run: bool,
        force: bool,
    ) -> Result<WriteOutcome> {
        let file_exists = path.exists();
        let mut doc: toml_edit::DocumentMut = if file_exists {
            let content = std::fs::read_to_string(path)
                .with_context(|| format!("Cannot read {}", path.display()))?;
            content
                .parse()
                .with_context(|| format!("Invalid TOML in {}", path.display()))?
        } else {
            toml_edit::DocumentMut::new()
        };

        anyhow::ensure!(
            valid_servers_table(&doc),
            "Expected a [mcp_servers] table in {}",
            path.display()
        );
        if toml_has_obsidian(&doc) && !force {
            // Every backend encodes the same invocation, so comparing it is what
            // answers "is this the entry you just asked for?" — including
            // whether it carries --no-edit, and whether it still points at the
            // npx command this installer stopped writing.
            return Ok(WriteOutcome::AlreadyInstalled {
                differs: !launch.matches(self.read_launch(path)),
            });
        }
        if dry_run {
            return Ok(WriteOutcome::DryRun {
                would_create: !file_exists,
            });
        }

        let mut args_arr = toml_edit::Array::new();
        for a in &launch.args {
            args_arr.push(a.as_str());
        }

        let mut obsidian = toml_edit::Table::new();
        obsidian.insert("command", toml_edit::value(launch.command.as_str()));
        obsidian.insert("args", toml_edit::value(args_arr));

        if !doc.contains_key("mcp_servers") {
            doc.insert(
                "mcp_servers",
                toml_edit::Item::Table(toml_edit::Table::new()),
            );
        }
        if let Some(servers) = doc
            .get_mut("mcp_servers")
            .and_then(|item| item.as_table_mut())
        {
            servers.insert("obsidian", toml_edit::Item::Table(obsidian));
        }

        let backup = write_with_backup(path, &doc.to_string())?;
        Ok(WriteOutcome::Written {
            created: !file_exists,
            backup,
        })
    }

    fn remove_entry(&self, path: &Path, dry_run: bool) -> Result<bool> {
        if !path.exists() {
            return Ok(false);
        }
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("Cannot read {}", path.display()))?;
        let mut doc: toml_edit::DocumentMut = content
            .parse()
            .with_context(|| format!("Invalid TOML in {}", path.display()))?;

        anyhow::ensure!(
            valid_servers_table(&doc),
            "Expected a [mcp_servers] table in {}",
            path.display()
        );
        let removed = doc
            .get_mut("mcp_servers")
            .and_then(|item| item.as_table_mut())
            .map(|t| t.remove("obsidian").is_some())
            .unwrap_or(false);

        if removed && !dry_run {
            write_with_backup(path, &doc.to_string())?;
        }
        Ok(removed)
    }
}

fn valid_servers_table(doc: &toml_edit::DocumentMut) -> bool {
    doc.get("mcp_servers").is_none_or(|item| item.is_table())
}

fn toml_has_obsidian(doc: &toml_edit::DocumentMut) -> bool {
    doc.get("mcp_servers")
        .and_then(|item| item.as_table())
        .map(|t| t.contains_key("obsidian"))
        .unwrap_or(false)
}

fn toml_obsidian_command(doc: &toml_edit::DocumentMut) -> Option<String> {
    doc.get("mcp_servers")?
        .get("obsidian")?
        .get("command")?
        .as_str()
        .map(str::to_owned)
}

// ── YAML backend (Goose) ──────────────────────────────────────────────────────

struct YamlBackend;

impl ConfigBackend for YamlBackend {
    fn read_launch(&self, path: &Path) -> Result<Launch> {
        let doc = crate::yaml::parse::<noyalib::Value>(&read_to_string(path)?)
            .with_context(|| format!("Invalid YAML in {}", path.display()))?;
        anyhow::ensure!(
            yaml_obsidian_positions(&doc).len() == 1,
            "Expected one Obsidian entry"
        );
        let entry = yaml_obsidian_entry(&doc).context("Obsidian entry not found")?;
        anyhow::ensure!(
            entry.get("enabled").and_then(|value| value.as_bool()) != Some(false),
            "The Obsidian entry is disabled"
        );
        Ok(Launch {
            command: yaml_obsidian_command(&doc).context("Obsidian command not found")?,
            args: entry
                .get("args")
                .and_then(|value| value.as_sequence())
                .context("Obsidian args not found")?
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_owned)
                        .context("Expected a string argument")
                })
                .collect::<Result<_>>()?,
        })
    }

    fn check_status(&self, path: &Path) -> InstallStatus {
        if !path.exists() {
            return InstallStatus::FileNotFound;
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            return InstallStatus::Unparseable;
        };
        let Ok(doc) = crate::yaml::parse::<noyalib::Value>(&content) else {
            return InstallStatus::Unparseable;
        };
        if !valid_extensions(&doc) {
            return InstallStatus::Unparseable;
        }
        if yaml_has_obsidian(&doc) {
            InstallStatus::Installed {
                command: yaml_obsidian_command(&doc),
            }
        } else {
            InstallStatus::NotInstalled
        }
    }

    fn write_entry(
        &self,
        path: &Path,
        launch: &Launch,
        dry_run: bool,
        force: bool,
    ) -> Result<WriteOutcome> {
        let file_exists = path.exists();
        let content = if file_exists {
            std::fs::read_to_string(path)
                .with_context(|| format!("Cannot read {}", path.display()))?
        } else {
            String::new()
        };
        let mut doc = crate::yaml::document(&content)
            .with_context(|| format!("Invalid YAML in {}", path.display()))?;
        let value = doc.as_value();

        anyhow::ensure!(
            valid_extensions(&value),
            "Expected an extensions list in {}",
            path.display()
        );
        if yaml_has_obsidian(&value) && !force {
            return Ok(WriteOutcome::AlreadyInstalled {
                differs: !launch.matches(self.read_launch(path)),
            });
        }
        let positions = yaml_obsidian_positions(&value);
        let has_extensions = value
            .get("extensions")
            .is_some_and(|extensions| extensions.as_sequence().is_some());
        drop(value);

        // Build the extension entry via serde to avoid Value API uncertainty
        let goose_ext = GooseExtension {
            name: "obsidian".into(),
            ext_type: "stdio".into(),
            cmd: launch.command.clone(),
            args: launch.args.clone(),
            enabled: true,
            timeout: 300,
        };
        let entry: noyalib::Value = noyalib::to_value(&goose_ext)?;

        if let Some(first) = positions.first() {
            doc.set_value(&format!("extensions[{first}]"), &entry)?;
            for index in positions.iter().skip(1).rev() {
                doc.remove(&format!("extensions[{index}]"))?;
            }
        } else if has_extensions {
            // Append to the extensions sequence, or create it if absent / not a list.
            doc.push_back_value("extensions", &entry)?;
        } else {
            doc.set_path("extensions", &noyalib::Value::Sequence(vec![entry]))?;
        }

        if dry_run {
            return Ok(WriteOutcome::DryRun {
                would_create: !file_exists,
            });
        }
        let backup = write_with_backup(path, &doc.to_string())?;
        Ok(WriteOutcome::Written {
            created: !file_exists,
            backup,
        })
    }

    fn remove_entry(&self, path: &Path, dry_run: bool) -> Result<bool> {
        if !path.exists() {
            return Ok(false);
        }
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("Cannot read {}", path.display()))?;
        let mut doc = crate::yaml::document(&content)
            .with_context(|| format!("Invalid YAML in {}", path.display()))?;
        anyhow::ensure!(
            valid_extensions(&doc.as_value()),
            "Expected an extensions list in {}",
            path.display()
        );
        let positions = yaml_obsidian_positions(&doc.as_value());
        let removed = !positions.is_empty();

        if removed && !dry_run {
            for index in positions.iter().rev() {
                doc.remove(&format!("extensions[{index}]"))?;
            }
            write_with_backup(path, &doc.to_string())?;
        }
        Ok(removed)
    }
}

fn valid_extensions(doc: &noyalib::Value) -> bool {
    (doc.is_mapping() || doc.is_null())
        && doc
            .get("extensions")
            .is_none_or(|value| value.is_sequence())
}

fn yaml_has_obsidian(doc: &noyalib::Value) -> bool {
    yaml_obsidian_entry(doc).is_some()
}

fn yaml_obsidian_entry(doc: &noyalib::Value) -> Option<&noyalib::Value> {
    doc.get("extensions")?
        .as_sequence()?
        .iter()
        .find(|item| is_yaml_obsidian(item))
}

fn is_yaml_obsidian(entry: &noyalib::Value) -> bool {
    entry.get("name").and_then(|name| name.as_str()) == Some("obsidian")
}

fn yaml_obsidian_positions(doc: &noyalib::Value) -> Vec<usize> {
    doc.get("extensions")
        .and_then(|extensions| extensions.as_sequence())
        .map(|entries| {
            entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| is_yaml_obsidian(entry).then_some(index))
                .collect()
        })
        .unwrap_or_default()
}

fn yaml_obsidian_command(doc: &noyalib::Value) -> Option<String> {
    yaml_obsidian_entry(doc)?
        .get("cmd")?
        .as_str()
        .map(str::to_owned)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// The `Launch` a test would get from a real install, with a fixed binary
    /// path so assertions do not depend on where this machine keeps user data.
    fn launch(vaults: &[PathBuf], no_edit: bool) -> Launch {
        let strings: Vec<String> = vaults
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        Launch::new(Path::new(TEST_BINARY), &strings, no_edit, &[])
    }

    const TEST_BINARY: &str = "/opt/obsidian-mcp-rs/bin/obsidian-mcp-rs";

    /// An empty config in whatever syntax this format expects.
    fn empty_for(format: &ConfigFormat) -> &'static str {
        match format {
            ConfigFormat::Codex => "",
            ConfigFormat::Goose => "{}\n",
            _ => "{}",
        }
    }

    fn temp_cfg(content: &str) -> (TempDir, std::path::PathBuf) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, content).unwrap();
        (dir, path)
    }

    // ── check_status ─────────────────────────────────────────────────────────

    #[test]
    fn check_status_file_not_found() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("missing.json");
        assert_eq!(
            check_status(&path, &ConfigFormat::Standard),
            InstallStatus::FileNotFound
        );
    }

    #[test]
    fn check_status_not_installed_empty_object() {
        let (_dir, path) = temp_cfg("{}");
        assert_eq!(
            check_status(&path, &ConfigFormat::Standard),
            InstallStatus::NotInstalled
        );
    }

    #[test]
    fn check_status_installed_standard() {
        let (_dir, path) = temp_cfg(r#"{"mcpServers":{"obsidian":{"command":"/opt/srv"}}}"#);
        assert_eq!(
            check_status(&path, &ConfigFormat::Standard),
            InstallStatus::Installed {
                command: Some("/opt/srv".to_string())
            }
        );
    }

    #[test]
    fn check_status_installed_openclaw() {
        let (_dir, path) = temp_cfg(r#"{"mcp":{"servers":{"obsidian":{}}}}"#);
        assert_eq!(
            check_status(&path, &ConfigFormat::OpenClaw),
            InstallStatus::Installed { command: None }
        );
    }

    /// The entry that made this necessary. `list` reported it as installed
    /// because the key was there, and it had been launching nothing for weeks.
    #[test]
    fn check_status_reports_the_command_a_stale_npx_entry_runs() {
        let (_dir, path) = temp_cfg(
            r#"{"mcpServers":{"obsidian":{"command":"npx","args":["-y","obsidian-mcp-rs","/v"]}}}"#,
        );
        assert_eq!(
            check_status(&path, &ConfigFormat::Standard),
            InstallStatus::Installed {
                command: Some("npx".to_string())
            }
        );
    }

    /// opencode merges command and arguments into one array, so the binary is
    /// the head of it rather than a `command` string.
    #[test]
    fn check_status_reads_the_command_out_of_an_opencode_argv() {
        let (_dir, path) =
            temp_cfg(r#"{"mcp":{"obsidian":{"type":"local","command":["/opt/srv","/vault"]}}}"#);
        assert_eq!(
            check_status(&path, &ConfigFormat::OpenCode),
            InstallStatus::Installed {
                command: Some("/opt/srv".to_string())
            }
        );
    }

    // ── write_entry ───────────────────────────────────────────────────────────

    #[test]
    fn write_entry_creates_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("new.json");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::Written { created: true, .. }
        ));
        assert!(path.exists());
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(content["mcpServers"]["obsidian"].is_object());
    }

    #[test]
    fn write_entry_already_installed_no_force() {
        let (_dir, path) = temp_cfg(r#"{"mcpServers":{"obsidian":{"command":"npx"}}}"#);
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        assert!(matches!(outcome, WriteOutcome::AlreadyInstalled { .. }));
    }

    #[test]
    fn write_entry_force_overwrites() {
        let (_dir, path) = temp_cfg(r#"{"mcpServers":{"obsidian":{"command":"old"}}}"#);
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            true,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::Written { created: false, .. }
        ));
    }

    #[test]
    fn write_entry_dry_run_does_not_write() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("dry.json");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            true,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::DryRun { would_create: true }
        ));
        assert!(!path.exists());
    }

    #[test]
    fn write_entry_no_edit_flag_included_in_args() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.json");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, true),
            false,
            false,
        )
        .unwrap();
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let args = content["mcpServers"]["obsidian"]["args"]
            .as_array()
            .unwrap();
        let has_no_edit = args.iter().any(|v| v.as_str() == Some("--no-edit"));
        assert!(has_no_edit, "expected --no-edit in args: {args:?}");
    }

    #[test]
    fn write_entry_no_edit_false_not_in_args() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.json");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let args = content["mcpServers"]["obsidian"]["args"]
            .as_array()
            .unwrap();
        let has_no_edit = args.iter().any(|v| v.as_str() == Some("--no-edit"));
        assert!(
            !has_no_edit,
            "--no-edit should not appear when no_edit=false"
        );
    }

    #[test]
    fn write_entry_openclaw_format() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("openclaw.json");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        write_entry(
            &path,
            &ConfigFormat::OpenClaw,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(content["mcp"]["servers"]["obsidian"].is_object());
        assert_eq!(content["mcp"]["servers"]["obsidian"]["transport"], "stdio");
    }

    #[test]
    fn write_entry_claude_app_format_has_type_stdio() {
        // Claude Code configs (`.mcp.json` local + `~/.claude.json` global) both
        // use the ClaudeApp format: `mcpServers` root, entry with `type: stdio`.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".mcp.json");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        write_entry(
            &path,
            &ConfigFormat::ClaudeApp,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let entry = &content["mcpServers"]["obsidian"];
        assert!(entry.is_object());
        assert_eq!(entry["type"], "stdio");
        assert_eq!(entry["command"], TEST_BINARY);
    }

    #[test]
    fn every_format_points_at_the_binary_rather_than_npx() {
        // The whole point of the change: no config may carry an `npx`
        // invocation, because that is what builds the process chain, goes stale
        // on update, and hides the client's death from the parent watch.
        let vaults = vec![PathBuf::from("/vault")];
        for format in [
            ConfigFormat::Standard,
            ConfigFormat::ClaudeApp,
            ConfigFormat::OpenClaw,
            ConfigFormat::VSCode,
            ConfigFormat::Amp,
            ConfigFormat::OpenCode,
            ConfigFormat::Codex,
            ConfigFormat::Goose,
        ] {
            let (_dir, path) = temp_cfg(empty_for(&format));
            write_entry(&path, &format, &launch(&vaults, false), false, false).unwrap();
            let written = std::fs::read_to_string(&path).unwrap();
            assert!(
                written.contains(TEST_BINARY),
                "{format:?} did not write the binary path: {written}"
            );
            assert!(
                !written.contains("npx"),
                "{format:?} still writes an npx invocation: {written}"
            );
        }
    }

    #[test]
    fn an_entry_left_over_from_the_npx_era_reads_as_different() {
        // Same vault, same flags, but the command is the old `npx`. Comparing
        // only the arguments — which is what this used to do — would call that
        // "already installed" and leave the broken entry in place forever.
        let (_dir, path) = temp_cfg(
            r#"{"mcpServers":{"obsidian":{"command":"npx","args":["-y","obsidian-mcp-rs","/vault"]}}}"#,
        );
        let vaults = vec![PathBuf::from("/vault")];

        let outcome = write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();

        assert!(matches!(
            outcome,
            WriteOutcome::AlreadyInstalled { differs: true }
        ));
    }

    #[test]
    fn the_entry_we_just_wrote_reads_as_unchanged() {
        let (_dir, path) = temp_cfg("{}");
        let vaults = vec![PathBuf::from("/vault")];
        write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();

        let outcome = write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();

        assert!(matches!(
            outcome,
            WriteOutcome::AlreadyInstalled { differs: false }
        ));
    }

    #[test]
    fn no_edit_still_reaches_every_backend() {
        let vaults = vec![PathBuf::from("/vault")];
        for format in [
            ConfigFormat::Standard,
            ConfigFormat::Codex,
            ConfigFormat::Goose,
        ] {
            let (_dir, path) = temp_cfg(empty_for(&format));
            write_entry(&path, &format, &launch(&vaults, true), false, false).unwrap();
            assert!(
                std::fs::read_to_string(&path)
                    .unwrap()
                    .contains("--no-edit"),
                "{format:?} dropped --no-edit"
            );
        }
    }

    #[test]
    fn write_entry_creates_backup() {
        let (_dir, path) = temp_cfg(r#"{"mcpServers":{}}"#);
        let vaults = vec![std::path::PathBuf::from("/vault")];
        write_entry(
            &path,
            &ConfigFormat::Standard,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        let bak = path.with_extension("json.bak");
        assert!(bak.exists());
    }

    // ── remove_entry ──────────────────────────────────────────────────────────

    #[test]
    fn remove_entry_missing_file_returns_false() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("missing.json");
        assert!(!remove_entry(&path, &ConfigFormat::Standard, false).unwrap());
    }

    #[test]
    fn remove_entry_not_installed_returns_false() {
        let (_dir, path) = temp_cfg(r#"{"mcpServers":{}}"#);
        assert!(!remove_entry(&path, &ConfigFormat::Standard, false).unwrap());
    }

    #[test]
    fn remove_entry_removes_standard() {
        let (_dir, path) = temp_cfg(r#"{"mcpServers":{"obsidian":{"command":"npx"}}}"#);
        assert!(remove_entry(&path, &ConfigFormat::Standard, false).unwrap());
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(content["mcpServers"]["obsidian"].is_null());
    }

    #[test]
    fn remove_entry_dry_run_does_not_modify() {
        let original = r#"{"mcpServers":{"obsidian":{"command":"npx"}}}"#;
        let (_dir, path) = temp_cfg(original);
        assert!(remove_entry(&path, &ConfigFormat::Standard, true).unwrap());
        // File should be unchanged
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn remove_entry_removes_openclaw() {
        let (_dir, path) =
            temp_cfg(r#"{"mcp":{"servers":{"obsidian":{"command":"npx","transport":"stdio"}}}}"#);
        assert!(remove_entry(&path, &ConfigFormat::OpenClaw, false).unwrap());
        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(content["mcp"]["servers"]["obsidian"].is_null());
    }

    // ── TOML (Codex) ──────────────────────────────────────────────────────────

    fn temp_toml(content: &str) -> (TempDir, std::path::PathBuf) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, content).unwrap();
        (dir, path)
    }

    #[test]
    fn check_status_toml_file_not_found() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("missing.toml");
        assert_eq!(
            check_status(&path, &ConfigFormat::Codex),
            InstallStatus::FileNotFound
        );
    }

    #[test]
    fn check_status_toml_not_installed() {
        let (_dir, path) = temp_toml("");
        assert_eq!(
            check_status(&path, &ConfigFormat::Codex),
            InstallStatus::NotInstalled
        );
    }

    #[test]
    fn check_status_toml_installed() {
        let (_dir, path) = temp_toml("[mcp_servers.obsidian]\ncommand = \"npx\"\n");
        assert_eq!(
            check_status(&path, &ConfigFormat::Codex),
            InstallStatus::Installed {
                command: Some("npx".to_string())
            }
        );
    }

    #[test]
    fn write_entry_toml_creates_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Codex,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::Written { created: true, .. }
        ));
        assert!(path.exists());
        let content: toml_edit::DocumentMut =
            std::fs::read_to_string(&path).unwrap().parse().unwrap();
        assert!(
            content
                .get("mcp_servers")
                .and_then(|s| s.as_table())
                .map(|t| t.contains_key("obsidian"))
                .unwrap_or(false)
        );
    }

    #[test]
    fn write_entry_toml_already_installed_no_force() {
        let (_dir, path) = temp_toml("[mcp_servers.obsidian]\ncommand = \"npx\"\n");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Codex,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        assert!(matches!(outcome, WriteOutcome::AlreadyInstalled { .. }));
    }

    #[test]
    fn write_entry_toml_dry_run() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Codex,
            &launch(&vaults, false),
            true,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::DryRun { would_create: true }
        ));
        assert!(!path.exists());
    }

    #[test]
    fn remove_entry_toml_removes() {
        let (_dir, path) = temp_toml("[mcp_servers.obsidian]\ncommand = \"npx\"\n");
        assert!(remove_entry(&path, &ConfigFormat::Codex, false).unwrap());
        let content: toml_edit::DocumentMut =
            std::fs::read_to_string(&path).unwrap().parse().unwrap();
        assert!(
            !content
                .get("mcp_servers")
                .and_then(|s| s.as_table())
                .map(|t| t.contains_key("obsidian"))
                .unwrap_or(false)
        );
    }

    #[test]
    fn remove_entry_toml_not_installed() {
        let (_dir, path) = temp_toml("");
        assert!(!remove_entry(&path, &ConfigFormat::Codex, false).unwrap());
    }

    // ── YAML (Goose) ──────────────────────────────────────────────────────────

    fn temp_yaml(content: &str) -> (TempDir, std::path::PathBuf) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, content).unwrap();
        (dir, path)
    }

    #[test]
    fn check_status_yaml_file_not_found() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("missing.yaml");
        assert_eq!(
            check_status(&path, &ConfigFormat::Goose),
            InstallStatus::FileNotFound
        );
    }

    #[test]
    fn check_status_yaml_not_installed() {
        let (_dir, path) = temp_yaml("extensions: []\n");
        assert_eq!(
            check_status(&path, &ConfigFormat::Goose),
            InstallStatus::NotInstalled
        );
    }

    #[test]
    fn check_status_yaml_installed() {
        let (_dir, path) = temp_yaml(
            "extensions:\n  - name: obsidian\n    type: stdio\n    cmd: npx\n    args: []\n    enabled: true\n    timeout: 300\n",
        );
        assert_eq!(
            check_status(&path, &ConfigFormat::Goose),
            InstallStatus::Installed {
                command: Some("npx".to_string())
            }
        );
    }

    #[test]
    fn write_entry_yaml_creates_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.yaml");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Goose,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::Written { created: true, .. }
        ));
        assert!(path.exists());
        let doc: noyalib::Value =
            crate::yaml::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let found = doc
            .get("extensions")
            .and_then(|v| v.as_sequence())
            .map(|seq| {
                seq.iter()
                    .any(|item| item.get("name").and_then(|n| n.as_str()) == Some("obsidian"))
            })
            .unwrap_or(false);
        assert!(found);
    }

    #[test]
    fn write_entry_yaml_already_installed_no_force() {
        let (_dir, path) = temp_yaml(
            "extensions:\n  - name: obsidian\n    type: stdio\n    cmd: npx\n    args: []\n    enabled: true\n    timeout: 300\n",
        );
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Goose,
            &launch(&vaults, false),
            false,
            false,
        )
        .unwrap();
        assert!(matches!(outcome, WriteOutcome::AlreadyInstalled { .. }));
    }

    #[test]
    fn write_entry_yaml_dry_run() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.yaml");
        let vaults = vec![std::path::PathBuf::from("/vault")];
        let outcome = write_entry(
            &path,
            &ConfigFormat::Goose,
            &launch(&vaults, false),
            true,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            WriteOutcome::DryRun { would_create: true }
        ));
        assert!(!path.exists());
    }

    #[test]
    fn remove_entry_yaml_removes() {
        let (_dir, path) = temp_yaml(
            "extensions:\n  - name: obsidian\n    type: stdio\n    cmd: npx\n    args: []\n    enabled: true\n    timeout: 300\n",
        );
        assert!(remove_entry(&path, &ConfigFormat::Goose, false).unwrap());
        let doc: noyalib::Value =
            crate::yaml::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let found = doc
            .get("extensions")
            .and_then(|v| v.as_sequence())
            .map(|seq| {
                seq.iter()
                    .any(|item| item.get("name").and_then(|n| n.as_str()) == Some("obsidian"))
            })
            .unwrap_or(false);
        assert!(!found);
    }

    #[test]
    fn remove_entry_yaml_not_installed() {
        let (_dir, path) = temp_yaml("extensions: []\n");
        assert!(!remove_entry(&path, &ConfigFormat::Goose, false).unwrap());
    }

    #[test]
    fn yaml_install_and_uninstall_preserve_other_extensions_and_comments() {
        let original = "# local settings\nGOOSE_MODEL: 'a:b' # keep quotes\nextensions:\n  - name: existing # keep extension\n    cmd: '/bin/other'\n    args: [\"--flag\"]\nfooter: 'yes' # keep footer\n";
        let (_dir, path) = temp_yaml(original);
        let launch = launch(&[PathBuf::from("/vault")], false);
        write_entry(&path, &ConfigFormat::Goose, &launch, false, false).unwrap();
        let installed = std::fs::read_to_string(&path).unwrap();
        assert!(installed.starts_with(original.split("footer:").next().unwrap()));
        assert!(installed.ends_with("footer: 'yes' # keep footer\n"));
        assert!(remove_entry(&path, &ConfigFormat::Goose, false).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn yaml_flow_sequence_and_crlf_survive_install_and_uninstall() {
        let original = "# local settings\r\nextensions: [] # keep comment\r\nmodel: 'yes'\r\n";
        let (_dir, path) = temp_yaml(original);
        let launch = launch(&[PathBuf::from("/vault")], false);
        write_entry(&path, &ConfigFormat::Goose, &launch, false, false).unwrap();
        let installed = std::fs::read_to_string(&path).unwrap();
        assert!(installed.starts_with("# local settings\r\nextensions: ["));
        assert!(installed.ends_with("] # keep comment\r\nmodel: 'yes'\r\n"));
        assert!(remove_entry(&path, &ConfigFormat::Goose, false).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn yaml_force_updates_one_entry_and_removes_its_duplicates() {
        let original = "# local settings\nextensions:\n  - name: obsidian\n    cmd: npx\n    args: []\n  - name: other # keep extension\n    cmd: '/bin/other'\n  - name: obsidian\n    cmd: old\nfooter: 'yes' # keep footer\n";
        let (_dir, path) = temp_yaml(original);
        let launch = launch(&[PathBuf::from("/vault")], true);
        write_entry(&path, &ConfigFormat::Goose, &launch, false, true).unwrap();
        let installed = std::fs::read_to_string(&path).unwrap();
        assert!(installed.starts_with("# local settings\nextensions:\n"));
        assert!(installed.contains("  - name: other # keep extension\n    cmd: '/bin/other'\n"));
        assert!(installed.ends_with("footer: 'yes' # keep footer\n"));
        let doc = crate::yaml::parse::<noyalib::Value>(&installed).unwrap();
        assert_eq!(yaml_obsidian_positions(&doc).len(), 1);
        assert_eq!(yaml_obsidian_command(&doc), Some(launch.command));
        assert_eq!(
            yaml_obsidian_entry(&doc).unwrap()["args"],
            noyalib::to_value(&launch.args).unwrap()
        );
    }

    #[test]
    fn yaml_duplicate_keys_do_not_get_rewritten() {
        let original = "extensions: []\nextensions: []\n";
        let (_dir, path) = temp_yaml(original);
        let launch = launch(&[PathBuf::from("/vault")], false);
        assert!(write_entry(&path, &ConfigFormat::Goose, &launch, false, true).is_err());
        assert!(remove_entry(&path, &ConfigFormat::Goose, false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn yaml_unsupported_source_preserving_edits_leave_the_config_untouched() {
        for original in [
            "extensions: [\n  {name: other, cmd: '/bin/other'}\n]\n",
            "shared: &items\n  - name: other\n    cmd: '/bin/other'\nextensions: *items\n",
        ] {
            let (_dir, path) = temp_yaml(original);
            let launch = launch(&[PathBuf::from("/vault")], false);
            for dry_run in [true, false] {
                assert!(write_entry(&path, &ConfigFormat::Goose, &launch, dry_run, false).is_err());
                assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
                assert!(!path.with_extension("yaml.bak").exists());
            }
        }
    }

    #[test]
    fn invalid_or_ambiguous_containers_are_never_overwritten() {
        for (format, text) in [
            (ConfigFormat::VSCode, r#"{"servers":["other"]}"#),
            (
                ConfigFormat::Standard,
                r#"{"mcpServers":{},"mcpServers":{}}"#,
            ),
            (
                ConfigFormat::Codex,
                "mcp_servers = {other = {command = 'custom'}}",
            ),
            (ConfigFormat::Codex, "[broken"),
            (ConfigFormat::Goose, "[broken"),
            (ConfigFormat::Goose, "extensions: {custom: xyz}"),
        ] {
            let (_dir, path) = temp_cfg(text);
            let wanted = launch(&[PathBuf::from("/vault")], true);
            assert_eq!(check_status(&path, &format), InstallStatus::Unparseable);
            for dry in [true, false] {
                assert!(write_entry(&path, &format, &wanted, dry, true).is_err());
                assert!(remove_entry(&path, &format, dry).is_err());
            }
            assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        }
    }

    #[test]
    fn disabled_connections_do_not_match_a_requested_install() {
        for format in [ConfigFormat::Codex, ConfigFormat::Goose] {
            let (_dir, path) = temp_cfg(empty_for(&format));
            let wanted = launch(&[PathBuf::from("/vault")], true);
            write_entry(&path, &format, &wanted, false, false).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            let disabled = if format == ConfigFormat::Codex {
                format!("{text}\nenabled = false\n")
            } else {
                text.replace("true", "false")
            };
            std::fs::write(&path, disabled).unwrap();
            assert!(matches!(
                write_entry(&path, &format, &wanted, true, false).unwrap(),
                WriteOutcome::AlreadyInstalled { differs: true }
            ));
        }
    }
}
