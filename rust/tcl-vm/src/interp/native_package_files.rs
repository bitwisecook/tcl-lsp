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

//! Actual package-record objects and source-inventory scopes.

use super::Vm;
use crate::Value;
use tcl_core_types::NameBytes;
use tcl_syntax::value::ValueError;

impl Vm {
    pub(crate) fn record_package_entry(&mut self, name: &[u8]) {
        if self.package_table_is_authored() {
            let state = self
                .authored_packages
                .as_mut()
                .expect("selected authored table");
            if !state.order.iter().any(|key| key.as_bytes() == name) {
                state.order.push(NameBytes::from(name));
            }
            return;
        }
        let recipe = self.selected_package_protocol().and_then(|protocol| {
            tcl_runtime_api::native_hash_abi::supported_backend_hash_abi(Some(0))
                .and_then(|abi| protocol.hash_recipe(abi))
        });
        self.selected_package_state_mut()
            .package_entry_order
            .select_recipe(recipe);
        self.selected_package_state_mut()
            .package_entry_order
            .insert(name);
    }

    pub(crate) fn package_file_inventory_active(&self) -> bool {
        self.selected_package_state().package_file_inventory_active
    }

    pub(crate) fn package_file_object(&self, name: &[u8]) -> Value {
        self.selected_package_state()
            .package_files
            .get(name)
            .cloned()
            .unwrap_or_else(Value::empty)
    }

    pub(crate) fn begin_package_initialization(&mut self) -> bool {
        let Some(name) = self.selected_package_protocol().and_then(
            tcl_native_model::native_package::NativePackageProtocol::initialization_package,
        ) else {
            return false;
        };
        self.selected_package_state_mut()
            .package_file_inventory_active = true;
        self.selected_package_state_mut()
            .package_file_scopes
            .push(NameBytes::from(name));
        true
    }

    pub(crate) fn end_package_initialization(&mut self, entered: bool) {
        if entered {
            self.selected_package_state_mut().package_file_scopes.pop();
        }
    }

    pub(crate) fn take_package_file_scope(&mut self) -> Vec<NameBytes> {
        std::mem::take(&mut self.selected_package_state_mut().package_file_scopes)
    }

    pub(crate) fn restore_package_file_scope(&mut self, scope: Vec<NameBytes>) {
        self.selected_package_state_mut().package_file_scopes = scope;
    }

    pub(crate) fn enter_package_source_path(&mut self, path: &[u8]) {
        self.selected_package_state_mut()
            .package_source_paths
            .push(tcl_core_types::c_string_extent(path).to_vec());
    }

    pub(crate) fn package_source_paths(&self) -> Vec<Vec<u8>> {
        self.selected_package_state().package_source_paths.clone()
    }

    pub(crate) fn restore_package_source_paths(&mut self, paths: Vec<Vec<u8>>) {
        self.selected_package_state_mut().package_source_paths = paths;
    }

    pub(crate) fn record_package_loader_origin(
        &mut self,
        name: &NameBytes,
        version: &NameBytes,
    ) -> Result<(), ValueError> {
        let origin = self
            .selected_package_state()
            .package_loader_origins
            .get(&(name.clone(), version.clone()))
            .cloned();
        if let Some(origin) = origin {
            self.record_package_source_file(&origin)?;
        }
        Ok(())
    }

    pub(crate) fn record_package_source_file(&mut self, filename: &[u8]) -> Result<(), ValueError> {
        if !self
            .selected_package_protocol()
            .is_some_and(tcl_native_model::native_package::NativePackageProtocol::tracks_files)
        {
            return Ok(());
        }
        let Some(name) = self
            .selected_package_state()
            .package_file_scopes
            .last()
            .cloned()
        else {
            return Ok(());
        };
        let strings = self
            .native_invocation_dialect()
            .native_string_protocol()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "package file string producer",
            ))?;
        let header = self
            .selected_package_state_mut()
            .package_files
            .entry(name)
            .or_insert_with(|| Value::native_list_constructor(Vec::new(), strings));
        // Native Tcl appends directly to its assocdata-owned original header.
        // A guest-retained result makes that operation fatal, rather than COW.
        if header.native_object_is_shared() {
            return Err(ValueError::NativeFatalCondition(
                tcl_syntax::raw_string::NativeFatalCondition::SharedPackageFileListMutation,
            ));
        }
        let file = Value::from_native_string_bytes(tcl_core_types::c_string_extent(filename));
        *header = Value::native_list_append_elements(Some(header), &[file], strings)?;
        Ok(())
    }

    pub(crate) fn settle_package_source_completion(
        &mut self,
        mut completion: tcl_core_types::Completion<Value>,
    ) -> tcl_core_types::Completion<Value> {
        use tcl_registry::completion::CompletionCode;
        use tcl_registry::completion_route::{
            InvocationCompletionRoute as Route, ReturnCompletionRoute,
        };
        if completion.code != tcl_core_types::Code::Return {
            return completion;
        }
        let jim = self.native_invocation_dialect().native_string_protocol()
            == Some(tcl_syntax::native_string::NativeStringProtocol::Jim084);
        let (code, level) = if jim {
            (
                self.jim_errors.pending_return.code,
                self.jim_errors.pending_return.level,
            )
        } else {
            (
                self.native_errors.native_c_return_state.code,
                self.native_errors.native_c_return_state.level,
            )
        };
        let route = Route::Return(ReturnCompletionRoute {
            eventual_code: CompletionCode::from_int(code),
            remaining_level: u64::try_from(level.max(0)).expect("nonnegative pending return level"),
        });
        let route =
            tcl_registry::source_file::completion_route(self.native_invocation_dialect(), route);
        match route {
            Route::Return(pending) => {
                let level = i64::try_from(pending.remaining_level)
                    .expect("source route preserves initial signed level");
                if jim {
                    self.jim_errors.pending_return.level = level;
                } else {
                    self.settle_native_c_return_level(level);
                }
                completion.options =
                    match crate::command::with_return_level(self, &completion.options, level) {
                        Ok(options) => options,
                        Err(error) => {
                            return crate::command::completion_from_tcl_error(self, error);
                        }
                    };
            }
            Route::Tcl(code) => {
                completion.code = tcl_core_types::Code::from_int(
                    tcl_syntax::number::native_int32_low_bits(code.as_int()),
                );
                if jim {
                    self.jim_errors.pending_return.code = 0;
                    self.jim_errors.pending_return.level = 0;
                } else {
                    self.settle_native_c_return_level(0);
                    if completion.code == tcl_core_types::Code::Error {
                        if let Err(error) = self.settle_return_error(&completion) {
                            return crate::command::completion_from_tcl_error(self, error);
                        }
                        // The call that receives the settled error logs its own frame.
                        self.clear_error_logged();
                    }
                }
            }
            _ => {
                return self
                    .refuse_host_command("source completion protocol is unavailable".into());
            }
        }
        // The options a `return` merged count its levels down as the result does.
        if let tcl_core_types::CompletionOptionOrigin::MergedReturnOptions { code, level } =
            &mut completion.option_origin
        {
            match route {
                Route::Return(pending) => {
                    *code =
                        tcl_syntax::number::native_int32_low_bits(pending.eventual_code.as_int());
                    *level = i64::try_from(pending.remaining_level)
                        .expect("source route preserves initial signed level");
                }
                _ => *level = 0,
            }
        }
        completion
    }
}
