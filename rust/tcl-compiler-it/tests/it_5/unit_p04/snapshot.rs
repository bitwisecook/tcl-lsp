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

//! Moved from `tcl-compiler/src/analyser/snapshot.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use tcl_compiler::analyser::snapshot::*;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::state::CmdCommandSite;
use tcl_compiler::analyser::state::VarCommandSite;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_lexer::Span;

use tcl_compiler::analyser::types::{ProcDef, Scope, ScopeKind, VarDef};

fn proc(name: &str) -> ProcDef {
    ProcDef {
        source_name: None,
        name: name.to_string(),
        qualified_name: format!("::{name}"),
        params: Vec::new(),
        params_computed: false,
        formal_count: tcl_compiler::signature_scan::formal_count::SourceFormalCount::Authored(
            tcl_dialect::ParameterGrammar::Tcl,
        ),
        name_span: Span::new(0, 0),
        body_span: Span::new(0, 0),
        doc: String::new(),
        param_traits: std::collections::HashMap::new(),
        caller_frame_params: std::collections::HashSet::new(),
        caller_frame_literals: std::collections::HashMap::new(),
        script_parameters: std::collections::HashMap::new(),
    }
}

fn var(name: &str) -> VarDef {
    VarDef {
        name: name.to_string(),
        definition_span: Span::new(0, 0),
        references: Vec::new(),
        warn_if_unused: true,
        array_indices: std::collections::BTreeSet::new(),
        link_target: None,
        link_target_span: None,
    }
}

#[cfg(any())] // P04-TODO
#[test]
fn partial_snapshot_retains_the_resolved_default_environment() {
    crate::install_surfaces();
    let source = "set x 1";
    let commands = tcl_source::segment::segment_commands(source);
    let (_, mut snapshots) = Analyser::new().analyse_chunked(source, vec![commands], "tcl8.4");
    let snapshot = snapshots.pop().unwrap();
    let input = snapshot.resolved_input.clone().unwrap();
    let realm = snapshot.result.retained_command_realm().unwrap().clone();
    let mut restored = Analyser::new();
    restored.analyse("set decoy 2", "tcl9.0");
    restored.restore(snapshot);
    assert_eq!(restored.resolved_analysis_input(), input);
    assert_eq!(restored.profile.core_point, input.profile.core_point);
    assert_eq!(restored.head_identities, realm);
    assert!(std::ptr::eq(
        restored.result.resolved_profile().unwrap(),
        input.unit_profile,
    ));
}

#[test]
fn restoring_an_empty_snapshot_withdraws_the_previous_temporal_world() {
    crate::install_surfaces();
    let empty = Analyser::new().snapshot();
    let mut restored = Analyser::new();
    restored.analyse("proc decoy {} {}", "tcl9.0");
    assert_ne!(
        restored.head_identities,
        tcl_compiler::realm::CommandBindingRealm::default()
    );
    restored.restore(empty);
    assert_eq!(
        restored.head_identities,
        tcl_compiler::realm::CommandBindingRealm::default()
    );
    assert!(restored.result.retained_command_realm().is_none());
}
