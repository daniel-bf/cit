use std::fs;
use std::process::Command;
use std::path::PathBuf;

fn cit_bin() -> PathBuf {
    let mut path = std::env::current_exe().unwrap();
    path.pop(); // remove test binary name
    path.pop(); // remove deps
    path.push("cit");
    path
}

fn run(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(cit_bin())
        .args(args)
        .output()
        .expect("failed to run cit");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    (out.status.success(), stdout, stderr)
}

#[test]
fn test_init_and_add() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "hello world").unwrap();

    let path = file.to_str().unwrap();
    let (ok, out, _) = run(&[path, "--init"]);
    assert!(ok, "init failed");
    assert!(out.contains("baseline"), "expected baseline version");

    let (ok, out, _) = run(&[path, "--list"]);
    assert!(ok, "list failed");
    assert!(out.contains("baseline"), "expected baseline in list");
}

#[test]
fn test_add_and_switch() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.txt");
    fs::write(&file, "version A").unwrap();
    let path = file.to_str().unwrap();

    run(&[path, "--init"]);

    fs::write(&file, "version B").unwrap();
    run(&[path, "--add", "v2"]);

    let (ok, _, _) = run(&[path, "--switch", "baseline"]);
    assert!(ok, "switch to baseline failed");
    assert_eq!(fs::read_to_string(&file).unwrap(), "version A");

    let (ok, _, _) = run(&[path, "--switch", "v2"]);
    assert!(ok, "switch to v2 failed");
    assert_eq!(fs::read_to_string(&file).unwrap(), "version B");
}

#[test]
fn test_uncommitted_changes_blocked() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cfg.txt");
    fs::write(&file, "original").unwrap();
    let path = file.to_str().unwrap();

    run(&[path, "--init"]);
    run(&[path, "--add", "v2"]);

    // Modify file without committing
    fs::write(&file, "modified content").unwrap();

    // Switch without --force should fail
    let (ok, _, err) = run(&[path, "--switch", "baseline"]);
    assert!(!ok, "expected failure with uncommitted changes");
    assert!(err.contains("uncommitted"), "expected uncommitted warning");
}

#[test]
fn test_force_switch_discards_changes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cfg.txt");
    fs::write(&file, "original").unwrap();
    let path = file.to_str().unwrap();

    run(&[path, "--init"]);

    fs::write(&file, "modified").unwrap();
    let (ok, _, _) = run(&[path, "--switch", "baseline", "--force"]);
    assert!(ok, "force switch failed");
    assert_eq!(fs::read_to_string(&file).unwrap(), "original");
}

#[test]
fn test_commit_updates_version() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.txt");
    fs::write(&file, "first").unwrap();
    let path = file.to_str().unwrap();

    run(&[path, "--init"]);
    fs::write(&file, "updated").unwrap();
    let (ok, _, _) = run(&[path, "--commit"]);
    assert!(ok, "commit failed");

    // Switch away and back
    run(&[path, "--add", "v2"]);
    run(&[path, "--switch", "baseline"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "updated");
}

#[test]
fn test_list_json_output() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("json_test.txt");
    fs::write(&file, "content").unwrap();
    let path = file.to_str().unwrap();

    run(&[path, "--init"]);

    let (ok, out, _) = run(&[path, "--list", "--json"]);
    assert!(ok, "json list failed");

    let parsed: serde_json::Value = serde_json::from_str(&out).expect("invalid JSON output");
    assert!(parsed["versions"].is_array());
    assert_eq!(parsed["current_version"], "baseline");
}

#[test]
fn test_remove_version() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("rem.txt");
    fs::write(&file, "a").unwrap();
    let path = file.to_str().unwrap();

    run(&[path, "--init"]);
    fs::write(&file, "b").unwrap();
    run(&[path, "--add", "v2"]);

    // Switch to v2 so baseline is not current
    run(&[path, "--switch", "v2"]);

    let (ok, _, _) = run(&[path, "--remove", "baseline"]);
    // baseline remove should be blocked
    assert!(!ok, "removing baseline should fail");

    // Switch back to baseline
    run(&[path, "--switch", "baseline"]);
    let (ok, _, _) = run(&[path, "--remove", "v2"]);
    assert!(ok, "removing v2 failed");

    let (_, out, _) = run(&[path, "--list"]);
    assert!(!out.contains("v2"), "v2 should be removed");
}
