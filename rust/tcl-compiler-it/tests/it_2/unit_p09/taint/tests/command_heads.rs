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

//! The command a sink statement really runs: constant and colon-run heads, instance receivers, bindings, aliases, renames and shadowed builtins.

use super::*;

#[test]
fn point_binding_supplies_sink_alias_prefix_once() {
    crate::install_surfaces();
    for (release, registry) in release_registries() {
        let warnings = source_warnings(
            "set x [gets stdin]\ninterp alias {} invoke {} exec safe-program\ninvoke $x",
            &registry,
            None,
        );
        assert!(
            warnings
                .iter()
                .any(|warning| warning.code == DiagCode::T100 && warning.variable == "x"),
            "{release}: {warnings:?}"
        );
    }
}

/// TP: `interp alias {} myEval {} eval; myEval $x` still raises T100 —
/// `classify_sink` dispatches on `Statement::canonical_command_or_source()`,
/// so the alias resolves to `eval` even though the source spells the call
/// `myEval`, which is not itself a registered command.
#[test]
fn t100_fires_through_interp_alias_indirection() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let source = "interp alias {} myEval {} eval\n\
                       set x [gets stdin]\n\
                       myEval $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 through the `myEval` alias for `eval`, got {warnings:?}",
    );
}

/// TP: `rename eval myEval; myEval $x` also raises T100 — the same
/// `CommandAliasMap` mechanism `interp alias` uses now also recognises
/// a static `rename oldName newName`, so a renamed
/// built-in resolves through `canonical_command_or_source()` exactly
/// like an `interp alias`.
#[test]
pub(super) fn t100_fires_through_rename_indirection() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let source = "rename eval myEval\n\
                       set x [gets stdin]\n\
                       myEval $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().any(|w| w.code == DiagCode::T100),
        "expected T100 through the `myEval` rename of `eval`, got {warnings:?}",
    );
}

/// TN: without the alias, a plain user command named `myEval` is not a
/// sink at all — proves the alias fix above isn't matching on the bare
/// name.
#[test]
pub(super) fn t100_silent_for_unaliased_lookalike_command() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc myEval {x} { return $x }\n\
                       set x [gets stdin]\n\
                       myEval $x\n";
    let cu = CompilationUnit::build_for(source, registry.facts(), false)
        .with_interprocedural(registry.facts(), None);
    let warnings = find_taint_warnings_for_cu(&cu, registry.facts(), None);
    assert!(
        warnings.iter().all(|w| w.code != DiagCode::T100),
        "a user proc named myEval must not be treated as the eval sink, got {warnings:?}",
    );
}

/// An iRules event handler is a body with no command slot. A unit that
/// holds one still answers which builtins its procedures shadow, for the
/// file level, the procedure and the handler alike.
#[test]
fn an_event_handler_body_shadows_no_builtin() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "proc log {args} {}\nwhen HTTP_REQUEST {set x 1}\n",
        registry.facts(),
        false,
    );
    let mut handler = false;
    for function in unit.all_body_function_units() {
        let shadowed =
            shadowed_builtin_names_for_module_function(function, &unit, registry.facts())
                .unwrap_or_else(|| panic!("{} has no answer", function.name));
        assert!(shadowed.contains("log"), "{}: {shadowed:?}", function.name);
        handler |= function.name.contains("HTTP_REQUEST");
    }
    assert!(handler, "the handler body is one of the unit's functions");
}
