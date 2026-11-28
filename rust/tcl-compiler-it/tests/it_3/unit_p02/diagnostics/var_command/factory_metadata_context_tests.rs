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

//! Moved from `tcl-compiler/src/analyser/diagnostics/var_command/factory_metadata_context_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::analyser::Analyser;
use tcl_core_types::DiagCode;

#[test]
fn factory_return_scalar_names_use_whole_original_words() {
    crate::install_surfaces();
    // The name a factory returns is the whole original word: a braced scalar
    // reference keeps its literal spelling (including `$`, `[` and spaces),
    // while a braced or partly quoted word, or an array element, returns text
    // rather than that variable. Observed as the object handle the dispatch
    // of the factory's result is typed from.
    for (name, value, returns_object) in [
        ("$literal", "${$literal}", true),
        ("[literal]", "${[literal]}", true),
        (" with space ", "${ with space }", true),
        ("$literal", "{${$literal}}", false),
        ("$literal", "\"${$literal} tail\"", false),
        ("array", "$array(key)", false),
    ] {
        let source = format!(
            "oo::class create Dog {{method bark {{}} {{return woof}}}}\nproc make {{}} {{set {{{name}}} [Dog new]; return {value}}}\nset d [make]\n$d bork"
        );
        let result = Analyser::new().analyse(&source, "tcl8.6");
        assert_eq!(
            result.diagnostics.iter().any(|d| d.code == DiagCode::W308),
            returns_object,
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn factory_may_advice_uses_actual_availability_and_exact_supplied_source() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // These Registry declarations supply possible source result shapes,
    // never an actual factory implementation, allocation or return value.
    // The handle a factory-typed store holds is dispatched without a
    // non-literal-command-name finding only where the store command exists.
    let source = "gated-store handle [possible-object]\n$handle method";
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "gated-store",
        surface: registry.get("dict").unwrap().surface,
        ..registry.get("set").unwrap().clone()
    });
    registry.insert(tcl_registry::CommandSpec {
        name: "possible-object",
        return_type: Some(tcl_registry::TclType::Object),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let store = Arc::new(registry);
    for (environment, expected) in [("tcl8.4", false), ("tcl9.0", true)] {
        let profile = tcl_dialect::DialectProfile::find(environment).unwrap();
        let context = Arc::new(
            tcl_registry::model::ingress::static_context_for(environment)
                .with_command_store(Arc::clone(&store)),
        );
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let result = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, environment);
        assert_eq!(
            result.diagnostics.iter().all(|d| d.code != DiagCode::W307),
            expected,
            "{environment}: {:?}",
            result.diagnostics
        );
    }
}
