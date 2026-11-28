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

//! The analysis entries: retained inputs and overlays, suppression directives, pre-segmented, chunked and incremental analysis.

use super::*;

/// The composite-head split asks the shared owner where the
/// `${…}` name ends, so the dispatched variable and the word suffix move
/// with the release rather than always splitting at the first `}`.
///
/// The lexer merges `${ns}::setdef` into one `Var` token whose text is
/// `ns}::setdef`; a *pure* `${x}` arrives as `x`, its closer already
/// outside the span. Both shapes fall out of `braced_var_name_end`:
/// `Closed` is the composite case, `Unterminated` the pure one.
#[test]
fn split_braced_head_follows_the_release_close_rule() {
    let mut a = Analyser::new();

    // 9.x nests, so `${a{b}c}::setdef` dispatches on `a{b}c`.
    a.profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    assert_eq!(a.split_braced_head("ns}::setdef"), ("ns", "::setdef"));
    assert_eq!(a.split_braced_head("a{b}c}::setdef"), ("a{b}c", "::setdef"));
    // A pure `${…}` token has no closer inside its text: all name.
    assert_eq!(a.split_braced_head("a{b}c"), ("a{b}c", ""));
    assert_eq!(a.split_braced_head("x"), ("x", ""));
    // A simple `$obj` / `$ns::v` head is unchanged.
    assert_eq!(a.split_braced_head("ns::v"), ("ns::v", ""));

    // 8.x ends the name at the first literal `}`.
    a.profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    assert_eq!(a.split_braced_head("ns}::setdef"), ("ns", "::setdef"));
    assert_eq!(a.split_braced_head("a{b}c}::setdef"), ("a{b", "c}::setdef"));
}

#[test]
fn retained_analysis_fixture_keeps_the_returned_source_owner_for_private_queries() {
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let source = "eval $script";
    let mut analyser = Analyser::new();
    let returned = analyser.analyse(source, "tcl");
    assert!(returned.resolved_input.is_some());
    assert!(analyser.result.resolved_input.is_none());
    analyser.analyse_and_retain_result_for_test(source, "tcl");
    let input = analyser.result.resolved_input.as_ref().unwrap();
    assert!(analyser.result.matches_original_source_image(
        &tcl_lexer::SourceImage::document(source),
        input.lexer_config()
    ));
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .pop()
    .unwrap();
    assert!(
        analyser
            .original_diagnostic_call_at(command.argv[0], command.arg_tokens())
            .is_some()
    );
}

#[test]
fn unavailable_overlay_is_retained_before_every_analysis_walk() {
    let overlay = u64::MAX;
    let source = "proc must_not_be_walked {} {set x 1}; must_not_be_walked";
    let commands = tcl_source::segment::segment_commands(source);
    let mut analyser = Analyser::new().with_pack_overlay(overlay);
    let missing = analyser
        .try_analysis_context()
        .expect_err("no registered overlay");
    assert_eq!(missing.overlay, overlay);
    let full = analyser.analyse(source, "tcl");
    let supplied = analyser.analyse_commands(source, &commands, "tcl", true);
    let (chunked, snapshots) = analyser.analyse_chunked(source, vec![commands.clone()], "tcl");
    assert!(snapshots.is_empty());
    let incremental = analyser.analyse_incremental(source, &commands, source, "tcl");
    let mut called = false;
    let per_item = analyser.analyse_per_item_with(source, "tcl", &mut |_| {
        called = true;
        unreachable!("an unavailable generation cannot dispatch a body")
    });
    assert!(!called);
    for result in vec![full, supplied, chunked, incremental, per_item].into_boxed_slice() {
        assert_eq!(result.analysis_context_unavailable.as_ref(), Some(&missing));
        assert!(result.resolved_input.is_none());
        assert!(result.all_procs.is_empty());
        assert_eq!(
            result.command_invocations,
            [] as [crate::signature_scan::types::SignatureCommandInvocation; 0]
        );
        assert_eq!(
            result.diagnostics,
            [] as [crate::analyser::types::Diagnostic; 0]
        );
        assert_eq!(
            result.global_scope.children,
            [] as [crate::analyser::types::Scope; 0]
        );
    }
}

#[test]
fn original_whole_source_recovery_keeps_file_config_and_typed_warning_fields() {
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Original recovery/diagnostic streams, without entered-source admission.
    let source = "\u{feff}set x [foo bar\nputs done\n";
    let mut prepared = Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    for supplied in [None, Some(input.clone())] {
        let mut analyser = supplied.as_ref().map_or_else(Analyser::new, |input| {
            Analyser::new().with_resolved_input(input.clone())
        });
        analyser.analyse_and_retain_result_for_test(source, "tcl9.1");
        let mut commands = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            0,
            analyser.file_lexer_config(),
        );
        assert!(analyser.apply_ghost_recovery(source, &mut commands));
        assert_eq!(
            commands
                .iter()
                .map(tcl_source::segment::SegmentedCommand::name)
                .collect::<Vec<_>>(),
            ["set", "puts"]
        );
        assert_eq!(commands[0].argv[0].span.start(), 3);
        assert_eq!(analyser.result.resolved_input.as_ref(), Some(&input));
    }
    for (source, kind, code) in [
        (
            "\u{feff}set x {abc}def\n",
            tcl_lexer::ParseIssueKind::ExtraAfterBrace,
            DiagCode::E204,
        ),
        (
            "\u{feff}set y \"abc\"def\n",
            tcl_lexer::ParseIssueKind::ExtraAfterQuote,
            DiagCode::E205,
        ),
        (
            "\u{feff}puts ${foo\n",
            tcl_lexer::ParseIssueKind::MissingVariableBrace,
            DiagCode::E206,
        ),
    ] {
        let config = input.lexer_config();
        let (_, warnings) = tcl_lexer::Lexer::with_config(source, config)
            .tokenise_all_with_warnings()
            .unwrap();
        let warning = warnings
            .iter()
            .find(|warning| warning.kind == kind)
            .unwrap();
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "display-only");
        let diagnostic = analysis
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == code)
            .unwrap();
        assert_eq!(diagnostic.message, warning.message);
        assert_eq!(diagnostic.span, Span::new(warning.offset, warning.offset));
    }
}

#[test]
fn original_prepared_input_records_the_file_boundary_and_preserves_supplied_config() {
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Original editing inputs; no runtime source or Native entry receipt.
    let source = "\u{feff}set name value";
    let mut default = Analyser::new();
    let prepared = default.prepare_analysis_input("tcl9.1").unwrap();
    assert_eq!(prepared.lexer_config(), default.file_lexer_config());
    assert_eq!(
        prepared.lexer_config().leading_bom,
        tcl_lexer::LeadingBom::Skip
    );
    assert_ne!(prepared.lexer_config(), default.lexer_config());
    let ordinary = Analyser::new().analyse(source, "tcl9.1");
    let retained = Analyser::new()
        .with_resolved_input(prepared.clone())
        .analyse(source, "presentation-only");
    assert_eq!(ordinary.resolved_input.as_ref(), Some(&prepared));
    assert_eq!(ordinary.body_lexer_config, Some(prepared.lexer_config()));
    assert!(ordinary.matches_original_source_image(
        &tcl_lexer::SourceImage::document(source),
        prepared.lexer_config(),
    ));
    assert!(retained.matches_original_source_image(
        &tcl_lexer::SourceImage::document(source),
        prepared.lexer_config(),
    ));
    assert_eq!(project_result(&ordinary), project_result(&retained));
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        prepared.lexer_config(),
    )
    .pop()
    .unwrap();
    assert_eq!(command.texts[0], "set");

    let environment = crate::environment_ingress::resolve_environment("tcl9.1");
    let config = tcl_lexer::LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Content,
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        ..tcl_lexer::LexerConfig::for_file_grammar(environment.grammar())
    };
    let supplied = super::super::super::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        environment.default_context_registry(),
        config,
    );
    let mut selected = Analyser::new().with_resolved_input(supplied.clone());
    assert_eq!(selected.prepare_analysis_input("tcl8.4").unwrap(), supplied);
    let result = selected.analyse(source, "tcl8.4");
    assert_eq!(result.resolved_input.as_ref(), Some(&supplied));
    assert_eq!(result.body_lexer_config, Some(config));
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        result.resolved_input.as_ref().unwrap().lexer_config(),
    )
    .pop()
    .unwrap();
    assert_eq!(command.texts[0], "\u{feff}set");
}

#[test]
fn new_analyser_starts_at_global_scope_with_empty_state() {
    let a = Analyser::new();
    assert_eq!(a.result.global_scope.kind, ScopeKind::Global);
    assert_eq!(a.current_scope_path, [] as [usize; 0]);
    assert_eq!(&*a.source, "");
    assert_eq!(a.disabled_diagnostics.len(), 0);
    assert_eq!(a.conditional_depth, 0);
    assert_eq!(a.body_depth, 0);
    assert_eq!(a.last_comment, "");
    assert!(a.file_path.is_none());
    assert_eq!(a.command_aliases.len(), 0);
    assert_eq!(
        a.var_command_sites,
        [] as [crate::analyser::state::VarCommandSite; 0]
    );
    assert_eq!(
        a.cmd_command_sites,
        [] as [crate::analyser::state::CmdCommandSite; 0]
    );
    assert_eq!(a.const_strings.len(), 0);
    assert_eq!(a.regex_vars.len(), 0);
    assert!(a.builtin_names.is_none());
    assert!(a.builtin_dialect.is_none());
    assert!(a.current_event.is_none());
    assert_eq!(a.ensemble_namespaces.len(), 0);
    assert_eq!(a.objdefined_vars.len(), 0);
    assert!(!a.unresolved_commands_emitted);
}

#[test]
fn with_disabled_diagnostics_threads_through() {
    let disabled: HashSet<String> = ["W210", "W211"].iter().map(|s| (*s).to_string()).collect();
    let a = Analyser::with_disabled_diagnostics(disabled.clone());
    assert_eq!(a.disabled_diagnostics, disabled);
}

#[test]
fn builtin_command_names_caches_per_dialect() {
    // First lookup populates the cache; subsequent lookups
    // with the same dialect return the same set.
    let mut a = Analyser::new();
    a.profile = tcl_dialect::DialectProfile::plain_tcl();
    // ``set`` is a core built-in across all dialects.
    assert!(a.builtin_command_names().contains("set"));
    // The set is the one `exists` oracle's registry tier — the names the
    // resolved context actually provides, not the unfiltered store name
    // set. Cache
    // invalidation: switching dialect rebuilds onto the new context.
    a.profile = tcl_dialect::DialectProfile::irules();
    assert!(
        a.builtin_command_names().contains("HTTP::header"),
        "the iRules surface is provided under f5-irules"
    );
    assert!(
        !a.builtin_command_names().contains("exec"),
        "a compiler-disabled, interpreter-absent core command does not \
             exist under the closed iRules world (R-c; pre-P1a the unfiltered \
             store set believed in it)"
    );
    assert!(
        a.builtin_command_names().contains("vwait"),
        "a §4b interpreter-present (compiler-refused) builtin still exists \
             for the oracle"
    );
}

#[test]
fn default_constructs_via_new() {
    let a = Analyser::default();
    assert_eq!(a.current_scope_path.len(), 0);
    assert_eq!(a.body_depth, 0);
}

struct IncrLcg(u64);

impl IncrLcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as u32
    }
}

#[test]
#[ignore = "seeded edit-storm oracle (350 edit/analyse pairs); the deterministic \
                incremental gates stay in CI — the *_incremental_matches_fresh* family \
                and per_item_corpus::per_item_matches_analyse_over_repo_samples; \
                run explicitly with --ignored"]
fn analyse_incremental_matches_full_under_fuzz() {
    // The acceptance gate: a random edit applied to a base document,
    // then `analyse_incremental` must produce a result observably
    // identical to a full `analyse` of the edited text — diagnostics,
    // procs, globals, and recorded command invocations all match.
    let bases = [
        "set x 1\nputs hi\nproc p {} { return 1 }\np\nset y 2\n",
        "namespace eval n {\n  variable v 1\n  proc q {} { return $v }\n}\nn::q\n",
        "if {$a} {\n  puts a\n} else {\n  puts b\n}\nset z 3\nfoo $undef\n",
        "proc add {a b} { return [expr {$a + $b}] }\nputs [add 1 2]\nset s {x y z}\n",
        "set i 0\nwhile {$i < 10} { incr i }\nputs done\n# trailing comment\n",
    ];
    let inserts = [
        "",
        "z",
        "puts Z\n",
        "set q 9\n",
        " ",
        "\n",
        "x",
        "proc r {} {}\n",
        "incr i\n",
        "1",
    ];
    let mut rng = IncrLcg(0xD1FF_ACE5_1234_9876);
    let mut checked = 0usize;
    for base in bases {
        let prev_cmds = tcl_source::segment::segment_commands(base);
        let blen = base.len();
        for _ in 0..70 {
            let mut s = (rng.next_u32() as usize) % (blen + 1);
            while !base.is_char_boundary(s) {
                s -= 1;
            }
            let mut e = s + (rng.next_u32() as usize) % (blen + 1 - s);
            while !base.is_char_boundary(e) {
                e += 1;
            }
            let ins = inserts[(rng.next_u32() as usize) % inserts.len()];
            let new = format!("{}{}{}", &base[..s], ins, &base[e..]);

            let mut af = Analyser::new();
            let full = af.analyse(&new, "tcl8.6");
            let mut ai = Analyser::new();
            let inc = ai.analyse_incremental(base, &prev_cmds, &new, "tcl8.6");
            assert_eq!(
                project_result(&inc),
                project_result(&full),
                "incremental != full for base {base:?} edit [{s},{e}) ins {ins:?} -> {new:?}",
            );
            checked += 1;
        }
    }
    assert!(checked > 300, "fuzz corpus too small: {checked}");
}
