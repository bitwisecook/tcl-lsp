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

//! Vendor advisory records for built-in BIG-IP iRules command forms.

use crate::profile_defaults::{BigipVersion, VersionRange};

/// What the vendor's record establishes about a configured BIG-IP release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applicability {
    /// The configured version falls before the first cited fix on an affected train.
    AffectedRelease,
    /// The complete build number matches a fix explicitly listed by F5.
    ConfirmedFix,
    /// The record and configured version do not establish the build's status.
    Unverified,
}

impl Applicability {
    /// Stable spelling for consumers of structured advisory findings.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AffectedRelease => "affected-release",
            Self::ConfirmedFix => "confirmed-fix",
            Self::Unverified => "unverified",
        }
    }
}

/// One command form associated with an F5 advisory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrulesAdvisory {
    /// Canonical built-in command name.
    pub command: &'static str,
    /// Exact first argument, when the advisory covers a particular form.
    pub subcommand: Option<&'static str>,
    /// Vendor-issued CVE identifier.
    pub cve: &'static str,
    /// Vendor article identifier.
    pub article: &'static str,
    builds: &'static AdvisoryBuilds,
}

impl IrulesAdvisory {
    /// Check the version against the BIG-IP product entry in the vendor record.
    #[must_use]
    pub fn applicability(self, target: Option<&str>) -> Applicability {
        let Some(target) = target.map(str::trim).map(build_number) else {
            return Applicability::Unverified;
        };
        if self.builds.fixed.contains(&target) {
            return Applicability::ConfirmedFix;
        }
        if target.split('.').count() >= 3
            && target.split('.').all(|part| part.parse::<u16>().is_ok())
            && let Some(version) = BigipVersion::parse(target)
            && self
                .builds
                .before_fixes
                .iter()
                .any(|range| range.contains(version))
        {
            return Applicability::AffectedRelease;
        }
        Applicability::Unverified
    }

    /// Permanent link to the F5 article.
    #[must_use]
    pub fn article_url(self) -> String {
        format!("https://my.f5.com/manage/s/article/{}", self.article)
    }
}

fn build_number(target: &str) -> &str {
    let number = target.strip_prefix("BIGIP-").unwrap_or(target);
    number.strip_suffix("-ENG").unwrap_or(number)
}

#[derive(Debug, PartialEq, Eq)]
struct AdvisoryBuilds {
    before_fixes: &'static [VersionRange],
    fixed: &'static [&'static str],
}

// The BIG-IP product stanza of the five linked F5 CNA records gives the
// same affected train starts and engineering fixes. A point release without
// its full build number does not establish that the fix is installed.
const F5_NOVEMBER_2026_BUILDS: AdvisoryBuilds = AdvisoryBuilds {
    before_fixes: &[
        VersionRange::between(
            BigipVersion::new(17, 1, 0, 0),
            BigipVersion::new(17, 1, 3, 6),
        ),
        VersionRange::between(
            BigipVersion::new(17, 5, 0, 0),
            BigipVersion::new(17, 5, 1, 10),
        ),
        VersionRange::between(
            BigipVersion::new(21, 1, 0, 0),
            BigipVersion::new(21, 1, 0, 4),
        ),
    ],
    fixed: &[
        "17.1.3.6.0.14.20",
        "17.1.3.7.0.21.4",
        "17.5.1.10.0.80.35",
        "17.5.1.11.0.61.12",
        "21.1.0.4.0.19.3",
    ],
};

const ADVISORIES: &[IrulesAdvisory] = &[
    IrulesAdvisory {
        command: "PSC::ip_address",
        subcommand: None,
        cve: "CVE-2026-120285",
        article: "K000163939",
        builds: &F5_NOVEMBER_2026_BUILDS,
    },
    IrulesAdvisory {
        command: "MR::message",
        subcommand: Some("route"),
        cve: "CVE-2026-120292",
        article: "K000163940",
        builds: &F5_NOVEMBER_2026_BUILDS,
    },
    IrulesAdvisory {
        command: "GENERICMESSAGE::route",
        subcommand: None,
        cve: "CVE-2026-116953",
        article: "K000163941",
        builds: &F5_NOVEMBER_2026_BUILDS,
    },
    IrulesAdvisory {
        command: "DNS::scrape",
        subcommand: None,
        cve: "CVE-2026-120722",
        article: "K000163945",
        builds: &F5_NOVEMBER_2026_BUILDS,
    },
    IrulesAdvisory {
        command: "PEM::subscriber",
        subcommand: None,
        cve: "CVE-2026-121805",
        article: "K000163946",
        builds: &F5_NOVEMBER_2026_BUILDS,
    },
];

/// Find a vendor advisory by the resolved registry command.
#[must_use]
pub fn for_command(command: &str) -> Option<&'static IrulesAdvisory> {
    ADVISORIES.iter().find(|entry| entry.command == command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_and_unlisted_versions_do_not_establish_a_fix() {
        use Applicability::{AffectedRelease, ConfirmedFix, Unverified};
        for advisory in ADVISORIES {
            assert_eq!(advisory.applicability(None), Unverified);
            for target in ["21.1", "21.1.0.4", "21.1.0.4.0.19.2", "21.2.0", "17.1.x"] {
                assert_eq!(advisory.applicability(Some(target)), Unverified, "{target}");
            }
            for target in ["21.1.0.1", "17.1.3.5", "17.5.1.9"] {
                assert_eq!(
                    advisory.applicability(Some(target)),
                    AffectedRelease,
                    "{target}"
                );
            }
            for target in advisory.builds.fixed {
                assert_eq!(
                    advisory.applicability(Some(target)),
                    ConfirmedFix,
                    "{target}"
                );
            }
            assert_eq!(
                advisory.applicability(Some("BIGIP-21.1.0.4.0.19.3-ENG")),
                ConfirmedFix
            );
        }
    }
}
