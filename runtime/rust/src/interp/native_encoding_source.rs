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

//! Thin original argv stages for the shared byte encoding/source owner.

use super::{native_arguments::OriginalArguments, Interp};
use std::rc::Rc;
use tcl_cmd_core::{
    channel::ChannelEncoding,
    encoding::{NativeEncodingNameProtocol, NativeEncodingNamePurpose, OriginalSourceFileOps},
    CmdError,
};
use tcl_platform::{HostError, SystemEncoding};
use tcl_syntax::value::ValueError;

pub(crate) fn lookup(
    interpreter: &mut Interp,
    arguments: &OriginalArguments,
    index: usize,
    protocol: NativeEncodingNameProtocol,
    purpose: NativeEncodingNamePurpose,
    bytes: &[u8],
) -> Result<ChannelEncoding, CmdError> {
    let original = arguments.original(index)?;
    arguments.check_original_for(interpreter, index, original)?;
    let host = interpreter.host();
    let result =
        tcl_cmd_core::encoding::resolve_original_encoding_name(protocol, purpose, bytes, |name| {
            let catalogue = host.encoding_catalogue();
            arguments.check_original_for(interpreter, index, original)?;
            // A provider is authoritative for the names it supplies; without
            // one, only a stock encoding has a conversion to be missing.
            let Some(catalogue) = catalogue else {
                if !tcl_cmd_core::encoding::is_unconverted_stock_encoding(name) {
                    return Ok(None);
                }
                return Err(
                    ValueError::CommandProtocolUnavailable("original encoding catalogue").into(),
                );
            };
            let result = catalogue.lookup(name);
            arguments.check_original_for(interpreter, index, original)?;
            result.map_err(|_| {
                ValueError::CommandProtocolUnavailable("original encoding catalogue lookup").into()
            })
        });
    let result = result.map_err(|error| arguments.retain_refusal(error));
    arguments.check_original_for(interpreter, index, original)?;
    result
}

pub(crate) struct SourceOps<'a> {
    pub(crate) interpreter: &'a mut Interp,
    pub(crate) arguments: &'a OriginalArguments,
    pub(crate) encoding_at: Option<usize>,
    pub(crate) reached: Vec<usize>,
}

impl OriginalSourceFileOps for SourceOps<'_> {
    fn original_bytes(&mut self, index: usize) -> Result<Rc<[u8]>, CmdError> {
        self.reached.push(index + 1);
        self.arguments.bytes(index + 1)
    }
    fn external_filename_bytes(
        &mut self,
        units: &[u32],
        encoding: SystemEncoding,
    ) -> Result<Vec<u8>, CmdError> {
        let host = self.interpreter.host();
        let filesystem = host.filesystem();
        self.check()?;
        let reached: Result<Vec<u8>, CmdError> = filesystem.map_or_else(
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
            if let Some(cause) = error.native_execution_refusal() {
                self.interpreter.refuse_native_execution(cause.clone());
            }
        }
        self.check()?;
        reached
    }
    fn system_encoding(&self) -> SystemEncoding {
        self.interpreter.system_encoding()
    }
    fn open_file(
        &mut self,
        path: &[u8],
    ) -> Result<Result<Box<dyn tcl_platform::SourceFile>, HostError>, CmdError> {
        let host = self.interpreter.host();
        let filesystem = host.filesystem();
        self.check()?;
        Ok(filesystem.map_or(Err(HostError::Unsupported), |fs| fs.open_source_bytes(path)))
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
            self.interpreter,
            self.arguments,
            index + 1,
            protocol,
            NativeEncodingNamePurpose::Channel,
            name,
        )
    }
    fn retain_failure(&mut self, error: &CmdError) {
        if let Some(cause) = error.native_execution_refusal() {
            self.interpreter.refuse_native_execution(cause.clone());
        }
    }
    fn check(&mut self) -> Result<(), CmdError> {
        self.arguments.check_for(self.interpreter)?;
        for &index in &self.reached {
            let original = self.arguments.original(index)?;
            self.arguments
                .check_original_for(self.interpreter, index, original)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
