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

//! Completion of the method name after the object's own dispatch — `my `,
//! `[self] `, `callback ` — inside a method body (#2602).
//!
//! Oracle, tclsh 8.6.18 and 9.0.4 (identical), from inside a method of a class
//! whose MRO holds `area`, an unexported `Internal` and a mixed-in `fromMix`:
//! `my Internal` / `my fromMix` / `my variable` run; `[self] Internal` and
//! `[self] varname x` answer `unknown method … must be area, destroy,
//! fromMix or probe`; `my nosuch` lists `<cloned>, destroy, eval, … unknown,
//! variable or varname`.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::completion::completions;
use tcl_registry::CommandRegistry;

const SRC: &str = "oo::class create Mix {\n    method fromMix {} { return 1 }\n}\noo::class create Shape {\n    method area {} { return 0 }\n    method Internal {} { return 1 }\n    method go {} { my  }\n    method ext {} { [self]  }\n}\noo::class create Sq {\n    superclass Shape\n    mixin Mix\n    method side {} { return 2 }\n    method inner {} { my ar }\n}\nset q [Sq new]\n$q \nmy \n";

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, dialect).clone()
}

/// Completion labels at `needle` (the `nth` occurrence), `into` characters in.
fn labels_at(src: &str, dialect: &str, needle: &str, nth: usize, into: usize) -> Vec<String> {
    let offset = src.match_indices(needle).nth(nth - 1).unwrap().0 + into;
    let before = &src[..offset];
    let line = u32::try_from(before.matches('\n').count()).unwrap();
    let col = u32::try_from(before.len() - before.rfind('\n').map_or(0, |i| i + 1)).unwrap();
    let analysis = analyse(src, dialect);
    let registry = CommandRegistry::build_default();
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let mut out: Vec<String> =
        completions(src, line, col, &analysis, Some(&registry), None, profile)
            .into_iter()
            .map(|item| item.label)
            .collect();
    out.sort();
    out
}

fn has(labels: &[String], want: &[&str]) -> bool {
    want.iter().all(|w| labels.iter().any(|l| l == w))
}

#[test]
fn my_offers_every_method_of_the_mro_including_unexported_2602() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let labels = labels_at(SRC, dialect, "my  }", 1, 3);
        assert!(
            has(&labels, &["area", "Internal", "go", "ext", "destroy"]),
            "{dialect}: {labels:?}"
        );
        // The registry's built-ins `my` can call, unexported ones included.
        assert!(
            has(
                &labels,
                &["variable", "varname", "eval", "unknown", "<cloned>"]
            ),
            "{dialect}: {labels:?}"
        );
        // Not the command list, and not class-object methods.
        assert!(labels.len() < 40, "{dialect}: {} items", labels.len());
        assert!(!has(&labels, &["new"]), "{dialect}: {labels:?}");
    }
}

#[test]
fn my_in_a_subclass_reaches_inherited_and_mixed_in_methods_2602() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        // `my ar` completes by prefix to the inherited `area`.
        let labels = labels_at(SRC, dialect, "my ar }", 1, 5);
        assert_eq!(labels, vec!["area".to_owned()], "{dialect}");
        // The full list from `Sq` carries `side`, `Internal` and `fromMix`.
        let full = SRC.replace("my ar }", "my  }");
        let labels = labels_at(&full, dialect, "my  }", 2, 3);
        assert!(
            has(
                &labels,
                &["side", "inner", "area", "Internal", "go", "fromMix"]
            ),
            "{dialect}: {labels:?}"
        );
    }
}

#[test]
fn self_receiver_offers_exported_methods_only_2602() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let labels = labels_at(SRC, dialect, "[self]  }", 1, 7);
        assert!(
            has(&labels, &["area", "go", "ext", "destroy"]),
            "{dialect}: {labels:?}"
        );
        for hidden in [
            "Internal", "variable", "varname", "eval", "unknown", "<cloned>",
        ] {
            assert!(
                !labels.iter().any(|l| l == hidden),
                "{dialect}: `[self] {hidden}` is unknown method: {labels:?}"
            );
        }
    }
}

/// Guard: the external `$obj ` completion is unchanged — exported methods
/// across the MRO and `destroy`, no unexported ones.
#[test]
fn object_receiver_completion_is_unchanged_2602() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let labels = labels_at(SRC, dialect, "$q \n", 1, 3);
        assert!(
            has(&labels, &["area", "destroy", "go", "side"]),
            "{dialect}: {labels:?}"
        );
        assert!(
            !has(&labels, &["Internal", "variable"]),
            "{dialect}: {labels:?}"
        );
    }
}

/// Guard: outside a method `my ` is no method dispatch, so no method items.
#[test]
fn my_outside_a_method_offers_no_method_items_2602() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let labels = labels_at(SRC, dialect, "my \n", 1, 3);
        assert!(
            !labels.iter().any(|l| l == "area" || l == "Internal"),
            "{dialect}: {labels:?}"
        );
    }
}

/// An argument position is not a dispatch: `puts my ` offers no methods.
#[test]
fn my_as_an_argument_is_not_a_dispatch_2602() {
    let src =
        "oo::class create C {\n    method area {} { return 0 }\n    method go {} { puts my  }\n}\n";
    let labels = labels_at(src, "tcl9.0", "my  }", 1, 3);
    assert!(!labels.iter().any(|l| l == "area"), "{labels:?}");
}

/// In a class-side body (`self method`) `my` dispatches on the class object:
/// the class's own `self method` members, never the instance methods.
#[test]
fn my_in_a_class_side_method_offers_class_side_members_2602() {
    let src = "oo::class create C {\n    method inst {} { return 1 }\n    self method make {} { return 1 }\n    self method go {} { my  }\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let labels = labels_at(src, dialect, "my  }", 1, 3);
        assert!(has(&labels, &["make", "go"]), "{dialect}: {labels:?}");
        assert!(!has(&labels, &["inst"]), "{dialect}: {labels:?}");
    }
}

/// `callback` builds a command prefix for a method of the current object, so
/// it names the same set `my` does (Tcl 9 / `oo::Helpers::callback`).
#[test]
fn callback_prefix_builder_offers_the_objects_methods_2602() {
    let src = "oo::class create C {\n    method Hidden {} { return 1 }\n    method go {} { after 10 [callback ] }\n}\n";
    let labels = labels_at(src, "tcl9.0", "[callback ]", 1, 10);
    assert!(has(&labels, &["Hidden", "go"]), "{labels:?}");
}
