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

//! Typed host-callback failures cross the engine boundary outside guest
//! handlers, and the engine takes its next entry afterwards.

use std::rc::Rc;

use tcl_engine_api::{
    CommandRegistrar, CompileUnit, Engine, EngineError, HostCommand, HostOutcome, Value,
};
use tcl_engine_tclvm::TclVmEngine;
use tcl_runtime_api::NativeExecutionError;
use tcl_syntax::raw_string::NativeValueAccessRefusal;

struct Typed(NativeExecutionError);
impl HostCommand for Typed {
    fn invoke(&self, _: &[Value]) -> Result<HostOutcome, EngineError> {
        Err(EngineError::execution_failure(self.0.clone()))
    }
}

#[test]
fn original_engine_typed_callback_failure_stops_guest_continuation_and_allows_next_entry() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut engine = TclVmEngine::new();
    let first = NativeExecutionError::ValueAccessRefusal(
        NativeValueAccessRefusal::CommandProtocolUnavailable("actual Engine callback cause"),
    );
    engine
        .define_command("originalTyped", Rc::new(Typed(first.clone())))
        .unwrap();
    let handle = engine
        .compile(CompileUnit {
            name: "typed",
            parameters: &[],
            body: "set ::before BEFORE; catch {originalTyped}; set ::after LATER",
        })
        .unwrap();
    assert_eq!(
        engine.invoke(&handle, &[]).unwrap_err(),
        EngineError::execution_failure(first)
    );
    assert!(engine.vm_mut().get_var("after").is_none());
    assert_eq!(engine.variable("before").unwrap().as_str(), Some("BEFORE"));
    assert_eq!(
        engine
            .eval_in_invocation("return NEXT")
            .unwrap()
            .value
            .as_str(),
        Some("NEXT")
    );
}

struct Nested {
    first: NativeExecutionError,
    later: NativeExecutionError,
}
impl HostCommand for Nested {
    fn invoke(&self, _: &[Value]) -> Result<HostOutcome, EngineError> {
        Err(EngineError::Unsupported(
            "nested invocation needs its actual registrar",
        ))
    }
    fn invoke_with_registrar(
        &self,
        registrar: &mut dyn CommandRegistrar,
        _: &[Value],
    ) -> Result<HostOutcome, EngineError> {
        let error = registrar
            .eval_in_invocation("originalInnerTyped")
            .unwrap_err();
        assert_eq!(error, EngineError::execution_failure(self.first.clone()));
        Err(EngineError::execution_failure(self.later.clone()))
    }
}

#[test]
fn original_engine_registrar_retains_earlier_nested_failure_before_later_callback_cause() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut engine = TclVmEngine::new();
    let first = NativeExecutionError::ValueAccessRefusal(
        NativeValueAccessRefusal::CommandProtocolUnavailable("actual nested original cause"),
    );
    let later = NativeExecutionError::ValueAccessRefusal(
        NativeValueAccessRefusal::CommandProtocolUnavailable("later outer callback cause"),
    );
    engine
        .define_command("originalInnerTyped", Rc::new(Typed(first.clone())))
        .unwrap();
    engine
        .define_command(
            "originalNested",
            Rc::new(Nested {
                first: first.clone(),
                later,
            }),
        )
        .unwrap();
    assert_eq!(
        engine
            .eval_in_invocation("catch {originalNested}; set ::later LATER")
            .unwrap_err(),
        EngineError::execution_failure(first)
    );
    assert!(engine.vm_mut().get_var("later").is_none());
    assert_eq!(
        engine
            .eval_in_invocation("return RESTORED")
            .unwrap()
            .value
            .as_str(),
        Some("RESTORED")
    );
}
