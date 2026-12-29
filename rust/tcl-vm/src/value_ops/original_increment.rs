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

//! Increment adapters retain the original numeric owner through existing COW and stores.

use super::{Value, Vm, VmIncrementObjects};
use crate::interp::native_numeric_ops::OriginalNumericOps;
use tcl_cmd_core::{CmdError, native_increment::NativeIncrementObjects};
use tcl_syntax::{
    number::Number,
    scalar_getter::{
        NativeLegacyIncrementRecipe, NativeNumberGetterKind, NativeScalarCache,
        NativeScalarGetterFailure, NativeScalarGetterKind, NativeScalarGetterValue,
    },
    value::ValueError,
};

pub(crate) struct VmOriginalIncrementObjects<'a> {
    selected: VmIncrementObjects,
    numeric: OriginalNumericOps<'a>,
}
impl<'a> VmOriginalIncrementObjects<'a> {
    pub(crate) fn entered(vm: &'a mut Vm) -> Result<Self, CmdError> {
        let dialect = vm.native_invocation_dialect();
        let selected = VmIncrementObjects::selected(dialect)?;
        let numeric = OriginalNumericOps::entered(vm)?;
        if dialect.native_scalar_getter_protocol()
            != numeric.dialect().native_scalar_getter_protocol()
            || dialect.native_string_protocol() != numeric.dialect().native_string_protocol()
        {
            return Err(ValueError::ScalarNumericInputUnavailable.into());
        }
        Ok(Self { selected, numeric })
    }
    pub(crate) fn complete<T>(&self, reached: Result<T, CmdError>) -> Result<T, CmdError> {
        if let Err(first) = self.numeric.current() {
            drop(reached);
            let _ = self.numeric.current();
            return Err(first);
        }
        reached
    }
}
impl NativeIncrementObjects for VmOriginalIncrementObjects<'_> {
    type Value = Value;
    type Prepared = Value;
    fn prepare(&self, original: Option<&Value>) -> Result<Value, CmdError> {
        self.numeric.current()?;
        if let Some(original) = original {
            self.numeric.current_for_value(original)?;
        }
        let reached = self.selected.prepare(original);
        self.numeric.current()?;
        let prepared = reached?;
        self.numeric.current_for_value(&prepared)?;
        Ok(prepared)
    }
    fn current<'a>(&self, prepared: &'a Value) -> &'a Value {
        prepared
    }
    fn probe(
        &self,
        value: &Value,
        kind: NativeNumberGetterKind,
    ) -> Result<Result<Number, NativeScalarGetterFailure>, CmdError> {
        self.numeric.number(value, kind)
    }
    fn integer_failure(
        &self,
        value: &Value,
        kind: NativeNumberGetterKind,
    ) -> Result<CmdError, CmdError> {
        let getter = if kind == NativeNumberGetterKind::Bignum {
            NativeScalarGetterKind::Wide
        } else {
            NativeScalarGetterKind::Int
        };
        match self.numeric.getter(value, getter) {
            Err(error) if error.native_execution_refusal().is_some() => Err(error),
            Err(error) => Ok(error),
            Ok(_) => Err(ValueError::CommandProtocolUnavailable(
                "native increment integer failure stage",
            )
            .into()),
        }
    }
    fn add(&self, current: Number, amount: Number) -> Result<Number, CmdError> {
        self.numeric.current()?;
        let reached = self.selected.add(current, amount);
        self.numeric.current()?;
        reached
    }
    fn store(&self, prepared: &mut Value, sum: Number) -> Result<(), CmdError> {
        prepared.store_native_increment_number_checked(sum, self.numeric.dialect(), &mut || {
            self.numeric.current_for_value(prepared)
        })
    }
    fn finish(&self, prepared: Value) -> Value {
        prepared
    }
}

pub(crate) struct VmLegacyIncrementObjects<'a> {
    numeric: OriginalNumericOps<'a>,
    recipe: NativeLegacyIncrementRecipe,
}
impl<'a> VmLegacyIncrementObjects<'a> {
    pub(crate) fn entered(vm: &'a mut Vm) -> Result<Self, CmdError> {
        let dialect = vm.native_invocation_dialect();
        let selected = dialect
            .native_legacy_increment_protocol()
            .ok_or(ValueError::ScalarNumericInputUnavailable)?;
        let numeric = OriginalNumericOps::entered(vm)?;
        if Some(selected) != numeric.dialect().native_legacy_increment_protocol()
            || dialect.native_scalar_getter_protocol()
                != numeric.dialect().native_scalar_getter_protocol()
            || dialect.native_string_protocol() != numeric.dialect().native_string_protocol()
        {
            return Err(ValueError::ScalarNumericInputUnavailable.into());
        }
        Ok(Self {
            numeric,
            recipe: selected.recipe(),
        })
    }
    pub(crate) fn complete<T>(&self, reached: Result<T, CmdError>) -> Result<T, CmdError> {
        if let Err(first) = self.numeric.current() {
            drop(reached);
            let _ = self.numeric.current();
            return Err(first);
        }
        reached
    }
}
impl tcl_cmd_core::native_increment::LegacyIncrementObjects for VmLegacyIncrementObjects<'_> {
    type Value = Value;
    type Prepared = Value;
    fn recipe(&self) -> NativeLegacyIncrementRecipe {
        self.recipe
    }
    fn cache(&self, value: &Value) -> Result<Option<NativeScalarCache>, CmdError> {
        self.numeric.current_for_value(value)?;
        // Only 8.4's `wideInt` is apart from the C `long` its commands return.
        Ok(match value.native_scalar_cache() {
            Some(NativeScalarCache::Number(Number::Int(integer)))
                if self.numeric.dialect().tcl_version == Some(tcl_dialect::TclVersion::V8_4)
                    && value.native_scalar_descriptor_origin().is_none() =>
            {
                Some(NativeScalarCache::Tcl84Long(integer))
            }
            cache => cache,
        })
    }
    fn wide(&self, value: &Value) -> Result<i64, CmdError> {
        match self.numeric.getter(value, NativeScalarGetterKind::Wide)? {
            NativeScalarGetterValue::Wide(value) => Ok(value),
            _ => Err(ValueError::ScalarNumericInputUnavailable.into()),
        }
    }
    fn prepare(&self, original: Option<&Value>) -> Result<Value, CmdError> {
        self.numeric.current()?;
        let string = self
            .numeric
            .dialect()
            .native_string_protocol()
            .ok_or(ValueError::ScalarNumericInputUnavailable)?;
        if let Some(original) = original {
            self.numeric.current_for_value(original)?;
        }
        let prepared = match original {
            Some(value) if value.native_object_is_shared() => {
                value.duplicate_native_object_in(string)
            }
            Some(value) => value.clone(),
            None => Value::int(0),
        };
        self.numeric.current_for_value(&prepared)?;
        Ok(prepared)
    }
    fn current<'a>(&self, prepared: &'a Value) -> &'a Value {
        prepared
    }
    fn store(&self, prepared: &mut Value, cache: NativeScalarCache) -> Result<(), CmdError> {
        prepared.store_native_legacy_increment_cache_checked(
            cache,
            self.numeric.dialect(),
            &mut || self.numeric.current_for_value(prepared),
        )
    }
    fn finish(&self, prepared: Value) -> Value {
        prepared
    }
}
