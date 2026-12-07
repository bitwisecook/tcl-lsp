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

use std::io::Write;

use cyclonedx_bom::errors::JsonWriteError;
use cyclonedx_bom::external_models::{normalized_string::NormalizedString, uri::Uri};
use cyclonedx_bom::models::advisory::{Advisories, Advisory};
use cyclonedx_bom::models::bom::{Bom, SpecVersion};
use cyclonedx_bom::models::component::{Classification, Component, Components};
use cyclonedx_bom::models::property::{Properties, Property};
use cyclonedx_bom::models::vulnerability::{Vulnerabilities, Vulnerability};
use cyclonedx_bom::models::vulnerability_analysis::{
    ImpactAnalysisJustification, ImpactAnalysisState, VulnerabilityAnalysis,
};
use cyclonedx_bom::models::vulnerability_target::{VulnerabilityTarget, VulnerabilityTargets};

use super::{Assessment, Finding, Justification, State};

/// Write device-scoped assessments as a `CycloneDX` 1.6 VEX JSON document.
///
/// # Errors
///
/// Returns the SDK's error if the document cannot be serialised or written.
pub fn write_cyclonedx<W: Write>(
    assessments: &[Assessment],
    writer: &mut W,
) -> Result<(), JsonWriteError> {
    let mut components = Vec::new();
    let mut vulnerabilities = Vec::new();

    for (i, assessment) in assessments.iter().enumerate() {
        let reference = format!("bigip-{}", i + 1);
        let mut component = Component::new(
            Classification::Firmware,
            "BIG-IP",
            assessment.version.as_deref().unwrap_or_default(),
            Some(reference.clone()),
        );
        if assessment.version.is_none() {
            component.version = None;
        }
        component.group = Some(NormalizedString::new("F5"));
        component.properties = Some(Properties(vec![Property::new(
            "tcl-lsp:bigip:snapshot",
            &assessment.name,
        )]));
        components.push(component);
        vulnerabilities.extend(
            assessment
                .findings
                .iter()
                .map(|finding| vulnerability(finding, &reference)),
        );
    }

    Bom {
        components: Some(Components(components)),
        vulnerabilities: Some(Vulnerabilities(vulnerabilities)),
        spec_version: SpecVersion::V1_6,
        ..Bom::default()
    }
    .output_as_json(writer, SpecVersion::V1_6)
}

fn vulnerability(finding: &Finding, reference: &str) -> Vulnerability {
    let state = match finding.analysis.state {
        State::Exploitable => ImpactAnalysisState::Exploitable,
        State::InTriage => ImpactAnalysisState::InTriage,
        State::NotAffected => ImpactAnalysisState::NotAffected,
    };
    let justification = finding
        .analysis
        .justification
        .map(|justification| match justification {
            Justification::RequiresConfiguration => {
                ImpactAnalysisJustification::RequiresConfiguration
            }
        });
    let mut analysis = VulnerabilityAnalysis::new(Some(state), justification, None);
    analysis.detail = Some(finding.analysis.detail.clone());

    let mut vulnerability = Vulnerability::new(Some(format!("{reference}-{}", finding.id)));
    vulnerability.id = Some(NormalizedString::new(&finding.id));
    vulnerability.advisories = Some(Advisories(vec![Advisory::new(Uri::new(&finding.advisory))]));
    vulnerability.vulnerability_analysis = Some(analysis);
    vulnerability.vulnerability_targets =
        Some(VulnerabilityTargets(vec![VulnerabilityTarget::new(
            reference.to_owned(),
        )]));
    vulnerability
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vex::{Coverage, assess, bundled_rules};
    use cyclonedx_bom::validation::Validate;

    #[test]
    fn cyclonedx_keeps_devices_separate_for_the_same_cve() {
        let absent = assess(
            "one.scf",
            "#TMSH-VERSION: 16.1.3\nsys provision afm { level none }",
            bundled_rules(),
            Coverage::Partial,
        );
        let unknown = assess(
            "two.scf",
            "#TMSH-VERSION: 16.1.3\nsys provision ltm { level nominal }",
            bundled_rules(),
            Coverage::Partial,
        );
        let mut json = Vec::new();
        write_cyclonedx(&[absent, unknown], &mut json).unwrap();

        let bom = Bom::parse_from_json(json.as_slice()).unwrap();
        assert_eq!(bom.spec_version, SpecVersion::V1_6);
        assert!(bom.validate_version(SpecVersion::V1_6).passed());
        let components = bom.components.unwrap().0;
        let findings = bom.vulnerabilities.unwrap().0;
        assert_eq!(components.len(), 2);
        assert_eq!(findings.len(), 2);
        let first = findings[0].vulnerability_analysis.as_ref().unwrap();
        assert_eq!(first.state, Some(ImpactAnalysisState::NotAffected));
        assert_eq!(
            first.justification,
            Some(ImpactAnalysisJustification::RequiresConfiguration)
        );
        assert_eq!(
            findings[1].vulnerability_analysis.as_ref().unwrap().state,
            Some(ImpactAnalysisState::InTriage)
        );
        for (finding, component) in findings.iter().zip(&components) {
            let target = &finding.vulnerability_targets.as_ref().unwrap().0[0];
            assert_eq!(Some(&target.bom_ref), component.bom_ref.as_ref());
        }
    }
}
