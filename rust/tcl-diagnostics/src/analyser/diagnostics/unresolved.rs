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

//! Positioned unresolved-slot advice and package assistance diagnostics.
//!
//! W123 consumes the shared source owner's exact selected-slot presence. Its
//! suggestions may use catalogue metadata, but metadata never proves dispatch.
//! Default autoloading remains possible; custom or uncertain fallback handlers
//! suppress absence advice. After a call the walk cannot follow, a name that the
//! file writes only as a command head is absent by name. Missing-package advice
//! uses its separate surface.

use rustc_hash::FxHashSet;
use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_binding::command_binding::SourceCommandSlotPresence;
use tcl_binding::signature_scan::types::{SignatureCommandInvocation, SignatureCommandLookup};

use crate::analyser::state::Analyser;
use crate::analyser::types::Severity;

/// Advisory suggestion candidates, independent of positioned command presence.
pub(crate) struct CommandExistenceOracle {
    known: KnownNameTiers,
}

/// What [`Analyser::is_absent_by_name`] answered for each name of one pass.
struct AbsentByName<'a> {
    settled: bool,
    answers: HashMap<&'a str, bool>,
    invocations: &'a [SignatureCommandInvocation],
    registry: tcl_registry::facts::FactView<'a>,
}

struct KnownNameTiers {
    candidates: Vec<String>,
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

impl Analyser {
    /// End each `W123` whose call widens with the sentence that says so
    /// ([`widening_hint`]), decided by the fact the widening reads: the flow
    /// graph of `cu` puts the marker for a call to code the module cannot see
    /// ([`tcl_binding::command_binding::ir::SyntheticMarker::UnseenCall`]) over the call, at the top
    /// level, in a `namespace eval` body and in a procedure's own frame
    /// alike. A report whose call no marker covers — one the graph does not
    /// lower where it is written, as an `uplevel #0` body's — ends as it was.
    pub(super) fn settle_w123_widening(&mut self, cu: &tcl_unit::api::CompilationUnit) {
        if self.result.unresolved_command_sites.is_empty() {
            return;
        }
        let markers: Vec<tcl_lexer::Span> = std::iter::once(&cu.top_level)
            .chain(cu.procedures.values())
            .chain(cu.methods.values())
            .chain(cu.body_lowering_functions().map(|(_, function)| function))
            .flat_map(|unit| unit.cfg.blocks.values())
            .flat_map(|block| &block.statements)
            .filter(|statement| tcl_lowering::ssa::is_unseen_call_marker(statement))
            .map(tcl_binding::command_binding::ir::Statement::span)
            .collect();
        let widening: Vec<(tcl_lexer::Span, String)> = self
            .result
            .unresolved_command_sites
            .iter()
            .filter(|(site, _)| {
                markers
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
            // presentation-ok: joins the widening hint onto the rendered sentence.
            let joint = if diagnostic.message.ends_with('?') {
                " "
            } else {
                ". "
            };
            diagnostic.message.push_str(joint);
            diagnostic.message.push_str(&widening_hint(name));
        }
    }

    /// W123 advises that the selected callable slot is unresolved at this
    /// source point. It does not predict failure of an autoload handler.
    pub fn emit_unresolved_command_diagnostics(
        &mut self,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        if self.unresolved_commands_emitted {
            return;
        }
        self.unresolved_commands_emitted = true;
        // The W123 *diagnostic* honours `disabled_diagnostics`, but the
        // unresolved-command *call sites* are recorded regardless (below), so a
        // cross-file consumer can run its arity check independently of the W123
        // toggle. Each invocation retains its own positioned lookup evidence.
        let emit_w123 = !self.disabled_diagnostics.contains("W123");

        let oracle = self.command_existence_oracle(registry);
        self.emit_w123_for_invocations(&oracle, emit_w123, registry);
        if emit_w123 {
            self.emit_materialised_script_absences();
        }
    }

    fn emit_materialised_script_absences(&mut self) {
        for (span, name, namespace) in self
            .head_identities
            .source_bindings_ref()
            .materialised_command_absences()
        {
            if self.extra_commands.contains(&name)
                || self
                    .result
                    .stub_commands
                    .iter()
                    .any(|stub| stub.name == name)
                || self.is_workspace_declared(&name)
                || self.is_workspace_autoloaded(&name)
            {
                continue;
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W123,
                    span,
                    format!("Unresolved command '{name}' in namespace '{namespace}'"),
                    Severity::Hint,
                ));
        }
    }

    /// Build suggestions only; presence comes from the shared positioned owner.
    pub(crate) fn command_existence_oracle(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> CommandExistenceOracle {
        CommandExistenceOracle {
            known: self.build_w123_known_names(registry),
        }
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

    /// Catalogue and lexical names are candidates for a reviewed spelling fix.
    /// They provide no command-presence, namespace or implementation authority.
    fn build_w123_known_names(
        &self,
        _registry: tcl_registry::facts::FactView<'_>,
    ) -> KnownNameTiers {
        let context = self.analysis_context();
        let registry = context.commands();
        let mut candidates = registry
            .facts()
            .command_names_in_any_dialect()
            .filter(|name| {
                context
                    .context()
                    .resolve_spec(registry.facts(), name)
                    .is_some()
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        candidates.extend(self.result.all_procs.keys().cloned());
        candidates.extend(self.result.all_classes.keys().cloned());
        candidates.extend(self.result.command_aliases.keys().cloned());
        candidates.extend(self.renamed_commands.keys().cloned());
        candidates.extend(self.stub_command_names());
        candidates.extend(self.extra_commands.iter().cloned());
        candidates.sort_unstable();
        candidates.dedup();
        KnownNameTiers { candidates }
    }

    /// Whether another workspace document declares `name`, read the way the
    /// walker reads it: a relative name nothing here defines falls back to
    /// the global namespace. The site stays unresolved in this document, so
    /// cross-file navigation and arity still settle it against its provider.
    fn is_workspace_declared(&self, name: &str) -> bool {
        let (Some(workspace), Some(registry)) = (
            self.workspace_declared_commands.as_deref(),
            self.registry.as_deref(),
        ) else {
            return false;
        };
        let surface =
            tcl_registry::model::DocumentCommandSurface::new(registry.facts(), Some(workspace));
        surface.declared_command(name).is_some()
            || surface
                .declared_command(&tcl_registry::rooted_command_descriptor_label(name))
                .is_some()
    }

    /// Whether a sibling workspace file is offered to auto-load `name`: the
    /// stock `unknown` handler sources it on the absent call, as `auto_load`
    /// does from a `tclIndex` entry.
    pub(super) fn is_workspace_autoloaded(&self, name: &str) -> bool {
        let rooted = tcl_registry::rooted_command_descriptor_label(name);
        self.workspace_source_modules
            .as_deref()
            .is_some_and(|modules| {
                modules
                    .iter()
                    .any(|module| module.autoload.iter().any(|offered| offered == &rooted))
            })
    }

    /// Diagnostic-only presence from the retained positioned lookup. Presence
    /// suppresses an absence advisory without allocating a public target.
    fn command_diagnostic_slot_presence(
        &self,
        name: &str,
        range: tcl_lexer::Span,
        lookup: tcl_binding::signature_scan::types::SignatureCommandLookup,
        is_mathfunc_call: bool,
    ) -> SourceCommandSlotPresence {
        use tcl_binding::command_binding::SourceCommandSlotPresence as Presence;
        if name.starts_with('$') || name.starts_with('[') {
            return Presence::unavailable();
        }
        // Explicit assistance declarations can suppress this advisory without
        // establishing a callable implementation or donating a registry key.
        if self.extra_commands.contains(name)
            || self
                .result
                .stub_commands
                .iter()
                .any(|stub| stub.name == name)
            || self.is_scoped_command_resolved(name, range)
        {
            return Presence::unavailable();
        }
        let Some(offset) = lookup.offset(range) else {
            return Presence::unavailable();
        };
        if is_mathfunc_call {
            self.registry
                .as_deref()
                .map_or(Presence::unavailable(), |registry| {
                    self.head_identities.diagnostic_math_function_presence_at(
                        registry.facts(),
                        name,
                        offset,
                    )
                })
        } else {
            match lookup {
                tcl_binding::signature_scan::types::SignatureCommandLookup::InvocationHead => {
                    let selected = super::super::scope::selected_jim_method_body_span_at(
                        &self.result.global_scope,
                        offset,
                    )
                    .and_then(|body| {
                        self.head_identities
                            .source_bindings_ref()
                            .first_jim_method_presence_in_scope(
                                &self.source,
                                &self.resolved_analysis_input(),
                                body,
                                offset,
                            )
                    });
                    selected
                        .unwrap_or_else(|| self.head_identities.diagnostic_slot_presence_at(offset))
                }
                tcl_binding::signature_scan::types::SignatureCommandLookup::ConsumedName { .. } => self
                    .head_identities
                    .diagnostic_command_slot_presence_at(name, offset),
                tcl_binding::signature_scan::types::SignatureCommandLookup::DeferredReference
                | tcl_binding::signature_scan::types::SignatureCommandLookup::EnsembleTarget { .. }
                | tcl_binding::signature_scan::types::SignatureCommandLookup::EnsembleDispatch {
                    ..
                }
                | tcl_binding::signature_scan::types::SignatureCommandLookup::PossibleConsumedName {
                    ..
                } => Presence::unavailable(),
            }
        }
    }

    fn reported_unavailable_heads(&self) -> FxHashSet<u32> {
        // The original command-availability pass already reported these
        // authored heads, naming where the command exists (a release, a
        // package or the rule loader). A second, unresolved-command finding
        // at the same head repeats it, and they do not qualify for workspace
        // autoload advice.
        self.result
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.command_availability().is_some())
            .map(|diagnostic| diagnostic.span.start())
            .collect()
    }

    /// A selected authored class call supplies conditional source evidence.
    fn jim_call_has_source_evidence(
        &self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> bool {
        use tcl_binding::registry_invocation::source_structure::{
            source_authored_jim_call_at, trace_jim_source_option,
        };

        if invocation.lookup != SignatureCommandLookup::InvocationHead {
            return false;
        }
        let offset = invocation.range.start();
        trace_jim_source_option(
            "jim.diagnostic.call",
            source_authored_jim_call_at(&self.source, &self.result, offset),
        )
        .is_some_and(|call| {
            #[cfg(debug_assertions)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_JIM_SOURCE_OWNER").is_some() {
                eprintln!(
                    "JIM_SOURCE_OWNER stage=jim.diagnostic.obligations offset={offset} obligations={:?}",
                    call.obligations()
                );
            }
            !call.has_earlier_unknown_mutations()
        })
    }

    /// Whether the call names an object that a package's constructor made:
    /// `::struct::graph g`, `g nodes`. No proof follows the package's code.
    fn is_package_object(
        &self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> bool {
        invocation.lookup == SignatureCommandLookup::InvocationHead
            && tcl_binding::registry_invocation::source_structure::source_registered_instance_words_at(
                &self.source,
                &self.result,
                invocation.range.start(),
            )
            .is_some()
    }

    /// E004 for a braced word that is really the script the command before it
    /// needs. A script's arguments can hold `::`, which leaves the whole word
    /// undecided as a command name.
    fn report_detached_braced_body(
        &mut self,
        inv: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
        presence: &tcl_core_types::Knowledge<()>,
    ) -> bool {
        let Some(&body) = self.result.detached_braced_bodies.get(&inv.range) else {
            return false;
        };
        let undecided = matches!(presence, tcl_core_types::Knowledge::Unknown(_))
            && tcl_syntax::naming::is_qualified(inv.name.as_bytes())
            && !inv.resolved_user_definition
            && !self.is_workspace_declared(&inv.name);
        if *presence != tcl_core_types::Knowledge::Absent && !undecided {
            return false;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::E004,
                body,
                "Detached braced script body after a command that requires a body",
                Severity::Error,
            ));
        true
    }

    /// Whether every command of this file comes from the file itself or from
    /// the registry: nothing loads other code or answers unknown names. Jim's
    /// references and class procedures make commands that no name shows.
    pub(super) fn names_are_settled(&self) -> bool {
        self.profile.runtime_core_family() != Some(tcl_dialect::model::Family::Jim)
            && !["auto_index", "namespace unknown"]
                .iter()
                .any(|resolver| self.source.contains(resolver))
            && self.result.package_requires.is_empty()
            && self.result.source_targets.is_empty()
            && !self.result.has_dynamic_providers
            && self.result.unknown_proc_info.is_none()
    }

    /// Whether an import from a computed namespace, or from one of which this
    /// file declares nothing, has a pattern that takes in `name`.
    fn may_be_imported(&self, name: &str) -> bool {
        self.result.namespace_imports.iter().any(|import| {
            import.source.as_ref().is_none_or(|source| {
                tcl_syntax::glob::string_match(&source.tail_pattern, name)
                    && !self
                        .result
                        .all_procs
                        .keys()
                        .chain(self.result.all_classes.keys())
                        .any(|declared| {
                            let (holder, _) = tcl_syntax::naming::key_holder_and_tail(declared);
                            tcl_registry::rooted_command_descriptor_label(holder)
                                == tcl_registry::rooted_command_descriptor_label(&source.namespace)
                        })
            })
        })
    }

    /// Whether nothing in the file can give `name` a command. It serves the
    /// calls after one that the walk cannot follow, such as `after` or
    /// `coroutine`. A name that the file writes anywhere but as a command head
    /// may be created there.
    fn is_absent_by_name(
        &self,
        name: &str,
        invocations: &[SignatureCommandInvocation],
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        // `sin` and `eq` are commands inside `::tcl::mathfunc` and
        // `::tcl::mathop`, which a caller may be in.
        if !name.bytes().all(word)
            || registry.math_function_spec(name, self.profile).is_some()
            || registry.get(&format!("::tcl::mathop::{name}")).is_some()
            || self.extra_commands.contains(name)
            || self
                .result
                .stub_commands
                .iter()
                .any(|stub| stub.name == name)
            || (registry.known_in_any_dialect(name) || registry.get(name).is_some())
                && !self.profile_lacks(name, registry)
        {
            return false;
        }
        let source = self.source.as_bytes();
        let written = self
            .source
            .match_indices(name)
            .filter(|(at, _)| {
                (*at == 0 || !word(source[at - 1]))
                    && source.get(at + name.len()).is_none_or(|next| !word(*next))
            })
            .count();
        let called = invocations
            .iter()
            .filter(|call| {
                call.name == name && call.lookup == SignatureCommandLookup::InvocationHead
            })
            .map(|call| call.range)
            .collect::<HashSet<_>>()
            .len();
        written == called
    }

    /// Whether the catalogue has `name` only for other profiles, and no
    /// package adds it to this one: `lmap` in an iApp.
    fn profile_lacks(&self, name: &str, registry: tcl_registry::facts::FactView<'_>) -> bool {
        self.analysis_context()
            .context()
            .resolve_spec(registry, name)
            .is_none()
            && registry
                .get(name)
                .is_none_or(|spec| spec.required_package.is_none() && spec.tcllib_package.is_none())
    }

    /// Whether no command answers `inv`, by proof or, where the proof is
    /// open and the file changes no names, by the names it writes.
    fn calls_an_absent_command<'a, T>(
        &self,
        inv: &'a SignatureCommandInvocation,
        presence: &tcl_core_types::Knowledge<T>,
        by_name: &mut AbsentByName<'a>,
    ) -> bool {
        let name = &inv.name;
        let absent = match presence {
            tcl_core_types::Knowledge::Absent => true,
            tcl_core_types::Knowledge::Unknown(_) => {
                let (invocations, registry) = (by_name.invocations, by_name.registry);
                by_name.settled
                    && inv.lookup == SignatureCommandLookup::InvocationHead
                    && !inv.is_mathfunc_call
                    && !inv.resolved_user_definition
                    && !self.is_scoped_command_resolved(name, inv.range)
                    && !self.load_creation_proved_unreached(name, inv.range.start())
                    && *by_name
                        .answers
                        .entry(name.as_str())
                        .or_insert_with(|| self.is_absent_by_name(name, invocations, registry))
            }
            _ => false,
        };
        absent
            && !self.is_package_object(inv)
            && !self.may_be_imported(name)
            && !self.calls_own_class(name, inv.range.start())
    }

    /// Walk every recorded command invocation, record the ones the oracle
    /// proves `Absent` as call sites, and (when `emit_w123`) push a W123
    /// with a "did you mean…?" suggestion.  Restores
    /// `command_invocations` on exit.
    fn emit_w123_for_invocations(
        &mut self,
        oracle: &CommandExistenceOracle,
        emit_w123: bool,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let known = &oracle.known;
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

        let disabled_heads = self.reported_unavailable_heads();
        // Drain so the iteration loop can mutate
        // ``self.result.diagnostics`` freely; restore at the end
        // (matches the snapshot/restore round-trip contract).
        let invocations = std::mem::take(&mut self.result.command_invocations);
        #[cfg(debug_assertions)]
        self.trace_unresolved_math_invocations(&invocations);
        let mut by_name = AbsentByName {
            settled: self.names_are_settled(),
            answers: HashMap::new(),
            invocations: &invocations,
            registry,
        };
        for inv in &invocations {
            let name = &inv.name;
            // An existence probe (`namespace which -command NAME`, exact
            // `info commands NAME`) asserts nothing about the name's
            // existence — reference identity and existence are orthogonal, so
            // the record never feeds W123.
            if inv.existence_probe
                || (inv.lookup == SignatureCommandLookup::InvocationHead
                    && disabled_heads.contains(&inv.range.start()))
            {
                continue;
            }
            if self.jim_call_has_source_evidence(inv) {
                continue;
            }
            if emit_w123 {
                self.emit_deleted_alias_target(inv);
            }
            // Only diagnostic-purpose selected-slot absence feeds W123.
            let presence = self
                .command_diagnostic_slot_presence(name, inv.range, inv.lookup, inv.is_mathfunc_call)
                .knowledge;
            if self.report_detached_braced_body(inv, &presence) {
                continue;
            }
            if !self.calls_an_absent_command(inv, &presence, &mut by_name) {
                continue;
            }

            // A missing selected slot can still be serviced by autoloading.
            // Cross-file assistance may supply a declaration for this site.
            self.result
                .unresolved_command_sites
                .push((inv.range, name.clone()));
            if !emit_w123
                || !inv.is_mathfunc_call
                    && (self.is_workspace_declared(name) || self.is_workspace_autoloaded(name))
            {
                continue;
            }

            let subject = self.unresolved_source_subject(inv, registry);
            let original_name = subject.as_ref().and_then(|subject| match subject {
                super::super::DiagnosticSubject::UnresolvedCommand(subject) => {
                    Some(subject.reporting_name())
                }
                super::super::DiagnosticSubject::UnresolvedMathFunction(subject) => {
                    Some(subject.reporting_name())
                }
                _ => None,
            });
            // "Did you mean…?" suggestion via edit distance (max 1
            // suggestion, budget scaled to the name's length so a short
            // typo can't match an unrelated short command).
            // ``candidate_strs`` was
            // deduplicated above so every name in it is unique;
            // copying the slice per invocation is cheap (Vec of
            // ``&str`` references).  The name itself is excluded — a
            // renamed-away builtin is still in the registry candidate set,
            // and suggesting the very name that no longer resolves would be
            // a self-referential fix.
            let suggestions = original_name.map_or_default(|name| {
                tcl_source::text::suggest_similar(
                    name,
                    candidate_strs
                        .iter()
                        .copied()
                        .filter(|candidate| *candidate != name),
                    1,
                    tcl_source::text::scaled_max_distance(name),
                )
            });
            let mut message = format!("Unresolved command '{name}' at this source point");
            let mut fixes: Vec<tcl_model::diagnostic::CodeFix> = Vec::new();
            if let Some(best) = suggestions.first() {
                use std::fmt::Write as _;
                let _ = write!(message, "; did you mean '{best}'?");
                if let Some(fix) = subject.as_ref().and_then(|subject| {
                    original_command_suggestion_fix(subject, best, self.file_lexer_config())
                }) {
                    fixes.push(fix);
                }
            }
            let mut diagnostic = crate::analyser::types::Diagnostic::new(
                DiagCode::W123,
                inv.range,
                message,
                Severity::Hint,
            )
            .with_fixes(fixes);
            if let Some(subject) = subject {
                diagnostic = diagnostic.with_subject(subject);
            }
            self.result.diagnostics.push(diagnostic);
        }
        self.result.command_invocations = invocations;
    }

    fn emit_deleted_alias_target(
        &mut self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) {
        if invocation.lookup != SignatureCommandLookup::InvocationHead
            || invocation.is_mathfunc_call
        {
            return;
        }
        let binding = self
            .head_identities
            .invocation_at_source("", invocation.range.start());
        let Some(target) = binding.deleted_alias_target() else {
            return;
        };
        let Ok(target) = target.try_utf8() else {
            return;
        };
        if self.is_workspace_declared(target) || self.is_workspace_autoloaded(target) {
            return;
        }
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::W123,
                invocation.range,
                format!(
                    "Alias '{}' targets removed command '{target}'",
                    invocation.name
                ),
                Severity::Hint,
            ));
    }

    #[cfg(debug_assertions)]
    fn trace_unresolved_math_invocations(&self, invocations: &[SignatureCommandInvocation]) {
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_MATH_SUBJECT").is_some() {
            for invocation in invocations {
                eprintln!(
                    "ORIGINAL_MATH_SUBJECT stage=diagnostic-invocation name={:?} range={:?} math={} knowledge={:?}",
                    invocation.name,
                    invocation.range,
                    invocation.is_mathfunc_call,
                    self.command_diagnostic_slot_presence(
                        &invocation.name,
                        invocation.range,
                        invocation.lookup,
                        invocation.is_mathfunc_call
                    )
                );
            }
        }
    }

    fn unresolved_source_subject(
        &self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<super::super::DiagnosticSubject> {
        use super::super::{DiagnosticSubject, SourceUnresolvedMathFunctionSubject};
        let offset = invocation.lookup.offset(invocation.range)?;
        if invocation.is_mathfunc_call {
            let image = self.head_identities.original_source_image()?;
            let config = self.file_lexer_config();
            let mut occurrences = self
                .head_identities
                .source_bindings_ref()
                .original_math_functions_in_source(registry, image, config, invocation.range)
                .into_iter()
                .filter(|occurrence| occurrence.span() == invocation.range);
            let occurrence = occurrences.next()?;
            if !occurrences.all(|other| other == occurrence) {
                return None;
            }
            let subject = SourceUnresolvedMathFunctionSubject::from_original_occurrence(
                occurrence,
                invocation,
                image,
                config,
                registry,
                self.head_identities.diagnostic_math_function_presence_at(
                    registry,
                    &invocation.name,
                    offset,
                ),
            )?;
            return Some(DiagnosticSubject::UnresolvedMathFunction(
                std::sync::Arc::new(subject),
            ));
        }
        let subject = super::super::SourceUnresolvedCommandSubject::from_original_invocation(
            self.head_identities.invocation_at_source("", offset),
            invocation,
            self.file_lexer_config(),
            self.word_rules(),
            self.declaration_name_policy()?,
        )?;
        Some(DiagnosticSubject::UnresolvedCommand(std::sync::Arc::new(
            subject,
        )))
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
    ///
    /// A `TclOO` method body is the other such environment: `my` and its
    /// siblings exist there and nowhere else.
    #[must_use]
    fn is_scoped_command_resolved(&self, name: &str, range: tcl_lexer::Span) -> bool {
        let offset = range.start();
        let method_context = self
            .registry
            .as_deref()
            .is_some_and(|registry| registry.resolves_only_in_method_context(name))
            && super::super::scope::innermost_scope_reaches_oo_helpers(
                &self.result.global_scope,
                offset,
            );
        if method_context {
            return true;
        }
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

    /// Whether `name` at `offset` is a command of a scoped environment, which
    /// hides the builtin of that name: `package` in a `tclpkg.tcl` manifest.
    pub(in crate::analyser) fn runs_scoped_command(&self, name: &str, offset: u32) -> bool {
        self.result
            .scoped_command_regions
            .iter()
            .any(|region| region.contains(offset) && region.env.is_command(name))
    }

    /// Whether the file's own environment, chosen by its name, has `name`.
    pub(in crate::analyser) fn runs_file_scoped_command(&self, name: &str) -> bool {
        self.file_path
            .as_deref()
            .and_then(tcl_registry::scoped::file_scope_env)
            .is_some_and(|env| env.is_command(name))
    }

    /// Original source selections for package advice, using immutable whole
    /// vectors and current full context rather than invocation reporting names.
    fn original_package_advice_invocations(
        &self,
    ) -> Vec<super::super::diagnostic_registry::OriginalDiagnosticInvocation> {
        // naming.diagnostic.original-package-source-advice
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-package-source-advice.md
        use tcl_binding::signature_scan::types::SignatureCommandLookup;
        let context = self.analysis_context();
        let mut offsets = HashSet::new();
        self.result
            .command_invocations
            .iter()
            .filter(|invocation| {
                !invocation.existence_probe
                    && !invocation.is_mathfunc_call
                    && invocation.lookup == SignatureCommandLookup::InvocationHead
                    && !self.runs_scoped_command(&invocation.name, invocation.range.start())
            })
            .filter_map(|invocation| invocation.lookup.offset(invocation.range))
            .filter(|offset| offsets.insert(*offset))
            .filter_map(|offset| {
                tcl_binding::registry_invocation::source_structure::source_registry_words_at(
                    &self.source,
                    &self.result,
                    offset,
                )
            })
            .filter_map(|words| {
                super::super::diagnostic_registry::OriginalDiagnosticInvocation::new(
                    words,
                    std::sync::Arc::clone(&context),
                )
            })
            .collect()
    }

    fn source_package_references(
        &self,
        invocations: &[super::super::diagnostic_registry::OriginalDiagnosticInvocation],
    ) -> Vec<(
        tcl_binding::registry_invocation::source_structure::OriginalSourcePackageReference,
        bool,
    )> {
        invocations
            .iter()
            .filter_map(|original| {
                let reference = original.words().package_reference(original.context())?;
                let head = original.head();
                let token_start = head.tokens().first()?.span.start();
                let unconditional =
                    self.result.package_requires.iter().any(|require| {
                        !require.conditional && require.range.start() == token_start
                    });
                Some((reference, unconditional))
            })
            .collect()
    }

    /// Missing package source advice for an authentically selected descriptor.
    /// It never claims installation, loading or eventual callable presence.
    pub fn emit_missing_package_require_diagnostics(
        &mut self,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        if self.disabled_diagnostics.contains("W120") || self.result.has_unresolved_provider_effects
        {
            return;
        }
        let generation = self.analysis_context();
        if generation
            .context()
            .resolve_spec(registry, "package")
            .is_none()
        {
            return;
        }
        let invocations = self.original_package_advice_invocations();
        let references = self.source_package_references(&invocations);
        let insert_offset =
            tcl_binding::registry_invocation::source_structure::original_package_require_insert_offset(
                &self.source,
                &self.result,
            );
        let mut best = HashMap::new();
        for original in &invocations {
            let Some(package) = original
                .with_schema(super::super::diagnostic_registry::source_descriptors)
                .and_then(|descriptors| descriptors.command.required_package)
            else {
                continue;
            };
            if !package.is_ascii()
                || generation.context().ambient_package(package)
                || references
                    .iter()
                    .any(|(reference, _)| reference.matches_package_descriptor(package))
            {
                continue;
            }
            best.entry(original.command()).and_modify(|current: &mut &super::super::diagnostic_registry::OriginalDiagnosticInvocation| {
                if original.head().span().start() < current.head().span().start() { *current = original; }
            }).or_insert(original);
        }
        let mut rows = best.into_values().collect::<Vec<_>>();
        rows.sort_by_key(|original| original.head().span().start());
        for original in rows {
            let Some(subject) = original.subject(
                super::super::RegistrySourceDiagnosticKind::PackageRequirement,
                None,
            ) else {
                continue;
            };
            let super::super::DiagnosticSubject::RegistrySource(selected) = &subject else {
                continue;
            };
            let Some(package) = selected.required_package() else {
                continue;
            };
            let Some(name) = self.source.get(original.head().span().as_range()) else {
                continue;
            };
            let mut diagnostic = super::types::Diagnostic::new(
                DiagCode::W120,
                original.head().span(),
                format!("\"{name}\" requires `package require {package}`"),
                Severity::Warning,
            )
            .with_subject(subject);
            // A metadata package label cannot manufacture a Native source
            // spelling. Only the retained original naming recipe supplies one.
            if let Some((atom, insert_offset)) = diagnostic
                .required_package_key()
                .and_then(|key| key.manifest_atom(self.lexer_config()))
                .zip(insert_offset)
            {
                diagnostic.fixes.push(tcl_model::diagnostic::CodeFix {
                    span: tcl_lexer::Span::new(insert_offset, insert_offset),
                    new_text: format!(
                        "{}package require {atom}\n",
                        package_insert_separator(&self.source, insert_offset)
                    ),
                    description: format!("Add 'package require {package}'"),
                    safety: tcl_model::diagnostic::FixSafety::BehaviourHardening,
                });
            }
            self.result.diagnostics.push(diagnostic);
        }
    }

    /// Source reading order for a genuine selected package command relative
    /// to an authenticated unconditional requirement. Deferred body advice
    /// retains its own source applicability; no executed ordering is asserted.
    pub fn emit_package_require_ordering_hints(
        &mut self,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        use tcl_registry::source_navigation::SourcePackageReferenceKind as Kind;
        if self.disabled_diagnostics.contains("H301") || self.result.has_dynamic_providers {
            return;
        }
        let generation = self.analysis_context();
        if generation
            .context()
            .resolve_spec(registry, "package")
            .is_none()
        {
            return;
        }
        let invocations = self.original_package_advice_invocations();
        let references = self.source_package_references(&invocations);
        let mut earliest = HashMap::new();
        for original in &invocations {
            let Some(package) = original
                .with_schema(super::super::diagnostic_registry::source_descriptors)
                .and_then(|descriptors| descriptors.command.required_package)
            else {
                continue;
            };
            if !package.is_ascii()
                || generation.context().ambient_package(package)
                || references.iter().any(|(reference, _)| {
                    reference.kind() == Kind::Provide
                        && reference.matches_package_descriptor(package)
                })
            {
                continue;
            }
            let require_start = references
                .iter()
                .filter(|(reference, unconditional)| {
                    *unconditional
                        && reference.kind() == Kind::Require
                        && reference.matches_package_descriptor(package)
                })
                .filter_map(|(reference, _)| {
                    reference
                        .words()
                        .head_source()?
                        .word()
                        .map(|word| word.span().start())
                })
                .min();
            if require_start.is_none_or(|start| original.head().span().start() >= start) {
                continue;
            }
            earliest.entry(package).and_modify(|current: &mut &super::super::diagnostic_registry::OriginalDiagnosticInvocation| {
                if original.head().span().start() < current.head().span().start() { *current = original; }
            }).or_insert(original);
        }
        let mut rows = earliest.into_iter().collect::<Vec<_>>();
        rows.sort_by_key(|(package, original)| (original.head().span().start(), *package));
        for (package, original) in rows {
            let Some(subject) = original.subject(
                super::super::RegistrySourceDiagnosticKind::PackageOrdering,
                None,
            ) else {
                continue;
            };
            let Some(name) = self.source.get(original.head().span().as_range()) else {
                continue;
            };
            self.result.diagnostics.push(
                super::types::Diagnostic::new(
                    DiagCode::H301,
                    original.head().span(),
                    format!(
                        "\"{name}\" is used above the `package require {package}` that provides it"
                    ),
                    Severity::Hint,
                )
                .with_subject(subject),
            );
        }
    }
}

fn package_insert_separator(source: &str, offset: u32) -> &'static str {
    if usize::try_from(offset).ok() == Some(source.len())
        && !source.is_empty()
        && !source.ends_with('\n')
    {
        "\n"
    } else {
        ""
    }
}

/// A reviewed metadata suggestion gains only faithful source spelling, never
/// command presence. Native lexical ownership supplies the whole replacement
/// extent and string recipe; expression identifiers remain a separate grammar.
fn original_command_suggestion_fix(
    subject: &super::super::DiagnosticSubject,
    candidate: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<tcl_model::diagnostic::CodeFix> {
    // naming.diagnostic.original-command-suggestion-source
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-suggestion-source.md
    let super::super::DiagnosticSubject::UnresolvedCommand(subject) = subject else {
        return None;
    };
    let original = subject.name_input().original_word();
    (candidate.is_ascii() && original.config() == config).then_some(())?;
    let quoted = tcl_syntax::backslash::native_literal_source_word(
        candidate.as_bytes(),
        original.image().channel(),
        config,
        subject.name_input().policy().string_protocol(),
    )?;
    let safe_atom = !candidate.is_empty()
        && !candidate.bytes().any(|byte| {
            byte.is_ascii_whitespace()
                || byte.is_ascii_control()
                || matches!(
                    byte,
                    b';' | b'$' | b'[' | b']' | b'{' | b'}' | b'"' | b'\\' | b'#'
                )
        });
    Some(tcl_model::diagnostic::CodeFix {
        span: original.span(),
        new_text: if safe_atom {
            candidate.to_owned()
        } else {
            quoted
        },
        description: format!("Replace with '{candidate}'"),
        safety: tcl_model::diagnostic::FixSafety::RequiresReview,
    })
}
