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

//! Proven rejection of original operands before their command handler enters.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext, SourceOutcomes};
use crate::command_binding::ir::CommandTokens;
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::completion::CompletionCode;
use tcl_registry::completion_route::InvocationCompletionRoute;
use tcl_source::words::Provenance;
use tcl_source::words::WordExpr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ArgumentEntry {
    site: CommandAllocationSite,
    namespace: SourceNamespaceKey,
    frame: VariableExecutionFrame,
}

impl ArgumentEntry {
    pub(super) fn capture(
        state: &ModuleCommandBindings,
        context: &SourceExecutionContext<'_>,
        offset: u32,
    ) -> Option<Box<Self>> {
        Some(Box::new(Self {
            site: CommandAllocationSite {
                source: Arc::clone(state.current_source_origin.as_ref()?),
                offset,
            },
            namespace: context.namespace_identity(),
            frame: state.variable_frame.clone(),
        }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PreHandlerFailure {
    entry: ArgumentEntry,
    words: Arc<[WordExpr]>,
}

pub(super) type PreHandlerFailures = BTreeMap<CommandAllocationSite, Vec<PreHandlerFailure>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UnrepresentedEntry {
    namespace: Option<SourceNamespaceKey>,
    frame: Option<VariableExecutionFrame>,
}

pub(super) type UnrepresentedEntries =
    BTreeMap<Arc<tcl_names::origin::SourceOriginId>, Vec<UnrepresentedEntry>>;

impl UnrepresentedEntry {
    fn may_share_namespace(&self, namespace: &SourceNamespaceKey) -> bool {
        self.namespace
            .as_ref()
            .or_else(|| {
                self.frame
                    .as_ref()
                    .and_then(VariableExecutionFrame::namespace_identity)
            })
            .is_none_or(|key| key == namespace)
    }
}

impl SourceCommandBindings {
    pub(super) fn record_unrepresented_entry(
        &mut self,
        origin: Option<&Arc<tcl_names::origin::SourceOriginId>>,
        namespace: Option<SourceNamespaceKey>,
        frame: Option<VariableExecutionFrame>,
    ) {
        if self.declaration_preview_depth != 0 {
            return;
        }
        let Some(origin) = origin else { return };
        let entry = UnrepresentedEntry { namespace, frame };
        let entries = self
            .unrepresented_entries
            .entry(Arc::clone(origin))
            .or_default();
        if !entries.contains(&entry) {
            entries.push(entry);
        }
    }

    pub(super) fn record_unrepresented_called_body(
        &mut self,
        site: u32,
        state: &ModuleCommandBindings,
        target: &super::SourceCommandTarget,
        body: &super::DeferredSourceBody,
    ) {
        let namespace = super::called_body_namespace(state, target, body);
        let frame = namespace.as_ref().map(|namespace| {
            let identity = super::source_called_body_activation_name(
                state.current_source_origin.as_ref(),
                target,
                body,
                site,
            );
            let frame = if body.receiver_method {
                VariableExecutionFrame::ReceiverMethod { identity }
            } else {
                VariableExecutionFrame::Procedure {
                    namespace: namespace.display().unwrap_or_default(),
                    identity,
                }
            };
            frame.with_namespace_identity(namespace.clone())
        });
        self.record_unrepresented_entry(body.source_origin.as_ref(), namespace, frame);
    }

    pub(super) fn record_unrepresented_source_entry(
        &mut self,
        state: &ModuleCommandBindings,
        context: &SourceExecutionContext<'_>,
    ) {
        // An unknown context withdraws coverage for every namespace observation
        // of this same original source; it cannot donate a lexical label.
        let namespace = context
            .namespace_key
            .cloned()
            .or_else(|| context.frame.namespace_identity().cloned());
        self.record_unrepresented_entry(
            state.current_source_origin.as_ref(),
            namespace,
            Some(context.frame.clone()),
        );
    }

    pub(super) fn record_pre_handler_failure(
        &mut self,
        entry: Option<Box<ArgumentEntry>>,
        words: &[WordExpr],
        outcomes: &SourceOutcomes,
    ) {
        if self.declaration_preview_depth != 0
            || outcomes.normal.is_some()
            || outcomes.abrupt.is_empty()
            || outcomes
                .abrupt
                .iter()
                .any(|(route, _)| *route != InvocationCompletionRoute::Tcl(CompletionCode::Error))
        {
            return;
        }
        let Some(entry) = entry else { return };
        if entry.frame.layout() == &VariableExecutionFrame::Unknown {
            return;
        }
        let failure = PreHandlerFailure {
            entry: *entry,
            words: Arc::from(words),
        };
        let failures = self
            .pre_handler_failures
            .entry(failure.entry.site.clone())
            .or_default();
        if !failures.contains(&failure) {
            failures.push(failure);
        }
    }

    /// An original operand evaluation rejected every represented actual entry.
    /// This withdraws a normal handler transfer; declaration grammar remains
    /// available independently. A possible actual dispatch defeats this query.
    pub(crate) fn original_arguments_rejected_before_handler(
        &self,
        tokens: &CommandTokens,
    ) -> bool {
        let Some(head) = tokens.words().first() else {
            return false;
        };
        if tokens.synthetic.is_some() || head.source().provenance != Provenance::Source {
            return false;
        }
        let Some(origin) = &self.root_origin else {
            return false;
        };
        let site = CommandAllocationSite {
            source: Arc::clone(origin),
            offset: head.source().span.start(),
        };
        let Some(failures) = self.pre_handler_failures.get(&site) else {
            return false;
        };
        let Some(first) = failures.first() else {
            return false;
        };
        if self
            .unrepresented_entries
            .get(origin)
            .is_some_and(|entries| {
                entries
                    .iter()
                    .any(|entry| entry.may_share_namespace(&first.entry.namespace))
            })
        {
            return false;
        }
        if self
            .dispatch_points_at(site.offset)
            .any(|point| !point.declaration_preview && point.dispatch)
        {
            return false;
        }
        failures
            .iter()
            .all(|failure| failure.entry == first.entry && failure.words.as_ref() == tokens.words())
    }

    pub(super) fn retain_pre_handler_failure_namespace(
        &mut self,
        origin: &Arc<tcl_names::origin::SourceOriginId>,
        namespace: &SourceNamespaceKey,
    ) {
        self.unrepresented_entries.update_if_needed(
            |entries| {
                entries.get(origin).is_some_and(|entries| {
                    entries
                        .iter()
                        .any(|entry| !entry.may_share_namespace(namespace))
                })
            },
            |entries| {
                if let Some(entries) = entries.get_mut(origin) {
                    entries.retain(|entry| entry.may_share_namespace(namespace));
                }
            },
        );
        self.pre_handler_failures.update_if_needed(
            |failures| {
                failures.iter().any(|(site, failures)| {
                    failures.is_empty()
                        || &site.source == origin
                            && failures
                                .iter()
                                .any(|failure| &failure.entry.namespace != namespace)
                })
            },
            |failures| {
                failures.retain(|site, failures| {
                    if &site.source == origin {
                        failures.retain(|failure| &failure.entry.namespace == namespace);
                    }
                    !failures.is_empty()
                });
            },
        );
    }
}
