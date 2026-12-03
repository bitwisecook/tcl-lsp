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

//! Moved from `tcl-compiler/src/path_concat.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::path_concat::*;
use tcl_core_types::DiagCode;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

fn warnings_for(source: &str) -> Vec<PathConcatWarning> {
    let cu = CompilationUnit::build_for(source, registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    find_path_concat_warnings(
        &fu.cfg,
        &fu.ssa,
        &fu.rendered_props,
        &fu.taints,
        &fu.sccp.executable_blocks,
        tcl_lexer::LexerConfig::for_profile(registry().profile()),
    )
}

/// A later assignment that is *not* a normalisation still reports.
#[test]
fn a_non_normalising_reassignment_does_not_suppress() {
    crate::install_surfaces();
    let ws = warnings_for("set x 42\nset p \"/tmp/$x\"\nset p [file join $p sub]");
    assert!(
        ws.iter().any(|w| w.variable == "p"),
        "[file join] is not a normalising sanitiser: {ws:?}",
    );
}

/// A later `[file normalize $p]` in the same block suppresses the
/// warning for the concatenated assignment.
#[test]
fn file_normalize_forward_scan_suppresses() {
    crate::install_surfaces();
    let ws = warnings_for("set x 42\nset p \"/tmp/$x\"\nset p [file normalize $p]");
    assert!(
        ws.iter().all(|w| w.variable != "p"),
        "subsequent [file normalize $p] should suppress W201: {ws:?}",
    );
}

/// The suppression is the *sanitiser*, not one spelling of it: a nested
/// normalisation, the ensemble's unique-prefix abbreviation, and the
/// `::`-qualified call all carry `PATH_NORMALISED` on the lattice, and
/// each one a text match would reject.
#[test]
fn file_normalize_suppression_is_spelling_independent() {
    crate::install_surfaces();
    for later in [
        "set p [file normalize [file join $p sub]]",
        "set p [file nor $p]",
        "set p [::file normalize $p]",
    ] {
        let ws = warnings_for(&format!("set x 42\nset p \"/tmp/$x\"\n{later}"));
        assert!(
            ws.iter().all(|w| w.variable != "p"),
            "{later} should suppress W201: {ws:?}",
        );
    }
}

/// Baseline: `set p "/tmp/$x"` flags W201.
#[test]
fn flags_manual_path_with_var_interp() {
    crate::install_surfaces();
    let ws = warnings_for("set x 42\nset p \"/tmp/$x\"");
    assert!(
        ws.iter()
            .any(|w| w.variable == "p" && w.code == DiagCode::W201),
        "expected W201 on /tmp/$x concatenation: {ws:?}",
    );
}

/// TP control: a genuine path concat with no literal whitespace still
/// fires, and a command-sub segment's *internal* spaces (one CMD token)
/// must not suppress.
#[test]
fn genuine_path_concat_still_fires_w201() {
    crate::install_surfaces();
    for src in [
        "set dir d\nset name n\nset f \"$dir/$name\"",
        "set dir d\nset path p\nset f \"$dir/[file tail $path]\"",
    ] {
        let ws = warnings_for(src);
        assert!(
            ws.iter().any(|w| w.code == DiagCode::W201),
            "genuine path concat must fire W201: {src:?} -> {ws:?}",
        );
    }
}

/// Interpolation without a path separator does not flag W201.
#[test]
fn interp_without_path_sep_does_not_flag() {
    crate::install_surfaces();
    let ws = warnings_for("set x 1\nset greeting \"hello $x\"");
    assert!(
        ws.is_empty(),
        "plain interpolation should not flag W201: {ws:?}",
    );
}

/// A literal path without interpolation does not flag W201.
#[test]
fn literal_path_without_interp_does_not_flag() {
    crate::install_surfaces();
    let ws = warnings_for("set p /etc/hosts");
    assert!(ws.is_empty(), "literal path should not flag W201: {ws:?}");
}

/// FP-STY-16: a literal space (or tab) in the rendered value marks
/// prose, a protocol line, or display text — not a path.  An HTTP
/// request line / usage message / prose-with-path must not flag W201.
#[test]
fn literal_space_marks_prose_no_w201() {
    crate::install_surfaces();
    for src in [
        "set host h\nset port p\nset bypass \"CONNECT $host:$port HTTP/1.1\"",
        "set exe e\nset msg \"Usage: [file tail $exe] script \"",
        "set dir d\nset x \"see $dir/readme for help\"",
    ] {
        let ws = warnings_for(src);
        assert!(
            ws.iter().all(|w| w.code != DiagCode::W201),
            "literal-space prose should not flag W201: {src:?} -> {ws:?}",
        );
    }
}

/// Pure `$var` RHS is structural aliasing, not concatenation.
#[test]
fn pure_var_ref_rhs_does_not_flag() {
    crate::install_surfaces();
    let ws = warnings_for("set src /etc/hosts\nset dst $src");
    assert!(
        ws.iter().all(|w| w.variable != "dst"),
        "pure var alias should not be W201: {ws:?}",
    );
}

/// The emitted warning carries a buildable `[file join …]`
/// replacement when the RHS decomposes cleanly. The lowering
/// pipeline may brace the variable reference (`$x` → `${x}`), so
/// both forms are accepted; the leading `/` must be preserved.
#[test]
fn warning_includes_replacement_when_buildable() {
    crate::install_surfaces();
    let ws = warnings_for("set x 42\nset p \"/tmp/$x\"");
    let w = ws
        .iter()
        .find(|w| w.variable == "p")
        .expect("expected W201 on p");
    let replacement = w.replacement.as_deref().unwrap_or("");
    assert!(
        replacement == "[file join /tmp $x]" || replacement == "[file join /tmp ${x}]",
        "unexpected replacement: {replacement:?}",
    );
}

/// A firing shape whose RHS does not decompose cleanly (mixed
/// `$n.log` segment) keeps the warning but carries no replacement.
#[test]
fn warning_omits_replacement_for_mixed_segment() {
    crate::install_surfaces();
    let ws = warnings_for("set n x\nset p \"/var/log/$n.log\"");
    let w = ws
        .iter()
        .find(|w| w.variable == "p")
        .expect("expected W201 on p");
    assert!(
        w.replacement.is_none(),
        "no replacement expected: {:?}",
        w.replacement
    );
}
