use clap::Parser;
mod cit_env;
mod cit_file;
mod util;
use cit_env::CitEnv;
use cit_file::CitFile;

// ---- File-mode CLI ---------------------------------------------------------

#[derive(Parser, Debug)]
#[command(author, version, about = "Single file version control tool")]
struct FileArgs {
    /// File to operate on
    filename: String,

    /// Initialize the file for versioning (creates a baseline version)
    #[arg(long)]
    init: bool,

    /// Save the current file state as a new named version
    #[arg(long, value_name = "NAME")]
    add: Option<String>,

    /// Update the current version with the file's current content
    #[arg(long)]
    commit: bool,

    /// List all versions
    #[arg(long)]
    list: bool,

    /// Output --list as JSON (for tooling)
    #[arg(long)]
    json: bool,

    /// Switch to a named version (blocked if there are uncommitted changes)
    #[arg(long, value_name = "VERSION")]
    switch: Option<String>,

    /// Discard uncommitted changes and force switch to a version
    #[arg(long)]
    force: bool,

    /// Remove a named version
    #[arg(long, value_name = "VERSION")]
    remove: Option<String>,

    /// Show current version and modification status
    #[arg(long)]
    status: bool,

    /// Remove all version data for this file
    #[arg(long)]
    clear: bool,
}

// ---- Env-mode CLI ----------------------------------------------------------

#[derive(Parser, Debug)]
#[command(about = "Config environment management")]
struct EnvArgs {
    #[command(subcommand)]
    command: EnvCommand,
}

#[derive(clap::Subcommand, Debug)]
enum EnvCommand {
    /// Initialize a cit environment in the current directory
    Init,
    /// Start tracking a config file
    Track {
        /// Relative path to the file
        file: String,
    },
    /// Save the current state of all tracked files as a named environment
    #[command(alias = "save")]
    Snapshot {
        /// Name for this environment snapshot
        name: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Restore all tracked files to a saved environment
    Switch {
        /// Environment name to switch to
        name: String,
        /// Discard unsaved changes and force the switch
        #[arg(long)]
        force: bool,
    },
    /// List all saved environments
    List {
        /// Output as JSON (for tooling)
        #[arg(long)]
        json: bool,
    },
    /// Show current environment and which files have unsaved changes
    Status {
        /// Output as JSON (for tooling)
        #[arg(long)]
        json: bool,
    },
    /// Delete a saved environment
    Delete {
        /// Environment name to delete
        name: String,
    },
    /// Remove a file from environment tracking
    Untrack {
        /// Relative path of the file to untrack
        file: String,
    },
    /// Rename a saved environment
    Rename {
        /// Current environment name
        old: String,
        /// New environment name
        new: String,
    },
    /// Print the current environment name (for shell prompt integration)
    Current,
    /// Show what would change if you switched to a saved environment
    Diff {
        /// Environment name to diff against
        name: String,
    },
}

// ---- Entry point -----------------------------------------------------------

fn main() {
    let raw: Vec<String> = std::env::args().collect();

    if raw.len() == 1 {
        let cwd = std::env::current_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| ".".to_string());
        CitEnv::new(&cwd).summary();
        return;
    }

    if raw.get(1).map(|s| s.as_str()) == Some("env") {
        // Rebuild args with the program name and env subcommand args
        let env_argv: Vec<String> = std::iter::once(raw[0].clone())
            .chain(raw[2..].iter().cloned())
            .collect();
        let env_args = EnvArgs::parse_from(env_argv);
        run_env(env_args);
    } else {
        let file_args = FileArgs::parse();
        run_file(file_args);
    }
}

fn run_file(args: FileArgs) {
    let mut cit_file = CitFile::new(&args.filename);

    if args.init {
        cit_file.init();
    } else if let Some(version) = args.add {
        cit_file.add_version(&version);
    } else if args.commit {
        cit_file.commit();
    } else if args.list {
        cit_file.list_versions(args.json);
    } else if let Some(version) = args.switch {
        cit_file.switch(&version, args.force);
    } else if let Some(version) = args.remove {
        cit_file.remove(&version);
    } else if args.status {
        cit_file.status();
    } else if args.clear {
        cit_file.clear();
    } else {
        eprintln!("No command given. Use --help for usage.");
        std::process::exit(1);
    }
}

fn run_env(args: EnvArgs) {
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| ".".to_string());

    let mut env = CitEnv::new(&cwd);

    match args.command {
        EnvCommand::Init => env.init(),
        EnvCommand::Track { file } => env.track(&file),
        EnvCommand::Snapshot { name, overwrite } => env.snapshot(&name, overwrite),
        EnvCommand::Switch { name, force } => env.switch(&name, force),
        EnvCommand::List { json } => env.list(json),
        EnvCommand::Status { json } => env.status(json),
        EnvCommand::Delete { name } => env.delete(&name),
        EnvCommand::Untrack { file } => env.untrack(&file),
        EnvCommand::Rename { old, new } => env.rename(&old, &new),
        EnvCommand::Current => env.current(),
        EnvCommand::Diff { name } => env.diff(&name),
    }
}
