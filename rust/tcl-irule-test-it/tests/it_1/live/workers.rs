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

#[test]
fn event_frames_preserve_cells_aliases_and_traces() {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    scenario(&mut session);
    session.eval("set ::watch_reads 0; proc ::watch_read {args} {incr ::watch_reads}; proc ::bump {name} {upvar 1 $name cell; incr cell}").unwrap();
    session
        .load_irule(
            r"
            when RULE_INIT {set root_only 7}
            when HTTP_REQUEST {
                set value 4
                bump value
                upvar 0 value alias
                set values(k) a
                trace variable value r ::watch_read
                set ::seen_root $::root_only
                set ::seen_level [info level]
                uplevel 1 {set root_from_flow yes}
            }
            when HTTP_RESPONSE {
                set ::seen_alias $alias
                set ::seen_value $value
                append values(k) b
                set ::seen_array $values(k)
            }
        ",
        )
        .unwrap();
    session.fire_event("RULE_INIT").unwrap();
    session.fire_event("HTTP_REQUEST").unwrap();
    assert_eq!(session.eval("set ::watch_reads").unwrap(), "0");
    let response = session.fire_event("HTTP_RESPONSE").unwrap();
    assert!(!response.contains("code 1"), "{response}");
    assert_eq!(session.eval("list $::seen_root $::seen_alias $::seen_value $::seen_array $::watch_reads $::seen_level $::root_from_flow").unwrap(), "7 5 5 ab 2 1 yes");
    session.eval("::state::reset_connection_state").unwrap();
    let missing = session.fire_event("HTTP_RESPONSE").unwrap();
    assert!(
        missing.contains("code 1"),
        "a new connection cannot inherit the old cells: {missing}"
    );
}

#[test]
fn worker_interpreters_preserve_cells_traces_and_command_tables() {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    scenario(&mut session);
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    session
        .load_irule(
            r"
            proc count_read {args} {incr ::static::reads}
            proc bump {name} {upvar 1 $name cell; incr cell}
            when RULE_INIT {
                set static::value 10
                set static::reads 0
                trace variable static::value r count_read
                set root_only 7
            }
            when HTTP_REQUEST {
                set flow_value 4
                call bump flow_value
                upvar 0 ::static::value alias
                set static::seen $alias
                set static::root $::root_only
                set dynamic {proc made_here {} {return yes}}
                eval $dynamic
            }
            when HTTP_RESPONSE {
                set static::flow $flow_value
                set static::seen_again $alias
                set static::proc_result [call made_here]
            }
        ",
        )
        .unwrap();
    session
        .eval("::orch::tmm_select 0; ::orch::tmm_select 1; ::orch::tmm_select 0")
        .unwrap();
    assert_eq!(
        session
            .eval("list [::orch::tmm_get_static 0 reads] [::orch::tmm_get_static 1 reads]")
            .unwrap(),
        "0 0",
        "selecting a worker must not read or recreate user cells"
    );
    let request = session.fire_event("HTTP_REQUEST").unwrap();
    assert!(!request.contains("code 1"), "{request}");
    let response = session.fire_event("HTTP_RESPONSE").unwrap();
    assert!(!response.contains("code 1"), "{response}");
    assert_eq!(session.eval("list [::orch::tmm_get_static 0 reads] [::orch::tmm_get_static 1 reads] [::orch::tmm_get_static 0 flow] [::orch::tmm_get_static 0 root] [::orch::tmm_get_static 0 proc_result]").unwrap(), "2 0 5 7 yes");
    assert_eq!(session.eval("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 1] {llength [info procs made_here]}").unwrap(), "0");
    session.eval("::orch::tmm_select 1").unwrap();
    let response = session.fire_event("HTTP_RESPONSE").unwrap();
    assert!(
        response.contains("code 1"),
        "another connection has its own cells: {response}"
    );
}

#[test]
fn authored_functions_keep_independent_worker_random_and_precision_contexts() {
    let mut session = LiveSession::embedded().expect("framework");
    assert_eq!(session.eval("expr {abs(077)}").unwrap(), "63");
    assert_eq!(session.eval("expr {sqrt(2)}").unwrap(), "1.41421356237");
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    let worker0 = "::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 0]";
    let worker1 = "::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 1]";
    assert_eq!(
        session
            .eval(&format!("{worker0} {{expr {{srand(1)}}}}"))
            .unwrap(),
        "7.82636925943e-06"
    );
    assert_eq!(
        session
            .eval(&format!("{worker1} {{expr {{rand()}}}}"))
            .unwrap(),
        "7.82636925943e-06"
    );
    assert_eq!(
        session
            .eval(&format!(
                "{worker0} {{set tcl_precision 4;expr {{sqrt(2)}}}}"
            ))
            .unwrap(),
        "1.414"
    );
    assert_eq!(
        session
            .eval(&format!("{worker1} {{expr {{sqrt(2)}}}}"))
            .unwrap(),
        "1.41421356237"
    );
    assert_eq!(
        session
            .eval(&format!("{worker0} {{expr {{rand()}}}}"))
            .unwrap(),
        "0.1315"
    );
    assert_eq!(
        session
            .eval(&format!("{worker1} {{expr {{rand()}}}}"))
            .unwrap(),
        "0.131537788143"
    );
}

#[test]
fn rule_init_uses_each_workers_global_cells_once() {
    let mut session = LiveSession::embedded().expect("framework");
    session
        .eval("set ::seed 999; ::orch::configure_tests -tmm_count 2")
        .unwrap();
    for (worker, seed) in [(0, 11), (1, 29)] {
        session
                .eval(&format!(
                    "::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters {worker}] {{set ::seed {seed}; set ::initialisations 0}}"
                ))
                .unwrap();
    }
    session
        .load_irule(
            r"
            proc bump {name} {
                global global_seed
                upvar 1 $name cell
                incr cell
                incr global_seed
                return [list $cell $global_seed]
            }
            when RULE_INIT {
                set static::seed $::seed
                set ::global_seed $::seed
                set static::initialisations [incr ::initialisations]
            }
            when HTTP_REQUEST {
                set static::seen [call bump ::static::seed]
            }
        ",
        )
        .unwrap();
    for (worker, expected) in [(0, "12 12"), (1, "30 30"), (0, "30 13")] {
        session
            .eval(&format!("::orch::tmm_select {worker}"))
            .unwrap();
        let event = session.fire_event("HTTP_REQUEST").unwrap();
        assert!(!event.contains("code 1"), "{event}");
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} seen"))
                .unwrap(),
            expected
        );
    }
    assert_eq!(
            session
                .eval("list [::orch::tmm_get_static 0 seed] [::orch::tmm_get_static 1 seed] [::orch::tmm_get_static 0 initialisations] [::orch::tmm_get_static 1 initialisations]")
                .unwrap(),
            "30 30 1 1",
            "RULE_INIT publishes static seeds; globals and later event writes retain worker ownership"
        );
    assert_eq!(
        session
            .eval("list $::seed [info exists ::global_seed] [info exists ::initialisations]")
            .unwrap(),
        "999 0 0",
        "worker global cells do not publish their mutations into the host interpreter"
    );
}

#[test]
fn worker_static_broadcast_and_recreation_preserve_trace_owners() {
    let mut session = LiveSession::embedded().expect("framework");
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    session
        .load_irule(
            r"
            proc watch {args} {incr ::static::writes}
            when RULE_INIT {
                set root_only 7
                set static::value 10
                set static::writes 0
                trace variable static::value w watch
            }
        ",
        )
        .unwrap();
    session
        .eval("::orch::tmm_select 0; ::orch::tmm_select 1")
        .unwrap();
    session.eval("::orch::configure_static value 20").unwrap();
    assert_eq!(
            session.eval("list [::orch::tmm_get_static 0 value] [::orch::tmm_get_static 1 value] [::orch::tmm_get_static 0 writes] [::orch::tmm_get_static 1 writes]").unwrap(),
            "20 20 1 1",
            "explicit configuration broadcasts stores into the existing worker cells"
        );
    session
            .eval("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 0] {unset ::static::value; set ::static::value 30}")
            .unwrap();
    session.eval("::orch::configure_static value 21").unwrap();
    assert_eq!(
            session.eval("list [::orch::tmm_get_static 0 value] [::orch::tmm_get_static 1 value] [::orch::tmm_get_static 0 writes] [::orch::tmm_get_static 1 writes]").unwrap(),
            "21 21 1 2",
            "recreating one worker's cell retires only that cell's old trace"
        );
    for worker in 0..2 {
        assert_eq!(
                session.eval(&format!("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters {worker}] {{set ::root_only}}")).unwrap(),
                "7",
                "static configuration does not replace ordinary global cells"
            );
    }
    assert_eq!(session.eval("info exists ::static::value").unwrap(), "0");
}

#[test]
fn worker_reset_reloads_independent_globals_and_initialisation() {
    let mut session = LiveSession::embedded().expect("framework");
    session
        .eval("set ::host_marker HOST; ::orch::configure_tests -tmm_count 2")
        .unwrap();
    let source = r"
            proc bump {} {incr ::global_value; incr ::static::value}
            when RULE_INIT {
                set ::global_value $::seed
                set static::value $::seed
                set static::initialisations [incr ::initialisations]
            }
            when HTTP_REQUEST {call bump}
        ";
    for (epoch, seeds) in [(0, [11, 29]), (1, [41, 59])] {
        if epoch != 0 {
            session.eval("::orch::reset").unwrap();
            assert_eq!(
                session
                    .eval("llength [::itest::registered_events]")
                    .unwrap(),
                "0"
            );
            for worker in 0..2 {
                assert_eq!(
                        session.eval(&format!("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters {worker}] {{list [info exists ::global_value] [info exists ::static::value] [llength [info procs bump]]}}")).unwrap(),
                        "0 0 0",
                        "reset retires the previous worker's cells and command table"
                    );
            }
        }
        for (worker, seed) in seeds.into_iter().enumerate() {
            session.eval(&format!("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters {worker}] {{set ::seed {seed}; set ::initialisations 0}}")).unwrap();
        }
        session.load_irule(source).unwrap();
        for worker in 0..2 {
            session
                .eval(&format!("::orch::tmm_select {worker}"))
                .unwrap();
        }
        session.eval("::orch::tmm_select 0").unwrap();
        let event = session.fire_event("HTTP_REQUEST").unwrap();
        assert!(!event.contains("code 1"), "{event}");
        for (worker, seed) in seeds.into_iter().enumerate() {
            let expected = seed + i32::from(worker == 0);
            assert_eq!(
                    session.eval(&format!("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters {worker}] {{list $::global_value $::static::value $::static::initialisations}}")).unwrap(),
                    format!("{expected} {} 1", seeds[1] + i32::from(worker == 0)),
                    "globals initialise once per worker; later RULE_INIT publishes its static seed"
                );
        }
    }
    assert_eq!(
        session
            .eval("list $::host_marker [info exists ::global_value]")
            .unwrap(),
        "HOST 0"
    );
}

#[test]
fn event_errors_preserve_cells_and_restore_worker_rule_activation() {
    use tcl_irule_test::session::{RuleIdentity, RuleSource};
    let mut session = LiveSession::embedded().expect("framework");
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    session
        .load_rule(&RuleSource::named(
            RuleIdentity::new("/Common/failing").unwrap(),
            r"
            proc mutate {name} {
                upvar 1 $name cell
                incr cell
                incr ::global_value
                incr ::static::value
                error event_failed
            }
            when RULE_INIT {set ::global_value 11; set static::value 11}
            when HTTP_REQUEST {
                set flow_value 4
                upvar 0 flow_value alias
                call mutate flow_value
                set static::unreached 1
            }
            when HTTP_RESPONSE {set static::seen [list $flow_value $alias $::global_value]}
        ",
        ))
        .unwrap();
    session.eval("::orch::tmm_select 0").unwrap();
    let failed = session.fire_event("HTTP_REQUEST").unwrap();
    assert!(failed.contains("code 1 error event_failed"), "{failed}");
    let response = session.fire_event("HTTP_RESPONSE").unwrap();
    assert!(!response.contains("code 1"), "{response}");
    assert_eq!(
            session.eval("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 0] {list $::global_value $::static::value $::static::seen [info exists ::static::unreached] $::itest::_executing_rule $::itest::_current_rule}").unwrap(),
            "12 12 {5 5 12} 0 0 {}",
            "guest errors retain prior writes and connection aliases, then restore framework activation"
        );
    session.eval("::orch::tmm_select 1").unwrap();
    assert_eq!(
            session.eval("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 1] {list $::global_value $::static::value}").unwrap(),
            "11 11"
        );
    let missing = session.fire_event("HTTP_RESPONSE").unwrap();
    assert!(
        missing.contains("code 1"),
        "another worker cannot inherit the failed event's locals: {missing}"
    );
}

#[test]
fn worker_array_recreation_retires_element_aliases_and_traces() {
    let mut session = LiveSession::embedded().expect("framework");
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    session
        .load_irule(
            r"
            proc watch {args} {incr ::static::writes}
            when RULE_INIT {
                set static::cells(k) OLD
                set static::writes 0
                trace variable static::cells(k) w watch
            }
            when HTTP_REQUEST {
                upvar 0 ::static::cells(k) alias
                set alias FIRST
                unset ::static::cells
                set ::static::cells(k) NEW
                set static::stale_write [catch {set alias AFTER} message]
                set static::fresh $::static::cells(k)
            }
        ",
        )
        .unwrap();
    session.eval("::orch::tmm_select 0").unwrap();
    let event = session.fire_event("HTTP_REQUEST").unwrap();
    assert!(!event.contains("code 1"), "{event}");
    assert_eq!(
            session.eval("list [::orch::tmm_get_static 0 stale_write] [::orch::tmm_get_static 0 fresh] [::orch::tmm_get_static 0 writes]").unwrap(),
            "1 NEW 1",
            "an element alias cannot revive a retired array root or overwrite its replacement"
        );
    session.eval("::orch::tmm_select 1").unwrap();
    assert_eq!(
            session.eval("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 1] {list $::static::cells(k) $::static::writes}").unwrap(),
            "OLD 0"
        );
}

#[test]
fn scheduled_callbacks_keep_worker_root_and_connection_cells_distinct() {
    use tcl_runtime_api::retained_activation::ScheduledCallbackOutcome;
    let mut session = LiveSession::embedded().unwrap();
    session
        .eval("::orch::configure_tests -tmm_count 2; ::orch::reset")
        .unwrap();
    for (worker, seed) in [11, 29].into_iter().enumerate() {
        session.eval(&format!("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters {worker}] {{set ::seed {seed}}}")).unwrap();
    }
    session
        .load_irule(
            r"
            proc tick {} { upvar 1 flow alias; incr alias; incr ::static::count }
            when RULE_INIT {
                set static::count $::seed
                after 2 {incr ::static::count}
            }
            when HTTP_REQUEST {
                set flow 4
                after 10 {tick}
            }
            when HTTP_RESPONSE { set static::observed $flow }
        ",
        )
        .unwrap();
    session.eval("::orch::tmm_select 0").unwrap();
    session.fire_event("HTTP_REQUEST").unwrap();
    session.eval("::orch::tmm_select 1").unwrap();
    let reports = session.advance_time(2);
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|report| matches!(&report.outcome, ScheduledCallbackOutcome::Guest(completion) if completion.is_ok())));
    assert_eq!(
        session
            .eval("list [::orch::tmm_get_static 0 count] [::orch::tmm_get_static 1 count]")
            .unwrap(),
        "30 30"
    );
    let reports = session.advance_time(8);
    assert_eq!(reports.len(), 1);
    assert!(
        matches!(&reports[0].outcome, ScheduledCallbackOutcome::Guest(completion) if completion.is_ok())
    );
    assert_eq!(
        session
            .eval("list [::orch::tmm_get_static 0 count] [::orch::tmm_get_static 1 count]")
            .unwrap(),
        "31 30"
    );
    session.eval("::tmm::_orig_interp eval [lindex $::orch::_tmm_interpreters 0] {::itest::fire_event HTTP_RESPONSE}").unwrap();
    assert_eq!(
        session.eval("::orch::tmm_get_static 0 observed").unwrap(),
        "5"
    );
}

#[test]
fn scheduled_callback_retirement_and_error_reports_preserve_original_options() {
    use tcl_runtime_api::retained_activation::{
        RetainedActivationRefusal, ScheduledCallbackOutcome,
    };
    let mut session = LiveSession::embedded().unwrap();
    session.load_irule(r"
            when RULE_INIT { set static::count 0 }
            when HTTP_REQUEST {
                after 3 {incr ::static::count; return -code error -level 2 -errorcode {TIMER EXACT} boom}
                after 6 {set ::static::stale MUST_NOT_RUN}
            }
        ").unwrap();
    session.fire_event("RULE_INIT").unwrap();
    session.fire_event("HTTP_REQUEST").unwrap();
    let reports = session.advance_time(3);
    assert_eq!(reports.len(), 1);
    let ScheduledCallbackOutcome::Guest(completion) = &reports[0].outcome else {
        panic!("{:?}", reports[0]);
    };
    assert_eq!(completion.code, tcl_runtime_api::Code::Return);
    assert_eq!(completion.result.string_bytes().as_ref(), b"boom");
    let options = completion.options.try_to_str().unwrap();
    assert!(options.contains("TIMER EXACT"), "{options}");
    assert!(options.contains("-level 2"), "{options}");
    assert_eq!(
        session
            .eval("list $::static::count $::itest::_executing_rule $::itest::_current_rule")
            .unwrap(),
        "1 0 {}"
    );
    session.eval("::itest::reset_connection_frame").unwrap();
    let reports = session.advance_time(3);
    assert!(matches!(
        reports[0].outcome,
        ScheduledCallbackOutcome::Activation(RetainedActivationRefusal::RetiredFrame)
    ));
    assert_eq!(session.eval("info exists ::static::stale").unwrap(), "0");
}
