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

//! Moved from `tcl-compiler/src/analyser/variable_source_declarations.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::analyser::Scope;
use tcl_compiler::analyser::VarDef;

use tcl_compiler::analyser::*;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_compiler::signature_scan::variable_symbol::OriginalVariableAliasTemplate;
use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;
use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;

use tcl_compiler::analyser::Analyser;

fn variable_at(scope: &Scope, offset: u32) -> Option<&VarDef> {
    scope
        .variables
        .values()
        .find(|variable| variable.definition_span.start() == offset)
        .or_else(|| {
            scope
                .children
                .iter()
                .find_map(|child| variable_at(child, offset))
        })
}

#[test]
fn logical_alias_target_definitions_use_original_symbols_and_actual_frame_selection() {
    crate::install_surfaces();
    for (source, target) in [
        ("proc p {} {upvar ::ns::value alias}", "::ns::value"),
        (
            "namespace eval ns {proc p {} {upvar #0 value alias}}",
            "::value",
        ),
        ("proc p {i} {upvar ::ns::array($i) alias}", "::ns::array"),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let image = SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        let variable = analysis
            .global_scope
            .variables
            .get(target)
            .unwrap_or_else(|| {
                panic!(
                    "actual source target {target}: {:?}",
                    analysis.global_scope.variables
                )
            });
        let declaration = analysis
            .original_variable_declaration_in_source(&image, config, variable)
            .expect("typed original target declaration");
        assert_eq!(
            declaration.symbol().checked_c_namespace_key().as_deref(),
            Some(target)
        );
        let mut report_only = analysis.clone();
        let record = report_only.global_scope.variables.get_mut(target).unwrap();
        record.name = "unrelated reporting label".to_owned();
        assert_eq!(
            report_only
                .original_variable_declaration_in_source(
                    &image,
                    config,
                    report_only.global_scope.variables.get(target).unwrap(),
                )
                .unwrap()
                .symbol(),
            declaration.symbol()
        );
    }
    for source in [
        "proc p {} {upvar value alias}",
        "namespace eval ns {proc p {level} {upvar $level value alias}}",
        "proc p {which} {upvar ::ns::$which alias}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(analysis.global_scope.variables.is_empty(), "{source}");
    }
}

#[test]
fn logical_cursor_frames_follow_actual_empty_bodies_and_refuse_unselected_braces() {
    crate::install_surfaces();
    let source = "proc outer {outerLocal} {\n if 1 { #IF\n }\n namespace eval A { #NS\n }\n unregistered { #UNKNOWN\n }\n proc inner {innerLocal} { #INNER\n }\n set value [ #SUB\n list $outerLocal]\n}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let formal = analysis
        .original_variable_symbol_in_source(
            &image,
            config,
            u32::try_from(source.find("outerLocal").unwrap()).unwrap(),
        )
        .unwrap();
    let tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSlot::Local {
        frame: outer,
        ..
    } = formal.symbol().slot()
    else {
        panic!("source procedure frame");
    };
    for marker in ["#IF", "#SUB"] {
        assert_eq!(
            analysis
                .original_variable_frame_in_source(
                    &image,
                    config,
                    u32::try_from(source.find(marker).unwrap()).unwrap(),
                )
                .as_ref(),
            Some(outer)
        );
    }
    for marker in ["#NS", "#UNKNOWN"] {
        assert!(
            analysis
                .original_variable_frame_in_source(
                    &image,
                    config,
                    u32::try_from(source.find(marker).unwrap()).unwrap(),
                )
                .is_none()
        );
    }
    let inner = analysis
        .original_variable_frame_in_source(
            &image,
            config,
            u32::try_from(source.find("#INNER").unwrap()).unwrap(),
        )
        .expect("genuine empty nested procedure body");
    assert_ne!(&inner, outer);
    let inner_formal = analysis
        .original_variable_symbol_in_source(
            &image,
            config,
            u32::try_from(source.find("innerLocal").unwrap()).unwrap(),
        )
        .unwrap();
    let tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSlot::Local {
        frame,
        ..
    } = inner_formal.symbol().slot()
    else {
        panic!("nested source procedure frame");
    };
    assert_eq!(&inner, frame);
    let mut changed = config;
    changed.strict_quoting = !changed.strict_quoting;
    assert!(
        analysis
            .original_variable_frame_in_source(
                &image,
                changed,
                u32::try_from(source.find("#IF").unwrap()).unwrap(),
            )
            .is_none()
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_formal_fields_keep_original_list_topology_and_the_body_frame() {
    crate::install_surfaces();
    let source = "proc p {first {second {two words}} args} {list $first $second $args}; proc q {first} {return $first}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    for name in ["first", "second", "args"] {
        let declaration = analysis
            .original_variable_symbol_in_source(
                &image,
                config,
                u32::try_from(source.find(name).unwrap()).unwrap(),
            )
            .expect("original formal-list name field");
        let read = analysis
            .original_variable_symbol_in_source(
                &image,
                config,
                u32::try_from(source.find(&format!("${name}")).unwrap()).unwrap(),
            )
            .expect("actual procedure-body reference");
        assert_eq!(declaration.symbol(), read.symbol());
        assert_eq!(
            declaration.rename_span().unwrap().len(),
            u32::try_from(name.len()).unwrap()
        );
        assert!(!analysis.original_variable_rename_is_complete(read.symbol()));
    }
    let first = analysis
        .original_variable_symbol_in_source(
            &image,
            config,
            u32::try_from(source.find("$first").unwrap()).unwrap(),
        )
        .unwrap();
    let last = analysis
        .original_variable_symbol_in_source(
            &image,
            config,
            u32::try_from(source.rfind("$first").unwrap()).unwrap(),
        )
        .unwrap();
    assert_ne!(first.symbol(), last.symbol());
    let mut changed = analysis.clone();
    changed
        .resolved_input
        .as_mut()
        .unwrap()
        .config
        .strict_quoting = !config.strict_quoting;
    assert!(
        changed
            .original_variable_symbol_in_source(
                &image,
                config,
                u32::try_from(source.find("first").unwrap()).unwrap(),
            )
            .is_none()
    );

    let source = "proc p {same same} {return $same}";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(
        analysis
            .original_variable_symbol_in_source(
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap(),
                u32::try_from(source.find("same").unwrap()).unwrap(),
            )
            .is_none()
    );
}

#[cfg(any())] // P04-TODO
#[test]
fn logical_nested_source_locals_keep_the_actual_declaration_frame() {
    crate::install_surfaces();
    let source =
        "proc p {} {if 1 {set local VALUE; puts $local}}; proc q {} {set local OTHER; puts $local}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let mut symbols = Vec::new();
    for (definition, read) in [
        (
            source.find("local VALUE").unwrap(),
            source.find("$local").unwrap(),
        ),
        (
            source.find("local OTHER").unwrap(),
            source.rfind("$local").unwrap(),
        ),
    ] {
        let variable =
            variable_at(&analysis.global_scope, u32::try_from(definition).unwrap()).unwrap();
        let declaration = analysis
            .original_variable_declaration_in_source(&image, config, variable)
            .expect("genuine original local source declaration");
        let occurrence = analysis
            .original_variable_symbol_in_source(&image, config, u32::try_from(read).unwrap())
            .expect("genuine original local source reference");
        assert_eq!(declaration.symbol(), occurrence.symbol());
        assert!(!occurrence.symbol().is_namespace());
        symbols.push(occurrence.symbol());
    }
    assert_ne!(symbols[0], symbols[1]);
    let mut changed = analysis.clone();
    changed
        .resolved_input
        .as_mut()
        .unwrap()
        .config
        .strict_quoting = !config.strict_quoting;
    assert!(
        changed
            .original_variable_symbol_in_source(
                &image,
                config,
                u32::try_from(source.find("$local").unwrap()).unwrap()
            )
            .is_none()
    );
}

#[test]
fn logical_source_coordinates_preserve_literal_sigils_and_refuse_namespace_alternatives() {
    crate::install_surfaces();
    let source = "set {$literal} VALUE; puts ${$literal}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let variable = analysis.global_scope.variables.get("$literal").unwrap();
    let declaration = analysis
        .original_variable_declaration_in_source(&image, config, variable)
        .unwrap();
    let read = analysis
        .original_variable_symbol_in_source(
            &image,
            config,
            u32::try_from(source.find("${$literal}").unwrap()).unwrap(),
        )
        .unwrap();
    assert_eq!(declaration.symbol(), read.symbol());
    assert_eq!(read.original_name_input().bytes(), b"$literal");

    let source = "namespace eval A {set local VALUE; puts $local}";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(
        analysis
            .original_variable_symbol_in_source(
                &SourceImage::document(source),
                analysis.body_lexer_config.unwrap(),
                u32::try_from(source.find("$local").unwrap()).unwrap()
            )
            .is_none()
    );
}

#[test]
fn original_variable_declaration_join_requires_the_owned_record_and_current_source() {
    crate::install_surfaces();
    let source = "set actual 1; puts $actual";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    assert_eq!(analysis.global_scope.variables.len(), 1);
    let variable = analysis.global_scope.variables.values().next().unwrap();
    let declaration = analysis
        .original_variable_declaration_in_source(&image, config, variable)
        .expect("actual source declaration and owned record");
    assert_eq!(declaration.declaration_span(), variable.definition_span);
    assert!(declaration.original_occurrence().is_some());
    assert!(declaration.alias_template().is_none());
    let mut report_only = analysis.clone();
    report_only
        .global_scope
        .variables
        .values_mut()
        .next()
        .unwrap()
        .name = "REPORT_ONLY".to_owned();
    let changed_label = report_only.global_scope.variables.values().next().unwrap();
    let unchanged = report_only
        .original_variable_declaration_in_source(&image, config, changed_label)
        .expect("reporting names do not authenticate declarations");
    assert_eq!(unchanged.symbol(), declaration.symbol());
    let copied = variable.clone();
    assert!(
        analysis
            .original_variable_declaration_in_source(&image, config, &copied)
            .is_none()
    );
    assert!(
        analysis
            .original_variable_declaration_in_source(
                &SourceImage::document("set actual 2; puts $actual"),
                config,
                variable,
            )
            .is_none()
    );
    let mut changed = config;
    changed.leading_bom = match config.leading_bom {
        tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
        tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
    };
    assert!(
        analysis
            .original_variable_declaration_in_source(&image, changed, variable)
            .is_none()
    );
}

#[test]
fn original_variable_declaration_join_refuses_changed_definitions_and_unowned_scopes() {
    crate::install_surfaces();
    let source = "set actual 1; puts $actual";
    let analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let read = u32::try_from(source.find("$actual").unwrap()).unwrap();
    let mut changed_definition = analysis.clone();
    changed_definition
        .global_scope
        .variables
        .values_mut()
        .next()
        .unwrap()
        .definition_span = analysis
        .original_variable_symbol_at_offset(read)
        .unwrap()
        .span();
    let variable = changed_definition
        .global_scope
        .variables
        .values()
        .next()
        .unwrap();
    assert!(
        changed_definition
            .original_variable_declaration_in_source(&image, config, variable)
            .is_none()
    );
    let mut moved = analysis.clone();
    let (_, variable) = moved.global_scope.variables.drain().next().unwrap();
    let mut foreign_scope = Scope::new(tcl_compiler::analyser::ScopeKind::Namespace, "REPORT_ONLY");
    foreign_scope
        .variables
        .insert("REPORT_ONLY".to_owned(), variable);
    moved.global_scope.children.push(foreign_scope);
    let variable = moved
        .global_scope
        .children
        .last()
        .unwrap()
        .variables
        .values()
        .next()
        .unwrap();
    assert!(
        moved
            .original_variable_declaration_in_source(&image, config, variable)
            .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let variable = missing.global_scope.variables.values().next().unwrap();
    assert!(
        missing
            .original_variable_declaration_in_source(&image, config, variable)
            .is_none()
    );
}

#[test]
fn original_variable_declaration_join_keeps_source_identity_after_reporting_scope_move() {
    crate::install_surfaces();
    let source = "set actual 1; puts $actual";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let variable = analysis.global_scope.variables.values().next().unwrap();
    let symbol = analysis
        .original_variable_declaration_in_source(&image, config, variable)
        .expect("actual original declaration")
        .symbol()
        .clone();
    let original = std::mem::replace(
        &mut analysis.global_scope,
        Scope::new(tcl_compiler::analyser::ScopeKind::Namespace, "REPORT_ONLY"),
    );
    analysis.global_scope.children.push(original);
    let variable = analysis.global_scope.children[0]
        .variables
        .values()
        .next()
        .unwrap();
    let declaration = analysis
        .original_variable_declaration_in_source(&image, config, variable)
        .expect("intact original producer belongs to the same source");
    assert_eq!(declaration.symbol(), &symbol);
    assert!(declaration.original_occurrence().is_some());
}

#[test]
fn original_alias_declaration_join_keeps_template_obligations_and_frame() {
    crate::install_surfaces();
    let source = "proc p {i} {upvar ::n::a($i) data; lappend data value; puts $data}";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(
        analysis
            .resolved_input
            .as_ref()
            .unwrap()
            .has_logical_source_name_context()
    );
    let image = SourceImage::document(source);
    let config = analysis.body_lexer_config.unwrap();
    let span = u32::try_from(source.find(" data;").unwrap() + 1).unwrap();
    let mut pending = vec![&analysis.global_scope];
    let mut selected = Vec::new();
    while let Some(scope) = pending.pop() {
        selected.extend(
            scope
                .variables
                .values()
                .filter(|variable| variable.definition_span.start() == span),
        );
        pending.extend(&scope.children);
    }
    assert_eq!(selected.len(), 1);
    let declaration = analysis
        .original_variable_declaration_in_source(&image, config, selected[0])
        .expect("actual original alias declaration");
    let alias = declaration
        .alias_template()
        .expect("conditional alias only");
    assert!(declaration.original_occurrence().is_none());
    assert_eq!(alias.declaration_span(), selected[0].definition_span);
    assert_eq!(alias.local_name().as_bytes(), b"data");
    assert_eq!(alias.obligations().len(), 3);
    assert_eq!(declaration.symbol(), alias.target_symbol());
    assert_eq!(
        declaration.original_name_input(),
        alias.original_name_input()
    );
    assert_eq!(alias.original_frame().lexer_config(), config);
}
