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

//! Public-API builders for a source string under a dialect name.

use tcl_compiler::analyser::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compiler_checks::run_all_checks;
use tcl_registry::CommandRegistry;

/// The command registry of `dialect`'s static context.
pub fn registry(dialect: &str) -> &'static CommandRegistry {
    tcl_registry::model::ingress::static_context_for(dialect).commands()
}

/// `src` analysed under `dialect`, as the LSP analyses a document.
pub fn analyse(src: &str, dialect: &str) -> AnalysisResult {
    Analyser::new().analyse(src, dialect)
}

/// The compilation unit for `src` under `dialect`'s analyser profile.
pub fn unit(src: &str, dialect: &str) -> CompilationUnit {
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    CompilationUnit::build_for_profile(src, registry(dialect).facts(), false, profile)
}

/// Every diagnostic code the `tcl diag` path reports for `src`: the analyser
/// pass plus `run_all_checks`, optimisation codes excluded.
pub fn diagnostic_codes(src: &str, dialect: &str) -> Vec<String> {
    let mut out: Vec<String> = analyse(src, dialect)
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let cu = unit(src, dialect);
    let dialect_opt = (!dialect.is_empty()).then_some(profile);
    for d in run_all_checks(&cu, registry(dialect).facts(), dialect_opt) {
        if !d.code.is_optimisation() {
            out.push(d.code.to_string());
        }
    }
    out
}

/// `source` built under a logical (no native worker) source model whose
/// grammar and runtime base follow `dialect`: the unit and its context
/// registry. Grants no native entry, normal completion or executable
/// replacement. (The in-crate original is
/// `interprocedural::completion::tests::logical_unit`.)
pub fn logical_completion_unit(
    source: &str,
    dialect: &str,
) -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    CompilationUnit,
) {
    let environment = tcl_registry::model::ingress::resolve_environment(dialect);
    let selected = environment.analyser_profile();
    let mut profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-procedure-completion-control",
        &[],
        "Logical procedure completion control",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    );
    profile.runtime_base = selected.runtime_base;
    profile.grammar = selected.grammar;
    let profile = profile.intern();
    let context = environment.default_context_registry();
    let registry = context.commands();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    assert!(input.has_logical_source_name_context());
    let declared = tcl_compiler::analyser::utils::document_declared_surface(source, None, dialect);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        logical_source_input: Some(input.clone()),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_source_entry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: Some(&declared),
        },
        &entry,
    );
    (context, unit)
}
