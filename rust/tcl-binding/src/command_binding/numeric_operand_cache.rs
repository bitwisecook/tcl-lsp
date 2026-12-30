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

//! Current caches from reached original-object numeric getters. Contents,
//! effects, completion and frozen numeric operands remain independent proofs.

use super::{Arc, ModuleCommandBindings, SourceExecutionContext, SourceOutcomes};
use crate::native_numeric::SourceNativeNumericShape;
use crate::var_resolve::ResolveContext;
use tcl_names::place::Place;
use tcl_registry::native_numeric_conversion::NativeOperandNumericCacheProduction;

pub(super) struct CapturedNumericOperandCache {
    place: Place,
    origin: crate::var_resolve::ContentsOrigin,
    source: Option<Arc<tcl_names::origin::SourceOriginId>>,
    shape: SourceNativeNumericShape,
}

impl CapturedNumericOperandCache {
    fn capture(
        place: Place,
        variables: &ResolveContext,
        production: NativeOperandNumericCacheProduction,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<Self> {
        let dialect = variables.invocation_dialect?;
        if dialect.tcl_version != Some(production.tcl_version())
            || !variables.contents_native_string_access_closed_at(&place, registry)
            || !variables.contents_integer_number_branch_at(&place, registry)
            || ((production.requires_non_list_input()
                || production.requires_original_integer_cache())
                && variables.contents_native_numeric_category_at(&place, registry)
                    != Some(tcl_registry::TclType::Int))
        {
            return None;
        }
        let production =
            production.with_original_cache_class(original_cache_class(&place, variables, registry));
        let integer_contents = variables.contents_integer_increment_conversion_at(&place, registry);
        Some(Self {
            origin: variables.contents_origin(&place),
            source: variables.contents_source(&place).cloned(),
            place,
            shape: SourceNativeNumericShape::from_conversion(dialect, production)
                .with_integer_contents(integer_contents),
        })
    }

    fn finish(self, outcomes: &mut SourceOutcomes, registry: tcl_registry::facts::FactView<'_>) {
        let Some(normal) = &mut outcomes.normal else {
            return;
        };
        let variables = &normal.source_variables;
        // A different object stored into the same spelling after the original
        // read cannot inherit its cache. Unknown callback worlds fail the read.
        if !variables.read_produces_value(&self.place, registry)
            || variables.contents_origin(&self.place) != self.origin
            || variables.contents_source(&self.place) != self.source.as_ref()
        {
            return;
        }
        if let Some(key) = crate::var_resolve::canonical_binding_value_key(&self.place) {
            Arc::make_mut(&mut normal.source_variables)
                .value_representations
                .insert(
                    key,
                    crate::native_numeric::StoredNativeRepresentation::NumericShape(self.shape),
                );
        }
    }
}

fn original_cache_class(
    place: &Place,
    variables: &ResolveContext,
    registry: tcl_registry::facts::FactView<'_>,
) -> tcl_registry::native_numeric_conversion::NativeNumericOperandClass {
    use tcl_registry::{TclType, native_numeric_conversion::NativeNumericOperandClass as Class};
    match variables.contents_native_numeric_category_at(place, registry) {
        Some(TclType::Int) => return Class::Integer,
        Some(TclType::Double) => return Class::Double,
        Some(TclType::Numeric) => return Class::Numeric,
        _ => {}
    }
    match variables.contents_representation_at(place) {
        tcl_syntax::value::ValueRepresentation::String => Class::String,
        tcl_syntax::value::ValueRepresentation::List => Class::List,
        tcl_syntax::value::ValueRepresentation::Dict => Class::Dict,
        tcl_syntax::value::ValueRepresentation::Unknown => Class::Unknown,
    }
}

pub(super) fn capture_indices(
    native: super::SourceNativeInvocation<'_>,
    facts: &tcl_registry::InvocationFacts,
    state: &ModuleCommandBindings,
    context: SourceExecutionContext<'_>,
) -> Vec<CapturedNumericOperandCache> {
    let arguments = native.invocation.arguments();
    let Some(count) = arguments.exact_argv_len() else {
        return Vec::new();
    };
    (0..count)
        .filter_map(|index| {
            let word = native.script_operands().written_word(index)?;
            let production = facts.integer_index_operand_conversion(
                arguments,
                *native.compilation_selection,
                index,
                crate::registry_invocation::native_compilation_word_shape(word),
            )?;
            let place =
                super::argument_reads::current_argument_place(native, index, state, context)?
                    .clone();
            CapturedNumericOperandCache::capture(
                place,
                &state.source_variables,
                production,
                context.registry,
            )
        })
        .collect()
}

pub(super) fn finish_indices(
    outcomes: &mut SourceOutcomes,
    captured: Vec<CapturedNumericOperandCache>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    for cache in captured {
        cache.finish(outcomes, registry);
    }
}

fn expression_place(
    node: &tcl_expr::ast::ExprNode,
    preparation: &super::SourceExpressionPreparation,
    reads: &[super::SourceVariableAccess],
    variables: &ResolveContext,
    registry: tcl_registry::facts::FactView<'_>,
) -> Option<Place> {
    let (_, site) = preparation.original_variable_source(node)?;
    let mut matching = reads.iter().filter(|read| read.source == site
        && matches!(&read.owner, super::SourceVariableEvaluationOwner::NativeExpression { invocation, .. }
            if invocation == &preparation.invocation));
    let read = matching.next()?;
    if matching.next().is_some()
        || read.context_residual() != super::SourceVariableReadResidual::Closed
        || !read
            .context_alternatives()
            .iter()
            .any(|context| context.as_ref() == variables)
    {
        return None;
    }
    Some(read.place_in_context(variables, registry))
}

/// Whether a comparison's literal operand is an integer, so that the operator
/// takes its numeric branch.
fn integer_literal(
    node: &tcl_expr::ast::ExprNode,
    text: &str,
    state: &ModuleCommandBindings,
) -> bool {
    use tcl_syntax::number::{Number, ParseFlags, parse_whole_with};
    super::literal_object_pool::SourceOrdinaryLiteralObject::capture_expression_literal(node, state)
        .is_some()
        && state.baseline.dialect.is_some_and(|dialect| {
            matches!(
                parse_whole_with(text, ParseFlags::for_syntax(dialect.numbers)),
                Some(Number::Int(_) | Number::Big { .. })
            )
        })
}

/// The integer caches that a completed expression leaves on the variables its
/// arithmetic and comparisons read. An operand of a comparison is only known
/// to be converted when both inputs select the integer branch, since `<` can
/// succeed on strings without reaching `GetNumber`; arithmetic that completes
/// has converted each of its operands.
#[inline(never)]
pub(super) fn finish_expression(
    outcomes: &mut SourceOutcomes,
    preparation: &super::SourceExpressionPreparation,
    state: &ModuleCommandBindings,
    original_variables: &ResolveContext,
    reads: &[super::SourceVariableAccess],
    context: SourceExecutionContext<'_>,
) {
    use tcl_expr::ast::ExprNode;
    let capture = |node: &ExprNode| {
        let production = preparation.witness.integer_operand_conversion(node)?;
        let place = expression_place(
            node,
            preparation,
            reads,
            original_variables,
            context.registry,
        )?;
        CapturedNumericOperandCache::capture(
            place,
            original_variables,
            production,
            context.registry,
        )
    };
    let mut caches = Vec::new();
    for operator in preparation.witness.reached_numeric_operands() {
        let captured: Vec<_> = operator.operands.iter().map(|node| capture(node)).collect();
        let numeric = |(node, cache): (&&ExprNode, &Option<_>)| match node {
            ExprNode::Literal { text, .. } => integer_literal(node, text, state),
            _ => cache.is_some(),
        };
        if operator.has_string_fallback && !operator.operands.iter().zip(&captured).all(numeric) {
            continue;
        }
        caches.extend(captured.into_iter().flatten());
    }
    finish_indices(outcomes, caches, context.registry);
}
