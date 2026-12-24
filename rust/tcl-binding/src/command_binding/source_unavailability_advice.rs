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

//! Original source lookup applicability for excluded Registry descriptors.

use super::{OriginalCatalogueSourceObligation, OriginalCommandLookup, SourceInvocationBinding};
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use tcl_core_types::{ByteCommandSlot, NameBytes};
use tcl_dialect::model::InvocationRealm;
use tcl_names::command::SourceCommandKey;
use tcl_registry::model::{CommandSourceUnavailability, ContextRegistry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OriginalNativeUnavailableCommand {
    pub(crate) lookup: OriginalCommandLookup,
    pub(crate) descriptor: CommandSourceUnavailability,
    pub(crate) obligations: Vec<OriginalCatalogueSourceObligation>,
}

impl SourceInvocationBinding {
    pub(crate) const fn has_original_lookup_snapshot(&self) -> bool {
        self.lookup_state.is_some()
    }

    pub(crate) fn original_native_unavailable_command(
        &self,
        tokens: &CommandTokens,
        context: &ContextRegistry,
        realm: InvocationRealm,
    ) -> Option<OriginalNativeUnavailableCommand> {
        let trace = |stage: &'static str| {
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_COMMAND_AVAILABILITY").is_some() {
                eprintln!(
                    "COMMAND_AVAILABILITY offset={} stage={stage} passed=false",
                    tokens.argv.first().map_or(0, |word| word.start())
                );
            }
        };
        macro_rules! required {
            ($value:expr, $stage:expr) => {{
                let value = $value;
                if value.is_none() {
                    trace($stage);
                }
                value?
            }};
        }

        // naming.diagnostic.original-command-source-unavailability
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
        let lookup = required!(
            self.original_static_head_lookup_for_tokens(tokens),
            "native.original-head-lookup"
        );
        let registry = context.commands().facts().snapshot().semantic_key();
        let mut selected = None;
        let mut obligations = Vec::new();
        for row in lookup.source_observations() {
            if row.words.as_ref() != tokens.words()
                || row.config
                    != required!(
                        lookup.name_input().original_word_key(),
                        "native.original-word-key"
                    )
                    .lexer_config()
                || row.entry.source().origin.as_ref() != lookup.site().source.as_ref()
                || row.snapshot.state.baseline.registry_snapshot.as_ref() != Some(&registry)
            {
                trace("native.original-row-state");
                return None;
            }
            let (descriptor, residual) = required!(
                row.snapshot.state.original_unavailable_command_from_paths(
                    lookup.candidates(),
                    lookup.policy(),
                    context,
                    realm,
                ),
                "native.catalogue-source-paths"
            );
            if selected
                .as_ref()
                .is_some_and(|previous| previous != &descriptor)
            {
                trace("native.descriptor-consensus");
                return None;
            }
            selected = Some(descriptor);
            for obligation in residual {
                if !obligations.contains(&obligation) {
                    obligations.push(obligation);
                }
            }
        }
        Some(OriginalNativeUnavailableCommand {
            lookup,
            descriptor: required!(selected, "native.original-observation-selection"),
            obligations,
        })
    }

    pub(crate) fn original_authored_unavailable_command(
        &self,
        tokens: &CommandTokens,
        original: &tcl_lexer::NativeWord,
        context: &ContextRegistry,
        realm: InvocationRealm,
        written: &str,
    ) -> Option<(CommandSourceUnavailability, Vec<Vec<NameBytes>>)> {
        // naming.diagnostic.original-command-source-unavailability
        // docs/design/analysis/name-resolution-proofs/diagnostic-original-command-source-unavailability.md
        let snapshot = self.lookup_state.as_ref()?;
        let state = &snapshot.state;
        let site = self.invocation_site()?;
        if tokens.source_binding() != Some(self)
            || self.original_lexer_config_for_tokens(tokens)? != original.config()
            || site.source.source_image() != original.image()
            || state.current_source_origin.as_ref() != Some(&site.source)
            || state.baseline.registry_snapshot.as_ref()
                != Some(&context.commands().facts().snapshot().semantic_key())
            || state
                .baseline
                .execution_name_policy
                .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
                .is_some()
            || state
                .unknown_namespace_paths
                .contains(&self.lookup_namespace_key)
        {
            return None;
        }
        let paths = state.source_lookup_paths(written, &self.lookup_namespace_key);
        let mut selected = None;
        for path in &paths {
            let mut found = None;
            for key in path {
                let coordinate = key.authored_spelling()?;
                let bindings = state
                    .bindings
                    .get(key)
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>();
                let descriptor = context
                    .commands()
                    .facts()
                    .command_names_in_any_dialect_where(|name| {
                        coordinate.ends_with(name)
                            && SourceCommandKey::authored(tcl_syntax::naming::qualify("::", name))
                                == *key
                    })
                    .filter_map(|name| context.command_source_unavailability(name, realm))
                    .collect::<Vec<_>>();
                let candidate = match descriptor.as_slice() {
                    [descriptor] => Some(descriptor.command()),
                    [] => None,
                    _ => return None,
                };
                if super::original_command_table::classify_catalogue_source_cell(
                    &bindings, candidate,
                ) == super::original_command_table::CatalogueSourceCell::Barrier
                    || state.baseline.declared_commands.contains_key(coordinate)
                {
                    return None;
                }
                match descriptor.as_slice() {
                    [descriptor] => {
                        found = Some(descriptor.clone());
                        break;
                    }
                    [] => {}
                    _ => return None,
                }
            }
            let found = found?;
            if selected.as_ref().is_some_and(|previous| previous != &found) {
                return None;
            }
            selected = Some(found);
        }
        let paths = paths
            .into_iter()
            .map(|path| {
                path.into_iter()
                    .map(|key| Some(NameBytes::from(key.authored_spelling()?.as_bytes())))
                    .collect::<Option<Vec<_>>>()
            })
            .collect::<Option<Vec<_>>>()?;
        Some((selected?, paths))
    }
}

impl super::ModuleCommandBindings {
    fn original_unavailable_command_from_paths(
        &self,
        paths: &[Vec<ByteCommandSlot>],
        policy: tcl_syntax::naming::NamePolicyProtocol,
        context: &ContextRegistry,
        realm: InvocationRealm,
    ) -> Option<(
        CommandSourceUnavailability,
        Vec<OriginalCatalogueSourceObligation>,
    )> {
        use super::original_command_table::{
            CatalogueSourceCell, classify_catalogue_source_cell, original_registry_metadata_slot,
            registry_metadata_slot_is,
        };
        use OriginalCatalogueSourceObligation as Obligation;
        let mut obligations = Vec::new();
        if self.has_opaque_domain() || self.baseline.unknown_entry {
            obligations.push(Obligation::UnknownCurrentLookup);
        }
        let mut selected = None;
        for path in paths {
            let mut found = None;
            for slot in path {
                let bindings = self.original_catalogue_bindings_for_slot(slot, policy);
                if self.baseline.declared_commands.keys().any(|name| {
                    original_registry_metadata_slot(policy, name).as_ref() == Some(slot)
                }) {
                    return None;
                }
                let descriptors = context
                    .commands()
                    .facts()
                    .command_names_in_any_dialect_where(|name| {
                        name.as_bytes().ends_with(slot.simple.as_bytes())
                            && registry_metadata_slot_is(policy, name, slot)
                    })
                    .filter_map(|name| context.command_source_unavailability(name, realm))
                    .collect::<Vec<_>>();
                let candidate = match descriptors.as_slice() {
                    [descriptor] => Some(descriptor.command()),
                    [] => None,
                    _ => return None,
                };
                match classify_catalogue_source_cell(&bindings, candidate) {
                    CatalogueSourceCell::Barrier => return None,
                    CatalogueSourceCell::Alternative => {
                        obligations.push(Obligation::EarlierBindingAlternative(slot.clone()));
                    }
                    CatalogueSourceCell::Pass => {}
                }
                match descriptors.as_slice() {
                    [descriptor] => {
                        found = Some(descriptor.clone());
                        break;
                    }
                    [] => {}
                    _ => return None,
                }
            }
            let found = found?;
            if selected.as_ref().is_some_and(|previous| previous != &found) {
                return None;
            }
            selected = Some(found);
        }
        Some((selected?, obligations))
    }
}
