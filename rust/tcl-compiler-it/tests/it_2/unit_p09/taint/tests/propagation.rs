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

//! The propagation pass: entry seeds, incoming external globals, formal seeds, opaque accesses and retained availability.

use super::*;
use tcl_binding::command_binding::ir_facts::ModuleBinding;

#[test]
fn actual_taint_lattice_keeps_availability_and_refuses_missing_source_owners() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source-lattice result and owner refusals, with an independently kept
    // Native entry. This test does not execute gets or observe its result.
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut catalogue = baseline.commands().project_for_profile(profile);
    let mut descriptor = catalogue.get("string").unwrap().clone();
    descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    catalogue.insert(descriptor);
    let current = std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(catalogue)));
    let registry = current.commands();
    let (_owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = tcl_binding::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(native)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_model::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        "set measured [string length [gets stdin]]",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&current),
    );
    let unit = unit.with_interprocedural(registry.facts(), Some(profile));
    let measured = unit.top_level.ssa.var_symbol("measured").unwrap();
    assert!(
        unit.top_level
            .taints
            .iter()
            .filter(|((symbol, _), _)| *symbol == measured)
            .all(|(_, taint)| !taint.is_tainted()),
        "string length measures, it does not copy, its tainted operand"
    );
}

fn incoming_global_unit(
    source: &str,
    context: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> (tcl_vm::Vm, tcl_compiler::compilation_unit::CompilationUnit) {
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(context),
        config,
    );
    let (owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let mut entry = tcl_binding::command_binding::SourceAnalysisEntry::for_supplied_source(
        registry.facts(),
        &input,
        config,
        Some(profile),
    );
    entry.native_entry = Some(std::sync::Arc::new(native));
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    );
    (owner, unit)
}

#[test]
fn incoming_external_globals_keep_physical_identity_and_independent_provenance() {
    crate::install_surfaces();
    let context =
        tcl_model::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    for (source, spelling, name, element) in [
        ("expr {$argv + 1}", "$argv", "argv", false),
        (
            "proc writer {} {set ::state 1}; expr {$argv + 1}; writer",
            "$argv",
            "argv",
            false,
        ),
        (
            "expr {$env(PATH) + 1}; proc writer {} {set ::state 1}; writer",
            "$env(PATH)",
            "env",
            true,
        ),
        ("expr {$::argv + 1}", "$::argv", "argv", false),
        (
            "upvar #0 argv argc; expr {$argc + 1}",
            "$argc",
            "argv",
            false,
        ),
    ] {
        let (_owner, unit) = incoming_global_unit(source, &context);
        let unit = unit.with_interprocedural(registry.facts(), Some(profile));
        let start = u32::try_from(source.find(spelling).unwrap()).unwrap();
        let span = Span::new(start, start + u32::try_from(spelling.len()).unwrap());
        let read = tcl_compiler::ssa_source_view::original_source_read_at_unit(
            &unit,
            span,
            registry.facts(),
        )
        .expect("actual retained top-level read");
        assert!(std::ptr::eq(read.function(), &raw const unit.top_level));
        let cell = read.function().ssa.cell_key(read.symbol()).unwrap();
        let global = cell
            .incoming_root_global(
                unit.ir_module
                    .source_entry()
                    .native_entry
                    .as_deref()
                    .unwrap(),
            )
            .expect("same-entry incoming root-global cell");
        assert_eq!(global.name().as_bytes(), name.as_bytes());
        assert_eq!(global.is_element(), element);
        let solved = tcl_compiler::taint_interproc::solve_interprocedural_taints(
            &unit,
            registry.facts(),
            Some(profile),
        );
        let incoming = solved.top_taints[&(read.symbol(), 0)];
        assert!(incoming.is_tainted(), "{source}: {incoming:?}");
        assert!(
            !incoming.is_conservative_global_seed_only(),
            "independent external source was lost: {source}: {incoming:?}"
        );
        // Unknown represented contents remain a separate warning source.
        assert!(
            find_taint_warnings_for_cu(&unit, registry.facts(), Some(profile))
                .iter()
                .any(|warning| warning.code == DiagCode::T100 && warning.span == span)
        );
    }
}

#[test]
fn incoming_global_projection_refuses_foreign_nonroot_and_recreated_storage() {
    crate::install_surfaces();
    let context =
        tcl_model::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    let source = "expr {$argv + 1}";
    let (_owner, unit) = incoming_global_unit(source, &context);
    let read = tcl_compiler::ssa_source_view::original_source_read_at_unit(
        &unit,
        Span::new(6, 11),
        registry.facts(),
    )
    .expect("actual retained incoming read");
    let cell = read.function().ssa.cell_key(read.symbol()).unwrap();
    let entry = unit
        .ir_module
        .source_entry()
        .native_entry
        .as_deref()
        .unwrap();
    let (_foreign_owner, foreign) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    assert!(cell.incoming_root_global(&foreign).is_none());
    // Refusal-only wrappers around the genuine cell issue no SSA or lifetime proof.
    let recreated = tcl_names::variable::VariableCellKey::Lifetime {
        source: 1,
        cell: Box::new(cell.clone()),
    };
    assert!(recreated.incoming_root_global(entry).is_none());
    let member = tcl_names::variable::VariableCellKey::Element {
        cell: Box::new(recreated),
        index: "key".into(),
    };
    assert!(member.incoming_root_global(entry).is_none());
    assert!(
        tcl_names::variable::VariableCellKey::Authored("argv".to_owned())
            .incoming_root_global(entry)
            .is_none()
    );
    let source = "namespace eval box {variable argv}; upvar #0 box::argv argc; expr {$argc + 1}";
    let (_owner, unit) = incoming_global_unit(source, &context);
    let start = u32::try_from(source.find("$argc").unwrap()).unwrap();
    let read = tcl_compiler::ssa_source_view::original_source_read_at_unit(
        &unit,
        Span::new(start, start + 5),
        registry.facts(),
    )
    .expect("actual retained non-root read");
    assert!(
        read.function()
            .ssa
            .cell_key(read.symbol())
            .unwrap()
            .incoming_root_global(
                unit.ir_module
                    .source_entry()
                    .native_entry
                    .as_deref()
                    .unwrap()
            )
            .is_none()
    );
}

#[test]
fn incoming_external_globals_use_retained_availability_and_entry() {
    crate::install_surfaces();
    let context =
        tcl_model::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    let (_owner, unit) = incoming_global_unit("expr {$argv + 1}", &context);
    let read = tcl_compiler::ssa_source_view::original_source_read_at_unit(
        &unit,
        Span::new(6, 11),
        registry.facts(),
    )
    .expect("actual retained incoming read")
    .symbol();
    let unit = unit.with_interprocedural(registry.facts(), Some(profile));
    let solved = tcl_compiler::taint_interproc::solve_interprocedural_taints(
        &unit,
        registry.facts(),
        Some(profile),
    );
    assert!(
        solved.top_taints[&(read, 0)].is_tainted(),
        "an incoming external global reads tainted at entry"
    );
}

#[test]
fn incoming_global_metadata_cannot_replace_genuine_formal_or_gets_sources() {
    crate::install_surfaces();
    let context =
        tcl_model::environment_ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let profile = registry.profile().unwrap();
    for (source, spelling) in [
        ("set argc [gets stdin]; expr {$argc + 1}", "$argc"),
        (
            "set argv SAFE; unset argv; set argv [gets stdin]; expr {$argv + 1}",
            "$argv",
        ),
    ] {
        let (_owner, unit) = incoming_global_unit(source, &context);
        let unit = unit.with_interprocedural(registry.facts(), Some(profile));
        let start = u32::try_from(source.find(spelling).unwrap()).unwrap();
        let read = tcl_compiler::ssa_source_view::original_source_read_at_unit(
            &unit,
            Span::new(start, start + u32::try_from(spelling.len()).unwrap()),
            registry.facts(),
        )
        .expect("actual retained gets/rebind read");
        let version = read.version().expect("represented later contents");
        assert!(version > 0);
        let solved = tcl_compiler::taint_interproc::solve_interprocedural_taints(
            &unit,
            registry.facts(),
            Some(profile),
        );
        let value = solved.top_taints[&(read.symbol(), version)];
        assert!(value.is_tainted());
        assert!(!value.is_conservative_global_seed_only());
    }
}

#[test]
fn propagate_taints_gets_is_source() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let x = top_taints("set x [gets stdin]", &registry, "x");
    assert!(
        x.last().is_some_and(|taint| taint.is_tainted()),
        "gets stdin result should be tainted: {x:?}"
    );
}

/// Global-write seeding must be scoped to procs actually reachable
/// from the current function. An unrelated helper that writes to
/// `::state` should not taint `::other_global` in a function that
/// never calls it.
#[test]
fn global_write_seeding_is_scoped_to_reachable_callees() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();

    let registry = CommandRegistry::build_default();
    // `::writer` writes ::state. `::top` never calls ::writer, so
    // reads of other globals here must stay clean.
    let cu = CompilationUnit::build_for(
        "proc ::writer {} { set ::state 1 }\n\
             set local $::safe",
        registry.facts(),
        false,
    )
    .with_interprocedural(registry.facts(), None);
    let fu = cu.function("::top").unwrap();
    let local_tainted = fu
        .taints
        .iter()
        .any(|((n, _), t)| fu.ssa.var_name(*n) == "local" && t.is_tainted());
    assert!(
        !local_tainted,
        "`local` must stay clean — `::writer` is unreachable from top-level: {:?}",
        fu.taints,
    );
}

/// A name an opaque `switch`'s arm may overwrite keeps the taint it held
/// when no arm runs: the arm need not run, so `puts $u` still sees data
/// read from the channel.
#[test]
fn a_tainted_name_an_opaque_switch_arm_may_overwrite_stays_tainted() {
    crate::install_surfaces();
    for (release, registry) in release_registries() {
        let source = "proc p {s} {\n set u [gets stdin]\n switch -glob -- $s { q* { set u clean } }\n puts $u\n}\n";
        let cu = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            source,
            registry.facts(),
            false,
        )
        .with_interprocedural(registry.facts(), None);
        let found = find_taint_warnings_for_cu(&cu, registry.facts(), None);
        assert!(
            found.iter().any(|w| w.code == DiagCode::T101),
            "{release}: expected T101 for the sink after the switch, got {found:?}"
        );
    }
}
