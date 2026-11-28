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
use tcl_compiler::command_binding::*;

fn inspect_native_root_model(
    source: &str,
    inspect: impl FnOnce(&SourceCommandBindings, &tcl_registry::CommandRegistry),
) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let profile = registry.profile().unwrap();
    let (_owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry,
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    inspect(&bindings, registry);
}

#[test]
fn completed_command_values_preserve_short_circuit_mutation_order() {
    crate::install_surfaces();
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tcl-compiler/tests/data/w210-short-circuit.json"
    ))
    .unwrap();
    for case in fixtures["mutations"].as_array().unwrap() {
        let Some(expected) = case["expected_model_rhs_dispatch"].as_bool() else {
            continue;
        };
        let source = case["source"].as_str().unwrap();
        let rhs = u32::try_from(source.find("[set x 9]").unwrap() + 1).unwrap();
        inspect_native_root_model(source, |bindings, _| {
            assert_eq!(
                bindings.has_site(rhs),
                expected,
                "{}: original model RHS dispatch at {rhs}",
                case["id"]
            );
        });
    }
}
