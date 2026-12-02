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

use tcl_registry::prelude::*;

/// The `gpx` package.

const GPX_CMDS: &[Row] = &[
    (
        "gpx::Create",
        Arity::at_least(1),
        &["gpx::Create gpxFilename"],
        "The ::gpx::Create is the first command called to process GPX data.",
    ),
    (
        "gpx::Cleanup",
        Arity::exact(1),
        &["gpx::Cleanup token"],
        "This procedure cleans up resources associated with token.",
    ),
    (
        "gpx::GetGPXMetadata",
        Arity::exact(1),
        &["gpx::GetGPXMetadata token"],
        "This procedure returns a dictionary of the metadata associated with the GPX data identified by token.",
    ),
    (
        "gpx::GetWaypointCount",
        Arity::exact(1),
        &["gpx::GetWaypointCount token"],
        "This procedure returns the number of waypoints defined in the GPX data identified by token.",
    ),
    (
        "gpx::GetAllWaypoints",
        Arity::exact(1),
        &["gpx::GetAllWaypoints token"],
        "This procedure returns the a list of waypoints defined in the GPX data identified by token.",
    ),
    (
        "gpx::GetTrackCount",
        Arity::exact(1),
        &["gpx::GetTrackCount token"],
        "This procedure returns the number of tracks defined in the GPX data identified by token.",
    ),
    (
        "gpx::GetTrackMetadata",
        Arity::exact(2),
        &["gpx::GetTrackMetadata token whichTrack"],
        "This procedure returns a dictionary of the metadata associated track number whichTrack (1 based) in the GPX data.",
    ),
    (
        "gpx::GetTrackPoints",
        Arity::exact(2),
        &["gpx::GetTrackPoints token whichTrack"],
        "The procedure returns a list of track points comprising track number whichTrack (1 based) in the GPX data.",
    ),
    (
        "gpx::GetRouteCount",
        Arity::exact(1),
        &["gpx::GetRouteCount token"],
        "This procedure returns the number of routes defined in the GPX data identified by token.",
    ),
    (
        "gpx::GetRouteMetadata",
        Arity::exact(2),
        &["gpx::GetRouteMetadata token whichRoute"],
        "This procedure returns a dictionary of the metadata associated route number whichRoute (1 based) in the GPX data.",
    ),
    (
        "gpx::GetRoutePoints",
        Arity::exact(2),
        &["gpx::GetRoutePoints token whichRoute"],
        "The procedure returns a list of route points comprising route number whichRoute (1 based) in the GPX data.",
    ),
];

/// Build (non-pure) command specs for a package from its table.

fn rows(pkg: &'static str, table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
            tcllib_package: Some(pkg),
            required_package: Some(pkg),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("gpx", GPX_CMDS));
    specs
}
