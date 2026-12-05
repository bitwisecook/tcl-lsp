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

//! Readonly source occurrences of a selected local method.

use super::callback_targets::authored_callback_reference_spans;
use super::readonly_references::{
    MemberOccurrenceCensus, ReadonlyReferenceReport, readonly_reference_report,
};
use super::unentered_callbacks::unentered_callback_reference_spans;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_names::method_symbol::{self, OriginalMethodCandidate};
use tcl_ide_names::next_dispatch::scan_next_dispatch_sites;
use tcl_lexer::{SourceImage, Span};

/// Local source selector references to the same canonical declaration. Each
/// consumer retains its own complete current image/configuration; captured
/// prefix identity remains separate from an entered future callback.
#[must_use]
pub fn local_reference_spans(
    source: &str,
    analysis: &AnalysisResult,
    target: &OriginalMethodCandidate,
    include_declaration: bool,
) -> Vec<Span> {
    let Some(mut spans) = method_symbol::local_selector_reference_spans(
        source,
        analysis,
        target,
        include_declaration,
    ) else {
        return Vec::new();
    };
    spans.extend(authored_callback_reference_spans(source, analysis, target));
    spans.sort_by_key(|span| (span.start(), span.end()));
    spans.dedup();
    spans
}

/// Reporting-only source occurrences under an exact canonical member identity.
/// Conditional body references cannot enter the legacy edit-span inventory.
#[must_use]
pub fn readonly_local_reference_report(
    source: &str,
    analysis: &AnalysisResult,
    target: &OriginalMethodCandidate,
    include_declaration: bool,
    member_occurrence_census: Option<MemberOccurrenceCensus>,
) -> Option<ReadonlyReferenceReport> {
    // The readonly identity checks both the local owner and source currency.
    let identity =
        tcl_ide_names::declarations::member_candidate_identity("", source, analysis, target)?;
    let mut report =
        readonly_reference_report(&identity, source, analysis, true, member_occurrence_census)?;
    report.extend(local_reference_spans(
        source,
        analysis,
        target,
        include_declaration,
    ));
    report.extend(unentered_callback_reference_spans(source, analysis, target));
    // `next` / `nextto` written inside this declaration's own body are
    // polymorphic references to it. They are keywords that never spell the
    // member name, so they are reported here only and never enter the edit
    // inventory above. The body must belong to this current document.
    if target.declaration_image() == &SourceImage::document(source) {
        report.extend(scan_next_dispatch_sites(
            source,
            analysis,
            target.method().metadata().body_span,
        ));
    }
    Some(report)
}
