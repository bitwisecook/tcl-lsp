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

//! Inline proc — replace a call with the proc's body, with its parameters
//! bound to the call's arguments.
//!
//! # What Tcl actually does, and why a textual splice is not it
//!
//! `f {a b}` does not pass the four characters `{a b}` to `f`; it passes the
//! three-character *value* `a b`, because the braces are the caller's quoting
//! and are consumed by the parse.  Splicing the written word into the body
//! therefore changes the value the body sees — the body's `$name` produced
//! `a b` before and produces `{a b}` afterwards.  Nor is a
//! parameter with no written argument simply absent: `proc f {{name world}}`
//! called as `f` binds `name` to `world`, so an inlining that drops the
//! parameter leaves the body reading an unset variable.
//!
//! Both are consequences of the same thing: inlining is a *binding* problem,
//! not a text problem.  This transform therefore
//!
//! * performs real parameter binding — required parameters, defaults, and
//!   the variadic `args` tail, with the same arity rules C Tcl applies;
//! * computes each argument's **value**, not its spelling; and
//! * refuses, with a plain-English reason, wherever the value cannot be
//!   written back into the body's context without changing what it means.
//!
//! # What it refuses, and why
//!
//! Refusal is not failure — it is the correct answer whenever the rewrite
//! would not preserve behaviour.  The reasons are surfaced on the code action
//! (LSP's `disabled.reason`), so the editor greys the entry out and explains
//! itself rather than silently offering nothing.
//!
//! | Refused | Because |
//! |---|---|
//! | The head does not resolve to a proc in this file | There is no body to inline. |
//! | The body is not exactly one command | Splicing several commands into one caller word changes the parse; a multi-command body needs statement-level insertion this transform does not do. |
//! | The body uses a frame-sensitive command (`upvar`, `uplevel`, `global`, `variable`, `return`, `break`, `continue`, `info level`, …), or runs a script in a frame of its own that observes the frames above it (`apply {{} {info level}}`) | Those read or write the *call frame*. Moving them into the caller's frame changes which variables they bind, what they return from, and what they break out of. Membership comes from the registry's own frame-sensitivity union, never a keyword list here. |
//! | The body writes a variable | A proc's locals vanish when it returns; a caller's do not. Inlining a `set` leaks a variable into the caller and can clobber one of the same name. |
//! | The call supplies too few or too many arguments | Tcl would raise `wrong # args`; inlining would silently not. |
//! | The body reads `args` | `args` holds a *list* of the trailing values. Writing that list back into an arbitrary word context re-quotes it, and there is no spelling that is correct in every context. |
//! | An argument's value is not a plain word | Only a value made of characters that are inert everywhere (no whitespace, quotes, braces, brackets, `$`, `\`, `;`, or `#`) can be written into the body verbatim and still mean the same thing. |
//! | A parameter used inside an `expr` operand is bound to a non-numeric value | `expr {$n * 2}` with `n` bound to `abc` is a variable read; `expr {abc * 2}` is an invalid bareword. The `expr` positions come from the registry's `ArgRole::Expr`, not from knowing what `expr` is. |
//! | A parameter used more than once is bound to a side-effecting argument | `f [next]` with the body reading `$x` twice would call `next` twice instead of once. |
//! | The body calls a proc by a name that the namespace of the call resolves differently | `puts [helper]` of `::app::run` is `::app::helper`; at the top level it is another command or none. |
//! | The body works in the namespace of the proc (`namespace …`, `proc`, `info commands`, `source`) and the call is in another one | `puts [namespace current]` of `::app::run` prints `::` at the top level, and `proc h {} {}` defines `::h`. |
//!
//! # Worked examples
//!
//! ```tcl
//! proc double {x} { expr {$x * 2} }
//! double 5                  ;# inlines to  expr {5 * 2}
//!
//! proc greet {{name world}} { puts $name }
//! greet                     ;# inlines to  puts world   (the default binds)
//!
//! proc greet {name} { puts "hello $name" }
//! greet {a b}               ;# refused: the value `a b` is not a plain word
//! ```

use tcl_compiler::analyser::{AnalysisResult, ProcDef};
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_dialect::NumberSyntax;
use tcl_lexer::{LexerConfig, Token, TokenType};
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::frame_use::{role_named_variables, written_arguments};
use super::{RefactorEdit, Refactoring, command_span_offsets, find_command_at, token_end_offset};
use crate::code_actions::ActionKind;

/// Inline the proc called at byte offset `cursor`.
///
/// Returns `None` when the cursor is not on a call to a resolvable proc at
/// all — there is nothing to offer.  Returns a [`Refactoring`] whose
/// `disabled` reason is set when a call *is* found but cannot be inlined
/// without changing behaviour: the action is still surfaced, greyed out, so
/// the user learns why rather than wondering where it went.
#[must_use]
pub fn inline_proc(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
) -> Option<Refactoring> {
    inline_proc_in_program(
        source,
        cursor,
        analysis,
        crate::definition::CallResolution::document_only().with_registry(registry),
    )
}

/// [`inline_proc`] with the caller's whole-program export view attached — the
/// entry point a host with a workspace index should call.
///
/// Inlining substitutes *the body of the proc the call actually reaches*, so
/// a `namespace import -force` whose covering `namespace export` lives in
/// another file makes inlining the local same-named proc a behaviour change,
/// not a refactor. With the oracle attached the head
/// simply does not resolve locally and no action is offered — the safe
/// answer, and the same one go-to-definition gives.
#[must_use]
pub fn inline_proc_in_program(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    resolution: crate::definition::CallResolution<'_>,
) -> Option<Refactoring> {
    let registry = resolution.registry?;
    // The document's own lexing grammar — `analysis.dialect` carries the
    // name the host analysed this document under (issue: dialect-drift).
    let config =
        LexerConfig::from_grammar(crate::environment_for_dialect(&analysis.dialect).grammar());
    let call = find_command_at(source, cursor, None, registry, config)?;
    let head = call.name();
    if head.is_empty() {
        return None;
    }
    // Resolve the head exactly as the navigation providers do — the caller's
    // namespace candidates, the registry builtin gate, then the deterministic
    // simple-name fallback.  A namespace-blind `p.name == head` scan is the
    // drift class `cargo xtask resolution-drift` flags.
    let head_off = call.span.start();
    let namespace = crate::definition::namespace_context_at(
        &analysis.global_scope,
        head_off,
        &analysis.namespace_overrides,
    );
    let proc_def = crate::definition::resolve_called_proc(
        analysis, source, &namespace, head, head_off, resolution,
    )?;
    let title = format!("Inline proc '{}'", proc_def.name);
    let (call_start, call_end) = command_span_offsets(source, &call);

    let plan = plan_inline(source, &call, proc_def, analysis, registry, config).and_then(|text| {
        if let Some(namespaces) = differing_namespaces(proc_def, &namespace) {
            let body = ForeignBody::new(&text, analysis, &namespaces);
            body.reject_other_commands(proc_def)?;
            body.reject_namespace_bound_commands(registry)?;
            body.reject_relative_variables(registry)?;
        }
        Ok(text)
    });
    match plan {
        Ok(new_text) => Some(Refactoring {
            title,
            edits: vec![RefactorEdit {
                start: call_start,
                end: call_end,
                new_text,
            }],
            kind: ActionKind::RefactorInline,
            data_group: None,
            disabled: None,
        }),
        Err(reason) => Some(Refactoring {
            title,
            edits: Vec::new(),
            kind: ActionKind::RefactorInline,
            data_group: None,
            disabled: Some(reason),
        }),
    }
}

/// The namespace of a procedure and of a call to it, where the two differ.
fn differing_namespaces(proc_def: &ProcDef, call_namespace: &str) -> Option<(String, String)> {
    let within = |namespace: &str| format!("::{}", namespace.trim_matches(':'));
    let home = proc_def.qualified_name.rsplit_once("::");
    let home = within(home.map_or("", |(home, _)| home));
    let call = within(call_namespace);
    (home != call).then_some((home, call))
}

/// The inlined text of a procedure, read in the namespace of the call.
struct ForeignBody<'a> {
    text: &'a str,
    /// Every command that the text runs or may run.
    commands: Vec<SegmentedCommand>,
    analysis: &'a AnalysisResult,
    home: &'a str,
    call: &'a str,
}

impl<'a> ForeignBody<'a> {
    fn new(
        text: &'a str,
        analysis: &'a AnalysisResult,
        (home, call): &'a (String, String),
    ) -> Self {
        let walk = super::FrameWalk::new(text, analysis);
        let mut commands = Vec::new();
        collect_commands(text, &walk, (0, text.len()), 0, &mut commands);
        Self {
            text,
            commands,
            analysis,
            home,
            call,
        }
    }

    /// Whether the two namespaces resolve the command `name` differently. Every
    /// namespace falls back to the global one.
    fn resolves_differently(&self, name: &str) -> bool {
        !name.starts_with("::")
            && [self.home, self.call].into_iter().any(|namespace| {
                namespace != "::" && self.is_defined(&format!("{namespace}::{name}"))
            })
    }

    fn is_defined(&self, qualified: &str) -> bool {
        self.analysis.all_procs.contains_key(qualified)
            || self.analysis.all_classes.contains_key(qualified)
    }

    /// Refuse a name that means another command in the namespace of the call:
    /// a command, a callback (`lsort -command cmp`), a class
    /// (`info class instances K`) or a function of an expression.
    fn reject_other_commands(&self, proc_def: &ProcDef) -> Result<(), String> {
        let prefix = format!("{}::", self.home.trim_end_matches(':'));
        let body = proc_def.body_span.as_range();
        let invocations = self.analysis.command_invocations.iter().filter(|it| {
            body.contains(&(it.range.start() as usize))
                && it.resolution_candidates.first().is_some_and(|first| {
                    first.strip_prefix(&prefix).is_some_and(|name| {
                        let global = format!("::{name}");
                        let mut others = it.resolution_candidates.iter().skip(1);
                        self.resolves_differently(name)
                            || others.any(|path| *path != global && self.is_defined(path))
                    })
                })
        });
        let heads = self.commands.iter().map(SegmentedCommand::name);
        let other = invocations
            .map(|it| it.name.as_str())
            .chain(heads.filter(|name| self.resolves_differently(name)))
            .next();
        other.map_or(Ok(()), |name| {
            Err(format!(
                "the body calls '{name}', which means another command in the \
                 namespace of this call"
            ))
        })
    }

    /// Refuse a command that works in the current namespace: one that reads or
    /// changes it (`namespace …`), defines a command there (`proc`,
    /// `oo::object create ob`), looks commands up by name (`info commands`) or
    /// runs a script the body doesn't show (`source`).
    fn reject_namespace_bound_commands(&self, registry: &CommandRegistry) -> Result<(), String> {
        let bound = Traits::DECLARES_NAMESPACE
            .union(Traits::DEFINES_PROCEDURE)
            .union(Traits::REFLECTS_COMMAND_NAMES)
            .union(Traits::WRAPS_COMMAND_PREFIX);
        for command in &self.commands {
            let head = command.name();
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let traits = registry.invocation_traits(head, &args, None);
            let has = |role| !registry.arg_indices_for_role(head, &args, role).is_empty();
            let hidden_script = traits.contains(Traits::DYNAMIC_EVAL_BODY)
                && !has(ArgRole::Body)
                && !has(ArgRole::LambdaLiteral);
            // `{*}{g 1}` names `g`, and `subst "\\[g\\]"` runs it.
            let expanded = command.expand_word.as_ref();
            let hidden_head = expanded.is_some_and(|expand| expand.first() == Some(&true))
                && (command.argv.first()).is_none_or(|word| word.kind != TokenType::Esc);
            let hidden_template = traits.contains(Traits::PERFORMS_SUBSTITUTION)
                && args.iter().any(|word| word.contains('\\'));
            let defines_command = registry.get(head).is_some_and(|spec| {
                let subcommand = args.first().and_then(|word| spec.resolve_subcommand(word));
                spec.defines_command_at.is_some()
                    || subcommand.is_some_and(|it| it.defines_command_at.is_some())
            });
            if traits.intersects(bound)
                || hidden_script
                || hidden_head
                || hidden_template
                || defines_command
                || has(ArgRole::NamespaceName)
            {
                return Err(format!(
                    "the body calls '{head}', which works in the namespace of the \
                     procedure, and this call is in another one"
                ));
            }
        }
        Ok(())
    }

    /// Refuse a variable such as `sub::v`, which starts from the current
    /// namespace.
    fn reject_relative_variables(&self, registry: &CommandRegistry) -> Result<(), String> {
        let config =
            LexerConfig::from_grammar(crate::profile_for_dialect(&self.analysis.dialect).grammar);
        let referenced = variable_references(self.text, config)
            .into_iter()
            .map(|(name, _, _)| name);
        let named = self
            .commands
            .iter()
            .flat_map(|command| role_named_variables(command, registry));
        referenced
            .chain(named)
            .find(|name| name.contains("::") && !name.starts_with("::"))
            .map_or(Ok(()), |name| {
                Err(format!(
                    "the body uses the variable '{name}', which is another one in \
                     the namespace of this call"
                ))
            })
    }
}

/// Every command in `range` of `text`, nested scripts and substitutions
/// included. A braced word of a command the registry doesn't know may be a
/// script, so what it would run counts too.
fn collect_commands(
    text: &str,
    walk: &super::FrameWalk,
    (start, end): (usize, usize),
    depth: u32,
    out: &mut Vec<SegmentedCommand>,
) {
    let (Some(script), Ok(offset)) = (text.get(start..end), u32::try_from(start)) else {
        return;
    };
    if crate::references::MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
        return;
    }
    for command in walk.segment(script, offset) {
        if command.name().is_empty() {
            continue;
        }
        let mut regions = walk.same_frame_regions(text, &command);
        regions.extend(walk.frame_shifted_regions(text, &command));
        for region in regions {
            collect_commands(text, walk, region, depth + 1, out);
        }
        if walk.nesting.get(command.name()).is_none() {
            for token in command.arg_tokens() {
                if token.kind == TokenType::Str
                    && let Some(word) = text.get(token.span.as_range())
                {
                    out.extend(commands_in_data(word, walk.config));
                }
            }
        }
        out.push(command);
    }
}

/// The commands that `text` would run as a script or a template, each with its
/// plain leading words.
fn commands_in_data(text: &str, config: LexerConfig) -> Vec<SegmentedCommand> {
    let nested = text.match_indices(['[', '{', '"', ';', '\n']);
    nested
        .filter_map(|(at, _)| {
            let rest = &text[at + 1..];
            let end = rest.find([']', '}', '"']).unwrap_or(rest.len());
            let commands = segment_commands_with_offset_and_config(&rest[..end], 0, config);
            commands.into_iter().next()
        })
        .filter(|command| !command.name().is_empty())
        .collect()
}

/// The inlined replacement text for `call`, or the reason it cannot be built.
fn plan_inline(
    source: &str,
    call: &SegmentedCommand,
    proc_def: &ProcDef,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Result<String, String> {
    // The numeric-literal grammar of the dialect this document was analysed
    // under — whether a substituted value reads as a number in an `expr`
    // operand is release-dependent (`0o17` from 8.5, `0d99` and `1_000` from
    // 9.0).  `AnalysisResult::dialect` carries the name the host passed to
    // `Analyser::analyse`; an empty (default-constructed) one resolves to the
    // permissive `plain_tcl` profile, i.e. modern rules.
    let numbers: NumberSyntax = crate::profile_for_dialect(&analysis.dialect)
        .grammar
        .numbers;
    if proc_def.params_computed {
        return Err(
            "the proc's parameter list is computed at run time, so its formals are unknown"
                .to_string(),
        );
    }
    let body = single_command_body(source, proc_def, config)?;
    let bindings = bind_arguments(source, call, proc_def)?;
    // The body is one command, but that command carries a whole script: `if`,
    // `foreach`, `catch`, and `switch` each hold theirs in a body argument.
    // Every guard below asks its question of that statement tree, because a
    // `set` or a `return` one level down moves into the caller's frame just as
    // surely as one at the body's top level.  Spans are relative to
    // `body.text`, which is what the substitution rewrites.
    let walk = super::FrameWalk::new(&body.text, analysis);
    let mut nested = Vec::new();
    walk.nested_same_frame_commands(&body.text, &body.command, &mut nested);
    reject_frame_sensitive_body(&body, &nested, registry)?;
    if let Some(head) = walk.frame_reach_in_shifted_script(&body.text, &body.command) {
        return Err(format!(
            "the body runs a script in a frame of its own that calls '{head}', \
             which observes the frames above it — inlining the proc would remove \
             one of them"
        ));
    }
    let word_rules = tcl_syntax::word_rules::WordValueRules::from_config(&config);
    reject_body_variable_writes(&body, &nested, registry, word_rules)?;
    reject_joined_expression(&body, &nested, registry)?;
    reject_args_reference(&body, proc_def, config)?;
    substitute_bindings(&body, &nested, &bindings, registry, numbers, config)
}

/// One command's worth of proc body, re-segmented so its argument roles and
/// variable references can be inspected.
struct BodyCommand {
    /// The body text, braces stripped and trimmed.
    text: String,
    /// The body's single command, with spans relative to `text`.
    command: SegmentedCommand,
}

/// Extract the proc's body and require it to be exactly one command.
fn single_command_body(
    source: &str,
    proc_def: &ProcDef,
    config: LexerConfig,
) -> Result<BodyCommand, String> {
    let span = proc_def.body_span;
    let raw = source
        .get(span.start() as usize..span.end() as usize)
        .unwrap_or("")
        .trim();
    if !raw.starts_with('{') && !source[..span.start() as usize].ends_with('{') {
        return Err(
            "the proc body is not in braces, so Tcl substitutes it before the \
             procedure exists"
                .to_string(),
        );
    }
    // `body_span` may exclude the proc's closing `}` (the lexer's inner-end
    // convention), so strip a trailing `}` only when it is the unbalanced
    // *outer* brace — a greedy `trim_end_matches('}')` would eat an inner
    // sub-expression brace (`expr {$n * 2}`) and leave unparseable text.
    let inner = raw.strip_prefix('{').map_or(raw, str::trim_start);
    let text = if inner.matches('}').count() > inner.matches('{').count() {
        let trimmed = inner.trim_end();
        trimmed.strip_suffix('}').unwrap_or(trimmed).trim()
    } else {
        inner.trim()
    }
    .to_string();
    if text.is_empty() {
        return Err("the proc body is empty".to_string());
    }
    let commands: Vec<_> = segment_commands_with_offset_and_config(&text, 0, config)
        .into_iter()
        .filter(|command| !command.name().is_empty())
        .collect();
    if commands.len() != 1 {
        return Err(format!(
            "the proc body is {} commands; inlining several commands into a \
             single caller word would change how the caller parses",
            commands.len()
        ));
    }
    let command = commands.into_iter().next().expect("length checked above");
    Ok(BodyCommand { text, command })
}

/// A parameter bound to the value the call gives it.
struct Binding {
    /// Parameter name as declared.
    name: String,
    /// The value the parameter receives, as a Tcl *value* — not the caller's
    /// spelling of it.
    value: String,
    /// Whether producing that value runs code (a `[…]` substitution) or reads
    /// a variable, so re-evaluating it more than once is observable.
    evaluation_is_observable: bool,
}

/// Bind the call's arguments to the proc's formals, applying C Tcl's rules:
/// positional parameters in order, declared defaults for the ones the call
/// omits, and the variadic `args` tail collecting whatever is left.
///
/// Errors on an argument count C Tcl would reject (`wrong # args`): inlining
/// must not turn a call that raises into one that quietly works.
fn bind_arguments(
    source: &str,
    call: &SegmentedCommand,
    proc_def: &ProcDef,
) -> Result<Vec<Binding>, String> {
    let params = &proc_def.params;
    let has_args_tail = params.last().is_some_and(|param| param.name == "args");
    let fixed = if has_args_tail {
        params.len() - 1
    } else {
        params.len()
    };
    let required = params
        .iter()
        .take(fixed)
        .filter(|param| !param.has_default)
        .count();
    let supplied = call.argv.len().saturating_sub(1);
    if supplied < required {
        return Err(format!(
            "the call passes {supplied} argument(s) but '{}' requires {required} — \
             C Tcl would raise `wrong # args`",
            proc_def.name
        ));
    }
    if !has_args_tail && supplied > fixed {
        return Err(format!(
            "the call passes {supplied} argument(s) but '{}' accepts at most {fixed} — \
             C Tcl would raise `wrong # args`",
            proc_def.name
        ));
    }
    let mut bindings = Vec::new();
    for (index, param) in params.iter().take(fixed).enumerate() {
        // No written argument means the declared default binds.  Only a
        // parameter that *has* one can reach here — the required count was
        // checked above — so an absent default is an unreachable empty value.
        let (value, evaluation_is_observable) = match call.argv.get(index + 1) {
            Some(&token) => argument_value(source, token)?,
            None => (param.default_value.clone().unwrap_or_default(), false),
        };
        bindings.push(Binding {
            name: param.name.clone(),
            value,
            evaluation_is_observable,
        });
    }
    Ok(bindings)
}

/// The **value** a call argument denotes, plus whether producing it is
/// observable (runs a command or reads a variable).
///
/// This is the step a textual splice skips.  A braced word `{a b}` denotes
/// the value `a b`; a quoted word `"a b"` denotes `a b`; a bare word denotes
/// itself.  A word carrying a live substitution has no statically-known
/// value at all, and is reported as such so the caller can refuse.
fn argument_value(source: &str, token: Token) -> Result<(String, bool), String> {
    let start = token.span.start() as usize;
    let end = token_end_offset(source, token) as usize;
    let raw = source
        .get(start..end)
        .ok_or_else(|| "the call argument's source range is unreadable".to_string())?;
    match token.kind {
        // A braced word is a literal: its contents reach the command
        // byte-for-byte, with no substitution applied.
        TokenType::Str => Ok((
            raw.strip_prefix('{')
                .and_then(|rest| rest.strip_suffix('}'))
                .unwrap_or(raw)
                .to_string(),
            false,
        )),
        TokenType::Var | TokenType::Cmd => Err(format!(
            "the argument `{raw}` is substituted at run time, so its value is \
             not known here"
        )),
        _ => {
            if raw.starts_with('"') {
                let inner = raw
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                    .unwrap_or(raw);
                if inner.contains('$') || inner.contains('[') || inner.contains('\\') {
                    return Err(format!(
                        "the argument `{raw}` is substituted at run time, so its \
                         value is not known here"
                    ));
                }
                return Ok((inner.to_string(), false));
            }
            if raw.contains('$') || raw.contains('[') || raw.contains('\\') {
                return Err(format!(
                    "the argument `{raw}` is substituted at run time, so its value \
                     is not known here"
                ));
            }
            Ok((raw.to_string(), false))
        }
    }
}

/// Refuse a body whose command is frame-sensitive.
///
/// Membership comes from [`super::reaches_frame`] — the registry's own union of
/// block terminators, control transfers, scope aliases, and barriers, plus the
/// frame-reach traits of the resolved subcommand (`info level`) — so this never
/// names a command.  Moving any of them out of the proc's frame changes
/// what they return from, break out of, or bind against: `return` in an inlined
/// body would return from the *caller*, and `upvar 1 x y` would alias the
/// caller's caller instead of the caller.
fn reject_frame_sensitive_body(
    body: &BodyCommand,
    nested: &[SegmentedCommand],
    registry: &CommandRegistry,
) -> Result<(), String> {
    for command in std::iter::once(&body.command).chain(nested) {
        let head = command.name();
        if super::reaches_frame(command, registry) {
            return Err(format!(
                "the body calls '{head}', which acts on the call frame — running it \
                 in the caller's frame would change what it returns from, breaks out \
                 of, or binds against"
            ));
        }
        // A frame-sensitive command nested in a `[…]` substitution inside an
        // argument is just as frame-bound as one at the head.
        for text in command.args() {
            if let Some(inner) = nested_command_head(text)
                && registry.is_frame_sensitive(inner)
            {
                return Err(format!(
                    "the body evaluates '{inner}', which acts on the call frame — \
                     running it in the caller's frame would change what it binds \
                     against"
                ));
            }
        }
    }
    Ok(())
}

/// The head word of a `[…]` command substitution embedded anywhere in `text`.
fn nested_command_head(text: &str) -> Option<&str> {
    let open = text.find('[')?;
    let rest = text.get(open + 1..)?;
    let head = rest
        .split(|c: char| c.is_ascii_whitespace() || c == ']')
        .next()?;
    (!head.is_empty()).then_some(head)
}

/// Refuse a body that writes a variable.
///
/// A proc's locals disappear when it returns; the caller's do not.  Inlining
/// `set total 0` therefore leaves `total` behind in the caller — and clobbers
/// the caller's own `total` if it had one.  The written positions come from
/// the registry's [`ArgRole::VarWrite`] role, so this covers `set`, `incr`,
/// `lappend`, `append`, `dict set`, `lassign`, `regexp -inline`'s capture
/// variables, and anything else a spec declares, without listing any of them.
fn reject_body_variable_writes(
    body: &BodyCommand,
    nested: &[SegmentedCommand],
    registry: &CommandRegistry,
    word_rules: tcl_syntax::word_rules::WordValueRules,
) -> Result<(), String> {
    for command in std::iter::once(&body.command).chain(nested) {
        let head = command.name();
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let writes: Vec<&str> = written_arguments(registry, head, &args)
            .iter()
            .filter_map(|index| args.get(*index))
            .copied()
            .collect();
        if !writes.is_empty() {
            return Err(format!(
                "the body assigns a variable ('{head}' writes to '{}'), which would \
                 leak into — and could overwrite — a variable of the same name in \
                 the caller",
                writes.join("', '")
            ));
        }
        // A loop's own binding leaks exactly as an assignment does, and it is
        // a `LoopVarList` word rather than a `VarWrite` one: `foreach n {1 2 3}
        // {…}` leaves `n` behind in whatever frame runs it.
        for index in registry.arg_indices_for_role(head, &args, ArgRole::LoopVarList) {
            let Some(word) = args.get(index) else {
                continue;
            };
            let names = word_rules.split_list(word).map_err(|error| {
                format!(
                    "the '{head}' variable list is invalid ({})",
                    error.message()
                )
            })?;
            if !names.is_empty() {
                return Err(format!(
                    "the body binds '{}' on every iteration of its '{head}', which \
                     would leak into — and could overwrite — a variable of the same \
                     name in the caller",
                    names.join("', '")
                ));
            }
        }
    }
    Ok(())
}

/// Refuse a body whose expression is joined from several words and may
/// substitute a command.
///
/// `expr {[info} {level]}` runs `info level`, but no single word holds the
/// bracket, so the guards above cannot see it.
fn reject_joined_expression(
    body: &BodyCommand,
    nested: &[SegmentedCommand],
    registry: &CommandRegistry,
) -> Result<(), String> {
    for command in std::iter::once(&body.command).chain(nested) {
        if super::joins_substituting_expression(command, registry) {
            return Err(format!(
                "the body's '{}' joins several words into one expression with a \
                 command substitution, which cannot be checked for what it does \
                 to the call frame",
                command.name()
            ));
        }
    }
    Ok(())
}

/// Refuse a body that reads the variadic `args` list.
///
/// `args` holds a *list* of the trailing argument values.  Writing that list
/// back into the body's word context re-quotes it — braced in one place, split
/// into several words in another — and there is no single spelling that is
/// correct in every context, so this transform does not guess.  A proc that
/// *declares* `args` but never reads it is fine: the binding simply has no
/// occurrence to substitute.
fn reject_args_reference(
    body: &BodyCommand,
    proc_def: &ProcDef,
    config: tcl_lexer::LexerConfig,
) -> Result<(), String> {
    if proc_def.params.last().is_none_or(|p| p.name != "args") {
        return Ok(());
    }
    if variable_references(&body.text, config)
        .into_iter()
        .any(|(name, _, _)| name == "args")
    {
        return Err(
            "the body reads `args`, whose value is a list — there is no spelling \
             of a list that means the same thing in every word context"
                .to_string(),
        );
    }
    Ok(())
}

/// Substitute each binding's value for its `$param` / `${param}` references,
/// refusing wherever the value cannot be written into that position without
/// changing what it means.
fn substitute_bindings(
    body: &BodyCommand,
    nested: &[SegmentedCommand],
    bindings: &[Binding],
    registry: &CommandRegistry,
    numbers: NumberSyntax,
    config: tcl_lexer::LexerConfig,
) -> Result<String, String> {
    let references = variable_references(&body.text, config);
    // The occurrences come from the whole body text, so the expression
    // positions have to as well: `puts [expr {$n eq "abc"}]` puts its operand
    // one level below the body's own command, and substituting a bareword
    // there would make `expr` read it as a function name.
    let expr_ranges: Vec<(usize, usize)> = std::iter::once(&body.command)
        .chain(nested)
        .flat_map(|command| expr_argument_ranges(command, registry))
        .collect();
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    for binding in bindings {
        let occurrences: Vec<&(String, usize, usize)> = references
            .iter()
            .filter(|(name, _, _)| *name == binding.name)
            .collect();
        if occurrences.is_empty() {
            continue;
        }
        if occurrences.len() > 1 && binding.evaluation_is_observable {
            return Err(format!(
                "'{}' is used {} times in the body but its argument is evaluated \
                 at run time — inlining would evaluate it {} times instead of once",
                binding.name,
                occurrences.len(),
                occurrences.len()
            ));
        }
        if !is_plain_word(&binding.value) {
            return Err(format!(
                "'{}' is bound to `{}`, which is not a plain word — writing it \
                 into the body would change how the surrounding word is parsed",
                binding.name, binding.value
            ));
        }
        for (_, start, end) in occurrences {
            // An `expr` operand is a different language: a bare word there is
            // a function name or an error, not the string it spells.  The
            // positions come from the registry's `ArgRole::Expr`, so this
            // holds for every expression-taking command, not just `expr`.
            if expr_ranges
                .iter()
                .any(|(from, to)| *start >= *from && *end <= *to)
                && !is_expr_literal(&binding.value, numbers)
            {
                return Err(format!(
                    "'{}' is used as an expression operand and is bound to `{}`, \
                     which is not a number — `expr` reads a bare word as a \
                     function name, not as the string it spells",
                    binding.name, binding.value
                ));
            }
            replacements.push((*start, *end, binding.value.clone()));
        }
    }
    let mut out = body.text.clone();
    replacements.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, value) in replacements {
        out.replace_range(start..end, &value);
    }
    Ok(out)
}

/// The byte ranges of `command`'s expression-role arguments, within the body
/// text the command was segmented from.
///
/// Read off the registry's [`ArgRole::Expr`], so `expr`, `if`, `while`, and
/// `for`'s condition are all covered without this module naming any of them.
fn expr_argument_ranges(
    command: &SegmentedCommand,
    registry: &CommandRegistry,
) -> Vec<(usize, usize)> {
    let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
    registry
        .arg_indices_for_role(command.name(), &args, ArgRole::Expr)
        .into_iter()
        .filter_map(|index| {
            // `arg_indices_for_role` is 0-based over the post-name arguments;
            // the representative argv token sits one further along.
            let token = command.argv.get(index + 1)?;
            Some((token.span.start() as usize, token.span.end() as usize))
        })
        .collect()
}

/// `(name, start, end)` for every `$name` / `${name}` reference in `text`,
/// where `start..end` covers the whole reference including the `$` and any
/// braces.
///
/// Matching whole references rather than doing a `str::replace` is what keeps
/// `$nn` intact when the parameter is `n`, and stops a `$name` embedded in a
/// longer token being half-rewritten.
/// Every `$name` / `${name}` reference in `text`, with the byte span of the
/// whole reference — the span this transform rewrites, so it must be the
/// span the document's own release would parse.
fn variable_references(text: &str, config: tcl_lexer::LexerConfig) -> Vec<(String, usize, usize)> {
    super::variable_reference_spans(text, config)
}

/// `true` when `value` can be written into any Tcl word position verbatim
/// and still denote itself.
///
/// The permitted set is the characters that carry no meaning to the parser in
/// any context: no whitespace (which would split the word), and none of
/// `$ [ ] { } " \ ; #` (substitution, grouping, quoting, command separation,
/// and comment introduction).  An empty value is excluded too — it needs
/// quoting to survive as a word at all.
fn is_plain_word(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '$' | '[' | ']' | '{' | '}' | '"' | '\\' | ';' | '#' | '(' | ')'
                )
        })
}

/// `true` when the whole of `value` is a numeric literal `expr` reads as
/// itself, under `numbers` — the numeric-literal grammar of the dialect the
/// document was analysed under.
///
/// `expr` treats a bare non-numeric word as a function name (or an error), so
/// only a value `expr` parses as a number can replace a variable reference in
/// an expression operand.  The test is therefore exactly the one C's
/// `ParseLexeme` makes before classifying an `expr` lexeme as a `NUMBER`, and
/// runs through the one shared numeral facility: a private recogniser here
/// accepted any alphanumeric run after a radix prefix, so `0xZZZ`, `0b999`, and
/// `0o8` all passed as numbers and the refactor spliced them into an `expr`
/// operand — turning a working script into a runtime error.
fn is_expr_literal(value: &str, numbers: NumberSyntax) -> bool {
    tcl_syntax::number::is_whole_number(value, numbers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    /// Run the transform at the first occurrence of `needle` in `src`, with the
    /// document analysed under `dialect`.
    fn at_dialect(
        src: &str,
        needle: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Option<Refactoring> {
        let registry = super::super::test_registry();
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(src, dialect.name).clone();
        let cursor = u32::try_from(src.find(needle).expect("needle in source")).unwrap() + 1;
        inline_proc(src, cursor, &analysis, &registry)
    }

    /// Run the transform at the first occurrence of `needle` in `src`.
    fn at(src: &str, needle: &str) -> Option<Refactoring> {
        at_dialect(
            src,
            needle,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
    }

    /// The rewritten document, or the refusal reason, under `dialect`.
    fn outcome_for(
        src: &str,
        needle: &str,
        dialect: &'static tcl_dialect::DialectProfile,
    ) -> Result<String, String> {
        let refactoring = at_dialect(src, needle, dialect).expect("a call to inline");
        match &refactoring.disabled {
            Some(reason) => Err(reason.clone()),
            None => Ok(refactoring.apply(src)),
        }
    }

    /// The rewritten document, or the refusal reason.
    fn outcome(src: &str, needle: &str) -> Result<String, String> {
        outcome_for(
            src,
            needle,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        )
    }

    /// Oracle, all tclsh 8.4 to 9.1: `puts [g]` at the top level is
    /// `invalid command name "g"`.
    #[test]
    fn fp_refuses_a_command_of_the_procedures_own_namespace() {
        let namespace = "namespace eval a {\n    proc g {} {return g}\n";
        let source = format!("{namespace}    proc f {{}} {{ puts [g] }}\n}}\na::f\n");
        assert!(outcome(&source, "a::f\n").unwrap_err().contains("'g'"));
        let source = format!("{namespace}    proc f {{}} {{ puts g }}\n}}\na::f\n");
        assert!(outcome(&source, "a::f\n").unwrap().ends_with("\nputs g\n"));
        let source = "proc g {} {return g}\nproc ::a::f {} { puts [g] }\na::f\n";
        assert!(outcome(source, "a::f\n").unwrap().ends_with("\nputs [g]\n"));
    }

    /// Oracle, tclsh 8.6 to 9.1: each prints `g` with the text around it from
    /// `a::f`, and fails with `invalid command name "g"` at the top level.
    #[test]
    fn fp_refuses_a_foreign_command_with_text_right_after_it() {
        for body in [
            "puts [g]$x",
            "puts [g]x",
            "puts \"<[g]>\"",
            "if {$x} {puts \"<[g]>\"}",
            "puts [expr {\"[g]a\" eq \"ga\"}]",
            "catch {puts [g]b}",
            "puts [string length [g]]$x",
        ] {
            let source = format!(
                "namespace eval a {{\n    proc g {{}} {{return g}}\n    \
                 proc f {{x}} {{ {body} }}\n}}\na::f 1\n"
            );
            let reason = outcome(&source, "a::f 1\n").unwrap_err();
            assert!(reason.contains("'g'"), "{body}: {reason}");
        }
    }

    /// Oracle, tclsh 8.6 to 9.1: each body works in `::a` and fails or gives
    /// another result at the top level.
    #[test]
    fn fp_refuses_every_other_name_that_starts_from_the_namespace() {
        let home = "namespace eval a {\n    proc g args {return ag}\n    \
                    proc {g\"x} {} {return ok}\n    \
                    proc cmp {a b} {string compare $a $b}\n    \
                    namespace eval tcl::mathfunc {proc sq x {expr {$x * $x}}}\n    \
                    namespace eval sub {variable w 3; variable arr; array set arr {k 1}}\n    \
                    oo::class create K0 {}\n";
        for (body, name) in [
            ("puts [K0 new]", "K0"),
            ("K0 create o", "K0"),
            ("puts [namespace code g]", "g"),
            ("puts $sub::w", "sub::w"),
            ("puts [set sub::w]", "sub::w"),
            ("puts [array names sub::arr]", "sub::arr"),
            ("puts [lsort -command cmp {b a}]", "cmp"),
            ("puts [coroutine co g]", "g"),
            ("puts [coroutine co puts 1]", "coroutine"),
            ("puts [oo::object create ob]", "oo::object"),
            ("puts [info class instances K0]", "K0"),
            ("puts [expr {sq(3)}]", "sq"),
            ("puts [g\"x]", "g\"x"),
            ("{*}g 1", "g"),
            ("puts [{*}g 1]", "g"),
            ("catch g", "g"),
            ("puts [subst {[g]}]", "g"),
            ("unknown_here {puts [g]}", "g"),
        ] {
            let source = format!("{home}    proc f {{}} {{\n{body}\n}}\n}}\na::f\n");
            let reason = outcome(&source, "a::f\n").unwrap_err();
            assert!(reason.contains(&format!("'{name}'")), "{body}: {reason}");
        }
        for body in [
            "puts {proc}",
            "puts \"proc\"",
            "puts {namespace is a word}",
            "puts \"info commands\"",
            "puts {g}",
            "puts \"g is\"",
            "puts [lsort {b a}]",
            "puts [expr {abs(-3)}]",
            "puts $::a::sub::w",
        ] {
            let source = format!("{home}    proc f {{}} {{\n{body}\n}}\n}}\na::f\n");
            let result = outcome(&source, "a::f\n").unwrap();
            assert!(result.ends_with(&format!("}}\n{body}\n")), "{result}");
        }
    }

    /// Oracle, tclsh 8.6 to 9.1: `::a::f` prints `::a`, `::a::g` and `::a::b`
    /// and defines `::a::h`; at the top level each uses `::`.
    #[test]
    fn fp_refuses_a_command_that_works_in_the_current_namespace() {
        for (body, head) in [
            ("puts [namespace current]", "namespace"),
            ("puts \"<[namespace current]>\"", "namespace"),
            ("puts [namespace which g]", "namespace"),
            ("namespace eval b {puts [namespace current]}", "namespace"),
            ("if {1} {puts [namespace current]}", "namespace"),
            ("proc h {} {puts h}", "proc"),
            ("puts [info commands g]", "info"),
            ("{*}{g 1}", "g 1"),
            ("puts [{*}[list g 1]]", "[list g 1]"),
            ("puts [subst \"\\[g\\]\"]", "subst"),
        ] {
            let source = format!("proc ::a::f {{}} {{ {body} }}\na::f\n");
            let reason = outcome(&source, "a::f\n").unwrap_err();
            assert!(reason.contains(&format!("'{head}'")), "{body}: {reason}");
            let source = format!("proc f {{}} {{ {body} }}\nf\n");
            assert!(outcome(&source, "f\n").is_ok(), "{body}");
        }
        for (body, call) in [
            ("puts [string length $x]", "abc"),
            ("puts [info exists ::q]$x", "1"),
            ("time {puts $x}", "1"),
        ] {
            let source = format!("proc ::a::f {{x}} {{ {body} }}\na::f {call}\n");
            assert!(
                outcome(&source, &format!("a::f {call}\n")).is_ok(),
                "{body}"
            );
        }
    }

    // -- FP: a body's nested statements are guarded like its top level ----

    /// The body is one command, but that command carries a script. A `set`
    /// inside it lands in the caller's frame just as a top-level one would.
    ///
    /// Oracle (tclsh 8.6.18 and 9.0.4 alike): `total` is 99 after the call in
    /// the original and 0 if the body is inlined, so the extraction is refused.
    #[test]
    fn fp_refuses_a_write_nested_in_a_body() {
        let src =
            "proc reset {} {\n    if {1} {\n        set total 0\n    }\n}\nset total 99\nreset\n";
        let reason = outcome(src, "reset\n").unwrap_err();
        assert!(reason.contains("assigns a variable"), "{reason}");
    }

    /// The pre-existing conservative guard must still see a write in the
    /// first word when `expr` concatenates further literal or dynamic words.
    #[test]
    fn inline_proc_keeps_the_multiword_expression_write_guard() {
        for (src, call) in [
            (
                "proc bump {} {expr {[incr total]} + 1}\nset total 10\nbump\n",
                "bump\n",
            ),
            (
                "proc bump {op} {expr {[incr total]} $op 1}\nset total 10\nbump +\n",
                "bump +\n",
            ),
            // Even an invalid joined expression had this conservative guard.
            (
                "proc bump {} {expr {[incr total]} bad}\nset total 10\nbump\n",
                "bump\n",
            ),
        ] {
            let reason = outcome(src, call).unwrap_err();
            assert!(reason.contains("assigns a variable"), "{src:?}: {reason}");
        }
    }

    /// `expr` joins its words before it parses them, so a frame-sensitive
    /// command split across words or held in a later word still runs.
    ///
    /// Oracle (tclsh 8.4–9.1): each procedure returns 1, and each inlined
    /// expression returns 0 at the top level.
    #[test]
    fn inline_proc_refuses_a_frame_sensitive_command_in_a_multiword_expression() {
        for (body, why) in [
            ("info level", "acts on the call frame"),
            ("puts [info level]", "acts on the call frame"),
            ("expr {[info level]}", "acts on the call frame"),
            ("expr {[info} {level]}", "joins several words"),
            ("expr 0 + {[info level]}", "joins several words"),
        ] {
            let src = format!("proc lvl {{}} {{{body}}}\nlvl\n");
            let reason = outcome(&src, "lvl\n").unwrap_err();
            assert!(reason.contains(why), "{body}: {reason}");
        }
    }

    /// #3170. Oracle (tclsh 8.5–9.1): called from a proc, `info level` prints
    /// 3 in the lambda and in the namespace script, and 2 once inlined.
    #[test]
    fn inline_proc_refuses_frame_introspection_in_a_script_with_its_own_frame() {
        for body in [
            "puts [apply {{} {info level}}]",
            "puts [namespace eval ::ns {info level}]",
            "puts [apply {{} {if 1 {info level}}}]",
            "puts [apply {{} {apply {{} {info level}}}}]",
        ] {
            let src = format!("proc f {{a}} {{\n    {body}\n}}\nproc g {{}} {{\n    f 1\n}}\ng\n");
            let reason = outcome(&src, "f 1\n").unwrap_err();
            assert!(reason.contains("frames above it"), "{body}: {reason}");
        }
        let src = "proc f {a} {\n    puts [apply {{} {return hi}}]\n}\nf 1\n";
        assert!(outcome(src, "f 1\n").is_ok());
    }

    /// A loop's own binding leaks exactly as an assignment does, and it is a
    /// `LoopVarList` word rather than a `VarWrite` one.
    ///
    /// Oracle: `n` keeps its old value after the call and holds 3 if the body
    /// is inlined.
    #[test]
    fn fp_refuses_a_loop_binding_in_the_body() {
        let src = "proc show {} {\n    foreach n {1 2 3} {\n        puts $n\n    }\n}\nshow\n";
        let reason = outcome(src, "show\n").unwrap_err();
        assert!(reason.contains("on every iteration"), "{reason}");
    }

    /// Oracle: `m` still holds 1 after the call, and `a` if the body is inlined.
    #[test]
    fn fp_refuses_the_captures_of_a_switch() {
        let src =
            "proc show {x} {\n    switch -regexp -matchvar m -- $x {a {puts $m}}\n}\nshow abc\n";
        let reason = outcome(src, "show abc").unwrap_err();
        assert!(reason.contains("assigns a variable"), "{reason}");
    }

    /// A frame-sensitive command one level down is still frame-bound: a
    /// `return` inside an `if` body would return from the *caller* once
    /// inlined.
    #[test]
    fn fp_refuses_a_frame_sensitive_command_nested_in_a_body() {
        let src = "proc grab {} {\n    if {1} {\n        global config\n    }\n}\ngrab\n";
        let reason = outcome(src, "grab\n").unwrap_err();
        assert!(reason.contains("acts on the call frame"), "{reason}");
    }

    /// An expression operand one level below the body's own command is still
    /// an expression operand.
    ///
    /// Oracle: `check abc` prints 1, while `puts [expr {abc eq "abc"}]` fails
    /// with `invalid bareword "abc"` on tclsh 8.6.18 and 9.0.4.
    #[test]
    fn fp_refuses_a_bareword_bound_to_a_nested_expression_operand() {
        let src = "proc check {n} {\n    puts [expr {$n eq \"abc\"}]\n}\ncheck abc\n";
        let reason = outcome(src, "check abc").unwrap_err();
        assert!(reason.contains("expression operand"), "{reason}");
    }

    // -- TP: binding is performed and the result is correct ---------------

    #[test]
    fn tp_inlines_a_literal_argument() {
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble 5\n";
        assert_eq!(
            outcome(src, "double 5").unwrap(),
            "proc double {x} {\n    expr {$x * 2}\n}\nexpr {5 * 2}\n"
        );
    }

    #[test]
    fn tp_binds_a_declared_default_when_the_call_omits_the_argument() {
        // C Tcl 9.0.3 prints `hello world` for the original.  The old textual
        // splice emitted `puts $name`, which errors on an unset variable.
        let src = "proc greet {{name world}} {\n    puts $name\n}\ngreet\n";
        assert_eq!(
            outcome(src, "greet\n").unwrap(),
            "proc greet {{name world}} {\n    puts $name\n}\nputs world\n"
        );
    }

    #[test]
    fn tp_a_written_argument_overrides_the_default() {
        let src = "proc greet {{name world}} {\n    puts $name\n}\ngreet there\n";
        assert_eq!(
            outcome(src, "greet there").unwrap(),
            "proc greet {{name world}} {\n    puts $name\n}\nputs there\n"
        );
    }

    #[test]
    fn tp_repeated_parameter_use_is_fine_for_a_literal() {
        let src = "proc sq {n} {\n    expr {$n * $n}\n}\nsq 7\n";
        assert_eq!(
            outcome(src, "sq 7").unwrap(),
            "proc sq {n} {\n    expr {$n * $n}\n}\nexpr {7 * 7}\n"
        );
    }

    #[test]
    fn tp_an_unread_args_tail_does_not_block_inlining() {
        let src = "proc shout {word args} {\n    puts $word\n}\nshout hi extra\n";
        assert_eq!(
            outcome(src, "shout hi").unwrap(),
            "proc shout {word args} {\n    puts $word\n}\nputs hi\n"
        );
    }

    #[test]
    fn tp_a_prefix_sharing_parameter_name_is_not_corrupted() {
        // `$nn` must survive when the parameter is `n`.
        let src = "proc f {n} {\n    puts $n$nn\n}\nf 1\n";
        let result = outcome(src, "f 1\n").unwrap();
        assert!(result.ends_with("puts 1$nn\n"), "{result}");
    }

    // FP: refusals that keep behaviour.

    #[test]
    fn fp_refuses_a_braced_argument_whose_value_is_not_a_plain_word() {
        // Original prints `hello a b`; the
        // textual splice emitted `puts "hello {a b}"`, printing the braces.
        let src = "proc greet {name} {\n    puts \"hello $name\"\n}\ngreet {a b}\n";
        let reason = outcome(src, "greet {a b}").unwrap_err();
        assert!(reason.contains("plain word"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_substituted_argument() {
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble $n\n";
        let reason = outcome(src, "double $n").unwrap_err();
        assert!(reason.contains("substituted at run time"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_non_numeric_value_in_an_expression_operand() {
        // `expr {abc * 2}` reads `abc` as a function name, not the string.
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble abc\n";
        let reason = outcome(src, "double abc").unwrap_err();
        assert!(reason.contains("not a number"), "{reason}");
    }

    #[test]
    fn fp_refuses_too_few_arguments() {
        let src = "proc pair {a b} {\n    puts $a$b\n}\npair 1\n";
        let reason = outcome(src, "pair 1\n").unwrap_err();
        assert!(reason.contains("wrong # args"), "{reason}");
    }

    #[test]
    fn fp_refuses_too_many_arguments() {
        let src = "proc one {a} {\n    puts $a\n}\none 1 2\n";
        let reason = outcome(src, "one 1 2").unwrap_err();
        assert!(reason.contains("wrong # args"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_body_that_reads_args() {
        let src = "proc all {args} {\n    puts $args\n}\nall 1 2\n";
        let reason = outcome(src, "all 1 2").unwrap_err();
        assert!(reason.contains("list"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_body_that_assigns_a_variable() {
        // `total` would survive in the caller and clobber a same-named one.
        let src = "proc reset {} {\n    set total 0\n}\nreset\n";
        let reason = outcome(src, "reset\n").unwrap_err();
        assert!(reason.contains("assigns a variable"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_body_using_upvar() {
        let src = "proc bind {name} {\n    upvar 1 $name local\n}\nbind x\n";
        let reason = outcome(src, "bind x\n").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_body_using_return() {
        let src = "proc answer {} {\n    return 42\n}\nanswer\n";
        let reason = outcome(src, "answer\n").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_body_using_global() {
        let src = "proc grab {} {\n    global config\n}\ngrab\n";
        let reason = outcome(src, "grab\n").unwrap_err();
        assert!(reason.contains("call frame"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_multi_command_body() {
        let src = "proc two {} {\n    puts a\n    puts b\n}\ntwo\n";
        let reason = outcome(src, "two\n").unwrap_err();
        assert!(reason.contains("commands"), "{reason}");
    }

    /// Oracle (tclsh 8.4–9.1): `p 3` prints 3; the text of the body prints `$x`.
    #[test]
    fn fp_refuses_a_body_outside_braces() {
        for body in ["\"puts \\$x\"", "puts\\ \\$x"] {
            let src = format!("proc p {{x}} {body}\np 3\n");
            let reason = outcome(&src, "p 3").unwrap_err();
            assert!(reason.contains("braces"), "{body}: {reason}");
        }
    }

    #[test]
    fn fp_refuses_an_empty_body() {
        let src = "proc nothing {} {}\nnothing\n";
        let reason = outcome(src, "nothing\n").unwrap_err();
        assert!(reason.contains("empty"), "{reason}");
    }

    #[test]
    fn fp_refuses_a_computed_parameter_list() {
        let src = "proc makeargs {} {return {a b}}\nproc p [makeargs] {\n    puts $a\n}\np 1 2\n";
        let reason = outcome(src, "p 1 2").unwrap_err();
        assert!(reason.contains("computed"), "{reason}");
    }

    // TN: nothing to offer.

    #[test]
    fn tn_no_action_on_a_builtin_call() {
        assert!(at("puts hello\n", "puts").is_none());
    }

    #[test]
    fn tn_no_action_on_an_unresolvable_head() {
        assert!(at("frobnicate 1\n", "frobnicate").is_none());
    }

    #[test]
    fn tn_no_action_outside_any_command() {
        assert!(at("\n\n", "\n").is_none());
    }

    // Unit-level predicates.

    #[test]
    fn plain_word_rejects_every_parser_significant_character() {
        assert!(is_plain_word("abc"));
        assert!(is_plain_word("1.5"));
        assert!(is_plain_word("a-b_c.d/e"));
        assert!(!is_plain_word(""));
        for value in ["a b", "a$b", "a[b", "a{b", "a\"b", "a\\b", "a;b", "a#b"] {
            assert!(!is_plain_word(value), "{value} must not be a plain word");
        }
    }

    #[test]
    fn expr_literal_accepts_what_expr_parses_as_a_number() {
        let n = NumberSyntax::Tcl90;
        for value in ["0", "42", "-7", "+7", "1.5", "1e3", "0xff", "0b1010"] {
            assert!(is_expr_literal(value, n), "{value} is a number");
        }
        for value in ["abc", "", "-", "1a2"] {
            assert!(!is_expr_literal(value, n), "{value} is not a number");
        }
    }

    /// The bug the shared numeral facility fixes: the old recogniser accepted
    /// any *alphanumeric* run after a radix prefix, so `0xZZZ` / `0b999` /
    /// `0o8` passed as numbers.  Splicing one of those into an `expr` operand
    /// turns a working script into a runtime error — `expr` reads a
    /// non-numeric bareword as a function name.
    #[test]
    fn expr_literal_rejects_radix_invalid_digits() {
        for syntax in [
            NumberSyntax::Tcl84,
            NumberSyntax::Tcl85,
            NumberSyntax::Tcl90,
        ] {
            for value in ["0xZZZ", "0b999", "0o8", "0b2", "0x", "0x_", "--5", "+-5"] {
                assert!(
                    !is_expr_literal(value, syntax),
                    "{value} is not a number under {syntax:?}"
                );
            }
        }
    }

    /// A radix prefix only exists from the release that added it: `0o`/`0b`
    /// from 8.5, `0d` from 9.0, `_` digit separators from 9.0.  Before that the
    /// word is a bareword, which `expr` would read as a function name.
    #[test]
    fn expr_literal_gates_radix_prefixes_on_the_release() {
        for syntax in [NumberSyntax::Tcl85, NumberSyntax::Tcl90] {
            assert!(is_expr_literal("0o17", syntax), "{syntax:?}");
        }
        assert!(!is_expr_literal("0o17", NumberSyntax::Tcl84));
        assert!(is_expr_literal("0d99", NumberSyntax::Tcl90));
        assert!(is_expr_literal("1_000", NumberSyntax::Tcl90));
        for syntax in [NumberSyntax::Tcl84, NumberSyntax::Tcl85] {
            assert!(!is_expr_literal("0d99", syntax), "{syntax:?}");
            assert!(!is_expr_literal("1_000", syntax), "{syntax:?}");
        }
    }

    /// End-to-end: the dialect the document was analysed under decides whether
    /// an `0o17` argument may be substituted into an `expr` operand.
    #[test]
    fn fp_refuses_a_radix_prefix_the_target_release_lacks() {
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble 0o17\n";
        assert_eq!(
            outcome_for(
                src,
                "double 0o17",
                tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile()
            )
            .unwrap(),
            "proc double {x} {\n    expr {$x * 2}\n}\nexpr {0o17 * 2}\n"
        );
        let reason = outcome_for(
            src,
            "double 0o17",
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        )
        .unwrap_err();
        assert!(reason.contains("not a number"), "{reason}");
    }

    /// The bug end-to-end: `0xZZZ` is not a number in any release, so the
    /// refactor must refuse rather than emit `expr {0xZZZ * 2}`.
    #[test]
    fn fp_refuses_radix_invalid_digits_in_an_expr_operand() {
        let src = "proc double {x} {\n    expr {$x * 2}\n}\ndouble 0xZZZ\n";
        let reason = outcome(src, "double 0xZZZ").unwrap_err();
        assert!(reason.contains("not a number"), "{reason}");
    }

    #[test]
    fn variable_references_finds_whole_names_only() {
        let found = variable_references(
            "puts $n$nn ${n}x",
            tcl_lexer::LexerConfig::for_dialect("tcl9.0"),
        );
        let names: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
        assert_eq!(names, vec!["n", "nn", "n"]);
    }

    /// Inline-proc **rewrites** each reference's own byte
    /// span, so the span must be the one the document's release parses. On a
    /// 9.x document `${a{b}c}` is one reference spanning all 8 bytes; on 8.x
    /// it ends at the first `}` and the trailing `c}` is word text that must
    /// survive the substitution untouched.
    ///
    /// Oracle: `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 and `EIGHTc}` on
    /// 8.6.16.
    #[test]
    fn variable_reference_spans_follow_the_documents_release() {
        let text = "puts ${a{b}c}";
        let nine = variable_references(text, tcl_lexer::LexerConfig::for_dialect("tcl9.0"));
        assert_eq!(nine.len(), 1, "{nine:?}");
        assert_eq!(nine[0].0, "a{b}c");
        // `$` at 5 through the closing `}` at 12 inclusive.
        assert_eq!((nine[0].1, nine[0].2), (5, 13));

        let eight = variable_references(text, tcl_lexer::LexerConfig::for_dialect("tcl8.6"));
        assert_eq!(eight.len(), 1, "{eight:?}");
        assert_eq!(eight[0].0, "a{b");
        // The reference stops before `c}`, which stays ordinary word text.
        assert_eq!((eight[0].1, eight[0].2), (5, 11));
        assert_eq!(&text[eight[0].2..], "c}");
    }
}
