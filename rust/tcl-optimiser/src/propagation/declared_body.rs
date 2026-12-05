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

//! Closed retained calls in original declaration syntax.

use super::{CompilationUnit, DiagCode, Optimisation, PassContext};
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir::Procedure;
use tcl_binding::command_binding::ir::ProcedureId;
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_registry::facts::FactView;
use tcl_source::words::WordExpr;

struct CurrentSourceUnit<'a> {
    unit: &'a CompilationUnit,
    registry: FactView<'a>,
    metadata: InvocationMetadataContext<'a>,
}

struct OriginalBodyCallSource<'a> {
    unit: &'a CompilationUnit,
    procedure: &'a Procedure,
    card: &'a tcl_binding::command_binding::OriginalNativeProcedureBody,
    registry: FactView<'a>,
    metadata: InvocationMetadataContext<'a>,
}

impl<'a> CurrentSourceUnit<'a> {
    fn capture(
        unit: &'a CompilationUnit,
        registry: FactView<'a>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        config: tcl_lexer::LexerConfig,
    ) -> Option<Self> {
        let prepared = unit.original_optimiser_prepared_unit(registry, dialect)?;
        if !prepared.is_whole_source_unit() || unit.ir_module.lexer_config != config {
            return None;
        }
        Some(Self {
            unit,
            registry,
            metadata: InvocationMetadataContext::for_module(registry, &unit.ir_module)?,
        })
    }

    fn body(&self, body: ProcedureId) -> Option<OriginalBodyCallSource<'a>> {
        let unit = self.unit;
        let module = &unit.ir_module;
        let procedure = module.body_units.get(&body)?;
        let card = module
            .facts
            .original_native_declaration_body_units
            .get(&body)?;
        if procedure.body.is_authored_source()
            || !module.procedure_ids.owns(body)
            || unit.function_for_body(Some(body))?.body_id != Some(body)
            || !card.matches_procedure(module, procedure)
        {
            return None;
        }
        Some(OriginalBodyCallSource {
            unit,
            procedure,
            card,
            registry: self.registry,
            metadata: self.metadata,
        })
    }
}

impl OriginalBodyCallSource<'_> {
    fn tokens<'s>(&self, index: usize, statement: &'s Statement) -> Option<&'s CommandTokens> {
        self.procedure
            .body
            .statements
            .get(index)
            .is_some_and(|original| std::ptr::eq(original, statement))
            .then_some(())?;
        let tokens = statement.tokens()?;
        if tokens.synthetic.is_some()
            || !tokens.original_words_match_argv_text()
            || !tokens
                .source_binding()?
                .original_native_source_owner_for_card(
                    tokens,
                    self.metadata.source_analysis_input()?,
                    self.registry,
                    self.card,
                )
        {
            return None;
        }
        Some(tokens)
    }
}

pub(super) fn run(ctx: &mut PassContext<'_>, unit: &CompilationUnit) {
    let Some(registry) = ctx.registry else {
        return;
    };
    if ctx.source != unit.source {
        return;
    }
    let Some(current) = CurrentSourceUnit::capture(unit, registry, ctx.dialect, ctx.lexer_config())
    else {
        return;
    };
    for (body, _) in unit.ir_module.original_source_procedure_bodies() {
        let Some(source) = current.body(*body) else {
            continue;
        };
        source.report(ctx);
    }
}

impl OriginalBodyCallSource<'_> {
    fn report(&self, ctx: &mut PassContext<'_>) {
        let unit = self.unit;
        let registry = self.registry;
        for (index, statement) in self.procedure.body.statements.iter().enumerate() {
            let Some(tokens) = self.tokens(index, statement) else {
                continue;
            };
            let Some(calls) = super::retained_substitution_calls(tokens, &unit.ir_module, registry)
            else {
                continue;
            };
            for word in tokens.words() {
                let WordExpr::CommandSubstitution { source: word, .. } = word else {
                    continue;
                };
                let Some(call) = super::retained_call_at(&calls, word.span.start()) else {
                    continue;
                };
                if !call.tokens.as_ref().is_some_and(literal_call_words) {
                    continue;
                }
                // This existing evaluator still requires the actual registry target,
                // handler, closed original arguments and declared footprint policy.
                let Some(value) = super::fold_retained_builtin(
                    &unit.ir_module,
                    registry,
                    call,
                    &calls,
                    None,
                    Some(self.metadata),
                    (
                        ctx.dialect,
                        None,
                        self.metadata.source_analysis_input().map_or_default(
                            tcl_model::input::ResolvedAnalysisInput::script_encoding,
                        ),
                    ),
                ) else {
                    continue;
                };
                let Some(replacement) = super::render_propagation_word(&value, ctx.lexer_config())
                else {
                    continue;
                };
                ctx.report(Optimisation::new(
                    DiagCode::O129,
                    "Fold constant builtin command substitution",
                    call.span,
                    replacement,
                ));
            }
        }
    }
}

fn literal_call_words(tokens: &CommandTokens) -> bool {
    tokens.words().iter().all(|word| match word {
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => true,
        WordExpr::Template { parts, .. } => parts
            .iter()
            .all(|part| matches!(part, tcl_source::words::WordPart::Text { .. })),
        _ => false,
    })
}
