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

//! Find-references / document-highlight provider.
//!
//! Locates every usage of the symbol at the cursor:
//!
//! * `$var` references → `VarDef.definition_span` plus every
//!   span in `VarDef.references` (already collected by the
//!   analyser's body walk).
//! * proc references → `ProcDef.name_span` plus every command
//!   invocation in `analysis.command_invocations` whose head
//!   matches the proc's simple or qualified name.
//! * class references → `ClassDef.name_span` plus every command
//!   invocation whose head matches the class's simple or
//!   qualified name.
//!
//! Two entry points:
//!
//! * [`references`] — returns plain `Vec<LspRange>` for the
//!   LSP `textDocument/references` request.
//! * [`document_highlights`] — returns
//!   `Vec<(LspRange, HighlightKind)>` for the LSP
//!   `textDocument/documentHighlight` request.  Variables get
//!   the `Write` / `Read` distinction;
//!   command-invocation matches
//!   stay `Text` because the analyser's
//!   `command_invocations` does not surface read /
//!   write semantics on call-head matches.
//!
//! Class-member references: when the cursor sits
//! on a method, classmethod, or property name inside the
//! class body, the provider re-segments every sibling method
//! body and surfaces each invocation that names the same
//! member.  `document_highlights` returns the declaration as
//! `Write` and every call site as `Text`.
//!
//! External `$obj method` references: when the
//! cursor sits on the method-name token of a `$obj method`
//! call (or inside the class body), the provider additionally
//! scans the whole document for `$v method` / `[$v method]`
//! call sites where `v`'s class (per
//! `analysis.instance_classes`) matches — plus, when the member is a
//! `classmethod`, every bare `ClassName method` dispatch on the class's
//! own command (a classmethod is never dispatched via an instance).  See
//! [`find_obj_method_call_sites`] for the scan's full coverage.
//!
//! Limitations:
//!
//! * This module is single-document only.  Cross-document references are
//!   built *on top of* it — `tcl-lsp-server`'s `cross_document_references` /
//!   `cross_file_method_references` / `cross_file_consumer_method_references`
//!   call [`obj_method_call_sites`], [`method_reference_spans_in_document`],
//!   and [`inherited_method_call_sites`] once per candidate document, using
//!   the workspace index to find which documents to scan and (for a
//!   classmethod) which class names are valid bare-dispatch heads when the
//!   scanned document doesn't declare the class itself.
//! * A classmethod's class-command dispatch is matched by *resolving* the
//!   written head against the call site's own lexical namespace with C Tcl's
//!   rule (current namespace, then `namespace path`, then global — see
//!   [`CommandReceivers::class_head_matches`]), so two classes sharing a
//!   simple name in different namespaces are never cross-linked.
//!   A `CLASS create NAME` **object command** resolves the same way: the analyser records each creation site's namespace
//!   (`AnalysisResult::instance_command_bindings`), so `::a::Factory create
//!   rex` binds `::a::rex` and `::b::Widget create rex` binds `::b::rex`, and
//!   a bare `rex make` reaches whichever its own namespace resolves to.  An
//!   object command bound
//!   by a *registry* object factory (a Tk widget path, a tcllib naming
//!   factory) carries no creating user class, so it keeps the bare-name
//!   match; it has no class identity to mis-attribute in the first place.
//! * An **explicit** `namespace import ::a::Factory` is followed: the imported
//!   name is a real command in the importing namespace, so it joins the
//!   resolver's `exists` universe and resolves through to the source command
//!   for the class-identity test ([`explicit_import_aliases`]).  A **wildcard**
//!   import (`namespace import ::a::*`) is **not**: reproducing it needs the
//!   export-gated import *snapshot* — which commands existed in `::a` when the
//!   import ran — and treating every exported command
//!   as imported regardless of definition order would invent aliases the
//!   runtime never created.  So a wildcard-imported class's bare dispatch is
//!   still not matched, and a rename still leaves it stale.
//! * [incr Tcl]'s class-scoped `proc` uses a different dispatch shape
//!   entirely — a single `::`-qualified command word (`Factory::make`), not
//!   two words — so it is matched by [`crate::definition::itcl_class_proc_target`]
//!   against `analysis.command_invocations`, with Tcl's own
//!   current-namespace-then-global resolution rather than by name-set
//!   membership.  That path is single-document: a call in a sibling file is
//!   not found, because the cross-file layer below still carries only the
//!   two-word shape's name sets.
//! * `uplevel`'s body is `BodyKind::Structural` (a different call frame in
//!   the general case — level `0` and level `1`+ can't be told apart from
//!   the static registry spec alone), so a `my`/`next`/`$obj method`
//!   dispatch written inside it is not found.
//! * A well-formed `apply {{arglist} {body}} …` lambda's body likewise runs
//!   in its own frame with no route back to the enclosing object's `my`
//!   unless the lambda is explicitly constructed with the object's
//!   namespace, and is not found — though for a different, incidental
//!   reason than `uplevel`: `apply`'s registry `arg_roles` marks its whole
//!   `{arglist body}` argument `Body` (not the body sub-element alone), so
//!   re-segmenting that span as a script sees one non-matching command
//!   (`{arglist}` `{body}`) rather than descending into the nested body at
//!   all. A source that omits the required `{arglist}` wrapper (invalid
//!   `apply` usage, e.g. `apply {my getOptions $k}`) collapses that span to
//!   one level and *can* incidentally re-parse as a matching `my` site —
//!   a narrow quirk of malformed input, not a real dispatch the runtime
//!   would ever reach.
//! * A `case_list` command with per-clause flags (Expect's `expect { -re
//!   pat body … }`) is not decomposed — only a plain `{pattern body …}`
//!   clause list (`switch`'s shape) is.
//!
//! Intra-class `my`/`$obj` dispatch and `next`/`nextto` super-dispatch scans
//! (`scan_method_sites`, [`find_obj_method_call_sites`],
//! [`method_next_dispatch_spans`]) all recurse into every `[...]`
//! command-substitution *and* every same-frame (`Plain` `BodyKind`)
//! control-flow / `eval` body — `if`/`while`/`foreach`/`switch` (both the
//! inline and single-braced-clause-list forms)/`try`/`catch`/`dict for`, any
//! nested combination of the two, and, generically, any future command
//! whose registry spec declares a `Plain`-body role — via
//! [`nested_dispatch_regions`].  Recursion is entirely registry-driven
//! ([`tcl_registry::CommandRegistry::plain_body_arg_indices`],
//! [`tcl_registry::CaseListSpec`]); no command name is hardcoded in the
//! walkers themselves.
//!
//! The `$obj`-dispatch scan goes one step further for its *command*-receiver
//! half — a class command (`Factory make`) or an object command bound by
//! `CLASS create NAME` (`rex bark`).  Those are ordinary commands, resolvable
//! from any frame, so that half also descends the **frame-shifting** regions
//! ([`frame_shifted_dispatch_regions`]): `Structural`-`BodyKind` bodies
//! (`namespace eval`, `uplevel`, `oo::define`, …) and `apply` lambda bodies.
//! The `$var`-receiver half stops at those boundaries, because a `$f` inside
//! a `namespace eval` body names that namespace's own `f` and inside an
//! `apply` lambda a fresh local (tclsh 9.0.4-verified).

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::ir::MethodKind;
use tcl_lexer::LineIndex;
use tcl_registry::definer::{DeclaredMemberVisibility, TclOoDefinitionSide};

use crate::definition::LspRange;
use crate::hover::find_word_span_at_position;

mod object_methods;
pub(crate) use object_methods::{
    ObjectMethodSpans, class_object_command, class_object_method, object_method_spans,
    object_method_spans_checked, object_method_target_at_cursor, object_method_target_for_decl,
};

/// Byte spans of every call site the namespace-aware proc resolver
/// attributes to `proc_def` (whose `all_procs` map key is `qname`),
/// excluding the declaration.
///
/// This is the matching core shared by [`references`] (the peek / Find
/// All References) and the code-lens reference count, so the two can never
/// disagree.  It takes the resolved `proc_def`
/// directly — no cursor, no `LineIndex`, no proc-table rescan — so a
/// caller iterating every proc (the code-lens provider) doesn't pay that
/// per-proc overhead.
#[must_use]
pub(crate) fn proc_reference_spans(
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    qname: &str,
    proc_def: &tcl_compiler::analyser::ProcDef,
) -> Vec<tcl_lexer::Span> {
    let indirect = indirect_names_reaching(analysis, &proc_def.qualified_name);
    let retired = crate::definition::retired_call_sites(analysis);
    analysis
        .command_invocations
        .iter()
        .filter(|inv| !retired.contains(&inv.range.start()))
        .filter(|inv| {
            (invocation_references_proc(analysis, inv, qname, proc_def)
                && !forced_shadow_takes_the_call(
                    analysis,
                    ctx,
                    inv,
                    &proc_def.name,
                    &proc_def.qualified_name,
                ))
                || invocation_references_via_wildcard_import(
                    analysis,
                    ctx,
                    inv,
                    &proc_def.name,
                    &proc_def.qualified_name,
                    Some(proc_def),
                )
                || invocation_references_via_indirection(analysis, inv, &indirect, Some(proc_def))
        })
        .map(|inv| inv.range)
        .collect()
}

/// Whether a live `namespace import -force` has taken this call away from the
/// definition it would otherwise name.
///
/// The reference-side statement of the fact go-to-definition applies in
/// `resolve_called_proc`: `-force` *replaces* the importing namespace's own
/// command, so from the import onward a bare call does not reach the local
/// definition and must not be listed among its references.
/// Without it the two providers contradict each other on the very same
/// cursor — definition jumps to the import's source while find-references
/// still files the call under the definition the import deleted.
///
/// Narrow on purpose: it fires only for a call written in the *importing*
/// namespace itself, spelled as the bare name, with the shadow live at that
/// call. Everything else — a qualified call, a call in another namespace, a
/// call before the import — is untouched, and the shared
/// [`crate::definition::forced_import_shadows`] applies the whole ordered
/// lifecycle (export snapshot, conflict, forget, redefinition) rather than a
/// second copy of it.
fn forced_shadow_takes_the_call(
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    def_name: &str,
    def_qualified: &str,
) -> bool {
    if inv.name != def_name {
        return false;
    }
    let owner = def_qualified
        .trim_start_matches("::")
        .rsplit_once("::")
        .map_or("", |(ns, _)| ns);
    let call_ns = crate::definition::namespace_context_at(
        &analysis.global_scope,
        inv.range.start(),
        &analysis.namespace_overrides,
    );
    if call_ns.trim_start_matches("::") != owner {
        return false;
    }
    crate::definition::forced_import_shadows(analysis, ctx, &call_ns, def_name, inv.range.start())
}

/// Every command name whose in-document `rename` / `interp alias` chain
/// terminates on `qualified`, with how it gets there — the reverse of
/// go-to-definition's forward hop ([`crate::definition::command_indirection`]),
/// so both directions of navigation read one table.
///
/// Built once per reference query by walking the two (normally tiny) command
/// -mutation maps, never by rescanning the tree, so the per-invocation test
/// below stays a single hash lookup.
fn indirect_names_reaching(
    analysis: &AnalysisResult,
    qualified: &str,
) -> std::collections::HashMap<String, tcl_compiler::analyser::indirection::Reaching> {
    tcl_compiler::analyser::indirection::names_reaching(
        analysis,
        qualified,
        &tcl_syntax::naming::normalise_qualified_name,
    )
}

/// Whether call site `inv` reaches this definition **only** through a live
/// command-table mutation — `interp alias {} sayHi {} greet` makes every
/// `[sayHi]` a real call site of `greet` (tclsh 8.6.16/9.0.4: both calls
/// execute `greet`'s body), and `rename greet hello` makes every later
/// `hello` one.
///
/// Order-gated against the offset that established the chain, so a call
/// written *before* the alias — which tclsh answers with `invalid command
/// name` — is not attributed to the target.
///
/// `target` additionally pins the chain's *identity* when the terminal name
/// has more than one declaration.  A `rename` hands over the command object,
/// so `proc p {} {return first}; rename p oldp; proc p {} {return second}`
/// leaves `oldp` and `p` naming two genuinely different commands (oracle,
/// tclsh 8.6.14/9.0.4: `oldp` → `first`, `p` → `second`).  Attributing the
/// `oldp` call sites to whichever declaration currently wins the name `p`
/// would merge two distinct commands' reference sets and double the winner's
/// code-lens count.  Classes pass `None`: a class name
/// has exactly one declaration, so there is no identity to disambiguate.
///
/// Additive to the shared matching rule and deliberately **not** wired into
/// [`invocation_references_proc`] / [`invocation_references_class`], for
/// exactly the reason the wildcard-import fallback above isn't: the call
/// spells the *alias's* name, which a rename of the target must not rewrite
/// (`rename::rename_proc` calls those two directly and so never sees this),
/// while Find All References and the code-lens count legitimately want it.
#[must_use]
fn invocation_references_via_indirection(
    analysis: &AnalysisResult,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    indirect: &std::collections::HashMap<String, tcl_compiler::analyser::indirection::Reaching>,
    target: Option<&tcl_compiler::analyser::ProcDef>,
) -> bool {
    if indirect.is_empty() {
        return false;
    }
    let call_off = inv.range.start();
    let captures_target = |reaching: &tcl_compiler::analyser::indirection::Reaching| {
        let Some(def) = target else {
            return true;
        };
        // An alias re-resolves by name at every invocation, so its as-of time
        // is this call site's own offset; a rename froze one.
        let as_of = reaching.resolve_at.unwrap_or(call_off);
        analysis
            .proc_def_in_effect_at(&def.qualified_name, as_of)
            .is_some_and(|captured| captured.name_span == def.name_span)
    };
    let candidates = inv
        .resolution_candidates
        .iter()
        .map(String::as_str)
        .chain(std::iter::once(inv.name.as_str()));
    candidates.into_iter().any(|cand| {
        let key = tcl_syntax::naming::normalise_qualified_name(cand);
        indirect.get(&key).is_some_and(|reaching| {
            tcl_compiler::analyser::indirection::in_effect(analysis, reaching.established, call_off)
                && captures_target(reaching)
                && !crate::definition::held_ahead_of(
                    analysis,
                    &crate::definition::namespace_context_at(
                        &analysis.global_scope,
                        call_off,
                        &analysis.namespace_overrides,
                    ),
                    &inv.name,
                    &key,
                    call_off,
                )
        })
    })
}

/// Whether call site `inv` reaches the definition named `def_name` /
/// `def_qualified` **only** through an in-scope, same-document wildcard
/// `namespace import NS::*` — a case
/// [`invocation_references_named`] can never catch, since a glob import
/// creates no real command at any of the call's candidate names for the
/// analyser's own resolution to have recorded.
///
/// Additive to that shared rule, **not** a replacement for it, and
/// deliberately **not** wired into [`invocation_references_proc`] /
/// [`invocation_references_class`] themselves: [`proc_reference_spans`] /
/// [`class_reference_spans`] (Find All References, the code-lens reference
/// count) OR this in, but `rename::rename_proc` / `rename::rename_class`
/// call [`invocation_references_proc`] / [`invocation_references_class`]
/// directly and so never see it — the call names the *local* imported
/// command, which keeps its own spelling regardless of a rename of the
/// source, exactly like the cross-document analogue
/// (`WorkspaceIndex::linked_invocations_of`, used by cross-document
/// references only, never by cross-document rename's
/// `invocations_of`-based edit gathering).
///
/// The whole import **lifecycle** is applied, not just "some import matches":
/// the export snapshot at that import's own position, the
/// non-`-force` conflict that makes an import install nothing, a `namespace
/// forget` or a deletion of the source command that takes the alias away
/// again, and an import *chain* that reaches the definition through an
/// intermediate namespace. All of it comes from the one shared
/// entry point go-to-definition resolves through
/// (`definition::import_chain_target`), so references and definition cannot
/// disagree about what a call site reaches. Testing "some import matches" and
/// "the final export set covers the name" as two independent conditions gets
/// both directions wrong.
#[must_use]
fn invocation_references_via_wildcard_import(
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    def_name: &str,
    def_qualified: &str,
    proc_def: Option<&tcl_compiler::analyser::ProcDef>,
) -> bool {
    // An alias or a rename of the import runs what the import names (#3196).
    let moved = moved_onto_an_import(analysis, inv);
    let word = moved.as_deref().unwrap_or(&inv.name);
    if tcl_syntax::naming::key_tail(word) != def_name {
        return false;
    }
    let target_ns = def_qualified
        .trim_start_matches("::")
        .rsplit_once("::")
        .map_or(String::new(), |(ns, _)| ns.to_owned());
    let call_ns = crate::definition::namespace_context_at(
        &analysis.global_scope,
        inv.range.start(),
        &analysis.namespace_overrides,
    );
    crate::definition::import_chain_target(analysis, ctx, &call_ns, word, inv.range.start())
        .is_some_and(|(source_ns, captured_at)| {
            source_ns.trim_start_matches("::") == target_ns
                && proc_def.is_none_or(|def| names_at(analysis, def, captured_at))
        })
}

/// Whether `inv` spells the name of `qualified` and reaches it only through a
/// `namespace import` of this document.
pub(crate) fn calls_through_import(
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    qualified: &str,
    proc_def: Option<&tcl_compiler::analyser::ProcDef>,
) -> bool {
    let name = tcl_syntax::naming::key_tail(qualified);
    moved_onto_an_import(analysis, inv).is_none()
        && invocation_references_via_wildcard_import(analysis, ctx, inv, name, qualified, proc_def)
}

/// The command that `inv` reaches through this document's `interp alias` and
/// `rename` when no procedure or class of that name is declared.
fn moved_onto_an_import(
    analysis: &AnalysisResult,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
) -> Option<String> {
    if analysis.namespace_imports.is_empty()
        || (analysis.command_aliases.is_empty() && analysis.renamed_commands.is_empty())
    {
        return None;
    }
    let candidates = inv.resolution_candidates.iter().map(String::as_str);
    candidates
        .chain(std::iter::once(inv.name.as_str()))
        .find_map(|name| {
            tcl_compiler::analyser::indirection::walk(
                analysis,
                &tcl_syntax::naming::normalise_qualified_name(name),
                inv.range.start(),
                &tcl_syntax::naming::normalise_qualified_name,
            )
        })
        .map(|hop| hop.target)
        .filter(|target| {
            !analysis.all_procs.contains_key(target) && !analysis.all_classes.contains_key(target)
        })
}

/// Whether a single call site `inv` references a named proc/class
/// definition — simple name `def_name`, fully-qualified name
/// `def_qualified` (whose lookup key is `qname`).
///
/// This is the **single** matching rule behind every proc/class-oriented
/// consumer: Find-All-References ([`proc_reference_spans`],
/// [`class_reference_spans`]), the code-lens reference count
/// (`code_lens::code_lenses`), Rename (`rename::rename_proc`,
/// `rename::rename_class`), and Call Hierarchy
/// (`call_hierarchy::invocation_targets`) all resolve through this one
/// function (via [`invocation_references_proc`] / [`invocation_references_class`])
/// so none of them can disagree about whether a given call site is a
/// reference — a rename that rewrote a call the reference finder does not
/// report would corrupt a *different* same-named definition, and a
/// call-hierarchy edge that disagreed with the reference count would be a
/// visible inconsistency in the same editor session.
///
/// A bare simple-name call (`helper`) counts only when it resolves to this
/// definition, or — since the analyser resolves a namespace-internal call to
/// the global guess (`::helper`) — when it sits in this definition's own
/// namespace; that namespace gate keeps `helper` inside `namespace eval b`
/// from matching `::a::helper`. Qualified spellings and a
/// resolved-qualified-name hit always count. Comparisons ignore the leading
/// `::`.
#[must_use]
pub(crate) fn invocation_references_named(
    analysis: &AnalysisResult,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    qname: &str,
    def_name: &str,
    def_qualified: &str,
) -> bool {
    let qname_no_prefix = qname.strip_prefix("::").unwrap_or(qname);
    let target_q = def_qualified.trim_start_matches("::");
    // The definition's own namespace (`a::helper` → `a`; top-level → ``).
    let target_ns = target_q.rsplit_once("::").map_or("", |(ns, _)| ns);
    let resolved_norm = inv
        .resolved_qualified_name
        .as_deref()
        .map(|r| r.trim_start_matches("::"));
    let call_ns = crate::definition::innermost_namespace_at(
        &analysis.global_scope,
        inv.range.start(),
        &analysis.namespace_overrides,
    );
    // A user proc installed directly into `::oo::Helpers` (the documented
    // "TclOO Tricks" idiom — `proc ::oo::Helpers::classvar {...} {...}`,
    // real corpus usage: nico-robert/ticklecharts) is bare-callable from
    // every method body in the program via TclOO's own fixed runtime
    // namespace path — a search member `call_ns` alone can't represent,
    // since it's a single accumulated namespace string, not a path.
    let call_reaches_target = call_ns == target_ns
        || (target_ns == "oo::Helpers"
            && tcl_compiler::analyser::innermost_scope_reaches_oo_helpers(
                &analysis.global_scope,
                inv.range.start(),
            ));
    let simple_ok = inv.name == def_name
        && resolved_norm.is_none_or(|r| r == target_q || r == def_name)
        && call_reaches_target;
    if simple_ok || inv.name == def_qualified || resolved_norm == Some(target_q) {
        return true;
    }
    // Fallback tail-match: the call is spelled without a leading `::` but its
    // text otherwise equals this definition's qualified name (`ns::foo`
    // matching `::ns::foo` when called from *outside* `ns` — `resolved_norm`
    // can't help there since it's rooted at the call's own namespace, not
    // `ns`'s). Real Tcl commits to the first candidate that exists rather
    // than falling through to a same-tail alternative, so this only counts
    // when the call's own higher-priority resolution guess (`resolved_norm`,
    // current-namespace-first) doesn't already name a *different* real
    // proc/class — i.e. that candidate doesn't exist, so resolution
    // legitimately reaches this one instead. When `resolved_norm` is `None`
    // (a background-scanned, unfocused document — the analyser skips the
    // scope walk there), there's no resolution info to shadow it with, so
    // the tail-match applies unconditionally.
    if inv.name == qname_no_prefix {
        let shadowed_by_other = resolved_norm.is_some_and(|r| {
            r != target_q
                && (analysis
                    .all_procs
                    .keys()
                    .any(|k| k.trim_start_matches("::") == r)
                    || analysis
                        .all_classes
                        .keys()
                        .any(|k| k.trim_start_matches("::") == r))
        });
        return !shadowed_by_other;
    }
    false
}

/// Whether the definition declared at `decl_off` under the name
/// `def_qualified` has been **displaced from that name** by a `rename` /
/// `interp alias` by the time the call at `call_off` runs — so a call
/// spelling that name does not reach this definition at all.
///
/// The mirror of the forward hop go-to-definition takes
/// (`definition::indirect_definition_target`): that one asks "where
/// does this call site really land?", this one asks "is *this* declaration
/// still what the name holds?". Both read the one indirection walk, so the
/// two directions of navigation cannot disagree about the same document.
///
/// Oracle (tclsh 8.6.16 and 9.0.4, byte-identical):
///
/// ```tcl
/// proc ::ttk::spinbox {w args} { puts "themed ttk::spinbox: $w $args" }
/// proc ::tk::spinbox  {w args} { puts "classic tk::spinbox: $w $args" }
/// interp alias {} ::ttk::spinbox {} ::tk::spinbox
/// ::ttk::spinbox .sb          ;# -> classic tk::spinbox: .sb
/// ```
///
/// The `::ttk::spinbox` proc body is unreachable under that name from the
/// alias onward, so the call is not one of its references — and renaming it
/// must not rewrite that word. Rewriting it would turn the same script into
/// `themed ttk::spinbox: .sb`: a rename that silently changes which body runs.
///
/// # Two ordering facts, both required
///
/// 1. **The binding must outrank the declaration.** A `proc` written *after*
///    an `interp alias` on the same name replaces the alias — oracle:
///    `interp alias {} greet {} target` then `proc greet {…}` then `greet`
///    prints `greet body`, not `target body`. So a binding established
///    before `decl_off` displaces nothing.
/// 2. **The binding must be unconditional at the call.** A mutation written
///    at top level has certainly run by the time anything else does; one
///    written inside the *same* body as the call is in genuine statement
///    order. A mutation sitting in some *other* proc's body only runs if
///    that proc is ever called, which is not statically decidable — there
///    the call site may still reach this declaration, so it stays in the
///    reference set (and so in the rename edit set) rather than being
///    silently dropped from an edit the user cannot inspect.
#[must_use]
fn definition_displaced_from_its_name(
    analysis: &AnalysisResult,
    def_qualified: &str,
    decl_off: u32,
    call_off: u32,
) -> bool {
    displaced_since(analysis, def_qualified, decl_off, call_off).is_some()
}

/// Where the binding stands that took the name over, if one did.
fn displaced_since(
    analysis: &AnalysisResult,
    def_qualified: &str,
    decl_off: u32,
    call_off: u32,
) -> Option<u32> {
    let canonical = tcl_syntax::naming::normalise_qualified_name(def_qualified);
    let hop = tcl_compiler::analyser::indirection::walk(
        analysis,
        &canonical,
        call_off,
        &tcl_syntax::naming::normalise_qualified_name,
    )?;
    if hop.target == canonical || hop.established < decl_off {
        return None;
    }
    let is_in_effect = analysis
        .innermost_definition_body_span(hop.established)
        .is_none_or(|body| body.start() <= call_off && call_off < body.end());
    is_in_effect.then_some(hop.established)
}

/// Where the command starts that `def`'s name stands for at `at`, when that is
/// another one than `def`: a binding that took the name over, or a procedure
/// of the same name before or after it.
pub(crate) fn another_command_at(
    analysis: &AnalysisResult,
    def: &tcl_compiler::analyser::ProcDef,
    at: u32,
) -> Option<u32> {
    displaced_since(analysis, &def.qualified_name, def.name_span.start(), at).or_else(|| {
        let lives = NameLives::of(analysis, &def.qualified_name)?;
        let other = lives.proc_at(at)?;
        (!lives.same(def.name_span.start(), at)).then(|| other.name_span.start())
    })
}

/// [`invocation_references_named`] specialised for a [`ProcDef`](tcl_compiler::analyser::ProcDef).
///
/// Gated by [`definition_displaced_from_its_name`]: a call written after an
/// `interp alias` / `rename` that took this proc's own name over reaches the
/// binding's target, not this proc.
#[must_use]
pub(crate) fn invocation_references_proc(
    analysis: &AnalysisResult,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    qname: &str,
    proc_def: &tcl_compiler::analyser::ProcDef,
) -> bool {
    if definition_displaced_from_its_name(
        analysis,
        &proc_def.qualified_name,
        proc_def.name_span.start(),
        inv.range.start(),
    ) {
        return false;
    }
    invocation_references_named(
        analysis,
        inv,
        qname,
        &proc_def.name,
        &proc_def.qualified_name,
    ) && names_at(analysis, proc_def, inv.range.start())
}

/// Whether `def`'s name stands for `def`'s procedure at `at`, and not for one
/// that had the name before or after it.
pub(crate) fn names_at(
    analysis: &AnalysisResult,
    def: &tcl_compiler::analyser::ProcDef,
    at: u32,
) -> bool {
    NameLives::of(analysis, &def.qualified_name).is_none_or(|lives| !lives.another_proc_at(def, at))
}

/// The name word of every declaration of `def`'s procedure, `def`'s own first:
/// calls before a redefinition run an earlier one.
pub(crate) fn declarations_of(
    analysis: &AnalysisResult,
    def: &tcl_compiler::analyser::ProcDef,
) -> Vec<tcl_lexer::Span> {
    let lives = NameLives::of(analysis, &def.qualified_name);
    let mut spans = vec![def.name_span];
    for (name, span) in &analysis.proc_declaration_sites {
        if *name == def.qualified_name
            && !spans.contains(span)
            && lives
                .as_ref()
                .is_none_or(|lives| lives.same(def.name_span.start(), span.start()))
        {
            spans.push(*span);
        }
    }
    spans
}

/// The successive commands one name has stood for: a load-level `rename` that
/// moves or deletes the command ends one, and a later `proc` starts another.
pub(crate) struct NameLives<'a> {
    analysis: &'a AnalysisResult,
    qualified: &'a str,
    /// Offsets just past each command that took the name away.
    ends: Vec<u32>,
}

impl<'a> NameLives<'a> {
    /// `None` when `qualified` stands for one command all along.
    pub(crate) fn of(analysis: &'a AnalysisResult, qualified: &'a str) -> Option<Self> {
        let retired = analysis.retired_commands.get(qualified)?;
        if !analysis.superseded_procs.contains_key(qualified) {
            return None;
        }
        let ends = retired
            .iter()
            .map(|&at| {
                analysis
                    .command_invocations
                    .iter()
                    .filter(|inv| inv.range.start() == at)
                    .find_map(|inv| inv.command_end)
                    .unwrap_or(at)
            })
            .collect();
        Some(Self {
            analysis,
            qualified,
            ends,
        })
    }

    /// Which command the name stands for at `at`. A body runs once the file
    /// has loaded.
    fn index(&self, at: u32) -> usize {
        if self.analysis.offset_is_inside_any_definition_body(at) {
            return self.ends.len();
        }
        self.ends.iter().filter(|&&end| end <= at).count()
    }

    fn same(&self, one: u32, other: u32) -> bool {
        self.index(one) == self.index(other)
    }

    /// The names a load-level `rename` gave the command declared at `declared`.
    fn moved_to(&self, declared: u32) -> Vec<String> {
        let moves = || {
            self.analysis
                .renamed_commands
                .iter()
                .filter_map(|(new, old)| Some((new, old, *self.analysis.rename_offsets.get(new)?)))
                .filter(|&(_, _, at)| !self.analysis.offset_is_inside_any_definition_body(at))
        };
        let mut names: Vec<String> = moves()
            .filter(|&(_, old, at)| old == self.qualified && self.same(at, declared))
            .map(|(new, _, _)| new.clone())
            .collect();
        let mut next = 0;
        while let Some(name) = names.get(next).cloned() {
            for (new, old, _) in moves() {
                if *old == name && !names.contains(new) {
                    names.push(new.clone());
                }
            }
            next += 1;
        }
        names
    }

    /// The last declaration of the command the name stands for at `at`.
    pub(crate) fn proc_at(&self, at: u32) -> Option<&'a tcl_compiler::analyser::ProcDef> {
        let earlier = self.analysis.superseded_procs.get(self.qualified);
        earlier
            .into_iter()
            .flatten()
            .chain(self.analysis.all_procs.get(self.qualified))
            .rfind(|def| self.same(def.name_span.start(), at))
    }

    /// Whether the name stands for a procedure other than `def`'s at `at`.
    fn another_proc_at(&self, def: &tcl_compiler::analyser::ProcDef, at: u32) -> bool {
        !self.same(def.name_span.start(), at) && self.proc_at(at).is_some()
    }
}

/// One of the procedures a name of this document has stood for in turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcLife {
    /// Start of the name word in its last declaration.
    pub declared: u32,
    /// Whether the name still stands for it once the file has loaded.
    pub last: bool,
    /// The names that `rename` moved it to.
    pub moved_to: Vec<String>,
}

/// The procedures `qualified` has stood for in turn, or none when it has only
/// ever been one.
#[must_use]
pub fn proc_lives(analysis: &AnalysisResult, qualified: &str) -> Vec<ProcLife> {
    let Some(lives) = NameLives::of(analysis, qualified) else {
        return Vec::new();
    };
    let mut found: Vec<ProcLife> = Vec::new();
    for def in analysis.proc_declarations(qualified) {
        let declared = def.name_span.start();
        if let Some(previous) = found.last_mut()
            && lives.same(previous.declared, declared)
        {
            previous.declared = declared;
            continue;
        }
        found.push(ProcLife {
            declared,
            last: lives.index(declared) == lives.ends.len(),
            moved_to: lives.moved_to(declared),
        });
    }
    if found.len() < 2 {
        found.clear();
    }
    found
}

/// Which of [`proc_lives`] the name at the cursor stands for there.
#[must_use]
pub fn proc_life_at(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: crate::definition::CallResolution<'_>,
) -> Option<ProcLife> {
    if analysis.superseded_procs.is_empty() || analysis.retired_commands.is_empty() {
        return None;
    }
    let (word, _, _) = find_word_span_at_position(source, line, character)?;
    let line_index = LineIndex::new(source);
    let at = crate::definition::byte_offset_at(&line_index, source, line, character);
    let (qualified, def) =
        crate::definition::resolve_proc_target_at(analysis, source, at, &word, resolution)?;
    let lives = NameLives::of(analysis, qualified)?;
    proc_lives(analysis, qualified)
        .into_iter()
        .find(|life| lives.same(life.declared, def.name_span.start()))
}

/// [`invocation_references_named`] specialised for a [`ClassDef`](tcl_compiler::analyser::ClassDef).
///
/// Same command-table gate as [`invocation_references_proc`] — a class
/// command's name is an ordinary command-table slot and an `interp alias`
/// takes it over just as thoroughly.
#[must_use]
pub(crate) fn invocation_references_class(
    analysis: &AnalysisResult,
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    qname: &str,
    class_def: &tcl_compiler::analyser::ClassDef,
) -> bool {
    if definition_displaced_from_its_name(
        analysis,
        &class_def.qualified_name,
        class_def.name_span.start(),
        inv.range.start(),
    ) {
        return false;
    }
    invocation_references_named(
        analysis,
        inv,
        qname,
        &class_def.name,
        &class_def.qualified_name,
    )
}

/// Compute the locations of every reference to the symbol at
/// the cursor.
///
/// `include_declaration` mirrors the LSP `ReferenceContext`
/// flag — when `true`, the symbol's defining span is the first
/// element of the returned vector.
#[must_use]
pub fn references(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    include_declaration: bool,
) -> Vec<LspRange> {
    references_in_program(
        source,
        dialect,
        line,
        character,
        analysis,
        include_declaration,
        None,
    )
}

/// [`references`] with the caller's whole-program export view attached — the
/// entry point a host with a workspace index should call.
///
/// `program` is `None` for a host without one, which reproduces [`references`]
/// exactly. It matters because a `namespace import -force` whose covering
/// `namespace export` lives in another file changes *which* definition a bare
/// call is a reference to, and find-references has to
/// answer that the same way go-to-definition does.
#[must_use]
pub fn references_in_program(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    include_declaration: bool,
    program: Option<crate::definition::ProgramExports<'_>>,
) -> Vec<LspRange> {
    let line_index = LineIndex::new(source);
    let ctx = RefCtx {
        source,
        dialect,
        line_index: &line_index,
        line,
        character,
        analysis,
        include_declaration,
        resolution: crate::definition::CallResolution {
            registry: None,
            program,
        },
    };

    if let Some(out) = variable_references(&ctx) {
        return out;
    }

    // A `$`-led read is definitive even when nothing resolved: Tcl's variable
    // and command namespaces are disjoint, so falling through to the bareword
    // resolvers below would answer a caller-frame `$dataset` read with the
    // declaration of an unrelated same-named TclOO method.
    // `variable_references` returns `None` for both "not a variable
    // position" and "a variable that resolved to nothing", so the stop has to
    // be made here, on the token kind.
    if crate::caller_frame::substituted_var_read_at(
        source,
        dialect,
        line,
        character,
        crate::definition::byte_offset_at(&line_index, source, line, character),
    )
    .is_some()
    {
        return Vec::new();
    }

    // Namespace references — a word the registry marks
    // `ArgRole::NamespaceName`.  Checked before every bareword
    // resolver below because it is span-precise: the cursor is provably
    // inside a namespace-name argument, so a class or proc that happens to
    // share the spelling must not claim it.  Namespaces are their own symbol
    // space in Tcl, disjoint from commands and variables.
    if let Some(out) = namespace_references(&ctx).or_else(|| test_name_references(&ctx)) {
        return out;
    }

    let Some((word, _start, _end)) = find_word_span_at_position(source, line, character) else {
        return Vec::new();
    };

    let cursor_offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    if let Some((provider, is_classmethod)) =
        callback_method_target_at_cursor(source, dialect, analysis, &word, cursor_offset)
        && let Some((decl, sites)) =
            declaration_references(source, dialect, analysis, &provider, &word, is_classmethod)
    {
        let mut out = Vec::new();
        if include_declaration {
            out.push(span_to_range(source, &line_index, decl));
        }
        out.extend(
            sites
                .into_iter()
                .map(|span| span_to_range(source, &line_index, span)),
        );
        dedup_ranges(&mut out);
        return out;
    }

    // A per-object method (`oo::objdefine … method m`): its declaration, an
    // `OBJ m` call on the object that owns it, or a `my m` inside one of that
    // object's methods.  Checked ahead of the class resolvers because a
    // per-object method is layered in front of the class chain.
    if let Some(out) = object_method_references(&ctx) {
        return out;
    }

    // Class references (checked first, before proc names).
    if let Some(out) = class_references(&ctx, &word) {
        return out;
    }

    // `<ensemble> <subcommand>` — a static `namespace ensemble create
    // -map`/`-subcommands` mapping. Checked before
    // `proc_references`: real Tcl never independently looks up `make` as a
    // command (only the pair `widget make` dispatches), so a coincidental
    // same-named proc elsewhere in the workspace — which `proc_references`'s
    // namespace-aware call-site resolution could otherwise match — must
    // never win.
    if let Some(out) = ensemble_subcommand_references(&ctx) {
        return out;
    }

    // Proc references.
    if let Some(out) = proc_references(&ctx, &word) {
        return out;
    }

    // `Factory::make` — [incr Tcl]'s colon-qualified class-proc dispatch
    // Tried *after* `proc_references` so an ordinary
    // namespace-qualified proc call of the same spelling keeps priority:
    // this only ever fires when nothing resolves as a proc and the written
    // word's parent namespace really is an itcl class declaring that member.
    if let Some(out) = itcl_class_proc_references(&ctx) {
        return out;
    }

    // `$obj method` external call site.
    if let Some(out) = instance_method_references(&ctx) {
        return out;
    }

    // Bare `ClassName method` external call site — a classmethod's own
    // dispatch shape, tried only once the instance path above has failed.
    if let Some(out) = classmethod_call_site_references(&ctx) {
        return out;
    }

    // `constructor` / `destructor` keyword — the next-chain reference
    // story; neither has a name to dispatch on, so no `my`/`$obj`
    // call-site scan applies the way it does for a method. Tried *before*
    // the ordinary class-member lookup below: a class may legally also
    // declare a `method`/`property` literally named `constructor` or
    // `destructor` (the keyword form and a same-named ordinary member are
    // independent), and `class_member_references`'s cursor-outside-any-span
    // fallback (see `resolve_member_span`) would otherwise claim a cursor
    // sitting on the special keyword token for that unrelated same-named
    // member instead. This resolver only ever
    // matches when the cursor sits strictly on the keyword's own name span,
    // so trying it first never steals a real member reference.
    if let Some(out) = constructor_or_destructor_references(&ctx, &word) {
        return out;
    }

    // Class-member references (cursor inside a class body on a member name).
    if let Some(out) = class_member_references(&ctx, &word) {
        return out;
    }

    Vec::new()
}

/// References for the **namespace** the cursor names — every other spelling
/// of it in this document, plus its declaring `namespace eval` blocks when
/// `include_declaration`.
///
/// `None` means the cursor is not on a namespace-name word at all, so the
/// caller falls through.  `Some` is definitive, empty vector included: once
/// the position is provably a namespace reference, an unrelated same-spelled
/// proc or class is not the answer.
///
/// Resolution — including a relative name's rooting against the enclosing
/// namespace — happens once, in
/// [`crate::namespace_symbol::namespace_cell_at`], so this and
/// go-to-definition and hover cannot disagree about which namespace is meant.
fn namespace_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let cell = crate::namespace_symbol::namespace_cell_at(source, analysis, line, character)?;
    Some(
        crate::namespace_symbol::namespace_all_spans(analysis, &cell, include_declaration)
            .into_iter()
            .map(|span| crate::definition::span_to_range(source, line_index, span))
            .collect(),
    )
}

/// References for the test, constraint or match mode the cursor names.
fn test_name_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let name = crate::test_symbol::test_name_at_position(
        ctx.source,
        ctx.analysis,
        ctx.line,
        ctx.character,
    )?;
    Some(
        crate::test_symbol::occurrences(ctx.analysis, name, ctx.include_declaration)
            .into_iter()
            .map(|(span, _)| span_to_range(ctx.source, ctx.line_index, span))
            .collect(),
    )
}

/// Build references for a `constructor` / `destructor` keyword: when the
/// cursor sits inside a class body on the keyword token of that class's own
/// *effective* declaration (the last `constructor`, or the single
/// `destructor`), surface its declaration plus every `next`/`nextto` site —
/// in *any* class — whose MRO target resolves to it
/// ([`constructor_next_chain_references`] / [`destructor_next_chain_references`]).
///
/// A cursor on a shadowed (non-last) `constructor` declaration resolves to
/// nothing here — `oo::configurable` allows several, but only the last is
/// ever reachable, so an earlier one has no reference story worth surfacing.
fn constructor_or_destructor_references(ctx: &RefCtx<'_>, word: &str) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let cursor_offset = crate::definition::byte_offset_at(line_index, source, line, character);
    let class_def = analysis
        .all_classes
        .values()
        .find(|cd| cd.body_span.start() < cursor_offset && cursor_offset < cd.body_span.end())?;
    // The effective constructor or the destructor whose declaring keyword the
    // cursor is on — the recorded member says which it is, not the word.
    let member = class_def
        .constructors
        .last()
        .into_iter()
        .chain(class_def.destructor.as_ref())
        .find(|md| {
            md.is_declared_by_keyword(word)
                && md.name_span.start() <= cursor_offset
                && cursor_offset <= md.name_span.end()
        })?;
    let (decl_span, call_spans) = if member.kind == MethodKind::Constructor.as_str() {
        constructor_next_chain_references(source, dialect, analysis, &class_def.qualified_name)
    } else {
        destructor_next_chain_references(source, dialect, analysis, &class_def.qualified_name)
    }?;
    Some(build_member_ranges(
        source,
        line_index,
        decl_span,
        call_spans,
        include_declaration,
    ))
}

/// Shared immutable inputs for the per-kind reference resolvers, so each
/// helper takes a single context instead of re-threading the same seven
/// parameters.
#[derive(Clone, Copy)]
struct RefCtx<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    line_index: &'a LineIndex,
    line: u32,
    character: u32,
    analysis: &'a AnalysisResult,
    include_declaration: bool,
    /// Everything outside this document that a call-site resolution may
    /// consult — in practice the whole-program export oracle. Default
    /// (`document_only`) for a host with no workspace index.
    resolution: crate::definition::CallResolution<'a>,
}

/// Find-All-References for a **caller-frame** variable — one no statement in
/// this frame assigns because a callee creates it here through `upvar`.
///
/// The reference set is deliberately both halves of the idiom: the bare
/// call-site word that names the variable *and* every `$name` read it feeds.
/// `include_declaration` selects the **creating** call-site words, which are
/// the nearest thing the frame has to a declaration; a call site whose callee
/// only upvar-*reads* the alias is a plain reference and survives either way.
/// `None` (rather than an empty set) when no call site binds the name, so the
/// caller keeps abstaining.
fn caller_frame_references(
    ctx: &RefCtx<'_>,
    byte_offset: u32,
    name: &str,
) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        analysis,
        include_declaration,
        resolution,
        ..
    } = *ctx;
    // The caller's whole-program view, not a fresh document-only one: which
    // proc a binding's call-site word reaches is itself a call resolution, so
    // dropping the oracle here would let find-references disagree with
    // go-to-definition on a `-force`-shadowed callee.
    let resolution = resolution.with_registry(crate::registry_for_dialect_profile(dialect));
    let bindings = crate::caller_frame::caller_frame_bindings(
        analysis,
        source,
        dialect,
        resolution,
        byte_offset,
        name,
    );
    if bindings.is_empty() {
        return None;
    }
    // Only a *creating* call site is the declaration. A `read_only` binding —
    // a callee that upvar-READS through the alias and never writes it
    // (`peek x`) — is an ordinary reference to the variable, so dropping it
    // with `include_declaration = false` would lose a real use.
    let declarations: Vec<tcl_lexer::Span> = bindings
        .iter()
        .filter(|b| !b.read_only)
        .map(|b| b.arg_span)
        .collect();
    let mut out: Vec<LspRange> = crate::caller_frame::caller_frame_reference_spans(
        analysis,
        source,
        dialect,
        resolution,
        byte_offset,
        name,
    )
    .into_iter()
    .filter(|span| include_declaration || !declarations.contains(span))
    .map(|span| span_to_range(source, line_index, span))
    .collect();
    dedup_ranges(&mut out);
    Some(out)
}

/// Build `decl + references` ranges for a variable at the cursor.
fn variable_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        resolution,
        ..
    } = *ctx;
    let byte_offset = crate::definition::byte_offset_at(line_index, source, line, character);
    // Resolved through the shared gate, not the raw character scan: the
    // occurrence must be one Tcl actually substitutes — a `$name`-shaped
    // substring in a comment or a data brace is not a reference, and neither
    // is the `$n` inside a brace-quoted *name* word (`set {$n} 1`), which
    // falls through to the declaration-span search in the final `else` so it
    // answers the literal cell.
    let var_def = if let Some(var_name) = crate::definition::substituting_var_at_position(
        source,
        dialect,
        line,
        character,
        byte_offset,
    ) {
        match crate::definition::lookup_var_read_at(
            &analysis.global_scope,
            source,
            dialect,
            byte_offset,
            &var_name,
            analysis.ns_var_global_fallback(),
        ) {
            Some(def) => def,
            // Nothing in this frame assigns it — but a callee may create it
            // here through `upvar`, in which case the call-site word that
            // names it and every `$name` read are one variable.
            None => return caller_frame_references(ctx, byte_offset, &var_name),
        }
    } else if let Some(binding) = crate::caller_frame::binding_at_offset(
        analysis,
        source,
        dialect,
        resolution.with_registry(crate::registry_for_dialect_profile(dialect)),
        byte_offset,
        &find_word_span_at_position(source, line, character).map_or_default(|(w, _, _)| w),
    ) {
        // The cursor is on the bare call-site word itself.
        let name = source
            .get(binding.arg_span.as_range())
            .unwrap_or_default()
            .to_owned();
        return caller_frame_references(ctx, byte_offset, &name);
    } else {
        // Bareword declaration / same-cell write site (a `set x`/
        // `variable x` target, a proc/method parameter, a `catch`
        // result-var), not a `$`-prefixed read. See
        // `var_def_at_declaration_offset`'s own doc for why this needs a
        // dedicated byte-offset span search rather than the ordinary
        // scope-chain walk.
        crate::definition::var_def_at_declaration_offset(&analysis.global_scope, byte_offset)?
    };
    let mut out = Vec::new();
    if include_declaration {
        out.push(span_to_range(source, line_index, var_def.definition_span));
    }
    // Unify every alias Tcl treats as one cell — namespace/global aliases
    // (`global`/`variable`/`namespace upvar`) and a class instance variable's
    // per-method copies — so the reference set spans them all.
    for r in crate::instance_variables::reference_spans(source, dialect, analysis, var_def) {
        out.push(span_to_range(source, line_index, r));
    }
    dedup_ranges(&mut out);
    Some(out)
}

/// Byte spans of every call site the namespace-aware class resolver
/// attributes to `class_def` (whose `all_classes` map key is `qname`),
/// excluding the declaration.
///
/// The class analogue of [`proc_reference_spans`] — shared by
/// [`class_references`] (Find All References) and the code-lens class
/// reference count so the two can never disagree.
#[must_use]
pub(crate) fn class_reference_spans(
    analysis: &AnalysisResult,
    ctx: crate::definition::CallResolution<'_>,
    qname: &str,
    class_def: &tcl_compiler::analyser::ClassDef,
) -> Vec<tcl_lexer::Span> {
    let indirect = indirect_names_reaching(analysis, &class_def.qualified_name);
    let retired = crate::definition::retired_call_sites(analysis);
    analysis
        .command_invocations
        .iter()
        .filter(|inv| !retired.contains(&inv.range.start()))
        .filter(|inv| {
            (invocation_references_class(analysis, inv, qname, class_def)
                && !forced_shadow_takes_the_call(
                    analysis,
                    ctx,
                    inv,
                    &class_def.name,
                    &class_def.qualified_name,
                ))
                || invocation_references_via_wildcard_import(
                    analysis,
                    ctx,
                    inv,
                    &class_def.name,
                    &class_def.qualified_name,
                    None,
                )
                || invocation_references_via_indirection(analysis, inv, &indirect, None)
        })
        .map(|inv| inv.range)
        .collect()
}

/// The name word of every definition of the class that a later one of the same
/// name replaced (`C destroy; oo::class create C {…}`).
pub(crate) fn replaced_class_declarations(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_def: &tcl_compiler::analyser::ClassDef,
) -> Vec<tcl_lexer::Span> {
    let bodies: Vec<tcl_lexer::Span> = analysis
        .class_body_spans
        .iter()
        .filter(|(name, body)| {
            *name == class_def.qualified_name && *body != class_def.body_span && !body.is_empty()
        })
        .map(|(_, body)| *body)
        .collect();
    if bodies.is_empty() {
        return Vec::new();
    }
    let tail = tcl_syntax::naming::key_tail(&class_def.qualified_name);
    let document = crate::member_sites::Document::new(source, dialect, analysis);
    let mut spans = Vec::new();
    for command in &document.commands() {
        let Some(body) = command
            .argv
            .iter()
            .position(|token| bodies.contains(&token.span))
        else {
            continue;
        };
        spans.extend((1..body).find_map(|index| {
            crate::member_sites::literal(command, index)
                .filter(|(text, _)| tcl_syntax::naming::key_tail(text) == tail)
                .map(|(_, token)| token.span)
        }));
    }
    spans
}

/// The class whose earlier definition, one that a later one replaced, has its
/// name at `offset`.
#[must_use]
pub fn class_replaced_after<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    offset: u32,
) -> Option<&'a str> {
    let dialect = crate::profile_for_dialect(&analysis.dialect);
    analysis
        .class_body_spans
        .iter()
        .filter_map(|(name, _)| analysis.all_classes.get(name))
        .find(|class| {
            replaced_class_declarations(source, dialect, analysis, class)
                .iter()
                .any(|span| span.start() <= offset && offset < span.end())
        })
        .map(|class| class.qualified_name.as_str())
}

/// The words naming `qualified` in this document's own exact `namespace
/// import`s, which the workspace pass leaves to this one (#3109, #3196).
fn exact_import_words<'a>(
    analysis: &'a AnalysisResult,
    qualified: &'a str,
) -> impl Iterator<Item = tcl_lexer::Span> + 'a {
    let target = qualified.trim_start_matches("::");
    analysis
        .namespace_imports
        .iter()
        .filter(move |import| {
            !import.conjectured
                && !import.pattern.contains(['*', '?', '['])
                && tcl_syntax::naming::normalise_qualified_name(&import.pattern)
                    .trim_start_matches("::")
                    == target
        })
        .map(|import| import.range)
}

/// Build references for a class name at the cursor (constructor invocations
/// plus `superclass`/`mixin` usages across every class body).  Prefers the
/// class whose declaration name span covers the cursor (so `Widget` at the
/// `::b::Widget` decl resolves to *that* namespace's class, not a same-named
/// one in another namespace — mirroring [`proc_references`]); else the first
/// class matching the word.
fn class_references(ctx: &RefCtx<'_>, word: &str) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let cursor_off = crate::definition::byte_offset_at(line_index, source, line, character);
    // Declaration under the cursor, else namespace-aware resolution — never a
    // namespace-blind `c.name == word` scan (which from a call site could
    // surface an unrelated same-named class's reference set).
    let (qname, class_def) =
        crate::definition::resolve_class_target_at(analysis, ctx.resolution, cursor_off, word)?;
    let mut out = Vec::new();
    if include_declaration {
        out.push(span_to_range(source, line_index, class_def.name_span));
    }
    // `superclass <C>` / `mixin <C>` (and `forward … TARGET`) usages are
    // ordinary command references — the analyser records each as a
    // `command_invocation` resolved in the referencing class's namespace — so
    // `class_reference_spans` (over `command_invocations`) already covers them,
    // in this document and, via the workspace index, across files.  Rename and
    // the code-lens count read the same collection, so the three never diverge.
    for span in class_reference_spans(analysis, ctx.resolution, qname, class_def) {
        out.push(span_to_range(source, line_index, span));
    }
    for span in exact_import_words(analysis, &class_def.qualified_name) {
        out.push(span_to_range(source, line_index, span));
    }
    for span in replaced_class_declarations(source, ctx.dialect, analysis, class_def) {
        out.push(span_to_range(source, line_index, span));
    }
    dedup_ranges(&mut out);
    Some(out)
}

/// Build references for a proc name at the cursor.  Prefers the proc whose
/// declaration the cursor sits on (so `helper` at the `a::helper` decl
/// resolves to *that* namespace's proc, not a same-named one in another
/// namespace); else the first proc matching the word.
fn proc_references(ctx: &RefCtx<'_>, word: &str) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let cursor_off = crate::definition::byte_offset_at(line_index, source, line, character);
    // Declaration under the cursor, else C Tcl's namespace-aware call-site
    // resolution — never a namespace-blind `p.name == word` scan (which from a
    // call site could surface an unrelated same-named proc's reference set).
    // The caller's whole-program view, not a fresh document-only one: the
    // span pass below already filters with `ctx.resolution`, so resolving the
    // *target* without it would make this function disagree with itself: it
    // would seed from the local definition a `-force` import deleted and then
    // drop every span that definition owns.
    let (qname, proc_def) = crate::definition::resolve_proc_target_at(
        analysis,
        source,
        cursor_off,
        word,
        ctx.resolution,
    )?;
    let mut out = Vec::new();
    if include_declaration {
        out.extend(
            declarations_of(analysis, proc_def)
                .into_iter()
                .map(|span| span_to_range(source, line_index, span)),
        );
    }
    for span in proc_reference_spans(analysis, ctx.resolution, qname, proc_def) {
        out.push(span_to_range(source, line_index, span));
    }
    for span in exact_import_words(analysis, &proc_def.qualified_name)
        .filter(|word| names_at(analysis, proc_def, word.start()))
    {
        out.push(span_to_range(source, line_index, span));
    }
    dedup_ranges(&mut out);
    Some(out)
}

/// Build references for an ensemble-subcommand call site: when the cursor
/// sits on the subcommand word of a `<ensemble> <subcommand>` call and it
/// resolves through a static `namespace ensemble create -map`/
/// `-subcommands` mapping, surface the target proc's declaration plus every
/// call site — the reference twin of `definition()`'s identical check.
/// The actual per-call-site matching needs no new
/// code: `proc_reference_spans` already matches on `resolved_qualified_name`
/// (not `inv.name == def_name`), and `analyser::ensemble_dispatch` puts the
/// target's resolved name on every subcommand call site — so rename / call-hierarchy / code-lens reference
/// counts pick this up automatically too, no separate changes needed there.
fn ensemble_subcommand_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let (head, sub, is_dollar) = crate::definition::instance_method_at_cursor(
        source,
        line,
        character,
        tcl_lexer::LexerConfig::for_profile(Some(ctx.dialect)),
    )?;
    if is_dollar {
        return None;
    }
    let cursor_off = crate::definition::byte_offset_at(line_index, source, line, character);
    let namespace = crate::definition::namespace_context_at(
        &analysis.global_scope,
        cursor_off,
        &analysis.namespace_overrides,
    );
    let target = crate::definition::ensemble_subcommand_target(analysis, &namespace, &head, &sub)?;
    let (qname, proc_def) = analysis.all_procs.get_key_value(target)?;
    let mut out = Vec::new();
    if include_declaration {
        out.push(span_to_range(source, line_index, proc_def.name_span));
    }
    for span in proc_reference_spans(analysis, ctx.resolution, qname, proc_def) {
        out.push(span_to_range(source, line_index, span));
    }
    dedup_ranges(&mut out);
    Some(out)
}

/// Build references for a `$obj method` call site: when the cursor sits on
/// the method-name token of an instance-method call and `$obj`'s class is
/// known, surface the method declaration plus every call site (intra-class
/// + external).
fn instance_method_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let (inst, method, is_dollar) = crate::definition::instance_method_at_cursor(
        source,
        line,
        character,
        tcl_lexer::LexerConfig::for_profile(Some(ctx.dialect)),
    )?;
    // Three receiver spellings reach an instance method, and all must be
    // recognised here — `definition.rs` and `hover.rs` already handle them.
    // `$obj m` names an instance *variable* whose class is known; `my m` /
    // `[self] m` / `[self object] m` are internal dispatches whose receiver
    // is the class whose body lexically encloses the call, and they also
    // reach unexported methods.  Without them find-references at a
    // `my duplListCheck` call site answers nothing at all, because
    // `analysis.instance_classes` has no entry named `my` — and likewise for
    // the `[self]` spellings.
    let line_index_local = tcl_lexer::LineIndex::new(source);
    let cursor = crate::definition::byte_offset_at(&line_index_local, source, line, character);
    let (class_q, external) =
        match crate::definition::receiver_instance_class_at(analysis, &inst, is_dollar, cursor) {
            Some(class_q) => (class_q.clone(), true),
            None if crate::definition::is_self_dispatch_keyword(&inst)
                || crate::definition::is_self_receiver_call(
                    &inst,
                    tcl_lexer::LexerConfig::for_profile(Some(ctx.dialect)),
                ) =>
            {
                let (class_q, _) =
                    crate::definition::self_dispatch_class_at(analysis, source, cursor)?;
                (class_q.to_owned(), false)
            }
            None => return None,
        };
    // The class that actually *declares* the implementation this call
    // reaches — which is not the receiver's own class when the method comes
    // from a `mixin` or a `superclass`: a scan keyed off the receiver class
    // alone gives up whenever the method is purely inherited, while
    // go-to-definition resolves it.
    // One shared linearisation walk with definition and hover.
    let provider_q = crate::oo_dispatch::method_dispatch_provider(
        analysis,
        &class_q,
        &method,
        external,
        crate::definition::MethodBucket::Instance,
    )
    .map_or(class_q, |(provider, _)| provider.to_owned());
    // `$obj method` dispatch is always an instance-method receiver — a
    // `classmethod` is never reached this way.
    let (decl_span, call_spans) =
        declaration_references(source, dialect, analysis, &provider_q, &method, false)?;
    Some(build_member_ranges(
        source,
        line_index,
        decl_span,
        call_spans,
        include_declaration,
    ))
}

/// References for the per-object method the cursor names (#2597): its
/// declaration(s) when `include_declaration`, then every call site on the
/// object that owns it.
fn object_method_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let target = object_method_target_at_cursor(ctx.analysis, ctx.source, ctx.line, ctx.character)?;
    let (decls, calls) = object_method_spans(ctx.source, ctx.dialect, ctx.analysis, &target);
    let mut out = Vec::new();
    if ctx.include_declaration {
        out.extend(
            decls
                .into_iter()
                .map(|span| span_to_range(ctx.source, ctx.line_index, span)),
        );
    }
    out.extend(
        calls
            .into_iter()
            .map(|span| span_to_range(ctx.source, ctx.line_index, span)),
    );
    dedup_ranges(&mut out);
    Some(out)
}

/// Build references for a bare `ClassName method` call site: the reverse of
/// [`instance_method_references`], for a `classmethod` — which dispatches on
/// the class's own command, never an instance, so it is never found by
/// `$obj`/`my` resolution.  Without this, Find References / Rename
/// triggered from the actual dispatch site (as opposed to the declaration
/// or a code lens) silently finds nothing.
fn classmethod_call_site_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let (inst, method, is_dollar) = crate::definition::instance_method_at_cursor(
        source,
        line,
        character,
        tcl_lexer::LexerConfig::for_profile(Some(ctx.dialect)),
    )?;
    if is_dollar {
        return None;
    }
    // `[self class] m` / `[info object class $o] m` dispatch on the class the
    // substitution names (#2599).
    let cursor = crate::definition::byte_offset_at(line_index, source, line, character);
    let receiver =
        crate::definition::class_object_receiver_class(analysis, &inst, cursor).unwrap_or(inst);
    let class_q =
        crate::definition::classmethod_dispatch_class(analysis, &receiver, &method, cursor)?;
    let (decl_span, call_spans) =
        declaration_references(source, dialect, analysis, &class_q, &method, true)?;
    Some(build_member_ranges(
        source,
        line_index,
        decl_span,
        call_spans,
        include_declaration,
    ))
}

/// Build references for a `Factory::make` call site — [incr Tcl]'s
/// colon-qualified class-proc dispatch.
///
/// itcl's class-scoped `proc` is its equivalent of `TclOO`'s `classmethod`,
/// but it is invoked as a *single* `::`-qualified command word, not as a
/// two-word `Factory make` dispatch (which in itcl is the unrelated
/// `ClassName instanceName` object-creation syntax).  The word is resolved
/// with Tcl's own current-namespace-then-global rule
/// ([`crate::definition::itcl_class_proc_target`]), so it reaches the class
/// the runtime would reach and nothing else.
///
/// Returns `None` for every other spelling, leaving ordinary qualified proc
/// calls to [`proc_references`].
fn itcl_class_proc_references(ctx: &RefCtx<'_>) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let (class_q, member) =
        crate::definition::itcl_class_proc_target_at(source, dialect, line, character, analysis)?;
    let (decl_span, call_spans) =
        method_references_for_class(source, dialect, analysis, &class_q, &member, true)?;
    Some(build_member_ranges(
        source,
        line_index,
        decl_span,
        call_spans,
        include_declaration,
    ))
}

/// Build references for a class member (method / classmethod / property)
/// when the cursor sits inside a class body and `word` matches a member:
/// re-segment the sibling method bodies for every invocation naming the
/// same member, then append external `$obj method` call sites.  Mirrors the
/// `rename_method` walk in `crate::rename`.
fn class_member_references(ctx: &RefCtx<'_>, word: &str) -> Option<Vec<LspRange>> {
    let RefCtx {
        source,
        dialect,
        line_index,
        line,
        character,
        analysis,
        include_declaration,
        ..
    } = *ctx;
    let cursor_offset = crate::definition::byte_offset_at(line_index, source, line, character);
    let (decl_span, call_spans) =
        match crate::member_sites::property_at(source, dialect, analysis, cursor_offset) {
            Some((class_q, property)) => {
                property_references_for_class(source, dialect, analysis, &class_q, &property)
            }
            None => find_class_member_references(source, dialect, word, analysis, cursor_offset),
        }?;
    Some(build_member_ranges(
        source,
        line_index,
        decl_span,
        call_spans,
        include_declaration,
    ))
}

/// Shared range-builder for the `(decl_span, call_spans)` member-reference
/// shape: optional declaration first, then every call site, deduped.
fn build_member_ranges(
    source: &str,
    line_index: &LineIndex,
    decl_span: tcl_lexer::Span,
    call_spans: Vec<tcl_lexer::Span>,
    include_declaration: bool,
) -> Vec<LspRange> {
    let mut out = Vec::new();
    if include_declaration {
        out.push(span_to_range(source, line_index, decl_span));
    }
    for s in call_spans {
        out.push(span_to_range(source, line_index, s));
    }
    dedup_ranges(&mut out);
    out
}

/// Every method / classmethod / constructor / destructor body span of `cd`
/// — the regions re-segmented for intra-class `my <member>` call sites.
/// `pub(crate)` so `rename`'s property-rename path can reuse it instead of
/// duplicating the same body-span collection.
pub(crate) fn collect_member_bodies(
    cd: &tcl_compiler::analyser::types::ClassDef,
) -> Vec<tcl_lexer::Span> {
    let accessors = cd
        .properties
        .values()
        .flat_map(|property| property.accessor_bodies.iter().copied());
    method_bodies(cd).chain(accessors).collect()
}

/// The bodies of a class's methods, constructor and destructor.
pub(crate) fn method_bodies(
    cd: &tcl_compiler::analyser::types::ClassDef,
) -> impl Iterator<Item = tcl_lexer::Span> {
    cd.methods
        .values()
        .chain(cd.class_methods.values())
        .chain(cd.constructors.iter())
        .chain(cd.destructor.iter())
        .map(|method| method.body_span)
}

/// Every member body span of `cd` reachable for `my <name>` dispatch from a
/// body scoped the same way `is_classmethod` selects: instance-scoped
/// (`false` — methods, constructors, the destructor, everywhere `self` is
/// the instance) or class-scoped (`true` — class methods only, where `self`
/// is the class object itself).  The two tables never merge (confirmed
/// against tclsh 9.0.4, see
/// `tcl_compiler::analyser::diagnostics::var_command`'s dispatch-scope
/// note): a `my` dispatch written in one can never reach a member of the
/// other, so the re-segmented body set passed to [`scan_method_sites`]
/// must stay scoped to the same table `is_classmethod` selects — unlike
/// [`collect_member_bodies`], which mixes both (used only where the caller
/// has no per-table dispatch-scope concern of its own, e.g. `rename`'s
/// property scan).
pub(crate) fn collect_member_bodies_scoped(
    cd: &tcl_compiler::analyser::types::ClassDef,
    is_classmethod: bool,
) -> Vec<tcl_lexer::Span> {
    if is_classmethod {
        return cd.class_methods.values().map(|m| m.body_span).collect();
    }
    cd.methods
        .values()
        .chain(cd.constructors.iter())
        .chain(cd.destructor.iter())
        .map(|m| m.body_span)
        .chain(
            cd.properties
                .values()
                .flat_map(|property| property.accessor_bodies.iter().copied()),
        )
        .collect()
}

/// Which of a class's independent member tables a name resolves to —
/// methods, classmethods, and properties never share one table, so a name
/// collision between them (rare, but real) needs an explicit tag alongside
/// its span; see [`resolve_member_span`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberSel {
    Method,
    ClassMethod,
    Property,
}

/// Resolve which member of `class_def` named `word` a cursor at
/// `cursor_offset` refers to.
///
/// Methods, classmethods, and properties are independent tables, so a name
/// shared by more than one (rare, but real — `TclOO` never merges them)
/// disambiguates by which declaration's own span the cursor sits on;
/// otherwise falls back to the methods → classmethods → properties priority
/// order (the cursor sits on a call site, not any declaration, or there is
/// no collision at all).  `None` when `word` matches nothing in `class_def`.
pub(crate) fn resolve_member_span(
    class_def: &tcl_compiler::analyser::types::ClassDef,
    word: &str,
    cursor_offset: u32,
) -> Option<(MemberSel, tcl_lexer::Span)> {
    let candidates: Vec<(MemberSel, tcl_lexer::Span)> = [
        class_def
            .methods
            .get(word)
            .map(|m| (MemberSel::Method, m.name_span)),
        class_def
            .class_methods
            .get(word)
            .map(|m| (MemberSel::ClassMethod, m.name_span)),
        class_def
            .properties
            .get(word)
            .map(|p| (MemberSel::Property, p.name_span)),
    ]
    .into_iter()
    .flatten()
    .collect();
    candidates
        .iter()
        .find(|(_, span)| span.start() <= cursor_offset && cursor_offset <= span.end())
        .or_else(|| candidates.first())
        .copied()
}

/// Every class whose `method` is the *same source declaration* as `class_q`'s,
/// `class_q` first.  One `method m` word declares it on several classes when
/// the definition runs once per value (`foreach c {A B} {oo::class create $c
/// {method m …}}`), so its references and its rename belong to all of them.
pub(crate) fn classes_sharing_declaration(
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Vec<String> {
    let decl = |cd: &tcl_compiler::analyser::ClassDef| {
        if is_classmethod {
            cd.class_methods.get(method)
        } else {
            cd.methods.get(method)
        }
        .map(|m| m.name_span)
        .filter(|span| !span.is_empty())
    };
    let mut out = vec![class_q.to_owned()];
    if let Some(span) = analysis.all_classes.get(class_q).and_then(decl) {
        let mut others: Vec<String> = analysis
            .all_classes
            .iter()
            .filter(|(q, cd)| q.as_str() != class_q && decl(cd) == Some(span))
            .map(|(q, _)| q.clone())
            .collect();
        others.sort();
        out.extend(others);
    }
    out
}

/// The read-only references of the declaration `class_q`'s `method` comes
/// from: [`method_references_readonly`] plus the `next` / `nextto` sites that
/// reach it (references, never rename sites), over every class
/// [`classes_sharing_declaration`] finds.
fn declaration_references(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    let mut found: Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> = None;
    for class in classes_sharing_declaration(analysis, class_q, method, is_classmethod) {
        let Some((decl, calls)) =
            method_references_readonly(source, dialect, analysis, &class, method, is_classmethod)
        else {
            continue;
        };
        let sites = &mut found.get_or_insert_with(|| (decl, Vec::new())).1;
        sites.extend(calls);
        sites.extend(method_next_dispatch_spans(
            analysis,
            source,
            dialect,
            &class,
            method,
            is_classmethod,
        ));
    }
    found
}

/// Resolve a method's declaration span plus every call site —
/// intra-class (re-segment the class's own method bodies plus any
/// inheriting subclass's bodies) and external (`$obj method` across the
/// document).  Returns `None` when `class_q` has no method / classmethod
/// named `method`.
pub(crate) fn method_references_readonly(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    method_references_with_inherited_bodies(
        source,
        dialect,
        analysis,
        class_q,
        method,
        is_classmethod,
        true,
    )
}

pub(crate) fn method_references_for_class(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    method_references_with_inherited_bodies(
        source,
        dialect,
        analysis,
        class_q,
        method,
        is_classmethod,
        false,
    )
}

/// The `my method` calls in the ancestors of `class_q` that find no such method
/// of their own, so only an object of a subclass answers them.
fn ancestor_self_calls(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    decl_span: tcl_lexer::Span,
) -> Vec<tcl_lexer::Span> {
    let bucket = crate::definition::MethodBucket::Instance;
    let mut spans = Vec::new();
    for ancestor in analysis.class_hierarchy().mro_or_self(class_q) {
        let Some(ancestor_def) = analysis.all_classes.get(&ancestor) else {
            continue;
        };
        if crate::oo_dispatch::method_dispatch_provider(analysis, &ancestor, method, false, bucket)
            .is_some()
        {
            continue;
        }
        spans.extend(scan_method_sites_by_kind(
            source,
            dialect,
            &collect_member_bodies_scoped(ancestor_def, false),
            method,
            Some(decl_span),
            false,
            false,
        ));
    }
    spans
}

fn method_references_with_inherited_bodies(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
    include_ancestor_calls: bool,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    use tcl_lexer::Span;
    let class_def = analysis.all_classes.get(class_q)?;
    let method_def = if is_classmethod {
        class_def.class_methods.get(method)
    } else {
        class_def.methods.get(method)
    }?;
    let decl_span = method_def.name_span;

    let mut call_spans: Vec<Span> = Vec::new();
    // Intra-class `my method` dispatch: `self`/`my` is bound to the instance
    // for a plain method (and its constructors/destructor) and to the class
    // object itself for a classmethod — the two tables never merge
    // (confirmed against tclsh 9.0.4), so the re-segmented body set must
    // stay scoped to the same table `is_classmethod` selects on both sides
    // (see `collect_member_bodies_scoped`) — mixing them lets a classmethod
    // wrongly "reach" an unrelated instance method (or vice versa) whenever
    // the two happen to share a name.
    //
    // For a plain method, scan `class_q`'s own bodies **and** the bodies of
    // every subclass that *inherits* this definition — a class whose MRO
    // resolves `method` to `class_q` (i.e. it does not override).  A pure
    // inheritor is not itself a rename family member (it declares no copy of
    // `method`), but its `my method` calls dispatch to `class_q`'s
    // definition, so they must rename with it; omitting them leaves those
    // call sites pointing at the old name.  A subclass that *overrides* `method`
    // resolves to itself, not `class_q`, so its bodies are handled under its
    // own family entry — never here.  A classmethod has no equivalent
    // inheriting-subclass walk here: unlike the instance MRO, there's no
    // established evidence in this codebase of how classmethod inheritance
    // should fold into this specific intra-class scan, so this stays scoped
    // to `class_q`'s own class-method bodies only.
    if is_classmethod {
        let bodies: Vec<Span> = collect_member_bodies_scoped(class_def, true);
        call_spans.extend(scan_method_sites(
            source,
            dialect,
            &bodies,
            method,
            Some(decl_span),
            method_def.visibility == DeclaredMemberVisibility::Public.as_str(),
        ));
    } else {
        let bodies: Vec<Span> = collect_member_bodies_scoped(class_def, false);
        call_spans.extend(scan_method_sites(
            source,
            dialect,
            &bodies,
            method,
            Some(decl_span),
            method_def.visibility == DeclaredMemberVisibility::Public.as_str(),
        ));
        for (other_q, other_cd) in &analysis.all_classes {
            if other_q.as_str() == class_q {
                continue;
            }
            // The two dispatch kinds are asked separately because they can
            // genuinely land on different classes.  An inheritor can `export`
            // / `unexport` an inherited name without redeclaring it, and each
            // `mixin` branch decides for itself, so whether a captured
            // `[self]` object command reaches *this* declaration is a fact
            // about that receiver's external dispatch — not about the
            // provider's own visibility, and not the same question `my` asks.
            // Oracle, byte-identical on tclsh 8.6.16 and
            // 9.0.4: with `MChild {superclass MBase; unexport m}` mixed into
            // `D {superclass A}`, `my m` inside `D` reaches `MBase::m` while
            // `[list [self] m]` reaches `A::m`.
            //
            // Both are asked through the shared dispatch walk rather than
            // re-read here, so this direction and the cursor-origin
            // resolution in `list_built_self_method_target_at_cursor` cannot
            // disagree about which family a site belongs to — the exact
            // invariant a half-applied rename would break.
            let provider_for = |external| {
                crate::oo_dispatch::method_dispatch_provider(
                    analysis,
                    other_q,
                    method,
                    external,
                    crate::definition::MethodBucket::Instance,
                )
                .is_some_and(|(provider, _)| provider == class_q)
            };
            let dispatches_internally = provider_for(false);
            let external_callback_allowed = provider_for(true);
            if !dispatches_internally && !external_callback_allowed {
                continue;
            }
            let inherited_bodies = collect_member_bodies_scoped(other_cd, false);
            call_spans.extend(scan_method_sites_by_kind(
                source,
                dialect,
                &inherited_bodies,
                method,
                Some(decl_span),
                external_callback_allowed,
                // `my` sites here belong to whichever family the *internal*
                // dispatch reaches; when that is a different class, only the
                // deferred captures are this declaration's.
                !dispatches_internally,
            ));
        }
    }
    if include_ancestor_calls
        && !is_classmethod
        && method_def.visibility != DeclaredMemberVisibility::Private.as_str()
    {
        call_spans.extend(ancestor_self_calls(
            source, dialect, analysis, class_q, method, decl_span,
        ));
    }
    // External `$obj method` / bare `ClassName method` sites.
    call_spans.extend(find_obj_method_call_sites(
        source,
        dialect,
        analysis,
        class_q,
        method,
        is_classmethod,
    ));
    // Definition-body words that *name* the member — `export m` / `unexport m`
    // / `filter m` / `deletemethod m` (the registry's
    // `MemberRefKind::Method` members).  These are references, and rewriting
    // them is load-bearing: an `export` left naming the old name leaves the
    // renamed method unexported and every call to it fails (tclsh 9.0.4 /
    // 8.6.16 alike).
    call_spans.extend(member_reference_spans(
        source,
        dialect,
        analysis,
        class_def,
        method,
        WordSides::of_member(class_def, method, is_classmethod),
    ));
    let member = crate::member_sites::Member {
        class_q,
        name: method,
        is_classmethod,
    };
    let named = crate::member_sites::method_sites(source, dialect, analysis, member, &[]).spans;
    call_spans.extend(named.into_iter().filter(|span| *span != decl_span));
    call_spans.sort_unstable_by_key(|span| (span.start(), span.end()));
    call_spans.dedup();
    Some((decl_span, call_spans))
}

/// Resolve a list-built `[self]` callback method word under `cursor_offset`
/// to the class that provides it and the matching method table.
///
/// This is the cursor-side twin of [`method_references_for_class`].  It first
/// resolves the enclosing receiver through the ordinary `TclOO` hierarchy, then
/// accepts the position only when the shared declaration-driven scan reports
/// the exact word span as one of its callback references.  Definition,
/// references, prepare-rename, and rename therefore cannot infer a callback
/// target from looser syntax than the code lens uses.
///
/// An **inherited** provider is a normal answer: the walk
/// applies the receiver's own effective export state, so a captured `[self]`
/// callback in a subclass joins the provider's edit family exactly when
/// `method_references_for_class` collects it from the other direction, and
/// abstains — through the same [`crate::oo_dispatch::method_dispatch_provider`]
/// reading — when the receiver has unexported the name.
pub(crate) fn list_built_self_method_target_at_cursor(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    word: &str,
    cursor_offset: u32,
) -> Option<(String, bool)> {
    let (receiver_q, is_classmethod, external) =
        callback_prefix_method_receiver_at_cursor(source, dialect, analysis, word, cursor_offset)?;
    let bucket = if is_classmethod {
        crate::definition::MethodBucket::Class
    } else {
        crate::definition::MethodBucket::Instance
    };
    let (provider, _) = crate::oo_dispatch::method_dispatch_provider(
        analysis,
        &receiver_q,
        word,
        external,
        bucket,
    )?;
    Some((provider.to_owned(), is_classmethod))
}

/// Resolve a callback-captured method word under `cursor_offset` — the
/// `[self]` / `my` forms of [`list_built_self_method_target_at_cursor`], then
/// an object receiver (`[list $o m]`, `[list obj m]`, #2598) — to the class
/// providing it and whether it is a class-side method.
///
/// The object-receiver form is accepted only when the shared document scan
/// ([`find_obj_method_call_sites`], which the lens and rename also use, here
/// restricted to its callback sites) reports the exact word span for that
/// provider, so the cursor side cannot infer a target from looser syntax
/// than the reference side, and a direct `$o m` keeps its own resolver.
pub(crate) fn callback_method_target_at_cursor(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    word: &str,
    cursor_offset: u32,
) -> Option<(String, bool)> {
    if let Some(found) =
        list_built_self_method_target_at_cursor(source, dialect, analysis, word, cursor_offset)
    {
        return Some(found);
    }
    let mut candidates: Vec<(&String, bool)> = analysis
        .all_classes
        .iter()
        .flat_map(|(class_q, cd)| {
            [
                cd.methods.contains_key(word).then_some((class_q, false)),
                cd.class_methods
                    .contains_key(word)
                    .then_some((class_q, true)),
            ]
        })
        .flatten()
        .collect();
    candidates.sort();
    candidates
        .into_iter()
        .find_map(|(class_q, is_classmethod)| {
            obj_method_callback_sites(source, dialect, analysis, class_q, word, is_classmethod)
                .iter()
                .any(|span| span_contains_offset(*span, cursor_offset))
                .then(|| (class_q.clone(), is_classmethod))
        })
}

/// Classify a static `TclOO` callback prefix at the cursor without requiring its
/// method provider to be declared in the current document.  Hosts combine this
/// receiver/access fact with the workspace dispatch chain for cross-file MRO.
#[must_use]
pub fn callback_prefix_method_receiver_at_cursor(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    word: &str,
    cursor_offset: u32,
) -> Option<(String, bool, bool)> {
    let receiver_q = crate::definition::enclosing_class_at(analysis, cursor_offset)?;
    let receiver = analysis.all_classes.get(receiver_q)?;
    let is_classmethod = receiver
        .class_methods
        .values()
        .any(|method| span_contains_offset(method.body_span, cursor_offset));
    let body = if is_classmethod {
        receiver
            .class_methods
            .values()
            .find(|method| span_contains_offset(method.body_span, cursor_offset))?
            .body_span
    } else {
        receiver
            .methods
            .values()
            .chain(receiver.constructors.iter())
            .chain(receiver.destructor.iter())
            .find(|method| span_contains_offset(method.body_span, cursor_offset))?
            .body_span
    };
    let target = command_prefix_target_at_cursor(source, dialect, body, cursor_offset)?;
    let external = target.kind == tcl_registry::CommandPrefixTarget::CurrentObjectExternalMethod;
    if target.kind == tcl_registry::CommandPrefixTarget::DirectCommandHead {
        return None;
    }
    let span = target.span;
    if source_span_text(source, span) != word {
        return None;
    }
    Some((receiver_q.to_owned(), is_classmethod, external))
}

fn span_contains_offset(span: tcl_lexer::Span, offset: u32) -> bool {
    span.start() <= offset && offset < span.end()
}

/// A property's declaration span and every `-name` option that names it
/// (`$o configure -name 1`, `my configure -name`, and `C new -name 1` when
/// the constructor hands its arguments on). The code lens, references and
/// rename all read this. `None` when `class_q` has no such property.
pub(crate) fn property_references_for_class(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    property: &str,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    let class_def = analysis.all_classes.get(class_q)?;
    let decl_span = class_def.properties.get(property)?.name_span;
    let options =
        crate::member_sites::property_sites(source, dialect, analysis, class_q, property).spans;
    Some((decl_span, options))
}

/// The `next` / `nextto` super-dispatch spans in this document that reach
/// `class_q`'s own `method` — polymorphic **references** to it.  A `next`
/// inside an override invokes the *overridden* implementation, never the
/// enclosing method itself (tclsh 8.6.18 / 9.0.4: `Kid::greet`'s `[next]`
/// runs `Base::greet`), so the sites credited here sit in *other* classes'
/// same-named member bodies and are resolved with the same
/// [`ClassHierarchy::member_next_provider`](tcl_compiler::analyser::class_hierarchy::ClassHierarchy::member_next_provider)
/// walk go-to-definition uses (#2596).
///
/// Kept out of [`method_references_for_class`] because that set also drives
/// *rename*, and `next` / `nextto` are keywords that must never be rewritten
/// to the new name; only the reference paths add these.  Empty when
/// `class_q` does not define `method` as a member of the stated kind.
#[must_use]
pub fn method_next_dispatch_spans(
    analysis: &AnalysisResult,
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Vec<tcl_lexer::Span> {
    use tcl_compiler::analyser::class_hierarchy::{CONSTRUCTOR_MEMBER, DESTRUCTOR_MEMBER};
    // The two nameless slots have their own chain resolvers.
    let nameless = match method {
        CONSTRUCTOR_MEMBER => Some(constructor_next_chain_references(
            source, dialect, analysis, class_q,
        )),
        DESTRUCTOR_MEMBER => Some(destructor_next_chain_references(
            source, dialect, analysis, class_q,
        )),
        _ => None,
    };
    if let Some(found) = nameless {
        return found.map_or_default(|(_, calls)| calls);
    }
    let bucket = |cd: &tcl_compiler::analyser::ClassDef| {
        if is_classmethod {
            cd.class_methods.get(method)
        } else {
            cd.methods.get(method)
        }
        .map(|m| m.body_span)
    };
    if analysis.all_classes.get(class_q).and_then(bucket).is_none() {
        return Vec::new();
    }
    let hierarchy = analysis.class_hierarchy();
    let mut out = Vec::new();
    for (other_q, other_cd) in &analysis.all_classes {
        if other_q == class_q {
            continue;
        }
        let Some(body) = bucket(other_cd) else {
            continue;
        };
        for (span, target) in scan_next_dispatch_sites_with_target(source, dialect, body) {
            let start_from = target.map(|t| canonicalise_class_name(analysis, other_q, &t));
            // The chain a `next` walks is the *receiver's*: a mixin's `next`
            // continues into the class it is mixed into (tclsh 8.6.18 /
            // 9.0.4), which the mixin's own MRO never lists.  So every class
            // whose linearisation passes through `other_q` is a candidate
            // receiver.
            let reaches = hierarchy.mro_map.keys().any(|receiver| {
                hierarchy.member_next_provider(
                    receiver,
                    method,
                    other_q,
                    start_from.as_deref(),
                    source,
                ) == Some(class_q)
            });
            if reaches {
                out.push(span);
            }
        }
    }
    out.sort_by_key(|s| (s.start(), s.end()));
    out
}

/// Every `next` / `nextto` site inside `class_q`'s own `method` body, each
/// paired with `nextto`'s target class as written (`None` for `next`).
///
/// For the cross-document family pass: the document holding an override
/// often cannot resolve where its `next` lands (the overridden class lives
/// elsewhere), so the server resolves each site against the workspace
/// dispatch chain and keeps only those reaching the requested class (#2596).
#[must_use]
pub fn own_next_dispatch_sites(
    analysis: &AnalysisResult,
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Vec<(tcl_lexer::Span, Option<String>)> {
    let Some(class_def) = analysis.all_classes.get(class_q) else {
        return Vec::new();
    };
    let member = if is_classmethod {
        class_def.class_methods.get(method)
    } else {
        class_def.methods.get(method)
    };
    let Some(m) = member else {
        return Vec::new();
    };
    scan_next_dispatch_sites_with_target(source, dialect, m.body_span)
        .into_iter()
        .map(|(span, target)| {
            (
                span,
                target.map(|t| canonicalise_class_name(analysis, class_q, &t)),
            )
        })
        .collect()
}

/// Canonicalise a written class name (`nextto`'s argument) to the qualified
/// form keyed in `analysis.all_classes`, owner-aware — the same resolution
/// `definition.rs`'s go-to-definition `next`/`nextto` handling uses (kept as
/// a separate copy rather than shared: it is a two-line wrapper around the
/// registry's own `resolve_class_name`, so a cross-module `pub(crate)`
/// promotion would cost more than it saves). Falls back to the written name
/// when nothing resolves, so the caller's MRO lookup simply finds no match.
fn canonicalise_class_name(analysis: &AnalysisResult, owner: &str, name: &str) -> String {
    let tail_index =
        tcl_compiler::analyser::class_hierarchy::build_tail_index(analysis.all_classes.keys());
    tcl_compiler::analyser::class_hierarchy::resolve_class_name(
        name,
        owner,
        |n| analysis.all_classes.contains_key(n),
        &tail_index,
    )
    .unwrap_or_else(|| name.to_owned())
}

/// Every `next` / `nextto` call site — across every other class in this
/// document — whose target resolves (via the class hierarchy's MRO) to
/// `class_q`'s own effective constructor: a subclass constructor chaining
/// up to its superclass's is a name-independent but still meaningful
/// "referenced by an overriding subclass" relationship, the
/// constructor counterpart of [`method_next_dispatch_spans`]. Constructors
/// have no name-based dispatch, so this next-chain scan is the *whole*
/// reference story for one — no `my`/`$obj` call-site scan applies, unlike
/// [`method_references_for_class`]. Returns `None` when `class_q` declares
/// no explicit constructor.
///
/// Not gated by `DefinerFamily`: `next` / `nextto` and the MRO this walks
/// (`ClassHierarchy::mro_map`, built by `tcloo_linearise` for every
/// `ClassDef` alike) are `TclOO`-specific — Snit / [incr Tcl] classes have
/// different chaining models the registry does not even register a
/// `next`/`nextto` command for.  [`method_next_dispatch_spans`] /
/// [`ClassHierarchy::next_provider`] likewise run across every definer
/// family, with no itcl/Snit exclusion (unlike
/// `find_obj_method_call_sites`'s classmethod dispatch-shape check, which
/// *does* consult `is_itcl_class` for an unrelated concern), so gating only
/// the constructor/destructor path here would be inconsistent: scoping the
/// whole next/nextto reference system by family is the coherent alternative.
pub(crate) fn constructor_next_chain_references(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    let class_def = analysis.all_classes.get(class_q)?;
    let decl_span = class_def.constructors.last()?.name_span;
    let hierarchy = analysis.class_hierarchy();
    let mut call_spans = Vec::new();
    for (other_q, other_cd) in &analysis.all_classes {
        if other_q == class_q {
            continue;
        }
        let Some(ctor) = other_cd.constructors.last() else {
            continue;
        };
        for (span, target) in scan_next_dispatch_sites_with_target(source, dialect, ctor.body_span)
        {
            let start_from = target.map(|t| canonicalise_class_name(analysis, other_q, &t));
            if hierarchy.constructor_next_provider(other_q, start_from.as_deref(), source)
                == Some(class_q)
            {
                call_spans.push(span);
            }
        }
    }
    Some((decl_span, call_spans))
}

/// The destructor counterpart of [`constructor_next_chain_references`].
/// Returns `None` when `class_q` declares no explicit destructor.
pub(crate) fn destructor_next_chain_references(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    let class_def = analysis.all_classes.get(class_q)?;
    let decl_span = class_def.destructor.as_ref()?.name_span;
    let hierarchy = analysis.class_hierarchy();
    let mut call_spans = Vec::new();
    for (other_q, other_cd) in &analysis.all_classes {
        if other_q == class_q {
            continue;
        }
        let Some(dtor) = &other_cd.destructor else {
            continue;
        };
        for (span, target) in scan_next_dispatch_sites_with_target(source, dialect, dtor.body_span)
        {
            let start_from = target.map(|t| canonicalise_class_name(analysis, other_q, &t));
            if hierarchy.destructor_next_provider(other_q, start_from.as_deref()) == Some(class_q) {
                call_spans.push(span);
            }
        }
    }
    Some((decl_span, call_spans))
}

/// The external `$obj method` / bare `objcmd method` call sites for `method`
/// on instances of `class_q` **within `source`**, independent of whether
/// `class_q` is *defined* in this document.
///
/// The building block for cross-file references from a **pure-consumer**
/// document — one that only creates and uses instances of a class defined
/// elsewhere (`set d [::other::Cls new]; $d method`).  Such a document defines
/// no class body, so [`method_reference_spans_in_document`] /
/// [`inherited_method_spans_in_document`] (which key off a local class body)
/// find nothing; this keys off `instance_classes`, which the cross-file
/// analysis populates from the workspace class set.
///
/// `classmethod_class_names` carries the caller's *workspace-wide* knowledge
/// of which class names are valid bare-dispatch heads for `method` when it is
/// a `classmethod` — a pure-consumer document has no local `ClassDef` for
/// `class_q` to derive this from (unlike the same-document path, whose
/// [`find_obj_method_call_sites`] derives it from `analysis.all_classes`
/// directly), so the caller supplies it from the workspace index's
/// [`WorkspaceMethod`](crate::workspace_index::WorkspaceMethod) `kind`
/// instead.  Empty when `method` is not a classmethod, or the caller has no
/// workspace index.
///
/// `target` is `(class_q, method, is_classmethod)`.  `workspace` says what
/// each qualified name is in the other workspace files — a class, another
/// command, or nothing — so a constructor receiver (`[Kid new] m`) resolves
/// its head as Tcl would across the whole program.
#[must_use]
pub fn obj_method_call_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: (&str, &str, bool),
    classmethod_class_names: &[String],
    workspace: crate::definition::WorkspaceCommands<'_>,
) -> Vec<tcl_lexer::Span> {
    obj_method_sites(
        source,
        dialect,
        analysis,
        target,
        classmethod_class_names,
        false,
        Some(workspace),
    )
}

/// Reference spans for `method` on `class_q` **within `source`**, for
/// cross-document aggregation: every `$obj method` / `my method` call site,
/// plus the declaration when `include_decl`.  Empty when `class_q` does not
/// define `method` in this document.
///
/// The reference analogue of [`crate::rename::method_spans_in_document`]: the
/// server calls it per definer document in a method's override family (the
/// current document is already covered by [`references`]).
#[must_use]
pub fn method_reference_spans_in_document(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    include_decl: bool,
    is_classmethod: bool,
) -> Vec<tcl_lexer::Span> {
    match method_references_readonly(source, dialect, analysis, class_q, method, is_classmethod) {
        Some((decl, mut calls)) => {
            if include_decl {
                calls.push(decl);
            }
            // `next` / `nextto` super-dispatch is a reference (references path
            // only; rename uses `method_spans_in_document`, which excludes it).
            calls.extend(method_next_dispatch_spans(
                analysis,
                source,
                dialect,
                class_q,
                method,
                is_classmethod,
            ));
            calls
        }
        // A document that only extends the class (`oo::define Cls export m`
        // apart from `m`'s declaration) still names the member (#2595).
        None => member_reference_spans_for_class(
            source,
            dialect,
            analysis,
            class_q,
            method,
            is_classmethod,
        ),
    }
}

/// [`scan_method_sites`] with registry-declared deferred callback
/// recognition.  `external_callback_allowed` is the target method's
/// visibility gate: `[self] method` captures the externally-dispatched object
/// command and therefore requires `public`, whereas `[list my method]` stays
/// in the current object's private dispatch path.
pub(crate) fn scan_method_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    bodies: &[tcl_lexer::Span],
    method: &str,
    skip: Option<tcl_lexer::Span>,
    external_callback_allowed: bool,
) -> Vec<tcl_lexer::Span> {
    scan_method_sites_by_kind(
        source,
        dialect,
        bodies,
        method,
        skip,
        external_callback_allowed,
        false,
    )
}

fn scan_method_sites_by_kind(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    bodies: &[tcl_lexer::Span],
    method: &str,
    skip: Option<tcl_lexer::Span>,
    external_callback_allowed: bool,
    callbacks_only: bool,
) -> Vec<tcl_lexer::Span> {
    let registry = crate::registry_for_dialect_profile(dialect);
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    let ctx = MyMethodScan {
        source,
        dialect,
        registry,
        identities: &identities,
        method,
        skip,
        external_callback_allowed,
        callbacks_only,
        stored_callbacks: &[],
    };
    let mut out: Vec<tcl_lexer::Span> = Vec::new();
    let mut seen: FxHashSet<(u32, u32)> = FxHashSet::default();
    for &body_span in bodies {
        let stored_callbacks = stored_callback_targets(ctx, body_span);
        let body_ctx = MyMethodScan {
            stored_callbacks: &stored_callbacks,
            ..ctx
        };
        let mut sink = SpanSink {
            out: &mut out,
            seen: &mut seen,
        };
        scan_my_method_body(body_ctx, body_span, &mut sink);
    }
    out
}

/// Read-only context for the intra-class `my method` call-site scan: the
/// document `source`, its `dialect`, the `method` being looked up, and the
/// declaration span to `skip` (so the method's own name token isn't reported
/// as a call to itself).
#[derive(Clone, Copy)]
struct MyMethodScan<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &'a tcl_registry::CommandRegistry,
    identities: &'a tcl_compiler::realm::CommandBindingRealm,
    method: &'a str,
    skip: Option<tcl_lexer::Span>,
    /// `[list [self] METHOD ...]` later dispatches through the external
    /// object command and therefore counts only for an exported method.
    /// `[list my METHOD ...]` is always eligible because it retains the
    /// current method frame's private dispatch semantics.
    external_callback_allowed: bool,
    /// Suppress direct dispatches while proving a cursor sits on a deferred
    /// callback target rather than an ordinary method reference.
    callbacks_only: bool,
    /// At most one same-scope static callback assignment per variable.  This
    /// is deliberately source-local and conservative; ambiguous writes are
    /// omitted before the callback walker sees them.
    stored_callbacks: &'a [StoredCallbackTarget],
}

#[derive(Clone)]
struct StoredCallbackTarget {
    variable: String,
    assignment_end: u32,
    target: PrefixTargetAtSpan,
}

/// Recover only the one-hop, same-frame constant form of a stored callback.
///
/// This deliberately treats every write to a variable as a candidate write:
/// if there is more than one write, or the sole write is dynamic, the variable
/// is omitted.  That makes reassignment, branch joins, parameters, and other
/// incomplete SSA cases abstain without teaching this LSP scanner a command
/// name or inventing a target.
fn stored_callback_targets(
    ctx: MyMethodScan<'_>,
    body_span: tcl_lexer::Span,
) -> Vec<StoredCallbackTarget> {
    use std::collections::HashMap;

    let (start, end) = strip_outer_braces(ctx.source, body_span);
    if start >= end || end > ctx.source.len() {
        return Vec::new();
    }
    let mut writes: HashMap<String, (u32, Option<PrefixTargetAtSpan>)> = HashMap::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let has_scope_alias =
        collect_stored_callback_writes(ctx, start, end, 0, &mut writes, &mut counts);
    if has_scope_alias {
        return Vec::new();
    }
    writes
        .into_iter()
        .filter_map(|(name, (assignment_end, target))| {
            if counts.get(&name) != Some(&1) {
                return None;
            }
            target.map(|target| StoredCallbackTarget {
                variable: name,
                assignment_end,
                target,
            })
        })
        .collect()
}

/// Collect callback assignments from every registry-declared same-frame
/// region. The callback consumer already descends through these regions; the
/// write inventory must cover the identical control-flow surface or a nested
/// reassignment could leave a stale outer callback looking unique.
fn collect_stored_callback_writes(
    ctx: MyMethodScan<'_>,
    start: usize,
    end: usize,
    depth: u32,
    writes: &mut std::collections::HashMap<String, (u32, Option<PrefixTargetAtSpan>)>,
    counts: &mut std::collections::HashMap<String, usize>,
) -> bool {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    use tcl_lexer::TokenType;
    use tcl_registry::ArgRole;
    use tcl_registry::hooks::LoweringHookId;

    if MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) || start >= end || end > ctx.source.len() {
        return false;
    }
    let commands = segment_commands_with_offset_and_config(
        &ctx.source[start..end],
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    );
    let mut has_scope_alias = false;
    for cmd in commands {
        let (Some(head), Some(written)) = (cmd.argv.first(), cmd.texts.first()) else {
            continue;
        };
        let resolved = ctx
            .identities
            .head_words(written, head.span.start())
            .resolved;
        let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
        // Only the registry's typed `Set` lowering relation says that the
        // value immediately follows the VarWrite name.  Other VarWrite
        // commands (lassign, scan, array set, …) deliberately do not enter
        // this callback-value path.
        let resolved_call = ctx.registry.resolve_call(
            resolved,
            &args,
            Some(crate::document_context_for_profile(ctx.dialect).authoring_query()),
        );
        has_scope_alias |= resolved_call.is_some_and(|call| {
            matches!(
                call.lowering_hook,
                Some(LoweringHookId::Global | LoweringHookId::Variable | LoweringHookId::Upvar)
            ) || call.sub.is_some_and(|sub| sub.creates_scope_alias)
        });
        let is_scalar_assignment =
            resolved_call.is_some_and(|call| call.lowering_hook == Some(LoweringHookId::Set));
        for var_idx in ctx
            .registry
            .arg_indices_for_role(resolved, &args, ArgRole::VarWrite)
        {
            let (Some(var), Some(&var_tok)) =
                (cmd.texts.get(var_idx + 1), cmd.argv.get(var_idx + 1))
            else {
                continue;
            };
            if var_tok.kind != TokenType::Esc
                || cmd.single_token_word.get(var_idx + 1) != Some(&true)
                || var.contains("::")
                || var.contains('(')
            {
                continue;
            }
            let count = counts.entry(var.clone()).or_default();
            *count += 1;
            let value_target = is_scalar_assignment
                .then(|| {
                    cmd.argv.get(var_idx + 2).and_then(|&value_tok| {
                        (value_tok.kind == TokenType::Cmd
                            && cmd.single_token_word.get(var_idx + 2) == Some(&true))
                        .then(|| command_prefix_targets_from_word(ctx, &value_tok, 0))
                        .and_then(|targets| (targets.len() == 1).then(|| targets[0]))
                    })
                })
                .flatten();
            writes.insert(var.clone(), (cmd.span.end(), value_target));
        }
        for (nested_start, nested_end) in nested_dispatch_regions_with_identities(
            ctx.source,
            ctx.dialect,
            ctx.registry,
            ctx.identities,
            &cmd,
        ) {
            has_scope_alias |= collect_stored_callback_writes(
                ctx,
                nested_start,
                nested_end,
                depth + 1,
                writes,
                counts,
            );
        }
    }
    has_scope_alias
}

/// Scan a brace-delimited body span for `my method` call sites (stripping the
/// surrounding braces first), mirroring [`scan_obj_method_body`].
fn scan_my_method_body(ctx: MyMethodScan<'_>, body_span: tcl_lexer::Span, sink: &mut SpanSink<'_>) {
    if body_span.is_empty() {
        return;
    }
    let (start, end) = strip_outer_braces(ctx.source, body_span);
    if start >= end {
        return;
    }
    scan_my_method_region(ctx, start, end, 0, sink);
}

/// Segment `source[start..end]` and record the argv[1] span of every
/// `my <method>` invocation whose method name is `ctx.method`, recursing into
/// command-substitution (`[...]`) args **and** every same-frame
/// (`Plain`-`BodyKind`) control-flow / `eval` body argument
/// ([`nested_dispatch_regions`]) so a dispatch nested inside `return [my …]`,
/// an `if` / `while` / `foreach` / `switch` / `try` / `catch` body, or any
/// combination of the two, is found too. This is the same
/// recursion [`scan_obj_method_region`] performs, keeping intra-class `my`
/// dispatch and external `$obj` dispatch at parity.  The declaration span
/// (`ctx.skip`) and already-seen spans are elided.  `depth` guards against
/// runaway recursion on pathological input — see [`MAX_DISPATCH_SCAN_DEPTH`].
///
/// A bare head equal to the method name is *not* a call (a `TclOO` method is
/// not a command in the body's namespace; `<method> …` without `my`/an object
/// errors "invalid command name"), so only `my`-headed sites match.
fn scan_my_method_region(
    ctx: MyMethodScan<'_>,
    start: usize,
    end: usize,
    depth: u32,
    sink: &mut SpanSink<'_>,
) {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    let source = ctx.source;
    if start >= end || end > source.len() || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return;
    }
    let region = &source[start..end];
    let commands = segment_commands_with_offset_and_config(
        region,
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    );
    for cmd in &commands {
        if !ctx.callbacks_only {
            for head_idx in self_dispatch_head_indices(ctx, cmd) {
                if let Some(span) = self_dispatch_method_span(ctx, cmd, head_idx) {
                    let key = (span.start(), span.end());
                    if sink.seen.insert(key) {
                        sink.out.push(span);
                    }
                }
            }
        }
        for span in list_built_self_reference_spans(ctx, cmd) {
            let key = (span.start(), span.end());
            if sink.seen.insert(key) {
                sink.out.push(span);
            }
        }
        for (inner_start, inner_end) in nested_dispatch_regions_with_identities(
            source,
            ctx.dialect,
            ctx.registry,
            ctx.identities,
            cmd,
        ) {
            scan_my_method_region(ctx, inner_start, inner_end, depth + 1, sink);
        }
    }
}

/// Argv indices that may hold a self-dispatch head in `cmd`: the command
/// head itself, plus the command-prefix word of a command that invokes it
/// with the remaining words as arguments (`tailcall my m …`,
/// [`tcl_registry::Traits::INVOKES_TRAILING_WORDS`]).
fn self_dispatch_head_indices(
    ctx: MyMethodScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<usize> {
    let mut out = vec![0];
    let (Some(head), Some(written)) = (cmd.argv.first(), cmd.texts.first()) else {
        return out;
    };
    let resolved = ctx
        .identities
        .head_words(written, head.span.start())
        .resolved;
    if !ctx.registry.get(resolved).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::INVOKES_TRAILING_WORDS)
    }) {
        return out;
    }
    let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
    out.extend(
        ctx.registry
            .command_prefixes(resolved, &args)
            .into_iter()
            .map(|(idx, _)| idx + 1)
            .filter(|&h| positions_are_literal_through(cmd, h + 1)),
    );
    out
}

/// The method-name span of a self dispatch whose head is argv word
/// `head_idx` (`my m`, `[self] m`), when that method is `ctx.method`.
fn self_dispatch_method_span(
    ctx: MyMethodScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
    head_idx: usize,
) -> Option<tcl_lexer::Span> {
    let source = ctx.source;
    let head = cmd.argv.get(head_idx)?;
    let name_tok = cmd.argv.get(head_idx + 1)?;
    let h_start = head.span.start() as usize;
    let h_end = head.span.end() as usize;
    // Registry query, not a `== "my"` literal: the self-dispatch keyword is
    // spec data. `[self]`/`[self object]` reaches the same target through a
    // different registry query — a bracketed command substitution, checked
    // against `cmd.texts`, not a source slice: a `Cmd`-kind token's span
    // excludes its closing `]` (`tcl_lexer`'s convention), so the raw slice
    // would hand `is_self_receiver_call` an unparseable `"[self"`.
    let head_is_self_dispatch = h_start < source.len()
        && h_end <= source.len()
        && (crate::definition::method_dispatch_keyword_in(ctx.dialect, &source[h_start..h_end])
            == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
            || cmd.texts.get(head_idx).is_some_and(|t| {
                crate::definition::is_self_receiver_call(
                    t,
                    tcl_lexer::LexerConfig::for_profile(Some(ctx.dialect)),
                )
            }));
    if !head_is_self_dispatch {
        return None;
    }
    let n_start = name_tok.span.start() as usize;
    let n_end = name_tok.span.end() as usize;
    (n_start < source.len()
        && n_end <= source.len()
        && &source[n_start..n_end] == ctx.method
        && Some(name_tok.span) != ctx.skip)
        .then_some(name_tok.span)
}

/// Matching method words captured into this command's executable callback.
///
/// A command-prefix builder can be wrapped by another registry-declared
/// prefix wrapper, so this recognises both direct `[list [self] METHOD]` /
/// `[list my METHOD]` forms and values such as `[namespace code [list my
/// METHOD]]`.  The traversal is trait-driven: it follows only
/// `BUILDS_COMMAND_PREFIX` and `WRAPS_COMMAND_PREFIX`, never a command name.
///
/// The enclosing resolved registry spec must mark the argument as either a
/// complete executable [`tcl_registry::ArgRole::Body`] or a first-class
/// [`tcl_registry::ArgRole::CommandPrefix`], and the inner resolved spec must carry
/// `BUILDS_COMMAND_PREFIX`; neither a callback consumer nor its builder is
/// named here. Inert data such as `set x [list [self] METHOD]` therefore
/// remains data.
fn list_built_self_reference_spans(
    ctx: MyMethodScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<tcl_lexer::Span> {
    callback_targets_from_command(ctx, cmd)
        .into_iter()
        .filter_map(|target| match target {
            PrefixTargetAtSpan {
                kind: tcl_registry::CommandPrefixTarget::CurrentObjectInternalMethod,
                span,
            } if source_span_text(ctx.source, span) == ctx.method => Some(span),
            PrefixTargetAtSpan {
                kind: tcl_registry::CommandPrefixTarget::CurrentObjectExternalMethod,
                span,
            } if ctx.external_callback_allowed
                && source_span_text(ctx.source, span) == ctx.method =>
            {
                Some(span)
            }
            PrefixTargetAtSpan { .. } => None,
        })
        .collect()
}

/// Resolve registry-declared callback argument positions and extract their
/// typed static prefix target, plus the method a self-method prefix builder
/// (`callback m`, `mymethod m`) names itself.  This is intentionally
/// independent of a particular method name so cursor navigation and call
/// hierarchy can use the exact same source classification as
/// references/rename/code-lens.
fn callback_targets_from_command(
    ctx: MyMethodScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<PrefixTargetAtSpan> {
    use tcl_lexer::TokenType;
    use tcl_registry::ArgRole;

    let (Some(head), Some(written_name)) = (cmd.argv.first(), cmd.texts.first()) else {
        return Vec::new();
    };
    let resolved = ctx
        .identities
        .head_words(written_name, head.span.start())
        .resolved;
    let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
    let mut out = Vec::new();
    // `callback m` / `mymethod m` build a prefix that can only invoke `m` on
    // the current object, so the builder names the method wherever its value
    // goes — a callback slot, a variable, a `return` (#2589). Unlike
    // `[list [self] m]`, its words are never inert data. The registry decides
    // whether the builder exists in this dialect.
    if positions_are_literal_through(cmd, 2)
        && ctx
            .registry
            .resolve_invocation(
                resolved,
                &args,
                Some(crate::document_context_for_profile(ctx.dialect).authoring_query()),
            )
            .is_some_and(|invocation| {
                invocation
                    .semantics
                    .traits
                    .contains(tcl_registry::Traits::BUILDS_SELF_METHOD_PREFIX)
            })
    {
        out.extend(self_method_prefix_target(cmd));
    }
    let mut callback_indices = ctx
        .registry
        .arg_indices_for_role(resolved, &args, ArgRole::Body);
    callback_indices.extend(ctx.registry.arg_indices_for_role(
        resolved,
        &args,
        ArgRole::CommandPrefix,
    ));
    callback_indices.sort_unstable();
    callback_indices.dedup();
    for idx in callback_indices {
        let Some(&body_tok) = cmd.argv.get(idx + 1) else {
            continue;
        };
        // `{*}` splices the word's value into the argument list, so the
        // registry's role indices no longer describe where anything landed:
        // `lsort -command {*}[list [self] compare] $items` runs the *object
        // command* as the comparator and passes `compare` as a separate
        // argument. Reading the word as if it were the callback slot invents a
        // reference to `compare` — and Rename would rewrite it. The compiler's
        // own prefix scan gates on this
        // (`signature_scan::command_prefix`); this scan had not.
        if !positions_are_literal_through(cmd, idx + 1) {
            continue;
        }
        if body_tok.kind == TokenType::Var && cmd.single_token_word.get(idx + 1) == Some(&true) {
            // A stored callback is accepted only when exactly one static
            // assignment to this local spelling precedes the use.  The
            // assignment table was built from registry VarWrite facts, so
            // this remains independent of command names and rejects every
            // ambiguous/reassigned form conservatively.
            let variable = source_span_text(ctx.source, body_tok.span);
            let variable = variable.strip_prefix('$').unwrap_or(variable);
            let variable = variable
                .strip_prefix('{')
                .and_then(|name| name.strip_suffix('}'))
                .unwrap_or(variable);
            let matches: Vec<_> = ctx
                .stored_callbacks
                .iter()
                .filter(|stored| {
                    stored.variable == variable && stored.assignment_end < cmd.span.start()
                })
                .collect();
            if matches.len() == 1 {
                out.push(matches[0].target);
            }
            continue;
        }
        // A compound outer word changes the command prefix after the list
        // substitution has run: `[list [self] tick]Suffix` invokes
        // `tickSuffix`, not `tick`.  Only a sole substitution is an exact,
        // safely renameable representation of the built command.
        if body_tok.kind != TokenType::Cmd || cmd.single_token_word.get(idx + 1) != Some(&true) {
            continue;
        }
        out.extend(command_prefix_targets_from_word(ctx, &body_tok, 0));
    }
    out
}

/// Whether every word of `cmd` up to and including `upto` is written out
/// rather than `{*}`-expanded.
///
/// A consumer that reads word *N* is relying on the registry's role indices,
/// and those describe words. `{*}` splices a value's elements into the
/// argument list, so one expansion at or before *N* makes every later index
/// unreliable — not just the expanded word itself. Checking the whole prefix
/// is what makes `[namespace code {*}[list my tick]]` abstain: the expansion
/// is at the wrapper's body position, and after it `namespace code` has two
/// arguments and errors rather than dispatching anything.
///
/// `expand_word` is `None` for the overwhelming majority of commands — no word
/// uses expansion — and a per-word flag list otherwise.
fn positions_are_literal_through(
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
    upto: usize,
) -> bool {
    cmd.expand_word
        .as_ref()
        .is_none_or(|flags| flags.iter().take(upto + 1).all(|expanded| !expanded))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PrefixTargetAtSpan {
    kind: tcl_registry::CommandPrefixTarget,
    span: tcl_lexer::Span,
}

/// `callback m` / `mymethod m`: the literal word after the builder names a
/// method of the current object.
fn self_method_prefix_target(
    builder: &tcl_compiler::segmenter::SegmentedCommand,
) -> Option<PrefixTargetAtSpan> {
    builder
        .argv
        .get(1)
        .filter(|tok| {
            tok.kind == tcl_lexer::TokenType::Esc
                && !tok.in_quote
                && builder.single_token_word.get(1) == Some(&true)
        })
        .map(|tok| PrefixTargetAtSpan {
            kind: tcl_registry::CommandPrefixTarget::CurrentObjectInternalMethod,
            span: tok.span,
        })
}

/// Extract static method words from one sole command substitution used as a
/// callback value.  The recursion deliberately requires each hop to be a
/// single substitution, so concatenated and dynamically-built values abstain.
fn command_prefix_targets_from_word(
    ctx: MyMethodScan<'_>,
    word_tok: &tcl_lexer::Token,
    depth: u32,
) -> Vec<PrefixTargetAtSpan> {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    use tcl_lexer::TokenType;
    use tcl_registry::{ArgRole, Traits};

    if MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) || word_tok.kind != TokenType::Cmd {
        return Vec::new();
    }
    let regions = cmd_substitution_regions(ctx.source, ctx.dialect, *word_tok);
    let [(inner_start, inner_end)] = regions.as_slice() else {
        return Vec::new();
    };
    let built = segment_commands_with_offset_and_config(
        &ctx.source[*inner_start..*inner_end],
        u32::try_from(*inner_start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    );
    let [builder] = built.as_slice() else {
        return Vec::new();
    };
    let (Some(builder_head), Some(builder_written)) = (builder.argv.first(), builder.texts.first())
    else {
        return Vec::new();
    };
    let builder_resolved = ctx
        .identities
        .head_words(builder_written, builder_head.span.start())
        .resolved;
    let args: Vec<&str> = builder.texts.iter().skip(1).map(String::as_str).collect();
    let Some(invocation) = ctx.registry.resolve_invocation(
        builder_resolved,
        &args,
        Some(crate::document_context_for_profile(ctx.dialect).authoring_query()),
    ) else {
        return Vec::new();
    };
    let traits = invocation.semantics.traits;

    // The built prefix's own words are read by position too, so an expansion
    // inside it is as disqualifying as one at the consumer's callback slot.
    if !positions_are_literal_through(builder, 2) {
        return Vec::new();
    }
    if traits.contains(Traits::BUILDS_SELF_METHOD_PREFIX) {
        return self_method_prefix_target(builder).into_iter().collect();
    }
    if traits.contains(Traits::BUILDS_COMMAND_PREFIX) {
        if let (Some(receiver), Some(&method_tok)) = (builder.texts.get(1), builder.argv.get(2))
            && method_tok.kind == TokenType::Esc
            && !method_tok.in_quote
            && builder.single_token_word.get(1) == Some(&true)
            && builder.single_token_word.get(2) == Some(&true)
        {
            if exact_self_receiver_call(ctx, receiver) {
                return vec![PrefixTargetAtSpan {
                    kind: tcl_registry::CommandPrefixTarget::CurrentObjectExternalMethod,
                    span: method_tok.span,
                }];
            }
            if crate::definition::method_dispatch_keyword_in(ctx.dialect, receiver)
                == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
            {
                return vec![PrefixTargetAtSpan {
                    kind: tcl_registry::CommandPrefixTarget::CurrentObjectInternalMethod,
                    span: method_tok.span,
                }];
            }
        }
        let Some(&head_tok) = builder.argv.get(1) else {
            return Vec::new();
        };
        return (builder.single_token_word.get(1) == Some(&true)
            && head_tok.kind == TokenType::Esc
            && !head_tok.in_quote)
            .then_some(PrefixTargetAtSpan {
                kind: tcl_registry::CommandPrefixTarget::DirectCommandHead,
                span: head_tok.span,
            })
            .into_iter()
            .collect();
    }

    if !traits.contains(Traits::WRAPS_COMMAND_PREFIX) {
        return Vec::new();
    }
    ctx.registry
        .arg_indices_for_role(builder_resolved, &args, ArgRole::Body)
        .into_iter()
        .flat_map(|idx| {
            let Some(&body) = builder.argv.get(idx + 1) else {
                return Vec::new();
            };
            if builder.single_token_word.get(idx + 1) == Some(&true)
                && positions_are_literal_through(builder, idx + 1)
            {
                command_prefix_targets_from_word(ctx, &body, depth + 1)
            } else {
                Vec::new()
            }
        })
        .collect()
}

pub(crate) fn source_span_text(source: &str, span: tcl_lexer::Span) -> &str {
    let start = span.start() as usize;
    let end = span.end() as usize;
    source.get(start..end).unwrap_or_default()
}

/// Classify the deferred callback target exactly under `cursor_offset` in one
/// method body.  This reuses the same registry-role and prefix-result walker
/// as the reference scan, then descends only through registry-declared nested
/// executable regions.
fn command_prefix_target_at_cursor(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    body: tcl_lexer::Span,
    cursor_offset: u32,
) -> Option<PrefixTargetAtSpan> {
    let registry = crate::registry_for_dialect_profile(dialect);
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    let base_ctx = MyMethodScan {
        source,
        dialect,
        registry,
        identities: &identities,
        method: "",
        skip: None,
        external_callback_allowed: true,
        callbacks_only: true,
        stored_callbacks: &[],
    };
    let (start, end) = strip_outer_braces(source, body);
    let stored = stored_callback_targets(base_ctx, body);
    let ctx = MyMethodScan {
        stored_callbacks: &stored,
        ..base_ctx
    };
    if let Some(target) = stored.iter().find(|stored| {
        span_contains_offset(stored.target.span, cursor_offset)
            && stored_callback_is_consumed(ctx, start, end, stored.target, 0)
    }) {
        return Some(target.target);
    }
    command_prefix_target_in_region(ctx, start, end, 0, cursor_offset)
}

fn stored_callback_is_consumed(
    ctx: MyMethodScan<'_>,
    start: usize,
    end: usize,
    target: PrefixTargetAtSpan,
    depth: u32,
) -> bool {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    if start >= end || end > ctx.source.len() || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return false;
    }
    let commands = segment_commands_with_offset_and_config(
        &ctx.source[start..end],
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    );
    commands.iter().any(|cmd| {
        callback_targets_from_command(ctx, cmd)
            .into_iter()
            .any(|candidate| candidate == target)
            || nested_dispatch_regions_with_identities(
                ctx.source,
                ctx.dialect,
                ctx.registry,
                ctx.identities,
                cmd,
            )
            .into_iter()
            .any(|(nested_start, nested_end)| {
                stored_callback_is_consumed(ctx, nested_start, nested_end, target, depth + 1)
            })
    })
}

fn command_prefix_target_in_region(
    ctx: MyMethodScan<'_>,
    start: usize,
    end: usize,
    depth: u32,
    cursor_offset: u32,
) -> Option<PrefixTargetAtSpan> {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;

    if start >= end || end > ctx.source.len() || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return None;
    }
    let commands = segment_commands_with_offset_and_config(
        &ctx.source[start..end],
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    );
    for cmd in &commands {
        for target in callback_targets_from_command(ctx, cmd) {
            let span = target.span;
            if span_contains_offset(span, cursor_offset) {
                return Some(target);
            }
        }
        for (inner_start, inner_end) in nested_dispatch_regions_with_identities(
            ctx.source,
            ctx.dialect,
            ctx.registry,
            ctx.identities,
            cmd,
        ) {
            if let Some(target) = command_prefix_target_in_region(
                ctx,
                inner_start,
                inner_end,
                depth + 1,
                cursor_offset,
            ) {
                return Some(target);
            }
        }
    }
    None
}

/// Whether a command-substitution word is exactly the registry-declared
/// current `TclOO` receiver form valid on a method frame's command path.
fn exact_self_receiver_call(ctx: MyMethodScan<'_>, receiver: &str) -> bool {
    let Some((written, args)) = tcl_compiler::value_shapes::parse_command_substitution_with_config(
        receiver,
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    ) else {
        return false;
    };
    // A rooted spelling bypasses a method frame's command path. Reject it
    // when its resolved registry spec exists only through that method
    // context; a genuinely qualified helper has its own unscoped spec and is
    // accepted. Command identity stays wholly registry-owned.
    if written.starts_with("::") && ctx.registry.resolves_only_in_method_context(&written) {
        return false;
    }
    // TclOO installs `::oo::Helpers` on a method frame's command path, ahead
    // of global fallback. A global `proc self` therefore does not shadow the
    // helper. The receiver form is nevertheless exact: `self` takes no word,
    // while `self object` takes exactly that one declared selector.
    match args.as_slice() {
        [] => ctx.registry.is_self_receiver_call(&written, None),
        [arg] => ctx.registry.is_self_receiver_call(&written, Some(arg)),
        _ => false,
    }
}

/// Re-segment a member `body` and return the head-token span of every
/// `next` / `nextto` command, paired with `nextto`'s target-class argument as
/// written (`None` for plain `next`, which takes no argument, or for a
/// malformed `nextto` with no argument token). Recurses into `[...]`
/// substitutions and same-frame control-flow / `eval` bodies via
/// [`nested_dispatch_regions`]. Feeds the next-chain resolvers
/// ([`method_next_dispatch_spans`], [`constructor_next_chain_references`] /
/// [`destructor_next_chain_references`]), which must know *which* class a `nextto` names to decide whether it
/// chains to the class under a given lens.
fn scan_next_dispatch_sites_with_target(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    body: tcl_lexer::Span,
) -> Vec<(tcl_lexer::Span, Option<String>)> {
    let registry = crate::registry_for_dialect_profile(dialect);
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    let ctx = NextDispatchScan {
        source,
        dialect,
        registry,
        identities: &identities,
    };
    let mut out = Vec::new();
    if body.is_empty() {
        return out;
    }
    let (start, end) = strip_outer_braces(source, body);
    if start < end {
        scan_next_dispatch_region_with_target(ctx, start, end, 0, &mut out);
    }
    out
}

/// Segment `source[start..end]` and append the head-token span (plus
/// `nextto`'s target argument, when present) of every `next` / `nextto`
/// command, recursing per [`nested_dispatch_regions`]. `depth` guards
/// against runaway recursion — see [`MAX_DISPATCH_SCAN_DEPTH`].
#[derive(Clone, Copy)]
struct NextDispatchScan<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &'a tcl_registry::CommandRegistry,
    identities: &'a tcl_compiler::realm::CommandBindingRealm,
}

fn scan_next_dispatch_region_with_target(
    ctx: NextDispatchScan<'_>,
    start: usize,
    end: usize,
    depth: u32,
    out: &mut Vec<(tcl_lexer::Span, Option<String>)>,
) {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    let NextDispatchScan {
        source,
        dialect,
        registry,
        identities,
    } = ctx;
    if start >= end || end > source.len() || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return;
    }
    let body_text = &source[start..end];
    let commands = segment_commands_with_offset_and_config(
        body_text,
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    );
    for cmd in &commands {
        if let Some(head) = cmd.argv.first() {
            let (h_start, h_end) = (head.span.start() as usize, head.span.end() as usize);
            if h_end <= source.len() && h_start < h_end {
                let h = &source[h_start..h_end];
                // The next-chain keywords come from the registry
                // (`TCLOO_NEXT_CHAIN`), not a name list.
                if crate::definition::method_dispatch_keyword_in(dialect, h)
                    == Some(tcl_registry::MethodDispatchKind::NextChain)
                {
                    // `texts` is the segmenter's already-*decoded* per-word
                    // reconstruction — unlike `argv`'s token span (which
                    // covers a braced/quoted word's raw delimiters per this
                    // codebase's body-span convention, e.g. `{Grandparent`
                    // for `nextto {Grandparent}`, dropping only the closer),
                    // `texts[1]` is plain `"Grandparent"` regardless of
                    // whether the target was written bare, braced, or
                    // quoted. Slicing the raw span instead left a literal
                    // `{`/`"` in the target text, which
                    // `canonicalise_class_name` could never resolve to a
                    // real class.
                    // Only the spelling that declares an `ArgRole::Name` at
                    // argument 0 names an explicit resume-from class —
                    // `nextto`'s structural marker, per `TCLOO_NEXT_CHAIN`'s
                    // own doc. `next` declares none, so it captures no target.
                    let names_target = crate::definition::next_chain_names_a_target_in(dialect, h);
                    let target = names_target.then(|| cmd.texts.get(1).cloned()).flatten();
                    out.push((head.span, target));
                }
            }
        }
        for (inner_start, inner_end) in
            nested_dispatch_regions_with_identities(source, dialect, registry, identities, cmd)
        {
            scan_next_dispatch_region_with_target(ctx, inner_start, inner_end, depth + 1, out);
        }
    }
}

/// What a **subclass-only** document cannot derive from its own tables, and
/// so must be handed by the workspace tier that can — the two facts
/// [`inherited_method_call_sites`] needs about a class it holds the
/// `ClassDef` for but whose method's *definer* may live in a document it
/// never mentions.
#[derive(Clone, Copy, Debug)]
pub struct InheritedReceiverFacts<'a> {
    /// The workspace-wide class names that are valid bare-dispatch heads for
    /// `method` when it is a `classmethod`.  A pure inheritor never declares a
    /// copy of `method`, so its own `class_methods` map never lists it.  See
    /// [`obj_method_call_sites`]'s identical parameter for the pure-consumer
    /// case this mirrors.
    pub extra_classmethod_cmd_names: &'a [String],
    /// Whether this receiver can dispatch `method` **externally**, so a
    /// captured `[self]` object command in its bodies really reaches the
    /// declaration.  A subclass-only document cannot decide that
    /// alone: its own `export` / `unexport` stub is local, but the provider's
    /// declared visibility is next door.  A `my` capture needs no such
    /// permission and is collected either way.
    pub external_callback_allowed: bool,
}

/// Call sites of an **inherited** `method` inside `class_q`, a class that
/// does *not* declare `method` itself but inherits it (its MRO resolves
/// `method` to an ancestor).  Returns the intra-class `my method` sites in
/// `class_q`'s own bodies plus the external `$obj method` sites for its
/// instances — no declaration span (there is none in this class).
///
/// This is the same-document scan a purely-inheriting subclass needs when it
/// lives in a *different* file from the method's definer: the cross-file
/// rename opens the subclass's document and collects these sites so an
/// inherited-method rename doesn't leave them pointing at the old name.
///
/// `extra_classmethod_cmd_names` carries the caller's workspace-wide
/// knowledge of which class names are valid bare-dispatch heads for `method`
/// when it is a `classmethod` — this document has `class_q`'s own `ClassDef`
/// (it *is* declared here), but not necessarily the *definer's* (a pure
/// inheritor never declares a copy of `method`, so `class_q`'s own
/// `class_methods` map never lists it, and the definer may live in a document
/// this one never mentions).  See
/// [`obj_method_call_sites`]'s identical parameter for the pure-consumer
/// case this mirrors.
#[must_use]
pub(crate) fn inherited_method_call_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
    workspace: InheritedReceiverFacts<'_>,
) -> Vec<tcl_lexer::Span> {
    let InheritedReceiverFacts {
        extra_classmethod_cmd_names,
        external_callback_allowed,
    } = workspace;
    let Some(class_def) = analysis.all_classes.get(class_q) else {
        return Vec::new();
    };
    // Scoped to the same table `is_classmethod` selects (see
    // `collect_member_bodies_scoped`) — `class_q` here is the pure
    // inheritor itself, so its own classmethod bodies may still contain a
    // `my <method>` call reaching the inherited classmethod.
    let bodies = collect_member_bodies_scoped(class_def, is_classmethod);
    let mut spans = scan_method_sites(
        source,
        dialect,
        &bodies,
        method,
        None,
        external_callback_allowed,
    );
    spans.extend(find_obj_method_call_sites_with_extra_cmd_names(
        source,
        dialect,
        analysis,
        class_q,
        method,
        is_classmethod,
        extra_classmethod_cmd_names,
    ));
    spans
}

/// Find a class member's declaration span plus every call
/// site inside any sibling method body.  Returns
/// `Some((decl_span, call_spans))` when the cursor sits
/// inside a class body and `word` matches one of that
/// class's members.
fn find_class_member_references(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    word: &str,
    analysis: &AnalysisResult,
    cursor_offset: u32,
) -> Option<(tcl_lexer::Span, Vec<tcl_lexer::Span>)> {
    let class_def = analysis
        .all_classes
        .get(crate::definition::enclosing_class_at(
            analysis,
            cursor_offset,
        )?)?;
    // Methods, classmethods, and properties are independent tables; a
    // name shared by more than one (rare, but real — `TclOO` never
    // merges them) disambiguates by which declaration's own span the
    // cursor sits on rather than a fixed priority — see
    // `resolve_member_span`.
    let (kind, member_span) = resolve_member_span(class_def, word, cursor_offset)?;
    if matches!(kind, MemberSel::Method | MemberSel::ClassMethod) {
        let is_classmethod = kind == MemberSel::ClassMethod;
        // Methods / classmethods: defer to the shared resolver — the *same*
        // one the code lens counts with — so the peek and the lens can never
        // drift.  It covers intra-class `my method` dispatch, external
        // `$obj method` / bare `objcmd method` sites, and the call sites of
        // any subclass that inherits (does not override) this definition
        // (which the class-local scan below would miss).
        return declaration_references(
            source,
            dialect,
            analysis,
            &class_def.qualified_name,
            word,
            is_classmethod,
        );
    }
    // A property's own name is not a command, so only its declaration and its
    // `-name` options refer to it (`member_sites::property_at`).
    let _ = member_span;
    None
}

/// Find every external `$v method` / `[$v method]` call site
/// in the document where `v` is an instance variable whose
/// class qualified-name is `class_q` (per
/// `analysis.instance_classes`), plus — when `method` is a
/// `classmethod` — every bare `ClassName method` dispatch on the
/// defining class's own command (and any inheriting subclass's own
/// command).  Returns the spans of the method-name tokens.
///
/// Scans three region kinds — the top-level command stream,
/// each user proc body, and each class method body — and
/// recurses into command-substitution (`[...]`) args at every
/// level.  This covers the common call forms (`$d bark`,
/// `puts [$d bark]`, calls inside procs / methods).  Method
/// names embedded in quoted / word tokens
/// (`"prefix[$d bark]"`) are not descended — a rare form.
pub(crate) fn find_obj_method_call_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Vec<tcl_lexer::Span> {
    find_obj_method_call_sites_with_extra_cmd_names(
        source,
        dialect,
        analysis,
        class_q,
        method,
        is_classmethod,
        &[],
    )
}

use crate::definition::is_itcl_class;

/// Every call site in this document that dispatches `class_q`'s [incr Tcl]
/// class-scoped `proc` named `member` — the single `::`-qualified
/// `Factory::make` shape, which is a *different call shape entirely* from
/// the two-word `Factory make` dispatch `classmethod` / `typemethod` use.
///
/// Each returned span covers only the call's final `::`-segment (the `make`
/// of `Factory::make`), so a rename rewrites the member name and leaves the
/// as-written qualifier alone — `Factory::make` → `Factory::produce`.
///
/// Sites come from `analysis.command_invocations` rather than a text scan:
/// an itcl class proc really is an ordinary command, so the analyser has
/// already indexed every call to it, including those nested inside `[...]`
/// substitutions and control-flow bodies.  Each candidate is then resolved
/// with [`crate::definition::itcl_class_proc_target`], which applies Tcl's
/// own current-namespace-then-global rule to the call's *lexical* namespace
/// — so `Factory::make` written inside `namespace eval ::app` reaches
/// `::app::Factory`, and the same text written at the top level (where only
/// `::app::Factory` exists) reaches nothing at all.
fn itcl_class_proc_call_sites(
    analysis: &AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    class_q: &str,
    member: &str,
) -> Vec<tcl_lexer::Span> {
    analysis
        .command_invocations
        .iter()
        .filter_map(|inv| {
            let namespace = crate::definition::namespace_context_at(
                &analysis.global_scope,
                inv.range.start(),
                &analysis.namespace_overrides,
            );
            let (target_class, target_member) = crate::definition::itcl_class_proc_target(
                analysis, dialect, &namespace, &inv.name,
            )?;
            if target_class != class_q || target_member != member {
                return None;
            }
            let tail = tcl_syntax::naming::written_command_tail(inv.name.as_bytes());
            let tail_len = u32::try_from(tail.len()).ok()?;
            Some(tcl_lexer::Span::new(
                inv.range.end().saturating_sub(tail_len),
                inv.range.end(),
            ))
        })
        .collect()
}
/// The receiver sets a dispatch scan for `method` on `class_q` must match:
/// the `$v method` variables, and the bare-word command receivers.
///
/// `target` is `(class_q, method, is_classmethod)`, bundled to keep the
/// parameter count inside the lint budget; `is_classmethod` is the caller's
/// already-resolved fact about which of a possibly-same-named
/// `method` / `classmethod` pair is meant, never re-derived here.
fn dispatch_receivers<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    target: (&str, &str, bool),
    extra_cmd_names: &[String],
) -> (FxHashSet<&'a str>, CommandReceivers) {
    let (class_q, method, is_classmethod) = target;
    let hierarchy = analysis.class_hierarchy();
    // A classmethod dispatches on the class's own command, never an
    // instance — instance-receiver matching only ever applies to a `method`.
    // Variables whose `$obj method` dispatch resolves to `class_q`'s copy of
    // `method` — its own instances **plus** instances of any subclass that
    // *inherits* this definition (the subclass's MRO resolves `method` to
    // `class_q`).  An exact-class-equality filter dropped the inheriting-
    // subclass sites, silently leaving them pointing at the old name after an
    // inherited-method rename.  A subclass that *overrides* `method` resolves
    // to itself, so its instances are excluded here and rewritten under that
    // subclass's own family entry — each site is attributed to exactly one
    // family member (no double count).
    let var_set: FxHashSet<&str> = if is_classmethod {
        FxHashSet::default()
    } else {
        analysis
            .instance_classes
            .iter()
            .filter(|(_, c)| {
                c.as_str() == class_q || hierarchy.method_target(c, method) == Some(class_q)
            })
            .map(|(v, _)| v.as_str())
            .collect()
    };
    // Receivers that are also *object commands* — bound by `CLASS create NAME`
    // (so `NAME` is a command, dispatched bare as `NAME method`, not `$NAME
    // method`).  A `set v [CLASS new]` receiver is a *variable* only and never
    // enters this set, so a bare `v method` is (correctly) not matched.
    //
    // A name the analyser recorded a *namespace-qualified* binding for is
    // matched by resolving the written head against the call site's own
    // namespace.  The bare-name set below is kept only for names
    // with no such binding — the registry object-factories (Tk widget paths,
    // tcllib naming factories) and the external-package `create NAME` shape,
    // neither of which carries a creating user class to attribute a dispatch
    // to in the first place.
    let bound_tails: FxHashSet<&str> = analysis
        .instance_command_bindings
        .iter()
        .filter_map(|b| {
            std::str::from_utf8(tcl_syntax::naming::written_command_tail(
                b.qualified_name.as_bytes(),
            ))
            .ok()
        })
        .collect();
    let mut receivers = CommandReceivers {
        object_commands: var_set
            .iter()
            .copied()
            .filter(|name| {
                analysis.created_instance_commands.contains(*name) && !bound_tails.contains(*name)
            })
            .map(str::to_owned)
            .collect(),
        class_targets: FxHashSet::default(),
        class_tails: FxHashSet::default(),
        object_command_targets: FxHashSet::default(),
        object_command_tails: FxHashSet::default(),
        object_command_universe: analysis
            .instance_command_bindings
            .iter()
            .map(|b| b.qualified_name.clone())
            .collect(),
        import_aliases: explicit_import_aliases(analysis),
        constructed_classes: FxHashSet::default(),
    };
    // A `classmethod` never dispatches on an instance, so object commands and
    // constructed instances are only receivers for a plain `method` — the
    // same rule that leaves `var_set` empty above.
    if !is_classmethod {
        for binding in &analysis.instance_command_bindings {
            if binding.class_q == class_q
                || hierarchy.method_target(&binding.class_q, method) == Some(class_q)
            {
                receivers.add_object_command_target(&binding.qualified_name);
            }
        }
        if follows_a_substitution(source, method) {
            // `class_q` itself even when this document records no `ClassDef`
            // for it: the consumer pass scans a document that only *uses* a
            // family class, which the server proved exists in the workspace.
            receivers.constructed_classes = std::iter::once(class_q)
                .chain(
                    analysis
                        .all_classes
                        .keys()
                        .map(String::as_str)
                        .filter(|c| hierarchy.method_target(c, method) == Some(class_q)),
                )
                .map(str::to_owned)
                .collect();
        }
    }
    // A `classmethod` dispatches on the *class's own* command (`Factory
    // make`) — never on an instance: TclOO's `classmethod` sugar puts the
    // method on the class object's own class, which no instance's MRO
    // reaches.  When the caller says `method` is a classmethod, and
    // `class_q`'s definer family actually uses this two-word dispatch shape,
    // fold in the defining class's fully qualified name plus that of any
    // subclass that inherits (does not override) it — the same inheritance
    // test as the instance `var_set` above, so a `Sub make` dispatch on an
    // inheriting subclass counts too.  Never runs for a plain `method` — even
    // one that shares a name with a `classmethod` on the same class — which
    // must never gain a phantom `ClassName method` match.
    //
    // Only the *qualified* name goes in: a written head is matched by
    // resolving it against the call site's own namespace
    // ([`CommandReceivers::class_head_matches`]), not by name-set membership,
    // so a bare `Factory` inside `namespace eval ::b` reaches `::b::Factory`
    // and never `::a::Factory`.
    //
    // The definer-family check matters because [incr Tcl]'s class-scoped
    // `proc` lands in this same `class_methods` bucket (so the declaration
    // side finds it) but dispatches as a single `::`-qualified identifier
    // (`Factory::make`) — a bare two-word `Factory make` in itcl source is
    // unrelated instance-creation syntax (`ClassName instanceName`), not a
    // call to this proc.  The dispatch shape is registry data
    // (`DefinerFamily`), not something to infer from the shared storage
    // bucket.
    //
    // Unlike `ooutil`'s `classmethod` keyword (which propagates to a
    // subclass's own bound command via its `Delegate`-mixin machinery —
    // confirmed against tclsh 9.0.4/8.6), a plain stock-`TclOO` `self
    // method` is visible ONLY on the exact class that declared it, so the
    // inheriting-subclass half of this loop is skipped for those
    // (`MethodDef::is_self_method`).
    if is_classmethod
        && let Some(cq_method) = analysis
            .all_classes
            .get(class_q)
            .filter(|cd| !is_itcl_class(cd, dialect))
            .and_then(|cd| cd.class_methods.get(method))
    {
        if let Some(cd) = analysis.all_classes.get(class_q) {
            receivers.add_class_target(&cd.qualified_name);
        }
        if !cq_method.is_self_method {
            for (other_q, other_cd) in &analysis.all_classes {
                if other_q.as_str() != class_q
                    && hierarchy.method_target(other_q, method) == Some(class_q)
                    && !is_itcl_class(other_cd, dialect)
                {
                    receivers.add_class_target(&other_cd.qualified_name);
                }
            }
        }
    }
    // The caller's workspace-wide classmethod knowledge, for a document where
    // the class itself isn't known locally.  Meaningless for a plain method.
    // Qualified names, so the same namespace-resolution rule applies to a
    // pure-consumer document as to one that declares the class.
    if is_classmethod {
        for name in extra_cmd_names {
            receivers.add_class_target(name);
        }
    }
    (var_set, receivers)
}

/// Whether `method` is written after a closing bracket anywhere in `source`
/// — the only place a constructor substitution receiver (`[C new] m`) can put
/// it.  A conservative text pre-filter, so a document with no such call keeps
/// the scan's early exit: any run of whitespace and backslashes counts as the
/// separator, which covers a backslash-newline continuation.
fn follows_a_substitution(source: &str, method: &str) -> bool {
    source.match_indices(method).any(|(at, _)| {
        source[..at]
            .trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '\\')
            .ends_with(']')
    })
}

/// The classes whose instances dispatch `class_q`'s copy of `method`, for the
/// object-type-lattice half of the `$v method` scan:
/// `class_q` itself plus every class that *inherits* (does not override) the
/// definition — the same inheritance rule as `dispatch_receivers`' `var_set`.
///
/// A `$v` site whose lattice binding (`by_scope`, resolved at the site's own
/// offset) is a **singleton** in this set is a call site of the method even
/// when the analyser's `instance_classes` walk never bound `v` — a handle
/// that flowed through an alias, a proc return, a proc/constructor parameter,
/// or a `$var method` return.  So is a `[call] method` site whose call returns
/// an instance of one of them.  Empty for a classmethod (never dispatched on
/// an instance) and when the document has no such object at all.
fn lattice_dispatch_family(
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> FxHashSet<String> {
    use tcl_compiler::object_types::ReturnedObject;
    let facts = &analysis.object_handle_facts;
    if is_classmethod {
        return FxHashSet::default();
    }
    let returned = facts.method_returns.values().flatten();
    // `[self]` and `[my new]` give an instance of whichever class was called.
    let any_class = returned
        .clone()
        .any(|object| !matches!(object, ReturnedObject::Instance(_)));
    let candidates: FxHashSet<&String> = facts
        .by_scope
        .values()
        .flatten()
        .chain(facts.returns_object.values())
        .chain(returned.filter_map(|object| match object {
            ReturnedObject::Instance(class) => Some(class),
            _ => None,
        }))
        .chain(
            any_class
                .then(|| analysis.all_classes.keys())
                .into_iter()
                .flatten(),
        )
        .collect();
    if candidates.is_empty() {
        return FxHashSet::default();
    }
    let hierarchy = analysis.class_hierarchy();
    candidates
        .into_iter()
        .filter(|class| {
            *class == class_q || hierarchy.method_target(class, method) == Some(class_q)
        })
        .cloned()
        .collect()
}

/// [`find_obj_method_call_sites`], plus `extra_cmd_names` — bare command
/// names to treat as valid classmethod-dispatch heads for `method`
/// regardless of what this document's own `analysis.all_classes` knows.
///
/// `is_classmethod` selects `method`'s dispatch shape explicitly rather than
/// inferring it from map membership: a class may legally define a `method`
/// and a `classmethod` of the *same name* (they occupy separate dispatch
/// tables — the instance's and the class object's own), so "does
/// `class_methods` contain this name" cannot answer "which one does the
/// caller mean" when both do.
///
/// A same-document call (`extra_cmd_names` empty) derives everything from
/// `analysis` directly.  The cross-file *pure-consumer* path
/// ([`obj_method_call_sites`]) cannot: a document that only calls `Factory
/// make` and never declares/extends `Factory` has no `::Factory` entry in
/// its own `all_classes` for the local classmethod check below to find, so
/// its caller supplies the workspace-wide answer here instead.
fn find_obj_method_call_sites_with_extra_cmd_names(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
    extra_cmd_names: &[String],
) -> Vec<tcl_lexer::Span> {
    obj_method_sites(
        source,
        dialect,
        analysis,
        (class_q, method, is_classmethod),
        extra_cmd_names,
        false,
        None,
    )
}

/// Only the object-receiver **callback** sites of
/// [`find_obj_method_call_sites`] (`[list $o m]`, `after 10 obj m`): the
/// cursor-side check for a word that no direct-dispatch resolver claims.
fn obj_method_callback_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Vec<tcl_lexer::Span> {
    obj_method_sites(
        source,
        dialect,
        analysis,
        (class_q, method, is_classmethod),
        &[],
        true,
        None,
    )
}

fn obj_method_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    target: (&str, &str, bool),
    extra_cmd_names: &[String],
    callbacks_only: bool,
    workspace: Option<crate::definition::WorkspaceCommands<'_>>,
) -> Vec<tcl_lexer::Span> {
    let (class_q, method, is_classmethod) = target;
    // [incr Tcl] class-scoped `proc`s land in the same `class_methods`
    // bucket as a `classmethod`, but dispatch as a single `::`-qualified
    // identifier (`Factory::make`) — a shape the two-word scanner below
    // cannot see, and whose two-word look-alike is unrelated
    // instance-creation syntax.  Collected first so every consumer of this
    // scanner (references, rename, the code lens, call hierarchy) gets itcl
    // edges from one place.
    let mut out: Vec<tcl_lexer::Span> = if is_classmethod
        && !callbacks_only
        && analysis
            .all_classes
            .get(class_q)
            .is_some_and(|cd| is_itcl_class(cd, dialect))
    {
        itcl_class_proc_call_sites(analysis, dialect, class_q, method)
    } else {
        Vec::new()
    };
    let (var_set, receivers) = dispatch_receivers(
        source,
        analysis,
        dialect,
        (class_q, method, is_classmethod),
        extra_cmd_names,
    );
    let lattice_family = lattice_dispatch_family(analysis, class_q, method, is_classmethod);
    if var_set.is_empty() && lattice_family.is_empty() && !receivers.has_any() {
        return out;
    }
    let mut seen: FxHashSet<(u32, u32)> = out.iter().map(|s| (s.start(), s.end())).collect();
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
        method,
        shifted_region: None,
        callback_dispatch_allowed: externally_exported(analysis, class_q, method, is_classmethod),
        callbacks_only,
        object_overrides: ObjectOverrides::Exclude,
        workspace,
    };

    let mut sink = SpanSink {
        out: &mut out,
        seen: &mut seen,
    };
    scan_document_regions(ctx, &mut sink);
    out
}

/// Run the object-method call-site scan over every region a dispatch can be
/// written in: the whole document, each proc body, each class member body
/// and each per-object (`oo::objdefine`) method body.
///
/// The top-level scan skips braced body arguments, so the bodies a command
/// defines are descended into explicitly.
fn scan_document_regions(ctx: ObjMethodScan<'_>, sink: &mut SpanSink<'_>) {
    scan_obj_method_region(ctx, 0, ctx.source.len(), 0, sink);
    for proc_def in ctx.analysis.all_procs.values() {
        scan_obj_method_body(ctx, proc_def.body_span, sink);
    }
    for class_def in ctx.analysis.all_classes.values() {
        for m in class_def
            .methods
            .values()
            .chain(class_def.class_methods.values())
            .chain(class_def.constructors.iter())
            .chain(class_def.destructor.iter())
        {
            scan_obj_method_body(ctx, m.body_span, sink);
        }
    }
    for record in ctx.analysis.object_methods.values().flatten() {
        scan_obj_method_body(ctx, record.def.body_span, sink);
    }
}

/// The bare-word command receivers a dispatch scan matches — the two kinds
/// are matched by *different* rules, because the analysis knows different
/// things about them.
///
/// * `class_targets` — the fully `::`-qualified names of the classes whose
///   own class command dispatches the method (`Factory make`).  A written
///   head is matched by **resolving** it against the call site's lexical
///   namespace with Tcl's own rule and comparing the winner against this
///   set, never by comparing the text.  So, with a class in `::a` and
///   another in `::b`, a bare `Factory make` written inside `namespace eval
///   ::b` reaches `::b::Factory` and is *not* attributed to `::a::Factory`
///   (pinned against tclsh 8.6.14 and 9.0.4, which answer
///   `b-made` there, `invalid command name "Factory"` where no candidate
///   exists, and the global class where only that exists).
///
/// * `object_command_targets` — the object commands bound by `CLASS create
///   NAME`, by the **qualified** name the creation site's namespace produced
///   (`AnalysisResult::instance_command_bindings`).  Matched by the same
///   namespace resolution as `class_targets`, so `::a::Factory create rex`
///   and `::b::Widget create rex` are two commands, not one name.
///
/// * `object_commands` — the residual bare-name set, for instance commands
///   with **no** qualified binding: those bound by a registry object factory
///   (a Tk widget path, a tcllib naming factory) or by an unresolved
///   external-package `create NAME`.  Neither records a creating user class,
///   so there is no class identity to mis-attribute; an exact text match is
///   all the data supports and all it needs to.
#[derive(Default)]
struct CommandReceivers {
    class_targets: FxHashSet<String>,
    /// The `::`-rooted **qualified** names of the object commands (`CLASS
    /// create NAME`) whose creating class dispatches the method — matched by
    /// resolving a written head against the call site's own namespace, the
    /// same rule `class_targets` uses.  Populated from
    /// [`tcl_compiler::analyser::AnalysisResult::instance_command_bindings`],
    /// which records the creation site's namespace: `::a::Factory create rex`
    /// binds `::a::rex` and
    /// `::b::Widget create rex` binds `::b::rex`, and a bare `rex make`
    /// reaches whichever of the two its own namespace resolves to — never
    /// both, as the bare-name set below could not help doing.
    object_command_targets: FxHashSet<String>,
    /// Simple (tail) names of every entry in `object_command_targets` — the
    /// same cheap pre-filter `class_tails` is for `class_targets`.
    object_command_tails: FxHashSet<String>,
    /// Every qualified object-command name the document binds, whatever class
    /// bound it — the `exists` universe for the resolution above, so a
    /// sibling namespace's same-named object command properly *shadows*
    /// rather than being invisible.
    object_command_universe: FxHashSet<String>,
    /// Simple (tail) names of every entry in `class_targets` — the cheap
    /// pre-filter that keeps the namespace resolution off every command head
    /// in the document.
    class_tails: FxHashSet<String>,
    object_commands: FxHashSet<String>,
    /// `namespace import`-created command aliases: the *imported* name in the
    /// importing namespace (`::b::Factory`) mapped to the source command
    /// (`::a::Factory`).  See [`explicit_import_aliases`].
    import_aliases: FxHashMap<String, String>,
    /// The classes whose fresh instance dispatches the method, for a
    /// constructor substitution receiver (`[C new] m`, `[C create x] m`):
    /// the same inheriting family as the `$v` variable set, matched against
    /// [`crate::definition::constructed_instance_class`] at each site.
    constructed_classes: FxHashSet<String>,
}

/// The command aliases an **explicit** (pattern-free) `namespace import`
/// creates, as `imported qualified name → source qualified name`.
///
/// `namespace import ::a::Factory` inside `::b` creates a real command
/// `::b::Factory` that dispatches `::a::Factory` — tclsh 9.0.4 (probe
/// `ns981.tcl`) confirms both halves: `Factory make` inside `::b` prints
/// `A-MADE`, and `info commands ::b::Factory` lists `::b::Factory`.  Without
/// these entries the bare-dispatch resolver's `exists` universe has no
/// candidate for the imported name at all, so the call site is invisible and
/// a rename leaves it stale.
///
/// **Wildcard imports are deliberately excluded.**  `namespace import ::a::*`
/// needs the export-gated import *snapshot* model (which commands existed in
/// `::a` at the moment the import ran, filtered by `namespace export`).
/// Half-building it here, by treating every exported command as
/// imported regardless of definition order, would invent aliases the runtime
/// never created.  A pattern containing any glob metacharacter is skipped.
pub(crate) fn explicit_import_aliases(analysis: &AnalysisResult) -> FxHashMap<String, String> {
    analysis
        .namespace_imports
        .iter()
        .filter(|import| !import.pattern.contains(['*', '?', '[']))
        .filter_map(|import| {
            let tail = std::str::from_utf8(tcl_syntax::naming::written_command_tail(
                import.pattern.as_bytes(),
            ))
            .ok()?;
            (!tail.is_empty()).then(|| {
                (
                    tcl_syntax::naming::qualify(&import.ns, tail),
                    tcl_syntax::naming::normalise_qualified_name(&import.pattern),
                )
            })
        })
        .collect()
}

impl CommandReceivers {
    /// Register a class whose own command dispatches the method, by its
    /// fully qualified name.
    fn add_class_target(&mut self, qualified_name: &str) {
        let tail = tcl_syntax::naming::written_command_tail(qualified_name.as_bytes());
        if let Ok(tail) = std::str::from_utf8(tail) {
            self.class_tails.insert(tail.to_owned());
        }
        self.class_targets.insert(qualified_name.to_owned());
    }

    fn has_any(&self) -> bool {
        !self.class_targets.is_empty()
            || !self.object_commands.is_empty()
            || !self.object_command_targets.is_empty()
            || !self.constructed_classes.is_empty()
    }

    /// Register an object command bound by `CLASS create NAME`, by the
    /// qualified name the creation site's namespace produced.
    fn add_object_command_target(&mut self, qualified_name: &str) {
        if let Ok(tail) = std::str::from_utf8(tcl_syntax::naming::written_command_tail(
            qualified_name.as_bytes(),
        )) {
            self.object_command_tails.insert(tail.to_owned());
        }
        self.object_command_targets
            .insert(qualified_name.to_owned());
    }

    /// Whether the bare head `raw`, written at byte offset `offset`, is one of
    /// the object commands in `object_command_targets` — resolved the way Tcl
    /// resolves it, from the namespace lexically in effect there.
    ///
    /// The `exists` universe is every object command the document binds plus
    /// its procs and classes, so a same-named object command in a nearer
    /// namespace shadows a farther one exactly as it would at runtime
    /// (`Factory create rex` in `::a` and `Widget create rex` in `::b`:
    /// tclsh 9.0.4 / 8.6.16 dispatch `rex make` inside `::a` to `::a::rex`
    /// and inside `::b` to `::b::rex`).
    fn object_command_head_matches(
        &self,
        analysis: &AnalysisResult,
        raw: &str,
        offset: u32,
    ) -> bool {
        if self.object_command_targets.is_empty() {
            return false;
        }
        let Ok(tail) =
            std::str::from_utf8(tcl_syntax::naming::written_command_tail(raw.as_bytes()))
        else {
            return false;
        };
        if !self.object_command_tails.contains(tail) {
            return false;
        }
        let namespace = crate::definition::namespace_context_at(
            &analysis.global_scope,
            offset,
            &analysis.namespace_overrides,
        );
        crate::definition::resolved_command_name(analysis, &namespace, raw, &|candidate| {
            self.object_command_universe.contains(candidate)
                || analysis.all_classes.contains_key(candidate)
                || analysis.all_procs.contains_key(candidate)
        })
        .is_some_and(|winner| self.object_command_targets.contains(&winner))
    }

    /// Whether the bare head `raw`, written at byte offset `offset`, is a
    /// class command in `class_targets` — resolved the way Tcl resolves it,
    /// from the namespace lexically in effect there.
    ///
    /// The `exists` universe is this document's procs and classes, the
    /// caller-supplied targets themselves, and every explicit
    /// `namespace import` alias: a pure-consumer document does not declare the
    /// class it calls, so without the targets no candidate would ever "exist"
    /// and every cross-file consumer site would be lost.  A same-named proc or
    /// class at a higher-priority candidate still shadows the target, exactly
    /// as it would at runtime.
    ///
    /// An imported name is a real command in the importing namespace, so it
    /// both *exists* as a candidate and, when it wins, resolves through to the
    /// source command for the class-identity test — otherwise
    /// `namespace import ::a::Factory; Factory make` inside `::b` matches
    /// nothing (the winning `::b::Factory` is not itself a class target).
    ///
    /// `workspace` says what the other files define, so `Kid make` inside
    /// `namespace eval other` is not `::Kid`'s when a file defines
    /// `::other::Kid`.
    fn class_head_matches(
        &self,
        analysis: &AnalysisResult,
        raw: &str,
        offset: u32,
        workspace: Option<crate::definition::WorkspaceCommands<'_>>,
        method: &str,
    ) -> bool {
        if self.class_targets.is_empty() {
            return false;
        }
        let Ok(tail) =
            std::str::from_utf8(tcl_syntax::naming::written_command_tail(raw.as_bytes()))
        else {
            return false;
        };
        if !self.class_tails.contains(tail) {
            return false;
        }
        let namespace = crate::definition::namespace_context_at(
            &analysis.global_scope,
            offset,
            &analysis.namespace_overrides,
        );
        crate::definition::resolved_command_name(analysis, &namespace, raw, &|candidate| {
            self.class_targets.contains(candidate)
                || analysis.all_classes.contains_key(candidate)
                || analysis.all_procs.contains_key(candidate)
                || self.import_aliases.contains_key(candidate)
                || workspace.is_some_and(|other_files| other_files(candidate, method).is_some())
        })
        .is_some_and(|winner| {
            let dispatched = self.import_aliases.get(&winner).unwrap_or(&winner);
            self.class_targets.contains(dispatched)
        })
    }
}

/// Whether the object-method scan counts a call that a per-object
/// (`oo::objdefine`) method of the same name intercepts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ObjectOverrides {
    /// The scan looks for a class-chain member: an intercepted call is not its.
    Exclude,
    /// The scan looks for the per-object member itself.
    Include,
}

/// The `method` words of the bare-word dispatches (`Kid make`) in this
/// document whose head another file defines nearer than anything here: inside
/// `namespace eval other`, `Kid` is `::other::Kid` when `workspace` holds one,
/// however plainly this document alone reads as calling the global `::Kid`.
///
/// The family passes scan a declaring document by itself; the host drops these
/// sites from their answer, and the consumer scan ([`obj_method_call_sites`])
/// credits each to the class it really reaches.
#[must_use]
pub fn calls_defined_elsewhere(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    method: &str,
    workspace: crate::definition::WorkspaceCommands<'_>,
) -> Vec<tcl_lexer::Span> {
    let imports = explicit_import_aliases(analysis);
    let bound_here = |candidate: &str| {
        analysis.all_classes.contains_key(candidate)
            || analysis.all_procs.contains_key(candidate)
            || imports.contains_key(candidate)
            || analysis
                .instance_command_bindings
                .iter()
                .any(|binding| binding.qualified_name == candidate)
    };
    let mut out = Vec::new();
    crate::rename_safety::walk_document(source, dialect, analysis, &mut |cmd| {
        let [head, member, ..] = cmd.argv.as_slice() else {
            return;
        };
        if head.kind != tcl_lexer::TokenType::Esc || source_span_text(source, member.span) != method
        {
            return;
        }
        let namespace = crate::definition::namespace_context_at(
            &analysis.global_scope,
            head.span.start(),
            &analysis.namespace_overrides,
        );
        let first = crate::definition::resolved_command_name(
            analysis,
            &namespace,
            source_span_text(source, head.span),
            &|candidate| bound_here(candidate) || workspace(candidate, method).is_some(),
        );
        if first.is_some_and(|winner| !bound_here(&winner)) {
            out.push(member.span);
        }
    });
    out.sort_by_key(|span| span.start());
    out.dedup();
    out
}

/// [`calls_defined_elsewhere`] as LSP ranges, to compare with
/// [`references_in_program`]'s answer.
#[must_use]
pub fn call_ranges_defined_elsewhere(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    method: &str,
    workspace: crate::definition::WorkspaceCommands<'_>,
) -> Vec<LspRange> {
    let line_index = LineIndex::new(source);
    calls_defined_elsewhere(source, dialect, analysis, method, workspace)
        .into_iter()
        .map(|span| span_to_range(source, &line_index, span))
        .collect()
}

/// Read-only context for the object-method call-site scan: the document
/// `source`, its `dialect`, its `analysis`, the `method` being looked up, and
/// the receiver sets — `var_set` matches `$v method` dispatch (variables
/// holding an object, keyed by bare name) and `receivers` matches `NAME
/// method` dispatch (object commands bound by `CLASS create NAME`, and class
/// commands resolved namespace-aware).
#[derive(Clone, Copy)]
struct ObjMethodScan<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &'a tcl_registry::CommandRegistry,
    identities: &'a tcl_compiler::realm::CommandBindingRealm,
    analysis: &'a AnalysisResult,
    var_set: &'a FxHashSet<&'a str>,
    /// [`lattice_dispatch_family`] — the classes a `$v` receiver's
    /// scope-keyed lattice binding must singleton-resolve to for the site to
    /// count when `var_set` has no entry for it.
    lattice_family: &'a FxHashSet<String>,
    receivers: &'a CommandReceivers,
    method: &'a str,
    /// Start of the innermost frame-shifting region the scan has descended
    /// through ([`frame_shifted_dispatch_regions`]). There a `$var` receiver's
    /// bare name no longer names the enclosing frame's variable, so `var_set`
    /// stops matching, and the lattice answers only when it knows the region
    /// itself (a `namespace eval` body) as a scope of its own.
    shifted_region: Option<u32>,
    /// Whether the method is exported, so a callback that captures an object
    /// receiver (`[list $o m]`) really reaches it: the deferred call goes
    /// through the object command's external dispatch, which rejects an
    /// unexported name (`unknown method`), unlike the direct-call shape this
    /// scan also reports.
    callback_dispatch_allowed: bool,
    /// Report only the callback sites, not direct `$o m` / `obj m` calls.
    callbacks_only: bool,
    /// Whether a call on an object whose own `oo::objdefine` table holds
    /// `method` counts: the per-object member is layered in front of the class
    /// chain, so such a call reaches it, not the class's definition.
    object_overrides: ObjectOverrides,
    /// What the other workspace files define, when the caller knows: a
    /// constructor head ([`crate::definition::constructed_class_among`])
    /// resolves past its first lookup candidate only with this in view.
    workspace: Option<crate::definition::WorkspaceCommands<'a>>,
}

impl ObjMethodScan<'_> {
    /// This context as it applies inside a frame-shifting region.
    fn frame_shifted(self, start: usize) -> Self {
        Self {
            shifted_region: Some(u32::try_from(start).unwrap_or(u32::MAX)),
            ..self
        }
    }

    /// Whether this context can still match anything — a frame-shifted scan
    /// with no command receivers to look for has nothing left to do.
    fn has_receivers(&self) -> bool {
        self.receivers.has_any()
            || !self.lattice_family.is_empty()
            || (self.shifted_region.is_none() && !self.var_set.is_empty())
    }

    /// Whether the `$var` receiver `name` at `offset` dispatches the method:
    /// bound by the analyser's `instance_classes` walk (`var_set`), or
    /// singleton-resolved by the object-type lattice's scope-keyed map to a
    /// class in [`Self::lattice_family`].  The singleton requirement keeps
    /// the scan inside the rename-grade soundness bar: a multi-class binding
    /// abstains rather than rewrite a site it cannot prove.
    fn var_receiver_matches(&self, name: &str, offset: u32) -> bool {
        let lattice_knows_scope = self.shifted_region.is_none_or(|start| {
            self.analysis
                .object_handle_facts
                .owner_at(offset)
                .is_some_and(|owner| owner.span.start() + 1 >= start)
        });
        // `var_set` holds the names of the whole document, so what the
        // lattice knows about the variable of this scope goes first.
        let here = lattice_knows_scope
            .then(|| crate::definition::lattice_singleton_class(self.analysis, name, offset))
            .flatten();
        match here {
            Some(class) if !self.lattice_family.is_empty() => self.lattice_family.contains(class),
            // A method of one object has no classes to compare with.
            _ => self.shifted_region.is_none() && self.var_set.contains(name),
        }
    }

    /// Whether the bare-word head `raw` at `offset` names a receiver whose
    /// dispatch this scan is looking for.
    fn command_receiver_matches(&self, raw: &str, offset: u32) -> bool {
        self.receivers.object_commands.contains(raw)
            || self
                .receivers
                .object_command_head_matches(self.analysis, raw, offset)
            || self.receivers.class_head_matches(
                self.analysis,
                raw,
                offset,
                self.workspace,
                self.method,
            )
    }
}

/// Mutable sink for matched call-site spans plus the dedup set, threaded
/// alongside [`ObjMethodScan`] through the recursive scan.
struct SpanSink<'a> {
    out: &'a mut Vec<tcl_lexer::Span>,
    seen: &'a mut FxHashSet<(u32, u32)>,
}

/// Scan a brace-delimited body span for `$v method` call sites
/// (stripping the surrounding braces first).
fn scan_obj_method_body(
    ctx: ObjMethodScan<'_>,
    body_span: tcl_lexer::Span,
    sink: &mut SpanSink<'_>,
) {
    if body_span.is_empty() {
        return;
    }
    let (start, end) = strip_outer_braces(ctx.source, body_span);
    if start >= end {
        return;
    }
    scan_obj_method_region(ctx, start, end, 0, sink);
}

/// Segment `source[start..end]` and record every `$v method` call site,
/// recursing into command-substitution (`[...]`) args **and** every
/// same-frame (`Plain` `BodyKind`) control-flow / `eval` body argument
/// ([`nested_dispatch_regions`]), so a dispatch nested inside an `if` /
/// `while` / `foreach` / `switch` / `try` / `catch` body is found too
/// `var_set` holds the bare names of
/// in-scope instance variables.  `depth` guards against runaway recursion
/// — see [`MAX_DISPATCH_SCAN_DEPTH`].
fn scan_obj_method_region(
    ctx: ObjMethodScan<'_>,
    start: usize,
    end: usize,
    depth: u32,
    sink: &mut SpanSink<'_>,
) {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    let source = ctx.source;
    if start >= end || end > source.len() || MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return;
    }
    let region = &source[start..end];
    let commands = segment_commands_with_offset_and_config(
        region,
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(ctx.dialect.grammar),
    );
    for cmd in &commands {
        if let Some(span) = direct_object_method_span(ctx, cmd)
            && sink.seen.insert((span.start(), span.end()))
        {
            sink.out.push(span);
        }
        if ctx.callback_dispatch_allowed {
            for span in object_callback_method_spans(ctx, cmd) {
                if sink.seen.insert((span.start(), span.end())) {
                    sink.out.push(span);
                }
            }
        }
        for (inner_start, inner_end) in nested_dispatch_regions_with_identities(
            source,
            ctx.dialect,
            ctx.registry,
            ctx.identities,
            cmd,
        ) {
            scan_obj_method_region(ctx, inner_start, inner_end, depth + 1, sink);
        }
        if ctx.frame_shifted(0).has_receivers() {
            for (inner_start, inner_end) in frame_shifted_dispatch_regions(source, ctx.dialect, cmd)
            {
                let shifted = ctx.frame_shifted(inner_start);
                scan_obj_method_region(shifted, inner_start, inner_end, depth + 1, sink);
            }
        }
    }
}

/// Resolve one direct call after checking the cheap method-word filter.
fn direct_object_method_span(
    ctx: ObjMethodScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Option<tcl_lexer::Span> {
    use tcl_lexer::TokenType;
    if ctx.callbacks_only {
        return None;
    }
    let head = cmd.argv.first()?;
    let method = cmd.argv.get(1)?;
    if source_span_text(ctx.source, method.span) != ctx.method {
        return None;
    }
    let raw = source_span_text(ctx.source, head.span);
    let offset = head.span.start();
    let is_variable = head.kind == TokenType::Var;
    let class_object = match head.kind {
        TokenType::Cmd => {
            if cmd.single_token_word.first() != Some(&true) {
                return None;
            }
            let receiver = cmd.texts.first()?;
            if let Some(class_q) = (!ctx.receivers.class_targets.is_empty())
                .then(|| {
                    crate::definition::class_object_receiver_class(ctx.analysis, receiver, offset)
                })
                .flatten()
            {
                if !ctx.receivers.class_targets.contains(&class_q) {
                    return None;
                }
                Some(class_q)
            } else if !ctx.receivers.constructed_classes.is_empty()
                && crate::definition::constructed_class_among(
                    ctx.analysis,
                    receiver,
                    offset,
                    ctx.workspace,
                )
                .is_some_and(|class_q| ctx.receivers.constructed_classes.contains(&class_q))
                || crate::definition::returned_object_class(ctx.analysis, receiver, offset)
                    .is_some_and(|class_q| ctx.lattice_family.contains(class_q))
            {
                None
            } else {
                return None;
            }
        }
        TokenType::Var => {
            if !strip_var_decoration(raw).is_some_and(|name| ctx.var_receiver_matches(name, offset))
            {
                return None;
            }
            None
        }
        _ => {
            if !ctx.command_receiver_matches(raw, offset) {
                return None;
            }
            None
        }
    };
    if ctx.object_overrides == ObjectOverrides::Exclude
        && (class_object.as_deref().is_some_and(|class_q| {
            class_object_method(ctx.analysis, ctx.source, class_q, ctx.method).is_some()
        }) || object_methods::object_overrides_method(
            ctx.analysis,
            ctx.source,
            (raw, is_variable),
            ctx.method,
            offset,
        ))
    {
        return None;
    }
    Some(method.span)
}

/// Whether `class_q`'s own `method` (of the selected table) is exported. A
/// class this document does not declare answers `true`: the workspace tier
/// that handed the scan its receivers already decided dispatch.
fn externally_exported(
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> bool {
    let Some(cd) = analysis.all_classes.get(class_q) else {
        return true;
    };
    let table = if is_classmethod {
        &cd.class_methods
    } else {
        &cd.methods
    };
    table
        .get(method)
        .is_none_or(|m| m.visibility == DeclaredMemberVisibility::Public.as_str())
}

/// The method words of object-receiver callbacks in `cmd`'s registry-declared
/// callback slots: `after 10 [list $o m]`, `-command [list obj m]`,
/// `trace add … [list $o m]`, through any `WRAPS_COMMAND_PREFIX` hop
/// (`[namespace code [list $o m]]`).  The receiver is matched exactly as a
/// direct `$o m` / `obj m` call is, and the captured receiver's value is
/// substituted when the prefix is built, in the current frame (tclsh 8.6.18 /
/// 9.0.4: `after 0 [list $t tick]; update` runs `tick`) (#2598).
///
/// Slots come from the registry roles ([`tcl_registry::ArgRole::Body`] /
/// [`tcl_registry::ArgRole::CommandPrefix`]) and builders from
/// `BUILDS_COMMAND_PREFIX`, as for the `[self]` forms; no command is named.
fn object_callback_method_spans(
    ctx: ObjMethodScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<tcl_lexer::Span> {
    use tcl_lexer::TokenType;
    use tcl_registry::ArgRole;
    let (Some(head), Some(written)) = (cmd.argv.first(), cmd.texts.first()) else {
        return Vec::new();
    };
    let resolved = ctx
        .identities
        .head_words(written, head.span.start())
        .resolved;
    let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
    let mut slots = ctx
        .registry
        .arg_indices_for_role(resolved, &args, ArgRole::Body);
    slots.extend(
        ctx.registry
            .arg_indices_for_role(resolved, &args, ArgRole::CommandPrefix),
    );
    slots.sort_unstable();
    slots.dedup();
    if slots.is_empty() {
        return concatenated_script_slot(ctx.registry, resolved, &args)
            .filter(|&first| positions_are_literal_through(cmd, first + 2))
            .and_then(|first| object_receiver_method_word(ctx, cmd, first + 1))
            .into_iter()
            .collect();
    }
    let mut out = Vec::new();
    for idx in slots {
        let Some(&word) = cmd.argv.get(idx + 1) else {
            continue;
        };
        if word.kind != TokenType::Cmd
            || cmd.single_token_word.get(idx + 1) != Some(&true)
            || !positions_are_literal_through(cmd, idx + 1)
        {
            continue;
        }
        for builder in command_prefix_builders(
            ctx.source,
            ctx.dialect,
            ctx.registry,
            ctx.identities,
            word,
            0,
        ) {
            if let Some(span) = object_receiver_method_word(ctx, &builder, 1) {
                out.push(span);
            }
        }
    }
    out
}

/// The argument index where a script spelled as several words starts
/// (`after 10 obj m`), when the call names no script position of its own.
///
/// A command that concatenates its trailing words into one script (`after
/// ms script ?script ...?`) declares the script position only for the form
/// that spells it as one word, so the words from each candidate position on
/// are joined and the registry asked whether that one-word form has a
/// `Body` there — the probe `tcl_compiler`'s deferred-write scan uses for
/// the same shape. Only a script of at least two words (a receiver and a
/// method) qualifies.
fn concatenated_script_slot(
    registry: &tcl_registry::CommandRegistry,
    resolved: &str,
    args: &[&str],
) -> Option<usize> {
    (0..args.len().saturating_sub(1)).find(|&first| {
        let joined = args[first..].join(" ");
        let mut probe: Vec<&str> = args[..first].to_vec();
        probe.push(&joined);
        registry
            .arg_indices_for_role(resolved, &probe, tcl_registry::ArgRole::Body)
            .contains(&first)
    })
}

/// The method word at `builder.argv[recv + 1]` when `builder.argv[recv]` is a
/// receiver this scan matches and the method word names `ctx.method`.
fn object_receiver_method_word(
    ctx: ObjMethodScan<'_>,
    builder: &tcl_compiler::segmenter::SegmentedCommand,
    recv: usize,
) -> Option<tcl_lexer::Span> {
    use tcl_lexer::TokenType;
    let receiver = builder.argv.get(recv)?;
    let method_tok = builder.argv.get(recv + 1)?;
    if builder.single_token_word.get(recv) != Some(&true)
        || builder.single_token_word.get(recv + 1) != Some(&true)
        || method_tok.kind != TokenType::Esc
        || method_tok.in_quote
        || receiver.in_quote
        || source_span_text(ctx.source, method_tok.span) != ctx.method
    {
        return None;
    }
    let raw = source_span_text(ctx.source, receiver.span);
    let matches = match receiver.kind {
        TokenType::Var => strip_var_decoration(raw)
            .is_some_and(|name| ctx.var_receiver_matches(name, receiver.span.start())),
        TokenType::Esc => ctx.command_receiver_matches(raw, receiver.span.start()),
        _ => false,
    };
    matches.then_some(method_tok.span)
}

/// The `BUILDS_COMMAND_PREFIX` builder commands a sole command-substitution
/// word evaluates to, unwrapping `WRAPS_COMMAND_PREFIX` hops
/// (`[namespace code [list …]]`).  Each hop must itself be a single, literal
/// substitution, so concatenated and dynamically built values abstain — the
/// same discipline as [`command_prefix_targets_from_word`].
fn command_prefix_builders(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &tcl_registry::CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    word_tok: tcl_lexer::Token,
    depth: u32,
) -> Vec<tcl_compiler::segmenter::SegmentedCommand> {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    use tcl_registry::{ArgRole, Traits};
    if MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) || word_tok.kind != tcl_lexer::TokenType::Cmd {
        return Vec::new();
    }
    let regions = cmd_substitution_regions(source, dialect, word_tok);
    let [(inner_start, inner_end)] = regions.as_slice() else {
        return Vec::new();
    };
    let mut built = segment_commands_with_offset_and_config(
        &source[*inner_start..*inner_end],
        u32::try_from(*inner_start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    );
    if built.len() != 1 {
        return Vec::new();
    }
    let builder = built.remove(0);
    let (Some(head), Some(written)) = (builder.argv.first(), builder.texts.first()) else {
        return Vec::new();
    };
    let resolved = identities.head_words(written, head.span.start()).resolved;
    let args: Vec<&str> = builder.texts.iter().skip(1).map(String::as_str).collect();
    let Some(invocation) = registry.resolve_invocation(
        resolved,
        &args,
        Some(crate::document_context_for_profile(dialect).authoring_query()),
    ) else {
        return Vec::new();
    };
    let traits = invocation.semantics.traits;
    if !positions_are_literal_through(&builder, 2) {
        return Vec::new();
    }
    if traits.contains(Traits::BUILDS_COMMAND_PREFIX) {
        return vec![builder];
    }
    if !traits.contains(Traits::WRAPS_COMMAND_PREFIX) {
        return Vec::new();
    }
    registry
        .arg_indices_for_role(resolved, &args, ArgRole::Body)
        .into_iter()
        .flat_map(|idx| match builder.argv.get(idx + 1) {
            Some(&body)
                if builder.single_token_word.get(idx + 1) == Some(&true)
                    && positions_are_literal_through(&builder, idx + 1) =>
            {
                command_prefix_builders(source, dialect, registry, identities, body, depth + 1)
            }
            _ => Vec::new(),
        })
        .collect()
}

/// Strip a single layer of `{`/`}` delimiters from `span`'s source text, if
/// present.  The analyser's body / member spans are inclusive of the braces,
/// but the segmenter treats a leading `{` as a braced-literal opener and
/// refuses to descend into it, so every re-scanned body needs the braces
/// stripped first.  A span that `source` has no text at, out of bounds or
/// inside a letter, gives an empty region.
pub(crate) fn strip_outer_braces(source: &str, span: tcl_lexer::Span) -> (usize, usize) {
    let mut start = span.start() as usize;
    let mut end = span.end() as usize;
    if source.get(start..end).is_none() {
        return (0, 0);
    }
    if source.as_bytes().get(start) == Some(&b'{') {
        start += 1;
    }
    if end > start && source.as_bytes().get(end - 1) == Some(&b'}') {
        end -= 1;
    }
    (start, end)
}

/// Recursion bound for [`nested_dispatch_regions`] — mirrors the analyser's
/// own `MAX_BODY_DEPTH` (`tcl_compiler::analyser::commands`): a guard against
/// a stack overflow on pathologically nested / generated / minified Tcl, not
/// a limit any hand-written script should ever approach.
pub(crate) const MAX_DISPATCH_SCAN_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// Every nested region reachable from one segmented command that a
/// dispatch scan (`my` / `next` / `nextto` / `$obj method` call-site search)
/// must also visit, so a dispatch written *inside* a nested construct is
/// still found as a reference from the enclosing method: every `[…]`
/// command-substitution fragment in any argument
/// ([`cmd_substitution_regions`]), braced expression substitutions, and every
/// argument the command registry
/// marks [`tcl_registry::ArgRole::Body`] with a `Plain`
/// [`tcl_registry::BodyKind`] — a same-frame body (`if` / `while` /
/// `foreach` / `switch` / `try` / `catch` / `eval`, …) that still executes in
/// the enclosing method's own dispatch context.
///
/// `Structural` bodies (`proc`, `oo::class create`, `uplevel`, `namespace
/// eval`, …) are *not* descended here — those run in a different scope, so a
/// call written inside one is not a same-context dispatch from this site
/// (see [`tcl_registry::CommandRegistry::plain_body_arg_indices`]). This is
/// the one general mechanism that keeps a `my method` call nested in `if` /
/// `while` / `foreach` / `switch` / `try` / `catch` / `eval` visible to
/// Find-References, the code-lens reference count, and Rename —
/// registry-driven, so it needs no per-command-name branch
/// here and covers any command whose spec declares a `Plain` body role, not
/// just the control-flow keywords a hand-written list would enumerate.
#[cfg(test)]
pub(crate) fn nested_dispatch_regions(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<(usize, usize)> {
    let registry = crate::registry_for_dialect_profile(dialect);
    let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
    nested_dispatch_regions_with_identities(source, dialect, registry, &identities, cmd)
}

/// [`nested_dispatch_regions`], using the caller's document-wide command
/// identities.  Scans that already recurse through one document retain this
/// map instead of rebuilding it for every nested command.
pub(crate) fn nested_dispatch_regions_with_identities(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &tcl_registry::CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<(usize, usize)> {
    nested_dispatch_regions_impl(source, dialect, registry, identities, cmd, false)
}

/// The same regions plus the pre-existing conservative refactor fallback for
/// expressions whose complete runtime text is not a single source word.
pub(crate) fn nested_dispatch_regions_for_refactor(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &tcl_registry::CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<(usize, usize)> {
    nested_dispatch_regions_impl(source, dialect, registry, identities, cmd, true)
}

fn nested_dispatch_regions_impl(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &tcl_registry::CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
    conservative: bool,
) -> Vec<(usize, usize)> {
    let mut regions = Vec::new();
    let mut has_braced_operand = false;
    for (index, arg) in cmd.argv.iter().enumerate() {
        regions.extend(cmd_substitution_regions(source, dialect, *arg));
        has_braced_operand |= index > 0
            && arg.content_offset == 1
            && source.as_bytes().get(arg.span.start() as usize) == Some(&b'{');
    }
    let (Some(head), Some(written_name)) = (cmd.argv.first(), cmd.texts.first()) else {
        return regions;
    };
    let resolved = identities
        .head_words(written_name, head.span.start())
        .resolved;
    let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();

    // Preserve the established script-region order: ordinary substitutions,
    // then same-frame bodies (including case-list bodies), then expressions.
    if let Some(case_list) = registry.get(resolved).and_then(|spec| spec.case_list)
        && let Some(bodies) =
            case_list_clause_body_regions(source, registry, resolved, case_list, &args, cmd)
    {
        regions.extend(bodies);
    } else {
        for index in registry.plain_body_arg_indices(resolved, &args) {
            if let Some(token) = cmd.argv.get(index + 1) {
                let (start, end) = strip_outer_braces(source, token.span);
                if start < end {
                    regions.push((start, end));
                }
            }
        }
    }

    if !has_braced_operand {
        return regions;
    }

    push_nested_expression_regions(
        &mut regions,
        ExpressionRegions {
            source,
            dialect,
            surface: None,
        },
        registry,
        cmd,
        resolved,
        &args,
        conservative,
    );
    regions
}

fn push_nested_expression_regions(
    regions: &mut Vec<(usize, usize)>,
    mut expressions: ExpressionRegions<'_>,
    registry: &tcl_registry::CommandRegistry,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
    resolved: &str,
    args: &[&str],
    conservative: bool,
) {
    use tcl_registry::{ArgRole, Traits};

    let first_expansion = cmd
        .expand_word
        .as_ref()
        .and_then(|flags| flags.iter().position(|&expanded| expanded));
    let concatenates = registry
        .get(resolved)
        .is_some_and(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS));
    let exact = !concatenates || (args.len() == 1 && first_expansion.is_none());
    let exact_word = |index: usize, token: &tcl_lexer::Token| {
        token.kind == tcl_lexer::TokenType::Str
            && cmd.single_token_word.get(index) == Some(&true)
            && first_expansion.is_none_or(|first| index < first)
    };
    // For the common case the old and new consumers ask the same role once.
    // A multiword concatenation needs the old refactor-only guard, but is not
    // a source-exact expression reference.
    let same_head = cmd.name() == resolved;
    let roles = if exact || (conservative && same_head) {
        registry.arg_indices_for_role(resolved, args, ArgRole::Expr)
    } else {
        Vec::new()
    };
    for &index in &roles {
        let Some(token) = cmd.argv.get(index + 1) else {
            continue;
        };
        if (exact && exact_word(index + 1, token)) || (conservative && same_head) {
            expressions.push(*token, regions);
        }
    }
    if conservative && !same_head {
        for index in registry.arg_indices_for_role(cmd.name(), args, ArgRole::Expr) {
            let Some(token) = cmd.argv.get(index + 1) else {
                continue;
            };
            // Avoid parsing an identical source word the exact path handled.
            if exact && exact_word(index + 1, token) && roles.binary_search(&index).is_ok() {
                continue;
            }
            expressions.push(*token, regions);
        }
    }
}

/// Source-exact, outermost command bodies directly evaluated in an expression.
struct ExpressionRegions<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    surface: Option<tcl_registry::expr_surface::RuntimeExprSurface>,
}

impl ExpressionRegions<'_> {
    fn push(&mut self, token: tcl_lexer::Token, regions: &mut Vec<(usize, usize)>) {
        if self.source.as_bytes().get(token.span.start() as usize) != Some(&b'{')
            || token.content_offset != 1
        {
            return;
        }
        let start = token.span.start() as usize + usize::from(token.content_offset);
        let end = token.span.end() as usize;
        let Some(expression) = self.source.get(start..end) else {
            return;
        };
        if !expression.as_bytes().contains(&b'[') {
            return;
        }
        let surface = *self.surface.get_or_insert_with(|| {
            tcl_registry::expr_surface::RuntimeExprSurface::for_profile(self.dialect)
        });
        for span in tcl_syntax::expr::command_substitution_spans(
            expression,
            self.dialect,
            tcl_lexer::LexerConfig::from_grammar(self.dialect.grammar),
            |parsed| surface.validate(parsed).is_ok(),
        ) {
            let (Some(inner_start), Some(inner_end)) = (
                start.checked_add(span.start() as usize + 1),
                start
                    .checked_add(span.end() as usize)
                    .and_then(|end| end.checked_sub(1)),
            ) else {
                continue;
            };
            if inner_start < inner_end {
                regions.push((inner_start, inner_end));
            }
        }
    }
}

/// Every nested script region reachable from one segmented command whose body
/// runs in a **different frame** from the enclosing one, as `(start, end)`
/// byte offsets into `source`:
///
/// * an argument the registry marks [`tcl_registry::ArgRole::Body`] with a
///   `Structural` [`tcl_registry::BodyKind`] — `namespace eval`, `uplevel`,
///   `oo::define`, `interp eval`, `proc`, … (the complement of
///   [`nested_dispatch_regions`]'s `Plain` set); and
/// * the body element of an [`tcl_registry::ArgRole::LambdaLiteral`]
///   argument — `apply`'s `{argList body ?ns?}` — split by the shared
///   [`tcl_compiler::lambda_literal`] splitter, and only when that element is
///   `{braced}` (a bare / quoted one is backslash-decoded before `apply`
///   evaluates it, so its source slice is not the script that runs).
///
/// These carry the *command*-receiver half of the `$obj method` scan only.
/// A class command (`Factory make`) or a `CLASS create NAME` object command
/// (`rex bark`) is an ordinary command and resolves the same from a
/// `namespace eval` body, an `apply` lambda, or the top level, so a dispatch
/// written in one of them is a real reference to the method — Find All
/// References, rename, the code lens, and the call hierarchy would otherwise
/// miss those sites (all three shapes verified dispatching under tclsh
/// 9.0.4).  A `$var` receiver does not
/// survive the boundary — `$f` inside `namespace eval ::zz` names `::zz::f`,
/// and inside an `apply` lambda a fresh local — so the caller drops
/// `var_set` for the descended subtree
/// ([`ObjMethodScan::frame_shifted`]).
///
/// Registry-driven throughout: which arguments are bodies, and whether they
/// are same-frame, comes from the command's spec, never from its name.
pub(crate) fn frame_shifted_dispatch_regions(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<(usize, usize)> {
    use tcl_lexer::TokenType;
    let mut regions: Vec<(usize, usize)> = Vec::new();
    let Some(cmd_name) = cmd.texts.first() else {
        return regions;
    };
    let registry = crate::registry_for_dialect_profile(dialect);
    let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
    // `plain_body_arg_indices` is `arg_indices_for_role(Body)` gated on the
    // call's resolved `BodyKind`, so an empty plain list against a non-empty
    // body list means every body argument of *this* call is `Structural`.
    if registry.plain_body_arg_indices(cmd_name, &args).is_empty() {
        for idx in registry.arg_indices_for_role(cmd_name, &args, tcl_registry::ArgRole::Body) {
            let Some(tok) = cmd.argv.get(idx + 1) else {
                continue;
            };
            // Only a braced literal body is script at these exact offsets;
            // a `$var` / `[cmd]` body is assembled at runtime.
            if tok.kind != TokenType::Str {
                continue;
            }
            let (start, end) = strip_outer_braces(source, tok.span);
            if start < end {
                regions.push((start, end));
            }
        }
    }
    for idx in registry.arg_indices_for_role(cmd_name, &args, tcl_registry::ArgRole::LambdaLiteral)
    {
        let Some(&tok) = cmd.argv.get(idx + 1) else {
            continue;
        };
        if tok.kind != TokenType::Str {
            continue;
        }
        let Some(body) = tcl_compiler::lambda_literal::split_lambda_literal(source, tok)
            .and_then(|elems| elems.braced_body())
        else {
            continue;
        };
        let (start, end) = (body.start() as usize, body.end() as usize);
        if start < end && end <= source.len() {
            regions.push((start, end));
        }
    }
    regions
}
/// Every nested script region a **rename-safety** scan must also visit from
/// one segmented command: the union of the same-frame set
/// ([`nested_dispatch_regions`]) and the frame-shifted set
/// ([`frame_shifted_dispatch_regions`]).
///
/// The reference scan keeps the two apart because a `$var` receiver's bare
/// name stops naming the enclosing frame's variable across a frame shift.
/// The safety gate has no such distinction to make: it is asking "is there a
/// dispatch anywhere in this document that this rename cannot account for",
/// and a hazard written inside a `namespace eval` / `uplevel` / `apply` body
/// is every bit as unrewritable as one written beside it.
pub(crate) fn dispatch_scan_regions(
    document: &DispatchScan<'_>,
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Vec<(usize, usize)> {
    let &DispatchScan {
        source,
        dialect,
        registry,
        ref identities,
    } = document;
    let mut regions =
        nested_dispatch_regions_with_identities(source, dialect, registry, identities, cmd);
    regions.extend(frame_shifted_dispatch_regions(source, dialect, cmd));
    regions
}

/// What [`dispatch_scan_regions`] reads of a document, built once for all its
/// commands: the identities take a walk of the whole text.
pub(crate) struct DispatchScan<'a> {
    pub(crate) source: &'a str,
    pub(crate) dialect: &'static tcl_dialect::DialectProfile,
    registry: &'static tcl_registry::CommandRegistry,
    identities: tcl_compiler::realm::CommandBindingRealm,
}

#[cfg(test)]
std::thread_local! {
    static DISPATCH_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl<'a> DispatchScan<'a> {
    pub(crate) fn new(source: &'a str, dialect: &'static tcl_dialect::DialectProfile) -> Self {
        #[cfg(test)]
        DISPATCH_SCANS.with(|scans| scans.set(scans.get() + 1));
        let registry = crate::registry_for_dialect_profile(dialect);
        let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
        Self {
            source,
            dialect,
            registry,
            identities,
        }
    }
}

/// Every word inside `class_def`'s definition body that **references**
/// `method` as a method name — the registry's
/// [`tcl_registry::definer::MemberRefKind::Method`] members (`export m`, `unexport m`,
/// `filter m`, `deletemethod m`, `renamemethod from to`).
///
/// These are genuine references to the member, and load-bearing ones: an
/// `export` naming a method that no longer exists leaves the *renamed*
/// method unexported, so `$obj NewName` fails at run time (`unknown method
/// "Bar": must be destroy` — tclsh 9.0.4 and 8.6.16, identical).  A rename
/// that rewrites only the declaration and the call sites therefore breaks the
/// program; rewriting these words is what keeps it running.
///
/// Which member keywords carry method references is **registry data** (the
/// definer's `definition_body` grammar, read through
/// [`crate::oo_body::member_ref_indices`]), so this walker names no member
/// keyword and works for `TclOO`, snit, and itcl alike.
///
/// A class can declare one name on both sides, for its instances and for
/// itself, so only the words on `sides` count.
///
/// Regions scanned: the class's own recorded body, plus every definition-body
/// argument in the document whose definer call names this class (an
/// `oo::define Cls { export m }` block written apart from the class's own
/// `create`).
pub(crate) fn member_reference_spans(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_def: &tcl_compiler::analyser::types::ClassDef,
    method: &str,
    sides: WordSides,
) -> Vec<tcl_lexer::Span> {
    let document = crate::member_sites::Document::new(source, dialect, analysis);
    let Some(grammar) = document.grammar(&class_def.qualified_name) else {
        return Vec::new();
    };
    let statements = class_definition_statements(source, dialect, analysis, class_def);
    let scan = MemberWordScan {
        source,
        dialect,
        grammar,
        method,
        sides,
    };
    scan.spans(&statements, TclOoDefinitionSide::Class)
}

/// The sides of a class whose definition words name a method: the words that
/// act on its instances (`export m`), and those that act on the class itself
/// (`self export m`).
#[derive(Clone, Copy)]
pub(crate) struct WordSides {
    /// Also the words that delete or rename a method, which act on the class's
    /// own methods only.
    pub(crate) retractions: bool,
    pub(crate) instance: bool,
    pub(crate) class_object: bool,
}

impl WordSides {
    /// The words that name a method `class_def` declares. A `classmethod` can
    /// be called on an instance too, so the words for instances name it unless
    /// they have a method of that name themselves.
    pub(crate) fn of_member(
        class_def: &tcl_compiler::analyser::types::ClassDef,
        method: &str,
        is_classmethod: bool,
    ) -> Self {
        if !is_classmethod {
            return Self {
                retractions: true,
                instance: true,
                class_object: false,
            };
        }
        let only_on_class = class_def
            .class_methods
            .get(method)
            .is_some_and(|declared| declared.is_self_method);
        Self {
            retractions: true,
            instance: !only_on_class && !class_def.methods.contains_key(method),
            class_object: true,
        }
    }

    const fn admits(self, side: TclOoDefinitionSide) -> bool {
        match side {
            TclOoDefinitionSide::Class => self.instance,
            TclOoDefinitionSide::Object => self.class_object,
        }
    }
}

/// The statements that define `class_def` in this document: its own body, and
/// every `oo::define` of it.
pub(crate) fn class_definition_statements(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_def: &tcl_compiler::analyser::types::ClassDef,
) -> Vec<MemberStatement> {
    let recorded: FxHashSet<u32> = analysis
        .class_body_spans
        .iter()
        .filter(|(q, _)| *q == class_def.qualified_name)
        .map(|(_, span)| span.start())
        .collect();
    let sites = definer_sites_naming(source, dialect, &recorded);
    let mut regions: Vec<(usize, usize)> = Vec::new();
    // The recorded span of `oo::define C …` starts at `C`, so it is no body.
    if !class_def.body_span.is_empty() && !sites.matched.contains(&class_def.body_span.start()) {
        let (start, end) = strip_outer_braces(source, class_def.body_span);
        if start < end {
            regions.push((start, end));
        }
    }
    regions.extend(sites.regions.into_iter().map(|(region, _)| region));
    // Each statement paired with the argv index of its member keyword: 0 for
    // a statement inside a definition body, 2 for the spread
    // `oo::define Cls filter m` form written as one command.
    let mut statements: Vec<MemberStatement> =
        sites.spread.into_iter().map(|(stmt, _)| stmt).collect();
    for region in regions {
        statements.extend(definition_statements(source, dialect, region));
    }
    statements
}

/// The definition-body words naming the **per-object** method `method` in
/// every `oo::objdefine` call whose receiver word starts at one of
/// `block_offsets` ([`tcl_compiler::analyser::types::ObjectMemberState::block_offsets`]):
/// `filter m`, `deletemethod m`, `renamemethod m …`, `forward f my m`,
/// `export m` / `unexport m`, in the block form and the single-call form
/// (`oo::objdefine solo filter m`) alike — the per-object twin of
/// [`member_reference_spans`], reading the same registry grammar.
///
/// Also returns the offsets the walk located.  A recorded block it did not
/// reach (written somewhere the definer walk does not descend, such as a
/// class's method body) may hold such a word too, so a rename compares the
/// two sets and refuses rather than leave it behind.
pub(crate) fn object_member_reference_spans(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    block_offsets: &FxHashSet<u32>,
    method: &str,
) -> (Vec<tcl_lexer::Span>, FxHashSet<u32>) {
    let sites = definer_sites_naming(source, dialect, block_offsets);
    let mut out: Vec<tcl_lexer::Span> = Vec::new();
    let scan = |grammar| MemberWordScan {
        source,
        dialect,
        grammar,
        method,
        sides: WordSides {
            retractions: true,
            instance: false,
            class_object: true,
        },
    };
    for (region, grammar) in sites.regions {
        let statements = definition_statements(source, dialect, region);
        out.extend(scan(grammar).spans(&statements, TclOoDefinitionSide::Object));
    }
    for (statement, grammar) in sites.spread {
        out.extend(scan(grammar).spans(
            std::slice::from_ref(&statement),
            TclOoDefinitionSide::Object,
        ));
    }
    out.sort_by_key(|span| (span.start(), span.end()));
    out.dedup();
    (out, sites.matched)
}

/// The commands of one definition-body region, each paired with argv index
/// 0 (the member keyword heads the statement).
pub(crate) fn definition_statements(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    (start, end): (usize, usize),
) -> Vec<MemberStatement> {
    if start >= end || end > source.len() {
        return Vec::new();
    }
    tcl_compiler::segmenter::segment_commands_with_offset_and_config(
        &source[start..end],
        u32::try_from(start).unwrap_or(0),
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    )
    .into_iter()
    .map(|cmd| (cmd, 0))
    .collect()
}

/// A search of definition statements for the words that name `method` under
/// `grammar`: the registry's [`tcl_registry::definer::MemberRefKind::Method`]
/// slots, and the word after a `forward NAME my` self-dispatch prefix.
struct MemberWordScan<'a> {
    source: &'a str,
    dialect: &'static tcl_dialect::DialectProfile,
    grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    method: &'a str,
    sides: WordSides,
}

impl MemberWordScan<'_> {
    /// The words in `statements`, which are written on `side`.
    fn spans(
        &self,
        statements: &[MemberStatement],
        side: TclOoDefinitionSide,
    ) -> Vec<tcl_lexer::Span> {
        let mut out = Vec::new();
        for (command, keyword) in statements {
            self.statement(command, *keyword, side, &mut out);
        }
        let mut seen: FxHashSet<(u32, u32)> = FxHashSet::default();
        out.retain(|span: &tcl_lexer::Span| seen.insert((span.start(), span.end())));
        out
    }

    fn statement(
        &self,
        cmd: &tcl_compiler::segmenter::SegmentedCommand,
        kw: usize,
        side: TclOoDefinitionSide,
        out: &mut Vec<tcl_lexer::Span>,
    ) {
        let Some(keyword) = cmd.texts.get(kw) else {
            return;
        };
        let member = self.grammar.member_named(keyword, None);
        if let Some(wrapper) =
            member.filter(|member| member.kind == tcl_registry::definer::MemberKind::Wrapper)
        {
            let inner = side.wrapped_by(wrapper);
            let block = cmd.argv.get(kw + 1).filter(|token| {
                cmd.argv.len() == kw + 2 && token.kind == tcl_lexer::TokenType::Str
            });
            if let Some(block) = block {
                let region = strip_outer_braces(self.source, block.span);
                for (nested, at) in definition_statements(self.source, self.dialect, region) {
                    self.statement(&nested, at, inner, out);
                }
            } else {
                self.statement(cmd, kw + 1, inner, out);
            }
            return;
        }
        let retracts = member
            .is_some_and(|member| member.effect == tcl_registry::definer::MemberEffect::Retraction);
        if !self.sides.admits(side) || retracts && !self.sides.retractions {
            return;
        }
        let args: Vec<&str> = cmd.texts.iter().skip(kw + 1).map(String::as_str).collect();
        // An expanded word shifts every later word, so a candidate counts only
        // when nothing up to and including it is `{*}`-expanded.
        let arg_token = |idx: usize| {
            positions_are_literal_through(cmd, kw + 1 + idx)
                .then(|| cmd.argv.get(kw + 1 + idx))
                .flatten()
        };
        if let Some((kind, indices)) =
            crate::oo_body::member_ref_indices(self.grammar, keyword, &args)
            && kind == tcl_registry::definer::MemberRefKind::Method
        {
            for idx in indices {
                if args.get(idx) == Some(&self.method)
                    && let Some(tok) = arg_token(idx)
                {
                    out.push(tok.span);
                }
            }
        }
        // `forward NAME my METHOD …` delegates to the self-dispatch keyword,
        // so its next word is a method of this object (tclsh 8.6.16 / 9.0.4:
        // `forward f2 my Start` then `$o f2` runs the unexported `Start`).
        if let Some(member) = member
            && let tcl_registry::definer::MemberEffect::Forward { prefix_slot, .. } = member.effect
        {
            let prefix = usize::from(prefix_slot);
            if args.get(prefix).is_some_and(|w| {
                crate::definition::method_dispatch_keyword_in(self.dialect, w)
                    == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
            }) && args.get(prefix + 1) == Some(&self.method)
                && let Some(tok) = arg_token(prefix + 1)
                && tok.kind == tcl_lexer::TokenType::Esc
                && !tok.in_quote
            {
                out.push(tok.span);
            }
        }
    }
}

/// The member-reference words for `method` (`export m`, `filter m`,
/// `forward f my m`, … — see [`member_reference_spans`]) in a document that
/// records `class_q` but does not declare `method` there: an
/// `oo::define Cls export m` in a file other than the one declaring `m`. The
/// analyser keeps such a call's class as a `via_define` record, and the
/// workspace index lists that document in the method's override family, so
/// the cross-file references, code-lens and rename legs reach these words
/// through [`method_reference_spans_in_document`] /
/// [`crate::rename::method_spans_in_document`] exactly as the same-file legs
/// do (#2595). Empty when the document holds no record of `class_q`.
#[must_use]
pub fn member_reference_spans_for_class(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    method: &str,
    is_classmethod: bool,
) -> Vec<tcl_lexer::Span> {
    analysis
        .all_classes
        .get(class_q)
        .map_or_else(Vec::new, |class_def| {
            let sides = WordSides::of_member(class_def, method, is_classmethod);
            member_reference_spans(source, dialect, analysis, class_def, method, sides)
        })
}

/// A definer statement paired with the argv index of its member keyword.
pub(crate) type MemberStatement = (tcl_compiler::segmenter::SegmentedCommand, usize);

/// The definer calls [`definer_sites_naming`] matched, each with the
/// grammar of its definer.
#[derive(Default)]
struct DefinerSites {
    /// Definition-body argument regions (`oo::define Cls { … }`).
    regions: Vec<(
        (usize, usize),
        &'static tcl_registry::definer::DefinitionBodyGrammar,
    )>,
    /// Calls in the spread member form (`oo::define Cls filter m`), whose
    /// member keyword is argv word 2 rather than the first word of a body.
    spread: Vec<(
        MemberStatement,
        &'static tcl_registry::definer::DefinitionBodyGrammar,
    )>,
    /// The recorded target offsets the walk met.
    matched: FxHashSet<u32>,
}

/// The definition-body argument regions of every definer call in `source`
/// whose target word starts at one of `recorded` — `oo::define Cls { … }`,
/// the class's own `oo::class create Cls { … }`, `oo::objdefine obj { … }` —
/// at top level or nested in a script body
/// (`namespace eval geo { oo::define Shape { … } }`), plus the calls written
/// in the spread member form.
///
/// Definer recognition is [`crate::oo_body::outer_definition_grammar`]
/// (registry `definition_body` data). The *target* is the analyser's own,
/// namespace-aware resolution: for a class, every definer call it attributed
/// to the class is on [`AnalysisResult::class_body_spans`] (the `oo::define`
/// call's span starts at its class-name word, the creation entry is the body
/// word itself), so `oo::define ::geo::Shape …` and a relative `Shape` inside
/// `namespace eval geo` both match `::geo::Shape`, while a same-named class in
/// another namespace does not; for an object, the receiver offsets of its
/// binding's `oo::objdefine` calls.
fn definer_sites_naming(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    recorded: &FxHashSet<u32>,
) -> DefinerSites {
    use tcl_compiler::segmenter::segment_commands_with_offset_and_config;
    let registry = crate::registry_for_dialect_profile(dialect);
    let mut sites = DefinerSites::default();
    // Script regions still to segment: the whole file, then every non-definer
    // body argument (`namespace eval`, `proc`, `if`, …) met on the way.
    let mut pending: Vec<(usize, usize)> = vec![(0, source.len())];
    let holds_a_target = |(start, end): (usize, usize)| {
        let mut offsets = recorded.iter().map(|at| *at as usize);
        offsets.any(|at| (start..end).contains(&at))
    };
    while let Some((start, end)) = pending.pop() {
        if !holds_a_target((start, end)) {
            continue;
        }
        let Some(text) = source.get(start..end) else {
            continue;
        };
        let commands = segment_commands_with_offset_and_config(
            text,
            u32::try_from(start).unwrap_or(0),
            tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar),
        );
        for cmd in commands {
            let Some(keyword) = cmd.texts.first() else {
                continue;
            };
            let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
            let body_indices =
                registry.arg_indices_for_role(keyword, &args, tcl_registry::ArgRole::Body);
            let body_region = |idx: usize| {
                cmd.argv
                    .get(idx + 1)
                    .map(|tok| strip_outer_braces(source, tok.span))
                    .filter(|(s, e)| s < e)
            };
            let target_at = |i: usize| {
                cmd.argv
                    .get(i + 1)
                    .map(|tok| tok.span.start())
                    .filter(|start| recorded.contains(start))
            };
            if let Some(grammar) =
                crate::oo_body::outer_definition_grammar(keyword, &args, registry)
            {
                for idx in body_indices {
                    let targets: Vec<u32> = (0..=idx).filter_map(target_at).collect();
                    if targets.is_empty() {
                        continue;
                    }
                    sites.matched.extend(targets);
                    if let Some(region) = body_region(idx) {
                        sites.regions.push((region, grammar));
                    }
                }
                continue;
            }
            if let Some(grammar) = registry.get(keyword).and_then(|spec| spec.definition_body)
                && let Some(target) = target_at(0)
                && args
                    .get(1)
                    .is_some_and(|m| crate::oo_body::is_member(grammar, m))
            {
                sites.matched.insert(target);
                sites.spread.push(((cmd, 2), grammar));
                continue;
            }
            pending.extend(body_indices.into_iter().filter_map(body_region));
        }
    }
    sites
}

/// For a `case_list` command whose call is in the single-braced-list shape
/// (`switch $x { pat1 body1 pat2 body2 }`) — exactly one non-option argument
/// remains after `case_list.subject_args` — the source regions of every
/// clause's own body word, skipping the literal `-` Tcl `switch`
/// fall-through marker (not a body of its own).
///
/// Both braced and inline forms are described by the registry. In particular,
/// Expect's flags may precede each inline pattern, so generic body roles alone
/// cannot find its action words.
fn case_list_clause_body_regions(
    source: &str,
    registry: &tcl_registry::CommandRegistry,
    name: &str,
    case_list: &tcl_registry::CaseListSpec,
    args: &[&str],
    cmd: &tcl_compiler::segmenter::SegmentedCommand,
) -> Option<Vec<(usize, usize)>> {
    // Locating and validating the form is the registry's typed case invocation.
    let profile = registry.profile()?;
    let (_, invocation) = registry.case_invocation(
        name,
        args,
        Some(crate::document_context_for_profile(profile).authoring_query()),
    )?;
    if let Some(start) = invocation.inline_clause_start {
        let clauses = case_list.inline_clauses(args, start)?;
        let mut out = Vec::new();
        for clause in clauses {
            let Some(body_index) = clause.body_index else {
                continue;
            };
            let Some(tok) = cmd.argv.get(body_index + 1) else {
                continue;
            };
            let (start, end) = strip_outer_braces(source, tok.span);
            if start < end {
                out.push((start, end));
            }
        }
        return Some(out);
    }
    let i = invocation.clause_list_index?;
    // `args` is 0-based post-command-name; `cmd.texts`/`cmd.argv` are
    // 1-based (index 0 is the command name), so the clause-list word is at
    // `i + 1` in both.
    let (Some(text), Some(tok)) = (cmd.texts.get(i + 1), cmd.argv.get(i + 1).copied()) else {
        return Some(Vec::new());
    };
    let clauses = tcl_compiler::segmenter::flatten_case_list_clauses(
        source,
        text,
        tok,
        case_list,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    let mut out = Vec::new();
    for (_, (body_text, body_tok)) in clauses {
        if body_text != "-" {
            let (start, end) = strip_outer_braces(source, body_tok.span);
            if start < end {
                out.push((start, end));
            }
        }
    }
    Some(out)
}

/// The inner regions of every `[…]` command substitution reachable from a
/// command argument `arg`, as `(start, end)` byte offsets into `source` with
/// the surrounding brackets stripped, for the caller to re-scan.
///
/// A bare `Cmd` arg yields its single bracket-stripped body.  A **bareword or
/// double-quoted** compound word (`"pre [x]"`, `[x]-suf`, `a[x]b`) is merged
/// by the segmenter into one `Esc` token whose embedded substitutions would
/// otherwise be skipped, so its slice is re-lexed and each `[…]` fragment
/// recovered — the same fragment recovery the analyser's `cmd_fragments`
/// performs.  This keeps intra-word `my` / `$obj` dispatch discoverable
/// (references, rename), not only dispatch that is a whole bare argument.
///
/// A braced `Str` word (`{…}`) is left alone: `[…]` inside braces is literal
/// text, not a substitution, so re-lexing it would invent phantom calls.
fn cmd_substitution_regions(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    arg: tcl_lexer::Token,
) -> Vec<(usize, usize)> {
    use tcl_lexer::TokenType;
    if arg.kind == TokenType::Str {
        return Vec::new();
    }
    let start = arg.span.start() as usize;
    // A substitution's span leaves its closing `]` out.
    let end = arg.span.end() as usize;
    let end = end + usize::from(source.as_bytes().get(end) == Some(&b']'));
    let mut regions = Vec::new();
    push_word_substitutions(source, dialect, (start, end), &mut regions);
    regions
}

/// The bodies of the `[…]` written in `source[start..end]`, one word or the
/// index of an array element.
fn push_word_substitutions(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    (start, end): (usize, usize),
    regions: &mut Vec<(usize, usize)>,
) {
    use tcl_lexer::TokenType;
    let Some(word) = source.get(start..end) else {
        return;
    };
    if !word.as_bytes().contains(&b'[') {
        return;
    }
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.grammar);
    let Ok(tokens) =
        tcl_lexer::Lexer::with_source_map(tcl_lexer::SourceMap::new(word), config).tokenise_all()
    else {
        return;
    };
    for token in tokens {
        let (from, to) = (token.span.start() as usize, token.span.end() as usize);
        let Some(text) = word.get(from..to) else {
            continue;
        };
        match token.kind {
            TokenType::Cmd => {
                let whole = tcl_lexer::word_span_at(word, token.span).as_range();
                let closed = whole.len() > 1 && word[whole.clone()].ends_with(']');
                let (inner, to) = (from + 1, whole.end - usize::from(closed));
                if inner < to {
                    regions.push((start + inner, start + to));
                }
            }
            TokenType::Var if !text.starts_with("${") => {
                if let Some(open) = text.find('(') {
                    let index = start + from + open + 1;
                    push_word_substitutions(source, dialect, (index, start + to), regions);
                }
            }
            _ => {}
        }
    }
}

/// Strip a `$name` / `${name}` decoration to the bare variable
/// name.  Returns `None` when the text isn't a `$`-prefixed
/// reference.
pub(crate) fn strip_var_decoration(raw: &str) -> Option<&str> {
    if !raw.starts_with('$') {
        return None;
    }
    // Keep an unclosed `${x` decorated; only a complete `${x}` is a
    // reference to the real variable `x`.
    let inner = tcl_syntax::naming::var_reference(raw);
    if inner.is_empty() { None } else { Some(inner) }
}

/// Read / write kind for a document-highlight span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighlightKind {
    /// The cursor's symbol appears here as a read (`$var`,
    /// command-invocation head, etc.).
    Read,
    /// The cursor's symbol is being assigned / defined here
    /// (a `set` / `variable` / `upvar` write site, a proc
    /// declaration's name span, etc.).
    Write,
    /// The match has no read / write distinction — used for
    /// command-invocation heads whose call semantics aren't
    /// surfaced as read/write by the analyser.
    Text,
}

/// The class-name highlight set at the cursor, or `None` when the cursor is
/// not on one — the class arm of [`document_highlights`], lifted out so the
/// entry point stays a readable dispatch over symbol kinds.
fn class_highlights(
    source: &str,
    line_index: &LineIndex,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
    word: &str,
    resolution: crate::definition::CallResolution<'_>,
) -> Option<Vec<(LspRange, HighlightKind)>> {
    let cursor_off = crate::definition::byte_offset_at(line_index, source, line, character);
    // Declaration-span hit, else the namespace-aware candidate resolution —
    // never a namespace-blind `c.name == word` first-hit scan (the
    // wrong-symbol drift class).
    let (qname, class_def) =
        crate::definition::resolve_class_target_at(analysis, resolution, cursor_off, word)?;
    // Non-variable symbols (procs / classes / methods) highlight as `Text` for
    // both declaration and uses — only variables carry the Write/Read
    // distinction.
    let mut out = vec![(
        span_to_range(source, line_index, class_def.name_span),
        HighlightKind::Text,
    )];
    for span in class_reference_spans(analysis, resolution, qname, class_def) {
        out.push((span_to_range(source, line_index, span), HighlightKind::Text));
    }
    Some(dedup_kinded(out))
}

/// Compute the document-highlight spans for the symbol at the
/// cursor with read / write kinds.
///
/// Variables: `VarDef.definition_span` becomes `Write`; every
/// span in `VarDef.references` becomes `Read`.  Procs and
/// classes: the name span is `Write`; every matching command-
/// invocation head is `Text` (the analyser doesn't currently
/// distinguish read vs write semantics on command-invocation
/// heads, so we conservatively emit `Text`).
#[must_use]
pub fn document_highlights(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<(LspRange, HighlightKind)> {
    document_highlights_in_program(
        source,
        dialect,
        line,
        character,
        analysis,
        crate::definition::CallResolution::document_only(),
    )
}

/// [`document_highlights`] with the caller's whole-program export view
/// attached — the entry point a host with a workspace index should call.
///
/// Highlighting is find-references narrowed to one document, so it must pick
/// the same target: a bare call a live `namespace import -force` shadows is
/// not an occurrence of the local definition, and which definition it *does*
/// reach can only be settled with whole-program export knowledge.
#[must_use]
pub fn document_highlights_in_program(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    resolution: crate::definition::CallResolution<'_>,
) -> Vec<(LspRange, HighlightKind)> {
    let line_index = LineIndex::new(source);

    let byte_offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    // Shared `$ref` gate — see `substituting_var_at_position`.
    if let Some(var_name) = crate::definition::substituting_var_at_position(
        source,
        dialect,
        line,
        character,
        byte_offset,
    ) {
        let Some(var_def) = crate::definition::lookup_var_read_at(
            &analysis.global_scope,
            source,
            dialect,
            byte_offset,
            &var_name,
            analysis.ns_var_global_fallback(),
        ) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(1 + var_def.references.len());
        out.push((
            span_to_range(source, &line_index, var_def.definition_span),
            HighlightKind::Write,
        ));
        // Highlight every alias Tcl treats as one cell (namespace/global
        // aliases and a class instance variable's per-method copies).
        for r in crate::instance_variables::reference_spans(source, dialect, analysis, var_def) {
            out.push((span_to_range(source, &line_index, r), HighlightKind::Read));
        }
        return dedup_kinded(out);
    }
    if let Some(name) = crate::test_symbol::test_name_at(analysis, byte_offset) {
        return crate::test_symbol::occurrences(analysis, name, true)
            .into_iter()
            .map(|(span, defines)| {
                let kind = if defines {
                    HighlightKind::Write
                } else {
                    HighlightKind::Read
                };
                (span_to_range(source, &line_index, span), kind)
            })
            .collect();
    }

    let Some((word, _start, _end)) = find_word_span_at_position(source, line, character) else {
        return Vec::new();
    };

    if let Some(out) = class_highlights(
        source,
        &line_index,
        analysis,
        line,
        character,
        &word,
        resolution,
    ) {
        return out;
    }

    {
        let cursor_off = crate::definition::byte_offset_at(&line_index, source, line, character);
        if let Some((qname, proc_def)) = crate::definition::resolve_proc_target_at(
            analysis, source, cursor_off, &word, resolution,
        ) {
            let mut out = Vec::new();
            out.push((
                span_to_range(source, &line_index, proc_def.name_span),
                HighlightKind::Text,
            ));
            let qname_no_prefix = qname.strip_prefix("::").unwrap_or(qname.as_str());
            for inv in &analysis.command_invocations {
                if inv.name == proc_def.name
                    || inv.name == proc_def.qualified_name
                    || inv.name == qname_no_prefix
                    || inv
                        .resolved_qualified_name
                        .as_deref()
                        .is_some_and(|r| r == proc_def.qualified_name)
                {
                    out.push((
                        span_to_range(source, &line_index, inv.range),
                        HighlightKind::Text,
                    ));
                }
            }
            return dedup_kinded(out);
        }
    }

    // Class-member highlights — re-segment sibling method
    // bodies via `find_class_member_references` and mark the
    // declaration as Write, every call site as Text.
    let cursor_offset = crate::definition::byte_offset_at(&line_index, source, line, character);
    if let Some((decl_span, call_spans)) =
        find_class_member_references(source, dialect, &word, analysis, cursor_offset)
    {
        let mut out = Vec::new();
        out.push((
            span_to_range(source, &line_index, decl_span),
            HighlightKind::Text,
        ));
        for s in call_spans {
            out.push((span_to_range(source, &line_index, s), HighlightKind::Text));
        }
        return dedup_kinded(out);
    }

    Vec::new()
}

/// Deduplicate kinded highlight spans by (start, end) — keeps
/// the highest-kind for each duplicate range.  Write outranks
/// Read which outranks Text, so a span that the analyser
/// records both as a write and as a Read keeps the Write
/// label.
fn dedup_kinded(mut entries: Vec<(LspRange, HighlightKind)>) -> Vec<(LspRange, HighlightKind)> {
    let mut by_key: FxHashMap<(u32, u32, u32, u32), HighlightKind> = FxHashMap::default();
    for (range, kind) in &entries {
        let key = (
            range.start_line,
            range.start_character,
            range.end_line,
            range.end_character,
        );
        let kind = *kind;
        by_key
            .entry(key)
            .and_modify(|existing| {
                if priority(kind) > priority(*existing) {
                    *existing = kind;
                }
            })
            .or_insert(kind);
    }
    let mut seen: FxHashSet<(u32, u32, u32, u32)> = FxHashSet::default();
    entries.retain_mut(|(range, kind)| {
        let key = (
            range.start_line,
            range.start_character,
            range.end_line,
            range.end_character,
        );
        if !seen.insert(key) {
            return false;
        }
        *kind = by_key[&key];
        true
    });
    entries
}

fn priority(kind: HighlightKind) -> u8 {
    match kind {
        HighlightKind::Write => 2,
        HighlightKind::Read => 1,
        HighlightKind::Text => 0,
    }
}

fn span_to_range(source: &str, line_index: &LineIndex, span: tcl_lexer::Span) -> LspRange {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    LspRange {
        start_line: start.line,
        start_character: start.character.get(),
        end_line: end.line,
        end_character: end.character.get(),
    }
}

fn dedup_ranges(ranges: &mut Vec<LspRange>) {
    let mut seen: FxHashSet<(u32, u32, u32, u32)> = FxHashSet::default();
    ranges.retain(|r| {
        let key = (r.start_line, r.start_character, r.end_line, r.end_character);
        seen.insert(key)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    /// The document's command identities take a walk of its whole text, so a
    /// scan of every command reads them once, however many methods there are.
    #[test]
    fn a_method_scan_reads_the_document_identities_once_3552() {
        let methods: Vec<String> = (0..50)
            .map(|i| format!("method m{i} {{}} {{ if {{1}} {{ C target }} }}\n"))
            .collect();
        let methods = methods.concat();
        let source = format!("oo::class create D {{\n{methods}}}\n");
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let analysis = analyse(&source);
        DISPATCH_SCANS.with(|scans| scans.set(0));
        let calls = calls_defined_elsewhere(&source, dialect, &analysis, "target", &|name, _| {
            (name == "::C").then_some(crate::definition::WorkspaceCommand::Other)
        });
        assert_eq!(calls.len(), 50);
        assert_eq!(DISPATCH_SCANS.with(std::cell::Cell::get), 1);
    }

    #[test]
    fn references_reach_the_call_site_from_the_stale_original_in_a_foreach_rename_reinstall_idiom()
    {
        // TP — mirroring the same-file precedent set by
        // `references_reach_the_call_site_from_a_shadowed_duplicate_proc_decl_same_document`:
        // cursor on a superseded declaration resolves by *name*,
        // landing on whichever declaration currently wins under that name
        // — not the stale span the cursor happened to start on. Here the
        // "shadowing" declaration is the `tk/library/accessibility.tcl`
        // rename-and-reinstall idiom's own per-element wrapper, reached only
        // by simulating each literal `foreach`
        // element rather than by a second textual `proc` statement.
        let src = "proc button {args} {return orig_button}\n\
                   proc entry {args} {return orig_entry}\n\
                   namespace eval ::tk::accessible {\n    \
                   foreach wtype {button entry} {\n        \
                   rename ::$wtype ::tk::accessible::orig_$wtype\n        \
                   proc ::$wtype {args} {return wrapped}\n    \
                   }\n\
                   }\n\
                   set r1 [button .b1]\n\
                   set r2 [entry .e1]\n";
        let analysis = analyse(src);
        // Cursor on the STALE original `proc button` declaration (line 0).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&5), "winning wrapper decl missing: {refs:?}");
        assert!(lines.contains(&8), "call site missing: {refs:?}");
    }

    #[test]
    fn references_reach_a_method_return_captured_dispatch_site() {
        // `b` is typed only by the object-type lattice (`set b [$a make]`, the
        // method-return edge) — the analyser's `instance_classes` never binds
        // it, so only the lattice reading lets Find References reach the `$b
        // greet` site that semantic tokens and hover resolve.
        let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                   oo::class create B { method greet {} { ::return \"hi\" } }\n\
                   set a [A new]\n\
                   set b [$a make]\n\
                   $b greet\n";
        let analysis = analyse(src);
        assert!(
            !analysis.instance_classes.contains_key("b"),
            "premise: the analyser walk alone must not bind `b` \
             (instance_classes: {:?})",
            analysis.instance_classes
        );
        // Cursor on the `greet` declaration (line 1, col 29).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            29,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&4),
            "the lattice-typed `$b greet` call site is missing: {refs:?}"
        );
        // …and from the call site itself, the declaration answers back.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            4,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&1),
            "references from the call site must reach the declaration: {refs:?}"
        );
    }

    #[test]
    fn references_skip_a_same_named_untyped_variable_in_another_scope() {
        // FP guard for the lattice half of the scan: the lattice types `b`
        // inside `::mk` only (`by_scope`); a same-named integer in `::other`
        // must not become a reference — the scope-keyed map is exactly what
        // stops the bare-name collision.
        let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                   oo::class create B { method greet {} { ::return \"hi\" } }\n\
                   proc mk {} { set a [A new]\n  set b [$a make]\n  $b greet }\n\
                   proc other {} { set b 7\n  $b greet }\n";
        let analysis = analyse(src);
        // Cursor on the `greet` declaration (line 1, col 29).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            29,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&4),
            "the lattice-typed site inside ::mk is missing: {refs:?}"
        );
        assert!(
            !lines.contains(&6),
            "::other's `b` is an untyped integer; its `$b greet` must not be \
             a reference: {refs:?}"
        );
    }

    #[test]
    fn references_to_proc_include_decl_and_calls() {
        let src = "proc greet {} {}\ngreet\ngreet\n";
        let analysis = analyse(src);
        // Cursor on the first `greet` reference (line 1).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            2,
            &analysis,
            true,
        );
        assert!(refs.len() >= 2, "expected decl + call sites: {refs:?}");
        // First entry is the declaration on line 0.
        assert_eq!(refs[0].start_line, 0);
    }

    #[test]
    fn references_include_wildcard_imported_bareword_call_same_document() {
        // TP (same-document) — a wildcard `namespace
        // import ::Foo::*` reaches an exported proc via a bare call with no
        // real command recorded at any of the call's own candidate names,
        // so `invocation_references_named`'s ordinary rule can never catch
        // it; `proc_reference_spans` ORs in
        // `invocation_references_via_wildcard_import` for exactly this
        // case.
        let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
        let analysis = analyse(src);
        // Cursor on the `bar` declaration (line 1, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            lines.contains(&5),
            "wildcard-imported bareword call site missing: {refs:?}"
        );
    }

    #[test]
    fn references_keep_a_wildcard_imported_call_after_a_later_export_clear() {
        // TP, direction A — the import bound `p` while `::src`
        // still exported it; the later `namespace export -clear` does not
        // revoke that alias (oracle tclsh 8.6.14/9.0.4: `::dst::p` still
        // runs, `info commands ::dst::*` still lists it). Without the
        // per-import-site snapshot the export gate reads the *final* export
        // set — which the `-clear` has emptied — and find-references silently
        // drops this real call site.
        let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n    p\n}\nnamespace eval src {\n    namespace export -clear\n}\n";
        let analysis = analyse(src);
        // Cursor on the `p` declaration (line 1, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            lines.contains(&6),
            "the imported call site must survive a later `-clear`: {refs:?}"
        );
    }

    #[test]
    fn references_exclude_a_wildcard_imported_call_the_import_predates_the_export_of() {
        // FP guard (CRITICAL), direction B — `::src` exports `p`
        // only *after* `::dst` imported `::src::*`, so real Tcl never binds
        // `::dst::p` at all (oracle: `invalid command name "::dst::p"`) and
        // the bare `p` inside `::dst` is not a call to `::src::p`. Reading
        // the final export set would report it as one.
        let src = "namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n    p\n}\nnamespace eval src {\n    namespace export p\n}\n";
        let analysis = analyse(src);
        // Cursor on the `p` declaration (line 1, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            !lines.contains(&5),
            "an export written after the import must not make the bare call a \
             reference: {refs:?}"
        );
    }

    #[test]
    fn references_drop_a_call_after_a_namespace_forget() {
        // TN, the `namespace forget` behaviour — the alias the import installed is
        // gone by the time the second `p` runs (oracle: `invalid command
        // name "p"`), so that call is not a reference to `::src::p`. The
        // call *before* the forget still is.
        let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n    p\n    namespace forget ::src::p\n    p\n}\n";
        let analysis = analyse(src);
        // Cursor on the `p` declaration (line 1, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            lines.contains(&6),
            "the call before the forget is still a reference: {refs:?}"
        );
        assert!(
            !lines.contains(&8),
            "the call after the forget reaches no command: {refs:?}"
        );
    }

    #[test]
    fn references_drop_a_conflicting_unforced_imports_call_site() {
        // FP guard (CRITICAL), the import-conflict behaviour — `::dst` already has
        // its own `p`, so the non-`-force` import errors and installs
        // nothing (oracle: `can't import command "p": already exists`, and
        // `namespace origin ::dst::p` → `::dst::p`). The bare `p` inside
        // `::dst` runs the *local* proc and is not a reference to `::src::p`.
        let src = "namespace eval src {\n    proc p {} { return SRC }\n    namespace export p\n}\nnamespace eval dst {\n    proc p {} { return LOCAL }\n    namespace import ::src::*\n    p\n}\n";
        let analysis = analyse(src);
        // Cursor on `::src::p`'s declaration (line 1, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            !lines.contains(&7),
            "a failed import makes no call site of the source: {refs:?}"
        );
    }

    #[test]
    fn references_include_a_forced_imports_call_site() {
        // TP, the other half of the row above — with `-force` the import
        // replaces the local `p`, so the bare call *is* a reference to
        // `::src::p` (oracle: `namespace origin ::dst::p` → `::src::p`).
        let src = "namespace eval src {\n    proc p {} { return SRC }\n    namespace export p\n}\nnamespace eval dst {\n    proc p {} { return LOCAL }\n    namespace import -force ::src::*\n    p\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&7),
            "a `-force` import makes the bare call a reference to the source: {refs:?}"
        );
    }

    #[test]
    fn references_include_a_call_through_an_import_chain() {
        // TP, the import-chain behaviour — `::A` imports `::B::*`, `::B`
        // imported `::C::*` and re-exported; the bare `p` in `::A` runs
        // `::C::p` (oracle: `namespace origin ::A::p` → `::C::p`), so it is
        // a reference to it. The middle hop is in no `all_procs`, so a
        // single-hop walk finds nothing.
        let src = "namespace eval C {\n    proc p {} { return CP }\n    namespace export p\n}\nnamespace eval B {\n    namespace import ::C::*\n    namespace export p\n}\nnamespace eval A {\n    namespace import ::B::*\n    p\n}\n";
        let analysis = analyse(src);
        // Cursor on `::C::p`'s declaration (line 1, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            lines.contains(&10),
            "the chained bare call is a reference to ::C::p: {refs:?}"
        );
    }

    #[test]
    fn references_include_bare_call_to_a_proc_installed_into_oo_helpers() {
        // A proc
        // installed directly into `::oo::Helpers` (the documented "TclOO
        // Tricks" idiom — nico-robert/ticklecharts installs `classvar` /
        // `callback` this way) becomes bare-callable from every TclOO
        // method body in the program via TclOO's own fixed runtime
        // namespace path. tclsh9.0/8.6 both prove the bare `classvar hits`
        // call genuinely dispatches to `::oo::Helpers::classvar` —
        // find-references must reach it, not just the declaration.
        let src = "proc ::oo::Helpers::classvar {name} {\n    set ns [uplevel 1 {my getONSClass}]\n    tailcall namespace upvar $ns $name $name\n}\noo::class create Counter {\n    variable _label\n    constructor {label} { set _label $label }\n    method getONSClass {} { return [self class] }\n    method bump {} {\n        classvar hits\n        incr hits\n        return \"$_label:$hits\"\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on the `classvar` declaration (line 0, col 20).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            20,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(
            lines.contains(&9),
            "the bare classvar call site inside the method body is missing: {refs:?}"
        );
    }

    #[test]
    fn references_exclude_a_top_level_bare_call_with_the_same_name_as_an_oo_helpers_proc() {
        // FP guard: a bare call outside any TclOO
        // method body must not be treated as reaching a proc installed in
        // `::oo::Helpers` — real tclsh raises "invalid command name" there
        // (`::oo::Helpers` is on a *method body's* runtime namespace path
        // only, never the global one) — only a call genuinely inside a
        // method body's own runtime namespace path does.
        let src = "proc ::oo::Helpers::classvar {name} {}\nclassvar hits\n";
        let analysis = analyse(src);
        // Cursor on the `::oo::Helpers::classvar` declaration (line 0, col 20).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            20,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(
            lines,
            vec![0],
            "a top-level bare call outside any method body must not be linked: {refs:?}"
        );
    }

    #[test]
    fn references_from_in_proc_global_alias_reach_the_callers_canonical_set() {
        // Reduces the real `isEqual`/`tolComp` shape from
        // nico-robert/pix's test/data_b64.test — a proc aliases a top-level
        // cell via `global`, and the caller overrides it via a plain `set
        // ::name` before invoking the proc. tclsh proves `tolComp` (via
        // `global`) and `::tolComp` (the caller's `set`) are the identical
        // storage cell. Querying from the in-proc `$tolComp` read must reach
        // the caller's `set ::tolComp`: `collect_alias_spans` on its own finds
        // *other aliases* of the same target, never the target's own canonical
        // (non-aliased) declaration.
        let src =
            "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
        let analysis = analyse(src);
        // Cursor on the `$tolComp` read inside the proc (line 2, col 14).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            14,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&1),
            "the `global tolComp` decl itself must still be present: {refs:?}"
        );
        assert!(
            lines.contains(&2),
            "the in-proc $tolComp read must still be present: {refs:?}"
        );
        assert!(
            lines.contains(&4),
            "the caller's canonical `set ::tolComp 0.05` must now be reached: {refs:?}"
        );
    }

    #[test]
    fn references_from_the_callers_canonical_set_reach_the_in_proc_global_alias() {
        // The reverse direction of the test above: querying from the caller's
        // own `set ::tolComp` must not return only its own 2 spans (decl + any
        // top-level reads) and miss every in-proc `global tolComp` occurrence,
        // which is what a plain `set` — with no `link_target` of its own to
        // search alias records by — would otherwise do.
        let src =
            "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
        let analysis = analyse(src);
        // Cursor on the `set ::tolComp` declaration (line 4, col 8, inside
        // "tolComp" — `set ::tolComp 0.05` has "tolComp" starting at col 6).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            8,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&4),
            "the caller's own decl must still be present: {refs:?}"
        );
        assert!(
            lines.contains(&1),
            "the in-proc `global tolComp` decl must now be reached: {refs:?}"
        );
        assert!(
            lines.contains(&2),
            "the in-proc $tolComp read must now be reached: {refs:?}"
        );
    }

    #[test]
    fn references_unify_global_alias_and_canonical_set_when_the_set_is_unqualified() {
        // A second repro: an *unqualified* `set tolComp
        // 0.05` at global scope reproduces the identical split, ruling out
        // the `::`-prefix as the sole cause — `set`'s binding never
        // calls `set_var_link_target` regardless of how the name is spelled,
        // so the shape is the same either way.
        let src =
            "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset tolComp 0.05\nuse\n";
        let analysis = analyse(src);
        // Cursor on the unqualified `set tolComp` declaration (line 4, col 6).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&4), "the caller's own decl: {refs:?}");
        assert!(
            lines.contains(&1),
            "the in-proc `global tolComp` decl must be reached even from an unqualified set: {refs:?}"
        );
        assert!(
            lines.contains(&2),
            "the in-proc $tolComp read must be reached even from an unqualified set: {refs:?}"
        );
    }

    #[test]
    fn references_do_not_conflate_unrelated_same_named_cells_in_different_namespaces() {
        // FP guard: the canonical-cell fold-in must
        // still be exact-qualified-name matched — two unrelated top-level
        // `tolComp` cells living in different namespaces, neither aliasing
        // the other, must never be unioned together just because they share
        // a bare name.
        let src = "namespace eval A {\n    variable tolComp 1\n}\nnamespace eval B {\n    variable tolComp 2\n}\n";
        let analysis = analyse(src);
        // Cursor on `A::tolComp`'s declaration (line 1, col 13).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            13,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(
            lines,
            vec![1],
            "an unrelated same-named cell in a different namespace must not be pulled in: {refs:?}"
        );
    }

    #[test]
    fn references_for_a_multi_list_foreach_second_varlist_now_reach_every_use() {
        // Unless the first loop's own `name` (the second varList of `foreach
        // dirName {...} name {...} {...}`) is bound, `references()` from *any*
        // use inside the first loop's body falls through to whatever *other*
        // same-named `VarDef` exists anywhere in the flat top-level scope
        // — here, a second, later, textually unrelated `foreach name
        // {...}` — returning only that second loop's own 2 spans and
        // omitting every actual first-loop span, including the query site
        // itself. `foreach` (like `if`/`set`) introduces no new analyser
        // scope (correctly modelling Tcl's lack of block scoping), so at
        // the top level these two loops' `name` genuinely share one global
        // storage cell — same as any two sequential top-level `set name
        // ...` statements — so the correct reference set spans
        // *both* loops, not just the first: the bug was under-reporting
        // (missing the first loop's spans entirely), not over-reporting.
        let src = "foreach dirName {src src {src core}} name {alpha beta gamma} {\n    puts \"$dirName $name\"\n    if {$name eq \"pixutils\"} { puts skip }\n}\nforeach name {examples color changes} {\n    puts $name.ruff\n}\n";
        let analysis = analyse(src);
        // Cursor on the first loop's own `$name` read (line 1, col 21) —
        // the exact query shape the finding's own repro used.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            21,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(
            lines.contains(&0),
            "the first loop's own `name` decl (line 0) must no longer be missing: {refs:?}"
        );
        assert!(
            lines.contains(&1),
            "the query site itself (line 1): {refs:?}"
        );
        assert!(
            lines.contains(&2),
            "the first loop's other in-body use (line 2): {refs:?}"
        );
        assert!(
            lines.contains(&4) && lines.contains(&5),
            "the second loop shares the same global cell (no block scoping) so its spans stay unified too: {refs:?}"
        );
    }

    #[test]
    fn references_do_not_include_unexported_sibling_wildcard_call_same_document() {
        // FP guard — the unexported sibling must not surface as a reference
        // through the wildcard import either.
        let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    proc other {} { return 2 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nother\n";
        let analysis = analyse(src);
        // Cursor on the `other` declaration (line 2, col 9).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            9,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(lines, vec![2], "only the declaration itself: {refs:?}");
    }

    #[test]
    fn references_reach_the_call_site_from_a_shadowed_duplicate_proc_decl_same_document() {
        // TN-shaped guard: `resolve_proc_target_at`'s own fallback resolves
        // the word text via ordinary namespace lookup when the direct
        // declaration-span match misses, landing on the current winner
        // regardless of which occurrence's span the cursor sits on.  Pinned so
        // the cross-document tier cannot change this same-document answer.
        let src = "proc List2array {lst} { return ONE }\nproc List2array {lst} { return TWO }\nList2array x\n";
        let analysis = analyse(src);
        // Cursor on the SHADOWED (first) declaration (line 0, col 6).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "winning decl missing: {refs:?}");
        assert!(lines.contains(&2), "call site missing: {refs:?}");
    }

    #[test]
    fn references_include_the_renames_own_old_word() {
        // TP — `rename OLD NEW`'s own
        // `OLD` word is a genuine reference to the proc it names
        // (tclsh9.0/8.6-verified: `rename` requires `OLD` to exist,
        // "can't rename ...: command doesn't exist" otherwise) — the real
        // corpus shape is a tcltest `-setup`/`-body`/`-cleanup` idiom
        // (georgtree_tclopt test/arbitaryTest.tcl:46/113's `proc gaussfunc`
        // / `rename gaussfunc ""`). Go-to-definition/hover resolve this token
        // through their own cursor-token walk; if `references` missed it, a
        // rename built on the same list would leave the occurrence pointing at
        // a now-nonexistent command — a passing tcltest then crashes with
        // "can't delete ...: command doesn't exist" purely from applying the
        // LSP's own rename edit.
        let src = "proc helperFunc {x} { return [expr {$x * 2}] }\nhelperFunc 21\nrename helperFunc \"\"\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(lines.contains(&1), "call site missing: {refs:?}");
        assert!(
            lines.contains(&2),
            "rename's own OLD word missing: {refs:?}"
        );
    }

    #[test]
    fn references_do_not_include_the_renames_new_word() {
        // FP guard — `rename OLD NEW`'s `NEW` word is not itself a
        // reference to `OLD`'s proc; only `OLD` is. A bare later call to
        // `NEW` reaches the target through the rename *link* (a
        // cross-document concern — see `workspace_index.rs`'s
        // `rename_new_name_call_site_references_the_old_command`), not
        // through this same-document text-reference scan.
        let src = "proc helperFunc {x} { return [expr {$x * 2}] }\nrename helperFunc renamedFunc\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(lines, vec![0, 1], "{refs:?}");
    }

    #[test]
    fn references_include_unbraced_if_body_bareword_call() {
        // TP — `if {$cond} mymod::foo` (an unbraced if-then body — a single,
        // statically-known bareword, valid Tcl and used ~50 times in the
        // nico-robert_ticklecharts corpus this way) is invisible to
        // `command_invocations` whenever `analyse_body` recurses only a braced
        // (`Str`-kind) body, and `references` from the
        // declaration then misses it — go-to-definition and hover
        // still found it (they resolve independently off the cursor
        // token), producing a dangerous asymmetry: a `rename` built on
        // this same list would silently miss rewriting the call site.
        let src = "proc foo {} { return 1 }\nif {1} foo\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(
            lines.contains(&1),
            "unbraced if-body call site missing: {refs:?}"
        );
    }

    #[test]
    fn references_include_unbraced_uplevel_body_bareword_call() {
        // TP — same root cause, the finding's other confirmed shape:
        // `uplevel 1 mymod::qux` (unbraced). `handle_uplevel_command`
        // itself only handles a braced body and otherwise falls through
        // to the same generic `ArgRole::Body` dispatch this fix covers.
        let src = "proc qux {} { return 1 }\nproc caller {} { uplevel 1 qux }\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(
            lines.contains(&1),
            "unbraced uplevel-body call site missing: {refs:?}"
        );
    }

    #[test]
    fn references_resolve_a_constant_var_body_through_its_real_value_not_its_literal_text() {
        // Was an FP guard against treating `$cb` as a static call to a
        // command literally *named* `$cb` — that concern still holds (this
        // test's own name reflects it), but real tclsh9.0/8.6-verified
        // behaviour is that `if {1} $cb` (a bare-`$var` `if`-body, evaluated
        // as a script exactly like `eval`/`uplevel`'s bodies) genuinely
        // calls `foo` when `$cb` holds that constant value — printing
        // "CALLED" for a `proc foo {} { puts CALLED }`. The analyser wires up
        // exactly this dispatch (`dispatch_one_body_argument`'s
        // `TokenType::Var` branch, generic across every `ArgRole::Body`
        // argument, not just `eval`/`uplevel`'s), so `foo`'s own reference
        // set correctly grows to include this call site — the failure mode
        // this test now guards is a *literal* `$cb`-named command
        // reference ever appearing, which never happens (there is no such
        // command in `all_procs` to resolve to).
        let src = "proc foo {} { return 1 }\nset cb foo\nif {1} $cb\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(
            lines.contains(&2),
            "`if {{1}} $cb` really does dispatch to `foo` (tclsh9.0/8.6-verified) \
             and must be found: {refs:?}"
        );
    }

    #[test]
    fn references_exclude_decl_when_flag_false() {
        let src = "proc greet {} {}\ngreet\n";
        let analysis = analyse(src);
        let with_decl = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            2,
            &analysis,
            true,
        );
        let without_decl = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            2,
            &analysis,
            false,
        );
        assert!(with_decl.len() > without_decl.len());
    }

    #[test]
    fn references_to_unknown_word_empty() {
        let src = "puts hello\n";
        let analysis = analyse(src);
        assert!(
            references(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                0,
                6,
                &analysis,
                true
            )
            .is_empty()
        );
    }

    #[test]
    fn ensemble_subcommand_references_include_decl_and_both_call_sites() {
        // TP — references on an ensemble subcommand call
        // site must return the target proc's declaration plus every call
        // site — proves the automatic pickup via
        // `proc_reference_spans`/`invocation_references_named`'s
        // `resolved_qualified_name` matching, not just a single hardcoded
        // case.
        let src = "namespace eval ::e {\n    namespace ensemble create -map {\n        foo ::e::Foo\n    }\n}\nproc ::e::Foo {args} { return \"foo: $args\" }\n\nputs [e foo bar]\nputs [e foo baz]\n";
        let analysis = analyse(src);
        // Cursor on "foo" in the first call site (0-based line 7, col 8).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            7,
            8,
            &analysis,
            true,
        );
        // decl + the `-map`'s own target-text reference (line 2, pre-existing
        // — needed so renaming the proc also updates the map entry) + both
        // nested-`[...]` call sites.
        assert_eq!(
            refs.len(),
            4,
            "expected decl + map entry + 2 call sites: {refs:?}"
        );
        assert_eq!(refs[0].start_line, 5, "declaration: {refs:?}");
        assert!(
            refs.iter().any(|r| r.start_line == 2),
            "expected the -map target-text reference: {refs:?}",
        );
        assert!(
            refs.iter().any(|r| r.start_line == 7) && refs.iter().any(|r| r.start_line == 8),
            "expected both call sites: {refs:?}",
        );
    }

    /// The analyser's own dispatch recording resolves the
    /// subcommand the way the ensemble does, so an **abbreviated** call site
    /// is a reference too. Oracle (tclsh 8.6.16 / 9.0.4): with `-map {foo
    /// ::e::Foo}` and the default `-prefixes 1`, `e fo` returns `foo: bar`.
    #[test]
    fn ensemble_abbreviated_dispatch_is_a_reference_to_the_target() {
        let src = "namespace eval ::e {\n    namespace ensemble create -map {\n        foo ::e::Foo\n    }\n}\nproc ::e::Foo {args} { return \"foo: $args\" }\nproc caller {} {\n    return [e fo bar]\n}\n";
        let analysis = analyse(src);
        // Cursor on the declaration of ::e::Foo (0-based line 5).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            5,
            11,
            &analysis,
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 7),
            "expected the abbreviated call site inside the proc body: {refs:?}",
        );
    }

    /// The `-prefixes 0` counterpart: prefix matching is off, so the
    /// abbreviated word is a plain unknown subcommand and must NOT be
    /// recorded as a dispatch reference. Oracle: `g fo` errors
    /// `unknown subcommand "fo": must be foo`.
    #[test]
    fn prefixless_ensemble_abbreviation_is_not_a_reference() {
        let src = "namespace eval ::g {\n    namespace ensemble create -map {\n        foo ::g::Foo\n    } -prefixes 0\n}\nproc ::g::Foo {args} { return G }\nproc caller {} {\n    return [g fo bar]\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            5,
            11,
            &analysis,
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 7),
            "a -prefixes 0 ensemble must not resolve the abbreviation: {refs:?}",
        );
    }

    /// The ensemble is created by
    /// `namespace ensemble create -map` inside a proc declared with a
    /// fully-qualified name at top level, with no enclosing `namespace eval`,
    /// so it homes to `::app::widget`. Both reference directions must reach
    /// the dispatch call site: from the mapped target's declaration, and from
    /// the call site itself.
    ///
    /// Oracle (tclsh 8.6.16 and 9.0.4, identical): the script prints `shown`,
    /// so `::app::widget show` really does dispatch to `::app::widget::Show`.
    ///
    /// Go-to-definition already answered this (it resolves on demand against
    /// the finished analysis); references enumerate recorded invocations, and
    /// the invocation was missing. The analyser fix is what supplies it — this
    /// pins that the reference provider consumes it from both cursor
    /// positions and returns the *same* answer for each.
    #[test]
    fn ensemble_subcommand_references_reach_the_call_site_through_a_qualified_proc_923_idx85() {
        let src = "namespace eval ::app::widget {\n    variable state 0\n}\n\
                   proc ::app::widget::Setup {} {\n    \
                   namespace ensemble create -map {\n        \
                   show      ::app::widget::Show\n    }\n}\n\
                   proc ::app::widget::Show {} { puts \"shown\" }\n\
                   ::app::widget::Setup\n\
                   puts [::app::widget show]\n";
        let analysis = analyse(src);
        // Line 8 is `proc ::app::widget::Show …`; `Show` starts at column 20.
        let from_decl = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            8,
            21,
            &analysis,
            true,
        );
        // Line 10 is `puts [::app::widget show]`; `show` starts at column 20.
        let from_call = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            10,
            21,
            &analysis,
            true,
        );
        let lines = |refs: &[LspRange]| -> Vec<u32> {
            let mut l: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
            l.sort_unstable();
            l
        };
        assert!(
            lines(&from_decl).contains(&10),
            "the `::app::widget show` dispatch is missing from the declaration's \
             reference set: {from_decl:?}",
        );
        assert!(
            lines(&from_decl).contains(&8),
            "the declaration itself is missing: {from_decl:?}",
        );
        assert_eq!(
            lines(&from_call),
            lines(&from_decl),
            "both query directions must agree: {from_call:?} vs {from_decl:?}",
        );
    }

    /// TN for the above — a `-map` whose value is computed gives no `show ->
    /// ::app::widget::Show` fact, so the dispatch site stays unattributed. One
    /// that `[list …]` or `[dict create …]` builds from literal words does.
    #[test]
    fn a_dynamic_ensemble_map_yields_no_call_site_reference_923_idx85() {
        for (map, known) in [
            ("$map", false),
            ("[build ::app::widget::Show]", false),
            ("[list show [pick ::app::widget::Show]]", false),
            ("[list show ::app::widget::Show]", true),
            ("[dict create show ::app::widget::Show]", true),
        ] {
            let src = format!(
                "proc ::app::widget::Setup {{map}} {{\n    \
                 namespace ensemble create -map {map}\n}}\n\
                 proc ::app::widget::Show {{}} {{}}\n\
                 ::app::widget::Setup x\n\
                 ::app::widget show\n"
            );
            let analysis = analyse(&src);
            // Cursor on `Show` in its declaration (line 3, column 20).
            let refs = references(
                &src,
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                3,
                21,
                &analysis,
                true,
            );
            assert_eq!(
                refs.iter().any(|r| r.start_line == 5),
                known,
                "{map}: {refs:?}"
            );
        }
    }

    #[test]
    fn method_references_include_next_dispatch() {
        // `Sub::greet`'s body invokes the super via `next`; that dispatch
        // reaches `Base::greet` (tclsh 8.6.18 / 9.0.4: `[[Sub new] greet]`
        // runs Base's body), so it is a reference to `Base::greet` and never
        // to the enclosing `Sub::greet` (#2596 — this test used to pin the
        // `next` on the enclosing method).
        let src = "oo::class create Base {\n    method greet {} {}\n}\noo::class create Sub {\n    superclass Base\n    method greet {} { next }\n}\n";
        let analysis = analyse(src);
        let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let is_next = |r: &LspRange| r.start_line == 5 && r.start_character > 15;
        // Cursor on `greet` in Base's declaration (line 1).
        let base = references(src, profile, 1, 13, &analysis, true);
        assert!(
            base.iter().any(is_next),
            "expected the `next` dispatch among Base::greet's refs: {base:?}",
        );
        // Cursor on `greet` in Sub's declaration (line 5).
        let sub = references(src, profile, 5, 13, &analysis, true);
        assert!(
            !sub.iter().any(is_next),
            "`next` must not be credited to the enclosing Sub::greet: {sub:?}",
        );
    }

    // Constructor / destructor next-chain references.

    #[test]
    fn constructor_next_chain_reference_from_direct_subclass() {
        // `Sub`'s constructor calls plain `next`, chaining to `Base`'s —
        // cursor on `Base`'s own `constructor` keyword must surface that
        // chain as a reference.
        let src = "oo::class create Base {\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n    constructor {} { next }\n}\n";
        let analysis = analyse(src);
        // `constructor` keyword on line 1, col 4.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            true,
        );
        // decl (line 1) + the `next` call site (line 5).
        assert_eq!(refs.len(), 2, "{refs:?}");
        assert!(refs.iter().any(|r| r.start_line == 5), "{refs:?}");
    }

    #[test]
    fn constructor_next_chain_reference_skips_non_overriding_subclass() {
        // `Sub` inherits `Base`'s constructor outright (declares none of its
        // own) — nothing to chain, so `Base`'s constructor stays unreferenced.
        let src = "oo::class create Base {\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            false,
        );
        assert!(refs.is_empty(), "{refs:?}");
    }

    #[test]
    fn constructor_next_chain_reference_not_counted_without_next() {
        // `Sub` declares its own constructor but never calls `next` — a
        // legitimate full override, not a chain.
        let src = "oo::class create Base {\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n    constructor {} { set x 1 }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            false,
        );
        assert!(refs.is_empty(), "{refs:?}");
    }

    #[test]
    fn constructor_next_chain_reference_skips_ancestor_with_no_own_constructor() {
        // `Mid` declares no constructor of its own; `Sub`'s `next` must
        // still reach `Base` (the actual MRO-effective provider), not `Mid`.
        let src = "oo::class create Base {\n    constructor {} { }\n}\noo::class create Mid {\n    superclass Base\n}\noo::class create Sub {\n    superclass Mid\n    constructor {} { next }\n}\n";
        let analysis = analyse(src);
        // `Base`'s constructor (line 1) picks up the chain.
        let base_refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            false,
        );
        assert_eq!(base_refs.len(), 1, "{base_refs:?}");
        assert_eq!(base_refs[0].start_line, 8, "{base_refs:?}");
    }

    #[test]
    fn constructor_next_chain_reference_via_nextto_explicit_target() {
        // `nextto Grandparent` jumps past `Base` even though `Base` also has
        // an effective constructor — only `Grandparent` picks up a reference.
        let src = "oo::class create Grandparent {\n    constructor {} { }\n}\noo::class create Base {\n    superclass Grandparent\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n    constructor {} { nextto Grandparent }\n}\n";
        let analysis = analyse(src);
        let grandparent_refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            false,
        );
        assert_eq!(grandparent_refs.len(), 1, "{grandparent_refs:?}");
        let base_refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            6,
            &analysis,
            false,
        );
        assert!(base_refs.is_empty(), "{base_refs:?}");
    }

    #[test]
    fn constructor_next_chain_reference_via_braced_nextto_target() {
        // `nextto {Grandparent}` (a
        // braced target, functionally identical to the bare form) must
        // resolve exactly like `constructor_next_chain_reference_via_nextto_explicit_target`'s
        // bare `nextto Grandparent` — the decoded word, not the raw
        // delimited span, is what gets resolved against the class map.
        let src = "oo::class create Grandparent {\n    constructor {} { }\n}\noo::class create Base {\n    superclass Grandparent\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n    constructor {} { nextto {Grandparent} }\n}\n";
        let analysis = analyse(src);
        let grandparent_refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            false,
        );
        assert_eq!(grandparent_refs.len(), 1, "{grandparent_refs:?}");
        let base_refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            6,
            &analysis,
            false,
        );
        assert!(base_refs.is_empty(), "{base_refs:?}");
    }

    #[test]
    fn destructor_next_chain_reference_from_direct_subclass() {
        let src = "oo::class create Base {\n    destructor { }\n}\noo::class create Sub {\n    superclass Base\n    destructor { next }\n}\n";
        let analysis = analyse(src);
        // `destructor` keyword on line 1, col 4.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            5,
            &analysis,
            true,
        );
        assert_eq!(refs.len(), 2, "{refs:?}");
        assert!(refs.iter().any(|r| r.start_line == 5), "{refs:?}");
    }

    #[test]
    fn constructor_shadowed_by_a_later_redeclaration_has_no_references() {
        // `oo::configurable` allows several constructors; only the last is
        // ever effective. A cursor on the shadowed first one resolves to
        // nothing (it has no reference story worth surfacing).
        let src = "oo::class create C {\n    constructor {} { }\n    constructor {} { }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            true,
        );
        assert!(refs.is_empty(), "{refs:?}");
    }

    #[test]
    fn constructor_keyword_resolves_its_own_next_chain_even_with_a_same_named_method() {
        // A class can also declare a
        // `method` literally named `constructor` — an independent, ordinary
        // member sharing a name with the special keyword form. A cursor on
        // the special `constructor` keyword must still resolve its own
        // next-chain story, not fall through to the unrelated same-named
        // method's (ordinary) references.
        let src = "oo::class create Base {\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n    constructor {} { next }\n    method constructor {} { }\n}\n";
        let analysis = analyse(src);
        // `Base`'s `constructor` keyword, line 1.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
            false,
        );
        assert_eq!(
            refs.len(),
            1,
            "must resolve the next-chain, not the unrelated same-named method: {refs:?}"
        );
        assert_eq!(refs[0].start_line, 5, "{refs:?}");
    }

    #[test]
    fn references_to_var_includes_definition_and_uses() {
        let src = "set x 1\nputs $x\nputs $x\n";
        let analysis = analyse(src);
        // Cursor on `$x` first reference.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            7,
            &analysis,
            true,
        );
        // The analyser may or may not record the literal `$x`
        // as a reference depending on lowering; at minimum the
        // declaration should land in the result list.
        assert!(!refs.is_empty(), "{refs:?}");
        assert!(refs.iter().any(|r| r.start_line == 0));
    }

    #[test]
    fn references_from_proc_param_bareword_declaration_include_every_use() {
        // TP — a cursor on a proc parameter's own bareword name (not a
        // `$`-prefixed read) must return the same reference set a query from
        // any `$name` read resolves.
        let src = "proc greet {name} { return $name }\ngreet hi\n";
        let analysis = analyse(src);
        // Cursor on `name` inside the parameter list (col 12-16).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            13,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(
            lines.contains(&0) && refs.len() >= 2,
            "read missing: {refs:?}"
        );
    }

    #[test]
    fn references_from_catch_resultvar_bareword_include_the_original_declaration() {
        // TP — the finding's other confirmed shape: a `catch script name`
        // result-var reuses an existing variable; a cursor placed on its
        // own bareword token must still surface the full reference set,
        // including the original declaration.
        let src = "proc resolveSwitch {name def} {\n    catch {foo} name\n    return $name\n}\n";
        let analysis = analyse(src);
        // Cursor on the catch result-var `name` (line 1, col 16-20).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            17,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "original decl missing: {refs:?}");
        assert!(
            lines.contains(&2),
            "the later `$name` read missing: {refs:?}"
        );
    }

    // read/write distinction

    #[test]
    fn document_highlights_var_records_write_at_definition() {
        let src = "set x 1\nputs $x\n";
        let analysis = analyse(src);
        // Cursor inside `$x`.
        let highlights = document_highlights(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            7,
            &analysis,
        );
        // The defining `set x` span should be tagged Write.
        let writes: Vec<_> = highlights
            .iter()
            .filter(|(_, k)| *k == HighlightKind::Write)
            .collect();
        assert!(
            !writes.is_empty(),
            "expected at least one Write for `set x 1`; got {highlights:?}",
        );
        // The Write should be on line 0 (the `set` line).
        assert!(
            writes.iter().any(|(r, _)| r.start_line == 0),
            "expected Write on line 0; got {highlights:?}",
        );
    }

    #[test]
    fn document_highlights_var_read_kind_is_correctly_tagged() {
        // The kind-tagging contract: every span in
        // `VarDef.references` becomes Read; the definition
        // span becomes Write.  Whether the analyser actually
        // populates `references` for a given source depends
        // on its body-walk heuristics (single-arg `set x`
        // reads are tracked, `$x` substitutions in arg
        // positions are not).  This
        // test injects a synthetic `VarDef` with a known
        // `references` entry to verify the tagging logic in
        // isolation from the body-walk gap.
        use tcl_compiler::analyser::{AnalysisResult as Result, Scope, VarDef};
        use tcl_lexer::Span;
        let mut scope = Scope::default();
        scope.variables.insert(
            "x".into(),
            VarDef {
                name: "x".into(),
                definition_span: Span::new(4, 5),
                references: vec![Span::new(13, 14)],
                warn_if_unused: false,
                array_indices: std::collections::BTreeSet::new(),
                link_target: None,
                link_target_span: None,
            },
        );
        let a = Result {
            global_scope: scope,
            ..Result::default()
        };
        // Source matches the spans we injected so
        // line/character translation works.
        let src = "set x 1\nputs $x\n";
        let highlights = document_highlights(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &a,
        );
        // Write at definition.
        assert!(
            highlights
                .iter()
                .any(|(r, k)| r.start_line == 0 && *k == HighlightKind::Write),
            "expected Write at line 0; got {highlights:?}",
        );
        // Read at the injected reference.
        assert!(
            highlights
                .iter()
                .any(|(r, k)| r.start_line == 1 && *k == HighlightKind::Read),
            "expected Read at line 1; got {highlights:?}",
        );
    }

    #[test]
    fn document_highlights_proc_decl_is_text() {
        let src = "proc greet {} {}\ngreet\n";
        let analysis = analyse(src);
        let highlights = document_highlights(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
        );
        // Declaration on line 0 should be Text — procs carry no Write/Read
        // distinction (only variables do).
        let line0 = highlights
            .iter()
            .find(|(r, k)| r.start_line == 0 && *k == HighlightKind::Text);
        assert!(
            line0.is_some(),
            "expected Text on line 0 (declaration); got {highlights:?}",
        );
        // Call site on line 1 should be Text (no read/write
        // semantics on command-invocation heads).
        assert!(
            highlights
                .iter()
                .any(|(r, k)| r.start_line == 1 && *k == HighlightKind::Text),
            "expected Text on line 1 (call site); got {highlights:?}",
        );
    }

    #[test]
    fn document_highlights_empty_for_unknown_symbol() {
        let src = "puts hello\n";
        let analysis = analyse(src);
        assert!(
            document_highlights(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                0,
                6,
                &analysis
            )
            .is_empty()
        );
    }

    // resolved-qualified-name matching

    #[test]
    fn resolved_qualified_name_matches_call_site_from_namespace() {
        // Source: a proc defined at the top level, called from
        // a namespace.  The call site's literal name (`greet`)
        // matches the proc name; the resolved qualified name
        // also matches.  We pin that the references provider
        // finds the call site.
        let src = "proc ::greet {} {}\nnamespace eval ::myns {\n    greet\n}\n";
        let analysis = analyse(src);
        // Cursor on the proc declaration.
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            8,
            &analysis,
            true,
        );
        // Should include the declaration and the call site.
        assert!(
            refs.len() >= 2,
            "expected proc decl + namespace call site; got {refs:?}",
        );
    }

    #[test]
    fn document_highlights_surfaces_var_reads_from_arg_positions() {
        // With `record_arg_var_reads`, `$x`
        // reads in command arguments populate
        // `VarDef.references` and surface as `Read` spans in
        // the document-highlight provider.
        let src = "set x 1\nputs $x\nputs $x\n";
        let analysis = analyse(src);
        let highlights = document_highlights(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            6,
            &analysis,
        );
        let reads: Vec<_> = highlights
            .iter()
            .filter(|(_, k)| *k == HighlightKind::Read)
            .collect();
        assert!(
            reads.len() >= 2,
            "expected >= 2 Read entries (for two `$x` sites); got {highlights:?}",
        );
        // The defining `set x` span is Write.
        assert!(
            highlights
                .iter()
                .any(|(r, k)| r.start_line == 0 && *k == HighlightKind::Write),
            "expected Write on line 0; got {highlights:?}",
        );
    }

    #[test]
    fn resolved_qualified_name_field_populated_for_simple_call() {
        // Verify that the analyser actually populates
        // `resolved_qualified_name` on
        // `command_invocations`.  At the top level a `greet`
        // call should resolve to `::greet`.
        let src = "greet hi\n";
        let analysis = analyse(src);
        let inv = analysis
            .command_invocations
            .iter()
            .find(|i| i.name == "greet")
            .expect("expected a `greet` invocation");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::greet"),
            "expected resolved name to be `::greet`; got {inv:?}",
        );
    }

    // class-member references

    #[test]
    fn idx63_two_block_class_my_dispatch_already_fixed_by_idx52() {
        // Go-to-definition and find-references must both answer for a `my
        // methodName` call when the class is created via `oo::class create`
        // with no body and every method (including the call site itself) is
        // added via a *separate*, later `oo::define ClassName { ... }` block —
        // the real corpus's `ticklecharts::chart` shape.  The load-bearing
        // machinery is `class_body_spans` / `enclosing_class_at`, pinned here
        // from the `my`-dispatch direction.
        let src = "oo::class create foo::widget {\n    variable _x\n    constructor {} { set _x 0 }\n}\noo::define foo::widget {\n    method bar {} { return \"bar-value\" }\n    method baz {} { return [my bar] }\n}\nputs [[foo::widget new] baz]\n";
        let analysis = analyse(src);
        // `definition` at the `my bar` call site (line 6, col 31).
        let locs = crate::definition::definition(src, 6, 31, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 5,
            "must resolve to method bar's declaration"
        );
        // `references` from `bar`'s declaration (line 5, col 11).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            5,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&5), "decl missing: {refs:?}");
        assert!(
            lines.contains(&6),
            "the my bar call site must be reachable from the declaration: {refs:?}"
        );
    }

    #[test]
    fn references_for_method_includes_decl_and_call_sites() {
        // Intra-class dispatch uses `my <method>` (the dispatch form tclsh
        // accepts; a bare `greet` head errors with "invalid command name", so it
        // is not a reference).
        let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
        let analysis = analyse(src);
        // Cursor on the `greet` declaration (line 1, col 11).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        assert!(refs.len() >= 3, "expected ≥3 refs; got {refs:?}");
    }

    #[test]
    fn references_for_method_includes_one_hop_stored_callback_prefixes() {
        let src = "package require Tk\noo::class create C {\n    method tick {} {}\n    method setup {} {\n        set external [list [self] tick]\n        bind .w <Button-1> $external\n        set internal [namespace code [list my tick]]\n        after 0 $internal\n    }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&2), "declaration missing: {refs:?}");
        assert!(
            lines.contains(&4),
            "stored [self] callback missing: {refs:?}"
        );
        assert!(
            lines.contains(&6),
            "stored namespace-code callback missing: {refs:?}"
        );
    }

    #[test]
    fn stored_callback_prefixes_abstain_on_reassignment_and_dynamic_methods() {
        let src = "oo::class create C {\n    method tick {} {}\n    method setup {method} {\n        set cb [list my tick]\n        lappend cb suffix\n        set cb [list my $method]\n        bind .w <Button-1> $cb\n    }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(
            lines,
            vec![1],
            "ambiguous stored callback must abstain: {refs:?}"
        );
    }

    #[test]
    fn stored_callback_prefixes_count_nested_same_frame_reassignment() {
        let src = "oo::class create C {\n    method tick {} {}\n    method other {} {}\n    method setup {} {\n        set cb [list my tick]\n        if 1 {\n            set cb [list my other]\n            after 0 $cb\n        }\n    }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(
            lines,
            vec![1],
            "a nested reassignment makes the stored callback ambiguous: {refs:?}"
        );
    }

    #[test]
    fn stored_callback_prefixes_abstain_on_non_set_varwrite_reassignment() {
        let src = "oo::class create C {\n    method tick {} {}\n    method setup {} {\n        set cb [list my tick]\n        lappend cb suffix\n        after 0 $cb\n    }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(
            lines,
            vec![1],
            "non-Set VarWrite reassignment must abstain: {refs:?}"
        );
    }

    #[test]
    fn stored_callback_prefixes_abstain_on_qualified_and_aliased_variables() {
        let src = "oo::class create C {\n    method tick {} {}\n    method setup {} {\n        set ::cb [list my tick]\n        bind .w <Button-1> $::cb\n        global local\n        set local [list my tick]\n        after 0 $local\n    }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(
            lines,
            vec![1],
            "qualified/aliased storage must abstain: {refs:?}"
        );
    }

    #[test]
    fn stored_callback_prefix_cursor_resolves_to_method_declaration() {
        let src = "oo::class create C {\n    method tick {} {}\n    method setup {} {\n        set cb [list my tick]\n        after 0 $cb\n    }\n}\n";
        let analysis = analyse(src);
        let col = u32::try_from(src.lines().nth(3).unwrap().find("tick").unwrap()).unwrap();
        let locations = crate::definition::definition(src, 3, col, &analysis);
        assert_eq!(
            locations.len(),
            1,
            "stored callback cursor must resolve: {locations:?}"
        );
        assert_eq!(
            locations[0].start_line, 1,
            "wrong stored callback target: {locations:?}"
        );
    }

    #[test]
    fn references_do_not_resolve_an_unclosed_braced_instance_head() {
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n${x bark\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        assert_eq!(
            refs.len(),
            1,
            "only the declaration may resolve; malformed `${{x` is not `x`: {refs:?}"
        );
        assert_eq!(refs[0].start_line, 1);
        assert_eq!(strip_var_decoration("${x}"), Some("x"));
        assert_eq!(strip_var_decoration("$x"), Some("x"));
        assert_eq!(strip_var_decoration("$arr(idx)"), Some("arr(idx)"));
        assert_eq!(strip_var_decoration("$::a:::b"), Some("::a:::b"));
        assert_eq!(strip_var_decoration("$foo:::"), Some("foo:::"));
        assert_eq!(strip_var_decoration("${x"), Some("{x"));
        assert_eq!(strip_var_decoration("x"), None);
    }

    #[test]
    fn references_for_method_reach_a_my_dispatch_call_inside_a_switch_arm() {
        // A `my methodName` call written inside a `switch` arm body is a
        // genuine, statically-known call site (tclsh9.0/8.6-verified) —
        // the real corpus shape (`ticklecharts::chart`'s `Add` dispatcher:
        // `switch ... { barSeries { my AddBarSeries {*}$args } ... }`).
        // `scan_my_method_region`'s `[...]`-substitution recursion alone never
        // reaches a switch arm's braced body (it isn't a command
        // substitution), which would leave this invisible to find-references even
        // though go-to-definition (an independent cursor-token walk)
        // already resolved it.
        let src = "oo::class create widget {\n    method bar {} { return \"bar-value\" }\n    method dispatch {args} {\n        switch -exact -- [lindex $args 0] {\n            bar { my bar {*}[lrange $args 1 end] }\n        }\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on the `bar` declaration (line 1, col 11).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            lines.contains(&4),
            "the my bar call site inside the switch arm is missing: {refs:?}"
        );
    }

    #[test]
    fn references_for_method_excludes_decl_when_requested() {
        let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            false,
        );
        // Only the two call sites — the declaration is
        // excluded when include_declaration=false.
        assert_eq!(refs.len(), 2, "{refs:?}");
    }

    #[test]
    fn document_highlights_for_method_marks_decl_and_calls_text() {
        let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
        let analysis = analyse(src);
        let h = document_highlights(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
        );
        // Methods carry no Write/Read distinction — declaration + both call
        // sites are all Text (only variables are Write/Read).
        let writes = h.iter().filter(|(_, k)| *k == HighlightKind::Write).count();
        let texts = h.iter().filter(|(_, k)| *k == HighlightKind::Text).count();
        assert_eq!(writes, 0, "{h:?}");
        assert_eq!(texts, 3, "{h:?}");
    }

    #[test]
    fn references_from_decl_reach_my_dispatch_when_class_extended_via_separate_oo_define() {
        // `Gadget` is created via `oo::class create` with no body; every method
        // (including the `my Helper` call site) is added via a *separate*,
        // later `oo::define Gadget { ... }` block — the real corpus shape
        // (`ticklecharts::chart`). References from the `Helper` declaration
        // must reach the `my Helper` call site living in that separate
        // block, not silently return nothing.
        let src = "oo::class create Gadget {\n    variable _x\n}\noo::define Gadget {\n    method Helper {} { return hi }\n    method Caller {} { my Helper }\n}\n";
        let analysis = analyse(src);
        // Cursor on the `Helper` declaration (line 4, col 11).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&4), "decl missing: {refs:?}");
        assert!(
            lines.contains(&5),
            "the my Helper call site inside the separate oo::define block is missing: {refs:?}"
        );
    }

    #[test]
    fn references_from_decl_reach_a_self_bracket_dispatch_call_site() {
        // `[self] m` is TclOO's own same-object dispatch
        // idiom — reaches the enclosing class exactly like `my m`, but
        // through a bracketed command substitution. References from the
        // declaration must reach it, not silently return only the
        // declaration itself.
        let src = "oo::class create C {\n    method animTick {} { return 1 }\n    method anim {} { [self] animTick }\n}\n";
        let analysis = analyse(src);
        // Cursor on the `animTick` declaration (line 1, col 11).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(
            lines.contains(&2),
            "the [self] animTick call site is missing: {refs:?}"
        );
    }

    #[test]
    fn references_from_decl_reach_a_list_built_self_callback() {
        // `bind` receives a deferred script built as a Tcl list.
        // `[self]` is substituted while the method frame is live, leaving an
        // object-command prefix that later dispatches `animTick` externally.
        let src = "package require Tk\noo::class create C {\n    method animTick {} { return 1 }\n    method anim {wl} {\n        bind $wl <ButtonPress-1> [list [self] animTick %x %y]\n    }\n}\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&2), "decl missing: {refs:?}");
        assert!(
            lines.contains(&4),
            "the list-built bind callback is missing: {refs:?}"
        );
    }

    #[test]
    fn references_reach_a_list_built_self_object_callback() {
        let src = "package require Tk\noo::class create C {\n    method tick {} { return 1 }\n    method wire {wl} {\n        bind $wl <Expose> [list [self object] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 4),
            "the `[self object]` callback is missing: {refs:?}"
        );
    }

    #[test]
    fn references_reach_a_list_built_self_after_callback() {
        // A real corpus shape: Pave and Zesty both schedule methods this
        // way. `after` exposes its script through the same registry Body role
        // as `bind`, so no scheduler-specific branch belongs in this scan.
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 3),
            "the list-built after callback is missing: {refs:?}"
        );
    }

    /// A tcllib-shaped fixture read from the real files rather than a
    /// hand-written imitation.
    ///
    /// Gated on corpus presence with a loud skip, matching
    /// `rust/tcl-lsp-db/tests/compiler_check_corpus.rs`.
    #[test]
    fn the_real_tcllib_callback_shapes_resolve_to_their_methods() {
        let corpus = std::env::var_os("TCLLIB_2_0_DIR").map_or_else(
            || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tcllib-2.0"),
            std::path::PathBuf::from,
        );
        // (file, method declared in the file, a method named by a callback
        // prefix inside it). `cat.tcl` is the `after … [namespace code [list
        // my Post $c]]` shape.  `httpd.tcl` carries the `socket -server
        // [namespace code [list my connect]]` CommandPrefix shape, but it
        // defines its classes with `::clay::define`, which the analyser records
        // no class for at all — `all_classes` is empty for that file, so there
        // is no method to navigate from and the shape is unreachable for
        // reasons that have nothing to do with callback prefixes, so it is not
        // asserted here.
        let (relative, method) = ("modules/virtchannel_base/cat.tcl", "Post");
        {
            let path = corpus.join(relative);
            let Ok(src) = std::fs::read_to_string(&path) else {
                eprintln!(
                    "skip: {} not present (fetch tcllib 2.0 under tmp/, or set TCLLIB_2_0_DIR)",
                    path.display()
                );
                return;
            };
            let analysis = analyse(&src);
            let declaration = src
                .find(&format!("method {method} "))
                .unwrap_or_else(|| panic!("{relative} declares `method {method}`"));
            let line = u32::try_from(src[..declaration].lines().count() - 1).expect("line fits");
            let column = u32::try_from(
                src[..declaration]
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default()
                    .len()
                    + "method ".len(),
            )
            .expect("column fits");
            let refs = references(
                &src,
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                line,
                column,
                &analysis,
                true,
            );
            assert!(
                refs.len() > 1,
                "{relative}: `{method}` must reach its callback prefix as well as its \
                 declaration, got {refs:?}"
            );
        }
    }

    #[test]
    fn clay_define_connect_resolves_both_httpd_callback_references() {
        let corpus = std::env::var_os("TCLLIB_2_0_DIR").map_or_else(
            || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tcllib-2.0"),
            std::path::PathBuf::from,
        );
        let path = corpus.join("modules/httpd/httpd.tcl");
        let Ok(src) = std::fs::read_to_string(&path) else {
            eprintln!(
                "skip: {} not present (fetch tcllib 2.0 under tmp/, or set TCLLIB_2_0_DIR)",
                path.display()
            );
            return;
        };
        let analysis = analyse(&src);
        for class in ["::httpd::mime", "::httpd::reply", "::httpd::server"] {
            assert!(
                analysis.all_classes.contains_key(class),
                "expected the Clay corpus class {class}"
            );
        }
        let lines = LineIndex::new(&src);
        let declaration = src.find("method connect {sock ip port}").unwrap() + "method ".len();
        let declaration = lines.position_at_utf16(u32::try_from(declaration).unwrap(), &src);
        let refs = references(
            &src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            declaration.line,
            declaration.character.get(),
            &analysis,
            true,
        );
        let mut expected = vec![(declaration.line, declaration.character.get())];
        let prefix = "socket -server [namespace code [list my ";
        for (offset, _) in src.match_indices(&format!("{prefix}connect]")) {
            let position =
                lines.position_at_utf16(u32::try_from(offset + prefix.len()).unwrap(), &src);
            expected.push((position.line, position.character.get()));
        }
        assert_eq!(expected.len(), 3, "expected both corpus callback sites");
        let mut actual: Vec<_> = refs
            .iter()
            .map(|r| (r.start_line, r.start_character))
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected, "expected both Clay callback references");
    }

    /// A `{*}`-expanded callback word must abstain.
    ///
    /// `{*}` splices the word's value into the argument list, so the registry's
    /// role indices no longer describe where anything landed. Reading the word
    /// as if it were the callback slot is not merely unjustified, it invents
    /// references: after expansion `lsort -command {*}[list [self] compare]
    /// $items` runs the bare *object command* as the comparator and passes
    /// `compare` as a separate argument, so `compare` is not dispatched at all
    /// — and Rename would have rewritten it.
    #[test]
    fn an_expanded_callback_word_invents_no_reference() {
        for src in [
            // The comparator is the object command; `compare` is an argument.
            "oo::class create C {\n    method compare {a b} { return 0 }\n    method sort {items} {\n        lsort -command {*}[list [self] compare] $items\n    }\n}\n",
            // Same rule for a Body slot, where the arity happens to work out.
            "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle {*}[list [self] tick]\n    }\n}\n",
            // Inside a `WRAPS_COMMAND_PREFIX` wrapper:
            // `namespace code` then has two arguments and errors rather than
            // dispatching anything, so there is nothing to reference.
            "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle [namespace code {*}[list my tick]]\n    }\n}\n",
            // And inside the builder itself: the receiver is no longer word 1.
            "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle [list {*}$prefix tick]\n    }\n}\n",
        ] {
            let refs = references(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                1,
                11,
                &analyse(src),
                true,
            );
            assert!(
                !refs.iter().any(|r| r.start_line == 3),
                "an expanded word is not a callback slot: {src:?} gave {refs:?}"
            );
        }
    }

    /// The gate is about expansion, not about the shape around it: the same
    /// prefix written as a sole substitution still resolves.
    #[test]
    fn references_reach_imported_matchers_and_tests_in_one_word() {
        // tclsh 8.6-9.1 run each last line, which calls `near`.
        for call in [
            "customMatch close near",
            "::tcltest::customMatch close near",
            "customMatch close [namespace code near]",
            "test a b {-body {near 1 2} -result 1}",
            "test a b {\n    -setup {set q 1}\n    -body {near $q 2}\n    -result 1\n}",
        ] {
            let src = format!(
                "package require tcltest\nnamespace import ::tcltest::*\nproc near {{e a}} {{return 1}}\n{call}\n"
            );
            let refs = references(
                &src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                2,
                6,
                &analyse(&src),
                true,
            );
            assert_eq!(refs.len(), 2, "{call}: {refs:?}");
        }
    }

    #[test]
    fn references_reach_a_list_built_self_command_prefix() {
        // CommandPrefix is distinct from Body: the registry says this word is
        // a partial command and the consumer appends its own arguments. The
        // object-method reference is nevertheless the same external dispatch.
        let src = "oo::class create C {\n    method compare {a b} { return 0 }\n    method sort {items} {\n        lsort -command [list [self] compare] $items\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 3),
            "the list-built CommandPrefix callback is missing: {refs:?}"
        );
    }

    #[test]
    fn references_reach_namespace_wrapped_my_callback_even_when_private() {
        // tcllib's virtchannel_base shape: the registry declares
        // `namespace code` as a WRAPS_COMMAND_PREFIX and `list` as a
        // BUILDS_COMMAND_PREFIX.  `my` keeps private current-object dispatch,
        // unlike a captured `[self]` object command.
        let src = "oo::class create C {\n    method read {} { return 1 }\n    unexport read\n    method wire {chan} {\n        fileevent $chan readable [namespace code [list my read]]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 4),
            "the wrapped private `my read` callback is missing: {refs:?}"
        );
    }

    #[test]
    fn references_reach_namespace_wrapped_self_callback_only_when_public() {
        let src = "oo::class create C {\n    method changed {} { return 1 }\n    method wire {} {\n        trace add variable v write [namespace code [list [self] changed]]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 3),
            "the wrapped public `[self] changed` callback is missing: {refs:?}"
        );
    }

    #[test]
    fn a_mixin_branch_decides_its_own_providers_visibility() {
        // A mixin that inherits the member from its
        // own superclass and unexports the name empties *its* branch only —
        // the spine still answers.  tclsh 8.6.16 / 9.0.4 both run `A`'s body:
        //   oo::class create MChild { superclass MBase } ; unexport m
        //   oo::class create D { superclass A ; mixin MChild }
        //   [D new] m  ->  A-m   (not MBase-m)
        let src = "oo::class create A {\n    method m {} { return 1 }\n}\noo::class create MBase {\n    method m {} { return 2 }\n}\noo::class create MChild {\n    superclass MBase\n    unexport m\n}\noo::class create D {\n    superclass A\n    mixin MChild\n    method wire {} {\n        after idle [list [self] m]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] m]").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "m", cursor),
            Some(("::A".to_owned(), false)),
            "the suppressed mixin branch must not provide the capture"
        );
        assert!(
            !references(src, dialect, 4, 11, &analysis, true)
                .iter()
                .any(|range| range.start_line == 14),
            "`MBase::m` must not collect a capture its branch cannot dispatch"
        );
        assert!(
            references(src, dialect, 1, 11, &analysis, true)
                .iter()
                .any(|range| range.start_line == 14),
            "`A::m` — the provider the receiver actually reaches — must collect it"
        );
    }

    #[test]
    fn a_live_mixin_branch_still_outranks_the_spine() {
        // The control for the case above: with the branch left public, the
        // mixin's inherited `MBase::m` is what `[D new] m` enters (tclsh
        // 8.6.16 / 9.0.4 -> MBase-m), so the capture belongs to *its* family.
        let src = "oo::class create A {\n    method m {} { return 1 }\n}\noo::class create MBase {\n    method m {} { return 2 }\n}\noo::class create MPub {\n    superclass MBase\n}\noo::class create D {\n    superclass A\n    mixin MPub\n    method wire {} {\n        after idle [list [self] m]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] m]").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "m", cursor),
            Some(("::MBase".to_owned(), false)),
            "a live mixin branch provides the capture ahead of the spine"
        );
    }

    #[test]
    fn a_mixin_branch_can_revive_its_own_bases_unexported_member() {
        // The mirror direction inside a branch: `NBase` unexports its own `n`,
        // the mixin `NChild` exports the inherited name, and tclsh 8.6.16 /
        // 9.0.4 run `NBase`'s body for `[D new] n` — ahead of the spine's
        // public `A2::n`.
        let src = "oo::class create A2 {\n    method n {} { return 1 }\n}\noo::class create NBase {\n    method n {} { return 2 }\n    unexport n\n}\noo::class create NChild {\n    superclass NBase\n    export n\n}\noo::class create D {\n    superclass A2\n    mixin NChild\n    method wire {} {\n        after idle [list [self] n]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] n]").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "n", cursor),
            Some(("::NBase".to_owned(), false)),
            "the branch's own export revives its base's body"
        );
    }

    #[test]
    fn a_mixin_declared_on_a_superclass_governs_its_branch_too() {
        // Branch roots are collected transitively, so a `mixin` written on a
        // superclass behaves exactly as one written on the receiver: tclsh
        // 8.6.16 / 9.0.4 answer `[D new] m` with `A-m`.
        let src = "oo::class create A {\n    method m {} { return 1 }\n}\noo::class create MBase {\n    method m {} { return 2 }\n}\noo::class create MChild {\n    superclass MBase\n    unexport m\n}\noo::class create S {\n    superclass A\n    mixin MChild\n}\noo::class create D {\n    superclass S\n    method wire {} {\n        after idle [list [self] m]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] m]").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "m", cursor),
            Some(("::A".to_owned(), false)),
            "a superclass-declared mixin's suppression empties that branch only"
        );
    }

    #[test]
    fn inert_list_built_self_value_is_not_a_method_reference() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method build {} {\n        set inert [list [self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 3),
            "an inert list value must not become a call site: {refs:?}"
        );
    }

    #[test]
    fn dynamic_list_built_self_method_remains_unresolved() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method build {methodName} {\n        after idle [list [self] $methodName]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 3),
            "a dynamic method word must remain an abstention: {refs:?}"
        );
    }

    #[test]
    fn compound_list_built_self_word_is_not_the_spelled_method() {
        // The list substitution produces an object command ending in `tick`,
        // then Tcl concatenates `Suffix` onto that word. The invoked method is
        // `tickSuffix`; rewriting the inner `tick` token would be incorrect.
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method build {} {\n        after idle [list [self] tick]Suffix\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 3),
            "a method fragment inside a compound word is not an exact reference: {refs:?}"
        );
    }

    #[test]
    fn deferred_braced_self_script_is_not_a_method_reference() {
        // The braces delay `[self]` itself until Tk runs the binding, after
        // the defining method frame has gone.  This script cannot resolve the
        // object and must not be credited as a method call.
        let src = "package require Tk\noo::class create C {\n    method tick {} { return 1 }\n    method wire {wl} {\n        bind $wl <Expose> {[self] tick}\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 4),
            "a later, out-of-frame `self` must not become a call site: {refs:?}"
        );
    }

    #[test]
    fn list_built_self_callback_cannot_reach_an_unexported_method() {
        // A captured `[self]` result is an object command.  Its later call is
        // therefore external and cannot dispatch an unexported method.
        let src = "package require Tk\noo::class create C {\n    method tick {} { return 1 }\n    unexport tick\n    method wire {wl} {\n        bind $wl <Expose> [list [self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 5),
            "an unexported method is not callable through the captured object: {refs:?}"
        );
    }

    #[test]
    fn wrapped_my_callback_cursor_resolves_private_dispatch() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    unexport tick\n    method wire {chan} {\n        fileevent $chan readable [namespace code [list my tick]]\n    }\n}\n";
        let analysis = analyse(src);
        let cursor = u32::try_from(src.rfind("tick]").unwrap()).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                &analysis,
                "tick",
                cursor,
            ),
            Some(("::C".to_owned(), false)),
        );
    }

    #[test]
    fn a_shadowing_list_command_does_not_build_a_callback_reference() {
        let src = "package require Tk\nproc list args { return not-a-command-prefix }\noo::class create C {\n    method tick {} { return 1 }\n    method wire {wl} {\n        bind $wl <Expose> [list [self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            3,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 5),
            "a user command shadowing the registry builder must not inherit its semantics: {refs:?}"
        );
    }

    #[test]
    fn a_global_self_command_does_not_shadow_the_tcloo_method_helper() {
        let src = "package require Tk\nproc self args { return ::notTheCurrentObject }\noo::class create C {\n    method tick {} { return 1 }\n    method wire {wl} {\n        bind $wl <Expose> [list [self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            3,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 5),
            "::oo::Helpers precedes global fallback on a method frame: {refs:?}"
        );
    }

    #[test]
    fn malformed_self_object_receiver_is_not_a_callback_reference() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle [list [self object junk] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 3),
            "a receiver call that errors cannot build a callback: {refs:?}"
        );
    }

    #[test]
    fn explicitly_global_self_is_not_the_tcloo_method_helper() {
        let src = "proc ::self {} { return ::notTheCurrentObject }\noo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle [list [::self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 4),
            "an absolute global receiver must not inherit method-path semantics: {refs:?}"
        );
    }

    #[test]
    fn qualified_tcloo_self_helper_builds_the_same_callback() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        after idle [list [::oo::Helpers::self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 3),
            "the registry-declared qualified helper must remain valid: {refs:?}"
        );
    }

    #[test]
    fn callback_cursor_classifier_reaches_constructor_and_destructor_bodies() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    constructor {} {\n        after idle [list [self] tick]\n    }\n    destructor {\n        after idle [list [self] tick]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let first = src.find("] tick").unwrap() + 2;
        let second = src[first + 1..].find("] tick").unwrap() + first + 3;
        for cursor in [first, second] {
            assert_eq!(
                list_built_self_method_target_at_cursor(
                    src,
                    dialect,
                    &analysis,
                    "tick",
                    u32::try_from(cursor).unwrap(),
                ),
                Some(("::C".to_owned(), false)),
            );
        }
    }

    #[test]
    fn callback_cursor_classifier_rejects_ordinary_method_dispatches() {
        let src = "oo::class create C {\n    method tick {} { return 1 }\n    method wire {} {\n        my tick\n        [self] tick\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let my_cursor = u32::try_from(src.find("my tick").unwrap() + 3).unwrap();
        let self_cursor = u32::try_from(src.find("] tick").unwrap() + 2).unwrap();
        assert!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tick", my_cursor,)
                .is_none()
        );
        assert!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tick", self_cursor,)
                .is_none()
        );
    }

    #[test]
    fn inherited_callback_abstains_without_effective_receiver_visibility() {
        let src = "oo::class create Base {\n    method tick {} { return 1 }\n}\noo::class create Child {\n    superclass Base\n    unexport tick\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analyse(src),
            true,
        );
        assert!(
            !refs.iter().any(|r| r.start_line == 7),
            "provider visibility cannot be reused for the child receiver: {refs:?}"
        );
    }

    #[test]
    fn inherited_callback_joins_the_providers_reference_set() {
        // A captured `[self]` object command in an inheriting class
        // reaches the provider's exported implementation — tclsh 8.6.16 /
        // 9.0.4 both run `Base`'s body for `[list [Child new] tick]`.  Both
        // directions must agree on that, or rename would edit one and not the
        // other.
        let src = "oo::class create Base {\n    method tick {} { return 1 }\n}\noo::class create Child {\n    superclass Base\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] tick").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tick", cursor),
            Some(("::Base".to_owned(), false)),
            "the inherited callback resolves to its effective provider"
        );

        let refs = references(src, dialect, 1, 11, &analysis, true);
        assert!(
            refs.iter().any(|range| range.start_line == 6),
            "declaration-origin references must collect the same site: {refs:?}"
        );
    }

    #[test]
    fn a_receiver_that_unexports_the_inherited_name_abstains_both_ways() {
        // The receiver's own `unexport` decides, not the provider's
        // declaration: tclsh 8.6.16 / 9.0.4 answer `[Child new] tick` with
        // `unknown method "tick"` even though `Base` exports it, so the
        // capture is not a call site of `Base::tick` at all.
        let src = "oo::class create Base {\n    method tick {} { return 1 }\n}\noo::class create Child {\n    superclass Base\n    unexport tick\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] tick").unwrap() + 2).unwrap();
        assert!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tick", cursor)
                .is_none(),
            "an unexported receiver name must not resolve a captured [self] callback"
        );

        let refs = references(src, dialect, 1, 11, &analysis, true);
        assert!(
            !refs.iter().any(|range| range.start_line == 7),
            "declaration-origin references must make the same abstention: {refs:?}"
        );
    }

    #[test]
    fn a_receiver_that_reexports_an_unexported_provider_resolves_both_ways() {
        // The mirror case, and the one a provider-only reading gets wrong in
        // the other direction: `Base` unexports its own `tock`, `Child`
        // exports the inherited name, and tclsh 8.6.16 / 9.0.4 run `Base`'s
        // body for `[Child new] tock`.
        let src = "oo::class create Base {\n    method tock {} { return 1 }\n    unexport tock\n}\noo::class create Child {\n    superclass Base\n    export tock\n    method wire {} {\n        after idle [list [self] tock]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] tock").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tock", cursor),
            Some(("::Base".to_owned(), false)),
            "a re-exporting receiver revives the inherited callback target"
        );

        let refs = references(src, dialect, 1, 11, &analysis, true);
        assert!(
            refs.iter().any(|range| range.start_line == 8),
            "declaration-origin references must collect the same site: {refs:?}"
        );
    }

    #[test]
    fn an_overriding_receiver_keeps_its_callback_in_its_own_family() {
        // `Child` declares its own `tick`, so the capture dispatches there.
        // `Base::tick`'s family must not claim it (renaming `Base::tick`
        // would otherwise rewrite a word that never called it).
        let src = "oo::class create Base {\n    method tick {} { return 1 }\n}\noo::class create Child {\n    superclass Base\n    method tick {} { return 2 }\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] tick").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tick", cursor),
            Some(("::Child".to_owned(), false)),
            "the override, not the base, provides this capture"
        );

        let refs = references(src, dialect, 1, 11, &analysis, true);
        assert!(
            !refs.iter().any(|range| range.start_line == 7),
            "the base declaration must not collect the override's capture: {refs:?}"
        );
    }

    #[test]
    fn an_unrelated_class_does_not_collect_a_same_named_callback() {
        // No `superclass` edge, so nothing links the two `tick`s.
        let src = "oo::class create Base {\n    method tick {} { return 1 }\n}\noo::class create Other {\n    method tick {} { return 2 }\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let refs = references(src, dialect, 1, 11, &analysis, true);
        assert!(
            !refs.iter().any(|range| range.start_line == 6),
            "an unrelated class's capture is not a reference: {refs:?}"
        );
    }

    #[test]
    fn a_mixins_unexport_does_not_suppress_the_superclass_capture() {
        // C enters each mixin with a fresh copy of the dispatch flags, so a
        // mixin that unexports the name empties only its own branch: tclsh
        // 8.6.16 / 9.0.4 still run `Base`'s `tick` for `[Child new] tick`.
        let src = "oo::class create Base {\n    method tick {} { return 1 }\n}\noo::class create Mix {\n    unexport tick\n}\noo::class create Child {\n    superclass Base\n    mixin Mix\n    method wire {} {\n        after idle [list [self] tick]\n    }\n}\n";
        let analysis = analyse(src);
        let dialect = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
        let cursor = u32::try_from(src.find("] tick").unwrap() + 2).unwrap();
        assert_eq!(
            list_built_self_method_target_at_cursor(src, dialect, &analysis, "tick", cursor),
            Some(("::Base".to_owned(), false)),
            "a mixin's unexport must not suppress the spine's provider"
        );
    }

    // external $obj method sites

    #[test]
    fn references_from_external_obj_method_site() {
        // Declaration + 2 external call sites (`$d bark`,
        // `[$d bark]`).
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\nputs [$d bark]\n";
        let analysis = analyse(src);
        // Cursor on `bark` in `$d bark` (line 4, col 3).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            3,
            &analysis,
            true,
        );
        // Declaration (line 1) + two external sites (lines 4, 5).
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(lines.contains(&4), "line-4 call missing: {refs:?}");
        assert!(lines.contains(&5), "line-5 call missing: {refs:?}");
    }

    #[test]
    fn references_from_inside_class_includes_external_sites() {
        // Cursor on the declaration; refs include the external
        // `$d bark` site as well as the declaration.
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(lines.contains(&4), "external call missing: {refs:?}");
    }

    #[test]
    fn find_obj_method_call_sites_covers_top_level_and_subst() {
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\nputs [$d bark]\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Dog",
            "bark",
            false,
        );
        // Two external sites: `$d bark` and `[$d bark]`.
        assert_eq!(sites.len(), 2, "{sites:?}");
    }

    #[test]
    fn find_obj_method_call_sites_finds_calls_in_proc_body() {
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\nproc f {} { $d bark }\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Dog",
            "bark",
            false,
        );
        assert_eq!(sites.len(), 1, "{sites:?}");
    }

    #[test]
    fn find_obj_method_call_sites_matches_bare_created_instance_command() {
        // `Dog create rex` binds `rex` as an object *command*; `rex bark` is a
        // bare-word method dispatch (not `$rex bark`).  The scan resolves it
        // through `created_instance_commands`.
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Dog",
            "bark",
            false,
        );
        assert_eq!(sites.len(), 1, "{sites:?}");
        // The matched span is the `bark` method-name token of `rex bark`.
        let s = sites[0];
        assert_eq!(
            &src[s.start() as usize..s.end() as usize],
            "bark",
            "{sites:?}"
        );
    }

    // class-command dispatch: `CLASS method` for a
    // classmethod / `self method`, a receiver set entirely separate from
    // `$obj method` / `NAME method` instance dispatch above.

    #[test]
    fn find_obj_method_call_sites_matches_class_command_and_inheriting_subclass() {
        // TP — both the plain shape (`ActiveRecord find`) and its
        // inherited-via-superclass sibling (`Table find`, ooutil's
        // `classmethod` propagates to a subclass's own bound command).
        let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\nActiveRecord find foo bar\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::ActiveRecord",
            "find",
            true,
        );
        assert_eq!(sites.len(), 2, "{sites:?}");
        for s in &sites {
            assert_eq!(
                &src[s.start() as usize..s.end() as usize],
                "find",
                "{sites:?}"
            );
        }
    }

    /// TP — a bare class-command dispatch written inside an `apply` lambda
    /// body or a `namespace eval` body — at the top level or nested inside a
    /// method — is a real call.
    /// All three shapes were confirmed dispatching under tclsh 9.0.4
    /// (`MAKE CALLED` printed three times).
    #[test]
    fn find_obj_method_call_sites_reaches_lambda_and_namespace_eval_bodies() {
        let src = "oo::class create Factory {\n\
                       classmethod make {} { return 1 }\n\
                       method inst {} { apply {{} { Factory make }} }\n\
                       method nsev {} { namespace eval ::zz { Factory make } }\n\
                   }\n\
                   namespace eval ::top2 { Factory make }\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Factory",
            "make",
            true,
        );
        assert_eq!(sites.len(), 3, "{sites:?}");
        for s in &sites {
            assert_eq!(
                &src[s.start() as usize..s.end() as usize],
                "make",
                "{sites:?}"
            );
        }
    }

    /// TN — the instance half must **not** follow the class-command half
    /// through a frame shift.  `$f` inside `namespace eval ::zz` names
    /// `::zz::f`, and inside an `apply` lambda a fresh local, so neither is
    /// a dispatch on the outer `f` (tclsh 9.0.4: both raise `can't read
    /// "f": no such variable`).
    #[test]
    fn find_obj_method_call_sites_excludes_var_receivers_across_a_frame_shift() {
        let src = "oo::class create Dog {\n\
                       method bark {} {}\n\
                   }\n\
                   set f [Dog new]\n\
                   namespace eval ::zz { $f bark }\n\
                   apply {{} { $f bark }}\n\
                   $f bark\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Dog",
            "bark",
            false,
        );
        assert_eq!(sites.len(), 1, "{sites:?}");
        let s = sites[0];
        let line = src[..s.start() as usize].lines().count();
        assert_eq!(line, 7, "only the same-frame `$f bark` matches: {sites:?}");
    }

    /// TN — a bare (backslash-escaped) `apply` body element is decoded
    /// before `apply` evaluates it, so its source slice is not the script
    /// that runs; the scan must not re-parse it in place.
    #[test]
    fn find_obj_method_call_sites_skips_escaped_lambda_body_element() {
        let src = "oo::class create Factory {\n\
                       classmethod make {} { return 1 }\n\
                   }\n\
                   apply {{} Factory\\ make}\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Factory",
            "make",
            true,
        );
        assert!(sites.is_empty(), "{sites:?}");
    }

    #[test]
    fn find_obj_method_call_sites_excludes_non_inheriting_self_method_subclass() {
        // TN — the references-level precision guard mirroring
        // `self_method_not_inherited_by_a_non_overriding_subclass` in
        // definition.rs: unlike `ooutil`'s `classmethod`, a plain `self
        // method` is not inherited, so `Gadget make` must not be counted
        // as a call site of `Widget`'s `make`.
        let src = "oo::class create Widget {\n    self method make {n} { return \"made $n\" }\n}\noo::class create Gadget {\n    superclass Widget\n}\nWidget make foo\nGadget make foo\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Widget",
            "make",
            true,
        );
        assert_eq!(sites.len(), 1, "{sites:?}");
        assert_eq!(
            &src[sites[0].start() as usize..sites[0].end() as usize],
            "make",
            "{sites:?}"
        );
    }

    #[test]
    fn references_enumerates_class_command_declaration_and_both_call_sites() {
        // TP — the full end-to-end peek from the finding's own repro:
        // declaration, the inherited-subclass call, and the
        // declaring-class's own call — three references, no duplicates,
        // none missed (requires Part 3 in addition to Part 2: Part 2 alone
        // only fixes single-cursor lookups, not this whole-document scan).
        let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\nActiveRecord find foo bar\n";
        let analysis = analyse(src);
        // Cursor on the declaration (line 1, `find` at col 16).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            16,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert_eq!(refs.len(), 3, "{refs:?}");
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(lines.contains(&6), "Table find call missing: {refs:?}");
        assert!(
            lines.contains(&7),
            "ActiveRecord find call missing: {refs:?}"
        );
    }

    #[test]
    fn references_from_cursor_on_class_command_call_site() {
        // Symmetry with `references_from_cursor_on_bare_obj_command_call_site`:
        // invoking Find All References with the cursor ON the class-command
        // call site (not the declaration) must resolve identically.
        let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\nActiveRecord find foo bar\n";
        let analysis = analyse(src);
        // Cursor on `find` in `ActiveRecord find foo bar` (line 3, col 13).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            3,
            13,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(lines.contains(&3), "call site missing: {refs:?}");
    }

    #[test]
    fn references_include_bare_created_instance_command_site() {
        // Full peek: cursor on the `method bark` decl surfaces the bare
        // `rex bark` dispatch as a reference.
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            1,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(lines.contains(&4), "bare `rex bark` site missing: {refs:?}");
    }

    #[test]
    fn references_from_cursor_on_bare_obj_command_call_site() {
        // Symmetry: invoking Find All References with the cursor
        // ON the `bark` token of a bare `rex bark` dispatch must resolve — not
        // only the declaration-based peek.  `rex` is at col 0, `bark` at col 4.
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
        let analysis = analyse(src);
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            4,
            4,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&1), "decl missing: {refs:?}");
        assert!(lines.contains(&4), "call site missing: {refs:?}");
    }

    #[test]
    fn bare_set_var_receiver_is_not_matched_without_dollar() {
        // FP guard: `set d [Dog new]` binds `d` as a *variable*, not a
        // command.  A bare `d bark` (no `$`) is NOT a valid dispatch in Tcl,
        // so it must not be matched — only `$d bark` counts.
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\nd bark\n";
        let analysis = analyse(src);
        let sites = find_obj_method_call_sites(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            &analysis,
            "::Dog",
            "bark",
            false,
        );
        assert!(
            sites.is_empty(),
            "bare var receiver wrongly matched: {sites:?}"
        );
    }

    // tcl::OptProc — the `opt` package's automatic-option-parsing proc
    // definer: without its analyser hook the call site is unreachable from
    // the declaration.

    #[test]
    fn references_from_opt_proc_declaration_reach_the_call_site() {
        let src = "::tcl::OptProc greet {child -use -display} { return $child }\ngreet foo\n";
        let analysis = analyse(src);
        // Line 0 — cursor on "greet" right after `::tcl::OptProc` (col 15).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            15,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(lines.contains(&1), "call site missing: {refs:?}");
    }

    #[test]
    fn references_reach_a_proc_dispatched_through_an_eval_of_a_list_computed_var() {
        // `eval $cmdD`, where `$cmdD` is built via `[list greetD World]`, is a
        // real call site: without the constant-value dispatch it is invisible
        // and only the declaration comes back.
        let src = "proc greetD {n} {puts \"D $n\"}\nset cmdD [list greetD World]\neval $cmdD\n";
        let analysis = analyse(src);
        // Line 0 — cursor on `greetD`'s declaration name (col 6).
        let refs = references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        assert!(lines.contains(&0), "decl missing: {refs:?}");
        assert!(
            lines.contains(&1),
            "the `greetD` word inside `[list greetD World]` must be reachable too: {refs:?}"
        );
    }

    #[test]
    fn expression_regions_follow_same_frame_bodies_without_duplicates() {
        let source = "if {[$o m]} {puts nested}";
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        let registry = crate::registry_for_dialect_profile(dialect);
        let identities = tcl_compiler::realm::document_realm_bindings(source, dialect, registry);
        let command = tcl_compiler::segmenter::segment_commands(source)
            .into_iter()
            .next()
            .expect("command");
        let found =
            nested_dispatch_regions_for_refactor(source, dialect, registry, &identities, &command);
        let texts: Vec<_> = found
            .iter()
            .map(|&(start, end)| &source[start..end])
            .collect();
        assert_eq!(texts, ["puts nested", "$o m"]);
    }

    #[test]
    fn expression_regions_require_source_exact_argument_positions() {
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        for (source, expected) in [
            ("if {[$o m]} {}", true),
            ("if {*}{[$o m]} {}", false),
            ("if {*}{0} {[$o m]}", false),
        ] {
            let command = tcl_compiler::segmenter::segment_commands(source)
                .into_iter()
                .next()
                .expect("command");
            let regions = nested_dispatch_regions(source, dialect, &command);
            assert_eq!(
                regions
                    .iter()
                    .any(|&(start, end)| &source[start..end] == "$o m"),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn expression_dispatch_regions_follow_roles_and_preserve_inert_data() {
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        for (source, expected) in [
            ("if {[llength [$o m]]} {}", Some("llength [$o m]")),
            ("if {[$o m] ne {}} {}", Some("$o m")),
            ("expr {[llength [$o m]] > 0}", Some("llength [$o m]")),
            ("set data {[$o m]}", None),
            ("if {{[$o m]} eq {}} {}", None),
            // Concatenated words need the whole expression's source map.
            ("expr {[$o m]} + 1", None),
        ] {
            let command = tcl_compiler::segmenter::segment_commands(source)
                .into_iter()
                .next()
                .expect("command");
            let regions = nested_dispatch_regions(source, dialect, &command);
            let actual: Vec<_> = regions
                .iter()
                .map(|&(start, end)| &source[start..end])
                .collect();
            let wanted: Vec<_> = expected.into_iter().collect();
            assert_eq!(actual, wanted, "{source:?}");
        }
    }

    #[test]
    fn expression_dispatch_uses_the_positioned_command_identity() {
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
        for (source, expected) in [
            ("interp alias {} decide {} if\ndecide {[$o m]} {}", true),
            ("proc decide args {}\ndecide {[$o m]} {}", false),
        ] {
            let command = tcl_compiler::segmenter::segment_commands(source)
                .into_iter()
                .last()
                .expect("command");
            let regions = nested_dispatch_regions(source, dialect, &command);
            assert_eq!(
                regions
                    .iter()
                    .any(|&(start, end)| &source[start..end] == "$o m"),
                expected,
                "{source:?}: {regions:?}"
            );
        }
    }

    #[test]
    fn expect_clause_flags_reach_each_clause_body() {
        let source = "expect {-re {^ready$} {puts ready} -timeout 5 timeout {puts slow}}";
        let command = tcl_compiler::segmenter::segment_commands(source)
            .into_iter()
            .next()
            .expect("expect command");
        let regions = nested_dispatch_regions(
            source,
            tcl_registry::model::ingress::resolve_environment("expect").analyser_profile(),
            &command,
        );
        assert_eq!(
            regions.len(),
            2,
            "Expect clause flags must not shift bodies"
        );
        assert!(
            regions
                .iter()
                .any(|&(start, end)| source[start..end].contains("puts ready"))
        );
        assert!(
            regions
                .iter()
                .any(|&(start, end)| source[start..end].contains("puts slow"))
        );
    }

    #[test]
    fn inline_expect_clause_flags_reach_each_clause_body() {
        let source = "expect -re {^ready$} {puts ready} -timeout 5 timeout {puts slow}";
        let command = tcl_compiler::segmenter::segment_commands(source)
            .into_iter()
            .next()
            .expect("expect command");
        let regions = nested_dispatch_regions(
            source,
            tcl_registry::model::ingress::resolve_environment("expect").analyser_profile(),
            &command,
        );
        assert_eq!(
            regions.len(),
            2,
            "inline Expect flags must not shift bodies"
        );
        assert!(
            regions
                .iter()
                .any(|&(start, end)| source[start..end].contains("puts ready"))
        );
        assert!(
            regions
                .iter()
                .any(|&(start, end)| source[start..end].contains("puts slow"))
        );
    }

    #[test]
    fn malformed_case_lists_do_not_expose_nested_dispatch_regions() {
        for source in [
            "switch subject {a {puts hidden} orphan}",
            "switch subject {}",
        ] {
            let command = tcl_compiler::segmenter::segment_commands(source)
                .into_iter()
                .next()
                .expect("case-list command");
            assert!(
                nested_dispatch_regions(
                    source,
                    tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                    &command
                )
                .is_empty(),
                "semantic references must abstain for malformed case list: {source:?}"
            );
        }
    }

    #[test]
    fn case_list_aliases_use_positioned_resolved_registry_identity() {
        let source = concat!(
            "pick subject {default {puts before_alias}}\n",
            "interp alias {} pick {} switch\n",
            "pick subject {default {puts through_alias}}\n",
        );
        let commands = tcl_compiler::segmenter::segment_commands(source);
        assert!(
            nested_dispatch_regions(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                &commands[0]
            )
            .is_empty(),
            "a later alias must not apply before its declaration"
        );
        let regions = nested_dispatch_regions(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            &commands[2],
        );
        assert!(
            regions
                .iter()
                .any(|&(start, end)| source[start..end].contains("through_alias")),
            "a live static switch alias must expose its clause body: {regions:?}"
        );
    }

    #[test]
    fn deleted_or_rebound_case_list_aliases_do_not_expose_clause_bodies() {
        for source in [
            concat!(
                "interp alias {} pick {} switch\n",
                "interp alias {} pick {}\n",
                "pick subject {default {puts deleted_alias}}\n",
            ),
            concat!(
                "interp alias {} pick {} switch\n",
                "interp alias {} pick {} puts\n",
                "pick subject {default {puts rebound_alias}}\n",
            ),
        ] {
            let command = tcl_compiler::segmenter::segment_commands(source)
                .into_iter()
                .last()
                .expect("alias call");
            assert!(
                nested_dispatch_regions(
                    source,
                    tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                    &command
                )
                .is_empty(),
                "a deleted or rebound alias must not use switch grammar: {source:?}"
            );
        }
    }

    #[test]
    fn rooted_and_namespaced_case_list_aliases_expose_clause_bodies() {
        let source = concat!(
            "namespace eval ::case_alias {}\n",
            "interp alias {} ::root_pick {} ::switch\n",
            "interp alias {} ::case_alias::pick {} switch\n",
            "::root_pick subject {default {puts rooted_alias}}\n",
            "::case_alias::pick subject {default {puts namespaced_alias}}\n",
        );
        let commands = tcl_compiler::segmenter::segment_commands(source);
        for (command, marker) in [
            (&commands[3], "rooted_alias"),
            (&commands[4], "namespaced_alias"),
        ] {
            let regions = nested_dispatch_regions(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                command,
            );
            assert!(
                regions
                    .iter()
                    .any(|&(start, end)| source[start..end].contains(marker)),
                "rooted/namespaced alias must use its resolved switch grammar: {marker}; {regions:?}"
            );
        }
    }

    #[test]
    fn references_reach_my_dispatch_inside_a_static_switch_alias() {
        let source = concat!(
            "interp alias {} pick {} switch\n",
            "oo::class create C {\n",
            "    method target {} {}\n",
            "    method caller {} {\n",
            "        pick subject {default {my target}}\n",
            "    }\n",
            "}\n",
        );
        let analysis = analyse(source);
        // `target` begins after the four-space indent plus `method `.
        let refs = references(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            2,
            11,
            &analysis,
            true,
        );
        let lines: Vec<u32> = refs.iter().map(|range| range.start_line).collect();
        assert!(lines.contains(&2), "declaration missing: {refs:?}");
        assert!(
            lines.contains(&4),
            "`my target` inside the resolved alias case body is missing: {refs:?}"
        );
    }

    #[test]
    fn switch_braced_body_references_reach_nested_command() {
        let source = "proc ready {} {}\nswitch $state { ready {ready} default {set x 1}}\n";
        let analysis = analyse(source);
        let refs = references(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            5,
            &analysis,
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == 0) && refs.iter().any(|r| r.start_line == 1),
            "switch braced body reference missing: {refs:?}"
        );
    }
}
