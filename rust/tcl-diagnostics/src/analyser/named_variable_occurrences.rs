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
//! Variable occurrences read by name where the analysis cannot follow the
//! frame's bindings.
//!
//! A procedure's simple name is one variable for the whole body unless an
//! alias takes it, so a read after a loop or an unknown command still names
//! the variable its frame declares. These occurrences serve navigation. They
//! are kept apart from the proved ones, which a rename or a rewrite needs.

use std::collections::{BTreeMap, HashMap};

use super::variable_alias_templates::SourceAliasAnchor;
use super::{AnalysisResult, Scope};
use tcl_binding::command_binding::SourceOriginalVariableFrame;
use tcl_binding::realm::CommandBindingRealm;
use tcl_binding::signature_scan::variable_symbol::{
    OriginalVariableAliasAdvice, OriginalVariableSymbolPurpose, OriginalVariableSymbolReceiver,
    SignatureSourceVariableOccurrence, SignatureSourceVariableSlot,
    original_variable_alias_local_name,
};
use tcl_core_types::{ByteNamespacePath, NameBytes};
use tcl_lexer::Span;
use tcl_model::scope::ScopeKind;
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::resolved_invocation::VariableReceiverOperandForm;
use tcl_syntax::naming::NamePolicyProtocol;

/// A word that a command takes as a variable name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariableNameOperand {
    /// The whole argument.
    pub span: Span,
    /// What the command does with the names.
    pub kind: VariableNameOperandKind,
}

/// How a command uses a [`VariableNameOperand`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariableNameOperandKind {
    /// Reads the variable.
    Read,
    /// Writes the variable.
    Write,
    /// Writes each variable of a list.
    WriteList,
    /// Binds the name to a variable of another frame.
    Link,
}

/// The names that `operands` spell, each at its own word.
fn operand_anchors(
    realm: &CommandBindingRealm,
    config: tcl_lexer::LexerConfig,
    policy: Option<NamePolicyProtocol>,
    operands: &[VariableNameOperand],
) -> Vec<(SourceAliasAnchor, VariableNameOperandKind)> {
    let Some(image) = realm.original_source_image() else {
        return Vec::new();
    };
    let read = |span| realm.original_written_name_input_at_span_in_source(image, span, config);
    let mut anchors = Vec::new();
    for operand in operands {
        let names = if operand.kind == VariableNameOperandKind::WriteList {
            read(operand.span)
                .and_then(|list| list.original_list_elements_with_source_spans())
                .unwrap_or_default()
        } else {
            let root = || {
                realm.original_c_array_operand_root_at_span_in_source(
                    image,
                    operand.span,
                    config,
                    policy?,
                )
            };
            read(operand.span)
                .or_else(root)
                .map_or_default(|name| vec![(name, Some(operand.span))])
        };
        anchors.extend(names.into_iter().filter_map(|(input, span)| {
            let anchor = SourceAliasAnchor {
                span: span?,
                input,
                receiver: OriginalVariableSymbolReceiver::Operand(
                    VariableReceiverOperandForm::Combined,
                ),
            };
            Some((anchor, operand.kind))
        }));
    }
    anchors
}

impl AnalysisResult {
    /// Every word that reads, writes or links a variable by a static name,
    /// with the name it spells, whatever frame it is in. `operands` are the
    /// words that a command takes as a variable name.
    #[must_use]
    pub fn written_variable_names(&self, operands: &[VariableNameOperand]) -> Vec<(Span, String)> {
        let (Some(realm), Some(config)) = (self.retained_command_realm(), self.body_lexer_config)
        else {
            return Vec::new();
        };
        let sources = self.original_alias_source_anchors();
        let policy = sources.first().map(|anchor| anchor.input.policy());
        let operands = operand_anchors(realm, config, policy, operands);
        sources
            .into_iter()
            .chain(operands.into_iter().map(|(anchor, _)| anchor))
            .filter_map(|anchor| {
                let name = std::str::from_utf8(anchor.input.bytes()).ok()?;
                Some((anchor.span, name.to_owned()))
            })
            .collect()
    }

    /// The words that name a variable by the rules of its frame alone and have
    /// no proved occurrence, and the proved words that write a variable nothing
    /// is proved to declare, as its declarations. Empty for a Logical source input, whose survey
    /// already reads by name.
    ///
    /// `operands` are further words that a command takes as a variable name.
    #[must_use]
    pub fn named_variable_occurrences(
        &self,
        operands: &[VariableNameOperand],
    ) -> Vec<SignatureSourceVariableOccurrence> {
        let (Some(realm), Some(config), Some(input)) = (
            self.retained_command_realm(),
            self.body_lexer_config,
            self.resolved_input.as_ref(),
        ) else {
            return Vec::new();
        };
        if input.has_logical_source_name_context() {
            return Vec::new();
        }
        let bindings = realm.source_bindings_ref();
        let proved: HashMap<_, _> = self
            .original_variable_symbols
            .iter()
            .map(|occurrence| (occurrence.span(), occurrence.symbol()))
            .collect();
        let declared: Vec<_> = self
            .original_variable_symbols
            .iter()
            .filter(|occurrence| occurrence.is_declaration())
            .map(SignatureSourceVariableOccurrence::symbol)
            .collect();
        let mut anchors: Vec<_> = self
            .original_alias_source_anchors()
            .into_iter()
            .map(|anchor| (anchor, VariableNameOperandKind::Read))
            .collect();
        let policy = anchors.first().map(|(anchor, _)| anchor.input.policy());
        anchors.extend(operand_anchors(realm, config, policy, operands));
        let unlinked = self.unlinked_alias_names(operands);
        let mut found = BTreeMap::new();
        for (anchor, kind) in anchors {
            let known = proved.get(&anchor.span).copied();
            // A loop's variable has a proved word and no proved declaration.
            let declares_known = matches!(
                kind,
                VariableNameOperandKind::Write | VariableNameOperandKind::WriteList
            ) && known.is_some_and(|symbol| !declared.contains(&symbol));
            // The word that names an alias's target belongs to the alias; a
            // `$name` that computes it is a read of its own.
            if (known.is_some() && !declares_known)
                || (anchor.receiver != OriginalVariableSymbolReceiver::LexicalRoot
                    && kind != VariableNameOperandKind::Link
                    && self.original_variable_alias_sites.contains(&anchor.span))
            {
                continue;
            }
            let declaration = kind != VariableNameOperandKind::Read;
            let Some(namespace) = self
                .original_namespace_scope_at(anchor.span.start())
                .cloned()
            else {
                continue;
            };
            let local = bindings
                .original_variable_frame_at_span(anchor.span, config)
                .or_else(|| bindings.original_variable_frame_at_offset(anchor.span.start(), config))
                .filter(|frame| has_local_variables(frame.frame().layout()));
            if local.is_none() && is_in_local_frame(&self.global_scope, anchor.span.start(), 0) {
                continue;
            }
            let occurrence = if let Some(frame) = local {
                SignatureSourceVariableOccurrence::from_authored_procedure_source(
                    anchor.span,
                    anchor.input,
                    anchor.receiver,
                    declaration,
                    frame,
                    namespace,
                )
            } else {
                SignatureSourceVariableOccurrence::from_original_input(
                    anchor.span,
                    anchor.input,
                    namespace,
                    OriginalVariableSymbolPurpose::NamespaceStorage,
                    anchor.receiver,
                    declaration,
                )
            };
            if let Some(occurrence) = occurrence
                && known.is_none_or(|symbol| symbol == occurrence.symbol())
                && !self.is_aliased_name(&occurrence)
                && !unlinked.iter().any(|(frame, name)| {
                    matches!(occurrence.symbol().slot(),
                        SignatureSourceVariableSlot::Local { frame: own, simple }
                            if own == frame && simple == name)
                })
                && !self.may_be_the_global(&occurrence)
            {
                found.insert((anchor.span.start(), anchor.span.end()), occurrence);
            }
        }
        found.into_values().collect()
    }

    /// Whether Tcl 8's fallback may take a simple name in a namespace body to
    /// a global variable this file names.
    fn may_be_the_global(&self, occurrence: &SignatureSourceVariableOccurrence) -> bool {
        occurrence.may_take_global_fallback()
            && !self
                .original_variable_symbols
                .iter()
                .any(|proved| proved.symbol() == occurrence.symbol())
            && self.original_variable_symbols.iter().any(|proved| {
                let global = proved.symbol();
                global.rename_tail() == occurrence.symbol().rename_tail()
                    && matches!(global.slot(), SignatureSourceVariableSlot::C { namespace, .. }
                        if *namespace == ByteNamespacePath::root())
            })
    }

    /// The local names of aliases whose target the analysis does not know,
    /// such as a `variable x` it cannot follow. They name no local.
    fn unlinked_alias_names(
        &self,
        operands: &[VariableNameOperand],
    ) -> Vec<(SourceOriginalVariableFrame, NameBytes)> {
        let (Some(realm), Some(config)) = (self.retained_command_realm(), self.body_lexer_config)
        else {
            return Vec::new();
        };
        let Some(image) = realm.original_source_image() else {
            return Vec::new();
        };
        self.original_variable_alias_operands
            .iter()
            .filter(|(_, local, _, _)| {
                !operands.iter().any(|operand| {
                    operand.span == *local && operand.kind == VariableNameOperandKind::Link
                })
            })
            .filter_map(|&(_, local, _, purpose)| {
                let frame = realm
                    .source_bindings_ref()
                    .original_variable_frame_at_span(local, config)?;
                let input =
                    realm.original_written_name_input_at_span_in_source(image, local, config)?;
                let name = original_variable_alias_local_name(&input, purpose)?;
                Some((frame, name))
            })
            .collect()
    }

    /// Whether an alias of the occurrence's own frame may take its name.
    fn is_aliased_name(&self, occurrence: &SignatureSourceVariableOccurrence) -> bool {
        let SignatureSourceVariableSlot::Local { frame, simple } = occurrence.symbol().slot()
        else {
            return false;
        };
        self.original_variable_alias_receipts.iter().any(|alias| {
            alias.frame() == frame
                && OriginalVariableAliasAdvice::from_receipt(alias).local_name() == simple
        })
    }
}

fn has_local_variables(layout: &VariableExecutionFrame) -> bool {
    match layout {
        VariableExecutionFrame::Procedure { .. }
        | VariableExecutionFrame::ReceiverMethod { .. } => true,
        VariableExecutionFrame::NamespaceIdentity { frame, .. } => has_local_variables(frame),
        _ => false,
    }
}

/// Whether `offset` is in a procedure or method body, by the scope tree.
fn is_in_local_frame(scope: &Scope, offset: u32, depth: u32) -> bool {
    !super::scope::MAX_SCOPE_WALK_DEPTH.exceeded(depth)
        && scope.children.iter().any(|child| {
            child
                .body_span
                .is_some_and(|body| body.start() <= offset && offset <= body.end())
                && (matches!(child.kind, ScopeKind::Proc | ScopeKind::Method)
                    || is_in_local_frame(child, offset, depth + 1))
        })
}
