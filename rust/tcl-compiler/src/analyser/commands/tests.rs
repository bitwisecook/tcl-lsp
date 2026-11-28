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
use tcl_lexer::{Span, TokenType};

#[test]
fn document_image_reuse_preserves_full_bytes_channel_and_line_positions() {
    for source in ["", "set x 1\r\nputs $x\r", "café\nλ", "a\0b"] {
        let expected = tcl_lexer::SourceImage::document(source);
        let native = tcl_lexer::SourceImage::native(source.as_bytes());
        let changed = tcl_lexer::SourceImage::document(&format!("{source}different"));
        let reused = original_document_source_image(source, Some(&expected));
        assert!(Arc::ptr_eq(
            &reused.shared_bytes(),
            &expected.shared_bytes()
        ));
        for retained in [None, Some(&expected), Some(&native), Some(&changed)] {
            let actual = original_document_source_image(source, retained);
            assert_eq!(actual, expected);
            assert_eq!(actual.channel(), tcl_lexer::SourceChannel::Document);
            let actual_map = actual.source_map();
            let expected_map = expected.source_map();
            for offset in 0..=source.len() {
                let offset = u32::try_from(offset).unwrap();
                assert_eq!(
                    actual_map.position_at(offset),
                    expected_map.position_at(offset)
                );
            }
        }
    }
}

fn uncached_original_source_segment(
    analyser: &Analyser,
    offset: u32,
    argument_tokens: &[Token],
) -> Option<(SegmentedCommand, tcl_lexer::NativeWord)> {
    let tokens = analyser.retained_invocation_tokens(offset, argument_tokens)?;
    let image = tcl_lexer::SourceImage::document(&analyser.source);
    let config = analyser.file_lexer_config();
    let native = crate::registry_invocation::original_native_compiler_words(
        &image,
        tokens.words(),
        offset,
        config,
    )?;
    let first = native.first()?;
    let last = native.last()?;
    let source = analyser
        .source
        .get(first.span().start() as usize..last.span().end() as usize)?;
    let mut segments = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        first.span().start(),
        config.nested(),
    );
    if segments.len() != 1 {
        return None;
    }
    Some((segments.pop()?, first.clone()))
}

#[test]
fn diagnostic_source_geometry_matches_uncached_capture_and_missing_origin() {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        for source in [
            "set auto_index(example) [list source [file join $dir example.tcl]]",
            "list {} \"\" {a\\}}",
            "list {*}{one two}",
        ] {
            let mut analyser = Analyser::new();
            let _analysis = analyser.analyse(source, dialect);
            let config = analyser.file_lexer_config();
            let segments =
                tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
            for segment in &segments {
                let offset = segment.argv.first().unwrap().span.start();
                let args = &segment.argv[1..];
                let expected = uncached_original_source_segment(&analyser, offset, args);
                for _ in 0..2 {
                    assert_eq!(
                        analyser.original_source_segment(offset, args, false),
                        expected,
                        "{dialect}: {source}",
                    );
                }
                assert!(
                    analyser
                        .original_source_segment(offset, args, true)
                        .is_none()
                );
            }
            analyser.head_identities = crate::realm::CommandBindingRealm::default();
            for segment in &segments {
                let offset = segment.argv.first().unwrap().span.start();
                let args = &segment.argv[1..];
                assert_eq!(
                    analyser.original_source_segment(offset, args, false),
                    uncached_original_source_segment(&analyser, offset, args),
                    "missing origin: {dialect}: {source}",
                );
            }
        }
    }
}

#[test]
fn original_body_heads_keep_parent_file_config_and_nested_bom_content() {
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Source syntax only; a command-head observation grants no execution.
    let body = "if 1 {\u{feff}set hidden value; set visible value}\nset result [\u{feff}set inner value; set tail value]";
    let mut prepared = Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    let default_source = format!("\u{feff}{body}");
    let ordinary = Analyser::new().analyse(&default_source, "tcl9.1");
    let selected = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(&default_source, "display-only");
    for result in [&ordinary, &selected] {
        let names = result
            .command_invocations
            .iter()
            .map(|call| call.name.as_str())
            .collect::<Vec<_>>();
        assert!(names.contains(&"if"), "{names:?}");
        assert_eq!(
            names.iter().filter(|name| **name == "\u{feff}set").count(),
            2,
            "{names:?}"
        );
        assert_eq!(result.resolved_input.as_ref(), Some(&input));
        assert!(result.matches_original_source_image(
            &tcl_lexer::SourceImage::document(&default_source),
            input.lexer_config()
        ));
    }
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let mut supplied = input.clone();
        supplied.config.leading_bom = bom;
        supplied.config.braced_var = tcl_lexer::BracedVarStyle::FirstClose;
        let result = Analyser::new()
            .with_resolved_input(supplied.clone())
            .analyse(body, "display-only");
        let names = result
            .command_invocations
            .iter()
            .map(|call| call.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names.iter().filter(|name| **name == "\u{feff}set").count(),
            2,
            "{bom:?}: {names:?}"
        );
        assert_eq!(result.resolved_input.as_ref(), Some(&supplied));
        assert_eq!(result.body_lexer_config, Some(supplied.lexer_config()));
        let mut foreign = supplied.lexer_config();
        foreign.strict_quoting = !foreign.strict_quoting;
        assert!(
            !result.matches_original_source_image(&tcl_lexer::SourceImage::document(body), foreign)
        );
        assert!(!result.matches_original_source_image(
            &tcl_lexer::SourceImage::document(&(body.to_owned() + "\n")),
            supplied.lexer_config()
        ));
    }
}

/// `if {1} { if {1} { ... } }`, `depth` levels deep, wrapped in a `proc`
/// body.
fn nested_if_source(depth: u32) -> String {
    let mut source = String::from("proc deepnest {} {\n");
    for _ in 0..depth {
        source.push_str("if {1} {\n");
    }
    for _ in 0..depth {
        source.push_str("}\n");
    }
    source.push_str("}\n");
    source
}

/// Run `analyse` on a dedicated thread with a generous stack.
///
/// `cargo test` runs each `#[test]` on its own thread with the platform
/// default stack size (~2 MiB on Linux) — the same undersized budget
/// that a deep walk overflows (Tokio's default
/// worker-thread stack is the same size). A test that walks source
/// nested past [`MAX_BODY_DEPTH`] needs the same generous, explicit
/// stack production code now gets via `tokio::runtime::Builder::
/// thread_stack_size` (`tcl-lsp-server`/`tcl-mcp`) and `std::thread::
/// Builder::stack_size` (the `tcl` CLI) — otherwise the test harness
/// itself hits the bug this suite exists to catch.
fn analyse_on_big_stack(source: String, dialect: &str) -> super::super::types::AnalysisResult {
    let dialect = dialect.to_owned();
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || Analyser::new().analyse(&source, &dialect))
        .expect("spawn big-stack test thread")
        .join()
        .expect("analyse on big-stack thread panicked")
}

#[test]
fn depth_exactly_at_cap_emits_no_e207() {
    // The wrapping `proc` body is itself one level of `body_depth`, so
    // `MAX_BODY_DEPTH - 1` nested `if`s is what brings body_depth to
    // exactly `MAX_BODY_DEPTH`.
    let source = nested_if_source(MAX_BODY_DEPTH.0 - 1);
    let res = analyse_on_big_stack(source, "tcl9.0");
    assert!(
        !res.diagnostics.iter().any(|d| d.code == DiagCode::E207),
        "depth == MAX_BODY_DEPTH must not trip the cap: {:?}",
        res.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>()
    );
}

#[test]
fn depth_one_past_cap_emits_e207_exactly_once() {
    let source = nested_if_source(MAX_BODY_DEPTH.0);
    let res = analyse_on_big_stack(source, "tcl9.0");
    let e207_count = res
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::E207)
        .count();
    assert_eq!(
        e207_count, 1,
        "depth == MAX_BODY_DEPTH + 1 must trip the cap exactly once, got {e207_count}"
    );
}

#[test]
fn depth_far_past_cap_still_emits_e207_exactly_once() {
    // Not flooded: the cap trips at the same nesting level every time
    // (once body_depth cannot go higher), so it must still be exactly
    // one diagnostic at 2000 levels, not one per level past the cap.
    let source = nested_if_source(2000);
    let res = analyse_on_big_stack(source, "tcl9.0");
    let e207_count = res
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::E207)
        .count();
    assert_eq!(
        e207_count, 1,
        "2000 levels must still trip the cap exactly once, got {e207_count}"
    );
}

#[test]
fn resolve_analyser_hook_uses_registry_rooted_resolution() {
    use tcl_registry::hooks::AnalyserHookId as H;
    let a = Analyser::new();
    let args = |words: &[&str]| words.iter().map(ToString::to_string).collect::<Vec<_>>();

    // Unstamped head: no handler family.
    assert_eq!(a.resolve_analyser_hook("puts", &args(&["hi"])), None);
    // Command-level stamp.
    assert_eq!(
        a.resolve_analyser_hook("proc", &args(&["p", "a", "b"])),
        Some(H::Proc)
    );
    // Subcommand-level stamps pick the family per subcommand word…
    assert_eq!(
        a.resolve_analyser_hook("namespace", &args(&["eval", "ns", "{}"])),
        Some(H::NamespaceEval)
    );
    assert_eq!(
        a.resolve_analyser_hook("namespace", &args(&["import", "::t::*"])),
        Some(H::NamespaceImport)
    );
    // …and an unstamped subcommand of a stamped command resolves
    // nothing (`namespace which`, `dict set`).
    assert_eq!(
        a.resolve_analyser_hook("namespace", &args(&["which", "x"])),
        None
    );
    assert_eq!(
        a.resolve_analyser_hook("dict", &args(&["set", "d", "k", "v"])),
        None
    );
    assert_eq!(
        a.resolve_analyser_hook("dict", &args(&["with", "$d", "{}"])),
        Some(H::DictWith)
    );
    // A namespaced registry spelling and its rooted form resolve
    // identically through the registry owner.
    assert_eq!(
        a.resolve_analyser_hook("tcl::OptProc", &args(&["p", "{a}", "{}"])),
        Some(H::OptProc)
    );
    assert_eq!(
        a.resolve_analyser_hook("::tcl::OptProc", &args(&["p", "{a}", "{}"])),
        Some(H::OptProc)
    );
    // Rootable global commands have the same exact binding and hook with
    // or without their explicit global qualifier.
    assert_eq!(
        a.resolve_analyser_hook("::proc", &args(&["p", "a", "b"])),
        Some(H::Proc)
    );
    assert_eq!(
        a.resolve_analyser_hook("set", &args(&["name", "value"])),
        a.resolve_analyser_hook("::set", &args(&["name", "value"]))
    );
}

#[test]
fn a_widget_constructor_in_a_sourced_document_uses_its_actual_entry() {
    use crate::registry_invocation::source_structure::original_project_source_load_at;
    let child = "ttk::treeview .t";
    let mut previous_site = None;
    for (prefix, expected) in [
        ("package require Tk", true),
        ("set before 1; package require Tk", true),
        ("package provide Tk 8.6; package require Tk", false),
        (
            "package require Tk; rename ttk::treeview {}; proc ttk::treeview args {}",
            false,
        ),
    ] {
        let parent = format!("{prefix}; source child.tcl");
        let analysis = Analyser::new().analyse(&parent, "tcl8.6");
        let offset = u32::try_from(parent.find("source child.tcl").unwrap()).unwrap();
        let load =
            original_project_source_load_at(&parent, &analysis, offset).expect("source handler");
        let entry = load.source_point_entry(&analysis).expect("parent entry");
        let child = Analyser::new()
            .analyse_with_source_point_entry(child, "tcl8.6", &entry)
            .expect("inherited child");
        assert_eq!(
            child.instance_classes.contains_key(".t"),
            expected,
            "{prefix}"
        );
        if expected {
            let context = child
                .resolved_input
                .as_ref()
                .unwrap()
                .borrowed_context_registry();
            let descriptor = context
                .context()
                .resolve_spec(context.commands(), "ttk::treeview")
                .unwrap();
            let realm = child.retained_command_realm().unwrap();
            let binding = realm.invocation_at_source("", 0);
            let site = binding.invocation_site().expect("reached child factory");
            let bindings = realm.source_bindings_ref();
            assert!(bindings.package_factory_is_proved_at(Some(site), descriptor));
            if let Some(other) = &previous_site {
                assert_ne!(site, other);
                assert!(!bindings.package_factory_is_proved_at(Some(other), descriptor));
            }
            previous_site = Some(site.clone());
        }
    }
}

#[test]
fn scan_nested_command_heads_simple() {
    let out = scan_nested_command_heads("[helper $x]");
    assert_eq!(out, vec![("helper".to_string(), 1)]);
}

#[test]
fn scan_nested_command_heads_nested() {
    // [outer [inner $x]]
    let out = scan_nested_command_heads("[outer [inner $x]]");
    assert_eq!(
        out,
        vec![("outer".to_string(), 1), ("inner".to_string(), 8)]
    );
}

/// Depth coverage: `scan_nested_command_heads` self-recurses once per
/// nested `[…]` substitution inside a single word's raw text, and
/// `collect_segment_recursive` / `collect_substitution_segments` mutually
/// recurse the same way. Both axes are unbounded without their own caps,
/// independent of the statement-tree `MAX_BODY_DEPTH` cap, and overflow the
/// native stack (SIGABRT) in the low thousands of levels on a 2 MiB
/// thread. 3000 is past that crash range and past `MAX_BRACKET_TEXT_DEPTH`
/// (256); the assertion is that each returns.
#[test]
fn deeply_nested_command_head_scans_survive() {
    // `[a [a [a … [a x] … ]]]` nested bracket substitutions drive the
    // direct Tier 1B text scanner.
    let mut brackets = "x".to_owned();
    for _ in 0..3000 {
        brackets = format!("[a {brackets}]");
    }
    let _ = scan_nested_command_heads(&brackets);

    // `a [a [a … [x] … ]]` — each level is a literal-headed command whose
    // argument holds the next `[…]` substitution — drives the
    // `collect_segment_recursive` / `collect_substitution_segments` mutual
    // recursion directly (isolated from the full analyser pipeline).
    let mut nested = "x".to_owned();
    for _ in 0..3000 {
        nested = format!("a [{nested}]");
    }
    let config = LexerConfig::for_dialect("tcl8.6");
    let sm = SourceMap::new(&nested);
    let analysis = crate::analyser::types::AnalysisResult::default();
    let mut out = Vec::new();
    for seg in tcl_source::segment::segment_commands_with_offset_and_config(&nested, 0, config) {
        collect_segment_recursive(&sm, &analysis, seg, config, &mut out, 0);
    }
}

#[test]
fn scan_nested_command_heads_inside_quoted_string() {
    // "got [count $items]" — quotes don't interfere with [
    // ``count`` starts at byte 6 (after ``"got [``).
    let out = scan_nested_command_heads("\"got [count $items]\"");
    assert_eq!(out, vec![("count".to_string(), 6)]);
}

#[test]
fn scan_nested_command_heads_skips_braced_regions() {
    // Braced regions are opaque — `[` inside `{...}` doesn't count.
    // ``real`` starts at byte 15 (after ``{[not_a_cmd]} [``).
    let out = scan_nested_command_heads("{[not_a_cmd]} [real]");
    assert_eq!(out, vec![("real".to_string(), 15)]);
}

#[test]
fn scan_nested_command_heads_skips_backslash_escape() {
    // \[foo\] is a literal pair, not a substitution.
    // ``bar`` starts at byte 9 (after ``\\[foo\\] [``).
    let out = scan_nested_command_heads("\\[foo\\] [bar]");
    assert_eq!(out, vec![("bar".to_string(), 9)]);
}

#[test]
fn scan_nested_command_heads_no_match_for_pure_var_head() {
    // [$cmd args] — head is a variable substitution, not a name
    let out = scan_nested_command_heads("[$cmd args]");
    assert_eq!(out, [] as [(std::string::String, u32); 0]);
}

#[test]
fn scan_nested_command_heads_no_match_for_unclosed() {
    // Unclosed [ — returns nothing (recovery is segmenter's job)
    let out = scan_nested_command_heads("[lindex $x 0");
    assert_eq!(out, [] as [(std::string::String, u32); 0]);
}

#[test]
fn scan_nested_command_heads_two_independent_substs() {
    // [a $x] [b $y]
    let out = scan_nested_command_heads("[a $x] [b $y]");
    assert_eq!(out, vec![("a".to_string(), 1), ("b".to_string(), 8)]);
}

#[test]
fn process_empty_argv_is_no_op() {
    let mut a = Analyser::new();
    a.process_command(&[], &[], &[], &[], &[]);
    // No panic, no state mutation.
}

#[test]
fn logical_namespace_reference_inputs_require_current_original_owners_and_sites() {
    let source = "namespace eval N {namespace exists Target}";
    let mut analyser = Analyser::new();
    analyser.result = analyser.analyse(source, "tcl");
    let reference = analyser
        .result
        .namespace_refs
        .iter()
        .find(|reference| reference.original_name == "Target")
        .unwrap();
    let span = reference.span;
    let word = reference
        .original_name_input
        .as_ref()
        .unwrap()
        .original_word_key()
        .unwrap()
        .original_word()
        .clone();
    let offset = u32::try_from(source.find("namespace exists").unwrap()).unwrap();
    let (input, context) =
        analyser.original_namespace_reference_input(Some(&word), span, offset, &[]);
    assert_eq!(input.as_ref().unwrap().bytes(), b"Target");
    assert_eq!(
        context.as_ref().unwrap().display().as_deref(),
        Some("::N"),
        "the caller's reporting scope path cannot donate a namespace"
    );
    let (input, context) = analyser.original_namespace_reference_input(Some(&word), span, 0, &[]);
    assert_eq!(input.as_ref().unwrap().bytes(), b"Target");
    assert!(
        context.is_none(),
        "a foreign invocation cannot donate namespace geometry"
    );

    let owner = analyser.result.resolved_input.take().unwrap();
    assert_eq!(
        analyser.original_namespace_reference_input(Some(&word), span, offset, &[]),
        (None, None)
    );
    analyser.result.resolved_input = Some(owner.clone());
    let mut changed = owner.lexer_config();
    changed.strict_quoting = !changed.strict_quoting;
    analyser.result.body_lexer_config = Some(changed);
    assert_eq!(
        analyser.original_namespace_reference_input(Some(&word), span, offset, &[]),
        (None, None)
    );
    analyser.result.body_lexer_config = Some(owner.lexer_config());
    analyser.result.resolved_input = Some(crate::analyser::ResolvedAnalysisInput::new(
        owner.analyser_profile(),
        owner.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        owner.lexer_config(),
    ));
    assert_eq!(
        analyser.original_namespace_reference_input(Some(&word), span, offset, &[]),
        (None, None)
    );
    analyser.result.resolved_input = Some(owner);
    analyser.source = format!("{}{}", analyser.source, ' ').into();
    assert_eq!(
        analyser.original_namespace_reference_input(Some(&word), span, offset, &[]),
        (None, None)
    );
}

#[test]
fn w125_original_lookup_ignores_report_maps_and_requires_current_inputs() {
    for (source, absent) in [
        ("finally", true),
        ("interp alias {} finally {} puts; finally VALUE", false),
    ] {
        let mut analyser = Analyser::new();
        analyser.result = analyser.analyse(source, "tcl");
        let input = analyser.result.resolved_input.clone().unwrap();
        let token = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            0,
            input.lexer_config(),
        )
        .last()
        .unwrap()
        .argv[0];
        assert_eq!(
            analyser.original_keyword_slot_is_absent("finally", token),
            absent
        );
        analyser.result.all_procs.clear();
        analyser.result.all_classes.clear();
        analyser.result.command_aliases.clear();
        let foreign = Analyser::new().analyse("proc finally {} {}", "tcl");
        analyser
            .result
            .all_procs
            .insert("::finally".into(), foreign.all_procs["::finally"].clone());
        assert_eq!(
            analyser.original_keyword_slot_is_absent("finally", token),
            absent
        );
        analyser.result.diagnostics.clear();
        analyser.emit_proc_resolution_diagnostics("finally", &[], token, &[]);
        assert_eq!(
            analyser
                .result
                .diagnostics
                .iter()
                .any(|diagnostic| { diagnostic.code == DiagCode::W125 }),
            absent
        );
        assert!(!analyser.original_keyword_slot_is_absent("else", token));
        analyser.result.resolved_input = None;
        assert!(!analyser.original_keyword_slot_is_absent("finally", token));
        analyser.result.resolved_input = Some(input.clone());
        let mut config = input.lexer_config();
        config.strict_quoting = !config.strict_quoting;
        analyser.result.body_lexer_config = Some(config);
        assert!(!analyser.original_keyword_slot_is_absent("finally", token));
        analyser.result.body_lexer_config = Some(input.lexer_config());
        analyser.result.resolved_input = Some(crate::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            input.lexer_config(),
        ));
        assert!(!analyser.original_keyword_slot_is_absent("finally", token));
        analyser.result.resolved_input = Some(input);
        analyser.source = format!("{}{}", analyser.source, ' ').into();
        assert!(!analyser.original_keyword_slot_is_absent("finally", token));
    }
}
