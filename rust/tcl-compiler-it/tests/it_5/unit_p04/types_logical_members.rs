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

//! Moved from `tcl-compiler/src/analyser/types/logical_members.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::MemberSide;
use tcl_compiler::analyser::types::*;
mod tests {
    use std::sync::Arc;
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::ResolvedAnalysisInput;
    use tcl_compiler::analyser::types::AnalysisResult;
    use tcl_compiler::analyser::types::ClassDef;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::MemberSide;
    use tcl_compiler::analyser::types::MethodDef;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::logical_members::*;
    use tcl_compiler::analyser::types::*;
    use tcl_lexer::SourceImage;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn logical_class_body_word_comes_from_the_actual_definition_script_factory() {
        crate::install_surfaces();
        let source = "oo::class create C {method m {arg} {return $arg}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let class = &analysis.all_classes["::C"];
        let declaration = analysis.logical_source_class_declaration(class).unwrap();
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = SourceImage::document(source);
        let word = declaration
            .original_body_word(&image, input)
            .expect("actual issued definition body source");
        assert_eq!(
            source.get(word.content_span().unwrap().as_range()),
            Some("method m {arg} {return $arg}")
        );
        assert!(
            declaration
                .original_body_word(&SourceImage::document("changed"), input)
                .is_none()
        );
        let mut changed = analysis.clone();
        changed
            .all_classes
            .get_mut("::C")
            .unwrap()
            .methods
            .get_mut("m")
            .unwrap()
            .params
            .clear();
        assert!(
            changed
                .logical_source_class_declaration(&changed.all_classes["::C"])
                .is_none()
        );
        let empty_source = "oo::class create Empty {}";
        let empty = Analyser::new().analyse(empty_source, "tcl");
        let declaration = empty
            .logical_source_class_declaration(&empty.all_classes["::Empty"])
            .unwrap();
        let word = declaration
            .original_body_word(
                &SourceImage::document(empty_source),
                empty.resolved_input.as_ref().unwrap(),
            )
            .expect("empty original class body");
        assert!(word.content_span().unwrap().is_empty());
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            native
                .logical_source_class_declaration(&native.all_classes["::C"])
                .is_none()
        );
    }

    #[test]
    fn logical_member_insertions_keep_literal_name_data_and_current_side_owner() {
        crate::install_surfaces();
        let source = "oo::class create C {method {$literal} {} {}; method {two words} {} {}; method dynamic$name {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let class = &analysis.all_classes["::C"];
        for (name, expected) in [("$literal", "{$literal}"), ("two words", "{two words}")] {
            let method = &class.methods[name];
            let insertion = analysis
                .logical_source_member_insertion(class, MemberSide::Instance, method)
                .expect("actual static Logical method-name operand");
            assert_eq!(insertion.name(), name);
            assert_eq!(insertion.source_word(), expected);
            assert!(
                analysis
                    .logical_source_member_insertion(class, MemberSide::ClassObject, method)
                    .is_none()
            );
            assert!(
                analysis
                    .logical_source_member_insertion(class, MemberSide::Instance, &method.clone())
                    .is_none()
            );
        }
        let mut changed = analysis.clone();
        changed
            .all_classes
            .get_mut("::C")
            .unwrap()
            .methods
            .get_mut("$literal")
            .unwrap()
            .body_span = tcl_lexer::Span::new(0, 1);
        let class = &changed.all_classes["::C"];
        assert!(
            changed
                .logical_source_member_insertion(
                    class,
                    MemberSide::Instance,
                    &class.methods["$literal"]
                )
                .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        let class = &missing.all_classes["::C"];
        assert!(
            missing
                .logical_source_member_insertion(
                    class,
                    MemberSide::Instance,
                    &class.methods["$literal"]
                )
                .is_none()
        );
    }

    #[test]
    fn logical_family_insertions_require_selected_original_names() {
        crate::install_surfaces();
        for source in [
            "snit::type C {method {two words} {} {}}",
            "itcl::class C {method {two words} {} {}}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let class = &analysis.all_classes["::C"];
            let method = &class.methods["two words"];
            let insertion = analysis
                .logical_source_member_insertion(class, MemberSide::Instance, method)
                .expect("selected original family method-name operand");
            assert_eq!(insertion.name(), "two words");
            assert_eq!(insertion.source_word(), "{two words}");
            assert!(
                analysis
                    .logical_source_member_insertion(class, MemberSide::Instance, &method.clone())
                    .is_none()
            );
        }
    }

    #[test]
    fn logical_member_declarations_keep_actual_side_source_and_current_metadata() {
        crate::install_surfaces();
        let source = "oo::class create Base {method m {arg} {}; self method m {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let class = &analysis.all_classes["::Base"];
        let declaration = analysis
            .logical_source_class_declaration(class)
            .expect("actual Logical class walk");
        let instance = declaration
            .member(MemberSide::Instance, &class.methods["m"])
            .unwrap();
        let class_side = declaration
            .member(MemberSide::ClassObject, &class.class_methods["m"])
            .unwrap();
        assert_ne!(instance, class_side);
        assert!(
            declaration
                .member(MemberSide::ClassObject, &class.methods["m"])
                .is_none()
        );
        assert!(
            analysis
                .logical_source_class_declaration(&class.clone())
                .is_none()
        );
        let mut labels = analysis.clone();
        labels.all_classes.get_mut("::Base").unwrap().qualified_name = "display only".into();
        assert_eq!(
            labels.logical_source_class_declaration(&labels.all_classes["::Base"]),
            Some(declaration)
        );
        let mut changed = analysis.clone();
        changed
            .all_classes
            .get_mut("::Base")
            .unwrap()
            .methods
            .get_mut("m")
            .unwrap()
            .params
            .clear();
        assert!(
            changed
                .logical_source_class_declaration(&changed.all_classes["::Base"])
                .is_none()
        );
        let mut changed = analysis.clone();
        changed.all_classes.get_mut("::Base").unwrap().body_span = tcl_lexer::Span::new(0, 1);
        assert!(
            changed
                .logical_source_class_declaration(&changed.all_classes["::Base"])
                .is_none()
        );
        let mut changed = analysis.clone();
        changed.resolved_input = None;
        assert!(
            changed
                .logical_source_class_declaration(&changed.all_classes["::Base"])
                .is_none()
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            native
                .logical_source_class_declaration(&native.all_classes["::Base"])
                .is_none()
        );
    }
}

mod source_navigation_facet_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    #[test]
    fn logical_class_navigation_keeps_the_selected_factory_independent_of_module_body_syntax() {
        crate::install_surfaces();
        let source = "oo::class create helper {method run {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let class = &analysis.all_classes["::helper"];
        let declaration = analysis.logical_source_class_declaration(class).unwrap();
        let coordinate = declaration
            .source_candidate_coordinate()
            .expect("actual selected factory Name/body and current class correspondence");
        assert_eq!(
            coordinate.namespace,
            tcl_core_types::ByteNamespacePath::root()
        );
        assert_eq!(coordinate.simple.as_bytes(), b"helper");
        let mut without_module_body = declaration.clone();
        without_module_body.body_word = None;
        assert_eq!(
            without_module_body.source_candidate_coordinate(),
            Some(coordinate)
        );
        assert!(
            without_module_body
                .original_body_word(
                    &SourceImage::document(source),
                    analysis.resolved_input.as_ref().unwrap()
                )
                .is_none()
        );
        let detached = LogicalSourceClassDeclaration::capture(
            SourceImage::document(source),
            analysis.resolved_input.as_ref().unwrap().clone(),
            class,
        )
        .unwrap();
        assert!(detached.source_candidate_coordinate().is_none());
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            missing
                .logical_source_class_declaration(&missing.all_classes["::helper"])
                .is_none()
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            native
                .logical_source_class_declaration(&native.all_classes["::helper"])
                .is_none()
        );
    }
}

mod logical_relation_navigation_debt_tests {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::command_binding::LogicalSourceClassRelationTarget;

    #[test]
    fn relation_navigation_retains_unknown_prefix_as_conditional_applicability() {
        crate::install_surfaces();
        // `mystery` has an autoload entry, so the stock `unknown` may source a
        // file that defines anything; a bare undefined head would raise and
        // leave the class unreached (ruling #2427).
        let source = "set ::auto_index(mystery) {source lib.tcl}; mystery; oo::class create Child {superclass Base}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let child = &analysis.all_classes["::Child"];
        let statements = analysis
            .logical_source_class_relation_candidates(child)
            .unwrap();
        let operand = &statements[0].operands()[0];
        assert!(operand.has_earlier_unknown_mutations());
        assert!(matches!(
            operand.target(&analysis, child),
            Some(LogicalSourceClassRelationTarget::External(_))
        ));
        assert!(analysis.logical_source_direct_classes(child).is_none());
    }
}

mod logical_class_object_source_visibility_tests {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn direct_class_object_method_source_visibility_uses_the_retained_member_row() {
        crate::install_surfaces();
        let source = "oo::class create C {self method ping {} {return ok}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let class = &analysis.all_classes["::C"];
        let owner = analysis.logical_source_class_declaration(class).unwrap();
        let member = owner
            .member(MemberSide::ClassObject, &class.class_methods["ping"])
            .unwrap();
        assert_eq!(
            member.class_object_source_visibility(),
            Some(tcl_registry::definer::DeclaredMemberVisibility::Public)
        );
        let unexported = "oo::class create C {self method ping {} {return ok}; self unexport ping}";
        let analysis = Analyser::new().analyse(unexported, "tcl");
        let class = &analysis.all_classes["::C"];
        let owner = analysis.logical_source_class_declaration(class).unwrap();
        let member = owner
            .member(MemberSide::ClassObject, &class.class_methods["ping"])
            .unwrap();
        assert_eq!(
            member.class_object_source_visibility(),
            Some(tcl_registry::definer::DeclaredMemberVisibility::Unexported)
        );
        let instance = "oo::class create C {method ping {} {return ok}}";
        let analysis = Analyser::new().analyse(instance, "tcl");
        let class = &analysis.all_classes["::C"];
        let owner = analysis.logical_source_class_declaration(class).unwrap();
        let member = owner
            .member(MemberSide::Instance, &class.methods["ping"])
            .unwrap();
        assert!(member.class_object_source_visibility().is_none());
    }
}

mod unicode_member_insertion_controls {
    use tcl_compiler::analyser::MemberSide;
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn original_unicode_member_names_use_configured_source_construction() {
        crate::install_surfaces();
        for source in [
            "oo::class create C {method café {} {}}",
            "oo::class create C {method {two café words} {} {}}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let class = &analysis.all_classes["::C"];
            let method = class.methods.values().next().unwrap();
            let insertion = analysis
                .logical_source_member_insertion(class, MemberSide::Instance, method)
                .unwrap();
            assert_eq!(insertion.name(), method.name);
            assert!(tcl_syntax::word_rules::lexical_unicode_source_word_matches(
                insertion.source_word(),
                &method.name,
                analysis.body_lexer_config.unwrap()
            ));
            assert!(
                analysis
                    .logical_source_member_insertion(class, MemberSide::ClassObject, method)
                    .is_none()
            );
            assert!(
                analysis
                    .logical_source_member_insertion(class, MemberSide::Instance, &method.clone())
                    .is_none()
            );
        }
    }
}
