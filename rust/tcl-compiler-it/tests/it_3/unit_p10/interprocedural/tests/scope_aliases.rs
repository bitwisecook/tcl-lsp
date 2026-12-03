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

//! `global`, `variable` and `upvar` aliases: which writes through them count as writes of global state.

use super::*;

fn source_point_trace(source: &str, body: &str) -> Vec<String> {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let unit = CompilationUnit::build_for_profile(source, registry.facts(), false, profile);
    let statements = fixture_id_if_present(&unit.ir_module.procedures, body)
        .and_then(|id| unit.ir_module.procedures.get(&id))
        .map(|row| &row.body)
        .or_else(|| {
            fixture_id_if_present(&unit.ir_module.methods, body)
                .and_then(|id| unit.ir_module.methods.get(&id))
                .map(|row| &row.body)
        });
    statements.into_iter().flat_map(|body| body.statements.iter().map(|statement| {
            let Some(tokens) = body.retained_source_tokens_for_statement(statement) else {
                return format!("no source carrier {:?}", statement.span());
            };
            let Some(binding) = &tokens.facts.source_binding else {
                return format!("{:?}: no source binding", tokens.argv_texts);
            };
            let normal = tcl_compiler::registry_invocation::normal_transfer_invocation(
                registry.facts(), None, tokens,
            );
            format!(
                "{:?}: unknown={} absent={} handler={:?} frame={:?} ns={} known={} globals={:?} ns_vars={:?} mutations={:?}",
                tokens.argv_texts, binding.unknown, binding.may_be_absent,
                binding.proved_handler_target().map(|target| (&target.command, target.registry_backed)),
                binding.variable_context.frame_kind, binding.variable_context.namespace,
                binding.variable_context.namespace_known, binding.variable_context.globals,
                binding.variable_context.ns_vars,
                normal.map(|normal| normal.mutation_places(&binding.variable_context, registry.facts())),
            )
        })).collect()
}

#[test]
fn positioned_alias_traits_use_selected_frame_and_transition_grammar() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        for (level, caller_write) in [("0x1", true), ("#0", false), ("0", false)] {
            let source = format!("proc writer {{n}} {{upvar {level} $n local; set local NEW}}");
            let unit =
                CompilationUnit::build_for_dialect(&source, registry.facts(), false, dialect);
            let identities = tcl_compiler::realm::document_realm_bindings_for_module(
                &unit.ir_module,
                registry.facts(),
            )
            .expect("fixture's retained Module source owner");
            let analysis = build_interprocedural_analysis(
                &unit.ir_module,
                registry.facts(),
                Some(profile),
                ObjectTypeMap::none(),
                &identities,
                None,
            );
            let traits = &analysis
                .procedures
                .get(&fixture_id(&analysis.procedures, "::writer"))
                .expect("authored fixture body")
                .param_traits["n"];
            assert!(
                traits.contains(&ProcArgTrait::VarRead),
                "{dialect} {level}: {traits:?}; source body: {:#?}",
                unit.ir_module
                    .procedures
                    .get(&fixture_id(&unit.ir_module.procedures, "::writer"))
                    .expect("authored fixture body")
                    .body
            );
            assert_eq!(
                traits.contains(&ProcArgTrait::VarWrite),
                caller_write,
                "only the caller-frame alias writes this caller parameter: {dialect} {level}: {traits:?}"
            );
        }
    }
}

// writes_global recognises scope aliases

#[test]
fn global_alias_write_counts_as_writes_global() {
    crate::install_surfaces();
    // A bare `set g` after `global g` mutates a caller-visible
    // variable through the alias — writes_global, even though the
    // written name is bare, not `::`-qualified.
    for src in [
        "proc ::f {} { global g\nset g 5 }",
        "proc ::f {} { variable v\nset v 1 }",
        "proc ::f {} { upvar #0 ::x g\nset g 1 }",
        "proc ::f {} { global g\nincr g }",
        "proc ::f {} { global g\nappend g x }",
    ] {
        let ia = build(src);
        let s = fixture_proc(&ia, "::f").expect("::f summary");
        assert!(
            s.writes_global,
            "expected writes_global for: {src}; points={:?}",
            source_point_trace(src, "::f"),
        );
    }
}

#[test]
fn literal_empty_global_alias_mutations_remain_visible() {
    crate::install_surfaces();
    let analysis = build("proc ::f {} {global {}; append {} VALUE}");
    assert!(
        fixture_proc(&analysis, "::f")
            .expect("authentic standalone declaration")
            .writes_global
    );
}

#[test]
fn an_alias_at_the_current_or_global_frame_is_a_global_alias() {
    crate::install_surfaces();
    for src in [
        "proc ::f {} { upvar 0 ::x g\nset g 1 }",
        "proc ::f {t} { upvar +0 $t g\nset g 1 }",
        "proc ::f {} { upvar #00 x g\nset g 1 }",
    ] {
        let ia = build(src);
        assert!(
            ia.procedures
                .get(&fixture_id(&ia.procedures, "::f"))
                .expect("authored fixture body")
                .writes_global,
            "{src}"
        );
    }
}

#[test]
fn non_aliased_local_write_is_not_writes_global() {
    crate::install_surfaces();
    // A plain local `set g` (no global/variable/upvar #0 decl) is
    // not a global write; `upvar 1` aliases a caller frame, not
    // global scope, so it is not flagged here either.
    for src in [
        "proc ::f {} { set g 5 }",
        "proc ::f {} { upvar 1 x g\nset g 1 }",
    ] {
        let ia = build(src);
        let s = fixture_proc(&ia, "::f").expect("::f summary");
        assert!(!s.writes_global, "unexpected writes_global for: {src}");
    }
}

/// Rewritten (item 264a): declaring the literal empty global alias is not a
/// value write, and mutating it is; read from the public summary's
/// `writes_global` in place of the private `scan_call_statement` facts.
#[test]
fn standalone_empty_alias_declaration_and_mutation_have_distinct_write_effects() {
    crate::install_surfaces();
    let declared = build("proc ::f {} {global {}}");
    assert!(
        !fixture_proc(&declared, "::f")
            .expect("::f summary")
            .writes_global,
        "declaring the literal empty alias is not a value write"
    );
    let mutated = build("proc ::f {} {global {}; append {} VALUE}");
    assert!(
        fixture_proc(&mutated, "::f")
            .expect("::f summary")
            .writes_global,
        "mutation reaches the retained literal empty alias"
    );
}
