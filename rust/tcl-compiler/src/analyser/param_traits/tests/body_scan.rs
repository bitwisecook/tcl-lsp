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

//! The deep pass: descent through bodies and lambdas, its depth bound and the merge with the shallow pass.

use super::*;

#[test]
fn selected_lambda_source_refuses_a_foreign_document_image() {
    let source = "proc f {body} {apply {x {eval $x}} $body}";
    let analysis = crate::analyser::Analyser::new().analyse(source, "tcl9.0");
    let offset = u32::try_from(source.find("apply").expect("apply head")).unwrap();
    let changed = source.replace("$body", "$other");
    assert!(
        selected_lambda_source(
            &changed,
            &analysis,
            Some(offset),
            0,
            analysis.body_lexer_config.expect("analysed lexer config"),
        )
        .is_none()
    );
}

/// Deep-pass helper that mirrors [`infer`] for ergonomics.
fn infer_deep(params: &[&str], body: &str) -> HashMap<String, HashSet<ProcArgTrait>> {
    infer_owned(params, body, true)
}

#[test]
fn deep_pass_respects_max_depth() {
    // Build a body nested past `MAX_DEPTH` (8 levels of
    // `if {1} { ... }`) with `eval $deep_var` at the
    // innermost level.  The recursion should stop before
    // reaching the innermost level and the trait should not
    // be surfaced.  Using `MAX_DEPTH + 2` (10) levels of
    // nesting puts the eval below the recursion bound.
    let depth_to_nest = usize::from(MAX_DEPTH) + 2;
    let mut body = String::from("eval $deep_var");
    for _ in 0..depth_to_nest {
        body = format!("if {{1}} {{ {body} }}");
    }
    let deep = infer_deep(&["deep_var"], &body);
    assert!(
        !deep
            .get("deep_var")
            .is_some_and(|s| s.contains(&ProcArgTrait::Eval)),
        "MAX_DEPTH bound should keep deeply-nested eval from being surfaced, got {deep:?}",
    );
}

#[test]
fn merge_traits_unions_shallow_and_deep() {
    let mut shallow: HashMap<String, HashSet<ProcArgTrait>> = HashMap::new();
    shallow
        .entry("p1".into())
        .or_default()
        .insert(ProcArgTrait::VarRead);
    let mut deep: HashMap<String, HashSet<ProcArgTrait>> = HashMap::new();
    deep.entry("p1".into())
        .or_default()
        .insert(ProcArgTrait::Eval);
    deep.entry("p2".into())
        .or_default()
        .insert(ProcArgTrait::Body);

    let merged = merge_traits(shallow, deep);
    // p1 gains Eval from deep without losing VarRead from shallow.
    assert!(merged.get("p1").unwrap().contains(&ProcArgTrait::VarRead));
    assert!(merged.get("p1").unwrap().contains(&ProcArgTrait::Eval));
    // p2 (deep-only) lands in the merged map.
    assert!(merged.get("p2").unwrap().contains(&ProcArgTrait::Body));
}

#[test]
fn merge_traits_with_empty_deep_returns_shallow_unchanged() {
    let mut shallow: HashMap<String, HashSet<ProcArgTrait>> = HashMap::new();
    shallow
        .entry("p1".into())
        .or_default()
        .insert(ProcArgTrait::VarWrite);
    let merged = merge_traits(shallow.clone(), HashMap::new());
    assert_eq!(merged.get("p1"), shallow.get("p1"));
}
