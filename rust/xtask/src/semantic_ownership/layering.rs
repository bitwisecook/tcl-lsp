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
use std::path::Path;
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

mod roles;

const PROTECTED: &[&str] = &[
    "tcl-compiler",
    "tcl-codegen",
    "tcl-lsp-core",
    "tcl-lsp-db",
    "tcl-bigip-schema",
    "tcl-source",
    "tcl-names",
    "tcl-values",
    "tcl-model",
];

#[derive(Deserialize)]
struct Config {
    bans: Bans,
}
#[derive(Deserialize)]
struct Bans {
    deny: Vec<Ban>,
}
#[derive(Deserialize)]
struct Ban {
    name: String,
    #[serde(default)]
    wrappers: BTreeSet<String>,
}
#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}
#[derive(Deserialize)]
struct Package {
    name: String,
    dependencies: Vec<Dependency>,
}
#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
}

fn violations(packages: &[Package], policy: &BTreeMap<&str, &BTreeSet<String>>) -> Vec<String> {
    let mut violations = Vec::new();
    for package in packages {
        let allowed: Option<&[&str]> = match package.name.as_str() {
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
            "tcl-model" => Some(&[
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
            _ => None,
        };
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
            if policy
                .get(dependency.name.as_str())
                .is_some_and(|wrappers| !wrappers.contains(&package.name))
            {
                violations.push(format!(
                    "{} -> {} is outside the declared layers",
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

pub(super) fn run(root: &Path, write: bool) -> Result<ExitCode> {
    let deny_path = root.join("deny.toml");
    let mut deny = fs::read_to_string(&deny_path)?;
    let config: Config = toml::from_str(&deny)?;
    let mut policy = BTreeMap::new();
    for ban in &config.bans.deny {
        if PROTECTED.contains(&ban.name.as_str()) {
            ensure!(
                !ban.wrappers.is_empty(),
                "{} needs cargo-deny wrappers",
                ban.name
            );
            ensure!(
                policy.insert(ban.name.as_str(), &ban.wrappers).is_none(),
                "duplicate crate layer for {}",
                ban.name
            );
        }
    }
    ensure!(
        policy.len() == PROTECTED.len(),
        "deny.toml is missing protected crate layers"
    );

    let mut graph = Vec::new();
    for manifest in workspaces(root)? {
        graph.extend(packages(root, &manifest)?);
    }
    let mut errors = violations(&graph, &policy);

    let roles_text = fs::read_to_string(root.join(roles::ROLES))?;
    let known_text = fs::read_to_string(root.join(roles::KNOWN))?;
    let report = roles::check(
        &graph,
        &roles::parse_roles(&roles_text)?,
        &roles::parse_known(&known_text)?,
    );
    errors.extend(report.problems);
    if write {
        let rewritten = roles::rewrite(&deny, &report.wrappers)?;
        if rewritten != deny {
            fs::write(&deny_path, &rewritten)?;
            println!("crate-layer: wrote deny.toml's generated block");
            deny = rewritten;
        }
    }
    errors.extend(roles::stale_block(&deny, &report.wrappers)?);

    for error in &errors {
        eprintln!("crate-layer: {error}");
    }
    if errors.is_empty() {
        println!(
            "crate-layer: OK ({} hand-kept and {} generated protected crates, {} crates with roles)",
            policy.len(),
            report.wrappers.len(),
            graph.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upward_edge_is_rejected_even_through_a_dependency_alias() {
        let graph = r#"{"packages":[
            {"name":"tcl-lexer","dependencies":[{"name":"tcl-lsp-core","rename":"formatter"}]},
            {"name":"tcl-lsp-server","dependencies":[{"name":"tcl-lsp-core"}]}
        ]}"#;
        let metadata: Metadata = serde_json::from_str(graph).unwrap();
        let wrappers = BTreeSet::from(["tcl-lsp-server".to_owned()]);
        let policy = BTreeMap::from([("tcl-lsp-core", &wrappers)]);
        assert_eq!(
            violations(&metadata.packages, &policy),
            ["tcl-lexer -> tcl-lsp-core is outside the declared layers"]
        );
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
            violations(&metadata.packages, &BTreeMap::new()),
            [
                "tcl-bigip-schema -> tcl-registry is outside its foundation owners",
                "tcl-native-model -> tcl-registry is outside its foundation owners",
                "tcl-source -> tcl-registry is outside its foundation owners",
            ]
        );
    }
}
