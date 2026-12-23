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

//! `regexp` / `regsub` command-level behaviour, covering Tcl 9's
//! `regexp.test` / `regexpComp.test` cases, run end-to-end through the VM (which
//! drives the pure-Rust `tcl-regex` ARE engine). Each expected value was
//! captured from real `tclsh` 9.0.3, so this exercises the full command stack
//! — option parsing, the match/advance loop, `-all`/`-inline`/`-indices`/
//! `-start`/`-line`/`-nocase`, submatch-variable assignment, and the `regsub`
//! substitution-spec expansion — over the faithful engine.

// The case table keeps uniform `r#"…"#` delimiters so patterns with and
// without embedded quotes line up; a few don't strictly need the hashes.
#![allow(clippy::needless_raw_string_hashes)]

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use tcl_codegen::codegen::codegen_module;
use tcl_compile::compile_service::BytecodeCompileService;
use tcl_lowering::cfg_builder::build_cfg_codegen;
use tcl_lowering::lowering::lower_to_ir;
use tcl_registry::CommandRegistry;

#[derive(Clone)]
struct Capture(Rc<RefCell<Vec<u8>>>);
impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Compile + run `src`; return `(ok, result)`.
fn run(src: &str) -> (bool, String) {
    let registry = CommandRegistry::build_default();
    let ir = lower_to_ir(src, registry.facts());
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, registry.facts()).expect("original source namespace");
    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm = tcl_vm::test_support::native_vm_with_output(Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let c = vm.run_module(&asm);
    (c.code.is_ok(), c.result.to_str().to_string())
}

/// `(Tcl source, expected result)` — every expected value verified against
/// `tclsh` 9.0.3.
const CASES: &[(&str, &str)] = &[
    (r#"regexp ab*c aaabbbccc"#, "1"),
    // `-about` end to end, including the `re_info` flag list the engine
    // records as it compiles — the half that needs `AreEngine::info_names`,
    // and the half Tcl's own `regexp-20.2` cannot discriminate because its
    // pattern has no flags. tclsh8.6.18 and tclsh9.0.4 agree on all three.
    (r#"regexp -about {a(b)c}"#, "1 {}"),
    (r#"regexp -about {(?:a)}"#, "0 REG_UNONPOSIX"),
    (r#"regexp -about {}"#, "0 {REG_UUNSPEC REG_UEMPTYMATCH}"),
    (r#"regexp -inline {a(b*)c} xabbbcx"#, "abbbc bbb"),
    (r#"regexp -indices -inline {a(b*)c} xabbbcx"#, "{1 5} {2 4}"),
    (r#"regexp -all -inline {[0-9]+} "a12b345c""#, "12 345"),
    (
        r#"list [regexp {(a)(b)?(c)} ac m a b c] $m $a $b $c"#,
        "1 ac a {} c",
    ),
    (r#"regexp -nocase {abc} XABCY"#, "1"),
    (r#"regexp -- -foo -foo"#, "1"),
    (r#"set s "a\nb"; regexp -line {^b} $s"#, "1"),
    (r#"regexp {^b} "a\nb""#, "0"),
    (r#"regexp -all -inline {a.} "axaybz""#, "ax ay"),
    (r#"regexp -start 3 {a} "aaaaa""#, "1"),
    (r#"regsub {b+} aabbbcc X"#, "aaXcc"),
    (r#"regsub -all {b} aabbbcc X"#, "aaXXXcc"),
    (r#"regsub {(a)(b)} ab {\2\1}"#, "ba"),
    (r#"regsub -all {[abc]} "abcd" {[&]}"#, "[a][b][c]d"),
    (r#"regsub -nocase {ABC} xabcy Q"#, "xQy"),
    // Word edges and classes — not expressible in an approximate regex engine.
    (r#"regexp {\mfoo\M} "a foo b""#, "1"),
    (r#"regexp {\w+} "  hi_there! ""#, "1"),
    // POSIX longest-match submatch semantics (differs from Perl leftmost-first).
    (r#"regexp -inline {(a*)(a*)} aaa"#, "aaa aaa {}"),
    (r#"regexp {(a|ab)(c|bcd)(d*)} abcd"#, "1"),
    (r#"regexp -inline {(a|ab)(c|bcd)(d*)} abcd"#, "abcd ab c d"),
    (r#"regexp {[[:digit:]]+} "ab123""#, "1"),
    (r#"regsub -all {(\w)(\w)} abcd {\2\1}"#, "badc"),
    (r#"regexp -inline {(\w+)@(\w+)} foo@bar"#, "foo@bar foo bar"),
    (r#"regsub {^} abc >"#, ">abc"),
    (r#"regexp -all -inline -indices {a} aXa"#, "{0 0} {2 2}"),
    (r#"regexp (?n)^b "a\nb""#, "1"),
    (
        r#"catch {regexp (*) x} e; set e"#,
        "cannot compile regular expression pattern: invalid quantifier operand",
    ),
];

#[test]
fn regexp_command_corpus() {
    crate::install_surfaces();
    let mut failures = Vec::new();
    for (src, expected) in CASES {
        let (ok, result) = run(src);
        if !ok || &result != expected {
            failures.push(format!(
                "  src=`{src}`\n    got ok={ok} result={result:?}, expected {expected:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} regexp/regsub command cases failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Compile + run `src` pinned to `version` (the release the VM reports and
/// the profile the compiler uses), returning `(ok, result)` — `regsub`'s
/// `-command` option only exists from 9.0, so its refusal needs a VM that is
/// not 9.0.
fn run_for_version(src: &str, version: tcl_dialect::TclVersion) -> (bool, String) {
    let profile = tcl_registry::model::ingress::resolve_environment(version.dialect_profile_name())
        .analyser_profile();
    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm =
        tcl_vm::test_support::native_vm_for_profile(profile, Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let c = vm.try_eval_source(src).expect("original source provider");
    (
        c.code.is_ok(),
        String::from_utf8_lossy(
            &tcl_syntax::value::ValueOps::native_string_bytes(&mut vm, &c.result)
                .expect("result string"),
        )
        .into_owned(),
    )
}

/// `regsub -command` evaluates the prefix once per substitution with the whole
/// match and each submatch appended. Verified on tclsh 9.0.4 and 9.1b0:
///
/// ```text
/// % regsub -command {.x.} {abcxdef} {string length}
/// ab3ef
/// % regsub -command -all {(.)(.)} {abcdef} {list ,}
/// , ab a b, cd c d, ef e f
/// % regsub -command {(a)|(b)} ab {list <}
/// < a a {}b
/// % set n [regsub -command {.x.} abcxdef {string length} out]; list $n $out
/// 1 ab3ef
/// % regsub -command {z} abc {string toupper}
/// abc
/// ```
#[test]
fn regsub_command_evaluates_the_prefix() {
    crate::install_surfaces();
    let cases: &[(&str, &str)] = &[
        (
            r#"regsub -command {.x.} {abcxdef} {string length}"#,
            "ab3ef",
        ),
        (
            r#"regsub -command -all {(.)(.)} {abcdef} {list ,}"#,
            ", ab a b, cd c d, ef e f",
        ),
        // A submatch that did not participate is an empty word, not a missing
        // one — the prefix still sees one word per submatch.
        (r#"regsub -command {(a)|(b)} ab {list <}"#, "< a a {}b"),
        (
            r#"set n [regsub -command {.x.} abcxdef {string length} out]; list $n $out"#,
            "1 ab3ef",
        ),
        // A pattern that never matches never calls the prefix.
        (r#"regsub -command {z} abc {string toupper}"#, "abc"),
    ];
    for (src, want) in cases {
        let (ok, result) = run(src);
        assert!(ok, "script errored: {result}\n  src: {src}");
        assert_eq!(&result.as_str(), want, "for script: {src}");
    }
}

/// A script error inside the `-command` prefix propagates, and C's context
/// frame is appended to `errorInfo`. tclsh 9.0.4 / 9.1b0:
///
/// ```text
/// % proc boomp args { error boom }
/// % catch {regsub -command {.x.} abcxdef boomp} e; set ::errorInfo
/// boom
///     while executing
/// "error boom "
///     (procedure "boomp" line 1)
///     invoked from within
/// "boomp cxd"
///     (-command substitution computation script)
///     invoked from within
/// "regsub -command {.x.} abcxdef boomp"
/// ```
///
#[test]
fn regsub_command_error_appends_the_c_error_info_trailer() {
    crate::install_surfaces();
    let (ok, result) = run(r#"proc boomp args { error boom }
           catch {regsub -command {.x.} abcxdef boomp} e
           list $e $::errorInfo"#);
    assert!(ok, "script errored: {result}");
    let (msg, info) = result
        .split_once(' ')
        .expect("the list is the message then the trace");
    assert_eq!(msg, "boom");
    assert_eq!(
        info,
        "{boom\n    while executing\n\"error boom \"\n    (procedure \"boomp\" line 1)\n    \
         invoked from within\n\"boomp cxd\"\n    \
         (-command substitution computation script)\n    invoked from within\n\"regsub -command \
         {.x.} abcxdef boomp\"}"
    );
}

/// A non-error completion code from the prefix propagates untouched, with no
/// `errorInfo` trailer. tclsh 9.0.4:
///
/// ```text
/// % proc q args { return -code continue }
/// % catch {regsub -command {.x.} {abcxdef} q} r
/// 4
/// % info exists ::errorInfo
/// 0
/// ```
#[test]
fn regsub_command_non_error_code_propagates_untouched() {
    crate::install_surfaces();
    let (ok, result) = run(r#"proc q args { return -code continue }
           list [catch {regsub -command {.x.} {abcxdef} q} r] $r [info exists ::errorInfo]"#);
    assert!(ok, "script errored: {result}");
    assert_eq!(result, "4 {} 0");
}

/// `-command` is a 9.0 option: before it, `regsub` rejects it in that
/// release's own noun and enumeration. The VM passes its pinned release to
/// the core, so the refusal follows `info patchlevel`:
///
/// ```text
/// $ tclsh8.4 / tclsh8.5   (8.4.20 / 8.5.19)
/// % catch {regsub -command {a} abc {string toupper}} r; set r
/// bad switch "-command": must be -all, -nocase, -expanded, -line, -linestop, -lineanchor, -start, or --
/// $ tclsh8.6              (8.6.18)
/// bad option "-command": must be -all, -nocase, -expanded, -line, -linestop, -lineanchor, -start, or --
/// $ tclsh9.0 / tclsh9.1   (9.0.4 / 9.1b0)
/// Abc
/// ```
#[test]
fn regsub_command_is_a_9_0_option() {
    const ENUM: &str =
        "must be -all, -nocase, -expanded, -line, -linestop, -lineanchor, -start, or --";
    use tcl_dialect::TclVersion;
    crate::install_surfaces();
    let src = r#"regsub -command {a} abc {string toupper}"#;
    for (version, want) in [
        (
            TclVersion::V8_4,
            format!(r#"bad switch "-command": {ENUM}"#),
        ),
        (
            TclVersion::V8_5,
            format!(r#"bad switch "-command": {ENUM}"#),
        ),
        (
            TclVersion::V8_6,
            format!(r#"bad option "-command": {ENUM}"#),
        ),
    ] {
        let (ok, result) = run_for_version(src, version);
        assert!(!ok, "{version:?}: expected a refusal, got {result}");
        assert_eq!(result, want, "for {version:?}");
    }
    for version in [TclVersion::V9_0, TclVersion::V9_1] {
        let (ok, result) = run_for_version(src, version);
        assert!(ok, "{version:?}: {result}");
        assert_eq!(result, "Abc", "for {version:?}");
    }
}

/// `regsub -all {}` substitutes once before each of the release's characters
/// (#2170): `string length` under its `StringCharacterModel`, never one more
/// at end-of-string. The observation is `{counts points}`: for U+1D11E and
/// `a<U+1D11E>b`, the count and the output's length, then the output's code
/// points through `split`.
///
/// tclsh builds the subject with `encoding convertfrom utf-8` on its four
/// bytes, which every release reads alike under any system encoding
/// (measured with `LANG=C.UTF-8` and unset); the VM gets it as a literal,
/// which every release of tclsh reads the same way under a UTF-8 locale.
/// 8.6's output puts a replacement between the surrogate halves, which a
/// Rust string cannot hold apart, so on 8.6 only the counts are compared
/// and our points are the documented boundary (both replacements before the
/// pair).
#[test]
fn regsub_literal_empty_pattern_walks_the_releases_characters() {
    const OBSERVE: &str =
        "proc cps v {set r {}; foreach c [split $v {}] {lappend r [scan $c %c]}; return $r}
set counts {}
set points {}
foreach s [list $g a${g}b] {
    lappend counts [regsub -all {} $s X out] [string length $out]
    lappend points [cps $out]
}
set answer [list $counts $points]
";
    const TCL8: &str = "{4 8 6 12} {{88 240 88 157 88 132 88 158} \
                        {88 97 88 240 88 157 88 132 88 158 88 98}}";
    const TCL86: &str = "{2 4 4 8} {{88 88 119070} {88 97 88 88 119070 88 98}}";
    const TCL9: &str = "{1 2 3 6} {{88 119070} {88 97 88 119070 88 98}}";
    use tcl_dialect::TclVersion;
    crate::install_surfaces();
    for (version, want) in [
        (TclVersion::V8_4, TCL8),
        (TclVersion::V8_5, TCL8),
        (TclVersion::V8_6, TCL86),
        (TclVersion::V9_0, TCL9),
        (TclVersion::V9_1, TCL9),
    ] {
        let (ok, ours) = run_for_version(&format!("set g \"\u{1D11E}\"\n{OBSERVE}"), version);
        assert!(ok, "{version:?}: {ours}");
        assert_eq!(ours, want, "{version:?}");
        let Some(tclsh) = tcl_test_support::witness_tclsh(version) else {
            continue;
        };
        let script = format!(
            "set g [encoding convertfrom utf-8 \"\\xf0\\x9d\\x84\\x9e\"]\n{OBSERVE}puts $answer\n"
        );
        let theirs = tcl_test_support::run_script(&tclsh.path, script.as_bytes())
            .expect("tclsh runs")
            .strict_text()
            .expect("tclsh answers");
        if version == TclVersion::V8_6 {
            let counts = |answer: &str| answer.split('}').next().map(str::to_owned);
            assert_eq!(counts(&ours), counts(&theirs), "{version:?} counts");
        } else {
            assert_eq!(ours, theirs, "{version:?} against tclsh");
        }
    }
}

/// `\z` is an end-of-string anchor from Tcl 9.1.0 on, through every command
/// that compiles an ARE; earlier releases reject it. Verified on tclsh 9.1.0,
/// 9.0.4 and 8.6.18.
#[test]
fn z_anchor_is_a_9_1_escape() {
    use tcl_dialect::TclVersion;
    crate::install_surfaces();
    let cases: &[(&str, &str)] = &[
        (r"regexp {a\z} xa", "1"),
        ("regexp -line {a\\z} \"a\\nb\"", "0"),
        (r"regsub {a\z} xaa b", "xab"),
        (r"lsearch -regexp {ab xa} {a\z}", "1"),
        (
            r"switch -regexp xa {{a\z} {set r hit} default {set r miss}}",
            "hit",
        ),
        (r"proc p s {regexp {a\z} $s}; p xa", "1"),
    ];
    for &(src, want) in cases {
        let (ok, result) = run_for_version(src, TclVersion::V9_1);
        assert!(ok, "9.1 `{src}`: {result}");
        assert_eq!(result, want, "9.1 `{src}`");
        for (version, verb) in [(TclVersion::V8_6, "couldn't"), (TclVersion::V9_0, "cannot")] {
            let (ok, result) = run_for_version(src, version);
            assert!(!ok, "{version:?} `{src}` must reject \\z, got {result}");
            assert_eq!(
                result,
                format!(r"{verb} compile regular expression pattern: invalid escape \ sequence"),
                "{version:?} `{src}`"
            );
        }
    }
    let (ok, result) = run_for_version(r"regexp {[\z]} z", TclVersion::V9_1);
    assert!(!ok, "9.1 still rejects a bracketed \\z, got {result}");
}

/// Tcl 9.0 reworded the compile-error prefix from `couldn't` to `cannot`, for
/// every command that compiles an ARE. Verified on tclsh 8.4.20, 8.5.19,
/// 8.6.18, 9.0.4 and 9.1.0:
///
/// ```text
/// % regexp {(} x
/// couldn't compile regular expression pattern: parentheses () not balanced
/// ```
#[test]
fn compile_error_prefix_follows_the_release() {
    use tcl_dialect::TclVersion;
    crate::install_surfaces();
    let cases = [
        "regexp {(} x",
        "regexp -about {(}",
        "regsub {(} x y",
        "lsearch -regexp {a b} (",
        "switch -regexp xa {( {set r hit}}",
        "proc p s {regexp {(} $s}; p x",
        "set r [regexp {(} x]",
        "proc q s {set r [regexp {(} $s]}; q x",
    ];
    for (version, verb) in [
        (TclVersion::V8_4, "couldn't"),
        (TclVersion::V8_5, "couldn't"),
        (TclVersion::V8_6, "couldn't"),
        (TclVersion::V9_0, "cannot"),
        (TclVersion::V9_1, "cannot"),
    ] {
        for src in cases {
            let (ok, result) = run_for_version(src, version);
            assert!(!ok, "{version:?} `{src}` must not compile, got {result}");
            assert_eq!(
                result,
                format!("{verb} compile regular expression pattern: parentheses () not balanced"),
                "{version:?} `{src}`"
            );
        }
    }
}

#[test]
fn regexp_iteration_uses_the_selected_release_subject_boundary() {
    use tcl_dialect::TclVersion::{V9_0, V9_1};
    for (script, nine_zero, nine_one) in [
        (r"regexp -all -inline {a*} ab", "a {} {}", "a {}"),
        (
            r"regexp -all -inline -indices -start 2 {\A\w} abcde",
            "{2 2}",
            "{2 2} {3 3} {4 4}",
        ),
        (r"regexp -all -inline {\m\w} {ab cd}", "a c", "a b c d"),
        (r"regsub -all {\Aa} aabbcc b", "babbcc", "bbbbcc"),
    ] {
        assert_eq!(
            run_for_version(script, V9_0),
            (true, nine_zero.to_owned()),
            "{script}"
        );
        assert_eq!(
            run_for_version(script, V9_1),
            (true, nine_one.to_owned()),
            "{script}"
        );
    }
}
