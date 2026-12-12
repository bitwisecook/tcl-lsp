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

use pyo3::prelude::*;

mod graph;
mod rollout;

#[pymodule(name = "_native")]
fn native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(invoke_json, module)?)?;
    module.add_class::<graph::Graph>()?;
    module.add_class::<graph::GraphObject>()?;
    module.add_class::<graph::VirtualServer>()?;
    module.add_class::<graph::Pool>()?;
    module.add_class::<graph::PoolMember>()?;
    module.add_class::<graph::PoolMonitorMode>()?;
    module.add_class::<graph::PoolMonitorPolicy>()?;
    module.add_class::<graph::Endpoint>()?;
    module.add_class::<graph::PoolLink>()?;
    module.add(
        "UnresolvedReferenceError",
        module.py().get_type::<graph::UnresolvedReferenceError>(),
    )?;
    module.add_class::<rollout::FixtureRollout>()?;
    module.add_class::<rollout::RolloutMode>()?;
    module.add_class::<rollout::TrafficWeights>()?;
    module.add_class::<rollout::RolloutOutcome>()?;
    module.add_class::<rollout::WriteReceipt>()?;
    module.add_class::<rollout::ManagedObjectId>()?;
    Ok(())
}

#[pyfunction]
fn invoke_json(request: &str) -> PyResult<String> {
    tcl_bigip_rest::bindings::invoke(request)
        .map_err(|error| pyo3::exceptions::PyValueError::new_err(error.to_string()))
}
