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

//! Class creation, `oo::define` and `oo::objdefine`, and the join of two observations of one class.

use super::*;

fn class_observation(superclass: Option<&str>, factory: bool) -> ClassDef {
    ClassDef {
        name: "class".to_owned(),
        qualified_name: "::T::D::class".to_owned(),
        superclasses: superclass.into_iter().map(str::to_owned).collect(),
        factory: factory.then(|| ClassFactory {
            root_metaclass: "oo::class".to_owned(),
            ..ClassFactory::default()
        }),
        ..ClassDef::default()
    }
}

#[test]
fn parameterised_class_join_is_monotone_across_incomplete_observations() {
    let proved = class_observation(Some("::T::Mother"), true);
    let incomplete = class_observation(None, false);

    let later_incomplete = join_parameterised_class_observations(&proved, &incomplete).unwrap();
    assert_eq!(later_incomplete.superclasses, vec!["::T::Mother"]);
    assert!(later_incomplete.factory.is_some());

    let later_proof = join_parameterised_class_observations(&incomplete, &proved).unwrap();
    assert_eq!(later_proof.superclasses, vec!["::T::Mother"]);
    assert!(later_proof.factory.is_some());
}

#[test]
fn parameterised_class_join_abstains_on_conflicting_concrete_relations() {
    let left = class_observation(Some("::T::Mother"), true);
    let right = class_observation(Some("::T::OtherMother"), true);
    assert!(join_parameterised_class_observations(&left, &right).is_none());
}

#[test]
fn parameterised_class_join_ignores_an_unobserved_metaclass() {
    // The `oo::define` stub's `"oo::class"` is
    // `ClassDef::default()`'s stand-in, not something a walk read, so it
    // must neither contradict the proved `::T::Mother` nor survive into
    // the joined record.
    let stub = class_observation(None, false);
    assert_ne!(stub.metaclass_provenance, MetaclassProvenance::Observed);
    let proved = ClassDef {
        metaclass: "::T::Mother".to_owned(),
        metaclass_provenance: MetaclassProvenance::Observed,
        ..class_observation(Some("::T::Mother"), true)
    };

    for (existing, observed) in [(&stub, &proved), (&proved, &stub)] {
        let joined = join_parameterised_class_observations(existing, observed)
            .expect("a stand-in metaclass is not conflicting evidence");
        assert_eq!(joined.metaclass, "::T::Mother");
        assert_eq!(joined.metaclass_provenance, MetaclassProvenance::Observed);
        assert_eq!(joined.superclasses, vec!["::T::Mother"]);
        assert!(joined.factory.is_some());
    }
}

#[test]
fn parameterised_class_join_abstains_on_two_observed_metaclasses() {
    // FP guard for the gate above: once *both* sides read a head word,
    // a disagreement is still a real conflict.
    let left = ClassDef {
        metaclass: "::T::Mother".to_owned(),
        metaclass_provenance: MetaclassProvenance::Observed,
        ..class_observation(None, true)
    };
    let right = ClassDef {
        metaclass: "::T::OtherMother".to_owned(),
        metaclass_provenance: MetaclassProvenance::Observed,
        ..class_observation(None, true)
    };
    assert!(join_parameterised_class_observations(&left, &right).is_none());
    // …and identical observed metaclasses still join.
    assert!(join_parameterised_class_observations(&left, &left).is_some());
}

// handle_oo_objdefine

/// `oo::objdefine` records its receiver word: a variable by its name,
/// braced or not, and a literal object by its spelling. tclsh 8.6.18 and
/// 9.0.4 print `1 2 3` for the three forms over one object.
#[test]
fn handle_oo_objdefine_records_its_receiver_word() {
    for receiver in ["$obj", "${obj}", "obj"] {
        let a = analysed(&format!(
            "oo::object create obj\nset obj obj\noo::objdefine {receiver} {{method m {{}} {{return 1}}}}\n"
        ));
        assert!(a.objdefined_vars.contains("obj"), "{receiver}");
    }
}

// handle_oo_class_command

#[test]
fn handle_oo_class_create_records_class() {
    let a = analysed("oo::class create MyClass\n");
    assert!(a.result.all_classes.contains_key("::MyClass"));
    let cls = &a.result.all_classes["::MyClass"];
    assert_eq!(cls.name, "MyClass");
}

#[test]
fn handle_oo_class_create_with_body() {
    let src = "oo::class create MyClass {method m {} {}}\n";
    let a = analysed(src);
    let open = u32::try_from(src.find('{').unwrap()).unwrap();
    assert_eq!(
        a.result.all_classes["::MyClass"].body_span,
        span(open, open + 15)
    );
}

#[test]
fn handle_oo_define_no_args_returns_false() {
    let mut a = Analyser::new();
    let handled = a.handle_oo_define_command("oo::define", &[], &[], &[], &[]);
    assert!(!handled);
}
