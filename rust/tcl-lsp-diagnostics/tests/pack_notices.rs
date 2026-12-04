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

//! `SpecTcl` notice ranges through the pack diagnostics publication API.

use std::path::Path;
use std::sync::Arc;

use ls_types::{Position, Range};
use tcl_dialect::model::WorkspaceTrust;
use tcl_lsp_diagnostics::pack_notices::{
    PackNoticeBatch, PackNoticeContext, PackNotices, PreparedPackNotice, overlay_miss_message,
};
use tcl_lsp_documents::path_admission::canonical_file_uri;
use tcl_lsp_workspace::studio_source::StudioSources;
use tcl_registry::CommandRegistry;
use tcl_source::spectcl::{SpecPackNoticeKind, SpecPackNoticeSubject};
use tcl_source_store::MemoryStore;
use tcl_spectcl::bundled::load_discovered_with_studio_sources_and_inputs_in;
use tcl_spectcl::discovery::Origin;
use tcl_spectcl::pack::Severity;
use tcl_spectcl::{PackFile, PackNotice, Tier};

fn published_ranges(path: &Path, source: &str, notices: &[PackNotice]) -> Vec<Range> {
    let store = MemoryStore::new();
    store.try_upsert(path, source.as_bytes()).unwrap();
    // A bundled fixture supplies the shipped selection for this load.
    let files = vec![PackFile {
        tier: Tier::Bundled,
        path: path.to_owned(),
        origin: Origin::Bundled,
        dependency_tier: None,
    }];
    let trust = WorkspaceTrust::Trusted;
    let (packs, inputs) =
        load_discovered_with_studio_sources_and_inputs_in(&store, &files, &[], trust);
    let packs = Arc::new(packs);
    let studio = StudioSources::default().snapshot();
    let mut batch = PackNoticeBatch::default();
    for notice in notices {
        let prepared = PreparedPackNotice::capture(notice, &inputs, &studio, &store)
            .expect("the loader's saved source is still current");
        batch.insert(prepared, None);
    }

    let uri = canonical_file_uri(path).unwrap();
    let registry = Arc::new(CommandRegistry::from_surfaces(&[]));
    let publication = PackNotices::default();
    let seq = 1;
    assert_eq!(
        publication
            .set_pack_notices(
                seq,
                Arc::clone(&packs),
                vec![Arc::clone(&registry)],
                batch,
                files,
                trust
            )
            .as_slice(),
        std::slice::from_ref(&uri)
    );
    publication
        .with_pack_notices(
            PackNoticeContext {
                uri: &uri,
                source,
                pack_seq: seq,
                packs: &packs,
                registry: &registry,
                store: &store,
            },
            Vec::new(),
        )
        .expect("the report published")
        .into_iter()
        .map(|diagnostic| diagnostic.range)
        .collect()
}

fn property_subject(source: &str) -> SpecPackNoticeSubject {
    SpecPackNoticeSubject::from_loader(
        source,
        tcl_spectcl::loader::pack_source_lexer_config(
            tcl_lexer::SourceSegmentationPurpose::WholeInput,
        ),
        2,
        "arty",
        SpecPackNoticeKind::Property,
    )
    .unwrap()
}

#[test]
fn pack_notice_range_uses_retained_source_utf16_and_whole_file_unavailability() {
    let source = "# heading\r\narty 😀\r\n";
    let path = std::env::temp_dir().join("pack-notice-crlf.tclspec");
    let whole_file = PackNotice::whole_file(&path, "unknown property", Severity::Warning);
    let mut matching_line = whole_file.clone();
    matching_line.line = 2;
    matching_line.subject = Some(property_subject(source));
    let mut mismatched_line = matching_line.clone();
    mismatched_line.line = 3;
    let mut zero_line = matching_line.clone();
    zero_line.line = 0;

    let ranges = published_ranges(
        &path,
        source,
        &[whole_file, matching_line, mismatched_line, zero_line],
    );
    assert_eq!(
        ranges,
        [
            Range::default(),
            Range {
                start: Position::new(1, 0),
                end: Position::new(1, 7)
            },
            Range::default(),
            Range::default(),
        ]
    );
}

#[test]
fn pack_notice_range_projects_original_byte_anchor_across_lone_cr() {
    let source = "command demo {\n summary ok\r; arty 😀\n}\n";
    let path = std::env::temp_dir().join("pack-notice-lone-cr.tclspec");
    let mut notice = PackNotice::whole_file(&path, "unknown property", Severity::Warning);
    notice.line = 2;
    notice.subject = Some(property_subject(source));

    assert_eq!(
        published_ranges(&path, source, &[notice]),
        [Range {
            start: Position::new(2, 0),
            end: Position::new(2, 9)
        }]
    );
}

/// A workspace whose packs are not installed is one line on the log: the
/// overlay and the dialect it was asked for, and what waits for it.
#[test]
fn an_overlay_miss_is_reported_with_its_key_and_what_waits() {
    let message = overlay_miss_message(&tcl_registry::model::OverlayMiss {
        environment: "tcl9.0".to_owned(),
        overlay: 0xC0FF_EE01,
    });
    assert!(message.contains("0xc0ffee01"), "{message}");
    assert!(message.contains("`tcl9.0`"), "{message}");
    assert!(
        message.contains("compiler checks and optimisations wait"),
        "{message}"
    );
    assert!(
        message.contains("highlighting read the plain registry"),
        "{message}"
    );
}
