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

//! `lappend` and the grouped `lsort` CLI captures, run through the release compiler.

mod native_original_group_command_controls;
mod native_original_group_command_controls651;

mod tests {
    /// A no-value `lappend` reads as `Tcl_ObjGetVar2(..., 0)`: a missing
    /// variable leaves no error code, while a reached read that fails leaves
    /// C8.6+'s value-read code. Tcl 9.1 compiles the direct `lappend missing`
    /// as a reached read. Rows from tclsh 8.5.19, 8.6.18, 9.0.4 and 9.1.0.
    #[test]
    fn empty_lappend_leaves_only_a_reached_read_error_code() {
        const SCRIPT: &str = r#"
set ::errorCode X
set c lappend
array set A {k v}
upvar 0 nosuch link
namespace eval ns {variable v}
proc code o {expr {[dict exists $o -errorcode] ? [dict get $o -errorcode] : "-"}}
proc p {} {set c lappend; list [catch {$c loc} m o] [code $o]}
list \
    [list top [catch {lappend missing} m o] [code $o]] \
    [list dyn [catch {$c plain} m o] [code $o]] \
    [list elem [catch {$c A(nk)} m o] [code $o]] \
    [list noarr [catch {$c B(nk)} m o] [code $o]] \
    [list link [catch {$c link} m o] [code $o]] \
    [list nsvar [catch {$c ns::v} m o] [code $o]] \
    [list proc [p]] $::errorCode
"#;
        crate::install_surfaces();
        let read = "{TCL READ VARNAME}";
        let expected = |top: &str, reached: &str| {
            format!(
                "{{top 0 {top}}} {{dyn 0 -}} {{elem 0 {reached}}} {{noarr 0 -}} \
                 {{link 0 {reached}}} {{nsvar 0 {reached}}} {{proc {{0 -}}}} X"
            )
        };
        for (release, wanted) in [
            ("tcl8.5", expected("-", "-")),
            ("tcl8.6", expected("-", read)),
            ("tcl9.0", expected("-", read)),
            ("tcl9.1", expected(read, read)),
        ] {
            let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(release));
            let result = vm.eval_source(SCRIPT).unwrap();
            assert_eq!(result.code, tcl_runtime_api::Code::Ok, "{release}");
            assert_eq!(result.result.to_str().as_ref(), wanted, "{release}");
        }
    }

    use crate::prelude::*;
    use tcl_dialect::TclVersion;

    type CallbackObservations = Rc<std::cell::RefCell<Vec<Vec<usize>>>>;

    /// A host command recording the reference count of each object word it
    /// receives, then answering 2.
    struct ObserveTwice(CallbackObservations);

    impl tcl_vm::NativeCommand for ObserveTwice {
        fn invoke(&self, _vm: &mut Vm, args: &[Value]) -> Completion<Value> {
            self.0.borrow_mut().push(
                args.iter()
                    .map(Value::native_object_reference_count)
                    .collect(),
            );
            Completion::new(Code::Ok, Value::int(2), Value::empty())
        }
    }

    fn returns_original(_: &mut Vm, _: &[Value]) -> Completion<Value> {
        Completion::new(
            Code::Return,
            Value::new_native_string_bytes(b"ORIGINAL_RETURN".as_slice()),
            Value::empty(),
        )
    }

    /// The 24 jimsh 0.84 `lsearch` captures: each row's return code, result
    /// bytes, result and argument residency, argument reference counts, and
    /// the reference counts of the words each `-command` callback received.
    #[test]
    fn jim_lsearch_preserves_all_24_original_native_option_and_callback_controls() {
        crate::install_surfaces();
        let rows = include_str!("../../../tcl-cmd-core/tests/data/native_jim_lsearch/rows.txt");
        let field = |lines: &[&str], key: &str| -> Vec<String> {
            tcl_test_support::fixture::tsv_fields(
                lines
                    .iter()
                    .find_map(|line| line.strip_prefix(key))
                    .unwrap(),
            )
            .map(str::to_owned)
            .collect()
        };
        let mut count = 0;
        for record in rows.split("case\t").skip(1) {
            let lines: Vec<_> = record.lines().collect();
            let case: usize = lines[0].parse().unwrap();
            let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
            let callbacks = Rc::new(std::cell::RefCell::new(Vec::new()));
            vm.try_register_native_command("two", Rc::new(ObserveTwice(Rc::clone(&callbacks))))
                .unwrap();
            vm.register("returns", returns_original);
            if case == 8 {
                vm.try_register_native_command(
                    "regexp",
                    Rc::new(ObserveTwice(Rc::clone(&callbacks))),
                )
                .unwrap();
            }
            let originals: Vec<_> = tcl_test_support::fixture::tsv_fields(lines[1])
                .skip(1)
                .map(|word| Value::new_native_string_bytes(crate::fixture::unhex(word)))
                .collect();
            let args: Vec<_> = originals
                .iter()
                .map(|value| value.native_lifetime_lease().into_value())
                .collect();
            let result = crate::fixture::call(&mut vm, "lsearch", &args);
            let code: i64 = field(&lines, "code\t")[0].parse().unwrap();
            assert_eq!(result.code.as_int(), code, "case {case}");
            let header = field(&lines, "result\t");
            assert_eq!(
                result.result.resident_string_bytes().is_some(),
                header[1] == "1",
                "case {case}"
            );
            for line in lines
                .iter()
                .filter_map(|line| line.strip_prefix("argument\t"))
            {
                let fields: Vec<_> = tcl_test_support::fixture::tsv_fields(line).collect();
                let value = &originals[fields[0].parse::<usize>().unwrap() - 1];
                assert_eq!(
                    value.resident_string_bytes().is_some(),
                    fields[2] == "1",
                    "case {case} argument {}",
                    fields[0]
                );
                assert_eq!(
                    value.native_object_reference_count(),
                    fields[3].parse::<usize>().unwrap(),
                    "case {case} argument {}",
                    fields[0]
                );
            }
            let wanted_callbacks: Vec<Vec<usize>> = lines
                .iter()
                .filter_map(|line| line.strip_prefix("callback\t"))
                .map(|line| {
                    tcl_test_support::fixture::tsv_fields(line)
                        .skip(2)
                        .map(|field| field.split_once(':').unwrap().1.parse().unwrap())
                        .collect()
                })
                .collect();
            assert_eq!(
                *callbacks.borrow(),
                wanted_callbacks,
                "case {case} callbacks"
            );
            assert_eq!(
                result.result.string_bytes().as_ref(),
                crate::fixture::unhex(&field(&lines, "bytes\t")[0]),
                "case {case}"
            );
            count += 1;
        }
        assert_eq!(count, 24);
    }

    fn engine_profiles() -> Vec<&'static tcl_dialect::DialectProfile> {
        TclVersion::ALL
            .into_iter()
            .map(|version| tcl_vm::test_support::profile(version.dialect_profile_name()))
            .chain(std::iter::once(tcl_vm::test_support::profile("jim")))
            .collect()
    }

    /// `concat` joins trimmed words in C Tcl; Jim concatenates the word
    /// lists, so a word that already has a list representation is
    /// re-rendered canonically.
    #[test]
    fn concat_uses_the_selected_engine_and_live_list_representation() {
        crate::install_surfaces();
        let jim = tcl_vm::test_support::profile("jim");
        for profile in engine_profiles() {
            let mut vm = crate::fixture::core(profile);
            let is_jim = profile == jim;
            let trailing = crate::fixture::call(
                &mut vm,
                "concat",
                &[Value::string("word"), Value::string("")],
            );
            assert!(trailing.code.is_ok());
            assert_eq!(
                trailing.result.to_str().as_ref(),
                if is_jim { "word " } else { "word" }
            );

            let first = Value::string("A  B");
            let second = Value::string("C");
            let before = crate::fixture::call(&mut vm, "concat", &[first.clone(), second.clone()]);
            assert_eq!(before.result.to_str().as_ref(), "A  B C");
            assert!(!first.has_list_representation());
            first.as_list().expect("valid first list");
            second.as_list().expect("valid second list");
            let after = crate::fixture::call(&mut vm, "concat", &[first, second]);
            assert_eq!(
                after.result.to_str().as_ref(),
                if is_jim { "A B C" } else { "A  B C" }
            );
            assert_eq!(after.result.has_list_representation(), is_jim);
        }
    }

    /// `lindex` index forms (arithmetic, Jim expressions, `end`
    /// abbreviations) and whether `lset` may append one past the end, per
    /// release.
    #[test]
    fn list_indices_and_set_bounds_follow_the_selected_engine() {
        crate::install_surfaces();
        for profile in engine_profiles() {
            let mut vm = crate::fixture::core(profile);
            let release = profile.name;
            let is_jim = release.starts_with("jim");
            let version = (!is_jim).then(|| vm.runtime_version());
            let old_indices = version == Some(TclVersion::V8_4);
            let end_abbreviation = version.is_some_and(|version| version < TclVersion::V9_0);
            for (index, wanted) in [
                ("1+1", (!old_indices).then_some("c")),
                ("end+0", (!old_indices).then_some("d")),
                ("2*1", is_jim.then_some("c")),
                ("abs(-1)", is_jim.then_some("b")),
                ("e", end_abbreviation.then_some("d")),
                ("en", end_abbreviation.then_some("d")),
                ("$n", None),
                ("[set n]", None),
            ] {
                let completion = crate::fixture::call(
                    &mut vm,
                    "lindex",
                    &[Value::string("a b c d"), Value::string(index)],
                );
                assert_eq!(
                    completion.code.is_ok(),
                    wanted.is_some(),
                    "{release}: {index}: {}",
                    completion.result.to_str()
                );
                if let Some(wanted) = wanted {
                    assert_eq!(
                        completion.result.to_str().as_ref(),
                        wanted,
                        "{release}: {index}"
                    );
                }
            }
            crate::fixture::call(&mut vm, "set", &[Value::string("l"), Value::string("a")]);
            let appended = crate::fixture::call(
                &mut vm,
                "lset",
                &[Value::string("l"), Value::string("1"), Value::string("z")],
            );
            let may_append = version.is_some_and(|version| version >= TclVersion::V8_6);
            assert_eq!(appended.code.is_ok(), may_append, "{release}");
            if appended.code.is_ok() {
                assert_eq!(appended.result.to_str().as_ref(), "a z");
            }
        }
    }

    /// `lpop listVar index...` under Tcl 9.0: the removed element, and the
    /// list left in the variable.
    fn lpop(list: &Value, indices: &[Value]) -> Result<(Value, Value), String> {
        crate::install_surfaces();
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
        crate::fixture::call(&mut vm, "set", &[Value::string("v"), list.clone()]);
        let mut words = vec![Value::string("v")];
        words.extend_from_slice(indices);
        let removed = crate::fixture::call(&mut vm, "lpop", &words);
        if !removed.code.is_ok() {
            return Err(removed.result.to_str().to_string());
        }
        let rest = vm.get_var("v").expect("the list variable is kept");
        Ok((removed.result, rest))
    }

    /// A 2,001-level index path: the leaf comes back and the one-element
    /// outer shape is kept.
    #[test]
    fn deeply_nested_lpop_survives_and_is_correct() {
        const DEPTH: usize = 2_000;
        crate::install_surfaces();
        let mut whole = Value::string("leaf");
        for _ in 0..=DEPTH {
            whole = Value::list(vec![whole]);
        }
        let indices: Vec<Value> = (0..=DEPTH).map(|_| Value::string("0")).collect();
        let (removed, rest) = lpop(&whole, &indices).expect("lpop succeeds");
        assert_eq!(&*removed.to_str(), "leaf");
        assert_eq!(rest.as_list().expect("a list").len(), 1);
    }

    /// Nested and flat `lpop`, and its bad-index and out-of-range errors.
    #[test]
    fn moderately_nested_lpop_matches_previous_behavior() {
        crate::install_surfaces();
        let items = Value::list(vec![
            Value::list(vec![Value::int(1), Value::int(2)]),
            Value::list(vec![Value::int(3), Value::int(4)]),
        ]);
        let (removed, rest) = lpop(&items, &[Value::string("1"), Value::string("0")]).unwrap();
        assert_eq!(&*removed.to_str(), "3");
        assert_eq!(&*rest.to_str(), "{1 2} 4");

        let flat = Value::list(vec![Value::int(1), Value::int(2), Value::int(3)]);
        let (removed, rest) = lpop(&flat, &[Value::string("1")]).unwrap();
        assert_eq!(&*removed.to_str(), "2");
        assert_eq!(&*rest.to_str(), "1 3");

        assert!(lpop(&flat, &[Value::string("bogus")]).is_err());
        assert!(lpop(&flat, &[Value::string("10")]).is_err());
    }
}
