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
use tcl_dialect::DialectProfile;
use tcl_ide_assist::irules_context::EventHandlerFacts;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::ingress::context_for_profile;

fn event_facts(source: &str, profile: &'static DialectProfile) -> EventHandlerFacts {
    let facts = if profile.is_irules() {
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            context_for_profile(profile),
            LexerConfig::for_file_grammar(profile.grammar),
        );
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        EventHandlerFacts::from_analysis(source, &analysis)
    } else {
        None
    };
    facts.unwrap_or_else(|| EventHandlerFacts::empty(source))
}

fn find_enclosing_when_event(
    source: &str,
    line: u32,
    profile: &'static DialectProfile,
) -> Option<String> {
    event_facts(source, profile).enclosing_event(line)
}

fn scan_file_events(source: &str, profile: &'static DialectProfile) -> Vec<String> {
    event_facts(source, profile).file_events()
}

const D: &str = "f5-irules";

#[test]
fn original_event_compatibility_constructor_uses_current_source_cards() {
    super::install_surfaces();
    // naming.core.original-snippet-source-context
    // docs/design/analysis/name-resolution-proofs/original-snippet-source-context.md
    let profile = tcl_registry::model::ingress::resolve_environment(D).analyser_profile();
    let source = "when HTTP_REQUEST {pool selected}";
    let facts = event_facts(source, profile);
    assert_eq!(facts.file_events(), ["HTTP_REQUEST"]);
    assert_eq!(facts.enclosing_event(0), Some("HTTP_REQUEST".into()));
}

#[test]
fn inert_when_text_is_neither_context_nor_file_event() {
    super::install_surfaces();
    let src =
        "set payload {when CLIENT_DATA {}}\nset q \"when SERVER_DATA {}\"\nwhen HTTP_REQUEST {}";
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        ["HTTP_REQUEST"]
    );
    assert_eq!(
        find_enclosing_when_event(
            src,
            0,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        None
    );
    assert_eq!(
        find_enclosing_when_event(
            src,
            1,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        None
    );
}

#[test]
fn unknown_event_is_not_an_editor_execution_context() {
    super::install_surfaces();
    let src = "when BOGUS_EVENT {\n  pool /Common/inert\n}\nwhen HTTP_REQUEST {}";
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        ["HTTP_REQUEST"]
    );
    assert_eq!(
        find_enclosing_when_event(
            src,
            1,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        None
    );
}

#[test]
fn event_inventory_shares_exact_handler_layout_validation() {
    super::install_surfaces();
    let src = concat!(
        "when HTTP_REQUEST {} trailing\n",
        "when CLIENT_ACCEPTED pool\n",
        "when CLIENT_DATA timing on {}\n",
        "when SERVER_DATA priority 20 timing disable {}\n",
        "when HTTP_RESPONSE timing on priority 20 {}\n",
        "when CLIENT_CLOSED timing on timing off {}\n",
    );
    let mut events = scan_file_events(
        src,
        tcl_registry::model::ingress::resolve_environment(D).analyser_profile(),
    );
    events.sort();
    assert_eq!(events, ["CLIENT_DATA", "HTTP_RESPONSE", "SERVER_DATA"]);
}

#[test]
fn case_and_unavailable_apply_when_words_are_not_events() {
    super::install_surfaces();
    let src = "switch -- $x { a { when CLIENT_DATA {} } }\napply {{} { when HTTP_REQUEST {} }}";
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        [] as [std::string::String; 0]
    );
}

#[test]
fn context_inventory_ignores_unavailable_irules_mutators() {
    super::install_surfaces();
    let src = "interp alias {} event {} when\n\
               rename when event\n\
               event HTTP_REQUEST { set x 1 }\n\
               ::when CLIENT_DATA { set y 1 }\n";
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        ["CLIENT_DATA"]
    );
    assert_eq!(
        find_enclosing_when_event(
            src,
            2,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        None
    );
    assert_eq!(
        find_enclosing_when_event(
            src,
            3,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("CLIENT_DATA".to_owned())
    );
}

#[test]
fn top_level_after_close_has_no_event() {
    super::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set x 1\n}\nset top 1\n";
    // Line 3 sits past the closing brace — back at the top level.
    assert_eq!(
        find_enclosing_when_event(
            src,
            3,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        None
    );
}

#[test]
fn when_open_line_counts_as_inside_body() {
    super::install_surfaces();
    // The body Str token starts at the `{` on line 0, so a cursor on
    // the `when … {` line is already "inside".
    let src = "when HTTP_REQUEST {\n    set x 1\n}\n";
    assert_eq!(
        find_enclosing_when_event(
            src,
            0,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("HTTP_REQUEST".to_string())
    );
}

#[test]
fn cursor_inside_body_reports_event() {
    super::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set x 1\n}\n";
    assert_eq!(
        find_enclosing_when_event(
            src,
            1,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("HTTP_REQUEST".to_string())
    );
}

#[test]
fn event_name_is_uppercased() {
    super::install_surfaces();
    let src = "when http_request {\n    set x 1\n}\n";
    assert_eq!(
        find_enclosing_when_event(
            src,
            1,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("HTTP_REQUEST".to_string())
    );
}

#[test]
fn nested_when_stays_in_outer_event_context() {
    super::install_surfaces();
    // `find_enclosing` descends only into `when` bodies, so the inner
    // `when` is nested directly inside the outer one.
    let src =
        "when HTTP_REQUEST {\n    when CLIENT_DATA {\n        set y 2\n    }\n    set x 1\n}\n";
    // Line 2 sits inside the nested CLIENT_DATA body.
    assert_eq!(
        find_enclosing_when_event(
            src,
            2,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("HTTP_REQUEST".to_string())
    );
    // Line 4 is in the outer body, past the nested block's close.
    assert_eq!(
        find_enclosing_when_event(
            src,
            4,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("HTTP_REQUEST".to_string())
    );
}

#[test]
fn scan_collects_all_events_sorted_deduped() {
    super::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set x 1\n}\nwhen RULE_INIT {\n    set y 2\n}\nwhen HTTP_REQUEST {\n    set z 3\n}\n";
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        vec!["HTTP_REQUEST".to_string(), "RULE_INIT".to_string()]
    );
}

#[test]
fn scan_ignores_nested_when_words() {
    super::install_surfaces();
    let src =
        "when HTTP_REQUEST {\n    if {1} {\n        when CLIENT_DATA { log local0. x }\n    }\n}\n";
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        vec!["HTTP_REQUEST".to_string()]
    );
}

#[test]
fn rooted_nested_when_stays_in_outer_event_context() {
    super::install_surfaces();
    let src = "::when http_request {\n  if {1} {\n    :::when client_data {\n      log local0. x\n    }\n  }\n}\n";
    assert_eq!(
        find_enclosing_when_event(
            src,
            3,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        Some("HTTP_REQUEST".to_string())
    );
    assert_eq!(
        scan_file_events(
            src,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        vec!["HTTP_REQUEST".to_string()]
    );
}

#[test]
fn empty_source_is_top_level() {
    super::install_surfaces();
    assert_eq!(
        find_enclosing_when_event(
            "",
            0,
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        None
    );
    assert_eq!(
        scan_file_events(
            "",
            tcl_registry::model::ingress::resolve_environment(D).analyser_profile()
        ),
        [] as [std::string::String; 0]
    );
}

/// Top-level boundary discovery must stay bounded on pathologically deep
/// inert nested text. It is reached
/// by completion/code-actions on essentially every keystroke. The
/// assertion is that both request-local views return, not their contents.
///
/// The depth exceeds what Tcl itself runs, on purpose: tclsh 8.6.18 and
/// 9.0.4 refuse 2,000 nested `if` bodies with `too many nested
/// compilations (infinite loop?)` (their limit is 1,000 nested
/// evaluations), but a user can paste such text, and scanning it must
/// survive without overflowing the stack or panicking. Its cost scales
/// with the nested body text, which is quadratic in the depth; the
/// count-based bound is tcl-compiler's
/// `nested_if_heads_take_barrier_work_at_most_quadratic_in_depth`.
#[test]
fn deeply_nested_bodies_survive_when_scanning() {
    const DEPTH: usize = 2000;
    super::install_surfaces();
    let mut src = String::from("when HTTP_REQUEST {\n");
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("when CLIENT_DATA { log local0. deep }\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    src.push_str("}\n");

    let _ = find_enclosing_when_event(
        &src,
        1,
        tcl_registry::model::ingress::resolve_environment(D).analyser_profile(),
    );
    let _ = scan_file_events(
        &src,
        tcl_registry::model::ingress::resolve_environment(D).analyser_profile(),
    );
}

#[test]
fn one_fact_inventory_serves_context_and_file_events() {
    super::install_surfaces();
    let facts = event_facts(
        "when HTTP_REQUEST { set x 1 }",
        tcl_dialect::DialectProfile::irules(),
    );
    assert_eq!(facts.enclosing_event(0), Some("HTTP_REQUEST".to_owned()));
    assert_eq!(facts.file_events(), ["HTTP_REQUEST"]);
}

#[test]
fn canonical_irules_profile_and_aliases_build_event_facts() {
    super::install_surfaces();
    for dialect in ["f5-irules", "irules", "tcl-irule"] {
        let facts = event_facts(
            "when HTTP_REQUEST {}",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert_eq!(facts.file_events(), ["HTTP_REQUEST"], "{dialect}");
    }
    let tcl = event_facts(
        "when HTTP_REQUEST {}",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    assert_eq!(tcl.file_events(), [] as [std::string::String; 0]);
}
