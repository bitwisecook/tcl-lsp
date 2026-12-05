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

//! Folds over the retained substitution inventory: availability, namespace paths, missing receipts, object callbacks and procedure arguments.

use super::*;

#[test]
fn retained_substitution_folds_use_the_selected_namespace_path_procedure() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let source = "proc ::p {} {return GLOBAL}\n\
                      namespace eval ::lib {proc p {} {return PATH}}\n\
                      namespace eval ::N {namespace path ::lib; proc caller {} {puts [p]}}\n\
                      ::N::caller";
    let cu = CompilationUnit::build_for_dialect(source, registry.facts(), false, "tcl9.0")
        .with_interprocedural(
            registry.facts(),
            Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()),
        );
    let mut context = PassContext::new(&cu.source, cu.interproc.clone().unwrap_or_default());
    context.registry = Some(registry.facts());
    run(&mut context, &cu);
    assert!(
        context.optimisations.iter().all(|optimisation| {
            optimisation.code != DiagCode::O103
                || optimisation.hint_only
                || optimisation.replacement != "GLOBAL"
        }),
        "{:?}",
        context.optimisations
    );
}

#[test]
fn retained_substitution_folds_decline_namespaced_builtin_shadows() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    for invocation in ["[expr {1 + 2}]", "[string length abc]", "[list a b]"] {
        let source = format!(
            "namespace eval N {{proc expr {{args}} {{return EXPR}}; proc string {{args}} {{return STRING}}; proc list {{args}} {{return LIST}}; proc run {{}} {{puts {invocation}}}}}\nN::run"
        );
        let cu = CompilationUnit::build_for_dialect(&source, registry.facts(), false, "tcl9.0")
            .with_interprocedural(
                registry.facts(),
                Some(
                    tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
                ),
            );
        let mut context = PassContext::new(&cu.source, cu.interproc.clone().unwrap_or_default());
        context.registry = Some(registry.facts());
        run(&mut context, &cu);
        assert!(
            context.optimisations.iter().all(|optimisation| {
                !matches!(
                    optimisation.code,
                    DiagCode::O101
                        | DiagCode::O115
                        | DiagCode::O116
                        | DiagCode::O118
                        | DiagCode::O129
                ) || optimisation.hint_only
                    || !source
                        .get(optimisation.span.as_range())
                        .is_some_and(|text| text.contains(invocation))
            }),
            "{source}: {:?}",
            context.optimisations
        );
    }
}

#[test]
fn retained_substitution_procedure_folding_preserves_arity_and_argument_effects() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    for source in [
        "proc f {required} {return CONSTANT}; puts [f]",
        "proc f {} {return CONSTANT}; puts [f EXTRA]",
        "proc f {ignored} {return CONSTANT}; set x 0; puts [f [incr x]]; puts $x",
    ] {
        let cu = CompilationUnit::build_for_dialect(source, registry.facts(), false, "tcl9.0")
            .with_interprocedural(registry.facts(), registry.profile());
        let mut context = PassContext::new(&cu.source, cu.interproc.clone().unwrap_or_default());
        context.registry = Some(registry.facts());
        run(&mut context, &cu);
        assert!(
            context
                .optimisations
                .iter()
                .all(|optimisation| optimisation.code != DiagCode::O103 || optimisation.hint_only),
            "{source}: {:?}",
            context.optimisations
        );
    }
}
