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

//! Names written where the SSA form does not look: unseen calls, command substitutions in expressions and concatenated scripts.

use super::undef_suppression::UndefSuppressionSemantics;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::HashSet;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_lexer::variable_names::split_element_ref;
use tcl_syntax::glob::string_match;
use tcl_syntax::naming::is_qualified;

/// Each `(block, statement)` in the blocks `considered` where code the module
/// cannot see runs that may set any name the function reads: at the top level
/// any such code, which can set a global by name; in a procedure a sourced
/// file, which runs in the procedure's own frame. A callee the module cannot
/// see sets a procedure's local through `upvar 1` under a name it is handed,
/// which the per-name abstention answers
/// ([`tcl_unit::interprocedural::collect_opaque_callee_name_args`]), so its marker
/// reaches only an element of an array: the flag says whether any other name is
/// in reach.
pub(super) fn collect_unseen_call_sites(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    initial_global: bool,
    semantics: UndefSuppressionSemantics<'_>,
) -> Vec<(BlockId, usize, bool)> {
    let registry = semantics.context.commands();
    let Some(metadata) = fu.invocation_metadata_context(registry.facts()) else {
        return Vec::new();
    };
    let sources = |statement: &tcl_binding::command_binding::ir::Statement| {
        tcl_binding::registry_invocation::resolved_statement_invocation_with_metadata_context(
            registry.facts(),
            Some(metadata),
            statement,
        )
        .is_some_and(|call| {
            call.facts
                .traits
                .contains(tcl_registry::Traits::SOURCES_FILE)
        })
    };
    // What the source walk leaves for a command it cannot follow at all.
    let opaque = |statement: &tcl_binding::command_binding::ir::Statement| {
        matches!(
            statement.synthetic_marker(),
            Some(tcl_binding::command_binding::ir::SyntheticMarker::CallerFrameOpaque)
        )
    };
    let mut out = Vec::new();
    for &block_id in considered {
        let Some(block) = fu.cfg.blocks.get(&block_id) else {
            continue;
        };
        for (index, statement) in block.statements.iter().enumerate() {
            if initial_global
                && (may_fail_to_bind(statement, semantics)
                    || autoloads(statement, registry.facts()))
                || (tcl_lowering::ssa::is_unseen_call_marker(statement) || opaque(statement))
                    && !spells_only_known_commands(
                        fu.abs_span(statement.span()),
                        initial_global,
                        semantics,
                    )
            {
                let every_name = initial_global
                    || block
                        .statements
                        .iter()
                        .filter(|other| {
                            other.span() == statement.span() && other.synthetic_marker().is_none()
                        })
                        .any(sources);
                out.push((block_id, index, every_name));
            }
        }
    }
    out
}

/// Whether the call is to a library procedure that sources the unit an index
/// names, as `unknown` and `auto_load` do.
fn autoloads(
    statement: &tcl_binding::command_binding::ir::Statement,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    use tcl_registry::Traits;
    let tcl_binding::command_binding::ir::Statement::Call { command, args, .. } = statement else {
        return false;
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    registry
        .call_traits(command, &words)
        .contains(Traits::LOADS_EXTERNAL_UNIT | Traits::OVERRIDABLE_LIBRARY_PROC)
}

/// Whether the call can end the script while it binds the arguments of a body
/// that runs nothing, which Jim does where a formal names an element of a
/// scalar formal. An empty body binds none. The value run answers for a body
/// that holds a command.
fn may_fail_to_bind(
    statement: &tcl_binding::command_binding::ir::Statement,
    semantics: UndefSuppressionSemantics<'_>,
) -> bool {
    let tcl_binding::command_binding::ir::Statement::Call { command, args, .. } = statement else {
        return false;
    };
    let tail = tcl_syntax::naming::key_holder_and_tail(command).1;
    // drift-ok: any procedure of this tail may be the one called, so each is asked
    semantics.analysis.all_procs.values().any(|procedure| {
        procedure.name == tail
            && procedure
                .params
                .iter()
                .any(|formal| split_element_ref(&formal.name).is_some())
            && semantics
                .source
                .get(procedure.body_span.as_range())
                .map(|word| word.trim_start_matches('{').trim_end_matches('}'))
                .is_some_and(|body| {
                    // grammar-bypass-ok: scripts — Tells a body with no command in it from an empty one, by its blanks.
                    body.trim().is_empty()
                        && (!body.is_empty() || args.len() != procedure.params.len())
                })
    })
}

/// Whether every command the statement at `span` runs is spelled as one the
/// registry ships or the module defines, and nothing in the module moves it.
/// The source walk loses the identity of every command after a few shapes it
/// does not follow, which is no sign of code out of sight.
fn spells_only_known_commands(
    span: tcl_lexer::Span,
    top_level: bool,
    semantics: UndefSuppressionSemantics<'_>,
) -> bool {
    let (Some(module), Some(text)) = (semantics.module, semantics.source.get(span.as_range()))
    else {
        return false;
    };
    let registry = semantics.context.commands().facts();
    let mutations = module.command_mutations();
    let Some(shipped) = ShippedCommands::of(registry, mutations, semantics.analysis) else {
        return false;
    };
    let known = |head: &str| {
        let (_, tail) = tcl_syntax::naming::key_holder_and_tail(head);
        shipped.contains(head)
            || semantics
                .analysis
                .all_procs
                .iter()
                .any(|(name, procedure)| {
                    tcl_syntax::naming::key_holder_and_tail(name).1 == tail
                    && mutations.observed_proc_binding(name)
                    && (!top_level || procedure.name_span.start() < span.end())
                    // Jim: such a call can fail while it binds its arguments.
                    && !procedure.params.iter().any(|formal| split_element_ref(&formal.name).is_some())
                })
    };
    // A loop's test is marked by its word, an expression, up to the closer.
    let is_condition = text.starts_with('{')
        && semantics
            .source
            .get(span.end() as usize..)
            .is_some_and(|rest| rest.starts_with('}'));
    if is_condition {
        return tcl_binding::var_refs::command_subst_texts_with_config(
            text,
            semantics.lexer_config,
        )
        .iter()
        .all(|script| known_commands(script, semantics, &known, 1));
    }
    known_commands(text, semantics, &known, 0)
}

/// The commands the registry ships that nothing in the module moves, by the
/// name a call spells. For advice only, where the source walk lost what a
/// call resolves to.
#[derive(Clone)]
pub(in super::super) struct ShippedCommands<'a> {
    registry: tcl_registry::facts::FactView<'a>,
    mutations: &'a tcl_binding::command_binding::ModuleCommandMutations,
    moved: &'a HashSet<String>,
    /// The package commands the module declares a procedure over.
    replaced: HashSet<String>,
    /// The simple names of the module's procedures. One declared where a
    /// command was imported takes its place.
    declared: HashSet<String>,
    /// Each namespace the module imports from, with the pattern.
    imports: Vec<(String, String)>,
}

impl<'a> ShippedCommands<'a> {
    /// `None` where the module may move a command it does not name.
    pub(in super::super) fn of(
        registry: tcl_registry::facts::FactView<'a>,
        mutations: &'a tcl_binding::command_binding::ModuleCommandMutations,
        analysis: &crate::analyser::AnalysisResult,
    ) -> Option<Self> {
        let moved = mutations.nameable_rebound_builtins()?;
        let replaced = moved
            .iter()
            .filter(|name| analysis.all_procs.contains_key(name.as_str()))
            .cloned()
            .collect();
        let declared = analysis
            .all_procs
            .keys()
            .map(|name| tcl_syntax::naming::key_holder_and_tail(name).1.to_owned())
            .collect();
        let imports = analysis
            .namespace_imports
            .iter()
            .filter_map(|import| import.source.as_ref())
            .map(|source| (source.namespace.clone(), source.tail_pattern.clone()))
            .collect();
        Some(Self {
            registry,
            mutations,
            moved,
            replaced,
            declared,
            imports,
        })
    }

    pub(in super::super) fn contains(&self, head: &str) -> bool {
        self.spec(head).is_some()
    }

    pub(in super::super) fn spec(
        &self,
        head: &str,
    ) -> Option<&'static tcl_registry::spec::CommandSpec> {
        self.unmoved(head).or_else(|| {
            if self.declared.contains(head) {
                return None;
            }
            self.imports.iter().find_map(|(namespace, pattern)| {
                (!is_qualified(head.as_bytes()) && string_match(pattern, head))
                    .then(|| self.unmoved(&tcl_syntax::naming::qualify(namespace, head)))
                    .flatten()
            })
        })
    }

    fn unmoved(&self, head: &str) -> Option<&'static tcl_registry::spec::CommandSpec> {
        let written = tcl_syntax::naming::without_leading_colons(head);
        let name = tcl_syntax::naming::normalise_qualified_name(written);
        let surface = self.registry.own_surface_query();
        self.registry
            .get_for_surface(written, surface)
            .filter(|spec| {
                // Loading a package binds its commands, which moves none of them.
                let loaded = || {
                    spec.required_package.is_some()
                        && self.mutations.observed_proc_binding(&name)
                        && !self.replaced.contains(&name)
                };
                !self.moved.contains(&name) || loaded()
            })
    }
}

fn known_commands(
    script: &str,
    semantics: UndefSuppressionSemantics<'_>,
    known: &dyn Fn(&str) -> bool,
    depth: u32,
) -> bool {
    use tcl_registry::{ArgRole, Traits};
    if tcl_source::limits::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return false;
    }
    let config = semantics.lexer_config;
    let registry = semantics.context.commands().facts();
    let nested = |text: &str| {
        tcl_binding::var_refs::command_subst_texts_with_config(text, config)
            .iter()
            .all(|script| known_commands(script, semantics, known, depth + 1))
    };
    tcl_source::segment::segment_commands_with_offset_and_config(script, 0, config)
        .iter()
        .all(|command| {
            let Some((head, args)) = command.texts.split_first() else {
                return true;
            };
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let runs = |role, of: &dyn Fn(&str) -> bool| {
                registry
                    .arg_indices_for_role(head, &words, role)
                    .into_iter()
                    .filter_map(|index| words.get(index))
                    .all(|word| of(word))
            };
            known(head)
                && !registry
                    .call_traits(head, &words)
                    .contains(Traits::SOURCES_FILE)
                && command.texts.iter().all(|word| nested(word))
                && runs(ArgRole::Expr, &nested)
                && runs(ArgRole::LambdaLiteral, &|_| false)
                && runs(ArgRole::Body, &|word| {
                    !word.starts_with(['$', '['])
                        && known_commands(word, semantics, known, depth + 1)
                })
        })
}

pub(super) fn collect_expr_cmd_sub_writes(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    semantics: UndefSuppressionSemantics<'_>,
) -> FxHashMap<String, Vec<(BlockId, usize)>> {
    let mut out = FxHashMap::<String, Vec<(BlockId, usize)>>::default();
    let registry = semantics.context.commands();
    let Some(metadata) = fu.invocation_metadata_context(registry.facts()) else {
        return out;
    };
    let Some(input) = metadata.source_analysis_input() else {
        return out;
    };
    if semantics.analysis.resolved_input.as_ref() != Some(input)
        || input.lexer_config().normalized() != semantics.lexer_config.normalized()
    {
        return out;
    }
    for &block_id in considered {
        let Some(block) = fu.ssa.blocks.get(&block_id) else {
            continue;
        };
        for (index, statement) in block.statements.iter().enumerate() {
            let tcl_binding::command_binding::ir::Statement::AssignExpr {
                expr_base: Some(base),
                ..
            } = &statement.statement
            else {
                continue;
            };
            let Some(tokens) =
                tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block_id, index)
                    .source_tokens()
            else {
                continue;
            };
            let mut names = FxHashSet::default();
            collect_original_expression_writes(tokens, *base, semantics, metadata, &mut names);
            for name in names {
                out.entry(name).or_default().push((block_id, index));
            }
        }
        if let Some(tcl_binding::command_binding::cfg::Terminator::Branch {
            condition_base: Some(base),
            ..
        }) = fu
            .cfg
            .blocks
            .get(&block_id)
            .and_then(|block| block.terminator.as_ref())
            && let Some(tokens) =
                tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, block_id, usize::MAX)
                    .source_tokens()
        {
            let mut names = FxHashSet::default();
            collect_original_expression_writes(tokens, *base, semantics, metadata, &mut names);
            for name in names {
                out.entry(name).or_default().push((block_id, usize::MAX));
            }
        }
    }
    out
}

/// Select the authentic Expr operand at its own original source site. An
/// outer assignment's post-substitution lookup cannot replace a child lookup.
fn collect_original_expression_writes(
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    expression_base: u32,
    semantics: UndefSuppressionSemantics<'_>,
    metadata: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    out: &mut FxHashSet<String>,
) {
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    let Some(input) = metadata.source_analysis_input() else {
        return;
    };
    let positions = tokens
        .facts
        .source_binding
        .iter()
        .filter_map(|binding| binding.invocation_site().map(|site| site.offset))
        .chain(tokens.nested_bindings().iter().map(|(offset, _)| *offset));
    let mut visited = FxHashSet::default();
    for offset in positions.filter(|offset| visited.insert(*offset)) {
        let Some(words) =
            tcl_binding::registry_invocation::source_structure::source_registry_words_at(
                semantics.source,
                semantics.analysis,
                offset,
            )
        else {
            continue;
        };
        let Some(bodies) = words.source_expression_script_bodies_at(input, expression_base) else {
            continue;
        };
        for body in bodies {
            collect_original_expression_body_writes(&body, semantics, metadata, out);
        }
    }
}

fn collect_original_expression_body_writes(
    body: &tcl_binding::registry_invocation::OriginalSourceScriptBody,
    semantics: UndefSuppressionSemantics<'_>,
    metadata: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    out: &mut FxHashSet<String>,
) {
    let Some(realm) = semantics.analysis.retained_command_realm() else {
        return;
    };
    let Some(text) = semantics.source.get(body.content_span().as_range()) else {
        return;
    };
    if !body.matches_context(semantics.context)
        || !body.matches_source(
            &tcl_lexer::SourceImage::document(semantics.source),
            semantics.lexer_config,
        )
    {
        return;
    }
    let source = tcl_lexer::SourceMap::new(semantics.source);
    let segments = tcl_source::segment::segment_commands_with_offset_and_config(
        text,
        body.content_span().start(),
        semantics.lexer_config.nested(),
    );
    for segment in segments {
        let tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
            &source,
            semantics.lexer_config,
            &segment,
        );
        let Some(head) = tokens.argv.first() else {
            continue;
        };
        let binding = realm.invocation_at_source("", head.start());
        let Some((_, original)) = binding.original_recorded_command() else {
            continue;
        };
        // The lifted geometry is genuine original syntax. Its own source
        // issuer below validates the complete vector and lookup horizon.
        for nested in tcl_binding::native::checked_lifted_calls(&original, semantics.lexer_config)
            .unwrap_or_default()
        {
            if let Some(nested) = nested.tokens
                && let Some(head) = nested.argv.first()
            {
                collect_original_command_writes(head.start(), semantics, metadata, out);
            }
        }
        collect_original_command_writes(head.start(), semantics, metadata, out);
    }
}

fn collect_original_command_writes(
    offset: u32,
    semantics: UndefSuppressionSemantics<'_>,
    metadata: tcl_binding::registry_invocation::InvocationMetadataContext<'_>,
    out: &mut FxHashSet<String>,
) {
    let Some(realm) = semantics.analysis.retained_command_realm() else {
        return;
    };
    let binding = realm.invocation_at_source("", offset);
    let Some((_, tokens)) = binding.original_recorded_command() else {
        return;
    };
    let Some(footprint) = binding.original_materialized_footprint(
        &tokens,
        semantics.source,
        semantics.context.commands().facts(),
        Some(metadata),
    ) else {
        return;
    };
    let Some(words) =
        tcl_binding::registry_invocation::source_structure::original_registry_words_for_tokens(
            semantics.source,
            semantics.analysis,
            &tokens,
        )
    else {
        return;
    };
    for name in footprint.invocation_writes(&words).names {
        let root = tcl_syntax::naming::split_array_name_braced(&name, true).0;
        if !root.is_empty() {
            out.insert(root.to_owned());
        }
    }
}

/// Names written by a [`tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS`]
/// command whose trailing words are all static literals.
///
/// The lowering only inlines the single-word `eval {script}` shape; a
/// multi-word `eval set l2 hello` stays a `Statement::Barrier`, so SSA sees
/// no definition of `l2` and a later `puts $l2` reads a version-0 origin.
/// Reconstructing the `Tcl_ConcatObj` join here recovers the write without
/// claiming anything the barrier does not already guarantee — name-level and
/// suppress-only, exactly like [`collect_expr_cmd_sub_writes`].
///
/// Gated on [`tcl_registry::BodyKind::Plain`], which is the registry's own
/// record of *whose frame the body runs in*.  `eval` is `Plain` — its script
/// runs in the caller's own frame, so its writes are this function's writes.
/// `uplevel`, `namespace eval`, `namespace inscope`, and `interp eval` are
/// all `Structural`: their scripts write somewhere else entirely, and
/// tclsh8.6.14/9.0.4 confirm the difference —
/// `proc p {} {uplevel 1 set x 5; puts $x}` errors `can't read "x"` because
/// the `set` landed in the *caller's* frame. Suppressing on those would hide
/// a real read-before-set.
pub(super) fn collect_script_concat_writes(
    fu: &tcl_unit::api::FunctionUnit,
    considered: &HashSet<BlockId>,
    semantics: UndefSuppressionSemantics<'_>,
) -> FxHashSet<String> {
    let mut out = FxHashSet::default();
    for &bn in considered {
        let Some(block) = fu.ssa.blocks.get(&bn) else {
            continue;
        };
        for (index, statement) in block.statements.iter().enumerate() {
            if !matches!(
                statement.statement,
                tcl_binding::command_binding::ir::Statement::Barrier { .. }
            ) {
                continue;
            }
            let Some(tokens) =
                tcl_lowering::ssa::SsaSourceView::at_statement(&fu.ssa, bn, index).source_tokens()
            else {
                continue;
            };
            let Some(words) =
                tcl_binding::registry_invocation::source_structure::original_registry_words_for_tokens(
                    semantics.source,
                    semantics.analysis,
                    tokens,
                )
            else {
                continue;
            };
            let same_frame_concat = words.with_source_schema(semantics.context, |schema| {
                schema
                    .semantics
                    .traits
                    .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
                    && schema.semantics.body_kind == tcl_registry::BodyKind::Plain
                    && schema.semantics.body_interpreter == tcl_registry::BodyInterpreter::Current
            }) == Some(true);
            if !same_frame_concat {
                continue;
            }
            let Some(first) = words.roles().and_then(|roles| {
                roles.iter().find_map(|&(index, role)| {
                    (role == tcl_registry::ArgRole::Body).then_some(index)
                })
            }) else {
                continue;
            };
            if words.with_source_schema(semantics.context, |schema| {
                schema.authored_source_script_timing_at(first)
            }) != Some(Some(tcl_registry::ScriptTiming::SameInvocation))
            {
                continue;
            }
            let Some(metadata) =
                fu.invocation_metadata_context(semantics.context.commands().facts())
            else {
                continue;
            };
            let Some(input) = metadata.source_analysis_input() else {
                continue;
            };
            if semantics.analysis.resolved_input.as_ref() != Some(input)
                || input.lexer_config().normalized() != semantics.lexer_config.normalized()
            {
                continue;
            }
            let Some(binding) = tokens.source_binding() else {
                continue;
            };
            let Some(footprint) = binding.original_materialized_footprint(
                tokens,
                semantics.source,
                semantics.context.commands().facts(),
                Some(metadata),
            ) else {
                continue;
            };
            let Some(script) = concatenated_script_value(&words, first) else {
                continue;
            };
            let Ok(script) = std::str::from_utf8(&script) else {
                continue;
            };
            out.extend(footprint.script_writes(script).names);
        }
    }
    out
}

/// Form the effective script bytes from the same selected body suffix.
/// Returns `None` whenever the source spelling cannot establish those bytes.
fn concatenated_script_value(
    words: &tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    first: usize,
) -> Option<Vec<u8>> {
    let tail = &words.arguments()[first..];
    let values: Option<Vec<_>> = tail
        .iter()
        .map(tcl_binding::registry_invocation::EffectiveInvocationWord::literal_bytes)
        .collect();
    let script = if let Some(values) = values {
        match words.dialect().and_then(|dialect| dialect.native_family) {
            Some(tcl_dialect::model::Family::Jim) => tcl_syntax::list::concat_bytes_jim(values),
            Some(
                tcl_dialect::model::Family::Tcl
                | tcl_dialect::model::Family::F5Tcl
                | tcl_dialect::model::Family::F5Irules,
            ) => tcl_syntax::list::concat_bytes(values),
            None => return None,
        }
    } else {
        // Only the genuine braced first value supplies unchanged prefix text
        // when later values are unknown; this is lexical suppression only.
        let word = words
            .operands()
            .get(first)
            .and_then(Option::as_ref)
            .and_then(
                tcl_binding::registry_invocation::source_structure::OriginalOperandSource::word,
            )
            .filter(|word| word.group().kind == tcl_lexer::WordKind::Braced)?;
        let value = tail
            .first()
            .and_then(tcl_binding::registry_invocation::EffectiveInvocationWord::literal_bytes)?;
        if word.group().expand {
            return None;
        }
        value.to_vec()
    };
    Some(script)
}
