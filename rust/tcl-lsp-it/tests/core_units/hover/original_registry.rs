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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_assist::hover::{Hover, hover as hover_at_position, hover_with_profile};

fn at(source: &str, analysis: &AnalysisResult, needle: &str) -> Option<Hover> {
    let offset = u32::try_from(source.rfind(needle)? + 1).ok()?;
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    hover_with_profile(
        source,
        position.line,
        position.character.get(),
        analysis,
        Some(tcl_catalogue::registry_for_dialect("jim").facts()),
        tcl_catalogue::profile_for_dialect("jim"),
    )
}

fn tk_source_analysis(source: &str) -> AnalysisResult {
    let environment = tcl_registry::model::ingress::resolve_environment("tk");
    let profile = environment.analyser_profile();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    tcl_irules::analyser()
        .with_resolved_input(input)
        .analyse(source, "tk")
}

#[test]
fn spectcl_property_rows_hover_from_the_document_registry() {
    super::super::install_surfaces();
    let source = "speclib mylib 1 {\n    command mylib::x {\n        arity 1\n        hover {\n            summary {Do a thing.}\n        }\n    }\n}\n";
    let analysis = tcl_irules::analyser().analyse(source, "spectcl");
    let arity = hover_at_position(source, 2, 9, &analysis, None).expect("property row");
    assert!(
        arity
            .value
            .contains("Declare how many argument words the call takes."),
        "{arity:?}"
    );
    assert!(arity.value.contains("Closed document member"), "{arity:?}");
    let operand = hover_at_position(source, 2, 14, &analysis, None);
    assert!(
        operand
            .as_ref()
            .is_none_or(|hover| !hover.value.contains("Closed document member")),
        "{operand:?}"
    );
}

#[test]
fn tk_source_hover_keeps_declared_prerequisite_and_unresolved_availability() {
    super::super::install_surfaces();
    let source = "button .b -text hi\npack .b\n";
    let analysis = tk_source_analysis(source);
    let card = at(source, &analysis, "button").expect("current Tk source descriptor");
    assert!(card.value.contains("Create and manipulate a button widget"));
    assert!(card.value.contains("Declared provider: `Tk`"));
    assert!(
        card.value
            .contains("**Declared prerequisite**: `package require Tk`")
    );
    assert!(
        card.value
            .contains("Whether this prerequisite is already supplied at runtime is unresolved")
    );
    assert!(card.value.contains("command availability is unresolved"));
    assert!(!card.value.contains("**Requires**:"));
    assert_eq!(
        analysis.package_requires,
        [] as [tcl_binding::signature_scan::types::SignaturePackageRequire; 0]
    );
}

#[test]
fn original_registry_hover_uses_actual_heads_subcommands_options_and_origins() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    for (source, needle, expected) in [
        ("puts hello", "puts", "built-in command"),
        ("string length value", "length", "`string length`"),
        (
            "regexp -nocase pattern text",
            "-nocase",
            "option of `regexp`",
        ),
        ("info object class ::C", "class", "`info object class`"),
        (
            "namespace ensemble configure ::E -namespace",
            "-namespace",
            "option of `namespace ensemble configure`",
        ),
        ("string {*}{length value}", "length", "`string length`"),
        (
            "interp alias {} rx {} regexp\nrx -nocase pattern text",
            "-nocase",
            "option of `regexp`",
        ),
    ] {
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let selected = at(source, &analysis, needle).expect(source);
        assert!(
            selected.value.contains(expected),
            "{source}: {}",
            selected.value
        );
    }
    for source in [
        "puts string",
        "regexp -nocase pattern string",
        "interp alias {} size {} string length\nsize length",
        "puts {-nocase}",
        "# string length value",
        "set data {string length value}",
    ] {
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let needle = if source.contains("length") {
            "length"
        } else if source.contains("string") {
            "string"
        } else {
            "-nocase"
        };
        assert!(at(source, &analysis, needle).is_none(), "{source}");
    }
}

#[test]
fn original_registry_head_hover_lists_only_retained_version_subcommands() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let source = "info patchlevel";
    for (dialect, frame, coroutine, object, cmdtype) in [
        ("tcl8.4", false, false, false, false),
        ("tcl8.5", true, false, false, false),
        ("tcl8.6", true, true, true, false),
        ("tcl9.0", true, true, true, true),
        ("tcl9.1", true, true, true, true),
    ] {
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        let hover = at(source, &analysis, "info").expect(dialect);
        let names = hover
            .value
            .lines()
            .find_map(|line| line.strip_prefix("Subcommands: "))
            .expect("available info subcommands")
            .split(", ")
            .collect::<Vec<_>>();
        assert!(names.contains(&"exists"), "{dialect}: {}", hover.value);
        for (name, expected) in [
            ("frame", frame),
            ("coroutine", coroutine),
            ("object", object),
            ("cmdtype", cmdtype),
            ("version", false),
            ("stacktrace", false),
        ] {
            assert_eq!(names.contains(&name), expected, "{dialect}: {name}");
        }
    }
}

#[test]
fn original_registry_operand_hover_keeps_parent_nested_and_option_availability() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    for (dialect, tcloo, later_info) in [
        ("tcl8.4", false, false),
        ("tcl8.5", false, false),
        ("tcl8.6", true, false),
        ("tcl9.0", true, true),
        ("tcl9.1", true, true),
    ] {
        for (source, needle, expected) in [
            ("info coroutine", "coroutine", tcloo),
            ("info object class ::C", "class", tcloo),
            ("info object creationid ::C", "creationid", later_info),
        ] {
            let analysis = tcl_irules::analyser().analyse(source, dialect);
            assert_eq!(
                at(source, &analysis, needle).is_some(),
                expected,
                "{dialect}: {source}"
            );
        }
    }
    for (dialect, admitted) in [
        ("tcl8.4", false),
        ("tcl8.5", false),
        ("tcl8.6", true),
        ("tcl9.0", true),
        ("tcl9.1", true),
    ] {
        let source = "lsort -stride 2 {a b}";
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        let option = at(source, &analysis, "-stride").expect("exact source option metadata");
        assert_eq!(
            option.value.contains("Not available in the active dialect"),
            !admitted,
            "{dialect}: {}",
            option.value
        );
    }
    for (dialect, jim) in [("jim", true), ("tcl8.6", false)] {
        let source = "info version";
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        assert_eq!(at(source, &analysis, "version").is_some(), jim);
        let source = "regexp -about {(a)}";
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        // Jim's selected descriptor omits this C option entirely. The
        // retained excluded rows tested above are a separate source case.
        let option = at(source, &analysis, "-about");
        if jim {
            assert!(option.is_none(), "Jim must not borrow the C option row");
        } else {
            let option = option.expect("selected C source option metadata");
            assert!(!option.value.contains("Not available in the active dialect"));
        }
    }
    let source = "namespace ensemble configure -namespace ::example";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    assert!(at(source, &analysis, "-namespace").is_none());
}

#[test]
fn original_registry_profile_hover_uses_selected_descriptor_and_complete_input() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    for (source, needle, expected) in [
        (
            "ACCESS::log TEXT\n",
            "ACCESS::log",
            "**Requires**: ACCESS profile",
        ),
        (
            "DIAMETER::retransmission_default\n",
            "DIAMETER::retransmission_default",
            "**Requires**: profile DIAMETER or DIAMETERSESSION or DIAMETER_ENDPOINT",
        ),
    ] {
        let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
        let advice =
            at(source, &analysis, needle).expect("actual selected source command metadata");
        assert!(advice.value.contains(expected), "{}", advice.value);
        let changed = source.replace(needle, "OTHER::command");
        assert!(at(&changed, &analysis, "OTHER::command").is_none());
        let input = analysis.resolved_input.as_ref().unwrap();
        let mut foreign = analysis.clone();
        let profile = tcl_catalogue::profile_for_dialect("tcl8.6");
        foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            input.lexer_config(),
        ));
        assert!(at(source, &foreign, needle).is_none());
    }
    let source = "puts {ACCESS::log}\n";
    let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
    assert!(at(source, &analysis, "ACCESS::log").is_none());
}

fn selected_definition_scoped_hover(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<String> {
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(cursor, source);
    hover_at_position(
        source,
        position.line,
        position.character.get(),
        analysis,
        None,
    )
    .map(|card| card.value)
    .filter(|text| text.contains("Source vocabulary for this body"))
}

#[test]
fn spectcl_nested_hover_documentation_requires_exact_source_member() {
    super::super::install_surfaces();
    let source = "speclib demo 1.0 {\n\ncommand demo_place {\n    dialects tcl8.6\n\n    form Default {demo_place ?-cell name? ?-count n?}\n\n    hover {\n        summary {Place a demonstration cell.}\n        synopsis {demo_place ?-cell name? ?-count n?}\n    }\n}\n\n}\n";
    let analysis = tcl_irules::analyser().analyse(source, "spectcl");
    let hover = hover_at_position(source, 9, 10, &analysis, None)
        .expect("nested synopsis source documentation");
    assert!(hover.value.contains("synopsis"), "{hover:?}");
    assert!(hover.value.contains("Source vocabulary"), "{hover:?}");
    let unicode = source.replace("Place a demonstration cell.", "🧪 café");
    let unicode_analysis = tcl_irules::analyser().analyse(&unicode, "spectcl");
    let unicode_hover = hover_at_position(&unicode, 9, 10, &unicode_analysis, None)
        .expect("current UTF-16 cursor keeps its selected member");
    assert!(unicode_hover.value.contains("synopsis"));
    let cursor = u32::try_from(source.find("synopsis").unwrap() + 1).unwrap();
    assert!(selected_definition_scoped_hover(source, &analysis, cursor).is_some());
    assert!(selected_definition_scoped_hover(&format!("{source} "), &analysis, cursor).is_none());
    let mut foreign = analysis.clone();
    foreign.resolved_input = tcl_irules::analyser()
        .analyse(source, "tcl8.6")
        .resolved_input;
    assert!(selected_definition_scoped_hover(source, &foreign, cursor).is_none());
    let head_end = u32::try_from(source.find("synopsis").unwrap() + "synopsis".len()).unwrap();
    assert!(selected_definition_scoped_hover(source, &analysis, head_end).is_none());
    let data_cursor = u32::try_from(source.find("?-cell").unwrap() + 2).unwrap();
    assert!(selected_definition_scoped_hover(source, &analysis, data_cursor).is_none());
    for observed in [
        "speclib demo 1 {command demo {hover {trace add execution synopsis enter cb; synopsis VALUE}}}",
        "speclib demo 1 {command demo {hover {proc synopsis args {}; synopsis VALUE}}}",
    ] {
        let other = tcl_irules::analyser().analyse(observed, "spectcl");
        let offset = u32::try_from(observed.rfind("synopsis").unwrap() + 1).unwrap();
        if let Some(text) = selected_definition_scoped_hover(observed, &other, offset) {
            assert!(text.contains("Source vocabulary for this body"), "{text}");
        }
    }
    for invalid in [
        "speclib demo 1 {command demo {hover {$synopsis VALUE}}}",
        "speclib demo 1 {command demo {synopsis VALUE}}",
        "speclib demo 1 {command demo {hover {synopsis VALUE}",
    ] {
        let other = tcl_irules::analyser().analyse(invalid, "spectcl");
        let offset = u32::try_from(invalid.find("synopsis").unwrap() + 2).unwrap();
        assert!(
            selected_definition_scoped_hover(invalid, &other, offset).is_none(),
            "{invalid}"
        );
    }
}

#[test]
fn spectcl_nested_unicode_body_cards_keep_original_geometry_and_facets() {
    super::super::install_surfaces();
    let source = "speclib demo 1 {command demo {hover {summary {TEXT}; synopsis VALUE}}}";
    for unicode_body in [
        source.replace("TEXT", "🧪 café"),
        source.replace("TEXT", "café\nsecond line"),
        source.replace("TEXT", "café\\ncontinued"),
        source.replace("TEXT", "café\\\ncontinued"),
    ] {
        let analysis = tcl_irules::analyser().analyse(&unicode_body, "spectcl");
        let cursor = u32::try_from(unicode_body.find("synopsis").unwrap() + 1).unwrap();
        let position =
            tcl_lexer::LineIndex::new(&unicode_body).position_at_utf16(cursor, &unicode_body);
        let card = hover_at_position(
            &unicode_body,
            position.line,
            position.character.get(),
            &analysis,
            None,
        )
        .expect("Unicode data retains the actual nested source body");
        assert!(card.value.contains("Source vocabulary for this body"));
    }
    for (invalid, needle) in [
        (
            "speclib demo 1 {command demo {hover {summary {a\0b}; synopsis VALUE}}}",
            "synopsis",
        ),
        (
            "speclib demo 1 {command demo \"hover {synopsis VALUE}\\u0020\"}",
            "synopsis",
        ),
        (
            "speclib demo 1 {command demo \"hover {summary café};\\\n synopsis VALUE\"}",
            "synopsis",
        ),
        (
            "speclib demo 1 {command demo $body; synopsis VALUE}",
            "synopsis",
        ),
        (
            "speclib demo 1 {command demo {*}{hover {synopsis VALUE}}}",
            "synopsis",
        ),
        (
            "speclib demo 1 {command demo {hover {synopsís VALUE}}}",
            "synopsís",
        ),
        (
            "speclib demo 1 {command demo {hover {summary {café synopsis VALUE}}}}",
            "synopsis",
        ),
    ] {
        let analysis = tcl_irules::analyser().analyse(invalid, "spectcl");
        let cursor = u32::try_from(invalid.find(needle).unwrap() + 1).unwrap();
        assert!(
            selected_definition_scoped_hover(invalid, &analysis, cursor).is_none(),
            "{invalid}"
        );
    }
}

#[test]
fn tk_source_prerequisite_refuses_stale_source_and_foreign_input() {
    super::super::install_surfaces();
    let source = "button .b -text hi\n";
    let analysis = tk_source_analysis(source);
    assert!(at(source, &analysis, "button").is_some());
    assert!(at("button .b -text changed\n", &analysis, "button").is_none());
    let mut foreign = analysis.clone();
    let profile = tcl_catalogue::profile_for_dialect("jim");
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        analysis.body_lexer_config.unwrap(),
    ));
    assert!(at(source, &foreign, "button").is_none());
    let shadow = "proc button args {return custom}\nbutton .b -text hi\n";
    let shadow_analysis = tk_source_analysis(shadow);
    let shadow_hover = at(shadow, &shadow_analysis, "button").unwrap();
    assert!(shadow_hover.value.contains("Possible procedure"));
    assert!(!shadow_hover.value.contains("package require Tk"));
    assert!(!shadow_hover.value.contains("Declared provider: `Tk`"));
    assert!(
        !shadow_hover
            .value
            .contains("Create and manipulate a button widget")
    );
}

#[test]
fn original_registry_hover_keeps_current_context_and_conditional_shadow_barriers() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let source = "string length value";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    assert!(at(source, &analysis, "length").is_some());
    assert!(at("string length other", &analysis, "length").is_none());
    let mut changed = analysis.clone();
    let config = changed.body_lexer_config.unwrap();
    changed.body_lexer_config = Some(tcl_lexer::LexerConfig {
        strict_quoting: !config.strict_quoting,
        ..config
    });
    assert!(at(source, &changed, "length").is_none());
    let mut foreign = analysis.clone();
    let jim = tcl_catalogue::profile_for_dialect("jim");
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        jim,
        jim,
        tcl_registry::model::ingress::context_for_profile(jim),
        config,
    ));
    assert!(at(source, &foreign, "length").is_none());
    let source_data = "puts string";
    let data = tcl_irules::analyser().analyse(source_data, "tcl8.6");
    assert!(at(source_data, &data, "string").is_none());
    for source in [
        "proc string args {return custom}\nstring length value",
        "rename string {}\nstring length value",
        "proc regexp args {}\nregexp -nocase p text",
        "proc string args {return custom}\nopaque\nstring length value",
        "rename string {}\nopaque\nstring length value",
    ] {
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let needle = if source.contains("length") {
            "length"
        } else {
            "-nocase"
        };
        assert!(at(source, &analysis, needle).is_none(), "{source}");
    }
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let source = "set ::auto_index(opaque) {source lib.tcl}; opaque\nstring length value";
    for source in [
        source,
        "set ::auto_index(opaque) {source lib.tcl}; opaque\nproc string args {return custom}\nstring length value",
        "set ::auto_index(opaque) {source lib.tcl}; opaque\nrename string {}\nstring length value",
    ] {
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let advice = at(source, &analysis, "length").expect("conditional source documentation");
        assert!(
            advice.value.contains("Source documentation"),
            "{}",
            advice.value
        );
        assert!(
            advice.value.contains("command availability is unresolved"),
            "{}",
            advice.value
        );
    }
}

#[test]
fn original_scoped_hover_keeps_body_receipts_and_ignores_copied_reporting_regions() {
    super::super::install_surfaces();
    // naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    let source = "::report::defstyle st {} {\n top set header\n}\n";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let head = at(source, &analysis, "top").expect("retained scoped head");
    assert!(head.value.contains("report style definition"));
    let operation = at(source, &analysis, "set").expect("retained scoped operation");
    assert!(operation.value.contains("`top set`"));
    assert!(at(source, &analysis, "header").is_none());
    let source = "namespace eval ::report {}\nproc ::report::defstyle args {}\n::report::defstyle st {} {top set header}";
    let blocked = tcl_irules::analyser().analyse(source, "tcl8.6");
    assert!(at(source, &blocked, "top").is_none());
}
