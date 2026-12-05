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

//! The taint cascade and the procedure-summary memo: parity with the uncached solve and reuse across unrelated edits.

use super::*;

#[test]
fn configured_taint_checks_consume_the_solve_original_module_owner() {
    crate::common::install_surfaces();
    let source = "proc pass {x} { return $x }\n\
                      proc danger {} { set u [gets stdin]; set p [pass $u]; exec $p }\n\
                      proc other {} { set z 1 }\n";
    let dialect = "tcl8.6";
    let db = TclDatabase::default();
    let file = SourceFile::new(&db, source.to_owned(), dialect.to_owned(), None);
    let policy = cfg(&db);
    let expected = compiler_check_diagnostics_uncached(
        source,
        db.registry(dialect).facts(),
        dialect,
        None,
        None,
    );
    assert!(
        expected
            .checks
            .iter()
            .any(|check| check.code == DiagCode::T100)
    );
    let actual = compiler_check_diagnostics(&db, file, policy);
    assert_eq!(actual.checks, expected.checks);
    assert_eq!(actual.optimisations, expected.optimisations);
}

/// The interprocedural taint cascade (`taint_cascade`, backlog #1) must stay
/// byte-identical to the non-memoised `with_interprocedural` re-run **across
/// edits** — the cold corpus differential only proves the reconstruction is
/// complete, not that a stale cache can't survive an edit.  Drive a sequence
/// of edits (including one that flips a callee's passthrough/global-write
/// behaviour, which must invalidate its callers' cascades) and assert the
/// memoised diagnostics equal a fresh uncached build at every step.
#[test]
pub(super) fn taint_cascade_matches_uncached_under_edits() {
    use salsa::Setter as _;
    crate::common::install_surfaces();
    let dialect = "tcl8.6";
    // A passthrough callee feeding a destructive sink in a caller, plus an
    // unrelated proc — exercises return-passthrough taint transfer and the
    // reachable-global seeding the cascade depends on.
    let versions = [
        "proc pass {x} { return $x }\n\
             proc danger {} { set u [gets stdin]; set p [pass $u]; exec $p }\n\
             proc other {} { set z 1 }\n",
        // Unrelated edit (other's body) — callers' cascades must be reused
        // yet still correct.
        "proc pass {x} { return $x }\n\
             proc danger {} { set u [gets stdin]; set p [pass $u]; exec $p }\n\
             proc other {} { set z 1; set z 2 }\n",
        // Flip the callee: no longer a passthrough (returns a constant) —
        // danger's cascade must recompute and drop the transferred taint.
        "proc pass {x} { return ok }\n\
             proc danger {} { set u [gets stdin]; set p [pass $u]; exec $p }\n\
             proc other {} { set z 1; set z 2 }\n",
        // Restore the passthrough — taint transfer must come back.
        "proc pass {x} { return $x }\n\
             proc danger {} { set u [gets stdin]; set p [pass $u]; exec $p }\n\
             proc other {} { set z 1; set z 2 }\n",
    ];
    // One warm db across the whole edit sequence — a fresh db per edit would
    // not exercise stale-cache reuse, which is the point.
    let mut db = TclDatabase::default();
    let registry = db.registry(dialect);
    let file = SourceFile::new(&db, versions[0].to_owned(), dialect.to_owned(), None);
    for src in versions {
        file.set_text(&mut db).to(src.to_owned());
        let got = compiler_check_diagnostics(
            &db,
            file,
            AnalyserConfig::new(
                &db,
                Vec::new(),
                NonAsciiMode::Default,
                Vec::new(),
                None,
                None,
                0,
                Vec::new(),
                Vec::new(),
            ),
        );
        let want = compiler_check_diagnostics_uncached(src, registry.facts(), dialect, None, None);
        assert_eq!(
            got.checks, want.checks,
            "cascade checks diverge after edit to:\n{src}"
        );
        assert_eq!(
            got.optimisations, want.optimisations,
            "cascade optimisations diverge after edit to:\n{src}"
        );
    }
}
