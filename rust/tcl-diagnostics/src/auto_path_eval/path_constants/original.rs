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

//! Explicit path source advice from one complete retained analysis.

use super::{PathConstantAssignments, PathConstantValue, PathConstantWrite, Scope, effect_barrier};
use crate::analyser::AnalysisResult;
use tcl_binding::registry_invocation::source_structure::{
    OriginalRegistryWords, source_registry_words,
};
use tcl_lexer::{LexerConfig, NativeWord, SourceImage};
use tcl_registry::model::ContextRegistry;

struct PathSourceContext<'a> {
    source: &'a str,
    analysis: &'a AnalysisResult,
    context: &'a ContextRegistry,
}

/// Raw path assignments before a source cut's actual handler head. This omits
/// the current `SourceLoad` barrier, never a preceding opaque/write barrier.
/// Physical filename and genuine imported global homes remain host-owned;
/// no runtime value, local-cell import or child-return continuity is granted.
pub trait SourceCutPathAdvice {
    /// The assignments before the handler, read from the cut's parent report.
    fn path_advice_before_handler(
        &self,
        parent: &AnalysisResult,
    ) -> Option<PathConstantAssignments>;
}

impl SourceCutPathAdvice
    for tcl_binding::registry_invocation::source_structure::OriginalProjectSourceCurrentCut
{
    fn path_advice_before_handler(
        &self,
        parent: &AnalysisResult,
    ) -> Option<PathConstantAssignments> {
        let head = self.handler_head_word(parent)?;
        path_constant_prefix_for_source_analysis(
            head.image().try_text().ok()?,
            parent,
            head.span().start(),
        )
    }
}

/// Exact conditional path prefix selected by a checked source cut. This is
/// raw source advice; physical filenames and conditional import homes remain
/// separate caller obligations, never runtime variable values.
fn path_constant_prefix_for_source_analysis(
    source: &str,
    analysis: &AnalysisResult,
    head: u32,
) -> Option<PathConstantAssignments> {
    if let Some(region) = analysis.original_source_region() {
        return Some(region.path_inventory(analysis)?.before(head));
    }
    tcl_binding::command_binding::body_report::current_analysis(source, analysis)?;
    let input = analysis.resolved_input.as_ref()?;
    let realm = analysis.retained_command_realm_arc()?;
    let image = SourceImage::document(source);
    let assignments = if let Some(point) = realm
        .source_bindings_ref()
        .original_inherited_source_entry()
    {
        let namespace = point.namespace().advisory_key()?;
        let commands = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            0,
            input.lexer_config(),
        );
        let mut assignments = PathConstantAssignments::default();
        extend_path_constant_assignments_from_analysis_commands(
            source,
            analysis,
            &commands,
            Some(&namespace),
            &mut assignments,
        )
        .then_some(())?;
        assignments
    } else {
        analysis.path_constant_assignments.clone()
    };
    assignments
        .matches_source_owner(input, &image, realm)
        .then_some(())?;
    Some(assignments.before(head))
}

/// Path advice for a conditional source region, read from the report that
/// issued it.
pub trait ConditionalRegionPathInventory {
    /// Raw conditional path advice only from this issuer's actual remaining
    /// commands and checked namespace geometry. No whole inventory, native
    /// cell/value, completed child effect or import continuity is supplied.
    fn path_inventory(&self, analysis: &AnalysisResult) -> Option<PathConstantAssignments>;
}

impl ConditionalRegionPathInventory
    for tcl_binding::command_binding::OriginalSourceConditionalRegion
{
    fn path_inventory(&self, analysis: &AnalysisResult) -> Option<PathConstantAssignments> {
        let (commands, namespace) = self.original_path_commands(analysis)?;
        let namespace = namespace.advisory_key()?;
        let source = self.source_image().try_text().ok()?;
        let mut out = PathConstantAssignments::default();
        extend_path_constant_assignments_from_analysis_commands(
            source,
            analysis,
            &commands,
            Some(&namespace),
            &mut out,
        )
        .then_some(out)
    }
}

/// Inventory source writes under the actual image, availability and full
/// grammar. This is explicit conditional path advice, not observed values,
/// entered namespaces, native cells or successful command execution. An
/// unavailable naming recipe or stale retained input declines the inventory.
#[must_use]
pub fn constant_path_assignments_from_analysis(
    source: &str,
    analysis: &AnalysisResult,
) -> Option<PathConstantAssignments> {
    let input = analysis.resolved_input.as_ref()?;
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    );
    let mut out = PathConstantAssignments::default();
    extend_path_constant_assignments_from_analysis_commands(
        source, analysis, &commands, None, &mut out,
    )
    .then_some(out)
}

/// Extend source advice under the actual complete analysis. The optional seed
/// is explicitly constructed source namespace geometry, never an entered
/// native namespace. Missing/stale premises withdraw prior batch facts.
pub(crate) fn extend_path_constant_assignments_from_analysis_commands(
    source: &str,
    analysis: &AnalysisResult,
    batch: &[tcl_source::segment::SegmentedCommand],
    namespace: Option<&str>,
    out: &mut PathConstantAssignments,
) -> bool {
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let Some((selected, root)) = prepare_inventory(source, analysis, namespace, out) else {
        out.clear();
        return false;
    };
    let pending = batch
        .iter()
        .rev()
        .cloned()
        .map(|command| (command, root.clone()))
        .collect();
    if selected.collect(pending, out).is_none() {
        out.clear();
        return false;
    }
    out.recorded_end = batch
        .iter()
        .map(|command| command.execution_span(source).end())
        .max()
        .unwrap_or(out.recorded_end)
        .max(out.recorded_end);
    true
}

fn prepare_inventory<'a>(
    source: &'a str,
    analysis: &'a AnalysisResult,
    namespace: Option<&str>,
    out: &mut PathConstantAssignments,
) -> Option<(PathSourceContext<'a>, Scope)> {
    let input = analysis.resolved_input.as_ref()?;
    let config = input.lexer_config();
    let image = SourceImage::document(source);
    let realm = analysis.retained_command_realm_arc()?;
    let policy = super::authored_policy(input.analyser_profile())?;
    if analysis.body_lexer_config != Some(config)
        || !analysis.matches_original_source_image(&image, config)
    {
        return None;
    }
    let selected = PathSourceContext {
        source,
        analysis,
        context: input.borrowed_context_registry(),
    };
    let root = Scope {
        id: 0,
        start: 0,
        end: u32::MAX,
        namespace: namespace.unwrap_or_default().to_owned(),
        local: namespace.is_some()
            && policy.recipe() == tcl_syntax::naming::NativeNameProtocol::Jim084,
    };
    let same = out.source_input.as_ref() == Some(input)
        && out.source_image.as_ref() == Some(&image)
        && out
            .source_realm
            .as_ref()
            .is_some_and(|prior| prior.is(realm))
        && out.scopes.first() == Some(&root);
    if !same {
        let prefix = out.recorded_end;
        if prefix != 0
            && out
                .source_image
                .as_ref()
                .and_then(|prior| prior.bytes().get(..prefix as usize))
                != source.as_bytes().get(..prefix as usize)
        {
            return None;
        }
        *out = PathConstantAssignments {
            policy: Some(policy),
            source_config: Some(config),
            source_input: Some(input.clone()),
            source_image: Some(image),
            source_realm: Some(tcl_binding::realm::RealmIdentity::new(realm)),
            recorded_end: 0,
            ..PathConstantAssignments::default()
        };
        out.scopes.push(root.clone());
        if prefix != 0 {
            let text = source.get(..prefix as usize)?;
            selected.collect(commands(text, 0, config, &root), out)?;
            out.recorded_end = prefix;
        }
    }
    Some((selected, root))
}

fn commands(
    source: &str,
    base: u32,
    config: LexerConfig,
    scope: &Scope,
) -> Vec<(tcl_source::segment::SegmentedCommand, Scope)> {
    tcl_source::segment::segment_commands_with_offset_and_config(source, base, config)
        .into_iter()
        .rev()
        .map(|command| (command, scope.clone()))
        .collect()
}

fn operand(words: &OriginalRegistryWords, argument: usize) -> Option<&NativeWord> {
    words.operands().get(argument)?.as_ref()?.word()
}
fn name(words: &OriginalRegistryWords, argument: usize) -> Option<&str> {
    operand(words, argument)?;
    let bytes = words.arguments().get(argument)?.literal_bytes()?;
    if tcl_syntax::naming::split_element_ref_bytes(bytes).is_some() {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

impl PathSourceContext<'_> {
    fn collect(
        &self,
        mut pending: Vec<(tcl_source::segment::SegmentedCommand, Scope)>,
        out: &mut PathConstantAssignments,
    ) -> Option<()> {
        while let Some((command, scope)) = pending.pop() {
            let at = command.span.start();
            let Some(words) = source_registry_words(self.source, self.analysis, &command) else {
                out.barriers.push(effect_barrier(&command));
                continue;
            };
            let Some((namespace, assignments, traits, lowering)) =
                words.with_source_schema(self.context, |schema| {
                    (
                        schema.authored_source_namespace_body_arguments(),
                        schema.authored_source_assignment_arguments(),
                        schema.semantics.traits,
                        schema.semantics.lowering_hook,
                    )
                })
            else {
                out.barriers.push(effect_barrier(&command));
                continue;
            };
            if let Some(layout) = namespace {
                if let Some(child) =
                    self.namespace_body(&words, &scope, layout, out.policy?.recipe())
                {
                    let text = self.source.get(child.start as usize..child.end as usize)?;
                    pending.extend(commands(
                        text,
                        child.start,
                        self.analysis.body_lexer_config?,
                        &child,
                    ));
                    out.scopes.push(child);
                } else {
                    out.barriers.push(at);
                }
                continue;
            }
            out.unavailable_scopes.extend(
                words
                    .source_script_bodies(self.context)
                    .into_iter()
                    .map(|body| {
                        let span = body.content_span();
                        (span.start(), span.end())
                    }),
            );
            if matches!(
                lowering,
                Some(
                    tcl_registry::hooks::LoweringHookId::Eval
                        | tcl_registry::hooks::LoweringHookId::Uplevel
                        | tcl_registry::hooks::LoweringHookId::Apply
                        | tcl_registry::hooks::LoweringHookId::NamespaceEval
                )
            ) {
                out.barriers.push(command.span.end());
            }
            let Some(pairs) = assignments else {
                out.barriers.push(effect_barrier(&command));
                continue;
            };
            let declares = traits.contains(tcl_registry::Traits::CREATES_SCOPE_ALIAS);
            if pairs.is_empty() {
                self.poison_writes(&words, &scope, at, out);
            } else {
                for (name, value) in pairs {
                    self.assignment(&words, &scope, at, (name, value, declares), out);
                }
            }
        }
        Some(())
    }

    fn namespace_body(
        &self,
        words: &OriginalRegistryWords,
        scope: &Scope,
        (name_index, body_index): (usize, usize),
        protocol: tcl_syntax::naming::NativeNameProtocol,
    ) -> Option<Scope> {
        operand(words, name_index)?;
        let name = std::str::from_utf8(words.arguments().get(name_index)?.literal_bytes()?).ok()?;
        let body_word = operand(words, body_index)?;
        let body = words
            .source_script_bodies(self.context)
            .into_iter()
            .find(|body| body.original_container() == body_word)?;
        let content = body.content_span();
        if words.arguments().get(body_index)?.literal_bytes()?
            != self.source.as_bytes().get(content.as_range())?
        {
            return None;
        }
        let namespace = match protocol {
            tcl_syntax::naming::NativeNameProtocol::C(_) => {
                tcl_syntax::naming::qualify_namespace(&scope.namespace, name)
            }
            tcl_syntax::naming::NativeNameProtocol::Jim084 => {
                super::jim_namespace(protocol, &scope.namespace, name)?
            }
        };
        Some(Scope {
            id: content.start(),
            start: content.start(),
            end: content.end(),
            namespace,
            local: protocol == tcl_syntax::naming::NativeNameProtocol::Jim084,
        })
    }

    fn assignment(
        &self,
        words: &OriginalRegistryWords,
        scope: &Scope,
        at: u32,
        (name_index, value_index, declares): (usize, Option<usize>, bool),
        out: &mut PathConstantAssignments,
    ) {
        let value = value_index.map_or(PathConstantValue::Declared, |argument| {
            self.value(words, argument)
                .unwrap_or(PathConstantValue::Poisoned)
        });
        let written = name(words, name_index);
        let Some((home, name, alias)) =
            written.and_then(|name| super::target(out, scope, name, declares))
        else {
            if !written.is_some_and(|name| super::unsettled_write(out, scope, name, at, value)) {
                out.barriers.push(at);
            }
            return;
        };
        out.writes.push(PathConstantWrite {
            name,
            ns: scope.namespace.clone(),
            at,
            value,
            home,
            scope: scope.id,
            alias,
        });
    }

    fn value(&self, words: &OriginalRegistryWords, argument: usize) -> Option<PathConstantValue> {
        let word = operand(words, argument)?;
        if let Some(bytes) = words.arguments().get(argument)?.literal_bytes() {
            return Some(PathConstantValue::Raw {
                text: std::str::from_utf8(bytes).ok()?.to_owned(),
                literal: true,
            });
        }
        super::super::capture_source_path_expression(self.source, self.analysis, word)
            .map(PathConstantValue::Original)
    }

    fn poison_writes(
        &self,
        words: &OriginalRegistryWords,
        scope: &Scope,
        at: u32,
        out: &mut PathConstantAssignments,
    ) {
        for &(argument, role) in words.roles().unwrap_or_default() {
            if role == tcl_registry::ArgRole::VarWrite {
                self.assignment(words, scope, at, (argument, None, false), out);
                if let Some(write) = out.writes.last_mut().filter(|write| write.at == at) {
                    write.value = PathConstantValue::Poisoned;
                }
            }
        }
    }
}

/// Check original nested source schema correspondence before a caller uses
/// the standalone path-expression algebra. This does not prove its result or
/// execution: known replacements, missing source operands and stale images
/// cannot supply the algebra's command premises.
#[must_use]
pub fn path_source_word_is_available(
    source: &str,
    analysis: &AnalysisResult,
    word: &NativeWord,
) -> bool {
    super::super::capture_source_path_expression(source, analysis, word).is_some()
}
