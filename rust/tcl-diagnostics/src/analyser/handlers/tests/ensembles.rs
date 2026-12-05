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

//! `namespace ensemble create` and `configure`, and the call sites that dispatch through them.

use super::*;

// handle_namespace_ensemble

#[test]
fn handle_namespace_ensemble_records_in_set() {
    use crate::analyser::types::Scope;
    use tcl_model::scope::ScopeKind;
    let mut a = Analyser::new();
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Namespace, "myns"));
    a.handle_namespace_ensemble(
        &["ensemble".to_string(), "create".to_string()],
        &[],
        &[0],
        None,
    );
    assert!(a.ensemble_namespaces.contains("::myns"));
}

#[test]
fn handle_namespace_ensemble_command_option_dynamic_value_not_recorded() {
    use crate::analyser::types::Scope;
    use tcl_model::scope::ScopeKind;
    let mut a = Analyser::new();
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Namespace, "myns"));
    a.handle_namespace_ensemble(
        &[
            "ensemble".to_string(),
            "create".to_string(),
            "-command".to_string(),
            "$dyn".to_string(),
        ],
        &[],
        &[0],
        None,
    );
    assert_eq!(
        a.ensemble_namespaces,
        std::collections::HashSet::from(["::myns".to_string()])
    );
}

#[test]
fn namespace_ensemble_configure_dynamic_name_is_not_recorded() {
    // FP-guard — `namespace ensemble configure $x -map {...}` can't be
    // resolved statically; the whole call must abstain rather than
    // recording a `-map` splice under a guessed/wrong key.
    let mut a = Analyser::new();
    a.handle_namespace_ensemble(
        &[
            "ensemble".to_string(),
            "configure".to_string(),
            "$x".to_string(),
            "-map".to_string(),
            "sub".to_string(),
            "::real::target".to_string(),
        ],
        &[],
        &[],
        None,
    );
    assert_eq!(a.result.ensemble_subcommand_targets.len(), 0);
}

#[test]
fn namespace_ensemble_configure_with_no_name_argument_is_a_no_op() {
    // TN — the bare query form `namespace ensemble configure` (no NAME,
    // no options) must not panic on `args[2]` indexing.
    let mut a = Analyser::new();
    a.handle_namespace_ensemble(
        &["ensemble".to_string(), "configure".to_string()],
        &[],
        &[],
        None,
    );
    assert_eq!(a.result.ensemble_subcommand_targets.len(), 0);
}

#[test]
fn handle_namespace_ensemble_global_scope_no_op() {
    let mut a = Analyser::new();
    a.handle_namespace_ensemble(
        &["ensemble".to_string(), "create".to_string()],
        &[],
        &[],
        None,
    );
    assert_eq!(a.ensemble_namespaces.len(), 0);
}

#[test]
fn handle_namespace_ensemble_wrong_subcommand_no_op() {
    use crate::analyser::types::Scope;
    use tcl_model::scope::ScopeKind;
    let mut a = Analyser::new();
    a.result
        .global_scope
        .children
        .push(Scope::new(ScopeKind::Namespace, "myns"));
    a.handle_namespace_ensemble(&["eval".to_string(), "myns".to_string()], &[], &[0], None);
    assert_eq!(a.ensemble_namespaces.len(), 0);
}
