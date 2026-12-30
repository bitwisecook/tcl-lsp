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

//! Possible hidden reads from the original evaluated source vectors, and the
//! source scans for global aliases and traced globals.

use crate::compilation_unit::FunctionUnit;
use std::collections::HashSet;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_binding::var_refs::{VarReferenceScanner, VarScanOptions};
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_registry::facts::FactView;

/// Unknown reads are retained independently of names discovered so far.
/// They are suppression facts, never receipts for a Native read or cell.
#[derive(Default)]
pub struct OriginalReadFootprint {
    pub(crate) names: HashSet<String>,
    pub(crate) opaque: bool,
}

impl OriginalReadFootprint {
    /// Every symbolic contents name may be consumed by an unresolved read.
    /// This only prevents a diagnostic/removal; it creates no SSA use/version.
    #[must_use]
    pub fn possible_names(mut self, function: &FunctionUnit) -> HashSet<String> {
        if self.opaque {
            self.names.extend(function.ssa.var_names().iter().cloned());
        }
        self.names
    }
}

/// Hidden reads of every statement in `function`.
#[must_use]
pub fn original_hidden_reads(
    function: &FunctionUnit,
    registry: FactView<'_>,
    metadata: Option<InvocationMetadataContext<'_>>,
) -> OriginalReadFootprint {
    original_hidden_reads_outside(function, registry, metadata, &[])
}

/// [`original_hidden_reads`] of the statements that lie outside `deleted`
/// (absolute spans): a statement a selected rewrite deletes reads nothing.
pub(crate) fn original_hidden_reads_outside(
    function: &FunctionUnit,
    registry: FactView<'_>,
    metadata: Option<InvocationMetadataContext<'_>>,
    deleted: &[tcl_lexer::Span],
) -> OriginalReadFootprint {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let Some(metadata) = metadata.filter(|metadata| metadata.matches_registry(registry)) else {
        return OriginalReadFootprint {
            opaque: true,
            ..Default::default()
        };
    };
    let never_runs = |tokens: &tcl_binding::command_binding::ir::CommandTokens| {
        tcl_binding::dynamic_names::call_start(tokens)
            .is_some_and(|start| function.cfg.facts.calls_that_never_run.contains(&start))
    };
    let mut out = OriginalReadFootprint::default();
    for (block_id, block) in &function.cfg.blocks {
        for index in (0..block.statements.len()).chain(std::iter::once(usize::MAX)) {
            if let Some(statement) = block.statements.get(index) {
                let span = function.abs_span(statement.span());
                if deleted
                    .iter()
                    .any(|d| d.start() <= span.start() && span.end() <= d.end())
                {
                    continue;
                }
            }
            let Some(tokens) = function.cfg.source_tokens_at(*block_id, index) else {
                if index != usize::MAX {
                    let statement = &block.statements[index];
                    if statement.source_edit_span().is_some()
                        && statement.tokens().is_none_or(
                            tcl_binding::command_binding::ir::CommandTokens::evaluates_words,
                        )
                    {
                        out.opaque = true;
                    }
                }
                continue;
            };
            let parent_reads = tokens.source_binding().and_then(|binding| {
                let site = binding.invocation_site()?;
                let source = site.source.source_image().try_text().ok()?;
                let footprint = binding.original_materialized_footprint(
                    tokens,
                    source,
                    registry,
                    Some(metadata),
                )?;
                Some(footprint.reevaluated_reads())
            });
            if let Some(reads) = parent_reads {
                out.opaque |= reads.opaque;
                out.names.extend(reads.read_names);
            } else if !never_runs(tokens) {
                out.opaque = true;
            }
            for (_, binding) in tokens.nested_bindings() {
                let Some((_, nested)) = binding.original_recorded_command() else {
                    out.opaque = true;
                    continue;
                };
                if never_runs(&nested) {
                    continue;
                }
                let Some(site) = binding.invocation_site() else {
                    out.opaque = true;
                    continue;
                };
                let Ok(source) = site.source.source_image().try_text() else {
                    out.opaque = true;
                    continue;
                };
                let Some(footprint) = binding.original_materialized_footprint(
                    &nested,
                    source,
                    registry,
                    Some(metadata),
                ) else {
                    out.opaque = true;
                    continue;
                };
                let reads = footprint.invocation_reads();
                out.opaque |= reads.opaque;
                out.names.extend(reads.read_names);
            }
        }
    }
    out
}

/// Ordinary source substitutions obey the actual grammar and protected braces.
/// By-name command reads are supplied separately by `original_hidden_reads`.
pub(crate) fn original_textual_reads(
    source: &str,
    function: &FunctionUnit,
    registry: FactView<'_>,
) -> HashSet<String> {
    let Some(metadata) = function.invocation_metadata_context(registry) else {
        return OriginalReadFootprint {
            opaque: true,
            ..Default::default()
        }
        .possible_names(function);
    };
    let mut scanner =
        VarReferenceScanner::with_config(VarScanOptions::default(), function.source_lexer_config());
    let mut out = original_hidden_reads(function, registry, Some(metadata));
    for (block_id, block) in &function.cfg.blocks {
        for index in (0..block.statements.len()).chain(std::iter::once(usize::MAX)) {
            let Some(tokens) = function.cfg.source_tokens_at(*block_id, index) else {
                continue;
            };
            let Some(binding) = tokens.source_binding() else {
                out.opaque = true;
                continue;
            };
            let Some(site) = binding.invocation_site() else {
                out.opaque = true;
                continue;
            };
            let Ok(image) = site.source.source_image().try_text() else {
                out.opaque = true;
                continue;
            };
            for word in tokens.words() {
                let range = word.source().span.as_range();
                // A method body may be held in a source of its own, in which
                // it stands at the offsets it has in the document.
                let text = source
                    .get(range.clone())
                    .filter(|text| image == source || image.get(range) == Some(*text));
                if let Some(text) = text {
                    out.names
                        .extend(scanner.scan_lexical_script(text, registry));
                } else {
                    out.opaque = true;
                }
            }
        }
    }
    out.possible_names(function)
}

/// Possible source reads using actual function grammar and original targets.
#[must_use]
pub fn collect_textual_var_references(
    source: &str,
    function: &FunctionUnit,
    registry: FactView<'_>,
) -> HashSet<String> {
    original_textual_reads(source, function, registry)
}

/// By-name/expression reads hidden in genuine nested source invocations.
/// Missing owners retain unknown reads rather than donating catalogue roles.
#[must_use]
pub fn collect_rmw_hidden_reads(
    function: &FunctionUnit,
    registry: FactView<'_>,
) -> HashSet<String> {
    collect_rmw_hidden_reads_outside(function, registry, &[])
}

/// [`collect_rmw_hidden_reads`] of the statements outside `deleted`.
#[must_use]
pub fn collect_rmw_hidden_reads_outside(
    function: &FunctionUnit,
    registry: FactView<'_>,
    deleted: &[tcl_lexer::Span],
) -> HashSet<String> {
    original_hidden_reads_outside(
        function,
        registry,
        function.invocation_metadata_context(registry),
        deleted,
    )
    .possible_names(function)
}

/// Literal source aliases that name the interpreter's root startup variable.
/// A qualified target in another namespace does not inherit a root binding.
/// These are analytical source names; Native storage identity remains separate.
#[must_use]
pub fn scan_global_scope_aliases_with_metadata_context(
    cfg: &tcl_binding::command_binding::cfg::Function,
    registry: FactView<'_>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) -> HashSet<String> {
    let mut aliases = HashSet::new();
    let Some(context) = context.filter(|context| context.matches_registry(registry)) else {
        return aliases;
    };
    for statement in cfg.blocks.values().flat_map(|block| &block.statements) {
        let Some(invocation) = statement.tokens().and_then(|tokens| {
            tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
                registry,
                Some(context),
                tokens,
            )
        }) else {
            continue;
        };
        for alias in invocation.variable_alias_transitions() {
            let tcl_registry::VariableAliasTarget::Global { variable } = &alias.target else {
                continue;
            };
            let (Some(local), Some(target)) = (alias.local.literal(), variable.literal()) else {
                continue;
            };
            let qualified = tcl_syntax::naming::qualify("::", target);
            let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(&qualified);
            if holder == "::" && tail == local {
                aliases.insert(local.to_owned());
            }
        }
    }
    aliases
}

/// Namespace-qualified write-trace hazards under supplied source availability.
/// Missing metadata does not certify an empty physical trace table.
#[must_use]
pub fn scan_module_traced_globals_with_metadata_context(
    cu: &crate::compilation_unit::CompilationUnit,
    registry: FactView<'_>,
    context: Option<tcl_binding::registry_invocation::InvocationMetadataContext<'_>>,
) -> HashSet<String> {
    let Some(context) = context.filter(|context| context.matches_registry(registry)) else {
        return HashSet::new();
    };
    cu.all_body_function_units()
        .flat_map(|unit| unit.cfg.blocks.values().flat_map(|block| &block.statements))
        .flat_map(|statement| {
            tcl_analysis::scope_aliases::statement_write_trace_targets(
                statement,
                registry,
                Some(context),
            )
        })
        .filter(|target| tcl_syntax::naming::is_qualified(target.as_bytes()))
        .collect()
}
