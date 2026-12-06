// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::util::write_if_changed;

mod features;
mod hidden_api;
mod ranks;
mod roles;
mod salsa_paths;
mod value_driver;

const LEGACY_PROTECTED: &[&str] = &[
    "tcl-unit",
    "tcl-codegen",
    "tcl-compile",
    "tcl-db",
    "tcl-bigip-schema",
    "tcl-source",
    "tcl-names",
    "tcl-values",
    "tcl-model",
    "tcl-ir",
    "tcl-binding",
    "tcl-lowering",
    "tcl-analysis",
    "tcl-native-plan",
    "tcl-optimiser",
    "tcl-diagnostics",
];

#[derive(Deserialize)]
struct Config {
    bans: Bans,
}
#[derive(Deserialize)]
struct Bans {
    deny: Vec<toml::Spanned<Ban>>,
}
#[derive(Deserialize)]
struct Ban {
    name: String,
}
#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}
#[derive(Deserialize)]
struct Package {
    name: String,
    dependencies: Vec<Dependency>,
    #[serde(default)]
    manifest_path: PathBuf,
    #[serde(default)]
    features: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    targets: Vec<Target>,
}

impl Package {
    fn is_binary_dependency(&self) -> bool {
        if matches!(
            self.name.as_str(),
            "tcl-cli" | "f5-cli" | "tcl-mcp" | "tcl-vm-cli"
        ) {
            return true;
        }
        let kinds = || {
            self.targets
                .iter()
                .flat_map(|target| target.kind.iter().map(String::as_str))
        };
        kinds().any(|kind| kind == "bin")
            && !kinds().any(|kind| {
                matches!(
                    kind,
                    "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
                )
            })
    }
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
    path: Option<PathBuf>,
    rename: Option<String>,
    #[serde(default)]
    features: Vec<String>,
}

const ANALYSIS_FOUNDATION_OWNERS: &[&str] = &[
    "tcl-binding",
    "tcl-cmd-core",
    "tcl-core-types",
    "tcl-dialect",
    "tcl-expr",
    "tcl-ir",
    "tcl-lexer",
    "tcl-lowering",
    "tcl-model",
    "tcl-names",
    "tcl-native-model",
    "tcl-registry",
    "tcl-runtime-api",
    "tcl-source",
    "tcl-syntax",
    "tcl-values",
];

const NATIVE_PLAN_FOUNDATION_OWNERS: &[&str] = &[
    "tcl-analysis",
    "tcl-binding",
    "tcl-bytecode-tables",
    "tcl-core-types",
    "tcl-dialect",
    "tcl-lexer",
    "tcl-lowering",
    "tcl-model",
    "tcl-names",
    "tcl-native-model",
    "tcl-registry",
    "tcl-runtime-api",
    "tcl-source",
    "tcl-syntax",
    "tcl-values",
];

const OPTIMISER_FOUNDATION_OWNERS: &[&str] = &[
    "tcl-analysis",
    "tcl-binding",
    "tcl-cmd-core",
    "tcl-core-types",
    "tcl-dialect",
    "tcl-expr",
    "tcl-ir",
    "tcl-lexer",
    "tcl-lowering",
    "tcl-model",
    "tcl-names",
    "tcl-native-model",
    "tcl-registry",
    "tcl-runtime-api",
    "tcl-source",
    "tcl-syntax",
    "tcl-unit",
    "tcl-values",
];

const DIAGNOSTICS_FOUNDATION_OWNERS: &[&str] = &[
    "tcl-analysis",
    "tcl-binding",
    "tcl-cmd-core",
    "tcl-core-types",
    "tcl-dialect",
    "tcl-expr",
    "tcl-ir",
    "tcl-lexer",
    "tcl-lowering",
    "tcl-model",
    "tcl-names",
    "tcl-native-model",
    "tcl-regex",
    "tcl-registry",
    "tcl-runtime-api",
    "tcl-source",
    "tcl-syntax",
    "tcl-unit",
    "tcl-values",
];

/// The workspace crates a foundation crate may depend on, or `None` for a
/// crate with no foundation owner list.
fn foundation_owners(package: &str) -> Option<&'static [&'static str]> {
    match package {
        "tcl-bigip-schema" => Some(&["tcl-dialect"]),
        "tcl-native-model" => Some(&[
            "tcl-cmd-core",
            "tcl-core-types",
            "tcl-dialect",
            "tcl-lexer",
            "tcl-runtime-api",
            "tcl-syntax",
        ]),
        "tcl-source" => Some(&["tcl-core-types", "tcl-dialect", "tcl-lexer", "tcl-syntax"]),
        "tcl-names" => Some(&[
            "tcl-core-types",
            "tcl-dialect",
            "tcl-lexer",
            "tcl-native-model",
            "tcl-registry",
            "tcl-runtime-api",
            "tcl-syntax",
        ]),
        "tcl-values" => Some(&[
            "tcl-dialect",
            "tcl-expr",
            "tcl-lexer",
            "tcl-names",
            "tcl-native-model",
            "tcl-registry",
            "tcl-runtime-api",
            "tcl-source",
            "tcl-syntax",
        ]),
        "tcl-source-store" => Some(&["tcl-cmd-core", "tcl-dialect", "tcl-platform"]),
        "tcl-model" => Some(&[
            "tcl-cmd-core",
            "tcl-core-types",
            "tcl-dialect",
            "tcl-lexer",
            "tcl-names",
            "tcl-native-model",
            "tcl-registry",
            "tcl-runtime-api",
            "tcl-source",
            "tcl-syntax",
            "tcl-values",
        ]),
        "tcl-ir" => Some(&[
            "tcl-core-types",
            "tcl-dialect",
            "tcl-expr",
            "tcl-lexer",
            "tcl-model",
            "tcl-names",
            "tcl-native-model",
            "tcl-registry",
            "tcl-runtime-api",
            "tcl-source",
            "tcl-syntax",
        ]),
        "tcl-binding" => Some(&[
            "tcl-cmd-core",
            "tcl-core-types",
            "tcl-dialect",
            "tcl-expr",
            "tcl-ir",
            "tcl-lexer",
            "tcl-model",
            "tcl-names",
            "tcl-native-model",
            "tcl-regex",
            "tcl-registry",
            "tcl-runtime-api",
            "tcl-source",
            "tcl-syntax",
            "tcl-values",
        ]),
        "tcl-lowering" => Some(&[
            "tcl-binding",
            "tcl-cmd-core",
            "tcl-core-types",
            "tcl-dialect",
            "tcl-expr",
            "tcl-ir",
            "tcl-lexer",
            "tcl-model",
            "tcl-names",
            "tcl-native-model",
            "tcl-registry",
            "tcl-runtime-api",
            "tcl-source",
            "tcl-syntax",
            "tcl-values",
        ]),
        "tcl-analysis" => Some(ANALYSIS_FOUNDATION_OWNERS),
        "tcl-native-plan" => Some(NATIVE_PLAN_FOUNDATION_OWNERS),
        "tcl-optimiser" => Some(OPTIMISER_FOUNDATION_OWNERS),
        "tcl-diagnostics" => Some(DIAGNOSTICS_FOUNDATION_OWNERS),
        _ => None,
    }
}

fn foundation_violations(packages: &[Package]) -> Vec<String> {
    let mut violations = Vec::new();
    for package in packages {
        let allowed = foundation_owners(&package.name);
        for dependency in &package.dependencies {
            if allowed.is_some_and(|owners| {
                !(owners.contains(&dependency.name.as_str())
                    || (matches!(
                        package.name.as_str(),
                        "tcl-source" | "tcl-native-model" | "tcl-values" | "tcl-model"
                    ) && dependency.kind.as_deref() == Some("dev")
                        && dependency.name == "tcl-test-support"))
                    && packages
                        .iter()
                        .any(|candidate| candidate.name == dependency.name)
            }) {
                violations.push(format!(
                    "{} -> {} is outside its foundation owners",
                    package.name, dependency.name
                ));
            }
        }
    }
    violations.sort_unstable();
    violations.dedup();
    violations
}

/// Every workspace `make rust-deny` audits: one per tracked `Cargo.lock`.
fn workspaces(root: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "ls-files",
            "-z",
            "--",
            ":(glob)**/Cargo.lock",
            ":(exclude)docs/work/name-handling/scratchpad-mirror/**",
        ])
        .output()
        .context("list tracked Cargo.lock files")?;
    ensure!(output.status.success(), "git ls-files failed");
    let manifests: Vec<String> = String::from_utf8(output.stdout)?
        .split('\0')
        .filter_map(|lock| lock.strip_suffix("Cargo.lock"))
        .map(|directory| format!("{directory}Cargo.toml"))
        .collect();
    ensure!(!manifests.is_empty(), "no tracked Cargo.lock files");
    Ok(manifests)
}

fn packages(root: &Path, manifest: &str) -> Result<Vec<Package>> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--locked",
            "--manifest-path",
            manifest,
        ])
        .output()
        .with_context(|| format!("read Cargo dependency graph for {manifest}"))?;
    ensure!(
        output.status.success(),
        "{manifest}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice::<Metadata>(&output.stdout)?.packages)
}

/// Move the former handwritten crate bans into the generated block, retaining
/// other entries outside it. The spans include each inline table but not its
/// separating comma.
fn migrate_legacy_bans(deny: &str) -> Result<String> {
    let generated = deny
        .find(roles::BEGIN)
        .context("deny.toml has no crate-layer block")?;
    let config: Config = toml::from_str(deny)?;
    let mut migrated = deny.to_owned();
    for ban in config.bans.deny.iter().rev() {
        let span = ban.span();
        if span.start >= generated || !LEGACY_PROTECTED.contains(&ban.get_ref().name.as_str()) {
            continue;
        }
        let start = deny[..span.start]
            .rfind('\n')
            .map_or(0, |offset| offset + 1);
        let end = span.end
            + deny[span.end..]
                .find('\n')
                .context("crate-layer ban has no ending line")?;
        ensure!(
            deny[start..span.start].trim().is_empty() && deny[span.end..end].trim() == ",",
            "deny.toml: cannot migrate the {} wrapper entry",
            ban.get_ref().name
        );
        migrated.replace_range(start..=end, "");
    }
    Ok(migrated.replace(
        "# Analysis layers may enter through the listed wrappers. The xtask crate-layer\n\
         # gate checks workspace edges with this same policy before the full deny audit.\n\
         # The registry core, the command surfaces and tcl-catalogue are protected by\n\
         # the generated block at the end, whose wrappers are each crate's parents that\n\
         # docs/work/name-handling/ownership/crate-roles.tsv allows; the gate also\n\
         # checks the edge kind, which cargo-deny cannot.",
        "# The generated crate-layer wrappers list each dependency's current parents.\n\
         # xtask checks the ledgers, edge kinds and features before the full deny audit.",
    ))
}

/// Cargo-deny can represent permitted parent names, including currently
/// ratcheted edges. Cargo-deny also sees self-dev dependencies as parents.
/// xtask checks the individual kinds and features first.
fn dependency_wrappers(
    packages: &[Package],
    mut wrappers: BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, BTreeSet<String>> {
    for package in packages {
        for dep in package.dependencies.iter().filter(|dep| dep.path.is_some()) {
            wrappers
                .entry(dep.name.clone())
                .or_default()
                .insert(package.name.clone());
        }
    }
    wrappers
}

fn codegen_normal_dependencies(packages: &BTreeMap<&str, &Package>) -> Vec<String> {
    let mut pending = vec!["tcl-codegen"];
    let mut seen = BTreeSet::new();
    let mut errors = Vec::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name) {
            continue;
        }
        if matches!(name, "tcl-unit" | "tcl-diagnostics" | "tcl-optimiser") {
            errors.push(format!("tcl-codegen: normal dependencies reach {name}"));
        }
        if let Some(package) = packages.get(name) {
            pending.extend(
                package
                    .dependencies
                    .iter()
                    .filter(|dep| dep.path.is_some() && dep.kind.is_none())
                    .map(|dep| dep.name.as_str()),
            );
        }
    }
    errors
}

pub(super) fn run(root: &Path, write: bool) -> Result<ExitCode> {
    let mut graph = Vec::new();
    for manifest in workspaces(root)? {
        graph.extend(packages(root, &manifest)?);
    }
    let by_name: BTreeMap<_, _> = graph
        .iter()
        .map(|package| (package.name.as_str(), package))
        .collect();
    ensure!(
        graph.len() == by_name.len(),
        "duplicate Cargo package name in the audited workspaces"
    );

    let layers_text = fs::read_to_string(root.join(ranks::LEDGER))?;
    let exceptions = fs::read_to_string(root.join(ranks::EXCEPTIONS))?;
    let ledger = ranks::parse(&layers_text)?;
    let mut errors = ranks::coverage(&by_name, &ledger);
    errors.extend(codegen_normal_dependencies(&by_name));
    let mut violations = ranks::violations(&by_name, &ledger);
    violations.extend(features::violations(&by_name));
    violations.extend(salsa_paths::violations(root, &graph)?);
    errors.extend(ranks::exception_problems(&exceptions, &violations)?);

    errors.extend(foundation_violations(&graph));
    errors.extend(value_driver::problems(root)?);
    errors.extend(hidden_api::problems(&graph)?);
    let roles_text = fs::read_to_string(root.join(roles::ROLES))?;
    let known_text = fs::read_to_string(root.join(roles::KNOWN))?;
    let report = roles::check(
        &graph,
        &roles::parse_roles(&roles_text)?,
        &roles::parse_known(&known_text)?,
    );
    errors.extend(report.problems);
    let wrappers = dependency_wrappers(&graph, report.wrappers);
    let write_deny = write && errors.is_empty();
    errors.extend(check_deny(root, write_deny, &wrappers)?);

    for error in &errors {
        eprintln!("crate-layer: {error}");
    }
    if errors.is_empty() {
        println!(
            "crate-layer: OK ({} crates, {} generated bans, {} current exceptions)",
            graph.len(),
            wrappers.len(),
            violations.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

fn check_deny(
    root: &Path,
    write: bool,
    wrappers: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Option<String>> {
    let path = root.join("deny.toml");
    let deny = fs::read_to_string(&path)?;
    let migrated = migrate_legacy_bans(&deny)?;
    let stale = roles::stale_block(&deny, wrappers)?;
    if migrated == deny && stale.is_none() {
        return Ok(None);
    }
    if write {
        if write_if_changed(&path, roles::rewrite(&migrated, wrappers)?)? {
            println!("crate-layer: wrote deny.toml's generated block");
        }
        return Ok(None);
    }
    Ok(stale.or_else(|| Some(
        "deny.toml still has handwritten crate-layer bans; run `cargo xtask crate-layer --write`".to_owned()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_regeneration_replaces_old_crate_wrappers_only_once() {
        let deny = format!(
            r#"[bans]
deny = [
    {{ name = "tcl-source", wrappers = ["old-parent"] }},
    {{ name = "external", wrappers = ["unrelated"] }},
{begin}
    {{ name = "tcl-registry", wrappers = ["old-parent"] }},
    # END crate-layer
]
"#,
            begin = roles::BEGIN,
        );
        let wrappers = BTreeMap::from([(
            "tcl-source".to_owned(),
            BTreeSet::from(["new-parent".to_owned()]),
        )]);
        let migrated = migrate_legacy_bans(&deny).unwrap();
        let generated = roles::rewrite(&migrated, &wrappers).unwrap();
        assert!(generated.contains(r#"{ name = "external", wrappers = ["unrelated"] }"#));
        assert_eq!(generated.matches(r#"name = "tcl-source""#).count(), 1);
        assert!(!generated.contains("old-parent"));
        assert_eq!(migrate_legacy_bans(&generated).unwrap(), generated);
        assert_eq!(roles::rewrite(&generated, &wrappers).unwrap(), generated);
    }

    #[test]
    fn source_schema_and_native_model_keep_their_foundation_boundary() {
        let graph = r#"{"packages":[
            {"name":"tcl-source","dependencies":[{"name":"tcl-registry"}]},
            {"name":"tcl-bigip-schema","dependencies":[{"name":"tcl-registry"}]},
            {"name":"tcl-native-model","dependencies":[{"name":"tcl-registry"}]},
            {"name":"tcl-registry","dependencies":[]}
        ]}"#;
        let metadata: Metadata = serde_json::from_str(graph).unwrap();
        assert_eq!(
            foundation_violations(&metadata.packages),
            [
                "tcl-bigip-schema -> tcl-registry is outside its foundation owners",
                "tcl-native-model -> tcl-registry is outside its foundation owners",
                "tcl-source -> tcl-registry is outside its foundation owners",
            ]
        );
    }
}
