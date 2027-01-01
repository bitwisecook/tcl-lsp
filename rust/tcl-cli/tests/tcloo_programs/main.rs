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

//! Small `TclOO` programs, held to what real Tcl 8.6 to 9.1 does with them:
//! the reports of `tcl diag`, and the programs after `tcl opt`, `tcl minify`
//! and `tcl format`. Today's faults are listed in tables that a fix has to
//! shorten.

#[path = "../common/real_tcl.rs"]
mod real_tcl;

use real_tcl::Programs;
use tcl_dialect::TclVersion;

/// Program, transform and reason of each program a transform changes today.
const TRANSFORMS: &str = include_str!("../fixtures/tcloo/transforms.tsv");

const VALID: &str = include_str!("../fixtures/tcloo/valid.txt");
const FAULTY: &str = include_str!("../fixtures/tcloo/faulty.txt");
/// Programs that change a variable where the optimiser can miss it.
const STATE: &str = include_str!("../fixtures/tcloo/state.txt");

/// Name and text of the programs in one file.
fn read(group: &str) -> Vec<(String, String)> {
    group
        .split("#### ")
        .skip(1)
        .map(|program| {
            let (name, text) = program.split_once('\n').unwrap();
            (name.to_owned(), text.to_owned())
        })
        .collect()
}

fn programs() -> Programs {
    let texts = [VALID, FAULTY, STATE].into_iter().flat_map(read).collect();
    Programs {
        texts,
        outcomes: include_str!("../fixtures/tcloo/outcomes.tsv"),
        reports: include_str!("../fixtures/tcloo/reports.tsv"),
        arguments: &[],
        ignored: &["W111", "W302"],
    }
}

#[test]
fn every_program_has_one_outcome_per_release() {
    programs().check_tables(&["8.6", "9.0", "9.1"]);
}

#[test]
fn real_tcl_gives_the_recorded_outcomes() {
    programs().check_outcomes(&["8.6", "9.0", "9.1"]);
}

#[test]
fn the_reports_are_the_recorded_ones() {
    programs().check_reports(&["9.0"], 25);
}

#[test]
#[ignore = "analyses each program alone for each release; run explicitly with --ignored"]
fn each_program_alone_gets_the_recorded_reports() {
    programs().check_reports(&["8.6", "9.0", "9.1"], 1);
}

/// The programs as `tcl` rewrites them in one run, with a marker command
/// between them to find each one in the output.
fn transformed(programs: &Programs, command: &[&str]) -> Vec<(String, String)> {
    let marker = |index: usize| format!("puts program-{index}-ends");
    let (directory, paths) = programs.write();
    let mut inputs = Vec::new();
    for (index, (_, path)) in paths.iter().enumerate() {
        let end = directory.0.join(format!("end-{index}.tcl"));
        std::fs::write(&end, format!("{}\n", marker(index))).unwrap();
        inputs.extend([path.clone(), end]);
    }
    let output = real_tcl::tcl()
        .args(command)
        .args(["--dialect", "tcl9.0"])
        .args(inputs)
        .output()
        .expect("spawn tcl");
    let text = String::from_utf8(output.stdout).unwrap();
    let mut rest = text.as_str();
    paths
        .into_iter()
        .enumerate()
        .map(|(index, (name, _))| {
            let (program, after) = rest.split_once(&marker(index)).unwrap_or_else(|| {
                panic!(
                    "{command:?} lost {name}: {}",
                    String::from_utf8_lossy(&output.stderr)
                )
            });
            rest = after;
            (name, program.trim_matches([';', '\n']).to_owned())
        })
        .collect()
}

/// Compare what the programs do after `command` with what they did before,
/// giving the command `at_once` programs in one run.
fn check_transform(transform: &str, command: &[&str], at_once: usize, group: Option<&str>) {
    let Some(tclsh) = tcl_test_support::witness_tclsh(TclVersion::V9_0) else {
        return;
    };
    let mut programs = programs();
    if let Some(group) = group {
        programs.texts = read(group);
    }
    let all = std::mem::take(&mut programs.texts);
    let recorded = |name: &str| programs.recorded(name, "9.0").unwrap();
    let running: Vec<_> = all
        .into_iter()
        .filter(|(name, _)| recorded(name).0 == "0")
        .collect();
    let shares: Vec<_> = running.chunks(at_once).collect();
    let changed = real_tcl::in_parallel(&shares, |share| {
        let mut rewritten = Programs {
            texts: share.to_vec(),
            ..programs
        };
        rewritten.texts = transformed(&rewritten, command);
        let (_directory, paths) = rewritten.write();
        paths
            .into_iter()
            .filter_map(|(name, path)| {
                let now = real_tcl::outcome(&tclsh.path, &path, &[]);
                (now != recorded(&name)).then_some((name, now.1))
            })
            .collect()
    });
    let known: Vec<&str> = real_tcl::rows(TRANSFORMS)
        .filter(|row| row[1] == transform)
        .map(|row| row[0])
        .filter(|name| running.iter().any(|(running, _)| running == name))
        .collect();
    let wrong: Vec<String> = changed
        .iter()
        .filter(|(name, _)| !known.contains(&name.as_str()))
        .map(|(name, now)| format!("{transform} changes {name}, which now gives: {now}"))
        .chain(
            known
                .iter()
                .filter(|known| !changed.iter().any(|(name, _)| name == *known))
                .map(|name| format!("{transform} keeps {name}, so remove its row")),
        )
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_optimised_program_that_changes_state_does_the_same() {
    check_transform("opt", &["opt"], 9, Some(STATE));
}

#[test]
#[ignore = "runs every program through every transform; run explicitly with --ignored"]
fn a_transformed_program_does_the_same() {
    check_transform("opt", &["opt"], 25, None);
    check_transform("minify", &["minify"], 25, None);
    check_transform("compact", &["minify", "--compact"], 25, None);
    check_transform("format", &["format"], 25, None);
    // It shares one table of strings between its inputs.
    check_transform("aggressive", &["minify", "--aggressive"], 1, None);
}
