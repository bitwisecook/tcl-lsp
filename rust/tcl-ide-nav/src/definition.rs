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

//! Definition and declaration source selection.
//!
//! Native naming profiles select retained original inputs before presenting a
//! location. The complete current source image, full lexer configuration and
//! selected Registry must agree with the analysis. A missing, stale or unknown
//! original query is terminal; reporting labels cannot reconstruct that query.
//!
//! The local provider composes the shared readonly owners:
//!
//! * [`tcl_ide_names::namespace_symbol`] selects exact namespace bytes and policy,
//!   including written implicit-parent geometry.
//! * [`tcl_ide_names::variable_symbol`] selects an authentic variable occurrence and
//!   its source frame, then exposes matching declaration spans. This grants no
//!   runtime cell, value or observer capability.
//! * [`tcl_ide_names::method_symbol`] keeps an actual call-point method entry separate
//!   from a possible source declaration. Own-object workers retain their own
//!   allocation and generation; class and instance tables cannot replace them.
//! * Original procedure and class lookups retain their selected source
//!   allocation. Alias and renamed routes can lead to that allocation without
//!   becoming direct declaration spellings or editable references.
//!
//! Source-declaration advice requires a unique current original candidate.
//! Repeated publications, earlier occupied non-class slots and unresolved
//! operands are preserved as selection boundaries. Exact expression function
//! occurrences use their independently selected fixed-table or command-lookup
//! purpose; an expression identifier is not fabricated as a command-head word.
//!
//! The server supplies independently owned current document inventories for
//! workspace selection. A returned byte span supplies source geometry only;
//! conversion to an LSP range does not issue identity or edit permission.
//! Type-definition and implementation navigation use their own typed readonly
//! declaration and relation owners rather than a nominal object-type map.
//!
//! Profiles that explicitly allow lexical declaration advice retain a separate
//! compatibility path. Its reporting procedure/class/variable maps, namespace
//! helpers and bounded legacy member scans do not participate in Native
//! original selection. BIG-IP configuration object navigation is a separate
//! dialect consumer and does not supply Tcl command or cell authority.

use crate::method_definition::instance_method_definition;
use tcl_binding::signature_scan::types::SignatureCommandAliasTarget;
use tcl_diagnostics::analyser::{AnalysisResult, Scope};
use tcl_ide_model::MAX_SCOPE_WALK_DEPTH;
use tcl_ide_model::original_context::CurrentSourcePosition;
use tcl_ide_model::positions::{LspRange, span_to_range};
use tcl_ide_model::{profile_for_analysis, registry_for_analysis};
use tcl_ide_names::call_resolution::{
    CallResolution, ProgramExports, command_indirection, ensemble_called_procedure,
    namespace_context_at, object_may_answer_first, offset_is_command_head,
    program_forced_import_abstains, resolve_called_proc, resolve_class_target_at,
    resolved_indirect_head_target,
};
use tcl_ide_names::called_constructor::called_constructor_at;
use tcl_ide_names::command_invocation::invocation_reference_at;
use tcl_ide_names::itcl_class_procs::itcl_class_proc_declaration;
use tcl_ide_names::method_receivers::original_instance_method_at_cursor;
use tcl_ide_names::object_dispatch::lookup_class_member;
use tcl_ide_names::variable_queries::{
    ParamListPosition, lookup_var_read_at, parameter_list_position_at,
    substituting_var_at_position, var_def_at_declaration_offset,
};
use tcl_ide_names::written_member::{WrittenMember, written_member_at};
use tcl_lexer::{LineIndex, Span};

/// Compute "go-to-definition" locations for the symbol at the
/// cursor.
///
/// Returns an empty vector when no recognisable symbol is at
/// the position or when the symbol's definition isn't in the
/// current document.
///
/// Document-only: equivalent to [`definition_with`] with no whole-program
/// view. A host that has a workspace index should call that instead — a
/// `namespace import -force` whose export lives in another file is invisible
/// here (see [`tcl_ide_names::namespace_import::NamespaceExportOracle`]).
#[must_use]
pub fn definition(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<LspRange> {
    definition_with(source, line, character, analysis, None)
}

/// The declaration that a call in a child interpreter's script reaches. A child
/// shares no command with another interpreter, so an empty answer ends the search.
fn child_interpreter_definition(analysis: &AnalysisResult, cursor: u32) -> Option<Vec<Span>> {
    let declared = |name: &str| {
        let procedure = analysis.all_procs.get(name).map(|own| own.name_span);
        procedure.or_else(|| analysis.all_classes.get(name).map(|own| own.name_span))
    };
    if !is_in_child_interpreter(&analysis.global_scope, cursor, 0) {
        return None;
    }
    let mut calls = analysis
        .command_invocations
        .iter()
        .filter(|call| call.range.start() <= cursor && cursor <= call.range.end())
        .peekable();
    calls.peek()?;
    let mut names = calls
        .filter_map(|call| call.resolved_qualified_name.as_deref())
        .filter(|name| name.starts_with("::@interp@"));
    let declaration = names.find_map(|name| {
        declared(name).or_else(|| match &analysis.command_aliases.get(name)?.target {
            SignatureCommandAliasTarget::Constructed(target) => declared(target),
            _ => None,
        })
    });
    Some(declaration.into_iter().collect())
}

/// Whether `offset` is in a script that a child interpreter runs.
fn is_in_child_interpreter(scope: &Scope, offset: u32, depth: u32) -> bool {
    !MAX_SCOPE_WALK_DEPTH.exceeded(depth)
        && scope.children.iter().any(|child| {
            child
                .body_span
                .is_some_and(|body| body.start() <= offset && offset <= body.end())
                && (child.name.starts_with("@interp@")
                    || is_in_child_interpreter(child, offset, depth + 1))
        })
}

/// [`definition`] with the caller's whole-program export view attached.
///
/// `program` is `None` for a host with no workspace index (a single-document
/// test, the `tcl` CLI), which reproduces [`definition`] exactly.
#[must_use]
pub fn definition_with(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    program: Option<ProgramExports<'_>>,
) -> Vec<LspRange> {
    let Some(position) = CurrentSourcePosition::capture_variable(source, analysis, line, character)
    else {
        return Vec::new();
    };
    let view = CallResolution {
        registry: None,
        program,
    };
    let (line, character) = position.line_character();
    let line_index = LineIndex::new(source);

    let decl_byte_offset = position.offset();
    if program_forced_import_abstains(analysis, program, decl_byte_offset) {
        return Vec::new();
    }
    if let std::ops::ControlFlow::Break(selected) =
        tcl_ide_names::vendor_declaration::select_at_offset(source, analysis, decl_byte_offset)
    {
        return selected
            .into_iter()
            .map(|selected| span_to_range(source, &line_index, selected.span()))
            .collect();
    }
    if let std::ops::ControlFlow::Break(selected) =
        tcl_ide_names::namespace_symbol::select_at_offset(source, analysis, decl_byte_offset)
    {
        return selected.map_or_else(Vec::new, |symbol| {
            tcl_ide_names::namespace_symbol::original_namespace_declaration_spans(
                source, analysis, &symbol,
            )
            .into_iter()
            .map(|span| span_to_range(source, &line_index, span))
            .collect()
        });
    }
    if let std::ops::ControlFlow::Break(selected) =
        tcl_ide_names::variable_symbol::select_navigation(source, analysis, line, character, view)
    {
        return selected.map_or_else(Vec::new, |occurrence| {
            occurrence
                .declaration_spans(analysis)
                .into_iter()
                .map(|span| span_to_range(source, &line_index, span))
                .collect()
        });
    }
    if let std::ops::ControlFlow::Break(selected) =
        tcl_ide_names::method_symbol::local_candidate(source, analysis, line, character)
        && !(selected.is_none() && analysis.is_name_advice())
    {
        return selected.map_or_else(Vec::new, |candidate| {
            vec![span_to_range(
                source,
                &line_index,
                candidate.declaration_span(),
            )]
        });
    }
    if let Some(declared) = child_interpreter_definition(analysis, decl_byte_offset) {
        return declared
            .into_iter()
            .map(|span| span_to_range(source, &line_index, span))
            .collect();
    }
    // Steps 1a-1d are cursor-position decisions: a `$var` read, bareword
    // declaration, `expr` math-function call, and two pure-data positions.
    // `Some` is definitive (including `Some(vec![])`).
    if let Some(result) = position_definition(
        source,
        &line_index,
        decl_byte_offset,
        DefCtx {
            line,
            character,
            analysis,
            resolution: view,
        },
    ) {
        return result;
    }

    word_definition(
        source,
        &line_index,
        decl_byte_offset,
        DefCtx {
            line,
            character,
            analysis,
            resolution: view,
        },
    )
}

/// Declarations of the method the word names on one object, read by name.
fn object_method_definition(
    analysis: &AnalysisResult,
    source: &str,
    line_index: &LineIndex,
    offset: u32,
) -> Option<Vec<LspRange>> {
    if !analysis.is_name_advice() {
        return None;
    }
    let sites = tcl_ide_names::receiver_identity::object_method_sites_at(analysis, source, offset)?;
    Some(
        sites
            .declarations
            .into_iter()
            .map(|span| span_to_range(source, line_index, span))
            .collect(),
    )
}

/// The declaration of what the second word of a call names: an ensemble's
/// procedure, the constructor that `Class new` runs, or a written member.
fn subcommand_declaration(source: &str, ctx: DefCtx<'_>, offset: u32) -> Option<tcl_lexer::Span> {
    let DefCtx {
        line,
        character,
        analysis,
        resolution: view,
    } = ctx;
    if let Some((head, sub, false)) =
        original_instance_method_at_cursor(source, analysis, line, character)
        && let Some(proc_def) = ensemble_called_procedure(
            analysis,
            source,
            (&head, &sub),
            offset,
            view.with_registry(registry_for_analysis(analysis)),
        )
    {
        return Some(proc_def.name_span);
    }
    if let Some(called) = called_constructor_at(source, analysis, view, offset) {
        return Some(called.constructor.name_span);
    }
    match written_member_at(source, analysis, offset) {
        Some(WrittenMember::Declared(span)) => Some(span),
        _ => None,
    }
}

fn word_definition(
    source: &str,
    line_index: &LineIndex,
    decl_byte_offset: u32,
    ctx: DefCtx<'_>,
) -> Vec<LspRange> {
    let DefCtx {
        line,
        character,
        analysis,
        resolution: view,
    } = ctx;
    // A computed head may have a positioned target without a static spelling.
    let word = tcl_ide_model::source_structure::original_cursor_word_value(
        source,
        analysis,
        decl_byte_offset,
    );
    if let Some(word) = word.as_deref()
        && let Some(result) =
            list_built_self_method_definition(source, line_index, analysis, word, decl_byte_offset)
    {
        return result;
    }
    if let Some(result) = object_method_definition(analysis, source, line_index, decl_byte_offset) {
        return result;
    }
    // `$obj method` / `[$obj method]` — when the cursor sits on
    // the method-name token of an instance-method call and the
    // instance variable's class is known, jump to the method
    // declaration.  Checked before the proc lookup so a method
    // call resolves to the method even when a same-named proc
    // exists.
    if let Some(result) = instance_method_definition(analysis, source, line_index, line, character)
    {
        return result;
    }
    // `<ensemble> <subcommand>` — a static `namespace ensemble create
    // -map`/`-subcommands` mapping.  Checked before the
    // generic "otherwise it is a CALL" resolution below: real Tcl never
    // independently looks up `make` as a command (only the pair `widget make`
    // dispatches), so a coincidental same-named proc elsewhere in the
    // workspace must never win.
    if let Some(span) = subcommand_declaration(source, ctx, decl_byte_offset) {
        return vec![span_to_range(source, line_index, span)];
    }
    // `next` / `nextto` inside a method body — jump to the super-method in
    // the MRO chain that the enclosing method overrides (`next`), or to the
    // named class's copy of it (`nextto Cls`).
    if let Some(word) = word.as_deref()
        && let Some(result) =
            next_dispatch_definition(analysis, source, line_index, line, character, word)
    {
        return result;
    }
    // Prefer the declaration whose own name span covers the cursor (so a
    // same-named proc in another namespace's own decl resolves to *that*
    // one — mirrors `references::proc_references` / `rename::rename_proc`).
    // `proc_declaration_sites` rather than `all_procs`, so a declaration a
    // later same-named `proc` displaced still resolves to itself instead of
    // silently jumping to its own successor — `all_procs` only ever keeps the
    // winner's span.
    let cursor_offset = decl_byte_offset;
    if let Some(span) = procedure_name_at_cursor(analysis, cursor_offset) {
        return vec![span_to_range(source, line_index, span)];
    }
    // An **already-resolved indirect head** the analyser settled — a
    // `${ns}::setdef` whose `$ns` is a constant, a constant `$cmd` dispatch —
    // is asked before every name-based path below: the span does not carry
    // the written command name, so the bareword lookup can only ever answer
    // with a coincidentally same-named decoy.
    if !analysis.allows_retained_logical_declaration_advice()
        && let Some(span) = resolved_indirect_head_target(analysis, cursor_offset)
    {
        return vec![span_to_range(source, line_index, span)];
    }
    if let Some(target) = positioned_definition_target(analysis, source, line_index, cursor_offset)
    {
        return target;
    }
    let Some(word) = word else {
        return Vec::new();
    };
    // Otherwise it is a CALL — resolve namespace-aware, following C Tcl's
    // command resolution (`Tcl_FindCommand`, `tclNamesp.c`): the caller's
    // namespace first, then the global namespace; an absolute `::`-prefixed
    // word resolves exactly. A word no candidate defines falls back — unless
    // it names a registry builtin, which is what the call actually reaches —
    // to the lenient tail match for procs whose defining namespace isn't
    // statically visible, resolved deterministically (see
    // [`resolve_called_proc`]).
    let namespace = namespace_context_at(
        &analysis.global_scope,
        cursor_offset,
        &analysis.namespace_overrides,
    );
    // The command table may have been *mutated* before this call runs: a
    // `rename OLD NEW` moved a definition onto this word, or an `interp
    // alias` installed (or silently replaced) it. That is what the call
    // actually reaches, so it is asked ahead of the ordinary resolution
    // below — which would otherwise answer with a same-named `proc` the
    // alias has already displaced (tclsh 8.6.16/9.0.4:
    // after `interp alias {} ::ttk::spinbox {} ::tk::spinbox`, calling
    // `::ttk::spinbox` runs `::tk::spinbox`'s body, and the original proc is
    // unreachable under that name). The hop is order-gated, so a rename or
    // alias written *after* this call site does not apply and the ordinary
    // resolution below still wins (tclsh: a `hello` before `rename greet
    // hello` is `invalid command name "hello"`).
    if let Some(span) = indirect_definition_target(analysis, view, source, cursor_offset, &word) {
        return vec![span_to_range(source, line_index, span)];
    }
    // `Factory::make` — [incr Tcl]'s colon-qualified class-proc dispatch
    // Asked **before** the stock proc resolution below, because
    // itcl installs a custom command resolver on every class namespace and Tcl
    // consults it ahead of the ordinary lookup: inside a class's own bodies the
    // class proc wins even when a real `::Factory::make` proc exists (oracle in
    // `itcl_self_qualified_candidate`).  Order is safe because
    // `itcl_class_proc_target` applies the whole precedence itself — its own
    // resolver first, then stock resolution — and answers `None` unless the
    // winning candidate really is an itcl class-scoped `proc`, so a genuine
    // `::ns::helper` call still falls through to `resolve_called_proc`.
    if let Some(span) = itcl_class_proc_declaration(analysis, &namespace, &word) {
        return vec![span_to_range(source, line_index, span)];
    }
    // …and only when the cursor's word really is the enclosing command's
    // head. Without this the pure text scan lets an ordinary *argument*
    // resolve as a command name — see
    // [`offset_is_command_head`] for the gate and its one documented limit.
    if analysis.allows_retained_logical_declaration_advice() {
        if let Some(call) = tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_for_cursor(
                source, analysis, cursor_offset,
            )
        {
            return call.declaration(analysis).map_or_else(Vec::new, |header| {
                vec![span_to_range(source, line_index, header.metadata().name_span)]
            });
        }
    } else if offset_is_command_head(analysis, cursor_offset)
        && let Some(proc_def) = resolve_called_proc(
            analysis,
            source,
            &namespace,
            &word,
            cursor_offset,
            view.with_registry(registry_for_analysis(analysis)),
        )
    {
        // A proc redefined later in the document is two definitions sharing
        // one name; the call reaches whichever was in effect where it is
        // written, not unconditionally the last.
        let in_effect = analysis
            .proc_def_in_effect_at(&proc_def.qualified_name, cursor_offset)
            .unwrap_or(proc_def);
        return vec![span_to_range(source, line_index, in_effect.name_span)];
    }
    if let Some(span) = class_declaration_at(source, analysis, view, &word, cursor_offset) {
        return vec![span_to_range(source, line_index, span)];
    }
    // Class-member lookup — when the cursor sits inside a
    // class body, walk that class's methods / properties /
    // constructors / destructor for a name match.  Covers
    // `my method` calls inside the body plus bare member
    // references.
    if let Some(span) = lookup_class_member(source, analysis, &word, cursor_offset) {
        return vec![span_to_range(source, line_index, span)];
    }
    Vec::new()
}

fn list_built_self_method_definition(
    source: &str,
    line_index: &LineIndex,
    analysis: &AnalysisResult,
    word: &str,
    cursor_offset: u32,
) -> Option<Vec<LspRange>> {
    let selected =
        tcl_ide_names::receiver_identity::method_at_cursor(analysis, source, cursor_offset)?;
    (selected.method().name == word).then(|| {
        vec![span_to_range(
            source,
            line_index,
            selected.method().name_span,
        )]
    })
}

fn next_dispatch_definition(
    analysis: &AnalysisResult,
    source: &str,
    line_index: &LineIndex,
    line: u32,
    character: u32,
    _word: &str,
) -> Option<Vec<LspRange>> {
    next_dispatch_target(analysis, source, line, character)
        .map(|span| vec![span_to_range(source, line_index, span)])
}

/// The declaration span a word reaches through the document's command-table
/// mutations — `rename OLD NEW` and `interp alias {} ALIAS {} TARGET` — or
/// `None` when no in-effect indirection covers it.
///
/// One tier for both hop kinds and both target kinds, so nothing that
/// navigates has to know which mutation produced the binding.  The chain
/// itself is resolved by [`command_indirection`]; the terminal name is then
/// resolved as an ordinary command would be: as a user `proc` (from the
/// global namespace, where an alias target and a rename source are both
/// looked up when the binding fires) and then as a class.  A chain ending on a
/// registry builtin (`interp alias {} mycmd {} puts`) has no Tcl source to
/// jump to, so it correctly answers nothing rather than guessing.
///
/// The terminal *name* is not by itself the answer when that name has been
/// redeclared: a `rename` hands over the command **object**, so the definition
/// the chain captured is the one in effect at the hop's own as-of time
/// (`Indirection::resolve_at`), not whichever declaration ends up winning the
/// name.  Oracle (tclsh 8.6.14/9.0.4): `proc p {} {return first}; rename p
/// oldp; proc p {} {return second}` leaves `oldp` running `first` — so `oldp`
/// jumps to the *first* header while `p` jumps to the second.
fn indirect_definition_target(
    analysis: &AnalysisResult,
    ctx: CallResolution<'_>,
    source: &str,
    cursor_off: u32,
    word: &str,
) -> Option<tcl_lexer::Span> {
    if let Some(reference) = invocation_reference_at(analysis, cursor_off)
        .and_then(|invocation| invocation.resolved_command_reference.as_ref())
    {
        let definition = reference
            .linked_definition()
            .or_else(|| reference.definition())?;
        return analysis
            .proc_for_definition(definition, source)
            .map(|declaration| declaration.name_span)
            .or_else(|| {
                analysis
                    .class_for_definition(definition, source)
                    .map(|declaration| declaration.name_span)
            });
    }
    if analysis.allows_retained_logical_declaration_advice() {
        let call =
            tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_for_cursor(
                source,
                analysis,
                cursor_off,
            )?;
        return call
            .declaration(analysis)
            .map(|header| header.metadata().name_span);
    }
    if invocation_reference_at(analysis, cursor_off)
        .is_some_and(|call| object_may_answer_first(analysis, call))
    {
        return None;
    }
    let hop = command_indirection(analysis, word, cursor_off)?;
    let lookup = hop.lookup_spelling()?;
    let registry = registry_for_analysis(analysis);
    if let Some(proc_def) = resolve_called_proc(
        analysis,
        source,
        "::",
        &lookup,
        cursor_off,
        ctx.with_registry(registry),
    ) {
        let captured = analysis
            .proc_def_in_effect_at(&proc_def.qualified_name, hop.resolve_at)
            .unwrap_or(proc_def);
        return Some(captured.name_span);
    }
    class_declaration_at(source, analysis, ctx, &hop.target, cursor_off)
}

/// Original written procedure header, including displaced declarations.
fn procedure_name_at_cursor(
    analysis: &AnalysisResult,
    cursor_offset: u32,
) -> Option<tcl_lexer::Span> {
    if analysis.allows_retained_logical_declaration_advice() {
        let mut selected = analysis
            .logical_source_procedure_declarations()
            .filter_map(|header| {
                let span = header.original_name_word()?.span();
                (span.start() <= cursor_offset && cursor_offset < span.end()).then_some(span)
            });
        let span = selected.next()?;
        return selected.next().is_none().then_some(span);
    }
    analysis
        .proc_declaration_sites
        .iter()
        .find(|(_, span)| span.start() <= cursor_offset && cursor_offset < span.end())
        .map(|(_, span)| *span)
}

/// A known called slot settles local navigation even when it has no source
/// definition. `Some([])` preserves that refusal against name assistance.
fn positioned_definition_target(
    analysis: &AnalysisResult,
    source: &str,
    line_index: &LineIndex,
    cursor_offset: u32,
) -> Option<Vec<LspRange>> {
    if analysis.allows_retained_logical_declaration_advice() {
        let call = tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_for_cursor(
            source, analysis, cursor_offset,
        )?;
        return Some(call.declaration(analysis).map_or_else(Vec::new, |header| {
            vec![span_to_range(
                source,
                line_index,
                header.metadata().name_span,
            )]
        }));
    }
    let invocation = invocation_reference_at(analysis, cursor_offset)?;
    if let Some(record) =
        tcl_ide_names::original_oo::counted_class_for_invocation(source, analysis, invocation)
    {
        return Some(vec![span_to_range(
            source,
            line_index,
            record.name_input().span(),
        )]);
    }
    let reference = invocation.resolved_command_reference.as_ref()?;
    let span = reference
        .linked_definition()
        .or_else(|| reference.definition())
        .and_then(|definition| {
            analysis
                .proc_for_definition(definition, source)
                .map(|declaration| declaration.name_span)
                .or_else(|| {
                    analysis
                        .class_for_definition(definition, source)
                        .map(|declaration| declaration.name_span)
                })
        });
    Some(span.map_or_default(|span| vec![span_to_range(source, line_index, span)]))
}

/// The cursor context [`position_definition`] needs beyond the offset.
#[derive(Clone, Copy)]
struct DefCtx<'a> {
    line: u32,
    character: u32,
    analysis: &'a AnalysisResult,
    /// The request's whole-program view, carried this far because the
    /// caller-frame path resolves *call sites* to find the callee that
    /// `upvar`s the name — a resolution the `-force` shadow can change
    /// Hover threads the same view, so dropping it here would make the two
    /// providers disagree on one cursor.
    resolution: CallResolution<'a>,
}

/// The go-to-definition answers decided by the cursor's *position* alone,
/// before any bareword command resolution.  `Some` is definitive — including
/// `Some(vec![])`, which means "this position is not a reference to anything,
/// stop looking".
///
/// In order:
///
/// 1. **A `$var` read** — the scope chain inward from the global scope to the
///    innermost scope whose body span contains the offset, then outward
///    looking for the name; gated on the occurrence being one Tcl actually
///    substitutes ([`lookup_var_read_at`]).
/// 2. **A bareword variable declaration / same-cell write site** — a `set x` /
///    `variable x` target, a proc/method parameter, a `catch` result-var. See
///    [`var_def_at_declaration_offset`] for why this can't reuse the ordinary
///    scope-chain walk.
/// 3. **An `expr` math-function call** — inside an expression a `NAME(` word is
///    a function-call production resolved through `{ns}::tcl::mathfunc::NAME`
///    then `::tcl::mathfunc::NAME`, not an ordinary command lookup. Asked
///    before the bareword paths because the
///    word-span scan would hand them `sin(1.0)` / `li(` — the function-call
///    syntax glued on — and because a coincidentally same-named proc elsewhere
///    must never win. A built-in resolves to no Tcl source, so an empty result
///    is the right answer there.
/// 4. **A word inside an enclosing proc/method's own parameter list** — a
///    parameter name (answered at 2) or a default value, never a command
///    reference.
fn position_definition(
    source: &str,
    line_index: &LineIndex,
    cursor_off: u32,
    ctx: DefCtx<'_>,
) -> Option<Vec<LspRange>> {
    if tcl_ide_names::receiver_identity::definition_reference_at_cursor(
        ctx.analysis,
        source,
        cursor_off,
    )
    .is_some()
    {
        return Some(
            tcl_ide_names::receiver_identity::method_at_cursor(ctx.analysis, source, cursor_off)
                .map_or_default(|selected| {
                    vec![span_to_range(
                        source,
                        line_index,
                        selected.method().name_span,
                    )]
                }),
        );
    }
    let DefCtx {
        line,
        character,
        analysis,
        resolution,
    } = ctx;
    // Resolved through the shared gate, not the raw character scan: a cursor
    // inside a brace-quoted variable-name word (`set {$n} 1`) is not a `$n`
    // reference, and must fall through to the declaration-span search below
    // so it answers the *literal* cell.
    if let Some(var_name) =
        substituting_var_at_position(source, analysis, line, character, cursor_off)
    {
        if let Some(var_def) = lookup_var_read_at(analysis, source, cursor_off, &var_name) {
            return Some(vec![span_to_range(
                source,
                line_index,
                var_def.definition_span,
            )]);
        }
        // Nothing in this frame assigns it — a callee may create it here
        // through `upvar`, and then the call-site word that names it *is*
        // the creating write, the nearest thing the frame has to a
        // declaration.
        return Some(caller_frame_definition(
            source, line_index, analysis, resolution, cursor_off, &var_name,
        ));
    }
    let param_position = parameter_list_position_at(analysis, source, cursor_off);
    // No `Computed` guard is needed here: a computed parameter list registers
    // no per-parameter `VarDef` at all, so there is no stub named
    // `"[makeargs]"` for this lookup to land on.
    if let Some(var_def) = var_def_at_declaration_offset(&analysis.global_scope, cursor_off) {
        return Some(vec![span_to_range(
            source,
            line_index,
            var_def.definition_span,
        )]);
    }
    // A word naming a namespace (`namespace children ::tomato`, and the
    // `::tomato` of `namespace eval ::tomato { … }` itself).
    // Definitive: the position is inside a registry-declared
    // `ArgRole::NamespaceName` word, so it is about a namespace and nothing
    // else.  Every declaring `namespace eval` block answers, in source order,
    // because reopening a namespace extends the same one (tclsh 9.0.4 /
    // 8.6.16).  An empty answer means this document declares it nowhere —
    // the cross-document tier picks it up from there.
    if let Some(cell) =
        tcl_ide_names::namespace_symbol::namespace_cell_at_offset(source, analysis, cursor_off)
    {
        let mut spans =
            tcl_ide_names::namespace_symbol::namespace_declaration_spans(analysis, &cell);
        if spans.is_empty() {
            // Nothing declares it outright, but a deeper block may create it
            // as a parent (`namespace eval ::p::q::r {}` really creates
            // `::p::q`).  The answer is that word's covering prefix — the
            // sub-range spelling exactly this namespace — never the whole
            // word, which names a different one.
            spans = tcl_ide_names::namespace_symbol::namespace_implicit_parent_spans(
                source, analysis, &cell,
            );
        }
        return Some(
            spans
                .into_iter()
                .map(|span| span_to_range(source, line_index, span))
                .collect(),
        );
    }
    if let std::ops::ControlFlow::Break(selected) =
        tcl_ide_names::math_function_symbol::select_at_offset(source, analysis, cursor_off)
    {
        return Some(
            selected
                .and_then(|selected| selected.procedure_metadata())
                .map_or_default(|row| {
                    vec![span_to_range(source, line_index, row.metadata().name_span)]
                }),
        );
    }
    if let Some(inv) = tcl_ide_model::expr_context::mathfunc_call_at(analysis, cursor_off) {
        if !analysis.allows_lexical_declaration_advice() {
            return Some(Vec::new());
        }
        return Some(
            inv.resolved_qualified_name
                .as_deref()
                .and_then(|resolved| analysis.all_procs.get(resolved))
                .map_or_default(|proc_def| {
                    vec![span_to_range(source, line_index, proc_def.name_span)]
                }),
        );
    }
    (param_position == ParamListPosition::LiteralData).then(Vec::new)
}

/// Go-to-definition target for a **caller-frame** variable read: the call-site
/// word whose callee creates the variable here through `upvar`.
///
/// Empty when no call site binds the name — the `$`-led read then abstains
/// rather than falling through to bareword resolution, which would let an
/// unrelated same-named method look like the answer.
fn caller_frame_definition(
    source: &str,
    line_index: &LineIndex,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
    cursor_off: u32,
    name: &str,
) -> Vec<LspRange> {
    let bindings = tcl_ide_names::caller_frame::caller_frame_bindings(
        analysis,
        source,
        profile_for_analysis(analysis),
        resolution.with_registry(
            resolution
                .registry
                .unwrap_or_else(|| registry_for_analysis(analysis)),
        ),
        cursor_off,
        name,
    );
    tcl_ide_names::caller_frame::primary_binding(&bindings)
        .map_or_default(|binding| vec![span_to_range(source, line_index, binding.arg_span)])
}

/// The declaration name span of the class the cursor names: the class whose
/// own declaration name span contains `cursor_offset`, else the class `word`
/// refers to as a call or reference (`superclass X`, `X new`, …).
///
/// A document-local `oo::define` extension stub (`via_define`) is skipped
/// for the second case: the real `oo::class create` site lives in another
/// file and the cross-document resolver prefers it, so pinning navigation to
/// the local extension would shadow the true definition.  When the class *is*
/// created here, `via_define` is false and this is that creation site.
fn class_declaration_at(
    source: &str,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
    word: &str,
    cursor_offset: u32,
) -> Option<tcl_lexer::Span> {
    if !analysis.allows_lexical_declaration_advice() {
        if let std::ops::ControlFlow::Break(Some(identity)) =
            tcl_ide_names::declarations::select_at_offset("", source, analysis, cursor_offset)
            && identity.role() == tcl_ide_model::source_declaration::OriginalDeclarationRole::Class
        {
            return identity
                .class_metadata(analysis)
                .map(|declaration| declaration.metadata().name_span);
        }
        return relation_class_declaration_at(source, analysis, cursor_offset);
    }
    tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)?;
    let (_, class) = resolve_class_target_at(analysis, source, resolution, cursor_offset, word)?;
    (class.name_span.start() <= cursor_offset && cursor_offset < class.name_span.end()
        || !class.via_define)
        .then_some(class.name_span)
}

/// A `superclass` / `mixin` operand names the class its recorded lookup
/// selects among the document's class declarations, as hover resolves it.
fn relation_class_declaration_at(
    source: &str,
    analysis: &AnalysisResult,
    cursor_offset: u32,
) -> Option<tcl_lexer::Span> {
    let relation = tcl_ide_names::original_oo::relation_word_at(source, analysis, cursor_offset)?;
    let selected = relation.lookup().first_matching_publications(
        analysis
            .original_class_declarations()
            .map(|record| (record.name(), record)),
    );
    let [class] = selected.as_slice() else {
        return None;
    };
    Some(class.metadata().name_span)
}

/// Resolve `TclOO` `next` / `nextto` at the cursor to the super-method's
/// `name_span`.
///
/// `next` inside `method m` of class `C` dispatches `m` one step further
/// down the object's MRO, resolved in `C`'s own MRO (the sound
/// single-dispatch approximation): the next class after `C` that provides
/// `m`.  `nextto Base` restarts the search at `Base`.  The enclosing class
/// and method are found from the cursor's byte offset.
fn next_dispatch_target(
    analysis: &AnalysisResult,
    source: &str,
    line: u32,
    character: u32,
) -> Option<tcl_lexer::Span> {
    let cursor = CurrentSourcePosition::capture(source, analysis, line, character)?.offset();
    tcl_ide_names::next_dispatch::next_dispatch_method_at(source, analysis, cursor)
        .map(|next| next.method.name_span)
}
