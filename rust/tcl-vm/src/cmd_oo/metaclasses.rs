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

//! The metaclasses `oo::abstract` and `oo::configurable` (TIP 558).

use tcl_runtime_api::OoId;

use super::define::{DefinitionNamespaces, Side};
use super::install_root_class;
use crate::interp::Vm;

/// The classes of [`bootstrap`] that others ask for.
#[derive(Default)]
pub(super) struct Metaclasses {
    /// `oo::configurable`.
    pub(super) configurable: Option<OoId>,
    /// `oo::configuresupport::configurable`, mixed into its instances.
    pub(super) support: Option<OoId>,
}

/// The methods C gives `oo::configuresupport::configurable`.
pub(super) const SUPPORT_METHODS: &[&str] = &["configure"];

pub(super) fn bootstrap(vm: &mut Vm) {
    let (object_root, class_root) = (vm.oo.object_root, vm.oo.class_root);
    let class = install_root_class(vm, "oo::abstract", "oo::abstract", class_root, 17);
    if let Some(class) = class.and_then(|class| vm.oo.classes.get_mut(&class)) {
        let factories = ["create", "createWithNamespace", "new"];
        class.unexported.extend(factories.map(str::to_owned));
    }

    let identity = "oo::configurable";
    let support = "oo::configuresupport::configurable";
    let support = install_root_class(vm, support, identity, object_root, 18);
    let configurable = install_root_class(vm, identity, identity, class_root, 19);
    for (class, side) in [(support, Side::Object), (configurable, Side::Class)] {
        if let Some(class) = class.and_then(|class| vm.oo.classes.get_mut(&class)) {
            class.definition_namespaces = DefinitionNamespaces::configurable(side);
        }
    }
    vm.oo.metaclasses = Metaclasses {
        configurable,
        support,
    };
}
