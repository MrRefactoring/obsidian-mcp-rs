#![cfg(unix)]

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const BIN: &str = env!("CARGO_BIN_EXE_obsidian-mcp-rs");

fn cli(home: &Path) -> Command {
    let mut command = Command::new(BIN);
    command
        .current_dir(home)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("custom"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("OBSIDIAN_MCP_UPDATE_ENDPOINT", "http://127.0.0.1:1");
    command
}

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join("My Vault/.obsidian")).unwrap();
    home
}

#[test]
fn opencode_uses_the_selected_scope_and_preserves_jsonc() {
    let dir = home();
    let root = dir.path();
    let local = root.join(".opencode/opencode.jsonc");
    fs::create_dir(local.parent().unwrap()).unwrap();
    let other = r#""other": {"type":"local","command":["example"]}"#;
    fs::write(&local, format!("{{\n // keep\n \"mcp\": {{{other}}}\n}}")).unwrap();
    for extra in [vec![], vec!["--global"]] {
        ok(cli(root)
            .args(["install", "opencode", "--no-edit", "My Vault"])
            .args(extra)
            .output()
            .unwrap());
    }
    let global = root.join("custom/opencode/opencode.json");
    let text = fs::read_to_string(&local).unwrap();
    for part in ["// keep", other, "--no-edit"] {
        assert!(text.contains(part), "{text}");
    }
    assert!(global.is_file());
    assert!(!root.join("opencode.json").exists());
    ok(cli(root)
        .args(["uninstall", "opencode", "--force"])
        .output()
        .unwrap());
    let after = fs::read_to_string(local).unwrap();
    assert!(after.contains(other) && !after.contains("obsidian"));
    assert!(fs::read_to_string(global).unwrap().contains("obsidian"));
}

#[test]
fn opencode_refuses_ambiguous_documents_and_duplicate_keys_even_with_force() {
    let dir = home();
    let root = dir.path();
    let json = root.join("opencode.json");
    let jsonc = root.join("opencode.jsonc");
    fs::write(&jsonc, "{}").unwrap();
    for text in [
        "{}",
        r#"{"mcp":false}"#,
        r#"{"mcp":{},"mcp":{}}"#,
        r#"{"mcp":{"obsidian":{},"obsidian":{}}}"#,
        "{",
    ] {
        fs::write(&json, text).unwrap();
        let out = cli(root)
            .args(["install", "opencode", "My Vault", "--force"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{text}");
        assert_eq!(fs::read_to_string(&json).unwrap(), text);
        assert_eq!(fs::read_to_string(&jsonc).unwrap(), "{}");
    }
}

#[test]
fn legacy_opencode_is_reported_but_never_activated_or_deleted() {
    let dir = home();
    let root = dir.path();
    let legacy = root.join(".opencode.json");
    let original = r#"{"mcp":{"obsidian":{"command":["custom"],"enabled":false}}}"#;
    fs::write(&legacy, original).unwrap();
    let current = root.join("opencode.jsonc");
    fs::write(&current, "{\n // original\n}").unwrap();
    for args in [
        vec!["list"],
        vec!["install", "opencode", "My Vault", "--dry-run"],
    ] {
        let out = cli(root).args(&args).output().unwrap();
        assert_eq!(out.status.success(), args[0] == "list");
        assert!(String::from_utf8_lossy(&out.stderr).contains("Legacy OpenCode"));
    }
    for _ in 0..2 {
        ok(cli(root)
            .args(["install", "opencode", "My Vault", "--no-edit"])
            .output()
            .unwrap());
    }
    let content = fs::read_to_string(&current).unwrap();
    assert_eq!(content.matches("\"obsidian\"").count(), 1);
    assert!(content.contains("--no-edit") && !content.contains("custom"));
    assert_eq!(
        fs::read_to_string(root.join("opencode.jsonc.bak")).unwrap(),
        "{\n // original\n}"
    );
    ok(cli(root)
        .args(["uninstall", "opencode", "--force"])
        .output()
        .unwrap());
    assert_eq!(fs::read_to_string(legacy).unwrap(), original);
}

fn cursor(root: &Path) -> std::path::PathBuf {
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".cursor/mcp.json")).unwrap()).unwrap();
    config["mcpServers"]["obsidian"]["command"]
        .as_str()
        .unwrap()
        .into()
}

#[test]
fn conflict_preserves_config_binary_and_consent() {
    use std::os::unix::fs::MetadataExt;
    let dir = home();
    let root = dir.path();
    let install = [
        "install",
        "cursor",
        "My Vault",
        "--no-edit",
        "--no-auto-update",
    ];
    ok(cli(root).args(install).output().unwrap());
    let binary = cursor(root);
    let marker = binary.parent().unwrap().with_file_name("no-auto-update");
    let inode = binary.metadata().unwrap().ino();
    let config = root.join(".cursor/mcp.json");
    let original = fs::read(&config).unwrap();
    for extra in [vec![], vec!["--dry-run"]] {
        let out = cli(root)
            .args(["install", "cursor", "My Vault", "--auto-update"])
            .args(extra)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("--force"));
        assert_eq!(fs::read(&config).unwrap(), original);
        assert!(marker.exists());
        assert_eq!(binary.metadata().unwrap().ino(), inode);
    }
    fs::remove_file(&binary).unwrap();
    ok(cli(root).args(install).output().unwrap());
    assert!(binary.is_file());
    ok(cli(root)
        .args(["install", "cursor", "My Vault", "--auto-update", "--force"])
        .output()
        .unwrap());
    assert!(!marker.exists());
    assert!(!fs::read_to_string(config).unwrap().contains("--no-edit"));
}
