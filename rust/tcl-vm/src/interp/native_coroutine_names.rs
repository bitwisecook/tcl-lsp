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

//! Coroutine publication retains original names and exact existing holders.

use super::{CommandSlot, Vm};
use crate::Value;
use tcl_cmd_core::CmdError;
use tcl_syntax::{
    naming::{NamePolicyAuthority, NativeNameContext},
    value::ValueError,
};

impl Vm {
    pub(crate) fn native_coroutine_publication_slot(
        &mut self,
        original: &Value,
    ) -> Result<CommandSlot, CmdError> {
        let original_names =
            crate::interp::native_name_consumers::OriginalNameConsumerScope::enter(self)?;
        let reached = (|| {
            let bytes = original_names.read(self, original)?;
            // Tcl 8.4, which the authored policy follows, has no coroutines, so
            // their names are the engine's.
            let policy = self
                .name_policy_protocol()
                .filter(|policy| policy.authority() == NamePolicyAuthority::Native)
                .or_else(|| self.actual_native_protocols().name_policy)
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "coroutine publication naming issuer",
                ))?;
            let current = self.current_ns_id();
            let path = self.namespace_path_for_token(current);
            let selected = policy
                .recipe()
                .coroutine_publication_projection(NativeNameContext::new(&path), &bytes)
                .map_err(|_| {
                    ValueError::CommandProtocolUnavailable("coroutine publication name purpose")
                })?;
            let Some(namespace) = self.native_command_projection_holder(current, &selected) else {
                let diagnostic = policy
                    .recipe()
                    .coroutine_unknown_namespace_error(&bytes)
                    .map_err(|_| {
                        ValueError::CommandProtocolUnavailable("coroutine namespace diagnostic")
                    })?;
                let mut error =
                    CmdError::with_error_code_bytes(diagnostic.message, diagnostic.error_code);
                if policy.authority() == NamePolicyAuthority::Native {
                    error = error.with_native_string_result(policy.string_protocol());
                }
                return Err(error);
            };
            Ok(CommandSlot {
                namespace,
                simple: selected.into_slot().simple,
            })
        })();
        original_names.finish(self)?;
        reached
    }
}
