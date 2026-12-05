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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/package_target_survey.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
fn control(source: &str) -> Option<OriginalPackageIndexControl> {
    let config = tcl_lexer::LexerConfig::default();
    let survey = tcl_diagnostics::analyser::registry_context::capture_package_index_survey(
        source,
        CommandRegistry::build_default().facts(),
        config,
    );
    let plan = tcl_lexer::native_script_words_in(
        survey.source_image().clone(),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .ok()?;
    survey.control(plan.commands.last()?)
}
#[test]
fn source_control_retains_real_lookup_and_selected_completion() {
    crate::install_surfaces();
    assert!(matches!(
        control("return").unwrap().completion(),
        tcl_registry::registry::InvocationCompletion::ReturnsResult(_)
    ));
    assert!(control("proc return args {}; return").is_none());
    assert!(control("mystery; return").is_none());
    assert!(control("rename return gone; return").is_none());
}
