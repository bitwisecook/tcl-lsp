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

/// User decision 2026-10-21T00:10Z ("realm-aware command world"): the
/// rule loader defines a rule's `proc` at load time, so a document
/// supplied without an execution entry publishes it as an original
/// procedure declaration, which editor references and rename select.
#[test]
fn rule_procedure_is_an_original_declaration_of_the_fresh_rule_load() {
    let source = "proc hit {} { return hit }\nwhen HTTP_REQUEST { call hit }\n";
    let analysis = crate::analyser::Analyser::new().analyse(source, "f5-irules");
    let names = analysis
        .original_procedure_declarations()
        .map(|declaration| declaration.name().reported_full_name())
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(
        names[0]
            .as_deref()
            .is_some_and(|name| name.ends_with("hit")),
        "{names:?}"
    );
}

#[test]
fn irule5001_quiet_for_flag_set_in_a_switch_arm_of_a_setup_event() {
    // A clause list is a pattern/body sequence, not a script: read as one
    // script its patterns become command heads and the arm assignments
    // vanish, leaving the gated `log` reported.
    let source = "when CLIENT_ACCEPTED { switch $mode { \
             loud { set debug 1 } default { set debug 0 } } }\n\
             when HTTP_REQUEST { if {$debug} { log local0. hi } }";
    let mut analyser = Analyser::new();
    let result = analyser.analyse(source, "f5-irules");
    assert!(
        result
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != DiagCode::Irule5001),
        "flags: {:?}; diagnostics: {:?}",
        analyser.irules_debug_flag_names(),
        result.diagnostics
    );
}

/// The `--` twin of the switch-arm case: `switch -- $mode {…}` has one
/// layout on every release (tclsh 8.4.20 to 9.1.0), so its arms are lowered
/// and `debug` enters the flag index by proof.
#[test]
fn irule5001_quiet_for_flag_set_in_a_terminated_switch_arm_of_a_setup_event() {
    let source = "when CLIENT_ACCEPTED { switch -- $mode { \
             loud { set debug 1 } default { set debug 0 } } }\n\
             when HTTP_REQUEST { if {$debug} { log local0. hi } }";
    let mut analyser = Analyser::new();
    let result = analyser.analyse(source, "f5-irules");
    assert!(
        result
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != DiagCode::Irule5001),
        "flags: {:?}; diagnostics: {:?}",
        analyser.irules_debug_flag_names(),
        result.diagnostics
    );
    assert!(
        !analyser.irules_debug_flags_open,
        "a laid-out switch leaves the flag index closed"
    );
}

#[test]
fn find_loop_ne_zero_handles_both_orders() {
    assert_eq!(find_loop_ne_zero("$count != 0").as_deref(), Some("count"));
    assert_eq!(find_loop_ne_zero("0 ne ${n}").as_deref(), Some("n"));
    assert_eq!(find_loop_ne_zero("$x > 0"), None);
}

#[test]
fn collect_event_bodies_extracts_priority_form() {
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let blocks = super::collect_event_bodies(
        "when HTTP_REQUEST priority 5 { body1 }",
        Some(registry),
        &crate::realm::CommandBindingRealm::default(),
    );
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].0, "HTTP_REQUEST");
    assert_eq!(blocks[0].1[0].trim(), "body1");
}

#[test]
fn collect_event_bodies_ignores_comments_and_string_literals() {
    // Neither a commented-out handler nor one quoted inside a string is a
    // command, so neither contributes an event body; a byte scan would
    // invent both.
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let source = "# when HTTP_REQUEST { log local0. $x }\n\
                      log local0. \"when LB_SELECTED { set y 1 }\"\n\
                      when CLIENT_ACCEPTED { set z 1 }\n";
    let blocks = super::collect_event_bodies(
        source,
        Some(registry),
        &crate::realm::CommandBindingRealm::default(),
    );
    let names: Vec<&str> = blocks.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(names, vec!["CLIENT_ACCEPTED"]);
}

/// TMM accepts a handler written with no separator before its body —
/// `when {HTTP_REQUEST}{ … }` — because the `}{` sequence acts as a
/// command-word separator in the iRules grammar.  The collector must
/// segment with the *document's* dialect config to see it: segmenting with
/// `LexerConfig::default()` reads the whole line as one malformed word,
/// finds no event handler, and silently drops every handler written that
/// way from IRULE4003's index.
#[test]
fn collect_event_bodies_honours_the_tmm_ghost_separator() {
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let source = "when {HTTP_REQUEST}{ set token abc }\n\
                      when {CLIENT_DATA}{ log local0. $token }\n";
    let blocks = super::collect_event_bodies(
        source,
        Some(registry),
        &crate::realm::CommandBindingRealm::default(),
    );
    let names: Vec<&str> = blocks.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(names, vec!["HTTP_REQUEST", "CLIENT_DATA"]);
}

#[test]
fn var_referenced_in_matches_both_forms() {
    assert!(var_referenced_in("x", "log local0. $x"));
    assert!(var_referenced_in("x", "log local0. ${x}"));
    assert!(!var_referenced_in("x", "log local0. $xyz"));
    assert!(!var_referenced_in("x", "no dollar here"));
}

#[test]
fn profile_info_description_or_lists_sorted_unconfirmed() {
    let profiles = profile_registry();
    // No requirement → None.
    assert_eq!(profile_info_description(&[], &[], profiles), None);
    // Confirmed by file → None.
    assert_eq!(
        profile_info_description(&["HTTP"], &["HTTP"], profiles),
        None
    );
    // Unconfirmed → sorted OR-list.
    assert_eq!(
        profile_info_description(&["HTTP", "FASTHTTP"], &[], profiles).as_deref(),
        Some("assumes profile FASTHTTP or HTTP on the virtual server")
    );
}

#[test]
fn missing_requirements_description_reports_the_unmet_stack_requirements() {
    let profiles = profile_registry();
    let events = event_registry();
    let server_req = EventRequires {
        client_side: false,
        server_side: true,
        transport: None,
        profiles: &[],
        also_in: &[],
        flow: false,
    };
    let props = events.get_props("CLIENT_ACCEPTED").expect("known event");
    assert_eq!(
        missing_requirements_description(props, &server_req, profiles),
        "no server-side connection"
    );
}
