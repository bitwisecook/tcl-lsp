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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/native_autoload_source.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::AnalysisResult;

use tcl_core_types::NameBytes;

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::*;

const BROWSER_SOURCE: &str = "source lib/helpers.tcl\n\nproc run {} {\n    puts [greet_helper world]\n    puts [mypkg_autoloaded]\n}\n";
const BROWSER_CHILD: &str = "proc greet_helper {who} {\n    return \"hi $who\"\n}\n";

fn suffix(source: &str, child_source: &str, dialect: &str) -> AnalysisResult {
    let prefix = Analyser::new().analyse(source, dialect);
    let load =
        tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
            source, &prefix, 0,
        )
        .expect("actual source Registry role at this first original vector");
    let point = load.source_point_entry(&prefix).unwrap();
    let child = Analyser::new()
        .analyse_with_source_point_entry(child_source, dialect, &point)
        .unwrap();
    let regions = load
        .conditional_continuation(&prefix, &child)
        .unwrap()
        .source_regions(&prefix, &child)
        .unwrap();
    assert_eq!(regions.regions().len(), 1);
    let suffix = Analyser::new()
        .analyse_source_region(&regions.regions()[0], &prefix, &child)
        .unwrap();
    assert!(
        regions
            .normal_outcome()
            .unwrap()
            .single_source_cut_survey(&prefix, &[&child, &suffix])
            .is_some()
    );
    suffix
}

fn at(source: &str, name: &str) -> u32 {
    u32::try_from(source.rfind(name).unwrap() + 2).unwrap()
}

fn assert_browser_source_obligations(advice: &OriginalNativeDeferredAutoloadAdvice) {
    for obligation in [
        OriginalNativeDeferredAutoloadObligation::BodyEntry,
        OriginalNativeDeferredAutoloadObligation::ActualLookup,
        OriginalNativeDeferredAutoloadObligation::ObserverApplicability,
        OriginalNativeDeferredAutoloadObligation::DeferredReachability,
        OriginalNativeDeferredAutoloadObligation::UnknownEarlierMutation,
    ] {
        assert!(advice.obligations().contains(&obligation));
    }
    assert!(advice.uncertain_operations().iter().any(|operation| {
        operation
            .first()
            .is_some_and(|head| &BROWSER_SOURCE[head.span().as_range()] == "greet_helper")
    }));
}

#[test]
fn deferred_autoload_source_keeps_real_browser_cut_and_uncertain_prefix() {
    crate::install_surfaces();
    let analysis = suffix(BROWSER_SOURCE, BROWSER_CHILD, "tcl8.6");
    let realm = analysis.retained_command_realm().unwrap();
    let position = at(BROWSER_SOURCE, "mypkg_autoloaded");
    let head = u32::try_from(BROWSER_SOURCE.rfind("mypkg_autoloaded").unwrap()).unwrap();
    let before = realm.invocation_at_source("", head);
    let advice = source_native_deferred_autoload_advice_at(BROWSER_SOURCE, &analysis, position)
        .expect("first conditional external-source request under the genuine Browser cut");
    assert_eq!(advice.name().bytes(), b"mypkg_autoloaded");
    assert_eq!(advice.candidates(), [NameBytes::from("mypkg_autoloaded")]);
    assert!(advice.is_for_analysis(&analysis));
    assert_eq!(
        advice
            .caller_declaration(&analysis)
            .unwrap()
            .declaration_site()
            .offset,
        u32::try_from(BROWSER_SOURCE.find("proc run").unwrap()).unwrap()
    );
    assert_browser_source_obligations(&advice);
    assert!(analysis.original_completed_command_world().is_none());
    assert_eq!(before, realm.invocation_at_source("", head));
    assert!(!before.unobserved_native_dispatch());
    let repeated =
        source_native_deferred_autoload_advice_at(BROWSER_SOURCE, &analysis, position).unwrap();
    assert_eq!(
        advice, repeated,
        "fresh source tapes retain the same nominal owner and graph"
    );
    let foreign = suffix(BROWSER_SOURCE, BROWSER_CHILD, "tcl8.6");
    assert!(!advice.is_for_analysis(&foreign));
    assert_ne!(
        advice,
        source_native_deferred_autoload_advice_at(BROWSER_SOURCE, &foreign, position).unwrap()
    );
    assert!(
        source_native_deferred_autoload_advice_at(
            &(BROWSER_SOURCE.to_owned() + "\n"),
            &analysis,
            position
        )
        .is_none()
    );
    assert!(
        source_native_deferred_autoload_advice_at(
            BROWSER_SOURCE,
            &analysis,
            at(BROWSER_SOURCE, "world")
        )
        .is_none()
    );
    let external = Analyser::new().analyse("proc mypkg_autoloaded {} {return LIBRARY}", "tcl8.6");
    let declaration = external.original_procedure_declarations().next().unwrap();
    assert_eq!(
        advice.matching_external_source_slots(
            analysis.resolved_registry().unwrap(),
            [(declaration.name().slot(), declaration.name().policy(), 1_u8)]
        ),
        Some(vec![1])
    );
}

#[test]
fn deferred_autoload_parent_prefix_transport_preserves_real_unknown_and_mutation_refusals() {
    crate::install_surfaces();
    let controls = [
        (
            "set first [mystery]; set second [mypkg_autoloaded]",
            BROWSER_CHILD,
        ),
        (
            "set first [greet_helper world]; set second [mypkg_autoloaded]",
            "proc greet_helper {who} {rename mypkg_autoloaded moved}",
        ),
        (
            "set first [greet_helper world]; set second [mypkg_autoloaded]",
            "proc greet_helper {who} {return [unknown]}",
        ),
        (
            "set first [greet_helper world]; rename greet_helper mypkg_autoloaded; set second [mypkg_autoloaded]",
            BROWSER_CHILD,
        ),
    ];
    for (body, child) in controls {
        let source = format!("source lib/helpers.tcl; proc run {{}} {{{body}}}");
        let analysis = suffix(&source, child, "tcl8.6");
        assert!(
            source_native_deferred_autoload_advice_at(
                &source,
                &analysis,
                at(&source, "mypkg_autoloaded")
            )
            .is_none(),
            "unavailable real prefix stays terminal: {body}"
        );
    }
}

#[test]
fn deferred_autoload_channel_envelope_keeps_unknown_script_dynamic_and_occupied_prefixes_terminal()
{
    crate::install_surfaces();
    for body in [
        "puts [mystery]; puts [mypkg_autoloaded]",
        "eval $script; puts [mypkg_autoloaded]",
        "$callback; puts [mypkg_autoloaded]",
        "puts $channel DATA; puts [mypkg_autoloaded]",
        "puts -nonewline DATA; puts [mypkg_autoloaded]",
        "puts {*}$args; puts [mypkg_autoloaded]",
        "rename greet_helper mypkg_autoloaded; puts [mypkg_autoloaded]",
    ] {
        let source =
            format!("source lib/helpers.tcl; proc run {{script callback channel args}} {{{body}}}");
        let analysis = suffix(&source, BROWSER_CHILD, "tcl8.6");
        assert!(
            source_native_deferred_autoload_advice_at(
                &source,
                &analysis,
                at(&source, "mypkg_autoloaded")
            )
            .is_none(),
            "unowned callback/input remains terminal: {body}"
        );
    }
}

#[test]
fn deferred_autoload_source_keeps_real_declaring_namespace_and_release_policy() {
    crate::install_surfaces();
    let source = "source lib/helpers.tcl; proc ::ns::run {} {puts [mypkg_autoloaded]}";
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = version.dialect_profile_name();
        let analysis = suffix(source, "namespace eval ::ns {}", dialect);
        let advice = source_native_deferred_autoload_advice_at(
            source,
            &analysis,
            at(source, "mypkg_autoloaded"),
        )
        .expect("actual declared source namespace without an entered Native frame");
        assert_eq!(
            advice.candidates(),
            [
                NameBytes::from("::ns::mypkg_autoloaded"),
                NameBytes::from("mypkg_autoloaded")
            ]
        );
        assert!(advice.is_for_analysis(&analysis));
        assert_eq!(
            advice.name().policy().string_protocol(),
            tcl_syntax::native_string::NativeStringProtocol::C(version)
        );
    }
}

#[test]
fn deferred_autoload_source_refuses_unknown_mutating_and_dynamic_body_horizons() {
    crate::install_surfaces();
    let cases = [
        (
            "puts [mystery]; puts [mypkg_autoloaded]",
            "mypkg_autoloaded",
        ),
        (
            "proc mypkg_autoloaded {} {}; puts [mypkg_autoloaded]",
            "mypkg_autoloaded",
        ),
        (
            "rename greet_helper mypkg_autoloaded; puts [mypkg_autoloaded]",
            "mypkg_autoloaded",
        ),
        (
            "rename greet_helper mypkg_autoloaded; rename mypkg_autoloaded {}; puts [mypkg_autoloaded]",
            "mypkg_autoloaded",
        ),
        ("puts [return VALUE]", "return"),
        ("puts [$name]", "$name"),
        ("puts [mypkg_autoloaded $name]", "mypkg_autoloaded"),
        ("puts [mypkg_autoloaded {*}{arg}]", "mypkg_autoloaded"),
        (
            "namespace eval $name {mypkg_autoloaded}",
            "mypkg_autoloaded",
        ),
    ];
    for (body, name) in cases {
        let source = format!("source lib/helpers.tcl; proc run {{name}} {{{body}}}");
        let analysis = suffix(&source, BROWSER_CHILD, "tcl8.6");
        assert!(
            analysis
                .original_procedure_declarations()
                .any(|declaration| declaration.declaration_site().offset
                    == u32::try_from(source.find("proc run").unwrap()).unwrap())
        );
        assert!(
            source_native_deferred_autoload_advice_at(&source, &analysis, at(&source, name))
                .is_none(),
            "unclosed or occupied body horizon: {body}"
        );
    }
    for child in [
        "proc greet_helper {who} {rename mypkg_autoloaded moved}",
        "proc greet_helper {who} {mystery}",
        "proc greet_helper {who} {return [unknown]}",
    ] {
        let analysis = suffix(BROWSER_SOURCE, child, "tcl8.6");
        assert!(
            source_native_deferred_autoload_advice_at(
                BROWSER_SOURCE,
                &analysis,
                at(BROWSER_SOURCE, "mypkg_autoloaded")
            )
            .is_none(),
            "a source procedure name alone cannot prove its lookup effects: {child}"
        );
    }
}

#[test]
fn deferred_autoload_source_refuses_genuine_child_occupants_and_foreign_context() {
    crate::install_surfaces();
    let child = "proc greet_helper {who} {return $who}; proc mypkg_autoloaded {} {}";
    let analysis = suffix(BROWSER_SOURCE, child, "tcl8.6");
    assert!(analysis.original_completed_command_world().is_none());
    assert!(
        source_native_deferred_autoload_advice_at(
            BROWSER_SOURCE,
            &analysis,
            at(BROWSER_SOURCE, "mypkg_autoloaded")
        )
        .is_none()
    );
    let symbolic = Analyser::new().analyse(BROWSER_SOURCE, "tcl");
    assert!(
        source_native_deferred_autoload_advice_at(
            BROWSER_SOURCE,
            &symbolic,
            at(BROWSER_SOURCE, "mypkg_autoloaded")
        )
        .is_none()
    );
}

#[test]
fn deferred_autoload_source_alias_child_requires_real_continuation() {
    crate::install_surfaces();
    const CHILD: &str = "proc greet_helper {who} {return $who}; interp alias {} mypkg_autoloaded {} greet_helper world";
    let prefix = Analyser::new().analyse(BROWSER_SOURCE, "tcl8.6");
    let load =
        tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
            BROWSER_SOURCE,
            &prefix,
            0,
        )
        .expect("actual source Registry role before the alias child");
    let point = load
        .source_point_entry(&prefix)
        .expect("actual source point");
    let child = Analyser::new()
        .analyse_with_source_point_entry(CHILD, "tcl8.6", &point)
        .expect("actual inherited child input");
    assert_eq!(child.original_procedure_declarations().count(), 1);
    assert_eq!(
        child
            .original_procedure_declarations()
            .next()
            .unwrap()
            .name()
            .slot()
            .simple
            .as_bytes(),
        b"greet_helper",
    );
    assert_eq!(
        child
            .retained_command_realm()
            .unwrap()
            .original_source_image()
            .unwrap()
            .bytes(),
        CHILD.as_bytes(),
    );
    assert!(child.original_completed_command_world().is_none());
    assert!(
        load.conditional_continuation(&prefix, &child).is_none(),
        "this alias child has no genuine closed continuation for a suffix advice request"
    );
}
