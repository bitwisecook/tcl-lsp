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

//! The embedder surface: what a Rust host needs to run small Tcl bodies at
//! rate, register commands of its own, and bound what a body may do.
//!
//! This module closes gaps `SpecTcl` hook benchmarking found in
//! the VM's boundary, in the VM rather than shimmed around in the
//! embedder.
//!
//! - **Call a function without a driver script.** [`Vm::invoke_command`] is
//!   public, and [`Vm::compile_function`] / [`Vm::invoke_function`] pre-compile
//!   a body once into a [`FunctionHandle`] and run it with no per-call
//!   `FunctionAsm` clone — the deep copy [`Vm::run_function`] performs.
//! - **Register a stateful command.** [`Vm::register_native_command`] takes an
//!   `Rc<dyn NativeCommand>`, so an embedder's command can carry state (the
//!   emitter verbs of a `SpecTcl` hook family collect what the body emitted).
//! - **Say what a host command provides.** [`Vm::package_provide`] does what
//!   `package provide` does, and [`Vm::library_loaded`] records a library `info
//!   loaded` lists, for a host command that loads native code.
//! - **Reach the variables.** [`Vm::read_variable`], [`Vm::write_variable`] and
//!   [`Vm::unset_variable`] do what `set` and `unset` do in the current frame,
//!   element names and traces included; [`Vm::get_var`], [`Vm::set_var`] and
//!   [`Vm::unset_var`] are the scalar-only forms beneath them.
//! - **Take an error as the host's own.** [`Vm::publish_caught_error`] leaves
//!   `$errorInfo` and `$errorCode` as a `catch` would, for a host command that
//!   evaluated a script and swallowed what it raised.
//! - **Restrict the command table.** [`Vm::retain_commands`] reduces a fresh VM
//!   to a closed whitelist, which is how a sandbox is built out of a normal
//!   interpreter rather than a second one.
//! - **Bound the work.** [`Vm::set_command_limit`] arms the `commands` limit
//!   the VM now enforces, and [`Vm::commands_run`] reports the fuel spent.
//! - **Confine the stores.** [`Vm::set_stores_confined`] keeps every write in
//!   the running procedure's own frame, so a body cannot leave state behind
//!   for its next call.

use std::cell::RefCell;
use std::rc::Rc;

use tcl_runtime_api::{Code, Completion, ProcedureCompilation, ScriptCompileTarget};

use crate::command::{Command, NativeCommand, opt_get, resolved_error_code};
use crate::error::TclError;
use crate::interp::Vm;
use crate::value::Value;

/// A pre-compiled Tcl body, ready to run any number of times.
///
/// Holds the compiled activation behind an `Rc`, so invoking it is a pointer
/// clone rather than a deep copy of the bytecode — the difference between a
/// hook body that costs its own execution and one that pays for its
/// compilation shape on every call site. It also retains its source to refresh
/// the activation when the owning VM changes dialect profile or namespace, or
/// a specialised command binding no longer resolves to the implementation it
/// assumed.
#[derive(Clone)]
pub struct FunctionHandle {
    source: String,
    state: Rc<RefCell<FunctionHandleState>>,
}

struct FunctionHandleState {
    unit: crate::compiled::CompiledUnit,
    owner_nonce: u64,
}

impl std::fmt::Debug for FunctionHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FunctionHandle")
            .field("source", &self.source)
            .field("owner_nonce", &self.state.borrow().owner_nonce)
            .field(
                "instructions",
                &self.state.borrow().unit.asm.instructions.len(),
            )
            .field(
                "profile_generation",
                &self.state.borrow().unit.profile_generation,
            )
            .field("command_epoch", &self.state.borrow().unit.command_epoch)
            .field(
                "source_namespace",
                &self.state.borrow().unit.source_namespace,
            )
            .field(
                "compiler_generation",
                &self.state.borrow().unit.compiler.generation(),
            )
            .finish()
    }
}

impl Vm {
    /// Compile `src` to a reusable [`FunctionHandle`], registering any procs it
    /// defines. Needs an injected
    /// [`CompileService`](tcl_runtime_api::CompileService), like every other
    /// runtime-compilation path.
    pub fn compile_function(&mut self, src: &str) -> Result<FunctionHandle, TclError> {
        Ok(FunctionHandle {
            source: src.to_owned(),
            state: Rc::new(RefCell::new(FunctionHandleState {
                unit: self.compile_script_cached(src)?,
                owner_nonce: self.owner_nonce,
            })),
        })
    }

    /// Define a Tcl procedure from the host, without going through the `proc`
    /// command.
    ///
    /// The body compiles once, here, and every later call runs that bytecode.
    /// Host-defined rather than `proc`-defined because an embedder building a
    /// sandbox removes `proc` from the command table
    /// ([`Self::retain_commands`]) — the procedure it wants to *call* must not
    /// depend on the command it wants to *forbid*, and ordering the two would
    /// be a trap.
    ///
    /// Proc semantics are what make each invocation independent: its own
    /// locals, and `return` as an ordinary early exit rather than an error.
    pub fn define_procedure(
        &mut self,
        name: &str,
        parameters: &[&str],
        body: &str,
    ) -> Result<(), TclError> {
        let registered = self.qualify_name(name);
        let namespace = crate::interp::key_holder_and_tail_unrooted(&registered).0;
        let (parameters, has_args) =
            crate::command::parse_params(&parameters.join(" ")).map_err(TclError::new)?;
        let compiled = self
            .prepare_procedure_body(None, &parameters, &namespace, body)
            .map_err(|mut error| {
                error.message = format!("procedure \"{name}\": {}", error.message);
                error
            })?;
        let ns_id = self.definition_namespace_token(&namespace);
        self.define_proc(crate::command::ProcDef {
            identity: std::rc::Rc::default(),
            name: registered,
            command_ns_id: ns_id,
            simple_name: String::from_utf8_lossy(tcl_syntax::naming::written_command_tail(
                name.as_bytes(),
            ))
            .into_owned(),
            namespace,
            ns_id,
            params: parameters,
            has_args,
            body: compiled,
            body_src: Value::string(body),
            body_location: None,
            usage_name: None,
            call_identity: None,
            lambda_term: None,
        });
        Ok(())
    }

    /// Arm a wall-clock cap: `budget` from now, after which the VM's poll
    /// ([`interp limit time`](Vm::limit_check_tick)) fails the running body
    /// with `time limit exceeded`. `None` disarms it.
    ///
    /// Polled rather than pre-emptive — a body between polls can overrun by
    /// the poll interval, which is why the command budget, not this, is the
    /// containment guarantee. This is the belt to its braces: it catches a
    /// body that spends its time inside *one* command.
    pub fn set_wall_clock_budget(&mut self, budget: Option<std::time::Duration>) {
        let deadline = budget.map(|budget| {
            let now = self.host_rc().clock().now_millis();
            let millis = i128::try_from(budget.as_millis()).unwrap_or(i128::from(i64::MAX));
            now.saturating_add(millis)
        });
        self.set_time_limit_deadline(deadline);
    }

    /// Run a pre-compiled body to completion in the current frame.
    ///
    /// The invoke-by-handle path: no compilation, no `FunctionAsm` clone, and
    /// no driver script — the three costs an embedder would otherwise pay
    /// per call.
    #[must_use]
    pub fn invoke_function(&mut self, handle: &FunctionHandle) -> Completion<Value> {
        if handle.state.borrow().owner_nonce != self.owner_nonce {
            return crate::interp::err("FunctionHandle belongs to a different Vm");
        }
        let profile_changed =
            handle.state.borrow().unit.profile_generation != self.profile_generation();
        let compiler_changed = !handle
            .state
            .borrow()
            .unit
            .compiler
            .is_current_service(self.compiler_generation());
        let epoch_changed = handle.state.borrow().unit.command_epoch != self.trace_deopt_epoch();
        let namespace = self.current_ns().to_owned();
        let namespace_changed = handle.state.borrow().unit.source_namespace != namespace;
        let bindings_match = {
            let state = handle.state.borrow();
            self.function_command_bindings_match(&state.unit.asm, state.unit.manifest.as_deref())
        };
        if profile_changed
            || compiler_changed
            || epoch_changed
            || namespace_changed
            || !bindings_match
        {
            let current_is_plain = handle.state.borrow().unit.asm.plain_command_dispatch;
            let plain_target = || ScriptCompileTarget {
                source: &handle.source,
                namespace: &namespace,
                evaluation: tcl_runtime_api::CommandEvaluation::Compiled,
                procedures: ProcedureCompilation::AtFirstCall,
            };
            let (asm, manifest) = match if self.step_trace_active() {
                self.compile_plain_function_cached(plain_target())
                    .map(|asm| Some((asm, None)))
            } else if profile_changed || compiler_changed || namespace_changed {
                self.compile_fast_function_for_namespace(&handle.source, &namespace)
            } else if !current_is_plain && !bindings_match {
                self.compile_plain_function_cached(plain_target())
                    .map(|asm| Some((asm, None)))
            } else if epoch_changed && current_is_plain {
                self.compile_fast_function_for_namespace(&handle.source, &namespace)
            } else {
                let state = handle.state.borrow();
                Ok(Some((
                    Rc::clone(&state.unit.asm),
                    state.unit.manifest.clone(),
                )))
            } {
                Ok(Some(compiled)) => compiled,
                Ok(None) => match self.compile_plain_function_cached(plain_target()) {
                    Ok(asm) => (asm, None),
                    Err(error) => return crate::command::completion_from_tcl_error(error),
                },
                Err(error) => return crate::command::completion_from_tcl_error(error),
            };
            *handle.state.borrow_mut() = FunctionHandleState {
                unit: self.compiled_unit(asm, namespace).with_manifest(manifest),
                owner_nonce: self.owner_nonce,
            };
        }
        self.run_compiled_unit(handle.state.borrow().unit.clone())
    }

    /// Register an embedder command carrying its own state.
    ///
    /// The name is a plain command name (`fold`, `role`) or a qualified one;
    /// it replaces any existing command of that name, exactly as a `proc`
    /// redefinition does.
    pub fn register_native_command(&mut self, name: &str, command: Rc<dyn NativeCommand>) {
        self.register_written_command(name, Command::Native(command));
    }

    /// Provide a package from the host, as `package provide name version` does.
    ///
    /// The version is validated for the release the VM emulates, a package
    /// already provided at a different version is refused with the error `package
    /// provide` gives (`conflicting versions provided for package "p": 1.0, then
    /// 2.0`, `TCL PACKAGE VERSIONCONFLICT`), and the same version again is a
    /// no-op. A later `package require` is satisfied from what was provided here.
    pub fn package_provide(&mut self, name: &str, version: &str) -> Result<(), TclError> {
        let completion =
            crate::cmd_package::pkg_provide(self, &[Value::string(name), Value::string(version)]);
        if completion.code.is_ok() {
            return Ok(());
        }
        let mut error = TclError::new(completion.result.to_str().to_string());
        error.error_code = crate::command::opt_get(&completion.options, "-errorcode")
            .map(|code| code.to_str().to_string());
        Err(error)
    }

    /// Record that the library `prefix` has been loaded into the interpreter,
    /// from `file_name` (empty for one linked into the program), so `info loaded`
    /// lists it. A prefix is listed once, under the file it was first loaded from.
    pub fn library_loaded(&mut self, file_name: &str, prefix: &str) {
        self.note_library_loaded(file_name, prefix);
    }

    /// Read the variable `name` as `set name` does in the current frame: a
    /// scalar, or an array element spelt `a(k)`, with its read traces fired. A
    /// variable that is not there is the error `set` raises
    /// (`can't read "x": no such variable`).
    pub fn read_variable(&mut self, name: &str) -> Result<Value, Completion<Value>> {
        match self.read_var_traced(name)? {
            Some(value) => Ok(value),
            None => Err(self.read_miss(name)),
        }
    }

    /// Set the variable `name` as `set name value` does in the current frame: a
    /// scalar, or an array element spelt `a(k)`, with its write traces fired. A
    /// store `set` refuses (an array, a constant, a confined store) is the error
    /// `set` raises.
    pub fn write_variable(&mut self, name: &str, value: Value) -> Result<(), Completion<Value>> {
        self.store_var_result(name, value).map(|_| ())
    }

    /// Unset the variable `name` as `unset name` does in the current frame: a
    /// scalar, an array element spelt `a(k)` or a whole array, with its unset
    /// traces fired. One that is not there is the error `unset` raises
    /// (`can't unset "x": no such variable`).
    pub fn unset_variable(&mut self, name: &str) -> Result<(), Completion<Value>> {
        self.unset_one(name, true)
    }

    /// Publish `$errorInfo` and `$errorCode` for `completion`, an error a host
    /// command took as its own: one that evaluated a script and swallowed its
    /// failure leaves them as a `catch` of the script would have, so what the
    /// script raised is what the next command reads. A completion that is not an
    /// error publishes nothing, and nothing is published while stores are
    /// confined to the activation.
    pub fn publish_caught_error(&mut self, completion: &Completion<Value>) {
        if completion.code != Code::Error {
            return;
        }
        let options = self.completion_options_snapshot(completion);
        let info = opt_get(&options, "-errorinfo").map_or_else(
            || completion.result.to_str().to_string(),
            |value| value.to_str().to_string(),
        );
        let _ = self.take_error_info();
        let code = resolved_error_code(completion, self.runtime_version());
        self.publish_error(&info, &code);
    }

    /// The return options of `completion`, as C's `Tcl_GetReturnOptions`
    /// reports them: an error's carry `-errorinfo` and `-errorcode`.
    #[must_use]
    pub fn return_options(&self, completion: &Completion<Value>) -> Value {
        self.completion_options_snapshot(completion)
    }

    /// Every command name currently registered, sorted.
    #[must_use]
    pub fn command_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .registered_command_entries()
            .into_iter()
            .map(|(_, display)| display)
            .collect();
        names.sort_unstable();
        names
    }

    /// Delete `name` from the command table, reporting whether it was there.
    pub fn remove_command(&mut self, name: &str) -> bool {
        // This is an embedder-owned teardown API, not Tcl's `rename`/`interp
        // hide` surface.  Keep it able to remove a command even when the
        // command is hidden by the emulated release.
        self.take_command_unchecked(name).is_some()
    }

    /// Reduce the command table to the commands `keep` accepts, returning how
    /// many were removed.
    ///
    /// This is the sandbox constructor: a fresh [`Vm`] with the whole builtin
    /// surface is narrowed to a closed whitelist, so a body cannot reach a
    /// command the embedder did not choose — including one the VM gains in a
    /// later release, which is why a whitelist and not a blacklist.
    pub fn retain_commands(&mut self, keep: &dyn Fn(&str) -> bool) -> usize {
        let doomed: Vec<String> = self
            .registered_command_entries()
            .into_iter()
            .filter_map(|(key, display)| (!keep(&display)).then_some(key))
            .collect();
        let removed = doomed.len();
        for name in doomed {
            self.remove_registered_command(&name);
        }
        self.members_withheld = true;
        removed
    }

    /// Arm the `commands` limit: the body may dispatch at most `limit`
    /// commands before every further dispatch fails with `command count limit
    /// exceeded`. `None` disarms it.
    ///
    /// The count is the interp's own ([`Self::commands_run`]), so refill fuel
    /// per invocation with [`Self::reset_command_count`].
    pub fn set_command_limit(&mut self, limit: Option<u64>) {
        let value = limit.map(|limit| i64::try_from(limit).unwrap_or(i64::MAX));
        self.set_command_limit_value(value);
    }

    /// Arm the value-size limit: any single value the body builds may be at
    /// most `bytes` long, and an attempt to exceed it fails with `value size
    /// limit exceeded`. `None` disarms it.
    ///
    /// The `commands` and `time` limits cannot express this. One `string
    /// repeat` opcode dispatches a single command and returns in microseconds
    /// while asking the allocator for an arbitrary amount, so both budgets are
    /// still nearly full when the process dies of OOM — the one sandbox
    /// failure that cannot be contained and reported, because it takes the
    /// server down with the hook.
    pub fn set_value_size_limit(&mut self, bytes: Option<u64>) {
        self.set_value_size_limit_value(bytes);
    }

    /// The armed value-size limit, if any.
    #[must_use]
    pub fn value_size_limit(&self) -> Option<u64> {
        self.value_size_limit_value()
    }

    /// Confine every store to the running procedure's own frame, or release
    /// the confinement. While confined, a store, an array's creation or an
    /// unset whose name resolves anywhere else — a `::`-qualified name, a
    /// namespace variable, a global, a local linked to another frame — fails
    /// as a Tcl error (`can't set "::n": stores are confined to the
    /// activation`, or `can't unset …`) before anything is written or
    /// removed.
    /// Confining also removes the globals the host's bootstrap wrote
    /// (`::env`, `::tcl_platform`, the library paths), again after a host
    /// swap; releasing the confinement does not restore them. A hosted body
    /// whose writes all stay in its own activation leaves nothing for a
    /// later call to read and finds no host environment to read, so its
    /// answer depends on its arguments alone.
    pub fn set_stores_confined(&mut self, confined: bool) {
        self.set_stores_confined_value(confined);
    }

    /// Whether stores are confined to the running procedure's own frame.
    #[must_use]
    pub fn stores_confined(&self) -> bool {
        self.stores_confined_value()
    }

    /// The armed `commands` limit, if any.
    #[must_use]
    pub fn command_limit(&self) -> Option<u64> {
        self.command_limit_value()
            .map(|value| u64::try_from(value).unwrap_or(0))
    }

    /// Commands dispatched since the last [`Self::reset_command_count`].
    #[must_use]
    pub fn commands_run(&self) -> u64 {
        self.command_count()
    }

    /// Zero the command counter and forget the last invocation's breach —
    /// refill the fuel before an invocation.
    pub fn reset_command_count(&mut self) {
        self.reset_command_count_inner();
    }

    /// The limit the running (or last) invocation outran, if it outran one.
    /// Kept whatever the body did with the error: a `catch` of a limit error
    /// does not let the body run on, and does not hide the breach from the
    /// embedder.
    #[must_use]
    pub fn limit_exceeded(&self) -> Option<crate::LimitKind> {
        self.limit_exceeded_value()
    }

    /// Charge `value` — a result about to leave the VM — against the
    /// value-size limit, recording the breach when it is over. Answers whether
    /// it was within the limit.
    pub fn charge_value_size(&mut self, value: &Value) -> bool {
        let Some(limit) = self.value_size_limit_value() else {
            return true;
        };
        if value.measured_bytes(limit) <= limit {
            return true;
        }
        let _ = self.exceed_limit_inner(crate::LimitKind::ValueSize);
        false
    }

    /// Record that work run on the body's behalf outran `kind` — a limit the
    /// VM itself could not see, such as a host command's own budget — and
    /// answer the error the command fails with.
    pub fn exceed_limit(&mut self, kind: crate::LimitKind) -> Completion<Value> {
        self.exceed_limit_inner(kind)
    }
}
