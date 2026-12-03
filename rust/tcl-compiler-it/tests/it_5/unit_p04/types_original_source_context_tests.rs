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

//! Moved from `tcl-compiler/src/analyser/types/original_source_context_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_compiler::registry_invocation::source_structure::source_registry_words;
use tcl_lexer::SourceImage;
use tcl_model::input::ResolvedAnalysisInput;

#[test]
fn original_source_correspondence_keeps_its_retained_full_editing_input() {
    crate::install_surfaces();
    // Implementation contract: naming.core.original-registry-source-hover
    // docs/design/analysis/name-resolution-proofs/original-registry-source-hover.md
    // This checks retained Rust source metadata, not interpreter behaviour.
    for (dialect, source) in [
        ("tcl8.4", "string length value"),
        ("tcl8.5", "string length value"),
        ("tcl8.6", "string length value"),
        ("tcl9.0", "string length value"),
        ("tcl9.1", "string length value"),
        ("jim", "string length value"),
        ("f5-irules", "set text value"),
    ] {
        let analysis = Analyser::new().analyse(source, dialect);
        let image = SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .pop()
                .unwrap();
        assert!(
            analysis.matches_original_source_image(&image, config),
            "{dialect}"
        );
        assert!(
            source_registry_words(source, &analysis, &segment).is_some(),
            "{dialect}"
        );
        let cloned = analysis.clone();
        assert!(cloned.matches_original_source_image(&image, config));
        let mut changed = analysis.clone();
        let foreign_profile =
            tcl_compiler::environment_ingress::resolve_environment(if dialect == "jim" {
                "tcl8.6"
            } else {
                "jim"
            })
            .analyser_profile();
        changed.resolved_input = Some(ResolvedAnalysisInput::new(
            foreign_profile,
            foreign_profile,
            tcl_registry::model::ingress::context_for_profile(foreign_profile),
            config,
        ));
        assert!(
            !changed.matches_original_source_image(&image, config),
            "{dialect}"
        );
        assert!(
            source_registry_words(source, &changed, &segment).is_none(),
            "{dialect}"
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(!missing.matches_original_source_image(&image, config));
        assert!(source_registry_words(source, &missing, &segment).is_none());
        let mut changed = analysis.clone();
        let mut override_config = config;
        override_config.leading_bom = match config.leading_bom {
            tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
            tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
        };
        changed.body_lexer_config = Some(override_config);
        assert!(!changed.matches_original_source_image(&image, override_config));
        assert!(source_registry_words(source, &changed, &segment).is_none());
        assert!(!analysis.matches_original_source_image(
            &SourceImage::document(&format!("{source}\n# changed")),
            config
        ));
    }
}
