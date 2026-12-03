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

//! Compatibility ingress for callers building graphs from source text.

use serde_json::Value;
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_ide_views::graphs as views;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;

/// Refusal at a supplied-source graph ingress, independent of execution entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphSourceInputDecline {
    /// The caller has no retained complete source input.
    MissingSourceInput,
    /// The retained availability describes a different command generation.
    ForeignCommandStore,
}

impl std::fmt::Display for GraphSourceInputDecline {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::MissingSourceInput => "the graph's retained source input is unavailable",
            Self::ForeignCommandStore => "the graph's retained command store is unavailable",
        })
    }
}
impl std::error::Error for GraphSourceInputDecline {}

fn supplied_graph_input<'a>(
    registry: FactView<'_>,
    input: Option<&'a ResolvedAnalysisInput>,
) -> Result<&'a ResolvedAnalysisInput, GraphSourceInputDecline> {
    let input = input.ok_or(GraphSourceInputDecline::MissingSourceInput)?;
    tcl_compiler::registry_invocation::InvocationMetadataContext::for_analysis_input(
        registry, input,
    )
    .ok_or(GraphSourceInputDecline::ForeignCommandStore)?;
    Ok(input)
}

fn standalone_graph_input(
    registry: FactView<'_>,
    profile: &'static tcl_dialect::DialectProfile,
) -> ResolvedAnalysisInput {
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(context.with_command_store(registry.snapshot().shared_registry())),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    )
}

fn analyse(source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult {
    Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.analyser_profile().name)
}

/// One [`CompilationUnit`] for a graph verb's combined source, built with the
/// document's own command declarations in force.
///
/// The graph verbs take source text, not a path, so only an inline
/// `# tcl-lsp: stubs-begin` block is reachable here — a command only a
/// sidecar declares answers as the catalogue has it. Declaring the surface is
/// what lets a stubbed command's `body` / `var` argument roles reach lowering
/// and the interprocedural call scan exactly as a shipped `CommandSpec`'s do,
/// so a `stub db_eval {sql script:body}` contributes the same call-graph edge
/// a registry body command does.
fn document_unit(
    source: &str,
    registry: FactView<'_>,
    input: &ResolvedAnalysisInput,
) -> CompilationUnit {
    let declared = tcl_compiler::analyser::utils::document_declared_surface(
        source,
        None,
        input.unit_profile().name,
    );
    CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: Some(&declared),
        },
        None,
        input,
    )
    .with_interprocedural(registry, Some(input.unit_profile()))
}

/// Build the full symbol-graph payload: scope hierarchy with proc/variable
/// references, proc call-site index, package requirements, and a summary.
#[must_use]
pub fn symbol_graph(source: &str, dialect: &'static tcl_dialect::DialectProfile) -> Value {
    let context = tcl_registry::model::ingress::context_for_profile(dialect);
    symbol_graph_for_input(
        source,
        &standalone_graph_input(context.commands().facts(), dialect),
    )
}

/// Build a symbol graph under the complete supplied source input.
/// Missing or foreign metadata refuses; no Native entry is inferred.
pub fn symbol_graph_with_source_input(
    source: &str,
    registry: FactView<'_>,
    input: Option<&ResolvedAnalysisInput>,
) -> Result<Value, GraphSourceInputDecline> {
    Ok(symbol_graph_for_input(
        source,
        supplied_graph_input(registry, input)?,
    ))
}

fn symbol_graph_for_input(source: &str, input: &ResolvedAnalysisInput) -> Value {
    let analysis = analyse(source, input);
    views::symbol_graph(source, &analysis, |proc| {
        crate::references::proc_reference_spans(
            &analysis,
            crate::definition::CallResolution::document_only(),
            &proc.qualified_name,
            proc,
            source,
        )
    })
}

/// Build the full call-graph payload.
#[must_use]
pub fn call_graph(
    source: &str,
    registry: FactView<'_>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Value {
    call_graph_for_input(source, registry, &standalone_graph_input(registry, dialect))
}

/// Build the graph under the complete supplied source input.
/// Source metadata supplies no Native handler, entered frame or completed link.
pub fn call_graph_with_source_input(
    source: &str,
    registry: FactView<'_>,
    input: Option<&ResolvedAnalysisInput>,
) -> Result<Value, GraphSourceInputDecline> {
    Ok(call_graph_for_input(
        source,
        registry,
        supplied_graph_input(registry, input)?,
    ))
}

fn call_graph_for_input(
    source: &str,
    registry: FactView<'_>,
    input: &ResolvedAnalysisInput,
) -> Value {
    let unit = document_unit(source, registry, input);
    let analysis = analyse(source, input);
    views::call_graph(source, &analysis, &unit)
}

/// Build the dataflow / taint graph payload.
#[must_use]
pub fn dataflow_graph(
    source: &str,
    registry: FactView<'_>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Value {
    dataflow_graph_for_input(source, registry, &standalone_graph_input(registry, dialect))
}

/// Build the graph under the complete supplied source input.
/// Source metadata supplies no Native handler, entered frame or completed link.
pub fn dataflow_graph_with_source_input(
    source: &str,
    registry: FactView<'_>,
    input: Option<&ResolvedAnalysisInput>,
) -> Result<Value, GraphSourceInputDecline> {
    Ok(dataflow_graph_for_input(
        source,
        registry,
        supplied_graph_input(registry, input)?,
    ))
}

fn dataflow_graph_for_input(
    source: &str,
    registry: FactView<'_>,
    input: &ResolvedAnalysisInput,
) -> Value {
    let unit = document_unit(source, registry, input);
    let analysis = analyse(source, input);
    views::dataflow_graph(source, &analysis, &unit, registry, input.unit_profile())
}

/// Build the SSA **def-use chain** graph — per-function def nodes (with use
/// counts, lattice values, types), def→use edges, and memory-SSA alias info.
/// The top-level scope is included first, then each procedure.
#[must_use]
pub fn def_use_graph(
    source: &str,
    registry: FactView<'_>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Value {
    def_use_graph_for_input(source, registry, &standalone_graph_input(registry, dialect))
}

/// Build the graph under the complete supplied source input.
/// Source metadata supplies no Native handler, entered frame or completed link.
pub fn def_use_graph_with_source_input(
    source: &str,
    registry: FactView<'_>,
    input: Option<&ResolvedAnalysisInput>,
) -> Result<Value, GraphSourceInputDecline> {
    Ok(def_use_graph_for_input(
        source,
        registry,
        supplied_graph_input(registry, input)?,
    ))
}

fn def_use_graph_for_input(
    source: &str,
    registry: FactView<'_>,
    input: &ResolvedAnalysisInput,
) -> Value {
    let unit = document_unit(source, registry, input);
    let analysis = analyse(source, input);
    views::def_use_graph(source, &analysis, &unit)
}

/// Build the memory-SSA **alias** graph — per-function alias sets (variables the
/// source analysis reports as MAY exposure through selected alias descriptors).
/// The wildcard flag preserves unresolved effects; these sets establish no
/// completed runtime link or physical cell identity.
#[must_use]
pub fn memory_alias_graph(
    source: &str,
    registry: FactView<'_>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Value {
    memory_alias_graph_for_input(source, registry, &standalone_graph_input(registry, dialect))
}

/// Build the graph under the complete supplied source input.
/// Source metadata supplies no Native handler, entered frame or completed link.
pub fn memory_alias_graph_with_source_input(
    source: &str,
    registry: FactView<'_>,
    input: Option<&ResolvedAnalysisInput>,
) -> Result<Value, GraphSourceInputDecline> {
    Ok(memory_alias_graph_for_input(
        source,
        registry,
        supplied_graph_input(registry, input)?,
    ))
}

fn memory_alias_graph_for_input(
    source: &str,
    registry: FactView<'_>,
    input: &ResolvedAnalysisInput,
) -> Value {
    let unit = document_unit(source, registry, input).with_retained_memory_ssa(registry);
    let analysis = analyse(source, input);
    views::memory_alias_graph(source, &analysis, &unit)
}
