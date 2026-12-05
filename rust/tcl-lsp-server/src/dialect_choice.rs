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

//! How a document's dialect was picked.
//!
//! [`crate::Backend::dialect_choice_for_open_sync`] resolves a dialect and
//! records the tier that decided it while it does so. The folder and session
//! tiers are settings, and which setting is only known to the async layer
//! that holds the configuration layers, so [`DialectChoice::settle`] names it
//! afterwards.

use serde_json::{Value, json};
use tcl_registry::DetectionTier;

/// The tier that chose a dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DialectTier {
    /// `tcl-lsp.setDocumentDialectOverride` named this document.
    Document,
    /// The editor's `languageId` named a dialect.
    LanguageId,
    /// Detection over the document: directive, shebang, content, file name.
    Detected(DetectionTier),
    /// A BIG-IP configuration file name.
    Filename,
    /// A workspace folder's dialect, before [`DialectChoice::settle`].
    Folder,
    /// The session dialect, before [`DialectChoice::settle`].
    #[default]
    Session,
    /// A `.tcl-lsp.ini` or the user's `config.ini`.
    Ini,
    /// Nothing named a dialect: the server's built-in default.
    Default,
}

impl DialectTier {
    /// The tier's name in the issue-report bundle.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::LanguageId => "languageId",
            Self::Detected(tier) => tier.word(),
            Self::Filename => "filename",
            Self::Folder => "folder",
            Self::Session => "session",
            Self::Ini => "ini",
            Self::Default => "default",
        }
    }
}

/// One tier checked on the way to the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DialectStep {
    /// The tier's [`DialectTier::word`].
    pub(crate) tier: &'static str,
    /// Whether it chose the dialect.
    pub(crate) chose: bool,
}

/// A resolved dialect and how it was picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DialectChoice {
    /// The canonical environment id.
    pub(crate) dialect: String,
    /// The tier that chose it.
    pub(crate) tier: DialectTier,
    /// What that tier read, in plain words.
    pub(crate) evidence: String,
    /// Every tier checked, in order, ending with the one that chose.
    pub(crate) trail: Vec<DialectStep>,
}

/// Where a configured dialect came from, highest precedence first.
pub(crate) struct SettingSources<'a> {
    /// The deliberate session override, if one is in force.
    pub(crate) session_override: Option<&'a str>,
    /// Whether `initializationOptions.folderDialects` named the folder.
    pub(crate) folder_from_initialisation: bool,
    /// The `dialect` key of the `.tcl-lsp.ini` layer.
    pub(crate) project_ini: Option<&'a str>,
    /// The `dialect` key of the editor's settings.
    pub(crate) editor: Option<&'a str>,
    /// The `dialect` key of the user's `config.ini`.
    pub(crate) user_ini: Option<&'a str>,
    /// Whether the session dialect was configured at all.
    pub(crate) explicit: bool,
}

impl DialectChoice {
    /// Record that `tier` did not decide.
    pub(crate) fn passed(&mut self, tier: DialectTier) {
        self.trail.push(DialectStep {
            tier: tier.word(),
            chose: false,
        });
    }

    /// Record that detection over the document found no signal.
    pub(crate) fn passed_detection(&mut self) {
        for tier in [
            DetectionTier::Directive,
            DetectionTier::Shebang,
            DetectionTier::ContentSignature,
            DetectionTier::Filename,
        ] {
            self.passed(DialectTier::Detected(tier));
        }
    }

    /// Record the detection tiers checked before `chosen`, which found
    /// nothing.
    pub(crate) fn passed_detection_before(&mut self, chosen: DetectionTier) {
        let order = [
            DetectionTier::Directive,
            DetectionTier::Shebang,
            DetectionTier::VersionGuard,
            DetectionTier::ContentSignature,
            DetectionTier::Filename,
        ];
        for tier in order.into_iter().take_while(|tier| *tier != chosen) {
            if tier != DetectionTier::VersionGuard {
                self.passed(DialectTier::Detected(tier));
            }
        }
    }

    /// Record that `tier` chose `dialect`, and return the finished choice.
    pub(crate) fn chose(mut self, dialect: &str, tier: DialectTier, evidence: &str) -> Self {
        dialect.clone_into(&mut self.dialect);
        self.tier = tier;
        evidence.clone_into(&mut self.evidence);
        self.trail.push(DialectStep {
            tier: tier.word(),
            chose: true,
        });
        self
    }

    /// Name the setting behind a folder or session choice: an ini file, an
    /// editor setting, an override, or nothing at all (the default).
    pub(crate) fn settle(mut self, sources: &SettingSources<'_>) -> Self {
        let (tier, evidence) = match self.tier {
            DialectTier::Folder if sources.folder_from_initialisation => (
                DialectTier::Session,
                "the editor's folder dialect (initializationOptions.folderDialects)",
            ),
            DialectTier::Folder => Self::configured_source(sources).unwrap_or((
                DialectTier::Session,
                "the workspace folder's tclLsp.dialect",
            )),
            DialectTier::Session if sources.session_override.is_some() => (
                DialectTier::Session,
                "the session override (tcl-lsp.setSessionDialectOverride)",
            ),
            DialectTier::Session if !sources.explicit => (
                DialectTier::Default,
                "no tier named a dialect; the server's default environment",
            ),
            DialectTier::Session => Self::configured_source(sources).unwrap_or((
                DialectTier::Session,
                "the session dialect (tcl-lsp.setDialect)",
            )),
            _ => return self,
        };
        self.tier = tier;
        evidence.clone_into(&mut self.evidence);
        if let Some(last) = self.trail.last_mut() {
            last.tier = tier.word();
        }
        self
    }

    /// The highest-precedence settings layer that names a dialect.
    fn configured_source(sources: &SettingSources<'_>) -> Option<(DialectTier, &'static str)> {
        if sources.project_ini.is_some() {
            Some((
                DialectTier::Ini,
                "`dialect` in the workspace's .tcl-lsp.ini",
            ))
        } else if sources.editor.is_some() {
            Some((DialectTier::Session, "the editor setting tclLsp.dialect"))
        } else if sources.user_ini.is_some() {
            Some((DialectTier::Ini, "`dialect` in the user's config.ini"))
        } else {
            None
        }
    }

    /// The choice as the issue-report bundle records it.
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "dialect": self.dialect,
            "tier": self.tier.word(),
            "evidence": self.evidence,
            "checked": self
                .trail
                .iter()
                .map(|step| json!({ "tier": step.tier, "chose": step.chose }))
                .collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> SettingSources<'static> {
        SettingSources {
            session_override: None,
            folder_from_initialisation: false,
            project_ini: None,
            editor: None,
            user_ini: None,
            explicit: false,
        }
    }

    fn session_choice() -> DialectChoice {
        let mut choice = DialectChoice::default();
        choice.passed_detection();
        choice.chose("tcl8.6", DialectTier::Session, "the session dialect")
    }

    #[test]
    fn an_unconfigured_session_is_the_default_tier() {
        let settled = session_choice().settle(&sources());
        assert_eq!(settled.tier.word(), "default");
        assert_eq!(settled.trail.last().map(|s| s.tier), Some("default"));
        assert_eq!(settled.trail.len(), 5);
    }

    #[test]
    fn the_project_ini_outranks_the_editor_setting() {
        let settled = session_choice().settle(&SettingSources {
            project_ini: Some("tcl8.5"),
            editor: Some("tcl9.0"),
            explicit: true,
            ..sources()
        });
        assert_eq!(settled.tier, DialectTier::Ini);
        assert!(
            settled.evidence.contains(".tcl-lsp.ini"),
            "{}",
            settled.evidence
        );
    }

    #[test]
    fn a_session_override_is_a_session_setting() {
        let settled = session_choice().settle(&SettingSources {
            session_override: Some("tcl9.0"),
            project_ini: Some("tcl8.5"),
            explicit: true,
            ..sources()
        });
        assert_eq!(settled.tier, DialectTier::Session);
        assert!(
            settled.evidence.contains("override"),
            "{}",
            settled.evidence
        );
    }

    #[test]
    fn a_detected_tier_is_left_alone() {
        let choice = DialectChoice::default().chose(
            "tcl8.4",
            DialectTier::Detected(DetectionTier::Directive),
            "a directive",
        );
        let settled = choice.clone().settle(&sources());
        assert_eq!(settled, choice);
        assert_eq!(settled.to_json()["tier"], "directive");
    }
}
