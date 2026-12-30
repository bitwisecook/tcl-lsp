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

//! References to **per-object methods** — members an `oo::objdefine` (or
//! `oo::define C self { … }`'s object-side sibling) installs on one object
//! rather than on a class (#2597).
//!
//! The analyser records each declaration in
//! [`AnalysisResult::object_methods`], keyed by the receiver as written
//! (`one`, `$o` → `o`).  A per-object method is reached only through *its*
//! object, so the family is exactly: the declaration(s) filed under one
//! receiver key and binding, every `RECEIVER m` call that names that binding,
//! and every `my m` written inside a method the same object owns.  Another
//! instance of the same class is never a call site.
//!
//! Resolution, lens counts and rename all read this one scan, so they cannot
//! drift from each other.

use rustc_hash::FxHashSet;
use tcl_compiler::analyser::{AnalysisResult, ObjectMethodDef};
use tcl_lexer::Span;
use tcl_registry::definer::DeclaredMemberVisibility;

use super::{
    CommandReceivers, ObjMethodScan, ObjectOverrides, SpanSink, scan_document_regions,
    scan_method_sites,
};

/// The per-object method declaration a cursor or a lens names: every
/// `(receiver key, record)` pair one declaration is filed under (a
/// `foreach o {::a ::b} { oo::objdefine $o … }` files it under `o`, `::a` and
/// `::b` alike).
#[derive(Debug, Clone)]
pub(crate) struct ObjectMethodTarget {
    members: Vec<(String, ObjectMethodDef)>,
}

impl ObjectMethodTarget {
    /// The method's name.
    pub(crate) fn method(&self) -> &str {
        self.members
            .first()
            .map_or("", |(_, record)| record.def.name.as_str())
    }

    /// The first declaration's name span.
    pub(crate) fn decl_span(&self) -> Option<Span> {
        self.members.first().map(|(_, record)| record.def.name_span)
    }

    /// The first receiver key the declaration is filed under.
    pub(crate) fn key(&self) -> &str {
        self.members.first().map_or("", |(key, _)| key.as_str())
    }

    /// Whether the object is written as a variable (`$o`).
    pub(crate) fn is_on_variable(&self, source: &str) -> bool {
        self.members
            .first()
            .is_some_and(|(key, record)| key_is_variable(source, key, record))
    }

    /// The class whose own object the method is installed on, when the
    /// receiver is a class command.
    pub(crate) fn class_object(&self, analysis: &AnalysisResult, source: &str) -> Option<String> {
        self.members
            .iter()
            .find_map(|(key, record)| declared_class_object(analysis, source, key, record))
    }
}

/// Whether `key` names a *variable* the objdefine receiver was written as
/// (`$o` / `${o}` filed under `o`), rather than an object command — the bare
/// word `one`, or the name a `foreach o {::a ::b}` loop folds a `$o` receiver
/// to (`::a`), which is a command a call site spells without a `$`.
fn key_is_variable(source: &str, key: &str, record: &ObjectMethodDef) -> bool {
    let Some(rest) = source.get(record.objdefine_offset as usize..) else {
        return false;
    };
    let word = rest.split(char::is_whitespace).next().unwrap_or("");
    word.starts_with('$') && super::strip_var_decoration(word) == Some(key)
}

/// The class object named by a literal per-object declaration receiver.
fn declared_class_object(
    analysis: &AnalysisResult,
    source: &str,
    key: &str,
    record: &ObjectMethodDef,
) -> Option<String> {
    if key_is_variable(source, key, record) {
        return None;
    }
    class_object_command(analysis, key, record.objdefine_offset)
}

/// Resolve a written class command in its own lexical namespace, following
/// an explicit `namespace import` of the class.
pub(crate) fn class_object_command(
    analysis: &AnalysisResult,
    name: &str,
    offset: u32,
) -> Option<String> {
    if name.starts_with("::") {
        return analysis
            .all_classes
            .get_key_value(name)
            .map(|(key, _)| key.clone());
    }
    let ns = crate::definition::namespace_context_at(
        &analysis.global_scope,
        offset,
        &analysis.namespace_overrides,
    );
    let aliases = super::explicit_import_aliases(analysis);
    crate::definition::resolved_command_name(analysis, &ns, name, &|candidate| {
        analysis.all_classes.contains_key(candidate)
            || analysis.all_procs.contains_key(candidate)
            || aliases.contains_key(candidate)
    })
    .map(|found| aliases.get(&found).cloned().unwrap_or(found))
    .filter(|found| analysis.all_classes.contains_key(found))
}

/// Find a method installed directly on a known class object. A literal
/// receiver may have been recorded under its qualified or relative spelling.
pub(crate) fn class_object_method<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    class_q: &str,
    method: &str,
) -> Option<(&'a str, &'a ObjectMethodDef)> {
    let keys = std::iter::once(class_q).chain(
        class_q
            .match_indices("::")
            .map(|(at, _)| &class_q[at + 2..]),
    );
    let mut matches = keys.flat_map(|key| {
        analysis
            .object_methods
            .get_key_value(key)
            .into_iter()
            .flat_map(|(key, records)| {
                records.iter().filter_map(move |record| {
                    (record.def.name == method
                        && declared_class_object(analysis, source, key, record).as_deref()
                            == Some(class_q))
                    .then_some((key.as_str(), record))
                })
            })
    });
    let target = matches.next()?;
    matches.next().is_none().then_some(target)
}

/// Whether `other` and `record` belong to the same receiver binding: always
/// for an object-command receiver (one global command), and the same
/// innermost proc / method frame for a variable receiver, so two unrelated
/// locals both named `o` stay different objects.
fn same_binding(
    analysis: &AnalysisResult,
    source: &str,
    key: &str,
    record: &ObjectMethodDef,
    other: &ObjectMethodDef,
) -> bool {
    same_binding_at(analysis, source, key, record, other.objdefine_offset)
}

/// [`same_binding`] against an `oo::objdefine` receiver written at `offset`.
fn same_binding_at(
    analysis: &AnalysisResult,
    source: &str,
    key: &str,
    record: &ObjectMethodDef,
    offset: u32,
) -> bool {
    if key_is_variable(source, key, record) {
        return crate::definition::variable_scope_extent(analysis, key, record.objdefine_offset)
            == crate::definition::variable_scope_extent(analysis, key, offset);
    }
    declared_class_object(analysis, source, key, record).is_none_or(|class_q| {
        class_object_command(analysis, key, offset).as_ref() == Some(&class_q)
    })
}

/// Every declaration record filed under `key` (sorted keys, source order) —
/// the deterministic view the resolvers iterate.
fn sorted_records(analysis: &AnalysisResult) -> Vec<(&str, &ObjectMethodDef)> {
    let mut keys: Vec<&String> = analysis.object_methods.keys().collect();
    keys.sort();
    keys.into_iter()
        .flat_map(|key| {
            analysis.object_methods[key]
                .iter()
                .map(move |record| (key.as_str(), record))
        })
        .collect()
}

/// The target whose declaration name span is `name_span` — every key the
/// declaration is filed under.
pub(crate) fn object_method_target_for_decl(
    analysis: &AnalysisResult,
    name_span: Span,
) -> Option<ObjectMethodTarget> {
    let members: Vec<(String, ObjectMethodDef)> = sorted_records(analysis)
        .into_iter()
        .filter(|(_, record)| record.def.name_span == name_span)
        .map(|(key, record)| (key.to_owned(), record.clone()))
        .collect();
    (!members.is_empty()).then_some(ObjectMethodTarget { members })
}

/// The per-object method the cursor names, in any of its three spellings:
/// the declaration's own name word, an external `RECEIVER m` / `$o m` call
/// whose receiver resolves to the object that owns the method, or a `my m`
/// written inside one of that object's own methods.
pub(crate) fn object_method_target_at_cursor(
    analysis: &AnalysisResult,
    source: &str,
    line: u32,
    character: u32,
) -> Option<ObjectMethodTarget> {
    if analysis.object_methods.is_empty() {
        return None;
    }
    let line_index = tcl_lexer::LineIndex::new(source);
    let cursor = crate::definition::byte_offset_at(&line_index, source, line, character);
    if let Some(record) = sorted_records(analysis)
        .into_iter()
        .map(|(_, record)| record)
        .find(|record| {
            let span = record.def.name_span;
            !span.is_empty() && span.start() <= cursor && cursor <= span.end()
        })
    {
        return object_method_target_for_decl(analysis, record.def.name_span);
    }
    let (inst, method, is_dollar) = crate::definition::instance_method_at_cursor(
        source,
        line,
        character,
        crate::definition::dialect_config(analysis),
    )?;
    if crate::definition::is_self_dispatch_keyword(&inst) {
        return own_method_called_through_my(analysis, source, &method, cursor);
    }
    if !is_dollar {
        let class_q = crate::definition::class_object_receiver_class(analysis, &inst, cursor)
            .or_else(|| class_object_command(analysis, &inst, cursor));
        if let Some(class_q) = class_q
            && let Some((key, record)) = class_object_method(analysis, source, &class_q, &method)
        {
            return (record.def.visibility == DeclaredMemberVisibility::Public.as_str()).then(
                || ObjectMethodTarget {
                    members: vec![(key.to_owned(), record.clone())],
                },
            );
        }
    }
    let record = crate::definition::object_method_record_at(
        analysis, source, &inst, &method, line, character,
    )?;
    // A variable receiver reaches only a method defined through a variable
    // of that name, and a command receiver only one defined on that command —
    // `$one ping` is not a call on the object command `one`.
    (key_is_variable(source, &inst, record) == is_dollar).then(|| ObjectMethodTarget {
        members: vec![(inst, record.clone())],
    })
}

/// The per-object method `method` that a `my method` at `cursor` reaches:
/// the cursor sits inside the body of a method one object owns, and `my`
/// dispatches on that same object, per-object table first.
fn own_method_called_through_my(
    analysis: &AnalysisResult,
    source: &str,
    method: &str,
    cursor: u32,
) -> Option<ObjectMethodTarget> {
    let (key, owner) = sorted_records(analysis)
        .into_iter()
        .filter(|(_, record)| {
            let body = record.def.body_span;
            !body.is_empty() && body.start() <= cursor && cursor <= body.end()
        })
        .min_by_key(|(_, record)| record.def.body_span.end() - record.def.body_span.start())?;
    let sibling = analysis.object_methods[key].iter().find(|record| {
        record.def.name == method && same_binding(analysis, source, key, owner, record)
    })?;
    Some(ObjectMethodTarget {
        members: vec![(key.to_owned(), sibling.clone())],
    })
}

/// The declaration spans and call-site spans of `target` — the one scan the
/// references, lens and rename providers share.  The call sites include the
/// object's own definition words that name the method (`filter m`,
/// `deletemethod m`, `renamemethod m …`, `forward f my m`, `export m`).
pub(crate) fn object_method_spans(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: &ObjectMethodTarget,
) -> (Vec<Span>, Vec<Span>) {
    let spans = object_method_spans_checked(source, dialect, analysis, target);
    (spans.decls, spans.calls)
}

/// [`object_method_spans`], plus whether every `oo::objdefine` block of the
/// object was located.
pub(crate) struct ObjectMethodSpans {
    /// The declaration name spans.
    pub(crate) decls: Vec<Span>,
    /// Call sites and definition words naming the method.
    pub(crate) calls: Vec<Span>,
    /// An `oo::objdefine` block of the object that the definition-word scan
    /// could not reach — it may name the method in a word no edit covers.
    pub(crate) unlocated_block: bool,
}

/// See [`ObjectMethodSpans`].
pub(crate) fn object_method_spans_checked(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: &ObjectMethodTarget,
) -> ObjectMethodSpans {
    let mut decls: Vec<Span> = Vec::new();
    let mut calls: Vec<Span> = Vec::new();
    let mut seen_calls: FxHashSet<(u32, u32)> = FxHashSet::default();
    let mut unlocated_block = false;
    for (key, record) in &target.members {
        let (words, unlocated) = definition_word_sites(source, dialect, analysis, key, record);
        unlocated_block |= unlocated;
        for span in words {
            if seen_calls.insert((span.start(), span.end())) {
                calls.push(span);
            }
        }
        let siblings: Vec<&ObjectMethodDef> = analysis
            .object_methods
            .get(key)
            .into_iter()
            .flatten()
            .filter(|other| same_binding(analysis, source, key, record, other))
            .collect();
        for other in siblings.iter().filter(|o| o.def.name == record.def.name) {
            if !decls.contains(&other.def.name_span) {
                decls.push(other.def.name_span);
            }
        }
        for span in external_call_sites(source, dialect, analysis, key, record) {
            if seen_calls.insert((span.start(), span.end())) {
                calls.push(span);
            }
        }
        let bodies: Vec<Span> = siblings
            .iter()
            .map(|other| other.def.body_span)
            .filter(|body| !body.is_empty())
            .collect();
        let public = record.def.visibility == DeclaredMemberVisibility::Public.as_str();
        for span in scan_method_sites(source, dialect, &bodies, &record.def.name, None, public) {
            if seen_calls.insert((span.start(), span.end())) {
                calls.push(span);
            }
        }
    }
    decls.sort_by_key(|span| span.start());
    calls.retain(|span| !decls.contains(span));
    calls.sort_by_key(|span| span.start());
    ObjectMethodSpans {
        decls,
        calls,
        unlocated_block,
    }
}

/// The definition words naming `record`'s method in every `oo::objdefine`
/// block of its binding (#2683), and whether any of those blocks went
/// unlocated.  The analyser files each block's receiver offset on the
/// binding's [`tcl_compiler::analyser::types::ObjectMemberState`], so a block
/// that declares nothing (`oo::objdefine solo deletemethod m`) is found too.
fn definition_word_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    key: &str,
    record: &ObjectMethodDef,
) -> (Vec<Span>, bool) {
    let blocks: FxHashSet<u32> = analysis
        .object_member_state
        .get(key)
        .into_iter()
        .flatten()
        .filter(|state| same_binding_at(analysis, source, key, record, state.anchor_offset))
        .flat_map(|state| state.block_offsets.iter().copied())
        .collect();
    if blocks.is_empty() {
        return (Vec::new(), false);
    }
    let (spans, located) =
        super::object_member_reference_spans(source, dialect, &blocks, &record.def.name);
    (spans, !blocks.is_subset(&located))
}

/// Every `RECEIVER m` / `$o m` dispatch in the document that reaches the
/// object `record` was declared on.
fn external_call_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    key: &str,
    record: &ObjectMethodDef,
) -> Vec<Span> {
    let is_variable = key_is_variable(source, key, record);
    let var_set: FxHashSet<&str> = if is_variable {
        std::iter::once(key).collect()
    } else {
        FxHashSet::default()
    };
    let mut receivers = CommandReceivers::default();
    if let Some(class_q) = declared_class_object(analysis, source, key, record) {
        receivers.import_aliases = super::explicit_import_aliases(analysis);
        receivers.add_class_target(&class_q);
    } else if !is_variable {
        receivers.object_commands.insert(key.to_owned());
    }
    let lattice_family = FxHashSet::default();
    let registry = crate::registry_for_dialect_profile(dialect);
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    let ctx = ObjMethodScan {
        source,
        dialect,
        registry,
        identities: &identities,
        analysis,
        var_set: &var_set,
        lattice_family: &lattice_family,
        receivers: &receivers,
        method: &record.def.name,
        shifted_region: None,
        callback_dispatch_allowed: record.def.visibility
            == DeclaredMemberVisibility::Public.as_str(),
        callbacks_only: false,
        object_overrides: ObjectOverrides::Include,
        workspace: None,
    };
    let mut out: Vec<Span> = Vec::new();
    let mut seen: FxHashSet<(u32, u32)> = FxHashSet::default();
    let mut sink = SpanSink {
        out: &mut out,
        seen: &mut seen,
    };
    scan_document_regions(ctx, &mut sink);
    if is_variable {
        // The scan matches the variable's spelling; only a site in the same
        // frame as the objdefine names the same variable.
        let home = crate::definition::variable_scope_extent(analysis, key, record.objdefine_offset);
        out.retain(|span| {
            crate::definition::variable_scope_extent(analysis, key, span.start()) == home
        });
    }
    out
}

/// Whether the call `RECEIVER method` written at `offset` reaches a per-object
/// method rather than the class chain: the receiver (`raw` is the head's
/// source text, `is_variable` says it was a `$` substitution) names an object
/// whose `oo::objdefine` table declares `method` for the same binding.
pub(super) fn object_overrides_method(
    analysis: &AnalysisResult,
    source: &str,
    (raw, is_variable): (&str, bool),
    method: &str,
    offset: u32,
) -> bool {
    if analysis.object_methods.is_empty() {
        return false;
    }
    let key = if is_variable {
        match super::strip_var_decoration(raw) {
            Some(name) => name,
            None => return false,
        }
    } else {
        raw
    };
    analysis.object_methods.get(key).is_some_and(|records| {
        records.iter().any(|record| {
            record.def.name == method
                && key_is_variable(source, key, record) == is_variable
                && (!is_variable
                    || crate::definition::variable_scope_extent(analysis, key, offset)
                        == crate::definition::variable_scope_extent(
                            analysis,
                            key,
                            record.objdefine_offset,
                        ))
        })
    })
}
