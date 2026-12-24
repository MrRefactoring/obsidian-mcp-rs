//! Putting the server somewhere a client config can point at forever.
//!
//! The installer used to write `npx -y obsidian-mcp-rs` into every config. That
//! is three processes per client — npm, the Node wrapper, the server — of which
//! a client terminating "the server" only ever kills the first, and it defeats
//! the parent-liveness watch outright: our parent becomes npm's process rather
//! than the client, so the client's death is invisible to us.
//!
//! Hardcoding the resolved path instead is worse. It lands in npm's `_npx`
//! cache, whose directory name is a hash of the package spec and changes with
//! the version — four such directories were observed on one machine — so the
//! config silently stops working after an update, and the symptom is "the MCP
//! server disappeared".
//!
//! So the installer places the binary itself. `install` is a subcommand of the
//! very binary that needs installing, which makes `current_exe()` the whole of
//! the path resolution: no npm internals, no package layout, no guessing.
//! `install` and the updater can replace the copy without changing its path
//! in client configs.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// What the installed copy is called. Windows needs the extension or the file
/// is not executable.
const EXE_NAME: &str = if cfg!(windows) {
    "obsidian-mcp-rs.exe"
} else {
    "obsidian-mcp-rs"
};

/// Where the installed copy lives, or `None` when the OS offers no per-user data
/// directory to put it in.
pub(crate) fn stable_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("obsidian-mcp-rs").join("bin").join(EXE_NAME))
}

/// Copy the running binary to [`stable_path`] and return where it went.
///
/// Copying rather than symlinking on purpose: a symlink into npm's `_npx` cache
/// would dangle the moment npm cleaned up, which is the failure this exists to
/// remove.
pub(crate) fn install() -> Result<PathBuf> {
    let dest = stable_path().context(
        "no per-user data directory on this system, so there is nowhere stable to install to",
    )?;
    let src = std::env::current_exe().context("could not find the running executable")?;

    // Running the installed copy to reinstall: nothing to do, and `fs::copy`
    // onto itself would truncate the file we are executing.
    if is_same_file(&src, &dest) || identical_copy(&src, &dest).unwrap_or(false) {
        return Ok(dest);
    }

    let parent = dest
        .parent()
        .context("the install path has no parent directory")?;
    std::fs::create_dir_all(parent)
        .with_context(|| format!("could not create {}", parent.display()))?;

    place(&src, &dest)?;
    Ok(dest)
}

fn identical_copy(src: &Path, dest: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let metadata = dest.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() != src.metadata()?.len() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o100 == 0 {
            return Ok(false);
        }
    }
    let mut source = std::fs::File::open(src)?;
    let mut installed = std::fs::File::open(dest)?;
    let mut left = [0; 32768];
    let mut right = [0; 32768];
    loop {
        let n = source.read(&mut left)?;
        if n == 0 {
            return Ok(true);
        }
        installed.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}

/// The staging name is per-process on purpose. A fixed `<dest>.new` lets two
/// concurrent `install` runs unlink each other's half-written file and rename
/// the survivor into the path every config names forever.
const STAGING_PREFIX: &str = ".new.";

fn staging_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(format!("{STAGING_PREFIX}{}", std::process::id()));
    PathBuf::from(name)
}

fn place(src: &Path, dest: &Path) -> Result<()> {
    let staged = staging_path(dest);

    if let Err(e) = copy_durably(src, &staged) {
        let _ = std::fs::remove_file(&staged);
        return Err(in_use_hint(e, dest));
    }
    if let Err(e) = swap_into_place(&staged, dest) {
        let _ = std::fs::remove_file(&staged);
        return Err(in_use_hint(e, dest));
    }
    if let Some(parent) = dest.parent() {
        sync_dir(parent);
    }
    Ok(())
}

/// `fs::copy` returns once the bytes are in the page cache, and `rename` only
/// commits metadata — so a power cut right after `install` can leave a
/// zero-length file at the path every config names permanently.
fn copy_durably(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::copy(src, dest)?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(dest)?
        .sync_all()
}

/// Windows can refuse to rename over a running executable. If the first rename
/// fails, move the destination aside and restore it if the second rename fails.
fn swap_into_place(staged: &Path, dest: &Path) -> std::io::Result<()> {
    let first = match std::fs::rename(staged, dest) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if !dest.exists() {
        return Err(first);
    }

    let mut displaced = dest.as_os_str().to_owned();
    displaced.push(format!(".old.{}", std::process::id()));
    let displaced = PathBuf::from(displaced);
    let _ = std::fs::remove_file(&displaced);

    if std::fs::rename(dest, &displaced).is_err() {
        return Err(first);
    }
    match std::fs::rename(staged, dest) {
        Ok(()) => {
            let _ = std::fs::remove_file(&displaced);
            Ok(())
        }
        Err(second) => {
            let _ = std::fs::rename(&displaced, dest);
            Err(second)
        }
    }
}

#[cfg(unix)]
fn sync_dir(dir: &Path) {
    if let Ok(handle) = std::fs::File::open(dir) {
        let _ = handle.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_dir(_: &Path) {}

/// Sweep every staging and displaced file beside `dest`, whichever run left it.
///
/// The pid in those names keeps concurrent runs from colliding while they work;
/// it is deliberately *not* used here. This runs from `uninstall`, where the
/// whole installation is going away, so litter from a run that died before it
/// could clean up is exactly what has to go. The cost is that an `install`
/// racing an `uninstall` can lose its half-written staging file — which is the
/// lesser of the two, since that install is about to have its destination
/// deleted anyway.
fn sweep_leftovers(dest: &Path) {
    let (Some(parent), Some(name)) = (dest.parent(), dest.file_name().and_then(|n| n.to_str()))
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(found) = entry.file_name().into_string() else {
            continue;
        };
        let Some(suffix) = found.strip_prefix(name) else {
            continue;
        };
        if suffix.starts_with(STAGING_PREFIX) || suffix.starts_with(".old.") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Remove the installed copy, and the directory if that leaves it empty.
///
/// Missing is success: uninstalling something that was never installed is not
/// an error worth reporting.
pub(crate) fn uninstall() -> Result<Option<PathBuf>> {
    let Some(path) = stable_path() else {
        return Ok(None);
    };
    if !path.exists() {
        return Ok(None);
    }
    std::fs::remove_file(&path).map_err(|e| in_use_hint(e, &path))?;
    sweep_leftovers(&path);
    if let Some(parent) = path.parent() {
        // Best effort: only succeeds when it is empty, which is what we want.
        let _ = std::fs::remove_dir(parent);
    }
    Ok(Some(path))
}

/// The version the installed copy reports, by asking it.
///
/// `install` and the updater can replace the copy, so its version can differ
/// from the package. `list` uses this to detect the difference. `None` means the
/// copy is not installed or could not run.
pub(crate) fn installed_version() -> Option<String> {
    let path = stable_path()?;
    let out = std::process::Command::new(&path)
        .arg("--version")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    // clap prints "<name> <version>"; the version is all we want.
    String::from_utf8(out.stdout)
        .ok()?
        .split_whitespace()
        .next_back()
        .map(str::to_string)
}

/// Turn "the file is busy" into something a person can act on.
///
/// Windows refuses to overwrite a running executable, so the common way to hit
/// this is reinstalling while a client still has the server open — and the raw
/// error for that is `Access denied`, which says nothing about what to do.
fn in_use_hint(e: std::io::Error, path: &Path) -> anyhow::Error {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => anyhow::anyhow!(
            "could not write {} — if an AI client is running, it may still have the server open. \
             Quit the client(s) and run this again.\n  ({e})",
            path.display()
        ),
        _ => anyhow::Error::new(e).context(format!("could not write {}", path.display())),
    }
}

pub(crate) fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Fail loudly rather than write a config pointing at a binary that is not there.
pub(crate) fn ensure_installed(path: &Path) -> Result<()> {
    if !path.exists() {
        bail!(
            "{} is missing after installing it — refusing to write a config that points at nothing",
            path.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installed_copy_lives_under_the_user_data_directory() {
        let Some(path) = stable_path() else {
            return; // no data dir on this machine
        };
        assert!(dirs::data_local_dir().is_some_and(|d| path.starts_with(d)));
        assert_eq!(path.file_name().unwrap(), EXE_NAME);
    }

    #[test]
    fn the_windows_copy_keeps_its_extension() {
        // Without `.exe` the copy is not executable on Windows, and the failure
        // shows up as a client that silently cannot start the server.
        if cfg!(windows) {
            assert!(EXE_NAME.ends_with(".exe"));
        } else {
            assert!(!EXE_NAME.contains('.'));
        }
    }

    #[test]
    fn a_missing_binary_is_refused_rather_than_written_into_a_config() {
        let dir = tempfile::tempdir().unwrap();
        assert!(ensure_installed(&dir.path().join("nope")).is_err());

        let there = dir.path().join("yes");
        std::fs::write(&there, b"").unwrap();
        assert!(ensure_installed(&there).is_ok());
    }

    #[test]
    fn a_file_is_the_same_as_itself_and_not_as_its_neighbour() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();

        assert!(is_same_file(&a, &a));
        assert!(!is_same_file(&a, &b));
        // A path that does not exist cannot be "the same file" as anything.
        assert!(!is_same_file(&a, &dir.path().join("missing")));
    }

    #[test]
    fn placing_replaces_the_destination_and_leaves_no_staging_file() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        let dest = dir.path().join("dest");
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(&dest, b"old").unwrap();

        place(&src, &dest).unwrap();

        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert!(!staging_path(&dest).exists());
    }

    #[test]
    fn placing_creates_a_destination_that_was_not_there() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        let dest = dir.path().join("dest");
        std::fs::write(&src, b"new").unwrap();

        place(&src, &dest).unwrap();

        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert!(!staging_path(&dest).exists());
    }

    #[test]
    fn a_staging_file_left_by_a_crashed_run_does_not_corrupt_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        let dest = dir.path().join("dest");
        std::fs::write(&src, b"new").unwrap();
        std::fs::write(staging_path(&dest), b"half of an older attempt").unwrap();

        place(&src, &dest).unwrap();

        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert!(!staging_path(&dest).exists());
    }

    #[test]
    fn a_failed_place_leaves_neither_litter_nor_a_damaged_destination() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("dest");
        std::fs::write(&dest, b"old").unwrap();

        assert!(place(&dir.path().join("missing"), &dest).is_err());

        assert_eq!(std::fs::read(&dest).unwrap(), b"old");
        assert!(!staging_path(&dest).exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_executable_bit_survives_being_placed() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        let dest = dir.path().join("dest");
        std::fs::write(&src, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o755)).unwrap();

        place(&src, &dest).unwrap();

        let mode = std::fs::metadata(&dest).unwrap().permissions().mode();
        assert_ne!(
            mode & 0o111,
            0,
            "the placed copy is not executable: {mode:o}"
        );
    }

    #[test]
    fn a_busy_destination_says_what_to_do_about_it() {
        let e = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let msg = in_use_hint(e, Path::new("/tmp/x")).to_string();
        assert!(msg.contains("Quit the client"), "unhelpful message: {msg}");
    }
}
