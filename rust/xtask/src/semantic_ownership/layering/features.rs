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

use super::Package;
use super::roles::EdgeKind;
use crate::util::tsv;

pub(super) fn violations(packages: &BTreeMap<&str, &Package>) -> BTreeSet<String> {
    let production = production_features(packages);
    let mut violations = BTreeSet::new();
    for (&name, package) in packages {
        for dep in package
            .dependencies
            .iter()
            .filter(|dep| dep.path.is_some() && EdgeKind::of(dep.kind.as_deref()) == EdgeKind::Dev)
        {
            let target = dep.name.as_str();
            let Some(owner) = packages.get(target) else {
                continue;
            };
            for feature in &dep.features {
                if owner.features.contains_key(feature)
                    && !production.contains(&(target, feature.as_str()))
                {
                    violations.insert(tsv::record(["dev-feature", name, target, "dev", feature]));
                }
            }
        }
    }
    violations
}

fn production_features<'a>(
    packages: &BTreeMap<&'a str, &'a Package>,
) -> BTreeSet<(&'a str, &'a str)> {
    // Defaults are part of a package's production API even when its only
    // workspace consumer uses it for tests.
    let mut pending: Vec<_> = packages.keys().map(|name| (*name, "default")).collect();
    for package in packages.values() {
        for dep in package
            .dependencies
            .iter()
            .filter(|dep| dep.path.is_some() && EdgeKind::of(dep.kind.as_deref()).links())
        {
            pending.extend(
                dep.features
                    .iter()
                    .map(|feature| (dep.name.as_str(), feature.as_str())),
            );
        }
    }

    let mut production = BTreeSet::new();
    while let Some((name, feature)) = pending.pop() {
        let Some(package) = packages.get(name) else {
            continue;
        };
        let Some(activations) = package.features.get(feature) else {
            continue;
        };
        if !production.insert((name, feature)) {
            continue;
        }
        for activation in activations {
            if let Some((alias, forwarded)) = activation.split_once('/') {
                let alias = alias.trim_end_matches('?');
                pending.extend(
                    package
                        .dependencies
                        .iter()
                        .filter(|dep| {
                            dep.path.is_some()
                                && EdgeKind::of(dep.kind.as_deref()).links()
                                && dep.rename.as_deref().unwrap_or(&dep.name) == alias
                        })
                        .map(|dep| (dep.name.as_str(), forwarded)),
                );
            } else if !activation.starts_with("dep:") {
                pending.push((name, activation));
            }
        }
    }
    production
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_requested_only_for_tests_fails_even_on_a_self_dev_dependency() {
        let packages: Vec<Package> = serde_json::from_str(
            r#"[
                {"name":"tool","features":{"default":["runner/live"]},"dependencies":[
                    {"name":"loader","rename":"runner","path":"loader"}
                ]},
                {"name":"loader","features":{"live":[],"fixtures":[]},"dependencies":[
                    {"name":"loader","path":".","kind":"dev","features":["live","fixtures"]}
                ]}
            ]"#,
        )
        .unwrap();
        let graph = packages.iter().map(|p| (p.name.as_str(), p)).collect();
        assert_eq!(
            violations(&graph),
            BTreeSet::from(["dev-feature\tloader\tloader\tdev\tfixtures".to_owned()])
        );
    }
}
