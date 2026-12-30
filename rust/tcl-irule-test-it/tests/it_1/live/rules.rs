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

/// Verifies the harness's own dialect and availability-gate behaviour,
/// sharing one session for the bootstrap cost like the suites above.
///
/// Host control machinery remains available to the framework; event
/// execution is restricted to the TMM surface. Source grammar and
/// expression semantics retain the measured F5 dialect.
#[test]
fn retained_event_frame_preserves_native_completion_options() {
    let mut session = embedded_session();
    for (body, expected) in [
        ("return yes", "code 0 result yes"),
        ("return -code error bad", "code 1 error bad"),
        ("break", "outside of a loop"),
        ("continue", "outside of a loop"),
    ] {
        session.eval("::itest::clear_irule").unwrap();
        session
            .load_irule(&format!("when HTTP_REQUEST {{{body}}}"))
            .unwrap();
        let completion = session.fire_event("HTTP_REQUEST").unwrap();
        assert!(completion.contains(expected), "{body}: {completion}");
    }
}

#[test]
fn rule_creation_and_recreation_initialise_only_the_owned_rule_on_four_workers() {
    use tcl_irule_test::session::{RuleIdentity, RuleSource};
    let mut session = embedded_session();
    session
        .eval("::orch::configure_tests -tmm_count 4")
        .unwrap();
    let a = RuleSource::named(
        RuleIdentity::new("/Common/a").unwrap(),
        "when RULE_INIT {set static::collision INIT_A}; when HTTP_REQUEST {set static::event A}",
    );
    let b = RuleSource::named(
        RuleIdentity::new("/Common/b").unwrap(),
        "when RULE_INIT {set static::collision INIT_B}; when HTTP_REQUEST {set static::event B}",
    );
    session.load_rule(&a).unwrap();
    session.load_rule(&b).unwrap();
    for worker in 0..4 {
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} collision"))
                .unwrap(),
            "INIT_B"
        );
    }
    session.eval("::orch::tmm_select 2; ::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 2] {unset ::static::collision; set ::static::collision EVENT}").unwrap();
    for worker in 0..4 {
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} collision"))
                .unwrap(),
            if worker == 2 { "EVENT" } else { "INIT_B" }
        );
    }
    session.replace_rule(&a).unwrap();
    for worker in 0..4 {
        session
            .eval(&format!("::orch::tmm_select {worker}"))
            .unwrap();
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} collision"))
                .unwrap(),
            "INIT_A"
        );
    }
    session.replace_rule(&b).unwrap();
    for worker in 0..4 {
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} collision"))
                .unwrap(),
            "INIT_B"
        );
    }
}

#[test]
fn measured_loader_checks_original_source_and_keeps_dynamic_runtime_commands() {
    use tcl_registry::irules_policy::MeasuredIrulesLoaderProfile;
    let mut session = embedded_session();
    session
        .set_measured_loader_profile(Some(MeasuredIrulesLoaderProfile::BigIp21_1_0_1Build0_0_26));
    for source in [
        "when HTTP_REQUEST {namespace eval N {}}",
        "when HTTP_REQUEST {interp slaves}",
        "when HTTP_REQUEST {package provide Tcl}",
        "when HTTP_REQUEST {rename missing moved}",
        "proc same {} {return A}; when HTTP_REQUEST {same}",
        "when HTTP_REQUEST {proc p {} {return x}}",
        "when HTTP_REQUEST {set x é}",
        "when HTTP_REQUEST {set x e\u{301}}",
        "when HTTP_REQUEST {set x A\0B}",
    ] {
        assert!(session.load_irule(source).is_err(), "{source}");
    }
    session
        .load_irule(
            r"when HTTP_REQUEST {
            set n [list namespace eval ::probe {set n 11}]
            set p [list package provide Tcl]
            set q [list namespace path]
            set static::measured [list [eval $n] [eval $p] [catch {eval $q} message] $message]
        }",
        )
        .unwrap();
    assert!(
        !session
            .fire_event("HTTP_REQUEST")
            .unwrap()
            .contains("code 1")
    );
    let result = session.eval("set ::static::measured").unwrap();
    assert!(result.starts_with("11 8.4 1 "), "{result}");
    assert!(result.contains("bad option"), "{result}");
    assert!(
        session
            .eval("::tmm::_orig_package provide Tcl")
            .unwrap()
            .starts_with("9.1")
    );
}

#[test]
fn named_rules_keep_procedures_owned_and_route_call_without_extra_frames() {
    use tcl_irule_test::session::{RuleIdentity, RuleSource};
    let mut session = embedded_session();
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    for rule in [
        RuleSource::library(
            RuleIdentity::new("/Common/folder/helpers").unwrap(),
            r"
                proc shared {} {return common}
                proc mutate {name} {upvar 1 $name cell; incr cell}
                when HTTP_REQUEST {error library-event-must-not-run}
            ",
        ),
        RuleSource::library(
            RuleIdentity::new("/Other/helpers").unwrap(),
            r"
                proc shared {} {return other}
                proc nested {} {return [call shared]}
            ",
        ),
        RuleSource::named(
            RuleIdentity::new("/Common/folder/first").unwrap(),
            r"
                proc shared {} {return first}
                when RULE_INIT {set init_global 7; set static::calls 0}
                when HTTP_REQUEST {
                    set local 4
                    call /Common/folder/helpers::mutate local
                    set static::seen [list [call shared] [call /Common/folder/helpers::shared] [call /Other/helpers::nested] $local $::init_global]
                    incr static::calls
                }
            ",
        ),
        RuleSource::named(
            RuleIdentity::new("/Common/folder/second").unwrap(),
            r"
                proc shared {} {return second}
                when HTTP_REQUEST {set static::second [call shared]}
            ",
        ),
    ] {
        session.load_rule(&rule).expect("explicitly owned source");
    }
    for worker in 0..2 {
        session
            .eval(&format!("::orch::tmm_select {worker}"))
            .unwrap();
        let event = session.fire_event("HTTP_REQUEST").unwrap();
        assert!(!event.contains("code 1"), "{event}");
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} seen"))
                .unwrap(),
            "first common other 5 7"
        );
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} second"))
                .unwrap(),
            "second"
        );
    }
    assert_eq!(
        session
            .eval("list [::orch::tmm_get_static 0 calls] [::orch::tmm_get_static 1 calls]")
            .unwrap(),
        "1 1",
        "selection does not rerun rule-creation initialisation"
    );
    let duplicate = RuleSource::named(RuleIdentity::new("/Common/folder/first").unwrap(), "");
    assert!(
        session
            .load_rule(&duplicate)
            .unwrap_err()
            .to_string()
            .contains("identity already loaded")
    );
}

#[test]
fn measured_rule_lookup_uses_partition_root_and_keeps_activated_callables() {
    use tcl_irule_test::session::{RuleIdentity, RuleSource};
    let mut session = embedded_session();
    session
        .eval("::orch::configure_tests -tmm_count 4")
        .unwrap();
    let source = r"
            proc identify {} {return partition}
            proc inspect {name} {
                upvar 1 $name cell
                set cell changed
                set command [list namespace current]
                set lookup [list namespace which -command /Common/helpers::identify]
                return [list [eval $command] [eval $lookup]]
            }
        ";
    session
        .load_rule(&RuleSource::library(
            RuleIdentity::new("/Common/helpers").unwrap(),
            source,
        ))
        .unwrap();
    session
        .load_rule(&RuleSource::library(
            RuleIdentity::new("/Common/folder/helpers").unwrap(),
            "proc identify {} {return folder}",
        ))
        .unwrap();
    session.load_rule(&RuleSource::named(RuleIdentity::new("/Common/folder/caller").unwrap(), r"
            proc identify {} {return caller}
            when HTTP_REQUEST {
                set local original
                set context [call helpers::inspect local]
                set static::owner_result [list [call identify] [call helpers::identify] [call /Common/folder/helpers::identify] $context $local]
            }
        ")).unwrap();
    for deleted in [false, true] {
        if deleted {
            session
                .eval("::itest::unload_rule /Common/helpers")
                .unwrap();
        }
        for worker in 0..4 {
            session
                .eval(&format!("::orch::tmm_select {worker}"))
                .unwrap();
            let result = session.fire_event("HTTP_REQUEST").unwrap();
            assert!(
                !result.contains("code 1"),
                "worker {worker}, deleted {deleted}: {result}"
            );
            assert_eq!(
                session
                    .eval(&format!("::orch::tmm_get_static {worker} owner_result"))
                    .unwrap(),
                "caller partition folder {:: {}} changed"
            );
        }
    }
    session
        .load_rule(&RuleSource::library(
            RuleIdentity::new("/Common/helpers").unwrap(),
            source,
        ))
        .unwrap();
    session.eval("::itest::clear_irule").unwrap();
    assert_eq!(
        session
            .eval("::tmm::_orig_namespace exists ::tmm::_rule_callables")
            .unwrap(),
        "0"
    );
}

/// Inside the simulation a list is a Tcl 8.4 object and in the framework a
/// Tcl 9 one: each realm renders and parses by its own recipe, as tclsh
/// 8.4.20 and 9.0.4 do, and a list sealed by one is refused by the other.
#[test]
fn both_realms_hold_the_engine_s_lists() {
    // Tcl 8.4 answers `#a b` and `aB` here (BIG-IP check 11).
    const CASES: &[(&str, &str)] = &[("list #a b", "{#a} b"), ("lindex {a\\x4142 b} 0", "aA42")];
    let mut s = LiveSession::new(&lib_dir()).expect("session");
    for (script, want) in CASES {
        assert_eq!(s.eval(script).unwrap(), *want, "authored `{script}`");
        assert_eq!(
            eval_final_host_initialization(&mut s, script).unwrap(),
            *want,
            "framework `{script}`"
        );
    }
    if let Some(tclsh) = tcl_test_support::witness_tclsh(tcl_dialect::TclVersion::V9_1) {
        for (script, want) in CASES {
            let outcome =
                tcl_test_support::run_script(&tclsh.path, format!("puts [{script}]\n").as_bytes())
                    .expect("tclsh");
            let text = outcome.strict_text().expect("tclsh answers");
            assert_eq!(text.trim_end(), *want, "{script}");
        }
    }
    eval_final_host_initialization(&mut s, "set ::crossing [list a b]").unwrap();
    assert_eq!(s.eval("lindex $::crossing 0").unwrap(), "a");
}

#[test]
fn measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host() {
    let mut session = embedded_session();
    session.load_irule(r#"
            when HTTP_REQUEST {
                set literal "😀"
                set dynamic [binary format H* f09f918df09f8fbd]
                set nul [binary format H* 410042]
                set static::lengths [list [string length $literal] [string len $literal] [string length $dynamic] [string length $nul] [string length "é中"]]
            }
        "#).unwrap();
    let result = session.fire_event("HTTP_REQUEST").unwrap();
    assert!(!result.contains("code 1"), "{result}");
    assert_eq!(session.eval("set ::static::lengths").unwrap(), "4 4 8 3 2");
    assert_eq!(session.eval("::tmm::_orig_string length 😀").unwrap(), "1");
}

#[test]
fn events_follow_the_84_rules_on_the_engine() {
    let mut session = embedded_session();
    for (body, want) in [
        (
            "trace variable v w {set static::seen TRACED;#}; set v 1",
            "TRACED",
        ),
        ("set static::seen [expr {077}]", "63"),
        (
            "catch {expr {!{a}}} static::seen",
            "can't use non-numeric string as operand of \"!\"",
        ),
        (
            "catch {catch a b c} static::seen",
            "wrong # args: should be \"catch command ?varName?\"",
        ),
        ("set static::seen [format %s 😀]", "😀"),
        ("set static::seen [string length {A\0B}]", "3"),
    ] {
        let fired = session
            .eval(&format!(
                "::itest::_execute_event_body HTTP_REQUEST {{{body}}}"
            ))
            .unwrap();
        assert!(fired.starts_with("0 "), "{body:?}: {fired}");
        assert_eq!(
            session.eval("set ::static::seen").unwrap(),
            want,
            "{body:?}"
        );
    }
}

#[test]
fn harness_runs_the_tmm_84_surface() {
    let mut s = LiveSession::new(&lib_dir()).expect("session");

    // Framework commands remain available through private host names.
    scenario(&mut s);
    assert_eq!(
        s.eval("::tmm::_orig_dict get [::tmm::_orig_dict create a 1 b 2] b")
            .unwrap(),
        "2",
        "the framework dict command must answer"
    );
    assert_eq!(
        s.eval("::tmm::_orig_lassign {a b c} x y").unwrap(),
        "c",
        "the framework lassign command must answer"
    );

    // RULE_INIT runs as the rule loads, so its error is the load's.
    let refused = s
        .load_irule("when RULE_INIT {dict create a 1}")
        .unwrap_err()
        .to_string();
    assert!(refused.contains("invalid command name"), "{refused}");
    s.eval("::itest::clear_irule").unwrap();

    // sandbox_blocks_hidden_dict: at iRule scope the sandbox blocker owns
    // `dict`, so the 8.5+ spelling stays invalid exactly as on a TMM.
    s.load_irule("when HTTP_REQUEST {dict create a 1}").unwrap();
    let blocked = s.fire_event("HTTP_REQUEST").unwrap();
    assert!(
        blocked.contains("invalid command name"),
        "dict must be blocked in the event: {blocked}"
    );
    assert_eq!(
        s.eval("dict create a 1").unwrap(),
        "a 1",
        "host test code retains modern commands"
    );

    s.eval("::itest::clear_irule").unwrap();
    s.load_irule("when HTTP_REQUEST {::tcl::dict::create a 1}")
        .unwrap();
    let blocked_member = s.fire_event("HTTP_REQUEST").unwrap();
    assert!(
        blocked_member.contains("invalid command name"),
        "qualified members must obey the F5 surface: {blocked_member}"
    );
    s.eval("::itest::clear_irule").unwrap();
    s.load_irule("when HTTP_REQUEST {namespace eval ::static {dict create a 1}}")
        .unwrap();
    let blocked_static_namespace = s.fire_event("HTTP_REQUEST").unwrap();
    assert!(
        blocked_static_namespace.contains("invalid command name"),
        "static is user storage, not a private framework namespace: {blocked_static_namespace}"
    );

    // tmm_grammar_has_no_expansion: `{*}` is not TIP-157 expansion under
    // iRules. Its adjacent close/open braces are the dialect's ghost word
    // separator, so this is two literal list arguments rather than one
    // expanded argument.
    scenario(&mut s);
    assert_eq!(
        s.eval("llength [list {*}{a b}]").unwrap(),
        "2",
        "iRules must use its ghost separator rather than TIP-157 expansion"
    );
    // surface_hides_86_builtins: an 8.6+-only builtin with no polyfill
    // (lmap) does not exist at 8.4 — the miss reports through the
    // sandbox's resolution chain (which has also hidden the `unknown`
    // fallback, so the message names `unknown` rather than `lmap`;
    // either way the engine builtin must not run).
    scenario(&mut s);
    s.load_irule("when HTTP_REQUEST {lmap v {1 2} {expr {$v * 2}}}")
        .unwrap();
    let blocked = s.fire_event("HTTP_REQUEST").unwrap();
    assert!(
        blocked.contains("invalid command name"),
        "lmap must be blocked in the event: {blocked}"
    );
}

#[test]
fn an_irule_expression_reads_numerals_by_the_f5_policy_not_the_host_engine() {
    // The ::expr override evaluates the rewritten expression in the caller's
    // context, not under the framework's host catch. F5 expressions take 8.4
    // rules (BIG-IP check 23); tclsh 8.4.20 reads 077 as octal.
    let mut session = embedded_session();
    for (script, expected) in [
        ("expr {077}", "63"),
        ("expr {abs(077)}", "63"),
        ("set e 077; expr $e", "63"),
        ("proc octal {} {expr {077 + 1}}; octal", "64"),
    ] {
        assert_eq!(session.eval(script).unwrap(), expected, "{script}");
    }
}

#[test]
fn original_live_result_projection_keeps_strict_bytes_earlier_eval_cause_and_next_entry() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut session = LiveSession::new(&lib_dir()).unwrap();
    session
        .vm_mut()
        .register_native_command("opaqueOriginalResult", Rc::new(OpaqueResult));
    session
        .vm_mut()
        .register_native_command("earlierOriginalHost", Rc::new(EarlierHost));
    assert_eq!(
        session.eval("opaqueOriginalResult"),
        Err(SessionError::Projection(
            tcl_syntax::raw_string::UnicodeAccessError {
                valid_up_to: 0,
                error_len: Some(1)
            }
        ))
    );
    assert_eq!(session.eval("return NEXT"), Ok("NEXT".into()));
    let error = session
        .eval("catch {earlierOriginalHost}; return LATER")
        .unwrap_err();
    assert!(
        matches!(error, SessionError::Execution(tcl_runtime_api::NativeExecutionError::HostCommandRefusal(actual)) if actual.reason == "original live evaluation Host")
    );
    assert_eq!(session.eval("return AGAIN"), Ok("AGAIN".into()));
}

#[test]
fn original_event_enrolment_refuses_utf8_before_domain_or_later_operand() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    for first in [true, false] {
        let mut session = LiveSession::new(&lib_dir()).expect("session");
        let values = if first {
            [Value::from_string_bytes(b"\xff".as_slice()), Value::int(23)]
        } else {
            [
                Value::string("unselectedChild"),
                Value::from_string_bytes(b"\xff".as_slice()),
            ]
        };
        let counts = values
            .iter()
            .map(Value::native_object_reference_count)
            .collect::<Vec<_>>();
        let error = session
            .vm_mut()
            .try_invoke_command("::tmm::_observed_event_enroll", &values)
            .expect_err("strict enrolment input refuses");
        assert!(matches!(
            error,
            tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(
                tcl_syntax::raw_string::NativeValueAccessRefusal::Unicode(
                    tcl_syntax::raw_string::UnicodeAccessError {
                        valid_up_to: 0,
                        error_len: Some(1)
                    }
                )
            )
        ));
        assert_eq!(
            values
                .iter()
                .map(Value::native_object_reference_count)
                .collect::<Vec<_>>(),
            counts
        );
        if first {
            assert!(values[1].resident_string_bytes().is_none());
        }
    }
}

#[test]
fn simulation_degrades_gracefully_until_vm_is_ready() {
    install_surfaces();
    let sources = vec!["when HTTP_REQUEST { pool web }".to_owned()];
    let req = tcl_irule_test::SimRequest {
        method: "GET".to_owned(),
        uri: "/".to_owned(),
        ..tcl_irule_test::SimRequest::default()
    };
    let out = tcl_irule_test::simulate_irule(&sources, &["HTTP".to_owned()], &[], Some(&req));
    if !out.error.is_empty() {
        assert!(out.pool.is_empty() && out.node.is_empty());
    }
}
