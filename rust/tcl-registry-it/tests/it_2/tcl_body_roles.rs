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

//! Body-role queries over installed surfaces.

use tcl_registry::{
    ArgRole,
    registry::{CommandRegistry, ControlArmSemantics},
};

/// `apply`'s lambda position is a typed **frame boundary**: the script
/// runs as part of this call, in a fresh procedure frame.
///
/// The declaration is what lets a consumer walking a statement stream
/// treat an unreadable `apply $lambda` as the missing answer it is — the
/// role alone never reached the question, so the walk claimed past a
/// lambda that can raise.
///
/// Gated on the role, not on the argument number: only the
/// [`ArgRole::LambdaLiteral`] word is the script. `apply`'s trailing
/// `arg1 arg2 …` are ordinary values bound to the lambda's parameters.
#[test]
fn apply_types_its_lambda_position_as_a_frame_boundary() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(
        reg.control_arm_semantics("apply", &["{{} {puts hi}}"], 0),
        Some(ControlArmSemantics::FrameBoundary),
        "`apply`'s lambda runs now, in a fresh frame"
    );
    for index in 1..4 {
        assert_eq!(
            reg.control_arm_semantics("apply", &["{{a b} {puts hi}}", "1", "2"], index),
            None,
            "argument {index} is a value bound to a parameter, not a script"
        );
    }
    // The role is what the declaration keys on, so it survives a rename of
    // the position and answers for any future command sharing the shape.
    assert_eq!(
        reg.arg_indices_for_role("apply", &["{{} {puts hi}}"], ArgRole::LambdaLiteral),
        vec![0]
    );
}

/// Every spec defaults to `BodyKind::Plain` unless it
/// opts into `Structural`.
#[test]
fn body_kind_default_plain() {
    use tcl_registry::body_kind::BodyKind;
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(reg.get("set").unwrap().body_kind, BodyKind::Plain);
    assert_eq!(reg.get("if").unwrap().body_kind, BodyKind::Plain);
    assert_eq!(reg.get("while").unwrap().body_kind, BodyKind::Plain);
    assert_eq!(reg.get("foreach").unwrap().body_kind, BodyKind::Plain);
}

/// `proc` / `oo::class` / `oo::define` / `oo::objdefine`
/// stamp `Structural` so SSA skips their body args from the
/// enclosing block's data flow.
#[test]
fn body_kind_structural_marks() {
    use tcl_registry::body_kind::BodyKind;
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(reg.get("proc").unwrap().body_kind, BodyKind::Structural);
    assert_eq!(
        reg.get("oo::class").unwrap().body_kind,
        BodyKind::Structural
    );
    assert_eq!(
        reg.get("oo::define").unwrap().body_kind,
        BodyKind::Structural
    );
    assert_eq!(
        reg.get("oo::objdefine").unwrap().body_kind,
        BodyKind::Structural
    );
    assert_eq!(
        reg.get("snit::method").unwrap().body_kind,
        BodyKind::Structural
    );
    assert_eq!(
        reg.get("snit::typemethod").unwrap().body_kind,
        BodyKind::Structural
    );
    assert_eq!(
        reg.get("uri::register").unwrap().body_kind,
        BodyKind::Structural
    );
}

/// `plain_body_arg_indices` surfaces the same-frame control-flow /
/// `eval` bodies a nested dispatch (e.g. `TclOO` `my method`) still
/// executes inside — every `Plain`-kind `ArgRole::Body` argument.
#[test]
fn plain_body_arg_indices_covers_same_frame_bodies() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(reg.plain_body_arg_indices("if", &["1", "{body}"]), vec![1]);
    assert_eq!(
        reg.plain_body_arg_indices("while", &["1", "{body}"]),
        vec![1]
    );
    assert_eq!(
        reg.plain_body_arg_indices("foreach", &["v", "$list", "{body}"]),
        vec![2]
    );
    assert_eq!(reg.plain_body_arg_indices("eval", &["{body}"]), vec![0]);
    assert_eq!(
        reg.plain_body_arg_indices("catch", &["{body}", "res"]),
        vec![0]
    );
}

/// `Structural` bodies (`proc`, `oo::class create`, `uplevel`,
/// `namespace eval`) never come back from `plain_body_arg_indices` —
/// they run in a definition / different-frame context, so a dispatch
/// found inside is not still the caller's scope.
#[test]
fn plain_body_arg_indices_excludes_structural_bodies() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(
        reg.plain_body_arg_indices("proc", &["name", "args", "{body}"]),
        Vec::<usize>::new()
    );
    assert_eq!(
        reg.plain_body_arg_indices("uplevel", &["1", "{body}"]),
        Vec::<usize>::new()
    );
    assert_eq!(
        reg.plain_body_arg_indices("namespace", &["eval", "ns", "{body}"]),
        Vec::<usize>::new()
    );
}

/// An unknown command name (a user proc, a `TclOO` method body's own
/// `unknownProc arg` call) has no registry spec at all — returns empty
/// rather than panicking.
#[test]
fn plain_body_arg_indices_unknown_command_is_empty() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(
        reg.plain_body_arg_indices("myUserProc", &["a", "b"]),
        Vec::<usize>::new()
    );
}

/// `body_arg_implicit_args` defaults to 0 and is set on
/// `fileutil::updateInPlace` (which appends file contents to
/// the body's first command at runtime).
#[test]
fn body_arg_implicit_args_defaults_zero_except_fileutil_updateinplace() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    assert_eq!(reg.get("set").unwrap().body_arg_implicit_args, 0);
    assert_eq!(reg.get("proc").unwrap().body_arg_implicit_args, 0);
    assert_eq!(
        reg.get("fileutil::updateInPlace")
            .unwrap()
            .body_arg_implicit_args,
        1,
    );
}
