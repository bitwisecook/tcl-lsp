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

//! Original literal effects in an actually fresh source interpreter.
//!
//! `TclRegisterLiteral` can reuse the same object across separately compiled
//! bodies. A host command can replace its intrep with an abstract-list type;
//! unchanged bytes then prove neither its type nor its method effects.
//! An actual empty registration-world observation supplies only effect closure
//! for original literals; stock class, contents and numeric caches remain separate.
//! Provenance intersects on joins and is never recreated after unknown effects,
//! even when a later constructor creates a new value epoch.

use super::{
    Arc, ModuleCommandBindings, SourceAnalysisOptions, SourceExecutionContext,
    SourceNativeInvocation,
};
use crate::command_binding::ExecutedScriptWords;
use tcl_names::origin::SourceOriginId;

/// Authored fresh-pool provenance or a same-capture empty native world.
/// No unenumerated host/object effects have withdrawn the original effect proof.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum LiteralPoolOrigin {
    Authored,
    // Jim parser tokens own source bytes; this grants text evaluation only.
    AuthoredJim,
    Native(tcl_runtime_api::native_literal::NativeEmptyLiteralWorld),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct SourceOrdinaryLiteralPool {
    entry: Arc<SourceOriginId>,
    origin: LiteralPoolOrigin,
    numeric_representations_unmodified: bool,
    integer_contents:
        Option<tcl_registry::native_numeric_conversion::NativeStockIntegerContentsProtocol>,
}

impl SourceOrdinaryLiteralPool {
    pub(super) fn at_entry(
        state: &ModuleCommandBindings,
        options: SourceAnalysisOptions<'_>,
    ) -> Option<Self> {
        if options.unknown_entry
            || state.opaque_binding_mutation
            || !matches!(
                options.invocation_dialect?.family(),
                Some(tcl_dialect::model::Family::Tcl | tcl_dialect::model::Family::Jim)
            )
        {
            return None;
        }
        let entry = state.current_source_origin.as_ref()?;
        if !matches!(
            entry.kind(),
            tcl_names::origin::SourceOriginKind::Authored(_)
        ) {
            return None;
        }
        let origin = Self::entry_origin(state, options)?;
        let authored = matches!(origin, LiteralPoolOrigin::Authored);
        Some(Self {
            entry: Arc::clone(entry),
            origin,
            numeric_representations_unmodified: authored,
            integer_contents: authored.then(|| {
                tcl_registry::native_numeric_conversion::NativeStockIntegerContentsProtocol::select(
                    options.invocation_dialect.expect("checked invocation dialect"),
                )
            }).flatten(),
        })
    }

    fn entry_origin(
        state: &ModuleCommandBindings,
        options: SourceAnalysisOptions<'_>,
    ) -> Option<LiteralPoolOrigin> {
        match (options.native_entry, state.baseline.native_entry.as_deref()) {
            (None, None) => match options.invocation_dialect?.family()? {
                tcl_dialect::model::Family::Tcl => Some(LiteralPoolOrigin::Authored),
                tcl_dialect::model::Family::Jim
                    if state.baseline.execution_name_policy
                        == Some(tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
                            tcl_syntax::naming::NamePolicyProtocol::authored_jim084(),
                        )) =>
                {
                    Some(LiteralPoolOrigin::AuthoredJim)
                }
                _ => None,
            },
            (Some(captured), Some(original)) if captured == original => {
                // Exact physical string policy remains independent of logical
                // simulation. An empty Jim/modelled table supplies no C pool.
                if options.invocation_dialect?.family() != Some(tcl_dialect::model::Family::Tcl)
                    || !matches!(
                        original.source_string_protocol,
                        Some(tcl_syntax::native_string::NativeStringProtocol::C(_))
                    )
                {
                    return None;
                }
                let receipt = original.empty_literal_world.as_ref()?;
                receipt
                    .is_current_for(original.interpreter, original.epoch)
                    .then(|| LiteralPoolOrigin::Native(receipt.clone()))
            }
            _ => None,
        }
    }

    pub(super) const fn authored_objects(&self) -> bool {
        matches!(self.origin, LiteralPoolOrigin::Authored)
    }

    pub(super) fn effects_current(&self) -> bool {
        match &self.origin {
            LiteralPoolOrigin::Authored => true,
            LiteralPoolOrigin::AuthoredJim => false,
            LiteralPoolOrigin::Native(receipt) => receipt.is_current(),
        }
    }

    pub(super) fn effects_current_for(&self, source: &Arc<SourceOriginId>) -> bool {
        self.entry == *source && self.effects_current()
    }

    /// Close evaluation of original source Text components only. Jim grants
    /// no C pool reuse, object class, conversion, cache or numeric receipt.
    pub(super) fn text_effects_current(&self) -> bool {
        matches!(self.origin, LiteralPoolOrigin::AuthoredJim) || self.effects_current()
    }

    pub(super) const fn initial_numeric_representations(&self) -> bool {
        self.numeric_representations_unmodified
    }

    pub(super) fn withdraw_numeric_representations(&mut self) {
        self.numeric_representations_unmodified = false;
    }

    pub(super) fn joined(&self, other: &Self) -> Option<Self> {
        (self.entry == other.entry
            && self.origin == other.origin
            && self.text_effects_current()
            && other.text_effects_current()
            && self.integer_contents == other.integer_contents)
            .then(|| Self {
                entry: Arc::clone(&self.entry),
                origin: self.origin.clone(),
                integer_contents: self.integer_contents,
                numeric_representations_unmodified: self.numeric_representations_unmodified
                    && other.numeric_representations_unmodified,
            })
    }

    pub(super) fn note_command_lookup(
        &mut self,
        head: &str,
        dialect: tcl_native_model::InvocationDialect,
    ) {
        // Normal numeric formatter output is in the selected numeric parser's
        // language. A CmdName conversion of such bytes can overwrite a shared
        // numeric pool object; other command bytes are disjoint from it.
        if tcl_syntax::number::parse_whole_with(
            head,
            tcl_syntax::number::ParseFlags::for_syntax(dialect.lexer_grammar.numbers),
        )
        .is_some()
        {
            self.withdraw_numeric_representations();
        }
    }
}

/// Effect-only proof for the original frozen literal operand. It licenses no
/// list representation, list validity, result, completion, or native opcode.
pub(super) struct SourceOrdinaryLiteralObject;

/// Stock class and cache/string consistency from an original fresh-pool literal.
/// No current representation, contents, numeric value or unique allocation is implied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceStockLiteralObject {
    representation: tcl_syntax::value::ValueRepresentation,
    alternatives: Option<crate::native_numeric::ClosedContainerRepresentations>,
    integer_contents:
        Option<tcl_registry::native_numeric_conversion::NativeStockIntegerContentsProtocol>,
}

impl SourceStockLiteralObject {
    pub(crate) fn accepts_integer_contents(
        self,
        text: &str,
        dialect: tcl_native_model::InvocationDialect,
    ) -> bool {
        self.integer_contents.is_some_and(|recipe| {
            Some(recipe) == tcl_registry::native_numeric_conversion::NativeStockIntegerContentsProtocol::select(dialect)
                && recipe.accepts_integer_contents(text)
        })
    }
    pub(crate) const fn representation(self) -> tcl_syntax::value::ValueRepresentation {
        self.representation
    }

    pub(crate) const fn converted(
        mut self,
        representation: tcl_syntax::value::ValueRepresentation,
    ) -> Self {
        self.representation = representation;
        self.alternatives = None;
        if matches!(
            representation,
            tcl_syntax::value::ValueRepresentation::Unknown
        ) {
            // An unqualified coercion describes effects, not the selected
            // numeric preparation that can retain integer acceptance.
            self.integer_contents = None;
        }
        self
    }

    pub(crate) fn container_alternatives(
        self,
    ) -> Option<crate::native_numeric::ClosedContainerRepresentations> {
        self.alternatives.or_else(|| {
            crate::native_numeric::ClosedContainerRepresentations::of(self.representation)
        })
    }

    pub(crate) fn possibly_converted(self, target: tcl_syntax::value::ValueRepresentation) -> Self {
        if self.representation == target {
            return self;
        }
        Self {
            representation: tcl_syntax::value::ValueRepresentation::Unknown,
            integer_contents: self.integer_contents,
            alternatives: self
                .container_alternatives()
                .zip(crate::native_numeric::ClosedContainerRepresentations::of(
                    target,
                ))
                .map(|(old, new)| old.joined(new)),
        }
    }

    pub(crate) fn joined(self, other: Self) -> Self {
        if self == other {
            return self;
        }
        Self {
            representation: tcl_syntax::value::ValueRepresentation::Unknown,
            integer_contents: self
                .integer_contents
                .filter(|recipe| Some(*recipe) == other.integer_contents),
            alternatives: self
                .container_alternatives()
                .zip(other.container_alternatives())
                .map(|(left, right)| left.joined(right)),
        }
    }
}

/// A word the compiler pushes as one literal object: bare, braced, or a
/// quoted or compound word made of text alone (its backslash sequences are
/// folded at compile time).
fn pushes_one_literal(word: &tcl_source::words::WordExpr) -> bool {
    match word {
        tcl_source::words::WordExpr::Literal { .. }
        | tcl_source::words::WordExpr::BracedLiteral { .. } => true,
        tcl_source::words::WordExpr::Template {
            parts,
            rejected: None,
            ..
        } => parts
            .iter()
            .all(|part| matches!(part, tcl_source::words::WordPart::Text { .. })),
        _ => false,
    }
}

impl SourceOrdinaryLiteralObject {
    pub(super) fn capture_original_word(
        word: &tcl_source::words::WordExpr,
        value: &str,
        state: &ModuleCommandBindings,
        config: tcl_lexer::LexerConfig,
    ) -> Option<Self> {
        if !state.ordinary_literal_pool.as_ref()?.effects_current() {
            return None;
        }
        if !pushes_one_literal(word) {
            return None;
        }
        let origin = state.current_source_origin.as_ref()?;
        tcl_names::origin::ExecutedScriptSource::literal_word_base(
            super::executed_script_source::source_text(origin)?,
            word,
            value,
            config,
        )?;
        Some(Self)
    }

    pub(super) fn capture_word(
        word: &tcl_source::words::WordExpr,
        state: &ModuleCommandBindings,
    ) -> Option<SourceStockLiteralObject> {
        let pool = state.ordinary_literal_pool.as_ref()?;
        if !pool.authored_objects() {
            return None;
        }
        pushes_one_literal(word).then_some(SourceStockLiteralObject {
            representation: tcl_syntax::value::ValueRepresentation::Unknown,
            alternatives: None,
            integer_contents: pool.integer_contents,
        })
    }
    /// C8.6–9.1 `TclCompileListCmd` pushes a compile-time-known list as one
    /// literal object built by `Tcl_ListObjAppendElement`. Every execution
    /// shares it, and only stock commands convert it, so it is a stock-class
    /// object whose current intrep is unknown.
    pub(super) fn compiled_constant_list(
        state: &ModuleCommandBindings,
    ) -> Option<SourceStockLiteralObject> {
        Self::list_element(state)
    }

    /// A stock-result handler over stock operands returns a stock-class object.
    pub(super) fn stock_result(state: &ModuleCommandBindings) -> Option<SourceStockLiteralObject> {
        Self::list_element(state)
    }

    /// An element parsed from an authored literal list is a fresh untyped
    /// object; later conversions leave it a stock-class object.
    pub(super) fn list_element(state: &ModuleCommandBindings) -> Option<SourceStockLiteralObject> {
        let pool = state.ordinary_literal_pool.as_ref()?;
        pool.authored_objects().then_some(SourceStockLiteralObject {
            representation: tcl_syntax::value::ValueRepresentation::Unknown,
            alternatives: None,
            integer_contents: pool.integer_contents,
        })
    }

    pub(super) fn capture_expression_literal(
        expression: &crate::expr_ast::ExprNode,
        state: &ModuleCommandBindings,
    ) -> Option<Self> {
        if !state.ordinary_literal_pool.as_ref()?.authored_objects() {
            return None;
        }
        // A quoted operand without substitutions pushes a pooled literal too.
        match expression {
            crate::expr_ast::ExprNode::Literal { .. } => Some(Self),
            crate::expr_ast::ExprNode::String { text, .. } => {
                tcl_syntax::expr::fixed_string_operand(text).map(|_| Self)
            }
            _ => None,
        }
    }

    pub(super) fn capture(
        native: SourceNativeInvocation<'_>,
        argument: usize,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<Self> {
        // The immutable entry identity is retained even when the current
        // script is a separately entered body from that same interpreter.
        if !state.ordinary_literal_pool.as_ref()?.effects_current() {
            return None;
        }
        // Observed argv, aliases, and expanded operands have independent
        // frozen ownership; none can inherit an original literal receipt.
        context.written_representations?;
        super::native_result::numeric_call_arguments(context, native.target)?;
        let word = native.script_operands().written_word(argument)?;
        if !pushes_one_literal(word) {
            return None;
        }
        let value = native.invocation.arguments().literal_at(argument)?;
        let origin = state.current_source_origin.as_ref()?;
        tcl_names::origin::ExecutedScriptSource::literal_word_base(
            super::executed_script_source::source_text(origin)?,
            word,
            value,
            context.config,
        )?;
        Some(Self)
    }
}
