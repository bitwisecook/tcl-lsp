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

//! The one view a generic consumer reads command facts and hooks through.
//!
//! A [`FactView`] is a generation plus a facet selection
//! (`docs/design/compiler/compiler-analyser-spectcl-integration.md` § 1,
//! *The interface*). Today a [`CommandRegistry`] already is one dialect's
//! selection over the installed surfaces, so the view adapts a borrowed
//! registry; the generation-backed view replaces that field without
//! changing a consumer. Its methods are the read surface consumers use, and
//! there is deliberately no way back to the registry: that method list is
//! the contract a generation-backed view keeps.
//!
//! [`HookDispatch`] is the one route a hook call takes: a tabulated answer
//! (rung 5), the native table (rung 3), then the host (rung 4), and
//! otherwise the family's abstention.

mod reads;

use std::ops::Deref;

use crate::CommandRegistry;
use crate::pack_hooks::{self, HookAnswer, HookCall, HookSlot};
use crate::registry::surfaces::{HookFamilyRows, SurfaceSet, try_installed};
use crate::spec::CommandSpec;
use crate::value_transfer::EvaluatorGeneration;

/// Command facts for one facet selection, borrowed for `'g`.
///
/// `Copy` and two words wide: pass it by value.
#[derive(Clone, Copy)]
pub struct FactView<'g> {
    registry: &'g CommandRegistry,
}

impl std::fmt::Debug for FactView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FactView")
            .field(
                "profile",
                &self.registry.profile().map(|profile| profile.name),
            )
            .finish_non_exhaustive()
    }
}

impl<'g> FactView<'g> {
    /// The view of `registry`'s facts: the adapter from today's registry.
    #[must_use]
    pub const fn over(registry: &'g CommandRegistry) -> Self {
        Self { registry }
    }

    /// The registry behind the view, for the core's own modules.
    #[must_use]
    pub(crate) const fn registry(self) -> &'g CommandRegistry {
        self.registry
    }

    /// The command `name` resolves to under this view's selection, with its
    /// facets already selected.
    #[must_use]
    pub fn command(self, name: &str) -> Option<SpecRef<'g>> {
        self.registry.get(name).map(SpecRef::new)
    }

    /// Whether both views read the same facts. A memo keyed by a view's
    /// facts compares them with this, never by display text.
    #[must_use]
    pub fn same_facts(self, other: FactView<'_>) -> bool {
        std::ptr::eq(self.registry, other.registry)
    }

    /// Whether this view reads `registry`'s facts.
    #[must_use]
    pub fn is_over(self, registry: &CommandRegistry) -> bool {
        std::ptr::eq(self.registry, registry)
    }

    /// The hook route for this view.
    #[must_use]
    pub fn hooks(self) -> HookDispatch<'g> {
        HookDispatch::thread()
    }
}

impl<'g> From<&'g CommandRegistry> for FactView<'g> {
    fn from(registry: &'g CommandRegistry) -> Self {
        Self::over(registry)
    }
}

impl CommandRegistry {
    /// This registry's facts, as the view generic consumers read.
    #[must_use]
    pub const fn facts(&self) -> FactView<'_> {
        FactView::over(self)
    }
}

/// One command's facts, as a [`FactView`] selected them.
///
/// Today it borrows the installed [`CommandSpec`], the owned form, and
/// dereferences to it; an image-backed view (plan item 406) keeps the same
/// lifetime.
#[derive(Clone, Copy)]
pub struct SpecRef<'g> {
    spec: &'g CommandSpec,
}

impl std::fmt::Debug for SpecRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SpecRef").field(&self.spec.name).finish()
    }
}

impl<'g> SpecRef<'g> {
    /// The view of `spec`.
    #[must_use]
    pub const fn new(spec: &'g CommandSpec) -> Self {
        Self { spec }
    }

    /// The spec, borrowed for the view's lifetime.
    #[must_use]
    pub const fn spec(self) -> &'g CommandSpec {
        self.spec
    }
}

impl Deref for SpecRef<'_> {
    type Target = CommandSpec;

    fn deref(&self) -> &CommandSpec {
        self.spec
    }
}

impl PartialEq for SpecRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.spec, other.spec)
    }
}

impl Eq for SpecRef<'_> {}

/// The one route a hook call takes.
///
/// A tabulated answer comes first (rung 5), then the native table (rung 3)
/// for a `-native ID`, then the host (rung 4); with none of them the call
/// abstains, and the family's polarity says what that means. The host is
/// the thread's, which only an entry point installs, until the generation
/// carries one.
#[derive(Clone, Copy)]
pub struct HookDispatch<'g> {
    surfaces: Option<&'g SurfaceSet>,
}

impl std::fmt::Debug for HookDispatch<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HookDispatch")
            .field("surfaces", &self.surfaces.is_some())
            .finish()
    }
}

impl HookDispatch<'static> {
    /// This thread's dispatch: the installed surfaces' native tables and
    /// the thread's host.
    #[must_use]
    pub fn thread() -> Self {
        Self {
            surfaces: try_installed(),
        }
    }

    /// This thread's dispatch over the installed surfaces, which an entry
    /// point must have installed: reading a native table before then
    /// panics, as [`crate::installed`] does.
    #[must_use]
    pub fn installed() -> Self {
        Self {
            surfaces: Some(crate::installed()),
        }
    }
}

impl<'g> HookDispatch<'g> {
    /// Answer one pack hook call: its tabulated answer, else the host's,
    /// else [`HookAnswer::Abstain`].
    #[must_use]
    pub fn answer(&self, slot: HookSlot, call: &HookCall<'_>) -> HookAnswer {
        pack_hooks::dispatch(slot, call)
    }

    /// The native implementation `id` names in `family`, from the first
    /// installed surface whose hook table registers it.
    #[must_use]
    pub fn native<T: Copy>(&self, id: &str, family: HookFamilyRows<T>) -> Option<T> {
        self.surfaces?.native_hook(id, family)
    }

    /// Every id the native tables register in `family`, in install order.
    #[must_use]
    pub fn native_ids<T>(&self, family: HookFamilyRows<T>) -> Vec<&'static str> {
        self.surfaces
            .map(|surfaces| surfaces.native_hook_ids(family))
            .unwrap_or_default()
    }

    /// The evaluators this dispatch answers with: a memo of hook answers
    /// is keyed by it.
    #[must_use]
    pub fn evaluator_generation(&self) -> EvaluatorGeneration {
        pack_hooks::evaluator_generation()
    }

    /// Whether `slot`'s hook can run on this dispatch's host now.
    #[must_use]
    pub fn slot_available(&self, slot: HookSlot) -> bool {
        pack_hooks::slot_available(slot)
    }
}
