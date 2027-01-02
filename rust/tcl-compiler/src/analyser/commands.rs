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

//! Central command dispatch.
//!
//! Walks one segmented Tcl command and routes it through the
//! per-command handlers. Which handler family owns a command form is
//! registry data — the [`tcl_registry::hooks::AnalyserHookId`] stamped
//! on its `CommandSpec` / `SubCommand` — so the dispatch is a single
//! typed `match` ([`Analyser::dispatch_analyser_hook`]); adding a new
//! handler means adding a hook variant and stamping the spec.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use tcl_core_types::DiagCode;
use tcl_lexer::{Lexer, LexerConfig, SourceMap, Span, Token, TokenType};
use tcl_registry::{AppendedArity, ArgRole, CaseListSpec, CommandRegistry};

use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::parsing::syntax::descend::{descend_token, written_body_arguments};
use crate::parsing::syntax::segment::segments_from_tree;
use crate::segmenter::{CaseListClauses, SegmentedCommand};
use crate::signature_scan::command_prefix::CommandPrefixWords;
use crate::value_transfer::{LiteralSelection, WordForm, literal_selection_with_list};

use super::diagnostics::BodyPosition;
use super::state::{Analyser, InterpEventKind, InterpreterExecution, PendingInstanceCreation};
use super::types::{CodeFix, InstanceCommandBinding, Severity};

/// A command head collected from a `[...]` substitution / expression scan,
/// ready to push as a `command_invocations` entry:
/// `(name, head-span, argc, callback_arity, ensemble_subcommand_candidate,
/// command_end)`.
/// `argc` is the nested call's statically-known argument count (`None` when
/// `{*}`-expanded); `callback_arity` is `Some` only for an
/// `ArgRole::CommandPrefix` callback head (so the callback arity check runs)
/// and `None` for an ordinary call head. `ensemble_subcommand_candidate` is
/// the content span of the head's first argument when that is a literal word,
/// recorded as [`SignatureCommandInvocation::subcommand_word`].
///
/// [`SignatureCommandInvocation::subcommand_word`]: crate::signature_scan::types::SignatureCommandInvocation::subcommand_word
type CollectedHead = (
    String,
    Span,
    Option<usize>,
    Option<AppendedArity>,
    Option<Span>,
    Option<u32>,
);

/// Maximum nested-body recursion depth for [`Analyser::analyse_body`].
/// `analyse_body` ↔ `process_command` ↔ `dispatch_body_arguments`
/// recurse one frame group per braced-body nesting level; generated /
/// minified Tcl and machine-emitted iRules can nest deeply enough to
/// overflow the stack — an uncatchable SIGABRT that crashes the LSP
/// diagnostics worker and the `tcl diag` / `lint` / `validate` CLIs. At
/// the cap we stop descending into further nested bodies (the diagnostics
/// already collected stand); no real source nests anywhere near this.
///
/// The number itself is [`crate::depth_guard::MAX_SOURCE_NEST_DEPTH`],
/// derived there from a stack budget and a measured per-level cost rather
/// than picked to match a convention.
const MAX_BODY_DEPTH: tcl_core_types::RecursionLimit = crate::depth_guard::MAX_SOURCE_NEST_DEPTH;

/// The borrowed word-level view of one command, threaded into the
/// dispatch-site diagnostic emitter ([`Analyser::emit_dispatch_site_diagnostics`]).
/// Bundling these co-varying slices keeps the emitter under the argument
/// limit; it destructures them back into locals so the per-code emitter
/// calls read unchanged.
struct DispatchSite<'a> {
    cmd_name: &'a str,
    args: &'a [String],
    arg_tokens: &'a [Token],
    arg_single: &'a [bool],
    arg_expand_in: &'a [bool],
    cmd_tok: Token,
    scope_path: &'a [usize],
    /// This command's words are pre-substituted `list` elements — see
    /// [`super::state::AnalyserState::presubstituted_args`].  A `$word` here
    /// was replaced by its value while the *building* frame ran, before the
    /// script existed, so it is not the written-source shape any
    /// substitution-vs-literal check is about.
    presubstituted_args: bool,
}

/// Bundled arguments for [`Analyser::record_var_or_cmd_command_site`] — the
/// command-head token plus the co-varying slices `process_command` and its
/// nested-substitution twin already have in hand.  Keeps the recorder under
/// the argument-count limit; it destructures them back into locals so the
/// body reads unchanged.  Every field is a reference or `Token` (itself
/// `Copy`), so the bundle is `Copy` too — passed by value, no
/// `needless_pass_by_value` lint to work around.
#[derive(Clone, Copy)]
struct VarOrCmdSite<'a> {
    cmd_name: &'a str,
    cmd_tok: Token,
    head_expanded: bool,
    args: &'a [String],
    arg_tokens: &'a [Token],
    arg_expand: &'a [bool],
    scope_path: &'a [usize],
}

/// Bundled arguments for [`Analyser::record_bareword_dispatch_site`] — the
/// `Esc`-head slice of [`VarOrCmdSite`], destructured back into locals in
/// the body.  `Copy` for the same reason [`VarOrCmdSite`] is: every field is
/// a reference or a `Copy` `Token`, so it passes by value with no
/// `needless_pass_by_value` lint to work around.
#[derive(Clone, Copy)]
struct BarewordDispatch<'a> {
    cmd_name: &'a str,
    cmd_tok: Token,
    args: &'a [String],
    method_span: Option<tcl_lexer::Span>,
    in_method: bool,
    arg_expand: &'a [bool],
    arg_tokens: &'a [Token],
}

/// The method word of an object call as written. An expanded first word keeps
/// its `{*}`, because only its elements at run time name a method.
fn dispatched_method_word(args: &[String], expanded: &[bool]) -> Option<String> {
    let word = args.first()?;
    Some(if expanded.first().copied().unwrap_or(false) {
        format!("{{*}}{word}")
    } else {
        word.clone()
    })
}

/// The words after a dispatch's method word, with their content spans
/// (opening delimiter trimmed, as for the method word).
fn dispatch_arg_words(args: &[String], arg_tokens: &[Token]) -> Vec<(String, tcl_lexer::Span)> {
    args.iter()
        .zip(arg_tokens)
        .skip(1)
        .map(|(text, t)| {
            let start = t.span.start() + u32::from(t.content_offset);
            (
                text.clone(),
                tcl_lexer::Span::new(start, t.span.end().max(start)),
            )
        })
        .collect()
}

/// A dispatched call's per-word source facts, parallel to its post-head
/// words.
#[derive(Clone, Copy)]
pub(super) struct WordFacts<'a> {
    /// Whether each word is a single token.
    pub(super) single: &'a [bool],
    /// Whether each word is a `{*}` expansion.
    pub(super) expanded: &'a [bool],
}

impl WordFacts<'_> {
    pub(super) fn are_literal(self, tokens: &[Token]) -> bool {
        tokens.len() == self.single.len()
            && !self.expanded.iter().any(|&expanded| expanded)
            && tokens.iter().zip(self.single).all(|(token, &single)| {
                crate::signature_scan::params::param_word_is_literal(token.kind, single)
            })
    }
}

/// Whether the nested command is in the substitution's command sequence or
/// in a script passed to one of those commands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NestedCommandRegion {
    Substitution,
    Expression,
    ScriptArgument,
    /// The command of a script that is one bare word or built with `list`. Its
    /// words are already checked where they are written.
    UnbracedScript,
}

struct NestedCommand {
    segment: SegmentedCommand,
    region: NestedCommandRegion,
    execution: InterpreterExecution,
    frame: Option<Rc<NestedFrame>>,
}

/// The frame a script written inside a substitution runs in, where that is
/// not the frame of the statement around it.
struct NestedFrame {
    parent: Option<Rc<Self>>,
    kind: NestedFrameKind,
    /// The script's own text. Two walks of one statement open one scope for it.
    script: Span,
}

enum NestedFrameKind {
    /// `namespace eval` and `namespace inscope`.
    Namespace {
        target: String,
        token: Token,
        single: bool,
    },
    /// `uplevel`, with its level word.
    Uplevel(String),
}

impl NestedFrame {
    /// The frame `name args…` gives the script at `script`, or `None` where the
    /// script runs in the frame of the command.
    fn of(
        registry: &CommandRegistry,
        name: &str,
        seg: &SegmentedCommand,
        script: Span,
        parent: Option<&Rc<Self>>,
    ) -> Option<Rc<Self>> {
        use tcl_registry::hooks::AnalyserHookId as Hook;

        let words = seg.args();
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        let kind = match registry.resolve_call(name, &args, None)?.analyser_hook? {
            Hook::NamespaceEval => NestedFrameKind::Namespace {
                target: words.get(1)?.clone(),
                token: *seg.arg_tokens().get(1)?,
                single: seg.arg_single_token().get(1).copied().unwrap_or(false),
            },
            Hook::Uplevel => match words {
                [_] => NestedFrameKind::Uplevel("1".to_owned()),
                [level, _] => NestedFrameKind::Uplevel(level.clone()),
                _ => NestedFrameKind::Uplevel(
                    uplevel_level(registry, name, &args).map(|(level, _)| level)?,
                ),
            },
            _ => return None,
        };
        Some(Rc::new(Self {
            parent: parent.cloned(),
            kind,
            script,
        }))
    }
}

type NestedSegments = Arc<[SegmentedCommand]>;

/// The invocation and diagnostic walks share the same positioned child
/// segments while processing one command.
#[derive(Default)]
struct NestedSyntax {
    segments: RefCell<HashMap<Token, NestedSegments>>,
    case_lists: RefCell<HashMap<Token, Arc<CaseListClauses>>>,
    concatenated_scripts: RefCell<HashMap<Span, Option<NestedSegments>>>,
    /// The scope opened for each [`NestedFrame`], by its script.
    frame_scopes: RefCell<HashMap<Span, Vec<usize>>>,
}

impl NestedSyntax {
    fn segments(&self, sm: &SourceMap<'_>, token: Token, config: LexerConfig) -> NestedSegments {
        Arc::clone(self.segments.borrow_mut().entry(token).or_insert_with(|| {
            let descended = descend_token(sm, token, config);
            segments_from_tree(descended.tree(), sm).into()
        }))
    }

    fn case_list(
        &self,
        sm: &SourceMap<'_>,
        text: &str,
        token: Token,
        case: &CaseListSpec,
        config: LexerConfig,
    ) -> Arc<CaseListClauses> {
        Arc::clone(
            self.case_lists
                .borrow_mut()
                .entry(token)
                .or_insert_with(|| {
                    Arc::new(crate::segmenter::read_case_list_clauses(
                        sm.source(),
                        text,
                        token,
                        case,
                        config,
                    ))
                }),
        )
    }

    fn concatenated_script(
        &self,
        sm: &SourceMap<'_>,
        seg: &SegmentedCommand,
        first: usize,
        config: LexerConfig,
    ) -> Option<NestedSegments> {
        let words = seg.texts.get(first + 1..)?;
        let tokens = seg.arg_tokens().get(first..)?;
        let span = Span::new(tokens.first()?.span.start(), tokens.last()?.span.end());
        self.concatenated_scripts
            .borrow_mut()
            .entry(span)
            .or_insert_with(|| {
                let (script, span) =
                    super::utils::concat_script_window(words, tokens, sm.source())?;
                let segments = crate::segmenter::segment_commands_with_offset_and_config(
                    &script,
                    span.start(),
                    config,
                );
                // Padding preserves separators. A script word spanning two
                // source arguments can instead include those spaces as data.
                let mut source_words = tokens.iter().peekable();
                for word in segments.iter().flat_map(|command| &command.argv) {
                    while source_words
                        .peek()
                        .is_some_and(|source| source.span.end() <= word.span.start())
                    {
                        source_words.next();
                    }
                    let source = source_words.peek()?;
                    if word.span.start() < source.span.start()
                        || word.span.end() > source.span.end()
                    {
                        return None;
                    }
                }
                Some(segments.into())
            })
            .clone()
    }
}

struct NestedHeads<'a> {
    heads: Vec<(CollectedHead, Option<Rc<NestedFrame>>)>,
    expr_tokens: Vec<(Token, Option<Rc<NestedFrame>>)>,
    /// The frame of the script being walked.
    frame: Option<Rc<NestedFrame>>,
    /// Scripts whose errors a command turns into its result.
    caught: Vec<Span>,
    syntax: &'a NestedSyntax,
    bindings: &'a crate::realm::CommandBindingRealm,
}

impl<'a> NestedHeads<'a> {
    fn new(syntax: &'a NestedSyntax, bindings: &'a crate::realm::CommandBindingRealm) -> Self {
        Self {
            heads: Vec::new(),
            expr_tokens: Vec::new(),
            caught: Vec::new(),
            frame: None,
            syntax,
            bindings,
        }
    }

    fn push(&mut self, head: CollectedHead) {
        self.heads.push((head, self.frame.clone()));
    }

    fn push_expr(&mut self, token: Token) {
        self.expr_tokens.push((token, self.frame.clone()));
    }
}

struct NestedWalk<'a, 'src> {
    sm: &'a SourceMap<'src>,
    registry: Option<&'a CommandRegistry>,
    config: LexerConfig,
    syntax: &'a NestedSyntax,
    bindings: Option<&'a crate::realm::CommandBindingRealm>,
    frame: Option<Rc<NestedFrame>>,
}

impl NestedWalk<'_, '_> {
    /// This walk inside a script that runs in `frame`.
    fn within(&self, frame: Option<Rc<NestedFrame>>) -> Self {
        Self {
            sm: self.sm,
            registry: self.registry,
            config: self.config,
            syntax: self.syntax,
            bindings: self.bindings,
            frame: frame.or_else(|| self.frame.clone()),
        }
    }
}

/// One written command's post-head words, as W105 reads them.
#[derive(Clone, Copy)]
struct BodyWords<'a> {
    args: &'a [String],
    arg_tokens: &'a [Token],
    single: &'a [bool],
    fragments: &'a [Vec<crate::segmenter::WordFragment>],
    expanded: &'a [bool],
}

impl<'a> BodyWords<'a> {
    /// `args`, `arg_tokens`, `single` and `expanded` already exclude the head;
    /// `fragments` is the full per-word list, head first.
    fn after_head(
        args: &'a [String],
        arg_tokens: &'a [Token],
        single: &'a [bool],
        fragments: &'a [Vec<crate::segmenter::WordFragment>],
        expanded: &'a [bool],
    ) -> Self {
        Self {
            args,
            arg_tokens,
            single,
            fragments: fragments.get(1..).unwrap_or(&[]),
            expanded,
        }
    }
}

/// What the registry may read of one dispatched source word: an expansion
/// stays an expansion, a word that substitutes is computed, and a braced or
/// plain word is the literal it spells
/// ([`super::diagnostics::helpers::has_substitution`], the boundary the
/// analyser's other static-word checks draw).
fn source_invocation_word<'t>(
    text: &'t str,
    tok: Option<&Token>,
    expanded: bool,
) -> tcl_registry::InvocationWord<'t> {
    use tcl_registry::InvocationWord;
    if expanded {
        return InvocationWord::Expanded;
    }
    match tok {
        Some(tok)
            if tok.kind == TokenType::Str
                || !super::diagnostics::helpers::has_substitution(text, tok) =>
        {
            InvocationWord::Literal(text)
        }
        Some(_) => InvocationWord::Dynamic,
        None => InvocationWord::Opaque,
    }
}

/// The words of `text` when it is exactly one `[…]` command substitution,
/// each with whether it was braced, read as a Tcl list: a braced word is its
/// source text, so `[interp create {parent child}]` has the one path word
/// `parent child`, never the fragments `{parent` and `child}`. `None` when
/// `text` is not bracketed or its content is not a well-formed list — a
/// malformed tail (`[interp create good {child]`) is not rescued by a valid
/// prefix, which would read an incomplete edit as some other call.
pub(super) fn substitution_elements(text: &str) -> Option<Vec<(&str, bool)>> {
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    let mut words = Vec::new();
    let mut pos = 0usize;
    loop {
        match tcl_syntax::list::find_element(inner, pos) {
            Ok(Some(element)) => {
                words.push((inner.get(element.value.clone())?, element.braced));
                pos = element.next;
            }
            Ok(None) => return Some(words),
            Err(_) => return None,
        }
    }
}

/// A call's head and word facts, with the registry and context generations
/// a resolution over them borrows — owned here, so the resolution borrows
/// nothing of the walk and a consumer may mutate the analyser while it holds
/// one.
pub(super) struct SourceCall<'a> {
    registry: Arc<CommandRegistry>,
    context: Option<Arc<tcl_registry::model::ContextRegistry>>,
    head: &'a str,
    words: Vec<tcl_registry::InvocationWord<'a>>,
}

impl SourceCall<'_> {
    /// The call resolved under invariant I4, as the hook dispatch resolves
    /// heads: a carried context must prove the head, and selection proceeds
    /// at the context's authoring point; a harness walk with no context
    /// keeps the store selection. `None` when nothing resolves the head.
    pub(super) fn resolve(&self) -> Option<tcl_registry::ResolvedInvocation<'_, '_>> {
        tcl_registry::model::resolve_invocation_words_in_context(
            &self.registry,
            self.context
                .as_deref()
                .map(tcl_registry::model::ContextRegistry::context),
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal(self.head),
                &self.words,
            ),
        )
    }

    /// The variable cells the call may write, as the registry projects them.
    pub(super) fn variable_writes(&self) -> tcl_registry::VariableWriteProjection {
        self.registry
            .variable_write_projection(tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal(self.head),
                &self.words,
            ))
    }

    /// The variable cells the call destroys (`unset`), as the registry
    /// projects its name words, or none when it destroys nothing.
    pub(super) fn variable_destructions(&self) -> Option<tcl_registry::VariableReadProjection> {
        self.resolve()
            .is_some_and(|call| {
                call.semantics
                    .traits
                    .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
            })
            .then(|| {
                self.registry
                    .variable_read_projection(tcl_registry::InvocationWords::structured(
                        tcl_registry::InvocationWord::Literal(self.head),
                        &self.words,
                    ))
            })
    }

    /// The state transitions the call states, or none when it resolves no
    /// descriptor that declares any.
    pub(super) fn state_transitions(&self) -> tcl_registry::StateTransitions {
        self.resolve()
            .filter(|call| call.semantics.state_transitions.is_declared())
            .map_or_default(|call| call.state_transitions())
    }
}

/// One resolved analyser-hook dispatch: the hook the head resolved to, plus
/// the composed traits (`spec.traits | sub.traits`) and the first operand
/// position of the concrete spec / subcommand that stamped the hook.
///
/// Carrying them alongside the hook is what lets a handler ask a registry
/// question about *its own invocation* without re-fetching a spec by literal
/// name — see [`Analyser::resolve_analyser_hook_call`].
pub(super) struct ResolvedAnalyserHook {
    pub(super) hook: tcl_registry::hooks::AnalyserHookId,
    pub(super) traits: tcl_registry::Traits,
    argument_offset: usize,
}

/// Shared core registry standing in for [`Analyser::registry`] when a
/// handler runs outside an `analyse*` entry point (unit harnesses drive
/// handlers on a bare `Analyser::new()`, which never populates the
/// dialect-aware registry).  Built once; the core `tcl` pack carries
/// every stamped [`tcl_registry::hooks::AnalyserHookId`], so hook
/// resolution behaves identically to an analyse-time run.
///
/// Handed back as a handle so it composes with [`Analyser::registry`], which
/// is one: the two are alternatives at the same call site, so they need one
/// type. This one is never retired — the `OnceLock` holds it for the process,
/// which is right for a fixed core build with no pack content in it.
pub(super) fn fallback_registry() -> Arc<CommandRegistry> {
    static FALLBACK: OnceLock<Arc<CommandRegistry>> = OnceLock::new();
    Arc::clone(FALLBACK.get_or_init(|| Arc::new(CommandRegistry::build_default())))
}

/// Which depths a body word raises while it is walked: `conditional_depth`
/// (branch-selected — nothing inside dominates the code after the command)
/// and `control_flow_body_depth` (not straight-line — it may run zero times
/// or many).
///
/// A body the call's clause plan places answers by its clause's timing: a
/// selected body is both, a per-iteration body or a loop's `next` fixture is
/// control flow, a protected body is a guarded probe, and a body that runs
/// exactly once whenever the call does (`for`'s `start`, `dict update`'s
/// body, `finally`) is neither. Any other body keeps the command's traits'
/// reading: `BRANCH_SELECTED_BODY` and `CONTROL_FLOW`.
fn body_depths(
    plan: Option<&tcl_registry::ClausePlan>,
    body: usize,
    traits: tcl_registry::Traits,
) -> (bool, bool) {
    use tcl_registry::{ClauseTiming, LoopPhase};
    let timing = plan.and_then(|plan| {
        plan.clauses
            .iter()
            .find(|clause| clause.operand(tcl_registry::arg_role::ArgRole::Body) == Some(body))
            .map(|clause| clause.timing)
    });
    match timing {
        Some(ClauseTiming::Selected) => (true, true),
        Some(ClauseTiming::PerIteration | ClauseTiming::LoopFixture(LoopPhase::Next)) => {
            (false, true)
        }
        Some(ClauseTiming::Protected) => (true, false),
        Some(ClauseTiming::Always | ClauseTiming::LoopFixture(LoopPhase::Init)) => (false, false),
        None => (
            traits.contains(tcl_registry::Traits::BRANCH_SELECTED_BODY),
            traits.contains(tcl_registry::Traits::CONTROL_FLOW),
        ),
    }
}

/// From the start of the first word to the end of the last.
fn words_extent(tokens: &[Token]) -> Span {
    match tokens {
        [first, .., last] => Span::new(first.span.start(), last.span.end()),
        [only] => only.span,
        [] => Span::new(0, 0),
    }
}

/// Refine the walk's control-flow result with timing for this body argument.
fn script_entry_execution(
    timing: Option<tcl_registry::ScriptTiming>,
    execution: InterpreterExecution,
) -> InterpreterExecution {
    use tcl_registry::ScriptTiming;

    match timing {
        Some(ScriptTiming::ReferenceOnly) => InterpreterExecution::Skipped,
        Some(ScriptTiming::Deferred) => InterpreterExecution::Deferred.within(execution),
        Some(ScriptTiming::ConditionalInvocation) => {
            InterpreterExecution::Possible.within(execution)
        }
        Some(ScriptTiming::SameInvocation) | None => execution,
    }
}

/// Read execution order from registry clauses and any literal conditions.
/// The result is only for interpreter state; the analyser still visits every
/// written body for ordinary diagnostics and editor facts.
fn interpreter_body_execution(
    plan: Option<&tcl_registry::ClausePlan>,
    args: &[&str],
    tokens: &[Token],
    single: &[bool],
) -> HashMap<usize, InterpreterExecution> {
    use InterpreterExecution::{Definite, Possible, Protected, Skipped};
    use tcl_registry::{ClauseSelection, ClauseTiming};

    let Some(plan) = plan.filter(|plan| plan.defect.is_none()) else {
        return HashMap::new();
    };
    let mut remaining = Definite;
    plan.clauses
        .iter()
        .filter_map(|clause| {
            let body = clause.operand(ArgRole::Body)?;
            let entry = match clause.timing {
                ClauseTiming::Always | ClauseTiming::LoopFixture(tcl_registry::LoopPhase::Init) => {
                    Definite
                }
                ClauseTiming::Protected => Protected,
                ClauseTiming::Selected if plan.selection == ClauseSelection::FirstMatch => {
                    let condition = clause.operand(ArgRole::Expr).and_then(|index| {
                        let token = tokens.get(index)?;
                        if single.get(index) != Some(&true)
                            || !matches!(token.kind, TokenType::Str | TokenType::Esc)
                        {
                            return None;
                        }
                        tcl_syntax::boolean::truthiness_in_every_release(args.get(index)?)
                    });
                    match condition.or_else(|| clause.is_default.then_some(true)) {
                        Some(true) => std::mem::replace(&mut remaining, Skipped),
                        Some(false) => Skipped,
                        None => {
                            remaining = remaining.within(Possible);
                            remaining
                        }
                    }
                }
                _ => Possible,
            };
            Some((body, entry))
        })
        .collect()
}

pub(super) fn is_irules_runtime_eval(registry: &tcl_registry::CommandRegistry, name: &str) -> bool {
    registry.get(name).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::DYNAMIC_EVAL_BODY)
            && tcl_registry::irules_policy::irules_disabled_class(spec.name).is_none()
    })
}

fn unfinished_event_binding_is_unknown(
    registry: &tcl_registry::CommandRegistry,
    command: &crate::segmenter::SegmentedCommand,
    terminal: Option<Token>,
) -> bool {
    use tcl_registry::ArgRole;

    let name = command.name();
    let Some(spec) = registry.get(name) else {
        return true;
    };
    if command.expand_word.is_some()
        || !command.single_token_word.first().copied().unwrap_or(false)
        || command
            .argv
            .first()
            .is_none_or(|token| token.kind != TokenType::Esc)
        || command
            .all_tokens
            .iter()
            .any(|token| token.kind == TokenType::Cmd && Some(*token) != terminal)
        || is_irules_runtime_eval(registry, name)
        || spec.has_switch_body()
    {
        return true;
    }
    // The unfinished-body projection only descends into its final live
    // substitution. A script elsewhere can change what the head resolves to.
    ArgRole::ALL.iter().copied().any(|role| {
        (role.carries_script() || role == ArgRole::CommandPrefix)
            && registry.may_have_arg_role(name, role)
    })
}

fn original_event_body(
    source: &str,
    command: &crate::segmenter::SegmentedCommand,
    realm: &crate::realm::CommandBindingRealm,
    registry: &tcl_registry::CommandRegistry,
    events: &tcl_registry::events::EventRegistry,
) -> Option<tcl_lexer::Span> {
    use tcl_registry::events::{IrulesDeclarationArguments, IrulesTopLevelDeclaration};

    let head = command.argv.first()?;
    let name = realm.resolve(command.name(), head.span.start()).spec_name();
    let spec = registry.get(name)?;
    if !spec.traits.contains(tcl_registry::Traits::IS_EVENT_HANDLER)
        || command.expand_word.is_some()
        || !command.single_token_word.first().copied().unwrap_or(false)
        || head.kind != TokenType::Esc
        || source.get(head.span.as_range()) != Some(command.name())
    {
        return None;
    }
    let tokens = command.arg_tokens();
    let single = command.single_token_word.get(1..)?;
    let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
    let closed = tcl_registry::events::closed_braced_argument_words(source, tokens, single)?;
    let arguments = IrulesDeclarationArguments::new(&args, tokens, single, &closed)?;
    let IrulesTopLevelDeclaration::Event { body_index, .. } =
        registry.irules_top_level_declaration(name, arguments, events)?
    else {
        return None;
    };
    let body = tokens.get(body_index)?;
    // The nonempty original body has its closer immediately at the
    // exclusive end of its content. An empty body cannot contain a Cmd.
    (body.content_offset == 1 && source.as_bytes().get(body.span.end() as usize) == Some(&b'}'))
        .then_some(body.span)
}

fn unfinished_event_body<'a>(
    source: &'a str,
    command: &crate::segmenter::SegmentedCommand,
    realm: &crate::realm::CommandBindingRealm,
    registry: &tcl_registry::CommandRegistry,
) -> Option<(&'a str, u32)> {
    let head = command.argv.first()?;
    let (index, body) = command.arg_tokens().iter().enumerate().next_back()?;
    let name = realm.resolve(command.name(), head.span.start()).spec_name();
    let spec = registry.get(name)?;
    if !spec.traits.contains(tcl_registry::Traits::IS_EVENT_HANDLER)
        || command.expand_word.is_some()
        || !command.single_token_word.first().copied().unwrap_or(false)
        || head.kind != TokenType::Esc
        || source.get(head.span.as_range()) != Some(command.name())
        || command.single_token_word.last() != Some(&true)
        || body.kind != TokenType::Str
        || body.content_offset != 1
        || body.span.end() as usize != source.len()
        || source.as_bytes().get(body.span.start() as usize) != Some(&b'{')
    {
        return None;
    }
    let (inner, start) = super::scope::inner_of(source, *body)?;
    // The original nonempty token ends at the source fence only when there
    // is no outer closer. Reject the special empty closed token.
    if inner.is_empty() || inner == "}" {
        return None;
    }
    let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
    registry.irules_open_event_body(
        name,
        &args,
        index,
        super::irules_event_checks::event_registry(),
    )?;
    Some((inner, start))
}

impl Analyser {
    /// Walk a body whose completion is handled by its enclosing command.
    pub(super) fn analyse_protected_body(
        &mut self,
        body_text: &str,
        body_tok: Token,
        scope_path: &[usize],
    ) {
        let enclosing = self.interpreter_execution;
        self.interpreter_execution = InterpreterExecution::Protected.within(enclosing);
        self.analyse_body(body_text, body_tok, scope_path);
        self.interpreter_execution = enclosing;
    }

    fn analyse_unbraced_body(&mut self, body_text: &str, body_tok: Token, scope_path: &[usize]) {
        if let Some(name) = one_word_script(body_text, body_tok) {
            self.process_command(
                &[name.to_owned()],
                &[body_tok],
                &[true],
                &[false],
                &[],
                scope_path,
            );
            return;
        }
        // A script argument *built* with `list` rather than written as a
        // literal `{…}` block is not dynamic — `uplevel #0 [list upvar #0
        // ::tk::Priv.$disp ::tk::Priv]` (Tk's own `library/tk.tcl`)
        // evaluates exactly one deterministic command. Walk it, so its
        // declarations and reads stop being invisible.
        // Everything else keeps the opaque-barrier behaviour.
        if !self.analyse_list_quoted_body(body_tok, body_text, scope_path) {
            self.record_wrapped_body_head(body_tok, body_text, scope_path);
        }
    }

    /// The part of `tok`'s word value `text` that stands in the source at the
    /// word's content offset, so that spans read from it can be rebased there.
    pub(super) fn text_in_region<'t>(&self, text: &'t str, tok: Token) -> &'t str {
        crate::segmenter::body_text_in_region(
            &self.source,
            tok.span.start() as usize + usize::from(tok.content_offset),
            tok.span.end() as usize,
            text,
        )
    }

    /// Re-segment a body script and dispatch each command at
    /// `scope_path`.
    ///
    /// Used by every body-walking handler (`handle_proc_command`,
    /// `handle_switch_command`, `handle_catch_command`, the generic
    /// `dispatch_body_arguments`, etc.).
    ///
    /// The per-command delimiter checks run on every body. iRules can also
    /// recover a missing `]` before a sibling command in a balanced body.
    /// Dynamic bodies (`$body`, `[gen]`) cannot be statically re-segmented.
    ///
    /// `body_depth` is bumped for the duration of the walk so
    /// top-level-only command checks can distinguish nested
    /// invocations.
    pub(super) fn analyse_body(&mut self, body_text: &str, body_tok: Token, scope_path: &[usize]) {
        if body_tok.kind != TokenType::Str {
            self.analyse_unbraced_body(body_text, body_tok, scope_path);
            return;
        }
        self.body_depth += 1;
        if MAX_BODY_DEPTH.exceeded(self.body_depth) {
            // Stop descending before the recursive body walk overflows the
            // stack — the diagnostics collected up to this nesting level
            // still stand. Report it as a diagnostic (once per walk, not
            // once per nested body past the cap) rather than truncating
            // silently: tclsh's own recursion limit raises a catchable
            // "too many nested evaluations (infinite loop?)" error at this
            // point rather than continuing quietly, and a process abort is
            // never the right failure mode either way.
            if !self.structure_only && !self.e207_emitted {
                self.e207_emitted = true;
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::E207,
                        body_tok.span,
                        format!(
                            "nesting depth exceeds the analysis limit ({} levels) — \
                         diagnostics for this body and anything nested inside it are not \
                         collected",
                            MAX_BODY_DEPTH.0
                        ),
                        Severity::Error,
                    ));
            }
            self.body_depth -= 1;
            return;
        }
        let base_offset = body_tok.span.start() + u32::from(body_tok.content_offset);
        let body_text = self.text_in_region(body_text, body_tok);
        // Absolute byte offset at which this body region ends. The E202 /
        // E203 detectors test "reaches end of region" against this, not the
        // whole document — the body's tokens are absolute spans into
        // `self.source`, but a runaway `"` / `{` only swallows to the body's
        // own end.
        let region_end = base_offset as usize + body_text.len();
        let (body_commands, bracket_recovery_applied) =
            self.segment_body_with_recovery(body_text, base_offset);
        let original_event_body = self.is_original_event_body(body_tok);
        let control_body_owners = self.event_control_body_owners(body_tok);
        let capture_substitutions = !bracket_recovery_applied
            && (original_event_body || control_body_owners.is_some())
            && self.source.get(base_offset as usize..region_end) == Some(body_text);
        let enclosing = self.interpreter_execution;
        let total = body_commands.len();
        let mut cmd_idx: usize = 0;
        while cmd_idx < total {
            let cmd_ref = &body_commands[cmd_idx];
            if cmd_ref.argv.is_empty() {
                cmd_idx += 1;
                continue;
            }
            if cmd_ref.is_partial {
                // An unterminated `"` / `{` emits the precise E202 /
                // E203 (with a closing-delimiter fix) ahead of the generic
                // E200, matching the top-level `walk_commands_top_level`
                // branch. Stolen-close-brace detection ⇒ E103
                // (brace partials only); otherwise the generic E200 fires so
                // the user still sees a parse-error diagnostic.
                let brace_partial = matches!(
                    cmd_ref.partial_delimiter,
                    Some(crate::segmenter::UnclosedDelimiter::Brace)
                );
                if !(self.emit_unterminated_delimiter_diagnostics(cmd_ref, region_end)
                    || brace_partial && self.detect_stolen_close_brace(cmd_ref))
                {
                    self.emit_partial_command_diagnostic(cmd_ref);
                }
                cmd_idx += 1;
                continue;
            }
            // Run the E100 (stray `]`) / E102 (stray `}`) token
            // checks on every analysed body, not just the top
            // level. Run on the *original* token stream before
            // ``recover_stray_close_bracket`` repairs the clone,
            // matching the top-level loop's ordering.  Token spans
            // are absolute into the full document, so the full
            // ``self.source`` is the right slice base.
            let stray = super::syntax_checks::stray_closer_diagnostics(
                cmd_ref,
                &self.source,
                self.registry.as_deref(),
                || self.user_command_tail_names(),
            );
            self.result.diagnostics.extend(stray);
            // E201 (unterminated `[`) inside a body — `proc p {} { set y
            // [foo }`.  The CST auto-closes the bracket so the command isn't
            // flagged `is_partial`, but the source carries no real `]`, so
            // it would otherwise go unreported.  Run the same E201
            // detector as `emit_syntax_recovery_diagnostics` at the
            // top level (the top-level ghost-recovery doesn't reach
            // into body scripts).
            if !bracket_recovery_applied {
                let e201 = super::syntax_checks::unterminated_bracket_diagnostics(
                    cmd_ref,
                    &self.source,
                    &self.recovery_known_commands,
                );
                self.result.diagnostics.extend(e201);
            }
            // E202 (unterminated `"`) / E203 (unterminated `{`) inside a
            // body — `proc p {} { set x "\n puts hi }`.  The brace word the
            // body sits in is balanced, so the body re-segments cleanly and
            // the run-away quote/brace is a non-partial command whose token
            // reaches the body's end.  Run the same E202/E203 detector
            // as `emit_syntax_recovery_diagnostics` at the top level,
            // which the top-level ghost-recovery doesn't reach into body
            // scripts.
            self.emit_unterminated_delimiter_diagnostics(cmd_ref, region_end);
            self.note_detached_braced_body(&body_commands, cmd_idx);
            let mut cmd = cmd_ref.clone();
            // Repair stray ``]`` (missing ``[``) so downstream
            // handlers see the intended argv shape before dispatch.
            self.recover_stray_close_bracket(&mut cmd);
            // Splice orphaned switch case pairs when ``{`` was
            // forgotten.  The returned count is added to ``cmd_idx``
            // so we skip past the consumed orphans.
            let consumed = self.recover_missing_open_brace(&mut cmd, &body_commands, cmd_idx);
            let unchanged = capture_substitutions && !self.event_capture_revoked && &cmd == cmd_ref;
            self.process_body_command(
                &cmd,
                scope_path,
                unchanged.then_some(region_end),
                control_body_owners.as_ref(),
            );
            self.interpreter_execution = self.interpreter_execution.after_predecessor();
            cmd_idx += 1 + consumed;
        }
        self.interpreter_execution = enclosing;
        self.body_depth -= 1;
    }

    /// Open the capture scope of one written body: substitutions captured in
    /// it carry `owners` as the written heads that must still be trusted.
    /// Returns the enclosing scope for the caller to restore.
    pub(super) fn replace_event_control_body(
        &mut self,
        body: Token,
        owners: Option<Arc<[tcl_lexer::Span]>>,
    ) -> Option<(tcl_lexer::Span, Arc<[tcl_lexer::Span]>)> {
        std::mem::replace(
            &mut self.event_control_body,
            owners.map(|owners| (body.span, owners)),
        )
    }

    fn is_original_event_body(&self, body: Token) -> bool {
        self.capture_event_substitutions
            && self.body_depth == 1
            && self
                .original_event_bodies
                .binary_search_by_key(&body.span.start(), |span| span.start())
                .is_ok_and(|idx| self.original_event_bodies[idx] == body.span)
    }

    pub(super) fn event_control_body_owners(&self, body: Token) -> Option<Arc<[Span]>> {
        let (body_span, owners) = self.event_control_body.as_ref()?;
        (body.span == *body_span).then(|| Arc::clone(owners))
    }

    fn segment_body_with_recovery(
        &mut self,
        body_text: &str,
        base_offset: u32,
    ) -> (Vec<SegmentedCommand>, bool) {
        let config = self.lexer_config();
        let commands = crate::segmenter::segment_commands_with_offset_and_config(
            body_text,
            base_offset,
            config,
        );
        let region_end = base_offset as usize + body_text.len();
        if !self.profile.is_irules()
            || !commands.last().is_some_and(|command| {
                command.all_tokens.iter().any(|token| {
                    token.kind == TokenType::Cmd
                        && token.span.end() as usize == region_end
                        && tcl_lexer::word_closer_offset_at(&self.source, token.span).is_none()
                })
            })
        {
            return (commands, false);
        }
        let (recovered, mut diagnostics) = crate::segmenter::segment_with_recovery(
            body_text,
            config,
            &self.recovery_known_commands,
        );
        if diagnostics.is_empty() {
            return (commands, false);
        }
        for diagnostic in &mut diagnostics {
            super::per_item::rebase_diag(diagnostic, base_offset);
        }
        self.result.diagnostics.extend(diagnostics);
        let recovered = recovered
            .into_iter()
            .map(|cmd| cmd.shifted_by(base_offset))
            .collect();
        (recovered, true)
    }

    fn process_body_command(
        &mut self,
        cmd: &crate::segmenter::SegmentedCommand,
        scope_path: &[usize],
        event_region_end: Option<usize>,
        control_body_owners: Option<&Arc<[tcl_lexer::Span]>>,
    ) {
        // ``# noqa`` directives in the preceding-comment
        // attribute to this command's line range — same
        // shape as the top-level loop.
        if self.cached_line_index_source_len == self.source.len() {
            super::utils::apply_preceding_noqa(
                cmd,
                &self.cached_line_index,
                &mut self.result.suppressed_lines,
            );
        }
        let previous_owner = self.event_control_owner.take();
        if event_region_end.is_some() {
            self.event_control_owner = super::scope::written_control_head(&self.source, cmd);
        }
        self.process_command(
            &cmd.texts,
            &cmd.argv,
            &cmd.single_token_word,
            cmd.expand_word.as_deref().unwrap_or(&[]),
            &cmd.word_fragments,
            scope_path,
        );
        self.event_control_owner = previous_owner;
        self.emit_w216_brace_then_paren(cmd);
        // Record every `$var` substitution in arg positions so
        // `VarDef.references` carries the read spans the LSP
        // providers consume.
        let event_region_end = event_region_end.filter(|_| !self.event_capture_revoked);
        self.record_arg_var_reads_with_event_capture(
            cmd,
            scope_path,
            event_region_end,
            control_body_owners,
        );
    }

    /// Analyse one registry-declared control-flow body while recording that
    /// facts inside it may execute zero or multiple times.
    pub(super) fn analyse_control_flow_body(
        &mut self,
        body_text: &str,
        body_tok: Token,
        scope_path: &[usize],
    ) {
        self.control_flow_body_depth += 1;
        let enclosing = self.enter_body(InterpreterExecution::Possible);
        self.analyse_body(body_text, body_tok, scope_path);
        self.leave_body(enclosing);
        self.control_flow_body_depth -= 1;
    }

    /// Walk a script argument that was **built** with `list` instead of
    /// written as a literal `{…}` block.
    ///
    /// The shape test is
    /// [`crate::script_arg::list_quoted_script_command`] — the one predicate
    /// for "is this `[…]` a statically known command?", shared with the LSP's
    /// declaration highlighting so the two cannot disagree.  Only that shape
    /// is walked; every other `[…]` body stays the opaque barrier it was.
    ///
    /// The resolved command is dispatched at `scope_path`, exactly as the
    /// same command written literally would be, so `uplevel #0 [list upvar #0
    /// A B]` declares `B` in the uplevel frame and `namespace eval NS [list
    /// set v 1]` declares `v` in `NS`.  Its `$var` reads are recorded too;
    /// they were already recorded once, in the *enclosing* scope, by the
    /// command-substitution walk — correctly, since a `list` element is
    /// substituted in the building frame before the script ever runs — and
    /// `VarDef::push_reference` drops the repeat.
    ///
    /// Returns `true` when a command was walked.
    fn analyse_list_quoted_body(
        &mut self,
        body_tok: Token,
        body_text: &str,
        scope_path: &[usize],
    ) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let Some(cmd) =
            crate::script_arg::list_quoted_script_command(registry, body_tok, body_text)
        else {
            return false;
        };
        self.body_depth += 1;
        if MAX_BODY_DEPTH.exceeded(self.body_depth) {
            self.body_depth -= 1;
            return false;
        }
        self.presubstituted_args = true;
        self.process_command(
            &cmd.texts,
            &cmd.argv,
            &cmd.single_token_word,
            cmd.expand_word.as_deref().unwrap_or(&[]),
            &cmd.word_fragments,
            scope_path,
        );
        self.record_arg_var_reads(&cmd, scope_path);
        self.body_depth -= 1;
        true
    }

    /// Record the command a script argument **wrapped** by a
    /// [`tcl_registry::Traits::WRAPS_COMMAND_PREFIX`] command reaches —
    /// `after 10 [namespace code [list work a]]`, `fileevent $chan readable
    /// [namespace code work]` (#2610).
    ///
    /// `namespace code script` returns `::namespace inscope NS script`, and
    /// evaluating that as a script runs `script` in `NS` — the namespace the
    /// wrapper was built in, which is the one `scope_path` already resolves
    /// against.  The head is found by the same unwrap the command-prefix
    /// path uses (`extract_wrapped_prefix_head`), so the two slot kinds
    /// cannot disagree about which shapes resolve; a braced wrapped script is
    /// left to that helper's own guard (the analyser already walks it, and a
    /// second record would double-count the reference).
    ///
    /// Only the head is recorded: the wrapped script runs in a namespace
    /// frame, not the enclosing one, so dispatching its words here (as
    /// [`Self::analyse_list_quoted_body`] does) would declare variables in
    /// the wrong frame.  A script slot appends nothing, so the call's
    /// argument count is exactly the words baked into the wrapped prefix.
    fn record_wrapped_body_head(&mut self, body_tok: Token, body_text: &str, scope_path: &[usize]) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let Some((head, span, baked)) =
            crate::signature_scan::command_prefix::extract_wrapped_prefix_head(
                registry, body_tok, body_text,
            )
        else {
            return;
        };
        let resolved = self.resolve_command_qualified_name(&head, scope_path);
        self.push_command_reference(head, span, resolved, Some(baked));
    }

    /// Returns `true` when `cmd_name` is hidden in the enclosing safe
    /// interpreter and the caller must skip the command entirely.
    /// Extracted from [`Self::process_command`] to keep that function
    /// within the line budget.
    fn safe_interp_visibility_gate(&mut self, cmd_name: &str, cmd_tok: Token) -> bool {
        // Safe-interpreter visibility gate: inside a
        // safe interpreter's evaluation body, a command the surface marks
        // safe-hidden (`Traits::SAFE_INTERP_HIDDEN`) — or was
        // `interp hide`-den — and not re-exposed raises `invalid command
        // name` in C *before* any effect happens.  Flag it (W129) and skip
        // the command entirely: no invocation record, no handler dispatch,
        // no source / package / definition edges built from a call that
        // never executes.  The set membership is surface data — a catalogue
        // spec, or a stub's `-unsafe` — and no command name appears here.
        let Some(ctx) = self.safe_interp_stack.last() else {
            return false;
        };
        let bare = cmd_name.trim_start_matches(':');
        let spec_hidden = ctx.base_hidden
            && self.registry.as_deref().is_some_and(|registry| {
                self.command_surface(registry)
                    .traits(bare)
                    .is_some_and(|traits| traits.contains(tcl_registry::Traits::SAFE_INTERP_HIDDEN))
            });
        let hidden =
            (spec_hidden || ctx.hidden_extra.contains(bare)) && !ctx.exposed.contains(bare);
        if !hidden {
            return false;
        }
        if !self.structure_only {
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    tcl_core_types::DiagCode::W129,
                    cmd_tok.span,
                    format!(
                        "'{cmd_name}' is hidden in this safe interpreter — the call \
                     raises `invalid command name` unless it is exposed or \
                     invoked via `interp invokehidden`"
                    ),
                    super::types::Severity::Warning,
                ));
        }
        true
    }

    /// A flattened snapshot of `self.safe_interp_stack`'s *top* entry, for
    /// [`super::per_item::DeferredBody::safe_interp_ctx`] — see that field's
    /// doc for the full rationale. Called
    /// wherever a proc/method/apply body is deferred for `analyse_per_item`'s
    /// isolated second pass, so the visibility context is available for
    /// [`super::per_item::analyse_proc_body_isolated`] to restore.
    pub(super) fn safe_interp_ctx_snapshot(&self) -> Option<(bool, Vec<String>, Vec<String>)> {
        let ctx = self.safe_interp_stack.last()?;
        let mut hidden_extra: Vec<String> = ctx.hidden_extra.iter().cloned().collect();
        hidden_extra.sort_unstable();
        let mut exposed: Vec<String> = ctx.exposed.iter().cloned().collect();
        exposed.sort_unstable();
        Some((ctx.base_hidden, hidden_extra, exposed))
    }

    /// Two `process_command`-level extensions to
    /// [`Self::safe_interp_visibility_gate`], combined into one call so
    /// `process_command` stays within its line budget:
    ///
    /// 1. `{*}[list HEAD arg …]` as this command's own (expand-marked)
    ///    head: Tcl expands the list `list` builds into this statement's
    ///    own argv, so the command's *effective* head is `HEAD`, not the
    ///    substitution text `cmd_name` holds — which never matches a
    ///    registry name, so the literal-head gate silently no-ops for this
    ///    shape. Resolved through the same `[list …]` command-quoting idiom
    ///    [`Self::check_list_quoted_deferred_head`] uses; stops exactly as
    ///    the literal-head gate does when the effective head is hidden.
    /// 2. [`Self::check_deferred_call_safe_interp_hiding`] for this
    ///    command's own `Body` / `LambdaLiteral` / `CommandPrefix`-role
    ///    argument positions (the pervasive `[list apply …]`
    ///    deferred-command idiom) — never itself a reason to stop
    ///    processing *this* command, since each such argument is an
    ///    independent deferred call, not this command's own head.
    ///
    /// Returns `true` when the caller must stop (this command's own
    /// effective head was hidden), mirroring
    /// `safe_interp_visibility_gate`'s contract. A no-op outside a tracked
    /// safe-interpreter context.
    fn check_indirect_hiding(
        &mut self,
        argv_texts: &[String],
        arg_tokens_in: &[Token],
        arg_expand_in: &[bool],
        scope_path: &[usize],
    ) -> bool {
        if self.safe_interp_stack.is_empty() {
            return false;
        }
        let cmd_name = argv_texts[0].as_str();
        let head_tok = arg_tokens_in[0];
        if arg_expand_in.first().copied().unwrap_or(false)
            && head_tok.kind == TokenType::Cmd
            && self.check_list_quoted_deferred_head(head_tok, cmd_name, scope_path)
        {
            return true;
        }
        let args = argv_texts.get(1..).unwrap_or(&[]);
        let arg_tokens = arg_tokens_in.get(1..).unwrap_or(&[]);
        if self.check_ensemble_redirect_hiding(cmd_name, args, arg_tokens, scope_path) {
            return true;
        }
        self.check_deferred_call_safe_interp_hiding(cmd_name, args, arg_tokens, scope_path);
        false
    }

    /// Resolve a call through a tracked `namespace ensemble create|configure
    /// ... -map {sub target ...}` redirect: `cmd_name` isn't itself a hidden
    /// registry name — it's
    /// the ensemble's own command name (`myens`) — but if it resolves to a
    /// tracked ensemble (`self.ensemble_command_maps`, populated by
    /// [`Self::handle_namespace_ensemble`]) and `args[0]` (the subcommand) is
    /// one of its mapped entries, the call's *effective* target is whatever
    /// that entry names, which might be hidden.
    ///
    /// Returns `true` when the resolved target was hidden (a W129 was
    /// already pushed), mirroring `safe_interp_visibility_gate`'s contract.
    /// A no-op outside a tracked safe interpreter, when `cmd_name` doesn't
    /// resolve to a tracked ensemble, or when `args[0]` isn't one of its
    /// mapped subcommands.
    fn check_ensemble_redirect_hiding(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) -> bool {
        if self.safe_interp_stack.is_empty() {
            return false;
        }
        let Some(sub) = args.first() else {
            return false;
        };
        let resolved = self.resolve_command_qualified_name(cmd_name, scope_path);
        let target = self
            .ensemble_command_maps
            .get(&resolved)
            .and_then(|m| m.get(sub).cloned());
        let (Some(target), Some(tok)) = (target, arg_tokens.first().copied()) else {
            return false;
        };
        self.safe_interp_visibility_gate(&target, tok)
    }

    /// Extend [`Self::safe_interp_visibility_gate`] through the `[list HEAD
    /// …]` command-quoting idiom: the literal-head gate above
    /// only ever sees a command whose head is written directly, so the
    /// pervasive deferred-command idiom (`package ifneeded … [list apply
    /// {…} $dir]`, `-command [list apply {…} $x]`, `after idle [list apply
    /// {…} $x]`, `trace add … command [list apply {…} $x]`) — building a
    /// callback around a dynamic value with `list` rather than writing a
    /// literal `apply {…} $dir` — is entirely invisible to it.
    ///
    /// Checked only for this command's own `Body` / `LambdaLiteral` /
    /// `CommandPrefix`-role argument positions — the exact `deferred_role`
    /// gate the semantic-token highlighter's list-quoted-lambda recognition
    /// uses (`deferred_role_arg_starts` in `tcl-lsp-core`'s
    /// `semantic_tokens.rs`) — so a
    /// `[list apply {…} value]` sitting in ordinary data (`set data [list
    /// apply {…} value]`, no role at that position) is never treated as a
    /// call; only a position the registry already marks as later
    /// invoked/sourced is. See
    /// `docs/design/compiler/command-registry.md`
    /// for why that highlighting-only precision is
    /// deliberately widened here rather than reused unchanged: a missed
    /// W129 (false negative) is the worse failure mode for a security
    /// diagnostic, unlike a spurious highlight.
    ///
    /// A no-op outside a tracked safe-interpreter context (the overwhelming
    /// common case) — this never runs, and never has any side effect (no
    /// new scope, no new diagnostic of any other kind), for ordinary code.
    fn check_deferred_call_safe_interp_hiding(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) {
        if self.safe_interp_stack.is_empty() {
            return;
        }
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut indices: Vec<usize> = [
            ArgRole::Body,
            ArgRole::LambdaLiteral,
            ArgRole::CommandPrefix,
        ]
        .into_iter()
        .flat_map(|role| registry.arg_indices_for_role(cmd_name, &arg_strs, role))
        .collect();
        indices.sort_unstable();
        indices.dedup();
        for idx in indices {
            let (Some(tok), Some(text)) = (arg_tokens.get(idx), args.get(idx)) else {
                continue;
            };
            // A whole-argument `[…]` substitution is the only shape `list`
            // command-quoting can take here — a braced or bareword value at
            // a deferred-call position is either a literal script (handled
            // by the ordinary `Body`-role `analyse_body` walk) or a plain
            // `CommandPrefix` head already resolved by
            // `record_command_prefix_invocations`, neither of which needs
            // this resolution.
            if tok.kind != TokenType::Cmd {
                continue;
            }
            self.check_list_quoted_deferred_head(*tok, text, scope_path);
        }
    }

    /// Resolve one `[list HEAD arg1 arg2 …]`-shaped deferred-call argument:
    /// gate `HEAD` for safe-interpreter visibility, recursing
    /// into an `apply` lambda body via [`Self::handle_apply_command`] — the
    /// SAME handler a literal `apply {…} $x` call dispatches to — when
    /// `HEAD` resolves to it, so a hidden command nested inside the lambda
    /// (such as a `source` call) is caught by the ordinary gate the
    /// recursion's own `process_command` calls hit.
    /// `self.safe_interp_stack` is untouched by this recursion (only
    /// `interp eval` pushes/pops it), so the enclosing safe interpreter's
    /// visibility context is inherited automatically — exactly as it is for
    /// a directly-written `apply {…} $x` call already inside the same body.
    ///
    /// Returns `true` when `HEAD` itself was hidden (a W129 was already
    /// pushed) so a caller checking its *own* effective head (the `{*}[list
    /// HEAD …]` argv-expansion shape) can stop further processing the same
    /// way the literal-head gate does.
    fn check_list_quoted_deferred_head(
        &mut self,
        tok: Token,
        text: &str,
        scope_path: &[usize],
    ) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let Some(seg) =
            crate::signature_scan::command_prefix::list_quoted_command_segment(registry, tok, text)
        else {
            return false;
        };
        let head = seg.texts[1].clone();
        let head_tok = seg.argv[1];
        if self.safe_interp_visibility_gate(&head, head_tok) {
            return true;
        }
        let rest_args = seg.texts.get(2..).unwrap_or(&[]);
        if matches!(
            self.resolve_analyser_hook(&head, rest_args),
            Some(tcl_registry::hooks::AnalyserHookId::Apply)
        ) {
            let rest_tokens = seg.argv.get(2..).unwrap_or(&[]);
            self.handle_apply_command(rest_args, rest_tokens, scope_path, None);
        }
        false
    }

    /// The command head this call actually dispatches to, folding a
    /// statically-determined dynamic head to the name it names.
    ///
    /// A head written with a substitution is not automatically a runtime
    /// unknown: `set ns ticklecharts; ${ns}::setdef …` dispatches to
    /// `::ticklecharts::setdef` on every execution, and the `TclOO` idiom
    /// `set ns [namespace qualifiers [self class]]; ${ns}::setdef …` is the
    /// same shape one level removed (without the fold, go-to-definition,
    /// find-references, and call-hierarchy silently drop every such call
    /// site).  [`Analyser::resolve_dynamic_word`] does the folding
    /// through the *dominating* constant lattice, so a branch-conditional
    /// or otherwise unprovable binding still abstains and the written text
    /// is kept unchanged — the written text never resolves to anything, so
    /// abstaining is exactly the previous behaviour.
    ///
    /// A folded head that is still dynamic (a partially-resolved
    /// interpolation) is discarded rather than half-applied.
    ///
    /// A head that is a **whole-word** variable read (`$cmd`) is left alone:
    /// that shape belongs to the flow-sensitive const-dispatch engine
    /// (`pending_const_dispatches` ->
    /// [`super::diagnostics::const_dispatch`]), which settles it from the
    /// CFG/SSA value model rather than the walk's lexical map and marks the
    /// resulting invocation `indirect`.  Only the composite shapes that
    /// engine explicitly skips are folded here.
    /// The full command-resolution candidate list for a **folded** dynamic
    /// head, or an empty list when the head was written literally (the
    /// ordinary case, which `finalise_invocation_resolutions` rebuilds for
    /// itself).  See the call site for why the folded case cannot be
    /// rebuilt there.
    fn folded_head_candidates(
        &self,
        head: &str,
        folded: bool,
        scope_path: &[usize],
    ) -> Vec<String> {
        if !folded {
            return Vec::new();
        }
        let ns = self.command_resolution_namespace(scope_path);
        let path: Vec<&str> = self
            .namespace_paths
            .get(&ns)
            .map_or_else(Vec::new, |p| p.iter().map(String::as_str).collect());
        crate::naming::command_resolution_candidates(&ns, &path, head)
    }

    fn resolve_dynamic_command_head<'w>(
        &self,
        cmd_name: &'w str,
        cmd_tok: Token,
        head_is_single_token: bool,
        scope_path: &[usize],
    ) -> std::borrow::Cow<'w, str> {
        if !crate::naming::is_dynamic_word(cmd_name) || self.head_is_whole_word_variable(cmd_tok) {
            return std::borrow::Cow::Borrowed(cmd_name);
        }
        self.resolve_dynamic_word(cmd_name, Some(cmd_tok), head_is_single_token, scope_path)
            .filter(|folded| !crate::naming::is_dynamic_word(folded))
            .map_or(
                std::borrow::Cow::Borrowed(cmd_name),
                std::borrow::Cow::Owned,
            )
    }

    /// Whether the command head is a bare whole-word variable read (`$cmd`,
    /// `$ns::cmd`) rather than a composite (`${ns}::tail`) — the same
    /// truncate-at-the-brace test
    /// [`Self::record_var_or_cmd_command_site`] uses to decide which shape
    /// the const-dispatch settlement owns, so the two can never disagree
    /// about it.
    fn head_is_whole_word_variable(&self, cmd_tok: Token) -> bool {
        if cmd_tok.kind != TokenType::Var {
            return false;
        }
        let sm = Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        !sm.token_text(cmd_tok).contains('}')
    }

    /// Process a single segmented command.
    ///
    /// Walks `args` against every handler and stops at the first
    /// match. Non-matching commands fall through silently —
    /// they're either unknown (the W123 emitter handles reporting)
    /// or registry-known commands that don't need analyser-side
    /// intervention (the IR pass does the heavy lifting).
    ///
    /// `argv_texts` and `arg_tokens` parallel each other:
    /// `argv_texts[0]` is the command name, `argv_texts[1..]`
    /// the arguments. `arg_tokens[0]` is the command-name token.
    /// `single_token_word` is parallel to argv and indicates
    /// whether each word is a single atomic token (used by
    /// [`Self::bind_value_word_assignment`] for the const-string
    /// environment).
    ///
    /// Simple-command arity (E002 / E003) is emitted here via
    /// [`Self::emit_arity_diagnostics`]; the candidates are
    /// flushed post-walk by [`Self::flush_arity_diagnostics`].
    pub fn process_command(
        &mut self,
        argv_texts: &[String],
        arg_tokens_in: &[Token],
        single_token_word: &[bool],
        arg_expand_in: &[bool],
        word_fragments: &[Vec<crate::segmenter::WordFragment>],
        scope_path: &[usize],
    ) {
        if argv_texts.is_empty() || arg_tokens_in.is_empty() {
            return;
        }
        if arg_expand_in.first() == Some(&true)
            && let Some(whole) = self.unpacked_head(
                argv_texts,
                arg_tokens_in,
                single_token_word,
                arg_expand_in,
                word_fragments,
            )
        {
            self.process_command(
                &whole.texts,
                &whole.argv,
                &whole.single_token_word,
                whole.expand_word.as_deref().unwrap_or(&[]),
                &whole.word_fragments,
                scope_path,
            );
            return;
        }
        match self.unpacked_options(
            argv_texts,
            arg_tokens_in,
            single_token_word,
            arg_expand_in,
            scope_path,
        ) {
            Some(whole) => {
                self.unpacked_heads.insert(arg_tokens_in[0].span.start());
                self.process_plain_command(
                    &whole.texts,
                    &whole.argv,
                    &whole.single_token_word,
                    whole.expand_word.as_deref().unwrap_or(&[]),
                    &whole.word_fragments,
                    scope_path,
                );
            }
            None => self.process_plain_command(
                argv_texts,
                arg_tokens_in,
                single_token_word,
                arg_expand_in,
                word_fragments,
                scope_path,
            ),
        }
    }

    /// [`Self::process_command`] for a call with every option a word of its own.
    fn process_plain_command(
        &mut self,
        argv_texts: &[String],
        arg_tokens_in: &[Token],
        single_token_word: &[bool],
        arg_expand_in: &[bool],
        word_fragments: &[Vec<crate::segmenter::WordFragment>],
        scope_path: &[usize],
    ) {
        // See `AnalyserState::presubstituted_args`: taken (and reset) so only
        // *this* command level skips the substitution re-walks below.
        let presubstituted_args = std::mem::take(&mut self.presubstituted_args);
        let cmd_name = argv_texts[0].as_str();
        // Safe-interpreter visibility gate: a command
        // hidden in the enclosing safe interpreter never executes — see
        // `safe_interp_visibility_gate`'s doc for the full rationale.
        if self.safe_interp_visibility_gate(cmd_name, arg_tokens_in[0]) {
            return;
        }
        let args = argv_texts.get(1..).unwrap_or(&[]);
        let arg_tokens = arg_tokens_in.get(1..).unwrap_or(&[]);
        let arg_single = single_token_word.get(1..).unwrap_or(&[]);
        // Bracket-substitution indirection invisible to the
        // gate above — see `check_indirect_hiding`'s doc.
        if self.check_indirect_hiding(argv_texts, arg_tokens_in, arg_expand_in, scope_path) {
            return;
        }
        // Record this invocation so the post-walk
        // ``emit_unresolved_command_diagnostics`` (W123) can iterate
        // every command head the analyser visited.  ``inv.range``
        // anchors at the command-head token so the W123 message
        // points at the unresolved name rather than the whole
        // command line.
        let cmd_tok = arg_tokens_in[0];
        // Record TclOO / registry instance creation (`set v [Cls new]`,
        // `Cls create inst`) regardless of structure-only mode: cheap map
        // bookkeeping against `all_classes` (already populated structurally)
        // with no diagnostic emission, and the LSP's project-wide
        // semantic-token aggregation (`FileTokenFacts`, built in
        // structure-only mode for cost reasons) needs `instance_classes` /
        // `created_instance_commands` so a `CLASS create NAME` bareword
        // dispatch resolves its class without paying for a full analysis.
        let creation_ns = self.command_resolution_namespace(scope_path);
        self.record_instance_creation(cmd_name, args, &creation_ns, cmd_tok.span.start());
        self.note_object_teardown(cmd_name, args, &creation_ns, cmd_tok.span.start());
        // Structure-only mode (item-tree extraction) skips every diagnostic /
        // cross-feature recording pass below — they don't affect the declared
        // proc / class / alias / ensemble structure and are the bulk of the
        // per-command cost.  The structural handlers further down still run, so
        // `file_decls` is identical to a full `analyse` (gated by the
        // `file_decls_corpus` corpus test).
        let enclosing = self.interpreter_execution;
        if !self.structure_only {
            // A `${ns}::setdef`-shaped head is only *written* dynamically —
            // when `ns` is a constant that dominates this call the target is
            // as statically determined as a literal one, so resolution runs
            // on the folded name.  A head that cannot be
            // folded keeps its written text and resolves to nothing, exactly
            // as before.
            let head = self.resolve_dynamic_command_head(
                cmd_name,
                cmd_tok,
                single_token_word.first().copied().unwrap_or(false),
                scope_path,
            );
            let resolved = self.resolve_command_qualified_name(&head, scope_path);
            let arg_count = call_arg_count(args, arg_expand_in);
            // A folded head resolves to a real command, but its span is not
            // the written name — `${ns}::setdef` spells only the tail — so it
            // is a *reference*, never a rename target: overwriting the span
            // would splice the new name over the substitution itself.
            let folded = matches!(head, std::borrow::Cow::Owned(_));
            // A folded head's *written* name (`${ns}::setdef`) is not the
            // `{ns}::{name}` shape `finalise_invocation_resolutions` recovers
            // the calling namespace from, so that pass cannot rebuild this
            // call's candidate list — and without one it also cannot demote
            // the walk's local-first guess to the global candidate Tcl really
            // dispatches to.  `set ns tk; ${ns}::setdef …` inside `::tk` was
            // left pinned to the non-existent `::tk::tk::setdef`, so
            // find-references from `::tk::setdef`'s own declaration missed the
            // call while go-to-definition (which re-resolves from the cursor)
            // found it.  The folded name *is*
            // known here, so the list is built now and finalise settles
            // against it instead of rebuilding.  The `namespace path` read
            // here is the walk's current one: a path declared *later* in the
            // file is not retro-applied to a folded head (every other
            // walk-time resolution has the same horizon; finalise's own
            // rebuild is what normally widens it).
            let folded_candidates = self.folded_head_candidates(&head, folded, scope_path);
            // What is left after `unpacked_head` can't be read word by word.
            let unread_head =
                arg_expand_in.first() == Some(&true) && cmd_tok.kind == TokenType::Str;
            let subcommand_word = self.literal_subcommand_word(
                args.first().map(String::as_str),
                arg_tokens_in.get(1).copied(),
                arg_expand_in.get(1).copied().unwrap_or(false),
            );
            self.result.command_invocations.push(
                crate::signature_scan::types::SignatureCommandInvocation {
                    name: cmd_name.to_string(),
                    range: cmd_tok.span,
                    resolved_qualified_name: Some(resolved.clone()),
                    resolved_user_definition: false,
                    resolution_candidates: folded_candidates,
                    argc: arg_count,
                    callback_arity: None,
                    callback_baked_args: 0,
                    indirect: folded,
                    rename_safe: true,
                    existence_probe: unread_head,
                    is_mathfunc_call: false,
                    ensemble_dispatch: None,
                    subcommand_word,
                    command_end: arg_tokens_in
                        .last()
                        .map(|&word| word_end(&self.source, word)),
                },
            );
            // iRules ``call PROC ARG...`` — record an additional
            // ``CommandInvocation`` for the target proc so that
            // references, rename, and call-hierarchy see through the
            // indirection.
            self.record_irules_call_invocation(cmd_name, args, arg_tokens_in, scope_path);

            let site = DispatchSite {
                cmd_name,
                args,
                arg_tokens,
                arg_single,
                arg_expand_in,
                cmd_tok,
                scope_path,
                presubstituted_args,
            };
            self.analyse_command_arguments(&site, arg_tokens_in, word_fragments);

            // Record variable-as-command and
            // command-substitution-as-command call sites so the
            // post-walk W307 / W308 emitters can resolve them.
            self.record_var_or_cmd_command_site(VarOrCmdSite {
                cmd_name,
                cmd_tok,
                head_expanded: arg_expand_in.first().copied().unwrap_or(false),
                args,
                arg_tokens,
                arg_expand: arg_expand_in.get(1..).unwrap_or(&[]),
                scope_path,
            });

            // W125 (orphaned control-flow keyword) and IRULE5005 (direct
            // iRules-proc call without `call`) — both key off whether the
            // command head resolves to a user proc, so they share one
            // resolution.
            self.emit_proc_resolution_diagnostics(cmd_name, args, cmd_tok, scope_path);

            // When the constructor's class head is a `$var` reference
            // instead of a literal bareword, defer to the flow-sensitive
            // value model rather than dropping the
            // instance's class entirely.
            self.record_pending_instance_class_site(cmd_name, args, arg_tokens);

            // Registry-owned expression arguments must be diagnosed before
            // body-owning handlers take their early-return paths.
            let expanded = arg_expand_in.get(1..).unwrap_or(&[]);
            let fragments = word_fragments.get(1..).unwrap_or(&[]);
            self.dispatch_expr_arguments(cmd_name, args, arg_tokens, expanded, cmd_tok, fragments);
            // W105 likewise, so a body a hook handler walks itself (`proc`,
            // `foreach`, `catch`, …) is checked like any other.
            let words =
                BodyWords::after_head(args, arg_tokens, arg_single, word_fragments, expanded);
            self.emit_w105_at_body_roles(cmd_name, cmd_tok, words, scope_path);

            // Dispatch-site diagnostic emitters (W302 / W001 / E004 / W101
            // / W304 / W004 / E002-E003).  Extracted from this function so
            // it stays within the line budget; see the method for the
            // per-code rationale and ordering.  Run before the
            // early-returning handlers so option-bearing / body-owning
            // commands still get checked.
            self.emit_dispatch_site_diagnostics(&site);
        } // end `if !self.structure_only`

        let words = WordFacts {
            single: arg_single,
            expanded: arg_expand_in.get(1..).unwrap_or(&[]),
        };
        self.dispatch_command_handlers(cmd_name, args, arg_tokens, words, cmd_tok, scope_path);
        self.interpreter_execution = enclosing;
    }

    /// Record argument references before diagnosing their nested commands.
    fn analyse_command_arguments(
        &mut self,
        site: &DispatchSite<'_>,
        arg_tokens_in: &[Token],
        word_fragments: &[Vec<crate::segmenter::WordFragment>],
    ) {
        let DispatchSite {
            cmd_name,
            args,
            arg_tokens,
            arg_single,
            arg_expand_in,
            cmd_tok,
            scope_path,
            presubstituted_args,
        } = *site;
        // Walk every argument's source slice for ``[cmd ...]``
        // substitutions and record each nested head as its own
        // ``CommandInvocation``.
        let nested_syntax = NestedSyntax::default();
        if !presubstituted_args {
            self.record_nested_invocations_from_args(
                cmd_name,
                args,
                arg_tokens_in,
                scope_path,
                &nested_syntax,
            );
        }

        // Record `ArgRole::CommandPrefix` callback heads (`lsort -command
        // myCompare`, `trace add … cb`) as command invocations too, so
        // find-references / rename / call-hierarchy / code-lens / W123 /
        // callback-arity see the callback exactly like a direct call.
        let expanded = arg_expand_in.get(1..).unwrap_or(&[]);
        let words = CommandPrefixWords::source_less(args, arg_tokens, arg_single, expanded);
        // An imported head names the same slots as its qualified spelling.
        let imported = self.imported_registry_command(cmd_name, scope_path);
        let head = imported.as_deref().unwrap_or(cmd_name);
        self.record_command_prefix_invocations(head, words, scope_path);

        // Record `ArgRole::CommandName` arguments (`info body PROC`,
        // `namespace which -command NAME`) — a bare command name held as
        // data — as command invocations too, so the named command is
        // reached by find-references / go-to-definition / rename without
        // any arity check (it is introspected, not called).
        self.record_command_name_invocations(cmd_name, args, arg_tokens, scope_path);

        // The occurrence tables the registry's *argument roles* produce —
        // namespace names and computed variable names.
        self.record_arg_role_facts(cmd_name, args, arg_tokens, arg_single, scope_path);

        // Reuse the same positioned syntax for diagnostics in substitutions
        // and braced expressions.
        if !presubstituted_args {
            self.run_nested_command_diagnostics(
                arg_tokens_in,
                word_fragments,
                scope_path,
                &nested_syntax,
            );
            self.run_nested_expr_diagnostics(
                (cmd_name, &cmd_tok),
                args,
                arg_tokens,
                scope_path,
                &nested_syntax,
            );
        }
    }

    /// Run E006 for the argument shapes the active command spec identifies as
    /// formal lists and static-variable lists. This is deliberately a
    /// registry-only query, including resolver-defined roles and nested lambda
    /// literals.
    fn emit_formal_parameter_list_diagnostics(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let parameter_indices =
            registry.arg_indices_for_role(cmd_name, &arg_refs, ArgRole::ParamList);
        super::diagnostics::emit_invalid_formal_parameter_list_diagnostics(
            self,
            args,
            arg_tokens,
            &parameter_indices,
        );
        let static_indices =
            registry.arg_indices_for_role(cmd_name, &arg_refs, ArgRole::StaticVarList);
        super::diagnostics::emit_invalid_static_variable_list_diagnostics(
            self,
            args,
            arg_tokens,
            &static_indices,
        );
        let lambda_indices =
            registry.arg_indices_for_role(cmd_name, &arg_refs, ArgRole::LambdaLiteral);
        super::diagnostics::emit_invalid_lambda_parameter_list_diagnostics(
            self,
            args,
            arg_tokens,
            &lambda_indices,
        );
    }

    /// Record an iRules `call PROC ARG...`'s target as its own
    /// `CommandInvocation` so references / rename / call-hierarchy see
    /// through the indirection. Extracted from [`Self::process_command`]
    /// so it stays within the line budget.
    fn record_irules_call_invocation(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens_in: &[Token],
        scope_path: &[usize],
    ) {
        if !self.profile.is_irules()
            || !self.registry.as_deref().is_some_and(|registry| {
                registry.get(cmd_name).is_some_and(|spec| {
                    spec.traits
                        .contains(tcl_registry::Traits::INVOKES_USER_PROC)
                })
            })
        {
            return;
        }
        let (Some(target_name), Some(target_tok)) = (args.first(), arg_tokens_in.get(1).copied())
        else {
            return;
        };
        let resolved = self.resolve_command_qualified_name(target_name, scope_path);
        self.result.command_invocations.push(
            crate::signature_scan::types::SignatureCommandInvocation {
                name: target_name.clone(),
                range: target_tok.span,
                resolved_qualified_name: Some(resolved),
                resolved_user_definition: false,
                resolution_candidates: Vec::new(),
                // iRules `call PROC ...` indirection — arity not
                // cross-file-checked here; skip conservatively.
                argc: None,
                callback_arity: None,
                callback_baked_args: 0,
                indirect: false,
                rename_safe: true,
                existence_probe: false,
                is_mathfunc_call: false,
                ensemble_dispatch: None,
                subcommand_word: None,
                command_end: None,
            },
        );
    }

    /// Typed per-command dispatch for [`Self::process_command`].
    ///
    /// Which handler family owns a command form is registry data — the
    /// [`AnalyserHookId`] stamped on the `CommandSpec` (or, for the
    /// subcommand-shaped families like `namespace eval` / `dict for` /
    /// `interp alias`, on the `SubCommand`) — so the dispatch is one
    /// typed `match`, not a chain of name-guarded calls.  The
    /// early-return families stop the walk by returning `true`; the void
    /// families fall through to the shared
    /// tail: the registry-role-driven handlers that consider every
    /// command (`VarWrite` bindings, symbol definers, the tcllib
    /// `::import` wrapper idiom) and the generic `ArgRole::Body`
    /// recursion.
    fn dispatch_command_handlers(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        words: WordFacts<'_>,
        cmd_tok: Token,
        scope_path: &[usize],
    ) {
        // IRULE5001's debug gate spans everything below: the hook handlers
        // that own their own body walk (`switch`, `foreach`, `catch`) and the
        // generic `ArgRole::Body` recursion (`if`, `while`, `for`, `try`)
        // alike. Bracketing the whole dispatch is what makes nested bodies
        // inherit the gate.
        let gated = self.irules_debug_gate_opens(cmd_name, args);
        if gated {
            self.irules_debug_gate_depth += 1;
        }
        self.dispatch_command_handlers_inner(
            cmd_name, args, arg_tokens, words, cmd_tok, scope_path,
        );
        if gated {
            self.irules_debug_gate_depth -= 1;
        }
    }

    /// Record each post-head word's value for
    /// [`Self::rename_destination_exists`], or the first word whose value
    /// cannot be resolved.
    fn note_data_words(
        &mut self,
        (cmd_name, head_tok): (&str, Token),
        args: &[String],
        arg_tokens: &[Token],
        words: WordFacts<'_>,
        scope_path: &[usize],
    ) {
        let unresolved_at = |analyser: &mut Self, at: u32| {
            analyser.first_unresolved_data_word = Some(
                analyser
                    .first_unresolved_data_word
                    .map_or(at, |first| first.min(at)),
            );
        };
        let registry = self.registry.clone();
        let spec = registry.as_deref().and_then(|r| r.get(cmd_name));
        // Code from outside the document may delete any command: a sourced
        // file, or a command neither the registry nor this document declares.
        if (head_tok.span.end() as usize) <= self.source.len()
            && (spec.is_some_and(|spec| spec.traits.contains(tcl_registry::Traits::SOURCES_FILE))
                || (spec.is_none() && !self.document_declares_command(cmd_name, scope_path)))
        {
            unresolved_at(self, head_tok.span.start());
        }
        let arg_texts: Vec<&str> = args.iter().map(String::as_str).collect();
        let roles = |role| {
            registry
                .as_deref()
                .map_or_default(|r| r.arg_indices_for_role(cmd_name, &arg_texts, role))
        };
        let (bodies, exprs) = (
            roles(tcl_registry::ArgRole::Body),
            roles(tcl_registry::ArgRole::Expr),
        );
        for (idx, text) in args.iter().enumerate() {
            let Some(tok) = arg_tokens.get(idx).copied() else {
                continue;
            };
            // A word outside the walked source (a synthesised call) has no
            // spelling to read.
            if tok.span.end() as usize > self.source.len() {
                continue;
            }
            let at = tok.span.start();
            let braced =
                tok.kind == TokenType::Str && words.single.get(idx).copied().unwrap_or(false);
            // A braced script or expression is walked, and its own commands
            // record their words; any other script runs unseen.
            if bodies.contains(&idx) {
                if !braced {
                    unresolved_at(self, at);
                }
                continue;
            }
            if braced && exprs.contains(&idx) {
                continue;
            }
            let value = if words.expanded.get(idx).copied().unwrap_or(false) {
                None
            } else {
                self.resolve_dynamic_word(
                    text,
                    Some(tok),
                    words.single.get(idx).copied().unwrap_or(false),
                    scope_path,
                )
            };
            // A braced word is literal; any other reads its escapes.
            let value = value.map(|value| {
                if tok.kind != TokenType::Str && value.contains('\\') {
                    tcl_lexer::backslash_subst(&value).into_owned()
                } else {
                    value
                }
            });
            match value {
                // A string may later run as a script (`set s "rename b {}";
                // eval $s`): every name in it counts, and a command
                // substitution in it may compute any name.
                Some(value) if value.contains(char::is_whitespace) => {
                    if value.contains('[') {
                        unresolved_at(self, at);
                        continue;
                    }
                    self.data_strings.push((at, value));
                }
                Some(value) => self.note_data_word(&value, at),
                None => unresolved_at(self, at),
            }
        }
    }

    /// Whether the scoped environment of the body being walked has a command
    /// `cmd_name` of its own, which hides the global or imported one.
    fn body_scope_owns(&self, cmd_name: &str) -> bool {
        self.body_scope_stack
            .last()
            .is_some_and(|env| env.is_command(cmd_name))
    }

    fn note_data_word(&mut self, value: &str, at: u32) {
        let name = crate::naming::normalise_qualified_name(value);
        self.data_word_offsets
            .entry(crate::naming::key_tail(&name).to_owned())
            .or_default()
            .push(at);
    }

    /// Whether a procedure or class this document has declared so far is
    /// what `cmd_name` calls.
    fn document_declares_command(&self, cmd_name: &str, scope_path: &[usize]) -> bool {
        let ns = self.command_resolution_namespace(scope_path);
        crate::naming::bareword_resolution_candidates(&ns, cmd_name)
            .iter()
            .any(|qname| {
                self.result.all_procs.contains_key(qname)
                    || self.result.all_classes.contains_key(qname)
            })
    }

    /// The dispatch itself — see [`Self::dispatch_command_handlers`], which
    /// wraps this in IRULE5001's debug-gate bracket.
    fn dispatch_command_handlers_inner(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        words: WordFacts<'_>,
        cmd_tok: Token,
        scope_path: &[usize],
    ) {
        let arg_single = words.single;
        self.note_data_words((cmd_name, cmd_tok), args, arg_tokens, words, scope_path);
        if self.body_scope_owns(cmd_name) {
            return;
        }
        if self.dispatch_analyser_hook(cmd_name, args, arg_tokens, words, cmd_tok, scope_path) {
            return;
        }

        // The scope aliases the call's state transitions state — `global`,
        // `variable`, `upvar`, `namespace upvar`, a pack command's alias
        // facts — resolved over the words' source facts, so a computed word
        // reaches the registry resolver as computed.
        self.apply_invocation_transitions(cmd_name, args, arg_tokens, words, scope_path);
        // The loop and output variables the call's roles name (`foreach`'s
        // var lists, `dict for`'s pair, `lassign`, `scan`, `regexp`, `incr`,
        // `append`, …), so completion/hover/definition see the bound names.
        self.handle_var_binding_command(cmd_name, args, arg_tokens, scope_path);
        // A direct one-target write of a value word (`set name value`) binds
        // its name to that word — the constant-string environment, a
        // created interpreter's key and the search-path record — from the
        // registry's `CellWrite` declaration, not the command's spelling.
        self.bind_value_word_assignment(cmd_name, args, arg_tokens, arg_single, scope_path);
        // Registry symbol-definer commands (`tcltest::test NAME …`) contribute a
        // lightweight named definition to the outline.  Void handler — it only
        // records the symbol; the body still recurses via the generic
        // `ArgRole::Body` walk below.
        // Definition and body descriptors are registry semantics, so read the
        // document's offset-keyed identity before asking either one.  This is
        // what lets an iRules event handler reached through a proven alias or
        // rename contribute the same outline/context as `when`, while a
        // spelling a user `proc` took over cannot inherit `when`'s body.
        let descriptor_name = self
            .head_identities
            .head_words(cmd_name, cmd_tok.span.start())
            .resolved
            .to_owned();
        self.handle_defines_symbol(&descriptor_name, args, arg_tokens, arg_single, scope_path);
        self.record_test_case(
            &descriptor_name,
            args,
            arg_tokens,
            words,
            cmd_tok,
            scope_path,
        );
        // The tcllib `<NS>::import <alias>` wrapper idiom — recognised by
        // the call's own `::import` tail, not a registry name.
        self.handle_tcllib_import_wrapper(cmd_name, cmd_tok, args, scope_path);

        // Generic body recursion via the command registry's
        // `ArgRole::Body`.  Picks up `if` / `while` / `for` / `when` /
        // `eval` / `uplevel` / `subst` / etc. — every command whose
        // registry spec marks an argument index as `BODY`, each body
        // walked at the depth its clause timing (or, without a clause
        // grammar, the command's traits) gives it.  The early-return hook
        // arms above already consumed the commands that own their body
        // walk (proc, oo::class, oo::define, namespace eval, foreach,
        // switch, catch), so this loop only fires for the rest — `try`
        // among them since its hook retired.
        //
        // For `when EVENT { body }` the iRules dialect spec
        // marks arg 1 as BODY; set `current_event` for the body
        // walk so race-detection diagnostics see the event name.
        self.dispatch_body_arguments(
            &descriptor_name,
            args,
            arg_tokens,
            words,
            cmd_tok,
            scope_path,
        );
    }

    /// Resolve the [`AnalyserHookId`] for a command head through the shared
    /// registry/context owner. A leading global qualifier on a rootable
    /// command (`::proc`, `::set`, `::namespace`, …) denotes the same exact
    /// registry binding as its bare spelling; method-context-only commands
    /// without a global form are rejected by the registry's rooted-fallback
    /// policy. Subcommand selection remains exact.
    ///
    /// Outside an `analyse*` run (unit harnesses drive handlers on a
    /// bare `Analyser::new()`) the shared core registry stands in for
    /// the stashed dialect-aware one.
    pub(in crate::analyser) fn resolve_analyser_hook(
        &self,
        cmd_name: &str,
        args: &[String],
    ) -> Option<tcl_registry::hooks::AnalyserHookId> {
        self.resolve_analyser_hook_call(cmd_name, args)
            .map(|resolved| resolved.hook)
    }

    /// `cmd_name args…` over its words' source facts
    /// ([`source_invocation_word`]), ready to resolve — so a registry
    /// resolver abstains exactly where the source is not static.
    pub(super) fn source_call<'a>(
        &self,
        cmd_name: &'a str,
        args: &'a [String],
        arg_tokens: &[Token],
        expanded: &[bool],
    ) -> SourceCall<'a> {
        SourceCall {
            registry: self.registry.clone().unwrap_or_else(fallback_registry),
            context: self.context.clone(),
            head: cmd_name,
            words: args
                .iter()
                .enumerate()
                .map(|(index, text)| {
                    source_invocation_word(
                        text,
                        arg_tokens.get(index),
                        expanded.get(index).copied().unwrap_or(false),
                    )
                })
                .collect(),
        }
    }

    /// `[head word…]`'s words when `text` is exactly one bracketed command
    /// substitution, read as a Tcl list — braced words are the literal they
    /// spell, a bare word carrying `$` or `[` is computed — ready to resolve.
    /// `None` when `text` is not one substitution, its head is computed, or
    /// its words are not a well-formed list (an incomplete edit, or a word
    /// the list grammar cannot split, names no call).
    pub(super) fn substitution_call<'a>(&self, text: &'a str) -> Option<SourceCall<'a>> {
        let words = substitution_elements(text)?;
        let (&(head, head_braced), rest) = words.split_first()?;
        if !head_braced && crate::naming::is_dynamic_word(head) {
            return None;
        }
        Some(SourceCall {
            registry: self.registry.clone().unwrap_or_else(fallback_registry),
            context: self.context.clone(),
            head,
            words: rest
                .iter()
                .map(|&(word, braced)| {
                    if braced || !crate::naming::is_dynamic_word(word) {
                        tcl_registry::InvocationWord::Literal(word)
                    } else {
                        tcl_registry::InvocationWord::Dynamic
                    }
                })
                .collect(),
        })
    }

    /// Apply the scope aliases the call's state transitions state
    /// ([`Self::apply_state_transitions`]), the call resolved over its words'
    /// source facts ([`Self::source_call`]).
    fn apply_invocation_transitions(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        words: WordFacts<'_>,
        scope_path: &[usize],
    ) {
        let call = self.source_call(cmd_name, args, arg_tokens, words.expanded);
        if let Some(invocation) = call.resolve()
            && invocation.semantics.state_transitions.is_declared()
        {
            self.apply_state_transitions(&invocation, args, arg_tokens, scope_path);
            if let Some(first) = arg_tokens.first() {
                self.record_created_command(&invocation, first.span.start(), scope_path);
            }
        }
    }

    fn record_interp_create(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        expanded: &[bool],
        scope_path: &[usize],
    ) {
        let transitions = self
            .source_call(cmd_name, args, arg_tokens, expanded)
            .state_transitions();
        if self.execution() == InterpreterExecution::Skipped {
            return;
        }
        let at_load = !self.scope_path_in_proc_body(scope_path);
        let proven = at_load && self.current_event.is_none() && self.execution().is_definite();
        let at = arg_tokens.first().map_or(0, |tok| tok.span.start());
        let body_site = (self.conditional_depth > 0 || !proven).then_some(at);
        if let Some(key) = self.created_interp_key(&transitions) {
            self.record_interp_event(
                key,
                words_extent(arg_tokens),
                !at_load,
                InterpEventKind::Create(self.execution()),
            );
        }
        self.handle_interp_create_command(&transitions, body_site, proven);
    }

    fn record_interp_delete(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        expanded: &[bool],
        scope_path: &[usize],
    ) {
        let transitions = self
            .source_call(cmd_name, args, arg_tokens, expanded)
            .state_transitions();
        self.handle_interp_delete_command(&transitions, words_extent(arg_tokens), scope_path);
    }

    /// Record a question about which interpreters exist. One whose path is not
    /// literal may be about any.
    fn record_interp_query(&mut self, args: &[String], arg_tokens: &[Token], scope_path: &[usize]) {
        let key = args
            .get(1)
            .filter(|path| !crate::naming::is_dynamic_word(path))
            .map_or_else(String::new, |path| self.qualified_interp_key(path));
        let in_body = self.scope_path_in_proc_body(scope_path);
        self.record_interp_event(
            key,
            words_extent(arg_tokens),
            in_body,
            InterpEventKind::Query,
        );
    }

    /// [`Self::resolve_analyser_hook`] plus the traits and the first operand
    /// position of the concrete spec / subcommand the head resolved to — one
    /// resolution, every fact.
    ///
    /// A handler reached through hook dispatch must read its command's traits
    /// and operand layout from *this* resolution rather than re-fetching a
    /// spec by literal name: the name test puts per-command knowledge back in
    /// the analyser, and it silently diverges the moment a dialect variant (or
    /// a subcommand) shares the hook. Traits are composed
    /// `spec.traits | sub.traits`, matching
    /// [`tcl_registry::CommandRegistry::invocation_traits`].
    pub(super) fn resolve_analyser_hook_call(
        &self,
        cmd_name: &str,
        args: &[String],
    ) -> Option<ResolvedAnalyserHook> {
        let registry = self.registry.clone().unwrap_or_else(fallback_registry);
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        // The selection primitive under invariant I4: with the
        // walk's resolved context carried, the head must prove its
        // binding under the document's environment before any analyser
        // hook is selected — an unprovided head (a version-gated command
        // outside the release window, an iRules-disabled builtin) takes
        // the generic path instead of a specialised handler. A harness
        // walk with no context keeps the store selection (NotRequired).
        let context = self
            .context
            .as_deref()
            .map(tcl_registry::model::ContextRegistry::context);
        let resolved =
            tcl_registry::model::resolve_call_in_context(&registry, context, cmd_name, &arg_strs)?;
        Some(ResolvedAnalyserHook {
            hook: resolved.analyser_hook?,
            argument_offset: usize::from(
                resolved.sub.is_some_and(|sub| sub.analyser_hook.is_some()),
            ),
            traits: resolved.spec.traits
                | resolved
                    .sub
                    .map_or_else(tcl_registry::Traits::empty, |sub| sub.traits),
        })
    }

    /// The registry identity of a definer head `cmd_name` invoked at `at`:
    /// the command a proven rename, alias or import binds it to, or the
    /// written spelling when the document states nothing or rebinds it.
    pub(super) fn definer_identity(&self, cmd_name: &str, at: u32) -> String {
        let resolved = self.head_identities.head_words(cmd_name, at).resolved;
        if resolved.is_empty() {
            cmd_name.to_owned()
        } else {
            resolved.to_owned()
        }
    }

    /// Walk the definition that a nested command without a stamped hook makes.
    fn dispatch_nested_definer(
        &mut self,
        (head, head_token): (&str, Token),
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        scope_path: &[usize],
    ) {
        let at = head_token.span.start();
        let definer = self.definer_identity(head, at);
        let _claimed = self
            .dispatch_renamed_oo_definer((head, at), args, arg_tokens, arg_single, scope_path)
            .unwrap_or_default()
            || (self.defines_positional_tcloo_class(head, at)
                && self
                    .handle_oo_define_command(&definer, args, arg_tokens, arg_single, scope_path))
            || self.handle_oo_class_command(head, args, arg_tokens, scope_path, head_token)
            || self.handle_snit_type_command(head, args, arg_tokens, scope_path)
            || self.handle_itcl_class_command(head, args, arg_tokens, scope_path)
            || self.handle_jim_class_command(head, args, arg_tokens, scope_path)
            || self.handle_jim_class_member_call(head, args, arg_tokens, scope_path);
    }

    /// Walk the definition that a proven alias or rename of `oo::define` or
    /// `oo::objdefine` makes, and say whether the handler owns its body; `None`
    /// for any other head.
    fn dispatch_renamed_oo_definer(
        &mut self,
        (head, at): (&str, u32),
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        scope_path: &[usize],
    ) -> Option<bool> {
        use tcl_registry::hooks::AnalyserHookId as Hook;
        let definer = self.definer_identity(head, at);
        if definer == head {
            return None;
        }
        match self.resolve_analyser_hook(&definer, args)? {
            Hook::OoDefine => Some(
                self.handle_oo_define_command(&definer, args, arg_tokens, arg_single, scope_path),
            ),
            Hook::OoObjdefine => {
                // `unseen_definition_may_add` judges the receiver's own methods
                // one by one, so these wider marks stay as they were.
                let marks = (
                    self.objdefined_vars.clone(),
                    self.objdefine_unresolved_receiver,
                );
                let owned = self.handle_oo_objdefine(args, arg_tokens, arg_single, scope_path);
                (self.objdefined_vars, self.objdefine_unresolved_receiver) = marks;
                Some(owned)
            }
            _ => None,
        }
    }

    /// Whether this head, written at byte offset `at`, resolves to a class
    /// definer with a positional name and a `TclOO` definition body. A
    /// spelling the document's command table hands to a user procedure is
    /// not the definer (#1956).
    pub(super) fn defines_positional_tcloo_class(&self, cmd_name: &str, at: u32) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let cmd_name = self.head_identities.head_words(cmd_name, at).resolved;
        let Some(spec) = registry.get(cmd_name) else {
            return false;
        };
        spec.defines_positional_tcloo_class()
            && self.context.as_deref().is_none_or(|context| {
                context
                    .context()
                    .resolve_spec(registry, cmd_name)
                    .is_some_and(|proved| std::ptr::eq(proved, spec))
            })
    }

    /// The clause plan of a call to `cmd_name` with `args`, resolved as the
    /// hook dispatch resolves heads: through the document's context when the
    /// walk carries one, and walked at its authoring point. `None` when the
    /// head resolves no descriptor or the descriptor no grammar.
    pub(super) fn clause_plan_in_context(
        &self,
        registry: &tcl_registry::CommandRegistry,
        cmd_name: &str,
        args: &[&str],
    ) -> Option<tcl_registry::ClausePlan> {
        let context = self
            .context
            .as_deref()
            .map(tcl_registry::model::ContextRegistry::context);
        tcl_registry::model::resolve_call_in_context(registry, context, cmd_name, args)?
            .clause_plan(
                args,
                context.map(tcl_registry::model::ResolvedContext::authoring_query),
            )
    }

    /// The single typed `match` over the resolved [`AnalyserHookId`].
    ///
    /// Returns `true` when the command was consumed by an early-return
    /// family (the caller stops, skipping the shared tail), `false`
    /// when the walk should continue — either a void family ran, or no
    /// hook (and no definition-grammar definer) matched.
    ///
    /// `for`, `try`, `dict for`, `dict update`, `incr`, `append`, `lappend`,
    /// `upvar`, `namespace upvar`, `global` and `variable` carry no stamp at
    /// all: their only command-specific knowledge is a position or a
    /// keyword a descriptor states, so they take the
    /// "no stamped family" branch above and fall straight through to the
    /// shared tail below like any other command with no hook — the generic
    /// body walk reads when each body runs from its clause plan (`for`'s
    /// `start` once, `next` and the body per iteration; `try`'s handler
    /// bodies `Selected`), `apply_invocation_transitions` resolves a scope
    /// alias as the invocation's `VariableCellAliasTransition`, and
    /// `handle_var_binding_command` binds a loop or bound variable — with
    /// `lappend auto_path DIR…`'s record, the list append's
    /// `var_elements_effect` states — from its `LoopVarList` / `VarWrite`
    /// role, and the generic body walk binds the variable lists a clause
    /// fills (`try`'s handler variables, a slot the flat roles leave out).
    #[allow(
        clippy::too_many_lines,
        reason = "exhaustive registry-hook dispatch (one arm per AnalyserHookId \
                  variant, so a new variant is a compile error until wired); \
                  splitting hurts readability, per classify_side_effects"
    )]
    fn dispatch_analyser_hook(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        words: WordFacts<'_>,
        cmd_tok: Token,
        scope_path: &[usize],
    ) -> bool {
        use tcl_registry::hooks::AnalyserHookId as Hook;
        let arg_single = words.single;
        let Some(ResolvedAnalyserHook {
            hook,
            argument_offset,
            ..
        }) = self.resolve_analyser_hook_call(cmd_name, args)
        else {
            let at = cmd_tok.span.start();
            if let Some(owned) = self.dispatch_renamed_oo_definer(
                (cmd_name, at),
                args,
                arg_tokens,
                arg_single,
                scope_path,
            ) {
                return owned;
            }
            // No stamped family — the definition-grammar-driven definers
            // (TclOO positional and metaclass definers, snit::type/widget,
            // itcl::class) get
            // their chance, then the tracked-interpreter-handle dispatch
            // (`sandbox eval { … }`, `cmd_name` never a registry name so it
            // can never reach a stamped hook the way literal `interp eval`
            // does).  Their registry/analysis-state conditions are disjoint
            // from every stamped hook and from each other (pinned by
            // tcl-registry's analyser-hook drift tests for the registry
            // ones), so running them only on the hookless path preserves the
            // dispatch order.
            let definer = self.definer_identity(cmd_name, cmd_tok.span.start());
            return (self.defines_positional_tcloo_class(cmd_name, cmd_tok.span.start())
                && self
                    .handle_oo_define_command(&definer, args, arg_tokens, arg_single, scope_path))
                || self.handle_oo_class_command(cmd_name, args, arg_tokens, scope_path, cmd_tok)
                || self.handle_snit_type_command(cmd_name, args, arg_tokens, scope_path)
                || self.handle_itcl_class_command(cmd_name, args, arg_tokens, scope_path)
                || self.handle_jim_class_command(cmd_name, args, arg_tokens, scope_path)
                || self.handle_jim_class_member_call(cmd_name, args, arg_tokens, scope_path)
                || self.handle_interp_handle_eval_command(cmd_name, args, arg_tokens, scope_path);
        };
        match hook {
            // Early-return families: the handler owns the whole command
            // (including its body walk) when it returns `true`.
            Hook::Proc => self.handle_proc_command_with_completion_owner(
                cmd_name,
                args,
                arg_tokens,
                words,
                scope_path,
                self.written_completion_head(cmd_tok, cmd_name)
                    .filter(|_| !self.profile.is_irules()),
            ),
            Hook::OptProc => self.handle_opt_proc_command(args, arg_tokens, arg_single, scope_path),
            // `interp eval path { … }` — the child interpreter's script is
            // analysed in an isolated scope; a `{}`/multi-word/dynamic shape
            // falls through to the generic body walk in the current scope.
            Hook::InterpEval => self.handle_interp_eval_command(args, arg_tokens, scope_path),
            Hook::OoDefine => {
                self.handle_oo_define_command(cmd_name, args, arg_tokens, arg_single, scope_path)
            }
            Hook::NamespaceEval => self.handle_namespace_eval_command_with_completion_owner(
                args,
                arg_tokens,
                arg_single,
                scope_path,
                self.written_completion_head(cmd_tok, cmd_name),
            ),
            // uplevel #0 { body } — opens a global-frame child scope so
            // the body's locals don't leak into the enclosing proc's
            // variable set.  Only the `#0` form is consumed; other
            // levels fall through to the generic body recursion.
            Hook::Uplevel => {
                let owner = self.written_completion_head(cmd_tok, cmd_name);
                let body = self.shifted_frame_body(owner, cmd_name, args, arg_tokens, arg_single);
                let enclosing = body.map(|body| self.set_event_control_body(owner, body));
                let handled = self.handle_uplevel_command(args, arg_tokens, scope_path);
                if let Some(enclosing) = enclosing {
                    self.event_control_body = enclosing;
                }
                if !handled {
                    self.open_uplevel_word_frame(cmd_name, args, arg_tokens, scope_path);
                }
                handled
            }
            // The handler walks its own body, so it opens the same capture
            // scope the generic body walk would.
            Hook::Foreach | Hook::Catch => {
                let body =
                    self.hooked_control_body(cmd_name, args, arg_tokens, arg_single, cmd_tok);
                let enclosing = body.map(|(owner, body)| self.set_event_control_body(owner, body));
                let handled = if hook == Hook::Catch {
                    self.handle_catch_command(args, arg_tokens, scope_path)
                } else {
                    self.handle_foreach_command(cmd_name, args, arg_tokens, scope_path)
                };
                if let Some(enclosing) = enclosing {
                    self.event_control_body = enclosing;
                }
                handled
            }
            Hook::Switch => self.handle_switch_command_with_completion_owner(
                cmd_name,
                args,
                arg_tokens,
                scope_path,
                self.written_completion_head(cmd_tok, cmd_name),
            ),
            // apply {{params} body} — owns its body walk (binds params,
            // analyses element 1) so the generic `ArgRole::Body`
            // recursion never mis-reads the parameter list as a command.
            Hook::Apply => self.handle_apply_command(
                args,
                arg_tokens,
                scope_path,
                self.written_completion_head(cmd_tok, cmd_name),
            ),

            // Void families: run the handler(s), then fall through to
            // the shared tail.
            Hook::InterpCreate => {
                self.record_interp_create(cmd_name, args, arg_tokens, words.expanded, scope_path);
                false
            }
            Hook::InterpDelete => {
                self.record_interp_delete(cmd_name, args, arg_tokens, words.expanded, scope_path);
                false
            }
            Hook::InterpQuery => {
                self.record_interp_query(args, arg_tokens, scope_path);
                false
            }
            Hook::InterpHide => {
                self.handle_interp_hide_command(args);
                false
            }
            Hook::InterpExpose => {
                self.handle_interp_expose_command(args);
                false
            }
            Hook::DictWith => {
                if !words.expanded.iter().any(|&expanded| expanded)
                    && let Some((operands, operand_tokens)) = args
                        .get(argument_offset..)
                        .zip(arg_tokens.get(argument_offset..))
                {
                    self.handle_dict_with_command(operands, operand_tokens, scope_path);
                }
                false
            }
            Hook::NamespaceEnsemble => {
                self.handle_namespace_ensemble(
                    args,
                    arg_tokens,
                    (arg_single, words.expanded),
                    scope_path,
                );
                false
            }
            Hook::InterpAlias => {
                self.handle_interp_alias_with_literal_arguments(
                    args,
                    scope_path,
                    cmd_tok.span.start(),
                    words.are_literal(arg_tokens),
                );
                false
            }
            Hook::OoObjdefine => self.handle_oo_objdefine(args, arg_tokens, arg_single, scope_path),
            Hook::PackageRequire => {
                self.handle_package_require(cmd_name, cmd_tok, args, arg_tokens);
                false
            }
            Hook::PackageProvide => {
                self.handle_package_provide(cmd_name, cmd_tok, args);
                false
            }
            Hook::PackageIfneeded => {
                self.handle_package_ifneeded(cmd_name, cmd_tok, args);
                false
            }
            Hook::PackagePrefer => {
                self.handle_package_prefer(cmd_tok, args);
                false
            }
            Hook::Source => {
                self.handle_source_command(args, arg_tokens, arg_single, scope_path);
                false
            }
            Hook::NamespaceImport => {
                self.handle_namespace_import_command(args, arg_tokens, scope_path);
                false
            }
            Hook::NamespaceExport => {
                self.handle_namespace_export_command(args, arg_tokens, scope_path);
                false
            }
            Hook::NamespaceForget => {
                self.handle_namespace_forget_command(args, arg_tokens, scope_path);
                false
            }
            Hook::NamespacePath => {
                self.handle_namespace_path_command(args, arg_tokens, scope_path);
                false
            }
            Hook::NamespaceUnknown => {
                self.handle_namespace_unknown_command(args);
                false
            }
            Hook::RegexPatternCapture => {
                self.handle_regex_pattern_capture(cmd_name, args, arg_tokens, scope_path);
                false
            }
            // ``load`` unconditionally flips ``has_dynamic_providers``:
            // it brings a shared library's commands into the interpreter
            // at runtime, which static W123 unknown-command analysis can
            // never predict.
            Hook::Load => {
                self.result.has_dynamic_providers = true;
                self.handle_load_command(args, arg_tokens);
                false
            }
            // A *static* ``rename OLD NEW`` is recorded precisely by
            // ``handle_rename`` (``NEW`` resolves to whatever ``OLD``
            // denoted, including its arity) — only a genuinely *dynamic*
            // rename (``rename $x y`` / ``rename x [y]``) falls back to
            // the same conservative flag as ``load``, matching
            // ``command_binding.rs``'s wildcard-collapse convention for
            // the identical shape.
            Hook::Rename => {
                if self.handle_rename(
                    args,
                    arg_tokens,
                    arg_single,
                    scope_path,
                    cmd_tok.span.start(),
                ) {
                    self.result.has_dynamic_providers = true;
                }
                false
            }
        }
    }

    /// Emit the two diagnostics that key off whether the command head
    /// resolves to a user proc:
    ///
    /// - **W125** (Warning) — an orphaned control-flow keyword
    ///   (`else` / `elseif` / `then` / `on` / `trap` / `finally`) used as a
    ///   standalone command.  This almost always means a misplaced newline
    ///   split its parent `if` / `try` (`}\nelse {` instead of `} else {`).
    ///   Suppressed when a user proc *or* a registry command of the same
    ///   name shadows the keyword.
    /// - **IRULE5005** (Error) — a user proc invoked directly inside an
    ///   iRules event body, where Tcl-on-TMM requires `call PROC ARGS`.
    ///   Ships a `call PROC`-rewrite [`CodeFix`].
    ///
    /// The proc is resolved once and shared between both checks.
    pub(super) fn emit_proc_resolution_diagnostics(
        &mut self,
        cmd_name: &str,
        args: &[String],
        cmd_tok: Token,
        scope_path: &[usize],
    ) {
        let resolves_to_proc = self.resolve_proc_call(cmd_name, scope_path).is_some();

        if !resolves_to_proc
            && let Some(parent) = tcl_registry::clause_grammar::owner_of_keyword(cmd_name)
            && self
                .registry
                .as_ref()
                .is_none_or(|r| r.get(cmd_name).is_none())
        {
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W125,
                    cmd_tok.span,
                    format!(
                        "\"{cmd_name}\" used as standalone command — should be part of \
                     \"{parent}\" (check for misplaced newline)"
                    ),
                    Severity::Warning,
                ));
        }

        let irules_proc_dispatch_context = self.profile.is_irules()
            && matches!(
                self.irules_execution_context(scope_path),
                tcl_registry::events::IrulesExecutionContext::EventBody
                    | tcl_registry::events::IrulesExecutionContext::ProcedureBody
            );
        if resolves_to_proc && irules_proc_dispatch_context {
            let suffix = if args.is_empty() {
                String::new()
            } else {
                format!(" {}", args.join(" "))
            };
            self.result.diagnostics.push(
                crate::analyser::types::Diagnostic::new(
                    DiagCode::Irule5005,
                    cmd_tok.span,
                    format!("iRules procs must be invoked with 'call': call {cmd_name}{suffix}"),
                    Severity::Error,
                )
                .with_fixes(vec![CodeFix {
                    span: cmd_tok.span,
                    new_text: format!("call {cmd_name}"),
                    description: format!("Use 'call {cmd_name}'"),
                    // IRULE5005: routing the call through `call` is required for an
                    // iRules proc, but the analyser cannot prove the head resolves to a
                    // proc rather than to a renamed or aliased command.
                    safety: crate::irules_checks::FixSafety::RequiresReview,
                }]),
            );
        }
    }

    /// The script-injection family — a script or command line built by
    /// concatenating substituted words, which the interpreter then re-parses.
    ///
    /// Grouped out of [`Self::emit_dispatch_site_diagnostics`] because they
    /// are one subject with one shared argument shape, and because that
    /// dispatcher is at its line budget.
    fn emit_injection_diagnostics(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) {
        self.emit_w101_eval_string_concat(cmd_name, args, arg_tokens, arg_single);
        self.emit_w102_subst_injection(cmd_name, args, arg_tokens);
        self.emit_w103_open_pipeline(cmd_name, args, arg_tokens, arg_single);
        self.emit_w300_source_variable(cmd_name, args, arg_tokens);
        self.emit_w309_eval_subst_double_decode(cmd_name, args, arg_tokens);
        self.emit_w301_uplevel_injection(cmd_name, args, arg_tokens, arg_single);
        self.emit_w312_interp_eval_injection(cmd_name, args, arg_tokens, arg_single);
    }

    /// Registry-owned literal/value diagnostics. Kept as one dispatch-site
    /// group so adding a registry validator does not grow the main diagnostic
    /// dispatcher; none of these consumers knows a command name.
    fn emit_registry_argument_diagnostics(&mut self, site: &DispatchSite<'_>) {
        if !site.presubstituted_args {
            let call = super::diagnostics::CallWords {
                cmd_name: site.cmd_name,
                cmd_tok: site.cmd_tok,
                args: site.args,
                arg_tokens: site.arg_tokens,
                arg_single: site.arg_single,
                arg_expand_in: site.arg_expand_in,
                scope_path: site.scope_path,
            };
            self.emit_irules_advisory(call);
            self.emit_regex_command_diagnostics(call, &[], |_| None);
        }
        self.emit_w127_closed_values(
            site.cmd_name,
            site.args,
            site.arg_tokens,
            site.arg_expand_in.get(1..).unwrap_or(&[]),
            site.cmd_tok,
            site.scope_path,
        );
        self.emit_w146_literal_argument_validation(
            site.cmd_name,
            site.args,
            site.arg_tokens,
            site.arg_single,
            site.arg_expand_in.get(1..).unwrap_or(&[]),
            site.scope_path,
        );
    }
    /// Whether a local procedure supplies the list command at this site.
    pub(super) fn list_bounds_shadowed(
        &self,
        head: &str,
        at: u32,
        scope_path: Option<&[usize]>,
    ) -> bool {
        if self.result.all_procs.is_empty() {
            return false;
        }
        let context = self.analysis_context();
        let Some(intrinsic) = super::bounds_checks::list_bounds_intrinsic(&context, head) else {
            return false;
        };
        let ns = scope_path.map_or_else(
            || super::scope::command_resolution_namespace_at(&self.result.global_scope, at),
            |path| self.command_resolution_namespace(path),
        );
        // Tcl 8.4 compiles a namespace script's list reads against the
        // command table that exists on entry to the script.
        let lookup_at = if intrinsic == tcl_registry::IntrinsicId::ListIndex
            && matches!(
                context.context().authoring_query().core.nearest(),
                Some((tcl_dialect::model::Family::Tcl, _))
            )
            && self.profile.runtime_version() == Some(tcl_dialect::TclVersion::V8_4)
        {
            let root = &self.result.global_scope;
            scope_path
                .map_or_else(
                    || Some(super::scope::innermost_scope_at(root, at)),
                    |path| super::scope::scope_at(root, path),
                )
                .filter(|scope| scope.kind == super::types::ScopeKind::Namespace)
                .and_then(|scope| scope.body_span)
                .map_or(at, tcl_lexer::Span::start)
        } else {
            at
        };
        self.has_live_user_proc_at(head, &ns, lookup_at)
    }

    /// Whether a local procedure supplies one of the commands `heads` at `at`.
    pub(super) fn is_shadowed_at(&self, heads: &[String], at: u32) -> bool {
        let ns = super::scope::command_resolution_namespace_at(&self.result.global_scope, at);
        heads
            .iter()
            .any(|head| self.has_live_user_proc_at(head, &ns, at))
    }

    fn has_live_user_proc_at(&self, head: &str, namespace: &str, at: u32) -> bool {
        if self.result.all_procs.is_empty() {
            return false;
        }
        self.candidates_include_live_proc(
            &crate::naming::bareword_resolution_candidates(namespace, head),
            at,
        )
    }

    fn candidates_include_live_proc(&self, candidates: &[String], at: u32) -> bool {
        candidates
            .iter()
            .any(|name| self.live_proc_binding(name, at))
    }

    pub(super) fn live_proc_binding(&self, name: &str, at: u32) -> bool {
        self.result.proc_declarations(name).any(|def| {
            let defined_at = def.name_span.start();
            super::indirection::in_effect(&self.result, defined_at, at)
                && self.fact_live_for_call(name, defined_at, at)
        })
    }

    /// The bounds family for one dispatch site: the loop-termination
    /// candidate (W240 / W241 / W242, resolved once the CFG/SSA pass has the
    /// solver's branch facts), W230 / W232 index bounds, W231 `lset` bounds,
    /// and W232 string indices.
    ///
    /// Grouped so the shared per-command dispatch stays readable; each check
    /// is independent and every one of them takes the registry rather than
    /// recognising a command by name. The loop checks take the document's
    /// command surface, so a stub declaring `-loop` is checked as `while` is.
    fn emit_bounds_family_diagnostics(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        head: Token,
        scope_path: &[usize],
    ) {
        let registry = self.registry.as_deref();
        let grammar = self.grammar();
        let surface = registry.map(|registry| self.command_surface(registry));
        if let Some(candidate) = super::bounds_checks::loop_termination_candidate(
            cmd_name,
            args,
            arg_tokens,
            surface.as_ref(),
            self.lexer_config(),
            &grammar,
        ) {
            self.deferred_diagnostics.loop_candidates.push(candidate);
        }
        let context = self.analysis_context();
        let numbers = grammar.numbers;
        let idx_diags = super::bounds_checks::list_index_diagnostics(
            cmd_name,
            args,
            arg_tokens,
            numbers,
            &self.lexer_config(),
            &context,
        );
        let lset_diags = super::bounds_checks::lset_index_diagnostics(
            cmd_name,
            args,
            arg_tokens,
            &self.source,
            registry,
            self.lexer_config(),
            // The numerals the document is lexed under, which an ingress
            // grammar may set apart from the profile's.
            crate::interval_bounds::BoundsRelease {
                numbers,
                ..self.bounds_release()
            },
        );
        let str_diags = super::bounds_checks::string_index_diagnostics(
            cmd_name,
            args,
            arg_tokens,
            crate::interval_bounds::BoundsRelease {
                numbers,
                ..self.bounds_release()
            },
        );
        if !idx_diags.is_empty()
            && !self.list_bounds_shadowed(cmd_name, head.span.start(), Some(scope_path))
        {
            self.result.diagnostics.extend(idx_diags);
        }
        self.result.diagnostics.extend(lset_diags);
        self.result.diagnostics.extend(str_diags);
    }

    /// Dispatch-site diagnostic emitters, run from
    /// [`Self::process_command`] before the early-returning handlers so
    /// option-bearing / body-owning commands still get checked.
    ///
    /// - **W302** (`catch` without a result variable) — fires before
    ///   the early-returning `handle_catch_command`.
    /// - **W001** (unknown subcommand on a `SubcommandSig` command) —
    ///   before `handle_namespace_eval_command` so `namespace foo` is
    ///   flagged.
    /// - **E004** (malformed `if`) — dispatched generically off the
    ///   registry's structural defect for the call (the clause grammar's
    ///   walk for a command whose arity is checked structurally, else the
    ///   `clause_shape_check` escape hatch), not off `cmd_name`, so `if` is
    ///   the trigger today only because it is the one command whose arity
    ///   its grammar owns.
    /// - **W101** (`eval` with substituted args) — before body-walk
    ///   dispatch so the `ArgRole::Body` recursion into the `eval`
    ///   body still runs.
    /// - **W304** (missing `--` option terminator) — driven by the
    ///   registry's option-terminator profile.
    /// - **W004** (option not available in the active dialect).
    /// - **E002 / E003** (arity) — collected here and flushed
    ///   post-walk by [`Self::flush_arity_diagnostics`].
    /// - **W143** (direct call into a private `::tcl::` implementation
    ///   namespace) — dialect-independent, registry-driven.
    fn emit_dispatch_site_diagnostics(&mut self, site: &DispatchSite<'_>) {
        // An unqualified call that reaches a registry command only through a
        // `namespace import` (`test` after `namespace import tcltest::*`) is
        // checked against that command's spec, as its qualified spelling is.
        let imported = self.imported_registry_command(site.cmd_name, site.scope_path);
        let resolved = DispatchSite {
            cmd_name: imported.as_deref().unwrap_or(site.cmd_name),
            ..*site
        };
        let queued = self.pending_arity.len();
        self.emit_resolved_dispatch_site_diagnostics(&resolved, site.cmd_name);
        // A same-named command of the caller's own namespace shadows the
        // import, so the deferred shadowing check looks up the written name.
        if imported.is_some() {
            for (name, ..) in &mut self.pending_arity[queued..] {
                site.cmd_name.clone_into(name);
            }
        }
    }

    /// The version gates buffered for a post-walk decision: W135 / W136 (a
    /// command or option needs a newer package than the resolved `package
    /// require` floor) and W138 (format/scan %-conversions gated behind a
    /// Tcl release, the §6 argument-DSL rung).
    fn record_post_walk_version_sites(
        &mut self,
        cmd_name: &str,
        cmd_tok: Token,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        self.record_version_gate_sites(cmd_name, args, arg_tokens, cmd_tok);
        self.record_dsl_format_sites(cmd_name, cmd_tok, args, arg_tokens);
    }

    /// [`Self::emit_dispatch_site_diagnostics`] once the head is resolved;
    /// `written_name` is the head as written, for the checks about spelling.
    fn emit_resolved_dispatch_site_diagnostics(
        &mut self,
        site: &DispatchSite<'_>,
        written_name: &str,
    ) {
        self.emit_irules_expr_syntax(site);
        let DispatchSite {
            cmd_name,
            args,
            arg_tokens,
            arg_single,
            arg_expand_in,
            cmd_tok,
            scope_path,
            presubstituted_args,
        } = *site;
        self.emit_formal_parameter_list_diagnostics(cmd_name, args, arg_tokens);
        // W302 dispatches off the registry's own `AnalyserHookId::Catch`
        // stamp rather than the literal head text, so any spelling the
        // registry resolves to that spec is covered without the analyser
        // naming a command.  It reads the stamp straight off
        // the resolved spec rather than through `resolve_analyser_hook`,
        // whose documented contract deliberately declines a `::`-qualified
        // bareword (`::proc`, `::catch`) so hook *handler* dispatch keeps
        // the exact reach the retired per-handler guards had.  A diagnostic
        // has no such compatibility constraint: `::catch {error oops}`
        // swallows errors exactly as `catch {error oops}` does, so it is
        // reported — and fixed — the same way.
        if self
            .registry
            .as_deref()
            .and_then(|registry| registry.get(cmd_name))
            .and_then(|spec| spec.analyser_hook)
            == Some(tcl_registry::hooks::AnalyserHookId::Catch)
        {
            self.emit_w302_catch_no_result_var(cmd_name, args, cmd_tok, arg_tokens, arg_single);
        }
        self.emit_w001_unknown_subcommand(
            cmd_name,
            args,
            cmd_tok,
            arg_tokens,
            arg_expand_in,
            scope_path,
        );
        self.emit_w002_disabled_command(cmd_name, cmd_tok, scope_path);
        self.emit_e004_clause_shape_diagnostic(cmd_name, args, cmd_tok, arg_tokens, arg_expand_in);
        if let Some(gate) = self
            .registry
            .as_ref()
            .and_then(|r| r.get(cmd_name))
            .and_then(|spec| spec.context_gate)
        {
            self.emit_w142_context_gate(gate, args, cmd_tok);
        }
        self.emit_injection_diagnostics(cmd_name, args, arg_tokens, arg_single);
        self.emit_w306_literal_expected(cmd_name, args, arg_tokens);
        // W310 runs for every command (it scans args for credential
        // option flags), so it takes no cmd_name guard.
        self.emit_w310_hardcoded_credentials(cmd_name, args, arg_tokens);
        // W143: direct call into a private `::tcl::` implementation
        // namespace.  Deferred — the whole-file suppressions
        // are applied by `flush_w143_diagnostics`.
        self.emit_w143_private_tcl_namespace(written_name, cmd_tok, scope_path);
        // IRULE2002: deprecated iRules command (f5-irules only).
        self.emit_irule2002_deprecated_command(cmd_name, cmd_tok);
        // IRULE2001: deprecated `matchclass` (f5-irules only).  Fires
        // alongside IRULE2002 at the same command-head span.
        self.emit_irule2001_matchclass(cmd_name, arg_tokens, cmd_tok);
        // IRULE1003 / 1004 / 4001 / 4003 / 5001 / 6001 —
        // analyser-level iRules event-context checks (f5-irules only).
        self.emit_irules_event_checks(cmd_name, args, arg_tokens, arg_single, cmd_tok, scope_path);
        // TK1001 / TK1002 / TK1003 — Tk-dialect widget + geometry checks
        // (tk dialect only); the TK1001 conflict is flushed post-walk.
        self.emit_tk_checks(cmd_name, args, arg_tokens, cmd_tok);
        // W212 asks whether a *written* variable-name word was spelled as a
        // `$` substitution by mistake.  In a `list`-built script that
        // question does not arise: `uplevel 1 [list set $var 99]` substitutes
        // `$var` in the building frame, so the script `uplevel` finally runs
        // already carries the literal name the user meant, and the
        // substitution is the whole point of the idiom (tclsh 9.0.4 / 8.6.16:
        // `proc setInCaller {var} {uplevel 1 [list set $var 99]}` /
        // `proc useIt {} {setInCaller answer; return $answer}` prints `99`).
        // Only the directly-written spelling (`set $var 99`) is the
        // name/value confusion the code is about.
        if !presubstituted_args {
            self.emit_w212_name_vs_value(cmd_name, args, arg_tokens, scope_path);
        }
        self.emit_w104_append_list(cmd_name, args, arg_tokens, arg_expand_in, cmd_tok);
        self.emit_w106_unbraced_switch_body(cmd_name, args, arg_tokens);
        self.emit_w311_encoding_mismatch(cmd_name, args, arg_tokens);
        self.emit_binary_field_version_gates(cmd_name, cmd_tok, args, arg_tokens, arg_single);
        self.emit_w121_invalid_subnet_mask(cmd_name, args, arg_tokens);
        self.emit_w108_non_ascii(arg_tokens);
        self.emit_w148_numeral_release(args, arg_tokens);
        self.emit_w151_range_numerals(args, arg_tokens);
        self.emit_bounds_family_diagnostics(cmd_name, args, arg_tokens, cmd_tok, scope_path);
        self.emit_registry_argument_diagnostics(site);
        self.emit_w304_missing_option_terminator(cmd_name, args, cmd_tok, arg_tokens);
        self.emit_w217_unset_option_only(cmd_name, args, arg_tokens);
        self.emit_w004_dialect_invalid_option(
            cmd_name,
            args,
            arg_tokens,
            arg_expand_in.get(1..).unwrap_or(&[]),
            scope_path,
        );
        self.record_post_walk_version_sites(cmd_name, cmd_tok, args, arg_tokens);
        // A word those checks could not read is checked again over the value
        // the lattice proves for it, once the unit exists.
        if !presubstituted_args {
            self.record_proven_site(&super::diagnostics::CallWords {
                cmd_name,
                cmd_tok,
                args,
                arg_tokens,
                arg_single,
                arg_expand_in,
                scope_path,
            });
        }
        self.check_inline_definition_word_count(
            cmd_name,
            cmd_tok.span.start(),
            (args, arg_tokens),
            arg_expand_in,
        );
        self.emit_arity_diagnostics(
            cmd_name,
            args,
            arg_tokens,
            arg_expand_in,
            cmd_tok,
            scope_path,
        );
    }

    /// Report modern numeral spellings which the resolved document grammar
    /// rejects (W148). Dynamic/substituted words and words that are not valid
    /// Tcl 9 numerals are deliberately ignored.
    fn emit_w148_numeral_release(&mut self, args: &[String], tokens: &[Token]) {
        let syntax = self.grammar().numbers;
        for (arg, token) in args.iter().zip(tokens.iter()) {
            if !matches!(token.kind, TokenType::Str | TokenType::Esc)
                || arg.contains('$')
                || arg.contains('[')
                || tcl_syntax::number::parse_whole_with(
                    arg.trim(),
                    tcl_syntax::number::ParseFlags::for_syntax(tcl_dialect::NumberSyntax::Tcl90),
                )
                .is_none()
                || tcl_syntax::number::parse_whole_with(
                    arg.trim(),
                    tcl_syntax::number::ParseFlags::for_syntax(syntax),
                )
                .is_some()
            {
                continue;
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W148,
                    token.span,
                    format!(
                        "Numeral '{}' is not accepted by the resolved Tcl numeral grammar.",
                        arg.trim()
                    ),
                    Severity::Warning,
                ));
        }
    }

    /// §5.4 cross-target numeral portability (**W151**): a literal word
    /// that does not read as the *same* number under every numeral
    /// grammar the declared target range spans.
    ///
    /// Two divergence shapes, both from the numeral axis the dialect
    /// model already carries ([`tcl_dialect::NumberSyntax`], §3.1):
    ///
    /// * **meaning** — the word parses everywhere but to different
    ///   values: the motivating leading-zero case (`010` is 8 under
    ///   Tcl 8.x targets and 10 under 9.0 — a silent behaviour change);
    /// * **validity** — the word is a numeral under some targets only
    ///   (`0b101`/`0o17` predate 8.5; `0d5` and `_` separators predate
    ///   9.0).
    ///
    /// A word the **primary** grammar itself rejects is W148's
    /// single-target fact and is skipped here — one word, one
    /// diagnostic. Dynamic/substituted words are ignored exactly as
    /// W148 ignores them, and the whole walk is off unless the declared
    /// range spans at least two numeral grammars
    /// ([`Analyser::range_numeral_grammars`]).
    fn emit_w151_range_numerals(&mut self, args: &[String], tokens: &[Token]) {
        if self.range_numeral_grammars.len() < 2 {
            return;
        }
        let grammars = self.range_numeral_grammars.clone();
        let primary = self.grammar().numbers;
        let mut new_diags: Vec<crate::analyser::types::Diagnostic> = Vec::new();
        for (arg, token) in args.iter().zip(tokens.iter()) {
            if !matches!(token.kind, TokenType::Str | TokenType::Esc)
                || arg.contains('$')
                || arg.contains('[')
            {
                continue;
            }
            let word = arg.trim();
            if word.is_empty() {
                continue;
            }
            let read = |syntax: tcl_dialect::NumberSyntax| {
                tcl_syntax::number::parse_whole_with(
                    word,
                    tcl_syntax::number::ParseFlags::for_syntax(syntax),
                )
            };
            let readings: Vec<(
                tcl_dialect::NumberSyntax,
                Option<tcl_syntax::number::Number>,
            )> = grammars
                .iter()
                .map(|&syntax| (syntax, read(syntax)))
                .collect();
            if readings.iter().all(|(_, reading)| reading.is_none()) {
                continue;
            }
            // The primary's own rejection is W148's fact, not a range one.
            if read(primary).is_none() {
                continue;
            }
            let message = if let Some((rejecting, _)) =
                readings.iter().find(|(_, reading)| reading.is_none())
            {
                format!(
                    "Numeral '{word}' is not accepted under the declared target(s) {}.",
                    self.range_numeral_target_names(*rejecting)
                )
            } else {
                let (first_grammar, first) = &readings[0];
                let Some((diverging, other)) = readings
                    .iter()
                    .find(|(_, reading)| reading != first)
                    .map(|(grammar, reading)| (*grammar, reading.clone()))
                else {
                    continue; // every target reads the same value
                };
                let spell = |reading: &Option<tcl_syntax::number::Number>| match reading {
                    Some(tcl_syntax::number::Number::Int(value)) => value.to_string(),
                    _ => "a different value".to_owned(),
                };
                format!(
                    "Numeral '{word}' means {} under declared target(s) {} but {} under {} — a silent meaning change across the declared range.",
                    spell(first),
                    self.range_numeral_target_names(*first_grammar),
                    spell(&other),
                    self.range_numeral_target_names(diverging)
                )
            };
            new_diags.push(crate::analyser::types::Diagnostic::new(
                DiagCode::W151,
                token.span,
                message,
                Severity::Warning,
            ));
        }
        self.result.diagnostics.extend(new_diags);
    }

    /// The declared core-target names a W151 message cites for the
    /// targets that resolve `grammar` — the declared set intersected
    /// with the grammar's era, named at ladder granularity.
    fn range_numeral_target_names(&self, grammar: tcl_dialect::NumberSyntax) -> String {
        use tcl_dialect::model::{Family, VersionAxisId};
        let axis = VersionAxisId::core(Family::Tcl);
        // JimTcl is a reimplementation, not a point on the Tcl ladder, so
        // its numeral grammars have no interval on the core axis to
        // intersect a declared range with. Name the Jim releases directly.
        match grammar {
            tcl_dialect::NumberSyntax::Jim => return "JimTcl 0.76-0.79".to_owned(),
            tcl_dialect::NumberSyntax::Jim080 => return "JimTcl 0.80+".to_owned(),
            tcl_dialect::NumberSyntax::Tcl84
            | tcl_dialect::NumberSyntax::Tcl85
            | tcl_dialect::NumberSyntax::Tcl90 => {}
        }
        let fallback = || {
            format!(
                "Tcl {}",
                match grammar {
                    tcl_dialect::NumberSyntax::Tcl84 => "8.4",
                    tcl_dialect::NumberSyntax::Tcl85 => "8.5",
                    // Unreachable: the Jim arms returned above.
                    _ => "9.0",
                }
            )
        };
        let Some(declared) = self
            .range_context
            .as_ref()
            .and_then(|context| context.declared_targets(&axis))
        else {
            return fallback();
        };
        let requirement = match grammar {
            tcl_dialect::NumberSyntax::Tcl84 => "0-8.5",
            tcl_dialect::NumberSyntax::Tcl85 => "8.5-9.0",
            // Unreachable: the Jim arms returned above.
            _ => "9.0-",
        };
        let Ok(era) =
            tcl_dialect::model::VersionSet::from_requirements(axis.clone(), &[requirement])
        else {
            return fallback();
        };
        let Ok(overlap) = declared.intersect(&era) else {
            return fallback();
        };
        let names = tcl_registry::model::ladder_releases_in(&overlap);
        if names.is_empty() {
            fallback()
        } else {
            names.join(", ")
        }
    }

    fn emit_irules_expr_syntax(&mut self, site: &DispatchSite<'_>) {
        if !self.profile.is_irules()
            || self.structure_only
            || self.disabled_diagnostics.contains("E209")
            || site.presubstituted_args
            || site.arg_expand_in.iter().any(|&expand| expand)
            || super::utils::proc_shadows_call(
                &self.result.all_procs,
                &crate::naming::normalise_qualified_name(site.cmd_name),
                site.cmd_tok.span.start(),
            )
        {
            return;
        }
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let args: Vec<&str> = site.args.iter().map(String::as_str).collect();
        let roles = self.command_surface(registry).arg_indices_for_role(
            site.cmd_name,
            &args,
            ArgRole::Expr,
        );
        if roles.is_empty() {
            return;
        }
        let config = self.lexer_config();
        let sm = Analyser::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let literal_word = |index: usize| {
            if !site.arg_single.get(index).copied().unwrap_or(false) {
                return None;
            }
            let token = *site.arg_tokens.get(index)?;
            if !matches!(token.kind, TokenType::Str | TokenType::Esc) {
                return None;
            }
            let span = super::utils::full_word_span_in(&sm, token);
            let written = self.source.get(span.as_range())?;
            let braced = token.kind == TokenType::Str;
            let content = if braced {
                written.strip_prefix('{')?.strip_suffix('}')?
            } else if token.in_quote || token.content_offset != 0 {
                written.strip_prefix('"')?.strip_suffix('"')?
            } else {
                written
            };
            let start = span.start() + u32::from(token.content_offset);
            let (value, projection) = crate::regex_source::PatternSource::from_literal_word(
                start, content, braced, config,
            )?;
            Some((value, projection, span))
        };
        let diagnostic = |span, message| {
            super::types::Diagnostic::new(DiagCode::E209, span, message, Severity::Error)
        };
        let concatenates = registry.get(site.cmd_name).is_some_and(|spec| {
            spec.traits
                .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
        });
        if concatenates && args.len() > 1 {
            let Some(words) = (0..args.len())
                .map(literal_word)
                .collect::<Option<Vec<_>>>()
            else {
                return;
            };
            let mut expression = String::new();
            let mut offsets = Vec::with_capacity(words.len());
            for (index, (value, _, _)) in words.iter().enumerate() {
                if index != 0 {
                    expression.push(' ');
                }
                offsets.push(expression.len());
                expression.push_str(value);
            }
            if let Some((message, range)) = self.irules_expr_fault(&expression) {
                let index = offsets.partition_point(|&start| start <= range.start) - 1;
                let (_, projection, word) = &words[index];
                let start = offsets[index];
                let span = projection
                    .span(range.start - start..range.end - start)
                    .unwrap_or(*word);
                self.result.diagnostics.push(diagnostic(span, message));
            }
            return;
        }
        let diagnostics: Vec<_> = roles
            .into_iter()
            .filter_map(literal_word)
            .filter_map(|(value, projection, word)| {
                let (message, range) = self.irules_expr_fault(&value)?;
                Some(diagnostic(projection.span(range).unwrap_or(word), message))
            })
            .collect();
        self.result.diagnostics.extend(diagnostics);
    }

    fn irules_expr_fault(&self, expression: &str) -> Option<(String, std::ops::Range<usize>)> {
        let error = tcl_syntax::expr::syntax_error::ExprSyntaxError::check_for_profile(
            expression,
            self.profile,
        )?;
        // An expression accepted by the broader operator grammar is
        // already covered by W003, including when the user disables it.
        if super::diagnostics::contains_gated_word(expression)
            && !matches!(
                crate::parse_expr(expression, Some("f5-irules")),
                tcl_syntax::expr::ExprNode::Raw { .. }
            )
        {
            return None;
        }
        Some(error)
    }

    /// Generic EXPR-argument walk via the command registry's
    /// `ArgRole::Expr`.  Invokes the W100 / W110 / W003 / W114
    /// emitters on each EXPR-role argument.  For `expr`, multi-arg
    /// invocations are joined with spaces before the W110 walk.
    fn dispatch_expr_arguments(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        expanded: &[bool],
        cmd_tok: Token,
        fragments: &[Vec<crate::segmenter::WordFragment>],
    ) {
        // An earlier unconditional user `proc` of the same name shadows
        // the builtin at this call site (Tcl resolves the proc, not
        // `::expr`/`::if`/`::while`/`::for` etc.) — same rule W002 uses
        // for an ordinary disabled-command shadow. Vanishingly rare for
        // these particular control-flow keywords in practice, but cheap
        // to guard once here for every EXPR-role emitter at once, rather
        // than duplicating the check per diagnostic.
        let qualified = crate::naming::normalise_qualified_name(cmd_name);
        let at = cmd_tok.span.start();
        if super::utils::proc_shadows_call(&self.result.all_procs, &qualified, at)
            || self
                .head_identities
                .head_words(cmd_name, at)
                .resolved
                .is_empty()
        {
            return;
        }
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        // The document's surface, not the bare catalogue: a declared
        // `cond:expr` word is an expression operand, so it draws the same
        // expression diagnostics a registry one does.
        let mut indices = self.command_surface(registry).arg_indices_for_role(
            cmd_name,
            &arg_strs,
            tcl_registry::arg_role::ArgRole::Expr,
        );
        if indices.is_empty() {
            return;
        }
        indices.sort_unstable();
        // Whether this command concatenates its whole argument tail into one
        // expression (the registry's `EXPR_CONCATENATES_ARGS` trait — `expr`).
        // Resolved before the emitters below so the registry borrow ends
        // ahead of the `&mut self` calls.
        let concatenates_args = registry.get(cmd_name).is_some_and(|s| {
            s.traits
                .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
        });
        // A `{*}` word supplies any number of words, so no operand position
        // is known from it on, unless the command joins all its words.
        if !concatenates_args {
            let known = expanded.iter().position(|&expand| expand);
            indices.retain(|&index| known.is_none_or(|known| index < known));
        }

        // W100: unbraced expression argument. Runs for every
        // EXPR-role form, including the `expr 1 + 2` multi-word case
        // handled by the early return below.
        self.emit_w100_unbraced_expr(
            cmd_name,
            args,
            arg_tokens,
            fragments,
            (&indices, concatenates_args),
        );

        // Special-case the whole-tail expression command
        // (`concatenates_args` — `expr`): when the user wrote multiple
        // arguments (``expr $a == "x"`` instead of the more common
        // ``expr {$a eq "x"}``), anchor W110 at the full argument
        // token range and parse the joined arguments — the
        // *substituted* word values, with quote delimiters already
        // stripped by Tcl's word splitting.  So ``expr $a == "x"`` parses
        // as ``$a == x`` where ``x`` is a bareword, not an ``ExprString``,
        // and W110 (string ``==``) does NOT fire — matching what `expr`
        // actually receives at runtime.  W003 gets its own emitter for
        // this shape (`emit_w003_dialect_invalid_expr_words`): a gated
        // operator here is always its own standalone word, already at
        // a tight span, with no offset remapping needed.
        if concatenates_args && args.len() > 1 && !arg_tokens.is_empty() {
            let span = tcl_lexer::Span::new(
                arg_tokens[0].span.start(),
                arg_tokens[arg_tokens.len() - 1].span.end(),
            );
            let expr_text = args.join(" ");
            self.emit_w110_string_eq_ne(
                &expr_text,
                span,
                &super::diagnostics::W110Anchor::JoinedWords {
                    args,
                    tokens: arg_tokens,
                },
            );
            self.emit_w003_dialect_invalid_expr_words(args, arg_tokens, &expr_text);
            return;
        }

        for idx in indices {
            if let (Some(text), Some(tok)) = (args.get(idx), arg_tokens.get(idx)) {
                self.emit_w110_string_eq_ne(
                    text,
                    tok.span,
                    &super::diagnostics::W110Anchor::ArgToken(*tok),
                );
                // W003 anchors on the argument's inner content (delimiters
                // stripped via `content_offset`), not the raw token span —
                // it re-slices `self.source` directly so its operator
                // offsets always land on real bytes, byte-for-byte, even
                // when `text` itself has been reconstructed/canonicalised
                // by the segmenter (e.g. a quoted `"$x lt $y"` argument).
                let content_span = tcl_lexer::Span::new(
                    tok.span.start() + u32::from(tok.content_offset),
                    tok.span.end(),
                );
                self.emit_w003_dialect_invalid_expr_operator(content_span);
                self.emit_expr_function_dialect_diagnostics(*tok);
                self.emit_irules_regex_expr_diagnostics(*tok);
                self.emit_w114_redundant_nested_expr(text, tok.span);
                self.emit_w234_prefix_operand(*tok);
            }
        }
    }

    /// The script positions of a call, with the command a namespace import
    /// names when that is what owns them.
    fn dispatched_body_indices(
        &self,
        registry: &CommandRegistry,
        cmd_name: &str,
        body_args: &[&str],
        scope_path: &[usize],
    ) -> (Vec<usize>, Option<String>) {
        // Body-role resolution stays dialect-scoped *deliberately*: a command
        // that owns a body only in another dialect (e.g. the iRules-only
        // `when`) is, under a plain-tcl dialect, an unknown user command whose
        // braced `{...}` is an ordinary string argument — not a script. So we
        // do NOT recurse into it (and do not fire W123/W002 on its contents).
        // Analyse iRules under the f5-irules dialect, where `when` is a real
        // body-owning command.
        // Asked of the document's surface, not the bare catalogue: a
        // `# tcl-lsp: stub db_eval {sql script:body}` states the same fact a
        // spec's `arg_roles` row does, so its script word is walked like one.
        let mut body_indices = self.command_surface(registry).arg_indices_for_role(
            cmd_name,
            body_args,
            tcl_registry::arg_role::ArgRole::Body,
        );
        // The registry command name that actually owns the body role — usually
        // `cmd_name`, but the qualified target when an import fallback resolved
        // it.  Used to read the scoped-body environment from the same spec.
        let mut body_cmd_owned: Option<String> = None;
        if body_indices.is_empty()
            && let Some((idxs, candidate)) =
                self.imported_body_indices(cmd_name, body_args, scope_path)
        {
            body_indices = idxs;
            body_cmd_owned = Some(candidate);
        }
        (body_indices, body_cmd_owned)
    }

    /// Generic body recursion via the command registry's
    /// `ArgRole::Body`, including `if`, `when`, `eval`, and every other
    /// registry-owned body. Sets event / conditional context and emits W105
    /// on the body argument before recursing, rather than on a nested
    /// re-segmentation.
    fn dispatch_body_arguments(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        words: WordFacts<'_>,
        cmd_tok: Token,
        scope_path: &[usize],
    ) {
        let arg_single = words.single;
        // Cloned `Arc` (not `as_deref`) so the §4c dynamic-eval widening —
        // a `&mut self` call below — can run while the registry is in hand.
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let registry = &*registry;
        let body_args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (mut body_indices, body_cmd_owned) =
            self.dispatched_body_indices(registry, cmd_name, &body_args, scope_path);
        if body_indices.is_empty() {
            return;
        }
        self.widen_irules_dynamic_eval_bindings(
            cmd_name,
            args,
            arg_tokens,
            &body_indices,
            scope_path,
        );
        // The `Tcl_ConcatObj` eval family: when the spec carries
        // `SCRIPT_CONCATENATES_ARGS` and words follow the first body index,
        // the script is the *concatenation* of every trailing word, not the
        // first one on its own.  Walking only the first would analyse
        // `eval set l2 hello` as the one-word script `set` — a false E002
        // plus a lost write to `l2` that then draws a false W210.
        if script_concatenates(registry, cmd_name, &body_indices, args.len()) {
            let first = body_indices[0];
            self.dispatch_concatenated_script(args, arg_tokens, first, scope_path);
            return;
        }
        retain_script_words(
            registry,
            cmd_name,
            words.expanded,
            arg_tokens,
            &mut body_indices,
        );
        // Scoped command environment for this command's body args, if any — the
        // curated command set a `report::defstyle` style script (etc.) exposes.
        // Both the environment pointer and the sibling-definition name index are
        // `Copy`, so extracting them here ends the `registry` borrow before the
        // `&mut self` body recursion below.
        let body_cmd: &str = body_cmd_owned.as_deref().unwrap_or(cmd_name);
        self.record_expected_failure_script(registry, body_cmd, args, arg_tokens);
        self.record_caught_test_scripts(registry, body_cmd, &body_args, arg_tokens, &body_indices);
        let body_scope =
            self.record_scoped_sibling_definition(registry, body_cmd, &body_args, args);
        // The event handler carries `IS_EVENT_HANDLER` — `when` today, but
        // a dialect that adds another gets the same treatment without an edit
        // here; its synopsis (`when EVENT { body }`) puts the event name in
        // the first argument. `conditional_depth` rises for a command whose
        // bodies are branch-selected (`BRANCH_SELECTED_BODY` — `if` / `try`),
        // which is what makes a `package require` inside one conditional.
        let spec_traits = registry.invocation_traits(
            body_cmd,
            &body_args,
            Some(self.analysis_context().context().authoring_query()),
        );
        // iRules event handlers are a file-level declaration surface.  A
        // handler-shaped command reached while already walking any body is
        // invalid (IRULE5006) and must not manufacture or replace event
        // context.  In particular, a nested handler inside an event retains
        // the outer event's context, while one inside a proc retains `None`.
        let (valid_irules_event, entered_event, prev_event) =
            self.enter_registry_event_context(cmd_name, spec_traits, args, arg_tokens, arg_single);
        // When each body runs, read from the call's clause plan where the
        // command declares a grammar — `for`'s `start` runs once, its `next`
        // and body per iteration, an `if` body only when selected — and from
        // the command's traits for every other body (`when`, `eval`, …).
        let plan = self.clause_plan_in_context(registry, body_cmd, &body_args);
        let execution =
            interpreter_body_execution(plan.as_ref(), &body_args, arg_tokens, words.single);
        let control_owner = self.written_control_owner(cmd_tok, body_cmd, spec_traits);
        self.bind_clause_loop_variables(plan.as_ref(), args, arg_tokens, scope_path);
        for idx in body_indices.into_iter().filter(|_| valid_irules_event) {
            if let (Some(body_text), Some(body_tok)) = (args.get(idx), arg_tokens.get(idx).copied())
            {
                let (conditional, control_flow) = body_depths(plan.as_ref(), idx, spec_traits);
                let entry = execution.get(&idx).copied();
                // A branch a literal condition always selects is straight-line.
                let may_not_run = control_flow && entry != Some(InterpreterExecution::Definite);
                if conditional {
                    self.conditional_depth += 1;
                }
                if may_not_run {
                    self.control_flow_body_depth += 1;
                }
                let captures = control_flow && body_scope.is_none();
                let owner =
                    control_owner.filter(|_| captures && arg_single.get(idx) == Some(&true));
                let owner = self.or_eval_owner(owner, cmd_tok, body_cmd, arg_single);
                let previous_control_body = self.set_event_control_body(owner, body_tok);
                let entry = entry.unwrap_or({
                    if conditional || control_flow || entered_event {
                        InterpreterExecution::Possible
                    } else {
                        InterpreterExecution::Definite
                    }
                });
                let timing = registry.script_timing_with_reachability(
                    body_cmd,
                    &body_args,
                    idx,
                    Some(self.analysis_context().context().authoring_query()),
                );
                let enclosing = self.enter_body(script_entry_execution(timing, entry));
                self.dispatch_one_body_argument(body_text, body_tok, scope_path, body_scope);
                self.leave_body(enclosing);
                self.event_control_body = previous_control_body;
                if conditional {
                    self.conditional_depth -= 1;
                }
                if may_not_run {
                    self.control_flow_body_depth -= 1;
                }
            }
        }
        if entered_event {
            self.current_event = prev_event;
        }
    }

    fn bind_clause_loop_variables(
        &mut self,
        plan: Option<&tcl_registry::ClausePlan>,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) {
        // Every `LoopVarList` operand a clause fills binds per clause, not
        // through the flat role table `handle_var_binding_command` reads —
        // `clause_grammar.rs`'s own module doc: a repeating clause's var-list
        // is "bound per clause …, which the flat `LoopVarList` role … cannot
        // say" (D2.22 keeps the slot out of the flat projection). For `try`'s
        // `on` / `trap` handler variables, and a pack grammar with no `arg`
        // rows, this is the only binding; a command whose static table states
        // the same list a second time (`dict for`, `dict map`, `array for`)
        // was bound by the binder already, and binding it again here is
        // idempotent (`define_var`'s same-span re-definition). Bound before
        // any body below walks, matching the retired `handle_try_command`.
        if let Some(plan) = plan {
            for clause in &plan.clauses {
                for list_idx in clause.operands(tcl_registry::arg_role::ArgRole::LoopVarList) {
                    if let (Some(text), Some(tok)) =
                        (args.get(list_idx), arg_tokens.get(list_idx).copied())
                    {
                        self.define_vars_from_list(text, tok, scope_path);
                    }
                }
            }
        }
    }

    fn written_control_owner(
        &self,
        cmd_tok: Token,
        body_cmd: &str,
        traits: tcl_registry::Traits,
    ) -> Option<tcl_lexer::Span> {
        self.written_completion_head(cmd_tok, body_cmd)
            .filter(|_| traits.contains(tcl_registry::Traits::CONTROL_FLOW))
    }

    /// `owner`, or the head of an `eval` whose script is one whole word.
    fn or_eval_owner(
        &self,
        owner: Option<Span>,
        cmd_tok: Token,
        name: &str,
        arg_single: &[bool],
    ) -> Option<Span> {
        owner.or_else(|| {
            let spec = self.registry.as_deref()?.get(name)?;
            self.written_completion_head(cmd_tok, name)
                .filter(|_| arg_single == [true] && spec.runs_script_in_calling_frame())
        })
    }

    pub(super) fn written_completion_head(&self, tok: Token, name: &str) -> Option<Span> {
        self.event_control_owner
            .filter(|owner| *owner == tok.span && self.source.get(owner.as_range()) == Some(name))
    }

    /// The written owner and body word of a command whose hook walks its own
    /// single control-flow body: the one `Body` operand the registry's clause
    /// plan (or traits) runs as control flow. `None` while nothing captures.
    fn hooked_control_body(
        &self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        cmd_tok: Token,
    ) -> Option<(Option<tcl_lexer::Span>, Token)> {
        self.event_control_owner?;
        let registry = self.registry.as_deref()?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let traits = registry.invocation_traits(
            cmd_name,
            &words,
            Some(self.analysis_context().context().authoring_query()),
        );
        let plan = self.clause_plan_in_context(registry, cmd_name, &words);
        let [body] = self.command_surface(registry).arg_indices_for_role(
            cmd_name,
            &words,
            tcl_registry::arg_role::ArgRole::Body,
        )[..] else {
            return None;
        };
        let body_tok = *arg_tokens.get(body)?;
        let (conditional, control_flow) = body_depths(plan.as_ref(), body, traits);
        let captures_body = (conditional || control_flow) && arg_single.get(body) == Some(&true);
        Some((
            self.written_control_owner(cmd_tok, cmd_name, traits)
                .filter(|_| captures_body),
            body_tok,
        ))
    }

    /// Mark the command word of an `uplevel` script written as plain words
    /// (`uplevel 1 work $x`) as running in the caller. The other words keep the
    /// frame of the call, because their substitutions run there.
    fn open_uplevel_word_frame(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some((level, first)) = uplevel_level(registry, cmd_name, &words) else {
            return;
        };
        let Some(&token) = arg_tokens.get(first) else {
            return;
        };
        if let Some(span) = script_frame_span(Some(registry), token, words[first]) {
            let mut scope = super::types::Scope::new(super::types::ScopeKind::Uplevel, level);
            scope.body_span = Some(span);
            self.open_child_scope(scope, scope_path);
        }
    }

    fn shifted_frame_body(
        &self,
        owner: Option<Span>,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) -> Option<Token> {
        owner?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let index =
            super::scope::shifted_frame_script(self.registry.as_deref()?, cmd_name, &words)?;
        arg_tokens
            .get(index)
            .copied()
            .filter(|_| arg_single.get(index) == Some(&true))
    }

    pub(super) fn set_event_control_body(
        &mut self,
        owner: Option<tcl_lexer::Span>,
        body: Token,
    ) -> Option<(tcl_lexer::Span, Arc<[tcl_lexer::Span]>)> {
        let owners = self.written_body_completion_owners(owner, body);
        self.replace_event_control_body(body, owners)
    }

    pub(super) fn written_body_completion_owners(
        &self,
        owner: Option<Span>,
        body: Token,
    ) -> Option<Arc<[Span]>> {
        owner
            .filter(|_| self.is_written_braced_body(body))
            .map(|owner| {
                let parents = self
                    .event_control_body
                    .as_ref()
                    .map(|(_, owners)| owners.as_ref());
                super::scope::extend_control_body_owners(parents, owner)
            })
    }

    pub(super) fn is_written_braced_body(&self, body: Token) -> bool {
        super::scope::is_closed_braced_word(&self.source, body)
    }

    /// The scoped command environment `body_cmd`'s spec declares for its
    /// body arguments, if any — plus the sibling-definition recording that
    /// rides it: a definer that makes its own instances callable inside
    /// sibling bodies (a later `report::defstyle` may invoke an earlier
    /// style by name) records the defined name so the W123 pass treats it
    /// as known there. Extracted from [`Self::dispatch_body_arguments`]
    /// verbatim.
    fn record_scoped_sibling_definition(
        &mut self,
        registry: &tcl_registry::CommandRegistry,
        body_cmd: &str,
        body_args: &[&str],
        args: &[String],
    ) -> Option<&'static tcl_registry::scoped::ScopedCommandEnv> {
        let body_scope: Option<&'static tcl_registry::scoped::ScopedCommandEnv> =
            registry.get(body_cmd).and_then(|s| s.body_scope);
        let sibling_name_idx = if body_scope.is_some_and(|e| e.include_sibling_definitions) {
            registry
                .arg_indices_for_role(body_cmd, body_args, tcl_registry::arg_role::ArgRole::Name)
                .first()
                .copied()
        } else {
            None
        };
        if let (Some(env), Some(ni)) = (body_scope, sibling_name_idx)
            && let Some(name) = args.get(ni)
            && !name.is_empty()
        {
            self.result
                .scoped_sibling_defs
                .entry(env.name)
                .or_default()
                .insert(name.clone());
        }
        body_scope
    }

    /// **Measurements §4c** — the iRules dynamic-code widening. The rule
    /// compiler's load-time bans are *lexical*: they scan braced script
    /// literals (so `eval {proc …}` is rejected like bare `proc` — the
    /// recursion above handles that), but script text held in a variable
    /// escapes the scan entirely. A dynamic `eval`/`uplevel` (any level
    /// spelling) whose script head the analyser cannot read therefore
    /// makes every literal-surface check abstain AND widens the realm
    /// state: the hidden script may define procs, and a runtime-defined
    /// proc is a **persistent per-TMM global** — created once (typically
    /// in `RULE_INIT`), surviving across events, connections, and separate
    /// requests on the same TMM (§4c: `persist=YES`, identical on a
    /// second request). That is exactly the "runtime set of commands is
    /// unknowable" fact the existing dynamic-provider machinery models
    /// ([`super::types::AnalysisResult::has_dynamic_providers`] — the
    /// oracle's `CommandDomainWidening::DynamicProviders`, under which
    /// every head answers `BindingKnowledge::Unknown`), so it is wired
    /// through that flag rather than new state: W123/W120-class
    /// unresolved-name conclusions abstain for the rest of the document.
    ///
    /// Scope: iRules only, and only at top-level-or-event scope — the
    /// scopes §4c measured; the load-time *lexical* rejections themselves
    /// (a literal `proc` in a `when` body, a literal call head) are NOT
    /// softened, because the rule compiler cannot see runtime definitions
    /// either. Commands in the §4b disabled split never widen: an
    /// interpreter-absent head does not run, and a compiler-refused head
    /// never loads.
    fn widen_irules_dynamic_eval_bindings(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        body_indices: &[usize],
        scope_path: &[usize],
    ) {
        if !self.profile.is_irules() {
            return;
        }
        if !self
            .registry
            .as_deref()
            .is_some_and(|registry| is_irules_runtime_eval(registry, cmd_name))
        {
            return;
        }
        self.result.irules_runtime_eval_seen = true;
        if self.capture_event_substitutions {
            // A runtime-evaluated command can change the shared table across
            // events, including commands the rule compiler refuses in source.
            self.clear_event_substitution_commands();
        }
        if self.result.has_dynamic_providers {
            return;
        }
        // The script *head* is hidden exactly when the first script word is
        // a substitution (`$s`, `[build]`) or interpolates one; a bare
        // literal head (`uplevel 1 helper`) is still resolved at load time.
        let hidden_head = body_indices.first().is_some_and(|&first| {
            arg_tokens.get(first).is_some_and(|tok| {
                matches!(tok.kind, TokenType::Var | TokenType::Cmd)
                    || args.get(first).is_some_and(|text| {
                        super::diagnostics::helpers::has_substitution(text.trim(), tok)
                    })
            })
        });
        if !hidden_head {
            return;
        }
        if matches!(
            self.irules_execution_context(scope_path),
            tcl_registry::events::IrulesExecutionContext::TopLevel
                | tcl_registry::events::IrulesExecutionContext::EventBody
        ) {
            self.result.has_dynamic_providers = true;
        }
    }

    pub(super) fn clear_event_substitution_commands(&mut self) {
        self.event_capture_revoked = true;
        self.original_event_bodies.clear();
        self.result.event_substitution_commands.clear();
    }

    /// Completed event bodies from original root segments, before recovery.
    pub(super) fn event_body_spans(
        &self,
        commands: &[crate::segmenter::SegmentedCommand],
        realm: &crate::realm::CommandBindingRealm,
    ) -> Vec<tcl_lexer::Span> {
        let Some(registry) = self
            .registry
            .as_deref()
            .filter(|_| self.capture_event_substitutions && self.profile.is_irules())
        else {
            return Vec::new();
        };
        let events = super::irules_event_checks::event_registry();
        let mut spans: Vec<_> = commands
            .iter()
            .filter_map(|command| {
                original_event_body(&self.source, command, realm, registry, events)
            })
            .collect();
        spans.sort_unstable_by_key(|span| span.start());
        spans
    }

    /// Project a terminal open event from the original stream, before recovery.
    /// The normal event analyser still requires a complete declaration.
    pub(super) fn capture_unfinished_event(
        &mut self,
        command: &crate::segmenter::SegmentedCommand,
    ) {
        if !self.capture_event_substitutions || !self.profile.is_irules() {
            return;
        }
        let registry = self.registry.as_deref().expect("registry just stashed");
        let Some((body, base)) =
            unfinished_event_body(&self.source, command, &self.head_identities, registry)
        else {
            return;
        };
        let cfg = self.lexer_config().nested();
        let commands = crate::segmenter::segment_commands_with_offset_and_config(body, base, cfg);
        let Some(fragment) = commands.last().and_then(|command| {
            command
                .all_tokens
                .iter()
                .rev()
                .find(|token| !matches!(token.kind, TokenType::Eol | TokenType::Eof))
        }) else {
            return;
        };
        if commands
            .iter()
            .any(|command| unfinished_event_binding_is_unknown(registry, command, Some(*fragment)))
        {
            self.clear_event_substitution_commands();
            return;
        }
        let (fragment, open_index) = match fragment.kind {
            TokenType::Var => {
                let (substitutions, _) = super::scope::array_index_substitutions(
                    &self.source,
                    self.source.len(),
                    *fragment,
                    cfg,
                );
                match substitutions[..] {
                    [open] => (open, true),
                    _ => return,
                }
            }
            _ => (*fragment, false),
        };
        // An open index ends with its line, short of a final line ending.
        let mut rest = self.source.get(fragment.span.end() as usize..);
        if open_index {
            rest = rest.map(str::trim_ascii_end);
        }
        if fragment.kind == TokenType::Cmd
            && fragment.content_offset == 1
            && matches!(rest, Some("" | "]"))
            && let Some((inner, start)) = super::scope::inner_of(&self.source, fragment)
        {
            let mut sites = Vec::new();
            let children =
                super::scope::segment_event_substitution(inner, start, cfg, None, &mut sites);
            if children
                .iter()
                .any(|command| unfinished_event_binding_is_unknown(registry, command, None))
            {
                self.clear_event_substitution_commands();
            } else {
                self.result.event_substitution_commands.extend(sites);
            }
        }
    }

    fn enter_event_context(
        &mut self,
        enters_event_context: bool,
        args: &[String],
    ) -> (bool, Option<String>) {
        if !enters_event_context {
            return (false, None);
        }
        let previous = self.current_event.clone();
        self.current_event = args.first().cloned();
        (true, previous)
    }

    fn enter_registry_event_context(
        &mut self,
        command: &str,
        traits: tcl_registry::Traits,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) -> (bool, bool, Option<String>) {
        let is_event_handler = traits.contains(tcl_registry::Traits::IS_EVENT_HANDLER);
        let valid = self.irules_event_body_is_valid(
            command,
            is_event_handler,
            args,
            arg_tokens,
            arg_single,
        );
        let (entered, previous) =
            self.enter_event_context(is_event_handler && self.body_depth == 0 && valid, args);
        (valid, entered, previous)
    }

    fn irules_event_body_is_valid(
        &self,
        command: &str,
        is_event_handler: bool,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
    ) -> bool {
        if !self.profile.is_irules() || !is_event_handler {
            return true;
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let generation;
        let registry = if let Some(stashed) = self.registry.as_deref() {
            stashed
        } else {
            generation = self.analysis_context();
            generation.commands()
        };
        let closed = tcl_registry::events::closed_braced_argument_words(
            &self.source,
            arg_tokens,
            arg_single,
        );
        let declaration = closed
            .as_deref()
            .and_then(|closed| {
                tcl_registry::events::IrulesDeclarationArguments::new(
                    &words, arg_tokens, arg_single, closed,
                )
            })
            .and_then(|arguments| {
                registry.irules_top_level_declaration(
                    command,
                    arguments,
                    &tcl_registry::events::EventRegistry::build(),
                )
            });
        self.body_depth == 0
            && matches!(
                declaration,
                Some(tcl_registry::events::IrulesTopLevelDeclaration::Event { body_index, .. })
                    if arg_tokens.get(body_index).is_some_and(|token| token.kind == TokenType::Str)
            )
    }

    /// Record the script a test-definition command expects to raise
    /// ([`tcl_registry::CommandSpec::expected_completion`]): its codes
    /// option's value is a literal list of completion-code selectors and one
    /// of them is an error, or its error-code option asks for one.  A dynamic
    /// or unreadable value records nothing.
    fn record_expected_failure_script(
        &mut self,
        registry: &tcl_registry::CommandRegistry,
        cmd: &str,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        let Some(spec) = registry.get(cmd) else {
            return;
        };
        let Some(expected) = spec.expected_completion else {
            return;
        };
        let mut codes = None;
        let mut script = None;
        let mut error_code = None;
        let mut i = 0;
        while i < args.len() {
            let Some(option) = spec.options.iter().find(|o| o.matches(&args[i])) else {
                i += 1;
                continue;
            };
            let value = i + 1;
            if value < args.len() {
                if option.name == expected.codes_option {
                    codes = Some(value);
                } else if option.name == expected.script_option {
                    script = Some(value);
                } else if Some(option.name) == expected.error_code_option {
                    error_code = Some(value);
                }
            }
            i = value + option.value_word_count(args, i);
        }
        let Some(script) = script else {
            return;
        };
        let is_literal = |index: usize| {
            arg_tokens
                .get(index)
                .is_some_and(|tok| !matches!(tok.kind, TokenType::Var | TokenType::Cmd))
                && !args[index].contains(['$', '['])
        };
        let wants_error_code = error_code.is_some_and(|index| {
            is_literal(index)
                && tcl_registry::spec::ExpectedCompletion::error_code_asks_for_error(&args[index])
        });
        let numbers = tcl_syntax::number::Numbers::of_profile(Some(self.profile));
        let codes_admit_error = codes.is_some_and(|codes| {
            is_literal(codes)
                && self
                    .word_rules()
                    .split_list(&args[codes])
                    .is_ok_and(|words| {
                        words.iter().any(|word| {
                            let word = word.to_ascii_lowercase();
                            tcl_registry::completion::completion_code_selector(&word, numbers)
                                == Some(tcl_registry::completion::CompletionCode::Error)
                        })
                    })
        });
        let admits_error = codes_admit_error || wants_error_code;
        // Substitutions that build the script run before the test does, so
        // only a script written literally has its errors expected.
        let written_script = arg_tokens.get(script).filter(|tok| {
            tok.kind == TokenType::Str
                || (tok.kind == TokenType::Esc && !args[script].contains(['$', '[']))
        });
        if admits_error && let Some(tok) = written_script {
            self.expected_failure_spans.push(tok.span);
        }
    }

    /// The call with the list its first word expands written as words
    /// ([`crate::packed_options::unpacked_head`]).
    fn unpacked_head(
        &self,
        texts: &[String],
        tokens: &[Token],
        single: &[bool],
        expand: &[bool],
        fragments: &[Vec<crate::segmenter::WordFragment>],
    ) -> Option<SegmentedCommand> {
        let command = SegmentedCommand {
            span: Span::new(tokens.first()?.span.start(), tokens.last()?.span.end()),
            argv: tokens.to_vec(),
            texts: texts.to_vec(),
            word_fragments: fragments.to_vec(),
            single_token_word: single.to_vec(),
            all_tokens: tokens.to_vec(),
            is_partial: false,
            partial_delimiter: None,
            expand_word: Some(expand.to_vec()),
            preceding_comment: None,
        };
        crate::packed_options::unpacked_head(&self.source, &command, self.lexer_config())
    }

    /// The call with the options its last word holds written as words, when its
    /// command takes them that way ([`crate::packed_options`]).
    fn unpacked_options(
        &self,
        texts: &[String],
        tokens: &[Token],
        single: &[bool],
        expand: &[bool],
        scope_path: &[usize],
    ) -> Option<SegmentedCommand> {
        let head = texts.first()?;
        if tokens.last()?.kind != TokenType::Str {
            return None;
        }
        let registry = self.registry.as_deref()?;
        let imported = self.imported_registry_command(head, scope_path);
        let spec = registry.get(imported.as_deref().unwrap_or(head))?;
        spec.test_call?;
        let span = Span::new(tokens.first()?.span.start(), tokens.last()?.span.end());
        let command = SegmentedCommand {
            span,
            argv: tokens.to_vec(),
            texts: texts.to_vec(),
            word_fragments: Vec::new(),
            single_token_word: single.to_vec(),
            all_tokens: tokens.to_vec(),
            is_partial: false,
            partial_delimiter: None,
            expand_word: Some(expand.to_vec()),
            preceding_comment: None,
        };
        crate::packed_options::unpacked(&self.source, spec, &command, self.lexer_config())
    }

    /// Record the scripts of a test-definition command, and the scripts whose
    /// errors a command turns into its result (`catch`): a test that catches
    /// an error is about that error.
    fn record_caught_test_scripts(
        &mut self,
        registry: &tcl_registry::CommandRegistry,
        cmd: &str,
        args: &[&str],
        arg_tokens: &[Token],
        body_indices: &[usize],
    ) {
        let is_test = registry
            .get(cmd)
            .is_some_and(|spec| spec.test_call.is_some());
        for &index in body_indices {
            let Some(token) = arg_tokens.get(index) else {
                continue;
            };
            if is_test {
                self.test_script_spans.push(token.span);
            } else if catches_errors(registry, cmd, args, index) {
                self.caught_script_spans.push(token.span);
            }
        }
    }

    /// The registry command an unqualified `cmd_name` reaches through a
    /// `namespace import` in effect at `scope_path`, when the bare name has no
    /// spec of its own. Imports are in effect in their own namespace and, from
    /// `::`, everywhere, as in [`Self::imported_body_indices`].
    pub(super) fn imported_registry_command(
        &self,
        cmd_name: &str,
        scope_path: &[usize],
    ) -> Option<String> {
        if self.result.namespace_imports.is_empty()
            || cmd_name.contains("::")
            || self.body_scope_owns(cmd_name)
        {
            return None;
        }
        let registry = self.registry.as_deref()?;
        if self.is_loaded_registry_command(registry, cmd_name) {
            return None;
        }
        let cur_ns = self.command_resolution_namespace(scope_path);
        self.import_of_registry_command(registry, cmd_name, |ns| ns == cur_ns || ns == "::")
    }

    /// Whether the registry has a `cmd_name` that needs no package, or one this
    /// file requires. Another package's command of that name is not there to
    /// win over an import (`debug` from tcltest, and Tcllib's `debug`).
    fn is_loaded_registry_command(&self, registry: &CommandRegistry, cmd_name: &str) -> bool {
        registry.specs(cmd_name).iter().any(|spec| {
            spec.required_package.is_none_or(|package| {
                self.result
                    .package_requires
                    .iter()
                    .any(|required| required.name == package)
            })
        })
    }

    fn import_of_registry_command(
        &self,
        registry: &CommandRegistry,
        cmd_name: &str,
        in_effect: impl Fn(&str) -> bool,
    ) -> Option<String> {
        self.result
            .namespace_imports
            .iter()
            .filter(|imp| in_effect(&imp.ns))
            .filter_map(|imp| {
                tcl_cmd_core::namespace::imported_command_candidate(&imp.pattern, cmd_name)
            })
            .find(|candidate| registry.get(candidate).is_some())
    }

    /// Whether the bare `cmd_name` is a registry command this file imports.
    pub(super) fn is_imported_registry_command(&self, cmd_name: &str) -> bool {
        !cmd_name.contains("::")
            && self.registry.as_deref().is_some_and(|registry| {
                !self.is_loaded_registry_command(registry, cmd_name)
                    && self
                        .import_of_registry_command(registry, cmd_name, |_| true)
                        .is_some()
            })
    }

    /// Body-role indices for an *imported* command called by its unqualified
    /// name, plus the qualified registry name that owns them.
    ///
    /// `namespace import ::tcltest::*` followed by `test name desc { body }`
    /// calls the registry's `tcltest::test`, whose body roles only resolve
    /// under the qualified name. Re-queries through each recorded import so
    /// the body walk reaches inside the imported command's body.
    ///
    /// Conservative on both axes: the caller only asks when the bare name owns
    /// no body itself, and an import is only in effect where it was made — in
    /// its own namespace, or, for an import at global scope, everywhere via
    /// Tcl's unqualified-name fallback to `::`. An import inside
    /// `namespace eval ns { … }` must not resolve a bare call made in a
    /// sibling or parent namespace.
    fn imported_body_indices(
        &self,
        cmd_name: &str,
        body_args: &[&str],
        scope_path: &[usize],
    ) -> Option<(Vec<usize>, String)> {
        let registry = self.registry.as_deref()?;
        if cmd_name.contains("::") || self.result.namespace_imports.is_empty() {
            return None;
        }
        // The *command-resolution* namespace, since that is the one whose
        // imports an unqualified call consults: the lexical walk skips proc
        // scopes, so it misses a qualified-name proc's own namespace.
        let cur_ns = self.command_resolution_namespace(scope_path);
        for imp in &self.result.namespace_imports {
            if imp.ns != cur_ns && imp.ns != "::" {
                continue;
            }
            let Some(candidate) =
                tcl_cmd_core::namespace::imported_command_candidate(&imp.pattern, cmd_name)
            else {
                continue;
            };
            let idxs = registry.arg_indices_for_role(
                &candidate,
                body_args,
                tcl_registry::arg_role::ArgRole::Body,
            );
            if !idxs.is_empty() {
                return Some((idxs, candidate));
            }
        }
        None
    }

    /// Record the command that a bare first word of a script runs, where the
    /// words after it are only known at run time (`eval work $x`).
    pub(super) fn record_one_word_script(
        &mut self,
        text: &str,
        token: Token,
        scope_path: &[usize],
    ) -> bool {
        let Some(name) = one_word_script(text, token) else {
            return false;
        };
        let resolved = self.resolve_command_qualified_name(name, scope_path);
        self.push_command_reference(name.to_owned(), token.span, resolved, None);
        true
    }

    /// Analyse the script a [`tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS`]
    /// command actually evaluates: the `Tcl_ConcatObj` join of every word from
    /// `first` (its first `ArgRole::Body` index) to the end of the call.
    ///
    /// Two outcomes, both sound:
    ///
    /// - **Every trailing word is static script text** — walk the tail as
    ///   one script via [`super::utils::concat_script_window`], which
    ///   rebuilds it *in place* (content bytes at their true source offsets,
    ///   delimiters and gaps blanked to spaces) so every span the walk
    ///   records — command references, variable reads and writes,
    ///   diagnostics — lands on the exact bytes it describes, rename-safe.
    ///   `eval set l2 hello` is analysed as `set l2 hello`, so `l2` is
    ///   recorded as written and no arity error is invented.
    /// - **Any word is dynamic** (or its bytes cannot be mapped) — consume
    ///   the command without walking, the same answer
    ///   `handle_interp_eval_command` gives a multi-word `interp eval`:
    ///   substitution happens before concatenation, so the real script is
    ///   unknowable and every definedness or arity fact derived from the
    ///   written words would be a guess.
    fn dispatch_concatenated_script(
        &mut self,
        args: &[String],
        arg_tokens: &[Token],
        first: usize,
        scope_path: &[usize],
    ) {
        let (Some(words), Some(tokens)) = (args.get(first..), arg_tokens.get(first..)) else {
            return;
        };
        let Some(first_tok) = tokens.first() else {
            return;
        };
        let Some((script, span)) = super::utils::concat_script_window(words, tokens, &self.source)
        else {
            // The tail cannot be walked (a dynamic word). A braced first word
            // is still a literal script prefix — concatenation appends after
            // it, so its own commands run as written — and walking it keeps
            // every scope/definition it declares visible to the editor. The
            // `eval {script} $extra` shape (and a brace-mangled document
            // whose mis-extended body word drags real code into this arm)
            // must not lose the script to the decline.
            if first_tok.kind == TokenType::Str {
                self.analyse_body(&words[0], *first_tok, scope_path);
                return;
            }
            if self.record_one_word_script(&words[0], *first_tok, scope_path) {
                return;
            }
            // Declining the walk must not lose the *reference* a `$cmd` script
            // word carries — `uplevel #0 $cmd [list x y]` still dispatches
            // whatever `$cmd` holds.
            self.record_var_body_const_dispatch(*first_tok, scope_path);
            return;
        };
        // `analyse_body` walks only a `Str` (braced) body and anchors at
        // `span.start() + content_offset`; the window's text starts at its
        // span's own first byte, so the anchor carries no delimiter to skip.
        let anchor = Token::new(TokenType::Str, span);
        self.analyse_body(&script, anchor, scope_path);
    }

    /// Analyse a single body-role argument: fires `W105` and walks the script
    /// (through a scoped command environment when `body_scope` names one). Split out of [`Self::dispatch_body_arguments`]
    /// purely to keep that function under the line-count lint; the two
    /// always run together, once per body-role index.
    fn dispatch_one_body_argument(
        &mut self,
        body_text: &str,
        body_tok: Token,
        scope_path: &[usize],
        body_scope: Option<&'static tcl_registry::scoped::ScopedCommandEnv>,
    ) {
        self.record_var_body_const_dispatch(body_tok, scope_path);
        // When the body runs in a scoped command environment, record its
        // region (so the post-walk W123 pass and the LSP providers can
        // resolve the scoped heads by position) and push the environment
        // so the in-walk arity / subcommand checks resolve them too.
        if let Some(env) = body_scope {
            let start = body_tok.span.start() + u32::from(body_tok.content_offset);
            self.result
                .scoped_command_regions
                .push(super::types::ScopedBodyRegion {
                    span: tcl_lexer::Span::new(start, body_tok.span.end()),
                    env,
                });
            self.body_scope_stack.push(env);
            self.analyse_body(body_text, body_tok, scope_path);
            self.body_scope_stack.pop();
        } else {
            self.analyse_body(body_text, body_tok, scope_path);
        }
    }

    /// Record a bare `$var` script word (`eval $cmd`, `uplevel #0 $cmd …`) as
    /// a pending const-dispatch site: the variable's value is the command
    /// prefix actually dispatched, exactly the "value is a command prefix"
    /// shape `{*}$cmd` gets via `head_expanded`.
    ///
    /// `analyse_body` only ever recurses a literal `Str` body, so without
    /// this the site is invisible to `command_invocations` — found by
    /// hover/definition (which resolve independently off the cursor token)
    /// but missed by references/rename. Recorded the same way
    /// `record_var_or_cmd_command_site` records a command's own `$cmd`-headed
    /// dispatch, for `settle_const_dispatches` to resolve in the CFG/SSA
    /// phase.
    ///
    /// Shared by the ordinary body walk and the
    /// [`tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS`] decline path: a
    /// multi-word `uplevel #0 $cmd [list x y]` yields no analysable script,
    /// but `$cmd` is still a real dispatch whose reference must be recorded.
    ///
    /// Guarded to a "pure" reference — [`Analyser::split_braced_head`] leaving
    /// no suffix — so a composite word like `${cmd}Suffix`, a
    /// literal-concatenated value rather than `$cmd`'s own, is left alone.
    ///
    /// Comparing the first-`}` truncation against the whole raw text would
    /// also decline a *pure* reference whose name legitimately
    /// ends in `}`: at 9.x `${a{b}}` names the variable `a{b}`, and
    /// `token_text` hands that over as `a{b}` with the closer already outside
    /// the span. Asking the shared owner answers `Unterminated` there — no
    /// closer inside the text, so all of it is the name — and the dispatch is
    /// recorded instead of dropped.
    fn record_var_body_const_dispatch(&mut self, body_tok: Token, scope_path: &[usize]) {
        if body_tok.kind != TokenType::Var {
            return;
        }
        let sm = Self::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let raw = sm.token_text(body_tok);
        let (name, suffix) = self.split_braced_head(raw);
        let var_name = name.to_string();
        if !suffix.is_empty() {
            return;
        }
        let ns = self.command_resolution_namespace(scope_path);
        self.pending_const_dispatches
            .push(super::state::ConstDispatchSite {
                var_name,
                span: body_tok.span,
                ns,
                head_expanded: true,
            });
    }

    /// Record each [`tcl_registry::arg_role::ArgRole::CommandPrefix`] callback
    /// head of this call (`lsort -command myCompare`, `trace add … cb`,
    /// `interp alias {} a {} target`) as a `CommandInvocation`, so the
    /// callback is a first-class command reference: find-references, rename,
    /// call-hierarchy, code-lens usage counts, W123 unknown-command, and the
    /// callback-arity check all see it exactly like a direct call.  Only a
    /// literal bareword head is recorded (see
    /// [`crate::signature_scan::command_prefix`]); a dynamic `$cb` / `[..]`
    /// head stays unrecorded so W123 doesn't false-fire.
    fn record_command_prefix_invocations(
        &mut self,
        cmd_name: &str,
        words: CommandPrefixWords<'_, '_>,
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let source_map = Self::source_map(
            &self.source,
            &self.cached_line_index,
            self.cached_line_index_source_len,
        );
        let words = CommandPrefixWords {
            texts: words.texts,
            tokens: words.tokens,
            single_token: words.single_token,
            expanded: words.expanded,
            source_map: Some(&source_map),
        };
        let mut invs = crate::signature_scan::command_prefix::command_prefix_invocations(
            registry, cmd_name, words,
        );
        // Instance-method dispatch: `$obj method …` / `objName method …` where
        // the receiver's class is a registry-modelled object class and the
        // method declares a command prefix (`$g walk … -command cb`,
        // `$t walkproc … cb`).  The receiver's class comes from the progressive
        // `instance_classes` map (bound by a prior `struct::graph name` /
        // `set g [Class new]`), keyed by the bare handle (leading `$` stripped).
        if let Some(method) = words.texts.first() {
            // The handle is a bare object command (`objName method …`) or a
            // variable dispatch, whose head reconstructs as `$g` or `${g}` — map
            // all three to the `instance_classes` key (the bare name).
            let receiver = if cmd_name.starts_with('$') {
                tcl_lexer::whole_var_ref(cmd_name, self.lexer_config()).map(|extent| {
                    if extent.braced {
                        extent.name_in(cmd_name)
                    } else {
                        &cmd_name[1..]
                    }
                })
            } else {
                Some(cmd_name)
            };
            if let Some(class) =
                receiver.and_then(|receiver| self.result.instance_classes.get(receiver))
            {
                invs.extend(
                    crate::signature_scan::command_prefix::instance_method_command_prefix_invocations(
                        registry,
                        class,
                        method,
                        CommandPrefixWords {
                            texts: words.texts.get(1..).unwrap_or(&[]),
                            tokens: words.tokens.get(1..).unwrap_or(&[]),
                            single_token: words.single_token.get(1..).unwrap_or(&[]),
                            expanded: words.expanded.get(1..).unwrap_or(&[]),
                            source_map: Some(&source_map),
                        },
                    ),
                );
            }
        }
        for inv in invs {
            let resolved = self.resolve_command_qualified_name(&inv.head, scope_path);
            self.result.command_invocations.push(
                crate::signature_scan::types::SignatureCommandInvocation {
                    name: inv.head,
                    range: inv.span,
                    resolved_qualified_name: Some(resolved),
                    resolved_user_definition: false,
                    resolution_candidates: Vec::new(),
                    // The legacy direct-call arity path always skips a
                    // callback head (`None`); the callback-arity check reads
                    // `callback_baked_args` (0 for a bareword head, N for a
                    // braced multi-word prefix) + `callback_arity`.
                    argc: None,
                    callback_arity: Some(inv.appended),
                    callback_baked_args: inv.baked,
                    indirect: false,
                    rename_safe: true,
                    existence_probe: false,
                    is_mathfunc_call: false,
                    ensemble_dispatch: None,
                    subcommand_word: None,
                    command_end: None,
                },
            );
        }
    }

    /// Record a **command reference** — a command named as data rather than
    /// invoked with a fixed argument list at this span (an `info body` target,
    /// a `forward` / ensemble `-map` target, an expression math function).
    /// `written` is the head as it appears, `span` its token, `resolved` the
    /// qualified command it denotes; [`Self::finalise_invocation_resolutions`]
    /// recovers the namespace from the `(written, resolved)` pair and settles
    /// the candidate list, so a rename rewrites only the written token.  `argc`
    /// is the call-site argument count for arity checking, or `None` when the
    /// site merely names the command.
    pub(in crate::analyser) fn push_command_reference(
        &mut self,
        written: String,
        span: Span,
        resolved: String,
        argc: Option<usize>,
    ) {
        self.push_command_reference_with_policy(written, span, resolved, argc, false);
    }

    /// [`Self::push_command_reference`] with an explicit existence policy:
    /// `existence_probe: true` records a reference the W123 pass must skip
    /// (the probed command legitimately may not exist).
    pub(in crate::analyser) fn push_command_reference_with_policy(
        &mut self,
        written: String,
        span: Span,
        resolved: String,
        argc: Option<usize>,
        existence_probe: bool,
    ) {
        self.result.command_invocations.push(
            crate::signature_scan::types::SignatureCommandInvocation {
                name: written,
                range: span,
                resolved_qualified_name: Some(resolved),
                resolved_user_definition: false,
                resolution_candidates: Vec::new(),
                argc,
                callback_arity: None,
                callback_baked_args: 0,
                indirect: false,
                rename_safe: true,
                existence_probe,
                is_mathfunc_call: false,
                ensemble_dispatch: None,
                subcommand_word: None,
                command_end: None,
            },
        );
    }

    /// [`Self::push_command_reference`] for the **subcommand word** of an
    /// `<ensemble> <sub> …` dispatch: an existence-probed reference to the
    /// mapped target that also carries the mapping's provenance
    /// ([`crate::signature_scan::types::SignatureCommandInvocation::ensemble_dispatch`],
    /// so rename can tell a `-map` key — an arbitrary name it
    /// must leave alone — from a `-subcommands` entry, which is the target's
    /// own tail and has to move with it.
    ///
    /// A dedicated method rather than another parameter on
    /// [`Self::push_command_reference_with_policy`]: every dispatch word is
    /// existence-probed for the same reason (`make` is never independently
    /// callable), so the two facts always travel
    /// together and callers cannot pair them wrongly.
    pub(in crate::analyser) fn push_ensemble_dispatch_reference(
        &mut self,
        written: String,
        span: Span,
        entry: &super::types::EnsembleSubcommandTarget,
        argc: Option<usize>,
    ) {
        self.result.command_invocations.push(
            crate::signature_scan::types::SignatureCommandInvocation {
                name: written,
                range: span,
                resolved_qualified_name: Some(entry.target.clone()),
                resolved_user_definition: false,
                resolution_candidates: vec![entry.target.clone()],
                argc,
                callback_arity: None,
                callback_baked_args: 0,
                indirect: false,
                rename_safe: true,
                existence_probe: true,
                is_mathfunc_call: false,
                ensemble_dispatch: Some(entry.provenance),
                subcommand_word: None,
                command_end: None,
            },
        );
    }

    /// [`Self::push_command_reference`] for an `expr` math-function call —
    /// see
    /// [`crate::signature_scan::types::SignatureCommandInvocation::is_mathfunc_call`].
    /// A dedicated method rather than another positional bool on
    /// [`Self::push_command_reference_with_policy`]: it has exactly one
    /// caller, and a same-typed `existence_probe, is_mathfunc_call` pair
    /// invites a silently-transposed call.
    pub(in crate::analyser) fn push_mathfunc_command_reference(
        &mut self,
        written: String,
        span: Span,
        resolved: String,
        argc: Option<usize>,
    ) {
        self.result.command_invocations.push(
            crate::signature_scan::types::SignatureCommandInvocation {
                name: written,
                range: span,
                resolved_qualified_name: Some(resolved),
                resolved_user_definition: false,
                resolution_candidates: Vec::new(),
                argc,
                callback_arity: None,
                callback_baked_args: 0,
                indirect: false,
                rename_safe: true,
                existence_probe: false,
                is_mathfunc_call: true,
                ensemble_dispatch: None,
                subcommand_word: None,
                command_end: None,
            },
        );
    }

    /// Record each [`tcl_registry::arg_role::ArgRole::CommandName`] argument as
    /// a command invocation: a bare command name held as data (`info body
    /// PROC`, `info args PROC`, `info default PROC …`) that navigation must
    /// reach, but which is *not* invoked here — so it carries no call arity.
    /// A dynamic word (`info body $p`) names no static command and is skipped.
    fn record_command_name_invocations(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        // Required-existence references and probe references share the
        // recording; only the existence policy carried on the record
        // differs (a probe never feeds W123).
        for (role, probe) in [
            (tcl_registry::arg_role::ArgRole::CommandName, false),
            (tcl_registry::arg_role::ArgRole::CommandNameProbe, true),
        ] {
            for idx in registry.arg_indices_for_role(cmd_name, &arg_strs, role) {
                let (Some(name), Some(tok)) = (args.get(idx), arg_tokens.get(idx)) else {
                    continue;
                };
                if name.is_empty() || crate::naming::is_dynamic_word(name) {
                    continue;
                }
                // A glob pattern probes a *set* of commands, not one exact
                // name — no single reference identity exists, so abstain.
                if probe && name.contains(['*', '?']) {
                    continue;
                }
                let resolved = self.resolve_command_qualified_name(name, scope_path);
                self.push_command_reference_with_policy(
                    name.clone(),
                    tok.span,
                    resolved,
                    None,
                    probe,
                );
            }
        }
    }

    /// The per-command occurrence tables the registry's **argument roles**
    /// produce, recorded together because they are the same walk over the same
    /// role query:
    ///
    /// * [`tcl_registry::ArgRole::NamespaceName`] words → `namespace_refs`, so
    ///   a namespace name is a navigable symbol rather than an inert word;
    /// * computed [`tcl_registry::ArgRole::VarWrite`] /
    ///   [`tcl_registry::ArgRole::VarRead`] / [`tcl_registry::ArgRole::VarCell`]
    ///   words → `dynamic_variable_names`, with what the constant lattice
    ///   proves about the value.
    fn record_arg_role_facts(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        scope_path: &[usize],
    ) {
        self.record_namespace_name_references(cmd_name, args, arg_tokens, scope_path);
        self.record_dynamic_variable_name_sites(cmd_name, args, arg_tokens, arg_single, scope_path);
    }

    /// Record each [`tcl_registry::arg_role::ArgRole::NamespaceName`]
    /// argument as a [`NamespaceRef`](super::types::NamespaceRef): a word
    /// naming a namespace, which navigation must reach.
    ///
    /// A **relative** name roots against the call site's own
    /// command-resolution namespace, which is what Tcl does — pinned on
    /// tclsh 9.0.4 and 8.6.16, byte-identically: inside `namespace eval
    /// ::outer`, `namespace exists inner` answers `1` (it means
    /// `::outer::inner`) while the same words at global scope answer `0`.
    /// A proc body's current namespace is its *defining* namespace, which is
    /// exactly what [`Self::command_resolution_namespace`] reports.
    ///
    /// A dynamic word (`namespace eval $ns { … }`) names no static namespace
    /// and is the **only** skip. The declaring flag comes from the registry's
    /// [`tcl_registry::Traits::DECLARES_NAMESPACE`], never from the
    /// subcommand's spelling: `namespace eval` declares, `namespace inscope`
    /// — same argument layout, same analyser hook — does not.
    ///
    /// The **empty** literal is a real namespace name and is recorded like
    /// any other relative one.  It needs no special case, because it *is* the
    /// ordinary relative rule: `crate::naming::qualify` maps it to `::` at
    /// global scope and to `::outer::` inside `namespace eval ::outer`, which
    /// is exactly what tclsh 9.0.4 and 8.6.16 do (byte-identical). At global
    /// scope `namespace exists {}` is `1`, `namespace children {}` equals
    /// `namespace children ::`, `namespace inscope {} {namespace current}` is
    /// `::`, and `namespace eval {} {…}` reopens the global namespace
    /// (`namespace current` inside is `::`, and the variables it sets land in
    /// `::`). Inside `namespace eval ::outer` the very same word means a
    /// namespace that cannot exist: `namespace exists {}` is `0`, `namespace
    /// children {}` fails `namespace "" not found in "::outer"`, and
    /// `namespace eval {} {…}` fails `can't create namespace "": only global
    /// namespace can have empty name`.  Recording it as `::outer::` — a name
    /// nothing ever declares — makes navigation abstain there, which is the
    /// right answer.
    ///
    /// A **whitespace-only** word is not empty and is not special either:
    /// `namespace eval " " {…}` genuinely creates a namespace named `" "`,
    /// which both interpreters list as `{:: }` among `namespace children ::`.
    fn record_namespace_name_references(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        let indices = registry.arg_indices_for_role(
            cmd_name,
            &arg_strs,
            tcl_registry::arg_role::ArgRole::NamespaceName,
        );
        if indices.is_empty() {
            return;
        }
        let declares = registry
            .call_traits(cmd_name, &arg_strs)
            .contains(tcl_registry::Traits::DECLARES_NAMESPACE);
        let here = self.command_resolution_namespace(scope_path);
        for idx in indices {
            let (Some(name), Some(tok)) = (args.get(idx), arg_tokens.get(idx)) else {
                continue;
            };
            if crate::naming::is_dynamic_word(name) {
                continue;
            }
            self.result.namespace_refs.push(super::types::NamespaceRef {
                qualified_name: crate::naming::qualify(&here, name),
                span: tok.span,
                declares,
            });
        }
    }

    /// Record each computed variable-name argument as a
    /// [`DynamicVariableNameSite`](super::types::DynamicVariableNameSite):
    /// the word's span plus the name it provably evaluates to, when the
    /// constant lattice dominates the site.
    ///
    /// Which argument of which command names a variable is the registry's
    /// answer ([`tcl_registry::ArgRole::VarWrite`] /
    /// [`tcl_registry::ArgRole::VarRead`] / [`tcl_registry::ArgRole::VarCell`]);
    /// whether the word is computed is
    /// [`crate::dynamic_names::names_a_dynamic_variable`]'s.  No command name
    /// is matched here.
    ///
    /// A **brace-quoted** word is skipped: `set {$n} 1` names the variable
    /// literally called `$n` and substitutes nothing (tclsh 8.6.14: `set {$n}
    /// v; info exists {$n}` -> 1 while `info exists n` -> 0).  The word text
    /// alone cannot tell the two spellings apart, so the token kind decides —
    /// the same authority `dynamic_names::scan_command` uses for the compiler
    /// -side barrier.
    ///
    /// The resolution is [`Self::resolve_dynamic_word`]'s, which folds only
    /// through values that **dominate** the site: a branch-conditional
    /// binding, a parameter, or a `[…]` substitution yields `None`, which a
    /// consumer must read as "could be anything".
    fn record_dynamic_variable_name_sites(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        for (role, writes) in [
            (ArgRole::VarWrite, true),
            (ArgRole::VarRead, false),
            (ArgRole::VarCell, false),
        ] {
            for idx in registry.arg_indices_for_role(cmd_name, &arg_strs, role) {
                let (Some(word), Some(tok)) = (args.get(idx), arg_tokens.get(idx)) else {
                    continue;
                };
                if tok.kind == TokenType::Str
                    || !crate::dynamic_names::names_a_dynamic_variable(word)
                {
                    continue;
                }
                // A word carrying both roles (a read-modify-write target)
                // is one site, recorded under the write it also performs.
                if self
                    .result
                    .dynamic_variable_names
                    .iter()
                    .any(|s| s.span == tok.span)
                {
                    continue;
                }
                let is_single = arg_single.get(idx).copied().unwrap_or(false);
                let resolved = self.resolve_dynamic_word(word, Some(*tok), is_single, scope_path);
                self.result
                    .dynamic_variable_names
                    .push(super::types::DynamicVariableNameSite {
                        span: tok.span,
                        resolved,
                        writes,
                    });
            }
        }
    }

    /// The content span of a call's first argument, when it is a literal word
    /// an ensemble could read as its subcommand.
    ///
    /// The span has to spell `text` exactly, because a rename overwrites it:
    /// a word written with a backslash sequence gives `None`.
    fn literal_subcommand_word(
        &self,
        text: Option<&str>,
        token: Option<Token>,
        expanded: bool,
    ) -> Option<Span> {
        let text = text.filter(|t| !t.is_empty())?;
        if expanded || crate::naming::is_dynamic_word(text) {
            return None;
        }
        let span = super::diagnostics::subcommand_content_span(token?);
        (self.source.get(span.start() as usize..span.end() as usize) == Some(text)).then_some(span)
    }

    /// The words the command at `head` evaluates as expressions, read from the
    /// command its name resolves to there: a head a user definition rebound
    /// (`proc if …`) receives a braced condition as plain text.
    fn expression_word_indices(
        &self,
        cmd_name: &str,
        args: &[String],
        head: Option<&Token>,
    ) -> Vec<usize> {
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let resolved = head.map_or(cmd_name, |head| {
            self.head_identities
                .head_words(cmd_name, head.span.start())
                .resolved
        });
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        registry.arg_indices_for_role(resolved, &words, ArgRole::Expr)
    }

    /// Walk every argument's source slice for ``[cmd ...]``
    /// substitutions and record each nested head as its own
    /// ``CommandInvocation``.  Extracted from
    /// [`Self::process_command`] for readability — without this,
    /// calls embedded inside argument expressions
    /// (``set x [helper $foo]``, ``puts "got [count $items]"``,
    /// ``if { [HTTP::uri] eq "/foo" }``) aren't tracked, which
    /// breaks workspace usage counts, find-references, rename,
    /// and call-hierarchy.
    fn record_nested_invocations_from_args(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens_in: &[Token],
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) {
        // Which arguments are *expressions*?  A `[...]` inside a braced
        // expr arg is a real invocation (`if {[acl_ok]} …`), but a `[...]`
        // inside a braced *data* word is literal (`set x {[noeval]}`) — so
        // a braced word is scanned only when it is an `Expr` arg.  A braced
        // *body* arg is covered separately by `analyse_body`.
        let expr_indices = self.expression_word_indices(cmd_name, args, arg_tokens_in.first());
        // A command whose *name* is itself a substitution (`[x] hi`):
        // descend a `Cmd` head too, since every token including the
        // head can hold a nested invocation (the head's *name* is
        // recorded separately by `process_command`; this records what
        // it substitutes).
        if let Some(head) = arg_tokens_in.first()
            && head.kind == TokenType::Cmd
        {
            self.record_invocations_from_cmd_token(*head, scope_path, syntax);
        }
        for (i, arg_tok) in arg_tokens_in.iter().enumerate().skip(1) {
            let arg_start = arg_tok.span.start();
            let arg_end = arg_tok.span.end() as usize;
            let src_len = self.source.len();
            if arg_start as usize >= src_len || arg_end > src_len {
                continue;
            }
            if arg_tok.kind == TokenType::Cmd {
                self.record_invocations_from_cmd_token(*arg_tok, scope_path, syntax);
            } else if arg_tok.kind == TokenType::Str {
                // Braced word: scan its `[...]` substitutions only when it
                // is an expression argument (substitutions are then active);
                // a braced data word stays opaque (a non-expr braced word
                // is never walked as a script).
                if expr_indices.contains(&(i - 1)) {
                    self.record_invocations_from_expr_token(*arg_tok, scope_path, syntax);
                }
            } else {
                // `Esc` (bareword / quoted): substitutions are active, so
                // scan.  Clone the slice into an owned ``String`` so the
                // helper can take ``&mut self`` without conflicting with the
                // source borrow.
                let Some(arg_src) =
                    Analyser::source_slice(&self.source, arg_start as usize, arg_end)
                        .map(str::to_owned)
                else {
                    continue;
                };
                let first = self.result.command_invocations.len();
                for fragment in self.cmd_fragments(*arg_tok, self.lexer_config()) {
                    if fragment.kind == TokenType::Cmd {
                        self.record_invocations_from_cmd_token(fragment, scope_path, syntax);
                    }
                }
                self.record_invocations_from_word_token(
                    *arg_tok, &arg_src, arg_start, scope_path, first,
                );
            }
        }
    }

    /// Inner: ``Cmd`` (``[…]``) substitution tokens.  Descend the
    /// substitution into a child CST ([`descend_token`]), segment it,
    /// and record *every* inner command's bareword head, recursing
    /// into nested ``[...]``.
    ///
    /// A flat [`first_command_head`] scan would record only the
    /// *first* head of each ``[...]``, dropping ``;``- / newline-
    /// separated commands (`[foo; bar]` → only `foo`); the CST
    /// descent finds them all.
    fn record_invocations_from_cmd_token(
        &mut self,
        arg_tok: Token,
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) {
        let config = self.lexer_config();
        // Collect the inner heads first (this borrows `self.source`
        // through the `SourceMap`); resolve + push afterwards so the
        // immutable source borrow has ended.
        let mut collected = NestedHeads::new(syntax, &self.head_identities);
        {
            let sm = Analyser::source_map(
                &self.source,
                &self.cached_line_index,
                self.cached_line_index_source_len,
            );
            // `arg_tok` is the *merged* argv token.  For a compound word
            // whose first fragment is a `[…]` substitution (`[foo]bar`,
            // `[foo]$x`, `[foo]bar[baz]`), `segments_from_tree` widens the
            // span from the first fragment's start to the *last* fragment's
            // end.  Descending that merged span would re-lex the trailing
            // literal as a script and record a bogus head (`[foo]bar` →
            // `foo]bar`).  Descend each `[…]` fragment instead, walking the
            // unmerged token stream; a single-fragment `[…]` word yields
            // just itself.
            for frag in self.cmd_fragments(arg_tok, config) {
                collect_substitution_heads(
                    &sm,
                    self.registry.as_deref(),
                    frag,
                    config,
                    &mut collected,
                    NestedCommandRegion::Substitution,
                );
            }
        }
        let NestedHeads {
            heads,
            expr_tokens,
            caught,
            ..
        } = collected;
        self.caught_script_spans.extend(caught);
        self.push_collected_heads(heads, scope_path, syntax);
        // Math-function applications inside any nested `[expr {…}]` dispatch
        // to `::tcl::mathfunc::<fn>` — recorded here (with `&mut self`) because
        // the free-function collection can't resolve that namespace.
        for (expr_tok, frame) in expr_tokens {
            let path = self.nested_scope_path(frame.as_ref(), scope_path, syntax);
            self.record_expr_function_invocations(expr_tok, &path);
        }
    }

    /// Recognise the tcllib `namespace eval $ns [list namespace unknown
    /// $handler]` idiom: the ``[...]`` body is a
    /// `Cmd` token, so [`Self::analyse_body`]'s literal-`{...}`-only gate
    /// never walks it as a script, and the generic nested-substitution
    /// scan resolves the segment's head to `list` (never dispatching
    /// `AnalyserHookId::NamespaceUnknown`) — so the handler installation
    /// is invisible to every existing path. Narrowly recognises the
    /// exact `list namespace unknown ?HANDLER?` shape and, on a match,
    /// calls [`Self::handle_namespace_unknown_command`] unmodified with
    /// the quoted command's `["unknown", HANDLER?]` args slice, reusing its
    /// established empty/query-form gating rather than reimplementing
    /// it. Both halves are registry facts: the `list` build is the command
    /// carrying `BUILDS_COMMAND_PREFIX`, and the quoted command is the one
    /// the `NamespaceUnknown` hook is stamped on.
    ///
    /// Deliberately narrow: does not recognise the same idiom built via
    /// `concat`, `format`, `linsert`, string concatenation, or a
    /// `list`-building helper proc — a documented scope boundary, not
    /// an oversight (no attested real-world instance of those forms).
    pub(super) fn detect_list_wrapped_namespace_unknown(&mut self, body_tok: Token) {
        if body_tok.kind != TokenType::Cmd {
            return;
        }
        let config = self.lexer_config();
        // Collect the descended segments first (this borrows
        // `self.source` through the `SourceMap`); call the `&mut self`
        // handler afterwards, once the immutable borrow has ended — the
        // same two-phase shape as `record_invocations_from_cmd_token`.
        let segs: Vec<SegmentedCommand> = {
            let sm = Self::source_map(
                &self.source,
                &self.cached_line_index,
                self.cached_line_index_source_len,
            );
            let mut segs = Vec::new();
            for frag in self.cmd_fragments(body_tok, config) {
                if frag.kind != TokenType::Cmd || sm.token_text(frag).is_empty() {
                    continue;
                }
                let descended = descend_token(&sm, frag, config);
                segs.extend(segments_from_tree(descended.tree(), &sm));
            }
            segs
        };
        let registry = self.registry.clone().unwrap_or_else(fallback_registry);
        for seg in &segs {
            // `list HEAD word …` quotes the command it builds — the
            // registry's `BUILDS_COMMAND_PREFIX` reading — and that command
            // installs the handler when it resolves to the hook `namespace
            // unknown` is stamped with: no spelling is compared here.
            let Some(quoted) = crate::script_arg::list_build_effective_command(&registry, seg)
            else {
                continue;
            };
            if !(2..=3).contains(&quoted.texts.len())
                || self.resolve_analyser_hook(quoted.name(), quoted.args())
                    != Some(tcl_registry::hooks::AnalyserHookId::NamespaceUnknown)
            {
                continue;
            }
            self.handle_namespace_unknown_command(quoted.args());
        }
    }

    /// Run the per-command syntactic dispatch
    /// ([`Self::emit_dispatch_site_diagnostics`] — security W101-W312,
    /// bounds W230-W242, W001 / W004 / W304, arity E002-E003, …) on every
    /// command nested in a ``[…]`` substitution of this command's words,
    /// recursing into further nested substitutions and the nested
    /// commands' own bodies.  The main analyser walk descends proc /
    /// control-flow *bodies* (so those commands are already checked) but
    /// never a ``[…]`` substitution, which it treats as an opaque value —
    /// so `set fh [open "|$cmd" r]` / `set x [string index abc 99]` would
    /// otherwise escape the per-command checks.
    ///
    /// Only ``[…]`` regions are entered here; everything reached from
    /// inside one is invisible to the main walk, so the recursion may
    /// freely descend the nested commands' own bodies and substitutions
    /// without double-firing a diagnostic the main walk already emitted.
    /// `scope_path` is the enclosing command's scope — a substitution
    /// runs in the same frame as the command it is embedded in.
    fn run_nested_command_diagnostics(
        &mut self,
        arg_tokens_in: &[Token],
        word_fragments: &[Vec<crate::segmenter::WordFragment>],
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) {
        // Collect the descended substitution commands first (this borrows
        // `self.source` through the `SourceMap`); run the `&mut self`
        // dispatch afterwards, once the immutable borrow has ended.  Each
        // `SegmentedCommand` is fully owned (absolute spans), so it
        // outlives the borrow.
        let config = self.lexer_config();
        let mut nested = Vec::new();
        let mut execution = self.interpreter_execution;
        {
            let sm = Analyser::source_map(
                &self.source,
                &self.cached_line_index,
                self.cached_line_index_source_len,
            );
            let walk = NestedWalk {
                sm: &sm,
                registry: self.registry.as_deref(),
                config,
                syntax,
                bindings: Some(&self.head_identities),
                frame: None,
            };
            for (word_index, arg_tok) in arg_tokens_in.iter().enumerate() {
                let start = arg_tok.span.start() as usize;
                let end = arg_tok.span.end() as usize;
                if start > self.source.len() || end > self.source.len() || start > end {
                    continue;
                }
                let fragments = word_fragments.get(word_index).map_or_default(Vec::as_slice);
                if arg_tok.kind == TokenType::Var {
                    execution = self.collect_variable_word_substitutions(
                        &walk,
                        fragments,
                        &mut nested,
                        execution,
                        scope_path,
                    );
                } else {
                    for fragment in fragments {
                        execution = collect_nested_word_token(
                            &walk,
                            fragment.token,
                            &mut nested,
                            0,
                            NestedCommandRegion::Substitution,
                            execution,
                        );
                    }
                }
            }
        }
        for seg in nested {
            let path = self.nested_scope_path(seg.frame.as_ref(), scope_path, syntax);
            self.dispatch_nested_segment(&seg, &path);
        }
        self.interpreter_execution = execution;
    }

    fn collect_variable_word_substitutions(
        &self,
        walk: &NestedWalk<'_, '_>,
        fragments: &[crate::segmenter::WordFragment],
        out: &mut Vec<NestedCommand>,
        mut execution: InterpreterExecution,
        scope_path: &[usize],
    ) -> InterpreterExecution {
        if execution == InterpreterExecution::Skipped {
            return execution;
        }
        let requires_binding = execution != InterpreterExecution::Definite;
        for fragment in fragments {
            execution = collect_nested_word_token(
                walk,
                fragment.token,
                out,
                0,
                NestedCommandRegion::Substitution,
                execution,
            );
            if fragment.token.kind == TokenType::Var && requires_binding {
                // Earlier substitutions can change the frame. Before
                // them, a dominating local write keeps the suffix possible.
                let name = walk.sm.token_text(fragment.token);
                if !out.is_empty() || !self.has_protected_local_value(name, scope_path) {
                    return execution;
                }
            }
        }
        execution
    }

    fn has_protected_local_value(&self, name: &str, scope_path: &[usize]) -> bool {
        !crate::naming::is_qualified(name.as_bytes())
            && !name.contains('(')
            && super::scope::scope_at(&self.result.global_scope, scope_path)
                .filter(|scope| scope.kind != super::types::ScopeKind::Uplevel)
                .and_then(|scope| scope.variables.get(name))
                .is_some_and(|variable| variable.link_target.is_none())
            && self
                .const_strings
                .get(scope_path)
                .is_some_and(|values| values.contains_key(name))
            && self
                .lookup_dominating_const_string(name, scope_path)
                .is_some()
    }

    /// **W105** for a command written inside a ``[…]`` substitution — see
    /// [`Self::emit_w105_at_body_roles`].
    fn emit_substitution_w105(&mut self, seg: &SegmentedCommand, scope_path: &[usize]) {
        let (Some(head), Some(head_tok)) = (seg.texts.first(), seg.argv.first()) else {
            return;
        };
        self.emit_w105_at_body_roles(
            head,
            *head_tok,
            BodyWords {
                args: seg.texts.get(1..).unwrap_or(&[]),
                arg_tokens: seg.argv.get(1..).unwrap_or(&[]),
                single: seg.single_token_word.get(1..).unwrap_or(&[]),
                fragments: seg.word_fragments.get(1..).unwrap_or(&[]),
                expanded: seg
                    .expand_word
                    .as_deref()
                    .and_then(|marks| marks.get(1..))
                    .unwrap_or(&[]),
            },
            scope_path,
        );
    }

    /// **W105** at every script position of one written command, wherever it
    /// is written and whichever handler walks its body: the surface's
    /// `ArgRole::Body` indices of the registry name the head resolves to
    /// there (or of the command a namespace import names), or only the first
    /// of a concatenating script. A head a user definition rebound
    /// (`proc eval …`) has no builtin script positions.
    fn emit_w105_at_body_roles(
        &mut self,
        head: &str,
        head_tok: Token,
        words: BodyWords<'_>,
        scope_path: &[usize],
    ) {
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let resolved = self
            .head_identities
            .head_words(head, head_tok.span.start())
            .resolved
            .to_owned();
        let cmd_name = resolved.as_str();
        if cmd_name.is_empty() {
            return;
        }
        let BodyWords {
            args,
            arg_tokens,
            single,
            fragments,
            expanded,
        } = words;
        let body_args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut body_indices = self.command_surface(&registry).arg_indices_for_role(
            cmd_name,
            &body_args,
            tcl_registry::arg_role::ArgRole::Body,
        );
        let mut owner = resolved.clone();
        if body_indices.is_empty()
            && let Some((indices, candidate)) =
                self.imported_body_indices(cmd_name, &body_args, scope_path)
        {
            body_indices = indices;
            owner = candidate;
        }
        if script_concatenates(&registry, &owner, &body_indices, args.len()) {
            body_indices.truncate(1);
        }
        retain_script_words(&registry, &owner, expanded, arg_tokens, &mut body_indices);
        let same_frame = registry.plain_body_arg_indices(&owner, &body_args);
        for index in body_indices {
            let Some(body_tok) = arg_tokens.get(index).copied() else {
                continue;
            };
            self.emit_w105_unbraced_body(
                cmd_name,
                BodyPosition {
                    command: &owner,
                    args,
                    index,
                    fragments: fragments.get(index).map_or(&[], Vec::as_slice),
                    same_frame: same_frame.contains(&index),
                },
                body_tok,
                single.get(index).copied().unwrap_or(false),
            );
        }
    }

    /// Run the per-command syntactic dispatch on every command nested in a
    /// ``[…]`` substitution that appears inside a *braced expression*
    /// argument (`if { [acl_ok] } …`, `while { [done $x] } …`).  Such an
    /// argument is a `Str` (braced) token, so it is opaque to
    /// [`Self::run_nested_command_diagnostics`] (which only descends bare
    /// `Cmd` argument tokens) — yet the expression's `[…]` substitutions
    /// are live commands the main walk never reaches.
    fn run_nested_expr_diagnostics(
        &mut self,
        (cmd_name, cmd_tok): (&str, &Token),
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) {
        let expr_indices = self.expression_word_indices(cmd_name, args, Some(cmd_tok));
        if expr_indices.is_empty() {
            return;
        }
        let config = self.lexer_config();
        let mut nested = Vec::new();
        {
            let sm = Analyser::source_map(
                &self.source,
                &self.cached_line_index,
                self.cached_line_index_source_len,
            );
            let walk = NestedWalk {
                sm: &sm,
                registry: self.registry.as_deref(),
                config,
                syntax,
                bindings: Some(&self.head_identities),
                frame: None,
            };
            for idx in expr_indices {
                // Only a *braced* expr arg is opaque to the bare-`Cmd` walk;
                // an unbraced `[…]` expr arg is itself a `Cmd` token already
                // descended by `run_nested_command_diagnostics`.
                let Some(tok) = arg_tokens.get(idx) else {
                    continue;
                };
                if tok.kind != TokenType::Str {
                    continue;
                }
                collect_nested_expression_segments(
                    &walk,
                    *tok,
                    &mut nested,
                    0,
                    InterpreterExecution::Definite,
                );
            }
        }
        for seg in nested {
            let path = self.nested_scope_path(seg.frame.as_ref(), scope_path, syntax);
            self.dispatch_nested_segment(&seg, &path);
        }
    }

    /// Run the full per-command diagnostic dispatch on one command
    /// descended from a ``[…]`` substitution: the syntactic emitters
    /// ([`Self::emit_dispatch_site_diagnostics`]) plus the EXPR-argument
    /// walk ([`Self::dispatch_expr_arguments`], which hosts W100 / W110 /
    /// W114 / W003).  The main walk runs both on a top-level command but
    /// only the syntactic half reaches substitution commands by
    /// default, so an unbraced `expr` inside `[…]`
    /// (`set y [expr $a + $b]`) would otherwise escape W100.
    /// [`Self::note_data_words`] for a command found in a substitution.
    fn note_segment_data_words(&mut self, seg: &SegmentedCommand, scope_path: &[usize]) {
        let words = WordFacts {
            single: seg.single_token_word.get(1..).unwrap_or(&[]),
            expanded: seg
                .expand_word
                .as_deref()
                .and_then(|e| e.get(1..))
                .unwrap_or(&[]),
        };
        let args = seg.texts.get(1..).unwrap_or(&[]);
        let Some(&head_tok) = seg.argv.first() else {
            return;
        };
        self.note_data_words(
            (seg.name(), head_tok),
            args,
            seg.argv.get(1..).unwrap_or(&[]),
            words,
            scope_path,
        );
    }

    fn dispatch_nested_segment(&mut self, nested: &NestedCommand, scope_path: &[usize]) {
        let NestedCommand {
            segment: seg,
            region,
            execution,
            ..
        } = nested;
        if seg.texts.is_empty() || seg.argv.is_empty() {
            return;
        }
        let cmd_name = seg.texts[0].clone();
        let cmd_tok = seg.argv[0];
        // Safe-interpreter visibility gate: a `[…]` bracket
        // substitution always invokes its head immediately, wherever it
        // appears — `set x [source b.tcl]`, `if {[exec ls] ne ""} …` — so a
        // command nested this way must pass the same gate a top-level
        // command does (`Self::safe_interp_visibility_gate`'s doc). Every
        // nesting depth this walker's caller
        // (`collect_substitution_segments` / `collect_segment_recursive`)
        // already discovers is covered for free; a no-op outside a tracked
        // safe interpreter.
        if self.safe_interp_visibility_gate(&cmd_name, cmd_tok) {
            return;
        }
        let args = seg.texts.get(1..).unwrap_or(&[]);
        let arg_tokens = seg.argv.get(1..).unwrap_or(&[]);
        self.note_segment_data_words(seg, scope_path);
        // A tracked `namespace ensemble ... -map` redirect to a hidden
        // command: `cmd_name` isn't itself a hidden
        // registry name, but its resolved dispatch target might be — see
        // `check_ensemble_redirect_hiding`'s doc.
        if self.check_ensemble_redirect_hiding(&cmd_name, args, arg_tokens, scope_path) {
            return;
        }
        let arg_single = seg.single_token_word.get(1..).unwrap_or(&[]);
        // `emit_arity_diagnostics` expects the expand array parallel to
        // the *full* argv (head at index 0), matching `process_command`.
        let arg_expand = seg.expand_word.as_deref().unwrap_or(&[]);
        if *region == NestedCommandRegion::UnbracedScript {
            self.emit_arity_diagnostics(
                &cmd_name, args, arg_tokens, arg_expand, cmd_tok, scope_path,
            );
            return;
        }
        let site = DispatchSite {
            cmd_name: &cmd_name,
            args,
            arg_tokens,
            arg_single,
            arg_expand_in: arg_expand,
            cmd_tok,
            scope_path,
            // A command written inside a `[…]` substitution is written
            // source, with its own words: `$x` here really is a substitution
            // the author typed. (The list-built path never reaches this
            // walker — `process_command` skips the nested-substitution scan
            // entirely when its words are pre-substituted.)
            presubstituted_args: false,
        };
        self.emit_dispatch_site_diagnostics(&site);
        self.emit_substitution_w105(seg, scope_path);
        let expanded = arg_expand.get(1..).unwrap_or(&[]);
        let fragments = seg.word_fragments.get(1..).unwrap_or(&[]);
        self.dispatch_expr_arguments(&cmd_name, args, arg_tokens, expanded, cmd_tok, fragments);
        // A command named as data inside a substitution (`puts [info class
        // methods Widget]`, `set b [info body helper]`) is the same reference
        // the top-level walk records: rename must rewrite it, or the renamed
        // program asks about a command that no longer exists.
        self.record_command_name_invocations(&cmd_name, args, arg_tokens, scope_path);
        // W216 (broken brace-form array access, `${arr}(idx)` / `${arr($i)}`)
        // must reach substitution commands too: `set v [puts ${arr}(name)]`
        // hides the offending word inside a `[…]`, which the main `walk_body`
        // pass treats as an opaque value.  Without this the nested word escapes
        // the check entirely, so the brace-then-paren emitter must run on
        // substitution commands too.
        self.emit_w216_brace_then_paren(seg);
        // A `VarWrite`-role command nested in a `[…]` substitution still
        // writes its variable arguments into the enclosing scope — the
        // idiomatic `if {[regexp {…} $s m]} {…}` / `set n [scan $s "%d" x]` /
        // `while {[gets $chan line] >= 0} {…}` — so bind them for
        // completion/hover/definition and read-before-set, just as the
        // top-level `process_command` path does.
        self.handle_var_binding_command(&cmd_name, args, arg_tokens, scope_path);
        // Record the nested command's variable-/command-substitution-as-command
        // call site too (`puts [$obj method]`, `if {[$obj ok]} …`).  The main
        // walk treats `[…]` as a value, so without this the W307 multi-dispatch
        // suppression under-counts `$obj` dispatches that live inside command
        // substitutions and the W307/W308 emitters never see them.
        self.record_var_or_cmd_command_site(VarOrCmdSite {
            cmd_name: &cmd_name,
            cmd_tok,
            head_expanded: arg_expand.first().copied().unwrap_or(false),
            args,
            arg_tokens,
            arg_expand: arg_expand.get(1..).unwrap_or(&[]),
            scope_path,
        });
        // W125 (orphaned keyword) and IRULE5005 (direct iRules-proc call
        // without `call`) key off whether the head resolves to a user proc, so
        // they must reach substitution commands too: `when HTTP_REQUEST { set x
        // [helper] }` invokes `helper` directly inside a `[…]`, and without this
        // the IRULE5005 emitter never sees it.  Matches the top-level
        // `process_command` ordering (proc-resolution after site recording).
        self.emit_proc_resolution_diagnostics(&cmd_name, args, cmd_tok, scope_path);
        // A namespace-name argument nested in a `[…]` substitution names the
        // same namespace a top-level one would — and this is the *dominant*
        // real shape: `set targets [namespace children ::tomato]` is the very
        // line this was mined from.  The main walk treats `[…]` as an
        // opaque value, so without this the occurrence would be invisible to
        // go-to-definition / hover / find-references exactly where it matters
        // most.
        self.record_namespace_name_references(&cmd_name, args, arg_tokens, scope_path);
        self.record_nested_symbol(&cmd_name, cmd_tok, args, arg_tokens, arg_single, scope_path);
        let hook = self.resolve_analyser_hook(&cmd_name, args);
        self.dispatch_nested_effects(&site, hook, *region, *execution);

        // A definition command (`proc`, a class definer, `oo::define`) or an
        // `apply` lambda nested inside a substitution — the feature-detection
        // idiom `if {![catch {oo::configurable create Greeter {…}}]} {…}`, or
        // the ordinary `set r [apply {{…} {…}} …]` — still defines its
        // procedure/class and walks its body **in the body's own scope**,
        // exactly as the top-level dispatch does.  Without this the definer's
        // member keywords (`property`, `constructor`) and the defined name
        // (`Greeter`) all draw W123 as unknown commands, even though W002
        // already reported the dialect-gated definer once, and a lambda body
        // reached this way is walked by nothing at all.  The generic
        // collector descends none of these
        // bodies — a definer's by `definition_handler_owns_body`, a lambda's
        // because `apply`'s script argument is `ArgRole::LambdaLiteral`, which
        // `descend_command` deliberately does not resolve — so no body is ever
        // also dispatched as a plain script in the *enclosing* scope.  The
        // dispatch mirrors the top-level chain exactly: the stamped `Proc` /
        // `OoDefine` / `Apply` hooks first (the handlers do not name-guard
        // themselves), then the grammar-driven definers only on the
        // hookless path.
        // Each handler returns whether it claimed the command; nothing
        // follows this dispatch, so an unclaimed command simply ends the
        // substitution walk the same way a claimed one does.
        {
            use tcl_registry::hooks::AnalyserHookId as Hook;
            match hook {
                Some(Hook::Proc) => {
                    self.dispatch_nested_proc(&site, *execution);
                }
                Some(Hook::OptProc) => {
                    self.handle_opt_proc_command(args, arg_tokens, arg_single, scope_path);
                }
                Some(Hook::OoDefine) => {
                    self.handle_oo_define_command(
                        &cmd_name, args, arg_tokens, arg_single, scope_path,
                    );
                }
                Some(Hook::OoObjdefine) => {
                    self.handle_oo_objdefine(args, arg_tokens, arg_single, scope_path);
                }
                // `apply {{params} body ?ns?}` — the handler builds the
                // lambda's own `Proc` scope rooted at the lambda's namespace
                // (element 2, or `::`), binds its parameters there, and walks
                // the body in it.  Routing the substitution-position call
                // through the same handler is what keeps the lambda's frame
                // isolated: a variable the body sets is a local of the lambda,
                // not of the enclosing proc, and a bareword call inside it
                // resolves in the lambda's namespace.
                Some(Hook::Apply) => {
                    self.handle_apply_command(args, arg_tokens, scope_path, None);
                }
                None => {
                    self.dispatch_nested_definer(
                        (&cmd_name, cmd_tok),
                        args,
                        arg_tokens,
                        arg_single,
                        scope_path,
                    );
                }
                Some(_) => {}
            }
        }
    }

    fn dispatch_nested_proc(&mut self, site: &DispatchSite<'_>, execution: InterpreterExecution) {
        let enclosing = self.interpreter_execution;
        self.interpreter_execution = execution.within(enclosing);
        self.handle_proc_command_with_completion_owner(
            site.cmd_name,
            site.args,
            site.arg_tokens,
            WordFacts {
                single: site.arg_single,
                expanded: site.arg_expand_in.get(1..).unwrap_or_default(),
            },
            site.scope_path,
            None,
        );
        self.interpreter_execution = enclosing;
    }

    /// Record package declarations and catch bindings inside a substitution.
    /// Guarded package requires contribute to dependency diagnostics, and
    /// `catch` output arguments bind in the enclosing scope.
    fn dispatch_nested_effects(
        &mut self,
        site: &DispatchSite<'_>,
        hook: Option<tcl_registry::hooks::AnalyserHookId>,
        region: NestedCommandRegion,
        execution: InterpreterExecution,
    ) {
        use tcl_registry::hooks::AnalyserHookId as Hook;

        match hook {
            Some(Hook::PackageRequire) => {
                self.handle_package_require(
                    site.cmd_name,
                    site.cmd_tok,
                    site.args,
                    site.arg_tokens,
                );
            }
            Some(Hook::PackageProvide) => {
                self.handle_package_provide(site.cmd_name, site.cmd_tok, site.args);
            }
            Some(Hook::Catch) => {
                if let Some(registry) = self.registry.as_deref() {
                    let args: Vec<&str> = site.args.iter().map(String::as_str).collect();
                    for i in registry.arg_indices_for_role(site.cmd_name, &args, ArgRole::VarWrite)
                    {
                        if let (Some(name), Some(tok)) = (site.args.get(i), site.arg_tokens.get(i))
                        {
                            let name = name.clone();
                            self.define_var(&name, *tok, site.scope_path, false, None);
                        }
                    }
                }
            }
            _ => {}
        }

        // A body can be branch-selected or deferred by its command, and an
        // expression substitution can be skipped by short-circuit evaluation.
        let enclosing = self.interpreter_execution;
        self.interpreter_execution = execution.within(enclosing);
        match region {
            NestedCommandRegion::Substitution => self.dispatch_nested_execution_hooks(site, hook),
            NestedCommandRegion::Expression
            | NestedCommandRegion::ScriptArgument
            | NestedCommandRegion::UnbracedScript => {
                self.conditional_depth += 1;
                self.dispatch_nested_execution_hooks(site, hook);
                self.conditional_depth -= 1;
            }
        }
        self.interpreter_execution = enclosing;
    }

    fn dispatch_nested_execution_hooks(
        &mut self,
        site: &DispatchSite<'_>,
        lexical_hook: Option<tcl_registry::hooks::AnalyserHookId>,
    ) {
        use tcl_registry::hooks::AnalyserHookId as Hook;

        if self.execution() == InterpreterExecution::Skipped {
            return;
        }
        let resolved = self
            .head_identities
            .head_words(site.cmd_name, site.cmd_tok.span.start())
            .resolved;
        let hook = if resolved == site.cmd_name {
            lexical_hook
        } else {
            self.resolve_analyser_hook(resolved, site.args)
        };
        let resolved = resolved.to_owned();
        let expanded = site.arg_expand_in.get(1..).unwrap_or(&[]);
        if let Some(first) = site.arg_tokens.first()
            && let Some(invocation) = self
                .source_call(&resolved, site.args, site.arg_tokens, expanded)
                .resolve()
        {
            self.record_created_command(&invocation, first.span.start(), site.scope_path);
        }
        match hook {
            Some(Hook::Source) => self.handle_source_command(
                site.args,
                site.arg_tokens,
                site.arg_single,
                site.scope_path,
            ),
            Some(Hook::NamespaceImport) => {
                self.handle_namespace_import_command(site.args, site.arg_tokens, site.scope_path);
            }
            Some(Hook::NamespaceExport) => {
                self.handle_namespace_export_command(site.args, site.arg_tokens, site.scope_path);
            }
            Some(Hook::NamespaceForget) => {
                self.handle_namespace_forget_command(site.args, site.arg_tokens, site.scope_path);
            }
            Some(Hook::NamespacePath) => {
                self.handle_namespace_path_command(site.args, site.arg_tokens, site.scope_path);
            }
            Some(Hook::NamespaceUnknown) => self.handle_namespace_unknown_command(site.args),
            Some(Hook::NamespaceEnsemble) => self.handle_namespace_ensemble(
                site.args,
                site.arg_tokens,
                (site.arg_single, site.arg_expand_in.get(1..).unwrap_or(&[])),
                site.scope_path,
            ),
            Some(Hook::InterpEval) if site.args.len() >= 3 => {
                if !self.handle_interp_eval_command(site.args, site.arg_tokens, site.scope_path) {
                    self.dispatch_body_arguments(
                        &resolved,
                        site.args,
                        site.arg_tokens,
                        WordFacts {
                            single: site.arg_single,
                            expanded: site.arg_expand_in.get(1..).unwrap_or(&[]),
                        },
                        site.cmd_tok,
                        site.scope_path,
                    );
                }
            }
            Some(Hook::InterpCreate) => {
                self.record_interp_create(
                    &resolved,
                    site.args,
                    site.arg_tokens,
                    expanded,
                    site.scope_path,
                );
            }
            Some(hook @ (Hook::Rename | Hook::InterpAlias)) => {
                self.dispatch_nested_rebinding(site, hook);
            }
            Some(Hook::InterpDelete) => {
                self.record_interp_delete(
                    &resolved,
                    site.args,
                    site.arg_tokens,
                    expanded,
                    site.scope_path,
                );
            }
            Some(Hook::InterpQuery) => {
                self.record_interp_query(site.args, site.arg_tokens, site.scope_path);
            }
            _ => {}
        }
    }

    /// A `rename` or `interp alias` written in a substitution changes the
    /// command table as one written as a statement does. One that may not run
    /// establishes its new name and retires nothing.
    fn dispatch_nested_rebinding(
        &mut self,
        site: &DispatchSite<'_>,
        hook: tcl_registry::hooks::AnalyserHookId,
    ) {
        let may_not_run = self.execution() == InterpreterExecution::Possible;
        self.control_flow_body_depth += u32::from(may_not_run);
        let offset = site.cmd_tok.span.start();
        if hook == tcl_registry::hooks::AnalyserHookId::Rename {
            self.result.has_dynamic_providers |= self.handle_rename(
                site.args,
                site.arg_tokens,
                site.arg_single,
                site.scope_path,
                offset,
            );
        } else {
            let words = WordFacts {
                single: site.arg_single,
                expanded: site.arg_expand_in.get(1..).unwrap_or(&[]),
            };
            self.handle_interp_alias_with_literal_arguments(
                site.args,
                site.scope_path,
                offset,
                words.are_literal(site.arg_tokens),
            );
        }
        self.control_flow_body_depth -= u32::from(may_not_run);
    }

    /// The `[…]` substitution fragment tokens of a (possibly compound)
    /// `Cmd`-headed word, with absolute spans.  Re-lexing the word slice
    /// recovers the per-fragment boundaries the argv merge erased, so
    /// `[foo]bar` yields its `[foo]` fragment (not the whole word) and
    /// `[foo]bar[baz]` yields both `[foo]` and `[baz]`.  On a lex error or
    /// a degenerate empty/out-of-bounds span, falls back to the token as
    /// given so the caller still descends *something*.
    fn cmd_fragments(&self, arg_tok: Token, config: LexerConfig) -> Vec<Token> {
        let start = arg_tok.span.start() as usize;
        let end = arg_tok.span.end() as usize;
        if start >= end {
            return vec![arg_tok];
        }
        let Some(word_src) = Analyser::source_slice(&self.source, start, end) else {
            return vec![arg_tok];
        };
        let base = arg_tok.span.start();
        let frags: Vec<Token> = Lexer::with_source_map(SourceMap::new(word_src), config)
            .tokenise_all()
            .map_or_default(|toks| {
                toks.into_iter()
                    .filter(|t| t.kind == TokenType::Cmd)
                    .map(|t| Token {
                        kind: t.kind,
                        span: Span::new(t.span.start() + base, t.span.end() + base),
                        content_offset: t.content_offset,
                        in_quote: t.in_quote,
                    })
                    .collect()
            });
        if frags.is_empty() {
            vec![arg_tok]
        } else {
            frags
        }
    }

    /// Record the symbol that a command in a substitution names, such as
    /// `if {[testConstraint net]} {…}`. An iRules event is only one at the top
    /// level.
    fn record_nested_symbol(
        &mut self,
        cmd_name: &str,
        cmd_tok: Token,
        args: &[String],
        arg_tokens: &[Token],
        arg_single: &[bool],
        scope_path: &[usize],
    ) {
        if self.profile.is_irules() {
            return;
        }
        let resolved = self
            .head_identities
            .head_words(cmd_name, cmd_tok.span.start())
            .resolved
            .to_owned();
        self.handle_defines_symbol(&resolved, args, arg_tokens, arg_single, scope_path);
    }

    /// Record what the braced word `token` calls and reads when the command
    /// evaluates it as an expression in the scope at `scope_path`.
    pub(super) fn record_nested_expression(&mut self, token: Token, scope_path: &[usize]) {
        self.record_invocations_from_expr_token(token, scope_path, &NestedSyntax::default());
        self.record_expression_reads(token, scope_path);
    }

    /// Inner: a braced ``Str`` *expression* argument (`if {[acl_ok]} …`).
    /// Record the command substitutions inside the expression — the
    /// expression's own operands are not commands (see
    /// [`collect_expr_substitutions`]).  Skips the over-recording the
    /// generic word scanner would do on a braced *data* word.
    fn record_invocations_from_expr_token(
        &mut self,
        expr_tok: Token,
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) {
        let config = self.lexer_config();
        let mut collected = NestedHeads::new(syntax, &self.head_identities);
        {
            let sm = Analyser::source_map(
                &self.source,
                &self.cached_line_index,
                self.cached_line_index_source_len,
            );
            collect_expr_substitutions(
                &sm,
                self.registry.as_deref(),
                expr_tok,
                config,
                &mut collected,
            );
        }
        let NestedHeads {
            heads,
            expr_tokens,
            caught,
            ..
        } = collected;
        self.caught_script_spans.extend(caught);
        self.push_collected_heads(heads, scope_path, syntax);
        // This expr's own math functions, plus any nested inside a `[expr {…}]`
        // substitution the collection surfaced (`if {[expr {Pi()}]}`).
        self.record_expr_function_invocations(expr_tok, scope_path);
        for (nested, frame) in expr_tokens {
            let path = self.nested_scope_path(frame.as_ref(), scope_path, syntax);
            self.record_expr_function_invocations(nested, &path);
        }
    }

    /// Every math-function application inside the expression `expr_tok`, as
    /// `(name, name_span, arg_count)` with the function-name span mapped to
    /// absolute source coordinates.  The single extraction the invocation
    /// recorder and the dialect-availability diagnostic both read.
    ///
    /// The expression body starts past the opening delimiter; the AST's
    /// offsets are relative to the *trimmed* text, so each is translated back
    /// through the leading-whitespace trim to a source span.
    pub(in crate::analyser) fn expr_function_calls(
        &self,
        expr_tok: Token,
    ) -> Vec<(String, Span, usize)> {
        let content_start = expr_tok.span.start() + u32::from(expr_tok.content_offset);
        let (start, end) = (content_start as usize, expr_tok.span.end() as usize);
        let Some(expr_text) = Analyser::source_slice(&self.source, start, end) else {
            return Vec::new();
        };
        let trimmed = expr_text.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let trim_base = u32::try_from(expr_text.len() - expr_text.trim_start().len()).unwrap_or(0);
        let parsed = crate::parse_expr_for_profile(trimmed, Some(self.profile));
        parsed
            .function_calls()
            .into_iter()
            .map(|(name, rel_start, argc)| {
                let name_start = content_start + trim_base + rel_start;
                let span = Span::new(
                    name_start,
                    name_start + u32::try_from(name.len()).unwrap_or(0),
                );
                (name.to_owned(), span, argc)
            })
            .collect()
    }

    /// Record each math-function application (`sin($x)`, `max($a, $b)`) as an
    /// invocation of the command it dispatches to, `::tcl::mathfunc::<name>`.
    /// A user who defines `proc ::tcl::mathfunc::myfunc { … }` — or, per TIP
    /// 232, a namespace-local `proc ::ns::tcl::mathfunc::myfunc` that shadows
    /// it inside `::ns` — then gets go-to-definition, references, rename, and
    /// arity checking on `myfunc(...)` calls, and the function is no longer
    /// reported unused.
    ///
    /// The written head is the bare function word (`sin`); the resolved name
    /// is the *local-first* candidate `{ns}::tcl::mathfunc::sin` for the
    /// call's own namespace, computed the same way an ordinary bareword
    /// command's walk-time guess is ([`Self::resolve_command_qualified_name`])
    /// so a rename rewrites only the tail token in the expression.
    /// [`Self::finalise_invocation_resolutions`] settles it against the real
    /// two-candidate rule (the caller's `tcl::mathfunc`, else the global
    /// one) — never the generic one-hop `{ns}::{name}` suffix-strip it uses
    /// for an ordinary call, which would misparse the fixed `tcl::mathfunc`
    /// dispatch segment as if it were the calling namespace and could
    /// mis-resolve to an unrelated global command sharing the bare tail name.
    fn record_expr_function_invocations(&mut self, expr_tok: Token, scope_path: &[usize]) {
        for (name, span, argc) in self.expr_function_calls(expr_tok) {
            let resolved =
                self.resolve_command_qualified_name(&format!("tcl::mathfunc::{name}"), scope_path);
            self.push_mathfunc_command_reference(name, span, resolved, Some(argc));
        }
    }

    /// Resolve each collected `(name, span, argc)` head to a qualified name and
    /// push it as a `command_invocations` entry.  `argc` carries the nested call's
    /// statically-known argument count (`None` when `{*}`-expanded), so a wrong-arg
    /// call to a cross-file proc *inside a substitution* (`set x [helper a b c]`)
    /// still draws the cross-file arity error.
    fn push_collected_heads(
        &mut self,
        heads: Vec<(CollectedHead, Option<Rc<NestedFrame>>)>,
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) {
        for (head, frame) in heads {
            let (name, range, argc, callback_arity, subcommand_word, command_end) = head;
            let path = self.nested_scope_path(frame.as_ref(), scope_path, syntax);
            let resolved = self.resolve_command_qualified_name(&name, &path);
            self.result.command_invocations.push(
                crate::signature_scan::types::SignatureCommandInvocation {
                    name,
                    range,
                    resolved_qualified_name: Some(resolved),
                    resolved_user_definition: false,
                    resolution_candidates: Vec::new(),
                    argc,
                    callback_arity,
                    callback_baked_args: 0,
                    indirect: false,
                    rename_safe: true,
                    existence_probe: false,
                    is_mathfunc_call: false,
                    ensemble_dispatch: None,
                    subcommand_word,
                    command_end,
                },
            );
        }
    }

    /// The scope of a command that a substitution of a statement in
    /// `scope_path` runs in `frame`, opened as the plain statement opens it.
    fn nested_scope_path(
        &mut self,
        frame: Option<&Rc<NestedFrame>>,
        scope_path: &[usize],
        syntax: &NestedSyntax,
    ) -> Vec<usize> {
        let Some(frame) = frame else {
            return scope_path.to_vec();
        };
        if let Some(path) = syntax.frame_scopes.borrow().get(&frame.script) {
            return path.clone();
        }
        let outer = self.nested_scope_path(frame.parent.as_ref(), scope_path, syntax);
        let body = Some(frame.script);
        let opened = match &frame.kind {
            NestedFrameKind::Namespace {
                target,
                token,
                single,
            } => self.open_namespace_scope(target, Some(*token), *single, body, &outer),
            NestedFrameKind::Uplevel(level) => {
                let mut scope =
                    super::types::Scope::new(super::types::ScopeKind::Uplevel, level.clone());
                scope.body_span = body;
                self.open_child_scope(scope, &outer)
            }
        };
        let path = opened.unwrap_or(outer);
        syntax
            .frame_scopes
            .borrow_mut()
            .insert(frame.script, path.clone());
        path
    }

    /// Inner: ``Esc`` (bareword / quoted) and ``Str`` (braced)
    /// tokens.  For ``Str``, strip the surrounding ``{…}`` via
    /// ``content_offset`` first — otherwise the scanner sees the
    /// outer ``{`` and skips the entire braced region opaquely,
    /// missing every nested ``[cmd]`` inside braced expr args.
    ///
    /// A head recorded since `first` is left alone: the substitutions of the
    /// word have been descended, and only one in an array index is still new.
    fn record_invocations_from_word_token(
        &mut self,
        arg_tok: Token,
        arg_src: &str,
        arg_start: u32,
        scope_path: &[usize],
        first: usize,
    ) {
        let descended: Vec<u32> = self.result.command_invocations[first..]
            .iter()
            .map(|invocation| invocation.range.start())
            .collect();
        let (inner_src, inner_base) = if matches!(arg_tok.kind, TokenType::Str) {
            let inner_off = arg_tok.content_offset as usize;
            if inner_off <= arg_src.len() {
                let trimmed = arg_src[inner_off..]
                    .strip_suffix('}')
                    .unwrap_or(&arg_src[inner_off..]);
                let inner_off_u32 = u32::try_from(inner_off)
                    .expect("content_offset fits in u32 for in-memory source");
                (trimmed, arg_start + inner_off_u32)
            } else {
                (arg_src, arg_start)
            }
        } else {
            (arg_src, arg_start)
        };
        for (name, off) in scan_nested_command_heads(inner_src) {
            let abs_start = inner_base + off;
            if descended.contains(&abs_start) {
                continue;
            }
            let abs_end = abs_start
                + u32::try_from(name.len()).expect("token length fits in u32 for in-memory source");
            let resolved = self.resolve_command_qualified_name(&name, scope_path);
            self.result.command_invocations.push(
                crate::signature_scan::types::SignatureCommandInvocation {
                    name,
                    range: tcl_lexer::Span::new(abs_start, abs_end),
                    resolved_qualified_name: Some(resolved),
                    resolved_user_definition: false,
                    resolution_candidates: Vec::new(),
                    // Nested `[cmd ...]` head, no recorded argument list — arity skip.
                    argc: None,
                    callback_arity: None,
                    callback_baked_args: 0,
                    indirect: false,
                    rename_safe: true,
                    existence_probe: false,
                    is_mathfunc_call: false,
                    ensemble_dispatch: None,
                    subcommand_word: None,
                    command_end: None,
                },
            );
        }
    }

    /// Record this command as a variable-as-command (``$obj
    /// method ...``) or command-substitution-as-command
    /// (``[expr ...] args``) call site so the post-walk W307 /
    /// W308 emitters can resolve them.
    ///
    /// # Dispatch-site shapes
    ///
    /// Four command-head shapes name an object to dispatch on, and every
    /// one of them is recognised **structurally or from the registry** —
    /// never by spelling a command name here:
    ///
    /// | Written head | Token kind | Recorded as |
    /// |---|---|---|
    /// | `$obj method` | [`TokenType::Var`] | [`DispatchReceiver::Variable`] |
    /// | `[Dog new] method` | [`TokenType::Cmd`] | a [`CmdCommandSite`] |
    /// | `objcmd method` (from `CLASS create objcmd`) | [`TokenType::Esc`] | [`DispatchReceiver::InstanceCommand`] |
    /// | `my method` | [`TokenType::Esc`] | [`DispatchReceiver::SelfDispatch`] |
    ///
    /// The last two share the bareword arm and are told apart by
    /// [`Self::record_bareword_dispatch_site`]: a registry-declared
    /// self-dispatch keyword first, the `CLASS create NAME` binding
    /// otherwise.
    ///
    /// # Span conventions
    ///
    /// Both spans a site carries are the *whole written word*, so a
    /// diagnostic anchored on either underlines exactly what the user
    /// typed. That takes deliberate work in both directions, because a
    /// token's raw span is neither:
    ///
    /// * `method_span` **trims the opening delimiter** — `content_offset`
    ///   bytes of `{` / `"` / `[` — so `{badmethod}` anchors on
    ///   `badmethod`.
    /// * `cmd_span` **adds the closing delimiter back**, via
    ///   [`tcl_lexer::word_span`], because a `Cmd` / `Str` token's span
    ///   stops at the end of its content: the raw span of `[Dog new]` is
    ///   `[Dog new`.
    ///
    /// [`CmdCommandSite`]: super::state::CmdCommandSite
    /// [`DispatchReceiver`]: super::state::DispatchReceiver
    fn record_var_or_cmd_command_site(&mut self, site: VarOrCmdSite<'_>) {
        let VarOrCmdSite {
            cmd_name,
            cmd_tok,
            head_expanded,
            args,
            arg_tokens,
            arg_expand,
            scope_path,
        } = site;
        let in_method = self.scope_path_in_method_body(scope_path);
        // Content span of the method word (delimiters trimmed) — the tight
        // W308 anchor and "did you mean" fix target.
        let method_span = arg_tokens.first().map(|t| {
            tcl_lexer::Span::new(t.span.start() + u32::from(t.content_offset), t.span.end())
        });
        match cmd_tok.kind {
            TokenType::Var => {
                let sm = Analyser::source_map(
                    &self.source,
                    &self.cached_line_index,
                    self.cached_line_index_source_len,
                );
                // A composite head whose first token is a *braced* variable
                // (`${ns}::define::[…]`) merges into one Var word token, so the
                // raw text spans the whole word.  The dispatched variable is
                // only the braced name (`${ns}` → `ns`); the closer ends it and
                // the rest is a literal / substituted suffix.  Where that
                // closer sits is the release's `Tcl_ParseVarName` rule, so
                // [`Analyser::split_braced_head`] asks the shared owner rather
                // than truncating at the first `}` (a simple `$obj` or
                // namespaced `$ns::v` head has no closer at all and is
                // unchanged).
                let raw = sm.token_text(cmd_tok);
                let var_name = self.split_braced_head(raw).0.to_string();
                let method_name = dispatched_method_word(args, arg_expand);
                // A simple-`$cmd` head may be a statically-known
                // dispatch.  Record the *site* for settlement in the
                // CFG/SSA phase, where the flow-sensitive value model can
                // prove (or soundly refuse to prove) the finite set of
                // command names reaching this exact program point —
                // never the walk's lexical constant map, whose
                // last-write-wins view collapses `if`/loop joins.  A
                // braced composite head (`${ns}::tail …`) is the W307
                // ensemble shape, not a whole-command variable, so it is
                // skipped.
                if var_name == raw {
                    let ns = self.command_resolution_namespace(scope_path);
                    self.pending_const_dispatches
                        .push(super::state::ConstDispatchSite {
                            var_name: var_name.clone(),
                            span: cmd_tok.span,
                            ns,
                            head_expanded,
                        });
                }
                self.var_command_sites.push(super::state::VarCommandSite {
                    var_name,
                    method_name,
                    method_span,
                    // Whole written word, so a braced `${obj}` head anchors
                    // on `${obj}` rather than `${obj` — see this function's
                    // "Span conventions".
                    cmd_span: tcl_lexer::word_span(&sm, cmd_tok),
                    in_method,
                    argc: args.len(),
                    has_expand: arg_expand.iter().any(|&e| e),
                    receiver: super::state::DispatchReceiver::Variable,
                    arg_words: dispatch_arg_words(args, arg_tokens),
                });
            }
            TokenType::Cmd => {
                let sm = Analyser::source_map(
                    &self.source,
                    &self.cached_line_index,
                    self.cached_line_index_source_len,
                );
                let cmd_text = sm.token_text(cmd_tok).to_string();
                let method_name = dispatched_method_word(args, arg_expand);
                self.cmd_command_sites.push(super::state::CmdCommandSite {
                    cmd_text,
                    method_name,
                    method_span,
                    cmd_span: tcl_lexer::word_span(&sm, cmd_tok),
                    in_method,
                    argc: args.len(),
                    has_expand: arg_expand.iter().any(|&e| e),
                    head_expanded,
                });
            }
            TokenType::Esc => self.record_bareword_dispatch_site(BarewordDispatch {
                cmd_name,
                cmd_tok,
                args,
                method_span,
                in_method,
                arg_expand,
                arg_tokens,
            }),
            _ => {}
        }
    }

    /// The [`TokenType::Esc`] arm of [`Self::record_var_or_cmd_command_site`]:
    /// a **bareword** command head that names an object to dispatch on.
    ///
    /// Two shapes reach here, and neither is recognised by spelling a
    /// command name — that is the whole point of the split:
    ///
    /// 1. A **registry-declared self-dispatch keyword**
    ///    (`CommandRegistry::method_dispatch_keyword` answering
    ///    [`MethodDispatchKind::SelfDispatch`] — `my` today).
    ///    The receiver is whatever object's method body encloses the call,
    ///    so no name resolution happens at all and the site is recorded
    ///    unconditionally; the enclosing class is settled at diagnosis time
    ///    by `Analyser::enclosing_class_at_offset`.  A dialect
    ///    that gains another such keyword — or loses `my` — propagates
    ///    through the registry, never through an edit here.
    /// 2. A **named instance command** bound by `CLASS create NAME`,
    ///    gated below.
    ///
    /// `next` / `nextto` deliberately do **not** reach case 1: the registry
    /// classifies them [`MethodDispatchKind::NextChain`], and they re-invoke
    /// the *currently executing* method rather than naming one, so no word
    /// of theirs is a method name to validate.  Nor does `self`, which is
    /// [`MethodDispatchKind::Introspection`] — its argument is a closed
    /// subcommand set.  `[self] method` is a different shape entirely (a
    /// `Cmd` head; see `Analyser::w308_for_self_receiver`).
    ///
    /// # Case 2's gate
    ///
    /// The real gate — `created_instance_commands` *and* an
    /// `instance_classes` entry, exactly like the LSP's
    /// `receiver_instance_class`: `created_instance_commands` alone also
    /// covers coroutine / `interp create` / registry naming-factory names,
    /// none of which bind a class — cannot be evaluated straight off
    /// `self.result` while a shell/body pass is deferring:
    /// `record_instance_creation`'s Pattern B defers a `CLASS create NAME`
    /// creation into `pending_instances` rather than resolving it
    /// immediately, so neither map is populated yet for a name created
    /// earlier in this same pass (they fill in later, post-graft, in
    /// `Analyser::replay_deferred_instances`).
    ///
    /// `cmd_name` is the caller's already-extracted head text
    /// (`argv_texts[0]`) — reused rather than re-deriving it via
    /// `SourceMap::token_text`, which costs a real slice on every plain
    /// command call otherwise (nearly every Tcl command head is `Esc`-kind)
    /// and, unlike `argv_texts`, is not guaranteed to line up with a
    /// hand-built `self.source` in unit tests that construct tokens
    /// directly.
    ///
    /// [`MethodDispatchKind::SelfDispatch`]: tcl_registry::MethodDispatchKind::SelfDispatch
    /// [`MethodDispatchKind::NextChain`]: tcl_registry::MethodDispatchKind::NextChain
    /// [`MethodDispatchKind::Introspection`]: tcl_registry::MethodDispatchKind::Introspection
    fn record_bareword_dispatch_site(&mut self, d: BarewordDispatch<'_>) {
        let BarewordDispatch {
            cmd_name,
            cmd_tok,
            args,
            method_span,
            in_method,
            arg_expand,
            arg_tokens,
        } = d;
        let site = |receiver| super::state::VarCommandSite {
            var_name: cmd_name.to_string(),
            method_name: dispatched_method_word(args, arg_expand),
            method_span,
            // A bareword head has no closing delimiter, so its token span
            // already is the whole word.
            cmd_span: cmd_tok.span,
            in_method,
            argc: args.len(),
            has_expand: arg_expand.iter().any(|&e| e),
            receiver,
            arg_words: dispatch_arg_words(args, arg_tokens),
        };
        if self.head_is_self_dispatch_keyword(cmd_name) {
            // Recorded whether or not a class encloses this offset: the walk
            // does not yet know (an isolated per-item body has no classes at
            // all), and abstaining is the diagnosis-time job of
            // `enclosing_class_at_offset` returning `None`.
            self.var_command_sites
                .push(site(super::state::DispatchReceiver::SelfDispatch));
            return;
        }
        // A literal head with a method word may name a class object
        // (`Cls method`). The class may be created after this call, so the
        // head is only settled post-walk, against the resolved command table;
        // a registry command is never a user class.
        if !args.is_empty()
            && !crate::naming::is_dynamic_word(cmd_name)
            && self
                .registry
                .as_deref()
                .is_none_or(|registry| registry.get(cmd_name).is_none())
        {
            self.class_command_sites
                .push(site(super::state::DispatchReceiver::ClassCommand));
        }
        self.record_bareword_instance_dispatch_site(cmd_name, site);
    }

    /// Whether `head`, written bare in command position, is a
    /// registry-declared `TclOO` self-dispatch keyword whose next word
    /// therefore names a method on the enclosing object.
    ///
    /// Registry-first and dialect-aware: `method_dispatch_keyword` answers
    /// at the active profile's point, so a `tcl8.4` /
    /// `tcl8.5` document — with no `TclOO` at all — answers `false` for
    /// every spelling, and it resolves the `::`-qualified form itself.
    ///
    /// Purely a *shape* question, deliberately: whether this document goes
    /// on to rename, alias, delete or shadow the keyword is order-dependent
    /// and cannot be settled mid-walk, so it is asked once, post-walk, by
    /// `Analyser::self_dispatch_keyword_disturbed`.
    pub(super) fn head_is_self_dispatch_keyword(&self, head: &str) -> bool {
        self.registry.as_deref().is_some_and(|registry| {
            registry.method_dispatch_keyword(head)
                == Some(tcl_registry::MethodDispatchKind::SelfDispatch)
        })
    }

    /// Case 2 of [`Self::record_bareword_dispatch_site`]: a bareword head
    /// bound to an instance by `CLASS create NAME` — the
    /// named-object dispatch form.  Split out to keep the caller within the
    /// line budget.
    ///
    /// The real gate — `created_instance_commands` *and* an
    /// `instance_classes` entry, exactly like the LSP's
    /// `receiver_instance_class`: `created_instance_commands` alone also
    /// covers coroutine / `interp create` / registry naming-factory names,
    /// none of which bind a class — cannot be evaluated straight off
    /// `self.result` while a shell/body pass is deferring:
    /// `record_instance_creation`'s Pattern B defers a `CLASS create NAME`
    /// creation into `pending_instances` rather than resolving it
    /// immediately, so neither map is populated yet for a name created
    /// earlier in this same pass (they fill in later, post-graft, in
    /// `Analyser::replay_deferred_instances`).
    ///
    /// `cmd_name` is the caller's already-extracted head text
    /// (`argv_texts[0]`) — reused rather than re-deriving it via
    /// `SourceMap::token_text`, which costs a real slice on every plain
    /// command call otherwise (nearly every Tcl command head is `Esc`-kind)
    /// and, unlike `argv_texts`, is not guaranteed to line up with a
    /// hand-built `self.source` in unit tests that construct tokens
    /// directly.  `site` builds the site record for a given receiver kind,
    /// shared with the self-dispatch case so the two cannot drift.
    fn record_bareword_instance_dispatch_site(
        &mut self,
        cmd_name: &str,
        site: impl Fn(super::state::DispatchReceiver) -> super::state::VarCommandSite,
    ) {
        let site = || site(super::state::DispatchReceiver::InstanceCommand);
        let is_candidate = self.pending_instances.as_ref().is_some_and(|creations| {
            creations.iter().any(|creation| {
                let args = &creation.args;
                let Some(method) = args.first() else {
                    return false;
                };
                self.registry
                    .as_deref()
                    .and_then(|registry| registry.uniform_manufacturer_names_instance_at(method))
                    .and_then(|name_at| args.get(name_at))
                    .is_some_and(|name| name == cmd_name)
            })
        });
        if let Some(pending) = self.pending_bareword_dispatch_sites.as_mut() {
            // Cheap necessary (not sufficient) pre-filter, bounding the
            // candidate list to names some registry manufacturer layout
            // already mentions. `Self::finalise_bareword_dispatch_sites`
            // applies the real, sufficient gate once `instance_classes` is
            // complete, post-replay.
            if is_candidate {
                pending.push(site());
            }
        } else if self.result.created_instance_commands.contains(cmd_name)
            && self.result.instance_classes.contains_key(cmd_name)
        {
            self.var_command_sites.push(site());
        }
    }

    /// Detect `TclOO` instance creation and record the resulting
    /// variable / instance-command → class mapping in
    /// [`AnalysisResult::instance_classes`].  Three patterns:
    ///
    /// * `set VAR [CLASS new ?args?]`
    /// * `set VAR [CLASS create NAME ?args?]`
    /// * `CLASS create VAR ?args?`
    ///
    /// `CLASS` must resolve to a user-defined class in
    /// `result.all_classes` (so `oo::class create Dog` — which
    /// defines a *class*, not an instance — is naturally
    /// excluded because `oo::class` isn't a user class).
    /// Best-effort and not flow-sensitive: the last assignment
    /// to a given name wins.
    ///
    /// `site_offset` is the creation site's own source offset (the command
    /// head token).  The whole-file walk resolves against `all_classes` *as
    /// populated so far*, which is exactly "classes whose defining command
    /// precedes this site" — the per-item path captures the site (both in
    /// the shell pass and in isolated bodies) and replays it after the
    /// graft under an explicit `definition offset < site_offset` gate, so
    /// both paths see the identical class universe
    /// ([`Analyser::replay_deferred_instances`]).
    pub(crate) fn record_instance_creation(
        &mut self,
        cmd_name: &str,
        args: &[String],
        creation_ns: &str,
        site_offset: u32,
    ) {
        // Registry `defines_command_at` — a spec-declared argument whose
        // literal value becomes a callable command name (`coroutine NAME cmd
        // …`, `interp create NAME`).  Registry data only, so it is recorded
        // eagerly (like the factory binding below) and works inside an
        // isolated proc body too.
        self.record_registry_defined_command(cmd_name, args, creation_ns, site_offset);
        // Registry object-factories (`struct::graph g` naming form, `set g
        // [struct::graph …]` return form) resolve from the registry alone — no
        // `all_classes` — so bind them IMMEDIATELY, even inside an isolated proc
        // body.  Deferring these (as the per-item firewall does for user-class
        // instances) would leave `instance_classes` empty during that body's own
        // `$g walk … -command cb` recording, dropping the callback edge /
        // reference for an in-proc instance-method callback and diverging the
        // incremental path from the whole-file walk.
        let bound_registry_factory =
            self.record_registry_factory_instance(cmd_name, args, creation_ns, site_offset);
        self.record_object_copy(cmd_name, args, creation_ns, site_offset);

        // Per-item isolated proc body: a *user*-class instance can't be resolved
        // here (`all_classes` is empty), so capture the raw `(command, args)` for
        // the two instance-creation shapes and let the graft replay them against
        // the shell's full `all_classes` instead (see `pending_instances`).
        if self.pending_instances.is_some() {
            // Shape A binds a variable to its value word's construction
            // (`set VAR [CLASS new]`), the registry's handle-binding layout.
            let shape_a = self
                .construction_value_binding(cmd_name, args)
                .is_some_and(|(_, value, _)| value.trim_start().starts_with('['));
            let shape_b = args.first().is_some_and(|method| {
                self.registry.as_deref().is_some_and(|registry| {
                    registry
                        .uniform_manufacturer_names_instance_at(method)
                        .is_some_and(|name_at| args.get(name_at).is_some())
                })
            });
            // A registry factory already bound above needs no user-class replay.
            let execution = self.execution();
            if (shape_a || shape_b)
                && !bound_registry_factory
                && let Some(pending) = self.pending_instances.as_mut()
            {
                pending.push(PendingInstanceCreation {
                    command: cmd_name.to_owned(),
                    args: args.to_vec(),
                    namespace: creation_ns.to_owned(),
                    offset: site_offset,
                    execution,
                });
            }
            return;
        }
        if bound_registry_factory {
            return;
        }
        // Pattern A: `set VAR [CLASS new|create ...]` — a variable bound to
        // its value word's construction of a *user* class, the registry's
        // handle-binding layout (the registry-factory subset is handled by
        // `record_registry_factory_instance` above).
        if let Some((var, value, _)) = self.construction_value_binding(cmd_name, args) {
            // `set o [Cls create NAME]` binds the object command `NAME` as
            // well as the variable, so `NAME method` dispatches too — from
            // any command in the substitution, not only its value-giving one.
            for words in self.substitution_command_words(value) {
                if let Some((class_word, inner_args)) = words.split_first() {
                    self.bind_named_instance(class_word, inner_args, creation_ns, site_offset);
                }
            }
            if let Some(class_q) = self.class_from_constructor_subst_at(value, Some(site_offset)) {
                if !self.structure_only {
                    self.positioned_variable_constructors
                        .insert(site_offset, (var.to_owned(), class_q.clone()));
                }
                self.result.instance_classes.insert(var.to_owned(), class_q);
                return;
            }
        }
        // Pattern B: a registry-declared named manufacturer. The descriptor,
        // not the method spelling, selects the word that becomes the new
        // instance command.
        if let Some(method_word) = args.first()
            && !self.bind_named_instance(cmd_name, args, creation_ns, site_offset)
            && let Some(name) = self.registry.as_deref().and_then(|registry| {
                registry
                    .is_manufacturer_method(method_word)
                    .then(|| registry.uniform_manufacturer_names_instance_at(method_word))
                    .flatten()
                    .and_then(|name_at| args.get(name_at))
            })
            && is_plain_created_name(name)
            && self.command_head_could_be_external_class(cmd_name)
        {
            // Unknown (external-package) class: a registry manufacturer
            // with a uniform named-instance layout
            // still binds a new command, so register the name to suppress
            // the spurious W123 / W307 on later `NAME method` dispatch.
            // The class identity is unknown, so no
            // `instance_classes` entry (that would enable W308 method
            // validation we can't perform).
            let name = name.to_owned();
            self.record_created_instance(&name, creation_ns, site_offset);
        }
    }

    /// Bind an object handle created by a *registry* object-factory — one
    /// resolvable from the registry alone (no `all_classes`), so it is recorded
    /// eagerly even inside an isolated proc body. User-class instances defer
    /// to the graft.
    ///
    /// * naming factory  `struct::graph g`         → `g` (via `creates_instance_at`)
    /// * subcommand factory `tk attribtable a`    → `a` in the caller's namespace
    /// * factory return  `set g [struct::graph …]` → `g`
    ///
    /// Returns whether a binding was recorded.
    fn record_registry_factory_instance(
        &mut self,
        cmd_name: &str,
        args: &[String],
        creation_ns: &str,
        site_offset: u32,
    ) -> bool {
        // Naming factory: a command whose spec declares `creates_instance_at`
        // binds the object command it names positionally (`report::report
        // reportName …`, `struct::graph g`) — the naming shape is registry data,
        // no hardcoded `create` / `new` idiom.
        if let Some(registry) = self.registry.as_deref()
            && let Some(spec) = registry.get(cmd_name)
        {
            if let Some(name) = spec.creates_instance_at.and_then(|at| args.get(usize::from(at)))
                && is_plain_created_name(name)
                // A `?name?` slot can instead hold a deserialise *operator*
                // (`struct::graph = $serial` / `:= ` / `as ` / `deserialize `).
                && !matches!(name.as_str(), "=" | ":=" | "as" | "deserialize")
            {
                let class = spec.object_class.map_or(cmd_name, |class| class.class_name);
                self.bind_registry_instance_class(name.clone(), class.to_owned());
                self.record_created_instance(name, creation_ns, site_offset);
                return true;
            }
            if let Some((word, arguments)) = args.split_first()
                && let Some((class, at)) = registry.subcommand_instance_factory(
                    spec,
                    word,
                    arguments.len(),
                    Some(self.analysis_context().context().authoring_query()),
                )
                && let Some(name) = arguments.get(at).filter(|name| is_plain_created_name(name))
            {
                self.subcommand_instance_creations
                    .push(super::state::SubcommandInstanceCreation {
                        factory: cmd_name.to_owned(),
                        namespace: creation_ns.to_owned(),
                        binding: InstanceCommandBinding {
                            qualified_name: crate::naming::qualify(creation_ns, name),
                            class_q: class.class_name.to_owned(),
                            creation_offset: site_offset,
                            definite: self.execution() == InterpreterExecution::Definite,
                        },
                    });
                return true;
            }
        }
        // Factory-return: `set g [struct::graph …]` — the registry-factory subset
        // of `class_from_constructor_subst`.  A user-class `[Class new]` returns
        // `None` here and is left to Pattern A / the graft (it needs `all_classes`).
        if let Some((var, value, _)) = self.construction_value_binding(cmd_name, args)
            && let Some(class) = self.registry_factory_class_from_subst(value)
        {
            self.bind_registry_instance_class(var.to_owned(), class);
            return true;
        }
        false
    }

    /// Settle subcommand factories after walking the file. A call in a proc
    /// can observe a factory shadow declared later at load time.
    pub(super) fn finalise_subcommand_instance_creations(&mut self) {
        let mut paths = std::mem::take(&mut self.namespace_path_writes);
        for writes in paths.values_mut() {
            writes.sort_by_key(|write| write.at);
            for write in writes {
                write.definition_body = self.result.innermost_definition_body_span(write.at);
            }
        }
        self.result.namespace_path_history = super::types::NamespacePathHistory(paths);
        for creation in std::mem::take(&mut self.subcommand_instance_creations) {
            let binding = creation.binding;
            let factory = creation.factory.as_str();
            let at = binding.creation_offset;
            let head = self.head_identities.head_words(factory, at);
            let registry_factory = self.registry.as_deref().is_some_and(|registry| {
                registry
                    .get(factory)
                    .zip(registry.get(head.resolved))
                    .is_some_and(|(expected, actual)| std::ptr::eq(expected, actual))
            });
            if registry_factory
                && !self.has_live_user_proc_at(factory, &creation.namespace, at)
                && self.factory_path_is_unshadowed(factory, &creation.namespace, at)
            {
                self.bind_registry_instance_class(
                    binding.qualified_name.clone(),
                    binding.class_q.clone(),
                );
                self.result
                    .created_instance_commands
                    .insert(binding.qualified_name.clone());
                self.record_qualified_instance_command(binding);
            }
        }
    }

    fn factory_path_is_unshadowed(&self, factory: &str, namespace: &str, at: u32) -> bool {
        let body = self.result.innermost_definition_body_span(at);
        let resolves_to_factory = |entries: &[String]| {
            crate::naming::command_resolution_candidates(namespace, entries, factory)
                .iter()
                .find_map(|name| self.factory_candidate_matches(name, factory, at, body))
                .unwrap_or(true)
        };
        if factory.starts_with("::") {
            return resolves_to_factory(&[]);
        }
        self.result
            .namespace_path_history
            .possible_paths(namespace, at, body)
            .all(|path| path.is_some_and(resolves_to_factory))
    }

    /// Classify an occupied path candidate against the original factory spec.
    fn factory_candidate_matches(
        &self,
        name: &str,
        factory: &str,
        at: u32,
        body: Option<Span>,
    ) -> Option<bool> {
        use crate::realm::HeadVerdict;

        if super::indirection::live_instance_at_slot(&self.result, name, at, body) {
            return Some(false);
        }
        let verdict = self.head_identities.verdict_at(name, at);
        if matches!(&verdict, HeadVerdict::Builtin(target) if target == name)
            || matches!(verdict, HeadVerdict::Unknown)
        {
            let class_live = super::indirection::class_command_declaration(&self.result, name)
                .is_some_and(|class| {
                    let defined_at = class.name_span.start();
                    super::indirection::in_effect_within(defined_at, at, body)
                        && self.fact_live_for_call(name, defined_at, at)
                });
            let binding_live = super::indirection::binding_offset_at(&self.result, name, at)
                .is_some_and(|bound_at| self.fact_live_for_call(name, bound_at, at));
            if class_live || binding_live || self.live_proc_binding(name, at) {
                return Some(false);
            }
        }
        match verdict {
            HeadVerdict::Builtin(target) => {
                let registry = self.registry.as_deref()?;
                registry
                    .get(&target)
                    .zip(registry.get(factory))
                    .map(|(actual, expected)| std::ptr::eq(actual, expected))
            }
            HeadVerdict::Unknown => None,
            _ => Some(false),
        }
    }

    /// The variable a call binds to the construction its value word runs,
    /// that value word, and its position: the registry's handle-binding
    /// layout whose class source is a construction value
    /// ([`tcl_registry::handle_binding::HandleClassSource::ConstructionValue`],
    /// `set NAME [TYPE …]`), resolved over the call's words, so a rooted
    /// `::set` binds as the bare spelling does and no command is named here.
    /// `None` for any other call.
    fn construction_value_binding<'a>(
        &self,
        cmd_name: &str,
        args: &'a [String],
    ) -> Option<(&'a str, &'a str, usize)> {
        let binding = self.registry.as_deref()?.handle_binding(cmd_name)?;
        let tcl_registry::handle_binding::HandleClassSource::ConstructionValue(at) =
            binding.class_from
        else {
            return None;
        };
        let words: Vec<&'a str> = args.iter().map(String::as_str).collect();
        let bound = binding.resolve(&words)?;
        Some((bound.name, bound.class_word, usize::from(at)))
    }

    /// Record a command name bound by a registry `defines_command_at` spec —
    /// the argument whose *literal* value becomes a callable command once the
    /// call runs (`coroutine NAME cmd ?arg …?` at the command level, `interp
    /// create ?-safe? ?--? ?NAME?` at the subcommand level).  The name goes
    /// into [`AnalysisResult::created_instance_commands`] so the W123
    /// unresolved-command pass treats later calls to it as resolved.  Purely
    /// registry-driven — no command name is matched here: `idx` is shifted
    /// past any leading declared option words
    /// ([`tcl_registry::CommandSpec::leading_option_word_count`] /
    /// [`tcl_registry::SubCommand::leading_option_word_count`], the same
    /// declared-option table `interp create`'s own doc comment already names)
    /// so `interp create -safe NAME` lands `idx` on `NAME`, not `-safe`.
    ///
    /// Conservative by construction: only a plain literal word is recorded (a
    /// `$var` / `[cmd]` / `%AUTO%` name is runtime-computed), and a word that
    /// still starts with `-` after the option-word skip is an undeclared or
    /// ambiguous flag, never a name — a missing name is auto-generated at run
    /// time and needs no recording.
    fn record_registry_defined_command(
        &mut self,
        cmd_name: &str,
        args: &[String],
        creation_ns: &str,
        site_offset: u32,
    ) {
        let Some(reg) = self.registry.as_deref() else {
            return;
        };
        let Some(spec) = reg.get(cmd_name) else {
            return;
        };
        // A registry-described TclOO class definer is already recorded as a
        // `ClassDef`, including the definition offset needed to decide whether
        // a later rename/delete has vacated its command name.  Do not also put
        // that name in the lifetime-free compatibility set below: doing so
        // would let `created_instance_commands` resurrect a class command after
        // its richer, deletion-aware `ClassDef` fact had correctly expired.
        // Both parts of this ownership test are registry data.  In particular,
        // `IS_OO_METACLASS` alone is insufficient because `oo::object` creates
        // object commands, while `definition_body` alone also marks commands
        // that extend an existing class rather than create one.
        if spec.defines_positional_tcloo_class()
            || (spec.definition_body.is_some()
                && spec.traits.contains(tcl_registry::Traits::IS_OO_METACLASS))
        {
            return;
        }
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        // Command-level index, else the resolved subcommand's index shifted
        // past the subcommand word itself — either way, further shifted past
        // any leading declared option words the command/subcommand accepts
        // before its name argument.
        // The name's index, and whether the declared end-of-options word
        // ended the option run before it.
        let name_slot = if let Some(idx) = spec.defines_command_at {
            Some((
                usize::from(idx) + spec.leading_option_word_count(&arg_strs),
                spec.leading_option_run_is_terminated(&arg_strs),
            ))
        } else {
            args.first()
                .and_then(|sub| spec.resolve_subcommand(sub))
                .and_then(|sub| {
                    let idx = usize::from(sub.defines_command_at?) + 1;
                    let own = arg_strs.get(1..).unwrap_or(&[]);
                    Some((
                        idx + sub.leading_option_word_count(own),
                        sub.leading_option_run_is_terminated(own),
                    ))
                })
        };
        let Some((idx, options_ended)) = name_slot else {
            return;
        };
        let Some(name) = args.get(idx) else {
            return;
        };
        // A word past a consumed end-of-options terminator is positional no
        // matter its shape (Tcl's own convention: `--` means "every later
        // word is an argument, not an option"), so `interp create -- -safe`
        // must record `-safe` as the created command rather than treating it
        // like the undeclared/ambiguous flag it would be without that `--`.
        if (!options_ended && name.starts_with('-')) || !is_plain_created_name(name) {
            return;
        }
        self.record_created_instance(name, creation_ns, site_offset);
    }

    /// Record a created command that has no user class.
    fn record_created_instance(&mut self, name: &str, creation_ns: &str, site_offset: u32) {
        self.result
            .created_instance_commands
            .insert(name.to_owned());
        self.result
            .created_command_sites
            .insert((crate::naming::qualify(creation_ns, name), site_offset));
    }

    /// Collision-safe `instance_classes` insertion for the two *registry*
    /// object-factory binding sites above (Tk widget paths, tcllib naming
    /// factories) — unlike `instance_classes`' general last-write-wins
    /// contract, a name seen bound to two *different* registry classes
    /// anywhere in the file is dropped and never re-added, so a consumer
    /// that needs soundness (`widget_command.rs`'s W001/E002/E003) can
    /// trust a present entry unconditionally. Scoped to these two
    /// call sites only: the `TclOO` user-class paths in
    /// `record_instance_creation` keep their existing documented
    /// best-effort behaviour unchanged.
    fn bind_registry_instance_class(&mut self, name: String, class: String) {
        if self.result.ambiguous_instance_names.contains(&name) {
            return;
        }
        match self.result.instance_classes.get(&name) {
            Some(existing) if *existing != class => {
                self.result.instance_classes.remove(&name);
                self.result.ambiguous_instance_names.insert(name);
            }
            _ => {
                self.result.instance_classes.insert(name, class);
            }
        }
    }

    /// The class named by a `[factory …]` command-substitution when `factory` is
    /// a registry object-factory (`struct::graph` / `struct::tree` — a
    /// `creates_instance_at` + `object_class` command whose result is an instance
    /// of its own class).  `None` for a user-class `[Class new]` (which needs
    /// `all_classes`, resolved by `class_from_constructor_subst`).
    fn registry_factory_class_from_subst(&self, value: &str) -> Option<String> {
        let inner = value.trim().strip_prefix('[')?.strip_suffix(']')?;
        let head = inner.split_whitespace().next()?;
        let reg = self.registry.as_deref()?;
        if reg
            .get(head)
            .is_some_and(|s| s.creates_instance_at.is_some())
        {
            return reg.object_class(head).map(|c| c.class_name.to_string());
        }
        None
    }

    /// Whether `head` is a plausible external-package class command in a
    /// `head create NAME` construct: a plain bareword (not a computed
    /// `$…`/`[…]` head) that the analyser can't otherwise resolve — not a
    /// registry builtin (so `dict create`, `interp create`, the `oo::*`
    /// metaclasses, … are excluded), and not a user proc.  Under those
    /// conditions the `create NAME` idiom is almost certainly object
    /// construction whose created command name should be recognised.
    fn command_head_could_be_external_class(&self, head: &str) -> bool {
        if head.is_empty() || head.starts_with(['$', '[']) {
            return false;
        }
        let known = self
            .registry
            .as_ref()
            .is_some_and(|r| r.get(head).is_some())
            || self.result.all_procs.contains_key(head)
            || self.result.all_procs.contains_key(&format!("::{head}"));
        !known
    }

    /// Resolve a class reference (`Dog`, `::Dog`, or a
    /// namespace-relative form) to its qualified name when it
    /// names a user-defined class.
    /// [`Self::resolve_user_class`], falling back — when `site_offset` is
    /// given — to the class a `rename` / `interp alias` chain in effect there
    /// leads to: after `rename Cls Alias`, `Alias create obj` makes a `Cls`
    /// (tclsh 8.6.16 / 9.0.4), the same hop walk the W307/W308 checks follow.
    pub(super) fn resolve_user_class_at(
        &self,
        name: &str,
        site_offset: Option<u32>,
    ) -> Option<String> {
        if let Some(q) = self.resolve_user_class(name) {
            return Some(q);
        }
        let site_offset = site_offset?;
        if let Some(hop) = super::indirection::walk(&self.result, name, site_offset, &|n| {
            self.resolve_user_class(n).unwrap_or_else(|| n.to_owned())
        }) && let Some(q) = self.resolve_user_class(&hop.target)
        {
            return Some(q);
        }
        // `oo::copy Cls Copy` — `Copy`'s methods are `Cls`'s, copied.
        let qualified = crate::naming::qualify("::", name);
        let (source, at) = self.result.object_copies.get(&qualified)?;
        (super::indirection::in_effect(&self.result, *at, site_offset) && source != name)
            .then(|| self.resolve_user_class(source))
            .flatten()
    }

    pub(super) fn resolve_user_class(&self, name: &str) -> Option<String> {
        // Exact / canonical-global / unique-tail via the shared call-site
        // resolver.  A first-`HashMap`-hit `c.name == name` scan instead
        // picks an arbitrary same-tailed class across namespaces.
        if let Some(q) =
            super::class_hierarchy::resolve_written_class_name(name, &self.result.all_classes)
        {
            return Some(q);
        }
        // Cross-file: a class defined elsewhere in the workspace (the oracle is
        // empty for the normal single-file analysis).  Exact / `::`-prefixed
        // spelling, else a *globally-unique* simple-name (tail) match — the same
        // abstain-on-ambiguity discipline the local tail match uses, so a name
        // shared by two workspace namespaces is left unresolved rather than
        // guessed.
        if self.workspace_classes.is_empty() {
            return None;
        }
        if self.workspace_classes.contains(name) {
            return Some(name.to_string());
        }
        // The same canonical global-qualified spelling the shared resolver
        // tries (colon-run rule).
        let canonical = crate::naming::canonical_written_command(name);
        let qualified = if canonical.starts_with("::") {
            canonical
        } else {
            format!("::{canonical}")
        };
        if self.workspace_classes.contains(&qualified) {
            return Some(qualified);
        }
        let mut tail_hits = self
            .workspace_classes
            .iter()
            .filter(|q| crate::naming::key_tail(q) == name);
        if let Some(only) = tail_hits.next()
            && tail_hits.next().is_none()
        {
            return Some(only.clone());
        }
        None
    }

    /// Parse a `[CLASS ...]` command-substitution value and return the
    /// qualified class name when `CLASS` is a user-defined class and the
    /// call really constructs one of its instances.
    ///
    /// Which words construct is [`Self::class_command_constructs_with`]'s
    /// question, and it is answered from registry + proved-factory data —
    /// never from the `new` / `create` spelling alone.
    fn class_from_constructor_subst(&self, value: &str) -> Option<String> {
        self.class_from_constructor_subst_at(value, None)
    }

    /// [`Self::class_from_constructor_subst`], also following `rename` /
    /// `interp alias` indirection in effect at `site_offset`.
    /// The words of each command inside a `[…]` value word, split by the
    /// shared segmenter so `;` / newline separators and braced or quoted words
    /// keep Tcl's boundaries. Partial commands and ones with an expanded word
    /// (whose positions are unknown) are left out.
    fn substitution_command_words(&self, value: &str) -> Vec<Vec<String>> {
        let Some(inner) = value
            .trim()
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
        else {
            return Vec::new();
        };
        crate::segmenter::segment_commands_with_offset_and_config(inner, 0, self.lexer_config())
            .into_iter()
            .filter(|cmd| {
                !cmd.is_partial
                    && cmd
                        .expand_word
                        .as_ref()
                        .is_none_or(|flags| flags.iter().all(|expanded| !expanded))
            })
            .map(|cmd| cmd.texts)
            .collect()
    }

    fn class_from_constructor_subst_at(
        &self,
        value: &str,
        site_offset: Option<u32>,
    ) -> Option<String> {
        // The substitution's value is its last command's result.
        let words = self.substitution_command_words(value).pop()?;
        let mut words = words.iter().map(String::as_str);
        let class = words.next()?;
        if let Some(subcmd) = words.next()
            && let Some(uc) = self.resolve_user_class_at(class, site_offset)
            && self.class_command_constructs_with(&uc, subcmd)
        {
            return Some(uc);
        }
        // Registry object-factory whose *return value* is an instance of its own
        // class — `set g [struct::graph]` / `set g [struct::graph name]`.  A
        // `creates_instance_at` spec marks a naming factory (`struct::graph
        // ?name?`) whose result is the object command, so the assigned var holds
        // an instance of `class` regardless of whether a name was passed.
        if let Some(reg) = self.registry.as_deref()
            && reg.object_class(class).is_some()
            && reg
                .get(class)
                .is_some_and(|s| s.creates_instance_at.is_some())
        {
            return Some(class.to_string());
        }
        None
    }

    /// Whether invoking the class command of `class_q` with `word` as its
    /// first argument constructs an instance.
    ///
    /// Two sources, both data proved elsewhere:
    ///
    /// * `word` names one of the definer family's **manufacturer methods**
    ///   ([`DefinitionBodyGrammar::manufacturers`], registry data — `create`
    ///   / `new` / `createWithNamespace` for `TclOO`). This replaces the
    ///   `subcmd == "new" || subcmd == "create"` literal a walker would
    ///   otherwise carry, so a family manufacturing under another word needs
    ///   no walker edit;
    /// * the class's **metaclass** proves its unrecognised-word fallback both
    ///   constructs and returns the word
    ///   (`ClassFactory::unknown_binds_instance`) — Tk's
    ///   `::tk::IconList .il`. A word the class command would actually
    ///   *recognise* never reaches that fallback, so a manufacturer, a
    ///   family built-in ([`DefinitionBodyGrammar::builtin_type_methods`]),
    ///   and any member the metaclass chain declares are all excluded first.
    ///
    /// Everything else answers `false`: an unproved factory is never treated
    /// as one.
    ///
    /// [`DefinitionBodyGrammar::manufacturers`]: tcl_registry::definer::DefinitionBodyGrammar::manufacturers
    /// [`DefinitionBodyGrammar::builtin_type_methods`]: tcl_registry::definer::DefinitionBodyGrammar::builtin_type_methods
    pub(super) fn class_command_constructs_with(&self, class_q: &str, word: &str) -> bool {
        let Some(grammar) = self.class_definer_grammar(class_q) else {
            // No local record at all — a *pure consumer* document, where the
            // class's own file settled the question and published the answer.
            // The published set is proved, so no grammar of
            // our own is needed to read it; the manufacturer words are still
            // checked, from the family the workspace class is known under.
            return (self.workspace_manufacturer_word(word)
                && !self.program_class_answers(class_q))
                || (self.workspace_bare_word_classes.contains(class_q)
                    && is_plain_created_name(word));
        };
        if grammar.manufacturer(word).is_some() {
            return self.class_manufacturer_method(class_q, word).is_some();
        }
        if grammar.is_builtin_type_method(word) || !is_plain_created_name(word) {
            return false;
        }
        if self
            .result
            .all_classes
            .get(class_q)
            .is_some_and(|c| c.class_command_fallback.constructs_named_instance())
        {
            return true;
        }
        let Some(meta) = self.metaclass_def(class_q) else {
            return false;
        };
        meta.factory
            .as_ref()
            .is_some_and(|f| f.unknown_binds_instance)
            && !self.result.metaclass_chain_declares_method(meta, word)
    }

    /// Whether the object of `class_q`, a class of another file, may answer a
    /// constructor word itself.
    fn program_class_answers(&self, class_q: &str) -> bool {
        let (Some(program), Some(registry)) = (&self.program_objects, self.registry.as_deref())
        else {
            return false;
        };
        self.program_answering
            .get_or_init(|| {
                let mut classes = super::types::AnalysisResult::default();
                super::program_objects::join_class_objects(&mut classes, program);
                classes.classes_answering_construction(registry)
            })
            .contains(class_q)
    }

    /// [`super::AnalysisResult::class_manufacturer_method`] against this
    /// analysis's registry.
    pub(super) fn class_manufacturer_method(
        &self,
        class_q: &str,
        word: &str,
    ) -> Option<&'static tcl_registry::definer::ManufacturerMethod> {
        self.result
            .class_manufacturer_method(self.registry.as_deref()?, class_q, word)
    }

    /// Record `oo::copy SRC DST` from the registry's object-dispatch
    /// `Copy` transition (no command spelling), for literal operands only.
    fn record_object_copy(
        &mut self,
        cmd_name: &str,
        args: &[String],
        creation_ns: &str,
        site_offset: u32,
    ) {
        use tcl_registry::state_transition::{
            ObjectDispatchTarget, ObjectDispatchTransition, StateTransition, TransitionSubject,
        };
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        if args.iter().any(|a| !is_plain_created_name(a)) {
            return;
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(invocation) = registry.resolve_invocation(cmd_name, &words, None) else {
            return;
        };
        for fact in invocation.state_transitions().facts() {
            if let StateTransition::ObjectDispatch(ObjectDispatchTransition::Copy {
                source: TransitionSubject::Literal(source),
                target: ObjectDispatchTarget::Named(TransitionSubject::Literal(target)),
                ..
            }) = &fact.transition
            {
                self.result.object_copies.insert(
                    crate::naming::qualify(creation_ns, target),
                    (source.clone(), site_offset),
                );
            }
        }
    }

    /// Pattern B's known-class arm: `Cls create NAME …` binds the object
    /// command `NAME` to `Cls`. Returns whether a binding was recorded.
    fn bind_named_instance(
        &mut self,
        cmd_name: &str,
        args: &[String],
        creation_ns: &str,
        site_offset: u32,
    ) -> bool {
        let Some(method_word) = args.first() else {
            return false;
        };
        let Some(class_q) = self.resolve_user_class_at(cmd_name, Some(site_offset)) else {
            return false;
        };
        let Some(name) = self
            .manufacturer_name_slot(&class_q, method_word)
            .and_then(|at| args.get(at))
            .filter(|name| is_plain_created_name(name))
        else {
            return false;
        };
        // Record the object → class mapping (for `$obj method` / method
        // validation) and the created command name…
        self.result
            .instance_classes
            .insert(name.clone(), class_q.clone());
        self.result.created_instance_commands.insert(name.clone());
        // …plus the namespace-qualified binding the dispatch scanner needs to
        // tell `::a::rex` from `::b::rex`.
        self.record_qualified_instance_command(InstanceCommandBinding {
            qualified_name: crate::naming::qualify(creation_ns, name),
            class_q,
            creation_offset: site_offset,
            definite: self.execution() == InterpreterExecution::Definite,
        });
        true
    }

    pub(super) fn record_qualified_instance_command(&mut self, binding: InstanceCommandBinding) {
        if !self.result.instance_command_bindings.contains(&binding) {
            self.result.instance_command_bindings.push(binding);
        }
    }

    /// The argument slot naming the new instance when `word` manufactures one
    /// on `class_q`'s command (`Cls create NAME`).
    ///
    /// A class only the workspace oracle knows has no local grammar, so —
    /// exactly as [`Self::class_command_constructs_with`] does for its pure
    /// consumer case — the layout comes from the registry's uniform
    /// manufacturer descriptor for `word` across every definer family.
    fn manufacturer_name_slot(&self, class_q: &str, word: &str) -> Option<usize> {
        if self.class_definer_grammar(class_q).is_some() {
            return self
                .class_manufacturer_method(class_q, word)?
                .names_instance_at
                .map(usize::from);
        }
        let registry = self.registry.as_deref()?;
        registry
            .is_manufacturer_method(word)
            .then(|| registry.uniform_manufacturer_names_instance_at(word))
            .flatten()
    }

    /// Whether `word` is a manufacturer method of **any** definer family the
    /// registry models — the fallback for a workspace class whose own
    /// document this analysis has not seen, so its family is unknown here.
    ///
    /// Over-approximate by exactly the union of the families' manufacturer
    /// words (`create` / `new` / `createWithNamespace`), which is what the
    /// `subcmd == "new" || subcmd == "create"` literal this replaces already
    /// assumed — and still registry data, so a new family widens it without
    /// a walker edit.
    fn workspace_manufacturer_word(&self, word: &str) -> bool {
        self.registry
            .as_deref()
            .is_some_and(|registry| registry.is_manufacturer_method(word))
    }

    /// [`super::AnalysisResult::class_definer_grammar`] against this
    /// analysis's registry.
    pub(super) fn class_definer_grammar(
        &self,
        class_q: &str,
    ) -> Option<&'static tcl_registry::definer::DefinitionBodyGrammar> {
        self.result
            .class_definer_grammar(self.registry.as_deref()?, class_q)
    }

    /// [`super::AnalysisResult::metaclass_def`].
    pub(super) fn metaclass_def(&self, class_q: &str) -> Option<&super::types::ClassDef> {
        self.result.metaclass_def(class_q)
    }

    /// When a `set VAR [... new|create ...]` constructor call's class head
    /// is a `$var` reference rather than the literal bareword
    /// [`Self::class_from_constructor_subst`] resolves directly, record a
    /// [`super::state::PendingInstanceClassSite`] so
    /// [`Self::settle_pending_instance_class_sites`] can bind it once the
    /// CFG/SSA flow-sensitive value model proves the variable's constant
    /// value (`set class ::Derived; set obj [$class create NAME]`, tcllib's
    /// `httpd/httpd.tcl`) — the same settle-late discipline `{*}$cmd`
    /// dispatch already uses (`ConstDispatchSite`).  A no-op when the literal path already
    /// resolved the call, or the shape doesn't match.
    fn record_pending_instance_class_site(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        let Some((var, value, at)) = self.construction_value_binding(cmd_name, args) else {
            return;
        };
        if self.class_from_constructor_subst(value).is_some() {
            return;
        }
        let Some(&arg_tok) = arg_tokens.get(at) else {
            return;
        };
        let Some((class_var, manufacturer_word, offset)) =
            class_var_head_constructor_subst(value, self.lexer_config())
        else {
            return;
        };
        let start = arg_tok.span.start() + offset;
        let len = 1 + u32::try_from(class_var.len()).unwrap_or(0);
        self.pending_instance_class_sites
            .push(super::state::PendingInstanceClassSite {
                class_var,
                manufacturer_word,
                span: Span::new(start, start + len),
                target_name: var.to_owned(),
            });
    }

    /// Settle every pending `$class`-headed `TclOO` instance-creation site
    /// against `cu`'s flow-sensitive value model,
    /// mirroring [`Self::settle_const_dispatches`]'s settle-late
    /// discipline: `class_var`'s constant contributors are resolved to a
    /// user class exactly like [`Self::class_from_constructor_subst`]
    /// resolves a literal bareword, and bound into `instance_classes` only
    /// when every contributor agrees on the same single class — an
    /// unprovable value or a genuine (branch-dependent) ambiguity abstains
    /// soundly rather than guessing wrong.
    pub(in crate::analyser) fn settle_pending_instance_class_sites(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
    ) {
        if self.pending_instance_class_sites.is_empty() {
            return;
        }
        let config = self.lexer_config();
        let sites = std::mem::take(&mut self.pending_instance_class_sites);
        for site in &sites {
            // A write trace can mutate the variable at any read — see
            // `settle_const_dispatches`'s identical guard.
            if cu.ir_module.has_dynamic_variable_trace
                || cu.ir_module.traced_variables.contains(&site.class_var)
            {
                continue;
            }
            let fu = cu.function_unit_at(site.span.start());
            let Some(contributors) = crate::value_provenance::const_contributors(
                fu,
                site.span.start(),
                &site.class_var,
                config,
            ) else {
                continue;
            };
            let mut resolved: Option<String> = None;
            for c in &contributors {
                let value = c.value.trim();
                if value.is_empty() || crate::naming::is_dynamic_word(value) {
                    resolved = None;
                    break;
                }
                let Some(qc) = self.resolve_user_class(value) else {
                    resolved = None;
                    break;
                };
                if !self.class_command_constructs_with(&qc, &site.manufacturer_word) {
                    resolved = None;
                    break;
                }
                match &resolved {
                    None => resolved = Some(qc),
                    Some(existing) if *existing != qc => {
                        resolved = None;
                        break;
                    }
                    Some(_) => {}
                }
            }
            if let Some(class) = resolved {
                self.result
                    .instance_classes
                    .insert(site.target_name.clone(), class);
            }
        }
    }
}

/// Parse a `[$class METHOD ...]` command-substitution value whose head
/// is a plain scalar-variable reference rather than the literal class
/// bareword [`Analyser::class_from_constructor_subst`] resolves directly —
/// returns the variable's name (no leading `$`) and its byte offset within
/// `value`, for the caller to anchor a
/// [`super::state::PendingInstanceClassSite`].
/// The method word is returned for the caller to validate against the
/// resolved class's registry grammar. `None` for anything but a bare `$name`
/// head (no braces, array index, or other computed shape) followed by a
/// literal method word — the same "pure
/// reference" scope the `eval $cmd` head resolution uses, so a concatenated head
/// like `${class}Suffix` is left alone.
pub(in crate::analyser) fn class_var_head_constructor_subst(
    value: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, String, u32)> {
    let inner = value.strip_prefix('[')?.strip_suffix(']')?;
    let lead = u32::try_from(inner.len() - inner.trim_start().len()).ok()?;
    let trimmed = inner.trim_start();
    let head_len = trimmed.find(char::is_whitespace)?;
    let head = &trimmed[..head_len];
    let rest = trimmed[head_len..].trim_start();
    let subcmd_len = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let subcmd = &rest[..subcmd_len];
    if subcmd.is_empty() || crate::naming::is_dynamic_word(subcmd) {
        return None;
    }
    let reference = tcl_lexer::whole_var_ref(head, config)
        .filter(|extent| !extent.braced && extent.index.is_none())?;
    Some((
        reference.name_in(head).to_string(),
        subcmd.to_string(),
        1 + lead,
    ))
}

/// Whether `name` is a concrete, bindable instance-command name in a
/// `CLASS create NAME` construct — a plain word the analyser can register.
/// Excludes the auto-name token (`%AUTO%`), computed names (`$v`, `[…]`), and
/// any word carrying list / substitution metacharacters.
fn is_plain_created_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('%')
        && !name.contains(['$', '[', ']', '{', '}', '(', ')', ' ', '"'])
}

/// Descend a ``Cmd`` (``[…]``) substitution token and collect every
/// inner command's head as ``(name, head_span)``, recursing into nested
/// ``[...]`` substitutions and registry-resolved body arguments.
///
/// The token is descended into a child CST ([`descend_token`]) and the
/// inner script segmented; each command is then handled by
/// [`record_command_invocations`].  Spans are absolute (the descent
/// anchors the child tree at the substitution's position).
/// Statically-known argument count of a segmented command for the cross-file
/// arity check: `None` when any argument word is `{*}`-expanded (runtime count
/// unknown), else the literal argument count (`argv` minus the head).
fn segment_argc(seg: &SegmentedCommand) -> Option<usize> {
    if seg
        .expand_word
        .as_ref()
        .is_some_and(|e| e.iter().skip(1).any(|&x| x))
    {
        return None;
    }
    Some(seg.argv.len().saturating_sub(1))
}

/// Offset just past a word of `source`, its closing delimiter included.
fn word_end(source: &str, word: Token) -> u32 {
    super::utils::full_word_span(word, source).end()
}

/// The content span of a nested command's first argument when it is a literal
/// word (the `[...]` counterpart of [`Analyser::literal_subcommand_word`]).
fn nested_subcommand_word(sm: &SourceMap<'_>, seg: &SegmentedCommand) -> Option<Span> {
    let expanded = seg
        .expand_word
        .as_ref()
        .and_then(|e| e.get(1))
        .copied()
        .unwrap_or(false);
    let text = seg.texts.get(1).filter(|t| !t.is_empty())?;
    if expanded || crate::naming::is_dynamic_word(text) {
        return None;
    }
    let span = super::diagnostics::subcommand_content_span(*seg.argv.get(1)?);
    let written = sm
        .source()
        .get(span.start() as usize..span.end() as usize)?;
    (written == text).then_some(span)
}

fn collect_substitution_heads(
    sm: &SourceMap<'_>,
    registry: Option<&CommandRegistry>,
    cmd_tok: Token,
    config: LexerConfig,
    collected: &mut NestedHeads<'_>,
    region: NestedCommandRegion,
) {
    if cmd_tok.kind != TokenType::Cmd || sm.token_text(cmd_tok).is_empty() {
        return;
    }
    for seg in collected.syntax.segments(sm, cmd_tok, config).iter() {
        record_command_invocations(sm, registry, seg, config, collected, region);
    }
}

/// Record one (already-segmented) command's head, then recurse into its
/// nested ``[...]`` substitutions *and* its registry-resolved body
/// arguments, so a command-substitution containing a control-flow
/// command surfaces the body's commands too (`[if {$c} {puts hi}]` →
/// `if`, `puts`).
///
/// The head is recorded as the `word_piece` form in `texts[0]`: a
/// ``$var`` head as ``${var}``, a ``"quoted"`` head unquoted, a compound
/// ``$x$y`` head reconstructed; a ``[subst]`` head is left to the
/// substitution recursion, and a ``{brace}`` head is data, not a
/// command.  Body arguments are resolved through [`written_body_arguments`]
/// (the registry's ``arg_indices_for_role``), so the body set matches
/// the registry exactly and an ``Expr`` argument is never walked as a
/// script.
fn record_command_invocations(
    sm: &SourceMap<'_>,
    registry: Option<&CommandRegistry>,
    seg: &SegmentedCommand,
    config: LexerConfig,
    collected: &mut NestedHeads<'_>,
    region: NestedCommandRegion,
) {
    // Head — record the `word_piece` form in `texts[0]` for *every*
    // command, whatever the head's kind: a bare word, a `$var`
    // (`${var}`), a `"quote"` (unquoted), a compound head, a `[subst]`
    // head (`[gen]` — recorded *and* descended below), or a `{braced}`
    // head (its inner text).
    if let (Some(&head), Some(name)) = (seg.argv.first(), seg.texts.first())
        && !name.is_empty()
    {
        collected.push((
            name.clone(),
            head.span,
            segment_argc(seg),
            None,
            nested_subcommand_word(sm, seg),
            seg.argv.last().map(|&word| word_end(sm.source(), word)),
        ));
    }
    let name = nested_registry_head(seg, Some(collected.bindings));
    if let (Some(registry), Some(name)) = (registry, name) {
        record_nested_command_prefixes(sm, registry, name, seg, collected);
    }
    // Nested ``[...]`` substitutions in any position (args, or embedded
    // in a quoted word — both are `Cmd` tokens in the command's token
    // stream; a `{brace}` region stays opaque).
    for tok in &seg.all_tokens {
        if tok.kind == TokenType::Cmd {
            collect_substitution_heads(sm, registry, *tok, config, collected, region);
        } else if tok.kind == TokenType::ExprSugar {
            collected.push_expr(*tok);
            collect_expr_substitutions(sm, registry, *tok, config, collected);
        }
    }
    // Registry-resolved body arguments (`if` / `foreach` / `eval` / …
    // bodies).  The body's commands are inner invocations too.
    if let (Some(registry), Some(name)) = (registry, name) {
        let args: Vec<&str> = seg.texts.iter().skip(1).map(String::as_str).collect();
        let arg_tokens = seg.argv.get(1..).unwrap_or_default();
        // Definition bodies and the nested interpreter bodies handled by
        // their dispatchers have their own invocation walks.
        if !definition_handler_owns_body(registry, name)
            && (region == NestedCommandRegion::Expression
                || !interp_handler_owns_nested_body(registry, name, &args))
        {
            record_nested_body_invocations(sm, registry, name, seg, &args, config, collected);
        }
        // Expr arguments (`if` / `while` / `expr` / … conditions): a
        // command substitution inside the expression is an invocation
        // too (`if {[acl_ok]} …` → `acl_ok`).  `descend_command`
        // deliberately excludes `Expr` args (they are not scripts), so
        // handle them here.  The expr token itself is also stashed in
        // `expr_tokens` so the caller can record its math-function
        // applications (`[expr {Pi()}]` → `::tcl::mathfunc::Pi`) — the
        // free-function path can't resolve `::tcl::mathfunc::` names, so
        // that resolution is deferred to the owning `&mut self` walk.
        for index in registry.arg_indices_for_role(name, &args, ArgRole::Expr) {
            if let Some(&tok) = arg_tokens.get(index) {
                collected.push_expr(tok);
                collect_expr_substitutions(sm, Some(registry), tok, config, collected);
            }
        }
    }
}

/// Whether argument `index` is a script whose errors `name` turns into its
/// result, as `catch` does.
fn catches_errors(registry: &CommandRegistry, name: &str, args: &[&str], index: usize) -> bool {
    registry.control_arm_semantics(name, args, index)
        == Some(tcl_registry::registry::ControlArmSemantics::CompletionBoundary)
}

/// Whether the words after the script at `index` become further words of its
/// last command, as `namespace inscope` adds them.
fn appends_list_words(registry: &CommandRegistry, name: &str, args: &[&str], index: usize) -> bool {
    index + 1 < args.len()
        && registry
            .invocation_traits(name, args, registry.own_surface_query())
            .contains(tcl_registry::Traits::SCRIPT_APPENDS_LIST_ARGS)
}

/// The span of a script joined from the arguments of `seg` from `first` on.
fn concatenated_span(seg: &SegmentedCommand, first: usize) -> Span {
    let words = seg.arg_tokens().get(first..).unwrap_or_default();
    match (words.first(), words.last()) {
        (Some(from), Some(to)) => Span::new(from.span.start(), to.span.end()),
        _ => seg.span,
    }
}

/// The command that a script written as one bare word (`eval work`, `catch
/// work`) runs, with no arguments.
fn one_word_script(text: &str, token: Token) -> Option<&str> {
    let name = text.trim();
    (token.kind == TokenType::Esc
        && !name.is_empty()
        && !name.contains(|c: char| c.is_whitespace() || c == '\\')
        && !super::diagnostics::helpers::has_substitution(name, &token))
    .then_some(name)
}

/// The level word of an `uplevel` call, `1` where it has none, and the index of
/// the first word of its script.
fn uplevel_level(registry: &CommandRegistry, name: &str, args: &[&str]) -> Option<(String, usize)> {
    let first = *registry
        .arg_indices_for_role(name, args, ArgRole::Body)
        .first()?;
    let level = first.checked_sub(1).and_then(|index| args.get(index));
    Some((level.map_or("1", |level| level).to_owned(), first))
}

/// The text of the script word `token` that runs in the frame of the script: a
/// braced or bare word, and only the command word of a `[list …]`, whose other
/// words are substituted by the caller.
pub(super) fn script_frame_span(
    registry: Option<&CommandRegistry>,
    token: Token,
    text: &str,
) -> Option<Span> {
    if token.kind == TokenType::Str || one_word_script(text, token).is_some() {
        return Some(token.span);
    }
    let built = crate::script_arg::list_quoted_script_command(registry?, token, text)?;
    let head = *built.argv.first()?;
    matches!(head.kind, TokenType::Esc | TokenType::Str).then_some(head.span)
}

/// The scripts among the body arguments of a nested command that hold no
/// braced text to descend into: one bare word, or a command built with
/// `list`. With `more`, words that cannot be read follow the script.
fn record_unbraced_script_heads(
    sm: &SourceMap<'_>,
    registry: &CommandRegistry,
    name: &str,
    seg: &SegmentedCommand,
    args: &[&str],
    more: bool,
    collected: &mut NestedHeads<'_>,
) {
    let enclosing = collected.frame.clone();
    for index in registry.arg_indices_for_role(name, args, ArgRole::Body) {
        let (Some(&token), Some(&text)) = (seg.arg_tokens().get(index), args.get(index)) else {
            continue;
        };
        let more = more || appends_list_words(registry, name, args, index);
        let known = |count| (!more).then_some(count);
        if catches_errors(registry, name, args, index) {
            collected.caught.push(token.span);
        }
        if let Some(span) = script_frame_span(Some(registry), token, text)
            && let Some(frame) = NestedFrame::of(registry, name, seg, span, enclosing.as_ref())
        {
            collected.frame = Some(frame);
        }
        if let Some(word) = one_word_script(text, token) {
            let end = word_end(sm.source(), token);
            collected.push((word.to_owned(), token.span, known(0), None, None, Some(end)));
        } else if let Some(built) =
            crate::script_arg::list_quoted_script_command(registry, token, text)
            && let (Some(head), Some(word)) = (built.argv.first(), built.texts.first())
        {
            let count = segment_argc(&built).and_then(known);
            collected.push((word.clone(), head.span, count, None, None, None));
        }
        collected.frame.clone_from(&enclosing);
    }
}

fn record_nested_body_invocations(
    sm: &SourceMap<'_>,
    registry: &CommandRegistry,
    name: &str,
    seg: &SegmentedCommand,
    args: &[&str],
    config: LexerConfig,
    collected: &mut NestedHeads<'_>,
) {
    let syntax = collected.syntax;
    // The consumer of the prefix that `namespace code` returns records its head.
    let wraps = registry
        .invocation_traits(name, args, None)
        .contains(tcl_registry::Traits::WRAPS_COMMAND_PREFIX);
    if seg.expand_word.is_none() && !wraps {
        let concatenated = concatenating_body_index(registry, name, args);
        if concatenated
            .is_none_or(|first| syntax.concatenated_script(sm, seg, first, config).is_none())
        {
            let more = concatenated.is_some();
            record_unbraced_script_heads(sm, registry, name, seg, args, more, collected);
        }
    }
    collected.caught.extend(
        written_body_arguments(registry, name, args, seg.arg_tokens())
            .into_iter()
            .filter(|&(index, ..)| catches_errors(registry, name, args, index))
            .map(|(.., token)| token.span),
    );
    let mut record_script = |segments: NestedSegments, script: Span| {
        let enclosing = collected.frame.clone();
        if let Some(frame) = NestedFrame::of(registry, name, seg, script, enclosing.as_ref()) {
            collected.frame = Some(frame);
        }
        for inner in segments.iter() {
            record_command_invocations(
                sm,
                Some(registry),
                inner,
                config,
                collected,
                NestedCommandRegion::ScriptArgument,
            );
        }
        collected.frame = enclosing;
    };
    if seg.expand_word.is_none()
        && let Some(index) = concatenating_body_index(registry, name, args)
        && let Some(segments) = syntax.concatenated_script(sm, seg, index, config)
    {
        record_script(segments, concatenated_span(seg, index));
        return;
    }
    let case_list = case_list_argument(registry, name, args);
    for (index, text, token) in written_body_arguments(registry, name, args, seg.arg_tokens()) {
        if appends_list_words(registry, name, args, index) {
            continue;
        }
        if let Some((case, list_index)) = case_list
            && list_index == index
        {
            let list = syntax.case_list(sm, text, token, &case, config);
            for (_, arm) in &list.clauses {
                if let Some(arm_token) = case_script_token(&case, arm) {
                    record_script(syntax.segments(sm, arm_token, config), arm_token.span);
                }
            }
        } else {
            record_script(syntax.segments(sm, token, config), token.span);
        }
    }
}

/// Record a nested command's callback heads with the arguments its registry
/// entry appends when invoking them.
fn record_nested_command_prefixes(
    sm: &SourceMap<'_>,
    registry: &CommandRegistry,
    name: &str,
    seg: &SegmentedCommand,
    collected: &mut NestedHeads<'_>,
) {
    let words = CommandPrefixWords {
        texts: seg.texts.get(1..).unwrap_or_default(),
        tokens: seg.argv.get(1..).unwrap_or_default(),
        single_token: seg.single_token_word.get(1..).unwrap_or_default(),
        expanded: seg
            .expand_word
            .as_deref()
            .and_then(|words| words.get(1..))
            .unwrap_or_default(),
        source_map: Some(sm),
    };
    for inv in
        crate::signature_scan::command_prefix::command_prefix_invocations(registry, name, words)
    {
        collected.push((inv.head, inv.span, None, Some(inv.appended), None, None));
    }
}

/// Find the ``[…]`` command substitutions inside an expression argument
/// (`if` / `while` / `expr` conditions) or Jim's `$(…)` and descend each.
///
/// An expression's own operands (`$x`, `+`, literals) are not commands,
/// so the braced expr is re-lexed as a script (which still tokenises a
/// ``[…]`` as a `Cmd`) and only the `Cmd` tokens are descended — never
/// the expression "head".
fn collect_expr_substitutions(
    sm: &SourceMap<'_>,
    registry: Option<&CommandRegistry>,
    expr_tok: Token,
    config: LexerConfig,
    collected: &mut NestedHeads<'_>,
) {
    if !matches!(expr_tok.kind, TokenType::Str | TokenType::ExprSugar)
        || sm.token_text(expr_tok).is_empty()
    {
        return;
    }
    for seg in collected.syntax.segments(sm, expr_tok, config).iter() {
        for tok in &seg.all_tokens {
            if tok.kind == TokenType::Cmd {
                collect_substitution_heads(
                    sm,
                    registry,
                    *tok,
                    config,
                    collected,
                    NestedCommandRegion::Expression,
                );
            } else if tok.kind == TokenType::ExprSugar {
                collected.push_expr(*tok);
                collect_expr_substitutions(sm, registry, *tok, config, collected);
            }
        }
    }
}

/// Descend a ``[…]`` substitution token and collect every command inside
/// it (recursing into nested ``[…]`` and the inner commands' bodies) into
/// `out`, for the caller to run the per-command dispatch on.  The bounds /
/// security companion of [`collect_substitution_heads`] — see
/// [`Analyser::run_nested_command_diagnostics`] for why a substitution is
/// the only region the main walk leaves unchecked.
fn collect_substitution_segments_at(
    walk: &NestedWalk<'_, '_>,
    cmd_tok: Token,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    region: NestedCommandRegion,
    mut execution: InterpreterExecution,
) {
    if cmd_tok.kind != TokenType::Cmd || walk.sm.token_text(cmd_tok).is_empty() {
        return;
    }
    for seg in walk
        .syntax
        .segments(walk.sm, cmd_tok, walk.config)
        .iter()
        .cloned()
    {
        // A substitution's segments sit at the same nesting level as the
        // substitution itself; `collect_nested_segment` enforces the cap.
        collect_nested_segment(walk, seg, out, depth, region, execution);
        execution = execution.after_predecessor();
    }
}

fn collect_nested_word_token(
    walk: &NestedWalk<'_, '_>,
    token: Token,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    region: NestedCommandRegion,
    execution: InterpreterExecution,
) -> InterpreterExecution {
    match token.kind {
        TokenType::Cmd => {
            collect_substitution_segments_at(walk, token, out, depth, region, execution);
            execution.after_predecessor()
        }
        TokenType::ExprSugar => {
            collect_nested_expression_segments(walk, token, out, depth, execution);
            execution.after_predecessor()
        }
        TokenType::Var => collect_array_index_commands(walk, token, out, depth, region, execution)
            .after_predecessor(),
        _ => execution,
    }
}

/// A variable's index is evaluated before the variable read. Use the lexer's
/// index walk so a nested read can stop substitutions written after it.
fn collect_array_index_commands(
    walk: &NestedWalk<'_, '_>,
    token: Token,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    region: NestedCommandRegion,
    mut execution: InterpreterExecution,
) -> InterpreterExecution {
    use tcl_lexer::{ArrayIndexEnd, ArrayIndexSubstitution};

    let Some(source) = walk.sm.source().get(token.span.as_range()) else {
        return execution;
    };
    if token.content_offset != 1 || !source.contains('[') {
        return execution;
    }
    let source = source.as_bytes();
    let open = tcl_lexer::bare_var_name_end(source, 1, walk.config.var_syntax);
    let mut substitutions = Vec::new();
    let scan = tcl_lexer::scan_array_index_substitutions(
        source,
        open,
        walk.config.array_index,
        walk.config.braced_var,
        walk.config.var_syntax,
        |substitution| substitutions.push(substitution),
    );
    if scan.end != ArrayIndexEnd::Closed(source.len()) || scan.invalid.is_some() {
        return execution;
    }
    let offset = |relative| {
        token.span.start() + u32::try_from(relative).expect("token byte offset fits in u32")
    };
    for substitution in substitutions {
        if let ArrayIndexSubstitution::Command { start, end } = substitution {
            let cmd = Token::with_content_offset(
                TokenType::Cmd,
                Span::new(offset(start), offset(end - 1)),
                1,
            );
            collect_substitution_segments_at(walk, cmd, out, depth, region, execution);
        }
        execution = execution.after_predecessor();
    }
    execution
}

/// Recurse into one (already-segmented) substitution command's nested
/// ``[…]`` substitutions and registry-resolved bodies, then record the
/// command itself.  All of these live inside an outer ``[…]`` (the entry
/// is [`collect_substitution_segments_at`]), so none are visited by the main
/// walk and the dispatch never double-fires.
fn collect_nested_segment(
    walk: &NestedWalk<'_, '_>,
    seg: SegmentedCommand,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    region: NestedCommandRegion,
    mut execution: InterpreterExecution,
) {
    let mut nested = NestedCommand {
        segment: seg,
        region,
        execution,
        frame: walk.frame.clone(),
    };
    // Native-stack safety net: this and
    // `collect_substitution_segments_at` mutually recurse once per nested
    // `[…]` substitution / registry-resolved body inside a single word's raw
    // text — a genuinely unbounded axis. Past the cap, record this command
    // but stop descending into its nested substitutions/bodies: commands
    // buried deeper than the cap go unanalysed, never a crash.
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        out.push(nested);
        return;
    }
    let seg = &nested.segment;
    // Nested ``[…]`` substitutions in any word of this command.
    for &token in &seg.all_tokens {
        execution = collect_nested_word_token(walk, token, out, depth + 1, region, execution);
    }
    nested.execution = execution;
    // Registry-resolved body arguments (`[if {$c} {string index …}]`):
    // their commands are also invisible to the main walk here.  Definition
    // commands are excluded: `dispatch_nested_segment` routes them through
    // the real proc/definer handlers, which own their body walks — a plain
    // script descent here would dispatch definer member keywords
    // (`property`, `constructor`) as unknown commands.
    if let Some(registry) = walk.registry
        && let Some(name) = nested_registry_head(seg, walk.bindings)
    {
        let args: Vec<&str> = seg.texts.iter().skip(1).map(String::as_str).collect();
        let arg_tokens = seg.argv.get(1..).unwrap_or_default();
        for index in registry.arg_indices_for_role(name, &args, ArgRole::Expr) {
            if let Some(&token) = arg_tokens.get(index) {
                collect_nested_expression_segments(walk, token, out, depth + 1, execution);
            }
        }
        if !definition_handler_owns_body(registry, name)
            && !interp_handler_owns_nested_body(registry, name, &args)
        {
            collect_nested_bodies(walk, name, seg, &args, out, depth + 1, execution);
        }
    }
    out.push(nested);
}

fn collect_nested_bodies(
    walk: &NestedWalk<'_, '_>,
    name: &str,
    seg: &SegmentedCommand,
    args: &[&str],
    out: &mut Vec<NestedCommand>,
    depth: u32,
    execution: InterpreterExecution,
) {
    let Some(registry) = walk.registry else {
        return;
    };
    let call_known = seg.expand_word.is_none();
    let concat_index = concatenating_body_index(registry, name, args);
    let same_frame_script = call_known
        && registry.frame_effect(name).is_some_and(|effect| {
            effect.layout == tcl_registry::frame_effect::FrameArgLayout::ScriptInCurrentFrame
        });
    if call_known
        && let Some(index) = concat_index
        && let Some(script) = walk
            .syntax
            .concatenated_script(walk.sm, seg, index, walk.config)
    {
        let entry = if same_frame_script {
            execution
        } else {
            InterpreterExecution::Possible.within(execution)
        };
        let span = concatenated_span(seg, index);
        let frame = NestedFrame::of(registry, name, seg, span, walk.frame.as_ref());
        collect_nested_script_segments(&walk.within(frame), &script, out, depth, entry);
        return;
    }
    if call_known {
        collect_unbraced_scripts(walk, name, seg, args, out, depth, execution);
    }
    let default_execution = if same_frame_script && concat_index.is_none() {
        InterpreterExecution::Definite
    } else {
        InterpreterExecution::Possible
    };
    let plan = call_known
        .then(|| registry.clause_plan(name, args))
        .flatten();
    let effects = interpreter_body_execution(
        plan.as_ref(),
        args,
        seg.arg_tokens(),
        seg.arg_single_token(),
    );
    let case_list = case_list_argument(registry, name, args);
    for (index, text, token) in written_body_arguments(registry, name, args, seg.arg_tokens()) {
        if appends_list_words(registry, name, args, index) {
            continue;
        }
        if let Some((case, list_index)) = case_list
            && list_index == index
        {
            let list = walk
                .syntax
                .case_list(walk.sm, text, token, &case, walk.config);
            let selected = if call_known && list.exact {
                case_list_selection(registry, name, seg, args, list_index, &list, walk.config)
            } else {
                None
            };
            for (arm_index, (_, arm)) in list.clauses.iter().enumerate() {
                if let Some(arm_token) = case_script_token(&case, arm) {
                    let arm_execution = match selected
                        .as_ref()
                        .map(|selection| selection.fact.bodies.as_slice())
                    {
                        Some([Some(chosen)]) if *chosen == arm_index => {
                            InterpreterExecution::Definite
                        }
                        Some([_]) => InterpreterExecution::Skipped,
                        _ => InterpreterExecution::Possible,
                    };
                    collect_nested_script(
                        walk,
                        arm_token,
                        out,
                        depth,
                        arm_execution.within(execution),
                    );
                }
            }
        } else {
            let entry = effects.get(&index).copied().unwrap_or(default_execution);
            let timing = registry.script_timing_with_reachability(
                name,
                args,
                index,
                registry.own_surface_query(),
            );
            let body = script_entry_execution(timing, entry).within(execution);
            let frame = NestedFrame::of(registry, name, seg, token.span, walk.frame.as_ref());
            collect_nested_script(&walk.within(frame), token, out, depth, body);
        }
    }
}

/// The commands of the scripts among the body arguments that are one bare word
/// or built with `list`, where no other word joins the script.
fn collect_unbraced_scripts(
    walk: &NestedWalk<'_, '_>,
    name: &str,
    seg: &SegmentedCommand,
    args: &[&str],
    out: &mut Vec<NestedCommand>,
    depth: u32,
    execution: InterpreterExecution,
) {
    let Some(registry) = walk.registry else {
        return;
    };
    let wraps = registry
        .invocation_traits(name, args, None)
        .contains(tcl_registry::Traits::WRAPS_COMMAND_PREFIX);
    if wraps || MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    let joined = concatenating_body_index(registry, name, args).is_some();
    for index in registry.arg_indices_for_role(name, args, ArgRole::Body) {
        let (Some(&token), Some(&text)) = (seg.arg_tokens().get(index), args.get(index)) else {
            continue;
        };
        if joined || appends_list_words(registry, name, args, index) {
            continue;
        }
        let Some(command) = unbraced_script_command(registry, token, text) else {
            continue;
        };
        let frame = script_frame_span(Some(registry), token, text)
            .and_then(|span| NestedFrame::of(registry, name, seg, span, walk.frame.as_ref()));
        let walk = walk.within(frame);
        if let Some(name) = nested_registry_head(&command, walk.bindings)
            && !definition_handler_owns_body(registry, name)
        {
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            if command.expand_word.is_none()
                && !interp_handler_owns_nested_body(registry, name, &args)
            {
                collect_unbraced_scripts(&walk, name, &command, &args, out, depth + 1, execution);
            }
        }
        out.push(NestedCommand {
            segment: command,
            region: NestedCommandRegion::UnbracedScript,
            execution,
            frame: walk.frame.clone(),
        });
    }
}

fn unbraced_script_command(
    registry: &CommandRegistry,
    token: Token,
    text: &str,
) -> Option<SegmentedCommand> {
    let Some(name) = one_word_script(text, token) else {
        return crate::script_arg::list_quoted_script_command(registry, token, text);
    };
    Some(SegmentedCommand {
        span: token.span,
        argv: vec![token],
        texts: vec![name.to_owned()],
        single_token_word: vec![true],
        word_fragments: vec![Vec::new()],
        all_tokens: vec![token],
        is_partial: false,
        partial_delimiter: None,
        expand_word: None,
        preceding_comment: None,
    })
}

fn nested_registry_head<'a>(
    seg: &'a SegmentedCommand,
    bindings: Option<&'a crate::realm::CommandBindingRealm>,
) -> Option<&'a str> {
    let head = seg.argv.first()?;
    let written = seg.name();
    let resolved = bindings.map_or(written, |realm| {
        realm.head_words(written, head.span.start()).resolved
    });
    (!resolved.is_empty()).then_some(resolved)
}

fn case_list_selection(
    registry: &CommandRegistry,
    name: &str,
    seg: &SegmentedCommand,
    args: &[&str],
    list_index: usize,
    list: &CaseListClauses,
    config: LexerConfig,
) -> Option<LiteralSelection> {
    use std::borrow::Cow;
    use tcl_syntax::word_rules::WordValueRules;

    let rules = WordValueRules::from_config(&config);
    let quoted = crate::lowering::structured::quoted_word_flags(seg.arg_tokens(), args.len());
    let words: Vec<_> = args
        .iter()
        .zip(seg.arg_tokens())
        .zip(seg.arg_single_token())
        .zip(quoted)
        .enumerate()
        .map(
            |(index, (((&word, token), &single), quoted))| match token.kind {
                TokenType::Str if single && index == list_index => {
                    (Cow::Borrowed(word), WordForm::Braced)
                }
                TokenType::Str if single => (rules.collapse_braced_word(word), WordForm::Braced),
                TokenType::Esc if single && !word.contains(['$', '[', '\\']) => (
                    Cow::Borrowed(word),
                    if quoted {
                        WordForm::Quoted
                    } else {
                        WordForm::Bare
                    },
                ),
                _ => (Cow::Borrowed(word), WordForm::Unproven),
            },
        )
        .collect();
    let words: Vec<_> = words
        .iter()
        .map(|(word, form)| (word.as_ref(), *form))
        .collect();
    let elements: Vec<_> = list
        .clauses
        .iter()
        .flat_map(|((pattern, _), (body, _))| [pattern.as_str(), body.as_str()])
        .collect();
    literal_selection_with_list(registry, name, &words, None, (list_index, &elements))
}

fn collect_nested_script(
    walk: &NestedWalk<'_, '_>,
    token: Token,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    execution: InterpreterExecution,
) {
    let segments = walk.syntax.segments(walk.sm, token, walk.config);
    collect_nested_script_segments(walk, &segments, out, depth, execution);
}

fn collect_nested_script_segments(
    walk: &NestedWalk<'_, '_>,
    segments: &[SegmentedCommand],
    out: &mut Vec<NestedCommand>,
    depth: u32,
    mut execution: InterpreterExecution,
) {
    for inner in segments.iter().cloned() {
        collect_nested_segment(
            walk,
            inner,
            out,
            depth,
            NestedCommandRegion::ScriptArgument,
            execution,
        );
        execution = execution.after_predecessor();
    }
}

/// Collect substitutions in source order for diagnostics and mark any
/// operand the expression cannot evaluate as skipped for execution hooks.
fn collect_nested_expression_segments(
    walk: &NestedWalk<'_, '_>,
    expr: Token,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    execution: InterpreterExecution,
) {
    if !matches!(expr.kind, TokenType::Str | TokenType::ExprSugar) {
        return;
    }
    let source = walk.sm.token_text(expr);
    if !source.contains('[') {
        return;
    }
    let execution = execution.within(InterpreterExecution::Possible);
    let base = expr.span.start() + u32::from(expr.content_offset);
    let reachable = reachable_substitution_operands(walk.registry, source);
    if let Some(tokens) =
        crate::ir_helpers::expression_substitution_tokens(source, base, walk.registry, walk.config)
    {
        collect_nested_expression_tokens(
            walk,
            &tokens,
            base,
            reachable.as_deref(),
            out,
            depth,
            execution,
        );
        return;
    }
    for segment in walk.syntax.segments(walk.sm, expr, walk.config).iter() {
        collect_nested_expression_tokens(
            walk,
            &segment.all_tokens,
            base,
            reachable.as_deref(),
            out,
            depth,
            execution,
        );
    }
}

fn collect_nested_expression_tokens(
    walk: &NestedWalk<'_, '_>,
    tokens: &[Token],
    base: u32,
    reachable: Option<&[std::ops::Range<u32>]>,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    execution: InterpreterExecution,
) {
    for &token in tokens {
        if !matches!(token.kind, TokenType::Cmd | TokenType::Var) {
            continue;
        }
        let skipped = token
            .span
            .start()
            .checked_sub(base)
            .zip(reachable)
            .is_some_and(|(offset, spans)| {
                let index = spans.partition_point(|span| span.end <= offset);
                !spans.get(index).is_some_and(|span| span.contains(&offset))
            });
        let next = if skipped {
            InterpreterExecution::Skipped
        } else {
            execution
        };
        collect_nested_word_token(
            walk,
            token,
            out,
            depth,
            NestedCommandRegion::Expression,
            next,
        );
    }
}

fn reachable_substitution_operands(
    registry: Option<&CommandRegistry>,
    source: &str,
) -> Option<Vec<std::ops::Range<u32>>> {
    use crate::expr_ast::ExprNode;
    use crate::tcl_expr_eval::FoldPolicy;

    let policy = registry.map_or_else(FoldPolicy::default, FoldPolicy::from_registry);
    let parsed = crate::parse_expr_for_profile(source, policy.dialect);
    let mut spans = Vec::new();
    let mut complete = true;
    crate::var_refs::visit_expression_operands(&parsed, policy, &mut |node, _| match node {
        ExprNode::Command { start, end, .. }
        | ExprNode::Var { start, end, .. }
        | ExprNode::String { start, end, .. } => spans.push(*start..*end),
        ExprNode::Literal { .. } => {}
        _ => complete = false,
    });
    complete.then_some(spans)
}

#[cfg(test)]
fn collect_segment_recursive(
    sm: &SourceMap<'_>,
    registry: Option<&CommandRegistry>,
    seg: SegmentedCommand,
    config: LexerConfig,
    out: &mut Vec<NestedCommand>,
    depth: u32,
    region: NestedCommandRegion,
) {
    let syntax = NestedSyntax::default();
    let walk = NestedWalk {
        sm,
        registry,
        config,
        syntax: &syntax,
        bindings: None,
        frame: None,
    };
    collect_nested_segment(
        &walk,
        seg,
        out,
        depth,
        region,
        InterpreterExecution::Definite,
    );
}

/// The interpreter handler walks the eval body with its execution scope.
fn interp_handler_owns_nested_body(registry: &CommandRegistry, name: &str, args: &[&str]) -> bool {
    args.len() >= 3
        && registry
            .resolve_call(name, args, None)
            .and_then(|call| call.analyser_hook)
            == Some(tcl_registry::hooks::AnalyserHookId::InterpEval)
}

/// Whether the nested dispatch routes `name` through a real definition
/// handler (`handle_proc_command` / the class-definer handlers), which owns
/// its body walk — the generic collector must not also descend that body as
/// a plain script.  Registry-driven: a `definition_body` grammar (class
/// definers, `oo::define`) or the `DEFINES_PROCEDURE` trait (`proc`).
fn definition_handler_owns_body(registry: &CommandRegistry, name: &str) -> bool {
    registry.get(name).is_some_and(|spec| {
        spec.definition_body.is_some()
            || spec
                .traits
                .contains(tcl_registry::Traits::DEFINES_PROCEDURE)
    })
}

/// Drop from `body_indices` the words a `{*}` keeps from being one script.
///
/// An expanded word is a list of words, not a script, unless the command joins
/// its words (`SCRIPT_CONCATENATES_ARGS`). After one, positions are unknown:
/// a bare word may be a clause keyword, so only a braced word still counts.
fn retain_script_words(
    registry: &CommandRegistry,
    name: &str,
    expanded: &[bool],
    tokens: &[Token],
    body_indices: &mut Vec<usize>,
) {
    let Some(first) = expanded.iter().position(|&expand| expand) else {
        return;
    };
    let joins = registry.get(name).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
    });
    if joins {
        return;
    }
    body_indices.retain(|&index| {
        index < first
            || (expanded.get(index) != Some(&true)
                && tokens
                    .get(index)
                    .is_some_and(|token| token.kind == TokenType::Str))
    });
}

/// Whether a `Tcl_ConcatObj` eval-family call (`SCRIPT_CONCATENATES_ARGS`)
/// builds its script from the first body word and every word after it.
fn script_concatenates(
    registry: &CommandRegistry,
    name: &str,
    body_indices: &[usize],
    argc: usize,
) -> bool {
    body_indices.first().is_some_and(|&first| {
        first + 1 < argc
            && registry.get(name).is_some_and(|spec| {
                spec.traits
                    .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
            })
    })
}

fn concatenating_body_index(
    registry: &CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<usize> {
    use tcl_registry::Traits;

    let traits = registry.invocation_traits(name, args, registry.own_surface_query());
    if args.len() < 2
        || !traits.contains(Traits::SCRIPT_CONCATENATES_ARGS)
        || traits.contains(Traits::SCRIPT_APPENDS_LIST_ARGS)
    {
        return None;
    }
    let indices = registry.arg_indices_for_role(name, args, ArgRole::Body);
    let first = *indices.first()?;
    (first + 1 < args.len()).then_some(first)
}

/// Registry-owned case-list layout for the generic nested-command walker.
fn case_list_argument(
    registry: &CommandRegistry,
    name: &str,
    args: &[&str],
) -> Option<(CaseListSpec, usize)> {
    let (case, invocation) = registry.case_invocation(name, args, registry.own_surface_query())?;
    Some((case, invocation.clause_list_index?))
}

fn case_script_token(case: &CaseListSpec, (text, token): &(String, Token)) -> Option<Token> {
    (case.fallthrough_body != Some(text.as_str()) && token.kind == TokenType::Str).then_some(*token)
}

/// Walk `text` looking for ``[cmd args...]`` command
/// substitutions and return the head name + the offset of the
/// head's first byte within `text` for each substitution found.
/// Nested substitutions are reported in depth-first order
/// (outer first, then inner).  Braced regions are skipped
/// opaquely; backslash-escaped ``\\[`` / ``\\]`` are skipped.
///
/// Returns ``(name, byte_offset_in_text)`` pairs.  The caller
/// adds the enclosing token's source-span start to obtain an
/// absolute offset.
pub(crate) fn scan_nested_command_heads(text: &str) -> Vec<(String, u32)> {
    // Entry point: the outermost word's raw text is bracket-nesting depth 0
    // (the recursion cap lives in [`scan_nested_command_heads_at`]).
    scan_nested_command_heads_at(text, 0)
}

fn scan_nested_command_heads_at(text: &str, rec_depth: u32) -> Vec<(String, u32)> {
    // Native-stack safety net: this self-recurses once per
    // nested `[…]` substitution inside a single word's raw text — a genuinely
    // unbounded axis. Past the cap, return what's been found so far: nested
    // heads buried deeper than the cap go unreported, never a crash.
    // (`rec_depth` is named apart from the local `[`/`{`-matching `depth`
    // counters below, which track bracket balance, not native recursion.)
    if MAX_BRACKET_TEXT_DEPTH.exceeded(rec_depth) {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                // Skip braced region opaquely.
                let mut depth = 1i32;
                i += 1;
                while i < bytes.len() && depth > 0 {
                    match bytes[i] {
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        b'\\' if i + 1 < bytes.len() => i += 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            b'[' => {
                // Find the matching closing ``]`` honouring
                // nesting + backslash escapes.
                let inner_start = i + 1;
                let mut depth = 1i32;
                let mut j = inner_start;
                while j < bytes.len() && depth > 0 {
                    match bytes[j] {
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        b'\\' if j + 1 < bytes.len() => j += 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    j += 1;
                }
                if depth == 0 && j < bytes.len() {
                    let inner = &text[inner_start..j];
                    let inner_start_u32 = u32::try_from(inner_start)
                        .expect("byte offset fits in u32 for in-memory source");
                    if let Some((name, head_offset_in_inner)) = first_command_head(inner) {
                        let abs_offset = inner_start_u32
                            + u32::try_from(head_offset_in_inner)
                                .expect("inner offset fits in u32 for in-memory source");
                        out.push((name.to_string(), abs_offset));
                    }
                    // Recurse into the inner text — nested ``[...]``
                    // substitutions inside this one also produce
                    // invocations.
                    for (name, off_in_inner) in scan_nested_command_heads_at(inner, rec_depth + 1) {
                        out.push((name, inner_start_u32 + off_in_inner));
                    }
                    i = j + 1;
                } else {
                    i += 1;
                }
            }
            b'\\' if i + 1 < bytes.len() => i += 2,
            _ => i += 1,
        }
    }
    out
}

/// The argument count a call site advertises for cross-file arity checking.
///
/// A `{*}`-expanded argument makes the runtime count unknown, so the answer
/// is `None` and arity checking skips conservatively.
fn call_arg_count(args: &[String], arg_expand_in: &[bool]) -> Option<usize> {
    if arg_expand_in.iter().skip(1).copied().any(|e| e) {
        None
    } else {
        Some(args.len())
    }
}

/// Find the first command-head token in `text` (skipping
/// leading whitespace and comments) and return its ``(name,
/// offset)`` pair.  Conservative — any non-bareword leading
/// token returns ``None``.
fn first_command_head(text: &str) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' || c == b';' {
            i += 1;
            continue;
        }
        // Skip comment lines if at the start of a logical command.
        if c == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        break;
    }
    if i >= bytes.len() {
        return None;
    }
    let start = i;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b' '
            || c == b'\t'
            || c == b'\n'
            || c == b'\r'
            || c == b';'
            || c == b'['
            || c == b']'
        {
            break;
        }
        i += 1;
    }
    if i == start {
        return None;
    }
    let head = &text[start..i];
    // Reject heads that look like substitution / quoting markers
    // (``$foo``, ``"abc"``, ``{...}``) — these aren't command
    // names.
    if head.starts_with('$') || head.starts_with('"') || head.starts_with('{') {
        return None;
    }
    Some((head, start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::{Span, TokenType};

    /// The dispatch-level replacement for the retired per-handler
    /// name-guard tests (`handle_set_wrong_command_no_op` and
    /// friends): an unstamped or `::`-qualified head resolves no
    /// [`tcl_registry::hooks::AnalyserHookId`], so no handler runs at
    /// all, while stamped heads resolve their family — including the
    /// subcommand-level stamps.  Runs on a bare
    /// `Analyser::new()`, which also exercises the shared
    /// [`fallback_registry`] path the unit harnesses rely on.
    /// `if {1} { if {1} { ... } }`, `depth` levels deep, wrapped in a `proc`
    /// body.
    fn nested_if_source(depth: u32) -> String {
        let mut source = String::from("proc deepnest {} {\n");
        for _ in 0..depth {
            source.push_str("if {1} {\n");
        }
        for _ in 0..depth {
            source.push_str("}\n");
        }
        source.push_str("}\n");
        source
    }

    /// Run `analyse` on a dedicated thread with a generous stack.
    ///
    /// `cargo test` runs each `#[test]` on its own thread with the platform
    /// default stack size (~2 MiB on Linux) — the same undersized budget
    /// that a deep walk overflows (Tokio's default
    /// worker-thread stack is the same size). A test that walks source
    /// nested past [`MAX_BODY_DEPTH`] needs the same generous, explicit
    /// stack production code now gets via `tokio::runtime::Builder::
    /// thread_stack_size` (`tcl-lsp-server`/`tcl-mcp`) and `std::thread::
    /// Builder::stack_size` (the `tcl` CLI) — otherwise the test harness
    /// itself hits the bug this suite exists to catch.
    fn analyse_on_big_stack(source: String, dialect: &str) -> super::super::types::AnalysisResult {
        let dialect = dialect.to_owned();
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || Analyser::new().analyse(&source, &dialect))
            .expect("spawn big-stack test thread")
            .join()
            .expect("analyse on big-stack thread panicked")
    }

    #[test]
    fn depth_exactly_at_cap_emits_no_e207() {
        // The wrapping `proc` body is itself one level of `body_depth`, so
        // `MAX_BODY_DEPTH - 1` nested `if`s is what brings body_depth to
        // exactly `MAX_BODY_DEPTH`.
        let source = nested_if_source(MAX_BODY_DEPTH.0 - 1);
        let res = analyse_on_big_stack(source, "tcl9.0");
        assert!(
            !res.diagnostics.iter().any(|d| d.code == DiagCode::E207),
            "depth == MAX_BODY_DEPTH must not trip the cap: {:?}",
            res.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn depth_one_past_cap_emits_e207_exactly_once() {
        let source = nested_if_source(MAX_BODY_DEPTH.0);
        let res = analyse_on_big_stack(source, "tcl9.0");
        let e207_count = res
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::E207)
            .count();
        assert_eq!(
            e207_count, 1,
            "depth == MAX_BODY_DEPTH + 1 must trip the cap exactly once, got {e207_count}"
        );
    }

    #[test]
    fn depth_far_past_cap_still_emits_e207_exactly_once() {
        // Not flooded: the cap trips at the same nesting level every time
        // (once body_depth cannot go higher), so it must still be exactly
        // one diagnostic at 2000 levels, not one per level past the cap.
        let source = nested_if_source(2000);
        let res = analyse_on_big_stack(source, "tcl9.0");
        let e207_count = res
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::E207)
            .count();
        assert_eq!(
            e207_count, 1,
            "2000 levels must still trip the cap exactly once, got {e207_count}"
        );
    }

    #[test]
    fn shallow_nesting_never_emits_e207() {
        // False-positive guard: ordinary, hand-written nesting must never
        // draw E207.
        let source = nested_if_source(10);
        let mut a = Analyser::new();
        let res = a.analyse(&source, "tcl9.0");
        assert!(
            !res.diagnostics.iter().any(|d| d.code == DiagCode::E207),
            "shallow nesting must never emit E207: {:?}",
            res.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn resolve_analyser_hook_uses_registry_rooted_resolution() {
        use tcl_registry::hooks::AnalyserHookId as H;
        let a = Analyser::new();
        let args = |words: &[&str]| words.iter().map(ToString::to_string).collect::<Vec<_>>();

        // Unstamped head: no handler family.
        assert_eq!(a.resolve_analyser_hook("puts", &args(&["hi"])), None);
        // Command-level stamp.
        assert_eq!(
            a.resolve_analyser_hook("proc", &args(&["p", "a", "b"])),
            Some(H::Proc)
        );
        // Subcommand-level stamps pick the family per subcommand word…
        assert_eq!(
            a.resolve_analyser_hook("namespace", &args(&["eval", "ns", "{}"])),
            Some(H::NamespaceEval)
        );
        assert_eq!(
            a.resolve_analyser_hook("namespace", &args(&["import", "::t::*"])),
            Some(H::NamespaceImport)
        );
        // …and an unstamped subcommand of a stamped command resolves
        // nothing (`namespace which`, `dict set`).
        assert_eq!(
            a.resolve_analyser_hook("namespace", &args(&["which", "x"])),
            None
        );
        assert_eq!(
            a.resolve_analyser_hook("dict", &args(&["set", "d", "k", "v"])),
            None
        );
        assert_eq!(
            a.resolve_analyser_hook("dict", &args(&["with", "$d", "{}"])),
            Some(H::DictWith)
        );
        // A namespaced registry spelling and its rooted form resolve
        // identically through the registry owner.
        assert_eq!(
            a.resolve_analyser_hook("tcl::OptProc", &args(&["p", "{a}", "{}"])),
            Some(H::OptProc)
        );
        assert_eq!(
            a.resolve_analyser_hook("::tcl::OptProc", &args(&["p", "{a}", "{}"])),
            Some(H::OptProc)
        );
        // Rootable global commands have the same exact binding and hook with
        // or without their explicit global qualifier.
        assert_eq!(
            a.resolve_analyser_hook("::proc", &args(&["p", "a", "b"])),
            Some(H::Proc)
        );
        assert_eq!(
            a.resolve_analyser_hook("set", &args(&["name", "value"])),
            a.resolve_analyser_hook("::set", &args(&["name", "value"]))
        );
    }

    /// A Tk widget constructor is syntactically identical to a tcllib
    /// naming factory (`struct::graph g`) — a bareword `ttk::treeview .t`
    /// must bind `.t` in `instance_classes`/`created_instance_commands`
    /// through the existing, already-generic `record_registry_factory_instance`
    /// with no new analyser code, once the registry declares
    /// `creates_instance_at`/`object_class`.
    #[test]
    fn bareword_widget_constructor_binds_instance_class() {
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("ttk::treeview .t\n.t instate {selected} {}\n", "tcl8.6");
        assert_eq!(
            res.instance_classes.get(".t").map(String::as_str),
            Some("ttk::treeview"),
            "instance_classes: {:?}",
            res.instance_classes
        );
        assert!(
            res.created_instance_commands.contains(".t"),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    /// The `set w [ctor .path]` return-value-capture shape resolves through
    /// the existing, already-generic `registry_factory_class_from_subst` —
    /// again no new analyser code needed once the registry data lands.
    #[test]
    fn var_captured_widget_constructor_binds_instance_class() {
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("set lb [listbox .l]\n$lb curselection\n", "tcl8.6");
        assert_eq!(
            res.instance_classes.get("lb").map(String::as_str),
            Some("listbox"),
            "instance_classes: {:?}",
            res.instance_classes
        );
    }

    /// A plain widget with no modelled subcommands (`button`) still binds
    /// an instance class (useful for definition/references/W123
    /// suppression) even though it has no `object_class` to dispatch
    /// methods against.
    #[test]
    fn simple_widget_without_subcommands_still_binds_instance_class() {
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("button .b -text hi\n", "tcl8.6");
        assert_eq!(
            res.instance_classes.get(".b").map(String::as_str),
            Some("button"),
            "instance_classes: {:?}",
            res.instance_classes
        );
    }

    #[test]
    fn constructor_substitution_binds_names_by_tcl_word_boundaries() {
        // `;` ends the command and braces quote the word: the bound command
        // is `::pet`, never `::pet;` or `::{pet}`.
        for src in [
            "oo::class create C {method m {} {}}\nset o [C create pet; set t pet]\n",
            "oo::class create C {method m {} {}}\nset o [C create {pet}]\n",
        ] {
            let mut a = super::super::state::Analyser::new();
            let res = a.analyse(src, "tcl8.6");
            let names: Vec<&str> = res
                .instance_command_bindings
                .iter()
                .map(|b| b.qualified_name.as_str())
                .collect();
            assert_eq!(names, ["::pet"], "{src}");
        }
    }

    #[test]
    fn object_copy_in_a_proc_survives_per_item_analysis() {
        let src =
            "oo::class create C {method m {} {}}\nproc f {} { oo::copy C D; D create x; x m }\n";
        let whole = super::super::state::Analyser::new().analyse(src, "tcl8.6");
        let per_item = super::super::state::Analyser::new().analyse_per_item(src, "tcl8.6");
        for res in [&whole, &per_item] {
            assert!(
                res.object_copies.contains_key("::D"),
                "{:?}",
                res.object_copies
            );
            assert_eq!(
                res.instance_classes.get("x").map(String::as_str),
                Some("::C"),
                "{:?}",
                res.instance_classes
            );
        }
        assert_eq!(whole.object_copies, per_item.object_copies);
    }

    #[test]
    fn interp_create_safe_with_literal_name_registers_the_command() {
        // TP (corpus shape: docstrip_util.tcl): `interp create -safe NAME`
        // (or `-- NAME`) must skip the leading option words before reading
        // `defines_command_at`'s fixed index — reading it straight into the
        // raw sub-args lands on `-safe` itself, records nothing because it
        // starts with `-`, and leaves every later literal call to `NAME` a
        // false-positive W123.
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("interp create -safe sandbox\n", "tcl9.0");
        assert!(
            res.created_instance_commands.contains("sandbox"),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    #[test]
    fn interp_create_double_dash_with_literal_name_registers_the_command() {
        // TP — the `--` option-terminator form of the same idiom.
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("interp create -- sandbox\n", "tcl9.0");
        assert!(
            res.created_instance_commands.contains("sandbox"),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    #[test]
    fn interp_create_double_dash_with_option_shaped_literal_name_registers_the_command() {
        // TP: `leading_option_word_count` must not match option-shaped words
        // *after* a `--` terminator, so `interp create -- -safe` (which real
        // `tclsh9.0` accepts and names the child interpreter literally
        // `-safe` — verified empirically: `interp create -- -safe` then
        // `info commands -safe` lists it) wrongly consumed `-safe` too,
        // as if it were the `-safe` flag rather than the positional name.
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("interp create -- -safe\n", "tcl9.0");
        assert!(
            res.created_instance_commands.contains("-safe"),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    #[test]
    fn interp_create_safe_and_double_dash_with_literal_name_registers_the_command() {
        // TP — both option words stacked (`-safe --`), each consumed once.
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("interp create -safe -- sandbox\n", "tcl9.0");
        assert!(
            res.created_instance_commands.contains("sandbox"),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    #[test]
    fn interp_create_with_no_flags_still_registers_the_command() {
        // FN guard — the pre-existing, always-worked shape (`interp create
        // NAME`, no leading options at all) must not regress: with an empty
        // leading-option skip, `idx` must land exactly where it always did.
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("interp create sandbox\n", "tcl9.0");
        assert!(
            res.created_instance_commands.contains("sandbox"),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    #[test]
    fn interp_create_safe_with_literal_name_suppresses_w123_on_later_call() {
        // TP — the user-visible symptom: with the name unrecorded, every
        // literal call to the interpreter's own object command raises a
        // false-positive W123 "unknown command".
        let src = "interp create -safe sandbox\nsandbox eval {set x 1}\n";
        assert!(
            !has_code(src, "tcl9.0", "W123"),
            "a literal call to a `interp create -safe`-created name must \
             not raise W123: {:?}",
            diag_codes(src, "tcl9.0")
        );
    }

    #[test]
    fn interp_create_with_no_name_records_nothing() {
        // TN — a missing name auto-generates one at run time; there is no
        // literal text to record, and the (former) `-safe`-as-name misread
        // must not resurface as some other spurious entry.
        let mut a = super::super::state::Analyser::new();
        let res = a.analyse("interp create -safe\n", "tcl9.0");
        assert!(
            res.created_instance_commands.is_empty(),
            "created_instance_commands: {:?}",
            res.created_instance_commands
        );
    }

    #[test]
    fn scan_nested_command_heads_simple() {
        let out = scan_nested_command_heads("[helper $x]");
        assert_eq!(out, vec![("helper".to_string(), 1)]);
    }

    #[test]
    fn scan_nested_command_heads_nested() {
        // [outer [inner $x]]
        let out = scan_nested_command_heads("[outer [inner $x]]");
        assert_eq!(
            out,
            vec![("outer".to_string(), 1), ("inner".to_string(), 8)]
        );
    }

    /// Depth coverage: `scan_nested_command_heads` self-recurses once per
    /// nested `[…]` substitution inside a single word's raw text, and
    /// `collect_segment_recursive` / `collect_substitution_segments` mutually
    /// recurse the same way. Both axes are unbounded without their own caps,
    /// independent of the statement-tree `MAX_BODY_DEPTH` cap, and overflow the
    /// native stack (SIGABRT) in the low thousands of levels on a 2 MiB
    /// thread. 3000 is past that crash range and past `MAX_BRACKET_TEXT_DEPTH`
    /// (256); the assertion is that each returns.
    #[test]
    fn deeply_nested_command_head_scans_survive() {
        // `[a [a [a … [a x] … ]]]` nested bracket substitutions drive the
        // direct Tier 1B text scanner.
        let mut brackets = "x".to_owned();
        for _ in 0..3000 {
            brackets = format!("[a {brackets}]");
        }
        let _ = scan_nested_command_heads(&brackets);

        // `a [a [a … [x] … ]]` — each level is a literal-headed command whose
        // argument holds the next `[…]` substitution — drives the
        // `collect_segment_recursive` / `collect_substitution_segments` mutual
        // recursion directly (isolated from the full analyser pipeline).
        let mut nested = "x".to_owned();
        for _ in 0..3000 {
            nested = format!("a [{nested}]");
        }
        let config = LexerConfig::for_dialect("tcl8.6");
        let sm = SourceMap::new(&nested);
        let reg = CommandRegistry::build_default();
        let mut out = Vec::new();
        for seg in crate::segmenter::segment_commands_with_offset_and_config(&nested, 0, config) {
            collect_segment_recursive(
                &sm,
                Some(&reg),
                seg,
                config,
                &mut out,
                0,
                NestedCommandRegion::Substitution,
            );
        }
    }

    /// Tcl 8.4.20 through 9.1.0 read `$a:b` as `$a` then text `:b`, so that
    /// head is no pure class-variable reference; `$ns::c` is one name.
    #[test]
    fn class_var_head_is_one_whole_bare_reference() {
        let config = LexerConfig::default();
        assert_eq!(
            class_var_head_constructor_subst("[$ns::c new]", config),
            Some(("ns::c".to_owned(), "new".to_owned(), 1))
        );
        assert_eq!(class_var_head_constructor_subst("[$a:b new]", config), None);
        assert_eq!(class_var_head_constructor_subst("[${c} new]", config), None);
        assert_eq!(
            class_var_head_constructor_subst("[$c(i) new]", config),
            None
        );
    }

    #[test]
    fn scan_nested_command_heads_inside_quoted_string() {
        // "got [count $items]" — quotes don't interfere with [
        // ``count`` starts at byte 6 (after ``"got [``).
        let out = scan_nested_command_heads("\"got [count $items]\"");
        assert_eq!(out, vec![("count".to_string(), 6)]);
    }

    #[test]
    fn scan_nested_command_heads_skips_braced_regions() {
        // Braced regions are opaque — `[` inside `{...}` doesn't count.
        // ``real`` starts at byte 15 (after ``{[not_a_cmd]} [``).
        let out = scan_nested_command_heads("{[not_a_cmd]} [real]");
        assert_eq!(out, vec![("real".to_string(), 15)]);
    }

    #[test]
    fn scan_nested_command_heads_skips_backslash_escape() {
        // \[foo\] is a literal pair, not a substitution.
        // ``bar`` starts at byte 9 (after ``\\[foo\\] [``).
        let out = scan_nested_command_heads("\\[foo\\] [bar]");
        assert_eq!(out, vec![("bar".to_string(), 9)]);
    }

    #[test]
    fn scan_nested_command_heads_no_match_for_pure_var_head() {
        // [$cmd args] — head is a variable substitution, not a name
        let out = scan_nested_command_heads("[$cmd args]");
        assert!(out.is_empty());
    }

    #[test]
    fn scan_nested_command_heads_no_match_for_unclosed() {
        // Unclosed [ — returns nothing (recovery is segmenter's job)
        let out = scan_nested_command_heads("[lindex $x 0");
        assert!(out.is_empty());
    }

    #[test]
    fn scan_nested_command_heads_two_independent_substs() {
        // [a $x] [b $y]
        let out = scan_nested_command_heads("[a $x] [b $y]");
        assert_eq!(out, vec![("a".to_string(), 1), ("b".to_string(), 8)]);
    }

    fn esc_tok(span: Span) -> Token {
        Token::new(TokenType::Esc, span)
    }

    fn str_tok(span: Span) -> Token {
        Token {
            kind: TokenType::Str,
            span,
            content_offset: 1,
            in_quote: false,
        }
    }

    fn span(start: u32, end: u32) -> Span {
        Span::new(start, end)
    }

    #[test]
    fn process_set_defines_variable() {
        let mut a = Analyser::new();
        a.process_command(
            &["set".to_string(), "x".to_string(), "1".to_string()],
            &[
                esc_tok(span(0, 3)),
                esc_tok(span(4, 5)),
                esc_tok(span(6, 7)),
            ],
            &[true, true, true],
            &[],
            &[],
            &[],
        );
        assert!(a.result.global_scope.variables.contains_key("x"));
    }

    #[test]
    fn process_proc_records_at_global() {
        let mut a = Analyser::new();
        a.process_command(
            &[
                "proc".to_string(),
                "foo".to_string(),
                "a b".to_string(),
                "set x $a".to_string(),
            ],
            &[
                esc_tok(span(0, 4)),
                esc_tok(span(5, 8)),
                esc_tok(span(9, 14)),
                str_tok(span(15, 25)),
            ],
            &[true, true, true, true],
            &[],
            &[],
            &[],
        );
        assert!(a.result.all_procs.contains_key("::foo"));
    }

    #[test]
    fn process_namespace_eval_opens_scope() {
        let mut a = Analyser::new();
        a.process_command(
            &[
                "namespace".to_string(),
                "eval".to_string(),
                "ns1".to_string(),
                String::new(),
            ],
            &[
                esc_tok(span(0, 9)),
                esc_tok(span(10, 14)),
                esc_tok(span(15, 18)),
                str_tok(span(19, 21)),
            ],
            &[true, true, true, true],
            &[],
            &[],
            &[],
        );
        assert_eq!(a.result.global_scope.children.len(), 1);
        assert_eq!(a.result.global_scope.children[0].name, "ns1");
    }

    #[test]
    fn process_foreach_defines_loop_var() {
        let mut a = Analyser::new();
        a.process_command(
            &[
                "foreach".to_string(),
                "i".to_string(),
                "{1 2 3}".to_string(),
                "puts $i".to_string(),
            ],
            &[
                esc_tok(span(0, 7)),
                esc_tok(span(8, 9)),
                str_tok(span(10, 17)),
                str_tok(span(18, 28)),
            ],
            &[true, true, true, true],
            &[],
            &[],
            &[],
        );
        assert!(a.result.global_scope.variables.contains_key("i"));
    }

    #[test]
    fn process_global_defines_each_name() {
        let mut a = Analyser::new();
        a.process_command(
            &["global".to_string(), "x".to_string(), "y".to_string()],
            &[
                esc_tok(span(0, 6)),
                esc_tok(span(7, 8)),
                esc_tok(span(9, 10)),
            ],
            &[true, true, true],
            &[],
            &[],
            &[],
        );
        assert!(a.result.global_scope.variables.contains_key("x"));
        assert!(a.result.global_scope.variables.contains_key("y"));
    }

    #[test]
    fn process_unknown_command_silently_no_op() {
        let mut a = Analyser::new();
        a.process_command(
            &["my_unknown_command".to_string(), "arg".to_string()],
            &[esc_tok(span(0, 18)), esc_tok(span(19, 22))],
            &[true, true],
            &[],
            &[],
            &[],
        );
        // No handler matched; no procs, vars, classes, or aliases
        // recorded.
        assert!(a.result.all_procs.is_empty());
        assert!(a.result.global_scope.variables.is_empty());
    }

    #[test]
    fn process_empty_argv_is_no_op() {
        let mut a = Analyser::new();
        a.process_command(&[], &[], &[], &[], &[], &[]);
        // No panic, no state mutation.
    }

    #[test]
    fn process_interp_alias_records_target() {
        let mut a = Analyser::new();
        // The handler reads the registry's one command-table transition
        // vocabulary, so a bare harness has to carry a registry the way a
        // real walk does.
        a.registry = Some(std::sync::Arc::clone(
            tcl_registry::model::ingress::static_context_for("tcl").commands(),
        ));
        a.process_command(
            &[
                "interp".to_string(),
                "alias".to_string(),
                String::new(),
                "myset".to_string(),
                String::new(),
                "set".to_string(),
            ],
            &[
                esc_tok(span(0, 6)),
                esc_tok(span(7, 12)),
                str_tok(span(13, 15)),
                esc_tok(span(16, 21)),
                str_tok(span(22, 24)),
                esc_tok(span(25, 28)),
            ],
            &[true, true, true, true, true, true],
            &[],
            &[],
            &[],
        );
        assert!(a.command_aliases.contains_key("::myset"));
    }

    fn diag_codes(source: &str, dialect: &str) -> Vec<(String, String)> {
        let mut a = Analyser::new();
        let res = a.analyse(source, dialect);
        res.diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    fn has_code(source: &str, dialect: &str, code: &str) -> bool {
        diag_codes(source, dialect).iter().any(|(c, _)| c == code)
    }

    /// A stray clause word is reported against the command whose clause
    /// grammar owns it — the registry's keyword table, not a list here.
    #[test]
    fn orphaned_keywords_name_the_grammar_that_owns_them() {
        use tcl_registry::clause_grammar::owner_of_keyword;
        assert_eq!(owner_of_keyword("else"), Some("if"));
        assert_eq!(owner_of_keyword("elseif"), Some("if"));
        assert_eq!(owner_of_keyword("then"), Some("if"));
        assert_eq!(owner_of_keyword("on"), Some("try"));
        assert_eq!(owner_of_keyword("trap"), Some("try"));
        assert_eq!(owner_of_keyword("finally"), Some("try"));
        assert_eq!(owner_of_keyword("set"), None);
    }

    #[test]
    fn w125_fires_for_orphaned_else() {
        // A misplaced newline split the `if` — `else` lands as a standalone
        // command with no parent.
        assert!(has_code(
            "if {$x} {\n  puts hi\n}\nelse {\n  puts bye\n}",
            "tcl",
            "W125"
        ));
    }

    #[test]
    fn w125_quiet_for_attached_else() {
        // Properly attached `} else {` never segments `else` as a command.
        assert!(!has_code(
            "if {$x} {\n  puts hi\n} else {\n  puts bye\n}",
            "tcl",
            "W125"
        ));
    }

    #[test]
    fn w125_suppressed_when_user_proc_shadows_keyword() {
        // A user proc named `finally` shadows the keyword — no warning.
        assert!(!has_code(
            "proc finally {} { return }\nfinally",
            "tcl",
            "W125"
        ));
    }

    #[test]
    fn irule5005_fires_for_direct_proc_call_in_event() {
        let src = "proc helper {} { return 1 }\nwhen HTTP_REQUEST { helper }";
        assert!(has_code(src, "f5-irules", "IRULE5005"));
    }

    #[test]
    fn irule5005_fires_for_direct_proc_call_in_command_substitution() {
        // A direct proc call nested inside a `[…]` substitution still bypasses
        // `call`, so IRULE5005 must reach it via the nested-segment walk.
        let src = "proc helper {} { return 1 }\nwhen HTTP_REQUEST { set x [helper] }";
        assert!(has_code(src, "f5-irules", "IRULE5005"));
    }

    #[test]
    fn irule5005_quiet_with_call_prefix() {
        let src = "proc helper {} { return 1 }\nwhen HTTP_REQUEST { call helper }";
        assert!(!has_code(src, "f5-irules", "IRULE5005"));
    }

    #[test]
    fn malformed_irules_proc_is_not_registered_or_walked() {
        let mut analyser = Analyser::new();
        let result = analyser.analyse(
            "proc malformed {} { pool /Common/inert } extra\n\
             when HTTP_REQUEST { call malformed }",
            "f5-irules",
        );
        assert!(!result.all_procs.contains_key("::malformed"));
        assert!(result.command_invocations.iter().all(|call| {
            call.name != "pool" && call.resolved_qualified_name.as_deref() != Some("::pool")
        }));
    }

    #[test]
    fn irule5005_fires_for_direct_proc_call_from_proc() {
        let src = "proc helper {} { return 1 }\nproc caller {} { helper }\nwhen RULE_INIT { call caller }";
        assert!(has_code(src, "f5-irules", "IRULE5005"));
    }

    #[test]
    fn irule5005_fires_for_direct_proc_call_in_proc_command_substitution() {
        let src = "proc helper {} { return 1 }\nproc caller {} { set x [helper] }\nwhen RULE_INIT { call caller }";
        assert!(has_code(src, "f5-irules", "IRULE5005"));
    }

    #[test]
    fn irule5005_quiet_for_call_prefix_from_proc() {
        let src = "proc helper {} { return 1 }\nproc caller {} { call helper }\nwhen RULE_INIT { call caller }";
        assert!(!has_code(src, "f5-irules", "IRULE5005"));
    }

    #[test]
    fn irule5007_rejects_direct_or_call_prefixed_proc_at_top_level() {
        for invocation in ["helper", "call helper"] {
            let src = format!("proc helper {{}} {{ return 1 }}\n{invocation}");
            assert!(has_code(&src, "f5-irules", "IRULE5007"));
            assert!(!has_code(&src, "f5-irules", "IRULE5005"));
        }
    }

    #[test]
    fn irule5005_quiet_in_plain_tcl_dialect() {
        let src = "proc helper {} { return 1 }\nwhen HTTP_REQUEST { helper }";
        assert!(!has_code(src, "tcl", "IRULE5005"));
    }

    #[test]
    fn irule5005_carries_call_rewrite_fix() {
        let src = "proc helper {} { return 1 }\nwhen HTTP_REQUEST { helper x y }";
        let mut a = Analyser::new();
        let res = a.analyse(src, "f5-irules");
        let d = res
            .diagnostics
            .iter()
            .find(|d| d.code == DiagCode::Irule5005)
            .expect("IRULE5005 expected");
        assert!(d.message.contains("call helper x y"));
        assert_eq!(d.fixes.len(), 1);
        assert_eq!(d.fixes[0].new_text, "call helper");
    }

    /// A math-function call in an expression resolves to the
    /// `::tcl::mathfunc::<name>` command it dispatches to: the written head is
    /// the bare tail, the resolved / settled name is the mathfunc command, and
    /// the span covers just the function token so a rename rewrites the tail.
    #[test]
    fn expr_function_call_records_a_mathfunc_invocation() {
        let src = "proc ::tcl::mathfunc::myfunc {x} { return $x }\nexpr {myfunc($a) + 1}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|i| {
                i.name == "myfunc"
                    && i.resolved_qualified_name.as_deref() == Some("::tcl::mathfunc::myfunc")
            })
            .expect("mathfunc invocation recorded");
        assert_eq!(
            &src[inv.range.start() as usize..inv.range.end() as usize],
            "myfunc",
            "span should cover the function-name token only",
        );
        assert_eq!(inv.argc, Some(1), "one argument expression");
        assert!(
            inv.resolution_candidates
                .iter()
                .any(|c| c == "::tcl::mathfunc::myfunc"),
            "settled candidates should include the mathfunc command: {:?}",
            inv.resolution_candidates,
        );
    }

    /// Jim's `$(…)` holds reads, calls and math functions, nested or not; C
    /// Tcl reads the same text as an element of the array with no name.
    #[test]
    fn expression_substitution_records_its_reads_and_calls() {
        let src = "proc h {} {return 1}\nproc p {} {set long 2; puts [list $([h] + abs($long))]; \
                   return $([h] + $long)}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "jim");
        let reads: Vec<&str> = r.global_scope.children[1].variables["long"]
            .references
            .iter()
            .map(|span| &src[span.start() as usize..span.end() as usize])
            .collect();
        assert_eq!(reads, ["$long", "$long"]);
        let calls = |name: &str| {
            r.command_invocations
                .iter()
                .filter(|inv| inv.name == name)
                .count()
        };
        assert_eq!((calls("h"), calls("abs")), (2, 1));
    }

    /// A math function used before its introducing release is W002 (the
    /// `::tcl::mathfunc::<name>` command does not exist in the older core):
    /// `min` is 8.5+, the `is*` classification family is 9.0+.
    #[test]
    fn expr_function_before_its_release_is_disabled_in_dialect() {
        let flags = |src: &str, dialect: &str| {
            let mut a = Analyser::new();
            a.analyse(src, dialect)
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::W002)
        };
        assert!(flags("expr {min(1, 2)}\n", "tcl8.4"), "min() is 8.5+");
        assert!(
            !flags("expr {min(1, 2)}\n", "tcl8.6"),
            "min() exists in 8.6"
        );
        assert!(flags("expr {isinf(1.0)}\n", "tcl8.6"), "isinf() is 9.0+");
        assert!(
            !flags("expr {isinf(1.0)}\n", "tcl9.0"),
            "isinf() exists in 9.0"
        );
        // An 8.4-era function is fine everywhere.
        assert!(!flags("expr {abs(-1)}\n", "tcl8.4"), "abs() is 8.4");
    }

    /// A nested function call (`sqrt(abs($x))`) records both the outer and the
    /// inner function as mathfunc invocations.
    #[test]
    fn expr_nested_function_calls_are_both_recorded() {
        let src = "expr {sqrt(abs($x))}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        for f in ["sqrt", "abs"] {
            assert!(
                r.command_invocations.iter().any(|i| {
                    i.name == f
                        && i.resolved_qualified_name.as_deref()
                            == Some(&format!("::tcl::mathfunc::{f}"))
                }),
                "{f} should be recorded: {:?}",
                r.command_invocations
                    .iter()
                    .map(|i| &i.name)
                    .collect::<Vec<_>>(),
            );
        }
    }

    /// An unrelated ordinary `proc sin` sharing a math function's bare tail
    /// name must never hijack `expr {sin(...)}` — the two live in entirely
    /// separate command tables in real Tcl (confirmed by the VM's own
    /// `tcl::mathfunc::*` dispatch, which never consults an ordinary
    /// top-level command). Before the two-candidate resettlement rule
    /// below, `finalise_invocation_resolutions`'s generic one-hop
    /// `{ns}::{name}` suffix-strip misparsed the mathfunc-qualified
    /// `::tcl::mathfunc::sin` as if `::tcl::mathfunc` were the *calling*
    /// namespace, and — once `sin` was `known` only as the unrelated
    /// global proc — silently rewrote the resolved name to `::sin`.
    #[test]
    fn expr_function_call_ignores_unrelated_same_named_global_proc() {
        let src = "proc sin {x} { return bogus }\nset y [expr {sin(1.0)}]\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|i| i.name == "sin" && i.argc == Some(1))
            .expect("mathfunc invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::tcl::mathfunc::sin"),
            "the unrelated proc sin must not hijack expr's sin(...): {inv:?}",
        );
    }

    /// TIP 232: a namespace-local `proc ::ns::tcl::mathfunc::f` shadows the
    /// global `::tcl::mathfunc::f` for a call made from inside `::ns` —
    /// confirmed real Tcl behaviour by the VM's
    /// `namespace_local_mathfunc_shadows_global_in_expr`
    /// (`tcl-vm/tests/tricky_resolution_e2e.rs`). The analyser must settle
    /// the call to the local override, not the fixed global form.
    #[test]
    fn expr_function_call_resolves_namespace_local_mathfunc_override() {
        let src = "namespace eval ::nsa::tcl::mathfunc {}\n\
                    proc ::nsa::tcl::mathfunc::pf {x} { return 20 }\n\
                    namespace eval ::nsa {\n    proc caller {} { return [expr {pf(1)}] }\n}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|i| i.name == "pf")
            .expect("mathfunc invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::nsa::tcl::mathfunc::pf"),
            "pf(1) inside ::nsa must resolve to the local override: {inv:?}",
        );
        assert_eq!(
            inv.resolution_candidates,
            vec!["::nsa::tcl::mathfunc::pf", "::tcl::mathfunc::pf"],
            "local-first, then global, matching the VM's own search order",
        );
    }

    /// The companion of the override case above: no local override exists at
    /// `::nsa::tcl::mathfunc::pf`, only a *global* user-defined one — the
    /// call still finds it via the two-candidate rule's fallback step.
    #[test]
    fn expr_function_call_falls_back_to_global_user_override_from_a_namespace() {
        let src = "proc ::tcl::mathfunc::pf {x} { return 10 }\n\
                    namespace eval ::nsa {\n    proc caller {} { return [expr {pf(1)}] }\n}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|i| i.name == "pf")
            .expect("mathfunc invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::tcl::mathfunc::pf"),
            "no local override at ::nsa -- must fall back to the global proc: {inv:?}",
        );
    }

    /// The everyday case on the namespace-aware resolution path: a built-in
    /// (`sin`), called from inside a namespace with no override anywhere,
    /// must still settle to the global built-in slot — the
    /// collision/shadowing rules above must not disturb the common
    /// no-namespace, no-override call the diagnostic layer covers.
    #[test]
    fn expr_function_call_resolves_builtin_from_inside_a_namespace() {
        let src = "namespace eval ::nsa {\n    proc caller {} { return [expr {sin(1.0)}] }\n}\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|i| i.name == "sin")
            .expect("mathfunc invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::tcl::mathfunc::sin"),
            "a built-in with no override anywhere must settle globally: {inv:?}",
        );
        assert!(
            !r.diagnostics.iter().any(|d| d.code == DiagCode::W123),
            "must still draw no W123: {:?}",
            r.diagnostics,
        );
    }

    /// TIP 232 math functions are ordinary commands, so `namespace path`
    /// applies to their resolution exactly as it does to any other command —
    /// confirmed against the VM's own `resolve_command_fqn`, which routes
    /// every lookup (mathfunc calls included) through the same `ns_paths`-
    /// aware resolver. Neither the caller's own namespace nor the global
    /// slot defines `triple`; only the `namespace path` entry does.
    #[test]
    fn expr_function_call_honours_namespace_path() {
        let src = "namespace eval ::libns::tcl::mathfunc {}\n\
                    proc ::libns::tcl::mathfunc::triple {x} { return [expr {$x * 3}] }\n\
                    namespace eval ::consumer {\n    \
                        namespace path ::libns\n    \
                        proc caller {} { return [expr {triple(2)}] }\n\
                    }\n";
        let mut a = Analyser::new();
        let r = a.analyse(src, "tcl8.6");
        let inv = r
            .command_invocations
            .iter()
            .find(|i| i.name == "triple")
            .expect("mathfunc invocation recorded");
        assert_eq!(
            inv.resolved_qualified_name.as_deref(),
            Some("::libns::tcl::mathfunc::triple"),
            "must settle via the namespace path entry: {inv:?}",
        );
        assert_eq!(
            inv.resolution_candidates,
            vec![
                "::consumer::tcl::mathfunc::triple",
                "::libns::tcl::mathfunc::triple",
                "::tcl::mathfunc::triple",
            ],
            "current namespace, then the path entry, then global",
        );
        assert!(
            !r.diagnostics.iter().any(|d| d.code == DiagCode::W123),
            "must draw no W123: {:?}",
            r.diagnostics,
        );
    }

    /// [`Analyser::analyse_list_quoted_body`]'s *variable-reference*
    /// recording, isolated at the analyser tier.
    ///
    /// A gate that treated any non-`Str` body token as an opaque barrier
    /// would leave a script argument **built** with `list` — Tk's own
    /// `library/tk.tcl` writes `namespace eval :: [list source [file join
    /// $::tk_library $file.tcl]]` — without `record_arg_var_reads` running
    /// inside it, so the enclosing proc's parameter would look unread from its
    /// own scope.  This pins the analyser primitive that find-references and
    /// semantic tokens are built on.
    ///
    /// Oracle (tclsh 8.6.16 and 9.0.4): the parameter deterministically
    /// drives which file is sourced, so the read is real.
    #[test]
    fn a_list_built_body_records_its_parameter_reads_923_idx102() {
        // The read lands on the *scope tree*'s copy of the parameter — the
        // binding the LSP's variable providers resolve through.
        fn find<'a>(
            scope: &'a super::super::types::Scope,
            name: &str,
        ) -> Option<&'a super::super::types::VarDef> {
            scope
                .variables
                .get(name)
                .or_else(|| scope.children.iter().find_map(|c| find(c, name)))
        }
        let src = "proc ::app::SourceLibFile {file} {\n    \
                   namespace eval :: [list source [file join $::app::lib_dir $file.tcl]]\n}\n";
        let r = Analyser::new().analyse(src, "tcl8.6").clone();
        let param = find(&r.global_scope, "file")
            .expect("the `file` parameter must be recorded in the proc scope");
        // The recorded span covers the whole `$file` substitution, `$` included.
        let read_start = u32::try_from(src.find("$file.tcl").expect("the read is in the source"))
            .expect("offset fits u32");
        assert!(
            param.references.iter().any(|s| s.start() == read_start),
            "the `$file` read inside the list-built body must be recorded on the \
             parameter (expected a reference at {read_start}): {:?}",
            param.references,
        );
    }

    /// TN control for the above — a body that is genuinely dynamic
    /// (`[gen]`, not a statically known `list`-built command) stays the
    /// opaque barrier it always was, so nothing inside it is attributed.
    #[test]
    fn a_dynamic_body_records_no_parameter_reads_923_idx102() {
        let src = "proc ::app::Run {file} {\n    namespace eval :: [gen $file]\n}\n";
        let r = Analyser::new().analyse(src, "tcl8.6").clone();
        // The `$file` inside `[gen $file]` is a real argument read of the
        // enclosing command substitution and is recorded once; what must not
        // happen is the `[gen …]` body being *walked* as a script.
        assert!(
            !r.command_invocations
                .iter()
                .any(|i| i.name == "source" || i.name == "namespace eval"),
            "a dynamic body must not be walked as a script: {:?}",
            r.command_invocations
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>(),
        );
    }
}

#[cfg(test)]
mod event_substitution_capture_tests {
    use super::Analyser;

    const SOURCE: &str =
        "when CLIENT_DATA {\n    set raw {[clock s]}\n    set c \"😀 [clock s]\"\n}\n";

    #[test]
    fn original_event_substitution_positions_are_opt_in() {
        let plain = Analyser::new().analyse(SOURCE, "f5-irules");
        assert!(plain.event_substitution_commands.is_empty());
        let mut observed = Analyser::new()
            .with_event_substitution_commands()
            .analyse(SOURCE, "f5-irules");
        let rows = std::mem::take(&mut observed.event_substitution_commands);
        assert_eq!(observed, plain);
        let [row] = rows.as_slice() else {
            panic!("expected one executable substitution, got {rows:?}");
        };
        assert_eq!(&SOURCE[row.head.as_range()], "clock");
        assert_eq!(&SOURCE[row.first_argument.unwrap().as_range()], "s");
        assert_eq!(&SOURCE[row.insertion_end as usize..][..1], "]");
    }

    #[test]
    fn unfinished_original_event_retains_document_end() {
        let prefix = "when CLIENT_DATA {\n    set c [clock s";
        for suffix in ["", "]", "\n}"] {
            let source = format!("{prefix}{suffix}");
            let analysis = Analyser::new()
                .with_event_substitution_commands()
                .analyse_per_item(&source, "f5-irules");
            let [row] = analysis.event_substitution_commands.as_slice() else {
                panic!("expected one substitution for {suffix:?}");
            };
            assert_eq!(&source[row.head.as_range()], "clock");
            assert_eq!(row.insertion_end as usize, prefix.len());
        }
        let prefix = "when CLIENT_DATA {\n    set c $a([clock s";
        for suffix in ["", "\n", "\r\n\n"] {
            let source = format!("{prefix}{suffix}");
            let analysis = Analyser::new()
                .with_event_substitution_commands()
                .analyse_per_item(&source, "f5-irules");
            let [row] = analysis.event_substitution_commands.as_slice() else {
                panic!("expected one substitution in the open index for {suffix:?}");
            };
            assert_eq!(&source[row.head.as_range()], "clock");
            assert_eq!(row.insertion_end as usize, prefix.len());
        }
    }

    #[test]
    fn deferred_i_rule_procedures_preserve_runtime_eval_evidence() {
        let source = "proc helper {} {eval $script}\nwhen RULE_INIT {call helper}\nwhen CLIENT_DATA {set now [clock s]}";
        let full = Analyser::new()
            .with_event_substitution_commands()
            .analyse(source, "f5-irules");
        let incremental = Analyser::new()
            .with_event_substitution_commands()
            .analyse_per_item(source, "f5-irules");
        assert!(full.irules_runtime_eval_seen);
        assert!(incremental.irules_runtime_eval_seen);
        assert!(full.event_substitution_commands.is_empty());
        assert!(incremental.event_substitution_commands.is_empty());
    }

    const TCL_SOURCE: &str = "proc p {} {\n    if {1} {set c [string le]}\n}\n\
        foreach x {1} {set v $a([clock s])}\n\
        set inert {set c [string le]}\n\
        set escaped $a(\\[string le\\])\n";

    fn sorted_rows(
        analysis: &mut crate::analyser::AnalysisResult,
    ) -> Vec<crate::analyser::EventSubstitutionCommand> {
        let mut rows = std::mem::take(&mut analysis.event_substitution_commands);
        rows.sort_unstable_by_key(|row| row.head.start());
        rows
    }

    #[test]
    fn tcl_proc_control_and_index_rows_are_opt_in_and_walk_independent() {
        let plain_full = Analyser::new().analyse(TCL_SOURCE, "tcl8.6");
        let plain_incremental = Analyser::new().analyse_per_item(TCL_SOURCE, "tcl8.6");
        let mut full = Analyser::new()
            .with_event_substitution_commands()
            .analyse(TCL_SOURCE, "tcl8.6");
        let mut incremental = Analyser::new()
            .with_event_substitution_commands()
            .analyse_per_item(TCL_SOURCE, "tcl8.6");
        let rows = sorted_rows(&mut full);
        assert_eq!(sorted_rows(&mut incremental), rows);
        assert_eq!(full, plain_full);
        assert_eq!(incremental, plain_incremental);
        let written = |span: tcl_lexer::Span| &TCL_SOURCE[span.as_range()];
        let summary: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    written(row.head),
                    row.first_argument.map(written),
                    row.control_body_owners
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .map(|owner| written(*owner))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("string", Some("le"), vec!["proc", "if"]),
                ("clock", Some("s"), vec!["foreach"]),
            ]
        );
    }

    #[test]
    fn nested_frame_expression_and_open_index_rows_are_walk_independent() {
        let source = "proc a {} {proc b {} {set c [string le]}}\n\
            apply {{x} {set c [clock s]} n} 1\n\
            proc q {} {puts [apply {{} {set c [string eq]}}]}\n\
            proc r {} {uplevel 1 {set c [string fi]}; puts [uplevel #0 {set c [string la]}]}\n\
            apply {{} \\\n  {set c [string ma]} \\\n  ::} \n\
            proc s {} {while {$i([string ra]) > {[string no]}} {}}\n\
            proc t {} {uplevel 1 set c {[string no]}; set c $i([string to}\n\
            set c $i([string is])\n";
        let mut plain = [
            Analyser::new().analyse(source, "tcl8.6"),
            Analyser::new().analyse_per_item(source, "tcl8.6"),
        ];
        let capturing = || Analyser::new().with_event_substitution_commands();
        let mut captured = [
            capturing().analyse(source, "tcl8.6"),
            capturing().analyse_per_item(source, "tcl8.6"),
        ];
        let rows = sorted_rows(&mut captured[0]);
        assert_eq!(sorted_rows(&mut captured[1]), rows);
        for (captured, plain) in captured.iter().zip(&mut plain) {
            assert_eq!(captured, plain);
        }
        let written = |span: tcl_lexer::Span| &source[span.as_range()];
        let summary: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let owners: Vec<_> = row
                    .control_body_owners
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|owner| written(*owner))
                    .collect();
                (!matches!(written(row.head), "apply" | "uplevel"))
                    .then(|| Some((written(row.first_argument?), owners.join(" "))))
                    .flatten()
            })
            .collect::<Vec<(&str, String)>>();
        let expected = [
            ("le", "proc proc"),
            ("s", "apply"),
            ("eq", "proc apply"),
            ("fi", "proc uplevel"),
            ("la", "proc uplevel"),
            ("ma", "apply"),
            ("ra", "proc while"),
            ("to", "proc"),
            ("is", ""),
        ];
        assert_eq!(
            summary,
            expected.map(|(argument, owners)| (argument, owners.to_owned()))
        );
    }

    /// Tcl 8.4 reads `$مk(…)` as a variable (its name test takes the low
    /// byte of U+0645, `E`), so the `[clock s]` sits in an array index there
    /// and in plain word text from 8.5 on. Both walks must find it: the index
    /// walk locates the `(` with the release's own name rule.
    #[test]
    fn a_tcl84_non_ascii_array_index_substitution_is_captured() {
        const SOURCE: &str = "foreach x {1} {set v $\u{645}k([clock s])}\n";
        for dialect in ["tcl8.4", "tcl8.6"] {
            let mut full = Analyser::new()
                .with_event_substitution_commands()
                .analyse(SOURCE, dialect);
            let mut incremental = Analyser::new()
                .with_event_substitution_commands()
                .analyse_per_item(SOURCE, dialect);
            let rows = sorted_rows(&mut full);
            assert_eq!(sorted_rows(&mut incremental), rows, "{dialect}");
            let written = |span: tcl_lexer::Span| &SOURCE[span.as_range()];
            let summary: Vec<_> = rows
                .iter()
                .map(|row| {
                    (
                        written(row.head),
                        row.first_argument.map(written),
                        row.control_body_owners
                            .as_deref()
                            .unwrap_or_default()
                            .iter()
                            .map(|owner| written(*owner))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            assert_eq!(
                summary,
                [("clock", Some("s"), vec!["foreach"])],
                "{dialect}"
            );
        }
    }

    #[test]
    fn completed_event_shell_retains_the_same_positions() {
        let plain = Analyser::new()
            .with_event_substitution_commands()
            .analyse(SOURCE, "f5-irules");
        let incremental = Analyser::new()
            .with_event_substitution_commands()
            .analyse_per_item(SOURCE, "f5-irules");
        assert_eq!(
            incremental.event_substitution_commands,
            plain.event_substitution_commands,
        );
    }
}
