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

//! The analyser's one command-`exists` oracle (centralisation R-c) and
//! the checks built on it: unknown-command and missing-`package require`.
//!
//! [`Analyser::command_existence_oracle`] assembles the document's
//! existence state — the per-tier known-name sets plus the document-wide
//! widenings (a `package require`, a dynamic provider, a dynamic
//! `unknown` handler) — and
//! [`Analyser::command_binding_knowledge`] answers
//! [`BindingKnowledge`] (`Absent`/`Must`/`May`/`Unknown`) for one command
//! head at one program point. W123 is that oracle's `Absent` verdict:
//! [`Analyser::emit_unresolved_command_diagnostics`] flags exactly the
//! heads proved absent, after the cross-function walk has recorded every
//! invocation. [`Analyser::emit_missing_package_require_diagnostics`]
//! flags use of a command that a package provides without a matching
//! `package require` (W120) and offers an insertion fix at the computed
//! offset.

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;
use tcl_lexer::Span;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_registry::f5::IruleModule;
use tcl_registry::f5::evidence::{
    BigIpBuild, GtmExpressionFunction, ResolutionTime, RuntimeFact, evidence_for,
    expression_function_evidence, gtm_expression_function_evidence,
};
use tcl_registry::f5::execution_context::BigIpExecutionContext;
use tcl_registry::model::{BindingKnowledge, BindingTarget, SpecKey};

use crate::analyser::indirection::instance_command_is_established;
use crate::analyser::state::Analyser;
use crate::analyser::types::Severity;

/// Why the whole document's command domain is widened to
/// [`BindingKnowledge::Unknown`] — the package/provider transitions of
/// redesign §4.2 restated as oracle state: each of these can introduce
/// commands the static walk cannot see, so absence is no longer provable
/// anywhere in the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandDomainWidening {
    /// A `package require` was seen — its `ifneeded`/`unknown` scripts
    /// may define arbitrary commands (the package-transition widening).
    PackageRequire,
    /// A dynamic provider: `load`, a dynamic `rename` / `package
    /// require` name, a dynamic `namespace import` pattern, an
    /// `auto_path` mutation, or a `namespace unknown` handler.
    DynamicProviders,
    /// A user-level `unknown` proc with a dynamic dispatch shape.
    DynamicUnknownHandler,
}

/// The one command-`exists` oracle at document scope (centralisation
/// R-c): either the whole domain is widened ([`CommandDomainWidening`] ⇒
/// every name answers `Unknown`), or the per-tier known-name state is
/// built and each head answers per program point through
/// [`Analyser::command_binding_knowledge`].
pub(crate) struct CommandExistenceOracle {
    widening: Option<CommandDomainWidening>,
    /// The known-name tiers; `None` exactly when `widening` is set (a
    /// widened domain needs no tiers — nothing is provably absent).
    known: Option<KnownNameTiers>,
}

impl CommandExistenceOracle {
    /// The document-wide widening in force, if any.
    pub(crate) fn widening(&self) -> Option<CommandDomainWidening> {
        self.widening
    }
}

/// The known-command-name tiers consulted by the oracle: registry names
/// enabled in the active dialect (the shared
/// [`Analyser::builtin_command_names`] tier, C5), the simple-name tails
/// of user procs / classes / aliases / rename targets / ensemble
/// commands, inline-stub names, the tails of literal `namespace import`
/// patterns, and the deduplicated candidate list for "did you mean…?"
/// suggestions.
struct KnownNameTiers {
    registry_names: HashSet<String>,
    /// The commands of a class definition (`method`, `superclass`), from the
    /// definers among [`Self::registry_names`].
    definition_commands: HashSet<&'static str>,
    /// Per-tail proc definitions (qualified name, establishing offset) —
    /// a tail may match several qualified names (same simple name in
    /// different namespaces), each with its own deletion history, so
    /// resolution checks every one for a call-site-specific live match
    /// rather than a plain tail-membership test.
    proc_defs_by_tail: HashMap<String, Vec<(String, u32)>>,
    /// [`Self::proc_defs_by_tail`]'s twin for classes.
    class_defs_by_tail: HashMap<String, Vec<(String, u32)>>,
    /// [`Self::proc_defs_by_tail`]'s twin for `interp alias` targets.
    alias_defs_by_tail: HashMap<String, Vec<(String, u32)>>,
    /// [`Self::proc_defs_by_tail`]'s twin for static `rename OLD NEW`
    /// targets.
    rename_defs_by_tail: HashMap<String, Vec<(String, u32)>>,
    ensemble_cmds: HashSet<String>,
    stub_names: HashSet<String>,
    /// Final `::`-segment of each literal (non-conjectured) `namespace
    /// import` pattern — glob text (`*` from `::acme::*`, `render_*` from
    /// `::acme::render_*`) or an exact name (`render_box`).  An unqualified
    /// call matching one of these resolves to the imported command.
    import_pattern_tails: Vec<String>,
    /// Registry names whose *bare* spelling only resolves from inside a
    /// `TclOO` method context — `link` / `my` / `next` / `nextto` / `self`
    /// / `classvariable`. Membership of
    /// [`Self::registry_names`] alone is not enough for these: the call
    /// site has to be in a method body too, or real Tcl raises `invalid
    /// command name` (tclsh 9.0.4).
    ///
    /// Registry data throughout — the set is whichever specs carry
    /// [`tcl_registry::Traits::TCLOO_METHOD_CONTEXT`], never a name list
    /// here.
    method_context_names: HashSet<String>,
    candidates: Vec<String>,
}

/// Group `(qualified_name, establishing_offset)` pairs by their
/// `::`-tail — shared by the proc and class def maps in
/// [`Analyser::build_w123_known_names`] and its siblings
/// (`var_command.rs`'s `build_w307_known_names` / interpolated-W123
/// resolution): a tail may match several qualified names
/// (the same simple name in different namespaces), each kept with its
/// own offset for a later per-call live check
/// ([`Analyser::fact_live_for_call`]). `pub(super)` (not private) so
/// those sibling passes reuse it rather than reimplementing the same
/// grouping loop.
pub(super) fn group_defs_by_tail<'a>(
    entries: impl Iterator<Item = (&'a String, u32)>,
) -> HashMap<String, Vec<(String, u32)>> {
    let mut map: HashMap<String, Vec<(String, u32)>> = HashMap::new();
    for (qn, off) in entries {
        if let Some((_, tail)) = qn.rsplit_once("::")
            && !tail.is_empty()
        {
            map.entry(tail.to_string())
                .or_default()
                .push((qn.clone(), off));
        }
    }
    map
}

/// The sentence a `W123` ends with where its call widens: a call to a command
/// the module cannot name may reach the frame that calls it (`upvar 1`,
/// `uplevel 1`), so the flow graph widens the variables that frame holds at
/// the call — in a procedure's own frame, its locals — and a stub of `name`
/// stating its frame effect as a plain call
/// ([`tcl_registry::model::DeclaredCommand::plain_call_frame_effect`]) names
/// the command, so they are kept.
fn widening_hint(name: &str) -> String {
    format!(
        "The call widens the variables held at it, in a procedure's own frame its locals; a \
         `# tcl-lsp: stub {name} {{…}} -frame own` (or `-frame none`) declaration keeps them \
         when every argument is a value, name, pattern or channel and no flag but `-pure` or \
         `-unsafe` is set."
    )
}

/// W120 at `inv`, a command of the package `pkg`. A test shell's own commands
/// come with the shell, so no `package require` is offered for them.
fn missing_package(
    inv: &crate::signature_scan::types::SignatureCommandInvocation,
    pkg: &str,
    insert_offset: u32,
) -> super::types::Diagnostic {
    if let Some(shell) = tcl_registry::test_shell_of_package(pkg) {
        return super::types::Diagnostic::new(
            DiagCode::W120,
            inv.range,
            format!(
                "\"{}\" exists only in the {shell} shell that `make {shell}` builds, where the {pkg} package is built in",
                inv.name
            ),
            Severity::Warning,
        );
    }
    let fix = super::types::CodeFix {
        span: tcl_lexer::Span::new(insert_offset, insert_offset),
        new_text: format!("package require {pkg}\n"),
        description: format!("Add 'package require {pkg}'"),
        // W120: a `package require` loads the package, running its
        // initialisation code and changing what commands exist.
        safety: crate::irules_checks::FixSafety::BehaviourHardening,
    };
    super::types::Diagnostic::new(
        DiagCode::W120,
        inv.range,
        format!("\"{}\" requires `package require {pkg}`", inv.name),
        Severity::Warning,
    )
    .with_fixes(vec![fix])
}

impl Analyser {
    /// Retract the `W123` of a call to a proc a factory call creates (#2143):
    /// one the analyser records ([`AnalysisResult::materialised_procs`]) or one
    /// the compiler *materialised*.
    ///
    /// The compiler's form: `specialise_factories` turns a literal `Configure port 8080`
    /// of a `proc $name {..} [subst -nocommands ..]` factory into the child
    /// `::port` in `cu.ir_module.procedures`, but the source walk that
    /// recorded the call (and emitted the W123) only knows the procs written
    /// in the source (`all_procs`). A name the module proves and the walk
    /// does not is a materialised child.
    ///
    /// The call names the child through its own resolution candidates — a
    /// math function, which resolves in `::tcl::mathfunc`, never does. A
    /// call inside a definition body is judged by the child's existence
    /// alone; a load-time call only once it is textually after the factory
    /// call that makes the child (`Procedure::span` is that call), because
    /// before it the command really is missing. A `rename` that deletes the
    /// child before the call keeps the report ([`Self::fact_live_for_call`]).
    fn settle_w123_materialised_procs(&mut self, cu: &crate::compilation_unit::CompilationUnit) {
        if self.result.unresolved_command_sites.is_empty() {
            return;
        }
        let proved: Vec<(tcl_lexer::Span, String)> = self
            .result
            .unresolved_command_sites
            .iter()
            .filter(|(site, name)| {
                let Some(invocation) = self
                    .result
                    .command_invocations
                    .iter()
                    .find(|invocation| invocation.range == *site)
                else {
                    return false;
                };
                if invocation.is_mathfunc_call {
                    return false;
                }
                let global = [tcl_syntax::naming::qualify("::", name)];
                let candidates = if invocation.resolution_candidates.is_empty() {
                    &global[..]
                } else {
                    &invocation.resolution_candidates[..]
                };
                if candidates.iter().any(|qualified| {
                    self.result
                        .materialised_proc_at(qualified, site.start())
                        .is_some_and(|made| {
                            self.fact_live_for_call(qualified, made.name_span.start(), site.start())
                        })
                }) {
                    return true;
                }
                candidates
                    .iter()
                    .filter(|qualified| !self.result.all_procs.contains_key(*qualified))
                    .find_map(|qualified| {
                        cu.ir_module
                            .procedures
                            .get(qualified)
                            .map(|child| (qualified, child))
                    })
                    .is_some_and(|(qualified, child)| {
                        (self
                            .result
                            .offset_is_inside_any_definition_body(site.start())
                            || site.start() >= child.span.end())
                            && self.fact_live_for_call(qualified, child.span.start(), site.start())
                    })
            })
            .cloned()
            .collect();
        if proved.is_empty() {
            return;
        }
        self.result
            .unresolved_command_sites
            .retain(|site| !proved.contains(site));
        self.result.diagnostics.retain(|d| {
            d.code != DiagCode::W123 || !proved.iter().any(|(site, _)| *site == d.span)
        });
    }

    /// End each `W123` whose call widens with the sentence that says so
    /// ([`widening_hint`]), decided by the fact the widening reads: the flow
    /// graph of `cu` puts the marker for a call to code the module cannot see
    /// ([`crate::ir::SyntheticMarker::UnseenCall`]) over the call, at the top
    /// level, in a `namespace eval` body and in a procedure's own frame
    /// alike. A report whose call no marker covers — one the graph does not
    /// lower where it is written, as an `uplevel #0` body's — ends as it was.
    /// A call to a materialised procedure is no longer a W123 to end
    /// ([`Self::settle_w123_materialised_procs`]).
    pub(super) fn settle_w123_widening(&mut self, cu: &crate::compilation_unit::CompilationUnit) {
        self.settle_w123_materialised_procs(cu);
        if self.result.unresolved_command_sites.is_empty() {
            return;
        }
        let markers: Vec<tcl_lexer::Span> = std::iter::once(&cu.top_level)
            .chain(cu.procedures.values())
            .chain(cu.methods.values())
            .chain(cu.body_units.values())
            .flat_map(|unit| unit.cfg.blocks.values())
            .flat_map(|block| &block.statements)
            .filter(|statement| crate::ssa::is_unseen_call_marker(statement))
            .map(crate::ir::Statement::span)
            .collect();
        let widening: Vec<(tcl_lexer::Span, String)> = self
            .result
            .unresolved_command_sites
            .iter()
            .filter(|(site, _)| {
                // A stub names a command, not a math function.
                !self
                    .result
                    .command_invocations
                    .iter()
                    .any(|call| call.range == *site && call.is_mathfunc_call)
                    && markers
                        .iter()
                        .any(|marker| marker.start() <= site.start() && site.end() <= marker.end())
            })
            .cloned()
            .collect();
        for diagnostic in &mut self.result.diagnostics {
            if diagnostic.code != DiagCode::W123 {
                continue;
            }
            let Some((_, name)) = widening.iter().find(|(site, _)| *site == diagnostic.span) else {
                continue;
            };
            let joint = if diagnostic.message.ends_with('?') {
                " "
            } else {
                ". "
            };
            diagnostic.message.push_str(joint);
            diagnostic.message.push_str(&widening_hint(name));
        }
    }

    /// W123 — unknown / unresolved command head.
    ///
    /// Walks every command invocation recorded during the
    /// analyser walk and emits W123 ("Unknown command 'X'")
    /// when no matching definition is in scope.
    ///
    /// Resolution paths checked in order — first match
    /// suppresses W123:
    ///
    /// - `cmd_name in registry_names` (built-in command), unless the
    ///   built-in was renamed away / deleted earlier in the file.
    /// - The call is an `expr` math-function application (`sin($x)`,
    ///   `max($a, $b)`) whose name is a genuine built-in `::tcl::mathfunc`
    ///   function available under the dialect's `expr` grammar version,
    ///   unless that qualified name was renamed away / deleted earlier.
    ///   A document-defined function is matched through its qualified candidates.
    /// - `cmd_name` contains `::` (qualified — defer to
    ///   per-namespace logic, conservative skip).
    /// - `cmd_name` starts with `$` / `[` (interpolated /
    ///   substituted head — handled by W307 / W308).
    /// - User-defined proc tail or absolute name.
    /// - User-defined class tail or absolute name.
    /// - Command alias tail.
    /// - Static `rename OLD NEW` target tail.
    /// - Ensemble namespace tail.
    /// - Tail of a literal `namespace import` pattern (glob-matched).
    ///
    /// Idempotency: ``self.unresolved_commands_emitted`` guards
    /// against double-emission when ``analyse`` is called twice
    /// or the chunked entry runs both passes.
    ///
    /// **Not yet implemented:** the CONSTSET-driven interpolation
    /// suppression for ``$``-bearing command names.
    pub fn emit_unresolved_command_diagnostics(
        &mut self,
        registry: &tcl_registry::CommandRegistry,
    ) {
        if self.unresolved_commands_emitted {
            return;
        }
        self.unresolved_commands_emitted = true;
        // Prime the one `exists` oracle's registry tier (R-c/C5) so this
        // pass and settlement read the same cached set.
        let _ = self.builtin_command_names();
        // The W123 *diagnostic* honours `disabled_diagnostics`, but the
        // unresolved-command *call sites* are recorded regardless (below), so a
        // cross-file consumer can run its arity check independently of the W123
        // toggle.  A document-wide widening still suppresses both, since
        // absence is then unprovable everywhere.
        let emit_w123 = !self.disabled_diagnostics.contains("W123");

        let oracle = self.command_existence_oracle(registry);
        if oracle.widening().is_some() {
            // Every name answers `Unknown` — nothing is provably absent,
            // so there is nothing to record or emit.
            return;
        }
        self.emit_w123_for_invocations(&oracle, emit_w123);
    }

    /// Assemble the one command-`exists` oracle for this document
    /// (centralisation R-c): the document-wide widenings first — each a
    /// §4.2 transition that can introduce commands the static walk
    /// cannot see, so every name answers
    /// [`BindingKnowledge::Unknown`] — else the per-tier known-name
    /// state every per-point query resolves against.
    ///
    /// The widenings, in the order they are checked:
    ///
    /// - **a `package require`** — its `ifneeded`/`unknown` scripts may
    ///   load arbitrary commands (the package-transition widening);
    /// - **dynamic providers** — `load`, a dynamic `rename` / `package
    ///   require` name, a dynamic `namespace import` pattern, an
    ///   `auto_path` mutation, a `namespace unknown` handler (the same
    ///   gate W120 applies);
    /// - **a dynamic user `unknown` proc** — chains the original
    ///   handler, case-folds, pattern-dispatches, calls `exec` or
    ///   `auto_load`. The *non-dynamic* shape (explicit
    ///   `dispatch_targets` only) does not widen: the per-name query
    ///   resolves its listed targets and lets unrelated commands answer
    ///   `Absent`; an empty-stub `unknown` resolves nothing.
    pub(crate) fn command_existence_oracle(
        &self,
        registry: &tcl_registry::CommandRegistry,
    ) -> CommandExistenceOracle {
        let widening = if !self.result.package_requires.is_empty() {
            Some(CommandDomainWidening::PackageRequire)
        } else if self.result.has_dynamic_providers {
            Some(CommandDomainWidening::DynamicProviders)
        } else if self.result.unknown_proc_info.as_ref().is_some_and(|info| {
            info.chains_original
                || info.case_insensitive
                || info.has_pattern_dispatch
                || info.has_exec
                || info.has_auto_load
        }) {
            Some(CommandDomainWidening::DynamicUnknownHandler)
        } else {
            None
        };
        if let Some(widening) = widening {
            return CommandExistenceOracle {
                widening: Some(widening),
                known: None,
            };
        }
        CommandExistenceOracle {
            widening: None,
            known: Some(self.build_w123_known_names(registry)),
        }
    }

    /// Whether `qualified`'s establishing fact — an `interp alias`
    /// (`alias_offsets`) or a `rename` target (`rename_offsets`), recorded
    /// at `fact_off` — is still live at file end: no `rename NAME {}` /
    /// `interp alias {} NAME {}` deletion of `qualified` itself has a
    /// *later* offset recorded in `deleted_commands` (a
    /// rename/alias target that was later renamed away must not still
    /// count as known — calling it fails "invalid command name" in real
    /// Tcl, confirmed against tclsh 8.6.14).
    ///
    /// File-end granularity, not per-call-site — the alias / rename
    /// candidate sets this feeds have no call site to gate against, unlike
    /// [`Self::qualified_name_deleted_before`] (registry builtins) or
    /// [`Self::fact_live_for_call`] (procs / classes, which — unlike an
    /// alias or rename target — can have namesakes across namespaces, so
    /// resolution needs the specific qualified name each call resolves
    /// against, not just a bare tail). `deleted_commands` holds only the
    /// last-seen deletion offset per name, which — since the walk visits
    /// statements in source order — is always the most recent one, so a
    /// name re-established after its deletion (a fresh `rename` or
    /// `interp alias` under the same name) reads as live again.
    ///
    /// `pub(super)`: also reused by `var_command.rs`'s
    /// `compute_factory_object_ranges`, whose
    /// `is_object_returning_head` predicate classifies a bare command
    /// head with no specific call site in hand — the same file-end
    /// question, not [`Self::fact_live_for_call`]'s per-call one.
    pub(super) fn fact_live_at_file_end(&self, qualified: &str, fact_off: u32) -> bool {
        self.deleted_commands
            .get(qualified)
            .is_none_or(|&del_off| fact_off > del_off)
    }

    /// Whether `qualified`'s establishing fact — recorded at `fact_off` —
    /// is still in effect for a call at `call_off`. Unlike
    /// [`Self::fact_live_at_file_end`] (used for aliases / rename targets,
    /// whose candidate sets have no call site to gate against), a proc or
    /// class *definition* has one real fact per qualified name that a
    /// specific call resolves against, so this additionally applies the
    /// same call-site + conditional-body awareness
    /// [`Self::qualified_name_deleted_before`] already gives registry
    /// builtins — the "conditional deletion never triggered" and "call
    /// textually before a later deletion" cases, both confirmed against
    /// tclsh 8.6.14 to still resolve:
    ///
    /// - No recorded deletion, or the fact was re-established *after* the
    ///   last one (`fact_off` postdates `del_off`) — live.
    /// - A deletion recorded inside a proc/class/method body is
    ///   conditional — it executes only if that body is ever invoked,
    ///   which the textual load-order gate can't know — so it never
    ///   disqualifies.
    /// - Otherwise the deletion is unconditional (top level) and in
    ///   effect for every call inside *any* body (the whole file loads —
    ///   running every top-level statement, including the deletion —
    ///   before any body ever runs) and, for a top-level call, only once
    ///   the call's own textual position is after it.
    ///
    /// `pub(super)` (not private) so sibling passes over the same
    /// `command_invocations` question — `const_dispatch.rs`'s constant-
    /// `$cmd` settlement — reuse this rather than
    /// reimplementing it.
    ///
    /// A call *inside* a body carries no execution-order meaning from its
    /// own textual position — it runs whenever the enclosing definition is
    /// invoked, not when its text was written — so a call there falls back
    /// to a narrower, still-sound question: does [`Self::reachable_call_offsets`]
    /// show the innermost enclosing definition
    /// ([`super::super::types::AnalysisResult::enclosing_definition_qualified_name`])
    /// provably *reached* before the deletion? If so, that invocation's own
    /// nested calls already resolved (`proc
    /// helper {}`, `proc caller {} { helper }`, `caller`, `rename helper
    /// {}` resolves in real Tcl — confirmed against tclsh 8.6.14 — because
    /// `caller`'s own top-level call runs before the rename).
    ///
    /// "Reached" is transitive over the whole call graph, not one level:
    /// `proc helper {}`, `proc inner {} { helper }`, `proc
    /// outer {} { inner }`, `outer`, `rename helper {}` also runs clean on
    /// tclsh8.6/9.0, because `outer`'s own top-level call reaches `helper`
    /// two bodies deep. Absent such proof (the enclosing definition is
    /// never reached in this file, or only after the deletion — including
    /// every member of a mutual-recursion cycle no top-level call enters),
    /// the existing conservative default holds: an unconditional top-level
    /// deletion is in effect for every call inside any body.
    pub(in crate::analyser) fn fact_live_for_call(
        &self,
        qualified: &str,
        fact_off: u32,
        call_off: u32,
    ) -> bool {
        let Some(&del_off) = self.deleted_commands.get(qualified) else {
            return true;
        };
        if !self.offset_is_inside_definition_body(call_off)
            || self.runs_with_class_definition(call_off)
        {
            return self.load_level_fact_live_at(qualified, fact_off, call_off);
        }
        if del_off <= fact_off {
            return true;
        }
        if self.offset_is_inside_definition_body(del_off) {
            return true;
        }
        self.result
            .enclosing_definition_qualified_name(call_off)
            .and_then(|qn| self.reachable_call_offsets.get(qn))
            .is_some_and(|&t| t < del_off)
    }

    /// Whether `off` is a word of a load-level class definition script itself
    /// (`superclass K`), which runs as the class is created, rather than of a
    /// method or procedure body in it.
    pub(super) fn runs_with_class_definition(&self, off: u32) -> bool {
        !self
            .result
            .all_procs
            .values()
            .any(|p| p.body_span.start() <= off && off < p.body_span.end())
            && !crate::analyser::scope::innermost_scope_is_callable(&self.result.global_scope, off)
    }

    /// [`Self::fact_live_for_call`] for a call at load level: the latest
    /// unconditional deletion of `qualified` before the call must be
    /// followed by the establishing fact, itself before the call. A name
    /// deleted and only re-established after the call is gone at the call
    /// (tclsh 8.4.20 to 9.1.0: `invalid command name` between a
    /// `rename NAME {}` and a later `proc NAME`).
    fn load_level_fact_live_at(&self, qualified: &str, fact_off: u32, call_off: u32) -> bool {
        let latest_deletion = self
            .result
            .retired_commands
            .get(qualified)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&at| at < call_off && !self.offset_is_inside_definition_body(at))
            .max();
        latest_deletion.is_none_or(|deleted_at| deleted_at < fact_off && fact_off < call_off)
    }

    /// [`Self::fact_live_for_call`] for a check that warns when the command is
    /// gone: also true where a call since the deletion may have created it
    /// again without showing its name.
    pub(super) fn fact_may_be_live_for_call(
        &self,
        qualified: &str,
        fact_off: u32,
        call_off: u32,
    ) -> bool {
        self.fact_live_for_call(qualified, fact_off, call_off)
            || ((!self.offset_is_inside_definition_body(call_off)
                || self.runs_with_class_definition(call_off))
                && self.retired_name_may_be_back(qualified, call_off))
    }

    /// Whether the command last deleted before `at` may exist again there
    /// through a call that does not show its name.
    pub(super) fn retired_name_may_be_back(&self, qualified: &str, at: u32) -> bool {
        self.result
            .retired_commands
            .get(qualified)
            .and_then(|offsets| offsets.iter().copied().filter(|&off| off < at).max())
            .is_some_and(|deleted_at| self.may_be_created_unseen(deleted_at, at))
    }

    /// Whether a call between two load-level offsets may have created a
    /// command without the walk seeing its name.
    fn may_be_created_unseen(&self, after: u32, before: u32) -> bool {
        let next = self
            .unseen_creation_sites
            .partition_point(|&site| site <= after);
        self.unseen_creation_sites
            .get(next)
            .is_some_and(|&site| site < before)
    }

    /// Record that an alias, a rename or a class established `qualified`
    /// at `at`, keeping its earlier establishments.
    pub(in crate::analyser) fn record_command_establishment(&mut self, qualified: &str, at: u32) {
        self.command_establishments
            .entry(qualified.to_owned())
            .or_default()
            .push(at);
    }

    /// The establishment of `qualified` in effect at `call_off`, in
    /// execution order as [`AnalysisResult::proc_def_in_effect_at`] reads a
    /// declaration: at load level the latest one before the call; in a
    /// procedure body the latest one that body already ran, else the last
    /// one outside it, which the load installs before the body can run.
    /// `latest` when none is recorded.
    ///
    /// [`AnalysisResult::proc_def_in_effect_at`]: crate::analyser::AnalysisResult::proc_def_in_effect_at
    pub(super) fn establishment_in_effect_at(
        &self,
        qualified: &str,
        call_off: u32,
        latest: u32,
    ) -> u32 {
        let Some(offsets) = self.command_establishments.get(qualified) else {
            return latest;
        };
        let Some(body) = self.result.innermost_definition_body_span(call_off) else {
            return offsets
                .iter()
                .copied()
                .filter(|&at| at < call_off)
                .max()
                .unwrap_or(latest);
        };
        let in_body = |at: u32| body.start() <= at && at < body.end();
        offsets
            .iter()
            .copied()
            .filter(|&at| in_body(at) && at < call_off)
            .max()
            .or_else(|| offsets.iter().copied().filter(|&at| !in_body(at)).max())
            .unwrap_or(latest)
    }

    /// Record a deletion of `qualified` at `at`, keeping its earlier ones.
    pub(in crate::analyser) fn record_command_deletion(&mut self, qualified: String, at: u32) {
        self.result
            .retired_commands
            .entry(qualified.clone())
            .or_default()
            .push(at);
        self.deleted_commands.insert(qualified, at);
    }

    /// The tail set for a "known command" map whose own fact is still
    /// live at file end — shared by `alias_names` and
    /// `rename_target_names` in [`Self::build_w123_known_names`] (both
    /// ask the identical [`Self::fact_live_at_file_end`] question, just
    /// against a different qualified-name / establishing-offset map).
    fn live_tail_names<'a>(
        &self,
        names: impl Iterator<Item = &'a String>,
        offsets: &HashMap<String, u32>,
    ) -> HashSet<String> {
        names
            .filter(|qn| {
                offsets
                    .get(qn.as_str())
                    .is_some_and(|&off| self.fact_live_at_file_end(qn, off))
            })
            .filter_map(|qn| qn.rsplit_once("::").map(|(_, t)| t.to_string()))
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// Names declared by inline or sidecar stubs.  The analysis setup
    /// assembles this shared, provenance-aware declaration surface, so this
    /// must not rescan just the source document and omit sidecar bundles.
    fn stub_command_names(&self) -> HashSet<String> {
        self.result
            .stub_commands
            .iter()
            .map(|stub| stub.name.clone())
            .collect()
    }

    /// The registry names "known" for W123 — the cached registry tier of
    /// the one `exists` oracle ([`Analyser::builtin_command_names`],
    /// centralisation R-c/C5), shared with settlement, constant-dispatch,
    /// and W113 so the passes cannot disagree about which registry
    /// commands exist. A registry command is known whenever the active
    /// dialect enables it — including package-gated commands such as
    /// ``argparse`` or the Tk widgets, which resolve under a Tcl version
    /// and are ambient in a `wish` interpreter.  The *missing `package
    /// require`* case is reported separately by W120 (see
    /// ``emit_missing_package_require_diagnostics``), which carries an
    /// add-the-require code fix; firing W123 here as well would
    /// double-report and would false-positive on ambient Tk widgets.
    /// Under `f5-irules` the set additionally carries the §4b
    /// interpreter-present (compiler-refused) builtins.
    ///
    /// The caller primes the cache
    /// (`emit_unresolved_command_diagnostics` calls
    /// `builtin_command_names` first), so a cold cache falls back to a
    /// fresh build over the analysis context — same answer, uncached.
    fn w123_registry_known_names(
        &self,
        registry: &tcl_registry::CommandRegistry,
    ) -> HashSet<String> {
        if self.builtin_dialect == Some(self.profile.name)
            && let Some(names) = self.builtin_names.as_ref()
        {
            return names.clone();
        }
        let generation = self.analysis_context();
        let mut registry_names: HashSet<String> = registry
            .command_names()
            .filter(|name| generation.context().resolve_spec(registry, name).is_some())
            .map(str::to_string)
            .collect();
        self.extend_with_irules_interpreter_present_names(&mut registry_names);
        registry_names
    }

    /// Whether the qualified name `candidate` is one of Tcl's own commands.
    /// Most of them are registered without the leading `::` (`oo::define`). A
    /// package's command isn't: it exists only once the package is loaded.
    fn is_qualified_builtin(&self, known: &KnownNameTiers, candidate: &str) -> bool {
        if known.registry_names.contains(candidate) {
            return true;
        }
        let Some(name) = candidate.strip_prefix("::") else {
            return false;
        };
        if !name.contains("::") || !known.registry_names.contains(name) {
            return false;
        }
        let generation = self.analysis_context();
        (generation
            .context()
            .resolve_spec(generation.commands(), name))
        .is_some_and(|spec| spec.required_package.is_none())
    }

    /// Build the [`KnownNameTiers`] sets consulted by the unresolved-command
    /// pass: registry names enabled in the active dialect, user proc / class /
    /// alias / ensemble simple-name tails, inline-stub names, and the
    /// suggestion candidate list.
    fn build_w123_known_names(&self, registry: &tcl_registry::CommandRegistry) -> KnownNameTiers {
        // Only commands
        // *enabled in the active dialect profile* count as "known" for W123.
        // The registry's `command_names()` returns every loaded spec —
        // including base tcl commands like `exec`/`glob` that `build_default`
        // loads but the active dialect (e.g. f5-irules) disables — so filter
        // through the profile's availability query: the precise
        // (version|vendor) mask membership plus the subtractive iRules
        // disable list.  Without this, `exec`/`glob` under f5-irules would
        // draw W002 (disabled) but not the W123 (unknown-in-dialect) that
        // should also fire — and a vendor profile's embedded Tcl core (8.5
        // `dict` under f5-iapps, 8.6 `coroutine` under expect) would be
        // wrongly unknown, the confirmed bare-bit defect the profile fixes.
        let registry_names = self.w123_registry_known_names(registry);
        let stub_names = self.stub_command_names();
        // These two tail sets feed only the "did you mean…?" candidate
        // list below — resolution itself uses `proc_defs_by_tail` /
        // `class_defs_by_tail` (built further down), which check each
        // matching qualified name's own deletion history per call site
        // (`fact_live_for_call`). Filtering by `fact_live_at_file_end`
        // here keeps a proc/class with no live definition anywhere in the
        // file (deleted, never re-established) from being suggested as a
        // fix for an unrelated typo.
        let proc_tail_names: HashSet<String> = self
            .result
            .all_procs
            .iter()
            .filter(|(qn, def)| self.fact_live_at_file_end(qn, def.name_span.start()))
            .filter_map(|(qn, _)| qn.rsplit_once("::").map(|(_, t)| t.to_string()))
            .filter(|s| !s.is_empty())
            .collect();
        let class_tail_names: HashSet<String> = self
            .result
            .all_classes
            .iter()
            .filter(|(qn, def)| {
                !def.via_define && self.fact_live_at_file_end(qn, def.name_span.start())
            })
            .filter_map(|(qn, _)| qn.rsplit_once("::").map(|(_, t)| t.to_string()))
            .filter(|s| !s.is_empty())
            .collect();
        // Grouped by tail (unfiltered by deletion — the per-call live check
        // in `w123_invocation_resolves` does that, since a top-level call
        // textually before a later deletion, or a deletion recorded inside
        // a never-triggered proc/class body, must still resolve; see
        // `fact_live_for_call`). A tail may match several qualified names
        // (the same simple name in different namespaces), each tracked
        // with its own establishing offset.
        let proc_defs_by_tail = group_defs_by_tail(
            self.result
                .all_procs
                .iter()
                .map(|(qn, def)| (qn, def.name_span.start())),
        );
        // An `oo::define` stub (`via_define`) is not a definition: the
        // command must already exist (tclsh: `Nope does not refer to an
        // object`), so it never proves its own name (#2606).
        let class_defs_by_tail = group_defs_by_tail(
            self.result
                .all_classes
                .iter()
                .filter(|(_, def)| !def.via_define)
                .map(|(qn, def)| (qn, def.name_span.start())),
        );
        // These two tail sets feed only the "did you mean…?" candidate list
        // below (same convention as `proc_tail_names` / `class_tail_names`
        // above) — resolution itself uses `alias_defs_by_tail` /
        // `rename_defs_by_tail` (built further down).
        let alias_names =
            self.live_tail_names(self.result.command_aliases.keys(), &self.alias_offsets);
        let rename_target_names =
            self.live_tail_names(self.renamed_commands.keys(), &self.rename_offsets);
        // Grouped by tail, unfiltered by deletion — same per-call live
        // check as `proc_defs_by_tail` / `class_defs_by_tail`: an
        // alias/rename-target call textually before a later deletion, or a
        // deletion recorded inside a never-triggered proc/class body, must
        // still resolve.  A plain tail `HashSet` checked only via
        // `fact_live_at_file_end` has file-end granularity, with no call site
        // or conditional-body awareness.
        let alias_defs_by_tail = group_defs_by_tail(
            self.result
                .command_aliases
                .keys()
                .filter_map(|qn| self.alias_offsets.get(qn).map(|&off| (qn, off))),
        );
        let rename_defs_by_tail = group_defs_by_tail(
            self.renamed_commands
                .keys()
                .filter_map(|qn| self.rename_offsets.get(qn).map(|&off| (qn, off))),
        );
        let ensemble_cmds: HashSet<String> = self
            .ensemble_namespaces
            .iter()
            .filter_map(|ns| ns.rsplit_once("::").map(|(_, t)| t.to_string()))
            .filter(|s| !s.is_empty())
            .collect();
        // Literal `namespace import` patterns make their matching source
        // commands callable by bare name — keep each pattern's final
        // `::`-segment for the per-invocation glob match (a `::acme::*`
        // import provides an unknowable subset of `::acme`, so its `*` tail
        // conservatively resolves every bare name; `::acme::render_*` only
        // names matching the glob; a non-glob import exactly that name).
        // Conjectured tcllib-wrapper imports (`X::import alias`) re-export
        // under the *alias* namespace — qualified names, which W123 already
        // skips — so they contribute no bare-name tails.
        let import_pattern_tails: Vec<String> = {
            let mut tails: Vec<String> = self
                .result
                .namespace_imports
                .iter()
                .filter(|imp| !imp.conjectured)
                .filter_map(|imp| imp.pattern.rsplit_once("::").map(|(_, t)| t.to_string()))
                .filter(|t| !t.is_empty())
                .collect();
            tails.sort_unstable();
            tails.dedup();
            tails
        };

        // Build the candidate set for "did you mean…?"
        // suggestions — every name a real command
        // could resolve to (including unknown-proc dispatch
        // targets and inline-stub declarations).
        let mut candidates: Vec<String> = Vec::new();
        candidates.extend(registry_names.iter().cloned());
        candidates.extend(proc_tail_names.iter().cloned());
        candidates.extend(class_tail_names.iter().cloned());
        candidates.extend(alias_names.iter().cloned());
        candidates.extend(rename_target_names.iter().cloned());
        candidates.extend(ensemble_cmds.iter().cloned());
        candidates.extend(stub_names.iter().cloned());
        // User-declared extra commands (`tclLsp.extraCommands`) are known.
        candidates.extend(self.extra_commands.iter().cloned());
        if let Some(info) = self.result.unknown_proc_info.as_ref() {
            for t in &info.dispatch_targets {
                candidates.push(t.clone());
            }
        }

        // The method-context-scoped subset of the registry names, asked of
        // the registry itself so no command name appears here. Built from
        // `registry_names` so the dialect gate already applied above carries
        // over.
        let method_context_names: HashSet<String> = registry_names
            .iter()
            .filter(|name| registry.resolves_only_in_method_context(name))
            .cloned()
            .collect();

        KnownNameTiers {
            definition_commands: registry.definition_commands(|name| registry_names.contains(name)),
            registry_names,
            proc_defs_by_tail,
            class_defs_by_tail,
            alias_defs_by_tail,
            rename_defs_by_tail,
            ensemble_cmds,
            stub_names,
            import_pattern_tails,
            method_context_names,
            candidates,
        }
    }

    /// Whether the registry built-in `name` has been renamed away or deleted
    /// (`rename puts myputs` / `rename puts {}` / an `interp alias`
    /// deletion) at a source offset before `call_off` — from that point the
    /// global name no longer denotes the built-in (confirmed against tclsh
    /// 9.0.4: calling it fails "invalid command name").
    ///
    /// The same top-level order-gating convention as the arity resolver's
    /// `fact_in_effect` / `fact_superseded_by_deletion`: `deleted_commands`
    /// holds the *last* deletion offset per name, so a call textually before
    /// it stays resolved by the registry.  A re-binding after the deletion
    /// (a fresh `proc puts …`, `rename … puts`, or `interp alias … puts`) is
    /// not checked here — the caller falls through to the proc / alias /
    /// rename-target sets, which already carry those (deletion-gated at
    /// file-end granularity, their existing convention).
    fn registry_name_deleted_before(&self, name: &str, call_off: u32) -> bool {
        // `handle_rename` / `handle_interp_alias` record deletions under the
        // normalised qualified name; an unqualified built-in lives at `::`.
        self.qualified_name_deleted_before(&format!("::{name}"), call_off)
    }

    /// [`Self::registry_name_deleted_before`] for a name that is already
    /// fully qualified (`::tcl::mathfunc::sin`) rather than an unqualified
    /// built-in living at the global `::`. Shared so the deletion-gating
    /// rule — a deletion recorded inside a proc/method/class body is
    /// conditional and never disqualifies — cannot drift between the two
    /// callers.
    fn qualified_name_deleted_before(&self, qualified: &str, call_off: u32) -> bool {
        let Some(&del_off) = self.deleted_commands.get(qualified) else {
            return false;
        };
        if del_off >= call_off {
            return false;
        }
        // A deletion recorded from inside a proc / method / class body is
        // *conditional* — it executes only if and when that procedure is
        // called, which the load-order textual gate can't know — so it
        // never disqualifies the built-in.  (This also keeps the per-item
        // path byte-identical: an isolated body's analyser state, including
        // its deletions, is not grafted back into the shell.)
        !self.offset_is_inside_definition_body(del_off)
    }

    /// Whether `name` is a genuine built-in `expr` math function (`sin`,
    /// `max`, …) for W123 purposes — i.e. a real name in
    /// [`tcl_syntax::expr::mathfunc`], the single shared function/version
    /// table the const-folder, the runtime, and
    /// [`Self::emit_expr_function_dialect_diagnostics`] (W002) already
    /// consult.
    ///
    /// Deliberately does **not** gate on the dialect's `expr`-grammar
    /// version ceiling the way W002 does: a function that predates the
    /// active dialect (`min(…)` under `tcl8.4`) is still a *real* name, just
    /// disabled here — exactly the same "known but disabled" split the
    /// generic registry-builtin path draws for a dialect-gated command like
    /// `dict` under `tcl8.4` (`build_w123_known_names`'s profile filter): W002
    /// explains why the call is disabled, and W123 fires alongside it since
    /// the name still doesn't dispatch to anything in *this* dialect. A
    /// dialect with no `expr` grammar base at all
    /// (`math_func_ceiling_for_dialect` returns `None`) applies no ceiling,
    /// matching W002's own "don't restrict" rule for that case.
    #[must_use]
    fn expr_mathfunc_name_known(&self, name: &str) -> bool {
        crate::tcl_expr_eval::is_known_mathfunc_in_dialect(name, self.profile)
    }

    fn unavailable_irules_mathfunc(&self, name: &str, offset: u32) -> Option<BigIpBuild> {
        if !self.profile.is_irules() {
            return None;
        }
        let release = self.library_versions.bigip_version.as_deref()?;
        if self.irule_module == Some(IruleModule::Gtm) {
            let event = self.irule_event_at(offset)?;
            let (build, outcome) = gtm_expression_function_evidence(release, event, name)?;
            return (outcome == GtmExpressionFunction::UnavailableAtEvaluation).then_some(build);
        }
        let row = expression_function_evidence(release, name)?;
        matches!(
            row.fact,
            RuntimeFact::ExpressionFunctionAvailability {
                available: false,
                ..
            }
        )
        .then_some(row.build)
    }

    /// Whether this dialect exposes `::tcl::mathfunc::*` as literal,
    /// bareword-callable commands (TIP 232, Tcl 8.5+) — see
    /// [`crate::tcl_expr_eval::mathfunc_command_wrappers_available_in_dialect`].
    #[must_use]
    fn mathfunc_command_wrappers_available(&self) -> bool {
        crate::tcl_expr_eval::mathfunc_command_wrappers_available_in_dialect(self.profile)
    }

    /// Whether byte offset `off` falls inside any recorded proc or class
    /// definition body — code there runs at *call* time, not load time.
    fn offset_is_inside_definition_body(&self, off: u32) -> bool {
        self.result.offset_is_inside_any_definition_body(off)
    }

    /// Whether byte offset `off` sits in a `TclOO` **method context** — a
    /// `method` / `constructor` / `destructor` / class-side method /
    /// `oo::objdefine method` body — the only place the `oo::Helpers`
    /// family and the per-object `my` resolve by bare name.
    ///
    /// The same scope walk the `::oo::Helpers` reference gate already uses
    /// ([`crate::analyser::scope::innermost_scope_reaches_oo_helpers`]), so
    /// the two cannot disagree about which bodies count — including the
    /// negative case both need: an `apply` lambda written inside a method
    /// body opens a `Proc` scope and therefore does *not* count (tclsh
    /// 9.0.4, inside a method: `apply {{} { link Helper }}` → `invalid
    /// command name "link"`).
    fn offset_in_oo_method_context(&self, off: u32) -> bool {
        crate::analyser::scope::innermost_scope_reaches_oo_helpers(&self.result.global_scope, off)
    }

    /// Whether `name` is a bareword some `link` call installed in the
    /// object namespace of the class whose body encloses `off`.
    ///
    /// `link NAME` / `link {NAME TARGET}` creates a real command `NAME` in
    /// the current object's namespace that dispatches `my NAME` /
    /// `my TARGET` (`TclOOLinkObjCmd`), so a later bare `NAME` call from
    /// any of that object's method bodies resolves — confirmed against
    /// tclsh 9.0.4, where `link Helper` inside a constructor makes bare
    /// `Helper` callable from every method and `namespace which -command
    /// Helper` answers `::oo::ObjN::Helper`. `ClassDef::linked_members`
    /// already records exactly those aliases for go-to-definition and
    /// hover; W123 needs the same fact or every linked bareword reads as
    /// an unknown command.
    ///
    /// Gated on the method context for the same reason the rest of the
    /// `oo::Helpers` family is: the aliases live in the object namespace,
    /// so the class body's own top level cannot see them.
    fn linked_member_resolves(&self, name: &str, off: u32) -> bool {
        if !self.offset_in_oo_method_context(off) {
            return false;
        }
        self.result
            .all_classes
            .values()
            .filter(|cd| cd.body_span.start() <= off && off < cd.body_span.end())
            .any(|cd| cd.linked_members.contains_key(name))
    }

    /// The live user-definition tier of the oracle: the tails of user
    /// procs / classes / alias targets / rename targets. A tail may match
    /// several qualified names (the same simple name in different
    /// namespaces) — a fact counts only while still live for this
    /// specific call (for procs/classes as well as aliases/rename
    /// targets: a name renamed or deleted away, with no
    /// later re-establishment, must not resolve here;
    /// [`Analyser::fact_live_for_call`] also keeps a top-level call
    /// textually before a later deletion, and a deletion recorded inside
    /// a never-triggered proc/class body, correctly resolving). Exactly
    /// one live definition proves `Must`; several stay `May` candidates —
    /// which one the call reaches depends on the namespace path (I5:
    /// never a pick by order); none defers to the later tiers.
    fn live_user_definition_knowledge(
        &self,
        known: &KnownNameTiers,
        name: &str,
        call_off: u32,
        qualified_candidates: Option<&[String]>,
    ) -> Option<BindingKnowledge> {
        let mut live: Vec<BindingTarget> = Vec::new();
        for (defs_by_tail, procedures) in [
            (&known.proc_defs_by_tail, true),
            (&known.class_defs_by_tail, false),
            (&known.alias_defs_by_tail, false),
            (&known.rename_defs_by_tail, false),
        ] {
            let targets = defs_by_tail
                .get(name)
                .into_iter()
                .flatten()
                .filter(|(qualified, fact_off)| {
                    // A redefined procedure is established by the
                    // declaration in effect at the call, not the last one.
                    let fact_off = if procedures {
                        self.result
                            .proc_def_in_effect_at(qualified, call_off)
                            .map_or(*fact_off, |def| def.name_span.start())
                    } else {
                        self.establishment_in_effect_at(qualified, call_off, *fact_off)
                    };
                    qualified_candidates.is_none_or(|candidates| {
                        candidates.contains(qualified) || crate::naming::is_dynamic_word(qualified)
                    }) && self.fact_may_be_live_for_call(qualified, fact_off, call_off)
                })
                .map(|(qualified, _)| BindingTarget::document(qualified));
            for target in targets {
                if !live.contains(&target) {
                    live.push(target);
                }
            }
        }
        match live.len() {
            0 => None,
            1 => Some(BindingKnowledge::Must(live.remove(0))),
            _ => Some(BindingKnowledge::May(live.into())),
        }
    }

    /// Whether the call at `call_off` may search the namespace of the
    /// user-written helpers of an object's member bodies (`proc
    /// ::oo::Helpers::callback`).
    fn member_helpers_are_reachable(&self, call_off: u32) -> bool {
        let covers = |span: &Span| span.start() <= call_off && call_off < span.end();
        self.helper_namespace_may_be_on_path()
            // A lambda may name the object's namespace as its own.
            || self
                .result
                .namespace_overrides
                .iter()
                .any(|(body, _)| covers(body))
            || crate::analyser::scope::runs_in_unknown_namespace(
                &self.result.global_scope,
                call_off,
            )
    }

    /// Whether some `namespace path` here is computed or names the member
    /// helpers' namespace: which namespace it applies to is not always known
    /// (`uplevel 1 {namespace path ::oo::Helpers}`).
    fn helper_namespace_may_be_on_path(&self) -> bool {
        self.result.namespace_path_history.writes().any(|write| {
            write.entries.as_ref().is_none_or(|entries| {
                entries.iter().any(|entry| {
                    let entry = crate::naming::normalise_qualified_name(entry);
                    tcl_registry::definer::TCLOO_MEMBER_BODY_NAMESPACE_PATH
                        .contains(&entry.as_str())
                })
            })
        })
    }

    /// What the user definitions say of a call of `name` at `call_off` that
    /// looks up `candidates`. Only a definition the lookup reaches proves the
    /// name. The namespace of `uplevel 1 {…}` or `namespace eval $ns {…}` may
    /// be the one that holds a definition the candidates do not name, and
    /// `uplevel` from a class definition reaches the definition commands.
    fn user_definition_knowledge(
        &self,
        known: &KnownNameTiers,
        name: &str,
        call_off: u32,
        candidates: &[String],
    ) -> Option<BindingKnowledge> {
        let reachable = (!candidates.is_empty()).then_some(candidates);
        self.live_user_definition_knowledge(known, name, call_off, reachable)
            .or_else(|| {
                crate::analyser::scope::runs_in_unknown_namespace(
                    &self.result.global_scope,
                    call_off,
                )
                .then(|| {
                    known.definition_commands.contains(name)
                        || self
                            .live_user_definition_knowledge(known, name, call_off, None)
                            .is_some()
                })
                .filter(|&reachable| reachable)
                .map(|_| BindingKnowledge::Unknown)
            })
    }

    fn math_function_document_binding(
        &self,
        known: &KnownNameTiers,
        name: &str,
        range: tcl_lexer::Span,
        candidates: &[String],
    ) -> BindingKnowledge {
        // A math call dispatches through its qualified candidates. A
        // same-named command elsewhere cannot establish its existence.
        if let Some(knowledge) =
            self.live_user_definition_knowledge(known, name, range.start(), Some(candidates))
        {
            return knowledge;
        }
        if candidates.is_empty()
            || self.extra_commands.contains(name)
            || known.stub_names.contains(name)
            || known.ensemble_cmds.contains(name)
            || candidates.iter().any(|candidate| {
                known.stub_names.contains(candidate) || self.extra_commands.contains(candidate)
            })
            || self.result.unknown_proc_info.as_ref().is_some_and(|info| {
                info.dispatch_targets.contains(name)
                    || candidates
                        .iter()
                        .any(|candidate| info.dispatch_targets.contains(candidate))
            })
            || known
                .import_pattern_tails
                .iter()
                .any(|tail| tcl_syntax::glob::string_match(tail, name))
        {
            return BindingKnowledge::Unknown;
        }
        BindingKnowledge::Absent
    }

    /// The qualified name of the built-in math function that `name` reaches at
    /// `offset`, unless it has been renamed or deleted by then.
    fn live_math_function<'n>(
        &self,
        name: &str,
        offset: u32,
        resolved_qualified_name: Option<&'n str>,
        is_mathfunc_call: bool,
    ) -> Option<&'n str> {
        resolved_qualified_name.filter(|qualified| {
            qualified.strip_prefix("::tcl::mathfunc::") == Some(name)
                && self.expr_mathfunc_name_known(name)
                && (is_mathfunc_call || self.mathfunc_command_wrappers_available())
                && !self.qualified_name_deleted_before(qualified, offset)
        })
    }

    /// What a definition in the namespaces a `TclOO` member body looks in
    /// proves about `name` at `offset`.
    fn member_helper_knowledge(
        &self,
        known: &KnownNameTiers,
        name: &str,
        offset: u32,
    ) -> Option<BindingKnowledge> {
        let helpers: Vec<String> = tcl_registry::definer::TCLOO_MEMBER_BODY_NAMESPACE_PATH
            .iter()
            .map(|namespace| format!("{namespace}::{name}"))
            .collect();
        self.live_user_definition_knowledge(known, name, offset, Some(&helpers))
            .filter(|_| self.member_helpers_are_reachable(offset))
    }

    /// The oracle's per-point answer (centralisation R-c): the
    /// [`BindingKnowledge`] for command head `name` invoked at `range`,
    /// resolved through the ordered W123 resolution paths — first match
    /// wins (see [`Self::emit_unresolved_command_diagnostics`] for the
    /// list). Under a document-wide widening every head answers
    /// [`BindingKnowledge::Unknown`]; a head no path resolves is proved
    /// [`BindingKnowledge::Absent`] — the verdict W123 fires on.
    ///
    /// `Must`/`May` targets are spec-keyed where the environment provides
    /// the binding ([`BindingTarget::Spec`] — the I4 hook licence) and
    /// document-keyed for user definitions, aliases, scoped-environment
    /// commands, and the iRules §4b interpreter-present names (which
    /// exist but carry no catalogue availability here).
    #[must_use]
    pub(crate) fn command_binding_knowledge(
        &self,
        oracle: &CommandExistenceOracle,
        name: &str,
        range: tcl_lexer::Span,
        resolved_qualified_name: Option<&str>,
        is_mathfunc_call: bool,
        resolution_candidates: &[String],
    ) -> BindingKnowledge {
        let Some(known) = oracle.known.as_ref().filter(|_| oracle.widening.is_none()) else {
            return BindingKnowledge::Unknown;
        };
        if is_mathfunc_call
            && self
                .unavailable_irules_mathfunc(name, range.start())
                .is_some()
        {
            return self.math_function_document_binding(known, name, range, resolution_candidates);
        }
        // The spec-keyed target for a registry-known name; the §4b
        // interpreter-present names are registry-known without resolving
        // under the environment, so they fall to a document target — they
        // exist, but no catalogue semantics apply here (I4).
        let generation = self.analysis_context();
        let spec_target = |spelling: &str| {
            generation
                .context()
                .resolve_spec(generation.commands(), spelling)
                .map_or_else(
                    || BindingTarget::document(spelling),
                    |spec| BindingTarget::Spec(SpecKey::new(spec)),
                )
        };
        // A built-in renamed away / deleted at an earlier offset no longer
        // resolves here — fall through to the user-defined paths below,
        // which carry any later re-binding of the name (a fresh `proc` /
        // `rename … NAME` / `interp alias`).  Calls lexically before the
        // deletion stay resolved by the registry name.
        if !is_mathfunc_call
            && known.registry_names.contains(name)
            && !self.registry_name_deleted_before(name, range.start())
            && (!known.method_context_names.contains(name)
                || self.offset_in_oo_method_context(range.start()))
        {
            return BindingKnowledge::Must(spec_target(name));
        }
        // An `expr` math-function application (`sin($x)`, `max($a, $b)`) is
        // recorded by `record_expr_function_invocations` with the *bare*
        // function word as `name` and `::tcl::mathfunc::<name>` as the
        // settled qualified name — never a bareword registry entry, unlike
        // `tcl::mathop`'s `+`/`!`. A bare `sin`/`abs`/`round`/`bool`
        // registration would misdirect *every other* consumer of the bare
        // registry-name set (an unrelated `proc abs {x} {…}` would misread
        // as "renaming a builtin") — precisely the defect `tcl::mathop`
        // deliberately avoids by leaving `max`/`min` unregistered bare (see
        // `mathop_generated.rs`). So this checks the settled qualified name
        // directly against the single shared math-function name/version
        // table (`tcl_syntax::expr::mathfunc`) — the same table
        // `emit_expr_function_dialect_diagnostics` (W002) already consults —
        // rather than the registry's bare-name set, and is gated by the same
        // deletion rule as a registry builtin: `rename ::tcl::mathfunc::sin
        // {}` breaks `expr {sin(…)}` in C Tcl (confirmed by the WASM
        // runtime's `expr_routes_through_the_command_table` test), so a call
        // after that point falls through to the user-defined paths below.
        //
        // `is_mathfunc_call` gates which of two distinct facts applies. A
        // genuine `expr` function-call site is governed by expr-grammar
        // per-function availability alone (`expr_mathfunc_name_known`) —
        // `expr {sin(1)}` is valid under an 8.4-based dialect even though
        // TIP 232 (and the `::tcl::mathfunc` *command* namespace it
        // introduced) did not land until 8.5. An *ordinary* call that
        // merely happens to resolve to the same qualified shape (a bareword
        // `sin` invoked from inside a real `::tcl::mathfunc` namespace) has
        // no such exemption — it can only be that literal command, which
        // exists only where the wrapper mechanism itself does
        // (`mathfunc_command_wrappers_available_in_dialect`). Without this
        // split, an 8.4-based dialect would wrongly resolve the latter.
        if let Some(function) = self.live_math_function(
            name,
            range.start(),
            resolved_qualified_name,
            is_mathfunc_call,
        ) {
            return BindingKnowledge::Must(spec_target(function));
        }
        // A bare name resolved relative to the call's *enclosing lexical
        // namespace* (not the global bare name checked above) may name a
        // registry command whose only registered spelling is qualified —
        // e.g. `exists`/`get` called bare from inside `proc
        // ::tcl::dict::getnull {...}` resolve to the real, separately
        // -callable `::tcl::dict::exists` / `::tcl::dict::get`, not the
        // ensemble-subcommand-only `dict exists` spec.
        // `resolution_candidates` already carries the correctly-qualified,
        // Tcl-priority-ordered candidate list for this exact call
        // (`finalise_invocation_resolutions` / `command_resolution_candidates`);
        // this reuses the same `registry_names` set already built above
        // rather than a second, namespace-blind lookup. Each candidate is
        // always fully qualified (`command_resolution_candidates`'s own
        // contract), so `qualified_name_deleted_before` — not
        // `registry_name_deleted_before`, which would double-prefix an
        // already-qualified string — pairs with the registry-membership
        // check the same way the bare-name check above already pairs
        // `registry_name_deleted_before` with `known.registry_names`
        // (a candidate that is registry-known but renamed/
        // deleted away before this call, e.g. `::tcl::mathfunc::sin` after
        // `rename ::tcl::mathfunc::sin {}`, must not resolve here either —
        // confirmed against tclsh 9.0.4).
        if let Some(candidate) = resolution_candidates.iter().find(|cand| {
            self.is_qualified_builtin(known, cand)
                && !self.qualified_name_deleted_before(cand, range.start())
        }) {
            return BindingKnowledge::Must(spec_target(candidate));
        }
        if is_mathfunc_call {
            return self.math_function_document_binding(known, name, range, resolution_candidates);
        }
        // Qualified names defer to per-namespace logic (conservative
        // abstention); `$`-interpolated / `[…]`-substituted heads are
        // W307 / W308's domain — neither is provable here.
        if name.contains("::") || name.starts_with('$') || name.starts_with('[') {
            return self.vacated_qualified_command_knowledge(
                known,
                name,
                range.start(),
                resolution_candidates,
            );
        }
        if let Some(knowledge) =
            self.user_definition_knowledge(known, name, range.start(), resolution_candidates)
        {
            return knowledge;
        }
        if let Some(knowledge) = self.member_helper_knowledge(known, name, range.start()) {
            return knowledge;
        }
        if known.ensemble_cmds.contains(name)
            || known.stub_names.contains(name)
            || super::utils::names_a_stub(&known.stub_names, resolution_candidates)
        {
            return BindingKnowledge::Must(BindingTarget::document(name));
        }
        // A bare name matching the tail of a literal `namespace import`
        // pattern resolves to the imported command (`namespace import
        // ::acme::widgets::*` makes `render_box` callable unqualified).
        // Glob semantics via `tcl_syntax::glob::string_match`, so a
        // non-glob import suppresses exactly that name.
        if known
            .import_pattern_tails
            .iter()
            .any(|tail| tcl_syntax::glob::string_match(tail, name))
        {
            // A glob import (`::acme::*`) provides an unknowable subset —
            // absence is unprovable; an exact-tail import names exactly
            // this command.
            return if known.import_pattern_tails.iter().any(|tail| tail == name) {
                BindingKnowledge::Must(BindingTarget::document(name))
            } else {
                BindingKnowledge::Unknown
            };
        }
        // User-declared extra commands (`tclLsp.extraCommands`) are known, and
        // so is what the document's `unknown` handler dispatches.
        let unknown_handler = self.result.unknown_proc_info.as_ref();
        if self.extra_commands.contains(name)
            || unknown_handler.is_some_and(|info| info.dispatch_targets.contains(name))
        {
            return BindingKnowledge::Must(BindingTarget::document(name));
        }
        // Absolute-form fallback — ``cmd`` may be defined as ``::cmd`` in
        // the global namespace. Same per-call deletion gate as the
        // proc/class tail check above: a `::cmd` renamed or
        // deleted away, with no later re-establishment, must not resolve
        // here either.
        let absolute = format!("::{name}");
        if self.global_definition_live_for_call(&absolute, range.start()) {
            return BindingKnowledge::Must(BindingTarget::document(&absolute));
        }
        // A bareword `link` installed in the enclosing object's namespace.
        if self.linked_member_resolves(name, range.start()) {
            return BindingKnowledge::Must(BindingTarget::document(name));
        }
        // A command bound by `CLASS create NAME` (or a registry
        // `defines_command_at` argument — `coroutine NAME cmd`, `interp
        // create NAME`) — later calls dispatch on a real command, not an
        // unknown. Named instances can also be found through the call's
        // namespace path even when their written creation name differs.
        if self.instance_command_exists(name, range.start()) {
            return BindingKnowledge::Must(BindingTarget::document(name));
        }
        // A bare head inside a scoped command environment (a
        // `report::defstyle` style script, …) resolves against that
        // environment's registry-declared command set — plus any sibling
        // definitions it exposes.  Registry data drives the check;
        // no command name is matched here.
        if self.is_scoped_command_resolved(name, range) {
            return BindingKnowledge::Must(BindingTarget::document(name));
        }
        // No path resolves the head: proved absent — W123's verdict.
        BindingKnowledge::Absent
    }

    fn instance_command_exists(&self, name: &str, at: u32) -> bool {
        (self.result.created_instance_commands.contains(name)
            && self.created_command_may_survive(name, at))
            || instance_command_is_established(&self.result, &self.head_identities, name, at)
    }

    /// Whether the instance command written `created` can still exist for a
    /// load-level call at `at`: false once every binding of that name has
    /// been retired (`obj destroy`, `rename obj {}`) or lost its class.
    fn created_command_may_survive(&self, created: &str, at: u32) -> bool {
        if self.offset_is_inside_definition_body(at) {
            return true;
        }
        let tail = tcl_syntax::naming::key_tail(created);
        let mut bindings = self
            .result
            .instance_command_bindings
            .iter()
            .filter(|binding| tcl_syntax::naming::key_tail(&binding.qualified_name) == tail)
            .peekable();
        bindings.peek().is_none()
            || bindings.any(|binding| {
                self.fact_may_be_live_for_call(&binding.qualified_name, binding.creation_offset, at)
                    && !self
                        .result
                        .destroyed_commands
                        .get(&binding.class_q)
                        .is_some_and(|&gone| {
                            binding.creation_offset < gone
                                && gone < at
                                && !self.offset_is_inside_definition_body(gone)
                                && !self.may_be_created_unseen(gone, at)
                        })
            })
    }

    /// A qualified head called at load level after an unconditional deletion
    /// or rename of a name it could reach: the call finds a command only
    /// through a definition, alias or rename target re-established in
    /// between, at any of its `candidates`. tclsh 8.4.20 to 9.1.0 raise
    /// `invalid command name` at `rename ::saved ::current; ::saved`, at
    /// `rename n::foo n::bar; n::foo` and at `rename ::Sample {}; ::Sample
    /// new` before the class is recreated (#973, #3116). A global `::foo` is
    /// judged after `namespace eval n {rename foo bar}` as well: the `foo` this
    /// document had was never the global one. Any other qualified head stays
    /// unknown.
    fn vacated_qualified_command_knowledge(
        &self,
        known: &KnownNameTiers,
        name: &str,
        call_off: u32,
        candidates: &[String],
    ) -> BindingKnowledge {
        if !name.contains("::") || crate::naming::is_dynamic_word(name) {
            return BindingKnowledge::Unknown;
        }
        let absolute = [name.to_owned()];
        let candidates = if name.starts_with("::") {
            &absolute[..]
        } else {
            candidates
        };
        let tail = tcl_syntax::naming::key_tail(name);
        let retired = |offsets: &Vec<u32>| {
            offsets
                .iter()
                .any(|&at| at < call_off && !self.offset_is_inside_definition_body(at))
        };
        let retired_before_call = candidates.iter().any(|candidate| {
            self.result
                .retired_commands
                .get(candidate)
                .is_some_and(retired)
        }) || (name.strip_prefix("::") == Some(tail)
            && self.result.retired_commands.iter().any(|(gone, offsets)| {
                tcl_syntax::naming::key_tail(gone) == tail && retired(offsets)
            }));
        let opaque = !retired_before_call
            || self.offset_is_inside_definition_body(call_off)
            || known.stub_names.contains(name)
            || self.extra_commands.contains(name)
            || candidates.iter().any(|candidate| {
                known.stub_names.contains(candidate)
                    || self.extra_commands.contains(candidate)
                    || self
                        .ensemble_namespaces
                        .iter()
                        .any(|ns| crate::naming::normalise_qualified_name(ns) == *candidate)
            })
            || self.result.created_instance_commands.iter().any(|created| {
                tcl_syntax::naming::key_tail(created) == tail
                    && self.created_command_may_survive(created, call_off)
            })
            || self
                .result
                .unknown_proc_info
                .as_ref()
                .is_some_and(|info| info.dispatch_targets.contains(name))
            || known
                .import_pattern_tails
                .iter()
                .any(|pattern| tcl_syntax::glob::string_match(pattern, tail));
        if opaque {
            return BindingKnowledge::Unknown;
        }
        self.live_user_definition_knowledge(known, tail, call_off, Some(candidates))
            .unwrap_or(BindingKnowledge::Absent)
    }

    /// Whether the global procedure or class `absolute` is live for a call
    /// at `call_off`, read from the procedure declaration in effect there.
    fn global_definition_live_for_call(&self, absolute: &str, call_off: u32) -> bool {
        self.result
            .proc_def_in_effect_at(absolute, call_off)
            .is_some_and(|def| {
                self.fact_may_be_live_for_call(absolute, def.name_span.start(), call_off)
            })
            || self.result.all_classes.get(absolute).is_some_and(|def| {
                let created =
                    self.establishment_in_effect_at(absolute, call_off, def.name_span.start());
                !def.via_define && self.fact_may_be_live_for_call(absolute, created, call_off)
            })
    }

    /// Walk every recorded command invocation, record the ones the oracle
    /// proves `Absent` as call sites, and (when `emit_w123`) push a W123
    /// with a "did you mean…?" suggestion.  Restores
    /// `command_invocations` on exit.
    fn emit_w123_for_invocations(&mut self, oracle: &CommandExistenceOracle, emit_w123: bool) {
        let Some(known) = oracle.known.as_ref() else {
            return;
        };
        // Pre-compute the deduplicated ``Vec<&str>`` over the
        // candidate set once, instead of rebuilding it per
        // unresolved invocation.  ``candidates`` may carry
        // duplicates because each contributor (registry / proc
        // tails / class tails / aliases / ensemble cmds /
        // stubs / unknown-proc dispatch_targets) is unioned
        // independently — dedupe via a ``HashSet`` filter
        // while preserving stable iteration order.
        let mut seen_candidate_strs: FxHashSet<&str> = FxHashSet::default();
        let candidate_strs: Vec<&str> = known
            .candidates
            .iter()
            .map(String::as_str)
            .filter(|candidate| seen_candidate_strs.insert(*candidate))
            .collect();

        // Drain so the iteration loop can mutate
        // ``self.result.diagnostics`` freely; restore at the end
        // (matches the snapshot/restore round-trip contract).
        let invocations = std::mem::take(&mut self.result.command_invocations);
        let mut suggestions = FxHashMap::default();
        let loaded_tests = self.scripts_of_loaded_tests();
        for inv in &invocations {
            let name = &inv.name;
            // An existence probe (`namespace which -command NAME`, exact
            // `info commands NAME`) asserts nothing about the name's
            // existence — reference identity and existence are orthogonal, so
            // the record never feeds W123.
            if inv.existence_probe {
                continue;
            }
            let binding = self.command_binding_knowledge(
                oracle,
                name,
                inv.range,
                inv.resolved_qualified_name.as_deref(),
                inv.is_mathfunc_call,
                &inv.resolution_candidates,
            );
            if let Some(&body) = self.result.detached_braced_body_candidates.get(&inv.range)
                && (binding == BindingKnowledge::Absent
                    || binding == BindingKnowledge::Unknown
                        && name.contains("::")
                        && !inv.resolved_user_definition
                        && !self.extra_commands.contains(name)
                        && !known.stub_names.contains(name)
                        && !self.is_scoped_command_resolved(name, inv.range))
            {
                // The normal W123 policy abstains on namespace separators
                // anywhere in a head. A braced script can contain them in an
                // argument, so use the actual literal name's resolution here.
                self.result.diagnostics.push(super::types::Diagnostic::new(
                    DiagCode::E004,
                    body,
                    "Detached braced script body after a command that requires a body",
                    Severity::Error,
                ));
                continue;
            }
            if binding != BindingKnowledge::Absent {
                continue;
            }

            // Proved absent.  Record the call site so a cross-file consumer can run
            // its arity check independently of the W123 toggle, then emit the W123
            // diagnostic unless it is disabled.
            self.result
                .unresolved_command_sites
                .push((inv.range, name.clone()));
            if !emit_w123 || lies_in(&loaded_tests, inv.range.start()) {
                continue;
            }
            if inv.is_mathfunc_call {
                let diagnostic = self.unresolved_math_function(name, inv.range);
                self.result.diagnostics.push(diagnostic);
                continue;
            }

            // Rank suggestions once per spelling against this file's fixed
            // candidates. A renamed-away builtin must not suggest itself.
            let best = *suggestions.entry(name.as_str()).or_insert_with(|| {
                crate::text::suggest_similar(
                    name,
                    candidate_strs
                        .iter()
                        .copied()
                        .filter(|candidate| *candidate != name.as_str()),
                    1,
                    crate::text::scaled_max_distance(name),
                )
                .first()
                .copied()
            });
            let mut message = format!("Unknown command '{name}'");
            let mut fixes: Vec<super::types::CodeFix> = Vec::new();
            if let Some(best) = best {
                use std::fmt::Write as _;
                let _ = write!(message, "; did you mean '{best}'?");
                fixes.push(super::types::CodeFix {
                    span: inv.range,
                    new_text: best.to_string(),
                    description: format!("Replace with '{best}'"),
                    // W123: an edit-distance guess at the intended command.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                });
            }
            self.result.diagnostics.push(
                crate::analyser::types::Diagnostic::new(
                    DiagCode::W123,
                    inv.range,
                    message,
                    Severity::Hint,
                )
                .with_fixes(fixes)
                .with_subject(super::types::DiagnosticSubject::UnresolvedCommand(
                    name.as_str().into(),
                )),
            );
        }
        self.result.command_invocations = invocations;
    }

    /// The braced words of the tests whose `test` comes from a file the
    /// document loads. That file ran a `package require`, which may define
    /// commands as one in the document may, and the test's own objects are
    /// commands too. Calls outside the tests are still judged.
    fn scripts_of_loaded_tests(&self) -> Vec<tcl_lexer::Span> {
        let loaded = |case: &&super::types::TestCase| {
            (self.registry.as_deref())
                .is_some_and(|registry| registry.has_loaded_import(&case.command))
        };
        let braced = |span: &tcl_lexer::Span| {
            self.source.as_bytes().get(span.start() as usize) == Some(&b'{')
        };
        let mut scripts: Vec<_> = (self.result.test_cases.iter().filter(loaded))
            .flat_map(|case| case.words.iter().map(|word| word.span))
            .filter(braced)
            .collect();
        scripts.sort_unstable_by_key(|span| (span.start(), std::cmp::Reverse(span.end())));
        // A test in another test's script adds no span of its own.
        scripts.dedup_by(|inner, outer| inner.start() < outer.end());
        scripts
    }

    fn unresolved_math_function(
        &self,
        name: &str,
        range: tcl_lexer::Span,
    ) -> super::types::Diagnostic {
        use std::fmt::Write as _;

        let mut message = format!("Unknown expression math function '{name}'.");
        if let Some(build) = self.unavailable_irules_mathfunc(name, range.start()) {
            if self.irule_module == Some(IruleModule::Gtm) {
                let event = self.irule_event_at(range.start()).unwrap_or_default();
                let _ = write!(
                    message,
                    " A GTM probe on BIG-IP {build} loaded successfully and this function failed at evaluation in {event}.",
                );
            } else {
                let _ = write!(
                    message,
                    " The function was unavailable at evaluation inside catch on BIG-IP {build}.",
                );
            }
        } else if self.profile.is_irules()
            && self.irule_module != Some(IruleModule::Gtm)
            && tcl_syntax::expr::mathfunc::added_in(name).is_none()
            && let Some(version) = self.library_versions.bigip_version.as_deref()
            && let Some(evidence) = evidence_for(BigIpExecutionContext::TmmIRule).find(|row| {
                row.build.release == version
                    && row.fact == RuntimeFact::UnknownExpressionFunction(ResolutionTime::RuleLoad)
            })
        {
            let _ = write!(
                message,
                " BIG-IP {} rejected an unknown expression function during rule load.",
                evidence.build,
            );
            if evidence_for(BigIpExecutionContext::TmmIRule).any(|row| {
                row.build == evidence.build
                    && row.fact
                        == RuntimeFact::CaughtUnknownExpressionFunction(ResolutionTime::Runtime)
            }) {
                message
                    .push_str(" In the follow-up, caught calls loaded and failed at evaluation.");
            }
        }
        super::types::Diagnostic::new(DiagCode::W123, range, message, Severity::Hint).with_subject(
            super::types::DiagnosticSubject::UnresolvedMathFunction(name.into()),
        )
    }

    /// Whether the bare command head `name`, invoked at `range`, resolves
    /// against a scoped command environment active at that position.
    ///
    /// A head is resolved when its call site falls inside a recorded
    /// [`ScopedBodyRegion`](super::super::types::ScopedBodyRegion) whose
    /// environment either lists `name` as one of its commands, exposes sibling
    /// definitions of that name (a previously-defined `report::defstyle`
    /// style), or accepts unknown heads outright.  Purely registry-data driven
    /// — the scoped command set lives on the definer's spec, never here.
    #[must_use]
    fn is_scoped_command_resolved(&self, name: &str, range: tcl_lexer::Span) -> bool {
        let offset = range.start();
        self.result.scoped_command_regions.iter().any(|region| {
            if !region.contains(offset) {
                return false;
            }
            let env = region.env;
            env.is_command(name)
                || env.allow_unknown_commands
                || (env.include_sibling_definitions
                    && self
                        .result
                        .scoped_sibling_defs
                        .get(env.name)
                        .is_some_and(|names| names.contains(name)))
        })
    }

    /// The commands this file asks for by name (`info commands NAME`). That
    /// needs no package, and is how a test file finds out which shell it runs
    /// in.
    fn probed_commands(&self) -> FxHashSet<&str> {
        self.result
            .command_invocations
            .iter()
            .filter(|inv| inv.existence_probe)
            .map(|inv| inv.name.as_str())
            .collect()
    }

    /// W120 — command used without a corresponding
    /// `package require`.
    ///
    /// For every command
    /// invocation whose registry spec carries a
    /// `required_package`, emit W120 (once per command name)
    /// unless that package is already imported (a
    /// `package require` / `package provide` in this file).
    /// Attaches a `CodeFix` that inserts
    /// `package require <pkg>` after the last existing
    /// `package require`, or at the top of the file.
    ///
    /// Gated off entirely when:
    /// * the dialect has no `package` command (iRules);
    /// * the file loads packages dynamically
    ///   (`has_dynamic_providers`) — the runtime set of
    ///   commands is then unknowable;
    /// * W120 is in `disabled_diagnostics`.
    pub fn emit_missing_package_require_diagnostics(
        &mut self,
        registry: &tcl_registry::CommandRegistry,
    ) {
        if self.disabled_diagnostics.contains("W120") {
            return;
        }
        // Dialects without a `package` command (e.g. iRules)
        // can't `package require`, so W120 never applies.
        if registry.get("package").is_none() {
            return;
        }
        // Dynamic providers ⇒ unknowable command set ⇒ no W120.
        if self.result.has_dynamic_providers {
            return;
        }
        let generation = self.analysis_context();

        // This is the **single-file** W120: it knows only the packages
        // required / provided *in this document*.  Workspace-level
        // refinement — resolving a `package require X` through the
        // project's `pkgIndex.tcl` files to learn what `X` (transitively)
        // pulls in, e.g. a wrapper package whose body does `package
        // require Tk` — is layered on top by the LSP server, which
        // owns the `tcl-lsp-core::package_resolver` package database and
        // the workspace/`auto_path` it was scanned from.  Keeping the
        // analyser single-file mirrors C Tcl, where the set of available
        // commands is only known after the `auto_path` is searched and the
        // `ifneeded` scripts run — knowledge the document text alone does
        // not carry.

        // Packages already available in this file: every
        // `package require` name plus every `package provide`
        // name (a file that provides a package needn't require
        // it).
        let mut imported: FxHashSet<&str> = FxHashSet::default();
        for pr in &self.result.package_requires {
            imported.insert(pr.name.as_str());
        }
        for pp in &self.result.package_provides {
            imported.insert(pp.name.as_str());
        }

        // Insertion point for the code fix: just after the last
        // `package require` line, else the top of the file.
        let insert_offset = self.package_require_insert_offset();

        // Emit once per command name, anchored at its **source-earliest**
        // invocation.  Selecting by position (rather than the first in
        // `command_invocations` iteration order) makes the result independent of
        // *how* the walk was driven — the whole-file DFS and the per-item
        // shell+graft order record invocations in different orders, but both
        // pick the same anchor here (the per-item path's `command_invocations`
        // is only sorted by `canonicalize_result_order`, which runs after this
        // emitter).  This keeps the result walk-strategy-independent, as the
        // tail already enforces for other order-sensitive collections.
        // The document's own declarations, for the shadowing gate below —
        // the same fact table the arity path's suppression is built from, so
        // the two agree about what "this file defines that command" means.
        let declared = super::validity::UserResolutionFacts::build(self);
        let mut best: HashMap<&str, &crate::signature_scan::types::SignatureCommandInvocation> =
            HashMap::new();
        let probed = self.probed_commands();
        for inv in &self.result.command_invocations {
            if inv.existence_probe {
                continue;
            }
            // Dialect-aware, not the bare `registry.get` (which ignores
            // dialect entirely and would pick an arbitrary same-name spec —
            // e.g. `link`'s 8.6-`ooutil`-gated spec even under a 9.0+
            // dialect where the unconditional core spec is the one that's
            // actually visible). Matches
            // the primitive `build_w123_known_names` already resolves
            // `registry_names` through, so a command's package-gating is
            // read from the one spec this dialect actually sees.
            let Some(spec) = generation.context().resolve_spec(registry, &inv.name) else {
                continue;
            };
            let Some(package) = spec.required_package else {
                continue;
            };
            // No `package require` brings a test shell's own commands, so a
            // file that looks for one first has done all it can.
            if tcl_registry::test_shell_of_package(package).is_some()
                && probed.contains(inv.name.as_str())
            {
                continue;
            }
            if self.is_imported_registry_command(&inv.name) {
                continue;
            }
            // A head resolved by a scoped command environment at its call
            // site is that environment's command, not the package-gated
            // registry command it happens to share a name with — `entry`
            // in a tclpkg manifest is the entry-point directive, never the
            // Tk widget, so no `package require Tk` is missing.
            if self.is_scoped_command_resolved(&inv.name, inv.range) {
                continue;
            }
            // The document defines the command itself — a `proc`, a class, an
            // `interp alias`, a static `rename` target, an ensemble, or a
            // declared stub. Then the name resolves to *that*, and no
            // `package require` is missing however the registry happens to
            // spell the same word. The real corpus case is the package's own
            // implementation file: georgtree/argparse's `proc ::argparse
            // {args}` beside its own uses was told to `package require
            // argparse` — i.e. to require the very package it is.  The
            // sibling W113 false positive on the same declaration is gated by
            // `is_package_gated_non_ambient`.
            let candidates: Vec<String> = if inv.resolution_candidates.is_empty() {
                crate::naming::bareword_resolution_candidates("", &inv.name)
            } else {
                inv.resolution_candidates.clone()
            };
            let bare = inv.name.rsplit("::").next().unwrap_or(&inv.name);
            if declared.declares_any(&candidates, bare) {
                continue;
            }
            best.entry(inv.name.as_str())
                .and_modify(|cur| {
                    if (inv.range.start(), inv.range.end()) < (cur.range.start(), cur.range.end()) {
                        *cur = inv;
                    }
                })
                .or_insert(inv);
        }
        let mut new_diags: Vec<super::types::Diagnostic> = Vec::new();
        for inv in best.values() {
            let spec = generation
                .context()
                .resolve_spec(registry, &inv.name)
                .expect("invocation selected only when registry-known");
            let pkg = spec
                .required_package
                .expect("invocation selected only when it requires a package");
            if imported.contains(pkg) {
                continue;
            }
            // A package the runtime ships ambiently (an F5 surface, an EDA
            // shell's own tool commands, or a package a loaded pack declared
            // with `ambient_package`) is part of the runtime — no
            // `package require` exists for it (§7.1 axis C).
            if generation.context().ambient_package(pkg) {
                continue;
            }
            new_diags.push(missing_package(inv, pkg, insert_offset));
        }
        self.result.diagnostics.extend(new_diags);
    }

    /// H301 — a command used *above* the `package require` that provides it.
    ///
    /// On by default.  The semantic view is position-insensitive and stays
    /// that way: a `package require` anywhere in the file makes its commands
    /// available for the whole file, because Tcl only resolves a command
    /// name when the call actually runs, so
    ///
    /// ```tcl
    /// proc later {} { csv::join {a b} }
    /// package require csv
    /// ```
    ///
    /// is correct and must not be reported as broken. What this reports is
    /// the *reading* problem: top-down, the call appears before the thing
    /// that provides it. It is a hint, it carries no fix, and it never
    /// changes what is available.
    ///
    /// Disjoint from W120 by construction: W120 fires when the package is
    /// **not** required at all, this when it **is**.
    ///
    /// Silent when:
    /// * the dialect has no `package` command, or the file loads packages
    ///   dynamically — the same two gates W120 takes;
    /// * the package is ambient (part of the runtime, so no `package
    ///   require` exists for it at all);
    /// * the file `package provide`s the package — it is the package's own
    ///   implementation, and requiring yourself first is not a rule;
    /// * every `package require` for it is conditional — inside a guarded
    ///   branch there is no unconditional "before" to be after;
    /// * H301 is in `disabled_diagnostics`.
    ///
    /// One hint per package, not per command: a package with twenty
    /// commands used above its requirement is one ordering mistake with one
    /// edit behind it, and twenty hints would be twenty ways of saying so.
    pub fn emit_package_require_ordering_hints(
        &mut self,
        registry: &tcl_registry::CommandRegistry,
    ) {
        if self.disabled_diagnostics.contains("H301") {
            return;
        }
        if registry.get("package").is_none() || self.result.has_dynamic_providers {
            return;
        }
        // The package's own implementation file requires nothing of itself.
        let provided: FxHashSet<&str> = self
            .result
            .package_provides
            .iter()
            .map(|pp| pp.name.as_str())
            .collect();

        // The earliest *unconditional* requirement per package. A
        // conditional one cannot anchor an ordering claim.
        let mut required_at: HashMap<&str, u32> = HashMap::new();
        for pr in &self.result.package_requires {
            if pr.conditional {
                continue;
            }
            required_at
                .entry(pr.name.as_str())
                .and_modify(|at| *at = (*at).min(pr.range.start()))
                .or_insert_with(|| pr.range.start());
        }
        if required_at.is_empty() {
            return;
        }
        let generation = self.analysis_context();
        let declared = super::validity::UserResolutionFacts::build(self);

        // The earliest offending invocation per package, and the command
        // name it was — the message names one command, because naming
        // twenty would not help.
        let mut earliest: HashMap<&str, (u32, tcl_lexer::Span, &str)> = HashMap::new();
        for inv in &self.result.command_invocations {
            let Some(spec) = generation.context().resolve_spec(registry, &inv.name) else {
                continue;
            };
            let Some(pkg) = spec.required_package else {
                continue;
            };
            if provided.contains(pkg) || generation.context().ambient_package(pkg) {
                continue;
            }
            let Some(&require_start) = required_at.get(pkg) else {
                continue;
            };
            if inv.range.start() >= require_start {
                continue;
            }
            // The same two suppressions W120 takes: a head a scoped command
            // environment resolved is not the package's command, and a
            // command this document defines resolves to that definition.
            if self.is_scoped_command_resolved(&inv.name, inv.range) {
                continue;
            }
            let candidates: Vec<String> = if inv.resolution_candidates.is_empty() {
                crate::naming::bareword_resolution_candidates("", &inv.name)
            } else {
                inv.resolution_candidates.clone()
            };
            let bare = inv.name.rsplit("::").next().unwrap_or(&inv.name);
            if declared.declares_any(&candidates, bare) {
                continue;
            }
            let row = (inv.range.start(), inv.range, inv.name.as_str());
            earliest
                .entry(pkg)
                .and_modify(|cur| {
                    if row.0 < cur.0 {
                        *cur = row;
                    }
                })
                .or_insert(row);
        }

        // Sorted so the emitted order does not depend on hash iteration.
        let mut rows: Vec<(&str, (u32, tcl_lexer::Span, &str))> = earliest.into_iter().collect();
        rows.sort_by_key(|(pkg, (start, _, _))| (*start, *pkg));
        let new_diags: Vec<super::types::Diagnostic> = rows
            .into_iter()
            .map(|(pkg, (_, range, name))| {
                crate::analyser::types::Diagnostic::new(
                    DiagCode::H301,
                    range,
                    format!(
                        "\"{name}\" is used above the `package require {pkg}` that provides it"
                    ),
                    Severity::Hint,
                )
            })
            .collect();
        self.result.diagnostics.extend(new_diags);
    }

    /// Byte offset at which a `package require <pkg>` line
    /// should be inserted: just past the newline after the
    /// last existing `package require`, else `0` (top of
    /// file).
    fn package_require_insert_offset(&self) -> u32 {
        let Some(last) = self
            .result
            .package_requires
            .iter()
            .max_by_key(|p| p.range.end())
        else {
            return 0;
        };
        let bytes = self.source.as_bytes();
        let mut off = last.range.end() as usize;
        while off < bytes.len() && bytes[off] != b'\n' {
            off += 1;
        }
        if off < bytes.len() {
            off += 1; // past the newline
        }
        u32::try_from(off).unwrap_or(0)
    }
}

/// Whether `at` is in one of `spans`, which are in order and apart.
fn lies_in(spans: &[tcl_lexer::Span], at: u32) -> bool {
    let after = spans.partition_point(|span| span.start() <= at);
    after > 0 && at < spans[after - 1].end()
}

#[cfg(test)]
mod require_ordering_tests {
    use crate::analyser::state::Analyser;

    /// `(code, message)` for the two package-requirement codes only — H301
    /// and the W120 it must stay disjoint from.
    fn diags(source: &str) -> Vec<(String, String)> {
        Analyser::new()
            .analyse(source, "tcl8.6")
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "H301" | "W120"))
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    fn count(source: &str, code: &str) -> usize {
        diags(source).iter().filter(|(c, _)| c == code).count()
    }

    #[test]
    fn a_command_above_its_require_is_hinted() {
        let src = "csv::join {a b}\npackage require csv\n";
        assert_eq!(count(src, "H301"), 1, "{:?}", diags(src));
        // The requirement is present, so the missing-require warning must not
        // also fire: the two are disjoint by construction.
        assert_eq!(count(src, "W120"), 0, "{:?}", diags(src));
    }

    #[test]
    fn a_command_below_its_require_is_silent() {
        let src = "package require csv\ncsv::join {a b}\n";
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    /// The semantic view is position-insensitive and stays that way: a call
    /// inside a proc body runs after the file has been sourced, so requiring
    /// at the bottom is correct Tcl. It still *reads* as out of order, which
    /// is the whole point of a hint — but W120 must not fire, because
    /// nothing is missing.
    #[test]
    fn a_deferred_call_above_its_require_is_a_hint_and_not_a_warning() {
        let src = "proc later {} { csv::join {a b} }\npackage require csv\n";
        assert_eq!(count(src, "W120"), 0, "{:?}", diags(src));
        assert_eq!(count(src, "H301"), 1, "{:?}", diags(src));
    }

    #[test]
    fn a_missing_require_stays_w120_and_is_not_also_hinted() {
        let src = "csv::join {a b}\n";
        assert_eq!(count(src, "W120"), 1, "{:?}", diags(src));
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    /// One ordering mistake, one hint — not one per command.
    #[test]
    fn many_commands_above_one_require_hint_once() {
        let src = "csv::join {a b}\ncsv::split x\ncsv::report x\npackage require csv\n";
        assert_eq!(count(src, "H301"), 1, "{:?}", diags(src));
    }

    /// The package's own implementation file requires nothing of itself.
    #[test]
    fn a_providing_file_is_silent() {
        let src = "csv::join {a b}\npackage provide csv 1.0\npackage require csv\n";
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    /// Inside a guarded branch there is no unconditional "before" to be
    /// after, so the ordering claim cannot be made.
    #[test]
    fn a_conditional_require_anchors_nothing() {
        let src = "csv::join {a b}\nif {$x} { package require csv }\n";
        assert_eq!(count(src, "H301"), 0, "{:?}", diags(src));
    }

    #[test]
    fn the_hint_is_off_when_disabled() {
        let src = "csv::join {a b}\npackage require csv\n";
        let out = Analyser::with_disabled_diagnostics(["H301".to_owned()].into_iter().collect())
            .analyse(src, "tcl8.6");
        assert!(
            !out.diagnostics.iter().any(|d| d.code.as_str() == "H301"),
            "{:?}",
            out.diagnostics
        );
    }
}
