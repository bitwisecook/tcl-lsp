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

use crate::interprocedural::test_body_identity::fixture_id;

use super::*;

use tcl_source::segment::segment_commands;
use tcl_source::words::SourceSite;

mod body_assistance;
mod expression_operand_advice;
mod invocation_assistance;
mod metadata_context;
mod normal_representation;
mod structured_invocation;
mod word_resolution;

fn logical_source_tokens(
    source: &str,
    registry: &CommandRegistry,
    input: &crate::analyser::ResolvedAnalysisInput,
) -> CommandTokens {
    let image = tcl_lexer::SourceImage::document(source);
    let config = input.lexer_config();
    let bindings =
        crate::command_binding::SourceCommandBindings::analyse_image_in_frame_with_options(
            &image,
            &tcl_names::variable::VariableExecutionFrame::Unknown,
            config,
            registry,
            crate::command_binding::SourceAnalysisOptions::for_logical_source(input).unwrap(),
        )
        .unwrap();
    let segment =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap()
            .pop()
            .unwrap();
    let mut tokens = CommandTokens::from_segmented(&image.source_map(), config, &segment);
    bindings.stamp_original_tokens(&mut tokens);
    tokens
}

fn test_context() -> SemanticContext {
    SemanticContext::for_environment("tcl8.6")
}

fn literal(text: &str) -> WordExpr {
    WordExpr::Literal {
        text: text.to_owned(),
        source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
    }
}

fn last_source_tokens(source: &str) -> CommandTokens {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let bindings = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .pop()
        .unwrap();
    CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &segment)
        .with_source_binding(
            bindings.invocation_at_source("ignored-authored-head", segment.span.start()),
        )
}

fn f5_source_tokens(source: &str) -> CommandTokens {
    f5_source_tokens_in_realm(source, tcl_dialect::model::InvocationRealm::RuleLoader)
}

fn f5_source_tokens_in_realm(
    source: &str,
    realm: tcl_dialect::model::InvocationRealm,
) -> CommandTokens {
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let config = tcl_lexer::LexerConfig::for_dialect("f5-irules");
    let analysis = crate::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry,
        crate::command_binding::SourceAnalysisOptions {
            invocation_realm: realm,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                tcl_dialect::DialectProfile::find("f5-irules").expect("selected fixture entry"),
            )),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                catch_depth: Some(0),
                loop_depth: 0,
            },
            ..crate::command_binding::SourceAnalysisOptions::default()
        },
    );
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .pop()
        .unwrap();
    CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &segment)
        .with_source_binding(analysis.invocation_at_source("ignored", segment.span.start()))
}
