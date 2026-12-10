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

//! Refine raw-getter advice at a proven decoded-path comparison.

use std::borrow::Cow;
use std::collections::HashSet;

use tcl_core_types::DiagCode;
use tcl_lexer::{LexerConfig, Span, TokenType, word_span_at};
use tcl_registry::f5::evidence::{BigIpBuild, RuntimeFactKind, measured_fact};
use tcl_registry::f5::{BigIpExecutionContext, IruleModule, RuntimeFact};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::model::SpecKey;
use tcl_registry::value_transfer::{EvalRoute, NativeEvalId, SemanticsDeclaration};
use tcl_registry::{CommandRegistry, CommandSpec};
use tcl_syntax::expr::ast::{BinOp, ExprNode, fixed_string_operand};

use crate::analyser::Analyser;
use crate::cfg::Terminator;
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::{Provenance, Statement, WordExpr};
use crate::realm::CommandBindingRealm;
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use crate::ssa::SsaBlock;
use crate::uri_split::{is_path_like, trusts_direct_binding};
use crate::value_provenance::pure_copy_source;

pub(super) fn refine(analyser: &mut Analyser, cu: &CompilationUnit, registry: &CommandRegistry) {
    let Some(path) = registry.get("HTTP::path") else {
        return;
    };
    if !analyser.profile.is_irules()
        || analyser.irule_module == Some(IruleModule::Gtm)
        || analyser.result.irules_runtime_eval_seen
        || analyser.result.has_dynamic_providers
        || analyser
            .result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::Irule2004)
        || !analyser
            .result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::Irule3102)
    {
        return;
    }
    let Some(evidence) = measured_fact(
        BigIpExecutionContext::TmmIRule,
        BigIpBuild::MEASURED_21_1_0_1,
        RuntimeFactKind::DecodedRawHttpPath,
    ) else {
        return;
    };
    if !matches!(
        evidence.fact,
        RuntimeFact::DecodedRawHttpPath {
            retains_dot_segments: true,
            retains_repeated_slashes: true,
        }
    ) {
        return;
    }
    let proof = Proof {
        cu,
        registry,
        realm: &analyser.head_identities,
        config: analyser.lexer_config(),
        path,
    };
    let mut sites = HashSet::new();
    for function in cu
        .procedures
        .values()
        .filter(|function| function.name.starts_with("::when::") && !function.complexity_guarded)
    {
        proof.comparisons(analyser, function, &mut sites);
    }
    for diagnostic in &mut analyser.result.diagnostics {
        if diagnostic.code == DiagCode::Irule3102 && sites.contains(&diagnostic.span) {
            diagnostic.message = format!(
                "This comparison uses a percent-decoded path. In the BIG-IP {} TCP/HTTP probe, decoding kept dot segments and repeated slashes. Use '{} {}' when the route expects a canonical path.",
                evidence.build,
                path.name,
                crate::irules_checks::NORMALIZED_OPTION,
            );
        }
    }
}

struct Proof<'a> {
    cu: &'a CompilationUnit,
    registry: &'a CommandRegistry,
    realm: &'a CommandBindingRealm,
    config: LexerConfig,
    path: &'static CommandSpec,
}

impl Proof<'_> {
    fn comparisons(&self, analyser: &Analyser, function: &FunctionUnit, sites: &mut HashSet<Span>) {
        let mut escaping = None;
        for (&id, block) in &function.cfg.blocks {
            if !function.sccp.executable_blocks.contains(&id) {
                continue;
            }
            let Some(Terminator::Branch {
                condition,
                span: Some(span),
                condition_base: Some(base),
                ..
            }) = &block.terminator
            else {
                continue;
            };
            if span.start().checked_add(1) != Some(*base)
                || !function.cfg.condition_owners.contains_key(span)
            {
                continue;
            }
            let base = function.abs_pos(*base);
            if analyser.irule_event_at(base) != Some("HTTP_REQUEST")
                || base
                    .checked_sub(1)
                    .and_then(|offset| self.cu.source.as_bytes().get(offset as usize))
                    != Some(&b'{')
            {
                continue;
            }
            let Some(expression) = self.condition(condition, base, analyser.profile) else {
                continue;
            };
            let Some(operand) = path_operand(&expression) else {
                continue;
            };
            let getter = match operand {
                ExprNode::Command { .. } => self
                    .operand_span(operand, base)
                    .and_then(|span| self.decoded_getter(span)),
                ExprNode::Var { name, .. } => {
                    let Some(block) = function.ssa.blocks.get(&id) else {
                        continue;
                    };
                    if function.dynamic_barrier_blocks_value_motion()
                        || self.cu.ir_module.has_dynamic_variable_trace
                        || self.cu.ir_module.traced_variables.contains(name)
                        || function.cfg.alias_observed_vars.contains(name)
                    {
                        continue;
                    }
                    let names = escaping.get_or_insert_with(|| {
                        crate::var_observability::analyse_var_observability(
                            &function.cfg,
                            self.registry,
                        )
                        .escaping_var_names()
                    });
                    if names.contains(name) {
                        continue;
                    }
                    self.saved_getter(operand, function, block)
                }
                _ => None,
            };
            if let Some(getter) = getter {
                sites.insert(getter);
            }
        }
    }

    fn condition<'a>(
        &self,
        expression: &'a ExprNode,
        base: u32,
        profile: &tcl_dialect::DialectProfile,
    ) -> Option<Cow<'a, ExprNode>> {
        let ExprNode::Raw { text } = expression else {
            return Some(Cow::Borrowed(expression));
        };
        let start = base as usize;
        let end = start.checked_add(text.len())?;
        (self.cu.source.get(start..end)? == text)
            .then(|| Cow::Owned(crate::parse_expr_for_profile(text, Some(profile))))
    }

    fn operand_span(&self, operand: &ExprNode, base: u32) -> Option<Span> {
        let ExprNode::Command { text, start, end } = operand else {
            return None;
        };
        let span = Span::new(
            base.checked_add(*start)?,
            base.checked_add(*end)?.checked_add(1)?,
        );
        (self.cu.source.get(span.as_range())? == text).then_some(span)
    }

    fn saved_getter(
        &self,
        operand: &ExprNode,
        function: &FunctionUnit,
        block: &SsaBlock,
    ) -> Option<Span> {
        let ExprNode::Var { name, text, .. } = operand else {
            return None;
        };
        if pure_copy_source(text, self.config)? != name || name.contains(':') {
            return None;
        }
        let symbol = function.ssa.var_symbol(name)?;
        let assignment = block.statements.last()?;
        let definition = assignment.defs.get(&symbol)?;
        if block.exit_versions.get(&symbol) != Some(definition) {
            return None;
        }
        let Statement::AssignValue {
            name: target,
            tokens: Some(tokens),
            ..
        } = &assignment.statement
        else {
            return None;
        };
        let [
            WordExpr::Literal { text: setter, .. },
            WordExpr::Literal {
                text: literal_target,
                ..
            },
            WordExpr::CommandSubstitution { spelling, source },
        ] = tokens.word_exprs.as_slice()
        else {
            return None;
        };
        if target != name
            || literal_target != name
            || source.provenance != Provenance::Source
            || self.trusted_spec(setter)?.lowering_hook != Some(LoweringHookId::Set)
        {
            return None;
        }
        let span = word_span_at(&self.cu.source, function.abs_span(source.span));
        if self.cu.source.get(span.as_range())? != spelling {
            return None;
        }
        self.decoded_getter(span)
    }

    fn decoded_getter(&self, span: Span) -> Option<Span> {
        let decoder = self.substitution(span)?;
        let (spec, _) = self.direct_spec(&decoder)?;
        let SemanticsDeclaration::Declared(semantics) = spec.semantics else {
            return None;
        };
        // value-transfer-ok: dataflow — identify percent decoding by its registry evaluator.
        if semantics.route()
            != (EvalRoute::Direct {
                id: NativeEvalId::UriDecode,
            })
        {
            return None;
        }
        let [input] = decoder.arg_tokens() else {
            return None;
        };
        if decoder.arg_single_token() != [true] || input.kind != TokenType::Cmd || input.in_quote {
            return None;
        }
        let getter = self.substitution(word_span_at(&self.cu.source, input.span))?;
        let (spec, head) = self.direct_spec(&getter)?;
        (SpecKey::new(spec) == SpecKey::new(self.path) && getter.args().is_empty()).then_some(head)
    }

    fn substitution(&self, span: Span) -> Option<SegmentedCommand> {
        let written = self.cu.source.get(span.as_range())?;
        let body = written.strip_prefix('[')?.strip_suffix(']')?;
        let config = self.config.nested();
        if tcl_lexer::first_parse_cut(body, config).is_some() {
            return None;
        }
        let [command]: [_; 1] =
            segment_commands_with_offset_and_config(body, span.start().checked_add(1)?, config)
                .try_into()
                .ok()?;
        Some(command)
    }

    fn direct_spec(&self, command: &SegmentedCommand) -> Option<(&'static CommandSpec, Span)> {
        let name = crate::analyser::irules_event_checks::literal_command_head(command)?;
        let head = command.argv.first()?.span;
        if self.cu.source.get(head.as_range())? != name {
            return None;
        }
        Some((self.trusted_spec(name)?, head))
    }

    fn trusted_spec(&self, name: &str) -> Option<&'static CommandSpec> {
        let spec = self.registry.get(name)?;
        let resolved = self
            .registry
            .get(self.realm.head_words_unpositioned(name).resolved)?;
        (SpecKey::new(spec) == SpecKey::new(resolved) && trusts_direct_binding(self.cu, name))
            .then_some(spec)
    }
}

fn path_operand(expression: &ExprNode) -> Option<&ExprNode> {
    let ExprNode::Binary { op, left, right } = expression else {
        return None;
    };
    let is_route = |operand: &ExprNode| {
        matches!(operand, ExprNode::String { text, .. }
            if fixed_string_operand(text).is_some_and(|path| path.starts_with('/')
                && !path.contains("//")
                && !path.contains(['#', '%'])
                && !path.split('/').any(|segment| matches!(segment, "." | ".."))
                && is_path_like(path)))
    };
    match op {
        BinOp::StrEq | BinOp::StrNe | BinOp::StrEquals if is_route(left) => Some(right),
        BinOp::StrEq | BinOp::StrNe | BinOp::StrEquals | BinOp::StartsWith if is_route(right) => {
            Some(left)
        }
        _ => None,
    }
}
