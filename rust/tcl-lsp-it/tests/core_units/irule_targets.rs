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
//! Checks that depend on the BIG-IP release and on the module that owns the
//! iRule.

use tcl_cli_support::diagnostics::{IruleTarget, irule_source_report_for};
use tcl_core_types::{DiagCode, Severity};
use tcl_ide_diagnostics::diagnostic_policy::{Finding, Policy};
use tcl_registry::f5::IruleModule;

const MEASURED: Option<&str> = Some("21.1.0.1");
const GTM: Option<IruleModule> = Some(IruleModule::Gtm);
const LTM: Option<IruleModule> = Some(IruleModule::Ltm);

fn findings(
    source: &str,
    bigip_version: Option<&str>,
    module: Option<IruleModule>,
    code: DiagCode,
) -> Vec<Finding> {
    super::install_surfaces();
    let target = IruleTarget {
        bigip_version,
        module,
    };
    irule_source_report_for(source, None, target, &Policy::default(), true, true)
        .iter()
        .map(|(finding, _)| finding.clone())
        .filter(|finding| finding.code == code)
        .collect()
}

#[test]
fn a_rule_init_call_measured_to_fail_is_reported_for_that_release_and_form() {
    let check = |command: &str, version| {
        let source = format!("when RULE_INIT {{ {command} }}");
        findings(&source, version, None, DiagCode::Irule1001)
    };
    let fails = "fails in RULE_INIT at runtime";
    let warned = "with mcpd warning 'command is not valid in RULE_INIT (RULE_INIT)'";
    let silent = "without an mcpd warning";
    for (command, load) in [
        ("HTTP::uri", warned),
        ("HTTP::status", warned),
        ("HTTP::respond 200 content {lab}", warned),
        ("HTTP::collect 4", warned),
        ("TCP::collect 4", silent),
        ("TCP::payload", silent),
    ] {
        let found = check(command, MEASURED);
        let [finding] = found.as_slice() else {
            panic!("{command}: {found:?}");
        };
        assert_eq!(finding.severity, Severity::Warning, "{command}");
        assert!(finding.message.contains(load), "{}", finding.message);
        assert!(finding.message.contains(fails), "{}", finding.message);
        for version in [None, Some("14.1.0")] {
            let found = check(command, version);
            assert!(
                found.iter().all(|finding| !finding.message.contains(fails)),
                "{command} at {version:?}: {found:?}"
            );
        }
    }
    assert!(check("set x 1; set x", MEASURED).is_empty());
    let other_form = check("HTTP::respond 200 content other", MEASURED);
    assert!(
        other_form
            .iter()
            .all(|finding| !finding.message.contains(fails))
    );
}

#[test]
fn a_dns_name_command_measured_to_fail_is_reported_in_a_gtm_rule() {
    let source = "when LB_SELECTED {\n    log local0. [DNS::question name]\n    log local0. [DNS::rrname]\n}\n";
    let runtime = |version, module| {
        findings(source, version, module, DiagCode::Irule1001)
            .into_iter()
            .filter(|finding| finding.message.contains("fails at runtime in LB_SELECTED"))
            .map(|finding| source[finding.span.as_range()].to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(runtime(MEASURED, GTM), ["DNS::question"]);
    for (version, module) in [(MEASURED, LTM), (MEASURED, None), (None, GTM)] {
        assert!(
            runtime(version, module).is_empty(),
            "{version:?} {module:?}"
        );
    }
}

#[test]
fn a_gtm_name_matched_by_a_wildcard_pattern_is_followed_through_copies() {
    let source = r"when DNS_REQUEST {
    if {[DNS::question name] matches_regex {^api.example.com$}} {}
    regexp {^api.example.com$} [DNS::rrname]
    set name [DNS::question name]
    set copy $name
    if {$copy matches_regex {^api.example.com$}} {}
    regexp {^api.example.com$} $copy
    regexp {^api.example.com$} [wideip name]
}
when LB_SELECTED {
    regexp {^api.example.com$} [DNS::rrname]
    regexp {^api.example.com$} [DNS::question name]
}
when HTTP_REQUEST { regexp {^api.example.com$} [DNS::rrname] }
";
    let found = |version, module| findings(source, version, module, DiagCode::W316);
    let dots = found(MEASURED, GTM);
    assert_eq!(dots.len(), 10, "{dots:?}");
    assert!(dots.iter().all(|dot| &source[dot.span.as_range()] == "."));
    for (version, module) in [
        (None, GTM),
        (Some("21.1.0.0"), GTM),
        (MEASURED, LTM),
        (MEASURED, None),
    ] {
        assert!(found(version, module).is_empty(), "{version:?} {module:?}");
    }
}

/// #2713
#[test]
fn an_expression_function_measured_to_fail_is_reported_per_module() {
    let source = "when DNS_REQUEST {\n    set x [expr {sin(1) + ceil(1.5) + abs(-1)}]\n}\n";
    let names = |version, module| {
        findings(source, version, module, DiagCode::W123)
            .into_iter()
            .map(|finding| source[finding.span.as_range()].to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(MEASURED, None), ["sin", "ceil"]);
    assert_eq!(names(MEASURED, LTM), ["sin", "ceil"]);
    assert_eq!(names(MEASURED, GTM), ["sin"]);
    assert!(names(Some("17.1.0"), LTM).is_empty());
    assert!(names(None, None).is_empty());
}

#[test]
fn decoded_path_advice_is_for_ltm_rules() {
    let source =
        "when HTTP_REQUEST {\n    if {[URI::decode [HTTP::path]] eq {/api/health}} {return}\n}\n";
    let refined = |module| {
        let found = findings(source, MEASURED, module, DiagCode::Irule3102);
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].message.contains("decoding kept dot segments")
    };
    assert!(refined(None) && refined(LTM));
    assert!(!refined(GTM));
}

#[test]
fn an_expression_function_that_tcl_does_not_have_is_reported_in_an_irule() {
    let source = "when HTTP_REQUEST {\n    set a [expr {NoSuch() + set(1) + abs(-1) + rand()}]\n    if {[HTTP::uri] eq {} && other(3)} {}\n}\n";
    for module in [None, LTM, GTM] {
        for version in [None, Some("17.1.0"), MEASURED] {
            let found = findings(source, version, module, DiagCode::W123);
            let names: Vec<_> = found
                .iter()
                .map(|finding| &source[finding.span.as_range()])
                .collect();
            assert_eq!(names, ["NoSuch", "set", "other"], "{version:?} {module:?}");
            assert!(
                found[0]
                    .message
                    .starts_with("Unknown expression math function 'NoSuch'.")
            );
            assert_eq!(
                found[0].message.contains("during rule load"),
                version == MEASURED && module != GTM,
                "{}",
                found[0].message
            );
        }
    }
}

#[test]
fn a_function_after_a_measured_failure_is_still_reported() {
    let handler = "when LB_SELECTED {\n    if {sin(0.0) == 0.0} { set value true }\n    set value [expr {set(1)}]\n    set value [expr {some_other_math_function(1)}]\n}\n";
    for (version, module, expected) in [
        (
            MEASURED,
            GTM,
            &["sin", "set", "some_other_math_function"][..],
        ),
        (
            MEASURED,
            LTM,
            &["sin", "set", "some_other_math_function"][..],
        ),
        (
            Some("17.1.0"),
            GTM,
            &["set", "some_other_math_function"][..],
        ),
    ] {
        for before in ["", "proc helper {} { set value 1 }\n"] {
            let source = format!("{before}{handler}");
            let found = findings(&source, version, module, DiagCode::W123);
            let names: Vec<_> = found
                .iter()
                .map(|finding| &source[finding.span.as_range()])
                .collect();
            assert_eq!(names, expected, "{version:?} {module:?} {before}");
        }
    }
}

#[test]
fn the_normalised_form_is_advised_only_where_the_release_has_it() {
    let source = "when HTTP_REQUEST {\n    set q [URI::query [HTTP::path -normalized]]\n    set p [HTTP::path]\n    pool $p\n}\n";
    for (version, expected) in [
        (Some("12.0.0"), 0),
        (Some("12.1.0"), 1),
        (MEASURED, 1),
        (None, 1),
    ] {
        for code in [DiagCode::Irule3102, DiagCode::Irule3103] {
            let found = findings(source, version, LTM, code);
            assert_eq!(found.len(), expected, "{version:?}: {found:?}");
        }
    }
}

#[test]
fn a_gtm_command_is_known() {
    let source = "when DNS_REQUEST {\n    if {[wideip name] ends_with {.com} && [DNS::rrtype] eq {A}} {\n        ttl 60\n        cname [DNS::rrname]\n    } else {\n        host 192.0.2.10 80\n    }\n}\nwhen LB_SELECTED { log local0. [DNS::rrname] }\n";
    for version in [None, MEASURED] {
        for code in [DiagCode::W123, DiagCode::Irule1001] {
            let found = findings(source, version, GTM, code);
            assert!(found.is_empty(), "{version:?}: {found:?}");
        }
    }
}

#[test]
fn a_scan_finds_a_suppression_inside_an_event_body() {
    super::install_surfaces();
    let source = "when HTTP_REQUEST {\n    if {1} {\n        # noqa: IRULE3103\n        set p [HTTP::uri]\n    }\n}\n";
    let dialect = tcl_cli_support::environment::profile_for_dialect("f5-irules");
    let directives = tcl_ide_diagnostics::diagnostic_policy::Directives::scan(source, dialect);
    assert!(
        directives
            .lines()
            .get(&3)
            .is_some_and(|codes| codes.contains("IRULE3103")),
        "{:?}",
        directives.lines()
    );
}
