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

//! Constant and passthrough returns, return-word classification and whether a call may return.

use super::*;

#[test]
fn constant_return_inferred_for_literal_proc() {
    crate::install_surfaces();
    let ia = build("proc ::f {} { return 1 }");
    let s = fixture_proc(&ia, "::f").unwrap();
    assert!(s.returns_constant);
    assert_eq!(s.constant_return, Some(ConstantReturn::int(1)));
}

#[test]
fn conditional_return_is_not_constant_when_body_falls_through() {
    crate::install_surfaces();
    // O103: `f` returns 42 only when `$x > 0`; otherwise it
    // falls off the end (the `if` returns "" on the no-match path),
    // so it is NOT constant-returning and must not be folded.
    let ia = build("proc ::f {x} { if {$x > 0} { return 42 } }");
    let s = fixture_proc(&ia, "::f").unwrap();
    assert!(
        !s.returns_constant,
        "fall-through proc must not be constant-returning, got {:?}",
        s.constant_return,
    );
    assert_eq!(s.constant_return, None);
}

#[test]
fn conditional_return_is_constant_when_all_paths_return() {
    crate::install_surfaces();
    // Fully covered if/else, both arms return the same literal →
    // genuinely constant, still folds.
    let ia = build("proc ::f {x} { if {$x > 0} { return 7 } else { return 7 } }");
    let s = fixture_proc(&ia, "::f").unwrap();
    assert!(s.returns_constant);
    assert_eq!(s.constant_return, Some(ConstantReturn::int(7)));
}

#[test]
fn passthrough_param_detected() {
    crate::install_surfaces();
    let ia = build("proc ::id {x} { return $x }");
    let s = fixture_proc(&ia, "::id").unwrap();
    assert_eq!(s.return_passthrough_param.as_deref(), Some("x"));
    assert_eq!(s.return_depends_on_params, vec!["x".to_string()]);
}

/// Rewritten (item 264a): a call holding a word the registry gives the Body
/// role may run a `return` there, so the procedure's return is not the
/// constant its final `return` states; a `catch` absorbs its body's
/// `return`. Read from the public summary's `returns_constant` in place of
/// the private `statement_may_return`. (The original's loop-header case has
/// no return-summary observation and is dropped.)
#[test]
fn a_call_running_a_body_word_may_return() {
    crate::install_surfaces();
    for (source, constant) in [
        ("proc ::p {} {foreach ::x {1} {return 1}; return 2}", false),
        ("proc ::p {} {lmap ::x {1} {return 1}; return 2}", false),
        ("proc ::p {} {time {return 1}; return 2}", false),
        ("proc ::p {} {catch {return 1}; return 2}", true),
    ] {
        let analysis = build(source);
        let summary = fixture_proc(&analysis, "::p").expect("::p summary");
        assert_eq!(summary.returns_constant, constant, "{source}");
    }
}

/// A qualified loop binder writes outer state before its body can return.
#[test]
fn a_qualified_loop_preserves_its_return_and_global_write() {
    crate::install_surfaces();
    for head in ["foreach", "lmap"] {
        let source = format!("proc ::p {{}} {{{head} ::x {{1}} {{return 1}}; return 2}}");
        let analysis = build(&source);
        let summary = fixture_proc(&analysis, "::p").expect("::p summary");
        assert!(!summary.returns_constant, "{source}");
        assert!(summary.writes_global && !summary.pure, "{source}");
    }
}
