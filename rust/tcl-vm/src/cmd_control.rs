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

//! Control-flow *fallback* commands — `if` / `while` / `for` / `foreach` /
//! `lmap`.
//!
//! The VM compiles these inline for the static, literal forms; this module
//! supplies the **runtime command** forms the codegen falls back to when a
//! construct cannot be inlined — a computed command name (`set z if; $z …`), a
//! dynamic/computed body, or a malformed-grammar barrier. Without them the VM
//! reports `invalid command name "if"` for every such case (the bulk of the
//! `if`/`while` tcltest gap vs. the tree-walking `runtime/rust`).
//!
//! They mirror C's `Tcl_IfObjCmd`/`Tcl_WhileObjCmd`/`Tcl_ForObjCmd` /
//! `EachloopCmd` and `runtime/rust`'s `cmd_control.rs`, evaluating bodies as
//! transparent scripts (`break`/`continue`/`return` propagate) in the current
//! frame via [`Vm::eval_source`], and conditions as Tcl expressions via
//! [`Vm::eval_expr`]. Semantics pinned against tclsh 9.0.

use tcl_runtime_api::native_each_loop::NativeEachLoopKind;
use tcl_runtime_api::{Code, Completion};

use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("if", cmd_if);
    vm.register_stock_builtin("while", cmd_while);
    vm.register_stock_builtin("for", cmd_for);
    vm.register_stock_builtin("foreach", cmd_foreach);
    vm.register_stock_builtin("lmap", cmd_lmap);
    vm.register_stock_builtin("lfilter", cmd_lfilter);
}

/// `wrong # args: no script following "<token>" argument` (C's `missingScript`).
fn no_script_following(token: &str) -> ControlStep {
    ControlStep::WrongArguments(format!(
        "wrong # args: no script following \"{token}\" argument"
    ))
}

// if

/// `if expr1 ?then? body1 elseif expr2 ?then? body2 ... ?else? ?bodyN?`.
fn cmd_if(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take();
    let called = vm
        .invoked_name_value()
        .unwrap_or_else(|| Value::string("if"));
    vm.pending.control =
        Some(ControlState::if_command(called, args.to_vec()).compiled_as(compiled));
    ok(Value::empty())
}

// while

/// `while test body`.
fn cmd_while(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take();
    if args.len() != 2 {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"while test command\"",
        );
    }
    vm.pending.control =
        Some(ControlState::while_loop(args[0].clone(), args[1].clone()).compiled_as(compiled));
    ok(Value::empty())
}

// for

/// `for start test next body`.
fn cmd_for(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take();
    if args.len() != 4 {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"for start test next command\"",
        );
    }
    vm.pending.control = Some(ControlState::for_loop(args).compiled_as(compiled));
    ok(Value::empty())
}

// foreach / lmap

/// `foreach varList list ?varList list ...? body`.
fn cmd_foreach(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    each_loop(vm, args, NativeEachLoopKind::Foreach)
}

/// `lmap varList list ?varList list ...? body` — `foreach` that collects each
/// (non-`continue`) body result into a list and returns it.
fn cmd_lmap(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    each_loop(vm, args, NativeEachLoopKind::Lmap)
}

/// `lfilter varList list ?varList list ...? body` keeps the first value of
/// each iteration whose body result is true.
fn cmd_lfilter(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    each_loop(vm, args, NativeEachLoopKind::Lfilter)
}

fn each_empty_result(
    vm: &mut Vm,
    live_iterators: bool,
    kind: NativeEachLoopKind,
) -> Result<Option<crate::exec::EachLoopRoot>, Completion<Value>> {
    use crate::exec::EachLoopRoot;
    let original = if live_iterators {
        match vm.native_jim_object_context() {
            Ok(context) => Some(if kind == NativeEachLoopKind::Lmap {
                EachLoopRoot::Original(context.empty_object().native_lifetime_lease())
            } else {
                // Jim's foreach resultObj owns emptyObj; lmap owns a List
                // instead and only borrows emptyObj when padding variables.
                EachLoopRoot::Header(context.empty_object().clone())
            }),
            Err(error) => return Err(crate::command::completion_from_cmd_error(vm, error.into())),
        }
    } else {
        None
    };
    Ok(original)
}

fn prepare_each_loop_group(
    vm: &mut Vm,
    pair: &[Value; 2],
    recipe: tcl_runtime_api::native_each_loop::NativeEachLoopRecipe,
    strings: tcl_syntax::native_string::NativeStringProtocol,
    kind: NativeEachLoopKind,
    empty_variables: &mut bool,
) -> Result<crate::exec::EachLoopGroup, Completion<Value>> {
    use crate::exec::{EachLoopGroup, EachLoopRoot};
    let variable_root = if recipe.copies_headers() {
        match pair[0].native_list_copy(strings) {
            Ok(root) => EachLoopRoot::Header(root),
            Err(error) => return Err(crate::command::completion_from_cmd_error(vm, error.into())),
        }
    } else {
        EachLoopRoot::Original(pair[0].native_lifetime_lease())
    };
    let variables = match vm.native_object_list_elements_in(variable_root.value(), strings) {
        Ok(items) => items,
        Err(error) => return Err(crate::command::completion_from_cmd_error(vm, error.into())),
    };
    *empty_variables |= variables.is_empty();
    if variables.is_empty() && !recipe.live_iterators() {
        return Err(crate::command::completion_from_cmd_error(
            vm,
            tcl_cmd_core::native_each_loop::empty_variables(recipe, kind),
        ));
    }
    let value_root = if recipe.copies_headers() {
        match pair[1].native_list_copy(strings) {
            Ok(root) => EachLoopRoot::Header(root),
            Err(error) => return Err(crate::command::completion_from_cmd_error(vm, error.into())),
        }
    } else {
        EachLoopRoot::Original(pair[1].native_lifetime_lease())
    };
    let values = if recipe.live_iterators() {
        None
    } else {
        match vm.native_object_list_elements_in(value_root.value(), strings) {
            Ok(items) => Some(items),
            Err(error) => return Err(crate::command::completion_from_cmd_error(vm, error.into())),
        }
    };
    Ok(EachLoopGroup {
        variables: variable_root,
        values: value_root,
        variable_items: Some(variables),
        value_items: values,
    })
}

/// Generic loops retain actual argument objects and prepare the body only after
/// the selected native setter sequence reaches an iteration.
fn each_loop(vm: &mut Vm, args: &[Value], kind: NativeEachLoopKind) -> Completion<Value> {
    if args.len() < 3 || args.len() % 2 != 1 {
        return crate::command::native_wrong_arguments_message(
            vm,
            format!(
                "wrong # args: should be \"{} varList list ?varList list ...? command\"",
                kind.name()
            ),
        );
    }
    let Some(strings) = vm.object_protocol() else {
        return vm
            .refuse_host_command("native each-loop List storage protocol is unavailable".into());
    };
    // The loop copies or refetches its lists by the recipe of the objects it walks.
    let dialect = strings.tcl_version().map_or_else(
        || vm.actual_native_invocation_dialect(),
        tcl_native_model::InvocationDialect::for_version,
    );
    let Some(protocol) = dialect.native_each_loop_protocol(kind) else {
        return vm.refuse_host_command("native generic each-loop protocol is unavailable".into());
    };
    let recipe = protocol.recipe();
    let mut groups = Vec::new();
    let mut lengths = Vec::new();
    let mut empty_variables = false;
    for pair in args[..args.len() - 1].as_chunks::<2>().0 {
        let group =
            match prepare_each_loop_group(vm, pair, recipe, strings, kind, &mut empty_variables) {
                Ok(group) => group,
                Err(error) => return error,
            };
        lengths.push((
            group
                .variable_items
                .as_ref()
                .expect("prepared variable list")
                .len(),
            group.value_items.as_ref().map_or(0, |items| items.len()),
        ));
        groups.push(group);
    }
    if empty_variables {
        return crate::command::completion_from_cmd_error(
            vm,
            tcl_cmd_core::native_each_loop::empty_variables(recipe, kind),
        );
    }
    let jim_empty = match each_empty_result(vm, recipe.live_iterators(), kind) {
        Ok(original) => original,
        Err(error) => return error,
    };
    vm.pending.each_loop = Some(crate::exec::EachLoopReq {
        protocol,
        groups,
        cursor: tcl_cmd_core::native_each_loop::EachLoopState::new(recipe, kind, lengths),
        body: args[args.len() - 1].native_lifetime_lease(),
        _arguments: vm
            .native_invocation
            .arguments
            .as_ref()
            .filter(|words| {
                words.len() == args.len() + 1
                    && words[1..]
                        .iter()
                        .zip(args)
                        .all(|(left, right)| left.is_same_object(right))
            })
            .map(crate::NativeListItems::lifetime_view),
        jim_empty,
        invocation: None,
    });
    ok(Value::empty())
}

/// Runtime controls are continuations on the interpreter activation stack.
/// Their scripts keep real Tcl frames and may suspend without native re-entry.
pub(crate) struct ControlState {
    kind: ControlKind,
    phase: ControlPhase,
    finished: Option<Completion<Value>>,
    /// How the emulated release compiles this command
    /// ([`tcl_bytecode::Instruction::release_compiled`]); `None` for a command
    /// it runs. A compiled command's literal scripts are inline code, whose
    /// error logs only its innermost command; its script word is evaluated
    /// (`INST_EVAL_STK`) as a level of its own.
    compiled: Option<tcl_bytecode::ReleaseCompiled>,
    /// The error this command finished with leaves the command that invoked
    /// it to log (`invoked from within "while …"`).
    logs_invoker: bool,
}

enum ControlKind {
    ObjectEval {
        original: Value,
        words: crate::NativeListItems,
        label: &'static str,
        restore: Option<Box<crate::interp::SelectedFrameRestore>>,
        report_body_frame: bool,
        /// A command's words invoked in its place, which no error log or
        /// `info frame` shows.
        forwarded: bool,
    },
    If {
        arguments: Vec<Value>,
        cursor: usize,
        /// The word an expression is expected after.
        clause: Value,
        tail: bool,
        chosen: Option<Value>,
        condition_body: Option<Value>,
    },
    While {
        condition: Value,
        body: Value,
    },
    For {
        start: Value,
        condition: Value,
        next: Value,
        body: Value,
    },
}

#[derive(Clone, Copy)]
enum ControlPhase {
    ObjectCommand,
    AwaitObjectCommand,
    IfScan,
    Start,
    Condition,
    Body,
    Next,
    AwaitStart,
    AwaitCondition,
    AwaitBody,
    AwaitNext,
    Done,
}

/// The frame a clause of a command the release runs adds on an error.
#[derive(Clone, Copy)]
enum ClauseFrame {
    /// `("<name>" body line N)`.
    Body(&'static str),
    /// `(<text>)`.
    Text(&'static str),
}

pub(crate) enum ControlStep {
    Invocation(crate::NativeListItems),
    ResumeInvocation,
    Expression(Value),
    Script(Value),
    Complete(Completion<Value>),
    WrongArguments(String),
}

impl ControlState {
    pub(crate) fn selected_frame_restore(&self) -> Option<&crate::interp::SelectedFrameRestore> {
        match &self.kind {
            ControlKind::ObjectEval { restore, .. } => restore.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn take_selected_frame_restore(
        &mut self,
    ) -> Option<crate::interp::SelectedFrameRestore> {
        match &mut self.kind {
            ControlKind::ObjectEval { restore, .. } => restore.take().map(|restore| *restore),
            _ => None,
        }
    }

    pub(crate) fn object_eval(
        original: Value,
        words: crate::NativeListItems,
        label: &'static str,
        restore: Option<crate::interp::SelectedFrameRestore>,
    ) -> Self {
        Self {
            kind: ControlKind::ObjectEval {
                original,
                words,
                label,
                restore: restore.map(Box::new),
                report_body_frame: true,
                forwarded: false,
            },
            phase: ControlPhase::ObjectCommand,
            finished: None,
            compiled: None,
            logs_invoker: false,
        }
    }

    pub(crate) fn object_body_eval(original: Value, words: crate::NativeListItems) -> Self {
        let mut state = Self::object_eval(original, words, "foreach", None);
        if let ControlKind::ObjectEval {
            report_body_frame, ..
        } = &mut state.kind
        {
            *report_body_frame = false;
        }
        state
    }

    /// Invoke `words` in place of the command that forwards to them.
    pub(crate) fn forwarded_invocation(words: crate::NativeListItems) -> Self {
        let mut state = Self::object_body_eval(Value::empty(), words);
        if let ControlKind::ObjectEval { forwarded, .. } = &mut state.kind {
            *forwarded = true;
        }
        state
    }

    /// Where `info frame` places the command this state runs itself.
    pub(crate) fn frame_location(&self) -> crate::cmd_frames::ScriptFrame {
        match &self.kind {
            ControlKind::ObjectEval {
                original,
                label,
                forwarded: false,
                ..
            } => crate::cmd_frames::ScriptFrame::List {
                command: original.clone(),
                uplevel: *label == "uplevel",
            },
            _ => crate::cmd_frames::ScriptFrame::Transparent,
        }
    }

    pub(crate) fn original_object_invocation(&self) -> Option<&[Value]> {
        match &self.kind {
            ControlKind::ObjectEval {
                words,
                forwarded: false,
                ..
            } => Some(words),
            _ => None,
        }
    }

    pub(crate) fn take_object_context(
        &mut self,
    ) -> Option<(&'static str, Option<crate::interp::SelectedFrameRestore>)> {
        match &mut self.kind {
            ControlKind::ObjectEval {
                original,
                label,
                restore,
                report_body_frame,
                ..
            } => {
                // The activation keeps the original container even if a callback
                // replaces its internal representation during dispatch.
                let _ = original;
                report_body_frame.then(|| (*label, restore.take().map(|restore| *restore)))
            }
            _ => None,
        }
    }

    fn if_command(called: Value, arguments: Vec<Value>) -> Self {
        Self {
            kind: ControlKind::If {
                arguments,
                cursor: 0,
                clause: called,
                tail: false,
                chosen: None,
                condition_body: None,
            },
            phase: ControlPhase::IfScan,
            finished: None,
            compiled: None,
            logs_invoker: false,
        }
    }
    fn while_loop(condition: Value, body: Value) -> Self {
        Self {
            kind: ControlKind::While { condition, body },
            phase: ControlPhase::Condition,
            finished: None,
            compiled: None,
            logs_invoker: false,
        }
    }
    fn for_loop(arguments: &[Value]) -> Self {
        Self {
            kind: ControlKind::For {
                start: arguments[0].clone(),
                condition: arguments[1].clone(),
                next: arguments[2].clone(),
                body: arguments[3].clone(),
            },
            phase: ControlPhase::Start,
            finished: None,
            compiled: None,
            logs_invoker: false,
        }
    }
    fn finish(&mut self, completion: Completion<Value>) {
        self.finished = Some(completion);
        self.phase = ControlPhase::Done;
    }

    /// The word index of a loop's test (`None` for `if`, whose tests sit at
    /// any index).
    fn condition_word(&self) -> Option<u8> {
        match self.kind {
            ControlKind::While { .. } => Some(1),
            ControlKind::For { .. } => Some(2),
            ControlKind::If { .. } | ControlKind::ObjectEval { .. } => None,
        }
    }

    fn compiled_as(mut self, compiled: Option<tcl_bytecode::ReleaseCompiled>) -> Self {
        self.compiled = compiled;
        self
    }

    /// Whether the error this command finished with is logged next by the
    /// command that invoked it.
    pub(crate) fn logs_invoking_command(&self) -> bool {
        self.logs_invoker
    }

    /// The error of the wrong arguments `message` names, which the command
    /// that invoked this one logs.
    pub(crate) fn wrong_arguments(&mut self, vm: &mut Vm, message: String) -> Completion<Value> {
        self.logs_invoker = true;
        crate::command::native_wrong_arguments_message(vm, message)
    }

    /// Finish with a clause's failure. `word` is the clause's word index
    /// (counting the command word), `frame` the frame the command adds when
    /// the release runs it (`Tcl_WhileObjCmd`'s `("while" body line N)`,
    /// `Tcl_ForObjCmd`'s `("for" initial command)`). A command the release
    /// compiled logs nothing of its own: an error in an inline clause is
    /// logged once, one in its evaluated script word by the command.
    fn fail(
        &mut self,
        vm: &mut Vm,
        completion: Completion<Value>,
        word: Option<u8>,
        frame: Option<ClauseFrame>,
    ) {
        if completion.code == Code::Error {
            match self.compiled {
                Some(compiled) if word.is_none() || compiled.script_word != word => {
                    vm.mark_error_logged();
                }
                Some(_) => self.logs_invoker = true,
                None => {
                    match frame {
                        Some(ClauseFrame::Body(name)) => vm.append_body_frame(name),
                        Some(ClauseFrame::Text(text)) => vm.append_frame_text(text),
                        None => {}
                    }
                    self.logs_invoker = true;
                }
            }
        }
        self.finish(completion);
    }
    pub(crate) fn accept(&mut self, vm: &mut Vm, completion: Completion<Value>) {
        match self.phase {
            ControlPhase::AwaitObjectCommand => self.finish(completion),
            ControlPhase::AwaitCondition => {
                let word = self.condition_word();
                if completion.code != Code::Ok {
                    self.fail(vm, completion, word, None);
                    return;
                }
                let value =
                    match crate::expr::expression_boolean_for_vm(vm, &completion.result, tcl_native_model::native_boolean_truth::NativeBooleanExpressionResultProduction::PublicExpressionApi) {
                        Ok(value) => value,
                        Err(error) => {
                            let completion = crate::command::completion_from_tcl_error(vm, error);
                            self.fail(vm, completion, word, None);
                            return;
                        }
                    };
                match &mut self.kind {
                    ControlKind::If {
                        chosen,
                        condition_body,
                        ..
                    } => {
                        if value {
                            *chosen = condition_body.take();
                        }
                        self.phase = ControlPhase::IfScan;
                    }
                    ControlKind::ObjectEval { .. } => unreachable!(),
                    ControlKind::While { .. } | ControlKind::For { .. } => {
                        if value {
                            self.phase = ControlPhase::Body;
                        } else {
                            self.finish(ok(Value::empty()));
                        }
                    }
                }
            }
            ControlPhase::AwaitStart => {
                if completion.code == Code::Ok {
                    self.phase = ControlPhase::Condition;
                } else {
                    self.fail(
                        vm,
                        completion,
                        Some(1),
                        Some(ClauseFrame::Text("\"for\" initial command")),
                    );
                }
            }
            ControlPhase::AwaitNext => match completion.code {
                Code::Ok => self.phase = ControlPhase::Condition,
                Code::Break => self.finish(ok(Value::empty())),
                _ => self.fail(
                    vm,
                    completion,
                    Some(3),
                    Some(ClauseFrame::Text("\"for\" loop-end command")),
                ),
            },
            ControlPhase::AwaitBody => {
                let (name, word) = match self.kind {
                    ControlKind::If { .. } => {
                        self.fail(vm, completion, None, None);
                        return;
                    }
                    ControlKind::ObjectEval { .. } => unreachable!(),
                    ControlKind::While { .. } => ("while", 2),
                    ControlKind::For { .. } => ("for", 4),
                };
                match completion.code {
                    Code::Ok | Code::Continue => {
                        self.phase = if matches!(self.kind, ControlKind::For { .. }) {
                            ControlPhase::Next
                        } else {
                            ControlPhase::Condition
                        };
                    }
                    Code::Break => self.finish(ok(Value::empty())),
                    Code::Error => {
                        self.fail(vm, completion, Some(word), Some(ClauseFrame::Body(name)));
                    }
                    _ => self.finish(completion),
                }
            }
            _ => {
                self.finish(err("invalid native control continuation"));
            }
        }
    }
    pub(crate) fn next(&mut self) -> ControlStep {
        match self.phase {
            ControlPhase::ObjectCommand => {
                let ControlKind::ObjectEval { words, .. } = &self.kind else {
                    unreachable!()
                };
                self.phase = ControlPhase::AwaitObjectCommand;
                ControlStep::Invocation(words.lifetime_view())
            }
            ControlPhase::AwaitObjectCommand => ControlStep::ResumeInvocation,
            ControlPhase::Done => {
                ControlStep::Complete(self.finished.take().unwrap_or_else(|| ok(Value::empty())))
            }
            ControlPhase::Start => {
                let ControlKind::For { start, .. } = &self.kind else {
                    unreachable!()
                };
                self.phase = ControlPhase::AwaitStart;
                ControlStep::Script(start.clone())
            }
            ControlPhase::Condition => {
                let condition = match &self.kind {
                    ControlKind::While { condition, .. } | ControlKind::For { condition, .. } => {
                        condition.clone()
                    }
                    ControlKind::If { .. } | ControlKind::ObjectEval { .. } => unreachable!(),
                };
                self.phase = ControlPhase::AwaitCondition;
                ControlStep::Expression(condition)
            }
            ControlPhase::Body => {
                let body = match &self.kind {
                    ControlKind::While { body, .. } | ControlKind::For { body, .. } => body.clone(),
                    ControlKind::If { chosen, .. } => chosen.clone().unwrap_or_else(Value::empty),
                    ControlKind::ObjectEval { .. } => unreachable!(),
                };
                self.phase = ControlPhase::AwaitBody;
                ControlStep::Script(body)
            }
            ControlPhase::Next => {
                let ControlKind::For { next, .. } = &self.kind else {
                    unreachable!()
                };
                self.phase = ControlPhase::AwaitNext;
                ControlStep::Script(next.clone())
            }
            ControlPhase::IfScan => self.next_if_clause(),
            _ => ControlStep::Complete(err("native control resumed before its child completed")),
        }
    }
    fn next_if_clause(&mut self) -> ControlStep {
        let ControlKind::If {
            arguments,
            cursor,
            clause,
            tail,
            chosen,
            condition_body,
        } = &mut self.kind
        else {
            unreachable!()
        };
        loop {
            if *tail {
                if *cursor >= arguments.len() {
                    break;
                }
                if &*arguments[*cursor].to_str() == "elseif" {
                    *cursor += 1;
                    *clause = Value::string("elseif");
                    *tail = false;
                    continue;
                }
                if &*arguments[*cursor].to_str() == "else" {
                    *cursor += 1;
                    if *cursor >= arguments.len() {
                        return no_script_following("else");
                    }
                }
                if *cursor + 1 < arguments.len() {
                    return ControlStep::WrongArguments(
                        "wrong # args: extra words after \"else\" clause in \"if\" command"
                            .to_owned(),
                    );
                }
                if chosen.is_none() {
                    *chosen = arguments.get(*cursor).cloned();
                }
                break;
            }
            if *cursor >= arguments.len() {
                let clause = clause.to_str();
                return ControlStep::WrongArguments(format!(
                    "wrong # args: no expression after \"{clause}\" argument"
                ));
            }
            let condition = arguments[*cursor].clone();
            *cursor += 1;
            if *cursor < arguments.len() && &*arguments[*cursor].to_str() == "then" {
                *cursor += 1;
            }
            if *cursor >= arguments.len() {
                return no_script_following(&arguments[*cursor - 1].to_str());
            }
            let body = arguments[*cursor].clone();
            *cursor += 1;
            *tail = true;
            if chosen.is_none() {
                *condition_body = Some(body);
                self.phase = ControlPhase::AwaitCondition;
                return ControlStep::Expression(condition);
            }
        }
        if chosen.is_some() {
            self.phase = ControlPhase::Body;
            self.next()
        } else {
            self.finish(ok(Value::empty()));
            self.next()
        }
    }
}
