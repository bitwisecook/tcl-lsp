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

//! How the time of `tcl` verbs grows with their input.
//!
//! Each case runs one verb on an input and on one four times as long. Work done
//! once per item takes about four times as long; work repeated for every pair of
//! items takes sixteen. The bound between them leaves room for a loaded machine.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const GROWTH: usize = 4;
const LIMIT: f64 = 9.0;

/// One case at a time, so the cases do not slow each other.
static MACHINE: Mutex<()> = Mutex::new(());

fn lines(count: usize, line: impl Fn(usize) -> String) -> String {
    (0..count).map(|index| line(index) + "\n").collect()
}

fn run(verb: &[&str], file: &Path) -> Duration {
    let start = Instant::now();
    let status = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(verb)
        .args(["--dialect", "tcl9.0"])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("tcl runs");
    assert!(status.code().is_some_and(|code| code < 2), "{status}");
    start.elapsed()
}

fn fastest(verb: &[&str], file: &Path) -> Duration {
    (0..3).map(|_| run(verb, file)).min().unwrap_or_default()
}

/// Assert that `verb` on `source(count * GROWTH)` takes less than [`LIMIT`]
/// times as long as on `source(count)`, start-up excluded.
fn assert_grows_with_the_input(verb: &[&str], count: usize, source: impl Fn(usize) -> String) {
    let _alone = MACHINE.lock().unwrap_or_else(PoisonError::into_inner);
    let directory = std::env::temp_dir().join(format!("tcl-cli-scaling-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("temporary directory");
    let time = |name: &str, text: &str| {
        let file = directory.join(name);
        std::fs::write(&file, text).expect("write the input");
        fastest(verb, &file)
    };
    let start_up = time("empty.tcl", "\n");
    let small = time("small.tcl", &source(count)).saturating_sub(start_up);
    let large = time("large.tcl", &source(count * GROWTH)).saturating_sub(start_up);
    std::fs::remove_dir_all(&directory).expect("remove the inputs");
    // A small run within the clock's noise says nothing about growth.
    let small = small.max(Duration::from_millis(20));
    let growth = large.as_secs_f64() / small.as_secs_f64();
    assert!(
        growth < LIMIT,
        "{verb:?}: {small:?} for {count}, {large:?} for {}: {growth:.1} times",
        count * GROWTH
    );
}

/// #2965: one class's properties are read once for all its `configure` calls.
#[test]
fn property_checks_grow_with_the_calls() {
    assert_grows_with_the_input(&["diag"], 100, |count| {
        let properties = lines(count, |index| format!("property p{index}"));
        let calls = lines(count, |index| format!("$o configure -p{index} 1"));
        format!(
            "oo::configurable create B {{\n{properties}}}\n\
             oo::configurable create D {{superclass B}}\nset o [D new]\n{calls}"
        )
    });
}

/// #2963: one condition guarding many variables.
#[test]
fn existence_guards_grow_with_the_condition() {
    assert_grows_with_the_input(&["diag"], 100, |count| {
        let guards: Vec<String> = (0..count)
            .map(|index| format!("([info exists a{index}] && $a{index})"))
            .collect();
        format!(
            "proc p {{}} {{\n if {{{}}} {{puts x}}\n}}\n",
            guards.join(" && ")
        )
    });
}

/// #2975: one command with a script at every other word.
#[test]
fn script_words_grow_with_the_command() {
    assert_grows_with_the_input(&["diag"], 100, |count| {
        let arms = lines(count, |index| format!("  k{index} {{puts {index}}} \\"));
        format!("proc p x {{\n switch -- $x \\\n{arms}  default {{puts none}}\n}}\n")
    });
}

/// #2981: expressions read for the commands in them.
#[test]
fn expression_commands_grow_with_the_methods() {
    assert_grows_with_the_input(&["diag"], 30, |count| {
        let methods = lines(count, |index| {
            let next = (index + 1) % count;
            format!(" method m{index} {{x}} {{return [expr {{$x + [my m{next} $x]}}]}}")
        });
        format!("oo::class create C {{\n{methods}}}\n")
    });
}

/// #2983: a channel write given many words.
#[test]
fn channel_write_arity_grows_with_the_words() {
    assert_grows_with_the_input(&["diag"], 400, |count| {
        format!("puts {}\n", vec!["\"a$::x\""; count].join(" "))
    });
}

/// #2990: many substitutions in one word, each folded.
#[test]
fn substitution_folds_grow_with_the_word() {
    assert_grows_with_the_input(&["opt"], 50, |count| {
        let mut word = String::new();
        for index in 0..count {
            word.push_str("\\\\[string length ab]");
            word.push_str(&index.to_string());
        }
        format!("proc p {{}} {{puts \"{word}\"}}\np\n")
    });
}

/// #2979: array elements nested in each other's index.
#[test]
fn nested_array_indices_grow_with_the_depth() {
    assert_grows_with_the_input(&["opt"], 100, |count| {
        format!(
            "proc p {{}} {{puts \"{}x{}\"}}\n",
            "$a(".repeat(count),
            ")".repeat(count)
        )
    });
}

/// #2969: names shortened across many procedures.
#[test]
fn aggressive_minifying_grows_with_the_procedures() {
    assert_grows_with_the_input(&["minify", "--aggressive"], 15, |count| {
        lines(count, |index| {
            format!(
                "proc procedure{index} {{argument}} {{set local $argument; return $local}}\n\
                 puts [procedure{index} 1]"
            )
        })
    });
}

/// The most memory `tcl diag` held for `source`, in kibibytes, read from the
/// kernel while the process runs.
#[cfg(target_os = "linux")]
fn peak_memory(source: &str) -> u64 {
    let file = std::env::temp_dir().join(format!("tcl-cli-memory-{}.tcl", std::process::id()));
    std::fs::write(&file, source).expect("write the input");
    let mut child = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--dialect", "tcl9.0"])
        .arg(&file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("tcl runs");
    let mut peak = 0;
    while child.try_wait().expect("tcl runs").is_none() {
        let status =
            std::fs::read_to_string(format!("/proc/{}/status", child.id())).unwrap_or_default();
        peak = status
            .lines()
            .find_map(|line| {
                line.strip_prefix("VmHWM:")?
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            })
            .unwrap_or(peak);
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::remove_file(&file).expect("remove the input");
    peak
}

/// #3462: what each command of a long procedure adds to the memory held.
#[cfg(target_os = "linux")]
#[test]
fn a_long_procedure_holds_little_for_each_command() {
    const COMMANDS_PER_GROUP: u64 = 5;
    const LIMIT_PER_COMMAND: u64 = 250;
    let _alone = MACHINE.lock().unwrap_or_else(PoisonError::into_inner);
    let procedure = |groups: usize| {
        let body = lines(groups, |index| {
            format!("if {{[N leshort {index} 0 0 {{}} {{}} > 0]}} {{\n>\nemit {{item: %d}}\n<\n}}")
        });
        format!("proc analyze {{}} {{\n{body}}}\n")
    };
    let small = peak_memory(&procedure(100));
    let large = peak_memory(&procedure(400));
    let each = large.saturating_sub(small) / (300 * COMMANDS_PER_GROUP);
    assert!(
        each < LIMIT_PER_COMMAND,
        "{each} KiB for each command: {small} KiB for 100 groups, {large} KiB for 400"
    );
}
