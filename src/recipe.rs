use crate::Skeleton;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub skeleton: Skeleton,
}

pub struct TargetArgs {
    pub benches: bool,
    pub tests: bool,
    pub examples: bool,
    pub all_targets: bool,
}

pub enum CommandArg {
    Build,
    Check,
    Clippy,
    Zigbuild,
    NoBuild,
}

pub struct CookArgs {
    pub profile: OptimisationProfile,
    pub command: CommandArg,
    pub default_features: DefaultFeatures,
    pub all_features: AllFeatures,
    pub features: Option<HashSet<String>>,
    pub unstable_features: Option<HashSet<String>>,
    pub target: Option<Vec<String>>,
    pub target_dir: Option<PathBuf>,
    pub target_args: TargetArgs,
    pub manifest_path: Option<PathBuf>,
    pub package: Option<Vec<String>>,
    pub workspace: bool,
    pub offline: bool,
    pub locked: bool,
    pub frozen: bool,
    pub verbose: bool,
    pub timings: bool,
    pub no_std: bool,
    pub bin: Option<Vec<String>>,
    pub bins: bool,
    pub no_build: bool,
    pub jobs: Option<u16>,
}

impl Recipe {
    pub fn prepare(base_path: PathBuf, member: Option<String>) -> Result<Self, anyhow::Error> {
        let skeleton = Skeleton::derive(base_path, member)?;
        Ok(Recipe { skeleton })
    }

    pub fn cook(&self, args: CookArgs) -> Result<(), anyhow::Error> {
        let current_directory = std::env::current_dir()?;
        self.skeleton
            .build_minimum_project(&current_directory, args.no_std)?;
        if args.no_build {
            return Ok(());
        }
        build_dependencies(&args);
        remove_compiled_dummies(&self.skeleton, &args)
            .context("Failed to clean up dummy compilation artifacts.")?;
        Ok(())
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum OptimisationProfile {
    Release,
    Debug,
    Other(String),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DefaultFeatures {
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum AllFeatures {
    Enabled,
    Disabled,
}

fn build_dependencies(args: &CookArgs) {
    let CookArgs {
        command: command_arg,
        default_features,
        all_features,
        features,
        target_args,
        package,
        workspace,
        verbose,
        timings,
        bin,
        no_std: _no_std,
        bins,
        no_build: _no_build,
        jobs,
        profile: _,
        unstable_features: _,
        target: _,
        target_dir: _,
        manifest_path: _,
        offline: _,
        frozen: _,
        locked: _,
    } = args;
    let mut command = cargo();
    let command_with_args = match command_arg {
        CommandArg::Build => command.arg("build"),
        CommandArg::Check => command.arg("check"),
        CommandArg::Clippy => command.arg("clippy"),
        CommandArg::Zigbuild => command.arg("zigbuild"),
        CommandArg::NoBuild => return,
    };
    locate_artifacts(command_with_args, args);
    if default_features == &DefaultFeatures::Disabled {
        command_with_args.arg("--no-default-features");
    }
    if let Some(features) = features {
        let feature_flag = features.iter().cloned().collect::<Vec<String>>().join(",");
        command_with_args.arg("--features").arg(feature_flag);
    }
    if all_features == &AllFeatures::Enabled {
        command_with_args.arg("--all-features");
    }
    if target_args.benches {
        command_with_args.arg("--benches");
    }
    if target_args.tests {
        command_with_args.arg("--tests");
    }
    if target_args.examples {
        command_with_args.arg("--examples");
    }
    if target_args.all_targets {
        command_with_args.arg("--all-targets");
    }
    if let Some(package) = package {
        for package in package {
            command_with_args.arg("--package").arg(package);
        }
    }
    if let Some(binary_target) = bin {
        for binary_target in binary_target {
            command_with_args.arg("--bin").arg(binary_target);
        }
    }
    if *workspace {
        command_with_args.arg("--workspace");
    }
    if *verbose {
        command_with_args.arg("--verbose");
    }
    if *timings {
        command_with_args.arg("--timings");
    }
    if *bins {
        command_with_args.arg("--bins");
    }

    if let Some(count) = jobs {
        command_with_args.arg("--jobs").arg(count.to_string());
    }

    execute_command(command_with_args);
}

/// Cargo cannot tell the dummies from the real sources that replace them, so it would
/// reuse what the dummies compiled to.
fn remove_compiled_dummies(skeleton: &Skeleton, args: &CookArgs) -> Result<(), anyhow::Error> {
    let packages = skeleton.package_names()?;
    if packages.is_empty() {
        return Ok(());
    }
    let mut command = cargo();
    command.arg("clean");
    for package in packages {
        command.arg("--package").arg(package);
    }
    locate_artifacts(&mut command, args);
    let status = command.status()?;
    anyhow::ensure!(status.success(), "`cargo clean` failed: {status}");
    Ok(())
}

/// Flags that decide where cargo keeps artifacts and how it reads the workspace.
fn locate_artifacts(command: &mut Command, args: &CookArgs) {
    match &args.profile {
        OptimisationProfile::Release => {
            command.arg("--release");
        }
        OptimisationProfile::Debug => {}
        OptimisationProfile::Other(custom_profile) => {
            command.arg("--profile").arg(custom_profile);
        }
    }
    for unstable_feature in args.unstable_features.iter().flatten() {
        command.arg("-Z").arg(unstable_feature);
    }
    for target in args.target.iter().flatten() {
        command.arg("--target").arg(target);
    }
    if let Some(target_dir) = &args.target_dir {
        command.arg("--target-dir").arg(target_dir);
    }
    if let Some(manifest_path) = &args.manifest_path {
        command.arg("--manifest-path").arg(manifest_path);
    }
    if args.offline {
        command.arg("--offline");
    }
    if args.frozen {
        command.arg("--frozen");
    }
    if args.locked {
        command.arg("--locked");
    }
}

fn cargo() -> Command {
    let cargo_path = std::env::var("CARGO").expect("The `CARGO` environment variable was not set. This is unexpected: it should always be provided by `cargo` when invoking a custom sub-command, allowing `cargo-chef` to correctly detect which toolchain should be used. Please file a bug.");
    Command::new(cargo_path)
}

fn execute_command(command: &mut Command) {
    let mut child = command
        .envs(std::env::vars())
        .spawn()
        .expect("Failed to execute process");

    let exit_status = child.wait().expect("Failed to run command");

    if !exit_status.success() {
        match exit_status.code() {
            Some(code) => panic!("Exited with status code: {}", code),
            None => panic!("Process terminated by signal"),
        }
    }
}
