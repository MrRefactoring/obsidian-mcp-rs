pub(crate) mod binary;
pub mod clients;
mod writer;

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use console::style;
use dialoguer::{Confirm, Input, MultiSelect, theme::ColorfulTheme};

use crate::update;
use crate::vault::VaultManager;
use clap::ValueEnum as _;
use clients::{InstallTarget, all_targets, display_path, expand_tilde};
use writer::{
    InstallStatus, Launch, WriteOutcome, check_status, discard_backup, remove_entry, write_entry,
};

pub use clients::ClientKind;

pub fn read_client_launch(client: &ClientKind, global: bool) -> Result<(PathBuf, Vec<String>)> {
    let targets = resolve_targets(client, global);
    let [target] = targets.as_slice() else {
        bail!("Choose one configured MCP client and scope");
    };
    clients::validate_target(target)?;
    let launch = writer::read_launch(&target.config_path, &target.format).with_context(|| {
        format!(
            "Cannot read the Obsidian MCP connection in {}",
            target.config_path.display()
        )
    })?;
    let command = Path::new(&launch.command);
    let known = [binary::stable_path(), std::env::current_exe().ok()];
    anyhow::ensure!(
        command.is_absolute()
            && known
                .iter()
                .flatten()
                .any(|path| binary::is_same_file(command, path)),
        "The selected connection must run the installed Obsidian MCP binary directly"
    );
    Ok((target.config_path.clone(), launch.args))
}

// ── Public arg structs (used by clap in main.rs) ──────────────────────────────

#[derive(Debug, clap::Args)]
pub struct InstallArgs {
    /// Target client. Omit to run the interactive wizard.
    pub client: Option<ClientKind>,

    /// Vault path(s) to configure (required when client is specified)
    #[arg(value_name = "VAULT_PATH")]
    pub vaults: Vec<PathBuf>,

    /// Use global config (for claude-code: ~/.claude.json; for cursor: ~/.cursor/mcp.json)
    #[arg(long, short = 'g')]
    pub global: bool,

    /// Show what would change without writing any files
    #[arg(long)]
    pub dry_run: bool,

    /// Overwrite existing entry without prompting
    #[arg(long)]
    pub force: bool,

    /// Embed --no-edit in the generated config so the server starts in read-only mode
    #[arg(long)]
    pub no_edit: bool,

    #[doc = "Allow writes in VAULT=FOLDER. Repeat for more folders. Use VAULT=. for the vault root."]
    #[arg(long = "write-folder", value_name = "VAULT=FOLDER")]
    pub write_folders: Vec<String>,

    /// Do not let the installed server update itself.
    #[arg(long)]
    pub no_auto_update: bool,

    /// Let the installed server update itself, undoing an earlier --no-auto-update.
    #[arg(long, conflicts_with = "no_auto_update")]
    pub auto_update: bool,
}

#[derive(Debug, clap::Args)]
pub struct UninstallArgs {
    /// Target client. Omit for the wizard, or for cleanup alone with --remove-binary.
    pub client: Option<ClientKind>,

    /// Target the global configuration
    #[arg(long, short = 'g')]
    pub global: bool,

    /// Show what would change without writing any files
    #[arg(long)]
    pub dry_run: bool,

    /// Remove without a confirmation prompt
    #[arg(long)]
    pub force: bool,

    #[arg(
        long,
        help = "Also delete the shared server and update preference. Other projects may still need it. Without this flag both are kept, even with --force."
    )]
    pub remove_binary: bool,
}

// ── Public entry points ───────────────────────────────────────────────────────

fn legacy_path(target: &InstallTarget) -> Option<PathBuf> {
    if target.kind != ClientKind::OpenCode {
        return None;
    }
    let dir = if target.is_local {
        std::env::current_dir().ok()?
    } else {
        dirs::home_dir()?
    };
    Some(dir.join(".opencode.json"))
}

fn report_legacy(target: &InstallTarget) -> bool {
    let Some(path) = legacy_path(target) else {
        return false;
    };
    if matches!(
        check_status(&path, &target.format),
        InstallStatus::NotInstalled | InstallStatus::FileNotFound
    ) {
        return false;
    }
    eprintln!(
        "Legacy OpenCode file {} left untouched. Review permissions and reinstall explicitly in {}.",
        display_path(&path),
        display_path(&target.config_path)
    );
    true
}

fn validate_install(
    target: &InstallTarget,
    no_edit: bool,
    folders: &[String],
    force: bool,
) -> Result<()> {
    clients::validate_target(target)?;
    if report_legacy(target)
        && !no_edit
        && folders.is_empty()
        && !force
        && !matches!(
            check_status(&target.config_path, &target.format),
            InstallStatus::Installed { .. }
        )
    {
        bail!(
            "Choose --no-edit, --write-folder or explicitly allow unrestricted writes with --force."
        );
    }
    Ok(())
}

fn installation_guard(dry_run: bool) -> Result<Option<std::fs::File>> {
    if dry_run {
        return Ok(None);
    }
    Ok(Some(update::update_guard().context(
        "Cannot lock the shared server. Check your cache directory.",
    )?))
}

pub fn run_install(args: InstallArgs) -> Result<()> {
    match &args.client {
        None => interactive_install(
            args.dry_run,
            args.force,
            args.no_edit,
            &args.write_folders,
            args.consent(),
        ),
        Some(kind) => {
            if args.vaults.is_empty() {
                bail!(
                    "vault path(s) required when specifying a client\n\
                     Usage: obsidian-mcp-rs install {} /path/to/vault",
                    kind.to_possible_value().unwrap().get_name()
                );
            }
            let vaults = normalize_vaults(&args.vaults);
            check_vaults(&vaults)?;
            let targets = resolve_targets(kind, args.global);
            if targets.is_empty() {
                bail!("No config path found for this client on your system.");
            }
            let _guard = installation_guard(args.dry_run)?;
            let launch = prepare_launch(
                targets.iter(),
                args.force,
                &vaults,
                args.no_edit,
                &args.write_folders,
                args.dry_run,
                args.consent(),
            )?;
            let mut wrote_any = false;
            for target in &targets {
                wrote_any |= install_one(target, &launch, args.dry_run, args.force)?;
            }
            // Telling the user to restart when we changed nothing is how someone
            // re-running with --no-edit came away believing they were read-only.
            if wrote_any {
                println!();
                println!(
                    "{} Restart your AI client(s) for changes to take effect.",
                    style("→").cyan()
                );
            }
            Ok(())
        }
    }
}

pub fn run_uninstall(args: UninstallArgs) -> Result<()> {
    if args.remove_binary {
        eprintln!(
            "Warning: connections in other projects cannot be detected and may stop working. Check them before removing the shared binary."
        );
    }
    match &args.client {
        None if args.remove_binary => remove_binary_if_unused(args.dry_run, &[]),
        None => interactive_uninstall(args.dry_run, args.force),
        Some(kind) => {
            let targets = resolve_targets(kind, args.global);
            if targets.is_empty() {
                bail!("No config path found for this client on your system.");
            }
            for target in &targets {
                if !uninstall_one(target, args.dry_run, args.force)? {
                    return Ok(());
                }
            }
            if args.remove_binary {
                remove_binary_if_unused(args.dry_run, &targets)?;
            }
            Ok(())
        }
    }
}

/// Does this config entry launch the server `install` placed, or something else?
///
/// The distinction is the whole reason [`InstallStatus::Installed`] carries a
/// command: an entry written before 0.7.0 runs `npx`, and one left behind by a
/// build that has since moved names a file that is not there. Both are present
/// and neither is us.
///
/// When we cannot work out where the server would live, there are no grounds to
/// call anything stale — say nothing rather than cry wolf.
fn points_at_installed_server(command: Option<&str>) -> bool {
    let Some(stable) = binary::stable_path() else {
        return true;
    };
    command.is_some_and(|cmd| {
        Path::new(cmd) == stable || binary::is_same_file(Path::new(cmd), &stable)
    })
}

/// Delete the installed server once no client config still points at it.
///
/// Removing it while another client is still configured would leave that client
/// with a config naming a file that is not there — a broken server rather than
/// an uninstalled one. An entry that runs something else is not such a client:
/// it never referenced this copy, so keeping the copy for its sake preserves a
/// file nothing will ever launch.
fn remove_binary_if_unused(dry_run: bool, selected: &[InstallTarget]) -> Result<()> {
    let _guard = installation_guard(dry_run)?;
    let stable = binary::stable_path().context("Cannot locate shared server")?;
    let command = stable.to_string_lossy();
    for target in all_targets() {
        clients::validate_target(&target)?;
        for path in clients::cleanup_paths(&target)?
            .into_iter()
            .chain(legacy_path(&target))
        {
            if !path.try_exists()? {
                continue;
            }
            let removing = dry_run
                && selected
                    .iter()
                    .any(|t| t.config_path == path || binary::is_same_file(&t.config_path, &path));
            let status = check_status(&path, &target.format);
            let uses_server = match status {
                InstallStatus::Installed { command } => {
                    command.is_none() || points_at_installed_server(command.as_deref())
                }
                InstallStatus::Unparseable => bail!(
                    "Cannot check {}. Keeping the shared binary.",
                    display_path(&path)
                ),
                _ => false,
            };
            let mut text = std::fs::read_to_string(&path)?.replace("\\\\", "\\");
            if removing && uses_server {
                text = text.replacen(command.as_ref(), "", 1);
            }
            if (uses_server && !removing) || text.contains(command.as_ref()) {
                bail!(
                    "{} may still use the shared binary. Remove its connection first.",
                    display_path(&path)
                );
            }
        }
    }
    println!(
        "  {} the shared server and its auto-update preference",
        if dry_run { "Would remove" } else { "Removing" }
    );
    if dry_run {
        if let Some(path) = binary::stable_path().filter(|p| p.exists()) {
            println!(
                "  {} would remove the server at {}",
                style("~").yellow(),
                style(display_path(&path)).dim()
            );
        }
        return Ok(());
    }
    if let Some(path) = binary::stable_path() {
        update::discard_pending(&path)?;
    }
    let removed = binary::uninstall()?;
    update::set_consent(true)?;
    if let Some(removed) = removed {
        println!(
            "  {} removed the server at {}",
            style("✓").green(),
            style(display_path(&removed)).dim()
        );
    }
    Ok(())
}

/// What an entry's command identifies as, short enough for a status line:
/// `npx`, or the name of whatever binary it points at. The absolute path is
/// noise next to a config path that is already on the same row.
fn command_label(command: &str) -> String {
    Path::new(command)
        .file_name()
        .map_or_else(|| command.to_string(), |n| n.to_string_lossy().into_owned())
}

fn configured_access(target: &InstallTarget) -> String {
    let scope = if target.is_local { "project" } else { "user" };
    let launch = match writer::read_launch(&target.config_path, &target.format) {
        Ok(launch) => launch,
        Err(error) => return format!("{scope}, access unknown — {error}"),
    };
    let mut args = launch.args.as_slice();
    let mut access = "read/write";
    if let [flag, rest @ ..] = args
        && flag == "--no-edit"
    {
        args = rest;
        access = "read-only";
    }
    while let [flag, rule, rest @ ..] = args
        && flag == "--write-folder"
        && rule.contains('=')
        && access != "read-only"
    {
        args = rest;
        access = "folder-limited writes";
    }
    if args.is_empty() || args.iter().any(|arg| !Path::new(arg).is_absolute()) {
        access = "access unknown — check server arguments";
    }
    format!("{scope}, {access}")
}

pub fn run_list() -> Result<()> {
    let targets = all_targets();
    println!();
    println!("{}", style("Installation status:").bold());
    println!();

    let name_w = targets.iter().map(|t| t.name.len()).max().unwrap_or(20);

    for t in &targets {
        report_legacy(t);
        if let Err(error) = clients::validate_target(t) {
            println!("  ! {} — {error}", t.name);
            continue;
        }
        let status = check_status(&t.config_path, &t.format);
        let (icon, label, path_hint) = match (&status, t.is_local) {
            (InstallStatus::Installed { command }, _)
                if points_at_installed_server(command.as_deref()) =>
            {
                (
                    style("✓").green().bold().to_string(),
                    style("configured").green().to_string(),
                    format!(
                        "{} ({})",
                        display_path(&t.config_path),
                        configured_access(t)
                    ),
                )
            }
            // The key is there, so `install` leaves it alone unless it is given
            // --force, and it says so in one line the rest of that run buries.
            // This row is the only standing account of a config that is present
            // and does not work.
            (InstallStatus::Installed { command }, _) => (
                style("!").yellow().bold().to_string(),
                style("outdated ").yellow().to_string(),
                format!(
                    "{} — {}; review the entry before `install --force`",
                    display_path(&t.config_path),
                    match command.as_deref() {
                        Some(cmd) =>
                            format!("runs `{}`, not the installed server", command_label(cmd)),
                        None => "entry names no command at all".to_string(),
                    }
                ),
            ),
            (InstallStatus::NotInstalled, _) => (
                style("✗").yellow().to_string(),
                style("not set  ").yellow().to_string(),
                display_path(&t.config_path),
            ),
            (InstallStatus::FileNotFound, true) => (
                style("○").dim().to_string(),
                style("no file  ").dim().to_string(),
                display_path(&t.config_path),
            ),
            (InstallStatus::FileNotFound, false) => (
                style("○").dim().to_string(),
                style("not found").dim().to_string(),
                String::new(),
            ),
            // Saying "not set" here sent the user to `install`, which then failed
            // on the very parse error we had just swallowed. Name the problem.
            (InstallStatus::Unparseable, _) => (
                style("!").red().bold().to_string(),
                style("unreadable").red().to_string(),
                format!("{} — cannot parse this file", display_path(&t.config_path)),
            ),
        };
        println!(
            "  {} {:<width$}  {}  {}",
            icon,
            t.name,
            label,
            style(path_hint).dim(),
            width = name_w
        );
    }
    println!();
    println!(
        "Configuration only. Check client approval and connection, refresh tools, then call list_vaults and read_note on a test note."
    );
    report_installed_binary();
    Ok(())
}

/// Show where the server itself lives, whether it keeps itself current, and
/// where it stands against the package and the last release we saw.
///
/// Auto-update inverted the question this used to answer. The copy could only
/// ever lag the package, so "run `install` again" was the only advice worth
/// giving; now the copy can be *ahead*, and telling someone to re-run `install`
/// from an older package would quietly downgrade the server they are running.
fn report_installed_binary() {
    let Some(path) = binary::stable_path() else {
        return;
    };
    if !path.exists() {
        println!(
            "  {} {}",
            style("server:").bold(),
            style("not installed yet — run `npx obsidian-mcp-rs install`").dim()
        );
        println!();
        return;
    }

    let reported = binary::installed_version();
    println!(
        "  {} {}  {}",
        style("server:").bold(),
        style(display_path(&path)).cyan(),
        match reported.as_deref() {
            Some(v) => style(format!("v{v}")).dim().to_string(),
            None => style("(version unknown)").dim().to_string(),
        }
    );
    println!(
        "  {} {}",
        style("auto-update:").bold(),
        if update::auto_update_enabled() {
            style("on").green().to_string()
        } else {
            style("off — `install --auto-update` turns it back on")
                .yellow()
                .to_string()
        }
    );

    if let Some(installed) = reported.as_deref().and_then(update::Version::parse) {
        if update::predates_self_update(installed) {
            println!(
                "  {} this copy predates self-update ({}) — run `install` once to pick it up",
                style("!").yellow().bold(),
                update::SELF_UPDATING_SINCE
            );
        }
        report_drift(installed, &path);
    }
    println!();
}

fn report_drift(installed: update::Version, path: &std::path::Path) {
    let package = update::Version::current();
    match installed.cmp(&package) {
        Ordering::Less => println!(
            "  {} the copy is v{installed}, this package is v{package} — run `install` again to update it",
            style("!").yellow().bold()
        ),
        Ordering::Greater => println!(
            "  {} the copy is v{installed}, ahead of this package (v{package}) — it updated itself",
            style("→").cyan()
        ),
        Ordering::Equal => {}
    }

    if let Some(latest) = update::last_seen_release()
        && latest != installed
    {
        println!(
            "  {} latest release seen: v{latest} — {} takes it now",
            style("→").cyan(),
            style(format!("`{} update`", display_path(path))).cyan()
        );
    }
}

// ── Interactive install wizard ────────────────────────────────────────────────

fn interactive_install(
    dry_run: bool,
    force: bool,
    no_edit: bool,
    write_folders: &[String],
    consent: Consent,
) -> Result<()> {
    if !console::user_attended() {
        bail!(
            "Interactive mode requires a TTY.\n\
             Usage: obsidian-mcp-rs install <client> /path/to/vault"
        );
    }

    let theme = ColorfulTheme::default();
    let targets = all_targets();

    // 1. Print detection summary (global targets only)
    println!();
    println!("{}", style("Scanning for AI clients…").bold());
    println!();
    for t in targets.iter().filter(|t| !t.is_local) {
        let (icon, note) = if t.detected {
            (
                style("✓").green().bold().to_string(),
                display_path(&t.config_path),
            )
        } else {
            (style("✗").dim().to_string(), "not found".to_string())
        };
        println!("  {} {:<36}  {}", icon, t.name, style(note).dim());
    }
    println!();

    // 2. Multi-select — pre-select detected global targets
    let labels: Vec<String> = targets.iter().map(|t| t.label()).collect();
    let defaults: Vec<bool> = targets.iter().map(|t| t.detected && !t.is_local).collect();

    let chosen = MultiSelect::with_theme(&theme)
        .with_prompt("Select where to install obsidian-mcp-rs")
        .items(&labels)
        .defaults(&defaults)
        .interact()?;

    if chosen.is_empty() {
        println!("{} Nothing selected — exiting.", style("!").yellow());
        return Ok(());
    }

    // 3. Collect vault paths
    println!();
    println!("{}", style("Vault paths").bold());
    println!("Enter the path(s) to your Obsidian vault(s). Leave blank to finish.");
    println!();

    let mut raw: Vec<PathBuf> = vec![];
    loop {
        let prompt = if raw.is_empty() {
            "Vault path".to_string()
        } else {
            "Another vault path (empty to finish)".to_string()
        };

        let input: String = Input::with_theme(&theme)
            .with_prompt(&prompt)
            .allow_empty(true)
            .interact_text()?;

        let s = input.trim();
        if s.is_empty() {
            if raw.is_empty() {
                println!(
                    "{} At least one vault path is required.",
                    style("Error:").red()
                );
                continue;
            }
            break;
        }

        let path = expand_tilde(s);
        // "will be configured anyway" was the old behaviour, and it is how a typo
        // became a vault that is permanently, silently empty. We are still at a
        // prompt — just ask again.
        if !path.exists() {
            println!(
                "  {} No such directory: {} — check for typos and try again.",
                style("✗").red(),
                path.display()
            );
            continue;
        }
        if !path.join(".obsidian").is_dir() {
            println!(
                "  {} {} has no .obsidian/ folder — that is not a vault root. Using it anyway.",
                style("!").yellow(),
                path.display()
            );
        }
        println!("  {} {}", style("→").dim(), path.display());
        raw.push(path);
    }

    let vaults = normalize_vaults(&raw);

    // 4. Install
    println!();
    if dry_run {
        println!(
            "{}",
            style("Dry run — no files will be written.").yellow().bold()
        );
        println!();
    }

    let _guard = installation_guard(dry_run)?;
    let launch = prepare_launch(
        chosen.iter().map(|&i| &targets[i]),
        force,
        &vaults,
        no_edit,
        write_folders,
        dry_run,
        consent,
    )?;
    let mut wrote_any = false;
    for &i in &chosen {
        if install_one(&targets[i], &launch, dry_run, force)? {
            wrote_any = true;
        }
    }

    if wrote_any {
        println!();
        println!(
            "{} Restart your AI client(s) for changes to take effect.",
            style("→").cyan()
        );
    }
    Ok(())
}

// ── Interactive uninstall wizard ──────────────────────────────────────────────

fn interactive_uninstall(dry_run: bool, force: bool) -> Result<()> {
    if !console::user_attended() {
        bail!(
            "Interactive mode requires a TTY.\n\
             Usage: obsidian-mcp-rs uninstall <client>"
        );
    }

    let installed: Vec<InstallTarget> = all_targets()
        .into_iter()
        // Deliberately every entry, not only the ones pointing at our copy: a
        // stale `npx` entry is exactly what someone running `uninstall` wants
        // gone, and refusing to list it would leave it unreachable.
        .filter(|t| {
            matches!(
                check_status(&t.config_path, &t.format),
                InstallStatus::Installed { .. }
            )
        })
        .collect();

    if installed.is_empty() {
        println!();
        println!(
            "{} obsidian-mcp-rs is not installed in any detected client config.",
            style("✓").green()
        );
        return Ok(());
    }

    println!();
    let labels: Vec<String> = installed
        .iter()
        .map(|t| format!("{} ({})", t.name, display_path(&t.config_path)))
        .collect();

    let chosen = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("Select configs to remove obsidian-mcp-rs from")
        .items(&labels)
        .interact()?;

    if chosen.is_empty() {
        println!("{} Nothing selected — exiting.", style("!").yellow());
        return Ok(());
    }

    for &i in &chosen {
        uninstall_one(&installed[i], dry_run, force)?;
    }

    Ok(())
}

// ── Per-target helpers ────────────────────────────────────────────────────────

/// What this `install` run should do about auto-update.
///
/// `Keep` is the default for a non-interactive run, and it is load-bearing:
/// configuring a second client would otherwise silently switch auto-update back
/// on for someone who had turned it off, because that run carries no flag
/// saying anything about it. Saying nothing has to mean changing nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Consent {
    On,
    Off,
    Keep,
    Ask,
}

impl InstallArgs {
    fn consent(&self) -> Consent {
        match (self.auto_update, self.no_auto_update, self.client.is_some()) {
            (true, _, _) => Consent::On,
            (_, true, _) => Consent::Off,
            (_, _, true) => Consent::Keep,
            _ => Consent::Ask,
        }
    }
}

fn settle_consent(choice: Consent) -> Result<bool> {
    let enabled = match choice {
        Consent::On => true,
        Consent::Off => false,
        Consent::Keep => return Ok(update::auto_update_enabled()),
        Consent::Ask => Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt("Let the server keep itself up to date? (checks GitHub once a day)")
            .default(update::auto_update_enabled())
            .interact()?,
    };
    update::set_consent(enabled)?;
    Ok(enabled)
}

/// Place the binary, and describe how a config should invoke it.
///
/// Configs get an absolute path to a copy this installer owns, never `npx`.
/// That is what removes the npm process chain, survives package updates without
/// the config going stale, and makes the server a direct child of the client so
/// it notices when the client dies. See `binary`.
///
/// A dry run copies nothing but still reports the path a real run would write,
/// because a preview that shows something other than what would happen is worse
/// than no preview.
fn prepare_launch<'a>(
    targets: impl Iterator<Item = &'a InstallTarget>,
    force: bool,
    vaults: &[PathBuf],
    no_edit: bool,
    write_folders: &[String],
    dry_run: bool,
    consent: Consent,
) -> Result<Launch> {
    let pinned_rules = VaultManager::new(vaults.to_vec())
        .with_write_folders(write_folders)?
        .pinned_write_folder_rules(write_folders)?;
    let binary_path = binary::stable_path()
        .context("no per-user data directory on this system to install the server into")?;
    let vault_strings: Vec<String> = vaults
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let launch = Launch::new(&binary_path, &vault_strings, no_edit, &pinned_rules);
    for target in targets {
        validate_install(target, no_edit, write_folders, force)?;
        checked_write(target, &launch, true, force)?;
    }
    if !dry_run {
        update::discard_pending(&binary_path)?;
        let installed = binary::install()?;
        binary::ensure_installed(&installed)?;
        println!(
            "  {} server installed at {}",
            style("✓").green(),
            style(display_path(&installed)).cyan()
        );
        if settle_consent(consent)? {
            println!(
                "  {} it will replace itself with new releases, {}",
                style("✓").green(),
                style("48h after each one ships").dim()
            );
        } else {
            println!(
                "  {} it will not update itself; run {} when you want a new release",
                style("○").dim(),
                style("`obsidian-mcp-rs update`").cyan()
            );
        }
    }
    Ok(launch)
}

fn checked_write(
    target: &InstallTarget,
    launch: &Launch,
    dry_run: bool,
    force: bool,
) -> Result<WriteOutcome> {
    let outcome = write_entry(&target.config_path, &target.format, launch, dry_run, force)?;
    if matches!(outcome, WriteOutcome::AlreadyInstalled { differs: true }) {
        // The dangerous case, and the reason this branch exists: someone who
        // gave the AI write access, thought better of it, and re-ran with
        // --no-edit used to be told "already installed" and "restart your
        // client" — and walked away believing they were read-only.
        bail!(
            "{} has different settings in {}. Review the existing permissions and use --force to replace the entry.",
            target.name,
            display_path(&target.config_path)
        );
    }
    Ok(outcome)
}

/// Returns true if a file was actually written.
fn install_one(
    target: &InstallTarget,
    launch: &Launch,
    dry_run: bool,
    force: bool,
) -> Result<bool> {
    let pd = display_path(&target.config_path);
    match checked_write(target, launch, dry_run, force)? {
        WriteOutcome::AlreadyInstalled { .. } => {
            println!(
                "  {} {}  {}",
                style("○").dim(),
                target.name,
                style(format!("already installed in {pd} — nothing to do")).dim()
            );
            Ok(false)
        }
        WriteOutcome::DryRun { would_create } => {
            let verb = if would_create {
                "would create"
            } else {
                "would update"
            };
            println!(
                "  {} {}  {} {}",
                style("~").yellow(),
                target.name,
                style(verb).yellow(),
                style(&pd).dim()
            );
            Ok(false)
        }
        WriteOutcome::Written { created, backup } => {
            let verb = if created { "created" } else { "updated" };
            println!(
                "  {} {}  {} {}",
                style("✓").green().bold(),
                target.name,
                style(verb).green(),
                style(&pd).dim()
            );
            // We just edited a file the user wrote. Saying where the original
            // went is the cheapest trust we can buy — and it was being made all
            // along, in silence.
            if let Some(bak) = backup {
                println!(
                    "      {}",
                    style(format!("previous config saved to {}", display_path(&bak))).dim()
                );
            }
            Ok(true)
        }
    }
}

fn uninstall_one(target: &InstallTarget, dry_run: bool, force: bool) -> Result<bool> {
    let pd = display_path(&target.config_path);

    clients::validate_target(target)?;
    if !force && !dry_run && console::user_attended() {
        let ok = Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt(format!(
                "Remove obsidian-mcp-rs from {} ({})?",
                target.name, pd
            ))
            .default(false)
            .interact()?;
        if !ok {
            println!("  {} {} — skipped", style("○").dim(), target.name);
            return Ok(false);
        }
    }

    match remove_entry(&target.config_path, &target.format, dry_run)? {
        true if dry_run => println!(
            "  {} {}  {} {}",
            style("~").yellow(),
            target.name,
            style("would remove").yellow(),
            style(&pd).dim()
        ),
        true => {
            println!(
                "  {} {}  {} {}",
                style("✓").green().bold(),
                target.name,
                style("removed").green(),
                style(&pd).dim()
            );
            // Our entry is gone, so the backup we took before writing it is of no
            // further use — and in `.cursor/` or `.vscode/` it is a file sitting
            // in the user's git repo. Uninstall should leave nothing behind.
            if let Some(bak) = discard_backup(&target.config_path) {
                println!(
                    "      {}",
                    style(format!("removed backup {}", display_path(&bak))).dim()
                );
            }
        }
        false => println!(
            "  {} {}  {} {}",
            style("○").dim(),
            target.name,
            style("not installed").dim(),
            style(&pd).dim()
        ),
    }

    Ok(true)
}

// ── Utilities ─────────────────────────────────────────────────────────────────

fn resolve_targets(kind: &ClientKind, global: bool) -> Vec<InstallTarget> {
    all_targets()
        .into_iter()
        .filter(|t| {
            if &t.kind != kind {
                return false;
            }
            match kind {
                // Global-only clients — --global flag has no effect
                ClientKind::Claude
                | ClientKind::OpenClaw
                | ClientKind::Windsurf
                | ClientKind::Antigravity
                | ClientKind::Cline
                | ClientKind::LmStudio
                | ClientKind::Goose => true,
                // local by default; --global selects the global config
                ClientKind::ClaudeCode
                | ClientKind::Cursor
                | ClientKind::VSCode
                | ClientKind::Gemini
                | ClientKind::Kiro
                | ClientKind::Factory
                | ClientKind::Amp
                | ClientKind::OpenCode
                | ClientKind::Codex => {
                    if global {
                        !t.is_local
                    } else {
                        t.is_local
                    }
                }
            }
        })
        .collect()
}

fn normalize_vaults(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .map(|p| {
            let expanded = expand_tilde(&p.to_string_lossy());
            std::fs::canonicalize(&expanded).unwrap_or(expanded)
        })
        .collect()
}

/// Refuse to write a config pointing at a directory that isn't there, and say so
/// if it doesn't look like an Obsidian vault.
///
/// This is where the mistake is actually made, and — crucially — the only place
/// the user is still looking at a terminal. Once the path is in the config, the
/// server starts fine, every search returns nothing, and the assistant cheerfully
/// reports "I looked through your vault and found nothing there".
fn check_vaults(paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        if !path.exists() {
            bail!(
                "{} does not exist.\n\
                 Check the path for typos — a config pointing at a directory that isn't there\n\
                 produces a server that starts happily and finds nothing in it.",
                path.display()
            );
        }
        if !path.is_dir() {
            bail!(
                "{} is a file, not a directory. Point this at the vault folder itself.",
                path.display()
            );
        }
        if !path.join(".obsidian").is_dir() {
            // Not fatal: pointing at one folder *inside* a vault is a legitimate
            // way to narrow what the assistant can reach.
            println!(
                "  {} {}",
                style("!").yellow().bold(),
                style(format!(
                    "{} has no .obsidian/ folder, so it is not an Obsidian vault root.\n      \
                     Continuing — but if you meant the vault itself, check the path.",
                    path.display()
                ))
                .yellow()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The `Launch` a test would get from a real install, with a fixed binary
    /// path so assertions do not depend on where this machine keeps user data.
    fn launch(vaults: &[PathBuf], no_edit: bool) -> Launch {
        let strings: Vec<String> = vaults
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        Launch::new(
            std::path::Path::new("/opt/obsidian-mcp-rs/bin/obsidian-mcp-rs"),
            &strings,
            no_edit,
            &[],
        )
    }

    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    // ── points_at_installed_server ────────────────────────────────────────────

    #[test]
    fn the_installed_server_is_recognised_as_itself() {
        let Some(stable) = binary::stable_path() else {
            return;
        };
        assert!(points_at_installed_server(Some(&stable.to_string_lossy())));
    }

    /// Every one of these was reported as a plain "installed" before the status
    /// carried a command: an npx entry from before 0.7.0, a hardcoded path into
    /// the npx cache, a stale development build, and an entry with no command.
    #[test]
    fn an_entry_running_anything_else_is_not_the_installed_server() {
        if binary::stable_path().is_none() {
            return;
        }
        for command in [
            Some("npx"),
            Some("/Users/x/.nvm/versions/node/v24.13.1/bin/npx"),
            Some("/Users/x/repos/obsidian-vault-mcp/target/release/obsidian-vault-mcp"),
            None,
        ] {
            assert!(
                !points_at_installed_server(command),
                "{command:?} should not pass as the installed server"
            );
        }
    }

    /// Without a data directory there is no path to compare against, and a row
    /// reading "outdated" for every client would be worse than one that stays
    /// quiet.
    #[test]
    fn nothing_is_called_stale_when_the_server_has_no_home() {
        assert!(points_at_installed_server(Some("npx")) == binary::stable_path().is_none());
    }

    #[test]
    fn a_command_is_labelled_by_its_binary_not_its_path() {
        assert_eq!(command_label("npx"), "npx");
        assert_eq!(
            command_label("/Users/x/.nvm/versions/node/v24.13.1/bin/npx"),
            "npx"
        );
        assert_eq!(command_label(""), "");
    }

    // ── resolve_targets ───────────────────────────────────────────────────────

    #[test]
    fn resolve_targets_claude_always_global() {
        let targets = resolve_targets(&ClientKind::Claude, false);
        assert!(!targets.is_empty());
        assert!(targets.iter().all(|t| t.kind == ClientKind::Claude));
    }

    #[test]
    fn resolve_targets_claude_global_flag_same() {
        // Claude has no local variant, --global makes no difference
        let without = resolve_targets(&ClientKind::Claude, false);
        let with_global = resolve_targets(&ClientKind::Claude, true);
        assert_eq!(without.len(), with_global.len());
    }

    #[test]
    fn resolve_targets_claude_code_default_is_local() {
        let targets = resolve_targets(&ClientKind::ClaudeCode, false);
        assert!(targets.iter().all(|t| t.is_local));
    }

    #[test]
    fn resolve_targets_claude_code_global_is_not_local() {
        let targets = resolve_targets(&ClientKind::ClaudeCode, true);
        assert!(targets.iter().all(|t| !t.is_local));
    }

    #[test]
    fn resolve_targets_cursor_default_is_local() {
        let targets = resolve_targets(&ClientKind::Cursor, false);
        assert!(targets.iter().all(|t| t.is_local));
    }

    #[test]
    fn resolve_targets_cursor_global_is_not_local() {
        let targets = resolve_targets(&ClientKind::Cursor, true);
        assert!(targets.iter().all(|t| !t.is_local));
    }

    #[test]
    fn resolve_targets_openclaw_always_global() {
        let t_false = resolve_targets(&ClientKind::OpenClaw, false);
        let t_true = resolve_targets(&ClientKind::OpenClaw, true);
        assert_eq!(t_false.len(), t_true.len());
    }

    // ── normalize_vaults ──────────────────────────────────────────────────────

    #[test]
    fn normalize_vaults_expands_existing_path() {
        let dir = TempDir::new().unwrap();
        let paths = vec![dir.path().to_path_buf()];
        let normalized = normalize_vaults(&paths);
        // An existing path gets canonicalized (resolves symlinks etc)
        assert_eq!(normalized.len(), 1);
        assert!(normalized[0].is_absolute());
    }

    #[test]
    fn normalize_vaults_keeps_nonexistent_path() {
        // Use a per-OS absolute path: `/…` is absolute on Unix, `C:\…` on Windows.
        #[cfg(unix)]
        let input = "/nonexistent/path/vault";
        #[cfg(not(unix))]
        let input = r"C:\nonexistent\path\vault";
        let paths = vec![PathBuf::from(input)];
        let normalized = normalize_vaults(&paths);
        assert_eq!(normalized.len(), 1);
        assert!(normalized[0].is_absolute());
    }

    // ── run_list ──────────────────────────────────────────────────────────────

    #[test]
    fn run_list_succeeds() {
        // Just ensure it doesn't panic — output goes to stdout
        assert!(run_list().is_ok());
    }

    // ── run_install direct mode ────────────────────────────────────────────────

    #[test]
    fn run_install_requires_vaults_when_client_specified() {
        let args = InstallArgs {
            client: Some(ClientKind::Claude),
            vaults: vec![],
            global: false,
            dry_run: false,
            force: false,
            no_edit: false,
            write_folders: Vec::new(),
            no_auto_update: false,
            auto_update: false,
        };
        assert!(run_install(args).is_err());
    }

    #[test]
    fn run_install_direct_dry_run() {
        let dir = TempDir::new().unwrap();
        let args = InstallArgs {
            client: Some(ClientKind::ClaudeCode),
            vaults: vec![dir.path().to_path_buf()],
            global: false,
            dry_run: true,
            force: false,
            no_edit: false,
            write_folders: Vec::new(),
            no_auto_update: false,
            auto_update: false,
        };
        // Dry run: succeeds without writing
        assert!(run_install(args).is_ok());
    }

    // ── run_uninstall direct mode ──────────────────────────────────────────────

    #[test]
    fn run_uninstall_direct_missing_client_ok() {
        let args = UninstallArgs {
            remove_binary: false,
            client: Some(ClientKind::ClaudeCode),
            global: false,
            dry_run: true,
            force: true,
        };
        assert!(run_uninstall(args).is_ok());
    }

    // ── interactive mode without TTY ──────────────────────────────────────────

    #[test]
    fn run_install_interactive_no_tty_returns_err() {
        let args = InstallArgs {
            client: None, // triggers interactive
            vaults: vec![],
            global: false,
            dry_run: false,
            force: false,
            no_edit: false,
            write_folders: Vec::new(),
            no_auto_update: false,
            auto_update: false,
        };
        // No TTY in test environment → bail immediately
        let result = run_install(args);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("TTY"));
    }

    #[test]
    fn run_uninstall_interactive_no_tty_returns_err() {
        let args = UninstallArgs {
            remove_binary: false,
            client: None,
            global: false,
            dry_run: false,
            force: false,
        };
        let result = run_uninstall(args);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("TTY"));
    }

    // ── install_one / uninstall_one direct ────────────────────────────────────

    #[test]
    fn install_one_written_creates_file() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("cursor_mcp.json");
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test Cursor".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        let vaults = normalize_vaults(&[dir.path().to_path_buf()]);
        let wrote = install_one(&target, &launch(&vaults, false), false, false).unwrap();
        assert!(wrote);
        assert!(config.exists());
    }

    #[test]
    fn install_one_already_installed_returns_false() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("conf.json");
        let vaults = normalize_vaults(&[dir.path().to_path_buf()]);
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        install_one(&target, &launch(&vaults, false), false, false).unwrap();
        let wrote = install_one(&target, &launch(&vaults, false), false, false).unwrap(); // already installed
        assert!(!wrote);
    }

    #[test]
    fn install_one_dry_run_returns_false() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("conf.json");
        let vaults = normalize_vaults(&[dir.path().to_path_buf()]);
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        let wrote = install_one(&target, &launch(&vaults, false), true, false).unwrap();
        assert!(!wrote);
        assert!(!config.exists()); // dry_run → no file written
    }

    #[test]
    fn preflight_checks_later_selections_before_writing_any_target() {
        let dir = TempDir::new().unwrap();
        let first = InstallTarget {
            kind: ClientKind::Cursor,
            name: "First".into(),
            config_path: dir.path().join("first.json"),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        let second = InstallTarget {
            config_path: dir.path().join("second.json"),
            ..first.clone()
        };
        let original = r#"{"mcpServers":{"obsidian":{"command":"custom"}}}"#;
        std::fs::write(&second.config_path, original).unwrap();
        let result = prepare_launch(
            [&first, &second].into_iter(),
            false,
            &[dir.path().to_path_buf()],
            true,
            &[],
            true,
            Consent::Keep,
        );
        assert!(result.is_err_and(|e| e.to_string().contains("--force")));
        assert!(!first.config_path.exists());
        assert_eq!(
            std::fs::read_to_string(second.config_path).unwrap(),
            original
        );
    }

    #[test]
    fn install_one_written_updates_existing() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("conf.json");
        std::fs::write(&config, "{}").unwrap();
        let vaults = normalize_vaults(&[dir.path().to_path_buf()]);
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        let wrote = install_one(&target, &launch(&vaults, false), false, false).unwrap();
        assert!(wrote);
    }

    #[test]
    fn uninstall_one_removes_entry() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("conf.json");
        std::fs::write(
            &config,
            r#"{"mcpServers":{"obsidian":{"command":"npx","args":[]}}}"#,
        )
        .unwrap();
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        // force=true to skip Confirm prompt in test
        uninstall_one(&target, false, true).unwrap();
        let val: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert!(val["mcpServers"]["obsidian"].is_null());
    }

    #[test]
    fn uninstall_one_not_installed_is_ok() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("conf.json");
        std::fs::write(&config, r#"{"mcpServers":{}}"#).unwrap();
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        assert!(uninstall_one(&target, false, true).is_ok());
    }

    #[test]
    fn uninstall_one_dry_run() {
        let dir = TempDir::new().unwrap();
        let config = dir.path().join("conf.json");
        let orig = r#"{"mcpServers":{"obsidian":{}}}"#;
        std::fs::write(&config, orig).unwrap();
        let target = clients::InstallTarget {
            kind: ClientKind::Cursor,
            name: "Test".into(),
            config_path: config.clone(),
            format: clients::ConfigFormat::Standard,
            detected: true,
            is_local: true,
        };
        uninstall_one(&target, true, true).unwrap();
        // file unchanged
        assert_eq!(std::fs::read_to_string(&config).unwrap(), orig);
    }
}
