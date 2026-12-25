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
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use super::Package;
use super::roles::EdgeKind;
use crate::util::tsv;

pub(super) const LEDGER: &str = "docs/work/name-handling/ownership/crate-layers.tsv";
/// The directory of the pinned BIG-IP checkouts, whose crates have no row.
const COMPANIONS: &str = ".deps";
/// The directory of vendored third-party crates, which have no row either.
const VENDORED: &str = "rust/vendor";
pub(super) const EXCEPTIONS: &str = "docs/work/name-handling/ownership/crate-layer-exceptions.tsv";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Vocabulary,
    Generic,
    Surface,
    Domain,
    Adapter,
    Tool,
    Entry,
    Test,
}

pub(super) struct Position<'a> {
    level: u8,
    group: &'a str,
    rank: u16,
    role: Role,
}

pub(super) fn parse(text: &str) -> Result<BTreeMap<&str, Position<'_>>> {
    let mut ledger = BTreeMap::new();
    for row in tsv::rows(text) {
        let fields: Vec<_> = tsv::fields(row).collect();
        let [name, group, rank, role] = fields.as_slice() else {
            bail!("{LEDGER}: invalid row {row}");
        };
        let level = match *group {
            "4a" | "4b" => 4,
            "6-db" | "6-domain" | "6-loader" => 6,
            "0" | "1" | "2" | "3" | "5" | "7" | "8" | "9" | "10" | "11" => group.parse()?,
            _ => bail!("{LEDGER}: unknown layer in {row}"),
        };
        let rank = rank
            .parse()
            .with_context(|| format!("{LEDGER}: invalid rank in {row}"))?;
        let role = match *role {
            "vocabulary" => Role::Vocabulary,
            "generic" => Role::Generic,
            "surface" => Role::Surface,
            "domain" => Role::Domain,
            "adapter" => Role::Adapter,
            "tool" => Role::Tool,
            "entry" => Role::Entry,
            "test" => Role::Test,
            _ => bail!("{LEDGER}: unknown role in {row}"),
        };
        let position = Position {
            level,
            group,
            rank,
            role,
        };
        ensure!(!name.is_empty(), "{LEDGER}: empty crate name");
        ensure!(
            ledger.insert(*name, position).is_none(),
            "{LEDGER}: duplicate {name}"
        );
    }
    Ok(ledger)
}

fn is_external(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == COMPANIONS)
        || path
            .parent()
            .is_some_and(|parent| parent.ends_with(VENDORED))
}

pub(super) fn coverage(
    packages: &BTreeMap<&str, &Package>,
    ledger: &BTreeMap<&str, Position<'_>>,
) -> Vec<String> {
    let mut problems: Vec<_> = packages
        .keys()
        .filter(|name| !ledger.contains_key(*name))
        .map(|name| format!("{name} has no row in {LEDGER}"))
        .chain(
            ledger
                .keys()
                .filter(|name| !packages.contains_key(*name))
                .map(|name| format!("{LEDGER}: {name} names no crate; remove its row")),
        )
        .collect();
    for package in packages.values() {
        for dependency in package.dependencies.iter().filter(|dependency| {
            dependency
                .path
                .as_ref()
                .is_some_and(|path| !is_external(path))
        }) {
            if !packages.contains_key(dependency.name.as_str()) {
                problems.push(format!(
                    "{} -> {} has a path dependency outside the audited workspaces",
                    package.name, dependency.name
                ));
            }
        }
    }
    problems
}

pub(super) fn exception_problems(text: &str, actual: &BTreeSet<String>) -> Result<Vec<String>> {
    let mut known = BTreeSet::new();
    for row in tsv::rows(text) {
        let fields: Vec<_> = tsv::fields(row).collect();
        let [rule, from, to, kind, detail, item] = fields.as_slice() else {
            bail!("{EXCEPTIONS}: invalid row {row}");
        };
        ensure!(
            fields.iter().all(|field| !field.is_empty())
                && item.parse::<u16>().is_ok_and(|number| number > 0),
            "{EXCEPTIONS}: exception needs five key fields and a plan item in {row}"
        );
        let key = tsv::record([*rule, *from, *to, *kind, *detail]);
        ensure!(known.insert(key), "{EXCEPTIONS}: duplicate exception {row}");
    }
    Ok(actual
        .difference(&known)
        .map(|row| format!("{EXCEPTIONS}: unlisted violation (append owning item): {row}"))
        .chain(
            known
                .difference(actual)
                .map(|row| format!("{EXCEPTIONS}: remove stale exception: {row}")),
        )
        .collect())
}

pub(super) fn violations(
    packages: &BTreeMap<&str, &Package>,
    ledger: &BTreeMap<&str, Position<'_>>,
) -> BTreeSet<String> {
    let mut violations = BTreeSet::new();
    for (&name, package) in packages {
        let Some(from) = ledger.get(name) else {
            continue;
        };
        for dependency in package.dependencies.iter().filter(|dep| dep.path.is_some()) {
            let target = dependency.name.as_str();
            let kind = EdgeKind::of(dependency.kind.as_deref());
            // Cargo permits tests to enable a feature on their own package.
            if kind == EdgeKind::Dev && target == name {
                continue;
            }
            let (Some(to), Some(target_package)) = (ledger.get(target), packages.get(target))
            else {
                continue;
            };
            let mut record = |rule, detail| {
                violations.insert(tsv::record([rule, name, target, kind.label(), detail]));
            };
            if to.level > from.level || (to.group == from.group && to.rank >= from.rank) {
                record("rank", "-");
            } else if to.level == from.level && to.group != from.group {
                record("sibling", "-");
            }
            if from.group == "6-loader" && to.level == 5 {
                record("loader-backend", "-");
            }
            if matches!(from.role, Role::Vocabulary | Role::Generic) && to.role == Role::Surface {
                record("generic-surface", "-");
            }
            if target_package.is_binary_dependency() {
                record("binary", "-");
            }
            if target == "tcl-lsp-server" && from.level != 11 {
                record("server-library", "-");
            }
            if from.level == 7 {
                for domain in domains_under(target, packages, ledger) {
                    record("feature-domain", domain);
                }
            }
        }
    }
    violations
}

/// A direct dev edge can expose a domain to feature tests. Its destination's
/// own dev-dependencies are outside that cone, just as in Cargo.
fn domains_under<'a>(
    target: &'a str,
    packages: &BTreeMap<&str, &'a Package>,
    ledger: &BTreeMap<&str, Position<'_>>,
) -> BTreeSet<&'a str> {
    let mut pending = vec![target];
    let mut visited = BTreeSet::new();
    let mut domains = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !visited.insert(name) {
            continue;
        }
        // The overview places f5-xc among tools, but rule 5 names it too.
        if name == "f5-xc" || ledger.get(name).is_some_and(|row| row.role == Role::Domain) {
            domains.insert(name);
        }
        if let Some(package) = packages.get(name) {
            pending.extend(
                package
                    .dependencies
                    .iter()
                    .filter(|dep| dep.path.is_some() && EdgeKind::of(dep.kind.as_deref()).links())
                    .map(|dep| dep.name.as_str()),
            );
        }
    }
    domains
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rank_gate_checks_aliases_equal_ranks_dev_edges_and_coverage() {
        let packages: Vec<Package> = serde_json::from_str(
            r#"[
                {"name":"feature","dependencies":[
                    {"name":"peer","path":"peer","rename":"other"},
                    {"name":"server","path":"server","kind":"dev"},
                    {"name":"foundation","path":"foundation","kind":"build"}
                ]},
                {"name":"peer","dependencies":[]},
                {"name":"server","dependencies":[]},
                {"name":"foundation","dependencies":[]},
                {"name":"missing","dependencies":[]}
            ]"#,
        )
        .unwrap();
        let graph = packages.iter().map(|p| (p.name.as_str(), p)).collect();
        let ledger = parse("feature\t7\t1\tgeneric\npeer\t7\t1\tgeneric\nserver\t10\t1\tentry\nfoundation\t0\t1\tvocabulary").unwrap();
        assert_eq!(
            coverage(&graph, &ledger),
            [format!("missing has no row in {LEDGER}")]
        );
        assert_eq!(
            violations(&graph, &ledger),
            BTreeSet::from([
                "rank\tfeature\tpeer\tnormal\t-".to_owned(),
                "rank\tfeature\tserver\tdev\t-".to_owned()
            ])
        );
    }

    #[test]
    fn a_waiver_for_a_dev_edge_cannot_cover_a_new_normal_edge() {
        let known = "rank\tfeature\tpeer\tdev\t-\t315";
        let actual = BTreeSet::from(["rank\tfeature\tpeer\tnormal\t-".to_owned()]);
        assert_eq!(
            exception_problems(known, &actual).unwrap(),
            [
                format!(
                    "{EXCEPTIONS}: unlisted violation (append owning item): rank\tfeature\tpeer\tnormal\t-"
                ),
                format!("{EXCEPTIONS}: remove stale exception: rank\tfeature\tpeer\tdev\t-"),
            ]
        );
    }
}
