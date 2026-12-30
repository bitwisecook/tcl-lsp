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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::definition::definition;

#[test]
fn jumps_to_procedure_definition() {
    crate::install_surfaces();
    let source = "proc greet {} {}\ngreet\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let locations = definition(source, 1, 2, &analysis);
    assert_eq!(locations.len(), 1);
    assert_eq!(locations[0].start_line, 0);
    assert_eq!(locations[0].start_character, 5);
}

#[test]
fn each_name_of_a_subcommand_list_reaches_its_procedure() {
    crate::install_surfaces();
    let source = "namespace eval t {\n    namespace ensemble create -subcommands {elist edict}\n}\nproc t::elist {} {}\nproc t::edict {} {}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6").for_name_advice();
    for (name, line) in [("elist", 3), ("edict", 4)] {
        let column = source.lines().nth(1).unwrap().find(name).unwrap();
        let locations = definition(source, 1, u32::try_from(column).unwrap() + 2, &analysis);
        assert_eq!(locations.len(), 1, "{name}: {locations:?}");
        assert_eq!(locations[0].start_line, line, "{name}");
    }
}

#[test]
fn returns_no_definition_for_an_unknown_word() {
    crate::install_surfaces();
    let source = "puts hello\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(
        definition(source, 0, 6, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

#[test]
fn jumps_to_class_definition() {
    crate::install_surfaces();
    let source = "oo::class create Greeter {}\nGreeter\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let locations = definition(source, 1, 2, &analysis);
    assert_eq!(locations.len(), 1);
    assert_eq!(locations[0].start_line, 0);
}

#[test]
fn definition_uses_the_complete_original_command_name() {
    crate::install_surfaces();
    for (name, call, cursor) in [(";", "{;} ", 1), ("a b", "a\\ b", 2), ("𐐀;x", "{𐐀;x}", 3)] {
        let call = call.trim_end();
        let source = format!("proc {{{name}}} {{}} {{return ok}}\n{call}\nputs {call}\n");
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        let locations = definition(&source, 1, cursor, &analysis);
        assert_eq!(locations.len(), 1, "{source:?}: {locations:?}");
        assert_eq!(locations[0].start_line, 0);
        assert_eq!(
            definition(&source.replace("proc", "puts"), 1, cursor, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }
}

mod call_resolution;
mod declaring_definitions;

mod variables;

mod command_heads;

mod namespace_imports;

mod object_dispatch;

mod logical_class_navigation {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_nav::definition::definition;
    use tcl_lexer::LineIndex;

    fn query(
        source: &str,
        offset: usize,
        analysis: &tcl_diagnostics::analyser::AnalysisResult,
    ) -> Vec<tcl_ide_model::positions::LspRange> {
        let position =
            LineIndex::new(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
        definition(source, position.line, position.character.get(), analysis)
    }

    #[test]
    fn class_navigation_uses_the_shared_namespace_target() {
        crate::install_surfaces();
        let source = concat!(
            "namespace eval left {oo::class create Widget {}}\n",
            "namespace eval right {oo::class create Widget {}}\n",
            "namespace eval left {Widget new}\n",
            "namespace eval right {Widget new}\n",
            "namespace eval other {Widget new}\n",
            "namespace eval left {::right::Widget new}\n",
        );
        let analysis = Analyser::new().analyse(source, "tcl");
        for (written, word, target_line) in [
            ("left {Widget new}", "Widget", Some(0)),
            ("right {Widget new}", "Widget", Some(1)),
            ("other {Widget new}", "Widget", None),
            ("left {::right::Widget new}", "::right::Widget", Some(1)),
        ] {
            let cursor = source.find(written).unwrap() + written.find(word).unwrap();
            let locations = query(source, cursor, &analysis);
            assert_eq!(
                locations.first().map(|location| location.start_line),
                target_line,
                "{written}: {locations:?}"
            );
            assert_eq!(
                locations.len(),
                usize::from(target_line.is_some()),
                "{written}: {locations:?}"
            );
        }
        let cursor = source.find("left {Widget new}").unwrap() + 6;
        assert_eq!(
            query(&format!("{source} "), cursor, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }

    #[test]
    fn class_navigation_uses_imports_and_excludes_extension_stubs() {
        crate::install_surfaces();
        let source = concat!(
            "namespace eval exported {oo::class create Imported {}; namespace export Imported}\n",
            "namespace eval client {namespace import ::exported::*; Imported new}\n",
            "oo::define Remote {method extra {} {}}\n",
            "Remote new\n",
        );
        let analysis = Analyser::new().analyse(source, "tcl");
        let imported = source.find("Imported new").unwrap();
        assert_eq!(
            query(source, imported, &analysis)
                .first()
                .map(|loc| loc.start_line),
            Some(0)
        );
        let remote = source.find("Remote new").unwrap();
        assert_eq!(
            query(source, remote, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }

    #[test]
    fn relation_operands_navigate_to_the_named_class_2601() {
        crate::install_surfaces();
        let source = concat!(
            "oo::class create M {\n    method mm {} { return 1 }\n}\n",
            "oo::class create N {}\n",
            "oo::class create C {\n    mixin M\n    method go {} { my mm }\n}\n",
            "oo::class create B {}\n",
            "oo::class create D {\n    superclass B\n}\n",
            "oo::define D mixin M\n",
            "oo::class create E {\n    mixin M N\n}\n",
        );
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        for (written, word, target_line) in [
            ("mixin M\n    method", "M", 0),
            ("superclass B", "B", 8),
            ("D mixin M", "M", 0),
            ("mixin M N", "M", 0),
            ("mixin M N", "N", 3),
        ] {
            let cursor = source.find(written).unwrap() + written.rfind(word).unwrap();
            let locations = query(source, cursor, &analysis);
            assert_eq!(
                locations
                    .iter()
                    .map(|location| location.start_line)
                    .collect::<Vec<_>>(),
                [target_line],
                "{written} at {word}: {locations:?}"
            );
        }
    }
}

mod source_position_contracts {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_nav::definition::definition;

    #[test]
    fn definition_uses_current_unicode_position_and_rejects_clamped_coordinates() {
        crate::install_surfaces();
        let source = "proc café {} {}; café\nset emoji 😀";
        let analysis = Analyser::new().analyse(source, "tcl");
        let locations = definition(source, 0, 18, &analysis);
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0].start_character, 5);
        assert_eq!(
            definition(source, 1, 11, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert_eq!(
            definition(source, 0, u32::MAX, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert_eq!(
            definition(source, u32::MAX, 0, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }

    #[test]
    fn line_index_preserves_crlf_multibyte_and_empty_final_line_offsets() {
        crate::install_surfaces();
        let source = "p😀é\r\n";
        let index = tcl_lexer::LineIndex::new_lsp(source);
        for (line, column, byte) in [(0, 0, 0), (0, 1, 1), (0, 3, 5), (0, 4, 7), (1, 0, 9)] {
            assert_eq!(
                index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(column), source),
                byte,
                "{line}:{column}"
            );
        }
        for (line, column, byte) in [(0, 2, 5), (0, 5, 7), (1, 1, 9), (2, 0, 9)] {
            assert_eq!(
                index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(column), source),
                byte,
                "{line}:{column}"
            );
        }
    }
}

mod method_receivers;

mod source_advice {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_nav::declaration::declaration;
    use tcl_ide_nav::definition::definition;

    #[test]
    fn definition_withdraws_stale_source_answers() {
        crate::install_surfaces();
        let source = "proc p {} {}; p";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(definition(source, 0, 14, &analysis).len(), 1);
        assert_eq!(
            definition("# changed\nproc p {} {}; p", 0, 14, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }

    #[test]
    fn definition_on_a_proc_body_call_uses_the_original_declaration() {
        crate::install_surfaces();
        let source = "proc helper {} {}\nproc caller {} {\n    helper\n}\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(
            definition(source, 2, 6, &analysis)
                .first()
                .map(|r| r.start_line),
            Some(0)
        );
        assert_eq!(
            definition(&format!("# stale\n{source}"), 2, 6, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }

    #[test]
    fn declaration_provider_uses_exact_public_cursor_coordinates() {
        crate::install_surfaces();
        let source = "proc p {} {}; p";
        let analysis = Analyser::new().analyse(source, "tcl");
        let profile = analysis.resolved_profile().unwrap();
        let registry = analysis.resolved_registry().unwrap();
        assert_ne!(
            declaration(source, 0, 14, profile, &analysis, registry),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert_eq!(
            declaration(source, 0, 100, profile, &analysis, registry),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert_eq!(
            declaration(source, 2, 0, profile, &analysis, registry),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }
}

mod configured_receiver_navigation {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_nav::definition::definition;

    #[test]
    fn actual_method_navigation_does_not_promote_compound_variable_syntax() {
        crate::install_surfaces();
        // naming.core.original-source-instance-completion
        // docs/design/analysis/name-resolution-proofs/core-original-source-instance-completion.md
        for dialect in ["tcl8.6", "tcl9.1"] {
            for (head, present) in [
                ("${箱}", true),
                ("${箱}suffix", false),
                ("${箱}[list suffix]", false),
            ] {
                let source = format!(
                    "oo::class create C {{method longMethod {{}} {{}}}}\nset {{箱}} [C new]\n{head} longMethod\n"
                );
                let analysis = Analyser::new().analyse(&source, dialect);
                let line = source.lines().nth(2).unwrap();
                let character = u32::try_from(
                    line[..line.find("longMethod").unwrap()]
                        .encode_utf16()
                        .count(),
                )
                .unwrap();
                let locations = definition(&source, 2, character, &analysis);
                assert_eq!(
                    !locations.is_empty(),
                    present,
                    "{dialect}: {head}: {locations:?}"
                );
                if present {
                    assert!(locations.iter().all(|location| location.start_line == 0));
                }
            }
        }
    }
}

mod retained_procedure_definitions;

mod counted_class_navigation {
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_model::positions::{LspRange, span_to_range};
    use tcl_ide_nav::definition::definition;
    use tcl_lexer::LineIndex;

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn counted_class_body_effects_do_not_prove_a_later_class_binding() {
        crate::install_surfaces();
        for body in [
            "{error nope}",
            "{return}",
            "{unknown_member}",
            "{rename ::C\\uD800 {}}",
        ] {
            let source = format!("oo::class create C\\uD800 {body}\nC\\uD800 new\n");
            let analysis = analyse(&source);
            let start = u32::try_from(source.find("C\\uD800").unwrap()).unwrap();
            let class = span_to_range(
                &source,
                &LineIndex::new(&source),
                tcl_lexer::Span::new(start, start + 7),
            );
            assert!(
                !definition(&source, 1, 0, &analysis).contains(&class),
                "{source}"
            );
        }
    }

    #[test]
    fn counted_nonempty_class_definition_uses_original_name_after_move() {
        crate::install_surfaces();
        let source = "oo::class create C\\uD800 {method m {} {return body}}\nC\\uD800 new\nrename C\\uD800 moved\nmoved new\n";
        let analysis = analyse(source);
        let start = u32::try_from(source.find("C\\uD800").unwrap()).unwrap();
        let expected = span_to_range(
            source,
            &LineIndex::new(source),
            tcl_lexer::Span::new(start, start + 7),
        );
        assert_eq!(definition(source, 1, 0, &analysis), vec![expected]);
        assert_eq!(definition(source, 3, 0, &analysis), vec![expected]);
        assert_eq!(
            definition(&format!("#{source}"), 1, 0, &analysis),
            [] as [LspRange; 0]
        );
    }

    #[test]
    fn counted_class_definition_navigation_keeps_exact_source_and_horizons() {
        crate::install_surfaces();
        let source = "oo::class create C\\uD800 {}\noo::class create C\\uD801 {}\nC\\uD800 new\nC\\uD801 new\nrename C\\uD800 moved\nmoved new\n";
        let analysis = analyse(source);
        let index = LineIndex::new(source);
        for (line, name) in [(2, "C\\uD800"), (3, "C\\uD801"), (5, "C\\uD800")] {
            let start = u32::try_from(source.find(name).unwrap()).unwrap();
            let span = tcl_lexer::Span::new(start, start + u32::try_from(name.len()).unwrap());
            assert_eq!(
                definition(source, line, 0, &analysis),
                vec![span_to_range(source, &index, span)]
            );
        }
        assert_eq!(
            definition(&format!("#{source}"), 2, 0, &analysis),
            [] as [LspRange; 0]
        );
        assert_eq!(definition(source, 2, 7, &analysis), [] as [LspRange; 0]);
    }

    #[test]
    fn counted_class_definition_navigation_refuses_observer_shadow() {
        crate::install_surfaces();
        for source in [
            "oo::class create C\\uD800 {}\nrename C\\uD800 {}\nC\\uD800 new\n",
            "oo::class create C\\uD800 {}\nrename C\\uD800 {}\nproc C\\uD800 args {}\nC\\uD800 new\n",
            "oo::class create C\\uD800 {}\nproc change args {rename C\\uD800 {}}\ntrace add execution C\\uD800 enter change\nC\\uD800 new\n",
        ] {
            let analysis = analyse(source);
            let line = u32::try_from(source.lines().count() - 1).unwrap();
            let start = u32::try_from(source.find("C\\uD800").unwrap()).unwrap();
            let class = span_to_range(
                source,
                &LineIndex::new(source),
                tcl_lexer::Span::new(start, start + 7),
            );
            assert!(
                !definition(source, line, 0, &analysis).contains(&class),
                "{source}"
            );
        }
    }
}

mod variable_navigation;

mod next_dispatch_context {
    use std::sync::Arc;
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_model::positions::{LspRange, span_to_range};
    use tcl_ide_nav::definition::definition;
    use tcl_lexer::LineIndex;
    use tcl_model::input::ResolvedAnalysisInput;

    fn analyse(source: &str, environment: &str) -> AnalysisResult {
        let mut registry = tcl_registry::CommandRegistry::build_default();
        let surface = Some(tcl_dialect::model::SpecSurface::TCL90_PLUS);
        registry.insert(tcl_registry::CommandSpec {
            name: "source_next_named",
            traits: tcl_registry::Traits::TCLOO_NEXT_CHAIN,
            arg_roles: &[(0, tcl_registry::ArgRole::Name)],
            arity: tcl_registry::Arity::at_least(1),
            surface,
            ..tcl_registry::CommandSpec::DEFAULT
        });
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let context = Arc::new(
            tcl_registry::model::ingress::static_context_for(environment)
                .with_command_store(Arc::new(registry)),
        );
        Analyser::new()
            .with_resolved_input(ResolvedAnalysisInput::new(
                profile, profile, context, config,
            ))
            .analyse(source, profile.name)
    }

    fn target(source: &str, analysis: &AnalysisResult, needle: &str) -> Option<LspRange> {
        let offset = source.rfind(needle).unwrap();
        let index = LineIndex::new(source);
        let position = index.position_at_utf16(u32::try_from(offset).unwrap(), source);
        definition(source, position.line, position.character.get(), analysis)
            .into_iter()
            .next()
    }

    #[test]
    fn original_next_definition_uses_captured_target_and_selected_availability() {
        crate::install_surfaces();
        // naming.core.original-dispatch-region-context
        // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
        let source = "oo::class create Base {method m {} {}}\ninterp alias {} jump {} source_next_named Base\noo::class create C {superclass Base; method m {} {jump}}";
        let current = analyse(source, "tcl9.0");
        let base = current
            .all_classes
            .values()
            .find(|class| class.name == "Base")
            .unwrap();
        assert_eq!(
            target(source, &current, "jump"),
            Some(span_to_range(
                source,
                &LineIndex::new(source),
                base.methods["m"].name_span
            ))
        );
        let old = analyse(source, "tcl8.6");
        assert!(target(source, &old, "jump").is_none());
        let shadow = source.replace(
            "interp alias",
            "proc source_next_named args {}; interp alias",
        );
        assert!(target(&shadow, &analyse(&shadow, "tcl9.0"), "jump").is_none());
        let unknown = source.replace("source_next_named Base", "source_next_named $unknown");
        assert!(target(&unknown, &analyse(&unknown, "tcl9.0"), "jump").is_none());
        assert!(target(&source.replace("Base", "Else"), &current, "jump").is_none());
    }
}

mod object_visibility;

mod command_head_navigation {
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_nav::definition::definition;

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn ensemble_abbreviated_subcommand_resolves_like_the_dispatch_does() {
        crate::install_surfaces();
        // `mak` is an unambiguous prefix of `make` and `-prefixes` defaults to
        // true, so tclsh dispatches it (oracle 8.6.16 / 9.0.4); navigation
        // follows by routing the lookup through
        // `tcl_cmd_core::ensemble::resolve_subcommand`.
        let src = "namespace eval ::widget {\n    namespace ensemble create -map {\n        make ::widget::Make\n    }\n}\nproc ::widget::Make {args} {}\nputs [widget mak hello]\n";
        let analysis = analyse(src);
        let locs = definition(src, 6, 13, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 5);
    }

    #[test]
    fn foreach_rename_reinstall_second_element_also_resolves_to_its_own_wrapper() {
        crate::install_surfaces();
        // TP sibling — proves the fix isn't overfit to the *first* literal
        // list element: `entry` (the second element) resolves too.
        let src = "proc button {args} {return orig_button}\n\
                   proc entry {args} {return orig_entry}\n\
                   namespace eval ::tk::accessible {\n    \
                   foreach wtype {button entry} {\n        \
                   rename ::$wtype ::tk::accessible::orig_$wtype\n        \
                   proc ::$wtype {args} {return wrapped}\n    \
                   }\n\
                   }\n\
                   set r1 [button .b1]\n\
                   set r2 [entry .e1]\n";
        let analysis = analyse(src);
        // Line 9: `set r2 [entry .e1]` — cursor on "entry".
        let locs = definition(src, 9, 9, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 5);
    }

    #[test]
    fn fp_argument_word_sharing_a_procs_name_is_not_resolved_as_a_command() {
        crate::install_surfaces();
        // FP guard — the reduced control with zero indirection.
        // `dump` is the *first argument* of `anotherproc`, not
        // a command; tclsh never looks it up as one, so answering with the
        // same-named proc is a wrong answer, not a miss. Must abstain.
        let src = "proc anotherproc {a b} { return $a }\nproc dump {x} { return $x }\nproc caller {} {\n    return [anotherproc dump 5]\n}\n";
        let analysis = analyse(src);
        // Line 3: `    return [anotherproc dump 5]` — cursor on `dump`.
        let locs = definition(src, 3, 24, &analysis);
        assert!(
            locs.is_empty(),
            "an argument word must not resolve as a command: {locs:?}"
        );
    }

    #[test]
    fn tp_resolved_indirect_head_wins_over_a_same_named_decoy() {
        crate::install_surfaces();
        // TP — the analyser settles `set ns ::tc;
        // ${ns}::setdef` to `::tc::setdef` and records it as an `indirect`
        // invocation.  Ignoring that record and falling through to the
        // bareword lookup answers the unrelated `::other::setdef` instead.
        let src = "namespace eval ::tc { proc setdef {} { return 1 } }\nnamespace eval ::other { proc setdef {} { return 2 } }\nset ns ::tc\n${ns}::setdef\n";
        let analysis = analyse(src);
        // Line 3, col 7 — inside the `${ns}::setdef` head word.
        let locs = definition(src, 3, 7, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 0,
            "must reach ::tc::setdef (line 0), not the ::other decoy (line 1): {locs:?}"
        );
    }
}

mod ordered_namespace_exports;

mod import_slot_lifecycle;

mod namespace_export_snapshots;

mod variable_scope_navigation;

mod class_export_navigation {
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_nav::definition::definition;

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn wildcard_namespace_import_resolves_exported_class() {
        crate::install_surfaces();
        // TP — the class analogue of
        // `wildcard_namespace_import_resolves_exported_proc`:
        // `resolve_class_target_at` is the fixed function directly (the
        // top-level `definition()` provider's own bareword-class match is
        // namespace-blind already and would not exercise this fix).
        let src = "namespace eval Foo {\n    oo::class create Widget {}\n    namespace export Widget\n}\nnamespace import ::Foo::*\nWidget new\n";
        let analysis = analyse(src);
        let hit = definition(src, 5, 0, &analysis);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].start_line, 1);
    }

    #[test]
    fn wildcard_namespace_import_unexported_sibling_class_stays_unresolved() {
        crate::install_surfaces();
        // FP guard — the class analogue: `Other` lives in `Foo` but is
        // never exported, so it must stay unresolved through the wildcard
        // import exactly like the proc case.
        let src = "namespace eval Foo {\n    oo::class create Widget {}\n    oo::class create Other {}\n    namespace export Widget\n}\nnamespace import ::Foo::*\nOther new\n";
        let analysis = analyse(src);
        let hit = definition(src, 6, 0, &analysis);
        assert!(hit.is_empty(), "{hit:?}");
    }
}

mod itcl_family_navigation;

mod retained_command_heads;

mod constructed_namespace {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_names::call_resolution::command_head_and_namespace_at;
    use tcl_lexer::LineIndex;

    #[test]
    fn constructed_colon_namespace_context_survives_editor_projection() {
        crate::install_surfaces();
        let source = "namespace eval : {namespace eval : {list HERE}}";
        let offset = u32::try_from(source.find("list HERE").unwrap()).unwrap();
        let pos = LineIndex::new(source).position_at_utf16(offset, source);
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(
            command_head_and_namespace_at(source, &analysis, pos.line, pos.character.get()),
            Some(("list".to_owned(), "::::::".to_owned()))
        );
    }
}

mod procedure_navigation;

mod nested_namespace_navigation {
    use std::fmt::Write as _;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_nav::definition::definition;

    #[test]
    fn deeply_nested_namespaces_allow_navigation_without_overflowing() {
        const DEPTH: u32 = 80;
        crate::install_surfaces();
        let mut source = String::new();
        for i in 0..DEPTH {
            writeln!(source, "namespace eval ns{i} {{").unwrap();
        }
        source.push_str("set x 1\nputs $x\n");
        for _ in 0..DEPTH {
            source.push_str("}\n");
        }
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let analysis = Analyser::new().analyse(&source, "tcl8.6");
                let _ = definition(&source, DEPTH + 1, 6, &analysis);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}

mod original_export_geometry;
