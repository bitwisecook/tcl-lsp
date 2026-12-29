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

//! Tail-call detection pass.
//!
//! Emits:
//!
//! - **O121** — "Use `tailcall` for self-recursion". Two
//!   variants:
//!   - **bare call**: `proc f {…} { …; f $args }` — the
//!     self-call is the final statement of the body.
//!   - **return substitution**: `return [f $args]`.
//! - **O122** — "Convert self-recursion to a `while` loop". A
//!   real source rewrite, not a hint: the whole proc is replaced
//!   with a `while {1}` body whose recursive call becomes a
//!   parameter reassignment. Fires when every self-call in the
//!   proc body is in tail position (the total count of self-calls
//!   equals the number of tail-position calls) and every one of
//!   them passes exactly one argument per parameter. Each call had
//!   a frame of its own and the loop has one, so nothing may tell
//!   them apart: no local keeps a value into the next iteration's
//!   reads, and no command asks about or reaches its frame.
//! - **O123** (hint-only) — "Accumulator-eligible non-tail
//!   self-recursion". Fires when there is at least one non-tail
//!   self-call inside an expression body (e.g., `return [expr
//!   {$n * [f [expr {$n - 1}]]}]`) — a common pattern worth
//!   converting to an accumulator recurrence.

use std::collections::HashSet;
use tcl_core_types::DiagCode;

use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::def_use::UseKind;
use crate::ir::{Procedure, Script, Statement};
use crate::naming::normalise_qualified_name;
use tcl_registry::Traits;
use tcl_registry::completion::CompletionCode;
use tcl_registry::hooks::LoweringHookId;

use super::helpers::spans::full_rewrite_span;
use super::{Optimisation, PassContext};

/// Whether `tailcall` is available in `dialect` — TIP 327, Tcl 8.6+,
/// derived from the profile's modelled runtime rather than a name list
/// (AGENTS.md: profile facts, never `match dialect_name` special-casing —
/// a list here silently excluded `tcl9.1` and every future 8.6+ shell).
/// A profile with no runtime at all (`f5-bigip`) has no Tcl surface to
/// rewrite and gates out naturally.
///
/// O122's `lassign`-based loop conversion needs a separate 8.5+ gate
/// (lassign is TIP 57, Tcl 8.5+), but a single-param body emits a bare
/// `set` and is dialect-agnostic.
fn runtime_at_least(
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    floor: tcl_dialect::TclVersion,
) -> bool {
    // `None` (no dialect info on the context — only set by the public-API
    // entry points that don't carry one) defaults to **enabled**.
    dialect.is_none_or(|profile| profile.runtime_base.is_some_and(|base| base >= floor))
}

fn tailcall_supported(dialect: Option<&'static tcl_dialect::DialectProfile>) -> bool {
    runtime_at_least(dialect, tcl_dialect::TclVersion::V8_6)
}

/// Whether `lassign` is available in `dialect`.  Same `None`-means-
/// enabled fallback as [`tailcall_supported`].
fn lassign_supported(dialect: Option<&'static tcl_dialect::DialectProfile>) -> bool {
    runtime_at_least(dialect, tcl_dialect::TclVersion::V8_5)
}

/// Run the tail-call detection pass. Emits `O121` for every
/// self-call in tail position (bare-call + return-subst variants),
/// plus the hint-only `O122` loop-conversion and `O123`
/// accumulator-candidate diagnostics described in the module docs.
///
/// O121 is gated on `tailcall`-supporting dialects (Tcl 8.6+ per TIP
/// 327).  Pre-8.6 dialects keep the O122 recursion-to-loop hint but
/// not the O121 `tailcall` suggestion.
pub fn run(ctx: &mut PassContext<'_>, cu: &CompilationUnit) {
    let emit_o121 = tailcall_supported(ctx.dialect);
    for (qname, proc) in &cu.ir_module.procedures {
        let self_names = self_name_variants(qname);
        // `tailcall` replaces the frame, so a body that reaches its caller's
        // frame would reach a different one (#2522).
        let emit_o121 = emit_o121 && !reaches_caller_frame(ctx, proc);
        let mut sites: Vec<TailSite> = Vec::new();
        collect_tail_sites(ctx, &proc.body, &self_names, proc, &mut sites, false, 0);
        // Recursion that nothing ends is an error in Tcl; neither a loop nor
        // `tailcall` would ever end (#3488).
        if always_leaves(&proc.body, &sites) && !returns_without_recursing(&proc.body, &sites) {
            continue;
        }
        if emit_o121 {
            sites.clear();
            collect_tail_sites(ctx, &proc.body, &self_names, proc, &mut sites, true, 0);
        }

        let names = SelfNames {
            names: &self_names,
            registry: ctx
                .registry
                .unwrap_or_else(|| tcl_registry::default_registry()),
        };
        let total_self_calls = count_self_calls_in_script(ctx.source, &proc.body, names);
        if !sites.is_empty()
            && sites.len() == total_self_calls
            && ctx.command_mutations.keeps_proc_binding(qname)
        {
            // O122: every self-call is in tail position. Emit a
            // real source rewrite — restructure the proc body as
            // a `while {1}` loop, replacing each tail call with
            // a parameter reassignment (`set p v` for single
            // param, `lassign` for multiple).  Multi-param
            // bodies need `lassign` (Tcl 8.5+).
            if proc.params.len() <= 1 || lassign_supported(ctx.dialect) {
                emit_loop_conversion(ctx, cu, (qname, proc), &sites);
            }
        }

        // O123: any non-tail self-call embedded in an expression
        // → accumulator candidate (hint-only).
        if non_tail_self_call_in_expression(&proc.body, &self_names, ctx.registry, 0) {
            let mut opt = Optimisation::new(
                DiagCode::O123,
                format!(
                    "Proc '{}' is a candidate for accumulator-style rewriting",
                    proc.name
                ),
                proc.span,
                "",
            );
            opt.hint_only = true;
            ctx.report(opt);
        }
    }
}

/// One tail-position self-call site — the span of the call
/// statement plus the argument texts (needed to build the loop
/// body's parameter reassignment).
#[derive(Debug, Clone)]
struct TailSite {
    /// Absolute source span of the tail-call statement.
    span: tcl_lexer::Span,
    /// The words passed to the recursive call, one entry per
    /// argument. `None` when the arguments could not be split into
    /// words with a fixed arity — a `{*}` expansion, or a value
    /// holding more than one command — which makes the O122 loop
    /// conversion unsafe.
    args: Option<Vec<String>>,
}

/// Produce the replacement parameter reassignment for a tail
/// call — `set p v` for a single param, `lassign [list v1 v2 …]
/// p1 p2 …` for multiple.
///
/// The multi-param form must use `[list …]`, **not** a braced
/// `{v1 v2 …}` word: a braced word suppresses all substitution, so
/// for plain `$var` args the params would be reassigned the literal
/// strings, and for the common `[expr {…}]` argument the braced list
/// is malformed (`list element in braces followed by "]"`) and Tcl
/// raises a hard runtime error.  `[list …]` evaluates each argument
/// and builds a proper list before `lassign` distributes it.
fn make_reassignment(params: &[String], args: &[String]) -> String {
    let params: Vec<String> = params
        .iter()
        .map(|name| super::propagation::render_propagation_word(name))
        .collect();
    if params.len() == 1 {
        format!("set {} {}", params[0], args[0])
    } else {
        let arg_list = args.join(" ");
        let param_list = params.join(" ");
        format!("lassign [list {arg_list}] {param_list}")
    }
}

/// Emit the O122 while-loop conversion rewrite on top of the
/// full proc span. Falls back silently when the proc's
/// `body_source` is not available (synthetic procs) or when
/// argument counts don't line up with parameter counts.
fn emit_loop_conversion(
    ctx: &mut PassContext<'_>,
    cu: &CompilationUnit,
    (qname, proc): (&str, &Procedure),
    sites: &[TailSite],
) {
    let Some(body_source) = &proc.body_source else {
        return;
    };
    if proc.params.is_empty() {
        return;
    }
    // In the loop, a path that neither recurses nor returns runs the loop
    // again instead of leaving the procedure (#2411); and a body that
    // reaches its caller's frame sees a different frame once its recursion
    // is a loop (#2522).
    if !always_leaves(&proc.body, sites) || reaches_caller_frame(ctx, proc) {
        return;
    }
    // A last parameter named `args` collects its words in a list, which a
    // plain assignment of the one word does not.
    if proc
        .params
        .last()
        .is_some_and(|param| crate::signature_scan::arity::is_variadic_formal_name(param))
        || !cu
            .procedures
            .get(qname)
            .is_some_and(|fu| one_frame_serves_every_call(ctx, fu, proc))
    {
        return;
    }
    // Every tail-call site must pass exactly `params.len()` args
    // — otherwise the loop conversion would lose information.
    for site in sites {
        if site
            .args
            .as_ref()
            .is_none_or(|args| args.len() != proc.params.len())
        {
            return;
        }
    }
    // Find the body_source within the outer source so we can
    // translate absolute call-site spans to body-local offsets.
    let proc_range = proc.span.as_range();
    if proc_range.end > ctx.source.len() {
        return;
    }
    let proc_text = &ctx.source[proc_range.clone()];
    let Some(body_offset_in_proc) = proc_text.find(body_source.as_str()) else {
        return;
    };
    let body_start_abs = proc_range.start + body_offset_in_proc;

    // Replace every tail-call site with the reassignment — in
    // reverse order so earlier substitutions don't shift later
    // offsets.
    let mut modified = body_source.clone();
    let mut ordered = sites.to_vec();
    ordered.sort_by_key(|s| std::cmp::Reverse(s.span.start()));
    for site in ordered {
        let site_range = site.span.as_range();
        if site_range.start < body_start_abs || site_range.end > body_start_abs + modified.len() {
            return;
        }
        let rel_start = site_range.start - body_start_abs;
        let rel_end = site_range.end - body_start_abs;
        let Some(args) = &site.args else {
            return;
        };
        let reassign = make_reassignment(&proc.params, args);
        modified.replace_range(rel_start..rel_end, &reassign);
    }

    // The body's bytes go into the loop as written, and the loop opens on
    // the `proc` line so they keep their indentation. Re-indenting each line
    // also indented the second line of a multi-line literal, which is part
    // of the value: `set note {line one\nline two}` gained four spaces
    // (#2118).
    let body = modified.trim_end();

    // Pull the short name + params_raw from the proc so the
    // replacement matches the original shape.
    let short_name = &proc.name;
    let params_raw = if proc.params_raw.is_empty() {
        proc.params.join(" ")
    } else {
        proc.params_raw.clone()
    };
    let replacement = format!("proc {short_name} {{{params_raw}}} {{while {{1}} {{{body}\n}}}}");

    ctx.report(Optimisation::new(
        DiagCode::O122,
        format!("Convert tail-recursive '{short_name}' to iterative loop"),
        full_rewrite_span(ctx.source, proc.span),
        replacement,
    ));
}

/// Whether `proc`'s body reaches a frame other than its own or asks its
/// depth (`upvar`, `uplevel`, `info level`, …, as the registry's frame-reach
/// traits say), which a loop or a `tailcall` changes.
fn reaches_caller_frame(ctx: &PassContext<'_>, proc: &Procedure) -> bool {
    let registry = ctx
        .registry
        .unwrap_or_else(|| tcl_registry::default_registry());
    crate::inline_uplevel::body_has_frame_reach(&proc.body, registry)
        || proc.body_source.as_ref().is_some_and(|body| {
            runs_a_command(body, registry, &|command| {
                (command.substituted && command.head.starts_with(['$', '[']))
                    || crate::inline_uplevel::command_reaches_frame(
                        command.head,
                        command.words,
                        registry,
                    )
            })
        })
}

/// Whether the calls of `proc` behave the same in one shared frame as in a
/// frame each (#3302).
fn one_frame_serves_every_call(ctx: &PassContext<'_>, fu: &FunctionUnit, proc: &Procedure) -> bool {
    let registry = ctx
        .registry
        .unwrap_or_else(|| tcl_registry::default_registry());
    fu.dynamic_names.is_clear()
        && !crate::inline_uplevel::body_has_loop_escape(&proc.body)
        && !proc.body_source.as_ref().is_none_or(|body| {
            // An escaped `$` may be read when the text it is in is.
            body.contains("\\$")
                || runs_a_command(body, registry, &|command| {
                    let traits = registry.invocation_traits(command.head, command.words, None);
                    let links = || {
                        let words: Vec<String> =
                            command.words.iter().map(|&word| word.to_owned()).collect();
                        crate::var_scoping::is_scope_alias_call(registry, command.head, &words)
                    };
                    traits.contains(Traits::PERFORMS_SUBSTITUTION)
                        || (command.substituted
                            && (traits.intersects(Traits::BREAKS_LOOP | Traits::CONTINUES_LOOP)
                                || links()))
                })
        })
        && !links_a_variable_on_some_path(proc, registry)
        && !reads_an_earlier_local(ctx.source, fu, proc, registry)
}

/// Whether a call of `proc` may skip a `global`, `variable` or the like that
/// another call runs: it has a local of that name, where the loop still has the
/// link an earlier call made. Links are taken only as commands of the body
/// itself with no `return` before them.
fn links_a_variable_on_some_path(
    proc: &Procedure,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    let links = |statement: &Statement| {
        let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = statement else {
            return false;
        };
        let command = statement.canonical_command_or_source();
        crate::var_scoping::is_scope_alias_call(registry, command, args)
    };
    let count = |script: &Script, wanted: &dyn Fn(&Statement) -> bool| {
        let mut found = 0_usize;
        crate::ir::for_each_statement(script, &mut |statement| {
            found += usize::from(wanted(statement));
        });
        found
    };
    let statements = &proc.body.statements;
    let always_reached = statements
        .iter()
        .take_while(|&statement| {
            let alone = Script {
                statements: vec![statement.clone()],
                ..Script::default()
            };
            count(&alone, &|statement| {
                leaves_the_procedure(statement) && !links(statement)
            }) == 0
        })
        .filter(|statement| links(statement))
        .count();
    always_reached != count(&proc.body, &links)
}

/// Whether `statement` itself may end its procedure without an error.
fn leaves_the_procedure(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Return { .. } | Statement::Barrier { .. }
    )
}

/// The procedures of `cu` whose calls need a frame each, by the span of their
/// definitions: one that reaches another frame, asks its depth, runs a computed
/// command, traces a variable, is traced itself, or returns with a level or a
/// code other than an error's, or that names such a procedure.
///
/// So does one that calls a command which neither the registry nor the module
/// describes: an object, or a procedure of another file, may look at the frame
/// (#3479).
///
/// A name the module renames or aliases counts as one. A rebinding whose name
/// is computed does not: a `package require` alone may be one.
///
/// This reads the whole module, so it is asked of the assembled rewrites and
/// not by the pass, which a caller may run on one procedure at a time.
pub(super) fn procedures_needing_their_frames(
    cu: &CompilationUnit,
    registry: &tcl_registry::CommandRegistry,
) -> Vec<tcl_lexer::Span> {
    let procedures = &cu.ir_module.procedures;
    let module_names: HashSet<String> = procedures
        .keys()
        .flat_map(|qname| self_name_variants(qname))
        .collect();
    let unknown = |head: &str| {
        is_computed(head) || (registry.get(head).is_none() && !module_names.contains(head))
    };
    let needs = |command: &FoundCommand<'_>| {
        // A condition or a list is read as a script here too.
        (command.substituted && unknown(command.head))
            || crate::inline_uplevel::possible_traits(command.head, command.words, registry)
                .contains(Traits::ESTABLISHES_VARIABLE_TRACE)
            || crate::inline_uplevel::command_reaches_frame(command.head, command.words, registry)
            || (registry
                .get(command.head)
                .is_some_and(|spec| spec.lowering_hook == Some(LoweringHookId::Return))
                && !returns_or_raises(command, registry))
    };
    let runs_an_unknown_command = |body: &Script| {
        let mut found = false;
        crate::ir::for_each_statement(body, &mut |statement| {
            found |= matches!(statement, Statement::Call { command, .. }
                | Statement::Barrier { command, .. } if unknown(command));
        });
        found
    };
    let traced = |qname: &str| {
        cu.ir_module.has_dynamic_trace
            || cu
                .ir_module
                .traced_commands
                .contains(qname.trim_start_matches("::"))
    };
    let mut sensitive: HashSet<&str> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut pending: Vec<(&str, HashSet<&str>)> = Vec::new();
    for (qname, procedure) in procedures {
        let body = procedure.body_source.as_deref().unwrap_or_default();
        if procedure.body_source.is_none()
            || traced(qname)
            || runs_an_unknown_command(&procedure.body)
            || crate::cfg_builder::upvar_info::reaches_caller_frame(
                &procedure.body,
                &procedure.params,
            ) != crate::cfg_builder::upvar_info::CallerFrameReach::None
            || runs_a_command(body, registry, &needs)
        {
            sensitive.insert(qname);
            names.extend(self_name_variants(qname));
        } else {
            let words = body
                .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-')))
                .filter(|word| !word.is_empty())
                .collect();
            pending.push((qname, words));
        }
    }
    loop {
        let (reached, rest): (Vec<_>, Vec<_>) = pending.into_iter().partition(|(_, words)| {
            words.iter().any(|word| {
                names.contains(*word) || !cu.command_mutations.observed_proc_binding(word)
            })
        });
        pending = rest;
        if reached.is_empty() {
            break;
        }
        for (qname, _) in reached {
            sensitive.insert(qname);
            names.extend(self_name_variants(qname));
        }
    }
    procedures
        .iter()
        .filter(|(qname, _)| sensitive.contains(qname.as_str()))
        .map(|(_, procedure)| procedure.span)
        .collect()
}

/// Whether a local other than a parameter may be read before the call that
/// reads it has written it: in one frame the read would find what an earlier
/// call left there.
fn reads_an_earlier_local(
    source: &str,
    fu: &FunctionUnit,
    proc: &Procedure,
    registry: &tcl_registry::CommandRegistry,
) -> bool {
    let loop_variables = loop_only_variables(source, proc);
    let is_local = |name: &str| {
        !name.contains("::")
            && !proc.params.iter().any(|param| param == name)
            && !loop_variables.contains(name)
    };
    if super::elimination::collect_rmw_hidden_reads(fu, registry)
        .iter()
        .any(|name| is_local(name))
    {
        return true;
    }
    // What a script in a `[catch {…}]` reads is in no chain.
    let locals: HashSet<&str> = fu
        .ssa
        .var_names()
        .iter()
        .map(String::as_str)
        .filter(|name| is_local(name))
        .collect();
    let names_a_local = |text: &&str| {
        text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| locals.contains(word))
    };
    if runs_a_command(
        proc.body_source.as_deref().unwrap_or_default(),
        registry,
        &|command| {
            command.substituted
                && registry
                    .get(command.head)
                    .is_none_or(|spec| spec.lowering_hook != Some(LoweringHookId::Expr))
                && command.braced.iter().any(names_a_local)
        },
    ) {
        return true;
    }
    // The versions that may hold what the frame held at entry.
    let blocks = || fu.ssa.blocks.values();
    let mut earlier: HashSet<_> = blocks()
        .flat_map(|block| &block.statements)
        .filter(|statement| !surely_writes(&statement.statement, registry))
        .flat_map(|statement| &statement.defs)
        .map(|(&symbol, &version)| (symbol, version))
        .collect();
    loop {
        let before = earlier.len();
        for phi in blocks().flat_map(|block| &block.phis) {
            if phi
                .incoming
                .values()
                .any(|&version| version == 0 || earlier.contains(&(phi.name, version)))
            {
                earlier.insert((phi.name, phi.version));
            }
        }
        if earlier.len() == before {
            break;
        }
    }
    let earlier: HashSet<(&str, u32)> = earlier
        .iter()
        .map(|&(symbol, version)| (fu.ssa.var_name(symbol), version))
        .collect();
    fu.def_use.chains.values().any(|chain| {
        let (name, version) = &chain.key;
        is_local(name)
            && (*version == 0 || earlier.contains(&(name.as_str(), *version)))
            && chain
                .uses
                .iter()
                .any(|site| site.kind != UseKind::PhiIncoming)
    })
}

/// Whether `statement` always gives each variable it writes a whole new value
/// or links it anew. An element write leaves the array's other elements; a
/// `regexp` that does not match, or a `foreach` over nothing, writes nothing.
fn surely_writes(statement: &Statement, registry: &tcl_registry::CommandRegistry) -> bool {
    match statement {
        Statement::AssignConst { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::Incr { name, .. } => !name.contains('('),
        Statement::Call { .. } | Statement::Barrier { .. } => registry
            .get(statement.canonical_command_or_source())
            .is_some_and(|spec| spec.traits.contains(Traits::CREATES_SCOPE_ALIAS)),
        _ => false,
    }
}

/// The `foreach` variables of `proc` that nothing outside their loops names.
fn loop_only_variables(source: &str, proc: &Procedure) -> HashSet<String> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut loops: Vec<(String, std::ops::Range<usize>)> = Vec::new();
    crate::ir::for_each_statement(&proc.body, &mut |statement| {
        if let Statement::Foreach {
            span, iterators, ..
        } = statement
        {
            // The list words are read before the loop gives them a value.
            let in_a_list = |name: &str| {
                iterators
                    .iter()
                    .any(|iterator| iterator.list_arg.split(|c| !is_word(c)).any(|w| w == name))
            };
            let variables = iterators
                .iter()
                .flat_map(|iterator| &iterator.vars)
                .filter(|name| !in_a_list(name));
            loops.extend(variables.map(|name| (name.clone(), span.as_range())));
        }
    });
    let Some(text) = source.get(proc.span.as_range()) else {
        return HashSet::new();
    };
    let confined = |name: &str| {
        !name.is_empty()
            && text.match_indices(name).all(|(at, _)| {
                let start = proc.span.start() as usize + at;
                text[..at].ends_with(is_word)
                    || text[at + name.len()..].starts_with(is_word)
                    || loops
                        .iter()
                        .any(|(variable, span)| variable == name && span.contains(&start))
            })
    };
    loops
        .iter()
        .filter(|(name, _)| confined(name))
        .map(|(name, _)| name.clone())
        .collect()
}

/// A command as [`runs_a_command`] finds it.
struct FoundCommand<'a> {
    head: &'a str,
    words: &'a [&'a str],
    /// The words written in braces.
    braced: &'a [&'a str],
    /// A `{*}` gives some of its words.
    expanded: bool,
    /// It stands in a `[…]` of its own.
    substituted: bool,
}

/// Whether a command's name is known only when it runs.
fn is_computed(head: &str) -> bool {
    head.contains(['$', '['])
}

/// Whether the `return` gives its caller a value or an error, from any depth of
/// calls alike.
fn returns_or_raises(command: &FoundCommand<'_>, registry: &tcl_registry::CommandRegistry) -> bool {
    use tcl_registry::value_transfer::completion::ReturnDecoding;
    let words = tcl_registry::InvocationArguments::literals(command.words);
    !command.expanded
        && match registry.return_completion(words) {
            ReturnDecoding::Completes(returned) => {
                returned.level <= 1
                    && matches!(returned.code, CompletionCode::Ok | CompletionCode::Error)
            }
            ReturnDecoding::Rejects => true,
            ReturnDecoding::Unknown(_) => false,
        }
}

/// Whether `wanted` holds of a command anywhere in `script`. Every braced word
/// is read as a script too: any of them may be one.
fn runs_a_command(
    script: &str,
    registry: &tcl_registry::CommandRegistry,
    wanted: &dyn Fn(&FoundCommand<'_>) -> bool,
) -> bool {
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    runs_a_command_at((script, false), config, wanted, 0)
}

fn runs_a_command_at(
    (script, substituted): (&str, bool),
    config: tcl_lexer::LexerConfig,
    wanted: &dyn Fn(&FoundCommand<'_>) -> bool,
    depth: u32,
) -> bool {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return true;
    }
    let nested = |script: (&str, bool)| runs_a_command_at(script, config, wanted, depth + 1);
    crate::segmenter::segment_commands_with_offset_and_config(script, 0, config)
        .iter()
        .any(|command| {
            let Some((head, words)) = command.texts.split_first() else {
                return false;
            };
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let braced: Vec<&str> = command
                .argv
                .iter()
                .zip(&command.texts)
                .filter(|(token, _)| token.kind == tcl_lexer::TokenType::Str)
                .map(|(_, text)| text.as_str())
                .collect();
            let found = FoundCommand {
                head,
                words: &words,
                braced: &braced,
                expanded: command
                    .expand_word
                    .as_ref()
                    .is_some_and(|words| words.contains(&true)),
                substituted,
            };
            wanted(&found)
                || command
                    .argv
                    .iter()
                    .zip(&command.texts)
                    .any(|(token, text)| {
                        if token.kind == tcl_lexer::TokenType::Str {
                            return nested((text, false));
                        }
                        crate::var_refs::command_subst_texts_with_config(text, config)
                            .iter()
                            .any(|inner| nested((inner, true)))
                    })
        })
}

/// Whether `script` may leave its procedure other than by one of the tail-call
/// `sites`.
fn returns_without_recursing(script: &Script, sites: &[TailSite]) -> bool {
    let mut found = false;
    crate::ir::for_each_statement(script, &mut |statement| {
        found |= leaves_the_procedure(statement)
            && !sites
                .iter()
                .any(|site| site.span.start() == statement.span().start());
    });
    found
}

/// Whether every path through `script` ends in a `return` or one of the
/// tail-call `sites`: nothing falls off its end.
fn always_leaves(script: &Script, sites: &[TailSite]) -> bool {
    let Some(last) = script.statements.last() else {
        return false;
    };
    match last {
        Statement::Return { .. } => true,
        Statement::If {
            clauses, else_body, ..
        } => {
            else_body
                .as_ref()
                .is_some_and(|body| always_leaves(body, sites))
                && clauses
                    .iter()
                    .all(|clause| always_leaves(&clause.body, sites))
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            default_body
                .as_ref()
                .is_some_and(|body| always_leaves(body, sites))
                && arms.iter().all(|arm| {
                    arm.fallthrough || arm.body.as_ref().is_some_and(|b| always_leaves(b, sites))
                })
        }
        other => {
            let span = other.span();
            sites.iter().any(|site| site.span.start() == span.start())
        }
    }
}

/// The names a procedure is called by, with the registry that says which
/// words of a command run in this frame — what a self-call count reads.
#[derive(Clone, Copy)]
struct SelfNames<'a> {
    names: &'a HashSet<String>,
    registry: &'a tcl_registry::CommandRegistry,
}

impl SelfNames<'_> {
    fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }
}

/// Count every textual reference to a self-name across the script — tail,
/// non-tail, inside conditions, inside argument substitutions.  Reads the
/// source-level argument text to catch `[self …]` substitutions the IR does
/// not parse into a Call.
///
/// This is O122's safety gate: the loop conversion fires only when the count
/// equals the number of tail-position sites, i.e. when nothing recurses
/// outside a tail call.  A control-flow condition is not a tail position and
/// the loop body would still evaluate it, so `if {[f $n]} …` counts.
/// Conditions live in the IR as a parsed `ExprNode` rather than argument
/// text, hence the count from the expression walk.
fn count_self_calls_in_script(source: &str, script: &Script, self_names: SelfNames<'_>) -> usize {
    let mut count = 0;
    count_self_calls_in_script_impl(source, script, self_names, &mut count);
    count
}

fn count_self_calls_in_script_impl(
    source: &str,
    script: &Script,
    self_names: SelfNames<'_>,
    count: &mut usize,
) {
    for stmt in &script.statements {
        count_self_calls_in_stmt(source, stmt, self_names, count);
    }
}

/// Count self-calls in the source text covered by `span`, for the IR nodes
/// — expression conditions — that keep no argument text.
fn count_self_calls_in_span(
    source: &str,
    span: tcl_lexer::Span,
    self_names: SelfNames<'_>,
) -> usize {
    // Text the source does not hold may call it: one call no rewrite accounts for.
    source
        .get(span.as_range())
        .map_or(1, |text| count_bracket_self_calls(text, self_names))
}

fn count_self_calls_in_stmt(
    source: &str,
    stmt: &Statement,
    self_names: SelfNames<'_>,
    count: &mut usize,
) {
    match stmt {
        Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } => {
            if self_names.contains(command) {
                *count += 1;
            }
            for arg in args {
                *count += count_bracket_self_calls(arg, self_names);
            }
        }
        Statement::Return {
            value: Some(v),
            braced,
            ..
        } if !*braced => {
            *count += count_bracket_self_calls(v, self_names);
        }
        Statement::AssignValue { value, .. } => {
            *count += count_bracket_self_calls(value, self_names);
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                *count +=
                    count_expression_self_calls(&c.condition, source, c.condition_span, self_names);
                count_self_calls_in_script_impl(source, &c.body, self_names, count);
            }
            if let Some(eb) = else_body {
                count_self_calls_in_script_impl(source, eb, self_names, count);
            }
        }
        Statement::For {
            init,
            next,
            body,
            condition,
            condition_span,
            ..
        } => {
            *count += count_expression_self_calls(condition, source, *condition_span, self_names);
            count_self_calls_in_script_impl(source, init, self_names, count);
            count_self_calls_in_script_impl(source, next, self_names, count);
            count_self_calls_in_script_impl(source, body, self_names, count);
        }
        Statement::While {
            body,
            condition,
            condition_span,
            ..
        } => {
            *count += count_expression_self_calls(condition, source, *condition_span, self_names);
            count_self_calls_in_script_impl(source, body, self_names, count);
        }
        Statement::Foreach {
            body, iterators, ..
        } => {
            for it in iterators {
                if !it.list_braced {
                    *count += count_bracket_self_calls(&it.list_arg, self_names);
                }
            }
            count_self_calls_in_script_impl(source, body, self_names, count);
        }
        // A body that runs in this frame and carries nothing else to read.
        // `Block` and `UpFrame` are here because the wildcard this match used
        // to close with counted them as zero (#2118).
        Statement::Catch { body, .. }
        | Statement::Block { body, .. }
        | Statement::UpFrame { body, .. } => {
            count_self_calls_in_script_impl(source, body, self_names, count);
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            count_self_calls_in_script_impl(source, body, self_names, count);
            for h in handlers {
                count_self_calls_in_script_impl(source, &h.body, self_names, count);
            }
            if let Some(fb) = finally_body {
                count_self_calls_in_script_impl(source, fb, self_names, count);
            }
        }
        Statement::Switch { .. } => count_self_calls_in_switch(source, stmt, self_names, count),
        // A fused statement keeps a parsed expression or a bare amount string
        // in place of argument text, so there is nothing for the scanner to
        // read and the arms were never written: `set acc [expr {$acc + [f …]}]`
        // (`AssignExpr`), `expr {[f …]}` (`ExprEval`) and `incr acc [f …]`
        // (`Incr`) all counted zero. Under-counting is the unsound direction —
        // it makes the tail-site count match the total and opens the gate —
        // so each is read whole: the assignment and the increment from their
        // source slice, whose `[…]` the walk enters, and a bare `expr` from
        // its parsed expression, whose braced word the slice keeps literal
        // (#2118).
        Statement::AssignExpr { span, .. } | Statement::Incr { span, .. } => {
            *count += count_self_calls_in_span(source, *span, self_names);
        }
        Statement::ExprEval { expr, span, .. } => {
            *count += count_expression_self_calls(expr, source, *span, self_names);
        }
        // A braced `return {[f …]}` — the unbraced form is counted above —
        // is literal text, and an `AssignConst` value is a constant by
        // construction: neither runs a call. Naming them rather than falling
        // through a wildcard is what makes this match exhaustive, so the next
        // fused variant is a compile error here instead of a silently-opened
        // gate.
        Statement::AssignConst { .. } | Statement::Return { .. } => {}
    }
}

/// The `switch` arm of [`count_self_calls_in_stmt`], split out to keep that
/// match readable now that it names every statement variant.
fn count_self_calls_in_switch(
    source: &str,
    stmt: &Statement,
    self_names: SelfNames<'_>,
    count: &mut usize,
) {
    let Statement::Switch {
        arms,
        default_body,
        subject,
        subject_braced,
        ..
    } = stmt
    else {
        return;
    };
    if !*subject_braced {
        *count += count_bracket_self_calls(subject, self_names);
    }
    for a in arms {
        if let Some(b) = &a.body {
            count_self_calls_in_script_impl(source, b, self_names, count);
        }
    }
    if let Some(db) = default_body {
        count_self_calls_in_script_impl(source, db, self_names, count);
    }
}

/// Count the self-calls the command substitutions in `text` run, read by the
/// shared substitution walk (`ir_helpers`): every command of a bracket
/// script, wherever a newline or `;` puts it — `[\nwalk …]` runs `walk`
/// (#2118) — and the commands a braced expression or a protected script of
/// one runs in this frame. Over-counting only refuses the conversion, so a
/// text the walk cannot read counts one more, and the count is never below
/// [`command_start_mentions`], which reaches what the walk does not.
fn count_bracket_self_calls(text: &str, self_names: SelfNames<'_>) -> usize {
    let walked = self_calls_among(
        &crate::ir_helpers::command_substitutions_in_surfaces_with_replay(
            &[text],
            false,
            false,
            self_names.registry,
            None,
            None,
        ),
        self_names,
    );
    walked.max(command_start_mentions(text, self_names))
}

/// [`count_bracket_self_calls`] over a parsed expression — a condition or a
/// bare `expr` — whose braced source word the text walk keeps literal, bounded
/// below by the mentions in its source text at `span`.
fn count_expression_self_calls(
    expr: &crate::ExprNode,
    source: &str,
    span: tcl_lexer::Span,
    self_names: SelfNames<'_>,
) -> usize {
    let walked = self_calls_among(
        &crate::ir_helpers::expression_command_substitutions_with_replay(
            expr,
            self_names.registry,
            None,
            None,
            None,
        ),
        self_names,
    );
    walked.max(
        source
            .get(span.as_range())
            .map_or(1, |text| command_start_mentions(text, self_names)),
    )
}

/// Every self-name in `text` where a command can start — after `[`, `;`,
/// `{` or a line break, whitespace and backslash-newlines skipped — however
/// the words around it quote it. A lexical bound with no Tcl parse: it
/// reaches a call the substitution walk does not, in a body nested in a
/// substitution (`[if {$n} {list [f 0]}]`) or a value lowering stored
/// without its quotes (`set v "{[f 0]}"` keeps `{[f 0]}`), and it counts a
/// mention that runs nothing (`{f}`), which only refuses the conversion.
fn command_start_mentions(text: &str, self_names: SelfNames<'_>) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut at_start = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'[' | b';' | b'{' | b'\n' => {
                at_start = true;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'\\' if bytes.get(i + 1) == Some(&b'\n') => i += 2,
            _ => {
                let start = i;
                while bytes
                    .get(i)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':'))
                {
                    i += 1;
                }
                if at_start
                    && text
                        .get(start..i)
                        .is_some_and(|word| self_names.contains(word))
                {
                    count += 1;
                }
                if i == start {
                    i += 1;
                }
                at_start = false;
            }
        }
    }
    count
}

fn self_calls_among(
    found: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    self_names: SelfNames<'_>,
) -> usize {
    let calls = found
        .all_commands()
        .filter(|words| {
            words
                .first()
                .and_then(crate::ir_helpers::CommandWord::literal)
                .is_some_and(|head| self_names.contains(head))
        })
        .count();
    calls + usize::from(found.opaque)
}

/// Whether `value` (a `return` argument) is an accumulator-eligible
/// non-tail self-recursion, gated on the argument being an `[expr {…}]`
/// wrapper:
///
/// 1. the argument is an `[expr {…}]` command substitution (not a plain
///    `[self …]` tail call, which O121 already handles) — the head is
///    recognised via the registry's `EXPR_CONCATENATES_ARGS` trait, not a
///    name match;
/// 2. it embeds **exactly one** self-call — tree recursion like
///    `fib` (`[fib …] + [fib …]`, two calls) is *not* a simple
///    accumulator and must not fire;
/// 3. it contains an associative operator (`+` / `*`) so introducing an
///    accumulator parameter is meaningful.
fn is_accumulator_pattern(
    value: &str,
    self_names: &HashSet<String>,
    registry: Option<&tcl_registry::CommandRegistry>,
) -> bool {
    let Some((head, _)) = parse_return_subst(
        value,
        tcl_lexer::LexerConfig::for_profile(
            registry.and_then(tcl_registry::CommandRegistry::profile),
        ),
    ) else {
        return false;
    };
    let head_is_expr = registry.and_then(|r| r.get(&head)).is_some_and(|s| {
        s.traits
            .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
    });
    if !head_is_expr {
        return false;
    }
    let names = SelfNames {
        names: self_names,
        registry: registry.unwrap_or_else(|| tcl_registry::default_registry()),
    };
    if count_bracket_self_calls(value, names) != 1 {
        return false;
    }
    value.contains('+') || value.contains('*')
}

/// Detect a non-tail self-call embedded in an expression body
/// or a return's command substitution — the accumulator pattern.
/// `depth` is the nesting level of `script` — see
/// [`super::MAX_OPTIMISER_WALK_DEPTH`].
fn non_tail_self_call_in_expression(
    script: &Script,
    self_names: &HashSet<String>,
    registry: Option<&tcl_registry::CommandRegistry>,
    depth: u32,
) -> bool {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return false;
    }
    for stmt in &script.statements {
        if non_tail_in_stmt(stmt, self_names, registry, depth) {
            return true;
        }
    }
    false
}

fn non_tail_in_stmt(
    stmt: &Statement,
    self_names: &HashSet<String>,
    registry: Option<&tcl_registry::CommandRegistry>,
    depth: u32,
) -> bool {
    match stmt {
        Statement::Return {
            value: Some(v),
            braced,
            ..
        } => {
            // Braced `return {[f $n]}` is literal text — never
            // executed as a call.
            if *braced {
                return false;
            }
            is_accumulator_pattern(v, self_names, registry)
        }
        // Accumulator sites come from `return` statements only, so
        // an assignment never contributes an O123 candidate.
        Statement::If {
            clauses, else_body, ..
        } => {
            clauses
                .iter()
                .any(|c| non_tail_self_call_in_expression(&c.body, self_names, registry, depth + 1))
                || else_body.as_ref().is_some_and(|b| {
                    non_tail_self_call_in_expression(b, self_names, registry, depth + 1)
                })
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            arms.iter().any(|a| {
                a.body.as_ref().is_some_and(|b| {
                    non_tail_self_call_in_expression(b, self_names, registry, depth + 1)
                })
            }) || default_body.as_ref().is_some_and(|b| {
                non_tail_self_call_in_expression(b, self_names, registry, depth + 1)
            })
        }
        Statement::For {
            init, body, next, ..
        } => {
            non_tail_self_call_in_expression(init, self_names, registry, depth + 1)
                || non_tail_self_call_in_expression(body, self_names, registry, depth + 1)
                || non_tail_self_call_in_expression(next, self_names, registry, depth + 1)
        }
        Statement::While { body, .. }
        | Statement::Catch { body, .. }
        | Statement::Foreach { body, .. } => {
            non_tail_self_call_in_expression(body, self_names, registry, depth + 1)
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            non_tail_self_call_in_expression(body, self_names, registry, depth + 1)
                || handlers.iter().any(|h| {
                    non_tail_self_call_in_expression(&h.body, self_names, registry, depth + 1)
                })
                || finally_body.as_ref().is_some_and(|fb| {
                    non_tail_self_call_in_expression(fb, self_names, registry, depth + 1)
                })
        }
        _ => false,
    }
}

/// Return the set of command names that refer to `qname` — the
/// normalised qualified name, its short (final) segment, and the
/// global form without the leading `::`.
fn self_name_variants(qname: &str) -> HashSet<String> {
    let mut names: HashSet<String> = HashSet::new();
    let normalised = normalise_qualified_name(qname);
    names.insert(normalised.clone());
    if let Some(short) = normalised.rsplit("::").next()
        && !short.is_empty()
    {
        names.insert(short.to_owned());
    }
    if let Some(stripped) = normalised.strip_prefix("::") {
        names.insert(stripped.to_owned());
    }
    names
}

/// Record the tail site for a bare self-call, `f $args`, and report its
/// O121 rewrite.
///
/// The rewrite prefixes the call as written: `full_rewrite_span` only
/// extends the statement span through trailing closers, so its text is the
/// call verbatim, with braces, quotes, `{*}` markers and spacing intact.
/// The IR's `args` hold each word's *value* with its delimiters stripped,
/// which cannot be reassembled into the source that produced it, so both
/// the `tailcall` text and the loop conversion's arguments read the source.
fn collect_bare_call_site(
    ctx: &mut PassContext<'_>,
    span: tcl_lexer::Span,
    command: &str,
    proc: &Procedure,
    sites: &mut Vec<TailSite>,
    emit_o121: bool,
) {
    let rewrite_span = full_rewrite_span(ctx.source, span);
    let call_text = ctx.source.get(rewrite_span.as_range());
    if emit_o121 {
        let replacement = match call_text {
            Some(text) => format!("tailcall {text}"),
            None => format!("tailcall {command}"),
        };
        ctx.report(Optimisation::new(
            DiagCode::O121,
            format!("Use tailcall for self-recursion in proc '{}'", proc.name),
            rewrite_span,
            replacement,
        ));
    }
    // `[list …]` must receive the words as written, so a braced or quoted
    // argument stays one element.
    let args = call_text.and_then(|text| {
        split_call_arguments(text, tcl_lexer::LexerConfig::for_profile(ctx.dialect))
    });
    sites.push(TailSite {
        span: rewrite_span,
        args,
    });
}

/// Record the tail site for a return substitution, `return [f $args]`, and
/// report its O121 rewrite. Does nothing when `value` is not a single
/// command substitution of a self-name.
fn collect_return_subst_site(
    ctx: &mut PassContext<'_>,
    span: tcl_lexer::Span,
    value: &str,
    self_names: &HashSet<String>,
    proc: &Procedure,
    sites: &mut Vec<TailSite>,
    emit_o121: bool,
) {
    let config = tcl_lexer::LexerConfig::for_profile(ctx.dialect);
    let Some((call_head, call_args)) = parse_return_subst(value, config) else {
        return;
    };
    if !self_names.contains(&call_head) {
        return;
    }
    let rewrite_span = full_rewrite_span(ctx.source, span);
    if emit_o121 {
        let replacement = if call_args.is_empty() {
            format!("tailcall {call_head}")
        } else {
            format!("tailcall {call_head} {call_args}")
        };
        ctx.report(Optimisation::new(
            DiagCode::O121,
            format!("Use tailcall for self-recursion in proc '{}'", proc.name),
            rewrite_span,
            replacement,
        ));
    }
    let args = if call_args.is_empty() {
        Some(Vec::new())
    } else {
        split_call_arguments(&format!("{call_head} {call_args}"), config)
    };
    sites.push(TailSite {
        span: rewrite_span,
        args,
    });
}

/// Recursively walk `script` collecting self-calls in tail
/// position. Only the last statement of each script (and the
/// tail position of each `if` / `switch` branch) is considered.
///
/// When `emit_o121` is false (pre-8.6 dialect), tail sites are
/// still collected (so O122 loop conversion can still fire if every
/// self-call is in tail position) but the O121 `tailcall`
/// rewrite suggestion is suppressed.
/// `depth` is the nesting level of `script` — see
/// [`super::MAX_OPTIMISER_WALK_DEPTH`].
fn collect_tail_sites(
    ctx: &mut PassContext<'_>,
    script: &Script,
    self_names: &HashSet<String>,
    proc: &Procedure,
    sites: &mut Vec<TailSite>,
    emit_o121: bool,
    depth: u32,
) {
    if super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth) {
        return;
    }
    let Some(last) = script.statements.last() else {
        return;
    };
    match last {
        Statement::Call { span, command, .. } if self_names.contains(command) => {
            collect_bare_call_site(ctx, *span, command, proc, sites, emit_o121);
        }
        Statement::Return {
            span,
            value: Some(v),
            braced,
            ..
        } => {
            // `return {[f $n]}` is a braced literal — the substitution is
            // never executed — so neither O121 nor the site count toward
            // O122 should fire.
            if !*braced {
                collect_return_subst_site(ctx, *span, v, self_names, proc, sites, emit_o121);
            }
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                collect_tail_sites(ctx, &c.body, self_names, proc, sites, emit_o121, depth + 1);
            }
            if let Some(eb) = else_body {
                collect_tail_sites(ctx, eb, self_names, proc, sites, emit_o121, depth + 1);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms {
                if let Some(b) = &a.body {
                    collect_tail_sites(ctx, b, self_names, proc, sites, emit_o121, depth + 1);
                }
            }
            if let Some(db) = default_body {
                collect_tail_sites(ctx, db, self_names, proc, sites, emit_o121, depth + 1);
            }
        }
        _ => {}
    }
}

/// Split a whole command's text into its top-level Tcl words, the command
/// name first.
///
/// One entry per word, which is what O122's one-argument-per-parameter gate
/// counts: `f [expr {$n - 1}] [expr {$acc * $n}]` is three words, not nine.
/// Grouping the lexer's own tokens into words keeps a `{…}`, `[…]`, `"…"`
/// or `${…}` word intact where splitting on whitespace would count its
/// inner spaces.
///
/// The text must start at the command name, not at the first argument: a
/// word is lexed according to its position, so an argument such as `#stop`
/// is a comment at command position and an ordinary word after one.
///
/// `None` when the arity is not statically known — a `{*}` expansion, whose
/// runtime word count is unbounded, or more than one command, from a
/// newline inside the substitution.  The gate refuses a site it cannot
/// count rather than rewrite it against a wrong arity.
fn split_command_words(text: &str, config: tcl_lexer::LexerConfig) -> Option<Vec<String>> {
    let trimmed = tcl_syntax::backslash::trim_blanks(text);
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let tokens = tcl_lexer::Lexer::with_config(trimmed, config)
        .tokenise_all()
        .ok()?;
    let commands = tcl_lexer::group_commands(&tokens, trimmed, config);
    let [command] = commands.as_slice() else {
        return None;
    };
    if !command.expand_markers.is_empty() {
        return None;
    }
    command
        .words
        .iter()
        .map(|word| {
            // The lexer's inner-end convention leaves a delimited word's
            // closer outside the span. `word_span_at` puts it back for every
            // delimited form, `${name}` included — its token-based sibling
            // knows only `{`, `[` and `"` openers and would cut `${n}` back
            // to `${n`.
            let end = tcl_lexer::word_span_at(trimmed, word.span)
                .end()
                .max(word.span.end());
            trimmed
                .get(word.span.start() as usize..end as usize)
                .map(str::to_owned)
        })
        .collect()
}

/// The arguments of a self-call, one entry per argument, or `None` when
/// their arity is not statically known. Splits the whole command so each
/// word is lexed in the position it actually occupies, then drops the
/// command name.
fn split_call_arguments(command_text: &str, config: tcl_lexer::LexerConfig) -> Option<Vec<String>> {
    let mut words = split_command_words(command_text, config)?;
    if words.is_empty() {
        return None;
    }
    words.remove(0);
    Some(words)
}

/// Parse a `return` value's text looking for a `[cmd args…]`
/// command substitution shape. Returns `(cmd, args_text)` or
/// `None` if the text is not a *single* command substitution.
///
/// The single-substitution requirement matters: `return [a $x][b $y]` is a
/// legal *concatenation* of two substitutions whose text starts with `[` and
/// ends with `]`, but stripping the outer brackets and splitting would build
/// the syntactically invalid `tailcall a $x][b $y`. Lexing the value and
/// requiring exactly one top-level `Cmd` word rejects the concat, nested-close
/// (`[a]] [b`), and trailing-text shapes a naive strip would accept.
fn parse_return_subst(value: &str, config: tcl_lexer::LexerConfig) -> Option<(String, String)> {
    let v = value.trim();
    let sm = tcl_lexer::SourceMap::new(v);
    let toks = tcl_lexer::Lexer::with_config(v, config)
        .tokenise_all()
        .ok()?;
    let mut words = toks.iter().filter(|t| {
        !matches!(
            t.kind,
            tcl_lexer::TokenType::Sep | tcl_lexer::TokenType::Eol | tcl_lexer::TokenType::Eof
        )
    });
    let cmd_tok = words.next()?;
    // Exactly one word, a command substitution starting at the very front.
    if words.next().is_some()
        || cmd_tok.kind != tcl_lexer::TokenType::Cmd
        || cmd_tok.span.start() != 0
    {
        return None;
    }
    // `token_text` strips the leading `[`; the trailing `]` is outside the span
    // (inner-end convention) so the inner body is exactly the command text.
    let inner = tcl_syntax::backslash::trim_blanks(sm.token_text(*cmd_tok));
    if inner.is_empty() {
        return None;
    }
    // Split on the first whitespace run.
    if let Some(pos) = inner.find(char::is_whitespace) {
        let head = inner[..pos].to_owned();
        let rest = tcl_syntax::backslash::trim_blanks(&inner[pos..]).to_owned();
        return Some((head, rest));
    }
    Some((inner.to_owned(), String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_registry::CommandRegistry;

    use crate::interprocedural::InterproceduralAnalysis;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    fn run_pass(source: &str) -> Vec<Optimisation> {
        let reg = registry();
        let cu = CompilationUnit::build_for(source, &reg, false);
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        ctx.registry = Some(&reg);
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    fn run_pass_with_dialect(
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Vec<Optimisation> {
        let reg = registry();
        let cu = CompilationUnit::build_for(source, &reg, false);
        let mut ctx = PassContext::with_dialect(
            &cu.source,
            InterproceduralAnalysis::default(),
            Some(dialect),
        );
        ctx.registry = Some(&reg);
        run(&mut ctx, &cu);
        ctx.optimisations
    }

    /// `collect_tail_sites` and the
    /// mutually-recursive `non_tail_self_call_in_expression`/
    /// `non_tail_in_stmt` pair recurse once per nested `if`/`for`/`while`/
    /// `foreach`/`catch`/`try`/`switch` body, and carry their own depth
    /// cap. Transitively bounded to `MAX_LOWER_NEST_DEPTH`
    /// (256) by the lowering pass today, so this is defence-in-depth /
    /// consistency with every other full-tree walker in this crate, not a
    /// currently-reproducible crash. 1000 levels of source nesting is
    /// comfortably past that cap; the assertion is that `run_pass`
    /// returns at all, not what it returns. Spawns its own big-stack
    /// thread since the lexer/CST/segmenter stages upstream of the
    /// lowering cap still walk the full un-truncated source nesting before
    /// that cap trims it — same rationale as
    /// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
    #[test]
    fn deeply_nested_if_survives_tail_call_scan() {
        const DEPTH: usize = 1000;
        const STACK_SIZE: usize = 64 * 1024 * 1024;
        let mut src = "proc f {n} {\n".to_owned();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("f $n\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        src.push_str("}\n");
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let _ = run_pass(&src);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn parse_return_subst_accepts_single_and_rejects_concat() {
        // A single command substitution parses into (head, args).
        assert_eq!(
            parse_return_subst("[a $x]", tcl_lexer::LexerConfig::default()),
            Some(("a".to_owned(), "$x".to_owned()))
        );
        assert_eq!(
            parse_return_subst("[foo]", tcl_lexer::LexerConfig::default()),
            Some(("foo".to_owned(), String::new()))
        );
        // A concatenation of two substitutions is NOT a single subst — a naive
        // strip would yield the invalid `a $x][b $y`.
        assert_eq!(
            parse_return_subst("[a $x][b $y]", tcl_lexer::LexerConfig::default()),
            None
        );
        // Trailing text after the substitution is likewise rejected.
        assert_eq!(
            parse_return_subst("[a] tail", tcl_lexer::LexerConfig::default()),
            None
        );
        // Not a substitution at all.
        assert_eq!(
            parse_return_subst("plain", tcl_lexer::LexerConfig::default()),
            None
        );
        assert_eq!(
            parse_return_subst("[]", tcl_lexer::LexerConfig::default()),
            None
        );
    }

    #[test]
    fn self_name_variants_cover_short_absolute_bare() {
        let v = self_name_variants("::ns::foo");
        assert!(v.contains("::ns::foo"));
        assert!(v.contains("foo"));
        assert!(v.contains("ns::foo"));
    }

    #[test]
    fn tail_call_bare_variant_fires() {
        let opts =
            run_pass("proc ::f {n} {\n    if {$n <= 0} { return 1 }\n    f [expr {$n - 1}]\n}");
        assert!(
            opts.iter()
                .any(|o| o.code == DiagCode::O121 && o.replacement.contains("tailcall")),
            "expected O121, got {opts:?}",
        );
    }

    #[test]
    fn o121_suppressed_on_pre_8_6_dialects() {
        // `tailcall` is TIP 327 (Tcl 8.6+); pre-8.6 dialects must NOT
        // emit O121.  The body is a single-recursive self-call —
        // O121 would normally fire — but on tcl8.4 / tcl8.5 / f5-irules
        // / cadence-eda-tcl (8.4-based) the suggestion is incorrect
        // (the dialect can't run `tailcall`).
        let src = "proc ::f {n} {\n    if {$n <= 0} { return 1 }\n    f [expr {$n - 1}]\n}";
        for dialect in [
            "tcl8.4",
            "tcl8.5",
            "f5-irules",
            "f5-iapps",
            "cadence-eda-tcl",
        ] {
            let opts = run_pass_with_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                opts.iter().all(|o| o.code != DiagCode::O121),
                "O121 must not fire on {dialect}, got {opts:?}",
            );
        }
    }

    #[test]
    fn o121_fires_on_8_6_plus_dialects() {
        let src = "proc ::f {n} {\n    if {$n <= 0} { return 1 }\n    f [expr {$n - 1}]\n}";
        for dialect in [
            "tcl8.6",
            "tcl9.0",
            "synopsys-eda-tcl",
            "mentor-eda-tcl",
            "expect",
        ] {
            let opts = run_pass_with_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                opts.iter()
                    .any(|o| o.code == DiagCode::O121 && o.replacement.contains("tailcall")),
                "O121 expected on {dialect}, got {opts:?}",
            );
        }
    }

    #[test]
    fn o122_loop_conversion_still_fires_pre_8_6_for_single_param() {
        // O122 is dialect-agnostic for single-param bodies (it emits
        // a bare `set`, no `lassign`).  A pre-8.6 dialect should
        // still see the loop-conversion suggestion.
        let src = "proc ::f {n} {\n    if {$n <= 0} { return 1 }\n    f [expr {$n - 1}]\n}";
        let opts = run_pass_with_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O122),
            "O122 expected on tcl8.4 single-param body, got {opts:?}",
        );
    }

    #[test]
    fn o122_loop_conversion_suppressed_on_tcl8_4_multi_param() {
        // tcl8.4 doesn't have `lassign` (TIP 57, 8.5+); a multi-param
        // body's O122 rewrite would need `lassign` so it must be
        // suppressed on tcl8.4.
        let src = "proc ::f {a b} {\n    if {$a <= 0} { return 1 }\n    f [expr {$a - 1}] $b\n}";
        let opts = run_pass_with_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O122),
            "O122 must not fire on tcl8.4 multi-param body, got {opts:?}",
        );
    }

    #[test]
    fn o122_multi_param_rewrite_uses_list_not_braces() {
        // The multi-param reassignment must be
        // `lassign [list …] a b`, never the braced `lassign {…} a b`
        // form (which breaks `[expr {…}]` args with a hard tclsh error).
        let src = "proc ::f {a b} {\n    if {$a <= 0} { return $b }\n    f [expr {$a - 1}] [expr {$b + $a}]\n}";
        let opts = run_pass_with_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire on multi-param tail recursion");
        assert!(
            opt.replacement.contains("lassign [list "),
            "O122 must use `lassign [list …]`, got {:?}",
            opt.replacement,
        );
        assert!(
            !opt.replacement.contains("lassign {"),
            "O122 must not emit a braced `lassign {{…}}`, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn make_reassignment_multi_param_emits_list() {
        let r = make_reassignment(
            &["a".to_string(), "b".to_string()],
            &["[expr {$a - 1}]".to_string(), "$b".to_string()],
        );
        assert_eq!(r, "lassign [list [expr {$a - 1}] $b] a b");
    }

    #[test]
    fn non_tail_call_is_not_reported() {
        // The self-call is NOT the last statement — puts follows.
        let opts = run_pass("proc ::f {n} {\n    f $n\n    puts \"done\"\n}");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O121),
            "non-tail call should not fire, got {opts:?}",
        );
    }

    #[test]
    fn tail_call_inside_if_branch_fires() {
        let opts = run_pass(
            "proc ::fact {n} {\n\
                 if {$n <= 1} { return 1 } else { fact [expr {$n - 1}] }\n\
             }",
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O121),
            "expected O121 inside else branch, got {opts:?}",
        );
    }

    #[test]
    fn return_substitution_variant_fires() {
        let opts = run_pass(
            "proc ::fact {n} { if {$n <= 1} { return 1 } else { return [fact [expr {$n - 1}]] } }",
        );
        assert!(
            opts.iter()
                .any(|o| o.code == DiagCode::O121 && o.replacement.contains("tailcall")),
            "expected O121 for return [self …] variant, got {opts:?}",
        );
    }

    #[test]
    fn parse_return_subst_extracts_head_and_args() {
        assert_eq!(
            parse_return_subst("[f $n]", tcl_lexer::LexerConfig::default()),
            Some(("f".to_string(), "$n".to_string()))
        );
        assert_eq!(
            parse_return_subst("[g]", tcl_lexer::LexerConfig::default()),
            Some(("g".to_string(), String::new()))
        );
        assert!(parse_return_subst("$x", tcl_lexer::LexerConfig::default()).is_none());
        assert!(parse_return_subst("[]", tcl_lexer::LexerConfig::default()).is_none());
    }

    #[test]
    fn o122_loop_conversion_rewrite_when_all_self_calls_are_tail() {
        // Every self-call is in a tail position → emit a
        // real source rewrite (not hint-only).
        let opts =
            run_pass("proc ::fact {n} { if {$n <= 1} { return 1 } else { fact [expr {$n - 1}] } }");
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire");
        assert!(!opt.hint_only, "O122 is a real rewrite, not a hint");
        assert!(
            opt.replacement.contains("while {1}"),
            "expected while-loop replacement, got {:?}",
            opt.replacement,
        );
        assert!(
            opt.replacement.contains("set n") || opt.replacement.contains("lassign"),
            "expected parameter reassignment in loop body, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn o122_multi_param_uses_lassign() {
        // Two-param tail-recursive proc → lassign for simultaneous
        // reassignment.
        let opts = run_pass(
            "proc ::f {a b} { if {$a <= 0} { return $b } else { f [expr {$a - 1}] [expr {$b + 1}] } }",
        );
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire");
        assert!(
            opt.replacement.contains("lassign"),
            "expected lassign for multi-param reassignment, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn o122_fires_when_return_subst_args_are_bracketed_words() {
        // `return [fact [expr …] [expr …]]` passes two arguments, so the
        // one-argument-per-parameter gate holds and the whole proc becomes
        // a loop. Each bracketed word must survive the rewrite whole.
        let opts = run_pass(
            "proc fact {n acc} {\n    if {$n <= 1} { return $acc }\n    return [fact [expr {$n - 1}] [expr {$acc * $n}]]\n}",
        );
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire for bracketed return-substitution args");
        assert!(
            opt.replacement
                .contains("lassign [list [expr {$n - 1}] [expr {$acc * $n}]] n acc"),
            "expected both bracketed words kept whole, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn o122_fires_for_gcd_shape_with_one_bracketed_arg() {
        // Mixed plain / bracketed words — the design doc's GCD example.
        let opts = run_pass(
            "proc gcd {a b} {\n    if {$b == 0} {\n        return $a\n    } else {\n        return [gcd $b [expr {$a % $b}]]\n    }\n}",
        );
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire for the GCD shape");
        assert!(
            opt.replacement
                .contains("lassign [list $b [expr {$a % $b}]] a b"),
            "expected two words for `$b [expr …]`, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn split_call_arguments_keeps_each_word_whole() {
        let config = tcl_lexer::LexerConfig::default();
        let args = |text: &str| split_call_arguments(text, config);
        assert_eq!(
            args("f [expr {$n - 1}] [expr {$acc * $n}]"),
            Some(vec![
                "[expr {$n - 1}]".to_owned(),
                "[expr {$acc * $n}]".to_owned(),
            ]),
        );
        assert_eq!(
            args("f $b [expr {$a % $b}]"),
            Some(vec!["$b".to_owned(), "[expr {$a % $b}]".to_owned()]),
        );
        assert_eq!(
            args("f {a b} \"c d\" e"),
            Some(vec![
                "{a b}".to_owned(),
                "\"c d\"".to_owned(),
                "e".to_owned(),
            ]),
        );
        // A braced variable reference keeps its closing brace: `${n}` sliced
        // back to `${n` would make the reassignment unparseable.
        assert_eq!(
            args("f ${n} ${a b}"),
            Some(vec!["${n}".to_owned(), "${a b}".to_owned()]),
        );
        // `#` is a comment only at command position; after the command name
        // it is an ordinary word.
        assert_eq!(args("f #stop"), Some(vec!["#stop".to_owned()]));
        assert_eq!(args("f"), Some(Vec::new()));
        // A `{*}` expansion has no statically known arity.
        assert_eq!(args("f {*}$args $b"), None);
    }

    #[test]
    fn o122_suppressed_when_tail_call_expands_its_args() {
        // `{*}` makes the runtime word count unknown, so the loop
        // conversion must stand down and leave O121 in place.
        let opts = run_pass(
            "proc f {a b} {\n    if {$a == 0} { return $b }\n    return [f {*}[list [expr {$a - 1}] $b]]\n}",
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O122),
            "O122 must not fire on a `{{*}}`-expanded tail call, got {opts:?}",
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O121),
            "O121 should still fire, got {opts:?}",
        );
    }

    #[test]
    fn o122_suppressed_when_a_self_call_sits_in_a_control_condition() {
        // A condition is not a tail position: the loop body still
        // evaluates it, so the recursion inside it would survive the
        // conversion. Every one of these shapes must keep O122 out.
        for src in [
            "proc f {n} {\n    if {[f $n]} {\n        return [f [expr {$n - 1}]]\n    } else {\n        return $n\n    }\n}",
            "proc f {n} {\n    while {[f $n]} {\n        return [f [expr {$n - 1}]]\n    }\n    return $n\n}",
            "proc f {n} {\n    for {set i 0} {[f $n]} {incr i} {\n        return [f [expr {$n - 1}]]\n    }\n    return $n\n}",
            "proc f {n} {\n    switch [f [expr {$n - 1}]] {\n        0 { return 0 }\n        default { return [f [expr {$n - 2}]] }\n    }\n}",
        ] {
            let opts = run_pass(src);
            assert!(
                opts.iter().all(|o| o.code != DiagCode::O122),
                "O122 must not fire with a self-call in a control condition: {src}\ngot {opts:?}",
            );
        }
    }

    #[test]
    fn o122_keeps_braced_variable_arguments_parseable() {
        // `${n}` must reach the reassignment whole. Cut back to `${n` the
        // rewritten proc no longer parses.
        let opts = run_pass("proc f {n} {\n    if {$n <= 1} { return $n }\n    return [f ${n}]\n}");
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire");
        assert!(
            opt.replacement.contains("set n ${n}"),
            "braced variable lost its closer: {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn o122_fires_when_an_argument_starts_with_hash() {
        // `#stop` is a comment only at command position. Read as part of the
        // whole call it is an ordinary argument, so the arity gate holds.
        let opts = run_pass(
            "proc h {tag} {\n    if {$tag eq \"stop\"} { return $tag }\n    return [h #stop]\n}",
        );
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire for a `#`-leading argument");
        assert!(
            opt.replacement.contains("set tag #stop"),
            "expected the argument kept, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn o121_bare_call_keeps_its_arguments() {
        // The bare-call rewrite prefixes the call, so every argument
        // survives. An arity mismatch keeps O122 away and leaves O121 as
        // the applied rewrite.
        let opts =
            run_pass("proc h {a b} {\n    if {$a == 0} { return $b }\n    h [expr {$a - 1}]\n}");
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O121)
            .expect("O121 should fire for a bare self-call");
        assert_eq!(opt.replacement, "tailcall h [expr {$a - 1}]");
    }

    #[test]
    fn o121_bare_call_keeps_delimiters_and_expansion() {
        // Braces, quotes and `{*}` are part of the call as written and must
        // reach the rewrite unaltered.
        let opts = run_pass(
            "proc f {a b c} {\n    if {$a == 0} { return $b }\n    f {x y} \"q r\" {*}$rest\n}",
        );
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O121)
            .expect("O121 should fire");
        assert_eq!(opt.replacement, "tailcall f {x y} \"q r\" {*}$rest");
    }

    #[test]
    fn o122_bare_call_reassigns_words_as_written() {
        // `[list …]` receives the words as written, so a braced or quoted
        // argument stays one element. Rebuilding from the IR's delimiter-
        // stripped values would make `{x y} "q r" $c` five elements and
        // `lassign` would distribute them across the wrong parameters.
        let opts =
            run_pass("proc f {a b c} {\n    if {$a == 0} { return $b }\n    f {x y} \"q r\" $c\n}");
        let opt = opts
            .iter()
            .find(|o| o.code == DiagCode::O122)
            .expect("O122 should fire");
        assert!(
            opt.replacement
                .contains("lassign [list {x y} \"q r\" $c] a b c"),
            "expected three list elements, got {:?}",
            opt.replacement,
        );
    }

    #[test]
    fn bare_and_return_subst_tail_calls_reassign_alike() {
        // The two variants read the same call text, so they must produce the
        // same loop body for the same arguments.
        let body = "    if {$a == 0} { return $b }\n";
        let bare = run_pass(&format!(
            "proc f {{a b c}} {{\n{body}    f {{x y}} \"q r\" $c\n}}"
        ));
        let subst = run_pass(&format!(
            "proc f {{a b c}} {{\n{body}    return [f {{x y}} \"q r\" $c]\n}}"
        ));
        let reassignment = |opts: &[Optimisation]| {
            opts.iter()
                .find(|o| o.code == DiagCode::O122)
                .map(|o| {
                    o.replacement
                        .lines()
                        .find(|l| l.contains("lassign"))
                        .unwrap_or_default()
                        .trim()
                        .to_owned()
                })
                .expect("O122 should fire")
        };
        assert_eq!(reassignment(&bare), reassignment(&subst));
    }

    #[test]
    fn o122_skipped_when_arity_mismatch() {
        // Tail-call passes wrong number of args → fold refused.
        let opts = run_pass("proc ::f {a b} { if {$a <= 0} { return 0 } else { f 1 } }");
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O122),
            "arity mismatch should suppress O122, got {opts:?}",
        );
    }

    #[test]
    fn o123_accumulator_hint_when_self_call_embedded_in_expr() {
        // Classic accumulator pattern: `return [expr {$n * [fact
        // [expr {$n - 1}]]}]` — the recursive call is nested
        // inside an expression, not in the tail position.
        let opts = run_pass(
            "proc ::fact {n} { if {$n <= 1} { return 1 } else { return [expr {$n * [fact [expr {$n - 1}]]}] } }",
        );
        assert!(
            opts.iter().any(|o| o.code == DiagCode::O123 && o.hint_only),
            "expected O123 accumulator hint, got {opts:?}",
        );
    }

    #[test]
    fn o123_does_not_fire_on_tree_recursion() {
        // `fib` has TWO self-calls in the expression, so it is not a
        // simple accumulator pattern — O123 must not fire.
        let opts = run_pass(
            "proc ::fib {n} { if {$n < 2} { return $n } else { return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}] } }",
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O123),
            "tree recursion must not emit O123, got {opts:?}",
        );
    }

    #[test]
    fn o123_requires_associative_operator() {
        // A single embedded self-call with no `+`/`*` operator is not an
        // accumulator candidate (e.g. a wrapping `[expr {-[f $n]}]`).
        let opts = run_pass(
            "proc ::g {n} { if {$n <= 0} { return 0 } else { return [expr {-[g [expr {$n - 1}]]}] } }",
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O123),
            "non-associative wrapper must not emit O123, got {opts:?}",
        );
    }

    #[test]
    fn run_passes_dispatches_tail_call() {
        let cu = CompilationUnit::build_for(
            "proc ::f {n} { if {$n} { return 1 }; f 1 }",
            &registry(),
            false,
        );
        let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
        super::super::run_passes(&mut ctx, &cu, &[super::super::PassId::TailCall]);
        assert!(
            ctx.optimisations.iter().any(|o| o.code == DiagCode::O121),
            "expected O121 via run_passes, got {:?}",
            ctx.optimisations,
        );
    }
}
