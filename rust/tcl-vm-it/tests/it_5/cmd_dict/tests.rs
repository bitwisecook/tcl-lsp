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

//! Behaviour tests moved from `tcl-vm`'s `cmd_dict::tests`.

use crate::prelude::*;

#[test]
fn jim_dict_with_compares_original_key_units_and_skips_empty_body_writeback() {
    crate::install_surfaces();
    let profile = tcl_vm::test_support::profile("jim");
    let mut vm = crate::fixture::distribution(profile);
    vm.set_var("raw", Value::new_native_string_bytes(vec![0xff]))
        .unwrap();
    vm.set_var("utf", Value::new_native_string_bytes(vec![0xc3, 0xbf]))
        .unwrap();
    for (source, expected) in [
        (
            "set $raw [list $utf before]; dict with $raw [list set $utf after]; list [dict get [set $raw] $utf] [set $utf]",
            "before after",
        ),
        (
            "set d {k before k final}; set s [dict with d {}]; list $s $d $k",
            "{} {k before k final} final",
        ),
        (
            "set d {d scalar}; set s [dict with d {set d hello}]; list $s $d",
            "hello hello",
        ),
    ] {
        let result = vm.try_eval_source(source).unwrap();
        assert_eq!(result.code, Code::Ok, "{source}: {result:?}");
        assert_eq!(result.result.string_bytes().as_ref(), expected.as_bytes());
    }
}

fn confine(vm: &mut Vm, _: &[Value]) -> Completion<Value> {
    vm.set_stores_confined(true);
    Completion::new(Code::Ok, Value::empty(), Value::empty())
}

fn release(_: &mut Vm, _: &[Value]) -> Completion<Value> {
    Completion::new(Code::Ok, Value::empty(), Value::empty())
}

/// Jim's scripted `dict update` wrapper over upvar aliases of a caller's
/// variable and dictionary member, with the stores of the inner procedure
/// confined to its activation or not.
#[test]
fn confined_jim_dictionary_missing_key_keeps_outer_alias_and_dictionary_member() {
    const SCRIPT: &str = r"
proc inner {target unset_target} {
    upvar 1 held alias dictionary dictionary_alias dictionary(k) member_alias
    set local_dictionary {k local}; set d {}; set wrapper_body NOT_ENTERED
    set members [list [set alias] [set member_alias] [info exists member_alias]]
    confine
    set update [catch {dict update d k $target {set wrapper_body REACHED}} m1]
    set after_update [list $wrapper_body [uplevel 1 {set held}] [uplevel 1 {set dictionary}] $d]
    set unset [catch {unset -nocomplain $unset_target} m2]
    set after_unset [uplevel 1 {list [info exists held] [set dictionary]}]
    set path [catch {set path_dictionary {k OLD}; dict set path_dictionary k NEW; set path_member [dict get $path_dictionary k]; dict unset path_dictionary k; list $path_member [dict size $path_dictionary]} m3]
    set locals {}
    foreach local {absent local_dictionary(k) local_dictionary(missing)} {
        lappend locals [catch {unset -nocomplain $local}]
    }
    list $members $update $m1 $after_update $unset $m2 $after_unset $path $m3 $locals $local_dictionary
}
proc outer {target unset_target} {
    set held old; set dictionary {k held}
    inner $target $unset_target
}
";
    crate::install_surfaces();
    for confined in [false, true] {
        for (target, unset_target) in [("alias", "alias"), ("member_alias", "dictionary_alias(k)")]
        {
            let mut vm = crate::fixture::distribution(tcl_vm::test_support::profile("jim"));
            vm.register("confine", if confined { confine } else { release });
            crate::fixture::eval(&mut vm, SCRIPT);
            let result = crate::fixture::eval(&mut vm, &format!("outer {target} {unset_target}"));
            assert_eq!(result.code, Code::Ok, "{target}: {result:?}");
            let fields = result.result.as_list().unwrap();
            let field = |index: usize| fields[index].to_str().to_string();
            assert_eq!(field(0), "old held 1", "{target}");
            assert_eq!(field(7), "0", "{target}");
            assert_eq!(field(8), "NEW 0", "{target}");
            assert_eq!(field(9), "0 0 0", "{target}");
            assert_eq!(field(10), "", "{target}");
            if confined {
                assert_eq!(field(1), "1", "{target}");
                assert!(
                    field(2).contains("stores are confined to the activation"),
                    "{target}"
                );
                assert_eq!(field(3), "REACHED old {k held} {}", "{target}");
                assert_eq!(field(4), "1", "{target}");
                assert!(
                    field(5).contains("stores are confined to the activation"),
                    "{target}"
                );
                assert_eq!(field(6), "1 {k held}", "{target}");
            } else {
                assert_eq!(field(1), "0", "{target}: {}", field(2));
                let expected = if target == "alias" { "k old" } else { "k held" };
                assert_eq!(
                    field(3),
                    format!("REACHED old {{k held}} {{{expected}}}"),
                    "{target}"
                );
                assert_eq!(field(4), "0", "{target}: {}", field(5));
                let expected = if target == "alias" {
                    "0 {k held}"
                } else {
                    "1 {}"
                };
                assert_eq!(field(6), expected, "{target}");
            }
        }
    }
}

#[test]
fn confined_dictionary_update_missing_key_keeps_foreign_target_and_unset_traces() {
    struct ObserveUnset(Rc<Cell<usize>>);
    impl tcl_vm::NativeCommand for ObserveUnset {
        fn invoke(&self, _: &mut Vm, _: &[Value]) -> Completion<Value> {
            self.0.set(self.0.get() + 1);
            Completion::new(Code::Ok, Value::empty(), Value::empty())
        }
    }
    const SCRIPT: &str = r#"
proc p {} {
    set d {}
    confine
    set r [list [catch {dict update d k ::seed {}} m] $m [info exists ::seed]]
    foreach target {::missing_ns::x local} {
        if {$target eq "local"} {set local old}
        lappend r [catch {dict update d k $target {}} m] [info exists $target]
    }
    set r
}
"#;
    use std::cell::Cell;
    crate::install_surfaces();

    for confined in [false, true] {
        let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
        let callbacks = Rc::new(Cell::new(0));
        vm.register_native_command(
            "observe_missing_key_unset",
            Rc::new(ObserveUnset(callbacks.clone())),
        );
        vm.register("confine", if confined { confine } else { release });
        crate::fixture::eval(
            &mut vm,
            "set ::seed old; trace add variable ::seed unset observe_missing_key_unset",
        );
        crate::fixture::eval(&mut vm, SCRIPT);
        let result = crate::fixture::eval(&mut vm, "p");
        assert_eq!(result.code, Code::Ok, "{result:?}");
        if confined {
            assert_eq!(
                result.result.to_str().as_ref(),
                "1 {can't unset \"::seed\": stores are confined to the activation} 1 0 0 0 0"
            );
            assert_eq!(callbacks.get(), 0);
        } else {
            assert_eq!(result.result.to_str().as_ref(), "0 {} 0 0 0 0 0");
            assert_eq!(callbacks.get(), 1);
        }
    }
}

/// `dict create` under the 9.0 command surface works whatever the source
/// grammar (iRules), and leaves the VM's runtime version alone.
#[test]
fn host_dictionary_surface_is_independent_of_embedded_source_grammar() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    vm.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(vm.set_command_surface_profile(
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
    ));
    let result = crate::fixture::call(
        &mut vm,
        "dict",
        &[
            Value::string("create"),
            Value::string("key"),
            Value::string("value"),
        ],
    );
    assert_eq!(result.code, Code::Ok);
    assert_eq!(&*result.result.to_str(), "key value");
    assert_eq!(
        vm.runtime_version(),
        tcl_dialect::DialectProfile::irules().vm_runtime_version
    );
}

/// A dictionary's top-level `(key, value-string)` pairs.
fn top_pairs(value: &Value) -> Vec<(String, String)> {
    value
        .as_list()
        .expect("a dictionary is a valid list")
        .chunks(2)
        .map(|pair| (pair[0].to_str().to_string(), pair[1].to_str().to_string()))
        .collect()
}

/// `dict set d path... value` (or `dict unset d path...` when `value` is
/// `None`) on a variable holding `start`, under Tcl 9.0. The interpreter
/// comes back too: the result is the variable's value, which lives no
/// longer than the interpreter.
fn dict_path(start: &Value, path: &[Value], value: Option<Value>) -> (Vm, Completion<Value>) {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    vm.set_var("d", start.clone()).unwrap();
    let mut words = vec![
        Value::string(if value.is_some() { "set" } else { "unset" }),
        Value::string("d"),
    ];
    words.extend_from_slice(path);
    words.extend(value);
    let completion = crate::fixture::call(&mut vm, "dict", &words);
    (vm, completion)
}

/// `dict set` and `dict unset` down a 2,000-key path: descending the same
/// key at every level reaches the value, and `unset` returns.
#[test]
fn deeply_nested_dict_set_and_unset_survive() {
    const DEPTH: usize = 2_000;
    crate::install_surfaces();
    let keys: Vec<Value> = (0..DEPTH).map(|_| Value::string("k")).collect();
    let (_vm, set) = dict_path(&Value::empty(), &keys, Some(Value::string("v")));
    assert_eq!(set.code, Code::Ok);
    let mut cur = set.result.clone();
    for _ in 0..DEPTH {
        let level = cur.as_list().expect("valid dict at every level");
        assert_eq!(level.len(), 2);
        assert_eq!(&*level[0].to_str(), "k");
        cur = level[1].clone();
    }
    assert_eq!(&*cur.to_str(), "v");
    assert_eq!(dict_path(&set.result, &keys, None).1.code, Code::Ok);
}

/// `dict set` keeps key order, appends new keys and creates intermediate
/// dictionaries; `dict unset` removes one leaf and fails on a missing
/// intermediate key (tclsh 9.0).
#[test]
fn moderately_nested_dict_set_and_unset_unaffected() {
    crate::install_surfaces();
    let s = Value::string;
    let ok = |(_vm, completion): (Vm, Completion<Value>)| {
        assert_eq!(completion.code, Code::Ok, "{:?}", completion.result);
        top_pairs(&completion.result)
    };
    assert_eq!(
        ok(dict_path(&Value::list(vec![]), &[s("a")], Some(s("1")))),
        [("a".into(), "1".into())]
    );
    let base = Value::list(vec![s("a"), s("1"), s("b"), s("2")]);
    assert_eq!(
        ok(dict_path(&base, &[s("a")], Some(s("9")))),
        [("a".into(), "9".into()), ("b".into(), "2".into())]
    );
    assert_eq!(
        ok(dict_path(&base, &[s("c")], Some(s("3")))),
        [
            ("a".into(), "1".into()),
            ("b".into(), "2".into()),
            ("c".into(), "3".into())
        ]
    );
    assert_eq!(
        ok(dict_path(
            &Value::list(vec![]),
            &[s("a"), s("b")],
            Some(s("1"))
        )),
        [("a".into(), "b 1".into())]
    );
    assert_eq!(
        ok(dict_path(&base, &[s("a")], None)),
        [("b".into(), "2".into())]
    );
    assert_eq!(
        ok(dict_path(&base, &[s("z")], None)),
        [("a".into(), "1".into()), ("b".into(), "2".into())]
    );
    let inner = Value::list(vec![s("b"), s("1"), s("c"), s("2")]);
    let outer = Value::list(vec![s("a"), inner]);
    assert_eq!(
        ok(dict_path(&outer, &[s("a"), s("b")], None)),
        [("a".into(), "c 2".into())]
    );
    let (_vm, error) = dict_path(&outer, &[s("a"), s("z"), s("q")], None);
    assert_eq!(error.code, Code::Error);
    assert_eq!(
        error.result.string_bytes().as_ref(),
        b"key \"z\" not known in dictionary"
    );
}
