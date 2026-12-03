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

//! Moved from `tcl-compiler/src/optimiser/closed_consumer.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_runtime_api::closed_native_consumer::ClosedSourceRefusal; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::closed_consumer::*;

const SOURCE: &str = "set x 1\nputs [expr {$x + 1}]\nputs $x\n";

fn profile() -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile()
}

#[test]
fn closed_plan_remains_correspondence_without_a_consumer() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let plan = prepare_closed_source(SOURCE, registry.facts(), profile()).unwrap();
    assert_eq!(plan.source(), SOURCE);
    assert_eq!(plan.rewritten_source(), "set x 1\nputs 2\nputs 1\n");
    assert_eq!(plan.expected_stdout(), b"2\n1\n");
    assert!(plan.accepts_candidate(plan.rewritten_source(), registry.facts()));
    assert!(!plan.accepts_candidate("set x 1\nputs 3\nputs 1\n", registry.facts()));
    // A plan exposes no scope constructor or ordinary Optimisation; the
    // ordinary optimiser reaches the same fold under its own source
    // literal licence (tclsh 8.4.20 to 9.1.0 print `2` and `1` for both).
    let open = tcl_compiler::optimiser::manager::optimise_with_dialect(
        SOURCE,
        registry.facts(),
        Some(profile()),
    );
    let rewritten = tcl_compiler::optimiser::manager::apply_optimisations(SOURCE, &open);
    assert!(rewritten.contains("puts 2") && !rewritten.contains("[expr"));
}

#[test]
fn closed_plan_refuses_unbounded_and_unclassified_expression_effects() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for source in [
        "set x 1\nputs [expr {$x + [incr x]}]\n",
        "set x 1\nputs [expr {rand()}]\n",
        "set x 1\nputs [expr {$x + 1 garbage}]\n",
        "set x 1\nputs [expr {$x + 1; puts 9}]\n",
        "set x 1\nputs [expr {1.0 + $x}]\n",
        "set x 1\nputs [expr {$x / 0}]\n",
        "set x 1\nputs [expr {2 ** 1000000}]\n",
        "set x 1000000\nputs [expr {$x * $x}]\n",
        "set x 01\nputs $x\n",
        "set x 1\nputs [expr {$x + 1}\n",
        "set x 1\nputs {1}suffix\n",
        "set x 1\nunknown_call\nputs $x\n",
        "set x 1\nset command puts\n$command $x\n",
        "set x 1\nrename puts saved_puts\nputs $x\n",
        "set x 1\ntrace add variable x read observe\nputs $x\n",
        "set x 1\nchan push stdout observe\nputs $x\n",
        "set x 1\nreturn $x\n",
    ] {
        assert!(
            prepare_closed_source(source, registry.facts(), profile()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn closed_plan_bounds_source_before_compilation_unit_preparation() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for source in [
        format!("{}1{}", "[".repeat(1024), "]".repeat(1024)),
        format!("puts {}1{}", "{".repeat(10), "}".repeat(10)),
        "puts [set x [set y 1]]".to_owned(),
    ] {
        assert!(matches!(
            prepare_closed_source(&source, registry.facts(), profile()),
            Err(ClosedSourceRefusal::Budget)
        ));
    }
    assert!(matches!(
        prepare_closed_source(
            &"x".repeat(MAX_CLOSED_SOURCE_BYTES + 1),
            registry.facts(),
            profile()
        ),
        Err(ClosedSourceRefusal::Budget)
    ));
}

#[test]
fn closed_plan_retains_the_exact_source_and_registry_semantics() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    let plan = prepare_closed_source(SOURCE, registry.facts(), profile()).unwrap();
    assert!(!plan.accepts_candidate("set x 1\nputs [expr {$x + 2}]\nputs $x\n", registry.facts()));
    registry.insert(tcl_registry::CommandSpec {
        name: "closed_consumer_new_command",
        ..tcl_registry::CommandSpec::DEFAULT
    });
    assert!(!plan.matches_registry(registry.facts()));
    assert!(!plan.accepts_candidate(plan.rewritten_source(), registry.facts()));
}

#[test]
fn preparation_rejects_large_work_before_full_analysis() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(prepare_closed_source(SOURCE, registry.facts(), profile()).is_ok());
    for source in [
        "puts [expr {2 ** 1000000000}]",
        "puts [expr {1 << 1000000000}]",
        "puts [expr {sqrt(1)}]",
        "puts [expr {[unknown_call]}]",
        "unknown_call",
    ] {
        assert!(
            matches!(
                prepare_closed_source(source, registry.facts(), profile()),
                Err(ClosedSourceRefusal::Source)
            ),
            "{source}"
        );
    }
    assert!(matches!(
        prepare_closed_source(
            "puts [expr {1000000 * 1000000}]",
            registry.facts(),
            profile()
        ),
        Err(ClosedSourceRefusal::Budget)
    ));
}
