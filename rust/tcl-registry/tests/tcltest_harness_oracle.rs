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

//! The C harness commands the `tcltest` executable adds to `tclsh` — and
//! that `package require tcltest` does not — held to a capture from the real
//! executables of every reference release
//! (`scripts/capture/tcltest_harness_surface.sh`).

use std::collections::{BTreeMap, BTreeSet};
use tcl_dialect::model::{Family, SurfaceQuery, surface_admits};
use tcl_registry::CommandRegistry;

const GOLDEN: &str = include_str!("fixtures/tcltest_harness.golden.tsv");
const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

/// Where the registry knowingly differs from the Linux capture.
const KNOWN: &[(&str, &str)] = &[
    ("testappverifierpresent", "Windows-only (tclWinTest.c)"),
    ("testhandlecount", "Windows-only (tclWinTest.c)"),
    (
        "testthread",
        "8.4 / 8.5 build unthreaded by default; the source registers it on every release",
    ),
    (
        "procbodytest::check",
        "the procbodytest package is not modelled",
    ),
    (
        "procbodytest::proc",
        "the procbodytest package is not modelled",
    ),
    (
        "tcl::procbodytest::check",
        "the procbodytest package is not modelled",
    ),
    (
        "tcl::procbodytest::proc",
        "the procbodytest package is not modelled",
    ),
    ("tcl::test::build-info", "not modelled"),
    (
        "tcl::mathfunc::T1",
        "harness math functions are not modelled",
    ),
    (
        "tcl::mathfunc::T2",
        "harness math functions are not modelled",
    ),
    (
        "tcl::mathfunc::T3",
        "harness math functions are not modelled",
    ),
];

fn harness_package(release: &str) -> &'static str {
    if release.starts_with('8') {
        "Tcltest"
    } else {
        "tcl::test"
    }
}

fn golden() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    GOLDEN
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .filter_map(|line| line.split_once('\t'))
        .map(|(name, releases)| (name, releases.split(',').collect()))
        .collect()
}

/// The releases at which `name` is a harness command: a spec gated by the
/// release's harness package whose surface admits it.
fn registry_releases(registry: &CommandRegistry, name: &str) -> BTreeSet<&'static str> {
    RELEASES
        .into_iter()
        .filter(|release| {
            let query = SurfaceQuery::core(Family::Tcl, release);
            registry.specs(name).iter().any(|spec| {
                spec.required_package == Some(harness_package(release))
                    && spec
                        .surface
                        .is_none_or(|rows| surface_admits(rows, Some(&query)))
            })
        })
        .collect()
}

#[test]
fn harness_commands_match_the_tcltest_executables() {
    let registry = CommandRegistry::build_default();
    let golden = golden();
    let modelled: BTreeSet<&str> = registry
        .command_names()
        .filter(|name| {
            registry
                .specs(name)
                .iter()
                .any(|spec| matches!(spec.required_package, Some("Tcltest" | "tcl::test")))
        })
        .collect();
    let mut mismatches = Vec::new();
    for name in golden
        .keys()
        .copied()
        .chain(modelled.iter().copied())
        .collect::<BTreeSet<_>>()
    {
        if KNOWN.iter().any(|(known, _)| *known == name) {
            continue;
        }
        let real = golden.get(name).cloned().unwrap_or_default();
        let ours = registry_releases(&registry, name);
        if real != ours {
            mismatches.push(format!(
                "{name}: tcltest executable {real:?}, registry {ours:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn known_differences_are_still_differences() {
    let registry = CommandRegistry::build_default();
    let golden = golden();
    for (name, reason) in KNOWN {
        let real = golden.get(name).cloned().unwrap_or_default();
        assert_ne!(
            real,
            registry_releases(&registry, name),
            "{name} now agrees with the capture ({reason}); drop it from KNOWN"
        );
    }
}

#[test]
fn harness_commands_are_absent_without_their_package() {
    let registry = CommandRegistry::build_default();
    for name in golden().keys() {
        for spec in registry.specs(name) {
            assert!(
                spec.required_package.is_some(),
                "{name} must not be a core command: plain tclsh does not have it"
            );
        }
    }
}
