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

//! FP precision catalogue → Rust regression tests.
//!
//! These modules **are** the false-positive / true-positive catalogue: every
//! entry lives here as its reproducer, giving the analyser a standalone
//! precision net. Each test pins a *must-stay-silent* (FP) arm and, where the
//! entry has one, a *must-fire* (TP) control. The method for running a sweep —
//! how new entries are found — is `docs/design/compiler/fp-sweep.md`.
//!
//! Where the analyser legitimately diverges from a catalogue entry's expected
//! verdict — a different structure, or a feature it does not implement — the
//! test captures the *actual* behaviour and the divergence is called out in a
//! comment (and, when it is a genuine residual false positive, marked
//! `#[ignore]` with the FP id so it is tracked, not silently green). See
//! `docs/design/compiler/precision-limitations.md`.

use crate::analyser::Analyser;
use crate::compilation_unit::CompilationUnit;
use crate::compiler_checks::run_all_checks;
use tcl_registry::model::ingress::static_context_for;

/// Default dialect for catalogue reproducers that are not dialect-sensitive.
/// Entries that vary by Tcl version override this per-call.
pub(super) const D: &str = "tcl8.6";

/// Every diagnostic code the full pipeline surfaces for `src` under `dialect`,
/// mirroring the user-facing `tcl diag` path (`collect_rows`): the analyser
/// pass plus the `run_all_checks` compiler-checks pass (shimmer / taint /
/// dead-store), with optimisation codes excluded exactly as `diag` excludes
/// them.
pub(super) fn codes(src: &str, dialect: &str) -> Vec<String> {
    let analysis = Analyser::new().analyse(src, dialect);
    let registry = static_context_for(dialect).commands();
    surfaced(
        &analysis,
        &CompilationUnit::build_for(src, registry, false),
        dialect,
    )
}

/// True if `code` appears anywhere in the full diagnostic set for `src`.
pub(super) fn fires(src: &str, dialect: &str, code: &str) -> bool {
    codes(src, dialect).iter().any(|c| c == code)
}

/// [`codes`] with `src` as the whole program, as `tcl diag` builds a file
/// named beside every file that calls it: an entry whose verdict rests on
/// the value its callers pass needs that view, since a file on its own seeds
/// no parameter from them (#2134).
pub(super) fn whole_program_codes(src: &str, dialect: &str) -> Vec<String> {
    let analysis = Analyser::new().analyse_whole_program(src, dialect);
    let registry = static_context_for(dialect).commands();
    surfaced(
        &analysis,
        &CompilationUnit::build_closed_world(src, registry, None),
        dialect,
    )
}

/// [`fires`] over [`whole_program_codes`].
pub(super) fn whole_program_fires(src: &str, dialect: &str, code: &str) -> bool {
    whole_program_codes(src, dialect).iter().any(|c| c == code)
}

/// The analyser's codes, then those of the compiler checks over `cu`.
fn surfaced(
    analysis: &crate::analyser::types::AnalysisResult,
    cu: &CompilationUnit,
    dialect: &str,
) -> Vec<String> {
    let mut out: Vec<String> = analysis
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    let registry = static_context_for(dialect).commands();
    let dialect_opt = (!dialect.is_empty())
        .then(|| tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile());
    for d in run_all_checks(cu, registry, dialect_opt) {
        if d.code.is_optimisation() {
            continue;
        }
        out.push(d.code.to_string());
    }
    out
}

#[cfg(test)]
mod sanity {
    use super::{D, codes, fires};

    #[test]
    fn baseline_read_before_set_fires_w210() {
        assert!(fires("proc f {} { puts $u }", D, "W210"));
    }

    #[test]
    fn guarded_read_does_not_fire_w210() {
        assert!(!fires(
            "proc f {} { if {[info exists u]} { puts $u } }",
            D,
            "W210"
        ));
    }

    #[test]
    fn clean_proc_is_silent() {
        assert!(
            codes("proc f {} { return ok }", D).is_empty(),
            "clean proc emitted: {:?}",
            codes("proc f {} { return ok }", D)
        );
    }
}

mod bnd;
mod ds;
mod inj;
mod nab;
mod obj;
mod opt;
mod rbs;
mod rch;
mod sh;
mod sty;
mod tnt;
