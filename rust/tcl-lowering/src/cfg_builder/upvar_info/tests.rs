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

use super::*;

#[test]
fn frame_targets_move_one_level_nearer_per_call_and_saturate() {
    use std::num::NonZeroU32;
    let caller = |distance| FrameTarget::Caller(NonZeroU32::new(distance).unwrap());
    assert_eq!(FrameTarget::past_the_caller(1), None);
    assert_eq!(FrameTarget::past_the_caller(2), Some(caller(2)));
    assert_eq!(
        FrameTarget::past_the_caller(MAX_FRAME_DISTANCE + 1),
        Some(FrameTarget::Unknown)
    );
    assert_eq!(caller(3).one_call_nearer(), Some(caller(2)));
    assert_eq!(caller(2).one_call_nearer(), None);
    assert_eq!(
        FrameTarget::Unknown.one_call_nearer(),
        Some(FrameTarget::Unknown)
    );
}

#[test]
fn resolve_literal_or_param_literal() {
    let mut info = UpvarInfo::default();
    info.literal_targets
        .insert("x".to_string(), "caller_x".to_string());
    let args = BTreeMap::new();
    assert_eq!(
        info.resolve_literal_or_param("x", &args),
        Some("caller_x".to_string()),
    );
}

#[test]
fn resolve_literal_or_param_via_param() {
    let mut info = UpvarInfo::default();
    info.param_targets
        .insert("x".to_string(), "name".to_string());
    let mut args = BTreeMap::new();
    args.insert("name".to_string(), Some("caller_real".to_string()));
    assert_eq!(
        info.resolve_literal_or_param("x", &args),
        Some("caller_real".to_string()),
    );
}

#[test]
fn resolve_literal_or_param_dynamic_param_returns_none() {
    let mut info = UpvarInfo::default();
    info.param_targets
        .insert("x".to_string(), "name".to_string());
    let mut args = BTreeMap::new();
    args.insert("name".to_string(), None); // dynamic call-site arg
    assert!(info.resolve_literal_or_param("x", &args).is_none());
}

#[test]
fn resolve_literal_or_param_unknown_local_returns_none() {
    let info = UpvarInfo::default();
    let args = BTreeMap::new();
    assert!(info.resolve_literal_or_param("missing", &args).is_none());
}

#[test]
fn is_empty_helper() {
    let mut info = UpvarInfo::default();
    assert!(info.is_empty());
    info.literal_targets.insert("x".into(), "y".into());
    assert!(!info.is_empty());
}

#[test]
fn caller_side_defs_literal_only() {
    let mut info = UpvarInfo::default();
    info.literal_targets.insert("x".into(), "caller_x".into());
    info.literal_targets.insert("y".into(), "caller_y".into());
    let defs = info.caller_side_defs(&[], &[]);
    let mut sorted = defs.clone();
    sorted.sort();
    assert_eq!(sorted, vec!["caller_x".to_string(), "caller_y".to_string()]);
}

#[test]
fn caller_side_defs_param_resolution() {
    let mut info = UpvarInfo::default();
    info.param_targets.insert("x".into(), "name".into());
    // proc foo {name body} { upvar 1 $name x ... }
    // Call: foo my_var { ... }
    let params = vec!["name".to_string(), "body".to_string()];
    let call_args = vec!["my_var".to_string(), "{set x 1}".to_string()];
    let defs = info.caller_side_defs(&call_args, &params);
    assert_eq!(defs, vec!["my_var".to_string()]);
}

#[test]
fn caller_side_defs_param_dollar_normalisation() {
    let mut info = UpvarInfo::default();
    info.param_targets.insert("x".into(), "name".into());
    let params = vec!["name".to_string()];
    // call site passes `$user_var` — should normalise to `user_var`.
    let call_args = vec!["$user_var".to_string()];
    let defs = info.caller_side_defs(&call_args, &params);
    assert_eq!(defs, vec!["user_var".to_string()]);
}

#[test]
fn caller_side_defs_literal_plus_param() {
    let mut info = UpvarInfo::default();
    info.literal_targets.insert("a".into(), "caller_a".into());
    info.param_targets.insert("b".into(), "n".into());
    let params = vec!["n".to_string()];
    let call_args = vec!["caller_b".to_string()];
    let defs = info.caller_side_defs(&call_args, &params);
    let mut sorted = defs.clone();
    sorted.sort();
    assert_eq!(sorted, vec!["caller_a".to_string(), "caller_b".to_string()]);
}

#[test]
fn caller_side_defs_dedup() {
    let mut info = UpvarInfo::default();
    info.literal_targets.insert("a".into(), "same".into());
    info.literal_targets.insert("b".into(), "same".into());
    let defs = info.caller_side_defs(&[], &[]);
    assert_eq!(defs, vec!["same".to_string()]);
}

#[test]
fn caller_side_defs_args_tail_upvar_positional() {
    // `args_tail_upvar` records the locals (in declaration order)
    // for every `upvar 1 $args local` form in the proc body.  The
    // caller-side resolver pairs each entry positionally with a
    // call-site tail argument starting at `params.len() - 1`.
    let mut info = UpvarInfo::default();
    info.args_tail_upvar.push("x".into()); // first tail arg → x
    info.args_tail_upvar.push("y".into()); // second tail arg → y
    let params = vec!["a".to_string(), "args".to_string()];
    // Call: foo first_pos tail_one tail_two tail_three
    // tail_start = params.len() - 1 = 1.
    let call_args = vec![
        "first_pos".to_string(),
        "tail_one".to_string(),
        "tail_two".to_string(),
        "tail_three".to_string(),
    ];
    let defs = info.caller_side_defs(&call_args, &params);
    // Two declarations pick the first two tail args.
    assert_eq!(defs, vec!["tail_one".to_string(), "tail_two".to_string()]);
}

#[test]
fn caller_side_defs_missing_param_skipped() {
    let mut info = UpvarInfo::default();
    info.param_targets
        .insert("x".into(), "missing_param".into());
    let params = vec!["other".to_string()];
    let call_args = vec!["v".to_string()];
    let defs = info.caller_side_defs(&call_args, &params);
    // `missing_param` isn't in params — skip silently.
    assert_eq!(defs.len(), 0);
}

#[test]
fn caller_side_defs_dynamic_arg_normalises_to_empty_skipped() {
    let mut info = UpvarInfo::default();
    info.param_targets.insert("x".into(), "n".into());
    let params = vec!["n".to_string()];
    // `$` alone normalises to empty — should be skipped.
    let call_args = vec!["$".to_string()];
    let defs = info.caller_side_defs(&call_args, &params);
    assert_eq!(defs.len(), 0);
}
