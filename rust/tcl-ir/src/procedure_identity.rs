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

//! Module-owned body identities, separate from command names and Native tokens.

use crate::Facts;
use crate::Procedure;
pub use tcl_core_types::{ProcedureId, ProcedureIdIssuer};

/// Execution-frame purpose of a retained source body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ProcedureBodyKind {
    #[default]
    /// Named procedure declaration.
    Named,
    /// Registry-selected deferred event handler.
    Event,
    /// Anonymous application body in its own frame.
    Lambda,
    /// Script executed in a selected namespace.
    NamespaceScript,
    /// Procedure body supplied by an installed implementation.
    Installed,
    /// Original declaration retained for source analysis.
    OriginalDeclaration,
}

/// Retain every body. Display-name ambiguity cannot choose an implementation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcedureInventory<F: Facts>(std::collections::BTreeMap<ProcedureId, Procedure<F>>);

impl<F: Facts> ProcedureInventory<F> {
    pub fn insert(&mut self, id: ProcedureId, procedure: Procedure<F>) -> Option<Procedure<F>> {
        self.0.insert(id, procedure)
    }
    /// Read one exact body; display labels do not select it.
    #[must_use]
    pub fn get(&self, id: &ProcedureId) -> Option<&Procedure<F>> {
        self.0.get(id)
    }
    /// Mutate one exact body without changing its identity.
    pub fn get_mut(&mut self, id: &ProcedureId) -> Option<&mut Procedure<F>> {
        self.0.get_mut(id)
    }
    /// Test exact body membership, including module ownership.
    #[must_use]
    pub fn contains_key(&self, id: &ProcedureId) -> bool {
        self.0.contains_key(id)
    }
    /// Count retained bodies, including repeated displays.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether the inventory retains no bodies.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Remove all bodies without resetting the Module issuer.
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// Traverse every body, preserving repeated displays.
    pub fn values(&self) -> impl Iterator<Item = &Procedure<F>> {
        self.0.values()
    }
    /// Mutate every body while retaining its issued identity.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Procedure<F>> {
        self.0.values_mut()
    }
    /// Traverse bodies with their Module-issued IDs.
    pub fn iter(&self) -> impl Iterator<Item = (&ProcedureId, &Procedure<F>)> {
        self.0.iter()
    }
    /// Mutate bodies with their unchanged Module-issued IDs.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&ProcedureId, &mut Procedure<F>)> {
        self.0.iter_mut()
    }
    /// Traverse retained IDs in issuance order.
    pub fn keys(&self) -> impl Iterator<Item = &ProcedureId> {
        self.0.keys()
    }
    /// Remove this exact body, preserving other equal displays.
    pub fn remove(&mut self, id: &ProcedureId) -> Option<Procedure<F>> {
        self.0.remove(id)
    }
    /// Filter exact bodies without reissuing their IDs.
    pub fn retain(&mut self, mut retain: impl FnMut(&ProcedureId, &mut Procedure<F>) -> bool) {
        self.0.retain(|id, procedure| retain(id, procedure));
    }
    /// Presentation rows retain duplicates and supply no declaration selection.
    pub fn display_entries(&self) -> impl Iterator<Item = (&String, &Procedure<F>)> {
        self.0
            .values()
            .map(|procedure| (&procedure.qualified_name, procedure))
    }
    /// Reporting labels appearing exactly once; this projection selects no body.
    pub fn unique_displays(&self) -> impl Iterator<Item = &String> {
        self.0
            .values()
            .filter(|procedure| {
                self.0
                    .values()
                    .filter(|candidate| candidate.qualified_name == procedure.qualified_name)
                    .take(2)
                    .count()
                    == 1
            })
            .map(|procedure| &procedure.qualified_name)
    }
    /// Test display presence without selecting an implementation.
    #[must_use]
    pub fn has_display(&self, display: &str) -> bool {
        self.0
            .values()
            .any(|procedure| procedure.qualified_name == display)
    }
    /// Select one uniquely named authored test fixture.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    #[must_use]
    pub fn unique_display(&self, display: &str) -> Option<(&ProcedureId, &Procedure<F>)> {
        let mut matching = self
            .0
            .iter()
            .filter(|(_, procedure)| procedure.qualified_name == display);
        let selected = matching.next()?;
        matching.next().is_none().then_some(selected)
    }
    /// Match all bodies from this original allocating instruction.
    pub fn at_declaration<'a>(
        &'a self,
        site: &tcl_names::command::CommandAllocationSite,
    ) -> impl Iterator<Item = (&'a ProcedureId, &'a Procedure<F>)> + use<'a, F> {
        let site = site.clone();
        self.0
            .iter()
            .filter(move |(_, procedure)| procedure.declaration_site.as_ref() == Some(&site))
    }
}

impl<'a, F: Facts> IntoIterator for &'a ProcedureInventory<F> {
    type Item = (&'a ProcedureId, &'a Procedure<F>);
    type IntoIter = std::collections::btree_map::Iter<'a, ProcedureId, Procedure<F>>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<'a, F: Facts> IntoIterator for &'a mut ProcedureInventory<F> {
    type Item = (&'a ProcedureId, &'a mut Procedure<F>);
    type IntoIter = std::collections::btree_map::IterMut<'a, ProcedureId, Procedure<F>>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

/// Installed lowerings carried by the readonly authored body unit of the same
/// evaluated `proc`. C Tcl creates one command per evaluated `proc`, so the
/// carrying unit is that command's one analysis unit; each carried lowering
/// keeps its own Module-issued ID, which remains its Source SSA identity.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CarriedInstalledLowerings<F: Facts>(
    std::collections::BTreeMap<ProcedureId, CarriedLowering<F>>,
);

#[derive(Debug, Clone, PartialEq)]
struct CarriedLowering<F: Facts> {
    unit: ProcedureId,
    procedure: Procedure<F>,
}

impl<F: Facts> CarriedInstalledLowerings<F> {
    pub fn insert(&mut self, id: ProcedureId, unit: ProcedureId, procedure: Procedure<F>) {
        self.0.insert(id, CarriedLowering { unit, procedure });
    }
    /// Read one carried lowering under its own issued ID.
    #[must_use]
    pub fn get(&self, id: &ProcedureId) -> Option<&Procedure<F>> {
        self.0.get(id).map(|carried| &carried.procedure)
    }
    /// Mutate one carried lowering without changing its identity or unit.
    pub fn get_mut(&mut self, id: &ProcedureId) -> Option<&mut Procedure<F>> {
        self.0.get_mut(id).map(|carried| &mut carried.procedure)
    }
    /// The body unit that carries this lowering.
    #[must_use]
    pub fn unit_of(&self, id: &ProcedureId) -> Option<ProcedureId> {
        self.0.get(id).map(|carried| carried.unit)
    }
    /// Test exact lowering membership.
    #[must_use]
    pub fn contains_key(&self, id: &ProcedureId) -> bool {
        self.0.contains_key(id)
    }
    /// Count carried lowerings; they are not analysis units.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether no unit carries an Installed lowering.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Remove every carried lowering.
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// Remove one carried lowering, returning its carrying unit and body.
    pub fn remove(&mut self, id: &ProcedureId) -> Option<(ProcedureId, Procedure<F>)> {
        self.0
            .remove(id)
            .map(|carried| (carried.unit, carried.procedure))
    }
    /// Traverse carried lowerings with their own issued IDs.
    pub fn lowerings(&self) -> impl Iterator<Item = (&ProcedureId, &Procedure<F>)> {
        self.0.iter().map(|(id, carried)| (id, &carried.procedure))
    }
    /// Traverse carried lowering IDs in issuance order.
    pub fn keys(&self) -> impl Iterator<Item = &ProcedureId> {
        self.0.keys()
    }
}

impl<F: Facts> core::ops::Index<&ProcedureId> for ProcedureInventory<F> {
    type Output = Procedure<F>;
    fn index(&self, id: &ProcedureId) -> &Self::Output {
        &self.0[id]
    }
}
