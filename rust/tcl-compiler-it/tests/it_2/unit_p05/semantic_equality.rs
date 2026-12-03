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
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use
use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn native_entry_grammar_selects_original_reads_before_assistance() {
    use tcl_compiler::command_binding::SourceAnalysisOptions;
    crate::install_surfaces();
    for (actual, assistance, source, expected) in [
        (
            "jim",
            "tcl8.6",
            "set café UNICODE; set caf ASCII; list $café",
            "$café",
        ),
        (
            "tcl8.6",
            "jim",
            "set café UNICODE; set caf ASCII; list $café",
            "$caf",
        ),
        (
            "tcl8.4",
            "tcl9.0",
            r#"set "a{b" OLD; set {a{b}c} NEW; list ${a{b}c}"#,
            "${a{b}",
        ),
        (
            "tcl9.0",
            "tcl8.4",
            r#"set "a{b" OLD; set {a{b}c} NEW; list ${a{b}c}"#,
            "${a{b}c}",
        ),
    ] {
        let owner = tcl_registry::model::ingress::static_context_for(assistance);
        let native = tcl_registry::model::ingress::static_context_for(actual);
        let profile = native.commands().profile().expect("actual fixture profile");
        // Only a genuine held interpreter entry selects Native grammar. The
        // authored handler policy alone never overwrites supplied source config.
        let captured = crate::unit_support::native_entry::captured_native_entry(profile);
        let mut config = tcl_lexer::LexerConfig::for_profile(owner.commands().profile());
        config.strict_quoting = true;
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            config,
            owner.commands().facts(),
            SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_entry: Some(captured.as_entry()),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        );
        let site = u32::try_from(source.rfind("list").unwrap()).unwrap();
        let reads = bindings.variable_accesses_for_invocation_args(site);
        assert_eq!(
            reads
                .iter()
                .map(|read| read.original_spelling.as_str())
                .collect::<Vec<_>>(),
            [expected],
            "actual={actual}, assistance={assistance}, source={source}",
        );
    }
}
