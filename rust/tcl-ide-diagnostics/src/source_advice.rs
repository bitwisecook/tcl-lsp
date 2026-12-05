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

//! Source advice retained across diagnostic publication and editor requests.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::compiler_checks::Diagnostic;
use tcl_ide_model::positions::{LspRange, span_to_range};
use tcl_lexer::{LineIndex, SourceImage};
use tcl_registry::facts::FactView;
use tcl_source::spectcl::SpecPackNoticeSubject;

mod spec_notice;
use spec_notice::SpecPackNoticeData;

/// The code shared by pack notice publishers and their source actions.
pub const SPEC_PACK_DIAGNOSTIC_CODE: &str = "SPECTCL";

/// A diagnostic supplied in the code-action request context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextDiagnostic {
    /// Diagnostic code (e.g. `IRULE3001`).
    pub code: String,
    /// Human-readable message, with no identity or edit authority.
    pub message: String,
    /// Actual compiler-issued source subject, when preserved by the publisher.
    pub data: Option<ContextDiagnosticData>,
    /// The diagnostic's range.
    pub range: LspRange,
}

/// A compiler-issued context diagnostic. Its rendered message carries no
/// identity. Wire values only reselect an existing bounded retained subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextDiagnosticData {
    diagnostic: Option<Arc<Diagnostic>>,
    notice: Option<SpecPackNoticeData>,
}

#[derive(Default)]
struct RetainedSubjects {
    next: u64,
    bytes: usize,
    entries: BTreeMap<u64, ContextDiagnosticData>,
    order: VecDeque<u64>,
}

fn subjects() -> &'static Mutex<RetainedSubjects> {
    static SUBJECTS: OnceLock<Mutex<RetainedSubjects>> = OnceLock::new();
    SUBJECTS.get_or_init(|| Mutex::new(RetainedSubjects::default()))
}

impl ContextDiagnosticData {
    /// Retain the actual compiler diagnostic without parsing its message.
    #[must_use]
    pub fn from_compiler_diagnostic(diagnostic: &Diagnostic) -> Option<Self> {
        let context = diagnostic.evidence.source_context.as_ref()?;
        if context.context_action_tier()
            == tcl_diagnostics::compiler_checks::ContextActionTier::None
        {
            return None;
        }
        if diagnostic.span.start() > diagnostic.span.end()
            || diagnostic.span.end() as usize > context.image().len()
        {
            return None;
        }
        Some(Self {
            diagnostic: Some(Arc::new(diagnostic.clone())),
            notice: None,
        })
    }

    /// Retain the actual loader-issued typed source notice, without its prose.
    #[must_use]
    pub fn from_spec_pack_notice(
        subject: &tcl_source::spectcl::SpecPackNoticeSubject,
        analysis: &AnalysisResult,
    ) -> Option<Self> {
        Some(Self {
            diagnostic: None,
            notice: Some(SpecPackNoticeData::new(subject, analysis)?),
        })
    }
    /// Process-local source-advice handle. Missing or evicted handles abstain.
    #[must_use]
    pub fn to_value(&self) -> serde_json::Value {
        const MAX_SUBJECTS: usize = 512;
        const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;
        if let Some(notice) = &self.notice {
            return notice.to_value();
        }
        let Some(diagnostic) = &self.diagnostic else {
            return serde_json::Value::Null;
        };
        let mut retained = subjects()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let size = diagnostic
            .evidence
            .source_context
            .as_ref()
            .map_or(0, |context| context.image().len());
        if size > MAX_SOURCE_BYTES {
            return serde_json::Value::Null;
        }
        while retained.entries.len() >= MAX_SUBJECTS
            || retained.bytes.saturating_add(size) > MAX_SOURCE_BYTES
        {
            let Some(old) = retained.order.pop_front() else {
                return serde_json::Value::Null;
            };
            if let Some(old) = retained.entries.remove(&old) {
                retained.bytes = retained.bytes.saturating_sub(
                    old.diagnostic
                        .as_ref()
                        .and_then(|diagnostic| diagnostic.evidence.source_context.as_ref())
                        .map_or(0, |context| context.image().len()),
                );
            }
        }
        let Some(token) = retained.next.checked_add(1) else {
            return serde_json::Value::Null;
        };
        retained.next = token;
        retained.bytes += size;
        retained.entries.insert(token, self.clone());
        retained.order.push_back(token);
        serde_json::json!({ "kind":"tcl-source-diagnostic", "version":1, "token":token.to_string() })
    }

    /// Select an existing issuer subject; arbitrary JSON cannot construct one.
    #[must_use]
    pub fn from_value(value: &serde_json::Value, code: &str) -> Option<Self> {
        if let Some(check) = crate::check_payload::CheckPayloadData::from_value(value, code) {
            return Self::from_value(check.source_advice()?, code);
        }
        if value.get("kind")?.as_str()? == "spectcl-source-notice" {
            return Some(Self {
                diagnostic: None,
                notice: Some(SpecPackNoticeData::from_value(value, code)?),
            });
        }
        if value.get("kind")?.as_str()? != "tcl-source-diagnostic"
            || value.get("version")?.as_u64()? != 1
        {
            return None;
        }
        let token = value.get("token")?.as_str()?.parse::<u64>().ok()?;
        let retained = subjects()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let subject = retained.entries.get(&token)?;
        (subject.diagnostic.as_ref()?.code.as_str() == code).then(|| subject.clone())
    }
}

impl ContextDiagnostic {
    /// Reselect a compiler diagnostic for this exact source, analysis and range.
    #[must_use]
    pub fn current_compiler_diagnostic(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        registry: FactView<'_>,
    ) -> Option<&Diagnostic> {
        let diagnostic = self.data.as_ref()?.diagnostic.as_deref()?;
        let context = diagnostic.evidence.source_context.as_ref()?;
        let config = analysis.body_lexer_config?;
        let current_registry = analysis.resolved_registry()?;
        (diagnostic.code.as_str() == self.code
            && context.image() == &SourceImage::document(source)
            && context.lexer_config() == config
            && context.registry().semantic_key() == registry.snapshot().semantic_key()
            && context.registry().semantic_key() == current_registry.snapshot().semantic_key()
            && analysis.resolved_input.as_ref() == Some(context.analysis_input())
            && analysis.matches_original_source_image(context.image(), config)
            && span_to_range(source, &LineIndex::new(source), diagnostic.span) == self.range)
            .then_some(diagnostic)
    }

    /// Reselect a loader-issued notice for the current source and analysis.
    #[must_use]
    pub fn current_spec_pack_notice(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        registry: FactView<'_>,
    ) -> Option<&SpecPackNoticeSubject> {
        let notice = self.data.as_ref()?.notice.as_ref()?;
        notice
            .matches(source, analysis, registry, self)
            .then_some(notice.subject.as_ref())
    }
}
