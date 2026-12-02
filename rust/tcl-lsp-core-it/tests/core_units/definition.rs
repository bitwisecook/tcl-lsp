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

use tcl_compiler::analyser::Analyser;
use tcl_lsp_core::definition::definition;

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
fn returns_no_definition_for_an_unknown_word() {
    crate::install_surfaces();
    let source = "puts hello\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert_eq!(
        definition(source, 0, 6, &analysis),
        [] as [tcl_lsp_core::definition::LspRange; 0]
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
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
}

mod call_resolution;

mod variables {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::definition::definition;

    fn analyse(source: &str) -> tcl_compiler::analyser::AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn jump_to_var_definition() {
        crate::install_surfaces();
        let src = "set greeting hi\nputs $greeting\n";
        let analysis = analyse(src);
        // Cursor inside `$greeting` on line 1.
        let locs = definition(src, 1, 8, &analysis);
        assert_eq!(locs.len(), 1);
        assert_eq!(locs[0].start_line, 0, "{:?}", locs[0]);
    }

    #[test]
    fn jump_to_catch_resultvar_bareword_resolves_to_the_reused_variable() {
        crate::install_surfaces();
        // TP — the finding's other confirmed shape: `catch script name`
        // reuses (writes back into) an *existing* variable — its own
        // bareword token is recorded in `VarDef.references`, not
        // `definition_span` (that stays pinned to the variable's original
        // declaration) — so a cursor placed directly on it must still
        // resolve, to the *original* declaration site.
        let src = "proc resolveSwitch {name def} {\n    catch {foo} name\n    return $name\n}\n";
        let analysis = analyse(src);
        // Cursor on the catch result-var `name` (line 1, col 16-20).
        let locs = definition(src, 1, 17, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 0,
            "must resolve to the original param declaration: {:?}",
            locs[0]
        );
        assert_eq!(locs[0].start_character, 20, "{:?}", locs[0]);
        assert_eq!(locs[0].end_character, 24, "{:?}", locs[0]);
    }

    #[test]
    fn bareword_that_is_not_any_variable_occurrence_does_not_resolve_as_a_variable() {
        crate::install_surfaces();
        // FP guard — an ordinary bareword that never appears as any
        // variable's declaration or reference span (an unrelated command's
        // plain argument) must not be mistaken for a variable declaration
        // site, even in a file containing unrelated variables.
        let src = "proc greet {name} { return $name }\nputs literal\n";
        let analysis = analyse(src);
        // Cursor on `literal` (line 1, col 5-12) — not a variable anywhere.
        let locs = definition(src, 1, 7, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn jump_to_relatively_qualified_var_definition_from_sibling_namespace() {
        crate::install_surfaces();
        // TP — a relative qualifier (`B::v`, no leading `::`) resolves under
        // the *cursor's* command-resolution namespace (tclsh 9.0.4/8.6.16
        // -verified: identical rule to what an unqualified command there
        // would resolve against), not the file's top level. `show` is
        // defined in `::A`, so `B::v` must reach `::A::B::v`, never a
        // top-level `::B::v`.
        let src = "namespace eval ::A {\n    namespace eval ::A::B {\n        variable v \"nested\"\n    }\n    proc show {} {\n        puts $B::v\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on `v` inside `$B::v` (line 5, col 17).
        let locs = definition(src, 5, 17, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 2, "{:?}", locs[0]);
        assert_eq!(locs[0].start_character, 17, "{:?}", locs[0]);
    }

    #[test]
    fn qualified_var_definition_for_var_declared_in_a_reopened_namespace() {
        crate::install_surfaces();
        // TP — a namespace `namespace eval`-reopened in two unrelated
        // places: the qualified reference must find the declaration
        // regardless of which block declares it (no single lexical block
        // may be assumed to hold every variable a qualified reference
        // might mean).
        let src = "namespace eval ::A {\n    proc noop {} {}\n}\nnamespace eval ::A {\n    variable v 1\n}\nputs $::A::v\n";
        let analysis = analyse(src);
        let locs = definition(src, 6, 11, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 4, "{:?}", locs[0]);
    }

    #[test]
    fn namespace_write_and_read_navigate_to_the_release_selected_storage() {
        crate::install_surfaces();
        let source = "set x global\nnamespace eval ::n { set x nsevalset }\nnamespace eval ::n { set y $x }\n";
        for (dialect, reaches_root) in [
            ("tcl8.4", true),
            ("tcl8.5", true),
            ("tcl8.6", true),
            ("tcl9.0", false),
            ("tcl9.1", false),
        ] {
            let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
            let lines: Vec<_> = definition(source, 2, 28, &analysis)
                .into_iter()
                .map(|range| range.start_line)
                .collect();
            assert_eq!(
                lines,
                if reaches_root { &[0, 1][..] } else { &[1] },
                "{dialect}"
            );

            let locations = tcl_lsp_core::references::references(
                source,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
                2,
                28,
                &analysis,
                true,
            );
            let lines: Vec<u32> = locations
                .into_iter()
                .map(|range| range.start_line)
                .collect();
            assert_eq!(
                lines,
                if reaches_root {
                    &[0, 1, 2][..]
                } else {
                    &[1, 2]
                },
                "{dialect}"
            );
        }
    }

    #[test]
    fn qualified_var_definition_abstains_for_unknown_namespace() {
        crate::install_surfaces();
        // TN — a qualified reference into a namespace that's never declared
        // anywhere in the file must abstain (empty), not guess at an
        // unrelated variable.
        let src = "namespace eval ::real {\n    variable v 1\n}\nputs $::nonexistent::v\n";
        let analysis = analyse(src);
        let locs = definition(src, 3, 20, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }
}

mod command_heads;

mod namespace_imports {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::definition::definition;

    fn analyse(source: &str) -> tcl_compiler::analyser::AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn wildcard_namespace_import_resolves_exported_proc() {
        crate::install_surfaces();
        // TP — single command in `Foo`, exported, reached only through the
        // wildcard import (tclsh9.0/8.6-verified: `bar` prints 1).
        let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
        let analysis = analyse(src);
        // Cursor on the bareword `bar` call (line 5, col 0).
        let locs = definition(src, 5, 0, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 1,
            "must resolve to Foo::bar's declaration"
        );
        assert_eq!(locs[0].start_character, 9);
    }

    #[test]
    fn wildcard_namespace_import_resolves_exported_proc_alongside_unexported_sibling() {
        crate::install_surfaces();
        // TP — the finding's own headline shape: `Foo` has both an exported
        // `bar` and an unrelated, unexported `other`. Sibling count must not
        // enter into it: there is no "ambiguity threshold" in real Tcl.
        let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    proc other {} { return 2 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
        let analysis = analyse(src);
        // Cursor on the bareword `bar` call (line 6, col 0).
        let locs = definition(src, 6, 0, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 1,
            "must resolve to Foo::bar's declaration"
        );
        assert_eq!(locs[0].start_character, 9);
    }

    #[test]
    fn single_file_definition_refuses_direction_b_through_the_fallback() {
        crate::install_surfaces();
        // FP guard (CRITICAL) — the whole Direction-B fixture in one
        // document. Oracle (8.6.14 / 9.0.4): the bare call is `invalid command
        // name "p"` and `info commands ::dst::*` is empty, so go-to-definition
        // must not answer `::src::p` through `fallback_proc_by_simple_name`.
        let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export p\n}\nnamespace eval dst {\n    p\n}\n";
        let analysis = analyse(src);
        let locs = definition(src, 10, 4, &analysis);
        assert!(
            locs.is_empty(),
            "the lenient tail match must not overrule the import gate: {locs:?}"
        );
    }

    #[test]
    fn single_file_definition_still_answers_when_the_import_is_live() {
        crate::install_surfaces();
        // TP — the same fixture with the export written *before* the import
        // must still resolve, or the tightening has simply broken the feature.
        let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    p\n}\n";
        let analysis = analyse(src);
        let locs = definition(src, 8, 4, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 1);
    }

    #[test]
    fn the_tail_match_still_answers_where_no_import_names_that_namespace() {
        crate::install_surfaces();
        // Nothing imports `::other` and `::dst` has no path to it: tclsh
        // 8.4-9.1 and jimsh answer `invalid command name "helper"`, so a
        // same-file tail match must not answer.
        let src = "namespace eval other {\n    proc helper {} { return H }\n}\nnamespace eval dst {\n    helper\n}\n";
        let analysis = analyse(src);
        let locs = definition(src, 4, 4, &analysis);
        assert!(
            locs.is_empty(),
            "an unrelated same-file tail match must not answer: {locs:?}"
        );
    }

    #[test]
    fn the_tail_match_still_answers_when_a_gated_import_names_another_namespace() {
        crate::install_surfaces();
        // A dead import of `::src` says nothing about `::other`, and nothing
        // else makes `::other::helper2` visible from `::dst`: tclsh 8.4-9.1
        // answer `invalid command name "helper2"`.
        let src = "namespace eval src {\n    proc helper {} { return S }\n}\nnamespace eval other {\n    proc helper2 {} { return O }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    helper2\n}\n";
        let analysis = analyse(src);
        let locs = definition(src, 10, 4, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn the_tail_match_refuses_a_forgotten_import_too() {
        crate::install_surfaces();
        // TN — the same tightening covers every way the route can be dead,
        // not just the export snapshot: after `namespace forget ::src::p` the
        // bare call is `invalid command name` (oracle on `alias_live_at`), so
        // the fallback must not answer either.
        let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    namespace forget ::src::p\n}\nnamespace eval dst {\n    p\n}\n";
        let analysis = analyse(src);
        let locs = definition(src, 11, 4, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn the_tail_match_refuses_a_call_written_before_its_import() {
        crate::install_surfaces();
        // TN — the call-site ordering reaches the provider through the same
        // door: the call above the import resolves
        // nowhere, the one below it resolves. The early call is caught, as
        // tclsh 8.4-9.1 otherwise stop at `invalid command name "p"` before
        // the import runs (with the catch they print `P` for the later call).
        let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    catch {p}\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    p\n}\n";
        let analysis = analyse(src);
        assert!(
            definition(src, 5, 11, &analysis).is_empty(),
            "the call before the import must not resolve",
        );
        assert_eq!(
            definition(src, 11, 4, &analysis).len(),
            1,
            "the call after it must",
        );
    }

    #[test]
    fn exact_namespace_import_resolves_source_proc_in_document() {
        crate::install_surfaces();
        // FP guard / bonus TP — a plain (non-glob) `namespace import
        // ::Foo::bar` must keep working through the same in-document path
        // (the wildcard resolver's glob match degrades to exact equality
        // for a literal pattern), matching the already-passing
        // cross-document `namespace_import_call_site_references_the_source_command`
        // (`tcl-lsp-core::workspace_index`) — this exercises the same-file
        // case that resolver never covers.
        let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::bar\nbar\n";
        let analysis = analyse(src);
        let locs = definition(src, 5, 0, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 1,
            "must resolve to Foo::bar's declaration"
        );
    }
}

mod object_dispatch;

mod logical_class_navigation {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::definition::definition;

    fn query(
        source: &str,
        offset: usize,
        analysis: &tcl_compiler::analyser::AnalysisResult,
    ) -> Vec<tcl_lsp_core::definition::LspRange> {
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
            [] as [tcl_lsp_core::definition::LspRange; 0]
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
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
}

mod source_position_contracts {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::definition::definition;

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
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        assert_eq!(
            definition(source, 0, u32::MAX, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        assert_eq!(
            definition(source, u32::MAX, 0, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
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

mod method_receivers {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::definition::definition;

    fn analyse(source: &str) -> tcl_compiler::analyser::AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn jump_to_next_super_method() {
        crate::install_surfaces();
        // `next` inside B::greet jumps to the overridden A::greet.
        let src = "oo::class create A {\n    method greet {} { return hi }\n}\noo::class create B {\n    superclass A\n    method greet {} { next }\n}\n";
        let analysis = analyse(src);
        // Cursor on `next` (line 5). `    method greet {} { next }`
        let locs = definition(src, 5, 23, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        // A::greet's name is on line 1 at column 11.
        assert_eq!(locs[0].start_line, 1);
        assert_eq!(locs[0].start_character, 11);
    }

    #[test]
    fn jump_to_nextto_named_class_method() {
        crate::install_surfaces();
        // `nextto A` inside C::greet jumps to A::greet (skipping B).
        let src = "oo::class create A {\n    method greet {} { return hi }\n}\noo::class create B {\n    superclass A\n    method greet {} { next }\n}\noo::class create C {\n    superclass B\n    method greet {} { nextto A }\n}\n";
        let analysis = analyse(src);
        // Cursor on `nextto` (line 9). `    method greet {} { nextto A }`
        let locs = definition(src, 9, 22, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 1, "should land on A::greet");
        assert_eq!(locs[0].start_character, 11);
    }

    #[test]
    fn jump_to_nextto_namespaced_class_method() {
        crate::install_surfaces();
        // `nextto A` names a namespaced sibling bare from within `::Ns::C`.
        // A method body resolves `A` through the object namespace, its
        // `::oo::Helpers` path, then `::` — never `::Ns` — so tclsh 8.6/9.0
        // raise "A does not refer to an object" and there is no target.
        let src = "namespace eval Ns {\n    oo::class create A {\n        method greet {} { return hi }\n    }\n    oo::class create B {\n        superclass A\n        method greet {} { next }\n    }\n    oo::class create C {\n        superclass B\n        method greet {} { nextto A }\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on `nextto` inside C::greet (line 10).
        let locs = definition(src, 10, 28, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn jump_to_nextto_relative_qualified_class_method() {
        crate::install_surfaces();
        // `nextto Ns::A` inside `::Ns::C` falls back to `::` and reaches
        // `::Ns::A` (tclsh 8.6/9.0 dispatch `::Ns::A::greet`).
        let src = "namespace eval Ns {\n    oo::class create A {\n        method greet {} { return hi }\n    }\n    oo::class create B {\n        superclass A\n        method greet {} { next }\n    }\n    oo::class create C {\n        superclass B\n        method greet {} { nextto Ns::A }\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on `nextto` inside C::greet (line 10).
        let locs = definition(src, 10, 28, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        // ::Ns::A::greet's name token is on line 2.
        assert_eq!(locs[0].start_line, 2, "should land on ::Ns::A::greet");
    }

    #[test]
    fn jump_to_nextto_fully_qualified_class_method() {
        crate::install_surfaces();
        // `nextto ::Ns::A` inside `::Ns::C` (tclsh 8.6/9.0 dispatch
        // `::Ns::A::greet`).
        let src = "namespace eval Ns {\n    oo::class create A {\n        method greet {} { return hi }\n    }\n    oo::class create B {\n        superclass A\n        method greet {} { next }\n    }\n    oo::class create C {\n        superclass B\n        method greet {} { nextto ::Ns::A }\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on `nextto` inside C::greet (line 10).
        let locs = definition(src, 10, 28, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        // ::Ns::A::greet's name token is on line 2.
        assert_eq!(locs[0].start_line, 2, "should land on ::Ns::A::greet");
    }

    #[test]
    fn nextto_refuses_a_class_name_reached_through_the_helpers_path() {
        crate::install_surfaces();
        // Bare `A` reaches `::oo::Helpers::A` through the method body's
        // namespace path before `::A`: tclsh 8.6/9.0 dispatch
        // `::oo::Helpers::A::greet` (line 2), never `::A::greet` (line 6).
        // The run-time object namespace is not modelled, so the answer is
        // refused rather than guessed.
        let src = "namespace eval ::oo::Helpers {\n    oo::class create A {\n        method greet {} { return helpers }\n    }\n}\noo::class create A {\n    method greet {} { return root }\n}\noo::class create C {\n    superclass ::A ::oo::Helpers::A\n    method greet {} { nextto A }\n}\n";
        let analysis = analyse(src);
        // Cursor on `nextto` inside C::greet (line 10).
        let locs = definition(src, 10, 22, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn nextto_picks_occurrence_at_cursor_not_first_on_line() {
        crate::install_surfaces();
        // The line has a decoy `nextto` earlier (inside a string) before the
        // real `nextto A`.  With the cursor on the real one, resolution must
        // read the class after *that* occurrence (A), not the first match.
        let src = "oo::class create A {\n    method greet {} { return hi }\n}\noo::class create B {\n    superclass A\n    method greet {} { next }\n}\noo::class create C {\n    superclass B\n    method greet {} { set x \"nextto Z\" ; nextto A }\n}\n";
        let analysis = analyse(src);
        // Cursor inside the real `nextto` (line 9, col 44).
        let locs = definition(src, 9, 44, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 1,
            "should land on A::greet, not the string decoy"
        );
        assert_eq!(locs[0].start_character, 11);
    }

    #[test]
    fn definition_does_not_resolve_an_unclosed_braced_instance_head() {
        crate::install_surfaces();
        let src = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n${x bark\n";
        let analysis = analyse(src);
        let locs = definition(src, 4, 4, &analysis);
        assert!(
            locs.is_empty(),
            "unclosed `${{x` must not dispatch through real `x`: {locs:?}"
        );
    }

    #[test]
    fn hyphenated_and_angle_bracketed_methods_resolve_from_a_call_site() {
        crate::install_surfaces();
        // TP — end-to-end. `with-dash` starts with an ASCII lowercase
        // letter so it is exported and dispatches externally; the TIP 558
        // accessor `<ReadProp-x>` starts with `<` so it is *unexported* and
        // only reachable from inside the class via `my` (oracle: tclsh
        // 9.0.4 answers `unknown method "<foo>"` for an external call but
        // runs `my <ReadProp-x>` fine).
        let src = concat!(
            "oo::class create C {\n",
            "    method with-dash {} { return 1 }\n",
            "    method <ReadProp-x> {} { return 2 }\n",
            "    method probe {} { my <ReadProp-x> }\n",
            "}\n",
            "C create rex\n",
            "rex with-dash\n",
        );
        let analysis = analyse(src);
        let dash = definition(src, 6, 6, &analysis);
        assert_eq!(dash.len(), 1, "{dash:?}");
        assert_eq!(dash[0].start_line, 1);
        assert_eq!(dash[0].start_character, 11);
        let prop = definition(src, 3, 28, &analysis);
        assert_eq!(prop.len(), 1, "{prop:?}");
        assert_eq!(prop[0].start_line, 2);
        assert_eq!(prop[0].start_character, 11);
    }

    #[test]
    fn unexported_angle_bracketed_method_is_not_externally_dispatchable() {
        crate::install_surfaces();
        // TN — the export rule still applies to the widened word: an
        // external `rex <ReadProp-x>` is `unknown method` in real Tcl
        // (verified, tclsh 8.6.14 + 9.0.4), so it must resolve to nothing
        // rather than to the declaration.
        let src = concat!(
            "oo::class create C {\n",
            "    method <ReadProp-x> {} { return 2 }\n",
            "}\n",
            "C create rex\n",
            "rex <ReadProp-x>\n",
        );
        let analysis = analyse(src);
        assert_eq!(
            definition(src, 4, 8, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
}

mod source_advice {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::declaration::declaration;
    use tcl_lsp_core::definition::definition;

    #[test]
    fn definition_withdraws_stale_source_answers() {
        crate::install_surfaces();
        let source = "proc p {} {}; p";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(definition(source, 0, 14, &analysis).len(), 1);
        assert_eq!(
            definition("# changed\nproc p {} {}; p", 0, 14, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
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
            [] as [tcl_lsp_core::definition::LspRange; 0]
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
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        assert_eq!(
            declaration(source, 0, 100, profile, &analysis, registry),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        assert_eq!(
            declaration(source, 2, 0, profile, &analysis, registry),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
}

mod configured_receiver_navigation {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::definition::definition;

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
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::definition::{LspRange, definition, span_to_range};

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

mod variable_navigation {
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lsp_core::definition::definition;

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn multi_list_foreach_name_resolves_to_its_own_loop_not_an_unrelated_later_one() {
        crate::install_surfaces();
        // The failure mode on the real pix corpus file (docs/pixdoc.tcl) — a
        // *second* `foreach` reusing the bare name `name` (a wholly
        // unrelated, later loop) wins whenever it is the only `VarDef` named
        // `name` in the flat top-level scope, which happens if the first
        // loop's own `name` (the second varList of a `foreach dirName
        // {...} name {...} {...}` multi-list form) is not bound at
        // all. tclsh9.0/8.6 both prove `name` inside the first loop's body
        // is that loop's own variable, never reaching the second loop.
        let src = "foreach dirName {src src {src core}} name {alpha beta gamma} {\n    puts \"$dirName $name\"\n    if {$name eq \"pixutils\"} { puts skip }\n}\nforeach name {examples color changes} {\n    puts $name.ruff\n}\n";
        let analysis = analyse(src);
        // Cursor on the first loop's own `$name` read (line 1, col 21).
        let locs = definition(src, 1, 21, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 0,
            "must resolve to the first loop's own `name` clause (line 0), not the unrelated second loop (line 4): {locs:?}"
        );
        assert_eq!(locs[0].start_character, 37);

        // Same wrong-location bug reproduced from a second usage inside
        // the same loop body (line 2, `if {$name eq ...}`).
        let locs2 = definition(src, 2, 10, &analysis);
        assert_eq!(locs2.len(), 1, "{locs2:?}");
        assert_eq!(locs2[0].start_line, 0, "{locs2:?}");
    }

    #[test]
    fn jump_to_proc_param_bareword_declaration_resolves_to_itself() {
        crate::install_surfaces();
        // TP — a cursor placed directly on a proc parameter's own bareword
        // name (not a `$`-prefixed read) must resolve, even though
        // `scope_chain_at` never reaches the proc's own scope for a byte
        // offset inside the parameter list, which sits textually *before*
        // that scope's `body_span` even starts.
        let src = "proc greet {name} { return $name }\n";
        let analysis = analyse(src);
        // Cursor on `name` inside the parameter list (col 12-16).
        let locs = definition(src, 0, 13, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 0, "{:?}", locs[0]);
        assert_eq!(locs[0].start_character, 12, "{:?}", locs[0]);
        assert_eq!(locs[0].end_character, 16, "{:?}", locs[0]);
    }

    #[test]
    fn jump_to_absolutely_qualified_var_definition() {
        crate::install_surfaces();
        // TP — the shape defer.tcl's `$::defer::idVar` and uri.tcl's
        // namespace-current pattern both reduce to: a `variable` declared at
        // namespace-eval scope, referenced elsewhere via its fully
        // `::`-qualified name.
        let src = "namespace eval ::simple {\n    variable v \"hello\"\n}\nputs $::simple::v\n";
        let analysis = analyse(src);
        // Cursor on `v` inside `$::simple::v` (line 3, col 16).
        let locs = definition(src, 3, 16, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 1, "{:?}", locs[0]);
        assert_eq!(locs[0].start_character, 13, "{:?}", locs[0]);
        assert_eq!(locs[0].end_character, 14, "name-sized span: {:?}", locs[0]);
    }

    #[test]
    fn qualified_var_definition_does_not_match_a_same_named_proc_local() {
        crate::install_surfaces();
        // FP guard — a proc's local variable must never satisfy a
        // namespace-qualified lookup even though the proc's own
        // command-resolution namespace coincides with the target: `f`'s
        // local `v` is unrelated to `::A::v`, which is never declared here.
        let src =
            "namespace eval ::A {\n    proc f {} {\n        set v 1\n    }\n}\nputs $::A::v\n";
        let analysis = analyse(src);
        let locs = definition(src, 5, 11, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    /// Go-to-definition of a formal-parameter use must resolve to
    /// the parameter *name* in the declaration, not the proc name (proc) or the
    /// whole method/constructor body (`TclOO`). The returned range must be a
    /// single-line, name-sized span over `arg1`.
    #[test]
    fn param_definition_points_at_the_name_not_the_body() {
        crate::install_surfaces();
        let cases = [
            // (source, usage line, usage char, expected decl line, decl start col)
            (
                "proc greet {arg1 arg2} {\n    puts $arg1\n}\n",
                1,
                11,
                0,
                12,
            ),
            (
                "oo::class create C {\n    method m {arg1 arg2} {\n        puts $arg1\n    }\n}\n",
                2,
                15,
                1,
                14,
            ),
            (
                "oo::class create C {\n    constructor {arg1 arg2} {\n        puts $arg1\n    }\n}\n",
                2,
                15,
                1,
                17,
            ),
        ];
        for (src, ul, uc, dl, dc) in cases {
            let analysis = analyse(src);
            let locs = definition(src, ul, uc, &analysis);
            assert_eq!(locs.len(), 1, "one def for {src:?}: {locs:?}");
            let r = locs[0];
            assert_eq!(r.start_line, dl, "decl line for {src:?}: {r:?}");
            assert_eq!(r.start_character, dc, "decl col for {src:?}: {r:?}");
            // Name-sized: same line, spans the 4-char `arg1`.
            assert_eq!(r.end_line, dl, "decl is single-line for {src:?}: {r:?}");
            assert_eq!(
                r.end_character - r.start_character,
                4,
                "decl spans `arg1` (4 chars) for {src:?}: {r:?}",
            );
        }
    }

    #[test]
    fn proc_local_var_jumps_to_proc_scope_definition() {
        crate::install_surfaces();
        // `local` is defined inside `proc f`.  Cursor on
        // `$local` inside `f`'s body must jump to the
        // proc-local definition, not the global scope
        // (which has none).
        let src = "proc f {} {\n    set local 1\n    puts $local\n}\n";
        let analysis = analyse(src);
        // Cursor inside `$local` on line 2.
        let locs = definition(src, 2, 12, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        // The proc-local `set local 1` is on line 1.
        assert_eq!(locs[0].start_line, 1, "{:?}", locs[0]);
    }
}

mod next_dispatch_context {
    use std::sync::Arc;
    use tcl_compiler::analyser::{Analyser, AnalysisResult, ResolvedAnalysisInput};
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::definition::{LspRange, definition, span_to_range};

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
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lsp_core::definition::definition;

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

mod ordered_namespace_exports {
    use super::import_slot_lifecycle::imported_name_at;
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lsp_core::definition::definition;

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn wildcard_namespace_import_wins_over_an_unrelated_decoy_with_the_same_simple_name() {
        crate::install_surfaces();
        // TP — a bareword call reached via a wildcard import must consult
        // `namespace_imports`: falling straight to
        // `fallback_proc_by_simple_name`'s lenient "any proc with this simple
        // name, prefer lexicographically smallest qualified name" tie-break
        // silently resolves (and hovers) to an entirely unrelated,
        // never-imported decoy
        // (`::decoyns::helper`, "d" < "r") instead of the real,
        // oracle-proven target (`::realns::helper`, tclsh9.0/8.6-verified:
        // prints `REAL`). The wildcard-import resolution is tried *before*
        // that fallback, so it must win here.
        let src = "namespace eval realns {\n    namespace export helper\n    proc helper {} { return REAL }\n}\nnamespace eval decoyns {\n    proc helper {} { return DECOY }\n}\nnamespace eval userns {\n    namespace import ::realns::*\n    proc run {} {\n        return [helper]\n    }\n}\n";
        let analysis = analyse(src);
        // Cursor on the bareword `helper` call inside `userns::run` (line
        // 10, col 16 — `        return [helper]`).
        let locs = definition(src, 10, 16, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(
            locs[0].start_line, 2,
            "must resolve to realns::helper (the exported, imported target), \
         not the decoy: {locs:?}"
        );
    }

    #[test]
    fn export_clear_before_the_import_does_revoke() {
        crate::install_surfaces();
        // TN — the ordering gate is real in both directions: a `-clear`
        // written *before* the import leaves nothing for it to bind.
        // Oracle: after `namespace export -clear`, `namespace export`
        // returns the empty list, and the later import binds no command.
        let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n    namespace export p\n    namespace export -clear\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        let hit = imported_name_at(src, &analysis, "dst", "p", u32::MAX, None);
        assert!(
            hit.is_none(),
            "a `-clear` before the import leaves nothing exported: {hit:?}"
        );
    }

    #[test]
    fn export_clear_with_patterns_on_the_same_call_keeps_only_the_new_ones() {
        crate::install_surfaces();
        // TP + TN — `namespace export a b; namespace export -clear p` leaves
        // exactly `p` exported (oracle: `namespace export` → `p`), so an
        // import after it binds `p` and not `a`.
        let src = "rename auto_import savedPrelude; namespace eval src {\n    proc a {} { return A }\n    proc p {} { return P }\n    namespace export a\n    namespace export -clear p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        assert!(
            imported_name_at(src, &analysis, "dst", "p", u32::MAX, None).is_some(),
            "the `-clear` call's own pattern survives it"
        );
        assert!(
            imported_name_at(src, &analysis, "dst", "a", u32::MAX, None).is_none(),
            "the pattern cleared by the same call must not survive"
        );
    }

    #[test]
    fn separate_export_calls_are_additive() {
        crate::install_surfaces();
        // TP — `namespace export a` then `namespace export b` exports both
        // (oracle: `namespace export` → `a b`); `export` appends, it does
        // not replace. A snapshot model that kept only the newest call's
        // patterns would lose `a`.
        let src = "namespace eval src {\n    proc a {} { return A }\n    proc b {} { return B }\n    namespace export a\n    namespace export b\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        for name in ["a", "b"] {
            assert!(
                imported_name_at(src, &analysis, "dst", name, u32::MAX, None).is_some(),
                "`{name}` must stay exported — `namespace export` is additive"
            );
        }
    }

    #[test]
    fn export_glob_patterns_use_tcl_glob_semantics() {
        crate::install_surfaces();
        // TP + TN — export patterns are glob *patterns*: oracle `namespace
        // export get*` with `getX`/`setX` in the namespace imports only
        // `getX` (`::dst::setX` → `invalid command name`).
        let src = "namespace eval src {\n    proc getX {} { return GX }\n    proc setX {} { return SX }\n    namespace export get*\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        assert!(imported_name_at(src, &analysis, "dst", "getX", u32::MAX, None).is_some());
        assert!(imported_name_at(src, &analysis, "dst", "setX", u32::MAX, None).is_none());
    }

    #[test]
    fn an_export_written_before_the_proc_still_exports_it() {
        crate::install_surfaces();
        // TP — an export pattern is a *name pattern*, not a reference to a
        // command: oracle `namespace eval ::src {namespace export p; proc p
        // {} {return P}}` then importing `::src::*` yields a working
        // `::dst::p`. Nothing in the snapshot may require the proc to have
        // been defined by the time the export ran.
        let src = "namespace eval src {\n    namespace export p\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        assert!(
            imported_name_at(src, &analysis, "dst", "p", u32::MAX, None).is_some(),
            "`namespace export` names a pattern, not an existing command"
        );
    }

    #[test]
    fn an_import_inside_a_body_sees_a_later_top_level_export() {
        crate::install_surfaces();
        // TP — the same-document half of the ordering rule the workspace tier
        // must match (pinned on both sides so they cannot drift): the import
        // runs only when `setup` is called, by which
        // time the whole file — including the `namespace export` written below
        // it — has loaded. Oracle (tclsh 8.6.14 / 9.0.4): `::app::setup;
        // ::app::run` → `HELP`.
        //
        // `indirection::in_effect` states exactly that; a plain offset compare
        // does not.
        let src = "namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    proc setup {} { namespace import ::src::*; p }\n}\nnamespace eval src {\n    namespace export p\n}\n::dst::setup\n";
        let analysis = analyse(src);
        let cursor = u32::try_from(src.find("; p }").unwrap() + 2).unwrap();
        let hit = imported_name_at(src, &analysis, "dst", "p", cursor, None);
        assert!(
            hit.as_deref().is_some_and(|target| target == "::src::p"),
            "a body-local import observes a top-level export written later in \
         the same file: {hit:?}"
        );
    }

    #[test]
    fn an_export_in_the_importing_body_itself_stays_ordered() {
        crate::install_surfaces();
        // FN guard for the leniency above: the "whole file loads first"
        // exception does not extend to a statement of the *same* body, where
        // the offsets are in genuine execution order. Oracle: `proc setup {}
        // {namespace import ::src::*; namespace eval ::src {namespace export
        // p}}` then `::dst::setup` leaves `::dst::p` an invalid command name.
        let src = "namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    proc setup {} { namespace import ::src::* ; namespace eval ::src { namespace export p }; p }\n}\ncatch {::dst::setup}\n";
        let analysis = analyse(src);
        let cursor = u32::try_from(src.find("; p }").unwrap() + 2).unwrap();
        let hit = imported_name_at(src, &analysis, "dst", "p", cursor, None);
        assert!(
            hit.is_none(),
            "an export written after the import in the same body has not run \
         yet: {hit:?}"
        );
    }

    #[test]
    fn a_command_named_like_the_export_flag_is_exportable() {
        crate::install_surfaces();
        // TP — the user-visible consequence of consuming only one `-clear`:
        // `namespace export -clear -clear`
        // exports a command genuinely *named* `-clear`, and a wildcard import
        // then binds it. Oracle (tclsh 8.6.14 / 9.0.4): `namespace export`
        // returns `-clear`, and `info commands ::dst::*` lists `::dst::-clear`.
        // Consuming both words as flags would drop the export entirely.
        let src = "namespace eval src {\n    proc -clear {} { return DC }\n    namespace export -clear -clear\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        let hit = imported_name_at(src, &analysis, "dst", "-clear", u32::MAX, None);
        assert!(
            hit.as_deref()
                .is_some_and(|target| target == "::src::-clear"),
            "the second `-clear` is an export pattern, not a second flag: {hit:?}"
        );
    }
}

mod import_slot_lifecycle;

mod namespace_export_snapshots {
    use super::import_slot_lifecycle::{analyse, imported_name_at, modeled_import_target};
    use tcl_lsp_core::workspace_index::WorkspaceIndex;

    #[test]
    fn wildcard_namespace_import_unexported_sibling_stays_unresolved() {
        crate::install_surfaces();
        // FP guard (CRITICAL) — `other` lives in `Foo` but is never
        // exported, so real Tcl's `namespace import ::Foo::*` never binds
        // it: a bare `other` call errors "invalid command name" at runtime
        // (Tcl manual, `namespace` — "namespace import" only imports
        // exported names). The wildcard-import resolver must not
        // manufacture a resolution the interpreter itself would reject.
        //
        // Exercises `proc_visible_via_wildcard_import` directly rather than
        // the full `definition()` provider: `resolve_called_proc`'s own
        // pre-existing, unrelated lenient fallback
        // (`fallback_proc_by_simple_name`, "any proc with this simple name,
        // anywhere") would otherwise also resolve a bare `other` call
        // regardless of import/export state — a longstanding, documented
        // leniency for procs whose defining namespace isn't statically
        // visible, not the gate this test is proving.
        let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    proc other {} { return 2 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nother\n";
        let analysis = analyse(src);
        let hit = imported_name_at(src, &analysis, "::", "other", u32::MAX, None);
        assert!(
            hit.is_none(),
            "an unexported sibling must stay unresolved through the wildcard import: {hit:?}"
        );
    }

    #[test]
    fn import_site_snapshot_survives_a_later_export_clear() {
        crate::install_surfaces();
        // TP, direction A — `namespace export -clear` after the
        // import does NOT revoke the alias the import already installed.
        // Oracle: `namespace eval ::src {proc p {} {return P}; namespace
        // export p}; namespace eval ::dst {namespace import ::src::*};
        // namespace eval ::src {namespace export -clear}; ::dst::p` → `P`,
        // and `info commands ::dst::*` still lists `::dst::p`.
        let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export -clear\n}\n";
        let analysis = analyse(src);
        let hit = imported_name_at(src, &analysis, "dst", "p", u32::MAX, None);
        assert!(
            hit.as_deref().is_some_and(|target| target == "::src::p"),
            "a `-clear` written after the import must not revoke it: {hit:?}"
        );
    }

    #[test]
    fn import_site_snapshot_ignores_a_later_export() {
        crate::install_surfaces();
        // FP guard (CRITICAL), direction B — exporting a name
        // *after* an import does not add it retroactively. Oracle:
        // `namespace eval ::src {proc p {} {return P}}; namespace eval ::dst
        // {namespace import ::src::*}; namespace eval ::src {namespace export
        // p}; ::dst::p` → `invalid command name "::dst::p"`.
        let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export p\n}\n";
        let analysis = analyse(src);
        let hit = imported_name_at(src, &analysis, "dst", "p", u32::MAX, None);
        assert!(
            hit.is_none(),
            "an export written after the import must not apply retroactively: {hit:?}"
        );
    }

    #[test]
    fn a_global_rooted_import_is_export_gated_in_document_too() {
        crate::install_surfaces();
        // TN / TP pair — `namespace import ::p` reads as an *empty* source
        // namespace, which is easy to skip and so bypass the gate. Oracle
        // (8.6.14 /
        // 9.0.4): without `namespace export p` at global level the import is a
        // silent no-op and `info commands ::dst::*` stays empty; with it,
        // `::dst::p` binds.
        let ungated =
            "proc p {} { return GLOBAL }\nnamespace eval dst {\n    namespace import ::p\n}\n";
        let analysis = analyse(ungated);
        let index = WorkspaceIndex::from_documents([("file:///imports.tcl", &analysis)]);
        assert_eq!(
            index.resolve_command_target("::dst::p"),
            "::dst::p",
            "an unexported global command installs nothing",
        );
        let gated = "proc p {} { return GLOBAL }\nnamespace export p\nnamespace eval dst {\n    namespace import ::p\n}\n";
        let analysis = analyse(gated);
        let index = WorkspaceIndex::from_documents([("file:///imports.tcl", &analysis)]);
        assert_eq!(
            index.resolve_command_target("::dst::p"),
            "::p",
            "with the export it binds",
        );
    }

    #[test]
    fn a_second_import_after_a_later_export_does_pick_the_name_up() {
        crate::install_surfaces();
        // TP — each import takes its own snapshot, so the *second* import,
        // written after the export, binds `q` even though the first could
        // not. Oracle: `namespace eval ::src {proc p …; proc q …; namespace
        // export p}; namespace eval ::dst {namespace import ::src::*};
        // namespace eval ::src {namespace export -clear p q}; namespace eval
        // ::dst {namespace import ::src::*}` → both `::dst::p` and
        // `::dst::q` run.
        let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n    proc q {} { return Q }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export -clear p q\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
        let analysis = analyse(src);
        for name in ["p", "q"] {
            let hit = modeled_import_target(&analysis, "dst", name, u32::MAX, None);
            assert!(
                hit.is_some(),
                "the second import must see `{name}`: {hit:?}"
            );
        }
    }
}

mod variable_scope_navigation;

mod class_export_navigation {
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lsp_core::definition::definition;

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

mod retained_command_heads {
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::definition::{LspRange, command_head_and_namespace_at, definition};

    fn logical_procedure_navigation_analysis(source: &str) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    }

    #[test]
    fn logical_autoload_head_uses_the_retained_source_namespace_and_refuses_stale_heads() {
        crate::install_surfaces();
        let source = "namespace eval ::scope {proc p {} {}; p 1}";
        let analysis = logical_procedure_navigation_analysis(source);
        assert!(analysis.allows_retained_logical_declaration_advice());
        let cursor = source.rfind("p 1").unwrap();
        assert_eq!(
            command_head_and_namespace_at(source, &analysis, 0, u32::try_from(cursor).unwrap(),),
            Some(("p".to_owned(), "::scope".to_owned()))
        );
        assert!(
            command_head_and_namespace_at(
                &format!("{source} "),
                &analysis,
                0,
                u32::try_from(cursor).unwrap(),
            )
            .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            command_head_and_namespace_at(source, &missing, 0, u32::try_from(cursor).unwrap(),)
                .is_none()
        );

        let computed = "namespace eval ::scope {set head p; $head}";
        let computed_analysis = logical_procedure_navigation_analysis(computed);
        let computed_cursor = computed.rfind("$head").unwrap() + 1;
        assert!(
            command_head_and_namespace_at(
                computed,
                &computed_analysis,
                0,
                u32::try_from(computed_cursor).unwrap(),
            )
            .is_none()
        );
    }

    #[test]
    fn retained_loaded_indirect_definition_does_not_use_a_local_qname_decoy() {
        use std::sync::Arc;
        use tcl_compiler::command_binding::{SourceAnalysisEntry, TrustedSourceModuleLoader};
        use tcl_names::origin::SourceOriginKind;
        crate::install_surfaces();
        let source = "proc greet {} { return local }\nsource provider.tcl\nset cmd greet\n$cmd\n";
        let entry = Arc::new(SourceAnalysisEntry {
            trusted_source_modules: vec![TrustedSourceModuleLoader::new(
                tcl_dialect::model::Family::Tcl,
                "provider.tcl".to_owned(),
                None,
                "loaded-provider".to_owned(),
                &Arc::from("proc greet {} {return loaded}"),
            )],
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_6,
            )),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        });
        let analysis = Analyser::new()
            .with_source_analysis_entry(entry)
            .analyse(source, "tcl8.6")
            .clone();
        let invocation = analysis
            .command_invocations
            .iter()
            .find(|invocation| invocation.indirect)
            .expect("positioned indirect call");
        let offset = invocation.range.start();
        let receipt = invocation
            .resolved_definition
            .as_ref()
            .expect("actual loaded definition receipt");
        assert!(matches!(
            receipt.allocation().site.source.kind(),
            SourceOriginKind::Loaded { .. }
        ));
        let reference = invocation
            .resolved_command_reference
            .as_ref()
            .expect("full actual loaded reference");
        assert_eq!(reference.definition(), Some(receipt));
        if let Some(linked) = reference.linked_definition() {
            assert!(
                matches!(
                    linked.allocation().site.source.kind(),
                    SourceOriginKind::Loaded { .. }
                ),
                "linked current definition must retain its foreign implementation: {linked:?}"
            );
        }
        let pos = LineIndex::new(source).position_at_utf16(offset, source);
        assert_eq!(
            definition(source, pos.line, pos.character.get(), &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }

    #[test]
    fn indirect_alias_wrapper_does_not_borrow_a_displaced_class_definition() {
        crate::install_surfaces();
        let source = "oo::class create C {}\nrename C savedClass\ninterp alias {} C {} list ALIAS\nset ns ::\n${ns}C\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let invocation = analysis
            .command_invocations
            .iter()
            .find(|invocation| invocation.indirect)
            .expect("retained indirect alias lookup");
        let reference = invocation
            .resolved_command_reference
            .as_ref()
            .unwrap_or_else(|| {
                panic!(
                    "actual alias slot reference: {:?}",
                    analysis
                        .command_invocations
                        .iter()
                        .map(|call| (
                            call.range,
                            call.name.as_str(),
                            call.resolved_qualified_name.as_deref(),
                            call.resolved_command_reference.as_ref().and_then(
                                tcl_compiler::command_binding::SourceCommandReference::slot
                            ),
                        ))
                        .collect::<Vec<_>>()
                )
            });
        assert!(reference.definition().is_none());
        assert!(reference.linked_definition().is_none());
        assert!(matches!(
            reference.binding(),
            tcl_compiler::command_binding::SourceCommandReferenceBinding::Direct {
                kind: tcl_names::command::BindingKind::Alias,
                ..
            }
        ));
        assert!(invocation.resolved_definition.is_none());
        assert!(!invocation.resolved_user_definition);
        assert_eq!(definition(source, 4, 5, &analysis), [] as [LspRange; 0]);
    }
}

mod constructed_namespace {
    use tcl_compiler::analyser::Analyser;
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::definition::command_head_and_namespace_at;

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

mod procedure_navigation {
    use tcl_compiler::analyser::{Analyser, AnalysisResult};
    use tcl_lexer::LineIndex;
    use tcl_lsp_core::definition::{definition, span_to_range};

    fn logical_procedure_navigation_analysis(source: &str) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    }

    #[test]
    fn logical_proc_targets_keep_displaced_original_declaration_locations() {
        crate::install_surfaces();
        let source =
            "proc repeated {first} {return $first}\nproc repeated {second} {return $second}\n";
        let analysis = logical_procedure_navigation_analysis(source);
        for line in [0, 1] {
            let hit = definition(source, line, 6, &analysis);
            assert_eq!(hit.len(), 1);
            assert_eq!(
                (
                    hit[0].start_line,
                    hit[0].start_character,
                    hit[0].end_character
                ),
                (line, 5, 13)
            );
        }
    }

    #[test]
    fn original_vendor_definition_uses_current_direct_source_headers() {
        crate::install_surfaces();
        for (dialect, source, cursor, declaration) in [
            (
                "f5-iapps",
                "proc helper {argument} {return $argument}\nhelper 1",
                7,
                "helper",
            ),
            ("f5-iapps", r"proc {p\uD800} {} {}", 9, r"p\uD800"),
            (
                "f5-irules",
                "when HTTP_REQUEST {set local 1}",
                9,
                "HTTP_REQUEST",
            ),
        ] {
            let analysis = Analyser::new().analyse(source, dialect);
            let start = u32::try_from(source.find(declaration).unwrap()).unwrap();
            let end = start + u32::try_from(declaration.len()).unwrap();
            let range = span_to_range(
                source,
                &LineIndex::new(source),
                tcl_lexer::Span::new(start, end),
            );
            assert_eq!(definition(source, 0, cursor, &analysis), [range]);
            assert_eq!(
                definition(&format!("# displaced\n{source}"), 0, cursor, &analysis),
                [] as [tcl_lsp_core::definition::LspRange; 0]
            );
        }
    }

    #[test]
    fn original_proc_and_class_selection_uses_current_typed_publications() {
        crate::install_surfaces();
        let proc_source = r"proc p\uD800 {} {}
proc p\uD801 {} {}
p\uD800";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let analysis = Analyser::new().analyse(proc_source, dialect);
            let hit = definition(proc_source, 2, 1, &analysis);
            assert_eq!(hit.len(), 1, "{dialect}");
            assert_eq!(hit[0].start_line, 0, "{dialect}");
            assert_eq!(
                definition(&format!("{proc_source}\n# changed"), 2, 1, &analysis),
                [] as [tcl_lsp_core::definition::LspRange; 0]
            );
        }
    }

    #[test]
    fn logical_simple_name_assistance_does_not_supply_call_target_authority() {
        crate::install_surfaces();
        let source = "namespace eval other {proc helper {value} {return $value}}\nhelper data\n";
        let analysis = logical_procedure_navigation_analysis(source);
        assert_eq!(
            definition(source, 1, 1, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
}

mod nested_namespace_navigation {
    use std::fmt::Write as _;
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::definition::definition;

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

mod original_export_geometry {
    use tcl_compiler::analyser::Analyser;
    use tcl_lsp_core::namespace_import::{ExportVerdict, NamespaceExportOracle};
    use tcl_lsp_core::source_graph::RunPoint;
    use tcl_lsp_core::workspace_index::WorkspaceIndex;

    const URI: &str = "file:///library.tcl";

    #[test]
    fn counted_export_slots_are_distinct_at_a_single_document_import() {
        crate::install_surfaces();
        let source = r"namespace eval lib {proc p\uD800 {} {}; proc p\uD801 {} {}; namespace export p\uD800; namespace export -clear p\uD801}; namespace import ::lib::*";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let index = WorkspaceIndex::from_documents([(URI, &analysis)]);
        let (_, import) = index
            .original_namespace_patterns()
            .find(|(_, pattern)| {
                pattern.span().start() as usize > source.rfind("namespace import").unwrap()
            })
            .unwrap();
        assert_eq!(analysis.original_procedure_declarations().count(), 2);
        for declaration in analysis.original_procedure_declarations() {
            let expected = match declaration.name().slot().simple.as_bytes() {
                b"p\xed\xa0\x80" => ExportVerdict::NotExported,
                b"p\xed\xa0\x81" => ExportVerdict::Exported,
                other => panic!("unexpected counted name {other:?}"),
            };
            assert_eq!(
                index.original_import_export_verdict(import, declaration.name(), URI),
                expected
            );
        }
    }

    #[test]
    fn original_document_export_observability_keeps_opaque_namespace_and_policy() {
        crate::install_surfaces();
        let source = r"namespace eval n\uD800 {proc p {} {}; namespace export other}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let declaration = analysis
            .original_procedure_declarations()
            .next()
            .unwrap()
            .name();
        let index = WorkspaceIndex::from_documents([(URI, &analysis)]);
        let exports = index.export_snapshot();
        let point = RunPoint {
            uri: URI,
            at: u32::try_from(source.len()).unwrap(),
            enclosing_body: None,
        };
        assert_eq!(
            exports.exported_at_original(declaration.slot(), declaration.policy(), point),
            ExportVerdict::NotExported
        );
        let foreign =
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0)
                .authored_name_policy()
                .unwrap();
        assert_eq!(
            exports.exported_at_original(declaration.slot(), foreign, point),
            ExportVerdict::Unknown
        );
    }

    #[test]
    fn document_export_adopter_keeps_conditional_clear_unknown() {
        crate::install_surfaces();
        for (source, expected) in [
            (
                "proc p {} {}; namespace export p; namespace export -clear",
                ExportVerdict::NotExported,
            ),
            (
                "proc p {} {}; namespace export p; if {$x} {namespace export -clear}",
                ExportVerdict::Exported,
            ),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let declaration = analysis
                .original_procedure_declarations()
                .next()
                .unwrap()
                .name();
            let index = WorkspaceIndex::from_documents([(URI, &analysis)]);
            let point = RunPoint {
                uri: URI,
                at: u32::try_from(source.len()).unwrap(),
                enclosing_body: None,
            };
            assert_eq!(
                index.export_snapshot().exported_at_original(
                    declaration.slot(),
                    declaration.policy(),
                    point
                ),
                expected
            );
        }
    }
}
