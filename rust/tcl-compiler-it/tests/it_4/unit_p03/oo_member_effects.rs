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

//! Moved from `tcl-unit/src/analyser/oo/tests/member_effects.rs` (item 264a): these tests read the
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

type Analysis = tcl_diagnostics::analyser::types::AnalysisResult;

/// Analyse `oo::class create ::C` with one definition-body command per line.
fn class_body(body: &str) -> Analysis {
    crate::install_surfaces();
    let source = format!("oo::class create ::C {{\n{body}\n}}\n");
    Analyser::new().analyse(&source, "tcl9.0").clone()
}

macro_rules! class_of {
    ($body:expr) => {
        class_body($body).all_classes["::C"].clone()
    };
}

// Slot defaults and operations: tclOODefineCmds.c 9.0.4, and tclsh 9.0.4.

#[test]
fn a_filter_slot_appends_and_takes_an_operation_only_first() {
    for (body, want) in [
        ("filter log trace", &["log", "trace"][..]),
        ("filter a\nfilter b", &["a", "b"]),
        ("filter a b\nfilter -set x", &["x"]),
        ("filter a b\nfilter -clear", &[]),
        ("filter a\nfilter -prepend b", &["b", "a"]),
        ("filter b a\nfilter -remove b", &["a"]),
        ("filter a -set b", &["a", "-set", "b"]),
        // Tcl rejects the operation, so the slot keeps its value.
        ("filter a\nfilter -bogus x", &["a"]),
    ] {
        let class = class_of!(body);
        assert_eq!(class.filters, want, "{body}");
        assert_eq!(class.class_filters.len(), 0, "{body}");
    }
}

#[test]
fn superclass_and_mixin_slots_replace_unless_told_to_append() {
    for (body, want) in [
        ("superclass ::A ::B", &["::A", "::B"][..]),
        ("superclass ::A\nsuperclass ::B", &["::B"]),
        ("superclass ::B\nsuperclass -append ::A", &["::B", "::A"]),
    ] {
        assert_eq!(class_of!(body).superclasses, want, "{body}");
    }
    for (body, want) in [
        ("mixin -append ::M1 ::M2", &["::M1", "::M2"][..]),
        ("mixin ::M1\nmixin ::M2", &["::M2"]),
    ] {
        assert_eq!(class_of!(body).mixins, want, "{body}");
    }
}

/// A call written before the class drops its superclass or mixin still reaches
/// the inherited method (tclsh 9.0); the same call after it does not.
#[test]
fn a_relation_dropped_later_still_answers_earlier_calls() {
    for (add, drop) in [
        ("superclass -append ::B", "superclass -clear"),
        ("mixin -append ::B", "mixin -remove ::B"),
        ("mixin ::B", "mixin -set"),
    ] {
        let source = format!(
            "oo::class create ::B {{ method b {{}} {{ return b }} }}\n\
             oo::class create ::C\n\
             oo::define ::C {add}\n\
             puts [[::C new] b]\n\
             oo::define ::C {drop}\n\
             puts [[::C new] b]\n"
        );
        crate::install_surfaces();
        let mut analyser = Analyser::new();
        let calls = analyser
            .analyse(&source, "tcl9.0")
            .diagnostics
            .iter()
            .filter(|d| d.code == tcl_core_types::DiagCode::W308)
            .map(|d| source[..d.span.start() as usize].matches('\n').count() + 1)
            .collect::<Vec<_>>();
        assert_eq!(calls, [6], "{add} / {drop}");
    }
}

#[test]
fn a_variable_slot_appends_each_name_once() {
    for (body, want) in [
        ("variable x y", &["x", "y"][..]),
        ("variable funct m\nvariable Pars", &["funct", "m", "Pars"]),
        ("variable a\nvariable a b", &["a", "b"]),
        ("variable a b\nvariable -remove a", &["b"]),
        ("variable a b\nvariable -set c", &["c"]),
    ] {
        assert_eq!(class_of!(body).variables, want, "{body}");
    }
}

/// A braced or quoted name is the variable's literal name, and a method body
/// sees it declared there; a computed name declares nothing readable.
#[test]
fn only_a_literal_variable_name_is_declared_where_it_is_written() {
    let body = "variable {$literal} {${braced}}\nvariable $computed\nmethod m {} {}";
    let analysis = class_body(body);
    let source = format!("oo::class create ::C {{\n{body}\n}}\n");
    let mut scopes = vec![&analysis.global_scope];
    let mut declared = std::collections::BTreeMap::new();
    while let Some(scope) = scopes.pop() {
        scopes.extend(&scope.children);
        for (name, var) in &scope.variables {
            let span = var.definition_span;
            declared.insert(name.clone(), source[span.as_range()].to_owned());
        }
    }
    for name in ["$literal", "${braced}"] {
        assert!(
            declared.get(name).is_some_and(|text| text.contains(name)),
            "{name}: {declared:?}"
        );
    }
    for name in ["literal", "braced", "computed"] {
        assert!(!declared.contains_key(name), "{name}: {declared:?}");
    }
}

#[test]
fn a_method_records_its_side_kind_and_visibility() {
    let class = class_of!(
        "method greet name {puts $name}\n\
         method internal -private arg {puts $arg}\n\
         private method hidden args {puts hi}\n\
         forward delegate ::other::cmd\n\
         classmethod build args {return $args}\n\
         self method make n {return made}\n\
         self { method block {n} { return made } }"
    );
    for (name, kind, visibility) in [
        ("greet", "method", "public"),
        ("internal", "method", "private"),
        ("hidden", "method", "private"),
        ("delegate", "forward", "public"),
    ] {
        let method = &class.methods[name];
        assert_eq!(method.kind, kind, "{name}");
        assert_eq!(method.visibility, visibility, "{name}");
        assert!(!class.class_methods.contains_key(name), "{name}");
    }
    assert_eq!(class.methods["internal"].params[0].name, "arg");
    // Only `self` keeps a method on this one class object.
    for (name, own_object) in [("build", false), ("make", true), ("block", true)] {
        let method = &class.class_methods[name];
        assert_eq!(method.kind, "classmethod", "{name}");
        assert_eq!(method.is_self_method, own_object, "{name}");
        assert_eq!(method.visibility, "public", "{name}");
        assert!(!class.methods.contains_key(name), "{name}");
    }
}

#[test]
fn constructors_and_destructors_are_not_methods() {
    let body = "constructor args {puts ctor}\ndestructor {puts dtor}";
    let class = class_of!(body);
    let source = format!("oo::class create ::C {{\n{body}\n}}\n");
    let [constructor] = class.constructors.as_slice() else {
        panic!("one constructor");
    };
    let destructor = class.destructor.as_ref().expect("a destructor");
    for (member, word) in [(constructor, "constructor"), (destructor, "destructor")] {
        assert_eq!(member.kind, word);
        assert_eq!(&source[member.name_span.as_range()], word);
    }
    assert_eq!(class.methods.len(), 0);
}

#[test]
fn a_malformed_or_unknown_member_declares_nothing() {
    for body in ["whatever x", "method foo"] {
        let class = class_of!(body);
        assert_eq!(class.methods.len(), 0, "{body}");
        assert_eq!(class.superclasses.len(), 0, "{body}");
        assert_eq!(class.mixins.len(), 0, "{body}");
    }
}

#[test]
fn export_and_unexport_record_the_names_they_change() {
    let class = class_of!("export foo bar\nunexport baz");
    assert!(class.exports.contains("foo") && class.exports.contains("bar"));
    assert!(class.unexports.contains("baz"));
}

/// tclsh 9.0.4, `property x y -kind writable`: `$o configure -x` reads, and
/// `configure -y` raises `property "-y" is write only`.
#[test]
fn property_options_belong_to_the_name_before_them() {
    crate::install_surfaces();
    let analysis = Analyser::new()
        .analyse(
            "oo::configurable create ::C {\n\
             property colour -kind readable -get {return red}\n\
             property x y -kind writable\n}\n",
            "tcl9.0",
        )
        .clone();
    let properties = &analysis.all_classes["::C"].properties;
    assert_eq!(properties.len(), 3);
    for (name, kind, getter) in [
        ("colour", "readable", true),
        ("x", "readwrite", false),
        ("y", "writable", false),
    ] {
        let property = &properties[name];
        assert_eq!(property.kind, kind, "{name}");
        assert_eq!(property.has_getter, getter, "{name}");
        assert!(!property.has_setter, "{name}");
    }
}
