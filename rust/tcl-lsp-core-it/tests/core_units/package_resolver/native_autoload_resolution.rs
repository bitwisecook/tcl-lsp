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

use super::native_fixture::{autoload, providers};
use std::path::Path;

#[test]
fn original_index_filename_candidates_preserve_oracle_literal_data_and_join_components() {
    const ORACLES: [&str; 6] = [
        include_str!("../../../../tcl-lsp-core/tests/data/original_index_filenames/8.4.20.stdout"),
        include_str!("../../../../tcl-lsp-core/tests/data/original_index_filenames/8.5.19.stdout"),
        include_str!("../../../../tcl-lsp-core/tests/data/original_index_filenames/8.6.18.stdout"),
        include_str!("../../../../tcl-lsp-core/tests/data/original_index_filenames/9.0.4.stdout"),
        include_str!("../../../../tcl-lsp-core/tests/data/original_index_filenames/9.1.0.stdout"),
        include_str!("../../../../tcl-lsp-core/tests/data/original_index_filenames/jim.stdout"),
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
    let index =
        "proc set args {return ignored}\nset auto_index(p) [list source [file join $dir p.tcl]]";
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
