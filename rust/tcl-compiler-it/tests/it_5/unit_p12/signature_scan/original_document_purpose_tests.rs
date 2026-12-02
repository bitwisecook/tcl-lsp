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

//! Moved from `tcl-compiler/src/signature_scan/mod.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::signature_scan::*;

#[test]
fn complete_document_signature_ingress_keeps_root_and_nested_bom_roles_dialect_aware() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Source declarations/geometry only, without procedure creation or execution.
    let source =
        "\u{feff}proc visible {} {}\nif 1 {\u{feff}proc hidden {} {}}\nif 1 {proc nested {} {}}";
    for name in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jim",
        "f5-irules",
        "f5-iapps",
        "f5-tmsh",
    ] {
        let environment = tcl_registry::model::resolve_known_environment(name).expect(name);
        let context = environment.default_context_registry();
        let registry = context.commands();
        let grammar = registry.profile().expect("actual selected profile").grammar;
        let scan = extract_signatures(source, registry.facts());
        assert_eq!(
            scan.procs.contains_key("::visible"),
            grammar.script_skips_leading_bom,
            "{name}"
        );
        assert!(
            !scan.procs.contains_key("::hidden"),
            "{name}: nested BOM is content"
        );
        let nested = scan.procs.get("::nested").expect(name);
        assert_eq!(source.get(nested.name_range.as_range()), Some("nested"));
        if grammar.script_skips_leading_bom {
            let visible = scan.procs.get("::visible").unwrap();
            assert_eq!(source.get(visible.name_range.as_range()), Some("visible"));
        }
    }
}

#[test]
fn configured_signature_ingress_retains_explicit_content_and_custom_full_policy() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    let environment = tcl_registry::model::resolve_known_environment("tcl9.1").unwrap();
    let context = environment.default_context_registry();
    let registry = context.commands();
    let parent = tcl_lexer::LexerConfig {
        strict_quoting: true,
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        base_line: 17,
        ..tcl_lexer::LexerConfig::for_file_grammar(environment.grammar())
    };
    let source =
        "\u{feff}proc visible {} {}\nif 1 {\u{feff}proc hidden {} {}}\nif 1 {proc nested {} {}}";
    let document = extract_signatures_with_config(source, parent, registry.facts());
    assert!(document.procs.contains_key("::visible"));
    assert!(!document.procs.contains_key("::hidden"));
    assert!(document.procs.contains_key("::nested"));
    let child_config = tcl_lexer::SourceSegmentationPurpose::NestedScript.config(parent);
    let script = extract_signatures_with_config(source, child_config, registry.facts());
    assert!(!script.procs.contains_key("::visible"));
    assert!(!script.procs.contains_key("::hidden"));
    assert!(script.procs.contains_key("::nested"));
    let original = script
        .command_invocations
        .iter()
        .find(|call| call.name == "\u{feff}proc" && call.range.start() == 0)
        .unwrap();
    assert_eq!(source.get(original.range.as_range()), Some("\u{feff}proc"));
}
