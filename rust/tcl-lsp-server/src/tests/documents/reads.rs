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

//! Snapshot reads and the readiness each provider waits for.

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reading_a_closed_on_disk_file_does_not_retain_it() {
    let dir = crate::tests::ScratchDir::at(std::env::temp_dir().join(format!(
        "tcl-lsp-1184-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    )));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("ondisk.tcl");
    std::fs::write(&path, "proc onDisk {} { return 1 }\n").expect("write fixture");

    let backend = test_backend();
    let uri = canonical_file_uri(&path).expect("fixture path has a representable file URI");

    assert!(backend.session.documents.lock("test").await.is_empty());
    let snap = backend
        .read_document(&uri)
        .await
        .unwrap()
        .expect("disk fallback");
    assert_eq!(&*snap.text, "proc onDisk {} { return 1 }\n");
    assert!(
        backend.session.documents.lock("test").await.is_empty(),
        "a disk read must not become a permanent open-document entry"
    );
    // Reading again is a fresh read, not a retained snapshot.
    let again = backend
        .read_document(&uri)
        .await
        .unwrap()
        .expect("disk fallback");
    assert!(!Arc::ptr_eq(&snap.text, &again.text));

    std::fs::remove_dir_all(&dir).ok();
}
#[tokio::test]
async fn repeated_analysis_normalisation_preserves_original_source_receipts() {
    let mut backend = test_backend();
    let store = Arc::new(vfs::MemoryStore::new());
    let uri = Uri::from_str("file:///normalisation-idempotence.tcl").unwrap();
    let source = b"# note\rproc current {} {}\r";
    store.upsert_uri(
        uri.as_str(),
        "/normalisation-idempotence.tcl",
        source.to_vec(),
    );
    backend.state_mut_for_test().session.store = store;
    let once = backend
        .closed_workspace_symbol_source(&uri)
        .await
        .unwrap()
        .unwrap();
    let twice = once.clone().normalised_for_analysis();
    assert_eq!(once.text.as_ref(), "# note\nproc current {} {}\n");
    assert_eq!(twice.text, once.text);
    assert_eq!(twice.raw(), std::str::from_utf8(source).unwrap());
    assert_eq!(twice.raw(), once.raw());
    assert_eq!(twice.decode_report, once.decode_report);
    assert!(twice.decode_report.is_some());
    assert!(Arc::ptr_eq(
        twice.saved_source_bytes.as_ref().unwrap(),
        once.saved_source_bytes.as_ref().unwrap()
    ));
    assert_eq!(twice.saved_source_bytes.as_deref(), Some(source.as_slice()));
    assert!(Arc::ptr_eq(
        twice.path_admission.as_ref().unwrap(),
        once.path_admission.as_ref().unwrap()
    ));
}
