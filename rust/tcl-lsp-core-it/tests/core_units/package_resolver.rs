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

mod package_resolution;

mod standalone_filename_data {
    use std::path::Path;
    use tcl_lsp_core::package_resolver::{parse_pkg_index, parse_tcl_index};

    #[test]
    fn standalone_indices_keep_actual_filename_values_and_default_source_grammar() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        for (loader, relative) in [
            (
                "[list source [file join $dir { spaced.tcl }]]",
                " spaced.tcl ",
            ),
            (
                "[list source [file join $dir {\"quoted\".tcl}]]",
                "\"quoted\".tcl",
            ),
            (
                "[list source [file join $dir {cash$name.tcl}]]",
                "cash$name.tcl",
            ),
            ("[list source [file join $dir {} empty.tcl]]", "empty.tcl"),
            (
                "{source [file join $dir {a b} {part\".tcl}]}",
                "a b/part\".tcl",
            ),
            ("\"source $dir/plain.tcl\"", "plain.tcl"),
            (
                "[list source -encoding utf-8 [file join $dir -literal.tcl]]",
                "-literal.tcl",
            ),
        ] {
            let expected = directory.join(relative);
            let source = format!("set auto_index(p) {loader}");
            let entries = parse_tcl_index(&source, directory, &|path| path == expected);
            assert_eq!(entries.len(), 1, "{source}");
            assert_eq!(entries[0].source_file, expected, "{source}");
            assert_eq!(entries[0].proc_name, "p");
            let source = format!("package ifneeded p 1.0 {loader}");
            let packages = parse_pkg_index(
                &source,
                directory,
                &directory.join("pkgIndex.tcl"),
                &|path| path == expected,
                &|_| Vec::new(),
            );
            assert_eq!(packages.len(), 1, "{source}");
            assert_eq!(packages[0].source_files, vec![expected], "{source}");
        }
        for observed in [
            include_str!("../../../tcl-lsp-core/tests/data/standalone_index_keys/8.4.20.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/standalone_index_keys/8.5.19.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/standalone_index_keys/8.6.18.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/standalone_index_keys/9.0.4.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/standalone_index_keys/9.1.0.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/standalone_index_keys/jim.stdout"),
        ] {
            assert_eq!(
                observed.lines().collect::<Vec<_>>(),
                vec![
                    "KEY|207020|5350414345",
                    "KEY||454d505459",
                    "KEY|3a3a4e3a3a70|5155414c4946494544",
                    "KEY|612962|434c4f5345"
                ]
            );
        }
        for (name, expected) in [
            ("auto_index( p )", " p "),
            ("auto_index()", ""),
            ("auto_index(::N::p)", "::N::p"),
            ("auto_index(a)b)", "a)b"),
        ] {
            let source = format!("set {{{name}}} [list source [file join $dir p.tcl]]");
            let entries = parse_tcl_index(&source, directory, &|_| true);
            assert_eq!(entries.len(), 1, "{source}");
            assert_eq!(entries[0].proc_name, expected, "{source}");
        }
        let source = "# Tcl autoload index file: each line identifies a Tcl\n{ spaced command } { spaced.tcl }\nq {\"quoted\".tcl}\nr spaced\\ \n";
        let entries = parse_tcl_index(source, directory, &|_| true);
        assert_eq!(entries[0].proc_name, " spaced command ");
        assert_eq!(entries[0].source_file, directory.join(" spaced.tcl "));
        assert_eq!(entries[1].source_file, directory.join("\"quoted\".tcl"));
        assert_eq!(entries[2].source_file, directory.join("spaced "));
    }

    #[test]
    fn standalone_loader_candidates_refuse_unknown_expanded_and_malformed_data() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        for loader in [
            "[mystery source [file join $dir p.tcl]]",
            "[concat source [file join $dir p.tcl]]",
            "[list source {*}$files]",
            "[list source [file join $dir $tail]]",
            "[list source [file join $dir p.tcl] extra]",
            "[list source -encoding utf-8 [file join $dir p.tcl] extra]",
            "[list source -nopkg [file join $dir p.tcl]]",
            "[list ::tcl::Pkg::source [file join $dir p.tcl]]",
        ] {
            let source = format!("set auto_index(p) {loader}");
            assert!(
                parse_tcl_index(&source, directory, &|_| true).is_empty(),
                "{source}"
            );
            let source = format!("package ifneeded p 1.0 {loader}");
            let packages = parse_pkg_index(
                &source,
                directory,
                &directory.join("pkgIndex.tcl"),
                &|_| true,
                &|_| Vec::new(),
            );
            assert_eq!(packages.len(), 1, "{source}");
            assert!(packages[0].source_files.is_empty(), "{source}");
        }
        let source = "package ifneeded p 1.0 {puts source [file join $dir p.tcl]}";
        let packages = parse_pkg_index(
            source,
            directory,
            &directory.join("pkgIndex.tcl"),
            &|_| true,
            &|_| Vec::new(),
        );
        assert_eq!(packages[0].source_files, [] as [std::path::PathBuf; 0]);
    }
}

mod authored_reachability;

mod native_fixture {
    use std::path::{Path, PathBuf};
    use tcl_compiler::analyser::Analyser;
    use tcl_dialect::TclVersion;
    use tcl_lsp_core::definition::original_autoload_request_at;
    use tcl_lsp_core::package_resolver::{OriginalPackageInfo, PackagePrefer, PackageResolver};
    use tcl_registry::native_package::NativePackageNameKey;
    use tcl_syntax::naming::NamePolicyProtocol;

    pub(super) fn key(name: &[u8], version: TclVersion) -> NativePackageNameKey {
        NativePackageNameKey::from_native_units(name, NamePolicyProtocol::authored_tcl(version))
    }

    pub(super) fn providers(
        source: &str,
        directory: &Path,
        index: &Path,
        exists: &dyn Fn(&Path) -> bool,
        list: &dyn Fn(&Path) -> Vec<PathBuf>,
        name: &[u8],
        version: TclVersion,
    ) -> Vec<OriginalPackageInfo> {
        let mut resolver = PackageResolver::new();
        resolver.add_original_pkg_index(source, directory, index, exists, list);
        resolver
            .candidate_original_providers_for_require(
                &key(name, version),
                &[],
                false,
                PackagePrefer::Latest,
            )
            .into_iter()
            .cloned()
            .collect()
    }

    pub(super) fn autoload(
        index: &str,
        directory: &Path,
        exists: &dyn Fn(&Path) -> bool,
        head: &str,
        version: TclVersion,
    ) -> Vec<PathBuf> {
        let mut resolver = PackageResolver::default();
        resolver.add_original_tcl_index(index, directory, exists);
        let source = format!("{head}\n");
        let analysis = Analyser::new().analyse(&source, version.dialect_profile_name());
        original_autoload_request_at(&source, &analysis, 0, 0)
            .map_or_else(Vec::new, |request| request.files(&resolver))
    }
}

mod native_package_resolution {
    use super::native_fixture::key;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use tcl_dialect::TclVersion;
    use tcl_lsp_core::package_resolver::{
        PackagePrefer, PackageRequirementAdvice, PackageRequirementAdviceKey, PackageResolver,
    };
    use tcl_syntax::naming::NamePolicyProtocol;

    #[test]
    fn original_package_advice_keeps_unowned_reports_and_metadata_distinct() {
        crate::install_surfaces();
        let unknown = PackageRequirementAdviceKey::from_original_name(None);
        assert_eq!(unknown, PackageRequirementAdviceKey::Unknown);
        assert!(!unknown.matches_ascii_metadata("Tk"));
        let metadata = PackageRequirementAdviceKey::authored_metadata("Tk");
        assert!(metadata.matches_ascii_metadata("Tk"));
        assert!(metadata.original().is_none());
        assert_eq!(
            PackageRequirementAdviceKey::authored_metadata("p\u{d7ff}"),
            PackageRequirementAdviceKey::Unknown
        );
        assert_eq!(
            PackageRequirementAdviceKey::authored_metadata("p\0tail"),
            PackageRequirementAdviceKey::Unknown
        );
        let resolver = PackageResolver::new();
        let available = resolver.transitive_package_advice(
            &[unknown, metadata.clone()],
            Some(tcl_dialect::TclVersion::V9_1),
            &|_| panic!("missing providers cannot supply dependency source"),
        );
        assert_eq!(
            available,
            HashSet::from([metadata, PackageRequirementAdviceKey::Unknown])
        );
    }

    fn original_requirement_advice(
        version: TclVersion,
        name: &str,
        alternatives: &[&str],
        exact: bool,
        prefer: PackagePrefer,
    ) -> PackageRequirementAdvice {
        PackageRequirementAdvice::new(
            PackageRequirementAdviceKey::Original(key(name.as_bytes(), version)),
            alternatives
                .iter()
                .map(|version| (*version).to_owned())
                .collect(),
            exact,
            prefer,
        )
    }

    fn assert_package_selection(
        resolver: &PackageResolver,
        version: tcl_dialect::TclVersion,
        [exact, stable, latest, alternatives]: [&PackageRequirementAdvice; 4],
    ) {
        assert_eq!(
            resolver.resolve_requirement_advice(exact, Some(version)),
            vec![PathBuf::from("/library/stable.tcl")]
        );
        assert_eq!(
            resolver.resolve_requirement_advice(stable, Some(version)),
            vec![PathBuf::from("/library/stable.tcl")]
        );
        assert_eq!(
            resolver.resolve_requirement_advice(latest, Some(version)),
            vec![PathBuf::from("/library/beta.tcl")]
        );
        assert_eq!(
            resolver.resolve_requirement_advice(alternatives, Some(version)),
            vec![PathBuf::from("/library/major.tcl")]
        );
    }

    #[test]
    fn original_package_requirement_closure_keeps_versions_and_preference() {
        crate::install_surfaces();
        // The shared candidate owner also serves exact_require_selects_that_release_or_nothing
        // and prefer_latest_selects_the_prerelease in package_resolver::tests;
        // those tests retain their concrete C Tcl version-selection controls.
        let index = "package ifneeded w 1.2 {source stable.tcl}\npackage ifneeded w 1.3b1 {source beta.tcl}\npackage ifneeded w 2.0 {source major.tcl}\npackage ifneeded dep 1.0 {source dep-old.tcl}\npackage ifneeded dep 2.0 {source dep-new.tcl}";
        for version in [
            tcl_dialect::TclVersion::V8_6,
            tcl_dialect::TclVersion::V9_0,
            tcl_dialect::TclVersion::V9_1,
        ] {
            let mut resolver = PackageResolver::new();
            resolver.add_original_pkg_index(
                index,
                Path::new("/library"),
                Path::new("/library/pkgIndex.tcl"),
                &|_| true,
                &|_| Vec::new(),
            );
            let require = |name: &str, alternatives: &[&str], exact, prefer| {
                original_requirement_advice(version, name, alternatives, exact, prefer)
            };
            let exact = require("w", &["1.2"], true, PackagePrefer::Latest);
            let stable = require("w", &["1.0"], false, PackagePrefer::Stable);
            let latest = require("w", &["1.0"], false, PackagePrefer::Latest);
            let alternatives = require("w", &["0.9", "2.0"], false, PackagePrefer::Stable);
            assert_package_selection(
                &resolver,
                version,
                [&exact, &stable, &latest, &alternatives],
            );
            let dependency = require("dep", &["1.0"], true, PackagePrefer::Stable);
            let available = resolver.transitive_requirement_advice(
                std::slice::from_ref(&latest),
                Some(version),
                &|file| {
                    if file == Path::new("/library/beta.tcl") {
                        vec![dependency.clone()]
                    } else if file == Path::new("/library/dep-old.tcl") {
                        vec![exact.clone()]
                    } else if file == Path::new("/library/stable.tcl") {
                        vec![latest.clone()]
                    } else {
                        panic!("constraints must not visit {file:?}")
                    }
                },
            );
            assert_eq!(available, HashSet::from([latest, dependency, exact]));
            let foreign_key = tcl_registry::native_package::NativePackageNameKey::from_native_units(
                b"dep",
                NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_4),
            );
            let foreign = PackageRequirementAdvice::new(
                PackageRequirementAdviceKey::Original(foreign_key),
                vec!["1.0".to_owned()],
                true,
                PackagePrefer::Latest,
            );
            let unknown = PackageRequirementAdvice::new(
                PackageRequirementAdviceKey::Unknown,
                foreign.requirements().to_vec(),
                foreign.exact(),
                foreign.prefer(),
            );
            let available = resolver.transitive_requirement_advice(
                std::slice::from_ref(&stable),
                Some(version),
                &|file| {
                    assert_eq!(file, Path::new("/library/stable.tcl"));
                    vec![foreign.clone()]
                },
            );
            assert_eq!(available, HashSet::from([stable, unknown]));

            let root = require("w", &["1.0"], false, PackagePrefer::Stable);
            let raised = require("dep", &["1.0"], true, PackagePrefer::Latest);
            let after_raise = require("w", &["1.0"], false, PackagePrefer::Latest);
            let available = resolver.transitive_requirement_advice_with_context(
                std::slice::from_ref(&root),
                Some(version),
                &|file, parent| {
                    if file == Path::new("/library/stable.tcl") {
                        assert_eq!(parent.prefer(), PackagePrefer::Stable);
                        vec![raised.clone()]
                    } else if file == Path::new("/library/dep-old.tcl") {
                        assert_eq!(parent.prefer(), PackagePrefer::Latest);
                        vec![after_raise.clone()]
                    } else {
                        assert_eq!(file, Path::new("/library/beta.tcl"));
                        assert_eq!(parent.prefer(), PackagePrefer::Latest);
                        Vec::new()
                    }
                },
            );
            assert_eq!(available, HashSet::from([root, raised, after_raise]));
        }
    }

    #[test]
    fn original_package_keys_keep_opaque_names_and_nested_source_owners() {
        crate::install_surfaces();
        let source = r"if {1} {package ifneeded p\uD800 1.0 {source a.tcl}}\npackage ifneeded p\uD801 2.0 {source b.tcl}".replace("\\n", "\n");
        for version in tcl_dialect::TclVersion::ALL {
            let mut resolver = PackageResolver::new();
            let path = Path::new("/library");
            resolver.add_original_pkg_index(
                &source,
                path,
                &path.join("pkgIndex.tcl"),
                &|_| true,
                &|_| vec![],
            );
            for (native, target) in [
                (b"p\xed\xa0\x80".as_slice(), "a.tcl"),
                (b"p\xed\xa0\x81".as_slice(), "b.tcl"),
            ] {
                let key = key(native, version);
                let entries = resolver.candidate_original_providers_for_require(
                    &key,
                    &[],
                    false,
                    PackagePrefer::Latest,
                );
                let provider = entries
                    .first()
                    .unwrap_or_else(|| panic!("missing {native:?} for {version:?}"));
                assert!(provider.name_input().display().is_none());
                assert_eq!(
                    provider.name_input().source_image(),
                    &tcl_lexer::SourceImage::document(&source)
                );
                assert_eq!(
                    resolver.resolve_original_require(&key, &[], false, PackagePrefer::Stable),
                    [path.join(target)]
                );
            }
        }
    }
}

mod native_file_candidates {
    use super::native_fixture::providers;
    use std::path::{Path, PathBuf};
    use tcl_dialect::TclVersion;
    use tcl_lexer::{LexerConfig, SourceImage};
    use tcl_lsp_core::package_resolver::{
        OriginalPackageFileCandidate, OriginalPackageFileCandidateKind,
    };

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
            let profile =
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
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
                entries[0]
                    .file_candidates()
                    .iter()
                    .all(|candidate| candidate.kind()
                        == OriginalPackageFileCandidateKind::DirectoryHint),
                "{source}"
            );
        }
    }
}

mod native_loader_receipts {
    use std::path::Path;
    use tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext;
    use tcl_lexer::{NativeWord, SourceImage, Span};
    use tcl_lsp_core::package_resolver::{
        OriginalIndexFilenameSurvey, survey_original_index_filename,
    };

    fn source_context(
        source: &str,
        version: tcl_dialect::TclVersion,
    ) -> OriginalSourceRegistryContext {
        let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let generation = tcl_lsp_core::context_for_dialect_profile(profile);
        let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                generation.with_command_store(registry.snapshot().shared_registry()),
            ),
            config,
        );
        OriginalSourceRegistryContext::capture_standalone_structure(source, input)
    }

    fn original_loader(source: &str, config: tcl_lexer::LexerConfig, row: usize) -> NativeWord {
        tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap()
        .commands[row]
            .words[2]
            .clone()
    }

    #[test]
    fn invalid_layout_receipt_keeps_original_loader_and_directory() {
        crate::install_surfaces();
        let source = "set auto_index(a) [list source -encoding utf-8 [file join $dir a.tcl]]\nset auto_index(b) [list source -encoding utf-8 [file join $dir b.tcl]]\n";
        let context = source_context(source, tcl_dialect::TclVersion::V8_4);
        let config = context.editing_input().lexer_config();
        let first = original_loader(source, config, 0);
        let second = original_loader(source, config, 1);
        let directory = Path::new("/library");
        let OriginalIndexFilenameSurvey::InvalidLayout(receipt) =
            survey_original_index_filename(source, &context, &first, directory)
        else {
            panic!("authenticated invalid file-layout prerequisite")
        };
        assert!(receipt.matches_current_query(&first, directory));
        assert!(!receipt.matches_current_query(&second, directory));
        assert!(!receipt.matches_current_query(&first, Path::new("/other")));
        let native = tcl_lexer::native_script_words_in(
            SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        assert!(!receipt.matches_current_query(&native.commands[0].words[2], directory));
        let changed_config = tcl_lexer::LexerConfig {
            strict_quoting: !config.strict_quoting,
            ..config
        };
        let changed_word = original_loader(source, changed_config, 0);
        assert!(!receipt.matches_current_query(&changed_word, directory));
        assert!(matches!(
            survey_original_index_filename(source, &context, &changed_word, directory),
            OriginalIndexFilenameSurvey::Unavailable
        ));
        let general =
            OriginalSourceRegistryContext::capture(source, context.editing_input().clone());
        assert!(matches!(
            survey_original_index_filename(source, &general, &first, directory),
            OriginalIndexFilenameSurvey::Unavailable
        ));
        let changed = format!("{source}# changed");
        assert!(matches!(
            survey_original_index_filename(&changed, &context, &first, directory),
            OriginalIndexFilenameSurvey::Unavailable
        ));
    }

    #[test]
    fn invalid_layout_survey_preserves_unknown_path_and_constructor_refusals() {
        crate::install_surfaces();
        for source in [
            "set auto_index(a) [list source $missing]",
            "set auto_index(a) [list source [file dirname $dir]]",
            "set auto_index(a) {source -encoding utf-8 a.tcl}",
            "set auto_index(a) [list source -encoding utf-8 a.tcl; list]",
            "set auto_index(a) \"prefix[list source -encoding utf-8 a.tcl]\"",
            "unavailable; set auto_index(a) [list source -encoding utf-8 a.tcl]",
            "rename list saved; set auto_index(a) [list source -encoding utf-8 a.tcl]",
            "interp alias {} make {} list; set auto_index(a) [make source -encoding utf-8 a.tcl]",
        ] {
            let context = source_context(source, tcl_dialect::TclVersion::V8_4);
            let plan = tcl_lexer::native_script_words_in(
                SourceImage::document(source),
                Span::new(0, u32::try_from(source.len()).unwrap()),
                context.editing_input().lexer_config(),
            )
            .unwrap();
            let word = plan.commands.last().unwrap().words[2].clone();
            assert!(
                matches!(
                    survey_original_index_filename(source, &context, &word, Path::new("/library")),
                    OriginalIndexFilenameSurvey::Unavailable
                ),
                "{source}"
            );
        }
        for source in [
            "set auto_index(a) [list source $option utf-8 a.tcl]",
            "set auto_index(a) [list source -encoding utf-8 $missing]",
            "set auto_index(a) [list source {*}$unknown]",
        ] {
            let context = source_context(source, tcl_dialect::TclVersion::V8_5);
            let word = original_loader(source, context.editing_input().lexer_config(), 0);
            assert!(
                matches!(
                    survey_original_index_filename(source, &context, &word, Path::new("/library")),
                    OriginalIndexFilenameSurvey::Unavailable
                ),
                "{source}"
            );
        }
    }

    #[test]
    fn source_filename_abstention_keeps_exact_query_and_directory() {
        crate::install_surfaces();
        let source = "set auto_index(a) [list source [file join $dir a.tcl]]\nset auto_index(b) [list source [file join $dir b.tcl]]\n";
        for version in tcl_dialect::TclVersion::ALL {
            let profile =
                tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
            let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
            let generation = tcl_lsp_core::context_for_dialect_profile(profile);
            let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
                profile,
                profile,
                std::sync::Arc::new(
                    generation
                        .with_command_store(generation.commands().snapshot().shared_registry()),
                ),
                config,
            );
            let context =
                OriginalSourceRegistryContext::capture_standalone_structure(source, input);
            let plan = tcl_lexer::native_script_words_in(
                SourceImage::document(source),
                Span::new(0, u32::try_from(source.len()).unwrap()),
                config,
            )
            .unwrap();
            let directory = Path::new("/library");
            let first = &plan.commands[0].words[2];
            let second = &plan.commands[1].words[2];
            assert!(
                matches!(
                    survey_original_index_filename(source, &context, first, directory),
                    OriginalIndexFilenameSurvey::Filename(_)
                ),
                "{version:?}"
            );
            let OriginalIndexFilenameSurvey::NoContribution(certificate) =
                survey_original_index_filename(source, &context, second, directory)
            else {
                panic!("exact source abstention prerequisite: {version:?}")
            };
            assert!(certificate.matches_current_query(second, directory));
            assert!(!certificate.matches_current_query(first, directory));
            assert!(!certificate.matches_current_query(second, Path::new("/other")));
            assert!(
                matches!(
                    survey_original_index_filename(
                        source,
                        &context,
                        &plan.commands[1].words[1],
                        directory
                    ),
                    OriginalIndexFilenameSurvey::Unavailable
                ),
                "a failed literal loader query cannot inherit a prior certificate"
            );
            assert!(
                matches!(
                    survey_original_index_filename(source, &context, first, directory),
                    OriginalIndexFilenameSurvey::Filename(_)
                ),
                "an earlier abstention cannot suppress a valid loader"
            );
            let native = tcl_lexer::native_script_words_in(
                SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue),
                Span::new(0, u32::try_from(source.len()).unwrap()),
                config,
            )
            .unwrap();
            assert!(
                matches!(
                    survey_original_index_filename(
                        source,
                        &context,
                        &native.commands[1].words[2],
                        directory
                    ),
                    OriginalIndexFilenameSurvey::Unavailable
                ),
                "a previous query cannot donate its certificate to another channel"
            );
        }
    }

    #[test]
    fn fresh_source_loader_keeps_complete_image_channel_and_configuration() {
        crate::install_surfaces();
        let source = "set auto_index(p) [list source [file join $dir p.tcl]]";
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
        let generation = tcl_lsp_core::context_for_dialect_profile(profile);
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                generation.with_command_store(generation.commands().snapshot().shared_registry()),
            ),
            config,
        );
        let context = tcl_compiler::registry_invocation::source_structure::OriginalSourceRegistryContext::capture_standalone_structure(source, input);
        let directory = Path::new("/library");
        let plan = |image, config| {
            tcl_lexer::native_script_words_in(
                image,
                Span::new(0, u32::try_from(source.len()).unwrap()),
                config,
            )
            .unwrap()
        };
        let actual = plan(SourceImage::document(source), config);
        assert!(matches!(
            survey_original_index_filename(source, &context, &actual.commands[0].words[2], directory),
            OriginalIndexFilenameSurvey::Filename(path) if path == *"/library/p.tcl"
        ));
        let native = plan(
            SourceImage::from_bytes(source.as_bytes(), tcl_lexer::SourceChannel::NativeValue),
            config,
        );
        assert!(matches!(
            survey_original_index_filename(
                source,
                &context,
                &native.commands[0].words[2],
                directory
            ),
            OriginalIndexFilenameSurvey::Unavailable
        ));
        let changed = plan(
            SourceImage::document(source),
            tcl_lexer::LexerConfig {
                strict_quoting: !config.strict_quoting,
                ..config
            },
        );
        assert!(matches!(
            survey_original_index_filename(
                source,
                &context,
                &changed.commands[0].words[2],
                directory
            ),
            OriginalIndexFilenameSurvey::Unavailable
        ));
    }
}

mod guarded_package_registrations {
    use std::path::Path;
    use tcl_dialect::TclVersion;
    use tcl_lsp_core::package_resolver::{
        parse_pkg_index,
        reachability::{Availability, Conditions, scan},
    };
    use tcl_registry::CommandRegistry;

    #[test]
    fn fixed_source_guard_retains_real_query_and_advertisement_dependencies() {
        crate::install_surfaces();
        let source = "if {[package vsatisfies [package provide Tcl] 9-]} {return}\npackage ifneeded p 1.0 [list source $dir/p.tcl]";
        let registry = CommandRegistry::build_default();
        let mut found = Vec::new();
        scan(source, &registry, &mut |reached| {
            found.push(reached.conditions);
        });
        assert_eq!(found.len(), 1);
        assert!(found[0].has_source_advertisement_premise());
        assert_eq!(
            found[0].availability(Some(TclVersion::V8_6)),
            Availability::Available
        );
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Unavailable
        );
    }
    #[test]
    fn known_false_source_body_keeps_unavailable_advertisement_without_entered_claim() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let mut found = Vec::new();
        scan(
            "if {0} {package ifneeded hidden 1.0 {source hidden.tcl}}",
            &registry,
            &mut |reached| found.push(reached.conditions),
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].has_source_advertisement_premise());
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Unavailable
        );
    }
    #[test]
    fn decoded_registration_retains_native_value_original_words() {
        crate::install_surfaces();
        let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
        let mut found = Vec::new();
        scan(
            "if 1 \"package ifneeded caf\\u00e9 1.0 {}\"",
            registry,
            &mut |reached| {
                assert_eq!(
                    reached.original_words.as_ref().unwrap()[0]
                        .image()
                        .channel(),
                    tcl_lexer::SourceChannel::NativeValue
                );
                assert!(reached.conditions.has_source_advertisement_premise());
                found.push(
                    tcl_lexer::SourceMap::new(reached.text)
                        .token_text(reached.words[2][0])
                        .to_owned(),
                );
            },
        );
        assert_eq!(found, vec!["café"]);
    }
    #[test]
    fn opaque_or_package_history_does_not_restore_target_release_model() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        for prefix in [
            "package provide Tcl 7.0;",
            "package forget Tcl;",
            "mystery;",
        ] {
            let source = format!(
                "{prefix} if {{[package vsatisfies [package provide Tcl] 9-]}} {{return}}; package ifneeded p 1.0 {{}} "
            );
            let mut found = Vec::new();
            scan(&source, &registry, &mut |reached| {
                found.push(reached.conditions);
            });
            assert!(found.iter().all(|conditions| {
                conditions.availability(Some(TclVersion::V8_6))
                    == conditions.availability(Some(TclVersion::V9_0))
            }));
        }
    }

    #[test]
    fn original_projection_preserves_legacy_nul_value_refusal() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        assert_eq!(
            parse_pkg_index(
                r#"package ifneeded "bad\u0000name" 1.0 {source p.tcl}"#,
                directory,
                &directory.join("pkgIndex.tcl"),
                &|_| true,
                &|_| vec![],
            ),
            [] as [tcl_lsp_core::package_resolver::PackageInfo; 0]
        );
    }

    fn conditions(source: &str) -> Vec<Conditions> {
        let registry = CommandRegistry::build_default();
        let mut out = Vec::new();
        scan(source, &registry, &mut |reached| {
            out.push(reached.conditions);
        });
        out
    }
    #[test]
    fn loops_do_not_become_first_match_source_guards() {
        crate::install_surfaces();
        let found = conditions("for {} {0} {} {package ifneeded p 1.0 {}}");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Conditional
        );
        let found = conditions("foreach x {1} {return}; package ifneeded p 1.0 {}");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Conditional
        );
    }
    #[test]
    fn unreachable_source_body_uncertainty_does_not_retire_outer_guard_path() {
        crate::install_surfaces();
        let found = conditions("if {0} {return}; package ifneeded p 1.0 {}");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Available
        );
    }

    #[test]
    fn logical_lambda_namespace_is_its_own_original_source_owner() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let mut found = Vec::new();
        scan(
            "namespace eval ::Caller {proc package args {}; apply {{} {package ifneeded p 1.0 {}}}}",
            &registry,
            &mut |reached| found.push(reached.conditions),
        );
        assert_eq!(found.len(), 1, "default lambda scope is global, not Caller");
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Conditional
        );
        let mut shadowed = 0;
        scan(
            "namespace eval ::ns {proc package args {}}; apply {{} {package ifneeded hidden 1.0 {}} ::ns}",
            &registry,
            &mut |_| shadowed += 1,
        );
        assert_eq!(
            shadowed, 0,
            "explicit lambda scope retains its known package shadow"
        );
    }

    #[test]
    fn definitions_from_entered_conditions_and_bodies_keep_namespace_shadows() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        // tclsh 8.6 / 9.0: the condition's namespace eval defines
        // `::ns2::package`, so the body registers nothing.
        let mut shadowed = 0;
        scan(
            "if {[namespace eval ::ns2 {proc package args {}}; list 1]} {namespace eval ::ns2 {package ifneeded viacond 1.0 {}}}",
            &registry,
            &mut |_| shadowed += 1,
        );
        assert_eq!(shadowed, 0, "condition-created shadow");
        // An unrelated possible occupant does not block the builtin.
        let mut found = Vec::new();
        scan(
            "namespace eval ::ns {proc other args {}}; apply {{} {package ifneeded kept 1.0 {}} ::ns}",
            &registry,
            &mut |reached| found.push(reached.conditions),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Conditional
        );
    }

    #[test]
    fn unknown_branch_continuations_do_not_become_definite_all_branch_stop() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let mut found = Vec::new();
        scan(
            "if {$condition} {mystery} else {mystery}; package ifneeded after 1.0 {}",
            &registry,
            &mut |reached| found.push(reached.conditions),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].availability(Some(TclVersion::V9_0)),
            Availability::Conditional
        );
        assert!(found[0].has_source_advertisement_premise());
    }
}

mod native_guarded_registrations {
    use super::native_fixture::providers;
    use std::path::Path;
    use tcl_dialect::TclVersion;
    use tcl_lsp_core::package_resolver::reachability::Availability;

    #[test]
    fn original_package_paths_use_current_control_roles_and_completion_options() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        for (source, available) in [
            ("package ifneeded p 1.0 {source p.tcl}", true),
            ("if {1} {package ifneeded p 1.0 {source p.tcl}}", true),
            ("if {0} {package ifneeded p 1.0 {source p.tcl}}", false),
            ("return; package ifneeded p 1.0 {source p.tcl}", false),
            (
                "return -level 0 ignored; package ifneeded p 1.0 {source p.tcl}",
                true,
            ),
            (
                "proc if args {return ignored}; if {1} {package ifneeded p 1.0 {source p.tcl}}",
                false,
            ),
            (
                "proc package args {return ignored}; package ifneeded p 1.0 {source p.tcl}",
                false,
            ),
            (
                "proc return args {return ignored}; return; package ifneeded p 1.0 {source p.tcl}",
                true,
            ),
        ] {
            let found = providers(
                source,
                directory,
                &directory.join("pkgIndex.tcl"),
                &|_| true,
                &|_| vec![],
                b"p",
                TclVersion::V8_6,
            );
            assert_eq!(!found.is_empty(), available, "{source}");
        }
    }

    #[test]
    fn complete_source_vectors_keep_quoted_and_braced_data_in_one_command() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        let source = r#"set value {"package ifneeded absent 1.0 {}"}; package ifneeded p 1.0 {source p.tcl}"#;
        for (name, expected) in [(b"absent".as_slice(), 0), (b"p".as_slice(), 1)] {
            assert_eq!(
                providers(
                    source,
                    directory,
                    &directory.join("pkgIndex.tcl"),
                    &|_| true,
                    &|_| vec![],
                    name,
                    TclVersion::V8_6
                )
                .len(),
                expected
            );
        }
    }

    #[test]
    fn original_coverage_preserves_known_registration_callbacks() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        let source = "package ifneeded p 1.0 {source p.tcl}; mystery";
        let found = providers(
            source,
            directory,
            &directory.join("pkgIndex.tcl"),
            &|_| true,
            &|_| vec![],
            b"p",
            TclVersion::V8_6,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].metadata().source_files, [directory.join("p.tcl")]);
        assert_ne!(
            found[0].metadata().availability(Some(TclVersion::V8_6)),
            Availability::Unavailable
        );
    }
}

mod advertisement_eligibility {
    use super::native_fixture::providers;
    use std::path::Path;
    use tcl_dialect::TclVersion;

    #[test]
    fn static_and_nested_advertisements_preserve_the_full_consumer() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        for source in [
            "package ifneeded p 1.0 {source p.tcl}",
            "if {1} {package ifneeded p 1.0 {source p.tcl}}",
        ] {
            let candidates = providers(
                source,
                directory,
                &directory.join("pkgIndex.tcl"),
                &|_| true,
                &|_| vec![],
                b"p",
                TclVersion::V8_6,
            );
            assert_eq!(candidates.len(), 1, "{source}");
        }
    }

    #[test]
    fn excluded_dynamic_advertisement_matches_the_full_original_builder() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        for source in [
            "package ifneeded $pkg 1.0 {source p.tcl}",
            "package ifneeded p $version {source p.tcl}",
            "set data {package ifneeded p 1.0 {source p.tcl}}",
        ] {
            assert!(
                providers(
                    source,
                    directory,
                    &directory.join("pkgIndex.tcl"),
                    &|_| true,
                    &|_| vec![],
                    b"p",
                    TclVersion::V8_6
                )
                .is_empty(),
                "{source}"
            );
        }
    }
}

mod native_autoload_resolution {
    use super::native_fixture::{autoload, providers};
    use std::path::Path;

    #[test]
    fn original_index_filename_candidates_preserve_oracle_literal_data_and_join_components() {
        const ORACLES: [&str; 6] = [
            include_str!("../../../tcl-lsp-core/tests/data/original_index_filenames/8.4.20.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/original_index_filenames/8.5.19.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/original_index_filenames/8.6.18.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/original_index_filenames/9.0.4.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/original_index_filenames/9.1.0.stdout"),
            include_str!("../../../tcl-lsp-core/tests/data/original_index_filenames/jim.stdout"),
        ];
        crate::install_surfaces();
        for output in ORACLES {
            for (label, result) in [
                ("spaces", "737061636573"),
                ("quotes", "71756f746573"),
                ("sigil", "736967696c"),
                ("dash", "64617368"),
                ("empty_component", "656d7074795f636f6d706f6e656e74"),
                ("nested_quotes", "6e65737465645f71756f746573"),
            ] {
                assert!(
                    output
                        .lines()
                        .any(|line| line == format!("RESULT|{label}|0|{result}"))
                );
            }
        }
        for version in tcl_dialect::TclVersion::ALL {
            for (loader, filename) in [
                (
                    r"[list source [file join $dir { spaced.tcl }]]",
                    " spaced.tcl ",
                ),
                (
                    r#"[list source [file join $dir {"quoted".tcl}]]"#,
                    "\"quoted\".tcl",
                ),
                (
                    r"[list source [file join $dir {cash$name.tcl}]]",
                    "cash$name.tcl",
                ),
                (
                    r"[list source [file join $dir -literal.tcl]]",
                    "-literal.tcl",
                ),
                (r"[list source [file join $dir {} empty.tcl]]", "empty.tcl"),
                (
                    r#"[list source [file join $dir {a b} {part".tcl}]]"#,
                    "a b/part\".tcl",
                ),
                (r"{source { spaced.tcl }}", " spaced.tcl "),
                (r#"{source {"quoted".tcl}}"#, "\"quoted\".tcl"),
                (r"{source a\ b.tcl}", "a b.tcl"),
                (r#"{source "$dir/ spaced.tcl "}"#, " spaced.tcl "),
                (r#"[list source "$dir/\"quoted\".tcl"]"#, "\"quoted\".tcl"),
                (r"{source {$literal.tcl}}", "$literal.tcl"),
            ] {
                let source = format!("set {{auto_index( spaced key )}} {loader}");
                let expected = Path::new("/library").join(filename);
                let entries = autoload(
                    &source,
                    Path::new("/library"),
                    &|path| path == expected,
                    "{ spaced key }",
                    version,
                );
                assert_eq!(entries.len(), 1, "{version:?}: {source}");
                assert_eq!(entries[0], expected);
            }
        }
    }

    #[test]
    fn original_index_source_operand_grammar_and_real_producers_refuse_guessed_filenames() {
        crate::install_surfaces();
        for version in tcl_dialect::TclVersion::ALL {
            for (option, accepted) in [
                ("-encoding utf-8", version != tcl_dialect::TclVersion::V8_4),
                (
                    "-nopkg",
                    matches!(
                        version,
                        tcl_dialect::TclVersion::V9_0 | tcl_dialect::TclVersion::V9_1
                    ),
                ),
                ("-encoding utf-8 -nopkg", false),
            ] {
                let source = format!(
                    "set auto_index(p) [list source {option} [file join $dir {{ spaced.tcl }}]]"
                );
                let entries = autoload(
                    &source,
                    Path::new("/library"),
                    &|path| path == Path::new("/library/ spaced.tcl "),
                    "p",
                    version,
                );
                assert_eq!(
                    entries.len(),
                    usize::from(accepted),
                    "{version:?}: {source}"
                );
            }
            for source in [
                "set auto_index(p) [list unknown $dir/p.tcl]",
                "set auto_index(p) [list source $unknown]",
                "set auto_index(p) [list source [file join $dir $unknown]]",
                "set auto_index(p) [list source [file join $dir p.tcl] EXTRA]",
                "set auto_index(p) [list source {*}$unknown]",
                "proc list args {return OTHER}; set auto_index(p) [list source [file join $dir p.tcl]]",
                "proc file args {return OTHER}; set auto_index(p) [list source [file join $dir p.tcl]]",
                "interp alias {} joiner {} file join; set auto_index(p) [list source [joiner $dir p.tcl]]",
                "interp alias {} builder {} list source; set auto_index(p) [builder [file join $dir p.tcl]]",
            ] {
                assert!(
                    autoload(source, Path::new("/library"), &|_| true, "p", version).is_empty(),
                    "{version:?}: {source}"
                );
            }
        }
    }

    #[test]
    fn original_auto_index_preserves_bom_as_content_in_loader_grammar() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        let version = tcl_dialect::TclVersion::V9_1;
        for (source, available) in [
            ("set auto_index(p) {source $dir/p.tcl}", true),
            ("set auto_index(p) {\u{feff}source $dir/p.tcl}", false),
            ("\u{feff}set auto_index(p) {source $dir/p.tcl}", false),
        ] {
            let found = autoload(source, directory, &|_| true, "p", version);
            assert_eq!(
                found,
                if available {
                    vec![directory.join("p.tcl")]
                } else {
                    vec![]
                },
                "{source:?}"
            );
        }
    }

    #[test]
    fn original_auto_index_filename_preserves_nested_command_bom_as_content() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        let version = tcl_dialect::TclVersion::V9_1;
        for (source, available) in [
            ("set auto_index(p) {source [file join $dir p.tcl]}", true),
            (
                "set auto_index(p) {source [\u{feff}file join $dir p.tcl]}",
                false,
            ),
        ] {
            assert_eq!(
                autoload(source, directory, &|_| true, "p", version).len(),
                usize::from(available),
                "{source:?}"
            );
        }
    }

    #[test]
    fn index_survey_memo_rechecks_existence_and_misses_changed_bytes() {
        crate::install_surfaces();
        let version = tcl_dialect::TclVersion::V8_6;
        let directory = Path::new("/memo-library");
        let source = "set auto_index(memo_probe) [list source [file join $dir m.tcl]]";
        assert_eq!(
            autoload(source, directory, &|_| true, "memo_probe", version),
            [directory.join("m.tcl")]
        );
        assert_eq!(
            autoload(source, directory, &|_| false, "memo_probe", version),
            [] as [std::path::PathBuf; 0]
        );
        let edited = source.replace("m.tcl", "n.tcl");
        assert_eq!(
            autoload(&edited, directory, &|_| true, "memo_probe", version),
            [directory.join("n.tcl")]
        );
    }

    #[test]
    fn original_index_grammar_requires_the_current_registry_implementation() {
        crate::install_surfaces();
        let version = tcl_dialect::TclVersion::V9_1;
        let directory = Path::new("/library");
        let index = "proc set args {return ignored}\nset auto_index(p) [list source [file join $dir p.tcl]]";
        assert_eq!(
            autoload(index, directory, &|_| true, "p", version),
            [] as [std::path::PathBuf; 0]
        );
        let index = "proc package args {return ignored}\npackage ifneeded p 1.0 {source p.tcl}";
        assert_eq!(
            providers(
                index,
                directory,
                &directory.join("pkgIndex.tcl"),
                &|_| true,
                &|_| vec![],
                b"p",
                version
            ),
            [] as [tcl_lsp_core::package_resolver::OriginalPackageInfo; 0]
        );
    }

    #[test]
    fn original_index_keeps_counted_literal_names_and_does_not_trim_indices() {
        crate::install_surfaces();
        let version = tcl_dialect::TclVersion::V9_1;
        let directory = Path::new("/library");
        let index = "set {auto_index(p\0tail)} [list source [file join $dir p.tcl]]\nset {auto_index( spaced )} [list source [file join $dir q.tcl]]";
        for (head, file) in [(r"p\u0000tail", "p.tcl"), ("{ spaced }", "q.tcl")] {
            assert_eq!(
                autoload(index, directory, &|_| true, head, version),
                [directory.join(file)],
                "{head}"
            );
        }
    }

    #[test]
    fn filename_layout_activation_preserves_mixed_row_order_and_fallback() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        let version = tcl_dialect::TclVersion::V8_4;
        let valid = "set auto_index(valid) [list source valid.tcl]\n";
        let invalid = "set auto_index(invalid) [list source -encoding utf-8 invalid.tcl]\n";
        for index in [format!("{valid}{invalid}"), format!("{invalid}{valid}")] {
            assert_eq!(
                autoload(&index, directory, &|_| true, "valid", version),
                [directory.join("valid.tcl")]
            );
            assert_eq!(
                autoload(&index, directory, &|_| true, "invalid", version),
                [] as [std::path::PathBuf; 0]
            );
        }
    }
}
