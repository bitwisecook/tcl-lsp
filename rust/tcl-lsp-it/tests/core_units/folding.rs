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
use tcl_ide_symbols::folding::{
    FoldKind, FoldingRange, folding_ranges_with_analysis, normalise_overlaps,
};
use tcl_lexer::LexerConfig;
use tcl_registry::CommandRegistry;

#[path = "fixtures/folding.rs"]
mod folding_fixture;
use folding_fixture::folding_ranges;

mod tests {
    use std::collections::HashSet;
    use tcl_dialect::model::SurfaceLayer;
    use tcl_registry::ArgRole;

    use super::*;

    /// Build a fresh registry for a test.
    ///
    /// Tests build a per-test registry rather than caching one
    /// statically — `CommandRegistry::build_default()` is cheap
    /// (~118 specs of `&'static` data) and avoids a static
    /// `OnceLock` in this crate.
    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    /// Convenience wrapper for the original two-argument test
    /// signature; threads a fresh registry through the new API.
    fn folding_ranges_default(
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Vec<FoldingRange> {
        folding_ranges(source, dialect, registry().facts())
    }

    fn folding_ranges_expect(source: &str) -> Vec<FoldingRange> {
        let mut registry = registry();
        registry.load_surface(SurfaceLayer::Package("expect"));
        folding_ranges(
            source,
            tcl_registry::model::ingress::resolve_environment("expect").analyser_profile(),
            registry.facts(),
        )
    }

    fn fold_lines(ranges: &[FoldingRange], kind: FoldKind) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = ranges
            .iter()
            .filter(|r| r.kind == kind)
            .map(|r| (r.start_line, r.end_line))
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn original_folding_uses_retained_full_config_and_body_records() {
        crate::install_surfaces();
        // Implementation contract: naming.source.original-editor-body-structure
        // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
        let source = "proc p {} {\n puts first\n puts second\n}\n";
        let mut analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
        analysis.all_procs.clear();
        analysis.global_scope.procs.clear();
        analysis.global_scope.children.clear();
        assert!(
            folding_ranges_with_analysis(source, &analysis)
                .iter()
                .any(|fold| fold.start_line == 0 && fold.end_line == 2)
        );
        assert_eq!(
            folding_ranges_with_analysis(&source.replace("first", "other"), &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
        let config = analysis.body_lexer_config.as_mut().unwrap();
        config.strict_quoting = !config.strict_quoting;
        assert_eq!(
            folding_ranges_with_analysis(source, &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    #[test]
    fn a_declaration_documents_blocks_fold_at_every_depth() {
        crate::install_surfaces();
        let source = "speclib mylib 1 {\n    command mylib::x {\n        arity 1\n        hover {\n            summary {Do a thing.}\n        }\n    }\n}\n";
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "spectcl");
        let starts: Vec<u32> = fold_lines(
            &folding_ranges_with_analysis(source, &analysis),
            FoldKind::Region,
        )
        .into_iter()
        .map(|(start, _)| start)
        .collect();
        assert_eq!(starts, [0, 1, 3]);
    }

    #[test]
    fn logical_folding_uses_original_bodies_after_reporting_scope_clear() {
        crate::install_surfaces();
        let source = concat!(
            "namespace eval N {\n",
            " proc p {} {\n",
            "  puts first\n",
            "  puts second\n",
            " }\n",
            "}\n",
        );
        let mut analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_lexical_declaration_advice());
        let expected = vec![(0, 4), (1, 3)];
        assert_eq!(
            fold_lines(
                &folding_ranges_with_analysis(source, &analysis),
                FoldKind::Region
            ),
            expected
        );
        analysis.all_procs.clear();
        analysis.global_scope.procs.clear();
        analysis.global_scope.children.clear();
        assert_eq!(
            fold_lines(
                &folding_ranges_with_analysis(source, &analysis),
                FoldKind::Region
            ),
            expected
        );
        assert_eq!(
            folding_ranges_with_analysis(&source.replace("first", "other"), &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
        let mut foreign_config = analysis.clone();
        foreign_config
            .body_lexer_config
            .as_mut()
            .unwrap()
            .strict_quoting ^= true;
        assert_eq!(
            folding_ranges_with_analysis(source, &foreign_config),
            [] as [crate::folding::FoldingRange; 0]
        );
        analysis.resolved_input = None;
        assert_eq!(
            folding_ranges_with_analysis(source, &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    #[test]
    fn logical_folding_does_not_promote_reporting_scope_spans_into_body_roles() {
        use tcl_diagnostics::analyser::Scope;
        use tcl_model::scope::ScopeKind;
        crate::install_surfaces();
        let source = "set data {\n inert first\n inert second\n}\n";
        let mut analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_lexical_declaration_advice());
        assert_eq!(
            folding_ranges_with_analysis(source, &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
        let mut invented = Scope::new(ScopeKind::Namespace, "presentation-only");
        invented.body_span = Some(tcl_lexer::Span::new(
            u32::try_from(source.find('{').unwrap() + 1).unwrap(),
            u32::try_from(source.rfind('}').unwrap()).unwrap(),
        ));
        analysis.global_scope.children.push(invented);
        assert_eq!(
            folding_ranges_with_analysis(source, &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    fn logical_analysis_with_availability(source: &str, environment: &str) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let store =
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
        let selected = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        let context = std::sync::Arc::new(
            selected.with_command_store(store.commands().snapshot().shared_registry()),
        );
        tcl_diagnostics::analyser::Analyser::new()
            .with_resolved_input(tcl_model::input::ResolvedAnalysisInput::new(
                profile,
                profile,
                context,
                LexerConfig::for_profile(Some(profile)),
            ))
            .analyse(source, "presentation-only")
    }

    #[test]
    fn original_folding_keeps_actual_availability_without_native_body_entry() {
        crate::install_surfaces();
        // Implementation contract: naming.source.original-editor-body-structure
        // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
        let source = "lmap x {a} {\n puts first\n puts second\n}\n";
        let current = logical_analysis_with_availability(source, "tcl8.6");
        assert!(current.allows_lexical_declaration_advice());
        assert!(
            folding_ranges_with_analysis(source, &current)
                .iter()
                .any(|fold| fold.start_line == 0 && fold.end_line == 2)
        );
        let older = logical_analysis_with_availability(source, "tcl8.4");
        assert_eq!(
            folding_ranges_with_analysis(source, &older),
            [] as [crate::folding::FoldingRange; 0]
        );
        let mut missing = current.clone();
        missing.resolved_input = None;
        assert_eq!(
            folding_ranges_with_analysis(source, &missing),
            [] as [crate::folding::FoldingRange; 0]
        );
        let mut changed = current;
        changed.resolved_input = older.resolved_input;
        assert_eq!(
            folding_ranges_with_analysis(source, &changed),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    #[test]
    fn original_folding_keeps_captured_body_ordinals_and_source_replacements() {
        crate::install_surfaces();
        // Implementation contract: naming.source.original-editor-body-structure
        // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
        let source = "interp alias {} selected {} if 1\nselected {\n puts first\n puts second\n}\n";
        let analysis = logical_analysis_with_availability(source, "tcl8.6");
        assert!(
            folding_ranges_with_analysis(source, &analysis)
                .iter()
                .any(|fold| fold.start_line == 1 && fold.end_line == 3)
        );
        let replaced = "proc if args {}\ninterp alias {} selected {} if 1\nselected {\n puts first\n puts second\n}\n";
        let unavailable = logical_analysis_with_availability(replaced, "tcl8.6");
        assert!(
            !folding_ranges_with_analysis(replaced, &unavailable)
                .iter()
                .any(|fold| fold.start_line == 2)
        );
        assert_eq!(
            folding_ranges_with_analysis(&source.replace("first", "other"), &analysis),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    #[test]
    fn fold_kind_wire_form() {
        crate::install_surfaces();
        assert_eq!(FoldKind::Region.as_str(), "region");
        assert_eq!(FoldKind::Comment.as_str(), "comment");
    }

    #[test]
    fn empty_source_yields_no_folds() {
        crate::install_surfaces();
        assert_eq!(
            folding_ranges_default(
                "",
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
            ),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    #[test]
    fn single_line_proc_has_no_fold() {
        crate::install_surfaces();
        let ranges = folding_ranges_default(
            "proc foo {} { return 1 }\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert_eq!(fold_lines(&ranges, FoldKind::Region), [] as [(u32, u32); 0]);
    }

    // backslash line-continuation folding

    #[test]
    fn backslash_continuation_folds_first_to_last_line() {
        crate::install_surfaces();
        // `puts hello \` + `world` is one logical command spanning two
        // physical lines — fold line 0 → 1.
        let src = "puts hello \\\n     world\n";
        let ranges = folding_ranges_default(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(
            fold_lines(&ranges, FoldKind::Region).contains(&(0, 1)),
            "{ranges:?}",
        );
    }

    #[test]
    fn backslash_continuation_spans_three_lines() {
        crate::install_surfaces();
        let src = "mycmd a \\\nb \\\nc\n";
        let ranges = folding_ranges_default(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(
            fold_lines(&ranges, FoldKind::Region).contains(&(0, 2)),
            "{ranges:?}",
        );
    }

    #[test]
    fn no_continuation_fold_without_backslash() {
        crate::install_surfaces();
        // A plain two-line script has no continuation → no region fold.
        let src = "puts hello\nputs world\n";
        let ranges = folding_ranges_default(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(
            fold_lines(&ranges, FoldKind::Region).is_empty(),
            "{ranges:?}",
        );
    }

    #[test]
    fn two_separate_continued_commands_fold_independently() {
        crate::install_surfaces();
        let src = "aa x \\\ny\nbb p \\\nq\n";
        let ranges = folding_ranges_default(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let region = fold_lines(&ranges, FoldKind::Region);
        assert!(region.contains(&(0, 1)), "{region:?}");
        assert!(region.contains(&(2, 3)), "{region:?}");
    }

    #[test]
    fn proc_body_folds_to_close_brace_minus_one() {
        crate::install_surfaces();
        let source = "proc greet {name} {\n    puts \"Hello\"\n    puts \"$name\"\n}\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        assert!(!regions.is_empty(), "expected a region fold for the proc");
        assert!(
            regions.iter().any(|&(s, e)| s == 0 && e >= 2),
            "expected fold starting at line 0 with end >= 2, got {regions:?}",
        );
    }

    #[test]
    fn namespace_body_emits_fold_at_line_zero() {
        crate::install_surfaces();
        let source = "namespace eval myns {\n    proc helper {} { return }\n}\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let starts: HashSet<u32> = ranges
            .iter()
            .filter(|r| r.kind == FoldKind::Region)
            .map(|r| r.start_line)
            .collect();
        assert!(
            starts.contains(&0),
            "expected a region fold starting at line 0, got {starts:?}",
        );
    }

    #[test]
    fn comment_block_of_three_lines_folds() {
        crate::install_surfaces();
        let source = "# This is a comment block\n# that spans multiple lines\n# explaining something important\nproc foo {} { return }\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let comments = fold_lines(&ranges, FoldKind::Comment);
        assert_eq!(comments, vec![(0, 2)]);
    }

    #[test]
    fn braced_data_comment_lines_do_not_fold() {
        crate::install_surfaces();
        let src = "set help {\n# data one\n# data two\n# data three\n}\n";
        let ranges = folding_ranges(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            registry().facts(),
        );
        assert_eq!(
            fold_lines(&ranges, FoldKind::Comment),
            [] as [(u32, u32); 0]
        );
    }

    #[test]
    fn single_comment_line_does_not_fold() {
        crate::install_surfaces();
        let ranges = folding_ranges_default(
            "# Just one comment\n",
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert_eq!(
            fold_lines(&ranges, FoldKind::Comment),
            [] as [(u32, u32); 0]
        );
    }

    #[test]
    fn if_body_emits_at_least_one_region_fold() {
        crate::install_surfaces();
        let source = "if {1} {\n    puts \"yes\"\n    puts \"really\"\n}\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert_ne!(fold_lines(&ranges, FoldKind::Region), [] as [(u32, u32); 0]);
    }

    /// `switch`'s braced form is a single clause-list argument, so a generic
    /// body walk sees one block and cannot fold the individual arms — and
    /// sticky scroll, which rides the folding provider for Tcl, then pins
    /// only the `switch` header from inside a long arm.
    #[test]
    fn switch_arms_each_fold() {
        crate::install_surfaces();
        let source = concat!(
            "switch -glob $uri {\n",       // 0
            "    \"/admin*\" {\n",         // 1
            "        respond 403\n",       // 2
            "        log denied\n",        // 3
            "    }\n",                     // 4
            "    default {\n",             // 5
            "        header insert X 1\n", // 6
            "        log allowed\n",       // 7
            "    }\n",                     // 8
            "}\n",                         // 9
        );
        let regions = fold_lines(
            &folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            ),
            FoldKind::Region,
        );
        assert!(
            regions.iter().any(|&(s, _)| s == 0),
            "the outer switch block must still fold: {regions:?}",
        );
        assert!(
            regions.contains(&(1, 3)),
            "the `/admin*` arm body must fold: {regions:?}",
        );
        assert!(
            regions.contains(&(5, 7)),
            "the `default` arm body must fold: {regions:?}",
        );
        let unique: std::collections::HashSet<_> = regions.iter().copied().collect();
        assert_eq!(
            unique.len(),
            regions.len(),
            "switch folds must not duplicate: {regions:?}"
        );
    }

    #[test]
    fn expect_clause_list_folds_without_a_body_role() {
        crate::install_surfaces();
        let source = concat!(
            "expect {\n",        // 0
            "    ready {\n",     // 1
            "        puts ok\n", // 2
            "        log ok\n",  // 3
            "    }\n",           // 4
            "}\n",               // 5
        );
        let regions = fold_lines(&folding_ranges_expect(source), FoldKind::Region);
        assert!(
            regions.contains(&(0, 4)),
            "outer list must fold: {regions:?}"
        );
        assert!(
            regions.contains(&(1, 3)),
            "expect arm must fold: {regions:?}"
        );
    }

    #[test]
    fn expect_list_comment_and_separator_patterns_fold_their_arms() {
        crate::install_surfaces();
        for pattern in ["#", ";"] {
            let source = format!(
                "expect {{\n    {pattern} {{\n        puts matched\n        puts again\n    }}\n    default {{ puts other }}\n}}\n"
            );
            let regions = fold_lines(&folding_ranges_expect(&source), FoldKind::Region);
            assert!(
                regions.contains(&(1, 3)),
                "{pattern:?} is a literal list pattern, so its arm must fold: {regions:?}"
            );
        }
    }

    #[test]
    fn expect_brace_outer_shape_folds_list_and_arm() {
        crate::install_surfaces();
        let source = concat!(
            "expect -brace {\n",          // 0
            "    default {\n",            // 1
            "        return FOLDED\n",    // 2
            "        puts unreachable\n", // 3
            "    }\n",                    // 4
            "}\n",                        // 5
        );
        let regions = fold_lines(&folding_ranges_expect(source), FoldKind::Region);
        assert!(
            regions.contains(&(0, 4)),
            "-brace list must fold: {regions:?}"
        );
        assert!(
            regions.contains(&(1, 3)),
            "-brace arm must fold: {regions:?}"
        );
    }

    #[test]
    fn expect_ambiguous_brace_prefix_does_not_open_a_clause_list() {
        crate::install_surfaces();
        let source = concat!(
            "expect -b {\n",
            "    default {\n",
            "        puts no\n",
            "        puts fold\n",
            "    }\n",
            "}\n",
        );
        let regions = fold_lines(&folding_ranges_expect(source), FoldKind::Region);
        assert!(
            regions.is_empty(),
            "invalid -b must not create Expect folds: {regions:?}"
        );
    }

    #[test]
    fn expect_outer_value_options_do_not_open_a_clause_list() {
        crate::install_surfaces();
        for source in [
            "expect -timeout 5 {\n    ready {\n        puts not_an_action\n        puts still_not\n    }\n}\n",
            "expect -i spawn {\n    ready {\n        puts not_an_action\n        puts still_not\n    }\n}\n",
        ] {
            let regions = fold_lines(&folding_ranges_expect(source), FoldKind::Region);
            assert!(
                regions.is_empty(),
                "outer Expect value option leaves one action-less pattern: {regions:?}"
            );
        }
    }

    #[test]
    fn expect_inline_clause_actions_fold_from_descriptor_indices() {
        crate::install_surfaces();
        let source = concat!(
            "expect -re {a+} {\n",           // 0
            "    puts first\n",              // 1
            "    puts again\n",              // 2
            "} -timeout 1 -regexp {b+} {\n", // 3
            "    puts second\n",             // 4
            "    puts more\n",               // 5
            "} -exact omitted\n",            // 6
        );
        let regions = fold_lines(&folding_ranges_expect(source), FoldKind::Region);
        assert!(
            regions.contains(&(0, 2)),
            "abbreviated -re action: {regions:?}"
        );
        assert!(
            regions.contains(&(3, 5)),
            "canonical -regexp/value action: {regions:?}"
        );
        let unique: std::collections::HashSet<_> = regions.iter().copied().collect();
        assert_eq!(
            unique.len(),
            regions.len(),
            "no duplicate inline folds: {regions:?}"
        );
    }

    /// An arm body is a real script: blocks nested inside it fold too.  The
    /// old walk re-segmented the whole clause list as a script, read
    /// `pattern body` as one bogus command, and never descended at all.
    #[test]
    fn switch_arm_bodies_recurse_into_nested_blocks() {
        crate::install_surfaces();
        let source = concat!(
            "switch $x {\n",             // 0
            "    a {\n",                 // 1
            "        foreach y $ys {\n", // 2
            "            puts $y\n",     // 3
            "            incr n\n",      // 4
            "        }\n",               // 5
            "    }\n",                   // 6
            "}\n",                       // 7
        );
        let regions = fold_lines(
            &folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            ),
            FoldKind::Region,
        );
        assert!(
            regions.contains(&(2, 4)),
            "the `foreach` inside the arm must fold: {regions:?}",
        );
    }

    /// The inline `switch $x pat body pat body` form leaves each body as an
    /// ordinary script argument the generic role walk already reaches — the
    /// clause-list unpacking must not disturb it.
    #[test]
    fn switch_inline_pair_form_still_folds_each_body() {
        crate::install_surfaces();
        let source = concat!(
            "switch $x a {\n",  // 0
            "    puts one\n",   // 1
            "    puts two\n",   // 2
            "} b {\n",          // 3
            "    puts three\n", // 4
            "    puts four\n",  // 5
            "}\n",              // 6
        );
        let regions = fold_lines(
            &folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            ),
            FoldKind::Region,
        );
        assert!(regions.contains(&(0, 2)), "{regions:?}");
        assert!(regions.contains(&(3, 5)), "{regions:?}");
    }

    /// A `-` fall-through arm shares the *next* arm's body and has none of
    /// its own, so it contributes no fold; the arm it falls through to still
    /// does.
    #[test]
    fn switch_fallthrough_arm_contributes_no_fold() {
        crate::install_surfaces();
        let source = concat!(
            "switch $x {\n",    // 0
            "    a -\n",        // 1
            "    b {\n",        // 2
            "        puts 1\n", // 3
            "        puts 2\n", // 4
            "    }\n",          // 5
            "}\n",              // 6
        );
        let regions = fold_lines(
            &folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            ),
            FoldKind::Region,
        );
        assert!(regions.contains(&(2, 4)), "{regions:?}");
        assert!(
            !regions.iter().any(|&(s, _)| s == 1),
            "the `-` fall-through arm must not fold: {regions:?}",
        );
    }

    #[test]
    fn while_body_emits_at_least_one_region_fold() {
        crate::install_surfaces();
        let source = "while {1} {\n    puts \"loop\"\n    puts \"again\"\n}\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert_ne!(fold_lines(&ranges, FoldKind::Region), [] as [(u32, u32); 0]);
    }

    /// `apply`'s lambda-literal argument is
    /// `ArgRole::LambdaLiteral`, not `Body` — re-segmenting the whole
    /// `{argList} {body}` blob as a script would misread the parameter word
    /// as a command name and never find a nested foldable
    /// region *inside* the real body (here, the `if`). A
    /// fold must cover the whole lambda literal (line 0) and the walk must
    /// also recurse far enough to find the `if` block's own nested fold.
    #[test]
    fn apply_lambda_body_folds_and_recurses_into_nested_blocks() {
        crate::install_surfaces();
        let source = "apply {dir {\n    if {1} {\n        puts \"yes\"\n        puts \"again\"\n    }\n}} /tmp\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        assert!(
            regions.iter().any(|&(s, _)| s == 0),
            "expected a region fold for the whole lambda literal at line 0, got {regions:?}"
        );
        assert!(
            regions.iter().any(|&(s, _)| s == 1),
            "expected the `if` block nested inside the real body to fold too \
             (proves recursion reached the actual body, not a params-as-head \
             misparse), got {regions:?}"
        );
    }

    #[test]
    fn deeply_nested_bodies_fold_past_the_old_depth_cap() {
        // 40 nested `while` bodies — each on its own line — must all yield a
        // region fold, so `MAX_FOLD_DEPTH` must not drop the innermost
        // levels.
        const LEVELS: usize = 40;
        crate::install_surfaces();
        let mut source = String::new();
        for i in 0..LEVELS {
            source.push_str(&"    ".repeat(i));
            source.push_str("while {1} {\n");
        }
        source.push_str(&"    ".repeat(LEVELS));
        source.push_str("puts deep\n");
        for i in (0..LEVELS).rev() {
            source.push_str(&"    ".repeat(i));
            source.push_str("}\n");
        }
        let ranges = folding_ranges_default(
            &source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region).len();
        assert!(
            regions >= LEVELS - 1,
            "expected ~{LEVELS} nested region folds, got {regions} (depth cap too low?)",
        );
    }

    #[test]
    fn if_else_bodies_are_disjoint() {
        crate::install_surfaces();
        // `} else {` must not put body1 and body2 on the same line.
        let source = concat!(
            "if {1} {\n",
            "    puts \"yes\"\n",
            "    puts \"really\"\n",
            "} else {\n",
            "    puts \"no\"\n",
            "    puts \"nope\"\n",
            "}\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let mut bodies: Vec<(u32, u32)> = ranges
            .iter()
            .filter(|r| r.kind == FoldKind::Region && (r.start_line == 0 || r.start_line == 3))
            .map(|r| (r.start_line, r.end_line))
            .collect();
        bodies.sort_unstable();
        assert_eq!(
            bodies.len(),
            2,
            "expected two sibling folds, got {bodies:?}"
        );
        let (first, second) = (bodies[0], bodies[1]);
        assert!(
            first.1 < second.0,
            "body1 {first:?} overlaps body2 {second:?}",
        );
    }

    #[test]
    fn incomplete_body_still_folds() {
        crate::install_surfaces();
        // An unterminated proc body should still be foldable so the
        // fold doesn't flicker off mid-edit.
        let source = "proc foo {} {\n    puts hi\n    puts there\n";
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        assert!(
            !regions.is_empty(),
            "expected a fold range for an unterminated proc body",
        );
        assert!(
            regions.iter().any(|&(s, _)| s == 0),
            "expected a fold starting at line 0, got {regions:?}",
        );
    }

    #[test]
    fn elseif_chain_yields_four_disjoint_folds() {
        crate::install_surfaces();
        let source = concat!(
            "if {1} {\n",
            "    puts a\n",
            "} elseif {2} {\n",
            "    puts b\n",
            "} elseif {3} {\n",
            "    puts c\n",
            "} else {\n",
            "    puts d\n",
            "}\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        assert_eq!(
            regions.len(),
            4,
            "expected four sibling folds, got {regions:?}",
        );
        for w in regions.windows(2) {
            assert!(
                w[0].1 < w[1].0,
                "elseif siblings {a:?} and {b:?} share a line",
                a = w[0],
                b = w[1],
            );
        }
    }

    #[test]
    fn nested_if_else_keeps_siblings_disjoint() {
        crate::install_surfaces();
        // Every pair of folds is either properly nested or disjoint.
        let source = concat!(
            "proc demo {x} {\n",
            "    if {$x} {\n",
            "        if {$x > 1} {\n",
            "            puts \"big\"\n",
            "            puts \"really big\"\n",
            "        } else {\n",
            "            puts \"small\"\n",
            "            puts \"really small\"\n",
            "        }\n",
            "    } else {\n",
            "        puts \"zero\"\n",
            "        puts \"none\"\n",
            "    }\n",
            "}\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        for (i, a) in ranges.iter().enumerate() {
            for b in &ranges[i + 1..] {
                if a.start_line == b.start_line && a.end_line == b.end_line {
                    continue;
                }
                let contains = |outer: &FoldingRange, inner: &FoldingRange| {
                    outer.start_line <= inner.start_line && inner.end_line <= outer.end_line
                };
                if contains(a, b) || contains(b, a) {
                    continue;
                }
                let overlaps = a.end_line >= b.start_line && a.start_line <= b.end_line;
                assert!(!overlaps, "non-nested overlap between {a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn tcloo_method_body_inside_define_emits_a_fold() {
        crate::install_surfaces();
        // Regression: ``method``/``constructor``/``destructor`` inside
        // ``oo::define`` are context-sensitive and not in the registry,
        // so a special case handles them.
        let source = concat!(
            "oo::class create Foo {\n",
            "    method greet {name} {\n",
            "        puts \"hello $name\"\n",
            "        puts \"goodbye $name\"\n",
            "    }\n",
            "    constructor {} {\n",
            "        set count 0\n",
            "        set total 0\n",
            "    }\n",
            "}\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        // Method body (``method greet … { … }``): start line 1, body
        // spans through line 3 — the closing ``}`` sits on line 4.
        assert!(
            regions.iter().any(|&(s, e)| s == 1 && e >= 3),
            "expected method-body fold starting at line 1, got {regions:?}",
        );
        // Constructor body: start line 5, body spans through line 7.
        assert!(
            regions.iter().any(|&(s, e)| s == 5 && e >= 7),
            "expected constructor-body fold starting at line 5, got {regions:?}",
        );
    }

    #[test]
    fn tcloo_method_visibility_folding_respects_the_selected_profile() {
        crate::install_surfaces();
        let source = concat!(
            "oo::class create Foo {\n",
            "    method hidden -private {} {\n",
            "        puts hidden\n",
            "        puts again\n",
            "    }\n",
            "}\n",
        );

        let tcl86 = fold_lines(
            &folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            ),
            FoldKind::Region,
        );
        let tcl90 = fold_lines(
            &folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            ),
            FoldKind::Region,
        );

        assert!(
            !tcl86.iter().any(|&(start, _)| start == 1),
            "Tcl 8.6 must not treat a Tcl 9 visibility flag as a method-body layout: {tcl86:?}",
        );
        assert!(
            tcl90.iter().any(|&(start, end)| start == 1 && end >= 3),
            "Tcl 9 should fold the visibility-qualified method body: {tcl90:?}",
        );
    }

    // The inner-OO body-index table itself is unit-tested in
    // [`crate::oo_body`]; here we cover the folding-level behaviour it
    // drives.

    #[test]
    fn tcloo_method_body_inside_configurable_emits_a_fold() {
        crate::install_surfaces();
        // `oo::configurable` is a metaclass like `oo::class`, so a method
        // body inside its definition block must fold — the registry-driven
        // outer-command detection covers it.
        let source = concat!(
            "oo::configurable create Widget {\n",
            "    property color\n",
            "    method paint {} {\n",
            "        set x 1\n",
            "        set y 2\n",
            "    }\n",
            "}\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        // Method body (`method paint {} { … }`): starts on line 2, spans
        // through line 4 (the closing `}` sits on line 5).
        assert!(
            regions.iter().any(|&(s, e)| s == 2 && e >= 4),
            "expected method-body fold starting at line 2, got {regions:?}",
        );
    }

    /// Top-level OO body shapes are now driven by registry
    /// `arg_role_resolver` callbacks on `oo::class` / `oo::define` /
    /// `oo::objdefine` rather than by a hardcoded helper inside the
    /// folding provider. Pin the registry-side resolver so the
    /// folding walker keeps working off authoritative metadata.
    #[test]
    fn outer_oo_body_indices_resolve_via_registry() {
        crate::install_surfaces();
        let reg = registry();

        // `oo::class create Foo body` — body at index 2.
        assert_eq!(
            reg.arg_indices_for_role("oo::class", &["create", "Foo", "body"], ArgRole::Body,),
            vec![2],
        );
        assert_eq!(
            reg.arg_indices_for_role("oo::class", &["new", "body"], ArgRole::Body),
            vec![1],
        );
        assert_eq!(
            reg.arg_indices_for_role(
                "oo::class",
                &["createWithNamespace", "Foo", "::Foo::ns", "body"],
                ArgRole::Body,
            ),
            vec![3],
        );

        // `oo::define Target body` script form — body at 1 only when
        // arg 1 is not a recognised subcommand.
        assert_eq!(
            reg.arg_indices_for_role("oo::define", &["Foo", "body"], ArgRole::Body),
            vec![1],
        );
        // `oo::define Foo method ...` — body resolution falls
        // through to the subcommand shape.
        assert_eq!(
            reg.arg_indices_for_role(
                "oo::define",
                &["Foo", "method", "name", "{}", "body"],
                ArgRole::Body,
            ),
            vec![4],
        );
        assert_eq!(
            reg.arg_indices_for_role(
                "oo::define",
                &["Foo", "constructor", "{}", "body"],
                ArgRole::Body,
            ),
            vec![3],
        );
        assert_eq!(
            reg.arg_indices_for_role(
                "oo::define",
                &["Foo", "self", "method", "name", "{}", "body"],
                ArgRole::Body,
            ),
            vec![5],
        );

        // `oo::objdefine` shares the resolver with `oo::define`.
        assert_eq!(
            reg.arg_indices_for_role(
                "oo::objdefine",
                &["$obj", "method", "name", "{}", "body"],
                ArgRole::Body,
            ),
            vec![4],
        );
    }

    /// Context-sensitivity guard: a top-level user proc named
    /// `method` must NOT be treated as an OO method definition.
    /// The body walker only consults [`member_body_indices`] when an
    /// enclosing definition-body grammar is present — at top level it
    /// falls through to the registry, which has no `method` entry.
    #[test]
    fn top_level_method_is_not_an_oo_definition() {
        crate::install_surfaces();
        let source = concat!(
            "proc method {a b c} {\n",
            "    puts \"shadow attempt\"\n",
            "    puts \"second line\"\n",
            "}\n",
            // A bare invocation of the user proc — args don't
            // form a valid `method name args body` shape.
            "method 1 2 3\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let regions = fold_lines(&ranges, FoldKind::Region);
        // The proc body fold (line 0..2) is fine — that comes from
        // `proc`, not from misidentifying `method`. But there must
        // be no spurious fold attributable to `method 1 2 3`
        // (it has no braced body, so even if we erroneously
        // applied OO rules, no STR token would match — but the
        // assertion documents the intent).
        for (s, _e) in &regions {
            // `method 1 2 3` is on line 4; no fold should start
            // there.
            assert_ne!(*s, 4, "method 1 2 3 must not produce a fold");
        }
    }

    #[test]
    fn normalise_overlaps_shared_boundary_trims_earlier() {
        crate::install_surfaces();
        let input = vec![
            FoldingRange {
                start_line: 0,
                end_line: 5,
                kind: FoldKind::Region,
            },
            FoldingRange {
                start_line: 5,
                end_line: 10,
                kind: FoldKind::Region,
            },
        ];
        let normalised = normalise_overlaps(input);
        assert_eq!(normalised.len(), 2, "expected both ranges to survive");
        let mut sorted = normalised;
        sorted.sort_by_key(|r| r.start_line);
        let (a, b) = (sorted[0], sorted[1]);
        assert!(
            a.end_line < b.start_line,
            "{a:?} and {b:?} still overlap after normalisation",
        );
    }

    #[test]
    fn normalise_overlaps_dedups_after_trimming() {
        crate::install_surfaces();
        // Parent [0, 10] with child [3, 8] and a sibling [3, 12]
        // that trims to [3, 10]; another collector emitting [3, 10]
        // natively must not survive as a duplicate.
        let input = vec![
            FoldingRange {
                start_line: 0,
                end_line: 10,
                kind: FoldKind::Region,
            },
            FoldingRange {
                start_line: 3,
                end_line: 10,
                kind: FoldKind::Region,
            },
            FoldingRange {
                start_line: 3,
                end_line: 12,
                kind: FoldKind::Region,
            },
        ];
        let normalised = normalise_overlaps(input);
        let original_len = normalised.len();
        let unique: HashSet<(u32, u32, FoldKind)> = normalised
            .iter()
            .map(|r| (r.start_line, r.end_line, r.kind))
            .collect();
        assert_eq!(
            unique.len(),
            original_len,
            "duplicates remain after normalisation: {normalised:?}",
        );
    }

    #[test]
    fn normalise_overlaps_is_idempotent() {
        crate::install_surfaces();
        // Running normalisation twice should produce the same set.
        let input = vec![
            FoldingRange {
                start_line: 0,
                end_line: 5,
                kind: FoldKind::Region,
            },
            FoldingRange {
                start_line: 5,
                end_line: 10,
                kind: FoldKind::Region,
            },
            FoldingRange {
                start_line: 2,
                end_line: 4,
                kind: FoldKind::Comment,
            },
        ];
        let once = normalise_overlaps(input);
        let twice = normalise_overlaps(once.clone());
        assert_eq!(once, twice, "normalise_overlaps should be idempotent");
    }

    #[test]
    fn normalise_overlaps_empty_input() {
        crate::install_surfaces();
        // Pure smoke — empty input stays empty without panicking.
        assert_eq!(
            normalise_overlaps(Vec::new()),
            [] as [crate::folding::FoldingRange; 0]
        );
    }

    #[test]
    fn proc_fold_end_leaves_outer_close_brace_visible() {
        crate::install_surfaces();
        let source = concat!(
            "proc demo {} {\n",
            "    if {1} {\n",
            "        puts \"yes\"\n",
            "    } else {\n",
            "        puts \"no\"\n",
            "    }\n",
            "}\n",
        );
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let proc_folds: Vec<&FoldingRange> = ranges
            .iter()
            .filter(|r| r.kind == FoldKind::Region && r.start_line == 0)
            .collect();
        assert!(!proc_folds.is_empty(), "expected a proc-level fold");
        let close_idx: u32 = source
            .lines()
            .enumerate()
            .filter_map(|(i, line)| (line == "}").then_some(u32::try_from(i).unwrap()))
            .max()
            .expect("source has a `}` line");
        for fold in proc_folds {
            assert!(
                fold.end_line < close_idx,
                "proc fold end {} hides closing brace on line {close_idx}",
                fold.end_line,
            );
        }
    }

    /// A `TclOO` class whose closing `}` is the file's own last line, with no
    /// trailing newline.  This is the tightest bound the provider can hit:
    /// there is no line after the closer to absorb an off-by-one, so an
    /// `end_line` at or past `line_count` would address a line the client
    /// does not have.  VS Code discards a whole sticky-scroll candidate
    /// *and its subtree* when the range is out of bounds, so an overflow
    /// here silently removes the outline from sticky scroll.
    ///
    /// The shape (a versioned `.tm` module holding one top-level
    /// `oo::class create` with a superclass, instance variables, a
    /// constructor, and methods, closing on the final line) mirrors a real
    /// reported module; the names here are invented.
    const CLASS_AT_EOF: &str = concat!(
        "oo::class create Widget {\n",
        "    superclass WidgetBase\n",
        "    variable label\n",
        "    constructor {text} {\n",
        "        set label $text\n",
        "    }\n",
        "    method render {} {\n",
        "        puts \"widget $label\"\n",
        "    }\n",
        "}",
    );

    /// Number of lines the LSP client sees for `source` (a trailing newline
    /// opens a final, empty line).
    fn lsp_line_count(source: &str) -> u32 {
        u32::try_from(tcl_lexer::LineIndex::new_lsp(source).line_count())
            .expect("line count fits u32")
    }

    /// `source` with every `\n` rewritten to `\r\n` — the reporter is on
    /// Windows, and a trailing `\r` on the closing-brace line is exactly the
    /// kind of off-by-one that would push a fold past the last line.
    fn crlf(source: &str) -> String {
        source.replace('\n', "\r\n")
    }

    fn assert_folds_in_bounds(source: &str, label: &str) {
        let line_count = lsp_line_count(source);
        let ranges = folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(!ranges.is_empty(), "{label}: expected at least one fold");
        for r in &ranges {
            assert!(
                r.end_line < line_count,
                "{label}: fold {}..{} ends past the last line (line_count {line_count})",
                r.start_line,
                r.end_line,
            );
            assert!(
                r.start_line < r.end_line,
                "{label}: degenerate fold {}..{}",
                r.start_line,
                r.end_line,
            );
        }
    }

    #[test]
    fn tcloo_class_closing_at_eof_without_trailing_newline_stays_in_bounds() {
        crate::install_surfaces();
        assert_folds_in_bounds(CLASS_AT_EOF, "class at EOF, no trailing newline");
    }

    #[test]
    fn tcloo_class_closing_at_eof_with_trailing_newline_stays_in_bounds() {
        crate::install_surfaces();
        assert_folds_in_bounds(
            &format!("{CLASS_AT_EOF}\n"),
            "class at EOF, trailing newline",
        );
    }

    #[test]
    fn tcloo_class_closing_at_eof_with_crlf_endings_stays_in_bounds() {
        crate::install_surfaces();
        assert_folds_in_bounds(&crlf(CLASS_AT_EOF), "CRLF class at EOF, no final newline");
        assert_folds_in_bounds(
            &crlf(&format!("{CLASS_AT_EOF}\n")),
            "CRLF class at EOF, final newline",
        );
    }

    /// The remaining shapes that end flush with EOF: an unterminated body
    /// (mid-edit), a trailing comment block, a trailing backslash
    /// continuation, and CRLF / lone-CR line endings — the last two because
    /// this module indexes lines on `\n` only while the client counts `\r`
    /// as a break too.
    #[test]
    fn no_fold_ends_past_the_last_line_for_eof_shapes() {
        crate::install_surfaces();
        let cases: [(&str, &str); 8] = [
            (
                "unterminated class",
                "oo::class create C {\n  method m {} {\n    puts hi\n",
            ),
            ("unterminated proc", "proc p {} {\n    set x 1\n"),
            ("trailing comment block", "# one\n# two\n# three"),
            ("trailing continuation", "set x $a \\\n    $b \\\n"),
            ("continuation to EOF", "foo a \\\nbar b"),
            (
                "crlf proc at EOF",
                "proc p {} {\r\n    set x 1\r\n    set y 2\r\n}",
            ),
            (
                "lone-cr proc at EOF",
                "proc p {} {\r    set x 1\r    set y 2\r}",
            ),
            (
                "nested namespace at EOF",
                "namespace eval n {\n    proc a {} {\n        set x 1\n    }\n}",
            ),
        ];
        for (label, source) in cases {
            let line_count = lsp_line_count(source);
            for r in folding_ranges_default(
                source,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            ) {
                assert!(
                    r.end_line < line_count,
                    "{label}: fold {}..{} ends past the last line (line_count {line_count})",
                    r.start_line,
                    r.end_line,
                );
            }
        }
    }

    /// The sticky-scroll contract for a realistic versioned-module class.
    ///
    /// VS Code (since 1.105) rejects a sticky candidate whose 1-based
    /// `foldEnd + 1` exceeds `lineCount` — in the 0-based terms this module
    /// uses, `end_line + 2 > line_count`.  A *top-level* range that ends on
    /// the document's last content line trips that unavoidably, and that is
    /// VS Code's own bug: contorting the fold output to dodge it would break
    /// the folding UI for every other client.  What we can guarantee, and
    /// what this test pins, is that we never make it worse — no range may
    /// exceed the last line, and the nested member folds (the ones sticky
    /// scroll actually shows while scrolling through a method) must clear
    /// the filter with room to spare.
    #[test]
    fn tcloo_class_fixture_meets_the_sticky_scroll_bounds_contract() {
        crate::install_surfaces();
        let source = format!("{CLASS_AT_EOF}\n");
        let line_count = lsp_line_count(&source);
        let ranges = folding_ranges_default(
            &source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        assert!(!ranges.is_empty(), "expected folds for the class fixture");

        for r in &ranges {
            assert!(
                r.end_line < line_count,
                "fold {}..{} ends past the last line (line_count {line_count})",
                r.start_line,
                r.end_line,
            );
            assert!(r.start_line < r.end_line, "degenerate fold {r:?}");
        }

        // Every member fold (anything nested inside the class) survives
        // VS Code's `foldEnd + 1 > lineCount` rejection.
        let members: Vec<&FoldingRange> = ranges.iter().filter(|r| r.start_line > 0).collect();
        assert!(
            !members.is_empty(),
            "expected constructor/method folds inside the class",
        );
        for r in members {
            assert!(
                r.end_line + 2 <= line_count,
                "member fold {}..{} would be rejected by VS Code's sticky filter \
                 (line_count {line_count})",
                r.start_line,
                r.end_line,
            );
        }
    }

    /// Folding must resolve a command head's *effective
    /// identity*, not its written spelling.
    ///
    /// `while`'s second word is `ArgRole::Body`; nothing else in the provider
    /// folds it (the analyser's scope walk only covers `proc` / `namespace
    /// eval` bodies), so a fold starting on the call's own line is a clean
    /// witness that the body role was resolved.
    ///
    /// tclsh oracle (8.6.16 and 9.0.4, byte-identical): after `interp alias {}
    /// loop {} while` a `loop` call runs `while`; after `rename while loop` the
    /// same holds and `while` itself is gone (`info commands while` → empty);
    /// after `proc while …` the call runs the user proc.
    fn body_fold_on_call_line(source: &str) -> bool {
        folding_ranges_default(
            source,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
        .iter()
        .any(|r| r.kind == FoldKind::Region && r.start_line == 1)
    }

    const REBOUND_CALL: &str = "loop {$x} {\n    puts a\n    puts b\n}\n";
    const WRITTEN_CALL: &str = "while {$x} {\n    puts a\n    puts b\n}\n";

    #[test]
    fn folding_folds_an_aliased_body_command() {
        crate::install_surfaces();
        assert!(
            body_fold_on_call_line(&format!(
                "interp alias {{}} loop {{}} while\n{REBOUND_CALL}"
            )),
            "an alias of `while` must contribute `while`'s body fold"
        );
        // The `::`-qualified spelling of the alias classifies alike.
        assert!(
            body_fold_on_call_line(
                "interp alias {} loop {} while\n::loop {$x} {\n    puts a\n    puts b\n}\n"
            ),
            "`::loop` must fold exactly like `loop`"
        );
        // Guard: the same call with no alias folds nothing — `loop` is an
        // ordinary unknown command with no body argument.
        assert!(
            !body_fold_on_call_line(&format!("set y 1\n{REBOUND_CALL}")),
            "an unbound `loop` has no body role"
        );
    }

    #[test]
    fn folding_folds_a_renamed_body_command_and_drops_the_old_name() {
        crate::install_surfaces();
        assert!(
            body_fold_on_call_line(&format!("rename while loop\n{REBOUND_CALL}")),
            "`rename while loop` must move `while`'s body grammar to `loop`"
        );
        // … and the old spelling is gone from the rename onwards, so it must
        // abstain rather than keep folding.
        assert!(
            !body_fold_on_call_line(&format!("rename while loop\n{WRITTEN_CALL}")),
            "a renamed-away `while` must not keep the built-in's body grammar"
        );
    }

    #[test]
    fn folding_abstains_when_a_renamed_away_expect_spelling_is_written() {
        crate::install_surfaces();
        let source = concat!(
            "rename expect other\n",
            "expect {\n",
            "    default {\n",
            "        puts no\n",
            "        puts fold\n",
            "    }\n",
            "}\n",
        );
        let regions = fold_lines(&folding_ranges_expect(source), FoldKind::Region);
        assert!(
            regions.is_empty(),
            "a renamed-away Expect spelling must not inherit registry folds: {regions:?}"
        );
    }

    #[test]
    fn folding_abstains_for_a_builtin_shadowed_by_a_user_proc() {
        crate::install_surfaces();
        assert!(
            !body_fold_on_call_line(&format!(
                "proc while {{c b}} {{ return 1 }}\n{WRITTEN_CALL}"
            )),
            "a user `proc while` takes the name over; no registry body grammar applies"
        );
        // Guard: without the shadowing proc the very same call folds.
        assert!(
            body_fold_on_call_line(&format!("set y 1\n{WRITTEN_CALL}")),
            "the unshadowed built-in still folds"
        );
    }

    #[test]
    fn folding_abstains_for_a_dynamic_binding() {
        crate::install_surfaces();
        // `rename $old loop` proves nothing about either name.
        assert!(
            !body_fold_on_call_line(&format!("rename $old loop\n{REBOUND_CALL}")),
            "a dynamic rename must not give `loop` a body grammar"
        );
        assert!(
            body_fold_on_call_line(&format!("rename $old loop\n{WRITTEN_CALL}")),
            "a dynamic rename must not take `while`'s body grammar away either"
        );
    }
}
