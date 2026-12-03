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

use tcl_compiler::signature_scan::scope::SignatureSourceLookup;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_compiler::signature_scan::*;
use tcl_registry::CommandRegistry;

#[test]
fn background_scan_keeps_opaque_slots_after_ui_maps_are_cleared() {
    crate::install_surfaces();
    let source = r"proc p\uD800 {} {return FIRST}
proc p\uD801 {} {return SECOND}
p\uD800
p\uD801";
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut result = extract_signatures(source, registry.facts());
    assert_eq!(result.procedure_declarations.len(), 2);
    let first = result.procedure_declarations[0]
        .source_name
        .as_ref()
        .unwrap();
    let second = result.procedure_declarations[1]
        .source_name
        .as_ref()
        .unwrap();
    assert_eq!(first.slot().simple.as_bytes(), b"p\xed\xa0\x80");
    assert_eq!(second.slot().simple.as_bytes(), b"p\xed\xa0\x81");
    assert_ne!(first.slot(), second.slot());
    let calls = result
        .command_invocations
        .iter()
        .filter(|invocation| {
            [
                source.rfind(r"p\uD800").unwrap(),
                source.rfind(r"p\uD801").unwrap(),
            ]
            .contains(&(invocation.range.start() as usize))
        })
        .filter_map(|invocation| invocation.original_name_input.clone())
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 2);
    result.procs.clear();
    let root = tcl_names::namespace::SignatureNamespaceScope::root(Some(calls[0].policy()));
    let first = result.procedures_for_original_name(&calls[0], &root);
    let second = result.procedures_for_original_name(&calls[1], &root);
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_ne!(first[0].name_range, second[0].name_range);
}

#[test]
fn escaped_namespace_and_name_keep_complete_native_producers() {
    crate::install_surfaces();
    let source = r"namespace eval N\u0000tail {proc p\u0069ck {} {return BODY}; pick}";
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let result = extract_signatures(source, registry.facts());
    assert_eq!(result.procedure_declarations.len(), 1);
    let declaration = &result.procedure_declarations[0];
    let name = declaration.source_name.as_ref().unwrap();
    assert_eq!(
        name.slot().namespace.as_segments()[0].as_bytes(),
        b"N\xc0\x80tail"
    );
    assert_eq!(name.slot().simple.as_bytes(), b"pick");
    let call = result
        .command_invocations
        .iter()
        .find(|invocation| {
            invocation.range.start() == u32::try_from(source.rfind("pick").unwrap()).unwrap()
        })
        .unwrap();
    let input = call.original_name_input.as_ref().unwrap();
    let lookup =
        SignatureSourceLookup::from_input(declaration.body_namespace.clone(), input).unwrap();
    assert_eq!(lookup.candidates().unwrap()[0], *name.slot());
    assert_eq!(
        result
            .procedures_for_original_name(input, &declaration.body_namespace)
            .len(),
        1
    );
}

#[test]
fn dynamic_and_expanded_heads_do_not_borrow_literal_word_identity() {
    crate::install_surfaces();
    let source = "$head\n{*}{p a}";
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let result = extract_signatures(source, registry.facts());
    assert!(
        result
            .command_invocations
            .iter()
            .all(|invocation| invocation.original_name_input.is_none())
    );
    let image = tcl_lexer::SourceImage::document("p");
    let line = scope::SignatureSourceNameValue::from_original_source_line(
        &image,
        0,
        tcl_lexer::LexerConfig::from_grammar(registry.profile().unwrap().grammar),
        tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6),
    )
    .unwrap();
    let lookup = SignatureSourceLookup::from_input(
        tcl_names::namespace::SignatureNamespaceScope::root(Some(line.policy())),
        &SignatureSourceNameInput::OriginalValue(line),
    )
    .unwrap();
    assert!(lookup.original_name_key().is_none());
    assert!(lookup.original_name_input().is_some());
}
