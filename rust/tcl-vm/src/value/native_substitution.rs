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

//! Original Jim dictionary-substitution children and borrowed interpolation names.

use super::{IntRep, NativeJimObjectContext, Value, WeakNativeObject};
use std::rc::Rc;
use tcl_syntax::{native_jim_substitution::dictionary_substitution_extents, value::ValueError};

#[derive(Clone)]
pub(super) struct JimInterpolated {
    name: WeakNativeObject,
    index: Value,
}

impl Value {
    /// Install the actual four-token optimization: name is borrowed, index owned.
    pub(crate) fn install_native_jim_interpolated(
        &self,
        name: &Value,
        index: &Value,
        context: &Rc<NativeJimObjectContext>,
    ) -> Result<(), ValueError> {
        self.bind_native_jim_context(context)?;
        name.bind_native_jim_context(context)?;
        index.bind_native_jim_context(context)?;
        if self.resident_string_bytes().is_none() {
            return Err(ValueError::CommandProtocolUnavailable(
                "Jim interpolated resident string",
            ));
        }
        self.replace_primary(IntRep::JimInterpolated(JimInterpolated {
            name: name.downgrade_native_object(),
            index: index.clone().into_native_reference(),
        }));
        Ok(())
    }

    /// Check the same original operand at the reached free and adoption stages.
    pub(crate) fn ensure_native_jim_dictionary_substitution_checked<E: From<ValueError>>(
        &self,
        context: &Rc<NativeJimObjectContext>,
        check: &mut impl FnMut() -> Result<(), E>,
    ) -> Result<(), E> {
        self.ensure_native_jim_dictionary_substitution_using(context, &mut Some(check))
    }

    fn ensure_native_jim_dictionary_substitution_using<E: From<ValueError>>(
        &self,
        context: &Rc<NativeJimObjectContext>,
        check: &mut Option<&mut dyn FnMut() -> Result<(), E>>,
    ) -> Result<(), E> {
        if let Some(check) = check.as_deref_mut() {
            check()?;
        }
        self.bind_native_jim_context(context)?;
        let converted =
            {
                let primary = self.0.intrep.borrow();
                match &*primary {
                    IntRep::JimDictionarySubstitution { .. } => return Ok(()),
                    IntRep::JimInterpolated(original) => {
                        let name = original.name.upgrade().ok_or(
                            ValueError::CommandProtocolUnavailable(
                                "retired borrowed Jim interpolation name",
                            ),
                        )?;
                        Some((name, original.index.clone().into_native_reference()))
                    }
                    _ => None,
                }
            };
        let (name, index) = if let Some(children) = converted {
            children
        } else {
            let reached = self
                .native_string_bytes(tcl_syntax::native_string::NativeStringProtocol::Jim084)
                .map_err(|error| {
                    ValueError::NativeStringAccess(
                        tcl_syntax::raw_string::NativeStringAccessError::Unavailable(error),
                    )
                });
            if let Some(check) = check.as_deref_mut() {
                check()?;
            }
            let bytes = reached?;
            let extents = dictionary_substitution_extents(&bytes)?;
            let name = Value::new_native_string_bytes(&bytes[extents.name]);
            let index = Value::new_native_string_bytes(&bytes[extents.key]);
            name.bind_native_jim_context(context)?;
            index.bind_native_jim_context(context)?;
            (name, index)
        };
        // SetDictSubstFromAny creates these true incoming child references
        // before Jim_FreeIntRep; the same checked kernel retires then adopts.
        let incoming = IntRep::JimDictionarySubstitution {
            name: name.into_native_reference(),
            index: index.into_native_reference(),
        };
        self.replace_primary_using_with(|| Ok(incoming), check)
    }

    /// Borrow the actual owned tuple without preparing it or cloning children.
    /// The callback must not invoke guest code or replace this parent's primary.
    pub(crate) fn with_native_jim_dictionary_substitution<R>(
        &self,
        with: impl FnOnce(&Value, &Value) -> R,
    ) -> Option<R> {
        match &*self.0.intrep.borrow() {
            IntRep::JimDictionarySubstitution { name, index } => Some(with(name, index)),
            _ => None,
        }
    }
}
