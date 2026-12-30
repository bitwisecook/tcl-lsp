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

//! Scope-graph helpers.
//!
//! Pure scope-tree mutation and traversal helpers used by the
//! analyser's command handlers. The scope tree uses a path-based
//! addressing scheme (``Vec<usize>`` indexing into
//! ``result.global_scope.children``) rather than parent
//! back-pointers, so any helper that needs to walk up the chain
//! accepts the path slice and traverses the result tree in place.
//! The cost — at most one descent from root per helper call — is
//! bounded by scope depth, which is shallow in practice.
//!
//! Helpers operate on ``&mut Analyser`` rather than free
//! functions because most need both the scope under cursor
//! (resolved from the path) and access to the analyser's
//! tracking maps (``const_strings``, ``regex_vars``,
//! ``result.regex_patterns``).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_core_types::DiagCode;
use tcl_lexer::{Span, Token, TokenType};

use crate::naming::normalise_qualified_name;

use super::state::Analyser;
use super::types::{ClassDef, ProcDef, Scope, ScopeKind, VarDef};

/// Ancestor path enumerator: yields the active scope's path and
/// each of its proper ancestors back to the root, longest first.
///
/// `[2, 1, 0]` yields `[2, 1, 0]`, `[2, 1]`, `[2]`, `[]`. Used by
/// every helper that walks up the parent chain.
fn ancestor_paths(start: &[usize]) -> impl Iterator<Item = Vec<usize>> + '_ {
    (0..=start.len()).rev().map(|i| start[..i].to_vec())
}

/// Resolve a scope path to a `&Scope` reference inside `root`.
///
/// Walks `path` index-by-index. Returns the root for an empty
/// path; returns `None` if any index is out of bounds.
pub(super) fn scope_at<'a>(root: &'a Scope, path: &[usize]) -> Option<&'a Scope> {
    let mut cursor = root;
    for &idx in path {
        cursor = cursor.children.get(idx)?;
    }
    Some(cursor)
}

/// Append a namespace component `part` onto the absolute namespace
/// `ns` (`"::"`-rooted), mirroring the join in
/// [`Analyser::command_resolution_namespace`]: an absolute `part` rebases,
/// a relative one is appended.
///
/// `part` is a *written* namespace name — canonicalise it once (colon runs
/// collapse to one separator; a trailing run drops, as C's namespace-name
/// lookup does) and then join with one exact `::`.  The accumulated `ns` is a
/// *constructed* key and is never re-parsed: a `::`-run inside it is a
/// legitimately colon-named segment (`namespace eval :`), which a
/// concat-then-normalise would collapse into its parent.
fn join_namespace(ns: &str, part: &str) -> String {
    if part.starts_with("::") {
        return normalise_qualified_name(part);
    }
    let segs = crate::naming::qualifier_segments_owned(part);
    if segs.is_empty() {
        // `namespace eval {}` (and an all-separator name) is the namespace
        // itself resolved relative — the empty name is the *global* namespace
        // in C, but as a relative component it contributes nothing.
        return ns.to_owned();
    }
    let joined = segs.join("::");
    if ns == "::" || ns.is_empty() {
        format!("::{joined}")
    } else {
        format!("{ns}::{joined}")
    }
}

/// Mutable counterpart to [`scope_at`].
pub(super) fn scope_at_mut<'a>(root: &'a mut Scope, path: &[usize]) -> Option<&'a mut Scope> {
    let mut cursor = root;
    for &idx in path {
        cursor = cursor.children.get_mut(idx)?;
    }
    Some(cursor)
}

/// Advance a command-resolution namespace accumulator across one child
/// scope, per Tcl's command-resolution rule for the scope kinds this
/// analyser models:
///
/// * [`ScopeKind::Namespace`] appends its segment — `ns` accumulates
///   through every enclosing `namespace eval`, however deeply nested.
/// * [`ScopeKind::Proc`] / [`ScopeKind::Method`] **reset** to that
///   definition's own defining namespace (the prefix of its qualified
///   name) rather than accumulating lexically: a proc resolves its body's
///   unqualified calls in its own namespace, not necessarily its lexical
///   nesting (a `proc ::a::b::p {}` declared at the top level still
///   resolves unqualified calls against `::a::b`). **Exception:** a
///   `TclOO` method scope ([`Scope::oo_global_resolution`]) resets to
///   global — the body runs in the object's namespace, and the class's
///   defining namespace is never searched (tclsh-pinned).
/// * [`ScopeKind::ProcScript`] resets like the procedure it is named for.
/// * [`ScopeKind::Uplevel`] (`uplevel #0`) resets to global — the body
///   runs in the global frame.
/// * [`ScopeKind::Global`] is a no-op.
///
/// Shared by [`Analyser::command_resolution_namespace`] (walks a live
/// `scope_path: &[usize]` during the analyser's own body walk) and
/// [`command_resolution_namespace_at`] (walks a fully-built [`Scope`] tree
/// by byte offset, for post-walk LSP consumers with no `scope_path`) so
/// the two traversal mechanisms can never disagree on the underlying rule.
fn advance_command_resolution_namespace(ns: &str, child: &Scope) -> String {
    match child.kind {
        ScopeKind::Namespace => join_namespace(ns, &child.name),
        // A `TclOO` method body executes with the *object's* namespace current
        // (`::oo::ObjN`, path `::oo::Helpers`) — the class's defining
        // namespace is never searched, so the static approximation is
        // global-only resolution (tclsh 8.6.16 / 9.0.4-pinned; see
        // `Scope::oo_global_resolution`). snit / itcl methods fall through
        // to the defining-namespace rule below.
        ScopeKind::Method if child.oo_global_resolution => "::".to_string(),
        ScopeKind::Proc | ScopeKind::Method | ScopeKind::ProcScript => {
            // The defining namespace is the qualified name's *holder* — via
            // the command-name join and the construction-inverse split, so a
            // lone-colon or trailing-separator proc name derives the right
            // prefix (`proc :` at the root defines in `::`, never in a
            // phantom namespace named `:`).
            let qualified = crate::naming::qualify(ns, &child.name);
            let (holder, _tail) = crate::naming::key_holder_and_tail(&qualified);
            if holder.is_empty() {
                "::".to_string()
            } else {
                holder.to_string()
            }
        }
        ScopeKind::Global => ns.to_string(),
        ScopeKind::Uplevel => "::".to_string(),
    }
}

/// The innermost child scope of `cursor` whose `body_span` contains
/// `byte_offset` — the one step both byte-offset scope walks below take.
///
/// "Innermost" is by **span width**, not by first match: the scope tree is
/// not strictly nested in one case that matters here. An `apply` lambda
/// written inside a `TclOO` method body opens its `ScopeKind::Proc` scope
/// as a *sibling* of the method's own scope (both hang off the enclosing
/// scope, since the method body is walked in its own pass) while its span
/// lies strictly inside the method's. Taking the first container would stop
/// at the method and miss the lambda — which is exactly the frame that
/// matters, because `apply` runs its body in the global namespace and so
/// loses the object context (tclsh 9.0.4: `apply {{} { link Helper }}`
/// inside a method raises `invalid command name "link"`).
/// Where the tree *is* properly nested, no two children of one node
/// contain the same offset, so this is the plain first-match walk.
fn innermost_containing_child(cursor: &Scope, byte_offset: u32) -> Option<&Scope> {
    cursor
        .children
        .iter()
        .filter_map(|c| {
            c.body_span
                .filter(|s| s.start() <= byte_offset && byte_offset < s.end())
                .map(|s| (c, s.end() - s.start()))
        })
        .min_by_key(|&(_, width)| width)
        .map(|(c, _)| c)
}

/// The path of [`innermost_scope_at`], as [`scope_at`] reads it.
pub(super) fn innermost_scope_path_at(root: &Scope, byte_offset: u32) -> Vec<usize> {
    let mut path = Vec::new();
    let mut cursor = root;
    while let Some(child) = innermost_containing_child(cursor, byte_offset) {
        path.extend(
            cursor
                .children
                .iter()
                .position(|candidate| std::ptr::eq(candidate, child)),
        );
        cursor = child;
    }
    path
}

pub(super) fn innermost_scope_at(root: &Scope, byte_offset: u32) -> &Scope {
    let mut cursor = root;
    while let Some(child) = innermost_containing_child(cursor, byte_offset) {
        cursor = child;
    }
    cursor
}

/// Namespace an unqualified command invoked at `byte_offset` resolves
/// against, per Tcl's command-resolution rule.
///
/// The byte-offset-based sibling of [`Analyser::command_resolution_namespace`]
/// (which walks a live `scope_path` during the analyser's own body walk):
/// this variant walks a fully-built [`Scope`] tree by byte position, for LSP
/// providers that only have a finished `AnalysisResult` and a cursor / call-site
/// offset — no `scope_path`. `tcl-lsp-core`'s find-references / rename /
/// call-hierarchy namespace gates all resolve through this one function
/// (via [`advance_command_resolution_namespace`], the shared per-scope-kind
/// rule) so they can't disagree with each other or with the analyser's own
/// resolution.
///
/// Descends the innermost child scope whose `body_span` contains
/// `byte_offset` at each level, exactly like `tcl-lsp-core`'s
/// `scope_chain_at` — a scope with no `body_span` (or one that doesn't
/// contain the offset) simply isn't descended into.
#[must_use]
pub fn command_resolution_namespace_at(root: &Scope, byte_offset: u32) -> String {
    let mut ns = "::".to_string();
    let mut cursor = root;
    while let Some(child) = innermost_containing_child(cursor, byte_offset) {
        ns = advance_command_resolution_namespace(&ns, child);
        cursor = child;
    }
    ns
}

/// Resolve the command namespace, including runtime namespace pins such as
/// an `apply` body whose namespace differs from its lexical scope.
#[must_use]
pub fn command_namespace_with_overrides(
    root: &Scope,
    offset: u32,
    overrides: &[(Span, String)],
) -> String {
    overrides
        .iter()
        .filter(|(span, _)| span.start() <= offset && offset < span.end())
        .min_by_key(|(span, _)| span.end() - span.start())
        .map_or_else(
            || command_resolution_namespace_at(root, offset),
            |(_, namespace)| namespace.clone(),
        )
}

/// Whether an unqualified command at `byte_offset` also resolves against
/// `::oo::Helpers`, the one fixed namespace real Tcl's `TclOO` implementation
/// always searches for a method body's bare command calls — the runtime
/// counterpart to [`Scope::oo_global_resolution`]'s static `"::"`-only
/// approximation, which [`advance_command_resolution_namespace`] can't
/// otherwise represent (a single accumulated namespace string has no room
/// for a second, non-lexical search member).
///
/// A real-world idiom installs a proc directly into `::oo::Helpers`
/// (`proc ::oo::Helpers::classvar {...} {...}`, the documented `TclOO`
/// Tricks pattern nico-robert/ticklecharts uses) to make it bare-callable
/// from every method body in the program — this is what lets
/// [`tcl_lsp_core::references::invocation_references_named`]'s namespace
/// gate recognise such a call site as a genuine reference to that proc,
/// alongside the ordinary `call_ns == target_ns` case.
///
/// Same traversal as [`command_resolution_namespace_at`] (so the two can
/// never disagree about which scope is innermost), tracking whether the
/// *last* namespace-resolution-affecting scope kind visited on the way
/// down was an `oo_global_resolution` method — a `namespace eval` (or any
/// other scope kind) nested inside a method body leaves the method's
/// object-context resolution behind, exactly like [`ScopeKind::Namespace`]
/// resets nothing in `advance_command_resolution_namespace` but a
/// `Proc`/`Method`/`Uplevel` scope does.
///
/// Because a `TclOO` object frame is exactly where `::oo::Helpers` sits on
/// the path, this is also the **resolution** half of the `oo::Helpers`
/// scoping rule — including the per-object `my`, which is not
/// an `::oo::Helpers` member at all (`namespace which -command my` answers
/// `::oo::ObjN::my` under tclsh 9.0.4) yet is reachable in exactly the same
/// frames and nowhere else. The `Proc` reset is what makes an `apply` lambda
/// written *inside* a method correctly not count: tclsh 9.0.4 raises `invalid
/// command name "link"` / `"my"` / `"self"` there.
///
/// **"Resolves here" and "is callable here" are different facts, and this
/// answers only the first.** `W123` — "is this an
/// unknown command" — keys on resolution and therefore on this predicate.
/// Completion and hover ask "may the user write this word here", which is
/// callability, and must use [`innermost_scope_is_oo_method_frame`] instead:
/// a Tcl 9 class `initialise` body sets `oo_global_resolution` (so this
/// answers `true`, correctly suppressing `W123`) while every family member
/// but `my` raises `… may only be called from inside a method` when actually
/// called there.
#[must_use]
pub fn innermost_scope_reaches_oo_helpers(root: &Scope, byte_offset: u32) -> bool {
    innermost_member_frame(root, byte_offset).is_some_and(|frame| frame.oo_global_resolution)
}

/// The **implicit `namespace path`** a bare command word written at
/// `byte_offset` resolves through — the namespaces Tcl searches after the
/// frame's own current namespace and before global, without anyone having
/// written a `namespace path` command.
///
/// Empty everywhere except a `TclOO` object frame, where the path is
/// registry data
/// ([`tcl_registry::definer::TCLOO_MEMBER_BODY_NAMESPACE_PATH`]) rather than
/// a namespace name spelled in this crate.  [`Scope::oo_global_resolution`]
/// — the flag [`innermost_scope_reaches_oo_helpers`] reads — is precisely
/// "this frame resolves like a `TclOO` member body", so the two facts are
/// one lookup and cannot drift apart.
///
/// This is the single recording site for the path: the
/// analyser folds it into every affected invocation's
/// `resolution_candidates`, so a cross-document consumer walking that list
/// finds a `proc ::oo::Helpers::NAME` declared in *another* file without
/// growing its own lenient fallback.
#[must_use]
pub fn implicit_command_namespace_path_at(
    root: &Scope,
    byte_offset: u32,
) -> &'static [&'static str] {
    if innermost_scope_reaches_oo_helpers(root, byte_offset) {
        tcl_registry::definer::TCLOO_MEMBER_BODY_NAMESPACE_PATH
    } else {
        &[]
    }
}

/// Whether the innermost scope containing `byte_offset` is a real `TclOO`
/// **method invocation** — the *callability* half of the `oo::Helpers`
/// scoping rule, and the counterpart to
/// [`innermost_scope_reaches_oo_helpers`]'s *resolution* half.
///
/// Identical traversal, reading [`Scope::oo_method_frame`] instead of
/// [`Scope::oo_global_resolution`], so the two can never disagree about
/// which scope is innermost. They differ in exactly one place: a Tcl 9
/// class-level `initialise` / `initialize` body. Pinned against tclsh
/// 9.0.4, inside `oo::class create ::P { initialize { … } }`:
///
/// ```text
/// ns=::oo::Obj20  path=::oo::Helpers ::oo
/// link:  which='::oo::Helpers::link'  call -> link may only be called from inside a method
/// self:  which='::oo::Helpers::self'  call -> self may only be called from inside a method
/// my:    which='::oo::Obj20::my'      call -> OK  (`my new` returns ::oo::Obj22)
/// ```
///
/// Consumers pair this with
/// [`tcl_registry::CommandRegistry::requires_oo_method_frame`], which says
/// *which* words need the stronger frame — the five `::oo::Helpers` members
/// do, `my` does not, because it is the object's own dispatch command and a
/// class is an object.
#[must_use]
pub fn innermost_scope_is_oo_method_frame(root: &Scope, byte_offset: u32) -> bool {
    oo_method_frame_at(root, byte_offset).is_some()
}

/// The receiver-selected method frame containing a written position, if any.
#[must_use]
pub fn oo_method_frame_at(root: &Scope, byte_offset: u32) -> Option<&Scope> {
    innermost_member_frame(root, byte_offset).filter(|frame| frame.oo_method_frame)
}

/// Whether `byte_offset` sits in a body that runs when something calls it: a
/// procedure, a method or a lambda.
#[must_use]
pub(super) fn innermost_scope_is_callable(root: &Scope, byte_offset: u32) -> bool {
    let mut cursor = root;
    while let Some(child) = innermost_containing_child(cursor, byte_offset) {
        if matches!(child.kind, ScopeKind::Proc | ScopeKind::Method) {
            return true;
        }
        cursor = child;
    }
    false
}

/// The scope name a `namespace eval` with a computed target is filed under,
/// before the target word's offset.
pub(super) const DYNAMIC_NAMESPACE_PREFIX: &str = "@dynns@";

/// Whether `namespace` is, or lies in, one that a computed `namespace eval`
/// opens.
#[must_use]
pub fn is_unknown_namespace(namespace: &str) -> bool {
    namespace
        .split("::")
        .any(|part| part.starts_with(DYNAMIC_NAMESPACE_PREFIX))
}

/// Whether the script at `byte_offset` runs in a namespace the source does not
/// name: an `uplevel` into a caller, or a computed `namespace eval`.
#[must_use]
pub fn runs_in_unknown_namespace(root: &Scope, byte_offset: u32) -> bool {
    let mut unknown = false;
    let mut cursor = root;
    while let Some(child) = innermost_containing_child(cursor, byte_offset) {
        unknown = match child.kind {
            ScopeKind::Uplevel => child.name != "#0",
            ScopeKind::Namespace => child.name.starts_with(DYNAMIC_NAMESPACE_PREFIX),
            _ => unknown,
        };
        cursor = child;
    }
    unknown
}

/// Shared descent for the two `TclOO` frame predicates above: walk to the
/// innermost containing scope, keeping the member frame until another
/// method, procedure or `uplevel` scope supersedes it.
fn innermost_member_frame(root: &Scope, byte_offset: u32) -> Option<&Scope> {
    let mut frame = None;
    let mut cursor = root;
    while let Some(child) = innermost_containing_child(cursor, byte_offset) {
        frame = match child.kind {
            ScopeKind::Namespace | ScopeKind::Global => frame,
            ScopeKind::Method => Some(child),
            ScopeKind::Proc | ScopeKind::Uplevel | ScopeKind::ProcScript => None,
        };
        cursor = child;
    }
    frame
}

/// The [`VarDef`] a `::`-qualified variable reference names — `base_name`
/// declared directly in the namespace whose fully qualified, `::`-rooted
/// resolution path is `target_ns` — the single-table, no-searching lookup
/// real Tcl performs for a qualified variable name (tclsh 9.0.4 / 8.6.16
/// -verified: unlike command resolution, `$other::v` never searches
/// enclosing namespaces or falls back to global; exactly one namespace is
/// consulted, whichever the qualifier names).
///
/// A real namespace can be `namespace eval`-reopened any number of times in
/// any number of lexically unrelated places (even nested inside unrelated
/// procs — `namespace eval` always addresses the one real namespace tree
/// regardless of where it's textually written), so no single [`Scope`] tree
/// node can be assumed to hold every variable a qualified reference might
/// mean. This walks the *whole* tree, accumulating each node's
/// resolution-namespace with the same [`advance_command_resolution_namespace`]
/// rule [`command_resolution_namespace_at`] uses, and consults the
/// `variables` table of every [`ScopeKind::Namespace`] / [`ScopeKind::Global`]
/// node whose accumulated namespace equals `target_ns` — deliberately never a
/// [`ScopeKind::Proc`] / [`ScopeKind::Method`] node's own local table, even
/// when *its* command-resolution namespace happens to equal `target_ns`: a
/// proc's locals are never the namespace's cells (a plain `set` local has no
/// relation to a same-named namespace variable; only an explicit
/// `variable`/`global` link would, and that link already resolves through
/// the ordinary scope-chain walk, not this path).
#[must_use]
pub fn lookup_var_in_namespace<'a>(
    root: &'a Scope,
    target_ns: &str,
    base_name: &str,
) -> Option<&'a VarDef> {
    fn walk<'a>(ns: &str, node: &'a Scope, target: &str, name: &str) -> Option<&'a VarDef> {
        if ns == target
            && matches!(node.kind, ScopeKind::Namespace | ScopeKind::Global)
            && let Some(v) = node.variables.get(name)
        {
            return Some(v);
        }
        node.children.iter().find_map(|child| {
            let child_ns = advance_command_resolution_namespace(ns, child);
            walk(&child_ns, child, target, name)
        })
    }
    walk("::", root, target_ns, base_name)
}

/// The path of the first scope that binds `name` in the namespace whose
/// `namespace eval` body is at `path`, or `None` when no body of it does.
fn path_of_reopened_variable(root: &Scope, path: &[usize], name: &str) -> Option<Vec<usize>> {
    fn walk(
        (ns, node): (&str, &Scope),
        (target, name): (&str, &str),
        path: &mut Vec<usize>,
    ) -> bool {
        if ns == target
            && matches!(node.kind, ScopeKind::Namespace | ScopeKind::Global)
            && node.variables.contains_key(name)
        {
            return true;
        }
        node.children.iter().enumerate().any(|(index, child)| {
            path.push(index);
            let child_ns = advance_command_resolution_namespace(ns, child);
            let found = walk((&child_ns, child), (target, name), path);
            if !found {
                path.pop();
            }
            found
        })
    }
    let mut node = root;
    let mut target = "::".to_owned();
    for &index in path {
        node = node.children.get(index)?;
        target = advance_command_resolution_namespace(&target, node);
    }
    if node.kind != ScopeKind::Namespace {
        return None;
    }
    let mut found = Vec::new();
    walk(("::", root), (&target, name), &mut found).then_some(found)
}

/// One recursive step of [`Analyser::attach_qualified_var_references`]:
/// append the occurrence spans `by_cell` holds for each namespace cell in
/// `node`'s subtree to that cell's [`VarDef`].  `ns` is `node`'s accumulated
/// resolution namespace; `by_cell` is keyed by `::`-stripped cell name.
fn attach_qualified_var_refs_to_scope(
    ns: &str,
    node: &mut Scope,
    by_cell: &HashMap<&str, Vec<Span>>,
) {
    if matches!(node.kind, ScopeKind::Namespace | ScopeKind::Global) {
        for var in node.variables.values_mut() {
            let qualified = crate::naming::qualify(ns, &var.name);
            let Some(spans) = by_cell.get(qualified.trim_start_matches("::")) else {
                continue;
            };
            for &span in spans {
                if span != var.definition_span && !var.references.contains(&span) {
                    var.references.push(span);
                }
            }
            var.references.sort_by_key(|s| (s.start(), s.end()));
        }
    }
    let child_namespaces: Vec<String> = node
        .children
        .iter()
        .map(|child| advance_command_resolution_namespace(ns, child))
        .collect();
    for (child, child_ns) in node.children.iter_mut().zip(child_namespaces) {
        attach_qualified_var_refs_to_scope(&child_ns, child, by_cell);
    }
}

/// Every namespace-scoped variable declaration in `root`, each paired with the
/// `::`-rooted qualified name it is reachable under.
///
/// The enumerating twin of [`lookup_var_in_namespace`] — same traversal,
/// same rule about which frames count ([`ScopeKind::Namespace`] /
/// [`ScopeKind::Global`] only, never a proc's or method's locals), so a
/// consumer that indexes these and one that looks a single name up can
/// never disagree about what a namespace's variable table holds.
///
/// Used by the cross-document workspace index: a namespace variable is the
/// one kind of variable that has a name every document can spell, so it is
/// the one kind worth lifting out of a single document's scope tree.
#[must_use]
pub fn namespace_variables(root: &Scope) -> Vec<(String, &VarDef)> {
    fn walk<'a>(ns: &str, node: &'a Scope, out: &mut Vec<(String, &'a VarDef)>) {
        if matches!(node.kind, ScopeKind::Namespace | ScopeKind::Global) {
            for var in node.variables.values() {
                out.push((crate::naming::qualify(ns, &var.name), var));
            }
        }
        for child in &node.children {
            let child_ns = advance_command_resolution_namespace(ns, child);
            walk(&child_ns, child, out);
        }
    }
    let mut out = Vec::new();
    walk("::", root, &mut out);
    // `Scope::variables` is a `HashMap`, so the walk's per-node order is the
    // process hash seed's; sort by declaration span (then name) for a stable,
    // meaningful index order — the same reasoning as `sorted_by_span` on the
    // proc/class side.
    out.sort_by(|(qa, a), (qb, b)| {
        a.definition_span
            .start()
            .cmp(&b.definition_span.start())
            .then(a.definition_span.end().cmp(&b.definition_span.end()))
            .then_with(|| qa.cmp(qb))
    });
    out
}

/// One local **alias** of a namespace/global cell: the cell it names, and the
/// [`VarDef`] holding the alias.
///
/// See [`variable_alias_links`].
#[derive(Debug, Clone, Copy)]
pub struct VariableAliasLink<'a> {
    /// The `::`-rooted cell the alias binds to (`VarDef::link_target`).
    pub cell: &'a str,
    /// The alias record itself — its [`VarDef::link_target_span`] is the word
    /// a rename of `cell` must rewrite, and its own `definition_span` /
    /// `references` are the local spelling.
    pub var: &'a VarDef,
}

/// Every variable in `root` that **aliases** a namespace/global cell — a
/// `variable v`, `global v`, `namespace upvar ns v local`, or `upvar #0 ::ns::v
/// local` — paired with the cell it binds.
///
/// The alias counterpart of [`namespace_variables`], and the second half of
/// the same rule: `namespace_variables` enumerates the cells a document
/// *declares*, this enumerates the ones it *binds to*.  Unlike declarations,
/// an alias can live in any scope and in any namespace — a global `proc p {}
/// { namespace upvar ::ns v local; … }` binds `::ns::v` from `::`, declaring
/// nothing in `::ns` and writing no qualified occurrence — so both consumers
/// need this walk to answer completely:
///
/// * the workspace index, so a rename of `::ns::v` visits every document that
///   binds the cell rather than only those declaring or spelling it
///   (`WorkspaceIndex::documents_aliasing_variable`);
/// * the rename itself, so the word naming the cell is the word rewritten.
///
/// Every scope kind is walked, precisely because a proc's locals are where
/// aliases live.
#[must_use]
pub fn variable_alias_links(root: &Scope) -> Vec<VariableAliasLink<'_>> {
    fn walk<'a>(node: &'a Scope, out: &mut Vec<VariableAliasLink<'a>>) {
        for var in node.variables.values() {
            if let Some(cell) = var.link_target.as_deref() {
                out.push(VariableAliasLink { cell, var });
            }
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    // `Scope::variables` is a `HashMap`, so the per-node order is the process
    // hash seed's; sort by declaration span (then cell) for the same reason
    // `namespace_variables` does — a stable, source-ordered index.
    out.sort_by(|a, b| {
        a.var
            .definition_span
            .start()
            .cmp(&b.var.definition_span.start())
            .then(
                a.var
                    .definition_span
                    .end()
                    .cmp(&b.var.definition_span.end()),
            )
            .then_with(|| a.cell.cmp(b.cell))
    });
    out
}

/// Bundles the field-disjoint borrows [`Analyser::finalise_invocation_resolutions`]'s
/// call-site "is `qualified` known, for a call at `call_off`?" predicate
/// needs, and the small body/enclosing-definition/liveness helpers it's
/// built from — extracted so the loop that builds and consults it doesn't
/// blow that function's line budget. `A` is left generic over the
/// alias-map value type (only `contains_key` is used) so this doesn't need
/// to name `command_aliases`'s value type explicitly.
struct KnownPredicateCtx<'a, A> {
    builtins: &'a HashSet<String>,
    renamed_away: &'a HashSet<String>,
    procs: &'a HashMap<String, ProcDef>,
    classes: &'a HashMap<String, ClassDef>,
    aliases: &'a HashMap<String, A>,
    renames: &'a HashMap<String, String>,
    alias_offsets: &'a HashMap<String, u32>,
    rename_offsets: &'a HashMap<String, u32>,
    deleted_commands: &'a HashMap<String, u32>,
    reachable_call_offsets: &'a HashMap<String, u32>,
}

impl<A> KnownPredicateCtx<'_, A> {
    /// Whether byte offset `off` falls inside any proc/class body recorded
    /// so far — a local restatement of
    /// `AnalysisResult::offset_is_inside_any_definition_body` over the
    /// field-disjoint borrows above, since a method call on `result` (the
    /// whole struct) would conflict with the `&mut
    /// result.command_invocations` borrow the caller's loop holds.
    fn offset_inside_any_body(&self, off: u32) -> bool {
        self.procs
            .values()
            .any(|p| p.body_span.start() <= off && off < p.body_span.end())
            || self
                .classes
                .values()
                .any(|c| c.body_span.start() <= off && off < c.body_span.end())
    }

    /// The qualified name of the innermost proc/class body containing
    /// `off`, mirroring `AnalysisResult::enclosing_definition_qualified_name`
    /// for the same borrow-splitting reason as `offset_inside_any_body`.
    fn enclosing_definition(&self, off: u32) -> Option<&str> {
        self.procs
            .values()
            .map(|p| (p.qualified_name.as_str(), p.body_span))
            .chain(
                self.classes
                    .values()
                    .map(|c| (c.qualified_name.as_str(), c.body_span)),
            )
            .filter(|(_, span)| span.start() <= off && off < span.end())
            .min_by_key(|(_, span)| span.end() - span.start())
            .map(|(qn, _)| qn)
    }

    /// Whether `qualified`'s fact — a proc/class definition, a `rename`
    /// target, or an `interp alias` target, established at `fact_off` — is
    /// still live *for a call at `call_off`*: no `rename NAME {}` / `interp
    /// alias {} NAME {}` deletion of `qualified` itself has been recorded
    /// *after* that offset (a proc/class/rename/alias target
    /// that was later renamed away must not still count as known —
    /// calling it fails "invalid command name" in real Tcl, confirmed
    /// against tclsh 8.6.14). Mirrors `fact_superseded_by_deletion` in
    /// `diagnostics/validity.rs` (the arity resolver's answer to the same
    /// "most recent fact: live definition or deletion?" question) rather
    /// than re-deriving it: a name deleted and then re-established under
    /// the same name (a fresh `proc`, `rename`, or `interp alias`) is live
    /// again, so only a deletion that postdates this specific fact's own
    /// establishing offset disqualifies it. `deleted_commands` stores only
    /// the last-seen deletion offset per name, which — since the walk
    /// visits statements in source order — is always the most recent one.
    ///
    /// Call-site and conditional-body aware the same way
    /// [`Analyser::fact_live_for_call`] is (the W123 pass's answer to the
    /// identical question) — a namespaced local candidate must not lose to
    /// the global one just because *some later* deletion exists, when this
    /// specific call runs before it: `proc bar
    /// {}`, `namespace eval foo { proc bar {}; proc caller {} { bar } }`,
    /// `foo::caller`, `rename foo::bar {}` still resolves `bar` (called
    /// from `foo::caller`, before the rename) to `::foo::bar`, not the
    /// global `::bar` — confirmed against tclsh 8.6.14 — because
    /// `foo::caller`'s own top-level invocation already ran before the
    /// rename.
    ///
    /// The enclosing definition need not be called at the top level
    /// *itself* — [`Analyser::reachable_call_offsets`] answers the
    /// transitive question, so an arbitrarily deep chain of
    /// enclosing definitions bottoming out at a real top-level call counts,
    /// while a mutual-recursion cycle no top-level call enters does not.
    fn live_for_call(&self, qualified: &str, fact_off: u32, call_off: u32) -> bool {
        let Some(&del_off) = self.deleted_commands.get(qualified) else {
            return true;
        };
        if del_off <= fact_off {
            return true;
        }
        if self.offset_inside_any_body(del_off) {
            return true;
        }
        if !self.offset_inside_any_body(call_off) {
            return call_off <= del_off;
        }
        self.enclosing_definition(call_off)
            .and_then(|qn| self.reachable_call_offsets.get(qn))
            .is_some_and(|&t| t < del_off)
    }

    fn known(&self, qualified: &str, call_off: u32) -> bool {
        self.user_definition_known(qualified, call_off)
            || (self.aliases.contains_key(qualified)
                && self
                    .alias_offsets
                    .get(qualified)
                    .is_none_or(|&off| self.live_for_call(qualified, off, call_off)))
            || (self.renames.contains_key(qualified)
                && self
                    .rename_offsets
                    .get(qualified)
                    .is_none_or(|&off| self.live_for_call(qualified, off, call_off)))
            || (self.builtins.contains(qualified.trim_start_matches(':'))
                && !self.renamed_away.contains(qualified))
    }

    /// Whether this candidate is specifically a proc/class definition which
    /// is live for this call.  Kept separate from [`Self::known`] so indexed
    /// reference settlement can preserve a position-sensitive definition
    /// target without mistaking a builtin, alias, or rename target for that
    /// historical definition.
    fn user_definition_known(&self, qualified: &str, call_off: u32) -> bool {
        self.procs
            .get(qualified)
            .is_some_and(|p| self.live_for_call(qualified, p.name_span.start(), call_off))
            || self
                .classes
                .get(qualified)
                .is_some_and(|c| self.live_for_call(qualified, c.name_span.start(), call_off))
    }
}

/// Record the candidate which the local, position-sensitive command table
/// selected, including whether it is a navigable proc/class definition.
fn record_known_winner<A>(
    inv: &mut crate::signature_scan::types::SignatureCommandInvocation,
    resolved: &str,
    winner: &str,
    known_ctx: &KnownPredicateCtx<'_, A>,
    call_off: u32,
) {
    inv.resolved_user_definition = known_ctx.user_definition_known(winner, call_off);
    if winner != resolved {
        inv.resolved_qualified_name = Some(winner.to_owned());
    }
}

/// The [`VarDef`] a fully qualified `target` (always `::`-rooted; see
/// [`crate::analyser::handlers::Analyser::apply_state_transitions`]'s
/// convention for a `global` alias) names, when it was declared by a *literal* `set` whose own
/// spelling already carried some or all of its namespace qualification
/// (`set ::tolComp val`, or `set Bar::baz val` written inside `namespace
/// eval Foo`) — [`define_var`] never re-qualifies a name it's given, it
/// only strips a `$`/`${…}` wrapper and an array index
/// ([`normalise_var_name`]), so such a write's stored key is `target`
/// itself (or a suffix of it), never the bare tail
/// [`lookup_var_in_namespace`] expects.
///
/// Restricted to the same [`ScopeKind::Namespace`] / [`ScopeKind::Global`]
/// node kinds as [`lookup_var_in_namespace`] (a proc-local `set ::x val`
/// stores under the *proc's* own table, not reachable here — same
/// documented trade-off `lookup_var_in_scope_chain` already accepts for the
/// general case; only the realistic top-level / namespace-body shape is
/// needed here). Matches by exact
/// `VarDef::name` equality against `target` rather than a table lookup,
/// since the stored key can be any literal spelling that *resolves* to
/// `target`, not necessarily `target`'s own exact text.
#[must_use]
fn lookup_var_by_literal_qualified_name<'a>(root: &'a Scope, target: &str) -> Option<&'a VarDef> {
    if matches!(root.kind, ScopeKind::Namespace | ScopeKind::Global)
        && let Some(v) = root.variables.values().find(|v| v.name == target)
    {
        return Some(v);
    }
    root.children
        .iter()
        .find_map(|child| lookup_var_by_literal_qualified_name(child, target))
}

/// The [`VarDef`] a fully qualified `target` names, trying both storage
/// conventions a direct (non-alias) declaration can use: the bare-tail
/// table key [`lookup_var_in_namespace`] expects (a `variable`-declared
/// namespace cell, or an unqualified top-level `set`), then — if that
/// misses — the literal-verbatim key [`lookup_var_by_literal_qualified_name`]
/// expects (a `set` whose own spelling already carried its qualification).
/// The single entry point `tcl_lsp_core::definition::linked_var_reference_spans`
/// needs to fold a `global`/`variable`/`namespace upvar`
/// alias's target back to its canonical cell regardless of which way the
/// cell itself was spelled.
#[must_use]
pub fn lookup_var_by_qualified_name<'a>(root: &'a Scope, target: &str) -> Option<&'a VarDef> {
    let (target_ns, base_name) = crate::naming::key_holder_and_tail(target);
    lookup_var_in_namespace(root, target_ns, base_name)
        .or_else(|| lookup_var_by_literal_qualified_name(root, target))
}

/// The fully qualified name (`::ns::name`) a *direct* variable
/// declaration at `def_span` would carry, if some `global` / `variable`
/// / `namespace upvar` alias elsewhere pointed at it — the inverse of
/// [`lookup_var_in_namespace`]: that function resolves a known qualified
/// name to its declaring [`VarDef`]; this one goes the other way,
/// resolving an already-known declaration to the qualified name an alias
/// would need to name it by.
///
/// Used to check whether a plain declaration with no `link_target` of
/// its own (`link_target: None` — it isn't an alias, so it was never
/// given one) is nonetheless the *canonical cell* an alias in another
/// scope names via its own `link_target` (a top-level `set tolComp` /
/// `set ::tolComp`, aliased inside a
/// proc via `global tolComp`, needs Find-References/Rename queried from
/// *either* side to reach both — querying from the alias already finds
/// the cell via [`lookup_var_by_qualified_name`], but the reverse
/// direction, querying from the cell itself, had no way to find the alias
/// back without this).
///
/// Same whole-tree walk and namespace-accumulation rule as
/// [`lookup_var_in_namespace`], restricted to the same
/// [`ScopeKind::Namespace`] / [`ScopeKind::Global`] node kinds — matches
/// by `definition_span` (a real declaration's span is unique to it;
/// callers must not pass an empty span, which several unrelated
/// declaration-less seeds can share, per [`VarDef::definition_span`]'s
/// own doc) rather than by name, since the caller doesn't know which
/// scope holds `def_span` ahead of time.
#[must_use]
pub fn qualified_name_for_var_decl(root: &Scope, def_span: tcl_lexer::Span) -> Option<String> {
    fn walk(ns: &str, node: &Scope, def_span: tcl_lexer::Span) -> Option<String> {
        if matches!(node.kind, ScopeKind::Namespace | ScopeKind::Global)
            && let Some(v) = node
                .variables
                .values()
                .find(|v| v.definition_span == def_span)
        {
            // A literal write's own spelling can already be absolute
            // (`set ::tolComp val` stores `name == "::tolComp"` verbatim —
            // `define_var` never re-qualifies what it's given, see
            // `lookup_var_by_literal_qualified_name`'s doc) — prefixing
            // again would double it (`"::::tolComp"`, matching nothing).
            // Only a *bare* tail (the `variable`/`global` convention, or an
            // unqualified literal `set`) needs `ns` prepended.
            return Some(if v.name.starts_with("::") {
                v.name.clone()
            } else if ns == "::" {
                format!("::{}", v.name)
            } else {
                format!("{ns}::{}", v.name)
            });
        }
        node.children.iter().find_map(|child| {
            let child_ns = advance_command_resolution_namespace(ns, child);
            walk(&child_ns, child, def_span)
        })
    }
    walk("::", root, def_span)
}

impl Analyser {
    /// Resolve the current scope path to a borrow of the active
    /// [`Scope`] inside [`Self::result`]. Convenience wrapper
    /// around [`scope_at`] using ``self.current_scope_path`` as
    /// the path; falls back to the global scope if the path
    /// has gone stale (shouldn't happen during a healthy walk).
    #[must_use]
    pub fn current_scope(&self) -> &Scope {
        scope_at(&self.result.global_scope, &self.current_scope_path)
            .unwrap_or(&self.result.global_scope)
    }

    /// Mutable counterpart to [`Self::current_scope`].
    pub fn current_scope_mut(&mut self) -> &mut Scope {
        let path = self.current_scope_path.clone();
        scope_at_mut(&mut self.result.global_scope, &path)
            .expect("current_scope_path must be valid")
    }

    /// Walk every `Var` token in a segmented command and call
    /// [`Self::record_var_read`] for each.  This is how the
    /// analyser tracks `$x` substitutions in arg positions
    /// (`puts $x`, `string length $name`, etc.) — without it,
    /// `VarDef.references` would carry only the registry `VarRead`-role
    /// name words (`set x`, `info exists x`) collected at its end.
    ///
    /// The token-text helper uses [`tcl_lexer::SourceMap`] to
    /// recover each `$name` token's textual content from the
    /// source bytes — `Var` tokens carry only their span, not
    /// the inner name.  The `$` prefix is stripped; `${name}`
    /// braced forms are decoded down to `name`.
    pub fn record_arg_var_reads(
        &mut self,
        cmd: &crate::segmenter::SegmentedCommand,
        scope_path: &[usize],
    ) {
        self.record_arg_var_reads_with_event_capture(cmd, scope_path, None, None);
    }

    /// Record the variables the words of `cmd` read outside substitutions.
    fn record_written_var_reads(
        &mut self,
        cmd: &crate::segmenter::SegmentedCommand,
        scope_path: &[usize],
    ) {
        // Collect (name, span) tuples in a first pass so the
        // source borrow releases before we mutate `self` via
        // `record_var_read`.  Token spans that exceed the
        // source bounds (which happens in test harnesses that
        // pass synthetic tokens against an empty source) are
        // silently skipped — they aren't reading anything
        // meaningful.
        let source_len = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
        // Each read carries whether it used the `${…}` brace form, whose
        // content is a *literal* name: `${$n}` reads the variable called `$n`,
        // not `n`.
        let mut reads: Vec<(String, tcl_lexer::Span, bool)> = Vec::new();
        for tok in &cmd.all_tokens {
            if tok.kind != tcl_lexer::TokenType::Var {
                continue;
            }
            if tok.span.end() > source_len {
                continue;
            }
            let Some(name) = var_name_from_span(&self.source, tok.span) else {
                continue;
            };
            let braced = self
                .source
                .get(tok.span.start() as usize..tok.span.end() as usize)
                .is_some_and(|t| t.starts_with("${"));
            reads.push((name.to_string(), tok.span, braced));
        }
        for (name, span, braced) in reads {
            self.record_var_read_braced(&name, span, scope_path, braced);
        }
    }

    pub(super) fn record_arg_var_reads_with_event_capture(
        &mut self,
        cmd: &crate::segmenter::SegmentedCommand,
        scope_path: &[usize],
        event_region_end: Option<usize>,
        control_body_owners: Option<&Arc<[Span]>>,
    ) {
        use tcl_lexer::TokenType;
        self.record_written_var_reads(cmd, scope_path);

        // `$var` reads also occur inside command substitutions
        // (`[…]`) and braced `expr` / condition arguments, which the
        // main body walk treats as opaque tokens.  Collect those
        // here too so `VarDef.references` is complete for the
        // references / document-highlight providers and the
        // minifier's rename pass.  `record_var_read` no-ops on names
        // that aren't in the current scope, so liberal collection is
        // safe.
        if let Some(registry) = self.registry.as_deref() {
            let mut extra: Vec<VarReadSite> = Vec::new();
            let mut runtime_eval = (self.profile.is_irules()
                && !self.result.irules_runtime_eval_seen)
                .then_some(false);
            let lexer_config = self.lexer_config();
            let cmd_name = cmd.texts.first().map_or("", String::as_str);
            let post: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
            let expr_idx: std::collections::HashSet<usize> = registry
                .arg_indices_for_role(cmd_name, &post, tcl_registry::ArgRole::Expr)
                .into_iter()
                .collect();
            // Top-level command-substitution tokens, and — for capture only —
            // those written in an array index.
            let mut capture_revoked = false;
            let mut capture = event_region_end.map(|region_end| EventSubstitutionCapture {
                region_end,
                remaining_depth: crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.0,
                owners: control_body_owners.cloned(),
                sites: &mut self.result.event_substitution_commands,
                revoked: &mut capture_revoked,
            });
            for tok in &cmd.all_tokens {
                let event_sites = capture
                    .as_mut()
                    .filter(|_| matches!(tok.kind, TokenType::Cmd | TokenType::Var))
                    .map(EventSubstitutionCapture::reborrow);
                if tok.kind == TokenType::Var {
                    collect_index_reads(&self.source, tok.span, registry, lexer_config, &mut extra);
                }
                if tok.kind == TokenType::Cmd {
                    collect_cmd_subst_reads(
                        &self.source,
                        *tok,
                        registry,
                        lexer_config,
                        &mut extra,
                        event_sites,
                        &mut runtime_eval,
                    );
                    if let Some(capture) = &mut capture {
                        capture_open_quoted_substitution(
                            &self.source,
                            *tok,
                            registry,
                            lexer_config,
                            capture.reborrow(),
                            runtime_eval,
                        );
                    }
                } else if let Some(capture) = event_sites {
                    capture_array_index_substitutions(
                        &self.source,
                        *tok,
                        registry,
                        lexer_config,
                        capture,
                        runtime_eval,
                    );
                }
            }
            // Braced expr arguments, and Jim's `$(…)`.
            let braced = cmd.argv.iter().enumerate().skip(1);
            let braced = braced
                .filter(|(i, arg)| arg.kind == TokenType::Str && expr_idx.contains(&(i - 1)))
                .map(|(_, arg)| arg);
            let sugar = cmd.all_tokens.iter();
            for arg in braced.chain(sugar.filter(|tok| tok.kind == TokenType::ExprSugar)) {
                collect_expr_reads(
                    &self.source,
                    *arg,
                    registry,
                    lexer_config,
                    &mut extra,
                    capture
                        .as_mut()
                        .and_then(|capture| capture.for_expression(&self.source, cmd, *arg)),
                    &mut runtime_eval,
                );
            }
            // Registry `VarRead`-role name words of this command itself
            // (`info exists m`, `array get m`) — a use site of `m` exactly as
            // `$m` is, and one the `$`-token walk above cannot see because
            // there is no `$` to see.
            collect_name_role_reads(cmd, registry, &mut extra);
            collect_template_reads(&self.source, cmd, registry, lexer_config, &mut extra);
            if runtime_eval == Some(true) {
                self.result.irules_runtime_eval_seen = true;
                self.clear_event_substitution_commands();
            } else if capture_revoked {
                self.clear_event_substitution_commands();
            }
            for site in extra {
                self.record_var_read_braced(&site.name, site.span, scope_path, site.braced_literal);
            }
        }
    }

    /// Record the variables that the expression in the braced word `token`
    /// reads, in the scope at `scope_path`.
    pub(super) fn record_expression_reads(&mut self, token: Token, scope_path: &[usize]) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let mut reads = Vec::new();
        collect_expr_reads(
            &self.source,
            token,
            &registry,
            self.lexer_config(),
            &mut reads,
            None,
            &mut None,
        );
        for site in reads {
            self.record_var_read_braced(&site.name, site.span, scope_path, site.braced_literal);
        }
    }

    /// Compute the scope-resolved qualified name for a command
    /// invocation at `scope_path`.
    ///
    /// Delegates the "what namespace does an unqualified call here
    /// resolve against" question to [`Self::command_resolution_namespace`]
    /// (the same rule [`command_resolution_namespace_at`] applies
    /// post-walk, so the two can't disagree), then picks the
    /// most-specific candidate from
    /// [`crate::naming::bareword_resolution_candidates`] — which already
    /// encodes Tcl's real "current namespace, then global" two-step rule
    /// for both bare names and relative names with embedded `::`
    /// (`inner::p` resolves against the current namespace before falling
    /// back to global — it is *not* unconditionally global-rooted).  A
    /// leading-`::` name is already absolute and comes back unchanged.
    ///
    /// Returned strings are intended for matching against
    /// [`super::types::ProcDef::qualified_name`] in references
    /// / document-highlight / rename providers.  The value is
    /// not authoritative for runtime dispatch — it's a
    /// candidate that lets call-site → declaration matching
    /// resolve relative call shapes.  During the walk this is the
    /// *local-first* candidate; once the whole file is walked,
    /// [`Self::finalise_invocation_resolutions`] applies Tcl's
    /// existence check and demotes the guess to the global
    /// candidate when the local one names nothing the file (or the
    /// registry) defines.
    #[must_use]
    pub fn resolve_command_qualified_name(&self, cmd_name: &str, scope_path: &[usize]) -> String {
        let ns = self.command_resolution_namespace(scope_path);
        crate::naming::bareword_resolution_candidates(&ns, cmd_name)
            .into_iter()
            .next()
            .unwrap_or_else(|| format!("::{cmd_name}"))
    }

    /// Post-walk pass: settle each invocation's `resolved_qualified_name`
    /// with Tcl's real two-step existence rule.
    ///
    /// The walk stores the *local-first* candidate (`::ns::inner::p` for an
    /// `inner::p` call inside `::ns`), but Tcl only dispatches there when
    /// that command **exists** — otherwise it falls back to the global
    /// candidate (`::inner::p`).  Existence can't be tested mid-walk: a proc
    /// body's calls resolve at call time, so a local candidate defined
    /// *later in the file* still wins (confirmed against tclsh 8.6).  This
    /// runs after the walk, when `all_procs` / `all_classes` /
    /// `command_aliases` / `renamed_commands` are complete, and demotes the
    /// guess to the global candidate when the local one names nothing known
    /// — a user definition or a registry builtin (`puts` inside a namespace
    /// resolves to `::puts`, not `::ns::puts`).
    ///
    /// When *neither* candidate is known (a cross-file proc), the
    /// local-first guess is kept: same-file consumers
    /// (`graphs`, `minify`) find no same-file definition either way, and
    /// the cross-file reference matchers treat the field as a candidate,
    /// not ground truth.
    /// Registry builtin names renamed away (`rename puts ::a::p`) or
    /// deleted (`rename puts ""` / an `interp alias` deletion) anywhere in
    /// the file — no longer callable under their original name (C raises
    /// `invalid command name`), so the registry name must not count as
    /// existing. Gates only [`Self::finalise_invocation_resolutions`]'s
    /// registry-builtin clause; user procs/classes keep that function's
    /// whole-file semantics (a proc/class's own deletion is instead gated
    /// per qualified name, via `deleted_commands` directly).
    fn renamed_away_builtin_names(&self) -> std::collections::HashSet<String> {
        self.result
            .renamed_commands
            .values()
            .cloned()
            .chain(self.deleted_commands.keys().cloned())
            .collect()
    }

    /// Build [`Analyser::reachable_call_offsets`]: the earliest offset at
    /// which each resolved qualified name is *provably reached* by the
    /// file's own top-level execution.
    ///
    /// The base case is a call whose own site is not inside any proc/class
    /// body — that call runs where it is written. The recursive case is a
    /// call inside some definition `E`'s body: it runs whenever `E` runs, so
    /// it inherits `E`'s own earliest reachable offset
    /// (`proc helper {}`, `proc inner {} { helper }`, `proc outer {} { inner
    /// }`, `outer`, `rename helper {}` — tclsh8.6/9.0 run this clean,
    /// because `outer`'s top-level call reaches `helper` two bodies deep,
    /// before the rename).
    ///
    /// Computed as a monotone least-fixpoint over the call graph rather
    /// than a memoised recursion: offsets only ever decrease, so the loop
    /// terminates, and a mutual-recursion cycle with no top-level entry
    /// simply never acquires a value (`None` — unreachable) instead of
    /// recursing forever.
    ///
    /// Read by [`Self::finalise_invocation_resolutions`]'s `live_for_call`
    /// and by [`Self::fact_live_for_call`] as the "was this call's enclosing
    /// definition itself reached before the deletion" escape hatch.
    ///
    /// # A body edge may raise a callee's offset but never lower a base one
    ///
    /// A call site's *presence* in a body is not proof that the body reaches
    /// it. `proc a {} { if {0} { b } }` never calls `b`, so `a`'s own
    /// earliest offset says nothing about when `b` first runs — yet the
    /// unrestricted fixpoint would hand `b` (and everything `b` calls) `a`'s
    /// early offset, which then reads as "reached before the deletion" and
    /// silently withdraws a correct W123.
    ///
    /// Oracle (tclsh8.6): with `proc b {}
    /// { helper }`, `proc a {} { if {0} { b } }`, `a`, `rename helper {}`,
    /// `b` — the final `b` really does fail with `invalid command name
    /// "helper"`.
    ///
    /// The precise rule would drop edges inside regions a constant-branch
    /// analysis proves unreachable, but those facts do not exist yet here:
    /// SCCP runs later, over the IR this analyser's result feeds, so
    /// consulting it at edge-collection time would be circular. What is
    /// available is the base case itself, so the fixpoint keeps a
    /// **weaker, non-circular** rule:
    ///
    /// > a body edge may only ever *add* a callee offset, never *lower* a
    /// > base top-level one.
    ///
    /// A callee with its own top-level call site has an offset that is
    /// already a fact about real execution; a speculative path through some
    /// body may not undercut it. A callee with no top-level call site keeps
    /// the optimistic answer — the chain is the only evidence there is.
    ///
    /// This is deliberately approximate in the sound direction for the
    /// chained-call shapes above and deliberately optimistic elsewhere. It does not
    /// catch a dead edge to a callee that is never called at top level at
    /// all, and it can raise an offset for a *live* body edge whose callee
    /// also has a later top-level call.
    fn compute_reachable_call_offsets(&self) -> HashMap<String, u32> {
        let mut reachable: HashMap<String, u32> = HashMap::new();
        // Callees with a top-level (non-body) call site. Their offsets are
        // observations of real execution, so body edges may not lower them.
        let mut has_base_offset: HashSet<&str> = HashSet::new();
        // Call-graph edges: `enclosing definition -> callee`, for every
        // invocation whose own site sits inside a body.
        let mut body_edges: Vec<(&str, &str)> = Vec::new();
        for inv in &self.result.command_invocations {
            let Some(qualified) = inv.resolved_qualified_name.as_deref() else {
                continue;
            };
            let call_off = inv.range.start();
            if !self.result.offset_is_inside_any_definition_body(call_off) {
                has_base_offset.insert(qualified);
                reachable
                    .entry(qualified.to_string())
                    .and_modify(|off| *off = (*off).min(call_off))
                    .or_insert(call_off);
                continue;
            }
            if let Some(enclosing) = self.result.enclosing_definition_qualified_name(call_off) {
                body_edges.push((enclosing, qualified));
            }
        }
        loop {
            let mut changed = false;
            for &(enclosing, callee) in &body_edges {
                let Some(&reached) = reachable.get(enclosing) else {
                    continue;
                };
                match reachable.get_mut(callee) {
                    Some(off) if *off <= reached => {}
                    Some(_) if has_base_offset.contains(callee) => {}
                    Some(off) => {
                        *off = reached;
                        changed = true;
                    }
                    None => {
                        reachable.insert(callee.to_string(), reached);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        reachable
    }

    /// The implicit `namespace path` each recorded call site carries, indexed
    /// alongside `command_invocations`.
    ///
    /// Computed up front, before [`Self::finalise_invocation_resolutions`]
    /// borrows that vector mutably, because the lookup reads the scope tree
    /// living on the same `result`.
    fn implicit_invocation_namespace_paths(&self) -> Vec<&'static [&'static str]> {
        self.result
            .command_invocations
            .iter()
            .map(|inv| {
                implicit_command_namespace_path_at(&self.result.global_scope, inv.range.start())
            })
            .collect()
    }

    pub(super) fn finalise_invocation_resolutions(&mut self) {
        // Populate the per-dialect builtin-name cache before splitting field
        // borrows below (`builtin_command_names` needs `&mut self`).
        let _ = self.builtin_command_names();
        let Some(builtins) = self.builtin_names.as_ref() else {
            return;
        };
        // `&'static DialectProfile`, not a borrow of `self` — safe to read
        // after the field-splitting `result` borrow below, unlike an `&self`
        // method call (which is why the math-function existence check the
        // mathfunc branch uses is a free function, not `Analyser::profile`
        // plus an instance method).
        let dialect = self.profile;
        // Recorded `namespace path` declarations, cloned before borrowing
        // `result` mutably. Entries are passed as written — the shared
        // candidate builder roots a relative entry against the declaring
        // namespace (`namespace path inner` inside `::outer` means
        // `::outer::inner`, never `::inner` — tclsh-pinned; see
        // `command_resolution_candidates`).
        let paths = self.namespace_paths.clone();
        // Expose the recorded paths on the result so command-resolution
        // consumers (definition / hover / signature help) can honour a
        // `namespace path` the same way call-site settling does.
        self.result.namespace_paths.clone_from(&paths);
        // Earliest top-level (non-body) call-site offset per resolved
        // qualified name, from the invocations the walk has already
        // recorded — computed before the mutable loop below so
        // `live_for_call`'s body-call escape hatch can consult it, and cached
        // on `self` so the later W123 /
        // const-dispatch / variable-command passes' `Self::fact_live_for_call`
        // calls reuse the same map instead of rebuilding it.
        self.reachable_call_offsets = self.compute_reachable_call_offsets();
        let implicit_paths = self.implicit_invocation_namespace_paths();
        let renamed_away = self.renamed_away_builtin_names();
        let deleted_commands = &self.deleted_commands;
        let rename_offsets = &self.rename_offsets;
        let reachable_call_offsets = &self.reachable_call_offsets;
        let result = &mut self.result;
        let (procs, classes, aliases, renames) = (
            &result.all_procs,
            &result.all_classes,
            &result.command_aliases,
            &result.renamed_commands,
        );
        let alias_offsets = &result.alias_offsets;
        // See `KnownPredicateCtx` (module level, above `impl Analyser`) for
        // the call-site + conditional-body-aware "is `qualified` known?"
        // predicate this builds — extracted out of this function to stay
        // within the line budget.
        let known_ctx = KnownPredicateCtx {
            builtins,
            renamed_away: &renamed_away,
            procs,
            classes,
            aliases,
            renames,
            alias_offsets,
            rename_offsets,
            deleted_commands,
            reachable_call_offsets,
        };
        for (idx, inv) in result.command_invocations.iter_mut().enumerate() {
            let implicit_path = implicit_paths.get(idx).copied().unwrap_or(&[]);
            if settle_exact_name(inv, &known_ctx) {
                continue;
            }
            // `None` means a background scan that skipped the scope walk; leave
            // its (empty) candidate list untouched.
            let Some(resolved) = inv.resolved_qualified_name.clone() else {
                continue;
            };
            // A math-function invocation's resolved name carries the fixed
            // `tcl::mathfunc` dispatch segment, never the calling namespace —
            // the generic one-hop `{ns}::{name}` strip just below assumes
            // `resolved` is exactly `{callingNamespace}::{name}`, which is
            // false here (it would misparse `::tcl::mathfunc::sin` as if
            // `::tcl::mathfunc` were the calling namespace, silently
            // mis-resolving to an unrelated global command that happens to
            // share the bare tail name — a same-file `proc sin {…}` would
            // hijack `expr {sin(x)}`). `is_mathfunc_call` — set once, at
            // record time, never re-derived by guessing at the resolved
            // string's shape — routes these through the real two-candidate
            // rule instead: the caller's own `tcl::mathfunc` (honouring its
            // `namespace path`, exactly like the VM's own
            // `resolve_command_fqn` does for every command lookup, math
            // functions included), else the global one — `known` plus, for
            // the global candidate only, genuine built-in membership (a
            // local slot is never a built-in; only the true global one
            // ever is).
            if inv.is_mathfunc_call {
                let mathfunc_suffix = format!("::tcl::mathfunc::{}", inv.name);
                let ns: String = match resolved.strip_suffix(mathfunc_suffix.as_str()) {
                    Some("") => "::".to_owned(),
                    Some(prefix) => prefix.to_owned(),
                    // The walk always produces this shape for a mathfunc
                    // invocation; treat an unrecognised one conservatively,
                    // matching the generic path's own fallback below.
                    None => {
                        inv.resolution_candidates = vec![resolved];
                        continue;
                    }
                };
                let path: &[String] = paths.get(&ns).map_or(&[], Vec::as_slice);
                let rel = format!("tcl::mathfunc::{}", inv.name);
                let candidates = crate::naming::command_resolution_candidates(&ns, path, &rel);
                inv.resolution_candidates.clone_from(&candidates);
                let global = format!("::tcl::mathfunc::{}", inv.name);
                let call_off = inv.range.start();
                let winner = candidates.into_iter().find(|c| {
                    known_ctx.known(c, call_off)
                        || (*c == global
                            && crate::tcl_expr_eval::is_known_mathfunc_in_dialect(
                                &inv.name, dialect,
                            ))
                });
                if let Some(w) = winner {
                    record_known_winner(inv, &resolved, &w, &known_ctx, call_off);
                }
                continue;
            }
            // The walk stored the local-first candidate (`{ns}::{name}`);
            // recover the call namespace and re-run the *shared* resolver
            // (`resolve_command_with`, the same rule the optimiser, the
            // uplevel inliner, and the VM dispatch on) now that `known` is
            // complete — with the namespace's recorded `namespace path`
            // (empty when none was declared), so a call the path would
            // catch settles to the path candidate, exactly as it
            // dispatches at run time.
            let suffix = format!("::{}", inv.name);
            let ns: String = match resolved.strip_suffix(suffix.as_str()) {
                Some("") => "::".to_owned(),
                Some(prefix) => prefix.to_owned(),
                // Not the `{ns}::{name}` shape the walk produces.  A folded
                // dynamic head (`${ns}::setdef`) is exactly this case — the
                // written name is not the dispatched one — and the walk
                // already recorded its candidate list from the *folded* name,
                // so settle against that instead of discarding it (without
                // this the local-first guess
                // `::tk::tk::setdef` was never demoted to the global
                // `::tk::setdef` the call really reaches, and find-references
                // from the declaration missed the site).  An unusual spelling
                // with no recorded candidates falls back to the settled
                // name as the sole candidate.
                None => {
                    settle_prebuilt_candidates(inv, resolved, &known_ctx);
                    continue;
                }
            };
            // A frame carrying an *implicit* `namespace path` (a `TclOO`
            // member body's `::oo::Helpers`, registry data — see
            // [`implicit_command_namespace_path_at`]) searches that path
            // between its own current namespace and global.  That current
            // namespace is the object's (`::oo::ObjN`) and has no static
            // spelling, so the walk substitutes global for it — which, left
            // alone, would put the *global* candidate ahead of the path one
            // and invert Tcl's order (tclsh 8.6.16 / 9.0.4: with both
            // `::callback` and `::oo::Helpers::callback` defined, a bare
            // `callback` in a method body reaches the latter).  The
            // unspellable slot is therefore dropped and the implicit path
            // takes its place at the head of the search.
            let declared_path: &[String] = paths.get(&ns).map_or(&[], Vec::as_slice);
            let (search_ns, search_path): (&str, Vec<&str>) = match implicit_path.split_first() {
                Some((first, rest)) => (first, rest.to_vec()),
                None => (
                    ns.as_str(),
                    declared_path.iter().map(String::as_str).collect(),
                ),
            };
            // Record the full ordered candidate list so a cross-document
            // consumer can re-settle this call against a *workspace-wide*
            // existence check — the local-first guess below only sees this
            // file, so a call resolving (via `namespace path`) to a proc
            // defined in another file cannot settle correctly here.
            inv.resolution_candidates =
                crate::naming::command_resolution_candidates(search_ns, &search_path, &inv.name);
            let call_off = inv.range.start();
            let known_here = |c: &str| known_ctx.known(c, call_off);
            if let Some(winner) =
                crate::naming::resolve_command_with(search_ns, &search_path, &inv.name, &known_here)
            {
                record_known_winner(inv, &resolved, &winner, &known_ctx, call_off);
            }
            // No candidate known in this file: keep the local-first guess for
            // cross-file consumers (the reference matchers treat it, and the
            // candidate list above, as candidates rather than ground truth).
        }
        // The constant-`$cmd` dispatch sites are *not* settled here:
        // their value facts come from the compiler's flow-sensitive value
        // model, which needs the CFG/SSA `CompilationUnit` — see
        // `settle_const_dispatches` in the diagnostics phase.  A lexical
        // constant map is last-write-wins across `if`/loop joins and discards
        // the defining literal's writable span, so it cannot answer here.
    }
}

/// Settle an invocation that needs no command resolution: an absolute name is
/// its own sole candidate, and an ensemble dispatch reference already names its
/// target. Returns whether `inv` is one of these.
fn settle_exact_name<A>(
    inv: &mut crate::signature_scan::types::SignatureCommandInvocation,
    known_ctx: &KnownPredicateCtx<'_, A>,
) -> bool {
    if inv.ensemble_dispatch.is_some() {
        if let Some(target) = inv.resolved_qualified_name.clone() {
            settle_prebuilt_candidates(inv, target, known_ctx);
        }
        return true;
    }
    if inv.name.starts_with("::") {
        inv.resolution_candidates = vec![inv.name.clone()];
        inv.resolved_user_definition =
            known_ctx.user_definition_known(&inv.name, inv.range.start());
        return true;
    }
    false
}

/// Settle an invocation whose candidate list was built at **walk** time
/// rather than by [`Analyser::finalise_invocation_resolutions`] — a folded
/// dynamic head, whose written name is not the dispatched one and so does
/// not carry the `{ns}::{name}` shape the namespace recovery needs.
///
/// The first known candidate wins, exactly as
/// [`crate::naming::resolve_command_with`] would.  With no recorded
/// candidates this keeps the pre-existing behaviour: the settled name is the
/// sole candidate.  Without the settlement the walk's local-first guess
/// `::tk::tk::setdef` is never demoted to the global `::tk::setdef` the call
/// really reaches, so find-references from the declaration misses the site
/// while go-to-definition finds it.
fn settle_prebuilt_candidates<A>(
    inv: &mut crate::signature_scan::types::SignatureCommandInvocation,
    resolved: String,
    known_ctx: &KnownPredicateCtx<'_, A>,
) {
    if inv.resolution_candidates.is_empty() {
        inv.resolution_candidates = vec![resolved];
        return;
    }
    let call_off = inv.range.start();
    let winner = inv
        .resolution_candidates
        .iter()
        .find(|c| known_ctx.known(c, call_off))
        .cloned();
    if let Some(winner) = winner {
        record_known_winner(inv, &resolved, &winner, known_ctx, call_off);
    }
}

impl Analyser {
    /// Record a constant string assignment for `var_name` in the
    /// scope at `scope_path`.
    pub fn set_const_string(
        &mut self,
        var_name: &str,
        value: String,
        value_span: Span,
        scope_path: &[usize],
    ) {
        self.const_strings
            .entry(scope_path.to_vec())
            .or_default()
            .insert(var_name.to_string(), (value, value_span));
        // Track whether this binding's *current* value dominates uses after
        // an `if`/`try` join. A conditional write (`conditional_depth > 0`)
        // does not; a straight-line (depth-0) write does and re-establishes
        // dominance over any earlier conditional one (see
        // `nondominating_consts` / `lookup_dominating_const_string`).
        if self.conditional_depth > 0 {
            self.nondominating_consts
                .entry(scope_path.to_vec())
                .or_default()
                .insert(var_name.to_string());
        } else if let Some(set) = self.nondominating_consts.get_mut(scope_path) {
            set.remove(var_name);
        }
    }

    /// Remove constant-value knowledge for `var_name` (re-assigned
    /// dynamically).
    pub fn clear_const_string(&mut self, var_name: &str, scope_path: &[usize]) {
        if let Some(map) = self.const_strings.get_mut(scope_path) {
            map.remove(var_name);
        }
        if let Some(set) = self.nondominating_consts.get_mut(scope_path) {
            set.remove(var_name);
        }
    }

    /// Like [`Self::lookup_const_string`], but only returns a value that
    /// **dominates** this use site — i.e. whose nearest-enclosing-scope
    /// binding was last written straight-line (not inside an `if`/`try`
    /// body). A binding poisoned in [`Self::nondominating_consts`] at the
    /// scope where it is found yields `None`: the value is branch-dependent,
    /// so identity resolution (`source`/`rename` targets) must abstain
    /// rather than pick the last-written branch.
    /// The nearest binding still wins — a poisoned inner binding shadows an
    /// outer dominating one, exactly as Tcl variable scoping would.
    #[must_use]
    pub fn lookup_dominating_const_string(
        &self,
        var_name: &str,
        scope_path: &[usize],
    ) -> Option<&str> {
        for ancestor in ancestor_paths(scope_path) {
            if let Some(map) = self.const_strings.get(&ancestor)
                && let Some((value, _)) = map.get(var_name)
            {
                let poisoned = self
                    .nondominating_consts
                    .get(&ancestor)
                    .is_some_and(|s| s.contains(var_name));
                return if poisoned { None } else { Some(value.as_str()) };
            }
        }
        None
    }

    /// Look up the constant string value for `var_name`, walking
    /// the scope chain from `scope_path` outwards.
    ///
    /// Returns the nearest enclosing scope's value, or `None` if the
    /// var isn't tracked anywhere on the chain.
    #[must_use]
    pub fn lookup_const_string(&self, var_name: &str, scope_path: &[usize]) -> Option<&str> {
        self.lookup_const_string_with_span(var_name, scope_path)
            .map(|(value, _)| value)
    }

    /// Look up the constant string value for `var_name` along
    /// with the source span recorded for the defining ``set``.
    /// Used by the regex-pattern emitters to also tag the
    /// defining ``set var "..."`` value as a `RegexPattern` so
    /// semantic-token highlighting fires on the literal.
    #[must_use]
    pub fn lookup_const_string_with_span(
        &self,
        var_name: &str,
        scope_path: &[usize],
    ) -> Option<(&str, Span)> {
        for ancestor in ancestor_paths(scope_path) {
            if let Some(map) = self.const_strings.get(&ancestor)
                && let Some((value, span)) = map.get(var_name)
            {
                return Some((value.as_str(), *span));
            }
        }
        None
    }

    /// The constant-string value recorded for `base_name` in the namespace
    /// whose fully-qualified, `::`-rooted resolution path is `target_ns`
    /// — the `const_strings` analogue of
    /// [`lookup_var_in_namespace`], needed because a namespace-qualified
    /// reference (`$lexical::body`) must resolve against wherever that
    /// namespace's own `set` lives, not the lexical ancestor chain
    /// [`Self::lookup_const_string_with_span`] walks. `const_strings` is
    /// keyed by scope *path* (`Vec<usize>`), not a [`super::types::Scope`]
    /// reference, so — unlike `lookup_var_in_namespace`'s pure namespace-
    /// string accumulation — this walk must also track the running
    /// child-index path as it descends. Deliberately never a
    /// [`super::types::ScopeKind::Proc`] / [`super::types::ScopeKind::Method`]
    /// node's own table, even when its command-resolution namespace happens
    /// to equal `target_ns`: a proc-local `set` is never the namespace's
    /// own cell, mirroring `lookup_var_in_namespace`'s identical guard.
    #[must_use]
    pub fn lookup_const_string_in_namespace(
        &self,
        target_ns: &str,
        base_name: &str,
    ) -> Option<(&str, Span)> {
        fn walk<'a>(
            ns: &str,
            node: &'a super::types::Scope,
            path: &mut Vec<usize>,
            target: &str,
            name: &str,
            const_strings: &'a std::collections::HashMap<
                Vec<usize>,
                std::collections::HashMap<String, (String, Span)>,
            >,
        ) -> Option<(&'a str, Span)> {
            if ns == target
                && matches!(
                    node.kind,
                    super::types::ScopeKind::Namespace | super::types::ScopeKind::Global
                )
                && let Some(map) = const_strings.get(path.as_slice())
                && let Some((value, span)) = map.get(name)
            {
                return Some((value.as_str(), *span));
            }
            for (i, child) in node.children.iter().enumerate() {
                path.push(i);
                let child_ns = advance_command_resolution_namespace(ns, child);
                if let Some(hit) = walk(&child_ns, child, path, target, name, const_strings) {
                    return Some(hit);
                }
                path.pop();
            }
            None
        }
        let mut path: Vec<usize> = Vec::new();
        walk(
            "::",
            &self.result.global_scope,
            &mut path,
            target_ns,
            base_name,
            &self.const_strings,
        )
    }

    /// Record `set VAR [interp create ...]`'s resolved interpreter-domain
    /// `key` as `var_name`'s value in the scope at `scope_path` — the
    /// interpreter-value-flow analogue of
    /// [`Self::set_const_string`], scope-chain-aware for the same reason:
    /// two unrelated procs binding the same variable name to different
    /// interpreters must never collide.
    pub fn set_interp_var_binding(&mut self, var_name: &str, key: String, scope_path: &[usize]) {
        self.interp_var_bindings
            .entry(scope_path.to_vec())
            .or_default()
            .insert(var_name.to_string(), key);
    }

    /// Remove interpreter-binding knowledge for `var_name` (reassigned to
    /// something else — the reassigned value stops resolving as an
    /// interpreter handle, exactly as [`Self::clear_const_string`] does
    /// for a reassigned constant string).
    pub fn clear_interp_var_binding(&mut self, var_name: &str, scope_path: &[usize]) {
        if let Some(map) = self.interp_var_bindings.get_mut(scope_path) {
            map.remove(var_name);
        }
    }

    /// Look up the interpreter-domain key `var_name` was bound to,
    /// walking the scope chain from `scope_path` outwards — the
    /// interpreter-value-flow analogue of [`Self::lookup_const_string`].
    #[must_use]
    pub fn lookup_interp_var_binding(&self, var_name: &str, scope_path: &[usize]) -> Option<&str> {
        for ancestor in ancestor_paths(scope_path) {
            if let Some(map) = self.interp_var_bindings.get(&ancestor)
                && let Some(key) = map.get(var_name)
            {
                return Some(key.as_str());
            }
        }
        None
    }

    /// Namespace in which an *unqualified* command invoked at
    /// `scope_path` resolves, following Tcl's command-resolution rule:
    /// the call's enclosing namespace, where a proc body resolves
    /// commands in the proc's **defining** namespace (the prefix of its
    /// qualified name) rather than its lexical parent.
    ///
    /// This is deliberately **not** a purely lexical namespace walk.
    /// `proc ::ns::p {...}` declared at top level has defining namespace
    /// `::ns`, so an unqualified `foo` in its body resolves to `::ns::foo`
    /// then `::foo` — even though there is no enclosing `namespace eval`.
    /// A lexical walk (one that skips proc scopes) answers `::` there and
    /// mis-homes everything the body creates or looks up: procs, classes,
    /// ensembles, `namespace import`/`export` targets, and aliases.
    /// Every analyser site that needs "the namespace
    /// current at this point" uses this one rule.
    #[must_use]
    pub(super) fn command_resolution_namespace(&self, scope_path: &[usize]) -> String {
        let mut ns = "::".to_string();
        let mut cursor = &self.result.global_scope;
        for &idx in scope_path {
            let Some(child) = cursor.children.get(idx) else {
                break;
            };
            ns = advance_command_resolution_namespace(&ns, child);
            cursor = child;
        }
        ns
    }

    /// True when `scope_path` descends through a `proc` body scope.
    ///
    /// Gates the E002/E003 arity-shadow order check.  A call inside a
    /// proc body resolves at *call* time — after the whole script has
    /// loaded — so a shadowing proc defined later in the file still
    /// silences the builtin arity check.  A top-level call (module
    /// body, `namespace eval` body, or a conditional) executes in
    /// source order during load, so only a definition that lexically
    /// precedes it shadows.
    #[must_use]
    pub(super) fn scope_path_in_proc_body(&self, scope_path: &[usize]) -> bool {
        let mut cursor = &self.result.global_scope;
        for &idx in scope_path {
            let Some(child) = cursor.children.get(idx) else {
                break;
            };
            // A method body, like a proc body, resolves its calls at call
            // time (after the whole script has loaded), so a later shadowing
            // definition still silences the arity check.
            if matches!(child.kind, ScopeKind::Proc | ScopeKind::Method) {
                return true;
            }
            cursor = child;
        }
        false
    }

    /// True when `scope_path` descends through a `TclOO` method body scope.
    ///
    /// Drives the `in_method` flag on recorded `$obj method` / `[cmd] method`
    /// dispatch sites so the W307 post-pass can apply the OO-specific
    /// suppression signals (`$self` self-reference, `my`/`self` self-dispatch
    /// with method-return inference).
    #[must_use]
    pub(super) fn scope_path_in_method_body(&self, scope_path: &[usize]) -> bool {
        let mut cursor = &self.result.global_scope;
        for &idx in scope_path {
            let Some(child) = cursor.children.get(idx) else {
                break;
            };
            if child.kind == ScopeKind::Method {
                return true;
            }
            cursor = child;
        }
        false
    }

    /// The `(class_qualified, method_name)` of the innermost `TclOO`
    /// method body enclosing `scope_path`, or `None` when the call site
    /// isn't textually inside one.
    ///
    /// Drives `next` / `nextto` arity resolution
    /// (`Analyser::queue_next_arity_candidate`): a method scope's `name`
    /// is always `"{class_qualified}::{method}"` (see
    /// `Analyser::walk_method_body`), split here on the *last* `::` —
    /// safe because a method's own simple name never itself contains
    /// `::`.
    ///
    /// A nested `proc` / lambda body between the method scope and
    /// `scope_path` resets the result to `None`: `next` only resolves
    /// inside the calling frame of the method invocation itself — a
    /// bareword `proc` defined and called from inside a method body runs
    /// in its own, unrelated frame (confirmed against tclsh 9.0.4:
    /// calling `next` from inside such a nested `proc` fails "next may
    /// only be called from inside a method"), so it must not inherit the
    /// enclosing method's context.
    #[must_use]
    pub(super) fn current_method_context(&self, scope_path: &[usize]) -> Option<(String, String)> {
        let mut cursor = &self.result.global_scope;
        let mut found: Option<(String, String)> = None;
        for &idx in scope_path {
            let Some(child) = cursor.children.get(idx) else {
                break;
            };
            match child.kind {
                ScopeKind::Method => {
                    found = child
                        .name
                        .rsplit_once("::")
                        .map(|(cls, method)| (cls.to_string(), method.to_string()));
                }
                ScopeKind::Proc | ScopeKind::ProcScript => found = None,
                ScopeKind::Global | ScopeKind::Namespace | ScopeKind::Uplevel => {}
            }
            cursor = child;
        }
        found
    }

    /// Record a variable read for go-to-definition / find-references.
    ///
    /// Looks for the variable in the scope at `scope_path`; falls
    /// back to the global scope for ``::``- and ``static::``-prefixed
    /// names, and — under a Tcl 8.x dialect (TIP 278) — for a bare
    /// name read at a namespace frame whose namespace has no such
    /// variable but the global namespace does. W210 (read-before-set)
    /// is emitted by the SSA-based pass elsewhere — this helper only
    /// records the reference span.
    pub fn record_var_read(&mut self, name: &str, read_span: Span, scope_path: &[usize]) {
        self.record_var_read_braced(name, read_span, scope_path, false);
    }

    /// [`Self::record_var_read`] for a read whose delimiters make its content
    /// a **literal** name — a `${…}` reference or a brace-quoted word in a
    /// variable-name role (`[set {$n}]`, `info exists {$n}`).
    ///
    /// Braces suppress every substitution, so the content is the name verbatim:
    /// `${$n}` reads the variable *called* `$n`, which Tcl keeps distinct from
    /// `n` (tclsh 9.0.4 / 8.6.14: `set {$n} v; set ${$n}` → `can't read "v"`,
    /// i.e. it read `$n` and got `v`). Stripping the `$` here would land the
    /// reference on the wrong variable and let Find-References / Rename merge
    /// the two.
    pub fn record_var_read_braced(
        &mut self,
        name: &str,
        read_span: Span,
        scope_path: &[usize],
        braced_literal: bool,
    ) {
        let base_name = crate::naming::normalise_var_name_braced(name, braced_literal);
        if base_name.is_empty() {
            return;
        }
        self.record_qualified_var_ref(base_name, read_span, scope_path);
        // An `$arr(idx)` read records the element index on the array var.
        let element = crate::naming::split_array_name_braced(name, braced_literal)
            .1
            .filter(|e| !e.is_empty())
            .map(ToString::to_string);
        if let Some(element) = &element {
            self.record_constraint_element(base_name, element, read_span, scope_path, false);
        }

        // Local scope first.
        let path = scope_path.to_vec();
        let base_owned = base_name.to_string();
        if let Some(scope) = scope_at_mut(&mut self.result.global_scope, &path)
            && let Some(var) = scope.variables.get_mut(&base_owned)
        {
            var.push_reference(read_span);
            if let Some(e) = element {
                var.array_indices.insert(e);
            }
            return;
        }

        // Cross-rule variables — fall back to global scope.
        if base_owned.starts_with("::") || base_owned.starts_with("static::") {
            if let Some(var) = self.result.global_scope.variables.get_mut(&base_owned) {
                var.push_reference(read_span);
                if let Some(e) = element {
                    var.array_indices.insert(e);
                }
            } else if let Some(captured) = self.capture_global_reads.as_mut() {
                // Isolated per-item body: the enclosing global scope is empty
                // here, so a qualified read that would resolve against it in a
                // whole-file analyse is captured for the aggregator to replay on
                // the shell's real global scope.  `name` (not `base_owned`)
                // preserves any `arr(idx)` element for the replay.
                captured.push((name.to_string(), read_span));
            }
        } else if !base_owned.contains("::")
            && self.result.ns_var_global_fallback()
            && scope_at(&self.result.global_scope, &path)
                .is_some_and(|s| s.kind == ScopeKind::Namespace)
            && path_of_reopened_variable(&self.result.global_scope, &path, &base_owned).is_none()
            && let Some(var) = self.result.global_scope.variables.get_mut(&base_owned)
        {
            // TIP 278 — at a **namespace frame**, Tcl 8.x resolves a bare
            // undefined name against the global namespace (never an
            // intermediate namespace; 9.0 dropped even the global hop), so
            // attach the read to the global cell for find-references /
            // rename.  A namespace-local declaration (`variable v`) was
            // caught by the local-scope branch above, so reaching here means
            // the namespace table genuinely lacks the name — exactly the C
            // fallback condition (8.6 `tclVar.c` `TclLookupSimpleVar`).
            var.push_reference(read_span);
            if let Some(e) = element {
                var.array_indices.insert(e);
            }
        } else if !base_owned.contains("::") {
            self.early_var_reads.push(EarlyVarRead {
                scope_path: path,
                name: base_owned,
                element,
                span: read_span,
            });
        }
    }

    /// Attach each read written above the first command that binds its
    /// variable (`if {[info exists v]} {…}; set v 1` in a loop), or in another
    /// `namespace eval` than the one that does, once the walk has bound every
    /// variable of the frame. The others stay, for a document that binds them
    /// in a script this frame passes to a procedure.
    pub(super) fn attach_early_var_reads(&mut self) {
        let root = &mut self.result.global_scope;
        self.early_var_reads.retain_mut(|read| {
            let reopened = scope_at(root, &read.scope_path)
                .filter(|scope| !scope.variables.contains_key(&read.name))
                .and_then(|_| path_of_reopened_variable(root, &read.scope_path, &read.name));
            let path = reopened.as_deref().unwrap_or(&read.scope_path);
            let Some(var) =
                scope_at_mut(root, path).and_then(|scope| scope.variables.get_mut(&read.name))
            else {
                return true;
            };
            var.push_reference(read.span);
            var.array_indices.extend(read.element.take());
            false
        });
    }

    /// [`Self::attach_early_var_reads`] for a body walked alone, whose other
    /// reads the document takes over.
    pub(super) fn attach_body_var_reads(&mut self, body_scope: &[usize]) {
        self.attach_early_var_reads();
        self.early_var_reads
            .retain_mut(|read| read.relativise_scope(body_scope));
    }

    /// The variable names defined so far in the scope at `scope_path` —
    /// the walk-time in-scope candidate set for the W212 / W215
    /// "did you mean…?" suggestions.  Owned strings so callers can keep
    /// the list across later scope mutations.
    #[must_use]
    pub(in crate::analyser) fn scope_variable_names(&self, scope_path: &[usize]) -> Vec<String> {
        scope_at(&self.result.global_scope, scope_path)
            .map_or_default(|s| s.variables.keys().cloned().collect())
    }

    /// Record a **namespace-qualified** variable occurrence (see
    /// [`super::types::QualifiedVarRef`]) so the workspace index can build a
    /// cross-document variable reference set.
    ///
    /// `base_name` is the already-normalised name as written (array index
    /// stripped).  Only a name carrying a `::` qualifier is recorded: it names
    /// one cell in one namespace wherever it is written, so a sibling document
    /// can match it without knowing this document's scope chain.  A relative
    /// qualifier (`app::colors::palette`) is rooted against the occurrence's own
    /// command-resolution namespace — the same rule
    /// `tcl_lsp_core::definition::lookup_var_in_scope_chain` applies to the
    /// cursor's side of the same question, so the two can't disagree.
    ///
    /// Recorded whether or not the cell resolves in *this* document: the
    /// cross-file case is precisely the one where it does not.  Repeated calls
    /// for one token (a write bound by both its dedicated handler and the
    /// registry `VarWrite`-role walk) collapse on the trailing duplicate check.
    fn record_qualified_var_ref(&mut self, base_name: &str, span: Span, scope_path: &[usize]) {
        if !base_name.contains("::") {
            return;
        }
        let ns = self.command_resolution_namespace(scope_path);
        let qualified = crate::naming::qualify(&ns, base_name);
        if self
            .result
            .qualified_var_refs
            .last()
            .is_some_and(|last| last.span == span && last.qualified_name == qualified)
        {
            return;
        }
        self.result
            .qualified_var_refs
            .push(super::types::QualifiedVarRef {
                qualified_name: qualified,
                span,
            });
    }

    /// Post-walk pass: attach each recorded [`super::types::QualifiedVarRef`]
    /// to the [`VarDef`] of the cell it names, when this document declares
    /// that cell.
    ///
    /// The walk itself cannot do this.  `record_var_read`'s own lookup is
    /// scope-table-local, so a *relative*-qualified occurrence
    /// (`$app::colors::palette` written at global scope, naming
    /// `::app::colors::palette`) finds nothing and is dropped — even when the
    /// declaring `namespace eval` sits in the same file.  Resolving at record
    /// time cannot work either: a qualified read may precede
    /// its declaring `namespace eval` textually and still resolve at run time
    /// (tclsh 9.0.4 / 8.6.16: `proc p {} { return $::n::v }; namespace eval n
    /// { variable v 1 }; puts [p]` prints `1`), so the namespace tables are
    /// only complete once the walk is.
    ///
    /// Cost is one pass over this document's namespace-variable set plus one
    /// over its qualified occurrences — both already collected, neither
    /// per-request.
    pub(super) fn attach_qualified_var_references(&mut self) {
        if self.result.qualified_var_refs.is_empty() {
            return;
        }
        let mut by_cell: HashMap<&str, Vec<Span>> = HashMap::new();
        for vref in &self.result.qualified_var_refs {
            by_cell
                .entry(vref.qualified_name.trim_start_matches("::"))
                .or_default()
                .push(vref.span);
        }
        let mut root = std::mem::take(&mut self.result.global_scope);
        attach_qualified_var_refs_to_scope("::", &mut root, &by_cell);
        self.result.global_scope = root;
    }

    /// Record a variable definition in the scope at `scope_path`.
    ///
    /// New definitions are inserted into the scope's `variables` map
    /// and registered into ``result.all_variables`` keyed by
    /// ``"<scope_name>::<base_name>"``.  Re-defining an existing
    /// variable does not overwrite — it only escalates the
    /// `warn_if_unused` flag.
    ///
    /// `tok` is the token of the word that **spells the name**, and its kind
    /// decides how that spelling reads: a brace-quoted word (`TokenType::Str`
    /// — `set {$n} 1`, `foreach {$a} …`) substitutes nothing, so its content
    /// is the literal name, `$` and all.  Tcl keeps `{$n}` and `n` apart
    /// (tclsh 9.0.4 / 8.6.14: `set {$n} v; info exists {$n}` → 1 while
    /// `info exists n` → 0); normalising the `$` away collapsed them into one
    /// `VarDef`, so Find-References answered for both and a rename of `n`
    /// rewrote the `{$n}` word. The array-element suffix still
    /// comes off — `{arr($i)}` is element `$i` of the array `arr`.
    pub fn define_var(
        &mut self,
        name: &str,
        tok: Token,
        scope_path: &[usize],
        warn_if_unused: bool,
        definition_span: Option<Span>,
    ) {
        let braced_literal = tok.kind == TokenType::Str;
        let base_name = crate::naming::normalise_var_name_braced(name, braced_literal);
        if base_name.is_empty() {
            return;
        }
        let base_owned = base_name.to_string();
        let span = definition_span.unwrap_or(tok.span);
        // A structural rebind (the per-item isolated pass re-binding params /
        // instance vars) records no occurrence: the shell walk already did,
        // and the rebind's placeholder token would add a phantom zero-width
        // ref for a `::`-qualified parameter name.
        if !self.structural_rebind {
            self.record_qualified_var_ref(base_name, span, scope_path);
            // Isolated per-item body: a definition landing in the body's own
            // (throwaway) root scope is a fixed global cell the whole-file
            // walk would have written into the *document's* global scope, so
            // capture it for the graft to replay there — the write-side twin
            // of `capture_global_reads`.
            if scope_path.is_empty()
                && let Some(captured) = self.capture_global_defs.as_mut()
            {
                captured.push((name.to_string(), tok, span));
            }
        }
        // A `set arr(idx) …` definition records the element index on the array.
        let element = crate::naming::split_array_name_braced(name, braced_literal)
            .1
            .filter(|e| !e.is_empty())
            .map(ToString::to_string);
        if let Some(element) = element.as_deref().filter(|_| !self.structural_rebind) {
            self.record_constraint_element(base_name, element, span, scope_path, true);
        }

        let path = scope_path.to_vec();
        // First definition of this variable → the W215 reachability check
        // fires here.
        // Done with a short immutable borrow before the mutable scope handle.
        let is_first_def = scope_at(&self.result.global_scope, &path)
            .is_some_and(|s| !s.variables.contains_key(base_name));
        if is_first_def && !self.structural_rebind {
            self.emit_w215_unreachable_name(base_name, element.as_deref(), tok, span, &path);
        }
        let Some(scope) = scope_at_mut(&mut self.result.global_scope, &path) else {
            return;
        };

        if let Some(existing) = scope.variables.get_mut(&base_owned) {
            // Re-definition (`set x` twice) does not overwrite the original
            // declaration span, but its span is recorded as a reference so
            // find-references / rename see every assignment, and it escalates
            // the unused flag.  Array indices accumulate.
            //
            // The last-reference check makes re-definition idempotent per
            // token span: a write site is recorded once even when both its
            // dedicated handler (`incr` / `append` / `dict update`) and the
            // registry `VarWrite`-role walk (`handle_var_binding_command`)
            // bind it — the two run back-to-back for the same word, and a
            // duplicated reference becomes a duplicated (hence overlapping)
            // rename edit downstream.
            if span != existing.definition_span && existing.references.last() != Some(&span) {
                existing.references.push(span);
            }
            if warn_if_unused {
                existing.warn_if_unused = true;
            }
            if let Some(e) = element {
                existing.array_indices.insert(e);
            }
            if let Some(global) = self
                .result
                .all_variables
                .get_mut(&format!("{}::{base_owned}", scope.name))
            {
                *global = scope.variables[&base_owned].clone();
            }
        } else {
            let mut indices = std::collections::BTreeSet::new();
            if let Some(e) = element {
                indices.insert(e);
            }
            let var = VarDef {
                name: base_owned.clone(),
                definition_span: span,
                references: Vec::new(),
                warn_if_unused,
                array_indices: indices,
                link_target: None,
                link_target_span: None,
            };
            scope.variables.insert(base_owned.clone(), var.clone());
            let key = format!("{}::{base_owned}", scope.name);
            self.result.all_variables.insert(key, var);
        }
    }

    /// Record that the local `name` in the scope at `scope_path` aliases the
    /// namespace/global cell `target` (a `global` / `variable` / `namespace
    /// upvar` binding), so Find-References / Rename can unify every alias of the
    /// same cell.  A no-op if the variable wasn't defined (call after
    /// [`Self::define_var`]).
    ///
    /// `target_span` is the span of the **word that names the cell**, which is
    /// not always the declaration word: `variable v` / `global ::ns::v` name
    /// the cell with the very word that introduces the local alias, but
    /// `namespace upvar ::ns v local` / `upvar #0 ::ns::v local` name it one
    /// word earlier.  Recording it is what lets a rename of the cell rewrite
    /// the right word — see [`VarDef::link_target_span`].
    pub fn set_var_link_target(
        &mut self,
        name: &str,
        scope_path: &[usize],
        target: String,
        target_span: Span,
    ) {
        let base = crate::naming::normalise_var_name(name).to_string();
        if let Some(scope) = scope_at_mut(&mut self.result.global_scope, scope_path)
            && let Some(v) = scope.variables.get_mut(&base)
        {
            v.link_target = Some(target);
            v.link_target_span = Some(target_span);
        }
    }

    /// **W215.** Emit when a variable's runtime name (or array element
    /// index) cannot be reached via `$`-substitution, even though it can
    /// be created/read via `set` / `info exists` / `upvar`.  The runtime
    /// name applies Tcl backslash substitution unless the word was
    /// braced (`STR`), since `{...}` preserves every byte verbatim.
    ///
    /// An unreachable name is usually a stray-delimiter typo of an
    /// ordinary nearby name (`set "a}b" 1` for `set ab 1`), so the
    /// message carries a "; did you mean 'X'?" suffix naming the closest
    /// variable already defined in the same scope, when one sits within
    /// the length-scaled edit budget.
    fn emit_w215_unreachable_name(
        &mut self,
        base_name: &str,
        element: Option<&str>,
        tok: Token,
        site_span: Span,
        scope_path: &[usize],
    ) {
        use super::types::Severity;
        use crate::naming::is_brace_substitutable;
        use std::borrow::Cow;

        let braced = tok.kind == TokenType::Str;

        // An unbraced word carrying a live `$var` / `[cmd]` substitution
        // (e.g. `set ns::$k 1`) is not a single literal token: `word_piece`
        // re-braces the substitution piece when reconstructing the word's
        // display text (`ns::$k` -> `"ns::${k}"`, so an adjacent literal
        // suffix can't be misread as part of the variable name), and that
        // reconstruction is what `base_name` is built from. Its `{`/`}`
        // characters are reconstruction artefacts, not text the analyser can
        // attribute to the *runtime* name — the substituted value is
        // unknown until the script actually runs, and for any ordinary
        // value (`k = "client_addr"`) the resulting name is a perfectly
        // ordinary, `$`-reachable one (`ns::client_addr`). Firing W215 on the
        // *name* here would flag the reconstruction, not a real defect —
        // skip that half of the check whenever the source word itself (not
        // the reconstructed text) contains an unresolved substitution.
        // The array-element `)` check below is unaffected: a
        // dynamic index round-trips verbatim (no re-bracing), so it carries
        // no such artefact.
        let name_is_static = braced
            || !self
                .source
                .get(tok.span.start() as usize..tok.span.end() as usize)
                .unwrap_or("")
                .contains(['$', '[']);

        let subst = |s: &str| -> String {
            if s.contains('\\') && !braced {
                tcl_lexer::backslash_subst(s).into_owned()
            } else {
                s.to_string()
            }
        };

        let runtime_name = subst(base_name);
        // The `${…}` delimiting rule is dialect-dependent (Tcl 9 tracks
        // nested braces and `\X` pairs; the 8.x family stops at the first
        // literal `}`) — resolve it from the active dialect's lexer config.
        let nesting = self.lexer_config().braced_var.nests();
        if name_is_static && !is_brace_substitutable(&runtime_name, nesting) {
            let detail = if runtime_name.contains('}') {
                if nesting {
                    "the brace form ``${name}`` ends at the first unbalanced ``}`` not preceded by ``\\`` (and the bare form stops at the first non-word character)"
                } else {
                    "the brace form ``${name}`` ends at the first ``}`` (and the bare form stops at the first non-word character)"
                }
            } else if runtime_name.ends_with('\\') {
                "the brace form ``${name}`` would read the trailing ``\\`` as the start of a 2-char escape and run out of input -- missing close-brace"
            } else if runtime_name.contains('{') {
                "the brace form ``${name}`` has unbalanced ``{`` and runs out of input -- missing close-brace"
            } else {
                "the brace form ``${name}`` cannot match this name"
            };
            let mut message = format!(
                "variable name ``{runtime_name}`` is not reachable via $-substitution; \
                 it can still be created/read via ``set name`` / ``[set \"name\"]`` / \
                 ``info exists`` / ``upvar``, but {detail}"
            );
            let candidates = self.scope_variable_names(scope_path);
            let suggestions = crate::text::suggest_similar(
                &runtime_name,
                candidates
                    .iter()
                    .map(String::as_str)
                    .filter(|name| *name != runtime_name),
                1,
                crate::text::scaled_max_distance_strict(&runtime_name),
            );
            if let Some(best) = suggestions.first() {
                use std::fmt::Write as _;
                let _ = write!(message, "; did you mean '{best}'?");
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W215,
                    site_span,
                    message,
                    Severity::Warning,
                ));
        }

        if let Some(elem) = element {
            let runtime_element: Cow<str> = if elem.contains('\\') && !braced {
                Cow::Owned(tcl_lexer::backslash_subst(elem).into_owned())
            } else {
                Cow::Borrowed(elem)
            };
            if runtime_element.contains(')') {
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::W215,
                        site_span,
                        "array element index contains ')'; the element can be created \
                              and read via ``set arr(idx) ...`` / ``[set \"arr(idx)\"]``, but \
                              is not reachable via $-substitution (``$arr(idx)`` reads up \
                              to the first ``)`` and stops there)"
                            .to_string(),
                        Severity::Warning,
                    ));
            }
        }
    }

    /// Walk the scope tree depth-first, yielding the scope at
    /// `scope_path` and every descendant in declaration order.
    ///
    /// Collects the paths into a `Vec` rather than returning a lazy
    /// iterator — simpler borrowing for the same iteration order.
    #[must_use]
    pub fn walk_scopes_from(&self, scope_path: &[usize]) -> Vec<Vec<usize>> {
        let mut out = Vec::new();
        let Some(start) = scope_at(&self.result.global_scope, scope_path) else {
            return out;
        };
        walk_scopes_helper(start, scope_path, &mut out, 0);
        out
    }
}

/// Depth cap for [`walk_scopes_helper`]'s recursion over nested
/// (namespace / proc / method) [`Scope`] children.
/// Transitively bounded today via `analyser::commands::MAX_BODY_DEPTH`
/// (the analyser's own recursive descent, which builds this `Scope` tree
/// in the first place, already caps its own nesting at 256), capped here
/// independently for defence-in-depth and consistency with every other
/// full-tree walker in this crate.
const MAX_SCOPE_WALK_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(256);

fn walk_scopes_helper(scope: &Scope, path: &[usize], out: &mut Vec<Vec<usize>>, depth: u32) {
    if MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return;
    }
    out.push(path.to_vec());
    for (i, child) in scope.children.iter().enumerate() {
        let mut child_path = path.to_vec();
        child_path.push(i);
        walk_scopes_helper(child, &child_path, out, depth + 1);
    }
}

// Substituted / expr `$var` read collection

/// Extract the base variable name from a `Var` token's source span:
/// `$name` / `${name}` → `name`, and `$arr(idx)` → `arr` (the array
/// index is dropped so element reads attribute to the base array
/// variable).
///
/// Handles the lexer's `Var`-token span convention, which excludes
/// the closing `}` of a braced reference (`${x}` spans `${x`), so the
/// trailing brace is stripped only when present.  The array-index
/// suffix is dropped for the unbraced form only — inside `${…}` the
/// parentheses are part of a literal name.  The recorded base name is
/// re-normalised by [`normalise_var_name`] in `record_var_read`; this
/// helper keeps that contract so reads attribute to the right slot.
fn var_name_from_span(source: &str, span: Span) -> Option<&str> {
    let (s, e) = (span.start() as usize, span.end() as usize);
    if s > e || e > source.len() {
        return None;
    }
    let text = &source[s..e];
    let rest = text.strip_prefix('$')?;
    let name = if let Some(inner) = rest.strip_prefix('{') {
        // Braced `${name}` — the span may omit the closing brace.
        inner.strip_suffix('}').unwrap_or(inner)
    } else {
        // Unbraced `$arr(idx)` — keep the index too, so `record_var_read`
        // (via `split_array_name`) can record the element on the array var
        // (it normalises to the base name for the reference itself).
        rest
    };
    if name.is_empty() { None } else { Some(name) }
}

/// Inner content text + base offset of a wrapper token (`[…]` /
/// `{…}`): the delimiter is normally a single leading byte, skipped via
/// `content_offset` — not hardcoded, since a synthetic recovery token
/// (e.g. `Analyser::recover_stray_close_bracket`'s virtual `Cmd` token)
/// has no real opener in the source and sets `content_offset` to `0`.
/// The span excludes the closing delimiter.
pub(super) fn inner_of(source: &str, tok: Token) -> Option<(&str, u32)> {
    let off = u32::from(tok.content_offset);
    let (s, e) = ((tok.span.start() + off) as usize, tok.span.end() as usize);
    if s > e || e > source.len() {
        return None;
    }
    Some((&source[s..e], tok.span.start() + off))
}

/// A read of a name its frame had not bound yet when the walk reached it.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::analyser) struct EarlyVarRead {
    scope_path: Vec<usize>,
    name: String,
    element: Option<String>,
    span: Span,
}

impl EarlyVarRead {
    /// Make the scope relative to `body_scope`: false when it is not inside.
    fn relativise_scope(&mut self, body_scope: &[usize]) -> bool {
        let inside = self.scope_path.starts_with(body_scope);
        if inside {
            self.scope_path.drain(..body_scope.len());
        }
        inside
    }

    /// Move a read of a body walked alone into the walk of its document.
    pub(super) fn rebase(&mut self, offset: u32, body_scope: &[usize]) {
        self.span = Span::new(self.span.start() + offset, self.span.end() + offset);
        self.scope_path.splice(0..0, body_scope.iter().copied());
    }
}

/// One collected read site: the variable word as written, where it is, and
/// whether its braces make the content a literal name (`[set {$n}]` reads the
/// cell called `$n`, not `n`).
pub(super) struct VarReadSite {
    pub name: String,
    pub span: Span,
    pub braced_literal: bool,
}

impl VarReadSite {
    /// A variable named by a word of a command.
    fn named(word: crate::var_refs::NameRoleWord) -> Self {
        Self {
            name: word.word,
            span: word.span,
            braced_literal: word.braced_literal,
        }
    }

    /// A read written as an ordinary `$`-substitution or expression term,
    /// whose text is already the bare name.
    fn substituted(name: &str, span: Span) -> Self {
        Self {
            name: name.to_owned(),
            span,
            braced_literal: false,
        }
    }
}

/// Record the variable-name words of `cmd` that the registry marks as
/// **reads** — the `m` of `info exists m` / `array get m` / `[set m]`, and
/// the literal `$n` of `[set {$n}]`.
///
/// Registry-driven via [`crate::var_refs::variable_or_array_name_role_words`], so no
/// command is named here: any spec declaring an [`ArgRole::VarRead`] position
/// contributes its use sites to `VarDef::references`, which is what
/// Find References / document-highlight / the minifier's rename pass consume.
/// Write roles are excluded — a write is a *declaration* site, recorded by
/// the declaring handler, not a reference — but for a command that destroys
/// the variable (`unset m`), which declares nothing.
///
/// [`ArgRole::VarRead`]: tcl_registry::ArgRole::VarRead
fn collect_name_role_reads(
    cmd: &crate::segmenter::SegmentedCommand,
    registry: &tcl_registry::CommandRegistry,
    out: &mut Vec<VarReadSite>,
) {
    let destroys = registry.get(cmd.name()).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
    });
    let words = crate::var_refs::variable_or_array_name_role_words(cmd, registry).into_iter();
    out.extend(
        words
            .filter(|word| destroys || word.role == tcl_registry::ArgRole::VarRead)
            .map(VarReadSite::named),
    );
}

pub(super) fn written_control_head(
    source: &str,
    command: &crate::segmenter::SegmentedCommand,
) -> Option<Span> {
    let head = command.argv.first()?;
    (head.kind == TokenType::Esc
        && command.single_token_word.first() == Some(&true)
        && command.expand_word.is_none()
        && source.get(head.span.as_range()) == Some(command.name()))
    .then_some(head.span)
}

pub(super) fn extend_control_body_owners(parents: Option<&[Span]>, owner: Span) -> Arc<[Span]> {
    parents
        .unwrap_or_default()
        .iter()
        .copied()
        .chain(std::iter::once(owner))
        .collect()
}

struct EventSubstitutionCapture<'a> {
    region_end: usize,
    remaining_depth: u32,
    owners: Option<Arc<[Span]>>,
    sites: &'a mut Vec<super::types::EventSubstitutionCommand>,
    /// Set when only the capture walk found evidence that withdraws it — an
    /// iRules runtime eval written in an array index.
    revoked: &'a mut bool,
}

impl EventSubstitutionCapture<'_> {
    fn reborrow(&mut self) -> EventSubstitutionCapture<'_> {
        EventSubstitutionCapture {
            region_end: self.region_end,
            remaining_depth: self.remaining_depth,
            owners: self.owners.clone(),
            sites: self.sites,
            revoked: self.revoked,
        }
    }

    fn for_expression(
        &mut self,
        source: &str,
        command: &crate::segmenter::SegmentedCommand,
        operand: Token,
    ) -> Option<EventSubstitutionCapture<'_>> {
        let owner = written_control_head(source, command)?;
        is_closed_braced_word(source, operand)
            .then(|| self.for_body(operand.span.end() as usize, owner))
            .flatten()
    }

    fn for_body(&mut self, end: usize, owner: Span) -> Option<EventSubstitutionCapture<'_>> {
        let remaining_depth = self.remaining_depth.checked_sub(1)?;
        if end >= self.region_end {
            return None;
        }
        Some(EventSubstitutionCapture {
            region_end: end,
            remaining_depth,
            owners: Some(extend_control_body_owners(self.owners.as_deref(), owner)),
            sites: self.sites,
            revoked: self.revoked,
        })
    }
}

/// The command substitutions written in a `$name(index)` token, as `Cmd`
/// tokens whose `end` is the closing bracket (the #527 convention), with the
/// end of the region they were read in.
///
/// The structural scan is the lexer's own; a scan that rejects an index byte
/// or ends anywhere but the token's end yields none. An index still being
/// written swallows whatever follows it, so only its first line is read, and a
/// bracket left open there ends with that line.
pub(super) fn array_index_substitutions(
    source: &str,
    region_end: usize,
    var: Token,
    config: tcl_lexer::LexerConfig,
) -> (Vec<Token>, usize) {
    let none = (Vec::new(), region_end);
    let Some(region) = source.as_bytes().get(..region_end) else {
        return none;
    };
    let dollar = var.span.start() as usize;
    if var.content_offset != 1 || region.get(dollar) != Some(&b'$') {
        return none;
    }
    let open = tcl_lexer::bare_var_name_end(region, dollar + 1, config.var_syntax);
    if region.get(open) != Some(&b'(') {
        return none;
    }
    let scan_to = |end: usize| {
        let mut substitutions = Vec::new();
        let scan = tcl_lexer::scan_array_index_observed(
            &region[..end],
            open,
            config.array_index,
            config.braced_var,
            config.var_syntax,
            |start, end| {
                if let (Ok(start), Ok(close)) = (u32::try_from(start), u32::try_from(end - 1)) {
                    substitutions.push(Token::with_content_offset(
                        TokenType::Cmd,
                        Span::new(start, close),
                        1,
                    ));
                }
            },
        );
        (scan, substitutions)
    };
    let token_end = var.span.end() as usize;
    let (scan, substitutions) = scan_to(region_end);
    if let tcl_lexer::ArrayIndexEnd::Closed(end) = scan.end {
        return if end == token_end && scan.invalid.is_none() {
            (substitutions, region_end)
        } else {
            none
        };
    }
    if token_end != region_end {
        return none;
    }
    let line_end = region[open..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(region_end, |width| {
            open + width - usize::from(region[open + width - 1] == b'\r')
        });
    let (mut scan, mut substitutions) = scan_to(line_end);
    let mut line_end = line_end;
    if let Some(quote) = scan
        .open_command
        .and_then(|open| outer_quote_after(source, open, line_end))
    {
        line_end = quote;
        (scan, substitutions) = scan_to(line_end);
    }
    if scan.invalid.is_some() {
        return none;
    }
    if let (Some(open), Ok(end)) = (scan.open_command, u32::try_from(line_end))
        && let Ok(open) = u32::try_from(open)
    {
        substitutions.push(Token::with_content_offset(
            TokenType::Cmd,
            Span::new(open, end),
            1,
        ));
    }
    (substitutions, line_end)
}

/// Where the text of the bracket open at `open` stops when a quote on its line
/// belongs to the word around it (`"x [string le"`).
///
/// A quote at the start of a word opens that word, so only one inside a word,
/// or one with no partner, can be the outer word's.
fn outer_quote_after(source: &str, open: usize, end: usize) -> Option<usize> {
    let line = source.get(open + 1..end)?.split(['\r', '\n']).next()?;
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut starts_word = true;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'"' if !starts_word => return Some(open + 1 + at),
            b'"' | b'{' if starts_word => {
                let close = if byte == b'"' { b'"' } else { b'}' };
                let partner = matching_delimiter(&bytes[at..], byte, close);
                match partner {
                    Some(width) => at += width,
                    None if byte == b'"' => return Some(open + 1 + at),
                    None => {}
                }
            }
            _ => {}
        }
        starts_word = matches!(byte, b' ' | b'\t' | b'[' | b';');
        at += 1;
    }
    None
}

/// The offset in `text`, which starts with `open`, of its `close`.
fn matching_delimiter(text: &[u8], open: u8, close: u8) -> Option<usize> {
    let mut depth = 1;
    let mut at = 1;
    while let Some(&byte) = text.get(at) {
        if byte == b'\\' {
            at += 1;
        } else if byte == close {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
        } else if byte == open {
            depth += 1;
        }
        at += 1;
    }
    None
}

/// The substitution open in `token`, cut before the quote that closes the word
/// around it; `None` when it is closed or no such quote follows.
fn open_quoted_substitution(source: &str, token: Token, region_end: usize) -> Option<Token> {
    let open = token.span.start() as usize;
    if token.kind != TokenType::Cmd
        || token.content_offset != 1
        || token.span.end() as usize != region_end
        || tcl_lexer::word_closer_offset_at(source, token.span).is_some()
    {
        return None;
    }
    let end = u32::try_from(outer_quote_after(source, open, region_end)?).ok()?;
    Some(Token {
        span: Span::new(token.span.start(), end),
        ..token
    })
}

/// Capture the bracket left open on the first line of `command`, the last one
/// in the document, which has swallowed every line below it. Recovery splits
/// those off, and the split commands are not the written ones.
pub(super) fn capture_open_root_substitution(
    source: &str,
    command: &crate::segmenter::SegmentedCommand,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    sites: &mut Vec<super::types::EventSubstitutionCommand>,
) {
    let end = source.len();
    let Some(token) = command
        .all_tokens
        .iter()
        .rfind(|token| !matches!(token.kind, TokenType::Eol | TokenType::Eof))
        .filter(|token| token.span.end() as usize == end)
    else {
        return;
    };
    let open = token.span.start() as usize;
    let (substitutions, region_end) = match token.kind {
        TokenType::Cmd if tcl_lexer::word_closer_offset_at(source, token.span).is_none() => {
            let line = source[open..]
                .split(['\r', '\n'])
                .next()
                .unwrap_or_default();
            let line_end = open + line.len();
            let cut = outer_quote_after(source, open, line_end).unwrap_or(line_end);
            let Ok(cut) = u32::try_from(cut) else { return };
            let span = Span::new(token.span.start(), cut);
            (vec![Token { span, ..*token }], cut as usize)
        }
        TokenType::Var => array_index_substitutions(source, end, *token, lexer_config),
        _ => return,
    };
    let capture = EventSubstitutionCapture {
        region_end,
        remaining_depth: crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.0,
        owners: None,
        sites,
        revoked: &mut false,
    };
    capture_substitutions(source, substitutions, registry, lexer_config, capture, None);
}

/// Capture what [`open_quoted_substitution`] finds. The walk reads the same
/// bracket to the end of its region, where the quote spoils the word it is in.
fn capture_open_quoted_substitution(
    source: &str,
    token: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    if let Some(open) = open_quoted_substitution(source, token, capture.region_end) {
        capture.region_end = open.span.end() as usize;
        capture_substitutions(
            source,
            vec![open],
            registry,
            lexer_config,
            capture,
            runtime_eval,
        );
    }
}

/// Capture substitutions the ordinary walk does not reach in this position.
/// The variable reads found here are discarded (an analysis that captures
/// records the same facts as one that does not) and an iRules runtime eval
/// withdraws the capture instead of changing the analysis.
fn capture_only(
    capture: &mut EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
    mut walk: impl FnMut(EventSubstitutionCapture<'_>, &mut Vec<VarReadSite>, &mut Option<bool>),
) {
    let mut capture_eval = runtime_eval.map(|_| false);
    walk(capture.reborrow(), &mut Vec::new(), &mut capture_eval);
    if capture_eval == Some(true) {
        *capture.revoked = true;
    }
}

fn capture_substitutions(
    source: &str,
    substitutions: Vec<Token>,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    for substitution in substitutions {
        capture_only(&mut capture, runtime_eval, |capture, reads, eval| {
            collect_cmd_subst_reads(
                source,
                substitution,
                registry,
                lexer_config,
                reads,
                Some(capture),
                eval,
            );
        });
    }
}

fn capture_array_index_substitutions(
    source: &str,
    var: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let (substitutions, region_end) =
        array_index_substitutions(source, capture.region_end, var, lexer_config);
    capture.region_end = region_end;
    capture_substitutions(
        source,
        substitutions,
        registry,
        lexer_config,
        capture,
        runtime_eval,
    );
}

/// The `$name(index` or, in a quoted operand, the `[command` still being
/// written at the end of an expression.
///
/// The text before it must read as an expression once a variable and the
/// closers it still needs replace it, so a braced operand or a stray word
/// yields nothing.
fn open_expression_operand(
    inner: &str,
    base: u32,
    lexer_config: tcl_lexer::LexerConfig,
    accepts: impl Fn(&str) -> bool,
) -> Option<Token> {
    let open = tcl_lexer::Lexer::with_config(inner, lexer_config)
        .tokenise_all()
        .ok()?
        .into_iter()
        .rfind(|token| !matches!(token.kind, TokenType::Eol | TokenType::Eof))
        .filter(|token| token.span.end() as usize == inner.len())?;
    let open = match open.kind {
        TokenType::Var => open,
        TokenType::Cmd => open_quoted_substitution(inner, open, inner.len())?,
        _ => return None,
    };
    let before = inner.get(..open.span.start() as usize)?;
    let closers = expression_closers(before)?;
    accepts(&format!("{before}$x{closers}")).then(|| Token {
        span: Span::new(open.span.start() + base, open.span.end() + base),
        ..open
    })
}

/// What an expression that stops after an operand still needs: its open
/// quote, parentheses and ternary arms, innermost first. `None` inside a
/// braced operand or a command substitution.
fn expression_closers(text: &str) -> Option<String> {
    let mut open: Vec<char> = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let quoted = open.last() == Some(&'"');
        match c {
            '\\' => {
                chars.next();
            }
            '"' if quoted => {
                open.pop();
            }
            '[' => {
                let end = tcl_lexer::command_substitution_end(text, at)?;
                while chars.next_if(|(next, _)| *next < end).is_some() {}
            }
            '$' => {
                // A `::` belongs to the name, a lone colon to a ternary.
                let mut end = at + 1;
                while let Some(next) = text[end..].chars().next() {
                    end += match next {
                        '_' => 1,
                        ':' if text[end..].starts_with("::") => 2,
                        _ if next.is_alphanumeric() => next.len_utf8(),
                        _ => break,
                    };
                }
                while chars.next_if(|(next, _)| *next < end).is_some() {}
            }
            '{' if !quoted => {
                let mut depth = 1;
                while depth > 0 {
                    match chars.next()?.1 {
                        '\\' => {
                            chars.next();
                        }
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
            }
            '"' | '(' | '?' if !quoted => open.push(c),
            ')' if !quoted => while open.pop().is_some_and(|c| c != '(') {},
            ':' if !quoted && open.last() == Some(&'?') => {
                open.pop();
            }
            _ => {}
        }
    }
    let closers = open.iter().rev().map(|c| match c {
        '(' => ")",
        '?' => ":0",
        _ => "\"",
    });
    Some(closers.collect())
}

/// Capture the substitutions a braced expression operand evaluates, including
/// those in its array indices and quoted strings.
fn capture_expr_substitutions(
    source: &str,
    expr_tok: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let Some((inner, base)) = inner_of(source, expr_tok) else {
        return;
    };
    let profile = registry
        .profile()
        .unwrap_or_else(tcl_dialect::DialectProfile::plain_tcl);
    let surface = tcl_registry::expr_surface::RuntimeExprSurface::for_profile(profile);
    let accepted = |text: &str| {
        let mut accepted = false;
        let spans =
            tcl_syntax::expr::command_substitution_spans(text, profile, lexer_config, |parsed| {
                accepted = surface.validate(parsed).is_ok();
                accepted
            });
        accepted.then_some(spans)
    };
    let Some(spans) = accepted(inner) else {
        if let Some(open) =
            open_expression_operand(inner, base, lexer_config, |text| accepted(text).is_some())
        {
            let mut capture = capture;
            capture.region_end = capture.region_end.min(base as usize + inner.len());
            if open.kind == TokenType::Cmd {
                capture.region_end = open.span.end() as usize;
                capture_substitutions(
                    source,
                    vec![open],
                    registry,
                    lexer_config,
                    capture,
                    runtime_eval,
                );
                return;
            }
            capture_array_index_substitutions(
                source,
                open,
                registry,
                lexer_config,
                capture,
                runtime_eval,
            );
        }
        return;
    };
    let substitutions = spans
        .into_iter()
        .map(|span| {
            Token::with_content_offset(
                TokenType::Cmd,
                Span::new(span.start() + base, span.end() + base - 1),
                1,
            )
        })
        .collect();
    capture_substitutions(
        source,
        substitutions,
        registry,
        lexer_config,
        capture,
        runtime_eval,
    );
}

/// The argument index of the script of `namespace eval NAME {script}`.
fn namespace_script(
    registry: &tcl_registry::CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<usize> {
    let dialect = registry
        .profile()
        .map(tcl_dialect::DialectProfile::surface_query);
    let call = registry.resolve_call(name, args, dialect)?;
    let enters = Some(tcl_registry::hooks::LoweringHookId::NamespaceEval);
    call.sub
        .filter(|sub| sub.lowering_hook == enters && args.len() == 3)
        .map(|_| 2)
}

/// Capture the substitutions of a bracketed command's script that runs in
/// another frame (an `uplevel` body, an `apply` lambda body or a namespace
/// script).
fn capture_foreign_frame_body(
    source: &str,
    command: &crate::segmenter::SegmentedCommand,
    args: &[&str],
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    mut capture: EventSubstitutionCapture<'_>,
    runtime_eval: Option<bool>,
) {
    let Some(owner) = written_control_head(source, command) else {
        return;
    };
    let word = |index: usize| {
        (command.single_token_word.get(index + 1) == Some(&true))
            .then(|| command.argv.get(index + 1).copied())
            .flatten()
            .filter(|token| is_closed_braced_word(source, *token))
    };
    let body = shifted_frame_script(registry, command.name(), args)
        .or_else(|| namespace_script(registry, command.name(), args))
        .and_then(word)
        .or_else(|| {
            let index = lambda_word(registry, command.name(), args)?;
            written_lambda_body(source, word(index)?)
        });
    let Some((body, (inner, base))) = body.and_then(|body| Some((body, inner_of(source, body)?)))
    else {
        return;
    };
    let Some(mut capture) = capture.for_body(body.span.end() as usize, owner) else {
        return;
    };
    for nested in
        crate::segmenter::segment_commands_with_offset_and_config(inner, base, lexer_config)
    {
        capture_only(&mut capture, runtime_eval, |capture, reads, eval| {
            collect_script_command_reads(
                source,
                &nested,
                registry,
                lexer_config,
                reads,
                Some(capture),
                eval,
            );
        });
    }
}

/// The argument index of the one script word a shifted-frame command
/// evaluates; `None` when it concatenates several.
pub(super) fn shifted_frame_script(
    registry: &tcl_registry::CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<usize> {
    let shifted = tcl_registry::Traits::EVALUATES_IN_SHIFTED_FRAME;
    registry
        .get(name)
        .filter(|spec| spec.traits.contains(shifted))?;
    let [index] = registry.arg_indices_for_role(name, args, tcl_registry::ArgRole::Body)[..] else {
        return None;
    };
    (index + 1 == args.len()).then_some(index)
}

fn lambda_word(
    registry: &tcl_registry::CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<usize> {
    registry
        .get(name)
        .filter(|spec| spec.runs_script_in_foreign_frame())?;
    registry
        .arg_indices_for_role(name, args, tcl_registry::ArgRole::LambdaLiteral)
        .first()
        .copied()
}

/// The braced body element of a lambda literal `apply` accepts, when the
/// namespace it runs in is written.
pub(super) fn written_lambda_body(source: &str, lambda: Token) -> Option<Token> {
    if !is_closed_braced_word(source, lambda) {
        return None;
    }
    let base = lambda.span.start();
    let mut literal = source.get(lambda.span.as_range())?.to_owned();
    blank_line_continuations(&mut literal);
    let word = Token::with_content_offset(
        TokenType::Str,
        Span::new(0, lambda.span.end() - base),
        lambda.content_offset,
    );
    let elements = crate::lambda_literal::split_lambda_literal(&literal, word)?;
    let namespace = elements
        .namespace
        .map_or(Some(""), |span| literal.get(span.as_range()))?;
    let body = elements
        .braced_body()
        .filter(|_| elements.exact && !crate::naming::is_dynamic_word(namespace))?;
    let start = body.start().checked_sub(1)?;
    Some(Token::with_content_offset(
        TokenType::Str,
        Span::new(base + start, base + body.end()),
        1,
    ))
}

/// Blank each line continuation in a braced word, which Tcl reads as a space
/// before anything splits the word as a list. Every offset is kept.
fn blank_line_continuations(word: &mut String) {
    let mut at = 0;
    while let Some(found) = word[at..].find('\\') {
        let start = at + found;
        if let Some(end) = tcl_lexer::backslash_continuation_end(word.as_bytes(), start) {
            word.replace_range(start..end, &" ".repeat(end - start));
            at = end;
        } else {
            at = start + 1 + word[start + 1..].chars().next().map_or(0, char::len_utf8);
        }
    }
}

pub(super) fn is_closed_braced_word(source: &str, word: Token) -> bool {
    word.kind == TokenType::Str
        && word.content_offset == 1
        && source.as_bytes().get(word.span.start() as usize) == Some(&b'{')
        && tcl_lexer::word_closer_offset_at(source, word.span).is_some()
}

fn bracket_control_body_owner(
    source: &str,
    command: &crate::segmenter::SegmentedCommand,
    registry: &tcl_registry::CommandRegistry,
    args: &[&str],
    body_word: usize,
) -> Option<Span> {
    use tcl_registry::{ArgRole, BodyInterpreter, BodyKind, ClauseTiming, LoopPhase, Traits};

    let body = *command.argv.get(body_word)?;
    let head = written_control_head(source, command)?;
    if command.single_token_word.get(body_word) != Some(&true)
        || body.content_offset != 1
        || tcl_lexer::word_closer_offset_at(source, body.span).is_none()
    {
        return None;
    }
    let dialect = registry
        .profile()
        .map(tcl_dialect::DialectProfile::surface_query);
    let call = registry.resolve_call(command.name(), args, dialect)?;
    let spec = call.spec;
    if call.sub.is_none() && args.len() == 1 && spec.runs_script_in_calling_frame() {
        return Some(head);
    }
    if call.sub.is_some()
        || spec.body_kind != BodyKind::Plain
        || spec.body_interpreter != BodyInterpreter::Current
        || spec.body_scope.is_some()
        || !spec.traits.contains(Traits::CONTROL_FLOW)
        || spec.traits.intersects(
            Traits::DEFERS_BODY
                | Traits::EVALUATES_IN_SHIFTED_FRAME
                | Traits::SCRIPT_CONCATENATES_ARGS,
        )
    {
        return None;
    }
    let plan = call.clause_plan(args, dialect)?;
    plan.clauses
        .iter()
        .any(|clause| {
            clause.operand(ArgRole::Body) == Some(body_word - 1)
                && matches!(
                    clause.timing,
                    ClauseTiming::Selected
                        | ClauseTiming::PerIteration
                        | ClauseTiming::LoopFixture(LoopPhase::Next)
                )
        })
        .then_some(head)
}

/// Collect `$var` reads inside a command-substitution token,
/// recursing into nested substitutions, expr arguments, and
/// same-scope (plain) body arguments.  Structural-body arguments
/// (proc / namespace / oo) introduce a new scope and are skipped.
fn collect_cmd_subst_reads(
    source: &str,
    cmd_tok: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    out: &mut Vec<VarReadSite>,
    event_sites: Option<EventSubstitutionCapture<'_>>,
    runtime_eval: &mut Option<bool>,
) {
    let Some((inner, base)) = inner_of(source, cmd_tok) else {
        return;
    };
    let end = cmd_tok.span.end() as usize;
    let mut event_sites = event_sites.filter(|capture| {
        capture.remaining_depth > 0
            && cmd_tok.content_offset == 1
            && source.as_bytes().get(cmd_tok.span.start() as usize) == Some(&b'[')
            && (end == capture.region_end || source.as_bytes().get(end) == Some(&b']'))
    });
    let commands = if let Some(capture) = &mut event_sites {
        capture.remaining_depth -= 1;
        capture.region_end = end;
        segment_event_substitution(
            inner,
            base,
            lexer_config,
            capture.owners.as_ref(),
            capture.sites,
        )
    } else {
        crate::segmenter::segment_commands_with_offset_and_config(inner, base, lexer_config)
    };
    for cmd in commands {
        collect_script_command_reads(
            source,
            &cmd,
            registry,
            lexer_config,
            out,
            event_sites.as_mut().map(EventSubstitutionCapture::reborrow),
            runtime_eval,
        );
    }
}

pub(super) fn segment_event_substitution(
    inner: &str,
    base: u32,
    lexer_config: tcl_lexer::LexerConfig,
    control_body_owners: Option<&Arc<[Span]>>,
    event_sites: &mut Vec<super::types::EventSubstitutionCommand>,
) -> Vec<crate::segmenter::SegmentedCommand> {
    crate::segmenter::segment_commands_with_offset_observed(
        inner,
        base,
        lexer_config,
        |command, words, segment, base| {
            if let Some(mut site) = event_substitution_command(command, words, segment, base) {
                site.control_body_owners = control_body_owners.cloned();
                event_sites.push(site);
            }
        },
    )
}

fn event_substitution_command(
    command: &crate::parsing::syntax::red::SyntaxNode<'_>,
    words: &[crate::parsing::syntax::red::SyntaxNode<'_>],
    segment: &crate::segmenter::SegmentedCommand,
    base: u32,
) -> Option<super::types::EventSubstitutionCommand> {
    use crate::parsing::syntax::red::SyntaxElement;

    if segment.expand_word.is_some() {
        return None;
    }
    let literal_word = |word: &crate::parsing::syntax::red::SyntaxNode<'_>, grouped_head| {
        let mut fragments = word.children();
        let Some(SyntaxElement::Token(fragment)) = fragments.next() else {
            return None;
        };
        let text = fragment.text();
        if fragments.next().is_some() || text.is_empty() || text.contains(['"', '\\']) {
            return None;
        }
        let token = fragment.to_token();
        let raw = fragment.raw();
        let written = match (token.kind, token.content_offset) {
            (TokenType::Esc, 0) if !fragment.in_quote() => raw,
            (TokenType::Esc, 1) if grouped_head => raw.strip_prefix('"')?.strip_suffix('"')?,
            (TokenType::Str, 1) if grouped_head => raw.strip_prefix('{')?.strip_suffix('}')?,
            _ => return None,
        };
        if written != text {
            return None;
        }
        let start = fragment.raw_span().start() + base + u32::from(token.content_offset);
        let width = u32::try_from(text.len()).expect("literal word width fits in u32");
        Some(Span::new(start, start + width))
    };
    let head = literal_word(words.first()?, true)?;
    let first_argument = match words.get(1) {
        Some(word) => Some(literal_word(word, false)?),
        None => None,
    };
    Some(super::types::EventSubstitutionCommand {
        head,
        first_argument,
        insertion_end: command.command_insertion_end()? + base,
        control_body_owners: None,
    })
}

/// The `$var` tokens of `cmd`'s words, and what its substitutions read.
fn collect_word_reads(
    source: &str,
    cmd: &crate::segmenter::SegmentedCommand,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    out: &mut Vec<VarReadSite>,
    mut event_sites: Option<EventSubstitutionCapture<'_>>,
    runtime_eval: &mut Option<bool>,
) {
    for tok in &cmd.all_tokens {
        if tok.kind == tcl_lexer::TokenType::Var {
            if let Some(name) = var_name_from_span(source, tok.span) {
                out.push(VarReadSite::substituted(name, tok.span));
                collect_index_reads(source, tok.span, registry, lexer_config, out);
            }
            if let Some(capture) = event_sites.as_mut() {
                capture_array_index_substitutions(
                    source,
                    *tok,
                    registry,
                    lexer_config,
                    capture.reborrow(),
                    *runtime_eval,
                );
            }
        } else if tok.kind == tcl_lexer::TokenType::Cmd {
            collect_cmd_subst_reads(
                source,
                *tok,
                registry,
                lexer_config,
                out,
                event_sites.as_mut().map(EventSubstitutionCapture::reborrow),
                runtime_eval,
            );
        } else if tok.kind == tcl_lexer::TokenType::ExprSugar {
            collect_expr_reads(
                source,
                *tok,
                registry,
                lexer_config,
                out,
                None,
                runtime_eval,
            );
        }
    }
}

/// Record reads for one command appearing inside a substitution:
/// top-level `$var` tokens, plus recursion into nested
/// substitutions / expr args / plain bodies.
fn collect_script_command_reads(
    source: &str,
    cmd: &crate::segmenter::SegmentedCommand,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    out: &mut Vec<VarReadSite>,
    mut event_sites: Option<EventSubstitutionCapture<'_>>,
    runtime_eval: &mut Option<bool>,
) {
    if *runtime_eval == Some(false) && super::commands::is_irules_runtime_eval(registry, cmd.name())
    {
        *runtime_eval = Some(true);
    }
    collect_word_reads(
        source,
        cmd,
        registry,
        lexer_config,
        out,
        event_sites.as_mut().map(EventSubstitutionCapture::reborrow),
        runtime_eval,
    );
    // The substituted command's own `VarRead`-role name words — `puts [set
    // m]` and `puts [info exists m]` read `m`, which nothing else here sees.
    collect_name_role_reads(cmd, registry, out);
    collect_template_reads(source, cmd, registry, lexer_config, out);
    let cmd_name = cmd.texts.first().map_or("", String::as_str);
    let post: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
    let expr_idx = registry.arg_indices_for_role(cmd_name, &post, tcl_registry::ArgRole::Expr);
    let body_idx = registry.arg_indices_for_role(cmd_name, &post, tcl_registry::ArgRole::Body);
    let structural = registry
        .get(cmd_name)
        .is_some_and(|s| s.body_kind == tcl_registry::BodyKind::Structural);
    if let Some(capture) = event_sites.as_mut() {
        capture_foreign_frame_body(
            source,
            cmd,
            &post,
            registry,
            lexer_config,
            capture.reborrow(),
            *runtime_eval,
        );
    }
    for (i, arg) in cmd.argv.iter().enumerate().skip(1) {
        if arg.kind != tcl_lexer::TokenType::Str {
            continue;
        }
        let pidx = i - 1;
        if expr_idx.contains(&pidx) {
            let capture = event_sites
                .as_mut()
                .and_then(|capture| capture.for_expression(source, cmd, *arg));
            collect_expr_reads(
                source,
                *arg,
                registry,
                lexer_config,
                out,
                capture,
                runtime_eval,
            );
        } else if body_idx.contains(&pidx) && !structural {
            // Plain body inside a substitution — same scope, and the
            // main walk never reached it.
            if let Some((inner, base)) = inner_of(source, *arg) {
                let mut body_capture = event_sites.as_mut().and_then(|capture| {
                    let owner = bracket_control_body_owner(source, cmd, registry, &post, i)?;
                    capture.for_body(arg.span.end() as usize, owner)
                });
                for sub in crate::segmenter::segment_commands_with_offset_and_config(
                    inner,
                    base,
                    lexer_config,
                ) {
                    collect_script_command_reads(
                        source,
                        &sub,
                        registry,
                        lexer_config,
                        out,
                        body_capture
                            .as_mut()
                            .map(EventSubstitutionCapture::reborrow),
                        runtime_eval,
                    );
                }
            }
        }
    }
}

/// Text Tcl substitutes in place, and the kinds of substitution it performs.
struct SubstitutedText<'a> {
    source: &'a str,
    registry: &'a tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    kinds: tcl_registry::substitution::SubstitutionKinds,
}

impl SubstitutedText<'_> {
    /// Collect what the text at `range` reads, written as the inside of a
    /// quoted word.
    fn collect(&self, range: Span, out: &mut Vec<VarReadSite>) {
        let Some(text) = self.source.get(range.as_range()) else {
            return;
        };
        let Ok(tokens) = tcl_lexer::Lexer::with_config(text, self.lexer_config)
            .as_quoted_body()
            .tokenise_all()
        else {
            return;
        };
        for tok in tokens {
            let base = range.start();
            let span = Span::new(tok.span.start() + base, tok.span.end() + base);
            match tok.kind {
                TokenType::Var if self.kinds.variables => {
                    if let Some(name) = var_name_from_span(self.source, span) {
                        out.push(VarReadSite::substituted(name, span));
                        collect_index_reads(
                            self.source,
                            span,
                            self.registry,
                            self.lexer_config,
                            out,
                        );
                    }
                }
                TokenType::Cmd if self.kinds.commands => {
                    let substitution = Token { span, ..tok };
                    collect_cmd_subst_reads(
                        self.source,
                        substitution,
                        self.registry,
                        self.lexer_config,
                        out,
                        None,
                        &mut None,
                    );
                    self.collect_writes(substitution, out);
                }
                // An ordinary bracket: what follows it is still substituted.
                TokenType::Cmd if tok.content_offset > 0 => self.collect(
                    Span::new(span.start() + u32::from(tok.content_offset), span.end()),
                    out,
                ),
                _ => {}
            }
        }
    }

    /// Collect the names `[incr x]` writes: the walk that declares variables
    /// does not enter this text.
    fn collect_writes(&self, substitution: Token, out: &mut Vec<VarReadSite>) {
        let Some((script, base)) = inner_of(self.source, substitution) else {
            return;
        };
        for cmd in crate::segmenter::segment_commands_with_offset_and_config(
            script,
            base,
            self.lexer_config,
        ) {
            let words = crate::var_refs::variable_name_role_words(&cmd, self.registry).into_iter();
            out.extend(
                words
                    .filter(|word| word.role != tcl_registry::ArgRole::VarRead)
                    .map(VarReadSite::named),
            );
            for tok in cmd.all_tokens {
                if tok.kind == TokenType::Cmd {
                    self.collect_writes(tok, out);
                }
            }
        }
    }
}

/// Collect what the index of a `$name(index)` token reads. `${name(index)}`
/// is a literal name and reads nothing more.
///
/// An index may hold another reference with an index, so this recurses. Each
/// level writes a `(`, so an index with more of them than the cap is not read.
fn collect_index_reads(
    source: &str,
    var: Span,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    out: &mut Vec<VarReadSite>,
) {
    let index = source
        .get(var.as_range())
        .and_then(|written| tcl_lexer::whole_var_ref(written, lexer_config))
        .filter(|extent| !extent.braced)
        .and_then(|extent| extent.index)
        .and_then(|index| {
            Some(Span::new(
                var.start() + u32::try_from(index.start).ok()?,
                var.start() + u32::try_from(index.end).ok()?,
            ))
        });
    if let Some(index) = index {
        let nested = source[index.as_range()].matches('(').count();
        if u32::try_from(nested).map_or(true, |depth| {
            crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
        }) {
            return;
        }
        let text = SubstitutedText {
            source,
            registry,
            lexer_config,
            kinds: tcl_registry::substitution::SubstitutionKinds::ALL,
        };
        text.collect(index, out);
    }
}

/// Collect what the braced template of a substituting command reads
/// (`subst {$x [f $y]}`).
fn collect_template_reads(
    source: &str,
    cmd: &crate::segmenter::SegmentedCommand,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    out: &mut Vec<VarReadSite>,
) {
    let Some(template) = cmd
        .argv
        .last()
        .filter(|word| word.kind == TokenType::Str && cmd.argv.len() > 1)
    else {
        return;
    };
    let args: Vec<&str> = cmd.texts.iter().skip(1).map(String::as_str).collect();
    if let Some(kinds) = registry.substitutions_performed(cmd.name(), &args) {
        let text = SubstitutedText {
            source,
            registry,
            lexer_config,
            kinds,
        };
        let start = template.span.start() + u32::from(template.content_offset);
        text.collect(Span::new(start, template.span.end()), out);
    }
}

/// Collect `$var` reads inside a braced `expr` argument or Jim's `$(…)`:
/// every `Var` token plus any command substitution nested in the
/// expression.
fn collect_expr_reads(
    source: &str,
    expr_tok: Token,
    registry: &tcl_registry::CommandRegistry,
    lexer_config: tcl_lexer::LexerConfig,
    out: &mut Vec<VarReadSite>,
    event_sites: Option<EventSubstitutionCapture<'_>>,
    runtime_eval: &mut Option<bool>,
) {
    if let Some(capture) = event_sites {
        capture_expr_substitutions(
            source,
            expr_tok,
            registry,
            lexer_config,
            capture,
            *runtime_eval,
        );
    }
    let Some((inner, base)) = inner_of(source, expr_tok) else {
        return;
    };
    let Ok(tokens) = tcl_lexer::Lexer::with_config(inner, lexer_config).tokenise_all() else {
        return;
    };
    for tok in tokens {
        let abs = Span::new(tok.span.start() + base, tok.span.end() + base);
        match tok.kind {
            tcl_lexer::TokenType::Var => {
                if let Some(name) = var_name_from_span(source, abs) {
                    out.push(VarReadSite::substituted(name, abs));
                    collect_index_reads(source, abs, registry, lexer_config, out);
                }
            }
            tcl_lexer::TokenType::Cmd => {
                collect_cmd_subst_reads(
                    source,
                    Token { span: abs, ..tok },
                    registry,
                    lexer_config,
                    out,
                    None,
                    runtime_eval,
                );
            }
            tcl_lexer::TokenType::ExprSugar => {
                let nested = Token { span: abs, ..tok };
                collect_expr_reads(
                    source,
                    nested,
                    registry,
                    lexer_config,
                    out,
                    None,
                    runtime_eval,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::TokenType;

    fn span(start: u32, end: u32) -> Span {
        Span::new(start, end)
    }

    fn make_analyser_with_namespace(ns_name: &str) -> Analyser {
        let mut a = Analyser::new();
        a.result
            .global_scope
            .children
            .push(Scope::new(ScopeKind::Namespace, ns_name));
        a
    }

    /// Nested indexes end on a default-size stack, however deep they are.
    #[test]
    fn nested_array_indexes_fit_a_default_stack() {
        for (open, close) in [("$a(", ")"), ("$a([f ", "])")] {
            for depth in [200, 5_000] {
                let source = format!(
                    "set a(x) 1\nset b x\nputs {}$b{}\n",
                    open.repeat(depth),
                    close.repeat(depth)
                );
                std::thread::Builder::new()
                    .stack_size(2 * 1024 * 1024)
                    .spawn(move || {
                        let registry =
                            tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
                        let start = u32::try_from(source.find("$a(").unwrap()).unwrap();
                        let var = span(start, u32::try_from(source.len() - 1).unwrap());
                        let mut reads = Vec::new();
                        collect_index_reads(
                            &source,
                            var,
                            registry,
                            tcl_lexer::LexerConfig::for_profile(None),
                            &mut reads,
                        );
                        assert_eq!(reads.is_empty(), depth > 256);
                    })
                    .unwrap()
                    .join()
                    .unwrap();
            }
        }
    }

    #[test]
    fn current_scope_defaults_to_global() {
        let a = Analyser::new();
        assert_eq!(a.current_scope().name, "::");
        assert_eq!(a.current_scope().kind, ScopeKind::Global);
    }

    #[test]
    fn current_scope_follows_path() {
        let mut a = make_analyser_with_namespace("ns1");
        a.current_scope_path = vec![0];
        assert_eq!(a.current_scope().name, "ns1");
        assert_eq!(a.current_scope().kind, ScopeKind::Namespace);
    }

    #[test]
    fn set_then_lookup_const_string() {
        let mut a = Analyser::new();
        a.set_const_string("x", "hello".to_string(), span(0, 5), &[]);
        assert_eq!(a.lookup_const_string("x", &[]), Some("hello"));
    }

    #[test]
    fn lookup_const_string_walks_chain() {
        // x defined in global; lookup from a child scope finds it.
        let mut a = make_analyser_with_namespace("ns1");
        a.set_const_string("x", "hello".to_string(), span(0, 5), &[]);
        assert_eq!(a.lookup_const_string("x", &[0]), Some("hello"));
    }

    #[test]
    fn lookup_const_string_inner_shadows_outer() {
        let mut a = make_analyser_with_namespace("ns1");
        a.set_const_string("x", "outer".to_string(), span(0, 5), &[]);
        a.set_const_string("x", "inner".to_string(), span(10, 15), &[0]);
        assert_eq!(a.lookup_const_string("x", &[0]), Some("inner"));
        assert_eq!(a.lookup_const_string("x", &[]), Some("outer"));
    }

    #[test]
    fn clear_const_string_removes_entry() {
        let mut a = Analyser::new();
        a.set_const_string("x", "hello".to_string(), span(0, 5), &[]);
        a.clear_const_string("x", &[]);
        assert_eq!(a.lookup_const_string("x", &[]), None);
    }

    #[test]
    fn lookup_const_string_returns_none_for_unknown() {
        let a = Analyser::new();
        assert_eq!(a.lookup_const_string("x", &[]), None);
    }

    #[test]
    fn command_resolution_namespace_global_returns_root() {
        let a = Analyser::new();
        assert_eq!(a.command_resolution_namespace(&[]), "::");
    }

    #[test]
    fn command_resolution_namespace_single_relative() {
        let a = make_analyser_with_namespace("ns1");
        assert_eq!(a.command_resolution_namespace(&[0]), "::ns1");
    }

    #[test]
    fn command_resolution_namespace_absolute_rebases() {
        let mut a = make_analyser_with_namespace("outer");
        // Add an absolute child namespace.
        a.result.global_scope.children[0]
            .children
            .push(Scope::new(ScopeKind::Namespace, "::abs"));
        // Path [0, 0] should rebase at ::abs, not nest under outer.
        assert_eq!(a.command_resolution_namespace(&[0, 0]), "::abs");
    }

    /// A proc scope resolves in its own **defining** namespace, so a
    /// qualified-name proc declared at the top level still answers `::ns1`
    /// (a purely lexical walk would answer `::`).
    #[test]
    fn command_resolution_namespace_uses_a_procs_defining_namespace() {
        let mut a = Analyser::new();
        a.result
            .global_scope
            .children
            .push(Scope::new(ScopeKind::Proc, "::ns1::myproc"));
        assert_eq!(a.command_resolution_namespace(&[0]), "::ns1");
    }

    #[test]
    fn command_resolution_namespace_nested_proc_keeps_the_enclosing_namespace() {
        let mut a = Analyser::new();
        let mut ns = Scope::new(ScopeKind::Namespace, "ns1");
        ns.children
            .push(Scope::new(ScopeKind::Proc, "::ns1::myproc"));
        a.result.global_scope.children.push(ns);
        assert_eq!(a.command_resolution_namespace(&[0, 0]), "::ns1");
    }

    /// The Method-scope namespace rule: a `TclOO` method (flagged) resolves
    /// globally; a snit/itcl method (unflagged) resolves in the class's
    /// defining namespace, like a proc.
    #[test]
    fn method_scope_namespace_honours_oo_global_resolution() {
        let flagged = {
            let mut m = Scope::new(ScopeKind::Method, "::pkg::C::m");
            m.oo_global_resolution = true;
            m
        };
        assert_eq!(
            advance_command_resolution_namespace("::pkg", &flagged),
            "::"
        );
        let unflagged = Scope::new(ScopeKind::Method, "::pkg::C::m");
        assert_eq!(
            advance_command_resolution_namespace("::pkg", &unflagged),
            "::pkg::C",
        );
    }

    /// tclsh 8.6.16 / 9.0.4-pinned (G1 shape): a bare call in a `TclOO`
    /// method body dispatches the GLOBAL helper, not the class's
    /// defining-namespace helper — method bodies run in the object's
    /// namespace and never search the class's namespace.
    #[test]
    fn tcloo_method_call_settles_to_the_global_helper() {
        let src = "namespace eval ::pkg {\n\
                       proc helper {} { return PKGHELPER }\n\
                       oo::class create C { method m {} { helper } }\n\
                   }\n\
                   proc ::helper {} { return GLOBALHELPER }\n";
        let mut a = Analyser::new();
        let analysis = a.analyse(src, "tcl8.6");
        let inv = analysis
            .command_invocations
            .iter()
            .find(|i| i.name == "helper")
            .expect("method-body helper invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::helper"),
            "TclOO method bodies resolve bare calls globally (tclsh-pinned)",
        );
    }

    /// A builtin renamed away is not callable under its original name
    /// (tclsh-pinned: C raises `invalid command name`), so settlement must
    /// not demote a namespace-local guess to the dead builtin name.
    #[test]
    fn renamed_away_builtin_no_longer_settles_calls() {
        let src = "rename puts ::a::p\n\
                   namespace eval ::ns { puts x }\n";
        let mut a = Analyser::new();
        let analysis = a.analyse(src, "tcl8.6");
        // `rename`'s own OLD argument (`puts`, line 0) is now itself a
        // recorded, correctly-resolved-to-the-still-live-builtin reference
        // — an earlier "puts" entry this test must not
        // mistake for the *call* site (`puts x`, line 1) it actually means
        // to check. The call site is always the *last* "puts"-named
        // invocation in source order.
        let inv = analysis
            .command_invocations
            .iter()
            .rev()
            .find(|i| i.name == "puts")
            .expect("namespaced puts invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::ns::puts"),
            "the dead builtin name must not win; the local-first guess stays",
        );
    }

    fn diag_codes(source: &str, dialect: &str) -> Vec<String> {
        let mut a = Analyser::new();
        a.analyse(source, dialect)
            .diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect()
    }

    // finalise_invocation_resolutions — Tcl's existence-checked two-step
    // resolution rule, applied post-walk.  Every case below is pinned
    // against tclsh 8.6: the local-first candidate wins
    // only when that command exists by the end of the file; otherwise the
    // call falls back to the global candidate.

    /// The `resolved_qualified_name` recorded for the invocation whose raw
    /// call text is `name`.
    fn resolved_for(source: &str, name: &str) -> Option<String> {
        let mut a = Analyser::new();
        let analysis = a.analyse(source, "tcl8.6");
        analysis
            .command_invocations
            .iter()
            .find(|inv| inv.name == name)
            .unwrap_or_else(|| panic!("no `{name}` invocation recorded"))
            .resolved_qualified_name
            .clone()
    }

    #[test]
    fn relative_qualified_call_falls_back_to_global_when_local_absent() {
        // tclsh8.6: `inner::p` inside `outer` dispatches ::inner::p when
        // ::outer::inner::p does not exist.
        let src = "namespace eval ::inner {}\nproc ::inner::p {} {}\nnamespace eval outer { proc caller {} { inner::p } }\n";
        assert_eq!(resolved_for(src, "inner::p").as_deref(), Some("::inner::p"));
    }

    #[test]
    fn relative_qualified_call_prefers_local_defined_later_in_file() {
        // tclsh8.6: a proc body's calls resolve at call time, so the local
        // candidate wins even when its `proc` runs after the caller was
        // defined — the walk order must not leak into the resolution.
        let src = concat!(
            "namespace eval ::inner {}\n",
            "proc ::inner::p {} {}\n",
            "namespace eval outer { proc caller {} { inner::p } }\n",
            "namespace eval outer { namespace eval inner {} ; proc inner::p {} {} }\n",
        );
        assert_eq!(
            resolved_for(src, "inner::p").as_deref(),
            Some("::outer::inner::p")
        );
    }

    #[test]
    fn bare_call_falls_back_to_global_when_local_absent() {
        let src = "proc ::g {} {}\nnamespace eval ns2 { proc caller {} { g } }\n";
        assert_eq!(resolved_for(src, "g").as_deref(), Some("::g"));
    }

    #[test]
    fn bare_call_prefers_local_defined_later_in_file() {
        let src = concat!(
            "proc ::g {} {}\n",
            "namespace eval ns2 { proc caller {} { g } }\n",
            "namespace eval ns2 { proc g {} {} }\n",
        );
        assert_eq!(resolved_for(src, "g").as_deref(), Some("::ns2::g"));
    }

    #[test]
    fn builtin_call_inside_namespace_resolves_global() {
        // tclsh8.6: `puts` inside a namespace is the global builtin — the
        // local-first guess `::ns3::puts` names nothing, so the settled
        // resolution is `::puts` (as it was before the scope-aware walk).
        let src = "namespace eval ns3 { proc caller {} { puts hi } }\n";
        assert_eq!(resolved_for(src, "puts").as_deref(), Some("::puts"));
    }

    #[test]
    fn builtin_shadowed_by_local_proc_stays_local() {
        // tclsh8.6: a namespace-local `puts` shadows the builtin for
        // unqualified calls from inside that namespace.
        let src = "namespace eval ns3 { proc puts {msg} {} ; proc caller {} { puts hi } }\n";
        assert_eq!(resolved_for(src, "puts").as_deref(), Some("::ns3::puts"));
    }

    #[test]
    fn unknown_in_both_namespaces_keeps_local_first_guess() {
        // Neither ::ns4::mystery::call nor ::mystery::call is defined in
        // this file (a cross-file proc, or a typo W123 reports) — keep the
        // local-first candidate so cross-file consumers still see the
        // Tcl-priority guess.
        let src = "namespace eval ns4 { proc caller {} { mystery::call } }\n";
        assert_eq!(
            resolved_for(src, "mystery::call").as_deref(),
            Some("::ns4::mystery::call")
        );
    }

    #[test]
    fn w215_fires_for_unreachable_quoted_name() {
        assert!(diag_codes("set \"a}b\" 1", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_quiet_for_braced_escaped_name() {
        // `{a\}b}` is braced, so `\}` is preserved verbatim and the
        // runtime name `a\}b` IS brace-substitutable.
        assert!(!diag_codes("set {a\\}b} 1", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_fires_for_array_index_with_paren() {
        assert!(diag_codes("set arr(a)b) 1", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_quiet_for_normal_name() {
        assert!(!diag_codes("set normal 1", "tcl").contains(&"W215".to_string()));
    }

    // A namespace-qualified `set` target with
    // a dynamic trailing segment (`set ns::$k 1`) must not fire W215 —
    // `word_piece`'s reconstruction re-braces an unbraced `$k` piece to
    // `${k}` when rendering the word's display text (so an adjacent literal
    // suffix can't run into it), and that reconstruction — not the source,
    // not the runtime name — was what the reachability check inspected.
    // Confirmed against tclsh 8.6.14: `set k client_addr; set
    // ::ns::$k hello` writes the perfectly ordinary, `$`-reachable variable
    // `::ns::client_addr`; nothing about it is unreachable.

    #[test]
    fn w215_quiet_for_namespace_qualified_dynamic_suffix() {
        // FP: the exact corpus shape (`rust/tcl-irule-test/tcl/runner.tcl`,
        // `foreach {k v} $values { set ::state::connection::$k $v }`).
        assert!(!diag_codes("set ::state::connection::$k $v", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_quiet_for_dynamic_suffix_without_namespace() {
        // FP: the bug is not namespace-specific — any unbraced word with an
        // embedded, non-leading `$var` piece is affected.
        assert!(!diag_codes("set prefix_$k 1", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_quiet_for_dynamic_suffix_with_command_substitution() {
        // FP: `[cmd]` pieces hit the same reconstruction path as `$var`.
        assert!(!diag_codes("set prefix_[cmd] 1", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_still_fires_for_static_typo_after_the_fix() {
        // TN: the reconstruction path must not blunt the check for the genuine
        // case it exists for — a fully static (no `$`/`[`) stray-delimiter typo.
        assert!(diag_codes("set \"a}b\" 1", "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w215_suggests_close_in_scope_variable() {
        // TP: `"a}b"` is a stray-brace typo of the already-defined `ab`
        // (edit distance 1) — the message names it.
        let mut a = Analyser::new();
        let r = a.analyse("set ab 1\nset \"a}b\" 2\n", "tcl");
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == DiagCode::W215)
            .expect("W215");
        assert!(
            d.message.ends_with("; did you mean 'ab'?"),
            "expected an 'ab' suggestion: {:?}",
            d.message
        );
    }

    #[test]
    fn w215_no_suggestion_when_nothing_is_close() {
        // FP guard: no defined variable sits within the edit budget —
        // the message keeps its plain form.
        let mut a = Analyser::new();
        let r = a.analyse("set totally 1\nset \"qq}zz\" 2\n", "tcl");
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == DiagCode::W215)
            .expect("W215");
        assert!(
            !d.message.contains("did you mean"),
            "no suggestion expected: {:?}",
            d.message
        );
    }

    #[test]
    fn w215_quiet_for_backslash_continued_param_list() {
        // A parameter list wrapped across lines with `\`. Tcl
        // list-parses the braced param list, so `ddrtol\<newline>ddatol` is two
        // parameters (`ddrtol`, `ddatol`), not a single `ddrtol\` name — no
        // W215 unreachable-name warning should fire.
        let src = "proc p {a ddrtol\\\n        ddatol} { list $a $ddrtol $ddatol }";
        assert!(!diag_codes(src, "tcl").contains(&"W215".to_string()));

        // A TclOO `method` with a wrapped parameter list.
        let method_src = "oo::class create C {\n  method Fdjac2 {funct ifree ddrtol\\\n      ddatol} { list $ddrtol $ddatol }\n}\n";
        assert!(!diag_codes(method_src, "tcl").contains(&"W215".to_string()));
    }

    #[test]
    fn w116_fires_for_stub_shadowing_builtin() {
        let src = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub set {a:var b}\n# tcl-lsp: stubs-end\n";
        assert!(diag_codes(src, "tcl").contains(&"W116".to_string()));
    }

    #[test]
    fn w117_fires_for_stub_expr_shadowing_builtin() {
        let src = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub expr-func sin 1\n# tcl-lsp: stubs-end\n";
        assert!(diag_codes(src, "tcl").contains(&"W117".to_string()));
    }

    #[test]
    fn sidecar_stub_shadows_never_point_into_the_source_document() {
        let root = std::env::temp_dir().join(format!(
            "tcl-lsp-sidecar-shadow-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("tcl.tcl.stubs"),
            "stub set {value}\nstub expr-func sin 1\n",
        )
        .unwrap();
        let source = root.join("main.tcl");
        let result = Analyser::new()
            .with_file_path(Some(source.display().to_string()))
            .analyse("set value 1\n", "tcl");
        assert!(
            !result
                .diagnostics
                .iter()
                .any(|d| matches!(d.code, DiagCode::W116 | DiagCode::W117)),
            "sidecar shadow diagnostics must not be published on source spans: {:?}",
            result.diagnostics
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn w127_fires_for_value_outside_closed_set() {
        let src = "when HTTP_REQUEST { HTTP::version \"2.0\" }";
        assert!(diag_codes(src, "f5-irules").contains(&"W127".to_string()));
    }

    #[test]
    fn w127_quiet_for_allowed_value() {
        let src = "when HTTP_REQUEST { HTTP::version \"1.1\" }";
        assert!(!diag_codes(src, "f5-irules").contains(&"W127".to_string()));
    }

    #[test]
    fn configured_scope_scanners_preserve_irules_brace_boundary_and_84_literals() {
        // Mutation proof for both recursive scope sites: the
        // configured segmenter sees the iRules `}{` boundary as a second
        // argument, while the 8.4 config keeps `{*}` literal.
        let source = "set out [expr {$x + [set y]}] cmd {a}{b}";
        let config = tcl_lexer::LexerConfig::for_dialect("f5-irules");
        let cmd = crate::segmenter::segment_commands_with_offset_and_config(source, 0, config)
            .into_iter()
            .next()
            .expect("fixture command");
        assert_eq!(
            cmd.args().len(),
            5,
            "configured iRules words: {:?}",
            cmd.texts
        );
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let mut reads = Vec::new();
        collect_script_command_reads(source, &cmd, registry, config, &mut reads, None, &mut None);
        assert!(reads.iter().any(|r| r.name == "x"));
        assert!(reads.iter().any(|r| r.name == "y"));

        let eight_four = tcl_lexer::LexerConfig::for_dialect("tcl8.4");
        let old =
            crate::segmenter::segment_commands_with_offset_and_config("cmd {*}$x", 0, eight_four);
        assert!(old[0].expand_word.is_none(), "8.4 must keep {{*}} literal");
        let first_close = "set x ${a{b}c}\n";
        let tokens =
            tcl_lexer::Lexer::with_source_map(tcl_lexer::SourceMap::new(first_close), eight_four)
                .tokenise_all()
                .expect("8.4 first-close vector lexes");
        let map = tcl_lexer::SourceMap::new(first_close);
        assert_eq!(
            tokens
                .iter()
                .find(|token| token.kind == tcl_lexer::TokenType::Var)
                .map(|token| map.token_text(*token)),
            Some("a{b"),
            "8.4 uses the first-close ${{...}} rule"
        );
    }

    #[test]
    fn define_var_inserts_into_scope_and_all_variables() {
        let mut a = Analyser::new();
        let tok = Token::new(TokenType::Esc, span(0, 4));
        a.define_var("x", tok, &[], true, None);
        assert!(a.result.global_scope.variables.contains_key("x"));
        assert!(a.result.all_variables.contains_key("::::x"));
        let v = &a.result.global_scope.variables["x"];
        assert!(v.warn_if_unused);
        assert_eq!(v.definition_span, span(0, 4));
    }

    #[test]
    fn define_var_existing_only_escalates_warn_flag() {
        let mut a = Analyser::new();
        let tok = Token::new(TokenType::Esc, span(0, 4));
        a.define_var("x", tok, &[], false, None);
        assert!(!a.result.global_scope.variables["x"].warn_if_unused);
        a.define_var("x", tok, &[], true, None);
        assert!(a.result.global_scope.variables["x"].warn_if_unused);
        // Definition span unchanged — first definition wins.
        assert_eq!(
            a.result.global_scope.variables["x"].definition_span,
            span(0, 4)
        );
    }

    #[test]
    fn define_var_uses_explicit_definition_span() {
        let mut a = Analyser::new();
        let tok = Token::new(TokenType::Esc, span(0, 4));
        a.define_var("x", tok, &[], true, Some(span(10, 15)));
        assert_eq!(
            a.result.global_scope.variables["x"].definition_span,
            span(10, 15)
        );
    }

    #[test]
    fn record_var_read_local_scope() {
        let mut a = Analyser::new();
        let tok = Token::new(TokenType::Esc, span(0, 4));
        a.define_var("x", tok, &[], true, None);
        a.record_var_read("x", span(20, 21), &[]);
        assert_eq!(
            a.result.global_scope.variables["x"].references,
            vec![span(20, 21)]
        );
    }

    #[test]
    fn record_var_read_global_fallback_for_qualified_name() {
        // Var defined in global scope, read from a child namespace
        // via qualified name — should fall back to global.
        let mut a = make_analyser_with_namespace("ns1");
        let tok = Token::new(TokenType::Esc, span(0, 4));
        a.define_var("::x", tok, &[], true, None);
        a.record_var_read("::x", span(20, 21), &[0]);
        assert_eq!(
            a.result.global_scope.variables["::x"].references,
            vec![span(20, 21)]
        );
    }

    #[test]
    fn record_var_read_no_match_silent() {
        let mut a = Analyser::new();
        // No var defined; read does nothing.
        a.record_var_read("x", span(20, 21), &[]);
        // No panic, no references recorded anywhere.
        assert!(a.result.global_scope.variables.is_empty());
    }

    #[test]
    fn walk_scopes_from_root_visits_all() {
        let mut a = Analyser::new();
        let mut ns = Scope::new(ScopeKind::Namespace, "ns1");
        ns.children.push(Scope::new(ScopeKind::Proc, "::ns1::p"));
        a.result.global_scope.children.push(ns);
        a.result
            .global_scope
            .children
            .push(Scope::new(ScopeKind::Namespace, "ns2"));
        let paths = a.walk_scopes_from(&[]);
        assert_eq!(paths, vec![vec![], vec![0], vec![0, 0], vec![1]]);
    }

    /// Depth coverage: `walk_scopes_helper` recurses once per nested
    /// [`Scope`] child, with no depth cap of its own. Transitively bounded to
    /// `analyser::commands::MAX_BODY_DEPTH` (256) by the analyser pass
    /// that builds the `Scope` tree today, so this is defence-in-depth /
    /// consistency with every other full-tree walker in this crate, not a
    /// currently-reproducible crash. 2000 levels is comfortably past this
    /// new cap; the assertion is that `walk_scopes_from` returns at all,
    /// not what it returns.
    #[test]
    fn deeply_nested_scopes_survive_walk_scopes_from() {
        const DEPTH: usize = 2000;
        let mut a = Analyser::new();
        let mut leaf = Scope::new(ScopeKind::Proc, "::leaf");
        for i in 0..DEPTH {
            let mut wrapper = Scope::new(ScopeKind::Namespace, format!("ns{i}"));
            wrapper.children.push(leaf);
            leaf = wrapper;
        }
        a.result.global_scope.children.push(leaf);
        let paths = a.walk_scopes_from(&[]);
        assert!(!paths.is_empty());
    }

    fn var(name: &str, def_span: Span) -> VarDef {
        VarDef {
            name: name.to_string(),
            definition_span: def_span,
            references: Vec::new(),
            warn_if_unused: false,
            array_indices: std::collections::BTreeSet::new(),
            link_target: None,
            link_target_span: None,
        }
    }

    /// TP — a namespace-qualified occurrence is
    /// recorded with the `::`-rooted cell it names, whether it is written
    /// absolutely or relative to the enclosing namespace, so the workspace
    /// index can match it against a declaration in another document.
    #[test]
    fn qualified_var_occurrences_are_recorded_with_their_rooted_cell() {
        let src = "namespace eval app::colors {\n    variable palette red\n}\n\
                   puts $app::colors::palette\n\
                   puts $::app::colors::palette\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let cells: Vec<&str> = r
            .qualified_var_refs
            .iter()
            .map(|v| v.qualified_name.as_str())
            .collect();
        assert_eq!(
            cells,
            vec!["::app::colors::palette", "::app::colors::palette"],
            "both spellings name one cell",
        );
    }

    /// TN — an **unqualified** occurrence is never recorded: it names whatever
    /// the local scope chain supplies, which no other document can resolve.
    #[test]
    fn unqualified_var_occurrences_are_not_recorded_as_qualified_refs() {
        let src = "set counter 0\nincr counter\nputs $counter\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        assert!(
            r.qualified_var_refs.is_empty(),
            "bare names carry no cross-document identity: {:?}",
            r.qualified_var_refs,
        );
    }

    /// TP — the post-walk attach pass links a *relative*-qualified read to the
    /// declaring namespace cell in the same document, including when the read
    /// is written **before** the `namespace eval` that declares it.
    ///
    /// Oracle (tclsh 9.0.4 / 8.6.16): `proc p {} { return $::n::v }; namespace
    /// eval n { variable v 1 }; puts [p]` prints `1`.
    #[test]
    fn qualified_reads_attach_to_the_namespace_cell_regardless_of_order() {
        let src = "proc p {} { return $::n::v }\n\
                   namespace eval n {\n    variable v 1\n}\n\
                   puts $n::v\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let (_, var) = namespace_variables(&r.global_scope)
            .into_iter()
            .find(|(q, _)| q == "::n::v")
            .expect("::n::v declared");
        assert_eq!(
            var.references.len(),
            2,
            "both the earlier `$::n::v` and the later `$n::v` are references: {:?}",
            var.references,
        );
    }

    /// TP — `namespace_variables` enumerates exactly the cells
    /// `lookup_var_in_namespace` can find, and never a proc local.
    #[test]
    fn namespace_variables_enumerates_namespace_cells_only() {
        let src = "namespace eval a::b {\n    variable v 1\n}\n\
                   proc a::b::f {} {\n    set localOnly 2\n}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl9.0");
        let names: Vec<String> = namespace_variables(&r.global_scope)
            .into_iter()
            .map(|(q, _)| q)
            .collect();
        assert!(names.contains(&"::a::b::v".to_owned()), "{names:?}");
        assert!(
            !names.iter().any(|n| n.ends_with("::localOnly")),
            "a proc local is not a namespace cell: {names:?}",
        );
    }

    #[test]
    fn lookup_var_in_namespace_finds_var_in_matching_top_level_namespace() {
        // TP — the base case both mined findings (idx=107, idx=115) reduce
        // to: `namespace eval ::simple { variable v ... }`, then `$::simple::v`
        // referenced elsewhere.
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "::A");
        ns_a.variables
            .insert("v".to_string(), var("v", span(10, 11)));
        root.children.push(ns_a);

        let found = lookup_var_in_namespace(&root, "::A", "v");
        assert_eq!(found.map(|v| v.definition_span), Some(span(10, 11)));
        assert!(lookup_var_in_namespace(&root, "::A", "missing").is_none());
    }

    #[test]
    fn lookup_var_in_namespace_accumulates_through_nested_namespaces() {
        // TP — a namespace written 2+ levels deep must accumulate through
        // every enclosing `namespace eval`, exactly like command resolution
        // (`advance_command_resolution_namespace`, reused verbatim here).
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "A");
        let mut ns_b = Scope::new(ScopeKind::Namespace, "B");
        ns_b.variables
            .insert("v".to_string(), var("v", span(20, 21)));
        ns_a.children.push(ns_b);
        root.children.push(ns_a);

        assert_eq!(
            lookup_var_in_namespace(&root, "::A::B", "v").map(|v| v.definition_span),
            Some(span(20, 21))
        );
        // The intermediate namespace's own (empty) table must not be
        // mistaken for the leaf's.
        assert!(lookup_var_in_namespace(&root, "::A", "v").is_none());
    }

    #[test]
    fn lookup_var_in_namespace_finds_var_defined_in_a_reopened_block() {
        // TP — the generalisation the mined findings' fix direction calls
        // for: a namespace can be `namespace eval`-reopened any number of
        // times (even lexically unrelated ones), so a single Scope tree
        // node must never be assumed to hold every variable a qualified
        // reference might mean. Two independent `::A` blocks here; only the
        // second declares `v`.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.children.push(Scope::new(ScopeKind::Namespace, "::A"));
        let mut ns_a_reopened = Scope::new(ScopeKind::Namespace, "::A");
        ns_a_reopened
            .variables
            .insert("v".to_string(), var("v", span(30, 31)));
        root.children.push(ns_a_reopened);

        assert_eq!(
            lookup_var_in_namespace(&root, "::A", "v").map(|v| v.definition_span),
            Some(span(30, 31))
        );
    }

    #[test]
    fn lookup_var_in_namespace_skips_proc_locals_even_when_namespace_matches() {
        // FP guard — a proc's own defining ("command-resolution") namespace
        // can coincide with a target namespace path (any proc's does, by
        // construction), but its *local* variable table is never the
        // namespace's cells: a plain `set v 1` inside `proc ::A::f` has no
        // relation to a same-named `::A::v` unless linked via `variable`/
        // `global` (which resolves through the ordinary scope-chain walk,
        // not this namespace-table lookup). Only `f`'s *own* locals exist
        // here — `::A` itself declares nothing — so a hit would prove the
        // guard is missing.
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "::A");
        let mut proc_f = Scope::new(ScopeKind::Proc, "f");
        proc_f
            .variables
            .insert("v".to_string(), var("v", span(40, 41)));
        ns_a.children.push(proc_f);
        root.children.push(ns_a);

        assert!(
            lookup_var_in_namespace(&root, "::A", "v").is_none(),
            "a proc-local variable must never satisfy a namespace-qualified lookup"
        );
    }

    #[test]
    fn lookup_var_in_namespace_returns_none_for_unknown_namespace() {
        // TN — a target namespace that appears nowhere in the tree.
        let root = Scope::new(ScopeKind::Global, "::");
        assert!(lookup_var_in_namespace(&root, "::Nope", "v").is_none());
    }

    #[test]
    fn lookup_var_in_namespace_finds_global_scope_variable() {
        // TP — the degenerate `target_ns == "::"` case: the root scope
        // itself is `::`, so an absolute `$::v` reference must resolve
        // directly against the root's own variable table.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables.insert("v".to_string(), var("v", span(0, 1)));
        assert_eq!(
            lookup_var_in_namespace(&root, "::", "v").map(|v| v.definition_span),
            Some(span(0, 1))
        );
    }

    // `finalise_invocation_resolutions`'s local-vs-global candidate choice.
    // A "known" predicate that compared only the final deletion offset against
    // the candidate's own establishing offset, never the call site, would make
    // a namespaced local call textually *before* a later unconditional
    // deletion wrongly lose to the global candidate. Confirmed against
    // tclsh 8.6.14 throughout.

    #[test]
    fn local_call_before_later_deletion_resolves_local_not_global_codex_1009() {
        // TP: `foo::caller`'s own top-level
        // invocation runs before `rename foo::bar {}`, so its `bar` call
        // must still resolve to the local `::foo::bar`, not the global
        // `::bar` — confirmed against tclsh 8.6.14 (prints "local").
        let mut a = Analyser::new();
        let src = "proc bar {} { return global }\nnamespace eval foo {\n    proc bar {} { return local }\n    proc caller {} { return [bar] }\n}\nfoo::caller\nrename foo::bar {}\n";
        let r = a.analyse(src, "tcl8.6");
        let bar_call = r
            .command_invocations
            .iter()
            .find(|i| i.name == "bar" && !i.indirect)
            .expect("bar call recorded");
        assert_eq!(
            bar_call.resolved_qualified_name.as_deref(),
            Some("::foo::bar"),
            "a call before the deletion must still resolve to the local candidate"
        );
        assert!(
            bar_call.resolved_user_definition,
            "the position-sensitive winner is a live user definition at this call"
        );
    }

    #[test]
    fn qualified_name_for_var_decl_finds_var_in_matching_top_level_namespace() {
        // TP — the reverse of `lookup_var_in_namespace_finds_var_in_matching_top_level_namespace`:
        // given the declaration's own span, recover the
        // qualified name an alias elsewhere would name it by.
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "::A");
        ns_a.variables
            .insert("v".to_string(), var("v", span(10, 11)));
        root.children.push(ns_a);

        assert_eq!(
            qualified_name_for_var_decl(&root, span(10, 11)),
            Some("::A::v".to_string())
        );
    }

    #[test]
    fn local_call_after_deletion_still_falls_back_to_global_issue_973() {
        // FN guard: unlike the case above, `foo::caller` is
        // only ever invoked (at the top level) *after* `rename foo::bar
        // {}` runs, so the local `bar` is genuinely gone by the time the
        // call executes — it must still fall back to the global `::bar`.
        let mut a = Analyser::new();
        let src = "proc bar {} { return global }\nnamespace eval foo {\n    proc bar {} { return local }\n    rename foo::bar {}\n    proc caller {} { return [bar] }\n}\nfoo::caller\n";
        let r = a.analyse(src, "tcl8.6");
        let bar_call = r
            .command_invocations
            .iter()
            .find(|i| i.name == "bar" && !i.indirect)
            .expect("bar call recorded");
        assert_eq!(
            bar_call.resolved_qualified_name.as_deref(),
            Some("::bar"),
            "a call genuinely after the deletion must fall back to the global candidate"
        );
        assert!(
            bar_call.resolved_user_definition,
            "the global fallback is itself a live user definition"
        );
    }

    #[test]
    fn qualified_name_for_var_decl_accumulates_through_nested_namespaces() {
        // TP — mirrors `lookup_var_in_namespace_accumulates_through_nested_namespaces`.
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "A");
        let mut ns_b = Scope::new(ScopeKind::Namespace, "B");
        ns_b.variables
            .insert("v".to_string(), var("v", span(20, 21)));
        ns_a.children.push(ns_b);
        root.children.push(ns_a);

        assert_eq!(
            qualified_name_for_var_decl(&root, span(20, 21)),
            Some("::A::B::v".to_string())
        );
    }

    #[test]
    fn escape_hatch_requires_the_specific_enclosing_definitions_own_top_level_call() {
        // FN guard: an unrelated proc's top-level invocation elsewhere in
        // the file must not "lend" liveness to a different enclosing
        // definition that is itself never invoked — the escape hatch must
        // key off the *specific* body's own top-level call, not just
        // "some call happened somewhere before the deletion". `foo::bar`
        // is deleted, and `foo::caller` (the only body that calls it) is
        // never invoked anywhere — only the unrelated `baz::unrelated` is
        // — so the `bar` call must fall back to the global `::bar`.
        let mut a = Analyser::new();
        let src = "proc bar {} { return global }\nnamespace eval foo {\n    proc bar {} { return local }\n    proc caller {} { return [bar] }\n}\nnamespace eval baz {\n    proc unrelated {} { return 1 }\n}\nbaz::unrelated\nrename foo::bar {}\n";
        let r = a.analyse(src, "tcl8.6");
        let bar_call = r
            .command_invocations
            .iter()
            .find(|i| i.name == "bar" && !i.indirect)
            .expect("bar call recorded");
        assert_eq!(
            bar_call.resolved_qualified_name.as_deref(),
            Some("::bar"),
            "foo::caller is never invoked, so the escape hatch must not apply"
        );
    }

    #[test]
    fn escape_hatch_follows_a_chain_of_enclosing_definitions_issue_1015() {
        // FP guard: `foo::caller` is never invoked at the top
        // level — only `foo::entry` is — but `entry` calls `caller`, which
        // calls `bar`, all before the rename, so the local `::foo::bar`
        // stays the resolution. tclsh8.6/9.0 confirm the chain runs clean.
        let mut a = Analyser::new();
        let src = "proc bar {} { return global }\nnamespace eval foo {\n    proc bar {} { return local }\n    proc caller {} { return [bar] }\n    proc entry {} { return [caller] }\n}\nfoo::entry\nrename foo::bar {}\n";
        let r = a.analyse(src, "tcl8.6");
        let bar_call = r
            .command_invocations
            .iter()
            .find(|i| i.name == "bar" && !i.indirect)
            .expect("bar call recorded");
        assert_eq!(
            bar_call.resolved_qualified_name.as_deref(),
            Some("::foo::bar"),
            "foo::entry reaches foo::caller, which reaches bar, before the rename"
        );
    }

    #[test]
    fn escape_hatch_terminates_on_a_never_entered_mutual_recursion_cycle_issue_1015() {
        // TP guard: `foo::ping` and `foo::pong` call each
        // other and nothing calls either, so neither is ever reached — the
        // reachability fixpoint must terminate and leave the escape hatch
        // shut, falling the `bar` call back to the global `::bar`.
        let mut a = Analyser::new();
        let src = "proc bar {} { return global }\nnamespace eval foo {\n    proc bar {} { return local }\n    proc ping {} { pong\n        return [bar] }\n    proc pong {} { return [ping] }\n}\nrename foo::bar {}\n";
        let r = a.analyse(src, "tcl8.6");
        let bar_call = r
            .command_invocations
            .iter()
            .find(|i| i.name == "bar" && !i.indirect)
            .expect("bar call recorded");
        assert_eq!(
            bar_call.resolved_qualified_name.as_deref(),
            Some("::bar"),
            "neither cycle member is ever reached, so the escape hatch must not apply"
        );
    }

    #[test]
    fn qualified_name_for_var_decl_skips_proc_locals() {
        // FP guard — a proc-local variable's declaration span must never
        // produce a qualified name: `ScopeKind::Proc` is excluded from the
        // walk exactly like `lookup_var_in_namespace_skips_proc_locals_even_when_namespace_matches`,
        // since a bare `set v 1` inside a proc has no relation to any
        // namespace cell unless linked via `variable`/`global` (a separate
        // `VarDef` with its own `link_target`, not this one).
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "::A");
        let mut proc_f = Scope::new(ScopeKind::Proc, "f");
        proc_f
            .variables
            .insert("v".to_string(), var("v", span(40, 41)));
        ns_a.children.push(proc_f);
        root.children.push(ns_a);

        assert!(
            qualified_name_for_var_decl(&root, span(40, 41)).is_none(),
            "a proc-local variable's span must never resolve to a qualified name"
        );
    }

    #[test]
    fn qualified_name_for_var_decl_returns_none_for_unknown_span() {
        // TN — a span that names no declaration anywhere in the tree.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables.insert("v".to_string(), var("v", span(0, 1)));
        assert!(qualified_name_for_var_decl(&root, span(99, 100)).is_none());
    }

    #[test]
    fn qualified_name_for_var_decl_finds_global_scope_variable() {
        // TP — the degenerate root/`::` case: a variable declared directly
        // in the global scope qualifies as `::name`, not `::::name`.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables.insert("v".to_string(), var("v", span(0, 1)));
        assert_eq!(
            qualified_name_for_var_decl(&root, span(0, 1)),
            Some("::v".to_string())
        );
    }

    #[test]
    fn qualified_name_for_var_decl_does_not_double_prefix_a_literal_qualified_name() {
        // TP: `bind_value_word_assignment`/`define_var` never
        // re-qualify a name they're given (`normalise_var_name` only strips
        // a `$`/`${…}` wrapper and an array index), so a literal `set
        // ::tolComp val` stores `VarDef::name == "::tolComp"` verbatim, not
        // the bare tail `"tolComp"`. Prefixing that with `ns` again would
        // produce `"::::tolComp"`, matching no alias's `link_target`.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables
            .insert("::tolComp".to_string(), var("::tolComp", span(50, 60)));
        assert_eq!(
            qualified_name_for_var_decl(&root, span(50, 60)),
            Some("::tolComp".to_string())
        );
    }

    #[test]
    fn lookup_var_by_qualified_name_finds_a_bare_tail_namespace_variable() {
        // TP — the ordinary `variable`-declared namespace cell shape,
        // delegated straight through to `lookup_var_in_namespace`.
        let mut root = Scope::new(ScopeKind::Global, "::");
        let mut ns_a = Scope::new(ScopeKind::Namespace, "::A");
        ns_a.variables
            .insert("v".to_string(), var("v", span(10, 11)));
        root.children.push(ns_a);

        assert_eq!(
            lookup_var_by_qualified_name(&root, "::A::v").map(|v| v.definition_span),
            Some(span(10, 11))
        );
    }

    #[test]
    fn lookup_var_by_qualified_name_finds_a_literal_qualified_top_level_set() {
        // TP — a plain `set ::tolComp val` at global scope stores its key
        // verbatim (`"::tolComp"`), which the bare-tail lookup alone
        // (`base_name == "tolComp"`) can never match; the literal-name
        // fallback must.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables
            .insert("::tolComp".to_string(), var("::tolComp", span(50, 60)));

        assert_eq!(
            lookup_var_by_qualified_name(&root, "::tolComp").map(|v| v.definition_span),
            Some(span(50, 60))
        );
    }

    #[test]
    fn lookup_var_by_qualified_name_finds_an_unqualified_top_level_set() {
        // TP — the other half: an *unqualified* `set tolComp val` at global
        // scope stores the bare key `"tolComp"`, found by the tail-based
        // lookup with no fallback needed.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables
            .insert("tolComp".to_string(), var("tolComp", span(50, 60)));

        assert_eq!(
            lookup_var_by_qualified_name(&root, "::tolComp").map(|v| v.definition_span),
            Some(span(50, 60))
        );
    }

    #[test]
    fn lookup_var_by_qualified_name_does_not_conflate_unrelated_literal_cells() {
        // FP guard — two literal-qualified cells in different namespaces
        // must never cross-match just because both are reachable via the
        // literal-name fallback.
        let mut root = Scope::new(ScopeKind::Global, "::");
        root.variables
            .insert("::A::x".to_string(), var("::A::x", span(1, 2)));
        root.variables
            .insert("::B::x".to_string(), var("::B::x", span(3, 4)));

        assert_eq!(
            lookup_var_by_qualified_name(&root, "::A::x").map(|v| v.definition_span),
            Some(span(1, 2))
        );
        assert_eq!(
            lookup_var_by_qualified_name(&root, "::B::x").map(|v| v.definition_span),
            Some(span(3, 4))
        );
    }

    #[test]
    fn lookup_var_by_qualified_name_returns_none_for_unknown_target() {
        // TN
        let root = Scope::new(ScopeKind::Global, "::");
        assert!(lookup_var_by_qualified_name(&root, "::Nope::v").is_none());
    }
}
