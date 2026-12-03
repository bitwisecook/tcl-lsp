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
// p10-parent-use
// p10-parent-use
use tcl_compiler::interprocedural::test_body_identity::edge_labels;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_compiler::interprocedural::test_body_identity::fixture_proc;
use tcl_compiler::side_effects::EffectRegion; // p10-parent-use
// p10-parent-use
use tcl_registry::Arity; // p10-parent-use
// p10-parent-use
// p10-parent-use

mod body_scan;
mod call_graph;
mod callback_edges;
mod method_summaries;
mod parameter_observations;
mod return_summaries;
mod scope_aliases;
mod summary_fixpoints;
mod summary_identity;

fn fixture_method<'a>(
    analysis: &'a InterproceduralAnalysis,
    label: &str,
) -> Option<&'a MethodSummary> {
    let mut matches = analysis
        .methods
        .values()
        .filter(|method| method.base.qualified_name == label);
    let first = matches.next()?;
    assert!(
        matches.next().is_none(),
        "fixture method label must be unambiguous"
    );
    Some(first)
}
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::interprocedural::*;
use tcl_registry::CommandRegistry;

fn build(source: &str) -> InterproceduralAnalysis {
    // The fixture's identity surface is explicitly C Tcl 8.6.
    build_in(source, "tcl8.6")
}

fn build_in(source: &str, dialect: &str) -> InterproceduralAnalysis {
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let cu = CompilationUnit::build_for_profile(source, registry.facts(), false, profile);
    let identities =
        tcl_compiler::realm::document_realm_bindings_for_module(&cu.ir_module, registry.facts())
            .expect("fixture's retained Module source owner");
    build_interprocedural_analysis(
        &cu.ir_module,
        registry.facts(),
        Some(profile),
        ObjectTypeMap::none(),
        &identities,
        None,
    )
}

fn original_reference_unit(
    source: &str,
) -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    CompilationUnit,
) {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = context.commands().profile().unwrap();
    // These fixtures pin explicit Standalone authoring (the retained
    // `original_authored_declaration_body_units`). A profiled default
    // build is a fresh-interpreter document (user decision
    // 2026-10-19T14:20Z); Standalone authoring is the dialect-blind
    // build, still profiled through its Registry and grammar.
    let unit = CompilationUnit::build_with_options(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            dialect: None,
            config: tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            defer_top_level: false,
            external_call_sites: None,
            declared_commands: None,
        },
    );
    (context, unit)
}
