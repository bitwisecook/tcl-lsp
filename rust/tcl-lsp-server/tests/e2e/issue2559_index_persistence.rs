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

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;

use super::common::{Lsp, scaled_timeout};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "tcl-index-e2e-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        fs::create_dir_all(base.join("project")).unwrap();
        Self(base)
    }

    fn spawn(&self, persist: bool) -> Lsp {
        let cache = self.0.join("cache");
        let user_cache = self.0.join("user-cache");
        Lsp::spawn_with_env(
            json!({"workspaceScan": {"persistIndex": persist}}),
            &[
                ("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap()),
                ("XDG_CACHE_HOME", user_cache.to_str().unwrap()),
            ],
        )
    }

    fn start(&self, persist: bool) -> Lsp {
        let mut lsp = self.spawn(persist);
        lsp.initialize_at(&uri(&self.0.join("project")));
        await_workspace_scan(&lsp, 0);
        lsp
    }
}

fn await_workspace_scan(lsp: &Lsp, since: usize) {
    lsp.await_log(
        &["[timing] workspace_folders_scan"],
        scaled_timeout(Duration::from_secs(30)),
        since,
    );
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn uri(path: &Path) -> String {
    tcl_lsp_server::canonical_file_uri(path)
        .unwrap()
        .as_str()
        .to_owned()
}

fn expect_scan(lsp: &Lsp, restored: usize, analysed: usize) {
    let expected = format!("index: workspace restored={restored}, analysed={analysed}");
    let actual = lsp.await_log(
        &["index: workspace restored="],
        scaled_timeout(Duration::from_secs(5)),
        0,
    );
    assert!(
        actual.contains(&expected),
        "expected {expected}, got {actual}"
    );
}

fn cache_databases<'a>(cache: &Path, layer: &'a str) -> impl Iterator<Item = PathBuf> + 'a {
    fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|build| build.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(move |build| fs::read_dir(build.path().join(layer)).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "redb"))
}

fn has_diagnostic_snapshot(cache: &Path, uri: &str) -> bool {
    use tcl_lsp_core::workspace_index::persistence::IndexReader;
    let [key, _] = tcl_lsp_server::document_artifact_keys(uri);
    cache_databases(cache, "ws")
        .any(|path| IndexReader::open(&path).is_ok_and(|db| db.artifact(key).is_some()))
}

fn wait_for_diagnostic_snapshot(cache: &Path, uri: &str) {
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(10));
    while !has_diagnostic_snapshot(cache, uri) {
        assert!(
            std::time::Instant::now() < deadline,
            "diagnostic snapshot for {uri} was not saved"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_reopened_tab_restores_complete_diagnostics_and_live_index_facts() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let main = root.join("main.tcl");
    let provider = root.join("support.tcl");
    let source = "proc greeting {} {\n    puts $missing\n}\ngreeting\n";
    fs::write(&main, source).unwrap();
    fs::write(&provider, "proc support {} {return 1}\n").unwrap();
    let expected = {
        let mut lsp = fixture.spawn(true);
        lsp.initialize_at(&uri(&root));
        lsp.open_document(&uri(&main), source);
        await_workspace_scan(&lsp, 0);
        let diagnostics = lsp.await_diagnostics(&uri(&main));
        assert!(!diagnostics.is_empty());
        wait_for_diagnostic_snapshot(&fixture.0.join("cache"), &uri(&main));
        lsp.request("shutdown", serde_json::Value::Null);
        diagnostics
    };
    let mut lsp = fixture.spawn(true);
    lsp.initialize_at(&uri(&root));
    lsp.open_document(&uri(&main), source);
    assert_eq!(lsp.pull_diagnostics(&uri(&main)), expected);
    lsp.await_log(
        &["index: diagnostics restored"],
        scaled_timeout(Duration::from_secs(10)),
        0,
    );
    assert_eq!(lsp.await_diagnostics(&uri(&main)), expected);
    await_workspace_scan(&lsp, 0);
    let report = lsp.execute_command(
        "tcl-lsp.generateIssueReport",
        json!([{ "uri": uri(&main) }]),
    );
    let index = &report["bundle"]["index"];
    assert_eq!(index["enabled"], true, "{index}");
    assert_eq!(index["lastScan"]["readStatus"], "opened");
    assert!(index["lastScan"]["restored"].as_u64().unwrap() > 0);
    assert!(index["lastScan"]["elapsedMs"].as_u64().unwrap() > 0);
    // The current result can already have been refreshed by live analysis.
    assert_eq!(index["restoredDiagnosticsForRevision"], true);
    assert_eq!(
        index["savedWorkspace"]["document"]["diagnosticsArtifact"],
        true
    );
    assert_eq!(
        index["savedWorkspace"]["formatVersion"],
        tcl_lsp_core::workspace_index::persistence::FORMAT_VERSION
    );
    assert!(index["savedWorkspace"].get("database").is_none());
    assert!(
        index["savedWorkspace"]["producer"]
            .get("executable")
            .is_none()
    );
    let definitions = lsp.definition(&uri(&main), 3, 3);
    assert_eq!(definitions[0]["uri"], uri(&main));
    lsp.replace_document(&uri(&main), 2, "puts {edited}\n");
    assert!(
        lsp.await_diagnostics_version(&uri(&main), Some(2), Duration::from_secs(10))
            .is_empty()
    );
    let edited_report = lsp.execute_command(
        "tcl-lsp.generateIssueReport",
        json!([{ "uri": uri(&main) }]),
    );
    let edited_index = &edited_report["bundle"]["index"];
    assert_eq!(edited_index["restoredDiagnosticsForRevision"], false);
    assert_eq!(edited_index["diagnosticsOrigin"], "liveSession");
    lsp.request("shutdown", serde_json::Value::Null);
    drop(lsp);
}

#[test]
fn a_changed_definition_is_not_answered_with_saved_diagnostics() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let main = root.join("main.tcl");
    let provider = root.join("support.tcl");
    let main_uri = uri(&main);
    let source = "support extra\n";
    fs::write(&main, source).unwrap();
    fs::write(&provider, "proc support {} {return 1}\n").unwrap();
    // Each session scans the workspace first: a result from before the scan
    // holds whatever `support.tcl` says.
    let session = || {
        let mut lsp = fixture.start(true);
        let diagnostics = lsp.open_ready(&main_uri, source);
        wait_for_diagnostic_snapshot(&fixture.0.join("cache"), &main_uri);
        lsp.request("shutdown", serde_json::Value::Null);
        let restored = lsp.notifications().iter().any(|note| {
            note["params"]["message"]
                .as_str()
                .is_some_and(|text| text.contains("index: diagnostics restored"))
        });
        (diagnostics, restored)
    };
    let (too_many, _) = session();
    assert!(!too_many.is_empty());
    assert_eq!(session(), (too_many, true));
    fs::write(&provider, "proc support {word} {return $word}\n").unwrap();
    assert_eq!(session(), (Vec::new(), false));
}

#[test]
fn standalone_diagnostics_replay_after_an_unrelated_source_edit() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let main = root.join("main.tcl");
    let peer = root.join("peer.tcl");
    let main_uri = uri(&main);
    let source = "set answer [expr {20 + 22}]\nputs $answer\n";
    fs::write(&main, source).unwrap();
    fs::write(&peer, "set peer 1\n").unwrap();
    let expected = {
        let mut lsp = fixture.start(true);
        let diagnostics = lsp.open_ready(&main_uri, source);
        wait_for_diagnostic_snapshot(&fixture.0.join("cache"), &main_uri);
        lsp.request("shutdown", serde_json::Value::Null);
        diagnostics
    };
    fs::write(&peer, "set peer 2\n").unwrap();
    let mut lsp = fixture.start(true);
    lsp.open_document(&main_uri, source);
    lsp.await_log(
        &["index: diagnostics restored"],
        scaled_timeout(Duration::from_secs(10)),
        0,
    );
    assert_eq!(lsp.await_diagnostics(&main_uri), expected);
}

#[test]
fn a_startup_edit_and_drop_cannot_save_the_previous_diagnostic_report() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let main = root.join("main.tcl");
    let main_uri = uri(&main);
    let cache = fixture.0.join("cache");
    let source = "proc greeting {} {puts $missing}\ngreeting\n";
    let edited = "proc greeting {} {puts ok}\ngreeting\n";
    fs::write(&main, source).unwrap();
    {
        let mut lsp = fixture.start(true);
        assert!(!lsp.open_ready(&main_uri, source).is_empty());
        wait_for_diagnostic_snapshot(&cache, &main_uri);
    }

    let mut lsp = fixture.spawn(true);
    lsp.initialize_at(&uri(&root));
    lsp.open_document(&main_uri, source);
    lsp.replace_document(&main_uri, 2, edited);
    let diagnostics = lsp.await_diagnostics_version(&main_uri, Some(2), Duration::from_secs(15));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    await_workspace_scan(&lsp, 0);
    let result = lsp.execute_command("tcl-lsp.dropIndexes", json!([]));
    assert!(result.as_str().unwrap().starts_with("Cleared "));
    lsp.request("shutdown", serde_json::Value::Null);
    assert!(!has_diagnostic_snapshot(&cache, &main_uri));
    drop(lsp);

    {
        let mut lsp = fixture.start(true);
        lsp.open_document(&main_uri, source);
        lsp.replace_document(&main_uri, 2, edited);
        lsp.await_diagnostics_version(&main_uri, Some(2), Duration::from_secs(15));
        fs::write(&main, edited).unwrap();
        lsp.notify(
            "textDocument/didSave",
            json!({"textDocument": {"uri": main_uri}}),
        );
        wait_for_diagnostic_snapshot(&cache, &main_uri);
        lsp.request("shutdown", serde_json::Value::Null);
    }

    let mut lsp = fixture.start(true);
    lsp.open_document(&main_uri, edited);
    lsp.await_log(
        &["index: diagnostics restored"],
        scaled_timeout(Duration::from_secs(10)),
        0,
    );
    assert!(lsp.await_diagnostics(&main_uri).is_empty());
}

#[cfg(unix)]
#[test]
fn committed_diagnostics_survive_a_crash_but_validate_package_implementation_reads() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let library = fixture.0.join("library");
    fs::create_dir(&library).unwrap();
    let start = || {
        let cache = fixture.0.join("cache");
        let mut lsp = Lsp::spawn_with_env(
            json!({"workspaceScan": {"persistIndex": true}, "libraryPaths": [library]}),
            &[("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap())],
        );
        lsp.initialize_at(&uri(&root));
        await_workspace_scan(&lsp, 0);
        lsp
    };
    fs::write(
        library.join("pkgIndex.tcl"),
        "package ifneeded Example 1.0 [list source [file join $dir impl.tcl]]\n",
    )
    .unwrap();
    let implementation = library.join("impl.tcl");
    fs::write(
        &implementation,
        "proc external_operation {} {}\npackage provide Example 1.0\n",
    )
    .unwrap();
    fs::write(
        root.join("run.tcl"),
        "package require Example 1.0\nsource main.tcl\n",
    )
    .unwrap();
    let main = root.join("main.tcl");
    let main_uri = uri(&main);
    let source = "external_operation\nputs $missing\n";
    fs::write(&main, source).unwrap();
    let is_external_warning = |diagnostics: &[serde_json::Value]| {
        diagnostics.iter().any(|diag| {
            diag["code"] == "W123"
                && diag["message"]
                    .as_str()
                    .unwrap()
                    .contains("external_operation")
        })
    };

    {
        let mut lsp = start();
        assert!(!is_external_warning(&lsp.open_ready(&main_uri, source)));
        wait_for_diagnostic_snapshot(&fixture.0.join("cache"), &main_uri);
        lsp.crash();
    }
    {
        let mut lsp = start();
        lsp.open_document(&main_uri, source);
        lsp.await_log(
            &["index: diagnostics restored"],
            scaled_timeout(Duration::from_secs(10)),
            0,
        );
        assert!(!is_external_warning(&lsp.await_diagnostics(&main_uri)));
    }
    fs::write(
        implementation,
        "proc renamed_operation {} {}\npackage provide Example 1.0\n",
    )
    .unwrap();
    let mut lsp = start();
    assert!(is_external_warning(&lsp.open_ready(&main_uri, source)));
}

#[test]
fn closed_workspace_facts_survive_restart_and_replay_file_changes() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let entry = root.join("main.tcl");
    let provider = root.join("provider.tcl");
    let moved = root.join("moved.tcl");
    let text = "source provider.tcl\ngreet\n";
    fs::write(&entry, text).unwrap();
    fs::write(&provider, "proc greet {} { return hello }\n").unwrap();

    {
        let mut lsp = fixture.start(false);
        assert_eq!(
            lsp.effective_config("")["workspace_scan_persist_index"],
            false
        );
        assert!(!fixture.0.join("cache").exists());
    }
    {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 0, 2);
        lsp.request("shutdown", serde_json::Value::Null);
    }
    {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 2, 0);
        lsp.open_ready(&uri(&entry), text);
        assert_eq!(lsp.definition(&uri(&entry), 1, 2)[0]["uri"], uri(&provider));
    }

    fs::remove_file(provider).unwrap();
    fs::write(
        &moved,
        "# A moved command.\nproc greet {} { return hello }\n",
    )
    .unwrap();
    let text = "source moved.tcl\ngreet\n";
    fs::write(&entry, text).unwrap();
    {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 0, 2);
        lsp.open_ready(&uri(&entry), text);
        let definition = lsp.definition(&uri(&entry), 1, 2);
        assert_eq!(definition[0]["uri"], uri(&moved));
        assert_eq!(definition[0]["range"]["start"]["line"], 1);
        lsp.request("shutdown", serde_json::Value::Null);
    }
    let lsp = fixture.start(true);
    expect_scan(&lsp, 2, 0);
}

#[test]
fn a_new_nearer_stub_invalidates_only_the_files_that_probe_it() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    for path in [root.join("a.tcl"), nested.join("b.tcl")] {
        fs::write(path, "proc greet {} { return hello }\n").unwrap();
    }
    expect_scan(&fixture.start(true), 0, 2);
    fs::write(nested.join("tcl8.6.tcl.stubs"), "# new nearest sidecar\n").unwrap();
    expect_scan(&fixture.start(true), 1, 1);
}

#[test]
fn workspace_cache_limits_apply_to_the_idle_writer() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let cache = fixture.0.join("cache");
    fs::write(
        root.join(".tcl-lsp.ini"),
        "[workspaceScan.cacheLimits]\nmax_pending_rows = 1\n",
    )
    .unwrap();
    fs::write(root.join("one.tcl"), "proc one {} {}\n").unwrap();
    fs::write(root.join("two.tcl"), "proc two {} {}\n").unwrap();
    let mut lsp = Lsp::spawn_with_env(
        json!({
            "workspaceScan": {
                "persistIndex": true,
                "cacheLimits": {"maxPendingRows": 100, "maxBuilds": 2, "maxLibraryMib": 12}
            }
        }),
        &[("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap())],
    );
    lsp.initialize_at(&uri(&root));
    await_workspace_scan(&lsp, 0);
    let saved = lsp.await_log(
        &["index: workspace restored=0, analysed=2"],
        scaled_timeout(Duration::from_secs(10)),
        0,
    );
    assert!(saved.contains("saved=2"), "{saved}");
    let limits = lsp.execute_command("tcl-lsp.indexStatus", json!([]))["limits"].clone();
    assert_eq!(limits["maxPendingRows"], 1);
    assert_eq!(limits["maxBuilds"], 2);
    assert_eq!(limits["maxLibraryMib"], 12);
    assert_eq!(limits["maxArtifactDatabases"], 256);
    drop(lsp);
    let mut warm = fixture.start(true);
    expect_scan(&warm, 2, 0);
    let status = warm.execute_command("tcl-lsp.indexStatus", json!([]));
    let db = status["databases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["layer"] == "ws")
        .unwrap();
    assert!(redb::Database::open(db["database"].as_str().unwrap()).is_ok());
}

#[test]
fn navigation_notices_an_auto_path_directory_created_without_a_watcher() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let external = fixture.0.join("appears-later");
    let main = root.join("main.tcl");
    let text = concat!(
        "lappend auto_path [file join [file dirname [info script]] .. appears-later]\n",
        "package require Appears 1.0\n",
        "late_command\n",
    );
    fs::write(&main, text).unwrap();
    let mut lsp = fixture.start(true);
    lsp.open_ready(&uri(&main), text);
    assert!(lsp.definition(&uri(&main), 2, 4).is_null());
    fs::create_dir(&external).unwrap();
    fs::write(
        external.join("pkgIndex.tcl"),
        "package ifneeded Appears 1.0 [list source [file join $dir lib.tcl]]\n",
    )
    .unwrap();
    let lib = external.join("lib.tcl");
    fs::write(
        &lib,
        "proc late_command {} {}\npackage provide Appears 1.0\n",
    )
    .unwrap();
    assert_eq!(lsp.definition(&uri(&main), 2, 4)[0]["uri"], uri(&lib));
}

#[test]
fn package_versions_are_resolved_before_loading_a_shared_library_index() {
    let fixture = Fixture::new();
    let cache = fixture.0.join("cache");
    let packages = fixture.0.join("packages");
    for version in ["1.0", "2.0"] {
        let dir = packages.join(format!("example{version}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("pkgIndex.tcl"),
            format!(
                "package ifneeded Example {version} [list source [file join $dir library.tcl]]\n"
            ),
        )
        .unwrap();
        fs::write(
            dir.join("library.tcl"),
            format!("proc libhello {{}} {{return {version}}}\npackage provide Example {version}\n"),
        )
        .unwrap();
    }
    for (name, version, restored) in [("a", "1.0", 0), ("b", "2.0", 0), ("c", "1.0", 1)] {
        let root = fixture.0.join(name);
        fs::create_dir(&root).unwrap();
        let entry = root.join("main.tcl");
        let text = format!("package require -exact Example {version}\nlibhello\n");
        fs::write(&entry, &text).unwrap();
        let mut lsp = Lsp::spawn_with_env(
            json!({
                "workspaceScan": {"persistIndex": true},
                "libraryPaths": [packages.to_str().unwrap()],
            }),
            &[("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap())],
        );
        lsp.initialize_at(&uri(&root));
        lsp.await_log(
            &["[timing] workspace_folders_scan"],
            scaled_timeout(Duration::from_secs(30)),
            0,
        );
        lsp.open_ready(&uri(&entry), &text);
        let result = lsp.definition(&uri(&entry), 1, 2);
        assert_eq!(
            result[0]["uri"],
            uri(&packages.join(format!("example{version}/library.tcl")))
        );
        let expected = format!(
            "index: library restored={restored}, analysed={}",
            1 - restored
        );
        let actual = lsp.await_log(
            &["index: library restored="],
            scaled_timeout(Duration::from_secs(10)),
            0,
        );
        assert!(
            actual.contains(&expected),
            "expected {expected}, got {actual}"
        );
        if name == "c" {
            let other = root.join("second.tcl");
            let other_source = "package require -exact Example 2.0\nlibhello\n";
            fs::write(&other, other_source).unwrap();
            lsp.open_ready(&uri(&other), other_source);
            let result = lsp.definition(&uri(&other), 1, 2);
            assert_eq!(
                result[0]["uri"],
                uri(&packages.join("example2.0/library.tcl"))
            );
            let first = lsp.definition(&uri(&entry), 1, 2);
            assert_eq!(
                first[0]["uri"],
                uri(&packages.join("example1.0/library.tcl"))
            );
        }
        lsp.request("shutdown", serde_json::Value::Null);
    }
}

#[test]
fn prebuilt_package_indexes_are_reused_by_the_editor() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let cache = fixture.0.join("cache");
    let library = fixture.0.join("Example 1.0");
    let source = library.join("library.tcl");
    fs::create_dir(&library).unwrap();
    fs::write(
        library.join("pkgIndex.tcl"),
        "package ifneeded Example 1.0 [list source [file join $dir library.tcl]]\n",
    )
    .unwrap();
    fs::write(
        &source,
        "proc libhello {} {}\npackage provide Example 1.0\n",
    )
    .unwrap();
    let build = |directory: &Path| {
        let server = std::env::var_os("NEXTEST_BIN_EXE_tcl-lsp-server")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_tcl-lsp-server").into());
        let output = std::process::Command::new(server)
            .args(["--build-library-index", ""])
            .arg(directory)
            .env("TCL_LSP_INDEX_CACHE_DIR", &cache)
            .env("XDG_CONFIG_HOME", fixture.0.join("config"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(build(&library).contains("Restored 0, rebuilt 2"));
    assert_prebuilt_library_metadata(&cache);
    assert!(build(&library).contains("Restored 2, rebuilt 0"));
    fs::write(
        &source,
        "# changed\nproc libhello {} {}\npackage provide Example 1.0\n",
    )
    .unwrap();
    let rebuild = build(&library);
    assert!(rebuild.contains("ContentChanged"));
    assert!(rebuild.contains("Restored 1, rebuilt 1"));
    let entry = root.join("main.tcl");
    let text = "package require Example 1.0\nlibhello\n";
    fs::write(&entry, text).unwrap();
    let mut lsp = Lsp::spawn_with_env(
        json!({
            "workspaceScan": {"persistIndex": true},
            "libraryPaths": [library.to_str().unwrap()],
        }),
        &[("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap())],
    );
    lsp.initialize_at(&uri(&root));
    await_workspace_scan(&lsp, 0);
    lsp.open_ready(&uri(&entry), text);
    let result = lsp.definition(&uri(&entry), 1, 2);
    assert_eq!(result[0]["uri"], uri(&source));
    assert_eq!(result[0]["range"]["start"]["line"], 1);
    lsp.await_log(
        &["index: library restored=1, analysed=0"],
        scaled_timeout(Duration::from_secs(10)),
        0,
    );
    drop(lsp);
    let nested = library.join("nested");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("kept.tcl"), "proc kept {} {}\n").unwrap();
    let _ = build(&library);
    fs::remove_file(&source).unwrap();
    assert!(build(&nested).contains("Restored 1, rebuilt 0"));
    let database = library_database(&cache);
    let rows = tcl_lsp_core::workspace_index::persistence::inspect(&database, false).unwrap();
    assert!(rows["files"].get("library.tcl").is_none());
    assert!(rows["files"].get("pkgIndex.tcl").is_some());
    assert_eq!(rows["files"].as_object().unwrap().len(), 2);
}

fn library_database(cache: &Path) -> PathBuf {
    cache_databases(cache, "lib")
        .next()
        .expect("library index database was not saved")
}

fn assert_prebuilt_library_metadata(cache: &Path) {
    let database = library_database(cache);
    let info = tcl_lsp_core::workspace_index::persistence::inspect_producer(&database).unwrap();
    let producer = &info["producer"];
    assert_eq!(producer["program"], "tcl-lsp-server");
    assert_eq!(
        producer["platform"]["cpuArchitecture"],
        std::env::consts::ARCH
    );
    assert_eq!(producer["platform"]["os"], std::env::consts::OS);
    assert_eq!(producer["target"], tcl_version::TARGET);
    assert_eq!(producer["source"]["kind"], "library");
    assert_eq!(producer["source"]["packages"][0]["name"], "Example");
    assert_eq!(producer["source"]["packages"][0]["version"], "1.0");
    assert!(
        database
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Example-1.0-")
    );
    assert_eq!(
        producer["buildId"],
        database
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
    );
}

fn wait_for_spectcl_databases(cache: &Path, expected: usize) {
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(30));
    loop {
        let ready = cache_databases(cache, "artifacts")
            .filter(|path| {
                tcl_lsp_core::workspace_index::persistence::inspect(path, false).is_ok_and(
                    |report| report["evaluatedArtifacts"].as_u64().unwrap_or_default() > 0,
                )
            })
            .count();
        if ready == expected {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "saved {ready} of {expected} SpecTcl caches"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn evaluated_spectcl_snapshots_share_the_editor_cache_lifecycle() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let packs = root.join(tcl_spectcl::discovery::WORKSPACE_PACK_DIR);
    fs::create_dir(&packs).unwrap();
    let pack = packs.join("commands.tclspec");
    fs::write(
        &pack,
        "speclib slowpack 2.0 {\n foreach name {one two} {command slow::$name {arity 0}}\n}\n",
    )
    .unwrap();
    let saved = "index: spectcl.evaluated saved=";
    let expected = {
        let mut lsp = fixture.start(true);
        let report = lsp.await_log(
            &["index: SpecTcl restored=0, queued="],
            scaled_timeout(Duration::from_secs(10)),
            0,
        );
        let expected = report
            .split_once("queued=")
            .unwrap()
            .1
            .parse::<usize>()
            .unwrap();
        wait_for_spectcl_databases(&fixture.0.join("cache"), expected);
        // A later executable transaction can leave the database requiring
        // redb recovery if the harness kills the server during shutdown.
        lsp.request("shutdown", serde_json::Value::Null);
        expected
    };
    let mut lsp = fixture.start(true);
    let restored = lsp.await_log(
        &["index: SpecTcl restored="],
        scaled_timeout(Duration::from_secs(10)),
        0,
    );
    assert!(
        restored.contains(&format!("restored={expected}, queued=0")),
        "{restored}"
    );
    fs::write(
        &pack,
        "speclib slowpack 2.0 {command slow::three {arity 0}}\n",
    )
    .unwrap();
    let cursor = lsp.notification_cursor();
    watched_change(&mut lsp, &pack, 2);
    lsp.await_log(
        &["index: SpecTcl restored=0, queued=1"],
        scaled_timeout(Duration::from_secs(15)),
        cursor,
    );
    lsp.await_log(
        &[saved, "commands.tclspec"],
        scaled_timeout(Duration::from_secs(15)),
        cursor,
    );
    let clear = lsp.execute_command("tcl-lsp.dropIndexes", json!([]));
    assert_eq!(clear, format!("Cleared {} index databases.", expected + 1));
    let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
    let snapshots: Vec<_> = status["databases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|db| db["layer"] == "artifacts")
        .collect();
    assert_eq!(snapshots.len(), expected);
    assert!(snapshots.iter().all(|db| db["artifacts"] == 0));
    let cursor = lsp.notification_cursor();
    lsp.execute_command("tcl-lsp.rebuildWorkspaceIndex", json!([]));
    lsp.await_log(&[saved], scaled_timeout(Duration::from_secs(30)), cursor);
    let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
    assert!(
        status["databases"]
            .as_array()
            .unwrap()
            .iter()
            .any(|db| db["artifacts"].as_u64().unwrap_or(0) > 0)
    );
}

#[test]
fn merged_spectcl_hook_cache_tracks_included_source() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let packs = root.join(tcl_spectcl::discovery::WORKSPACE_PACK_DIR);
    fs::create_dir(&packs).unwrap();
    let first = packs.join("a.tclspec");
    let second = packs.join("b.tclspec");
    let fragment = packs.join("body.tclspec-frag");
    fs::write(&first, "speclib merged 1 {include body.tclspec-frag}\n").unwrap();
    fs::write(&second, "speclib merged 1 {command other {arity 0}}\n").unwrap();
    let write_body = |value| {
        fs::write(
            &fragment,
            format!("command merged::value {{arity 0; const_fold -inputs {{words}} {{words ctx}} {{fold {value}}}}}\n"),
        )
        .unwrap();
    };
    let check_fold = |lsp: &mut Lsp, expected| {
        let doc = uri(&root.join("main.tcl"));
        lsp.open_ready(&doc, "proc show {} { puts [merged::value] }\nshow\n");
        let result = lsp.execute_command("tcl-lsp.optimiseDocument", json!([doc, "full"]));
        assert!(
            result["source"].as_str().unwrap().contains(expected),
            "{result}"
        );
    };
    write_body(5);
    let namespace = "spectcl.hooks";
    let saved = "index: spectcl.hooks saved=";
    {
        let mut lsp = fixture.start(true);
        check_fold(&mut lsp, "puts 5");
        lsp.await_log(&[saved], scaled_timeout(Duration::from_secs(15)), 0);
        lsp.request("shutdown", serde_json::Value::Null);
    }
    let cache = fixture.0.join("cache");
    let db = cache_databases(&cache, "artifacts")
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(namespace)
        })
        .expect("one database for the merged hook programs");
    let summary = tcl_lsp_core::workspace_index::persistence::summarize(&db).unwrap();
    assert_eq!(
        summary["producer"]["source"]["files"],
        json!([first, fragment, second])
    );
    {
        let mut lsp = fixture.start(true);
        check_fold(&mut lsp, "puts 5");
        lsp.request("shutdown", serde_json::Value::Null);
    }
    write_body(7);
    let mut lsp = fixture.start(true);
    check_fold(&mut lsp, "puts 7");
    lsp.await_log(&[saved], scaled_timeout(Duration::from_secs(15)), 0);
}

#[test]
fn source_namespace_views_are_restored_under_the_calling_namespace() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let entry = root.join("main.tcl");
    let source = root.join("sourced.tcl");
    let text = "namespace eval ::app { source sourced.tcl }\n::app::greet\n";
    fs::write(&entry, text).unwrap();
    fs::write(&source, "proc greet {} {}\n").unwrap();

    expect_scan(&fixture.start(true), 0, 2);
    let mut lsp = fixture.start(true);
    expect_scan(&lsp, 2, 0);
    let message = lsp.await_log(
        &["views restored=1, analysed=0"],
        scaled_timeout(Duration::from_secs(5)),
        0,
    );
    assert!(message.contains("restored=2"));
    lsp.open_ready(&uri(&entry), text);
    assert_eq!(lsp.definition(&uri(&entry), 1, 8)[0]["uri"], uri(&source));
}

#[test]
fn editor_can_rebuild_and_drop_saved_indexes() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let entry = root.join("main.tcl");
    let source = root.join("source.tcl");
    let removed = root.join("removed.tcl");
    fs::write(&entry, "namespace eval ::app { source source.tcl }\n").unwrap();
    fs::write(&source, "proc greet {} {}\n").unwrap();
    fs::write(&removed, "proc removed_proc {} {}\n").unwrap();
    expect_scan(&fixture.start(true), 0, 3);

    {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 3, 0);
        let live = "namespace eval ::app { source source.tcl }\n::app::greet\nproc unsaved {} {}\n";
        lsp.open_ready(&uri(&entry), live);
        assert!(
            !lsp.workspace_symbols("removed_proc")
                .as_array()
                .unwrap()
                .is_empty()
        );
        fs::remove_file(&removed).unwrap();
        let cursor = lsp.notification_cursor();
        let result = lsp.execute_command("tcl-lsp.rebuildWorkspaceIndex", json!([]));
        assert_eq!(
            result,
            "Rebuilt the workspace index. Scanned 1 closed file."
        );
        let message = lsp.await_log(
            &["index: workspace restored=0, analysed=1 (views restored=0, analysed=1"],
            scaled_timeout(Duration::from_secs(5)),
            cursor,
        );
        assert!(message.contains("saved=2"));
        assert!(lsp.workspace_symbols("removed_proc").is_null());
        assert!(
            !lsp.workspace_symbols("unsaved")
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(lsp.definition(&uri(&entry), 1, 8)[0]["uri"], uri(&source));
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        assert_eq!(status["databases"][0]["files"], 2);
        let result = lsp.execute_command("tcl-lsp.dropIndexes", json!([]));
        assert!(result.as_str().unwrap().starts_with("Cleared "));
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        assert_eq!(status["databases"][0]["files"], 0);
        assert_eq!(lsp.definition(&uri(&entry), 1, 8)[0]["uri"], uri(&source));
        let added = root.join("after-clear.tcl");
        fs::write(&added, "proc added_after_clear {} {}\n").unwrap();
        watched_change(&mut lsp, &added, 1);
        let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(10));
        while lsp.workspace_symbols("added_after_clear").is_null() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        lsp.request("shutdown", serde_json::Value::Null);
        let file = std::path::Path::new(status["databases"][0]["database"].as_str().unwrap());
        let saved = tcl_lsp_core::workspace_index::persistence::inspect(file, false).unwrap();
        assert_eq!(saved["files"].as_object().unwrap().len(), 1);
        assert!(saved["files"].get(uri(&added)).is_some());
        fs::remove_file(added).unwrap();
    }

    // Clearing saved data also works in sessions that disable persistence.
    {
        let mut lsp = fixture.start(false);
        let result = lsp.execute_command("tcl-lsp.dropIndexes", json!([]));
        assert!(result.as_str().unwrap().starts_with("Cleared "));
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        assert_eq!(status["databases"][0]["files"], 0);
        assert!(
            !lsp.workspace_symbols("greet")
                .as_array()
                .unwrap()
                .is_empty()
        );
        let result = lsp.execute_command("tcl-lsp.rebuildWorkspaceIndex", json!([]));
        assert_eq!(
            result,
            "Rebuilt the workspace index. Scanned 2 closed files."
        );
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        assert_eq!(status["databases"][0]["files"], 0);
    }
    expect_scan(&fixture.start(true), 0, 2);
}

#[test]
fn a_secondary_project_can_veto_workspace_persistence() {
    let fixture = Fixture::new();
    let primary = fixture.0.join("project");
    let secondary = fixture.0.join("secondary");
    fs::create_dir(&secondary).unwrap();
    fs::write(
        secondary.join(".tcl-lsp.ini"),
        "[workspaceScan]\npersist_index = false\n",
    )
    .unwrap();
    fs::write(secondary.join("lib.tcl"), "proc secondary_proc {} {}\n").unwrap();
    let mut lsp = fixture.spawn(true);
    lsp.initialize_with_folders(&[
        json!({"uri": uri(&primary), "name": "primary"}),
        json!({"uri": uri(&secondary), "name": "secondary"}),
    ]);
    await_workspace_scan(&lsp, 0);
    let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
    assert_eq!(status["enabled"], false);
    assert_eq!(status["databases"], json!([]));
    assert!(lsp.workspace_symbols("secondary_proc").is_array());
}

#[test]
fn a_scoped_editor_setting_can_veto_workspace_persistence() {
    let fixture = Fixture::new();
    let primary = fixture.0.join("project");
    let secondary = fixture.0.join("secondary");
    let cache = fixture.0.join("cache");
    fs::create_dir(&secondary).unwrap();
    fs::write(secondary.join("lib.tcl"), "proc secondary_proc {} {}\n").unwrap();
    let mut lsp = Lsp::multi_root_with_env(
        json!({"workspaceScan": {"persistIndex": true}}),
        &[
            (&primary, json!({})),
            (
                &secondary,
                json!({"workspaceScan": {"persistIndex": false}}),
            ),
        ],
        &[("TCL_LSP_INDEX_CACHE_DIR", cache.to_str().unwrap())],
    );
    await_workspace_scan(&lsp, 0);
    let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
    assert_eq!(status["enabled"], false);
    assert_eq!(status["databases"], json!([]));
    assert!(lsp.workspace_symbols("secondary_proc").is_array());
}

#[test]
fn shutdown_flushes_computed_rows_and_rechecks_unprocessed_saves_on_restart() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let saved = root.join("saved.tcl");
    let unsaved = root.join("unsaved.tcl");
    fs::write(&saved, "proc original {} {}\n").unwrap();
    fs::write(&unsaved, "proc on_disk {} {}\n").unwrap();
    {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 0, 2);
        assert_eq!(
            lsp.initialize_result()["capabilities"]["textDocumentSync"]["save"],
            true
        );
        lsp.open_ready(&uri(&saved), "proc original {} {}\n");
        lsp.open_ready(&uri(&unsaved), "proc draft {} {}\n");
        fs::write(&saved, "proc revision {} {}\n").unwrap();
        lsp.notify(
            "textDocument/didSave",
            json!({"textDocument": {"uri": uri(&saved)}}),
        );
        lsp.request("shutdown", serde_json::Value::Null);
    }
    let mut restart = fixture.start(true);
    expect_scan(&restart, 1, 1);
    assert!(restart.workspace_symbols("revision").is_array());
    assert!(restart.workspace_symbols("on_disk").is_array());
    assert!(restart.workspace_symbols("draft").is_null());
}

#[test]
fn a_damaged_database_rebuilds_and_is_warm_on_the_next_restart() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    fs::write(root.join("provider.tcl"), "proc stable_proc {} {}\n").unwrap();
    let damaged = {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 0, 1);
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        status["databases"][0]["database"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    fs::write(damaged, b"damaged cache").unwrap();
    {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 0, 1);
        assert!(lsp.workspace_symbols("stable_proc").is_array());
    }
    expect_scan(&fixture.start(true), 1, 0);
}

fn watched_change(lsp: &mut Lsp, path: &Path, kind: u8) {
    lsp.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri(path), "type": kind}]}),
    );
}

fn package_mapping(index: &Path, version: &str, implementation: &str) {
    fs::write(
        index,
        format!(
            "package ifneeded Example {version} [list source [file join $dir {implementation}]]\n"
        ),
    )
    .unwrap();
}

#[test]
fn package_rename_keeps_proc_local_imports_with_their_selected_release() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let packages = fixture.0.join("packages");
    fs::create_dir(&packages).unwrap();
    fs::write(
        packages.join("pkgIndex.tcl"),
        "package ifneeded Example 1.0 [list source [file join $dir v1.tcl]]\n\
         package ifneeded Example 2.0 [list source [file join $dir v2.tcl]]\n",
    )
    .unwrap();
    let first = packages.join("v1.tcl");
    let second = packages.join("v2.tcl");
    for (path, version) in [(&first, "1.0"), (&second, "2.0")] {
        fs::write(
            path,
            format!("namespace eval ::example {{ namespace export hello\nproc hello {{}} {{}} }}\npackage provide Example {version}\n"),
        )
        .unwrap();
    }
    let direct = root.join("direct.tcl");
    let text = format!(
        "lappend auto_path {{{}}}\npackage require -exact Example 1.0\n::example::hello\n",
        packages.display(),
    );
    fs::write(&direct, &text).unwrap();
    let importer = root.join("importer.tcl");
    let other = root.join("other.tcl");
    for (path, version) in [(&importer, "1.0"), (&other, "2.0")] {
        fs::write(
            path,
            format!(
                "proc caller{version} {{}} {{\n    package require -exact Example {version}\n    namespace import ::example::hello\n    hello\n}}\n"
            ),
        )
        .unwrap();
    }
    let mut lsp = fixture.start(true);
    lsp.open_ready(&uri(&direct), &text);
    assert_eq!(lsp.definition(&uri(&direct), 2, 14)[0]["uri"], uri(&first));
    let edits = lsp.rename(&uri(&direct), 2, 14, "renamed");
    assert!(edits["changes"].get(uri(&first)).is_some(), "{edits:?}");
    assert!(edits["changes"].get(uri(&second)).is_none(), "{edits:?}");
    assert!(edits["changes"].get(uri(&other)).is_none(), "{edits:?}");
    assert!(
        edits["changes"][uri(&first)]
            .as_array()
            .is_some_and(|edits| edits.iter().any(|edit| {
                edit["range"]["start"]["line"] == 0 && edit["newText"] == "renamed"
            })),
        "{edits:?}"
    );
    assert!(
        edits["changes"][uri(&importer)]
            .as_array()
            .is_some_and(|edits| {
                edits.iter().any(|edit| {
                    edit["range"]["start"]["line"] == 2 && edit["newText"] == "::example::renamed"
                }) && edits
                    .iter()
                    .any(|edit| edit["range"]["start"]["line"] == 3 && edit["newText"] == "renamed")
            }),
        "{edits:?}"
    );
}

#[test]
fn package_references_and_rename_follow_the_required_release_across_source_and_restart() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let packages = fixture.0.join("packages");
    fs::create_dir(&packages).unwrap();
    let index = packages.join("pkgIndex.tcl");
    fs::write(
        &index,
        "package ifneeded Example 1.0 [list source [file join $dir v1.tcl]]\n\
         package ifneeded Example 2.0 [list source [file join $dir v2.tcl]]\n",
    )
    .unwrap();
    let first = packages.join("v1.tcl");
    let second = packages.join("v2.tcl");
    for path in [&first, &second] {
        fs::write(path, "proc libhello {} {}\n").unwrap();
    }
    let bootstrap = root.join("bootstrap.tcl");
    fs::write(
        &bootstrap,
        format!("lappend auto_path {{{}}}\n", packages.display()),
    )
    .unwrap();
    let entry = root.join("entry.tcl");
    fs::write(
        &entry,
        "package require -exact Example 1.0\nsource child.tcl\n",
    )
    .unwrap();
    let child = root.join("child.tcl");
    fs::write(&child, "libhello\n").unwrap();
    let direct = root.join("direct.tcl");
    let version1 = "package require -exact Example 1.0\nlibhello\n";
    fs::write(&direct, version1).unwrap();
    let consumer = root.join("consumer.tcl");
    let version2 = "package require -exact Example 2.0\nlibhello\n";
    fs::write(&consumer, version2).unwrap();

    for warm in [false, true] {
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, if warm { 5 } else { 0 }, if warm { 0 } else { 5 });
        lsp.open_ready(&uri(&child), "libhello\n");
        assert_eq!(lsp.definition(&uri(&child), 0, 3)[0]["uri"], uri(&first));
        lsp.open_ready(&uri(&consumer), version2);
        assert_eq!(
            lsp.definition(&uri(&consumer), 1, 3)[0]["uri"],
            uri(&second)
        );
        lsp.open_ready(&uri(&direct), version1);
        assert_package_references_and_rename(&mut lsp, &child, &direct, &first);
        if warm {
            // The writable spelling in child.tcl is shared by the two
            // programs. Renaming only one release would break the other.
            lsp.open_ready(
                &uri(&consumer),
                "package require -exact Example 2.0\nsource child.tcl\nlibhello\n",
            );
            assert_single_definition(&mut lsp, &consumer, 2, &second);
            let edits = lsp.rename(&uri(&direct), 1, 3, "renamed");
            assert!(edits.is_null(), "{edits:?}");
        }
    }
}

fn assert_package_references_and_rename(lsp: &mut Lsp, child: &Path, direct: &Path, first: &Path) {
    let wanted = std::collections::BTreeSet::from([uri(child), uri(direct), uri(first)]);
    let references = lsp.references(&uri(direct), 1, 3, true);
    let actual = references
        .as_array()
        .unwrap()
        .iter()
        .map(|location| location["uri"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(wanted, actual);
    let rename = lsp.rename(&uri(direct), 1, 3, "renamed");
    assert_eq!(
        wanted,
        rename["changes"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    );
}

#[test]
fn tcl_dialect_guards_select_the_correct_provider_of_the_same_release() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let external = fixture.0.join("external");
    fs::create_dir(&external).unwrap();
    fs::write(
        external.join("pkgIndex.tcl"),
        "if {[package vsatisfies [package provide Tcl] 9]} {\n\
            package ifneeded Example 1.0 [list source [file join $dir on9.tcl]]\n\
         } else {\n\
            package ifneeded Example 1.0 [list source [file join $dir on8.tcl]]\n\
         }\n",
    )
    .unwrap();
    fs::write(
        root.join("boot.tcl"),
        format!("lappend auto_path {{{}}}\n", external.display()),
    )
    .unwrap();
    for path in ["on8.tcl", "on9.tcl"] {
        fs::write(external.join(path), "proc libhello {} {}\n").unwrap();
    }
    let tcl8 = root.join("app8.tcl");
    let tcl9 = root.join("app9.tcl");
    let source8 = "# tcl-dialect: tcl8.6\npackage require Example\nlibhello\n";
    let source9 = "# tcl-dialect: tcl9.0\npackage require Example\nlibhello\n";
    fs::write(&tcl8, source8).unwrap();
    fs::write(&tcl9, source9).unwrap();
    let mut lsp = fixture.start(true);
    lsp.open_ready(&uri(&tcl8), source8);
    lsp.open_ready(&uri(&tcl9), source9);
    assert_single_definition(&mut lsp, &tcl8, 2, &external.join("on8.tcl"));
    assert_single_definition(&mut lsp, &tcl9, 2, &external.join("on9.tcl"));
    assert_single_definition(&mut lsp, &tcl8, 2, &external.join("on8.tcl"));
    let edits = lsp.rename(&uri(&tcl8), 2, 3, "renamed");
    assert!(edits["changes"][uri(&external.join("on8.tcl"))].is_array());
    assert!(edits["changes"][uri(&external.join("on9.tcl"))].is_null());
    assert!(edits["changes"][uri(&tcl9)].is_null());
}

#[test]
fn watched_package_metadata_replaces_a_vendored_mapping() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let package = root.join("package");
    fs::create_dir(&package).unwrap();
    let index = package.join("pkgIndex.tcl");
    let first = package.join("first.tcl");
    let second = package.join("second.tcl");
    fs::write(&first, "proc libhello {fromFirst} {}\n").unwrap();
    fs::write(&second, "proc libhello {fromSecond} {}\n").unwrap();
    package_mapping(&index, "1.0", "first.tcl");
    let main = root.join("main.tcl");
    let text = "package require -exact Example 1.0\nlibhello\n";
    fs::write(&main, text).unwrap();
    let mut lsp = fixture.start(true);
    lsp.open_ready(&uri(&main), text);
    assert_single_definition(&mut lsp, &main, 1, &first);

    let cursor = lsp.notification_cursor();
    package_mapping(&index, "1.0", "second.tcl");
    watched_change(&mut lsp, &index, 2);
    await_workspace_scan(&lsp, cursor);
    assert_single_definition(&mut lsp, &main, 1, &second);
    let hover = lsp.hover(&uri(&main), 1, 3);
    assert!(hover.to_string().contains("fromSecond"), "{hover:?}");
    let edits = lsp.rename(&uri(&main), 1, 3, "renamed");
    assert!(edits["changes"][uri(&first)].is_null());
    assert!(edits["changes"][uri(&second)].is_array());
}

#[test]
fn watched_tcl_index_replaces_an_external_autoload_target() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let external = fixture.0.join("external");
    fs::create_dir(&external).unwrap();
    let index = external.join("tclIndex");
    let first = external.join("first.tcl");
    let second = external.join("second.tcl");
    for path in [&first, &second] {
        fs::write(path, "proc autohello {} {}\n").unwrap();
    }
    let install = |file: &str| {
        fs::write(
            &index,
            format!("# Tcl autoload index file, version 2.0\nset auto_index(autohello) [list source [file join $dir {file}]]\n"),
        )
        .unwrap();
    };
    install("first.tcl");
    fs::write(
        root.join("boot.tcl"),
        format!("lappend auto_path {{{}}}\n", external.display()),
    )
    .unwrap();
    let main = root.join("main.tcl");
    fs::write(&main, "autohello\n").unwrap();
    let mut lsp = fixture.start(false);
    lsp.open_ready(&uri(&main), "autohello\n");
    assert_single_definition(&mut lsp, &main, 0, &first);

    let cursor = lsp.notification_cursor();
    install("second.tcl");
    watched_change(&mut lsp, &index, 2);
    await_workspace_scan(&lsp, cursor);
    assert_single_definition(&mut lsp, &main, 0, &second);
}

fn assert_single_definition(lsp: &mut Lsp, caller: &Path, line: u32, target: &Path) {
    let result = lsp.definition(&uri(caller), line, 3);
    assert_eq!(result.as_array().unwrap().len(), 1, "{result:?}");
    assert_eq!(result[0]["uri"], uri(target));
}

#[test]
fn watched_closed_bootstrap_adds_and_removes_an_external_auto_path() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let external = fixture.0.join("external");
    fs::create_dir(&external).unwrap();
    let implementation = external.join("lib.tcl");
    fs::write(&implementation, "proc libhello {} {}\n").unwrap();
    package_mapping(&external.join("pkgIndex.tcl"), "1.0", "lib.tcl");
    let bootstrap = root.join("bootstrap.tcl");
    fs::write(&bootstrap, "# no library path\n").unwrap();
    let main = root.join("main.tcl");
    let text = "package require Example\nlibhello\n";
    fs::write(&main, text).unwrap();
    let mut lsp = fixture.start(true);
    lsp.open_ready(&uri(&main), text);
    assert!(lsp.definition(&uri(&main), 1, 3).is_null());

    let cursor = lsp.notification_cursor();
    fs::write(
        &bootstrap,
        format!("lappend auto_path {{{}}}\n", external.display()),
    )
    .unwrap();
    watched_change(&mut lsp, &bootstrap, 2);
    await_workspace_scan(&lsp, cursor);
    assert_eq!(
        lsp.definition(&uri(&main), 1, 3)[0]["uri"],
        uri(&implementation)
    );

    let cursor = lsp.notification_cursor();
    fs::remove_file(&bootstrap).unwrap();
    watched_change(&mut lsp, &bootstrap, 3);
    await_workspace_scan(&lsp, cursor);
    assert!(lsp.definition(&uri(&main), 1, 3).is_null());
}

#[test]
fn an_unwatched_library_edit_revalidates_navigation_offsets_and_deleted_symbols() {
    let fixture = Fixture::new();
    let root = fixture.0.join("project");
    let external = fixture.0.join("external");
    fs::create_dir(&external).unwrap();
    let implementation = external.join("lib.tcl");
    fs::write(&implementation, "proc libhello {} {}\n").unwrap();
    package_mapping(&external.join("pkgIndex.tcl"), "1.0", "lib.tcl");
    fs::write(
        root.join("bootstrap.tcl"),
        format!("lappend auto_path {{{}}}\n", external.display()),
    )
    .unwrap();
    let main = root.join("main.tcl");
    let text = "package require Example\nlibhello\n";
    fs::write(&main, text).unwrap();

    let mut lsp = fixture.start(true);
    lsp.open_ready(&uri(&main), text);
    assert_eq!(
        lsp.definition(&uri(&main), 1, 3)[0]["range"]["start"]["line"],
        0
    );
    let cache_dir = fixture.0.join("cache");
    let deadline = std::time::Instant::now() + scaled_timeout(Duration::from_secs(10));
    let initial_database = loop {
        if let Some(path) = cache_databases(&cache_dir, "lib").next()
            && let Ok(saved) = tcl_lsp_core::workspace_index::persistence::inspect(&path, false)
            && saved["files"].get("lib.tcl").is_some()
        {
            break path;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    };
    fs::write(
        &implementation,
        "# Added\n# two lines\nproc libhello {} {}\n",
    )
    .unwrap();
    assert_eq!(
        lsp.definition(&uri(&main), 1, 3)[0]["range"]["start"]["line"],
        2
    );
    let edit = lsp.rename(&uri(&main), 1, 3, "renamed");
    assert_eq!(
        edit["changes"][uri(&implementation)][0]["range"]["start"]["line"],
        2
    );
    fs::remove_file(&implementation).unwrap();
    assert!(lsp.definition(&uri(&main), 1, 3).is_null());
    assert!(lsp.workspace_symbols("libhello").is_null());
    lsp.request("shutdown", serde_json::Value::Null);
    assert_eq!(
        cache_databases(&cache_dir, "lib").collect::<Vec<_>>(),
        vec![initial_database]
    );
}

#[cfg(unix)]
mod interrupted {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    // Hold a disk read at a known point while the native server handles other
    // LSP messages. Unlink the name after the reader opens it so later reads
    // of the same path proceed independently.
    struct PausedRead {
        child: Child,
        fifo: PathBuf,
        ready: PathBuf,
    }

    impl PausedRead {
        fn new(path: PathBuf) -> Self {
            assert!(
                Command::new("mkfifo")
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
            let ready = path.with_extension("ready");
            let child = Command::new("sh")
                .args(["-c", "exec 3> \"$1\"; : > \"$2\"; read -r line", "pause"])
                .arg(&path)
                .arg(&ready)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            Self {
                child,
                fifo: path,
                ready,
            }
        }

        fn wait(&self) {
            let deadline = Instant::now() + scaled_timeout(Duration::from_secs(20));
            while !self.ready.exists() {
                assert!(
                    Instant::now() < deadline,
                    "scan did not reach {}",
                    self.fifo.display()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            fs::remove_file(&self.fifo).unwrap();
        }
    }

    impl Drop for PausedRead {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = fs::remove_file(&self.ready);
        }
    }

    fn rebuild(lsp: &mut Lsp) -> i64 {
        lsp.send_request_no_wait(
            "workspace/executeCommand",
            json!({
                "command": "tcl-lsp.rebuildWorkspaceIndex"
            }),
        )
    }

    #[test]
    fn slow_initial_scan_resolves_cross_file_navigation_and_allows_cancellation() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        let late = root.join("late");
        fs::create_dir(&late).unwrap();
        let provider = late.join("provider.tcl");
        fs::write(&provider, "proc ready_after_scan {} {}\n").unwrap();
        let main = root.join("main.tcl");
        let pause = PausedRead::new(late.join("tcl8.6.tcl.stubs"));
        let mut lsp = fixture.spawn(false);
        lsp.initialize_at(&uri(&root));
        pause.wait();
        lsp.open_ready(&uri(&main), "ready_after_scan\n");
        let params = json!({
            "textDocument": {"uri": uri(&main)}, "position": {"line": 0, "character": 3},
        });
        let stalled = lsp.send_request_no_wait("textDocument/definition", params.clone());
        let cancelled = lsp.send_request_no_wait("textDocument/definition", params);
        lsp.notify("$/cancelRequest", json!({"id": cancelled}));
        let response = lsp.await_response(cancelled, "cancel definition", Duration::from_secs(3));
        assert_eq!(response["error"]["code"], -32800);
        assert!(
            lsp.execute_command("tcl-lsp.indexStatus", json!([]))
                .is_object()
        );
        std::thread::sleep(Duration::from_millis(10_250));
        drop(pause);
        let reply = lsp.await_response(stalled, "late definition", Duration::from_secs(10));
        assert_eq!(reply["result"][0]["uri"], uri(&provider), "{reply:?}");
    }

    #[test]
    fn indexed_hover_and_definition_do_not_wait_for_a_rebuild() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        fs::create_dir(root.join("slow")).unwrap();
        fs::write(root.join("slow/provider.tcl"), "proc unrelated {} {}\n").unwrap();
        let provider = root.join("provider.tcl");
        fs::write(&provider, "proc indexed_greet {name} {}\n").unwrap();
        let main = root.join("main.tcl");
        let text = "source provider.tcl\nindexed_greet someone\n";
        fs::write(&main, text).unwrap();
        let mut lsp = fixture.start(false);
        lsp.open_ready(&uri(&main), text);
        assert!(!lsp.hover(&uri(&main), 1, 3).is_null());
        assert_eq!(lsp.definition(&uri(&main), 1, 3)[0]["uri"], uri(&provider));

        let pause = PausedRead::new(root.join("slow/tcl8.6.tcl.stubs"));
        let rebuild = rebuild(&mut lsp);
        pause.wait();
        for method in ["textDocument/hover", "textDocument/definition"] {
            let id = lsp.send_request_no_wait(
                method,
                json!({
                    "textDocument": {"uri": uri(&main)}, "position": {"line": 1, "character": 3},
                }),
            );
            let reply = lsp.await_response(id, method, Duration::from_secs(10));
            assert!(!reply["result"].is_null(), "{reply:?}");
        }
        drop(pause);
        lsp.await_response(rebuild, "rebuild", Duration::from_secs(15));
    }

    #[test]
    fn watched_index_facts_wait_for_an_active_request_to_finish() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        let external = fixture.0.join("external");
        fs::create_dir(&external).unwrap();
        package_mapping(&external.join("pkgIndex.tcl"), "1.0", "provider.tcl");
        fs::write(external.join("provider.tcl"), "proc lazy_provider {} {}\n").unwrap();
        fs::write(
            root.join("boot.tcl"),
            format!("lappend auto_path {{{}}}\n", external.display()),
        )
        .unwrap();
        let main = root.join("main.tcl");
        let text = "package require Example\nlazy_provider\n";
        fs::write(&main, text).unwrap();
        let mut lsp = fixture.start(true);
        expect_scan(&lsp, 0, 2);
        lsp.open_ready(&uri(&main), text);

        let pause = PausedRead::new(external.join("tcl8.6.tcl.stubs"));
        let request = lsp.send_request_no_wait(
            "textDocument/definition",
            json!({
                "textDocument": {"uri": uri(&main)}, "position": {"line": 1, "character": 3},
            }),
        );
        pause.wait();
        let added = root.join("added.tcl");
        fs::write(&added, "proc visible_before_save {} {}\n").unwrap();
        watched_change(&mut lsp, &added, 1);
        let deadline = Instant::now() + scaled_timeout(Duration::from_secs(10));
        while lsp.workspace_symbols("visible_before_save").is_null() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(1200));
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        assert_eq!(status["databases"][0]["files"], 2, "{status:?}");
        drop(pause);
        let response = lsp.await_response(request, "definition", Duration::from_secs(10));
        assert_eq!(
            response["result"][0]["uri"],
            uri(&external.join("provider.tcl"))
        );
        std::thread::sleep(Duration::from_millis(1600));
        let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
        assert!(
            status["databases"]
                .as_array()
                .unwrap()
                .iter()
                .any(|db| db["files"] == 3),
            "{status:?}"
        );
    }

    #[test]
    fn cancelling_or_killing_a_rebuild_keeps_the_last_committed_generation() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        fs::write(root.join("provider.tcl"), "proc stable_proc {} {}\n").unwrap();
        expect_scan(&fixture.start(true), 0, 1);
        for hard_kill in [false, true] {
            let mut lsp = fixture.start(true);
            expect_scan(&lsp, 1, 0);
            let pause = PausedRead::new(root.join("tcl8.6.tcl.stubs"));
            let request = rebuild(&mut lsp);
            pause.wait();
            let status = lsp.execute_command("tcl-lsp.indexStatus", json!([]));
            assert_eq!(status["databases"][0]["files"], 1);
            if hard_kill {
                lsp.crash();
            } else {
                lsp.notify("$/cancelRequest", json!({"id": request}));
                let response = lsp.await_response(request, "rebuild", Duration::from_secs(5));
                assert_eq!(response["error"]["code"], -32800);
            }
            drop(pause);
        }
        expect_scan(&fixture.start(true), 1, 0);
    }

    #[test]
    fn an_on_demand_library_worker_cannot_publish_a_retired_package_after_rebuild() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        let external = fixture.0.join("external");
        for dir in ["first", "second"] {
            fs::create_dir_all(external.join(dir)).unwrap();
        }
        let index = external.join("pkgIndex.tcl");
        let old = external.join("first/old.tcl");
        let current = external.join("second/current.tcl");
        for path in [&old, &current] {
            fs::write(path, "proc libhello {} {}\n").unwrap();
        }
        package_mapping(&index, "1.0", "first/old.tcl");
        fs::write(
            root.join("boot.tcl"),
            format!("lappend auto_path {{{}}}\n", external.display()),
        )
        .unwrap();
        let main = root.join("main.tcl");
        let text = "package require Example\nlibhello\n";
        fs::write(&main, text).unwrap();
        let mut lsp = fixture.start(true);
        lsp.open_ready(&uri(&main), text);

        let pause = PausedRead::new(external.join("first/tcl8.6.tcl.stubs"));
        let request = lsp.send_request_no_wait(
            "textDocument/definition",
            json!({
                "textDocument": {"uri": uri(&main)},
                "position": {"line": 1, "character": 3}
            }),
        );
        pause.wait();
        package_mapping(&index, "1.0", "second/current.tcl");
        lsp.execute_command("tcl-lsp.rebuildWorkspaceIndex", json!([]));
        drop(pause);

        let response = lsp.await_response(
            request,
            "definition",
            scaled_timeout(Duration::from_secs(15)),
        );
        assert_eq!(response["result"][0]["uri"], uri(&current), "{response:?}");
        let result = lsp.definition(&uri(&main), 1, 3);
        assert_eq!(result.as_array().unwrap().len(), 1, "{result:?}");
        assert_eq!(result[0]["uri"], uri(&current));
    }

    #[test]
    fn cancelling_after_several_scan_batches_keeps_the_live_generation() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        let early = root.join("early.tcl");
        let nested = root.join("z");
        fs::create_dir(&nested).unwrap();
        let late = nested.join("late.tcl");
        // The scanner consumes files in path order with a bounded backlog.
        // By the time the late file starts, at least two publication batches
        // worth of changed results have already been processed.
        for file in 0..405 {
            fs::write(root.join(format!("middle_{file:03}.tcl")), "set a 1\n").unwrap();
        }
        fs::write(&early, "proc early_old {} {}\n").unwrap();
        fs::write(&late, "proc late_old {} {}\n").unwrap();
        let mut lsp = fixture.start(true);
        fs::write(&early, "proc early_new {} {}\n").unwrap();
        fs::write(&late, "proc late_new {} {}\n").unwrap();

        let pause = PausedRead::new(nested.join("tcl8.6.tcl.stubs"));
        let request = rebuild(&mut lsp);
        pause.wait();
        assert!(lsp.workspace_symbols("early_new").is_null());
        lsp.notify("$/cancelRequest", json!({"id": request}));
        let response =
            lsp.await_response(request, "rebuild", scaled_timeout(Duration::from_secs(5)));
        assert_eq!(response["error"]["code"], -32800);
        drop(pause);

        for name in ["early", "late"] {
            assert!(lsp.workspace_symbols(&format!("{name}_old")).is_array());
            assert!(lsp.workspace_symbols(&format!("{name}_new")).is_null());
        }
        lsp.execute_command("tcl-lsp.rebuildWorkspaceIndex", json!([]));
        for name in ["early", "late"] {
            assert!(lsp.workspace_symbols(&format!("{name}_old")).is_null());
            assert!(lsp.workspace_symbols(&format!("{name}_new")).is_array());
        }
    }

    #[test]
    fn a_tab_closed_during_rebuild_keeps_its_disk_symbols() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        let provider = root.join("provider.tcl");
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("delay.tcl"), "proc unrelated {} {}\n").unwrap();
        fs::write(&provider, "proc disk_provider {} {}\n").unwrap();
        let mut lsp = fixture.start(true);
        let provider = uri(&provider);
        lsp.open_ready(&provider, "proc draft_provider {} {}\n");
        let pause = PausedRead::new(nested.join("tcl8.6.tcl.stubs"));
        let request = rebuild(&mut lsp);
        pause.wait();
        let cursor = lsp.notification_cursor();
        lsp.close_document(&provider);
        drop(pause);
        lsp.await_response(request, "rebuild", Duration::from_secs(15));
        lsp.await_log(
            &["[timing] deep diagnostics 0ms", &provider],
            Duration::from_secs(10),
            cursor,
        );
        assert!(lsp.workspace_symbols("disk_provider").is_array());
        assert!(lsp.workspace_symbols("draft_provider").is_null());
    }

    #[test]
    fn changing_persistence_during_startup_uses_the_latest_setting() {
        for initial in [false, true] {
            let fixture = Fixture::new();
            let root = fixture.0.join("project");
            fs::write(root.join("provider.tcl"), "proc stable_proc {} {}\n").unwrap();
            let mut lsp = fixture.spawn(initial);
            let pause = PausedRead::new(root.join("pkgIndex.tcl"));
            lsp.initialize_at(&uri(&root));
            pause.wait();
            if initial {
                let config = root.join(".tcl-lsp.ini");
                fs::write(&config, "[workspaceScan]\npersist_index = false\n").unwrap();
                lsp.notify(
                    "workspace/didChangeWatchedFiles",
                    json!({
                        "changes": [{"uri": uri(&config), "type": 1}]
                    }),
                );
            } else {
                lsp.set_config(json!({"workspaceScan": {"persistIndex": true}}));
                lsp.notify("workspace/didChangeConfiguration", json!({"settings": {}}));
            }
            let deadline = Instant::now() + scaled_timeout(Duration::from_secs(10));
            loop {
                if lsp.effective_config("")["workspace_scan_persist_index"] == !initial {
                    break;
                }
                assert!(Instant::now() < deadline, "persistence did not change");
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(pause);
            await_workspace_scan(&lsp, 0);
            if initial {
                assert!(!fixture.0.join("cache").exists());
            } else {
                expect_scan(&lsp, 0, 1);
            }
        }
    }

    #[test]
    fn startup_cannot_publish_over_a_newer_watched_update() {
        let fixture = Fixture::new();
        let root = fixture.0.join("project");
        let path = root.join("provider.tcl");
        fs::write(&path, "proc old_revision {} {}\n").unwrap();
        let mut lsp = fixture.spawn(true);
        let pause = PausedRead::new(root.join("tcl8.6.tcl.stubs"));
        lsp.initialize_at(&uri(&root));
        pause.wait();
        fs::write(&path, "proc new_revision {} {}\n").unwrap();
        lsp.notify(
            "workspace/didChangeWatchedFiles",
            json!({
                "changes": [{"uri": uri(&path), "type": 2}]
            }),
        );
        let query = lsp.send_request_no_wait("workspace/symbol", json!({"query": "new_revision"}));
        assert!(
            lsp.execute_command("tcl-lsp.indexStatus", json!([]))
                .is_object()
        );
        drop(pause);
        lsp.await_response(query, "workspace/symbol", Duration::from_secs(10));
        await_workspace_scan(&lsp, 0);
        let deadline = Instant::now() + scaled_timeout(Duration::from_secs(10));
        while lsp.workspace_symbols("new_revision").is_null() {
            assert!(Instant::now() < deadline, "the watched update was lost");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(lsp.workspace_symbols("old_revision").is_null());
    }
}
