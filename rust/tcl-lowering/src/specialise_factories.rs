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

//! Bounded analysis coverage for bodies installed by native procedure factories.
//!
//! Lowering retains exact installation receipts and evaluated body origins.
//! This pass only limits that metadata. Factory calls stay in the executable IR;
//! neither a lexical declaration shape nor an analysis body installs a callable.

use std::collections::BTreeMap;
use tcl_registry::facts::FactView;

use tcl_binding::command_binding::ir::Module;

/// Default number of analysis bodies retained per actual allocation instruction.
pub const DEFAULT_FACTORY_CAP: usize = 64;

/// Limit factory body metadata without changing native calls or declarations.
pub fn specialise_factories(module: &mut Module, registry: FactView<'_>) {
    specialise_factories_with_cap(module, registry, DEFAULT_FACTORY_CAP);
}

/// Apply an explicit cap per exact source allocation site. Names are display
/// labels; source instance and allocation instruction identify the grouping.
pub fn specialise_factories_with_cap(module: &mut Module, _registry: FactView<'_>, cap: usize) {
    let mut counts = BTreeMap::new();
    let removed: Vec<_> = module
        .installed_procedure_body_units
        .iter()
        .filter_map(|(label, allocation)| {
            let count = counts.entry(allocation.site.clone()).or_insert(0usize);
            *count += 1;
            (*count > cap).then_some(*label)
        })
        .collect();
    for label in removed {
        module.installed_procedure_body_units.remove(&label);
        module.body_units.remove(&label);
        module.carried_installed_lowerings.remove(&label);
        module.lambda_body_units.remove(&label);
    }
    let removed: Vec<_> = module
        .original_declaration_body_units
        .iter()
        .filter_map(|(label, allocation)| {
            let count = counts.entry(allocation.site.clone()).or_insert(0usize);
            *count += 1;
            (*count > cap).then_some(*label)
        })
        .collect();
    for label in removed {
        module.original_declaration_body_units.remove(&label);
        module.body_units.remove(&label);
        module.lambda_body_units.remove(&label);
    }
    let removed: Vec<_> = module
        .facts
        .original_native_declaration_body_units
        .iter()
        .filter_map(|(id, card)| {
            let count = counts.entry(card.site().clone()).or_insert(0usize);
            *count += 1;
            (*count > cap).then_some(*id)
        })
        .collect();
    for id in removed {
        module
            .facts
            .original_native_declaration_body_units
            .remove(&id);
        module.body_units.remove(&id);
    }
    let removed: Vec<_> = module
        .facts
        .original_logical_declaration_body_units
        .iter()
        .filter_map(|(id, card)| {
            let count = counts.entry(card.site().clone()).or_insert(0usize);
            *count += 1;
            (*count > cap).then_some(*id)
        })
        .collect();
    for id in removed {
        module
            .facts
            .original_logical_declaration_body_units
            .remove(&id);
        module.body_units.remove(&id);
    }
    let removed: Vec<_> = module
        .facts
        .original_hosted_declaration_body_units
        .iter()
        .filter_map(|(id, card)| {
            let count = counts.entry(card.site().clone()).or_insert(0usize);
            *count += 1;
            (*count > cap).then_some(*id)
        })
        .collect();
    for id in removed {
        module
            .facts
            .original_hosted_declaration_body_units
            .remove(&id);
        module.body_units.remove(&id);
    }
}
