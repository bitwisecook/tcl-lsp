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

//! Whole-callee uplevel-passthrough inlining.
//!
//! Detects procs whose entire body is a single
//! [`Statement::UpFrame`] with a *relative* `frame_shift == 1` (the
//! canonical "shift to caller's frame, evaluate body, restore frame" idiom)
//! and rewrites every callsite to splice the body inline.

use std::collections::HashMap;
use tcl_registry::facts::FactView;

use tcl_binding::command_binding::ir::{CommandTokens, Module, Procedure, Script, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_lowering::lowering::Lowerer;
use tcl_registry::FRAME_REACH_TRAITS;
use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};

/// Recognised passthrough proc shape used by the rewriter.
#[derive(Debug, Clone)]
pub enum PassthroughShape {
    /// Zero-param proc whose body is exactly one
    /// `Statement::UpFrame { frame_shift: 1, absolute: false, body, .. }`
    /// — splice `body` directly at every callsite.
    Static {
        /// Pre-lowered body to inline at every callsite.
        body: Script,
    },
    /// Single-param proc whose body is a runtime ``uplevel 1 $param``
    /// call. The rewriter handles this per callsite by parsing the
    /// callsite's brace-literal argument; this enum carries no body
    /// because the body lives at the callsite.
    ParamBody {
        /// Name of the single proc parameter — sanity-checked at
        /// rewrite time (the callsite's literal is what gets inlined,
        /// not the param name).
        param_name: String,
        /// Actual selector operands from the dispatcher before its body.
        selector: Vec<String>,
        /// Authored frame grammar, revalidated with every concrete body.
        frame: tcl_registry::FrameEffectSpec,
    },
}

/// Walk every procedure in *module* and classify it as a static
/// passthrough candidate, a param-body passthrough candidate, or
/// not a passthrough at all.
///
/// Returns each actual retained procedure ID and its passthrough shape.
#[must_use]
pub fn detect_passthrough_candidates(
    module: &Module,
    registry: FactView<'_>,
) -> HashMap<tcl_binding::command_binding::ir::ProcedureId, PassthroughShape> {
    let mut out = HashMap::new();
    for (id, proc) in &module.procedures {
        if let Some(shape) =
            classify_passthrough(proc, registry, module.source_entry().invocation_dialect)
        {
            out.insert(*id, shape);
        }
    }
    out
}

/// Convenience: only the static (zero-param) shape, used by tests.
#[must_use]
pub fn detect_static_passthrough(
    module: &Module,
    registry: FactView<'_>,
) -> HashMap<tcl_binding::command_binding::ir::ProcedureId, Script> {
    detect_passthrough_candidates(module, registry)
        .into_iter()
        .filter_map(|(k, v)| match v {
            PassthroughShape::Static { body } => Some((k, body)),
            PassthroughShape::ParamBody { .. } => None,
        })
        .collect()
}

/// Classify a single procedure as a passthrough candidate or
/// return `None`.
fn classify_passthrough(
    proc: &Procedure,
    registry: FactView<'_>,
    dialect: Option<tcl_native_model::InvocationDialect>,
) -> Option<PassthroughShape> {
    if let Some(body) = static_passthrough_body(proc, registry) {
        return Some(PassthroughShape::Static { body });
    }
    if let Some((param_name, selector, frame)) =
        param_body_passthrough_param(proc, registry, dialect)
    {
        return Some(PassthroughShape::ParamBody {
            param_name,
            selector,
            frame,
        });
    }
    None
}

/// Return the inner body if *proc* is a zero-param `uplevel 1`
/// passthrough — body is exactly one [`Statement::UpFrame`] with a
/// *relative* `frame_shift == 1` and no nested frame-reaching
/// commands. The absolute `uplevel #1` names a frame counted down
/// from the global one, so it is not the same-frame idiom and is
/// rejected alongside `#0`.
fn static_passthrough_body(proc: &Procedure, registry: FactView<'_>) -> Option<Script> {
    if !proc.params.is_empty() {
        return None;
    }
    if proc.body.statements.len() != 1 {
        return None;
    }
    match &proc.body.statements[0] {
        Statement::UpFrame {
            frame_shift,
            absolute,
            body,
            ..
        } if !*absolute && *frame_shift == 1 => {
            if body_has_frame_reach(body, registry) || body_has_completion_escape(body) {
                None
            } else {
                Some(body.clone())
            }
        }
        _ => None,
    }
}

/// Return the param name if *proc* matches
/// `proc NAME {P} { uplevel ?1? $P }` — the single-body-param
/// passthrough shape. Recognises both the bare `uplevel
/// $body` (implicit level 1) form lowered as a `Statement::Call` /
/// `Statement::Barrier` for the outer dispatcher (since the body
/// token is `$var`, the lowering can't relax it to
/// [`Statement::UpFrame`]).
///
/// The actual frame-reach check still runs on the *callsite's*
/// inlined body inside the rewriter — at detector time we only
/// confirm the dispatcher's surface shape.
fn param_body_passthrough_param(
    proc: &Procedure,
    registry: FactView<'_>,
    dialect: Option<tcl_native_model::InvocationDialect>,
) -> Option<(String, Vec<String>, tcl_registry::FrameEffectSpec)> {
    if proc.params.len() != 1 {
        return None;
    }
    let param = &proc.params[0];
    if proc.body.statements.len() != 1 {
        return None;
    }
    let stmt = &proc.body.statements[0];

    // Two surface shapes both lower to a runtime call: ``uplevel
    // $body`` becomes ``Statement::Call`` (or ``Barrier`` when the
    // default lowering treats it as opaque); the explicit
    // ``uplevel 1 $body`` form goes through the same dispatch.
    let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = stmt else {
        return None;
    };

    // The dispatcher must be a command whose registry frame-effect
    // grammar runs a script in the frame the level word selects, and
    // the level word must resolve to the immediate caller. Reading the
    // grammar rather than the spelling covers every spelling of the
    // command (``::uplevel``) and every spelling of the level word
    // (``1``, ``+1``, ``0x1``, omitted) without enumerating either.
    let tokens = stmt.tokens()?;
    let target = tokens.source_binding()?.proved_execution_target()?;
    if !target.registry_backed {
        return None;
    }
    let spec = registry.get(&target.command)?;
    let frame_effect = spec.frame_effect?;
    if frame_effect.layout != FrameArgLayout::ScriptInSelectedFrame {
        return None;
    }
    let source_words = tokens.words();
    let mut words: Vec<_> = target
        .prepended
        .iter()
        .map(tcl_binding::registry_invocation::EffectiveInvocationWord::as_registry_word)
        .collect();
    words.extend(
        source_words
            .iter()
            .skip(1)
            .map(tcl_binding::registry_invocation::invocation_word),
    );
    let mut arguments =
        tcl_registry::InvocationArguments::Structured(&words).with_profile(registry.profile());
    if let Some(dialect) = dialect {
        arguments = arguments.with_dialect(dialect);
    }
    let tcl_registry::frame_effect::FrameArgumentResolution::Valid {
        level,
        level_word_len,
    } = frame_effect.successful_layout(arguments).layout
    else {
        return None;
    };
    // A dispatcher body must originate from its actual parameter source word;
    // a literal body inserted by an alias is a different procedure shape.
    if words.len() != level_word_len + 1 {
        return None;
    }
    let source_body_index = level_word_len.checked_sub(target.prepended.len())?;
    let body_arg = args.get(source_body_index)?;
    // Only the immediate caller's frame is the passthrough idiom;
    // a deeper shift, an absolute frame, or a runtime-computed level
    // can't be inlined the same way.
    if level != FrameLevel::Relative(1) {
        return None;
    }
    let word = source_words.get(source_body_index.checked_add(1)?)?;
    if word.legacy_text() != *body_arg {
        return None;
    }
    let config = tokens
        .source_binding()?
        .original_lexer_config_for_tokens(tokens)?;
    let (spelling, source) = word.sole_variable_substitution()?;
    if source.provenance != tcl_source::words::Provenance::Source
        || tcl_syntax::naming::whole_scalar_variable_reference_name(spelling, config)?
            != param.as_str()
    {
        return None;
    }
    let selector = words[..level_word_len]
        .iter()
        .map(|word| word.literal().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    Some((param.clone(), selector, frame_effect))
}

/// True if *script* contains a command that reaches a stack frame other
/// than the one it is written in, and would therefore change meaning
/// once the script is spliced into the caller.
///
/// After inlining the body runs in the caller's frame; if the body
/// itself does `uplevel 1 {...}`, that now references the caller's
/// *caller* — a frame the original author may not have anticipated.
/// Reject conservatively.
///
/// Which commands those are comes from the registry — a spec's
/// [`frame_effect`](tcl_registry::CommandSpec::frame_effect) grammar or any
/// of [`FRAME_REACH_TRAITS`], composed over the resolved subcommand — so
/// `argparse`, `tailcall`, `eval`, and `info level` are covered alongside
/// `uplevel` / `upvar` without this pass naming a command.
#[must_use]
pub fn body_has_frame_reach(script: &Script, registry: FactView<'_>) -> bool {
    script
        .statements
        .iter()
        .any(|stmt| statement_has_frame_reach(stmt, registry))
}

fn statement_has_frame_reach(stmt: &Statement, registry: FactView<'_>) -> bool {
    let reaches = |script: &Script| body_has_frame_reach(script, registry);
    match stmt {
        Statement::UpFrame { .. } => true,
        Statement::Barrier { .. } | Statement::Call { .. } => {
            invocation_reaches_frame(stmt, registry)
        }
        Statement::If {
            clauses, else_body, ..
        } => clauses.iter().any(|c| reaches(&c.body)) || else_body.as_ref().is_some_and(reaches),
        Statement::For {
            init, next, body, ..
        } => reaches(init) || reaches(next) || reaches(body),
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. }
        | Statement::Block { body, .. } => reaches(body),
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            reaches(body)
                || handlers.iter().any(|h| reaches(&h.body))
                || finally_body.as_ref().is_some_and(reaches)
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            arms.iter().any(|a| a.body.as_ref().is_some_and(reaches))
                || default_body.as_ref().is_some_and(reaches)
        }
        _ => false,
    }
}

/// The registry's answer for one `Call` / `Barrier`: does this invocation
/// reach a frame other than the one it is written in?
///
/// The retained source proof selects the actual registry implementation and
/// composes frozen alias argv before asking its structured trait descriptor.
/// Traits such as `info level` and `info frame` belong to the selected
/// subcommand. Missing implementation, frame, or argument evidence declines
/// inlining; written command spelling does not supply execution proof.
fn invocation_reaches_frame(stmt: &Statement, registry: FactView<'_>) -> bool {
    let Some(tokens) = stmt.tokens() else {
        return true;
    };
    let Some(target) = tokens
        .source_binding()
        .and_then(tcl_binding::command_binding::SourceInvocationBinding::proved_target)
    else {
        return true;
    };
    if !target.registry_backed {
        return true;
    }
    let Some(spec) = registry.get(&target.command) else {
        return true;
    };
    if spec.frame_effect.is_some() {
        return true;
    }
    let source_words = tokens.words();
    let mut arguments: Vec<_> = target
        .prepended
        .iter()
        .map(tcl_binding::registry_invocation::EffectiveInvocationWord::as_registry_word)
        .collect();
    arguments.extend(
        source_words
            .iter()
            .skip(1)
            .map(tcl_binding::registry_invocation::invocation_word),
    );
    let invocation = tcl_registry::InvocationWords::structured(
        tcl_registry::InvocationWord::Literal(&target.command),
        &arguments,
    )
    .with_profile(registry.profile());
    registry
        .resolve_structured_invocation(invocation, registry.own_surface_query())
        .resolved()
        .is_none_or(|resolved| resolved.facts().traits.intersects(FRAME_REACH_TRAITS))
}

/// True if *script* can complete with a `return` / `break` / `continue`
/// that escapes the script's own top level.
///
/// The passthrough proc we are about to erase is
/// `proc P {…} { uplevel 1 $body }`: `uplevel` is transparent to every
/// completion code, so the body's code flows to *P*'s proc boundary,
/// which (a) decrements a `return`'s level — absorbing `return 5` so the
/// caller carries on — and (b) turns a raw `break`/`continue` into an
/// `invoked "…" outside of a loop` error. Splicing the body directly
/// into the caller removes that boundary: a spliced `return` now returns
/// the *caller's* proc, and a spliced `break`/`continue` now drives the
/// caller's enclosing loop instead of erroring. Both change observable
/// behaviour, so decline the inline when the body can escape this way.
///
/// `in_loop` tracks whether a loop *within the body* would absorb a bare
/// `break`/`continue`; `catch` absorbs every non-`OK` code, so its body
/// can never contribute an escape.
#[must_use]
pub fn body_has_completion_escape(script: &Script) -> bool {
    script
        .statements
        .iter()
        .any(|s| statement_has_completion_escape(s, false))
}

fn statement_has_completion_escape(stmt: &Statement, in_loop: bool) -> bool {
    match stmt {
        // `return` propagates to the proc boundary regardless of any
        // enclosing loop, so it always escapes the body.
        Statement::Return { .. } => true,
        // A bare `break`/`continue` escapes unless a loop *inside the
        // body* absorbs it.
        Statement::Call { command, .. } | Statement::Barrier { command, .. }
            if matches!(command.as_str(), "break" | "continue") =>
        {
            !in_loop
        }
        // Loop bodies absorb `break`/`continue`; their init/next scripts
        // (for `for`) run in the enclosing context and do not.
        Statement::For {
            init, next, body, ..
        } => statement_scripts_escape(&[init, next], in_loop) || body_iter_escape(body, true),
        Statement::While { body, .. } | Statement::Foreach { body, .. } => {
            body_iter_escape(body, true)
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            clauses.iter().any(|c| body_iter_escape(&c.body, in_loop))
                || else_body
                    .as_ref()
                    .is_some_and(|b| body_iter_escape(b, in_loop))
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            arms.iter().any(|a| {
                a.body
                    .as_ref()
                    .is_some_and(|b| body_iter_escape(b, in_loop))
            }) || default_body
                .as_ref()
                .is_some_and(|b| body_iter_escape(b, in_loop))
        }
        Statement::Block { body, .. } | Statement::UpFrame { body, .. } => {
            body_iter_escape(body, in_loop)
        }
        // `try` may re-raise a `return`/`break`/`continue` from its body,
        // handlers, or finally clause; conservatively treat any as an escape.
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            body_iter_escape(body, in_loop)
                || handlers.iter().any(|h| body_iter_escape(&h.body, in_loop))
                || finally_body
                    .as_ref()
                    .is_some_and(|b| body_iter_escape(b, in_loop))
        }
        // Everything else — including `catch`, which intercepts every non-`OK`
        // completion code and turns it into a value so nothing inside it can
        // escape — contributes no escape. `catch` is deliberately NOT recursed
        // into for that reason.
        _ => false,
    }
}

fn body_iter_escape(script: &Script, in_loop: bool) -> bool {
    script
        .statements
        .iter()
        .any(|s| statement_has_completion_escape(s, in_loop))
}

fn statement_scripts_escape(scripts: &[&Script], in_loop: bool) -> bool {
    scripts.iter().any(|s| body_iter_escape(s, in_loop))
}

/// Rewrite every passthrough callsite in *module* to splice the
/// callee's body inline. Mutates the module in place.
///
/// Detects passthrough candidates via
/// [`detect_passthrough_candidates`] and walks every script
/// (top-level + each procedure body) replacing matching
/// [`Statement::Call`] / [`Statement::Barrier`] nodes with
/// [`Statement::Block`] (static shape) or with the inlined
/// callsite-body literal (param-body shape).
///
/// Safe to call multiple times — already-inlined callsites no
/// longer match the pattern.
pub fn inline_uplevel_passthrough(module: &mut Module, registry: FactView<'_>) {
    let source_image = module.source.clone();
    let Ok(source) = source_image.try_text() else {
        return;
    };
    let candidates = detect_passthrough_candidates(module, registry);
    if candidates.is_empty() {
        return;
    }
    let catalogue = module.clone();
    let config = module.lexer_config;
    // naming.source.retained-positioned-command-realm
    // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
    // Keep the actual producer alive independently of the Module mutations.
    // Refusal stops the rewrite before any statement is moved or changed.
    let Some(retained) = module
        .facts
        .retained_source_bindings
        .as_ref()
        .map(std::sync::Arc::clone)
    else {
        return;
    };
    let Some(bindings) = retained.positioned_for_module(module, registry) else {
        return;
    };
    let context = InlineContext {
        candidates: &candidates,
        catalogue: &catalogue,
        registry,
        bindings,
        config,
        entry: &module.facts.source_entry,
        source,
    };
    let mut top = std::mem::take(&mut module.top_level);
    rewrite_script_in_place(&mut top, "::", &context);
    module.top_level = top;
    let proc_qnames: Vec<tcl_binding::command_binding::ir::ProcedureId> =
        module.procedures.keys().copied().collect();
    for qname in proc_qnames {
        if let Some(proc) = module.procedures.get_mut(&qname) {
            let Some(caller_ns) = proc
                .body
                .namespace_context
                .as_deref()
                .and_then(tcl_names::namespace::SourceNamespaceKey::advisory_key)
            else {
                continue;
            };
            let mut body = std::mem::take(&mut proc.body);
            rewrite_script_in_place(&mut body, &caller_ns, &context);
            proc.body = body;
        }
    }
}

struct InlineContext<'a> {
    candidates: &'a HashMap<tcl_binding::command_binding::ir::ProcedureId, PassthroughShape>,
    catalogue: &'a Module,
    registry: FactView<'a>,
    bindings: &'a tcl_binding::command_binding::SourceCommandBindings,
    config: tcl_lexer::LexerConfig,
    entry: &'a tcl_binding::command_binding::SourceAnalysisEntry,
    source: &'a str,
}

fn rewrite_script_in_place(script: &mut Script, namespace: &str, context: &InlineContext<'_>) {
    for stmt in &mut script.statements {
        rewrite_statement_in_place(stmt, namespace, context);
    }
}

fn rewrite_statement_in_place(stmt: &mut Statement, namespace: &str, context: &InlineContext<'_>) {
    walk_nested_scripts(
        stmt,
        |body, ns| rewrite_script_in_place(body, ns, context),
        namespace,
    );
    if let Some(replacement) = try_inline_callsite(stmt, namespace, context) {
        *stmt = replacement;
    }
}

fn try_inline_callsite(
    stmt: &Statement,
    namespace: &str,
    context: &InlineContext<'_>,
) -> Option<Statement> {
    let InlineContext {
        candidates,
        catalogue,
        registry,
        bindings,
        config,
        entry,
        source,
    } = context;
    let config = *config;
    let (_command, args, span, tokens) = match stmt {
        Statement::Call {
            command,
            args,
            span,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            args,
            span,
            tokens,
            ..
        } if !command.is_empty() => (command.as_str(), args.as_slice(), *span, tokens),
        _ => return None,
    };

    let target = tokens
        .as_ref()?
        .source_binding()?
        .proved_execution_target()?;
    if target.kind != tcl_names::command::BindingKind::Proc {
        return None;
    }
    let (id, procedure) = catalogue.source_procedure_for_target(target)?;
    let shape = candidates.get(&id)?;
    let declaration = procedure.span.start();
    if !target.matches_authored_implementation(source, declaration) {
        return None;
    }
    // Retain effective argv: an alias prefix counts towards procedure arity.
    if !target.prepended.is_empty() {
        return None;
    }

    match shape {
        PassthroughShape::Static { body } => {
            if !args.is_empty() {
                return None;
            }
            Some(Statement::Block {
                span,
                body: body.clone(),
                namespace: namespace.to_string(),
                tokens: tokens.clone(),
                error_context: None,
            })
        }
        PassthroughShape::ParamBody {
            selector, frame, ..
        } => {
            // ParamBody: the dispatcher proc is `proc D {body}
            // { uplevel ?1? $body }`. Rewrite a callsite when:
            //   * exactly one argument,
            //   * that argument is a single brace-string token
            //     (`TokenType::Str`) — i.e. the source wrote
            //     ``D {literal-body}``,
            //   * no `{*}`-expansion on any word,
            //   * the materialised body lowers cleanly and
            //     contains no nested frame-reaching commands.
            let tk = tokens.as_ref()?;
            let (literal, base) = literal_body_argument(args, tk)?;
            if !concrete_body_selects_caller(*frame, selector, literal, entry.invocation_dialect) {
                return None;
            }
            let call_proof = tk.source_binding()?;
            let selected = bindings.analyse_script_at_site(
                literal,
                base,
                span.start(),
                &call_proof.variable_frame,
                config,
                *registry,
            )?;
            let mut lowerer = Lowerer::with_config(*registry, config);
            lowerer.set_source_analysis_options(entry.options());
            let inlined =
                lowerer.lower_into_script_with_bindings(literal, base, namespace, selected);
            if body_has_frame_reach(&inlined, *registry) || body_has_completion_escape(&inlined) {
                return None;
            }
            Some(Statement::Block {
                span,
                body: inlined,
                namespace: namespace.to_string(),
                tokens: tokens.clone(),
                error_context: None,
            })
        }
    }
}

fn literal_body_argument<'a>(args: &'a [String], tokens: &CommandTokens) -> Option<(&'a str, u32)> {
    let [literal] = args else {
        return None;
    };
    if tokens.argv_kinds.get(1) != Some(&tcl_lexer::TokenType::Str)
        || tokens
            .expand_word
            .iter()
            .flatten()
            .any(|&expanded| expanded)
    {
        return None;
    }
    Some((literal, tokens.argv.get(1)?.start().checked_add(1)?))
}

fn concrete_body_selects_caller(
    frame: tcl_registry::FrameEffectSpec,
    selector: &[String],
    literal: &str,
    dialect: Option<tcl_native_model::InvocationDialect>,
) -> bool {
    let mut concrete: Vec<_> = selector
        .iter()
        .map(|word| tcl_registry::InvocationWord::Literal(word))
        .collect();
    concrete.push(tcl_registry::InvocationWord::Literal(literal));
    let mut arguments = tcl_registry::InvocationArguments::structured(&concrete);
    if let Some(dialect) = dialect {
        arguments = arguments.with_dialect(dialect);
    }
    matches!(frame.resolve_arguments(arguments),
        tcl_registry::frame_effect::FrameArgumentResolution::Valid {
            level: FrameLevel::Relative(1), level_word_len,
        } if level_word_len == selector.len())
}

/// Visit every nested [`Script`] field of *stmt* with *visitor*
/// (mutable). Used by the rewriter to recurse into structured
/// statements without enumerating every variant's fields at the
/// call site.
fn walk_nested_scripts<F>(stmt: &mut Statement, mut visitor: F, namespace: &str)
where
    F: FnMut(&mut Script, &str),
{
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses.iter_mut() {
                visitor(&mut c.body, namespace);
            }
            if let Some(b) = else_body.as_mut() {
                visitor(b, namespace);
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            visitor(init, namespace);
            visitor(next, namespace);
            visitor(body, namespace);
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. }
        | Statement::UpFrame { body, .. } => {
            visitor(body, namespace);
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            visitor(body, namespace);
            for h in handlers.iter_mut() {
                visitor(&mut h.body, namespace);
            }
            if let Some(f) = finally_body.as_mut() {
                visitor(f, namespace);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms.iter_mut() {
                if let Some(b) = a.body.as_mut() {
                    visitor(b, namespace);
                }
            }
            if let Some(d) = default_body.as_mut() {
                visitor(d, namespace);
            }
        }
        Statement::Block {
            body,
            namespace: ns,
            ..
        } => {
            // Block carries its own namespace; recurse with that.
            let inner_ns = ns.clone();
            visitor(body, &inner_ns);
        }
        _ => {}
    }
}

#[cfg(test)]
mod reported_namespace_tests {
    use tcl_syntax::naming::{ReportedQNameNamespacePurpose, reported_qname_namespace};

    #[test]
    fn uplevel_caller_reporting_namespace_roots_relative_prefixes() {
        // Implementation contract: naming.analysis.reported-qname-namespace-prefix
        // docs/design/analysis/name-resolution-proofs/reported-qname-namespace-prefix.md
        // Shared analytical name contract:
        // docs/design/contracts/shared-utility-contracts-rust.md (names / namespaces).
        // Actual consumer purpose selection; reporting text grants no lookup identity.
        for (qname, expected) in [
            ("n::p", "::n"),
            (":::p", ":::"),
            ("::n::", "::n"),
            ("é::λ", "::é"),
        ] {
            assert_eq!(
                reported_qname_namespace(qname, ReportedQNameNamespacePurpose::RootRelativePrefix),
                expected
            );
        }
    }
}
