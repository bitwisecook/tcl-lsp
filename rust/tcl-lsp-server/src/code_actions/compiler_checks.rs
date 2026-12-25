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

//! Compiler findings kept between code-action requests on one analysis.

use std::sync::{Arc, Mutex, PoisonError};

use tcl_db::CompilerDiagnostics;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_registry::facts::FactView;
use tcl_unit::unit_scope::CallSiteEvidence;

/// Documents an editor asks about in turn.
const RECENT: usize = 4;

struct Retained {
    /// Identifies the text, dialect and registry the findings belong to.
    analysis: Arc<AnalysisResult>,
    generic_patterns: Option<Vec<String>>,
    evidence: Option<Arc<CallSiteEvidence>>,
    checks: Arc<CompilerDiagnostics>,
}

/// The compiler findings of the last few analyses, most recent last. An editor
/// asks for code actions on every cursor move, and only an edit changes them.
#[derive(Default)]
pub(crate) struct RecentCompilerChecks(Mutex<Vec<Retained>>);

impl RecentCompilerChecks {
    /// Compiler findings for `analysis` of `text`, reusing a matching result.
    pub(super) fn for_analysis(
        &self,
        text: &str,
        registry: FactView<'_>,
        analysis: &Arc<AnalysisResult>,
        generic_patterns: Option<&Vec<String>>,
        evidence: Option<&Arc<CallSiteEvidence>>,
    ) -> Arc<CompilerDiagnostics> {
        let mut recent = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(position) = recent.iter().position(|retained| {
            Arc::ptr_eq(&retained.analysis, analysis)
                && retained.generic_patterns.as_ref() == generic_patterns
                && retained.evidence.as_ref() == evidence
        }) {
            let retained = recent.remove(position);
            let checks = Arc::clone(&retained.checks);
            recent.push(retained);
            return checks;
        }
        drop(recent);
        let checks = Arc::new(tcl_db::compiler_check_diagnostics_uncached_from_analysis(
            text,
            registry,
            analysis,
            generic_patterns.map(Vec::as_slice),
            evidence.map(Arc::as_ref),
        ));
        let mut recent = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if recent.len() >= RECENT {
            recent.remove(0);
        }
        recent.push(Retained {
            analysis: Arc::clone(analysis),
            generic_patterns: generic_patterns.cloned(),
            evidence: evidence.cloned(),
            checks: Arc::clone(&checks),
        });
        checks
    }
}
