# Cit

Version control for individual files and config environments — without the overhead of git.

## What it does

**Single-file mode**: Keep named snapshots of any file and switch between them instantly. Instead of cluttering your directory with copies:

```
configs/
    config.json           ← one file, many named versions
```

**Environment mode**: Snap and restore a whole set of config files at once across named environments (dev, staging, prod). One command switches all of them atomically.

## Installation

Requirements: Rust + Cargo

```sh
git clone https://github.com/daniel-bf/cit
cd cit
make install    # builds and copies binary to /usr/local/bin/cit

make uninstall  # removes the binary
```

## Single-file usage

Track named versions of one file at a time.

```sh
# Start tracking a file (creates a "baseline" version)
cit config.json --init

# Save the current file state as a new named version
cit config.json --add staging

# Show current version and whether file has unsaved changes
cit config.json --status

# List all saved versions with timestamps
cit config.json --list

# Switch to a version (blocked if you have unsaved changes)
cit config.json --switch staging

# Discard unsaved changes and force-switch
cit config.json --switch staging --force

# Save changes into the current version
cit config.json --commit

# Remove a version
cit config.json --remove staging

# Remove all version data for a file
cit config.json --clear
```

> Version data is stored in `~/.cit/files/` keyed by the file's path — nothing is added to your project directory.

## Environment usage

Manage a set of config files together as named environments. All files are snapshotted and restored atomically.

```sh
# Initialize a cit environment in the current project directory
cit env init

# Start tracking config files (relative paths)
cit env track config/database.yaml
cit env track config/redis.yaml
cit env track config/app.yaml

# Save the current state of all tracked files as "dev"
cit env snapshot dev

# Change configs for staging, then snapshot
cit env snapshot staging

# Switch all tracked files to the "dev" state in one command
cit env switch dev

# Blocked if any tracked file has unsaved changes — use --force to override
cit env switch staging --force

# Show current environment and which files have changed since the last snapshot
cit env status

# List all saved environments
cit env list

# Output as JSON (used by the VS Code extension)
cit env list --json
cit env status --json

# Delete a saved environment
cit env delete staging
```

Environment data is stored in `.cit/` inside your project directory:

```
my-project/
  .cit/
    project.yaml          # tracked files + active environment
    snapshots/
      dev.yaml            # full file content for each tracked file
      staging.yaml
```

You can **gitignore `.cit/`** to keep environments local, or **commit it** to share environments with your team.

## VS Code Extension

[cit-tools](https://github.com/daniel-bf/cit-tools) — sidebar panels for Files, Versions, and Environments with a status bar indicator.
