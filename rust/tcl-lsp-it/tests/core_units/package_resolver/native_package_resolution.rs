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

use super::native_fixture::key;
use crate::package_resolver_host::PackageResolver;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tcl_dialect::{PackagePrefer, TclVersion};
use tcl_ide_names::package_advice::{PackageRequirementAdvice, PackageRequirementAdviceKey};
use tcl_syntax::naming::NamePolicyProtocol;

#[test]
fn original_package_advice_keeps_unowned_reports_and_metadata_distinct() {
    crate::install_surfaces();
    let unknown = PackageRequirementAdviceKey::from_original_name(None);
    assert_eq!(unknown, PackageRequirementAdviceKey::Unknown);
    assert!(!unknown.matches_ascii_metadata("Tk"));
    let metadata = PackageRequirementAdviceKey::authored_metadata("Tk");
    assert!(metadata.matches_ascii_metadata("Tk"));
    assert!(metadata.original().is_none());
    assert_eq!(
        PackageRequirementAdviceKey::authored_metadata("p\u{d7ff}"),
        PackageRequirementAdviceKey::Unknown
    );
    assert_eq!(
        PackageRequirementAdviceKey::authored_metadata("p\0tail"),
        PackageRequirementAdviceKey::Unknown
    );
    let resolver = PackageResolver::new();
    let available = resolver.transitive_package_advice(
        &[unknown, metadata.clone()],
        Some(tcl_dialect::TclVersion::V9_1),
        &|_| panic!("missing providers cannot supply dependency source"),
    );
    assert_eq!(
        available,
        HashSet::from([metadata, PackageRequirementAdviceKey::Unknown])
    );
}

fn original_requirement_advice(
    version: TclVersion,
    name: &str,
    alternatives: &[&str],
    exact: bool,
    prefer: PackagePrefer,
) -> PackageRequirementAdvice {
    PackageRequirementAdvice::new(
        PackageRequirementAdviceKey::Original(key(name.as_bytes(), version)),
        alternatives
            .iter()
            .map(|version| (*version).to_owned())
            .collect(),
        exact,
        prefer,
    )
}

fn assert_package_selection(
    resolver: &PackageResolver,
    version: tcl_dialect::TclVersion,
    [exact, stable, latest, alternatives]: [&PackageRequirementAdvice; 4],
) {
    assert_eq!(
        resolver.resolve_requirement_advice(exact, Some(version)),
        vec![PathBuf::from("/library/stable.tcl")]
    );
    assert_eq!(
        resolver.resolve_requirement_advice(stable, Some(version)),
        vec![PathBuf::from("/library/stable.tcl")]
    );
    assert_eq!(
        resolver.resolve_requirement_advice(latest, Some(version)),
        vec![PathBuf::from("/library/beta.tcl")]
    );
    assert_eq!(
        resolver.resolve_requirement_advice(alternatives, Some(version)),
        vec![PathBuf::from("/library/major.tcl")]
    );
}

#[test]
fn original_package_requirement_closure_keeps_versions_and_preference() {
    crate::install_surfaces();
    // The shared candidate owner also serves exact_require_selects_that_release_or_nothing
    // and prefer_latest_selects_the_prerelease in package_resolver::tests;
    // those tests retain their concrete C Tcl version-selection controls.
    let index = "package ifneeded w 1.2 {source stable.tcl}\npackage ifneeded w 1.3b1 {source beta.tcl}\npackage ifneeded w 2.0 {source major.tcl}\npackage ifneeded dep 1.0 {source dep-old.tcl}\npackage ifneeded dep 2.0 {source dep-new.tcl}";
    for version in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let mut resolver = PackageResolver::new();
        resolver.add_original_pkg_index(
            index,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| Vec::new(),
        );
        let require = |name: &str, alternatives: &[&str], exact, prefer| {
            original_requirement_advice(version, name, alternatives, exact, prefer)
        };
        let exact = require("w", &["1.2"], true, PackagePrefer::Latest);
        let stable = require("w", &["1.0"], false, PackagePrefer::Stable);
        let latest = require("w", &["1.0"], false, PackagePrefer::Latest);
        let alternatives = require("w", &["0.9", "2.0"], false, PackagePrefer::Stable);
        assert_package_selection(
            &resolver,
            version,
            [&exact, &stable, &latest, &alternatives],
        );
        let dependency = require("dep", &["1.0"], true, PackagePrefer::Stable);
        let available = resolver.transitive_requirement_advice(
            std::slice::from_ref(&latest),
            Some(version),
            &|file| {
                if file == Path::new("/library/beta.tcl") {
                    vec![dependency.clone()]
                } else if file == Path::new("/library/dep-old.tcl") {
                    vec![exact.clone()]
                } else if file == Path::new("/library/stable.tcl") {
                    vec![latest.clone()]
                } else {
                    panic!("constraints must not visit {file:?}")
                }
            },
        );
        assert_eq!(available, HashSet::from([latest, dependency, exact]));
        let foreign_key = tcl_registry::native_package::NativePackageNameKey::from_native_units(
            b"dep",
            NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_4),
        );
        let foreign = PackageRequirementAdvice::new(
            PackageRequirementAdviceKey::Original(foreign_key),
            vec!["1.0".to_owned()],
            true,
            PackagePrefer::Latest,
        );
        let unknown = PackageRequirementAdvice::new(
            PackageRequirementAdviceKey::Unknown,
            foreign.requirements().to_vec(),
            foreign.exact(),
            foreign.prefer(),
        );
        let available = resolver.transitive_requirement_advice(
            std::slice::from_ref(&stable),
            Some(version),
            &|file| {
                assert_eq!(file, Path::new("/library/stable.tcl"));
                vec![foreign.clone()]
            },
        );
        assert_eq!(available, HashSet::from([stable, unknown]));

        let root = require("w", &["1.0"], false, PackagePrefer::Stable);
        let raised = require("dep", &["1.0"], true, PackagePrefer::Latest);
        let after_raise = require("w", &["1.0"], false, PackagePrefer::Latest);
        let available = resolver.transitive_requirement_advice_with_context(
            std::slice::from_ref(&root),
            Some(version),
            &|file, parent| {
                if file == Path::new("/library/stable.tcl") {
                    assert_eq!(parent.prefer(), PackagePrefer::Stable);
                    vec![raised.clone()]
                } else if file == Path::new("/library/dep-old.tcl") {
                    assert_eq!(parent.prefer(), PackagePrefer::Latest);
                    vec![after_raise.clone()]
                } else {
                    assert_eq!(file, Path::new("/library/beta.tcl"));
                    assert_eq!(parent.prefer(), PackagePrefer::Latest);
                    Vec::new()
                }
            },
        );
        assert_eq!(available, HashSet::from([root, raised, after_raise]));
    }
}

#[test]
fn original_package_keys_keep_opaque_names_and_nested_source_owners() {
    crate::install_surfaces();
    let source = r"if {1} {package ifneeded p\uD800 1.0 {source a.tcl}}\npackage ifneeded p\uD801 2.0 {source b.tcl}".replace("\\n", "\n");
    for version in tcl_dialect::TclVersion::ALL {
        let mut resolver = PackageResolver::new();
        let path = Path::new("/library");
        resolver.add_original_pkg_index(
            &source,
            path,
            &path.join("pkgIndex.tcl"),
            &|_| true,
            &|_| vec![],
        );
        for (native, target) in [
            (b"p\xed\xa0\x80".as_slice(), "a.tcl"),
            (b"p\xed\xa0\x81".as_slice(), "b.tcl"),
        ] {
            let key = key(native, version);
            let entries = resolver.candidate_original_providers_for_require(
                &key,
                &[],
                false,
                PackagePrefer::Latest,
            );
            let provider = entries
                .first()
                .unwrap_or_else(|| panic!("missing {native:?} for {version:?}"));
            assert!(provider.name_input().display().is_none());
            assert_eq!(
                provider.name_input().source_image(),
                &tcl_lexer::SourceImage::document(&source)
            );
            assert_eq!(
                resolver.resolve_original_require(&key, &[], false, PackagePrefer::Stable),
                [path.join(target)]
            );
        }
    }
}
