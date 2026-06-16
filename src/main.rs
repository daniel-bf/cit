use clap::Parser;
mod cit_file;
use cit_file::CitFile;

#[derive(Parser, Debug)]
#[command(author, version, about = "Single file version control tool")]
struct Args {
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

fn main() {
    let args = Args::parse();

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
