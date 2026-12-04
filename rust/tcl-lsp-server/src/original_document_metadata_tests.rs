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

//! Pure pack-notice ranges and project-token lock publication invariants.

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn project_token_config_publication_drops_partial_locks_and_preserves_snapshots() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let backend = crate::tests::test_backend();
    let first_uri = Uri::from_str("file:///project-publication354/first.tcl").unwrap();
    backend
        .db_set_source(&first_uri, "proc first {} {}", "tcl".to_owned())
        .await
        .unwrap();
    let project = backend.session.database.db_project.lock().await.unwrap();
    let global = *backend.session.database.db_config.lock().await;
    let first = *backend
        .session
        .database
        .db_files
        .lock()
        .await
        .get(&first_uri)
        .unwrap();
    let snapshot = backend
        .session
        .database
        .db
        .snapshot("project_token_before_publication354")
        .await;
    assert!(project.token_configurations(&*snapshot).as_ref().unwrap() == &vec![(first, global)]);
    assert!(matches!(
        backend.try_live_source_locks(),
        Err(LivePublicationWait::SalsaSnapshots)
    ));
    drop(snapshot);
    let folder_guard = backend.session.database.folder_db_configs.lock().await;
    assert!(matches!(
        backend.try_live_source_locks(),
        Err(LivePublicationWait::FolderConfigs)
    ));
    assert!(backend.session.database.db.try_lock().is_ok());
    assert!(backend.session.database.db_files.try_lock().is_ok());
    let snapshot = backend
        .session
        .database
        .db
        .snapshot("project_token_while_config_locked354")
        .await;
    assert!(project.token_configurations(&*snapshot).as_ref().unwrap() == &vec![(first, global)]);
    drop(snapshot);
    drop(folder_guard);
    let second_uri = Uri::from_str("file:///project-publication354/second.tcl").unwrap();
    let admission = backend.document_path_admission(&second_uri).await.unwrap();
    let locks = backend.try_live_source_locks().ok().unwrap();
    Backend::set_live_db_source_locked(
        locks,
        LiveSourceContents {
            admission: &admission,
            text: "proc second {} {}",
            dialect: "tcl",
            project_member: true,
        },
        backend.session.store.as_ref(),
        &mut || {},
        backend.source_path_admissions.as_ref(),
    )
    .unwrap();
    let second = *backend
        .session
        .database
        .db_files
        .lock()
        .await
        .get(&second_uri)
        .unwrap();
    let snapshot = backend
        .session
        .database
        .db
        .snapshot("project_token_after_publication354")
        .await;
    let mapping = project.token_configurations(&*snapshot).as_ref().unwrap();
    assert_eq!(mapping.len(), 2);
    assert!(mapping.contains(&(first, global)));
    assert!(mapping.contains(&(second, global)));
}

#[test]
fn pack_notice_range_uses_retained_source_utf16_and_whole_file_unavailability() {
    use tcl_source::spectcl::{SpecPackNoticeKind, SpecPackNoticeSubject};
    let source = "# heading\r\narty 😀\r\n";
    let subject = SpecPackNoticeSubject::from_loader(
        source,
        tcl_spectcl::loader::pack_source_lexer_config(
            tcl_lexer::SourceSegmentationPurpose::WholeInput,
        ),
        2,
        "arty",
        SpecPackNoticeKind::Property,
    )
    .unwrap();
    let mut notice = tcl_spectcl::PackNotice::whole_file(
        Path::new("/unavailable/notice.tclspec"),
        "unknown property",
        tcl_spectcl::pack::Severity::Warning,
    );
    assert_eq!(whole_line_range(&notice), Range::default());
    notice.line = 2;
    notice.subject = Some(subject);
    let range = whole_line_range(&notice);
    assert_eq!(range.start, tower_lsp_server::ls_types::Position::new(1, 0));
    assert_eq!(range.end, tower_lsp_server::ls_types::Position::new(1, 7));
    notice.line = 3;
    assert_eq!(whole_line_range(&notice), Range::default());
    notice.line = 0;
    assert_eq!(whole_line_range(&notice), Range::default());
}

#[test]
fn pack_notice_range_projects_original_byte_anchor_across_lone_cr() {
    use tcl_source::spectcl::{SpecPackNoticeKind, SpecPackNoticeSubject};
    let source = "command demo {\n summary ok\r; arty 😀\n}\n";
    let subject = SpecPackNoticeSubject::from_loader(
        source,
        tcl_spectcl::loader::pack_source_lexer_config(
            tcl_lexer::SourceSegmentationPurpose::WholeInput,
        ),
        2,
        "arty",
        SpecPackNoticeKind::Property,
    )
    .unwrap();
    let mut notice = tcl_spectcl::PackNotice::whole_file(
        Path::new("/unavailable/notice.tclspec"),
        "unknown property",
        tcl_spectcl::pack::Severity::Warning,
    );
    notice.line = 2;
    notice.subject = Some(subject);
    let range = whole_line_range(&notice);
    assert_eq!(range.start, tower_lsp_server::ls_types::Position::new(2, 0));
    assert_eq!(range.end, tower_lsp_server::ls_types::Position::new(2, 9));
}
