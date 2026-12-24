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

//! Lifecycle calls (`::tcltest::test`) the lowering keeps as one statement.
//!
//! Once the source walk loses what commands are bound to, or where a
//! constraint is a script, no phase of the call is lowered. The scripts still
//! run where the call is written, so advice about them reads their text.

use tcl_binding::command_binding::ir::{CommandTokens, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::realm::RealmBindingFact;
use tcl_lexer::Span;
use tcl_lexer::variable_names::split_element_ref;
use tcl_registry::InvocationArguments;
use tcl_registry::body_execution::{BodyExecutionSelection, BodyExecutionSpec};
use tcl_registry::facts::FactView as Registry;

use super::super::helpers::{ShippedCommands, block_dominated_by};
use super::ReadBeforeSetCtx;
use super::constraint_guards::base;
use super::spelled_reads::{SpelledReads, spelled_names};
use crate::analyser::Analyser;

/// One such call, with the braced scripts it runs in the order it runs them.
pub(super) struct OpaqueLifecycle {
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    /// The whole call.
    span: Span,
    pub(super) constraint: Option<Span>,
    pub(super) scripts: Vec<Span>,
}

impl OpaqueLifecycle {
    /// Those of `fu`, in source order.
    pub(super) fn all(
        fu: &tcl_unit::api::FunctionUnit,
        analyser: &Analyser,
        registry: Registry<'_>,
        shipped: Option<&ShippedCommands<'_>>,
    ) -> Vec<Self> {
        let mut found: Vec<Self> = fu
            .cfg
            .blocks
            .iter()
            .filter(|(id, _)| fu.sccp.executable_blocks.contains(id))
            .flat_map(|(&block, body)| {
                body.statements
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, statement)| {
                        let (constraint, scripts) =
                            opaque_phases(fu, statement, analyser, (registry, shipped))?;
                        Some(Self {
                            block,
                            index,
                            span: fu.abs_span(statement.span()),
                            constraint,
                            scripts,
                        })
                    })
            })
            .collect();
        found.sort_unstable_by_key(|call| call.scripts.first().map(|script| script.start()));
        found
    }
}

fn opaque_phases(
    fu: &tcl_unit::api::FunctionUnit,
    statement: &Statement,
    analyser: &Analyser,
    (registry, shipped): (Registry<'_>, Option<&ShippedCommands<'_>>),
) -> Option<(Option<Span>, Vec<Span>)> {
    let (Statement::Call {
        command,
        args,
        tokens: Some(tokens),
        ..
    }
    | Statement::Barrier {
        command,
        args,
        tokens: Some(tokens),
        ..
    }) = statement
    else {
        return None;
    };
    if CommandTokens::evaluated_body(tokens).is_some() || tokens.synthetic.is_some() {
        return None;
    }
    let site = fu.abs_span(statement.span()).start();
    let head = match analyser.head_identities.binding_at(command, site) {
        RealmBindingFact::Unchanged => command.as_str(),
        RealmBindingFact::Command(target) => target,
        RealmBindingFact::Rebound => shipped?.spec(command)?.name,
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let invocation = registry.resolve_invocation(head, &words, registry.own_surface_query())?;
    let BodyExecutionSpec::CapturedLifecycle(contract) = invocation.semantics.body_execution?
    else {
        return None;
    };
    let required = &analyser.result.package_requires;
    if !required
        .iter()
        .any(|require| require.name == contract.provider.package)
    {
        return None;
    }
    let arguments = InvocationArguments::literals(&words);
    let BodyExecutionSelection::CapturedLifecycle(phases) = contract.select(arguments) else {
        return None;
    };
    let word = |argument: usize| {
        let word = tokens.words().get(argument + 1)?;
        Some(fu.abs_span(word.source().span))
    };
    let scripts = [phases.setup, phases.body, phases.cleanup]
        .into_iter()
        .flatten()
        .filter(|operand| operand.list_element.is_none())
        .filter_map(|operand| {
            let span = word(operand.argument)?;
            let start = usize::try_from(span.start()).ok()?;
            let inner = u32::try_from(words.get(operand.argument)?.len()).ok()?;
            (analyser.source.as_bytes().get(start) == Some(&b'{'))
                .then(|| Span::new(span.start() + 1, span.start() + 1 + inner))
        })
        .collect();
    let constraint = contract.constraint_argument(arguments).and_then(word);
    Some((constraint, scripts))
}

impl Analyser {
    /// Whether the lifecycle script at `at` follows one whose text sets
    /// `name`. A cleanup also runs after a script that failed, but it counts
    /// on what the one before it was written to set.
    pub(super) fn set_by_earlier_phase(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        name: &str,
        at: u32,
    ) -> bool {
        let registry = self.profile_registry();
        let regions = fu
            .cfg
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .filter_map(|statement| statement.tokens().and_then(CommandTokens::evaluated_body));
        for region in regions {
            let scripts: Vec<Span> = region
                .phases
                .iter()
                .filter_map(|phase| {
                    let spans = || phase.script.statements.iter().map(Statement::span);
                    let start = spans().map(Span::start).min()?;
                    let end = spans().map(Span::end).max()?;
                    Some(fu.abs_span(Span::new(start, end)))
                })
                .collect();
            let Some(reached) = scripts
                .iter()
                .position(|script| script.start() <= at && at < script.end())
            else {
                continue;
            };
            let mut walk =
                SpelledReads::new(name, registry.facts(), self.lexer_config().nested(), false);
            for script in &scripts[..reached] {
                if let Some(text) = super::super::helpers::source_slice(&self.source, *script) {
                    walk.run(&text);
                }
            }
            return walk.is_bound();
        }
        false
    }

    /// The first read in such a script of each name nothing in the function
    /// sets outside them.
    pub(super) fn collect_opaque_lifecycle_reads(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        params: &[String],
        ctx: &ReadBeforeSetCtx<'_>,
        exists_guards: &[super::super::helpers::ExistenceGuard],
        reads: &mut std::collections::HashMap<String, Span>,
    ) {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let calls = OpaqueLifecycle::all(fu, self, registry, ctx.constrained.shipped.as_ref());
        if calls.is_empty() {
            return;
        }
        let config = self.lexer_config().nested();
        let text = |span: Span| super::super::helpers::source_slice(&self.source, span);
        let condition_writes = super::super::helpers::collect_condition_writes(fu, |text| {
            super::spelled_reads::set_names(text, registry, config)
        });
        let mut names: Vec<String> = calls
            .iter()
            .flat_map(|call| &call.scripts)
            .filter_map(|script| text(*script))
            .flat_map(|script| spelled_names(&script, config))
            .collect();
        names.sort_unstable();
        names.dedup();
        let dialect = self.analysis_context();
        let dialect = Some(dialect.context().authoring_query());
        for name in names {
            let variable = base(&name);
            let plain = tcl_syntax::naming::without_leading_colons(variable);
            // These calls load a package, which may set what a namespace holds.
            if tcl_syntax::naming::is_qualified(plain.as_bytes())
                || (!ctx.initial_global
                    && (plain != variable || ctx.scope_aliases.contains(variable)))
                || params.iter().any(|param| param == variable)
                || [name.as_str(), variable, plain].iter().any(|name| {
                    ctx.extra_known_defined.contains(*name) || ctx.supp.suppresses(name)
                })
                || (ctx.initial_global && registry.startup_existence(plain, dialect).readable())
                || sets(fu, &name)
            {
                continue;
            }
            let sets_by_name = |head: &str, naming| self.setting_in_caller(head, naming, plain);
            let mut walk =
                SpelledReads::new(&name, registry, config, false).with_procedures(&sets_by_name);
            let mut walked = 0;
            for call in &calls {
                if ctx.initial_global && walked < call.span.start() {
                    // The function's own form may define nothing here, where
                    // the identity of a command is no longer known.
                    if let Some(between) = text(Span::new(walked, call.span.start())) {
                        walk.run(&between);
                    }
                    walked = call.span.end();
                }
                let known = exists_guards.iter().any(|(guarded, dominator)| {
                    tcl_syntax::naming::without_leading_colons(&guarded.compatibility_name())
                        == plain
                        && block_dominated_by(&fu.ssa, call.block, *dominator)
                }) || condition_writes.covers(plain, &fu.ssa, call.block, true)
                    || ctx.supp.unseen_call_before(
                        &fu.ssa,
                        call.block,
                        i32::try_from(call.index).unwrap_or(i32::MAX),
                        name != variable,
                    );
                if known {
                    break;
                }
                if let Some((guard, spelled)) = call
                    .constraint
                    .and_then(|guard| Some((guard, text(guard)?)))
                {
                    walk.follow(spelled.trim_matches(['{', '}']), guard.start());
                }
                let read = call
                    .scripts
                    .iter()
                    .find_map(|script| walk.first_unset(&text(*script)?, script.start()));
                let Some(read) = read else {
                    continue;
                };
                let spelled = text(read).is_some_and(|read| {
                    let read = read.trim_start_matches('$').trim_matches(['{', '}']);
                    tcl_syntax::naming::without_leading_colons(read)
                        == tcl_syntax::naming::without_leading_colons(&name)
                });
                if !spelled {
                    break;
                }
                if !ctx.constrained.may_bind(self, ctx.frame(), &name, read) {
                    let first = reads.entry(name.clone()).or_insert(read);
                    if read.start() < first.start() {
                        *first = read;
                    }
                    break;
                }
            }
        }
    }
}

/// Whether a statement of `fu` may set the variable or element `name`.
fn sets(fu: &tcl_unit::api::FunctionUnit, name: &str) -> bool {
    let name = tcl_syntax::naming::without_leading_colons(name);
    let variable = base(name);
    fu.ssa.blocks.values().any(|block| {
        block
            .statements
            .iter()
            .flat_map(|statement| statement.defs.keys())
            .any(|&symbol| {
                let set = tcl_syntax::naming::without_leading_colons(fu.ssa.var_name(symbol));
                base(set) == variable
                    && (set == name
                        || split_element_ref(name).is_none()
                        || split_element_ref(set).is_none()
                        || set.contains('$'))
            })
    })
}
