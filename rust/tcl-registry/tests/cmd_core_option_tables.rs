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

//! `tcl-cmd-core`'s `lsort` and `lsearch` resolve options against their own
//! per-release copies of C's tables. Each copy must name exactly the options
//! the registry declares available under that release (#2125).

use tcl_dialect::TclVersion;
use tcl_registry::model::ingress::{
    resolve_environment, static_context_for, static_document_context_for_profile,
};

const RELEASES: [(&str, TclVersion); 5] = [
    ("tcl8.4", TclVersion::V8_4),
    ("tcl8.5", TclVersion::V8_5),
    ("tcl8.6", TclVersion::V8_6),
    ("tcl9.0", TclVersion::V9_0),
    ("tcl9.1", TclVersion::V9_1),
];

type CoreTable = fn(TclVersion) -> &'static [&'static str];

const CORES: [(&str, CoreTable); 2] = [
    ("lsort", tcl_cmd_core::lsort::option_names),
    ("lsearch", tcl_cmd_core::lsearch::option_names),
];

fn registry_options(environment: &str, command: &str) -> Vec<&'static str> {
    let context =
        static_document_context_for_profile(resolve_environment(environment).analyser_profile());
    let spec = context
        .resolve_spec(static_context_for(environment).commands(), command)
        .unwrap_or_else(|| panic!("{command} resolves under {environment}"));
    let mut names = context.available_option_names(spec);
    names.sort_unstable();
    names
}

#[test]
fn cmd_core_option_tables_match_the_registry_per_release() {
    for (environment, release) in RELEASES {
        for (command, core) in CORES {
            let mut names = core(release).to_vec();
            names.sort_unstable();
            assert_eq!(
                names,
                registry_options(environment, command),
                "{command} under {environment}"
            );
        }
    }
}
