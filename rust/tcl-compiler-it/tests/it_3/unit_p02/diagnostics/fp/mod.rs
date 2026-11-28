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

//! Moved from `tcl-compiler/src/analyser/diagnostics/fp` (item 264a): the FP
//! precision catalogue, run with the shipped surfaces installed.
//!
//! These modules **are** the false-positive / true-positive catalogue: every
//! entry lives here as its reproducer, giving the analyser a standalone
//! precision net. Each test pins a *must-stay-silent* (FP) arm and, where the
//! entry has one, a *must-fire* (TP) control. The method for running a sweep
//! is `docs/design/compiler/fp-sweep.md`; the known precision limits are in
//! `docs/design/compiler/precision-limitations.md`.

/// Default dialect for catalogue reproducers that are not dialect-sensitive.
/// Entries that vary by Tcl version override this per-call.
pub(super) const D: &str = "tcl8.6";

/// Every diagnostic code the full pipeline surfaces for `src` under `dialect`,
/// mirroring the user-facing `tcl diag` path (`collect_rows`): the analyser
/// pass plus the `run_all_checks` compiler-checks pass (shimmer / taint /
/// dead-store), with optimisation codes excluded exactly as `diag` excludes
/// them.
pub(super) fn codes(src: &str, dialect: &str) -> Vec<String> {
    crate::unit_support::builders::diagnostic_codes(src, dialect)
}

/// True if `code` appears anywhere in the full diagnostic set for `src`.
pub(super) fn fires(src: &str, dialect: &str, code: &str) -> bool {
    codes(src, dialect).iter().any(|c| c == code)
}

mod sanity {
    use super::{D, codes, fires};

    #[test]
    fn guarded_read_does_not_fire_w210() {
        crate::install_surfaces();
        assert!(!fires(
            "proc f {} { if {[info exists u]} { puts $u } }",
            D,
            "W210"
        ));
    }

    #[test]
    fn clean_proc_is_silent() {
        crate::install_surfaces();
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
