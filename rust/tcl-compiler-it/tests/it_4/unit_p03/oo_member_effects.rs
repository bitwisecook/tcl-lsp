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

//! Moved from `tcl-compiler/src/analyser/oo/tests/member_effects.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

// TP, full pipeline: the fold carries across definition blocks — the
// oracle transcript verbatim (tclsh 9.0.4 and 8.6.16, byte-identical):
//   oo::class create C { filter a; filter b } → info class filters → a b
//   oo::define C { filter -set x }            →                    → x
//   oo::define C { filter -clear }            →                    → (empty)
#[test]
fn filter_slot_folds_across_oo_define_blocks() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    let r = a.analyse(
        "oo::class create ::C { filter a\nfilter b }\n\
             oo::define ::C { filter -set x }\n",
        "tcl9.0",
    );
    let c = r.all_classes.get("::C").expect("::C recorded");
    assert_eq!(c.filters, vec!["x"]);

    let mut a2 = Analyser::new();
    let r2 = a2.analyse(
        "oo::class create ::C { filter a\nfilter b }\n\
             oo::define ::C { filter -append c }\n",
        "tcl9.0",
    );
    let c2 = r2.all_classes.get("::C").expect("::C recorded");
    assert_eq!(c2.filters, vec!["a", "b", "c"]);
}

// The class-object side folds through the same slot spec: `self filter`
// appends across calls, and never leaks into the instance slot.
#[test]
fn class_side_filter_slot_folds_and_stays_sided() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    let r = a.analyse(
        "oo::class create ::C { self { filter a }\nself { filter b } }\n",
        "tcl9.0",
    );
    let c = r.all_classes.get("::C").expect("::C recorded");
    assert_eq!(c.class_filters, vec!["a", "b"]);
    assert_eq!(c.filters, [] as [std::string::String; 0]);
}

#[test]
fn method_visibility_option_is_profile_gated_without_old_layout_reinterpretation() {
    crate::install_surfaces();
    let src = "oo::class create C { method internal -private {} { return ok } }";
    let mut analyser = Analyser::new();
    let tcl86 = analyser.analyse(src, "tcl8.6").clone();
    assert!(
        tcl86
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_str() == "W002"),
        "Tcl 8.6 must diagnose the Tcl 9 method option: {:?}",
        tcl86.diagnostics
    );
    assert!(
        tcl86
            .all_classes
            .get("::C")
            .is_none_or(|class| !class.methods.contains_key("internal")),
        "the invalid Tcl 8.6 member must not be reinterpreted using a shifted layout"
    );

    let mut analyser = Analyser::new();
    let tcl90 = analyser.analyse(src, "tcl9.0").clone();
    assert_eq!(
        tcl90.all_classes["::C"].methods["internal"].visibility,
        "private"
    );
}

/// `property` is a 9.0 `TclOO` member: under 8.6 it is flagged
/// disabled-in-dialect (W002), but from 9.0 on it is accepted silently.
///
/// Either way the member is **recorded** — reporting "this needs Tcl
/// 9.0" must not also break go-to-definition, references, rename, and
/// document symbols over the code the user wrote, and the whole-command
/// W002 behaves the same way (it reports a dialect-unavailable command
/// while the analyser goes on modelling the call).
#[test]
fn property_member_is_gated_to_9_0() {
    crate::install_surfaces();
    let src = "oo::class create C {\n    property color\n}\n";
    let mut a86 = Analyser::new();
    let r86 = a86.analyse(src, "tcl8.6");
    assert!(
        r86.diagnostics
            .iter()
            .any(|d| d.code == tcl_core_types::DiagCode::W002),
        "property should be W002 under 8.6",
    );
    assert!(
        r86.all_classes
            .get("::C")
            .is_some_and(|c| c.properties.contains_key("color")),
        "the member is still recorded, so editor features keep working",
    );

    let mut a90 = Analyser::new();
    let r90 = a90.analyse(src, "tcl9.0");
    assert!(
        !r90.diagnostics
            .iter()
            .any(|d| d.code == tcl_core_types::DiagCode::W002),
        "property is available in 9.0",
    );
    assert!(
        r90.all_classes
            .get("::C")
            .is_some_and(|c| c.properties.contains_key("color")),
        "9.0 records the property",
    );
}

/// A configurable class answers `configure` for its properties, so that
/// generated accessor is folded into its known methods even though no
/// `method` body defines it.  `cget` is **not** generated
/// (`configurable.n` documents none in 9.0 or 9.1), so it must not be.
#[test]
fn configurable_class_knows_configure_but_not_cget() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    let r = a
        .analyse(
            "oo::configurable create C {\n    property color\n}\n",
            "tcl9.0",
        )
        .clone();
    let known = r.class_hierarchy().known_methods(
        Some(
            tcl_registry::model::ingress::static_context_for("tcl9.0")
                .commands()
                .facts(),
        ),
        "::C",
    );
    assert!(known.contains(&"configure".to_owned()), "{known:?}");
    assert!(!known.contains(&"cget".to_owned()), "{known:?}");
}
