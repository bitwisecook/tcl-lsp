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

//! A `TclMakeEnsemble` subcommand table is a **release** fact, and this engine
//! is release-selectable — so resolving against one release's table under
//! every pin is wrong twice over. It dispatches names the pinned release never
//! had (`info cmdtype` under 8.6), and, less visibly, a 9-only name changes
//! the prefix verdict for a word that has nothing to do with it: `dict g` is
//! `get` on 8.6 and ambiguous on 9.0, `string in` is `index` on 8.6 and
//! ambiguous on 9.0, `file te` is `tempfile` on 8.6 and ambiguous on 9.0.
//!
//! Every row below is byte-checked against `tmp/tcl8.6.16/unix/tclsh` and
//! `tmp/tcl9.0.4/unix/tclsh`. Rows the engine deliberately does not implement
//! are marked `UNIMPLEMENTED:` and assert this engine's documented answer, not
//! tclsh's.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

/// An interpreter pinned to `version`.
fn at(version: TclVersion) -> Interp {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    interp
}

/// Run `src` and return `(code, result)`.
fn run(interp: &mut Interp, src: &str) -> (Code, String) {
    let code = interp.eval_str(src.as_bytes());
    (
        code,
        String::from_utf8_lossy(&interp.result_bytes()).into_owned(),
    )
}

/// `dict getdef`/`getwithdefault` (TIP 342) are Tcl 9.
///
/// tclsh8.6.16:  dict g {a 1} a          -> 1
///               dict getdef {a 1} z D   -> unknown or ambiguous subcommand
///                                          "getdef": must be append, …
/// tclsh9.0.4:   dict g {a 1} a          -> unknown or ambiguous subcommand
///                                          "g": must be … get, getdef,
///                                          getwithdefault, …
///               dict getdef {a 1} z D   -> D
#[test]
fn dict_get_prefix_is_unique_before_tcl9() {
    let mut old = at(TclVersion::V8_6);
    assert_eq!(run(&mut old, "dict g {a 1} a"), (Code::Ok, "1".to_string()));
    let (code, message) = run(&mut old, "dict getdef {a 1} z D");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "unknown or ambiguous subcommand \"getdef\": must be append, create, exists, filter, \
         for, get, incr, info, keys, lappend, map, merge, remove, replace, set, size, unset, \
         update, values, or with"
    );

    let mut new = at(TclVersion::V9_0);
    let (code, message) = run(&mut new, "dict g {a 1} a");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "unknown or ambiguous subcommand \"g\": must be append, create, exists, filter, for, \
         get, getdef, getwithdefault, incr, info, keys, lappend, map, merge, remove, replace, \
         set, size, unset, update, values, or with"
    );
    assert_eq!(
        run(&mut new, "dict getdef {a 1} z D"),
        (Code::Ok, "D".to_string())
    );
}

/// `string insert` is Tcl 9.
///
/// tclsh8.6.16:  string in abc 1        -> b   (`index`)
/// tclsh9.0.4:   string in abc 1        -> unknown or ambiguous subcommand
///                                         "in": must be … index, insert, is, …
///               string insert abc 1 X  -> aXbc
#[test]
fn string_index_prefix_is_unique_before_tcl9() {
    let mut old = at(TclVersion::V8_6);
    assert_eq!(
        run(&mut old, "string in abc 1"),
        (Code::Ok, "b".to_string())
    );
    let (code, message) = run(&mut old, "string insert abc 1 X");
    assert_eq!(code, Code::Error);
    assert!(
        message.starts_with(
            "unknown or ambiguous subcommand \"insert\": must be bytelength, cat, compare"
        ),
        "{message}"
    );

    let mut new = at(TclVersion::V9_0);
    let (code, message) = run(&mut new, "string in abc 1");
    assert_eq!(code, Code::Error);
    assert!(
        message.starts_with("unknown or ambiguous subcommand \"in\": must be cat, compare"),
        "{message}"
    );
    assert!(message.contains("index, insert, is,"), "{message}");
    assert_eq!(
        run(&mut new, "string insert abc 1 X"),
        (Code::Ok, "aXbc".to_string())
    );
}

/// `info cmdtype`/`constant`/`consts` are Tcl 9. The exact-name row is the one
/// that shows a *resolution* miss must report rather than fall through: the
/// dispatch arms match the canonical name, so `info cmdtype` under an 8.6 pin
/// would otherwise still run.
///
/// tclsh8.6.16:  info cm            -> a count   (`cmdcount`)
///               info cmdtype set   -> unknown or ambiguous subcommand
///                                     "cmdtype": must be args, body, class, …
/// tclsh9.0.4:   info cm            -> unknown or ambiguous subcommand "cm":
///                                     must be … cmdcount, cmdtype, …
///               info cmdtype set   -> native
#[test]
fn info_cmdcount_prefix_is_unique_before_tcl9() {
    let mut old = at(TclVersion::V8_6);
    let (code, count) = run(&mut old, "info cm");
    assert_eq!(code, Code::Ok);
    assert!(
        count.bytes().all(|b| b.is_ascii_digit()) && !count.is_empty(),
        "info cm must be the cmdcount, got {count}"
    );
    let (code, message) = run(&mut old, "info cmdtype set");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "unknown or ambiguous subcommand \"cmdtype\": must be args, body, class, cmdcount, \
         commands, complete, coroutine, default, errorstack, exists, frame, functions, globals, \
         hostname, level, library, loaded, locals, nameofexecutable, object, patchlevel, procs, \
         script, sharedlibextension, tclversion, or vars"
    );

    let mut new = at(TclVersion::V9_0);
    let (code, message) = run(&mut new, "info cm");
    assert_eq!(code, Code::Error);
    assert!(
        message.contains("cmdcount, cmdtype,"),
        "9.0 must advertise cmdtype: {message}"
    );
    assert_eq!(
        run(&mut new, "info cmdtype set"),
        (Code::Ok, "native".to_string())
    );
}

/// `chan isbinary` is Tcl 9; `pipe`/`pop`/`push` are 8.6.
///
/// tclsh8.6.16:  chan isbinary stdin -> unknown or ambiguous subcommand
///                                      "isbinary": must be blocked, close, …
/// UNIMPLEMENTED: under 9.0 this engine resolves the name and then declines it
/// — the release gate is what this test pins, not the missing feature.
#[test]
fn chan_isbinary_is_unknown_before_tcl9() {
    let mut old = at(TclVersion::V8_6);
    let (code, message) = run(&mut old, "chan isbinary stdin");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "unknown or ambiguous subcommand \"isbinary\": must be blocked, close, configure, copy, \
         create, eof, event, flush, gets, names, pending, pipe, pop, postevent, push, puts, \
         read, seek, tell, or truncate"
    );

    let mut new = at(TclVersion::V9_0);
    let (code, message) = run(&mut new, "chan isbinary stdin");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "chan isbinary is not supported under the WASM runtime"
    );
}

/// `array default`/`for` are Tcl 9.
///
/// tclsh8.6.16:  array f x -> unknown or ambiguous subcommand "f": must be …
/// tclsh9.0.4:   array f x -> wrong # args: should be "array for {key value}
///                            arrayName script"   (`for` resolves, then its
///                            own arity check speaks)
///
/// UNIMPLEMENTED: this engine's `array` table advertises only the subcommands
/// it dispatches, so its enumeration is shorter than tclsh's on both releases;
/// the release gate is still what decides whether `f` resolves at all.
#[test]
fn array_for_is_unknown_before_tcl9() {
    let mut old = at(TclVersion::V8_6);
    let (code, message) = run(&mut old, "array f x");
    assert_eq!(code, Code::Error);
    assert!(
        message.starts_with("unknown or ambiguous subcommand \"f\""),
        "{message}"
    );
    assert!(
        !message.contains("for"),
        "8.6 must not advertise for: {message}"
    );

    let mut new = at(TclVersion::V9_0);
    let (code, message) = run(&mut new, "array f x");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "wrong # args: should be \"array for {key value} arrayName script\""
    );
}

/// `file home`/`tempdir`/`tildeexpand` are Tcl 9; pinned here for this engine
/// too, matching the VM's own coverage.
///
/// tclsh8.6.16:  file te x -> a channel   (`tempfile`)
/// tclsh9.0.4:   file te x -> unknown or ambiguous subcommand "te": must be
///                            … tail, tempdir, tempfile, tildeexpand, …
#[test]
fn file_tempfile_prefix_is_unique_before_tcl9() {
    let mut old = at(TclVersion::V8_6);
    let (code, channel) = run(&mut old, "file te x");
    assert_eq!(code, Code::Ok, "{channel}");
    assert!(channel.starts_with("file"), "a channel name: {channel}");

    let mut new = at(TclVersion::V9_0);
    let (code, message) = run(&mut new, "file te x");
    assert_eq!(code, Code::Error);
    assert!(
        message.contains("tempdir, tempfile, tildeexpand,"),
        "{message}"
    );
}

/// `binary encode`/`decode` (TIP 317) arrive in 8.6, and `encoding dirs` in
/// 8.5 — the same rule below the releases the rows above use.
///
/// tclsh8.5.19:  binary d base64 QQ== -> bad option "d": must be format or scan
/// tclsh8.6.16:  binary d base64 QQ== -> A
/// tclsh8.4.20:  encoding d           -> bad option "d": must be convertfrom,
///                                       convertto, names, or system
/// tclsh8.5.19:  encoding d           -> the encoding directory list
///
/// The *sentence* differs below 8.6 — C only made these ensembles in 8.6, so
/// 8.4/8.5 word the miss `bad option` — which this engine does not model; it
/// speaks the ensemble sentence at every release. What the rows pin is the
/// resolution and the enumeration, not that older wording.
#[test]
fn binary_and_encoding_tables_follow_the_emulated_release() {
    let mut old = at(TclVersion::V8_5);
    let (code, message) = run(&mut old, "binary d base64 QQ==");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        // Two entries still take the ensemble owner's comma before `or`.
        "unknown or ambiguous subcommand \"d\": must be format, or scan"
    );
    assert_eq!(
        run(&mut old, "encoding d").0,
        Code::Ok,
        "`dirs` exists from 8.5"
    );

    let mut new = at(TclVersion::V8_6);
    assert_eq!(
        run(&mut new, "binary d base64 QQ=="),
        (Code::Ok, "A".to_string())
    );

    let mut ancient = at(TclVersion::V8_4);
    let (code, message) = run(&mut ancient, "encoding d");
    assert_eq!(code, Code::Error);
    assert_eq!(
        message,
        "unknown or ambiguous subcommand \"d\": must be convertfrom, convertto, names, or system"
    );
}

/// `tcl::unsupported::representation` (format-20.1's probe) with addresses
/// and counts masked. tclsh 8.4.20 and 8.5.19 have no such command; from 8.6
/// a constant `dict create` stays a dict through `format %s`, and a double's
/// internal rep is its `%g` from 9.0 and its bits in 8.6. This engine's values
/// often carry a string rep where C's have none, so the string clause is
/// checked only where tclsh has one.
// The probe branches with `if`, which the no-libtommath build lacks.
#[cfg(have_tommath)]
#[test]
fn representation_reports_the_value_as_each_release_does() {
    const SCRIPT: &str = r#"if {[catch {tcl::unsupported::representation x} m]} {
    puts $m
} else {
    proc rep {v} {
        set d [tcl::unsupported::representation $v]
        regsub -all {0x[0-9a-f]+|\(nil\)} [regsub {refcount of [0-9]+} $d {refcount of N}] P
    }
    set x [dict create a b c d]
    format %s $x
    puts [string match {value is a dict *} [tcl::unsupported::representation $x]]
    puts [rep [expr {1.5 * 2}]]
    puts [rep [list a b]]
    set i 42
    incr i
    puts [rep $i]
    puts [rep abcdefghijklmnopq]
    catch {tcl::unsupported::representation} m
    puts $m
    catch {::tcl::unsupported::representation a b} m
    puts $m
}
"#;
    let lines = |version| {
        let mut interp = at(version);
        let src = format!(
            "set ::__out {{}}\nproc puts {{s}} {{append ::__out $s \\n}}\n{SCRIPT}\nset ::__out"
        );
        let (code, out) = run(&mut interp, &src);
        assert_eq!(code, Code::Ok, "{version:?}: {out}");
        out.lines().map(str::to_owned).collect::<Vec<_>>()
    };
    for version in [TclVersion::V8_4, TclVersion::V8_5] {
        assert_eq!(
            lines(version),
            ["invalid command name \"tcl::unsupported::representation\""],
            "{version:?}"
        );
    }
    for (version, double_rep) in [
        (TclVersion::V8_6, "P:P"),
        (TclVersion::V9_0, "3"),
        (TclVersion::V9_1, "3"),
    ] {
        let out = lines(version);
        assert_eq!(out.len(), 7, "{version:?}: {out:?}");
        assert_eq!(out[0], "1", "{version:?}: format-20.1");
        let head = |kind: &str| {
            format!(
                "value is a {kind} with a refcount of N, object pointer at P, internal representation "
            )
        };
        assert!(
            out[1].starts_with(&format!("{}{double_rep},", head("double"))),
            "{version:?}: {}",
            out[1]
        );
        assert!(
            out[2].starts_with(&format!("{}P:P,", head("list"))),
            "{version:?}: {}",
            out[2]
        );
        assert!(
            out[3].starts_with(&format!("{}P:P,", head("int"))),
            "{version:?}: {}",
            out[3]
        );
        assert_eq!(
            out[4],
            "value is a pure string with a refcount of N, object pointer at P, string representation \"abcdefghijklm...\""
        );
        assert_eq!(
            out[5],
            "wrong # args: should be \"tcl::unsupported::representation value\""
        );
        assert_eq!(
            out[6],
            "wrong # args: should be \"::tcl::unsupported::representation value\""
        );
    }
}

/// `tk` runs on its 8.6 core, so a tk pin answers every subcommand gate as a
/// tcl8.6 pin does, though its surface spans the whole release ladder: Tcl 9's
/// `string insert`, `dict getdef`, `array for`, `array default`, `info
/// cmdtype`, `chan isbinary`, `file home` and `package files` are not there,
/// and `package f` is still `forget` (#2315).
#[test]
fn a_tk_pin_gates_subcommands_at_its_86_point() {
    let mut tk = Interp::new();
    tk.set_dialect_profile(tcl_dialect::DialectProfile::tk());
    let mut release = at(TclVersion::V8_6);
    for script in [
        "string insert abc 1 X",
        "dict getdef {a 1} a d",
        "array for {k v} x {}",
        "array default get x",
        "info cmdtype set",
        "chan isbinary stdout",
        "file home",
        "package files Tcl",
        "package f Nope",
        "string cat a b",
    ] {
        assert_eq!(
            run(&mut tk, script),
            run(&mut release, script),
            "{script} under a tk pin"
        );
    }
}

#[test]
fn a_tk_pin_exposes_only_the_tcl_commands_in_its_running_core() {
    let mut tk = Interp::new();
    tk.set_dialect_profile(tcl_dialect::DialectProfile::tk());
    assert_eq!(
        run(&mut tk, "info commands lseq"),
        (Code::Ok, String::new())
    );
    assert_eq!(
        run(&mut tk, "lseq 1 3"),
        (Code::Error, "invalid command name \"lseq\"".to_owned())
    );
    assert_eq!(run(&mut tk, "list a b"), (Code::Ok, "a b".to_owned()));
}

#[test]
fn qualified_ensemble_members_follow_their_release() {
    let script = "list [info commands ::tcl::array::for] [info commands ::tcl::string::insert]";
    for version in TclVersion::ALL {
        let mut interp = at(version);
        let expected = if version >= TclVersion::V9_0 {
            "::tcl::array::for ::tcl::string::insert"
        } else {
            "{} {}"
        };
        assert_eq!(
            run(&mut interp, script),
            (Code::Ok, expected.to_owned()),
            "{version:?}"
        );
    }
    let mut interp = at(TclVersion::V9_0);
    let run_members = r#"array set a {key value}; ::tcl::array::for {k v} a {set seen [list $k $v]}; list $seen [::tcl::string::insert abc 1 X]"#;
    assert_eq!(
        run(&mut interp, run_members),
        (Code::Ok, "{key value} aXbc".to_owned())
    );
}

/// The subcommand list a "must be ..." refusal names, or `None` where the
/// answer is no such refusal.
fn refusal_table(out: &str) -> Option<Vec<String>> {
    let (_, list) = out.split_once("must be ")?;
    Some(
        list.split(", ")
            .map(|word| word.trim_start_matches("or ").to_string())
            .collect(),
    )
}

/// A vendor pin answers each ensemble gate from its own registry store, and
/// where that store does not describe the command it answers under the plain
/// release it emulates rather than with the engine's whole table: no table
/// under an iRules or Cadence pin names a subcommand its release lacks, and
/// iRules' `trace` has only the three legacy forms (#2315).
#[test]
fn vendor_pins_admit_no_subcommand_their_release_lacks() {
    let resolve =
        |name: &str| tcl_registry::model::ingress::resolve_environment(name).analyser_profile();
    for vendor in [
        tcl_dialect::DialectProfile::irules(),
        resolve("cadence-eda-tcl"),
    ] {
        let mut pinned = Interp::new();
        pinned.set_dialect_profile(vendor);
        let mut release = at(vendor.vm_runtime_version);
        for cmd in [
            "string",
            "dict",
            "info",
            "binary",
            "encoding",
            "file",
            "package",
            "array",
            "chan",
            "namespace",
            "trace",
        ] {
            let script = format!("{cmd} zzbogus");
            let (_, at_vendor) = run(&mut pinned, &script);
            let (_, at_release) = run(&mut release, &script);
            let (Some(vendor_table), Some(release_table)) =
                (refusal_table(&at_vendor), refusal_table(&at_release))
            else {
                continue;
            };
            for sub in &vendor_table {
                assert!(
                    release_table.contains(sub),
                    "{} admits `{cmd} {sub}`, which {:?} lacks: {at_vendor}",
                    vendor.name,
                    vendor.vm_runtime_version
                );
            }
        }
    }
    let mut irules = Interp::new();
    irules.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert_eq!(
        refusal_table(&run(&mut irules, "trace zzbogus").1),
        Some(vec!["variable".into(), "vdelete".into(), "vinfo".into()])
    );
}

#[test]
fn invokehidden_enters_a_namespace_frame() {
    let script = r"namespace eval ::dst {set v selected}
namespace eval ::caller {
    namespace eval dst {set v nested}
    proc probe {} {
        set v local
        list [interp invokehidden {} -namespace dst append v] $v [namespace current]
    }
}
interp hide {} append
::caller::probe
";
    for release in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        assert_eq!(
            run(&mut at(release), script),
            (Code::Ok, "selected local ::caller".to_owned()),
            "{release:?}"
        );
    }
}
