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

#[allow(unused_imports)]
use tcl_compiler::cfg::{Function as CfgFunction, Terminator};

use tcl_codegen::codegen::emitter::try_blocks::*;

#[test]
fn captured_outputs_retain_argument_positions_when_a_definition_is_withdrawn() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "proc p {} {catch {set x 1} result options; list $result $options}",
        registry,
        false,
    );
    let mut cfg = unit.function("::p").unwrap().cfg.clone();
    let marker = cfg
        .blocks
        .values_mut()
        .flat_map(|block| &mut block.statements)
        .find(|statement| is_catch_defs_marker(statement))
        .expect("captured output boundary");
    assert!(marker.source_edit_span().is_none());
    let tokens = marker.tokens().unwrap();
    assert!(!tokens.evaluates_words());
    assert_eq!(tokens.argv_texts.len(), 4);
    if let tcl_compiler::ir::Statement::Call { defs, .. } = marker {
        *defs = vec!["options".to_owned()];
    }
    let order: Vec<_> = cfg
        .blocks
        .keys()
        .map(|&block| cfg.block_name(block).to_owned())
        .collect();
    let regions = detect_catch_regions(&cfg, &order, registry);
    assert_eq!(regions.len(), 1);
    let region = regions.values().next().unwrap();
    assert_eq!(region.result_var.as_deref(), Some("result"));
    assert_eq!(region.options_var.as_deref(), Some("options"));
    assert!(
        region
            .tokens
            .as_ref()
            .is_some_and(|tokens| tokens.synthetic.is_none())
    );
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    for owner in [
        tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::Unavailable,
        tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::Supplied(foreign),
    ] {
        let mut withheld = cfg.clone();
        withheld.metadata_context = owner;
        assert!(detect_catch_regions(&withheld, &order, registry).is_empty());
    }
}
