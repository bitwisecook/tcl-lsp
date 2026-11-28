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

//! Moved from `tcl-compiler/src/analyser/provider_definition.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;

use tcl_compiler::analyser::types::ClassDef;
use tcl_compiler::analyser::types::MetaclassProvenance;
use tcl_compiler::analyser::*;
use tcl_compiler::signature_scan::original_name::SourceOriginalNameOccurrence;
use tcl_lexer::Token;
use tcl_registry::ArgRole;
use tcl_registry::definer::DefinitionBodyGrammar;

use tcl_lexer::{SourceImage, Span};
use tcl_registry::definer::DefinitionMemberNamePurpose;

#[test]
fn clay_inventory_retains_original_class_and_method_sites() {
    crate::install_surfaces();
    let source = "::clay::define ::Probe {method connect {sock ip port} {return $sock}}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let declaration = analysis
        .original_class_declarations()
        .next()
        .expect("original class header");
    let class = declaration.metadata();
    assert_eq!(class.qualified_name, "::Probe");
    assert_eq!(declaration.declaration_site().offset, 0);
    let method = class
        .original_members
        .declarations()
        .next()
        .expect("original method words");
    assert_eq!(method.original_name_input().bytes(), b"connect");
    assert_eq!(
        method.name_purpose(),
        DefinitionMemberNamePurpose::TclOoMethod
    );
    assert_eq!(method.metadata().name_span, Span::new(31, 38));
    let image = SourceImage::document(source);
    assert_eq!(method.parameters_word().unwrap().image(), &image);
    assert_eq!(method.body_word().unwrap().image(), &image);
    assert_eq!(
        method
            .metadata()
            .params
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect::<Vec<_>>(),
        ["sock", "ip", "port"]
    );
}

#[test]
fn clay_inventory_uses_original_static_names_and_namespace_geometry() {
    crate::install_surfaces();
    for (source, expected, method_name) in [
        (
            r"clay::define C\u0041 {method {two words} {} {}}",
            "::CA",
            "two words",
        ),
        (
            "namespace eval ::box {clay::define Local {method m {} {}}}",
            "::box::Local",
            "m",
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let declaration = analysis
            .original_class_declarations()
            .next()
            .expect("original static class name");
        assert_eq!(declaration.metadata().qualified_name, expected);
        let method = declaration
            .metadata()
            .original_members
            .declarations()
            .next()
            .unwrap();
        assert_eq!(method.original_name_input().bytes(), method_name.as_bytes());
    }
}

#[test]
fn clay_inventory_refuses_computed_expanded_and_replaced_definers() {
    crate::install_surfaces();
    for source in [
        "clayish::define ::Wrong {method connect {} {}}",
        "set name ::Wrong; clay::define $name {method connect {} {}}",
        "{*}{clay::define ::Wrong} {method connect {} {}}",
        "proc ::clay::define args {}; ::clay::define ::Wrong {method connect {} {}}",
        "rename ::clay::define {}; ::clay::define ::Wrong {method connect {} {}}",
        "::clay::define ::Wrong method connect {} {}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            analysis.original_class_declarations().next().is_none(),
            "{source}"
        );
        assert!(!analysis.all_classes.contains_key("::Wrong"), "{source}");
    }
}

#[test]
fn clay_inventory_cannot_supply_installation_or_transformed_method_bodies() {
    crate::install_surfaces();
    let source = "clay::define ::Probe {method connect {} {}; constructor {} {}; destructor {}; Method changed dictargs {} {}; Class_Method factory {} {}; Ensemble generated {} {}}; ::Probe new";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let class = &analysis.all_classes["::Probe"];
    assert_eq!(class.original_members.declarations().count(), 1);
    assert!(
        class
            .original_special_members
            .declarations()
            .next()
            .is_none()
    );
    assert!(class.constructors.is_empty() && class.destructor.is_none());
    assert!(class.factory.is_none());
    assert!(class.inheritance_unknown && class.member_set_incomplete);
    assert!(
        tcl_compiler::registry_invocation::source_structure::source_class_declaration_at(
            source, &analysis, 0
        )
        .is_none()
    );
    let call = u32::try_from(source.find("::Probe new").unwrap()).unwrap();
    assert!(
        tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
            source, &analysis, call
        )
        .is_none()
    );
    let registry =
        tcl_compiler::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    assert!(
        tcl_compiler::signature_scan::extract_signatures(source, registry.commands())
            .classes
            .is_empty()
    );
}
