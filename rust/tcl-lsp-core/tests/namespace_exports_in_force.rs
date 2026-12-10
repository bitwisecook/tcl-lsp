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

//! Which `namespace export` patterns are in force, as go-to-definition
//! through an import, ensemble references and the ensemble rename gate see
//! them. Every program here was run under tclsh 8.4.20 (imports only),
//! 8.5.19, 8.6.18, 9.0.5 and 9.1.0, which agree.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::definition::definition;
use tcl_lsp_core::references::references;
use tcl_lsp_core::rename::rename_with_diagnosis;
use tcl_registry::CommandRegistry;

const DIALECTS: [&str; 4] = ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    Analyser::new().analyse(source, dialect).clone()
}

fn profile(dialect: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
}

fn definition_at(src: &str, dialect: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
    let analysis = analyse(src, dialect);
    let mut v: Vec<(u32, u32)> = definition(src, line, col, &analysis)
        .iter()
        .map(|r| (r.start_line, r.start_character))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn refs_at(src: &str, dialect: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
    let analysis = analyse(src, dialect);
    let mut v: Vec<(u32, u32)> = references(src, profile(dialect), line, col, &analysis, true)
        .iter()
        .map(|r| (r.start_line, r.start_character))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// `Ok(edit count)` or the refusal's reason.
fn rename_outcome(
    src: &str,
    dialect: &str,
    line: u32,
    col: u32,
    to: &str,
) -> Result<usize, String> {
    let analysis = analyse(src, dialect);
    let registry = CommandRegistry::build_default();
    rename_with_diagnosis(
        src,
        profile(dialect),
        line,
        col,
        to,
        &analysis,
        Some(&registry),
    )
    .map(|edits| edits.len())
    .map_err(|refusal| refusal.reason)
}

const SOURCE_NS: &str = "namespace eval N {proc f {x} {puts $x}; proc g {x} {}}\n";

/// `f`'s declaration in [`SOURCE_NS`].
const F_DECL: (u32, u32) = (0, 23);

/// The bare call `f` on line 3 of `SOURCE_NS + exports + import + f` reaches
/// `::N::f` exactly when the exports in force at the import admit `f`:
/// `wrong # args: should be "f x"` under tclsh where `true`, `invalid
/// command name "f"` where `false`.
#[test]
fn an_import_installs_what_the_exports_in_force_admit() {
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (exports, reached) in [
            ("namespace export g f", true),
            // tclsh: reached. A braced `[` is read as a substitution and the
            // pattern dropped.
            ("namespace export g*; namespace export {[f]}", false),
            ("catch {namespace export g ::bad f}", false),
            ("namespace export f g; namespace export -clear g", false),
            ("namespace export -clear f", true),
            ("namespace export f; namespace export -clear -clear", false),
            ("namespace export -cl f", true),
            ("namespace export {\\f}", true),
        ] {
            let src =
                format!("{SOURCE_NS}namespace eval N {{{exports}}}\nnamespace import N::*\nf\n");
            assert_eq!(
                definition_at(&src, dialect, 3, 0),
                if reached { vec![F_DECL] } else { Vec::new() },
                "{dialect}: {exports}"
            );
        }
    }
}

/// An import snapshots the exports in force when it runs: a later export
/// does not reach back (`invalid command name "f"`), a later import sees it,
/// and a later `-clear` does not revoke what an import installed.
#[test]
fn exports_after_an_import_are_not_retroactive() {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let late = format!(
            "{SOURCE_NS}namespace eval D {{namespace import ::N::*}}\nnamespace eval N {{namespace export f}}\nnamespace eval D {{f}}\n"
        );
        assert_eq!(
            definition_at(&late, dialect, 3, 18),
            Vec::new(),
            "{dialect}"
        );
        let again = format!(
            "{SOURCE_NS}namespace eval D {{namespace import ::N::*}}\nnamespace eval N {{namespace export f}}\nnamespace eval E {{namespace import ::N::*}}\nnamespace eval E {{f}}\n"
        );
        assert_eq!(
            definition_at(&again, dialect, 4, 18),
            vec![F_DECL],
            "{dialect}"
        );
        let cleared = format!(
            "{SOURCE_NS}namespace eval N {{namespace export f}}\nnamespace eval D {{namespace import ::N::*}}\nnamespace eval N {{namespace export -clear}}\nnamespace eval D {{f}}\n"
        );
        assert_eq!(
            definition_at(&cleared, dialect, 4, 18),
            vec![F_DECL],
            "{dialect}"
        );
    }
}

const ENSEMBLE: &str = "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace export EXPORTS\n    namespace ensemble create\n}\ntool work\n";

fn ensemble(exports: &str) -> String {
    ENSEMBLE.replace("EXPORTS", exports)
}

/// Each literal export word that admits `work` is a reference to it; a glob,
/// including one made a glob only by a backslash, is not.
#[test]
fn literal_export_words_are_references() {
    for dialect in DIALECTS {
        assert_eq!(
            refs_at(&ensemble("work work"), dialect, 1, 10),
            vec![(1, 9), (2, 21), (2, 26), (5, 5)],
            "{dialect}"
        );
        assert_eq!(
            refs_at(&ensemble("{w\\ork}"), dialect, 1, 10),
            vec![(1, 9), (5, 5)],
            "{dialect}"
        );
        assert_eq!(
            refs_at(&ensemble("::bad work"), dialect, 1, 10),
            vec![(1, 9)],
            "{dialect}"
        );
    }
}

/// #2611: renaming `work` to a name no pattern in force admits would leave
/// `tool job` failing `unknown subcommand "job"`, so it is refused; a name
/// some pattern in force still admits is not, whichever `namespace export`
/// command contributed it, and a pattern a `-clear` revoked admits nothing.
#[test]
fn rename_is_refused_when_no_pattern_in_force_admits_the_new_name() {
    for dialect in DIALECTS {
        for (exports, to, refused) in [
            ("wo*", "job", true),
            ("wo*", "worker", false),
            ("wo* j*", "job", false),
            ("wo*; namespace export j*", "job", false),
            ("j*; namespace export -clear wo*", "job", true),
            ("work", "job", false),
        ] {
            let outcome = rename_outcome(&ensemble(exports), dialect, 1, 10, to);
            assert_eq!(
                outcome.is_err(),
                refused,
                "{dialect}: {exports} -> {to}: {outcome:?}"
            );
            if let Err(reason) = outcome {
                assert!(reason.contains("namespace export wo*"), "{reason}");
            }
        }
    }
}
