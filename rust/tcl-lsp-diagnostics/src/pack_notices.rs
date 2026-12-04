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

//! Source admission, assembly and publication of `SpecTcl` pack diagnostics.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ls_types::{Diagnostic, Uri};
use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_edit::code_actions as core_code_actions;
use tcl_lsp_documents::path_admission::{DocumentPathAdmission, canonical_file_uri};
use tcl_lsp_workspace::studio_source::StudioSourceSnapshot;
use tcl_registry::CommandRegistry;
use tcl_source_store as vfs;
use tcl_spectcl::pack::LoadedSourceInputs;

use crate::workspace_diagnostic_sources::{
    WorkspaceDiagnosticSourceInputs, WorkspaceDiagnosticSources,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum PackNoticeSourceOwner {
    Saved(vfs::SourcePathOrigin),
    Studio(Arc<DocumentPathAdmission>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PackNoticeEntry {
    diagnostic: Diagnostic,
    source: Arc<str>,
    owner: PackNoticeSourceOwner,
}

/// One loader notice admitted against its saved or Studio source.
pub struct PreparedPackNotice<'a> {
    notice: &'a tcl_spectcl::PackNotice,
    uri: Uri,
    source: Arc<str>,
    owner: PackNoticeSourceOwner,
    // Retain the loader selection path through the batch insert.
    _paths: [PathBuf; 1],
}

impl<'a> PreparedPackNotice<'a> {
    /// Capture the loader's original notice source and check its current image.
    #[must_use]
    pub fn capture(
        notice: &'a tcl_spectcl::PackNotice,
        loader_inputs: &LoadedSourceInputs,
        studio_snapshot: &StudioSourceSnapshot,
        store: &dyn vfs::SourceStore,
    ) -> Option<Self> {
        let uri = canonical_file_uri(&notice.path)?;
        let paths = [notice.path.clone()];
        let (owner, source) = if let Some(mut selected) = loader_inputs.selected(&paths) {
            let (origin, bytes) = selected.pop()?;
            store.validate_source_path_origin(origin).ok()?;
            let source = std::str::from_utf8(bytes).ok()?;
            if !matches!(store.read_to_string(&notice.path), Ok(current) if current == source) {
                return None;
            }
            (
                PackNoticeSourceOwner::Saved(origin.clone()),
                Arc::<str>::from(source),
            )
        } else {
            let (admission, source) = studio_snapshot.source_for_saved_path(&notice.path)?;
            if admission.check_current(store).is_err()
                || !matches!(store.read_to_string(&notice.path), Ok(current) if current.as_str() == source.as_ref())
            {
                return None;
            }
            (PackNoticeSourceOwner::Studio(admission), source)
        };
        if let Some(subject) = &notice.subject
            && !subject
                .image()
                .try_text()
                .is_ok_and(|image| image == source.as_ref())
        {
            return None;
        }
        Some(Self {
            notice,
            uri,
            source,
            owner,
            _paths: paths,
        })
    }

    /// The retained subject the host can analyse for code-action data.
    #[must_use]
    pub fn analysis_input(&self) -> Option<(&Uri, &str)> {
        let source = self.notice.subject.as_ref()?.image().try_text().ok()?;
        Some((&self.uri, source))
    }
}

/// The admitted notices from one pack reload, grouped by diagnostic URI.
#[derive(Clone, Default)]
pub struct PackNoticeBatch {
    entries: HashMap<Uri, Vec<PackNoticeEntry>>,
}

impl PackNoticeBatch {
    /// Render an admitted notice with the host's analysis of its subject.
    pub fn insert(&mut self, prepared: PreparedPackNotice<'_>, analysis: Option<&AnalysisResult>) {
        let notice = prepared.notice;
        let data = notice
            .subject
            .as_ref()
            .zip(analysis)
            .and_then(|(subject, analysis)| {
                core_code_actions::ContextDiagnosticData::from_spec_pack_notice(subject, analysis)
                    .map(|data| data.to_value())
            });
        let diagnostic = pack_notice_diagnostic(notice, data);
        self.entries
            .entry(prepared.uri)
            .or_default()
            .push(PackNoticeEntry {
                diagnostic,
                source: prepared.source,
                owner: prepared.owner,
            });
    }

    /// URIs the host needs to check against its diagnostics settings.
    pub fn uris(&self) -> impl Iterator<Item = &Uri> {
        self.entries.keys()
    }

    /// Omit notices for a URI whose diagnostics the host has disabled.
    pub fn remove(&mut self, uri: &Uri) {
        self.entries.remove(uri);
    }

    /// The retained source used to assemble a report for a closed pack.
    #[must_use]
    pub fn first_source(&self, uri: &Uri) -> Option<&str> {
        Some(self.entries.get(uri)?.first()?.source.as_ref())
    }
}

#[derive(Default)]
struct PackNoticePublication {
    seq: u64,
    packs: Option<Arc<tcl_spectcl::PackSet>>,
    overlays: Vec<Arc<CommandRegistry>>,
    by_uri: HashMap<Uri, Vec<PackNoticeEntry>>,
    /// The discovered files the loader read, and the trust it read them under:
    /// what the loader needs to read an open buffer as the same pack file.
    files: Vec<tcl_spectcl::PackFile>,
    workspace_trust: tcl_dialect::model::WorkspaceTrust,
}

/// Existing source and selected provider/publication owners for one notice merge.
#[derive(Clone, Copy)]
pub struct PackNoticeContext<'a> {
    pub uri: &'a Uri,
    pub source: &'a str,
    pub pack_seq: u64,
    pub packs: &'a Arc<tcl_spectcl::PackSet>,
    pub registry: &'a Arc<CommandRegistry>,
    pub store: &'a dyn vfs::SourceStore,
}

/// The loader's notices for `buffer` read as the pack file `uri` names, as
/// wire diagnostics at the buffer's own positions. Empty when the file is not
/// a discovered pack file the buffer can stand in for (a Spec Studio session
/// source keeps the exact-source rule).
fn buffer_pack_notices(
    notices: &PackNoticePublication,
    uri: &Uri,
    buffer: &str,
) -> Vec<Diagnostic> {
    let Some(file) = notices.files.iter().find(|file| {
        file.tier != tcl_spectcl::Tier::StudioOverride
            && canonical_file_uri(&file.path).as_ref() == Some(uri)
    }) else {
        return Vec::new();
    };
    let trust = file.tier.trust_under(notices.workspace_trust);
    tcl_spectcl::pack::check_buffer(file.clone(), buffer, trust)
        .iter()
        .map(|notice| pack_notice_diagnostic(notice, None))
        .collect()
}

/// Current pack diagnostics and the loader and registry owners that issued them.
#[derive(Default)]
pub struct PackNotices {
    publication: Mutex<PackNoticePublication>,
}

impl PackNotices {
    /// Merge pack notices only when their loader image and installed registry
    /// are the exact owners used by this document report.
    #[must_use]
    pub fn with_pack_notices(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
    ) -> Vec<Diagnostic> {
        self.with_pack_notices_during(context, diagnostics, |diagnostics| diagnostics)
    }

    /// Rejoin the selected provider source while the synchronous publication
    /// callback commits the assembled diagnostic set.
    pub fn with_pack_notices_during<R>(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
        publish: impl FnOnce(Vec<Diagnostic>) -> R,
    ) -> R {
        self.publish_during(
            context,
            diagnostics,
            &WorkspaceDiagnosticSourceInputs::default(),
            publish,
        )
        .expect("empty required source set always admits base publication")
    }

    /// Publish with the workspace sources required by the base report and
    /// any current pack notices under the same provider source guard.
    pub fn with_pack_notices_and_sources_during<Dependencies, R>(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
        required: &WorkspaceDiagnosticSources<Dependencies>,
        publish: impl FnOnce(Vec<Diagnostic>) -> R,
    ) -> Option<R> {
        let required = required.inputs(context.store).ok()?;
        self.publish_during(context, diagnostics, &required, publish)
    }

    fn publish_during<R>(
        &self,
        context: PackNoticeContext<'_>,
        diagnostics: Vec<Diagnostic>,
        required: &WorkspaceDiagnosticSourceInputs<'_>,
        publish: impl FnOnce(Vec<Diagnostic>) -> R,
    ) -> Option<R> {
        let PackNoticeContext {
            uri,
            source,
            pack_seq,
            packs,
            registry,
            store,
        } = context;
        let mut publish = Some(publish);
        let mut diagnostics = Some(diagnostics);
        let notices = self
            .publication
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if notices.seq != pack_seq
            || !notices
                .packs
                .as_ref()
                .is_some_and(|published| Arc::ptr_eq(published, packs))
            || !notices
                .overlays
                .iter()
                .any(|overlay| Arc::ptr_eq(overlay, registry))
        {
            return required.publish_base(store, &mut publish, &mut diagnostics);
        }
        let entries: Vec<_> = notices.by_uri.get(uri).into_iter().flatten().collect();
        let matching: Vec<_> = entries
            .iter()
            .copied()
            .filter(|notice| notice.source.as_ref() == source)
            .collect();
        // The buffer is ahead of the saved file the standing notices were read
        // from. A notice read from the saved image is dropped once the buffer
        // differs, and the loader's own reading of the buffer replaces it, at
        // buffer positions (README ruling 18 Nov).
        let buffer_notices = if matching.is_empty() && !entries.is_empty() {
            buffer_pack_notices(&notices, uri, source)
        } else {
            Vec::new()
        };
        if matching.is_empty() && buffer_notices.is_empty() {
            return required.publish_base(store, &mut publish, &mut diagnostics);
        }
        let saved_sources: Vec<_> = matching
            .iter()
            .filter_map(|notice| match &notice.owner {
                PackNoticeSourceOwner::Saved(origin) => Some((origin, notice.source.as_bytes())),
                PackNoticeSourceOwner::Studio(_) => None,
            })
            .collect();
        let mut studio_sources = Vec::new();
        let mut studio_inputs_available = true;
        for notice in &matching {
            if let PackNoticeSourceOwner::Studio(admission) = &notice.owner {
                if let Ok(path) = admission.current_saved_source_path(store) {
                    studio_sources.push((path, notice.source.as_bytes()));
                } else {
                    studio_inputs_available = false;
                    break;
                }
            }
        }
        let extra: Vec<_> = if matching.is_empty() {
            buffer_notices
        } else {
            matching
                .iter()
                .map(|notice| notice.diagnostic.clone())
                .collect()
        };
        let mut result = None;
        let mut commit = || {
            let mut assembled = diagnostics.take().expect("base report is available");
            assembled.extend(extra.iter().cloned());
            result = Some(publish.take().expect("publication callback is available")(
                assembled,
            ));
        };
        studio_sources.extend(required.saved.iter().copied());
        let checked = if !studio_inputs_available {
            Err(vfs::SourceUriPathUnavailable::ProviderUnavailable)
        } else if required.mappings.is_empty() {
            store.with_current_saved_source_inputs(&studio_sources, &saved_sources, &mut commit)
        } else {
            store.with_current_source_inputs(
                &required.mappings,
                &studio_sources,
                &saved_sources,
                &mut commit,
            )
        };
        if studio_inputs_available && checked.is_ok() {
            if let Some(result) = result {
                return Some(result);
            }
            unreachable!("a successful provider callback publishes exactly once");
        }
        required.publish_base(store, &mut publish, &mut diagnostics)
    }

    /// Replace the standing pack notices with a loader-backed publication and
    /// report every URI whose assembled report needs refreshing.
    pub fn set_pack_notices(
        &self,
        seq: u64,
        packs: Arc<tcl_spectcl::PackSet>,
        overlays: Vec<Arc<CommandRegistry>>,
        batch: PackNoticeBatch,
        files: Vec<tcl_spectcl::PackFile>,
        workspace_trust: tcl_dialect::model::WorkspaceTrust,
    ) -> Vec<Uri> {
        let by_uri = batch.entries;
        let mut notices = self
            .publication
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let publication_changed = notices.seq != seq
            || notices
                .packs
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, &packs))
            || notices.overlays.len() != overlays.len()
            || notices
                .overlays
                .iter()
                .zip(&overlays)
                .any(|(old, fresh)| !Arc::ptr_eq(old, fresh));
        let mut touched: Vec<Uri> = notices
            .by_uri
            .keys()
            .filter(|uri| !by_uri.contains_key(*uri) || publication_changed)
            .cloned()
            .collect();
        touched.extend(
            by_uri
                .iter()
                .filter(|(uri, fresh)| {
                    publication_changed || notices.by_uri.get(*uri) != Some(*fresh)
                })
                .map(|(uri, _)| uri.clone()),
        );
        *notices = PackNoticePublication {
            seq,
            packs: Some(packs),
            overlays,
            by_uri,
            files,
            workspace_trust,
        };
        touched.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        touched.dedup();
        touched
    }
}

/// The wire diagnostic for a loader notice, positioned by its own subject.
fn pack_notice_diagnostic(
    notice: &tcl_spectcl::PackNotice,
    data: Option<serde_json::Value>,
) -> ls_types::Diagnostic {
    use ls_types::{Diagnostic, DiagnosticSeverity, NumberOrString};

    let severity = match notice.severity {
        tcl_spectcl::pack::Severity::Warning => DiagnosticSeverity::WARNING,
        tcl_spectcl::pack::Severity::Information => DiagnosticSeverity::INFORMATION,
    };
    Diagnostic {
        range: whole_line_range(notice),
        severity: Some(severity),
        code: Some(NumberOrString::String(
            core_code_actions::SPEC_PACK_DIAGNOSTIC_CODE.to_owned(),
        )),
        source: Some("tcl-lsp".to_owned()),
        message: format!("{}: {}", notice.context, notice.message),
        data,
        ..Diagnostic::default()
    }
}

/// Whole-line presentation from the loader's retained source subject.
/// Notices without an original line subject use the whole-file anchor.
fn whole_line_range(notice: &tcl_spectcl::PackNotice) -> ls_types::Range {
    use ls_types::{Position, Range};
    let Some(subject) = notice.subject.as_ref() else {
        return Range::default();
    };
    let Ok(source) = subject.image().try_text() else {
        return Range::default();
    };
    if notice.line == 0 || notice.line != subject.line() {
        return Range::default();
    }
    let index = tcl_lexer::LineIndex::new_lsp(source);
    let line = index.position_at_utf16(subject.span().start(), source).line;
    let end = index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(u32::MAX), source);
    let end = index.position_at_utf16(end, source);
    Range {
        start: Position::new(line, 0),
        end: Position::new(end.line, end.character.get()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ls_types::{Position, Range};

    use super::whole_line_range;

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
        assert_eq!(range.start, Position::new(1, 0));
        assert_eq!(range.end, Position::new(1, 7));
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
        assert_eq!(range.start, Position::new(2, 0));
        assert_eq!(range.end, Position::new(2, 9));
    }
}
