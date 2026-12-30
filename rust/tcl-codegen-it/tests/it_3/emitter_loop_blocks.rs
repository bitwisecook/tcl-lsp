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

use tcl_binding::command_binding::cfg::{Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::Statement;

use tcl_codegen::codegen::emitter::loop_blocks::*;

fn loop_cfg(source: &str) -> CfgFunction {
    let registry = tcl_registry::CommandRegistry::build_default();
    let module = tcl_lowering::lowering::lower_to_ir(source, registry.facts());
    let built = tcl_lowering::cfg_builder::build_cfg_codegen_with_registry(
        &module,
        false,
        registry.facts(),
    );
    tcl_core_types::Shared::into_inner(built.top_level)
}

#[test]
fn foreach_detection_uses_typed_loop_owners_instead_of_reported_command_names() {
    crate::install_surfaces();
    for (source, collect) in [
        ("foreach value {one two} {puts $value}", false),
        ("lmap value {one two} {set out $value}", true),
    ] {
        let mut cfg = loop_cfg(source);
        let original = detect_foreach(&cfg).unwrap();
        assert_eq!(original.len(), 1, "{source}");
        assert_eq!(original.values().next().unwrap().collect, collect);
        let header = cfg.block_id(original.keys().next().unwrap()).unwrap();
        let statement = cfg.blocks.get_mut(&header).unwrap().statements.iter_mut().find(
                |statement| matches!(statement, Statement::Call { tokens: Some(tokens), .. }
                    if matches!(tokens.synthetic, Some(tcl_binding::command_binding::ir::SyntheticMarker::IterationBindings(_)))),
            ).unwrap();
        let Statement::Call {
            command,
            tokens: Some(tokens),
            ..
        } = statement
        else {
            unreachable!("selected synthetic header");
        };
        *command = "unrelated reported command".to_owned();
        tokens.argv_texts[0] = "another reported head".to_owned();
        let selected = detect_foreach(&cfg).unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected.values().next().unwrap().collect, collect);
        assert_eq!(
            selected.values().next().unwrap().list_args,
            original.values().next().unwrap().list_args
        );
        assert_eq!(
            selected.values().next().unwrap().var_groups,
            original.values().next().unwrap().var_groups
        );
    }
}

#[test]
fn foreach_detection_refuses_missing_or_changed_operation_correspondence() {
    crate::install_surfaces();
    let cfg = loop_cfg("foreach value {one two} {puts $value}");
    let selected = detect_foreach(&cfg).unwrap();
    assert_eq!(selected.len(), 1);
    let header = cfg.block_id(selected.keys().next().unwrap()).unwrap();
    let index = cfg.blocks[&header].statements.iter().position(
            |statement| matches!(statement, Statement::Call { tokens: Some(tokens), .. }
                if matches!(tokens.synthetic, Some(tcl_binding::command_binding::ir::SyntheticMarker::IterationBindings(_)))),
        ).unwrap();
    let mut changed = cfg.clone();
    changed.loop_nodes.clear();
    assert!(detect_foreach(&changed).is_none());
    let mut changed = cfg.clone();
    let extra = changed.blocks[&header].statements[index].clone();
    changed
        .blocks
        .get_mut(&header)
        .unwrap()
        .statements
        .push(extra);
    assert!(detect_foreach(&changed).is_none());
    let mut changed = cfg.clone();
    changed.statement_sources.remove(&(header, index));
    assert!(detect_foreach(&changed).is_none());
    let mut changed = cfg.clone();
    changed.terminator_sources.remove(&header);
    assert!(detect_foreach(&changed).is_none());
    let mut changed = cfg.clone();
    let Statement::Call { args, .. } =
        &mut changed.blocks.get_mut(&header).unwrap().statements[index]
    else {
        unreachable!("selected synthetic header");
    };
    args[0] = "different list".to_owned();
    assert!(detect_foreach(&changed).is_none());
    let mut changed = cfg.clone();
    let Statement::Call {
        tokens: Some(tokens),
        ..
    } = &mut changed.blocks.get_mut(&header).unwrap().statements[index]
    else {
        unreachable!("selected synthetic header");
    };
    tokens.synthetic = None;
    assert!(detect_foreach(&changed).is_none());
    let mut changed = cfg;
    let Some(Terminator::Branch { condition, .. }) =
        &mut changed.blocks.get_mut(&header).unwrap().terminator
    else {
        unreachable!("selected iterator condition");
    };
    *condition = tcl_expr::ast::ExprNode::Raw {
        text: "$condition".to_owned(),
    };
    assert!(detect_foreach(&changed).is_none());
}
