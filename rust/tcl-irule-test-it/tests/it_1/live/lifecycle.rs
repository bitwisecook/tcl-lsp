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

/// Request-lifecycle scenarios: pool selection, the reject decision,
/// direct non-HTTP event dispatch, `HTTP::respond` commitment, and the
/// fluent `was_called_with` decision matcher.
///
/// These share one session on purpose. Standing the orchestrator up costs
/// ~7 s (a fresh `Vm`, a fresh `CommandRegistry`, and sourcing the ~320 KB
/// framework bundle) and nextest runs one process per test, so a `LazyLock`
/// fixture cannot amortise it — driving several scenarios through a single
/// session is what removes the repeated bootstrap. `scenario()` restores
/// isolation between them; each assertion names the scenario it belongs to.
#[test]
fn live_session_drives_the_request_lifecycle() {
    let mut s = LiveSession::new(&lib_dir()).expect("session");

    // routes_request_to_pool: a guarded `pool` selects the named pool.
    scenario(&mut s);
    s.eval("::orch::add_pool api_pool {10.0.1.1:8080}").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [HTTP::host] eq \"api.example.com\" } {\n    pool api_pool\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host api.example.com -uri /").unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "api_pool",
        "routes_request_to_pool: the matching host must select api_pool"
    );

    // records_reject_decision: `reject` lands in the decision log.
    scenario(&mut s);
    s.load_irule("when HTTP_REQUEST {\n  reject\n}").unwrap();
    s.run_http_request("-host evil.example.com -uri /").unwrap();
    let decisions = s.decisions().unwrap();
    assert!(
        decisions.contains("connection reject"),
        "records_reject_decision: decisions: {decisions}"
    );

    // dispatches_non_http_event: a `when CLIENT_ACCEPTED` handler fires
    // directly through `fire_event`, without a full HTTP request lifecycle.
    scenario(&mut s);
    s.load_irule("when CLIENT_ACCEPTED {\n  log local0. \"accepted-here\"\n}")
        .unwrap();
    let result = s.fire_event("CLIENT_ACCEPTED").unwrap();
    assert!(
        result.contains("fired 1"),
        "dispatches_non_http_event: fire result: {result}"
    );
    assert!(
        s.logs().unwrap().contains("accepted-here"),
        "dispatches_non_http_event: the CLIENT_ACCEPTED handler's log output should be captured"
    );

    // http_respond_commits_response: `HTTP::respond` sets
    // `::state::http::response_committed`; the flag must be observable
    // (the simulator reads this exact variable to populate
    // `SimOutcome::response_committed`).
    scenario(&mut s);
    s.load_irule("when HTTP_REQUEST {\n  HTTP::respond 200 content \"ok\"\n}")
        .unwrap();
    s.run_http_request("-host x.example.com -uri /").unwrap();
    assert_eq!(
        s.eval("set ::state::http::response_committed").unwrap(),
        "1",
        "http_respond_commits_response: HTTP::respond must set the committed flag"
    );

    // fluent_decision_was_called_with_scans_all_calls: `was_called_with`
    // must pass if ANY matching decision carries the expected value, not
    // only the first. An iRule that calls `pool a` then `pool b` must
    // satisfy `was_called_with "b"`.
    scenario(&mut s);
    s.eval("::orch::add_pool a {10.0.0.1:80}").unwrap();
    s.eval("::orch::add_pool b {10.0.0.2:80}").unwrap();
    s.load_irule("when HTTP_REQUEST {\n  pool a\n  pool b\n}")
        .unwrap();
    s.run_http_request("-host x.example.com -uri /").unwrap();
    // `assert_that` returns 1 on pass, 0 on fail. The later `pool b` call
    // must satisfy `was_called_with "b"` even though `pool a` was logged
    // first (the pre-fix code stopped at the first match and failed).
    assert_eq!(
        s.eval("::orch::assert_that decision lb pool_select was_called_with \"b\"")
            .unwrap(),
        "1",
        "fluent_decision_was_called_with_scans_all_calls: must scan all matching decisions"
    );
    // The first call's value still passes too.
    assert_eq!(
        s.eval("::orch::assert_that decision lb pool_select was_called_with \"a\"")
            .unwrap(),
        "1",
        "fluent_decision_was_called_with_scans_all_calls: the first call's value still passes"
    );
    // FP-guard: a value that was never used fails.
    assert_eq!(
        s.eval("::orch::assert_that decision lb pool_select was_called_with \"c\"")
            .unwrap(),
        "0",
        "fluent_decision_was_called_with_scans_all_calls: an unused value must fail"
    );
}

/// Executable parity corpus for the self-hosted Tcl loader boundary.
/// Priority/timing are loader-only modifiers; event discovery must match
/// the canonical Rust walker for complete ordinary handlers.
#[test]
fn itest_loader_event_registration_matches_rust_when_blocks() {
    let source = "# when IGNORED { nope }\nwhen HTTP_REQUEST priority 20 { # body comment\n set ::parity_first one }\nwhen CLIENT_ACCEPTED timing on { set ::parity_nested {nested { braces }} }\nwhen HTTP_REQUEST { set ::parity_second two }\n";
    let expected: std::collections::BTreeSet<_> = tcl_irules::when_blocks(source)
        .into_iter()
        .map(|block| block.event)
        .collect();
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    scenario(&mut session);
    session.load_irule(source).expect("load parity corpus");
    let actual: std::collections::BTreeSet<_> = session
        .eval("::itest::registered_events")
        .expect("registered events")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    assert_eq!(actual, expected);
    // Registration records preserve multiplicity and priority, rather
    // than merely proving that each event name appears once.
    let records = session
        .eval("array get ::itest::event_handlers")
        .expect("records");
    assert_eq!(
        records.matches("::_irh_HTTP_REQUEST_").count(),
        2,
        "{records}"
    );
    assert_eq!(
        records.matches("::_irh_CLIENT_ACCEPTED_").count(),
        1,
        "{records}"
    );
    assert!(records.contains("20"), "priority record missing: {records}");
    assert!(
        records.contains("500"),
        "default-priority record missing: {records}"
    );
    session
        .eval("::itest::fire_event HTTP_REQUEST")
        .expect("fire HTTP");
    session
        .eval("::itest::fire_event CLIENT_ACCEPTED")
        .expect("fire client");
    assert_eq!(session.eval("set ::parity_first").unwrap(), "one");
    assert_eq!(session.eval("set ::parity_second").unwrap(), "two");
    assert_eq!(
        session.eval("set ::parity_nested").unwrap(),
        "nested { braces }"
    );

    // Tcl's braced-word scanner is quote-blind: the `}` inside quotes
    // closes the handler body, leaving a malformed trailing word. Both
    // boundary owners therefore abstain rather than inventing a complete
    // handler from invalid source.
    let quoted_close = "when RULE_INIT { log local0. \"quoted }\" }";
    assert_eq!(
        tcl_irules::when_blocks(quoted_close),
        [] as [tcl_syntax::event_handler::EventHandler; 0]
    );
    assert!(
        session.load_irule(quoted_close).is_err(),
        "pinned loader carve-out"
    );
}

/// Every `class match` operator scenario on one session: the hit, the
/// miss, `starts_with` / `equals` / `ends_with`, and the leading `--`.
/// `scenario()` clears the data-group table between them, so each
/// scenario registers exactly the records it names.
#[test]
fn live_session_class_match_honours_every_operator() {
    let mut s = LiveSession::new(&lib_dir()).expect("session");

    // class_match_against_datagroup: `class match` resolves against a
    // registered data-group — the request host is a member, so the guarded
    // `pool` selection runs.
    scenario(&mut s);
    s.eval("::orch::add_pool matched {10.0.9.9:80}").unwrap();
    s.add_datagroup("hosts", "string", "api.example.com 1")
        .unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [class match [HTTP::host] equals hosts] } {\n    pool matched\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host api.example.com -uri /").unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "matched",
        "class_match_against_datagroup: a member host must select the pool"
    );

    // class_match_miss_leaves_pool_unset: a non-member host must not
    // match, so the guarded `pool` never runs.
    scenario(&mut s);
    s.eval("::orch::add_pool matched {10.0.9.9:80}").unwrap();
    s.add_datagroup("hosts", "string", "api.example.com 1")
        .unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [class match [HTTP::host] equals hosts] } {\n    pool matched\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host other.example.com -uri /")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "",
        "class_match_miss_leaves_pool_unset: a non-member host must not select a pool"
    );

    // class_match_starts_with_honours_operator: `starts_with` must test
    // whether the subject BEGINS WITH a record, not exact equality.
    // Record `/api`, URI `/api/v1/x` matches under `starts_with` (but
    // would NOT under `equals`).
    scenario(&mut s);
    s.eval("::orch::add_pool matched {10.0.9.9:80}").unwrap();
    s.add_datagroup("prefixes", "string", "/api 1").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [class match [HTTP::uri] starts_with prefixes] } {\n    pool matched\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host x.example.com -uri /api/v1/x")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "matched",
        "class_match_starts_with_honours_operator: /api must prefix-match /api/v1/x"
    );

    // class_match_equals_is_not_prefix_match: FP-guard — the same `/api`
    // record under `equals` must NOT match the longer `/api/v1/x`, proving
    // the operator actually changes the comparison rather than always
    // behaving like `contains`.
    scenario(&mut s);
    s.eval("::orch::add_pool matched {10.0.9.9:80}").unwrap();
    s.add_datagroup("prefixes", "string", "/api 1").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [class match [HTTP::uri] equals prefixes] } {\n    pool matched\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host x.example.com -uri /api/v1/x")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "",
        "class_match_equals_is_not_prefix_match: equals must not behave like starts_with"
    );

    // class_match_ends_with_honours_operator: `ends_with` tests the tail
    // of the subject.
    scenario(&mut s);
    s.eval("::orch::add_pool matched {10.0.9.9:80}").unwrap();
    s.add_datagroup("suffixes", "string", ".png 1").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [class match [HTTP::uri] ends_with suffixes] } {\n    pool matched\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host x.example.com -uri /img/logo.png")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "matched",
        "class_match_ends_with_honours_operator: .png must suffix-match /img/logo.png"
    );

    // class_match_accepts_leading_dashdash: a leading `--` (or option
    // flags) before the value must be parsed off, not mistaken for the
    // value/operator/datagroup. Before the fix, `dg_name` resolved to
    // `equals` and raised `class "equals" not found`, aborting the handler
    // so `pool` never ran.
    scenario(&mut s);
    s.eval("::orch::add_pool matched {10.0.9.9:80}").unwrap();
    s.add_datagroup("hosts", "string", "api.example.com 1")
        .unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [class match -- [HTTP::host] equals hosts] } {\n    pool matched\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host api.example.com -uri /").unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "matched",
        "class_match_accepts_leading_dashdash: the -- flag must be parsed off, not read as the value"
    );
}

/// The scenarios that need the framework sourced from the *embedded*
/// bundle rather than the on-disk `tcl/` checkout, plus the guest-`exit`
/// containment guarantee (which needs no particular framework state, so it
/// rides along here rather than paying for a fourth bootstrap).
#[test]
fn embedded_session_scenarios() {
    let mut s = LiveSession::embedded().expect("embedded session");

    // embedded_session_routes_request: the bundled framework stands up and
    // routes a request just like the on-disk one.
    scenario(&mut s);
    s.eval("::orch::add_pool web {10.0.2.1:80}").unwrap();
    s.load_irule("when HTTP_REQUEST {\n  pool web\n}").unwrap();
    s.run_http_request("-host x.example.com -uri /").unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "web",
        "embedded_session_routes_request: the embedded framework must route to web"
    );

    // embedded_session_includes_generated_stubs: `_mock_stubs.tcl`
    // provides mocks for registry-only iRule commands (no hand-written
    // mock). Without it bundled, a stub-only command like `ACCESS::session`
    // errors "invalid command name" inside the handler, which
    // `fire_event`'s `catch` stops — so the following `pool` never runs.
    // Reaching the pool selection proves the stub dispatched.
    scenario(&mut s);
    s.eval("::orch::add_pool web {10.0.2.1:80}").unwrap();
    s.load_irule("when HTTP_REQUEST {\n  ACCESS::session\n  pool web\n}")
        .unwrap();
    s.run_http_request("-host x.example.com -uri /").unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "web",
        "embedded_session_includes_generated_stubs: stub-only ACCESS::session must dispatch, not abort the handler"
    );
    // The generic stub must log the call under the command's real
    // (category, action) — the data table replaced ~1500 per-command stub
    // procs, so guard that the decision log is unchanged for a stub-only
    // command (`ACCESS::session` -> {access session}).
    let decisions = s.decisions().unwrap();
    assert!(
        decisions.contains("access session"),
        "embedded_session_includes_generated_stubs: stub dispatch must record the decision under its real category/action; got: {decisions}"
    );

    // guest_exit_does_not_kill_the_host: the whole point of routing `exit`
    // through a VM completion — a guest script calling `exit` must NOT
    // terminate this test process. If it still called
    // `std::process::exit`, the test binary would die here. Runs last of
    // the three so a mishandled exit cannot mask an earlier scenario.
    scenario(&mut s);
    match s.eval("exit 7") {
        Err(SessionError::Eval(_)) => {}
        other => panic!(
            "guest_exit_does_not_kill_the_host: exit should surface as a handleable error, got {other:?}"
        ),
    }
    // The session is still usable afterwards.
    assert_eq!(
        s.eval("expr {1 + 1}").unwrap(),
        "2",
        "guest_exit_does_not_kill_the_host: the session must stay usable after a guest exit"
    );
}

/// The two `-tmm_select` scenarios, in the only order that keeps them
/// independent: `configure_tests` writes `_test_tmm_select_mode`, which is
/// exactly the value `reset` restores, so the "unconfigured default"
/// scenario has to observe the session *before* anything configures it.
/// It therefore runs first, and no `scenario()` reset precedes it — the
/// bare `::orch::reset` it performs is the thing under test.
#[test]
fn tmm_select_mode_survives_the_per_test_reset() {
    let mut s = LiveSession::new(&lib_dir()).expect("session");

    // tmm_select_defaults_to_manual_after_reset: with no configuration,
    // reset must still yield the "manual" default — the fix restores the
    // configured default, which defaults to manual.
    s.eval("::orch::reset").unwrap();
    assert_eq!(
        s.eval("set ::orch::_tmm_select_mode").unwrap(),
        "manual",
        "tmm_select_defaults_to_manual_after_reset: an unconfigured reset must yield manual"
    );

    // configured_tmm_select_auto_survives_reset: `::orch::test` runs
    // `reset` before every body, and that `reset` must not force
    // `_tmm_select_mode` back to "manual" and so clobber a configured
    // `-tmm_select auto`. Capture the live mode from inside a test body
    // (i.e. after that reset) and prove it's still "auto" so
    // `run_http_request` takes the fakeCMP auto path.
    s.eval("::orch::configure_tests -tmm_count 4 -tmm_select auto -profiles {TCP HTTP}")
        .unwrap();
    s.eval(
            "::orch::test \"tmm-auto\" \"auto mode survives reset\" -body { set ::__captured_mode $::orch::_tmm_select_mode }",
        )
        .unwrap();
    assert_eq!(
        s.eval("set ::__captured_mode").unwrap(),
        "auto",
        "configured_tmm_select_auto_survives_reset: configured -tmm_select auto must survive the per-test reset"
    );
}

/// `::scf::_parse_snatpool` used to walk a `ltm snatpool` block, extract
/// its `members`, and drop them on the floor — the only `_parse_*` proc
/// that stored nothing. A virtual server's `snatpool` /
/// `source-address-translation pool` property names one of those objects,
/// so the reference had no referent to resolve against. It now stores what
/// it parses in the same shape `_parse_pool` uses.
#[test]
fn scf_loader_stores_parsed_snatpool_members() {
    let dir = lib_dir();
    let mut s = LiveSession::new(&dir).expect("session");
    // `scf_loader.tcl` is not part of `FRAMEWORK_FILES`; `SessionPlan`
    // sources it alongside the orchestrator, before `::orch::init` puts
    // the TMM sandbox in the way of `source`/`file`. `::orch::init` has
    // already run here, so reach it through the framework-internal
    // handle the shim keeps, as the compat84 probes do.
    s.eval(&format!(
        "::tmm::_orig_source {{{}}}",
        dir.join("scf_loader.tcl").display()
    ))
    .expect("source scf_loader");

    // Exercise the whole-file scanner and its nested loops before the
    // registry-selected object parser. Loop labels must follow lexical
    // nesting even when the surrounding loop runs in a runtime body.
    assert_eq!(
        s.eval("::scf::_parse_header {ltm snatpool /Common/sp_out}")
            .unwrap(),
        "ltm snatpool /Common/sp_out",
        "the header parser classifies the block as a snatpool object"
    );
    s.eval(
            "::scf::load_string {ltm snatpool /Common/sp_out {\nmembers { /Common/10.0.5.1 /Common/10.0.5.2 }\n}}",
        )
        .expect("load snatpool configuration");

    assert_eq!(
        s.eval("::scf::list_snatpools").unwrap(),
        "/Common/sp_out",
        "the parsed snatpool object must be stored, not discarded"
    );
    assert_eq!(
        s.eval("::scf::snatpool_members /Common/sp_out").unwrap(),
        "/Common/10.0.5.1 /Common/10.0.5.2",
        "the members the parser walks must be readable back"
    );
    // Resolves by short name through `_resolve_name`, exactly like a pool.
    assert_eq!(
        s.eval("::scf::snatpool_members sp_out").unwrap(),
        "/Common/10.0.5.1 /Common/10.0.5.2",
        "short-name resolution must work for snatpools as it does for pools"
    );
    // The `snatpool` name a virtual server records (`_parse_virtual`
    // already stores it under the `snatpool` key) now resolves to a
    // stored object through the same accessor.
    assert_eq!(
            s.eval("::scf::snatpool_members [lindex {destination /Common/10.0.0.1:80 snatpool /Common/sp_out} end]")
                .unwrap(),
            "/Common/10.0.5.1 /Common/10.0.5.2",
            "the name a VS record carries must resolve to the stored snatpool"
        );
    // An unknown name still answers empty rather than erroring.
    assert_eq!(s.eval("::scf::snatpool_members nope").unwrap(), "");
    // `reset` clears the new array with the rest.
    s.eval("::scf::reset").unwrap();
    assert_eq!(
        s.eval("::scf::list_snatpools").unwrap(),
        "",
        "reset must clear the snatpool table"
    );
}

/// TMM's word-form boolean operators (`and` / `or` / `not`). Plain Tcl has
/// no such operators — every oracle from 8.4 to 9.1 rejects `expr {1 and
/// 1}` ("syntax error … extra tokens" on 8.4, "invalid bareword" on 8.5+)
/// — so an iRule using them reached a bare `expr` and died. They are
/// rewritten to the plain-Tcl operators the repository's own F5 dialect
/// model says they are equivalent to: `or` carries `||`'s binding power
/// and `and` carries `&&`'s (`F5_TCL_PRECEDENCE_ROWS` in
/// `rust/tcl-dialect/src/model/expr_grammar.rs`), both short-circuit
/// (`rust/tcl-syntax/src/expr/eval.rs` runs `WordAnd`/`WordOr` through the
/// `And`/`Or` arms), and `not` is prefix unary at the shared `UNARY_BP`
/// like `!` (`unaryop_from_text` in `rust/tcl-syntax/src/expr/parser.rs`).
///
/// Each assertion below is written so a naive rewrite — turning the words
/// into helper-proc calls — would fail it: proc arguments are evaluated
/// eagerly, which destroys the short-circuit, and a proc call has no
/// binding power at all.
#[test]
fn tmm_word_boolean_operators_are_rewritten_to_their_tcl_equivalents() {
    let mut s = LiveSession::new(&lib_dir()).expect("session");

    // word_booleans_evaluate: the bare forms answer at all. Under a plain
    // `expr` each of these is a syntax error.
    assert_eq!(s.eval("expr {1 and 1}").unwrap(), "1");
    assert_eq!(s.eval("expr {1 and 0}").unwrap(), "0");
    assert_eq!(s.eval("expr {0 or 1}").unwrap(), "1");
    assert_eq!(s.eval("expr {0 or 0}").unwrap(), "0");
    assert_eq!(s.eval("expr {not 0}").unwrap(), "1");
    assert_eq!(s.eval("expr {not 1}").unwrap(), "0");

    // and_binds_tighter_than_or: `1 or 0 and 0` is `1 || (0 && 0)` = 1.
    // If `and` were the looser of the two it would group as
    // `(1 || 0) && 0` = 0, so this cell discriminates the two orderings.
    assert_eq!(
        s.eval("expr {1 or 0 and 0}").unwrap(),
        "1",
        "and must bind tighter than or, as && does against ||"
    );
    assert_eq!(
        s.eval("expr {0 and 0 or 1}").unwrap(),
        "1",
        "and must bind tighter than or, as && does against ||"
    );

    // not_is_prefix_unary: `not 0 and 0` is `(!0) && 0` = 0. If `not`
    // bound looser than `and` it would be `!(0 && 0)` = 1.
    assert_eq!(
        s.eval("expr {not 0 and 0}").unwrap(),
        "0",
        "not must be prefix unary, binding tighter than and"
    );

    // word_booleans_short_circuit: the right operand must not be
    // evaluated when the left decides the answer. A helper-proc rewrite
    // (`[_or $a $b]`) evaluates both arguments before the proc runs and
    // fails both of these.
    s.eval("set ::sc_probe 0").unwrap();
    assert_eq!(s.eval("expr {1 or [incr ::sc_probe]}").unwrap(), "1");
    assert_eq!(
        s.eval("set ::sc_probe").unwrap(),
        "0",
        "or must short-circuit: the right operand ran"
    );
    s.eval("set ::sc_probe 0").unwrap();
    assert_eq!(s.eval("expr {0 and [incr ::sc_probe]}").unwrap(), "0");
    assert_eq!(
        s.eval("set ::sc_probe").unwrap(),
        "0",
        "and must short-circuit: the right operand ran"
    );
    // …and the operand IS evaluated when the left does not decide it.
    s.eval("set ::sc_probe 0").unwrap();
    assert_eq!(s.eval("expr {1 and [incr ::sc_probe]}").unwrap(), "1");
    assert_eq!(
        s.eval("set ::sc_probe").unwrap(),
        "1",
        "and must still evaluate the right operand when the left is true"
    );

    // word_booleans_compose_with_the_string_operators: the load-time
    // source rewrite has to handle both families in one condition. The
    // `not` operand is parenthesised because an unparenthesised one
    // would be the refused unmeasured grouping below.
    scenario(&mut s);
    s.eval("::orch::add_pool api_pool {10.0.1.1:8080}").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [HTTP::host] eq \"api.example.com\" and not ([HTTP::uri] starts_with \"/skip\") } {\n    pool api_pool\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host api.example.com -uri /v1/users")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "api_pool",
        "an `and`/`not` guard in an iRule must evaluate, not raise"
    );

    // FP-guard: the same iRule must NOT select when the `not` arm is false.
    scenario(&mut s);
    s.eval("::orch::add_pool api_pool {10.0.1.1:8080}").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  if { [HTTP::host] eq \"api.example.com\" and not ([HTTP::uri] starts_with \"/skip\") } {\n    pool api_pool\n  }\n}",
        )
        .unwrap();
    s.run_http_request("-host api.example.com -uri /skip/me")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "",
        "the `not` arm must actually gate the selection"
    );

    // word_boundaries_are_respected: the operator spellings must only be
    // recognised as whole tokens. A bare substring rewrite would maul an
    // identifier containing `and`/`or`/`not` and a quoted literal.
    s.eval("set ::android 7").unwrap();
    assert_eq!(
        s.eval("expr {$android + 1}").unwrap(),
        "8",
        "a variable whose name merely contains `and` must be left alone"
    );
    assert_eq!(
        s.eval("expr {\"a and b\" eq \"a and b\"}").unwrap(),
        "1",
        "`and` inside a quoted literal is not an operator"
    );

    unmeasured_unary_grouping_is_refused(&mut s);
}

/// The load-time source rewrite (`rewrite_irule_source`) must only touch
/// expression arguments in command positions, including `for`'s second
/// argument. Quoted data, braced data and comments stay unchanged.
/// Each negative assertion has a positive control for the rewriter.
#[test]
fn irule_source_rewrite_only_touches_command_positions() {
    let mut s = LiveSession::new(&lib_dir()).expect("session");

    // positive control: a real command-position condition IS rewritten.
    let cmd_position = "when HTTP_REQUEST {\n    if {1 and 0} { pool a }\n}";
    assert!(
        rewrite(&mut s, cmd_position).contains("1 && 0"),
        "the rewriter must still rewrite a genuine `if` condition"
    );

    // quoted_data_is_not_a_command: `if` inside a quoted word is data.
    let quoted = "when HTTP_REQUEST {\n    set message \"if {1 and 0}\"\n}";
    assert_eq!(
        rewrite(&mut s, quoted),
        quoted,
        "a quoted string is data, not a command position"
    );

    // braced_data_is_not_a_command: nor is a braced literal argument to a
    // command that takes no script there.
    let braced = "when HTTP_REQUEST {\n    set s {expr {1 and 0}}\n}";
    assert_eq!(
        rewrite(&mut s, braced),
        braced,
        "a braced data word is not a script body"
    );

    // comments_are_not_commands.
    let commented = "when HTTP_REQUEST {\n    # if {1 and 0} explains the rule\n    set x 1\n}";
    assert_eq!(
        rewrite(&mut s, commented),
        commented,
        "a comment is not a command position"
    );

    // for_test_is_the_second_argument: `for` reaches Tcl's builtin, whose
    // test expression it evaluates internally, so the word operators in it
    // must be rewritten at source level (an `::for` proc override is not
    // an option — it breaks break/continue/return propagation, which is
    // why `install` only wraps `::expr`).
    let for_loop =
        "when HTTP_REQUEST {\n    for {set i 0} {$i < 3 and $ready} {incr i} { incr n }\n}";
    let rewritten_for = rewrite(&mut s, for_loop);
    assert!(
        rewritten_for.contains("$i < 3 && $ready"),
        "`for`'s test expression must be rewritten: {rewritten_for}"
    );
    assert!(
        rewritten_for.contains("{set i 0}"),
        "`for`'s initialiser must be left alone: {rewritten_for}"
    );

    // …and end to end, over the real load path. Note what this can and
    // cannot prove: the in-process VM compiles an iRule under the F5
    // dialect and evaluates `if` / `while` / `for` conditions with its own
    // expression engine, which already knows the word operators — probing
    // the session shows `if {1 and 0}` and `if {"abc" starts_with "a"}`
    // answering correctly even with `rewrite_irule_source` stubbed out to
    // return its argument. So a passing pool selection here is a smoke
    // check that the rewritten source still compiles and runs, *not*
    // evidence that the rewrite happened; the string assertions above are
    // what bite. The logged datum is the exception — the old regexp
    // rewrite really did maul it, so that assertion is a live guard.
    scenario(&mut s);
    s.eval("::orch::add_pool api_pool {10.0.1.1:8080}").unwrap();
    s.load_irule(
            "when HTTP_REQUEST {\n  set ready 1\n  set n 0\n  for {set i 0} {$i < 3 and $ready} {incr i} {\n    incr n\n  }\n  set message \"if {1 and 0}\"\n  log local0. $message\n  if { $n == 3 } { pool api_pool }\n}",
        )
        .unwrap();
    s.run_http_request("-host api.example.com -uri /v1/users")
        .unwrap();
    assert_eq!(
        s.pool_selected().unwrap(),
        "api_pool",
        "the rewritten source must still compile and run its three iterations"
    );
    let logs = s.logs().unwrap();
    assert!(
        logs.contains("if {1 and 0}"),
        "the logged datum must not have been rewritten: {logs}"
    );
}

#[test]
fn missing_lib_dir_errors() {
    match LiveSession::new(Path::new("/no/such/dir")) {
        Err(SessionError::MissingLib(_)) => {}
        Err(other) => panic!("wrong error: {other}"),
        Ok(_) => panic!("expected a MissingLib error"),
    }
}
