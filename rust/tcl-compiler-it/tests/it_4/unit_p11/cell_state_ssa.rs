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

//! Moved from `tcl-compiler/src/cell_state_ssa.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::cell_state_ssa::*;
use tcl_compiler::command_binding::cfg::Block;
use tcl_compiler::command_binding::cfg::Function;
use tcl_compiler::command_binding::cfg::Terminator;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::state_ssa::CfgStatePosition;
use tcl_compiler::state_ssa::StateClobber;
use tcl_compiler::state_ssa::StateOp;
use tcl_compiler::state_ssa::StateSite;
use tcl_compiler::state_ssa::StateSsa;
use tcl_compiler::variable_bindings::build_point_resolve_contexts;
use tcl_names::place::Place;
use tcl_names::place::overlap;
use tcl_registry::CommandRegistry;

#[test]
fn proved_unset_clobbers_only_its_selected_cell_without_a_value_definition() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "proc p {} {set x OLD; set untouched KEPT; unset x; set x NEW; list $x $untouched}",
        registry.facts(),
        false,
    );
    let function = unit.function("::p").unwrap();
    let points = function.ssa.point_contexts.as_ref().unwrap();
    let cells = build_cell_state_ssa(&function.cfg, points, registry.facts()).unwrap();
    let (block, index, statement) = function
        .cfg
        .blocks
        .iter()
        .find_map(|(&block, contents)| {
            contents
                .statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    (!tcl_compiler::place_bridge::statement_destruction_places_with_continuation(
                        statement,
                        points.before_statement(block, index),
                        points.after_statement(block, index),
                        registry.facts(),
                    )
                    .is_empty())
                    .then_some((block, index, statement))
                })
        })
        .unwrap();
    let before = points.before_statement(block, index);
    let selected = tcl_compiler::var_resolve::resolve_literal_access(
        "x",
        before,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Unset,
    );
    let unrelated = tcl_compiler::var_resolve::resolve_literal_access(
        "untouched",
        before,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    let at_unset = |site: &StateSite| {
        matches!(site, StateSite::Cfg(anchor)
        if anchor.block == block && matches!(anchor.position, CfgStatePosition::Statement {index: ordinal, ..} if usize::try_from(ordinal).ok() == Some(index)))
    };
    let clobbers: Vec<_> = cells
        .operations()
        .iter()
        .filter_map(|operation| {
            if let StateOp::Clobber(clobber) = operation
                && at_unset(&clobber.site)
            {
                Some(clobber)
            } else {
                None
            }
        })
        .collect();
    assert_ne!(clobbers, [] as [&StateClobber<Place>; 0]);
    assert!(
        clobbers
            .iter()
            .all(|clobber| overlap(&clobber.location, &selected)
                && !overlap(&clobber.location, &unrelated))
    );
    assert!(!cells.operations().iter().any(
        |operation| matches!(operation, StateOp::Def(definition) if at_unset(&definition.site))
    ));
    assert_eq!(
        tcl_compiler::place_bridge::def_places_with_continuation(
            statement,
            before,
            points.after_statement(block, index),
            registry.facts()
        ),
        [] as [Place; 0]
    );
}

#[test]
fn whole_array_destruction_clobbers_retained_element_alias_without_touching_other_roots() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "proc p {} {set a(k) OLD; set untouched KEPT; upvar 0 a(k) alias; unset a; set a(k) NEW; list $a(k) $untouched}",
        registry.facts(),
        false,
    );
    let function = unit.function("::p").unwrap();
    let points = function.ssa.point_contexts.as_ref().unwrap();
    let cells = build_cell_state_ssa(&function.cfg, points, registry.facts()).unwrap();
    let (block, index) = function
        .cfg
        .blocks
        .iter()
        .find_map(|(&block, contents)| {
            contents
                .statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    tcl_compiler::place_bridge::statement_destruction_places_with_continuation(
                        statement,
                        points.before_statement(block, index),
                        points.after_statement(block, index),
                        registry.facts(),
                    )
                    .iter()
                    .any(|place| place.name == "a")
                    .then_some((block, index))
                })
        })
        .unwrap();
    let before = points.before_statement(block, index);
    let retired = tcl_compiler::var_resolve::resolve_literal_access(
        "alias",
        before,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    let unrelated = tcl_compiler::var_resolve::resolve_literal_access(
        "untouched",
        before,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert!(cells.operations().iter().any(|operation| matches!(operation,
        StateOp::Clobber(clobber) if matches!(&clobber.site, StateSite::Cfg(site)
            if site.block == block && matches!(site.position, CfgStatePosition::Statement {index: ordinal, ..} if usize::try_from(ordinal).ok() == Some(index)))
            && overlap(&clobber.location, &retired) && !overlap(&clobber.location, &unrelated))));
    let recreated = tcl_compiler::var_resolve::resolve_literal_access(
        "a(k)",
        points.after_statement(block, index),
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Write,
    );
    assert!(
        !overlap(&retired, &recreated),
        "retired={retired:?} recreated={recreated:?} before={before:?} after={:?}",
        points.after_statement(block, index)
    );
}

#[test]
fn observed_reads_clobber_callback_world_before_observer_metadata_is_removed() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let mut cfg = Function::new("::f", "entry");
    let mut entry = Block::new("entry");
    entry.statements.push(Statement::AssignValue {
        span: tcl_lexer::Span::new(1, 10),
        name: "result".into(),
        name_braced: false,
        value: "$x".into(),
        value_needs_backsubst: false,
        tokens: None,
    });
    cfg.blocks.insert(cfg.entry, entry);
    let mut context = tcl_compiler::var_resolve::ResolveContext::for_function("::f");
    context.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    context.define_literal("x", "OLD", registry.facts());
    context.define_literal("unrelated", "KEPT", registry.facts());
    let traced_read = tcl_compiler::var_resolve::resolve_literal_access(
        "x",
        &context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    context
        .traced
        .insert(tcl_compiler::var_resolve::trace_key(&traced_read));
    let unrelated = tcl_compiler::var_resolve::resolve_literal_access(
        "unrelated",
        &context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    let points = tcl_compiler::variable_bindings::build_point_resolve_contexts_with_entry(
        &cfg,
        context,
        registry.facts(),
    );
    let cells = build_cell_state_ssa(&cfg, &points, registry.facts()).unwrap();
    assert!(cells.operations().iter().any(|operation|matches!(operation,StateOp::Clobber(clobber) if clobber.location.kind==tcl_names::place::PlaceKind::Unknown && overlap(&clobber.location,&unrelated))));
    assert!(
        cells
            .operations()
            .iter()
            .all(|operation| !operation.location().observed)
    );
    let clobber_index = cells
        .operations()
        .iter()
        .position(|operation| {
            matches!(operation, StateOp::Clobber(clobber)
            if clobber.location.kind == tcl_names::place::PlaceKind::Unknown)
        })
        .unwrap();
    let read_index = cells.operations().iter().position(|operation| {
        matches!(operation, StateOp::Use(read) if overlap(&read.location, &traced_read))
    }).unwrap();
    assert!(clobber_index < read_index);
    let mut terminator_cfg = Function::new("::f", "entry");
    read(
        terminator_cfg
            .blocks
            .get_mut(&terminator_cfg.entry)
            .unwrap(),
    );
    let terminator_points =
        tcl_compiler::variable_bindings::build_point_resolve_contexts_with_entry(
            &terminator_cfg,
            points.before_statement(cfg.entry, 0).clone(),
            registry.facts(),
        );
    let terminator_cells =
        build_cell_state_ssa(&terminator_cfg, &terminator_points, registry.facts()).unwrap();
    assert!(matches!(
        terminator_cells.operations().first(),
        Some(StateOp::Clobber(_))
    ));
    assert!(terminator_cells.operations().iter().any(|operation| matches!(operation,
        StateOp::Clobber(clobber) if clobber.location.kind == tcl_names::place::PlaceKind::Unknown && overlap(&clobber.location, &unrelated))));
}

fn assign(value: &str) -> Statement {
    Statement::AssignConst {
        span: tcl_lexer::Span::new(0, 1),
        name: "x".to_owned(),
        name_braced: false,
        value: value.to_owned(),
        value_span: None,
    }
}

fn read(block: &mut Block) {
    block.terminator = Some(Terminator::Return {
        tokens: None,
        value: Some("$x".to_owned()),
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        braced: false,
    });
}

fn graph(cfg: &Function) -> StateSsa<Place> {
    let registry = CommandRegistry::build_default();
    let points = build_point_resolve_contexts(cfg, &cfg.name, registry.facts());
    build_cell_state_ssa(cfg, &points, registry.facts()).expect("valid reaching graph")
}

#[test]
fn sibling_blocks_do_not_share_sequential_memory_versions() {
    crate::install_surfaces();
    let mut cfg = Function::new("::f", "entry");
    let written = cfg.intern_block("written");
    let untouched = cfg.intern_block("untouched");
    let join = cfg.intern_block("join");
    let mut left = Block::new("written");
    left.statements.push(assign("1"));
    left.terminator = Some(Terminator::Goto {
        target: join,
        span: None,
    });
    let mut right = Block::new("untouched");
    read(&mut right);
    right.terminator = Some(Terminator::Goto {
        target: join,
        span: None,
    });
    let mut merge = Block::new("join");
    read(&mut merge);
    cfg.blocks
        .extend([(written, left), (untouched, right), (join, merge)]);
    cfg.analysis_edges
        .extend([(cfg.entry, written), (cfg.entry, untouched)]);
    let cells = graph(&cfg);
    let phi = cells
        .operations()
        .iter()
        .find_map(|operation| match operation {
            StateOp::Phi(phi) if phi.site == StateSite::phi(join, 0) => Some(phi),
            _ => None,
        })
        .expect("join phi");
    assert!(
        phi.incoming
            .iter()
            .any(|(&block, &version)| block == untouched && version.is_initial())
    );
    assert!(
        phi.incoming
            .iter()
            .any(|(&block, &version)| block == written && !version.is_initial())
    );
    assert!(cells.operations().iter().any(|operation| matches!(operation,
        StateOp::Use(usage) if usage.site == StateSite::terminator(join, 0) && usage.reaching_version == phi.version)));
}

#[test]
fn entry_backedge_keeps_initial_state_in_phi() {
    crate::install_surfaces();
    let mut cfg = Function::new("::f", "entry");
    cfg.blocks
        .get_mut(&cfg.entry)
        .expect("entry")
        .statements
        .push(assign("1"));
    cfg.analysis_edges.push((cfg.entry, cfg.entry));
    let cells = graph(&cfg);
    assert!(
        cells
            .operations()
            .iter()
            .any(|operation| matches!(operation,
        StateOp::Phi(phi) if phi.includes_initial && phi.incoming.len() == 1))
    );
}

#[test]
fn exception_handler_does_not_assume_last_store_committed() {
    crate::install_surfaces();
    let mut cfg = Function::new("::f", "entry");
    let handler = cfg.intern_block("handler");
    cfg.blocks
        .get_mut(&cfg.entry)
        .expect("entry")
        .statements
        .push(assign("1"));
    let mut block = Block::new("handler");
    read(&mut block);
    cfg.blocks.insert(handler, block);
    cfg.exception_edges.push((cfg.entry, handler));
    let cells = graph(&cfg);
    let use_version = cells
        .operations()
        .iter()
        .find_map(|operation| match operation {
            StateOp::Use(usage) if usage.site == StateSite::terminator(handler, 0) => {
                Some(usage.reaching_version)
            }
            _ => None,
        })
        .expect("handler read");
    assert!(
        matches!(cells.definition(use_version), Some(StateOp::Clobber(clobber)) if matches!(clobber.site, StateSite::Edge(_)))
    );
}

#[test]
fn opaque_native_invocation_reads_then_clobbers_untracked_cells() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut cfg = Function::new("::f", "entry");
    let entry = cfg.entry;
    cfg.blocks.insert(
        entry,
        Block {
            name: "entry".into(),
            statements: vec![tcl_compiler::command_binding::ir::native_call_for_test(
                b"opaque \xff",
            )],
            terminator: None,
        },
    );
    assert!(cfg.has_opaque_native_accesses());
    let points = build_point_resolve_contexts(&cfg, "::f", registry.facts());
    let cells = build_cell_state_ssa(&cfg, &points, registry.facts()).unwrap();
    assert!(
        cells
            .operations()
            .iter()
            .any(|operation| matches!(operation, StateOp::Clobber(_)))
    );
    assert!(
        !cells
            .operations()
            .iter()
            .any(|operation| matches!(operation, StateOp::Def(_)))
    );
}
