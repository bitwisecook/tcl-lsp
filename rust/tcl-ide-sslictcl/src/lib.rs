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

//! The `SslicTcl` loader's diagnostics, as ordinary document diagnostics.
//!
//! `tcl_sslictcl::dsl::load_with_diagnostics` is the authoring-grade entry
//! point to the `.sslictcl` vocabulary: it recovers past a bad declaration
//! and reports every problem it finds as a [`DslDiagnostic`] carrying a
//! published `SSLIC1xxx` code and a byte `Span` into the document. Those
//! are exactly the facts an editor squiggle needs, so this module is a
//! projection and nothing more — it maps one loader diagnostic to one
//! [`Finding`], the shape every producer hands the policy step, and lets
//! the adapters' span lift give it a UTF-16-correct range. It applies no
//! policy: the disabled set and the directives reach these codes through
//! [`tcl_ide_diagnostics::diagnostic_policy::apply`] like every other code.
//!
//! Nothing here names a declaration. The vocabulary lives in
//! `tcl_sslictcl::vocabulary` (for the loader) and in the `sslictcl` registry
//! pack (for the editor surfaces); a word added to either is visible here the
//! moment the loader reports on it.
//!
//! [`DslDiagnostic`]: tcl_sslictcl::dsl::DslDiagnostic

use tcl_core_types::{DiagCode, Severity};
use tcl_dialect::DialectProfile;
use tcl_sslictcl::dsl::{DslSeverity, load_with_diagnostics};

use tcl_ide_diagnostics::diagnostic_policy::{Finding, Overlap, OverlapOwner, OverlapScope};
use tcl_ide_diagnostics::diagnostic_report::{DocumentSource, FindingSource};
use tcl_model::diagnostic::{Diagnostic, Producer};

/// The authoring surface package the `sslictcl` environment carries.
///
/// The routing key, read off the resolved environment rather than compared
/// against a dialect *name*: aliases (`sslic-tcl`, `tls-sslictcl`) are folded
/// in by resolution, exactly as the BIG-IP dispatch reads `bigip`.
const SURFACE_PACKAGE: &str = "sslictcl";

/// Whether documents of `dialect` are `SslicTcl` declarations — i.e. whether
/// [`diagnostics`] applies to them.
///
/// The resolved environment's authoring point, not a name test: a document
/// reaches the `sslictcl` environment through its extension, its editor
/// language id, an alias, or the `sslictcl VERSION` content signature, and all
/// four answer the same authoring surface.
#[must_use]
fn applies_to(dialect: &DialectProfile) -> bool {
    tcl_registry::model::static_document_context_for_profile(dialect)
        .authoring_query()
        .carries(SURFACE_PACKAGE)
}

/// Every loader diagnostic `source` produces, as findings.
///
/// Nothing is filtered: the caller decides *whether* to ask
/// ([`applies_to`]), and the policy step decides what shows. This function
/// assumes the document is a `.sslictcl` one and does not re-check.
#[must_use]
pub fn diagnostics(source: &str) -> Vec<Finding> {
    load_with_diagnostics(source)
        .diagnostics
        .into_iter()
        .map(|d| {
            let severity = match d.severity {
                DslSeverity::Error => Severity::Error,
                DslSeverity::Warning => Severity::Warning,
                DslSeverity::Hint => Severity::Hint,
            };
            Finding {
                diagnostic: Diagnostic::new(
                    Producer::SslicTcl,
                    d.code,
                    d.range,
                    d.message,
                    severity,
                ),
                data: None,
            }
        })
        .collect()
}

/// The analyser codes a `.sslictcl` document's loader supersedes.
///
/// W123 answers "is this word a command that exists?". The question needs a
/// word in the head position of a script that will be **evaluated**, and the
/// defining property of this environment is that its documents never are —
/// the loader walks the syntax tree and constructs no interpreter, so a
/// `.sslictcl` document contains declarations and no calls at all. The
/// unrecognised word the analyser sees is an unknown *declaration*, and the
/// loader already says so with far better information than an edit-distance
/// guess: `SSLIC1101` where an open block preserves it as a forwards-
/// compatibility extension, `SSLIC1007` where a closed block rejects it.
/// Publishing both puts two hints on one word that disagree about what it is,
/// and the W123 one carries a "did you mean …?" quick-fix that would rewrite
/// a deliberately-preserved extension into a declaration.
///
/// Every other analyser verdict stands: an arity error on a declared member
/// (`hostname a b c` → `E003`) is still an arity error, and the syntax and
/// style codes are unaffected.
///
/// This is a **dialect** policy — it names no declaration, and it holds for
/// every word in the document rather than a list of them. The policy step
/// reads it as the dialect's overlap entry
/// ([`tcl_ide_diagnostics::diagnostic_policy::dialect_overlaps`]): the loader owns each
/// code document-wide, whether or not it emitted a finding of its own.
pub const SUPERSEDED_ANALYSER_CODES: &[DiagCode] = &[DiagCode::W123];

/// Editor contributions for the declaration authoring surface.
pub struct SslicTcl;

impl FindingSource for SslicTcl {
    fn findings(&self, document: &DocumentSource<'_>) -> Vec<Finding> {
        if applies_to(document.dialect) {
            diagnostics(document.analysis_text)
        } else {
            Vec::new()
        }
    }

    fn overlaps(&self, dialect: &DialectProfile) -> Vec<Overlap> {
        if !applies_to(dialect) {
            return Vec::new();
        }
        SUPERSEDED_ANALYSER_CODES
            .iter()
            .map(|&superseded| Overlap {
                owner: OverlapOwner::Producer(Producer::SslicTcl),
                superseded,
                scope: OverlapScope::Document,
            })
            .collect()
    }
}

/// Sources registered by hosts that include the `ssl::tcl` declaration surface.
pub const FINDING_SOURCES: &[&dyn FindingSource] = &[&SslicTcl];
