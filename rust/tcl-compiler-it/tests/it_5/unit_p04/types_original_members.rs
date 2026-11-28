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

//! Moved from `tcl-compiler/src/analyser/types/original_members.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::MemberSide;
use tcl_compiler::analyser::types::*;
mod input_purpose_tests {
    use tcl_compiler::analyser::MemberSide;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::MemberSide;
    use tcl_compiler::analyser::types::MethodDef;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::original_members::*;
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::signature_scan::original_name::SourceOriginalNameOccurrence;
    use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
    use tcl_core_types::NameBytes;
    use tcl_names::command::CommandAllocationSite;
    use tcl_syntax::naming::NamePolicyProtocol;

    #[cfg(any())] // P04-TODO
    #[test]
    fn member_operands_and_effects_require_values_instead_of_lexical_roots() {
        crate::install_surfaces();
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(
            "oo::class create C {method ping {} {}; export inherited}",
            "tcl8.6",
        );
        let class = analysis.original_class_declarations().next().unwrap();
        let ledger = &class.metadata().original_members;
        let method = ledger.methods(MemberSide::Instance).unwrap().remove(0);
        let input = method.original_name_input();
        let word = input.original_word_key().unwrap().original_word();
        let config = word.config();
        let policy = input.policy();
        let value = SignatureSourceNameInput::OriginalValue(
            tcl_compiler::signature_scan::scope::SignatureSourceNameValue::from_original_static_word(
                word,
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
                policy,
            )
            .unwrap(),
        );
        let root = |name: &str| {
            let source = format!("${name}");
            let plan = tcl_lexer::native_script_words_in(
                tcl_lexer::SourceImage::document(&source),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                config,
            )
            .unwrap();
            let word = &plan.commands[0].words[0];
            SignatureSourceNameInput::OriginalVariableRoot(
                tcl_compiler::signature_scan::variable_name::SignatureSourceVariableRoot::from_original_word(
                    word,
                    word.span(),
                    tcl_syntax::word_rules::WordValueRules::from_config(&config),
                    policy,
                ).unwrap(),
            )
        };
        let lexical = root("ping");
        assert_eq!(lexical.bytes(), input.bytes());
        assert_eq!(lexical.policy(), input.policy());
        for operand in [input, &value] {
            assert!(
                ledger
                    .method_for_input(MemberSide::Instance, operand)
                    .is_some()
            );
            assert!(
                OriginalSourceMemberEffect::new(
                    method.declaration().site().clone(),
                    MemberSide::Instance,
                    OriginalSourceMemberEffectKind::Visibility(true),
                    vec![operand.clone()],
                    method.name_purpose(),
                )
                .is_some()
            );
        }
        assert!(
            ledger
                .method_for_input(MemberSide::Instance, &lexical)
                .is_none()
        );
        assert!(
            OriginalSourceMemberEffect::new(
                method.declaration().site().clone(),
                MemberSide::Instance,
                OriginalSourceMemberEffectKind::Visibility(true),
                vec![lexical],
                method.name_purpose(),
            )
            .is_none()
        );
        let inherited = ledger
            .effects()
            .find_map(|effect| {
                effect
                    .inputs
                    .iter()
                    .find(|input| input.bytes() == b"inherited")
            })
            .unwrap();
        assert_eq!(
            ledger.inherited_visibility_for_input(MemberSide::Instance, inherited, false),
            Some(true)
        );
        assert!(
            ledger
                .inherited_visibility_for_input(MemberSide::Instance, &root("inherited"), false)
                .is_none()
        );
    }
}

mod primary_source_declaration_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn classmethod_source_name_selects_primary_without_removing_secondary_product() {
        crate::install_surfaces();
        let analysis =
            Analyser::new().analyse("oo::class create C {classmethod make {} {}}", "tcl9.0");
        let class = analysis.original_class_declarations().next().unwrap();
        let products = class
            .metadata()
            .original_members
            .declarations()
            .filter(|method| method.metadata().name == "make")
            .collect::<Vec<_>>();
        assert_eq!(products.len(), 2);
        let primary = products
            .iter()
            .copied()
            .filter(|method| method.is_primary_source_declaration())
            .collect::<Vec<_>>();
        assert_eq!(primary.len(), 1);
        assert_eq!(primary[0].side(), MemberSide::ClassObject);
        let secondary = products
            .iter()
            .copied()
            .find(|method| method.side() == MemberSide::Instance)
            .unwrap();
        assert!(!secondary.is_primary_source_declaration());
        assert_eq!(
            primary[0].declaration().original_word(),
            secondary.declaration().original_word()
        );
    }
}

mod logical_unicode_visibility_source_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;
    #[cfg(any())] // P04-TODO
    #[test]
    fn unchanged_unicode_visibility_target_uses_the_original_logical_operand() {
        crate::install_surfaces();
        let source = "oo::class create C {method café {} {}; unexport café}";
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = tcl_lexer::SourceImage::document(source);
        let class = analysis
            .checked_logical_source_class_declarations()
            .unwrap()[0];
        let effect = class
            .original_members
            .logical_visibility_name("café", input, &image);
        assert_eq!(
            effect,
            Some(tcl_registry::definer::MemberVisibility::Unexported)
        );
        let mut changed = input.clone();
        changed.config.strict_quoting = !changed.config.strict_quoting;
        assert!(
            class
                .original_members
                .logical_visibility_name("café", &changed, &image)
                .is_none()
        );
        assert!(
            class
                .original_members
                .logical_visibility_name(
                    "café",
                    input,
                    &tcl_lexer::SourceImage::document(&format!("{source}# changed"))
                )
                .is_none()
        );
        assert!(
            class
                .original_members
                .logical_visibility_name("café\0", input, &image)
                .is_none()
        );
    }
}
