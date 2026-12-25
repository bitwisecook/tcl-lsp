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

//! The **F5 evidence layer**: which BIG-IP build a fact was measured on,
//! in which execution context, with what provenance — and the hermetic
//! conformance corpus that keeps the model honest about it.
//!
//! The model this implements is the F5 evidence layer and probe contract in
//! `docs/design/registry/dialect-and-package-registry-redesign.md`, its resolution
//! rulings in `dialect-and-package-registry-centralisation.md`, and the live
//! transcript in `docs/design/f5/bigip-irule-parser-measurements.md`. Section
//! references in this module (`§4a`, `§4b`, `§8`, …) are that measurements
//! document unless said otherwise.
//!
//! Three layers, and the direction of dependence matters:
//!
//! - [`execution_context`] — [`BigIpExecutionContext`]: seven independent
//!   contexts, including iCall; APL and its Tcl callbacks are unmeasured.
//! - [`evidence`] — [`EmbeddedRuntimeEvidence`], the F2 truth records:
//!   `(context, BIG-IP build, fact, provenance)`. An unmeasured build
//!   resolves to [`EvidenceResolution::Unknown`] or to an explicitly
//!   labelled [`EvidenceResolution::NearestKnownAssistance`], never to a
//!   silent guess — and assistance never crosses a context boundary.
//! - [`corpus`] — the R11 conformance corpus: hermetic vectors derived
//!   from the checked-in transcripts (`scripts/dev/bigip-probes/`), each
//!   row citing its measurements section, each tested against the model so
//!   that a model change contradicting measured behaviour fails a test
//!   rather than shipping.
//!
//! Semantic facts require their exact measured build and execution context.
//! Unmeasured releases, restricted-role surfaces and APL contexts remain
//! unknown; nearest-build assistance cannot supply those facts.

/// BIG-IP module owning an embedded iRule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IruleModule {
    /// Local Traffic Manager.
    Ltm,
    /// Global Traffic Manager (BIG-IP DNS).
    Gtm,
}

impl IruleModule {
    /// The module's spelling in a tmsh configuration stanza.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltm => "ltm",
            Self::Gtm => "gtm",
        }
    }
}

pub mod advisories;
pub mod dns_name;
pub use dns_name::{DnsNameGetterValidity, dns_name_getter};

pub mod evidence;
pub mod execution_context;
pub mod measured_calls;
pub mod naming;
pub mod rule_identity;
pub mod storage;
pub use rule_identity::{RuleIdentity, RuleIdentityError, RuleProcedureTarget};

pub use evidence::{
    BigIpBuild, CommandPresence, DiscriminatorBehaviour, EmbeddedRuntimeEvidence,
    EvidenceProvenance, EvidenceResolution, EvidenceSource, GlobalValue, MEASURED_BUILDS,
    PlatformShape, ProbeSetId, RELEASE_DISCRIMINATORS, ResolutionTime, RuntimeFact,
    RuntimeFactKind, UnknownReason, assistance_fact, embedded_runtime_evidence, evidence_for,
    measured_fact,
};
pub use execution_context::{BigIpExecutionContext, ContextMeasurement};

pub use storage::{
    VariableStorageDomain, WorkerExecution, namespace_storage_domain,
    namespace_storage_domain_in_path, runtime_namespaces,
};
