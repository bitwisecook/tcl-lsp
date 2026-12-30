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

//! List and dictionary materialization purposes, independent of source grammar.

use super::InterpState;
use tcl_native_model::native_string_materialization::{
    LogicalStringProvider, NativeStringMaterialization,
};
use tcl_syntax::native_string::NativeStringProtocol;

/// A selected recipe together with the independent purpose that supplied it.
/// Authored simulation establishes no native entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObjectMaterialization {
    /// Actual native activation or independently retained engine.
    Native(NativeStringMaterialization),
    /// Explicitly installed F5 object-string simulation.
    AuthoredLogical(NativeStringMaterialization),
}

impl ObjectMaterialization {
    const fn recipe(self) -> NativeStringMaterialization {
        match self {
            Self::Native(recipe) | Self::AuthoredLogical(recipe) => recipe,
        }
    }

    pub(crate) const fn protocol(self) -> NativeStringProtocol {
        self.recipe().protocol()
    }

    pub(crate) fn byte_array_string_recipe(
        self,
    ) -> Option<tcl_native_model::native_string_materialization::ByteArrayStringRecipe> {
        self.recipe().byte_array_string_recipe()
    }

    pub(crate) const fn length_protocol(
        self,
    ) -> tcl_native_model::native_stock_list::NativeObjectLengthProtocol {
        tcl_native_model::native_stock_list::NativeObjectLengthProtocol::from_materialization(
            self.recipe(),
        )
    }
}

impl InterpState {
    /// Select the actual object carrier or the separately installed logical
    /// materialization provider. An unavailable selected logical purpose is
    /// terminal; the physical engine cannot fill that missing premise.
    ///
    /// Distribution bootstrap keeps its existing standalone object operations
    /// under an explicitly tagged compatibility purpose. Its descriptive source
    /// recipe authenticates neither an actual engine nor a command activation.
    /// The installed F5 object-string simulation, independent of any active
    /// native host activation. Authored logical providers interpret their
    /// operands under this one recipe whichever realm calls them.
    fn authored_logical_object_materialization(&self) -> Option<ObjectMaterialization> {
        let provider = self.logical_providers.names?;
        let dialect =
            tcl_native_model::InvocationDialect::of_profile(self.logical_execution_profile());
        dialect.authored_logical_name_simulation(provider)?;
        let provider = LogicalStringProvider::Tcl84CoreSimulation;
        dialect
            .native_string_materialization(Some(provider))
            .filter(|recipe| recipe.logical_provider() == Some(provider))
            .map(ObjectMaterialization::AuthoredLogical)
    }

    /// The list and dictionary recipe every object producer and consumer
    /// takes: one selector, whichever realm calls it.
    pub(crate) fn object_protocol(&self) -> Option<NativeStringProtocol> {
        self.object_materialization()
            .map(ObjectMaterialization::protocol)
    }

    pub(crate) fn object_materialization(&self) -> Option<ObjectMaterialization> {
        // A reached, independently selected native host activation supplies its
        // own purpose. This is not fallback from a refused logical source call.
        if let Some(profile) = self.active_native_profile {
            return tcl_native_model::InvocationDialect::of_profile(profile)
                .native_string_materialization(None)
                .map(ObjectMaterialization::Native);
        }
        // An installed authored simulation has to serve the current source
        // dialect, but the engine stores every value of the session: the
        // simulation's own recipe applies only where no engine is selected.
        let authored = self.authored_logical_object_materialization();
        if self.logical_providers.names.is_some() && authored.is_none() {
            return None;
        }
        let Some(engine) = self.actual_engine_profile else {
            return authored;
        };
        tcl_native_model::InvocationDialect::of_profile(engine)
            .native_string_materialization(None)
            .map(ObjectMaterialization::Native)
    }
}

impl crate::Vm {
    /// The recipe that materialises `value` as a string: a list or dictionary
    /// is an object of the selected purpose, anything else the physical
    /// engine's.
    pub(crate) fn materialization_protocol(
        &self,
        value: &crate::Value,
    ) -> Option<NativeStringProtocol> {
        if value.is_native_compound() {
            self.object_protocol()
        } else {
            self.actual_native_string_protocol()
        }
    }

    /// The dialect of the engine that stores this session's values and works on
    /// them, or the invoked one where no engine is selected.
    pub(crate) fn storage_dialect(&self) -> tcl_native_model::InvocationDialect {
        let engine = self.actual_native_invocation_dialect();
        if engine.native_string_protocol().is_some() {
            engine
        } else {
            self.native_invocation_dialect()
        }
    }

    /// The recipe that stores and counts a value's characters. A value belongs
    /// to the engine that runs the script, so authored source rules decide only
    /// where no engine is selected.
    pub(crate) fn character_storage(
        &self,
    ) -> Option<(
        NativeStringProtocol,
        tcl_native_model::native_string_length::NativeStringLengthRepresentation,
    )> {
        let dialect = self.storage_dialect();
        let provider = Some(LogicalStringProvider::Tcl84CoreSimulation);
        Some((
            dialect.native_string_materialization(provider)?.protocol(),
            dialect.string_length_representation_with_provider(provider)?,
        ))
    }

    /// `value` as a list under the selected object recipe.
    pub(crate) fn object_list(
        &self,
        value: &crate::Value,
    ) -> Result<crate::NativeListItems, crate::TclError> {
        let protocol = self.object_protocol().ok_or(
            tcl_syntax::value::ValueError::CommandProtocolUnavailable("selected List recipe"),
        )?;
        self.native_object_list_elements_in(value, protocol)
            .map_err(Into::into)
    }
}
