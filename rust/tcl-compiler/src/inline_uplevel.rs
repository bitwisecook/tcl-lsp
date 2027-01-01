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

use crate::ir::{Module, Procedure, Script, Statement};
use crate::lowering::Lowerer;
use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{CommandRegistry, FRAME_REACH_TRAITS, Traits};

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
    },
}

/// Walk every procedure in *module* and classify it as a static
/// passthrough candidate, a param-body passthrough candidate, or
/// not a passthrough at all.
///
/// Returns `{qualified_name -> shape}` for every passthrough proc.
#[must_use]
pub fn detect_passthrough_candidates(
    module: &Module,
    registry: &CommandRegistry,
) -> HashMap<String, PassthroughShape> {
    let mut out = HashMap::new();
    for (qname, proc) in &module.procedures {
        if let Some(shape) = classify_passthrough(proc, registry) {
            out.insert(qname.clone(), shape);
        }
    }
    out
}

/// The commands of `module` whose text stands for a statement in every caller
/// of its procedure: what holds in one caller may not hold in another, so no
/// rewrite may change them.
#[must_use]
pub fn shared_body_spans(module: &Module, registry: &CommandRegistry) -> Vec<tcl_lexer::Span> {
    module
        .procedures
        .values()
        .filter(|procedure| static_passthrough_body(procedure, registry).is_some())
        .filter_map(|procedure| procedure.body.statements.first().map(Statement::span))
        .collect()
}

/// Convenience: only the static (zero-param) shape, used by tests.
#[must_use]
pub fn detect_static_passthrough(
    module: &Module,
    registry: &CommandRegistry,
) -> HashMap<String, Script> {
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
fn classify_passthrough(proc: &Procedure, registry: &CommandRegistry) -> Option<PassthroughShape> {
    if let Some(body) = static_passthrough_body(proc, registry) {
        return Some(PassthroughShape::Static { body });
    }
    if let Some(param) = param_body_passthrough_param(proc, registry) {
        return Some(PassthroughShape::ParamBody { param_name: param });
    }
    None
}

/// Return the inner body if *proc* is a zero-param `uplevel 1`
/// passthrough — body is exactly one [`Statement::UpFrame`] with a
/// *relative* `frame_shift == 1` and no nested frame-reaching
/// commands. The absolute `uplevel #1` names a frame counted down
/// from the global one, so it is not the same-frame idiom and is
/// rejected alongside `#0`.
fn static_passthrough_body(proc: &Procedure, registry: &CommandRegistry) -> Option<Script> {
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
            // A copy would share the positions of a carried script in it.
            if crate::carried::contains_carried(body)
                || body_has_frame_reach(body, registry)
                || body_has_completion_escape(body, registry)
            {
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
pub(crate) fn param_body_passthrough_param(
    proc: &Procedure,
    registry: &CommandRegistry,
) -> Option<String> {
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
    let spec = registry.get(stmt.canonical_command_or_source())?;
    let frame_effect = spec.frame_effect?;
    if frame_effect.layout != FrameArgLayout::ScriptInSelectedFrame {
        return None;
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (level, rest) = frame_effect.resolve_for_version(&words, registry.runtime_version());
    // Only the immediate caller's frame is the passthrough idiom;
    // a deeper shift, an absolute frame, or a runtime-computed level
    // can't be inlined the same way.
    if level != FrameLevel::Relative(1) {
        return None;
    }
    // The script is the whole argument tail, which `uplevel`
    // concatenates — only a single body word is the passthrough shape.
    let [body_arg] = rest else {
        return None;
    };

    // Body word must be one whole ``$param`` / ``${param}`` reference to
    // the sole proc parameter.
    let reference = tcl_lexer::whole_var_ref(
        body_arg,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
    .filter(|extent| extent.index.is_none())?;
    if reference.name_in(body_arg) != param {
        return None;
    }
    Some(param.clone())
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
pub fn body_has_frame_reach(script: &Script, registry: &CommandRegistry) -> bool {
    script
        .statements
        .iter()
        .any(|stmt| statement_has_frame_reach(stmt, registry))
}

fn statement_has_frame_reach(stmt: &Statement, registry: &CommandRegistry) -> bool {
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
/// Keyed off [`Statement::canonical_command_or_source`], so a resolved
/// `::uplevel` and a surface `uplevel` are the same command here.  Traits
/// are composed over the resolved subcommand
/// ([`CommandRegistry::invocation_traits`]) because `info level` /
/// `info frame` carry [`tcl_registry::Traits::CURRENT_FRAME_INTROSPECTION`]
/// on the subcommand rather than on `info` itself.
///
/// The `None` read is deliberate under invariant I4: this is
/// a **widening** query — a frame-reaching answer *declines* the inline,
/// so over-approximating across environments is the conservative
/// direction, never a specialisation on an unproved binding.
fn invocation_reaches_frame(stmt: &Statement, registry: &CommandRegistry) -> bool {
    let (Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. }) = stmt
    else {
        return false;
    };
    // A computed command may be any of them.
    if tokens
        .as_ref()
        .and_then(|tokens| tokens.argv_kinds.first())
        .is_some_and(|kind| matches!(kind, tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd))
    {
        return true;
    }
    let command = stmt.canonical_command_or_source();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    command_reaches_frame(command, &words, registry)
}

/// Whether running `command` with `words` reaches a frame other than the one
/// it is written in, or asks that frame about itself.
#[must_use]
pub fn command_reaches_frame(command: &str, words: &[&str], registry: &CommandRegistry) -> bool {
    if command.is_empty() {
        return false;
    }
    if registry
        .get(command)
        .is_some_and(|spec| spec.frame_effect.is_some())
    {
        return true;
    }
    possible_traits(command, words, registry).intersects(FRAME_REACH_TRAITS)
}

/// The traits of a call, with those of every subcommand its first word may
/// abbreviate (`info lev`) or, where it is computed, name.
#[must_use]
pub fn possible_traits(
    command: &str,
    words: &[&str],
    registry: &CommandRegistry,
) -> tcl_registry::Traits {
    let traits = registry.invocation_traits(command, words, None);
    let (Some(spec), Some(first)) = (registry.get(command), words.first()) else {
        return traits;
    };
    if spec.subcommand(first).is_some() {
        return traits;
    }
    let computed = first.contains(['$', '[']);
    spec.subcommands
        .iter()
        .filter(|sub| computed || (!first.is_empty() && sub.name.starts_with(first)))
        .fold(traits, |traits, sub| traits | sub.traits)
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
pub fn body_has_completion_escape(script: &Script, registry: &CommandRegistry) -> bool {
    let mut escapes = body_iter_escape(
        script,
        Escape {
            returns: true,
            in_loop: false,
        },
    );
    crate::ir::for_each_statement(script, &mut |stmt| {
        escapes = escapes || substitution_escapes(stmt, registry);
    });
    escapes
}

/// Whether a substitution of `stmt` runs a `return`, `break` or `continue`.
fn substitution_escapes(stmt: &Statement, registry: &CommandRegistry) -> bool {
    crate::ir_helpers::evaluated_command_substitutions(stmt, registry)
        .all_commands()
        .filter_map(|words| registry.get(words.first()?.literal()?))
        .any(|spec| {
            spec.lowering_hook == Some(LoweringHookId::Return)
                || spec
                    .traits
                    .intersects(Traits::BREAKS_LOOP | Traits::CONTINUES_LOOP)
        })
}

/// True if a `break` or `continue` leaves *script* itself. A procedure turns
/// one into an error; the loop written around its body would obey it.
#[must_use]
pub fn body_has_loop_escape(script: &Script) -> bool {
    body_iter_escape(
        script,
        Escape {
            returns: false,
            in_loop: false,
        },
    )
}

/// Which completions count as leaving a script, at one point of its walk.
#[derive(Clone, Copy)]
struct Escape {
    returns: bool,
    /// A loop of the script's own takes a `break` or `continue` here.
    in_loop: bool,
}

impl Escape {
    const fn within_loop(self) -> Self {
        Self {
            in_loop: true,
            ..self
        }
    }
}

fn statement_has_completion_escape(stmt: &Statement, escape: Escape) -> bool {
    match stmt {
        // `return` propagates to the proc boundary regardless of any
        // enclosing loop, so it always escapes the body.
        Statement::Return { .. } => escape.returns,
        Statement::Barrier { .. } if stmt.is_return_barrier() => escape.returns,
        // A bare `break`/`continue` escapes unless a loop *inside the
        // body* absorbs it.
        Statement::Call { .. } | Statement::Barrier { .. }
            if matches!(
                stmt.canonical_command_or_source().trim_start_matches("::"),
                "break" | "continue"
            ) =>
        {
            !escape.in_loop
        }
        // Loop bodies absorb `break`/`continue`; their init/next scripts
        // (for `for`) run in the enclosing context and do not.
        Statement::For {
            init, next, body, ..
        } => {
            statement_scripts_escape(&[init, next], escape)
                || body_iter_escape(body, escape.within_loop())
        }
        Statement::While { body, .. } | Statement::Foreach { body, .. } => {
            body_iter_escape(body, escape.within_loop())
        }
        Statement::If {
            clauses, else_body, ..
        } => {
            clauses.iter().any(|c| body_iter_escape(&c.body, escape))
                || else_body
                    .as_ref()
                    .is_some_and(|b| body_iter_escape(b, escape))
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            arms.iter()
                .any(|a| a.body.as_ref().is_some_and(|b| body_iter_escape(b, escape)))
                || default_body
                    .as_ref()
                    .is_some_and(|b| body_iter_escape(b, escape))
        }
        Statement::Block { body, .. } | Statement::UpFrame { body, .. } => {
            body_iter_escape(body, escape)
        }
        // `try` may re-raise a `return`/`break`/`continue` from its body,
        // handlers, or finally clause; conservatively treat any as an escape.
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            body_iter_escape(body, escape)
                || handlers.iter().any(|h| body_iter_escape(&h.body, escape))
                || finally_body
                    .as_ref()
                    .is_some_and(|b| body_iter_escape(b, escape))
        }
        // Everything else — including `catch`, which intercepts every non-`OK`
        // completion code and turns it into a value so nothing inside it can
        // escape — contributes no escape. `catch` is deliberately NOT recursed
        // into for that reason.
        _ => false,
    }
}

fn body_iter_escape(script: &Script, escape: Escape) -> bool {
    script
        .statements
        .iter()
        .any(|s| statement_has_completion_escape(s, escape))
}

fn statement_scripts_escape(scripts: &[&Script], escape: Escape) -> bool {
    scripts.iter().any(|s| body_iter_escape(s, escape))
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
pub fn inline_uplevel_passthrough(module: &mut Module, registry: &CommandRegistry) {
    let candidates = detect_passthrough_candidates(module, registry);
    if candidates.is_empty() {
        return;
    }
    let inlining = Inlining {
        candidates,
        returning: ProcedureReturns::of(module, registry),
        registry,
    };
    let mut next = crate::carried::next_free(module);
    let mut top = std::mem::take(&mut module.top_level);
    rewrite_script_in_place(&mut top, &inlining, "::", &mut next);
    module.top_level = top;
    let proc_qnames: Vec<String> = module.procedures.keys().cloned().collect();
    for qname in proc_qnames {
        let caller_ns = namespace_of(&qname);
        if let Some(proc) = module.procedures.get_mut(&qname) {
            let mut body = std::mem::take(&mut proc.body);
            rewrite_script_in_place(&mut body, &inlining, &caller_ns, &mut next);
            proc.body = body;
        }
    }
}

/// What a rewrite of the module's callsites reads.
struct Inlining<'a> {
    candidates: HashMap<String, PassthroughShape>,
    returning: ProcedureReturns,
    registry: &'a CommandRegistry,
}

/// The module's procedures, each with whether a call to it only ever returns
/// a value or raises: a `return -code return` in one ends the script that
/// calls it, which a spliced body would carry on to its caller.
struct ProcedureReturns(HashMap<String, bool>);

impl ProcedureReturns {
    fn of(module: &Module, registry: &CommandRegistry) -> Self {
        let completes = |procedure: &Procedure| {
            let mut completes = true;
            crate::ir::for_each_statement(&procedure.body, &mut |stmt| {
                completes = completes
                    && !stmt.is_return_barrier()
                    && command_heads(stmt, registry).iter().all(|head| {
                        head.as_deref()
                            .and_then(|head| registry.get(head))
                            .is_none_or(|spec| {
                                spec.lowering_hook != Some(LoweringHookId::Return)
                                    && !spec.traits.contains(Traits::REPLACES_FRAME)
                            })
                    });
            });
            completes
        };
        Self(
            module
                .procedures
                .iter()
                .map(|(name, procedure)| {
                    let redefined = module.redefined_procedures.contains(name);
                    (name.clone(), !redefined && completes(procedure))
                })
                .collect(),
        )
    }

    /// Whether every command `body` runs is a registry command under its own
    /// name, or a procedure of the module that returns no other way.
    fn all_complete(&self, body: &Script, namespace: &str, registry: &CommandRegistry) -> bool {
        let mut complete = true;
        crate::ir::for_each_statement(body, &mut |stmt| {
            complete = complete
                && command_heads(stmt, registry).iter().all(|head| {
                    let Some(head) = head else {
                        return false;
                    };
                    let found =
                        crate::naming::resolve_command_with::<&str, _>(namespace, &[], head, |q| {
                            self.0.contains_key(q)
                        });
                    found.map_or_else(|| registry.get(head).is_some(), |name| self.0[&name])
                });
        });
        complete
    }
}

/// The heads of the commands `stmt` calls and its words and scripts run,
/// `None` for one computed at run time.
fn command_heads(stmt: &Statement, registry: &CommandRegistry) -> Vec<Option<String>> {
    let words = crate::ir_helpers::statement_command_words(stmt);
    let scripts = words
        .as_ref()
        .map(|words| crate::ir_helpers::commands_of_scripts(words, registry, None));
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    words
        .iter()
        .chain(
            scripts
                .iter()
                .flat_map(crate::ir_helpers::EvaluatedCommandSubstitutions::all_commands),
        )
        .chain(embedded.all_commands())
        .map(|words| Some(words.first()?.literal()?.to_owned()))
        .collect()
}

fn namespace_of(qname: &str) -> String {
    if let Some(idx) = qname.rfind("::") {
        if idx == 0 {
            return "::".to_string();
        }
        let prefix = &qname[..idx];
        return if prefix.starts_with("::") {
            prefix.to_string()
        } else {
            format!("::{prefix}")
        };
    }
    "::".to_string()
}

fn rewrite_script_in_place(
    script: &mut Script,
    inlining: &Inlining<'_>,
    namespace: &str,
    next: &mut u32,
) {
    for stmt in &mut script.statements {
        rewrite_statement_in_place(stmt, inlining, namespace, next);
    }
}

fn rewrite_statement_in_place(
    stmt: &mut Statement,
    inlining: &Inlining<'_>,
    namespace: &str,
    next: &mut u32,
) {
    // First recurse into nested scripts so the inner-most rewrites
    // happen before the outer one.
    walk_nested_scripts(
        stmt,
        |body, ns| {
            rewrite_script_in_place(body, inlining, ns, next);
        },
        namespace,
    );

    // Then attempt to rewrite this statement itself if it's a
    // matching callsite.
    let replacement = try_inline_callsite(stmt, inlining, namespace, next);
    if let Some(new_stmt) = replacement {
        *stmt = new_stmt;
    }
}

fn try_inline_callsite(
    stmt: &Statement,
    inlining: &Inlining<'_>,
    namespace: &str,
    next: &mut u32,
) -> Option<Statement> {
    let Inlining {
        candidates,
        returning,
        registry,
    } = inlining;
    let (command, args, span, tokens) = match stmt {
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

    // Tcl's two-step existence-checked resolution (current namespace, then
    // global) against the candidate map — the shared rule, so this inliner
    // can't drift from the analyser / optimiser / VM.
    let target = crate::naming::resolve_command_with::<&str, _>(namespace, &[], command, |q| {
        candidates.contains_key(q)
    })?;
    let shape = &candidates[&target];

    match shape {
        PassthroughShape::Static { body } => {
            if !args.is_empty() || !returning.all_complete(body, namespace, registry) {
                return None;
            }
            Some(Statement::Block {
                span,
                body: carried_copy(body, next),
                namespace: namespace.to_string(),
                tokens: tokens.clone(),
                error_context: None,
            })
        }
        PassthroughShape::ParamBody { .. } => {
            // ParamBody: the dispatcher proc is `proc D {body}
            // { uplevel ?1? $body }`. Rewrite a callsite when:
            //   * exactly one argument,
            //   * that argument is a single brace-string token
            //     (`TokenType::Str`) — i.e. the source wrote
            //     ``D {literal-body}``,
            //   * no `{*}`-expansion on any word,
            //   * the materialised body lowers cleanly and
            //     contains no nested frame-reaching commands.
            if args.len() != 1 {
                return None;
            }
            let tk = tokens.as_ref()?;
            // argv = [command, body_arg]. Index 1 is the body.
            if tk.argv.len() < 2 || tk.argv_kinds.len() < 2 {
                return None;
            }
            if tk.argv_kinds[1] != tcl_lexer::TokenType::Str {
                return None;
            }
            // ``{*}`` expansion on any word disables the rewrite.
            if tk.expand_word.iter().flatten().any(|&e| e) {
                return None;
            }
            let literal = &args[0];
            // Edits are made where the statements say they stand, so the script
            // must read in the file as it does here: a backslash-newline does
            // not. The word's span ends before its closing brace.
            let word = tk.argv[1];
            if (word.end() - word.start()) as usize != literal.len() + 1 {
                return None;
            }
            let inlined =
                lower_literal_script(literal, word.start() + 1, namespace, registry, next);
            if body_has_frame_reach(&inlined, registry)
                || body_has_completion_escape(&inlined, registry)
                || !returning.all_complete(&inlined, namespace, registry)
            {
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

/// Lower a brace-literal script into a [`Script`] for the inline
/// rewriter. Used by the `ParamBody` rewrite path to materialise
/// the callsite's brace-literal body before splicing. A carried script inside
/// it goes at `next`.
fn lower_literal_script(
    literal: &str,
    offset: u32,
    namespace: &str,
    registry: &CommandRegistry,
    next: &mut u32,
) -> Script {
    let mut lowerer = Lowerer::with_config(
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    );
    let (script, free) = lowerer.lower_into_script_at(literal, offset, *next, namespace);
    *next = free;
    script
}

/// A copy of a passthrough procedure's body at positions of its own: one
/// caller's facts must not edit text every caller runs (#3289).
fn carried_copy(body: &Script, next: &mut u32) -> Script {
    let mut copy = body.clone();
    let spans = || body.statements.iter().map(Statement::span);
    let (Some(start), Some(end)) = (
        spans().map(tcl_lexer::Span::start).min(),
        spans().map(tcl_lexer::Span::end).max(),
    ) else {
        return copy;
    };
    crate::lattice_rebase::rebase_script(&mut copy, i64::from(*next) - i64::from(start));
    *next = crate::carried::after(*next, (end - start) as usize);
    copy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering::lower_to_ir;
    use tcl_registry::CommandRegistry;

    fn reg() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    #[test]
    fn zero_param_static_passthrough_detected() {
        let m = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }", &reg());
        let candidates = detect_static_passthrough(&m, &reg());
        assert_eq!(candidates.len(), 1);
        assert!(candidates.contains_key("::reset"));
    }

    #[test]
    fn zero_param_with_extra_statement_is_not_passthrough() {
        let m = lower_to_ir(
            "proc reset {} { uplevel 1 {set counter 0}\n puts done }",
            &reg(),
        );
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn proc_with_params_is_not_static_passthrough() {
        let m = lower_to_ir("proc reset {x} { uplevel 1 {set counter 0} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn nested_uplevel_blocks_static_passthrough() {
        let m = lower_to_ir(
            "proc reset {} { uplevel 1 {uplevel 1 {set counter 0}} }",
            &reg(),
        );
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn nested_upvar_call_blocks_static_passthrough() {
        let m = lower_to_ir("proc bind {} { uplevel 1 {upvar foo bar} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn frame_shift_zero_is_not_static_passthrough() {
        // ``uplevel #0`` shifts to absolute global frame — can't be
        // expressed as a same-frame inline.
        let m = lower_to_ir("proc reset {} { uplevel #0 {set counter 0} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn absolute_level_one_is_not_static_passthrough() {
        // `uplevel #1` counts *down* from the global frame, so it is not the
        // caller's-frame idiom `uplevel 1` denotes. Both carry the magnitude
        // 1; only the `absolute` flag separates them.
        let m = lower_to_ir("proc reset {} { uplevel #1 {set counter 0} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
        let relative = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }", &reg());
        assert!(
            !detect_static_passthrough(&relative, &reg()).is_empty(),
            "the relative form is still recognised",
        );
    }

    #[test]
    fn static_passthrough_with_return_rejected() {
        // Splicing a `return` into the caller would return from the CALLER's
        // proc, since the erased passthrough boundary no longer absorbs it.
        let m = lower_to_ir("proc run {} { uplevel 1 {return 5} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn static_passthrough_with_bare_break_rejected() {
        let m = lower_to_ir("proc run {} { uplevel 1 {break} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn static_passthrough_with_bare_continue_rejected() {
        let m = lower_to_ir("proc run {} { uplevel 1 {continue} }", &reg());
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn static_passthrough_with_loop_absorbed_break_allowed() {
        // A `break` fully contained in a loop within the body is absorbed by
        // that loop and never escapes, so the inline stays safe.
        let m = lower_to_ir(
            "proc run {} { uplevel 1 {foreach x {1 2} { break }} }",
            &reg(),
        );
        assert_eq!(detect_static_passthrough(&m, &reg()).len(), 1);
    }

    #[test]
    fn static_passthrough_with_catch_absorbed_return_allowed() {
        // `catch` intercepts every non-OK completion code, so a `return`
        // inside it cannot escape the body.
        let m = lower_to_ir("proc run {} { uplevel 1 {catch {return 5}} }", &reg());
        assert_eq!(detect_static_passthrough(&m, &reg()).len(), 1);
    }

    #[test]
    fn static_passthrough_return_inside_loop_still_rejected() {
        // A loop absorbs break/continue but NOT return, so a return nested in
        // a loop still escapes to the proc boundary.
        let m = lower_to_ir(
            "proc run {} { uplevel 1 {foreach x {1 2} { return $x }} }",
            &reg(),
        );
        assert!(detect_static_passthrough(&m, &reg()).is_empty());
    }

    #[test]
    fn param_body_passthrough_return_callsite_not_inlined() {
        // The dispatcher shape is still a candidate, but a callsite whose
        // literal body escapes with `return` must not be spliced.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher { return 5 }",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn param_body_passthrough_plain_callsite_still_inlined() {
        // Control: a non-escaping literal body is inlined as before, so the
        // completion-escape gate hasn't disabled the optimisation wholesale.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher { set counter 0 }",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 1);
    }

    /// Inline `body` through `proc dispatcher {body} { uplevel 1 $body }` and
    /// report how many callsites collapsed to a spliced `Block`.
    fn dispatched_blocks(body: &str) -> usize {
        let src = format!("proc dispatcher {{body}} {{ uplevel 1 $body }}\ndispatcher {{{body}}}");
        let mut m = lower_to_ir(&src, &reg());
        inline_uplevel_passthrough(&mut m, &reg());
        count_blocks(&m.top_level)
    }

    #[test]
    fn param_body_callsite_calling_argparse_not_inlined() {
        // `argparse` injects locals into the frame of *its own* caller
        // (`FrameArgLayout::OpaqueCallerVars`), so splicing the body one frame
        // down redirects every injected name.
        assert_eq!(dispatched_blocks("argparse {a b}"), 0);
    }

    #[test]
    fn param_body_callsite_calling_tailcall_not_inlined() {
        // `tailcall` (`Traits::REPLACES_FRAME`) replaces the frame it runs in;
        // spliced into the caller it would replace the *caller's* frame.
        assert_eq!(dispatched_blocks("tailcall other"), 0);
    }

    #[test]
    fn param_body_callsite_calling_info_level_not_inlined() {
        // `info level` reads the current frame's depth and words
        // (`Traits::CURRENT_FRAME_INTROSPECTION`, carried on the *subcommand*
        // — a parent-only trait test misses it).
        assert_eq!(dispatched_blocks("info level"), 0);
    }

    #[test]
    fn param_body_callsite_calling_qualified_uplevel_not_inlined() {
        // The globally-qualified spelling is the same command; the old
        // two-name surface test only knew the bare `uplevel`. A `$`-body
        // keeps the call on the generic dispatch path, so the guard sees a
        // `Call` whose surface word is `::uplevel` rather than a lowered
        // `Statement::UpFrame`.
        assert_eq!(dispatched_blocks("::uplevel 1 $script"), 0);
        assert_eq!(dispatched_blocks("::upvar 1 outer inner"), 0);
    }

    #[test]
    fn param_body_callsite_with_benign_body_still_inlined() {
        // Control: a body that reaches no other frame still inlines, so the
        // widened gate has not disabled the optimisation wholesale.
        assert_eq!(dispatched_blocks("set counter 0"), 1);
    }

    #[test]
    fn param_body_level_word_is_read_as_a_frame_not_a_literal() {
        // The level word goes through the registry's frame-effect
        // resolution, so every spelling of "the immediate caller" is
        // recognised and nothing else is.
        for (src, expected) in [
            ("proc dispatcher {body} { uplevel 0x1 $body }", true),
            ("proc dispatcher {body} { uplevel +1 $body }", true),
            ("proc dispatcher {body} { uplevel 0 $body }", false),
            ("proc dispatcher {body} { uplevel #1 $body }", false),
            ("proc dispatcher {body} { uplevel #0 $body }", false),
            ("proc dispatcher {body} { uplevel $lvl $body }", false),
        ] {
            let m = lower_to_ir(src, &reg());
            let found = matches!(
                detect_passthrough_candidates(&m, &reg()).get("::dispatcher"),
                Some(PassthroughShape::ParamBody { .. })
            );
            assert_eq!(found, expected, "{src}");
        }
    }

    #[test]
    fn qualified_uplevel_dispatcher_is_still_a_candidate() {
        // The dispatcher's own head resolves through the registry too, so
        // `proc D {b} { ::uplevel 1 $b }` is the same passthrough shape.
        let m = lower_to_ir("proc dispatcher {body} { ::uplevel 1 $body }", &reg());
        assert!(matches!(
            detect_passthrough_candidates(&m, &reg()).get("::dispatcher"),
            Some(PassthroughShape::ParamBody { .. })
        ));
    }

    /// The body word is the parameter only when it is one whole reference
    /// to it: `$body` and `${body}` are, while `$body:x` reads `body` then
    /// the text `:x` (a lone `:` ends a bare name, Tcl 8.4.20 through 9.1.0)
    /// and `$body(k)` is an element.
    #[test]
    fn param_body_word_is_one_whole_reference_to_the_parameter() {
        for (src, expected) in [
            ("proc dispatcher {body} { uplevel 1 $body }", true),
            ("proc dispatcher {body} { uplevel 1 ${body} }", true),
            ("proc dispatcher {body} { uplevel 1 $body:x }", false),
            ("proc dispatcher {body} { uplevel 1 $body(k) }", false),
        ] {
            let m = lower_to_ir(src, &reg());
            let found = matches!(
                detect_passthrough_candidates(&m, &reg()).get("::dispatcher"),
                Some(PassthroughShape::ParamBody { .. })
            );
            assert_eq!(found, expected, "{src}");
        }
    }

    #[test]
    fn param_body_passthrough_detected() {
        let m = lower_to_ir("proc dispatcher {body} { uplevel 1 $body }", &reg());
        let candidates = detect_passthrough_candidates(&m, &reg());
        let shape = candidates.get("::dispatcher").expect("expected candidate");
        match shape {
            PassthroughShape::ParamBody { param_name } => assert_eq!(param_name, "body"),
            PassthroughShape::Static { .. } => panic!("expected ParamBody, got Static"),
        }
    }

    #[test]
    fn param_body_passthrough_implicit_level_one() {
        // ``uplevel $body`` (no explicit level) defaults to 1 so
        // it matches the same shape.
        let m = lower_to_ir("proc dispatcher {body} { uplevel $body }", &reg());
        let candidates = detect_passthrough_candidates(&m, &reg());
        assert!(matches!(
            candidates.get("::dispatcher"),
            Some(PassthroughShape::ParamBody { .. })
        ));
    }

    #[test]
    fn param_body_passthrough_two_params_rejected() {
        let m = lower_to_ir("proc dispatcher {body extra} { uplevel 1 $body }", &reg());
        assert!(detect_passthrough_candidates(&m, &reg()).is_empty());
    }

    #[test]
    fn param_body_passthrough_wrong_param_rejected() {
        // ``$other`` isn't the proc's parameter — mismatch.
        let m = lower_to_ir("proc dispatcher {body} { uplevel 1 $other }", &reg());
        assert!(detect_passthrough_candidates(&m, &reg()).is_empty());
    }

    #[test]
    fn body_with_only_assignment_has_no_frame_reach() {
        let m = lower_to_ir("set x 1", &reg());
        assert!(!body_has_frame_reach(&m.top_level, &reg()));
    }

    fn count_blocks(script: &Script) -> usize {
        let mut n = 0;
        for stmt in &script.statements {
            if let Statement::Block { .. } = stmt {
                n += 1;
            }
        }
        n
    }

    #[test]
    fn rewriter_inlines_zero_param_passthrough_callsite() {
        let mut m = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }\nreset", &reg());
        inline_uplevel_passthrough(&mut m, &reg());
        // The callsite ``reset`` should now be a Statement::Block
        // splicing in the body.
        assert_eq!(count_blocks(&m.top_level), 1);
    }

    #[test]
    fn rewriter_skips_callsites_with_args() {
        // Static-shape candidates are zero-param; a call passing
        // an argument should not be rewritten (would change
        // semantics).
        let mut m = lower_to_ir(
            "proc reset {} { uplevel 1 {set counter 0} }\nreset extra",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn rewriter_skips_unknown_callees() {
        // Calling a non-passthrough proc shouldn't be touched.
        let mut m = lower_to_ir("proc helper {} { puts hi }\nhelper", &reg());
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn rewriter_recurses_into_if_body() {
        let mut m = lower_to_ir(
            "proc reset {} { uplevel 1 {set counter 0} }\nif {1} { reset }",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        // ``proc`` itself emits a ``Call`` at top level (registers
        // the proc but also keeps a ``proc`` invocation statement);
        // the ``if`` follows. Find the ``If`` statement and confirm
        // the inner block contains the inlined ``Block``.
        let if_stmt = m
            .top_level
            .statements
            .iter()
            .find(|s| matches!(s, Statement::If { .. }))
            .expect("expected an If statement");
        match if_stmt {
            Statement::If { clauses, .. } => {
                assert_eq!(count_blocks(&clauses[0].body), 1);
            }
            other => panic!("expected If, got {other:?}"),
        }
    }

    #[test]
    fn rewriter_is_idempotent() {
        // Running the pass twice yields the same module — once
        // inlined, the callsite no longer matches the pattern.
        let mut m1 = lower_to_ir("proc reset {} { uplevel 1 {set counter 0} }\nreset", &reg());
        inline_uplevel_passthrough(&mut m1, &reg());
        let after_first = m1.clone();
        inline_uplevel_passthrough(&mut m1, &reg());
        assert_eq!(
            after_first.top_level.statements.len(),
            m1.top_level.statements.len()
        );
    }

    #[test]
    fn rewriter_with_no_candidates_is_noop() {
        let mut m = lower_to_ir("set x 1\nputs $x", &reg());
        let before = m.clone();
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(
            before.top_level.statements.len(),
            m.top_level.statements.len()
        );
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn rewriter_inlines_param_body_brace_literal() {
        // ``proc dispatcher {body} { uplevel 1 $body }``
        // followed by ``dispatcher {set counter 0}`` rewrites the
        // callsite to a Block containing the parsed literal body.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher {set counter 0}",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        // Find the rewritten block — top-level has [proc-call,
        // dispatcher-call→Block, …].
        let block = m
            .top_level
            .statements
            .iter()
            .find(|s| matches!(s, Statement::Block { .. }))
            .expect("expected a Block from the ParamBody rewrite");
        if let Statement::Block { body, .. } = block {
            assert!(!body.statements.is_empty(), "block body should be lowered");
        }
    }

    #[test]
    fn rewriter_skips_param_body_with_dynamic_arg() {
        // ``dispatcher $dyn`` — the arg is a $var, not a brace
        // literal. Stay on the dispatch path.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher $dyn",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn rewriter_skips_param_body_with_command_subst_arg() {
        // ``dispatcher [build_body]`` — Cmd token, not a brace
        // literal. Stay on the dispatch path.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher [build_body]",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn rewriter_skips_param_body_when_inner_has_frame_reach() {
        // The inlined body contains an ``uplevel 1`` — semantics
        // would change after inlining, refuse.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher {uplevel 1 {set x 1}}",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }

    #[test]
    fn rewriter_skips_param_body_with_expand_word() {
        // ``dispatcher {*}$args`` — expansion defeats the
        // single-arg analysis.
        let mut m = lower_to_ir(
            "proc dispatcher {body} { uplevel 1 $body }\ndispatcher {*}$args",
            &reg(),
        );
        inline_uplevel_passthrough(&mut m, &reg());
        assert_eq!(count_blocks(&m.top_level), 0);
    }
}
