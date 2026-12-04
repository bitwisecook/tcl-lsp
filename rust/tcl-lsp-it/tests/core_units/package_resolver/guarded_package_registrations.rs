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

use std::path::Path;
use tcl_dialect::TclVersion;
use tcl_ide_workspace::package_index::reachability::{Availability, Conditions, scan};
use tcl_ide_workspace::package_resolver::parse_pkg_index;
use tcl_registry::CommandRegistry;

#[test]
fn fixed_source_guard_retains_real_query_and_advertisement_dependencies() {
    crate::install_surfaces();
    let source = "if {[package vsatisfies [package provide Tcl] 9-]} {return}\npackage ifneeded p 1.0 [list source $dir/p.tcl]";
    let registry = CommandRegistry::build_default();
    let mut found = Vec::new();
    scan(source, registry.facts(), &mut |reached| {
        found.push(reached.conditions);
    });
    assert_eq!(found.len(), 1);
    assert!(found[0].has_source_advertisement_premise());
    assert_eq!(
        found[0].availability(Some(TclVersion::V8_6)),
        Availability::Available
    );
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Unavailable
    );
}
#[test]
fn known_false_source_body_keeps_unavailable_advertisement_without_entered_claim() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut found = Vec::new();
    scan(
        "if {0} {package ifneeded hidden 1.0 {source hidden.tcl}}",
        registry.facts(),
        &mut |reached| found.push(reached.conditions),
    );
    assert_eq!(found.len(), 1);
    assert!(found[0].has_source_advertisement_premise());
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Unavailable
    );
}
#[test]
fn decoded_registration_retains_native_value_original_words() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let mut found = Vec::new();
    scan(
        "if 1 \"package ifneeded caf\\u00e9 1.0 {}\"",
        registry.facts(),
        &mut |reached| {
            assert_eq!(
                reached.original_words.as_ref().unwrap()[0]
                    .image()
                    .channel(),
                tcl_lexer::SourceChannel::NativeValue
            );
            assert!(reached.conditions.has_source_advertisement_premise());
            found.push(
                tcl_lexer::SourceMap::new(reached.text)
                    .token_text(reached.words[2][0])
                    .to_owned(),
            );
        },
    );
    assert_eq!(found, vec!["café"]);
}
#[test]
fn opaque_or_package_history_does_not_restore_target_release_model() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for prefix in [
        "package provide Tcl 7.0;",
        "package forget Tcl;",
        "mystery;",
    ] {
        let source = format!(
            "{prefix} if {{[package vsatisfies [package provide Tcl] 9-]}} {{return}}; package ifneeded p 1.0 {{}} "
        );
        let mut found = Vec::new();
        scan(&source, registry.facts(), &mut |reached| {
            found.push(reached.conditions);
        });
        assert!(found.iter().all(|conditions| {
            conditions.availability(Some(TclVersion::V8_6))
                == conditions.availability(Some(TclVersion::V9_0))
        }));
    }
}

#[test]
fn original_projection_preserves_legacy_nul_value_refusal() {
    crate::install_surfaces();
    let directory = Path::new("/library");
    assert_eq!(
        parse_pkg_index(
            r#"package ifneeded "bad\u0000name" 1.0 {source p.tcl}"#,
            directory,
            &directory.join("pkgIndex.tcl"),
            &|_| true,
            &|_| vec![],
        ),
        [] as [tcl_ide_workspace::package_index::PackageInfo; 0]
    );
}

fn conditions(source: &str) -> Vec<Conditions> {
    let registry = CommandRegistry::build_default();
    let mut out = Vec::new();
    scan(source, registry.facts(), &mut |reached| {
        out.push(reached.conditions);
    });
    out
}
#[test]
fn loops_do_not_become_first_match_source_guards() {
    crate::install_surfaces();
    let found = conditions("for {} {0} {} {package ifneeded p 1.0 {}}");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Conditional
    );
    let found = conditions("foreach x {1} {return}; package ifneeded p 1.0 {}");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Conditional
    );
}
#[test]
fn unreachable_source_body_uncertainty_does_not_retire_outer_guard_path() {
    crate::install_surfaces();
    let found = conditions("if {0} {return}; package ifneeded p 1.0 {}");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Available
    );
}

#[test]
fn logical_lambda_namespace_is_its_own_original_source_owner() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut found = Vec::new();
    scan(
        "namespace eval ::Caller {proc package args {}; apply {{} {package ifneeded p 1.0 {}}}}",
        registry.facts(),
        &mut |reached| found.push(reached.conditions),
    );
    assert_eq!(found.len(), 1, "default lambda scope is global, not Caller");
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Conditional
    );
    let mut shadowed = 0;
    scan(
        "namespace eval ::ns {proc package args {}}; apply {{} {package ifneeded hidden 1.0 {}} ::ns}",
        registry.facts(),
        &mut |_| shadowed += 1,
    );
    assert_eq!(
        shadowed, 0,
        "explicit lambda scope retains its known package shadow"
    );
}

#[test]
fn definitions_from_entered_conditions_and_bodies_keep_namespace_shadows() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // tclsh 8.6 / 9.0: the condition's namespace eval defines
    // `::ns2::package`, so the body registers nothing.
    let mut shadowed = 0;
    scan(
        "if {[namespace eval ::ns2 {proc package args {}}; list 1]} {namespace eval ::ns2 {package ifneeded viacond 1.0 {}}}",
        registry.facts(),
        &mut |_| shadowed += 1,
    );
    assert_eq!(shadowed, 0, "condition-created shadow");
    // An unrelated possible occupant does not block the builtin.
    let mut found = Vec::new();
    scan(
        "namespace eval ::ns {proc other args {}}; apply {{} {package ifneeded kept 1.0 {}} ::ns}",
        registry.facts(),
        &mut |reached| found.push(reached.conditions),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Conditional
    );
}

#[test]
fn unknown_branch_continuations_do_not_become_definite_all_branch_stop() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut found = Vec::new();
    scan(
        "if {$condition} {mystery} else {mystery}; package ifneeded after 1.0 {}",
        registry.facts(),
        &mut |reached| found.push(reached.conditions),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].availability(Some(TclVersion::V9_0)),
        Availability::Conditional
    );
    assert!(found[0].has_source_advertisement_premise());
}
