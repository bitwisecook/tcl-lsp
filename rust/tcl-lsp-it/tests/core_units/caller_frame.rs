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

mod navigation {
    use tcl_diagnostics::analyser::Analyser;

    /// A fully qualified original array root retains its namespace naming
    /// geometry independently of an unknown index. Readonly alias templates
    /// relate the local declaration and lappend operand in the same genuine
    /// procedure body. The info-exists operand and sibling lexical read are
    /// independent original root anchors; no entered link or target element
    /// is established by this navigation result.
    #[test]
    fn a_fully_qualified_upvar_target_navigates_from_word_and_read() {
        crate::install_surfaces();
        // Implementation contract: naming.variable.original-alias-source-template
        // docs/design/analysis/name-resolution-proofs/original-alias-source-template.md
        let src = "\
proc SetFocusGrab {grab focus} {
    set index \"$grab,$focus\"
    upvar ::tk::FocusGrab($index) data
    lappend data one
}
proc RestoreFocusGrab {grab focus} {
    set index \"$grab,$focus\"
    if {[info exists ::tk::FocusGrab($index)]} {
        set data2 $::tk::FocusGrab($index)
        unset ::tk::FocusGrab($index)
    }
}
namespace eval ::tk {}
SetFocusGrab a b
RestoreFocusGrab a b
";
        let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
        for (label, needle, extra) in [
            ("upvar-othervar", "upvar ::tk::FocusGrab", 8usize),
            ("read", "$::tk::FocusGrab($index)", 3usize),
        ] {
            let off = src.find(needle).unwrap() + extra;
            let line = u32::try_from(src[..off].matches('\n').count()).unwrap();
            let line_start = src[..off].rfind('\n').map_or(0, |i| i + 1);
            let col = u32::try_from(off - line_start).unwrap();
            let hover = tcl_ide_assist::hover::hover(
                src,
                line,
                col,
                &analysis,
                Some(
                    tcl_registry::model::ingress::static_context_for("tcl9.0")
                        .commands()
                        .facts(),
                ),
            )
            .unwrap_or_else(|| panic!("{label}: expected a hover"));
            assert!(
                hover.value.contains("::tk::FocusGrab"),
                "{label}: the card must name the cell: {}",
                hover.value
            );
            let defs = tcl_ide_nav::definition::definition(src, line, col, &analysis);
            assert_eq!(defs.len(), 1, "{label}: one definition: {defs:?}");
            let refs = tcl_ide_nav::references::references(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
                line,
                col,
                &analysis,
                true,
            );
            let spans: Vec<(u32, u32)> = refs
                .iter()
                .map(|r| (r.start_line, r.start_character))
                .collect();
            assert_eq!(
                spans,
                vec![(2, 10), (2, 34), (3, 12), (7, 21), (8, 18)],
                "{label}: three genuine namespace-root anchors and two readonly local alias-name templates: {refs:?}"
            );
        }
    }

    /// The idx-58 shape: `$dataset` is created by the callee's `upvar`, and a
    /// sibling `TclOO` **method** happens to share the name.
    const SRC: &str = "\
proc gridlayoutHasDataSetObj {dts} {
    upvar 1 $dts dataset
    set dataset MY-SHARED-DATASET
}
oo::class create chart {
    constructor {} {
        gridlayoutHasDataSetObj dataset
        set _dataset $dataset
    }
    method dataset {} { return 1 }
}
";

    fn analysis() -> tcl_diagnostics::analyser::AnalysisResult {
        Analyser::new().analyse(SRC, "tcl9.0").clone()
    }

    /// Line/character of the `dataset` inside `set _dataset $dataset`.
    fn read_position() -> (u32, u32) {
        let line = SRC
            .lines()
            .position(|l| l.contains("set _dataset $dataset"))
            .expect("read line present");
        let col = SRC.lines().nth(line).unwrap().find("$dataset").unwrap() + 2;
        (u32::try_from(line).unwrap(), u32::try_from(col).unwrap())
    }

    /// Line/character of the bare `dataset` argument at the call site.
    fn call_site_position() -> (u32, u32) {
        let line = SRC
            .lines()
            .position(|l| l.contains("gridlayoutHasDataSetObj dataset"))
            .expect("call line present");
        let text = SRC.lines().nth(line).unwrap();
        let head = "gridlayoutHasDataSetObj ";
        let col = text.find(head).unwrap() + head.len() + 2;
        (u32::try_from(line).unwrap(), u32::try_from(col).unwrap())
    }

    /// TP + the idx-58 FP fix in one: hover on the caller-frame read names the
    /// variable and its creating callee — and, critically, never renders the
    /// same-named **method**'s card.
    #[test]
    fn hover_on_a_caller_frame_read_names_the_creating_call() {
        crate::install_surfaces();
        let analysis = analysis();
        let (line, character) = read_position();
        let hover = tcl_ide_assist::hover::hover(
            SRC,
            line,
            character,
            &analysis,
            Some(
                tcl_registry::model::ingress::static_context_for("tcl9.0")
                    .commands()
                    .facts(),
            ),
        )
        .expect("caller-frame hover");
        assert!(
            hover.value.contains("Caller-frame variable"),
            "expected a caller-frame card: {}",
            hover.value
        );
        assert!(
            hover.value.contains("gridlayoutHasDataSetObj"),
            "the card must name the creating callee: {}",
            hover.value
        );
        assert!(
            !hover.value.contains("method"),
            "a `$`-led read must never resolve to a same-named method: {}",
            hover.value
        );
    }

    /// Go-to-definition reaches the call-site word that creates the variable —
    /// the nearest thing the frame has to a declaration.
    #[test]
    fn definition_on_a_caller_frame_read_reaches_the_call_site_word() {
        crate::install_surfaces();
        let analysis = analysis();
        let (line, character) = read_position();
        let locs = tcl_ide_nav::definition::definition(SRC, line, character, &analysis);
        assert_eq!(locs.len(), 1, "one definition: {locs:?}");
        let (call_line, call_col) = call_site_position();
        assert_eq!(locs[0].start_line, call_line, "{locs:?}");
        assert!(
            locs[0].start_character <= call_col && locs[0].end_character >= call_col,
            "definition must cover the call-site word: {locs:?}"
        );
    }

    /// Find-All-References links both halves of the idiom.
    #[test]
    fn references_link_the_call_site_word_and_the_read() {
        crate::install_surfaces();
        let analysis = analysis();
        let (line, character) = read_position();
        let refs = tcl_ide_nav::references::references(
            SRC,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            line,
            character,
            &analysis,
            true,
        );
        assert_eq!(refs.len(), 2, "call-site word + read: {refs:?}");
        // …and from the bare call-site word too.
        let (cl, cc) = call_site_position();
        let from_call = tcl_ide_nav::references::references(
            SRC,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            cl,
            cc,
            &analysis,
            true,
        );
        assert_eq!(from_call, refs, "both anchors give one reference set");
    }

    /// **Finding 1 at provider level.** With the callee's `upvar` aimed
    /// anywhere but the caller's frame, hover / go-to-definition /
    /// find-references must all abstain — not navigate a variable this frame
    /// never gains.  (`upvar 0` aliases the callee's own frame, `#0` the
    /// global one, `2` the caller's caller; pinned identical on tclsh 9.0.4
    /// and 8.6.14.)
    #[test]
    fn a_non_caller_frame_upvar_level_draws_no_navigation() {
        crate::install_surfaces();
        for level in ["0", "\\#0", "2"] {
            let src = format!(
                "proc setdef {{d}} {{ upvar {level} $d dst; set dst 1 }}\n\
                 proc caller {{}} {{\n    setdef shared\n    puts $shared\n}}\n"
            );
            let analysis = Analyser::new().analyse(&src, "tcl9.0").clone();
            let line = u32::try_from(
                src.lines()
                    .position(|l| l.contains("puts $shared"))
                    .unwrap(),
            )
            .unwrap();
            let col = u32::try_from(
                src.lines()
                    .nth(line as usize)
                    .unwrap()
                    .find("$shared")
                    .unwrap()
                    + 2,
            )
            .unwrap();
            assert!(
                tcl_ide_assist::hover::hover(
                    &src,
                    line,
                    col,
                    &analysis,
                    Some(
                        tcl_registry::model::ingress::static_context_for("tcl9.0")
                            .commands()
                            .facts()
                    )
                )
                .is_none(),
                "`upvar {level}` must draw no caller-frame hover"
            );
            assert!(
                tcl_ide_nav::references::references(
                    &src,
                    tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
                    line,
                    col,
                    &analysis,
                    true
                )
                .is_empty(),
                "`upvar {level}` must report no references"
            );
            assert!(
                tcl_ide_nav::definition::definition(&src, line, col, &analysis).is_empty(),
                "`upvar {level}` must report no definition"
            );
        }
    }

    /// **Finding 4.** `include_declaration = false` drops the *creating* call
    /// site only.  A call whose callee upvar-**reads** through the alias
    /// (`peek x`) creates nothing — tclsh 9.0.4 / 8.6.14 both report `info
    /// exists` = 0 in the caller after `peek w` alone — so that site is an
    /// ordinary reference and must survive.
    #[test]
    fn read_only_call_sites_survive_without_declarations() {
        crate::install_surfaces();
        let src = "\
proc make {d} { upvar 1 $d dst; set dst SET }
proc peek {d} { upvar 1 $d src; return $src }
proc caller {} {
    make shared
    peek shared
    puts $shared
}
";
        let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
        let line = u32::try_from(
            src.lines()
                .position(|l| l.contains("puts $shared"))
                .unwrap(),
        )
        .unwrap();
        let col = u32::try_from(
            src.lines()
                .nth(line as usize)
                .unwrap()
                .find("$shared")
                .unwrap()
                + 2,
        )
        .unwrap();
        let with_decls = tcl_ide_nav::references::references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            line,
            col,
            &analysis,
            true,
        );
        assert_eq!(
            with_decls.len(),
            3,
            "make + peek + the read: {with_decls:?}"
        );
        let without = tcl_ide_nav::references::references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            line,
            col,
            &analysis,
            false,
        );
        assert_eq!(
            without.len(),
            2,
            "the writer `make shared` is the declaration and drops out; the \
             read-only `peek shared` is a reference and stays: {without:?}"
        );
        let make_line =
            u32::try_from(src.lines().position(|l| l.contains("make shared")).unwrap()).unwrap();
        assert!(
            !without.iter().any(|r| r.start_line == make_line),
            "the creating call site must be excluded: {without:?}"
        );
        let peek_line =
            u32::try_from(src.lines().position(|l| l.contains("peek shared")).unwrap()).unwrap();
        assert!(
            without.iter().any(|r| r.start_line == peek_line),
            "the read-only call site must be retained: {without:?}"
        );
    }

    /// The literal target at provider level: a
    /// callee that binds `upvar name name` creates `name` in this frame,
    /// with no call-site word to point at — hover / go-to-definition /
    /// find-references must answer from the call itself rather than
    /// silently miss it.
    #[test]
    fn navigation_resolves_a_literal_upvar_target_to_the_creating_call() {
        crate::install_surfaces();
        let src = "\
proc NameProcess {arguments object} {
    upvar name name
    set name W1
}
proc build {} {
    NameProcess x obj
    set out $name
}
";
        let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
        let line = u32::try_from(
            src.lines()
                .position(|l| l.contains("set out $name"))
                .unwrap(),
        )
        .unwrap();
        let col = u32::try_from(
            src.lines()
                .nth(line as usize)
                .unwrap()
                .find("$name")
                .unwrap()
                + 2,
        )
        .unwrap();
        let hover = tcl_ide_assist::hover::hover(
            src,
            line,
            col,
            &analysis,
            Some(
                tcl_registry::model::ingress::static_context_for("tcl9.0")
                    .commands()
                    .facts(),
            ),
        )
        .expect("caller-frame hover for a literal target");
        assert!(
            hover.value.contains("Caller-frame variable"),
            "expected a caller-frame card: {}",
            hover.value
        );
        assert!(
            hover.value.contains("NameProcess"),
            "the card must name the creating callee: {}",
            hover.value
        );
        let locs = tcl_ide_nav::definition::definition(src, line, col, &analysis);
        assert_eq!(locs.len(), 1, "one definition: {locs:?}");
        let call_line = u32::try_from(
            src.lines()
                .position(|l| l.contains("NameProcess x obj"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            locs[0].start_line, call_line,
            "definition must reach the creating call: {locs:?}"
        );
        let refs = tcl_ide_nav::references::references(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            line,
            col,
            &analysis,
            true,
        );
        assert!(
            refs.iter().any(|r| r.start_line == call_line),
            "the creating call is part of the reference set: {refs:?}"
        );
        assert!(
            refs.iter().any(|r| r.start_line == line),
            "the read is part of the reference set: {refs:?}"
        );
    }

    /// A bare cursor on the callee's command word keeps resolving as the
    /// **command**, never as the variable its literal `upvar` creates.
    #[test]
    fn the_call_head_word_still_navigates_as_a_command() {
        crate::install_surfaces();
        let src = "\
proc NameProcess {arguments object} {
    upvar name name
    set name W1
}
proc build {} {
    NameProcess x obj
    set out $name
}
";
        let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
        let call_line = u32::try_from(
            src.lines()
                .position(|l| l.contains("NameProcess x obj"))
                .unwrap(),
        )
        .unwrap();
        let col = u32::try_from(
            src.lines()
                .nth(call_line as usize)
                .unwrap()
                .find("NameProcess")
                .unwrap()
                + 2,
        )
        .unwrap();
        let locs = tcl_ide_nav::definition::definition(src, call_line, col, &analysis);
        assert_eq!(locs.len(), 1, "one definition: {locs:?}");
        let def_line = u32::try_from(
            src.lines()
                .position(|l| l.contains("proc NameProcess"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            locs[0].start_line, def_line,
            "the command word must reach the proc definition: {locs:?}"
        );
    }

    /// TN — a `$`-led read that nothing binds abstains rather than falling
    /// through to a same-named method (the idx-58 wrong-kind conflation).
    #[test]
    fn an_unbound_dollar_read_never_resolves_to_a_same_named_method() {
        crate::install_surfaces();
        let src = "\
oo::class create widget {
    constructor {} { puts $thing }
    method thing {} { return 1 }
}
";
        let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
        let line =
            u32::try_from(src.lines().position(|l| l.contains("puts $thing")).unwrap()).unwrap();
        let col = u32::try_from(
            src.lines()
                .nth(line as usize)
                .unwrap()
                .find("$thing")
                .unwrap()
                + 2,
        )
        .unwrap();
        assert!(
            tcl_ide_assist::hover::hover(
                src,
                line,
                col,
                &analysis,
                Some(
                    tcl_registry::model::ingress::static_context_for("tcl9.0")
                        .commands()
                        .facts()
                )
            )
            .is_none(),
            "an unbound `$`-led read must draw no hover at all"
        );
        assert!(
            tcl_ide_nav::references::references(
                src,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
                line,
                col,
                &analysis,
                true
            )
            .is_empty(),
            "an unbound `$`-led read must report no references"
        );
        assert!(
            tcl_ide_nav::definition::definition(src, line, col, &analysis).is_empty(),
            "an unbound `$`-led read must report no definition"
        );
    }
}

mod bindings {
    use tcl_diagnostics::analyser::AnalysisResult;
    use tcl_ide_assist::hover::hover;
    use tcl_ide_model::positions::LspRange;
    use tcl_ide_nav::definition::definition;
    use tcl_ide_nav::references::references;
    use tcl_lexer::{LineIndex, Span, Utf16Col};

    fn byte_spans(source: &str, index: &LineIndex, ranges: Vec<LspRange>) -> Vec<Span> {
        ranges
            .into_iter()
            .map(|range| {
                Span::new(
                    index.offset_at_utf16(
                        range.start_line,
                        Utf16Col::new(range.start_character),
                        source,
                    ),
                    index.offset_at_utf16(
                        range.end_line,
                        Utf16Col::new(range.end_character),
                        source,
                    ),
                )
            })
            .collect()
    }

    fn definition_spans(analysis: &AnalysisResult, source: &str, offset: u32) -> Vec<Span> {
        let index = LineIndex::new(source);
        let pos = index.position_at_utf16(offset, source);
        byte_spans(
            source,
            &index,
            definition(source, pos.line, pos.character.get(), analysis),
        )
    }

    fn reference_spans(
        analysis: &AnalysisResult,
        source: &str,
        offset: u32,
        include_declaration: bool,
    ) -> Vec<Span> {
        let index = LineIndex::new(source);
        let pos = index.position_at_utf16(offset, source);
        byte_spans(
            source,
            &index,
            references(
                source,
                analysis.resolved_profile().unwrap(),
                pos.line,
                pos.character.get(),
                analysis,
                include_declaration,
            ),
        )
    }

    fn caller_hover(analysis: &AnalysisResult, source: &str, offset: u32) -> String {
        let pos = LineIndex::new(source).position_at_utf16(offset, source);
        hover(
            source,
            pos.line,
            pos.character.get(),
            analysis,
            analysis.resolved_registry(),
        )
        .map_or_else(String::new, |card| card.value)
    }

    use tcl_diagnostics::analyser::Analyser;

    /// The idx-58 shape, minimised: a call-by-name helper, a `TclOO` class with
    /// an accessor **method** of the same name as the caller-frame variable,
    /// and a constructor that reads the variable it never assigns.
    ///
    /// tclsh 9.0.4 / 8.6.14 (identical) run the real thing to completion —
    /// `dataset` is a live variable created purely by the callee's `upvar`.
    const IDX58: &str = "\
proc gridlayoutHasDataSetObj {dts} {
    upvar 1 $dts dataset
    set dataset MY-SHARED-DATASET
}
oo::class create chart {
    constructor {} {
        gridlayoutHasDataSetObj dataset
        set _dataset $dataset
    }
    method dataset {} { return 1 }
}
";

    fn analyse(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl9.0").clone()
    }

    fn offset_of(source: &str, needle: &str) -> u32 {
        u32::try_from(source.find(needle).expect("needle present")).expect("offset fits u32")
    }

    #[test]
    fn original_caller_templates_keep_full_input_bom_namespace_and_source_currency() {
        crate::install_surfaces();
        // Implementation contract: naming.core.original-caller-frame-navigation
        // docs/design/analysis/name-resolution-proofs/original-caller-frame-navigation.md
        let source = "\u{feff}namespace eval N {\nproc setdef {d} {upvar 1 $d dst; set dst SET}\nproc caller {ok} {\nif {$ok} {setdef shared}\nputs $shared\n}\n}\n";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
            let context = tcl_registry::model::ingress::context_for_profile(profile);
            let mut config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
            config.leading_bom = tcl_lexer::LeadingBom::Skip;
            let input = tcl_model::input::ResolvedAnalysisInput::new(
                profile,
                profile,
                context.clone(),
                config,
            );
            let mut analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, dialect);
            // UI name and scope maps cannot replace the immutable original
            // declaration and body/frame receipts used by this projection.
            analysis.all_procs.clear();
            analysis.all_classes.clear();
            analysis.global_scope.children.clear();
            let read = offset_of(source, "$shared") + 1;
            let bindings = definition_spans(&analysis, source, read);
            assert_eq!(bindings.len(), 1, "{dialect}: {bindings:?}");
            assert!(caller_hover(&analysis, source, read).contains("::N::setdef"));
            assert_eq!(definition_spans(&analysis.clone(), source, read), bindings);
            let mut changed = analysis.clone();
            let mut body_config = config;
            body_config.leading_bom = tcl_lexer::LeadingBom::Content;
            changed.body_lexer_config = Some(body_config);
            assert_eq!(definition_spans(&changed, source, read), [] as [Span; 0]);
            assert_eq!(
                definition_spans(&analysis, &format!("{source}# changed"), read),
                [] as [Span; 0]
            );
            let equivalent_generation = std::sync::Arc::new(
                context.with_command_store(context.commands().snapshot().shared_registry()),
            );
            let mut foreign = analysis.clone();
            foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
                profile,
                profile,
                equivalent_generation,
                config,
            ));
            assert_eq!(definition_spans(&foreign, source, read), [] as [Span; 0]);
        }
    }

    #[test]
    fn original_caller_reference_geometry_does_not_cross_a_nested_frame() {
        crate::install_surfaces();
        // Implementation contract: naming.core.original-caller-frame-navigation
        // docs/design/analysis/name-resolution-proofs/original-caller-frame-navigation.md
        let source = "proc setdef {d} {upvar 1 $d dst; set dst SET}\nproc caller {ok} {\nsetdef shared\nif {$ok} {puts $shared}\nproc unrelated {} {puts $shared}\nputs $shared\n}\n";
        let analysis = analyse(source);
        let read = u32::try_from(source.rfind("$shared").unwrap() + 1).unwrap();
        let spans = reference_spans(&analysis, source, read, true);
        let expected = [
            source.find("setdef shared").unwrap() + "setdef ".len(),
            source.find("if {$ok} {puts $shared}").unwrap() + "if {$ok} {puts $".len(),
            source.rfind("$shared").unwrap() + 1,
        ]
        .map(|start| {
            Span::new(
                u32::try_from(start).unwrap(),
                u32::try_from(start + "shared".len()).unwrap(),
            )
        });
        assert_eq!(spans, expected);
    }

    #[test]
    fn call_site_argument_binds_the_caller_frame_variable() {
        crate::install_surfaces();
        let analysis = analyse(IDX58);
        let read = offset_of(IDX58, "$dataset") + 1;
        let bindings = definition_spans(&analysis, IDX58, read);
        assert_eq!(bindings.len(), 1, "one binding call site: {bindings:?}");
        assert!(caller_hover(&analysis, IDX58, read).contains("`dts` parameter"));
        assert_eq!(
            &IDX58[bindings[0].as_range()],
            "dataset",
            "the binding span must cover the call-site word"
        );
    }

    #[test]
    fn conditional_caller_template_maps_original_arguments_after_alias_prefixes() {
        crate::install_surfaces();
        let source = "proc setter {ignored target} {upvar 1 $target value; set value SET}\n\
                      interp alias {} writer {} setter prefix\n\
                      proc caller {} {writer dataset; puts $dataset}\n";
        let analysis = analyse(source);
        let read = offset_of(source, "$dataset") + 1;
        let bindings = definition_spans(&analysis, source, read);
        assert_eq!(bindings.len(), 1, "{bindings:?}");
        assert!(caller_hover(&analysis, source, read).contains("`target` parameter"));
        assert_eq!(&source[bindings[0].as_range()], "dataset");
    }

    #[test]
    fn caller_templates_decode_original_literal_arguments() {
        crate::install_surfaces();
        for word in ["{data set}", "\"data set\"", r"data\ set"] {
            let source = format!(
                "proc setter {{target}} {{upvar 1 $target value; set value SET}}\nproc caller {{}} {{setter {word}; puts ${{data set}}}}\n"
            );
            let analysis = analyse(&source);
            let bindings =
                definition_spans(&analysis, &source, offset_of(&source, "${data set}") + 2);
            assert_eq!(bindings.len(), 1, "{word}: {bindings:?}");
            assert!(
                caller_hover(&analysis, &source, offset_of(&source, "${data set}") + 2)
                    .contains("`target` parameter")
            );
        }
    }

    #[test]
    fn caller_templates_do_not_borrow_final_or_unrelated_namespace_definitions() {
        crate::install_surfaces();
        for source in [
            "namespace eval foreign {proc setter {target} {upvar 1 $target value; set value SET}}\n\
             proc caller {} {setter dataset; puts $dataset}\n",
            "proc setter {target} {upvar 1 $target value; set value SET}\n\
             rename setter saved; proc setter args {return ordinary}\n\
             proc caller {} {setter dataset; puts $dataset}\n",
        ] {
            let analysis = analyse(source);
            assert!(
                definition_spans(&analysis, source, offset_of(source, "$dataset") + 1).is_empty(),
                "{source}"
            );
        }
    }

    /// TN — a call whose callee does *not* alias the argument binds nothing,
    /// so navigation keeps abstaining instead of inventing a variable.
    #[test]
    fn a_plain_value_argument_binds_nothing() {
        crate::install_surfaces();
        let src = "proc plain {v} { return $v }\nproc caller {} { plain thing\n puts $thing }\n";
        let analysis = analyse(src);
        let read = offset_of(src, "$thing") + 1;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// TN — a substituted call-site word names a variable this analysis
    /// cannot identify, so it contributes no binding.
    #[test]
    fn a_substituted_call_site_word_binds_nothing() {
        crate::install_surfaces();
        let src = "proc setdef {d} { upvar 1 $d dst; set dst 1 }\n\
                   proc caller {n} { setdef $n\n puts $thing }\n";
        let analysis = analyse(src);
        let read = offset_of(src, "$thing") + 1;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// The search never leaves the frame: a binding call in a *different*
    /// proc creates the variable in that proc's frame, not in this one.
    #[test]
    fn a_binding_in_another_frame_is_not_visible_here() {
        crate::install_surfaces();
        let src = "proc setdef {d} { upvar 1 $d dst; set dst 1 }\n\
                   proc other {} { setdef shared }\n\
                   proc caller {} { puts $shared }\n";
        let analysis = analyse(src);
        let read = offset_of(src, "$shared") + 1;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// Both halves of the idiom are one variable: the bare call-site word and
    /// every `$name` read it feeds.
    #[test]
    fn reference_spans_cover_the_call_site_word_and_the_reads() {
        crate::install_surfaces();
        let analysis = analyse(IDX58);
        let read = offset_of(IDX58, "$dataset") + 1;
        let spans = reference_spans(&analysis, IDX58, read, true);
        assert_eq!(spans.len(), 2, "call-site word + one read: {spans:?}");
        for span in &spans {
            assert_eq!(&IDX58[span.as_range()], "dataset");
        }
        assert!(spans[0].start() < offset_of(IDX58, "$dataset"));
    }

    /// **Finding 1.** The `VarRead` / `VarWrite`
    /// trait says a parameter's value is used as a variable *name* through an
    /// `upvar`; it does not say which frame the alias lands in.  Only
    /// `upvar 1` lands in the caller's, so every other level must bind
    /// nothing here.
    ///
    /// tclsh 9.0.4 / 8.6.14, byte-identical — with `proc q {n} {upvar L $n a;
    /// set a 1}` called as `q y` from inside a proc, `info exists y` in the
    /// caller afterwards:
    ///
    /// | `L` | caller's `y` exists |
    /// |---|---|
    /// | `1` | **1** |
    /// | `0` | 0 — the alias is the *callee's own* local |
    /// | `#0` | 0 — the alias is the global `::y` |
    /// | `2` | 0 — the alias is the caller's *caller* |
    #[test]
    fn only_a_caller_frame_upvar_level_binds_here() {
        crate::install_surfaces();
        for level in ["0", "#0", "2", "$lvl", "bogus"] {
            let src = format!(
                "proc setdef {{d}} {{ upvar {level} $d dst; set dst 1 }}\n\
                 proc caller {{}} {{ setdef shared\n puts $shared }}\n"
            );
            let analysis = analyse(&src);
            let read = offset_of(&src, "$shared") + 1;
            let bindings = definition_spans(&analysis, &src, read);
            assert!(
                bindings.is_empty(),
                "`upvar {level}` does not bind the caller's frame, so navigation \
                 must abstain; got {bindings:?}"
            );
        }
        // TN — the plain `upvar 1 $n a` idiom, and its default-level
        // spelling, keep working.
        for level in ["1 ", ""] {
            let src = format!(
                "proc setdef {{d}} {{ upvar {level}$d dst; set dst 1 }}\n\
                 proc caller {{}} {{ setdef shared\n puts $shared }}\n"
            );
            let analysis = analyse(&src);
            let read = offset_of(&src, "$shared") + 1;
            let bindings = definition_spans(&analysis, &src, read);
            assert_eq!(
                bindings.len(),
                1,
                "`upvar {level}$d dst` binds the caller's frame: {bindings:?}"
            );
        }
    }

    /// `namespace upvar ns $token local` aliases a **namespace** variable, so
    /// a call site passing the token creates nothing in the calling frame
    /// either — even though the parameter carries the same `VarRead` trait.
    #[test]
    fn namespace_upvar_binds_nothing_in_the_calling_frame() {
        crate::install_surfaces();
        let src = "namespace eval ::cfg { variable shared 1 }\n\
                   proc getcfg {t} { namespace upvar ::cfg $t local; return $local }\n\
                   proc caller {} { getcfg shared\n puts $shared }\n";
        let analysis = analyse(src);
        let read = offset_of(src, "puts $shared") + 6;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// **Finding 3.** A call in a same-frame script — `if` / `while` /
    /// `catch` / `foreach` body, a `switch` clause — runs in the very frame
    /// the construct is written in, so the variable it creates belongs here.
    ///
    /// tclsh 9.0.4 / 8.6.14, identical: with `proc setdef {d} {upvar 1 $d
    /// dst; set dst SET}`, each of `if {$ok} {setdef x; return $x}`,
    /// `while … {setdef y…}`, `catch {setdef z}`, `switch a {a {setdef s}}`
    /// and `foreach i {1} {setdef f}` returns `SET` from the enclosing proc.
    #[test]
    fn a_binding_inside_a_same_frame_body_is_visible_here() {
        const SETDEF: &str = "proc setdef {d} { upvar 1 $d dst; set dst SET }\n";
        crate::install_surfaces();
        for body in [
            "if {$ok} { setdef shared }\n puts $shared",
            "while {$ok} { setdef shared }\n puts $shared",
            "catch { setdef shared }\n puts $shared",
            "foreach i {1} { setdef shared }\n puts $shared",
            "switch a { a { setdef shared } }\n puts $shared",
            "if {$ok} { if {$ok} { setdef shared } }\n puts $shared",
            "set r [expr {1}]\n if {$ok} { setdef shared }\n puts $shared",
        ] {
            let src = format!("{SETDEF}proc caller {{ok}} {{\n {body}\n}}\n");
            let analysis = analyse(&src);
            let read = offset_of(&src, "puts $shared") + 6;
            let bindings = definition_spans(&analysis, &src, read);
            assert_eq!(
                bindings.len(),
                1,
                "a same-frame nested body still binds this frame — {body:?}: {bindings:?}"
            );
            assert_eq!(&src[bindings[0].as_range()], "shared");
        }
    }

    /// TN for finding 3 — the fresh-frame boundary. A `setdef` written inside
    /// a nested `proc` body, an `apply` lambda, or a `namespace eval` body
    /// creates *that* frame's variable, never the enclosing one.
    ///
    /// tclsh 9.0.4 / 8.6.14, identical: all three report `info exists` = 0 in
    /// the enclosing proc afterwards.
    #[test]
    fn a_binding_inside_a_fresh_frame_body_does_not_leak_out() {
        const SETDEF: &str = "proc setdef {d} { upvar 1 $d dst; set dst SET }\n";
        crate::install_surfaces();
        for body in [
            "proc inner {} { setdef shared }\n inner\n puts $shared",
            "apply {{} { setdef shared }}\n puts $shared",
            "namespace eval ::zz { setdef shared }\n puts $shared",
            "uplevel 1 { setdef shared }\n puts $shared",
        ] {
            let src = format!("{SETDEF}proc caller {{}} {{\n {body}\n}}\n");
            let analysis = analyse(&src);
            let read = offset_of(&src, "puts $shared") + 6;
            let bindings = definition_spans(&analysis, &src, read);
            assert!(
                bindings.is_empty(),
                "a fresh-frame body's binding must not leak out — {body:?}: {bindings:?}"
            );
        }
    }

    /// **Finding 2.** Tcl's backslash prevents substitution, and the rule is
    /// the backslash *run's parity*, not "is the previous byte a backslash".
    ///
    /// tclsh 9.0.4 / 8.6.14, identical, with `name` upvar-set to `SET`:
    /// `"\$name"` → `$name` (no substitution), `"\\$name"` → `\SET`
    /// (**substitution**), `"\\\$name"` → `\$name`, `"\\\\$name"` → `\\SET`,
    /// `"\${name}"` → `${name}`, `"\\${name}"` → `\SET`.
    #[test]
    fn an_escaped_dollar_is_not_a_read_but_an_escaped_backslash_leaves_one() {
        crate::install_surfaces();
        // Rust `\\` is one source backslash.
        for (fragment, extra_reads) in [
            ("puts \"\\$shared\"", 0),   // \$shared   — escaped
            ("puts \"\\\\$shared\"", 1), // \\$shared  — real substitution
            ("puts \"\\${shared}\"", 0), // \${shared} — escaped, braced form
            ("puts \"\\\\${shared}\"", 1),
            ("puts \"\\\\\\$shared\"", 0), // \\\$shared — escaped
            ("puts \"\\\\\\\\$shared\"", 1),
        ] {
            let src = format!(
                "proc setdef {{d}} {{ upvar 1 $d dst; set dst 1 }}\n\
                 proc caller {{}} {{\n setdef shared\n {fragment}\n}}\n"
            );
            let analysis = analyse(&src);
            let call = offset_of(&src, "setdef shared") + 7;
            let spans = reference_spans(&analysis, &src, call, true);
            assert_eq!(
                spans.len(),
                1 + extra_reads,
                "call-site word + {extra_reads} read for {fragment:?}: {spans:?}"
            );
        }
    }

    /// The literal-target shape,
    /// proc form: the callee spells the caller-frame name in its **own**
    /// body (`upvar name name`), so no call-site word carries it.
    ///
    /// tclsh 9.0.4: `proc NameProcess {arguments object} {upvar name name;
    /// set name W1}` then `proc build {} {NameProcess x obj; return $name}`
    /// — `build` returns `W1`.
    const IDX22: &str = "\
proc NameProcess {arguments object} {
    upvar name name
    set name W1
}
proc build {} {
    NameProcess x obj
    set out $name
}
";

    #[test]
    fn a_literal_upvar_target_binds_at_the_call_head() {
        crate::install_surfaces();
        let analysis = analyse(IDX22);
        let read = offset_of(IDX22, "$name") + 1;
        let bindings = definition_spans(&analysis, IDX22, read);
        assert_eq!(bindings.len(), 1, "one binding call site: {bindings:?}");
        assert!(caller_hover(&analysis, IDX22, read).contains("names it literally"));
        assert_eq!(
            &IDX22[bindings[0].as_range()],
            "NameProcess",
            "the binding span is the call-head word"
        );
    }

    /// TN — the literal fact is level-gated exactly like the param fact:
    /// only `upvar 1` (or the omitted level) binds this frame.
    #[test]
    fn a_literal_target_at_a_non_caller_level_binds_nothing() {
        crate::install_surfaces();
        for level in ["0", "#0", "2", "$lvl"] {
            let src = format!(
                "proc np {{}} {{ upvar {level} name name; set name 1 }}\n\
                 proc build {{}} {{ np\n puts $name }}\n"
            );
            let analysis = analyse(&src);
            let read = offset_of(&src, "$name") + 1;
            let bindings = definition_spans(&analysis, &src, read);
            assert!(
                bindings.is_empty(),
                "`upvar {level}` does not bind the caller's frame: {bindings:?}"
            );
        }
    }

    // `my <method>` dispatch, through a mixin.

    /// The `SpiceGenTcl` shape: the callee is a
    /// method of a **mixin**, reached by `my NameProcess …` from a
    /// constructor that never assigns `name` itself.
    ///
    /// tclsh 9.0.4 / 8.6.16, identical: `Widget new {-base 1}` prints
    /// `name=::oo::Obj24 params=-base 1` — the mixin's `upvar name name`
    /// creates the constructor's `name`.
    const MIXIN_SRC: &str = "\
oo::class create Utility {
    method NameProcess {arguments object} {
        upvar name name
        set name $object
    }
}
oo::class create Widget {
    mixin Utility
    constructor {arguments} {
        my NameProcess $arguments [self object]
        puts \"name=$name\"
    }
}
";

    fn mixin_literal_target(analysis: &AnalysisResult, source: &str) -> (String, Span, bool) {
        use tcl_diagnostics::analyser::param_traits::{
            TraitScanEnv, infer_param_traits_with_caller_frame,
        };
        use tcl_ide_model::source_command::find_original_command_at;
        use tcl_registry::model::DocumentCommandSurface;

        let call = offset_of(source, "my NameProcess ");
        let read = offset_of(source, "$name\"") + 1;
        let command = find_original_command_at(source, call, analysis)
            .expect("original constructor dispatch");
        let template = tcl_binding::command_binding::original_declared_self_method_template(
            analysis, source, &command, read,
        )
        .expect("the constructor's original mixin method");
        let body = template.callee_body().source();
        let formals: Vec<_> = template
            .formals()
            .parameters()
            .iter()
            .map(|formal| std::str::from_utf8(&formal.name).unwrap())
            .collect();
        let env = TraitScanEnv {
            surface: DocumentCommandSurface::new(analysis.resolved_registry().unwrap(), None),
            config: analysis.body_lexer_config.unwrap(),
            identities: analysis.retained_command_realm().unwrap(),
            executed_source: Some(body),
            original_logical_body: None,
        };
        let traits =
            infer_param_traits_with_caller_frame(&formals, body.text.try_text().unwrap(), env);
        (
            template.display_name().to_owned(),
            command.argv[0].span,
            traits.caller_frame_literals["name"],
        )
    }

    #[test]
    fn a_mixin_method_reached_by_my_dispatch_binds_its_literal_target() {
        crate::install_surfaces();
        // naming.tcloo.original-declared-self-method-caller-template
        // docs/design/analysis/name-resolution-proofs/tcloo-original-declared-self-method-caller-template.md
        let analysis = analyse(MIXIN_SRC);
        let (callee, span, written) = mixin_literal_target(&analysis, MIXIN_SRC);
        assert!(callee.contains("NameProcess"), "{callee}");
        assert!(written);
        assert_eq!(&MIXIN_SRC[span.as_range()], "my");
    }

    #[test]
    fn a_mixin_method_projects_direct_alias_write_order() {
        crate::install_surfaces();
        for (method, written) in [
            ("upvar name name; upvar other name; set name $object", false),
            ("upvar name name; set name $object; upvar other name", true),
            ("upvar name name; return [set name $object]", false),
        ] {
            let source = MIXIN_SRC.replace("upvar name name\n        set name $object", method);
            let analysis = analyse(&source);
            assert_eq!(
                mixin_literal_target(&analysis, &source).2,
                written,
                "{method}"
            );
        }
    }

    /// TP control — the abstention is per-name: a name the resolved method
    /// never binds gets no binding, so the read keeps abstaining.
    #[test]
    fn a_mixin_method_binds_only_the_name_its_upvar_spells() {
        crate::install_surfaces();
        let source = MIXIN_SRC.replace("name=$name", "other=$other");
        let analysis = analyse(&source);
        let read = offset_of(&source, "$other") + 1;
        assert_eq!(definition_spans(&analysis, &source, read), [] as [Span; 0]);
    }

    /// TN — a method with no caller-frame `upvar` binds nothing, exactly
    /// like the plain-proc control.  tclsh 9.0.4: the constructor's `$name`
    /// really does raise `can't read "name"`.
    #[test]
    fn a_mixin_method_without_an_upvar_binds_nothing() {
        crate::install_surfaces();
        let src = "\
oo::class create Utility {
    method NameProcess {arguments object} { set name $object }
}
oo::class create Widget {
    mixin Utility
    constructor {arguments} { my NameProcess $arguments [self object]
        puts \"name=$name\" }
}
";
        let analysis = analyse(src);
        let read = offset_of(src, "$name\"") + 1;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// TN — `next` names no callee statically (it dispatches to whatever
    /// follows *this* implementation in the MRO), so it stays abstaining.
    ///
    /// And abstaining is the *right* answer here, not merely the safe one:
    /// tclsh 9.0.4 and 8.6.16 both raise `can't read "name": no such
    /// variable` for the source below.  `next`'s frame does not nest inside
    /// the method that issued it, so `Base::init`'s `upvar 1` reaches
    /// **past** `Derived::init` — claiming a binding here would have been a
    /// wrong answer, not just an over-eager one.
    #[test]
    fn a_next_dispatch_binds_nothing() {
        crate::install_surfaces();
        let src = "\
oo::class create Base {
    method init {} { upvar name name; set name B }
}
oo::class create Derived {
    superclass Base
    method init {} { next
        puts \"name=$name\" }
}
";
        let analysis = analyse(src);
        let read = offset_of(src, "$name\"") + 1;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// TN — a `::`-qualified target names a fixed global/namespace cell,
    /// not a caller-frame variable; the analyser's `otherVar` link owns it.
    #[test]
    fn a_qualified_literal_target_is_not_a_caller_frame_binding() {
        crate::install_surfaces();
        let src = "proc np {} { upvar 1 ::tk::FocusGrab(x) data; set data 1 }\n\
                   proc build {} { np\n puts $FocusGrab }\n";
        let analysis = analyse(src);
        let read = offset_of(src, "$FocusGrab") + 1;
        assert_eq!(definition_spans(&analysis, src, read), [] as [Span; 0]);
    }

    /// A callee that only *reads* through the literal alias references the
    /// variable without creating it (tclsh 9.0.4: `proc peekname {} {upvar
    /// name name; return [info exists name]}` creates nothing).
    #[test]
    fn a_read_only_literal_target_is_a_reference_not_a_creation() {
        crate::install_surfaces();
        let source = "proc peekname {} {upvar name name; return [string length $name]}\nproc build {} {set name N0; peekname; puts $name}";
        let analysis = analyse(source);
        let read = u32::try_from(source.rfind("$name").unwrap()).unwrap() + 1;
        let call = offset_of(source, "peekname;");
        let procedure = analysis
            .original_procedure_declarations()
            .map(tcl_binding::signature_scan::original_name::SourceDeclarationMetadata::metadata)
            .find(|procedure| procedure.qualified_name == "::peekname")
            .expect("the original callee declaration");
        assert_eq!(procedure.caller_frame_literals.get("name"), Some(&false));
        assert!(
            !definition_spans(&analysis, source, read)
                .iter()
                .any(|span| span.start() == call)
        );
    }

    /// A `$name`-shaped run inside a comment is not a read, so it must not
    /// enter the reference set.
    #[test]
    fn a_commented_read_is_not_a_reference() {
        crate::install_surfaces();
        let src = "proc setdef {d} { upvar 1 $d dst; set dst 1 }\n\
                   proc caller {} {\n setdef shared\n # mentions $shared but inertly\n }\n";
        let analysis = analyse(src);
        let call = offset_of(src, "setdef shared") + 7;
        let spans = reference_spans(&analysis, src, call, true);
        assert_eq!(spans.len(), 1, "only the call-site word: {spans:?}");
    }
}
