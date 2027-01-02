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

//! The document's **realm command-binding state** — the single-realm
//! `command_bindings` map of the model's `RealmState`, produced by one
//! top-level scan and answered as [`tcl_registry::model::BindingKnowledge`]
//! ([`CommandBindingRealm::knowledge_at`]) or as the head-word projection
//! source-text consumers read ([`CommandBindingRealm::resolve`] /
//! [`HeadWords`]). It is the only head-identity table: one vocabulary,
//! spec-keyed.
//!
//! Tcl resolves a command by its interpreter-level *binding*, not by the
//! spelling used to invoke it.  Three statically visible statements move that
//! binding, and this module turns the ones a document certainly runs into a small, offset-keyed table the source-text consumers
//! consult before they hand a head to the registry:
//!
//! ```tcl
//! namespace import ::tcltest::*   ;# `test`   now *is* `::tcltest::test`
//! interp alias {} myfmt {} format ;# `myfmt`  now *is* `format`
//! rename format origfmt           ;# `origfmt` is `format`, and `format` is gone
//! proc format {args} { … }        ;# `format` is a user proc, not the built-in
//! ```
//!
//! Every fact carries the byte offset of the statement that established it and
//! applies only to heads **at or after** it, so an alias cannot retroactively
//! re-tag an earlier call and a `rename` correctly leaves the calls before it
//! alone.  Verified against tclsh 9.0.4 and 8.6.16 (byte-identical): after
//! `rename format origfmt; proc format {args} {return USER}`, `format x`
//! answers `USER` and `origfmt %d 7` answers `7`.
//!
//! # What this deliberately does not do
//!
//! The table is **sound by abstention** — every shape it cannot prove leaves
//! the head unchanged, and every shape that provably *breaks* a registry
//! binding marks the head [`RealmBinding::Rebound`] so no registry grammar is
//! applied to it.  Specifically:
//!
//! * **Dynamic heads and dynamic bindings** — `rename $old new`,
//!   `interp alias {} $n {} eval`, `interp alias {} n {} $t` — record nothing
//!   ([`tcl_syntax::naming::is_dynamic_word`] rejects them), so a call through
//!   the name keeps its literal identity rather than gaining a wrong one.
//! * **Imports a namespace would refuse** — a `namespace import` without
//!   `-force` that meets a command the namespace already defines, or one
//!   imported from elsewhere, states nothing for that pattern or the rest of
//!   the statement. An import inside a `namespace eval` body binds only that
//!   namespace, a relative pattern resolves from it, and `namespace forget`
//!   lets lookup fall back to the global table again.
//! * **Pre-bound alias arguments** — `interp alias {} pad {} format %08x`
//!   shifts every argument index, so the layout cannot be reused; the alias
//!   name is marked `Rebound` instead of aliased.
//! * **Another interpreter** — a non-empty `srcPath` (`interp alias slave …`)
//!   binds a name in a *child* interpreter and changes nothing here, so it
//!   records nothing at all; a non-empty `targetPath` points at a command this
//!   document cannot see, so the name is marked `Rebound`.  Hidden commands in
//!   a safe interpreter are likewise invisible: this document's own command
//!   table is what is being described.
//! * **Conditional bindings** — a body that may not run changes what its own
//!   heads read. After it, a name it changed is [`RealmBinding::Rebound`]
//!   where the two paths disagree; a guarded `proc` for a command the release
//!   has is taken for a stand-in and states nothing. `uplevel` and `interp
//!   eval` bodies are not followed. The walk itself is `realm/flow.rs`.
//! * **Namespaces** — a binding stated in a `namespace eval` body is recorded
//!   against that namespace rather than the document, because a `proc` inside
//!   `namespace eval ::n` defines `::n::format`, not `::format` (tclsh 9.0.4:
//!   `::n::format q` → `ns:q`, global `format` untouched). A bare head reads
//!   its own namespace's facts, then its `namespace path`, then the global
//!   ones, the way C Tcl resolves a command.
//! * **`unknown` fallback and traces** — nothing is inferred from them.
//!
//! # Positioned and unpositioned readers
//!
//! [`CommandBindingRealm::resolve`] answers for a head at a known byte offset.
//! Several consumers re-lex a body out of its own decoded text (the formatter
//! reformats `arg.text`, the minifier re-minifies a body slice, the call-graph
//! scan segments a body string at offset 0), so no absolute offset exists at
//! the point of the query.  Those read
//! [`CommandBindingRealm::resolve_unpositioned`], which considers *every* fact
//! about the spelling at once and abstains ([`RealmBinding::Rebound`]) unless
//! they all agree — a document that binds a name twice cannot be read without
//! a position, and guessing one of the two is exactly the fallback-to-spelling
//! this module exists to remove.

use std::borrow::Cow;
use std::rc::Rc;

use crate::alias::{is_current_interpreter, source_binding_context};
use crate::segmenter::segment_commands_with_offset_and_config;
use rustc_hash::{FxHashMap, FxHashSet};
use tcl_registry::model::{BindingKnowledge, BindingTarget, ResolvedContext, SpecKey};
use tcl_registry::{CommandBindingTransition, CommandRegistry, CommandSpec, TransitionSubject};
use tcl_syntax::naming::is_dynamic_word;

mod flow;
use flow::{Cursor, DeferredBody, Scan};
pub(crate) use flow::{may_rebind_a_computed_name, may_rebind_in_a_script};

/// What a command head resolves to at one point in a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealmBinding<'a> {
    /// The head names this registry command — the head text itself when no
    /// fact applies, or the effective target of a proven import / alias /
    /// rename.
    Command(&'a str),
    /// The head's binding was provably taken over by something the registry
    /// does not model: a `rename` moved the built-in away, a user `proc`
    /// redefined it, or an alias bound it to an unresolvable target.  No
    /// registry grammar applies.
    Rebound,
}

/// A binding fact without borrowing the head spelling supplied by the caller.
///
/// This is the cross-crate form of [`CommandBindingRealm`] lookup: a consumer can
/// preserve its own written text when no fact applies, while a resolved target
/// borrows from the map. That separation avoids making a syntax/registry
/// caller manufacture compiler-owned copies merely to compare a command head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealmBindingFact<'a> {
    /// No applicable fact; the written spelling remains the identity.
    Unchanged,
    /// A proven alias/import/rename target.
    Command(&'a str),
    /// The spelling was provably rebound away from registry semantics.
    Rebound,
}

impl<'a> RealmBinding<'a> {
    /// The name to resolve registry grammar against.
    ///
    /// [`Self::Rebound`] answers with the empty string, which
    /// [`CommandRegistry::get`] never resolves — so every registry query a
    /// consumer already makes (`arg_indices_for_role`, `format_string_args`,
    /// `handle_binding`, …) answers "not a known command" without that
    /// consumer testing the variant.
    #[must_use]
    pub fn spec_name(self) -> &'a str {
        match self {
            Self::Command(name) => name,
            Self::Rebound => "",
        }
    }

    /// Whether the head's registry binding was provably taken over.
    #[must_use]
    pub fn is_rebound(self) -> bool {
        matches!(self, Self::Rebound)
    }
}

/// A command head in its two forms — the spelling the source wrote, and the
/// registry name that spelling effectively resolves to.
///
/// The two are the same for almost every head, and differ once the document
/// rebinds a name.  Which of the two a test must read is a real distinction,
/// not a convenience:
///
/// * a **global command** lookup reads [`Self::resolved`], so `::snit::type`,
///   a proven alias of it, and the bare spelling all answer alike (and a
///   rebound spelling answers nothing);
/// * a **lexical** test reads [`Self::written`] — a class-body member
///   sub-keyword (`method`, `constructor`) or a `$var` head is not a command
///   binding at all, so a top-level `rename method …` says nothing about the
///   word inside an `oo::define`.
#[derive(Debug, Clone, Copy)]
pub struct HeadWords<'a> {
    /// The head exactly as the source spells it.
    pub written: &'a str,
    /// The registry name the spelling resolves to — empty when the head was
    /// provably rebound, which every registry query then answers "unknown" for.
    pub resolved: &'a str,
}

impl<'a> HeadWords<'a> {
    /// A head with nothing proven about it: written and resolved alike.
    #[must_use]
    pub fn plain(written: &'a str) -> Self {
        Self {
            written,
            resolved: written,
        }
    }
}

/// The head identities one procedure or method body sees, for an analysis of
/// that body on its own: per spelling the body mentions, what it is bound to
/// from each offset in the body where that changes. Sorted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BodyIdentities(Vec<(String, Vec<(u32, FactBinding)>)>);

impl BodyIdentities {
    /// The realm of a document that is just the body's text.
    #[must_use]
    pub fn realm(&self) -> CommandBindingRealm {
        let mut realm = CommandBindingRealm::default();
        for (head, bindings) in &self.0 {
            for &(from, binding) in bindings {
                realm.record_in_scope(head, binding, from, None);
            }
        }
        realm
    }
}

/// What one realm fact binds a head spelling to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FactBinding {
    /// A proven registry identity: the head *is* this spec here (a proven
    /// import / alias / rename chain).
    Spec(SpecKey),
    /// The head's binding was provably taken over by something the
    /// registry does not model — a user `proc` shadow, an alias with
    /// pre-bound arguments or an unmodelled target. The command *exists*;
    /// no registry grammar applies.
    TakenOver,
    /// The head was provably deleted (`rename NAME {}`, an alias
    /// deletion, or a `rename OLD NEW` moving `OLD` away): nothing is
    /// bound here from this point on.
    Deleted,
    /// `namespace forget` removed an import: the namespace's own table no
    /// longer binds the head, so lookup falls through to the global one.
    Vacated,
    /// A body that may not have run binds the head differently from what it
    /// was before, so either command may answer here.
    Ambiguous,
}

/// One binding fact about one head spelling.
#[derive(Debug, Clone, Copy)]
struct RealmFact {
    /// Byte offset of the statement that established it; the fact applies to
    /// heads at or after this offset only.
    from: u32,
    /// What the head is bound to from that offset.
    binding: FactBinding,
    /// The command table the fact belongs to: `None` for the global one,
    /// otherwise an index into [`CommandBindingRealm::namespace_names`].
    /// A bare head reads its own namespace's facts before the global ones.
    scope: Option<u32>,
    /// The procedure body whose own heads alone read the fact, positioned
    /// within it; `None` for a fact about the document.
    body: Option<u32>,
    /// Where the fact stands in the order the document runs.
    seq: u32,
    /// The statement may not have run.
    conditional: bool,
}

/// One `namespace path` in force from `from`.
#[derive(Debug)]
struct PathFact {
    namespace: u32,
    from: u32,
    body: Option<u32>,
    seq: u32,
    entries: Vec<String>,
    /// The path may not have been set.
    conditional: bool,
}

/// What a lookup may see: the command table it starts from and the facts in
/// force there.
#[derive(Clone, Copy)]
struct View<'a> {
    namespace: Option<&'a str>,
    at: u32,
    body: Option<u32>,
    /// A procedure body sees the document as its first call left it.
    seq: u32,
}

impl View<'_> {
    fn sees(self, body: Option<u32>, from: u32, seq: u32) -> bool {
        match (body, self.body) {
            (None, Some(_)) => seq < self.seq,
            (body, seen) => body == seen && from <= self.at,
        }
    }
}

/// One `namespace eval` body the scan descended into.
#[derive(Debug)]
struct NamespaceScope {
    /// The shared command table of every body in the same namespace.
    namespace: u32,
    /// Byte offsets of the body's inner text, `[start, end)`.
    start: u32,
    end: u32,
}

/// Every statically proven command-identity fact in one document, keyed by the
/// head spelling as written.
///
/// Both the bare and the explicitly global spelling of a bound name are
/// recorded, because C Tcl resolves them to the same command
/// (`namespace which -command ::myfmt` → `::myfmt`) and a consumer must not
/// have to strip qualifiers itself.
///
/// A fact stated inside a `namespace eval` body is scoped to that namespace
/// rather than to the document, because that is what C Tcl does with it: a
/// bare head is looked up in the current namespace's command table and only
/// then in the global one.
#[derive(Debug, Default)]
pub struct CommandBindingRealm {
    facts: FxHashMap<String, Vec<RealmFact>>,
    /// Canonical names of the namespace command tables, including the parent
    /// namespaces `namespace eval` creates while opening a nested name.
    namespace_names: Vec<String>,
    /// The `namespace eval` bodies the scan descended into, in source order.
    namespaces: Vec<NamespaceScope>,
    /// Namespace removals also affect commands discovered after this scan.
    namespace_deletions: Vec<(String, u32)>,
    paths: Vec<PathFact>,
    /// The procedure bodies of the document, and the innermost one from each
    /// offset where that changes, sorted.
    bodies: Vec<DeferredBody>,
    body_regions: Vec<(u32, Option<u32>)>,
    /// How many facts have been stated.
    stated: u32,
    /// Where the scan is, while it runs.
    cursor: Option<Cursor>,
    /// Who reads the facts.
    reading: Reading,
    /// A statement that may change a binding is nested too deeply to read.
    pub(crate) cut_off: bool,
    /// The commands that are not certain any more, as the scan came to a limit.
    doubts: FxHashSet<String>,
    /// What is stated now joins them.
    doubting: bool,
}

/// What a binding that is not certain counts for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Reading {
    /// A report stays quiet about a guarded definition of a command that the
    /// release has: it is mostly a stand-in for an older release.
    #[default]
    Reports,
    /// A rewrite must be right whichever command the name has.
    Rewrites,
}

/// The shared empty map, for a consumer that has no document to scan (an
/// IR-only caller, a unit-test harness).  Nothing is bound, so every head
/// keeps its own spelling.
static EMPTY_REALM: std::sync::LazyLock<CommandBindingRealm> =
    std::sync::LazyLock::new(CommandBindingRealm::default);

impl CommandBindingRealm {
    /// The empty map — no document, so no binding fact.
    #[must_use]
    pub fn none() -> &'static Self {
        &EMPTY_REALM
    }

    /// Whether the document stated any binding fact at all — lets a caller
    /// skip per-head lookups entirely for the overwhelmingly common document
    /// that imports, aliases, and renames nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }

    /// Every command name a binding fact is stated for.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.facts.keys().map(String::as_str)
    }

    /// The identities the body `text` at `start` sees, or `None` when it
    /// mentions no name the document binds.
    #[must_use]
    pub fn body_identities(&self, text: &str, start: u32) -> Option<BodyIdentities> {
        if self.facts.is_empty() {
            return None;
        }
        let end = start.saturating_add(u32::try_from(text.len()).unwrap_or(u32::MAX));
        let mut seen: Vec<(String, Vec<(u32, FactBinding)>)> = Vec::new();
        let mut spellings: FxHashMap<&str, Vec<u32>> = FxHashMap::default();
        for (name, facts) in &self.facts {
            if !text.contains(tcl_syntax::naming::key_tail(name)) {
                continue;
            }
            // A call may leave out any leading qualifiers of the name.
            let tails = std::iter::successors(Some(name.as_str()), |name| {
                name.strip_prefix("::")
                    .or_else(|| name.split_once("::").map(|(_, tail)| tail))
            });
            for spelling in tails.filter(|spelling| text.contains(spelling)) {
                spellings.entry(spelling).or_default().extend(
                    facts
                        .iter()
                        .filter(|fact| fact.body.is_some() && start < fact.from && fact.from < end)
                        .map(|fact| fact.from),
                );
            }
        }
        for (spelling, mut changes) in spellings {
            changes.push(start);
            changes.sort_unstable();
            changes.dedup();
            let mut bindings: Vec<(u32, FactBinding)> = Vec::new();
            for at in changes {
                let binding = self.fact_at(spelling, at);
                if bindings.last().map(|(_, binding)| *binding)
                    != Some(binding.unwrap_or(FactBinding::Vacated))
                    && (binding.is_some() || !bindings.is_empty())
                {
                    bindings.push((at - start, binding.unwrap_or(FactBinding::Vacated)));
                }
            }
            if !bindings.is_empty() {
                seen.push((spelling.to_owned(), bindings));
            }
        }
        seen.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        (!seen.is_empty()).then_some(BodyIdentities(seen))
    }

    /// Every namespace the document deletes, with the offset of the deletion.
    pub(crate) fn deleted_namespaces(&self) -> &[(String, u32)] {
        &self.namespace_deletions
    }

    /// Deletion offsets for the namespace, optionally delayed until active
    /// frames unwind. Includes deletions of ancestor namespaces.
    pub(crate) fn namespace_teardowns<'a>(
        &'a self,
        namespace: &'a str,
        defer_active: bool,
    ) -> impl Iterator<Item = u32> + 'a {
        self.namespace_deletions
            .iter()
            .filter(move |(deleted, _)| namespace_tree_contains(deleted, namespace))
            .map(move |(deleted, at)| {
                if !defer_active {
                    return *at;
                }
                // Tcl retains a deleted namespace while its frame is active.
                self.namespaces
                    .iter()
                    .filter(|scope| scope.start <= *at && *at < scope.end)
                    .filter(|scope| {
                        self.scope_name(Some(scope.namespace))
                            .is_some_and(|active| {
                                namespace_tree_contains(deleted, active)
                                    && namespace_tree_contains(active, namespace)
                            })
                    })
                    .map(|scope| scope.end)
                    .max()
                    .unwrap_or(*at)
            })
    }

    /// The effective identity of `head` invoked at byte offset `at`.
    ///
    /// The **latest** fact at or before `at` wins, so a document that renames a
    /// name and then rebinds it again reads correctly at every point between.
    /// With no applicable fact the head keeps its own spelling.
    #[must_use]
    pub fn resolve<'a>(&'a self, head: &'a str, at: u32) -> RealmBinding<'a> {
        match self.binding_at(head, at) {
            RealmBindingFact::Unchanged => RealmBinding::Command(head),
            RealmBindingFact::Command(name) => RealmBinding::Command(name),
            RealmBindingFact::Rebound => RealmBinding::Rebound,
        }
    }

    /// The command-table fact applicable to `head` at `at`, if any.
    ///
    /// Unlike [`Self::resolve`], this never borrows the caller's spelling, so
    /// registry-owned recursive walkers can use it through
    /// [`tcl_registry::events::CommandHeadResolver`] without a dependency from
    /// the registry back into the compiler.
    #[must_use]
    pub fn binding_at(&self, head: &str, at: u32) -> RealmBindingFact<'_> {
        match self.fact_at(head, at) {
            None => RealmBindingFact::Unchanged,
            Some(FactBinding::Spec(key)) => RealmBindingFact::Command(key.name()),
            Some(FactBinding::TakenOver | FactBinding::Deleted | FactBinding::Ambiguous) => {
                RealmBindingFact::Rebound
            }
            Some(FactBinding::Vacated) => unreachable!("fact_at never yields a vacated slot"),
        }
    }

    /// Whether `head` names another command when the call at `at` starts,
    /// before what that call itself binds.
    #[must_use]
    pub(crate) fn is_rebound_before(&self, head: &str, at: u32) -> bool {
        let Some(before) = at.checked_sub(1) else {
            return false;
        };
        let view = View {
            at: before,
            ..self.view(at)
        };
        self.fact_in(head, view)
            .is_some_and(|fact| !matches!(fact, FactBinding::Spec(_)))
    }

    /// The latest applicable fact's binding for `head` at `at`, if any.
    /// A vacated slot is never returned: it reads as no fact in its table.
    fn fact_at(&self, head: &str, at: u32) -> Option<FactBinding> {
        if self.facts.is_empty() {
            return None;
        }
        self.fact_in(head, self.view(at))
    }

    fn fact_in(&self, head: &str, view: View<'_>) -> Option<FactBinding> {
        let first = self.fact_seen(head, view);
        let runs_again = self.reading == Reading::Rewrites && self.cursor.is_none();
        if runs_again && self.changes_after_a_call(head, view, first) {
            return Some(FactBinding::Ambiguous);
        }
        first
    }

    /// Whether `head` may reach another command than `first` in a later call
    /// of the procedure body that `view` is in.
    fn changes_after_a_call(&self, head: &str, view: View<'_>, first: Option<FactBinding>) -> bool {
        let Some(body) = view.body else { return false };
        let called = self.bodies[body as usize].called.unwrap_or(0);
        self.facts_for_spelling(head).is_some_and(|facts| {
            facts.iter().any(|fact| {
                fact.body.is_none()
                    && fact.seq >= called
                    && fact.binding != FactBinding::Vacated
                    && Some(fact.binding) != first
                    && self
                        .scope_name(fact.scope)
                        .is_none_or(|scope| Some(scope) == view.namespace)
            })
        })
    }

    fn fact_seen(&self, head: &str, view: View<'_>) -> Option<FactBinding> {
        if self.facts.is_empty() {
            return None;
        }
        let unrooted_qualified =
            tcl_syntax::naming::is_qualified(head.as_bytes()) && !head.starts_with("::");
        let facts = self.facts_for_spelling(head);
        if facts.is_none() && !unrooted_qualified && self.paths.is_empty() {
            return None;
        }
        if unrooted_qualified
            && let Some(namespace) = view.namespace.filter(|namespace| *namespace != "::")
        {
            let qualified = tcl_syntax::naming::qualify(namespace, head);
            if let Some(facts) = self.facts.get(&qualified)
                && let Some(binding) = self.latest_fact(facts, None, view)
                && binding != FactBinding::Deleted
            {
                return Some(binding);
            }
        }
        // The current command table wins over the global one. A namespace
        // nested inside it has a separate table, and does not see its parents.
        let local = view
            .namespace
            .and_then(|namespace| self.latest_fact(facts?, Some(namespace), view));
        local
            .or_else(|| self.path_fact(head, view))
            .or_else(|| self.latest_fact(facts?, None, view))
    }

    /// What the `namespace path` in force finds for `head`, before the global
    /// table is read.
    fn path_fact(&self, head: &str, view: View<'_>) -> Option<FactBinding> {
        if self.paths.is_empty() || head.starts_with("::") {
            return None;
        }
        let path = self
            .paths
            .iter()
            .filter(|path| {
                self.scope_name(Some(path.namespace)) == view.namespace
                    && view.sees(path.body, path.from, path.seq)
            })
            .max_by_key(|path| (path.body.is_some(), path.from))?;
        path.entries
            .iter()
            .find_map(|entry| {
                self.facts
                    .get(&tcl_syntax::naming::qualify(entry, head))
                    .and_then(|facts| self.latest_fact(facts, None, view))
                    .filter(|binding| *binding != FactBinding::Deleted)
            })
            .map(|binding| {
                if path.conditional {
                    FactBinding::Ambiguous
                } else {
                    binding
                }
            })
    }

    /// The facts a head at `at` reads: those of the procedure body around it
    /// and what its first call finds, or the document's up to that offset.
    fn view(&self, at: u32) -> View<'_> {
        if let Some(cursor) = &self.cursor {
            let (body, at) = cursor.reads(at);
            return View {
                namespace: self.scope_name(cursor.namespace),
                at,
                body,
                seq: u32::MAX,
            };
        }
        let body = self.body_at(at);
        View {
            namespace: self.namespace_at(at),
            at,
            body,
            seq: body
                .and_then(|body| self.bodies.get(body as usize))
                .and_then(|body| body.called)
                .unwrap_or(u32::MAX),
        }
    }

    /// The innermost procedure body containing `at`.
    fn body_at(&self, at: u32) -> Option<u32> {
        let after = self.body_regions.partition_point(|(start, _)| *start <= at);
        self.body_regions.get(after.checked_sub(1)?)?.1
    }

    fn latest_fact(
        &self,
        facts: &[RealmFact],
        scope: Option<&str>,
        view: View<'_>,
    ) -> Option<FactBinding> {
        facts
            .iter()
            .filter(|fact| {
                view.sees(fact.body, fact.from, fact.seq) && self.scope_name(fact.scope) == scope
            })
            .max_by_key(|fact| (fact.body.is_some(), fact.from))
            .map(|fact| fact.binding)
            .filter(|binding| *binding != FactBinding::Vacated)
    }

    /// Whether [`Self::called_command_at`] may answer differently for `head` at
    /// two places of the document.
    #[must_use]
    pub fn depends_on_place(&self, head: &str) -> bool {
        !self.facts.is_empty()
            && (self.facts_for_spelling(head).is_some()
                || !self.paths.is_empty()
                || (tcl_syntax::naming::is_qualified(head.as_bytes()) && !head.starts_with("::")))
    }

    fn facts_for_spelling(&self, head: &str) -> Option<&[RealmFact]> {
        self.facts
            .get(head)
            .or_else(|| {
                head.contains(":::")
                    .then(|| tcl_syntax::naming::canonical_written_command(head))
                    .and_then(|written| self.facts.get(&written))
            })
            .map(Vec::as_slice)
    }

    /// The fully-qualified name of the namespace a fact's `scope` names.
    fn scope_name(&self, scope: Option<u32>) -> Option<&str> {
        let index = scope? as usize;
        self.namespace_names.get(index).map(String::as_str)
    }

    /// The namespace whose command table a head at byte offset `at` resolves
    /// against first — the innermost `namespace eval` body containing `at`,
    /// or `None` at document level.
    fn namespace_at(&self, at: u32) -> Option<&str> {
        self.scope_name(self.scope_index_at(at))
    }

    /// The command table of the innermost `namespace eval` body containing
    /// `at`, as an index into [`Self::namespace_names`].
    fn scope_index_at(&self, at: u32) -> Option<u32> {
        if let Some(cursor) = &self.cursor {
            return cursor.namespace;
        }
        // The walk records nested bodies after their enclosing bodies.
        // Reverse order finds the innermost body containing this offset.
        self.namespaces
            .iter()
            .rev()
            .find(|ns| ns.start <= at && at < ns.end)
            .map(|ns| ns.namespace)
    }

    /// Who `head` is at byte offset `at`, as far as the document's own facts
    /// say: the source-text projection of [`HeadVerdict`]. With no fact the
    /// head keeps its spelling ([`HeadVerdict::Builtin`] of it), a proven
    /// import / alias / rename names its target, a takeover is
    /// [`HeadVerdict::Rebound`], and a deletion leaves the head
    /// [`HeadVerdict::Unknown`].
    #[must_use]
    pub fn verdict_at(&self, head: &str, at: u32) -> HeadVerdict {
        match self.binding_at(head, at) {
            RealmBindingFact::Unchanged => HeadVerdict::Builtin(head.to_owned()),
            RealmBindingFact::Command(name) => HeadVerdict::Builtin(name.to_owned()),
            RealmBindingFact::Rebound => match self.fact_at(head, at) {
                Some(FactBinding::Deleted) => HeadVerdict::Unknown,
                _ => HeadVerdict::Rebound {
                    key: head.to_owned(),
                    resolvable: true,
                },
            },
        }
    }

    /// The registry command a call of `head` at `at` runs, if it runs one:
    /// [`Self::verdict_at`], or the target of an import that may not have been
    /// made, as in `if {"::tcltest" ni [namespace children]} {…}`, when nothing
    /// else in the document binds the name. Without the import the call fails,
    /// so this is for reading what the call does, never for replacing it.
    #[must_use]
    pub fn called_command_at<'a>(
        &'a self,
        commands: &CommandRegistry,
        head: &'a str,
        at: u32,
    ) -> Option<&'a str> {
        match self.fact_at(head, at) {
            Some(FactBinding::Spec(key)) => Some(key.name()),
            Some(FactBinding::TakenOver | FactBinding::Deleted | FactBinding::Vacated) => None,
            None if commands.get(head).is_some() => Some(head),
            Some(FactBinding::Ambiguous) if commands.get(head).is_some() => None,
            None => self.only_possible_import(head, at).or(Some(head)),
            Some(FactBinding::Ambiguous) => self.only_possible_import(head, at),
        }
    }

    fn only_possible_import(&self, head: &str, at: u32) -> Option<&str> {
        let facts = self.facts_for_spelling(head)?;
        let view = self.view(at);
        let latest = facts
            .iter()
            .filter(|fact| {
                let scope = self.scope_name(fact.scope);
                view.sees(fact.body, fact.from, fact.seq)
                    && (scope.is_none() || scope == view.namespace)
            })
            .max_by_key(|fact| (fact.body.is_some(), fact.from))?;
        let mut bindings = facts
            .iter()
            .map(|fact| fact.binding)
            .filter(|binding| !matches!(binding, FactBinding::Ambiguous | FactBinding::Vacated));
        let Some(first @ FactBinding::Spec(key)) = bindings.next() else {
            return None;
        };
        (latest.conditional && bindings.all(|binding| binding == first)).then(|| key.name())
    }

    /// The realm's [`BindingKnowledge`] for `head` at byte offset `at` —
    /// the document's facts composed over the environment — the one `exists`
    /// answer for head-identity consumers:
    ///
    /// - a proven import / alias / rename chain answers
    ///   [`BindingKnowledge::Must`] with its [`BindingTarget::Spec`];
    /// - a proven takeover (user `proc` shadow, unmodelled alias) answers
    ///   `Must` with a [`BindingTarget::Document`] — the command exists,
    ///   no catalogue semantics apply, so no hook ever specialises;
    /// - a proven deletion answers [`BindingKnowledge::Absent`];
    /// - with no document fact the environment answers: `Must(Spec)` when
    ///   `context` provides the name, [`BindingKnowledge::Absent`] under a
    ///   **closed world** (a guarantee iRules derives rather than assumes:
    ///   world policy applies over this answer, it does not replace it),
    ///   and [`BindingKnowledge::Unknown`] otherwise (an open world can
    ///   gain commands at load time).
    #[must_use]
    pub fn knowledge_at(
        &self,
        context: &ResolvedContext,
        commands: &CommandRegistry,
        head: &str,
        at: u32,
    ) -> BindingKnowledge {
        match self.fact_at(head, at) {
            Some(FactBinding::Spec(key)) => BindingKnowledge::Must(BindingTarget::Spec(key)),
            Some(FactBinding::TakenOver) => BindingKnowledge::Must(BindingTarget::document(head)),
            Some(FactBinding::Deleted) => BindingKnowledge::Absent,
            Some(FactBinding::Ambiguous) => BindingKnowledge::Unknown,
            None | Some(FactBinding::Vacated) => match context.resolve_spec(commands, head) {
                Some(spec) => BindingKnowledge::Must(BindingTarget::Spec(SpecKey::new(spec))),
                None => match context.environment.policy_defaults.closed_world {
                    tcl_dialect::model::WorldPolicy::Closed => BindingKnowledge::Absent,
                    _ => BindingKnowledge::Unknown,
                },
            },
        }
    }

    /// The effective identity of `head` when the call's byte offset is not
    /// available — a body the consumer re-lexed out of its own decoded text.
    ///
    /// Every fact the document states for certain about the spelling is
    /// considered at once, and so is that either of two commands may answer.  With none, the
    /// head keeps its own spelling; with facts that all name the same target,
    /// that target; otherwise [`RealmBinding::Rebound`], because the reader
    /// cannot tell which of two bindings is in force and the written spelling
    /// is precisely the answer that must not be assumed.
    #[must_use]
    pub fn resolve_unpositioned<'a>(&'a self, head: &'a str) -> RealmBinding<'a> {
        let Some(facts) = self.facts_for_spelling(head) else {
            return RealmBinding::Command(head);
        };
        let stated = |fact: &&RealmFact| {
            fact.body.is_none() && (!fact.conditional || fact.binding == FactBinding::Ambiguous)
        };
        let Some(first) = facts.iter().find(stated) else {
            return RealmBinding::Command(head);
        };
        // Facts naming different specs cannot be read without a position;
        // a takeover beside a deletion reads Rebound either way, so only
        // spec disagreement matters here.
        match first.binding {
            FactBinding::Spec(key)
                if facts
                    .iter()
                    .filter(stated)
                    .all(|f| matches!(f.binding, FactBinding::Spec(other) if other == key)) =>
            {
                RealmBinding::Command(key.name())
            }
            _ => RealmBinding::Rebound,
        }
    }

    /// `head` in both its forms, resolved at byte offset `at`.
    #[must_use]
    pub fn head_words<'a>(&'a self, head: &'a str, at: u32) -> HeadWords<'a> {
        if self.facts.is_empty() {
            return HeadWords::plain(head);
        }
        HeadWords {
            written: head,
            resolved: self.resolve(head, at).spec_name(),
        }
    }

    /// `head` in both its forms, resolved without a position — see
    /// [`Self::resolve_unpositioned`].
    #[must_use]
    pub fn head_words_unpositioned<'a>(&'a self, head: &'a str) -> HeadWords<'a> {
        if self.facts.is_empty() {
            return HeadWords::plain(head);
        }
        HeadWords {
            written: head,
            resolved: self.resolve_unpositioned(head).spec_name(),
        }
    }

    /// Whether an *earlier* fact already gives `head` a registry identity at
    /// offset `at` — used to notice that a `proc` takes back a name a previous
    /// `rename` / alias had bound to a built-in.
    fn resolves_to_a_command(&self, head: &str, at: u32) -> bool {
        matches!(self.resolve(head, at), RealmBinding::Command(name) if name != head)
    }

    /// Record a bare name in both its lexical table and its rooted spelling.
    fn record(&mut self, head: &str, binding: FactBinding, from: u32) {
        let scope = self
            .scope_index_at(from)
            .filter(|&index| self.scope_name(Some(index)) != Some("::"));
        let namespace = self.scope_name(scope).unwrap_or("::");
        let qualified = tcl_syntax::naming::qualify(namespace, head);
        // Removing a namespace's own command uncovers the global one.
        let uncovers = scope.is_some()
            && binding == FactBinding::Deleted
            && self
                .facts
                .get(head)
                .and_then(|facts| self.latest_fact(facts, Some(namespace), self.view(from)))
                .is_some_and(|local| {
                    matches!(local, FactBinding::Spec(_) | FactBinding::TakenOver)
                });
        let local = if uncovers {
            FactBinding::Vacated
        } else {
            binding
        };
        self.record_in_scope(head, local, from, scope);
        if scope.is_some() {
            let relative = qualified.strip_prefix("::").unwrap_or(&qualified);
            self.record_in_scope(relative, binding, from, None);
        }
        self.record_in_scope(&qualified, binding, from, None);
    }

    fn record_in_scope(&mut self, head: &str, binding: FactBinding, from: u32, scope: Option<u32>) {
        if head.is_empty() {
            return;
        }
        if self.doubting && !self.doubts.contains(head) {
            self.doubts.insert(head.to_owned());
        }
        let binding = if self.doubts.contains(head) {
            FactBinding::Ambiguous
        } else {
            binding
        };
        let document = [(None, from)];
        let (written, conditional) = match &mut self.cursor {
            Some(cursor) => (cursor.writes(head, scope, from), cursor.is_conditional()),
            None => (document.to_vec(), false),
        };
        for (body, from) in written {
            self.facts
                .entry(head.to_owned())
                .or_default()
                .push(RealmFact {
                    from,
                    binding,
                    scope,
                    body,
                    seq: self.stated,
                    conditional,
                });
        }
        self.stated += 1;
    }

    /// Record a target in the command table selected by its qualifiers.
    fn record_both_spellings(
        &mut self,
        namespace_indices: &FxHashMap<String, u32>,
        name: &str,
        binding: FactBinding,
        from: u32,
    ) {
        if tcl_syntax::naming::is_qualified(name.as_bytes()) {
            let enclosing = self.namespace_at(from).unwrap_or("::");
            let qualified = tcl_syntax::naming::qualify(enclosing, name);
            self.record_qualified_slot(namespace_indices, &qualified, binding, from);
        } else {
            self.record(name, binding, from);
        }
    }

    /// An explicit target names its own command table. Vacating that table's
    /// local spelling still allows a bare call to consult the global table.
    fn record_qualified_slot(
        &mut self,
        namespace_indices: &FxHashMap<String, u32>,
        qualified: &str,
        binding: FactBinding,
        from: u32,
    ) {
        let (namespace, tail) = tcl_syntax::naming::key_holder_and_tail(qualified);
        if namespace != "::"
            && let Some(&scope) = namespace_indices.get(namespace)
        {
            let local = if binding == FactBinding::Deleted {
                FactBinding::Vacated
            } else {
                binding
            };
            self.record_in_scope(tail, local, from, Some(scope));
        }
        self.record_in_scope(
            qualified.strip_prefix("::").unwrap_or(qualified),
            binding,
            from,
            None,
        );
        self.record_in_scope(qualified, binding, from, None);
    }

    /// The command table of namespace `name` (fully qualified), which a body
    /// the scan is about to descend into evaluates in.
    fn open_namespace(
        &mut self,
        namespace_indices: &mut FxHashMap<String, u32>,
        name: &str,
    ) -> Option<u32> {
        let mut holder = name;
        while !namespace_indices.contains_key(holder) {
            let index = u32::try_from(self.namespace_names.len()).ok()?;
            namespace_indices.insert(holder.to_owned(), index);
            self.namespace_names.push(holder.to_owned());
            let (parent, _) = tcl_syntax::naming::key_holder_and_tail(holder);
            if parent == "::" || parent == holder {
                break;
            }
            holder = parent;
        }
        namespace_indices.get(name).copied()
    }
}

impl tcl_registry::events::CommandHeadResolver for CommandBindingRealm {
    fn resolve<'a>(&'a self, written: &str, offset: u32) -> Cow<'a, str> {
        match self.binding_at(written, offset) {
            RealmBindingFact::Unchanged => Cow::Owned(written.to_owned()),
            RealmBindingFact::Command(name) => Cow::Borrowed(name),
            RealmBindingFact::Rebound => Cow::Borrowed(""),
        }
    }
}

/// How a command word spells its head, before any binding is consulted.
///
/// The one syntactic answer every head classifier starts from: the statement
/// walk, the embedded-script walk and the unseen-effects policy all read it
/// here rather than testing a word's shape themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadSpelling<'a> {
    /// A literal head, as written (`expr`, `::ns::cmd`).
    Literal(&'a str),
    /// A substituted head that ends in a literal `::name` (`${ns}::setdef`):
    /// it names only a command whose last component is `name`, in a
    /// namespace chosen at run time.
    QualifiedTail(&'a str),
    /// A head whose value is computed (`$cmd`, `[pick]`, `{*}$prefix`): it
    /// may name any command, `rename` included.
    Computed,
}

impl<'a> HeadSpelling<'a> {
    /// The spelling of a statement's command word. A head with a literal
    /// tail is [`Self::QualifiedTail`] unless the command of that tail,
    /// called with the statement's arguments, may change a command binding:
    /// `${ns}::rename ::expr ::realexpr` is `::rename` where `ns` is empty,
    /// so it is [`Self::Computed`]. A synthetic statement or one without
    /// tokens spells its head literally; a statement that is not a call
    /// was lowered from a literal head and names none here.
    #[must_use]
    pub fn of_statement(stmt: &'a crate::ir::Statement, registry: &CommandRegistry) -> Self {
        use crate::ir::Statement;
        let (Statement::Call {
            command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            args,
            tokens,
            ..
        }) = stmt
        else {
            return Self::Literal("");
        };
        let Some(tokens) = tokens.as_ref().filter(|tokens| tokens.synthetic.is_none()) else {
            return Self::Literal(command);
        };
        let Some(head) = tokens.words().first() else {
            return Self::Literal(command);
        };
        if let Some(literal) = crate::registry_invocation::literal_head(head) {
            return Self::Literal(literal);
        }
        match literal_command_tail(head) {
            Some(tail)
                if !crate::alias::command_table_transitions(
                    registry,
                    &format!("::{tail}"),
                    args,
                )
                .touches_command_bindings() =>
            {
                Self::QualifiedTail(tail)
            }
            _ => Self::Computed,
        }
    }

    /// The spelling of a head known only by its source text: a `$` or `[`
    /// anywhere in it makes it [`Self::Computed`], otherwise it is
    /// [`Self::Literal`].
    #[must_use]
    pub fn of_text(text: &'a str) -> Self {
        if text.contains(['$', '[']) {
            Self::Computed
        } else {
            Self::Literal(text)
        }
    }

    /// The spelling of a recovered command's head word (one a substitution
    /// runs). The word carries no parts, so a substituted head is
    /// [`Self::Computed`] even where it ends in a literal `::name`, and a
    /// command with no words names none.
    pub(crate) fn of_command_word(word: Option<&'a crate::ir_helpers::CommandWord>) -> Self {
        word.and_then(crate::ir_helpers::CommandWord::literal)
            .map_or(Self::Computed, Self::Literal)
    }

    /// Whether the head may name any command at all.
    #[must_use]
    pub const fn is_computed(self) -> bool {
        matches!(self, Self::Computed)
    }
}

/// The `name` a word ending in a literal `::name` names.
fn literal_command_tail(word: &crate::ir::WordExpr) -> Option<&str> {
    let crate::ir::WordExpr::Template { parts, .. } = word else {
        return None;
    };
    let Some(crate::ir::WordPart::Text { text, .. }) = parts.last() else {
        return None;
    };
    let tail = tcl_syntax::naming::written_command_tail(text.as_bytes());
    (tcl_syntax::naming::is_qualified(text.as_bytes())
        && !tail.is_empty()
        && !tail.contains(&b'\\'))
    .then(|| std::str::from_utf8(tail).ok())
    .flatten()
}

/// Who a command head is at one execution point: the one verdict every
/// driver reads ([`crate::command_binding::ModuleCommandBindings::resolve_head`]).
///
/// Each variant has a single answer to the two questions consumers ask:
/// [`Self::trusted`] (may a fold apply the registry builtin's semantics?)
/// and [`Self::is_unseen`] (may the call run code nobody can see?).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HeadVerdict {
    /// The registry builtin `key`, unperturbed.
    Builtin(String),
    /// The command `key` that implements a builtin ensemble's subcommand
    /// (`::tcl::string::length` for `string length`), unperturbed.
    EnsembleImplementation {
        /// The canonical implementation command.
        key: String,
        /// The canonical top-level ensemble (`::string`, `::binary`).
        ensemble: String,
        /// The implementation command's last component (`length`).
        tail: String,
    },
    /// Exactly one procedure of the module, whose body is retained.
    UserProc(String),
    /// A command the document declares for itself (`# tcl-lsp: stub`): its
    /// effects are stated, its semantics are the document's, not the
    /// registry's.
    Stubbed(String),
    /// The binding of `key` may have been moved, replaced or aliased.
    /// `resolvable` says whether every implementation it may reach can be
    /// named.
    Rebound {
        /// The canonical name looked up.
        key: String,
        /// Every possible target is nameable.
        resolvable: bool,
    },
    /// A literal head whose implementation cannot be named: it resolves in a
    /// namespace chosen at run time, or no command of the module or the
    /// registry binds it, so the unresolved-command handler runs.
    Unknown,
    /// A computed head ([`HeadSpelling::Computed`]): it may be any command.
    Computed,
}

impl HeadVerdict {
    /// Whether a fold may apply the registry builtin's semantics to a call
    /// through this head.
    #[must_use]
    pub const fn trusted(&self) -> bool {
        matches!(self, Self::Builtin(_) | Self::EnsembleImplementation { .. })
    }

    /// Whether a call through this head may run code nobody can see: a
    /// computed head, an unknown one, or a rebinding whose target cannot be
    /// named.
    #[must_use]
    pub const fn is_unseen(&self) -> bool {
        matches!(
            self,
            Self::Computed
                | Self::Unknown
                | Self::Rebound {
                    resolvable: false,
                    ..
                }
        )
    }

    /// The canonical name the head was resolved as, when one is known.
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::Builtin(key)
            | Self::UserProc(key)
            | Self::Stubbed(key)
            | Self::EnsembleImplementation { key, .. }
            | Self::Rebound { key, .. } => Some(key),
            Self::Unknown | Self::Computed => None,
        }
    }
}

/// Whether `word` is a name this scan may treat as a static command spelling.
fn is_static_name(word: &str) -> bool {
    !word.is_empty() && !is_dynamic_word(word) && !word.contains(char::is_whitespace)
}

/// Scan `source` for the top-level statements that move a command binding and
/// build the document's [`CommandBindingRealm`].
///
/// Which commands mutate the command table is registry data
/// ([`CommandTableEffect`]) and the argument shapes come from the compiler's
/// own detectors ([`detect_interp_alias`] / [`detect_rename`]) — the same ones
/// the IR-lowering pipeline uses — so no command name is spelled here.
#[must_use]
pub fn document_realm_bindings(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> CommandBindingRealm {
    document_realm_bindings_with_config(
        source,
        tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar),
        registry,
    )
}

/// [`document_realm_bindings`] with an explicit lexer configuration, for a
/// consumer that already holds one (the formatter and the param-trait scan
/// carry a [`tcl_lexer::LexerConfig`] rather than a dialect string).
#[must_use]
pub fn document_realm_bindings_with_config(
    source: &str,
    config: tcl_lexer::LexerConfig,
    registry: &CommandRegistry,
) -> CommandBindingRealm {
    // One top-level segmentation feeds the ordered walk; it re-segments only
    // the `namespace eval` bodies it descends into.
    let segments = segment_commands_with_offset_and_config(source, 0, config);
    document_realm_bindings_from_segments(source, &segments, config, registry, Reading::Reports)
}

/// [`document_realm_bindings`] for a consumer that rewrites the source: a name
/// that another command may have at some run counts as rebound (#3794).
#[must_use]
pub fn document_realm_bindings_for_rewrites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> CommandBindingRealm {
    let config = tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar);
    let segments = segment_commands_with_offset_and_config(source, 0, config);
    document_realm_bindings_from_segments(source, &segments, config, registry, Reading::Rewrites)
}

pub(crate) fn document_realm_bindings_from_segments(
    source: &str,
    segments: &[crate::segmenter::SegmentedCommand],
    config: tcl_lexer::LexerConfig,
    registry: &CommandRegistry,
    reading: Reading,
) -> CommandBindingRealm {
    Scan::document(source, segments, config, registry, reading)
}

/// Whether `namespace` is `root` or lies below it, both qualified.
#[must_use]
pub fn namespace_tree_contains(root: &str, namespace: &str) -> bool {
    namespace == root
        || namespace
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with("::"))
}

/// The fully-qualified name of the namespace `word` names inside `enclosing`
/// (a rooted, constructed key), or `None` for an empty word: the one
/// namespace-qualification rule for the realm scan and the binding lattice.
///
/// An absolute word names itself; a relative one hangs off the enclosing
/// namespace, which is how C Tcl reads it (`namespace eval a {namespace eval b
/// {namespace current}}` answers `::a::b` on tclsh 8.6.18 / 9.0.4). The word's
/// colon runs collapse as Tcl's do: `a::::b` is `::a::b`, `b:::` and `b::`
/// are `::b`, while a lone trailing colon is part of the name (`a:` is `::a:`)
/// on tclsh 8.4.20 to 9.1.0.
pub(crate) fn qualify_namespace(enclosing: &str, word: &str) -> Option<String> {
    if word.is_empty() {
        return None;
    }
    let canonical = tcl_syntax::naming::normalise_qualified_name(word);
    if word.starts_with("::") {
        Some(canonical)
    } else {
        Some(tcl_syntax::naming::qualify(
            enclosing,
            canonical.strip_prefix("::").unwrap_or(&canonical),
        ))
    }
}

/// Record one registry-stated command-binding transition as a realm fact.
///
/// The argument layout, the dynamic-operand rule, and the alias shape check
/// all live in the registry's stock resolvers now (ledger C8): this reads
/// facts, it does not decode words.
fn record_binding_transition(
    map: &mut CommandBindingRealm,
    namespace_indices: &FxHashMap<String, u32>,
    namespace: &str,
    transition: &CommandBindingTransition,
    at: u32,
    registry: &CommandRegistry,
    takes_the_name: bool,
) {
    match transition {
        CommandBindingTransition::Define { name, .. } => {
            if takes_the_name {
                record_proc(map, namespace_indices, namespace, name, at, registry);
            }
        }
        CommandBindingTransition::Move { from, to } => {
            record_move(map, namespace_indices, from, to, at, registry);
        }
        CommandBindingTransition::Delete { interpreter, name } => {
            // `rename OLD {}` carries no interpreter; `interp alias {} NAME
            // {}` carries the source path, and only a deletion in *this*
            // interpreter changes what the document's later names mean.
            if interpreter.as_ref().is_none_or(is_current_interpreter)
                && let Some(name) = static_subject(name)
            {
                if interpreter.is_some() {
                    let alias = tcl_syntax::naming::qualify(alias_namespace(namespace, name), name);
                    map.record_qualified_slot(namespace_indices, &alias, FactBinding::Deleted, at);
                } else {
                    map.record_both_spellings(namespace_indices, name, FactBinding::Deleted, at);
                }
            }
        }
        CommandBindingTransition::Alias {
            source_interpreter,
            alias,
            target_interpreter,
            target,
            arguments,
        } => record_alias(
            map,
            namespace_indices,
            namespace,
            AliasFact {
                source_interpreter,
                alias,
                target_interpreter,
                target,
                arguments,
            },
            at,
            registry,
        ),
        CommandBindingTransition::Unknown { operands } => {
            // A `rename` whose *source* is dynamic states nothing at all —
            // neither half of the move can be named. One whose source is
            // known still vacates that name.
            if let Some(from) = operands.first().and_then(static_subject) {
                map.record_both_spellings(namespace_indices, from, FactBinding::Deleted, at);
            }
        }
    }
}

/// Tcl installs an unqualified interpreter alias in the global command table.
/// A relative qualified name is resolved from the creating frame.
pub(crate) fn alias_namespace<'ns>(namespace: &'ns str, name: &str) -> &'ns str {
    if tcl_syntax::naming::is_qualified(name.as_bytes()) {
        namespace
    } else {
        "::"
    }
}

/// The literal value of `subject`, when it is a name this scan may treat as
/// a static command spelling.
fn static_subject(subject: &TransitionSubject) -> Option<&str> {
    subject.literal().filter(|name| is_static_name(name))
}

/// One `interp alias` fact's operands, bundled so [`record_alias`] stays at
/// or under the argument limit.
#[derive(Clone, Copy)]
struct AliasFact<'a> {
    source_interpreter: &'a TransitionSubject,
    alias: &'a TransitionSubject,
    target_interpreter: &'a TransitionSubject,
    target: &'a TransitionSubject,
    arguments: &'a [TransitionSubject],
}

/// Whether this top-level segmented `proc` can actually create an iRules
/// procedure declaration.  iRules keeps Tcl's `proc` spelling but restricts
/// it to the shared declaration surface; a malformed or unterminated body is
/// not executable and therefore must not poison command-head identity for the
/// rest of the document.  Other profiles keep ordinary Tcl's name-only
/// identity semantics.
fn valid_irules_procedure_declaration(
    source: &str,
    seg: &crate::segmenter::SegmentedCommand,
    registry: &CommandRegistry,
) -> bool {
    if !registry
        .profile()
        .is_some_and(tcl_dialect::DialectProfile::is_irules)
    {
        return true;
    }
    let args: Vec<&str> = seg.args().iter().map(String::as_str).collect();
    let Some(closed) = tcl_registry::events::closed_braced_argument_words(
        source,
        seg.arg_tokens(),
        seg.arg_single_token(),
    ) else {
        return false;
    };
    let Some(arguments) = tcl_registry::events::IrulesDeclarationArguments::new(
        &args,
        seg.arg_tokens(),
        seg.arg_single_token(),
        &closed,
    ) else {
        return false;
    };
    matches!(
        registry.irules_top_level_declaration_shape(seg.name(), arguments),
        Some(tcl_registry::events::IrulesTopLevelDeclaration::Procedure { .. })
    )
}

/// The spec this profile's command table actually exposes for `name`, or
/// `None` when the profile disables it.
///
/// `CommandRegistry::get` is deliberately dialect-agnostic for diagnostics
/// such as W002. Realm facts instead model an executed statement, so an
/// unavailable Tcl command (notably iRules' disabled `interp`, `rename`, and
/// `namespace`) must produce no fact.
fn available_spec(registry: &CommandRegistry, name: &str) -> Option<&'static CommandSpec> {
    if let Some(context) = source_binding_context(registry) {
        return context.resolve_spec(registry, name);
    }
    registry.own_surface_query().map_or_else(
        || registry.get(name),
        |query| registry.get_for_surface(name, Some(query)),
    )
}

/// [`available_spec`] as a boolean, for the callers that only gate.
fn command_is_available(registry: &CommandRegistry, name: &str) -> bool {
    available_spec(registry, name).is_some()
}

/// `rename OLD NEW` — `NEW` inherits `OLD`'s identity and `OLD` stops
/// existing.  (`rename OLD {}` reaches the realm as a `Delete` fact
/// instead, so this arm only ever sees a genuine move.)
fn record_move(
    map: &mut CommandBindingRealm,
    namespace_indices: &FxHashMap<String, u32>,
    from: &TransitionSubject,
    to: &TransitionSubject,
    at: u32,
    registry: &CommandRegistry,
) {
    // A dynamic source means neither half of the move can be stated.
    let Some(old) = static_subject(from) else {
        return;
    };
    if let Some(new) = static_subject(to) {
        // Only a source the registry models — directly or through an earlier
        // fact — is worth aliasing; renaming an ordinary user proc leaves `NEW`
        // an ordinary unknown name, which is already what an absent fact
        // produces.  A *provably rebound* source is stated, though: it moves
        // something the registry does not model onto `NEW`, and `NEW` must not
        // then be read under the built-in's grammar.
        match inherited_spec(map, old, at, registry) {
            Some(key) => {
                map.record_both_spellings(namespace_indices, new, FactBinding::Spec(key), at);
            }
            None if map.resolve(old, at).is_rebound() => {
                map.record_both_spellings(namespace_indices, new, FactBinding::TakenOver, at);
            }
            None => {}
        }
    }
    // Either way the old name is gone from this point on.
    map.record_both_spellings(namespace_indices, old, FactBinding::Deleted, at);
}

/// The registry name `source` names at offset `at`, folding in any earlier
/// fact so a **chain** of bindings composes.
///
/// Reading `source` through the map rather than straight off the registry is
/// what makes `interp alias {} a {} format; rename a b` leave `b` naming
/// `format` — the behaviour C Tcl has (tclsh 8.6.16 and 9.0.4, byte-identical:
/// `b %08x 42` answers `0000002a` while `info commands a` answers empty).  The
/// same read is what stops a chain inheriting a *broken* binding:
/// `proc format {…} {…}; rename format myfmt` moves the **user proc**, so
/// `myfmt` must not pick up the built-in's grammar.
///
/// `None` means "names nothing the registry models" — either a provably
/// taken-over spelling or an ordinary unknown name.  The two callers differ in
/// what they do with that, so the distinction stays at the call site.
fn inherited_spec(
    map: &CommandBindingRealm,
    source: &str,
    at: u32,
    registry: &CommandRegistry,
) -> Option<SpecKey> {
    match map.fact_at(source, at) {
        Some(FactBinding::Spec(key)) => Some(key),
        Some(FactBinding::TakenOver | FactBinding::Deleted | FactBinding::Ambiguous) => None,
        None | Some(FactBinding::Vacated) => available_spec(registry, source).map(SpecKey::new),
    }
}

/// `interp alias {} NEW {} TARGET ?arg…?`.  (The deletion form reaches the
/// realm as a `Delete` fact instead.)
fn record_alias(
    map: &mut CommandBindingRealm,
    namespace_indices: &FxHashMap<String, u32>,
    namespace: &str,
    fact: AliasFact<'_>,
    at: u32,
    registry: &CommandRegistry,
) {
    if !is_current_interpreter(fact.source_interpreter) {
        // A foreign `srcPath` binds a name in a child interpreter; nothing
        // changes here.  A dynamic path cannot be stated either.
        return;
    }
    let Some(alias) = static_subject(fact.alias) else {
        return;
    };
    let alias = tcl_syntax::naming::qualify(alias_namespace(namespace, alias), alias);
    if !is_current_interpreter(fact.target_interpreter) {
        // A foreign *target* path is the one shape worth marking rebound —
        // the alias exists here but runs elsewhere.
        map.record_qualified_slot(namespace_indices, &alias, FactBinding::TakenOver, at);
        return;
    }
    // A dynamic target (`interp alias {} myEval {} $target`) names nothing
    // statically: recording the alias would map `myEval` onto a
    // never-registered name, so abstain rather than state half a fact.
    let Some(target) = fact.target.literal() else {
        return;
    };
    // Pre-bound arguments shift every index, so the target's layout cannot be
    // reused; a target that names nothing the registry models has no layout to
    // reuse either.  Both cases still *take over* the name — C Tcl lets an
    // alias shadow an existing command outright (tclsh 8.6.16 / 9.0.4:
    // `proc myproc …; interp alias {} lindex {} myproc` makes `lindex {a b c}
    // 1` answer `MINE`) — so the name is marked rebound rather than left alone.
    // The target is read through the map, so a chain of bindings composes.
    let effective = fact
        .arguments
        .is_empty()
        .then(|| inherited_spec(map, target, at, registry))
        .flatten();
    map.record_qualified_slot(
        namespace_indices,
        &alias,
        effective.map_or(FactBinding::TakenOver, FactBinding::Spec),
        at,
    );
}

/// `proc NAME …` at top level — a user proc that shadows a registry built-in
/// takes the name over (tclsh 9.0.4: after `proc format {args} {return USER}`,
/// `format x` is `USER`).
///
/// Only a name that *would otherwise* resolve to a registry command is
/// recorded — either directly, or through an earlier fact (a `proc origfmt`
/// after `rename format origfmt` takes the moved built-in's name back, a
/// `proc test` after `rename test {}` the deleted one).  Every other `proc` leaves the head an ordinary unknown name, which is already what
/// an absent fact produces.
fn record_proc(
    map: &mut CommandBindingRealm,
    namespace_indices: &FxHashMap<String, u32>,
    enclosing: &str,
    name: &TransitionSubject,
    at: u32,
    registry: &CommandRegistry,
) {
    let Some(name) = static_subject(name) else {
        return;
    };
    if !tcl_syntax::naming::is_qualified(name.as_bytes()) {
        if command_is_available(registry, name)
            || map.resolves_to_a_command(name, at)
            || map.fact_at(name, at) == Some(FactBinding::Deleted)
        {
            map.record(name, FactBinding::TakenOver, at);
            return;
        }
        if enclosing == "::" {
            return;
        }
    }
    let qualified = tcl_syntax::naming::qualify(enclosing, name);
    let (namespace, _) = tcl_syntax::naming::key_holder_and_tail(&qualified);
    let catalogue_slot = registry
        .get(qualified.strip_prefix("::").unwrap_or(&qualified))
        .is_some();
    let shadows_fallback = namespace_indices.contains_key(namespace)
        && namespace != "::"
        && shadows_catalogue_fallback(registry, namespace, &qualified);
    if catalogue_slot || shadows_fallback || map.resolves_to_a_command(&qualified, at) {
        map.record_qualified_slot(namespace_indices, &qualified, FactBinding::TakenOver, at);
    }
}

/// A relative command can fall through to a global spelling composed of any
/// suffix after its invoking namespace, for example `tcl::tm::path` in `::n`.
fn shadows_catalogue_fallback(
    registry: &CommandRegistry,
    namespace: &str,
    qualified: &str,
) -> bool {
    std::iter::successors(Some(namespace), |holder| {
        let (parent, _) = tcl_syntax::naming::key_holder_and_tail(holder);
        (parent != "::").then_some(parent)
    })
    .any(|holder| registry.get(&qualified[holder.len() + 2..]).is_some())
}

/// The `namespace import` / `namespace forget` evidence one realm scan keeps
/// while it walks. None of it is published: only the facts it records are.
#[derive(Default)]
struct ImportScan {
    /// Exported registry commands by canonical source namespace, built on
    /// the first wildcard import and reused by every later one.
    exports: Option<FxHashMap<String, Vec<(String, SpecKey)>>>,
    /// Canonical namespace command tables known to this scan.
    namespace_indices: FxHashMap<String, u32>,
    /// What a statement changes, shared with the paths that branch off.
    state: Rc<ImportState>,
}

/// The part of [`ImportScan`] a statement changes.
#[derive(Clone, Default)]
struct ImportState {
    /// `(destination, tail)` → `(namespace, tail)` of the command each import
    /// in force runs, the origin evidence `namespace forget`, re-imports and
    /// `namespace delete` need. A rename of that command moves its origin.
    imported: FxHashMap<(String, String), (String, String)>,
    /// `(namespace, tail)` of every command the document defines itself.
    defined: FxHashSet<(String, String)>,
    /// The export patterns of each namespace that ran `namespace export`,
    /// `None` once a pattern this scan cannot read was added.
    export_patterns: FxHashMap<String, Option<Vec<String>>>,
}

/// What an import installs in the importing table.
enum ImportedCommand {
    /// An exported registry command.
    Registry(SpecKey),
    /// A command the document defines in the source namespace.
    Document,
}

impl ImportScan {
    fn state_mut(&mut self) -> &mut ImportState {
        Rc::make_mut(&mut self.state)
    }

    /// Keep the import bookkeeping in step with a command-table change
    /// written in `namespace`: a definition, alias or rename target occupies
    /// its slot and replaces any import there; a rename source or deletion
    /// frees it, so a later unforced import no longer collides and a later
    /// forget no longer names it. A rename moves the origin of every import
    /// of the command, and a deletion deletes those imports too.
    fn rebind(
        &mut self,
        map: &mut CommandBindingRealm,
        namespace: &str,
        transition: &CommandBindingTransition,
        takes_the_name: bool,
        at: u32,
    ) {
        match transition {
            CommandBindingTransition::Define { name, .. } if takes_the_name => {
                self.occupy(namespace, name);
            }
            CommandBindingTransition::Define { .. } => {}
            CommandBindingTransition::Move { from, to } => {
                self.retarget(namespace, from, to);
                let slot =
                    |name| static_subject(name).and_then(|name| command_slot(namespace, name));
                let moved_import =
                    slot(from).and_then(|key| self.state.imported.get(&key).cloned());
                self.vacate(namespace, from);
                self.occupy(namespace, to);
                // A renamed import is still an import of its origin.
                if let (Some(origin), Some(key)) = (moved_import, slot(to)) {
                    self.state_mut().defined.remove(&key);
                    self.state_mut().imported.insert(key, origin);
                }
            }
            CommandBindingTransition::Delete { interpreter, name } => {
                if interpreter.as_ref().is_none_or(is_current_interpreter)
                    && let Some(written) = static_subject(name)
                {
                    let destination = if interpreter.is_some() {
                        alias_namespace(namespace, written)
                    } else {
                        namespace
                    };
                    self.delete_imports_of(map, destination, name, at);
                    self.vacate(destination, name);
                }
            }
            CommandBindingTransition::Alias {
                source_interpreter,
                alias,
                ..
            } => {
                if is_current_interpreter(source_interpreter)
                    && let Some(written) = static_subject(alias)
                {
                    self.occupy(alias_namespace(namespace, written), alias);
                }
            }
            CommandBindingTransition::Unknown { operands } => {
                if let Some(from) = operands.first() {
                    self.vacate(namespace, from);
                }
            }
        }
    }

    /// A command now exists at `name`, replacing any import there.
    fn occupy(&mut self, namespace: &str, name: &TransitionSubject) {
        let Some(key) = static_subject(name).and_then(|name| command_slot(namespace, name)) else {
            return;
        };
        self.state_mut().imported.remove(&key);
        self.state_mut().defined.insert(key);
    }

    /// The command at `from` now lives at `to`: imports of it run it there.
    fn retarget(&mut self, namespace: &str, from: &TransitionSubject, to: &TransitionSubject) {
        let slot = |name| static_subject(name).and_then(|name| command_slot(namespace, name));
        let (Some(from), Some(to)) = (slot(from), slot(to)) else {
            return;
        };
        for origin in self.state_mut().imported.values_mut() {
            if *origin == from {
                origin.clone_from(&to);
            }
        }
    }

    /// A command rebound in place by a `proc` or an alias keeps every import
    /// of it, and each import now runs the new command: it takes the identity
    /// just recorded for its origin. A forced import that replaces a command
    /// does the same ([`Self::import`]).
    fn refresh_imports_of(
        &self,
        map: &mut CommandBindingRealm,
        namespace: &str,
        transition: &CommandBindingTransition,
        takes_the_name: bool,
        at: u32,
    ) {
        let origin = match transition {
            CommandBindingTransition::Define { name, .. } if takes_the_name => {
                static_subject(name).and_then(|name| command_slot(namespace, name))
            }
            CommandBindingTransition::Alias {
                source_interpreter,
                alias,
                ..
            } if is_current_interpreter(source_interpreter) => static_subject(alias)
                .and_then(|written| command_slot(alias_namespace(namespace, written), written)),
            _ => None,
        };
        if let Some(origin) = origin {
            self.refresh_dependents(map, &origin, at);
        }
    }

    /// Every import of `origin` takes the identity just recorded for it.
    fn refresh_dependents(
        &self,
        map: &mut CommandBindingRealm,
        origin: &(String, String),
        at: u32,
    ) {
        let dependents = self.importers_of(std::iter::once(origin.clone()));
        if dependents.is_empty() {
            return;
        }
        let binding = match map.fact_at(&tcl_syntax::naming::qualify(&origin.0, &origin.1), at) {
            Some(binding @ FactBinding::Spec(_)) => binding,
            _ => FactBinding::TakenOver,
        };
        for (into, tail) in dependents {
            map.record_qualified_slot(
                &self.namespace_indices,
                &tcl_syntax::naming::qualify(&into, &tail),
                binding,
                at,
            );
        }
    }

    /// Every import that runs one of `origins`, directly or through an import
    /// of an import (a forced import replacing an imported command keeps the
    /// command's own importers), sorted.
    fn importers_of(
        &self,
        origins: impl IntoIterator<Item = (String, String)>,
    ) -> Vec<(String, String)> {
        let mut reached: FxHashSet<(String, String)> = origins.into_iter().collect();
        let mut found: Vec<(String, String)> = Vec::new();
        loop {
            let next: Vec<(String, String)> = self
                .state
                .imported
                .iter()
                .filter(|(key, from)| reached.contains(*from) && !reached.contains(*key))
                .map(|(key, _)| key.clone())
                .collect();
            if next.is_empty() {
                break;
            }
            for key in next {
                if reached.insert(key.clone()) {
                    found.push(key);
                }
            }
        }
        found.sort();
        found
    }

    /// The command at `name` is deleted, and with it every import of it.
    fn delete_imports_of(
        &mut self,
        map: &mut CommandBindingRealm,
        namespace: &str,
        name: &TransitionSubject,
        at: u32,
    ) {
        let Some(origin) = static_subject(name).and_then(|name| command_slot(namespace, name))
        else {
            return;
        };
        let gone = self.importers_of(std::iter::once(origin));
        for (into, tail) in gone {
            self.state_mut()
                .imported
                .remove(&(into.clone(), tail.clone()));
            map.record_qualified_slot(
                &self.namespace_indices,
                &tcl_syntax::naming::qualify(&into, &tail),
                FactBinding::Deleted,
                at,
            );
        }
    }

    /// No command remains at `name`.
    fn vacate(&mut self, namespace: &str, name: &TransitionSubject) {
        let Some(key) = static_subject(name).and_then(|name| command_slot(namespace, name)) else {
            return;
        };
        self.state_mut().imported.remove(&key);
        self.state_mut().defined.remove(&key);
    }

    /// Apply a literal `namespace import ?-force? PATTERN…` into `destination`.
    ///
    /// Tcl stops at the first pattern that would replace an existing command
    /// without `-force` (`can't import command "test": already exists`) and
    /// imports a pattern's commands in hash order, so such a pattern and the
    /// ones after it state nothing. A pattern this scan cannot read states
    /// nothing either. At document level a name the dialect already provides
    /// keeps its built-in identity against a registry import, and stops an
    /// unforced import of a document command. An imported document command
    /// keeps the identity its source has: a proven registry command, or a
    /// takeover of the name it lands on.
    fn import(
        &mut self,
        map: &mut CommandBindingRealm,
        registry: &CommandRegistry,
        destination: &str,
        patterns: &[TransitionSubject],
        force: bool,
        at: u32,
    ) {
        for pattern in patterns {
            let Some((source, tail_pattern)) =
                static_subject(pattern).and_then(|pattern| import_source(destination, pattern))
            else {
                return;
            };
            if source == destination {
                return;
            }
            let candidates = self.importable(registry, &source, tail_pattern);
            let collides = |(tail, command): &(String, ImportedCommand)| {
                let key = (destination.to_owned(), tail.clone());
                self.state.defined.contains(&key)
                    || self
                        .state
                        .imported
                        .get(&key)
                        .is_some_and(|origin| origin.0 != source || origin.1 != *tail)
                    || (matches!(command, ImportedCommand::Document)
                        && provides_command(registry, destination, tail))
            };
            if !force && candidates.iter().any(collides) {
                return;
            }
            for (tail, command) in candidates {
                let binding = match command {
                    ImportedCommand::Registry(_)
                        if destination == "::" && command_is_available(registry, &tail) =>
                    {
                        continue;
                    }
                    // A loaded file imports the command globally, so the name
                    // runs it with this import and without it.
                    ImportedCommand::Registry(key)
                        if registry.is_loaded_import(&tail, key.name())
                            && map.fact_at(&tail, at).is_none() =>
                    {
                        continue;
                    }
                    ImportedCommand::Registry(key) => Some(FactBinding::Spec(key)),
                    ImportedCommand::Document => {
                        let qualified = tcl_syntax::naming::qualify(&source, &tail);
                        match map.fact_at(&qualified, at) {
                            Some(
                                binding @ (FactBinding::Spec(_)
                                | FactBinding::TakenOver
                                | FactBinding::Ambiguous),
                            ) => Some(binding),
                            _ => (command_is_available(registry, &tail)
                                || map.resolves_to_a_command(&tail, at))
                            .then_some(FactBinding::TakenOver),
                        }
                    }
                };
                if let Some(binding) = binding {
                    map.record(&tail, binding, at);
                }
                let slot = (destination.to_owned(), tail.clone());
                self.state_mut().defined.remove(&slot);
                self.state_mut()
                    .imported
                    .insert(slot.clone(), (source.clone(), tail));
                // A forced import replaces the command in place, so the
                // imports of the command it replaced now run the import.
                if force {
                    self.refresh_dependents(map, &slot, at);
                }
            }
        }
    }

    /// Apply `namespace forget PATTERN…` in `destination`: each import it
    /// names stops binding there. A pattern this scan cannot read may name
    /// any import, so every import into `destination` is vacated.
    fn forget(
        &mut self,
        map: &mut CommandBindingRealm,
        destination: &str,
        patterns: &[TransitionSubject],
        at: u32,
    ) {
        for pattern in patterns {
            let written = static_subject(pattern);
            let scoped = written.and_then(|written| import_source(destination, written));
            let matches = |tail: &str, (from, origin): &(String, String)| match (written, &scoped) {
                (None, _) => true,
                (_, Some((source, tail_pattern))) => {
                    from == source && tcl_syntax::glob::string_match(tail_pattern, origin)
                }
                (Some(written), None) => tcl_syntax::glob::string_match(written, tail),
            };
            let forgotten: Vec<(String, String)> = self
                .state
                .imported
                .iter()
                .filter(|((into, tail), origin)| into == destination && matches(tail, origin))
                .map(|(key, _)| key.clone())
                .collect();
            // Forgetting an import deletes it, and with it every import of it.
            let dependents = self.importers_of(forgotten.iter().cloned());
            // A forgotten global import leaves no command, not the builtin a
            // forced import replaced; a namespace slot falls back to `::`.
            for key in forgotten {
                self.state_mut().imported.remove(&key);
                map.record_qualified_slot(
                    &self.namespace_indices,
                    &tcl_syntax::naming::qualify(&key.0, &key.1),
                    FactBinding::Deleted,
                    at,
                );
            }
            for (into, tail) in dependents {
                self.state_mut()
                    .imported
                    .remove(&(into.clone(), tail.clone()));
                map.record_qualified_slot(
                    &self.namespace_indices,
                    &tcl_syntax::naming::qualify(&into, &tail),
                    FactBinding::Deleted,
                    at,
                );
            }
        }
    }

    /// Apply `namespace export ?-clear? ?PATTERN…?` in `namespace`.
    fn export(&mut self, namespace: &str, patterns: &[TransitionSubject]) {
        let mut patterns = patterns.iter().map(static_subject).peekable();
        let entry = self
            .state_mut()
            .export_patterns
            .entry(namespace.to_owned())
            .or_insert_with(|| Some(Vec::new()));
        if patterns.peek() == Some(&Some("-clear")) {
            patterns.next();
            *entry = Some(Vec::new());
        }
        for pattern in patterns {
            let tail = pattern.and_then(|pattern| {
                if !tcl_syntax::naming::is_qualified(pattern.as_bytes()) {
                    return Some(pattern);
                }
                import_source(namespace, pattern)
                    .filter(|(source, _)| source == namespace)
                    .map(|(_, tail)| tail)
            });
            match (tail, entry.as_mut()) {
                (Some(tail), Some(list)) => list.push(tail.to_owned()),
                (Some(_), None) => {}
                (None, _) => *entry = None,
            }
        }
    }

    /// The commands an import from `source` matching `tail_pattern` can
    /// install: the document's own and the re-exported commands there, then the
    /// exported registry commands the document does not replace.
    fn importable(
        &mut self,
        registry: &CommandRegistry,
        source: &str,
        tail_pattern: &str,
    ) -> Vec<(String, ImportedCommand)> {
        let registry_commands = self.exported(registry, source, tail_pattern);
        let exported = self
            .state
            .export_patterns
            .get(source)
            .and_then(Option::as_ref)
            .map_or(&[][..], Vec::as_slice);
        let mut candidates: Vec<(String, ImportedCommand)> = self
            .state
            .defined
            .iter()
            .chain(self.state.imported.keys())
            .filter(|(namespace, tail)| {
                namespace == source
                    && tcl_syntax::glob::string_match(tail_pattern, tail)
                    && exported
                        .iter()
                        .any(|pattern| tcl_syntax::glob::string_match(pattern, tail))
            })
            .map(|(_, tail)| (tail.clone(), ImportedCommand::Document))
            .collect();
        candidates.sort_by(|a, b| a.0.cmp(&b.0));
        candidates.extend(
            registry_commands
                .into_iter()
                .filter(|(tail, _)| {
                    let slot = (source.to_owned(), tail.clone());
                    !self.state.defined.contains(&slot) && !self.state.imported.contains_key(&slot)
                })
                .map(|(tail, key)| (tail, ImportedCommand::Registry(key))),
        );
        candidates
    }

    /// Apply `namespace delete` of `deleted`: every command in that tree is
    /// gone, and so is every import of one of them into another namespace.
    fn delete_namespace(&mut self, map: &mut CommandBindingRealm, deleted: &str, at: u32) {
        if deleted == "::" {
            return;
        }
        let within = |namespace: &str| namespace_tree_contains(deleted, namespace);
        let mut gone: FxHashSet<String> = FxHashSet::default();
        for (head, facts) in &map.facts {
            for fact in facts {
                let qualified = match map.scope_name(fact.scope) {
                    Some(namespace) => tcl_syntax::naming::qualify(namespace, head),
                    None => tcl_syntax::naming::normalise_qualified_name(head),
                };
                let (namespace, _) = tcl_syntax::naming::key_holder_and_tail(&qualified);
                if within(namespace) {
                    gone.insert(qualified);
                }
            }
        }
        let mut imported: Vec<(String, String)> = self
            .state
            .imported
            .iter()
            .filter(|((into, _), (from, _))| within(into) || within(from))
            .map(|(key, _)| key.clone())
            .collect();
        let deleted_slots: Vec<(String, String)> = self
            .state
            .defined
            .iter()
            .filter(|(namespace, _)| within(namespace))
            .cloned()
            .chain(imported.iter().cloned())
            .collect();
        imported.extend(self.importers_of(deleted_slots));
        imported.sort();
        imported.dedup();
        for (into, tail) in imported {
            gone.insert(tcl_syntax::naming::qualify(&into, &tail));
            self.state_mut().imported.remove(&(into, tail));
        }
        self.state_mut()
            .defined
            .retain(|(namespace, _)| !within(namespace));
        self.state_mut()
            .export_patterns
            .retain(|namespace, _| !within(namespace));
        let mut gone: Vec<String> = gone.into_iter().collect();
        gone.sort();
        for qualified in gone {
            map.record_qualified_slot(
                &self.namespace_indices,
                &qualified,
                FactBinding::Deleted,
                at,
            );
        }
    }

    /// The exported, available registry commands in `source` whose tail
    /// matches `tail_pattern`.
    fn exported(
        &mut self,
        registry: &CommandRegistry,
        source: &str,
        tail_pattern: &str,
    ) -> Vec<(String, SpecKey)> {
        if !tail_pattern.contains(['*', '?', '[', '\\']) {
            let qualified = tcl_syntax::naming::qualify(source, tail_pattern);
            return exported_spec(registry, qualified.trim_start_matches(':'))
                .map(|key| (tail_pattern.to_owned(), key))
                .into_iter()
                .collect();
        }
        let index = self.exports.get_or_insert_with(|| {
            let mut index: FxHashMap<String, Vec<(String, SpecKey)>> = FxHashMap::default();
            for name in registry.command_names() {
                let Some(key) = exported_spec(registry, name) else {
                    continue;
                };
                let Some((namespace, tail)) = command_slot("::", name) else {
                    continue;
                };
                index.entry(namespace).or_default().push((tail, key));
            }
            index
        });
        index.get(source).map_or_else(Vec::new, |commands| {
            commands
                .iter()
                .filter(|(tail, _)| tcl_syntax::glob::string_match(tail_pattern, tail))
                .cloned()
                .collect()
        })
    }
}

/// Whether this profile provides a command at `tail` in `namespace`'s own
/// table, which an unforced import cannot replace.
fn provides_command(registry: &CommandRegistry, namespace: &str, tail: &str) -> bool {
    let qualified = tcl_syntax::naming::qualify(namespace, tail);
    command_is_available(registry, qualified.trim_start_matches(':'))
}

/// The registry spec for `qualified` when this profile provides it and its
/// namespace exports it.
fn exported_spec(registry: &CommandRegistry, qualified: &str) -> Option<SpecKey> {
    registry
        .get(qualified)
        .filter(|spec| spec.is_namespace_exported && command_is_available(registry, qualified))
        .map(SpecKey::new)
}

/// The canonical source namespace and tail glob of an import pattern written
/// in `destination`. A relative qualifier resolves from the destination, as
/// `Tcl_Import` does; an unqualified pattern names no source.
pub(crate) fn import_source<'p>(destination: &str, pattern: &'p str) -> Option<(String, &'p str)> {
    use tcl_cmd_core::namespace::{Qualifier, qualifier, tail};
    let (Qualifier::Absolute(prefix) | Qualifier::Relative(prefix)) = qualifier(pattern.as_bytes())
    else {
        return None;
    };
    let prefix = std::str::from_utf8(prefix).ok()?;
    let tail = std::str::from_utf8(tail(pattern.as_bytes())).ok()?;
    Some((tcl_syntax::naming::qualify(destination, prefix), tail))
}

/// `(canonical namespace, tail)` of the command `name` names when written in
/// `namespace`, or `None` for an empty tail.
fn command_slot(namespace: &str, name: &str) -> Option<(String, String)> {
    let qualified = tcl_syntax::naming::qualify(namespace, name);
    let tail = std::str::from_utf8(tcl_cmd_core::namespace::tail(qualified.as_bytes())).ok()?;
    if tail.is_empty() {
        return None;
    }
    let qualifiers =
        std::str::from_utf8(tcl_cmd_core::namespace::qualifiers(qualified.as_bytes())).ok()?;
    let namespace = if qualifiers.is_empty() {
        "::".to_owned()
    } else {
        qualifiers.to_owned()
    };
    Some((namespace, tail.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_for(src: &str) -> CommandBindingRealm {
        let registry = tcl_registry::model::ingress::static_context_for("tcl").commands();
        document_realm_bindings(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            registry,
        )
    }

    fn irules_map_for(src: &str) -> CommandBindingRealm {
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        document_realm_bindings(src, tcl_dialect::DialectProfile::irules(), registry)
    }

    /// Offset just past the first line of `src`, i.e. "after statement 1".
    fn after_first_line(src: &str) -> u32 {
        u32::try_from(src.find('\n').map_or(src.len(), |i| i + 1)).unwrap_or(0)
    }

    /// The binding of the head at the first `needle` in `src`; a head no fact
    /// changes reads `unchanged`.
    fn resolved_at<'m>(
        map: &'m CommandBindingRealm,
        src: &str,
        needle: &'m str,
    ) -> RealmBinding<'m> {
        let at = u32::try_from(src.find(needle).expect("needle")).unwrap_or(0);
        let head = needle.split_whitespace().next().unwrap_or(needle);
        match map.resolve(head, at) {
            RealmBinding::Command(name) if name == head => RealmBinding::Command("unchanged"),
            other => other,
        }
    }

    /// #2287 controls. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 agree:
    /// `-force` replaces a local `test`; without it the import fails; a tail
    /// glob imports what it matches; an unqualified forget removes the
    /// import; a later proc replaces it; a relative pattern at document level
    /// names `::tcltest`.
    #[test]
    fn scoped_imports_follow_tcl_import_rules_2287() {
        let src = "namespace eval ::f {\n    proc test args {}\n    namespace import -force ::tcltest::*\n    test f\n}\n\
namespace eval ::u {\n    proc test args {}\n    namespace import ::tcltest::*\n    test u\n}\n\
namespace eval ::g {\n    namespace import ::tcltest::te?t\n    test g\n}\n\
namespace eval ::q {\n    namespace import ::tcltest::*\n    namespace forget test\n    test q\n}\n\
namespace eval ::p {\n    namespace import ::tcltest::*\n    proc test args {}\n    test p\n}\n\
namespace import tcltest::test\ntest top\n";
        let map = map_for(src);
        let command = |name| RealmBinding::Command(name);
        assert_eq!(resolved_at(&map, src, "test f"), command("tcltest::test"));
        assert_eq!(resolved_at(&map, src, "test u"), command("unchanged"));
        assert_eq!(resolved_at(&map, src, "test g"), command("tcltest::test"));
        assert_eq!(resolved_at(&map, src, "test q"), command("unchanged"));
        assert_eq!(resolved_at(&map, src, "test p"), RealmBinding::Rebound);
        assert_eq!(resolved_at(&map, src, "test top"), command("tcltest::test"));
    }

    /// tcltest 2.5 exports every documented command but `testIterations`
    /// (#3012): after the import tclsh 8.6.18 and 9.0.5 find `cleanupTests`
    /// and `makeFile`, and `testIterations` is an invalid command name.
    #[test]
    fn a_tcltest_import_binds_its_exported_commands_3012() {
        let src = "namespace import ::tcltest::*\ncleanupTests\nmakeFile a b\ntestIterations\n";
        let map = map_for(src);
        for (call, command) in [
            ("cleanupTests", "tcltest::cleanupTests"),
            ("makeFile a", "tcltest::makeFile"),
        ] {
            assert_eq!(resolved_at(&map, src, call), RealmBinding::Command(command));
        }
        assert_eq!(
            resolved_at(&map, src, "testIterations"),
            RealmBinding::Command("unchanged")
        );
    }

    #[test]
    fn a_conditional_import_is_what_a_call_runs_3093() {
        let commands = tcl_registry::model::ingress::static_context_for("tcl").commands();
        let header = "if {$new} {namespace import ::tcltest::*}\n";
        let called = |src: &str| {
            let at = u32::try_from(src.rfind("test a").unwrap()).unwrap();
            let map = map_for(src);
            assert!(
                !matches!(map.verdict_at("test", at), HeadVerdict::Builtin(name) if name != "test")
            );
            map.called_command_at(commands, "test", at)
                .map(str::to_owned)
        };
        let import = Some("tcltest::test".to_owned());
        assert_eq!(called(&format!("{header}test a")), import);
        assert_ne!(
            called(&format!("{header}namespace forget ::tcltest::test\ntest a")),
            import
        );
        assert_ne!(
            called(&format!("{header}interp alias {{}} test {{}} mine\ntest a")),
            import
        );
        assert_ne!(
            called(&format!("namespace eval n {{{header}}}\ntest a")),
            import
        );
    }

    /// Tcl's `io.test`: the tests stand in a namespace that imports tcltest
    /// under a condition, and a helper it sources imports tcltest globally.
    /// Either way `test` is tcltest's.
    #[test]
    fn a_conditional_import_agrees_with_one_of_a_loaded_file_3628() {
        let src =
            "namespace eval io {\nif {$new} {namespace import -force ::tcltest::*}\ntest a\n}\n";
        let environment = tcl_registry::model::ingress::resolve_environment("tcl9.0");
        let called = |src: &str, command: &str| {
            let at = u32::try_from(src.rfind("test a").unwrap()).unwrap();
            let pair = ("test".to_owned(), command.to_owned());
            let overlay = tcl_registry::overlay_with_imports(0, &[pair]);
            let context = environment
                .context_registry(&tcl_registry::model::KeyedVersions::default(), overlay)
                .unwrap();
            let commands = context.commands();
            document_realm_bindings(src, environment.analyser_profile(), commands)
                .verdict_at("test", at)
        };
        let tests = HeadVerdict::Builtin("test".to_owned());
        assert_eq!(called(src, "tcltest::test"), tests);
        assert_ne!(called(src, "tcltest::makeFile"), tests);
        let own = src.replace("if {$new}", "proc test args {}\nif {$new}");
        assert_ne!(called(&own, "tcltest::test"), tests);
    }

    /// Review of #2287. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 agree: a
    /// renamed-away proc no longer blocks an unforced import, and `namespace
    /// forget` leaves an alias that replaced the import.
    #[test]
    fn imports_follow_command_table_changes_2287() {
        let src =
            "proc test args {}\nrename test {}\nnamespace import ::tcltest::test\ntest imported\n";
        let map = map_for(src);
        assert_eq!(
            resolved_at(&map, src, "test imported"),
            RealmBinding::Command("tcltest::test")
        );

        let src = "namespace import ::tcltest::test\ninterp alias {} test {} format\ntest pre\n\
namespace forget test\ntest post\n";
        let map = map_for(src);
        let aliased = resolved_at(&map, src, "test pre");
        assert_ne!(aliased, RealmBinding::Command("tcltest::test"));
        assert_eq!(resolved_at(&map, src, "test post"), aliased);
    }

    /// A document with no wildcard import never enumerates the registry.
    #[test]
    fn exact_imports_skip_the_export_index_2287() {
        let registry = tcl_registry::model::ingress::static_context_for("tcl").commands();
        let mut scan = ImportScan::default();
        let found = scan.exported(registry, "::tcltest", "test");
        assert_eq!(found.len(), 1);
        assert!(scan.exports.is_none());
        scan.exported(registry, "::tcltest", "test*");
        assert!(scan.exports.is_some());
    }

    /// The [`BindingKnowledge`] view for head-identity consumers: document
    /// facts answer `Must(Spec)` / `Must(Document)` / `Absent`; with no fact
    /// the environment answers, and world policy decides `Absent` vs
    /// `Unknown` for an unprovided name.
    #[test]
    fn knowledge_composes_facts_over_the_environment() {
        let generation = tcl_registry::model::ingress::static_context_for("tcl9.0");
        let context = generation.context();
        let registry = generation.commands();
        let src = "rename format origfmt\nproc lindex {args} { return MINE }\nrename lsort {}\n";
        let map = document_realm_bindings(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry,
        );
        let end = u32::try_from(src.len()).unwrap_or(0);
        // A proven rename chain is a spec-keyed Must — the I4 licence.
        let origfmt = map.knowledge_at(context, registry, "origfmt", end);
        assert_eq!(
            origfmt.proved_spec().map(SpecKey::name),
            Some("format"),
            "a proven chain carries the registry spec"
        );
        // A user-proc takeover exists but licenses no hook.
        let lindex = map.knowledge_at(context, registry, "lindex", end);
        assert!(lindex.is_proved());
        assert_eq!(lindex.proved_spec(), None, "no catalogue semantics (I4)");
        // A deletion is honest absence.
        assert_eq!(
            map.knowledge_at(context, registry, "lsort", end),
            BindingKnowledge::Absent
        );
        // No fact: the environment resolves…
        let set = map.knowledge_at(context, registry, "set", end);
        assert_eq!(set.proved_spec().map(SpecKey::name), Some("set"));
        // …and an unprovided name under tcl9.0's open world stays Unknown
        // (a `package require` can introduce it at load time).
        assert_eq!(
            map.knowledge_at(context, registry, "no-such-cmd", end),
            BindingKnowledge::Unknown
        );
    }

    /// Under a closed world (`f5-irules`) an unprovided name is proved
    /// `Absent` — the static decidability iRules derives rather than assumes.
    #[test]
    fn a_closed_world_proves_absence() {
        let generation = tcl_registry::model::ingress::static_context_for("f5-irules");
        let context = generation.context();
        let registry = generation.commands();
        let map = CommandBindingRealm::default();
        assert_eq!(
            map.knowledge_at(context, registry, "no-such-cmd", 0),
            BindingKnowledge::Absent
        );
        // The disabled mutators are likewise absent from the surface…
        assert_eq!(
            map.knowledge_at(context, registry, "interp", 0),
            BindingKnowledge::Absent
        );
        // …while a provided command proves Must.
        assert!(
            map.knowledge_at(context, registry, "when", 0)
                .proved_spec()
                .is_some()
        );
    }

    #[test]
    fn static_rename_moves_the_identity_and_clears_the_old_name() {
        let src = "rename format origfmt\norigfmt %d 7\nformat x\n";
        let map = map_for(src);
        let at = after_first_line(src);
        assert_eq!(map.resolve("origfmt", at), RealmBinding::Command("format"));
        // The `::`-qualified spelling of the new name resolves alike.
        assert_eq!(
            map.resolve("::origfmt", at),
            RealmBinding::Command("format")
        );
        // The old name is gone from the rename onwards …
        assert_eq!(map.resolve("format", at), RealmBinding::Rebound);
        // … but calls *before* it still see the built-in.
        let src = "format {%08x} 42\nrename format origfmt\n";
        let map = map_for(src);
        assert_eq!(map.resolve("format", 0), RealmBinding::Command("format"));
        assert_eq!(
            map.resolve("format", after_first_line(src)),
            RealmBinding::Rebound
        );
    }

    #[test]
    fn interp_alias_aliases_only_the_argument_preserving_form() {
        let src = "interp alias {} myfmt {} format\n";
        let map = map_for(src);
        let at = after_first_line(src);
        assert_eq!(map.resolve("myfmt", at), RealmBinding::Command("format"));
        assert_eq!(map.resolve("::myfmt", at), RealmBinding::Command("format"));

        // Pre-bound arguments shift every index — the layout cannot be reused.
        let src = "interp alias {} pad {} format %08x\n";
        let map = map_for(src);
        assert_eq!(
            map.resolve("pad", after_first_line(src)),
            RealmBinding::Rebound
        );
    }

    #[test]
    fn dynamic_bindings_abstain() {
        for src in [
            "rename $old myfmt\n",
            "interp alias {} $n {} format\n",
            "interp alias {} myfmt {} $t\n",
        ] {
            let map = map_for(src);
            let at = after_first_line(src);
            assert_eq!(
                map.resolve("myfmt", at),
                RealmBinding::Command("myfmt"),
                "dynamic binding must not state a fact: {src}"
            );
            // A dynamic `rename` must not claim the *old* name is gone either.
            assert_eq!(map.resolve("format", at), RealmBinding::Command("format"));
        }
    }

    #[test]
    fn a_child_interpreter_alias_changes_nothing_here() {
        let src = "interp alias slave myfmt {} format\n";
        let map = map_for(src);
        assert!(map.is_empty(), "a foreign srcPath states no fact here");
    }

    /// FP guard — a **safe / sub-interpreter** command table is not this
    /// document's own, so hiding or exposing a command there states nothing
    /// about a bare call here.
    ///
    /// tclsh-proof (9.0.4 / 8.6.16): `interp create -safe s; interp hide s
    /// format` leaves the parent's `format %d 7` answering `7`, while
    /// `s eval {format %d 7}` fails `invalid command name "format"`.
    #[test]
    fn a_safe_interpreters_hidden_command_states_nothing_here() {
        for src in [
            "interp create -safe s\n",
            "interp hide s format\n",
            "interp expose s format\n",
            "interp invokehidden s format %d 7\n",
        ] {
            let map = map_for(src);
            assert!(
                map.is_empty(),
                "a child interpreter's command table must state nothing here: {src}"
            );
        }
    }

    /// TN — a malformed call states nothing rather than half a fact.
    #[test]
    fn malformed_binding_calls_abstain() {
        for src in [
            // Arity too short for a rename / an alias creation.
            "rename\n",
            "rename format\n",
            "interp alias\n",
            "interp alias {}\n",
            // Not the alias subcommand at all (`aliases` merely queries).
            "interp aliases {}\n",
            // `proc` with no name.
            "proc\n",
        ] {
            let map = map_for(src);
            assert_eq!(
                map.resolve("format", u32::MAX),
                RealmBinding::Command("format"),
                "a malformed binding must not disturb `format`: {src}"
            );
        }
    }

    #[test]
    fn a_foreign_target_path_rebinds_without_aliasing() {
        let src = "interp alias {} myfmt slave format\n";
        let map = map_for(src);
        assert_eq!(
            map.resolve("myfmt", after_first_line(src)),
            RealmBinding::Rebound
        );
    }

    #[test]
    fn a_top_level_proc_shadows_the_builtin_it_names() {
        let src = "proc format {args} { return USER }\n";
        let map = map_for(src);
        assert_eq!(
            map.resolve("format", after_first_line(src)),
            RealmBinding::Rebound
        );
        // A proc that shadows nothing states nothing.
        let src = "proc mything {args} { return 1 }\n";
        assert!(map_for(src).is_empty());
        // A qualified proc defines a different command entirely.
        let src = "proc ::ns::format {args} { return 1 }\n";
        assert!(map_for(src).is_empty());
    }

    #[test]
    fn a_nested_binding_is_not_a_document_wide_fact() {
        // A conditional or deferred binding is not an unconditional statement
        // about the document's command table.
        for src in [
            "if {$x} { rename format origfmt }\n",
            "proc p {} { rename format origfmt }\n",
            "uplevel #0 { rename format origfmt }\n",
            "interp eval $child { rename format origfmt }\n",
        ] {
            let map = map_for(src);
            for head in ["format", "origfmt"] {
                let end = u32::try_from(src.len()).unwrap_or(0);
                assert_eq!(map.resolve(head, end), RealmBinding::Command(head), "{src}");
                assert_eq!(map.resolve_unpositioned(head), RealmBinding::Command(head));
            }
        }
        // A `namespace eval` body *is* unconditional, but it binds in its own
        // namespace: `proc format` there defines `::n::format` and leaves the
        // global command table alone (#2065), so the fact is stated — scoped
        // to that namespace — and never reaches a head outside it.
        let src = "namespace eval ::n { proc format {a} { return 1 } }\nformat %b 5\n";
        let map = map_for(src);
        assert_eq!(
            map.resolve("format", u32::try_from(src.len()).unwrap_or(0)),
            RealmBinding::Command("format"),
            "a namespace-local shadow must not leak to the document"
        );
    }

    /// A `proc` inside a `namespace eval` body shadows the built-in for the
    /// bare heads in that namespace and nowhere else (#2065).
    ///
    /// tclsh 8.6.18 / 9.0.4, byte-identical:
    ///
    /// ```tcl
    /// namespace eval n {proc format {args} {return NS}; puts [format %b 5]}
    /// puts [format %d 5]      ;# NS, then 5
    /// namespace eval a {proc format {args} {return A}
    ///   namespace eval b {puts [format %d 7]}}   ;# 7 — `b` is not `a`
    /// namespace eval a {puts [format %d 7]}      ;# A — the block re-opens
    /// ```
    #[test]
    fn a_namespace_local_proc_shadows_the_builtin_inside_that_namespace() {
        let src = "namespace eval n {\n    proc format {args} { return NS }\n    format %b 5\n}\nformat %d 5\n";
        let map = map_for(src);
        let inside = u32::try_from(src.find("format %b").unwrap()).unwrap();
        let outside = u32::try_from(src.rfind("format %d").unwrap()).unwrap();
        assert_eq!(
            map.resolve("format", inside),
            RealmBinding::Rebound,
            "the namespace-local proc owns the bare head inside its body"
        );
        assert_eq!(
            map.resolve("format", outside),
            RealmBinding::Command("format"),
            "and says nothing about the global command table"
        );
        // The explicitly global spelling is the built-in even inside the body.
        assert_eq!(
            map.resolve("::format", inside),
            RealmBinding::Command("::format")
        );
    }

    #[test]
    fn qualified_procedures_shadow_at_their_declared_namespace() {
        let src = "namespace eval n {}\n\
                   proc ::n::format args {return local}\n\
                   namespace eval n {format %b 5}\n\
                   format %d 5\n\
                   proc ::format args {return global}\n\
                   ::format %b 6\n";
        let map = map_for(src);
        let offset = |needle| u32::try_from(src.find(needle).unwrap()).unwrap();
        assert_eq!(
            map.resolve("format", offset("format %b 5")),
            RealmBinding::Rebound,
            "the qualified procedure owns the local format call"
        );
        assert_eq!(
            map.resolve("format", offset("format %d 5")),
            RealmBinding::Command("format"),
            "the global format remains live before its own declaration"
        );
        assert_eq!(
            map.resolve("::format", offset("::format %b 6")),
            RealmBinding::Rebound,
            "the explicit global declaration takes the global slot"
        );
    }

    #[test]
    fn qualified_procedures_resolve_in_an_implicitly_created_parent() {
        let src = "namespace eval n::inner {}\n\
                   proc ::n::format args {return local}\n\
                   namespace eval n {puts [format %b 5]}\n\
                   puts [catch {::format %b 5}]\n";
        let map = map_for(src);
        assert_eq!(
            resolved_at(&map, src, "format %b 5"),
            RealmBinding::Rebound,
            "creating n::inner also creates the command table for n"
        );
        assert_eq!(
            resolved_at(&map, src, "::format %b 5"),
            RealmBinding::Command("unchanged"),
            "the explicitly global format remains the catalogue command"
        );
    }

    #[test]
    fn qualified_relative_heads_prefer_the_local_command_table() {
        let src = "namespace eval n {\n\
                       namespace eval tcl::tm {proc path args {return local}}\n\
                       tcl::tm::path list\n\
                       ::tcl::tm::path list\n\
                   }\n\
                   tcl::tm::path list\n";
        let map = map_for(src);
        assert_eq!(
            resolved_at(&map, src, "tcl::tm::path list"),
            RealmBinding::Rebound,
            "the relative qualified call finds its local implementation"
        );
        assert_eq!(
            resolved_at(&map, src, "::tcl::tm::path list"),
            RealmBinding::Command("unchanged"),
            "the rooted call still finds the catalogue command"
        );
        let outside = u32::try_from(src.rfind("tcl::tm::path list").unwrap()).unwrap();
        assert_eq!(
            map.resolve("tcl::tm::path", outside),
            RealmBinding::Command("tcl::tm::path"),
            "the local declaration leaves the global table alone"
        );
    }

    #[test]
    fn qualified_deletion_restores_the_global_fallback() {
        let src = "namespace eval n {}\n\
                   proc ::n::format args {return local}\n\
                   namespace eval n {format %b 1}\n\
                   rename ::n::format {}\n\
                   namespace eval n {format %d 5}\n";
        let map = map_for(src);
        assert_eq!(
            resolved_at(&map, src, "format %b 1"),
            RealmBinding::Rebound,
            "the local command owns calls until its deletion"
        );
        assert_eq!(
            resolved_at(&map, src, "format %d 5"),
            RealmBinding::Command("unchanged"),
            "the deleted local slot falls through to global format"
        );
        let after = u32::try_from(src.len()).unwrap();
        assert_eq!(map.verdict_at("::n::format", after), HeadVerdict::Unknown);
    }

    #[test]
    fn bare_interp_alias_changes_the_global_command_slot() {
        let src = "namespace eval n {\n\
                       proc format args {return local}\n\
                       interp alias {} format {} ::list\n\
                       format %b 1\n\
                   }\n\
                   format %b 2\n\
                   namespace eval n {\n\
                       interp alias {} format {}\n\
                       format %b 3\n\
                   }\n\
                   format %b 4\n";
        let map = map_for(src);
        assert_eq!(
            resolved_at(&map, src, "format %b 1"),
            RealmBinding::Rebound,
            "the local procedure still owns calls in its namespace"
        );
        assert_eq!(
            resolved_at(&map, src, "format %b 2"),
            RealmBinding::Command("list"),
            "the alias occupies the global slot"
        );
        assert_eq!(
            resolved_at(&map, src, "format %b 3"),
            RealmBinding::Rebound,
            "deleting the global alias leaves the local procedure"
        );
        let after = u32::try_from(src.find("format %b 4").unwrap()).unwrap();
        assert_eq!(map.verdict_at("format", after), HeadVerdict::Unknown);
    }

    /// The shadow is keyed by namespace, not by body: a later block re-opening
    /// the same namespace sees it, a nested one does not.
    #[test]
    fn a_namespace_local_shadow_follows_the_namespace_not_the_block() {
        let src = "namespace eval a {\n    proc format {args} { return A }\n    namespace eval b { format %b 1 }\n}\nnamespace eval a { format %b 2 }\n";
        let map = map_for(src);
        let nested = u32::try_from(src.find("format %b 1").unwrap()).unwrap();
        let reopened = u32::try_from(src.find("format %b 2").unwrap()).unwrap();
        assert_eq!(
            map.resolve("format", nested),
            RealmBinding::Command("format"),
            "`::a::b` resolves its own table then the global one, never `::a`"
        );
        assert_eq!(
            map.resolve("format", reopened),
            RealmBinding::Rebound,
            "re-opening `::a` sees the proc the first block declared"
        );
    }

    /// A body this scan cannot read states nothing at all.
    #[test]
    fn an_unreadable_namespace_body_states_no_local_fact() {
        for src in [
            // A dynamic namespace word names a namespace we cannot identify.
            "namespace eval $ns { proc format {args} { return 1 }\nformat %b 5 }\n",
            // A non-braced body is not the script Tcl finally runs.
            "namespace eval n $body\n",
        ] {
            assert!(map_for(src).is_empty(), "unreadable body leaked: {src}");
        }
    }

    #[test]
    fn a_qualified_mutator_head_states_the_same_fact() {
        // C Tcl resolves `::rename` to `::rename` — the mutator's own spelling
        // must not be a false negative either.
        let src = "::rename format origfmt\n";
        let map = map_for(src);
        assert_eq!(
            map.resolve("origfmt", after_first_line(src)),
            RealmBinding::Command("format")
        );
    }

    #[test]
    fn the_latest_applicable_fact_wins() {
        let src = "rename format origfmt\norigfmt %d 7\nproc origfmt {args} { return 1 }\n";
        let map = map_for(src);
        let after_all = u32::try_from(src.len()).unwrap_or(0);
        // Between the `rename` and the `proc`, `origfmt` *is* the built-in …
        assert_eq!(
            map.resolve("origfmt", after_first_line(src)),
            RealmBinding::Command("format")
        );
        // … and after the `proc` takes the name back it is a user command,
        // even though `origfmt` is not itself a registry name.
        assert_eq!(map.resolve("origfmt", after_all), RealmBinding::Rebound);
    }

    /// Chained bindings compose.
    ///
    /// On tclsh 8.6.16 and 9.0.4 (byte-identical):
    ///
    /// ```tcl
    /// interp alias {} a {} format ; rename a b ; b %08x 42   ;# 0000002a
    /// info commands a                                        ;# (empty)
    /// rename lindex li1 ; rename li1 li2 ; li2 {x y z} 2      ;# z
    /// rename lsort mysort ; interp alias {} sorter {} mysort
    /// sorter {c a b}                                          ;# a b c
    /// ```
    #[test]
    fn chained_bindings_compose() {
        // alias → rename
        let src = "interp alias {} a {} format\nrename a b\n";
        let map = map_for(src);
        let end = u32::try_from(src.len()).unwrap_or(0);
        assert_eq!(map.resolve("b", end), RealmBinding::Command("format"));
        assert_eq!(map.resolve("::b", end), RealmBinding::Command("format"));
        // The intermediate name is gone once the rename moves it.
        assert_eq!(map.resolve("a", end), RealmBinding::Rebound);

        // rename → rename
        let src = "rename lindex li1\nrename li1 li2\n";
        let map = map_for(src);
        let end = u32::try_from(src.len()).unwrap_or(0);
        assert_eq!(map.resolve("li2", end), RealmBinding::Command("lindex"));

        // rename → alias
        let src = "rename lsort mysort\ninterp alias {} sorter {} mysort\n";
        let map = map_for(src);
        let end = u32::try_from(src.len()).unwrap_or(0);
        assert_eq!(map.resolve("sorter", end), RealmBinding::Command("lsort"));
    }

    /// A chain must not inherit a *broken* binding: the rename moves the user
    /// proc, not the built-in it shadowed, so the new name gets no grammar.
    #[test]
    fn a_chain_through_a_shadowed_builtin_stays_rebound() {
        let src = "proc format {args} { return USER }\nrename format myfmt\n";
        let map = map_for(src);
        let end = u32::try_from(src.len()).unwrap_or(0);
        assert_eq!(map.resolve("myfmt", end), RealmBinding::Rebound);
        assert_eq!(map.resolve("::myfmt", end), RealmBinding::Rebound);
    }

    /// An alias whose target is an ordinary user proc still *takes over* the
    /// name it binds — C Tcl lets an alias shadow an existing command
    /// (tclsh 8.6.16 / 9.0.4: `proc myproc …; interp alias {} lindex {} myproc`
    /// makes `lindex {a b c} 1` answer `MINE`).
    #[test]
    fn an_alias_over_a_builtin_rebinds_it() {
        let src = "proc myproc {args} { return MINE }\ninterp alias {} lindex {} myproc\n";
        let map = map_for(src);
        let end = u32::try_from(src.len()).unwrap_or(0);
        assert_eq!(map.resolve("lindex", end), RealmBinding::Rebound);
    }

    #[test]
    fn an_unpositioned_read_abstains_when_the_facts_disagree() {
        // One fact — the unpositioned read matches the positioned one.
        let src = "rename format origfmt\n";
        let map = map_for(src);
        assert_eq!(
            map.resolve_unpositioned("origfmt"),
            RealmBinding::Command("format")
        );
        assert_eq!(map.resolve_unpositioned("format"), RealmBinding::Rebound);
        // A head nothing binds keeps its own spelling.
        assert_eq!(
            map.resolve_unpositioned("lindex"),
            RealmBinding::Command("lindex")
        );

        // Two facts that disagree — without a position, neither can be chosen.
        let src = "rename format origfmt\nproc origfmt {args} { return 1 }\n";
        let map = map_for(src);
        assert_eq!(map.resolve_unpositioned("origfmt"), RealmBinding::Rebound);
    }

    #[test]
    fn the_shared_empty_map_binds_nothing() {
        let map = CommandBindingRealm::none();
        assert!(map.is_empty());
        assert_eq!(map.resolve("format", 0), RealmBinding::Command("format"));
        assert_eq!(
            map.resolve_unpositioned("format"),
            RealmBinding::Command("format")
        );
    }

    #[test]
    fn a_rebound_head_resolves_to_no_registry_spec() {
        // The `Rebound` sentinel must be unresolvable, since that is what makes
        // every registry query answer "unknown" without a variant check.
        let registry = tcl_registry::model::ingress::static_context_for("tcl").commands();
        assert!(registry.get(RealmBinding::Rebound.spec_name()).is_none());
    }

    #[test]
    fn irules_proc_identity_requires_a_closed_declaration_body() {
        // In iRules, unlike generic Tcl, only a real file-level declaration
        // takes over a command identity.  These malformed spellings must not
        // hide the following event handler.
        for src in [
            "proc when {} bare\nwhen HTTP_REQUEST {}\n",
            "proc when {} \"quoted\"\nwhen HTTP_REQUEST {}\n",
            "proc when {} {closed} trailing\nwhen HTTP_REQUEST {}\n",
            // The unterminated body consumes the tail as Tcl recovery does;
            // it still must not leave a persistent `when` rebinding behind.
            "proc when {} {unterminated",
        ] {
            let map = irules_map_for(src);
            assert_eq!(
                map.resolve("when", u32::MAX),
                RealmBinding::Command("when"),
                "malformed iRules proc poisoned `when`: {src:?}"
            );
        }

        let valid = irules_map_for("proc when {args} {}\nwhen HTTP_REQUEST {}\n");
        assert_eq!(valid.resolve("when", u32::MAX), RealmBinding::Rebound);

        // Generic Tcl deliberately preserves its existing `proc` binding
        // behaviour; the iRules declaration gate is profile-specific.
        let generic = map_for("proc format {} bare\nformat %d 1\n");
        assert_eq!(generic.resolve("format", u32::MAX), RealmBinding::Rebound);
    }

    #[test]
    fn unavailable_irules_mutators_do_not_change_event_identity() {
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        for command in ["interp", "rename", "namespace"] {
            assert!(
                registry
                    .get_for_surface(command, registry.own_surface_query())
                    .is_none(),
                "F5 K36322151 disables {command} in iRules"
            );
        }
        let events = tcl_registry::events::EventRegistry::build();
        let profiles = tcl_registry::profiles::ProfileRegistry::build();
        // F5 K36322151: iRules disables `interp`, `rename`, and `namespace`.
        // Their Tcl shapes are data/error commands here, never identity facts.
        let source = "interp alias {} event {} when\nrename when event\nnamespace import ::x::*\nwhen HTTP_REQUEST {}\n";
        let identities =
            document_realm_bindings(source, tcl_dialect::DialectProfile::irules(), registry);
        assert!(
            identities.is_empty(),
            "disabled commands must not produce command-identity facts"
        );
        let inferred =
            tcl_registry::profiles::compute_file_profiles_with_registry_and_head_resolver(
                source,
                &events,
                &profiles,
                registry,
                &identities,
            );
        assert!(inferred.contains(&"HTTP".to_owned()));

        // `proc` is available, so a genuine, executable rebinding still
        // removes the registry event-handler grammar.
        let rebound = "proc when {args} {}\nwhen HTTP_REQUEST {}\n";
        let identities =
            document_realm_bindings(rebound, tcl_dialect::DialectProfile::irules(), registry);
        let inferred =
            tcl_registry::profiles::compute_file_profiles_with_registry_and_head_resolver(
                rebound,
                &events,
                &profiles,
                registry,
                &identities,
            );
        assert!(!inferred.contains(&"HTTP".to_owned()));
    }
}

#[cfg(test)]
mod qualification_tests {
    use super::qualify_namespace;

    /// `namespace eval WORD {namespace current}` inside `ENCLOSING`, as tclsh
    /// 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 answer it.
    #[test]
    fn a_head_known_by_its_text_is_computed_on_any_substitution() {
        use super::HeadSpelling;
        assert_eq!(
            HeadSpelling::of_text("::expr"),
            HeadSpelling::Literal("::expr")
        );
        assert_eq!(HeadSpelling::of_text(""), HeadSpelling::Literal(""));
        assert!(HeadSpelling::of_text("$cmd").is_computed());
        assert!(HeadSpelling::of_text("${ns}::x").is_computed());
        assert!(HeadSpelling::of_text("[pick]").is_computed());
    }

    #[test]
    fn qualification_follows_tclsh_colon_runs() {
        for (enclosing, word, current) in [
            ("::", "a::::b", "::a::b"),
            ("::x", "y::", "::x::y"),
            ("::", "a:", "::a:"),
            ("::", "b:::", "::b"),
            ("::a", "b", "::a::b"),
            ("::a", "::c", "::c"),
        ] {
            assert_eq!(
                qualify_namespace(enclosing, word).as_deref(),
                Some(current),
                "{word} in {enclosing}"
            );
        }
        assert_eq!(qualify_namespace("::", ""), None);
    }
}
