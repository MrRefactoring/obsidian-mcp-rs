mod consent;
mod source;
mod state;
mod target;
mod version;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, TimeDelta, Utc};
use console::style;
use sha2::{Digest, Sha256};

use crate::install::binary;
use crate::vault::lock;

pub(crate) use consent::{is_enabled as auto_update_enabled, set as set_consent};
pub(crate) use source::{Release, Source};
pub use target::asset_name;
pub(crate) use version::Version;

pub(crate) const SOAK: TimeDelta = match TimeDelta::try_hours(48) {
    Some(d) => d,
    None => panic!("48 hours is a valid duration"),
};

#[derive(Debug, clap::Args)]
pub struct UpdateArgs {
    /// Report what an update would do, without changing anything.
    #[arg(long, default_value_t = false)]
    pub check: bool,

    /// Take a release that is still inside the 48-hour hold.
    #[arg(long, default_value_t = false, conflicts_with = "check")]
    pub force: bool,
}

/// Whether this build is interchangeable with what the releases ship.
///
/// The published binaries are built with default features, so a build that
/// carries more than that would *lose* capability by being replaced with one.
/// `--http` is the whole of the difference today: the feature is off by
/// default, `release.yml` never enables it, and the only way to have it is to
/// have built it yourself — at which point replacing that binary with a release
/// one silently turns `--http` into "this build has no HTTP transport".
fn matches_published_builds() -> bool {
    !cfg!(feature = "http")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    UpToDate,
    Unreadable {
        tag: String,
    },
    Soaking {
        to: Version,
        ready_at: DateTime<Utc>,
    },
    Take {
        to: Version,
    },
}

fn forced(decision: Decision, force: bool) -> Decision {
    match decision {
        Decision::Soaking { to, .. } if force => Decision::Take { to },
        other => other,
    }
}

pub(crate) fn decide(current: Version, release: &Release, now: DateTime<Utc>) -> Decision {
    let Some(to) = Version::parse(&release.tag) else {
        return Decision::Unreadable {
            tag: release.tag.clone(),
        };
    };
    if to == current {
        return Decision::UpToDate;
    }
    let ready_at = release.published_at + SOAK;
    if now < ready_at {
        return Decision::Soaking { to, ready_at };
    }
    Decision::Take { to }
}

/// The first release whose binary can update itself. Anything older has to be
/// replaced by hand once, because the copy doing the replacing is the one that
/// does not know how.
pub(crate) const SELF_UPDATING_SINCE: &str = "0.8.0";

pub(crate) fn predates_self_update(installed: Version) -> bool {
    Version::parse(SELF_UPDATING_SINCE).is_some_and(|first| installed < first)
}

pub(crate) fn last_seen_release() -> Option<Version> {
    state::read()?.latest
}

pub fn announce_installation() {
    match installed_copy() {
        Ok(path) => tracing::debug!(
            path = %path.display(),
            auto_update = consent::is_enabled(),
            "this server is the installed copy"
        ),
        Err(_) => tracing::info!(
            "this server was not placed by `install`, so it will not update itself — \
             run `obsidian-mcp-rs install` to manage it from here"
        ),
    }
}

pub fn watch_for_updates() {
    std::thread::spawn(|| match check_and_apply() {
        Ok(Some(to)) => tracing::info!(
            %to,
            "replaced the installed server; the next client launch will use it"
        ),
        Ok(None) => {}
        Err(e) => tracing::debug!(error = %e, "update check did not finish"),
    });
}

fn check_and_apply() -> Result<Option<Version>> {
    if !consent::is_enabled() || !matches_published_builds() {
        return Ok(None);
    }
    let Ok(dest) = installed_copy() else {
        return Ok(None);
    };
    if target::asset_name().is_none() {
        return Ok(None);
    }

    // A staged release is already downloaded, checksummed and smoke-tested, so
    // there is nothing here to do but wait for a restart.
    //
    // It survives one only when `install_pending` could not place it — on
    // Windows, another live server holding the executable. This check decides
    // against `Version::current()`, which is still the old binary in that case,
    // so without this the next launch past the daily stamp would fetch and
    // verify the same bytes again to reach the same staged file.
    if pending_path(&dest).exists() {
        return Ok(None);
    }

    let now = Utc::now();
    if !state::due(state::read().as_ref(), now) {
        return Ok(None);
    }

    // The stamp goes down before the request, not after: duplicate servers
    // launched together would otherwise all read the old stamp during the
    // round-trip and each hit the network, which is what the once-a-day
    // promise exists to prevent.
    state::record(state::read().and_then(|c| c.latest));
    let source = Source::from_env();
    let release = source.latest()?;
    state::record(Version::parse(&release.tag));

    match decide(Version::current(), &release, now) {
        Decision::Take { to } => {
            apply(&source, &release, to, &dest, Swap::AtNextStart)?;
            Ok(Some(to))
        }
        _ => Ok(None),
    }
}

/// When the running binary may be replaced.
///
/// A background update happens while the server is answering a client, and on
/// Windows `self_replace` renames the executable aside, copies the new one in
/// and renames it back. `parent::watch_parent` calls `std::process::exit(0)`
/// the moment the client dies, which cannot be caught and does not let the
/// thread finish — land in that window and the path every client config names
/// is simply empty, with nothing left to retry from. So the background path
/// leaves a verified file for the next start, where nothing is being served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Swap {
    Now,
    AtNextStart,
}

/// Put a release staged by an earlier run into place, at startup.
///
/// This narrows the window `Swap::AtNextStart` exists for rather than closing
/// it: `parent::watch_parent` is already armed by the time this runs, so a
/// client that dies during the rename still lands in it. The difference is the
/// size — milliseconds before the handshake, instead of any moment in a session
/// that can last hours.
pub fn install_pending() {
    let Ok(dest) = installed_copy() else {
        return;
    };
    let pending = pending_path(&dest);
    if !pending.exists() {
        return;
    }
    let Some(_guard) = update_guard() else { return };
    if !consent::is_enabled() || !matches_published_builds() {
        let _ = discard_pending(&dest);
        return;
    }
    let valid = std::fs::read_to_string(pending_checksum(&dest)).is_ok_and(|expected| {
        std::fs::read(&pending).is_ok_and(|bytes| sha256_hex(&bytes) == expected)
    });
    if !valid {
        let _ = discard_pending(&dest);
        return;
    }
    match self_replace::self_replace(&pending) {
        Ok(()) => tracing::info!("installed the release staged by an earlier run"),
        Err(e) => tracing::debug!(error = %e, "could not install the staged release"),
    }
    let _ = discard_pending(&dest);
}

pub fn run(args: UpdateArgs) -> Result<()> {
    let current = Version::current();
    let dest = match installed_copy() {
        Ok(path) => path,
        Err(reason) => {
            println!("  {} {reason}", style("!").yellow().bold());
            return Ok(());
        }
    };

    if target::asset_name().is_none() {
        println!(
            "  {} no release is published for this platform, so it cannot update itself",
            style("!").yellow().bold()
        );
        return Ok(());
    }

    if !matches_published_builds() {
        println!(
            "  {} this build has features the published binaries do not (`http`); \
             replacing it would take them away",
            style("!").yellow().bold()
        );
        return Ok(());
    }

    let source = Source::from_env();
    let release = source.latest()?;

    match forced(decide(current, &release, Utc::now()), args.force) {
        Decision::UpToDate => {
            if !args.check {
                let _guard =
                    update_guard().context("Cannot lock the installed server for update")?;
                discard_pending(&dest)?;
            }
            println!(
                "  {} {} is the current release",
                style("✓").green().bold(),
                style(format!("v{current}")).dim()
            );
        }
        Decision::Unreadable { tag } => {
            println!(
                "  {} the latest release is tagged {tag}, which is not a version this can rank",
                style("!").yellow().bold()
            );
        }
        Decision::Soaking { to, ready_at } => {
            println!(
                "  {} v{to} is out; holding until {} so a bad release can be withdrawn first",
                style("~").cyan().bold(),
                style(ready_at.format("%Y-%m-%d %H:%M UTC")).dim()
            );
            println!(
                "  {}",
                style("`obsidian-mcp-rs update --force` takes it now").dim()
            );
        }
        Decision::Take { to } if args.check => {
            println!(
                "  {} v{to} is available (running v{current})",
                style("→").cyan().bold()
            );
        }
        Decision::Take { to } => {
            apply(&source, &release, to, &dest, Swap::Now)?;
            println!(
                "  {} updated v{current} → {}",
                style("✓").green().bold(),
                style(format!("v{to}")).cyan()
            );
            println!(
                "  {}",
                style("restart your AI client for it to take effect").dim()
            );
        }
    }

    Ok(())
}

fn installed_copy() -> std::result::Result<PathBuf, String> {
    let Some(dest) = binary::stable_path() else {
        return Err(
            "this system has no per-user data directory, so nothing was ever installed \
                    here to update"
                .to_string(),
        );
    };
    let running = std::env::current_exe()
        .map_err(|e| format!("could not work out which binary is running: {e}"))?;

    if !binary::is_same_file(&running, &dest) {
        return Err(format!(
            "this is not the installed copy ({}), so it is not ours to replace — \
             run `npx obsidian-mcp-rs install` to manage it from here",
            running.display()
        ));
    }
    Ok(dest)
}

fn apply(source: &Source, release: &Release, to: Version, dest: &Path, swap: Swap) -> Result<()> {
    let _guard = update_guard().context("Cannot lock the installed server for update")?;
    if swap == Swap::AtNextStart && (!consent::is_enabled() || !dest.exists()) {
        bail!("Automatic update cancelled after installation changed");
    }
    if binary::installed_version()
        .as_deref()
        .and_then(Version::parse)
        == Some(to)
    {
        return Ok(());
    }

    let asset_name = target::asset_name().context("no release asset covers this platform")?;
    let asset = release
        .asset(&asset_name)
        .with_context(|| format!("release {} has no asset named {asset_name}", release.tag))?;
    let sums = release
        .asset("checksums.txt")
        .with_context(|| format!("release {} publishes no checksums.txt", release.tag))?;

    let want = checksum_for(&source.text(&sums.url)?, &asset_name)
        .with_context(|| format!("checksums.txt does not list {asset_name}"))?;

    let bytes = source.download(&asset.url)?;
    let got = sha256_hex(&bytes);
    if got != want {
        bail!("{asset_name} does not match its published checksum (got {got}, expected {want})");
    }

    let staged = download_path(dest);
    let _ = std::fs::remove_file(&staged);
    std::fs::write(&staged, &bytes)
        .with_context(|| format!("could not write {}", staged.display()))?;
    make_executable(&staged)?;

    if let Err(e) = smoke_test(&staged, to) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }

    if swap == Swap::AtNextStart && cfg!(windows) {
        let pending = pending_path(dest);
        discard_pending(dest)?;
        std::fs::write(pending_checksum(dest), &want)?;
        return std::fs::rename(&staged, &pending)
            .with_context(|| format!("could not stage {}", pending.display()));
    }

    discard_pending(dest)?;
    let outcome = self_replace::self_replace(&staged)
        .with_context(|| format!("could not replace {}", dest.display()));
    let _ = std::fs::remove_file(&staged);
    outcome
}

fn smoke_test(path: &Path, expected: Version) -> Result<()> {
    let out = std::process::Command::new(path)
        .arg("--version")
        .output()
        .with_context(|| format!("the downloaded server would not start ({})", path.display()))?;
    if !out.status.success() {
        bail!("the downloaded server exited {} on --version", out.status);
    }
    let reported = String::from_utf8_lossy(&out.stdout);
    let parsed = reported
        .split_whitespace()
        .next_back()
        .and_then(Version::parse);
    if parsed != Some(expected) {
        bail!(
            "the downloaded server reports {:?}, not v{expected}",
            reported.trim()
        );
    }
    Ok(())
}

fn checksum_for(text: &str, asset: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let digest = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        let listed = Path::new(name).file_name()?;
        (listed == asset).then(|| digest.to_ascii_lowercase())
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut acc, b| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{b:02x}");
            acc
        })
}

/// Per-process, so that two updaters running without the lock — a missing or
/// unwritable cache directory degrades it to nothing — cannot interleave their
/// writes into one file and hand each other a spliced binary.
fn download_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(format!(".download.{}", std::process::id()));
    PathBuf::from(name)
}

pub(crate) fn discard_pending(dest: &Path) -> Result<()> {
    for path in [pending_path(dest), pending_checksum(dest)] {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e)
                    .with_context(|| format!("Cannot discard staged update {}", path.display()));
            }
            _ => (),
        }
    }
    Ok(())
}

fn pending_checksum(dest: &Path) -> PathBuf {
    pending_path(dest).with_extension("pending.sha256")
}

fn pending_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".pending");
    PathBuf::from(name)
}

fn lock_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("obsidian-mcp-rs").join("update.lock"))
}

pub(crate) fn update_guard() -> Option<std::fs::File> {
    match lock_path() {
        Some(path) => {
            let guard = lock::lock_exclusive(&path);
            if guard.is_none() {
                tracing::warn!(
                    path = %path.display(),
                    "could not take the update lock; another server updating at the same \
                     time could undo this one"
                );
            }
            guard
        }
        None => {
            tracing::warn!("no cache directory for the update lock");
            None
        }
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("could not make {} executable", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, published: &str) -> Release {
        Release::parse(&format!(
            r#"{{"tag_name":"{tag}","published_at":"{published}","assets":[]}}"#
        ))
        .unwrap()
    }

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn the_same_version_is_not_an_update() {
        let r = release("v0.7.1", "2020-01-01T00:00:00Z");
        assert_eq!(
            decide(v("0.7.1"), &r, at("2026-09-01T00:00:00Z")),
            Decision::UpToDate
        );
    }

    #[test]
    fn a_release_younger_than_the_soak_window_is_held() {
        let r = release("v0.8.0", "2026-09-01T00:00:00Z");
        let Decision::Soaking { to, ready_at } = decide(v("0.7.1"), &r, at("2026-09-02T00:00:00Z"))
        else {
            panic!("a one-day-old release should still be soaking");
        };
        assert_eq!(to, v("0.8.0"));
        assert_eq!(ready_at, at("2026-09-03T00:00:00Z"));
    }

    #[test]
    fn a_release_past_the_soak_window_is_taken() {
        let r = release("v0.8.0", "2026-09-01T00:00:00Z");
        assert_eq!(
            decide(v("0.7.1"), &r, at("2026-09-03T00:00:01Z")),
            Decision::Take { to: v("0.8.0") }
        );
    }

    #[test]
    fn a_withdrawn_release_is_followed_back_down() {
        let r = release("v0.7.1", "2026-07-26T00:00:00Z");
        assert_eq!(
            decide(v("0.8.0"), &r, at("2026-09-01T00:00:00Z")),
            Decision::Take { to: v("0.7.1") }
        );
    }

    #[test]
    fn a_tag_we_cannot_rank_changes_nothing() {
        let r = release("nightly", "2020-01-01T00:00:00Z");
        assert_eq!(
            decide(v("0.7.1"), &r, at("2026-09-01T00:00:00Z")),
            Decision::Unreadable {
                tag: "nightly".to_string()
            }
        );
    }

    #[test]
    fn force_lifts_the_hold_and_changes_nothing_else() {
        let to = v("0.8.0");
        let soaking = Decision::Soaking {
            to,
            ready_at: at("2026-09-03T00:00:00Z"),
        };
        assert_eq!(forced(soaking.clone(), true), Decision::Take { to });
        assert_eq!(
            forced(soaking, false),
            forced(
                Decision::Soaking {
                    to,
                    ready_at: at("2026-09-03T00:00:00Z")
                },
                false
            )
        );
        assert_eq!(forced(Decision::UpToDate, true), Decision::UpToDate);
        assert_eq!(forced(Decision::Take { to }, true), Decision::Take { to });
    }

    #[cfg(not(feature = "http"))]
    #[test]
    fn a_default_build_is_interchangeable_with_a_published_one() {
        assert!(matches_published_builds());
    }

    #[cfg(feature = "http")]
    #[test]
    fn a_build_carrying_extra_features_refuses_to_replace_itself() {
        // Releases are built with default features. Replacing this binary with
        // one would turn `--http` into "this build has no HTTP transport".
        assert!(!matches_published_builds());
    }

    #[test]
    fn the_soak_window_is_the_two_days_we_agreed_on() {
        assert_eq!(SOAK.num_hours(), 48);
    }

    #[test]
    fn a_checksum_is_found_by_file_name_however_the_line_spells_the_path() {
        let text = "\
aaa  obsidian-mcp-rs-x86_64-unknown-linux-gnu
BBB  release-assets/obsidian-mcp-rs-aarch64-apple-darwin
ccc *obsidian-mcp-rs-x86_64-pc-windows-msvc.exe
ddd  checksums.txt
";
        assert_eq!(
            checksum_for(text, "obsidian-mcp-rs-x86_64-unknown-linux-gnu").as_deref(),
            Some("aaa")
        );
        assert_eq!(
            checksum_for(text, "obsidian-mcp-rs-aarch64-apple-darwin").as_deref(),
            Some("bbb")
        );
        assert_eq!(
            checksum_for(text, "obsidian-mcp-rs-x86_64-pc-windows-msvc.exe").as_deref(),
            Some("ccc")
        );
    }

    #[test]
    fn an_asset_the_checksums_do_not_list_has_no_checksum() {
        assert_eq!(
            checksum_for("aaa  something-else", "obsidian-mcp-rs-x"),
            None
        );
        assert_eq!(checksum_for("", "obsidian-mcp-rs-x"), None);
        assert_eq!(
            checksum_for("garbage-with-one-field", "obsidian-mcp-rs-x"),
            None
        );
    }

    #[test]
    fn a_near_miss_on_the_asset_name_is_not_a_match() {
        let text = "aaa  obsidian-mcp-rs-aarch64-apple-darwin\n";
        assert_eq!(
            checksum_for(text, "obsidian-mcp-rs-aarch64-apple-darwin.exe"),
            None
        );
        assert_eq!(checksum_for(text, "obsidian-mcp-rs-aarch64-apple"), None);
    }

    #[test]
    fn the_digest_matches_the_reference_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256_hex(b"").len(), 64);
    }

    #[test]
    fn the_download_sits_beside_the_binary_it_will_become() {
        let dest = Path::new("/data/obsidian-mcp-rs/bin/obsidian-mcp-rs");
        let staged = download_path(dest);
        assert_eq!(staged.parent(), dest.parent());
        assert_ne!(staged, dest);
    }

    #[test]
    fn the_update_lock_is_not_the_one_that_serialises_vault_writes() {
        let (Some(update), Some(writes)) = (lock_path(), lock::default_lock_path()) else {
            return;
        };
        assert_ne!(
            update, writes,
            "an update would otherwise block every vault write for the length of a download"
        );
    }
}
