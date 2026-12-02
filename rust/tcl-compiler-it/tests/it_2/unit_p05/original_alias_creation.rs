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

//! Moved from `tcl-compiler/src/command_binding/original_alias_creation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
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
fn original_alias_creation_closes_only_fresh_quiet_actual_transfers() {
    crate::install_surfaces();
    // Implementation contract: naming.alias.original-fresh-creation-transfer
    // docs/design/analysis/name-resolution-proofs/original-fresh-alias-creation-transfer.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "interp alias {} forward {} future",
            "interp alias {} forward {} ::Missing::future",
            "interp alias {} first {} set value; interp alias {} second {} first",
            "proc P {prefix value} {}; interp alias {} forward {} P HELD",
            "interp alias {} opaque\\uD800 {} future\\uD801 PREFIX",
        ] {
            let bindings = analyse(source, version);
            let world = bindings.original_completed_command_world().expect(source);
            assert!(world.declarations().any(|entry| entry.kind()
                == tcl_compiler::command_binding::OriginalCommandPublicationKind::Alias));
        }
        for source in [
            "interp alias {} loop {} loop",
            "interp alias {} loop {} ::loop",
            "interp alias {} first {} second; interp alias {} second {} first",
            "proc occupied {} {}; interp alias {} occupied {} set value",
            "interp alias child forward {} set value",
            "interp alias {} forward child set value",
            "interp alias {} forward {} set value; interp alias {} forward {} set other",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{}: {source}",
                version.dialect_profile_name()
            );
        }
    }
}
