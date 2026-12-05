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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::references::references;

#[test]
fn itcl_proc_sites_refuse_dynamic_and_expanded_inputs() {
    super::super::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    for call in [
        "Factory::$member",
        "Factory::ma[set suffix]",
        "{*}{Factory::make}",
        "Factory::m\\ake",
    ] {
        let source = format!(
            "package require Itcl\nitcl::class Factory {{proc make {{}} {{return 1}}}}\n{call}"
        );
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        let method_offset =
            u32::try_from(source.find("proc make").unwrap() + "proc ".len()).unwrap();
        let position = tcl_lexer::LineIndex::new(&source).position_at_utf16(method_offset, &source);
        let refs = references(
            &source,
            profile,
            position.line,
            position.character.get(),
            &analysis,
            true,
        );
        assert!(refs.iter().all(|r| r.start_line != 2), "{call}: {refs:?}");
    }
}
