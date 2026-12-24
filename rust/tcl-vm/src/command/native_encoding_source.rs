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

//! Original encoding-name and source stages under the actual Name operation.

use super::{Value, Vm, completion_from_cmd_error, completion_from_tcl_error, native_wrong_args};
use crate::interp::native_name_consumers::OriginalNameConsumerScope;
use crate::interp::{LogicalSourceFileEntry, PreparedSourceImage};
use std::rc::Rc;
use tcl_cmd_core::{
    CmdError,
    channel::ChannelEncoding,
    encoding::{NativeEncodingNameProtocol, NativeEncodingNamePurpose, OriginalSourceFileOps},
};
use tcl_platform::{HostError, SystemEncoding};
use tcl_runtime_api::Completion;
use tcl_syntax::value::ValueError;

fn retain(vm: &mut Vm, error: &CmdError) {
    if let Some(cause) = error.native_execution_refusal() {
        vm.retain_tcl_host_failure(crate::error::TclHostFailure::Execution(cause.clone()));
    }
}

fn lookup(
    vm: &mut Vm,
    names: &OriginalNameConsumerScope,
    original: &Value,
    protocol: NativeEncodingNameProtocol,
    purpose: NativeEncodingNamePurpose,
    bytes: &[u8],
) -> Result<ChannelEncoding, CmdError> {
    names.current_for_value(vm, original)?;
    let result =
        tcl_cmd_core::encoding::resolve_original_encoding_name(protocol, purpose, bytes, |name| {
            let host = vm.host_rc();
            let catalogue = host.encoding_catalogue();
            names.current_for_value(vm, original)?;
            // Stock system encoding names are ASCII. Without a provider, a
            // non-ASCII name cannot name a stock codec; a provider remains
            // authoritative for any additional names it supplies.
            let Some(catalogue) = catalogue else {
                if matches!(purpose, NativeEncodingNamePurpose::System(_)) && !name.is_ascii() {
                    return Ok(None);
                }
                return Err(
                    ValueError::CommandProtocolUnavailable("original encoding catalogue").into(),
                );
            };
            let result = catalogue.lookup(name);
            names.current_for_value(vm, original)?;
            result.map_err(|_| {
                ValueError::CommandProtocolUnavailable("original encoding catalogue lookup").into()
            })
        });
    if let Err(error) = &result {
        retain(vm, error);
    }
    names.current_for_value(vm, original)?;
    result
}

pub(super) fn set_system(vm: &mut Vm, original: &Value) -> Completion<Value> {
    let names = match OriginalNameConsumerScope::enter(vm) {
        Ok(names) => names,
        Err(error) => return completion_from_cmd_error(vm, error),
    };
    let reached = (|| -> Result<Value, CmdError> {
        let protocol = vm
            .native_invocation_dialect()
            .native_encoding_name_protocol()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original encoding system protocol",
            ))?;
        let bytes = names.read(vm, original)?;
        let default = vm.default_system_encoding();
        let encoding = lookup(
            vm,
            &names,
            original,
            protocol,
            NativeEncodingNamePurpose::System(default),
            &bytes,
        )?
        .system_encoding()
        .ok_or(ValueError::CommandProtocolUnavailable(
            "system encoding representation",
        ))?;
        names.check(vm)?;
        vm.set_system_encoding(encoding);
        names.check(vm)?;
        Ok(Value::empty())
    })();
    if let Err(error) = &reached {
        retain(vm, error);
    }
    if let Err(error) = names.finish(vm) {
        return completion_from_cmd_error(vm, error);
    }
    match reached {
        Ok(value) => super::ok(value),
        Err(error) => completion_from_cmd_error(vm, error),
    }
}

struct SourceOps<'a> {
    vm: &'a mut Vm,
    names: &'a OriginalNameConsumerScope,
    args: &'a [Value],
    encoding_at: Option<usize>,
    reached: Vec<usize>,
    logical: Option<&'a LogicalSourceFileEntry<'a>>,
}
impl OriginalSourceFileOps for SourceOps<'_> {
    fn original_bytes(&mut self, index: usize) -> Result<Rc<[u8]>, CmdError> {
        self.reached.push(index);
        let bytes = self.names.read(self.vm, &self.args[index])?;
        if let Some(entry) = self.logical {
            entry.admit_original_bytes(self.vm, index, &self.args[index], &bytes)?;
        }
        Ok(bytes)
    }
    fn external_filename_bytes(
        &mut self,
        units: &[u32],
        encoding: SystemEncoding,
    ) -> Result<Vec<u8>, CmdError> {
        let host = self.vm.host_rc();
        let filesystem = host.filesystem();
        self.check()?;
        let reached = filesystem.map_or_else(
            || {
                Err(
                    ValueError::CommandProtocolUnavailable("source filesystem filename conversion")
                        .into(),
                )
            },
            |filesystem| {
                filesystem
                    .source_filename_bytes(units, encoding)
                    .map_err(|_| {
                        ValueError::CommandProtocolUnavailable(
                            "source filesystem filename conversion",
                        )
                        .into()
                    })
            },
        );
        if let Err(error) = &reached {
            retain(self.vm, error);
        }
        self.check()?;
        reached
    }
    fn system_encoding(&self) -> SystemEncoding {
        self.vm.system_encoding()
    }
    fn open_file(
        &mut self,
        path: &[u8],
    ) -> Result<Result<Box<dyn tcl_platform::SourceFile>, HostError>, CmdError> {
        let host = self.vm.host_rc();
        let filesystem = host.filesystem();
        self.check()?;
        // C's `Tcl_FSOpenFileChannel` reports ENOENT when no filesystem claims the path.
        Ok(filesystem.map_or(Err(HostError::NotFound), |fs| fs.open_source_bytes(path)))
    }
    fn lookup_encoding(
        &mut self,
        protocol: NativeEncodingNameProtocol,
        name: &[u8],
    ) -> Result<ChannelEncoding, CmdError> {
        let index = self
            .encoding_at
            .ok_or(ValueError::CommandProtocolUnavailable(
                "source encoding operand",
            ))?;
        lookup(
            self.vm,
            self.names,
            &self.args[index],
            protocol,
            NativeEncodingNamePurpose::Channel,
            name,
        )
    }
    fn retain_failure(&mut self, error: &CmdError) {
        retain(self.vm, error);
    }
    fn check(&mut self) -> Result<(), CmdError> {
        self.names.check(self.vm)?;
        for &index in &self.reached {
            self.names.current_for_value(self.vm, &self.args[index])?;
        }
        if let Some(entry) = self.logical {
            entry.check(self.vm)?;
        }
        Ok(())
    }
}

pub(super) fn source(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let names = match OriginalNameConsumerScope::enter(vm) {
        Ok(names) => names,
        Err(error) => return completion_from_cmd_error(vm, error),
    };
    let operation = names.operation_scope().clone();
    let reached = source_in(vm, args, &names);
    if let Err(error) = names.finish(vm) {
        drop(reached);
        let first = operation.check(vm).err().unwrap_or(error);
        return completion_from_cmd_error(vm, first);
    }
    if let Err(error) = operation.check(vm) {
        drop(reached);
        let first = operation.check(vm).err().unwrap_or(error);
        return completion_from_cmd_error(vm, first);
    }
    reached
}

/// C matches the first word against an exact option table at the counts it
/// accepts, so a miss there is `bad option`; any other layout is wrong # args.
fn invalid_source_layout(
    vm: &mut Vm,
    grammar: tcl_native_model::source_file::SourceFileGrammar,
    count: usize,
    first: Option<&[u8]>,
) -> Completion<Value> {
    if let (Some(table), Some(first)) = (grammar.option_table(count), first)
        && let Err(error) = tcl_cmd_core::prefix::OptionTable::exact_only("option", table)
            .index_of_in(first, vm.runtime_version())
    {
        return completion_from_cmd_error(vm, error);
    }
    native_wrong_args(vm, grammar.synopsis())
}

fn source_in(vm: &mut Vm, args: &[Value], names: &OriginalNameConsumerScope) -> Completion<Value> {
    let dialect = vm.native_invocation_dialect();
    let native_grammar = dialect.source_file_grammar();
    let logical = if native_grammar.is_none() {
        match vm.logical_source_file_entry(names, args) {
            Ok(entry) => entry,
            Err(error) => return completion_from_cmd_error(vm, error),
        }
    } else {
        None
    };
    let Some(grammar) =
        native_grammar.or_else(|| logical.as_ref().map(LogicalSourceFileEntry::grammar))
    else {
        return completion_from_cmd_error(
            vm,
            ValueError::CommandProtocolUnavailable("native source grammar").into(),
        );
    };
    let Some(protocol) = dialect
        .native_source_file_protocol()
        .or_else(|| logical.as_ref().map(LogicalSourceFileEntry::protocol))
    else {
        return completion_from_cmd_error(
            vm,
            ValueError::CommandProtocolUnavailable("native source file protocol").into(),
        );
    };
    let first = if args.len() > 1
        && grammar != tcl_native_model::source_file::SourceFileGrammar::Filename
    {
        match names.read(vm, &args[0]) {
            Ok(bytes) => Some(bytes),
            Err(error) => return completion_from_cmd_error(vm, error),
        }
    } else {
        None
    };
    let tcl_native_model::source_file::SourceFileSelection::Selected(selected) =
        grammar.select_original(args.len(), first.as_deref())
    else {
        return invalid_source_layout(vm, grammar, args.len(), first.as_deref());
    };
    let prepared = tcl_cmd_core::encoding::prepare_source_file(
        &mut SourceOps {
            vm,
            names,
            args,
            encoding_at: selected.encoding_at,
            reached: Vec::new(),
            logical: logical.as_ref(),
        },
        protocol,
        selected.path_at,
        selected.encoding_at,
    );
    let prepared = match prepared {
        Ok(prepared) => prepared,
        Err(error) => return completion_from_cmd_error(vm, error),
    };
    let path = prepared.path.as_slice();
    let package_scope = selected.no_package.then(|| vm.take_package_file_scope());
    if let Err(error) = vm.record_package_source_file(path) {
        if let Some(scope) = package_scope {
            vm.restore_package_file_scope(scope);
        }
        return completion_from_cmd_error(vm, error.into());
    }
    run_source_script(vm, names, prepared, package_scope)
}

/// Run the file as an activation of its own, so a coroutine can yield inside
/// it.
fn run_source_script(
    vm: &mut Vm,
    names: &OriginalNameConsumerScope,
    prepared: tcl_cmd_core::encoding::PreparedSourceFile,
    package_scope: Option<Vec<tcl_core_types::NameBytes>>,
) -> Completion<Value> {
    let path = prepared.path.as_slice();
    let suspended = SuspendedSource {
        path: path.to_vec(),
        script_paths: vm.script_paths(),
        package_source_paths: vm.package_source_paths(),
        package_scope,
    };
    vm.enter_package_source_path(path);
    if let Ok(label) = std::str::from_utf8(path) {
        vm.push_script(label.to_owned());
    }
    let image = tcl_lexer::SourceImage::native(std::sync::Arc::<[u8]>::from(prepared.script));
    let evaluation = match vm.native_invocation_dialect().native_source_file_protocol() {
        Some(tcl_cmd_core::encoding::NativeSourceFileProtocol::CSystem(version))
            if tcl_registry::release_compilation::evaluates_script_directly(
                version, "source", 1,
            ) =>
        {
            tcl_runtime_api::CommandEvaluation::Direct
        }
        _ => tcl_runtime_api::CommandEvaluation::Compiled,
    };
    let completion = match vm.prepare_source_image(&image, None, evaluation) {
        Ok(PreparedSourceImage::Unit { unit, fatal_tail }) => {
            vm.pending.eval = Some(crate::exec::EvalReq {
                script: *unit,
                label: None,
                cleanup_proc: None,
                fatal_tail,
                selected_frame_restore: None,
                package: None,
                source_file: Some(Box::new(suspended)),
            });
            return super::ok(Value::empty());
        }
        Ok(PreparedSourceImage::Completed(completion)) => completion,
        Err(error) => completion_from_tcl_error(vm, error),
    };
    if let Err(error) = names.check(vm) {
        suspended.restore(vm);
        return completion_from_cmd_error(vm, error);
    }
    suspended.settle(vm, completion)
}

/// A `source` whose file is running: what the interpreter named before it.
/// C keeps these in the command's own frame and puts them back when the file
/// ends, so a coroutine suspended in the file leaves `info script` on it.
pub(crate) struct SuspendedSource {
    path: Vec<u8>,
    script_paths: Vec<String>,
    package_source_paths: Vec<Vec<u8>>,
    package_scope: Option<Vec<tcl_core_types::NameBytes>>,
}

impl SuspendedSource {
    pub(crate) fn restore(self, vm: &mut Vm) {
        vm.restore_script_paths(self.script_paths);
        vm.restore_package_source_paths(self.package_source_paths);
        if let Some(scope) = self.package_scope {
            vm.restore_package_file_scope(scope);
        }
    }

    /// Complete the `source` command with its script's completion.
    pub(crate) fn settle(self, vm: &mut Vm, completion: Completion<Value>) -> Completion<Value> {
        if completion.code == tcl_core_types::Code::Error {
            vm.clear_error_logged();
        }
        annotate_source_file_error(vm, &self.path, &completion);
        self.restore(vm);
        vm.settle_package_source_completion(completion)
    }
}

fn annotate_source_file_error(vm: &mut Vm, path: &[u8], completion: &Completion<Value>) {
    // C's `Tcl_FSEvalFileEx`: an error leaving the file adds its
    // `(file "PATH" line N)` frame (the path cut at 150 bytes, `...` after a
    // cut from 8.5); an error a `return` settles names no file.
    if completion.code == tcl_core_types::Code::Error && !vm.uses_jim_error_stack() {
        let text = tcl_cmd_core::error::file_frame_text(path, vm.runtime_version());
        let mut frame = b"\n    (".to_vec();
        frame.extend_from_slice(&text);
        frame.extend_from_slice(format!(" line {})", vm.error_line()).as_bytes());
        let message = completion.result.string_bytes();
        vm.seed_file_error_frame(&*message, frame);
    }
}
