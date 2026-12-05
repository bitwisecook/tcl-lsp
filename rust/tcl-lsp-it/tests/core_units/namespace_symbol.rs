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

mod namespace_queries {
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_names::namespace_symbol::{
        NamespaceFacts, namespace_all_spans, namespace_cell_at_offset, namespace_declaration_spans,
        namespace_facts, namespace_hover_markdown, namespace_hover_text,
        namespace_implicit_parent_span_in, namespace_implicit_parent_spans,
        namespace_reference_spans, namespace_strictly_contains, retained_namespace_for_report,
    };
    use tcl_lexer::Span;

    use tcl_diagnostics::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    /// The cell the cursor at the first occurrence of `needle` names.
    fn cell_at(source: &str, needle: &str) -> Option<String> {
        let analysis = analyse(source);
        let off =
            u32::try_from(source.find(needle).expect("needle present")).expect("offset fits u32");
        namespace_cell_at_offset(source, &analysis, off)
    }

    fn texts(source: &str, spans: &[Span]) -> Vec<String> {
        spans
            .iter()
            .map(|s| source[s.start() as usize..s.end() as usize].to_owned())
            .collect()
    }

    // TP: a namespace *name* argument resolves to the namespace, and its
    // declaring `namespace eval` blocks are the definition set.  Both blocks
    // answer — tclsh 9.0.4 / 8.6.16 agree byte-for-byte that reopening
    // `::mypkg` extends the one namespace (`info vars ::mypkg::*` lists both
    // blocks' variables).
    #[test]
    fn tp_namespace_name_argument_resolves_to_every_declaring_block() {
        crate::install_surfaces();
        let src = "namespace eval mypkg { variable a 1 }\n\
           namespace eval mypkg { variable b 2 }\n\
           namespace children ::mypkg\n";
        assert_eq!(cell_at(src, "::mypkg").as_deref(), Some("::mypkg"));
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::mypkg")),
            vec!["mypkg", "mypkg"],
        );
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::mypkg")),
            vec!["::mypkg"],
        );
    }

    // TP: the real mined shape — the name inside a `[…]` command
    // substitution (`set targets [namespace children ::tomato]`), which the
    // main walk treats as an opaque value.
    #[test]
    fn tp_namespace_name_inside_command_substitution_resolves() {
        crate::install_surfaces();
        let src = "namespace eval tomato {}\nset targets [namespace children ::tomato]\n";
        assert_eq!(cell_at(src, "::tomato").as_deref(), Some("::tomato"));
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::tomato")),
            vec!["tomato"],
        );
    }

    // TP: a **relative** name roots against the enclosing namespace, exactly
    // as Tcl does — tclsh 9.0.4 / 8.6.16: inside `namespace eval ::outer`,
    // `namespace exists inner` is 1; the same words at global scope are 0.
    #[test]
    fn tp_relative_name_roots_against_the_enclosing_namespace() {
        crate::install_surfaces();
        let src = "namespace eval ::outer {\n\
           \x20   namespace eval inner {}\n\
           \x20   namespace children inner\n\
           }\n\
           namespace children inner\n";
        let analysis = analyse(src);
        // The occurrence inside `::outer` means `::outer::inner`…
        let inside =
            u32::try_from(src.find("children inner").expect("found") + 9).expect("offset fits u32");
        assert_eq!(
            namespace_cell_at_offset(src, &analysis, inside).as_deref(),
            Some("::outer::inner"),
        );
        // …and the global one means `::inner`, a different namespace that
        // nothing here declares.
        let outside = u32::try_from(src.rfind("children inner").expect("found") + 9)
            .expect("offset fits u32");
        assert_eq!(
            namespace_cell_at_offset(src, &analysis, outside).as_deref(),
            Some("::inner"),
        );
        assert_eq!(
            namespace_declaration_spans(&analysis, "::inner"),
            [] as [tcl_lexer::Span; 0]
        );
        assert_eq!(
            texts(
                src,
                &namespace_declaration_spans(&analysis, "::outer::inner")
            ),
            vec!["inner"],
        );
    }

    // TP: every subcommand the registry marks carries the role — `exists`,
    // `delete` (variadic), `parent`, `upvar`, `inscope`.
    #[test]
    fn tp_every_marked_subcommand_records_its_namespace_word() {
        crate::install_surfaces();
        let src = "namespace exists ::a\n\
           namespace delete ::a ::b\n\
           namespace parent ::a\n\
           namespace upvar ::a v l\n\
           namespace inscope ::a {set x 1}\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::a")).len(),
            5,
            "exists / delete / parent / upvar / inscope all reference `::a`: {:?}",
            analysis.namespace_refs,
        );
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::b")),
            vec!["::b"],
        );
    }

    // FP guard: `namespace qualifiers` / `tail` take an arbitrary **string**,
    // not a namespace — `namespace tail a::b` answers `b` on both
    // interpreters whether or not `::a` exists — and `import` / `export` /
    // `forget` take glob patterns.  None of them may claim a namespace
    // reference.
    #[test]
    fn fp_string_and_pattern_arguments_are_not_namespace_references() {
        crate::install_surfaces();
        let src = "namespace eval a {}\n\
           namespace tail a::b\n\
           namespace qualifiers a::b\n\
           namespace import a::*\n\
           namespace export a\n\
           namespace forget a::*\n";
        let analysis = analyse(src);
        assert!(
            namespace_reference_spans(&analysis, "::a").is_empty(),
            "only the declaring block may be recorded: {:?}",
            analysis.namespace_refs,
        );
    }

    // FP guard: `namespace which -command ::a` / `namespace origin ::a` name
    // a **command**, and `namespace code` takes a script.  Namespaces are a
    // disjoint symbol space, so none of these is a namespace reference.
    #[test]
    fn fp_command_name_arguments_are_not_namespace_references() {
        crate::install_surfaces();
        let src = "namespace eval a {}\n\
           namespace origin ::a\n\
           namespace which -command ::a\n\
           namespace code {puts hi}\n";
        let analysis = analyse(src);
        assert!(
            namespace_reference_spans(&analysis, "::a").is_empty(),
            "command-name words are not namespace references: {:?}",
            analysis.namespace_refs,
        );
    }

    // TN: a namespace-name-shaped run of text inside a **comment** is inert —
    // Tcl runs nothing there, so it must resolve to nothing.
    #[test]
    fn tn_comment_text_is_not_a_namespace_reference() {
        crate::install_surfaces();
        let src = "namespace eval mypkg {}\n# namespace children ::mypkg here\n";
        assert_eq!(cell_at(src, "::mypkg here"), None);
        let analysis = analyse(src);
        assert_eq!(
            namespace_reference_spans(&analysis, "::mypkg"),
            [] as [tcl_lexer::Span; 0]
        );
    }

    // TN: the same inside a **braced data word** — `set d {namespace children
    // ::mypkg}` is a literal string on both interpreters, never a command.
    #[test]
    fn tn_braced_data_word_is_not_a_namespace_reference() {
        crate::install_surfaces();
        let src = "namespace eval mypkg {}\nset d {namespace children ::mypkg}\n";
        assert_eq!(cell_at(src, "::mypkg}"), None);
        let analysis = analyse(src);
        assert_eq!(
            namespace_reference_spans(&analysis, "::mypkg"),
            [] as [tcl_lexer::Span; 0]
        );
    }

    // A **computed** target is recorded only when its value is
    // constant-dominated: `set ns ::mypkg` then
    // `namespace eval $ns {}` creates `::mypkg` on every run, so the `$ns`
    // word of the *declaring* command is that namespace's declaring site.
    // A reference-position `$ns` (`namespace children $ns`) is still
    // recorded nowhere — reading a variable is not writing a name, and the
    // whole-word role scan skips dynamic words.
    #[test]
    fn tp_only_the_constant_computed_declaration_is_recorded() {
        crate::install_surfaces();
        let src = "set ns ::mypkg\nnamespace eval $ns {}\nnamespace children $ns\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::mypkg")),
            vec!["$ns"],
            "{:?}",
            analysis.namespace_refs,
        );
        assert!(
            namespace_reference_spans(&analysis, "::mypkg").is_empty(),
            "a computed *reference* still names nothing statically: {:?}",
            analysis.namespace_refs,
        );
    }

    #[test]
    fn tn_a_computed_target_with_no_constant_value_is_recorded_nowhere() {
        crate::install_surfaces();
        let src = "proc mk {ns} { namespace eval $ns {} }\n";
        let analysis = analyse(src);
        assert!(
            analysis.namespace_refs.is_empty(),
            "a parameter target names nothing statically: {:?}",
            analysis.namespace_refs,
        );
    }

    // A namespace that exists only as an **implicit parent** has no declaring
    // site of its own — `namespace eval ::p::q::r {}` really does create
    // `::p` and `::p::q` (both interpreters), but neither name is written as
    // a name of its own.  The answer is the covering prefix of the deepest
    // written name, never the whole word.
    #[test]
    fn tp_implicit_parent_answers_with_the_covering_prefix() {
        crate::install_surfaces();
        let src = "namespace eval ::p::q::r {}\nnamespace children ::p::q\n";
        let analysis = analyse(src);
        assert_eq!(cell_at(src, "::p::q\n").as_deref(), Some("::p::q"));
        assert!(
            namespace_declaration_spans(&analysis, "::p::q").is_empty(),
            "an implicit parent is not a declaration",
        );
        assert_eq!(
            texts(
                src,
                &namespace_implicit_parent_spans(src, &analysis, "::p::q")
            ),
            vec!["::p::q"],
            "the prefix, not the whole `::p::q::r` word",
        );
        assert_eq!(
            texts(src, &namespace_implicit_parent_spans(src, &analysis, "::p")),
            vec!["::p"],
        );
        // The declared namespace itself keeps its exact declaration and gains
        // no implicit site.
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::p::q::r")),
            vec!["::p::q::r"],
        );
        assert_eq!(
            namespace_implicit_parent_spans(src, &analysis, "::p::q::r"),
            [] as [tcl_lexer::Span; 0],
        );
    }

    #[test]
    fn tp_a_relatively_written_name_still_yields_the_written_prefix() {
        crate::install_surfaces();
        // Only the segments actually written can be answered with: inside
        // `::outer`, the word of `namespace eval a::b` spells `a::b`, so
        // `::outer::a` is covered by its first segment…
        let src = "namespace eval ::outer {\n    namespace eval a::b {}\n}\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(
                src,
                &namespace_implicit_parent_spans(src, &analysis, "::outer::a")
            ),
            vec!["a"],
        );
        // …while `::outer` itself is not spelled in that word at all, so it
        // gets no implicit site from it — its own block declares it anyway.
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::outer")),
            vec!["::outer"],
        );
    }

    #[test]
    fn fp_an_unrelated_namespace_gets_no_implicit_site() {
        crate::install_surfaces();
        // FP guard — prefix matching is segment-wise, so `::pq` must not be
        // read as a parent of `::p::q::r`.
        let src = "namespace eval ::p::q::r {}\n";
        let analysis = analyse(src);
        assert_eq!(
            namespace_implicit_parent_spans(src, &analysis, "::pq"),
            [] as [tcl_lexer::Span; 0]
        );
        assert_eq!(
            namespace_implicit_parent_spans(src, &analysis, "::q"),
            [] as [tcl_lexer::Span; 0]
        );
    }

    /// The row-wise form the workspace tier calls, given a
    /// *sibling* document's span and qualified name plus that document's own
    /// text.  It must answer exactly what the whole-document form does.
    #[test]
    fn tp_the_row_wise_covering_prefix_matches_the_document_form() {
        crate::install_surfaces();
        let src = "namespace eval ::p::q::r {}\n";
        let analysis = analyse(src);
        let row = analysis
            .namespace_refs
            .iter()
            .find(|r| r.declares)
            .expect("the declaring row");
        for cell in ["::p::q", "::p"] {
            assert_eq!(
                retained_namespace_for_report(&analysis, cell)
                    .and_then(|(wanted, _)| namespace_implicit_parent_span_in(src, row, &wanted))
                    .map(|s| texts(src, &[s])),
                Some(texts(
                    src,
                    &namespace_implicit_parent_spans(src, &analysis, cell)
                )),
                "row-wise and document-wide answers must agree for {cell}",
            );
        }
        // TN — an exact match is a declaration, the global namespace has no
        // implicit creator, and a segment prefix is a different namespace.
        for cell in ["::p::q::r", "::", "", "::pq"] {
            assert_eq!(
                retained_namespace_for_report(&analysis, cell)
                    .and_then(|(wanted, _)| namespace_implicit_parent_span_in(src, row, &wanted)),
                None,
                "{cell} must have no implicit site here",
            );
        }
    }

    #[test]
    fn namespace_containment_is_segment_wise() {
        crate::install_surfaces();
        assert!(namespace_strictly_contains("::p", "::p::q"));
        assert!(namespace_strictly_contains("p", "::p::q::r"));
        assert!(!namespace_strictly_contains("::p", "::pq::r"));
        assert!(!namespace_strictly_contains("::p", "::p"));
        // Every named namespace lives under the global one; the global one
        // lives under nothing.
        assert!(namespace_strictly_contains("::", "::p"));
        assert!(!namespace_strictly_contains("::p", "::"));
        assert!(!namespace_strictly_contains("::", "::"));
    }

    #[test]
    fn tn_the_global_namespace_has_no_implicit_site() {
        crate::install_surfaces();
        // TN — `::` is created by the interpreter, not by any block.
        let src = "namespace eval ::p::q {}\n";
        let analysis = analyse(src);
        assert_eq!(
            namespace_implicit_parent_spans(src, &analysis, "::"),
            [] as [tcl_lexer::Span; 0]
        );
    }

    #[test]
    fn tp_hover_labels_an_implicitly_created_namespace_differently() {
        crate::install_surfaces();
        let src = "namespace eval ::p::q::r {}\nnamespace children ::p::q\n";
        let analysis = analyse(src);
        let text = namespace_hover_text(&analysis, "::p::q").expect("hover");
        assert!(text.contains("Implicitly created by"), "{text}");
        assert!(text.contains("1 deeper `namespace eval` block"), "{text}");
        // …and a really-declared namespace keeps the stronger wording.
        let declared = namespace_hover_text(&analysis, "::p::q::r").expect("hover");
        assert!(declared.contains("Declared by"), "{declared}");
    }

    // FN guard: `namespace inscope` must **not** be treated as a declaration —
    // it requires the namespace to exist already, and the discriminator is
    // the registry's `DECLARES_NAMESPACE`, not the argument layout (which is
    // identical to `eval`'s).
    #[test]
    fn fn_inscope_is_a_reference_not_a_declaration() {
        crate::install_surfaces();
        let src = "namespace inscope ::a {set x 1}\n";
        let analysis = analyse(src);
        assert_eq!(
            namespace_declaration_spans(&analysis, "::a"),
            [] as [tcl_lexer::Span; 0]
        );
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::a")),
            vec!["::a"],
        );
    }

    // FN guard: find-references run *from* the declaration must reach the
    // references, and `include_declaration` decides whether the declaring
    // blocks come back too.
    #[test]
    fn fn_references_from_the_declaration_reach_every_use() {
        crate::install_surfaces();
        let src = "namespace eval mypkg {}\n\
           namespace children ::mypkg\n\
           namespace exists mypkg\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_all_spans(&analysis, "::mypkg", true)),
            vec!["mypkg", "::mypkg", "mypkg"],
        );
        assert_eq!(
            texts(src, &namespace_all_spans(&analysis, "::mypkg", false)),
            vec!["::mypkg", "mypkg"],
        );
    }

    // The global namespace's real name is the empty string and `::` is its
    // accepted synonym everywhere (`namespace current` prints `::` at top
    // level on both interpreters), so the two spellings must be one symbol.
    #[test]
    fn namespace_navigation_withdraws_colliding_display_receipts() {
        crate::install_surfaces();
        let source =
            "namespace eval a: {namespace eval b {}}; namespace eval a {namespace eval :b {}}";
        for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let mut analyser = tcl_diagnostics::analyser::Analyser::new();
            let analysis = analyser.analyse(source, engine);
            assert!(
                retained_namespace_for_report(&analysis, "::a:::b").is_none(),
                "{engine}"
            );
            assert!(
                namespace_declaration_spans(&analysis, "::a:::b").is_empty(),
                "{engine}"
            );
        }
    }

    #[test]
    fn constructed_colon_namespace_is_distinct_from_the_root() {
        crate::install_surfaces();
        let source = "namespace eval : {}; namespace eval :: {}";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let mut analyser = Analyser::new();
            let analysis = analyser.analyse(source, dialect);
            assert_eq!(
                texts(source, &namespace_all_spans(&analysis, ":::", true)),
                [":"],
                "{dialect}"
            );
            assert_eq!(
                texts(source, &namespace_all_spans(&analysis, "::", true)),
                ["::"],
                "{dialect}"
            );
        }
        assert!(!namespace_strictly_contains(":::", "::"));
        assert!(namespace_strictly_contains("::", ":::"));
    }

    #[test]
    fn tp_global_namespace_spellings_are_one_symbol() {
        crate::install_surfaces();
        let src = "namespace eval :: {}\nnamespace children ::\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_all_spans(&analysis, "::", true)).len(),
            2,
        );
    }

    // TP: the **empty literal** is an
    // ordinary relative namespace name, so it means `::` at global scope and
    // a namespace that cannot exist inside another one.
    //
    // Oracle — tclsh 9.0.4 and 8.6.16, byte-identical.  At global scope:
    // `namespace exists {}` -> 1; `namespace children {}` == `namespace
    // children ::`; `namespace inscope {} {namespace current}` -> `::`;
    // `namespace eval {} {…}` reopens `::` (`namespace current` inside is
    // `::`, and a `variable` it declares lands in `::`).  Inside `namespace
    // eval ::outer`: `namespace exists {}` -> 0; `namespace children {}`
    // fails `namespace "" not found in "::outer"`; `namespace eval {} {…}`
    // fails `can't create namespace "": only global namespace can have empty
    // name`.
    #[test]
    fn tp_empty_literal_is_the_global_namespace_at_global_scope() {
        crate::install_surfaces();
        let src = "namespace eval :: {}\nnamespace eval {} {}\nnamespace children {}\n";
        let analysis = analyse(src);
        assert_eq!(cell_at(src, "{} {}").as_deref(), Some("::"));
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::")),
            vec!["::", "{}"],
            "both spellings declare the global namespace",
        );
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::")),
            vec!["{}"],
        );
    }

    #[test]
    fn tn_empty_literal_inside_a_namespace_names_a_namespace_that_cannot_exist() {
        crate::install_surfaces();
        let src = "namespace eval ::outer {\n    namespace exists {}\n}\n";
        let analysis = analyse(src);
        // It is *recorded* — the word is a real namespace name — but it names
        // `::outer::`, the empty-named child, not `::outer`.
        assert_eq!(cell_at(src, "{}").as_deref(), Some("::outer::"));
        assert_eq!(
            namespace_declaration_spans(&analysis, "::outer::"),
            [] as [tcl_lexer::Span; 0]
        );
        assert!(
            namespace_reference_spans(&analysis, "::outer").is_empty(),
            "`{{}}` must not be folded into the enclosing namespace: {:?}",
            analysis.namespace_refs,
        );
    }

    // TP: a **braced** namespace name is an ordinary name, so the data-brace
    // inertness proof must not veto it.
    //
    // Oracle — both interpreters: `namespace eval {my ns} { variable v 7;
    // proc p {} {return P} }` gives `namespace exists {my ns}` -> 1,
    // `namespace children ::` listing `{::my ns}`, `set {::my ns::v}` -> 7,
    // and `{::my ns::p}` -> P.
    #[test]
    fn tp_a_braced_namespace_name_resolves() {
        crate::install_surfaces();
        let src = "namespace eval {my ns} { variable v 7 }\nnamespace children {my ns}\n";
        let analysis = analyse(src);
        assert_eq!(cell_at(src, "{my ns}").as_deref(), Some("::my ns"));
        // The recorded span is the word token's, which for a braced word
        // covers the opening brace and the content but not the closing one —
        // a pre-existing, product-wide convention shared with `proc {my p}`'s
        // own `name_span`, not a namespace-tier fact. What matters here is
        // that the name resolves at all: the data-brace inertness proof used
        // to veto it.
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::my ns")),
            vec!["{my ns"],
        );
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::my ns")),
            vec!["{my ns"],
        );
    }

    // Hover counts travel with the size of the set they describe, so the
    // in-document provider and the server's workspace tier cannot word the
    // same fact differently.
    #[test]
    fn tp_hover_says_which_set_it_counted() {
        crate::install_surfaces();
        let one = NamespaceFacts {
            declarations: 1,
            references: 2,
            implicit_declarations: 0,
            documents: 1,
        };
        let text = namespace_hover_markdown("::mypkg", one).expect("hover");
        assert!(
            text.contains("1 `namespace eval` block in this document"),
            "{text}"
        );
        let many = NamespaceFacts {
            declarations: 3,
            references: 4,
            implicit_declarations: 0,
            documents: 2,
        };
        let text = namespace_hover_markdown("::mypkg", many).expect("hover");
        assert!(
            text.contains("3 `namespace eval` blocks across 2 documents"),
            "{text}",
        );
        assert_eq!(
            namespace_hover_markdown("::mypkg", NamespaceFacts::default()),
            None,
            "nothing declares it — abstain, never fall through",
        );
    }

    #[test]
    fn tp_facts_merge_across_documents() {
        crate::install_surfaces();
        let a = analyse("namespace eval mypkg {}\nnamespace children ::mypkg\n");
        let b = analyse("namespace eval mypkg {}\n");
        let merged = namespace_facts(&a, "::mypkg").merged(namespace_facts(&b, "::mypkg"));
        assert_eq!(
            merged,
            NamespaceFacts {
                declarations: 2,
                references: 1,
                implicit_declarations: 0,
                documents: 2,
            },
        );
    }

    // Hover abstains for a namespace this document declares nowhere, so the
    // cross-document tier can answer instead of a wrong local guess.
    #[test]
    fn tn_hover_abstains_without_a_local_declaration() {
        crate::install_surfaces();
        let src = "namespace children ::elsewhere\n";
        let analysis = analyse(src);
        assert_eq!(namespace_hover_text(&analysis, "::elsewhere"), None);
    }

    #[test]
    fn tp_hover_counts_declaring_blocks_and_references() {
        crate::install_surfaces();
        let src = "namespace eval mypkg {}\n\
           namespace eval mypkg {}\n\
           namespace children ::mypkg\n";
        let analysis = analyse(src);
        let text = namespace_hover_text(&analysis, "::mypkg").expect("hover");
        assert!(text.contains("`::mypkg`"), "{text}");
        assert!(text.contains("2 `namespace eval` blocks"), "{text}");
        assert!(text.contains("1 other reference(s)"), "{text}");
    }

    // `namespace path {::a ::b}`.  The argument is a
    // *list* of namespace names inside one word, so no whole-word `ArgRole`
    // can mark it; each element is recorded at its own span by the analyser's
    // `namespace path` handler, using the shared Tcl list grammar.

    #[test]
    fn tp_each_namespace_path_element_is_its_own_reference() {
        crate::install_surfaces();
        let src = "namespace eval ::a {}\n\
           namespace eval ::b {}\n\
           namespace path {::a ::b}\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::a")),
            vec!["::a"],
        );
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::b")),
            vec!["::b"],
        );
        // …and a cursor on the second element names that namespace, so
        // go-to-definition reaches its declaring block.
        let off = u32::try_from(src.rfind("::b").expect("found")).expect("offset fits u32");
        assert_eq!(
            namespace_cell_at_offset(src, &analysis, off).as_deref(),
            Some("::b"),
        );
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::b")),
            vec!["::b"],
        );
    }

    #[test]
    fn tp_a_relative_path_element_roots_against_the_declaring_namespace() {
        crate::install_surfaces();
        // The path entry follows the ordinary relative rule, which is what
        // `command_resolution_candidates` already assumes.
        let src = "namespace eval ::outer {\n\
           \x20   namespace eval helpers {}\n\
           \x20   namespace path helpers\n\
           }\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(
                src,
                &namespace_reference_spans(&analysis, "::outer::helpers")
            ),
            vec!["helpers"],
        );
    }

    #[test]
    fn tp_a_braced_path_element_gets_the_element_span_not_the_word() {
        crate::install_surfaces();
        // A braced element (`{my ns}`) is exactly what the old
        // `split_whitespace` split could not express — it made two bogus
        // entries.  The list grammar keeps it one name.
        let src = "namespace path {{my ns} ::b}\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::my ns")),
            vec!["my ns"],
        );
    }

    #[test]
    fn fp_a_path_word_carrying_substitution_records_nothing() {
        crate::install_surfaces();
        // FP guard — the whole word substitutes, so no element has a span
        // whose text is a namespace name.  The handler's existing
        // dynamic-word gate rejects the command before the split, which is
        // the conservative answer and the one this test pins.
        let src = "namespace eval ::a {}\nnamespace path [concat $extra ::a]\n";
        let analysis = analyse(src);
        assert!(
            namespace_reference_spans(&analysis, "::a").is_empty(),
            "a computed path claims no element spans: {:?}",
            analysis.namespace_refs,
        );
    }

    #[test]
    fn tp_a_braced_path_word_that_looks_dynamic_is_still_split() {
        crate::install_surfaces();
        // TP — braces suppress substitution, so tclsh reads `$ns` here as a
        // *literal* namespace name (verified on 8.6.14).  The whole-word
        // dynamic gate consults the token kind rather than the de-braced
        // text, so the elements are recorded at their own spans.
        let src = "namespace eval ::a {}\nnamespace path {$ns ::a}\n";
        let analysis = analyse(src);
        assert!(
            !namespace_reference_spans(&analysis, "::a").is_empty(),
            "a braced path word's literal elements are recorded: {:?}",
            analysis.namespace_refs,
        );
    }

    #[test]
    fn fp_a_whole_word_dynamic_path_records_nothing_at_all() {
        crate::install_surfaces();
        let src = "namespace path $entries\n";
        let analysis = analyse(src);
        assert!(
            analysis.namespace_refs.is_empty(),
            "{:?}",
            analysis.namespace_refs,
        );
    }

    // `apply {{x} {…} ::ns}`'s third list element.  The
    // analyser already models its *semantics* (`namespace_overrides`); this
    // is its reference identity, which sits inside an
    // `ArgRole::LambdaLiteral` word no whole-word role reaches.

    #[test]
    fn tp_an_apply_lambdas_namespace_element_is_a_reference() {
        crate::install_surfaces();
        let src = "namespace eval ::ns {}\napply {{x} { return $x } ::ns} 1\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_reference_spans(&analysis, "::ns")),
            vec!["::ns"],
        );
        let off = u32::try_from(src.rfind("::ns").expect("found")).expect("offset fits u32");
        assert_eq!(
            namespace_cell_at_offset(src, &analysis, off).as_deref(),
            Some("::ns"),
        );
    }

    #[test]
    fn fp_a_two_element_lambda_records_no_namespace_reference() {
        crate::install_surfaces();
        // FP guard — the element is optional; a two-element lambda runs in
        // `::` and names nothing.
        let src = "apply {{x} { return $x }} 1\n";
        let analysis = analyse(src);
        assert!(
            analysis.namespace_refs.is_empty(),
            "{:?}",
            analysis.namespace_refs,
        );
    }

    #[test]
    fn fp_a_dynamic_lambda_namespace_element_records_nothing() {
        crate::install_surfaces();
        let src = "apply [list {x} { return $x } $ns] 1\n";
        let analysis = analyse(src);
        assert!(
            analysis.namespace_refs.is_empty(),
            "{:?}",
            analysis.namespace_refs,
        );
    }

    // A constant-dominated computed target.  `set ns
    // ::app; namespace eval $ns { … }` creates `::app` on every run, so the
    // `$ns` word is a declaring occurrence and navigation reaches it.

    #[test]
    fn tp_a_constant_computed_target_is_a_declaring_site() {
        crate::install_surfaces();
        let src = "set ns ::app\nnamespace eval $ns { proc go {} { return 1 } }\nnamespace children ::app\n";
        let analysis = analyse(src);
        assert_eq!(
            texts(src, &namespace_declaration_spans(&analysis, "::app")),
            vec!["$ns"],
        );
        // …and the reference in `namespace children ::app` reaches it.
        let off = u32::try_from(src.rfind("::app").expect("found")).expect("offset fits u32");
        assert_eq!(
            namespace_cell_at_offset(src, &analysis, off).as_deref(),
            Some("::app"),
        );
    }

    #[test]
    fn fp_a_branch_conditional_target_declares_nothing() {
        crate::install_surfaces();
        // FP guard — which namespace the block creates is a run-time
        // question, so no declaration may be claimed for either candidate.
        let src =
            "set ns ::a\nif {$c} { set ns ::b }\nnamespace eval $ns { proc go {} { return 1 } }\n";
        let analysis = analyse(src);
        assert_eq!(
            namespace_declaration_spans(&analysis, "::a"),
            [] as [tcl_lexer::Span; 0]
        );
        assert_eq!(
            namespace_declaration_spans(&analysis, "::b"),
            [] as [tcl_lexer::Span; 0]
        );
    }
}

mod original_namespace_queries {
    use std::ops::ControlFlow;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_names::namespace_symbol::{
        original_namespace_at_offset, original_namespace_declaration_spans,
        original_namespace_facts, original_namespace_hover_text, original_namespace_spans,
        select_at_offset,
    };

    #[test]
    fn original_namespace_selection_is_shared_and_terminal_for_stale_or_unknown_inputs() {
        crate::install_surfaces();
        // Implementation contract: naming.editor.original-namespace-symbol-selection
        // docs/design/analysis/name-resolution-proofs/editor-original-namespace-symbol-selection.md
        let source = r"namespace eval n\uD800 {}
namespace eval n\uD801 {}
namespace exists n\uD800";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        for reference in &mut analysis.namespace_refs {
            reference.qualified_name.clear();
            reference.original_name.clear();
        }
        let cursor = u32::try_from(source.rfind(r"n\uD800").unwrap()).unwrap();
        let ControlFlow::Break(Some(symbol)) = select_at_offset(source, &analysis, cursor) else {
            panic!("the original operand selects a byte namespace");
        };
        let spans = original_namespace_declaration_spans(source, &analysis, &symbol);
        assert_eq!(spans.len(), 1);
        assert_eq!(&source[spans[0].as_range()], r"n\uD800");
        assert_eq!(
            tcl_ide_nav::definition::definition(source, 2, 18, &analysis).len(),
            1
        );
        assert_eq!(
            tcl_ide_nav::references::references(
                source,
                tcl_catalogue::profile_for_dialect("tcl8.6"),
                2,
                18,
                &analysis,
                true
            )
            .len(),
            2
        );
        let stale = format!("# changed\n{source}");
        assert!(
            matches!(
                select_at_offset(&stale, &analysis, cursor + 10),
                ControlFlow::Break(None)
            ),
            "shifted source cannot use old occurrences or reporting names"
        );
        let unknown = "namespace exists $unresolved";
        let analysis = Analyser::new().analyse(unknown, "tcl8.6");
        let cursor = u32::try_from(unknown.find('$').unwrap()).unwrap();
        assert!(
            analysis
                .namespace_name_unknowns
                .iter()
                .any(|span| span.start() <= cursor && cursor < span.end())
        );
        assert!(matches!(
            select_at_offset(unknown, &analysis, cursor),
            ControlFlow::Continue(())
        ));
        assert_eq!(
            tcl_ide_nav::definition::definition(unknown, 0, cursor, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        let unknown = "namespace exists [unknown]";
        let analysis = Analyser::new().analyse(unknown, "tcl8.6");
        let cursor = u32::try_from(unknown.find('[').unwrap()).unwrap();
        assert!(
            analysis
                .namespace_name_unknowns
                .iter()
                .any(|span| span.start() <= cursor && cursor < span.end())
        );
        assert!(matches!(
            select_at_offset(unknown, &analysis, cursor),
            ControlFlow::Break(None)
        ));
    }

    #[test]
    fn original_namespace_definition_uses_written_implicit_parent_geometry() {
        crate::install_surfaces();
        // Implementation contract: naming.editor.original-namespace-symbol-selection
        // docs/design/analysis/name-resolution-proofs/editor-original-namespace-symbol-selection.md
        let source = r"namespace eval n\uD800::child {}
namespace exists n\uD800";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        for reference in &mut analysis.namespace_refs {
            reference.qualified_name.clear();
            reference.original_name.clear();
            reference.source_span = None;
        }
        let cursor = u32::try_from(source.rfind(r"n\uD800").unwrap()).unwrap();
        let ControlFlow::Break(Some(symbol)) = select_at_offset(source, &analysis, cursor) else {
            panic!("a genuine original parent query is selected");
        };
        let spans = original_namespace_declaration_spans(source, &analysis, &symbol);
        assert_eq!(spans.len(), 1);
        assert_eq!(&source[spans[0].as_range()], r"n\uD800");
    }

    #[test]
    fn opaque_namespace_cursor_and_hover_keep_distinct_native_units() {
        crate::install_surfaces();
        let source =
            r"namespace eval n\uD800 {}; namespace eval n\uD801 {}; namespace exists n\uD800";
        let mut analysis = Analyser::new().analyse(source, "tcl8.6");
        let first = original_namespace_at_offset(
            source,
            &analysis,
            u32::try_from(source.find(r"n\uD800").unwrap()).unwrap(),
        )
        .unwrap();
        let second = original_namespace_at_offset(
            source,
            &analysis,
            u32::try_from(source.find(r"n\uD801").unwrap()).unwrap(),
        )
        .unwrap();
        assert_ne!(first, second);
        analysis.all_procs.clear();
        analysis.all_classes.clear();
        assert_eq!(original_namespace_spans(&analysis, &first, true).len(), 2);
        assert_eq!(original_namespace_spans(&analysis, &second, true).len(), 1);
        let text = original_namespace_hover_text(&analysis, &first).unwrap();
        assert!(text.contains(r"\ud800"), "{text}");
        assert!(text.contains("1 other reference(s)"));
        assert!(
            original_namespace_at_offset(&source.replace("exists", "delete"), &analysis, 15)
                .is_none()
        );
    }

    #[test]
    fn computed_namespace_cursor_uses_readonly_value_and_exact_current_document() {
        crate::install_surfaces();
        let source = "set target ::n; namespace eval $target {}; namespace exists ::n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let cursor = u32::try_from(source.find("$target").unwrap()).unwrap();
        let symbol = original_namespace_at_offset(source, &analysis, cursor).unwrap();
        assert_eq!(original_namespace_facts(&analysis, &symbol).declarations, 1);
        assert_eq!(original_namespace_facts(&analysis, &symbol).references, 1);
        assert!(
            original_namespace_at_offset(&source.replace("::n", "::m"), &analysis, cursor)
                .is_none()
        );
    }
}
