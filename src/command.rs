use std::{collections::HashMap, env, fs, path::PathBuf, process::Command};

use anyhow::{Result, anyhow};
use semver::Version;
use toml_edit::Document;

use crate::shell;

// file names
const MANIFEST_FILE_NAME: &str = "Cargo.toml";
const LOCK_FILE_NAME: &str = "Cargo.lock";

// TOML keys
const DEPENDENCIES_KEY: &str = "dependencies";
const FEATURES_KEY: &str = "features";
const NAME_KEY: &str = "name";
const PACKAGE_KEY: &str = "package";
const VERSION_KEY: &str = "version";

// Cargo CLI
const CARGO_PROGRAM: &str = "cargo";
const ADD_COMMAND: &str = "add";
const REMOVE_COMMAND: &str = "remove";
const UPDATE_COMMAND: &str = "update";
const FEATURES_OPTION: &str = "--features";
const MANIFEST_PATH_OPTION: &str = "--manifest-path";

#[derive(Default)]
struct Dependency {
    version: Option<Version>,
    features: Option<Vec<String>>,
}

macro_rules! set_manifest_path_option {
    ($manifest_path_set:expr, $command:expr, $manifest_path:expr) => {
        if $manifest_path_set {
            $command.arg(MANIFEST_PATH_OPTION).arg($manifest_path);
        }
    };
}

macro_rules! get_toml_item_as {
    ($table:expr, $key:expr, $as_fn:ident) => {
        if let Some(toml_item) = $table.get($key) {
            toml_item.$as_fn()
        } else {
            None
        }
    };
}

macro_rules! get_toml_str {
    ($table:expr, $key:expr) => {
        get_toml_item_as!($table, $key, as_str)
    };
}

macro_rules! get_toml_array {
    ($table:expr, $key:expr) => {
        get_toml_item_as!($table, $key, as_array)
    };
}

macro_rules! get_toml_table {
    ($table:expr, $key:expr) => {
        get_toml_item_as!($table, $key, as_table)
    };
}

macro_rules! get_toml_array_of_tables {
    ($table:expr, $key:expr) => {
        get_toml_item_as!($table, $key, as_array_of_tables)
    };
}

pub fn update(manifest_path: Option<PathBuf>) -> Result<()> {
    let manifest_path_set = manifest_path.is_some();
    let manifest_path = get_manifest_path(manifest_path)?;
    let lock_file_path = manifest_path.with_file_name(LOCK_FILE_NAME);

    shell::print_status("Running", "cargo-update");
    let mut update_command = Command::new(CARGO_PROGRAM);
    update_command.arg(UPDATE_COMMAND);
    set_manifest_path_option!(manifest_path_set, update_command, &manifest_path);
    if update_command.status()?.success() {
        shell::print_status("Reading", format!("`{MANIFEST_FILE_NAME}`"));
        let cargo_toml = fs::read_to_string(&manifest_path)?.parse::<Document<String>>()?;
        let toml_packages = get_dependencies(&cargo_toml);
        
        if lock_file_path.exists() {
            shell::print_status("Reading", format!("`{LOCK_FILE_NAME}`"));
            let cargo_lock = fs::read_to_string(&lock_file_path)?.parse::<Document<String>>()?;
            if let Some(packages) = get_toml_array_of_tables!(cargo_lock, PACKAGE_KEY) {
                for package in packages {
                    if let Some(name) = get_toml_str!(package, NAME_KEY)
                        && toml_packages.contains_key(name)
                        && let Some(version) = get_toml_str!(package, VERSION_KEY)
                        && let Ok(version) = Version::parse(version)
                        && let Some(dependecy) = toml_packages.get(name)
                        && let Some(dependency_version) = &dependecy.version
                        && dependency_version.cmp_precedence(&version).is_lt()
                    {
                        shell::print_status("Updating", format!("{name} v{dependency_version} -> v{version}"));
                        let mut remove_command = Command::new(CARGO_PROGRAM);
                        remove_command.arg(REMOVE_COMMAND).arg(name);
                        set_manifest_path_option!(manifest_path_set, remove_command, &manifest_path);
                        remove_command.status()?;
                        let mut add_command = Command::new(CARGO_PROGRAM);
                        add_command.arg(ADD_COMMAND).arg(name);
                        if let Some(features) = &dependecy.features {
                            add_command.arg(FEATURES_OPTION).arg(features.join(","));
                        }
                        set_manifest_path_option!(manifest_path_set, add_command, &manifest_path);
                        add_command.status()?;
                    }
                }
            }
        }
        Ok(())
    } else {
        Err(anyhow!("cargo-update failed"))
    }
}

fn get_manifest_path(manifest_path_argument: Option<PathBuf>) -> Result<PathBuf> {
    let Some(manifest_path) = manifest_path_argument else {
        return find_manifest_path()
    };

    if !manifest_path.exists() {
        return Err(anyhow!("manifest path `{}` does not exist", manifest_path.display()))
    }

    if manifest_path.is_dir() {
        return Err(anyhow!("manifest path `{}` is a directory but expected a file", manifest_path.display()))
    }

    if !manifest_path.ends_with(MANIFEST_FILE_NAME) {
        return Err(anyhow!("the manifest-path must be a path to a `{}` file: `{}`", MANIFEST_FILE_NAME, manifest_path.display()))
    }

    Ok(manifest_path)
}

fn find_manifest_path() -> Result<PathBuf> {
    let cwd = env::current_dir()?;
    for dir in cwd.ancestors() {
        let manifest_path = dir.join(MANIFEST_FILE_NAME);
        if manifest_path.exists() {
            return Ok(manifest_path)
        }
    }
    Err(anyhow!("could not find `{}` in `{}` or any parent directory", MANIFEST_FILE_NAME, cwd.display()))
}

fn get_dependencies(cargo_toml: &Document<String>) -> HashMap<String, Dependency> {
    let mut toml_packages = HashMap::new();
    if let Some(dependencies) = get_toml_table!(cargo_toml, DEPENDENCIES_KEY) {
        for (key, value) in dependencies.get_values() {
            if let Some(key) = key.first() {
                let mut dependency = Dependency::default();
                if let Some(value) = value.as_inline_table() {
                    if let Some(version) = get_toml_str!(value, VERSION_KEY)
                        && let Ok(version) = Version::parse(version)
                    {
                        dependency.version = Some(version);
                    }
                    if let Some(features) = get_toml_array!(value, FEATURES_KEY) {
                        let mut dependency_features = Vec::new();
                        for feature in features {
                            if let Some(feature) = feature.as_str() {
                                dependency_features.push(feature.to_owned());
                            }
                        }
                        dependency.features = Some(dependency_features);
                    }
                } else if let Some(value) = value.as_str()
                    && let Ok(version) = Version::parse(value)
                {
                    dependency.version = Some(version);
                }
                toml_packages.insert(key.get().to_owned(), dependency);
            }
        }
    }
    toml_packages
}
