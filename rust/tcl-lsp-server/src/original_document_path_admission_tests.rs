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

use super::tests::test_backend;
use super::*;
use tower_lsp_server::ls_types::{
    TextDocumentContentChangeEvent, TextDocumentItem, VersionedTextDocumentIdentifier,
};

fn uri(raw: &str) -> Uri {
    Uri::from_str(raw).unwrap()
}

fn native_uri(name: &str) -> Uri {
    canonical_file_uri(std::env::temp_dir().join(name)).unwrap()
}

fn opened(uri: &Uri, text: &str) -> DidOpenTextDocumentParams {
    DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "tcl8.6".to_owned(),
            version: 1,
            text: text.to_owned(),
        },
    }
}

fn changed(uri: &Uri, text: &str) -> DidChangeTextDocumentParams {
    DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: text.to_owned(),
        }],
    }
}

#[test]
fn source_path_admission_distinguishes_nonfile_unicode_and_refused_file_data() {
    let nonfile = uri("untitled:retained-source");
    let admitted = DocumentPathAdmission::capture(&nonfile, &vfs::NativeStore).unwrap();
    assert!(matches!(
        admitted,
        DocumentPathAdmission::NoFilesystemPath { .. }
    ));
    assert_eq!(admitted.analyser_path(), None);
    let unicode = native_uri("source-é-�.tcl");
    let admitted = DocumentPathAdmission::capture(&unicode, &vfs::NativeStore).unwrap();
    assert_eq!(admitted.path().unwrap().to_str(), admitted.analyser_path());
    assert!(admitted.analyser_path().unwrap().contains("source-é-�.tcl"));
    for raw in [
        "file:///source-%FF.tcl",
        "file:///source-%00.tcl",
        "file:///a%2Fb.tcl",
        "file://user@host/share/a.tcl",
    ] {
        assert!(
            matches!(
                DocumentPathAdmission::capture(&uri(raw), &vfs::NativeStore),
                Err(DocumentSourceUnavailable::Path { .. })
            ),
            "{raw}"
        );
    }
    assert!(matches!(
        admitted.check_uri(&nonfile),
        Err(DocumentSourceUnavailable::ForeignReceipt { .. })
    ));
}

#[tokio::test]
async fn refused_open_and_unknown_change_publish_no_document_source_or_index() {
    let backend = test_backend();
    for raw in [
        "file:///open-%FF.tcl",
        "file:///open-%00.tcl",
        "file:///open%2Fsplit.tcl",
    ] {
        let target = uri(raw);
        Box::pin(backend.did_open(opened(&target, "proc rejected {} {}"))).await;
        backend
            .did_change(changed(&target, "proc changed_rejected {} {}"))
            .await;
        assert!(
            !backend
                .session
                .documents
                .lock("path_admission_test")
                .await
                .contains_key(&target)
        );
        assert!(
            !backend
                .session
                .database
                .db_files
                .lock()
                .await
                .contains_key(&target)
        );
        assert!(
            !backend
                .session
                .workspace
                .workspace_index
                .read()
                .await
                .contains_document(target.as_str())
        );
        assert!(
            backend
                .fresh_analysis_for(
                    &target,
                    Arc::from("proc refused {} {}"),
                    "tcl8.6".to_owned()
                )
                .await
                .is_err()
        );
        assert!(backend.read_document(&target).await.is_err());
    }
}

#[tokio::test]
async fn foreign_live_receipt_is_terminal_before_change_or_fresh_cache_reuse() {
    let backend = test_backend();
    let target = native_uri("actual-source.tcl");
    let foreign = Arc::new(
        DocumentPathAdmission::capture(
            &native_uri("foreign-source.tcl"),
            backend.session.store.as_ref(),
        )
        .unwrap(),
    );
    let prior = DocumentState::with_version("set retained 1".to_owned(), "tcl8.6".to_owned(), 7)
        .with_path_admission(foreign);
    backend
        .session
        .documents
        .lock("path_admission_test")
        .await
        .insert(target.clone(), prior.clone());
    backend.did_change(changed(&target, "set replaced 2")).await;
    let current = backend
        .session
        .documents
        .lock("path_admission_test")
        .await
        .get(&target)
        .unwrap()
        .clone();
    assert!(Arc::ptr_eq(&current.text, &prior.text));
    assert_eq!(current.version, prior.version);
    assert!(matches!(
        backend
            .fresh_analysis_seed(&target, Arc::clone(&prior.text), prior.dialect.clone())
            .await,
        Err(DocumentSourceUnavailable::ForeignReceipt { .. })
    ));
    assert!(
        !backend
            .session
            .database
            .db_files
            .lock()
            .await
            .contains_key(&target)
    );
}

#[tokio::test]
async fn malformed_uri_never_reads_the_valid_replacement_character_neighbour() {
    let mut backend = test_backend();
    let neighbour_path = std::env::temp_dir().join("source-admission-�-neighbour.tcl");
    let neighbour = canonical_file_uri(&neighbour_path).unwrap();
    assert!(neighbour.as_str().contains("%EF%BF%BD"));
    let malformed = uri(&neighbour.as_str().replace("%EF%BF%BD", "%FF"));
    let store = vfs::MemoryStore::new();
    store.upsert(neighbour_path, b"proc replacement_neighbour {} {}".to_vec());
    backend.state_mut_for_test().session.store = Arc::new(store);
    let valid = backend.read_document(&neighbour).await.unwrap().unwrap();
    assert_eq!(valid.text.as_ref(), "proc replacement_neighbour {} {}");
    assert_eq!(valid.path_admission.as_ref().unwrap().uri(), &neighbour);
    assert!(matches!(
        backend.read_document(&malformed).await,
        Err(DocumentSourceUnavailable::Path { .. })
    ));
    assert!(backend.reindex_index_from_disk(&malformed).await.is_err());
    assert!(
        !backend
            .session
            .database
            .db_files
            .lock()
            .await
            .contains_key(&malformed)
    );
    assert!(
        !backend
            .session
            .workspace
            .workspace_index
            .read()
            .await
            .contains_document(malformed.as_str())
    );
}

#[cfg(windows)]
#[test]
fn actual_windows_scan_path_keeps_drive_and_verbatim_spelling_separate_from_uri() {
    for path in [
        Path::new(r"C:\MiXeD\Probe.tcl"),
        Path::new(r"\\?\C:\MiXeD\Probe.tcl"),
    ] {
        let target = canonical_file_uri(path).unwrap();
        assert!(
            target.as_str().starts_with("file:///c%3A/")
                || target.as_str().starts_with("file:///c:/")
        );
        let raw = DocumentPathAdmission::capture(&target, &vfs::NativeStore).unwrap();
        assert_ne!(raw.path().unwrap().as_os_str(), path.as_os_str());
        let produced =
            DocumentPathAdmission::from_selected_path(&target, path, &vfs::NativeStore).unwrap();
        assert_eq!(produced.path().unwrap().as_os_str(), path.as_os_str());
        assert_eq!(produced.analyser_path(), path.to_str());
        produced.check_for(&target, &vfs::NativeStore).unwrap();
        let DocumentPathAdmission::Native {
            selected,
            source_origin: Some(origin),
            ..
        } = produced
        else {
            panic!("actual Windows provider issues the native Path origin");
        };
        assert_eq!(selected.path().as_os_str(), raw.path().unwrap().as_os_str());
        assert_eq!(origin.path().as_os_str(), path.as_os_str());
    }
}

#[cfg(unix)]
#[test]
fn actual_virtual_scan_path_refuses_a_stronger_uri_alias_to_another_path() {
    let store = vfs::MemoryStore::new();
    let actual = Path::new("/actual/scan-source.tcl");
    let target = canonical_file_uri(actual).unwrap();
    let produced = DocumentPathAdmission::from_selected_path(&target, actual, &store).unwrap();
    assert_eq!(produced.path().unwrap().as_os_str(), actual.as_os_str());
    assert!(matches!(
        &produced,
        DocumentPathAdmission::Virtual {
            source_origin: Some(_),
            ..
        }
    ));
    store.upsert_uri(
        target.as_str(),
        "/stronger/other-source.tcl",
        b"set other 1".to_vec(),
    );
    assert!(matches!(
        DocumentPathAdmission::from_selected_path(&target, actual, &store),
        Err(DocumentSourceUnavailable::Store {
            cause: vfs::SourceUriPathUnavailable::PathOriginMismatch,
            ..
        })
    ));
    assert!(produced.check_for(&target, &store).is_err());
}
