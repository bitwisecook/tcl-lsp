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

//! Actual abstract bootstrap allocation; pure recipes never issue stock roles.
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_runtime_api::{CompileError, CompileService, NativeCompilationEntry, SourceImage};

struct Capture(Rc<RefCell<Option<NativeCompilationEntry>>>);
impl CompileService for Capture {
    type Module = tcl_bytecode::ModuleAsm;
    fn compile_script_bytes_with_entry(
        &self,
        _: tcl_runtime_api::ScriptCompileTargetBytes<'_>,
        _: &'static tcl_dialect::DialectProfile,
        entry: &NativeCompilationEntry,
    ) -> Result<Self::Module, CompileError> {
        *self.0.borrow_mut() = Some(entry.clone());
        self.compile("")
    }
    fn compile_script_with_entry(
        &self,
        _: tcl_runtime_api::ScriptCompileTarget<'_>,
        _: &'static tcl_dialect::DialectProfile,
        entry: &NativeCompilationEntry,
    ) -> Result<Self::Module, CompileError> {
        *self.0.borrow_mut() = Some(entry.clone());
        self.compile("")
    }
    fn script_command_plan_bytes_with_entry(
        &self,
        source: &SourceImage,
        _: &'static tcl_dialect::DialectProfile,
        _: &NativeCompilationEntry,
    ) -> Result<tcl_runtime_api::ScriptCommandPlan, CompileError> {
        Ok(tcl_runtime_api::ScriptCommandPlan::complete(source.len()))
    }
    fn compile(&self, _: &str) -> Result<Self::Module, CompileError> {
        Err(CompileError::Unsupported(
            "actual bootstrap entry capture only".into(),
        ))
    }
}
fn entry(vm: &mut Vm) -> NativeCompilationEntry {
    let retained = Rc::new(RefCell::new(None));
    vm.set_compiler(Box::new(Capture(Rc::clone(&retained))));
    assert!(vm.try_compile_function("set bootstrap_probe 1").is_err());
    retained
        .borrow_mut()
        .take()
        .expect("actual compilation ingress")
}
fn binding(
    entry: &NativeCompilationEntry,
) -> Option<&tcl_runtime_api::native_compilation::NativeCompilationBinding> {
    entry.commands.iter().find(|row| {
        row.slot.namespace == ["oo".to_owned()] && row.slot.simple.as_bytes() == b"abstract"
    })
}

#[test]
fn original_abstract_bootstrap_preserves_surface_absence_without_erasing_physical_class() {
    crate::install_surfaces();
    // Implementation contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.1"));
    assert!(binding(&entry(&mut vm)).is_some());
    vm.set_dialect_profile(tcl_vm::test_support::profile("tcl8.6"));
    assert!(binding(&entry(&mut vm)).is_none());
}

#[test]
fn original_abstract_metaclass_manufactures_only_through_the_actual_public_maker() {
    crate::install_surfaces();
    // Implementation contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.1"));
    let result = vm.invoke_command(
        "::oo::abstract",
        &[Value::string("create"), Value::string("AbstractActual")],
    );
    assert_eq!(result.code, Code::Ok);
    assert_eq!(result.result.string_bytes().as_ref(), b"::AbstractActual");
    assert_eq!(
        vm.invoke_command("AbstractActual", &[Value::string("new")])
            .code,
        Code::Error
    );
    assert_eq!(
        vm.invoke_command(
            "oo::class",
            &[Value::string("create"), Value::string("ConcreteActual")]
        )
        .code,
        Code::Ok
    );
    assert_eq!(
        vm.invoke_command(
            "oo::define",
            &[
                Value::string("ConcreteActual"),
                Value::string("superclass"),
                Value::string("AbstractActual")
            ]
        )
        .code,
        Code::Ok
    );
    assert_eq!(
        vm.invoke_command(
            "ConcreteActual",
            &[Value::string("create"), Value::string("ActualObject")]
        )
        .code,
        Code::Ok
    );
}
