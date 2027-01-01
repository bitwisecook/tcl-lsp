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

//! The zone files in the directories of `::tcl::clock::ZoneinfoPaths`, a list
//! that `clock.tcl` starts with the system's directories and a script extends.

use tcl_dialect::TclVersion;
use tcl_platform::{Clock, Filesystem, TimeZone};
use tcl_runtime_api::{GLOBAL_FRAME, VarStore};
use tcl_syntax::value::ValueOps;

use super::ZoneHost;

const VARIABLE: &str = "::tcl::clock::ZoneinfoPaths";

/// Where systems keep zone files. The host's own database reads them already.
const SYSTEM: [&str; 4] = [
    "/usr/share/zoneinfo",
    "/usr/share/lib/zoneinfo",
    "/usr/lib/zoneinfo",
    "/usr/local/etc/zoneinfo",
];

/// The host's zones, and behind them those in the directories of a script.
pub(super) struct Zoneinfo<'a> {
    clock: &'a dyn Clock,
    extra: Option<(&'a dyn Filesystem, Vec<String>)>,
}

impl<'a> Zoneinfo<'a> {
    /// The host's zones alone.
    #[cfg(test)]
    pub fn of(clock: &'a dyn Clock) -> Self {
        Self { clock, extra: None }
    }

    /// Read the variable, or set it where it is missing.
    pub fn open<O, V>(ops: &mut O, host: &ZoneHost<'a>, release: TclVersion) -> Self
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        let paths = match host.files {
            Some(files) if release >= TclVersion::V8_5 => directories(ops, files),
            _ => Vec::new(),
        };
        Self {
            clock: host.clock,
            extra: host.files.filter(|_| !paths.is_empty()).zip(Some(paths)),
        }
    }
}

fn directories<O, V>(ops: &mut O, files: &dyn Filesystem) -> Vec<String>
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    let Some(paths) = VarStore::get(ops, GLOBAL_FRAME, VARIABLE) else {
        let found = SYSTEM
            .into_iter()
            .filter(|path| files.metadata(path).is_ok_and(|data| data.is_dir))
            .map(|path| ops.new_str(path))
            .collect();
        let found = ops.new_list(found);
        VarStore::set(ops, GLOBAL_FRAME, VARIABLE, found);
        return Vec::new();
    };
    let paths = ops.list_elements(&paths).unwrap_or_default();
    paths
        .iter()
        .map(|path| ops.as_str(path).to_string())
        .filter(|path| !SYSTEM.contains(&path.as_str()))
        .collect()
}

impl Zoneinfo<'_> {
    /// The system's own zone.
    pub fn local(&self) -> TimeZone {
        self.clock.local_time_zone()
    }

    /// A zone of the system's database, which finds a name in any case.
    pub fn in_system(&self, name: &str) -> Option<TimeZone> {
        self.clock.time_zone(name)
    }

    /// A zone file that a script's directories hold.
    pub fn in_paths(&self, name: &str) -> Option<TimeZone> {
        let (files, paths) = self.extra.as_ref()?;
        let data = paths.iter().find_map(|directory| {
            let path = format!("{}/{name}", directory.trim_end_matches('/'));
            files.read(&path).ok()
        })?;
        TimeZone::tzif(name, &data).ok()
    }
}
