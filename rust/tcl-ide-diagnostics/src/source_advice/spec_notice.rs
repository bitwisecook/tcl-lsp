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

//! Typed source subjects for closed-vocabulary loader notices.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, SourceImage};
use tcl_registry::RegistrySemanticKey;
use tcl_registry::facts::FactView;
use tcl_source::spectcl::SpecPackNoticeSubject;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SpecPackNoticeData {
    pub subject: Arc<SpecPackNoticeSubject>,
    registry: RegistrySemanticKey,
    consumer_config: LexerConfig,
}
#[derive(Default)]
struct Subjects {
    next: u64,
    bytes: usize,
    rows: BTreeMap<u64, SpecPackNoticeData>,
    order: VecDeque<u64>,
}
fn subjects() -> &'static Mutex<Subjects> {
    static SUBJECTS: OnceLock<Mutex<Subjects>> = OnceLock::new();
    SUBJECTS.get_or_init(|| Mutex::new(Subjects::default()))
}
impl SpecPackNoticeData {
    pub fn new(subject: &SpecPackNoticeSubject, analysis: &AnalysisResult) -> Option<Self> {
        let registry = analysis.resolved_registry()?;
        registry.document_grammar()?;
        let config = analysis.body_lexer_config?;
        if !analysis.matches_original_source_image(subject.image(), config) {
            return None;
        }
        Some(Self {
            subject: Arc::new(subject.clone()),
            registry: registry.snapshot().semantic_key(),
            consumer_config: config,
        })
    }
    pub fn to_value(&self) -> serde_json::Value {
        const MAX: usize = 512;
        const MAX_BYTES: usize = 16 * 1024 * 1024;
        let size = self.subject.image().len();
        if size > MAX_BYTES {
            return serde_json::Value::Null;
        }
        let mut s = subjects()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while s.rows.len() >= MAX || s.bytes.saturating_add(size) > MAX_BYTES {
            let Some(old) = s.order.pop_front() else {
                return serde_json::Value::Null;
            };
            if let Some(old) = s.rows.remove(&old) {
                s.bytes = s.bytes.saturating_sub(old.subject.image().len());
            }
        }
        let Some(token) = s.next.checked_add(1) else {
            return serde_json::Value::Null;
        };
        s.next = token;
        s.bytes += size;
        s.rows.insert(token, self.clone());
        s.order.push_back(token);
        serde_json::json!({"kind":"spectcl-source-notice","version":1,"token":token.to_string()})
    }
    pub fn from_value(value: &serde_json::Value, code: &str) -> Option<Self> {
        if code != super::SPEC_PACK_DIAGNOSTIC_CODE
            || value.get("kind")?.as_str()? != "spectcl-source-notice"
            || value.get("version")?.as_u64()? != 1
        {
            return None;
        }
        let token = value.get("token")?.as_str()?.parse::<u64>().ok()?;
        subjects()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .rows
            .get(&token)
            .cloned()
    }
    pub fn matches(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        registry: FactView<'_>,
        diagnostic: &super::ContextDiagnostic,
    ) -> bool {
        let Some(config) = analysis.body_lexer_config else {
            return false;
        };
        let Some(current) = analysis.resolved_registry() else {
            return false;
        };
        let image = SourceImage::document(source);
        if config != self.consumer_config
            || !analysis.matches_original_source_image(&image, config)
            || registry.document_grammar().is_none()
            || self.registry != registry.snapshot().semantic_key()
            || self.registry != current.snapshot().semantic_key()
            || diagnostic.code != super::SPEC_PACK_DIAGNOSTIC_CODE
            || diagnostic.range.start_line != self.subject.line().saturating_sub(1)
            || diagnostic.range.end_line != diagnostic.range.start_line
        {
            return false;
        }
        self.subject.matches_source_site(&image, config)
    }
}
