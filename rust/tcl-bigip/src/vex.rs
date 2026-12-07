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

//! Advisory-driven `CycloneDX` VEX for a single BIG-IP snapshot at a time.

use std::collections::HashSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tcl_registry::bigip::{default_registry, provisioning_enabled};
use tcl_registry::profile_defaults::BigipVersion;

use crate::model::ModelObject;
use crate::parser::BigipConfig;
use crate::parser::driver::parse_blocks;
use crate::parser::helpers::{parse_properties, scan_blocks, unquote};

#[cfg(feature = "vex-export")]
mod export;
#[cfg(feature = "vex-export")]
pub use export::write_cyclonedx;

/// A validated JSON array of advisory rules.
#[derive(Debug, Deserialize)]
#[serde(try_from = "Vec<Rule>")]
pub struct Rules(Vec<Rule>);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Rule {
    id: String,
    advisory: String,
    affected: Vec<AffectedRange>,
    requires: Vec<Requirement>,
    #[serde(default)]
    match_is_exploitable: bool,
}

#[derive(Debug, Deserialize)]
#[serde(try_from = "VersionBounds")]
struct AffectedRange {
    min: BigipVersion,
    before: BigipVersion,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VersionBounds {
    min: String,
    before: String,
}

impl TryFrom<VersionBounds> for AffectedRange {
    type Error = String;

    fn try_from(bounds: VersionBounds) -> Result<Self, Self::Error> {
        let min = strict_version(&bounds.min)
            .ok_or_else(|| format!("invalid affected version minimum {:?}", bounds.min))?;
        let before = strict_version(&bounds.before)
            .filter(|before| *before > min)
            .ok_or_else(|| {
                format!(
                    "invalid exclusive affected version bound {:?}",
                    bounds.before
                )
            })?;
        Ok(Self { min, before })
    }
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    deny_unknown_fields,
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum Requirement {
    ModuleProvisioned {
        module: String,
    },
    OptionConfigured {
        module: String,
        object_type: String,
        property: String,
        equals: Option<String>,
        #[serde(default)]
        missing_is_safe: bool,
    },
}

impl TryFrom<Vec<Rule>> for Rules {
    type Error = String;

    fn try_from(advisories: Vec<Rule>) -> Result<Self, Self::Error> {
        if advisories.is_empty() {
            return Err("expected at least one VEX advisory".into());
        }

        let mut ids = HashSet::new();
        for rule in &advisories {
            if !valid_cve(&rule.id) || !ids.insert(&rule.id) {
                return Err(format!("invalid or repeated CVE identifier {:?}", rule.id));
            }
            if !valid_advisory_url(&rule.advisory)
                || rule.affected.is_empty()
                || rule.requires.is_empty()
            {
                return Err(format!(
                    "{} requires an HTTPS advisory URL, affected ranges and prerequisites",
                    rule.id
                ));
            }
            if let Some(requirement) = rule.requires.iter().find(|r| !r.is_valid()) {
                return Err(format!(
                    "{} has an invalid prerequisite {requirement:?}",
                    rule.id
                ));
            }
        }
        Ok(Self(advisories))
    }
}

fn valid_cve(id: &str) -> bool {
    id.strip_prefix("CVE-")
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(year, sequence)| {
            year.len() == 4
                && sequence.len() >= 4
                && year
                    .bytes()
                    .chain(sequence.bytes())
                    .all(|c| c.is_ascii_digit())
        })
}

fn valid_advisory_url(url: &str) -> bool {
    fluent_uri::Uri::parse(url).is_ok_and(|uri| {
        uri.scheme().as_str() == "https"
            && uri.authority().is_some_and(|authority| {
                !authority.host().is_empty() && authority.userinfo().is_none()
            })
    })
}

fn strict_version(value: &str) -> Option<BigipVersion> {
    ((3..=4).contains(&value.split('.').count())
        && value.split('.').all(|part| {
            !part.is_empty()
                && part.bytes().all(|c| c.is_ascii_digit())
                && part.parse::<u16>().is_ok()
        }))
    .then(|| BigipVersion::parse(value))
    .flatten()
}

fn plain_scalar(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'{' | b'}' | b'"' | b'\\'))
}

/// The starter advisories shipped with the tool.
///
/// # Panics
///
/// Panics if the compile-time advisory data is invalid.
#[must_use]
pub fn bundled_rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(include_str!("vex-advisories.json"))
            .expect("bundled BIG-IP VEX rules are validated by tests")
    })
}

/// Configuration evidence from the supplied snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Coverage {
    /// The snapshot may omit partitions, stanzas or configuration files.
    #[default]
    Partial,
    /// The caller verified that all relevant stanzas are in the snapshot.
    Complete,
}

/// `CycloneDX` impact analysis state supported by the evaluator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The version and all prerequisites match a conclusive advisory rule.
    Exploitable,
    /// Evidence is missing or the advisory requires further review.
    InTriage,
    /// A required configuration prerequisite is ruled out.
    NotAffected,
}

/// An advisory and its analysis for one device.
#[derive(Debug, Serialize)]
pub struct Finding {
    /// CVE identifier.
    pub id: String,
    /// Source advisory URL.
    pub advisory: String,
    /// `CycloneDX` impact analysis.
    pub analysis: Analysis,
}

/// The state and evidence serialised in the `CycloneDX` vulnerability.
#[derive(Debug, Serialize)]
pub struct Analysis {
    /// `CycloneDX` impact analysis state.
    pub state: State,
    /// Human-readable evidence or reason for triage.
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    justification: Option<Justification>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Justification {
    RequiresConfiguration,
}

/// VEX findings scoped to one named snapshot.
#[derive(Debug, Serialize)]
pub struct Assessment {
    /// Snapshot label.
    pub name: String,
    /// TMOS version, when its top-level headers agree.
    pub version: Option<String>,
    /// One finding per input advisory.
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Evidence {
    Present,
    Absent,
    Unknown,
}

impl Requirement {
    fn is_valid(&self) -> bool {
        match self {
            Self::ModuleProvisioned { module } => {
                !module.is_empty()
                    && module
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            }
            Self::OptionConfigured {
                module,
                object_type,
                property,
                equals,
                ..
            } => {
                default_registry()
                    .get_by_header(module, object_type)
                    .is_some_and(|spec| {
                        spec.properties
                            .iter()
                            .any(|p| p.name == property && p.in_sections.is_empty())
                    })
                    && equals.as_deref().is_none_or(plain_scalar)
            }
        }
    }

    fn evaluate(&self, cfg: &BigipConfig, coverage: Coverage) -> (Evidence, String) {
        match self {
            Self::ModuleProvisioned { module } => {
                let evidence = provisioning(cfg, module);
                let detail = match evidence {
                    Evidence::Present => format!("Module {module} is provisioned"),
                    Evidence::Absent => {
                        format!("Module {module} is explicitly unprovisioned (level none)")
                    }
                    Evidence::Unknown => format!(
                        "Module {module} has missing, unknown or conflicting provisioning evidence"
                    ),
                };
                (evidence, detail)
            }
            Self::OptionConfigured {
                module,
                object_type,
                property,
                equals,
                missing_is_safe,
            } => {
                let candidates = cfg.generic_objects.iter().filter_map(|(_, obj)| {
                    (obj.module == *module && obj.object_type == *object_type).then_some(&obj.body)
                });
                let (evidence, configured) = option_evidence(
                    candidates,
                    property,
                    equals.as_deref(),
                    *missing_is_safe,
                    coverage,
                );
                let option = format!("{module} {object_type} option {property}");
                let detail = match (evidence, configured) {
                    (Evidence::Present, _) => format!("At least one {option} matches the advisory"),
                    (Evidence::Absent, false) => {
                        format!("The complete snapshot never configures {option}")
                    }
                    (Evidence::Absent, true) => {
                        format!(
                            "The complete snapshot configures {option} only with values outside the advisory condition"
                        )
                    }
                    (Evidence::Unknown, _) => {
                        format!("Insufficient evidence for {option} across the snapshot")
                    }
                };
                (evidence, detail)
            }
        }
    }
}

fn provisioning(cfg: &BigipConfig, module: &str) -> Evidence {
    let mut levels = cfg
        .objects
        .iter()
        .filter_map(|placed| match &placed.object {
            ModelObject::SysProvision(obj) if obj.name == module => {
                Some(match provisioning_enabled(&obj.level) {
                    Some(true) => Evidence::Present,
                    Some(false) => Evidence::Absent,
                    None => Evidence::Unknown,
                })
            }
            _ => None,
        });
    let first = levels.next().unwrap_or(Evidence::Unknown);
    if levels.all(|level| level == first) {
        first
    } else {
        Evidence::Unknown
    }
}

fn option_evidence<'a>(
    candidates: impl Iterator<Item = &'a String>,
    property: &str,
    equals: Option<&str>,
    missing_is_safe: bool,
    coverage: Coverage,
) -> (Evidence, bool) {
    let mut all_excluded = coverage == Coverage::Complete;
    let mut configured = false;
    for body in candidates {
        let properties = parse_properties(body);
        let value = properties.iter().find(|(key, _)| key == property);
        match (value, equals) {
            (Some(_), None) => return (Evidence::Present, true),
            (Some((_, value)), Some(expected)) => {
                configured = true;
                let value = unquote(value);
                if value == expected {
                    return (Evidence::Present, true);
                }
                all_excluded &= plain_scalar(value);
            }
            (None, _) => all_excluded &= missing_is_safe,
        }
    }
    let evidence = if all_excluded {
        Evidence::Absent
    } else {
        Evidence::Unknown
    };
    (evidence, configured)
}

impl Rule {
    fn analyse(&self, cfg: &BigipConfig, coverage: Coverage) -> Analysis {
        let mut unknown = false;
        let mut reasons = Vec::new();
        for requirement in &self.requires {
            let (evidence, detail) = requirement.evaluate(cfg, coverage);
            if evidence == Evidence::Absent {
                return Analysis {
                    state: State::NotAffected,
                    detail: format!("{detail}."),
                    justification: Some(Justification::RequiresConfiguration),
                };
            }
            unknown |= evidence == Evidence::Unknown;
            reasons.push(detail);
        }
        let state = if !unknown && self.match_is_exploitable {
            State::Exploitable
        } else {
            State::InTriage
        };
        if !unknown && !self.match_is_exploitable {
            reasons.push("The advisory requires review beyond these configuration checks".into());
        }
        Analysis {
            state,
            detail: format!("{}.", reasons.join(". ")),
            justification: None,
        }
    }
}

/// Assess the supplied snapshot against the validated advisory rules.
///
/// Only top-level `#TMSH-VERSION:` headers are used. Each snapshot is parsed
/// independently, so device-local provisioning and object evidence never mix.
#[must_use]
pub fn assess(name: &str, source: &str, rules: &Rules, coverage: Coverage) -> Assessment {
    let mut version = None;
    let mut conflicting_version = false;
    let (blocks, complete) = scan_blocks(source, |comment| {
        if let Some(raw) = comment.strip_prefix("#TMSH-VERSION:") {
            let raw = raw.trim();
            if let Some(parsed) = strict_version(raw) {
                let (_, previous) = version.get_or_insert((raw, parsed));
                conflicting_version |= *previous != parsed;
            } else {
                conflicting_version = true;
            }
        }
    });
    if conflicting_version {
        version = None;
    }
    let readable = complete && !blocks.is_empty() && !source.contains('\u{fffd}');
    let cfg = if readable && version.is_some() {
        parse_blocks(source, "Common", blocks)
    } else {
        BigipConfig::default()
    };
    let findings = rules
        .0
        .iter()
        .map(|rule| {
            let gap = match version {
                None => Some("The snapshot has no unambiguous TMOS version."),
                Some(_) if !readable => {
                    Some("The snapshot contains incomplete or unreadable configuration.")
                }
                Some((_, v)) if !rule.affected.iter().any(|r| r.min <= v && v < r.before) => {
                    Some("The TMOS version is outside this rule’s reviewed affected ranges.")
                }
                _ => None,
            };
            let analysis = gap.map_or_else(
                || rule.analyse(&cfg, coverage),
                |detail| Analysis {
                    state: State::InTriage,
                    detail: detail.into(),
                    justification: None,
                },
            );
            Finding {
                id: rule.id.clone(),
                advisory: rule.advisory.clone(),
                analysis,
            }
        })
        .collect();
    Assessment {
        name: name.into(),
        version: version.map(|(raw, _)| raw.into()),
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VERSION: &str = "#TMSH-VERSION: 16.1.3\n";

    fn option_rules(equals: Option<&str>, missing_is_safe: bool) -> Rules {
        serde_json::from_value(json!([{
            "id": "CVE-2099-0001",
            "advisory": "https://example.com/advisory",
            "affected": [{"min":"16.1.0", "before":"16.1.4"}],
            "requires": [{
                "kind":"option_configured", "module":"ltm", "objectType":"virtual",
                "property":"ip-protocol", "equals": equals, "missingIsSafe": missing_is_safe,
            }],
            "matchIsExploitable": true,
        }]))
        .unwrap()
    }

    fn state(config: &str, rules: &Rules, coverage: Coverage) -> State {
        assess("device", &format!("{VERSION}{config}"), rules, coverage).findings[0]
            .analysis
            .state
    }

    #[test]
    fn provisioned_unprovisioned_and_unknown_are_distinct() {
        let rules = bundled_rules();
        let cases = [
            ("sys provision afm { level none }", State::NotAffected),
            ("sys provision afm { level nominal }", State::InTriage),
            ("sys provision ltm { level nominal }", State::InTriage),
            ("sys provision afm {}", State::InTriage),
            ("sys provision afm { level unknown }", State::InTriage),
            (
                "sys provision afm { level none }\nsys provision afm { level nominal }",
                State::InTriage,
            ),
        ];
        for (config, expected) in cases {
            assert_eq!(
                state(config, rules, Coverage::Partial),
                expected,
                "{config}"
            );
        }
        let assessment = assess(
            "device",
            &format!("{VERSION}sys provision afm {{ level custom }}"),
            rules,
            Coverage::Partial,
        );
        assert!(
            assessment.findings[0]
                .analysis
                .detail
                .contains("Module afm is provisioned. The advisory requires review")
        );
    }

    #[test]
    fn option_value_requires_complete_coverage_for_exclusion() {
        let rules = option_rules(Some("udp"), false);
        let safe = "ltm virtual /Common/vs { ip-protocol tcp }";
        let matching = "ltm virtual /Tenant/vs { ip-protocol \"udp\" }";
        assert_eq!(state(safe, &rules, Coverage::Partial), State::InTriage);
        assert_eq!(state(safe, &rules, Coverage::Complete), State::NotAffected);
        assert_eq!(
            state(&format!("{safe}\n{matching}"), &rules, Coverage::Partial),
            State::Exploitable
        );
        assert_eq!(
            state("ltm virtual /Common/vs {}", &rules, Coverage::Complete),
            State::InTriage
        );
        assert_eq!(
            state(
                "ltm virtual /Common/vs { ip-protocol \\udp }",
                &rules,
                Coverage::Complete
            ),
            State::InTriage
        );
    }

    #[test]
    fn missing_option_requires_an_advisory_default_and_complete_coverage() {
        let rules = option_rules(None, true);
        let missing = "ltm virtual /Common/vs {}";
        assert_eq!(
            state(missing, &rules, Coverage::Complete),
            State::NotAffected
        );
        assert_eq!(state(missing, &rules, Coverage::Partial), State::InTriage);
        assert_eq!(
            state(
                "ltm virtual /Common/vs { ip-protocol tcp }",
                &rules,
                Coverage::Partial
            ),
            State::Exploitable
        );
    }

    #[test]
    fn unavailable_version_and_malformed_evidence_stay_in_triage() {
        let rules = bundled_rules();
        for config in [
            "sys provision afm { level none }",
            "#TMSH-VERSION: 16.1.x\nsys provision afm { level none }",
            "#TMSH-VERSION: 16.1\nsys provision afm { level none }",
            "#TMSH-VERSION: 16.1.4\nsys provision afm { level none }",
            "#TMSH-VERSION: 16.1.3\n#TMSH-VERSION: 16.1.4\nsys provision afm { level none }",
            "#TMSH-VERSION: 16.1.3\nsys provision afm { level none }\nltm pool /Common/é { é",
            "ltm rule /Common/rule {\n#TMSH-VERSION: 16.1.3\n}\nsys provision afm { level none }",
        ] {
            assert_eq!(
                assess("device", config, rules, Coverage::Complete).findings[0]
                    .analysis
                    .state,
                State::InTriage,
                "{config}"
            );
        }
    }

    #[test]
    fn invalid_rules_fail_before_evaluation() {
        let rule = json!({
            "id": "CVE-2099-0001",
            "advisory": "https://example.com/advisory",
            "affected": [{"min":"16.1.0", "before":"16.1.4"}],
            "requires": [{"kind":"module_provisioned", "module":"ltm"}],
        });
        assert!(serde_json::from_value::<Rules>(json!([rule, rule])).is_err());
        for (pointer, wrong) in [
            ("/advisory", json!("javascript:alert(1)")),
            ("/advisory", json!("https://example.com/bad%url")),
            ("/affected/0/before", json!("16.1.x")),
            (
                "/requires/0",
                json!({"kind":"option_configured", "module":"ltm", "objectType":"virtual", "property":"typo"}),
            ),
            ("/requires", json!([])),
        ] {
            let mut invalid = rule.clone();
            *invalid.pointer_mut(pointer).unwrap() = wrong;
            assert!(
                serde_json::from_value::<Rules>(json!([invalid])).is_err(),
                "{pointer}"
            );
        }
    }
}
