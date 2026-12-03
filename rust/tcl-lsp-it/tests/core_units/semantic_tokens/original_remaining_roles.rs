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
use tcl_compiler::analyser::{Analyser, AnalysisResult};
const IRULES_TOKENS: tcl_lsp_core::semantic_tokens::TokenHighlighter<'static> =
    tcl_lsp_core::semantic_tokens::TokenHighlighter::new(
        tcl_ide_f5::irules_tokens::IRULES_TOKEN_CONTRIBUTORS,
    );
use tcl_lsp_core::semantic_tokens::legend_token_modifiers;

fn colour_at(
    source: &str,
    analysis: &AnalysisResult,
    needle: &str,
    last: bool,
    kind: &str,
) -> bool {
    let offset = if last {
        source.rfind(needle)
    } else {
        source.find(needle)
    }
    .unwrap();
    let position =
        tcl_lexer::LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
    let expected = u32::try_from(
        legend_token_types()
            .iter()
            .position(|name| *name == kind)
            .unwrap(),
    )
    .unwrap();
    let tokens = IRULES_TOKENS.full_with_cu_and_analysis(
        source,
        analysis.resolved_profile().unwrap(),
        analysis.resolved_registry().unwrap(),
        None,
        Some(analysis),
    );
    let (mut line, mut column) = (0, 0);
    for token in tokens.data.chunks(5) {
        if token[0] > 0 {
            line += token[0];
            column = token[1];
        } else {
            column += token[1];
        }
        if line == position.line && column == position.character.get() && token[3] == expected {
            return true;
        }
    }
    false
}

#[test]
fn original_property_roles_refuse_foreign_producer_input() {
    super::super::install_surfaces();
    let source = r"oo::configurable create C {property p\uD800}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    assert!(colour_at(source, &analysis, r"p\uD800", false, "method"));
    let mut foreign = analysis.clone();
    foreign.original_class_metadata = Analyser::new()
        .analyse(source, "tcl9.1")
        .original_class_metadata;
    assert!(!colour_at(source, &foreign, r"p\uD800", false, "method"));
}

#[test]
fn counted_class_head_rejects_swapped_reference_and_duplicate_record() {
    super::super::install_surfaces();
    let source = r"oo::class create C\uD800 {}
oo::class create C\uD801 {}
C\uD800 new
C\uD801 new
";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let first = u32::try_from(source.find(r"C\uD800 new").unwrap()).unwrap();
    let second = u32::try_from(source.find(r"C\uD801 new").unwrap()).unwrap();
    let mut swapped = analysis.clone();
    let second_reference = swapped
        .command_invocations
        .iter()
        .find(|row| row.range.start() == second && row.lookup.is_execution_site())
        .unwrap()
        .resolved_command_reference
        .clone();
    swapped
        .command_invocations
        .iter_mut()
        .find(|row| row.range.start() == first && row.lookup.is_execution_site())
        .unwrap()
        .resolved_command_reference = second_reference;
    assert!(!colour_at(source, &swapped, r"C\uD800 new", false, "class"));
    let mut duplicate = analysis.clone();
    duplicate
        .original_counted_class_metadata
        .push(duplicate.original_counted_class_metadata[0].clone());
    assert!(!colour_at(
        source,
        &duplicate,
        r"C\uD800 new",
        false,
        "class"
    ));
    let mut foreign = analysis.clone();
    foreign.original_counted_class_metadata = Analyser::new()
        .analyse(source, "tcl9.0")
        .original_counted_class_metadata;
    assert!(!colour_at(source, &foreign, r"C\uD800 new", false, "class"));
}

#[test]
fn counted_empty_class_head_refuses_shadow_and_unresolved_observer() {
    super::super::install_surfaces();
    for source in [
        r"oo::class create C\uD800 {}; rename C\uD800 {}; C\uD800 new",
        r"oo::class create C\uD800 {}; rename C\uD800 {}; proc C\uD800 args {}; C\uD800 new",
        r"oo::class create C\uD800 {}; proc change args {rename C\uD800 {}}; trace add execution C\uD800 enter change; C\uD800 new",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(
            analysis.original_counted_class_metadata.len(),
            1,
            "{source}"
        );
        assert!(
            !colour_at(source, &analysis, r"C\uD800 new", true, "class"),
            "{source}"
        );
    }
}

#[test]
fn original_oo_roles_do_not_use_final_members_for_an_earlier_or_stale_call() {
    super::super::install_surfaces();
    let source = "oo::class create C {}; C create object\nobject later\noo::define C {method later {} {return OK}}\nobject later\n";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(!colour_at(source, &analysis, "later", false, "method"));
    analysis.all_classes.clear();
    let stale = format!("{source} ");
    assert!(!colour_at(&stale, &analysis, "later", true, "method"));
}

#[test]
fn original_property_roles_keep_counted_declarations_separate_from_accessors() {
    super::super::install_surfaces();
    let source =
        r"oo::configurable create C {property p\uD800 -kind readable p\uD801 -kind writable}";
    let mut analysis = Analyser::new().analyse(source, "tcl9.1");
    assert_eq!(
        analysis
            .original_class_declarations()
            .next()
            .unwrap()
            .metadata()
            .original_properties
            .declarations()
            .count(),
        2
    );
    analysis.all_classes.clear();
    analysis.global_scope.classes.clear();
    for name in [r"p\uD800", r"p\uD801"] {
        assert!(colour_at(source, &analysis, name, false, "method"));
    }
    let stale = format!("{source} ");
    assert!(!colour_at(&stale, &analysis, r"p\uD800", false, "method"));
}

#[test]
fn original_vendor_token_roles_require_supported_header_units_and_current_source() {
    super::super::install_surfaces();
    let source = "proc helper {} {}\nproc p\\uD800 {} {}\nwhen HTTP_REQUEST {}\n";
    let mut analysis = Analyser::new().analyse(source, "f5-irules");
    analysis.all_procs.clear();
    analysis.all_defined_symbols.clear();
    analysis.global_scope.procs.clear();
    analysis.global_scope.defined_symbols.clear();
    assert!(colour_at(source, &analysis, "helper", false, "function"));
    assert!(colour_at(source, &analysis, "HTTP_REQUEST", false, "event"));
    let stale = format!("# displaced\n{source}");
    assert!(!colour_at(
        &stale,
        &analysis,
        "HTTP_REQUEST",
        false,
        "event"
    ));
    let _ = legend_token_modifiers();
}
