use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn cit_bin() -> PathBuf {
    let mut path = std::env::current_exe().unwrap();
    path.pop();
    path.pop();
    path.push("cit");
    path
}

fn run_in(dir: &std::path::Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(cit_bin())
        .args(args)
        .current_dir(dir)
        .output()
        .expect("failed to run cit");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    (out.status.success(), stdout, stderr)
}

#[test]
fn test_env_init_creates_cit_dir() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, out, _) = run_in(dir.path(), &["env", "init"]);
    assert!(ok, "env init failed");
    assert!(out.contains("Initialized"), "expected initialized message");
    assert!(dir.path().join(".cit").exists(), ".cit dir not created");
    assert!(dir.path().join(".cit/project.yaml").exists(), "project.yaml not created");
    assert!(dir.path().join(".cit/snapshots").exists(), "snapshots dir not created");
}

#[test]
fn test_env_track_adds_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("config.yaml"), "host: localhost").unwrap();

    run_in(dir.path(), &["env", "init"]);
    let (ok, out, _) = run_in(dir.path(), &["env", "track", "config.yaml"]);
    assert!(ok, "track failed");
    assert!(out.contains("Tracking"), "expected tracking message");

    let config: serde_yaml::Value =
        serde_yaml::from_str(&fs::read_to_string(dir.path().join(".cit/project.yaml")).unwrap())
            .unwrap();
    let tracked = config["tracked_files"].as_sequence().unwrap();
    assert_eq!(tracked.len(), 1);
    assert_eq!(tracked[0].as_str().unwrap(), "config.yaml");
}

#[test]
fn test_env_track_errors_on_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    run_in(dir.path(), &["env", "init"]);
    let (ok, _, err) = run_in(dir.path(), &["env", "track", "nonexistent.yaml"]);
    assert!(!ok, "should fail for missing file");
    assert!(err.contains("does not exist"), "expected error about missing file");
}

#[test]
fn test_env_snapshot_and_switch() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("db.yaml"), "host: localhost").unwrap();
    fs::write(dir.path().join("redis.yaml"), "port: 6379").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "db.yaml"]);
    run_in(dir.path(), &["env", "track", "redis.yaml"]);

    let (ok, out, _) = run_in(dir.path(), &["env", "snapshot", "dev"]);
    assert!(ok, "snapshot failed");
    assert!(out.contains("dev"), "expected snapshot name in output");
    assert!(dir.path().join(".cit/snapshots/dev.yaml").exists());

    // Change the files
    fs::write(dir.path().join("db.yaml"), "host: staging.example.com").unwrap();
    fs::write(dir.path().join("redis.yaml"), "port: 6380").unwrap();
    run_in(dir.path(), &["env", "snapshot", "staging"]);

    // Switch back to dev
    let (ok, _, _) = run_in(dir.path(), &["env", "switch", "dev"]);
    assert!(ok, "switch to dev failed");
    assert_eq!(
        fs::read_to_string(dir.path().join("db.yaml")).unwrap(),
        "host: localhost"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("redis.yaml")).unwrap(),
        "port: 6379"
    );

    // Switch to staging
    let (ok, _, _) = run_in(dir.path(), &["env", "switch", "staging"]);
    assert!(ok, "switch to staging failed");
    assert_eq!(
        fs::read_to_string(dir.path().join("db.yaml")).unwrap(),
        "host: staging.example.com"
    );
}

#[test]
fn test_env_status_detects_dirty_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("app.yaml"), "debug: false").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "app.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "baseline"]);

    // Modify without snapshotting
    fs::write(dir.path().join("app.yaml"), "debug: true").unwrap();

    let (ok, out, _) = run_in(dir.path(), &["env", "status"]);
    assert!(ok, "status failed");
    assert!(out.contains("M") || out.contains("modified"), "expected dirty indicator");
    assert!(out.contains("app.yaml"), "expected dirty file name");
}

#[test]
fn test_env_switch_blocked_on_dirty() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("cfg.yaml"), "v1").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "cfg.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "v1"]);

    fs::write(dir.path().join("cfg.yaml"), "v2-staging").unwrap();
    run_in(dir.path(), &["env", "snapshot", "v2"]);

    // Modify without snapshotting
    fs::write(dir.path().join("cfg.yaml"), "dirty-content").unwrap();

    // Switch back should be blocked
    let (ok, _, err) = run_in(dir.path(), &["env", "switch", "v1"]);
    assert!(!ok, "switch should be blocked with dirty files");
    assert!(err.contains("unsaved changes") || err.contains("uncommitted"), "expected dirty error");
}

#[test]
fn test_env_force_switch_discards_changes() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("cfg.yaml"), "clean").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "cfg.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "clean"]);
    run_in(dir.path(), &["env", "snapshot", "v2"]);

    // Dirty the file
    fs::write(dir.path().join("cfg.yaml"), "dirty").unwrap();

    // Force switch back to clean
    let (ok, _, _) = run_in(dir.path(), &["env", "switch", "clean", "--force"]);
    assert!(ok, "force switch failed");
    assert_eq!(fs::read_to_string(dir.path().join("cfg.yaml")).unwrap(), "clean");
}

#[test]
fn test_env_delete() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "data").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "keep"]);
    run_in(dir.path(), &["env", "snapshot", "remove-me"]);

    // Switch to keep so remove-me is not current
    run_in(dir.path(), &["env", "switch", "keep"]);

    let (ok, out, _) = run_in(dir.path(), &["env", "delete", "remove-me"]);
    assert!(ok, "delete failed");
    assert!(out.contains("Deleted"), "expected deleted message");
    assert!(!dir.path().join(".cit/snapshots/remove-me.yaml").exists());
}

#[test]
fn test_env_delete_refuses_current() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "data").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "active"]);

    let (ok, _, err) = run_in(dir.path(), &["env", "delete", "active"]);
    assert!(!ok, "deleting current env should fail");
    assert!(err.contains("current environment"), "expected current env error");
}

#[test]
fn test_env_list_json_output() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "x").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "alpha"]);

    fs::write(dir.path().join("f.yaml"), "y").unwrap();
    run_in(dir.path(), &["env", "snapshot", "beta"]);

    let (ok, out, _) = run_in(dir.path(), &["env", "list", "--json"]);
    assert!(ok, "list --json failed");

    let parsed: serde_json::Value = serde_json::from_str(&out).expect("invalid JSON");
    let envs = parsed["environments"].as_array().unwrap();
    assert_eq!(envs.len(), 2);
    let names: Vec<&str> = envs.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"alpha"));
    assert!(names.contains(&"beta"));
    assert_eq!(parsed["current_environment"].as_str().unwrap(), "beta");
}

#[test]
fn test_env_status_json_output() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "clean").unwrap();

    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "myenv"]);

    let (ok, out, _) = run_in(dir.path(), &["env", "status", "--json"]);
    assert!(ok, "status --json failed");

    let parsed: serde_json::Value = serde_json::from_str(&out).expect("invalid JSON");
    assert_eq!(parsed["current_environment"].as_str().unwrap(), "myenv");
    assert!(parsed["dirty_files"].as_array().unwrap().is_empty());

    // Dirty a file
    fs::write(dir.path().join("f.yaml"), "dirty").unwrap();
    let (ok, out, _) = run_in(dir.path(), &["env", "status", "--json"]);
    assert!(ok);
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    let dirty = parsed["dirty_files"].as_array().unwrap();
    assert_eq!(dirty.len(), 1);
    assert_eq!(dirty[0].as_str().unwrap(), "f.yaml");
}

#[test]
fn test_env_untrack() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.yaml"), "x").unwrap();
    fs::write(dir.path().join("b.yaml"), "y").unwrap();
    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "a.yaml"]);
    run_in(dir.path(), &["env", "track", "b.yaml"]);
    let (ok, out, _) = run_in(dir.path(), &["env", "untrack", "a.yaml"]);
    assert!(ok, "untrack failed");
    assert!(out.contains("Untracked"), "expected untracked message");
    let config: serde_yaml::Value =
        serde_yaml::from_str(&fs::read_to_string(dir.path().join(".cit/project.yaml")).unwrap()).unwrap();
    let tracked = config["tracked_files"].as_sequence().unwrap();
    assert_eq!(tracked.len(), 1);
    assert_eq!(tracked[0].as_str().unwrap(), "b.yaml");
}

#[test]
fn test_env_rename() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "data").unwrap();
    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "oldname"]);
    let (ok, out, _) = run_in(dir.path(), &["env", "rename", "oldname", "newname"]);
    assert!(ok, "rename failed");
    assert!(out.contains("newname"), "expected new name in output");
    assert!(!dir.path().join(".cit/snapshots/oldname.yaml").exists());
    assert!(dir.path().join(".cit/snapshots/newname.yaml").exists());
}

#[test]
fn test_env_snapshot_overwrite_protection() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "v1").unwrap();
    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "myenv"]);
    // Second snapshot without --overwrite should fail
    let (ok, _, err) = run_in(dir.path(), &["env", "snapshot", "myenv"]);
    assert!(!ok, "should fail without --overwrite");
    assert!(err.contains("already exists"), "expected already exists error");
    // With --overwrite should succeed
    let (ok, _, _) = run_in(dir.path(), &["env", "snapshot", "myenv", "--overwrite"]);
    assert!(ok, "should succeed with --overwrite");
}

#[test]
fn test_env_current() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "x").unwrap();
    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    run_in(dir.path(), &["env", "snapshot", "myenv"]);
    let (ok, out, _) = run_in(dir.path(), &["env", "current"]);
    assert!(ok, "current failed");
    assert_eq!(out.trim(), "myenv");
}

#[test]
fn test_env_save_alias() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f.yaml"), "x").unwrap();
    run_in(dir.path(), &["env", "init"]);
    run_in(dir.path(), &["env", "track", "f.yaml"]);
    let (ok, _, _) = run_in(dir.path(), &["env", "save", "myenv"]);
    assert!(ok, "save alias failed");
    assert!(dir.path().join(".cit/snapshots/myenv.yaml").exists());
}
