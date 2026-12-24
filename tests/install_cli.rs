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
