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

//! Bytecode the public compile service emits for a source text, for tests
//! that observe codegen through what it compiles.

use tcl_bytecode::{FunctionAsm, ModuleAsm, Op};
use tcl_codegen::compile_service::BytecodeCompileService;
use tcl_runtime_api::{CommandEvaluation, CompileService, ScriptCompileTarget};

fn profile(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
}

/// The whole module `source` compiles to for the `release` environment.
pub fn module(release: &str, source: &str) -> ModuleAsm {
    let profile = profile(release);
    BytecodeCompileService::for_profile(profile)
        .compile_for_profile(source, profile)
        .unwrap_or_else(|error| panic!("{release}: {source:?}: {error:?}"))
}

/// The top level of a runtime script target, compiled or evaluated directly.
pub fn script(release: &str, source: &str, evaluation: CommandEvaluation) -> FunctionAsm {
    let profile = profile(release);
    BytecodeCompileService::for_profile(profile)
        .compile_script_for_profile(
            ScriptCompileTarget {
                source,
                namespace: "",
                evaluation,
            },
            profile,
        )
        .unwrap_or_else(|error| panic!("{release}: {source:?}: {error:?}"))
        .top_level
}

/// The body of `proc p {params} {body}` as an interpreter of `release`
/// compiles it when the script calls it (every argument `0`).
pub fn proc_body(release: &str, params: &str, body: &str) -> FunctionAsm {
    let arguments = " 0".repeat(params.split_whitespace().count());
    crate::vm_compiled::procedure(
        release,
        &format!("proc p {{{params}}} {{{body}}}; p{arguments}"),
        "::p",
    )
}

/// As [`proc_body`], after the interpreter has evaluated `prelude`.
pub fn proc_body_after(release: &str, prelude: &str, params: &str, body: &str) -> FunctionAsm {
    let arguments = " 0".repeat(params.split_whitespace().count());
    crate::vm_compiled::procedure(
        release,
        &format!("{prelude}\nproc p {{{params}}} {{{body}}}; p{arguments}"),
        "::p",
    )
}

/// The top level an interpreter of `release` compiles for `source`.
pub fn vm_top(release: &str, source: &str) -> FunctionAsm {
    crate::vm_compiled::top_level(release, source)
}

pub fn ops(function: &FunctionAsm) -> Vec<Op> {
    function.instructions.iter().map(|i| i.op).collect()
}

pub fn has_literal(function: &FunctionAsm, bytes: &[u8]) -> bool {
    function
        .literals
        .entries()
        .iter()
        .any(|literal| literal.bytes() == bytes)
}

/// The release-compiled mark the VM carries on the invoke of `command`
/// with `args` (each word with whether it is braced), compiled for
/// `release` in a procedure body or as a runtime script.
pub fn release_mark(
    release: &str,
    in_procedure: bool,
    command: &str,
    args: &[(&str, bool)],
) -> Option<tcl_bytecode::ReleaseCompiled> {
    let mut source = command.to_owned();
    for (text, braced) in args {
        source.push(' ');
        if *braced {
            source.push('{');
            source.push_str(text);
            source.push('}');
        } else {
            source.push_str(text);
        }
    }
    let function = if in_procedure {
        proc_body(release, "", &source)
    } else {
        script(release, &source, CommandEvaluation::Compiled)
    };
    function
        .instructions
        .iter()
        .find(|instruction| {
            matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4)
                && instruction.source_cmd_text.bytes() == source.as_bytes()
        })
        .and_then(|instruction| instruction.release_compiled)
}

/// The procedure body `release`'s compile service emits for `source`, with
/// `params`, under a compilation entry captured from a real interpreter of
/// that release.
pub fn entry_procedure(release: &str, params: &[&str], source: &[u8]) -> ModuleAsm {
    use tcl_runtime_api::{ProcedureCompileTargetBytes, ProcedureDispatch};
    let profile = tcl_dialect::DialectProfile::find(release).expect("catalogued release");
    let (_owner, entry) = crate::test_support::captured_native_entry_with_owner(profile);
    let parameters = params
        .iter()
        .map(|name| tcl_runtime_api::NameBytes::from(name.as_bytes()))
        .collect::<Vec<_>>();
    let image = tcl_runtime_api::SourceImage::native(source);
    BytecodeCompileService::for_profile(profile)
        .compile_procedure_bytes_with_entry(
            ProcedureCompileTargetBytes {
                source: &image,
                parameters: &parameters,
                namespace: &tcl_runtime_api::ByteNamespacePath::root(),
            },
            profile,
            &entry,
            ProcedureDispatch::Optimised,
        )
        .unwrap_or_else(|error| panic!("{release}: {error}"))
}

/// As [`entry_procedure`], with whitespace-separated `params` and a text
/// body, returning the compiled procedure body.
pub fn entry_body(release: &str, params: &str, body: &str) -> FunctionAsm {
    let params = params.split_whitespace().collect::<Vec<_>>();
    entry_procedure(release, &params, body.as_bytes()).top_level_body
}
