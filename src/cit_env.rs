use crate::util::{hash_bytes, now_iso, BASE64, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

// ---- Data structures -------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct FileSnapshot {
    hash: String,
    content: String, // base64-encoded bytes
}

#[derive(Debug, Serialize, Deserialize)]
struct EnvSnapshot {
    name: String,
    created_at: String,
    files: HashMap<String, FileSnapshot>, // relative path -> snapshot
}

#[derive(Debug, Serialize, Deserialize)]
struct CitEnvConfig {
    tracked_files: Vec<String>,
    current_environment: Option<String>,
}

// ---- CitEnv ----------------------------------------------------------------

pub struct CitEnv {
    project_root: PathBuf,
    cit_dir: PathBuf,
    config: Option<CitEnvConfig>,
}

impl CitEnv {
    pub fn new(project_root: &str) -> Self {
        let project_root = match Path::new(project_root).canonicalize() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: cannot access '{}': {}", project_root, e);
                std::process::exit(1);
            }
        };

        let cit_dir = project_root.join(".cit");
        let config = Self::load_config(&cit_dir);

        CitEnv { project_root, cit_dir, config }
    }

    fn load_config(cit_dir: &Path) -> Option<CitEnvConfig> {
        let config_path = cit_dir.join("project.yaml");
        let text = fs::read_to_string(config_path).ok()?;
        serde_yaml::from_str(&text).ok()
    }

    fn save_config(&self) {
        if let Some(config) = &self.config {
            let text = match serde_yaml::to_string(config) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("error: failed to serialize project config: {}", e);
                    std::process::exit(1);
                }
            };
            if let Err(e) = fs::write(self.cit_dir.join("project.yaml"), text) {
                eprintln!("error: failed to write project.yaml: {}", e);
                std::process::exit(1);
            }
        }
    }

    fn snapshots_dir(&self) -> PathBuf {
        self.cit_dir.join("snapshots")
    }

    fn snapshot_path(&self, name: &str) -> PathBuf {
        self.snapshots_dir().join(format!("{}.yaml", name))
    }

    fn load_snapshot(&self, name: &str) -> Option<EnvSnapshot> {
        let text = fs::read_to_string(self.snapshot_path(name)).ok()?;
        serde_yaml::from_str(&text).ok()
    }

    fn save_snapshot(&self, snapshot: &EnvSnapshot) {
        let text = match serde_yaml::to_string(snapshot) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("error: failed to serialize snapshot: {}", e);
                std::process::exit(1);
            }
        };
        if let Err(e) = fs::write(self.snapshot_path(&snapshot.name), text) {
            eprintln!("error: failed to write snapshot '{}': {}", snapshot.name, e);
            std::process::exit(1);
        }
    }

    fn guard_initialized(&self) {
        if self.config.is_none() {
            eprintln!("error: no cit environment found. Run: cit env init");
            std::process::exit(1);
        }
    }

    // ---- Public API --------------------------------------------------------

    pub fn init(&mut self) {
        if self.cit_dir.exists() {
            println!("cit environment already initialized in '{}'", self.project_root.display());
            return;
        }

        if let Err(e) = fs::create_dir_all(self.snapshots_dir()) {
            eprintln!("error: failed to create .cit directory: {}", e);
            std::process::exit(1);
        }

        self.config = Some(CitEnvConfig {
            tracked_files: Vec::new(),
            current_environment: None,
        });
        self.save_config();

        println!("Initialized cit environment in '{}'", self.project_root.display());
        println!("  Use 'cit env track <file>' to start tracking config files.");
    }

    pub fn track(&mut self, file: &str) {
        self.guard_initialized();

        let abs = self.project_root.join(file);
        if !abs.exists() {
            eprintln!("error: file '{}' does not exist", file);
            std::process::exit(1);
        }

        if let Some(config) = &mut self.config {
            let rel = file.to_string();
            if config.tracked_files.contains(&rel) {
                println!("'{}' is already tracked", file);
                return;
            }
            config.tracked_files.push(rel);
            self.save_config();
        }

        println!("Tracking '{}'", file);
    }

    pub fn snapshot(&mut self, name: &str, overwrite: bool) {
        self.guard_initialized();

        if !overwrite && self.snapshot_path(name).exists() {
            eprintln!(
                "error: environment '{}' already exists. Use --overwrite to replace it.",
                name
            );
            std::process::exit(1);
        }

        let tracked: Vec<String> = self
            .config
            .as_ref()
            .map(|c| c.tracked_files.clone())
            .unwrap_or_default();

        if tracked.is_empty() {
            eprintln!("error: no files are tracked. Use 'cit env track <file>' first.");
            std::process::exit(1);
        }

        let mut files = HashMap::new();
        for rel in &tracked {
            let abs = self.project_root.join(rel);
            let bytes = match fs::read(&abs) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("error: cannot read '{}': {}", rel, e);
                    std::process::exit(1);
                }
            };
            files.insert(
                rel.clone(),
                FileSnapshot {
                    hash: hash_bytes(&bytes),
                    content: BASE64.encode(&bytes),
                },
            );
        }

        let snapshot = EnvSnapshot {
            name: name.to_string(),
            created_at: now_iso(),
            files,
        };
        self.save_snapshot(&snapshot);

        if let Some(config) = &mut self.config {
            config.current_environment = Some(name.to_string());
            self.save_config();
        }

        println!("Snapshot '{}' saved ({} file(s))", name, tracked.len());
    }

    pub fn switch(&mut self, name: &str, force: bool) {
        self.guard_initialized();

        let snapshot = match self.load_snapshot(name) {
            Some(s) => s,
            None => {
                eprintln!("error: environment '{}' does not exist.", name);
                std::process::exit(1);
            }
        };

        // Check for dirty files against current environment
        if !force {
            let dirty = self.dirty_files();
            if !dirty.is_empty() {
                eprintln!("error: the following tracked files have unsaved changes:");
                for f in &dirty {
                    eprintln!("  - {}", f);
                }
                eprintln!(
                    "  Run 'cit env snapshot <name>' to save first, or 'cit env switch {} --force' to discard.",
                    name
                );
                std::process::exit(1);
            }
        }

        // Restore each file from the snapshot
        for (rel, file_snap) in &snapshot.files {
            let abs = self.project_root.join(rel);
            let bytes = match BASE64.decode(&file_snap.content) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("error: failed to decode content for '{}': {}", rel, e);
                    std::process::exit(1);
                }
            };
            if let Some(parent) = abs.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    eprintln!("error: cannot create directories for '{}': {}", rel, e);
                    std::process::exit(1);
                }
            }
            if let Err(e) = fs::write(&abs, bytes) {
                eprintln!("error: failed to write '{}': {}", rel, e);
                std::process::exit(1);
            }
        }

        if let Some(config) = &mut self.config {
            config.current_environment = Some(name.to_string());
            self.save_config();
        }

        println!(
            "Switched to environment '{}' ({} file(s) restored)",
            name,
            snapshot.files.len()
        );
    }

    pub fn list(&self, json: bool) {
        self.guard_initialized();

        let entries = self.list_snapshots();

        if json {
            let current = self
                .config
                .as_ref()
                .and_then(|c| c.current_environment.as_deref())
                .unwrap_or("");

            let envs: Vec<serde_json::Value> = entries
                .iter()
                .map(|(name, snap)| {
                    serde_json::json!({
                        "name": name,
                        "created_at": snap.as_ref().map(|s| &s.created_at),
                        "file_count": snap.as_ref().map(|s| s.files.len()),
                        "current": name == current,
                    })
                })
                .collect();

            let output = serde_json::json!({
                "current_environment": self.config.as_ref().and_then(|c| c.current_environment.as_ref()),
                "environments": envs,
            });
            println!("{}", serde_json::to_string_pretty(&output).unwrap());
        } else {
            let current = self
                .config
                .as_ref()
                .and_then(|c| c.current_environment.as_deref())
                .unwrap_or("");

            if entries.is_empty() {
                println!("No environments saved yet. Use 'cit env snapshot <name>' to create one.");
                return;
            }

            println!("Environments:");
            for (name, snap) in &entries {
                let marker = if name == current { " (current)" } else { "" };
                let ts_raw = snap.as_ref().map(|s| s.created_at.as_str()).unwrap_or("unknown");
                let ts = if ts_raw == "unknown" { ts_raw.to_string() } else { relative_time(ts_raw) };
                let count = snap.as_ref().map(|s| s.files.len()).unwrap_or(0);
                println!("  {}  [{}]  {} file(s){}", name, ts, count, marker);
            }
        }
    }

    pub fn status(&self, json: bool) {
        self.guard_initialized();

        let current_env = self
            .config
            .as_ref()
            .and_then(|c| c.current_environment.as_deref());

        let dirty = self.dirty_files();

        if json {
            let output = serde_json::json!({
                "current_environment": current_env,
                "dirty_files": dirty,
            });
            println!("{}", serde_json::to_string_pretty(&output).unwrap());
        } else {
            match current_env {
                Some(env) => println!("Environment: {} {}", env, if dirty.is_empty() { "(clean)" } else { "(modified)" }),
                None => println!("Environment: none"),
            }
            if !dirty.is_empty() {
                println!("Modified files:");
                for f in &dirty {
                    println!("  M  {}", f);
                }
            }
        }
    }

    pub fn delete(&mut self, name: &str) {
        self.guard_initialized();

        let is_current = self
            .config
            .as_ref()
            .and_then(|c| c.current_environment.as_deref())
            == Some(name);

        if is_current {
            eprintln!(
                "error: '{}' is the current environment. Switch to another environment first.",
                name
            );
            std::process::exit(1);
        }

        let path = self.snapshot_path(name);
        if !path.exists() {
            eprintln!("error: environment '{}' does not exist.", name);
            std::process::exit(1);
        }

        if let Err(e) = fs::remove_file(&path) {
            eprintln!("error: failed to delete environment '{}': {}", name, e);
            std::process::exit(1);
        }

        println!("Deleted environment '{}'", name);
    }

    pub fn untrack(&mut self, file: &str) {
        self.guard_initialized();

        let was_tracked = if let Some(config) = &mut self.config {
            let before = config.tracked_files.len();
            config.tracked_files.retain(|f| f != file);
            config.tracked_files.len() < before
        } else {
            false
        };

        if !was_tracked {
            eprintln!("error: '{}' is not currently tracked.", file);
            std::process::exit(1);
        }

        self.save_config();
        println!("Untracked '{}'", file);
        println!("  Note: existing snapshots still contain this file's content.");
    }

    pub fn rename(&mut self, old: &str, new_name: &str) {
        self.guard_initialized();

        let old_path = self.snapshot_path(old);
        let new_path = self.snapshot_path(new_name);

        if !old_path.exists() {
            eprintln!("error: environment '{}' does not exist.", old);
            std::process::exit(1);
        }
        if new_path.exists() {
            eprintln!("error: environment '{}' already exists.", new_name);
            std::process::exit(1);
        }

        if let Err(e) = fs::rename(&old_path, &new_path) {
            eprintln!("error: failed to rename environment: {}", e);
            std::process::exit(1);
        }

        // Update the name field inside the snapshot file
        if let Some(mut snap) = self.load_snapshot(new_name) {
            snap.name = new_name.to_string();
            self.save_snapshot(&snap);
        }

        // Update current_environment if it pointed to the old name
        if self
            .config
            .as_ref()
            .and_then(|c| c.current_environment.as_deref())
            == Some(old)
        {
            if let Some(config) = &mut self.config {
                config.current_environment = Some(new_name.to_string());
            }
            self.save_config();
        }

        println!("Renamed environment '{}' → '{}'", old, new_name);
    }

    pub fn current(&self) {
        self.guard_initialized();

        let env_name = self
            .config
            .as_ref()
            .and_then(|c| c.current_environment.as_deref())
            .unwrap_or("");
        println!("{}", env_name);
    }

    pub fn diff(&self, name: &str) {
        self.guard_initialized();

        let snapshot = match self.load_snapshot(name) {
            Some(s) => s,
            None => {
                eprintln!("error: environment '{}' does not exist.", name);
                std::process::exit(1);
            }
        };

        let tracked: Vec<String> = self
            .config
            .as_ref()
            .map(|c| c.tracked_files.clone())
            .unwrap_or_default();

        let mut any_diff = false;

        for rel in &tracked {
            let abs = self.project_root.join(rel);
            let current_bytes = match fs::read(&abs) {
                Ok(b) => b,
                Err(_) => {
                    println!("  {} (cannot read current file)", rel);
                    continue;
                }
            };

            let snap_entry = match snapshot.files.get(rel) {
                Some(e) => e,
                None => {
                    println!("  {} (not in this snapshot)", rel);
                    continue;
                }
            };

            let snap_bytes = match BASE64.decode(&snap_entry.content) {
                Ok(b) => b,
                Err(_) => {
                    println!("  {} (cannot decode snapshot content)", rel);
                    continue;
                }
            };

            if current_bytes == snap_bytes {
                println!("  {} (unchanged)", rel);
                continue;
            }

            any_diff = true;
            println!("{}:", rel);

            let current_str = String::from_utf8_lossy(&current_bytes);
            let snap_str = String::from_utf8_lossy(&snap_bytes);

            // current = old (what we have now), snapshot = new (what we'd switch to)
            let diff = TextDiff::from_lines(current_str.as_ref(), snap_str.as_ref());
            for change in diff.iter_all_changes() {
                match change.tag() {
                    ChangeTag::Delete => print!("  - {}", change),
                    ChangeTag::Insert => print!("  + {}", change),
                    ChangeTag::Equal => {}
                }
            }
        }

        if !any_diff {
            println!("No differences — '{}' matches current state", name);
        }
    }

    pub fn summary(&self) {
        if self.config.is_none() {
            println!("cit — no environment initialized in this directory");
            println!("  Run: cit env init");
            return;
        }

        let current_name = self
            .config
            .as_ref()
            .and_then(|c| c.current_environment.as_deref())
            .unwrap_or("none");

        let tracked_count = self
            .config
            .as_ref()
            .map(|c| c.tracked_files.len())
            .unwrap_or(0);

        let dirty_count = self.dirty_files().len();

        println!(
            "cit — environment: {} ({} file(s) tracked, {} dirty)",
            current_name, tracked_count, dirty_count
        );

        let envs = self.list_snapshots();
        if !envs.is_empty() {
            let names: Vec<&str> = envs.iter().map(|(n, _)| n.as_str()).collect();
            println!("  Saved environments: {}", names.join(", "));
        }

        println!("  Run: cit env switch <name>  |  cit env save <name>  |  cit --help");
    }

    // ---- Internal helpers --------------------------------------------------

    fn list_snapshots(&self) -> Vec<(String, Option<EnvSnapshot>)> {
        let dir = self.snapshots_dir();
        let mut results = Vec::new();

        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("yaml") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        let snap = self.load_snapshot(stem);
                        results.push((stem.to_string(), snap));
                    }
                }
            }
        }

        results.sort_by(|a, b| {
            let ta = a.1.as_ref().map(|s| s.created_at.as_str()).unwrap_or("");
            let tb = b.1.as_ref().map(|s| s.created_at.as_str()).unwrap_or("");
            ta.cmp(tb)
        });

        results
    }

    fn dirty_files(&self) -> Vec<String> {
        let config = match &self.config {
            Some(c) => c,
            None => return Vec::new(),
        };

        let current_env = match &config.current_environment {
            Some(e) => e,
            None => return Vec::new(),
        };

        let snapshot = match self.load_snapshot(current_env) {
            Some(s) => s,
            None => return Vec::new(),
        };

        let mut dirty = Vec::new();
        for rel in &config.tracked_files {
            let abs = self.project_root.join(rel);
            let current_hash = match fs::read(&abs) {
                Ok(bytes) => hash_bytes(&bytes),
                Err(_) => continue,
            };
            if let Some(snap) = snapshot.files.get(rel) {
                if current_hash != snap.hash {
                    dirty.push(rel.clone());
                }
            }
        }
        dirty
    }
}

fn relative_time(iso: &str) -> String {
    if let Ok(dt) = iso.parse::<DateTime<Utc>>() {
        let secs = (Utc::now() - dt).num_seconds().max(0);
        if secs < 60 { return "just now".to_string(); }
        let mins = secs / 60;
        if mins < 60 { return format!("{}min ago", mins); }
        let hrs = mins / 60;
        if hrs < 24 { return format!("{}hr ago", hrs); }
        return format!("{}d ago", hrs / 24);
    }
    iso.to_string()
}
