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

//! Commands that run a script on the explicit activation stack.
//!
//! These have work of their own once the script completes: `switch`,
//! `namespace eval`, method calls and constructors.
//!
//! Such a command defers a [`DeferredEntry`]. The driver runs it where it
//! would push the activation, so the frames it enters belong to that
//! activation and a `yield` inside its script parks them with the coroutine.

use super::Frame;
use crate::cmd_frames::ScriptFrame;
use crate::interp::{OriginalScriptRun, SelectedFrameRestore, Vm, ok};
use crate::value::Value;
use std::rc::Rc;
use tcl_native_model::native_eval_object::EvalObjectPurpose;
use tcl_runtime_api::script_source_location::ScriptSourceLocation;
use tcl_runtime_api::{Code, Completion};

/// A command whose script is running.
pub(crate) trait SuspendedCommand {
    /// Go on from its script's `completion`: complete, or run another script.
    fn settle(self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry;

    /// Leave the frames the command entered without running guest code: the
    /// host refused execution.
    fn abandon(self: Box<Self>, vm: &mut Vm);

    /// The coroutine suspended in the script was deleted, its frames with it.
    fn discard_parked(self: Box<Self>, _vm: &mut Vm) {}
}

/// A command that runs one script for each element of a collection.
pub(crate) trait ScriptLoop {
    /// Prepare the next iteration, or complete the command.
    fn next(&mut self, vm: &mut Vm) -> Option<Completion<Value>>;

    /// Take the script's completion, and complete the command if it ends the
    /// loop.
    fn accept(&mut self, vm: &mut Vm, completion: Completion<Value>) -> Option<Completion<Value>>;

    fn body(&self) -> &Value;
}

struct SuspendedLoop<Loop>(Loop);

impl<Loop: ScriptLoop + 'static> SuspendedCommand for SuspendedLoop<Loop> {
    fn settle(mut self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        match self.0.accept(vm, completion) {
            Some(completion) => CommandEntry::Finished(completion),
            None => vm.enter_iteration(self),
        }
    }

    fn abandon(self: Box<Self>, _vm: &mut Vm) {}
}

/// The frames to select again once the commands entered in a caller's frame
/// have left theirs.
struct SelectedCaller(SelectedFrameRestore);

impl SuspendedCommand for SelectedCaller {
    fn settle(self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        vm.restore_execution_frame(Some(self.0));
        completion.into()
    }

    fn abandon(self: Box<Self>, vm: &mut Vm) {
        vm.restore_execution_frame(Some(self.0));
    }
}

/// What a [`DeferredEntry`] reached.
pub(crate) enum CommandEntry {
    /// Run this activation.
    Run(Box<Frame>),
    /// The command completed without one.
    Finished(Completion<Value>),
}

impl From<Completion<Value>> for CommandEntry {
    fn from(completion: Completion<Value>) -> Self {
        Self::Finished(completion)
    }
}

pub(crate) type DeferredEntry = Box<dyn FnOnce(&mut Vm) -> CommandEntry>;

/// The commands waiting for one activation, innermost first.
#[derive(Default)]
pub(super) struct SuspendedCommands {
    commands: Vec<Box<dyn SuspendedCommand>>,
    /// The script the activation runs, which it holds a reference to.
    script: Option<Value>,
    /// The script ran as `Tcl_EvalObjEx` runs one, which leaves an error for
    /// the command to log.
    evaluates_script: bool,
}

impl SuspendedCommands {
    pub(super) fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Complete the commands with their script's `completion`, up to one that
    /// runs another script.
    pub(super) fn settle(&mut self, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        if self.evaluates_script && completion.code == Code::Error {
            vm.clear_error_logged();
        }
        let mut commands = std::mem::take(&mut self.commands).into_iter();
        let mut completion = completion;
        while let Some(command) = commands.next() {
            match command.settle(vm, completion) {
                CommandEntry::Finished(settled) => completion = settled,
                CommandEntry::Run(mut frame) => {
                    frame.suspended.commands.extend(commands);
                    return CommandEntry::Run(frame);
                }
            }
        }
        CommandEntry::Finished(completion)
    }

    pub(super) fn abandon(&mut self, vm: &mut Vm) {
        for command in self.commands.drain(..) {
            command.abandon(vm);
        }
    }

    pub(super) fn discard_parked(&mut self, vm: &mut Vm) {
        for command in self.commands.drain(..) {
            command.discard_parked(vm);
        }
    }
}

impl Vm {
    /// Have the driver run `enter` where it would push this command's
    /// activation. The completion is a placeholder the driver replaces.
    pub(crate) fn defer_entry(
        &mut self,
        enter: impl FnOnce(&mut Self) -> CommandEntry + 'static,
    ) -> Completion<Value> {
        self.pending.entry = Some(Box::new(enter));
        ok(Value::empty())
    }

    /// Have a deferred entry run in the frame that called the current one, and
    /// select the current one again once it completes.
    pub(crate) fn enter_in_caller_frame(&mut self) {
        let Some(enter) = self.pending.entry.take() else {
            return;
        };
        self.defer_entry(move |vm| {
            let level = vm.current_level().saturating_sub(1);
            let selected = match vm.select_execution_frame_checked(level) {
                Ok(selected) => selected,
                Err(error) => {
                    return CommandEntry::Finished(crate::command::completion_from_cmd_error(
                        vm, error,
                    ));
                }
            };
            match enter(vm) {
                CommandEntry::Run(mut frame) => {
                    if frame.suspended.is_empty() {
                        frame.selected_frame_restore = selected;
                    } else if let Some(selected) = selected {
                        frame
                            .suspended
                            .commands
                            .push(Box::new(SelectedCaller(selected)));
                    }
                    CommandEntry::Run(frame)
                }
                finished @ CommandEntry::Finished(_) => {
                    vm.restore_execution_frame(selected);
                    finished
                }
            }
        });
    }

    /// Complete `command` with what an inner invocation reached: now, or once
    /// the entry that invocation deferred completes.
    pub(crate) fn suspend_command(
        &mut self,
        reached: Completion<Value>,
        command: Box<dyn SuspendedCommand>,
    ) -> Completion<Value> {
        let Some(enter) = self.pending.entry.take() else {
            return match command.settle(self, reached) {
                CommandEntry::Finished(completion) => completion,
                entered @ CommandEntry::Run(_) => self.defer_entry(move |_| entered),
            };
        };
        self.defer_entry(move |vm| match enter(vm) {
            CommandEntry::Run(mut frame) => {
                frame.suspended.commands.push(command);
                CommandEntry::Run(frame)
            }
            CommandEntry::Finished(completion) => command.settle(vm, completion),
        })
    }

    /// Enter the script `value` of `command` as
    /// [`Vm::eval_original_script_value`] evaluates one.
    pub(crate) fn enter_original_script_value(
        &mut self,
        value: &Value,
        purpose: EvalObjectPurpose,
        location: Option<ScriptSourceLocation>,
        placed: Option<ScriptFrame>,
        command: Box<dyn SuspendedCommand>,
    ) -> CommandEntry {
        match self.original_script_frame(value, purpose, location, placed) {
            Ok(mut frame) => {
                frame.suspended.commands.push(command);
                CommandEntry::Run(frame)
            }
            Err(completion) => command.settle(self, completion),
        }
    }

    /// Run the script of each iteration of `command` on the explicit stack.
    pub(crate) fn defer_script_loop(
        &mut self,
        command: impl ScriptLoop + 'static,
    ) -> Completion<Value> {
        self.defer_entry(move |vm| vm.enter_iteration(Box::new(SuspendedLoop(command))))
    }

    fn enter_iteration<Loop: ScriptLoop + 'static>(
        &mut self,
        mut command: Box<SuspendedLoop<Loop>>,
    ) -> CommandEntry {
        loop {
            if let Some(completion) = command.0.next(self) {
                return CommandEntry::Finished(completion);
            }
            let body = command.0.body().clone();
            let location = body.source_location();
            match self.original_script_frame(&body, EvalObjectPurpose::ControlBody, location, None)
            {
                Ok(mut frame) => {
                    frame.suspended.commands.push(command);
                    return CommandEntry::Run(frame);
                }
                Err(completion) => {
                    if let Some(completion) = command.0.accept(self, completion) {
                        return CommandEntry::Finished(completion);
                    }
                }
            }
        }
    }

    /// The activation that runs the script `value`, or the completion of one
    /// that has nothing to run.
    fn original_script_frame(
        &mut self,
        value: &Value,
        purpose: EvalObjectPurpose,
        location: Option<ScriptSourceLocation>,
        placed: Option<ScriptFrame>,
    ) -> Result<Box<Frame>, Completion<Value>> {
        let completion = match self.prepare_original_script_run(value, purpose, location) {
            Ok(OriginalScriptRun::Words(words)) => {
                return Ok(self.original_object_body_frame(value.clone(), words));
            }
            Ok(OriginalScriptRun::Unit(unit)) => {
                if let Some(refused) = self.compiled_unit_refusal(&unit) {
                    return Err(refused);
                }
                let placed = placed.unwrap_or_else(|| self.control_script_location(value));
                let mut frame = Box::new(Frame::new_script(unit.with_frame(placed), None));
                frame.suspended.evaluates_script = true;
                frame.suspended.script = Some(value.clone().into_native_reference());
                return Ok(frame);
            }
            Ok(OriginalScriptRun::Finished(completion)) => completion,
            Err(error) => crate::command::completion_from_tcl_error(self, error),
        };
        if completion.code == Code::Error {
            self.clear_error_logged();
        }
        Err(completion)
    }

    /// Invoke `words` in place of `command`, in the frames it entered.
    pub(crate) fn enter_forwarded_words(
        &mut self,
        words: Vec<Value>,
        command: Box<dyn SuspendedCommand>,
    ) -> CommandEntry {
        let state = crate::cmd_control::ControlState::forwarded_invocation(
            crate::NativeListItems::invocation_view(Rc::new(words)),
        );
        let placeholder = self.current_placeholder_unit();
        let mut frame = Box::new(Frame::new_control(state, placeholder));
        frame.suspended.commands.push(command);
        CommandEntry::Run(frame)
    }
}
