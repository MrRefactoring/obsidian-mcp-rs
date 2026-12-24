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
    fs::create_dir(root.join("source")).unwrap();
    fs::write(root.join("source/New.md"), "example").unwrap();
    let preview = cli(root)
        .args([
            "import-markdown",
            "--client",
            "opencode",
            "--vault",
            "My Vault",
            "--source",
            "source",
            "--folder",
            "Inbox",
        ])
        .output()
        .unwrap();
    let plan: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert!(plan["blockers"].to_string().contains("--no-edit"));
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
    let pending = binary.with_extension("pending");
    fs::write(&pending, "staged").unwrap();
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
        assert!(pending.is_file());
    }
    fs::remove_file(&binary).unwrap();
    ok(cli(root).args(install).output().unwrap());
    assert!(binary.is_file());
    assert!(!pending.exists());
    ok(cli(root)
        .args(["install", "cursor", "My Vault", "--auto-update", "--force"])
        .output()
        .unwrap());
    assert!(!marker.exists());
    assert!(!fs::read_to_string(config).unwrap().contains("--no-edit"));
}

#[test]
fn removing_one_project_keeps_the_other_running_and_reuses_the_copy() {
    use std::{io::Write, os::unix::fs::MetadataExt, process::Stdio};
    let dir = home();
    let root = dir.path();
    let second = root.join("second");
    fs::create_dir(&second).unwrap();
    let vault = root.join("My Vault");
    fs::write(vault.join("marker.md"), "project-b-marker").unwrap();
    let install = |cwd: &Path| {
        ok(cli(root)
            .current_dir(cwd)
            .args(["install", "cursor", "--no-edit", "--no-auto-update"])
            .arg(&vault)
            .output()
            .unwrap());
    };
    install(root);
    let binary = cursor(root);
    let inode = binary.metadata().unwrap().ino();
    let marker = binary.parent().unwrap().with_file_name("no-auto-update");
    install(&second);
    ok(cli(root)
        .args(["uninstall", "cursor", "--force"])
        .output()
        .unwrap());
    assert!(marker.exists());
    assert_eq!(cursor(&second).metadata().unwrap().ino(), inode);
    let mut command = cli(root);
    let mut child = Command::new(cursor(&second))
        .envs(command.get_envs().map(|(k, v)| (k, v.unwrap())))
        .arg("--no-edit")
        .arg(&vault)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_note","arguments":{"vault":"My Vault","filename":"marker.md"}}}
"#).unwrap();
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    use std::io::BufRead;
    let mut response = String::new();
    reader.read_line(&mut response).unwrap();
    reader.read_line(&mut response).unwrap();
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(response.contains("project-b-marker"), "{response}");
    install(root);
    assert_eq!(binary.metadata().unwrap().ino(), inode);
    let cleanup = ["uninstall", "--remove-binary", "--force"];
    assert!(!command.args(cleanup).output().unwrap().status.success());
    assert!(binary.is_file() && marker.exists());
    for project in [root, &second] {
        ok(cli(root)
            .current_dir(project)
            .args(["uninstall", "cursor", "--force"])
            .output()
            .unwrap());
    }
    ok(cli(root).args(cleanup).arg("--dry-run").output().unwrap());
    assert!(binary.is_file() && marker.exists());
    let out = cli(root).args(cleanup).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("other projects"));
    ok(out);
    assert!(!binary.exists() && !marker.exists());
}

#[test]
fn list_distinguishes_configuration_from_access_and_connection() {
    let dir = home();
    let root = dir.path();
    ok(cli(root)
        .args(["install", "opencode", "--no-edit", "My Vault"])
        .output()
        .unwrap());
    let list = || ok(cli(root).arg("list").output().unwrap());
    let text = list();
    assert!(text.contains("configured") && text.contains("project, read-only"));
    assert!(text.contains("Configuration only"));
    let file = root.join("opencode.json");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    json["mcp"]["obsidian"]["enabled"] = false.into();
    fs::write(&file, json.to_string()).unwrap();
    assert!(list().contains("disabled"));
    json["mcp"]["obsidian"]["enabled"] = true.into();
    json["mcp"]["obsidian"]["command"][1] = "--invalid".into();
    fs::write(&file, json.to_string()).unwrap();
    assert!(list().contains("access unknown"));
}

#[test]
fn explicit_cleanup_checks_secondary_files_legacy_and_global_connections() {
    let dir = home();
    let root = dir.path();
    ok(cli(root)
        .args(["install", "cursor", "My Vault", "--no-auto-update"])
        .output()
        .unwrap());
    let binary = cursor(root);
    let marker = binary.parent().unwrap().with_file_name("no-auto-update");
    ok(cli(root)
        .args(["uninstall", "cursor", "--force"])
        .output()
        .unwrap());
    let cleanup = || {
        cli(root)
            .args(["uninstall", "--remove-binary", "--force"])
            .output()
            .unwrap()
    };
    let command =
        serde_json::json!({"type":"local","command":[binary,"--no-edit",root.join("My Vault")]});
    let owned = serde_json::json!({"mcp":{"obsidian":{"type":"local","command":["custom"]}}});
    fs::write(root.join("opencode.json"), owned.to_string()).unwrap();
    let alias = serde_json::json!({"mcp":{"alternate": command}});
    for (name, value) in [
        ("opencode.jsonc", alias.to_string()),
        (".opencode.json", alias.to_string()),
        ("opencode.jsonc", "{".to_owned()),
    ] {
        let path = root.join(name);
        fs::write(&path, &value).unwrap();
        assert!(!cleanup().status.success(), "{name}");
        assert!(binary.is_file() && marker.exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), value);
        fs::remove_file(path).unwrap();
    }
    ok(cli(root)
        .args(["install", "cursor", "--global", "My Vault"])
        .output()
        .unwrap());
    assert!(!cleanup().status.success());
    assert!(binary.is_file() && marker.exists());
    ok(cli(root)
        .args([
            "uninstall",
            "cursor",
            "--global",
            "--remove-binary",
            "--dry-run",
        ])
        .output()
        .unwrap());
    assert!(binary.is_file() && marker.exists());
}

#[test]
fn failed_config_preflight_preserves_binary_staging_and_update_choice() {
    let dir = home();
    let root = dir.path();
    ok(cli(root)
        .args(["install", "cursor", "My Vault", "--no-auto-update"])
        .output()
        .unwrap());
    let binary = cursor(root);
    let marker = binary.parent().unwrap().with_file_name("no-auto-update");
    let pending = binary.with_extension("pending");
    fs::write(&pending, "staged").unwrap();
    fs::write(&binary, "previous").unwrap();
    let vscode = root.join(".vscode");
    fs::write(&vscode, "keep").unwrap();
    for backup in [false, true] {
        if backup {
            fs::remove_file(&vscode).unwrap();
            fs::create_dir_all(vscode.join("mcp.json.bak")).unwrap();
            fs::write(vscode.join("mcp.json"), "{}").unwrap();
        }
        let out = cli(root)
            .args(["install", "vscode", "My Vault", "--auto-update"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert_eq!(fs::read_to_string(&binary).unwrap(), "previous");
        assert!(marker.exists() && pending.exists());
    }
}

#[test]
fn uninstall_waits_for_an_in_progress_installation() {
    let dir = home();
    let root = dir.path();
    ok(cli(root)
        .args(["install", "cursor", "My Vault"])
        .output()
        .unwrap());
    let cache = if cfg!(target_os = "macos") {
        "Library/Caches"
    } else {
        "cache"
    };
    let lock = fs::File::open(root.join(cache).join("obsidian-mcp-rs/update.lock")).unwrap();
    lock.lock().unwrap();
    let mut child = cli(root)
        .args(["uninstall", "cursor", "--force"])
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(250));
    let waiting = child.try_wait().unwrap().is_none();
    drop(lock);
    assert!(child.wait().unwrap().success());
    assert!(waiting);
    assert!(
        !fs::read_to_string(root.join(".cursor/mcp.json"))
            .unwrap()
            .contains("obsidian")
    );
}
