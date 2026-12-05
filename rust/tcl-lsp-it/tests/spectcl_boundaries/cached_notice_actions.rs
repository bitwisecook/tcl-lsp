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

//! A pack's notice sites, as the compiled-pack cache hands them back, still
//! point at the words they name: the quick fixes built from them edit the
//! source where it is.

use tcl_dialect::model::WorkspaceTrust;
use tcl_ide_diagnostics::source_advice::{
    ContextDiagnostic, ContextDiagnosticData, SPEC_PACK_DIAGNOSTIC_CODE,
};
use tcl_ide_edit::spec_pack_quick_fixes;
use tcl_ide_model::positions::LspRange;
use tcl_spectcl::cache::evaluate_pack_cached;
use tcl_spectcl::discovery::Tier;

/// A quick fix built from each loader notice's subject, read from the cold
/// load and again from the cache's answer, edits the word the notice names.
#[test]
fn cached_loader_notice_sites_drive_quick_fixes_on_the_words_they_name() {
    crate::install_surfaces();
    let source = "speclib demo 1 {command demo {arty 1; arty 2; arg 0 -rle Body}}";
    let cold = evaluate_pack_cached(source, Tier::Bundled, WorkspaceTrust::Trusted);
    let warm = evaluate_pack_cached(source, Tier::Bundled, WorkspaceTrust::Trusted);
    let subjects = |pack: &tcl_spectcl::loader::Pack| {
        pack.notices
            .iter()
            .filter_map(|notice| notice.subject.clone())
            .collect::<Vec<_>>()
    };
    let cold_subjects = subjects(&cold);
    let warm_subjects = subjects(&warm);
    assert_eq!(cold_subjects, warm_subjects);
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "spectcl");
    for subject in &warm_subjects {
        let data = ContextDiagnosticData::from_spec_pack_notice(subject, &analysis)
            .expect("actual loader subject and independent current source grammar");
        let mut diagnostic = ContextDiagnostic {
            code: SPEC_PACK_DIAGNOSTIC_CODE.into(),
            message: "display-only notice".into(),
            range: LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: u32::try_from(source.len()).unwrap(),
            },
            data: Some(data),
        };
        let actions = spec_pack_quick_fixes(source, &analysis, std::slice::from_ref(&diagnostic));
        assert_eq!(actions.len(), 1, "{}", subject.word());
        let edit = &actions[0].edits[0];
        assert_eq!(edit.range.start_character, subject.span().start());
        assert_eq!(
            edit.new_text,
            if subject.word() == "arty" {
                "arity"
            } else {
                "-role"
            }
        );
        diagnostic.message.clear();
        assert_eq!(
            actions,
            spec_pack_quick_fixes(source, &analysis, &[diagnostic])
        );
    }
}
