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

//! Reached native template substitution, retaining ordered reads and errors.

use super::{
    Arc, ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext,
    SourceNativeInvocation, SourceOutcomes, opaque_source_invocation, retained_script_operand,
};
use tcl_lexer::word_parts::{SubstFlags, WordPart};
use tcl_native_model::TemplateParseErrors;
use tcl_registry::completion::CompletionCode;
use tcl_registry::completion_route::InvocationCompletionRoute as Route;
use tcl_registry::substitution::SubstitutionTemplateSelection;

impl SourceCommandBindings {
    #[inline(never)]
    pub(super) fn walk_native_substitution_template(
        &mut self,
        native: SourceNativeInvocation<'_>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let arguments = native.invocation.arguments();
        let query = arguments
            .dialect()
            .and_then(tcl_native_model::InvocationDialect::authoring_query)
            .map(|query| query.with_realm(context.realm()));
        let Some(invocation) = context
            .registry
            .resolve_structured_invocation(*native.invocation, query)
            .resolved()
        else {
            return opaque_source_invocation(state);
        };
        let (template_at, kinds, parse_errors) = match invocation.native_substitution_template() {
            SubstitutionTemplateSelection::Template {
                template_at,
                kinds,
                parse_errors,
            } => (template_at, kinds, parse_errors),
            SubstitutionTemplateSelection::InvalidArguments => {
                return SourceOutcomes::invocation(state, Route::Tcl(CompletionCode::Error));
            }
            SubstitutionTemplateSelection::Unknown => return opaque_source_invocation(state),
        };
        // Embedded command completions require the independent subst completion
        // protocol, so a command part leaves the walk opaque where it stands
        // (`walk_substitution_value`). Command substitution starts only at a
        // `[`, so a template with none runs no command (tclsh 9.0.4:
        // `subst {v=$x}` is `v=7`) and is walked exactly.
        let Some(template) = retained_script_operand(
            template_at,
            native.script_operands(),
            state,
            native.segment.span.start(),
            context.config,
        ) else {
            return opaque_source_invocation(state);
        };
        let previous = state
            .current_source_origin
            .replace(Arc::clone(&template.origin));
        let mut outcomes =
            self.walk_substitution_value(&template, kinds, parse_errors, state, context);
        outcomes.restore_source_origin(previous.as_ref());
        outcomes.publish(state);
        outcomes
    }

    fn observe_template_scalar(
        &mut self,
        name: &str,
        at: u32,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        // Jim treats a braced name ending in parentheses as dictionary sugar
        // too. Its container conversion remains a separate execution obligation.
        if tcl_syntax::naming::split_array_name(name).1.is_some() {
            return opaque_source_invocation(state);
        }
        let access = crate::var_resolve::resolve_literal_access(
            name,
            &state.source_variables,
            false,
            context.registry,
            tcl_registry::TraceOperation::Read,
        );
        // A parsed template name supplies a physical read, not a fabricated
        // written-word/SSA reference or native object identity.
        if access.observed {
            self.walk_captured_observed_read(at, &access, Some(name), state, context)
        } else {
            super::source_representation::unobserved_read_result(state, &access, context.registry)
        }
    }

    fn walk_template_variable(
        &mut self,
        variable: &tcl_lexer::word_parts::VarRef<'_>,
        template: &tcl_names::origin::ExecutedScriptSource,
        parse_errors: TemplateParseErrors,
        template_span: Option<tcl_lexer::Span>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<SourceOutcomes> {
        if parse_errors == TemplateParseErrors::Jim084 {
            let name = std::str::from_utf8(variable.name).ok()?;
            return Some(self.observe_template_scalar(
                name,
                template_span?.start(),
                state,
                context,
            ));
        }
        let range = variable.source_range_in(template.text.bytes(), context.config)?;
        let span =
            variable.source_span_in(template.text.bytes(), template.base(), context.config)?;
        Some(self.observe_variable_substitution(
            template.try_text().ok()?.get(range)?,
            &tcl_source::words::SourceSite::source(span),
            template.try_text().ok()?,
            template.base(),
            state,
            context,
        ))
    }

    fn walk_substitution_value(
        &mut self,
        template: &tcl_names::origin::ExecutedScriptSource,
        kinds: tcl_registry::substitution::SubstitutionKinds,
        parse_errors: TemplateParseErrors,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let flags = SubstFlags {
            vars: kinds.variables,
            cmds: kinds.commands,
            backslashes: kinds.backslashes,
            ..SubstFlags::default()
        };
        let Ok(parts) = tcl_lexer::word_parts::decompose_template_spanned(
            template.text.bytes(),
            flags,
            context.config,
            parse_errors.variable_syntax(),
        ) else {
            return opaque_source_invocation(state);
        };
        let mut outcomes = SourceOutcomes::normal(state);
        let mut value = Some(String::new());
        for part in parts {
            let template_span = part.template_source_span(
                template.text.bytes(),
                template.base(),
                parse_errors.variable_syntax(),
            );
            let Some(continuing) = outcomes.normal.take() else {
                break;
            };
            *state = *continuing;
            let (next, component) = match part.part {
                WordPart::Text(bytes) => (
                    SourceOutcomes::normal(state),
                    String::from_utf8(bytes.into_owned()).ok(),
                ),
                WordPart::Variable(variable) if variable.index.is_none() => {
                    let Some(next) = self.walk_template_variable(
                        &variable,
                        template,
                        parse_errors,
                        template_span,
                        state,
                        context,
                    ) else {
                        outcomes.join(&opaque_source_invocation(state));
                        value = None;
                        break;
                    };
                    let component = next.normal_value.as_ref().map(|value| value.text.clone());
                    (next, component)
                }
                WordPart::ParseError(_) if parse_errors == TemplateParseErrors::Rejected => (
                    SourceOutcomes::invocation(state, Route::Tcl(CompletionCode::Error)),
                    None,
                ),
                WordPart::ParseError(_)
                | WordPart::Variable(_)
                | WordPart::Command(_)
                | WordPart::Expression(_) => {
                    outcomes.join(&opaque_source_invocation(state));
                    value = None;
                    break;
                }
            };
            value = value.zip(component).map(|(mut value, component)| {
                value.push_str(&component);
                value
            });
            outcomes.join(&next);
        }
        outcomes.normal_representation = None;
        outcomes.normal_value = outcomes.normal.as_ref().and(value).map(|text| {
            Arc::new(super::native_result::EvaluatedSourceValue {
                text,
                representation: tcl_syntax::value::ValueRepresentation::Unknown,
                numeric: None,
            })
        });
        outcomes.normal_object = None;
        // The last part's read describes that variable, not the template.
        outcomes.normal_name_value = None;
        outcomes.normal_method_prefix = None;
        outcomes.normal_rhs_read = None;
        outcomes
    }
}
