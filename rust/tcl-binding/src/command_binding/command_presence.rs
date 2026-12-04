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

//! Selected-slot presence, independently of missing-command fallback execution.

use super::{
    BTreeSet, MayBinding, ModuleCommandBindings, SourceCommandBindings, SourceInvocationBinding,
};

/// Closed slot knowledge in the shared naming-answer vocabulary.
/// A proved slot does not prove its occupant or successful execution.
pub type SourceCommandSlotPresence = tcl_core_types::Answer<()>;

fn trace_jim_diagnostic_presence(
    offset: u32,
    branch: &str,
    presence: SourceCommandSlotPresence,
) -> SourceCommandSlotPresence {
    #[cfg(debug_assertions)]
    if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_JIM_SOURCE_OWNER").is_some() {
        eprintln!(
            "JIM_SOURCE_OWNER stage=jim.diagnostic.presence_return offset={offset} branch={branch} presence={presence:?}"
        );
    }
    #[cfg(not(debug_assertions))]
    let _ = (offset, branch);
    presence
}

impl SourceCommandBindings {
    /// Diagnostic presence from actual reached operands, or a separately sealed
    /// original source lookup when no reached observation exists. Actual unknown
    /// observations always win. Fixed tables and conditional source lookup supply
    /// no registration, completion, runtime token or compiler authority.
    pub fn diagnostic_math_function_presence_at(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        function: &str,
        offset: u32,
    ) -> SourceCommandSlotPresence {
        // Proof: naming.expression.original-function-navigation
        // docs/design/analysis/name-resolution-proofs/original-function-navigation.md
        let Some(origin) = self.root_origin.as_ref() else {
            return SourceCommandSlotPresence::unavailable();
        };
        if let Some(presence) =
            self.fixed_math_diagnostic_presence
                .get(&(origin.clone(), offset, function.to_owned()))
        {
            return presence.clone();
        }
        // The original expression owner joins reached snapshots through its
        // sealed implicit-function name. A written-head presence query cannot
        // answer for this producer; incomplete reached snapshots still refuse.
        let Some(config) = self.lexer_config else {
            return SourceCommandSlotPresence::unavailable();
        };
        let Some(end) = u32::try_from(function.len())
            .ok()
            .and_then(|length| offset.checked_add(length))
        else {
            return SourceCommandSlotPresence::unavailable();
        };
        let mut original = self
            .original_math_functions_in_source(
                registry,
                origin.source_image(),
                config,
                tcl_lexer::Span::new(offset, end),
            )
            .into_iter()
            .filter(|occurrence| {
                occurrence.span().start() == offset && occurrence.bytes() == function.as_bytes()
            });
        let Some(first) = original.next() else {
            return SourceCommandSlotPresence::unavailable();
        };
        if !original.all(|other| other == first) {
            return SourceCommandSlotPresence::unavailable();
        }
        first.diagnostic_presence()
    }

    pub(super) fn record_fixed_math_diagnostic_presence(
        &mut self,
        function: &str,
        site: u32,
        state: &ModuleCommandBindings,
    ) {
        use SourceCommandSlotPresence as Presence;
        use tcl_runtime_api::native_compilation::NativeMathFunctionResolution as Resolution;
        let Some(origin) = &state.current_source_origin else {
            return;
        };
        let presence = if state.opaque_domain {
            Presence::unavailable()
        } else if let Some(entry) = &state.baseline.native_entry {
            entry
                .math_functions
                .as_ref()
                .map_or(Presence::unavailable(), |table| {
                    match table.lookup(function) {
                        Resolution::Present(_) => Presence::present(),
                        Resolution::Absent => Presence::absent(),
                        Resolution::Unknown => Presence::unavailable(),
                    }
                })
        } else {
            state
                .baseline
                .dialect
                .and_then(|dialect| {
                    tcl_registry::mathfunc::fresh_fixed_function_presence(dialect, function)
                })
                .map_or(Presence::unavailable(), |present| {
                    if present {
                        Presence::present()
                    } else {
                        Presence::absent()
                    }
                })
        };
        self.fixed_math_diagnostic_presence
            .entry((origin.clone(), site, function.to_owned()))
            .and_modify(|previous| {
                if *previous != presence {
                    *previous = Presence::unavailable();
                }
            })
            .or_insert(presence);
    }

    /// Diagnostic assistance at an exact offset in the retained document
    /// origin. Separate future worlds can provide advice but never execution
    /// authority. Derived/loaded source offsets cannot alias document offsets.
    pub fn diagnostic_slot_presence_at(&self, offset: u32) -> SourceCommandSlotPresence {
        self.diagnostic_command_presence(None, offset)
    }

    /// Diagnostic presence of a name consumed by an actual command at `offset`.
    /// The referenced name is looked up in the post-argv immutable world, not
    /// at its written argument span. Future entry worlds remain independent.
    pub fn diagnostic_command_slot_presence_at(
        &self,
        name: &str,
        offset: u32,
    ) -> SourceCommandSlotPresence {
        self.diagnostic_command_presence(Some(name), offset)
    }

    fn diagnostic_command_presence(
        &self,
        name: Option<&str>,
        offset: u32,
    ) -> SourceCommandSlotPresence {
        let select = |binding: &SourceInvocationBinding| {
            name.map_or_else(
                || binding.selected_slot_diagnostic_presence(),
                |name| {
                    binding
                        .lookup_command_word(name)
                        .selected_slot_diagnostic_presence()
                },
            )
        };
        let actual = self.invocation_at_source("", offset);
        #[cfg(debug_assertions)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_JIM_SOURCE_OWNER").is_some() {
            eprintln!(
                "JIM_SOURCE_OWNER stage=jim.diagnostic.presence_entry offset={offset} consumed_name={} actual_snapshot={}",
                name.is_some(),
                actual.lookup_state.is_some(),
            );
        }
        if actual.lookup_state.is_some() {
            return trace_jim_diagnostic_presence(offset, "actual", select(&actual));
        }
        let mut advice = None;
        for future in self.future_body_inventories() {
            if self.root_origin.as_ref() != Some(&future.source().origin) {
                continue;
            }
            let Some(binding) = future.invocation_at(offset) else {
                continue;
            };
            let selected = trace_jim_diagnostic_presence(offset, "future", select(&binding));
            advice = Some(match advice {
                None => selected,
                Some(previous) if previous == selected => previous,
                Some(previous) if previous.is_unknown() => previous,
                Some(_) if selected == SourceCommandSlotPresence::unavailable() => selected,
                Some(_) => SourceCommandSlotPresence::conditional(),
            });
        }
        trace_jim_diagnostic_presence(
            offset,
            "combined",
            advice.unwrap_or(SourceCommandSlotPresence::unavailable()),
        )
    }
}

impl SourceInvocationBinding {
    /// Missing terminal through an actually selected interpreter alias.
    /// This advice is independent of occupancy of the invoked alias slot.
    #[must_use]
    pub fn deleted_alias_target(&self) -> Option<tcl_core_types::NameBytes> {
        if !self.may_be_absent {
            return None;
        }
        let input = self.original_recorded_head_name_input()?;
        self.lookup_state
            .as_ref()?
            .state
            .original_deleted_alias_target(&input, self.lookup_namespace_key.clone())
    }

    /// Actual complete Logical advice input selected at this lookup's entry.
    /// Its absence cannot be repaired from a source site or reporting label.
    #[must_use]
    pub fn logical_source_name_advice_input(
        &self,
    ) -> Option<&tcl_model::input::ResolvedAnalysisInput> {
        self.lookup_state
            .as_ref()?
            .state
            .logical_source_name_advice_input()
    }

    /// Diagnostic-only slot advice. An absent slot is actionable only when
    /// the fallback remains the explicit initial handler or is itself absent.
    /// This does not prove that the initial autoload handler will fail.
    pub fn selected_slot_diagnostic_presence(&self) -> SourceCommandSlotPresence {
        if self.invocation_site().is_some()
            && crate::registry_invocation::source_structure::trace_jim_source_option(
                "jim.diagnostic.logical_input",
                self.logical_source_name_advice_input(),
            )
            .is_none()
        {
            return self.original_selected_slot_diagnostic_presence();
        }
        let presence = self.selected_slot_presence();
        if presence.knowledge != tcl_core_types::Knowledge::Absent {
            return presence;
        }
        if matches!(
            self.native_compilation_selection(),
            tcl_registry::native_compilation::NativeCompilationSelection::Inline { .. }
        ) && self.proved_execution_target().is_some()
        {
            return SourceCommandSlotPresence::unavailable();
        }
        let Some(snapshot) = self.lookup_state.as_ref() else {
            return SourceCommandSlotPresence::unavailable();
        };
        let state = &snapshot.state;
        let Some(head) = self.lookup_word.as_deref() else {
            return SourceCommandSlotPresence::unavailable();
        };
        if !state.has_retained_diagnostic_qualifier(head, &self.lookup_namespace_key) {
            return SourceCommandSlotPresence::unavailable();
        }
        if state
            .unknown_lookup_namespaces
            .contains(&self.lookup_namespace_key)
            || state
                .namespace_unknown_handlers
                .contains(&self.lookup_namespace_key)
        {
            return SourceCommandSlotPresence::unavailable();
        }
        let handlers = if self.logical_source_name_advice_input().is_some() {
            state
                .baseline
                .semantics
                .unresolved_command_handlers()
                .iter()
                .flat_map(|handler| state.source_keys(handler, &self.lookup_namespace_key))
                .collect::<Vec<_>>()
        } else {
            let Some(policy) = state.baseline.dialect.and_then(|dialect| {
                tcl_registry::command_lookup::native_lookup_fallback_policy(
                    dialect,
                    tcl_registry::command_lookup::CommandLookupOrigin::Ordinary,
                )
            }) else {
                return SourceCommandSlotPresence::unavailable();
            };
            state.source_keys(policy.default_handler, &self.lookup_namespace_key)
        };
        for handler in handlers {
            let expected = match &handler {
                tcl_names::command::SourceCommandKey::Slot { .. } => {
                    state.original_initial_bindings_for_key(&handler)
                }
                tcl_names::command::SourceCommandKey::Authored(_) => {
                    Some(ModuleCommandBindings::unmodified_bindings(
                        &handler,
                        state.baseline.semantics.binding_names(),
                    ))
                }
            };
            let Some(expected) = expected else {
                return SourceCommandSlotPresence::unavailable();
            };
            let actual = state.binding_alternatives(&handler);
            if actual != expected && actual != BTreeSet::from([MayBinding::Missing]) {
                return SourceCommandSlotPresence::unavailable();
            }
        }
        presence
    }

    fn original_selected_slot_diagnostic_presence(&self) -> SourceCommandSlotPresence {
        use SourceCommandSlotPresence as Presence;
        let Some(input) = self.original_recorded_head_name_input() else {
            return Presence::unavailable();
        };
        let Some(snapshot) = &self.lookup_state else {
            return Presence::unavailable();
        };
        let state = &snapshot.state;
        let presence =
            state.original_diagnostic_slot_presence_for_input(&input, &self.lookup_namespace_key);
        if presence.knowledge != tcl_core_types::Knowledge::Absent {
            return presence;
        }
        if matches!(
            self.native_compilation_selection(),
            tcl_registry::native_compilation::NativeCompilationSelection::Inline { .. }
        ) && self.proved_execution_target().is_some()
        {
            return Presence::unavailable();
        }
        state.original_diagnostic_presence_after_absence(
            &self.lookup_namespace_key,
            input.policy(),
            presence,
            state.original_diagnostic_qualifier_is_retained(&input, &self.lookup_namespace_key),
        )
    }

    /// Query only the retained evaluated head and its positioned lookup world.
    /// A present alias/import wrapper counts as a slot even when its terminal
    /// target is absent. An absent slot can still invoke a custom fallback.
    pub fn selected_slot_presence(&self) -> SourceCommandSlotPresence {
        if self.invocation_site().is_some() && self.logical_source_name_advice_input().is_none() {
            let Some(input) = self.original_recorded_head_name_input() else {
                return SourceCommandSlotPresence::unavailable();
            };
            return self.lookup_state.as_ref().map_or(
                SourceCommandSlotPresence::unavailable(),
                |snapshot| {
                    snapshot
                        .state
                        .original_slot_presence_for_input(&input, &self.lookup_namespace_key)
                },
            );
        }
        let Some(snapshot) = self.lookup_state.as_ref() else {
            return SourceCommandSlotPresence::unavailable();
        };
        let Some(head) = self.lookup_word.as_deref() else {
            return SourceCommandSlotPresence::unavailable();
        };
        snapshot
            .state
            .source_slot_presence(head, &self.lookup_namespace_key)
    }
}

impl ModuleCommandBindings {
    /// Independently validated complete Logical input for this immutable world.
    #[must_use]
    pub(crate) fn logical_source_name_advice_input(
        &self,
    ) -> Option<&tcl_model::input::ResolvedAnalysisInput> {
        self.baseline.logical_source_input.as_ref()
    }

    /// Missing qualified slots are useful advice only inside a namespace
    /// retained at this point. This does not alter execution slot absence.
    fn has_retained_diagnostic_qualifier(
        &self,
        head: &str,
        namespace: &(impl super::NamespaceKeyQuery + ?Sized),
    ) -> bool {
        let key = namespace.namespace_key();
        if !matches!(
            key.as_ref(),
            tcl_names::namespace::SourceNamespaceKey::Authored(_)
        ) {
            return self
                .source_keys_checked(head, key.as_ref())
                .is_ok_and(|keys| {
                    keys.iter()
                        .any(|slot| self.namespaces.contains(slot.holder().as_ref()))
                });
        }
        let tcl_names::namespace::SourceNamespaceKey::Authored(namespace) = key.as_ref() else {
            return false;
        };

        if !tcl_syntax::naming::is_qualified(head.as_bytes()) {
            return true;
        }
        let tail = tcl_syntax::naming::written_command_tail(head.as_bytes());
        let qualifier = &head[..head.len() - tail.len()];
        self.source_lookup_paths(qualifier, namespace)
            .iter()
            .all(|path| {
                path.iter().any(|key| {
                    // The written qualifier ends in a separator. Lookup
                    // therefore supplies an empty command tail after its
                    // constructed namespace; remove only that final join.
                    let Some(spelling) = key.authored_spelling() else {
                        return false;
                    };
                    let (parent, tail) = tcl_syntax::naming::key_holder_and_tail(spelling);
                    if !tail.is_empty() || parent.is_empty() {
                        return false;
                    }
                    self.namespaces.contains(parent)
                        && !self.unknown_lookup_namespaces.contains(parent)
                })
            })
    }

    /// Pre-fallback slot presence for one retained table and lookup route.
    /// Source diagnostics and executable absence guards share this owner.
    /// Shared routing guard for purpose-only slot and navigation queries.
    /// Absolute names do not require a current namespace; relative names do.
    pub(super) fn source_lookup_is_closed(
        &self,
        word: &str,
        namespace: &(impl super::NamespaceKeyQuery + ?Sized),
    ) -> bool {
        !self.has_opaque_domain()
            && self.source_keys_checked(word, namespace).is_ok()
            && (!matches!(
                namespace.namespace_key().as_ref(),
                tcl_names::namespace::SourceNamespaceKey::Authored(_)
            ) || tcl_syntax::naming::is_absolute(word)
                || ((self.source_variables.namespace_known
                    || self.receiver_command_lookup_path(word).is_some())
                    && !self.unknown_lookup_namespaces.contains(namespace)))
    }

    pub(super) fn source_slot_presence(
        &self,
        head: &str,
        namespace: &(impl super::NamespaceKeyQuery + ?Sized),
    ) -> SourceCommandSlotPresence {
        if !self.source_lookup_is_closed(head, namespace) {
            return SourceCommandSlotPresence::unavailable();
        }
        let mut present = false;
        let mut absent = false;
        for path in self.source_lookup_paths(head, namespace) {
            let mut fallthrough = true;
            for slot in path {
                let bindings = self.binding_alternatives(&slot);
                if bindings.is_empty() || bindings.contains(&MayBinding::Unknown) {
                    return SourceCommandSlotPresence::unavailable();
                }
                present |= bindings.iter().any(|binding| {
                    matches!(binding, MayBinding::Target(_) | MayBinding::Imported(_))
                });
                fallthrough = bindings.contains(&MayBinding::Missing);
                if !fallthrough {
                    break;
                }
            }
            absent |= fallthrough;
        }
        match (present, absent) {
            (true, false) => SourceCommandSlotPresence::present(),
            (false, true) => SourceCommandSlotPresence::absent(),
            (true, true) => SourceCommandSlotPresence::conditional(),
            (false, false) => SourceCommandSlotPresence::unavailable(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_snapshot_or_head_has_no_presence_proof() {
        assert_eq!(
            SourceInvocationBinding::unknown().selected_slot_presence(),
            SourceCommandSlotPresence::unavailable()
        );
    }
}
