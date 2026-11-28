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

//! Own-provider original variable declarations, separate from lookup and storage.

use crate::signature_scan::scope::SignatureSourceNameInput;
use tcl_registry::definer::{DefinitionBodyGrammar, SlotOp, SlotSpec};
use tcl_syntax::naming::{NamePolicyProtocol, NativeOoVariableSlotOperation};

/// Counted declarations under one independently selected `TclOO` field recipe.
/// The caller retains the actual declaring provider; this inventory supplies
/// neither an entered receiver nor a compiler/local-table capability.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct OriginalReceiverVariableInventory {
    policy: NamePolicyProtocol,
    declarations: Vec<SignatureSourceNameInput>,
}

impl OriginalReceiverVariableInventory {
    pub(super) fn empty(
        grammar: &DefinitionBodyGrammar,
        policy: NamePolicyProtocol,
    ) -> Option<Self> {
        if !grammar.profile.has_native_definition_workers() {
            return None;
        }
        tcl_syntax::naming::validate_native_oo_variable(policy.recipe(), b"").ok()?;
        Some(Self {
            policy,
            declarations: Vec::new(),
        })
    }

    pub(super) fn apply(
        &mut self,
        slot: Option<SlotSpec>,
        arguments: Vec<SignatureSourceNameInput>,
    ) -> Option<()> {
        for input in &arguments {
            match input {
                SignatureSourceNameInput::OriginalWord(_)
                | SignatureSourceNameInput::OriginalValue(_) => {}
                SignatureSourceNameInput::OriginalVariableRoot(_)
                | SignatureSourceNameInput::OriginalLogicalListField(_) => return None,
            }
        }
        if arguments.iter().any(|input| input.policy() != self.policy) {
            return None;
        }
        // An empty field invocation does not change the retained declarations.
        if arguments.is_empty() {
            return Some(());
        }
        let bytes = arguments
            .iter()
            .map(SignatureSourceNameInput::bytes)
            .collect::<Vec<_>>();
        let (operation, start) = if let Some(slot) = slot {
            let (operation, selected) = slot.split_original_call(&bytes, self.policy.recipe())?;
            (operation, bytes.len().checked_sub(selected.len())?)
        } else {
            (SlotOp::Append, 0)
        };
        let operation = match operation {
            SlotOp::Set => NativeOoVariableSlotOperation::Set,
            SlotOp::Append => NativeOoVariableSlotOperation::Append,
            SlotOp::AppendIfNew => NativeOoVariableSlotOperation::AppendIfNew,
            SlotOp::Prepend => NativeOoVariableSlotOperation::Prepend,
            SlotOp::Remove => NativeOoVariableSlotOperation::Remove,
            SlotOp::Clear => NativeOoVariableSlotOperation::Clear,
        };
        let incoming = arguments.into_iter().skip(start).collect();
        let selected = tcl_syntax::naming::apply_native_oo_variable_slot(
            self.declarations.clone(),
            incoming,
            operation,
            SignatureSourceNameInput::bytes,
        );
        for input in &selected {
            if tcl_syntax::naming::validate_native_oo_variable(self.policy.recipe(), input.bytes())
                .ok()?
                .is_some()
            {
                return None;
            }
        }
        self.declarations = selected;
        Some(())
    }

    pub(crate) fn policy(&self) -> NamePolicyProtocol {
        self.policy
    }

    pub(crate) fn declarations(&self) -> &[SignatureSourceNameInput] {
        &self.declarations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use tcl_names::word::SignatureSourceNameKey;

    fn inputs(version: tcl_dialect::TclVersion, source: &[u8]) -> Vec<SignatureSourceNameInput> {
        let profile = match version {
            tcl_dialect::TclVersion::V8_6 => "tcl8.6",
            tcl_dialect::TclVersion::V9_0 => "tcl9.0",
            tcl_dialect::TclVersion::V9_1 => "tcl9.1",
            _ => panic!("unsupported fixture recipe"),
        };
        let config = tcl_lexer::LexerConfig::from_grammar(
            tcl_dialect::DialectProfile::find(profile).unwrap().grammar,
        );
        let image = tcl_lexer::SourceImage::native(source);
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap()),
            config,
        )
        .unwrap();
        plan.commands[0]
            .words
            .iter()
            .skip(1)
            .map(|word| {
                SignatureSourceNameInput::OriginalWord(
                    SignatureSourceNameKey::from_original_native_word(
                        word,
                        tcl_syntax::word_rules::WordValueRules::from_config(&config),
                        NamePolicyProtocol::authored_tcl(version),
                    )
                    .unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn receiver_declaration_operands_keep_values_separate_from_lexical_roots() {
        let version = tcl_dialect::TclVersion::V8_6;
        let operand = inputs(version, b"variable ping").remove(0);
        let word = operand.original_word_key().unwrap().original_word();
        let config = word.config();
        let policy = operand.policy();
        let value = SignatureSourceNameInput::OriginalValue(
            crate::signature_scan::scope::SignatureSourceNameValue::from_original_static_word(
                word,
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
                policy,
            )
            .unwrap(),
        );
        let plan = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::native(b"$ping".as_slice()),
            tcl_lexer::Span::new(0, 5),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[0];
        let root = SignatureSourceNameInput::OriginalVariableRoot(
            crate::signature_scan::variable_name::SignatureSourceVariableRoot::from_original_word(
                word,
                word.span(),
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
                policy,
            )
            .unwrap(),
        );
        assert_eq!(root.bytes(), operand.bytes());
        assert_eq!(root.policy(), operand.policy());
        let mut inventory =
            OriginalReceiverVariableInventory::empty(&tcl_registry::definer::TCLOO_GRAMMAR, policy)
                .unwrap();
        for input in [operand, value] {
            inventory.apply(None, vec![input]).unwrap();
        }
        let before = inventory.clone();
        assert!(inventory.apply(None, vec![root]).is_none());
        assert_eq!(inventory, before);
    }

    #[test]
    fn original_receiver_declarations_keep_counted_keys_and_slot_selected_origins() {
        use tcl_dialect::TclVersion;
        for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
            let mut inventory = OriginalReceiverVariableInventory::empty(
                &tcl_registry::definer::TCLOO_GRAMMAR,
                NamePolicyProtocol::authored_tcl(version),
            )
            .unwrap();
            let declarations = inputs(version, b"variable k\0tail k\0other k\0tail");
            let first = declarations[0].clone();
            let slot = SlotSpec {
                default_op: SlotOp::Append,
                dedup: true,
            };
            inventory.apply(Some(slot), declarations).unwrap();
            assert_eq!(inventory.declarations().len(), 2);
            assert_eq!(inventory.declarations()[0], first);
            assert_eq!(inventory.declarations()[0].bytes(), b"k\0tail");
            assert_eq!(inventory.declarations()[1].bytes(), b"k\0other");
            if version >= TclVersion::V9_0 {
                inventory
                    .apply(Some(slot), inputs(version, b"variable -remove k\0tail"))
                    .unwrap();
                assert_eq!(inventory.declarations()[0].bytes(), b"k\0other");
            }
            assert!(
                inventory
                    .apply(Some(slot), inputs(version, b"variable -clear extra"))
                    .is_none()
            );
            assert!(
                inventory
                    .apply(Some(slot), inputs(version, b"variable ::qualified"))
                    .is_none()
            );
        }
    }
}
