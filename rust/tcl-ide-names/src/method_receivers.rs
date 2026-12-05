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

//! Readonly class and method receiver queries over retained document analysis.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::original_context::CurrentSourcePosition;
use tcl_ide_model::source_structure::original_method_site_at;

/// The qualified name of the class whose body contains `offset`, if any —
/// the enclosing class for `my`-call dispatch and every other "which class
/// am I lexically inside" query in this crate.
///
/// Consults [`AnalysisResult::class_body_spans`] rather than
/// `ClassDef::body_span` alone: a class extended via a *separate*
/// `oo::define ClassName { ... }` block (real corpus shape:
/// `ticklecharts::chart`'s `oo::class create` at one line, every method
/// added via a later, separate `oo::define` block) has textually disjoint
/// body spans, not one contiguous range — `body_span` alone only ever
/// covers the *first* one recorded.  Ties (nested definitions) resolve to
/// the narrowest containing span.
///
/// The single canonical implementation of this check: every other module in
/// this crate calls it rather than keeping its own copy, so the multi-span
/// rule applies everywhere uniformly.
#[must_use]
pub fn enclosing_class_at(analysis: &AnalysisResult, offset: u32) -> Option<&str> {
    analysis
        .class_body_spans
        .iter()
        .filter(|(_, span)| span.start() < offset && offset < span.end())
        .min_by_key(|(_, span)| span.end() - span.start())
        .map(|(name, _)| name.as_str())
}

/// Which of a class's two method buckets a dispatch receiver reaches,
/// used by method definition and,
/// via [`logical_receiver_candidate_at`], by every other consumer of
/// [`logical_receiver_candidate_at`] that also needs its own method lookup
/// restricted to the matching bucket (`completion.rs`'s `method_items`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MethodBucket {
    /// `$obj method` / `my method` — dispatch on an *instance*:
    /// `methods` only, never `class_methods` (a class-side method is
    /// never itself instance-callable — real tclsh raises `unknown
    /// method` for it, so `ActiveRecord create rec1; rec1 find` must not
    /// resolve to the class-side `find`).
    Instance,
    /// `CLASS method` — dispatch on the class's own bound command:
    /// `class_methods` only (a class-side method is never
    /// itself instance-callable — `completion.rs`'s `method_items` already
    /// documents and implements this same exclusion for its instance-side
    /// suggestions). An ancestor-provided entry is accepted only when it
    /// is NOT `is_self_method` — a plain `TclOO` `self method` is visible
    /// only on the exact class that declared it (confirmed against
    /// tclsh: a subclass with no override does not gain it), unlike
    /// `ooutil`'s `classmethod` keyword, which does propagate to a
    /// subclass's own bound command via its `Delegate`-mixin machinery. A
    /// provider matching the receiver class itself is always accepted
    /// regardless (it's not "inherited" there, it's the direct owner).
    Class,
}

/// Canonicalise a written `nextto` class name to the qualified form keyed in
/// `all_classes`, or `None` when the name does not resolve unambiguously.
///
/// A `TclOO` member body resolves a command word through the object's own
/// namespace, the registry's implicit member-body path, then `::` — never the
/// class's declaring namespace (tclsh 8.6.18 / 9.0.4: `nextto A` inside
/// `::Ns::B` raises `A does not refer to an object`). A class created inside
/// the object namespace at run time is not distinguished from a root class,
/// so the root lookup answers unless the name reaches a class under a path
/// namespace first; that case is refused rather than guessed. Outside a
/// member body the written scope resolves it.
#[must_use]
pub fn canonicalise_class(analysis: &AnalysisResult, at: u32, name: &str) -> Option<String> {
    use tcl_diagnostics::analyser::class_hierarchy::{
        resolve_written_class_name, resolve_written_class_name_in_scope, source_namespace_at,
    };
    let path = tcl_diagnostics::analyser::scope::implicit_command_namespace_path_at(
        &analysis.global_scope,
        at,
    );
    if path.is_empty() {
        let namespace = source_namespace_at(&analysis.global_scope, at)?;
        return resolve_written_class_name_in_scope(name, namespace, &analysis.all_classes);
    }
    let shadowed = !tcl_syntax::naming::is_absolute(name)
        && path.iter().any(|namespace| {
            resolve_written_class_name(
                &tcl_syntax::naming::qualify(namespace, name),
                &analysis.all_classes,
            )
            .is_some()
        });
    if shadowed {
        return None;
    }
    resolve_written_class_name(name, &analysis.all_classes)
}

/// Current complete command-head and selector syntax. Actual receiver identity,
/// method visibility and source edits require their independent owners.
#[must_use]
pub fn original_instance_method_at_cursor(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<(String, String, bool)> {
    let cursor = CurrentSourcePosition::capture(source, analysis, line, character)?.offset();
    original_method_site_at(source, analysis, cursor)
}

/// Logical method-completion candidates retain their class and bucket together.
/// Bare names require an authored instance-command declaration or class name;
/// a variable receiver requires its positioned unique class projection. Native
/// source construction and temporal receiver identity retain separate owners.
#[must_use]
pub fn logical_receiver_candidate_at<'a>(
    analysis: &'a AnalysisResult,
    receiver: &str,
    is_dollar: bool,
    offset: u32,
) -> Option<(&'a String, MethodBucket)> {
    // Logical declaration advice is the sole compatibility ingress. Native
    // source construction and current receiver identity retain separate owners.
    if !analysis.allows_lexical_declaration_advice() {
        return None;
    }
    if is_dollar {
        return lattice_singleton_class(analysis, receiver, offset)
            .map(|class| (class, MethodBucket::Instance));
    }
    if analysis.created_instance_commands.contains(receiver)
        && let Some(class) = analysis.instance_classes.get(receiver)
    {
        return Some((class, MethodBucket::Instance));
    }
    let qualified = tcl_diagnostics::analyser::class_hierarchy::resolve_written_class_name(
        receiver,
        &analysis.all_classes,
    )?;
    analysis
        .all_classes
        .get(&qualified)
        .map(|class| (&class.qualified_name, MethodBucket::Class))
}

/// The unique class of the original variable read containing `offset`, or
/// `None` when its reaching contents are unknown or admit multiple classes.
#[must_use]
pub fn lattice_singleton_class<'a>(
    analysis: &'a AnalysisResult,
    receiver: &str,
    offset: u32,
) -> Option<&'a String> {
    let classes = analysis
        .object_handle_facts
        .classes_in_scope(offset, receiver)?;
    if classes.len() != 1 {
        return None;
    }
    classes.iter().next()
}
