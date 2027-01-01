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

//! Bytecode emission: the [`CodegenCtx`] context, the per-statement /
//! expression emitter submodules, and the agnostic [`Backend`] trait.
//!
//! The bytecode *artifact* types — [`Op`], [`Instruction`], [`FunctionAsm`],
//! [`ModuleAsm`], the interning tables, plus instruction [`layout`] and
//! disassembly [`format`] — live in the leaf `tcl-bytecode` crate and are
//! re-exported here so existing `codegen::*` paths keep resolving and the
//! bytecode VM can depend on them without pulling in the compiler.
//!
//! Submodules:
//! - [`helpers`] — pure utility functions for compile-time folding
//! - [`values`] — variable load/store and value emission
//! - [`expressions`] — expression AST compilation
//! - [`backend`] — the agnostic [`Backend`] trait + [`BytecodeBackend`]

pub mod backend;
pub mod cmd_subst;
pub mod control_flow;
pub mod emit;
pub mod emitter;
pub mod expressions;
pub mod helpers;
pub mod peephole;
pub mod statements;
pub mod structured;
mod try_command;
pub mod values;
pub mod wasm;

pub use backend::{Backend, BytecodeBackend};
pub use emitter::{codegen_function, codegen_module, codegen_module_with_command_mutations};
// Bytecode artifact types moved to the `tcl-bytecode` crate; re-export them (and
// the `layout`/`format` modules) so `crate::codegen::{Op, FunctionAsm, …}`,
// `codegen::layout::*`, and `codegen::format::*` keep resolving for the emitter
// submodules, tests, and external consumers.
pub use tcl_bytecode::*;
pub use tcl_bytecode::{format, layout};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::shipped_ensembles::literal_member_word;

// Emission context.

/// The labels of a loop emitted inside one block (`dict for`, `dict map`).
#[derive(Debug, Clone)]
pub(crate) struct InlineLoop {
    /// The first instruction of the loop's body.
    pub(crate) body: String,
    /// Where `continue` goes; the body ends here.
    pub(crate) next: String,
    /// Where `break` goes.
    pub(crate) exit: String,
}

/// Where a word is in the command being emitted ([`CodegenCtx::enter_word`]).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WordPlace {
    start: usize,
    /// Where to look for the next word in it.
    next: usize,
    /// The span of that command's statement.
    statement: Option<Span>,
}

/// Where the next copy of `spelling` in `text` is, from `from` on or else from
/// the start.
fn find_from(text: &str, spelling: &str, from: usize) -> Option<usize> {
    text.get(from..)
        .and_then(|rest| rest.find(spelling))
        .map(|at| from + at)
        .or_else(|| text.find(spelling))
}

/// Mutable context for bytecode emission.
///
/// Replaces `_Emitter` class-level state (`self.asm`,
/// `self.current_block`, `self.local_vars`).  Each [`CodegenCtx`]
/// produces one [`FunctionAsm`] — create a separate context for each
/// procedure or top-level script.
#[derive(Debug)]
// `is_proc` is a constructor-time configuration flag; the others
// (`seen_generic_invoke`, `used_generic_invoke`,
// `used_inline_cmd_subst`) are emission-time tracking flags
// written and read at hot-path code-emission sites. They're
// genuinely orthogonal — folding into a bitflags type would just
// rename `ctx.is_proc` to `ctx.flags.contains(...)` without any
// readability or perf gain.
#[allow(clippy::struct_excessive_bools)]
pub struct CodegenCtx<'r> {
    /// The numeric-literal grammar of the release being compiled *for*.
    ///
    /// The dialect is a top-level property of the compile, threaded from the
    /// entry point (`IrModule::dialect`) to here, so a numeric literal is
    /// resolved for the target release while emitting rather than re-read under
    /// whatever rules happen to be installed at run time. Defaults to 9.0 for
    /// the hand-built contexts in tests.
    pub numbers: tcl_dialect::NumberSyntax,
    /// The backslash-escape grammar of the release being compiled *for*.
    ///
    /// Threaded from `IrModule::dialect` beside [`Self::numbers`], so a literal
    /// word's escapes are decoded the way the target release reads them —
    /// `\x4142` is `B` when compiling for 8.5 and `A42` from 8.6.
    /// Defaults to 9.0 for the hand-built contexts in tests.
    pub escapes: tcl_dialect::EscapeSyntax,
    /// The word-value rules of the release being compiled *for* — whether a
    /// braced word's `\<newline>` folds, and whether malformed list text
    /// raises.
    ///
    /// Threaded from `IrModule::dialect` beside [`Self::numbers`] and
    /// [`Self::escapes`], and for the same reason: a braced literal's bytes
    /// are the target dialect's, not whatever the emitting host would do.
    /// Before this, `push_lit_verbatim` collapsed unconditionally and a Jim
    /// `set x {a\<newline>b}` compiled to the Tcl value `a b`.
    pub word_rules: tcl_syntax::word_rules::WordValueRules,
    /// The `${…}` variable-name close rule of the release being compiled
    /// *for*.
    ///
    /// Threaded from `IrModule::dialect` beside [`Self::numbers`] and
    /// [`Self::escapes`], and for the same reason: `Tcl_ParseVarName` changed
    /// between 8.x and 9.x, so a `${…}` reference must be decoded the way the
    /// *target* release reads it. 9.x counts nested `{…}` and consumes `\X` as
    /// an inert pair, making `${a{b}c}` the variable `a{b}c`; the 8.x family
    /// ends the name at the first literal `}`, making it `a{b` followed by the
    /// ordinary word text `c}`.
    ///
    /// Without it the two decoders hard-code *opposite* rules —
    /// `values::parse_simple_var_ref` the 9.x one and
    /// `helpers::parse_subst_template` the 8.x one — leaving the compiled-word
    /// path wrong in both directions at once. Defaults to 9.0 for
    /// the hand-built contexts in tests.
    pub braced_var: tcl_dialect::BracedVarStyle,
    /// The resolved profile of the release being compiled *for*, from the
    /// name the lowering pass received (`IrModule::dialect`).  `None` means
    /// the compile named *no* dialect, and only that: a named-but-unknown
    /// dialect still resolves (through `by_name`, to the permissive
    /// fallback) and stays `Some`.
    ///
    /// The distinction matters because the readers branch on `is_some()`, not
    /// on the profile's identity — `parse_expr_for_profile` in
    /// [`codegen::control_flow`](crate::codegen::control_flow) and
    /// [`codegen::cmd_subst`](crate::codegen::cmd_subst) pick the target
    /// grammar when this is `Some` and the thread-ambient one when it is
    /// `None`. Resolving the name with `DialectProfile::find` here would
    /// answer `None` for `tk` and for any unrecognised name and silently move
    /// those compiles onto the ambient grammar.
    ///
    /// This is the `expr` half of the same fact [`Self::numbers`] and
    /// [`Self::escapes`] carry: it resolves the grammar a re-parsed `expr`
    /// body is read under and, through
    /// [`RuntimeExprSurface`](tcl_registry::expr_surface::RuntimeExprSurface),
    /// which
    /// operators the target release's `expr` actually has.
    /// A dialect-less compile stays distinguishable from one that named plain
    /// `tcl`: `parse_expr`'s numeral grammar follows the ambient runtime
    /// syntax for the former and the profile's for the latter.
    pub dialect: Option<&'static tcl_dialect::DialectProfile>,
    /// The grammar a *named* compile re-parses its `expr` bodies under —
    /// the same [`tcl_dialect::LexerGrammar`] [`Self::numbers`],
    /// [`Self::escapes`], [`Self::braced_var`] and [`Self::word_rules`] were
    /// taken from, so a numeral means one thing throughout a compile. `None`
    /// is the dialect-less compile, whose `expr` bodies follow the ambient
    /// runtime syntax (see [`Self::dialect`]); it is never the fallback for
    /// a named dialect. Before this, a named compile re-parsed under
    /// [`Self::dialect`]'s profile while emitting under a grammar resolved
    /// from the name — two currencies, and for `tk` two different answers
    /// to what `010` is inside one compile.
    pub expr_grammar: Option<tcl_dialect::LexerGrammar>,
    /// Literal constant pool.
    pub literals: LiteralTable,
    /// Local variable table.
    pub lvt: LocalVarTable,
    /// Instruction stream (append-only during emission).
    pub instructions: Vec<Instruction>,
    /// Label name → instruction index (populated by [`place_label`]).
    pub(crate) label_positions: HashMap<String, usize>,
    /// Monotonic counter for generating unique label names.
    label_counter: u32,
    /// Whether we are compiling a proc body (affects LVT vs stack ops).
    ///
    /// This is the *function's* shape. It is not the same question as "may a
    /// variable here be addressed as a compiled local" — see
    /// [`Self::compiles_locals`].
    pub is_proc: bool,
    /// Source spans of the same-frame script bodies this function folded into
    /// its own instruction stream (`eval {…}`), from the CFG's
    /// `inline_body_error_sites`.
    ///
    /// The fold is this compiler's optimisation; C has no `eval` compiler, so
    /// the script becomes its own unit whose variables are *not* the enclosing
    /// proc's compiled locals. Codegen therefore keeps the dispatched variable
    /// forms inside these spans, which is what makes an in-proc
    /// `eval {lappend l z}` fire the `read` C fires.
    pub(crate) same_frame_eval_spans: Vec<(u32, u32)>,
    /// Command index for `startCommand` numbering.
    pub cmd_index: u32,
    /// End label for the current `startCommand` (paired by `end_command`).
    pub start_cmd_end_label: Option<String>,
    /// Loop break target label (set by the emitter loop).
    pub break_target: Option<String>,
    /// The end of the stream where a compiled `break` or `continue` has just
    /// left it.
    pub(crate) escaped_at: Option<usize>,
    /// Where the instructions of the statement being emitted begin.
    pub(crate) statement_start: usize,
    /// Loop continue target label (set by the emitter loop).
    pub continue_target: Option<String>,
    /// Whether the innermost exception range is a catch range rather than a
    /// loop. C's `TclCompileBreakCmd` then emits `break`, which completes
    /// inside the range, instead of a jump that would leave it.
    pub(crate) in_catch_range: bool,
    /// Loops emitted inside one block, for `FunctionAsm::loop_targets`.
    pub(crate) inline_loops: Vec<InlineLoop>,
    /// Catch nesting depth for `beginCatch4` operand.
    pub catch_depth: u32,
    /// Lines between the enclosing command's start and that of the script
    /// command being emitted inline in it.
    pub(crate) inline_line: u32,
    /// That script command's text.
    pub(crate) inline_command: Option<std::rc::Rc<str>>,
    /// Where that command is in the statement, if that is known.
    pub(crate) inline_start: Option<usize>,
    /// Where the word being emitted is in its command.
    pub(crate) word_place: WordPlace,
    /// Whether a generic invoke (`invokeStk1`) has been seen.
    pub seen_generic_invoke: bool,
    /// Whether a generic invoke was actually used (for peephole).
    pub used_generic_invoke: bool,
    /// Whether an inline command substitution was used.
    pub used_inline_cmd_subst: bool,
    /// Depth counter for nested math-function calls in expressions.
    pub expr_func_depth: u32,
    /// Deferred `startCommand` end label for `<cond>` synthetic statements.
    pub pending_cond_end_label: Option<String>,
    /// Label targeting the trailing proc `done` (dead-code jumps after return).
    pub proc_exit_label: Option<String>,
    /// Pending `startCommand` end labels for constant-folded branches.
    pub pending_join_labels: HashMap<String, String>,
    /// 1-based source line of the current statement (for `errorInfo`).
    pub current_source_line: u32,
    /// Byte span of the source construct currently being lowered, stamped
    /// onto every instruction [`Self::emit`] / [`Self::emit_comment`]
    /// appends. Set at the top of each statement / terminator emission and
    /// reset to `None` for synthetic per-block instructions, so each op's
    /// `source_span` reflects the construct it actually came from.
    current_span: Option<Span>,
    /// Command registry consulted by registry-driven codegen hooks.
    ///
    /// Threaded in by the caller so dialect-loaded specs (iRules,
    /// Tk, EDA) drive codegen-hook resolution. Borrowed for the
    /// lifetime of the context — codegen runs synchronously and the
    /// caller already holds the registry that lowering used.
    pub registry: &'r CommandRegistry,
    /// Rooted constructed namespace in which command heads emitted directly
    /// by codegen resolve. IR-carried bindings retain their own source-site
    /// namespace and are never rewritten to this value.
    resolution_namespace: String,
    /// Whole-module command-mutation summary — which command *names* may stop
    /// denoting their original builtin anywhere in this compilation unit.
    ///
    /// C Tcl inline-compiles a builtin unconditionally but guards every
    /// compiled command with `INST_START_CMD`, which re-dispatches the slow
    /// way once `iPtr->compileEpoch` moves — so `rename dict {}` earlier in
    /// the file makes the *compiled* `dict create` call fall back and raise
    /// `invalid command name "dict"` (tclExecute.c, `instStartCmdFailed`).
    /// Compiled artifacts now carry the equivalent typed binding requirements
    /// and source boundaries for runtime epoch revalidation. Fully consuming
    /// transforms that have no independently replayable command boundary still
    /// need this conservative static fact; entered-token specialisations retain
    /// their exact binding and are revalidated when execution reaches them.
    ///
    /// `None` means the caller supplied **no whole-module view** — the
    /// hand-built emitter contexts in unit tests and the per-function
    /// [`Backend::lower_function`](crate::codegen::backend::Backend::lower_function)
    /// seam, which is handed one CFG and never sees the module. Those trust
    /// every name;
    /// [`codegen_module`](crate::codegen::codegen_module), the whole-unit
    /// entry point every production pipeline uses, always supplies the scan.
    pub command_bindings: Option<&'r crate::command_binding::ModuleCommandMutations>,
    /// Registry identities assumed by specialised operations emitted into this
    /// function. The bytecode artifact carries these to the runtime.
    pub command_binding_requirements: BTreeSet<tcl_runtime_api::CommandBindingIdentity>,
    /// Spec-pack facts specialised operations emitted into this function rest
    /// on ([`crate::site_claims`]). The artefact carries these beside the
    /// bindings, and admission requires each one's stamp.
    pub site_claim_requirements: BTreeSet<tcl_runtime_api::SiteClaim>,
    /// Suppress registry codegen hooks as well as lowering hooks.
    pub plain_command_dispatch: bool,
    /// The module's original source text, indexed by `current_span` to recover
    /// each command's surface text for `errorInfo` (`while executing "…"`).
    /// Empty when the caller did not supply it (hand-built test contexts).
    source: std::rc::Rc<str>,
    /// The lexer-owned line index for [`Self::source`]. Production module
    /// emission shares one Arc-backed index across every function context.
    line_index: Option<tcl_lexer::LineIndex>,
    /// Whether [`Self::current_span`] denotes an executable Tcl command rather
    /// than CFG control machinery such as a condition or body-edge jump.
    /// Both need source ranges for diagnostics, but only a command supplies a
    /// safe whole script for runtime command-table revalidation.
    current_span_is_command: bool,
    /// The spans of the commands the release evaluates without compiling
    /// them: the top level's own commands where the module says so
    /// ([`crate::ir::Module::top_level_evaluation`]), and none elsewhere.
    pub(crate) direct_commands: Rc<HashSet<Span>>,
    /// Whether the block being emitted runs a script body the release
    /// evaluates without compiling it (8.4's `eval` and `uplevel`).
    pub(crate) direct_body: bool,
    /// The commands of the script bodies the release evaluates without
    /// compiling them ([`Self::direct_body`]), as their blocks are emitted.
    pub(crate) direct_body_commands: Vec<Span>,
    /// How many expressions enclose the code being emitted. The release
    /// compiles an expression, and the commands in it, even in a command it
    /// evaluates without compiling.
    expr_depth: u32,
    /// Where the text of the condition being emitted starts in the source.
    condition_base: Option<u32>,
    /// Whether the release runs the command holding that condition.
    condition_runs_apart: bool,
    /// Per command span, under a release that keeps the commands running
    /// bytecode compiled: where it compiled every command whose binding the
    /// command's specialised instructions retain
    /// ([`tcl_bytecode::Instruction::release_hold`]).
    release_holds: HashMap<Span, tcl_runtime_api::ReleaseBinding>,
    /// Unrooted constructed namespace paired with the current executable
    /// command source site. This follows explicit IR binding sites across
    /// inlining rather than inheriting the surrounding function's namespace.
    current_command_namespace: String,
    /// Per-argument "is a braced (`{…}`) word" flags for the command currently
    /// dispatching to a codegen hook (`try_bytecoded`). Set by [`Self::emit_call`]
    /// from the command's tokens and consulted by [`Self::emit_word_arg`] so a
    /// hook collapses a non-braced literal's backslashes exactly like the generic
    /// per-word path. Empty for hand-built test contexts (treated as non-braced).
    cmd_arg_braced: Vec<bool>,
    /// The source locals of the scripts [`Self::intern_script_locals`] has
    /// compiled, shared with the compiles it runs, so a script nested in
    /// another is compiled once rather than once per enclosing level.
    script_locals: Option<values::ScriptLocals>,
}

impl<'r> CodegenCtx<'r> {
    /// Parse an `expr` body the way this compile reads expressions: under
    /// [`Self::expr_grammar`] for a named dialect, under the ambient runtime
    /// syntax for a dialect-less compile. The one entry point codegen uses,
    /// so its re-parsed numerals cannot diverge from the ones it emits.
    #[must_use]
    pub fn parse_compile_expr(&self, source: &str) -> crate::expr_ast::ExprNode {
        match (&self.expr_grammar, self.dialect) {
            (Some(grammar), _) => crate::expr_parser::parse_expr_with_grammar(source, grammar),
            // A context built from a profile alone (tests, and hosts that do
            // not come through `codegen_module`) parses under that profile.
            (None, Some(profile)) => {
                crate::expr_parser::parse_expr_for_profile(source, Some(profile))
            }
            // The dialect-less compile: the ambient runtime syntax.
            (None, None) => crate::expr_parser::parse_expr_for_profile(source, None),
        }
    }

    /// [`Self::parse_compile_expr`] for the word of an `expr` command.
    pub(crate) fn parse_result_expr(&self, source: &str) -> crate::expr_ast::ExprNode {
        crate::expr_parser::keep_grouped_spellings(
            self.parse_compile_expr(source),
            source,
            &|text| self.parse_compile_expr(text),
        )
    }

    /// Create a new emission context.
    ///
    /// When `is_proc` is true, variable references use LVT-based
    /// instructions; when false, stack-based instructions are used.
    /// `params` pre-populates the LVT with procedure parameter names.
    /// `registry` is the [`CommandRegistry`] consulted by codegen
    /// hooks (`try_bytecoded`); pass the same instance the lowering
    /// pass used so dialect-loaded specs are visible.
    #[must_use]
    pub fn new(is_proc: bool, params: &[&str], registry: &'r CommandRegistry) -> Self {
        Self {
            numbers: tcl_dialect::NumberSyntax::default(),
            escapes: tcl_dialect::EscapeSyntax::default(),
            word_rules: tcl_syntax::word_rules::WordValueRules::default(),
            braced_var: tcl_dialect::BracedVarStyle::default(),
            dialect: None,
            expr_grammar: None,
            literals: LiteralTable::new(),
            lvt: LocalVarTable::new(params),
            instructions: Vec::new(),
            label_positions: HashMap::new(),
            label_counter: 0,
            is_proc,
            same_frame_eval_spans: Vec::new(),
            cmd_index: 0,
            start_cmd_end_label: None,
            break_target: None,
            escaped_at: None,
            statement_start: 0,
            continue_target: None,
            in_catch_range: false,
            inline_loops: Vec::new(),
            catch_depth: 0,
            inline_line: 0,
            inline_command: None,
            inline_start: None,
            word_place: WordPlace::default(),
            seen_generic_invoke: false,
            used_generic_invoke: false,
            used_inline_cmd_subst: false,
            expr_func_depth: 0,
            pending_cond_end_label: None,
            proc_exit_label: None,
            pending_join_labels: HashMap::new(),
            current_source_line: 0,
            current_span: None,
            registry,
            resolution_namespace: "::".to_owned(),
            command_bindings: None,
            command_binding_requirements: BTreeSet::new(),
            site_claim_requirements: BTreeSet::new(),
            plain_command_dispatch: false,
            source: "".into(),
            line_index: None,
            current_span_is_command: false,
            direct_commands: Rc::default(),
            direct_body: false,
            direct_body_commands: Vec::new(),
            expr_depth: 0,
            condition_base: None,
            condition_runs_apart: false,
            release_holds: HashMap::new(),
            current_command_namespace: String::new(),
            cmd_arg_braced: Vec::new(),
            script_locals: None,
        }
    }

    /// How the release evaluates the command being emitted.
    fn command_evaluation(&self) -> tcl_runtime_api::CommandEvaluation {
        if self.in_direct_command() {
            tcl_runtime_api::CommandEvaluation::Direct
        } else {
            tcl_runtime_api::CommandEvaluation::Compiled
        }
    }

    /// Whether the release evaluates the command being emitted without
    /// compiling it, so reads a literal word in it as the command runs.
    #[must_use]
    pub(crate) fn in_direct_command(&self) -> bool {
        self.expr_depth == 0
            && self.current_span_is_command
            && self
                .current_span
                .is_some_and(|span| self.evaluates_directly(span))
    }

    /// Whether the release evaluates the command at `span` without compiling
    /// it: one of [`Self::direct_commands`], or a command of a script body it
    /// evaluates directly ([`Self::direct_body`]).
    pub(crate) fn evaluates_directly(&self, span: Span) -> bool {
        self.direct_body || self.direct_commands.contains(&span)
    }

    /// How the release binds an invocation of `command` of `shape`, where it
    /// keeps the commands running bytecode compiled; `None` elsewhere.
    pub(crate) fn release_binding_of(
        &self,
        command: &str,
        shape: &tcl_registry::release_compilation::InvocationShape,
    ) -> Option<tcl_runtime_api::ReleaseBinding> {
        tcl_registry::release_compilation::release_binding(self.vm_release(), command, shape)
    }

    /// The binding a literal-headed invocation of `command` with `words`
    /// after it carries to its `INVOKE` ([`tcl_bytecode::Instruction::release_binding`]).
    /// A command the release evaluates directly binds nothing.
    pub(crate) fn release_invoke_binding(
        &self,
        command: &str,
        words: &[(&str, bool)],
    ) -> Option<tcl_runtime_api::ReleaseBinding> {
        if tcl_syntax::naming::word_is_dynamic(command, false) || self.in_direct_command() {
            return None;
        }
        let args: Vec<&str> = words.iter().map(|&(text, _)| text).collect();
        self.release_binding_of(
            command,
            &self.invocation_shape(&args, |index| words[index].1),
        )
    }

    /// The shape of an invocation whose words after the command are `args`,
    /// the word at each index braced where `braced` says so.
    pub(crate) fn invocation_shape<S: AsRef<str>>(
        &self,
        args: &[S],
        braced: impl Fn(usize) -> bool,
    ) -> tcl_registry::release_compilation::InvocationShape {
        tcl_registry::release_compilation::InvocationShape::of(self.vm_release(), args, |index| {
            !tcl_syntax::naming::word_is_dynamic(args[index].as_ref(), braced(index))
        })
    }

    /// Note that the command being emitted retains `command`'s binding, for
    /// the command's [`tcl_bytecode::Instruction::release_hold`].
    fn hold_release_binding(
        &mut self,
        command: &str,
        shape: &tcl_registry::release_compilation::InvocationShape,
    ) {
        if let Some(span) = self.current_span.filter(|_| self.current_span_is_command) {
            self.hold_release_binding_at(span, command, shape);
        }
    }

    /// [`Self::hold_release_binding`] for the command at `span`.
    fn hold_release_binding_at(
        &mut self,
        span: Span,
        command: &str,
        shape: &tcl_registry::release_compilation::InvocationShape,
    ) {
        let Some(binding) = self.release_binding_of(command, shape) else {
            return;
        };
        self.release_holds
            .entry(span)
            .and_modify(|held| *held = held.meet(binding))
            .or_insert(binding);
    }

    /// The release hold of the command at `span`
    /// ([`tcl_bytecode::Instruction::release_hold`]): where the release keeps
    /// running bytecode, a command that retains no binding holds everywhere.
    pub(crate) fn release_hold(
        &self,
        span: Option<Span>,
    ) -> Option<tcl_runtime_api::ReleaseBinding> {
        if self.vm_release().revalidates_running_bytecode() {
            return None;
        }
        Some(
            span.and_then(|span| self.release_holds.get(&span).copied())
                .unwrap_or(tcl_runtime_api::ReleaseBinding::Compiled),
        )
    }

    /// Whether a variable named here may be addressed as a *compiled local* of
    /// this function.
    ///
    /// A proc body's variables are its frame's locals — except inside a
    /// same-frame script body this compiler folded in
    /// ([`Self::same_frame_eval_spans`]), which C compiles as a separate unit
    /// with no access to the enclosing proc's local table. Every emitter that
    /// chooses between a slot form and its dispatched `*Stk` sibling asks this,
    /// not [`Self::is_proc`].
    #[must_use]
    pub fn compiles_locals(&self) -> bool {
        self.is_proc && !self.inside_same_frame_eval()
    }

    /// Whether the statement being emitted lies inside a folded same-frame
    /// script body. Matched by source containment, exactly as the executor
    /// matches an instruction to its [`tcl_bytecode::ErrorRegion`].
    fn inside_same_frame_eval(&self) -> bool {
        self.current_span.is_some_and(|span| {
            self.same_frame_eval_spans
                .iter()
                .any(|(start, end)| span.start() >= *start && span.end() <= *end)
        })
    }

    /// The compile's own lexer config — the dialect grammar every nested
    /// re-lex in codegen (a re-lowered body, a segmented catch body) must use,
    /// rather than the default grammar.
    #[must_use]
    pub fn lexer_config(&self) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig::for_profile(self.dialect.or_else(|| self.registry.profile()))
    }

    /// Whether nested source reparsed by codegen recognises TIP 157 argument
    /// expansion. This delegates to the compile's central re-lex configuration
    /// so module-profile and profile-projected-registry consumers agree.
    #[must_use]
    pub(crate) fn recognises_expand_syntax(&self) -> bool {
        self.lexer_config().expand_syntax
    }

    /// Set the rooted constructed command-resolution namespace for direct
    /// codegen specialisations in this function.
    pub(crate) fn set_resolution_namespace(&mut self, namespace: &str) {
        namespace.clone_into(&mut self.resolution_namespace);
        Self::unrooted_namespace(namespace).clone_into(&mut self.current_command_namespace);
    }

    fn unrooted_namespace(namespace: &str) -> &str {
        namespace.strip_prefix("::").unwrap_or(namespace)
    }

    /// Rooted constructed command-resolution namespace for direct codegen
    /// specialisations in this function.
    pub(crate) fn resolution_namespace(&self) -> &str {
        &self.resolution_namespace
    }

    /// Construct the complete source-site identity for a direct codegen
    /// specialisation.
    pub(crate) fn command_binding_identity(
        &self,
        name: impl Into<String>,
        identity: impl Into<String>,
    ) -> tcl_runtime_api::CommandBindingIdentity {
        tcl_runtime_api::CommandBindingIdentity::in_rooted_namespace(
            &self.resolution_namespace,
            name,
            identity,
        )
    }

    /// Set the module source text (see [`Self::source`]) so emitted instructions
    /// carry their command's surface text for `errorInfo`.
    pub fn set_source(&mut self, source: &str) {
        self.source = source.into();
        self.line_index = (!source.is_empty()).then(|| tcl_lexer::LineIndex::new(source));
    }

    /// Install the module source and its already-built line index. The module
    /// emitter uses this path so procedure contexts share both allocations.
    pub(super) fn set_indexed_source(
        &mut self,
        source: std::rc::Rc<str>,
        line_index: tcl_lexer::LineIndex,
    ) {
        self.line_index = (!source.is_empty()).then_some(line_index);
        self.source = source;
    }

    /// Select the executable Tcl command whose source metadata subsequent
    /// instructions inherit.
    ///
    /// A source span and its command/control ownership are one piece of
    /// emitter state: updating only the span would retain the right line while
    /// silently dropping the command text needed by `errorInfo` and runtime
    /// command-table revalidation. Keep that invariant behind this method
    /// rather than exposing the two fields independently.
    pub fn set_command_source_span(&mut self, span: impl Into<Option<Span>>) {
        self.current_span = span.into();
        self.current_span_is_command = true;
        self.current_command_namespace =
            Self::unrooted_namespace(&self.resolution_namespace).to_owned();
    }

    /// Select compiler control which has a useful diagnostic span but is not
    /// itself a replayable Tcl command (for example, a CFG branch condition).
    pub(crate) fn set_control_source_span(&mut self, span: Option<Span>) {
        self.current_span = span;
        self.current_span_is_command = false;
        self.current_command_namespace.clear();
    }

    /// Whether `name` is free of whole-unit mutation, for transforms that have
    /// no independently replayable command boundary.
    ///
    /// Answers from the whole-module [`Self::command_bindings`] summary — a
    /// flow-**insensitive** scan on purpose: a `rename` buried in a proc body
    /// can fire before a call earlier in the file runs, so "no rename seen so
    /// far" is not a sound answer. Without a module view the answer is
    /// `true`; see [`Self::command_bindings`].
    #[must_use]
    pub fn trusts_builtin(&self, name: &str) -> bool {
        self.command_bindings.is_none_or(|m| m.trusts(name))
    }

    /// Record one source binding relied on by specialised emission.
    pub fn require_command_binding(&mut self, binding: &tcl_runtime_api::CommandBindingIdentity) {
        self.require_invocation_binding(
            binding,
            &tcl_registry::release_compilation::InvocationShape::default(),
        );
    }

    /// [`Self::require_command_binding`] for an invocation of `shape`.
    pub(crate) fn require_invocation_binding(
        &mut self,
        binding: &tcl_runtime_api::CommandBindingIdentity,
        shape: &tcl_registry::release_compilation::InvocationShape,
    ) {
        self.hold_release_binding(&binding.name, shape);
        self.command_binding_requirements.insert(binding.clone());
        self.current_command_namespace
            .clone_from(&binding.resolution_namespace);
    }

    /// [`Self::require_command_binding`] for the command whose head `site`
    /// says typed lowering consumed, wherever emission stands.
    pub(crate) fn require_command_site(&mut self, site: &crate::ir::CommandBindingSite) {
        self.hold_release_binding_at(site.span, &site.binding.name, &site.shape);
        self.command_binding_requirements
            .insert(site.binding.clone());
        self.current_command_namespace
            .clone_from(&site.binding.resolution_namespace);
    }

    /// Record one spec-pack claim a specialised operation rests on.
    pub fn require_site_claim(&mut self, claim: &tcl_runtime_api::SiteClaim) {
        self.site_claim_requirements.insert(claim.clone());
    }

    /// Record a site binding of an invocation of `shape`: the binding, and its
    /// claim when it has one.
    pub(crate) fn require_site_binding(
        &mut self,
        site: &SiteBinding,
        shape: &tcl_registry::release_compilation::InvocationShape,
    ) {
        self.require_invocation_binding(&site.binding, shape);
        if let Some(claim) = &site.claim {
            self.require_site_claim(claim);
        }
    }

    /// The binding a call of `cmd` specialised on `stamp` relies on: the
    /// identity the registry answers for it
    /// ([`ResolvedCall::stamp_identity`](tcl_registry::registry::ResolvedCall::stamp_identity)),
    /// and the rung-2 claim when that identity reached a builtin through a
    /// pack command's `alias_of`.
    pub(crate) fn stamped_binding(
        &self,
        cmd: &str,
        args: &[&str],
        resolved: &tcl_registry::registry::ResolvedCall<'_>,
        stamp: tcl_registry::codegen_stamp::CodegenStamp,
    ) -> SiteBinding {
        let identity = resolved.stamp_identity(self.registry, stamp);
        let member = literal_member_word(identity, args);
        let binding = self
            .command_binding_identity(cmd, identity)
            .with_member(member);
        let claim = crate::site_claims::builtin_alias_claim(self.registry, resolved, &binding);
        SiteBinding { binding, claim }
    }

    /// Clear source ownership before emitting compiler-generated block
    /// machinery. A later `START_CMD` remains a non-boundary until its exact
    /// owning Tcl command is supplied explicitly.
    pub(crate) fn clear_source_site(&mut self) {
        self.set_control_source_span(None);
    }

    /// Select the explicit structured-command owner for a synthetic runtime
    /// boundary. No site means the marker is compiler control only and must not
    /// be used for plain-dispatch replay.
    pub(crate) fn set_command_boundary_site(
        &mut self,
        site: Option<&crate::ir::CommandBindingSite>,
    ) {
        self.clear_source_site();
        if let Some(site) = site {
            self.set_command_source_span(site.span);
            self.current_command_namespace
                .clone_from(&site.binding.resolution_namespace);
            if !self.plain_command_dispatch {
                self.require_invocation_binding(&site.binding, &site.shape);
            }
        }
    }

    /// Restamp an already-emitted synthetic `START_CMD` with its explicit
    /// structured owner without changing the source metadata of the wrapped
    /// clause instructions.
    pub(crate) fn stamp_command_boundary(
        &mut self,
        instruction: usize,
        site: Option<&crate::ir::CommandBindingSite>,
    ) {
        let (span, text, line) = site.map_or((None, String::new(), 0), |site| {
            if !self.plain_command_dispatch {
                // The owner's command, not the clause the marker wraps.
                self.require_command_site(site);
            }
            (
                Some(site.span),
                self.source_text(site.span),
                self.source_line(site.span),
            )
        });
        // The owner's evaluation, not that of the clause the marker was
        // emitted under: a directly evaluated `for` keeps its init compiled.
        let evaluation = if span.is_some_and(|span| self.evaluates_directly(span)) {
            tcl_runtime_api::CommandEvaluation::Direct
        } else {
            tcl_runtime_api::CommandEvaluation::Compiled
        };
        if let Some(instr) = self.instructions.get_mut(instruction) {
            instr.evaluation = evaluation;
            instr.source_span = span;
            instr.source_cmd_text = text;
            instr.source_line = line;
            instr.source_command_namespace =
                site.map_or_default(|site| site.binding.resolution_namespace.clone());
            instr.source_command_boundary = site.is_some().into();
        }
    }

    /// Give every synthetic `START_CMD` just emitted for an inline body command
    /// its exact replay text, without overwriting a more deeply nested command
    /// boundary that was already restamped while those instructions were
    /// produced.
    ///
    /// The absolute module span stays inherited from the enclosing construct:
    /// debugger and explorer consumers index the module source with it. Runtime
    /// replay reads the explicit command text and local continuation carried by
    /// `START_CMD`, so this helper updates only those replay-owned fields.
    pub(crate) fn restamp_emitted_inline_command_boundaries(
        &mut self,
        start: usize,
        text: &str,
        line: u32,
    ) {
        let enclosing_span = self.current_span;
        let enclosing_text = self.command_span_text();
        let enclosing_line = self.span_line();
        for instruction in self.instructions.iter_mut().skip(start) {
            if instruction.op == Op::START_CMD
                && instruction.source_span == enclosing_span
                && instruction.source_cmd_text == enclosing_text
                && instruction.source_line == enclosing_line
            {
                text.clone_into(&mut instruction.source_cmd_text);
                instruction.source_line = line;
                // This START_CMD is a nested inline replay point, not the
                // boundary of the enclosing IR/source command used to locate
                // that outer command's continuation.
                instruction.source_command_boundary = SourceCommandBoundary::InlineReplay;
            } else if instruction.source_cmd_text == enclosing_text
                && instruction
                    .error_info_command
                    .as_ref()
                    .is_none_or(|command| !command.nested)
            {
                // errorInfo names the body command, which an enclosing
                // substitution's stamp then keeps.
                instruction.error_info_command = Some(tcl_bytecode::ErrorInfoCommand {
                    text: text.to_owned(),
                    line,
                    offset: 0,
                    nested: true,
                    enclosing: Vec::new(),
                });
            }
        }
    }

    /// Begin an executable boundary for an inline command whose specialised
    /// instructions consume the invocation completely.
    ///
    /// Most inline command substitutions pass through `emit_cmd_word`, which
    /// already retains a nested `START_CMD`. A compile-time constant fold is
    /// different: it replaces the entire invocation with a literal push, so
    /// without this boundary a command-table mutation in an earlier argument
    /// of the same active command can leave the later fold executing stale
    /// semantics. The explicit source text lets the VM replay ordinary Tcl
    /// dispatch and resume after the stale folded instructions.
    ///
    /// This is a nested boundary, not a new source-command owner. Its absolute
    /// span/line continue to identify the enclosing command for diagnostics,
    /// while `source_cmd_text` is the exact bracket interior to replay.
    pub(crate) fn begin_consumed_inline_command(&mut self, text: &str) -> String {
        let end = self.fresh_label("inline_cmd_end");
        let start = self.emit_comment(
            Op::START_CMD,
            vec![Operand::Label(end.clone()), Operand::Imm(1)],
            "",
        );
        if let Some(instruction) = self.instructions.get_mut(start) {
            text.clone_into(&mut instruction.source_cmd_text);
            instruction.source_command_boundary = SourceCommandBoundary::InlineReplay;
        }
        self.cmd_index += 1;
        end
    }

    /// Whether the next command gets a `startCommand`: C leaves it out where
    /// the command begins the bytecode, where entry has just checked it.
    pub(crate) fn past_entry(&self) -> bool {
        !self.instructions.is_empty()
    }

    /// Begin a compiled nested command as C's `TclCompileScript` does: where
    /// no instruction has been emitted yet, or the last one is already a
    /// `startCommand`, the command starts on that instruction (C's
    /// `atCmdStart`), so it gets no marker of its own and the one there counts
    /// it. Otherwise it opens a [consumed inline
    /// command](Self::begin_consumed_inline_command). Nothing has run between
    /// a shared start and this command, so replaying from there is exact.
    /// `word` is the substitution as written; its bracket interior is what a
    /// replay evaluates.
    pub(crate) fn begin_nested_compiled_command(&mut self, word: &str) -> Option<String> {
        let word = word.trim();
        let text = word
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(word);
        match self.instructions.last_mut() {
            None => None,
            Some(last) if last.op == Op::START_CMD => {
                if let Some(Operand::Imm(count)) = last.operands.get_mut(1) {
                    *count += 1;
                }
                self.cmd_index += 1;
                None
            }
            Some(_) => Some(self.begin_consumed_inline_command(text)),
        }
    }

    /// The construct that instructions emitted now belong to, for
    /// [`Self::set_current_command`] after an inline body.
    pub(crate) const fn current_command(&self) -> (Option<Span>, bool) {
        (self.current_span, self.current_span_is_command)
    }

    pub(crate) const fn set_current_command(&mut self, command: (Option<Span>, bool)) {
        (self.current_span, self.current_span_is_command) = command;
    }

    /// The surface text of the construct at `current_span`, for `errorInfo`.
    /// Empty when no span is set or no source was supplied.
    ///
    /// The whole command, with the closer its span leaves out
    /// ([`structured::command_text`]).
    fn span_text(&self) -> String {
        match self.current_span {
            Some(span) => structured::command_text(&self.source, span).to_owned(),
            None => String::new(),
        }
    }

    /// The whole Tcl command represented by [`Self::current_span`], or empty
    /// when the span belongs only to compiler-generated control machinery.
    /// C logs a command's source through any whitespace before its
    /// terminator (`error x }` names `error x `); `None` when there is none.
    fn trailing_space_error_info(&self, text: &str) -> Option<tcl_bytecode::ErrorInfoCommand> {
        let span = self.current_span.filter(|_| !text.is_empty())?;
        let trailing = self.space_after(span);
        (!trailing.is_empty()).then(|| tcl_bytecode::ErrorInfoCommand {
            text: format!("{text}{trailing}"),
            line: self.span_line(),
            offset: 0,
            nested: false,
            enclosing: Vec::new(),
        })
    }

    /// The word separators between `span` and the terminator after it, by
    /// this dialect's grammar.
    fn space_after(&self, span: Span) -> &str {
        let separators = self.lexer_config().word_separators;
        // A bare word's script ends with the word: `bad` in `if 1 bad ; list`.
        let before = self.source.get(..span.start() as usize).unwrap_or("");
        let before = before.trim_end_matches(|c: char| {
            u8::try_from(c).is_ok_and(|byte| separators.is_separator(byte))
        });
        if before.ends_with("\\\n")
            || !(before.is_empty() || before.ends_with(['\n', '\r', ';', '{', '[', '"']))
        {
            return "";
        }
        let rest = self.source.get(self.command_end(span)..).unwrap_or("");
        let end = rest
            .bytes()
            .position(|byte| !separators.is_separator(byte))
            .unwrap_or(rest.len());
        &rest[..end]
    }

    /// [`Self::source_text`] through the whitespace before the command's
    /// terminator, as C's `errorInfo` names a command.
    pub(crate) fn error_info_source_text(&self, span: Span) -> String {
        let start = span.start() as usize;
        let text = self.source.get(start..self.command_end(span)).unwrap_or("");
        format!("{text}{}", self.space_after(span))
    }

    /// Where the command at `span` ends, its last word's closer included.
    fn command_end(&self, span: Span) -> usize {
        span.start() as usize + structured::command_text(&self.source, span).len()
    }

    /// Name the command inside the substitution `spelling` (`[cmd …]`) in
    /// the `errorInfo` of every instruction emitted for it from `start`, as
    /// C logs the inner command rather than the enclosing statement. A more
    /// deeply nested substitution's stamp is kept. The line is that of the
    /// inner command's first word when its `tokens` place it.
    pub(crate) fn stamp_substitution_error_info(
        &mut self,
        start: usize,
        spelling: &str,
        tokens: Option<&crate::ir::CommandTokens>,
        site: Option<Span>,
    ) {
        let Some(inner) = spelling
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        else {
            return;
        };
        let separators = self.lexer_config().word_separators;
        let text = inner.trim_start_matches(|c: char| {
            c == '\n' || u8::try_from(c).is_ok_and(|byte| separators.is_separator(byte))
        });
        if text.trim().is_empty() {
            return;
        }
        let statement = self.command_span_text();
        let leading =
            u32::try_from(inner[..inner.len() - text.len()].matches('\n').count()).unwrap_or(0);
        let start_line = site.map_or_else(
            || {
                self.statement_line_of(spelling)
                    .unwrap_or_else(|| self.span_line())
            },
            |site| self.source_line(site),
        );
        let line = tokens
            .and_then(|tokens| tokens.argv.first())
            .map(|word| self.source_line(*word))
            .filter(|&line| line != 0)
            .unwrap_or(start_line + leading);
        let offset = self.statement_offset_of(spelling, text);
        // Evaluated directly, each substitution is a script of its own that
        // the enclosing one logs again as the error leaves it.
        let direct = self.direct_statement_error_info();
        // An inlined body inside the substitution names its own commands.
        for instruction in self
            .instructions
            .iter_mut()
            .skip(start)
            .filter(|instruction| instruction.source_cmd_text == statement)
        {
            match instruction.error_info_command.as_mut() {
                Some(command) if command.nested => {
                    if direct.is_some() {
                        let at = command.enclosing.len().saturating_sub(1);
                        command.enclosing.insert(at, (text.to_owned(), line));
                    }
                }
                _ => {
                    instruction.error_info_command = Some(tcl_bytecode::ErrorInfoCommand {
                        text: text.to_owned(),
                        line,
                        offset,
                        nested: true,
                        enclosing: direct.iter().cloned().collect(),
                    });
                }
            }
        }
    }

    /// The line `spelling` starts on, looked for from the word being emitted
    /// and else from the command's start: the estimate for a substitution
    /// emitted without its source site. `None` when the command does not hold
    /// it.
    pub(crate) fn statement_line_of(&self, spelling: &str) -> Option<u32> {
        let text = self.command_being_emitted();
        let at = find_from(text, spelling, self.word_place().start)?;
        let before = u32::try_from(text[..at].matches('\n').count()).unwrap_or(0);
        let inline = self.inline_command.as_ref().map_or(0, |_| self.inline_line);
        Some(self.span_line() + inline + before)
    }

    /// Where `text`, the command in the substitution `spelling`, is in the
    /// statement being emitted.
    fn statement_offset_of(&self, spelling: &str, text: &str) -> u32 {
        let command = self.command_being_emitted();
        self.command_start()
            .zip(find_from(command, spelling, self.word_place().start))
            .and_then(|(start, at)| {
                u32::try_from(start + at + spelling.len() - 1 - text.len()).ok()
            })
            .unwrap_or(0)
    }

    fn command_start(&self) -> Option<usize> {
        match self.inline_command {
            Some(_) => self.inline_start,
            None => Some(0),
        }
    }

    /// Where `body`, a script `line` lines below the start of the command being
    /// emitted, is in the statement.
    pub(crate) fn body_start(&self, body: &str, line: u32) -> Option<usize> {
        let command = self.command_being_emitted();
        let from = match line.checked_sub(1) {
            Some(before) => command.match_indices('\n').nth(before as usize)?.0 + 1,
            None => 0,
        };
        let at = command.get(from..)?.find(body)?;
        Some(self.command_start()? + from + at)
    }

    /// The text of the command being emitted, the inlined one where there is
    /// one.
    fn command_being_emitted(&self) -> &str {
        match (&self.inline_command, self.current_span) {
            (Some(command), _) => command,
            (None, Some(span)) if self.current_span_is_command => {
                structured::command_text(&self.source, span)
            }
            _ => "",
        }
    }

    fn word_place(&self) -> WordPlace {
        Some(self.word_place)
            .filter(|place| place.statement == self.current_span)
            .unwrap_or_default()
    }

    /// Note that `word` is emitted now: the next copy of it in the command.
    /// Returns what [`Self::leave_word`] takes.
    pub(crate) fn enter_word(&mut self, word: &str, braced: bool) -> Option<(WordPlace, usize)> {
        if braced || !word.contains('[') {
            return None;
        }
        let outer = self.word_place();
        let start = find_from(self.command_being_emitted(), word, outer.next)?;
        self.word_place = WordPlace {
            start,
            next: start,
            statement: self.current_span,
        };
        Some((outer, start + word.len()))
    }

    pub(crate) fn leave_word(&mut self, entered: Option<(WordPlace, usize)>) {
        if let Some((outer, next)) = entered {
            self.word_place = WordPlace {
                next,
                statement: self.current_span,
                ..outer
            };
        }
    }

    /// Whether the statement being emitted is one the release evaluates
    /// without compiling it.
    pub(crate) fn in_direct_statement(&self) -> bool {
        self.current_span
            .is_some_and(|span| self.current_span_is_command && self.evaluates_directly(span))
    }

    /// The command `errorInfo` names for the statement being emitted when
    /// the release evaluates it without compiling it.
    fn direct_statement_error_info(&self) -> Option<(String, u32)> {
        self.current_span
            .filter(|_| self.in_direct_statement())
            .map(|span| (self.error_info_source_text(span), self.span_line()))
    }

    /// A substitution of several commands runs as a script of its own: in a
    /// directly evaluated statement, the statement logs its error again.
    pub(crate) fn stamp_substitution_script(&mut self, start: usize) {
        let Some(statement) = self.direct_statement_error_info() else {
            return;
        };
        let text = self.command_span_text();
        for instruction in self
            .instructions
            .iter_mut()
            .skip(start)
            .filter(|instruction| instruction.source_cmd_text == text)
        {
            if instruction
                .error_info_command
                .as_ref()
                .is_none_or(|command| !command.nested)
            {
                let (text, line) = instruction.error_info_text();
                instruction.error_info_command = Some(tcl_bytecode::ErrorInfoCommand {
                    text: text.to_owned(),
                    line,
                    offset: 0,
                    nested: true,
                    enclosing: vec![statement.clone()],
                });
            }
        }
    }

    pub(crate) fn command_span_text(&self) -> String {
        if self.current_span_is_command {
            self.span_text()
        } else {
            String::new()
        }
    }

    /// The surface text of an explicit `span` within the module source — for
    /// inline-body error regions, whose enclosing command's span differs from the
    /// per-instruction `current_span`. Empty when no source was supplied.
    pub(crate) fn source_text(&self, span: Span) -> String {
        let (s, e) = (span.start() as usize, span.end() as usize);
        self.source.get(s..e).unwrap_or("").to_string()
    }

    /// The 1-based source line of an explicit `span`'s start (its first byte).
    /// `0` when no source was supplied (the span can't be located).
    pub(crate) fn source_line(&self, span: Span) -> u32 {
        if self.source.is_empty() {
            return 0;
        }
        self.line_at(span.start())
    }

    /// The indexed 1-based line containing `offset`.
    fn line_at(&self, offset: u32) -> u32 {
        let Some(line_index) = &self.line_index else {
            return 1;
        };
        if usize::try_from(offset).map_or(true, |offset| offset > self.source.len()) {
            return 1;
        }
        line_index.position_at(offset).line.saturating_add(1)
    }

    /// The 1-based line of `current_span` within the module source — the line a
    /// command reports in `errorInfo` (`(procedure … line N)` / `("while" body
    /// line N)`). `0` when no span is available. A hand-built context with a
    /// span but no source falls back to line one.
    fn span_line(&self) -> u32 {
        match self.current_span {
            Some(sp) => self.line_at(sp.start()),
            None => 0,
        }
    }

    /// Append an instruction, returning its index in the stream.
    pub fn emit(&mut self, op: Op, operands: Vec<Operand>) -> usize {
        let idx = self.instructions.len();
        let mut instr = Instruction::new(op, operands);
        instr.source_span = self.current_span;
        instr.evaluation = self.command_evaluation();
        instr.source_cmd_text = self.command_span_text();
        instr.source_line = self.span_line();
        instr.error_info_command = self.trailing_space_error_info(&instr.source_cmd_text);
        if !instr.source_cmd_text.is_empty() {
            instr
                .source_command_namespace
                .clone_from(&self.current_command_namespace);
        }
        instr.source_command_boundary =
            (op == Op::START_CMD && !instr.source_cmd_text.is_empty()).into();
        self.instructions.push(instr);
        idx
    }

    /// Append an instruction with a comment, returning its index.
    pub fn emit_comment(&mut self, op: Op, operands: Vec<Operand>, comment: &str) -> usize {
        let idx = self.instructions.len();
        let mut instr = Instruction::new(op, operands);
        comment.clone_into(&mut instr.comment);
        instr.source_span = self.current_span;
        instr.evaluation = self.command_evaluation();
        instr.source_cmd_text = self.command_span_text();
        instr.source_line = self.span_line();
        instr.error_info_command = self.trailing_space_error_info(&instr.source_cmd_text);
        if !instr.source_cmd_text.is_empty() {
            instr
                .source_command_namespace
                .clone_from(&self.current_command_namespace);
        }
        instr.source_command_boundary =
            (op == Op::START_CMD && !instr.source_cmd_text.is_empty()).into();
        self.instructions.push(instr);
        idx
    }

    /// Mark an emitted instruction as the start of a control completion's
    /// option scope. The marker stays out-of-band so Tcl bytecode layout and
    /// disassembly remain stable while every runtime consumer sees the same
    /// typed policy.
    pub(crate) fn mark_completion_option_scope(
        &mut self,
        instruction: usize,
        policy: tcl_runtime_api::completion_options::ControlOptionPolicy,
    ) {
        self.instructions[instruction].completion_option_scope = Some(policy.activation);
    }

    /// Generate a unique label name with the given prefix. The `.` keeps it apart
    /// from the CFG's block names, `<prefix>_<n>`, which are labels too.
    #[must_use]
    pub fn fresh_label(&mut self, prefix: &str) -> String {
        let n = self.label_counter;
        self.label_counter += 1;
        format!("{prefix}.{n}")
    }

    /// Record that a label points to the *next* instruction to be emitted.
    pub fn place_label(&mut self, label: &str) {
        self.label_positions
            .insert(label.to_owned(), self.instructions.len());
    }

    /// Consume the context and produce a [`FunctionAsm`].
    #[must_use]
    pub fn into_function_asm(self, name: String) -> FunctionAsm {
        // Convert label_positions (instruction indices) to byte offsets.
        // Before layout, labels map to instruction indices.
        let encoding = self.operand_encoding();
        let labels = self.label_positions.into_iter().collect();
        FunctionAsm {
            name,
            literals: self.literals,
            lvt: self.lvt,
            instructions: self.instructions,
            labels,
            loop_targets: HashMap::new(),
            body_base_line: 0,
            proc_body_src: None,
            error_regions: Vec::new(),
            plain_command_dispatch: self.plain_command_dispatch,
            command_bindings: self.command_binding_requirements.into_iter().collect(),
            procedure_bindings: Vec::new(),
            site_claims: self.site_claim_requirements.into_iter().collect(),
            encoding,
        }
    }
}

/// A command binding a specialised site relies on, and the rung-2 claim that
/// must hold beside it when the binding reached a builtin through a pack
/// command's `alias_of` ([`crate::site_claims::builtin_alias_claim`]).
#[derive(Debug, Clone)]
pub(crate) struct SiteBinding {
    pub(crate) binding: tcl_runtime_api::CommandBindingIdentity,
    pub(crate) claim: Option<tcl_runtime_api::SiteClaim>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_lines_are_indexed_at_byte_boundaries() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.set_source("alpha\nβeta\n\ngamma");

        for (offset, expected) in [(0, 1), (5, 1), (6, 2), (11, 2), (12, 3), (13, 4)] {
            assert_eq!(ctx.source_line(Span::empty(offset)), expected, "{offset}");
        }

        assert_eq!(ctx.source_line(Span::empty(99)), 1);

        ctx.current_span = Some(Span::empty(13));
        let instruction = ctx.emit(Op::NOP, Vec::new());
        assert_eq!(ctx.instructions[instruction].source_line, 4);

        let mut empty = CodegenCtx::new(false, &[], &registry);
        assert_eq!(empty.source_line(Span::empty(0)), 0);
        empty.current_span = Some(Span::empty(0));
        let instruction = empty.emit(Op::NOP, Vec::new());
        assert_eq!(empty.instructions[instruction].source_line, 1);

        let source: std::rc::Rc<str> = "shared\nsource".into();
        let source_clone = std::rc::Rc::clone(&source);
        let line_index = tcl_lexer::LineIndex::new(&source);
        let line_index_clone = line_index.clone();
        let mut shared = CodegenCtx::new(false, &[], &registry);
        shared.set_indexed_source(source, line_index);
        assert!(std::rc::Rc::ptr_eq(&shared.source, &source_clone));
        assert!(
            shared
                .line_index
                .as_ref()
                .is_some_and(|index| index.shares_storage_with(&line_index_clone)),
        );
    }
}
