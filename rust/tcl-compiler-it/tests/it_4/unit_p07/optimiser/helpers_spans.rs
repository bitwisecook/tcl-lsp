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

//! Moved from `tcl-compiler/src/optimiser/helpers/spans.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_lexer::Span; // p07-parent-use

#[test]
fn retained_original_interpolation_extent_requires_same_source_config_and_inside() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "puts \"a[format %s b]$value\"";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        source,
        registry.facts(),
        false,
    );
    let mut ctx = tcl_compiler::optimiser::PassContext::new(
        source,
        tcl_compiler::interprocedural::InterproceduralAnalysis::default(),
    );
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&unit.ir_module);
    let start = u32::try_from(source.find('"').unwrap()).unwrap();
    let span = Span::new(start, u32::try_from(source.len()).unwrap());
    assert_eq!(
        tcl_compiler::optimiser::helpers::spans::original_quoted_word_rewrite_span(
            &ctx,
            span,
            "a[format %s b]$value"
        ),
        Some(Span::new(start, u32::try_from(source.len()).unwrap()))
    );
    assert!(
        tcl_compiler::optimiser::helpers::spans::original_quoted_word_rewrite_span(
            &ctx,
            span,
            "a[format %s b]"
        )
        .is_none()
    );
    ctx.source = "puts \"a[format %s b]$other\"";
    assert!(
        tcl_compiler::optimiser::helpers::spans::original_quoted_word_rewrite_span(
            &ctx,
            span,
            "a[format %s b]$value"
        )
        .is_none()
    );
    ctx.source = source;
    let mut config = ctx.lexer_config();
    config.expand_syntax = !config.expand_syntax;
    ctx.source_lexer_config = Some(config);
    assert!(
        tcl_compiler::optimiser::helpers::spans::original_quoted_word_rewrite_span(
            &ctx,
            span,
            "a[format %s b]$value"
        )
        .is_none()
    );
}

#[test]
fn original_statement_extent_reborrows_actual_complete_command_and_refuses_foreign_source() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for source in [
        "set value [format %s {[literal]}]",
        "return [format %s {]}]",
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            source,
            registry.facts(),
            false,
        );
        let mut ctx = tcl_compiler::optimiser::PassContext::new(
            source,
            tcl_compiler::interprocedural::InterproceduralAnalysis::default(),
        );
        ctx.registry = Some(registry.facts());
        ctx.ir_module = Some(&unit.ir_module);
        let span = unit.ir_module.top_level.statements[0].span();
        assert_eq!(
            tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(&ctx, span),
            Some(Span::new(0, u32::try_from(source.len()).unwrap()))
        );
        assert!(
            tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(
                &ctx,
                Span::new(1, span.end())
            )
            .is_none()
        );
        ctx.source = "set value FOREIGN";
        assert!(
            tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(&ctx, span)
                .is_none()
        );
        ctx.source = source;
        let mut config = ctx.lexer_config();
        config.strict_quoting = !config.strict_quoting;
        ctx.source_lexer_config = Some(config);
        assert!(
            tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(&ctx, span)
                .is_none()
        );
    }
}

#[test]
fn original_statement_extent_keeps_single_word_nested_command_vector() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, child) in [("proc f {} {f}", 11_u32), ("puts [f]", 6_u32)] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            source,
            registry.facts(),
            false,
        );
        let mut ctx = tcl_compiler::optimiser::PassContext::new(
            source,
            tcl_compiler::interprocedural::InterproceduralAnalysis::default(),
        );
        ctx.registry = Some(registry.facts());
        ctx.ir_module = Some(&unit.ir_module);
        let span = Span::new(child, child + 1);
        assert_eq!(
            tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(&ctx, span),
            Some(span)
        );
        assert_eq!(&source[span.as_range()], "f");
        assert!(
            tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(
                &ctx,
                Span::new(child, child + 2)
            )
            .is_none()
        );
    }
}

#[test]
fn original_statement_extent_accepts_clipped_ir_end_within_same_complete_vector() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "set value [format %s {[literal]}]";
    let unit =
        tcl_compiler::compilation_unit::CompilationUnit::build_for(source, registry.facts(), false);
    let mut ctx = tcl_compiler::optimiser::PassContext::new(
        source,
        tcl_compiler::interprocedural::InterproceduralAnalysis::default(),
    );
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&unit.ir_module);
    let end = u32::try_from(source.len()).unwrap();
    assert_eq!(
        tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(
            &ctx,
            Span::new(0, end - 2)
        ),
        Some(Span::new(0, end))
    );
    assert!(
        tcl_compiler::optimiser::helpers::spans::original_statement_rewrite_span(
            &ctx,
            Span::new(0, end + 1)
        )
        .is_none()
    );
}
