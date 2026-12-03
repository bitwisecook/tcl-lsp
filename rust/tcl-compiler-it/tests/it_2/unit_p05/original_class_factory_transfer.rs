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

//! Moved from `tcl-compiler/src/command_binding/original_class_factory_transfer.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    )
}

#[test]
fn original_stock_class_factory_normal_requires_fresh_valid_intrinsic_definition() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-stock-class-factory-normal-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-stock-class-factory-normal-transfer.md
    for version in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        for source in [
            "oo::class create C {}",
            r"oo::class create C\uD800 {method p\uD801 {} {return YES}}",
            "oo::class create C {constructor {x} {return}; destructor {return}; variable value}",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_some(),
                "{version:?}: {source}"
            );
        }
        for source in [
            "proc occupied {} {}; oo::class create occupied {}",
            "oo::class create ::Missing::C {}",
            "oo::class create C {method p {a(x)} {}}",
            "oo::class create C {variable a(b)}",
            "oo::class create C {arbitrary}",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
    }
    for version in [tcl_dialect::TclVersion::V9_0, tcl_dialect::TclVersion::V9_1] {
        assert!(analyse("oo::configurable create C {property readable -kind readable writable -kind writable}",version)
            .original_completed_command_world().is_some());
    }
}
