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

//! Resource limits and confinement: the `time`, `commands` and value-size limits, `interp limit`, and confining stores to the running procedure.

use super::{InterpId, VarBinding, VarTableOwner, Vm, err};
use crate::value::Value;
use crate::vars::VarState;
use tcl_cmd_core::interp_limit::{self, LimitRequest, LimitType};
use tcl_runtime_api::Completion;

/// Which limit an evaluation outran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    /// The `commands` limit.
    Commands,
    /// The `time` limit.
    WallClock,
    /// The value-size limit.
    ValueSize,
}

impl LimitKind {
    /// The error an evaluation that outran this limit fails with.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Commands => "command count limit exceeded",
            Self::WallClock => "time limit exceeded",
            Self::ValueSize => "value size limit exceeded",
        }
    }
}

impl Vm {
    /// Whether this interp's `time` limit had elapsed at `now`.
    fn time_limit_passed(&self, now: i128) -> bool {
        self.limits
            .interp
            .deadline_millis()
            .is_some_and(|deadline| now >= deadline)
    }

    /// Count one step of the bytecode trampoline or of a loop command, and
    /// compare the clock with the `time` limit when that is due, so that loops
    /// which dispatch nothing are bounded too.
    pub(crate) fn limit_check_tick(&mut self) -> Option<Completion<Value>> {
        if self.limits.interp.time_check_due() {
            self.check_time_limit()
        } else {
            None
        }
    }

    /// Compare the clock with the `time` limit now.
    pub(crate) fn check_time_limit(&mut self) -> Option<Completion<Value>> {
        self.limits.interp.deadline_millis()?;
        let now = self.host_rc().clock().now_millis();
        if !self.time_limit_passed(now) {
            return None;
        }
        self.run_limit_handlers(LimitType::Time);
        self.time_limit_passed(now)
            .then(|| self.exceed_script_limit(LimitType::Time))
    }

    /// The breach of a limit this interpreter has already outrun.
    pub(crate) fn check_script_limits(&mut self) -> Option<Completion<Value>> {
        if self
            .limits
            .interp
            .commands_exceeded(self.counters.commands_run)
        {
            return Some(self.exceed_script_limit(LimitType::Commands));
        }
        self.check_time_limit()
    }

    /// Sleep until `deadline`, or fail once the `time` limit passes.
    pub(crate) fn sleep_within_limit(
        &mut self,
        deadline: std::time::Instant,
    ) -> Option<Completion<Value>> {
        loop {
            if let Some(exceeded) = self.check_time_limit() {
                return Some(exceeded);
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return None;
            }
            std::thread::sleep(
                self.time_until_limit()
                    .map_or(left, |limit| limit.min(left)),
            );
        }
    }

    /// The time left before the `time` limit, if one is set.
    pub(crate) fn time_until_limit(&self) -> Option<std::time::Duration> {
        let left = self.limits.interp.deadline_millis()? - self.host_rc().clock().now_millis();
        Some(std::time::Duration::from_millis(
            u64::try_from(left.max(0)).unwrap_or(u64::MAX),
        ))
    }

    /// Set (or clear) the absolute wall-clock deadline the `time` limit polls
    /// against, in host-clock milliseconds. The embedder-facing wrapper is
    /// [`Vm::set_wall_clock_budget`].
    pub(crate) fn set_time_limit_deadline(&mut self, deadline_millis: Option<i128>) {
        self.native_compiler_pass_owner
            .invalidate_ordinary_entry_observation();
        self.forget_exceeded(LimitKind::WallClock);
        self.limits.interp.set_deadline_millis(deadline_millis);
    }

    /// Charge one command against this interp's `commands` limit, returning
    /// the `command count limit exceeded` completion when the budget is spent.
    ///
    /// Called from both command funnels — the trampoline's
    /// [`dispatch_words`](crate::exec) and the native
    /// [`invoke_command`](Vm::invoke_command) re-entry — so a body that loops
    /// in bytecode and one that loops through native re-entry are charged
    /// alike. Unlike C Tcl this checks every command rather than every
    /// `-granularity`th: the check is an increment and a compare, and an
    /// exactly-enforced budget is what the `SpecTcl` containment guarantee needs
    /// from a hook body.
    pub(crate) fn charge_command(&mut self) -> Option<Completion<Value>> {
        self.counters.commands_run = self.counters.commands_run.saturating_add(1);
        if let Some(kind @ (LimitKind::WallClock | LimitKind::ValueSize)) = self.limits.exceeded {
            return Some(err(kind.message()));
        }
        if !self
            .limits
            .interp
            .commands_exceeded(self.counters.commands_run)
        {
            return None;
        }
        self.run_limit_handlers(LimitType::Commands);
        self.limits
            .interp
            .commands_exceeded(self.counters.commands_run)
            .then(|| self.exceed_script_limit(LimitType::Commands))
    }

    /// Run the callbacks other interpreters set on `limit`, each in its own
    /// interpreter, where a failure becomes a background error.
    #[cold]
    fn run_limit_handlers(&mut self, limit: LimitType) {
        let mut after = None;
        while let Some((id, owner, script)) = self.limits.interp.start_handler(limit, after) {
            after = Some(id);
            if self.interp_alive(owner) {
                self.in_interp(owner, |vm| {
                    let completion = vm.eval_original_event(&script);
                    if !completion.code.is_ok() && vm.refused_completion().is_none() {
                        crate::cmd_event::queue_background_error(vm, completion, None);
                    }
                });
            }
            self.limits.interp.finish_handler(id);
        }
    }

    /// Fail the running evaluation past a `commands` or `time` limit. Nothing
    /// it runs can catch the error.
    #[cold]
    fn exceed_script_limit(&mut self, limit: LimitType) -> Completion<Value> {
        let kind = match limit {
            LimitType::Commands => LimitKind::Commands,
            LimitType::Time => LimitKind::WallClock,
        };
        // Only an embedder's breach outlives the evaluation it ended; a
        // script's limit is compared again.
        if self.limits.interp.is_embedded(limit) {
            self.limits.exceeded = Some(kind);
        }
        let code = limit.error_code(self.runtime_version());
        self.cancellation
            .exceed_limit(kind.message().as_bytes().to_vec(), code.clone());
        crate::command::err_with_code(kind.message(), &code)
    }

    /// Record that the running evaluation outran `kind`, and answer its error.
    pub(crate) fn exceed_limit_inner(&mut self, kind: LimitKind) -> Completion<Value> {
        self.limits.exceeded = Some(kind);
        err(kind.message())
    }

    /// The limit the running (or last) evaluation outran, if it outran one.
    pub(crate) fn limit_exceeded_value(&self) -> Option<LimitKind> {
        self.limits.exceeded
    }

    /// Forget a recorded breach of `kind`: the limit was set again, so the
    /// evaluation stands against the new value (`Tcl_LimitSetCommands`).
    fn forget_exceeded(&mut self, kind: LimitKind) {
        self.cancellation.lift_limit();
        if self.limits.exceeded == Some(kind) {
            self.limits.exceeded = None;
        }
    }

    /// Refuse a single allocation of `bytes` when it would exceed the armed
    /// value-size limit, returning the `value size limit exceeded` completion.
    ///
    /// The `commands` and `time` limits cannot bound this. `string repeat`
    /// builds its result in one opcode: it dispatches one command and returns
    /// in microseconds, so both budgets are still nearly full while the
    /// process has already asked the allocator for gigabytes. Left unbounded
    /// that is an OOM abort — the one failure the sandbox cannot contain and
    /// report, because it takes the whole server with it rather than the hook.
    ///
    /// Checked *before* allocating, so the refusal costs nothing and the
    /// memory is never requested.
    pub(crate) fn charge_allocation(&mut self, bytes: u64) -> Option<Completion<Value>> {
        let limit = self.limits.value_bytes?;
        (bytes > limit).then(|| self.exceed_limit_inner(LimitKind::ValueSize))
    }

    /// The value-size limit, if one is armed.
    pub(crate) fn value_size_limit_value(&self) -> Option<u64> {
        self.limits.value_bytes
    }

    /// Arm (or disarm) the value-size limit.
    pub(crate) fn set_value_size_limit_value(&mut self, limit: Option<u64>) {
        self.forget_exceeded(LimitKind::ValueSize);
        self.limits.value_bytes = limit;
    }

    /// Whether stores are confined to the running procedure's own frame.
    pub(crate) fn stores_confined_value(&self) -> bool {
        self.limits.confined_stores
    }

    /// Confine (or release) stores to the running procedure's own frame.
    pub(crate) fn set_stores_confined_value(&mut self, confined: bool) {
        self.limits.confined_stores = confined;
        if confined {
            self.scrub_host_globals_for_confinement();
        }
    }

    /// Remove every global the host's bootstrap wrote — `::env`,
    /// `::tcl_platform` and the library paths — so a body whose stores are
    /// confined reads no host environment either, and its answer depends on
    /// its arguments and the pinned release alone. Reading one raises, as
    /// reading any unset variable does.
    pub(super) fn scrub_host_globals_for_confinement(&mut self) {
        for name in tcl_platform::bootstrap::HOST_ARRAYS
            .iter()
            .chain(tcl_platform::bootstrap::HOST_PATH_GLOBALS)
        {
            self.unset_global_raw(name);
        }
    }

    /// Whether a store to `name`, resolved from level `start`, would land
    /// outside the running procedure's own frame while stores are confined:
    /// a `::`-qualified or namespace-resolved name, a global at level 0, a
    /// local linked to another frame's variable, or any level but the
    /// running one. Reads are never checked.
    pub(crate) fn store_confined(&self, name: &str, start: usize) -> bool {
        self.store_confined_bytes(name.as_bytes(), start)
            .unwrap_or(true)
    }

    pub(super) fn store_confined_bytes(
        &self,
        name: &[u8],
        start: usize,
    ) -> Result<bool, tcl_syntax::value::ValueError> {
        if !self.limits.confined_stores {
            return Ok(false);
        }
        let protocol = self
            .name_policy_protocol()
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "confined variable naming",
            ))?
            .recipe();
        let input = protocol.combined_variable_input(name);
        Ok(self
            .var_binding_from_bytes(input.root().selected(), start)
            .is_none_or(|binding| self.store_binding_confined(&binding, start)))
    }

    pub(super) fn store_binding_confined(&self, binding: &VarBinding, start: usize) -> bool {
        self.limits.confined_stores
            && !(start != 0
                && start == self.current_level()
                && matches!(binding.owner, VarTableOwner::Frame(level) | VarTableOwner::CompiledLocal { level, .. } if level == start)
                && self.raw_variable_binding(binding).is_none_or(|id| {
                    !matches!(
                        self.var_arena.get(id).map(crate::vars::VarCell::state),
                        Some(VarState::Link(_) | VarState::NameLink(_))
                    )
                }))
    }

    pub(super) fn confined_store_error(name: &[u8], unset: bool) -> Completion<Value> {
        crate::command::err_with_code(
            [
                if unset {
                    b"can't unset \"".as_slice()
                } else {
                    b"can't set \"".as_slice()
                },
                name,
                b"\": stores are confined to the activation",
            ]
            .concat(),
            if unset {
                b"TCL UNSET VARNAME".as_slice()
            } else {
                b"TCL WRITE VARNAME".as_slice()
            },
        )
    }

    pub(super) fn confine_store_binding_bytes(
        &self,
        name: &[u8],
        binding: &VarBinding,
        start: usize,
        unset: bool,
    ) -> Result<(), Completion<Value>> {
        if self.store_binding_confined(binding, start) {
            return Err(Self::confined_store_error(name, unset));
        }
        Ok(())
    }

    pub(super) fn confine_store_parts_bytes(
        &mut self,
        root: &[u8],
        element: Option<&[u8]>,
        start: usize,
        unset: bool,
    ) -> Result<(), Completion<Value>> {
        if let Some(refused) = self.refused_completion() {
            return Err(refused);
        }
        if !self.limits.confined_stores {
            return Ok(());
        }
        let Some(protocol) = self.name_policy_protocol() else {
            return Err(self.refuse_host_command("confined variable naming is unavailable".into()));
        };
        let input = protocol.recipe().separate_variable_input(root, element);
        let binding = self.var_binding_from_bytes(input.root().selected(), start);
        if binding
            .as_ref()
            .is_none_or(|binding| self.store_binding_confined(binding, start))
        {
            return Err(Self::confined_store_error(root, unset));
        }
        Ok(())
    }

    pub(super) fn confine_store_bytes(
        &mut self,
        name: &[u8],
        start: usize,
        unset: bool,
    ) -> Result<(), Completion<Value>> {
        match self.store_confined_bytes(name, start) {
            Ok(false) => Ok(()),
            Ok(true) => Err(Self::confined_store_error(name, unset)),
            Err(error) => Err(crate::command::completion_from_cmd_error(
                self,
                error.into(),
            )),
        }
    }

    /// Refuse a store to `name`, resolved from level `start`, that
    /// [`Self::store_confined`] says lands outside the activation — an
    /// array's creation included. The refusal is an ordinary Tcl error
    /// raised before anything is written.
    pub(crate) fn confine_store(&self, name: &str, start: usize) -> Result<(), Completion<Value>> {
        if !self.store_confined(name, start) {
            return Ok(());
        }
        Err(crate::command::err_with_code(
            format!("can't set \"{name}\": stores are confined to the activation"),
            "TCL WRITE VARNAME",
        ))
    }

    /// Refuse `rand()` and `srand()` while stores are confined. The
    /// generator's seed is interpreter state every invocation shares:
    /// `srand` writes it and `rand` reads and advances what an earlier
    /// invocation left, so either would make one evaluation's answer
    /// depend on another's. Under 8.4 the functions are `expr` builtins no
    /// command restriction removes, so the refusal is here, where the draw
    /// is made. The refusal is an ordinary Tcl error.
    pub(crate) fn confine_generator(&self, function: &str) -> Result<(), Completion<Value>> {
        if !self.limits.confined_stores {
            return Ok(());
        }
        Err(err(format!(
            "can't call \"{function}\": stores are confined to the activation and the \
             generator's seed is not"
        )))
    }

    /// The `commands` limit value, if one is armed.
    pub(crate) fn command_limit_value(&self) -> Option<i64> {
        self.limits.interp.commands()
    }

    /// Arm (or disarm) the `commands` limit.
    pub(crate) fn set_command_limit_value(&mut self, limit: Option<i64>) {
        self.native_compiler_pass_owner
            .invalidate_ordinary_entry_observation();
        self.forget_exceeded(LimitKind::Commands);
        self.limits.interp.set_commands(limit);
    }

    /// Whether a `commands` limit is armed.
    pub(crate) fn command_limit_armed(&self) -> bool {
        self.limits.interp.commands().is_some()
    }

    /// Commands dispatched since the counter was last reset.
    pub(crate) fn command_count(&self) -> u64 {
        self.counters.commands_run
    }

    /// Zero the command counter and forget a breach — an embedder's
    /// per-invocation fuel refill.
    pub(crate) fn reset_command_count_inner(&mut self) {
        self.counters.commands_run = 0;
        self.cancellation.lift_limit();
        self.limits.exceeded = None;
    }

    /// Query or change `limit` of interpreter `id`. `None` means that an
    /// option has no value.
    pub(crate) fn limit_apply(
        &mut self,
        id: InterpId,
        limit: LimitType,
        words: &[Value],
    ) -> Result<Option<Value>, tcl_cmd_core::CmdError> {
        let caller = self.cur_interp();
        if id == caller {
            return Err(interp_limit::own_limits_error());
        }
        let view = self.in_interp(id, |vm| vm.limits.interp.view(&caller, limit, Value::clone));
        let version = self.runtime_version();
        match interp_limit::read_request(self, version, limit, &view, words)? {
            LimitRequest::Answer(value) => Ok(Some(value)),
            LimitRequest::MissingValue => Ok(None),
            LimitRequest::Change(change) => {
                self.in_interp(id, |vm| {
                    vm.native_compiler_pass_owner
                        .invalidate_ordinary_entry_observation();
                    vm.forget_exceeded(match limit {
                        LimitType::Commands => LimitKind::Commands,
                        LimitType::Time => LimitKind::WallClock,
                    });
                    vm.limits
                        .interp
                        .apply(&caller, limit, change, |script| script);
                });
                Ok(Some(Value::empty()))
            }
        }
    }
}
