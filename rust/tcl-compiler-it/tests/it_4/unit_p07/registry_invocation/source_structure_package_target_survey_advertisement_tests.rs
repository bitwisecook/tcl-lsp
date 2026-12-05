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
fn advertisement(source: &str) -> Option<OriginalPackageIndexAdvertisement> {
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
    survey.advertisement(plan.commands.last()?)
}
#[test]
fn selected_advertisement_retains_original_unicode_and_deferred_geometry() {
    crate::install_surfaces();
    let receipt = advertisement("package ifneeded café 1.0 [list source $dir/p.tcl]").unwrap();
    assert_eq!(receipt.name().as_deref(), Some("café"));
    assert_eq!(receipt.version().as_deref(), Some("1.0"));
    assert_eq!(receipt.body_argument(), 3);
    assert!(!receipt.words().operands_preserve_source_lookup());
}
#[test]
fn selected_advertisement_refuses_shadow_expansion_and_inert_data() {
    crate::install_surfaces();
    for source in [
        "proc package args {}; package ifneeded p 1.0 {}",
        "package {*}{ifneeded p 1.0 {}}",
        "set x {package ifneeded p 1.0 {}}",
    ] {
        assert!(advertisement(source).is_none(), "{source}");
    }
}
