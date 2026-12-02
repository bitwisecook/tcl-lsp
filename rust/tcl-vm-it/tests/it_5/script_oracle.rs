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

//! Guest scripts run in the VM and compared with the real shells.
//!
//! Each group under `tests/data/script_oracle/` holds `cases.tcl` (cases
//! headed `## name`, each named after the former `tcl-vm` unit test whose
//! behaviour it observes) and one capture per shell, written by that
//! directory's `capture.py`: tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0,
//! or jimsh 0.84 for the Jim groups. Each case runs in a fresh interpreter
//! of the matching release, with its scripted libraries loaded as the shell
//! starts, inside [`DRIVER_HEAD`]/[`DRIVER_TAIL`], and the
//! driver's line (completion code, result, and `errorCode` after an error)
//! must equal the shell's. Jim lines are compared as bytes, kept as `hex:`
//! text in the capture when they are not UTF-8.
//!
//! These replace the unit tests item 264a took out of `tcl-vm`: each case
//! is the script-level observation of what such a test asserted through
//! private VM state (plan item 499 records the rest).

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Keep in step with `driver` in `tests/data/script_oracle/capture.py`.
const DRIVER_HEAD: &str = "set __code [catch {\n";
const DRIVER_TAIL: &str = "} __result]\n\
     if {$__code == 1 && [info exists ::errorCode]} {set __ec $::errorCode} else {set __ec {}}\n\
     set __line [list $__code $__result $__ec]\n";

/// The VM release a shell capture answers for.
fn release(shell: &str) -> &'static str {
    for (prefix, release) in [
        ("tclsh-8.4.", "tcl8.4"),
        ("tclsh-8.5.", "tcl8.5"),
        ("tclsh-8.6.", "tcl8.6"),
        ("tclsh-9.0.", "tcl9.0"),
        ("tclsh-9.1.", "tcl9.1"),
        ("jimsh-", "jim"),
    ] {
        if shell.starts_with(prefix) {
            return release;
        }
    }
    panic!("no release for shell capture {shell}")
}

fn cases(text: &str) -> Vec<(&str, String)> {
    let mut out: Vec<(&str, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        if let Some(header) = line.strip_prefix("## ") {
            let name = header.split_whitespace().next().expect("a case name");
            out.push((name, String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
        }
    }
    out
}

/// The captured cases write their scratch files as `set name /tmp/<file>`;
/// each run gets its own name for them, so parallel or sharded runs of the
/// same case cannot collide, and the files are removed after the case even
/// when it stops early. No case's answer prints the name.
fn private_scratch_paths(
    body: &str,
    group: &str,
    shell: &str,
    case: &str,
) -> (String, Vec<std::path::PathBuf>) {
    let mut paths = Vec::new();
    let body = body
        .split_inclusive('\n')
        .map(|line| match line.strip_prefix("set name /tmp/") {
            Some(file) => {
                let path = std::env::temp_dir().join(format!(
                    "{}-{group}-{shell}-{case}-{}",
                    std::process::id(),
                    file.trim_end()
                ));
                let line = format!("set name {{{}}}\n", path.display());
                paths.push(path);
                line
            }
            None => line.to_owned(),
        })
        .collect();
    (body, paths)
}

/// A case whose VM answer is known to differ from one shell's, kept out of
/// the comparison until the named plan item is done. The check fails once
/// the two agree, so the entry is removed with the fix.
pub(crate) struct Divergence {
    pub case: &'static str,
    pub shell: &'static str,
    pub plan_item: u32,
}

/// Run every case of `group` in the VM against each `(shell, capture)`.
pub(crate) fn check(
    group: &str,
    text: &str,
    captures: &[(&str, &str)],
    divergences: &[Divergence],
) {
    crate::install_surfaces();
    let cases = cases(text);
    assert!(!cases.is_empty(), "{group}: no cases");
    let mut failures = Vec::new();
    for (shell, capture) in captures {
        let answers: BTreeMap<String, String> =
            serde_json::from_str(capture).expect("a capture map");
        assert_eq!(
            answers.len(),
            cases.len(),
            "{group}/{shell}: capture is stale; rerun capture.py"
        );
        let profile = tcl_vm::test_support::profile(release(shell));
        for (name, body) in &cases {
            let wanted = answers
                .get(*name)
                .unwrap_or_else(|| panic!("{group}/{shell}: no capture for {name}"));
            let (body, scratch) = private_scratch_paths(body, group, shell, name);
            let mut vm = crate::fixture::distribution(profile);
            let evaluated = vm.eval_source(&format!("{DRIVER_HEAD}{body}{DRIVER_TAIL}"));
            for path in &scratch {
                let _ = std::fs::remove_file(path);
            }
            let line = match evaluated {
                Ok(completion) if shell.starts_with("jimsh-") => {
                    let bytes = crate::fixture::bytes(&vm, &completion.result);
                    String::from_utf8(bytes).unwrap_or_else(|error| {
                        let hex = error
                            .as_bytes()
                            .iter()
                            .fold(String::new(), |mut hex, byte| {
                                write!(hex, "{byte:02x}").unwrap();
                                hex
                            });
                        format!("hex:{hex}")
                    })
                }
                Ok(completion) => completion.result.to_str().to_string(),
                Err(error) => format!("<vm error: {error:?}>"),
            };
            let known = divergences
                .iter()
                .find(|known| known.case == *name && known.shell == *shell);
            match (line == *wanted, known) {
                (true, None) | (false, Some(_)) => {}
                (true, Some(known)) => failures.push(format!(
                    "{group}/{shell} {name}: now agrees; remove the divergence for plan item {}",
                    known.plan_item
                )),
                (false, None) => failures.push(format!(
                    "{group}/{shell} {name}:\n    vm:    {line}\n    shell: {wanted}"
                )),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

macro_rules! oracle_group {
    ($test:ident, $dir:literal, [$($shell:literal),+ $(,)?], $divergences:expr) => {
        #[test]
        fn $test() {
            crate::install_surfaces();
            check(
                $dir,
                include_str!(concat!("../data/script_oracle/", $dir, "/cases.tcl")),
                &[$((
                    $shell,
                    include_str!(concat!("../data/script_oracle/", $dir, "/", $shell, ".json")),
                )),+],
                $divergences,
            );
        }
    };
}

macro_rules! tclsh_group {
    ($test:ident, $dir:literal, $divergences:expr) => {
        oracle_group!(
            $test,
            $dir,
            [
                "tclsh-8.4.20",
                "tclsh-8.5.19",
                "tclsh-8.6.18",
                "tclsh-9.0.4",
                "tclsh-9.1.0"
            ],
            $divergences
        );
    };
}

macro_rules! jimsh_group {
    ($test:ident, $dir:literal, $divergences:expr) => {
        oracle_group!($test, $dir, ["jimsh-0.84"], $divergences);
    };
}

tclsh_group!(namespace_scripts_match_tclsh, "namespace", &[]);
jimsh_group!(jim_scripts_match_jimsh, "jim", JIM_DIVERGENCES);
tclsh_group!(binary_scripts_match_tclsh, "binary", &[]);
tclsh_group!(command_scripts_match_tclsh, "command", COMMAND_DIVERGENCES);
tclsh_group!(expr_scripts_match_tclsh, "expr", EXPR_DIVERGENCES);
tclsh_group!(
    variable_scripts_match_tclsh,
    "variables",
    VARIABLES_DIVERGENCES
);
tclsh_group!(interp_scripts_match_tclsh, "interp", &[]);
tclsh_group!(oo_scripts_match_tclsh, "oo", OO_DIVERGENCES);
tclsh_group!(
    list_and_string_scripts_match_tclsh,
    "lists_strings",
    LISTS_STRINGS_DIVERGENCES
);
tclsh_group!(io_scripts_match_tclsh, "io", IO_DIVERGENCES);
tclsh_group!(control_scripts_match_tclsh, "control", CONTROL_DIVERGENCES);

/// Known divergences of the `command` group.
const COMMAND_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "c84_primitive_failure_boolean_getter_error_code",
        shell: "tclsh-8.4.20",
        plan_item: 522,
    },
    Divergence {
        case: "c84_primitive_failure_boolean_getter_error_code",
        shell: "tclsh-8.5.19",
        plan_item: 522,
    },
    Divergence {
        case: "c84_primitive_failure_boolean_getter_error_code",
        shell: "tclsh-8.6.18",
        plan_item: 522,
    },
    Divergence {
        case: "c84_primitive_failure_boolean_getter_error_code",
        shell: "tclsh-9.0.4",
        plan_item: 522,
    },
    Divergence {
        case: "c84_primitive_failure_boolean_getter_error_code",
        shell: "tclsh-9.1.0",
        plan_item: 522,
    },
    Divergence {
        case: "c84_primitive_failure_int_getter_error_code",
        shell: "tclsh-8.6.18",
        plan_item: 523,
    },
    Divergence {
        case: "incr_of_a_missing_array_element_follows_the_release",
        shell: "tclsh-8.4.20",
        plan_item: 523,
    },
];

/// Known divergences of the `control` group.
const CONTROL_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "subst_reports_an_unclosed_index",
        shell: "tclsh-8.6.18",
        plan_item: 520,
    },
    Divergence {
        case: "subst_reports_an_unclosed_index",
        shell: "tclsh-9.0.4",
        plan_item: 520,
    },
    Divergence {
        case: "subst_reports_an_unclosed_index",
        shell: "tclsh-9.1.0",
        plan_item: 520,
    },
];

/// Known divergences of the `expr` group.
const EXPR_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "cached_double_normalises_its_string",
        shell: "tclsh-8.4.20",
        plan_item: 521,
    },
    Divergence {
        case: "fixed_math_compiled_before_a_replacement",
        shell: "tclsh-8.4.20",
        plan_item: 521,
    },
    Divergence {
        case: "fixed_math_is_independent_of_same_spelled_commands",
        shell: "tclsh-8.4.20",
        plan_item: 521,
    },
    Divergence {
        case: "math_classification_and_boolean_workers",
        shell: "tclsh-8.5.19",
        plan_item: 520,
    },
    Divergence {
        case: "math_classification_and_boolean_workers",
        shell: "tclsh-8.6.18",
        plan_item: 520,
    },
    Divergence {
        case: "math_classification_and_boolean_workers",
        shell: "tclsh-9.0.4",
        plan_item: 520,
    },
    Divergence {
        case: "math_classification_and_boolean_workers",
        shell: "tclsh-9.1.0",
        plan_item: 520,
    },
    Divergence {
        case: "math_dispatch_keeps_integer_results",
        shell: "tclsh-8.5.19",
        plan_item: 520,
    },
    Divergence {
        case: "math_dispatch_keeps_integer_results",
        shell: "tclsh-8.6.18",
        plan_item: 520,
    },
    Divergence {
        case: "math_dispatch_keeps_integer_results",
        shell: "tclsh-9.0.4",
        plan_item: 520,
    },
    Divergence {
        case: "math_dispatch_keeps_integer_results",
        shell: "tclsh-9.1.0",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_sees_a_replaced_mathfunc_command",
        shell: "tclsh-8.4.20",
        plan_item: 521,
    },
    Divergence {
        case: "tcl84_expr_sees_a_replaced_mathfunc_command",
        shell: "tclsh-8.5.19",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_sees_a_replaced_mathfunc_command",
        shell: "tclsh-8.6.18",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_sees_a_replaced_mathfunc_command",
        shell: "tclsh-9.0.4",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_sees_a_replaced_mathfunc_command",
        shell: "tclsh-9.1.0",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_uses_the_release_math_table",
        shell: "tclsh-8.5.19",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_uses_the_release_math_table",
        shell: "tclsh-8.6.18",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_uses_the_release_math_table",
        shell: "tclsh-9.0.4",
        plan_item: 520,
    },
    Divergence {
        case: "tcl84_expr_uses_the_release_math_table",
        shell: "tclsh-9.1.0",
        plan_item: 520,
    },
];

/// Known divergences of the `io` group.
const IO_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "encoding_system_names",
        shell: "tclsh-8.4.20",
        plan_item: 524,
    },
    Divergence {
        case: "encoding_system_names",
        shell: "tclsh-8.5.19",
        plan_item: 524,
    },
    Divergence {
        case: "encoding_system_names",
        shell: "tclsh-8.6.18",
        plan_item: 524,
    },
    Divergence {
        case: "encoding_system_names",
        shell: "tclsh-9.0.4",
        plan_item: 524,
    },
    Divergence {
        case: "encoding_system_names",
        shell: "tclsh-9.1.0",
        plan_item: 524,
    },
    Divergence {
        case: "source_reads_and_closes_the_file",
        shell: "tclsh-8.4.20",
        plan_item: 524,
    },
    Divergence {
        case: "source_reads_and_closes_the_file",
        shell: "tclsh-8.5.19",
        plan_item: 524,
    },
    Divergence {
        case: "source_reads_and_closes_the_file",
        shell: "tclsh-8.6.18",
        plan_item: 524,
    },
    Divergence {
        case: "source_reads_and_closes_the_file",
        shell: "tclsh-9.0.4",
        plan_item: 524,
    },
    Divergence {
        case: "source_reads_and_closes_the_file",
        shell: "tclsh-9.1.0",
        plan_item: 524,
    },
];

/// Known divergences of the `jim` group.
const JIM_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "jim_catch_with_an_unsupported_mask",
        shell: "jimsh-0.84",
        plan_item: 527,
    },
    Divergence {
        case: "jim_info_body_of_a_procedure",
        shell: "jimsh-0.84",
        plan_item: 527,
    },
];

/// Known divergences of the `lists_strings` group.
const LISTS_STRINGS_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "prefix_error_options_are_checked_before_a_match",
        shell: "tclsh-8.4.20",
        plan_item: 520,
    },
    Divergence {
        case: "prefix_error_options_are_checked_before_a_match",
        shell: "tclsh-8.5.19",
        plan_item: 520,
    },
    Divergence {
        case: "prefix_numeric_key_and_table",
        shell: "tclsh-8.4.20",
        plan_item: 520,
    },
    Divergence {
        case: "prefix_numeric_key_and_table",
        shell: "tclsh-8.5.19",
        plan_item: 520,
    },
];

/// Known divergences of the `oo` group.
const OO_DIVERGENCES: &[Divergence] = &[
    Divergence {
        case: "object_eval_concatenates_its_arguments",
        shell: "tclsh-8.6.18",
        plan_item: 525,
    },
    Divergence {
        case: "object_eval_concatenates_its_arguments",
        shell: "tclsh-9.0.4",
        plan_item: 525,
    },
    Divergence {
        case: "object_eval_concatenates_its_arguments",
        shell: "tclsh-9.1.0",
        plan_item: 525,
    },
    Divergence {
        case: "object_eval_returns_its_script_result",
        shell: "tclsh-8.6.18",
        plan_item: 525,
    },
    Divergence {
        case: "object_eval_returns_its_script_result",
        shell: "tclsh-9.0.4",
        plan_item: 525,
    },
    Divergence {
        case: "object_eval_returns_its_script_result",
        shell: "tclsh-9.1.0",
        plan_item: 525,
    },
    Divergence {
        case: "original_abstract_metaclass_methods",
        shell: "tclsh-9.0.4",
        plan_item: 525,
    },
    Divergence {
        case: "original_abstract_metaclass_methods",
        shell: "tclsh-9.1.0",
        plan_item: 525,
    },
    Divergence {
        case: "variable_info_private_option",
        shell: "tclsh-8.6.18",
        plan_item: 525,
    },
];

/// Known divergences of the `variables` group.
const VARIABLES_DIVERGENCES: &[Divergence] = &[Divergence {
    case: "native_observer_read_trace_error_message",
    shell: "tclsh-8.4.20",
    plan_item: 526,
}];
