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

//! Reusable same-original native Index getter, independent of option consumers.

use super::Vm;
use crate::Value;
use tcl_native_model::native_index_lookup::{NativeImmediateLiteralTable, NativeStaticIndexTable};
use tcl_syntax::value::ValueError;

struct NativeStaticLookup<'a, 'vm> {
    dialect: tcl_native_model::InvocationDialect,
    original: Option<&'a super::native_numeric_ops::OriginalNumericOps<'vm>>,
}

impl NativeStaticLookup<'_, '_> {
    fn current(&self, original: &Value) -> Result<(), ValueError> {
        self.original
            .map_or(Ok(()), |ops| ops.current_value_for_value(original))
    }

    fn finish<T>(&self, original: &Value, reached: Result<T, ValueError>) -> Result<T, ValueError> {
        if let Some(ops) = self.original {
            if let Err(error) = &reached {
                ops.retain_failure(&tcl_cmd_core::CmdError::from(error.clone()));
            }
            if let Err(first) = ops.current_value_for_value(original) {
                drop(reached);
                let _ = ops.current_value_for_value(original);
                return Err(first);
            }
        }
        reached
    }

    fn string(
        &self,
        original: &Value,
        protocol: tcl_syntax::native_string::NativeStringProtocol,
    ) -> Result<std::rc::Rc<[u8]>, ValueError> {
        self.current(original)?;
        let reached = match self.original {
            Some(ops) => ops.string_value(original, protocol),
            None => original
                .native_string_bytes(protocol)
                .map_err(tcl_syntax::raw_string::NativeStringAccessError::Unavailable)
                .map_err(Into::into),
        };
        self.finish(original, reached)
    }

    fn install_jim(
        &self,
        original: &Value,
        cache: tcl_core_types::NativeJimOptionCache,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Result<(), ValueError> {
        let reached = match self.original {
            Some(ops) => {
                original.install_native_jim_option_cache_checked(cache, dialect, &mut || {
                    ops.current_value_for_value(original)
                })
            }
            None => original.install_native_jim_option_cache(cache, dialect),
        };
        self.finish(original, reached)
    }

    fn adopt_index(
        &self,
        original: &Value,
        donor: &Value,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Result<(), ValueError> {
        let reached = match self.original {
            Some(ops) => original.adopt_native_object_representation_with_string_mutation_checked(
                donor,
                dialect,
                tcl_core_types::ResidentStringMutation::Preserve,
                &mut || {
                    ops.current_value_for_value(original)?;
                    ops.current_value_for_value(donor)
                },
            ),
            None => original.adopt_native_object_representation_with_string_mutation(
                donor,
                dialect,
                tcl_core_types::ResidentStringMutation::Preserve,
            ),
        };
        self.finish(original, reached)
    }

    fn option_lookup(
        &self,
        original: &Value,
        words: &'static [&'static str],
        exact: bool,
        noun: &'static str,
    ) -> Result<tcl_syntax::value::OriginalOptionLookup, ValueError> {
        use tcl_syntax::value::OriginalOptionLookup;
        self.current(original)?;
        let dialect = self.dialect;
        let table = NativeStaticIndexTable::supported_backend(words);
        if dialect.native_jim_enum_protocol().is_some() {
            return Ok(
                match self.native_jim_enum_from_original(
                    original,
                    &table,
                    tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(exact),
                    Some(noun.as_bytes()),
                )? {
                    Ok(index) => OriginalOptionLookup::Index(index),
                    Err(message) => OriginalOptionLookup::Failure {
                        message: message.unwrap_or_default(),
                        error_code: b"NONE".to_vec(),
                        string_result: None,
                    },
                },
            );
        }
        let protocol = dialect.native_index_lookup_protocol().ok_or(
            ValueError::CommandProtocolUnavailable("original static option lookup"),
        )?;
        Ok(
            match self.native_index_from_original(original, &table, exact, noun)? {
                Ok(index) => OriginalOptionLookup::Index(index),
                Err(message) => {
                    let bytes = self.string(
                        original,
                        dialect.native_string_protocol().ok_or(
                            ValueError::CommandProtocolUnavailable("original option string getter"),
                        )?,
                    )?;
                    OriginalOptionLookup::Failure {
                        message,
                        error_code: protocol.error_code(noun.as_bytes(), &bytes),
                        string_result: Some(tcl_syntax::native_string::NativeStringProtocol::C(
                            protocol.version(),
                        )),
                    }
                }
            },
        )
    }
}

impl Vm {
    fn with_original_static_lookup<T>(
        &mut self,
        original: &Value,
        operation: impl FnOnce(&NativeStaticLookup<'_, '_>) -> Result<T, tcl_cmd_core::CmdError>,
    ) -> Result<T, tcl_cmd_core::CmdError> {
        let scope = super::native_operation_currency::NativeOperationScope::enter(self)?;
        let ops = super::native_numeric_ops::OriginalNumericOps::in_original_scope(self, &scope)?;
        ops.current_for_value(original)?;
        let lookup = NativeStaticLookup {
            dialect: ops.dialect(),
            original: Some(&ops),
        };
        let reached = operation(&lookup);
        if let Err(error) = &reached {
            ops.retain_failure(error);
        }
        if let Err(first) = ops.current_for_value(original) {
            drop(reached);
            let _ = ops.current_for_value(original);
            return Err(first);
        }
        reached
    }

    pub(crate) fn original_static_option_lookup(
        &mut self,
        original: &Value,
        words: &'static [&'static str],
        exact: bool,
        noun: &'static str,
    ) -> Result<tcl_syntax::value::OriginalOptionLookup, ValueError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup
                .option_lookup(original, words, exact, noun)
                .map_err(Into::into)
        })
        .map_err(|error| original_static_value_error(&error))
    }

    pub(crate) fn native_interpreter_option_from_original_checked(
        &mut self,
        original: &Value,
        child: bool,
    ) -> Result<&'static str, tcl_cmd_core::CmdError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup.native_interpreter_option_from_original(original, child)
        })
    }

    pub(crate) fn native_jim_enum_from_original_checked(
        &mut self,
        original: &Value,
        table: &NativeStaticIndexTable,
        flags: tcl_native_model::native_jim_enum::NativeJimEnumFlags,
        noun: Option<&[u8]>,
    ) -> Result<Result<usize, Option<Vec<u8>>>, ValueError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup
                .native_jim_enum_from_original(original, table, flags, noun)
                .map_err(Into::into)
        })
        .map_err(|error| original_static_value_error(&error))
    }

    pub(crate) fn native_jim_compare_immediate_checked(
        &mut self,
        original: &Value,
        table: &impl NativeImmediateLiteralTable,
        index: usize,
    ) -> Result<bool, ValueError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup
                .native_jim_compare_immediate(original, table, index)
                .map_err(Into::into)
        })
        .map_err(|error| original_static_value_error(&error))
    }

    pub(crate) fn native_index_usage_bytes_checked(
        &mut self,
        original: &Value,
    ) -> Result<(std::rc::Rc<[u8]>, bool), ValueError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup
                .native_index_usage_bytes(original)
                .map_err(Into::into)
        })
        .map_err(|error| original_static_value_error(&error))
    }

    pub(crate) fn native_static_option_index_checked(
        &mut self,
        original: &Value,
        words: &'static [&'static str],
        exact: bool,
        noun: &'static str,
    ) -> Result<usize, tcl_cmd_core::CmdError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup.native_static_option_index(original, words, exact, noun)
        })
    }

    pub(crate) fn native_index_operand_checked(
        &mut self,
        original: &Value,
        table: &NativeStaticIndexTable,
        exact: bool,
        noun: &'static str,
    ) -> Result<usize, tcl_cmd_core::CmdError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup.native_index_operand(original, table, exact, noun)
        })
    }

    pub(crate) fn native_index_from_original_checked(
        &mut self,
        original: &Value,
        table: &NativeStaticIndexTable,
        exact: bool,
        noun: &'static str,
    ) -> Result<Result<usize, Vec<u8>>, ValueError> {
        self.with_original_static_lookup(original, |lookup| {
            lookup
                .native_index_from_original(original, table, exact, noun)
                .map_err(Into::into)
        })
        .map_err(|error| original_static_value_error(&error))
    }
}

// Compatibility errors carry no replacement cause. The full actual Host refusal
// was already retained while the original entry was held; its real consumer
// checks that cause before any Guest presentation.
fn original_static_value_error(error: &tcl_cmd_core::CmdError) -> ValueError {
    error.native_access_refusal().map_or_else(
        super::native_numeric_ops::OriginalNumericOps::value_unwind,
        Into::into,
    )
}

impl NativeStaticLookup<'_, '_> {
    /// Actual root/child `GetIndex` purpose, preserving the C9 silent first miss.
    fn native_interpreter_option_from_original(
        &self,
        original: &Value,
        child: bool,
    ) -> Result<&'static str, tcl_cmd_core::CmdError> {
        self.current(original)?;
        let recipe = self.dialect.native_interpreter_option_protocol().ok_or(
            ValueError::CommandProtocolUnavailable("native interp options"),
        )?;
        let words = if child { recipe.child() } else { recipe.root() };
        let table = NativeStaticIndexTable::supported_backend(words);
        if child || recipe.root_miss().is_none() {
            return self
                .native_index_operand(original, &table, false, "option")
                .map(|index| words[index]);
        }
        if let Ok(index) = self.native_index_from_original(original, &table, false, "option")? {
            return Ok(words[index]);
        }
        let miss =
            NativeStaticIndexTable::supported_backend(recipe.root_miss().expect("C9 miss table"));
        if let Err(error) = self.native_index_operand(original, &miss, false, "option") {
            Err(error)
        } else {
            // Native NRInterpCmd always returns ERROR after the second lookup.
            // A successful second lookup installed its cache but did not set result/code.
            let mut details = tcl_cmd_core::CmdError::new_bytes(Vec::new()).into_byte_details();
            details.error_code = tcl_cmd_core::CmdErrorCodeUpdate::Unchanged;
            Err(tcl_cmd_core::CmdError::from_byte_details(details))
        }
    }

    fn native_jim_enum_from_original(
        &self,
        original: &Value,
        table: &NativeStaticIndexTable,
        flags: tcl_native_model::native_jim_enum::NativeJimEnumFlags,
        noun: Option<&[u8]>,
    ) -> Result<Result<usize, Option<Vec<u8>>>, ValueError> {
        self.current(original)?;
        let dialect = self.dialect;
        let protocol = dialect
            .native_jim_enum_protocol()
            .ok_or(ValueError::CommandProtocolUnavailable("Jim Enum lookup"))?;
        if original.native_index_cache().is_some() {
            return Err(ValueError::CommandProtocolUnavailable(
                "foreign native Index origin",
            ));
        }
        if let Some(index) =
            protocol.cached_index(original.native_jim_option_cache().as_ref(), table, flags)
        {
            return Ok(Ok(index));
        }
        let bytes = self.string(
            original,
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )?;
        match protocol.lookup(&bytes, table, flags, noun) {
            Ok(cache) => {
                let index = match &cache {
                    tcl_core_types::NativeJimOptionCache::Enum { entry, .. } => entry.index(),
                    tcl_core_types::NativeJimOptionCache::ComparedString { .. } => {
                        unreachable!("Enum lookup")
                    }
                };
                self.install_jim(original, cache, dialect)?;
                Ok(Ok(index))
            }
            Err(message) => Ok(Err(message)),
        }
    }

    fn native_jim_compare_immediate(
        &self,
        original: &Value,
        table: &impl NativeImmediateLiteralTable,
        index: usize,
    ) -> Result<bool, ValueError> {
        self.current(original)?;
        let dialect = self.dialect;
        let protocol =
            dialect
                .native_jim_enum_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "Jim immediate comparison",
                ))?;
        if original.native_index_cache().is_some() {
            return Err(ValueError::CommandProtocolUnavailable(
                "foreign native Index origin",
            ));
        }
        if protocol.compared_hit(original.native_jim_option_cache().as_ref(), table, index) {
            return Ok(true);
        }
        let bytes = self.string(
            original,
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )?;
        if let Some(cache) = protocol.compare(&bytes, table, index) {
            self.install_jim(original, cache, dialect)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn native_index_usage_bytes(
        &self,
        original: &Value,
    ) -> Result<(std::rc::Rc<[u8]>, bool), ValueError> {
        self.current(original)?;
        let dialect = self.dialect;
        if let Some((cache, origin)) = original.native_index_cache() {
            if dialect
                .native_index_lookup_protocol()
                .map(tcl_native_model::native_index_lookup::NativeIndexLookupProtocol::version)
                != Some(origin)
            {
                return Err(ValueError::CommandProtocolUnavailable(
                    "native Index usage origin",
                ));
            }
            let bytes = cache.word().map_err(|_| {
                ValueError::CommandProtocolUnavailable("native Index canonical word")
            })?;
            return Ok((bytes, true));
        }
        Ok((
            self.string(
                original,
                dialect
                    .native_string_protocol()
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "usage string getter",
                    ))?,
            )?,
            false,
        ))
    }

    fn native_static_option_index(
        &self,
        original: &Value,
        words: &'static [&'static str],
        exact: bool,
        noun: &'static str,
    ) -> Result<usize, tcl_cmd_core::CmdError> {
        self.current(original)?;
        let dialect = self.dialect;
        if dialect.native_jim_enum_protocol().is_some() {
            return self
                .native_jim_enum_from_original(
                    original,
                    &NativeStaticIndexTable::supported_backend(words),
                    tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(exact),
                    Some(noun.as_bytes()),
                )?
                .map_err(|message| {
                    tcl_cmd_core::CmdError::with_error_code_bytes(
                        message.unwrap_or_default(),
                        b"NONE",
                    )
                });
        }
        self.native_index_operand(
            original,
            &NativeStaticIndexTable::supported_backend(words),
            exact,
            noun,
        )
    }

    fn native_index_operand(
        &self,
        original: &Value,
        table: &NativeStaticIndexTable,
        exact: bool,
        noun: &'static str,
    ) -> Result<usize, tcl_cmd_core::CmdError> {
        self.current(original)?;
        match self.native_index_from_original(original, table, exact, noun)? {
            Ok(index) => Ok(index),
            Err(message) => {
                let dialect = self.dialect;
                let bytes = self.string(
                    original,
                    dialect.native_string_protocol().ok_or(
                        ValueError::CommandProtocolUnavailable("native Index string getter"),
                    )?,
                )?;
                let protocol = self
                    .dialect
                    .native_index_lookup_protocol()
                    .expect("selected native Index protocol");
                Err(tcl_cmd_core::CmdError::with_error_code_bytes(
                    message,
                    protocol.error_code(noun.as_bytes(), &bytes),
                )
                .with_native_string_result(
                    tcl_syntax::native_string::NativeStringProtocol::C(protocol.version()),
                ))
            }
        }
    }

    fn native_index_from_original(
        &self,
        original: &Value,
        table: &NativeStaticIndexTable,
        exact: bool,
        noun: &'static str,
    ) -> Result<Result<usize, Vec<u8>>, ValueError> {
        self.current(original)?;
        self.native_index_from_original_with_flags(
            original,
            table,
            tcl_core_types::NativeIndexLookupFlags {
                exact,
                ..Default::default()
            },
            noun,
        )
        .map(|outcome| outcome.map(|index| index.expect("Index lookup without NULL_OK")))
    }

    fn native_index_from_original_with_flags(
        &self,
        original: &Value,
        table: &NativeStaticIndexTable,
        flags: tcl_core_types::NativeIndexLookupFlags,
        noun: &'static str,
    ) -> Result<Result<Option<usize>, Vec<u8>>, ValueError> {
        self.current(original)?;
        let dialect = self.dialect;
        let protocol = dialect.native_index_lookup_protocol().ok_or(
            ValueError::CommandProtocolUnavailable("native original Index lookup"),
        )?;
        if original.native_jim_option_cache().is_some() {
            return Err(ValueError::CommandProtocolUnavailable(
                "foreign Jim option origin",
            ));
        }
        if let Some(index) =
            protocol.cached_index_with_flags(original.native_index_cache(), table, flags)?
        {
            return Ok(Ok(Some(index)));
        }
        let bytes = self.string(
            original,
            dialect
                .native_string_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "native Index string getter",
                ))?,
        )?;
        let (index, cache) = match protocol.lookup_with_flags(Some(&bytes), table, flags, noun)? {
            Ok(outcome) => outcome,
            Err(message) => return Ok(Err(message)),
        };
        if let Some(cache) = cache {
            let donor = Value::from_native_index_cache(
                cache,
                protocol.version(),
                dialect,
                original
                    .resident_string_bytes()
                    .zip(original.resident_string_storage_identity()),
            )?;
            self.adopt_index(original, &donor, dialect)?;
        }
        Ok(Ok(index))
    }
}

#[cfg(test)]
impl Vm {}
