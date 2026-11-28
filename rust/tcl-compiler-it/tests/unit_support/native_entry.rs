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

//! The interpreter-entry capture the moved unit tests share, rebuilt on
//! `tcl-vm`'s and `tcl-runtime-api`'s public API (the in-crate original is
//! `#[cfg(test)]` in `tcl-compiler/src/environment_ingress.rs`).
//!
//! An entry is captured from a real `tcl_vm::Vm` with its native core
//! installed: the VM's compiler is swapped for a capture that records the
//! entry it is handed and declines to compile. Nothing here manufactures a
//! command row or a trace flag.

use std::cell::RefCell;
use std::rc::Rc;

/// Keep the original interpreter alive while a test consumes a weak
/// observation. Command snapshots alone retain no registration-world owner.
pub fn captured_native_entry_with_owner(
    profile: &'static tcl_dialect::DialectProfile,
) -> (tcl_vm::Vm, tcl_runtime_api::NativeCompilationEntry) {
    captured_native_entry_with_owner_using(profile, |_| {})
}

/// The same capture after `setup` has run public command set-up on the VM.
pub fn captured_native_entry_with_owner_using(
    profile: &'static tcl_dialect::DialectProfile,
    setup: impl FnOnce(&mut tcl_vm::Vm),
) -> (tcl_vm::Vm, tcl_runtime_api::NativeCompilationEntry) {
    captured_native_entry_with_request(profile, setup, |vm| {
        assert!(vm.try_compile_function("set entry_probe 1").is_err());
    })
}

/// Capture the real interpreter's original command and fixed-math entry.
/// This attests registration only.
pub fn captured_native_entry(profile: &'static tcl_dialect::DialectProfile) -> CapturedNativeEntry {
    let (owner, entry) = captured_native_entry_with_owner(profile);
    CapturedNativeEntry { entry, owner }
}

/// A captured entry and the interpreter it came from.
pub struct CapturedNativeEntry {
    entry: tcl_runtime_api::NativeCompilationEntry,
    owner: tcl_vm::Vm,
}

impl CapturedNativeEntry {
    pub fn as_entry(&self) -> &tcl_runtime_api::NativeCompilationEntry {
        &self.entry
    }

    pub fn retain<T>(self, value: T) -> RetainedNativeFixture<T> {
        RetainedNativeFixture::new(value, self.owner)
    }
}

impl std::ops::Deref for CapturedNativeEntry {
    type Target = tcl_runtime_api::NativeCompilationEntry;
    fn deref(&self) -> &Self::Target {
        &self.entry
    }
}

impl std::ops::DerefMut for CapturedNativeEntry {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.entry
    }
}

/// A test value that retires before its interpreter, which stays live through
/// every query of the value.
pub struct RetainedNativeFixture<T> {
    value: T,
    _owner: tcl_vm::Vm,
}

impl<T> RetainedNativeFixture<T> {
    pub fn new(value: T, owner: tcl_vm::Vm) -> Self {
        Self {
            value,
            _owner: owner,
        }
    }
}

impl<T> std::ops::Deref for RetainedNativeFixture<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T> std::ops::DerefMut for RetainedNativeFixture<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.value
    }
}

/// A compilation unit kept with the interpreter whose entry it was built from.
pub type RetainedNativeUnit =
    RetainedNativeFixture<tcl_compiler::compilation_unit::CompilationUnit>;

fn captured_native_entry_with_request(
    profile: &'static tcl_dialect::DialectProfile,
    setup: impl FnOnce(&mut tcl_vm::Vm),
    request: impl FnOnce(&mut tcl_vm::Vm),
) -> (tcl_vm::Vm, tcl_runtime_api::NativeCompilationEntry) {
    struct Capture(Rc<RefCell<Option<tcl_runtime_api::NativeCompilationEntry>>>);
    impl tcl_runtime_api::CompileService for Capture {
        type Module = tcl_bytecode::ModuleAsm;
        fn compile_script_bytes_with_entry(
            &self,
            _: tcl_runtime_api::ScriptCompileTargetBytes<'_>,
            _: &'static tcl_dialect::DialectProfile,
            entry: &tcl_runtime_api::NativeCompilationEntry,
        ) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            *self.0.borrow_mut() = Some(entry.clone());
            self.compile("")
        }
        fn compile_procedure_bytes_with_entry(
            &self,
            _: tcl_runtime_api::ProcedureCompileTargetBytes<'_>,
            _: &'static tcl_dialect::DialectProfile,
            entry: &tcl_runtime_api::NativeCompilationEntry,
            _: tcl_runtime_api::ProcedureDispatch,
        ) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            *self.0.borrow_mut() = Some(entry.clone());
            self.compile("")
        }
        fn script_command_plan_bytes_with_entry(
            &self,
            source: &tcl_runtime_api::SourceImage,
            _: &'static tcl_dialect::DialectProfile,
            _: &tcl_runtime_api::NativeCompilationEntry,
        ) -> Result<tcl_runtime_api::ScriptCommandPlan, tcl_runtime_api::CompileError> {
            Ok(tcl_runtime_api::ScriptCommandPlan::complete(source.len()))
        }

        fn compile(&self, _: &str) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            Err(tcl_runtime_api::CompileError::Unsupported(
                "entry capture only".into(),
            ))
        }

        fn compile_script_with_entry(
            &self,
            _: tcl_runtime_api::ScriptCompileTarget<'_>,
            _: &'static tcl_dialect::DialectProfile,
            entry: &tcl_runtime_api::NativeCompilationEntry,
        ) -> Result<Self::Module, tcl_runtime_api::CompileError> {
            *self.0.borrow_mut() = Some(entry.clone());
            self.compile("")
        }
    }

    let captured = Rc::new(RefCell::new(None));
    let mut vm = tcl_vm::Vm::with_native_core(
        Box::new(std::io::sink()),
        Rc::new(tcl_vm::host_native::NativeHost::new()),
        profile,
        tcl_registry::special_vars::NativeBootstrapInputs {
            package_path: Vec::new(),
            default_library: None,
        },
    )
    .expect("authentic native registration before entry capture");
    setup(&mut vm);
    vm.set_compiler(Box::new(Capture(Rc::clone(&captured))));
    request(&mut vm);
    let entry = captured
        .borrow_mut()
        .take()
        .expect("actual interpreter compilation entry");
    (vm, entry)
}
