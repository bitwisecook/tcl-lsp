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

//! Same-original `ParseSubCmd` primary with its authentic static table owner.

use super::{IntRep, Value};
use tcl_core_types::NativeJimSubcommandCache;
use tcl_syntax::value::ValueError;

impl Value {
    pub(crate) fn native_jim_subcommand_cache(&self) -> Option<NativeJimSubcommandCache> {
        match &*self.0.intrep.borrow() {
            IntRep::JimSubcommand(cache) => Some(cache.clone()),
            _ => None,
        }
    }

    pub(crate) fn install_native_jim_subcommand_cache_checked<E: From<ValueError>>(
        &self,
        cache: NativeJimSubcommandCache,
        dialect: tcl_native_model::InvocationDialect,
        check: &mut dyn FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        check()?;
        self.check_native_header()?;
        let table = dialect.native_jim_namespace_subcommand_table().ok_or(
            ValueError::CommandProtocolUnavailable("Jim subcommand table issuer"),
        )?;
        if table.cached_entry(&cache).is_none() || self.resident_string_bytes().is_none() {
            return Err(ValueError::CommandProtocolUnavailable(
                "Jim subcommand original table or resident spelling",
            )
            .into());
        }
        self.replace_primary_using_with(
            || {
                if table.cached_entry(&cache).is_none() || self.resident_string_bytes().is_none() {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "Jim subcommand original table or resident spelling",
                    )
                    .into());
                }
                Ok(IntRep::JimSubcommand(cache))
            },
            &mut Some(check),
        )
    }
}
