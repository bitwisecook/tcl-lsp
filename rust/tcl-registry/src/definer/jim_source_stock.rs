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

//! Finite authored Jim class publications, independently of Native execution.

/// Generated command role in the stock Jim class source recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceJimClassHelper {
    /// The last inherited stock parent.
    BaseClass,
    /// The class's ordinary procedure dispatcher.
    Dispatcher,
    /// Deferred object construction.
    New,
    /// Deferred finalisation hook.
    Finalize,
    /// The method procedure creator.
    Method,
    /// Sorted instance variable names.
    Variables,
    /// The retained variable dictionary.
    ClassVariables,
    /// The retained class name.
    ClassName,
    /// Deferred command inventory.
    Methods,
    /// The default constructor wrapper.
    DefaultConstructor,
    /// Alias to the default constructor wrapper.
    ConstructorAlias,
    /// The destruction wrapper.
    Destroy,
    /// The variable-read wrapper.
    Get,
    /// The evaluation wrapper.
    Evaluate,
}

impl SourceJimClassHelper {
    /// Exact authored suffix, when the Jim recipe is installed.
    #[must_use]
    pub fn publication_suffix(self) -> Option<&'static [u8]> {
        recipe()?
            .suffixes
            .iter()
            .find(|(helper, _)| *helper == self)?
            .1
    }
}

fn recipe() -> Option<&'static SourceJimClassRecipeData> {
    crate::try_installed()?
        .surfaces()
        .iter()
        .find_map(|surface| surface.hooks.jim_class_recipe)
}

/// Data supplied by the surface that owns the stock source recipe.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct SourceJimClassRecipeData {
    /// Authored publication suffixes; None denotes the class itself.
    pub suffixes: &'static [(SourceJimClassHelper, Option<&'static [u8]>)],
    /// Empty-base publication order.
    pub publications: &'static [SourceJimClassHelper],
    /// Sorted inherited method inventory.
    pub inherited_aliases: &'static [SourceJimClassHelper],
    /// Whether publication leaves references untouched.
    pub publication_preserves_references: bool,
    /// Symbolic object command footprint.
    pub object_command_footprint: SourceJimObjectCommandFootprint,
    /// Calls required by inheritance.
    pub inheritance_dependencies: &'static [&'static str],
    /// Calls required by the object entry prelude.
    pub method_entry_dependencies: &'static [&'static str],
    /// Wrapper-local names.
    pub method_entry_reserved_locals: &'static [&'static [u8]],
    /// Wrapper-local receiver name.
    pub method_entry_self_name: &'static str,
    /// Calls required when installing the class.
    pub direct_dependencies: &'static [&'static str],
}

/// Symbolic object-dispatch command produced by stock Jim construction.
/// It supplies no exact name, implementation allocation or actual receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceJimObjectCommandFootprint {
    /// A generated reference name published in the root command namespace.
    GlobalGeneratedReference,
}

impl SourceJimObjectCommandFootprint {
    /// A necessary fragment of every generated Jim object name. This broad
    /// test only withdraws absence; it never identifies an allocated object.
    #[must_use]
    pub fn may_be_named_by(self, name: &[u8]) -> bool {
        match self {
            Self::GlobalGeneratedReference => {
                tcl_syntax::naming::NativeNameProtocol::Jim084.could_name_generated_reference(name)
            }
        }
    }
}

/// Closed source-effect layout of the stock Jim class procedure. Selecting this
/// layout supplies neither an installed provider nor successful execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceJimStockClassRecipe(&'static SourceJimClassRecipeData);

impl SourceJimStockClassRecipe {
    /// The installed recipe, if a surface provides it.
    #[must_use]
    pub fn installed() -> Option<Self> {
        recipe().map(Self)
    }

    pub(crate) fn for_original_layout(
        layout: &crate::resolved_invocation::AuthoredSourceJimClassLists,
    ) -> Option<Self> {
        use tcl_syntax::naming::{NamePolicyAuthority, NativeNameProtocol};
        let policy = layout.policy?;
        (layout.grammar.profile.members_are_two_word_commands()
            && policy.authority() == NamePolicyAuthority::AuthoredSimulation
            && policy.recipe() == NativeNameProtocol::Jim084)
            .then(Self::installed)
            .flatten()
    }

    /// Complete empty-base publication order, including the ordinary alias allocation.
    #[must_use]
    pub fn publications(self) -> &'static [SourceJimClassHelper] {
        self.0.publications
    }

    /// Sorted method suffixes returned by the complete empty-base stock inventory.
    #[must_use]
    pub fn inherited_aliases(self) -> &'static [SourceJimClassHelper] {
        self.0.inherited_aliases
    }

    /// Additional current implementations used while inheriting this inventory.
    #[must_use]
    pub fn inheritance_dependencies(self) -> &'static [&'static str] {
        self.0.inheritance_dependencies
    }

    /// Class, supported single-base inheritance and method-creator calls only
    /// publish definitions. Their reference operations remain inside New.
    #[must_use]
    pub const fn publication_preserves_references(self) -> bool {
        self.0.publication_preserves_references
    }

    /// Symbolic command name introduced by stock object construction.
    #[must_use]
    pub const fn object_command_footprint(self) -> SourceJimObjectCommandFootprint {
        self.0.object_command_footprint
    }

    /// Core implementations used by the conditional stock object-call prelude.
    /// Their identity does not prove object construction or quiet GC effects.
    #[must_use]
    pub fn method_entry_dependencies(self) -> &'static [&'static str] {
        self.0.method_entry_dependencies
    }

    /// Wrapper locals that cannot also be an incoming formal or instance link.
    #[must_use]
    pub fn method_entry_reserved_locals(self) -> &'static [&'static [u8]] {
        self.0.method_entry_reserved_locals
    }

    /// Local written by the selected wrapper before its original body.
    #[must_use]
    pub fn method_entry_self_name(self) -> &'static str {
        self.0.method_entry_self_name
    }

    /// Direct stock commands called while installing an empty-base class.
    /// Consumers must prove their current selected implementations separately.
    #[must_use]
    pub fn direct_dependencies(self) -> &'static [&'static str] {
        self.0.direct_dependencies
    }
}
