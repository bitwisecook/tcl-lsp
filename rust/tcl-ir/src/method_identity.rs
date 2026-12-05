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

//! Retained method body identities, independent of receiver and display names.

use crate::{Facts, MethodDef, MethodKind, ProcedureId};

/// Structured authoring metadata for conservative redefinition groups.
/// This coordinate grants no object allocation, method token or dispatch.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MethodCoordinate {
    /// Retained class presentation label; never parsed back into an allocation.
    pub class_label: String,
    /// Original member presentation label, including literal separators.
    pub member_label: String,
    /// Constructor, destructor and callable-member purposes remain distinct.
    pub kind: MethodKind,
}

impl<F: Facts> MethodDef<F> {
    /// Structured metadata; concatenated labels never identify a method body.
    #[must_use]
    pub fn coordinate(&self) -> MethodCoordinate {
        MethodCoordinate {
            class_label: self.class_name.clone(),
            member_label: self.method_name.clone(),
            kind: self.kind,
        }
    }
    /// Presentation only; this label may collide with another declaration.
    #[must_use]
    pub fn reporting_label(&self) -> String {
        tcl_syntax::naming::rooted_member_key(&self.class_name, &self.method_name)
    }
}

/// Every method body retained under its issuing Module's body ID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MethodInventory<F: Facts>(std::collections::BTreeMap<ProcedureId, MethodDef<F>>);

impl<F: Facts> MethodInventory<F> {
    pub fn insert(&mut self, id: ProcedureId, method: MethodDef<F>) -> Option<MethodDef<F>> {
        self.0.insert(id, method)
    }
    /// Read the exact retained body; a name cannot select this ID.
    #[must_use]
    pub fn get(&self, id: &ProcedureId) -> Option<&MethodDef<F>> {
        self.0.get(id)
    }
    /// Mutate one retained body without changing its identity.
    pub fn get_mut(&mut self, id: &ProcedureId) -> Option<&mut MethodDef<F>> {
        self.0.get_mut(id)
    }
    /// Test exact method-body membership, including its issuer.
    #[must_use]
    pub fn contains_key(&self, id: &ProcedureId) -> bool {
        self.0.contains_key(id)
    }
    /// Retained definition count, including redefinitions and colliding displays.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether no method bodies are retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Traverse every method with its issued ID.
    pub fn iter(&self) -> impl Iterator<Item = (&ProcedureId, &MethodDef<F>)> {
        self.0.iter()
    }
    /// Traverse every exact body for mutation.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&ProcedureId, &mut MethodDef<F>)> {
        self.0.iter_mut()
    }
    /// Traverse exact IDs in allocation order.
    pub fn keys(&self) -> impl Iterator<Item = &ProcedureId> {
        self.0.keys()
    }
    /// Traverse every retained body.
    pub fn values(&self) -> impl Iterator<Item = &MethodDef<F>> {
        self.0.values()
    }
    /// Mutate every retained body without reissuing IDs.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut MethodDef<F>> {
        self.0.values_mut()
    }
    /// Reporting entries retain every colliding display and body.
    pub fn display_entries(&self) -> impl Iterator<Item = (String, &MethodDef<F>)> {
        self.0
            .values()
            .map(|method| (method.reporting_label(), method))
    }
}
impl<'a, F: Facts> IntoIterator for &'a MethodInventory<F> {
    type Item = (&'a ProcedureId, &'a MethodDef<F>);
    type IntoIter = std::collections::btree_map::Iter<'a, ProcedureId, MethodDef<F>>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
