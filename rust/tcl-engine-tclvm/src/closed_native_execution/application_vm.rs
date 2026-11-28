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

//! The private application VM: a native C9.1 core with memory-only I/O, an
//! input-restricted compiler and bounded limits. It issues no closed scope;
//! its owning backend admits the candidate first.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use tcl_codegen::compile_service::ApplicationInputCompileService;
use tcl_platform::{Host, NativeCIntegerAbi, NumericEnvironment};
use tcl_registry::{CommandRegistry, RegistrySemanticKey};
use tcl_runtime_api::NativeCompilationEntry;
use tcl_runtime_api::closed_native_consumer::{ClosedSourceRefusal, ClosedSourceTranscript};
use tcl_vm::{PreparedOwnedApplicationSource, Vm};

use super::{MemoryHost, MemoryWriter};

/// The release the private application VM runs.
const RELEASE: tcl_dialect::TclVersion = tcl_dialect::TclVersion::V9_1;

/// One private VM for one admitted candidate. It owns its host, compiler and
/// every value; nothing it holds is reachable by a caller.
pub struct PrivateApplicationVm {
    vm: Vm,
    host: Rc<MemoryHost>,
    observation: NativeCompilationEntry,
    commands: Vec<String>,
    scalars: Vec<String>,
    abi: NativeCIntegerAbi,
}

impl PrivateApplicationVm {
    /// Build the VM for `candidate`, compiled against `registry` itself. The
    /// compiler is installed once, before
    /// the first observation: `Vm::with_native_core` installs none, and
    /// `set_compiler` advances the compiler generation exactly once, which the
    /// prepared module then pins. `commands` are restricted and `scalars`
    /// must start absent before any observation is taken.
    ///
    /// # Errors
    /// `Currency` when `registry` does not carry `expected`; `NativeContext`
    /// for an unavailable profile, bootstrap, command or scalar root.
    pub fn new(
        registry: &Arc<CommandRegistry>,
        expected: &RegistrySemanticKey,
        candidate: &str,
        commands: Vec<String>,
        scalars: Vec<String>,
    ) -> Result<Self, ClosedSourceRefusal> {
        let profile =
            tcl_registry::model::ingress::resolve_known_environment(RELEASE.dialect_profile_name())
                .and_then(|environment| environment.catalogue_profile())
                .ok_or(ClosedSourceRefusal::NativeContext)?;
        if registry.snapshot().semantic_key() != *expected {
            return Err(ClosedSourceRefusal::Currency);
        }
        let host = Rc::new(MemoryHost::new());
        let mut vm = Vm::with_native_core(
            Box::new(MemoryWriter(Rc::clone(&host.sinks))),
            Rc::clone(&host) as Rc<dyn Host>,
            profile,
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .ok_or(ClosedSourceRefusal::NativeContext)?;
        vm.set_compiler(Box::new(ApplicationInputCompileService::new(
            profile,
            Arc::clone(registry),
            candidate,
        )));
        vm.set_command_limit(Some(256));
        vm.set_wall_clock_budget(Some(Duration::from_millis(250)));
        vm.set_value_size_limit(Some(4096));
        let observation = vm.restrict_closed_native_commands(&commands, &scalars)?;
        let abi = host
            .c_integer_abi()
            .map_err(|_| ClosedSourceRefusal::NativeContext)?;
        let private = Self {
            vm,
            host,
            observation,
            commands,
            scalars,
            abi,
        };
        private.capture_state()?;
        Ok(private)
    }

    /// The current entry, after checking that memory I/O is silent, the
    /// environment empty, no numeric error pending and the integer ABI
    /// unchanged.
    ///
    /// # Errors
    /// Refuses any of those, or a changed command, observer or scalar state.
    pub fn capture_state(&self) -> Result<NativeCompilationEntry, ClosedSourceRefusal> {
        let quiet = {
            let sinks = self
                .host
                .sinks
                .try_borrow()
                .map_err(|_| ClosedSourceRefusal::Currency)?;
            !sinks.refused && sinks.stdout.is_empty() && sinks.stderr.is_empty()
        };
        let empty_environment = self
            .host
            .environment
            .try_borrow()
            .map_err(|_| ClosedSourceRefusal::Currency)?
            .is_empty();
        let numeric = self
            .host
            .state()
            .map_err(|_| ClosedSourceRefusal::NativeContext)?;
        let abi = self
            .host
            .c_integer_abi()
            .map_err(|_| ClosedSourceRefusal::NativeContext)?;
        if !quiet
            || !empty_environment
            || numeric.range_error
            || numeric.domain_error
            || abi != self.abi
        {
            return Err(ClosedSourceRefusal::NativeContext);
        }
        self.vm
            .observe_closed_native_state(&self.commands, &self.scalars, &self.observation)
    }

    /// The integer ABI captured at construction.
    #[must_use]
    pub fn abi(&self) -> NativeCIntegerAbi {
        self.abi
    }

    /// Compile and admit `candidate` through the installed service.
    ///
    /// # Errors
    /// As [`Vm::prepare_owned_application_source`], or a state drift.
    pub fn prepare(
        &self,
        candidate: &str,
    ) -> Result<PreparedOwnedApplicationSource, ClosedSourceRefusal> {
        let before = self.capture_state()?;
        let prepared = self.vm.prepare_owned_application_source(
            candidate,
            &self.commands,
            &self.scalars,
            &self.observation,
        )?;
        if self.capture_state()? != before {
            return Err(ClosedSourceRefusal::Currency);
        }
        Ok(prepared)
    }

    /// Run the prepared candidate once, retire the VM and its compiler, and
    /// return the detached bytes.
    ///
    /// # Errors
    /// Refuses drift, any non-normal completion or limit breach, refused or
    /// standard-error output.
    pub fn execute(
        mut self,
        prepared: PreparedOwnedApplicationSource,
    ) -> Result<ClosedSourceTranscript, ClosedSourceRefusal> {
        self.capture_state()?;
        self.vm
            .execute_owned_application_preparation(prepared, &self.commands, &self.scalars)?;
        drop(self.observation);
        drop(self.vm);
        let mut sinks = self
            .host
            .sinks
            .try_borrow_mut()
            .map_err(|_| ClosedSourceRefusal::Currency)?;
        if sinks.refused || !sinks.stderr.is_empty() {
            return Err(ClosedSourceRefusal::Execution);
        }
        Ok(ClosedSourceTranscript {
            stdout: std::mem::take(&mut sinks.stdout),
            stderr: Vec::new(),
        })
    }
}
