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

//! Moved from `rust/tcl-compiler/src/lowering/passive_metadata_tests.rs` (item 264a, package P08).

//! Conditional trace and definition-body metadata keeps its supplied owner.

use super::*;

#[test]
fn trace_hazard_metadata_keeps_actual_availability_and_missing_owner_uncertainty() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // May observer inventory only; no installed physical trace is asserted.
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut commands = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut trace = commands.get("trace").unwrap().clone();
    trace.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
    commands.insert(trace);
    let context = std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(commands)));
    let source = "trace add variable value write callback";
    let lowerer = Lowerer::with_config(
        context.commands().facts(),
        tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
    )
    .with_context_registry(std::sync::Arc::clone(&context));
    let original = lower_to_ir_with(lowerer, source);
    assert!(original.traced_variables.contains("value"));
}

#[test]
fn passive_class_body_metadata_uses_original_selection_and_supplied_availability() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Original source method units only; no class allocation or entered method.
    let context = tcl_registry::model::ingress::context_for_profile(
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    );
    let source = "oo::class create C {method run {} {return VALUE}}";
    let lower = |availability: std::sync::Arc<tcl_registry::model::ContextRegistry>| {
        lower_to_ir_with(
            Lowerer::with_config(
                context.commands().facts(),
                tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
            )
            .with_context_registry(availability),
            source,
        )
    };
    let current = lower(std::sync::Arc::clone(&context));
    assert!(
        current
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::run")
    );
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(std::sync::Arc::clone(context.commands())),
    );
    let foreign = tcl_registry::model::ingress::context_for_profile(
        tcl_dialect::DialectProfile::find("tcl9.1").unwrap(),
    );
    for unavailable in [older, foreign] {
        let module = lower(unavailable);
        assert!(module.methods.is_empty());
        assert!(module.oo_evidence.unretained_executable_roots);
    }
    let shadowed =
        "proc oo::class {args} {return}; oo::class create C {method run {} {return VALUE}}";
    let module = lower_to_ir_with(
        Lowerer::with_config(
            context.commands().facts(),
            tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
        )
        .with_context_registry(std::sync::Arc::clone(&context)),
        shadowed,
    );
    assert!(
        module.methods.is_empty(),
        "a source replacement cannot donate stock class grammar"
    );
    let mut missing = Lowerer::with_config(
        context.commands().facts(),
        tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
    );
    missing.set_source_analysis_options(SourceAnalysisOptions::default());
    let module = lower_to_ir_with(missing, source);
    assert!(module.methods.is_empty());
    assert!(module.oo_evidence.unretained_executable_roots);
}

#[test]
fn passive_member_layout_uses_actual_release_and_original_optional_word_shape() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Original source vocabulary/body ordinals only, no method installation.
    let profile = tcl_dialect::DialectProfile::find("tcl9.1").unwrap();
    let current = tcl_registry::model::ingress::context_for_profile(profile);
    let older = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(std::sync::Arc::clone(current.commands())),
    );
    let source = "oo::class create C {classmethod build {} {return NEW}; method run -private {arg} {return $arg}; method plain {} {return PLAIN}}";
    let config = tcl_lexer::LexerConfig::for_dialect("tcl9.1");
    let lower = |context: std::sync::Arc<tcl_registry::model::ContextRegistry>| {
        lower_to_ir_with(
            Lowerer::with_config(current.commands().facts(), config)
                .with_dialect(Some(profile))
                .with_context_registry(context),
            source,
        )
    };
    let current_module = lower(std::sync::Arc::clone(&current));
    assert!(
        current_module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::build")
    );
    assert_eq!(
        current_module
            .methods
            .unique_display("::C::run")
            .unwrap()
            .1
            .params,
        ["arg"]
    );
    assert!(
        current_module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::plain")
    );
    let old_module = lower(older);
    assert!(
        !old_module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::build")
    );
    assert!(
        !old_module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::run")
    );
    assert!(
        old_module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::plain")
    );
    assert!(old_module.oo_evidence.unretained_executable_roots);
    let dynamic = "oo::class create C {method run $option {arg} {return $arg}; method plain {} {return PLAIN}}";
    let module = lower_to_ir_with(
        Lowerer::with_config(current.commands().facts(), config)
            .with_dialect(Some(profile))
            .with_context_registry(std::sync::Arc::clone(&current)),
        dynamic,
    );
    assert!(
        !module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::run")
    );
    assert!(
        module
            .methods
            .values()
            .any(|method| method.reporting_label() == "::C::plain")
    );
    assert!(module.oo_evidence.unretained_executable_roots);
}
