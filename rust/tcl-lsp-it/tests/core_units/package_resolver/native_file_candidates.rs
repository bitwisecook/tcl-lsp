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

use super::native_fixture::providers;
use std::path::{Path, PathBuf};
use tcl_dialect::TclVersion;
use tcl_ide_workspace::package_resolver::{
    OriginalPackageFileCandidate, OriginalPackageFileCandidateKind,
};
use tcl_lexer::{LexerConfig, SourceImage};

#[test]
fn original_package_files_keep_source_ordinals_data_and_directory_hints_distinct() {
    crate::install_surfaces();
    // Implementation contract: naming.package.original-file-candidate-provenance
    // docs/design/analysis/name-resolution-proofs/original-package-file-candidate-provenance.md
    for version in TclVersion::ALL {
        let source = "package ifneeded P 1.0 {source actual.tcl; set data {source inert.tcl}; puts source}\n";
        let entries = providers(
            source,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| Vec::new(),
            b"P",
            version,
        );
        let entry = entries.first().expect("original package declaration");
        assert_eq!(
            entry
                .file_candidates()
                .iter()
                .map(OriginalPackageFileCandidate::path)
                .collect::<Vec<_>>(),
            [Path::new("/library/actual.tcl")],
            "{version:?}"
        );
        let file = &entry.file_candidates()[0];
        assert_eq!(file.kind(), OriginalPackageFileCandidateKind::SourceOperand);
        assert!(file.source_schema().is_some());
        assert!(file.original_operand().is_some());
        assert!(
            file.matches_source(
                &SourceImage::document(source),
                LexerConfig::for_file_grammar(
                    tcl_dialect::DialectProfile::find(version.dialect_profile_name())
                        .unwrap()
                        .grammar
                )
            )
        );

        let source = "package ifneeded P 1.0 {set data {source inert.tcl}; puts source}";
        let entries = providers(
            source,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| {
                vec![
                    PathBuf::from("/library/pkgIndex.tcl"),
                    PathBuf::from("/library/advice.tcl"),
                ]
            },
            b"P",
            version,
        );
        let files = entries[0].file_candidates();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path(), Path::new("/library/advice.tcl"));
        assert_eq!(
            files[0].kind(),
            OriginalPackageFileCandidateKind::DirectoryHint
        );
        assert!(files[0].source_schema().is_none() && files[0].original_operand().is_none());
    }
}

#[test]
fn original_package_file_currency_keeps_file_ingress_and_nested_bom_distinct() {
    crate::install_surfaces();
    // naming.package.original-file-candidate-provenance
    // docs/design/analysis/name-resolution-proofs/original-package-file-candidate-provenance.md
    let source = "package ifneeded P 1.0 {source actual.tcl}";
    for version in TclVersion::ALL {
        let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
        let config = LexerConfig::for_file_grammar(profile.grammar);
        let entries = providers(
            source,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| Vec::new(),
            b"P",
            version,
        );
        let candidate = &entries[0].file_candidates()[0];
        let image = SourceImage::document(source);
        assert_eq!(candidate.loader_word().config(), config);
        assert_eq!(candidate.original_operand().unwrap().config(), config);
        assert!(
            candidate
                .source_schema()
                .unwrap()
                .matches_source(&image, config)
        );
        assert!(candidate.matches_source(&image, config));
        let mut foreign = config;
        foreign.leading_bom = match config.leading_bom {
            tcl_lexer::LeadingBom::Content => tcl_lexer::LeadingBom::Skip,
            tcl_lexer::LeadingBom::Skip => tcl_lexer::LeadingBom::Content,
        };
        assert!(!candidate.matches_source(&image, foreign));
        assert!(!candidate.matches_source(
            &SourceImage::document(&source.replace("actual", "other")),
            config,
        ));

        let prefixed = format!("\u{feff}{source}");
        let entries = providers(
            &prefixed,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| Vec::new(),
            b"P",
            version,
        );
        assert_eq!(
            entries.len(),
            usize::from(config.leading_bom == tcl_lexer::LeadingBom::Skip)
        );
        if let Some(entry) = entries.first() {
            let candidate = &entry.file_candidates()[0];
            assert_eq!(candidate.path(), Path::new("/library/actual.tcl"));
            assert!(candidate.matches_source(&SourceImage::document(&prefixed), config));
        }

        let nested = "package ifneeded P 1.0 {\u{feff}source inert.tcl}";
        let entries = providers(
            nested,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| vec![PathBuf::from("/library/advice.tcl")],
            b"P",
            version,
        );
        let candidate = &entries[0].file_candidates()[0];
        assert_eq!(
            candidate.kind(),
            OriginalPackageFileCandidateKind::DirectoryHint
        );
        assert!(candidate.original_operand().is_none() && candidate.source_schema().is_none());
        assert!(candidate.matches_source(&SourceImage::document(nested), config));
    }
}

#[test]
fn original_package_file_advice_keeps_future_values_shadow_arity_and_currency_separate() {
    crate::install_surfaces();
    // Implementation contract: naming.package.original-file-candidate-provenance
    // docs/design/analysis/name-resolution-proofs/original-package-file-candidate-provenance.md
    let version = TclVersion::V8_6;
    let source = "package ifneeded P 1.0 {source $dir/path.tcl}";
    let entries = providers(
        source,
        Path::new("/library"),
        Path::new("/library/pkgIndex.tcl"),
        &|_| true,
        &|_| Vec::new(),
        b"P",
        version,
    );
    let candidate = &entries[0].file_candidates()[0];
    assert_eq!(
        candidate.kind(),
        OriginalPackageFileCandidateKind::DeferredTextHint
    );
    assert_eq!(candidate.path(), Path::new("/library/path.tcl"));
    assert!(candidate.source_schema().is_some());
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let mut config = LexerConfig::for_file_grammar(profile.grammar);
    config.strict_quoting = !config.strict_quoting;
    assert!(!candidate.matches_source(&SourceImage::document(source), config));

    for source in [
        "proc source args {return custom}\npackage ifneeded P 1.0 {source wrong.tcl}",
        "rename source {}\npackage ifneeded P 1.0 {source wrong.tcl}",
        "package ifneeded P 1.0 {source -invalid wrong.tcl}",
        "package ifneeded P 1.0 {source {*}$words}",
        "package ifneeded P 1.0 [list source [file join $dir produced.tcl]]",
    ] {
        let entries = providers(
            source,
            Path::new("/library"),
            Path::new("/library/pkgIndex.tcl"),
            &|_| true,
            &|_| vec![PathBuf::from("/library/advice.tcl")],
            b"P",
            version,
        );
        assert!(!entries.is_empty(), "package remains advisory: {source}");
        assert!(
            entries[0].file_candidates().iter().all(
                |candidate| candidate.kind() == OriginalPackageFileCandidateKind::DirectoryHint
            ),
            "{source}"
        );
    }
}
