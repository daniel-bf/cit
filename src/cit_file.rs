use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct Version {
    hash: String,           // SHA-256 of the raw file bytes
    content: String,        // base64-encoded file bytes (handles binary files)
    timestamp: Option<String>, // ISO-8601; Option for backward compat with old .cit files
}

#[derive(Debug, Serialize, Deserialize)]
struct CitFileContent {
    current_version: Option<String>,
    versions: HashMap<String, Version>,
}

pub struct CitFile {
    filepath: PathBuf,
    filename: String,
    cit_file_path: PathBuf,
    initialized: bool,
    content: Option<CitFileContent>,
}

impl CitFile {
    pub fn new(filepath: &str) -> Self {
        let filepath = match Path::new(filepath).canonicalize() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: cannot access '{}': {}", filepath, e);
                std::process::exit(1);
            }
        };

        let filename = filepath
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unknown".to_string());

        let cit_file_path = Self::build_cit_file_path(&filepath);
        let mut cit = CitFile {
            filepath,
            filename,
            cit_file_path,
            initialized: false,
            content: None,
        };

        if cit.load_cit_file().is_ok() {
            cit.initialized = true;
        }

        cit
    }

    fn build_cit_file_path(filepath: &Path) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(filepath.to_string_lossy().as_bytes());
        let path_hash = format!("{:x}", hasher.finalize());

        let mut cit_dir = match dirs::home_dir() {
            Some(d) => d,
            None => {
                eprintln!("error: cannot determine home directory");
                std::process::exit(1);
            }
        };
        cit_dir.push(".cit");
        cit_dir.push("files");

        if let Err(e) = fs::create_dir_all(&cit_dir) {
            eprintln!("error: cannot create .cit directory: {}", e);
            std::process::exit(1);
        }

        cit_dir.push(format!("{}.cit", path_hash));
        cit_dir
    }

    fn load_cit_file(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let content = fs::read_to_string(&self.cit_file_path)?;
        self.content = Some(serde_yaml::from_str(&content)?);
        Ok(())
    }

    fn save_cit_file(&self) {
        if let Some(content) = &self.content {
            let serialized = match serde_yaml::to_string(content) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error: failed to serialize data: {}", e);
                    std::process::exit(1);
                }
            };
            if let Err(e) = fs::write(&self.cit_file_path, serialized) {
                eprintln!("error: failed to write cit file: {}", e);
                std::process::exit(1);
            }
        }
    }

    fn read_file_bytes(&self) -> Vec<u8> {
        match fs::read(&self.filepath) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("error: cannot read '{}': {}", self.filename, e);
                std::process::exit(1);
            }
        }
    }

    fn hash_bytes(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        format!("{:x}", hasher.finalize())
    }

    fn now_iso() -> String {
        Utc::now().to_rfc3339()
    }

    fn has_uncommitted_changes(&self) -> bool {
        if let Some(content) = &self.content {
            if let Some(current_ver) = &content.current_version {
                if let Some(version) = content.versions.get(current_ver) {
                    let current_bytes = fs::read(&self.filepath).unwrap_or_default();
                    return Self::hash_bytes(&current_bytes) != version.hash;
                }
            }
        }
        false
    }

    fn guard_initialized(&self) {
        if !self.initialized {
            eprintln!(
                "error: '{}' is not tracked by cit. Run: cit {} --init",
                self.filename, self.filename
            );
            std::process::exit(1);
        }
    }

    pub fn init(&mut self) {
        if self.initialized {
            println!("'{}' is already initialized", self.filename);
            return;
        }

        println!("Initializing '{}'...", self.filename);

        self.content = Some(CitFileContent {
            current_version: None,
            versions: HashMap::new(),
        });

        self.initialized = true;
        self.save_cit_file();
        self.add_version("baseline");
    }

    pub fn add_version(&mut self, version_name: &str) {
        self.guard_initialized();

        if let Some(content) = &self.content {
            if content.versions.contains_key(version_name) {
                eprintln!(
                    "error: version '{}' already exists. Use --commit to update the current version.",
                    version_name
                );
                std::process::exit(1);
            }
        }

        let bytes = self.read_file_bytes();
        let hash = Self::hash_bytes(&bytes);
        let encoded = BASE64.encode(&bytes);

        if let Some(ref mut cit_content) = self.content {
            cit_content.versions.insert(
                version_name.to_string(),
                Version {
                    hash,
                    content: encoded,
                    timestamp: Some(Self::now_iso()),
                },
            );
            cit_content.current_version = Some(version_name.to_string());
            self.save_cit_file();
        }

        println!("Added version '{}' for '{}'", version_name, self.filename);
    }

    pub fn list_versions(&self, json: bool) {
        self.guard_initialized();

        if let Some(content) = &self.content {
            if json {
                let versions: Vec<serde_json::Value> = {
                    let mut sorted: Vec<_> = content.versions.iter().collect();
                    sorted.sort_by(|a, b| {
                        a.1.timestamp.cmp(&b.1.timestamp)
                    });
                    sorted.iter().map(|(name, v)| {
                        serde_json::json!({
                            "name": name,
                            "hash": &v.hash[..8],
                            "timestamp": v.timestamp,
                            "current": Some(*name) == content.current_version.as_ref()
                        })
                    }).collect()
                };

                let output = serde_json::json!({
                    "file": self.filename,
                    "current_version": content.current_version,
                    "versions": versions
                });
                println!("{}", serde_json::to_string_pretty(&output).unwrap());
            } else {
                println!("Versions for '{}':", self.filename);
                let mut sorted: Vec<_> = content.versions.iter().collect();
                sorted.sort_by(|a, b| a.1.timestamp.cmp(&b.1.timestamp));
                for (name, version) in sorted {
                    let marker = if Some(name) == content.current_version.as_ref() {
                        " (current)"
                    } else {
                        ""
                    };
                    let ts = version.timestamp.as_deref().unwrap_or("unknown");
                    println!("  {}  [{}]  {}{}", name, &version.hash[..8], ts, marker);
                }
            }
        }
    }

    pub fn commit(&mut self) {
        self.guard_initialized();

        let current_version = match self.content.as_ref().and_then(|c| c.current_version.clone()) {
            Some(v) => v,
            None => {
                eprintln!("error: no current version set. Use --add to create a version first.");
                std::process::exit(1);
            }
        };

        let bytes = self.read_file_bytes();
        let hash = Self::hash_bytes(&bytes);
        let encoded = BASE64.encode(&bytes);

        if let Some(content) = &mut self.content {
            if let Some(version) = content.versions.get_mut(&current_version) {
                version.content = encoded;
                version.hash = hash;
                version.timestamp = Some(Self::now_iso());
                self.save_cit_file();
                println!("Committed changes to version '{}'", current_version);
            }
        }
    }

    pub fn switch(&mut self, version_name: &str, force: bool) {
        self.guard_initialized();

        if !force && self.has_uncommitted_changes() {
            eprintln!(
                "error: '{}' has uncommitted changes.",
                self.filename
            );
            eprintln!("  Run --commit to save them first, or use --switch {} --force to discard them.", version_name);
            std::process::exit(1);
        }

        let version_bytes = if let Some(content) = &self.content {
            if !content.versions.contains_key(version_name) {
                eprintln!("error: version '{}' does not exist.", version_name);
                std::process::exit(1);
            }
            content
                .versions
                .get(version_name)
                .and_then(|v| BASE64.decode(&v.content).ok())
        } else {
            return;
        };

        if let Some(content) = &mut self.content {
            content.current_version = Some(version_name.to_string());
        }
        self.save_cit_file();

        if let Some(bytes) = version_bytes {
            if let Err(e) = fs::write(&self.filepath, bytes) {
                eprintln!("error: failed to write file: {}", e);
                std::process::exit(1);
            }
            println!("Switched '{}' to version '{}'", self.filename, version_name);
        }
    }

    pub fn remove(&mut self, version_name: &str) {
        self.guard_initialized();

        if version_name == "baseline" {
            eprintln!("error: cannot remove the baseline version.");
            std::process::exit(1);
        }

        let (exists, is_current) = if let Some(content) = &self.content {
            let exists = content.versions.contains_key(version_name);
            let is_current = content.current_version.as_deref() == Some(version_name);
            (exists, is_current)
        } else {
            (false, false)
        };

        if !exists {
            eprintln!("error: version '{}' does not exist.", version_name);
            std::process::exit(1);
        }
        if is_current {
            eprintln!("error: cannot remove the active version. Switch to another version first.");
            std::process::exit(1);
        }

        if let Some(content) = &mut self.content {
            content.versions.remove(version_name);
            self.save_cit_file();
        }

        println!("Removed version '{}'", version_name);
    }

    pub fn clear(&mut self) {
        self.guard_initialized();

        if let Err(e) = fs::remove_file(&self.cit_file_path) {
            eprintln!("error: failed to remove cit data: {}", e);
            std::process::exit(1);
        }
        self.initialized = false;
        self.content = None;
        println!("Cleared all version data for '{}'", self.filename);
    }

    pub fn status(&self) {
        if !self.initialized {
            println!("'{}' is not tracked by cit.", self.filename);
            return;
        }

        if let Some(content) = &self.content {
            let current = content.current_version.as_deref().unwrap_or("none");
            let count = content.versions.len();
            let dirty = self.has_uncommitted_changes();
            println!("file:     {}", self.filename);
            println!("version:  {}{}", current, if dirty { " (modified)" } else { "" });
            println!("total:    {} version(s)", count);
        }
    }
}
