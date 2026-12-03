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

#[test]
fn command_offset_index_retains_the_first_complete_matching_segment() {
    crate::install_surfaces();
    use std::path::Path;
    use tcl_dialect::TclVersion;

    let directory = Path::new("/library");
    let index = concat!(
        "set auto_index(a) [list source [file join $dir a.tcl]]\n",
        "set auto_index(b) [list source [file join $dir b.tcl]]\n",
    );
    let exists = |path: &Path| {
        ["a.tcl", "b.tcl"]
            .into_iter()
            .any(|file| path == directory.join(file))
    };
    for version in TclVersion::ALL {
        for (command, file) in [("a", "a.tcl"), ("b", "b.tcl")] {
            assert_eq!(
                native_fixture::autoload(index, directory, &exists, command, version),
                [directory.join(file)],
                "{version:?}: {command}",
            );
        }
        assert!(native_fixture::autoload(index, directory, &exists, "missing", version).is_empty());
    }
}

mod native_package_resolution;

mod native_file_candidates;

mod native_loader_receipts;

mod guarded_package_registrations;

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

mod native_autoload_resolution;
