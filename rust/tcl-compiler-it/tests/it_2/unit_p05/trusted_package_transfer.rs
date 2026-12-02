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

//! Moved from `tcl-compiler/src/command_binding/trusted_package_transfer.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;

fn inventory(source: &str, profile: &str, retain: bool) -> SourceCommandBindings {
    let context = tcl_registry::model::ingress::static_context_for(profile);
    let registry = context.commands();
    let loader = tcl_compiler::lowering::stock_body_provider_loader(
        tcl_registry::body_execution::TCLTEST_STOCK_PROVIDER,
        None,
    )
    .unwrap();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: registry
                .profile()
                .map(tcl_native_model::InvocationDialect::of_profile),
            trusted_package_loaders: if retain {
                std::slice::from_ref(&loader)
            } else {
                &[]
            },
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    )
}

#[test]
fn attested_provider_entry_keeps_original_qualified_and_imported_slots() {
    crate::install_surfaces();
    // Implementation contract: naming.package.attested-source-loader-transfer
    // docs/design/analysis/name-resolution-proofs/package-attested-source-loader-transfer.md
    let source = "package require tcltest; namespace import ::tcltest::test; list done";
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        // The selected package transfer certifies this completed prefix.
        // A subsequent normal branch needs its own completion receipt.
        let completed = inventory("package require tcltest", profile, true);
        assert!(
            completed.original_completed_command_world().is_some(),
            "{profile}"
        );
        let bindings = inventory(source, profile, true);
        let offset = u32::try_from(source.rfind("list").unwrap()).unwrap();
        let point = bindings.invocation_at_source("list", offset);
        assert!(
            point.lookup_command_word("list").proved_target().is_some(),
            "{profile}: {point:#?}"
        );
        // An import retains an abrupt alternative. Its authentic Normal-path
        // name receipts do not certify completion of the whole root script.
        assert!(
            bindings.original_completed_command_world().is_none(),
            "{profile}"
        );
        for head in ["::tcltest::test", "test"] {
            let selected = point.lookup_command_word(head);
            assert!(
                selected.proved_target().is_some_and(
                    |target| target.registry_backed && target.command == "::tcltest::test"
                ),
                "{profile}/{head}: {selected:#?}"
            );
        }
    }
}

#[test]
fn attested_provider_transfer_declines_unknown_revoked_and_shadowed_preludes() {
    crate::install_surfaces();
    // Implementation contract: naming.package.attested-source-loader-transfer
    // docs/design/analysis/name-resolution-proofs/package-attested-source-loader-transfer.md
    for prefix in [
        "unknown_before; ",
        "proc ::catch args {}; ",
        "namespace eval ::tcltest {proc catch args {}}; ",
        "package ifneeded tcltest 2.5 {}; ",
        "package provide tcltest 2.5; ",
        "package unknown changed_loader; ",
    ] {
        let source = format!("{prefix}package require tcltest; list done");
        let bindings = inventory(&source, "tcl8.6", true);
        assert!(
            bindings.original_completed_command_world().is_none(),
            "{prefix}"
        );
        assert!(
            bindings
                .loaded_implementation_at(
                    "tcltest",
                    u32::try_from(source.rfind("list").unwrap()).unwrap()
                )
                .is_none(),
            "{prefix}"
        );
    }
    // Missing attestation cannot certify even the package-only prefix.
    let source = "package require tcltest";
    let bindings = inventory(source, "tcl8.6", false);
    assert!(bindings.original_completed_command_world().is_none());
}
