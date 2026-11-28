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

use super::*;

#[test]
fn counted_initial_body_owner_rejects_swapped_body_and_stale_image() {
    let source =
        "oo::class create C\\uD800 {method c {} {}}; oo::class create D\\uD801 {method d {} {}}";
    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(source, "tcl8.6");
    assert_eq!(analysis.original_counted_class_metadata.len(), 2);
    let records = &analysis.original_counted_class_metadata;
    assert!(
        records
            .iter()
            .all(|record| record.metadata().initial_method_declarations().is_some())
    );
    let declaration = crate::registry_invocation::source_structure::source_class_declaration_at(
        source, &analysis, 0,
    )
    .unwrap();
    assert!(
        analyser
            .counted_initial_body_methods(&declaration, records[1].metadata().body(), &[])
            .is_none()
    );
    let unchanged = std::sync::Arc::clone(&analyser.source);
    analyser.source = format!("#{unchanged}").into();
    assert!(
        analyser
            .counted_initial_body_methods(&declaration, records[0].metadata().body(), &[])
            .is_none()
    );
    analyser.source = unchanged;
    analyser.result = Analyser::new().analyse(source, "tcl9.0");
    assert!(
        analyser
            .counted_initial_body_methods(&declaration, records[0].metadata().body(), &[])
            .is_none()
    );
    analyser.result = analysis.clone();
    let mut foreign = Analyser::new();
    foreign.analyse(source, "tcl9.0");
    analyser.registry = foreign.registry.clone();
    assert!(
        analyser
            .counted_initial_body_methods(&declaration, records[0].metadata().body(), &[])
            .is_none()
    );
}

#[test]
fn logical_inline_member_words_require_one_complete_retained_source_suffix() {
    let source = "oo::class create C {method setup {} {oo::define C method added {arg} {return $arg}}}; C create object; object setup";
    let mut analyser = Analyser::new();
    analyser.result = analyser.analyse(source, "tcl");
    let input = analyser.result.resolved_input.as_ref().unwrap().clone();
    let offset = u32::try_from(source.find("oo::define").unwrap()).unwrap();
    let original = analyser
        .head_identities
        .source_bindings_ref()
        .original_logical_source_command_at_in_source(
            &input,
            &SourceImage::document(source),
            offset,
            input.lexer_config(),
        )
        .expect("genuine retained receiver-source inline command");
    let texts = &original.command().texts[2..];
    let tokens = &original.command().argv[2..];
    let words = analyser
        .original_logical_inline_member_words(texts, tokens)
        .expect("the actual original inline member suffix");
    assert_eq!(words.len(), 4);
    assert_eq!(words[0].try_text().unwrap(), "method");
    assert_eq!(words[1].try_text().unwrap(), "added");
    assert_eq!(words[2].try_text().unwrap(), "{arg}");
    assert_eq!(words[3].try_text().unwrap(), "{return $arg}");
    let mut changed = texts.to_vec();
    changed[1] = "renamed".into();
    assert!(
        analyser
            .original_logical_inline_member_words(&changed, tokens)
            .is_none()
    );
    let mut changed = tokens.to_vec();
    changed.swap(2, 3);
    assert!(
        analyser
            .original_logical_inline_member_words(texts, &changed)
            .is_none()
    );
    assert!(
        analyser
            .original_logical_inline_member_words(&texts[..3], &tokens[..3])
            .is_none(),
        "a prefix cannot masquerade as the whole member suffix"
    );
    analyser.result.resolved_input = None;
    assert!(
        analyser
            .original_logical_inline_member_words(texts, tokens)
            .is_none()
    );
    analyser.result.resolved_input = Some(input.clone());
    let mut config = input.lexer_config();
    config.strict_quoting = !config.strict_quoting;
    analyser.result.body_lexer_config = Some(config);
    assert!(
        analyser
            .original_logical_inline_member_words(texts, tokens)
            .is_none()
    );
    analyser.result.body_lexer_config = Some(input.lexer_config());
    analyser.source = format!("{}{}", analyser.source, ' ').into();
    assert!(
        analyser
            .original_logical_inline_member_words(texts, tokens)
            .is_none()
    );
}

#[test]
fn logical_member_names_retain_source_ledgers_without_native_word_admission() {
    let source = "oo::class create ::Meta {superclass oo::class; self method create {name body} {next $name $body}}";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(analysis.allows_retained_logical_declaration_advice());
    let class = &analysis.all_classes["::Meta"];
    let methods = class
        .original_members
        .methods(MemberSide::ClassObject)
        .expect("the genuine Logical original member inventory");
    let [method] = methods.as_slice() else {
        panic!("one actual ClassObject member");
    };
    assert_eq!(method.original_name_input().bytes(), b"create");
    let roles = method
        .original_parameter_names_and_body(&analysis)
        .expect("the same genuine Logical formal/body role owner");
    assert_eq!(
        roles.parameter_names().collect::<Vec<_>>(),
        vec!["name", "body"]
    );
    assert_eq!(roles.body_word(), method.body_word().unwrap());
    let key = method.original_name_input().original_word_key().unwrap();
    assert!(
        SignatureSourceNameKey::from_original_native_word(
            key.original_word(),
            tcl_syntax::word_rules::WordValueRules::from_config(&key.original_word().config()),
            key.policy(),
        )
        .is_none(),
        "source geometry cannot satisfy the Native word purpose"
    );
    let effects = class.original_relations.effects().collect::<Vec<_>>();
    let [effect] = effects.as_slice() else {
        panic!("the actual superclass source effect");
    };
    assert_eq!(effect.kind(), OriginalSourceClassRelationKind::Superclass);
    assert_eq!(
        effect.values().unwrap()[0].name_input().bytes(),
        b"oo::class"
    );
}

fn foreign_member_body_word() -> tcl_lexer::NativeWord {
    let foreign = super::super::Analyser::new().analyse(
        "oo::class create Foreign {method pick {arg} {return $arg}}",
        "tcl8.6",
    );
    foreign
        .original_class_declarations()
        .next()
        .unwrap()
        .metadata()
        .original_members
        .declarations()
        .next()
        .unwrap()
        .body_word()
        .unwrap()
        .clone()
}

#[test]
fn original_method_source_roles_retain_complete_words_across_routes_and_readonly_names() {
    // Implementation contract: naming.tcloo.original-member-body-source-roles
    // docs/design/analysis/name-resolution-proofs/tcloo-original-member-body-source-roles.md
    let source = "oo::class create C {method pick {arg} {return $arg}; renamemethod pick moved; foreach m {one two} {method $m {} {return body}}; forward proxy target fixed}";
    let analysis = super::super::Analyser::new().analyse(source, "tcl8.6");
    let class = analysis
        .original_class_declarations()
        .next()
        .unwrap()
        .metadata();
    let methods = class
        .original_members
        .methods(MemberSide::Instance)
        .unwrap();
    let moved = methods
        .iter()
        .find(|method| method.original_name_input().bytes() == b"moved")
        .unwrap();
    assert_eq!(moved.declaration().original_name_input().bytes(), b"pick");
    for method in methods.iter().filter(|method| method.body_word().is_some()) {
        let body = method.body_word().unwrap();
        assert_eq!(body.image(), &SourceImage::document(source));
        assert_eq!(body.config(), method.declaration().original_word().config());
        assert!(method.parameters_word().is_some());
        assert!(!body.group().expand);
        let dialect = method.source_dialect().unwrap();
        assert_eq!(dialect.tcl_version, Some(tcl_dialect::TclVersion::V8_6));
        assert_eq!(
            dialect.parameter_grammar(),
            Some(tcl_dialect::ParameterGrammar::Tcl)
        );
        assert_eq!(
            body.config().grammar_over(dialect.lexer_grammar),
            dialect.lexer_grammar
        );
    }
    let readonly = methods
        .iter()
        .filter(|method| method.declaration().static_occurrence().is_none())
        .collect::<Vec<_>>();
    assert_eq!(readonly.len(), 2);
    assert!(
        readonly
            .iter()
            .all(|method| method.parameters_word().is_some() && method.body_word().is_some())
    );
    for method in &readonly {
        let installer = method.declaration().source_installer().unwrap();
        assert!(installer.matches_source(
            &SourceImage::document(source),
            method.declaration().original_word().config()
        ));
        assert_eq!(installer.candidate().name, "foreach");
        assert_ne!(installer.obligations(), []);
        assert!(installer.site().offset < method.declaration().site().offset);
    }
    assert!(moved.declaration().source_installer().is_none());
    let forward = methods
        .iter()
        .find(|method| method.original_name_input().bytes() == b"proxy")
        .unwrap();
    assert!(forward.parameters_word().is_none());
    assert!(forward.body_word().is_none());
    let foreign_word = foreign_member_body_word();
    assert!(
        moved
            .clone()
            .with_body_role_words(None, Some(foreign_word), moved.source_dialect())
            .is_none()
    );
    let unknown = moved
        .clone()
        .with_body_role_words(
            moved.parameters_word().cloned(),
            moved.body_word().cloned(),
            None,
        )
        .unwrap();
    assert!(unknown.parameters_word().is_some());
    assert!(unknown.body_word().is_some());
    assert!(unknown.source_dialect().is_none());
    let jim = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let foreign_dialect = moved
        .clone()
        .with_body_role_words(
            moved.parameters_word().cloned(),
            moved.body_word().cloned(),
            Some(jim),
        )
        .unwrap();
    assert!(foreign_dialect.source_dialect().is_none());
}
