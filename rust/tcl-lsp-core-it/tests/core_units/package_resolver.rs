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

mod package_resolution {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tcl_lsp_core::package_resolver::reachability::{self, Conditions};
    use tcl_lsp_core::package_resolver::{
        AutoIndexEntry, PackageInfo, PackagePrefer, PackageResolver, auto_qualify,
        package_requires_in, parse_pkg_index, parse_tcl_index, render_tcl_index_entry,
    };
    use tcl_lsp_core::vfs::NativeStore;

    // Test scaffolding.

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// A throwaway directory under the system temp dir, removed on drop.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let mut path = std::env::temp_dir();
            path.push(format!("tcl-lsp-pkgres-{tag}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, content).expect("write file");
    }

    /// Select the preferred validated C Tcl reference interpreter, or skip the
    /// optional differential when neither pinned release is installed.
    fn find_tclsh() -> Option<tcl_test_support::Tclsh> {
        // Ask the owner about both preferred lanes before choosing: a configured
        // required lane must fail as missing rather than being skipped because
        // the other preferred interpreter happened to be available.
        let tcl_9_0 = tcl_test_support::witness_tclsh(tcl_dialect::TclVersion::V9_0);
        let tcl_8_6 = tcl_test_support::witness_tclsh(tcl_dialect::TclVersion::V8_6);
        tcl_9_0.or(tcl_8_6)
    }

    /// Run `script` through the shared validated-interpreter owner, retaining its
    /// exit status and byte channels until the strict text assertion boundary.
    fn run_tclsh(
        sh: &tcl_test_support::Tclsh,
        script: &str,
    ) -> (tcl_test_support::ScriptOutcome, String) {
        let outcome = tcl_test_support::run_script(&sh.path, script.as_bytes())
            .unwrap_or_else(|error| panic!("running Tcl oracle: {error}"));
        let text = outcome.strict_text().unwrap_or_else(|error| {
            panic!("Tcl oracle failed ({error}); full process outcome: {outcome:?}")
        });
        (outcome, text)
    }

    /// Admit an actual temporary host path and construct its Tcl source word
    /// under the selected reference interpreter's own lexer and string profile.
    fn reference_tcl_path_word(sh: &tcl_test_support::Tclsh, path: &Path) -> Option<String> {
        path.is_absolute().then_some(())?;
        let path = path.to_str()?;
        let dialect = tcl_native_model::InvocationDialect::for_version(sh.version);
        let protocol = tcl_syntax::native_string::NativeStringProtocol::for_tcl_version(sh.version);
        (dialect.lexer_grammar.escapes == protocol.escape_syntax()).then_some(())?;
        tcl_syntax::backslash::native_literal_source_word(
            path.as_bytes(),
            tcl_lexer::SourceChannel::Document,
            tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
            protocol,
        )
    }

    fn always_exists(_: &Path) -> bool {
        true
    }

    fn no_tcl_files(_: &Path) -> Vec<PathBuf> {
        Vec::new()
    }

    #[test]
    fn tcl_module_paths_choose_ordered_release_specific_providers() {
        use tcl_dialect::TclVersion;
        use tcl_registry::native_package::NativePackageNameKey;
        use tcl_syntax::naming::NamePolicyProtocol;
        crate::install_surfaces();

        let scratch = TempDir::new("modules");
        let first = scratch.path().join("first");
        let second = scratch.path().join("second");
        let selected = first.join("acme/widget-1.2.tm");
        write(&selected, "proc marker {} {return first}\n");
        write(
            &second.join("acme/widget-1.2.0.tm"),
            "proc marker {} {return second}\n",
        );
        write(
            &second.join("acme/widget-1.3b1.tm"),
            "proc marker {} {return beta}\n",
        );
        write(
            &first.join("acme/widget-9.0nonsense.tm"),
            "error invalid advertisement\n",
        );

        let fallback = scratch.path().join("from-index.tcl");
        let mut resolver = PackageResolver::new();
        resolver.add_pkg_index(vec![PackageInfo {
            name: "acme::widget".into(),
            version: "3.0".into(),
            source_files: vec![fallback.clone()],
            pkg_index_path: scratch.path().join("pkgIndex.tcl"),
            conditions: Conditions::default(),
        }]);
        for release in TclVersion::ALL {
            resolver.scan_module_path_in(&NativeStore, &first, release, 16);
            resolver.scan_module_path_in(&NativeStore, &second, release, 16);
            let key = NativePackageNameKey::from_native_units(
                b"acme::widget",
                NamePolicyProtocol::authored_tcl(release),
            );
            let files =
                resolver.resolve_original_require(&key, &["1.0"], false, PackagePrefer::Stable);
            if release == TclVersion::V8_4 {
                assert_eq!(files, [] as [std::path::PathBuf; 0]);
                continue;
            }
            assert_eq!(files.as_slice(), std::slice::from_ref(&selected));
            let profile =
                tcl_dialect::DialectProfile::find(release.dialect_profile_name()).unwrap();
            assert_eq!(
                resolver
                    .resolve_require_for_profile(
                        "acme::widget",
                        &["3.0"],
                        false,
                        PackagePrefer::Stable,
                        Some(profile),
                    )
                    .as_slice(),
                std::slice::from_ref(&fallback)
            );
            assert_eq!(
                resolver.resolve_require_for_profile(
                    "acme::Widget",
                    &[],
                    false,
                    PackagePrefer::Stable,
                    Some(profile),
                ),
                [] as [std::path::PathBuf; 0]
            );

            if let Some(sh) = tcl_test_support::witness_tclsh(release) {
                let first = reference_tcl_path_word(&sh, &first).unwrap();
                let second = reference_tcl_path_word(&sh, &second).unwrap();
                let script = format!(
                    "::tcl::tm::path add {second} {first}\nputs [list [package require acme::widget 1.0] [marker]]\n"
                );
                let (status, output) = run_tclsh(&sh, &script);
                assert!(status.success(), "{status:?}");
                assert_eq!(output.trim(), "1.2 first", "{release:?}");
            }
        }
    }

    // auto_qualify — pure cases + differential against real tclsh.

    #[test]
    fn auto_qualify_matches_c_tcl_documented_cases() {
        crate::install_surfaces();
        // The exact examples from the C Tcl proc's own comments
        // (library/init.tcl:488).
        assert_eq!(auto_qualify("::foo::bar", "::ignored"), vec!["::foo::bar"]);
        assert_eq!(auto_qualify("::global", "::ignored"), vec!["global"]);
        assert_eq!(auto_qualify("nocolons", "::"), vec!["nocolons"]);
        assert_eq!(
            auto_qualify("nocolons", "::sub"),
            vec!["::sub::nocolons", "nocolons"]
        );
        assert_eq!(auto_qualify("foo::bar", "::"), vec!["::foo::bar"]);
        assert_eq!(
            auto_qualify("foo::bar", "::sub"),
            vec!["::sub::foo::bar", "::foo::bar"]
        );
        // Colon-run collapsing: `foo:::::bar` normalises to `foo::bar` (one run).
        assert_eq!(auto_qualify("foo:::::bar", "::"), vec!["::foo::bar"]);
    }

    #[test]
    fn auto_qualify_differential_against_tclsh() {
        crate::install_surfaces();
        let Some(sh) = find_tclsh() else {
            eprintln!("skipping auto_qualify differential: no pinned Tcl reference interpreter");
            return;
        };
        let cases = [
            ("::foo::bar", "::"),
            ("::global", "::"),
            ("nocolons", "::"),
            ("nocolons", "::sub"),
            ("foo::bar", "::"),
            ("foo::bar", "::sub"),
            ("foo:::::bar", "::sub"),
            ("::a::b::c", "::x"),
            ("::single", "::deep::ns"),
            ("a", "::deep::ns"),
            ("ns::cmd", "::deep::ns"),
        ];
        for (cmd, ns) in cases {
            let script = format!("puts [auto_qualify {{{cmd}}} {{{ns}}}]");
            let (_, reference) = run_tclsh(&sh, &script);
            let ours = auto_qualify(cmd, ns).join(" ");
            assert_eq!(
                ours,
                reference.trim(),
                "auto_qualify({cmd:?}, {ns:?}) diverged from tclsh",
            );
        }
    }

    // pkgIndex.tcl parsing — pure cases + differential against pkg_mkIndex.

    /// `collect_source_targets` recurses once per `[...]`/`{...}`/`"..."`
    /// wrapper word, capped by `MAX_SOURCE_TARGET_SCAN_DEPTH`. 2000 nested `[list
    /// ...]` wrappers is comfortably past that cap (256); the assertion is
    /// that parsing returns at all, not what it returns.
    #[test]
    fn parse_pkg_index_survives_deeply_nested_source_wrapper() {
        const DEPTH: usize = 2000;
        crate::install_surfaces();
        let mut body = String::from("source $dir/x.tcl");
        for _ in 0..DEPTH {
            body = format!("[list {body}]");
        }
        let content = format!("package ifneeded p 1.0 {body}");
        let dir = Path::new("/pkg");
        let _ = parse_pkg_index(
            &content,
            dir,
            &dir.join("pkgIndex.tcl"),
            &always_exists,
            &no_tcl_files,
        );
    }

    #[test]
    fn parse_pkg_index_standard_form() {
        crate::install_surfaces();
        // The canonical `pkg_mkIndex` output shape.
        let content = "package ifneeded http 1.0 [list source [file join $dir http.tcl]]";
        let dir = Path::new("/pkg/http1.0");
        let infos = parse_pkg_index(
            content,
            dir,
            &dir.join("pkgIndex.tcl"),
            &always_exists,
            &no_tcl_files,
        );
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].name, "http");
        assert_eq!(infos[0].version, "1.0");
        assert_eq!(infos[0].source_files, vec![dir.join("http.tcl")]);
    }

    #[test]
    fn parse_pkg_index_multi_component_file_join_uses_slash() {
        crate::install_surfaces();
        // `[file join $dir src impl.tcl]` — the components after `$dir` join with
        // the directory separator, so the resolved file is `<dir>/src/impl.tcl`,
        // not `<dir>/"src impl.tcl"` (issue 177).
        let content = "package ifneeded p 1.0 [list source [file join $dir src impl.tcl]]";
        let dir = Path::new("/pkg/p1.0");
        let infos = parse_pkg_index(
            content,
            dir,
            &dir.join("pkgIndex.tcl"),
            &always_exists,
            &no_tcl_files,
        );
        assert_eq!(infos.len(), 1);
        assert_eq!(
            infos[0].source_files,
            vec![dir.join("src").join("impl.tcl")]
        );
    }

    #[test]
    fn parse_pkg_index_quoted_and_dir_slash_forms() {
        crate::install_surfaces();
        // `"source $dir/x.tcl"` and `$dir/x.tcl` are both reached.
        let content = "package ifneeded a 1 \"source $dir/a.tcl\"\n\
                   package ifneeded b 2 [list source $dir/b.tcl]";
        let dir = Path::new("/pkg");
        let infos = parse_pkg_index(
            content,
            dir,
            &dir.join("pkgIndex.tcl"),
            &always_exists,
            &no_tcl_files,
        );
        let by_name: std::collections::HashMap<_, _> =
            infos.iter().map(|i| (i.name.as_str(), i)).collect();
        assert_eq!(by_name["a"].source_files, vec![dir.join("a.tcl")]);
        assert_eq!(by_name["b"].source_files, vec![dir.join("b.tcl")]);
    }

    #[test]
    fn parse_pkg_index_rejects_bad_version_and_falls_back_to_dir_listing() {
        crate::install_surfaces();
        // Unconventional version → skipped.
        let bad = "package ifneeded x notaversion [list source [file join $dir x.tcl]]";
        let dir = Path::new("/pkg");
        assert_eq!(
            parse_pkg_index(
                bad,
                dir,
                &dir.join("pkgIndex.tcl"),
                &always_exists,
                &no_tcl_files
            ),
            [] as [tcl_lsp_core::package_resolver::PackageInfo; 0]
        );

        // No explicit source → fall back to the directory's `*.tcl` listing.
        let body = "package ifneeded y 1.2 [list tclPkgSetup $dir y 1.2 {{y.tcl source {a}}}]";
        let list = |_: &Path| vec![dir.join("y.tcl"), dir.join("pkgIndex.tcl")];
        let infos = parse_pkg_index(body, dir, &dir.join("pkgIndex.tcl"), &always_exists, &list);
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].source_files, vec![dir.join("y.tcl")]);
    }

    #[test]
    fn parse_pkg_index_differential_against_pkg_mkindex() {
        crate::install_surfaces();
        let Some(sh) = find_tclsh() else {
            eprintln!("skipping pkg_mkIndex differential: no pinned Tcl reference interpreter");
            return;
        };
        let td = TempDir::new("pkgmk");
        let pkg_dir = td.path().join("foo");
        write(
            &pkg_dir.join("foo.tcl"),
            "package provide foo 2.3\nproc foo {} { return foo }\n",
        );
        // Generate a real pkgIndex.tcl with C Tcl's own pkg_mkIndex.
        let pkg_dir_word = reference_tcl_path_word(&sh, &pkg_dir)
            .expect("pkg_mkIndex fixture path must be representable in the selected Tcl source");
        let script = format!("pkg_mkIndex {pkg_dir_word} *.tcl");
        assert!(run_tclsh(&sh, &script).0.success(), "pkg_mkIndex failed");
        let index_path = pkg_dir.join("pkgIndex.tcl");
        let content = std::fs::read_to_string(&index_path).expect("read generated pkgIndex.tcl");

        let infos = parse_pkg_index(&content, &pkg_dir, &index_path, &|p| p.is_file(), &|d| {
            vec![d.join("foo.tcl")]
        });
        assert_eq!(infos.len(), 1, "parsed {content:?}");
        assert_eq!(infos[0].name, "foo");
        assert_eq!(infos[0].version, "2.3");
        assert_eq!(infos[0].source_files, vec![pkg_dir.join("foo.tcl")]);
    }

    // tclIndex parsing — pure cases + differential against auto_mkindex.

    #[test]
    fn parse_tcl_index_v2_and_old_formats() {
        crate::install_surfaces();
        let dir = Path::new("/lib");
        // Version 2.0 with the `-encoding` flag and a namespaced + global key.
        let v2 = "# Tcl autoload index file, version 2.0\n\
              set auto_index(::http::geturl) [list source -encoding utf-8 [file join $dir http.tcl]]\n\
              set auto_index(topcmd) [list source [file join $dir top.tcl]]\n";
        let entries = parse_tcl_index(v2, dir, &always_exists);
        let map: std::collections::HashMap<_, _> = entries
            .iter()
            .map(|e| (e.proc_name.as_str(), e.source_file.clone()))
            .collect();
        assert_eq!(map["::http::geturl"], dir.join("http.tcl"));
        assert_eq!(map["topcmd"], dir.join("top.tcl"));

        // Old line-based format.
        let old = "# Tcl autoload index file: each line identifies a Tcl\n\
               myProc myfile.tcl\n\
               # a comment\n\
               other other.tcl\n";
        let entries = parse_tcl_index(old, dir, &always_exists);
        let map: std::collections::HashMap<_, _> = entries
            .iter()
            .map(|e| (e.proc_name.as_str(), e.source_file.clone()))
            .collect();
        assert_eq!(map["myProc"], dir.join("myfile.tcl"));
        assert_eq!(map["other"], dir.join("other.tcl"));
    }

    #[test]
    fn tcl_index_writer_preserves_literal_names_and_paths() {
        crate::install_surfaces();
        let source = render_tcl_index_entry("ns::p $x", "with space.tcl");
        let entries = parse_tcl_index(&source, Path::new("/index"), &|_| true);
        assert_eq!(entries.len(), 1, "{source}");
        assert_eq!(entries[0].proc_name, "ns::p $x");
        assert_eq!(entries[0].source_file, Path::new("/index/with space.tcl"));
    }

    #[test]
    fn parse_tcl_index_differential_against_auto_mkindex() {
        crate::install_surfaces();
        let Some(sh) = find_tclsh() else {
            eprintln!("skipping auto_mkindex differential: no pinned Tcl reference interpreter");
            return;
        };
        let td = TempDir::new("automk");
        let dir = td.path();
        write(
            &dir.join("lib.tcl"),
            "proc ::myns::helper {} {}\nproc globalcmd {} {}\n",
        );
        let dir_word = reference_tcl_path_word(&sh, dir)
            .expect("auto_mkindex fixture path must be representable in the selected Tcl source");
        let script = format!("auto_mkindex {dir_word} *.tcl");
        assert!(run_tclsh(&sh, &script).0.success(), "auto_mkindex failed");
        let content = std::fs::read_to_string(dir.join("tclIndex")).expect("read tclIndex");

        let entries = parse_tcl_index(&content, dir, &|p| p.is_file());
        let map: std::collections::HashMap<_, _> = entries
            .iter()
            .map(|e| (e.proc_name.as_str(), e.source_file.clone()))
            .collect();
        // C Tcl keys a global command with NO leading `::` and a namespaced one
        // with its full path (matching auto_qualify); both point at lib.tcl.
        assert_eq!(map.get("globalcmd"), Some(&dir.join("lib.tcl")));
        assert_eq!(map.get("::myns::helper"), Some(&dir.join("lib.tcl")));
    }

    // PackageResolver — search-path scanning + resolution.

    #[test]
    fn resolver_scans_immediate_subdirs_like_tcl_pkg_unknown() {
        crate::install_surfaces();
        // C Tcl scans `$dir/*/pkgIndex.tcl` as well as `$dir/pkgIndex.tcl`, so a
        // package in an immediate subdirectory is found from the parent path.
        let td = TempDir::new("scan");
        let root = td.path();
        let pkg_dir = root.join("mylib2.1");
        write(&pkg_dir.join("mylib.tcl"), "proc mylib::init {} {}\n");
        write(
            &pkg_dir.join("pkgIndex.tcl"),
            "package ifneeded mylib 2.1 [list source [file join $dir mylib.tcl]]\n",
        );

        let mut resolver = PackageResolver::new();
        resolver.scan_path(root);
        assert!(resolver.provides("mylib"));
        assert_eq!(
            resolver.resolve("mylib", None),
            vec![pkg_dir.join("mylib.tcl")]
        );
        assert_eq!(
            resolver.resolve("mylib", Some("2.1")),
            vec![pkg_dir.join("mylib.tcl")]
        );
        assert_eq!(
            resolver.resolve("mylib", Some("9.9")),
            [] as [std::path::PathBuf; 0]
        );
        assert_eq!(
            resolver.resolve("nonexistent", None),
            [] as [std::path::PathBuf; 0]
        );
    }

    /// A version constraint selects the release Tcl would load, with `package
    /// vsatisfies` semantics — not the first-discovered one, and not a string
    /// prefix.
    ///
    /// Oracle (`tclsh8.6` 8.6.14 and `tclsh9.0` 9.0.4, two `pkgIndex.tcl`
    /// directories declaring `widget` 1.5 and 2.3 on `auto_path`):
    ///
    /// ```text
    /// package vsatisfies 1.5 2.0     -> 0      package vsatisfies 2.9 2.0 -> 1
    /// package vsatisfies 2.3 2.0     -> 1      package vsatisfies 3.0 2.0 -> 0
    /// package vsatisfies 2.3 2.0-    -> 1      package vsatisfies 2.3 2.0-2.2 -> 0
    /// package require widget 2.0     -> 2.3
    /// ```
    #[test]
    fn resolve_picks_the_highest_release_satisfying_the_constraint() {
        crate::install_surfaces();
        let td = TempDir::new("vsat");
        let root = td.path();
        for (dir, ver, file) in [("v1", "1.5", "widget15.tcl"), ("v2", "2.3", "widget23.tcl")] {
            let pkg_dir = root.join(dir);
            write(&pkg_dir.join(file), "proc widget::init {} {}\n");
            write(
                &pkg_dir.join("pkgIndex.tcl"),
                &format!("package ifneeded widget {ver} [list source [file join $dir {file}]]\n"),
            );
        }
        let mut resolver = PackageResolver::new();
        resolver.scan_path(root);

        // TP: `2.0` means [2.0, 3) — 2.3 satisfies it, 1.5 does not.
        assert_eq!(
            resolver.resolve("widget", Some("2.0")),
            vec![root.join("v2").join("widget23.tcl")],
            "`package require widget 2.0` loads 2.3 in real tclsh",
        );
        // A constraint only 1.5 satisfies picks 1.5, whichever was scanned first.
        assert_eq!(
            resolver.resolve("widget", Some("1.0")),
            vec![root.join("v1").join("widget15.tcl")],
        );
        // Open-ended and ranged forms.
        assert_eq!(
            resolver.resolve("widget", Some("2.0-")),
            vec![root.join("v2").join("widget23.tcl")],
        );
        assert!(
            resolver.resolve("widget", Some("2.0-2.2")).is_empty(),
            "`2.0-2.2` excludes its upper bound, so neither release satisfies it",
        );
        // TN: a constraint no release satisfies resolves to nothing — never a
        // silent fallback to the first provider.
        assert_eq!(
            resolver.resolve("widget", Some("9.9")),
            [] as [std::path::PathBuf; 0]
        );
        assert_eq!(
            resolver.resolve("widget", Some("3.0")),
            [] as [std::path::PathBuf; 0]
        );

        // An **unconstrained** require picks the highest, not the first
        // discovered — `package require widget` loads 2.3 on 8.6.14 and 9.0.4
        // alike, whichever order the two directories were scanned in.
        assert_eq!(
            resolver.resolve("widget", None),
            vec![root.join("v2").join("widget23.tcl")],
        );
    }

    /// `package require -exact NAME VERSION` selects **that** release or nothing.
    ///
    /// Oracle (`tclsh8.6` 8.6.14 / `tclsh9.0` 9.0.4, byte-identical; providers
    /// registered as `package ifneeded widget V …` and then required):
    ///
    /// ```text
    /// avail {1.5 2.3}     -exact widget 2.0  -> can't find package widget exactly 2.0
    /// avail {1.5 2.0 2.3} -exact widget 2.0  -> 2.0
    /// avail {1.5 2.0 2.3}         widget 2.0 -> 2.3      (the ranged reading)
    /// avail {2.0a1}       -exact widget 2.0  -> can't find package widget exactly 2.0
    /// avail {2.0a1}               widget 2.0 -> 2.0a1
    /// ```
    ///
    /// Parsing the flag and dropping it resolves the first row to 2.3 — a
    /// navigation jump into a release the script provably never loads.
    #[test]
    fn exact_require_selects_that_release_or_nothing() {
        crate::install_surfaces();
        let td = TempDir::new("exact");
        let root = td.path();
        for (dir, ver) in [("v1", "1.5"), ("v2", "2.0"), ("v3", "2.3"), ("v4", "2.0a1")] {
            let pkg_dir = root.join(dir);
            let file = format!("widget{dir}.tcl");
            write(&pkg_dir.join(&file), "proc widget::init {} {}\n");
            write(
                &pkg_dir.join("pkgIndex.tcl"),
                &format!("package ifneeded widget {ver} [list source [file join $dir {file}]]\n"),
            );
        }
        let impl_of = |dir: &str| vec![root.join(dir).join(format!("widget{dir}.tcl"))];

        let mut all = PackageResolver::new();
        all.scan_path(root);
        // TP — the exact release is present, so it is the one selected, where the
        // ranged reading of the same version would have taken 2.3.
        assert_eq!(
            all.resolve_require("widget", Some("2.0"), true, PackagePrefer::default()),
            impl_of("v2")
        );
        assert_eq!(
            all.resolve_require("widget", Some("2.0"), false, PackagePrefer::default()),
            impl_of("v3")
        );
        // TP — the trailing-zero spelling of the same release still satisfies
        // `-exact` (`package vcompare 2.0 2.0.0` is 0).
        assert_eq!(
            all.resolve_require("widget", Some("2.0.0"), true, PackagePrefer::default()),
            impl_of("v2"),
        );

        // FN guard — with 2.0 absent, `-exact 2.0` resolves *nothing* rather than
        // falling through to the next-highest release.
        let mut without_exact = PackageResolver::new();
        without_exact.scan_path(&root.join("v1"));
        without_exact.scan_path(&root.join("v3"));
        assert!(
            without_exact
                .resolve_require("widget", Some("2.0"), true, PackagePrefer::default())
                .is_empty(),
            "`-exact 2.0` must not resolve 2.3",
        );
        assert_eq!(
            without_exact.resolve_require("widget", Some("2.0"), false, PackagePrefer::default()),
            impl_of("v3"),
            "the ranged form still resolves 2.3, so the difference is the flag",
        );

        // FP guard — an alpha of the required release does not satisfy `-exact`,
        // though it does satisfy the ranged form.
        let mut alpha_only = PackageResolver::new();
        alpha_only.scan_path(&root.join("v4"));
        assert_eq!(
            alpha_only.resolve_require("widget", Some("2.0"), true, PackagePrefer::default()),
            [] as [std::path::PathBuf; 0],
        );
        assert_eq!(
            alpha_only.resolve_require("widget", Some("2.0"), false, PackagePrefer::default()),
            impl_of("v4"),
        );

        // TN — `-exact` with no version is `package require -exact NAME`, which
        // tclsh 8.4-9.1 reject with `wrong # args`, so nothing loads.
        assert_eq!(
            all.resolve_require("widget", None, true, PackagePrefer::default()),
            [] as [std::path::PathBuf; 0],
        );
    }

    /// An unconstrained require picks the highest **stable** release, which is
    /// `package prefer`'s default (`package prefer` answers `stable` on 8.6.14 and
    /// 9.0.4 with no `TCL_PKG_PREFER_LATEST` in the environment).
    ///
    /// Oracle: with 1.2 and 1.3b1 both on `auto_path`, `package require widget`
    /// loads **1.2**; `package prefer latest` first makes it load 1.3b1. With
    /// 1.3b1 the only provider, it loads 1.3b1 either way.
    #[test]
    fn unconstrained_require_prefers_the_highest_stable_release() {
        crate::install_surfaces();
        let td = TempDir::new("prefer");
        let root = td.path();
        for (dir, ver) in [("s", "1.2"), ("u", "1.3b1")] {
            let pkg_dir = root.join(dir);
            let file = format!("w{dir}.tcl");
            write(&pkg_dir.join(&file), "proc w {} {}\n");
            write(
                &pkg_dir.join("pkgIndex.tcl"),
                &format!("package ifneeded w {ver} [list source [file join $dir {file}]]\n"),
            );
        }
        let mut both = PackageResolver::new();
        both.scan_path(root);
        // TP — the prerelease is the numerically higher version but not the one
        // Tcl loads; picking `max` alone would have taken 1.3b1.
        assert_eq!(both.resolve("w", None), vec![root.join("s").join("ws.tcl")]);
        // …and a version constraint both satisfy resolves the same way.
        assert_eq!(
            both.resolve("w", Some("1.2")),
            vec![root.join("s").join("ws.tcl")],
        );

        // TN — with only the prerelease available there is nothing stable to
        // prefer, so it loads.
        let mut unstable_only = PackageResolver::new();
        unstable_only.scan_path(&root.join("u"));
        assert_eq!(
            unstable_only.resolve("w", None),
            vec![root.join("u").join("wu.tcl")],
        );
        assert_eq!(
            unstable_only.resolve("w", Some("1.2")),
            vec![root.join("u").join("wu.tcl")],
            "`package vsatisfies 1.3b1 1.2` is 1 — the prerelease is acceptable",
        );
    }

    /// `package prefer latest` flips the same corpus onto the prerelease.
    ///
    // tclsh-proof: tclsh8.6 (8.6.14), with both registered by hand —
    //   package ifneeded widget 1.2   {package provide widget 1.2}
    //   package ifneeded widget 1.3b1 {package provide widget 1.3b1}
    //   package require widget          → 1.2
    // and with `package prefer latest` evaluated first → 1.3b1.
    // `package prefer` itself answers `stable` by default, `latest` after the
    // raise, and a following `package prefer stable` returns `latest` with no
    // error — the latch never falls back.
    #[test]
    fn prefer_latest_selects_the_prerelease() {
        crate::install_surfaces();
        let td = TempDir::new("preferlatest");
        let root = td.path();
        for (dir, ver) in [("s", "1.2"), ("u", "1.3b1")] {
            let pkg_dir = root.join(dir);
            let file = format!("w{dir}.tcl");
            write(&pkg_dir.join(&file), "proc w {} {}\n");
            write(
                &pkg_dir.join("pkgIndex.tcl"),
                &format!("package ifneeded w {ver} [list source [file join $dir {file}]]\n"),
            );
        }
        let mut both = PackageResolver::new();
        both.scan_path(root);
        // A concrete Tcl 8.6 entry selects the prerelease after the raise.
        assert_eq!(
            both.resolve_require_for_profile(
                "w",
                &[],
                false,
                PackagePrefer::Latest,
                tcl_dialect::DialectProfile::find("tcl8.6")
            ),
            vec![root.join("u").join("wu.tcl")],
        );
        // FP guard — the default is untouched.
        assert_eq!(
            both.resolve_require_for_profile(
                "w",
                &[],
                false,
                PackagePrefer::Stable,
                tcl_dialect::DialectProfile::find("tcl8.6")
            ),
            vec![root.join("s").join("ws.tcl")],
        );
        // TN — with no prerelease in the acceptable set the mode changes nothing.
        let mut stable_only = PackageResolver::new();
        stable_only.scan_path(&root.join("s"));
        assert_eq!(
            stable_only.resolve_require("w", None, false, PackagePrefer::Latest),
            stable_only.resolve_require("w", None, false, PackagePrefer::Stable),
        );
    }

    /// `package_prefer_at` reads the document's own raise, ordered against the
    /// `package require` that asks.
    #[test]
    fn package_prefer_state_is_ordered_against_the_require() {
        use tcl_compiler::analyser::Analyser;
        crate::install_surfaces();
        let analyse = |src: &str| Analyser::new().analyse(src, "tcl");
        let at = |src: &str, needle: &str| {
            u32::try_from(src.find(needle).expect("needle")).expect("offset fits")
        };

        // TP — a raise above the require is in effect.
        let src = "package prefer latest\npackage require w\n";
        let analysis = analyse(src);
        assert_eq!(
            tcl_lsp_core::package_resolver::package_prefer_at(
                &analysis,
                at(src, "package require"),
                PackagePrefer::Stable
            ),
            PackagePrefer::Latest,
        );

        // FP guard — a raise written *below* a top-level require has not run yet.
        let src = "package require w\npackage prefer latest\n";
        let analysis = analyse(src);
        assert_eq!(
            tcl_lsp_core::package_resolver::package_prefer_at(
                &analysis,
                at(src, "package require"),
                PackagePrefer::Stable
            ),
            PackagePrefer::Stable,
        );

        // TP — …but a require inside a proc body *does* see a raise written
        // later at load level, because the whole file loads before any body runs
        // (the `in_effect` rule the import family already shares).
        let src = "proc load {} {\n    package require w\n}\npackage prefer latest\n";
        let analysis = analyse(src);
        assert_eq!(
            tcl_lsp_core::package_resolver::package_prefer_at(
                &analysis,
                at(src, "    package require"),
                PackagePrefer::Stable
            ),
            PackagePrefer::Latest,
        );

        // FP guard — a conditional raise is not taken as a fact.
        let src = "if {$::tcl_platform(platform) eq \"unix\"} {\n    package prefer latest\n}\npackage require w\n";
        let analysis = analyse(src);
        assert_eq!(
            tcl_lsp_core::package_resolver::package_prefer_at(
                &analysis,
                at(src, "package require"),
                PackagePrefer::Stable
            ),
            PackagePrefer::Stable,
        );

        // TN — `package prefer stable` and the query form change nothing; a
        // dynamic mode word is skipped rather than guessed at.
        for src in [
            "package prefer stable\npackage require w\n",
            "package prefer\npackage require w\n",
            "package prefer $mode\npackage require w\n",
        ] {
            let analysis = analyse(src);
            assert_eq!(
                tcl_lsp_core::package_resolver::package_prefer_at(
                    &analysis,
                    at(src, "package require"),
                    PackagePrefer::Stable
                ),
                PackagePrefer::Stable,
                "{src}",
            );
        }
    }

    /// The interpreter's **starting** mode is an input, not
    /// a constant.  `TCL_PKG_PREFER_LATEST` in the environment (and, on 9.0+, an
    /// unstable build of Tcl itself) makes `latest` the default, which no reading
    /// of the source tree can discover; the workspace setting carries it.
    ///
    /// The latch is monotone, so a `latest` default is the answer at every
    /// position — including above a raise, and including a document whose only
    /// `package prefer` is a conditional one the gate otherwise ignores.
    #[test]
    fn a_latest_default_holds_at_every_position() {
        use tcl_compiler::analyser::Analyser;
        crate::install_surfaces();
        let analyse = |src: &str| Analyser::new().analyse(src, "tcl");
        let at = |src: &str, needle: &str| {
            u32::try_from(src.find(needle).expect("needle")).expect("offset fits")
        };
        for src in [
            "package require w\npackage prefer latest\n",
            "package prefer stable\npackage require w\n",
            "if {$::c} {\n    package prefer latest\n}\npackage require w\n",
        ] {
            let analysis = analyse(src);
            assert_eq!(
                tcl_lsp_core::package_resolver::package_prefer_at(
                    &analysis,
                    at(src, "package require"),
                    PackagePrefer::Latest,
                ),
                PackagePrefer::Latest,
                "{src}",
            );
        }
        // TN control: the same documents answer `Stable` under the ordinary
        // default — the parameter is the only thing that changed.
        let src = "package require w\npackage prefer latest\n";
        let analysis = analyse(src);
        assert_eq!(
            tcl_lsp_core::package_resolver::package_prefer_at(
                &analysis,
                at(src, "package require"),
                PackagePrefer::Stable,
            ),
            PackagePrefer::Stable,
        );
    }

    /// Two providers whose versions compare **equal** both contribute their
    /// files.
    ///
    // tclsh-proof: tclsh8.6 (8.6.14) —
    //   package ifneeded w 1.0   {puts A}
    //   package ifneeded w 1.0.0 {puts B}
    //   package versions w   → 1.0        (one entry, the *first* version string)
    //   package ifneeded w 1.0 → puts B   (the *last* script)
    // The registration order is `glob` order, i.e. filesystem order, so which
    // script survives is machine-dependent and cannot be pinned.
    #[test]
    fn equal_comparing_providers_all_contribute_their_files() {
        crate::install_surfaces();
        let td = TempDir::new("dupe");
        let root = td.path();
        for (dir, ver) in [("a", "1.0"), ("b", "1.0.0"), ("c", "0.9")] {
            let pkg_dir = root.join(dir);
            let file = format!("w{dir}.tcl");
            write(&pkg_dir.join(&file), "proc w {} {}\n");
            write(
                &pkg_dir.join("pkgIndex.tcl"),
                &format!("package ifneeded w {ver} [list source [file join $dir {file}]]\n"),
            );
        }
        let mut resolver = PackageResolver::new();
        resolver.scan_path(root);
        // TP — `1.0` and `1.0.0` are one release to `package vcompare`, so both
        // copies are indexed; discovery order (sorted by directory name) puts the
        // one whose version string C Tcl keeps first.
        assert_eq!(
            resolver.resolve("w", None),
            vec![root.join("a").join("wa.tcl"), root.join("b").join("wb.tcl"),],
        );
        // FP guard — a *lower* release is not dragged in with them.
        assert_eq!(
            resolver
                .select_provider("w", None, false, PackagePrefer::default())
                .map(|i| i.version.as_str()),
            Some("1.0"),
        );
        // FP guard — a constraint that only the lower release satisfies still
        // answers just that one.
        assert_eq!(
            resolver.resolve_require("w", Some("0.9"), true, PackagePrefer::default()),
            vec![root.join("c").join("wc.tcl")],
        );
    }

    /// `select_provider` reports the whole chosen declaration, not just its files
    /// — the version actually selected and the `pkgIndex.tcl` that declared it.
    #[test]
    fn select_provider_reports_the_chosen_declaration() {
        crate::install_surfaces();
        let td = TempDir::new("chosen");
        let root = td.path();
        for (dir, ver) in [("a", "1.5"), ("b", "2.3")] {
            let pkg_dir = root.join(dir);
            write(&pkg_dir.join("impl.tcl"), "proc p {} {}\n");
            write(
                &pkg_dir.join("pkgIndex.tcl"),
                &format!("package ifneeded p {ver} [list source [file join $dir impl.tcl]]\n"),
            );
        }
        let mut resolver = PackageResolver::new();
        resolver.scan_path(root);
        let chosen = resolver
            .select_provider("p", None, false, PackagePrefer::default())
            .expect("a provider");
        assert_eq!(chosen.version, "2.3");
        assert_eq!(chosen.pkg_index_path, root.join("b").join("pkgIndex.tcl"));
        // TN — nothing acceptable, and an unknown package, both answer `None`.
        assert!(
            resolver
                .select_provider("p", Some("9.9"), false, PackagePrefer::default())
                .is_none()
        );
        assert!(
            resolver
                .select_provider("absent", None, false, PackagePrefer::default())
                .is_none()
        );
    }

    #[test]
    fn resolver_auto_command_uses_auto_qualify_candidates() {
        crate::install_surfaces();
        let td = TempDir::new("autocmd");
        let dir = td.path();
        write(&dir.join("h.tcl"), "proc ::http::geturl {u} {}\n");
        write(
            &dir.join("tclIndex"),
            "# Tcl autoload index file, version 2.0\n\
         set auto_index(::http::geturl) [list source [file join $dir h.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(dir);
        // `geturl` used inside namespace `::http` qualifies to `::http::geturl`.
        assert_eq!(
            resolver.resolve_auto_command("geturl", "::http"),
            vec![dir.join("h.tcl")]
        );
        // A bare global `nope` resolves to nothing.
        assert_eq!(
            resolver.resolve_auto_command("nope", "::"),
            [] as [std::path::PathBuf; 0]
        );
    }

    #[test]
    fn resolver_autoload_keys_preserve_unicode_through_colon_normalisation() {
        crate::install_surfaces();
        let td = TempDir::new("unicode-autoload");
        let dir = td.path();
        write(&dir.join("impl.tcl"), "proc ::工具::café {} {}\n");
        write(
            &dir.join("tclIndex"),
            "# Tcl autoload index file, version 2.0\n\
         set auto_index(::工具::café) [list source [file join $dir impl.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(dir);
        for (command, namespace) in [
            ("café", "::工具"),
            ("工具::::café", "::"),
            (":::工具::::café", "::ignored"),
        ] {
            assert_eq!(
                resolver.resolve_auto_command(command, namespace),
                vec![dir.join("impl.tcl")],
                "{command:?}/{namespace:?}"
            );
        }
    }

    #[test]
    fn package_requires_in_collects_require_and_provide_names() {
        crate::install_surfaces();
        let content = "package require Tk\n\
                   package require -exact Tcl 8.6\n\
                   package provide myTkPackage 1.0\n\
                   package require $dynamic\n\
                   set x 1\n";
        let mut names = package_requires_in(content);
        names.sort();
        assert_eq!(names, vec!["Tcl", "Tk", "myTkPackage"]);
    }

    #[test]
    fn transitive_closure_pulls_in_tk_through_a_wrapper_package() {
        crate::install_surfaces();
        // `package require myTkPackage`, whose
        // implementation does `package require Tk`, makes Tk transitively
        // available — exactly what C Tcl's ifneeded script would do.
        let td = TempDir::new("trans");
        let pkg_dir = td.path().join("mytk1.0");
        write(
            &pkg_dir.join("mytk.tcl"),
            "package provide myTkPackage 1.0\npackage require Tk\nproc mytk::go {} {}\n",
        );
        write(
            &pkg_dir.join("pkgIndex.tcl"),
            "package ifneeded myTkPackage 1.0 [list source [file join $dir mytk.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(td.path());

        let available = resolver.transitive_available_packages(&["myTkPackage".to_owned()], &|p| {
            std::fs::read_to_string(p).ok()
        });
        assert!(available.contains("myTkPackage"));
        assert!(
            available.contains("Tk"),
            "Tk must be transitively available: {available:?}"
        );

        // A package that does NOT pull in Tk leaves Tk unavailable.
        let other = td.path().join("plain1.0");
        write(
            &other.join("plain.tcl"),
            "package provide plain 1.0\nproc p {} {}\n",
        );
        write(
            &other.join("pkgIndex.tcl"),
            "package ifneeded plain 1.0 [list source [file join $dir plain.tcl]]\n",
        );
        let mut resolver2 = PackageResolver::new();
        resolver2.scan_path(td.path());
        let avail2 = resolver2.transitive_available_packages(&["plain".to_owned()], &|p| {
            std::fs::read_to_string(p).ok()
        });
        assert!(avail2.contains("plain"));
        assert!(
            !avail2.contains("Tk"),
            "plain must not provide Tk: {avail2:?}"
        );
    }

    /// Two providers declaring versions that compare *equal*: the first scanned
    /// is the selected declaration, deterministically — while the *files* are the
    /// union of both (see [`PackageResolver::resolve_require`]'s doc).
    ///
    /// Real Tcl collapses them into one `package ifneeded` entry — first
    /// registration's version string, last registration's script — and the
    /// registration order is `glob` order, i.e. filesystem order, which differs
    /// per machine (verified: on this container `glob -directory … -join *
    /// pkgIndex.tcl` returned `b` before `a`). There is no stable oracle for
    /// *which script survives*, so navigation reads both copies rather than
    /// betting; the deterministic half — which declaration is "the" one, and so
    /// which version string is reported — stays discovery order, sorted by name.
    #[test]
    fn resolver_first_provider_wins() {
        crate::install_surfaces();
        // Two providers of the same package: the first scanned keeps the head.
        let td = TempDir::new("dup");
        let first = td.path().join("a");
        let second = td.path().join("b");
        write(&first.join("dup.tcl"), "proc dup {} {}\n");
        write(
            &first.join("pkgIndex.tcl"),
            "package ifneeded dup 1.0 [list source [file join $dir dup.tcl]]\n",
        );
        write(&second.join("dup.tcl"), "proc dup {} {}\n");
        write(
            &second.join("pkgIndex.tcl"),
            "package ifneeded dup 1.0 [list source [file join $dir dup.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(&first);
        resolver.scan_path(&second);
        assert_eq!(
            resolver
                .select_provider("dup", None, false, PackagePrefer::default())
                .map(|i| i.pkg_index_path.clone()),
            Some(first.join("pkgIndex.tcl")),
            "the first-scanned declaration is the one C Tcl reports the version of",
        );
        assert_eq!(
            resolver.resolve("dup", None),
            vec![first.join("dup.tcl"), second.join("dup.tcl")],
            "…and both copies are indexed, because which script survives is a \
         filesystem-order fact",
        );
    }

    // `auto_loads_command` — the W123 "command defined in library path" oracle.
    // A library that ships a `tclIndex` makes its procs auto-loadable
    // by bare name with no `package require`, the Rbc_* / BLT idiom.
    // These pin the TP / FP / TN / FN arms of that resolvability check.

    /// TN control — the resolvability oracle answers *yes* for a command the scanned
    /// `tclIndex` genuinely provides, so the W123 that would fire on it is a true
    /// negative (correctly not flagged).
    #[test]
    fn auto_loads_command_true_for_tclindex_global_proc() {
        crate::install_surfaces();
        let td = TempDir::new("autoloads-tn");
        let dir = td.path();
        // A BLT/Rbc-style library dir: a global proc registered by an auto_mkindex
        // `tclIndex` (global names stored without a leading `::`, per auto_qualify).
        write(&dir.join("graph.tcl"), "proc Rbc_ActiveLegend {graph} {}\n");
        write(
            &dir.join("tclIndex"),
            "# Tcl autoload index file, version 2.0\n\
         set auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(dir);
        assert!(
            resolver.auto_loads_command("Rbc_ActiveLegend", "::"),
            "a global proc in a scanned tclIndex must be reported auto-loadable"
        );
    }

    /// TP control — a genuinely-unknown command (no index maps it) must *not* be
    /// reported resolvable, so its W123 correctly stands (a true positive).
    #[test]
    fn auto_loads_command_false_for_unknown_name() {
        crate::install_surfaces();
        let td = TempDir::new("autoloads-tp");
        let dir = td.path();
        write(&dir.join("graph.tcl"), "proc Rbc_ActiveLegend {graph} {}\n");
        write(
            &dir.join("tclIndex"),
            "# Tcl autoload index file, version 2.0\n\
         set auto_index(Rbc_ActiveLegend) [list source [file join $dir graph.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(dir);
        // A typo of the real command is not in the index → not resolvable.
        assert!(
            !resolver.auto_loads_command("Rbc_ActveLegend", "::"),
            "a name no tclIndex declares must not be reported auto-loadable"
        );
        // An empty resolver knows nothing.
        assert!(!PackageResolver::new().auto_loads_command("Rbc_ActiveLegend", "::"));
    }

    /// A namespaced auto-load key resolves for a bare call inside that namespace but
    /// not for the same tail in the global namespace — the `auto_qualify` candidate
    /// order is honoured, not a blanket tail match.
    #[test]
    fn auto_loads_command_respects_namespace_qualification() {
        crate::install_surfaces();
        let td = TempDir::new("autoloads-ns");
        let dir = td.path();
        write(&dir.join("h.tcl"), "proc ::http::geturl {u} {}\n");
        write(
            &dir.join("tclIndex"),
            "# Tcl autoload index file, version 2.0\n\
         set auto_index(::http::geturl) [list source [file join $dir h.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(dir);
        assert!(resolver.auto_loads_command("geturl", "::http"));
        assert!(!resolver.auto_loads_command("geturl", "::"));
    }

    // `package_defined_commands` — the secondary W123 oracle for a `pkgIndex`-only
    // package (no `tclIndex`) whose implementation source files define the command.
    // The extractor is injected; here a stub stands in for the analyser.

    #[test]
    fn package_defined_commands_unions_available_package_sources() {
        crate::install_surfaces();
        let td = TempDir::new("pkgcmds");
        let dir = td.path();
        write(&dir.join("mylib.tcl"), "proc mylib::draw {} {}\n");
        write(
            &dir.join("pkgIndex.tcl"),
            "package ifneeded mylib 1.0 [list source [file join $dir mylib.tcl]]\n",
        );
        let mut resolver = PackageResolver::new();
        resolver.scan_path(dir);
        // Stub extractor: report the tail `draw` for the resolved implementation
        // file (standing in for the registry-driven analyser extraction).
        let extract = |path: &Path| -> Vec<String> {
            if path.file_name().and_then(|n| n.to_str()) == Some("mylib.tcl") {
                vec!["draw".to_owned()]
            } else {
                Vec::new()
            }
        };
        let cmds = resolver.package_defined_commands(&["mylib".to_owned()], None, &extract);
        assert!(
            cmds.contains("draw"),
            "available package's command surfaced"
        );
        // A package the paths don't know contributes nothing (no source files).
        let none = resolver.package_defined_commands(&["absent".to_owned()], None, &extract);
        assert!(none.is_empty());
        // No available packages ⇒ empty, extractor never consulted.
        let empty = resolver.package_defined_commands(&[], None, &extract);
        assert!(empty.is_empty());
    }

    #[test]
    fn requirement_candidates_respect_release_and_keep_unpinned_alternatives() {
        crate::install_surfaces();
        let mut resolver = PackageResolver::new();
        for version in ["1.0", "2.0b1"] {
            resolver.add_pkg_index(vec![PackageInfo {
                name: "p".to_owned(),
                version: version.to_owned(),
                source_files: vec![PathBuf::from(format!("/{version}.tcl"))],
                pkg_index_path: PathBuf::from("/pkgIndex.tcl"),
                conditions: reachability::Conditions::default(),
            }]);
        }
        let legacy = resolver.candidate_providers_for_require(
            "p",
            &[],
            false,
            PackagePrefer::Latest,
            Some(tcl_dialect::TclVersion::V8_4),
        );
        assert_eq!(
            legacy
                .iter()
                .map(|info| info.version.as_str())
                .collect::<Vec<_>>(),
            ["1.0"]
        );
        let modern = resolver.candidate_providers_for_require(
            "p",
            &[],
            false,
            PackagePrefer::Latest,
            Some(tcl_dialect::TclVersion::V8_5),
        );
        assert_eq!(
            modern
                .iter()
                .map(|info| info.version.as_str())
                .collect::<Vec<_>>(),
            ["2.0b1"]
        );
        let unpinned =
            resolver.candidate_providers_for_require("p", &[], false, PackagePrefer::Latest, None);
        assert_eq!(unpinned.len(), 2);
        assert_eq!(
            resolver.candidate_providers_for_require(
                "p",
                &["1", "2"],
                false,
                PackagePrefer::Latest,
                Some(tcl_dialect::TclVersion::V8_4)
            ),
            [] as [&tcl_lsp_core::package_resolver::PackageInfo; 0]
        );
    }

    #[test]
    fn package_reference_names_use_original_values_and_selected_source_ordinals() {
        crate::install_surfaces();
        let source = r#"package require {space name}
package require -exact {::literal$[name]} 1.0
package provide {brace{data}} 2.0
package require "quote\"data"
package require \u0064ecoded
package provide QUERY_ONLY
package require $dynamic
package require [list computed]
package require {*}{expanded}
set fake {package require INERT}
"#;
        assert_eq!(
            package_requires_in(source),
            [
                "space name",
                "::literal$[name]",
                "brace{data}",
                "quote\"data",
                "decoded"
            ]
        );
        assert_eq!(
            package_requires_in("package require {unterminated"),
            [] as [std::string::String; 0]
        );
        assert_eq!(
            package_requires_in("package require literal\0opaque"),
            [] as [std::string::String; 0]
        );
    }

    #[test]
    fn package_registration_names_and_versions_use_original_values_and_selected_roles() {
        crate::install_surfaces();
        let directory = Path::new("/library");
        let index = directory.join("pkgIndex.tcl");
        let source = r#"
"package" {ifneeded} { p } {1.0} {source first.tcl}
package ifneeded {$literal} \u0032.0 {source second.tcl}
package ifneeded {quoted"name} 3.0 {source third.tcl}
package ifneeded {} 4.0 {source empty.tcl}
package ifneeded nested {{5.0}} {source bad.tcl}
package ifneeded $dynamic 6.0 {source bad.tcl}
package ifneeded dynamic_version $version {source bad.tcl}
package ifneeded expanded {*}$names 7.0 {source bad.tcl}
package ifneeded query 8.0
"#;
        let entries = parse_pkg_index(source, directory, &index, &|_| true, &|_| Vec::new());
        assert_eq!(
            entries
                .iter()
                .map(|entry| (entry.name.as_str(), entry.version.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (" p ", "1.0"),
                ("$literal", "2.0"),
                ("quoted\"name", "3.0"),
                ("", "4.0")
            ]
        );
        assert_eq!(entries[0].source_files, vec![directory.join("first.tcl")]);
        assert_eq!(entries[1].source_files, vec![directory.join("second.tcl")]);
        assert!(
            entries
                .iter()
                .all(|entry| entry.conditions.is_unconditional())
        );

        let malformed = "package ifneeded p 1.0 {source p.tcl";
        assert_eq!(
            parse_pkg_index(malformed, directory, &index, &always_exists, &no_tcl_files),
            [] as [tcl_lsp_core::package_resolver::PackageInfo; 0]
        );
    }

    #[test]
    fn retained_registration_transport_keeps_nested_survey_source_and_body_ordinals() {
        crate::install_surfaces();
        let source = "if {1} {package ifneeded { nested } 2.0 {source nested.tcl}}";
        let directory = Path::new("/transport");
        let entries = parse_pkg_index(
            source,
            directory,
            &directory.join("pkgIndex.tcl"),
            &always_exists,
            &no_tcl_files,
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, " nested ");
        assert_eq!(entries[0].version, "2.0");
        assert_eq!(entries[0].source_files, vec![directory.join("nested.tcl")]);
    }

    #[test]
    fn logical_source_command_coordinate_selects_tcl_index_without_name_roundtrip() {
        crate::install_surfaces();
        let mut resolver = PackageResolver::default();
        let first = PathBuf::from("/library/first.tcl");
        resolver.add_tcl_index(vec![AutoIndexEntry {
            proc_name: "::widgets::render".to_owned(),
            source_file: first.clone(),
        }]);

        let requested = tcl_core_types::ByteCommandSlot::new(
            tcl_core_types::ByteNamespacePath::from_segments(["widgets"]),
            tcl_core_types::NameBytes::from("render"),
        );
        assert_eq!(
            resolver.resolve_logical_auto_command(&requested),
            vec![first]
        );
        let unrelated = tcl_core_types::ByteCommandSlot::new(
            tcl_core_types::ByteNamespacePath::from_segments(["widgets"]),
            tcl_core_types::NameBytes::from("other"),
        );
        assert_eq!(
            resolver.resolve_logical_auto_command(&unrelated),
            [] as [std::path::PathBuf; 0]
        );
    }
}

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

mod authored_reachability {
    use tcl_dialect::TclVersion;
    use tcl_lsp_core::package_resolver::reachability::{Availability, scan, scan_with_config};

    /// `(package name, availability)` for each declaration `content` yields,
    /// evaluated for `target`.
    fn availabilities(content: &str, target: Option<TclVersion>) -> Vec<(String, Availability)> {
        let registry = tcl_registry::model::ingress::static_context_for("tcl").commands();
        let mut out = Vec::new();
        scan(content, registry, &mut |reached| {
            let name = tcl_lexer::SourceMap::new(reached.text)
                .token_text(reached.words[2][0])
                .to_owned();
            out.push((name, reached.conditions.availability(target)));
        });
        out
    }

    /// The availability of the single declaration `content` yields.
    fn only(content: &str, target: Option<TclVersion>) -> Availability {
        let found = availabilities(content, target);
        assert_eq!(found.len(), 1, "expected one declaration, got {found:?}");
        found[0].1
    }

    const V86: Option<TclVersion> = Some(TclVersion::V8_6);
    const V90: Option<TclVersion> = Some(TclVersion::V9_0);

    /// The unguarded index file — by far the commonest shape — is unconditional
    /// on every release.
    #[test]
    fn an_unguarded_declaration_is_available_everywhere() {
        crate::install_surfaces();
        let src = "package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(src, V86), Availability::Available);
        assert_eq!(only(src, V90), Availability::Available);
        assert_eq!(only(src, None), Availability::Available);
    }

    /// Shrunk from tcllib's `modules/try/pkgIndex.tcl` `file::home` gate.
    ///
    /// Oracle: `tclsh9.0` → `package require mypkg` fails ("can't find package
    /// mypkg"); `tclsh8.6` → it loads and returns 1.0.
    #[test]
    fn a_vsatisfies_early_return_gates_the_declaration_1017() {
        crate::install_surfaces();
        let src = "if {[package vsatisfies [package provide Tcl] 9-]} { return }\n\
               package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(src, V90), Availability::Unavailable);
        assert_eq!(only(src, V86), Availability::Available);
        // With no known target release the guard cannot be decided either way.
        assert_eq!(only(src, None), Availability::Conditional);
    }

    /// The real tcllib head guard — a *negated* test with two requirements.
    ///
    /// Oracle: `package vsatisfies [package provide Tcl] 8.5 9` is 1 on both
    /// 8.6.14 and 9.0.4, so the `return` never fires on either and the package
    /// loads. On 8.4.20 the two-requirement query raises `wrong # args`, so the
    /// index is abandoned and the package does not load.
    #[test]
    fn the_tcllib_head_guard_admits_both_supported_releases() {
        crate::install_surfaces();
        let src = "if {![package vsatisfies [package provide Tcl] 8.5 9]} {return}\n\
               package ifneeded log 1.5 [list source [file join $dir log.tcl]]\n";
        assert_eq!(only(src, V86), Availability::Available);
        assert_eq!(only(src, V90), Availability::Available);
        assert_eq!(only(src, Some(TclVersion::V8_4)), Availability::Unavailable);
    }

    /// Tcl 8.4's `package vsatisfies` compares exactly one requirement (the
    /// Registry's per-release form). A longer list raises before it is read, so
    /// on 8.4 nothing the guard gates registers, in either sense — even where
    /// the first requirement alone would be satisfied.
    ///
    /// Oracle (`tclsh8.4.20`): "error reading package index file …: wrong # args:
    /// should be "package vsatisfies version1 version2"", then `package require`
    /// of `b1pkg`, `thenpkg` and `elsepkg` each fails with "can't find package".
    /// `tclsh8.5.19` / `8.6.18` load `b1pkg` and `thenpkg`; `tclsh9.0.4` loads
    /// only `elsepkg`.
    #[test]
    fn a_multi_requirement_vsatisfies_raises_on_tcl_8_4() {
        crate::install_surfaces();
        let v84 = Some(TclVersion::V8_4);
        let early = "if {![package vsatisfies [package provide Tcl] 8.4 8.5]} {return}\n\
                 package ifneeded b1pkg 1.0 [list package provide b1pkg 1.0]\n";
        assert_eq!(only(early, v84), Availability::Unavailable);
        assert_eq!(only(early, Some(TclVersion::V8_5)), Availability::Available);
        assert_eq!(only(early, V86), Availability::Available);
        assert_eq!(only(early, V90), Availability::Unavailable);
        let branch = "if {[package vsatisfies [package provide Tcl] 8.4 8.5]} {\n\
                  \x20   package ifneeded thenpkg 1.0 [list package provide thenpkg 1.0]\n\
                  } else {\n\
                  \x20   package ifneeded elsepkg 1.0 [list package provide elsepkg 1.0]\n\
                  }\n";
        for (target, then, otherwise) in [
            (v84, Availability::Unavailable, Availability::Unavailable),
            (V86, Availability::Available, Availability::Unavailable),
            (V90, Availability::Unavailable, Availability::Available),
        ] {
            assert_eq!(
                availabilities(branch, target),
                vec![
                    ("thenpkg".to_owned(), then),
                    ("elsepkg".to_owned(), otherwise),
                ],
                "{target:?}",
            );
        }
    }

    /// The trivial control: unreachable under *every* release,
    /// with no version reasoning involved at all.
    #[test]
    fn a_constant_true_early_return_gates_the_declaration_1017() {
        crate::install_surfaces();
        for src in [
            "if {1} { return }\npackage ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
            "if {true} {return}\npackage ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
            "return\npackage ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
        ] {
            assert!(
                availabilities(src, V90).is_empty(),
                "nothing after an unconditional return is reachable: {src}",
            );
        }
    }

    /// The negative control: a declaration nested in a constant-false branch
    /// never registers.  The scan descends into branches, so it is *seen* and
    /// reported unavailable rather than being invisible by accident.
    #[test]
    fn a_constant_false_branch_never_registers_1017() {
        crate::install_surfaces();
        let src =
            "if {0} {\n  package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n}\n";
        assert_eq!(only(src, V90), Availability::Unavailable);
        assert_eq!(only(src, V86), Availability::Unavailable);
    }

    /// The TEA idiom that picks a Tcl-8 or Tcl-9 build.  Both
    /// arms declare the package, so it is available on both releases — the
    /// over-flagging direction of the same mechanism.
    ///
    /// Oracle: `tclsh8.6` and `tclsh9.0` both load the package and run its
    /// command.
    #[test]
    fn both_arms_of_a_tea_version_branch_declare_the_package_923_idx42() {
        crate::install_surfaces();
        let src = "if {[package vsatisfies [package provide Tcl] 9.0-]} {\n\
               \x20   package ifneeded tclopt 0.4 [list source [file join $dir tclopt.tcl]]\n\
               } else {\n\
               \x20   package ifneeded tclopt 0.4 [list source [file join $dir tclopt.tcl]]\n\
               }\n";
        for target in [V86, V90] {
            let found = availabilities(src, target);
            assert_eq!(found.len(), 2, "both arms are scanned: {found:?}");
            assert!(
                found
                    .iter()
                    .any(|(_, availability)| *availability == Availability::Available),
                "one arm must be the taken one for {target:?}: {found:?}",
            );
            assert!(
                found
                    .iter()
                    .any(|(_, availability)| *availability == Availability::Unavailable),
                "…and the other the untaken one: {found:?}",
            );
        }
    }

    /// The whole `modules/try/pkgIndex.tcl` from tcllib 2.0, verbatim: two guards
    /// in sequence, the second wrapping a `package provide` beside its `return`.
    ///
    /// Oracle (`tclsh8.6`): `try`, `throw`, and `file::home` all load.
    /// Oracle (`tclsh9.0`): `try` and `throw` load; `file::home` is provided by
    /// the guard's own `package provide`, so `fhome.tcl` is never sourced.
    #[test]
    fn the_real_tcllib_try_index_resolves_per_release() {
        crate::install_surfaces();
        let src = "if {![package vsatisfies [package provide Tcl] 8.5 9]} {\n\
               \x20   return\n\
               }\n\
               package ifneeded try   1.1 [list source [file join $dir try.tcl]]\n\
               package ifneeded throw 1.1 [list source [file join $dir throw.tcl]]\n\
               if {[package vsatisfies [package provide Tcl] 9-]} {\n\
               \x20   package provide file::home 1\n\
               \x20   return\n\
               }\n\
               package ifneeded file::home 1 [list source [file join $dir fhome.tcl]]\n";

        let on_86 = availabilities(src, V86);
        assert_eq!(
            on_86,
            vec![
                ("try".to_owned(), Availability::Available),
                ("throw".to_owned(), Availability::Available),
                ("file::home".to_owned(), Availability::Available),
            ],
        );

        let on_90 = availabilities(src, V90);
        assert_eq!(
            on_90,
            vec![
                ("try".to_owned(), Availability::Available),
                ("throw".to_owned(), Availability::Available),
                ("file::home".to_owned(), Availability::Unavailable),
            ],
        );
    }

    /// A guard this scan does not model must leave the declaration *conditional*,
    /// never decided.  These are the documented limits, pinned so a future change
    /// that starts guessing is caught.
    #[test]
    fn an_unmodelled_guard_leaves_the_declaration_conditional() {
        crate::install_surfaces();
        for src in [
            // A platform test, not a version test.
            "if {$::tcl_platform(platform) eq \"windows\"} { return }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
            // A filesystem probe.
            "if {![file exists [file join $dir mypkg.tcl]]} { return }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
            // A compound expression over two version tests.
            "if {[package vsatisfies [package provide Tcl] 9-] && $::force} { return }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
            // `vsatisfies` over a package that is not Tcl says nothing about the
            // Tcl release.
            "if {[package vsatisfies [package provide Tk] 9-]} { return }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
            // A loop body: a `return` inside one is never treated as certain.
            "foreach v {8 9} { if {$v} { return } }\n\
         package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n",
        ] {
            assert_eq!(
                only(src, V90),
                Availability::Conditional,
                "must abstain, not decide: {src}",
            );
        }
    }

    /// `error` / `throw` / `exit` end the script exactly as `return` does —
    /// `tclPkgUnknown` sources each index inside a `catch`, so a raise stops
    /// registration.  Recognised from the registry's `TERMINATES_BLOCK` trait,
    /// so this needs no per-command list here.
    #[test]
    fn any_registry_terminator_ends_the_index() {
        crate::install_surfaces();
        for terminator in ["return", "error boom", "exit 1"] {
            let src = format!(
                "if {{[package vsatisfies [package provide Tcl] 9-]}} {{ {terminator} }}\n\
             package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n"
            );
            assert_eq!(only(&src, V90), Availability::Unavailable, "{terminator}");
            assert_eq!(only(&src, V86), Availability::Available, "{terminator}");
        }
    }

    /// A guard body that does something *other* than terminate leaves everything
    /// after it unconditional — the guard selects behaviour, not reachability.
    #[test]
    fn a_non_terminating_guard_body_does_not_gate_what_follows() {
        crate::install_surfaces();
        let src = "if {[package vsatisfies [package provide Tcl] 9-]} { set extra 1 }\n\
               package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(src, V90), Availability::Available);
        assert_eq!(only(src, V86), Availability::Available);
    }

    /// An `elseif` chain: each arm's condition is read, and an arm is reached only
    /// when every earlier one tested false.
    #[test]
    fn an_elseif_chain_selects_one_arm_per_release() {
        crate::install_surfaces();
        let src = "if {[package vsatisfies [package provide Tcl] 9-]} {\n\
               \x20   package ifneeded mypkg 2.0 [list source [file join $dir new.tcl]]\n\
               } elseif {[package vsatisfies [package provide Tcl] 8.5-]} {\n\
               \x20   package ifneeded mypkg 1.0 [list source [file join $dir old.tcl]]\n\
               }\n";
        assert_eq!(
            availabilities(src, V90),
            vec![
                ("mypkg".to_owned(), Availability::Available),
                ("mypkg".to_owned(), Availability::Unavailable),
            ],
        );
        assert_eq!(
            availabilities(src, V86),
            vec![
                ("mypkg".to_owned(), Availability::Unavailable),
                ("mypkg".to_owned(), Availability::Available),
            ],
        );
    }

    /// The `then` noise word and a brace-less body are part of `if`'s real
    /// grammar; the clause chain comes from the registry, so both work without
    /// this module knowing about them.
    #[test]
    fn the_then_noise_word_and_a_braceless_return_are_understood() {
        crate::install_surfaces();
        let src = "if {1} then {return}\n\
               package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(
            availabilities(src, V90),
            [] as [(
                std::string::String,
                tcl_lsp_core::package_resolver::reachability::Availability
            ); 0]
        );

        let bare = "if {![package vsatisfies [package provide Tcl] 8.5 9]} return\n\
                package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(bare, V86), Availability::Available);
        assert_eq!(
            only(bare, Some(TclVersion::V8_4)),
            Availability::Unavailable
        );
    }

    /// Tcl 9's **own** core-package index — `apply {{dir} { … foreach … }} $dir`
    /// (the zipfs `tcl_library/pkgIndex.tcl`, shrunk to three packages and
    /// otherwise verbatim).  Before the body descent this scan saw only the
    /// `apply` call, so http / msgcat / tcltest declared nothing at all on a
    /// tcl9.0 workspace.  Each declaration is reached under an undecidable guard
    /// (the `apply` frame, the `foreach` iteration, the `if … continue`), so all
    /// three are `Conditional` — which counts as loadable downstream.
    #[test]
    fn the_tcl9_zipfs_index_shape_declares_its_packages() {
        crate::install_surfaces();
        let src = "apply {{dir} {\n\
               \x20 set isafe [interp issafe]\n\
               \x20 foreach {safe package version file} {\n\
               \x20   0 http    2.10.2 {http http.tcl}\n\
               \x20   1 msgcat  1.7.1  {msgcat msgcat.tcl}\n\
               \x20   1 tcltest 2.5.11 {tcltest tcltest.tcl}\n\
               \x20 } {\n\
               \x20   if {$isafe && !$safe} continue\n\
               \x20   package ifneeded $package $version [list source [file join $dir {*}$file]]\n\
               \x20 }\n\
               }} $dir\n";
        let registry = tcl_registry::model::ingress::static_context_for("tcl").commands();
        let mut found = Vec::new();
        scan(src, registry, &mut |reached| {
            let words = reached.original_words.unwrap();
            let name = words[2].try_text().unwrap().to_owned();
            found.push((name, reached.conditions.availability(V90)));
        });
        assert_eq!(
            found,
            vec![("$package".to_owned(), Availability::Conditional)],
            "the declaration inside the apply/foreach body must be reached",
        );
    }

    /// The same shape with literal name and version words, which is what a
    /// consumer can actually key on — the `apply` lambda body and the `foreach`
    /// body are both descended, and the declaration comes back `Conditional`.
    #[test]
    fn a_declaration_inside_an_apply_lambda_and_a_foreach_is_conditional() {
        crate::install_surfaces();
        let src = "apply {{dir} {\n\
               \x20 foreach f {mypkg.tcl} {\n\
               \x20   package ifneeded mypkg 1.0 [list source [file join $dir $f]]\n\
               \x20 }\n\
               }} $dir\n";
        assert_eq!(only(src, V90), Availability::Conditional);
        assert_eq!(only(src, V86), Availability::Conditional);
        assert_eq!(only(src, None), Availability::Conditional);
    }

    /// The other body-taking commands the module names, each reached through its
    /// registry [`super::ArgRole::Body`] argument rather than by name.
    #[test]
    fn every_body_taking_command_is_descended() {
        crate::install_surfaces();
        for wrapper in [
            "namespace eval ::pkg { PLACEHOLDER }",
            "catch { PLACEHOLDER }",
            "eval { PLACEHOLDER }",
            "foreach v {1} { PLACEHOLDER }",
            "while {0} { PLACEHOLDER }",
            "uplevel #0 { PLACEHOLDER }",
        ] {
            let src = wrapper.replace(
                "PLACEHOLDER",
                "package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]",
            );
            assert_eq!(
                only(&src, V90),
                Availability::Conditional,
                "must be reached, conditionally: {wrapper}",
            );
        }
    }

    /// TN — the descent must not turn an *unguarded* top-level declaration
    /// conditional, and must not disturb the guarded-return result.
    #[test]
    fn the_body_descent_leaves_top_level_declarations_alone() {
        crate::install_surfaces();
        let plain = "package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(plain, V90), Availability::Available);
        assert_eq!(only(plain, V86), Availability::Available);

        // The guarded-return TP still decides both ways.
        let guarded = "if {[package vsatisfies [package provide Tcl] 9-]} { return }\n\
                   package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(guarded, V90), Availability::Unavailable);
        assert_eq!(only(guarded, V86), Availability::Available);
    }

    /// TN — a declaration in a constant-false `if` branch stays `Unavailable`:
    /// `if` still goes through the symbolic clause walk, not the generic body
    /// descent, so its conditions are not flattened to `Undecidable`.
    #[test]
    fn if_branches_keep_their_symbolic_conditions() {
        crate::install_surfaces();
        let src =
            "if {0} {\n  package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n}\n";
        assert_eq!(only(src, V90), Availability::Unavailable);

        // And a single declaration is visited once, not twice.
        let once =
            "if {1} {\n  package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n}\n";
        assert_eq!(availabilities(once, V90).len(), 1);
    }

    /// A dynamic (`$var` / `[cmd]`) lambda has no statically splittable body, so
    /// there is nothing to descend and nothing is invented.
    #[test]
    fn a_dynamic_lambda_is_not_descended() {
        crate::install_surfaces();
        let src = "apply $loader $dir\n";
        assert_eq!(
            availabilities(src, V90),
            [] as [(
                std::string::String,
                tcl_lsp_core::package_resolver::reachability::Availability
            ); 0]
        );
    }

    /// A requirement the members of a release *line* disagree about abstains —
    /// and only then.
    ///
    /// Oracle (`tclsh9.0`, `[package provide Tcl]` = 9.0.4):
    ///
    /// ```text
    /// vsatisfies 9.0.4 9.0.1  = 1
    /// vsatisfies 9.0.4 9.0.1- = 1
    /// vsatisfies 9.0.4 9.0.9- = 0
    /// ```
    ///
    /// `TclVersion::V9_0` stands for every 9.0.x, and two shipped 9.0 releases
    /// disagree about `9.0.1`, so deciding it either way would be a guess: taking
    /// it as failed would mark the package `Unavailable` on a real 9.0.4 — the one
    /// direction that makes W123 fire falsely on its commands.
    ///
    /// The *same* requirement against 8.6 is not a guess at all: no 8.6.x reaches
    /// a 9.0 bound, so the guard is decidably false there
    /// ([`tcl_dialect::TclVersion::satisfies_any_ternary`] evaluates the whole
    /// line, not its first release).
    #[test]
    fn a_patch_level_requirement_the_line_disagrees_about_stays_conditional() {
        crate::install_surfaces();
        for requirement in ["9.0.1", "9.0.1-", "9.0-9.0.2"] {
            let src = format!(
                "if {{![package vsatisfies [package provide Tcl] {requirement}]}} {{return}}\n\
             package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n"
            );
            assert_eq!(
                only(&src, V90),
                Availability::Conditional,
                "the 9.0 line disagrees about {requirement}, so it must abstain",
            );
            assert_eq!(
                only(&src, V86),
                Availability::Unavailable,
                "no 8.6.x satisfies {requirement}, so the guard is decided",
            );
        }
    }

    /// TN for the same rule: a requirement that *is* satisfiable two-component
    /// still settles the whole `vsatisfies` OR, however many undecidable
    /// requirements sit beside it — real `package vsatisfies` is an OR.
    #[test]
    fn a_satisfied_two_component_requirement_still_decides_beside_a_patch_level_one() {
        crate::install_surfaces();
        let src = "if {![package vsatisfies [package provide Tcl] 9.0.1 9]} {return}\n\
               package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        // 9.0 satisfies the bare `9`, so the guard is decided true regardless of
        // the undecidable `9.0.1`.
        assert_eq!(only(src, V90), Availability::Available);
        // 8.6 satisfies neither the bare `9` nor `9.0.1` — and both refusals are
        // decided, so the whole OR is.
        assert_eq!(only(src, V86), Availability::Unavailable);
        // …while an undecidable requirement beside a refused one still abstains.
        let mixed = "if {![package vsatisfies [package provide Tcl] 8.6.14- 9]} {return}\n\
                 package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n";
        assert_eq!(only(mixed, V86), Availability::Conditional);
    }

    /// Control — the two-component matrix this module already decided is
    /// unchanged by the patch-level rule.
    #[test]
    fn the_two_component_requirement_matrix_is_unchanged() {
        crate::install_surfaces();
        for (requirement, on_86, on_90) in [
            ("8.5", Availability::Available, Availability::Unavailable),
            ("8.5-", Availability::Available, Availability::Available),
            (
                "8.5-9.0",
                Availability::Available,
                Availability::Unavailable,
            ),
            ("9-", Availability::Unavailable, Availability::Available),
        ] {
            let src = format!(
                "if {{![package vsatisfies [package provide Tcl] {requirement}]}} {{return}}\n\
             package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n"
            );
            assert_eq!(only(&src, V86), on_86, "8.6 / {requirement}");
            assert_eq!(only(&src, V90), on_90, "9.0 / {requirement}");
        }
    }

    /// Deeply nested guards must not recurse without bound; past the cap the scan
    /// abstains rather than descending further.
    #[test]
    fn pathological_nesting_terminates() {
        crate::install_surfaces();
        let depth = 200;
        let mut src = String::new();
        for _ in 0..depth {
            src.push_str("if {1} {\n");
        }
        src.push_str("package ifneeded mypkg 1.0 [list source [file join $dir mypkg.tcl]]\n");
        for _ in 0..depth {
            src.push_str("}\n");
        }
        // The only requirement is that this returns at all.
        let _ = availabilities(&src, V90);
    }

    #[test]
    fn original_requirement_words_preserve_literal_wrappers_and_configured_values() {
        crate::install_surfaces();
        for requirement in ["{{8.6}}", r#"{"8.6"}"#, r#"\"8.6\""#] {
            let source = format!(
                "if {{[package vsatisfies [package provide Tcl] {requirement}]}} {{return}}\npackage ifneeded retained 1.0 {{source retained.tcl}}"
            );
            assert_eq!(only(&source, V86), Availability::Conditional, "{source}");
        }
    }

    #[test]
    fn configured_body_values_and_command_children_keep_distinct_original_grammar() {
        crate::install_surfaces();
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
            let environment =
                tcl_registry::model::ingress::resolve_known_environment(dialect).unwrap();
            let context = environment.default_context_registry();
            let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
            let invocation =
                tcl_native_model::InvocationDialect::of_profile(environment.unit_profile());
            let supports_index = context
                .commands()
                .get_for_surface("package", invocation.authoring_query())
                .and_then(|spec| spec.subcommand("ifneeded"))
                .is_some();
            assert_eq!(supports_index, dialect != "jim");
            if supports_index {
                let source = r#"if 1 "\u0072eturn"; package ifneeded unreachable 1.0 {source unreachable.tcl}"#;
                let mut found = Vec::new();
                scan_with_config(source, context.commands(), config, &mut |reached| {
                    found.push(reached.conditions.availability(None));
                });
                assert!(
                    found.is_empty(),
                    "{dialect}: decoded return stops the original script"
                );
                let source = r"if 1 {set kept {{literal}}}; package ifneeded retained 1.0 {source retained.tcl}";
                let mut found = Vec::new();
                scan_with_config(source, context.commands(), config, &mut |reached| {
                    found.push(reached.conditions.availability(None));
                });
                assert_eq!(found, [Availability::Available], "{dialect}");
                let source =
                    r#"if 1 "$missing"; package ifneeded unknown 1.0 {source unknown.tcl}"#;
                let mut found = Vec::new();
                scan_with_config(source, context.commands(), config, &mut |reached| {
                    found.push(reached.conditions.availability(None));
                });
                assert_eq!(found, [Availability::Conditional], "{dialect}");
            }
        }
    }

    #[test]
    fn authored_index_written_heads_keep_complete_colon_runs_and_literal_boundaries() {
        crate::install_surfaces();
        // naming.package.authored-index-written-head-projections
        // docs/design/analysis/name-resolution-proofs/authored-index-written-head-projections.md
        for head in ["package", "::package", ":::package", ":::::package"] {
            let source = format!("{head} ifneeded café 1.0 {{source café.tcl}}\n");
            assert_eq!(
                availabilities(&source, V86),
                vec![("café".to_owned(), Availability::Available)],
                "{head}",
            );
        }
        for head in [
            ":package",
            "ns:::package",
            "package:::n",
            "package:::",
            "$head",
            "${head}",
            "${head",
            ":::package[",
            "[set head package]",
            ":::Package",
        ] {
            let source = format!("{head} ifneeded café 1.0 {{source café.tcl}}\n");
            assert!(availabilities(&source, V86).is_empty(), "{head}");
        }
    }

    #[test]
    fn authored_index_written_heads_keep_version_and_termination_conditions() {
        crate::install_surfaces();
        // naming.package.authored-index-written-head-projections
        // docs/design/analysis/name-resolution-proofs/authored-index-written-head-projections.md
        let source = ":::if {[:::package vsatisfies [:::::package provide Tcl] 9-]} {:::return}\n:::package ifneeded café 1.0 {source café.tcl}\n";
        assert_eq!(only(source, V86), Availability::Available);
        assert_eq!(only(source, V90), Availability::Unavailable);
        assert_eq!(only(source, None), Availability::Conditional);
        for source in [
            ":::return\n:::package ifneeded café 1.0 {source café.tcl}\n",
            ":::if {1} {:::::return}\n:::package ifneeded café 1.0 {source café.tcl}\n",
        ] {
            assert_eq!(
                availabilities(source, V90),
                [] as [(
                    std::string::String,
                    tcl_lsp_core::package_resolver::reachability::Availability
                ); 0]
            );
        }
        let loop_source =
            ":::foreach x {1} {:::::return}\n:::package ifneeded café 1.0 {source café.tcl}\n";
        assert_eq!(only(loop_source, V90), Availability::Conditional);
        for source in [
            ":::if {[:::package vsatisfies [:::package provide Tk] 9-]} {:::return}\n:::package ifneeded café 1.0 {source café.tcl}\n",
            ":::if {[:::package vsatisfies [:::package provide Tcl] $required]} {:::return}\n:::package ifneeded café 1.0 {source café.tcl}\n",
        ] {
            assert_eq!(only(source, V90), Availability::Conditional);
        }
    }
}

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
